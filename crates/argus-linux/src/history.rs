//! Unprivileged system and process history, stored in hourly files.
use crate::sample::Sample;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender},
    time::{SystemTime, UNIX_EPOCH},
};

pub const SECOND: u64 = 1000;
pub const DETAIL: u64 = 600 * SECOND;
pub const RETENTION: u64 = 86400 * SECOND;
const PERIOD: u64 = 5 * SECOND;
const HOUR: u64 = 3600 * SECOND;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Group {
    Cpu,
    Memory,
    Disk,
    Network,
    Gpu,
    Battery,
    System,
}

impl Group {
    pub const ALL: [Self; 7] = [
        Self::Cpu,
        Self::Memory,
        Self::Disk,
        Self::Network,
        Self::Gpu,
        Self::Battery,
        Self::System,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Memory => "memory",
            Self::Disk => "disk",
            Self::Network => "network",
            Self::Gpu => "gpu",
            Self::Battery => "battery",
            Self::System => "system",
        }
    }
    pub fn color(self) -> u32 {
        match self {
            Self::Cpu => 0x008ec6,
            Self::Memory => 0x7251ff,
            Self::Disk => 0xd58100,
            Self::Network => 0x0ba651,
            Self::Gpu => 0xe82f72,
            Self::Battery => 0x739b12,
            Self::System => 0x626878,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    Usage,
    Kernel,
    Frequency,
    Power,
    Temperature,
    Used,
    Committed,
    Cached,
    Reclaim,
    Unreclaim,
    Read,
    Write,
    Active,
    Response,
    Traffic,
    Dedicated,
    Shared,
    Voltage,
    Fan,
    Processes,
    Threads,
    Handles,
    Charge,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Usage => "usage",
            Self::Kernel => "kernel",
            Self::Frequency => "frequency",
            Self::Power => "power",
            Self::Temperature => "temperature",
            Self::Used => "used",
            Self::Committed => "committed",
            Self::Cached => "cached",
            Self::Reclaim => "reclaim",
            Self::Unreclaim => "unreclaim",
            Self::Read => "read",
            Self::Write => "write",
            Self::Active => "active",
            Self::Response => "response",
            Self::Traffic => "traffic",
            Self::Dedicated => "dedicated",
            Self::Shared => "shared",
            Self::Voltage => "voltage",
            Self::Fan => "fan",
            Self::Processes => "processes",
            Self::Threads => "threads",
            Self::Handles => "handles",
            Self::Charge => "charge",
        }
    }
    pub fn unit(self, group: Group) -> Unit {
        match self {
            Self::Usage | Self::Kernel | Self::Active | Self::Charge => Unit::Percent,
            Self::Frequency => Unit::MHz,
            Self::Power => Unit::Watt,
            Self::Temperature => Unit::Celsius,
            Self::Voltage => Unit::Volt,
            Self::Fan => Unit::Rpm,
            Self::Response => Unit::Ms,
            Self::Read | Self::Write | Self::Traffic => Unit::BytesPerSecond,
            Self::Used
            | Self::Committed
            | Self::Cached
            | Self::Reclaim
            | Self::Unreclaim
            | Self::Dedicated
            | Self::Shared => Unit::Bytes,
            Self::Processes | Self::Threads | Self::Handles => {
                let _ = group;
                Unit::Count
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Percent,
    MHz,
    Watt,
    Celsius,
    Volt,
    Rpm,
    Ms,
    Bytes,
    BytesPerSecond,
    Count,
}

impl Unit {
    pub fn format(self, n: f64) -> String {
        match self {
            Self::Percent => format!("{n:.1}%"),
            Self::MHz => format!("{n:.0} MHz"),
            Self::Watt => format!("{n:.1} W"),
            Self::Celsius => format!("{n:.0}°C"),
            Self::Volt => format!("{n:.2} V"),
            Self::Rpm => format!("{n:.0} RPM"),
            Self::Ms => format!("{n:.1} ms"),
            Self::Bytes => bytes(n),
            Self::BytesPerSecond => format!("{}/s", bytes(n)),
            Self::Count => format!("{n:.0}"),
        }
    }
    pub fn floor_limit(self) -> f64 {
        match self {
            Self::Percent => 100.,
            Self::Celsius => 100.,
            Self::Bytes => 1_048_576.,
            Self::BytesPerSecond => 1024.,
            _ => 1.,
        }
    }
}

fn bytes(n: f64) -> String {
    for (scale, unit) in [(1073741824., "GiB"), (1048576., "MiB"), (1024., "KiB")] {
        if n >= scale {
            return format!("{:.1} {unit}", n / scale);
        }
    }
    format!("{n:.0} B")
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Metric {
    pub group: Group,
    pub kind: Kind,
    pub device: String,
}

impl Metric {
    pub fn new(group: Group, kind: Kind, device: &str) -> Self {
        Self {
            group,
            kind,
            device: device.into(),
        }
    }
    pub fn unit(&self) -> Unit {
        self.kind.unit(self.group)
    }
    pub fn color(&self) -> u32 {
        match self.kind {
            Kind::Temperature => 0xcc512b,
            Kind::Power => 0x008b79,
            _ => self.group.color(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Process {
    pub pid: u32,
    pub start: u64,
    pub name: String,
    pub cpu: Option<f64>,
    #[serde(default)]
    pub gpu: Option<f64>,
    pub rss: Option<u64>,
    pub io: [Option<f64>; 3],
    pub threads: Option<u64>,
    pub handles: Option<u64>,
}

impl Process {
    pub fn identity(&self) -> (u32, u64) {
        (self.pid, self.start)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    pub time: u64,
    pub metrics: Vec<(Metric, f64)>,
    pub processes: Vec<Process>,
}

impl Record {
    pub fn from_sample(s: &Sample, time: u64) -> Self {
        use Group::*;
        use Kind::*;
        let mut metrics = Vec::new();
        let mut add = |group, kind, device: &str, value: Option<f64>| {
            if let Some(value) =
                value.filter(|v| v.is_finite() && (*v >= 0. || kind == Kind::Temperature))
            {
                metrics.push((Metric::new(group, kind, device), value));
            }
        };
        add(Cpu, Usage, "", s.cpu);
        add(Cpu, Kernel, "", s.kernel);
        let speeds: Vec<_> =
            s.hw.telemetry
                .logical
                .values()
                .filter_map(|t| t.mhz)
                .collect();
        add(
            Cpu,
            Frequency,
            "",
            (!speeds.is_empty()).then(|| speeds.iter().sum::<f64>() / speeds.len() as f64),
        );
        add(Cpu, Power, "", s.hw.telemetry.power[0]);
        add(
            Cpu,
            Temperature,
            "",
            s.hw.telemetry
                .sensors
                .iter()
                .map(|(_, n)| *n)
                .reduce(f64::max),
        );
        add(Memory, Used, "", Some(s.memory_kib as f64 * 1024.));
        add(
            Memory,
            Committed,
            "",
            s.memory.committed.map(|v| v as f64 * 1024.),
        );
        add(Memory, Cached, "", Some(s.memory.cached as f64 * 1024.));
        add(Memory, Reclaim, "", Some(s.memory.reclaim as f64 * 1024.));
        add(
            Memory,
            Unreclaim,
            "",
            Some(s.memory.unreclaim as f64 * 1024.),
        );
        add(
            Disk,
            Traffic,
            "",
            s.rates[0].zip(s.rates[1]).map(|(a, b)| a + b),
        );
        for (id, d) in &s.hw.disks {
            let name = if d.model.is_empty() {
                id.clone()
            } else {
                format!("{} · {id}", d.model)
            };
            add(Disk, Read, &name, d.point.read);
            add(Disk, Write, &name, d.point.write);
            add(Disk, Active, &name, d.point.active);
            add(Disk, Response, &name, d.point.response);
            add(Disk, Temperature, &name, d.temp);
        }
        add(
            Network,
            Traffic,
            "",
            s.rates[2].zip(s.rates[3]).map(|(a, b)| a + b),
        );
        for nic in &s.hw.nics {
            add(
                Network,
                Traffic,
                &nic.name,
                nic.point.rx.zip(nic.point.tx).map(|(a, b)| a + b),
            );
            add(Network, Read, &nic.name, nic.point.rx);
            add(Network, Write, &nic.name, nic.point.tx);
        }
        add(Gpu, Usage, "", s.hw.busy);
        for gpu in &s.hw.gpus {
            let name = format!("{} · {}", gpu.name, gpu.id);
            add(Gpu, Usage, &name, gpu.point.util);
            add(
                Gpu,
                Dedicated,
                &name,
                gpu.point.dedicated_used.map(|v| v as f64),
            );
            add(Gpu, Shared, &name, gpu.point.shared_used.map(|v| v as f64));
            add(Gpu, Temperature, &name, gpu.temperature);
            add(Gpu, Power, &name, gpu.board_power);
            add(Gpu, Frequency, &name, gpu.clock_mhz);
            add(Gpu, Fan, &name, gpu.fan_rpm.map(f64::from));
            add(
                Gpu,
                Voltage,
                &name,
                gpu.voltage_mv.map(|v| f64::from(v) / 1000.),
            );
        }
        for battery in batteries() {
            for (kind, value) in battery.1 {
                add(Battery, kind, &battery.0, Some(value));
            }
        }
        add(System, Processes, "", Some(s.rows.len() as f64));
        add(
            System,
            Threads,
            "",
            Some(s.rows.iter().filter_map(|r| r.threads).sum::<u64>() as f64),
        );
        add(System, Handles, "", s.hw.handles.parse::<f64>().ok());
        let processes = s
            .rows
            .iter()
            .map(|r| Process {
                pid: r.pid,
                start: r.start,
                name: r.name.clone(),
                cpu: r.cpu,
                gpu: r.gpu,
                rss: r.rss_kib.map(|v| v.saturating_mul(1024)),
                io: r.io,
                threads: r.threads,
                handles: r.fds,
            })
            .collect();
        Self {
            time,
            metrics,
            processes,
        }
    }

    pub fn value(&self, metric: &Metric) -> Option<f64> {
        self.metrics
            .iter()
            .find(|(key, _)| key == metric)
            .map(|(_, v)| *v)
    }
}

fn batteries() -> Vec<(String, Vec<(Kind, f64)>)> {
    let mut result = Vec::new();
    for entry in fs::read_dir("/sys/class/power_supply")
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = entry.path();
        let read = |name: &str| fs::read_to_string(path.join(name)).ok();
        if read("type").is_none_or(|v| v.trim() != "Battery") {
            continue;
        }
        let number = |name| read(name)?.trim().parse::<f64>().ok();
        let mut values = Vec::new();
        for (kind, value) in [
            (Kind::Charge, number("capacity")),
            (Kind::Power, number("power_now").map(|v| v / 1e6)),
            (Kind::Voltage, number("voltage_now").map(|v| v / 1e6)),
            (Kind::Temperature, number("temp").map(|v| v / 10.)),
        ] {
            if let Some(value) = value {
                values.push((kind, value));
            }
        }
        result.push((entry.file_name().to_string_lossy().into_owned(), values));
    }
    result
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn directory() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/state")))?;
    Some(state.join("argus-linux/history"))
}

fn hour_path(dir: &Path, time: u64) -> PathBuf {
    dir.join(format!("{}.jsonl", time / HOUR))
}

fn load(dir: &Path, time: u64) -> Vec<Record> {
    let mut records = VecDeque::new();
    for hour in time.saturating_sub(RETENTION) / HOUR..=time / HOUR {
        let Ok(file) = File::open(dir.join(format!("{hour}.jsonl"))) else {
            continue;
        };
        for line in BufReader::new(file).lines().map_while(Result::ok) {
            if let Ok(record) = serde_json::from_str::<Record>(&line)
                && record.time >= time.saturating_sub(RETENTION)
                && record.time <= time
            {
                records.push_back(record);
                if records.len() >= 4096 {
                    compact(&mut records, time);
                }
            }
        }
    }
    compact(&mut records, time);
    let mut records: Vec<_> = records.into_iter().collect();
    records.sort_by_key(|r| r.time);
    records.dedup_by_key(|r| r.time);
    records
}

fn cleanup(dir: &Path, time: u64) {
    let oldest = time.saturating_sub(RETENTION) / HOUR;
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|v| v == "jsonl")
            && path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.parse::<u64>().ok())
                .is_some_and(|hour| hour < oldest)
        {
            let _ = fs::remove_file(path);
        }
    }
}

fn append(dir: &Path, record: &Record) -> std::io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let mut line = serde_json::to_vec(record)?;
    line.push(b'\n');
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(hour_path(dir, record.time))?;
    file.write_all(&line)
}

// Keep every recent sample, then one system point per 30 seconds and one
// process snapshot per minute. Hourly files are compacted after rotation.
fn compact(records: &mut VecDeque<Record>, time: u64) {
    let cutoff = time.saturating_sub(RETENTION);
    while records.front().is_some_and(|r| r.time < cutoff) {
        records.pop_front();
    }
    let recent = time.saturating_sub(DETAIL);
    let mut bucket = None;
    let mut process_bucket = None;
    records.retain_mut(|r| {
        if r.time >= recent {
            return true;
        }
        let b = r.time / (30 * SECOND);
        if bucket == Some(b) {
            return false;
        }
        bucket = Some(b);
        let p = r.time / (60 * SECOND);
        if process_bucket == Some(p) {
            r.processes.clear();
        } else {
            process_bucket = Some(p);
        }
        true
    });
}

fn compact_hour(dir: &Path, hour: u64, time: u64) -> std::io::Result<()> {
    let path = dir.join(format!("{hour}.jsonl"));
    let Ok(file) = File::open(&path) else {
        return Ok(());
    };
    let mut records: VecDeque<_> = BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str::<Record>(&line).ok())
        .collect();
    compact(&mut records, time);
    let tmp = path.with_extension("tmp");
    let result = (|| {
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)?;
        for record in records {
            serde_json::to_writer(&mut file, &record)?;
            file.write_all(b"\n")?;
        }
        drop(file);
        fs::rename(&tmp, &path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub struct History {
    pub records: VecDeque<Record>,
    pub catalog: BTreeSet<Metric>,
    writer: Option<SyncSender<Record>>,
    initial: Receiver<Vec<Record>>,
    last_saved: Option<u64>,
    last_compact: u64,
}

impl History {
    pub fn new() -> Self {
        let (send, receive) = mpsc::sync_channel::<Record>(32);
        let (loaded, initial) = mpsc::channel();
        std::thread::spawn(move || {
            let dir = directory();
            let time = now();
            let records = dir.as_ref().map_or_else(Vec::new, |d| load(d, time));
            let _ = loaded.send(records);
            if let Some(dir) = &dir {
                cleanup(dir, time);
            }
            let mut hour = time / HOUR;
            while let Ok(record) = receive.recv() {
                if let Some(dir) = &dir {
                    if record.time / HOUR != hour {
                        hour = record.time / HOUR;
                        if let Err(err) = compact_hour(dir, hour.saturating_sub(1), record.time) {
                            eprintln!("Unable to compact history: {err}");
                        }
                        cleanup(dir, record.time);
                    }
                    if let Err(err) = append(dir, &record) {
                        eprintln!("Unable to save history: {err}");
                    }
                }
            }
        });
        Self {
            records: VecDeque::new(),
            catalog: BTreeSet::new(),
            writer: Some(send),
            initial,
            last_saved: None,
            last_compact: 0,
        }
    }

    pub fn record(&mut self, record: Record) {
        if let Ok(loaded) = self.initial.try_recv() {
            let mut merged: Vec<_> = loaded.into_iter().chain(self.records.drain(..)).collect();
            merged.sort_by_key(|r| r.time);
            merged.dedup_by_key(|r| r.time);
            self.catalog.extend(
                merged
                    .iter()
                    .flat_map(|r| r.metrics.iter().map(|(k, _)| k.clone())),
            );
            self.records = merged.into();
            compact(&mut self.records, record.time);
        }
        if self
            .last_saved
            .is_none_or(|t| record.time < t || record.time - t >= PERIOD)
            && let Some(writer) = &self.writer
        {
            if writer.try_send(record.clone()).is_ok() {
                self.last_saved = Some(record.time);
            }
        }
        self.catalog
            .extend(record.metrics.iter().map(|(k, _)| k.clone()));
        let time = record.time;
        if self.records.back().is_none_or(|r| r.time < time) {
            self.records.push_back(record);
        }
        if time < self.last_compact || time - self.last_compact >= 30 * SECOND {
            compact(&mut self.records, time);
            self.last_compact = time;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn record(time: u64) -> Record {
        Record {
            time,
            metrics: vec![(Metric::new(Group::Cpu, Kind::Usage, ""), 42.)],
            processes: vec![],
        }
    }
    #[test]
    fn compaction_keeps_detail_and_bounds_retention() {
        let time = RETENTION * 2;
        let mut records: VecDeque<_> = (0..=time / SECOND).map(|s| record(s * SECOND)).collect();
        compact(&mut records, time);
        assert!(records.front().unwrap().time >= time - RETENTION);
        assert!(records.iter().filter(|r| r.time >= time - DETAIL).count() >= 600);
        assert!(records.len() < 4000);
    }
    #[test]
    fn storage_roundtrip_and_corrupt_lines() {
        let dir = std::env::temp_dir().join(format!("argus-history-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let time = now();
        append(&dir, &record(time)).unwrap();
        OpenOptions::new()
            .append(true)
            .open(hour_path(&dir, time))
            .unwrap()
            .write_all(b"bad\n")
            .unwrap();
        let records = load(&dir, time);
        assert_eq!(records.len(), 1);
        assert_eq!(
            records[0].value(&Metric::new(Group::Cpu, Kind::Usage, "")),
            Some(42.)
        );
        fs::remove_dir_all(dir).unwrap();
    }
}

pub fn local_time(time: u64, format: &std::ffi::CStr) -> String {
    let seconds = (time / SECOND) as libc::time_t;
    let mut tm = std::mem::MaybeUninit::<libc::tm>::uninit();
    let mut buf = [0u8; 80];
    // The output buffer and tm storage are valid for the duration of both calls.
    unsafe {
        if libc::localtime_r(&seconds, tm.as_mut_ptr()).is_null() {
            return "—".into();
        }
        let len = libc::strftime(
            buf.as_mut_ptr().cast(),
            buf.len(),
            format.as_ptr(),
            tm.as_ptr(),
        );
        String::from_utf8_lossy(&buf[..len]).into_owned()
    }
}

pub fn nearest(records: &VecDeque<Record>, time: u64) -> Option<&Record> {
    let i = records.partition_point(|r| r.time < time);
    match (
        i.checked_sub(1).and_then(|n| records.get(n)),
        records.get(i),
    ) {
        (Some(a), Some(b)) => Some(if time - a.time <= b.time - time { a } else { b }),
        (a, b) => a.or(b),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Axis {
    pub min: f64,
    pub max: f64,
}

impl Axis {
    pub fn for_values(unit: Unit, values: impl Iterator<Item = f64>) -> Self {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for n in values.filter(|v| v.is_finite()) {
            lo = lo.min(n);
            hi = hi.max(n);
        }
        if unit == Unit::Percent {
            return Self {
                min: 0.,
                max: (hi / 4.).ceil().max(2.) * 4.,
            };
        }
        if !hi.is_finite() {
            return Self {
                min: 0.,
                max: unit.floor_limit(),
            };
        }
        let floor = unit.floor_limit();
        if unit == Unit::Celsius {
            let min = (lo / 10.).floor() * 10.;
            let max = ((hi / 10.).ceil() + 1.) * 10.;
            return Self {
                min,
                max: max.max(min + 40.),
            };
        }
        let target = (hi / 4.).max(floor / 4.);
        let power = 10f64.powf(target.log10().floor());
        let step = [1., 2., 5., 10.]
            .into_iter()
            .map(|n| n * power)
            .find(|n| *n >= target)
            .unwrap_or(power * 10.);
        Self {
            min: 0.,
            max: step * 4.,
        }
    }
    pub fn fraction(self, value: f64) -> f32 {
        ((value - self.min) / (self.max - self.min)).clamp(0., 1.) as f32
    }
}

#[cfg(test)]
mod axis_tests {
    use super::*;
    #[test]
    fn axes_and_nearest() {
        let axis = Axis::for_values(Unit::Percent, [35.].into_iter());
        assert!(axis.max >= 35. && axis.max <= 100.);
        let axis = Axis::for_values(Unit::Celsius, [36., 49.].into_iter());
        assert!(axis.min <= 36. && axis.max >= 49.);
        let records = [100, 200]
            .into_iter()
            .map(|time| Record {
                time,
                metrics: vec![],
                processes: vec![],
            })
            .collect();
        assert_eq!(nearest(&records, 149).unwrap().time, 100);
        assert_eq!(nearest(&records, 151).unwrap().time, 200);
    }
}

pub fn process_record(records: &VecDeque<Record>, time: u64) -> Option<&Record> {
    let i = records.partition_point(|r| r.time < time);
    records
        .iter()
        .take(i)
        .rev()
        .find(|r| !r.processes.is_empty())
        .into_iter()
        .chain(records.iter().skip(i).find(|r| !r.processes.is_empty()))
        .min_by_key(|r| r.time.abs_diff(time))
        .filter(|r| r.time.abs_diff(time) <= 90 * SECOND)
}

pub fn process_average(records: &VecDeque<Record>, start: u64, end: u64) -> Vec<Process> {
    #[derive(Default)]
    struct Sum {
        last: Option<Process>,
        cpu: (f64, u64),
        gpu: (f64, u64),
        rss: (u64, u64),
        io: [(f64, u64); 3],
    }
    let mut sums = BTreeMap::new();
    let mut count = 0;
    for record in records
        .iter()
        .filter(|r| r.time >= start && r.time <= end && !r.processes.is_empty())
    {
        count += 1;
        for p in &record.processes {
            let sum: &mut Sum = sums.entry(p.identity()).or_default();
            if let Some(v) = p.cpu {
                sum.cpu.0 += v;
                sum.cpu.1 += 1;
            }
            if let Some(v) = p.gpu {
                sum.gpu.0 += v;
                sum.gpu.1 += 1;
            }
            if let Some(v) = p.rss {
                sum.rss.0 = sum.rss.0.saturating_add(v);
                sum.rss.1 += 1;
            }
            for (slot, value) in sum.io.iter_mut().zip(p.io) {
                if let Some(v) = value {
                    slot.0 += v;
                    slot.1 += 1;
                }
            }
            sum.last = Some(p.clone());
        }
    }
    sums.into_values()
        .filter_map(|sum| {
            let mut p = sum.last?;
            // Processes that ended during the interval contribute zero after exit.
            p.cpu = (sum.cpu.1 > 0).then(|| sum.cpu.0 / count as f64);
            p.gpu = (sum.gpu.1 > 0).then(|| sum.gpu.0 / count as f64);
            p.rss = (sum.rss.1 > 0).then(|| sum.rss.0 / count);
            p.io = sum.io.map(|(v, n)| (n > 0).then(|| v / count as f64));
            Some(p)
        })
        .collect()
}

#[cfg(test)]
mod process_tests {
    use super::*;

    fn process(pid: u32, start: u64, cpu: Option<f64>) -> Process {
        Process {
            pid,
            start,
            name: format!("process-{pid}"),
            cpu,
            gpu: cpu,
            rss: Some(1024),
            io: [Some(10.), None, None],
            threads: Some(2),
            handles: None,
        }
    }

    #[test]
    fn average_separates_reused_pids_and_accounts_for_exit() {
        let records: VecDeque<_> = [
            (1000, vec![process(1, 10, Some(20.))]),
            (2000, vec![process(1, 20, Some(40.))]),
        ]
        .into_iter()
        .map(|(time, processes)| Record {
            time,
            metrics: vec![],
            processes,
        })
        .collect();
        let average = process_average(&records, 1000, 2000);
        assert_eq!(average.len(), 2);
        assert_eq!(average[0].cpu, Some(10.));
        assert_eq!(average[1].gpu, Some(20.));
        assert_eq!(average[0].rss, Some(512));
        assert_eq!(
            process_record(&records, 1900).unwrap().processes[0].start,
            20
        );
    }

    #[test]
    fn rotated_file_preserves_recent_and_compacts_older_points() {
        let dir =
            std::env::temp_dir().join(format!("argus-history-rotate-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for i in 0..60 {
            let record = Record {
                time: i * SECOND,
                metrics: vec![],
                processes: vec![process(1, 10, Some(1.))],
            };
            append(&dir, &record).unwrap();
        }
        compact_hour(&dir, 0, DETAIL + 60 * SECOND).unwrap();
        let records = load(&dir, DETAIL + 60 * SECOND);
        assert!(records.len() <= 3);
        assert_eq!(
            records.iter().filter(|r| !r.processes.is_empty()).count(),
            1
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
