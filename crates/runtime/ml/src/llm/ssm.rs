//! Mamba's block (Mamba 1, FalconMamba and Mamba 2), as transformers'
//! `MambaMixer`, `FalconMambaMixer` and `Mamba2Mixer` compute it: `in_proj`
//! splits into the input and a gate, a causal convolution per channel and
//! SiLU, the selective scan, the gate, `out_proj`. The cache keeps each
//! block's last convolution inputs and its scan state, so it does not grow
//! with the sequence.

use super::super::arch::Ssm;
use super::super::weights::Matrix;
use super::fit;
use crate::{Result, bail};

/// One block's mixer weights.
pub(super) struct SsmWeights {
    /// [in_rows, dim]: Mamba 1 the input then the gate; Mamba 2 the gate, the
    /// input with B and C, and one step size per head.
    pub in_proj: Matrix,
    pub in_b: Option<Vec<f32>>,
    /// [channels, conv], one causal filter per channel.
    pub conv: Vec<f32>,
    pub conv_b: Option<Vec<f32>>,
    /// Mamba 1: [dt_rank + 2 state, inner] gives each position's step input, B and C.
    pub x_proj: Matrix,
    /// Mamba 1: [inner, dt_rank], the step sizes from their input.
    pub dt_proj: Matrix,
    /// The step sizes' bias, one per channel (Mamba 1) or head (Mamba 2).
    pub dt_b: Vec<f32>,
    /// `-exp(A_log)`: [inner, state] (Mamba 1) or one per head (Mamba 2).
    pub a: Vec<f32>,
    /// The input's skip past the scan, per channel or per head.
    pub d: Vec<f32>,
    /// Mamba 2: the gated RMSNorm's weight, [inner].
    pub norm: Vec<f32>,
    /// [dim, inner]
    pub out_proj: Matrix,
    pub out_b: Option<Vec<f32>>,
}

/// One block's weights as they are read, before they are checked.
#[derive(Default)]
pub(super) struct SsmParts {
    pub in_proj: Option<Matrix>,
    pub in_b: Option<Vec<f32>>,
    pub conv: Option<Vec<f32>>,
    pub conv_b: Option<Vec<f32>>,
    pub x_proj: Option<Matrix>,
    pub dt_proj: Option<Matrix>,
    pub dt_b: Option<Vec<f32>>,
    /// Already `-exp(A_log)`.
    pub a: Option<Vec<f32>>,
    pub d: Option<Vec<f32>>,
    pub norm: Option<Vec<f32>>,
    pub out_proj: Option<Matrix>,
    pub out_b: Option<Vec<f32>>,
}

impl SsmParts {
    /// Checks every part against the shape and makes the weights; `n` gives a
    /// part's name in the file from its Hugging Face name (`mixer.in_proj.weight`).
    pub fn build(self, s: &Ssm, dim: usize, n: &dyn Fn(&str) -> String) -> Result<SsmWeights> {
        let want = |v: Option<Matrix>, name: &str| v.ok_or_else(|| crate::MlError(format!("the model has no tensor \"{}\"", n(name))));
        let want_v = |v: Option<Vec<f32>>, name: &str| v.ok_or_else(|| crate::MlError(format!("the model has no tensor \"{}\"", n(name))));
        let shape = |m: &Matrix, rows: usize, cols: usize, name: &str| -> Result<()> {
            if (m.rows, m.cols) != (rows, cols) {
                bail!("\"{}\" is {}x{}, the config says {rows}x{cols}", n(name), m.rows, m.cols);
            }
            Ok(())
        };
        let len = |v: &[f32], want: usize, name: &str| -> Result<()> {
            if v.len() != want {
                bail!("\"{}\" has {} values, the config says {want}", n(name), v.len());
            }
            Ok(())
        };
        let (ch, per) = (s.conv_channels(), if s.v2() { s.heads } else { s.inner });
        let in_proj = want(self.in_proj, "mixer.in_proj.weight")?;
        // Mamba 2's in_proj may start with an MLP's two parts, which transformers skips
        let mlp = s.v2() && in_proj.rows > s.in_rows() && (in_proj.rows - s.in_rows()).is_multiple_of(2);
        if in_proj.cols != dim || (in_proj.rows != s.in_rows() && !mlp) {
            bail!("\"{}\" is {}x{}, the config says {}x{dim}", n("mixer.in_proj.weight"), in_proj.rows, in_proj.cols, s.in_rows());
        }
        let conv = want_v(self.conv, "mixer.conv1d.weight")?;
        len(&conv, ch * s.conv, "mixer.conv1d.weight")?;
        let (x_proj, dt_proj) = if s.v2() {
            (Matrix::from_f32(0, 0, Vec::new()), Matrix::from_f32(0, 0, Vec::new()))
        } else {
            let (x, dt) = (want(self.x_proj, "mixer.x_proj.weight")?, want(self.dt_proj, "mixer.dt_proj.weight")?);
            shape(&x, s.dt_rank + 2 * s.state, s.inner, "mixer.x_proj.weight")?;
            shape(&dt, s.inner, s.dt_rank, "mixer.dt_proj.weight")?;
            (x, dt)
        };
        let dt_b = want_v(self.dt_b, if s.v2() { "mixer.dt_bias" } else { "mixer.dt_proj.bias" })?;
        len(&dt_b, per, if s.v2() { "mixer.dt_bias" } else { "mixer.dt_proj.bias" })?;
        let a = want_v(self.a, "mixer.A_log")?;
        len(&a, if s.v2() { s.heads } else { s.inner * s.state }, "mixer.A_log")?;
        let d = want_v(self.d, "mixer.D")?;
        len(&d, per, "mixer.D")?;
        let norm = if s.v2() {
            let w = want_v(self.norm, "mixer.norm.weight")?;
            len(&w, s.inner, "mixer.norm.weight")?;
            w
        } else {
            Vec::new()
        };
        let out_proj = want(self.out_proj, "mixer.out_proj.weight")?;
        shape(&out_proj, dim, s.inner, "mixer.out_proj.weight")?;
        for (b, want, name) in [(&self.in_b, in_proj.rows, "mixer.in_proj.bias"), (&self.conv_b, ch, "mixer.conv1d.bias"), (&self.out_b, dim, "mixer.out_proj.bias")] {
            if let Some(b) = b {
                len(b, want, name)?;
            }
        }
        Ok(SsmWeights { in_proj, in_b: self.in_b, conv, conv_b: self.conv_b, x_proj, dt_proj, dt_b, a, d, norm, out_proj, out_b: self.out_b })
    }
}

impl SsmWeights {
    /// The matrices, for counting and for the type they are stored in.
    pub fn matrices(&self) -> [&Matrix; 4] {
        [&self.in_proj, &self.x_proj, &self.dt_proj, &self.out_proj]
    }

    fn vectors(&self) -> impl Iterator<Item = &Vec<f32>> {
        [&self.conv, &self.dt_b, &self.a, &self.d, &self.norm].into_iter().chain([&self.in_b, &self.conv_b, &self.out_b].into_iter().flatten())
    }

    pub fn params(&self) -> usize {
        self.matrices().iter().map(|m| m.rows * m.cols).sum::<usize>() + self.vectors().map(Vec::len).sum::<usize>()
    }

    pub fn bytes(&self) -> usize {
        self.matrices().iter().map(|m| m.bytes()).sum::<usize>() + self.vectors().map(|v| v.len() * 4).sum::<usize>()
    }
}

/// One block's state: the convolution's last `conv - 1` inputs per channel
/// ([channels, conv - 1], oldest first) and the scan's state ([inner, state]).
pub(super) struct SsmState {
    conv: Vec<f32>,
    h: Vec<f32>,
}

impl SsmState {
    pub fn new(s: &Ssm) -> SsmState {
        let (c, h) = s.state_len();
        SsmState { conv: vec![0.0; c], h: vec![0.0; h] }
    }
}

/// The working buffers of a forward pass.
#[derive(Default)]
pub(super) struct SsmScratch {
    proj: Vec<f32>,
    xc: Vec<f32>,
    dbl: Vec<f32>,
    dt_in: Vec<f32>,
    dt: Vec<f32>,
    y: Vec<f32>,
}

fn silu(x: f32) -> f32 {
    x / (1.0 + (-x).exp())
}

/// torch's softplus (`ln(1 + e^x)`, `x` itself past 20).
fn softplus(x: f32) -> f32 {
    if x > 20.0 { x } else { x.exp().ln_1p() }
}

/// RMSNorm without a weight.
fn rms(x: &mut [f32], eps: f32) {
    let ms = x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32;
    let r = 1.0 / (ms + eps).sqrt();
    x.iter_mut().for_each(|v| *v *= r);
}

fn add_rows(y: &mut [f32], b: &[f32]) {
    for row in y.chunks_exact_mut(b.len()) {
        row.iter_mut().zip(b).for_each(|(v, b)| *v += b);
    }
}

/// The mixer of one block over the `t` normed rows `xn` (each `dim` wide),
/// into `out` ([t, dim]); `st` holds what the earlier positions left, all
/// zero when `fresh` (the first positions of a sequence). `eps` is the gated
/// norm's (Mamba 2).
#[allow(clippy::too_many_arguments)]
pub(super) fn forward(w: &SsmWeights, s: &Ssm, eps: f32, xn: &[f32], t: usize, st: &mut SsmState, fresh: bool, sc: &mut SsmScratch, out: &mut [f32]) {
    if fresh {
        st.conv.fill(0.0);
        st.h.fill(0.0);
    }
    let (inner, n, k) = (s.inner, s.state, s.conv);
    let ch = s.conv_channels();
    let rows = w.in_proj.rows;
    let proj = fit(&mut sc.proj, t * rows);
    w.in_proj.matmul_t_into(xn, t, proj);
    if let Some(b) = &w.in_b {
        add_rows(proj, b);
    }
    // where the gate, the convolution's input and (Mamba 2) the step sizes sit in a row
    let skip = rows - s.in_rows();
    let (x_at, z_at, dt_at) = if s.v2() { (skip + inner, skip, skip + inner + ch) } else { (0, inner, 0) };

    // the causal convolution: position i reads the k - 1 before it, from the state at the start
    let xc = fit(&mut sc.xc, t * ch);
    let keep = k - 1;
    let input = |st: &SsmState, p: usize, c: usize| if p < keep { st.conv[c * keep + p] } else { proj[(p - keep) * rows + x_at + c] };
    for i in 0..t {
        for c in 0..ch {
            let f = &w.conv[c * k..(c + 1) * k];
            let mut acc = w.conv_b.as_ref().map_or(0.0, |b| b[c]);
            for (j, &fj) in f.iter().enumerate() {
                acc += fj * input(st, i + j, c);
            }
            xc[i * ch + c] = silu(acc);
        }
    }
    // the last k - 1 inputs, for the next positions
    if keep > 0 {
        let mut last = vec![0.0f32; keep];
        for c in 0..ch {
            for (j, v) in last.iter_mut().enumerate() {
                *v = input(st, t + j, c);
            }
            st.conv[c * keep..(c + 1) * keep].copy_from_slice(&last);
        }
    }

    let y = fit(&mut sc.y, t * inner);
    if s.v2() {
        let (heads, hd) = (s.heads, inner / s.heads);
        let per_group = heads / s.groups;
        for i in 0..t {
            let row = &xc[i * ch..(i + 1) * ch];
            let (x, bc) = row.split_at(inner);
            let (bs, cs) = bc.split_at(s.groups * n);
            let dts = &proj[i * rows + dt_at..i * rows + dt_at + heads];
            let yr = &mut y[i * inner..(i + 1) * inner];
            for h in 0..heads {
                let dt = softplus(dts[h] + w.dt_b[h]).clamp(s.dt_limit.0, s.dt_limit.1);
                let da = (dt * w.a[h]).exp();
                let g = h / per_group;
                let (b, c) = (&bs[g * n..(g + 1) * n], &cs[g * n..(g + 1) * n]);
                for p in h * hd..(h + 1) * hd {
                    let xv = x[p];
                    let hs = &mut st.h[p * n..(p + 1) * n];
                    let mut acc = 0.0f32;
                    for ((hv, &bv), &cv) in hs.iter_mut().zip(b).zip(c) {
                        *hv = da * *hv + dt * xv * bv;
                        acc += *hv * cv;
                    }
                    yr[p] = acc + w.d[h] * xv;
                }
            }
            // the gated norm: y times SiLU of the gate, then RMSNorm over each group's channels
            let z = &proj[i * rows + z_at..i * rows + z_at + inner];
            yr.iter_mut().zip(z).for_each(|(v, &g)| *v *= silu(g));
            for (part, wn) in yr.chunks_exact_mut(inner / s.groups).zip(w.norm.chunks_exact(inner / s.groups)) {
                rms(part, eps);
                part.iter_mut().zip(wn).for_each(|(v, &g)| *v *= g);
            }
        }
    } else {
        let r = s.dt_rank;
        let width = r + 2 * n;
        let dbl = fit(&mut sc.dbl, t * width);
        w.x_proj.matmul_t_into(xc, t, dbl);
        if let Some(e) = s.bcdt_eps {
            // FalconMamba norms the step sizes' input, B and C
            for row in dbl.chunks_exact_mut(width) {
                let (a, rest) = row.split_at_mut(r);
                let (b, c) = rest.split_at_mut(n);
                rms(a, e);
                rms(b, e);
                rms(c, e);
            }
        }
        let dt_in = fit(&mut sc.dt_in, t * r);
        for (dst, row) in dt_in.chunks_exact_mut(r).zip(dbl.chunks_exact(width)) {
            dst.copy_from_slice(&row[..r]);
        }
        let dt = fit(&mut sc.dt, t * inner);
        w.dt_proj.matmul_t_into(dt_in, t, dt);
        for row in dt.chunks_exact_mut(inner) {
            row.iter_mut().zip(&w.dt_b).for_each(|(v, &b)| *v = softplus(*v + b));
        }
        for i in 0..t {
            let row = &dbl[i * width..(i + 1) * width];
            let (b, c) = (&row[r..r + n], &row[r + n..]);
            let z = &proj[i * rows + z_at..i * rows + z_at + inner];
            for ch_i in 0..inner {
                let (d, xv) = (dt[i * inner + ch_i], xc[i * ch + ch_i]);
                let hs = &mut st.h[ch_i * n..(ch_i + 1) * n];
                let a = &w.a[ch_i * n..(ch_i + 1) * n];
                let mut acc = 0.0f32;
                for (((hv, &av), &bv), &cv) in hs.iter_mut().zip(a).zip(b).zip(c) {
                    *hv = (av * d).exp() * *hv + d * bv * xv;
                    acc += *hv * cv;
                }
                y[i * inner + ch_i] = (acc + w.d[ch_i] * xv) * silu(z[ch_i]);
            }
        }
    }
    w.out_proj.matmul_t_into(y, t, out);
    if let Some(b) = &w.out_b {
        add_rows(out, b);
    }
}
