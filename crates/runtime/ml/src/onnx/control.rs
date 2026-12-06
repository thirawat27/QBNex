//! Control flow: `If`, `Loop` and `Scan`. Each runs a subgraph (a graph held
//! in an attribute) that reads the values of the graphs around it by name.

use std::collections::HashMap;

use super::ops::{Ins, need, opt};
use super::{Graph, Node, Scope, Value};
use crate::tensor::{Tensor, fmt_shape};
use crate::{Result, bail};

pub(super) fn run(n: &Node, ins: &Ins, scope: &Scope, opset: i64) -> Result<Vec<Value>> {
    match n.op.as_str() {
        "If" => {
            let c = need(ins, 0)?;
            let Some(&v) = c.t.data().first() else { bail!("the condition of If is empty") };
            let g = n.graph(if v != 0.0 { "then_branch" } else { "else_branch" })?;
            g.exec(HashMap::new(), Some(scope), opset)
        }
        "Loop" => run_loop(n, ins, scope, opset),
        "Scan" => scan(n, ins, scope, opset),
        other => bail!("{other} is not a control flow operator"),
    }
}

/// The inputs of a subgraph, each bound to a value.
fn feed(g: &Graph, vals: impl IntoIterator<Item = Value>) -> Result<HashMap<String, Value>> {
    let vals: Vec<Value> = vals.into_iter().collect();
    if vals.len() != g.inputs.len() {
        bail!("the subgraph takes {} inputs, it gets {}", g.inputs.len(), vals.len());
    }
    Ok(g.inputs.iter().map(|p| p.name.clone()).zip(vals).collect())
}

/// Stacks the values one subgraph output had in each step (along a new first axis).
fn stack(parts: &[Value]) -> Result<Value> {
    let Some(first) = parts.first() else { return Ok(Value::float(Tensor::zeros(&[0]))) };
    if let Some(p) = parts.iter().find(|p| p.t.shape() != first.t.shape()) {
        bail!("a scan output changes shape between steps ({} and {})", fmt_shape(first.t.shape()), fmt_shape(p.t.shape()));
    }
    let ts: Vec<&Tensor> = parts.iter().map(|p| &p.t).collect();
    Ok(Value { t: Tensor::stack(&ts, 0)?, kind: first.kind, elem: first.elem })
}

/// `Loop`: inputs (M, cond, state...); the body maps (i, cond, state...) to
/// (cond, state..., scan outputs...).
fn run_loop(n: &Node, ins: &Ins, scope: &Scope, opset: i64) -> Result<Vec<Value>> {
    let body = n.graph("body")?;
    let max = opt(ins, 0).map(|v| v.t.data().first().map_or(0, |&x| x as i64));
    let mut cond = opt(ins, 1).is_none_or(|v| v.t.data().first().is_some_and(|&x| x != 0.0));
    let mut state: Vec<Value> = Vec::new();
    for i in 2..ins.len() {
        state.push(need(ins, i)?.clone());
    }
    let k = state.len();
    if body.outputs.len() < 1 + k {
        bail!("the Loop body has {} outputs for {k} loop-carried values", body.outputs.len());
    }
    let mut scans: Vec<Vec<Value>> = vec![Vec::new(); body.outputs.len() - 1 - k];
    let mut i = 0i64;
    while cond && max.is_none_or(|m| i < m) {
        let head = [Value::int(Tensor::scalar(i as f32)), Value::bool(Tensor::scalar(1.0))];
        let env = feed(body, head.into_iter().chain(state.drain(..)))?;
        let mut outs = body.exec(env, Some(scope), opset)?.into_iter();
        cond = outs.next().is_some_and(|c| c.t.data().first().is_some_and(|&x| x != 0.0));
        state = outs.by_ref().take(k).collect();
        for (s, v) in scans.iter_mut().zip(outs) {
            s.push(v);
        }
        i += 1;
    }
    let mut out = state;
    for s in &scans {
        out.push(stack(s)?);
    }
    Ok(out)
}

/// `Scan` (opset 9 and later): inputs (state..., scan inputs...); the body maps
/// (state..., one slice of each scan input) to (state..., scan output parts...).
fn scan(n: &Node, ins: &Ins, scope: &Scope, opset: i64) -> Result<Vec<Value>> {
    if opset < 9 {
        bail!("Scan of opset 8 (with sequence_lens) is not supported");
    }
    let body = n.graph("body")?;
    let m = n.int("num_scan_inputs", 0).max(0) as usize;
    let vals: Vec<&Value> = (0..ins.len()).map(|i| need(ins, i)).collect::<Result<_>>()?;
    if m > vals.len() {
        bail!("Scan has {m} scan inputs but only {} inputs", vals.len());
    }
    let k = vals.len() - m;
    let list = |key: &str, count: usize| -> Vec<i64> { n.ints(key).unwrap_or_else(|| vec![0; count]) };
    let in_axes = list("scan_input_axes", m);
    let in_dirs = list("scan_input_directions", m);
    let nout = body.outputs.len().saturating_sub(k);
    let out_axes = list("scan_output_axes", nout);
    let out_dirs = list("scan_output_directions", nout);
    if in_axes.len() != m || in_dirs.len() != m || out_axes.len() != nout || out_dirs.len() != nout {
        bail!("Scan axes and directions do not fit its inputs and outputs");
    }
    let mut axes = Vec::with_capacity(m);
    let mut len = None;
    for (j, v) in vals[k..].iter().enumerate() {
        let a = super::ops::axis(in_axes[j], v.t.ndim())?;
        let l = v.t.shape()[a];
        if len.is_some_and(|x| x != l) {
            bail!("the scan inputs have different lengths");
        }
        len = Some(l);
        axes.push(a);
    }
    let len = len.unwrap_or(0);
    let mut state: Vec<Value> = vals[..k].iter().map(|v| (*v).clone()).collect();
    let mut parts: Vec<Vec<Value>> = vec![Vec::new(); nout];
    for step in 0..len {
        let mut slices = Vec::with_capacity(m);
        for (j, v) in vals[k..].iter().enumerate() {
            let at = if in_dirs[j] == 1 { len - 1 - step } else { step };
            let mut shape = v.t.shape().to_vec();
            shape.remove(axes[j]);
            let t = v.t.index_select(axes[j], &[at])?.reshape_dims(&shape)?;
            slices.push(Value { t, kind: v.kind, elem: v.elem });
        }
        let env = feed(body, state.drain(..).chain(slices))?;
        let mut outs = body.exec(env, Some(scope), opset)?.into_iter();
        state = outs.by_ref().take(k).collect();
        for (p, v) in parts.iter_mut().zip(outs) {
            p.push(v);
        }
    }
    let mut out = state;
    for (j, mut p) in parts.into_iter().enumerate() {
        if out_dirs[j] == 1 {
            p.reverse();
        }
        let s = stack(&p)?;
        let rank = s.t.ndim();
        let a = super::ops::axis(out_axes[j], rank)?;
        if a == 0 {
            out.push(s);
        } else {
            // the step axis moves from the front to position a
            let mut perm: Vec<usize> = (1..rank).collect();
            perm.insert(a, 0);
            out.push(Value { t: s.t.permute(&perm)?, kind: s.kind, elem: s.elem });
        }
    }
    Ok(out)
}
