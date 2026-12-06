//! Recycled storage for large tensors.
//!
//! A training step makes and drops the same large buffers again and again. The
//! system allocator hands each one back to the OS, so the next one starts as
//! fresh pages that fault in (and are zeroed by the OS) one by one, which on
//! the CPU costs more than the arithmetic of a simple elementwise operation.
//! Buffers of at least [`MIN`] values go back here instead when a tensor drops
//! and are handed out again, up to [`MAX_BYTES`] in all.

use std::collections::HashMap;
use std::sync::Mutex;

/// Buffers smaller than this many values use the allocator directly (the
/// system heap keeps blocks that small itself).
pub const MIN: usize = 1 << 17;
/// The most memory the pool keeps.
pub const MAX_BYTES: usize = if usize::BITS >= 64 { 1 << 32 } else { 1 << 29 };

struct Pool {
    free: HashMap<usize, Vec<Vec<f32>>>,
    bytes: usize,
}

static POOL: Mutex<Option<Pool>> = Mutex::new(None);

/// The size class of `n`: quarter steps between powers of two, rounded up
/// (`up`) or down.
fn class(n: usize, up: bool) -> usize {
    let e = usize::BITS - 1 - n.leading_zeros();
    let step = 1usize << e.saturating_sub(2);
    if up { n.div_ceil(step) * step } else { n / step * step }
}

/// An empty vector with room for at least `n` values.
pub fn take(n: usize) -> Vec<f32> {
    if n < MIN {
        return Vec::with_capacity(n);
    }
    let key = class(n, true);
    let found = POOL.lock().ok().and_then(|mut p| {
        let p = p.as_mut()?;
        let v = p.free.get_mut(&key)?.pop()?;
        p.bytes -= v.capacity() * 4;
        Some(v)
    });
    match found {
        Some(mut v) => {
            v.clear();
            v
        }
        None => Vec::with_capacity(key),
    }
}

/// A vector of `n` values whose contents are unspecified (old values of a
/// recycled buffer, or zeros): for outputs that are overwritten in full.
pub fn dirty(n: usize) -> Vec<f32> {
    if n < MIN {
        return vec![0.0; n];
    }
    let key = class(n, true);
    let found = POOL.lock().ok().and_then(|mut p| {
        let p = p.as_mut()?;
        let v = p.free.get_mut(&key)?.pop()?;
        p.bytes -= v.capacity() * 4;
        Some(v)
    });
    let mut v = found.unwrap_or_else(|| Vec::with_capacity(key));
    if v.len() >= n {
        v.truncate(n);
    } else {
        v.resize(n, 0.0);
    }
    v
}

/// A vector of `n` zeros.
pub fn zeroed(n: usize) -> Vec<f32> {
    if n < MIN {
        return vec![0.0; n];
    }
    let mut v = dirty(n);
    v.fill(0.0);
    v
}

/// Takes back a buffer that is no longer used.
pub fn give(v: Vec<f32>) {
    let cap = v.capacity();
    if cap < MIN {
        return;
    }
    let Ok(mut p) = POOL.lock() else { return };
    let p = p.get_or_insert_with(|| Pool { free: HashMap::new(), bytes: 0 });
    if p.bytes + cap * 4 > MAX_BYTES {
        return;
    }
    p.bytes += cap * 4;
    p.free.entry(class(cap, false)).or_default().push(v);
}

/// Hands every kept buffer back to the system.
pub fn clear() {
    if let Ok(mut p) = POOL.lock() {
        *p = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_cover_the_request() {
        for n in [MIN, MIN + 1, 3 * MIN / 2 + 7, 1 << 20, (1 << 20) + 5, 12_345_678] {
            let up = class(n, true);
            assert!(up >= n && up < n + n / 4 + 1, "{n} -> {up}");
            assert!(class(up, false) == up);
        }
        let v = dirty(MIN + 3);
        assert_eq!(v.len(), MIN + 3);
        give(v);
        let w = take(MIN + 1);
        assert!(w.capacity() > MIN && w.is_empty());
    }
}
