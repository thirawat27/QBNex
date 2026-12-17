//! Work on the functions of a large program, shared among threads while it loads.

/// Below this many instructions starting threads costs more than it saves.
const MIN_INSTS: usize = 20_000;

/// Threads worth using for a program of `insts` instructions (1: only this one).
pub fn threads(insts: usize) -> usize {
    if cfg!(target_arch = "wasm32") || insts < MIN_INSTS {
        return 1;
    }
    std::thread::available_parallelism().map_or(1, |n| n.get()).min(8)
}

/// `job(0)`, `job(1)`, ... `job(n - 1)` in that order, done on several threads when the
/// program has enough instructions (`insts`). Each job must stand on its own.
pub fn map<T: Send>(n: usize, insts: usize, job: impl Fn(usize) -> T + Sync) -> Vec<T> {
    #[cfg(target_arch = "wasm32")]
    let _ = insts;
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let threads = threads(insts).min(n);
        if threads > 1 {
            let next = AtomicUsize::new(0);
            let work = || {
                let mut done = Vec::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= n {
                        return done;
                    }
                    done.push((i, job(i)));
                }
            };
            // (a thread that cannot be started leaves its share to the others: this
            // thread works too)
            let mut all = std::thread::scope(|s| {
                let hs: Vec<_> = (1..threads).filter_map(|_| std::thread::Builder::new().spawn_scoped(s, work).ok()).collect();
                let mut all = work();
                for h in hs {
                    all.extend(h.join().unwrap_or_else(|p| std::panic::resume_unwind(p)));
                }
                all
            });
            all.sort_unstable_by_key(|x| x.0);
            return all.into_iter().map(|x| x.1).collect();
        }
    }
    (0..n).map(job).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn keeps_the_order() {
        for insts in [0, super::MIN_INSTS] {
            assert_eq!(super::map(1000, insts, |i| i * 3), (0..1000).map(|i| i * 3).collect::<Vec<_>>());
        }
    }
}
