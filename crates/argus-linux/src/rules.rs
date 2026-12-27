//! Automatic process priority and efficiency-mode rules for Linux.
use crate::sample::Row;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
};

/// CPU scheduling priority mapped to Linux `nice` values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessPriority {
    #[default]
    Unchanged,
    Low,
    BelowNormal,
    Normal,
    AboveNormal,
    High,
}

impl ProcessPriority {
    pub const ALL: [Self; 6] = [
        Self::Unchanged,
        Self::Low,
        Self::BelowNormal,
        Self::Normal,
        Self::AboveNormal,
        Self::High,
    ];

    /// Target POSIX `nice` value (`-20` highest .. `+19` lowest).
    pub const fn nice_value(self) -> Option<i32> {
        match self {
            Self::Unchanged => None,
            Self::Low => Some(15),
            Self::BelowNormal => Some(5),
            Self::Normal => Some(0),
            Self::AboveNormal => Some(-5),
            Self::High => Some(-10),
        }
    }
}

fn default_true() -> bool {
    true
}

fn deserialize_priority<'de, D>(deserializer: D) -> Result<ProcessPriority, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some("unchanged") => ProcessPriority::Unchanged,
        Some("low") => ProcessPriority::Low,
        Some("below_normal") => ProcessPriority::BelowNormal,
        Some("normal") => ProcessPriority::Normal,
        Some("above_normal") => ProcessPriority::AboveNormal,
        Some("high") => ProcessPriority::High,
        _ => ProcessPriority::Unchanged,
    })
}

/// Persistent rule applied automatically to matching processes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProcessRule {
    pub pattern: String,
    #[serde(default, deserialize_with = "deserialize_priority")]
    pub priority: ProcessPriority,
    #[serde(default)]
    pub efficiency_mode: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl Default for ProcessRule {
    fn default() -> Self {
        Self {
            pattern: String::new(),
            priority: ProcessPriority::BelowNormal,
            efficiency_mode: false,
            enabled: true,
        }
    }
}

impl ProcessRule {
    pub fn normalize_pattern(raw: &str) -> Option<String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.len() > 128 || trimmed.chars().any(char::is_control) {
            return None;
        }
        Some(trimmed.to_owned())
    }

    pub fn new(pattern: String) -> Self {
        Self {
            pattern,
            priority: ProcessPriority::BelowNormal,
            efficiency_mode: false,
            enabled: true,
        }
    }

    pub fn is_effective(&self) -> bool {
        self.enabled && (self.efficiency_mode || self.priority != ProcessPriority::Unchanged)
    }

    /// Matches a process name or executable path (case-insensitive).
    pub fn matches(&self, name: &str, executable: &str) -> bool {
        let needle = self.pattern.trim();
        if needle.is_empty() {
            return false;
        }
        if name.eq_ignore_ascii_case(needle) {
            return true;
        }
        let clean_exe = executable
            .trim()
            .strip_suffix(" (deleted)")
            .unwrap_or(executable.trim());
        if clean_exe.is_empty() {
            return false;
        }
        if needle.contains('/') {
            clean_exe.eq_ignore_ascii_case(needle)
        } else {
            Path::new(clean_exe)
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|base| base.eq_ignore_ascii_case(needle))
        }
    }
}

/// Lightweight task descriptor sent to background execution for rule application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleTarget {
    pub pid: u32,
    pub start: u64,
    pub priority: ProcessPriority,
    pub efficiency_mode: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RuleBatchOutcome {
    pub applied: usize,
    pub permission_denied: usize,
    pub failed: usize,
}

/// Tracks which `(pid, start_time)` processes have already received the current rule revision.
#[derive(Default)]
pub struct RuleEngine {
    revision: u64,
    applied: HashMap<(u32, u64), u64>,
    pub last_permission_denied: usize,
}

impl RuleEngine {
    pub fn bump_revision(&mut self) -> u64 {
        self.revision = self.revision.wrapping_add(1);
        self.applied.clear();
        self.last_permission_denied = 0;
        self.revision
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Collects newly matched processes that need rule application and prunes exited PIDs.
    pub fn collect_pending(&mut self, rows: &[Row], rules: &[ProcessRule]) -> Vec<RuleTarget> {
        let self_pid = std::process::id();
        let mut alive = HashSet::with_capacity(rows.len());
        let mut pending = Vec::new();
        let effective_rules: Vec<&ProcessRule> =
            rules.iter().filter(|r| r.is_effective()).collect();

        for row in rows {
            let key = (row.pid, row.start);
            alive.insert(key);
            if effective_rules.is_empty() || row.pid <= 1 || row.pid == self_pid {
                continue;
            }
            if self.applied.get(&key).copied() == Some(self.revision) {
                continue;
            }
            if let Some(rule) = effective_rules
                .iter()
                .find(|r| r.matches(&row.name, &row.executable))
            {
                self.applied.insert(key, self.revision);
                pending.push(RuleTarget {
                    pid: row.pid,
                    start: row.start,
                    priority: rule.priority,
                    efficiency_mode: rule.efficiency_mode,
                });
            }
        }
        self.applied.retain(|k, _| alive.contains(k));
        pending
    }
}

/// Counts live running processes currently matching a given rule.
pub fn count_matching_processes(rows: &[Row], rule: &ProcessRule) -> usize {
    let self_pid = std::process::id();
    rows.iter()
        .filter(|r| r.pid > 1 && r.pid != self_pid && rule.matches(&r.name, &r.executable))
        .count()
}

fn verify_process_start(pid: u32, expected_start: u64) -> bool {
    let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    let Some((_, rest)) = stat.rsplit_once(')') else {
        return false;
    };
    rest.split_whitespace()
        .nth(19)
        .and_then(|s| s.parse::<u64>().ok())
        == Some(expected_start)
}

fn list_task_tids(pid: u32) -> Vec<u32> {
    let mut tids = Vec::new();
    if let Ok(entries) = fs::read_dir(format!("/proc/{pid}/task")) {
        for entry in entries.flatten() {
            if let Some(tid) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.parse::<u32>().ok())
            {
                tids.push(tid);
            }
        }
    }
    if tids.is_empty() {
        tids.push(pid);
    }
    tids
}

fn set_nice_for_tid(tid: u32, nice: i32) -> Result<(), i32> {
    // SAFETY: `setpriority` takes plain integer arguments and sets errno on failure.
    let rc = unsafe { libc::setpriority(libc::PRIO_PROCESS, tid, nice) };
    if rc == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().raw_os_error().unwrap_or(0))
    }
}

fn set_idle_ioprio_for_tid(tid: u32) -> Result<(), i32> {
    const IOPRIO_WHO_PROCESS: libc::c_int = 1;
    const IOPRIO_CLASS_IDLE: libc::c_int = 3;
    const IOPRIO_CLASS_BE: libc::c_int = 2;
    const IOPRIO_CLASS_SHIFT: u32 = 13;

    let idle_val = IOPRIO_CLASS_IDLE << IOPRIO_CLASS_SHIFT;
    // SAFETY: Linux `SYS_ioprio_set` accepts `(which, who, ioprio)` integers.
    let rc = unsafe {
        libc::syscall(
            libc::SYS_ioprio_set,
            IOPRIO_WHO_PROCESS,
            tid as libc::c_int,
            idle_val,
        )
    };
    if rc == 0 {
        return Ok(());
    }
    // Fallback to lowest Best-Effort I/O priority (class 2, level 7) if IDLE is restricted.
    let low_be_val = (IOPRIO_CLASS_BE << IOPRIO_CLASS_SHIFT) | 7;
    // SAFETY: Same Linux syscall with best-effort class 2, level 7.
    let rc2 = unsafe {
        libc::syscall(
            libc::SYS_ioprio_set,
            IOPRIO_WHO_PROCESS,
            tid as libc::c_int,
            low_be_val,
        )
    };
    if rc2 == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().raw_os_error().unwrap_or(0))
    }
}

/// Applies CPU nice priority and/or Linux efficiency mode (nice +19 + idle I/O) to target processes.
pub fn apply_rule_targets(targets: &[RuleTarget]) -> RuleBatchOutcome {
    let mut outcome = RuleBatchOutcome::default();
    let self_pid = std::process::id();
    for target in targets {
        if target.pid <= 1 || target.pid == self_pid {
            continue;
        }
        if !verify_process_start(target.pid, target.start) {
            continue;
        }
        let target_nice = if target.efficiency_mode {
            Some(19)
        } else {
            target.priority.nice_value()
        };
        let tids = list_task_tids(target.pid);
        let mut any_ok = false;
        let mut saw_perm = false;
        let mut saw_err = false;
        for tid in tids {
            if let Some(nice) = target_nice {
                match set_nice_for_tid(tid, nice) {
                    Ok(()) => any_ok = true,
                    Err(e) if e == libc::EACCES || e == libc::EPERM => saw_perm = true,
                    Err(e) if e == libc::ESRCH => {}
                    Err(_) => saw_err = true,
                }
            }
            if target.efficiency_mode {
                match set_idle_ioprio_for_tid(tid) {
                    Ok(()) => any_ok = true,
                    Err(e) if e == libc::EACCES || e == libc::EPERM => saw_perm = true,
                    Err(e) if e == libc::ESRCH => {}
                    Err(_) => {}
                }
            }
        }
        if any_ok {
            outcome.applied += 1;
        } else if saw_perm {
            outcome.permission_denied += 1;
        } else if saw_err {
            outcome.failed += 1;
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::ProcessBadges;

    fn make_row(pid: u32, start: u64, name: &str, exe: &str) -> Row {
        Row {
            io: [None, None, None],
            fds: None,
            executable: exe.into(),
            service: String::new(),
            start,
            parent: Some(1),
            threads: Some(1),
            pid,
            name: name.into(),
            cpu: None,
            gpu: None,
            rss_kib: None,
            uid: Some(1000),
            user: "alice".into(),
            is_system: false,
            state: 'S',
            badges: ProcessBadges::default(),
        }
    }

    #[test]
    fn rule_matching_and_normalization() {
        assert_eq!(ProcessRule::normalize_pattern("  "), None);
        assert_eq!(ProcessRule::normalize_pattern("bad\nname"), None);
        assert_eq!(
            ProcessRule::normalize_pattern("  firefox  "),
            Some("firefox".into())
        );

        let rule = ProcessRule::new("Firefox".into());
        assert!(rule.matches("firefox", ""));
        assert!(rule.matches("Web Content", "/usr/lib/firefox/firefox (deleted)"));
        assert!(!rule.matches("chrome", "/usr/bin/chrome"));

        let path_rule = ProcessRule::new("/opt/app/worker".into());
        assert!(path_rule.matches("worker", "/opt/app/worker"));
        assert!(!path_rule.matches("worker", "/usr/bin/worker"));
    }

    #[test]
    fn engine_tracks_revisions_skips_self_and_prunes_exited() {
        let mut engine = RuleEngine::default();
        let rules = vec![
            ProcessRule {
                pattern: "disabled".into(),
                priority: ProcessPriority::Low,
                efficiency_mode: false,
                enabled: false,
            },
            ProcessRule {
                pattern: "noop".into(),
                priority: ProcessPriority::Unchanged,
                efficiency_mode: false,
                enabled: true,
            },
            ProcessRule {
                pattern: "ffmpeg".into(),
                priority: ProcessPriority::Low,
                efficiency_mode: true,
                enabled: true,
            },
        ];

        let rows = vec![
            make_row(1, 1, "ffmpeg", "/usr/bin/ffmpeg"),
            make_row(std::process::id(), 2, "ffmpeg", "/usr/bin/ffmpeg"),
            make_row(200, 10, "disabled", "/usr/bin/disabled"),
            make_row(201, 11, "noop", "/usr/bin/noop"),
            make_row(202, 12, "ffmpeg", "/usr/bin/ffmpeg"),
        ];

        let first = engine.collect_pending(&rows, &rules);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].pid, 202);
        assert!(first[0].efficiency_mode);
        assert_eq!(count_matching_processes(&rows, &rules[2]), 1);

        // Second pass with same revision yields nothing.
        assert!(engine.collect_pending(&rows, &rules).is_empty());

        // Bumping revision re-queues matching processes.
        engine.bump_revision();
        let second = engine.collect_pending(&rows, &rules);
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].pid, 202);

        // Reused PID with new start time is treated as a new process.
        let restarted = vec![make_row(202, 99, "ffmpeg", "/usr/bin/ffmpeg")];
        let third = engine.collect_pending(&restarted, &rules);
        assert_eq!(third.len(), 1);
        assert_eq!(third[0].start, 99);
    }

    #[test]
    fn priority_nice_values_are_ordered() {
        assert_eq!(ProcessPriority::Unchanged.nice_value(), None);
        assert_eq!(ProcessPriority::Low.nice_value(), Some(15));
        assert_eq!(ProcessPriority::BelowNormal.nice_value(), Some(5));
        assert_eq!(ProcessPriority::Normal.nice_value(), Some(0));
        assert_eq!(ProcessPriority::AboveNormal.nice_value(), Some(-5));
        assert_eq!(ProcessPriority::High.nice_value(), Some(-10));
    }
}
