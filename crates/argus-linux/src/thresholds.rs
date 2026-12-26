// Threshold definitions, configuration rules, and sustained breach tracking.

use crate::{
    components::{Metric, available, super_rate},
    disk::Disk,
    sample::Sample,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    #[default]
    Normal,
    High,
    Critical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparator {
    AtLeast,
    AtMost,
}

impl Comparator {
    pub fn matches(self, value: f64, limit: f64) -> bool {
        match self {
            Self::AtLeast => value >= limit,
            Self::AtMost => value <= limit,
        }
    }
}

/// Allowed sustained duration presets in seconds (0 = immediate).
pub const DURATION_OPTIONS: [u64; 6] = [0, 3, 5, 10, 30, 60];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ThresholdKind {
    #[serde(rename = "cpu.usage")]
    CpuUsage,
    #[serde(rename = "cpu.temperature")]
    CpuTemperature,
    #[serde(rename = "cpu.frequency")]
    CpuFrequency,
    #[serde(rename = "cpu.power")]
    CpuPower,
    #[serde(rename = "memory.usage")]
    MemoryUsage,
    #[serde(rename = "gpu.usage")]
    GpuUsage,
    #[serde(rename = "gpu.temperature")]
    GpuTemperature,
    #[serde(rename = "gpu.vram")]
    GpuVram,
    #[serde(rename = "gpu.frequency")]
    GpuFrequency,
    #[serde(rename = "gpu.power")]
    GpuPower,
    #[serde(rename = "gpu.fan")]
    GpuFan,
    #[serde(rename = "disk.rate")]
    DiskRate,
    #[serde(rename = "disk.active")]
    DiskActive,
    #[serde(rename = "disk.temperature")]
    DiskTemperature,
    #[serde(rename = "network.rate")]
    NetworkRate,
    #[serde(rename = "battery.charge")]
    BatteryCharge,
}

pub const ALL_KINDS: [ThresholdKind; 16] = [
    ThresholdKind::CpuUsage,
    ThresholdKind::CpuTemperature,
    ThresholdKind::CpuFrequency,
    ThresholdKind::CpuPower,
    ThresholdKind::MemoryUsage,
    ThresholdKind::GpuUsage,
    ThresholdKind::GpuTemperature,
    ThresholdKind::GpuVram,
    ThresholdKind::GpuFrequency,
    ThresholdKind::GpuPower,
    ThresholdKind::GpuFan,
    ThresholdKind::DiskRate,
    ThresholdKind::DiskActive,
    ThresholdKind::DiskTemperature,
    ThresholdKind::NetworkRate,
    ThresholdKind::BatteryCharge,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThresholdSpec {
    pub group: &'static str,
    pub metric_key: &'static str,
    pub dot_color: u32,
    pub comparator: Comparator,
    pub has_high_toggle: bool,
    pub default_high: Option<f64>,
    pub default_critical: f64,
    pub unit: &'static str,
    pub min_value: f64,
    pub max_value: f64,
}

impl ThresholdKind {
    pub fn from_metric_kind(kind: &str) -> Option<Self> {
        match kind {
            "cpu.usage" => Some(Self::CpuUsage),
            "cpu.temperature" => Some(Self::CpuTemperature),
            "cpu.frequency" => Some(Self::CpuFrequency),
            "cpu.power" => Some(Self::CpuPower),
            "memory.usage" | "memory.used" => Some(Self::MemoryUsage),
            "gpu.usage" => Some(Self::GpuUsage),
            "gpu.temperature" => Some(Self::GpuTemperature),
            "gpu.vram" => Some(Self::GpuVram),
            "gpu.frequency" => Some(Self::GpuFrequency),
            "gpu.power" => Some(Self::GpuPower),
            "gpu.fan" => Some(Self::GpuFan),
            "disk.rate" => Some(Self::DiskRate),
            "disk.active" => Some(Self::DiskActive),
            "disk.temperature" => Some(Self::DiskTemperature),
            "network.rate" => Some(Self::NetworkRate),
            "battery.charge" => Some(Self::BatteryCharge),
            _ => None,
        }
    }

    pub fn spec(self) -> ThresholdSpec {
        const COLOR_CPU: u32 = 0x008ec6;
        const COLOR_MEMORY: u32 = 0x7251ff;
        const COLOR_GPU: u32 = 0xe82f72;
        const COLOR_DISK: u32 = 0xd58100;
        const COLOR_NETWORK: u32 = 0x0ba651;
        const COLOR_BATTERY: u32 = 0x7ba415;

        let make = |group: &'static str,
                    metric_key: &'static str,
                    dot_color: u32,
                    comparator: Comparator,
                    has_high_toggle: bool,
                    default_high: Option<f64>,
                    default_critical: f64,
                    unit: &'static str| ThresholdSpec {
            group,
            metric_key,
            dot_color,
            comparator,
            has_high_toggle,
            default_high,
            default_critical,
            unit,
            min_value: match unit {
                "%" => 0.0,
                "°C" => 0.0,
                "GHz" => 0.1,
                "W" => 1.0,
                "RPM" => 100.0,
                "MB/s" => 0.1,
                _ => 0.0,
            },
            max_value: match unit {
                "%" => 100.0,
                "°C" => 200.0,
                "GHz" => 20.0,
                "W" => 2000.0,
                "RPM" => 20000.0,
                "MB/s" => 100000.0,
                _ => 100.0,
            },
        };

        match self {
            Self::CpuUsage => make(
                "cpu",
                "usage",
                COLOR_CPU,
                Comparator::AtLeast,
                false,
                Some(80.0),
                95.0,
                "%",
            ),
            Self::CpuTemperature => make(
                "cpu",
                "temperature",
                COLOR_CPU,
                Comparator::AtLeast,
                false,
                Some(80.0),
                95.0,
                "°C",
            ),
            Self::CpuFrequency => make(
                "cpu",
                "frequency",
                COLOR_CPU,
                Comparator::AtLeast,
                true,
                Some(4.5),
                5.2,
                "GHz",
            ),
            Self::CpuPower => make(
                "cpu",
                "power",
                COLOR_CPU,
                Comparator::AtLeast,
                true,
                Some(65.0),
                85.0,
                "W",
            ),
            Self::MemoryUsage => make(
                "memory",
                "memoryUsage",
                COLOR_MEMORY,
                Comparator::AtLeast,
                false,
                Some(80.0),
                95.0,
                "%",
            ),
            Self::GpuUsage => make(
                "gpu",
                "usage",
                COLOR_GPU,
                Comparator::AtLeast,
                false,
                Some(80.0),
                95.0,
                "%",
            ),
            Self::GpuTemperature => make(
                "gpu",
                "temperature",
                COLOR_GPU,
                Comparator::AtLeast,
                false,
                Some(80.0),
                95.0,
                "°C",
            ),
            Self::GpuVram => make(
                "gpu",
                "vram",
                COLOR_GPU,
                Comparator::AtLeast,
                false,
                Some(80.0),
                95.0,
                "%",
            ),
            Self::GpuFrequency => make(
                "gpu",
                "frequency",
                COLOR_GPU,
                Comparator::AtLeast,
                true,
                Some(2.2),
                2.6,
                "GHz",
            ),
            Self::GpuPower => make(
                "gpu",
                "power",
                COLOR_GPU,
                Comparator::AtLeast,
                true,
                Some(80.0),
                100.0,
                "W",
            ),
            Self::GpuFan => make(
                "gpu",
                "fan",
                COLOR_GPU,
                Comparator::AtLeast,
                true,
                Some(2500.0),
                3200.0,
                "RPM",
            ),
            Self::DiskRate => make(
                "disk",
                "diskRate",
                COLOR_DISK,
                Comparator::AtLeast,
                true,
                Some(50.0),
                200.0,
                "MB/s",
            ),
            Self::DiskActive => make(
                "disk",
                "active",
                COLOR_DISK,
                Comparator::AtLeast,
                false,
                Some(80.0),
                95.0,
                "%",
            ),
            Self::DiskTemperature => make(
                "disk",
                "temperature",
                COLOR_DISK,
                Comparator::AtLeast,
                false,
                None,
                95.0,
                "°C",
            ),
            Self::NetworkRate => make(
                "network",
                "networkRate",
                COLOR_NETWORK,
                Comparator::AtLeast,
                true,
                Some(5.0),
                20.0,
                "MB/s",
            ),
            Self::BatteryCharge => make(
                "battery",
                "charge",
                COLOR_BATTERY,
                Comparator::AtMost,
                false,
                Some(20.0),
                10.0,
                "%",
            ),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThresholdRule {
    pub high_enabled: bool,
    pub high: Option<f64>,
    pub critical_enabled: bool,
    pub critical: Option<f64>,
    pub duration_secs: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThresholdSettings {
    #[serde(default, deserialize_with = "deserialize_rules")]
    pub rules: BTreeMap<ThresholdKind, ThresholdRule>,
}

fn deserialize_rules<'de, D>(
    deserializer: D,
) -> Result<BTreeMap<ThresholdKind, ThresholdRule>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let Some(raw) = Option::<BTreeMap<String, serde_json::Value>>::deserialize(deserializer)?
    else {
        return Ok(BTreeMap::new());
    };
    let mut rules = BTreeMap::new();
    for (key, value) in raw {
        let Ok(kind) = serde_json::from_value::<ThresholdKind>(serde_json::Value::String(key))
        else {
            continue;
        };
        let Ok(rule) = serde_json::from_value::<ThresholdRule>(value) else {
            continue;
        };
        rules.insert(kind, rule);
    }
    Ok(rules)
}

impl ThresholdSettings {
    pub fn rule(&self, kind: ThresholdKind) -> ThresholdRule {
        self.rules.get(&kind).cloned().unwrap_or_default()
    }

    pub fn rule_mut(&mut self, kind: ThresholdKind) -> &mut ThresholdRule {
        self.rules.entry(kind).or_default()
    }

    fn prune_if_default(&mut self, kind: ThresholdKind) {
        if self
            .rules
            .get(&kind)
            .is_some_and(|rule| *rule == ThresholdRule::default())
        {
            self.rules.remove(&kind);
        }
    }

    pub fn is_high_enabled(&self, kind: ThresholdKind) -> bool {
        if !kind.spec().has_high_toggle {
            true
        } else {
            self.rule(kind).high_enabled
        }
    }

    pub fn is_critical_enabled(&self, kind: ThresholdKind) -> bool {
        self.rule(kind).critical_enabled
    }

    pub fn set_high_enabled(&mut self, kind: ThresholdKind, enabled: bool) {
        if !kind.spec().has_high_toggle {
            return;
        }
        self.rule_mut(kind).high_enabled = enabled;
        self.prune_if_default(kind);
    }

    pub fn set_critical_enabled(&mut self, kind: ThresholdKind, enabled: bool) {
        self.rule_mut(kind).critical_enabled = enabled;
        self.prune_if_default(kind);
    }

    pub fn set_high_value(&mut self, kind: ThresholdKind, value: Option<f64>) {
        let spec = kind.spec();
        self.rule_mut(kind).high = value
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(spec.min_value, spec.max_value));
        self.prune_if_default(kind);
    }

    pub fn set_critical_value(&mut self, kind: ThresholdKind, value: Option<f64>) {
        let spec = kind.spec();
        self.rule_mut(kind).critical = value
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(spec.min_value, spec.max_value));
        self.prune_if_default(kind);
    }

    pub fn duration_secs(&self, kind: ThresholdKind) -> u64 {
        let secs = self.rule(kind).duration_secs;
        if DURATION_OPTIONS.contains(&secs) {
            secs
        } else {
            0
        }
    }

    pub fn set_duration_secs(&mut self, kind: ThresholdKind, secs: u64) {
        self.rule_mut(kind).duration_secs = if DURATION_OPTIONS.contains(&secs) {
            secs
        } else {
            0
        };
        self.prune_if_default(kind);
    }

    pub fn sanitize(&mut self) {
        for (kind, rule) in &mut self.rules {
            let spec = kind.spec();
            let valid = |v: &f64| v.is_finite() && (spec.min_value..=spec.max_value).contains(v);
            rule.high = rule.high.filter(valid);
            rule.critical = rule.critical.filter(valid);
            if !DURATION_OPTIONS.contains(&rule.duration_secs) {
                rule.duration_secs = 0;
            }
            if !spec.has_high_toggle {
                rule.high_enabled = false;
            }
        }
        self.rules
            .retain(|_, rule| *rule != ThresholdRule::default());
    }

    pub fn parse_input(kind: ThresholdKind, text: &str) -> Result<Option<f64>, ()> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let Ok(value) = trimmed.parse::<f64>() else {
            return Err(());
        };
        let spec = kind.spec();
        if value.is_finite() && (spec.min_value..=spec.max_value).contains(&value) {
            Ok(Some(value))
        } else {
            Err(())
        }
    }

    pub fn format_number(value: f64) -> String {
        if !value.is_finite() {
            return String::new();
        }
        let rounded = (value * 100.0).round() / 100.0;
        let clean = if rounded == 0.0 { 0.0 } else { rounded };
        let mut s = format!("{clean:.2}");
        if s.contains('.') {
            while s.ends_with('0') {
                s.pop();
            }
            if s.ends_with('.') {
                s.pop();
            }
        }
        s
    }
}

pub fn auto_disk_high_temp(disk: &Disk) -> f64 {
    if let Some(w) = disk.warning
        && w.is_finite()
        && (20.0..=150.0).contains(&w)
    {
        return w;
    }
    if disk.kind.contains("HDD") {
        55.0
    } else if disk.kind.contains("SSD") || disk.bus == "NVMe" {
        70.0
    } else {
        60.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CurrentValue {
    Text(String),
    Unsupported,
    Unavailable,
}

fn cpu_temperature(sample: &Sample) -> Option<f64> {
    sample
        .hw
        .telemetry
        .sensors
        .iter()
        .find(|(n, _)| n == "Tctl" || n == "Package id 0")
        .or_else(|| sample.hw.telemetry.sensors.first())
        .map(|(_, v)| *v)
        .filter(|v| v.is_finite())
}

fn cpu_frequency_ghz(sample: &Sample) -> Option<f64> {
    let mut sum = 0.0;
    let mut count = 0usize;
    for mhz in sample
        .hw
        .telemetry
        .logical
        .values()
        .filter_map(|t| t.mhz)
        .filter(|v| v.is_finite() && *v >= 0.0)
    {
        sum += mhz;
        count += 1;
    }
    (count > 0).then(|| sum / count as f64 / 1000.0)
}

fn memory_usage_percent(sample: &Sample) -> Option<f64> {
    (sample.capacity > 0).then(|| sample.memory_kib as f64 * 100.0 / sample.capacity as f64)
}

fn max_finite(values: impl Iterator<Item = Option<f64>>) -> Option<f64> {
    values
        .flatten()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .reduce(f64::max)
}

pub fn current_display(
    kind: ThresholdKind,
    sample: &Sample,
    read_prefix: &str,
    write_prefix: &str,
) -> CurrentValue {
    match kind {
        ThresholdKind::CpuUsage => sample
            .cpu
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map_or(CurrentValue::Unavailable, |v| {
                CurrentValue::Text(format!("{v:.0}%"))
            }),
        ThresholdKind::CpuTemperature => {
            if let Some(t) = cpu_temperature(sample) {
                CurrentValue::Text(format!("{t:.0} °C"))
            } else if sample.capacity > 0 {
                CurrentValue::Unsupported
            } else {
                CurrentValue::Unavailable
            }
        }
        ThresholdKind::CpuFrequency => cpu_frequency_ghz(sample)
            .map_or(CurrentValue::Unavailable, |ghz| {
                CurrentValue::Text(format!("{ghz:.2} GHz"))
            }),
        ThresholdKind::CpuPower => {
            if let Some(w) = sample.hw.telemetry.power[0].filter(|v| v.is_finite() && *v >= 0.0) {
                let text = if w < 10.0 {
                    format!("{w:.1} W")
                } else {
                    format!("{w:.0} W")
                };
                CurrentValue::Text(text)
            } else if sample.cpu.is_some() {
                CurrentValue::Unsupported
            } else {
                CurrentValue::Unavailable
            }
        }
        ThresholdKind::MemoryUsage => memory_usage_percent(sample)
            .map_or(CurrentValue::Unavailable, |pct| {
                CurrentValue::Text(format!("{pct:.0}%"))
            }),
        ThresholdKind::GpuUsage => max_finite(sample.hw.gpus.iter().map(|g| g.point.util))
            .map_or(CurrentValue::Unavailable, |v| {
                CurrentValue::Text(format!("{v:.0}%"))
            }),
        ThresholdKind::GpuTemperature => max_finite(sample.hw.gpus.iter().map(|g| g.temperature))
            .map_or(CurrentValue::Unavailable, |v| {
                CurrentValue::Text(format!("{v:.0} °C"))
            }),
        ThresholdKind::GpuVram => max_finite(sample.hw.gpus.iter().map(|g| {
            (g.dedicated_total > 0)
                .then(|| {
                    g.point
                        .dedicated_used
                        .map(|used| used as f64 * 100.0 / g.dedicated_total as f64)
                })
                .flatten()
        }))
        .map_or(CurrentValue::Unavailable, |v| {
            CurrentValue::Text(format!("{v:.0}%"))
        }),
        ThresholdKind::GpuFrequency => max_finite(sample.hw.gpus.iter().map(|g| g.clock_mhz))
            .map_or(CurrentValue::Unavailable, |mhz| {
                CurrentValue::Text(format!("{:.2} GHz", mhz / 1000.0))
            }),
        ThresholdKind::GpuPower => max_finite(sample.hw.gpus.iter().map(|g| g.board_power))
            .map_or(CurrentValue::Unavailable, |w| {
                CurrentValue::Text(format!("{w:.0} W"))
            }),
        ThresholdKind::GpuFan => sample
            .hw
            .gpus
            .iter()
            .filter_map(|g| g.fan_rpm)
            .max()
            .map_or(CurrentValue::Unavailable, |rpm| {
                CurrentValue::Text(format!("{rpm} RPM"))
            }),
        ThresholdKind::DiskRate => {
            let (Some(read), Some(write)) = (
                sample.rates[0].filter(|v| v.is_finite() && *v >= 0.0),
                sample.rates[1].filter(|v| v.is_finite() && *v >= 0.0),
            ) else {
                return CurrentValue::Unavailable;
            };
            let text = if write > read {
                format!("{write_prefix} {}", super_rate(write))
            } else {
                format!("{read_prefix} {}", super_rate(read))
            };
            CurrentValue::Text(text)
        }
        ThresholdKind::DiskActive => sample
            .disk_active
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map_or(CurrentValue::Unavailable, |v| {
                CurrentValue::Text(format!("{v:.0}%"))
            }),
        ThresholdKind::DiskTemperature => max_finite(sample.hw.disks.values().map(|d| d.temp))
            .map_or(CurrentValue::Unavailable, |t| {
                CurrentValue::Text(format!("{t:.0} °C"))
            }),
        ThresholdKind::NetworkRate => {
            let (Some(rx), Some(tx)) = (
                sample.rates[2].filter(|v| v.is_finite() && *v >= 0.0),
                sample.rates[3].filter(|v| v.is_finite() && *v >= 0.0),
            ) else {
                return CurrentValue::Unavailable;
            };
            let text = if tx > rx {
                format!("↑ {}", super_rate(tx))
            } else {
                format!("↓ {}", super_rate(rx))
            };
            CurrentValue::Text(text)
        }
        ThresholdKind::BatteryCharge => sample
            .hw
            .battery
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map_or(CurrentValue::Unavailable, |v| {
                CurrentValue::Text(format!("{v:.0}%"))
            }),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum RateSlot {
    Combined,
    First,
    Second,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct EntryKey {
    metric: Metric,
    slot: RateSlot,
}

#[derive(Clone, Copy, Debug, Default)]
struct BreachState {
    high_since: Option<Instant>,
    critical_since: Option<Instant>,
    severity: Severity,
}

impl BreachState {
    fn update(
        &mut self,
        value: Option<f64>,
        high_limit: Option<f64>,
        crit_limit: Option<f64>,
        comparator: Comparator,
        duration_secs: u64,
        now: Instant,
    ) {
        let Some(v) = value.filter(|v| v.is_finite()) else {
            self.high_since = None;
            self.critical_since = None;
            self.severity = Severity::Normal;
            return;
        };

        let high_hit = high_limit.is_some_and(|lim| comparator.matches(v, lim));
        let crit_hit = crit_limit.is_some_and(|lim| comparator.matches(v, lim));

        if high_hit {
            self.high_since.get_or_insert(now);
        } else {
            self.high_since = None;
        }

        if crit_hit {
            self.critical_since.get_or_insert(now);
        } else {
            self.critical_since = None;
        }

        let dur = Duration::from_secs(duration_secs);
        self.severity = if self
            .critical_since
            .is_some_and(|t| now.saturating_duration_since(t) >= dur)
        {
            Severity::Critical
        } else if self
            .high_since
            .is_some_and(|t| now.saturating_duration_since(t) >= dur)
        {
            Severity::High
        } else {
            Severity::Normal
        };
    }
}

#[derive(Default)]
pub struct ThresholdTracker {
    entries: BTreeMap<EntryKey, BreachState>,
    kind_severities: BTreeMap<ThresholdKind, Severity>,
}

impl ThresholdTracker {
    pub fn update(&mut self, settings: &ThresholdSettings, sample: &Sample, now: Instant) {
        let mut metrics = available(sample);
        let memory_used = Metric {
            kind: "memory.used".into(),
            device: String::new(),
        };
        if !metrics.contains(&memory_used) {
            metrics.push(memory_used);
        }
        // Aggregate disk entries for the Thresholds table when multiple disks are present.
        let agg_disk_rate = Metric {
            kind: "disk.rate".into(),
            device: String::new(),
        };
        if !metrics.contains(&agg_disk_rate) {
            metrics.push(agg_disk_rate);
        }
        let agg_disk_active = Metric {
            kind: "disk.active".into(),
            device: String::new(),
        };
        if !metrics.contains(&agg_disk_active) {
            metrics.push(agg_disk_active);
        }

        let mut seen = BTreeSet::new();

        for metric in metrics {
            let Some(kind) = ThresholdKind::from_metric_kind(&metric.kind) else {
                continue;
            };
            let spec = kind.spec();
            let rule = settings.rule(kind);
            let duration_secs = settings.duration_secs(kind);
            let crit_limit = settings
                .is_critical_enabled(kind)
                .then(|| rule.critical.unwrap_or(spec.default_critical));

            match kind {
                ThresholdKind::DiskRate | ThresholdKind::NetworkRate => {
                    let (first_bps, second_bps) = match kind {
                        ThresholdKind::DiskRate if metric.device.is_empty() => {
                            (sample.rates[0], sample.rates[1])
                        }
                        ThresholdKind::DiskRate => sample
                            .hw
                            .disks
                            .get(&metric.device)
                            .map_or((None, None), |d| (d.point.read, d.point.write)),
                        ThresholdKind::NetworkRate if metric.device.is_empty() => {
                            (sample.rates[2], sample.rates[3])
                        }
                        ThresholdKind::NetworkRate => sample
                            .hw
                            .nics
                            .iter()
                            .find(|n| n.name == metric.device)
                            .map_or((None, None), |n| (n.point.rx, n.point.tx)),
                        _ => (None, None),
                    };

                    let to_mbps =
                        |v: Option<f64>| v.filter(|x| x.is_finite() && *x >= 0.0).map(|x| x / 1e6);
                    let first_mbps = to_mbps(first_bps);
                    let second_mbps = to_mbps(second_bps);
                    let combined_mbps = match (first_mbps, second_mbps) {
                        (Some(a), Some(b)) => Some(a.max(b)),
                        (Some(a), None) | (None, Some(a)) => Some(a),
                        (None, None) => None,
                    };
                    let high_limit = settings
                        .is_high_enabled(kind)
                        .then(|| rule.high.or(spec.default_high))
                        .flatten();

                    for (slot, value) in [
                        (RateSlot::Combined, combined_mbps),
                        (RateSlot::First, first_mbps),
                        (RateSlot::Second, second_mbps),
                    ] {
                        let key = EntryKey {
                            metric: metric.clone(),
                            slot,
                        };
                        self.entries.entry(key.clone()).or_default().update(
                            value,
                            high_limit,
                            crit_limit,
                            spec.comparator,
                            duration_secs,
                            now,
                        );
                        seen.insert(key);
                    }
                }
                _ => {
                    let disk = (kind == ThresholdKind::DiskTemperature)
                        .then(|| sample.hw.disks.get(&metric.device))
                        .flatten();
                    let high_limit = if settings.is_high_enabled(kind) {
                        match kind {
                            ThresholdKind::DiskTemperature => {
                                rule.high.or_else(|| disk.map(auto_disk_high_temp))
                            }
                            _ => rule.high.or(spec.default_high),
                        }
                    } else {
                        None
                    };
                    let value = scalar_value(kind, &metric, sample);
                    let key = EntryKey {
                        metric,
                        slot: RateSlot::Combined,
                    };
                    self.entries.entry(key.clone()).or_default().update(
                        value,
                        high_limit,
                        crit_limit,
                        spec.comparator,
                        duration_secs,
                        now,
                    );
                    seen.insert(key);
                }
            }
        }

        self.entries.retain(|key, _| seen.contains(key));
        self.kind_severities.clear();
        for (key, state) in &self.entries {
            if let Some(kind) = ThresholdKind::from_metric_kind(&key.metric.kind) {
                let entry = self.kind_severities.entry(kind).or_insert(Severity::Normal);
                if state.severity > *entry {
                    *entry = state.severity;
                }
            }
        }
    }

    pub fn metric_severity(&self, metric: &Metric) -> Severity {
        self.entries
            .get(&EntryKey {
                metric: metric.clone(),
                slot: RateSlot::Combined,
            })
            .map_or(Severity::Normal, |state| state.severity)
    }

    pub fn rate_severities(&self, metric: &Metric) -> (Severity, Severity) {
        let first = self
            .entries
            .get(&EntryKey {
                metric: metric.clone(),
                slot: RateSlot::First,
            })
            .map_or(Severity::Normal, |state| state.severity);
        let second = self
            .entries
            .get(&EntryKey {
                metric: metric.clone(),
                slot: RateSlot::Second,
            })
            .map_or(Severity::Normal, |state| state.severity);
        (first, second)
    }

    pub fn kind_severity(&self, kind: ThresholdKind) -> Severity {
        self.kind_severities
            .get(&kind)
            .copied()
            .unwrap_or(Severity::Normal)
    }

    pub fn cpu_usage_severity(&self) -> Severity {
        self.kind_severity(ThresholdKind::CpuUsage)
    }

    fn best_finite_by_severity<'a>(
        &self,
        metric_kind: &str,
        items: impl Iterator<Item = (&'a str, Option<f64>)>,
    ) -> Option<f64> {
        items
            .filter_map(|(device, val)| {
                let v = val.filter(|v| v.is_finite() && *v >= 0.0)?;
                let sev = self.metric_severity(&Metric {
                    kind: metric_kind.into(),
                    device: device.into(),
                });
                Some((sev, v))
            })
            .max_by(|(sev_a, val_a), (sev_b, val_b)| {
                sev_a.cmp(sev_b).then_with(|| val_a.total_cmp(val_b))
            })
            .map(|(_, v)| v)
    }

    pub fn current_display(
        &self,
        kind: ThresholdKind,
        sample: &Sample,
        read_prefix: &str,
        write_prefix: &str,
    ) -> CurrentValue {
        match kind {
            ThresholdKind::DiskTemperature => self
                .best_finite_by_severity(
                    "disk.temperature",
                    sample.hw.disks.iter().map(|(id, d)| (id.as_str(), d.temp)),
                )
                .map_or(CurrentValue::Unavailable, |t| {
                    CurrentValue::Text(format!("{t:.0} °C"))
                }),
            ThresholdKind::GpuUsage => self
                .best_finite_by_severity(
                    "gpu.usage",
                    sample.hw.gpus.iter().map(|g| (g.id.as_str(), g.point.util)),
                )
                .map_or(CurrentValue::Unavailable, |v| {
                    CurrentValue::Text(format!("{v:.0}%"))
                }),
            ThresholdKind::GpuTemperature => self
                .best_finite_by_severity(
                    "gpu.temperature",
                    sample
                        .hw
                        .gpus
                        .iter()
                        .map(|g| (g.id.as_str(), g.temperature)),
                )
                .map_or(CurrentValue::Unavailable, |v| {
                    CurrentValue::Text(format!("{v:.0} °C"))
                }),
            ThresholdKind::GpuVram => self
                .best_finite_by_severity(
                    "gpu.vram",
                    sample.hw.gpus.iter().map(|g| {
                        let pct = (g.dedicated_total > 0)
                            .then(|| {
                                g.point
                                    .dedicated_used
                                    .map(|used| used as f64 * 100.0 / g.dedicated_total as f64)
                            })
                            .flatten();
                        (g.id.as_str(), pct)
                    }),
                )
                .map_or(CurrentValue::Unavailable, |v| {
                    CurrentValue::Text(format!("{v:.0}%"))
                }),
            ThresholdKind::GpuFrequency => self
                .best_finite_by_severity(
                    "gpu.frequency",
                    sample.hw.gpus.iter().map(|g| (g.id.as_str(), g.clock_mhz)),
                )
                .map_or(CurrentValue::Unavailable, |mhz| {
                    CurrentValue::Text(format!("{:.2} GHz", mhz / 1000.0))
                }),
            ThresholdKind::GpuPower => self
                .best_finite_by_severity(
                    "gpu.power",
                    sample
                        .hw
                        .gpus
                        .iter()
                        .map(|g| (g.id.as_str(), g.board_power)),
                )
                .map_or(CurrentValue::Unavailable, |w| {
                    CurrentValue::Text(format!("{w:.0} W"))
                }),
            ThresholdKind::GpuFan => sample
                .hw
                .gpus
                .iter()
                .filter_map(|g| {
                    let rpm = g.fan_rpm?;
                    let sev = self.metric_severity(&Metric {
                        kind: "gpu.fan".into(),
                        device: g.id.clone(),
                    });
                    Some((sev, rpm))
                })
                .max()
                .map_or(CurrentValue::Unavailable, |(_, rpm)| {
                    CurrentValue::Text(format!("{rpm} RPM"))
                }),
            _ => current_display(kind, sample, read_prefix, write_prefix),
        }
    }
}

fn scalar_value(kind: ThresholdKind, metric: &Metric, sample: &Sample) -> Option<f64> {
    let gpu = || sample.hw.gpus.iter().find(|g| g.id == metric.device);
    let disk = || sample.hw.disks.get(&metric.device);
    match kind {
        ThresholdKind::CpuUsage => sample.cpu,
        ThresholdKind::CpuTemperature => cpu_temperature(sample),
        ThresholdKind::CpuFrequency => cpu_frequency_ghz(sample),
        ThresholdKind::CpuPower => sample.hw.telemetry.power[0],
        ThresholdKind::MemoryUsage => memory_usage_percent(sample),
        ThresholdKind::GpuUsage => gpu()?.point.util,
        ThresholdKind::GpuTemperature => gpu()?.temperature,
        ThresholdKind::GpuVram => {
            let g = gpu()?;
            let used = g.point.dedicated_used?;
            (g.dedicated_total > 0).then(|| used as f64 * 100.0 / g.dedicated_total as f64)
        }
        ThresholdKind::GpuFrequency => gpu()?.clock_mhz.map(|mhz| mhz / 1000.0),
        ThresholdKind::GpuPower => gpu()?.board_power,
        ThresholdKind::GpuFan => gpu()?.fan_rpm.map(f64::from),
        ThresholdKind::DiskActive if metric.device.is_empty() => sample.disk_active,
        ThresholdKind::DiskActive => disk()?.point.active,
        ThresholdKind::DiskTemperature => disk()?.temp,
        ThresholdKind::BatteryCharge => sample.hw.battery,
        ThresholdKind::DiskRate | ThresholdKind::NetworkRate => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        components::Settings,
        cpu::Thread,
        disk::Point as DiskPoint,
        gpu::Gpu,
        network::{Adapter, Point as NetPoint},
    };

    fn metric(kind: &str, device: &str) -> Metric {
        Metric {
            kind: kind.into(),
            device: device.into(),
        }
    }

    fn base_sample() -> Sample {
        let mut s = Sample::default();
        s.capacity = 16 * 1024 * 1024;
        s.memory_kib = 8 * 1024 * 1024;
        s.cpu = Some(25.0);
        s
    }

    #[test]
    fn specs_defaults_and_mapping_cover_all_16_kinds() {
        assert_eq!(ALL_KINDS.len(), 16);
        let opt_in = [
            ThresholdKind::CpuFrequency,
            ThresholdKind::CpuPower,
            ThresholdKind::GpuFrequency,
            ThresholdKind::GpuPower,
            ThresholdKind::GpuFan,
            ThresholdKind::DiskRate,
            ThresholdKind::NetworkRate,
        ];
        for kind in ALL_KINDS {
            let spec = kind.spec();
            assert_eq!(spec.has_high_toggle, opt_in.contains(&kind));
            if kind == ThresholdKind::BatteryCharge {
                assert_eq!(spec.comparator, Comparator::AtMost);
            } else {
                assert_eq!(spec.comparator, Comparator::AtLeast);
            }
            if kind == ThresholdKind::DiskTemperature {
                assert_eq!(spec.default_high, None);
            } else {
                assert!(spec.default_high.is_some());
            }
            assert!(spec.min_value < spec.max_value);
        }

        assert_eq!(
            ThresholdKind::from_metric_kind("memory.used"),
            Some(ThresholdKind::MemoryUsage)
        );
        assert_eq!(
            ThresholdKind::from_metric_kind("battery.charge"),
            Some(ThresholdKind::BatteryCharge)
        );
        assert_eq!(ThresholdKind::from_metric_kind("other.uptime"), None);

        // Auto disk temperature priority: SMART warning -> HDD -> SSD/NVMe -> fallback.
        let mut warn_disk = Disk::default();
        warn_disk.warning = Some(68.0);
        warn_disk.kind = "HDD".into();
        assert_eq!(auto_disk_high_temp(&warn_disk), 68.0);

        let mut hdd = Disk::default();
        hdd.kind = "HDD".into();
        assert_eq!(auto_disk_high_temp(&hdd), 55.0);

        let mut nvme = Disk::default();
        nvme.bus = "NVMe".into();
        assert_eq!(auto_disk_high_temp(&nvme), 70.0);

        let mut ssd = Disk::default();
        ssd.kind = "SSD".into();
        assert_eq!(auto_disk_high_temp(&ssd), 70.0);

        let unknown = Disk::default();
        assert_eq!(auto_disk_high_temp(&unknown), 60.0);
    }

    #[test]
    fn parse_input_and_format_number_behave_cleanly() {
        assert_eq!(
            ThresholdSettings::parse_input(ThresholdKind::CpuUsage, ""),
            Ok(None)
        );
        assert_eq!(
            ThresholdSettings::parse_input(ThresholdKind::CpuUsage, "   "),
            Ok(None)
        );
        assert_eq!(
            ThresholdSettings::parse_input(ThresholdKind::CpuUsage, "80"),
            Ok(Some(80.0))
        );
        assert_eq!(
            ThresholdSettings::parse_input(ThresholdKind::CpuFrequency, "4.5"),
            Ok(Some(4.5))
        );
        assert_eq!(
            ThresholdSettings::parse_input(ThresholdKind::CpuUsage, "-1"),
            Err(())
        );
        assert_eq!(
            ThresholdSettings::parse_input(ThresholdKind::CpuUsage, "101"),
            Err(())
        );
        assert_eq!(
            ThresholdSettings::parse_input(ThresholdKind::CpuFrequency, "0"),
            Err(())
        );
        assert_eq!(
            ThresholdSettings::parse_input(ThresholdKind::CpuUsage, "abc"),
            Err(())
        );
        assert_eq!(
            ThresholdSettings::parse_input(ThresholdKind::CpuUsage, "NaN"),
            Err(())
        );

        assert_eq!(ThresholdSettings::format_number(80.0), "80");
        assert_eq!(ThresholdSettings::format_number(4.5), "4.5");
        assert_eq!(ThresholdSettings::format_number(2.25), "2.25");
        assert_eq!(ThresholdSettings::format_number(2500.0), "2500");
        assert_eq!(ThresholdSettings::format_number(-0.0), "0");
    }

    #[test]
    fn settings_serde_backcompat_and_sanitize() {
        // Old components.json without `thresholds` deserializes cleanly.
        let legacy: Settings = serde_json::from_str(r#"{"tray":true}"#).unwrap();
        assert!(legacy.thresholds.rules.is_empty());
        assert!(legacy.thresholds.is_high_enabled(ThresholdKind::CpuUsage));
        assert!(!legacy.thresholds.is_high_enabled(ThresholdKind::DiskRate));
        assert!(
            !legacy
                .thresholds
                .is_critical_enabled(ThresholdKind::CpuUsage)
        );

        let mut cfg = ThresholdSettings::default();
        cfg.set_high_enabled(ThresholdKind::CpuUsage, false); // no-op for always-on
        assert!(cfg.is_high_enabled(ThresholdKind::CpuUsage));
        cfg.set_high_enabled(ThresholdKind::DiskRate, true);
        assert!(cfg.is_high_enabled(ThresholdKind::DiskRate));
        cfg.set_critical_enabled(ThresholdKind::CpuUsage, true);
        cfg.set_high_value(ThresholdKind::CpuUsage, Some(75.0));
        cfg.set_critical_value(ThresholdKind::CpuUsage, Some(92.0));
        cfg.set_duration_secs(ThresholdKind::CpuUsage, 10);

        let json = serde_json::to_string(&cfg).unwrap();
        let restored: ThresholdSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, cfg);

        // Sanitize drops out-of-range / NaN values and invalid durations.
        let mut dirty = ThresholdSettings::default();
        dirty.rules.insert(
            ThresholdKind::CpuUsage,
            ThresholdRule {
                high_enabled: true,
                high: Some(150.0),
                critical_enabled: true,
                critical: Some(f64::NAN),
                duration_secs: 42,
            },
        );
        dirty.sanitize();
        let clean = dirty.rule(ThresholdKind::CpuUsage);
        assert_eq!(clean.high, None);
        assert_eq!(clean.critical, None);
        assert_eq!(dirty.duration_secs(ThresholdKind::CpuUsage), 0);
        assert!(!clean.high_enabled);
        assert!(dirty.is_high_enabled(ThresholdKind::CpuUsage));
    }

    #[test]
    fn tracker_duration_escalation_downgrade_and_recovery() {
        let mut settings = ThresholdSettings::default();
        settings.set_critical_enabled(ThresholdKind::CpuUsage, true);
        settings.set_duration_secs(ThresholdKind::CpuUsage, 5);

        let mut tracker = ThresholdTracker::default();
        let t0 = Instant::now();
        let mut sample = base_sample();

        // Immediate breach when duration_secs = 0.
        settings.set_duration_secs(ThresholdKind::CpuUsage, 0);
        sample.cpu = Some(85.0);
        tracker.update(&settings, &sample, t0);
        assert_eq!(tracker.cpu_usage_severity(), Severity::High);

        // Sustained 5s duration waits before firing.
        settings.set_duration_secs(ThresholdKind::CpuUsage, 5);
        sample.cpu = Some(50.0);
        tracker.update(&settings, &sample, t0);
        assert_eq!(tracker.cpu_usage_severity(), Severity::Normal);

        sample.cpu = Some(82.0);
        tracker.update(&settings, &sample, t0 + Duration::from_secs(1));
        assert_eq!(tracker.cpu_usage_severity(), Severity::Normal);
        tracker.update(&settings, &sample, t0 + Duration::from_secs(5));
        assert_eq!(tracker.cpu_usage_severity(), Severity::Normal);
        tracker.update(&settings, &sample, t0 + Duration::from_secs(6));
        assert_eq!(tracker.cpu_usage_severity(), Severity::High);

        // Escalate from High to Critical; high_since is preserved while critical_since starts at t+7s.
        sample.cpu = Some(97.0);
        tracker.update(&settings, &sample, t0 + Duration::from_secs(7));
        assert_eq!(tracker.cpu_usage_severity(), Severity::High);
        tracker.update(&settings, &sample, t0 + Duration::from_secs(12));
        assert_eq!(tracker.cpu_usage_severity(), Severity::Critical);

        // Downgrade from Critical back to High (NOT Normal!) when dropping to 85%.
        sample.cpu = Some(85.0);
        tracker.update(&settings, &sample, t0 + Duration::from_secs(13));
        assert_eq!(tracker.cpu_usage_severity(), Severity::High);

        // Recovery to Normal when dropping below High.
        sample.cpu = Some(40.0);
        tracker.update(&settings, &sample, t0 + Duration::from_secs(14));
        assert_eq!(tracker.cpu_usage_severity(), Severity::Normal);
    }

    #[test]
    fn tracker_battery_disk_temp_rates_memory_and_prune() {
        let mut settings = ThresholdSettings::default();
        settings.set_critical_enabled(ThresholdKind::BatteryCharge, true);
        settings.set_high_enabled(ThresholdKind::DiskRate, true);
        settings.set_critical_enabled(ThresholdKind::DiskRate, true);
        settings.set_high_enabled(ThresholdKind::NetworkRate, true);
        settings.set_critical_enabled(ThresholdKind::NetworkRate, true);

        let mut sample = base_sample();
        // Memory: 85% -> both memory.usage and memory.used share MemoryUsage High (80%).
        sample.memory_kib = (sample.capacity as f64 * 0.85) as u64;

        // Battery: <= 20% High, <= 10% Critical.
        sample.hw.battery = Some(15.0);

        // Disks: warning override (65) vs SSD auto (70).
        let mut sda = Disk::default();
        sda.kind = "HDD".into();
        sda.warning = Some(65.0);
        sda.temp = Some(66.0);
        sda.point = DiskPoint {
            read: Some(60_000_000.0),   // 60 MB/s -> High (>= 50)
            write: Some(250_000_000.0), // 250 MB/s -> Critical (>= 200)
            active: Some(30.0),
            ..Default::default()
        };
        sample.hw.disks.insert("sda".into(), sda);

        let mut nvme = Disk::default();
        nvme.bus = "NVMe".into();
        nvme.temp = Some(66.0); // below 70.0 NVMe threshold -> Normal
        nvme.point = DiskPoint {
            read: Some(10_000_000.0),
            write: Some(10_000_000.0),
            active: Some(10.0),
            ..Default::default()
        };
        sample.hw.disks.insert("nvme0n1".into(), nvme);

        sample.rates = [
            Some(70_000_000.0),
            Some(260_000_000.0),
            Some(6_000_000.0),  // rx 6 MB/s -> High (>= 5)
            Some(25_000_000.0), // tx 25 MB/s -> Critical (>= 20)
        ];
        let mut eth0 = Adapter::default();
        eth0.name = "eth0".into();
        eth0.point = NetPoint {
            rx: Some(6_000_000.0),
            tx: Some(1_000_000.0),
        };
        sample.hw.nics.push(eth0);

        let mut tracker = ThresholdTracker::default();
        let now = Instant::now();
        tracker.update(&settings, &sample, now);

        assert_eq!(
            tracker.metric_severity(&metric("memory.usage", "")),
            Severity::High
        );
        assert_eq!(
            tracker.metric_severity(&metric("memory.used", "")),
            Severity::High
        );
        assert_eq!(
            tracker.kind_severity(ThresholdKind::BatteryCharge),
            Severity::High
        );

        // Battery drops to 10% -> Critical.
        sample.hw.battery = Some(10.0);
        tracker.update(&settings, &sample, now + Duration::from_secs(1));
        assert_eq!(
            tracker.kind_severity(ThresholdKind::BatteryCharge),
            Severity::Critical
        );

        // Disk temperatures: sda breached (66 >= 65), nvme0n1 stayed Normal (66 < 70).
        assert_eq!(
            tracker.metric_severity(&metric("disk.temperature", "sda")),
            Severity::High
        );
        assert_eq!(
            tracker.metric_severity(&metric("disk.temperature", "nvme0n1")),
            Severity::Normal
        );
        assert_eq!(
            tracker.kind_severity(ThresholdKind::DiskTemperature),
            Severity::High
        );

        // Split rate directions.
        assert_eq!(
            tracker.rate_severities(&metric("disk.rate", "sda")),
            (Severity::High, Severity::Critical)
        );
        assert_eq!(
            tracker.metric_severity(&metric("disk.rate", "sda")),
            Severity::Critical
        );
        assert_eq!(
            tracker.rate_severities(&metric("network.rate", "")),
            (Severity::High, Severity::Critical)
        );
        assert_eq!(
            tracker.rate_severities(&metric("network.rate", "eth0")),
            (Severity::High, Severity::Normal)
        );

        // Unplugging sda prunes its state and updates aggregate severity.
        sample.hw.disks.remove("sda");
        sample.rates[0] = Some(10_000_000.0);
        sample.rates[1] = Some(10_000_000.0);
        tracker.update(&settings, &sample, now + Duration::from_secs(2));
        assert_eq!(
            tracker.metric_severity(&metric("disk.temperature", "sda")),
            Severity::Normal
        );
        assert_eq!(
            tracker.kind_severity(ThresholdKind::DiskTemperature),
            Severity::Normal
        );
        assert_eq!(
            tracker.kind_severity(ThresholdKind::DiskRate),
            Severity::Normal
        );
    }

    #[test]
    fn current_display_formats_all_variants() {
        let mut s = base_sample();
        s.hw.telemetry.sensors.push(("Tctl".into(), 58.2));
        s.hw.telemetry.logical.insert(
            0,
            Thread {
                mhz: Some(4200.0),
                ..Default::default()
            },
        );
        s.hw.telemetry.power[0] = Some(8.4);
        let mut gpu = Gpu::default();
        gpu.id = "gpu0".into();
        gpu.point = crate::gpu::Point {
            util: Some(42.0),
            dedicated_used: Some(4 * 1024 * 1024 * 1024),
            ..Default::default()
        };
        gpu.dedicated_total = 8 * 1024 * 1024 * 1024;
        gpu.temperature = Some(61.0);
        gpu.clock_mhz = Some(1800.0);
        gpu.board_power = Some(120.0);
        gpu.fan_rpm = Some(1650);
        s.hw.gpus.push(gpu);
        s.rates = [
            Some(1_500_000.0),
            Some(2_500_000.0),
            Some(500_000.0),
            Some(200_000.0),
        ];
        s.disk_active = Some(12.0);
        let mut disk = Disk::default();
        disk.temp = Some(44.0);
        s.hw.disks.insert("nvme0n1".into(), disk);
        s.hw.battery = Some(87.0);

        assert_eq!(
            current_display(ThresholdKind::CpuUsage, &s, "R", "W"),
            CurrentValue::Text("25%".into())
        );
        assert_eq!(
            current_display(ThresholdKind::CpuTemperature, &s, "R", "W"),
            CurrentValue::Text("58 °C".into())
        );
        assert_eq!(
            current_display(ThresholdKind::CpuFrequency, &s, "R", "W"),
            CurrentValue::Text("4.20 GHz".into())
        );
        assert_eq!(
            current_display(ThresholdKind::CpuPower, &s, "R", "W"),
            CurrentValue::Text("8.4 W".into())
        );
        assert_eq!(
            current_display(ThresholdKind::MemoryUsage, &s, "R", "W"),
            CurrentValue::Text("50%".into())
        );
        assert_eq!(
            current_display(ThresholdKind::GpuUsage, &s, "R", "W"),
            CurrentValue::Text("42%".into())
        );
        assert_eq!(
            current_display(ThresholdKind::GpuTemperature, &s, "R", "W"),
            CurrentValue::Text("61 °C".into())
        );
        assert_eq!(
            current_display(ThresholdKind::GpuVram, &s, "R", "W"),
            CurrentValue::Text("50%".into())
        );
        assert_eq!(
            current_display(ThresholdKind::GpuFrequency, &s, "R", "W"),
            CurrentValue::Text("1.80 GHz".into())
        );
        assert_eq!(
            current_display(ThresholdKind::GpuPower, &s, "R", "W"),
            CurrentValue::Text("120 W".into())
        );
        assert_eq!(
            current_display(ThresholdKind::GpuFan, &s, "R", "W"),
            CurrentValue::Text("1650 RPM".into())
        );
        assert_eq!(
            current_display(ThresholdKind::DiskRate, &s, "R", "W"),
            CurrentValue::Text("W 2.5 MB/s".into())
        );
        assert_eq!(
            current_display(ThresholdKind::DiskActive, &s, "R", "W"),
            CurrentValue::Text("12%".into())
        );
        assert_eq!(
            current_display(ThresholdKind::DiskTemperature, &s, "R", "W"),
            CurrentValue::Text("44 °C".into())
        );
        assert_eq!(
            current_display(ThresholdKind::NetworkRate, &s, "R", "W"),
            CurrentValue::Text("↓ 500 KB/s".into())
        );
        assert_eq!(
            current_display(ThresholdKind::BatteryCharge, &s, "R", "W"),
            CurrentValue::Text("87%".into())
        );

        let mut no_sensors = Sample::default();
        no_sensors.capacity = 1024;
        assert_eq!(
            current_display(ThresholdKind::CpuTemperature, &no_sensors, "R", "W"),
            CurrentValue::Unsupported
        );
        // First non-differential sample (cpu == None) must show Unavailable instead of Unsupported.
        assert_eq!(
            current_display(ThresholdKind::CpuPower, &no_sensors, "R", "W"),
            CurrentValue::Unavailable
        );
        no_sensors.cpu = Some(12.0);
        assert_eq!(
            current_display(ThresholdKind::CpuPower, &no_sensors, "R", "W"),
            CurrentValue::Unsupported
        );
        assert_eq!(
            current_display(ThresholdKind::CpuTemperature, &Sample::default(), "R", "W"),
            CurrentValue::Unavailable
        );
    }

    #[test]
    fn settings_deserialize_skips_unknown_and_malformed_rules() {
        let json = r#"{
            "tray": false,
            "thresholds": {
                "rules": {
                    "future.metric": {"high": 50},
                    "memory.usage": {"high": "bad_value"},
                    "cpu.usage": {"high": 75}
                }
            }
        }"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert!(!settings.tray);
        assert_eq!(settings.thresholds.rules.len(), 1);
        assert_eq!(
            settings.thresholds.rule(ThresholdKind::CpuUsage).high,
            Some(75.0)
        );
    }

    #[test]
    fn settings_prunes_default_rules_after_mutations_and_sanitize() {
        let mut cfg = ThresholdSettings::default();
        cfg.set_high_enabled(ThresholdKind::DiskRate, true);
        assert_eq!(cfg.rules.len(), 1);
        cfg.set_high_enabled(ThresholdKind::DiskRate, false);
        assert!(cfg.rules.is_empty());

        cfg.set_critical_enabled(ThresholdKind::CpuUsage, true);
        cfg.set_critical_value(ThresholdKind::CpuUsage, Some(90.0));
        cfg.set_high_value(ThresholdKind::CpuUsage, Some(70.0));
        cfg.set_duration_secs(ThresholdKind::CpuUsage, 10);
        assert_eq!(cfg.rules.len(), 1);
        cfg.set_critical_enabled(ThresholdKind::CpuUsage, false);
        cfg.set_critical_value(ThresholdKind::CpuUsage, None);
        cfg.set_high_value(ThresholdKind::CpuUsage, None);
        cfg.set_duration_secs(ThresholdKind::CpuUsage, 0);
        assert!(cfg.rules.is_empty());

        cfg.rules.insert(
            ThresholdKind::CpuUsage,
            ThresholdRule {
                high_enabled: true,
                high: Some(150.0),
                critical_enabled: false,
                critical: Some(f64::NAN),
                duration_secs: 42,
            },
        );
        cfg.sanitize();
        assert!(cfg.rules.is_empty());
    }

    #[test]
    fn tracker_current_display_prefers_highest_severity_device() {
        let settings = ThresholdSettings::default();
        let mut sample = base_sample();

        let mut sda = Disk::default();
        sda.kind = "HDD".into(); // auto high = 55 °C
        sda.temp = Some(58.0); // High
        sample.hw.disks.insert("sda".into(), sda);

        let mut nvme = Disk::default();
        nvme.bus = "NVMe".into(); // auto high = 70 °C
        nvme.temp = Some(64.0); // Normal (higher value than sda, but lower severity)
        sample.hw.disks.insert("nvme0n1".into(), nvme);

        let mut tracker = ThresholdTracker::default();
        tracker.update(&settings, &sample, Instant::now());

        assert_eq!(
            tracker.kind_severity(ThresholdKind::DiskTemperature),
            Severity::High
        );
        assert_eq!(
            tracker.current_display(ThresholdKind::DiskTemperature, &sample, "R", "W"),
            CurrentValue::Text("58 °C".into())
        );
    }

    #[test]
    fn tracker_combined_rate_handles_single_direction_counter_wrap() {
        let mut settings = ThresholdSettings::default();
        settings.set_high_enabled(ThresholdKind::NetworkRate, true);

        let mut sample = base_sample();
        // rx unavailable (None due to counter wrap), tx = 8 MB/s (>= 5 MB/s High).
        sample.rates = [None, None, None, Some(8_000_000.0)];

        let mut tracker = ThresholdTracker::default();
        tracker.update(&settings, &sample, Instant::now());

        assert_eq!(
            tracker.rate_severities(&metric("network.rate", "")),
            (Severity::Normal, Severity::High)
        );
        assert_eq!(
            tracker.metric_severity(&metric("network.rate", "")),
            Severity::High
        );
        assert_eq!(
            tracker.kind_severity(ThresholdKind::NetworkRate),
            Severity::High
        );
    }
}
