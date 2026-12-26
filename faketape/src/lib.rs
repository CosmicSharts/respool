//! Pretend tapes, where the truth is known.
//!
//! A clean film goes in. Each half-picture is cut out of it the way a camcorder does, then damaged the way
//! tape does: less detail, smeared and shifted colour, noise, lines that wobble, white streaks, torn lines at
//! the bottom, faded colour. Every kind of damage can be switched on alone.

pub mod measure;
pub mod pipe;
pub mod rng;
pub mod tape;

pub use tape::{Damage, Format, Standard, Tape};

/// Runs `f(i)` for `0..n` on several threads and returns the results in order.
pub fn spread<T: Send>(n: usize, threads: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out: std::sync::Mutex<Vec<Option<T>>> = std::sync::Mutex::new((0..n).map(|_| None).collect());
    std::thread::scope(|s| {
        for _ in 0..threads.min(n).max(1) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= n {
                        break;
                    }
                    let v = f(i);
                    out.lock().unwrap()[i] = Some(v);
                }
            });
        }
    });
    out.into_inner().unwrap().into_iter().map(|v| v.unwrap()).collect()
}
