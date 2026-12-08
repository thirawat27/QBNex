//! The vision tower and its projector on the GPU, for pictures read while the
//! language model is there. The weights go up once, as the decoder's do (f32
//! turned over, other kinds as the file's bytes); the picture's patches, cut
//! on the CPU, go through every block there, and only the tokens come back.
//!
//! Attention over a picture uses the decoder's cached attention with the
//! keys of the whole picture as the cache and each patch's span of patches as
//! all it sees: the whole picture, or Qwen2.5-VL's window. Gemma 3's averaging
//! of the patches into tokens and its soft norm run on the CPU between the
//! last norm and the projection.

use std::sync::Arc;

use super::super::gpu::{GpuMat, linear, turned};
use super::{Family, Projector, Vision};
use crate::Result;
use crate::gpu::{Buf, alloc_buf, copy_buf, download, kernels as k, upload};

/// A norm's weight and, for a LayerNorm, its bias (none for an RMSNorm).
type Norm = (Arc<Buf>, Option<Arc<Buf>>);

/// A layer and its bias.
type Lin = (GpuMat, Arc<Buf>);

struct GpuBlock {
    ln1: Norm,
    ln2: Norm,
    att: [Lin; 4],
    fc1: Lin,
    fc2: Lin,
    gate: Option<Lin>,
}

enum GpuProj {
    /// Gemma 3's projection; the pooling and soft norm stay on the CPU.
    Gemma3(GpuMat),
    Mlp { l1: Lin, l2: Lin },
    Merger { ln: Norm, l1: Lin, l2: Lin },
}

/// The tower's weights on the GPU.
pub(super) struct GpuVision {
    patch: Lin,
    class: Option<Arc<Buf>>,
    pos: Option<Arc<Buf>>,
    pre_ln: Option<Norm>,
    post_ln: Option<Norm>,
    blocks: Vec<GpuBlock>,
    proj: GpuProj,
    /// The output width of the projector.
    out: usize,
}

fn norm_of((w, b): &(Vec<f32>, Vec<f32>)) -> Norm {
    (upload(w), (!b.is_empty()).then(|| upload(b)))
}

/// Zeros as the bias of a layer of `n` outputs without one.
fn bias_or_zeros(b: Option<&Vec<f32>>, n: usize) -> Arc<Buf> {
    match b {
        Some(b) => upload(b),
        None => upload(&vec![0.0; n.max(1)]),
    }
}

/// Copies the tower of `v` to the GPU.
pub(super) fn to_gpu(v: &Vision) -> Result<GpuVision> {
    let lin = |(m, b): &(crate::llm::Matrix, Vec<f32>), what: &str| -> Result<Lin> { Ok((turned(m, what)?, upload(b))) };
    let blocks = v
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| -> Result<GpuBlock> {
            let w = |s: &str| format!("vision block {i} {s}");
            Ok(GpuBlock {
                ln1: norm_of(&b.ln1),
                ln2: norm_of(&b.ln2),
                att: [lin(&b.att[0], &w("q"))?, lin(&b.att[1], &w("k"))?, lin(&b.att[2], &w("v"))?, lin(&b.att[3], &w("out"))?],
                fc1: lin(&b.fc1, &w("fc1"))?,
                fc2: lin(&b.fc2, &w("fc2"))?,
                gate: b.gate.as_ref().map(|g| lin(g, &w("gate"))).transpose()?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let (proj, out) = match &v.proj {
        Projector::Gemma3 { proj, .. } => (GpuProj::Gemma3(turned(proj, "the projection")?), proj.rows),
        Projector::Mlp { l1, l2 } => (
            GpuProj::Mlp { l1: (turned(&l1.0, "the projector's first layer")?, bias_or_zeros(l1.1.as_ref(), l1.0.rows)), l2: (turned(&l2.0, "the projector's second layer")?, bias_or_zeros(l2.1.as_ref(), l2.0.rows)) },
            l2.0.rows,
        ),
        Projector::Merger { ln, l1, l2 } => (GpuProj::Merger { ln: norm_of(ln), l1: lin(l1, "the merger's first layer")?, l2: lin(l2, "the merger's second layer")? }, l2.0.rows),
    };
    Ok(GpuVision {
        patch: (turned(&v.patch, "the patch embedding")?, bias_or_zeros(v.patch_b.as_ref(), v.patch.rows)),
        class: v.class.as_deref().map(upload),
        pos: (!v.pos.is_empty()).then(|| upload(&v.pos)),
        pre_ln: v.pre_ln.as_ref().map(norm_of),
        post_ln: v.post_ln.as_ref().map(norm_of),
        blocks,
        proj,
        out,
    })
}

fn norm(x: &Buf, (w, b): &Norm, rows: usize, d: usize, eps: f32) -> Arc<Buf> {
    match b {
        Some(b) => k::layer_norm(x, w, b, rows, d, eps).0,
        None => k::rms_norm(x, w, rows, d, eps, false),
    }
}

/// How a block's feed-forward part (without a gate) bends its values.
#[derive(Clone, Copy)]
enum Bend {
    /// CLIP's and Qwen2-VL's `x · sigmoid(1.702 x)`.
    Quick,
    /// SigLIP's GELU, tanh form.
    Tanh,
}

/// One block over the `n` rows of `h`: `spans` holds each row's span of
/// rows it sees, `turn` the rotation of each row (Qwen2-VL's) if any.
#[allow(clippy::too_many_arguments)]
fn block(b: &GpuBlock, h: Arc<Buf>, n: usize, (d, ffn, heads): (usize, usize, usize), eps: f32, spans: &k::Extra, turn: Option<(&Buf, &Buf)>, bend: Bend) -> Arc<Buf> {
    let hd = d / heads;
    let a = norm(&h, &b.ln1, n, d, eps);
    let mut q = linear(&a, n, d, d, &b.att[0].0, &b.att[0].1, None);
    let mut kk = linear(&a, n, d, d, &b.att[1].0, &b.att[1].1, None);
    let v = linear(&a, n, d, d, &b.att[2].0, &b.att[2].1, None);
    if let Some((cs, sn)) = turn {
        q = k::rope(&q, n, heads, hd, hd, 0, cs, sn, false);
        kk = k::rope(&kk, n, heads, hd, hd, 0, cs, sn, false);
    }
    let (kc, vc) = (alloc_buf(n * d), alloc_buf(n * d));
    k::kv_store(&kk, &v, &kc, &vc, n, heads, hd, n, 0);
    let att = k::attend_cached_gqa(&q, &kc, &vc, n, heads, heads, hd, n, 0, 1.0 / (hd as f32).sqrt(), 0, 0.0, Some(spans));
    let h = linear(&att, n, d, d, &b.att[3].0, &b.att[3].1, Some(&h));
    let a = norm(&h, &b.ln2, n, d, eps);
    let f = linear(&a, n, d, ffn, &b.fc1.0, &b.fc1.1, None);
    let f = match (&b.gate, bend) {
        (Some((gw, gb)), _) => k::swiglu(&linear(&a, n, d, ffn, gw, gb, None), &f, n * ffn, false),
        (None, Bend::Tanh) => k::unary(&f, n * ffn, 10, 0.0, 0.0),
        (None, Bend::Quick) => {
            let s = k::unary(&k::unary(&f, n * ffn, 16, 1.702, 0.0), n * ffn, 6, 0.0, 0.0);
            k::binary(&f, &s, n * ffn, 2, 1.0, 0, None)
        }
    };
    linear(&f, n, ffn, d, &b.fc2.0, &b.fc2.1, Some(&h))
}

/// Every row of `n` seeing the rows of `spans` it falls in.
fn seeing(n: usize, spans: &[(usize, usize)]) -> k::Extra {
    let mut each = vec![(0, n); n];
    for &(lo, hi) in spans {
        each[lo..hi].fill((lo, hi));
    }
    k::Extra::new(&[], &each, 2)
}

/// [`Vision::encode`] of Gemma 3 or LLaVA on the GPU from the `n` patches
/// `cut` (rows of `3 · patch · patch`).
pub(super) fn encode(v: &Vision, g: &GpuVision, cut: &[f32], n: usize) -> Vec<f32> {
    let c = &v.cfg;
    let d = c.dim;
    let pl = cut.len() / n.max(1);
    let p = linear(&upload(cut), n, pl, d, &g.patch.0, &g.patch.1, None);
    // CLIP's class token goes first
    let rows = n + usize::from(g.class.is_some());
    let mut h = match &g.class {
        Some(cls) => {
            let h = alloc_buf(rows * d);
            copy_buf(cls, 0, &h, 0, d);
            copy_buf(&p, 0, &h, d, n * d);
            h
        }
        None => p,
    };
    if let Some(pos) = &g.pos {
        h = k::binary(&h, pos, rows * d, 0, 1.0, 0, None);
    }
    if let Some(ln) = &g.pre_ln {
        h = norm(&h, ln, rows, d, c.eps);
    }
    let all = seeing(rows, &[]);
    let bend = if c.family == Family::Llava { Bend::Quick } else { Bend::Tanh };
    for b in &g.blocks {
        h = block(b, h, rows, (d, c.ffn, c.heads), c.eps, &all, None, bend);
    }
    match &g.proj {
        GpuProj::Gemma3(proj) => {
            let Some(ln) = &g.post_ln else { return Vec::new() };
            let xn = download(&norm(&h, ln, rows, d, c.eps));
            let pooled = upload(&v.pooled(&xn));
            download(&linear(&pooled, c.tokens, d, g.out, proj, &upload(&vec![0.0; g.out]), None))
        }
        GpuProj::Mlp { l1, l2 } => {
            // the patches without the class token
            let feats = alloc_buf(n * d);
            copy_buf(&h, (rows - n) * d, &feats, 0, n * d);
            let y = linear(&feats, n, d, g.out, &l1.0, &l1.1, None);
            let y = k::unary(&y, n * g.out, 21, 0.0, 0.0);
            download(&linear(&y, n, g.out, g.out, &l2.0, &l2.1, None))
        }
        GpuProj::Merger { .. } => Vec::new(),
    }
}

/// Qwen2-VL's tower and merger on the GPU over `n` patches already put
/// window by window, with their rotation (`cos`, `sin`) and the windows'
/// spans of patches: the tokens, window by window.
#[allow(clippy::too_many_arguments)]
pub(super) fn encode_grid(v: &Vision, g: &GpuVision, patches: &[f32], n: usize, cos: &[f32], sin: &[f32], spans: &[(usize, usize)]) -> Vec<f32> {
    let c = &v.cfg;
    let d = c.dim;
    let pl = patches.len() / n.max(1);
    let mut h = linear(&upload(patches), n, pl, d, &g.patch.0, &g.patch.1, None);
    let (cs, sn) = (upload(cos), upload(sin));
    let (all, windowed) = (seeing(n, &[]), seeing(n, spans));
    for (i, b) in g.blocks.iter().enumerate() {
        let sees = if c.window == 0 || c.full.contains(&i) { &all } else { &windowed };
        h = block(b, h, n, (d, c.ffn, c.heads), c.eps, sees, Some((&cs, &sn)), Bend::Quick);
    }
    let GpuProj::Merger { ln, l1, l2 } = &g.proj else { return Vec::new() };
    // a token is merge² rows side by side
    let xn = norm(&h, ln, n, d, 1e-6);
    let (tokens, wide) = (n / (c.merge * c.merge), d * c.merge * c.merge);
    let y = linear(&xn, tokens, wide, wide, &l1.0, &l1.1, None);
    let y = k::unary(&y, tokens * wide, 21, 0.0, 0.0);
    download(&linear(&y, tokens, wide, g.out, &l2.0, &l2.1, None))
}
