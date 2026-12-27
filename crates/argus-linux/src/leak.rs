use std::collections::{HashMap, HashSet, VecDeque};

const MAX_WINDOW_SAMPLES: usize = 12;

const FD_MIN_SAMPLES: usize = 6;
const FD_JUMP_MIN_SAMPLES: usize = 4;
const FD_MIN_CURRENT: u64 = 128;
const FD_MIN_DELTA: u64 = 64;
const FD_JUMP_DELTA: u64 = 256;
const FD_MIN_STRICT_INCREASES: usize = 4;

const ZOMBIE_THRESHOLD: usize = 8;
const CHILD_MIN_SAMPLES: usize = 5;
const CHILD_MIN_CURRENT: usize = 20;
const CHILD_MIN_DELTA: usize = 12;
const CHILD_MIN_STRICT_INCREASES: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeakAlert {
    pub fd_leak: Option<(u64, u64)>,
    pub child_leak: Option<(usize, usize)>,
}

impl LeakAlert {
    pub fn any(&self) -> bool {
        self.fd_leak.is_some() || self.child_leak.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeakRow {
    pub pid: u32,
    pub start: u64,
    pub parent: Option<u64>,
    pub fds: Option<u64>,
    pub is_zombie: bool,
}

#[derive(Clone, Copy, Debug)]
struct SamplePoint {
    fds: Option<u64>,
    children: usize,
    zombies: usize,
}

#[derive(Default)]
pub struct LeakTracker {
    history: HashMap<(u32, u64), VecDeque<SamplePoint>>,
    alerts: HashMap<(u32, u64), LeakAlert>,
}

fn step_stats<I>(mut values: I) -> (usize, usize, usize)
where
    I: Iterator<Item = u64>,
{
    let Some(mut prev) = values.next() else {
        return (0, 0, 0);
    };
    let mut steps = 0;
    let mut non_decreasing = 0;
    let mut strictly_increasing = 0;
    for cur in values {
        steps += 1;
        if cur >= prev {
            non_decreasing += 1;
        }
        if cur > prev {
            strictly_increasing += 1;
        }
        prev = cur;
    }
    (steps, non_decreasing, strictly_increasing)
}

fn detect_fd_leak(window: &VecDeque<SamplePoint>, current_fds: Option<u64>) -> Option<(u64, u64)> {
    let last = current_fds?;
    if last < FD_MIN_CURRENT {
        return None;
    }
    let samples: Vec<u64> = window.iter().filter_map(|point| point.fds).collect();
    if samples.len() < FD_JUMP_MIN_SAMPLES {
        return None;
    }
    let first = samples[0];
    let delta = last.checked_sub(first)?;
    let (steps, non_decreasing, strictly_increasing) = step_stats(samples.iter().copied());
    if steps == 0 || non_decreasing * 4 < steps * 3 {
        return None;
    }

    let steady_leak = samples.len() >= FD_MIN_SAMPLES
        && delta >= FD_MIN_DELTA
        && strictly_increasing >= FD_MIN_STRICT_INCREASES;
    let sustained_jump = samples.len() >= FD_JUMP_MIN_SAMPLES
        && delta >= FD_JUMP_DELTA
        && strictly_increasing >= 2
        && last > samples[samples.len() / 2];
    (steady_leak || sustained_jump).then_some((last, delta))
}

fn detect_child_leak(window: &VecDeque<SamplePoint>) -> Option<(usize, usize)> {
    let latest = window.back()?;
    let current_children = latest.children;
    let current_zombies = latest.zombies;
    if current_zombies >= ZOMBIE_THRESHOLD {
        return Some((current_children, current_zombies));
    }
    if window.len() < CHILD_MIN_SAMPLES || current_children < CHILD_MIN_CURRENT {
        return None;
    }
    let first = window.front()?.children;
    let delta = current_children.checked_sub(first)?;
    if delta < CHILD_MIN_DELTA {
        return None;
    }
    let (steps, non_decreasing, strictly_increasing) =
        step_stats(window.iter().map(|point| point.children as u64));
    if steps > 0
        && non_decreasing * 4 >= steps * 3
        && strictly_increasing >= CHILD_MIN_STRICT_INCREASES
    {
        Some((current_children, current_zombies))
    } else {
        None
    }
}

impl LeakTracker {
    pub fn update(&mut self, rows: &[LeakRow]) {
        self.alerts.clear();
        if rows.is_empty() {
            self.history.clear();
            return;
        }

        let mut child_counts: HashMap<u32, (usize, usize)> = HashMap::new();
        for row in rows {
            let Some(ppid) = row
                .parent
                .and_then(|p| u32::try_from(p).ok())
                .filter(|&p| p > 0 && p != row.pid)
            else {
                continue;
            };
            let entry = child_counts.entry(ppid).or_default();
            entry.0 += 1;
            if row.is_zombie {
                entry.1 += 1;
            }
        }

        let mut active_ids = HashSet::with_capacity(rows.len());
        for row in rows {
            let id = (row.pid, row.start);
            active_ids.insert(id);
            let (children, zombies) = child_counts.get(&row.pid).copied().unwrap_or((0, 0));

            let window = self
                .history
                .entry(id)
                .or_insert_with(|| VecDeque::with_capacity(MAX_WINDOW_SAMPLES));
            if window.len() == MAX_WINDOW_SAMPLES {
                window.pop_front();
            }
            window.push_back(SamplePoint {
                fds: row.fds,
                children,
                zombies,
            });

            let alert = LeakAlert {
                fd_leak: detect_fd_leak(window, row.fds),
                child_leak: detect_child_leak(window),
            };
            if alert.any() {
                self.alerts.insert(id, alert);
            }
        }

        self.history.retain(|id, _| active_ids.contains(id));
    }

    pub fn alert(&self, id: (u32, u64)) -> Option<LeakAlert> {
        self.alerts.get(&id).copied()
    }

    #[cfg(test)]
    pub fn clear(&mut self) {
        self.history.clear();
        self.alerts.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(
        pid: u32,
        start: u64,
        parent: Option<u64>,
        fds: Option<u64>,
        is_zombie: bool,
    ) -> LeakRow {
        LeakRow {
            pid,
            start,
            parent,
            fds,
            is_zombie,
        }
    }

    #[test]
    fn stable_high_fd_count_does_not_alert() {
        let mut tracker = LeakTracker::default();
        let id = (100, 10);
        for _ in 0..8 {
            tracker.update(&[row(100, 10, Some(1), Some(512), false)]);
        }
        assert_eq!(tracker.alert(id), None);
    }

    #[test]
    fn oscillating_fd_count_does_not_alert() {
        let mut tracker = LeakTracker::default();
        let id = (101, 20);
        for fds in [100, 400, 100, 400, 100, 400, 100, 400] {
            tracker.update(&[row(101, 20, Some(1), Some(fds), false)]);
        }
        assert_eq!(tracker.alert(id), None);
    }

    #[test]
    fn steady_fd_leak_alerts_with_current_and_delta() {
        let mut tracker = LeakTracker::default();
        let id = (102, 30);
        for fds in [100, 115, 130, 145, 160] {
            tracker.update(&[row(102, 30, Some(1), Some(fds), false)]);
            assert_eq!(tracker.alert(id), None);
        }
        tracker.update(&[row(102, 30, Some(1), Some(175), false)]);
        assert_eq!(
            tracker.alert(id),
            Some(LeakAlert {
                fd_leak: Some((175, 75)),
                child_leak: None,
            })
        );
    }

    #[test]
    fn sustained_fd_jump_alerts_across_four_samples() {
        let mut tracker = LeakTracker::default();
        let id = (103, 40);
        for fds in [30, 150, 260, 350] {
            tracker.update(&[row(103, 40, Some(1), Some(fds), false)]);
        }
        assert_eq!(
            tracker.alert(id),
            Some(LeakAlert {
                fd_leak: Some((350, 320)),
                child_leak: None,
            })
        );
    }

    #[test]
    fn one_shot_startup_fd_spike_does_not_alert() {
        let mut tracker = LeakTracker::default();
        let id = (104, 41);
        for fds in [30, 300, 300, 300, 300, 300] {
            tracker.update(&[row(104, 41, Some(1), Some(fds), false)]);
            assert_eq!(tracker.alert(id), None);
        }
    }

    #[test]
    fn zombie_accumulation_alerts_immediately() {
        let mut tracker = LeakTracker::default();
        let parent_id = (200, 50);
        let mut snapshot = vec![row(200, 50, Some(1), Some(16), false)];
        for child_pid in 201..=208 {
            snapshot.push(row(
                child_pid,
                60 + u64::from(child_pid),
                Some(200),
                None,
                true,
            ));
        }
        snapshot.push(row(209, 99, Some(200), Some(8), false));

        tracker.update(&snapshot);
        assert_eq!(
            tracker.alert(parent_id),
            Some(LeakAlert {
                fd_leak: None,
                child_leak: Some((9, 8)),
            })
        );
    }

    #[test]
    fn steady_child_spawning_leak_alerts() {
        let mut tracker = LeakTracker::default();
        let parent_id = (300, 70);
        let counts = [8, 12, 16, 20, 24];
        for (tick, &count) in counts.iter().enumerate() {
            let mut snapshot = vec![row(300, 70, Some(1), Some(24), false)];
            for i in 0..count {
                snapshot.push(row(
                    1000 + i as u32,
                    100 + i as u64,
                    Some(300),
                    Some(4),
                    false,
                ));
            }
            tracker.update(&snapshot);
            if tick < 4 {
                assert_eq!(tracker.alert(parent_id), None);
            } else {
                assert_eq!(
                    tracker.alert(parent_id),
                    Some(LeakAlert {
                        fd_leak: None,
                        child_leak: Some((24, 0)),
                    })
                );
            }
        }
    }

    #[test]
    fn evicts_exited_and_reused_pids() {
        let mut tracker = LeakTracker::default();
        let old_id = (400, 100);
        for fds in [100, 120, 140, 160, 180, 200] {
            tracker.update(&[row(400, 100, Some(1), Some(fds), false)]);
        }
        assert!(tracker.alert(old_id).is_some());

        // Same PID with a new start timestamp represents PID reuse.
        let new_id = (400, 200);
        tracker.update(&[row(400, 200, Some(1), Some(150), false)]);
        assert_eq!(tracker.alert(old_id), None);
        assert_eq!(tracker.alert(new_id), None);
        assert!(!tracker.history.contains_key(&old_id));
        assert_eq!(tracker.history.len(), 1);

        // Process exit removes remaining history.
        tracker.update(&[]);
        assert!(tracker.history.is_empty());
        assert_eq!(tracker.alert(new_id), None);
    }

    #[test]
    fn clear_resets_history_and_alerts() {
        let mut tracker = LeakTracker::default();
        for fds in [100, 120, 140, 160, 180, 200] {
            tracker.update(&[row(500, 1, Some(1), Some(fds), false)]);
        }
        assert!(tracker.alert((500, 1)).is_some());
        tracker.clear();
        assert_eq!(tracker.alert((500, 1)), None);
        assert!(tracker.history.is_empty());
    }
}
