use super::*;
use crate::desktop::theme;
use crate::units::NetworkSpeedUnit;
use gpui::{
    Bounds, DisplayId, MouseMoveEvent, Pixels, Window, WindowBackgroundAppearance, WindowBounds,
    WindowKind, WindowOptions, point, size,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::{
    connection::Connection,
    protocol::{
        shape,
        xproto::{AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, PropMode},
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

const SPARK_GRID_ROW_H: f32 = 30.;
const SPARK_GRID_RATE_H: f32 = 24.;
const STRIP_ROW_H: f32 = 22.;
const SPARK_BAR_ROW_H: f32 = 26.;
const SLIM_BAR_ROW_H: f32 = 24.;
const MICRO_PANEL_TICKS: usize = 12;
const MICRO_PANEL_TICK_W: f32 = 3.;
const MICRO_PANEL_TICK_H: f32 = 5.;
const MICRO_BAR_TICKS: usize = 8;
const MICRO_BAR_TICK_W: f32 = 2.5;
const MICRO_BAR_TICK_H: f32 = 5.;
const MICRO_TICK_GAP: f32 = 1.5;

#[derive(Clone, Copy)]
pub(super) struct OverlayColors {
    pub(super) shell_bg: u32,
    pub(super) shell_border: u32,
    pub(super) hairline: u32,
    pub(super) ink: u32,
    pub(super) muted: u32,
    pub(super) track: u32,
    pub(super) menu_bg: u32,
    pub(super) menu_hover: u32,
    pub(super) net_up: u32,
    pub(super) disk_write: u32,
    pub(super) high_fg: u32,
    pub(super) high_bg: u32,
    pub(super) crit_fg: u32,
    pub(super) crit_bg: u32,
    pub(super) fill_alpha: u8,
    pub(super) spark_fill_alpha: u8,
    pub(super) spark_stroke_alpha: u8,
}

impl OverlayColors {
    /// Returns theme-aware floating overlay palette matching Argus light/dark mode.
    pub(super) fn current() -> Self {
        let p = theme::palette();
        if theme::is_dark() {
            Self {
                shell_bg: 0x161b26f0,
                shell_border: 0xffffff1f,
                hairline: 0xffffff14,
                ink: 0xeef2f8,
                muted: 0x9aa4ba,
                track: 0x2e374a,
                menu_bg: p.card,
                menu_hover: p.menu_hover,
                net_up: p.colors[0],
                disk_write: p.colors[4],
                high_fg: p.amber,
                high_bg: 0x402e12b8,
                crit_fg: p.red,
                crit_bg: 0x481c20c7,
                fill_alpha: 0x28,
                spark_fill_alpha: 0x3d,
                spark_stroke_alpha: 0x99,
            }
        } else {
            Self {
                shell_bg: 0xffffffef,
                shell_border: 0x0f172a1c,
                hairline: 0x0f172a14,
                ink: 0x1e202c,
                muted: 0x5c6178,
                track: 0xe2e8f0,
                menu_bg: p.surface_pill,
                menu_hover: p.row_selected,
                net_up: p.colors[0],
                disk_write: p.colors[4],
                high_fg: 0xd97706,
                high_bg: 0xfef5e4eb,
                crit_fg: 0xdc2626,
                crit_bg: 0xfdececf0,
                fill_alpha: 0x1c,
                spark_fill_alpha: 0x2e,
                spark_stroke_alpha: 0x8c,
            }
        }
    }
}

fn with_alpha(rgb_hex: u32, alpha: u8) -> gpui::Rgba {
    gpui::rgba((rgb_hex << 8) | u32::from(alpha))
}

#[derive(Clone, Copy)]
struct CornerMask {
    tl: bool,
    tr: bool,
    bl: bool,
    br: bool,
    radius: f32,
}

impl CornerMask {
    fn none() -> Self {
        Self {
            tl: false,
            tr: false,
            bl: false,
            br: false,
            radius: 0.,
        }
    }

    fn apply(self, d: gpui::Div) -> gpui::Div {
        if self.radius <= 0. {
            return d;
        }
        let r = px(self.radius);
        d.when(self.tl, |d| d.rounded_tl(r))
            .when(self.tr, |d| d.rounded_tr(r))
            .when(self.bl, |d| d.rounded_bl(r))
            .when(self.br, |d| d.rounded_br(r))
    }

    fn apply_stateful(self, d: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
        if self.radius <= 0. {
            return d;
        }
        let r = px(self.radius);
        d.when(self.tl, |d| d.rounded_tl(r))
            .when(self.tr, |d| d.rounded_tr(r))
            .when(self.bl, |d| d.rounded_bl(r))
            .when(self.br, |d| d.rounded_br(r))
    }
}

#[derive(Clone)]
struct Item {
    metric: Metric,
    name: String,
    reading: Option<c::Reading>,
    history: Vec<f64>,
    board_power_limit: Option<f64>,
    color: u32,
    severity: crate::thresholds::Severity,
    multi_device_rate: bool,
}

struct NativeX11 {
    conn: RustConnection,
    window: u32,
    root: u32,
}

impl NativeX11 {
    fn configure(window: &Window, settings: &Settings) -> Option<Self> {
        let handle = HasWindowHandle::window_handle(window).ok()?.as_raw();
        let id = match handle {
            RawWindowHandle::Xcb(h) => h.window.get(),
            RawWindowHandle::Xlib(h) => u32::try_from(h.window).ok()?,
            _ => return None,
        };
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let atom = |name: &[u8]| {
            conn.intern_atom(false, name)
                .ok()?
                .reply()
                .ok()
                .map(|r| r.atom)
        };
        if let Some(state) = atom(b"_NET_WM_STATE") {
            let mut flags: Vec<_> = [
                atom(b"_NET_WM_STATE_SKIP_TASKBAR"),
                atom(b"_NET_WM_STATE_SKIP_PAGER"),
            ]
            .into_iter()
            .flatten()
            .collect();
            if settings.topmost
                && let Some(above) = atom(b"_NET_WM_STATE_ABOVE")
            {
                flags.push(above);
            }
            let _ = conn.change_property32(PropMode::REPLACE, id, state, AtomEnum::ATOM, &flags);
            for flag in flags {
                let event = ClientMessageEvent::new(32, id, state, [1, flag, 0, 1, 0]);
                let _ = conn.send_event(
                    false,
                    root,
                    EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                    event,
                );
            }
        }
        if settings.click_through {
            let _ = shape::rectangles(
                &conn,
                shape::SO::SET,
                shape::SK::INPUT,
                x11rb::protocol::xproto::ClipOrdering::UNSORTED,
                id,
                0,
                0,
                &[],
            );
        }
        let _ = conn.flush();
        let native = Self {
            conn,
            window: id,
            root,
        };
        native.set_opacity(settings.opacity);
        Some(native)
    }

    fn set_opacity(&self, percent: u8) {
        if let Some(atom) = self
            .conn
            .intern_atom(false, b"_NET_WM_WINDOW_OPACITY")
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| reply.atom)
        {
            let value = (u32::MAX as u64 * u64::from(percent.min(100)) / 100) as u32;
            let _ = self.conn.change_property32(
                PropMode::REPLACE,
                self.window,
                atom,
                AtomEnum::CARDINAL,
                &[value],
            );
            let _ = self.conn.flush();
        }
    }

    fn position(&self, scale: f32) -> Option<[i32; 2]> {
        let reply = self
            .conn
            .translate_coordinates(self.window, self.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        if !reply.same_screen || scale <= 0. {
            return None;
        }
        Some([
            (f32::from(reply.dst_x) / scale).round() as i32,
            (f32::from(reply.dst_y) / scale).round() as i32,
        ])
    }

    fn move_to(&self, position: [i32; 2], scale: f32) {
        let Some(atom) = self
            .conn
            .intern_atom(false, b"_NET_MOVERESIZE_WINDOW")
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| reply.atom)
        else {
            return;
        };
        let event = ClientMessageEvent::new(
            32,
            self.window,
            atom,
            [
                1 | (1 << 8) | (1 << 9) | (1 << 12),
                (position[0] as f32 * scale).round() as i32 as u32,
                (position[1] as f32 * scale).round() as i32 as u32,
                0,
                0,
            ],
        );
        let _ = self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        );
        let _ = self.conn.flush();
    }
}

pub(in crate::desktop) struct Overlay {
    settings: Settings,
    items: Vec<Item>,
    area: Option<Bounds<Pixels>>,
    layout_signature: String,
    monitor: gpui::WeakEntity<Monitor>,
    tray: crate::tray::TrayHandle,
    native: Option<NativeX11>,
    menu: bool,
    menu_prev_pos: Option<[i32; 2]>,
    drag: Option<([i32; 2], [i32; 2])>,
    drag_position: Option<[i32; 2]>,
    last_drag_pointer: Option<[i32; 2]>,
    layer: bool,
    native_moving: bool,
    move_revision: u64,
    generation: u64,
    _bounds_subscription: gpui::Subscription,
}

pub(super) fn group_name(metric: &Metric, sample: &Sample) -> String {
    match metric.group() {
        "cpu" => tr("cpu").into(),
        "memory" => tr("memory").into(),
        "gpu" => {
            let index = sample
                .hw
                .gpus
                .iter()
                .position(|g| g.id == metric.device)
                .unwrap_or(0);
            if sample.hw.gpus.len() > 1 {
                format!("{} {index}", tr("gpu"))
            } else {
                tr("gpu").into()
            }
        }
        "disk" => {
            if sample.hw.disks.len() > 1 {
                format!("{} {}", tr("disk"), metric.device)
            } else {
                tr("disk").into()
            }
        }
        "network" if !metric.device.is_empty() => metric.device.clone(),
        "network" => tr("network").into(),
        "battery" => tr("battery").into(),
        _ => tr("other").into(),
    }
}

fn items(m: &Monitor) -> Vec<Item> {
    let p = theme::palette();
    let dark = theme::is_dark();
    let available = c::available(&m.sample);
    let selected: Vec<_> = m
        .component_settings
        .ordered(&available)
        .into_iter()
        .filter(|k| m.component_settings.selected.contains(k))
        .collect();
    selected
        .iter()
        .map(|metric| {
            let mut name = group_name(metric, &m.sample);
            if selected
                .iter()
                .filter(|k| k.group() == metric.group() && k.device == metric.device)
                .count()
                > 1
            {
                name.push(' ');
                name.push_str(c::metric_label(metric));
            }
            let same_rate_group = matches!(metric.kind.as_str(), "network.rate" | "disk.rate")
                && selected.iter().filter(|k| k.kind == metric.kind).count() > 1;
            let default = match metric.group() {
                "cpu" => p.colors[0],
                "memory" => p.colors[1],
                "gpu" => p.colors[4],
                "disk" => p.colors[2],
                "network" => p.colors[3],
                "battery" => {
                    if dark {
                        0x9bd12c
                    } else {
                        0x7ba415
                    }
                }
                _ => p.ink,
            };
            let color = if m.component_settings.custom_colors {
                m.component_settings
                    .colors
                    .get(metric.group())
                    .copied()
                    .unwrap_or(default)
            } else {
                default
            };
            Item {
                metric: metric.clone(),
                name,
                color,
                severity: m.threshold_tracker.metric_severity(metric),
                reading: c::reading(metric, &m.sample),
                board_power_limit: if metric.kind == "gpu.power" {
                    m.sample
                        .hw
                        .gpus
                        .iter()
                        .find(|g| g.id == metric.device)
                        .and_then(|g| g.board_power_limit)
                } else {
                    None
                },
                history: m
                    .component_history
                    .iter()
                    .filter_map(|s| s.get(metric).copied())
                    .collect(),
                multi_device_rate: same_rate_group,
            }
        })
        .collect()
}

fn is_dual_rate(item: &Item) -> bool {
    item.reading.as_ref().is_some_and(|r| r.rates.is_some())
        || matches!(item.metric.kind.as_str(), "network.rate" | "disk.rate")
}

fn rate_device_prefix(item: &Item) -> Option<String> {
    if !item.multi_device_rate {
        return None;
    }
    if !item.metric.device.is_empty() {
        Some(item.metric.device.clone())
    } else {
        Some(item.name.clone())
    }
}

fn compact_rate_text(bytes_per_sec: f64, is_network: bool) -> String {
    let raw = if is_network {
        crate::units::format_network_rate(bytes_per_sec)
    } else {
        crate::units::format_byte_rate(bytes_per_sec)
    };
    let mut parts = raw.split_whitespace();
    let num = parts.next().unwrap_or("0");
    let unit = parts.next().unwrap_or("");
    let short_unit = match unit {
        "B/s" => "B",
        "KB/s" | "KiB/s" => "K",
        "MB/s" | "MiB/s" => "M",
        "GB/s" | "GiB/s" => "G",
        "TB/s" | "TiB/s" => "T",
        "bps" => "b",
        "Kbps" => "Kb",
        "Mbps" => "Mb",
        "Gbps" => "Gb",
        "Tbps" => "Tb",
        other => other,
    };
    format!("{num}{short_unit}")
}

fn compact_uptime(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return "—".into();
    }
    if let Some((days, hms)) = trimmed.split_once("d ")
        && let Some((hours, _)) = hms.split_once(':')
    {
        return format!("{days}d {hours}h");
    }
    let parts: Vec<_> = trimmed.split(':').collect();
    if parts.len() == 3 {
        return format!("{}:{}", parts[0], parts[1]);
    }
    trimmed.to_owned()
}

fn compact_value_text(item: &Item) -> String {
    let Some(reading) = &item.reading else {
        return "—".into();
    };
    if let Some((a, b)) = reading.rates {
        let is_net = item.metric.group() == "network";
        let (p1, p2) = if is_net { ("↓", "↑") } else { ("R", "W") };
        return format!(
            "{p1}{} {p2}{}",
            compact_rate_text(a, is_net),
            compact_rate_text(b, is_net)
        );
    }
    if item.metric.kind == "other.uptime" {
        return compact_uptime(&reading.text);
    }
    let text = reading.text.as_str();
    if let Some(v) = text.strip_suffix(" °C") {
        format!("{v}°")
    } else if let Some(v) = text.strip_suffix(" W") {
        format!("{v}W")
    } else if let Some(v) = text.strip_suffix(" MHz") {
        format!("{v}MHz")
    } else if let Some(v) = text.strip_suffix(" RPM") {
        format!("{v}RPM")
    } else if let Some(v) = text
        .strip_suffix(" GB")
        .or_else(|| text.strip_suffix(" GiB"))
    {
        format!("{v}G")
    } else {
        text.to_owned()
    }
}

struct DualRateView {
    sym_a: &'static str,
    text_a: String,
    frac_a: f64,
    sym_b: &'static str,
    text_b: String,
    frac_b: f64,
    color_a: u32,
    color_b: u32,
}

fn dual_rate_view(item: &Item, c: OverlayColors, base_color: u32) -> Option<DualRateView> {
    let is_net = item.metric.group() == "network";
    let (a, b) = item.reading.as_ref().and_then(|r| r.rates)?;
    let peak = item
        .history
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold((a + b).max(64_000.), f64::max);
    let frac = |v: f64| {
        if v.is_finite() && v > 0. {
            (v / peak).clamp(0.10, 1.0)
        } else {
            0.0
        }
    };
    let (sym_a, sym_b, color_b) = if is_net {
        ("↓", "↑", c.net_up)
    } else {
        ("R", "W", c.disk_write)
    };
    Some(DualRateView {
        sym_a,
        text_a: compact_rate_text(a, is_net),
        frac_a: frac(a),
        sym_b,
        text_b: compact_rate_text(b, is_net),
        frac_b: frac(b),
        color_a: base_color,
        color_b,
    })
}

fn compact_text_width(text: &str) -> f32 {
    text.chars()
        .map(|ch| if ch.is_ascii() { 7.2 } else { 12.2 })
        .sum()
}

fn dual_rate_uses_bits(item: &Item) -> bool {
    item.metric.group() == "network"
        && crate::units::network_speed_unit() == NetworkSpeedUnit::BitsPerSecond
}

fn stable_value_reserve(item: &Item) -> f32 {
    if is_dual_rate(item) {
        return if dual_rate_uses_bits(item) {
            compact_text_width("↓999.9Mb ↑999.9Mb") + 6.
        } else {
            compact_text_width("↓999.9M ↑999.9M") + 6.
        };
    }
    match item.metric.kind.as_str() {
        "cpu.usage" | "memory.usage" | "gpu.usage" | "disk.active" | "battery.charge" => {
            compact_text_width("100%")
        }
        "cpu.temperature" | "gpu.temperature" | "disk.temperature" => compact_text_width("99°"),
        "cpu.power" | "gpu.power" => compact_text_width("199W"),
        "cpu.frequency" | "gpu.frequency" => compact_text_width("5400MHz"),
        "memory.used" | "gpu.vram" => compact_text_width("64.0G"),
        "gpu.fan" => compact_text_width("3200RPM"),
        "other.uptime" => compact_text_width("99d 23h"),
        _ => compact_text_width(&compact_value_text(item)).max(compact_text_width("100%")),
    }
}

enum SparkRow {
    Pair(usize, usize),
    Single(usize),
    DualRate(usize),
}

fn spark_rows(items: &[Item]) -> Vec<SparkRow> {
    let mut rows = Vec::new();
    let mut pending: Option<usize> = None;
    for (idx, item) in items.iter().enumerate() {
        if is_dual_rate(item) {
            if let Some(prev) = pending.take() {
                rows.push(SparkRow::Single(prev));
            }
            rows.push(SparkRow::DualRate(idx));
        } else if let Some(prev) = pending.take() {
            rows.push(SparkRow::Pair(prev, idx));
        } else {
            pending = Some(idx);
        }
    }
    if let Some(prev) = pending {
        rows.push(SparkRow::Single(prev));
    }
    rows
}

fn micro_panel_columns(items: &[Item]) -> (f32, f32, f32) {
    let label_w = items
        .iter()
        .map(|item| 6. + compact_text_width(&item.name))
        .fold(34.0_f32, f32::max)
        .clamp(34., 84.);
    let val_w = items
        .iter()
        .filter(|item| !is_dual_rate(item))
        .map(stable_value_reserve)
        .fold(34.0_f32, f32::max)
        .clamp(34., 72.);
    let ticks_w = MICRO_PANEL_TICKS as f32 * MICRO_PANEL_TICK_W
        + (MICRO_PANEL_TICKS - 1) as f32 * MICRO_TICK_GAP;
    let regular_w = 16. + label_w + 6. + ticks_w + 6. + val_w + 2.;
    let rate_w = items
        .iter()
        .filter(|item| is_dual_rate(item))
        .map(|item| 16. + label_w + 6. + stable_value_reserve(item) + 2.)
        .fold(0.0_f32, f32::max);
    let total_w = regular_w.max(rate_w).clamp(158., 280.);
    (label_w, val_w, total_w)
}

fn bar_item_width(item: &Item, style: Style) -> f32 {
    let val_w = stable_value_reserve(item);
    let name_w = compact_text_width(&item.name);
    if is_dual_rate(item) {
        let prefix = rate_device_prefix(item).map_or(0., |p| compact_text_width(&p) + 6.);
        return (17. + prefix + val_w).clamp(108., 260.);
    }
    match style {
        Style::SparkGrid => (17. + 9. + name_w + 6. + val_w).clamp(72., 210.),
        Style::FillStrip => (17. + name_w + 6. + val_w).clamp(66., 210.),
        Style::MicroMeter => {
            let ticks_w = MICRO_BAR_TICKS as f32 * MICRO_BAR_TICK_W
                + (MICRO_BAR_TICKS - 1) as f32 * MICRO_TICK_GAP;
            (17. + 6. + name_w + 6. + ticks_w + 6. + val_w).clamp(104., 240.)
        }
    }
}

fn bar_row_height(style: Style) -> f32 {
    match style {
        Style::SparkGrid => SPARK_BAR_ROW_H,
        Style::FillStrip | Style::MicroMeter => SLIM_BAR_ROW_H,
    }
}

fn dimensions_with_max_width(settings: &Settings, items: &[Item], max_width: f32) -> (f32, f32) {
    let max_width = max_width.clamp(120., 960.);
    let count = items.len();
    if count == 0 {
        return (156.0_f32.min(max_width), 40.);
    }
    match (settings.layout, settings.style) {
        (Layout::Bar, style) => {
            let pill_pad = if style == Style::MicroMeter { 8. } else { 0. };
            let widths: Vec<_> = items
                .iter()
                .map(|item| bar_item_width(item, style))
                .collect();
            let width = (widths.iter().sum::<f32>() + pill_pad + 2.).clamp(120., max_width);
            let inner_limit = (width - pill_pad - 2.).max(1.);
            let mut rows = 1usize;
            let mut used = 0.;
            for w in widths {
                if used > 0. && used + w > inner_limit {
                    rows += 1;
                    used = 0.;
                }
                used += w;
            }
            let row_h = bar_row_height(style);
            let dividers = rows.saturating_sub(1) as f32;
            (width, rows as f32 * row_h + dividers + 2.)
        }
        (Layout::Panel, Style::SparkGrid) => {
            let rows = spark_rows(items);
            let mut half_w = 81.0_f32;
            for item in items {
                let needed = if is_dual_rate(item) {
                    let prefix =
                        rate_device_prefix(item).map_or(0., |p| compact_text_width(&p) + 4.);
                    let half_rate = if dual_rate_uses_bits(item) {
                        compact_text_width("↓999.9Mb")
                    } else {
                        compact_text_width("↓999.9M")
                    };
                    14. + prefix + half_rate
                } else {
                    12. + 7. + compact_text_width(&item.name) + 6. + stable_value_reserve(item)
                };
                half_w = half_w.max(needed);
            }
            let width = (half_w.clamp(81., 136.) * 2. + 3.).min(max_width).round();
            let row_sum: f32 = rows
                .iter()
                .map(|row| match row {
                    SparkRow::DualRate(_) => SPARK_GRID_RATE_H,
                    SparkRow::Pair(_, _) | SparkRow::Single(_) => SPARK_GRID_ROW_H,
                })
                .sum();
            let dividers = rows.len().saturating_sub(1) as f32;
            (width, row_sum + dividers + 2.)
        }
        (Layout::Panel, Style::FillStrip) => {
            let mut width = 140.0_f32;
            for item in items {
                let needed = if is_dual_rate(item) {
                    let prefix =
                        rate_device_prefix(item).map_or(0., |p| compact_text_width(&p) + 6.);
                    18. + prefix + stable_value_reserve(item)
                } else {
                    18. + compact_text_width(&item.name) + 12. + stable_value_reserve(item)
                };
                width = width.max(needed);
            }
            (
                width.clamp(140., 244.).min(max_width).round(),
                count as f32 * STRIP_ROW_H + 2.,
            )
        }
        (Layout::Panel, Style::MicroMeter) => {
            let (_, _, total_w) = micro_panel_columns(items);
            (
                total_w.min(max_width).round(),
                count as f32 * STRIP_ROW_H + 2.,
            )
        }
    }
}

#[cfg(test)]
fn dimensions(settings: &Settings, items: &[Item]) -> (f32, f32) {
    dimensions_with_max_width(settings, items, 960.)
}

fn menu_layout(layout: Layout, area: Option<Bounds<Pixels>>) -> (gpui::Size<Pixels>, bool) {
    let max_label = ["open", "edit", "hide"]
        .into_iter()
        .map(|k| compact_text_width(tr(k)))
        .fold(96.0_f32, f32::max);
    let available = area.map_or(f32::INFINITY, |a| (f32::from(a.size.width) - 16.).max(80.));
    let width = (max_label + 32.).clamp(136., 260.);
    // Each button needs its own padding. Fall back to a column on narrow screens.
    let row_width = (width - 12.) * 3. + 18.;
    let row = layout == Layout::Bar && row_width <= available;
    let width = if row { row_width } else { width.min(available) };
    let height: f32 = if row { 38. } else { 96. };
    let height = height.min(area.map_or(height, |a| f32::from(a.size.height).max(40.)));
    (size(px(width), px(height)), row)
}

// X11 displays exposed by GPUI describe an X screen, which may contain several monitors.
fn x11_monitor_area(scale: f32) -> Option<Bounds<Pixels>> {
    use x11rb::protocol::randr;
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(screen)?.root;
    let monitors = randr::get_monitors(&conn, root, true)
        .ok()?
        .reply()
        .ok()?
        .monitors;
    let pointer = conn.query_pointer(root).ok()?.reply().ok();
    let monitor = pointer
        .as_ref()
        .and_then(|p| {
            monitors.iter().find(|m| {
                let x = i32::from(p.root_x);
                let y = i32::from(p.root_y);
                x >= i32::from(m.x)
                    && x < i32::from(m.x) + i32::from(m.width)
                    && y >= i32::from(m.y)
                    && y < i32::from(m.y) + i32::from(m.height)
            })
        })
        .or_else(|| monitors.iter().find(|m| m.primary))
        .or_else(|| monitors.first())?;
    if scale <= 0. || monitor.width == 0 || monitor.height == 0 {
        return None;
    }
    Some(Bounds::new(
        point(
            px(f32::from(monitor.x) / scale),
            px(f32::from(monitor.y) / scale),
        ),
        size(
            px(f32::from(monitor.width) / scale),
            px(f32::from(monitor.height) / scale),
        ),
    ))
}

fn screen_area(
    cx: &gpui::App,
    wayland: bool,
    layer: bool,
) -> Option<(Option<DisplayId>, Bounds<Pixels>)> {
    let display = cx
        .active_display()
        .or_else(|| cx.primary_display())
        .or_else(|| {
            cx.displays().into_iter().min_by(|a, b| {
                let a = a.bounds().origin;
                let b = b.bounds().origin;
                f32::from(a.x)
                    .total_cmp(&f32::from(b.x))
                    .then_with(|| f32::from(a.y).total_cmp(&f32::from(b.y)))
            })
        })?;
    let bounds = display.bounds();
    let mut area = display.visible_bounds();
    if !wayland {
        let scale = x11rb::connect(None)
            .ok()
            .and_then(|(conn, screen)| {
                let physical = conn.setup().roots.get(screen)?.width_in_pixels;
                let logical = f32::from(bounds.size.width);
                (logical > 0.).then_some(f32::from(physical) / logical)
            })
            .unwrap_or(1.);
        area = x11_monitor_area(scale).unwrap_or(area);
    } else if layer {
        // Layer-shell margins are relative to the selected output.
        area.origin.x -= bounds.origin.x;
        area.origin.y -= bounds.origin.y;
    }
    Some((Some(display.id()), area))
}

fn right_center(area: Bounds<Pixels>, width: f32, height: f32) -> [i32; 2] {
    let left = f32::from(area.origin.x);
    let top = f32::from(area.origin.y);
    let available_width = f32::from(area.size.width);
    let available_height = f32::from(area.size.height);
    let x = left + (available_width - width - 16.).max(0.);
    let y = top + ((available_height - height) / 2.).max(0.);
    [x.round() as i32, y.round() as i32]
}

fn window_size(
    settings: &Settings,
    data: &[Item],
    area: Option<Bounds<Pixels>>,
) -> gpui::Size<Pixels> {
    let max_width = area.map_or(960., |a| (f32::from(a.size.width) - 32.).clamp(120., 960.));
    let (width, height) = dimensions_with_max_width(settings, data, max_width);
    let width = width
        .min(1000.)
        .min(area.map_or(1000., |a| (f32::from(a.size.width) - 32.).max(1.)));
    let height = height
        .clamp(24., 800.)
        .min(area.map_or(800., |a| f32::from(a.size.height).max(1.)));
    size(px(width), px(height))
}

fn layout_signature(settings: &Settings, data: &[Item]) -> String {
    let net_bits = crate::units::network_speed_unit() == NetworkSpeedUnit::BitsPerSecond;
    serde_json::to_string(&(
        settings.layout,
        settings.auto_snap,
        settings.style,
        net_bits,
        data.iter()
            .map(|i| (&i.metric, &i.name, is_dual_rate(i), i.multi_device_rate))
            .collect::<Vec<_>>(),
    ))
    .unwrap_or_default()
}

fn snap_position(pos: [i32; 2], area: Bounds<Pixels>, size: gpui::Size<Pixels>) -> [i32; 2] {
    let left = f32::from(area.origin.x);
    let top = f32::from(area.origin.y);
    let right = left + (f32::from(area.size.width) - f32::from(size.width)).max(0.);
    let bottom = top + (f32::from(area.size.height) - f32::from(size.height)).max(0.);
    let x = pos[0] as f32;
    let edge = if x - left <= right - x { left } else { right };
    [
        edge.round() as i32,
        (pos[1] as f32).clamp(top, bottom).round() as i32,
    ]
}

fn fit_position(position: [i32; 2], area: Bounds<Pixels>, size: gpui::Size<Pixels>) -> [i32; 2] {
    let left = f32::from(area.origin.x);
    let top = f32::from(area.origin.y);
    let right = left + f32::from(area.size.width);
    let bottom = top + f32::from(area.size.height);
    // An X11 window may have been dragged onto a different monitor.
    if (position[0] as f32) < left
        || (position[0] as f32) >= right
        || (position[1] as f32) < top
        || (position[1] as f32) >= bottom
    {
        return position;
    }
    [
        (if position[0] as f32 + f32::from(size.width) > right {
            right - f32::from(size.width) - 16.
        } else {
            position[0] as f32
        })
        .clamp(left, (right - f32::from(size.width)).max(left))
        .round() as i32,
        (position[1] as f32)
            .clamp(top, (bottom - f32::from(size.height)).max(top))
            .round() as i32,
    ]
}

fn window_signature(s: &Settings) -> String {
    serde_json::to_string(&(s.topmost, s.click_through)).unwrap_or_default()
}

impl Monitor {
    pub(in crate::desktop) fn update_overlay(&mut self, cx: &mut Context<Self>) {
        if !self.component_settings.desktop {
            self.overlay_generation = self.overlay_generation.wrapping_add(1);
            self.overlay_position_pending = true;
            self.overlay_area = None;
            if let Some(handle) = self.overlay.take() {
                if !self.window_open {
                    self.background_trim_pending = Some(std::time::Instant::now());
                }
                let _ = handle.update(cx, |_, w, _| w.remove_window());
            }
            self.overlay_signature.clear();
            return;
        }
        let data = items(self);
        let s = &self.component_settings;
        let signature = window_signature(s);
        let layout = layout_signature(s, &data);
        if self.overlay_signature == signature {
            if let Some(handle) = self.overlay {
                let settings = s.clone();
                let area = self.overlay_area.map(|(_, area)| area);
                let size = window_size(s, &data, area);
                let adjusted = handle.update(cx, |overlay, window, cx| {
                    if overlay.settings.opacity != settings.opacity
                        && let Some(native) = &overlay.native
                    {
                        native.set_opacity(settings.opacity);
                    }
                    if overlay.menu
                        && (overlay.settings.layout != settings.layout
                            || overlay.settings.auto_snap != settings.auto_snap
                            || overlay.area != area)
                    {
                        overlay.toggle_menu(false, window);
                    }
                    overlay.area = area;
                    let mut adjusted = None;
                    if overlay.layout_signature != layout {
                        overlay.layout_signature = layout;
                        overlay.native_moving = false;
                        if !overlay.menu {
                            let scale = window.scale_factor();
                            let position = overlay
                                .native
                                .as_ref()
                                .and_then(|n| n.position(scale))
                                .unwrap_or(overlay.settings.position);
                            if let Some(area) = area {
                                let fitted = if settings.auto_snap {
                                    snap_position(position, area, size)
                                } else {
                                    fit_position(position, area, size)
                                };
                                if fitted != position {
                                    let moved = if let Some(native) = &overlay.native {
                                        native.move_to(fitted, scale);
                                        true
                                    } else {
                                        window.set_layer_shell_position(point(
                                            px(fitted[0] as f32),
                                            px(fitted[1] as f32),
                                        ))
                                    };
                                    if moved {
                                        adjusted = Some(fitted);
                                    }
                                }
                            }
                            window.resize(size);
                        }
                    }
                    let position = adjusted.unwrap_or(overlay.settings.position);
                    overlay.settings = settings;
                    overlay.settings.position = position;
                    overlay.items = data;
                    cx.notify();
                    adjusted
                });
                if let Ok(Some(position)) = adjusted {
                    self.component_settings.position = position;
                    self.components_ui.error = self.component_settings.save().is_err();
                }
            }
            return;
        }
        self.overlay_signature = signature;
        self.overlay_generation = self.overlay_generation.wrapping_add(1);
        let generation = self.overlay_generation;
        if let Some(handle) = self.overlay.take() {
            let _ = handle.update(cx, |_, w, _| w.remove_window());
        }
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
        let layer = wayland && !self.overlay_fallback;
        if self.overlay_area.is_none() {
            self.overlay_area = screen_area(cx, wayland, layer);
        }
        let area = self.overlay_area.map(|(_, area)| area);
        let size = window_size(&self.component_settings, &data, area);
        if let Some(area) = area {
            if self.component_settings.auto_snap {
                let pos = snap_position(self.component_settings.position, area, size);
                if self.component_settings.position != pos {
                    self.component_settings.position = pos;
                    self.components_ui.error = self.component_settings.save().is_err();
                }
                self.overlay_position_pending = false;
            } else if self.overlay_position_pending {
                self.component_settings.position =
                    right_center(area, f32::from(size.width), f32::from(size.height));
                self.overlay_position_pending = false;
            }
        }
        let settings = self.component_settings.clone();
        let mut options = WindowOptions {
            display_id: self.overlay_area.and_then(|(id, _)| id),
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(
                    px(settings.position[0] as f32),
                    px(settings.position[1] as f32),
                ),
                size,
            ))),
            titlebar: None,
            focus: false,
            is_resizable: false,
            is_minimizable: false,
            window_decorations: Some(gpui::WindowDecorations::Client),
            window_background: WindowBackgroundAppearance::Transparent,
            app_id: Some(crate::tray::APP_ID.to_owned()),
            ..Default::default()
        };
        if layer {
            use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
            options.kind = WindowKind::LayerShell(LayerShellOptions {
                namespace: "argus-desktop-monitor".into(),
                layer: if settings.topmost {
                    Layer::Overlay
                } else {
                    Layer::Bottom
                },
                anchor: Anchor::TOP | Anchor::LEFT,
                margin: Some((
                    px(settings.position[1] as f32),
                    px(0.),
                    px(0.),
                    px(settings.position[0] as f32),
                )),
                keyboard_interactivity: KeyboardInteractivity::None,
                ..Default::default()
            });
        }
        let monitor = cx.weak_entity();
        let tray = self.tray.clone();
        let opening = cx.open_window(options, move |window, cx| {
            let native = NativeX11::configure(window, &settings);
            if native.is_none() {
                if settings.click_through {
                    window.set_input_region(Some(&[]));
                } else {
                    window.set_input_region(None);
                }
            }
            window.set_window_title("Argus Monitor");
            cx.new(|cx: &mut Context<Overlay>| {
                let subscription = cx.observe_window_bounds(window, |this, window, cx| {
                    if !this.native_moving || this.settings.auto_snap {
                        return;
                    }
                    let origin = window.bounds().origin;
                    let fallback = [
                        f32::from(origin.x).round() as i32,
                        f32::from(origin.y).round() as i32,
                    ];
                    let scale = window.scale_factor();
                    this.move_revision = this.move_revision.wrapping_add(1);
                    let revision = this.move_revision;
                    cx.spawn(async move |view, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(300))
                            .await;
                        let _ = view.update(cx, |this, cx| {
                            if this.move_revision != revision {
                                return;
                            }
                            let pos = this
                                .native
                                .as_ref()
                                .and_then(|native| native.position(scale))
                                .unwrap_or(fallback);
                            this.settings.position = pos;
                            this.save_position(pos, cx);
                        });
                    })
                    .detach();
                });
                Overlay {
                    settings,
                    items: data,
                    area,
                    layout_signature: layout,
                    monitor,
                    tray,
                    native,
                    menu: false,
                    menu_prev_pos: None,
                    drag: None,
                    drag_position: None,
                    last_drag_pointer: None,
                    layer,
                    native_moving: false,
                    move_revision: 0,
                    generation,
                    _bounds_subscription: subscription,
                }
            })
        });
        cx.spawn(async move |view, cx| {
            let result = opening.await;
            let _ = view.update(cx, |this, cx| {
                if generation != this.overlay_generation || !this.component_settings.desktop {
                    if let Ok(handle) = result {
                        let _ = handle.update(cx, |_, w, _| w.remove_window());
                    }
                    return;
                }
                match result {
                    Ok(handle) => {
                        this.overlay = Some(handle);
                        this.components_ui.overlay_error = false;
                        // Settings may have changed while the window was opening.
                        this.update_overlay(cx);
                    }
                    Err(err) => {
                        eprintln!("{}: {err}", tr("overlayError"));
                        if layer {
                            this.overlay_fallback = true;
                            this.overlay_area = None;
                            this.overlay_position_pending = true;
                            this.overlay_signature.clear();
                            this.update_overlay(cx);
                        } else {
                            this.components_ui.overlay_error = true;
                            cx.notify();
                        }
                    }
                }
            });
        })
        .detach();
    }
}

/// Computes the normalization ceiling for a metric's background sparkline.
fn sparkline_limit(item: &Item) -> Option<f64> {
    if item.metric.kind == "gpu.power" {
        // A short idle history is not a useful scale when the driver omits the power cap.
        return Some(
            item.board_power_limit
                .filter(|w| w.is_finite() && *w > 0.)
                .unwrap_or_else(|| {
                    item.history
                        .iter()
                        .copied()
                        .chain(item.reading.iter().map(|r| r.value))
                        .filter(|v| v.is_finite())
                        .fold(150., f64::max)
                }),
        );
    }
    if item.metric.kind == "gpu.vram" {
        if let Some(reading) = &item.reading
            && let Some(frac) = reading.fraction
            && frac > 1e-6
            && reading.value.is_finite()
        {
            return Some((reading.value / frac).max(1.));
        }
        return None;
    }
    if item.reading.as_ref().and_then(|r| r.fraction).is_some()
        || item.metric.kind.ends_with("temperature")
    {
        Some(100.)
    } else {
        None
    }
}

/// Renders a smooth full-bleed background sparkline with rounded bottom corners.
pub(super) fn bg_sparkline(
    values: &[f64],
    color: u32,
    limit: Option<f64>,
    fill_alpha: u8,
    stroke_alpha: u8,
    bottom_radii: (f32, f32),
) -> gpui::Div {
    let values: Vec<_> = values
        .iter()
        .rev()
        .take(30)
        .copied()
        .filter(|v| v.is_finite())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let max_val = limit.unwrap_or_else(|| values.iter().copied().fold(1., f64::max).max(1.));
    div().size_full().child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let width = f32::from(bounds.size.width);
                let height = f32::from(bounds.size.height);
                if width <= 2. || height <= 2. || values.is_empty() {
                    return;
                }
                let r_bl = bottom_radii.0.clamp(0., (width * 0.45).min(height * 0.45));
                let r_br = bottom_radii.1.clamp(0., (width * 0.45).min(height * 0.45));
                let top_pad = (height * 0.22).max(3.);
                let bottom_pad = (r_bl.max(r_br) * 0.35).max(1.5);
                let usable_h = (height - top_pad - bottom_pad).max(1.);
                let samples: Vec<_> = if values.len() == 1 {
                    vec![(0.0_f32, values[0]), (1.0_f32, values[0])]
                } else {
                    values
                        .iter()
                        .enumerate()
                        .map(|(i, v)| (i as f32 / (values.len() - 1) as f32, *v))
                        .collect()
                };
                let pts: Vec<_> = samples
                    .iter()
                    .map(|(x, value)| {
                        let norm = (*value / max_val).clamp(0., 1.) as f32;
                        point(
                            bounds.origin.x + px(*x * width),
                            bounds.origin.y + px(top_pad + (1. - norm) * usable_h),
                        )
                    })
                    .collect();
                let mut line = gpui::PathBuilder::stroke(px(1.25));
                let mut area = gpui::PathBuilder::fill();
                let left_x = bounds.origin.x;
                let right_x = bounds.origin.x + px(width);
                let bottom_y = bounds.origin.y + px(height);
                line.move_to(pts[0]);
                if r_bl > 0. {
                    area.move_to(point(left_x + px(r_bl), bottom_y));
                    area.curve_to(point(left_x, bottom_y - px(r_bl)), point(left_x, bottom_y));
                } else {
                    area.move_to(point(left_x, bottom_y));
                }
                area.line_to(pts[0]);
                for pair in pts.windows(2) {
                    let (p0, p1) = (pair[0], pair[1]);
                    let cx = px((f32::from(p0.x) + f32::from(p1.x)) * 0.5);
                    let c1 = point(cx, p0.y);
                    let c2 = point(cx, p1.y);
                    line.cubic_bezier_to(p1, c1, c2);
                    area.cubic_bezier_to(p1, c1, c2);
                }
                if r_br > 0. {
                    area.line_to(point(right_x, bottom_y - px(r_br)));
                    area.curve_to(
                        point(right_x - px(r_br), bottom_y),
                        point(right_x, bottom_y),
                    );
                } else {
                    area.line_to(point(right_x, bottom_y));
                }
                area.close();
                if let Ok(path) = area.build() {
                    window.paint_path(path, with_alpha(color, fill_alpha));
                }
                if let Ok(path) = line.build() {
                    window.paint_path(path, with_alpha(color, stroke_alpha));
                }
            },
        )
        .size_full(),
    )
}

/// Renders compact segmented micro-ticks with progressive intensity on active blocks.
pub(super) fn micro_ticks(
    fraction: f64,
    count: usize,
    color: u32,
    track: u32,
    seg_w: f32,
    seg_h: f32,
    gap: f32,
) -> gpui::Div {
    let clamped = if fraction.is_finite() {
        fraction.clamp(0., 1.)
    } else {
        0.
    };
    let filled = (clamped * count as f64).round() as usize;
    let mut row = horizontal().items_center().gap(px(gap)).flex_shrink_0();
    for i in 0..count {
        let block = div()
            .w(px(seg_w))
            .h(px(seg_h))
            .rounded(px(1.))
            .flex_shrink_0();
        let block = if i < filled {
            let intensity = 0.65 + 0.35 * ((i + 1) as f32 / filled.max(1) as f32);
            let alpha = (intensity * 255.).round().clamp(0., 255.) as u8;
            block.bg(with_alpha(color, alpha))
        } else {
            block.bg(rgb(track))
        };
        row = row.child(block);
    }
    row
}

fn metric_fraction(item: &Item) -> f64 {
    let Some(reading) = &item.reading else {
        return 0.;
    };
    if let Some(fraction) = reading.fraction {
        return fraction.clamp(0., 1.);
    }
    let limit = if let Some(limit) = sparkline_limit(item) {
        limit
    } else {
        item.history
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold(reading.value.max(1.), f64::max)
    };
    (reading.value / limit).clamp(0., 1.)
}

fn alert_visual(severity: crate::thresholds::Severity, c: OverlayColors) -> Option<(u32, u32)> {
    match severity {
        crate::thresholds::Severity::High => Some((c.high_fg, c.high_bg)),
        crate::thresholds::Severity::Critical => Some((c.crit_fg, c.crit_bg)),
        crate::thresholds::Severity::Normal => None,
    }
}

impl Overlay {
    fn move_window(&self, pos: [i32; 2], window: &mut Window) {
        let scale = window.scale_factor();
        if let Some(native) = &self.native {
            native.move_to(pos, scale);
        } else {
            let _ = window.set_layer_shell_position(point(px(pos[0] as f32), px(pos[1] as f32)));
        }
    }

    fn toggle_menu(&mut self, open: bool, window: &mut Window) {
        if self.menu == open {
            return;
        }
        self.menu = open;
        self.drag = None;
        self.native_moving = false;
        if open {
            let scale = window.scale_factor();
            let current_pos = self
                .native
                .as_ref()
                .and_then(|n| n.position(scale))
                .unwrap_or(self.settings.position);
            self.menu_prev_pos = Some(current_pos);
            let (size, _) = menu_layout(self.settings.layout, self.area);
            if let Some(area) = self.area {
                let fitted = fit_position(current_pos, area, size);
                if fitted != current_pos {
                    self.move_window(fitted, window);
                }
            }
            window.resize(size);
        } else {
            let size = window_size(&self.settings, &self.items, self.area);
            window.resize(size);
            if let Some(prev) = self.menu_prev_pos.take() {
                let target = self
                    .area
                    .map_or(prev, |area| fit_position(prev, area, size));
                self.move_window(target, window);
            }
        }
    }

    fn drag_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let Some((start, origin)) = self.drag else {
            return;
        };
        let pointer = [
            f32::from(event.position.x).round() as i32,
            f32::from(event.position.y).round() as i32,
        ];
        if self.last_drag_pointer == Some(pointer) {
            return;
        }
        let delta = [pointer[0] - start[0], pointer[1] - start[1]];
        if delta[0].abs() + delta[1].abs() < 3 && self.drag_position.is_none() {
            return;
        }
        self.last_drag_pointer = Some(pointer);
        if self.native.is_some() {
            self.drag = None;
            self.native_moving = true;
            window.start_window_move();
            // The X11 window manager grabs the pointer and may consume the release event.
            if self.settings.auto_snap {
                let scale = window.scale_factor();
                self.move_revision = self.move_revision.wrapping_add(1);
                let revision = self.move_revision;
                cx.spawn(async move |view, cx| {
                    loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(60))
                            .await;
                        let waiting = view.update(cx, |this, cx| {
                            if !this.native_moving || this.move_revision != revision {
                                return false;
                            }
                            let Some(native) = &this.native else {
                                return false;
                            };
                            if native
                                .conn
                                .query_pointer(native.root)
                                .ok()
                                .and_then(|c| c.reply().ok())
                                .is_some_and(|p| {
                                    p.mask
                                        .contains(x11rb::protocol::xproto::KeyButMask::BUTTON1)
                                })
                            {
                                return true;
                            }
                            this.native_moving = false;
                            if let Some(pos) = native.position(scale) {
                                this.area = x11_monitor_area(scale).or(this.area);
                                let target = this.snap_target(pos);
                                native.move_to(target, scale);
                                this.settings.position = target;
                                this.save_position(target, cx);
                            }
                            false
                        });
                        if !matches!(waiting, Ok(true)) {
                            break;
                        }
                    }
                })
                .detach();
            }
        } else if self.layer {
            let current = self.drag_position.unwrap_or(origin);
            let pos = [
                (current[0] + delta[0]).max(0),
                (current[1] + delta[1]).max(0),
            ];
            if window.set_layer_shell_position(point(px(pos[0] as f32), px(pos[1] as f32))) {
                self.drag_position = Some(pos);
            }
        } else {
            self.drag_position =
                Some([(origin[0] + delta[0]).max(0), (origin[1] + delta[1]).max(0)]);
        }
    }

    fn snap_target(&self, pos: [i32; 2]) -> [i32; 2] {
        if self.settings.auto_snap
            && let Some(area) = self.area
        {
            return snap_position(
                pos,
                area,
                window_size(&self.settings, &self.items, self.area),
            );
        }
        pos
    }

    fn finish_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drag = None;
        self.last_drag_pointer = None;
        if let Some(raw) = self.drag_position.take() {
            let pos = self.snap_target(raw);
            if self.layer && pos != raw {
                self.move_window(pos, window);
            }
            self.save_position(pos, cx);
            self.settings.position = pos;
            if !self.layer
                && let Some(monitor) = self.monitor.upgrade()
            {
                let generation = self.generation;
                cx.defer(move |cx| {
                    monitor.update(cx, |m, cx| {
                        if m.overlay_generation == generation {
                            m.overlay_signature.clear();
                            m.update_overlay(cx);
                        }
                    });
                });
            }
        }
    }

    fn save_position(&self, pos: [i32; 2], cx: &mut Context<Self>) {
        let generation = self.generation;
        let area = self.area;
        if let Some(monitor) = self.monitor.upgrade() {
            cx.defer(move |cx| {
                monitor.update(cx, |m, cx| {
                    if m.overlay_generation == generation {
                        m.overlay_position_pending = false;
                        if let (Some((_, current)), Some(area)) = (&mut m.overlay_area, area) {
                            *current = area;
                        }
                    }
                    if m.overlay_generation == generation
                        && m.component_settings.desktop
                        && m.component_settings.position != pos
                    {
                        m.component_settings.position = pos;
                        m.components_ui.error = m.component_settings.save().is_err();
                        cx.notify();
                    }
                });
            });
        }
    }

    fn item_colors(&self, item: &Item, c: OverlayColors) -> (u32, u32, Option<u32>) {
        let alert = alert_visual(item.severity, c);
        let graphic_color = alert.map_or(item.color, |(fg, _)| fg);
        let value_color = alert.map_or(
            if self.settings.custom_colors {
                item.color
            } else {
                c.ink
            },
            |(fg, _)| fg,
        );
        let alert_bg = alert.map(|(_, bg)| bg);
        (graphic_color, value_color, alert_bg)
    }

    fn render_spark_grid_cell(
        &self,
        item: &Item,
        index: usize,
        c: OverlayColors,
        right_border: bool,
        corners: CornerMask,
    ) -> gpui::Stateful<gpui::Div> {
        let (graphic_color, value_color, alert_bg) = self.item_colors(item, c);
        let val_text = compact_value_text(item);
        let bottom_radii = (
            if corners.bl { corners.radius } else { 0. },
            if corners.br { corners.radius } else { 0. },
        );
        let cell = div()
            .id(("overlay-spark-cell", index))
            .relative()
            .overflow_hidden()
            .flex_1()
            .min_w_0()
            .h(px(SPARK_GRID_ROW_H))
            .px(px(6.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(4.))
            .when_some(alert_bg, |d, bg| d.bg(gpui::rgba(bg)))
            .when(right_border, |d| {
                d.border_r_1().border_color(gpui::rgba(c.hairline))
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .child(bg_sparkline(
                        &item.history,
                        graphic_color,
                        sparkline_limit(item),
                        c.spark_fill_alpha,
                        c.spark_stroke_alpha,
                        bottom_radii,
                    )),
            )
            .child(
                horizontal()
                    .relative()
                    .min_w_0()
                    .gap(px(4.))
                    .child(
                        div()
                            .size(px(4.))
                            .rounded_full()
                            .flex_shrink_0()
                            .bg(rgb(graphic_color)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(c.muted))
                            .child(item.name.clone()),
                    ),
            )
            .child(
                div()
                    .relative()
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .text_size(px(12.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(value_color))
                    .child(val_text),
            );
        corners.apply_stateful(cell)
    }

    fn render_spark_grid_rate_row(
        &self,
        item: &Item,
        index: usize,
        c: OverlayColors,
        corners: CornerMask,
    ) -> gpui::Stateful<gpui::Div> {
        let (graphic_color, value_color, alert_bg) = self.item_colors(item, c);
        let Some(rate) = dual_rate_view(item, c, graphic_color) else {
            let offline = div()
                .id(("overlay-spark-rate", index))
                .relative()
                .overflow_hidden()
                .w_full()
                .h(px(SPARK_GRID_RATE_H))
                .px(px(6.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(4.))
                .when_some(alert_bg, |d, bg| d.bg(gpui::rgba(bg)))
                .child(
                    horizontal()
                        .min_w_0()
                        .gap(px(4.))
                        .child(
                            div()
                                .size(px(4.))
                                .rounded_full()
                                .flex_shrink_0()
                                .bg(rgb(graphic_color)),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(12.))
                                .text_color(rgb(c.muted))
                                .child(
                                    rate_device_prefix(item).unwrap_or_else(|| item.name.clone()),
                                ),
                        ),
                )
                .child(
                    div()
                        .whitespace_nowrap()
                        .flex_shrink_0()
                        .text_size(px(12.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(value_color))
                        .child("—"),
                );
            return corners.apply_stateful(offline);
        };
        let half = |sym: &'static str,
                    text: String,
                    frac: f64,
                    bar_color: u32,
                    prefix: Option<String>,
                    right_border: bool,
                    half_corners: CornerMask| {
            let inset_l = if half_corners.bl {
                half_corners.radius * 0.55
            } else {
                0.
            };
            let inset_r = if half_corners.br {
                half_corners.radius * 0.55
            } else {
                0.
            };
            let cell = div()
                .relative()
                .overflow_hidden()
                .flex_1()
                .min_w_0()
                .h(px(SPARK_GRID_RATE_H))
                .px(px(6.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(3.))
                .when(right_border, |d| {
                    d.border_r_1().border_color(gpui::rgba(c.hairline))
                })
                .child(
                    horizontal()
                        .min_w_0()
                        .gap(px(3.))
                        .when_some(prefix, |d, label| {
                            d.child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(rgb(c.muted))
                                    .child(label),
                            )
                        })
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(12.))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(bar_color))
                                .child(sym),
                        ),
                )
                .child(
                    div()
                        .whitespace_nowrap()
                        .flex_shrink_0()
                        .text_size(px(12.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(value_color))
                        .child(text),
                )
                .when(frac > 0., |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(inset_l))
                            .right(px(inset_r))
                            .bottom(px(1.))
                            .h(px(2.))
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .w(gpui::relative(frac as f32))
                                    .bg(rgb(bar_color)),
                            ),
                    )
                });
            half_corners.apply(cell)
        };
        let left_corners = CornerMask {
            tl: corners.tl,
            tr: false,
            bl: corners.bl,
            br: false,
            radius: corners.radius,
        };
        let right_corners = CornerMask {
            tl: false,
            tr: corners.tr,
            bl: false,
            br: corners.br,
            radius: corners.radius,
        };
        let row = horizontal()
            .id(("overlay-spark-rate", index))
            .w_full()
            .when_some(alert_bg, |d, bg| d.bg(gpui::rgba(bg)))
            .child(half(
                rate.sym_a,
                rate.text_a,
                rate.frac_a,
                rate.color_a,
                rate_device_prefix(item),
                true,
                left_corners,
            ))
            .child(half(
                rate.sym_b,
                rate.text_b,
                rate.frac_b,
                rate.color_b,
                None,
                false,
                right_corners,
            ));
        corners.apply_stateful(row)
    }

    fn render_fill_strip_row(
        &self,
        item: &Item,
        index: usize,
        c: OverlayColors,
        top_border: bool,
        corners: CornerMask,
    ) -> gpui::Stateful<gpui::Div> {
        let (graphic_color, value_color, alert_bg) = self.item_colors(item, c);
        let inset_bottom = if corners.bl || corners.br {
            corners.radius * 0.55
        } else {
            0.
        };
        let left_accent = || {
            div()
                .absolute()
                .left(px(3.))
                .top(px(5.))
                .bottom(px(5.))
                .w(px(2.))
                .rounded_full()
                .bg(rgb(graphic_color))
        };
        if let Some(rate) = dual_rate_view(item, c, graphic_color) {
            let row = div()
                .id(("overlay-fill-row", index))
                .relative()
                .overflow_hidden()
                .w_full()
                .h(px(STRIP_ROW_H))
                .flex_shrink_0()
                .pl(px(9.))
                .pr(px(6.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(4.))
                .when_some(alert_bg, |d, bg| d.bg(gpui::rgba(bg)))
                .when(top_border, |d| {
                    d.border_t_1().border_color(gpui::rgba(c.hairline))
                })
                .child(left_accent())
                .when(rate.frac_a > 0. || rate.frac_b > 0., |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(inset_bottom))
                            .right(px(inset_bottom))
                            .bottom(px(1.))
                            .h(px(1.5))
                            .when(rate.frac_a > 0., |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top_0()
                                        .bottom_0()
                                        .rounded_full()
                                        .w(gpui::relative((rate.frac_a * 0.65) as f32))
                                        .bg(rgb(rate.color_a)),
                                )
                            })
                            .when(rate.frac_b > 0., |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .right_0()
                                        .top_0()
                                        .bottom_0()
                                        .rounded_full()
                                        .w(gpui::relative((rate.frac_b * 0.35) as f32))
                                        .bg(rgb(rate.color_b)),
                                )
                            }),
                    )
                })
                .when_some(rate_device_prefix(item), |d, label| {
                    d.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(c.muted))
                            .child(label),
                    )
                })
                .child(
                    horizontal()
                        .relative()
                        .flex_shrink_0()
                        .text_size(px(12.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(div().text_color(rgb(rate.color_a)).child(rate.sym_a))
                        .child(div().text_color(rgb(value_color)).child(rate.text_a)),
                )
                .child(
                    horizontal()
                        .relative()
                        .flex_shrink_0()
                        .text_size(px(12.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(div().text_color(rgb(rate.color_b)).child(rate.sym_b))
                        .child(div().text_color(rgb(value_color)).child(rate.text_b)),
                );
            return corners.apply_stateful(row);
        }
        let frac = metric_fraction(item);
        let fill_w = (frac as f32).clamp(0.02, 1.0);
        let val_text = compact_value_text(item);
        let fill_corners = CornerMask {
            tl: corners.tl,
            tr: corners.tr && fill_w >= 0.94,
            bl: corners.bl,
            br: corners.br && fill_w >= 0.94,
            radius: corners.radius,
        };
        let row = div()
            .id(("overlay-fill-row", index))
            .relative()
            .overflow_hidden()
            .w_full()
            .h(px(STRIP_ROW_H))
            .flex_shrink_0()
            .pl(px(9.))
            .pr(px(6.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.))
            .when_some(alert_bg, |d, bg| d.bg(gpui::rgba(bg)))
            .when(top_border, |d| {
                d.border_t_1().border_color(gpui::rgba(c.hairline))
            })
            .when(frac > 0., |d| {
                d.child(
                    fill_corners.apply(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left_0()
                            .w(gpui::relative(fill_w))
                            .bg(with_alpha(graphic_color, c.fill_alpha)),
                    ),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(inset_bottom))
                        .right(px(inset_bottom))
                        .bottom(px(1.))
                        .h(px(1.5))
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .w(gpui::relative(fill_w))
                                .bg(with_alpha(graphic_color, 0xc0)),
                        ),
                )
            })
            .child(left_accent())
            .child(
                div()
                    .relative()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.))
                    .text_color(rgb(c.muted))
                    .child(item.name.clone()),
            )
            .child(
                div()
                    .relative()
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .text_size(px(12.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(value_color))
                    .child(val_text),
            );
        corners.apply_stateful(row)
    }

    fn render_micro_meter_row(
        &self,
        item: &Item,
        index: usize,
        c: OverlayColors,
        label_w: f32,
        val_w: f32,
        top_border: bool,
        corners: CornerMask,
    ) -> gpui::Stateful<gpui::Div> {
        let (graphic_color, value_color, alert_bg) = self.item_colors(item, c);
        let inset_bottom = if corners.bl || corners.br {
            corners.radius * 0.55
        } else {
            0.
        };
        if let Some(rate) = dual_rate_view(item, c, graphic_color) {
            let row = div()
                .id(("overlay-micro-row", index))
                .relative()
                .overflow_hidden()
                .w_full()
                .h(px(STRIP_ROW_H))
                .flex_shrink_0()
                .px(px(8.))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.))
                .when_some(alert_bg, |d, bg| d.bg(gpui::rgba(bg)))
                .when(top_border, |d| {
                    d.border_t_1().border_color(gpui::rgba(c.hairline))
                })
                .child(
                    horizontal()
                        .w(px(label_w))
                        .flex_shrink_0()
                        .gap(px(4.))
                        .child(
                            div()
                                .w(px(2.))
                                .h(px(10.))
                                .rounded_full()
                                .flex_shrink_0()
                                .bg(rgb(graphic_color)),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(12.))
                                .text_color(rgb(c.muted))
                                .child(item.name.clone()),
                        ),
                )
                .child(
                    horizontal()
                        .flex_shrink_0()
                        .gap(px(6.))
                        .text_size(px(12.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(
                            horizontal()
                                .child(div().text_color(rgb(rate.color_a)).child(rate.sym_a))
                                .child(div().text_color(rgb(value_color)).child(rate.text_a)),
                        )
                        .child(
                            horizontal()
                                .child(div().text_color(rgb(rate.color_b)).child(rate.sym_b))
                                .child(div().text_color(rgb(value_color)).child(rate.text_b)),
                        ),
                )
                .when(rate.frac_a > 0. || rate.frac_b > 0., |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(inset_bottom))
                            .right(px(inset_bottom))
                            .bottom(px(1.))
                            .h(px(1.5))
                            .when(rate.frac_a > 0., |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top_0()
                                        .bottom_0()
                                        .rounded_full()
                                        .w(gpui::relative((rate.frac_a * 0.65) as f32))
                                        .bg(rgb(rate.color_a)),
                                )
                            })
                            .when(rate.frac_b > 0., |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .right_0()
                                        .top_0()
                                        .bottom_0()
                                        .rounded_full()
                                        .w(gpui::relative((rate.frac_b * 0.35) as f32))
                                        .bg(rgb(rate.color_b)),
                                )
                            }),
                    )
                });
            return corners.apply_stateful(row);
        }
        let frac = metric_fraction(item);
        let val_text = compact_value_text(item);
        let row = horizontal()
            .id(("overlay-micro-row", index))
            .w_full()
            .h(px(STRIP_ROW_H))
            .flex_shrink_0()
            .px(px(8.))
            .justify_between()
            .gap(px(6.))
            .when_some(alert_bg, |d, bg| d.bg(gpui::rgba(bg)))
            .when(top_border, |d| {
                d.border_t_1().border_color(gpui::rgba(c.hairline))
            })
            .child(
                horizontal()
                    .w(px(label_w))
                    .flex_shrink_0()
                    .gap(px(4.))
                    .child(
                        div()
                            .w(px(2.))
                            .h(px(10.))
                            .rounded_full()
                            .flex_shrink_0()
                            .bg(rgb(graphic_color)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(c.muted))
                            .child(item.name.clone()),
                    ),
            )
            .child(horizontal().flex_1().justify_center().child(micro_ticks(
                frac,
                MICRO_PANEL_TICKS,
                graphic_color,
                c.track,
                MICRO_PANEL_TICK_W,
                MICRO_PANEL_TICK_H,
                MICRO_TICK_GAP,
            )))
            .child(
                horizontal()
                    .w(px(val_w))
                    .overflow_hidden()
                    .flex_shrink_0()
                    .justify_end()
                    .whitespace_nowrap()
                    .text_size(px(12.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(value_color))
                    .child(val_text),
            );
        corners.apply_stateful(row)
    }

    fn render_bar_item(
        &self,
        item: &Item,
        index: usize,
        c: OverlayColors,
        left_border: bool,
        corners: CornerMask,
    ) -> gpui::Stateful<gpui::Div> {
        let style = self.settings.style;
        let row_h = bar_row_height(style);
        let item_w = bar_item_width(item, style);
        let (graphic_color, value_color, alert_bg) = self.item_colors(item, c);

        if let Some(rate) = dual_rate_view(item, c, graphic_color) {
            let cell = div()
                .id(("overlay-bar-item", index))
                .relative()
                .overflow_hidden()
                .w(px(item_w))
                .h(px(row_h))
                .px(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .flex_shrink_0()
                .when_some(alert_bg, |d, bg| d.bg(gpui::rgba(bg)))
                .when(left_border, |d| {
                    d.border_l_1().border_color(gpui::rgba(c.hairline))
                })
                .when_some(rate_device_prefix(item), |d, label| {
                    d.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(c.muted))
                            .child(label),
                    )
                })
                .child(
                    horizontal()
                        .flex_shrink_0()
                        .text_size(px(12.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(div().text_color(rgb(rate.color_a)).child(rate.sym_a))
                        .child(div().text_color(rgb(value_color)).child(rate.text_a)),
                )
                .child(
                    horizontal()
                        .flex_shrink_0()
                        .text_size(px(12.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(div().text_color(rgb(rate.color_b)).child(rate.sym_b))
                        .child(div().text_color(rgb(value_color)).child(rate.text_b)),
                );
            return corners.apply_stateful(cell);
        }

        let frac = metric_fraction(item);
        let val_text = compact_value_text(item);

        let mut cell = div()
            .id(("overlay-bar-item", index))
            .relative()
            .overflow_hidden()
            .w(px(item_w))
            .h(px(row_h))
            .px(px(8.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.))
            .flex_shrink_0()
            .when_some(alert_bg, |d, bg| d.bg(gpui::rgba(bg)))
            .when(left_border, |d| {
                d.border_l_1().border_color(gpui::rgba(c.hairline))
            });

        match style {
            Style::SparkGrid => {
                let bottom_radii = (
                    if corners.bl { corners.radius } else { 0. },
                    if corners.br { corners.radius } else { 0. },
                );
                cell = cell
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .child(bg_sparkline(
                                &item.history,
                                graphic_color,
                                sparkline_limit(item),
                                c.spark_fill_alpha,
                                c.spark_stroke_alpha,
                                bottom_radii,
                            )),
                    )
                    .child(
                        horizontal()
                            .relative()
                            .min_w_0()
                            .gap(px(4.))
                            .child(
                                div()
                                    .size(px(4.))
                                    .rounded_full()
                                    .flex_shrink_0()
                                    .bg(rgb(graphic_color)),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(rgb(c.muted))
                                    .child(item.name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .text_size(px(12.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(value_color))
                            .child(val_text),
                    );
            }
            Style::FillStrip => {
                let fill_w = (frac as f32).clamp(0.02, 1.0);
                let fill_corners = CornerMask {
                    tl: corners.tl,
                    tr: corners.tr && fill_w >= 0.94,
                    bl: corners.bl,
                    br: corners.br && fill_w >= 0.94,
                    radius: corners.radius,
                };
                let inset_l = if corners.bl {
                    corners.radius * 0.55
                } else {
                    0.
                };
                let inset_r = if corners.br {
                    corners.radius * 0.55
                } else {
                    0.
                };
                cell = cell
                    .when(frac > 0., |d| {
                        d.child(
                            fill_corners.apply(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left_0()
                                    .w(gpui::relative(fill_w))
                                    .bg(with_alpha(graphic_color, c.fill_alpha)),
                            ),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(px(inset_l))
                                .right(px(inset_r))
                                .bottom(px(1.))
                                .h(px(2.))
                                .child(
                                    div()
                                        .h_full()
                                        .rounded_full()
                                        .w(gpui::relative(fill_w))
                                        .bg(rgb(graphic_color)),
                                ),
                        )
                    })
                    .child(
                        div()
                            .relative()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(c.muted))
                            .child(item.name.clone()),
                    )
                    .child(
                        div()
                            .relative()
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .text_size(px(12.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(value_color))
                            .child(val_text),
                    );
            }
            Style::MicroMeter => {
                cell = cell
                    .child(
                        horizontal()
                            .min_w_0()
                            .gap(px(4.))
                            .child(
                                div()
                                    .w(px(2.))
                                    .h(px(10.))
                                    .rounded_full()
                                    .flex_shrink_0()
                                    .bg(rgb(graphic_color)),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(rgb(c.muted))
                                    .child(item.name.clone()),
                            ),
                    )
                    .child(micro_ticks(
                        frac,
                        MICRO_BAR_TICKS,
                        graphic_color,
                        c.track,
                        MICRO_BAR_TICK_W,
                        MICRO_BAR_TICK_H,
                        MICRO_TICK_GAP,
                    ))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .text_size(px(12.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(value_color))
                            .child(val_text),
                    );
            }
        }
        corners.apply_stateful(cell)
    }
}

impl Render for Overlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = OverlayColors::current();
        let radius_px: f32 = if self.menu {
            8.
        } else {
            match (self.settings.layout, self.settings.style) {
                (Layout::Bar, Style::MicroMeter) => 10.,
                (Layout::Panel, Style::SparkGrid) => 9.,
                (Layout::Bar, Style::SparkGrid) => 8.,
                (Layout::Panel, _) => 8.,
                (Layout::Bar, Style::FillStrip) => 7.,
            }
        };
        let inner_r = (radius_px - 1.).max(0.);

        let mut root = column()
            .id("desktop-monitor")
            .relative()
            .size_full()
            .overflow_hidden()
            .text_size(px(12.))
            .text_color(rgb(c.ink))
            .rounded(px(radius_px))
            .border_1()
            .border_color(gpui::rgba(c.shell_border))
            .bg(gpui::rgba(c.shell_bg))
            .when(self.native.is_none(), |d| {
                d.opacity(self.settings.opacity as f32 / 100.)
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, window, cx| {
                    let next = !this.menu;
                    this.toggle_menu(next, window);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &gpui::MouseDownEvent, _, _| {
                    if this.menu {
                        return;
                    }
                    if e.click_count >= 2 {
                        this.drag = None;
                        this.tray.open_main(false);
                    } else if !this.settings.locked {
                        let p = [
                            f32::from(e.position.x).round() as i32,
                            f32::from(e.position.y).round() as i32,
                        ];
                        this.drag = Some((p, this.settings.position));
                        this.drag_position = None;
                        this.last_drag_pointer = None;
                    }
                }),
            );
        // Listen across the entire surface while the compositor holds the pointer grab.
        let view = cx.weak_entity();
        root = root.child(
            gpui::canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let moving = view.clone();
                    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                        if phase == gpui::DispatchPhase::Capture {
                            let _ = moving.update(cx, |this, cx| this.drag_move(e, window, cx));
                        }
                    });
                    let finishing = view.clone();
                    window.on_mouse_event(move |e: &gpui::MouseUpEvent, phase, window, cx| {
                        if phase == gpui::DispatchPhase::Capture && e.button == MouseButton::Left {
                            let _ = finishing.update(cx, |this, cx| this.finish_drag(window, cx));
                        }
                    });
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );

        if self.menu {
            let (_, row) = menu_layout(self.settings.layout, self.area);
            let mut menu_box = if row { horizontal() } else { column() }
                .size_full()
                .p(px(5.))
                .gap(px(3.))
                .justify_center();
            for (i, key) in ["open", "edit", "hide"].into_iter().enumerate() {
                menu_box = menu_box.child(
                    horizontal()
                        .id(("overlay-menu", i))
                        .when(row, |s| s.flex_1().min_w_0().justify_center())
                        .when(!row, |s| s.w_full())
                        .h(px(26.))
                        .px(px(8.))
                        .rounded(px(5.))
                        .border_1()
                        .border_color(gpui::rgba(c.hairline))
                        .bg(rgb(c.menu_bg))
                        .hover(|s| s.bg(rgb(c.menu_hover)))
                        .cursor_pointer()
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(12.))
                                .text_color(rgb(c.ink))
                                .child(tr(key)),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.toggle_menu(false, window);
                            if let Some(m) = this.monitor.upgrade() {
                                cx.defer(move |cx| {
                                    m.update(cx, |m, cx| match i {
                                        0 => m.tray.open_main(false),
                                        1 => m.tray.open_main(true),
                                        _ => m.change_components(|s| s.desktop = false, cx),
                                    })
                                });
                            }
                            cx.notify();
                        })),
                );
            }
            return root.child(menu_box);
        }

        if self.items.is_empty() {
            return root.child(
                horizontal()
                    .size_full()
                    .px(px(8.))
                    .justify_center()
                    .text_color(rgb(c.muted))
                    .child(tr("readings")),
            );
        }

        let viewport_w = f32::from(window.viewport_size().width);

        match (self.settings.layout, self.settings.style) {
            (Layout::Panel, Style::SparkGrid) => {
                let rows = spark_rows(&self.items);
                let row_count = rows.len();
                let mut grid = column()
                    .id("overlay-scroll")
                    .size_full()
                    .overflow_y_scroll();
                for (row_idx, row) in rows.into_iter().enumerate() {
                    let is_first = row_idx == 0;
                    let is_last = row_idx + 1 == row_count;
                    let row_el = match row {
                        SparkRow::Pair(a, b) => horizontal()
                            .w_full()
                            .child(self.render_spark_grid_cell(
                                &self.items[a],
                                a,
                                c,
                                true,
                                CornerMask {
                                    tl: is_first,
                                    tr: false,
                                    bl: is_last,
                                    br: false,
                                    radius: inner_r,
                                },
                            ))
                            .child(self.render_spark_grid_cell(
                                &self.items[b],
                                b,
                                c,
                                false,
                                CornerMask {
                                    tl: false,
                                    tr: is_first,
                                    bl: false,
                                    br: is_last,
                                    radius: inner_r,
                                },
                            ))
                            .into_any_element(),
                        SparkRow::Single(a) => horizontal()
                            .w_full()
                            .child(self.render_spark_grid_cell(
                                &self.items[a],
                                a,
                                c,
                                false,
                                CornerMask {
                                    tl: is_first,
                                    tr: is_first,
                                    bl: is_last,
                                    br: is_last,
                                    radius: inner_r,
                                },
                            ))
                            .into_any_element(),
                        SparkRow::DualRate(a) => self
                            .render_spark_grid_rate_row(
                                &self.items[a],
                                a,
                                c,
                                CornerMask {
                                    tl: is_first,
                                    tr: is_first,
                                    bl: is_last,
                                    br: is_last,
                                    radius: inner_r,
                                },
                            )
                            .into_any_element(),
                    };
                    grid = grid.child(
                        div()
                            .w_full()
                            .flex_shrink_0()
                            .when(row_idx > 0, |d| {
                                d.border_t_1().border_color(gpui::rgba(c.hairline))
                            })
                            .child(row_el),
                    );
                }
                root = root.child(grid);
            }
            (Layout::Panel, Style::FillStrip) => {
                let count = self.items.len();
                let mut list = column()
                    .id("overlay-scroll")
                    .size_full()
                    .overflow_y_scroll();
                for (i, item) in self.items.iter().enumerate() {
                    let is_first = i == 0;
                    let is_last = i + 1 == count;
                    list = list.child(self.render_fill_strip_row(
                        item,
                        i,
                        c,
                        i > 0,
                        CornerMask {
                            tl: is_first,
                            tr: is_first,
                            bl: is_last,
                            br: is_last,
                            radius: inner_r,
                        },
                    ));
                }
                root = root.child(list);
            }
            (Layout::Panel, Style::MicroMeter) => {
                let count = self.items.len();
                let (label_w, val_w, _) = micro_panel_columns(&self.items);
                let mut list = column()
                    .id("overlay-scroll")
                    .size_full()
                    .overflow_y_scroll();
                for (i, item) in self.items.iter().enumerate() {
                    let is_first = i == 0;
                    let is_last = i + 1 == count;
                    list = list.child(self.render_micro_meter_row(
                        item,
                        i,
                        c,
                        label_w,
                        val_w,
                        i > 0,
                        CornerMask {
                            tl: is_first,
                            tr: is_first,
                            bl: is_last,
                            br: is_last,
                            radius: inner_r,
                        },
                    ));
                }
                root = root.child(list);
            }
            (Layout::Bar, style) => {
                let pill_pad = if style == Style::MicroMeter { 4. } else { 0. };
                let max_width = self
                    .area
                    .map_or(960., |a| (f32::from(a.size.width) - 32.).clamp(120., 960.));
                let (fallback_w, _) =
                    dimensions_with_max_width(&self.settings, &self.items, max_width);
                let effective_w = if viewport_w > 4. {
                    viewport_w
                } else {
                    fallback_w
                };
                let inner_limit = (effective_w - pill_pad * 2. - 2.).max(1.);
                let mut rows: Vec<Vec<usize>> = Vec::new();
                let mut current = Vec::new();
                let mut used = 0.;
                for (i, item) in self.items.iter().enumerate() {
                    let w = bar_item_width(item, style);
                    if !current.is_empty() && used + w > inner_limit {
                        rows.push(std::mem::take(&mut current));
                        used = 0.;
                    }
                    current.push(i);
                    used += w;
                }
                if !current.is_empty() {
                    rows.push(current);
                }
                let row_count = rows.len();
                let item_r = if style == Style::MicroMeter {
                    (inner_r - 2.).max(0.)
                } else {
                    inner_r
                };
                let mut container = column()
                    .id("overlay-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .px(px(pill_pad));
                for (r_idx, row_indices) in rows.into_iter().enumerate() {
                    let is_first_row = r_idx == 0;
                    let is_last_row = r_idx + 1 == row_count;
                    let col_count = row_indices.len();
                    let mut strip = horizontal().w_full().flex_shrink_0().when(r_idx > 0, |d| {
                        d.border_t_1().border_color(gpui::rgba(c.hairline))
                    });
                    for (col_idx, item_idx) in row_indices.into_iter().enumerate() {
                        let is_first_col = col_idx == 0;
                        let is_last_col = col_idx + 1 == col_count;
                        let corners = if is_first_col || is_last_col {
                            CornerMask {
                                tl: is_first_row && is_first_col,
                                tr: is_first_row && is_last_col,
                                bl: is_last_row && is_first_col,
                                br: is_last_row && is_last_col,
                                radius: item_r,
                            }
                        } else {
                            CornerMask::none()
                        };
                        strip = strip.child(self.render_bar_item(
                            &self.items[item_idx],
                            item_idx,
                            c,
                            col_idx > 0,
                            corners,
                        ));
                    }
                    container = container.child(strip);
                }
                root = root.child(container);
            }
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_centers_both_layouts_on_the_selected_screen() {
        let screen = Bounds::new(point(px(1920.), px(100.)), size(px(2560.), px(1440.)));
        assert_eq!(right_center(screen, 165., 88.), [4299, 776]);
        assert_eq!(right_center(screen, 480., 28.), [3984, 806]);

        let local = Bounds::new(point(px(0.), px(0.)), size(px(2560.), px(1440.)));
        assert_eq!(right_center(local, 165., 88.), [2379, 676]);
        assert_eq!(right_center(local, 3000., 1600.), [0, 0]);
    }

    #[test]
    fn opacity_does_not_recreate_or_reposition_overlay() {
        let mut settings = Settings::default();
        let signature = window_signature(&settings);
        let layout = layout_signature(&settings, &[]);
        settings.opacity = 45;
        assert_eq!(signature, window_signature(&settings));
        assert_eq!(layout, layout_signature(&settings, &[]));
        settings.topmost = !settings.topmost;
        assert_ne!(signature, window_signature(&settings));
    }

    #[test]
    fn gpu_power_uses_board_limit_even_when_idle() {
        let mut gpu = item("GPU", "gpu.power", 3., None);
        gpu.history = vec![3., 7.];
        gpu.board_power_limit = Some(120.);
        assert_eq!(metric_fraction(&gpu), 0.025);
        assert_eq!(sparkline_limit(&gpu), Some(120.));
        for limit in [None, Some(0.), Some(f64::NAN)] {
            gpu.board_power_limit = limit;
            assert_eq!(metric_fraction(&gpu), 0.02);
        }
        gpu.board_power_limit = Some(2.);
        assert_eq!(metric_fraction(&gpu), 1.);
    }

    #[test]
    fn snap_compares_both_margins_and_keeps_vertical_position() {
        let area = Bounds::new(point(px(-1200.), px(20.)), size(px(1200.), px(800.)));
        let panel = size(px(200.), px(100.));
        assert_eq!(snap_position([-701, 350], area, panel), [-1200, 350]);
        assert_eq!(snap_position([-700, 350], area, panel), [-1200, 350]);
        assert_eq!(snap_position([-699, 350], area, panel), [-200, 350]);
        assert_eq!(snap_position([-50, 810], area, panel), [-200, 720]);
        assert_eq!(snap_position([-1201, 0], area, panel), [-1200, 20]);
        assert_eq!(
            snap_position([-200, 350], area, size(px(450.), px(24.))),
            [-450, 350]
        );
    }

    #[test]
    fn changing_readings_keeps_position_unless_the_window_would_leave_the_screen() {
        let area = Bounds::new(point(px(0.), px(0.)), size(px(1920.), px(1080.)));
        assert_eq!(
            fit_position([700, 200], area, size(px(165.), px(112.))),
            [700, 200]
        );
        assert_eq!(
            fit_position([1800, 1000], area, size(px(165.), px(112.))),
            [1739, 968]
        );
        assert_eq!(
            fit_position([2100, 100], area, size(px(165.), px(112.))),
            [2100, 100]
        );
    }

    #[test]
    fn changing_selected_metrics_changes_layout_without_changing_window_options() {
        let settings = Settings::default();
        let cpu = item("CPU", "cpu.usage", 25., Some(0.25));
        let memory = item("内存", "memory.usage", 50., Some(0.5));
        assert_ne!(
            layout_signature(&settings, std::slice::from_ref(&cpu)),
            layout_signature(&settings, &[cpu.clone(), memory]),
        );
    }

    fn item(name: &str, kind: &str, value: f64, fraction: Option<f64>) -> Item {
        let rates = matches!(kind, "network.rate" | "disk.rate").then_some((value, value / 2.));
        Item {
            metric: Metric {
                kind: kind.into(),
                device: String::new(),
            },
            name: name.into(),
            reading: Some(c::Reading {
                value,
                text: match kind {
                    "cpu.temperature" => format!("{value:.0} °C"),
                    "network.rate" => format!("↓ {value:.0} KB/s  ↑ {:.0} KB/s", value / 2.),
                    "disk.rate" => format!("R {value:.0} KB/s  W {:.0} KB/s", value / 2.),
                    "gpu.vram" => format!("{value:.1} GB"),
                    "other.uptime" => "12d 03:45:12".into(),
                    _ if fraction.is_some() => format!("{value:.0}%"),
                    _ => format!("{value:.0} W"),
                },
                fraction,
                rates,
            }),
            history: vec![10., 40.],
            board_power_limit: None,
            color: 0x0088aa,
            severity: crate::thresholds::Severity::Normal,
            multi_device_rate: false,
        }
    }

    #[test]
    fn alert_visual_and_battery_group_name() {
        use crate::thresholds::Severity;

        let light = OverlayColors::current();
        assert_eq!(alert_visual(Severity::Normal, light), None);
        assert_eq!(
            alert_visual(Severity::High, light),
            Some((light.high_fg, light.high_bg))
        );
        assert_eq!(
            alert_visual(Severity::Critical, light),
            Some((light.crit_fg, light.crit_bg))
        );

        let metric = Metric {
            kind: "battery.charge".into(),
            device: String::new(),
        };
        assert_eq!(group_name(&metric, &Sample::default()), tr("battery"));
    }

    #[test]
    fn fractions_and_sparkline_limits_handle_percent_vram_and_temperature() {
        assert_eq!(
            metric_fraction(&item("CPU", "cpu.usage", 25., Some(0.25))),
            0.25
        );
        assert_eq!(
            metric_fraction(&item("温度", "cpu.temperature", 60., None)),
            0.6
        );
        assert_eq!(metric_fraction(&item("Disk", "disk.rate", 20., None)), 0.5);
        assert_eq!(metric_fraction(&item("Disk", "disk.rate", 80., None)), 1.);

        // GPU VRAM uses GB as reading.value with fraction = used / total; sparkline limit must derive total GB.
        let vram = item("GPU 显存", "gpu.vram", 6.0, Some(0.75));
        assert_eq!(sparkline_limit(&vram), Some(8.0));
        assert_eq!(
            sparkline_limit(&item("CPU", "cpu.usage", 25., Some(0.25))),
            Some(100.)
        );
        assert_eq!(
            sparkline_limit(&item("温度", "cpu.temperature", 52., None)),
            Some(100.)
        );
    }

    #[test]
    fn compact_value_offline_rates_and_menu_dimensions() {
        assert_eq!(
            compact_value_text(&item("温度", "cpu.temperature", 52., None)),
            "52°"
        );
        assert_eq!(
            compact_value_text(&item("CPU", "cpu.usage", 18., Some(0.18))),
            "18%"
        );
        assert_eq!(
            compact_value_text(&item("运行时间", "other.uptime", 0., None)),
            "12d 03h"
        );
        assert_eq!(compact_uptime("03:45:12"), "03:45");

        // Offline dual-rate reading must not fabricate zero rates.
        let mut offline_net = item("网络", "network.rate", 0., None);
        offline_net.reading = None;
        assert!(dual_rate_view(&offline_net, OverlayColors::current(), 0x0ba651).is_none());
        assert_eq!(compact_value_text(&offline_net), "—");

        // Multi-device disk prefix prefers concise device id.
        let mut disk = item("磁盘 nvme0n1", "disk.rate", 1024., None);
        disk.metric.device = "nvme0n1".into();
        disk.multi_device_rate = true;
        assert_eq!(rate_device_prefix(&disk).as_deref(), Some("nvme0n1"));

        // Context menu expands to fit all 3 vertical items cleanly.
        let (menu_sz, row) = menu_layout(Layout::Panel, None);
        assert!(!row);
        let (bar, row) = menu_layout(Layout::Bar, None);
        assert!(row && bar.width > menu_sz.width && bar.height < menu_sz.height);
        let narrow = Bounds::new(point(px(0.), px(0.)), size(px(320.), px(600.)));
        assert_eq!(menu_layout(Layout::Bar, Some(narrow)), (menu_sz, false));
        assert!(f32::from(menu_sz.width) >= 136.);
        assert_eq!(f32::from(menu_sz.height), 96.);
    }

    #[test]
    fn dimensions_include_inter_row_dividers_and_narrow_screen_wrapping() {
        let five = vec![
            item("CPU", "cpu.usage", 18., Some(0.18)),
            item("内存", "memory.usage", 46., Some(0.46)),
            item("GPU", "gpu.usage", 31., Some(0.31)),
            item("温度", "cpu.temperature", 52., None),
            item("网络", "network.rate", 12_400_000., None),
        ];

        // SparkGrid: 2 regular pair rows (30 + 30) + 1 rate row (24) + 2 inner dividers + 2 outer border = 88.
        let spark_panel = dimensions(
            &Settings {
                layout: Layout::Panel,
                style: Style::SparkGrid,
                ..Default::default()
            },
            &five,
        );
        assert_eq!(spark_panel.1, 88.);
        assert!(spark_panel.0 <= 185.);

        let fill_panel = dimensions(
            &Settings {
                layout: Layout::Panel,
                style: Style::FillStrip,
                ..Default::default()
            },
            &five,
        );
        assert_eq!(fill_panel.1, 112.);
        assert!(fill_panel.0 <= 165.);

        let micro_panel = dimensions(
            &Settings {
                layout: Layout::Panel,
                style: Style::MicroMeter,
                ..Default::default()
            },
            &five,
        );
        assert_eq!(micro_panel.1, 112.);
        assert!(micro_panel.0 <= 185.);

        // Narrow screen forces Bar wrapping and accounts for inter-row 1px border dividers.
        let narrow_screen = Bounds::new(point(px(0.), px(0.)), size(px(360.), px(800.)));
        for style in [Style::SparkGrid, Style::FillStrip, Style::MicroMeter] {
            let bar_settings = Settings {
                layout: Layout::Bar,
                style,
                ..Default::default()
            };
            let wide_size = window_size(&bar_settings, &five, None);
            assert!(f32::from(wide_size.height) <= 28.);
            assert!(f32::from(wide_size.width) <= 960.);

            let narrow_size = window_size(&bar_settings, &five, Some(narrow_screen));
            assert!(f32::from(narrow_size.width) <= 328.);
            assert!(f32::from(narrow_size.height) >= bar_row_height(style) * 2. + 3.);
        }
    }
}
