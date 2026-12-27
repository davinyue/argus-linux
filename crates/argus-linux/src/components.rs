use crate::sample::Sample;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};

pub fn tr(key: &str) -> &'static str {
    crate::i18n::components_tr(key)
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Metric {
    pub kind: String,
    pub device: String,
}

impl Metric {
    fn new(kind: &str, device: &str) -> Self {
        Self {
            kind: kind.into(),
            device: device.into(),
        }
    }

    pub fn group(&self) -> &str {
        self.kind.split('.').next().unwrap_or("")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    #[default]
    Panel,
    Bar,
}

/// Visual styles for the floating desktop monitor window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    /// Seamless 2-column hairline matrix with full-bleed background sparklines.
    #[default]
    SparkGrid,
    /// Ultra-slim single-column edge strip with full-row translucent level fill.
    FillStrip,
    /// Compact single-column instrument strip with fine segmented micro-ticks.
    MicroMeter,
}

fn deserialize_style_or_default<'de, D>(deserializer: D) -> Result<Style, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::String(_) => serde_json::from_value(value).unwrap_or_default(),
        _ => Style::default(),
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reopen {
    #[default]
    Current,
    Processes,
    Performance,
    Components,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskStyle {
    #[default]
    Label,
    DoubleCurve,
    Curve,
    Capsule,
    Large,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskColor {
    Mono,
    #[default]
    Color,
    Custom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskFormat {
    #[default]
    Standard,
    Compact,
    Smooth,
    Custom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskPlacement {
    #[default]
    Tray,
    Start,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskEdge {
    #[default]
    Auto,
    Bottom,
    Top,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskAppearance {
    #[default]
    Auto,
    Light,
    Dark,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskbarSettings {
    pub enabled: bool,
    pub selected: BTreeSet<Metric>,
    pub order: Vec<Metric>,
    pub labels: Vec<(Metric, String)>,
    pub short_labels: bool,
    pub style: TaskStyle,
    pub label_color: TaskColor,
    pub value_color: TaskColor,
    pub colors: BTreeMap<String, u32>,
    pub value_colors: BTreeMap<String, u32>,
    pub appearance: TaskAppearance,
    pub format: TaskFormat,
    pub decimals: u8,
    pub smoothing: u8,
    pub compact_units: bool,
    pub font_size: u8,
    pub font_family: String,
    pub bold: bool,
    pub opacity: u8,
    pub placement: TaskPlacement,
    pub edge: TaskEdge,
    pub offset: i16,
    pub display: String,
}

impl Default for TaskbarSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            selected: ["cpu.usage", "memory.usage"]
                .into_iter()
                .map(|k| Metric::new(k, ""))
                .collect(),
            order: Vec::new(),
            labels: Vec::new(),
            short_labels: false,
            style: TaskStyle::Label,
            label_color: TaskColor::Color,
            value_color: TaskColor::Mono,
            colors: BTreeMap::new(),
            value_colors: BTreeMap::new(),
            appearance: TaskAppearance::Auto,
            format: TaskFormat::Standard,
            decimals: 0,
            smoothing: 1,
            compact_units: false,
            font_size: 13,
            font_family: String::new(),
            bold: false,
            opacity: 100,
            placement: TaskPlacement::Tray,
            edge: TaskEdge::Auto,
            offset: 0,
            display: String::new(),
        }
    }
}

impl TaskbarSettings {
    pub fn ordered(&self, available: &[Metric]) -> Vec<Metric> {
        Settings {
            order: self.order.clone(),
            ..Settings::default()
        }
        .ordered(available)
    }

    pub fn move_metric(&mut self, available: &[Metric], from: &Metric, to: &Metric, group: bool) {
        let mut settings = Settings {
            order: self.order.clone(),
            ..Settings::default()
        };
        settings.move_metric(available, from, to, group);
        self.order = settings.order;
    }

    pub fn label<'a>(&'a self, metric: &Metric) -> Option<&'a str> {
        self.labels
            .iter()
            .find(|(m, _)| m == metric)
            .map(|(_, s)| s.as_str())
    }

    pub fn set_label(&mut self, metric: Metric, label: String) {
        self.labels.retain(|(m, _)| *m != metric);
        let label = label.trim().chars().take(24).collect::<String>();
        if !label.is_empty() {
            self.labels.push((metric, label));
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub initialized_devices: bool,
    pub tray: bool,
    pub keep_running: bool,
    pub reopen: Reopen,
    pub background_seconds: u64,
    pub desktop: bool,
    pub layout: Layout,
    #[serde(default, deserialize_with = "deserialize_style_or_default")]
    pub style: Style,
    pub custom_colors: bool,
    pub auto_snap: bool,
    pub topmost: bool,
    pub locked: bool,
    pub click_through: bool,
    pub opacity: u8,
    pub position: [i32; 2],
    pub selected: BTreeSet<Metric>,
    pub order: Vec<Metric>,
    pub colors: BTreeMap<String, u32>,
    pub taskbar: TaskbarSettings,
    pub thresholds: crate::thresholds::ThresholdSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            initialized_devices: false,
            tray: true,
            keep_running: true,
            reopen: Reopen::Current,
            background_seconds: 5,
            desktop: false,
            layout: Layout::Panel,
            style: Style::SparkGrid,
            custom_colors: false,
            auto_snap: false,
            topmost: true,
            locked: false,
            click_through: false,
            opacity: 100,
            position: [24, 48],
            selected: ["cpu.usage", "memory.usage", "network.rate"]
                .into_iter()
                .map(|k| Metric::new(k, ""))
                .collect(),
            order: Vec::new(),
            colors: BTreeMap::new(),
            taskbar: TaskbarSettings::default(),
            thresholds: crate::thresholds::ThresholdSettings::default(),
        }
    }
}

impl Settings {
    fn path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("argus-linux/components.json"))
    }

    pub fn load() -> Self {
        let Some(data) = Self::path().and_then(|p| fs::read(p).ok()) else {
            return Self::default();
        };
        let mut settings: Self = serde_json::from_slice(&data).unwrap_or_default();
        settings.opacity = settings.opacity.clamp(30, 100);
        settings.taskbar.opacity = settings.taskbar.opacity.clamp(30, 100);
        settings.taskbar.font_size = settings.taskbar.font_size.clamp(10, 24);
        settings.taskbar.decimals = settings.taskbar.decimals.min(2);
        settings.taskbar.smoothing = settings.taskbar.smoothing.clamp(1, 10);
        settings.taskbar.offset = settings.taskbar.offset.clamp(-1200, 2400);
        if ![3, 5, 10, 30, 60].contains(&settings.background_seconds) {
            settings.background_seconds = 5;
        }
        settings.thresholds.sanitize();
        settings
    }

    pub fn save(&self) -> std::io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let path =
            Self::path().ok_or_else(|| std::io::Error::other("No configuration directory"))?;
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let tmp = dir.join(format!(".components-{}-{nonce}.tmp", std::process::id()));
        let data = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        let result = (|| {
            file.write_all(&data)?;
            file.sync_all()?;
            fs::rename(&tmp, &path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }

    pub fn initialize_devices(&mut self, sample: &Sample) {
        if self.initialized_devices || sample.capacity == 0 {
            return;
        }
        self.initialized_devices = true;
        if let Some(gpu) = sample.hw.gpus.first() {
            self.selected.insert(Metric::new("gpu.usage", &gpu.id));
        }
        if let Some(id) = sample.hw.disks.keys().next() {
            self.selected.insert(Metric::new("disk.rate", id));
        }
    }

    pub fn ordered(&self, available: &[Metric]) -> Vec<Metric> {
        let mut result = Vec::new();
        for m in self.order.iter().chain(available) {
            if available.contains(m) && !result.contains(m) {
                result.push(m.clone());
            }
        }
        result
    }

    pub fn move_metric(
        &mut self,
        available: &[Metric],
        from: &Metric,
        to: &Metric,
        whole_group: bool,
    ) {
        if from == to {
            return;
        }
        let mut order = self.ordered(available);
        if !order.contains(from) || !order.contains(to) {
            return;
        }
        let same_group = |a: &Metric, b: &Metric| a.group() == b.group() && a.device == b.device;
        let forward = order.iter().position(|m| m == from) < order.iter().position(|m| m == to);
        let moving: Vec<_> = order
            .iter()
            .filter(|m| {
                if whole_group {
                    same_group(m, from)
                } else {
                    *m == from
                }
            })
            .cloned()
            .collect();
        if moving.contains(to) {
            return;
        }
        order.retain(|m| !moving.contains(m));
        let targets: Vec<_> = order
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                if whole_group {
                    same_group(m, to)
                } else {
                    *m == to
                }
            })
            .map(|(i, _)| i)
            .collect();
        let Some(index) = (if forward {
            targets.last().map(|i| i + 1)
        } else {
            targets.first().copied()
        }) else {
            return;
        };
        order.splice(index..index, moving);
        let absent: Vec<_> = self
            .order
            .iter()
            .filter(|m| !available.contains(m))
            .cloned()
            .collect();
        order.extend(absent);
        self.order = order;
    }
}

pub struct Group {
    pub name: String,
    pub detail: String,
    pub metrics: Vec<Metric>,
}

pub fn groups(s: &Sample) -> Vec<Group> {
    let make = |group: &str, device: &str, name: String, detail: String, kinds: &[&str]| Group {
        name,
        detail,
        metrics: kinds
            .iter()
            .map(|k| Metric::new(&format!("{group}.{k}"), device))
            .collect(),
    };
    let mut groups = vec![
        make(
            "cpu",
            "",
            "CPU".into(),
            s.hw.cpu.clone(),
            &["usage", "temperature", "frequency", "power"],
        ),
        make(
            "memory",
            "",
            tr("memory").into(),
            crate::units::format_kib_gb(s.capacity),
            &["usage", "used"],
        ),
    ];
    for g in &s.hw.gpus {
        groups.push(make(
            "gpu",
            &g.id,
            "GPU".into(),
            g.name.clone(),
            &["usage", "temperature", "vram", "frequency", "power", "fan"],
        ));
    }
    for (id, d) in &s.hw.disks {
        groups.push(make(
            "disk",
            id,
            tr("disk").into(),
            format!("{} · {}", d.model, id),
            &["rate", "active", "temperature"],
        ));
    }
    groups.push(make(
        "network",
        "",
        tr("allNetwork").into(),
        tr("networkHelp").into(),
        &["rate"],
    ));
    for n in &s.hw.nics {
        groups.push(make(
            "network",
            &n.name,
            n.name.clone(),
            n.model.clone(),
            &["rate"],
        ));
    }
    if s.hw.battery.is_some() {
        groups.push(make(
            "battery",
            "",
            tr("battery").into(),
            String::new(),
            &["charge"],
        ));
    }
    groups.push(make(
        "other",
        "",
        tr("other").into(),
        String::new(),
        &["uptime"],
    ));
    groups
}

pub fn available(s: &Sample) -> Vec<Metric> {
    groups(s).into_iter().flat_map(|g| g.metrics).collect()
}

#[derive(Clone, Debug)]
pub struct Reading {
    pub value: f64,
    pub text: String,
    pub fraction: Option<f64>,
    pub rates: Option<(f64, f64)>,
}

fn numeric_decimals(
    value: Option<f64>,
    decimals: usize,
    suffix: &str,
    percent: bool,
) -> Option<Reading> {
    let value = value.filter(|v| v.is_finite() && *v >= 0.)?;
    Some(Reading {
        value,
        text: format!("{value:.decimals$}{suffix}"),
        fraction: percent.then_some((value / 100.).clamp(0., 1.)),
        rates: None,
    })
}

fn numeric(value: Option<f64>, suffix: &str, percent: bool) -> Option<Reading> {
    numeric_decimals(value, 0, suffix, percent)
}

pub fn metric_label(m: &Metric) -> &'static str {
    let key = match m.kind.as_str() {
        "cpu.usage" | "gpu.usage" => "usage",
        "memory.usage" => "memoryUsage",
        "memory.used" => "used",
        "cpu.temperature" | "gpu.temperature" | "disk.temperature" => "temperature",
        "cpu.frequency" | "gpu.frequency" => "frequency",
        "cpu.power" | "gpu.power" => "power",
        "gpu.vram" => "vram",
        "gpu.fan" => "fan",
        "disk.rate" => "diskRate",
        "disk.active" => "active",
        "network.rate" => "networkRate",
        "battery.charge" => "charge",
        "other.uptime" => "uptime",
        _ => return "—",
    };
    tr(key)
}

pub fn reading(m: &Metric, s: &Sample) -> Option<Reading> {
    let gpu = || s.hw.gpus.iter().find(|g| g.id == m.device);
    let disk = || s.hw.disks.get(&m.device);
    let rate_pair =
        |a: Option<f64>, b: Option<f64>, first: &str, second: &str, is_network: bool| {
            let a = a.filter(|v| v.is_finite() && *v >= 0.)?;
            let b = b.filter(|v| v.is_finite() && *v >= 0.)?;
            let fmt = |v| {
                if is_network {
                    crate::units::format_network_rate(v)
                } else {
                    crate::units::format_byte_rate(v)
                }
            };
            Some(Reading {
                value: a + b,
                text: format!("{first} {}  {second} {}", fmt(a), fmt(b)),
                fraction: None,
                rates: Some((a, b)),
            })
        };
    match m.kind.as_str() {
        "cpu.usage" => numeric(s.cpu, "%", true),
        "cpu.temperature" => numeric(
            s.hw.telemetry
                .sensors
                .iter()
                .find(|(n, _)| n == "Tctl" || n == "Package id 0")
                .or_else(|| s.hw.telemetry.sensors.first())
                .map(|(_, v)| *v),
            " °C",
            false,
        ),
        "cpu.frequency" => {
            let values: Vec<_> =
                s.hw.telemetry
                    .logical
                    .values()
                    .filter_map(|t| t.mhz)
                    .collect();
            numeric(
                (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64),
                " MHz",
                false,
            )
        }
        "cpu.power" => numeric(s.hw.telemetry.power[0], " W", false),
        "memory.usage" => numeric(
            (s.capacity > 0).then(|| s.memory_kib as f64 * 100. / s.capacity as f64),
            "%",
            true,
        ),
        "memory.used" => {
            let style = crate::units::byte_unit();
            let gb_suffix = format!(" {}", style.gb_symbol());
            let base = style.base();
            let div = base * base * base;
            numeric_decimals(
                (s.capacity > 0).then(|| (s.memory_kib as f64 * 1024.0) / div),
                1,
                &gb_suffix,
                false,
            )
        }
        "gpu.usage" => numeric(gpu()?.point.util, "%", true),
        "gpu.temperature" => numeric(gpu()?.temperature, " °C", false),
        "gpu.frequency" => numeric(gpu()?.clock_mhz, " MHz", false),
        "gpu.power" => numeric(gpu()?.board_power, " W", false),
        "gpu.fan" => numeric(gpu()?.fan_rpm.map(f64::from), " RPM", false),
        "gpu.vram" => {
            let g = gpu()?;
            let used = g.point.dedicated_used?;
            let style = crate::units::byte_unit();
            let gb_suffix = format!(" {}", style.gb_symbol());
            let base = style.base();
            let div = base * base * base;
            let mut r = numeric_decimals(Some(used as f64 / div), 1, &gb_suffix, false)?;
            r.fraction = (g.dedicated_total > 0)
                .then(|| (used as f64 / g.dedicated_total as f64).clamp(0., 1.));
            Some(r)
        }
        "disk.rate" => {
            let p = disk()?.point;
            rate_pair(p.read, p.write, "R", "W", false)
        }
        "disk.active" => numeric(disk()?.point.active, "%", true),
        "disk.temperature" => numeric(disk()?.temp, " °C", false),
        "network.rate" if m.device.is_empty() => rate_pair(s.rates[2], s.rates[3], "↓", "↑", true),
        "network.rate" => {
            let p = s.hw.nics.iter().find(|n| n.name == m.device)?.point;
            rate_pair(p.rx, p.tx, "↓", "↑", true)
        }
        "battery.charge" => numeric(s.hw.battery, "%", true),
        "other.uptime" => Some(Reading {
            value: 0.,
            text: s.hw.uptime.clone(),
            fraction: None,
            rates: None,
        }),
        _ => None,
    }
}

pub fn super_rate(v: f64) -> String {
    if !v.is_finite() || v < 0. {
        return "0 KB/s".into();
    }
    if v >= 1_000_000_000. {
        format!("{:.2} GB/s", v / 1e9)
    } else if v >= 1_000_000. {
        format!("{:.1} MB/s", v / 1e6)
    } else {
        format!("{:.0} KB/s", v / 1000.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reorder_preserves_unknown_and_group_members() {
        let a = Metric::new("cpu.usage", "");
        let b = Metric::new("cpu.power", "");
        let c = Metric::new("memory.usage", "");
        let mut settings = Settings::default();
        settings.move_metric(&[a.clone(), b.clone(), c.clone()], &c, &a, true);
        assert_eq!(
            settings.ordered(&[a.clone(), b.clone(), c.clone()]),
            vec![c, a, b]
        );
    }
    #[test]
    fn reorder_moves_down_and_keeps_disconnected_devices() {
        let a = Metric::new("cpu.usage", "");
        let b = Metric::new("memory.usage", "");
        let c = Metric::new("gpu.usage", "device");
        let offline = Metric::new("disk.rate", "offline");
        let mut settings = Settings {
            order: vec![a.clone(), b.clone(), c.clone(), offline.clone()],
            ..Default::default()
        };
        settings.move_metric(&[a.clone(), b.clone(), c.clone()], &a, &b, true);
        assert_eq!(settings.order, vec![b, a, c, offline]);
    }

    #[test]
    fn settings_round_trip_and_missing_readings() {
        let settings = Settings::default();
        let json = serde_json::to_string(&settings).unwrap();
        let restored: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.selected, settings.selected);
        assert_eq!(restored.style, Style::SparkGrid);
        assert!(reading(&Metric::new("gpu.usage", "missing"), &Sample::default()).is_none());
        assert!(numeric(Some(f64::NAN), "%", true).is_none());
    }

    #[test]
    fn unsupported_desktop_styles_are_discarded_to_default() {
        for raw in [
            r#"{"style":"Curve","tray":false}"#,
            r#"{"style":"List","tray":false}"#,
            r#"{"style":"Gauge","tray":false}"#,
            r#"{"style":"UnknownStyle","tray":false}"#,
            r#"{"style":123,"tray":false}"#,
            r#"{"style":null,"tray":false}"#,
            r#"{"style":{"FillStrip":null},"tray":false}"#,
            r#"{"style":{"old":true},"tray":false}"#,
            r#"{"style":[],"tray":false}"#,
        ] {
            let restored: Settings = serde_json::from_str(raw).unwrap();
            assert_eq!(restored.style, Style::SparkGrid);
            assert!(!restored.tray);
        }

        for style in [Style::SparkGrid, Style::FillStrip, Style::MicroMeter] {
            let cfg = Settings {
                style,
                ..Default::default()
            };
            let roundtrip: Settings =
                serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
            assert_eq!(roundtrip.style, style);
        }
    }

    #[test]
    fn taskbar_settings_backcompat_clamp_and_label_truncation() {
        // Older config files without a `taskbar` object deserialize cleanly.
        let restored: Settings = serde_json::from_str(r#"{"tray":false}"#).unwrap();
        assert!(!restored.tray);
        assert!(!restored.taskbar.enabled);
        assert!(!restored.taskbar.short_labels);
        assert_eq!(restored.taskbar.appearance, TaskAppearance::Auto);
        assert!(restored.taskbar.value_colors.is_empty());

        let mut short_cfg = Settings::default();
        short_cfg.taskbar.short_labels = true;
        let roundtrip: Settings =
            serde_json::from_str(&serde_json::to_string(&short_cfg).unwrap()).unwrap();
        assert!(roundtrip.taskbar.short_labels);

        let mut tb = TaskbarSettings::default();
        let m = Metric::new("cpu.usage", "");
        // 24 Unicode scalar limit (including Chinese and emoji) and whitespace trim.
        tb.set_label(
            m.clone(),
            "  处理器😀一二三四五六七八九十甲乙丙丁戊己庚辛壬癸  ".into(),
        );
        let saved = tb.label(&m).unwrap();
        assert_eq!(saved.chars().count(), 24);
        assert!(saved.starts_with("处理器😀"));
        // Empty / whitespace-only label clears the custom override.
        tb.set_label(m.clone(), "   ".into());
        assert!(tb.label(&m).is_none());

        // Rate helper handles GB/s, MB/s, KB/s and invalid values safely.
        assert_eq!(super_rate(2_500_000_000.), "2.50 GB/s");
        assert_eq!(super_rate(1_500_000.), "1.5 MB/s");
        assert_eq!(super_rate(42_000.), "42 KB/s");
        assert_eq!(super_rate(f64::NAN), "0 KB/s");
        assert_eq!(super_rate(-5.), "0 KB/s");
    }

    #[test]
    fn battery_charge_group_and_reading() {
        let mut s = Sample::default();
        let battery_metric = Metric::new("battery.charge", "");
        assert!(!available(&s).contains(&battery_metric));
        assert!(reading(&battery_metric, &s).is_none());

        s.hw.battery = Some(42.0);
        assert!(available(&s).contains(&battery_metric));
        let r = reading(&battery_metric, &s).unwrap();
        assert_eq!(r.value, 42.0);
        assert_eq!(r.text, "42%");
        assert_eq!(r.fraction, Some(0.42));
    }
}
