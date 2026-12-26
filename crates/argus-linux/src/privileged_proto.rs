#![allow(dead_code)]

use serde::{Deserialize, Serialize};
use std::{
    path::{Component, Path},
    time::Duration,
};

/// Unix domain socket path created by `argus-privileged.socket`.
pub const SOCKET_PATH: &str = "/run/argus-privileged.sock";

/// Packaged helper and systemd unit paths installed by the Debian package.
pub const PACKAGED_HELPER_PATH: &str = "/usr/libexec/argus-privileged-helper";
pub const PACKAGED_SOCKET_UNIT_PATH: &str = "/usr/lib/systemd/system/argus-privileged.socket";
pub const PACKAGED_SERVICE_UNIT_PATH: &str = "/usr/lib/systemd/system/argus-privileged.service";

/// Local installation paths used when enabling from a tarball or local build.
pub const LOCAL_HELPER_PATH: &str = "/usr/local/libexec/argus-privileged-helper";
pub const LOCAL_SOCKET_UNIT_PATH: &str = "/etc/systemd/system/argus-privileged.socket";
pub const LOCAL_SERVICE_UNIT_PATH: &str = "/etc/systemd/system/argus-privileged.service";

/// Root-owned authorization configuration directory and file.
pub const CONFIG_DIR_PATH: &str = "/etc/argus-linux";
pub const CONFIG_PATH: &str = "/etc/argus-linux/privileged.conf";
pub const CONFIG_SIGNATURE: &str = "# Argus Privileged Service Config";

/// Ownership signature present in Argus-managed systemd unit files.
pub const UNIT_SIGNATURE: &str = "Description=Argus Privileged Helper";

/// Static marker embedded in `argus-privileged-helper` to guard against accidentally
/// provisioning an unrelated ELF binary in non-packaged local installs.
pub const HELPER_BINARY_MARKER: &[u8] = b"ARGUS_PRIVILEGED_HELPER_V1_MARKER";

pub const SOCKET_UNIT_NAME: &str = "argus-privileged.socket";
pub const SERVICE_UNIT_NAME: &str = "argus-privileged.service";

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_REQUEST_BYTES: usize = 16 * 1024;
pub const MAX_RESPONSE_BYTES: usize = 32 * 1024;
pub const MAX_END_PROCESS_BATCH: usize = 256;

/// Exit the socket-activated helper after this idle window with zero authorized activity.
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

/// Rate-limit sysfs RAPL reads to ~1 Hz to mitigate PLATYPUS (CVE-2020-8694) side channels
/// while avoiding false cache hits from minor jitter in 1 Hz UI polling.
pub const MIN_RAPL_SAMPLE_INTERVAL: Duration = Duration::from_millis(900);

pub const SYSTEM_UNIT_DIRS: [&str; 5] = [
    "/etc/systemd/system",
    "/run/systemd/system",
    "/usr/local/lib/systemd/system",
    "/lib/systemd/system",
    "/usr/lib/systemd/system",
];

pub const USER_ROOT_UNIT_DIRS: [&str; 4] = [
    "/etc/systemd/user",
    "/usr/local/lib/systemd/user",
    "/lib/systemd/user",
    "/usr/lib/systemd/user",
];

pub const CRON_DISABLED_PREFIX: &str = "# argus-disabled:";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaplWireSnapshot {
    pub stamp_ms: u64,
    pub pkg_uj: u64,
    pub pkg_max_uj: Option<u64>,
    pub core_uj: Option<u64>,
    pub core_max_uj: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndProcessSpec {
    pub pid: u32,
    pub start_time: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EndProcessOutcome {
    Ok,
    NotFound,
    Stale,
    Refused,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndProcessItemResult {
    pub pid: u32,
    pub outcome: EndProcessOutcome,
    pub message: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorCode {
    Unauthorized,
    InvalidRequest,
    NotFound,
    NotSupported,
    AccessDenied,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceControlAction {
    Start,
    Stop,
    Restart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceStartTypeTarget {
    Auto,
    Manual,
    Disabled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PrivilegedRequest {
    Ping,
    ReadRapl,
    ServiceControl {
        unit: String,
        action: ServiceControlAction,
    },
    ServiceSetStartType {
        unit: String,
        unit_file_state: String,
        current_disabled: bool,
        target: ServiceStartTypeTarget,
    },
    ServiceDeleteSystem {
        unit: String,
        fragment_path: Option<String>,
    },
    ServiceDeleteUserRootFile {
        unit: String,
        unit_path: String,
    },
    TimerToggle {
        unit: String,
        unit_file_state: String,
        is_static: bool,
        enabled: bool,
    },
    TimerDelete {
        unit: String,
        fragment_path: String,
    },
    SystemCronToggle {
        file: String,
        raw_line: String,
        enabled: bool,
        occurrence: usize,
    },
    CloseConnection {
        ipv6: bool,
        local_ip: String,
        local_port: u16,
        remote_ip: String,
        remote_port: u16,
    },
    EndProcesses {
        targets: Vec<EndProcessSpec>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PrivilegedResponse {
    Pong {
        version: String,
        protocol: u32,
        peer_authorized_manage: bool,
    },
    Rapl {
        snapshot: Option<RaplWireSnapshot>,
    },
    Ok,
    EndProcessesResult {
        results: Vec<EndProcessItemResult>,
    },
    Error {
        code: ErrorCode,
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrivilegedConfig {
    pub authorized_uid: u32,
    pub authorized_exe: String,
}

pub fn render_config(config: &PrivilegedConfig) -> String {
    format!(
        "{CONFIG_SIGNATURE}\nauthorized_uid={}\nauthorized_exe={}\n",
        config.authorized_uid, config.authorized_exe
    )
}

pub fn parse_config(text: &str) -> Result<PrivilegedConfig, &'static str> {
    let mut has_signature = false;
    let mut authorized_uid: Option<u32> = None;
    let mut authorized_exe: Option<String> = None;

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == CONFIG_SIGNATURE {
            has_signature = true;
            continue;
        }
        if trimmed.starts_with('#') {
            continue;
        }
        if !has_signature {
            return Err("Missing Argus privileged config signature");
        }
        let (key, value) = line
            .split_once('=')
            .ok_or("Malformed key-value line in config")?;
        match key.trim() {
            "authorized_uid" => {
                if authorized_uid.is_some() {
                    return Err("Duplicate authorized_uid in config");
                }
                let uid = value
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| "Invalid authorized_uid in config")?;
                if !peer_uid_allowed(uid) {
                    return Err("Disallowed authorized_uid in config");
                }
                authorized_uid = Some(uid);
            }
            "authorized_exe" => {
                if authorized_exe.is_some() {
                    return Err("Duplicate authorized_exe in config");
                }
                let exe = value.trim();
                if exe.is_empty()
                    || !exe.starts_with('/')
                    || exe.contains('\0')
                    || exe.contains('\n')
                    || exe.contains('\r')
                    || exe.ends_with(" (deleted)")
                {
                    return Err("Invalid authorized_exe in config");
                }
                authorized_exe = Some(exe.to_owned());
            }
            _ => return Err("Unknown key in config"),
        }
    }

    if !has_signature {
        return Err("Missing Argus privileged config signature");
    }

    Ok(PrivilegedConfig {
        authorized_uid: authorized_uid.ok_or("Missing authorized_uid in config")?,
        authorized_exe: authorized_exe.ok_or("Missing authorized_exe in config")?,
    })
}

pub fn is_valid_service_unit(unit: &str) -> bool {
    if unit.is_empty() || unit.len() > 255 {
        return false;
    }
    if !unit.ends_with(".service") || unit.ends_with("@.service") {
        return false;
    }
    if unit.starts_with('-') || unit.starts_with('.') {
        return false;
    }
    if unit.contains('/') || unit.contains("..") {
        return false;
    }
    unit.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '.' | '@' | '-' | '\\'))
}

pub fn is_valid_timer_unit(unit: &str) -> bool {
    if unit.is_empty() || unit.len() > 255 {
        return false;
    }
    if !unit.ends_with(".timer") || unit.ends_with("@.timer") {
        return false;
    }
    if unit.starts_with('-') || unit.starts_with('.') {
        return false;
    }
    if unit.contains('/') || unit.contains("..") {
        return false;
    }
    unit.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '.' | '@' | '-' | '\\'))
}

pub fn is_protected_argus_unit(unit: &str) -> bool {
    matches!(
        unit,
        "argus-privileged.service"
            | "argus-privileged.socket"
            | "argus-rapl.service"
            | "argus-rapl.socket"
    )
}

pub fn has_unsafe_path_components(path: &Path) -> bool {
    path.to_string_lossy().contains('\0')
        || path.components().any(|c| matches!(c, Component::ParentDir))
}

pub fn is_valid_deletable_path_in(dirs: &[&str], path: &Path, unit: &str) -> bool {
    if !is_valid_service_unit(unit) || has_unsafe_path_components(path) {
        return false;
    }
    let Some(path_str) = path.to_str() else {
        return false;
    };
    if path_str.contains("..") || path_str.contains('\0') {
        return false;
    }
    let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if file_name != unit {
        return false;
    }
    let Some(parent) = path.parent().and_then(|d| d.to_str()) else {
        return false;
    };
    dirs.contains(&parent)
}

pub fn is_valid_custom_system_timer_path(path: &Path, unit: &str) -> bool {
    if !is_valid_timer_unit(unit) || has_unsafe_path_components(path) {
        return false;
    }
    if path == Path::new("/dev/null") {
        return false;
    }
    if path.file_name().and_then(|s| s.to_str()) != Some(unit) {
        return false;
    }
    path.parent() == Some(Path::new("/etc/systemd/system"))
}

fn is_safe_filename(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.contains('/')
        && !name.contains('\0')
        && !name.contains("..")
}

fn is_cron_backup_filename(name: &str) -> bool {
    name.ends_with('~')
        || name.ends_with(".dpkg-old")
        || name.ends_with(".dpkg-dist")
        || name.ends_with(".dpkg-new")
        || name.ends_with(".dpkg-tmp")
        || name.ends_with(".rpmnew")
        || name.ends_with(".rpmsave")
}

pub fn is_valid_system_cron_file(path: &Path) -> bool {
    if has_unsafe_path_components(path) {
        return false;
    }
    if path == Path::new("/etc/crontab") {
        return true;
    }
    if path.parent() != Some(Path::new("/etc/cron.d")) {
        return false;
    }
    path.file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|name| is_safe_filename(name) && !is_cron_backup_filename(name))
}

pub fn is_valid_system_cron_reboot_line(raw_line: &str) -> bool {
    if raw_line.is_empty() || raw_line.contains(['\0', '\r', '\n']) {
        return false;
    }
    let mut rest = raw_line.trim_start();
    if let Some(after_prefix) = rest.strip_prefix(CRON_DISABLED_PREFIX) {
        rest = after_prefix.trim_start();
    }
    let mut parts = rest.split_ascii_whitespace();
    let Some(schedule) = parts.next() else {
        return false;
    };
    if !schedule.eq_ignore_ascii_case("@reboot") {
        return false;
    }
    let Some(user) = parts.next() else {
        return false;
    };
    if user.is_empty()
        || user.starts_with('#')
        || user.starts_with('-')
        || !user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '$'))
    {
        return false;
    }
    parts.next().is_some()
}

/// Allow root and standard non-system interactive UIDs; reject service accounts,
/// `nobody` (65534), and systemd `DynamicUser=yes` range (61184..=65519).
pub fn peer_uid_allowed(uid: u32) -> bool {
    uid == 0 || (uid >= 1000 && uid != 65534 && !(61184..=65519).contains(&uid))
}

fn toggle_cron_line_text(raw_line: &str, enabled: bool) -> String {
    if enabled {
        if let Some(rest) = raw_line.trim_start().strip_prefix(CRON_DISABLED_PREFIX) {
            rest.trim_start().to_owned()
        } else {
            raw_line.to_owned()
        }
    } else if !raw_line.trim_start().starts_with(CRON_DISABLED_PREFIX) {
        format!("{CRON_DISABLED_PREFIX} {}", raw_line.trim_start())
    } else {
        raw_line.to_owned()
    }
}

pub fn toggle_cron_line(
    content: &str,
    raw_line: &str,
    enabled: bool,
    occurrence: usize,
) -> Result<String, &'static str> {
    let mut parts: Vec<(String, &'static str)> = Vec::new();
    for raw in content.split_inclusive('\n') {
        if let Some(without_lf) = raw.strip_suffix('\n') {
            if let Some(body) = without_lf.strip_suffix('\r') {
                parts.push((body.to_owned(), "\r\n"));
            } else {
                parts.push((without_lf.to_owned(), "\n"));
            }
        } else {
            let body = raw.trim_end_matches('\r');
            let eol = if raw.ends_with('\r') { "\r\n" } else { "\n" };
            parts.push((body.to_owned(), eol));
        }
    }

    let idx = parts
        .iter()
        .enumerate()
        .filter(|(_, (body, _))| body.as_str() == raw_line)
        .nth(occurrence)
        .map(|(i, _)| i)
        .ok_or("Cron entry not found")?;

    parts[idx].0 = toggle_cron_line_text(&parts[idx].0, enabled);

    let total_len: usize = parts.iter().map(|(b, e)| b.len() + e.len()).sum();
    let mut out = String::with_capacity(total_len);
    for (body, eol) in parts {
        out.push_str(&body);
        out.push_str(eol);
    }
    Ok(out)
}

pub fn render_socket_unit() -> &'static str {
    "[Unit]\n\
Description=Argus Privileged Helper Socket\n\
Documentation=https://github.com/davinyue/argus-linux\n\
\n\
[Socket]\n\
ListenStream=/run/argus-privileged.sock\n\
SocketMode=0666\n\
Backlog=16\n\
RemoveOnStop=yes\n\
\n\
[Install]\n\
WantedBy=sockets.target\n"
}

pub fn render_service_unit(helper_path: &str) -> String {
    format!(
        "[Unit]\n\
Description=Argus Privileged Helper Service\n\
Documentation=https://github.com/davinyue/argus-linux\n\
Requires=argus-privileged.socket\n\
After=argus-privileged.socket\n\
\n\
[Service]\n\
Type=simple\n\
ExecStart={helper_path}\n\
User=root\n\
Group=root\n\
CapabilityBoundingSet=CAP_KILL CAP_NET_ADMIN CAP_DAC_OVERRIDE CAP_DAC_READ_SEARCH CAP_FOWNER CAP_CHOWN CAP_SYS_PTRACE\n\
AmbientCapabilities=\n\
NoNewPrivileges=yes\n\
PrivateTmp=yes\n\
PrivateDevices=yes\n\
ProtectSystem=strict\n\
ReadWritePaths=-/etc/systemd/system -/etc/systemd/user -/etc/crontab -/etc/cron.d -/run/systemd/system -/usr/local/lib/systemd/system -/usr/local/lib/systemd/user -/lib/systemd/system -/lib/systemd/user -/usr/lib/systemd/system -/usr/lib/systemd/user\n\
ProtectHome=yes\n\
ProtectKernelModules=yes\n\
ProtectKernelLogs=yes\n\
ProtectClock=yes\n\
ProtectHostname=yes\n\
RestrictNamespaces=yes\n\
RestrictRealtime=yes\n\
RestrictSUIDSGID=yes\n\
RestrictAddressFamilies=AF_UNIX AF_NETLINK\n\
LockPersonality=yes\n\
MemoryDenyWriteExecute=yes\n\
SystemCallArchitectures=native\n\
SystemCallFilter=@system-service\n\
SystemCallFilter=~@mount @raw-io @module @clock @reboot @swap @cpu-emulation @obsolete @debug\n\
InaccessiblePaths=-/etc/shadow -/etc/gshadow -/etc/sudoers -/etc/sudoers.d -/etc/ssl/private -/etc/ssh\n\
UMask=0077\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_messages_round_trip_json() {
        let requests = vec![
            PrivilegedRequest::Ping,
            PrivilegedRequest::ReadRapl,
            PrivilegedRequest::ServiceControl {
                unit: "nginx.service".into(),
                action: ServiceControlAction::Restart,
            },
            PrivilegedRequest::ServiceSetStartType {
                unit: "ssh.service".into(),
                unit_file_state: "masked".into(),
                current_disabled: true,
                target: ServiceStartTypeTarget::Auto,
            },
            PrivilegedRequest::ServiceDeleteSystem {
                unit: "custom.service".into(),
                fragment_path: Some("/etc/systemd/system/custom.service".into()),
            },
            PrivilegedRequest::ServiceDeleteUserRootFile {
                unit: "user-svc.service".into(),
                unit_path: "/etc/systemd/user/user-svc.service".into(),
            },
            PrivilegedRequest::TimerToggle {
                unit: "backup.timer".into(),
                unit_file_state: "disabled".into(),
                is_static: false,
                enabled: true,
            },
            PrivilegedRequest::TimerDelete {
                unit: "custom.timer".into(),
                fragment_path: "/etc/systemd/system/custom.timer".into(),
            },
            PrivilegedRequest::SystemCronToggle {
                file: "/etc/crontab".into(),
                raw_line: "@reboot root /usr/bin/true".into(),
                enabled: false,
                occurrence: 1,
            },
            PrivilegedRequest::CloseConnection {
                ipv6: true,
                local_ip: "::1".into(),
                local_port: 8080,
                remote_ip: "::1".into(),
                remote_port: 54321,
            },
            PrivilegedRequest::EndProcesses {
                targets: vec![EndProcessSpec {
                    pid: 4242,
                    start_time: 1234567,
                }],
            },
        ];

        for req in requests {
            let json = serde_json::to_string(&req).unwrap();
            let decoded: PrivilegedRequest = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded, req);
        }

        let responses = vec![
            PrivilegedResponse::Pong {
                version: "0.0.3".into(),
                protocol: PROTOCOL_VERSION,
                peer_authorized_manage: true,
            },
            PrivilegedResponse::Rapl {
                snapshot: Some(RaplWireSnapshot {
                    stamp_ms: 1000,
                    pkg_uj: 42000,
                    pkg_max_uj: Some(262_143_328_850),
                    core_uj: Some(12000),
                    core_max_uj: None,
                }),
            },
            PrivilegedResponse::Ok,
            PrivilegedResponse::EndProcessesResult {
                results: vec![EndProcessItemResult {
                    pid: 4242,
                    outcome: EndProcessOutcome::Stale,
                    message: Some("stale".into()),
                }],
            },
            PrivilegedResponse::Error {
                code: ErrorCode::Unauthorized,
                message: "nope".into(),
            },
        ];

        for resp in responses {
            let json = serde_json::to_string(&resp).unwrap();
            let decoded: PrivilegedResponse = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded, resp);
        }
    }

    #[test]
    fn config_render_parse_and_validation() {
        let cfg = PrivilegedConfig {
            authorized_uid: 1000,
            authorized_exe: "/usr/bin/argus-linux".into(),
        };
        let rendered = render_config(&cfg);
        assert!(rendered.starts_with(CONFIG_SIGNATURE));
        assert_eq!(parse_config(&rendered), Ok(cfg));

        // Missing signature
        assert!(
            parse_config("authorized_uid=1000\nauthorized_exe=/usr/bin/argus-linux\n").is_err()
        );
        // Disallowed UID
        assert!(
            parse_config(&format!(
                "{CONFIG_SIGNATURE}\nauthorized_uid=65534\nauthorized_exe=/usr/bin/argus-linux\n"
            ))
            .is_err()
        );
        // Relative exe
        assert!(
            parse_config(&format!(
                "{CONFIG_SIGNATURE}\nauthorized_uid=1000\nauthorized_exe=argus-linux\n"
            ))
            .is_err()
        );
        // Deleted exe
        assert!(
            parse_config(&format!(
                "{CONFIG_SIGNATURE}\nauthorized_uid=1000\nauthorized_exe=/usr/bin/argus-linux (deleted)\n"
            ))
            .is_err()
        );
        // Unknown key
        assert!(
            parse_config(&format!(
                "{CONFIG_SIGNATURE}\nauthorized_uid=1000\nauthorized_exe=/usr/bin/argus-linux\nextra=1\n"
            ))
            .is_err()
        );
    }

    #[test]
    fn packaged_systemd_units_match_renderer() {
        assert_eq!(
            include_str!("../../../packaging/linux/systemd/argus-privileged.socket"),
            render_socket_unit()
        );
        assert_eq!(
            include_str!("../../../packaging/linux/systemd/argus-privileged.service"),
            render_service_unit(PACKAGED_HELPER_PATH)
        );
    }

    #[test]
    fn unit_and_path_validators_enforce_boundaries() {
        assert!(is_valid_service_unit("nginx.service"));
        assert!(is_valid_service_unit("user@1000.service"));
        assert!(!is_valid_service_unit(""));
        assert!(!is_valid_service_unit("foo@.service"));
        assert!(!is_valid_service_unit("foo.timer"));
        assert!(!is_valid_service_unit("../evil.service"));
        assert!(!is_valid_service_unit("-dash.service"));

        assert!(is_valid_timer_unit("fstrim.timer"));
        assert!(!is_valid_timer_unit("fstrim.service"));
        assert!(!is_valid_timer_unit("foo@.timer"));

        assert!(is_protected_argus_unit("argus-privileged.service"));
        assert!(is_protected_argus_unit("argus-privileged.socket"));
        assert!(is_protected_argus_unit("argus-rapl.service"));
        assert!(is_protected_argus_unit("argus-rapl.socket"));
        assert!(!is_protected_argus_unit("nginx.service"));

        assert!(has_unsafe_path_components(Path::new("/etc/../tmp/x")));
        assert!(has_unsafe_path_components(Path::new("/etc/foo\0bar")));
        assert!(!has_unsafe_path_components(Path::new(
            "/etc/systemd/system/a.service"
        )));

        assert!(is_valid_deletable_path_in(
            &SYSTEM_UNIT_DIRS,
            Path::new("/etc/systemd/system/foo.service"),
            "foo.service"
        ));
        assert!(!is_valid_deletable_path_in(
            &SYSTEM_UNIT_DIRS,
            Path::new("/etc/systemd/system/bar.service"),
            "foo.service"
        ));
        assert!(!is_valid_deletable_path_in(
            &SYSTEM_UNIT_DIRS,
            Path::new("/tmp/foo.service"),
            "foo.service"
        ));
        assert!(is_valid_deletable_path_in(
            &USER_ROOT_UNIT_DIRS,
            Path::new("/usr/lib/systemd/user/app.service"),
            "app.service"
        ));

        assert!(is_valid_custom_system_timer_path(
            Path::new("/etc/systemd/system/my.timer"),
            "my.timer"
        ));
        assert!(!is_valid_custom_system_timer_path(
            Path::new("/usr/lib/systemd/system/my.timer"),
            "my.timer"
        ));

        assert!(is_valid_system_cron_file(Path::new("/etc/crontab")));
        assert!(is_valid_system_cron_file(Path::new("/etc/cron.d/backup")));
        assert!(!is_valid_system_cron_file(Path::new("/etc/cron.d/.hidden")));
        assert!(!is_valid_system_cron_file(Path::new(
            "/etc/cron.d/job.dpkg-old"
        )));
        assert!(!is_valid_system_cron_file(Path::new("/etc/cron.d/job~")));
        assert!(!is_valid_system_cron_file(Path::new("/tmp/crontab")));

        assert!(peer_uid_allowed(0));
        assert!(peer_uid_allowed(1000));
        assert!(!peer_uid_allowed(999));
        assert!(!peer_uid_allowed(61184));
        assert!(!peer_uid_allowed(65534));
    }

    #[test]
    fn toggle_cron_line_handles_occurrences_and_line_endings() {
        let lf = "@reboot root /bin/a\n@reboot root /bin/a\n";
        let disabled = toggle_cron_line(lf, "@reboot root /bin/a", false, 1).unwrap();
        assert_eq!(
            disabled,
            "@reboot root /bin/a\n# argus-disabled: @reboot root /bin/a\n"
        );
        let reenabled =
            toggle_cron_line(&disabled, "# argus-disabled: @reboot root /bin/a", true, 0).unwrap();
        assert_eq!(reenabled, lf);

        let crlf = "# header\r\n@reboot root /bin/b\r\n";
        let crlf_disabled = toggle_cron_line(crlf, "@reboot root /bin/b", false, 0).unwrap();
        assert_eq!(
            crlf_disabled,
            "# header\r\n# argus-disabled: @reboot root /bin/b\r\n"
        );
        let crlf_enabled = toggle_cron_line(
            &crlf_disabled,
            "# argus-disabled: @reboot root /bin/b",
            true,
            0,
        )
        .unwrap();
        assert_eq!(crlf_enabled, crlf);

        assert!(toggle_cron_line(lf, "@reboot root /bin/missing", false, 0).is_err());
        assert!(toggle_cron_line(lf, "@reboot root /bin/a", false, 5).is_err());
    }

    #[test]
    fn system_cron_reboot_line_validation() {
        assert!(is_valid_system_cron_reboot_line(
            "@reboot root /usr/bin/true"
        ));
        assert!(is_valid_system_cron_reboot_line(
            "  @reboot www-data /usr/local/bin/worker --daemon"
        ));
        assert!(is_valid_system_cron_reboot_line(
            "@REBOOT _apt /usr/bin/job"
        ));
        assert!(is_valid_system_cron_reboot_line(
            "# argus-disabled: @reboot root /usr/bin/true"
        ));
        assert!(is_valid_system_cron_reboot_line(
            "  # argus-disabled:   @reboot root /bin/sh -c 'echo hi'"
        ));

        assert!(!is_valid_system_cron_reboot_line(""));
        assert!(!is_valid_system_cron_reboot_line("PATH=/usr/bin:/bin"));
        assert!(!is_valid_system_cron_reboot_line("SHELL=/bin/sh"));
        assert!(!is_valid_system_cron_reboot_line("MAILTO=root"));
        assert!(!is_valid_system_cron_reboot_line(
            "0 3 * * * root /usr/bin/true"
        ));
        assert!(!is_valid_system_cron_reboot_line(
            "@daily root /usr/bin/true"
        ));
        assert!(!is_valid_system_cron_reboot_line("@reboot"));
        assert!(!is_valid_system_cron_reboot_line("@reboot root"));
        assert!(!is_valid_system_cron_reboot_line(
            "@reboot #root /usr/bin/true"
        ));
        assert!(!is_valid_system_cron_reboot_line(
            "@reboot -bad /usr/bin/true"
        ));
        assert!(!is_valid_system_cron_reboot_line(
            "@reboot root=1 /usr/bin/true"
        ));
        assert!(!is_valid_system_cron_reboot_line("# just a comment"));
        assert!(!is_valid_system_cron_reboot_line(
            "@reboot root /usr/bin/true\n@reboot root /bin/evil"
        ));
        assert!(!is_valid_system_cron_reboot_line(
            "@reboot root /usr/bin/true\r"
        ));
        assert!(!is_valid_system_cron_reboot_line(
            "@reboot root /usr/bin/true\0"
        ));
    }
}
