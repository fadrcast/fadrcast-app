// SPDX-License-Identifier: AGPL-3.0-only
//! Heavy work behind the radio: it runs on the same processors, and must not take them from what is on air.

use std::sync::{Condvar, Mutex, OnceLock, PoisonError};

/// Priority of this work, from 0 (that of everything else) to 19 (only when nothing else asks).
const NICENESS: i32 = 10;

/// Places left, half of the processors in all: a scan, podcasts and remote files would otherwise add up.
struct Places {
    left: Mutex<usize>,
    freed: Condvar,
}

impl Places {
    fn shared() -> &'static Self {
        static PLACES: OnceLock<Places> = OnceLock::new();
        PLACES.get_or_init(|| {
            let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
            Places { left: Mutex::new((cores / 2).max(1)), freed: Condvar::new() }
        })
    }
}

/// Given back even when the work panics.
struct Place(&'static Places);

impl Place {
    fn wait() -> Self {
        let places = Places::shared();
        let left = places.left.lock().unwrap_or_else(PoisonError::into_inner);
        let mut left = places.freed.wait_while(left, |left| *left == 0).unwrap_or_else(PoisonError::into_inner);
        *left -= 1;
        Self(places)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        *self.0.left.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.0.freed.notify_one();
    }
}

/// Do this work when there is a place for it, on a thread of low priority. Blocks until it is done.
pub(crate) fn run<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    let _place = Place::wait();
    std::thread::scope(|scope| {
        let thread = scope.spawn(|| {
            // A thread of its own: an ordinary process may lower its priority, never raise it back.
            #[cfg(target_os = "linux")]
            let _ = rustix::process::setpriority_process(None, NICENESS);
            work()
        });
        thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[test]
    fn no_more_work_at_once_than_there_are_places() {
        let places = (std::thread::available_parallelism().unwrap().get() / 2).max(1);
        let (running, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        std::thread::scope(|scope| {
            for _ in 0..places * 3 {
                scope.spawn(|| {
                    run(|| {
                        most.fetch_max(running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(20));
                        running.fetch_sub(1, Ordering::SeqCst);
                    });
                });
            }
        });
        assert!(most.load(Ordering::SeqCst) <= places);
    }

    #[test]
    fn work_that_panics_gives_its_place_back() {
        for _ in 0..64 {
            assert!(std::panic::catch_unwind(|| run(|| panic!("broken file"))).is_err());
        }
        assert_eq!(run(|| 1), 1);
    }
}
