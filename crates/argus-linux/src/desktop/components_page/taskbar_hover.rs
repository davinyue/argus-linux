use super::surface::glyph_colored;
use super::taskbar::{adaptive_group_color, default_group_color};
use super::*;
use crate::components::{self as c, Metric, tr};
use crate::history::Group as HistoryGroup;
use crate::icons::Icons;
use crate::sample::Row;
use gpui::{FontWeight, Image, PathBuilder, img, point, px, relative, rgb, rgba};
use std::{collections::HashMap, path::PathBuf, sync::Arc};

pub(super) const HOVER_CARD_WIDTH: f32 = 352.;
const TOP_APPS_LIMIT: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(in crate::desktop) struct HoverTarget {
    pub group: String,
    pub device: String,
}

impl HoverTarget {
    pub(super) fn from_metric(metric: &Metric) -> Self {
        let group = metric.group();
        let device = match group {
            "gpu" | "disk" | "network" => metric.device.clone(),
            _ => String::new(),
        };
        Self {
            group: group.to_owned(),
            device,
        }
    }

    pub(super) fn matches_metric(&self, metric: &Metric) -> bool {
        let group = metric.group();
        if self.group != group {
            return false;
        }
        match group {
            "gpu" | "disk" | "network" => self.device == metric.device,
            _ => true,
        }
    }

    pub(super) fn to_performance_device(&self) -> Device {
        let opt = (!self.device.is_empty()).then(|| self.device.clone());
        match self.group.as_str() {
            "cpu" => Device::Cpu,
            "memory" => Device::Memory,
            "disk" => Device::Disk(opt),
            "network" => Device::Network(opt),
            "gpu" => Device::Gpu(opt),
            _ => Device::Cpu,
        }
    }

    pub(super) fn to_history_group(&self) -> HistoryGroup {
        match self.group.as_str() {
            "cpu" => HistoryGroup::Cpu,
            "memory" => HistoryGroup::Memory,
            "disk" => HistoryGroup::Disk,
            "network" => HistoryGroup::Network,
            "gpu" => HistoryGroup::Gpu,
            _ => HistoryGroup::System,
        }
    }
}

#[derive(Clone)]
pub(super) enum RowIcon {
    SelfLogo(Arc<Image>),
    File(PathBuf),
    Initial(String, u32),
    Glyph(&'static str),
}

#[derive(Clone)]
pub(super) enum HeroDisplay {
    Metric {
        value: String,
        unit: String,
        label: String,
    },
    NetworkRates {
        rx_num: String,
        rx_unit: String,
        tx_text: String,
    },
}

#[derive(Clone)]
pub(super) struct StatCell {
    pub label: String,
    pub value: String,
}

#[derive(Clone)]
pub(super) struct UsageRow {
    pub icon: RowIcon,
    pub name: String,
    pub count: usize,
    pub primary: String,
    pub secondary: Option<String>,
    pub ratio: f32,
}

#[derive(Clone)]
pub(super) struct OthersSummary {
    pub count: usize,
    pub primary: String,
    pub secondary: Option<String>,
}

#[derive(Clone)]
pub(super) struct HoverCard {
    pub target: HoverTarget,
    pub icon: &'static str,
    pub title: String,
    pub subtitle: String,
    pub hero: HeroDisplay,
    pub series: Vec<f64>,
    pub secondary_series: Option<Vec<f64>>,
    pub ceiling: Option<f64>,
    pub stats: Vec<StatCell>,
    pub list_title: String,
    pub col_primary: String,
    pub col_secondary: Option<String>,
    pub rows: Vec<UsageRow>,
    pub others: Option<OthersSummary>,
    pub empty_hint: Option<String>,
}

impl HoverCard {
    pub(super) fn exact_content_height(&self) -> f32 {
        let hero_h = match &self.hero {
            HeroDisplay::Metric { .. } => 42.,
            HeroDisplay::NetworkRates { .. } => 48.,
        };
        // Upper: py(14 + 12) + header(20) + gap(10) + hero_h + gap(10) + stats(16 + 2 + 20)
        let upper = 26. + 20. + 10. + hero_h + 10. + 38.;
        // List: py(12 + 12) + header(16) + gap(8) + body
        let list_body = if self.rows.is_empty() {
            if self.empty_hint.is_some() { 28. } else { 0. }
        } else {
            let n = self.rows.len() as f32;
            let rows_h = n * 27. + (n - 1.).max(0.) * 9.;
            let others_h = if self.others.is_some() { 9. + 18. } else { 0. };
            rows_h + others_h
        };
        let list = 24. + 16. + 8. + list_body;
        // Footer: py(8 + 8) + button(5 + 18 + 5)
        let footer = 16. + 28.;
        // Outer border(2) + 2 dividers(2)
        2. + upper + 1. + list + 1. + footer
    }

    pub(super) fn estimated_height(&self) -> f32 {
        (self.exact_content_height() + 4.).clamp(220., 500.)
    }
}

fn format_kib_size(kib: u64) -> String {
    let mib = kib as f64 / 1024.;
    if mib >= 1024. {
        let gib = mib / 1024.;
        if gib >= 10. {
            format!("{gib:.1} GiB")
        } else {
            format!("{gib:.2} GiB")
        }
    } else if mib >= 1. {
        format!("{mib:.1} MiB")
    } else {
        format!("{kib} KiB")
    }
}

fn format_kib_gib(kib: u64) -> String {
    format!("{:.1} GiB", kib as f64 / 1_048_576.)
}

fn format_bytes_gib(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1_073_741_824.)
}

fn split_number_unit(text: &str) -> (String, String) {
    if let Some((num, unit)) = text.split_once(' ') {
        (num.to_owned(), unit.to_owned())
    } else {
        (text.to_owned(), String::new())
    }
}

fn fallback_badge_color(name: &str) -> u32 {
    const PALETTE: [u32; 6] = [0x008ec6, 0x7251ff, 0xd58100, 0x0ba651, 0xe82f72, 0x4f6d9a];
    let hash = name.bytes().fold(0usize, |acc, b| {
        acc.wrapping_mul(31).wrapping_add(b as usize)
    });
    PALETTE[hash % PALETTE.len()]
}

fn resolve_process_icon(
    icons: &Icons,
    logo: &Arc<Image>,
    is_self: bool,
    executable: &str,
    name: &str,
) -> RowIcon {
    if is_self {
        return RowIcon::SelfLogo(logo.clone());
    }
    if let Some(stem) = std::path::Path::new(executable)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
    {
        let key = stem.to_ascii_lowercase();
        if let Some(path) = icons.get(&key) {
            return RowIcon::File(path.clone());
        }
    }
    let lower = name.to_ascii_lowercase();
    if let Some(path) = icons.get(&lower) {
        return RowIcon::File(path.clone());
    }
    let initial = name
        .chars()
        .find(|c| !c.is_whitespace())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".into());
    RowIcon::Initial(initial, fallback_badge_color(name))
}

struct GroupedApp {
    name: String,
    executable: String,
    is_self: bool,
    count: usize,
    primary: f64,
    secondary: f64,
}

fn aggregate_apps<F>(rows: &[Row], self_pid: u32, mut metric_fn: F) -> Vec<GroupedApp>
where
    F: FnMut(&Row) -> (f64, f64),
{
    let mut groups: HashMap<&str, GroupedApp> = HashMap::new();
    for row in rows {
        let (p, s) = metric_fn(row);
        let p = if p.is_finite() && p > 0. { p } else { 0. };
        let s = if s.is_finite() && s > 0. { s } else { 0. };
        let entry = groups
            .entry(row.name.as_str())
            .or_insert_with(|| GroupedApp {
                name: row.name.clone(),
                executable: row.executable.clone(),
                is_self: false,
                count: 0,
                primary: 0.,
                secondary: 0.,
            });
        entry.count += 1;
        if entry.executable.is_empty() && !row.executable.is_empty() {
            entry.executable.clone_from(&row.executable);
        }
        if row.pid == self_pid {
            entry.is_self = true;
        }
        entry.primary += p;
        entry.secondary += s;
    }
    let mut list: Vec<_> = groups
        .into_values()
        .filter(|g| g.primary + g.secondary > 0.)
        .collect();
    list.sort_by(|a, b| {
        (b.primary + b.secondary)
            .total_cmp(&(a.primary + a.secondary))
            .then_with(|| b.count.cmp(&a.count))
            .then_with(|| a.name.cmp(&b.name))
    });
    list
}

fn build_single_col_usage_rows(
    apps: Vec<GroupedApp>,
    icons: &Icons,
    logo: &Arc<Image>,
    format_val: impl Fn(f64) -> String,
) -> (Vec<UsageRow>, Option<OthersSummary>) {
    let top_val = apps.first().map(|a| a.primary).unwrap_or(0.);
    let mut rows = Vec::with_capacity(TOP_APPS_LIMIT);
    let mut others_count = 0usize;
    let mut others_sum = 0.0_f64;
    for (idx, app) in apps.into_iter().enumerate() {
        if idx < TOP_APPS_LIMIT {
            let ratio = if top_val > 0. {
                (app.primary / top_val) as f32
            } else {
                0.
            };
            rows.push(UsageRow {
                icon: resolve_process_icon(icons, logo, app.is_self, &app.executable, &app.name),
                name: app.name,
                count: app.count,
                primary: format_val(app.primary),
                secondary: None,
                ratio: ratio.clamp(0.03, 1.0),
            });
        } else {
            others_count += app.count;
            others_sum += app.primary;
        }
    }
    let others = (others_count > 0).then(|| OthersSummary {
        count: others_count,
        primary: format_val(others_sum),
        secondary: None,
    });
    (rows, others)
}

fn build_dual_col_usage_rows(
    apps: Vec<GroupedApp>,
    icons: &Icons,
    logo: &Arc<Image>,
    format_val: impl Fn(f64) -> String,
) -> (Vec<UsageRow>, Option<OthersSummary>) {
    let top_total = apps.first().map(|a| a.primary + a.secondary).unwrap_or(0.);
    let mut rows = Vec::with_capacity(TOP_APPS_LIMIT);
    let mut others_count = 0usize;
    let mut others_primary = 0.0_f64;
    let mut others_secondary = 0.0_f64;
    for (idx, app) in apps.into_iter().enumerate() {
        let total = app.primary + app.secondary;
        if idx < TOP_APPS_LIMIT {
            let ratio = if top_total > 0. {
                (total / top_total) as f32
            } else {
                0.
            };
            rows.push(UsageRow {
                icon: resolve_process_icon(icons, logo, app.is_self, &app.executable, &app.name),
                name: app.name,
                count: app.count,
                primary: format_val(app.primary),
                secondary: Some(format_val(app.secondary)),
                ratio: ratio.clamp(0.03, 1.0),
            });
        } else {
            others_count += app.count;
            others_primary += app.primary;
            others_secondary += app.secondary;
        }
    }
    let others = (others_count > 0).then(|| OthersSummary {
        count: others_count,
        primary: format_val(others_primary),
        secondary: Some(format_val(others_secondary)),
    });
    (rows, others)
}

fn net_kind_label(perf: &serde_json::Value, kind: &str) -> String {
    let text = label(&perf["network"]["kind"][kind]);
    if text.is_empty() {
        tr("other").to_owned()
    } else {
        text
    }
}

pub(super) fn build_hover_card(m: &Monitor, target: &HoverTarget) -> HoverCard {
    let s = &m.sample;
    let hw = &s.hw;
    let self_pid = std::process::id();
    match target.group.as_str() {
        "cpu" => {
            let pct = s
                .cpu
                .map(|v| format!("{v:.0}"))
                .unwrap_or_else(|| "—".into());
            let series: Vec<f64> = m.history.iter().map(|h| h[0].unwrap_or(0.)).collect();
            let third_stat = if hw.watts != "—" && !hw.watts.is_empty() {
                StatCell {
                    label: tr("power").into(),
                    value: hw.watts.clone(),
                }
            } else {
                StatCell {
                    label: tr("hoverProcesses").into(),
                    value: s.rows.len().to_string(),
                }
            };
            let apps = aggregate_apps(&s.rows, self_pid, |r| (r.cpu.unwrap_or(0.), 0.));
            let (rows, others) =
                build_single_col_usage_rows(apps, &m.icons, &m.logo, |v| format!("{v:.1}%"));
            HoverCard {
                target: target.clone(),
                icon: "cpu",
                title: tr("cpu").into(),
                subtitle: hw.cpu.clone(),
                hero: HeroDisplay::Metric {
                    value: pct,
                    unit: "%".into(),
                    label: tr("usage").into(),
                },
                series,
                secondary_series: None,
                ceiling: Some(100.),
                stats: vec![
                    StatCell {
                        label: tr("frequency").into(),
                        value: hw.speed.clone(),
                    },
                    StatCell {
                        label: tr("temperature").into(),
                        value: hw.temperature.clone(),
                    },
                    third_stat,
                ],
                list_title: tr("hoverTopUsage").into(),
                col_primary: tr("cpu").into(),
                col_secondary: None,
                rows,
                others,
                empty_hint: None,
            }
        }
        "memory" => {
            let pct = if s.capacity > 0 {
                format!("{:.0}", s.memory_kib as f64 * 100. / s.capacity as f64)
            } else {
                "—".into()
            };
            let series: Vec<f64> = m.history.iter().map(|h| h[1].unwrap_or(0.)).collect();
            let third_stat = if let Some(committed) = s.memory.committed {
                StatCell {
                    label: tr("hoverCommitted").into(),
                    value: format_kib_gib(committed),
                }
            } else {
                StatCell {
                    label: tr("hoverCached").into(),
                    value: format_kib_gib(s.memory.cached),
                }
            };
            let apps = aggregate_apps(&s.rows, self_pid, |r| (r.rss_kib.unwrap_or(0) as f64, 0.));
            let (rows, others) = build_single_col_usage_rows(apps, &m.icons, &m.logo, |v| {
                format_kib_size(v.round() as u64)
            });
            HoverCard {
                target: target.clone(),
                icon: "memory",
                title: tr("memory").into(),
                subtitle: format_kib_gib(s.capacity),
                hero: HeroDisplay::Metric {
                    value: pct,
                    unit: "%".into(),
                    label: tr("memoryUsage").into(),
                },
                series,
                secondary_series: None,
                ceiling: Some(100.),
                stats: vec![
                    StatCell {
                        label: tr("used").into(),
                        value: format_kib_gib(s.memory_kib),
                    },
                    StatCell {
                        label: tr("hoverAvailable").into(),
                        value: format_kib_gib(s.memory.available),
                    },
                    third_stat,
                ],
                list_title: tr("hoverTopUsage").into(),
                col_primary: tr("memory").into(),
                col_secondary: None,
                rows,
                others,
                empty_hint: None,
            }
        }
        "gpu" => {
            let gpu_index = hw
                .gpus
                .iter()
                .position(|g| g.id == target.device)
                .unwrap_or(0);
            let gpu = hw.gpus.get(gpu_index);
            let title = if hw.gpus.len() > 1 {
                format!("{} {gpu_index}", tr("gpu"))
            } else {
                tr("gpu").into()
            };
            let subtitle = gpu.map_or_else(|| hw.gpu.clone(), |g| g.name.clone());
            let pct = gpu
                .and_then(|g| g.point.util)
                .or(hw.busy)
                .map(|v| format!("{v:.0}"))
                .unwrap_or_else(|| "—".into());
            let series: Vec<f64> = gpu
                .and_then(|g| m.gpus.get(&g.id))
                .map(|pts| pts.iter().map(|p| p.util.unwrap_or(0.)).collect())
                .unwrap_or_else(|| m.history.iter().map(|h| h[4].unwrap_or(0.)).collect());
            let temp_str = gpu
                .and_then(|g| g.temperature)
                .map(|t| format!("{t:.0} °C"))
                .unwrap_or_else(|| hw.gpu_temp.clone());
            let vram_str = if let Some(g) = gpu {
                if g.dedicated_total > 0 {
                    let used = g.point.dedicated_used.unwrap_or(0);
                    format!(
                        "{} / {} GiB",
                        format_bytes_gib(used),
                        format_bytes_gib(g.dedicated_total)
                    )
                } else if let Some(used) = g.point.dedicated_used {
                    format!("{} GiB", format_bytes_gib(used))
                } else {
                    "—".into()
                }
            } else {
                "—".into()
            };
            let power_str = gpu
                .and_then(|g| {
                    g.board_power
                        .or(g.point.board_power)
                        .or(g.point.average_watts)
                })
                .map(|w| format!("{w:.1} W"))
                .unwrap_or_else(|| hw.gpu_power.clone());
            let apps = aggregate_apps(&s.rows, self_pid, |r| (r.gpu.unwrap_or(0.), 0.));
            let (rows, others) =
                build_single_col_usage_rows(apps, &m.icons, &m.logo, |v| format!("{v:.1}%"));
            let empty_hint = rows.is_empty().then(|| tr("hoverNoActiveGpu").into());
            HoverCard {
                target: target.clone(),
                icon: "gpu",
                title,
                subtitle,
                hero: HeroDisplay::Metric {
                    value: pct,
                    unit: "%".into(),
                    label: tr("usage").into(),
                },
                series,
                secondary_series: None,
                ceiling: Some(100.),
                stats: vec![
                    StatCell {
                        label: tr("temperature").into(),
                        value: temp_str,
                    },
                    StatCell {
                        label: tr("vram").into(),
                        value: vram_str,
                    },
                    StatCell {
                        label: tr("power").into(),
                        value: power_str,
                    },
                ],
                list_title: tr("hoverTopUsage").into(),
                col_primary: tr("gpu").into(),
                col_secondary: None,
                rows,
                others,
                empty_hint,
            }
        }
        "disk" => {
            let disk_entry = if !target.device.is_empty() {
                hw.disks
                    .get(&target.device)
                    .map(|d| (target.device.as_str(), d))
            } else {
                hw.disks.iter().next().map(|(k, v)| (k.as_str(), v))
            };
            let title = if let Some((id, _)) = disk_entry {
                if hw.disks.len() > 1 {
                    format!("{} {id}", tr("disk"))
                } else {
                    tr("disk").into()
                }
            } else {
                tr("disk").into()
            };
            let subtitle = disk_entry
                .map(|(_, d)| {
                    if !d.model.is_empty() {
                        d.model.clone()
                    } else {
                        d.capacity.clone()
                    }
                })
                .unwrap_or_default();
            let active = disk_entry
                .and_then(|(_, d)| d.point.active)
                .or(s.disk_active);
            let pct = active
                .map(|v| format!("{v:.0}"))
                .unwrap_or_else(|| "—".into());
            let series: Vec<f64> = disk_entry
                .and_then(|(id, _)| m.disks.get(id))
                .map(|(_, pts)| pts.iter().map(|p| p.active.unwrap_or(0.)).collect())
                .unwrap_or_else(|| active.map(|v| vec![v]).unwrap_or_default());
            let read_rate = disk_entry.and_then(|(_, d)| d.point.read).or(s.rates[0]);
            let write_rate = disk_entry.and_then(|(_, d)| d.point.write).or(s.rates[1]);
            let third_stat = if let Some(temp) = disk_entry.and_then(|(_, d)| d.temp) {
                StatCell {
                    label: tr("temperature").into(),
                    value: format!("{temp:.0} °C"),
                }
            } else if let Some(resp) = disk_entry.and_then(|(_, d)| d.point.response) {
                StatCell {
                    label: tr("hoverResponse").into(),
                    value: format!("{resp:.1} ms"),
                }
            } else {
                StatCell {
                    label: tr("temperature").into(),
                    value: "—".into(),
                }
            };
            let apps = aggregate_apps(&s.rows, self_pid, |r| {
                (r.io[0].unwrap_or(0.), r.io[1].unwrap_or(0.))
            });
            let (rows, others) = build_dual_col_usage_rows(apps, &m.icons, &m.logo, c::super_rate);
            let empty_hint = rows.is_empty().then(|| tr("hoverNoActiveDisk").into());
            HoverCard {
                target: target.clone(),
                icon: "disk",
                title,
                subtitle,
                hero: HeroDisplay::Metric {
                    value: pct,
                    unit: "%".into(),
                    label: tr("active").into(),
                },
                series,
                secondary_series: None,
                ceiling: Some(100.),
                stats: vec![
                    StatCell {
                        label: tr("hoverRead").into(),
                        value: read_rate.map_or_else(|| "—".into(), c::super_rate),
                    },
                    StatCell {
                        label: tr("hoverWrite").into(),
                        value: write_rate.map_or_else(|| "—".into(), c::super_rate),
                    },
                    third_stat,
                ],
                list_title: tr("hoverTopUsage").into(),
                col_primary: tr("hoverRead").into(),
                col_secondary: Some(tr("hoverWrite").into()),
                rows,
                others,
                empty_hint,
            }
        }
        "network" => {
            let specific = (!target.device.is_empty())
                .then(|| hw.nics.iter().find(|n| n.name == target.device))
                .flatten();
            let primary_nic = specific.or_else(|| {
                hw.nics.iter().max_by(|a, b| {
                    let ta = a.point.rx.unwrap_or(0.) + a.point.tx.unwrap_or(0.);
                    let tb = b.point.rx.unwrap_or(0.) + b.point.tx.unwrap_or(0.);
                    let sa = a.link_speed();
                    let sb = b.link_speed();
                    ta.total_cmp(&tb)
                        .then_with(|| sa.cmp(&sb))
                        .then_with(|| b.name.cmp(&a.name))
                })
            });
            let (rx, tx) = if let Some(nic) = specific {
                (nic.point.rx.unwrap_or(0.), nic.point.tx.unwrap_or(0.))
            } else {
                (s.rates[2].unwrap_or(0.), s.rates[3].unwrap_or(0.))
            };
            let (rx_num, rx_unit) = split_number_unit(&c::super_rate(rx));
            let tx_text = c::super_rate(tx);
            let (series, secondary_series): (Vec<f64>, Option<Vec<f64>>) =
                if let Some(nic) = specific {
                    if let Some((_, pts)) = m.nics.get(&nic.name) {
                        (
                            pts.iter().map(|p| p.rx.unwrap_or(0.)).collect(),
                            Some(pts.iter().map(|p| p.tx.unwrap_or(0.)).collect()),
                        )
                    } else {
                        (vec![rx], Some(vec![tx]))
                    }
                } else {
                    let max_len = m.nics.values().map(|(_, pts)| pts.len()).max().unwrap_or(0);
                    if max_len > 0 {
                        let mut rx_sum = vec![0.0_f64; max_len];
                        let mut tx_sum = vec![0.0_f64; max_len];
                        for (_, pts) in m.nics.values() {
                            let offset = max_len.saturating_sub(pts.len());
                            for (i, p) in pts.iter().enumerate() {
                                rx_sum[offset + i] += p.rx.unwrap_or(0.);
                                tx_sum[offset + i] += p.tx.unwrap_or(0.);
                            }
                        }
                        (rx_sum, Some(tx_sum))
                    } else {
                        (m.history.iter().map(|h| h[3].unwrap_or(0.)).collect(), None)
                    }
                };
            let subtitle = specific
                .map(|n| n.name.clone())
                .unwrap_or_else(|| tr("allNetwork").into());
            let conn_name = primary_nic
                .map(|n| n.name.clone())
                .unwrap_or_else(|| "—".into());
            let kind_str = primary_nic
                .map(|n| net_kind_label(&m.perf, n.kind))
                .unwrap_or_else(|| "—".into());
            let speed_str = primary_nic
                .map(|n| crate::network::link_speed(n.link_speed()))
                .unwrap_or_else(|| "—".into());

            // Linux /proc does not expose unprivileged per-process socket throughput;
            // show live per-adapter RX/TX throughput breakdown honestly.
            let mut nics: Vec<_> = if let Some(nic) = specific {
                vec![nic]
            } else {
                hw.nics.iter().collect()
            };
            nics.sort_by(|a, b| {
                let ta = a.point.rx.unwrap_or(0.) + a.point.tx.unwrap_or(0.);
                let tb = b.point.rx.unwrap_or(0.) + b.point.tx.unwrap_or(0.);
                tb.total_cmp(&ta)
                    .then_with(|| b.link_speed().cmp(&a.link_speed()))
                    .then_with(|| a.name.cmp(&b.name))
            });
            let top_rate = nics
                .first()
                .map(|n| n.point.rx.unwrap_or(0.) + n.point.tx.unwrap_or(0.))
                .unwrap_or(0.);
            let rows: Vec<UsageRow> = nics
                .into_iter()
                .take(TOP_APPS_LIMIT)
                .map(|n| {
                    let nr = n.point.rx.unwrap_or(0.);
                    let nt = n.point.tx.unwrap_or(0.);
                    let ratio = if top_rate > 0. {
                        ((nr + nt) / top_rate) as f32
                    } else if n.link_speed() > 0 {
                        0.06
                    } else {
                        0.03
                    };
                    UsageRow {
                        icon: RowIcon::Glyph("network"),
                        name: if let Some(ip) = n.ipv4.first() {
                            format!("{} ({ip})", n.name)
                        } else {
                            n.name.clone()
                        },
                        count: 1,
                        primary: c::super_rate(nr),
                        secondary: Some(c::super_rate(nt)),
                        ratio: ratio.clamp(0.03, 1.0),
                    }
                })
                .collect();
            let empty_hint = rows.is_empty().then(|| tr("hoverNoActiveNet").into());
            HoverCard {
                target: target.clone(),
                icon: "network",
                title: tr("network").into(),
                subtitle,
                hero: HeroDisplay::NetworkRates {
                    rx_num,
                    rx_unit,
                    tx_text,
                },
                series,
                secondary_series,
                ceiling: None,
                stats: vec![
                    StatCell {
                        label: tr("hoverConnection").into(),
                        value: conn_name,
                    },
                    StatCell {
                        label: tr("hoverType").into(),
                        value: kind_str,
                    },
                    StatCell {
                        label: tr("hoverLinkSpeed").into(),
                        value: speed_str,
                    },
                ],
                list_title: tr("hoverActiveAdapters").into(),
                col_primary: tr("hoverReceive").into(),
                col_secondary: Some(tr("hoverSend").into()),
                rows,
                others: None,
                empty_hint,
            }
        }
        _ => {
            let total_threads: u64 = s.rows.iter().filter_map(|r| r.threads).sum();
            let apps = aggregate_apps(&s.rows, self_pid, |r| (r.rss_kib.unwrap_or(0) as f64, 0.));
            let (rows, others) = build_single_col_usage_rows(apps, &m.icons, &m.logo, |v| {
                format_kib_size(v.round() as u64)
            });
            let series: Vec<f64> = m.history.iter().map(|h| h[0].unwrap_or(0.)).collect();
            HoverCard {
                target: target.clone(),
                icon: "monitor",
                title: tr("hoverSystem").into(),
                subtitle: format!("{} / {}", hw.cores, hw.logical),
                hero: HeroDisplay::Metric {
                    value: hw.uptime.clone(),
                    unit: String::new(),
                    label: tr("uptime").into(),
                },
                series,
                secondary_series: None,
                ceiling: Some(100.),
                stats: vec![
                    StatCell {
                        label: tr("hoverProcesses").into(),
                        value: s.rows.len().to_string(),
                    },
                    StatCell {
                        label: tr("hoverThreads").into(),
                        value: total_threads.to_string(),
                    },
                    StatCell {
                        label: tr("hoverHandles").into(),
                        value: hw.handles.clone(),
                    },
                ],
                list_title: tr("hoverTopUsage").into(),
                col_primary: tr("memory").into(),
                col_secondary: None,
                rows,
                others,
                empty_hint: None,
            }
        }
    }
}

fn hover_sparkline(
    primary: Vec<f64>,
    secondary: Option<Vec<f64>>,
    color: u32,
    ceiling: Option<f64>,
    dark: bool,
) -> gpui::Div {
    let take_tail = |vals: &[f64]| -> Vec<f64> {
        vals.iter()
            .rev()
            .take(60)
            .copied()
            .filter(|v| v.is_finite() && *v >= 0.)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    };
    let p_vals = take_tail(&primary);
    let s_vals = secondary.as_deref().map(take_tail);
    let max_p = p_vals.iter().copied().fold(0.0_f64, f64::max);
    let max_s = s_vals
        .as_ref()
        .map_or(0.0_f64, |v| v.iter().copied().fold(0.0_f64, f64::max));
    let limit = ceiling
        .filter(|c| c.is_finite() && *c > 0.)
        .unwrap_or_else(|| max_p.max(max_s).max(1.));
    let fill_alpha: u32 = if dark { 0x30 } else { 0x22 };
    let sec_alpha: u32 = if dark { 0x88 } else { 0x70 };

    div().size_full().child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let width = f32::from(bounds.size.width);
                let height = f32::from(bounds.size.height);
                if width <= 4. || height <= 4. {
                    return;
                }
                let at = |x: f32, y: f32| {
                    point(
                        bounds.origin.x + px(1. + x * (width - 2.)),
                        bounds.origin.y + px(2. + y * (height - 4.)),
                    )
                };
                let mut paint_series = |vals: &[f64], stroke_color: gpui::Rgba, fill: bool| {
                    if vals.is_empty() {
                        return;
                    }
                    let samples: Vec<_> = if vals.len() == 1 {
                        vec![(0., vals[0]), (1., vals[0])]
                    } else {
                        vals.iter()
                            .enumerate()
                            .map(|(i, v)| (i as f32 / (vals.len() - 1) as f32, *v))
                            .collect()
                    };
                    let mut line = PathBuilder::stroke(px(1.6));
                    let mut area = PathBuilder::fill();
                    area.move_to(at(0., 1.));
                    for (i, (x, value)) in samples.iter().enumerate() {
                        let p = at(*x, 1. - (value / limit).clamp(0., 1.) as f32);
                        if i == 0 {
                            line.move_to(p);
                        } else {
                            line.line_to(p);
                        }
                        area.line_to(p);
                    }
                    area.line_to(at(1., 1.));
                    area.close();
                    if fill && let Ok(path) = area.build() {
                        window.paint_path(path, rgba((color << 8) | fill_alpha));
                    }
                    if let Ok(path) = line.build() {
                        window.paint_path(path, stroke_color);
                    }
                };
                if let Some(sec) = &s_vals {
                    paint_series(sec, rgba((color << 8) | sec_alpha), false);
                }
                paint_series(&p_vals, rgba((color << 8) | 0xff), true);
            },
        )
        .size_full(),
    )
}

fn render_row_icon(
    icon: &RowIcon,
    accent: u32,
    icon_cache: &Entity<crate::desktop::icon_cache::LruIconCache>,
) -> gpui::AnyElement {
    match icon {
        RowIcon::SelfLogo(image) => img(image.clone())
            .size(px(18.))
            .rounded(px(4.))
            .flex_shrink_0()
            .into_any_element(),
        RowIcon::File(path) => img(path.clone())
            .image_cache(icon_cache)
            .size(px(18.))
            .rounded(px(4.))
            .flex_shrink_0()
            .into_any_element(),
        RowIcon::Initial(ch, bg) => div()
            .size(px(18.))
            .rounded(px(4.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(*bg))
            .text_size(px(10.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(0xffffff))
            .child(ch.clone())
            .into_any_element(),
        RowIcon::Glyph(id) => div()
            .size(px(18.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(glyph_colored(id, 15., accent))
            .into_any_element(),
    }
}

pub(super) fn render_hover_card(
    card: &HoverCard,
    dark: bool,
    icon_cache: &Entity<crate::desktop::icon_cache::LruIconCache>,
    on_performance: impl Fn(&mut Window, &mut gpui::App) + 'static,
    on_history: impl Fn(&mut Window, &mut gpui::App) + 'static,
) -> gpui::Div {
    let accent = if dark {
        adaptive_group_color(&card.target.group, true)
    } else {
        default_group_color(&card.target.group)
    };
    let (bg, border, divider, primary_text, muted_text, track_bg, btn_hover) = if dark {
        (
            0x1e222b, 0x363c4a, 0x2c3240, 0xf1f5f9, 0x94a3b8, 0x2d3342, 0x2b3140,
        )
    } else {
        (
            0xffffff, 0xdce2ec, 0xebeff5, 0x1e222e, 0x6b7280, 0xedf1f7, 0xf1f5f9,
        )
    };

    let header = horizontal()
        .h(px(20.))
        .gap_2()
        .items_center()
        .child(glyph_colored(card.icon, 18., accent))
        .child(
            div()
                .text_size(px(15.))
                .line_height(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(primary_text))
                .whitespace_nowrap()
                .child(card.title.clone()),
        )
        .child(div().flex_1())
        .child(
            div()
                .min_w_0()
                .max_w(px(210.))
                .truncate()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(rgb(muted_text))
                .child(card.subtitle.clone()),
        );

    let hero_left = match &card.hero {
        HeroDisplay::Metric { value, label, .. } if value.len() > 8 => column()
            .min_w_0()
            .flex_1()
            .overflow_hidden()
            .h(px(42.))
            .justify_end()
            .gap(px(2.))
            .child(
                div()
                    .truncate()
                    .text_size(px(18.))
                    .line_height(px(22.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(primary_text))
                    .child(value.clone()),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(muted_text))
                    .child(label.clone()),
            ),
        HeroDisplay::Metric { value, unit, label } => div()
            .flex()
            .items_baseline()
            .h(px(42.))
            .gap(px(4.))
            .min_w_0()
            .flex_1()
            .overflow_hidden()
            .child(
                div()
                    .text_size(px(32.))
                    .line_height(px(38.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(primary_text))
                    .whitespace_nowrap()
                    .child(value.clone()),
            )
            .when(!unit.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(15.))
                        .line_height(px(20.))
                        .text_color(rgb(muted_text))
                        .child(unit.clone()),
                )
            })
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(muted_text))
                    .child(label.clone()),
            ),
        HeroDisplay::NetworkRates {
            rx_num,
            rx_unit,
            tx_text,
        } => column()
            .min_w_0()
            .flex_1()
            .overflow_hidden()
            .h(px(48.))
            .justify_end()
            .gap(px(2.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(3.))
                    .child(
                        div()
                            .text_size(px(26.))
                            .line_height(px(30.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(primary_text))
                            .whitespace_nowrap()
                            .child(format!("↓ {rx_num}")),
                    )
                    .when(!rx_unit.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(13.))
                                .line_height(px(18.))
                                .text_color(rgb(muted_text))
                                .whitespace_nowrap()
                                .child(rx_unit.clone()),
                        )
                    }),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .text_color(rgb(muted_text))
                    .child(format!("↑ {tx_text}")),
            ),
    };

    let hero = horizontal().gap_3().items_end().child(hero_left).child(
        hover_sparkline(
            card.series.clone(),
            card.secondary_series.clone(),
            accent,
            card.ceiling,
            dark,
        )
        .w(px(132.))
        .h(px(42.))
        .flex_shrink_0(),
    );

    let stats_row = horizontal().gap_3().children(card.stats.iter().map(|st| {
        column()
            .flex_1()
            .min_w_0()
            .gap(px(2.))
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(muted_text))
                    .truncate()
                    .child(st.label.clone()),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(primary_text))
                    .truncate()
                    .child(st.value.clone()),
            )
    }));

    let upper = column()
        .px(px(16.))
        .pt(px(14.))
        .pb(px(12.))
        .gap(px(10.))
        .child(header)
        .child(hero)
        .child(stats_row);

    let has_secondary = card.col_secondary.is_some();
    let col_w = if has_secondary { 74. } else { 82. };
    let val_font = if has_secondary { 12. } else { 13. };
    let list_header = horizontal()
        .h(px(16.))
        .gap_2()
        .items_center()
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(rgb(muted_text))
        .child(div().flex_1().child(card.list_title.clone()))
        .child(
            div()
                .w(px(col_w))
                .flex()
                .justify_end()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(card.col_primary.clone()),
        )
        .when_some(card.col_secondary.clone(), |d, col2| {
            d.child(
                div()
                    .w(px(col_w))
                    .flex()
                    .justify_end()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(col2),
            )
        });

    let mut list_body = column().gap(px(9.));
    if card.rows.is_empty() {
        if let Some(hint) = &card.empty_hint {
            list_body = list_body.child(
                div()
                    .py(px(6.))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(muted_text))
                    .child(hint.clone()),
            );
        }
    } else {
        for row in &card.rows {
            let top_line = horizontal()
                .h(px(20.))
                .gap_2()
                .items_center()
                .child(render_row_icon(&row.icon, accent, icon_cache))
                .child(
                    horizontal()
                        .flex_1()
                        .min_w_0()
                        .gap(px(5.))
                        .items_center()
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(13.))
                                .line_height(px(20.))
                                .text_color(rgb(primary_text))
                                .child(row.name.clone()),
                        )
                        .when(row.count > 1, |d| {
                            d.child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(11.5))
                                    .line_height(px(16.))
                                    .text_color(rgb(muted_text))
                                    .child(format!("×{}", row.count)),
                            )
                        }),
                )
                .child(
                    div()
                        .w(px(col_w))
                        .flex()
                        .justify_end()
                        .flex_shrink_0()
                        .overflow_hidden()
                        .text_size(px(val_font))
                        .line_height(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(primary_text))
                        .whitespace_nowrap()
                        .child(row.primary.clone()),
                )
                .when_some(row.secondary.clone(), |d, sec| {
                    d.child(
                        div()
                            .w(px(col_w))
                            .flex()
                            .justify_end()
                            .flex_shrink_0()
                            .overflow_hidden()
                            .text_size(px(val_font))
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(primary_text))
                            .whitespace_nowrap()
                            .child(sec),
                    )
                });
            let bar = div()
                .w_full()
                .h(px(3.))
                .rounded_full()
                .bg(rgb(track_bg))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(row.ratio))
                        .rounded_full()
                        .bg(rgb(accent)),
                );
            list_body = list_body.child(column().gap(px(4.)).child(top_line).child(bar));
        }
        if let Some(others) = &card.others {
            list_body = list_body.child(
                horizontal()
                    .pt(px(2.))
                    .pl(px(26.))
                    .gap_2()
                    .items_center()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(muted_text))
                    .child(div().flex_1().min_w_0().truncate().child(
                        tr("hoverOtherProcesses").replace("{count}", &others.count.to_string()),
                    ))
                    .child(
                        div()
                            .w(px(col_w))
                            .flex()
                            .justify_end()
                            .flex_shrink_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(others.primary.clone()),
                    )
                    .when_some(others.secondary.clone(), |d, sec| {
                        d.child(
                            div()
                                .w(px(col_w))
                                .flex()
                                .justify_end()
                                .flex_shrink_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(sec),
                        )
                    }),
            );
        }
    }

    let list_section = column()
        .px(px(16.))
        .py(px(12.))
        .gap(px(8.))
        .child(list_header)
        .child(list_body);

    let footer = horizontal()
        .px(px(12.))
        .py(px(8.))
        .gap_2()
        .child(
            horizontal()
                .id("hover-open-performance")
                .gap(px(6.))
                .px_2()
                .py(px(5.))
                .rounded_md()
                .cursor_pointer()
                .hover(move |d| d.bg(rgb(btn_hover)).text_color(rgb(primary_text)))
                .text_size(px(12.5))
                .line_height(px(18.))
                .text_color(rgb(muted_text))
                .child(glyph_colored("pulse", 15., muted_text))
                .child(tr("hoverOpenPerformance"))
                .on_click(move |_, window, cx| on_performance(window, cx)),
        )
        .child(
            horizontal()
                .id("hover-view-history")
                .gap(px(6.))
                .px_2()
                .py(px(5.))
                .rounded_md()
                .cursor_pointer()
                .hover(move |d| d.bg(rgb(btn_hover)).text_color(rgb(primary_text)))
                .text_size(px(12.5))
                .line_height(px(18.))
                .text_color(rgb(muted_text))
                .child(glyph_colored("history_clock", 15., muted_text))
                .child(tr("hoverViewHistory"))
                .on_click(move |_, window, cx| on_history(window, cx)),
        );

    column()
        .w_full()
        .rounded(px(12.))
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(border))
        .overflow_hidden()
        .child(upper)
        .child(div().w_full().h(px(1.)).bg(rgb(divider)))
        .child(list_section)
        .child(div().w_full().h(px(1.)).bg(rgb(divider)))
        .child(footer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::Sample;

    fn sample_row(pid: u32, name: &str, cpu: f64, rss_kib: u64, gpu: f64, io: [f64; 2]) -> Row {
        Row {
            io: [Some(io[0]), Some(io[1]), Some(io[0] + io[1])],
            fds: Some(10),
            executable: format!("/usr/bin/{name}"),
            service: String::new(),
            start: 1,
            parent: Some(1),
            threads: Some(2),
            pid,
            name: name.into(),
            cpu: Some(cpu),
            gpu: (gpu > 0.).then_some(gpu),
            rss_kib: Some(rss_kib),
            uid: None,
            user: String::new(),
            is_system: false,
            state: 'S',
            badges: crate::sample::ProcessBadges::default(),
        }
    }

    #[test]
    fn hover_target_groups_metrics_by_hardware_and_device() {
        let m1 = Metric {
            kind: "memory.usage".into(),
            device: String::new(),
        };
        let m2 = Metric {
            kind: "memory.used".into(),
            device: String::new(),
        };
        let t = HoverTarget::from_metric(&m1);
        assert!(t.matches_metric(&m2));

        let g0 = Metric {
            kind: "gpu.usage".into(),
            device: "card0".into(),
        };
        let g0_temp = Metric {
            kind: "gpu.temperature".into(),
            device: "card0".into(),
        };
        let g1 = Metric {
            kind: "gpu.usage".into(),
            device: "card1".into(),
        };
        let tg0 = HoverTarget::from_metric(&g0);
        assert!(tg0.matches_metric(&g0_temp));
        assert!(!tg0.matches_metric(&g1));
    }

    #[test]
    fn aggregate_apps_sums_group_members_and_ranks_descending() {
        let rows = vec![
            sample_row(10, "chrome", 4.0, 500_000, 0.2, [100., 50.]),
            sample_row(11, "chrome", 6.0, 400_000, 0.3, [200., 100.]),
            sample_row(12, "code", 3.0, 600_000, 0.0, [0., 0.]),
            sample_row(13, "idle", 0.0, 0, 0.0, [0., 0.]),
        ];
        let mem = aggregate_apps(&rows, 999, |r| (r.rss_kib.unwrap_or(0) as f64, 0.));
        assert_eq!(mem.len(), 2);
        assert_eq!(mem[0].name, "chrome");
        assert_eq!(mem[0].count, 2);
        assert_eq!(mem[0].primary, 900_000.0);
        assert_eq!(mem[1].name, "code");
        assert_eq!(mem[1].count, 1);

        let disk = aggregate_apps(&rows, 999, |r| {
            (r.io[0].unwrap_or(0.), r.io[1].unwrap_or(0.))
        });
        assert_eq!(disk.len(), 1);
        assert_eq!(disk[0].primary, 300.0);
        assert_eq!(disk[0].secondary, 150.0);
    }

    #[test]
    fn build_single_col_limits_top_five_and_summarizes_remaining_processes() {
        let rows: Vec<_> = (1..=7)
            .map(|i| {
                sample_row(
                    i,
                    &format!("app{i}"),
                    i as f64,
                    i as u64 * 1024,
                    0.,
                    [0., 0.],
                )
            })
            .collect();
        let apps = aggregate_apps(&rows, 999, |r| (r.cpu.unwrap_or(0.), 0.));
        let icons = Icons::default();
        let logo = Arc::new(Image::from_bytes(gpui::ImageFormat::Png, Vec::new()));
        let (top, others) =
            build_single_col_usage_rows(apps, &icons, &logo, |v| format!("{v:.1}%"));
        assert_eq!(top.len(), TOP_APPS_LIMIT);
        assert_eq!(top[0].name, "app7");
        assert!((top[0].ratio - 1.0).abs() < 1e-4);
        let others = others.unwrap();
        assert_eq!(others.count, 2);
        assert_eq!(others.primary, "3.0%");
        assert_eq!(others.secondary, None);

        // Dual-column disk others keeps read & write sums aligned to their columns.
        let disk_rows: Vec<_> = (1..=6)
            .map(|i| {
                sample_row(
                    i,
                    &format!("io{i}"),
                    0.,
                    0,
                    0.,
                    [i as f64 * 1000., i as f64 * 2000.],
                )
            })
            .collect();
        let disk_apps = aggregate_apps(&disk_rows, 999, |r| {
            (r.io[0].unwrap_or(0.), r.io[1].unwrap_or(0.))
        });
        let (disk_top, disk_others) =
            build_dual_col_usage_rows(disk_apps, &icons, &logo, c::super_rate);
        assert_eq!(disk_top.len(), TOP_APPS_LIMIT);
        let disk_others = disk_others.unwrap();
        assert_eq!(disk_others.count, 1);
        assert_eq!(disk_others.primary, "1 KB/s");
        assert_eq!(disk_others.secondary.as_deref(), Some("2 KB/s"));
    }

    #[test]
    fn estimated_height_covers_all_card_variants_without_clipping_footer() {
        let make_row = |name: &str| UsageRow {
            icon: RowIcon::Glyph("network"),
            name: name.into(),
            count: 1,
            primary: "1 KB/s".into(),
            secondary: Some("2 KB/s".into()),
            ratio: 0.5,
        };
        let base_card = |hero: HeroDisplay,
                         rows: Vec<UsageRow>,
                         others: Option<OthersSummary>,
                         empty_hint: Option<String>| HoverCard {
            target: HoverTarget {
                group: "network".into(),
                device: String::new(),
            },
            icon: "network",
            title: "网络".into(),
            subtitle: "全部网卡".into(),
            hero,
            series: vec![],
            secondary_series: None,
            ceiling: None,
            stats: vec![],
            list_title: "活动接口".into(),
            col_primary: "接收".into(),
            col_secondary: Some("发送".into()),
            rows,
            others,
            empty_hint,
        };
        let net_empty = base_card(
            HeroDisplay::NetworkRates {
                rx_num: "0".into(),
                rx_unit: "KB/s".into(),
                tx_text: "0 KB/s".into(),
            },
            vec![],
            None,
            Some("无网卡".into()),
        );
        assert!(net_empty.estimated_height() >= net_empty.exact_content_height());

        let net_one = base_card(
            HeroDisplay::NetworkRates {
                rx_num: "1".into(),
                rx_unit: "MB/s".into(),
                tx_text: "2 KB/s".into(),
            },
            vec![make_row("eth0")],
            None,
            None,
        );
        assert!(net_one.estimated_height() >= net_one.exact_content_height());

        let full_mem = base_card(
            HeroDisplay::Metric {
                value: "45".into(),
                unit: "%".into(),
                label: "占比".into(),
            },
            (0..5).map(|i| make_row(&format!("app{i}"))).collect(),
            Some(OthersSummary {
                count: 20,
                primary: "1.2 GiB".into(),
                secondary: None,
            }),
            None,
        );
        assert!(full_mem.estimated_height() >= full_mem.exact_content_height());
        assert!(full_mem.estimated_height() <= 500.);
    }

    #[test]
    fn target_maps_to_expected_performance_device_and_history_group() {
        assert_eq!(
            HoverTarget {
                group: "memory".into(),
                device: String::new()
            }
            .to_performance_device(),
            Device::Memory
        );
        assert_eq!(
            HoverTarget {
                group: "gpu".into(),
                device: "card0".into()
            }
            .to_performance_device(),
            Device::Gpu(Some("card0".into()))
        );
        assert_eq!(
            HoverTarget {
                group: "network".into(),
                device: String::new()
            }
            .to_history_group(),
            HistoryGroup::Network
        );
        let _ = Sample::default();
    }
}
