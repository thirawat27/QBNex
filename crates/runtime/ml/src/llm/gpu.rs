//! [`super::infer`] for a GPT whose weights live on the GPU. The weights stay
//! there and so do the keys and values of the cache: a new token costs a few
//! dozen kernel launches and one read back, the scores of the last position.
//! Each one-row product runs as a split matrix-vector kernel, which reads the
//! weights at the memory's full speed (the tiled product would leave most of
//! the GPU idle on a single row).

use std::sync::Arc;

use super::{Cache, GptView, Head};
use crate::Result;
use crate::autograd::{Graph, Unary};
use crate::gpu::{Buf, download, kernels as k, upload_u32};

/// The widest attention head [`k::attend_cached`] takes.
const MAX_HEAD: usize = 256;

/// Whether inference can run on the GPU: every weight lives there and fits
/// in a buffer, and the heads are narrow enough.
pub(super) fn ready(g: &Graph, v: &GptView, c: usize) -> bool {
    if !crate::gpu::available() {
        return false;
    }
    let mut ids = vec![v.wte];
    ids.extend(v.wpe);
    for b in &v.blocks {
        if b.attn.heads == 0 || c / b.attn.heads > MAX_HEAD {
            return false;
        }
        ids.extend(b.tensors().into_iter().map(|t| t.1));
    }
    if let Some((gm, bt, _)) = v.ln_f {
        ids.extend([gm, bt]);
    }
    match v.head {
        Head::Tied(w) => ids.push(w),
        Head::Linear(w, b) => ids.extend(std::iter::once(w).chain(b)),
    }
    let max = crate::gpu::max_elems();
    ids.iter().all(|&id| g.value(id).is_ok_and(|t| t.is_gpu() && t.numel() > 0 && t.numel() <= max))
}

/// Key and value buffers [heads, cap, d] for each of `blocks` blocks of width `c`.
pub(super) fn cache(blocks: usize, c: usize, cap: usize) -> (Vec<Arc<Buf>>, Vec<Arc<Buf>>) {
    (0..blocks).map(|_| (crate::gpu::alloc_buf(cap * c), crate::gpu::alloc_buf(cap * c))).unzip()
}

/// `x` [m, kd] times `wt` [kd, n] plus `bias`, then GELU (`gelu`) and `res` added.
#[allow(clippy::too_many_arguments)]
fn linear(x: &Buf, m: usize, kd: usize, n: usize, wt: &Buf, bias: &Buf, gelu: bool, res: Option<&Buf>) -> Arc<Buf> {
    if m == 1 {
        return k::gemv(x, wt, bias, kd, n, gelu, res);
    }
    let mut y = k::matmul_bias(x, wt, bias, m, kd, n, false);
    if gelu {
        let (op, a, b) = Unary::Gelu.code();
        y = k::unary(&y, m * n, op, a, b);
    }
    match res {
        Some(r) => k::binary(r, &y, m * n, 0, 1.0, 0, None),
        None => y,
    }
}

/// [`super::infer`] on the GPU; `ids` are already checked against the
/// vocabulary, the positions and the cache.
pub(super) fn infer(g: &Graph, v: &GptView, dims: (usize, usize), ids: &[u32], cache: &mut Cache, all: bool) -> Result<Vec<f32>> {
    let (c, out_size) = dims;
    let buf = |id: usize| -> Result<&Buf> { Ok(&**g.value(id)?.buf()) };
    let (t, past, cap) = (ids.len(), cache.len, cache.cap);
    let wpe = v.wpe.map(buf).transpose()?;
    let mut h = k::embed(&upload_u32(ids), buf(v.wte)?, wpe, t, c, past);
    for (li, b) in v.blocks.iter().enumerate() {
        let heads = b.attn.heads;
        let d = c / heads;
        let (a, _) = k::layer_norm(&h, buf(b.ln1.0)?, buf(b.ln1.1)?, t, c, b.eps);
        let qkv = linear(&a, t, c, 3 * c, buf(b.attn.qkv_w)?, buf(b.attn.qkv_b)?, false, None);
        let (kc, vc) = (&cache.gk[li], &cache.gv[li]);
        k::kv_append(&qkv, kc, vc, t, c, d, cap, past);
        let y = k::attend_cached(&qkv, kc, vc, t, heads, d, cap, past, 1.0 / (d as f32).sqrt());
        h = linear(&y, t, c, c, buf(b.attn.proj_w)?, buf(b.attn.proj_b)?, false, Some(&h));
        let (a, _) = k::layer_norm(&h, buf(b.ln2.0)?, buf(b.ln2.1)?, t, c, b.eps);
        let f = linear(&a, t, c, 4 * c, buf(b.fc_w)?, buf(b.fc_b)?, true, None);
        h = linear(&f, t, 4 * c, c, buf(b.proj_w)?, buf(b.proj_b)?, false, Some(&h));
    }
    cache.len += t;
    let hn = match v.ln_f {
        Some((gm, bt, eps)) => k::layer_norm(&h, buf(gm)?, buf(bt)?, t, c, eps).0,
        None => h,
    };
    let (w, bias) = match v.head {
        Head::Tied(w) => (buf(w)?, None),
        Head::Linear(w, b) => (buf(w)?, b.map(buf).transpose()?),
    };
    let scores = if all && t > 1 {
        let y = k::matmul(&hn, w, 1, t, c, out_size, false, true, 0, 0);
        match bias {
            Some(bv) => k::binary(&y, bv, t * out_size, 0, 1.0, 3, Some((&[t, out_size], &[out_size, 1], &[0, 1]))),
            None => y,
        }
    } else {
        k::gemv_t(&hn, (t - 1) * c, w, bias, c, out_size)
    };
    Ok(download(&scores))
}
