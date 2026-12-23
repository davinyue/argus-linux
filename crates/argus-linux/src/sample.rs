use std::time::Instant;
use std::{collections::HashMap, fs, io, path::Path};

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

fn process(stat: &str) -> Option<(String, u64, u64)> {
    // The comm field can itself contain spaces, parentheses and newlines.
    let (_, rest) = stat.split_once('(')?;
    let (name, rest) = rest.rsplit_once(')')?;
    let mut fields = rest.split_whitespace();
    let user: u64 = fields.nth(11)?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    let start = fields.nth(6)?.parse().ok()?;
    Some((
        name.replace(char::is_control, " "),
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
        for dir in fs::read_dir("/proc")?.flatten() {
            let Ok(pid) = dir.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            next.add(pid, &dir.path(), previous, elapsed);
        }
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

    fn add(&mut self, pid: u32, path: &Path, previous: &Self, elapsed: u64) {
        let Ok(stat) = fs::read(path.join("stat")) else {
            return;
        };
        let Some((name, start, ticks)) = process(&String::from_utf8_lossy(&stat)) else {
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
        self.rows.push(Row {
            io,
            fds: fs::metadata(path.join("fd"))
                .ok()
                .map(|m| m.len())
                .filter(|n| *n > 0),
            executable: fs::read_link(path.join("exe"))
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            service: fs::read_to_string(path.join("cgroup"))
                .unwrap_or_default()
                .trim()
                .rsplit('/')
                .find(|s| s.ends_with(".service"))
                .unwrap_or_default()
                .to_owned(),
            start,
            parent: field(&status, "PPid:"),
            threads: field(&status, "Threads:"),
            pid,
            name,
            cpu,
            gpu: None,
            rss_kib: field(&status, "VmRSS:"),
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
            Some(("a ) b".into(), 99, 23))
        );
        assert!(process("12 (gone) S").is_none());
        assert_eq!(percent(1, 0), None);
        assert_eq!(percent(2, 8), Some(25.0));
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
