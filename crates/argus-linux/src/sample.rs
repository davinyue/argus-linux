use std::os::unix::fs::MetadataExt;
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::Path,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProcessBadges(pub u16);

impl ProcessBadges {
    pub const ELEVATED: u16 = 1 << 0;
    pub const SUSPENDED: u16 = 1 << 1;
    pub const ZOMBIE: u16 = 1 << 2;
    pub const FLATPAK: u16 = 1 << 3;
    pub const SNAP: u16 = 1 << 4;
    pub const CONTAINER: u16 = 1 << 5;
    pub const WINE: u16 = 1 << 6;
    pub const SERVICE: u16 = 1 << 7;
    pub const KERNEL: u16 = 1 << 8;

    pub const fn bits(self) -> u16 {
        self.0
    }

    pub const fn from_bits(bits: u16) -> Self {
        Self(bits)
    }

    pub const fn has(self, flag: u16) -> bool {
        (self.0 & flag) != 0
    }

    #[cfg(test)]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[cfg(test)]
    pub const fn has_sandbox(self) -> bool {
        (self.0 & (Self::FLATPAK | Self::SNAP | Self::CONTAINER)) != 0
    }

    #[cfg(test)]
    pub const fn has_state(self) -> bool {
        (self.0 & (Self::SUSPENDED | Self::ZOMBIE)) != 0
    }
}

pub fn effective_uid(status: &str) -> Option<u32> {
    let rest = status.lines().find_map(|line| line.strip_prefix("Uid:"))?;
    let mut fields = rest.split_whitespace();
    let real = fields.next()?;
    fields.next().unwrap_or(real).parse().ok()
}

pub fn service_from_cgroup(cgroup: &str) -> &str {
    cgroup_paths(cgroup)
        .find_map(|path| {
            let leaf = path.trim().trim_end_matches('/').rsplit('/').next()?;
            if !leaf.ends_with(".service") || leaf.starts_with("user@") || leaf.starts_with("app-")
            {
                return None;
            }
            Some(leaf)
        })
        .unwrap_or_default()
}

fn cgroup_paths(cgroup: &str) -> impl Iterator<Item = &str> {
    cgroup.lines().map(|line| {
        line.split_once(':')
            .and_then(|(_, rest)| rest.split_once(':'))
            .map_or(line, |(_, path)| path)
    })
}

fn is_wine_bin(name: &str) -> bool {
    matches!(
        name,
        "wine" | "wine64" | "wineserver" | "wine-preloader" | "wine64-preloader"
    ) || name.starts_with("wine-")
        || name.starts_with("wine64-")
}

pub fn detect_badges(
    uid: Option<u32>,
    state: char,
    name: &str,
    executable: &str,
    cgroup: &str,
    service: &str,
    is_kernel: bool,
) -> ProcessBadges {
    let mut bits = 0u16;
    if uid == Some(0) {
        bits |= ProcessBadges::ELEVATED;
    }
    if state == 'T' || state == 't' {
        bits |= ProcessBadges::SUSPENDED;
    }
    if state == 'Z' {
        bits |= ProcessBadges::ZOMBIE;
    }
    let is_flatpak = cgroup_paths(cgroup).any(|path| {
        path.split('/').any(|seg| {
            !seg.ends_with(".service")
                && (seg.starts_with("app-flatpak-") || seg.starts_with("flatpak-"))
        })
    });
    if is_flatpak {
        bits |= ProcessBadges::FLATPAK;
    }
    if executable.starts_with("/snap/") || cgroup.contains("snap.") {
        bits |= ProcessBadges::SNAP;
    }
    let is_container = cgroup_paths(cgroup).any(|path| {
        path.split('/').any(|seg| {
            !seg.ends_with(".service")
                && (seg == "docker"
                    || seg.starts_with("docker-")
                    || seg.starts_with("libpod-")
                    || seg.starts_with("kubepods")
                    || seg.starts_with("lxc.payload")
                    || seg.starts_with("containerd-")
                    || seg.starts_with("podman-"))
        })
    });
    if is_container {
        bits |= ProcessBadges::CONTAINER;
    }
    let name_lower = name.to_ascii_lowercase();
    let exe_lower = executable.to_ascii_lowercase();
    let exe_base = exe_lower.rsplit('/').next().unwrap_or(&exe_lower);
    let is_proton_path =
        exe_lower.contains("/proton/") || exe_lower.contains("/steamapps/common/proton");
    let is_wine_path = exe_lower.contains("/wine/") || is_proton_path;
    let is_wine_name = is_wine_bin(&name_lower);
    let is_wine_exe = is_wine_bin(exe_base) || is_wine_path;
    let is_exe_under_wine = (name_lower.ends_with(".exe")
        && (exe_lower.is_empty() || is_wine_bin(exe_base) || is_wine_path))
        || exe_lower.ends_with(".exe");
    if is_wine_name || is_wine_exe || is_exe_under_wine {
        bits |= ProcessBadges::WINE;
    }
    if !service.is_empty()
        && !(service.starts_with("user@") && service.ends_with(".service"))
        && !service.starts_with("app-")
    {
        bits |= ProcessBadges::SERVICE;
    }
    if is_kernel {
        bits |= ProcessBadges::KERNEL;
    }
    ProcessBadges::from_bits(bits)
}

pub fn parse_passwd_map(content: &str) -> HashMap<u32, String> {
    let mut map = HashMap::new();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split(':');
        let Some(user) = parts.next().filter(|s| !s.is_empty()) else {
            continue;
        };
        let _ = parts.next();
        let Some(uid) = parts.next().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        map.entry(uid).or_insert_with(|| user.to_owned());
    }
    map
}

pub fn load_passwd_map() -> HashMap<u32, String> {
    static CACHE: OnceLock<Mutex<(Option<SystemTime>, HashMap<u32, String>)>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new((None, HashMap::new())));
    let mtime = fs::metadata("/etc/passwd").and_then(|m| m.modified()).ok();
    if let Ok(guard) = cache.lock()
        && guard.0.is_some()
        && guard.0 == mtime
    {
        return guard.1.clone();
    }
    let map = fs::read_to_string("/etc/passwd")
        .map(|content| parse_passwd_map(&content))
        .unwrap_or_default();
    if let Ok(mut guard) = cache.lock() {
        *guard = (mtime, map.clone());
    }
    map
}

pub fn count_logged_in_users_from_sessions(sessions: &[&str]) -> usize {
    let mut uids = HashSet::new();
    for session in sessions {
        let mut uid = None;
        let mut class = None;
        let mut state = None;
        for line in session.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim().trim_matches('"');
            match key.trim() {
                "UID" => uid = value.parse::<u32>().ok(),
                "CLASS" => class = Some(value),
                "STATE" => state = Some(value),
                _ => {}
            }
        }
        let valid_class = class.is_none_or(|c| matches!(c, "user" | "user-early"));
        let valid_state = matches!(state, Some("active" | "online"));
        if valid_class
            && valid_state
            && let Some(uid) = uid
        {
            uids.insert(uid);
        }
    }
    uids.len()
}

pub fn count_logged_in_users() -> usize {
    let Ok(entries) = fs::read_dir("/run/systemd/sessions") else {
        return 0;
    };
    let mut contents = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || name.ends_with(".ref") {
            continue;
        }
        if !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        if let Ok(content) = fs::read_to_string(entry.path()) {
            contents.push(content);
        }
    }
    let slices: Vec<&str> = contents.iter().map(String::as_str).collect();
    count_logged_in_users_from_sessions(&slices)
}

fn current_uid() -> u32 {
    static UID: OnceLock<u32> = OnceLock::new();
    *UID.get_or_init(|| {
        fs::metadata("/proc/self")
            .map(|m| m.uid())
            .unwrap_or(u32::MAX)
    })
}

#[derive(Default)]
pub struct Sample {
    pub memory: crate::memory::Memory,
    pub hw: crate::hardware::Hardware,
    pub disk_active: Option<f64>,
    kernel_ticks: u64,
    pub kernel: Option<f64>,
    total: u64,
    idle: u64,
    ticks: HashMap<(u32, u64), u64>,
    counters: HashMap<(u32, u64), [u64; 3]>,
    pub cpu: Option<f64>,
    pub memory_kib: u64,
    pub capacity: u64,
    pub rates: [Option<f64>; 4],
    devices: HashMap<String, [u64; 2]>,
    stamp: Option<Instant>,
    pub logged_in_users: usize,
    pub rows: Vec<Row>,
}

pub struct Row {
    pub io: [Option<f64>; 3],
    pub fds: Option<u64>,
    pub executable: String,
    pub service: String,
    pub start: u64,
    pub parent: Option<u64>,
    pub threads: Option<u64>,
    pub pid: u32,
    pub name: String,
    pub cpu: Option<f64>,
    pub gpu: Option<f64>,
    pub rss_kib: Option<u64>,
    pub uid: Option<u32>,
    pub user: String,
    pub is_system: bool,
    pub state: char,
    pub badges: ProcessBadges,
}

fn io_rates(now: [u64; 3], old: [u64; 3], seconds: f64) -> [Option<f64>; 3] {
    std::array::from_fn(|i| {
        let delta = now[i].checked_sub(old[i])?;
        (seconds > 0.).then(|| delta as f64 / seconds)
    })
}

pub(crate) fn field(input: &str, key: &str) -> Option<u64> {
    input
        .lines()
        .find_map(|line| line.strip_prefix(key))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

fn process(stat: &str) -> Option<(String, char, u64, u64)> {
    // The comm field can itself contain spaces, parentheses and newlines.
    let (_, rest) = stat.split_once('(')?;
    let (name, rest) = rest.rsplit_once(')')?;
    let mut fields = rest.split_whitespace();
    let state = fields.next()?.chars().next()?;
    let user: u64 = fields.nth(10)?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    let start = fields.nth(6)?.parse().ok()?;
    Some((
        name.replace(char::is_control, " "),
        state,
        start,
        user.checked_add(system)?,
    ))
}

fn percent(delta: u64, elapsed: u64) -> Option<f64> {
    (elapsed > 0).then(|| 100.0 * delta.min(elapsed) as f64 / elapsed as f64)
}

impl Sample {
    fn throughput(&mut self, previous: &Self, net_dev: &str) {
        let now = Instant::now();
        self.stamp = Some(now);
        let seconds = previous
            .stamp
            .map(|old| now.duration_since(old).as_secs_f64())
            .unwrap_or_default();
        for line in net_dev.lines() {
            let Some((key, row)) = line.split_once(':') else {
                continue;
            };
            if key.trim() == "lo" {
                continue;
            }
            let mut values = row.split_whitespace();
            let Some(rx) = values.next().and_then(|v| v.parse::<u64>().ok()) else {
                continue;
            };
            let Some(tx) = values.nth(7).and_then(|v| v.parse::<u64>().ok()) else {
                continue;
            };
            self.devices.insert(key.trim().into(), [rx, tx]);
            if let Some(old) = previous.devices.get(key.trim())
                && seconds > 0.
            {
                for (i, n) in [rx, tx].into_iter().enumerate() {
                    if let Some(delta) = n.checked_sub(old[i]) {
                        *self.rates[2 + i].get_or_insert(0.) += delta as f64 / seconds;
                    }
                }
            }
        }
    }

    pub fn read(previous: &Self) -> io::Result<Self> {
        let stat = fs::read_to_string("/proc/stat")?;
        // Guest time is already included in user and nice.
        let counters: Vec<u64> = stat
            .lines()
            .next()
            .unwrap_or_default()
            .split_whitespace()
            .skip(1)
            .take(8)
            .map(str::parse)
            .collect::<Result<_, _>>()
            .map_err(io::Error::other)?;
        if counters.len() != 8 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let total: u64 = counters.iter().sum();
        let idle = counters[3] + counters[4];
        let elapsed = total.saturating_sub(previous.total);
        let mem = fs::read_to_string("/proc/meminfo")?;
        let memory_kib = field(&mem, "MemTotal:")
            .and_then(|t| t.checked_sub(field(&mem, "MemAvailable:")?))
            .ok_or(io::ErrorKind::InvalidData)?;
        let mut next = Self {
            capacity: field(&mem, "MemTotal:")
                .filter(|n| *n > 0)
                .ok_or(io::ErrorKind::InvalidData)?,
            total,
            idle,
            memory_kib,
            ..Self::default()
        };
        let net_dev = fs::read_to_string("/proc/net/dev").unwrap_or_default();
        next.throughput(previous, &net_dev);
        next.memory = crate::memory::Memory::read(&mem, next.capacity, memory_kib);
        crate::memory::inventory();
        let seconds = next
            .stamp
            .zip(previous.stamp)
            .map(|(a, b)| a.duration_since(b).as_secs_f64())
            .unwrap_or_default();
        next.hw = crate::hardware::Hardware::collect(&mem, &previous.hw, &stat, &net_dev, seconds);
        for d in next.hw.disks.values() {
            if let Some(active) = d.point.active {
                next.disk_active = Some(next.disk_active.unwrap_or_default().max(active));
            }
            for (i, v) in [d.point.read, d.point.write].into_iter().enumerate() {
                if let Some(rate) = v {
                    *next.rates[i].get_or_insert(0.) += rate;
                }
            }
        }
        next.kernel_ticks = counters[2] + counters[5] + counters[6];
        if previous.total > 0 {
            next.kernel = percent(
                next.kernel_ticks.saturating_sub(previous.kernel_ticks),
                elapsed,
            );
        }
        if previous.total > 0 {
            next.cpu = percent(
                elapsed.saturating_sub(idle.saturating_sub(previous.idle)),
                elapsed,
            );
        }
        let passwd = load_passwd_map();
        let self_uid = current_uid();
        for dir in fs::read_dir("/proc")?.flatten() {
            let Ok(pid) = dir.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            next.add(pid, &dir.path(), previous, elapsed, &passwd, self_uid);
        }
        let systemd_users = count_logged_in_users();
        next.logged_in_users = if systemd_users > 0 {
            systemd_users
        } else {
            next.rows
                .iter()
                .filter_map(|r| r.uid.filter(|&u| u >= 1000 && u != 65534))
                .collect::<HashSet<_>>()
                .len()
        };
        let gpu = crate::gpu::process_utils(&previous.hw.gpu_state, &next.hw.gpu_state, seconds);
        for row in &mut next.rows {
            let key = (row.pid, row.start);
            if previous.ticks.contains_key(&key)
                && let Some(value) = gpu.get(&row.pid)
            {
                row.gpu = Some(*value);
            }
        }
        Ok(next)
    }

    fn add(
        &mut self,
        pid: u32,
        path: &Path,
        previous: &Self,
        elapsed: u64,
        passwd: &HashMap<u32, String>,
        self_uid: u32,
    ) {
        let Ok(stat) = fs::read(path.join("stat")) else {
            return;
        };
        let Some((name, state, start, ticks)) = process(&String::from_utf8_lossy(&stat)) else {
            return;
        };
        // A reused PID must not inherit the previous process's CPU time.
        let key = (pid, start);
        let cpu = previous
            .ticks
            .get(&key)
            .and_then(|old| ticks.checked_sub(*old))
            .and_then(|d| percent(d, elapsed));
        self.ticks.insert(key, ticks);
        let status = fs::read_to_string(path.join("status")).unwrap_or_default();
        // Physical storage counters and logical read/write calls have different scopes.
        let mut io = [None; 3];
        if let Ok(data) = fs::read_to_string(path.join("io"))
            && let [Some(read), Some(write), Some(r), Some(w)] =
                ["read_bytes:", "write_bytes:", "rchar:", "wchar:"].map(|k| field(&data, k))
        {
            let now = [read, write, r.saturating_add(w)];
            self.counters.insert(key, now);
            if let (Some(old), Some(t), Some(last)) =
                (previous.counters.get(&key), self.stamp, previous.stamp)
            {
                io = io_rates(now, *old, t.duration_since(last).as_secs_f64());
            }
        }
        let executable = fs::read_link(path.join("exe"))
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let cgroup = fs::read_to_string(path.join("cgroup")).unwrap_or_default();
        let service = service_from_cgroup(&cgroup).to_owned();
        let parent = field(&status, "PPid:");
        let threads = field(&status, "Threads:");
        let rss_kib = field(&status, "VmRSS:");
        let uid = field(&status, "Uid:").and_then(|u| u32::try_from(u).ok());
        let euid = effective_uid(&status);
        let badge_uid = if uid == Some(0) || euid == Some(0) {
            Some(0)
        } else {
            euid.or(uid)
        };
        let user = uid
            .map(|u| passwd.get(&u).cloned().unwrap_or_else(|| u.to_string()))
            .unwrap_or_default();
        let is_kernel =
            rss_kib.is_none() && executable.is_empty() && (pid == 2 || parent == Some(2));
        let is_system_cgroup = cgroup.contains("/system.slice/") || cgroup.contains("/init.scope");
        let is_system = pid <= 1
            || is_kernel
            || uid.is_some_and(|u| u < 1000 && (u == 0 || u != self_uid))
            || is_system_cgroup;
        let badges = detect_badges(
            badge_uid,
            state,
            &name,
            &executable,
            &cgroup,
            &service,
            is_kernel,
        );
        self.rows.push(Row {
            io,
            fds: fs::metadata(path.join("fd"))
                .ok()
                .map(|m| m.len())
                .filter(|n| *n > 0),
            executable,
            service,
            start,
            parent,
            threads,
            pid,
            name,
            cpu,
            gpu: None,
            rss_kib,
            uid,
            user,
            is_system,
            state,
            badges,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rates_ignore_counter_resets() {
        assert_eq!(
            io_rates([110, 1, 300], [10, 20, 100], 2.),
            [Some(50.), None, Some(100.)]
        );
        assert_eq!(io_rates([1; 3], [0; 3], 0.), [None; 3]);
    }
    #[test]
    fn stat_fields() {
        assert_eq!(
            process("12 (a ) b) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 99 0"),
            Some(("a ) b".into(), 'S', 99, 23))
        );
        assert_eq!(
            process("13 (worker) T 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 99 0")
                .map(|(_, state, _, _)| state),
            Some('T')
        );
        assert!(process("12 (gone) S").is_none());
        assert_eq!(percent(1, 0), None);
        assert_eq!(percent(2, 8), Some(25.0));
    }

    #[test]
    fn detect_badges_covers_all_kinds() {
        let empty = ProcessBadges::default();
        assert!(empty.is_empty());
        assert!(!empty.has_sandbox());
        assert!(!empty.has_state());

        let elevated_service = detect_badges(
            Some(0),
            'S',
            "sshd",
            "/usr/sbin/sshd",
            "0::/system.slice/sshd.service",
            "sshd.service",
            false,
        );
        assert!(elevated_service.has(ProcessBadges::ELEVATED));
        assert!(elevated_service.has(ProcessBadges::SERVICE));
        assert!(!elevated_service.has_sandbox());
        assert!(!elevated_service.has_state());
        assert_eq!(
            ProcessBadges::from_bits(elevated_service.bits()),
            elevated_service
        );

        let user_app = detect_badges(
            Some(1000),
            'R',
            "firefox",
            "/usr/lib/firefox/firefox",
            "0::/user.slice/user-1000.slice/user@1000.service/app.slice/firefox.scope",
            "user@1000.service",
            false,
        );
        assert!(user_app.is_empty());

        let suspended = detect_badges(Some(1000), 'T', "vim", "/usr/bin/vim", "", "", false);
        assert!(suspended.has(ProcessBadges::SUSPENDED));
        assert!(suspended.has_state());

        let traced = detect_badges(Some(1000), 't', "gdb", "/usr/bin/gdb", "", "", false);
        assert!(traced.has(ProcessBadges::SUSPENDED));
        assert!(traced.has_state());

        let zombie = detect_badges(Some(1000), 'Z', "defunct", "", "", "", false);
        assert!(zombie.has(ProcessBadges::ZOMBIE));
        assert!(zombie.has_state());

        let flatpak = detect_badges(
            Some(1000),
            'S',
            "firefox",
            "/app/bin/firefox",
            "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-flatpak-org.mozilla.firefox-1.scope",
            "user@1000.service",
            false,
        );
        assert!(flatpak.has(ProcessBadges::FLATPAK));
        assert!(flatpak.has_sandbox());

        let snap = detect_badges(
            Some(1000),
            'S',
            "code",
            "/snap/code/1/usr/share/code/code",
            "0::/user.slice/user-1000.slice/user@1000.service/app.slice/snap.code.code-1.scope",
            "",
            false,
        );
        assert!(snap.has(ProcessBadges::SNAP));
        assert!(snap.has_sandbox());

        let container = detect_badges(
            Some(1000),
            'S',
            "node",
            "/usr/bin/node",
            "0::/system.slice/docker-abc.scope",
            "",
            false,
        );
        assert!(container.has(ProcessBadges::CONTAINER));
        assert!(container.has_sandbox());

        let wine_exe = detect_badges(
            Some(1000),
            'S',
            "Game.exe",
            "/home/user/.steam/proton/bin/wine64-preloader",
            "",
            "",
            false,
        );
        assert!(wine_exe.has(ProcessBadges::WINE));

        let wineserver = detect_badges(
            Some(1000),
            'S',
            "wineserver",
            "/usr/bin/wineserver",
            "",
            "",
            false,
        );
        assert!(wineserver.has(ProcessBadges::WINE));

        let kernel = detect_badges(Some(0), 'I', "kworker/0:0", "", "", "", true);
        assert!(kernel.has(ProcessBadges::KERNEL));
        assert!(kernel.has(ProcessBadges::ELEVATED));

        // Host daemon services must not be flagged as Flatpak or Container sandboxes
        let flatpak_portal = detect_badges(
            Some(1000),
            'S',
            "flatpak-portal",
            "/usr/libexec/flatpak-portal",
            "0::/user.slice/user-1000.slice/user@1000.service/app.slice/flatpak-portal.service",
            "flatpak-portal.service",
            false,
        );
        assert!(!flatpak_portal.has(ProcessBadges::FLATPAK));
        assert!(!flatpak_portal.has_sandbox());
        assert!(flatpak_portal.has(ProcessBadges::SERVICE));

        let flatpak_helper = detect_badges(
            Some(1000),
            'S',
            "flatpak-session",
            "/usr/libexec/flatpak-session-helper",
            "0::/user.slice/user-1000.slice/user@1000.service/app.slice/flatpak-session-helper.service",
            "flatpak-session-helper.service",
            false,
        );
        assert!(!flatpak_helper.has(ProcessBadges::FLATPAK));

        for (name, cgroup_unit) in [
            ("dockerd", "docker.service"),
            ("containerd", "containerd.service"),
            ("podman", "podman.service"),
            ("lxc-start", "lxc.service"),
            ("podman", "podman-auto-update.service"),
        ] {
            let host_daemon = detect_badges(
                Some(0),
                'S',
                name,
                &format!("/usr/bin/{name}"),
                &format!("0::/system.slice/{cgroup_unit}"),
                cgroup_unit,
                false,
            );
            assert!(
                !host_daemon.has(ProcessBadges::CONTAINER),
                "{cgroup_unit} should not be flagged as container"
            );
            assert!(!host_daemon.has_sandbox());
        }

        // Native Proton-branded apps must not be flagged as Wine
        for (name, exe) in [
            ("protonvpn-app", "/usr/bin/protonvpn-app"),
            ("protonmail-bridge", "/usr/bin/protonmail-bridge"),
            ("proton-pass", "/opt/proton-pass/proton-pass"),
        ] {
            let native_proton = detect_badges(Some(1000), 'S', name, exe, "", "", false);
            assert!(
                !native_proton.has(ProcessBadges::WINE),
                "{name} should not be flagged as wine"
            );
        }

        // Steam Proton executable path should still be flagged as Wine
        let steam_proton = detect_badges(
            Some(1000),
            'S',
            "python3",
            "/home/user/.local/share/Steam/steamapps/common/Proton - Experimental/proton",
            "",
            "",
            false,
        );
        assert!(steam_proton.has(ProcessBadges::WINE));
    }

    #[test]
    fn effective_uid_and_cgroup_service_parsing() {
        let setuid_status = "Name:\tsudo\nUid:\t1000\t0\t0\t0\nGid:\t1000\t1000\t1000\t1000\n";
        let real_uid = field(setuid_status, "Uid:").and_then(|u| u32::try_from(u).ok());
        let euid = effective_uid(setuid_status);
        assert_eq!(real_uid, Some(1000));
        assert_eq!(euid, Some(0));
        let badge_uid = if real_uid == Some(0) || euid == Some(0) {
            Some(0)
        } else {
            euid.or(real_uid)
        };
        let sudo_badges = detect_badges(
            badge_uid,
            'S',
            "sudo",
            "/usr/bin/sudo",
            "0::/user.slice/user-1000.slice/session-1.scope",
            "",
            false,
        );
        assert!(sudo_badges.has(ProcessBadges::ELEVATED));
        assert_eq!(effective_uid("Uid:\t1000\n"), Some(1000));

        // Multiline cgroup v1/hybrid file must not embed newlines in service names
        let hybrid_cgroup = "12:pids:/user.slice/user-1000.slice/session-2.scope\n\
                             1:name=systemd:/system.slice/nginx.service\n\
                             0::/\n";
        assert_eq!(service_from_cgroup(hybrid_cgroup), "nginx.service");

        // Desktop GUI applications launched under user@UID.service/app.slice (scope or app-*.service)
        // must NOT be misclassified as background/system services.
        let app_scope =
            "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-demo-1234.scope\n";
        assert_eq!(service_from_cgroup(app_scope), "");
        assert!(
            !detect_badges(
                Some(1000),
                'S',
                "demo-app",
                "/opt/demo/demo-app",
                app_scope,
                service_from_cgroup(app_scope),
                false,
            )
            .has(ProcessBadges::SERVICE)
        );
        let app_service = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-chat@abcd1234.service\n";
        assert_eq!(service_from_cgroup(app_service), "");
        assert!(
            !detect_badges(
                Some(1000),
                'S',
                "chat",
                "/usr/bin/chat",
                app_service,
                service_from_cgroup(app_service),
                false,
            )
            .has(ProcessBadges::SERVICE)
        );
        // Real user session services under session.slice still resolve properly.
        let session_svc =
            "0::/user.slice/user-1000.slice/user@1000.service/session.slice/pipewire.service\n";
        assert_eq!(service_from_cgroup(session_svc), "pipewire.service");
        assert!(
            detect_badges(
                Some(1000),
                'S',
                "pipewire",
                "/usr/bin/pipewire",
                session_svc,
                service_from_cgroup(session_svc),
                false,
            )
            .has(ProcessBadges::SERVICE)
        );
    }

    #[test]
    fn parse_passwd_map_handles_valid_and_malformed_lines() {
        let content = "\
# comment line
root:x:0:0:root:/root:/bin/bash
daemon:x:1:1:daemon:/usr/sbin:/usr/sbin/nologin
alice:x:1000:1000:Alice,,,:/home/alice:/bin/zsh
root:x:0:0:duplicate:/root:/bin/sh
malformed_no_colons
empty_uid:x:not_a_number:1000::/tmp:/bin/sh
";
        let map = parse_passwd_map(content);
        assert_eq!(map.get(&0).map(String::as_str), Some("root"));
        assert_eq!(map.get(&1).map(String::as_str), Some("daemon"));
        assert_eq!(map.get(&1000).map(String::as_str), Some("alice"));
        assert_eq!(map.len(), 3);
    }

    #[test]
    fn count_logged_in_users_from_sessions_cases() {
        // Single active user session
        assert_eq!(
            count_logged_in_users_from_sessions(&[
                "UID=1000\nUSER=alice\nCLASS=user\nSTATE=active\n"
            ]),
            1
        );
        // Active + disconnected online for different users -> 2
        assert_eq!(
            count_logged_in_users_from_sessions(&[
                "UID=1000\nUSER=alice\nCLASS=user\nSTATE=active\n",
                "UID=1001\nUSER=bob\nCLASS=user\nSTATE=online\n",
            ]),
            2
        );
        // Closing, background-light, manager-early, lock-screen, user-incomplete, greeter, background, manager excluded; user-early active/online included
        assert_eq!(
            count_logged_in_users_from_sessions(&[
                "UID=1000\nCLASS=user\nSTATE=closing\n",
                "UID=1001\nCLASS=background-light\nSTATE=active\n",
                "UID=1002\nCLASS=manager-early\nSTATE=active\n",
                "UID=1003\nCLASS=lock-screen\nSTATE=active\n",
                "UID=1004\nCLASS=user-incomplete\nSTATE=active\n",
                "UID=120\nCLASS=greeter\nSTATE=active\n",
                "UID=1005\nCLASS=background\nSTATE=active\n",
                "UID=1006\nCLASS=manager\nSTATE=active\n",
                "UID=1007\nCLASS=user-early\nSTATE=online\n",
            ]),
            1
        );
        // Duplicate sessions for same user -> 1
        assert_eq!(
            count_logged_in_users_from_sessions(&[
                "UID=1000\nCLASS=user\nSTATE=active\n",
                "UID=1000\nSTATE=online\n",
            ]),
            1
        );
    }
    #[test]
    fn live() {
        let first = Sample::read(&Sample::default()).unwrap();
        assert!(first.cpu.is_none());
        assert_eq!(first.rates, [None; 4]);
        std::thread::sleep(std::time::Duration::from_millis(100));
        let second = Sample::read(&first).unwrap();
        assert!(second.cpu.is_some() && second.memory_kib > 0);
        assert!(second.capacity >= second.memory_kib);
        assert_eq!(second.memory.parts.iter().sum::<u64>(), second.capacity);
        assert_eq!(
            second.memory.parts[..3].iter().sum::<u64>(),
            second.memory_kib
        );
        assert!(second.hw.logical > 0);
        assert_eq!(second.hw.telemetry.logical.len(), second.hw.logical);
        assert!(
            second
                .hw
                .telemetry
                .logical
                .values()
                .any(|t| t.busy.is_some())
        );
        for t in second.hw.telemetry.logical.values() {
            assert!(
                t.idle
                    .values()
                    .chain(t.busy.iter())
                    .chain(t.kernel.iter())
                    .all(|value| (0.0..=100.0).contains(value))
            );
        }
        assert!(second.kernel.is_some_and(|v| (0.0..=100.0).contains(&v)));
        for disk in second.hw.disks.values() {
            assert!(disk.point.active.is_none_or(|v| (0.0..=100.).contains(&v)));
            assert!(disk.point.read.is_none_or(|v| v >= 0.));
        }
        for nic in &second.hw.nics {
            assert_ne!(nic.name, "lo");
            assert!(nic.point.rx.is_none_or(|v| v.is_finite() && v >= 0.));
            assert!(nic.point.tx.is_none_or(|v| v.is_finite() && v >= 0.));
        }
        assert_eq!(second.hw.cache, first.hw.cache);
        assert!(
            second
                .rates
                .iter()
                .flatten()
                .all(|n| n.is_finite() && *n >= 0.)
        );
        assert!(second.rows.iter().any(|r| r.pid == std::process::id()
            && !r.name.is_empty()
            && r.threads.is_some()
            && r.parent.is_some()
            && r.cpu.is_some()
            && r.rss_kib.is_some()));
    }
}
