//! Lightweight local operational logging stored strictly on this machine.
//! Never logs process command lines, credentials, or arbitrary file contents.

use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_LOG_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_LOG_FILES: usize = 7;

struct LogState {
    dir: PathBuf,
    current_date: String,
    file: Option<File>,
    written_bytes: u64,
    home_prefix: Option<String>,
}

static LOGGER: OnceLock<Mutex<LogState>> = OnceLock::new();

/// Resolves the local log directory under `$XDG_STATE_HOME/argus-linux/logs`
/// (falling back to `$HOME/.local/state/argus-linux/logs`).
/// Returns `None` if neither variable points to an absolute path.
pub fn log_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|h| h.join(".local/state"))
        })?;
    Some(base.join("argus-linux").join("logs"))
}

/// Ensures the log directory exists with `0o700` permissions and opens it in the file manager.
pub fn open_log_dir() -> Result<(), String> {
    let dir = log_dir().ok_or_else(|| "Unable to resolve user state directory".to_owned())?;
    crate::history::open_directory(&dir)
}

/// Initializes the local file logger and records a sanitized startup entry.
pub fn init() {
    let Some(dir) = log_dir() else {
        return;
    };
    let home_prefix = std::env::var("HOME")
        .ok()
        .map(|s| s.trim_end_matches('/').to_owned())
        .filter(|s| s.starts_with('/') && s.len() > 1);
    let _ = ensure_log_dir(&dir);

    let (date, _) = format_utc_now(now_unix_secs());
    let (file, written_bytes) = open_daily_log(&dir, &date);
    prune_old_logs(&dir, MAX_LOG_FILES);
    let _ = LOGGER.set(Mutex::new(LogState {
        dir,
        current_date: date,
        file,
        written_bytes,
        home_prefix,
    }));

    let session_type = std::env::var("XDG_SESSION_TYPE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "unknown".into());
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "unknown".into());
    let priv_mode = if crate::services::is_root() {
        "root"
    } else {
        "standard"
    };
    info(
        "app",
        &format!(
            "startup version={} arch={} privilege={} session={} desktop={}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::ARCH,
            priv_mode,
            session_type,
            desktop
        ),
    );
}

pub fn info(component: &str, message: &str) {
    write_entry("INFO", component, message);
}

pub fn warn(component: &str, message: &str) {
    write_entry("WARN", component, message);
}

fn write_entry(level: &str, component: &str, message: &str) {
    let Some(lock) = LOGGER.get() else {
        return;
    };
    let Ok(mut state) = lock.lock() else {
        return;
    };
    let secs = now_unix_secs();
    let (date, ts) = format_utc_now(secs);
    if state.current_date != date || state.file.is_none() {
        let _ = ensure_log_dir(&state.dir);
        let (file, size) = open_daily_log(&state.dir, &date);
        prune_old_logs(&state.dir, MAX_LOG_FILES);
        state.current_date = date;
        state.file = file;
        state.written_bytes = size;
    }
    if state.written_bytes >= MAX_LOG_FILE_BYTES {
        return;
    }
    let clean_comp = sanitize_message(component, None);
    let clean_msg = sanitize_message(message, state.home_prefix.as_deref());
    let line = format!("{ts} [{level}] [{clean_comp}] {clean_msg}\n");
    if let Some(ref mut file) = state.file
        && file.write_all(line.as_bytes()).is_ok()
    {
        state.written_bytes = state.written_bytes.saturating_add(line.len() as u64);
    }
}

fn ensure_log_dir(dir: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true).mode(0o700);
    builder.create(dir)
}

fn open_daily_log(dir: &Path, date: &str) -> (Option<File>, u64) {
    let path = dir.join(format!("argus-{date}.log"));
    let Ok(file) = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&path)
    else {
        return (None, 0);
    };
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    (Some(file), size)
}

fn prune_old_logs(dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            if is_daily_log_filename(&name) {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    if names.len() <= keep {
        return;
    }
    names.sort();
    let remove_count = names.len().saturating_sub(keep);
    for old in names.into_iter().take(remove_count) {
        let _ = fs::remove_file(dir.join(old));
    }
}

fn is_daily_log_filename(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("argus-") else {
        return false;
    };
    let Some(date) = rest.strip_suffix(".log") else {
        return false;
    };
    let b = date.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

fn is_path_segment_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.')
}

/// Replaces `$HOME` occurrences on path boundaries with `~` so `/home/alice`,
/// `/home/alice/.config`, `'/home/alice'`, and `/home/alice:` are redacted without
/// corrupting unrelated prefixes like `/home/alice2`.
fn redact_home_prefix(input: &str, home: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while let Some(rel) = input[cursor..].find(home) {
        let start = cursor + rel;
        let end = start + home.len();
        let before_ok = input[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !is_path_segment_char(c) && c != '/');
        let after_ok = input[end..]
            .chars()
            .next()
            .is_none_or(|c| !is_path_segment_char(c));
        if before_ok && after_ok {
            out.push_str(&input[cursor..start]);
            out.push('~');
            cursor = end;
        } else {
            out.push_str(&input[cursor..end]);
            cursor = end;
        }
    }
    out.push_str(&input[cursor..]);
    out
}

/// Strips control characters / newlines and redacts the local `$HOME` prefix to `~`.
pub(crate) fn sanitize_message(input: &str, home_prefix: Option<&str>) -> String {
    let mut text = if let Some(home) = home_prefix.filter(|h| !h.is_empty()) {
        redact_home_prefix(input, home)
    } else {
        input.to_owned()
    };
    text = text
        .chars()
        .map(|c| match c {
            '\n' | '\r' | '\t' => ' ',
            c if c.is_control() => ' ',
            other => other,
        })
        .collect();
    let trimmed = text.trim();
    if trimmed.len() > 1024 {
        let mut end = 1024;
        while !trimmed.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}...", &trimmed[..end])
    } else {
        trimmed.to_owned()
    }
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Converts a UNIX timestamp (seconds) into `(YYYY-MM-DD, YYYY-MM-DDTHH:MM:SSZ)` in UTC.
fn format_utc_now(unix_secs: u64) -> (String, String) {
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(days);
    let date = format!("{year:04}-{month:02}-{day:02}");
    let ts = format!("{date}T{hour:02}:{min:02}:{sec:02}Z");
    (date, ts)
}

/// Howard Hinnant's civil-from-days algorithm (UTC).
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn sanitize_redacts_home_on_boundaries_and_strips_control_chars() {
        let msg = sanitize_message(
            "failed to open /home/alice/.config/argus\nwith\tcontrol\x07chars",
            Some("/home/alice"),
        );
        assert_eq!(msg, "failed to open ~/.config/argus with control chars");
        assert!(!msg.contains("/home/alice"));
        assert!(!msg.contains('\n'));

        // Redact without trailing slash (colon, quotes, end of line) without mutating /home/alice2.
        let bare = sanitize_message(
            "dir='/home/alice' err=/home/alice: denied keep=/home/alice2 tail=/home/alice",
            Some("/home/alice"),
        );
        assert_eq!(bare, "dir='~' err=~: denied keep=/home/alice2 tail=~");
    }

    #[test]
    fn utc_formatting_handles_epoch_and_known_date() {
        let (date0, ts0) = format_utc_now(0);
        assert_eq!(date0, "1970-01-01");
        assert_eq!(ts0, "1970-01-01T00:00:00Z");

        // 2026-12-27T05:30:15Z
        let (date, ts) = format_utc_now(1_798_349_415);
        assert_eq!(date, "2026-12-27");
        assert_eq!(ts, "2026-12-27T05:30:15Z");
    }

    #[test]
    fn open_then_prune_keeps_exact_max_daily_logs_and_ignores_other_files() {
        let unique = format!("argus-log-test-{}-{}", std::process::id(), now_unix_secs());
        let dir = std::env::temp_dir().join(unique);
        ensure_log_dir(&dir).unwrap();
        let dir_mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700);

        for day in 1..=9 {
            let date = format!("2026-01-{day:02}");
            let (file, _) = open_daily_log(&dir, &date);
            let mut file = file.expect("open log file");
            writeln!(file, "entry {day}").unwrap();
            prune_old_logs(&dir, 3);
        }
        fs::write(dir.join("unrelated.txt"), "keep").unwrap();

        let file_mode = fs::metadata(dir.join("argus-2026-01-09.log"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(file_mode, 0o600);

        let remaining_logs: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                is_daily_log_filename(&name).then_some(name)
            })
            .collect();
        assert_eq!(remaining_logs.len(), 3);
        assert!(dir.join("argus-2026-01-07.log").exists());
        assert!(dir.join("argus-2026-01-08.log").exists());
        assert!(dir.join("argus-2026-01-09.log").exists());
        assert!(dir.join("unrelated.txt").exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
