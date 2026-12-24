#![allow(dead_code)]

use std::time::Duration;

/// Unix domain socket path created by `argus-rapl.socket`.
pub const SOCKET_PATH: &str = "/run/argus-rapl.sock";

/// Packaged helper and systemd unit paths installed by the Debian package.
pub const PACKAGED_HELPER_PATH: &str = "/usr/libexec/argus-rapl-helper";
pub const PACKAGED_SOCKET_UNIT_PATH: &str = "/usr/lib/systemd/system/argus-rapl.socket";
pub const PACKAGED_SERVICE_UNIT_PATH: &str = "/usr/lib/systemd/system/argus-rapl.service";

/// Local installation paths used when enabling from a tarball or local build.
#[allow(dead_code)]
pub const LOCAL_HELPER_PATH: &str = "/usr/local/libexec/argus-rapl-helper";
#[allow(dead_code)]
pub const LOCAL_SOCKET_UNIT_PATH: &str = "/etc/systemd/system/argus-rapl.socket";
#[allow(dead_code)]
pub const LOCAL_SERVICE_UNIT_PATH: &str = "/etc/systemd/system/argus-rapl.service";

/// Hardcoded sysfs powercap files for package-0 and core energy domains.
pub const PKG_NAME_PATH: &str = "/sys/class/powercap/intel-rapl:0/name";
pub const PKG_ENERGY_PATH: &str = "/sys/class/powercap/intel-rapl:0/energy_uj";
pub const PKG_MAX_RANGE_PATH: &str = "/sys/class/powercap/intel-rapl:0/max_energy_range_uj";
pub const CORE_NAME_PATH: &str = "/sys/class/powercap/intel-rapl:0:0/name";
pub const CORE_ENERGY_PATH: &str = "/sys/class/powercap/intel-rapl:0:0/energy_uj";
pub const CORE_MAX_RANGE_PATH: &str = "/sys/class/powercap/intel-rapl:0:0/max_energy_range_uj";

/// Rate-limit sysfs reads to ~1 Hz to mitigate PLATYPUS (CVE-2020-8694) side channels
/// while avoiding false cache hits from minor jitter in 1 Hz UI polling.
#[allow(dead_code)]
pub const MIN_SAMPLE_INTERVAL: Duration = Duration::from_millis(900);

/// Exit the socket-activated helper after this idle window with zero connections.
#[allow(dead_code)]
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

/// Maximum wire line size accepted from the helper socket.
#[allow(dead_code)]
pub const MAX_RESPONSE_BYTES: usize = 256;

const PROTO_VERSION: &str = "v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RaplSnapshot {
    pub stamp_ms: u64,
    pub pkg_uj: u64,
    pub pkg_max_uj: Option<u64>,
    pub core_uj: Option<u64>,
    pub core_max_uj: Option<u64>,
}

fn fmt_opt(value: Option<u64>) -> String {
    value.map_or_else(|| "-".to_owned(), |v| v.to_string())
}

fn parse_opt(field: &str) -> Option<Option<u64>> {
    if field == "-" {
        Some(None)
    } else {
        field.parse::<u64>().ok().map(Some)
    }
}

#[allow(dead_code)]
pub fn format_snapshot(snapshot: &RaplSnapshot) -> String {
    format!(
        "{PROTO_VERSION} {} {} {} {} {}\n",
        snapshot.stamp_ms,
        snapshot.pkg_uj,
        fmt_opt(snapshot.pkg_max_uj),
        fmt_opt(snapshot.core_uj),
        fmt_opt(snapshot.core_max_uj),
    )
}

#[allow(dead_code)]
pub fn parse_snapshot(line: &str) -> Option<RaplSnapshot> {
    let mut parts = line.trim().split_ascii_whitespace();
    if parts.next()? != PROTO_VERSION {
        return None;
    }
    let stamp_ms = parts.next()?.parse::<u64>().ok()?;
    let pkg_uj = parts.next()?.parse::<u64>().ok()?;
    let pkg_max_uj = parse_opt(parts.next()?)?;
    let core_uj = parse_opt(parts.next()?)?;
    let core_max_uj = parse_opt(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some(RaplSnapshot {
        stamp_ms,
        pkg_uj,
        pkg_max_uj,
        core_uj,
        core_max_uj,
    })
}

/// Static marker embedded in `argus-rapl-helper` to guard against accidentally
/// provisioning an unrelated ELF binary in non-packaged local installs.
pub const HELPER_BINARY_MARKER: &[u8] = b"ARGUS_RAPL_HELPER_V1_MARKER";

/// Allow root and standard non-system interactive UIDs; reject service accounts,
/// `nobody` (65534), and systemd `DynamicUser=yes` range (61184..=65519).
#[allow(dead_code)]
pub fn peer_uid_allowed(uid: u32) -> bool {
    uid == 0 || (uid >= 1000 && uid != 65534 && !(61184..=65519).contains(&uid))
}

#[allow(dead_code)]
pub fn render_socket_unit() -> &'static str {
    "[Unit]\n\
Description=Argus Read-Only CPU RAPL Energy Socket\n\
Documentation=https://github.com/davinyue/argus-linux\n\
\n\
[Socket]\n\
ListenStream=/run/argus-rapl.sock\n\
SocketMode=0666\n\
Backlog=16\n\
RemoveOnStop=yes\n\
\n\
[Install]\n\
WantedBy=sockets.target\n"
}

#[allow(dead_code)]
pub fn render_service_unit(helper_path: &str) -> String {
    format!(
        "[Unit]\n\
Description=Argus Read-Only CPU RAPL Energy Helper\n\
Documentation=https://github.com/davinyue/argus-linux\n\
Requires=argus-rapl.socket\n\
After=argus-rapl.socket\n\
\n\
[Service]\n\
Type=simple\n\
ExecStart={helper_path}\n\
User=root\n\
Group=root\n\
CapabilityBoundingSet=\n\
AmbientCapabilities=\n\
NoNewPrivileges=yes\n\
PrivateTmp=yes\n\
PrivateDevices=yes\n\
PrivateNetwork=yes\n\
ProtectSystem=strict\n\
ProtectHome=yes\n\
ProtectKernelTunables=yes\n\
ProtectKernelModules=yes\n\
ProtectKernelLogs=yes\n\
ProtectControlGroups=yes\n\
ProtectClock=yes\n\
ProtectHostname=yes\n\
RestrictNamespaces=yes\n\
RestrictRealtime=yes\n\
RestrictSUIDSGID=yes\n\
RestrictAddressFamilies=AF_UNIX\n\
LockPersonality=yes\n\
MemoryDenyWriteExecute=yes\n\
SystemCallArchitectures=native\n\
SystemCallFilter=@system-service\n\
SystemCallFilter=~@privileged @resources @mount @reboot @swap @raw-io @module @debug\n\
InaccessiblePaths=-/etc/shadow -/etc/gshadow -/etc/sudoers -/etc/sudoers.d -/etc/ssl/private -/etc/ssh -/var/lib -/var/log\n\
UMask=0077\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_round_trip_and_rejection() {
        let full = RaplSnapshot {
            stamp_ms: 123_456,
            pkg_uj: 98_765_432,
            pkg_max_uj: Some(262_143_328_850),
            core_uj: Some(45_678_901),
            core_max_uj: Some(262_143_328_850),
        };
        let encoded = format_snapshot(&full);
        assert_eq!(
            encoded,
            "v1 123456 98765432 262143328850 45678901 262143328850\n"
        );
        assert_eq!(parse_snapshot(&encoded), Some(full));

        let pkg_only = RaplSnapshot {
            stamp_ms: 500,
            pkg_uj: 42,
            pkg_max_uj: None,
            core_uj: None,
            core_max_uj: None,
        };
        assert_eq!(parse_snapshot(&format_snapshot(&pkg_only)), Some(pkg_only));

        assert_eq!(parse_snapshot(""), None);
        assert_eq!(parse_snapshot("v2 1 2 - - -"), None);
        assert_eq!(parse_snapshot("v1 1 2 - -"), None);
        assert_eq!(parse_snapshot("v1 1 2 - - - extra"), None);
        assert_eq!(parse_snapshot("v1 -1 2 - - -"), None);
    }

    #[test]
    fn peer_uid_policy_filters_service_accounts_and_nobody() {
        assert!(peer_uid_allowed(0));
        assert!(peer_uid_allowed(1000));
        assert!(peer_uid_allowed(1001));
        assert!(peer_uid_allowed(100_000));
        assert!(!peer_uid_allowed(33));
        assert!(!peer_uid_allowed(999));
        assert!(!peer_uid_allowed(61184));
        assert!(!peer_uid_allowed(63000));
        assert!(!peer_uid_allowed(65519));
        assert!(!peer_uid_allowed(65534));
    }

    #[test]
    fn packaged_systemd_units_match_renderer() {
        assert_eq!(
            include_str!("../../../packaging/linux/systemd/argus-rapl.socket"),
            render_socket_unit()
        );
        assert_eq!(
            include_str!("../../../packaging/linux/systemd/argus-rapl.service"),
            render_service_unit(PACKAGED_HELPER_PATH)
        );
    }
}
