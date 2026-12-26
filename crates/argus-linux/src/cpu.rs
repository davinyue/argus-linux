use crate::rapl_proto::RaplSnapshot;
use std::{collections::BTreeMap, fs, process::Command, time::Instant};

#[derive(Default)]
pub struct Cpu {
    pub logical: BTreeMap<usize, Thread>,
    pub vendor: String,
    pub identity: String,
    pub microcode: String,
    pub flags: Vec<String>,
    pub driver: String,
    pub sensors: Vec<(String, f64)>,
    pub power: [Option<f64>; 2],
    energy: [Option<u64>; 2],
    sampled: Option<Instant>,
    rapl_stamp_ms: Option<u64>,
    socket_retry: Option<Instant>,
    retry: Option<Instant>,
}
#[derive(Default)]
pub struct Thread {
    pub core: (usize, usize),
    pub mhz: Option<f64>,
    pub busy: Option<f64>,
    pub kernel: Option<f64>,
    pub ticks: Option<[u64; 3]>,
    pub idle_us: BTreeMap<String, u64>,
    pub idle: BTreeMap<String, f64>,
}

fn ticks(line: &str) -> Option<[u64; 3]> {
    let mut counters = line.split_whitespace().skip(1);
    let mut v = [0u64; 8];
    for n in &mut v {
        *n = counters.next()?.parse().ok()?;
    }
    Some([v.iter().sum(), v[3] + v[4], v[2] + v[5] + v[6]])
}

fn watts(before: u64, after: u64, range: Option<u64>, seconds: f64) -> Option<f64> {
    if seconds <= 0. {
        return None;
    }
    let delta = if after >= before {
        after - before
    } else {
        range?.checked_sub(before)?.checked_add(after)?
    };
    Some(delta as f64 / 1e6 / seconds)
}

const ENERGY: [&str; 2] = [
    "/sys/class/powercap/intel-rapl:0/energy_uj",
    "/sys/class/powercap/intel-rapl:0:0/energy_uj",
];
const SOCKET_RETRY_SECS: u64 = 15;

fn read(path: &str) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}
impl Cpu {
    fn apply_socket_snapshot(&mut self, old: &Self, snap: RaplSnapshot, cores: bool, now: Instant) {
        self.energy[0] = Some(snap.pkg_uj);
        self.energy[1] = if cores { snap.core_uj } else { None };
        self.rapl_stamp_ms = Some(snap.stamp_ms);

        // Preserve previous power reading when hitting the same rate-limited helper frame.
        if old.rapl_stamp_ms == Some(snap.stamp_ms) {
            self.power = old.power;
            self.sampled = old.sampled;
            return;
        }

        self.sampled = Some(now);
        let dt = match old.rapl_stamp_ms {
            Some(prev_ms) if snap.stamp_ms > prev_ms => {
                Some((snap.stamp_ms - prev_ms) as f64 / 1000.)
            }
            Some(_) => None,
            None => old.sampled.map(|s| now.duration_since(s).as_secs_f64()),
        };
        let Some(seconds) = dt else {
            return;
        };
        let ranges = [snap.pkg_max_uj, snap.core_max_uj];
        for (i, path) in ENERGY.iter().enumerate() {
            if let (Some(prev), Some(curr)) = (old.energy[i], self.energy[i]) {
                let range = if curr < prev {
                    ranges[i].or_else(|| read(&path.replace("energy_uj", "max_energy_range_uj")))
                } else {
                    None
                };
                self.power[i] = watts(prev, curr, range, seconds);
            }
        }
    }

    fn energy(&mut self, old: &Self) {
        if !crate::settings::kernel_sensors_enabled() {
            return;
        }
        if !fs::read_to_string("/sys/class/powercap/intel-rapl:0/name")
            .is_ok_and(|v| v.trim() == "package-0")
        {
            return;
        }
        let cores = fs::read_to_string("/sys/class/powercap/intel-rapl:0:0/name")
            .is_ok_and(|n| n.trim() == "core");
        self.energy[0] = read(ENERGY[0]);
        if cores {
            self.energy[1] = read(ENERGY[1]);
        }
        self.socket_retry = if crate::rapl::take_retry_reset() {
            None
        } else {
            old.socket_retry
        };
        self.retry = old.retry;

        if self.energy[0].is_none()
            && self
                .socket_retry
                .is_none_or(|t| t.elapsed().as_secs() >= SOCKET_RETRY_SECS)
        {
            if let Some(snap) = crate::privileged::read_rapl().or_else(crate::rapl::read_via_socket)
            {
                self.socket_retry = None;
                self.apply_socket_snapshot(old, snap, cores, Instant::now());
                return;
            }
            self.socket_retry = Some(Instant::now());
        }

        // Fallback: only use a cached sudo grant when explicitly opted in via env var.
        if self.energy[0].is_none()
            && std::env::var_os("ARGUS_RAPL_SUDO").as_deref() == Some(std::ffi::OsStr::new("1"))
            && old.retry.is_none_or(|t| t.elapsed().as_secs() >= 60)
        {
            let paths = &ENERGY[..if cores { 2 } else { 1 }];
            self.retry = Some(Instant::now());
            if let Ok(out) = Command::new("/usr/bin/sudo")
                .args(["-n", "--", "/usr/bin/cat"])
                .args(paths)
                .output()
                && out.status.success()
            {
                for (slot, line) in self
                    .energy
                    .iter_mut()
                    .zip(String::from_utf8_lossy(&out.stdout).lines())
                {
                    *slot = line.trim().parse().ok();
                }
                self.retry = None;
            }
        }
        let now = Instant::now();
        self.sampled = Some(now);
        for (i, path) in ENERGY.iter().enumerate() {
            if let (Some(prev), Some(curr), Some(stamp)) =
                (old.energy[i], self.energy[i], old.sampled)
            {
                self.power[i] = watts(
                    prev,
                    curr,
                    if curr < prev {
                        read(&path.replace("energy_uj", "max_energy_range_uj"))
                    } else {
                        None
                    },
                    now.duration_since(stamp).as_secs_f64(),
                );
            }
        }
    }
    pub fn collect(&mut self, stat: &str, old: &Self, seconds: f64) {
        self.energy(old);
        for line in stat.lines().skip(1).take_while(|s| s.starts_with("cpu")) {
            let Some(id) = line
                .split_whitespace()
                .next()
                .and_then(|s| s[3..].parse::<usize>().ok())
            else {
                continue;
            };
            let Some(t) = self.logical.get_mut(&id) else {
                continue;
            };
            t.ticks = ticks(line);
            let prev = old.logical.get(&id).filter(|p| p.core == t.core);
            if let (Some([total, idle, k]), Some([a, b, c])) = (t.ticks, prev.and_then(|p| p.ticks))
                && total > a
            {
                let elapsed = total - a;
                t.busy = Some(
                    100. * elapsed.saturating_sub(idle.saturating_sub(b)) as f64 / elapsed as f64,
                );
                t.kernel = Some(100. * k.saturating_sub(c).min(elapsed) as f64 / elapsed as f64);
            }
            for dir in fs::read_dir(format!("/sys/devices/system/cpu/cpu{id}/cpuidle"))
                .into_iter()
                .flatten()
                .flatten()
            {
                let p = dir.path();
                let Ok(name) = fs::read_to_string(p.join("name")) else {
                    continue;
                };
                let name = name.trim();
                let Some(time) = fs::read_to_string(p.join("time"))
                    .ok()
                    .and_then(|s| s.trim().parse::<u64>().ok())
                else {
                    continue;
                };
                t.idle_us.insert(name.into(), time);
                if seconds > 0.
                    && let Some(delta) = prev
                        .and_then(|v| v.idle_us.get(name))
                        .and_then(|v| time.checked_sub(*v))
                {
                    t.idle
                        .insert(name.into(), (delta as f64 / 10000. / seconds).min(100.));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn energy_and_wrap() {
        assert_eq!(watts(100, 20_000_100, None, 2.), Some(10.));
        assert_eq!(
            watts(99_000_000, 2_000_000, Some(100_000_000), 1.),
            Some(3.)
        );
        assert_eq!(watts(4, 3, None, 1.), None);
        assert_eq!(watts(1, 2, None, 0.), None);
    }
    #[test]
    fn cpu_fields() {
        assert_eq!(ticks("cpu3 10 1 2 30 1 2 3 1 9 0"), Some([50, 31, 7]));
    }
    #[test]
    fn socket_snapshot_computes_power_handles_wrap_and_preserves_cached_frame() {
        let t0 = Instant::now();
        let mut first = Cpu::default();
        first.apply_socket_snapshot(
            &Cpu::default(),
            RaplSnapshot {
                stamp_ms: 10_000,
                pkg_uj: 95_000_000,
                pkg_max_uj: Some(100_000_000),
                core_uj: Some(40_000_000),
                core_max_uj: Some(100_000_000),
            },
            true,
            t0,
        );
        assert_eq!(first.power, [None, None]);

        let mut second = Cpu::default();
        second.apply_socket_snapshot(
            &first,
            RaplSnapshot {
                stamp_ms: 11_000,
                pkg_uj: 5_000_000,
                pkg_max_uj: Some(100_000_000),
                core_uj: Some(46_000_000),
                core_max_uj: Some(100_000_000),
            },
            true,
            t0 + std::time::Duration::from_secs(1),
        );
        assert_eq!(second.power[0], Some(10.));
        assert_eq!(second.power[1], Some(6.));

        // Same helper timestamp must retain previous power instead of reporting 0 W.
        let mut cached = Cpu::default();
        cached.apply_socket_snapshot(
            &second,
            RaplSnapshot {
                stamp_ms: 11_000,
                pkg_uj: 5_000_000,
                pkg_max_uj: Some(100_000_000),
                core_uj: Some(46_000_000),
                core_max_uj: Some(100_000_000),
            },
            true,
            t0 + std::time::Duration::from_millis(1200),
        );
        assert_eq!(cached.power, [Some(10.), Some(6.)]);

        // Without a core domain, only package power is populated.
        let mut pkg_only = Cpu::default();
        pkg_only.apply_socket_snapshot(
            &cached,
            RaplSnapshot {
                stamp_ms: 12_000,
                pkg_uj: 17_000_000,
                pkg_max_uj: Some(100_000_000),
                core_uj: Some(50_000_000),
                core_max_uj: Some(100_000_000),
            },
            false,
            t0 + std::time::Duration::from_secs(2),
        );
        assert_eq!(pkg_only.power, [Some(12.), None]);
    }
}
