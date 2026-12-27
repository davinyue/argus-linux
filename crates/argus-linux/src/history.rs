//! Unprivileged system and process history, stored in hourly files.
use crate::sample::{Row, Sample};
use crate::settings::HistorySettings;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, OnceLock, RwLock,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const SECOND: u64 = 1000;
pub const DETAIL: u64 = 600 * SECOND;
pub const RETENTION: u64 = 86400 * SECOND;
const DAY: u64 = 86400 * SECOND;
const PERIOD: u64 = 5 * SECOND;
pub const PROCESS_PERIOD: u64 = PERIOD;
const HOUR: u64 = 3600 * SECOND;
const MINUTE: u64 = 60 * SECOND;
const IN_MEMORY_MAX_RETENTION: u64 = 24 * HOUR;
const INTERNER_LIMIT: usize = 8192;

mod arc_str_serde {
    use super::*;
    use serde::de::Visitor;

    pub fn serialize<S>(value: &Arc<str>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(value)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Arc<str>, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ArcStrVisitor;

        impl<'de> Visitor<'de> for ArcStrVisitor {
            type Value = Arc<str>;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a string")
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(Arc::from(v))
            }

            fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
                Ok(Arc::from(v))
            }
        }

        deserializer.deserialize_str(ArcStrVisitor)
    }
}

#[derive(Default)]
struct NameInterner {
    names: HashSet<Arc<str>>,
    last_layout: Arc<[Metric]>,
}

impl NameInterner {
    fn intern(&mut self, s: &str) -> Arc<str> {
        if let Some(existing) = self.names.get(s) {
            return Arc::clone(existing);
        }
        if self.names.len() > INTERNER_LIMIT {
            self.names.clear();
        }
        let arc: Arc<str> = Arc::from(s);
        self.names.insert(Arc::clone(&arc));
        arc
    }

    fn intern_arc(&mut self, value: &mut Arc<str>) {
        if let Some(existing) = self.names.get(value.as_ref()) {
            *value = Arc::clone(existing);
            return;
        }
        if self.names.len() > INTERNER_LIMIT {
            self.names.clear();
        }
        self.names.insert(Arc::clone(value));
    }

    // Adjacent samples normally have the same ordered set of devices and metrics.
    // Retain just the last layout so hotplug cannot grow an unbounded interner.
    fn pack_metrics(&mut self, metrics: &mut MetricValues) {
        let MetricValues::Pairs(pairs) = metrics else {
            return;
        };
        if pairs.is_empty() {
            return;
        }
        let same = self.last_layout.iter().eq(pairs.iter().map(|(key, _)| key));
        if !same {
            self.last_layout = pairs
                .iter_mut()
                .map(|(key, _)| {
                    self.intern_arc(&mut key.device);
                    key.clone()
                })
                .collect();
        }
        *metrics = MetricValues::Packed {
            keys: self.last_layout.clone(),
            values: pairs.iter().map(|(_, v)| *v).collect(),
        };
    }

    fn intern_record(&mut self, record: &mut Record) {
        self.pack_metrics(&mut record.metrics);
        for process in &mut record.processes {
            self.intern_arc(&mut process.name);
        }
    }
}

fn empty_arc_str() -> Arc<str> {
    static EMPTY: OnceLock<Arc<str>> = OnceLock::new();
    Arc::clone(EMPTY.get_or_init(|| Arc::from("")))
}

fn is_empty_io(io: &[Option<f32>; 3]) -> bool {
    io.iter().all(Option::is_none)
}

fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn finite_f32(value: Option<f64>) -> Option<f32> {
    value.filter(|v| v.is_finite()).map(|v| v as f32)
}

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
            Self::Read | Self::Write | Self::Traffic => {
                if group == Group::Network {
                    Unit::NetworkRate
                } else {
                    Unit::BytesPerSecond
                }
            }
            Self::Used
            | Self::Committed
            | Self::Cached
            | Self::Reclaim
            | Self::Unreclaim
            | Self::Dedicated
            | Self::Shared => Unit::Bytes,
            Self::Processes | Self::Threads | Self::Handles => Unit::Count,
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
    NetworkRate,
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
            Self::Bytes => crate::units::format_bytes(n),
            Self::BytesPerSecond => crate::units::format_byte_rate(n),
            Self::NetworkRate => crate::units::format_network_rate(n),
            Self::Count => format!("{n:.0}"),
        }
    }
    pub fn floor_limit(self) -> f64 {
        match self {
            Self::Percent => 100.,
            Self::Celsius => 100.,
            Self::Bytes => 1_048_576.,
            Self::BytesPerSecond | Self::NetworkRate => 1024.,
            _ => 1.,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Metric {
    pub group: Group,
    pub kind: Kind,
    #[serde(with = "arc_str_serde")]
    pub device: Arc<str>,
}

impl Metric {
    pub fn new(group: Group, kind: Kind, device: &str) -> Self {
        Self {
            group,
            kind,
            device: if device.is_empty() {
                empty_arc_str()
            } else {
                Arc::from(device)
            },
        }
    }
    pub fn unit(&self) -> Unit {
        self.kind.unit(self.group)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Process {
    pub pid: u32,
    pub start: u64,
    #[serde(with = "arc_str_serde")]
    pub name: Arc<str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rss: Option<u64>,
    #[serde(default, skip_serializing_if = "is_empty_io")]
    pub io: [Option<f32>; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threads: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handles: Option<u32>,
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub badges: u16,
}

impl Process {
    pub fn identity(&self) -> (u32, u64) {
        (self.pid, self.start)
    }
}

// Keep the on-disk array of (metric, value) pairs unchanged. Only the in-memory
// history shares keys, and each sample still owns its full-precision values.
#[derive(Clone, Debug, Deserialize)]
#[serde(from = "Vec<(Metric, f64)>")]
pub enum MetricValues {
    Pairs(Vec<(Metric, f64)>),
    Packed {
        keys: Arc<[Metric]>,
        values: Box<[f64]>,
    },
}

impl Default for MetricValues {
    fn default() -> Self {
        Self::Pairs(Vec::new())
    }
}

impl From<Vec<(Metric, f64)>> for MetricValues {
    fn from(pairs: Vec<(Metric, f64)>) -> Self {
        Self::Pairs(pairs)
    }
}

impl Serialize for MetricValues {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Pairs(pairs) => pairs.serialize(serializer),
            Self::Packed { keys, values } => serializer.collect_seq(keys.iter().zip(values)),
        }
    }
}

impl MetricValues {
    fn extend_catalog(&self, catalog: &mut BTreeSet<Metric>) {
        match self {
            Self::Pairs(pairs) => catalog.extend(pairs.iter().map(|(k, _)| k.clone())),
            Self::Packed { keys, .. } => catalog.extend(keys.iter().cloned()),
        }
    }

    fn into_pairs(self) -> Vec<(Metric, f64)> {
        match self {
            Self::Pairs(pairs) => pairs,
            Self::Packed { keys, values } => keys.iter().cloned().zip(values.into_vec()).collect(),
        }
    }

    #[cfg(test)]
    fn pairs_mut(&mut self) -> &mut Vec<(Metric, f64)> {
        let Self::Pairs(pairs) = self else {
            panic!("expected unpacked sample")
        };
        pairs
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Record {
    pub time: u64,
    pub metrics: MetricValues,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub peak_metrics: Vec<(Metric, f64)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub processes: Vec<Process>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub rolled_up: bool,
}

#[derive(Deserialize)]
struct MetricsOnlyRecord {
    time: u64,
    metrics: Vec<(Metric, f64)>,
    #[serde(default)]
    peak_metrics: Vec<(Metric, f64)>,
    #[serde(default)]
    rolled_up: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryRecordConfig {
    pub enabled: bool,
    pub processor_details: bool,
    pub sensors: bool,
    pub memory_details: bool,
    pub system_counts: bool,
    pub per_disk: bool,
    pub per_nic: bool,
    pub per_gpu: bool,
    pub battery_details: bool,
    pub process_disk_io: bool,
    pub process_gpu_and_counts: bool,
    pub max_processes_per_frame: Option<usize>,
    pub hot_detail_ms: u64,
    pub retention_ms: u64,
    pub retention_max_bytes: Option<u64>,
    pub rollup_after_ms: Option<u64>,
}

impl Default for HistoryRecordConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            processor_details: true,
            sensors: true,
            memory_details: true,
            system_counts: true,
            per_disk: true,
            per_nic: true,
            per_gpu: true,
            battery_details: true,
            process_disk_io: true,
            process_gpu_and_counts: true,
            max_processes_per_frame: Some(20),
            hot_detail_ms: 300 * SECOND,
            retention_ms: RETENTION,
            retention_max_bytes: Some(500 * 1024 * 1024),
            rollup_after_ms: Some(7 * DAY),
        }
    }
}

impl HistoryRecordConfig {
    pub fn from_settings(s: &HistorySettings) -> Self {
        Self {
            enabled: s.enabled,
            processor_details: s.processor_details,
            sensors: s.sensors,
            memory_details: s.memory_details,
            system_counts: s.system_counts,
            per_disk: s.per_disk,
            per_nic: s.per_nic,
            per_gpu: s.per_gpu,
            battery_details: s.battery_details,
            process_disk_io: s.process_disk_io,
            process_gpu_and_counts: s.process_gpu_and_counts,
            max_processes_per_frame: s.max_processes_per_frame,
            hot_detail_ms: 300 * SECOND,
            retention_ms: s
                .retention_days
                .map_or(u64::MAX, |days| u64::from(days).saturating_mul(DAY)),
            retention_max_bytes: s.retention_max_mb.map(|mb| mb.saturating_mul(1024 * 1024)),
            rollup_after_ms: s
                .rollup_after_days
                .map(|days| u64::from(days).saturating_mul(DAY)),
        }
    }

    pub fn in_memory_retention_ms(&self) -> u64 {
        self.retention_ms.min(IN_MEMORY_MAX_RETENTION)
    }
}

fn row_io_total(r: &Row) -> f64 {
    r.io.iter()
        .flatten()
        .copied()
        .filter(|v| v.is_finite() && *v > 0.0)
        .sum()
}

fn select_top_processes<'a>(
    active: &[&'a Row],
    limit: usize,
    include_io: bool,
    include_gpu: bool,
) -> Vec<&'a Row> {
    if limit == 0 {
        return Vec::new();
    }
    if active.len() <= limit {
        return active.to_vec();
    }

    let mut cpu_ranked: Vec<(usize, f64)> = active
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let v = r.cpu.filter(|v| v.is_finite() && *v > 0.0)?;
            Some((i, v))
        })
        .collect();
    cpu_ranked.sort_by(|&(ia, va), &(ib, vb)| {
        vb.total_cmp(&va)
            .then_with(|| active[ia].pid.cmp(&active[ib].pid))
            .then_with(|| ia.cmp(&ib))
    });

    let mut rss_ranked: Vec<(usize, u64)> = active
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let v = r.rss_kib.filter(|&v| v > 0)?;
            Some((i, v))
        })
        .collect();
    rss_ranked.sort_by(|&(ia, va), &(ib, vb)| {
        vb.cmp(&va)
            .then_with(|| active[ia].pid.cmp(&active[ib].pid))
            .then_with(|| ia.cmp(&ib))
    });

    let mut lists: Vec<Vec<usize>> = Vec::with_capacity(4);
    lists.push(cpu_ranked.into_iter().map(|(i, _)| i).collect());
    lists.push(rss_ranked.into_iter().map(|(i, _)| i).collect());

    if include_io {
        let mut io_ranked: Vec<(usize, f64)> = active
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                let v = row_io_total(r);
                (v > 0.0).then_some((i, v))
            })
            .collect();
        io_ranked.sort_by(|&(ia, va), &(ib, vb)| {
            vb.total_cmp(&va)
                .then_with(|| active[ia].pid.cmp(&active[ib].pid))
                .then_with(|| ia.cmp(&ib))
        });
        lists.push(io_ranked.into_iter().map(|(i, _)| i).collect());
    }

    if include_gpu {
        let mut gpu_ranked: Vec<(usize, f64)> = active
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                let v = r.gpu.filter(|v| v.is_finite() && *v > 0.0)?;
                Some((i, v))
            })
            .collect();
        gpu_ranked.sort_by(|&(ia, va), &(ib, vb)| {
            vb.total_cmp(&va)
                .then_with(|| active[ia].pid.cmp(&active[ib].pid))
                .then_with(|| ia.cmp(&ib))
        });
        lists.push(gpu_ranked.into_iter().map(|(i, _)| i).collect());
    }

    let mut cursors = [0usize; 4];
    let mut picked = vec![false; active.len()];
    let mut selected = Vec::with_capacity(limit);

    while selected.len() < limit {
        let mut progressed = false;
        for (dim, list) in lists.iter().enumerate() {
            while let Some(&idx) = list.get(cursors[dim]) {
                cursors[dim] += 1;
                if !picked[idx] {
                    picked[idx] = true;
                    selected.push(idx);
                    progressed = true;
                    break;
                }
            }
            if selected.len() >= limit {
                break;
            }
        }
        if !progressed {
            break;
        }
    }

    if selected.len() < limit {
        let mut remaining: Vec<usize> = (0..active.len()).filter(|&i| !picked[i]).collect();
        remaining.sort_by(|&a, &b| {
            let ra = active[a];
            let rb = active[b];
            rb.rss_kib
                .unwrap_or(0)
                .cmp(&ra.rss_kib.unwrap_or(0))
                .then_with(|| {
                    let ca = ra
                        .cpu
                        .filter(|v| v.is_finite())
                        .unwrap_or(f64::NEG_INFINITY);
                    let cb = rb
                        .cpu
                        .filter(|v| v.is_finite())
                        .unwrap_or(f64::NEG_INFINITY);
                    cb.total_cmp(&ca)
                })
                .then_with(|| ra.pid.cmp(&rb.pid))
                .then_with(|| a.cmp(&b))
        });
        for idx in remaining.into_iter().take(limit - selected.len()) {
            picked[idx] = true;
            selected.push(idx);
        }
    }

    selected.sort_unstable();
    selected.into_iter().map(|i| active[i]).collect()
}

fn push_metric(
    metrics: &mut Vec<(Metric, f64)>,
    group: Group,
    kind: Kind,
    device: &str,
    value: Option<f64>,
) {
    if let Some(value) = value.filter(|v| v.is_finite() && (*v >= 0. || kind == Kind::Temperature))
    {
        metrics.push((Metric::new(group, kind, device), value));
    }
}

#[allow(clippy::too_many_arguments)]
fn record_gpu_metrics(
    name: &str,
    util: Option<f64>,
    dedicated_used: Option<u64>,
    shared_used: Option<u64>,
    temperature: Option<f64>,
    board_power: Option<f64>,
    clock_mhz: Option<f64>,
    fan_rpm: Option<u32>,
    voltage_mv: Option<u32>,
    cfg: &HistoryRecordConfig,
    metrics: &mut Vec<(Metric, f64)>,
) {
    use Group::Gpu;
    use Kind::*;
    if cfg.per_gpu {
        push_metric(metrics, Gpu, Usage, name, util);
        push_metric(
            metrics,
            Gpu,
            Dedicated,
            name,
            dedicated_used.map(|v| v as f64),
        );
        push_metric(metrics, Gpu, Shared, name, shared_used.map(|v| v as f64));
    }
    if cfg.sensors {
        push_metric(metrics, Gpu, Temperature, name, temperature);
        push_metric(metrics, Gpu, Power, name, board_power);
        push_metric(metrics, Gpu, Frequency, name, clock_mhz);
        push_metric(metrics, Gpu, Fan, name, fan_rpm.map(f64::from));
        push_metric(
            metrics,
            Gpu,
            Voltage,
            name,
            voltage_mv.map(|v| f64::from(v) / 1000.),
        );
    }
}

impl Record {
    #[cfg(test)]
    pub fn from_sample(s: &Sample, time: u64, include_processes: bool) -> Self {
        Self::from_sample_with_config(s, time, include_processes, &HistoryRecordConfig::default())
    }

    pub fn from_sample_with_config(
        s: &Sample,
        time: u64,
        include_processes: bool,
        cfg: &HistoryRecordConfig,
    ) -> Self {
        if !cfg.enabled {
            return Self {
                time,
                metrics: MetricValues::default(),
                peak_metrics: Vec::new(),
                processes: Vec::new(),
                rolled_up: false,
            };
        }

        use Group::*;
        use Kind::*;
        let mut metrics = Vec::new();
        let mut add = |group, kind, device: &str, value: Option<f64>| {
            push_metric(&mut metrics, group, kind, device, value);
        };
        add(Cpu, Usage, "", s.cpu);
        if cfg.processor_details {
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
        }
        if cfg.sensors {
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
        }
        add(Memory, Used, "", Some(s.memory_kib as f64 * 1024.));
        if cfg.memory_details {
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
        }
        add(
            Disk,
            Traffic,
            "",
            s.rates[0].zip(s.rates[1]).map(|(a, b)| a + b),
        );
        if cfg.per_disk || cfg.sensors {
            for (id, d) in &s.hw.disks {
                let name = if d.model.is_empty() {
                    id.clone()
                } else {
                    format!("{} · {id}", d.model)
                };
                if cfg.per_disk {
                    add(Disk, Read, &name, d.point.read);
                    add(Disk, Write, &name, d.point.write);
                    add(Disk, Active, &name, d.point.active);
                    add(Disk, Response, &name, d.point.response);
                }
                if cfg.sensors {
                    add(Disk, Temperature, &name, d.temp);
                }
            }
        }
        add(
            Network,
            Traffic,
            "",
            s.rates[2].zip(s.rates[3]).map(|(a, b)| a + b),
        );
        if cfg.per_nic {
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
        }
        add(Gpu, Usage, "", s.hw.busy);
        if cfg.per_gpu || cfg.sensors {
            for gpu in &s.hw.gpus {
                let name = format!("{} · {}", gpu.name, gpu.id);
                record_gpu_metrics(
                    &name,
                    gpu.point.util,
                    gpu.point.dedicated_used,
                    gpu.point.shared_used,
                    gpu.temperature,
                    gpu.board_power,
                    gpu.clock_mhz,
                    gpu.fan_rpm,
                    gpu.voltage_mv,
                    cfg,
                    &mut metrics,
                );
            }
        }
        for (name, values) in batteries() {
            for (kind, value) in values {
                if kind == Kind::Charge || cfg.battery_details {
                    push_metric(&mut metrics, Battery, kind, &name, Some(value));
                }
            }
        }
        if cfg.system_counts {
            push_metric(
                &mut metrics,
                System,
                Processes,
                "",
                Some(s.rows.len() as f64),
            );
            push_metric(
                &mut metrics,
                System,
                Threads,
                "",
                Some(s.rows.iter().filter_map(|r| r.threads).sum::<u64>() as f64),
            );
            push_metric(
                &mut metrics,
                System,
                Handles,
                "",
                s.hw.handles.parse::<f64>().ok(),
            );
        }
        let processes = if include_processes && cfg.max_processes_per_frame != Some(0) {
            let active: Vec<&Row> = s
                .rows
                .iter()
                .filter(|r| {
                    !(r.rss_kib.is_none()
                        && r.cpu.is_none_or(|v| v <= 0.0)
                        && r.gpu.is_none_or(|v| v <= 0.0)
                        && r.io.iter().all(|v| v.is_none_or(|x| x <= 0.0)))
                })
                .collect();
            let chosen = match cfg.max_processes_per_frame {
                Some(limit) => select_top_processes(
                    &active,
                    limit,
                    cfg.process_disk_io,
                    cfg.process_gpu_and_counts,
                ),
                None => active,
            };
            chosen
                .into_iter()
                .map(|r| Process {
                    pid: r.pid,
                    start: r.start,
                    name: Arc::from(r.name.as_str()),
                    cpu: finite_f32(r.cpu),
                    gpu: cfg
                        .process_gpu_and_counts
                        .then(|| finite_f32(r.gpu))
                        .flatten(),
                    rss: r.rss_kib.map(|v| v.saturating_mul(1024)),
                    io: if cfg.process_disk_io {
                        r.io.map(finite_f32)
                    } else {
                        [None, None, None]
                    },
                    threads: cfg
                        .process_gpu_and_counts
                        .then(|| r.threads.map(|n| u32::try_from(n).unwrap_or(u32::MAX)))
                        .flatten(),
                    handles: cfg
                        .process_gpu_and_counts
                        .then(|| r.fds.map(|n| u32::try_from(n).unwrap_or(u32::MAX)))
                        .flatten(),
                    badges: r.badges.bits(),
                })
                .collect()
        } else {
            Vec::new()
        };
        Self {
            time,
            metrics: metrics.into(),
            peak_metrics: Vec::new(),
            processes,
            rolled_up: false,
        }
    }

    pub fn value(&self, metric: &Metric) -> Option<f64> {
        match &self.metrics {
            MetricValues::Pairs(pairs) => {
                pairs.iter().find(|(key, _)| key == metric).map(|(_, v)| *v)
            }
            MetricValues::Packed { keys, values } => {
                keys.iter().position(|key| key == metric).map(|i| values[i])
            }
        }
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

pub fn default_directory() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/state")))?;
    Some(state.join("argus-linux/history"))
}

pub fn resolve_directory(custom: Option<&str>) -> Option<PathBuf> {
    custom
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(default_directory)
}

fn hour_path(dir: &Path, time: u64) -> PathBuf {
    dir.join(format!("{}.jsonl", time / HOUR))
}

fn parse_hour_filename(path: &Path) -> Option<u64> {
    if !path.extension().is_some_and(|v| v == "jsonl") {
        return None;
    }
    path.file_stem()?.to_str()?.parse::<u64>().ok()
}

/// Extracts the leading `"time": <u64>` field from a JSONL record without allocating.
fn extract_json_time(line: &str) -> Option<u64> {
    let rest = line.trim_start().strip_prefix('{')?.trim_start();
    let after_key = rest.strip_prefix("\"time\"")?.trim_start();
    let after_colon = after_key.strip_prefix(':')?.trim_start();
    let digits_len = after_colon
        .bytes()
        .take_while(|b| b.is_ascii_digit())
        .count();
    if digits_len == 0 {
        return None;
    }
    let next = after_colon.as_bytes().get(digits_len).copied();
    if next.is_some_and(|b| b != b',' && b != b'}' && !b.is_ascii_whitespace()) {
        return None;
    }
    after_colon[..digits_len].parse::<u64>().ok()
}

#[cfg(test)]
fn load(dir: &Path, time: u64) -> Vec<Record> {
    load_with(dir, time, DETAIL, RETENTION)
}

fn load_with(dir: &Path, time: u64, hot_detail_ms: u64, retention_ms: u64) -> Vec<Record> {
    let cutoff = time.saturating_sub(retention_ms);
    let detail = time.saturating_sub(hot_detail_ms);
    let mut interner = NameInterner::default();
    let mut records = VecDeque::new();
    let mut since_compact = 0usize;
    for hour in cutoff / HOUR..=time / HOUR {
        let Ok(file) = File::open(dir.join(format!("{hour}.jsonl"))) else {
            continue;
        };
        let old_hour = hour < detail / HOUR;
        for line in BufReader::new(file).lines().map_while(Result::ok) {
            let is_old = old_hour || extract_json_time(&line).is_some_and(|t| t < detail);
            if is_old {
                if let Ok(mut parsed) = serde_json::from_str::<MetricsOnlyRecord>(&line)
                    && parsed.time >= cutoff
                    && parsed.time <= time
                {
                    let mut metrics = MetricValues::from(parsed.metrics);
                    interner.pack_metrics(&mut metrics);
                    for (metric, _) in &mut parsed.peak_metrics {
                        interner.intern_arc(&mut metric.device);
                    }
                    records.push_back(Record {
                        time: parsed.time,
                        metrics,
                        peak_metrics: parsed.peak_metrics,
                        processes: Vec::new(),
                        rolled_up: parsed.rolled_up,
                    });
                    since_compact += 1;
                    if since_compact >= 2048 {
                        compact_memory_with(&mut records, time, hot_detail_ms, retention_ms);
                        since_compact = 0;
                    }
                }
            } else if let Ok(mut record) = serde_json::from_str::<Record>(&line)
                && record.time >= cutoff
                && record.time <= time
            {
                if record.time < detail {
                    record.processes = Vec::new();
                }
                interner.intern_record(&mut record);
                records.push_back(record);
                since_compact += 1;
                if since_compact >= 2048 {
                    compact_memory_with(&mut records, time, hot_detail_ms, retention_ms);
                    since_compact = 0;
                }
            }
        }
    }
    compact_memory_with(&mut records, time, hot_detail_ms, retention_ms);
    let mut records: Vec<_> = records.into_iter().collect();
    records.sort_by_key(|r| r.time);
    records.dedup_by_key(|r| r.time);
    records
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DiskPolicy {
    retention_ms: u64,
    retention_max_bytes: Option<u64>,
    rollup_after_ms: Option<u64>,
    max_processes_per_frame: Option<usize>,
}

impl From<&HistoryRecordConfig> for DiskPolicy {
    fn from(cfg: &HistoryRecordConfig) -> Self {
        Self {
            retention_ms: cfg.retention_ms,
            retention_max_bytes: cfg.retention_max_bytes,
            rollup_after_ms: cfg.rollup_after_ms,
            max_processes_per_frame: cfg.max_processes_per_frame,
        }
    }
}

fn list_hour_files(dir: &Path) -> Vec<(u64, PathBuf, u64)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if let Some(hour) = parse_hour_filename(&path) {
            let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
            files.push((hour, path, len));
        }
    }
    files.sort_by_key(|(hour, _, _)| *hour);
    files
}

fn cleanup_policy(dir: &Path, time: u64, policy: DiskPolicy) {
    let current_hour = time / HOUR;
    let oldest = if policy.retention_ms == u64::MAX {
        0
    } else {
        time.saturating_sub(policy.retention_ms) / HOUR
    };
    let mut files = list_hour_files(dir);
    if oldest > 0 {
        files.retain(|(hour, path, _)| {
            if *hour < oldest {
                let _ = fs::remove_file(path);
                false
            } else {
                true
            }
        });
    }
    if let Some(max_bytes) = policy.retention_max_bytes {
        let mut total: u64 = files.iter().map(|(_, _, len)| *len).sum();
        for (hour, path, len) in &files {
            if total <= max_bytes {
                break;
            }
            if *hour >= current_hour {
                break;
            }
            if fs::remove_file(path).is_ok() {
                total = total.saturating_sub(*len);
            }
        }
    }
}

fn max_opt_f32(a: Option<f32>, b: Option<f32>) -> Option<f32> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, y) => x.or(y),
    }
}

fn max_opt_u64(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, y) => x.or(y),
    }
}

fn max_opt_u32(a: Option<u32>, b: Option<u32>) -> Option<u32> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, y) => x.or(y),
    }
}

fn process_io_sum(p: &Process) -> f64 {
    p.io.iter()
        .flatten()
        .copied()
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(f64::from)
        .sum()
}

/// Aggregates fine-grained records into 1-minute buckets preserving per-minute averages,
/// per-minute peaks, and the highest-usage processes per minute.
fn rollup_records_to_minute(records: Vec<Record>, max_procs: Option<usize>) -> Vec<Record> {
    struct MetricAgg {
        sum: f64,
        count: u64,
        max: f64,
    }
    struct MinuteBucket {
        time: u64,
        metrics: BTreeMap<Metric, MetricAgg>,
        processes: BTreeMap<(u32, u64), Process>,
    }

    let mut buckets: BTreeMap<u64, MinuteBucket> = BTreeMap::new();
    for rec in records {
        let minute = rec.time / MINUTE;
        let bucket = buckets.entry(minute).or_insert_with(|| MinuteBucket {
            time: rec.time,
            metrics: BTreeMap::new(),
            processes: BTreeMap::new(),
        });
        bucket.time = bucket.time.min(rec.time);

        for (metric, val) in rec.metrics.into_pairs() {
            if !val.is_finite() {
                continue;
            }
            bucket
                .metrics
                .entry(metric)
                .and_modify(|agg| {
                    agg.sum += val;
                    agg.count += 1;
                    if val > agg.max {
                        agg.max = val;
                    }
                })
                .or_insert(MetricAgg {
                    sum: val,
                    count: 1,
                    max: val,
                });
        }
        for (metric, peak) in rec.peak_metrics {
            if !peak.is_finite() {
                continue;
            }
            if let Some(agg) = bucket.metrics.get_mut(&metric)
                && peak > agg.max
            {
                agg.max = peak;
            }
        }
        for proc_item in rec.processes {
            let id = proc_item.identity();
            bucket
                .processes
                .entry(id)
                .and_modify(|existing| {
                    existing.name = Arc::clone(&proc_item.name);
                    existing.cpu = max_opt_f32(existing.cpu, proc_item.cpu);
                    existing.gpu = max_opt_f32(existing.gpu, proc_item.gpu);
                    existing.rss = max_opt_u64(existing.rss, proc_item.rss);
                    for i in 0..3 {
                        existing.io[i] = max_opt_f32(existing.io[i], proc_item.io[i]);
                    }
                    existing.threads = max_opt_u32(existing.threads, proc_item.threads);
                    existing.handles = max_opt_u32(existing.handles, proc_item.handles);
                    existing.badges |= proc_item.badges;
                })
                .or_insert(proc_item);
        }
    }

    buckets
        .into_values()
        .map(|bucket| {
            let mut metrics = Vec::with_capacity(bucket.metrics.len());
            let mut peak_metrics = Vec::with_capacity(bucket.metrics.len());
            for (metric, agg) in bucket.metrics {
                let avg = agg.sum / agg.count as f64;
                metrics.push((metric.clone(), avg));
                peak_metrics.push((metric, agg.max));
            }
            let mut processes: Vec<Process> = bucket.processes.into_values().collect();
            if let Some(limit) = max_procs {
                if limit == 0 {
                    processes.clear();
                } else if processes.len() > limit {
                    processes.sort_by(|a, b| {
                        let ca = a.cpu.unwrap_or(-1.0);
                        let cb = b.cpu.unwrap_or(-1.0);
                        cb.total_cmp(&ca)
                            .then_with(|| b.rss.unwrap_or(0).cmp(&a.rss.unwrap_or(0)))
                            .then_with(|| b.gpu.unwrap_or(-1.0).total_cmp(&a.gpu.unwrap_or(-1.0)))
                            .then_with(|| process_io_sum(b).total_cmp(&process_io_sum(a)))
                            .then_with(|| a.pid.cmp(&b.pid))
                    });
                    processes.truncate(limit);
                }
            }
            Record {
                time: bucket.time,
                metrics: metrics.into(),
                peak_metrics,
                processes,
                rolled_up: true,
            }
        })
        .collect()
}

fn rollup_hour_file(dir: &Path, hour: u64, max_procs: Option<usize>) -> std::io::Result<()> {
    let path = dir.join(format!("{hour}.jsonl"));
    let Ok(file) = File::open(&path) else {
        return Ok(());
    };
    let mut reader = BufReader::new(file);
    let mut first_line = String::new();
    let read_bytes = reader.read_line(&mut first_line)?;
    if read_bytes == 0 {
        return Ok(());
    }
    if first_line.contains("\"rolled_up\":true") {
        return Ok(());
    }

    let mut records = Vec::new();
    if let Ok(rec) = serde_json::from_str::<Record>(&first_line) {
        records.push(rec);
    }
    for line in reader.lines().map_while(Result::ok) {
        if let Ok(rec) = serde_json::from_str::<Record>(&line) {
            records.push(rec);
        }
    }
    if records.is_empty() {
        return Ok(());
    }
    let rolled = rollup_records_to_minute(records, max_procs);
    let tmp = dir.join(format!(".{hour}.rollup.{}.tmp", std::process::id()));
    let result = (|| {
        let mut out = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)?;
        for record in &rolled {
            serde_json::to_writer(&mut out, record)?;
            out.write_all(b"\n")?;
        }
        out.flush()?;
        drop(out);
        fs::rename(&tmp, &path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    drop(rolled);
    crate::memory_tuning::trim_throttled(Duration::from_secs(5));
    result
}

fn maintain_disk(dir: &Path, time: u64, policy: DiskPolicy) {
    if let Some(rollup_ms) = policy.rollup_after_ms {
        let current_hour = time / HOUR;
        let rollup_before_hour = time.saturating_sub(rollup_ms) / HOUR;
        for (hour, _, _) in list_hour_files(dir) {
            if hour < rollup_before_hour
                && hour < current_hour
                && let Err(err) = rollup_hour_file(dir, hour, policy.max_processes_per_frame)
            {
                eprintln!("Unable to roll up history hour {hour}: {err}");
            }
        }
    }
    cleanup_policy(dir, time, policy);
}

fn migrate_history_files(from: &Path, to: &Path) -> Result<(), String> {
    if from == to {
        return Ok(());
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(to)
        .map_err(|e| format!("Failed to create target directory: {e}"))?;
    if !from.exists() {
        return Ok(());
    }
    if let (Ok(from_canon), Ok(to_canon)) = (fs::canonicalize(from), fs::canonicalize(to))
        && from_canon == to_canon
    {
        return Ok(());
    }
    for (hour, src, _) in list_hour_files(from) {
        let dst = to.join(format!("{hour}.jsonl"));
        if dst.exists() {
            continue;
        }
        if fs::rename(&src, &dst).is_err() {
            let tmp = to.join(format!(".{hour}.move.{}.tmp", std::process::id()));
            if let Err(err) = fs::copy(&src, &tmp).and_then(|_| fs::rename(&tmp, &dst)) {
                let _ = fs::remove_file(&tmp);
                return Err(format!(
                    "Failed to migrate history file {hour}.jsonl: {err}"
                ));
            }
            let _ = fs::remove_file(&src);
        }
    }
    Ok(())
}

fn clear_directory_history(dir: &Path) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    for (_, path, _) in list_hour_files(dir) {
        fs::remove_file(&path).map_err(|e| format!("Failed to remove {}: {e}", path.display()))?;
    }
    Ok(())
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

/// Compacts in-memory history using default `DETAIL` and `RETENTION` windows.
#[cfg_attr(not(test), allow(dead_code))]
fn compact_memory(records: &mut VecDeque<Record>, time: u64) {
    compact_memory_with(records, time, DETAIL, RETENTION);
}

/// Compacts in-memory history: keeps 1s system metrics within `hot_detail_ms`, at most 1 process
/// snapshot per `PROCESS_PERIOD` within `hot_detail_ms`, and 30s system-only points older than
/// `hot_detail_ms` up to `retention_ms`.
fn compact_memory_with(
    records: &mut VecDeque<Record>,
    time: u64,
    hot_detail_ms: u64,
    retention_ms: u64,
) {
    let cutoff = time.saturating_sub(retention_ms);
    while records.front().is_some_and(|r| r.time < cutoff) {
        records.pop_front();
    }
    let recent = time.saturating_sub(hot_detail_ms);
    let mut bucket = None;
    let mut process_bucket = None;
    records.retain_mut(|r| {
        if r.time < recent {
            let b = r.time / (30 * SECOND);
            if bucket == Some(b) {
                return false;
            }
            bucket = Some(b);
            if !r.processes.is_empty() || r.processes.capacity() > 0 {
                r.processes = Vec::new();
            }
            return true;
        }
        if !r.processes.is_empty() {
            let p = r.time / PROCESS_PERIOD;
            if process_bucket == Some(p) {
                r.processes = Vec::new();
            } else {
                process_bucket = Some(p);
            }
        }
        true
    });
    if records.capacity() > records.len().saturating_mul(2).max(4096) {
        records.shrink_to_fit();
    }
}

/// Compacts on-disk history: keeps every sample within `detail_ms`, and older than `detail_ms`
/// keeps one system point per 30s and one process snapshot per 60s up to `retention_ms`.
#[cfg(test)]
fn compact_disk_with(records: &mut VecDeque<Record>, time: u64, detail_ms: u64, retention_ms: u64) {
    let cutoff = time.saturating_sub(retention_ms);
    while records.front().is_some_and(|r| r.time < cutoff) {
        records.pop_front();
    }
    let recent = time.saturating_sub(detail_ms);
    let mut bucket = None;
    let mut process_bucket = None;
    records.retain_mut(|r| {
        if r.time < recent {
            let b = r.time / (30 * SECOND);
            if bucket == Some(b) {
                return false;
            }
            bucket = Some(b);
            if !r.processes.is_empty() {
                let p = r.time / (60 * SECOND);
                if process_bucket == Some(p) {
                    r.processes = Vec::new();
                } else {
                    process_bucket = Some(p);
                }
            } else if r.processes.capacity() > 0 {
                r.processes = Vec::new();
            }
            return true;
        }
        true
    });
}

#[cfg(test)]
fn compact_hour(dir: &Path, hour: u64, time: u64) -> std::io::Result<()> {
    compact_hour_with(dir, hour, time, RETENTION)
}

#[cfg(test)]
fn compact_hour_with(dir: &Path, hour: u64, time: u64, retention_ms: u64) -> std::io::Result<()> {
    let path = dir.join(format!("{hour}.jsonl"));
    let Ok(file) = File::open(&path) else {
        return Ok(());
    };
    let mut records = VecDeque::new();
    let mut since_compact = 0usize;
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        if let Ok(record) = serde_json::from_str::<Record>(&line) {
            records.push_back(record);
            since_compact += 1;
            if since_compact >= 512 {
                compact_disk_with(&mut records, time, DETAIL, retention_ms);
                since_compact = 0;
            }
        }
    }
    compact_disk_with(&mut records, time, DETAIL, retention_ms);
    let tmp = dir.join(format!(".{hour}.{}.tmp", std::process::id()));
    let result = (|| {
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)?;
        for record in &records {
            serde_json::to_writer(&mut file, record)?;
            file.write_all(b"\n")?;
        }
        file.flush()?;
        drop(file);
        fs::rename(&tmp, &path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    drop(records);
    crate::memory_tuning::trim_throttled(Duration::from_secs(5));
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessMetric {
    Cpu,
    Gpu,
    Memory,
    Read,
    Write,
    Io,
    Threads,
    Handles,
}

impl ProcessMetric {
    pub fn value(self, p: &Process) -> Option<f64> {
        match self {
            Self::Cpu => p.cpu.map(f64::from),
            Self::Gpu => p.gpu.map(f64::from),
            Self::Memory => p.rss.map(|n| n as f64),
            Self::Read => p.io[0].map(f64::from),
            Self::Write => p.io[1].map(f64::from),
            Self::Io => p.io[2].map(f64::from),
            Self::Threads => p.threads.map(f64::from),
            Self::Handles => p.handles.map(f64::from),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessQuery {
    pub start: u64,
    pub end: u64,
    pub instant: u64,
    pub range: bool,
    pub need_trends: bool,
    pub gpu_trend: bool,
    pub observed_process: Option<(u32, u64)>,
    pub observed_metric: ProcessMetric,
    pub need_top_cpu: bool,
    pub need_top_gpu: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ProcessQueryResult {
    pub processes: Vec<Process>,
    pub trends: BTreeMap<(u32, u64), Vec<Option<f64>>>,
    pub process_series: Vec<(u64, Option<f64>)>,
    pub top_cpu_by_time: Vec<(u64, Vec<(Arc<str>, f64)>)>,
    pub top_gpu_by_time: Vec<(u64, Vec<(Arc<str>, f64)>)>,
}

struct ProcessSum {
    last: Option<Process>,
    cpu: (f64, u64),
    gpu: (f64, u64),
    rss: (u64, u64),
    io: [(f64, u64); 3],
}

fn top_processes(processes: &[Process], gpu: bool) -> Vec<(Arc<str>, f64)> {
    let mut top: Vec<(Arc<str>, f64)> = processes
        .iter()
        .filter_map(|p| {
            let v = if gpu { p.gpu } else { p.cpu }?;
            Some((Arc::clone(&p.name), f64::from(v)))
        })
        .collect();
    if top.len() > 3 {
        top.select_nth_unstable_by(2, |a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        top.truncate(3);
    }
    top.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top
}

struct QueryAccumulator<'a> {
    query: &'a ProcessQuery,
    best_instant: Option<(u64, Vec<Process>)>,
    range_count: u64,
    sums: BTreeMap<(u32, u64), ProcessSum>,
    bucket_seen: [bool; 60],
    trend_buckets: BTreeMap<(u32, u64), Vec<(u8, f32)>>,
    process_series: Vec<(u64, Option<f64>)>,
    top_cpu_by_time: Vec<(u64, Vec<(Arc<str>, f64)>)>,
    top_gpu_by_time: Vec<(u64, Vec<(Arc<str>, f64)>)>,
}

impl<'a> QueryAccumulator<'a> {
    fn new(query: &'a ProcessQuery) -> Self {
        Self {
            query,
            best_instant: None,
            range_count: 0,
            sums: BTreeMap::new(),
            bucket_seen: [false; 60],
            trend_buckets: BTreeMap::new(),
            process_series: Vec::new(),
            top_cpu_by_time: Vec::new(),
            top_gpu_by_time: Vec::new(),
        }
    }

    fn push(&mut self, record: &Record) {
        if record.processes.is_empty() {
            return;
        }
        if !self.query.range {
            let dist = record.time.abs_diff(self.query.instant);
            if dist <= 90 * SECOND
                && self
                    .best_instant
                    .as_ref()
                    .is_none_or(|(best, _)| dist < *best)
            {
                self.best_instant = Some((dist, record.processes.clone()));
            }
        }
        if record.time < self.query.start || record.time > self.query.end {
            return;
        }
        if self.query.range {
            self.range_count += 1;
            for p in &record.processes {
                let sum = self.sums.entry(p.identity()).or_insert(ProcessSum {
                    last: None,
                    cpu: (0., 0),
                    gpu: (0., 0),
                    rss: (0, 0),
                    io: [(0., 0); 3],
                });
                if let Some(v) = p.cpu {
                    sum.cpu.0 += f64::from(v);
                    sum.cpu.1 += 1;
                }
                if let Some(v) = p.gpu {
                    sum.gpu.0 += f64::from(v);
                    sum.gpu.1 += 1;
                }
                if let Some(v) = p.rss {
                    sum.rss.0 = sum.rss.0.saturating_add(v);
                    sum.rss.1 += 1;
                }
                for (slot, value) in sum.io.iter_mut().zip(p.io) {
                    if let Some(v) = value {
                        slot.0 += f64::from(v);
                        slot.1 += 1;
                    }
                }
                sum.last = Some(p.clone());
            }
        }
        if self.query.need_trends {
            let span = self.query.end.saturating_sub(self.query.start).max(1) as u128;
            let b = (((record.time - self.query.start) as u128 * 60) / (span + 1)).min(59) as usize;
            self.bucket_seen[b] = true;
            let bucket_u8 = b as u8;
            for p in &record.processes {
                if let Some(v) = if self.query.gpu_trend { p.gpu } else { p.cpu } {
                    let entries = self.trend_buckets.entry(p.identity()).or_default();
                    if let Some(last) = entries
                        .last_mut()
                        .filter(|(prev_b, _)| *prev_b == bucket_u8)
                    {
                        last.1 = v;
                    } else {
                        entries.push((bucket_u8, v));
                    }
                }
            }
        }
        if let Some(id) = self.query.observed_process {
            let val = record
                .processes
                .iter()
                .find(|p| p.identity() == id)
                .and_then(|p| self.query.observed_metric.value(p));
            self.process_series.push((record.time, val));
        }
        if self.query.need_top_cpu {
            self.top_cpu_by_time
                .push((record.time, top_processes(&record.processes, false)));
        }
        if self.query.need_top_gpu {
            self.top_gpu_by_time
                .push((record.time, top_processes(&record.processes, true)));
        }
    }

    fn finish(mut self) -> ProcessQueryResult {
        let processes = if self.query.range {
            let count = self.range_count;
            self.sums
                .into_values()
                .filter_map(|sum| {
                    let mut p = sum.last?;
                    // Processes that ended during the interval contribute zero after exit.
                    p.cpu = (sum.cpu.1 > 0).then(|| (sum.cpu.0 / count as f64) as f32);
                    p.gpu = (sum.gpu.1 > 0).then(|| (sum.gpu.0 / count as f64) as f32);
                    p.rss = (sum.rss.1 > 0).then(|| sum.rss.0 / count);
                    p.io = sum
                        .io
                        .map(|(v, n)| (n > 0).then(|| (v / count as f64) as f32));
                    Some(p)
                })
                .collect()
        } else {
            self.best_instant.map_or_else(Vec::new, |(_, p)| p)
        };
        let mut trends = BTreeMap::new();
        if self.query.need_trends {
            let mut col_map = [None; 60];
            let mut n = 0usize;
            for (b, seen) in self.bucket_seen.iter().enumerate() {
                if *seen {
                    col_map[b] = Some(n);
                    n += 1;
                }
            }
            if n > 0 {
                for (id, entries) in self.trend_buckets {
                    let mut vec = vec![None; n];
                    for (b, v) in entries {
                        if let Some(col) = col_map[b as usize] {
                            vec[col] = Some(f64::from(v));
                        }
                    }
                    trends.insert(id, vec);
                }
            }
        }
        self.process_series.sort_by_key(|(t, _)| *t);
        self.top_cpu_by_time.sort_by_key(|(t, _)| *t);
        self.top_gpu_by_time.sort_by_key(|(t, _)| *t);
        ProcessQueryResult {
            processes,
            trends,
            process_series: self.process_series,
            top_cpu_by_time: self.top_cpu_by_time,
            top_gpu_by_time: self.top_gpu_by_time,
        }
    }
}

/// Streams disk history files for timestamps older than `in_memory`'s earliest process snapshot
/// and merges them with `in_memory` in a single pass.
pub fn query_processes_with_disk(
    dir: Option<&Path>,
    in_memory: &[Record],
    query: &ProcessQuery,
) -> ProcessQueryResult {
    let scan_start = query.start.min(query.instant.saturating_sub(90 * SECOND));
    let scan_end = query.end.max(query.instant.saturating_add(90 * SECOND));
    let mem_first = in_memory
        .iter()
        .filter(|r| !r.processes.is_empty())
        .map(|r| r.time)
        .min();
    let mut acc = QueryAccumulator::new(query);
    let mut seen_times = HashSet::new();
    if let Some(dir) = dir {
        let mut interner = NameInterner::default();
        for hour in scan_start / HOUR..=scan_end / HOUR {
            let Ok(file) = File::open(dir.join(format!("{hour}.jsonl"))) else {
                continue;
            };
            for line in BufReader::new(file).lines().map_while(Result::ok) {
                if let Some(t) = extract_json_time(&line)
                    && (t < scan_start || t > scan_end || mem_first.is_some_and(|mf| t >= mf))
                {
                    continue;
                }
                let Ok(mut record) = serde_json::from_str::<Record>(&line) else {
                    continue;
                };
                if record.processes.is_empty()
                    || record.time < scan_start
                    || record.time > scan_end
                    || mem_first.is_some_and(|mf| record.time >= mf)
                {
                    continue;
                }
                if !seen_times.insert(record.time) {
                    continue;
                }
                for p in &mut record.processes {
                    p.name = interner.intern(&p.name);
                }
                acc.push(&record);
            }
        }
    }
    for record in in_memory {
        if record.time >= scan_start
            && record.time <= scan_end
            && !record.processes.is_empty()
            && seen_times.insert(record.time)
        {
            acc.push(record);
        }
    }
    let result = acc.finish();
    crate::memory_tuning::trim_throttled(Duration::from_secs(5));
    result
}

enum HistoryCommand {
    Append(Record),
    ApplyPolicy,
    ChangeDir {
        new_dir: Option<PathBuf>,
        reply: Sender<Result<Vec<Record>, String>>,
    },
    Clear {
        reply: Sender<Result<(), String>>,
    },
}

const MAX_PENDING_APPENDS: usize = 32;

pub struct History {
    pub records: VecDeque<Record>,
    pub catalog: BTreeSet<Metric>,
    config: HistoryRecordConfig,
    policy: Arc<RwLock<DiskPolicy>>,
    dir: Option<PathBuf>,
    interner: NameInterner,
    writer: Option<Sender<HistoryCommand>>,
    pending_appends: Arc<AtomicUsize>,
    initial: Receiver<Vec<Record>>,
    initial_discarded: bool,
    last_saved: Option<u64>,
    last_compact: u64,
}

impl History {
    #[cfg(test)]
    #[allow(dead_code)]
    pub fn new() -> Self {
        Self::new_with_settings(&HistorySettings::default())
    }

    pub fn new_with_settings(settings: &HistorySettings) -> Self {
        let config = HistoryRecordConfig::from_settings(settings);
        let hot_detail_ms = config.hot_detail_ms;
        let policy = Arc::new(RwLock::new(DiskPolicy::from(&config)));
        let bg_policy = Arc::clone(&policy);
        let pending_appends = Arc::new(AtomicUsize::new(0));
        let bg_pending_appends = Arc::clone(&pending_appends);
        let (send, receive) = mpsc::channel::<HistoryCommand>();
        let (loaded, initial) = mpsc::channel();
        let dir = resolve_directory(settings.storage_dir.as_deref());
        let mut bg_dir = dir.clone();
        std::thread::spawn(move || {
            let time = now();
            let current_policy = *bg_policy.read().unwrap_or_else(|e| e.into_inner());
            let mem_retention = current_policy.retention_ms.min(IN_MEMORY_MAX_RETENTION);
            let records = bg_dir.as_ref().map_or_else(Vec::new, |d| {
                load_with(d, time, hot_detail_ms, mem_retention)
            });
            let _ = loaded.send(records);
            crate::memory_tuning::trim_now();
            if let Some(dir) = &bg_dir {
                let current_policy = *bg_policy.read().unwrap_or_else(|e| e.into_inner());
                maintain_disk(dir, time, current_policy);
            }
            let mut hour = time / HOUR;
            while let Ok(cmd) = receive.recv() {
                match cmd {
                    HistoryCommand::Append(record) => {
                        bg_pending_appends.fetch_sub(1, Ordering::AcqRel);
                        if let Some(dir) = &bg_dir {
                            let current_policy =
                                *bg_policy.read().unwrap_or_else(|e| e.into_inner());
                            if record.time / HOUR != hour {
                                hour = record.time / HOUR;
                                maintain_disk(dir, record.time, current_policy);
                            }
                            if let Err(err) = append(dir, &record) {
                                eprintln!("Unable to save history: {err}");
                            }
                        }
                    }
                    HistoryCommand::ApplyPolicy => {
                        if let Some(dir) = &bg_dir {
                            let current_policy =
                                *bg_policy.read().unwrap_or_else(|e| e.into_inner());
                            maintain_disk(dir, now(), current_policy);
                        }
                    }
                    HistoryCommand::ChangeDir { new_dir, reply } => {
                        let migrate_res = match (&bg_dir, &new_dir) {
                            (Some(old), Some(new)) => migrate_history_files(old, new),
                            _ => Ok(()),
                        };
                        match migrate_res {
                            Ok(()) => {
                                bg_dir = new_dir;
                                let current_policy =
                                    *bg_policy.read().unwrap_or_else(|e| e.into_inner());
                                let now_t = now();
                                if let Some(dir) = &bg_dir {
                                    maintain_disk(dir, now_t, current_policy);
                                }
                                let mem_retention =
                                    current_policy.retention_ms.min(IN_MEMORY_MAX_RETENTION);
                                let reloaded = bg_dir.as_ref().map_or_else(Vec::new, |d| {
                                    load_with(d, now_t, hot_detail_ms, mem_retention)
                                });
                                let _ = reply.send(Ok(reloaded));
                            }
                            Err(err) => {
                                let _ = reply.send(Err(err));
                            }
                        }
                    }
                    HistoryCommand::Clear { reply } => {
                        let res = match &bg_dir {
                            Some(dir) => clear_directory_history(dir),
                            None => Ok(()),
                        };
                        let _ = reply.send(res);
                    }
                }
            }
        });
        Self {
            records: VecDeque::new(),
            catalog: BTreeSet::new(),
            config,
            policy,
            dir,
            interner: NameInterner::default(),
            writer: Some(send),
            pending_appends,
            initial,
            initial_discarded: false,
            last_saved: None,
            last_compact: 0,
        }
    }

    #[cfg(test)]
    fn new_in_memory() -> Self {
        let (_loaded, initial) = mpsc::channel();
        let config = HistoryRecordConfig::default();
        let policy = Arc::new(RwLock::new(DiskPolicy::from(&config)));
        Self {
            records: VecDeque::new(),
            catalog: BTreeSet::new(),
            config,
            policy,
            dir: None,
            interner: NameInterner::default(),
            writer: None,
            pending_appends: Arc::new(AtomicUsize::new(0)),
            initial,
            initial_discarded: false,
            last_saved: None,
            last_compact: 0,
        }
    }

    pub fn config(&self) -> &HistoryRecordConfig {
        &self.config
    }

    pub fn set_config(&mut self, cfg: HistoryRecordConfig) {
        let new_policy = DiskPolicy::from(&cfg);
        let policy_changed = {
            let mut guard = self.policy.write().unwrap_or_else(|e| e.into_inner());
            let changed = *guard != new_policy;
            *guard = new_policy;
            changed
        };
        self.config = cfg;
        if let Some(last_time) = self.records.back().map(|r| r.time) {
            compact_memory_with(
                &mut self.records,
                last_time,
                self.config.hot_detail_ms,
                self.config.in_memory_retention_ms(),
            );
        }
        if policy_changed && let Some(writer) = &self.writer {
            let _ = writer.send(HistoryCommand::ApplyPolicy);
        }
    }

    pub fn request_change_dir(
        &mut self,
        new_dir: Option<PathBuf>,
    ) -> Option<Receiver<Result<Vec<Record>, String>>> {
        let (tx, rx) = mpsc::channel();
        if let Some(writer) = &self.writer {
            if writer
                .send(HistoryCommand::ChangeDir { new_dir, reply: tx })
                .is_ok()
            {
                return Some(rx);
            }
        }
        None
    }

    pub fn commit_changed_dir(&mut self, new_dir: Option<PathBuf>, loaded: Vec<Record>) {
        self.initial_discarded = true;
        let _ = self.initial.try_recv();
        self.dir = new_dir;
        self.records.clear();
        self.catalog.clear();
        self.last_saved = None;
        let mut merged = loaded;
        merged.sort_by_key(|r| r.time);
        merged.dedup_by_key(|r| r.time);
        for r in &mut merged {
            self.interner.intern_record(r);
        }
        for r in &merged {
            r.metrics.extend_catalog(&mut self.catalog);
        }
        self.records = merged.into();
        if let Some(last_time) = self.records.back().map(|r| r.time) {
            compact_memory_with(
                &mut self.records,
                last_time,
                self.config.hot_detail_ms,
                self.config.in_memory_retention_ms(),
            );
        }
    }

    pub fn request_clear(&mut self) -> Option<Receiver<Result<(), String>>> {
        self.initial_discarded = true;
        let _ = self.initial.try_recv();
        self.records.clear();
        self.catalog.clear();
        self.last_saved = None;
        let (tx, rx) = mpsc::channel();
        if let Some(writer) = &self.writer {
            if writer.send(HistoryCommand::Clear { reply: tx }).is_ok() {
                return Some(rx);
            }
        }
        None
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    pub fn in_memory_process_cutoff(&self) -> Option<u64> {
        self.records
            .iter()
            .find(|r| !r.processes.is_empty())
            .map(|r| r.time)
    }

    pub fn query_processes_in_memory(&self, query: &ProcessQuery) -> ProcessQueryResult {
        let scan_start = query.start.min(query.instant.saturating_sub(90 * SECOND));
        let scan_end = query.end.max(query.instant.saturating_add(90 * SECOND));
        let mut acc = QueryAccumulator::new(query);
        for record in &self.records {
            if record.time >= scan_start && record.time <= scan_end && !record.processes.is_empty()
            {
                acc.push(record);
            }
        }
        acc.finish()
    }

    pub fn record(&mut self, mut record: Record) {
        if let Ok(loaded) = self.initial.try_recv()
            && !self.initial_discarded
        {
            let mut merged: Vec<_> = loaded.into_iter().chain(self.records.drain(..)).collect();
            merged.sort_by_key(|r| r.time);
            merged.dedup_by_key(|r| r.time);
            for r in &mut merged {
                self.interner.intern_record(r);
            }
            for r in &merged {
                r.metrics.extend_catalog(&mut self.catalog);
            }
            self.records = merged.into();
            compact_memory_with(
                &mut self.records,
                record.time,
                self.config.hot_detail_ms,
                self.config.in_memory_retention_ms(),
            );
        }
        if !self.config.enabled {
            return;
        }
        self.interner.intern_record(&mut record);
        let due = self
            .last_saved
            .is_none_or(|t| record.time < t || record.time - t >= PERIOD);
        let overdue = self
            .last_saved
            .is_none_or(|t| record.time < t || record.time - t >= PERIOD * 2);
        if due
            && (!record.processes.is_empty() || overdue)
            && let Some(writer) = &self.writer
            && self.pending_appends.load(Ordering::Acquire) < MAX_PENDING_APPENDS
        {
            self.pending_appends.fetch_add(1, Ordering::AcqRel);
            if writer.send(HistoryCommand::Append(record.clone())).is_ok() {
                self.last_saved = Some(record.time);
            } else {
                self.pending_appends.fetch_sub(1, Ordering::AcqRel);
            }
        }
        record.metrics.extend_catalog(&mut self.catalog);
        let time = record.time;
        if self.records.back().is_none_or(|r| r.time < time) {
            self.records.push_back(record);
        }
        if time < self.last_compact || time - self.last_compact >= 30 * SECOND {
            compact_memory_with(
                &mut self.records,
                time,
                self.config.hot_detail_ms,
                self.config.in_memory_retention_ms(),
            );
            self.last_compact = time;
        }
    }
}

/// On-disk storage statistics for the saved history directory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistoryStorageStats {
    pub total_bytes: u64,
    pub system_bytes: u64,
    pub process_bytes: u64,
    pub observation_count: u64,
    pub observation_bytes: u64,
    pub earliest_ms: Option<u64>,
    pub file_count: usize,
}

/// Splits a serialized JSONL record line's byte size into `(system_bytes, process_bytes)`
/// without deserializing JSON objects.
fn classify_record_line_bytes(line: &[u8]) -> (u64, u64) {
    let total = line.len() as u64;
    const NEEDLE: &[u8] = b"\"processes\":[";
    let Some(start) = line.windows(NEEDLE.len()).position(|w| w == NEEDLE) else {
        return (total, 0);
    };
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut end = line.len();
    for (offset, &b) in line[start + NEEDLE.len() - 1..].iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'[' => depth += 1,
            b']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    end = start + NEEDLE.len() + offset;
                    break;
                }
            }
            _ => {}
        }
    }
    let proc_bytes = (end.saturating_sub(start)) as u64;
    let sys_bytes = total.saturating_sub(proc_bytes);
    (sys_bytes, proc_bytes)
}

/// Scans a history directory and computes exact byte usage, breakdown, and earliest timestamp.
pub fn scan_storage_stats(dir: &Path) -> HistoryStorageStats {
    let files = list_hour_files(dir);
    let mut stats = HistoryStorageStats {
        file_count: files.len(),
        ..Default::default()
    };
    for (_, path, len) in files {
        stats.total_bytes = stats.total_bytes.saturating_add(len);
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let mut reader = BufReader::new(file);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) => break,
                Ok(_) => {
                    if stats.earliest_ms.is_none()
                        && let Ok(text) = std::str::from_utf8(&buf)
                    {
                        stats.earliest_ms = extract_json_time(text);
                    }
                    let (sys, proc_b) = classify_record_line_bytes(&buf);
                    stats.system_bytes = stats.system_bytes.saturating_add(sys);
                    stats.process_bytes = stats.process_bytes.saturating_add(proc_b);
                }
                Err(_) => break,
            }
        }
    }
    // Keep breakdown aligned with exact file metadata bytes if trailing bytes differed.
    let classified = stats.system_bytes.saturating_add(stats.process_bytes);
    if classified > 0 && classified != stats.total_bytes {
        stats.total_bytes = classified;
    }
    stats
}

/// Formats an earliest history timestamp (`MM-DD HH:MM`, or `YYYY-MM-DD HH:MM` across years).
pub fn format_earliest_time(ms: u64) -> String {
    let now_year = local_time(now(), c"%Y");
    let rec_year = local_time(ms, c"%Y");
    if now_year == rec_year {
        local_time(ms, c"%m-%d %H:%M")
    } else {
        local_time(ms, c"%Y-%m-%d %H:%M")
    }
}

#[derive(Clone, Copy, Debug)]
pub struct HardwareCounts {
    pub disks: usize,
    pub nics: usize,
    pub gpus: usize,
    pub batteries: usize,
}

impl Default for HardwareCounts {
    fn default() -> Self {
        Self {
            disks: 1,
            nics: 1,
            gpus: 1,
            batteries: 0,
        }
    }
}

/// Estimates continuous 24-hour disk usage in bytes for the current JSONL history configuration.
pub fn estimate_daily_bytes(settings: &HistorySettings, hw: HardwareCounts) -> u64 {
    const FRAMES_PER_DAY: u64 = DAY / PERIOD; // 17,280 frames at 5s interval
    let disks = hw.disks.max(1) as u64;
    let nics = hw.nics.max(1) as u64;
    let gpus = hw.gpus as u64;
    let batteries = hw.batteries as u64;

    let mut per_frame: u64 = 320; // Always-recorded system totals + timestamp framing
    if settings.processor_details {
        per_frame += 170;
    }
    if settings.sensors {
        per_frame += 65 * (1 + disks + gpus * 5);
    }
    if settings.memory_details {
        per_frame += 235;
    }
    if settings.system_counts {
        per_frame += 180;
    }
    if settings.per_disk {
        per_frame += 250 * disks;
    }
    if settings.per_nic {
        per_frame += 190 * nics;
    }
    if settings.per_gpu {
        per_frame += 200 * gpus;
    }
    if settings.battery_details {
        per_frame += 180 * batteries;
    }

    let proc_count: u64 = match settings.max_processes_per_frame {
        Some(n) => n as u64,
        None => 60,
    };
    if proc_count > 0 {
        let mut per_proc: u64 = 82;
        if settings.process_disk_io {
            per_proc += 34;
        }
        if settings.process_gpu_and_counts {
            per_proc += 36;
        }
        per_frame += 16 + proc_count * per_proc;
    }

    per_frame.saturating_mul(FRAMES_PER_DAY)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetentionEstimate {
    TimeLimited { days: u32, estimated_bytes: u64 },
    SpaceLimited { days: u32, max_bytes: u64 },
    Unlimited { daily_bytes: u64 },
}

fn estimated_bytes_for_days(days: u64, daily_bytes: u64, rollup_after_days: Option<u32>) -> u64 {
    if days == 0 || daily_bytes == 0 {
        return 0;
    }
    let rolled_daily = (daily_bytes / 8).max(1);
    match rollup_after_days {
        Some(r) => {
            let full_days = days.min(u64::from(r));
            let rolled_days = days.saturating_sub(full_days);
            full_days
                .saturating_mul(daily_bytes)
                .saturating_add(rolled_days.saturating_mul(rolled_daily))
        }
        None => days.saturating_mul(daily_bytes),
    }
}

fn estimated_days_for_space(
    max_bytes: u64,
    daily_bytes: u64,
    rollup_after_days: Option<u32>,
) -> u32 {
    if daily_bytes == 0 {
        return 0;
    }
    let rolled_daily = (daily_bytes / 8).max(1);
    let days = match rollup_after_days {
        Some(r) => {
            let full_cap = u64::from(r).saturating_mul(daily_bytes);
            if max_bytes <= full_cap {
                max_bytes / daily_bytes
            } else {
                u64::from(r).saturating_add(max_bytes.saturating_sub(full_cap) / rolled_daily)
            }
        }
        None => max_bytes / daily_bytes,
    };
    u32::try_from(days.max(1)).unwrap_or(u32::MAX)
}

/// Computes effective retention duration and limiting factor (time vs space).
pub fn estimate_retention(settings: &HistorySettings, daily_bytes: u64) -> RetentionEstimate {
    let space_bytes = settings
        .retention_max_mb
        .map(|mb| mb.saturating_mul(1024 * 1024));
    match (settings.retention_days, space_bytes) {
        (None, None) => RetentionEstimate::Unlimited { daily_bytes },
        (Some(days), None) => RetentionEstimate::TimeLimited {
            days,
            estimated_bytes: estimated_bytes_for_days(
                u64::from(days),
                daily_bytes,
                settings.rollup_after_days,
            ),
        },
        (None, Some(max_bytes)) => RetentionEstimate::SpaceLimited {
            days: estimated_days_for_space(max_bytes, daily_bytes, settings.rollup_after_days),
            max_bytes,
        },
        (Some(days), Some(max_bytes)) => {
            let projected =
                estimated_bytes_for_days(u64::from(days), daily_bytes, settings.rollup_after_days);
            if projected <= max_bytes {
                RetentionEstimate::TimeLimited {
                    days,
                    estimated_bytes: projected,
                }
            } else {
                RetentionEstimate::SpaceLimited {
                    days: estimated_days_for_space(
                        max_bytes,
                        daily_bytes,
                        settings.rollup_after_days,
                    )
                    .min(days),
                    max_bytes,
                }
            }
        }
    }
}

/// Opens the history storage directory in the user's file manager.
pub fn open_directory(dir: &Path) -> Result<(), String> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|e| format!("Failed to create directory: {e}"))?;
    Command::new("xdg-open")
        .arg(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to launch xdg-open: {e}"))?;
    Ok(())
}

fn decode_file_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let path_part = rest.strip_prefix("localhost").unwrap_or(rest);
    if !path_part.starts_with('/') {
        return None;
    }
    let bytes = path_part.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            let val = u8::from_str_radix(hex, 16).ok()?;
            decoded.push(val);
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    use std::os::unix::ffi::OsStringExt;
    let path = PathBuf::from(std::ffi::OsString::from_vec(decoded));
    path.is_absolute().then_some(path)
}

fn pick_directory_portal(initial: Option<&Path>, title: &str) -> Result<Option<PathBuf>, String> {
    use zbus::export::futures_core::Stream;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
    use zbus::{MatchRule, MessageStream};

    let initial_buf = initial.map(Path::to_path_buf);
    let title_owned = title.to_owned();

    zbus::block_on(async move {
        let conn = crate::taskmgr_shortcut::connect_session_bus().await?;
        let unique = conn
            .unique_name()
            .ok_or_else(|| "Missing D-Bus unique name".to_owned())?
            .as_str()
            .trim_start_matches(':')
            .replace('.', "_");
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let token = format!("argus_dir_{}_{nonce}", std::process::id());
        let expected_path = format!("/org/freedesktop/portal/desktop/request/{unique}/{token}");

        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.portal.Request")
            .map_err(|e| e.to_string())?
            .member("Response")
            .map_err(|e| e.to_string())?
            .path(expected_path.as_str())
            .map_err(|e| e.to_string())?
            .build();
        let mut stream = MessageStream::for_match_rule(rule, &conn, Some(8))
            .await
            .map_err(|e| format!("Portal signal subscription failed: {e}"))?;

        let mut options: HashMap<&str, Value<'_>> = HashMap::new();
        options.insert("handle_token", Value::from(token.as_str()));
        options.insert("directory", Value::from(true));
        options.insert("modal", Value::from(true));
        let folder_bytes: Option<Vec<u8>> =
            initial_buf.as_ref().filter(|p| p.is_absolute()).map(|p| {
                use std::os::unix::ffi::OsStrExt;
                let mut b = p.as_os_str().as_bytes().to_vec();
                b.push(0);
                b
            });
        if let Some(ref bytes) = folder_bytes {
            options.insert("current_folder", Value::from(bytes.as_slice()));
        }

        let reply = conn
            .call_method(
                Some("org.freedesktop.portal.Desktop"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.portal.FileChooser"),
                "OpenFile",
                &("", title_owned.as_str(), options),
            )
            .await
            .map_err(|e| format!("Portal FileChooser failed: {e}"))?;

        let actual_path: OwnedObjectPath = reply
            .body()
            .deserialize()
            .map_err(|e| format!("Portal reply parse failed: {e}"))?;

        if actual_path.as_str() != expected_path {
            let fallback_rule = MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface("org.freedesktop.portal.Request")
                .map_err(|e| e.to_string())?
                .member("Response")
                .map_err(|e| e.to_string())?
                .path(actual_path.as_str())
                .map_err(|e| e.to_string())?
                .build();
            stream = MessageStream::for_match_rule(fallback_rule, &conn, Some(8))
                .await
                .map_err(|e| format!("Portal fallback signal subscription failed: {e}"))?;
        }

        let next_msg = std::future::poll_fn(|cx| {
            let pinned = std::pin::Pin::new(&mut stream);
            pinned.poll_next(cx)
        })
        .await;

        let msg = next_msg
            .ok_or_else(|| "Portal request stream closed unexpectedly".to_owned())?
            .map_err(|e| format!("Portal response error: {e}"))?;

        let (code, results): (u32, HashMap<String, OwnedValue>) = msg
            .body()
            .deserialize()
            .map_err(|e| format!("Portal response parse failed: {e}"))?;

        if code != 0 {
            return Ok(None);
        }
        let uris: Vec<String> = results
            .get("uris")
            .and_then(|v| v.clone().try_into().ok())
            .unwrap_or_default();
        Ok(uris.first().and_then(|u| decode_file_uri(u)))
    })
}

fn pick_directory_cli(initial: Option<&Path>, title: &str) -> Result<Option<PathBuf>, String> {
    let mut zenity = Command::new("zenity");
    zenity
        .arg("--file-selection")
        .arg("--directory")
        .arg(format!("--title={title}"));
    if let Some(dir) = initial {
        let mut s = dir.to_string_lossy().into_owned();
        if !s.ends_with('/') {
            s.push('/');
        }
        zenity.arg(format!("--filename={s}"));
    }
    if let Ok(output) = zenity.stdin(Stdio::null()).output() {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
            let path = PathBuf::from(text);
            return Ok(path.is_absolute().then_some(path));
        }
        if output.status.code() == Some(1) {
            return Ok(None);
        }
    }

    let mut kdialog = Command::new("kdialog");
    kdialog.arg("--getexistingdirectory");
    if let Some(dir) = initial {
        kdialog.arg(dir);
    } else {
        kdialog.arg(".");
    }
    kdialog.arg("--title").arg(title);
    if let Ok(output) = kdialog.stdin(Stdio::null()).output() {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
            let path = PathBuf::from(text);
            return Ok(path.is_absolute().then_some(path));
        }
        if output.status.code() == Some(1) {
            return Ok(None);
        }
    }

    Err("No desktop folder chooser is available (xdg-desktop-portal, zenity, or kdialog)".into())
}

/// Opens a native Linux folder chooser dialog (XDG Desktop Portal first, then zenity/kdialog).
pub fn pick_directory(initial: Option<&Path>, title: &str) -> Result<Option<PathBuf>, String> {
    match pick_directory_portal(initial, title) {
        Ok(selected) => Ok(selected),
        Err(_) => pick_directory_cli(initial, title),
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

#[cfg(test)]
pub fn process_average(records: &VecDeque<Record>, start: u64, end: u64) -> Vec<Process> {
    let mut sums = BTreeMap::new();
    let mut count = 0u64;
    for record in records
        .iter()
        .filter(|r| r.time >= start && r.time <= end && !r.processes.is_empty())
    {
        count += 1;
        for p in &record.processes {
            let sum: &mut ProcessSum = sums.entry(p.identity()).or_insert(ProcessSum {
                last: None,
                cpu: (0., 0),
                gpu: (0., 0),
                rss: (0, 0),
                io: [(0., 0); 3],
            });
            if let Some(v) = p.cpu {
                sum.cpu.0 += f64::from(v);
                sum.cpu.1 += 1;
            }
            if let Some(v) = p.gpu {
                sum.gpu.0 += f64::from(v);
                sum.gpu.1 += 1;
            }
            if let Some(v) = p.rss {
                sum.rss.0 = sum.rss.0.saturating_add(v);
                sum.rss.1 += 1;
            }
            for (slot, value) in sum.io.iter_mut().zip(p.io) {
                if let Some(v) = value {
                    slot.0 += f64::from(v);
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
            p.cpu = (sum.cpu.1 > 0).then(|| (sum.cpu.0 / count as f64) as f32);
            p.gpu = (sum.gpu.1 > 0).then(|| (sum.gpu.0 / count as f64) as f32);
            p.rss = (sum.rss.1 > 0).then(|| sum.rss.0 / count);
            p.io = sum
                .io
                .map(|(v, n)| (n > 0).then(|| (v / count as f64) as f32));
            Some(p)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(time: u64) -> Record {
        Record {
            time,
            metrics: vec![(Metric::new(Group::Cpu, Kind::Usage, ""), 42.)].into(),
            ..Default::default()
        }
    }

    #[test]
    fn packed_samples_share_only_matching_layouts_and_preserve_disk_format() {
        let mut interner = NameInterner::default();
        let a = Metric::new(Group::Disk, Kind::Read, "disk-a");
        let b = Metric::new(Group::Disk, Kind::Read, "disk-b");
        let mut first = Record {
            metrics: vec![(a.clone(), 1.25), (b.clone(), 2.5)].into(),
            ..Default::default()
        };
        let original = serde_json::to_string(&first).unwrap();
        let mut next = first.clone();
        next.metrics.pairs_mut()[0].1 = 9.75;
        let mut reversed = next.clone();
        reversed.metrics.pairs_mut().reverse();
        for frame in [&mut first, &mut next, &mut reversed] {
            interner.intern_record(frame);
        }
        fn layout(record: &Record) -> &Arc<[Metric]> {
            let MetricValues::Packed { keys, .. } = &record.metrics else {
                panic!("not packed")
            };
            keys
        }
        assert!(Arc::ptr_eq(layout(&first), layout(&next)));
        assert!(!Arc::ptr_eq(layout(&next), layout(&reversed)));
        assert_eq!(first.value(&a), Some(1.25));
        assert_eq!(next.value(&a), Some(9.75));
        assert_eq!(reversed.value(&b), Some(2.5));
        assert_eq!(serde_json::to_string(&first).unwrap(), original);
        let restored: Record = serde_json::from_str(&original).unwrap();
        assert_eq!(restored.value(&b), Some(2.5));
    }

    #[test]
    fn compaction_keeps_detail_and_bounds_retention() {
        let time = RETENTION * 2;
        let mut records: VecDeque<_> = (0..=time / SECOND).map(|s| record(s * SECOND)).collect();
        compact_memory(&mut records, time);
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
                ..Default::default()
            })
            .collect();
        assert_eq!(nearest(&records, 149).unwrap().time, 100);
        assert_eq!(nearest(&records, 151).unwrap().time, 200);
    }
}

#[cfg(test)]
mod process_tests {
    use super::*;
    use crate::sample::{ProcessBadges, Row};

    fn process(pid: u32, start: u64, cpu: Option<f32>) -> Process {
        Process {
            pid,
            start,
            name: Arc::from(format!("process-{pid}")),
            cpu,
            gpu: cpu,
            rss: Some(1024),
            io: [Some(10.), None, None],
            threads: Some(2),
            handles: None,
            badges: 0,
        }
    }

    fn process_with_gpu(pid: u32, start: u64, cpu: Option<f32>, gpu: Option<f32>) -> Process {
        Process {
            pid,
            start,
            name: Arc::from(format!("process-{pid}")),
            cpu,
            gpu,
            rss: Some(1024),
            io: [Some(10.), None, None],
            threads: Some(2),
            handles: None,
            badges: 0,
        }
    }

    fn row(pid: u32, name: &str, cpu: Option<f64>, rss_kib: Option<u64>) -> Row {
        Row {
            io: [None, None, None],
            fds: Some(10),
            executable: String::new(),
            service: String::new(),
            start: 100,
            parent: Some(1),
            threads: Some(1),
            pid,
            name: name.into(),
            cpu,
            gpu: None,
            rss_kib,
            uid: Some(1000),
            user: "alice".into(),
            is_system: false,
            state: 'S',
            badges: ProcessBadges::default(),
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
            processes,
            ..Default::default()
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
                processes: vec![process(1, 10, Some(1.))],
                ..Default::default()
            };
            append(&dir, &record).unwrap();
        }
        compact_hour(&dir, 0, DETAIL + 60 * SECOND).unwrap();
        let records = load(&dir, DETAIL + 60 * SECOND);
        assert!(records.len() <= 3);
        assert_eq!(
            records.iter().filter(|r| !r.processes.is_empty()).count(),
            0
        );
        // Verify on-disk compaction kept 1 process snapshot in the compacted hour.
        let on_disk = fs::read_to_string(dir.join("0.jsonl")).unwrap();
        let disk_records: Vec<Record> = on_disk
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        assert!(disk_records.len() <= 3);
        assert_eq!(
            disk_records
                .iter()
                .filter(|r| !r.processes.is_empty())
                .count(),
            1
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn compact_memory_frees_old_process_capacity_and_dedups_detail() {
        let now_t = DETAIL + 120 * SECOND;
        let mut records = VecDeque::new();
        // Old record with non-empty processes vec (capacity > 0)
        records.push_back(Record {
            time: 10 * SECOND,
            processes: vec![process(1, 1, Some(5.0))],
            ..Default::default()
        });
        // Recent records inside DETAIL at 1s intervals
        for s in 0..15 {
            records.push_back(Record {
                time: now_t - 14 * SECOND + s * SECOND,
                processes: vec![process(2, 2, Some(s as f32))],
                ..Default::default()
            });
        }
        compact_memory(&mut records, now_t);
        assert_eq!(records[0].processes.len(), 0);
        assert_eq!(records[0].processes.capacity(), 0);
        // All 15 recent 1s system records stay in memory, while process snapshots are 5s-bucketed.
        let recent_count = records.iter().filter(|r| r.time >= now_t - DETAIL).count();
        assert_eq!(recent_count, 15);
        let proc_snapshots = records
            .iter()
            .filter(|r| r.time >= now_t - DETAIL && !r.processes.is_empty())
            .count();
        assert!(proc_snapshots <= 4 && proc_snapshots >= 3);
        for r in records.iter().filter(|r| r.processes.is_empty()) {
            assert_eq!(r.processes.capacity(), 0);
        }
    }

    #[test]
    fn backward_compatibility_legacy_and_compact_jsonl() {
        // Legacy line missing "gpu" and containing explicit nulls + f64 precision
        let legacy_no_gpu = r#"{"time":1000,"metrics":[[{"group":"Cpu","kind":"Usage","device":""},12.5]],"processes":[{"pid":42,"start":99,"name":"bash","cpu":0.0,"rss":2048,"io":[null,null,null],"threads":2,"handles":null}]}"#;
        let r1: Record = serde_json::from_str(legacy_no_gpu).unwrap();
        assert_eq!(r1.time, 1000);
        assert_eq!(r1.processes.len(), 1);
        assert_eq!(r1.processes[0].gpu, None);
        assert_eq!(r1.processes[0].cpu, Some(0.0));
        assert_eq!(r1.processes[0].io, [None, None, None]);
        assert_eq!(r1.processes[0].threads, Some(2));
        assert_eq!(r1.processes[0].handles, None);

        // Legacy line with explicit "gpu": null
        let legacy_null_gpu = r#"{"time":2000,"metrics":[],"processes":[{"pid":7,"start":1,"name":"init","cpu":1.25,"gpu":null,"rss":null,"io":[1.5,null,2.5],"threads":1,"handles":5}]}"#;
        let r2: Record = serde_json::from_str(legacy_null_gpu).unwrap();
        assert_eq!(r2.processes[0].gpu, None);
        assert_eq!(r2.processes[0].io, [Some(1.5), None, Some(2.5)]);
        assert_eq!(r2.processes[0].handles, Some(5));

        // Compact roundtrip omits null fields and empty processes
        let empty_proc_record = Record {
            time: 3000,
            metrics: vec![(Metric::new(Group::Cpu, Kind::Usage, ""), 5.0)].into(),
            ..Default::default()
        };
        let serialized = serde_json::to_string(&empty_proc_record).unwrap();
        assert!(!serialized.contains("processes"));
        let r3: Record = serde_json::from_str(&serialized).unwrap();
        assert!(r3.processes.is_empty());

        let compact_proc = Record {
            time: 4000,
            processes: vec![Process {
                pid: 9,
                start: 10,
                name: Arc::from("proc"),
                cpu: Some(3.0),
                gpu: None,
                rss: None,
                io: [None, None, None],
                threads: None,
                handles: None,
                badges: 0,
            }],
            ..Default::default()
        };
        let serialized_proc = serde_json::to_string(&compact_proc).unwrap();
        assert!(!serialized_proc.contains("\"gpu\""));
        assert!(!serialized_proc.contains("\"io\""));
        assert!(!serialized_proc.contains("\"handles\""));
        assert!(!serialized_proc.contains("\"badges\""));
        let r4: Record = serde_json::from_str(&serialized_proc).unwrap();
        assert_eq!(r4.processes[0].cpu, Some(3.0));
        assert_eq!(r4.processes[0].io, [None, None, None]);
        assert_eq!(r4.processes[0].badges, 0);
        assert_eq!(r1.processes[0].badges, 0);

        let badged_record = Record {
            time: 5000,
            processes: vec![Process {
                pid: 10,
                start: 20,
                name: Arc::from("badged"),
                cpu: Some(1.0),
                gpu: None,
                rss: Some(1024),
                io: [None, None, None],
                threads: Some(1),
                handles: None,
                badges: ProcessBadges::ELEVATED | ProcessBadges::SERVICE,
            }],
            ..Default::default()
        };
        let serialized_badged = serde_json::to_string(&badged_record).unwrap();
        assert!(serialized_badged.contains("\"badges\":129"));
        let r5: Record = serde_json::from_str(&serialized_badged).unwrap();
        assert_eq!(
            r5.processes[0].badges,
            ProcessBadges::ELEVATED | ProcessBadges::SERVICE
        );
    }

    #[test]
    fn from_sample_filters_inert_kernel_threads() {
        let mut sample = Sample::default();
        sample.rows.push(row(2, "kthreadd", Some(0.0), None));
        sample.rows.push(row(3, "kworker/0:0", None, None));
        let mut active_kthread = row(4, "kswapd0", Some(1.5), None);
        active_kthread.io = [Some(0.0), Some(0.0), Some(0.0)];
        sample.rows.push(active_kthread);
        let mut io_kthread = row(5, "jbd2/nvme0", Some(0.0), None);
        io_kthread.io = [None, Some(1024.0), Some(1024.0)];
        sample.rows.push(io_kthread);
        sample.rows.push(row(100, "firefox", Some(0.0), Some(500)));

        let skipped = Record::from_sample(&sample, 1000, false);
        assert!(skipped.processes.is_empty());

        let kept = Record::from_sample(&sample, 1000, true);
        let names: Vec<_> = kept.processes.iter().map(|p| p.name.as_ref()).collect();
        assert_eq!(names, vec!["kswapd0", "jbd2/nvme0", "firefox"]);
    }

    #[test]
    fn load_skips_processes_older_than_detail_and_keeps_recent() {
        let dir =
            std::env::temp_dir().join(format!("argus-history-load-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let now_t = DETAIL + 200 * SECOND;
        let old_record = Record {
            time: 100 * SECOND,
            metrics: vec![(Metric::new(Group::Cpu, Kind::Usage, ""), 11.)].into(),
            processes: vec![process(1, 1, Some(5.))],
            ..Default::default()
        };
        let recent_record = Record {
            time: now_t - 10 * SECOND,
            metrics: vec![(Metric::new(Group::Cpu, Kind::Usage, ""), 22.)].into(),
            processes: vec![process(2, 2, Some(9.))],
            ..Default::default()
        };
        append(&dir, &old_record).unwrap();
        append(&dir, &recent_record).unwrap();

        let loaded = load(&dir, now_t);
        assert_eq!(loaded.len(), 2);
        assert!(loaded[0].processes.is_empty());
        assert_eq!(loaded[0].processes.capacity(), 0);
        assert_eq!(loaded[1].processes.len(), 1);
        assert_eq!(loaded[1].processes[0].pid, 2);

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn query_processes_with_disk_merges_disk_and_memory() {
        let dir =
            std::env::temp_dir().join(format!("argus-history-query-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        // Disk records at t=60s and t=120s (process 1 exits after t=60s, process 2 runs both)
        let d1 = Record {
            time: 60 * SECOND,
            processes: vec![
                process_with_gpu(1, 1, Some(20.), Some(10.)),
                process_with_gpu(2, 2, Some(40.), Some(30.)),
            ],
            ..Default::default()
        };
        let d2 = Record {
            time: 120 * SECOND,
            processes: vec![process_with_gpu(2, 2, Some(60.), Some(50.))],
            ..Default::default()
        };
        append(&dir, &d1).unwrap();
        append(&dir, &d2).unwrap();

        // Overlapping duplicate in memory at t=120s + newer in-memory records at t=180s and t=240s
        let in_mem = vec![
            Record {
                time: 120 * SECOND,
                processes: vec![process_with_gpu(2, 2, Some(60.), Some(50.))],
                ..Default::default()
            },
            Record {
                time: 180 * SECOND,
                processes: vec![
                    process_with_gpu(2, 2, Some(20.), Some(10.)),
                    process_with_gpu(3, 3, Some(80.), Some(70.)),
                ],
                ..Default::default()
            },
            Record {
                time: 240 * SECOND,
                processes: vec![process_with_gpu(3, 3, Some(40.), Some(30.))],
                ..Default::default()
            },
        ];

        // 1. Range query across [60s, 240s] (4 distinct timestamps: 60s, 120s, 180s, 240s)
        let range_query = ProcessQuery {
            start: 60 * SECOND,
            end: 240 * SECOND,
            instant: 240 * SECOND,
            range: true,
            need_trends: true,
            gpu_trend: false,
            observed_process: Some((2, 2)),
            observed_metric: ProcessMetric::Cpu,
            need_top_cpu: true,
            need_top_gpu: false,
        };
        let res = query_processes_with_disk(Some(&dir), &in_mem, &range_query);
        assert_eq!(res.processes.len(), 3);
        let p1 = res.processes.iter().find(|p| p.pid == 1).unwrap();
        let p2 = res.processes.iter().find(|p| p.pid == 2).unwrap();
        let p3 = res.processes.iter().find(|p| p.pid == 3).unwrap();
        assert_eq!(p1.cpu, Some(5.0)); // 20 / 4
        assert_eq!(p2.cpu, Some(30.0)); // (40 + 60 + 20) / 4
        assert_eq!(p3.cpu, Some(30.0)); // (80 + 40) / 4

        // Trends: 4 populated buckets
        assert_eq!(res.trends.get(&(2, 2)).unwrap().len(), 4);
        assert_eq!(
            res.trends.get(&(2, 2)).unwrap(),
            &vec![Some(40.), Some(60.), Some(20.), None]
        );

        // Single-process series (deduped t=120s)
        assert_eq!(
            res.process_series,
            vec![
                (60 * SECOND, Some(40.)),
                (120 * SECOND, Some(60.)),
                (180 * SECOND, Some(20.)),
                (240 * SECOND, None),
            ]
        );

        // Top-by-time
        assert_eq!(res.top_cpu_by_time.len(), 4);
        assert_eq!(res.top_cpu_by_time[0].1[0].1, 40.);
        assert_eq!(res.top_cpu_by_time[2].1[0].1, 80.);
        assert!(res.top_gpu_by_time.is_empty());

        // 2. Instant query at t=70s (closest to d1 at 60s)
        let instant_query = ProcessQuery {
            start: 0,
            end: 240 * SECOND,
            instant: 70 * SECOND,
            range: false,
            need_trends: false,
            gpu_trend: false,
            observed_process: None,
            observed_metric: ProcessMetric::Cpu,
            need_top_cpu: false,
            need_top_gpu: true,
        };
        let inst_res = query_processes_with_disk(Some(&dir), &in_mem, &instant_query);
        assert_eq!(inst_res.processes.len(), 2);
        assert!(inst_res.top_cpu_by_time.is_empty());
        assert_eq!(inst_res.top_gpu_by_time[0].1[0].1, 30.);

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn load_handles_24h_30s_buckets_over_2860_records() {
        let dir = std::env::temp_dir().join(format!(
            "argus-history-load-24h-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let now_t = 25 * HOUR;
        let cutoff = now_t - RETENTION;
        let mut current_hour = u64::MAX;
        let mut writer: Option<std::io::BufWriter<File>> = None;
        let mut t = cutoff;
        while t <= now_t {
            let hour = t / HOUR;
            if hour != current_hour {
                if let Some(mut w) = writer.take() {
                    w.flush().unwrap();
                }
                let file = File::create(hour_path(&dir, t)).unwrap();
                writer = Some(std::io::BufWriter::new(file));
                current_hour = hour;
            }
            let record = Record {
                time: t,
                metrics: vec![(Metric::new(Group::Cpu, Kind::Usage, ""), 25.0)].into(),
                ..Default::default()
            };
            let w = writer.as_mut().unwrap();
            serde_json::to_writer(&mut *w, &record).unwrap();
            w.write_all(b"\n").unwrap();
            t += 30 * SECOND;
        }
        if let Some(mut w) = writer.take() {
            w.flush().unwrap();
        }

        let loaded = load(&dir, now_t);
        assert!(loaded.len() > 2860);
        assert_eq!(loaded.len(), 2881);
        assert_eq!(loaded.first().unwrap().time, cutoff);
        assert_eq!(loaded.last().unwrap().time, now_t);

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn query_processes_with_disk_separates_top_cpu_and_top_gpu() {
        let dir = std::env::temp_dir().join(format!(
            "argus-history-top-cpu-gpu-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);

        let d1 = Record {
            time: 60 * SECOND,
            processes: vec![
                process_with_gpu(1, 1, Some(90.), Some(10.)),
                process_with_gpu(2, 2, Some(20.), Some(80.)),
            ],
            ..Default::default()
        };
        append(&dir, &d1).unwrap();

        let both_query = ProcessQuery {
            start: 0,
            end: 120 * SECOND,
            instant: 60 * SECOND,
            range: false,
            need_trends: false,
            gpu_trend: false,
            observed_process: None,
            observed_metric: ProcessMetric::Cpu,
            need_top_cpu: true,
            need_top_gpu: true,
        };
        let both = query_processes_with_disk(Some(&dir), &[], &both_query);
        assert_eq!(both.top_cpu_by_time.len(), 1);
        assert_eq!(both.top_gpu_by_time.len(), 1);
        assert_eq!(both.top_cpu_by_time[0].1[0].0.as_ref(), "process-1");
        assert_eq!(both.top_cpu_by_time[0].1[0].1, 90.);
        assert_eq!(both.top_gpu_by_time[0].1[0].0.as_ref(), "process-2");
        assert_eq!(both.top_gpu_by_time[0].1[0].1, 80.);

        let none_query = ProcessQuery {
            need_top_cpu: false,
            need_top_gpu: false,
            ..both_query
        };
        let none = query_processes_with_disk(Some(&dir), &[], &none_query);
        assert!(none.top_cpu_by_time.is_empty());
        assert!(none.top_gpu_by_time.is_empty());
        assert!(none.process_series.is_empty());

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn query_processes_with_disk_handles_unsorted_in_memory() {
        let dir = std::env::temp_dir().join(format!(
            "argus-history-unsorted-mem-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);

        append(
            &dir,
            &Record {
                time: 60 * SECOND,
                processes: vec![process_with_gpu(1, 1, Some(10.), None)],
                ..Default::default()
            },
        )
        .unwrap();
        // Sentinel value at t=120s on disk that must be shadowed by in_memory's min timestamp (120s).
        append(
            &dir,
            &Record {
                time: 120 * SECOND,
                processes: vec![process_with_gpu(1, 1, Some(999.), None)],
                ..Default::default()
            },
        )
        .unwrap();

        let in_mem = vec![
            Record {
                time: 240 * SECOND,
                processes: vec![process_with_gpu(1, 1, Some(40.), None)],
                ..Default::default()
            },
            Record {
                time: 120 * SECOND,
                processes: vec![process_with_gpu(1, 1, Some(20.), None)],
                ..Default::default()
            },
            Record {
                time: 180 * SECOND,
                processes: vec![process_with_gpu(1, 1, Some(30.), None)],
                ..Default::default()
            },
        ];

        let query = ProcessQuery {
            start: 60 * SECOND,
            end: 240 * SECOND,
            instant: 240 * SECOND,
            range: true,
            need_trends: false,
            gpu_trend: false,
            observed_process: Some((1, 1)),
            observed_metric: ProcessMetric::Cpu,
            need_top_cpu: true,
            need_top_gpu: false,
        };
        let res = query_processes_with_disk(Some(&dir), &in_mem, &query);
        assert_eq!(
            res.process_series,
            vec![
                (60 * SECOND, Some(10.)),
                (120 * SECOND, Some(20.)),
                (180 * SECOND, Some(30.)),
                (240 * SECOND, Some(40.)),
            ]
        );
        assert_eq!(res.top_cpu_by_time.len(), 4);
        assert_eq!(res.top_cpu_by_time[1].1[0].1, 20.);

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn extract_json_time_handles_edge_cases() {
        assert_eq!(
            extract_json_time(r#"{"time":1700000000000,"metrics":[]}"#),
            Some(1700000000000)
        );
        assert_eq!(
            extract_json_time(r#"  {  "time" :  42 , "metrics":[]}"#),
            Some(42)
        );
        assert_eq!(extract_json_time(r#"{"time":0}"#), Some(0));
        assert_eq!(extract_json_time(r#"{"other_time":123,"time":456}"#), None);
        assert_eq!(extract_json_time(r#"{"time":-5}"#), None);
        assert_eq!(extract_json_time(r#"{"time":12.5}"#), None);
        assert_eq!(extract_json_time(r#"{"time":"123"}"#), None);
        assert_eq!(extract_json_time("bad"), None);
    }

    fn rich_sample() -> Sample {
        let mut s = Sample::default();
        s.cpu = Some(35.0);
        s.kernel = Some(12.0);
        s.memory_kib = 2048;
        s.memory.committed = Some(4096);
        s.memory.cached = 1024;
        s.memory.reclaim = 256;
        s.memory.unreclaim = 128;
        s.rates = [Some(1000.0), Some(2000.0), Some(300.0), Some(400.0)];
        s.hw.busy = Some(25.0);
        s.hw.handles = "1234".to_owned();
        s.hw.telemetry.power[0] = Some(45.0);
        s.hw.telemetry.sensors.push(("Package".to_owned(), 62.0));
        s.hw.telemetry.logical.insert(
            0,
            crate::cpu::Thread {
                mhz: Some(3600.0),
                ..Default::default()
            },
        );
        let mut disk = crate::disk::Disk::default();
        disk.model = "TestSSD".to_owned();
        disk.temp = Some(41.0);
        disk.point = crate::disk::Point {
            read: Some(100.0),
            write: Some(200.0),
            active: Some(10.0),
            response: Some(0.5),
        };
        s.hw.disks.insert("nvme0n1".to_owned(), disk);
        let mut nic = crate::network::Adapter::default();
        nic.name = "eth0".to_owned();
        nic.point = crate::network::Point {
            rx: Some(300.0),
            tx: Some(400.0),
        };
        s.hw.nics.push(nic);
        let mut proc_row = row(10, "worker", Some(15.0), Some(1024));
        proc_row.gpu = Some(8.0);
        proc_row.io = [Some(50.0), Some(75.0), Some(125.0)];
        proc_row.threads = Some(4);
        proc_row.fds = Some(32);
        s.rows.push(proc_row);
        s
    }

    #[test]
    fn config_toggles_suppress_only_targeted_metrics_and_preserve_totals() {
        let s = rich_sample();
        let disk_dev = "TestSSD · nvme0n1";
        let gpu_dev = "TestGPU · gpu0";

        let disabled = HistoryRecordConfig {
            enabled: false,
            ..Default::default()
        };
        let empty = Record::from_sample_with_config(&s, 1000, true, &disabled);
        assert!(empty.metrics.into_pairs().is_empty());
        assert!(empty.processes.is_empty());

        let totals_only = HistoryRecordConfig {
            enabled: true,
            processor_details: false,
            sensors: false,
            memory_details: false,
            system_counts: false,
            per_disk: false,
            per_nic: false,
            per_gpu: false,
            battery_details: false,
            process_disk_io: false,
            process_gpu_and_counts: false,
            max_processes_per_frame: Some(20),
            hot_detail_ms: 300 * SECOND,
            retention_ms: RETENTION,
            retention_max_bytes: None,
            rollup_after_ms: None,
        };
        let mut r = Record::from_sample_with_config(&s, 1000, true, &totals_only);
        record_gpu_metrics(
            gpu_dev,
            Some(25.0),
            Some(512 * 1024 * 1024),
            Some(64 * 1024 * 1024),
            Some(55.0),
            Some(90.0),
            Some(1800.0),
            Some(1500),
            Some(950),
            &totals_only,
            r.metrics.pairs_mut(),
        );
        // System totals remain present.
        assert_eq!(
            r.value(&Metric::new(Group::Cpu, Kind::Usage, "")),
            Some(35.0)
        );
        assert_eq!(
            r.value(&Metric::new(Group::Memory, Kind::Used, "")),
            Some(2048.0 * 1024.0)
        );
        assert_eq!(
            r.value(&Metric::new(Group::Disk, Kind::Traffic, "")),
            Some(3000.0)
        );
        assert_eq!(
            r.value(&Metric::new(Group::Network, Kind::Traffic, "")),
            Some(700.0)
        );
        assert_eq!(
            r.value(&Metric::new(Group::Gpu, Kind::Usage, "")),
            Some(25.0)
        );

        // Targeted category metrics are suppressed.
        assert_eq!(r.value(&Metric::new(Group::Cpu, Kind::Kernel, "")), None);
        assert_eq!(r.value(&Metric::new(Group::Cpu, Kind::Frequency, "")), None);
        assert_eq!(r.value(&Metric::new(Group::Cpu, Kind::Power, "")), None);
        assert_eq!(
            r.value(&Metric::new(Group::Cpu, Kind::Temperature, "")),
            None
        );
        assert_eq!(
            r.value(&Metric::new(Group::Memory, Kind::Committed, "")),
            None
        );
        assert_eq!(r.value(&Metric::new(Group::Memory, Kind::Cached, "")), None);
        assert_eq!(
            r.value(&Metric::new(Group::Memory, Kind::Reclaim, "")),
            None
        );
        assert_eq!(
            r.value(&Metric::new(Group::Memory, Kind::Unreclaim, "")),
            None
        );
        assert_eq!(
            r.value(&Metric::new(Group::Disk, Kind::Read, disk_dev)),
            None
        );
        assert_eq!(
            r.value(&Metric::new(Group::Disk, Kind::Temperature, disk_dev)),
            None
        );
        assert_eq!(
            r.value(&Metric::new(Group::Network, Kind::Read, "eth0")),
            None
        );
        assert_eq!(
            r.value(&Metric::new(Group::Gpu, Kind::Usage, gpu_dev)),
            None
        );
        assert_eq!(
            r.value(&Metric::new(Group::Gpu, Kind::Temperature, gpu_dev)),
            None
        );
        assert_eq!(r.value(&Metric::new(Group::Gpu, Kind::Fan, gpu_dev)), None);
        assert_eq!(
            r.value(&Metric::new(Group::Gpu, Kind::Voltage, gpu_dev)),
            None
        );
        assert_eq!(
            r.value(&Metric::new(Group::System, Kind::Processes, "")),
            None
        );
        assert_eq!(
            r.value(&Metric::new(Group::System, Kind::Threads, "")),
            None
        );
        assert_eq!(
            r.value(&Metric::new(Group::System, Kind::Handles, "")),
            None
        );

        // Enabling only `sensors` restores temperatures and GPU sensors without per-disk I/O or per-GPU usage.
        let sensors_only = HistoryRecordConfig {
            sensors: true,
            ..totals_only.clone()
        };
        let mut rs = Record::from_sample_with_config(&s, 1000, false, &sensors_only);
        record_gpu_metrics(
            gpu_dev,
            Some(25.0),
            Some(512 * 1024 * 1024),
            Some(64 * 1024 * 1024),
            Some(55.0),
            Some(90.0),
            Some(1800.0),
            Some(1500),
            Some(950),
            &sensors_only,
            rs.metrics.pairs_mut(),
        );
        assert_eq!(
            rs.value(&Metric::new(Group::Cpu, Kind::Temperature, "")),
            Some(62.0)
        );
        assert_eq!(
            rs.value(&Metric::new(Group::Disk, Kind::Temperature, disk_dev)),
            Some(41.0)
        );
        assert_eq!(
            rs.value(&Metric::new(Group::Gpu, Kind::Temperature, gpu_dev)),
            Some(55.0)
        );
        assert_eq!(
            rs.value(&Metric::new(Group::Gpu, Kind::Power, gpu_dev)),
            Some(90.0)
        );
        assert_eq!(
            rs.value(&Metric::new(Group::Gpu, Kind::Frequency, gpu_dev)),
            Some(1800.0)
        );
        assert_eq!(
            rs.value(&Metric::new(Group::Gpu, Kind::Fan, gpu_dev)),
            Some(1500.0)
        );
        assert_eq!(
            rs.value(&Metric::new(Group::Gpu, Kind::Voltage, gpu_dev)),
            Some(0.95)
        );
        assert_eq!(
            rs.value(&Metric::new(Group::Disk, Kind::Read, disk_dev)),
            None
        );
        assert_eq!(
            rs.value(&Metric::new(Group::Gpu, Kind::Usage, gpu_dev)),
            None
        );

        let per_gpu_only = HistoryRecordConfig {
            per_gpu: true,
            ..totals_only
        };
        let mut rg = Record::from_sample_with_config(&s, 1000, false, &per_gpu_only);
        record_gpu_metrics(
            gpu_dev,
            Some(25.0),
            Some(512 * 1024 * 1024),
            Some(64 * 1024 * 1024),
            Some(55.0),
            Some(90.0),
            Some(1800.0),
            Some(1500),
            Some(950),
            &per_gpu_only,
            rg.metrics.pairs_mut(),
        );
        assert_eq!(
            rg.value(&Metric::new(Group::Gpu, Kind::Usage, gpu_dev)),
            Some(25.0)
        );
        assert_eq!(
            rg.value(&Metric::new(Group::Gpu, Kind::Dedicated, gpu_dev)),
            Some((512 * 1024 * 1024) as f64)
        );
        assert_eq!(
            rg.value(&Metric::new(Group::Gpu, Kind::Shared, gpu_dev)),
            Some((64 * 1024 * 1024) as f64)
        );
        assert_eq!(
            rg.value(&Metric::new(Group::Gpu, Kind::Temperature, gpu_dev)),
            None
        );
    }

    #[test]
    fn config_process_field_toggles_clear_io_gpu_and_counts() {
        let s = rich_sample();

        let no_io = HistoryRecordConfig {
            process_disk_io: false,
            ..Default::default()
        };
        let r_no_io = Record::from_sample_with_config(&s, 1000, true, &no_io);
        assert_eq!(r_no_io.processes.len(), 1);
        assert_eq!(r_no_io.processes[0].io, [None, None, None]);
        assert_eq!(r_no_io.processes[0].gpu, Some(8.0));
        assert_eq!(r_no_io.processes[0].threads, Some(4));
        assert_eq!(r_no_io.processes[0].handles, Some(32));

        let no_gpu_counts = HistoryRecordConfig {
            process_gpu_and_counts: false,
            ..Default::default()
        };
        let r_no_gpu = Record::from_sample_with_config(&s, 1000, true, &no_gpu_counts);
        assert_eq!(r_no_gpu.processes.len(), 1);
        assert_eq!(
            r_no_gpu.processes[0].io,
            [Some(50.0), Some(75.0), Some(125.0)]
        );
        assert_eq!(r_no_gpu.processes[0].gpu, None);
        assert_eq!(r_no_gpu.processes[0].threads, None);
        assert_eq!(r_no_gpu.processes[0].handles, None);
    }

    #[test]
    fn config_max_processes_per_frame_captures_top_cpu_rss_io_gpu_and_unlimited() {
        let mut s = Sample::default();
        for i in 1..=30u32 {
            let mut r = row(
                i,
                &format!("mid-{i}"),
                Some(10.0 - i as f64 * 0.1),
                Some(5000 - i as u64 * 10),
            );
            r.io = [Some(10.0), Some(10.0), Some(20.0)];
            r.gpu = Some(1.0);
            s.rows.push(r);
        }
        // Four distinct specialists that would be missed by a single-dimension sort.
        let cpu_hog = row(101, "cpu-hog", Some(99.0), Some(10));
        let rss_hog = row(102, "rss-hog", Some(0.1), Some(999_999));
        let mut io_hog = row(103, "io-hog", Some(0.1), Some(10));
        io_hog.io = [Some(500_000.0), Some(500_000.0), Some(1_000_000.0)];
        let mut gpu_hog = row(104, "gpu-hog", Some(0.1), Some(10));
        gpu_hog.gpu = Some(98.0);
        s.rows.extend([cpu_hog, rss_hog, io_hog, gpu_hog]);

        let default_cfg = HistoryRecordConfig::default();
        assert_eq!(default_cfg.max_processes_per_frame, Some(20));
        assert_eq!(default_cfg.hot_detail_ms, 300 * SECOND);
        assert_eq!(default_cfg.retention_ms, RETENTION);

        let capped = Record::from_sample_with_config(&s, 1000, true, &default_cfg);
        assert_eq!(capped.processes.len(), 20);
        let pids: HashSet<u32> = capped.processes.iter().map(|p| p.pid).collect();
        assert!(pids.contains(&101), "missing top CPU process");
        assert!(pids.contains(&102), "missing top RSS process");
        assert!(pids.contains(&103), "missing top I/O process");
        assert!(pids.contains(&104), "missing top GPU process");

        let unlimited = HistoryRecordConfig {
            max_processes_per_frame: None,
            ..default_cfg
        };
        let all = Record::from_sample_with_config(&s, 1000, true, &unlimited);
        assert_eq!(all.processes.len(), 34);
    }

    #[test]
    fn history_respects_enabled_toggle_and_hot_detail_ms() {
        let mut history = History::new_in_memory();
        assert_eq!(history.config().hot_detail_ms, 300 * SECOND);

        let make_rec = |time: u64| Record {
            time,
            metrics: vec![(Metric::new(Group::Cpu, Kind::Usage, ""), 1.0)].into(),
            ..Default::default()
        };

        for sec in 0..=420u64 {
            let mut rec = make_rec(sec * SECOND);
            rec.processes.push(process(1, 1, Some(10.0)));
            history.record(rec);
        }
        // Only the latest 300s hot window retains process lists after compaction.
        let latest = 420 * SECOND;
        assert!(
            history
                .records
                .iter()
                .filter(|r| r.time < latest - 300 * SECOND)
                .all(|r| r.processes.is_empty())
        );

        let count_before_disable = history.records.len();
        history.set_config(HistoryRecordConfig {
            enabled: false,
            hot_detail_ms: 60 * SECOND,
            ..HistoryRecordConfig::default()
        });
        assert!(!history.config().enabled);
        assert!(
            history
                .records
                .iter()
                .filter(|r| r.time < latest - 60 * SECOND)
                .all(|r| r.processes.is_empty())
        );
        let count_after_compact = history.records.len();
        assert!(count_after_compact <= count_before_disable);

        history.record(make_rec(401 * SECOND));
        assert_eq!(history.records.len(), count_after_compact);
    }

    #[test]
    fn history_drains_initial_records_even_when_disabled() {
        let (loaded_tx, initial_rx) = mpsc::channel();
        let make_rec = |time: u64| Record {
            time,
            metrics: vec![(Metric::new(Group::Cpu, Kind::Usage, ""), 12.0)].into(),
            ..Default::default()
        };
        loaded_tx.send(vec![make_rec(10 * SECOND)]).unwrap();

        let config = HistoryRecordConfig {
            enabled: false,
            retention_ms: 48 * HOUR,
            ..HistoryRecordConfig::default()
        };
        let policy = Arc::new(RwLock::new(DiskPolicy::from(&config)));
        let mut history = History {
            records: VecDeque::new(),
            catalog: BTreeSet::new(),
            config,
            policy,
            dir: None,
            interner: NameInterner::default(),
            writer: None,
            pending_appends: Arc::new(AtomicUsize::new(0)),
            initial: initial_rx,
            initial_discarded: false,
            last_saved: None,
            last_compact: 0,
        };

        // Calling record() while disabled still merges initial disk records,
        // without appending the new disabled sample.
        history.record(make_rec(20 * SECOND));
        assert_eq!(history.records.len(), 1);
        assert_eq!(history.records[0].time, 10 * SECOND);
        assert_eq!(history.policy.read().unwrap().retention_ms, 48 * HOUR);

        history.set_config(HistoryRecordConfig {
            retention_ms: 72 * HOUR,
            ..history.config().clone()
        });
        assert_eq!(history.policy.read().unwrap().retention_ms, 72 * HOUR);
    }

    #[test]
    fn select_top_processes_respects_io_and_gpu_toggles() {
        let mut s = Sample::default();
        // 25 ordinary processes with positive CPU & RSS, zero IO & GPU.
        for i in 1..=25u32 {
            s.rows.push(row(
                i,
                &format!("normal-{i}"),
                Some(30.0 - i as f64),
                Some(20_000 - i as u64 * 100),
            ));
        }
        // An IO-only specialist and a GPU-only specialist (tiny RSS, zero CPU).
        let mut io_only = row(201, "io-only", Some(0.0), Some(1));
        io_only.io = [Some(100_000.0), Some(100_000.0), Some(200_000.0)];
        let mut gpu_only = row(202, "gpu-only", Some(0.0), Some(1));
        gpu_only.gpu = Some(95.0);
        s.rows.extend([io_only, gpu_only]);

        let no_io_gpu = HistoryRecordConfig {
            process_disk_io: false,
            process_gpu_and_counts: false,
            max_processes_per_frame: Some(20),
            ..HistoryRecordConfig::default()
        };
        let rec_no_io_gpu = Record::from_sample_with_config(&s, 1000, true, &no_io_gpu);
        let pids_disabled: HashSet<u32> = rec_no_io_gpu.processes.iter().map(|p| p.pid).collect();
        assert!(!pids_disabled.contains(&201));
        assert!(!pids_disabled.contains(&202));

        let with_io_gpu = HistoryRecordConfig {
            process_disk_io: true,
            process_gpu_and_counts: true,
            max_processes_per_frame: Some(20),
            ..HistoryRecordConfig::default()
        };
        let rec_with_io_gpu = Record::from_sample_with_config(&s, 1000, true, &with_io_gpu);
        let pids_enabled: HashSet<u32> = rec_with_io_gpu.processes.iter().map(|p| p.pid).collect();
        assert!(pids_enabled.contains(&201));
        assert!(pids_enabled.contains(&202));
    }

    #[test]
    fn rollup_to_minute_preserves_average_peak_and_top_processes() {
        let cpu = Metric::new(Group::Cpu, Kind::Usage, "");
        let records = vec![
            Record {
                time: 60_000,
                metrics: vec![(cpu.clone(), 20.0)].into(),
                processes: vec![
                    process(1, 1, Some(10.0)),
                    process(2, 2, Some(50.0)),
                    process(3, 3, Some(5.0)),
                ],
                ..Default::default()
            },
            Record {
                time: 65_000,
                metrics: vec![(cpu.clone(), 80.0)].into(),
                processes: vec![process(1, 1, Some(40.0)), process(2, 2, Some(30.0))],
                ..Default::default()
            },
            Record {
                time: 120_000,
                metrics: vec![(cpu.clone(), 10.0)].into(),
                processes: vec![process(1, 1, Some(15.0))],
                ..Default::default()
            },
        ];

        let rolled = rollup_records_to_minute(records, Some(2));
        assert_eq!(rolled.len(), 2);
        assert!(rolled[0].rolled_up);
        assert_eq!(rolled[0].time, 60_000);
        assert_eq!(rolled[0].value(&cpu), Some(50.0));
        assert_eq!(rolled[0].peak_metrics[0].1, 80.0);
        assert_eq!(rolled[0].processes.len(), 2);
        // Top 2 processes kept with per-minute peak CPU: pid 2 (50%), pid 1 (40%).
        assert_eq!(rolled[0].processes[0].pid, 2);
        assert_eq!(rolled[0].processes[0].cpu, Some(50.0));
        assert_eq!(rolled[0].processes[1].pid, 1);
        assert_eq!(rolled[0].processes[1].cpu, Some(40.0));
        assert_eq!(rolled[1].time, 120_000);
        assert_eq!(rolled[1].value(&cpu), Some(10.0));
    }

    #[test]
    fn cleanup_policy_enforces_time_and_space_limits_oldest_first() {
        let dir = std::env::temp_dir().join(format!(
            "argus-history-dual-limit-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        for h in [10u64, 20, 30, 40] {
            let rec = Record {
                time: h * HOUR + 1000,
                metrics: vec![(Metric::new(Group::Cpu, Kind::Usage, ""), 50.0)].into(),
                processes: vec![process(1, 1, Some(25.0))],
                ..Default::default()
            };
            append(&dir, &rec).unwrap();
        }
        let one_size = fs::metadata(dir.join("30.jsonl")).unwrap().len();
        let now_t = 40 * HOUR + 5000;

        // Time limit removes hour 10 (older than 25h before hour 40);
        // Space limit fits ~2 files so hour 20 is also removed, preserving hours 30 & 40.
        cleanup_policy(
            &dir,
            now_t,
            DiskPolicy {
                retention_ms: 25 * HOUR,
                retention_max_bytes: Some(one_size * 2 + 4),
                rollup_after_ms: None,
                max_processes_per_frame: Some(20),
            },
        );
        let remaining: Vec<u64> = list_hour_files(&dir)
            .into_iter()
            .map(|(h, _, _)| h)
            .collect();
        assert_eq!(remaining, vec![30, 40]);

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn storage_stats_and_estimates_and_file_uri_decoding() {
        let dir =
            std::env::temp_dir().join(format!("argus-history-stats-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        append(
            &dir,
            &Record {
                time: 5 * HOUR + 10_000,
                metrics: vec![(Metric::new(Group::Cpu, Kind::Usage, ""), 12.0)].into(),
                processes: vec![process(1, 1, Some(10.0))],
                ..Default::default()
            },
        )
        .unwrap();
        append(
            &dir,
            &Record {
                time: 6 * HOUR + 20_000,
                metrics: vec![(Metric::new(Group::Cpu, Kind::Usage, ""), 18.0)].into(),
                processes: Vec::new(),
                ..Default::default()
            },
        )
        .unwrap();

        let stats = scan_storage_stats(&dir);
        assert_eq!(stats.file_count, 2);
        assert_eq!(stats.earliest_ms, Some(5 * HOUR + 10_000));
        assert!(stats.system_bytes > 0);
        assert!(stats.process_bytes > 0);
        assert_eq!(stats.system_bytes + stats.process_bytes, stats.total_bytes);

        // Migrate to another dir and clear.
        let dst =
            std::env::temp_dir().join(format!("argus-history-stats-dst-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dst);
        migrate_history_files(&dir, &dst).unwrap();
        assert_eq!(list_hour_files(&dir).len(), 0);
        assert_eq!(list_hour_files(&dst).len(), 2);
        clear_directory_history(&dst).unwrap();
        assert_eq!(list_hour_files(&dst).len(), 0);
        fs::remove_dir_all(&dir).unwrap();
        fs::remove_dir_all(&dst).unwrap();

        // Capacity & retention estimates.
        let defaults = HistorySettings::default();
        let daily_all = estimate_daily_bytes(&defaults, HardwareCounts::default());
        let minimal = HistorySettings {
            processor_details: false,
            sensors: false,
            memory_details: false,
            system_counts: false,
            per_disk: false,
            per_nic: false,
            per_gpu: false,
            battery_details: false,
            process_disk_io: false,
            process_gpu_and_counts: false,
            max_processes_per_frame: Some(0),
            ..defaults.clone()
        };
        let daily_min = estimate_daily_bytes(&minimal, HardwareCounts::default());
        assert!(daily_all > daily_min);

        let est_time = estimate_retention(&minimal, daily_min);
        assert!(matches!(
            est_time,
            RetentionEstimate::TimeLimited { days: 7, .. }
        ));

        let tight_space = HistorySettings {
            retention_days: Some(365),
            retention_max_mb: Some(100),
            ..defaults
        };
        let est_space = estimate_retention(&tight_space, daily_all);
        assert!(matches!(est_space, RetentionEstimate::SpaceLimited { .. }));

        let unlimited = HistorySettings {
            retention_days: None,
            retention_max_mb: None,
            ..minimal
        };
        assert!(matches!(
            estimate_retention(&unlimited, daily_min),
            RetentionEstimate::Unlimited { .. }
        ));

        // URI decoding with percent-encoded UTF-8 & spaces.
        assert_eq!(
            decode_file_uri("file:///tmp/argus%20history/%E6%95%B0%E6%8D%AE"),
            Some(PathBuf::from("/tmp/argus history/数据"))
        );
        assert_eq!(
            decode_file_uri("file://localhost/var/tmp/hist"),
            Some(PathBuf::from("/var/tmp/hist"))
        );
        assert_eq!(decode_file_uri("https://example.com/a"), None);
    }
}
