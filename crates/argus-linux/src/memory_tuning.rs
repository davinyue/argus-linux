//! Process-wide allocator tuning and throttled glibc heap trimming.

#[cfg(any(test, all(target_os = "linux", target_env = "gnu")))]
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;
#[cfg(any(test, all(target_os = "linux", target_env = "gnu")))]
use std::time::Instant;

#[cfg(all(target_os = "linux", target_env = "gnu"))]
const DEFAULT_ARENA_MAX: libc::c_int = 2;
#[cfg(all(target_os = "linux", target_env = "gnu"))]
// Let transient renderer and history buffers be unmapped independently of
// long-lived allocations in the same arena when a window closes.
const DEFAULT_MMAP_THRESHOLD: libc::c_int = 16 * 1024;
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const DEFAULT_TRIM_THRESHOLD: libc::c_int = 128 * 1024;
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const DEFAULT_TOP_PAD: libc::c_int = 64 * 1024;

const THREAD_ENV_DEFAULTS: [(&str, &str); 3] = [
    ("LP_NUM_THREADS", "2"),
    ("RAYON_NUM_THREADS", "2"),
    ("GPUI_WORKER_THREADS", "4"),
];

fn missing_thread_env_defaults(
    mut is_set: impl FnMut(&str) -> bool,
) -> Vec<(&'static str, &'static str)> {
    THREAD_ENV_DEFAULTS
        .iter()
        .copied()
        .filter(|(key, _)| !is_set(key))
        .collect()
}

#[cfg(not(test))]
fn init_thread_env_defaults() {
    for (key, value) in missing_thread_env_defaults(|key| std::env::var_os(key).is_some()) {
        // SAFETY: Called once at the very start of main() before spawning any threads,
        // so mutating process environment variables has no concurrent readers or writers.
        unsafe {
            std::env::set_var(key, value);
        }
    }
}

#[cfg(any(test, all(target_os = "linux", target_env = "gnu")))]
static ORIGIN: OnceLock<Instant> = OnceLock::new();
#[cfg(any(test, all(target_os = "linux", target_env = "gnu")))]
static LAST_TRIM_MS: AtomicU64 = AtomicU64::new(0);

#[cfg(any(test, all(target_os = "linux", target_env = "gnu")))]
fn elapsed_ms() -> u64 {
    ORIGIN
        .get_or_init(Instant::now)
        .elapsed()
        .as_millis()
        .min(u128::from(u64::MAX)) as u64
}

#[cfg(any(test, all(target_os = "linux", target_env = "gnu")))]
fn should_trim(last_trim_ms: &AtomicU64, now_ms: u64, min_ms: u64) -> bool {
    let store_ms = now_ms.max(1);
    loop {
        let prev = last_trim_ms.load(Ordering::Relaxed);
        if prev != 0 && now_ms.saturating_sub(prev) < min_ms {
            return false;
        }
        if last_trim_ms
            .compare_exchange_weak(prev, store_ms, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            return true;
        }
    }
}

/// Applies glibc allocator tuning and runtime thread-cap defaults before spawning worker threads.
pub fn init_allocator() {
    #[cfg(not(test))]
    init_thread_env_defaults();
    #[cfg(any(test, all(target_os = "linux", target_env = "gnu")))]
    let _ = ORIGIN.get_or_init(Instant::now);
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        if std::env::var_os("MALLOC_ARENA_MAX").is_none() {
            // SAFETY: Called once at the very start of main() before spawning any threads,
            // configuring glibc's maximum arena count to curb per-thread heap bloat.
            unsafe {
                libc::mallopt(libc::M_ARENA_MAX, DEFAULT_ARENA_MAX);
            }
        }
        // SAFETY: Called once at the very start of main() before spawning any threads,
        // bounding glibc's mmap, trim, and top-pad thresholds to return free pages promptly.
        unsafe {
            if std::env::var_os("MALLOC_MMAP_THRESHOLD_").is_none() {
                libc::mallopt(libc::M_MMAP_THRESHOLD, DEFAULT_MMAP_THRESHOLD);
            }
            libc::mallopt(libc::M_TRIM_THRESHOLD, DEFAULT_TRIM_THRESHOLD);
            libc::mallopt(libc::M_TOP_PAD, DEFAULT_TOP_PAD);
        }
    }
}

/// Immediately asks glibc to release free heap pages back to the kernel.
pub fn trim_now() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        LAST_TRIM_MS.store(elapsed_ms().max(1), Ordering::Relaxed);
        // SAFETY: malloc_trim(0) is a thread-safe glibc call that returns free top-of-heap
        // pages across arenas back to the operating system.
        unsafe {
            libc::malloc_trim(0);
        }
    }
}

/// Releases free heap pages at most once per `min_interval`, returning `true` when executed.
pub fn trim_throttled(min_interval: Duration) -> bool {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        let min_ms = min_interval.as_millis().min(u128::from(u64::MAX)) as u64;
        if should_trim(&LAST_TRIM_MS, elapsed_ms(), min_ms) {
            // SAFETY: malloc_trim(0) is a thread-safe glibc call that returns free top-of-heap
            // pages across arenas back to the operating system.
            unsafe {
                libc::malloc_trim(0);
            }
            true
        } else {
            false
        }
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    {
        let _ = min_interval;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_trim_respects_throttle_window() {
        let last = AtomicU64::new(0);
        assert!(should_trim(&last, 100, 5_000));
        assert!(!should_trim(&last, 200, 5_000));
        assert!(!should_trim(&last, 5_099, 5_000));
        assert!(should_trim(&last, 5_100, 5_000));
        assert!(!should_trim(&last, 5_100, 5_000));
        assert!(should_trim(&last, 5_100, 0));
    }

    #[test]
    fn should_trim_handles_zero_timestamp_on_first_call() {
        let last = AtomicU64::new(0);
        assert!(should_trim(&last, 0, 5_000));
        assert!(!should_trim(&last, 1_000, 5_000));
        assert!(should_trim(&last, 5_001, 5_000));
    }

    #[test]
    fn allocator_init_and_trim_now_do_not_panic() {
        init_allocator();
        trim_now();
    }

    #[test]
    fn thread_env_defaults_only_fill_unset_keys() {
        let all_missing = missing_thread_env_defaults(|_| false);
        assert_eq!(
            all_missing,
            vec![
                ("LP_NUM_THREADS", "2"),
                ("RAYON_NUM_THREADS", "2"),
                ("GPUI_WORKER_THREADS", "4"),
            ]
        );

        let user_overridden = missing_thread_env_defaults(|key| key == "LP_NUM_THREADS");
        assert_eq!(
            user_overridden,
            vec![("RAYON_NUM_THREADS", "2"), ("GPUI_WORKER_THREADS", "4")]
        );

        let all_set = missing_thread_env_defaults(|_| true);
        assert!(all_set.is_empty());
    }
}
