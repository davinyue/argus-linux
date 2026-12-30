use super::taskbar_hover::{
    HOVER_CARD_WIDTH, HoverCard, HoverTarget, build_hover_card, render_hover_card,
};
use super::*;
use crate::desktop::theme::Palette;
use c::{
    TaskAppearance, TaskColor, TaskEdge, TaskFormat, TaskPlacement, TaskStyle, TaskbarSettings,
};
use gpui::{
    Bounds, DisplayId, Pixels, Window, WindowBackgroundAppearance, WindowBounds, WindowKind,
    WindowOptions, point, size,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};
use x11rb::{
    connection::Connection,
    protocol::{
        Event, randr, shape,
        xproto::{
            AtomEnum, ChangeWindowAttributesAux, ConfigureWindowAux, ConnectionExt as _, EventMask,
            ImageFormat, ImageOrder, MapState, Rectangle, StackMode,
        },
    },
    rust_connection::RustConnection,
};

static X11_SCALE_BITS: AtomicU32 = AtomicU32::new(0);

fn record_x11_scale(scale: f32) {
    if scale.is_finite() && scale > 0. {
        X11_SCALE_BITS.store(scale.to_bits(), Ordering::Relaxed);
    }
}

fn cached_x11_scale() -> Option<f32> {
    let bits = X11_SCALE_BITS.load(Ordering::Relaxed);
    (bits != 0).then(|| f32::from_bits(bits))
}

#[derive(Clone, PartialEq)]
pub(in crate::desktop) struct Screen {
    pub key: String,
    pub name: String,
    pub display: DisplayId,
    pub area: Bounds<Pixels>,
    pub primary: bool,
    scale: f32,
}

fn x11_screens_from_conn(
    conn: &RustConnection,
    root: u32,
    display: DisplayId,
    scale: f32,
) -> Option<Vec<Screen>> {
    if scale <= 0. {
        return None;
    }
    let monitors = randr::get_monitors(conn, root, true)
        .ok()?
        .reply()
        .ok()?
        .monitors;
    let name_cookies: Vec<_> = monitors
        .iter()
        .filter(|m| m.width > 0 && m.height > 0)
        .map(|m| (m, conn.get_atom_name(m.name).ok()))
        .collect();
    let screens: Vec<_> = name_cookies
        .into_iter()
        .map(|(m, cookie)| {
            let name = cookie
                .and_then(|c| c.reply().ok())
                .map(|r| String::from_utf8_lossy(&r.name).into_owned())
                .unwrap_or_else(|| m.name.to_string());
            Screen {
                key: format!("x11:{name}"),
                name,
                display,
                primary: m.primary,
                scale,
                area: Bounds::new(
                    point(px(f32::from(m.x) / scale), px(f32::from(m.y) / scale)),
                    size(
                        px(f32::from(m.width) / scale),
                        px(f32::from(m.height) / scale),
                    ),
                ),
            }
        })
        .collect();
    (!screens.is_empty()).then_some(screens)
}

fn x11_screens(cx: &gpui::App) -> Option<Vec<Screen>> {
    let display = cx
        .primary_display()
        .or_else(|| cx.displays().into_iter().next())?;
    let (conn, index) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(index)?;
    let scale = cached_x11_scale().unwrap_or_else(|| {
        let logical = f32::from(display.bounds().size.width);
        let computed = if logical > 0. {
            f32::from(root.width_in_pixels) / logical
        } else {
            1.
        };
        record_x11_scale(computed);
        computed
    });
    x11_screens_from_conn(&conn, root.root, display.id(), scale)
}

pub(super) fn screens(cx: &gpui::App) -> Vec<Screen> {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    if !wayland && let Some(screens) = x11_screens(cx) {
        return screens;
    }
    let primary = cx.primary_display().map(|d| d.id());
    let mut screens: Vec<_> = cx
        .displays()
        .into_iter()
        .map(|d| {
            let area = d.bounds();
            let key = d.uuid().map(|id| id.to_string()).unwrap_or_else(|_| {
                format!(
                    "wl-pos:{}x{}+{},{}",
                    f32::from(area.size.width).round() as i32,
                    f32::from(area.size.height).round() as i32,
                    f32::from(area.origin.x).round() as i32,
                    f32::from(area.origin.y).round() as i32,
                )
            });
            Screen {
                name: String::new(),
                key,
                display: d.id(),
                area,
                primary: Some(d.id()) == primary,
                scale: 1.,
            }
        })
        .collect();
    screens.sort_by(|a, b| {
        f32::from(a.area.origin.x)
            .total_cmp(&f32::from(b.area.origin.x))
            .then_with(|| f32::from(a.area.origin.y).total_cmp(&f32::from(b.area.origin.y)))
    });
    if !screens.is_empty() && !screens.iter().any(|s| s.primary) {
        screens[0].primary = true;
    }
    for (index, screen) in screens.iter_mut().enumerate() {
        screen.name = format!(
            "{} {} · {}×{}",
            tr("display"),
            index + 1,
            f32::from(screen.area.size.width).round() as u32,
            f32::from(screen.area.size.height).round() as u32
        );
    }
    screens
}

pub(super) fn display_name(screens: Option<&[Screen]>, key: &str) -> String {
    if key.is_empty() {
        return tr("primaryDisplay").into();
    }
    let Some(list) = screens else {
        return key
            .strip_prefix("x11:")
            .map_or_else(|| tr("display").into(), Into::into);
    };
    if let Some(screen) = list.iter().find(|s| s.key == key) {
        return screen.name.clone();
    }
    if let Some(name) = key.strip_prefix("x11:") {
        return format!("{name} ({})", tr("displayOffline"));
    }
    tr("displayOffline").into()
}

fn selected_screen_from<'a>(screens: &'a [Screen], key: &str) -> Option<&'a Screen> {
    screens
        .iter()
        .find(|s| s.key == key)
        .or_else(|| screens.iter().find(|s| s.primary))
        .or_else(|| screens.first())
}

pub(super) fn offset_range_for_screen(
    screens: &[Screen],
    key: &str,
    edge: TaskEdge,
    detected_edge: Option<TaskEdge>,
    panel_thickness: Option<f32>,
    placement: TaskPlacement,
    sni_count: usize,
) -> (i16, i16) {
    let resolved_edge = requested_edge(edge)
        .or_else(|| detected_edge.and_then(requested_edge))
        .unwrap_or(Edge::Bottom);
    let screen = selected_screen_from(screens, key);
    let primary_screen = screen.is_none_or(|s| s.primary);
    let length = screen.map_or_else(
        || match resolved_edge {
            Edge::Left | Edge::Right => 1080.,
            Edge::Bottom | Edge::Top => 1920.,
        },
        |screen| match resolved_edge {
            Edge::Left | Edge::Right => f32::from(screen.area.size.height),
            Edge::Bottom | Edge::Top => f32::from(screen.area.size.width),
        },
    );
    let auto_reserve = estimate_auto_reserve(
        resolved_edge,
        placement,
        sni_count,
        panel_thickness,
        length,
        primary_screen,
    );
    let min_offset = -(auto_reserve.round() as i32).min(1200) as i16;
    let max_offset = (length - auto_reserve - 120.).clamp(400., 2400.).round() as i16;
    (min_offset, max_offset)
}

pub(super) fn default_metric_label(
    metric: &Metric,
    ordered_selected: &[Metric],
    sample: &Sample,
) -> String {
    let mut name = overlay::group_name(metric, sample);
    if ordered_selected
        .iter()
        .filter(|k| k.group() == metric.group() && k.device == metric.device)
        .count()
        > 1
    {
        name.push(' ');
        name.push_str(c::metric_label(metric));
    }
    if name.is_empty() {
        name = c::metric_label(metric).into();
    }
    name
}

fn short_metric_label(metric: &Metric, ordered_selected: &[Metric], sample: &Sample) -> String {
    match metric.kind.as_str() {
        "cpu.usage" => "C".into(),
        "cpu.temperature" | "gpu.temperature" | "disk.temperature" => "T".into(),
        "cpu.frequency" | "gpu.frequency" => "F".into(),
        "cpu.power" | "gpu.power" => "W".into(),
        "memory.usage" => "R".into(),
        "memory.used" => {
            if ordered_selected.iter().any(|m| m.kind == "memory.usage") {
                "M".into()
            } else {
                "R".into()
            }
        }
        "gpu.usage" => {
            let multi = ordered_selected
                .iter()
                .filter(|m| m.kind == "gpu.usage")
                .count()
                > 1;
            if multi && let Some(idx) = sample.hw.gpus.iter().position(|g| g.id == metric.device) {
                format!("G{idx}")
            } else {
                "G".into()
            }
        }
        "gpu.vram" => "V".into(),
        "gpu.fan" => "N".into(),
        "disk.active" | "disk.rate" => {
            let multi = ordered_selected
                .iter()
                .filter(|m| m.kind == metric.kind)
                .count()
                > 1;
            if multi && let Some(idx) = sample.hw.disks.keys().position(|id| id == &metric.device) {
                format!("D{idx}")
            } else {
                "D".into()
            }
        }
        "network.rate" => {
            let multi = ordered_selected
                .iter()
                .filter(|m| m.kind == "network.rate")
                .count()
                > 1;
            if multi && !metric.device.is_empty() {
                if let Some(idx) = sample.hw.nics.iter().position(|n| n.name == metric.device) {
                    format!("N{idx}")
                } else {
                    metric.device.clone()
                }
            } else {
                String::new()
            }
        }
        "battery.charge" => "B".into(),
        "other.uptime" => "U".into(),
        _ => "?".into(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
enum Edge {
    Bottom,
    Top,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug)]
struct PanelInfo {
    tray_reserve: Option<f32>,
    edge: Edge,
    area: Bounds<Pixels>,
    dark: Option<bool>,
}

fn edge_to_task_edge(edge: Edge) -> TaskEdge {
    match edge {
        Edge::Bottom => TaskEdge::Bottom,
        Edge::Top => TaskEdge::Top,
        Edge::Left => TaskEdge::Left,
        Edge::Right => TaskEdge::Right,
    }
}

fn requested_edge(edge: TaskEdge) -> Option<Edge> {
    match edge {
        TaskEdge::Auto => None,
        TaskEdge::Bottom => Some(Edge::Bottom),
        TaskEdge::Top => Some(Edge::Top),
        TaskEdge::Left => Some(Edge::Left),
        TaskEdge::Right => Some(Edge::Right),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct KdePanelInfo {
    floating: bool,
    thickness: Option<f32>,
    tray_side_applets: Vec<String>,
    start_side_applets: Vec<String>,
    tray_builtin_visible: usize,
}

fn parse_ini_sections(text: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut sections: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut current = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            current = line.to_owned();
            sections.entry(current.clone()).or_default();
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            sections
                .entry(current.clone())
                .or_default()
                .insert(k.trim().to_owned(), v.trim().to_owned());
        }
    }
    sections
}

fn parse_kde_panel_info(
    applets_rc: &str,
    shell_rc: &str,
    edge: Edge,
    primary_screen: bool,
) -> Option<KdePanelInfo> {
    let applets = parse_ini_sections(applets_rc);
    let target_loc = match edge {
        Edge::Bottom => "4",
        Edge::Top => "3",
        Edge::Left => "5",
        Edge::Right => "6",
    };

    let mut candidates: Vec<(String, i32, u64)> = Vec::new();
    for (section, map) in &applets {
        let Some(id) = section
            .strip_prefix("[Containments][")
            .and_then(|s| s.strip_suffix(']'))
        else {
            continue;
        };
        if id.contains(']') {
            continue;
        }
        if map.get("plugin").map(String::as_str) == Some("org.kde.panel")
            && map.get("location").map(String::as_str) == Some(target_loc)
        {
            let last_screen = map
                .get("lastScreen")
                .and_then(|v| v.parse::<i32>().ok())
                .unwrap_or(0);
            let num_id = id.parse::<u64>().unwrap_or(0);
            candidates.push((id.to_owned(), last_screen, num_id));
        }
    }
    if primary_screen {
        candidates.sort_by(|a, b| (b.1 == 0).cmp(&(a.1 == 0)).then_with(|| b.2.cmp(&a.2)));
    } else {
        // Avoid applying primary screen 0's tray reserve/floating state to a secondary monitor.
        candidates.retain(|c| c.1 > 0);
        candidates.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| b.2.cmp(&a.2)));
    }
    let panel_id = candidates.into_iter().next()?.0;

    let order_key = format!("[Containments][{panel_id}][General]");
    let applet_ids: Vec<&str> = applets
        .get(&order_key)
        .and_then(|m| m.get("AppletOrder"))
        .map(|s| s.split(';').filter(|p| !p.is_empty()).collect())
        .unwrap_or_default();

    let mut plugins = Vec::new();
    let mut systray_id: Option<String> = None;
    for aid in applet_ids {
        let sec = format!("[Containments][{panel_id}][Applets][{aid}]");
        if let Some(plugin) = applets.get(&sec).and_then(|m| m.get("plugin"))
            && !plugin.is_empty()
        {
            plugins.push(plugin.clone());
        }
        let cfg_sec = format!("[Containments][{panel_id}][Applets][{aid}][Configuration]");
        if let Some(tid) = applets
            .get(&cfg_sec)
            .and_then(|m| m.get("SystrayContainmentId"))
            .filter(|s| !s.is_empty())
        {
            systray_id = Some(tid.clone());
        }
    }

    // Margins separator is a narrow fixed spacer, not a flexible region divider.
    const SPLITTERS: &[&str] = &[
        "org.kde.plasma.icontasks",
        "org.kde.plasma.taskmanager",
        "org.kde.plasma.panelspacer",
    ];
    let first_split = plugins.iter().position(|p| SPLITTERS.contains(&p.as_str()));
    let systray_pos = plugins
        .iter()
        .position(|p| p == "org.kde.plasma.systemtray");
    // Stop searching for the tray-side split before systemtray so a spacer placed
    // between systemtray and the clock never drops the tray from the reserve calculation.
    let tray_search_end = systray_pos.unwrap_or(plugins.len());
    let tray_split = plugins[..tray_search_end]
        .iter()
        .rposition(|p| SPLITTERS.contains(&p.as_str()));
    let start_side_applets = first_split.map_or_else(Vec::new, |first| plugins[..first].to_vec());
    let tray_side_applets = match tray_split {
        Some(idx) => plugins[idx + 1..].to_vec(),
        None if systray_pos.is_some() => plugins[systray_pos.unwrap()..].to_vec(),
        None => plugins,
    };

    if systray_id.is_none() {
        for (section, map) in &applets {
            if let Some(id) = section
                .strip_prefix("[Containments][")
                .and_then(|s| s.strip_suffix(']'))
                && !id.contains(']')
                && map.get("plugin").map(String::as_str)
                    == Some("org.kde.plasma.private.systemtray")
            {
                systray_id = Some(id.to_owned());
                break;
            }
        }
    }

    const CORE_TRAY_BUILTINS: &[&str] = &[
        "org.kde.plasma.volume",
        "org.kde.plasma.networkmanagement",
        "org.kde.plasma.battery",
        "org.kde.plasma.brightness",
        "org.kde.plasma.bluetooth",
        "org.kde.plasma.clipboard",
        "org.kde.plasma.notifications",
    ];
    let tray_builtin_visible = systray_id
        .and_then(|tid| applets.get(&format!("[Containments][{tid}][General]")))
        .and_then(|general| {
            let extra = general.get("extraItems").map(String::as_str).unwrap_or("");
            let shown = general.get("shownItems").map(String::as_str).unwrap_or("");
            if extra.is_empty() && shown.is_empty() {
                return None;
            }
            let items: Vec<&str> = extra
                .split(',')
                .chain(shown.split(','))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            let count = CORE_TRAY_BUILTINS
                .iter()
                .filter(|b| items.contains(*b))
                .count();
            Some(count)
        })
        .unwrap_or(6);

    let shell = parse_ini_sections(shell_rc);
    let panel_sec = format!("[PlasmaViews][Panel {panel_id}]");
    let floating = shell
        .get(&panel_sec)
        .and_then(|m| m.get("floating"))
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
    let defaults_sec = format!("[PlasmaViews][Panel {panel_id}][Defaults]");
    let thickness = shell
        .get(&defaults_sec)
        .and_then(|m| m.get("thickness"))
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|&v| v > 0.);

    Some(KdePanelInfo {
        floating,
        thickness,
        tray_side_applets,
        start_side_applets,
        tray_builtin_visible,
    })
}

fn kde_panel_reserve(
    info: &KdePanelInfo,
    vertical: bool,
    placement: TaskPlacement,
    sni_count: usize,
    thickness: f32,
) -> f32 {
    let margin = if info.floating { 18. } else { 10. };
    if !vertical {
        match placement {
            TaskPlacement::Tray => {
                let icon_slot = (thickness * 0.64).clamp(24., 32.);
                let applets: f32 = info
                    .tray_side_applets
                    .iter()
                    .map(|p| match p.as_str() {
                        "org.kde.plasma.systemtray" => {
                            28. + ((info.tray_builtin_visible + sni_count) as f32) * icon_slot
                        }
                        "org.kde.plasma.digitalclock" => 90.,
                        "org.kde.plasma.showdesktop" | "org.kde.plasma.minimizeall" => 36.,
                        "org.kde.plasma.marginsseparator" => 8.,
                        p if p.starts_with("org.kde.plasma.systemmonitor") => 42.,
                        _ => 40.,
                    })
                    .sum();
                margin + applets + 18.
            }
            TaskPlacement::Start => {
                let applets: f32 = info
                    .start_side_applets
                    .iter()
                    .map(|p| match p.as_str() {
                        "org.kde.plasma.kickoff"
                        | "org.kde.plasma.kicker"
                        | "org.kde.plasma.kickerdash" => 44.,
                        "org.kde.plasma.pager" => 56.,
                        "org.kde.plasma.marginsseparator" => 8.,
                        _ => 40.,
                    })
                    .sum();
                margin + applets + 14.
            }
        }
    } else {
        match placement {
            TaskPlacement::Tray => {
                let applets: f32 = info
                    .tray_side_applets
                    .iter()
                    .map(|p| match p.as_str() {
                        "org.kde.plasma.systemtray" => {
                            28. + ((info.tray_builtin_visible + sni_count) as f32) * 26.
                        }
                        "org.kde.plasma.digitalclock" => 52.,
                        "org.kde.plasma.marginsseparator" => 8.,
                        _ => 38.,
                    })
                    .sum();
                margin + applets + 18.
            }
            TaskPlacement::Start => {
                let applets: f32 = info
                    .start_side_applets
                    .iter()
                    .map(|p| match p.as_str() {
                        "org.kde.plasma.kickoff"
                        | "org.kde.plasma.kicker"
                        | "org.kde.plasma.kickerdash" => 44.,
                        "org.kde.plasma.pager" => 48.,
                        _ => 38.,
                    })
                    .sum();
                margin + applets + 14.
            }
        }
    }
}

struct CachedKdeConfig {
    checked_at: Instant,
    applets_mtime: Option<SystemTime>,
    shell_mtime: Option<SystemTime>,
    applets_rc: String,
    shell_rc: String,
}

static KDE_CONFIG_CACHE: Mutex<Option<CachedKdeConfig>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
struct PlasmaRect {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
struct PlasmaWidget {
    #[serde(rename = "type")]
    kind: String,
    geometry: PlasmaRect,
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
struct PlasmaPanel {
    location: String,
    screen: PlasmaRect,
    thickness: f32,
    floating: bool,
    alignment: String,
    offset: f32,
    minimum: f32,
    maximum: f32,
    widgets: Vec<PlasmaWidget>,
}

static WAYLAND_PLASMA_PANELS: Mutex<Vec<PlasmaPanel>> = Mutex::new(Vec::new());

fn is_kde_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        && std::env::var_os("XDG_CURRENT_DESKTOP")
            .is_some_and(|v| v.to_string_lossy().to_ascii_uppercase().contains("KDE"))
}

async fn read_plasma_panels(connection: &zbus::Connection) -> Option<Vec<PlasmaPanel>> {
    // Plasma exposes widget geometry on Wayland through its scripting API.
    // Only read properties; never change the user's panel configuration.
    const SCRIPT: &str = r#"print(JSON.stringify(panels().map(function(p) {
        return {location:p.location, screen:screenGeometry(p.screen),
            thickness:p.formFactor === "vertical" ? p.width : p.height,
            floating:p.floating, alignment:p.alignment, offset:p.offset,
            minimum:p.minimumLength, maximum:p.maximumLength,
            widgets:p.widgets().map(function(w) { return {type:w.type, geometry:w.geometry}; })};
    })))"#;
    let reply = connection
        .call_method(
            Some("org.kde.plasmashell"),
            "/PlasmaShell",
            Some("org.kde.PlasmaShell"),
            "evaluateScript",
            &(SCRIPT,),
        )
        .await
        .ok()?;
    let json: String = reply.body().deserialize().ok()?;
    serde_json::from_str(&json).ok()
}

async fn poll_plasma_panels(
    connection: Option<zbus::Connection>,
) -> (Option<zbus::Connection>, Option<Vec<PlasmaPanel>>) {
    let connection = match connection {
        Some(connection) => connection,
        None => {
            let Ok(builder) = zbus::connection::Builder::session() else {
                return (None, None);
            };
            let Ok(connection) = builder.method_timeout(Duration::from_secs(2)).build().await
            else {
                return (None, None);
            };
            connection
        }
    };
    let panels = read_plasma_panels(&connection).await;
    (panels.as_ref().map(|_| connection), panels)
}

fn plasma_panel_gap(panel: &PlasmaPanel, edge: Edge) -> f32 {
    if !panel.floating {
        return 0.;
    }
    let vertical = matches!(edge, Edge::Left | Edge::Right);
    let leading = panel
        .widgets
        .iter()
        .filter_map(|widget| {
            let rect = &widget.geometry;
            let (position, extent) = if vertical {
                (rect.x, rect.width)
            } else {
                (rect.y, rect.height)
            };
            // Applets are centered within the panel's thickness. Prefer the one
            // spanning the thickness to avoid rounding from small icons.
            (extent > 0.).then_some((extent, position - (panel.thickness - extent) / 2.))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, position)| position);
    let Some(leading) = leading else { return 8. };
    // Plasma keeps the layer surface's fixed padding even when it retracts
    // the floating panel. Widget scene coordinates move as floatingness changes.
    // The default Plasma padding is 8 logical pixels on each side.
    match edge {
        Edge::Top | Edge::Left => leading.clamp(0., 8.),
        Edge::Bottom | Edge::Right => (16. - leading).clamp(0., 8.),
    }
}

fn plasma_panel_position(
    panels: &[PlasmaPanel],
    screen: &Screen,
    edge: Edge,
    placement: TaskPlacement,
) -> Option<(PanelInfo, f32)> {
    let location = match edge {
        Edge::Bottom => "bottom",
        Edge::Top => "top",
        Edge::Left => "left",
        Edge::Right => "right",
    };
    let sx = f32::from(screen.area.origin.x);
    let sy = f32::from(screen.area.origin.y);
    let sw = f32::from(screen.area.size.width);
    let sh = f32::from(screen.area.size.height);
    let panel = panels.iter().find(|p| {
        p.location == location
            && (p.screen.x - sx).abs() < 2.
            && (p.screen.y - sy).abs() < 2.
            && (p.screen.width - sw).abs() < 2.
            && (p.screen.height - sh).abs() < 2.
            && p.thickness >= 16.
    })?;
    let vertical = matches!(edge, Edge::Left | Edge::Right);
    let length = if vertical { sh } else { sw };
    let axis = |r: &PlasmaRect| {
        if vertical {
            (r.y, r.height)
        } else {
            (r.x, r.width)
        }
    };
    let widgets: Vec<_> = panel
        .widgets
        .iter()
        .filter(|w| {
            let (_, extent) = axis(&w.geometry);
            extent > 0.
        })
        .collect();
    let first = widgets
        .iter()
        .map(|w| axis(&w.geometry).0)
        .reduce(f32::min)?;
    let last = widgets
        .iter()
        .map(|w| {
            let (start, extent) = axis(&w.geometry);
            start + extent
        })
        .reduce(f32::max)?;
    // Widget coordinates are local to the panel. Account for a shorter, aligned panel.
    let panel_length = (last + first).clamp(
        panel.minimum.max(1.).min(length),
        panel.maximum.max(panel.minimum).min(length).max(1.),
    );
    let panel_start = match panel.alignment.as_str() {
        "left" | "top" => 0.,
        "right" | "bottom" => length - panel_length,
        _ => (length - panel_length) / 2.,
    } + panel.offset;
    let boundary = match placement {
        TaskPlacement::Tray => widgets
            .iter()
            .find(|w| w.kind == "org.kde.plasma.systemtray")
            .map(|w| axis(&w.geometry).0)?,
        TaskPlacement::Start => widgets
            .iter()
            .find(|w| {
                matches!(
                    w.kind.as_str(),
                    "org.kde.plasma.icontasks"
                        | "org.kde.plasma.taskmanager"
                        | "org.kde.plasma.panelspacer"
                )
            })
            .map(|w| axis(&w.geometry).0)?,
    } + panel_start;
    let reserve = match placement {
        TaskPlacement::Tray => length - boundary + 6.,
        TaskPlacement::Start => boundary + 6.,
    }
    .clamp(0., length);
    let thickness = panel.thickness.min(if vertical { sw } else { sh });
    let gap = plasma_panel_gap(panel, edge);
    let area = match edge {
        Edge::Bottom => Bounds::new(
            point(px(sx), px(sy + sh - gap - thickness)),
            size(px(sw), px(thickness)),
        ),
        Edge::Top => Bounds::new(point(px(sx), px(sy + gap)), size(px(sw), px(thickness))),
        Edge::Left => Bounds::new(point(px(sx + gap), px(sy)), size(px(thickness), px(sh))),
        Edge::Right => Bounds::new(
            point(px(sx + sw - gap - thickness), px(sy)),
            size(px(thickness), px(sh)),
        ),
    };
    Some((
        PanelInfo {
            edge,
            area,
            tray_reserve: None,
            dark: None,
        },
        reserve,
    ))
}

fn kde_panel_info(edge: Edge, primary_screen: bool) -> Option<KdePanelInfo> {
    let is_kde = std::env::var_os("XDG_CURRENT_DESKTOP")
        .is_some_and(|v| v.to_string_lossy().to_ascii_uppercase().contains("KDE"));
    if !is_kde {
        return None;
    }
    let config_dir = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    let applets_path = config_dir.join("plasma-org.kde.plasma.desktop-appletsrc");
    let shell_path = config_dir.join("plasmashellrc");

    let mut guard = KDE_CONFIG_CACHE.lock().ok()?;
    let now = Instant::now();
    let needs_refresh = guard
        .as_ref()
        .is_none_or(|c| now.saturating_duration_since(c.checked_at) >= Duration::from_secs(5));
    if needs_refresh {
        let a_mtime = fs::metadata(&applets_path).and_then(|m| m.modified()).ok();
        let s_mtime = fs::metadata(&shell_path).and_then(|m| m.modified()).ok();
        let applets_rc = if guard
            .as_ref()
            .is_some_and(|c| c.applets_mtime == a_mtime && !c.applets_rc.is_empty())
        {
            guard.as_ref().unwrap().applets_rc.clone()
        } else {
            fs::read_to_string(&applets_path).unwrap_or_default()
        };
        let shell_rc = if guard
            .as_ref()
            .is_some_and(|c| c.shell_mtime == s_mtime && !c.shell_rc.is_empty())
        {
            guard.as_ref().unwrap().shell_rc.clone()
        } else {
            fs::read_to_string(&shell_path).unwrap_or_default()
        };
        *guard = Some(CachedKdeConfig {
            checked_at: now,
            applets_mtime: a_mtime,
            shell_mtime: s_mtime,
            applets_rc,
            shell_rc,
        });
    }
    let cached = guard.as_ref()?;
    parse_kde_panel_info(&cached.applets_rc, &cached.shell_rc, edge, primary_screen)
}

fn estimate_auto_reserve(
    edge: Edge,
    placement: TaskPlacement,
    sni_count: usize,
    panel_thickness: Option<f32>,
    screen_length: f32,
    primary_screen: bool,
) -> f32 {
    let vertical = matches!(edge, Edge::Left | Edge::Right);
    let raw = if let Some(info) = kde_panel_info(edge, primary_screen) {
        let thickness = panel_thickness
            .or(info.thickness)
            .unwrap_or(44.)
            .clamp(24., 96.);
        kde_panel_reserve(&info, vertical, placement, sni_count, thickness)
    } else {
        match placement {
            TaskPlacement::Tray => 160. + (sni_count as f32) * 28.,
            TaskPlacement::Start => 56.,
        }
    };
    raw.clamp(0., (screen_length * 0.65).max(160.))
}

fn total_reserve(auto_reserve: f32, offset: i16) -> f32 {
    (auto_reserve + f32::from(offset)).max(0.)
}

struct X11Atoms {
    active_window: u32,
    showing_desktop: u32,
    wm_state: u32,
    wm_state_fullscreen: u32,
    wm_state_max_vert: u32,
    wm_state_max_horz: u32,
    wm_state_hidden: u32,
    wm_state_shaded: u32,
    current_desktop: u32,
    wm_desktop: u32,
    client_list: u32,
    wm_window_type: u32,
    wm_window_type_dock: u32,
    wm_strut_partial: u32,
    wm_strut: u32,
    kde_blur_behind_region: u32,
}

impl X11Atoms {
    fn intern(conn: &RustConnection) -> Option<Self> {
        let atom = |name: &[u8]| {
            conn.intern_atom(false, name)
                .ok()?
                .reply()
                .ok()
                .map(|r| r.atom)
        };
        Some(Self {
            active_window: atom(b"_NET_ACTIVE_WINDOW")?,
            showing_desktop: atom(b"_NET_SHOWING_DESKTOP")?,
            wm_state: atom(b"_NET_WM_STATE")?,
            wm_state_fullscreen: atom(b"_NET_WM_STATE_FULLSCREEN")?,
            wm_state_max_vert: atom(b"_NET_WM_STATE_MAXIMIZED_VERT")?,
            wm_state_max_horz: atom(b"_NET_WM_STATE_MAXIMIZED_HORZ")?,
            wm_state_hidden: atom(b"_NET_WM_STATE_HIDDEN")?,
            wm_state_shaded: atom(b"_NET_WM_STATE_SHADED")?,
            current_desktop: atom(b"_NET_CURRENT_DESKTOP")?,
            wm_desktop: atom(b"_NET_WM_DESKTOP")?,
            client_list: atom(b"_NET_CLIENT_LIST")?,
            wm_window_type: atom(b"_NET_WM_WINDOW_TYPE")?,
            wm_window_type_dock: atom(b"_NET_WM_WINDOW_TYPE_DOCK")?,
            wm_strut_partial: atom(b"_NET_WM_STRUT_PARTIAL")?,
            wm_strut: atom(b"_NET_WM_STRUT")?,
            kde_blur_behind_region: atom(b"_KDE_NET_WM_BLUR_BEHIND_REGION")?,
        })
    }
}

struct NativeTaskbarX11 {
    conn: RustConnection,
    window: u32,
    root: u32,
    mapped: bool,
    atoms: X11Atoms,
    watched_dock: Option<u32>,
    last_panel: Option<(Instant, Option<PanelInfo>)>,
    last_monitors_check: Option<Instant>,
}

impl NativeTaskbarX11 {
    fn new(window: &Window) -> Option<Self> {
        let handle = HasWindowHandle::window_handle(window).ok()?.as_raw();
        let id = match handle {
            RawWindowHandle::Xcb(h) => h.window.get(),
            RawWindowHandle::Xlib(h) => u32::try_from(h.window).ok()?,
            _ => return None,
        };
        let (conn, index) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(index)?.root;
        let atoms = X11Atoms::intern(&conn)?;
        Some(Self {
            conn,
            window: id,
            root,
            mapped: true,
            atoms,
            watched_dock: None,
            last_panel: None,
            last_monitors_check: None,
        })
    }

    fn watch_dock(&mut self, dock: Option<u32>) {
        if self.watched_dock == dock {
            return;
        }
        if let Some(old) = self.watched_dock.take() {
            let _ = self.conn.change_window_attributes(
                old,
                &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
            );
            let _ = shape::select_input(&self.conn, old, false);
        }
        if let Some(win) = dock {
            let _ = self.conn.change_window_attributes(
                win,
                &ChangeWindowAttributesAux::new()
                    .event_mask(EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY),
            );
            let _ = shape::select_input(&self.conn, win, true);
            self.watched_dock = Some(win);
        }
        let _ = self.conn.flush();
    }

    fn drain_dock_events(&mut self) -> bool {
        let mut changed = false;
        while let Ok(Some(event)) = self.conn.poll_for_event() {
            match event {
                Event::PropertyNotify(e) if self.watched_dock == Some(e.window) => {
                    if e.atom == self.atoms.kde_blur_behind_region
                        || e.atom == self.atoms.wm_strut_partial
                        || e.atom == self.atoms.wm_strut
                    {
                        changed = true;
                    }
                }
                Event::ShapeNotify(e)
                    if self.watched_dock == Some(e.affected_window)
                        && e.shape_kind == shape::SK::BOUNDING =>
                {
                    changed = true;
                }
                Event::ConfigureNotify(e) if self.watched_dock == Some(e.window) => {
                    changed = true;
                }
                Event::UnmapNotify(e) if self.watched_dock == Some(e.window) => {
                    self.watched_dock = None;
                    changed = true;
                }
                Event::DestroyNotify(e) if self.watched_dock == Some(e.window) => {
                    self.watched_dock = None;
                    changed = true;
                }
                _ => {}
            }
        }
        if changed {
            self.last_panel = None;
        }
        changed
    }

    fn set_geometry(&self, bounds: Bounds<Pixels>, scale: f32) {
        if scale <= 0. {
            return;
        }
        let x = (f32::from(bounds.origin.x) * scale).round() as i32;
        let y = (f32::from(bounds.origin.y) * scale).round() as i32;
        let w = (f32::from(bounds.size.width) * scale).round().max(1.) as u32;
        let h = (f32::from(bounds.size.height) * scale).round().max(1.) as u32;
        let _ = self.conn.configure_window(
            self.window,
            &ConfigureWindowAux::new()
                .x(x)
                .y(y)
                .width(w)
                .height(h)
                .stack_mode(StackMode::ABOVE),
        );
        let _ = self.conn.flush();
    }

    fn ensure_above(&self) {
        let _ = self.conn.configure_window(
            self.window,
            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
        );
        let _ = self.conn.flush();
    }

    fn query_root_pointer(&self, scale: f32) -> Option<(f32, f32)> {
        if scale <= 0. {
            return None;
        }
        let reply = self.conn.query_pointer(self.root).ok()?.reply().ok()?;
        Some((
            f32::from(reply.root_x) / scale,
            f32::from(reply.root_y) / scale,
        ))
    }

    fn cached_panel(
        &mut self,
        screen: &Screen,
        bar_bounds: Option<Bounds<Pixels>>,
        dragging: bool,
        need_dark: bool,
        tray_count: Option<usize>,
    ) -> Option<PanelInfo> {
        if !dragging {
            let _ = self.drain_dock_events();
        }
        let now = Instant::now();
        if dragging && let Some((_, cached)) = &self.last_panel {
            return *cached;
        }
        // A notification can change the visible tray without changing the panel geometry.
        let ttl = if tray_count.is_some()
            && self
                .last_panel
                .is_some_and(|(_, p)| p.is_some_and(|p| p.tray_reserve.is_some()))
        {
            Duration::from_millis(500)
        } else {
            Duration::from_secs(2)
        };
        if let Some((ts, cached)) = &self.last_panel
            && now.saturating_duration_since(*ts) < ttl
            && (!need_dark || cached.is_none_or(|p| p.dark.is_some()))
        {
            return *cached;
        }
        let prev_dark = self.last_panel.and_then(|(_, p)| p.and_then(|i| i.dark));
        let found = x11_panel_with(
            &self.conn,
            self.root,
            &self.atoms,
            screen,
            self.window,
            bar_bounds,
            prev_dark,
            need_dark,
            tray_count,
        );
        self.watch_dock(found.map(|(_, win)| win));
        let info = found.map(|(info, _)| info);
        self.last_panel = Some((now, info));
        info
    }

    fn set_fullscreen_hidden(&mut self, screen: &Screen) {
        if screen.scale <= 0. {
            return;
        }
        let mut fullscreen = false;
        if let Some(active) = self
            .conn
            .get_property(
                false,
                self.root,
                self.atoms.active_window,
                AtomEnum::WINDOW,
                0,
                1,
            )
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32()?.next())
            .filter(|&w| w != 0 && w != self.window)
        {
            let has_fs = self
                .conn
                .get_property(false, active, self.atoms.wm_state, AtomEnum::ATOM, 0, 32)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some_and(|r| {
                    r.value32()
                        .is_some_and(|mut v| v.any(|a| a == self.atoms.wm_state_fullscreen))
                });
            if has_fs
                && let (Some(geo), Some(pos)) = (
                    self.conn
                        .get_geometry(active)
                        .ok()
                        .and_then(|c| c.reply().ok()),
                    self.conn
                        .translate_coordinates(active, self.root, 0, 0)
                        .ok()
                        .and_then(|c| c.reply().ok()),
                )
            {
                let ax = i32::from(pos.dst_x);
                let ay = i32::from(pos.dst_y);
                let aw = i32::from(geo.width);
                let ah = i32::from(geo.height);
                let sx = (f32::from(screen.area.origin.x) * screen.scale).round() as i32;
                let sy = (f32::from(screen.area.origin.y) * screen.scale).round() as i32;
                let sw = (f32::from(screen.area.size.width) * screen.scale).round() as i32;
                let sh = (f32::from(screen.area.size.height) * screen.scale).round() as i32;
                if ax < sx + sw && ax + aw > sx && ay < sy + sh && ay + ah > sy {
                    fullscreen = true;
                }
            }
        }
        if fullscreen {
            if self.mapped {
                let _ = self.conn.unmap_window(self.window);
                let _ = self.conn.flush();
                self.mapped = false;
            }
        } else if !self.mapped {
            let _ = self.conn.map_window(self.window);
            let _ = self.conn.configure_window(
                self.window,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            );
            let _ = self.conn.flush();
            self.mapped = true;
        }
    }
}

fn has_maximized_window_on(
    conn: &RustConnection,
    root: u32,
    atoms: &X11Atoms,
    screen: &Screen,
    wins: &[u32],
    self_win: u32,
) -> bool {
    let scale = screen.scale;
    if scale <= 0. {
        return false;
    }
    let showing_desktop_cookie = conn
        .get_property(false, root, atoms.showing_desktop, AtomEnum::CARDINAL, 0, 1)
        .ok();
    let cur_desktop_cookie = conn
        .get_property(false, root, atoms.current_desktop, AtomEnum::CARDINAL, 0, 1)
        .ok();
    if showing_desktop_cookie
        .and_then(|c| c.reply().ok())
        .and_then(|r| r.value32()?.next())
        .is_some_and(|v| v != 0)
    {
        return false;
    }
    let state_cookies: Vec<_> = wins
        .iter()
        .copied()
        .filter(|&w| w != 0 && w != self_win)
        .filter_map(|w| {
            let cookie = conn
                .get_property(false, w, atoms.wm_state, AtomEnum::ATOM, 0, 32)
                .ok()?;
            Some((w, cookie))
        })
        .collect();
    let current_desktop = cur_desktop_cookie
        .and_then(|c| c.reply().ok())
        .and_then(|r| r.value32()?.next());
    let max_wins: Vec<u32> = state_cookies
        .into_iter()
        .filter_map(|(w, cookie)| {
            let reply = cookie.reply().ok()?;
            let mut has_v = false;
            let mut has_h = false;
            let mut hidden = false;
            for atom in reply.value32()? {
                if atom == atoms.wm_state_max_vert {
                    has_v = true;
                } else if atom == atoms.wm_state_max_horz {
                    has_h = true;
                } else if atom == atoms.wm_state_hidden || atom == atoms.wm_state_shaded {
                    hidden = true;
                }
            }
            (has_v && has_h && !hidden).then_some(w)
        })
        .collect();
    if max_wins.is_empty() {
        return false;
    }
    let desktop_cookies: Vec<_> = max_wins
        .iter()
        .copied()
        .map(|win| {
            let desk = current_desktop.and_then(|_| {
                conn.get_property(false, win, atoms.wm_desktop, AtomEnum::CARDINAL, 0, 1)
                    .ok()
            });
            (win, desk)
        })
        .collect();
    let sx = (f32::from(screen.area.origin.x) * scale).round() as i32;
    let sy = (f32::from(screen.area.origin.y) * scale).round() as i32;
    let sw = (f32::from(screen.area.size.width) * scale).round() as i32;
    let sh = (f32::from(screen.area.size.height) * scale).round() as i32;
    for (win, desk_cookie) in desktop_cookies {
        if let Some(cur) = current_desktop
            && let Some(win_desk) = desk_cookie
                .and_then(|c| c.reply().ok())
                .and_then(|r| r.value32()?.next())
            && win_desk != cur
            && win_desk != 0xFFFF_FFFF
        {
            continue;
        }
        let attr_cookie = conn.get_window_attributes(win).ok();
        let geo_cookie = conn.get_geometry(win).ok();
        let pos_cookie = conn.translate_coordinates(win, root, 0, 0).ok();
        let Some(attrs) = attr_cookie.and_then(|c| c.reply().ok()) else {
            continue;
        };
        if attrs.map_state != MapState::VIEWABLE {
            continue;
        }
        let Some(geo) = geo_cookie.and_then(|c| c.reply().ok()) else {
            continue;
        };
        let Some(pos) = pos_cookie.and_then(|c| c.reply().ok()) else {
            continue;
        };
        let ax = i32::from(pos.dst_x);
        let ay = i32::from(pos.dst_y);
        let aw = i32::from(geo.width);
        let ah = i32::from(geo.height);
        if ax < sx + sw && ax + aw > sx && ay < sy + sh && ay + ah > sy {
            return true;
        }
    }
    false
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct DockVisualHints {
    blur_bbox: Option<(f32, f32, f32, f32)>,
    shape_bbox: Option<(f32, f32, f32, f32)>,
    configured_thickness: Option<f32>,
}

fn parse_blur_behind_bbox(
    values: &[u32],
    dock_w_phys: u16,
    dock_h_phys: u16,
    scale: f32,
) -> Option<(f32, f32, f32, f32)> {
    if scale <= 0.
        || dock_w_phys == 0
        || dock_h_phys == 0
        || values.is_empty()
        || !values.len().is_multiple_of(4)
    {
        return None;
    }
    let max_w = i32::from(dock_w_phys);
    let max_h = i32::from(dock_h_phys);
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    for chunk in values.chunks_exact(4) {
        let rx = chunk[0] as i32;
        let ry = chunk[1] as i32;
        let rw = i32::try_from(chunk[2]).unwrap_or(i32::MAX);
        let rh = i32::try_from(chunk[3]).unwrap_or(i32::MAX);
        if rw <= 0 || rh <= 0 {
            continue;
        }
        let x0 = rx.clamp(0, max_w);
        let y0 = ry.clamp(0, max_h);
        let x1 = rx.saturating_add(rw).clamp(0, max_w);
        let y1 = ry.saturating_add(rh).clamp(0, max_h);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        min_x = min_x.min(x0);
        min_y = min_y.min(y0);
        max_x = max_x.max(x1);
        max_y = max_y.max(y1);
    }
    (min_x < max_x && min_y < max_y).then(|| {
        (
            min_x as f32 / scale,
            min_y as f32 / scale,
            max_x as f32 / scale,
            max_y as f32 / scale,
        )
    })
}

fn parse_shape_bounding_bbox(
    rects: &[Rectangle],
    dock_w_phys: u16,
    dock_h_phys: u16,
    scale: f32,
) -> Option<(f32, f32, f32, f32)> {
    if scale <= 0. || dock_w_phys == 0 || dock_h_phys == 0 || rects.is_empty() {
        return None;
    }
    let max_w = i32::from(dock_w_phys);
    let max_h = i32::from(dock_h_phys);
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    for r in rects {
        let x0 = i32::from(r.x).clamp(0, max_w);
        let y0 = i32::from(r.y).clamp(0, max_h);
        let x1 = (i32::from(r.x) + i32::from(r.width)).clamp(0, max_w);
        let y1 = (i32::from(r.y) + i32::from(r.height)).clamp(0, max_h);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        min_x = min_x.min(x0);
        min_y = min_y.min(y0);
        max_x = max_x.max(x1);
        max_y = max_y.max(y1);
    }
    (min_x < max_x && min_y < max_y).then(|| {
        (
            min_x as f32 / scale,
            min_y as f32 / scale,
            max_x as f32 / scale,
            max_y as f32 / scale,
        )
    })
}

fn read_dock_visual_hints(
    conn: &RustConnection,
    win: u32,
    atoms: &X11Atoms,
    dock_w_phys: u16,
    dock_h_phys: u16,
    scale: f32,
) -> DockVisualHints {
    let blur_cookie = conn
        .get_property(
            false,
            win,
            atoms.kde_blur_behind_region,
            AtomEnum::CARDINAL,
            0,
            4096,
        )
        .ok();
    let shape_cookie = shape::get_rectangles(conn, win, shape::SK::BOUNDING).ok();
    let blur_bbox = blur_cookie
        .and_then(|c| c.reply().ok())
        .filter(|r| r.bytes_after == 0)
        .and_then(|r| {
            let vals: Vec<u32> = r.value32()?.collect();
            parse_blur_behind_bbox(&vals, dock_w_phys, dock_h_phys, scale)
        });
    let shape_bbox = shape_cookie
        .and_then(|c| c.reply().ok())
        .and_then(|r| parse_shape_bounding_bbox(&r.rectangles, dock_w_phys, dock_h_phys, scale));
    DockVisualHints {
        blur_bbox,
        shape_bbox,
        configured_thickness: None,
    }
}

fn derive_panel_strip_with_hints(
    screen_area: Bounds<Pixels>,
    root_size: (f32, f32),
    win_rect: (f32, f32, f32, f32),
    struts: Option<[f32; 4]>,
    floating_fallback: bool,
    hints: DockVisualHints,
) -> Option<(PanelInfo, bool)> {
    let (x, y, w, h) = win_rect;
    let sx = f32::from(screen_area.origin.x);
    let sy = f32::from(screen_area.origin.y);
    let sw = f32::from(screen_area.size.width);
    let sh = f32::from(screen_area.size.height);
    if x + w <= sx || x >= sx + sw || y + h <= sy || y >= sy + sh {
        return None;
    }
    let edge = if w >= h && h <= 200. {
        if (y - sy).abs() < 36. {
            Some(Edge::Top)
        } else if (y + h - (sy + sh)).abs() < 36. {
            Some(Edge::Bottom)
        } else {
            None
        }
    } else if h > w && w <= 200. {
        if (x - sx).abs() < 36. {
            Some(Edge::Left)
        } else if (x + w - (sx + sw)).abs() < 36. {
            Some(Edge::Right)
        } else {
            None
        }
    } else {
        None
    }?;

    let mut cx = x.max(sx);
    let mut cy = y.max(sy);
    let mut cw = ((x + w).min(sx + sw) - cx).max(1.);
    let mut ch = ((y + h).min(sy + sh) - cy).max(1.);

    let strut_thick = struts.and_then(|[left, right, top, bottom]| {
        let (root_w, root_h) = root_size;
        let left_gap = sx.max(0.);
        let right_gap = (root_w - (sx + sw)).max(0.);
        let top_gap = sy.max(0.);
        let bottom_gap = (root_h - (sy + sh)).max(0.);
        match edge {
            Edge::Top => {
                let s = (top - top_gap).max(0.);
                ((y - sy).abs() < 4. && s > 0. && s <= ch).then_some(s)
            }
            Edge::Bottom => {
                let s = (bottom - bottom_gap).max(0.);
                ((y + h - (sy + sh)).abs() < 4. && s > 0. && s <= ch).then_some(s)
            }
            Edge::Left => {
                let s = (left - left_gap).max(0.);
                ((x - sx).abs() < 4. && s > 0. && s <= cw).then_some(s)
            }
            Edge::Right => {
                let s = (right - right_gap).max(0.);
                ((x + w - (sx + sw)).abs() < 4. && s > 0. && s <= cw).then_some(s)
            }
        }
    });
    let ref_thick = strut_thick.or(hints.configured_thickness);
    let mut visual_resolved = false;

    // 1. Prefer live KDE blur-behind region along the thickness axis. Keep the length axis
    // aligned with the dock window so applets (centered in containmentParent) do not shift horizontally.
    if let Some((bx0, by0, bx1, by1)) = hints.blur_bbox {
        let bw = bx1 - bx0;
        let bh = by1 - by0;
        match edge {
            Edge::Top | Edge::Bottom => {
                let full_window_with_smaller_strut =
                    by0 <= 0.5 && by1 >= h - 0.5 && strut_thick.is_some_and(|s| s < h - 4.);
                if !full_window_with_smaller_strut
                    && bh >= 16.
                    && bh <= h + 2.
                    && bw >= (w * 0.4).min(64.)
                {
                    let thick = match ref_thick {
                        Some(t) if (t - bh).abs() <= 4. => t.min(h),
                        _ => bh.min(h),
                    };
                    let mid = y + (by0 + by1) * 0.5;
                    cy = (mid - thick * 0.5).clamp(y, (y + h - thick).max(y));
                    ch = thick;
                    visual_resolved = true;
                }
            }
            Edge::Left | Edge::Right => {
                let full_window_with_smaller_strut =
                    bx0 <= 0.5 && bx1 >= w - 0.5 && strut_thick.is_some_and(|s| s < w - 4.);
                if !full_window_with_smaller_strut
                    && bw >= 16.
                    && bw <= w + 2.
                    && bh >= (h * 0.4).min(64.)
                {
                    let thick = match ref_thick {
                        Some(t) if (t - bw).abs() <= 4. => t.min(w),
                        _ => bw.min(w),
                    };
                    let mid = x + (bx0 + bx1) * 0.5;
                    cx = (mid - thick * 0.5).clamp(x, (x + w - thick).max(x));
                    cw = thick;
                    visual_resolved = true;
                }
            }
        }
    }

    // 2. Fallback to strict X11 ShapeBounding sub-region (always updated by Plasma's setMask,
    // including when blur is disabled or compositing is off).
    if !visual_resolved && let Some((sx0, sy0, sx1, sy1)) = hints.shape_bbox {
        let sw_ = sx1 - sx0;
        let sh_ = sy1 - sy0;
        match edge {
            Edge::Bottom => {
                let strict = sy0 > 0.5;
                if strict
                    && sh_ >= 16.
                    && sw_ >= (w * 0.4).min(64.)
                    && strut_thick.is_none_or(|s| sh_ >= s - 4.)
                {
                    let thick = match ref_thick {
                        Some(t) if t >= 16. && t <= sh_ + 2. => t.min(h),
                        _ => sh_.min(h),
                    };
                    cy = (y + sy0).clamp(y, (y + h - thick).max(y));
                    ch = thick;
                    visual_resolved = true;
                }
            }
            Edge::Top => {
                let strict = sy1 < h - 0.5;
                if strict
                    && sh_ >= 16.
                    && sw_ >= (w * 0.4).min(64.)
                    && strut_thick.is_none_or(|s| sh_ >= s - 4.)
                {
                    let thick = match ref_thick {
                        Some(t) if t >= 16. && t <= sh_ + 2. => t.min(h),
                        _ => sh_.min(h),
                    };
                    cy = (y + sy1 - thick).clamp(y, (y + h - thick).max(y));
                    ch = thick;
                    visual_resolved = true;
                }
            }
            Edge::Right => {
                let strict = sx0 > 0.5;
                if strict
                    && sw_ >= 16.
                    && sh_ >= (h * 0.4).min(64.)
                    && strut_thick.is_none_or(|s| sw_ >= s - 4.)
                {
                    let thick = match ref_thick {
                        Some(t) if t >= 16. && t <= sw_ + 2. => t.min(w),
                        _ => sw_.min(w),
                    };
                    cx = (x + sx0).clamp(x, (x + w - thick).max(x));
                    cw = thick;
                    visual_resolved = true;
                }
            }
            Edge::Left => {
                let strict = sx1 < w - 0.5;
                if strict
                    && sw_ >= 16.
                    && sh_ >= (h * 0.4).min(64.)
                    && strut_thick.is_none_or(|s| sw_ >= s - 4.)
                {
                    let thick = match ref_thick {
                        Some(t) if t >= 16. && t <= sw_ + 2. => t.min(w),
                        _ => sw_.min(w),
                    };
                    cx = (x + sx1 - thick).clamp(x, (x + w - thick).max(x));
                    cw = thick;
                    visual_resolved = true;
                }
            }
        }
    }

    // 3. Fallback to EWMH struts and estimated floating lift when no live mask sub-region exists.
    if !visual_resolved && let Some(s) = strut_thick {
        match edge {
            Edge::Top => {
                let gap = if floating_fallback && ch > s {
                    ((ch - s) / 2.).clamp(4., 12.)
                } else {
                    0.
                };
                cy = sy + gap;
                ch = s;
            }
            Edge::Bottom => {
                let gap = if floating_fallback && ch > s {
                    ((ch - s) / 2.).clamp(4., 12.)
                } else {
                    0.
                };
                cy = sy + sh - s - gap;
                ch = s;
            }
            Edge::Left => {
                let gap = if floating_fallback && cw > s {
                    ((cw - s) / 2.).clamp(4., 12.)
                } else {
                    0.
                };
                cx = sx + gap;
                cw = s;
            }
            Edge::Right => {
                let gap = if floating_fallback && cw > s {
                    ((cw - s) / 2.).clamp(4., 12.)
                } else {
                    0.
                };
                cx = sx + sw - s - gap;
                cw = s;
            }
        }
    }

    let cx = cx.max(sx);
    let cy = cy.max(sy);
    let cw = ((cx + cw).min(sx + sw) - cx).max(1.);
    let ch = ((cy + ch).min(sy + sh) - cy).max(1.);
    Some((
        PanelInfo {
            edge,
            area: Bounds::new(point(px(cx), px(cy)), size(px(cw), px(ch))),
            tray_reserve: None,
            dark: None,
        },
        visual_resolved,
    ))
}

#[cfg(test)]
fn derive_panel_strip(
    screen_area: Bounds<Pixels>,
    root_size: (f32, f32),
    win_rect: (f32, f32, f32, f32),
    struts: Option<[f32; 4]>,
    floating: bool,
) -> Option<PanelInfo> {
    derive_panel_strip_with_hints(
        screen_area,
        root_size,
        win_rect,
        struts,
        floating,
        DockVisualHints::default(),
    )
    .map(|(info, _)| info)
}

fn classify_dark_with_hysteresis(luminance: f32, prev_dark: Option<bool>) -> bool {
    match prev_dark {
        Some(true) => luminance < 152.0,
        Some(false) => luminance < 132.0,
        None => luminance < 142.0,
    }
}

fn collect_luminances_32bpp(
    data: &[u8],
    msb_first: bool,
    require_opaque: bool,
) -> Option<Vec<f32>> {
    if data.len() < 4 || !data.len().is_multiple_of(4) {
        return None;
    }
    let total = data.len() / 4;
    let mut lums = Vec::with_capacity(total);
    for px in data.chunks_exact(4) {
        let (r, g, b, a) = if msb_first {
            (px[1], px[2], px[3], px[0])
        } else {
            (px[2], px[1], px[0], px[3])
        };
        if require_opaque {
            if a < 220 {
                continue;
            }
            let unpremul = if a < 255 { 255.0 / f32::from(a) } else { 1.0 };
            let rf = (f32::from(r) * unpremul).min(255.0);
            let gf = (f32::from(g) * unpremul).min(255.0);
            let bf = (f32::from(b) * unpremul).min(255.0);
            lums.push(0.2126 * rf + 0.7152 * gf + 0.0722 * bf);
        } else {
            lums.push(0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b));
        }
    }
    if require_opaque && lums.len() * 2 < total {
        return None;
    }
    Some(lums)
}

fn median_f32(values: &mut [f32]) -> Option<f32> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f32::total_cmp);
    let mid = values.len() / 2;
    if values.len().is_multiple_of(2) {
        Some((values[mid - 1] + values[mid]) * 0.5)
    } else {
        Some(values[mid])
    }
}

#[cfg(test)]
fn median_luminance_32bpp(data: &[u8], msb_first: bool, require_opaque: bool) -> Option<f32> {
    let mut lums = collect_luminances_32bpp(data, msb_first, require_opaque)?;
    median_f32(&mut lums)
}

fn clamp_sample_rect(
    draw_w: u16,
    draw_h: u16,
    rect: (i32, i32, u16, u16),
) -> Option<(i16, i16, u16, u16)> {
    let (rx, ry, rw, rh) = rect;
    if rw == 0 || rh == 0 || draw_w == 0 || draw_h == 0 {
        return None;
    }
    let x = rx.clamp(0, i32::from(draw_w.saturating_sub(rw)));
    let y = ry.clamp(0, i32::from(draw_h.saturating_sub(rh)));
    let x16 = i16::try_from(x).ok()?;
    let y16 = i16::try_from(y).ok()?;
    let w = rw.min(draw_w.saturating_sub(x as u16));
    let h = rh.min(draw_h.saturating_sub(y as u16));
    if w == 0 || h == 0 {
        return None;
    }
    Some((x16, y16, w, h))
}

fn sample_drawable_luminances(
    conn: &RustConnection,
    drawable: u32,
    draw_w: u16,
    draw_h: u16,
    rect: (i32, i32, u16, u16),
    require_opaque: bool,
) -> Option<Vec<f32>> {
    let (x, y, w, h) = clamp_sample_rect(draw_w, draw_h, rect)?;
    let reply = conn
        .get_image(ImageFormat::Z_PIXMAP, drawable, x, y, w, h, u32::MAX)
        .ok()?
        .reply()
        .ok()?;
    // Reject 10-bit (depth 30) and low-depth visuals whose pixel layout is not 8-bit BGRA/BGRX.
    if !matches!(reply.depth, 24 | 32) {
        return None;
    }
    let expected = usize::from(w) * usize::from(h) * 4;
    if reply.data.len() != expected {
        return None;
    }
    let msb_first = conn.setup().image_byte_order == ImageOrder::MSB_FIRST;
    collect_luminances_32bpp(&reply.data, msb_first, require_opaque && reply.depth == 32)
}

// Look for a run of empty panel followed by an icon near the estimated tray boundary.
// Compare each column vertically so light, dark and coloured icons work alike.
fn tray_icon_start(pixels: &[u8], width: usize, scale: f32) -> Option<usize> {
    let mut blank = 0;
    let mut start = None;
    let mut ink = 0;
    let min_blank = (24. * scale).round() as usize;
    let min_ink = (4. * scale).round() as usize;
    for x in 0..width {
        let mut low = [255; 4];
        let mut high = [0; 4];
        for row in pixels.chunks_exact(width * 4) {
            for c in 0..4 {
                let v = row[x * 4 + c];
                low[c] = low[c].min(v);
                high[c] = high[c].max(v);
            }
        }
        if (0..4).any(|c| high[c] - low[c] >= 48) {
            if blank >= min_blank {
                start = Some(x);
                ink = 0;
            }
            blank = 0;
            ink += 1;
            if let Some(first) = start
                && ink >= min_ink
                && x - first < (12. * scale).round() as usize
            {
                return Some(first);
            }
        } else {
            blank += 1;
        }
    }
    None
}

fn sample_tray_reserve(
    conn: &RustConnection,
    win: u32,
    (dx, dy, dw, dh): (i32, i32, u16, u16),
    panel: PanelInfo,
    scale: f32,
    estimate: f32,
) -> Option<f32> {
    // Read the dock itself, never the composited desktop containing our own monitor.
    let right = f32::from(panel.area.origin.x + panel.area.size.width) * scale - dx as f32;
    let center = f32::from(panel.area.origin.y + panel.area.size.height / 2.) * scale - dy as f32;
    let expected = right - estimate * scale;
    let height = (f32::from(panel.area.size.height) * 0.75 * scale).round() as u16;
    let rect = (
        (expected - 88. * scale).round() as i32,
        (center - f32::from(height) / 2.).round() as i32,
        (176. * scale).round() as u16,
        height,
    );
    let (x, y, w, h) = clamp_sample_rect(dw, dh, rect)?;
    let reply = conn
        .get_image(ImageFormat::Z_PIXMAP, win, x, y, w, h, u32::MAX)
        .ok()?
        .reply()
        .ok()?;
    if !matches!(reply.depth, 24 | 32) || reply.data.len() != usize::from(w) * usize::from(h) * 4 {
        return None;
    }
    let first = f32::from(x) + tray_icon_start(&reply.data, usize::from(w), scale)? as f32;
    // Ignore unrelated panel widgets outside a two-icon correction range.
    ((first - expected).abs() <= 64. * scale).then_some((right - first) / scale + 6.)
}

fn bounds_intersect(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    let ax0 = f32::from(a.origin.x);
    let ay0 = f32::from(a.origin.y);
    let ax1 = ax0 + f32::from(a.size.width);
    let ay1 = ay0 + f32::from(a.size.height);
    let bx0 = f32::from(b.origin.x);
    let by0 = f32::from(b.origin.y);
    let bx1 = bx0 + f32::from(b.size.width);
    let by1 = by0 + f32::from(b.size.height);
    ax0 < bx1 && ax1 > bx0 && ay0 < by1 && ay1 > by0
}

fn panel_sample_rects(
    panel: PanelInfo,
    bar_bounds: Option<Bounds<Pixels>>,
    scale: f32,
) -> Vec<(i32, i32, u16, u16)> {
    let px_area_x = (f32::from(panel.area.origin.x) * scale).round() as i32;
    let px_area_y = (f32::from(panel.area.origin.y) * scale).round() as i32;
    let px_area_w = (f32::from(panel.area.size.width) * scale).round().max(1.) as i32;
    let px_area_h = (f32::from(panel.area.size.height) * scale).round().max(1.) as i32;
    let vertical = matches!(panel.edge, Edge::Left | Edge::Right);
    let (sw, sh) = if vertical {
        (4u16, 16u16)
    } else {
        (16u16, 4u16)
    };
    let mut rects = Vec::new();
    let pad = (8. * scale).round() as i32;
    let step = (48. * scale).round() as i32;
    let active_bar = bar_bounds.filter(|b| bounds_intersect(*b, panel.area));
    if let Some(bar) = active_bar {
        let bx = (f32::from(bar.origin.x) * scale).round() as i32;
        let by = (f32::from(bar.origin.y) * scale).round() as i32;
        let bw = (f32::from(bar.size.width) * scale).round() as i32;
        let bh = (f32::from(bar.size.height) * scale).round() as i32;
        if !vertical {
            let cy = px_area_y + px_area_h / 2 - i32::from(sh) / 2;
            let mid_x = px_area_x + px_area_w / 2 - i32::from(sw) / 2;
            for cand_x in [
                bx - pad - i32::from(sw),
                bx - pad - i32::from(sw) - step,
                bx + bw + pad,
                mid_x,
            ] {
                let inside_panel =
                    cand_x >= px_area_x && cand_x + i32::from(sw) <= px_area_x + px_area_w;
                let outside_bar = cand_x + i32::from(sw) <= bx - 2 || cand_x >= bx + bw + 2;
                if inside_panel && outside_bar {
                    rects.push((cand_x, cy, sw, sh));
                }
            }
        } else {
            let cx = px_area_x + px_area_w / 2 - i32::from(sw) / 2;
            let mid_y = px_area_y + px_area_h / 2 - i32::from(sh) / 2;
            for cand_y in [
                by - pad - i32::from(sh),
                by - pad - i32::from(sh) - step,
                by + bh + pad,
                mid_y,
            ] {
                let inside_panel =
                    cand_y >= px_area_y && cand_y + i32::from(sh) <= px_area_y + px_area_h;
                let outside_bar = cand_y + i32::from(sh) <= by - 2 || cand_y >= by + bh + 2;
                if inside_panel && outside_bar {
                    rects.push((cx, cand_y, sw, sh));
                }
            }
        }
    } else {
        rects.push((
            px_area_x + px_area_w / 2 - i32::from(sw) / 2,
            px_area_y + px_area_h / 2 - i32::from(sh) / 2,
            sw,
            sh,
        ));
    }
    rects
}

// Sample real panel brightness strictly outside Argus's bar on both composited and non-composited X11.
fn sample_x11_panel_dark(
    conn: &RustConnection,
    root: u32,
    root_phys: (u16, u16),
    dock_win: u32,
    dock_phys: (i32, i32, u16, u16),
    panel: PanelInfo,
    bar_bounds: Option<Bounds<Pixels>>,
    scale: f32,
    prev_dark: Option<bool>,
) -> Option<bool> {
    if scale <= 0. {
        return None;
    }
    let samples = panel_sample_rects(panel, bar_bounds, scale);
    if samples.is_empty() {
        return None;
    }
    let (dx, dy, dw, dh) = dock_phys;

    // 1. Sample directly from the dock window at strictly outside-bar patches when opaque.
    let mut dock_lums = Vec::new();
    for &(sx, sy, sw, sh) in &samples {
        let lx = sx - dx;
        let ly = sy - dy;
        if lx >= 0
            && ly >= 0
            && lx + i32::from(sw) <= i32::from(dw)
            && ly + i32::from(sh) <= i32::from(dh)
            && let Some(lums) =
                sample_drawable_luminances(conn, dock_win, dw, dh, (lx, ly, sw, sh), true)
        {
            dock_lums.extend(lums);
        }
    }
    if let Some(lum) = median_f32(&mut dock_lums) {
        return Some(classify_dark_with_hysteresis(lum, prev_dark));
    }

    // 2. Translucent / floating panel: sample composited root pixels at those same outside-bar patches.
    let (rw, rh) = root_phys;
    let mut root_lums = Vec::new();
    for rect in samples {
        if let Some(lums) = sample_drawable_luminances(conn, root, rw, rh, rect, false) {
            root_lums.extend(lums);
        }
    }
    let lum = median_f32(&mut root_lums)?;
    Some(classify_dark_with_hysteresis(lum, prev_dark))
}

fn read_struts(conn: &RustConnection, win: u32, atoms: &X11Atoms, scale: f32) -> Option<[f32; 4]> {
    let partial_cookie = conn
        .get_property(
            false,
            win,
            atoms.wm_strut_partial,
            AtomEnum::CARDINAL,
            0,
            12,
        )
        .ok();
    let strut_cookie = conn
        .get_property(false, win, atoms.wm_strut, AtomEnum::CARDINAL, 0, 4)
        .ok();
    for cookie in [partial_cookie, strut_cookie].into_iter().flatten() {
        if let Some(reply) = cookie.reply().ok()
            && let Some(mut vals) = reply.value32()
        {
            let (Some(l), Some(r), Some(t), Some(b)) =
                (vals.next(), vals.next(), vals.next(), vals.next())
            else {
                continue;
            };
            return Some([
                l as f32 / scale,
                r as f32 / scale,
                t as f32 / scale,
                b as f32 / scale,
            ]);
        }
    }
    None
}

// X11 panels advertise their dock window type. Pipeline type queries across client windows.
fn x11_panel_with(
    conn: &RustConnection,
    root: u32,
    atoms: &X11Atoms,
    screen: &Screen,
    self_win: u32,
    bar_bounds: Option<Bounds<Pixels>>,
    prev_dark: Option<bool>,
    need_dark: bool,
    tray_count: Option<usize>,
) -> Option<(PanelInfo, u32)> {
    let scale = screen.scale;
    if scale <= 0. {
        return None;
    }
    let root_geo_cookie = conn.get_geometry(root).ok();
    let list = conn
        .get_property(false, root, atoms.client_list, AtomEnum::WINDOW, 0, 4096)
        .ok()?
        .reply()
        .ok()?;
    let wins: Vec<u32> = list.value32()?.collect();
    let type_cookies: Vec<_> = wins
        .iter()
        .copied()
        .filter_map(|win| {
            let cookie = conn
                .get_property(false, win, atoms.wm_window_type, AtomEnum::ATOM, 0, 32)
                .ok()?;
            Some((win, cookie))
        })
        .collect();
    let dock_wins: Vec<u32> = type_cookies
        .into_iter()
        .filter_map(|(win, cookie)| {
            let reply = cookie.reply().ok()?;
            let is_dock = reply
                .value32()
                .is_some_and(|mut v| v.any(|a| a == atoms.wm_window_type_dock));
            is_dock.then_some(win)
        })
        .collect();
    let root_geo = root_geo_cookie.and_then(|c| c.reply().ok());
    let root_phys = root_geo.as_ref().map_or_else(
        || {
            (
                (f32::from(screen.area.origin.x + screen.area.size.width) * scale).round() as u16,
                (f32::from(screen.area.origin.y + screen.area.size.height) * scale).round() as u16,
            )
        },
        |g| (g.width, g.height),
    );
    let root_size = (
        f32::from(root_phys.0) / scale,
        f32::from(root_phys.1) / scale,
    );

    let mut maximized_checked: Option<bool> = None;
    let mut best: Option<(PanelInfo, u32, (i32, i32, u16, u16))> = None;
    let mut best_length = 0.;
    for win in dock_wins {
        let attr_cookie = conn.get_window_attributes(win).ok();
        let geo_cookie = conn.get_geometry(win).ok();
        let pos_cookie = conn.translate_coordinates(win, root, 0, 0).ok();
        let Some(attrs) = attr_cookie.and_then(|c| c.reply().ok()) else {
            continue;
        };
        if attrs.map_state != MapState::VIEWABLE {
            continue;
        }
        let Some(geo) = geo_cookie.and_then(|c| c.reply().ok()) else {
            continue;
        };
        let Some(pos) = pos_cookie.and_then(|c| c.reply().ok()) else {
            continue;
        };
        let x = f32::from(pos.dst_x) / scale;
        let y = f32::from(pos.dst_y) / scale;
        let w = f32::from(geo.width) / scale;
        let h = f32::from(geo.height) / scale;
        let struts = read_struts(conn, win, atoms, scale);
        let mut hints = read_dock_visual_hints(conn, win, atoms, geo.width, geo.height, scale);
        let Some((prelim, visual_resolved)) = derive_panel_strip_with_hints(
            screen.area,
            root_size,
            (x, y, w, h),
            struts,
            false,
            hints,
        ) else {
            continue;
        };
        let kde_info = kde_panel_info(prelim.edge, screen.primary);
        let (info, visual_resolved) =
            if let Some(thickness) = kde_info.as_ref().and_then(|i| i.thickness) {
                hints.configured_thickness = Some(thickness);
                derive_panel_strip_with_hints(
                    screen.area,
                    root_size,
                    (x, y, w, h),
                    struts,
                    false,
                    hints,
                )
                .unwrap_or((prelim, visual_resolved))
            } else {
                (prelim, visual_resolved)
            };
        let info = if !visual_resolved && kde_info.is_some_and(|i| i.floating) {
            let has_max = *maximized_checked.get_or_insert_with(|| {
                has_maximized_window_on(conn, root, atoms, screen, &wins, self_win)
            });
            if !has_max {
                derive_panel_strip_with_hints(
                    screen.area,
                    root_size,
                    (x, y, w, h),
                    struts,
                    true,
                    hints,
                )
                .map_or(info, |(resolved, _)| resolved)
            } else {
                info
            }
        } else {
            info
        };
        let length = w.max(h);
        if length > best_length {
            best_length = length;
            best = Some((
                info,
                win,
                (
                    i32::from(pos.dst_x),
                    i32::from(pos.dst_y),
                    geo.width,
                    geo.height,
                ),
            ));
        }
    }
    best.map(|(mut info, win, dock_phys)| {
        if need_dark {
            info.dark = sample_x11_panel_dark(
                conn, root, root_phys, win, dock_phys, info, bar_bounds, scale, prev_dark,
            );
        }
        if let Some(count) = tray_count
            && matches!(info.edge, Edge::Top | Edge::Bottom)
            && let Some(kde) = kde_panel_info(info.edge, screen.primary)
            && kde
                .tray_side_applets
                .iter()
                .any(|id| id == "org.kde.plasma.systemtray")
        {
            let estimate = kde_panel_reserve(
                &kde,
                false,
                TaskPlacement::Tray,
                count,
                f32::from(info.area.size.height),
            );
            info.tray_reserve = sample_tray_reserve(conn, win, dock_phys, info, scale, estimate);
        }
        (info, win)
    })
}

fn x11_panel_initial(
    screen: &Screen,
    bar_bounds: Option<Bounds<Pixels>>,
    need_dark: bool,
    tray_count: Option<usize>,
) -> Option<(PanelInfo, u32)> {
    let (conn, index) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(index)?.root;
    let atoms = X11Atoms::intern(&conn)?;
    x11_panel_with(
        &conn, root, &atoms, screen, 0, bar_bounds, None, need_dark, tray_count,
    )
}

fn x11_panel(
    screen: &Screen,
    native: Option<&mut NativeTaskbarX11>,
    bar_bounds: Option<Bounds<Pixels>>,
    dragging: bool,
    need_dark: bool,
    tray_count: Option<usize>,
) -> Option<PanelInfo> {
    if let Some(native) = native {
        return native.cached_panel(screen, bar_bounds, dragging, need_dark, tray_count);
    }
    x11_panel_initial(screen, bar_bounds, need_dark, tray_count).map(|(info, _)| info)
}

fn detect_desktop_panel_dark_from(
    desktop_env: &str,
    plasmarc: &str,
    kdeglobals: &str,
) -> Option<bool> {
    let upper = desktop_env.to_ascii_uppercase();
    if upper.contains("GNOME") || upper.contains("UBUNTU") {
        return Some(true);
    }
    if upper.contains("KDE") {
        let plasma = parse_ini_sections(plasmarc);
        if let Some(theme) = plasma.get("[Theme]").and_then(|m| m.get("name")) {
            let low = theme.to_ascii_lowercase();
            if low.contains("dark") || low.contains("twilight") {
                return Some(true);
            }
            if low.contains("light") {
                return Some(false);
            }
        }
        let globals = parse_ini_sections(kdeglobals);
        if let Some(lnf) = globals
            .get("[KDE]")
            .and_then(|m| m.get("LookAndFeelPackage"))
        {
            let low = lnf.to_ascii_lowercase();
            if low.contains("dark") || low.contains("twilight") {
                return Some(true);
            }
        }
    }
    None
}

struct CachedWaylandPanelTheme {
    checked_at: Instant,
    plasmarc_mtime: Option<SystemTime>,
    kdeglobals_mtime: Option<SystemTime>,
    dark: Option<bool>,
}

static WAYLAND_THEME_CACHE: Mutex<Option<CachedWaylandPanelTheme>> = Mutex::new(None);

fn detect_wayland_panel_dark() -> Option<bool> {
    let desktop_env = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let is_kde = desktop_env.to_ascii_uppercase().contains("KDE");
    if !is_kde {
        return detect_desktop_panel_dark_from(&desktop_env, "", "");
    }
    let config_dir = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    let Some(dir) = config_dir else {
        return detect_desktop_panel_dark_from(&desktop_env, "", "");
    };
    let plasma_path = dir.join("plasmarc");
    let globals_path = dir.join("kdeglobals");
    let Ok(mut guard) = WAYLAND_THEME_CACHE.lock() else {
        return None;
    };
    let now = Instant::now();
    if let Some(cached) = guard.as_ref()
        && now.saturating_duration_since(cached.checked_at) < Duration::from_secs(5)
    {
        return cached.dark;
    }
    let p_mtime = fs::metadata(&plasma_path).and_then(|m| m.modified()).ok();
    let g_mtime = fs::metadata(&globals_path).and_then(|m| m.modified()).ok();
    if let Some(cached) = guard.as_mut()
        && cached.plasmarc_mtime == p_mtime
        && cached.kdeglobals_mtime == g_mtime
    {
        cached.checked_at = now;
        return cached.dark;
    }
    let plasmarc = fs::read_to_string(&plasma_path).unwrap_or_default();
    let kdeglobals = fs::read_to_string(&globals_path).unwrap_or_default();
    let dark = detect_desktop_panel_dark_from(&desktop_env, &plasmarc, &kdeglobals);
    *guard = Some(CachedWaylandPanelTheme {
        checked_at: now,
        plasmarc_mtime: p_mtime,
        kdeglobals_mtime: g_mtime,
        dark,
    });
    dark
}

fn is_dark(
    appearance: TaskAppearance,
    detected_dark: Option<bool>,
    win: gpui::WindowAppearance,
) -> bool {
    match appearance {
        TaskAppearance::Auto => detected_dark.unwrap_or_else(|| {
            matches!(
                win,
                gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
            )
        }),
        TaskAppearance::Light => false,
        TaskAppearance::Dark => true,
    }
}

const COLORS: [u32; 5] = Palette::light().colors;
const INK: u32 = Palette::light().ink;

const DARK_COLORS: [u32; 5] = [0x60c8ff, 0xc4b5fd, 0xfcd34d, 0x4ade80, 0xfda4af];

pub(super) fn default_group_color(group: &str) -> u32 {
    match group {
        "cpu" => COLORS[0],
        "memory" => COLORS[1],
        "disk" => COLORS[2],
        "network" => COLORS[3],
        "gpu" => COLORS[4],
        "battery" => 0x7ba415,
        _ => INK,
    }
}

pub(super) fn adaptive_group_color(group: &str, dark: bool) -> u32 {
    if !dark {
        return default_group_color(group);
    }
    match group {
        "cpu" => DARK_COLORS[0],
        "memory" => DARK_COLORS[1],
        "disk" => DARK_COLORS[2],
        "network" => DARK_COLORS[3],
        "gpu" => DARK_COLORS[4],
        "battery" => 0xa3e635,
        _ => 0xf1f5f9,
    }
}

fn alert_color(severity: crate::thresholds::Severity, dark: bool) -> Option<u32> {
    match (severity, dark) {
        (crate::thresholds::Severity::High, false) => Some(0xd97706),
        (crate::thresholds::Severity::High, true) => Some(0xfbbf24),
        (crate::thresholds::Severity::Critical, false) => Some(0xdc2626),
        (crate::thresholds::Severity::Critical, true) => Some(0xf87171),
        (crate::thresholds::Severity::Normal, _) => None,
    }
}

fn resolve_label_color(settings: &TaskbarSettings, group: &str, dark: bool) -> u32 {
    let mono = if dark { 0xf1f5f9 } else { INK };
    match settings.label_color {
        TaskColor::Mono => mono,
        TaskColor::Color => adaptive_group_color(group, dark),
        TaskColor::Custom => settings
            .colors
            .get(group)
            .copied()
            .unwrap_or_else(|| adaptive_group_color(group, dark)),
    }
}

fn resolve_value_color(settings: &TaskbarSettings, group: &str, dark: bool) -> u32 {
    let mono = if dark { 0xf1f5f9 } else { INK };
    match settings.value_color {
        TaskColor::Mono => mono,
        TaskColor::Color => adaptive_group_color(group, dark),
        TaskColor::Custom => settings
            .value_colors
            .get(group)
            .copied()
            .unwrap_or_else(|| adaptive_group_color(group, dark)),
    }
}

#[derive(Clone)]
struct RatePair {
    top_tag: String,
    top_val: String,
    bottom_tag: String,
    bottom_val: String,
    top_history: Vec<f64>,
    bottom_history: Vec<f64>,
    top_severity: crate::thresholds::Severity,
    bottom_severity: crate::thresholds::Severity,
}

#[derive(Clone)]
struct TaskItem {
    metric: Metric,
    name: String,
    text: String,
    rate_pair: Option<RatePair>,
    split_rate: bool,
    history: Vec<f64>,
    ceiling: Option<f64>,
    severity: crate::thresholds::Severity,
}

fn format_rate_values(
    reading: &c::Reading,
    recent: &[c::Reading],
    settings: &TaskbarSettings,
    is_network: bool,
) -> Option<(String, String)> {
    let (a, b) = reading.rates?;
    let format = settings.format;
    let count = match format {
        TaskFormat::Smooth => 3,
        TaskFormat::Custom => usize::from(settings.smoothing.clamp(1, 10)),
        _ => 1,
    };
    let samples: Vec<_> = recent
        .iter()
        .rev()
        .take(count)
        .filter(|r| r.value.is_finite())
        .collect();
    let smooth = count > 1 && !samples.is_empty();
    let decimals = if format == TaskFormat::Custom {
        usize::from(settings.decimals.min(2))
    } else {
        0
    };
    let compact =
        format == TaskFormat::Compact || (format == TaskFormat::Custom && settings.compact_units);
    let pairs: Vec<_> = samples.iter().filter_map(|r| r.rates).collect();
    let (a, b) = if smooth && !pairs.is_empty() {
        (
            pairs.iter().map(|p| p.0).sum::<f64>() / pairs.len() as f64,
            pairs.iter().map(|p| p.1).sum::<f64>() / pairs.len() as f64,
        )
    } else {
        (a, b)
    };
    let use_bits = is_network
        && crate::units::network_speed_unit() == crate::units::NetworkSpeedUnit::BitsPerSecond;
    let byte_style = crate::units::byte_unit();
    let rate = |v: f64| {
        let v = if v.is_finite() && v >= 0. { v } else { 0. };
        if use_bits {
            let bits = v * 8.0;
            if format == TaskFormat::Custom {
                let (value, unit) = if bits >= 1e9 {
                    (bits / 1e9, if compact { "Gb" } else { " Gbps" })
                } else if bits >= 1e6 {
                    (bits / 1e6, if compact { "Mb" } else { " Mbps" })
                } else {
                    (bits / 1e3, if compact { "Kb" } else { " Kbps" })
                };
                return format!("{value:.decimals$}{unit}");
            }
            if compact {
                if bits >= 1e9 {
                    format!("{:.2}Gb", bits / 1e9)
                } else if bits >= 1e6 {
                    format!("{:.1}Mb", bits / 1e6)
                } else {
                    format!("{:.0}Kb", bits / 1e3)
                }
            } else {
                crate::units::format_bit_rate(v)
            }
        } else {
            let base = byte_style.base();
            let k = base;
            let m = k * base;
            let g = m * base;
            if format == TaskFormat::Custom {
                let (value, unit) = if v >= g {
                    (
                        v / g,
                        if compact {
                            byte_style.compact_symbol(3).to_owned()
                        } else {
                            format!(" {}", byte_style.rate_symbol(3))
                        },
                    )
                } else if v >= m {
                    (
                        v / m,
                        if compact {
                            byte_style.compact_symbol(2).to_owned()
                        } else {
                            format!(" {}", byte_style.rate_symbol(2))
                        },
                    )
                } else {
                    (
                        v / k,
                        if compact {
                            byte_style.compact_symbol(1).to_owned()
                        } else {
                            format!(" {}", byte_style.rate_symbol(1))
                        },
                    )
                };
                return format!("{value:.decimals$}{unit}");
            }
            if compact {
                if v >= g {
                    format!("{:.2}{}", v / g, byte_style.compact_symbol(3))
                } else if v >= m {
                    format!("{:.1}{}", v / m, byte_style.compact_symbol(2))
                } else {
                    format!("{:.0}{}", v / k, byte_style.compact_symbol(1))
                }
            } else {
                crate::units::format_byte_rate_with(v, byte_style)
            }
        }
    };
    Some((rate(a), rate(b)))
}

fn rate_direction_histories_from(
    nics: &BTreeMap<String, (u32, Vec<crate::network::Point>)>,
    disks: &BTreeMap<String, (String, Vec<crate::disk::Point>)>,
    metric: &Metric,
    recent: &[c::Reading],
) -> (Vec<f64>, Vec<f64>) {
    if metric.group() == "network" {
        if !metric.device.is_empty() {
            if let Some((_, pts)) = nics.get(&metric.device)
                && !pts.is_empty()
            {
                return (
                    pts.iter().map(|p| p.rx.unwrap_or(0.)).collect(),
                    pts.iter().map(|p| p.tx.unwrap_or(0.)).collect(),
                );
            }
        } else {
            let max_len = nics.values().map(|(_, pts)| pts.len()).max().unwrap_or(0);
            if max_len > 0 {
                let mut rx_sum = vec![0.0_f64; max_len];
                let mut tx_sum = vec![0.0_f64; max_len];
                for (_, pts) in nics.values() {
                    let offset = max_len.saturating_sub(pts.len());
                    for (i, p) in pts.iter().enumerate() {
                        rx_sum[offset + i] += p.rx.unwrap_or(0.);
                        tx_sum[offset + i] += p.tx.unwrap_or(0.);
                    }
                }
                return (rx_sum, tx_sum);
            }
        }
    } else if metric.group() == "disk" {
        if !metric.device.is_empty() {
            if let Some((_, pts)) = disks.get(&metric.device)
                && !pts.is_empty()
            {
                return (
                    pts.iter().map(|p| p.read.unwrap_or(0.)).collect(),
                    pts.iter().map(|p| p.write.unwrap_or(0.)).collect(),
                );
            }
        } else {
            let max_len = disks.values().map(|(_, pts)| pts.len()).max().unwrap_or(0);
            if max_len > 0 {
                let mut r_sum = vec![0.0_f64; max_len];
                let mut w_sum = vec![0.0_f64; max_len];
                for (_, pts) in disks.values() {
                    let offset = max_len.saturating_sub(pts.len());
                    for (i, p) in pts.iter().enumerate() {
                        r_sum[offset + i] += p.read.unwrap_or(0.);
                        w_sum[offset + i] += p.write.unwrap_or(0.);
                    }
                }
                return (r_sum, w_sum);
            }
        }
    }
    let mut a = Vec::new();
    let mut b = Vec::new();
    for r in recent {
        if let Some((va, vb)) = r.rates {
            a.push(if va.is_finite() && va >= 0. { va } else { 0. });
            b.push(if vb.is_finite() && vb >= 0. { vb } else { 0. });
        }
    }
    (a, b)
}

fn rate_direction_histories(
    m: &Monitor,
    metric: &Metric,
    recent: &[c::Reading],
) -> (Vec<f64>, Vec<f64>) {
    rate_direction_histories_from(&m.nics, &m.disks, metric, recent)
}

fn metric_ceiling(metric: &Metric, sample: &Sample) -> Option<f64> {
    if metric.kind.ends_with(".usage")
        || metric.kind.ends_with(".active")
        || metric.kind.ends_with(".charge")
    {
        Some(100.)
    } else if metric.kind == "gpu.vram" {
        sample
            .hw
            .gpus
            .iter()
            .find(|g| g.id == metric.device)
            .filter(|g| g.dedicated_total > 0)
            .map(|g| g.dedicated_total as f64 / 1073741824.)
    } else {
        None
    }
}

fn format_reading(
    metric: &Metric,
    reading: Option<&c::Reading>,
    recent: &[c::Reading],
    settings: &TaskbarSettings,
) -> String {
    let Some(r) = reading else {
        return "—".into();
    };
    if let Some((top_val, bot_val)) =
        format_rate_values(r, recent, settings, metric.group() == "network")
    {
        let (first, second) = if metric.group() == "disk" {
            ("R", "W")
        } else {
            ("↓", "↑")
        };
        return format!("{first} {top_val} {second} {bot_val}");
    }
    let format = settings.format;
    let count = match format {
        TaskFormat::Smooth => 3,
        TaskFormat::Custom => usize::from(settings.smoothing.clamp(1, 10)),
        _ => 1,
    };
    let samples: Vec<_> = recent
        .iter()
        .rev()
        .take(count)
        .filter(|r| r.value.is_finite())
        .collect();
    let smooth = count > 1 && !samples.is_empty();
    let decimals = if format == TaskFormat::Custom {
        usize::from(settings.decimals.min(2))
    } else if matches!(metric.kind.as_str(), "memory.used" | "gpu.vram") {
        1
    } else {
        0
    };
    let compact =
        format == TaskFormat::Compact || (format == TaskFormat::Custom && settings.compact_units);
    if (smooth || format == TaskFormat::Custom) && metric.kind != "other.uptime" {
        let raw = if smooth {
            samples.iter().map(|r| r.value).sum::<f64>() / samples.len() as f64
        } else {
            r.value
        };
        let value = if raw.is_finite() && raw >= 0. {
            raw
        } else {
            0.
        };
        let mut suffix = r
            .text
            .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.')
            .to_owned();
        if compact {
            suffix = compact_suffix(&suffix);
        }
        return format!("{value:.decimals$}{suffix}");
    }
    if compact && metric.kind != "other.uptime" {
        compact_suffix(&r.text)
    } else {
        r.text.clone()
    }
}

fn compact_suffix(text: &str) -> String {
    text.replace(" °C", "°C")
        .replace(" MHz", "M")
        .replace(" GiB", "G")
        .replace(" GB", "G")
        .replace(" W", "W")
        .replace(" RPM", "R")
}

fn task_items(m: &Monitor) -> Vec<TaskItem> {
    let s = &m.component_settings.taskbar;
    let available = c::available(&m.sample);
    let ordered: Vec<_> = s
        .ordered(&available)
        .into_iter()
        .filter(|k| s.selected.contains(k))
        .collect();
    ordered
        .iter()
        .map(|metric| {
            let custom_label = s.label(metric);
            let name = custom_label.map(str::to_owned).unwrap_or_else(|| {
                if s.short_labels {
                    short_metric_label(metric, &ordered, &m.sample)
                } else {
                    default_metric_label(metric, &ordered, &m.sample)
                }
            });
            let reading = c::reading(metric, &m.sample);
            let recent: Vec<_> = m
                .taskbar_recent
                .iter()
                .filter_map(|v| v.get(metric).cloned())
                .collect();
            let rate_pair = if metric.kind.ends_with(".rate") {
                let (top_val, bottom_val) = reading
                    .as_ref()
                    .and_then(|r| format_rate_values(r, &recent, s, metric.group() == "network"))
                    .unwrap_or_else(|| ("—".into(), "—".into()));
                let (first, second) = if metric.group() == "disk" {
                    ("R", "W")
                } else {
                    ("↓", "↑")
                };
                let multi_rate = ordered.iter().filter(|k| k.kind == metric.kind).count() > 1;
                let top_tag = if let Some(custom) = custom_label {
                    format!("{custom} {first}")
                } else if multi_rate && !metric.device.is_empty() {
                    if s.short_labels && !name.is_empty() {
                        format!("{name} {first}")
                    } else {
                        format!("{} {first}", metric.device)
                    }
                } else {
                    first.to_owned()
                };
                let (top_history, bottom_history) = rate_direction_histories(m, metric, &recent);
                let (top_severity, bottom_severity) = m.threshold_tracker.rate_severities(metric);
                Some(RatePair {
                    top_tag,
                    top_val,
                    bottom_tag: second.to_owned(),
                    bottom_val,
                    top_history,
                    bottom_history,
                    top_severity,
                    bottom_severity,
                })
            } else {
                None
            };
            TaskItem {
                metric: metric.clone(),
                name,
                text: format_reading(metric, reading.as_ref(), &recent, s),
                rate_pair,
                split_rate: false,
                history: m
                    .component_history
                    .iter()
                    .filter_map(|v| v.get(metric).copied())
                    .collect(),
                ceiling: metric_ceiling(metric, &m.sample),
                severity: m.threshold_tracker.metric_severity(metric),
            }
        })
        .collect()
}

fn taskbar_sparkline(
    values: &[f64],
    color: u32,
    ceiling: Option<f64>,
    background_mode: bool,
) -> gpui::Div {
    let values: Vec<_> = values
        .iter()
        .rev()
        .take(60)
        .copied()
        .filter(|v| v.is_finite())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let limit = ceiling
        .filter(|c| c.is_finite() && *c > 0.)
        .unwrap_or_else(|| values.iter().copied().fold(1., f64::max));
    div().size_full().child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                if values.is_empty() {
                    return;
                }
                let width = f32::from(bounds.size.width);
                let height = f32::from(bounds.size.height);
                if width <= 4. || height <= 4. {
                    return;
                }
                let at = |x: f32, y: f32| {
                    point(
                        bounds.origin.x + px(1. + x * (width - 2.)),
                        bounds.origin.y + px(1. + y * (height - 2.)),
                    )
                };
                let stroke_px = if background_mode { 1.2 } else { 1.5 };
                let mut line = gpui::PathBuilder::stroke(px(stroke_px));
                let mut area = gpui::PathBuilder::fill();
                let samples: Vec<_> = if values.len() == 1 {
                    vec![(0., values[0]), (1., values[0])]
                } else {
                    values
                        .iter()
                        .enumerate()
                        .map(|(i, v)| (i as f32 / (values.len() - 1) as f32, *v))
                        .collect()
                };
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
                let fill_alpha = if background_mode { 0x26 } else { 0x24 };
                if let Ok(path) = area.build() {
                    window.paint_path(path, gpui::rgba((color << 8) | fill_alpha));
                }
                if let Ok(path) = line.build() {
                    let stroke = if background_mode {
                        gpui::rgba((color << 8) | 0x70)
                    } else {
                        gpui::rgba((color << 8) | 0xff)
                    };
                    window.paint_path(path, stroke);
                }
            },
        )
        .size_full(),
    )
}

fn effective_row_font(s: &TaskbarSettings, paired: bool, thickness: Option<f32>) -> f32 {
    let base = f32::from(s.font_size.clamp(10, 24));
    if paired && thickness.is_some_and(|h| h <= 46.) {
        (base - 1.).max(10.)
    } else {
        base
    }
}

fn is_stacked_rate(item: &TaskItem, s: &TaskbarSettings, paired: bool, vertical: bool) -> bool {
    item.rate_pair.is_some() && (paired || vertical || s.style == TaskStyle::Large)
}

/// Split bidirectional rate metrics (RX/TX or Read/Write) into two adjacent cells
/// for single-row horizontal styles (`Curve`, `Capsule`, and short-panel single-row fallback)
/// so each direction gets its own compact pill or independent sparkline.
fn expand_display_items(
    data: &[TaskItem],
    s: &TaskbarSettings,
    paired: bool,
    vertical: bool,
) -> Vec<TaskItem> {
    let mut out = Vec::with_capacity(data.len() + 2);
    for item in data {
        if !is_stacked_rate(item, s, paired, vertical)
            && let Some(rp) = &item.rate_pair
        {
            out.push(TaskItem {
                metric: item.metric.clone(),
                name: rp.top_tag.clone(),
                text: rp.top_val.clone(),
                rate_pair: None,
                split_rate: true,
                history: rp.top_history.clone(),
                ceiling: None,
                severity: rp.top_severity,
            });
            out.push(TaskItem {
                metric: item.metric.clone(),
                name: rp.bottom_tag.clone(),
                text: rp.bottom_val.clone(),
                rate_pair: None,
                split_rate: true,
                history: rp.bottom_history.clone(),
                ceiling: None,
                severity: rp.bottom_severity,
            });
        } else {
            out.push(item.clone());
        }
    }
    out
}

fn is_monospace_font_family(family: &str) -> bool {
    let lower = family.to_ascii_lowercase();
    lower.contains("mono")
        || lower.contains("code")
        || lower.contains("consolas")
        || lower.contains("courier")
        || lower.contains("fixed")
}

fn estimated_char_width(c: char, font: f32, monospace: bool) -> f32 {
    if monospace && c.is_ascii() {
        return font * 0.62;
    }
    match c {
        ' ' | '.' | ',' | ':' | ';' | '!' | 'i' | 'l' => font * 0.36,
        '/' => font * 0.42,
        '↓' | '↑' | '°' => font * 0.68,
        '0'..='9' => font * 0.62,
        '%' | 'W' | 'M' => font * 0.88,
        'A'..='Z' => font * 0.72,
        c if c.is_ascii() => font * 0.58,
        _ => font,
    }
}

enum PairedColumn<'a> {
    Stacked {
        idx: usize,
        item: &'a TaskItem,
    },
    Pair {
        top: (usize, &'a TaskItem),
        bottom: Option<(usize, &'a TaskItem)>,
    },
}

fn pack_paired_columns<'a>(items: &'a [TaskItem], s: &TaskbarSettings) -> Vec<PairedColumn<'a>> {
    let mut cols = Vec::new();
    let mut pending: Option<(usize, &'a TaskItem)> = None;
    for (idx, item) in items.iter().enumerate() {
        if is_stacked_rate(item, s, true, false) {
            if let Some(top) = pending.take() {
                cols.push(PairedColumn::Pair { top, bottom: None });
            }
            cols.push(PairedColumn::Stacked { idx, item });
        } else if let Some(top) = pending.take() {
            cols.push(PairedColumn::Pair {
                top,
                bottom: Some((idx, item)),
            });
        } else {
            pending = Some((idx, item));
        }
    }
    if let Some(top) = pending {
        cols.push(PairedColumn::Pair { top, bottom: None });
    }
    cols
}

fn item_cell_size(
    item: &TaskItem,
    s: &TaskbarSettings,
    row_font: f32,
    paired: bool,
    vertical: bool,
) -> (f32, f32) {
    let font = row_font;
    // Value text renders at MEDIUM weight even when `bold` is off.
    let value_scale = if s.bold { 1.08 } else { 1.03 };
    let label_scale = if s.bold || s.short_labels { 1.08 } else { 1.0 };
    let monospace = is_monospace_font_family(&s.font_family);
    let width_with = |text: &str, scale: f32| {
        text.chars()
            .map(|c| estimated_char_width(c, font, monospace) * scale)
            .sum::<f32>()
    };
    let width = |text: &str| width_with(text, value_scale);
    let label_width = |text: &str| width_with(text, label_scale);
    let compact =
        s.format == TaskFormat::Compact || (s.format == TaskFormat::Custom && s.compact_units);
    let decimals = if s.format == TaskFormat::Custom {
        usize::from(s.decimals.min(2))
    } else {
        0
    };
    let single_rate_sample = if s.format == TaskFormat::Custom {
        match (compact, decimals) {
            (true, 0) => "999M",
            (true, 1) => "99.9M",
            (true, _) => "99.99M",
            (false, 0) => "999 KB/s",
            (false, 1) => "99.9 MB/s",
            (false, _) => "99.99 MB/s",
        }
    } else if compact {
        "99.9M"
    } else {
        "999 KB/s"
    };
    if is_stacked_rate(item, s, paired, vertical)
        && let Some(rp) = &item.rate_pair
    {
        let tag_w = label_width(&rp.top_tag).max(label_width(&rp.bottom_tag));
        let ref_w = width(single_rate_sample);
        let actual_w = width(&rp.top_val).max(width(&rp.bottom_val));
        let value = if actual_w <= ref_w {
            ref_w
        } else {
            (actual_w / 8.).ceil() * 8.
        };
        return match s.style {
            TaskStyle::Label => (tag_w + value + 15., (font + 4.) * 2. + 2.),
            TaskStyle::DoubleCurve => (tag_w + value + 16., (font + 7.) * 2. + 2.),
            TaskStyle::Large => (tag_w + value * 1.05 + 15., font * 2.3 + 8.),
            TaskStyle::Curve => ((tag_w + value + 16.).max(64.), (font + 3.) * 2. + 18.),
            TaskStyle::Capsule => (
                tag_w + value + if s.short_labels { 30. } else { 28. },
                (font + 4.) * 2. + 10.,
            ),
        };
    }
    let label = label_width(&item.name);
    let sample = if item.split_rate {
        single_rate_sample
    } else if item.metric.kind.ends_with(".rate") {
        if s.format == TaskFormat::Custom {
            match (compact, decimals) {
                (true, 0) => "↓ 999M ↑ 999M",
                (true, 1) => "↓ 99.9M ↑ 99.9M",
                (true, _) => "↓ 99.99M ↑ 99.99M",
                (false, 0) => "↓ 999 KB/s ↑ 999 KB/s",
                (false, 1) => "↓ 99.9 MB/s ↑ 99.9 MB/s",
                (false, _) => "↓ 99.99 MB/s ↑ 99.99 MB/s",
            }
        } else if compact {
            "↓ 99.9M ↑ 99.9M"
        } else {
            "↓ 999 KB/s ↑ 999 KB/s"
        }
    } else if item.metric.kind.ends_with(".usage") || item.metric.kind.ends_with(".active") {
        match decimals {
            0 => "100%",
            1 => "100.0%",
            _ => "100.00%",
        }
    } else if item.metric.kind.ends_with(".temperature") {
        match (compact, decimals) {
            (true, 0) => "99°C",
            (true, 1) => "99.9°C",
            (true, _) => "99.99°C",
            (false, 0) => "99 °C",
            (false, 1) => "99.9 °C",
            (false, _) => "99.99 °C",
        }
    } else if item.metric.kind.ends_with(".frequency") {
        match (compact, decimals) {
            (true, 0) => "9999M",
            (true, 1) => "9999.9M",
            (true, _) => "9999.99M",
            (false, 0) => "9999 MHz",
            (false, 1) => "9999.9 MHz",
            (false, _) => "9999.99 MHz",
        }
    } else if item.metric.kind.ends_with(".power") {
        match (compact, decimals) {
            (true, 0) => "999W",
            (true, 1) => "999.9W",
            (true, _) => "999.99W",
            (false, 0) => "999 W",
            (false, 1) => "999.9 W",
            (false, _) => "999.99 W",
        }
    } else if item.metric.kind.ends_with(".fan") {
        if compact { "9999R" } else { "9999 RPM" }
    } else if item.metric.kind.ends_with(".used") || item.metric.kind.ends_with(".vram") {
        let used_decimals = if s.format == TaskFormat::Custom {
            decimals
        } else {
            1
        };
        match (compact, used_decimals) {
            (true, 0) => "99G",
            (true, 1) => "99.9G",
            (true, _) => "99.99G",
            (false, 0) => "99 GiB",
            (false, 1) => "99.9 GiB",
            (false, _) => "99.99 GiB",
        }
    } else if item.metric.kind == "other.uptime" {
        "999d 23h"
    } else {
        "9999.99"
    };
    let ref_w = width(sample);
    let actual_w = width(&item.text);
    let value = if actual_w <= ref_w {
        ref_w
    } else {
        (actual_w / 8.).ceil() * 8.
    };
    let gap_pad = if item.name.is_empty() { 4. } else { 0. };
    match s.style {
        TaskStyle::Label => (label + value + 15. - gap_pad, font + 4.),
        TaskStyle::DoubleCurve => (label + value + 16. - gap_pad, font + 7.),
        TaskStyle::Curve => ((label + value + 16. - gap_pad).max(64.), font + 19.),
        TaskStyle::Capsule => (
            label
                + value
                + if s.short_labels {
                    if item.name.is_empty() { 22. } else { 30. }
                } else {
                    36. - gap_pad
                },
            font + 12.,
        ),
        TaskStyle::Large => (label.max(value * 1.35) + 18., font * 2.3 + 8.),
    }
}

#[cfg(test)]
fn cell_size(item: &TaskItem, s: &TaskbarSettings, row_font: f32) -> (f32, f32) {
    item_cell_size(item, s, row_font, false, false)
}

fn bar_size(
    items: &[TaskItem],
    s: &TaskbarSettings,
    vertical: bool,
    paired: bool,
    row_font: f32,
) -> (f32, f32) {
    if items.is_empty() {
        return (120., 32.);
    }
    if paired {
        let cols = pack_paired_columns(items, s);
        let mut total_w = 0.0_f32;
        let mut max_h = 0.0_f32;
        for col in &cols {
            let (cw, ch) = match col {
                PairedColumn::Stacked { item, .. } => {
                    item_cell_size(item, s, row_font, true, false)
                }
                PairedColumn::Pair {
                    top: (_, top),
                    bottom,
                } => {
                    let (tw, th) = item_cell_size(top, s, row_font, true, false);
                    if let Some((_, bot)) = bottom {
                        let (bw, bh) = item_cell_size(bot, s, row_font, true, false);
                        (tw.max(bw), th + bh + 2.)
                    } else {
                        (tw, th)
                    }
                }
            };
            total_w += cw;
            max_h = max_h.max(ch);
        }
        return (
            total_w + 2. * cols.len().saturating_sub(1) as f32 + 4.,
            max_h + 2.,
        );
    }
    let sizes: Vec<_> = items
        .iter()
        .map(|i| item_cell_size(i, s, row_font, false, vertical))
        .collect();
    if vertical {
        (
            sizes.iter().map(|p| p.0).fold(0., f32::max) + 4.,
            sizes.iter().map(|p| p.1 + 2.).sum::<f32>() + 2.,
        )
    } else {
        (
            sizes.iter().map(|p| p.0).sum::<f32>() + 2. * sizes.len().saturating_sub(1) as f32 + 4.,
            sizes.iter().map(|p| p.1).fold(0., f32::max) + 4.,
        )
    }
}

fn visible_bar(
    items: &[TaskItem],
    s: &TaskbarSettings,
    vertical: bool,
    paired: bool,
    row_font: f32,
    limit: f32,
) -> (usize, (f32, f32)) {
    let full = bar_size(items, s, vertical, paired, row_font);
    let length = |size: (f32, f32)| if vertical { size.1 } else { size.0 };
    if length(full) <= limit || items.is_empty() {
        return (items.len(), full);
    }
    let mut count = items.len().saturating_sub(1);
    while count > 0
        && length(bar_size(&items[..count], s, vertical, paired, row_font)) + 24. > limit
    {
        count -= 1;
    }
    // Keep split RX/TX or Read/Write pairs together instead of clipping only the second half.
    if count > 0
        && count < items.len()
        && items[count - 1].split_rate
        && items[count].split_rate
        && items[count - 1].metric == items[count].metric
    {
        count -= 1;
    }
    if count == 0 {
        let (single_w, single_h) = bar_size(&items[..1], s, vertical, paired, row_font);
        return (
            0,
            if vertical {
                (single_w.max(24.), 24.)
            } else {
                (24., single_h)
            },
        );
    }
    let (w, h) = bar_size(&items[..count], s, vertical, paired, row_font);
    (count, if vertical { (w, h + 24.) } else { (w + 24., h) })
}

struct NativePopupX11 {
    conn: RustConnection,
    window: u32,
}

impl NativePopupX11 {
    fn new(window: &Window) -> Option<Self> {
        let handle = HasWindowHandle::window_handle(window).ok()?.as_raw();
        let id = match handle {
            RawWindowHandle::Xcb(h) => h.window.get(),
            RawWindowHandle::Xlib(h) => u32::try_from(h.window).ok()?,
            _ => return None,
        };
        let (conn, _) = x11rb::connect(None).ok()?;
        Some(Self { conn, window: id })
    }

    fn set_geometry(&self, bounds: Bounds<Pixels>, scale: f32) {
        if scale <= 0. {
            return;
        }
        let x = (f32::from(bounds.origin.x) * scale).round() as i32;
        let y = (f32::from(bounds.origin.y) * scale).round() as i32;
        let w = (f32::from(bounds.size.width) * scale).round().max(1.) as u32;
        let h = (f32::from(bounds.size.height) * scale).round().max(1.) as u32;
        let _ = self.conn.configure_window(
            self.window,
            &ConfigureWindowAux::new()
                .x(x)
                .y(y)
                .width(w)
                .height(h)
                .stack_mode(StackMode::ABOVE),
        );
        let _ = self.conn.flush();
    }

    fn ensure_above(&self) {
        let _ = self.conn.configure_window(
            self.window,
            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
        );
        let _ = self.conn.flush();
    }
}

#[derive(Default)]
pub(in crate::desktop) struct TaskbarHoverState {
    pub(super) active_target: Option<HoverTarget>,
    pub(super) bar_hovered: bool,
    pub(super) bar_cell: Option<usize>,
    pub(super) popup_hovered: bool,
    pub(super) seq: u64,
    pub(super) popup_opening: bool,
    pub(super) use_layer_fallback: bool,
    pub(super) popup_bounds: Option<Bounds<Pixels>>,
}

impl TaskbarHoverState {
    fn enter_cell(&mut self, cell_id: usize) -> u64 {
        self.bar_hovered = true;
        self.bar_cell = Some(cell_id);
        self.seq = self.seq.wrapping_add(1);
        self.seq
    }

    fn leave_cell(&mut self, cell_id: usize) -> bool {
        if self.bar_cell != Some(cell_id) {
            return false;
        }
        self.bar_hovered = false;
        self.bar_cell = None;
        !self.popup_hovered
    }

    fn leave_bar(&mut self) -> bool {
        self.bar_hovered = false;
        self.bar_cell = None;
        !self.popup_hovered
    }

    fn set_popup_hovered(&mut self, hovered: bool) -> bool {
        self.popup_hovered = hovered;
        if hovered {
            self.seq = self.seq.wrapping_add(1);
            false
        } else {
            !self.bar_hovered
        }
    }

    fn clear_popup(&mut self, clear_bar_hover: bool) {
        self.seq = self.seq.wrapping_add(1);
        self.active_target = None;
        self.popup_hovered = false;
        self.popup_opening = false;
        self.popup_bounds = None;
        if clear_bar_hover {
            self.bar_hovered = false;
            self.bar_cell = None;
        }
    }
}

pub(in crate::desktop) struct Taskbar {
    settings: TaskbarSettings,
    items: Vec<TaskItem>,
    edge: Edge,
    bar_count: usize,
    bar_size: (f32, f32),
    paired: bool,
    row_font: f32,
    screen: Screen,
    bar_bounds: Bounds<Pixels>,
    user_offset: i16,
    offset_bounds: (i16, i16),
    drag_start: Option<(f32, i16)>,
    drag_moved: bool,
    drag_offset: Option<i16>,
    active_hover: Option<HoverTarget>,
    detected_dark: Option<bool>,
    native: Option<NativeTaskbarX11>,
    monitor: gpui::WeakEntity<Monitor>,
    _dock_watch: Option<gpui::Task<()>>,
}

impl Taskbar {
    fn cell(
        s: &TaskbarSettings,
        item: &TaskItem,
        dark: bool,
        row_font: f32,
        width_override: Option<f32>,
        hovered: bool,
        paired: bool,
        vertical: bool,
    ) -> gpui::Div {
        let stacked = is_stacked_rate(item, s, paired, vertical);
        let (cw, h) = item_cell_size(item, s, row_font, paired, vertical);
        let w = width_override.unwrap_or(cw);
        let weight = if s.bold {
            gpui::FontWeight::BOLD
        } else {
            gpui::FontWeight::MEDIUM
        };
        let group = item.metric.group();
        let label_color = resolve_label_color(s, group, dark);
        let base_value_color = resolve_value_color(s, group, dark);
        let mut base = div()
            .relative()
            .w(px(w))
            .h(px(h))
            .flex_shrink_0()
            .overflow_hidden()
            .items_center()
            .flex()
            .text_size(px(row_font))
            .when(!s.font_family.is_empty(), |d| {
                d.font_family(s.font_family.clone())
            });

        if stacked && let Some(rp) = &item.rate_pair {
            let top_value_color = alert_color(rp.top_severity, dark).unwrap_or(base_value_color);
            let bottom_value_color =
                alert_color(rp.bottom_severity, dark).unwrap_or(base_value_color);
            let top_curve_color = alert_color(rp.top_severity, dark).unwrap_or(label_color);
            let bottom_curve_color = alert_color(rp.bottom_severity, dark).unwrap_or(label_color);
            let stacked_alert = item.severity.max(rp.top_severity).max(rp.bottom_severity);
            let stacked_accent = alert_color(stacked_alert, dark).unwrap_or(label_color);

            if hovered && s.style != TaskStyle::Capsule {
                base = base
                    .rounded_md()
                    .bg(gpui::rgba(if dark { 0xffffff1c } else { 0x00000014 }));
            }
            let rate_row =
                |tag: &str, val: &str, rh: f32, val_size: Option<f32>, row_value_color: u32| {
                    let mut r = div()
                        .relative()
                        .w_full()
                        .h(px(rh))
                        .line_height(px(rh))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .px_1()
                        .overflow_hidden()
                        .child(
                            div()
                                .whitespace_nowrap()
                                .font_weight(if s.short_labels {
                                    gpui::FontWeight::SEMIBOLD
                                } else {
                                    gpui::FontWeight::MEDIUM
                                })
                                .text_color(rgb(label_color))
                                .child(tag.to_owned()),
                        )
                        .child(
                            div()
                                .whitespace_nowrap()
                                .when_some(val_size, |d, sz| d.text_size(px(sz)))
                                .text_color(rgb(row_value_color))
                                .font_weight(weight)
                                .child(val.to_owned()),
                        );
                    if val_size.is_some() {
                        r = r.line_height(px(rh));
                    }
                    r
                };
            return match s.style {
                TaskStyle::Label => {
                    let rh = row_font + 4.;
                    base.flex_col()
                        .justify_center()
                        .gap(px(2.))
                        .child(rate_row(
                            &rp.top_tag,
                            &rp.top_val,
                            rh,
                            None,
                            top_value_color,
                        ))
                        .child(rate_row(
                            &rp.bottom_tag,
                            &rp.bottom_val,
                            rh,
                            None,
                            bottom_value_color,
                        ))
                }
                TaskStyle::DoubleCurve => {
                    let rh = row_font + 7.;
                    let curve_row = |tag: &str,
                                     val: &str,
                                     hist: &[f64],
                                     row_curve_color: u32,
                                     row_value_color: u32| {
                        div()
                            .relative()
                            .w_full()
                            .h(px(rh))
                            .line_height(px(rh))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .px_1()
                            .overflow_hidden()
                            .child(div().absolute().inset_0().child(taskbar_sparkline(
                                hist,
                                row_curve_color,
                                None,
                                true,
                            )))
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .font_weight(if s.short_labels {
                                        gpui::FontWeight::SEMIBOLD
                                    } else {
                                        gpui::FontWeight::MEDIUM
                                    })
                                    .text_color(rgb(label_color))
                                    .child(tag.to_owned()),
                            )
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .text_color(rgb(row_value_color))
                                    .font_weight(weight)
                                    .child(val.to_owned()),
                            )
                    };
                    base.flex_col()
                        .justify_center()
                        .gap(px(2.))
                        .child(curve_row(
                            &rp.top_tag,
                            &rp.top_val,
                            &rp.top_history,
                            top_curve_color,
                            top_value_color,
                        ))
                        .child(curve_row(
                            &rp.bottom_tag,
                            &rp.bottom_val,
                            &rp.bottom_history,
                            bottom_curve_color,
                            bottom_value_color,
                        ))
                }
                TaskStyle::Large => {
                    let rh = ((h - 6.) * 0.5).max(row_font + 2.);
                    base.flex_col()
                        .justify_center()
                        .gap(px(2.))
                        .child(rate_row(
                            &rp.top_tag,
                            &rp.top_val,
                            rh,
                            Some(row_font * 1.05),
                            top_value_color,
                        ))
                        .child(rate_row(
                            &rp.bottom_tag,
                            &rp.bottom_val,
                            rh,
                            Some(row_font * 1.05),
                            bottom_value_color,
                        ))
                }
                TaskStyle::Curve => {
                    let rh = row_font + 3.;
                    base.flex_col()
                        .justify_center()
                        .gap(px(1.))
                        .child(rate_row(
                            &rp.top_tag,
                            &rp.top_val,
                            rh,
                            None,
                            top_value_color,
                        ))
                        .child(rate_row(
                            &rp.bottom_tag,
                            &rp.bottom_val,
                            rh,
                            None,
                            bottom_value_color,
                        ))
                        .child(
                            taskbar_sparkline(&item.history, stacked_accent, item.ceiling, false)
                                .w(px((w - 8.).max(24.)))
                                .h(px(14.)),
                        )
                }
                TaskStyle::Capsule => {
                    let rh = row_font + 4.;
                    let pill = base
                        .flex_col()
                        .justify_center()
                        .gap(px(2.))
                        .px_1()
                        .rounded_lg();
                    let pill = if s.short_labels {
                        let bg_alpha = match (dark, hovered) {
                            (true, true) => 0x38,
                            (true, false) => 0x22,
                            (false, true) => 0x26,
                            (false, false) => 0x16,
                        };
                        let border_alpha = if dark { 0x68 } else { 0x55 };
                        pill.bg(gpui::rgba((stacked_accent << 8) | bg_alpha))
                            .border_1()
                            .border_color(gpui::rgba((stacked_accent << 8) | border_alpha))
                    } else {
                        pill.bg(gpui::rgba(match (dark, hovered) {
                            (true, true) => 0xffffff34,
                            (true, false) => 0xffffff1e,
                            (false, true) => 0x00000028,
                            (false, false) => 0x00000018,
                        }))
                    };
                    pill.child(rate_row(
                        &rp.top_tag,
                        &rp.top_val,
                        rh,
                        None,
                        top_value_color,
                    ))
                    .child(rate_row(
                        &rp.bottom_tag,
                        &rp.bottom_val,
                        rh,
                        None,
                        bottom_value_color,
                    ))
                }
            };
        }

        let item_alert = alert_color(item.severity, dark);
        let value_color = item_alert.unwrap_or(base_value_color);
        let accent_color = item_alert.unwrap_or(label_color);
        let has_label = !item.name.is_empty();
        let label_weight = if s.short_labels {
            gpui::FontWeight::BOLD
        } else {
            gpui::FontWeight::NORMAL
        };
        let label = || {
            div()
                .whitespace_nowrap()
                .font_weight(label_weight)
                .text_color(rgb(label_color))
                .child(item.name.clone())
        };
        let value = || {
            div()
                .whitespace_nowrap()
                .text_color(rgb(value_color))
                .font_weight(weight)
                .child(item.text.clone())
        };
        if !matches!(s.style, TaskStyle::Curve | TaskStyle::Large) {
            base = base.line_height(px(h));
        }
        if hovered && s.style != TaskStyle::Capsule {
            base = base
                .rounded_md()
                .bg(gpui::rgba(if dark { 0xffffff1c } else { 0x00000014 }));
        }
        match s.style {
            TaskStyle::Label => base
                .gap_1()
                .justify_between()
                .px_1()
                .when(has_label, |d| d.child(label()))
                .child(value()),
            TaskStyle::DoubleCurve => base
                .gap_1()
                .justify_between()
                .px_1()
                .when(item.metric.kind != "other.uptime", |d| {
                    d.child(div().absolute().inset_0().child(taskbar_sparkline(
                        &item.history,
                        accent_color,
                        item.ceiling,
                        true,
                    )))
                })
                .when(has_label, |d| d.child(label()))
                .child(value()),
            TaskStyle::Curve => base
                .flex_col()
                .justify_center()
                .px_1()
                .child(
                    horizontal()
                        .w_full()
                        .justify_between()
                        .gap_1()
                        .when(has_label, |d| d.child(label()))
                        .child(value()),
                )
                .child(if item.metric.kind == "other.uptime" {
                    div().w(px((w - 8.).max(24.))).h(px(14.))
                } else {
                    taskbar_sparkline(&item.history, accent_color, item.ceiling, false)
                        .w(px((w - 8.).max(24.)))
                        .h(px(14.))
                }),
            TaskStyle::Capsule if s.short_labels => {
                let bg_alpha = match (dark, hovered) {
                    (true, true) => 0x38,
                    (true, false) => 0x22,
                    (false, true) => 0x26,
                    (false, false) => 0x16,
                };
                let border_alpha = if dark { 0x68 } else { 0x55 };
                base.gap_2()
                    .when(has_label, |d| d.justify_between())
                    .when(!has_label, |d| d.justify_center())
                    .px_2()
                    .rounded_md()
                    .bg(gpui::rgba((accent_color << 8) | bg_alpha))
                    .border_1()
                    .border_color(gpui::rgba((accent_color << 8) | border_alpha))
                    .when(has_label, |d| d.child(label()))
                    .child(value())
            }
            TaskStyle::Capsule => {
                let dot = div().size(px(6.)).rounded_full().bg(rgb(accent_color));
                let pill = base
                    .px_2()
                    .rounded_full()
                    .bg(gpui::rgba(match (dark, hovered) {
                        (true, true) => 0xffffff34,
                        (true, false) => 0xffffff1e,
                        (false, true) => 0x00000028,
                        (false, false) => 0x00000018,
                    }));
                if has_label {
                    pill.gap_2()
                        .justify_between()
                        .child(horizontal().gap_1().child(dot).child(label()))
                        .child(value())
                } else {
                    pill.gap_1().justify_center().child(dot).child(value())
                }
            }
            TaskStyle::Large => base
                .flex_col()
                .justify_center()
                .items_start()
                .px_1()
                .when(has_label, |d| d.child(label()))
                .child(div().text_size(px(row_font * 1.35)).child(value())),
        }
    }

    fn open_main(&self, cx: &mut Context<Self>) {
        if let Some(m) = self.monitor.upgrade() {
            cx.defer(move |cx| {
                m.update(cx, |m, cx| {
                    m.close_taskbar_popup(cx);
                    m.tray.open_main(false);
                });
            });
        }
    }

    fn hover_cell(
        &self,
        cell_id: usize,
        target: HoverTarget,
        hovered: bool,
        cx: &mut Context<Self>,
    ) {
        if self.drag_start.is_some() || self.drag_moved {
            return;
        }
        if let Some(m) = self.monitor.upgrade() {
            cx.defer(move |cx| {
                m.update(cx, |m, cx| {
                    if hovered {
                        m.taskbar_enter_cell(cell_id, target, cx);
                    } else {
                        m.taskbar_leave_cell(cell_id, cx);
                    }
                });
            });
        }
    }

    fn leave_bar(&self, cx: &mut Context<Self>) {
        if let Some(m) = self.monitor.upgrade() {
            cx.defer(move |cx| {
                m.update(cx, |m, cx| m.taskbar_leave_bar(cx));
            });
        }
    }

    fn drag_move(
        &mut self,
        event: &gpui::MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.pressed_button != Some(MouseButton::Left) {
            if self.drag_start.is_some() {
                self.recover_interrupted_drag(cx);
            }
            return;
        }
        let Some((start_pos, base_offset)) = self.drag_start else {
            return;
        };
        let Some((rx, ry)) = self
            .native
            .as_ref()
            .and_then(|n| n.query_root_pointer(window.scale_factor()))
        else {
            return;
        };
        let vertical = matches!(self.edge, Edge::Left | Edge::Right);
        let cur = if vertical { ry } else { rx };
        let raw_delta = cur - start_pos;
        if !self.drag_moved && raw_delta.abs() < 5. {
            return;
        }
        self.drag_moved = true;
        let delta_offset = if self.settings.placement == TaskPlacement::Tray {
            -raw_delta
        } else {
            raw_delta
        };
        let (min_off, max_off) = self.offset_bounds;
        let new_offset = (f32::from(base_offset) + delta_offset)
            .round()
            .clamp(f32::from(min_off), f32::from(max_off)) as i16;
        if self.drag_offset != Some(new_offset) {
            self.drag_offset = Some(new_offset);
            if let Some(m) = self.monitor.upgrade() {
                cx.defer(move |cx| {
                    m.update(cx, |m, cx| {
                        m.close_taskbar_popup(cx);
                        m.components_ui.task_offset_dragging = true;
                        m.preview_taskbar_offset(Some(new_offset), cx);
                    });
                });
            }
        }
    }

    fn recover_interrupted_drag(&mut self, cx: &mut Context<Self>) {
        let Some(_) = self.drag_start.take() else {
            return;
        };
        let moved = self.drag_moved;
        self.drag_moved = false;
        let final_offset = self.drag_offset.take();
        if let Some(m) = self.monitor.upgrade() {
            cx.defer(move |cx| {
                m.update(cx, |m, cx| {
                    if moved && let Some(offset) = final_offset {
                        m.commit_taskbar_offset(offset, cx);
                    } else {
                        m.components_ui.task_offset_dragging = false;
                        m.preview_taskbar_offset(None, cx);
                    }
                });
            });
        }
    }

    fn finish_drag(&mut self, cx: &mut Context<Self>) {
        let Some(_) = self.drag_start.take() else {
            return;
        };
        let moved = self.drag_moved;
        self.drag_moved = false;
        let final_offset = self.drag_offset.take();
        if moved {
            if let Some(m) = self.monitor.upgrade() {
                cx.defer(move |cx| {
                    m.update(cx, |m, cx| {
                        if let Some(offset) = final_offset {
                            m.commit_taskbar_offset(offset, cx);
                        } else {
                            m.components_ui.task_offset_dragging = false;
                            m.preview_taskbar_offset(None, cx);
                        }
                    });
                });
            }
        } else {
            self.open_main(cx);
        }
    }
}

pub(super) fn style_preview(style: TaskStyle, short_labels: bool) -> gpui::Div {
    let settings = TaskbarSettings {
        style,
        short_labels,
        font_size: 12,
        ..Default::default()
    };
    let items = [
        TaskItem {
            metric: Metric {
                kind: "cpu.usage".into(),
                device: String::new(),
            },
            name: if short_labels { "C" } else { "CPU" }.into(),
            text: "6%".into(),
            rate_pair: None,
            split_rate: false,
            history: vec![4., 7., 5., 9., 6., 8., 6.],
            ceiling: Some(100.),
            severity: crate::thresholds::Severity::Normal,
        },
        TaskItem {
            metric: Metric {
                kind: "cpu.temperature".into(),
                device: String::new(),
            },
            name: if short_labels {
                "T".into()
            } else {
                tr("temperature").into()
            },
            text: "52 °C".into(),
            rate_pair: None,
            split_rate: false,
            history: vec![48., 50., 49., 53., 51., 52.],
            ceiling: None,
            severity: crate::thresholds::Severity::Normal,
        },
    ];
    let preview = if matches!(style, TaskStyle::Label | TaskStyle::DoubleCurve) {
        column()
    } else {
        horizontal()
    };
    preview
        .gap_1()
        .p_2()
        .rounded_md()
        .bg(rgb(crate::desktop::theme::palette().surface_pill))
        .children(items.iter().map(|item| {
            Taskbar::cell(
                &settings,
                item,
                crate::desktop::theme::is_dark(),
                12.,
                None,
                false,
                false,
                false,
            )
        }))
}

impl Render for Taskbar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = is_dark(
            self.settings.appearance,
            self.detected_dark,
            window.appearance(),
        );
        let mono_color = if dark { 0xf1f5f9 } else { INK };
        let font_px = px(self.row_font);
        let vertical = matches!(self.edge, Edge::Left | Edge::Right);
        let paired = self.paired;
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
        let mut bar = if vertical {
            column().items_center()
        } else if paired {
            div().flex().items_start()
        } else {
            horizontal()
        };
        bar = bar
            .gap(px(2.))
            .p(px(if paired { 1. } else { 2. }))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    if let Some(m) = this.monitor.upgrade() {
                        cx.defer(move |cx| {
                            m.update(cx, |m, cx| m.close_taskbar_popup(cx));
                        });
                    }
                    if this.native.is_none() {
                        this.open_main(cx);
                        return;
                    }
                    if let Some((rx, ry)) = this
                        .native
                        .as_ref()
                        .and_then(|n| n.query_root_pointer(window.scale_factor()))
                    {
                        let axis_pos = if vertical { ry } else { rx };
                        this.drag_start = Some((axis_pos, this.user_offset));
                        this.drag_moved = false;
                        this.drag_offset = None;
                    } else {
                        this.open_main(cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    if this.drag_start.is_some() {
                        this.recover_interrupted_drag(cx);
                    }
                    if let Some(m) = this.monitor.upgrade() {
                        cx.defer(move |cx| {
                            m.update(cx, |m, cx| {
                                m.close_taskbar_popup(cx);
                                m.components_ui.section = 2;
                                m.components_ui.query.clear();
                                m.components_ui.scroll.scroll_to_top_of_item(2);
                                m.tray.open_main(true);
                                cx.notify();
                            })
                        });
                    }
                }),
            );
        let visible = &self.items[..self.bar_count.min(self.items.len())];
        let active_hover = self.active_hover.as_ref();
        if paired {
            for col in pack_paired_columns(visible, &self.settings) {
                match col {
                    PairedColumn::Stacked { idx, item } => {
                        let target = HoverTarget::from_metric(&item.metric);
                        let move_target = target.clone();
                        let hovered = active_hover.is_some_and(|h| h == &target);
                        bar = bar.child(
                            Self::cell(
                                &self.settings,
                                item,
                                dark,
                                self.row_font,
                                None,
                                hovered,
                                true,
                                false,
                            )
                            .id(("tb-cell", idx))
                            .on_hover(cx.listener(move |this, is_hovered, _, cx| {
                                this.hover_cell(idx, target.clone(), *is_hovered, cx);
                            }))
                            .when(wayland, |d| {
                                d.on_mouse_move(cx.listener(move |this, _, _, cx| {
                                    this.hover_cell(idx, move_target.clone(), true, cx);
                                }))
                            }),
                        );
                    }
                    PairedColumn::Pair { top, bottom } => {
                        let mut col_w =
                            item_cell_size(top.1, &self.settings, self.row_font, true, false).0;
                        if let Some((_, b)) = bottom {
                            col_w = col_w.max(
                                item_cell_size(b, &self.settings, self.row_font, true, false).0,
                            );
                        }
                        let mut col_div = column().gap(px(2.));
                        for (cell_id, i) in std::iter::once(top).chain(bottom) {
                            let target = HoverTarget::from_metric(&i.metric);
                            let move_target = target.clone();
                            let hovered = active_hover.is_some_and(|h| h == &target);
                            col_div = col_div.child(
                                Self::cell(
                                    &self.settings,
                                    i,
                                    dark,
                                    self.row_font,
                                    Some(col_w),
                                    hovered,
                                    true,
                                    false,
                                )
                                .id(("tb-cell", cell_id))
                                .on_hover(cx.listener(move |this, is_hovered, _, cx| {
                                    this.hover_cell(cell_id, target.clone(), *is_hovered, cx);
                                }))
                                .when(wayland, |d| {
                                    d.on_mouse_move(cx.listener(move |this, _, _, cx| {
                                        this.hover_cell(cell_id, move_target.clone(), true, cx);
                                    }))
                                }),
                            );
                        }
                        bar = bar.child(col_div);
                    }
                }
            }
        } else {
            bar = bar.children(visible.iter().enumerate().map(|(idx, i)| {
                let target = HoverTarget::from_metric(&i.metric);
                let move_target = target.clone();
                let hovered = active_hover.is_some_and(|h| h == &target);
                Self::cell(
                    &self.settings,
                    i,
                    dark,
                    self.row_font,
                    None,
                    hovered,
                    false,
                    vertical,
                )
                .id(("tb-cell", idx))
                .on_hover(cx.listener(move |this, is_hovered, _, cx| {
                    this.hover_cell(idx, target.clone(), *is_hovered, cx);
                }))
                .when(wayland, |d| {
                    d.on_mouse_move(cx.listener(move |this, _, _, cx| {
                        this.hover_cell(idx, move_target.clone(), true, cx);
                    }))
                })
            }));
        }
        if visible.len() < self.items.len() {
            bar = bar.child(
                div()
                    .w(px(20.))
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(font_px)
                    .text_color(rgb(mono_color))
                    .child("…"),
            );
        }
        if self.items.is_empty() {
            bar = bar.child(
                div()
                    .text_size(font_px)
                    .text_color(rgb(mono_color))
                    .child(tr("readings")),
            );
        }
        let (bw, bh) = self.bar_size;
        let view = cx.weak_entity();
        div()
            .relative()
            .size_full()
            .bg(gpui::transparent_black())
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        let moving = view.clone();
                        window.on_mouse_event(
                            move |e: &gpui::MouseMoveEvent, phase, window, cx| {
                                if phase == gpui::DispatchPhase::Capture {
                                    let _ =
                                        moving.update(cx, |this, cx| this.drag_move(e, window, cx));
                                }
                            },
                        );
                        let finishing = view.clone();
                        window.on_mouse_event(move |e: &gpui::MouseUpEvent, phase, _, cx| {
                            if phase == gpui::DispatchPhase::Capture
                                && e.button == MouseButton::Left
                            {
                                let _ = finishing.update(cx, |this, cx| this.finish_drag(cx));
                            }
                        });
                        let leaving = view.clone();
                        window.on_mouse_event(move |_: &gpui::MouseExitEvent, phase, _, cx| {
                            if phase == gpui::DispatchPhase::Capture {
                                let _ = leaving.update(cx, |this, cx| this.leave_bar(cx));
                            }
                        });
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(
                bar.w(px(bw))
                    .h(px(bh))
                    .opacity(f32::from(self.settings.opacity.clamp(30, 100)) / 100.),
            )
    }
}

pub(in crate::desktop) struct TaskbarPopup {
    settings: TaskbarSettings,
    card: HoverCard,
    icon_cache: Entity<crate::desktop::icon_cache::LruIconCache>,
    detected_dark: Option<bool>,
    bounds: Bounds<Pixels>,
    hovered: bool,
    native: Option<NativePopupX11>,
    monitor: gpui::WeakEntity<Monitor>,
    generation: u64,
}

impl TaskbarPopup {
    fn set_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.hovered == hovered {
            return;
        }
        self.hovered = hovered;
        let generation = self.generation;
        if let Some(m) = self.monitor.upgrade() {
            cx.defer(move |cx| {
                m.update(cx, |m, cx| {
                    if m.taskbar_popup_generation == generation {
                        m.taskbar_popup_hover(hovered, cx);
                    }
                });
            });
        }
    }
}

impl Render for TaskbarPopup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = is_dark(
            self.settings.appearance,
            self.detected_dark,
            window.appearance(),
        );
        let perf_monitor = self.monitor.clone();
        let perf_target = self.card.target.clone();
        let hist_monitor = self.monitor.clone();
        let hist_target = self.card.target.clone();
        let view = cx.weak_entity();
        div()
            .id("taskbar-popup")
            .relative()
            .size_full()
            .bg(gpui::transparent_black())
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.set_hovered(*hovered, cx);
            }))
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        let entering = view.clone();
                        window.on_mouse_event(move |_: &gpui::MouseMoveEvent, phase, _, cx| {
                            if phase == gpui::DispatchPhase::Capture {
                                let _ = entering.update(cx, |this, cx| this.set_hovered(true, cx));
                            }
                        });
                        let leaving = view.clone();
                        window.on_mouse_event(move |_: &gpui::MouseExitEvent, phase, _, cx| {
                            if phase == gpui::DispatchPhase::Capture {
                                let _ = leaving.update(cx, |this, cx| this.set_hovered(false, cx));
                            }
                        });
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(
                div()
                    .id("taskbar-popup-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .child(render_hover_card(
                        &self.card,
                        dark,
                        &self.icon_cache,
                        move |_, cx| {
                            if let Some(m) = perf_monitor.upgrade() {
                                let target = perf_target.clone();
                                cx.defer(move |cx| {
                                    m.update(cx, |m, cx| {
                                        m.open_performance_from_taskbar(&target, cx);
                                    });
                                });
                            }
                        },
                        move |_, cx| {
                            if let Some(m) = hist_monitor.upgrade() {
                                let target = hist_target.clone();
                                cx.defer(move |cx| {
                                    m.update(cx, |m, cx| {
                                        m.open_history_from_taskbar(&target, cx);
                                    });
                                });
                            }
                        },
                    )),
            )
    }
}

fn fit_style(
    settings: &TaskbarSettings,
    vertical: bool,
    thickness: Option<f32>,
) -> (TaskbarSettings, bool, Option<u32>) {
    let mut render = settings.clone();
    let font = f32::from(render.font_size.clamp(10, 24));
    let single_required = match render.style {
        TaskStyle::Label => (font + 4.) + 4.,
        TaskStyle::DoubleCurve => (font + 7.) + 4.,
        TaskStyle::Curve => (font + 19.) + 4.,
        TaskStyle::Capsule => (font + 12.) + 4.,
        TaskStyle::Large => (font * 2.3 + 8.) + 4.,
    };
    let mut fallback = None;
    if !vertical
        && let Some(h) = thickness
        && single_required > h
        && render.style != TaskStyle::Label
    {
        render.style = TaskStyle::Label;
        fallback = Some(h.round() as u32);
    }
    let paired = !vertical
        && matches!(render.style, TaskStyle::Label | TaskStyle::DoubleCurve)
        && thickness.is_none_or(|h| {
            let pfont = effective_row_font(&render, true, Some(h));
            let row_h = if render.style == TaskStyle::DoubleCurve {
                pfont + 7.
            } else {
                pfont + 4.
            };
            row_h * 2. + 4. <= h
        });
    (render, paired, fallback)
}

fn placement(
    screen: &Screen,
    settings: &TaskbarSettings,
    panel: Option<PanelInfo>,
    bar_size: (f32, f32),
    reserve: f32,
) -> (Edge, Bounds<Pixels>) {
    let edge = requested_edge(settings.edge)
        .or_else(|| panel.map(|p| p.edge))
        .unwrap_or(Edge::Bottom);
    let matching_panel = panel.filter(|p| p.edge == edge);
    let sx = f32::from(screen.area.origin.x);
    let sy = f32::from(screen.area.origin.y);
    let sw = f32::from(screen.area.size.width);
    let sh = f32::from(screen.area.size.height);
    let (bw, bh) = bar_size;
    let vertical = matches!(edge, Edge::Left | Edge::Right);
    let (bx, by) = if vertical {
        let bx = if let Some(p) = matching_panel {
            let px_ = f32::from(p.area.origin.x);
            let pw = f32::from(p.area.size.width);
            if edge == Edge::Right && pw < bw {
                px_ + pw - bw
            } else {
                px_ + ((pw - bw) / 2.).max(0.)
            }
        } else if edge == Edge::Left {
            sx
        } else {
            sx + (sw - bw).max(0.)
        };
        let (ay, ah) = matching_panel.map_or((sy, sh), |p| {
            (f32::from(p.area.origin.y), f32::from(p.area.size.height))
        });
        let by = if settings.placement == TaskPlacement::Tray {
            ay + (ah - bh - reserve).max(0.)
        } else {
            ay + reserve
        };
        (bx, by)
    } else {
        let (ax, aw) = matching_panel.map_or((sx, sw), |p| {
            (f32::from(p.area.origin.x), f32::from(p.area.size.width))
        });
        let bx = if settings.placement == TaskPlacement::Tray {
            ax + (aw - bw - reserve).max(0.)
        } else {
            ax + reserve
        };
        let by = if let Some(p) = matching_panel {
            let py_ = f32::from(p.area.origin.y);
            let ph = f32::from(p.area.size.height);
            if edge == Edge::Bottom && ph < bh {
                py_ + ph - bh
            } else {
                py_ + ((ph - bh) / 2.).max(0.)
            }
        } else if edge == Edge::Top {
            sy
        } else {
            sy + (sh - bh).max(0.)
        };
        (bx, by)
    };
    let ww = bw.min(sw).max(1.);
    let wh = bh.min(sh).max(1.);
    let wx = bx.clamp(sx, (sx + sw - ww).max(sx));
    let wy = by.clamp(sy, (sy + sh - wh).max(sy));
    (
        edge,
        Bounds::new(point(px(wx), px(wy)), size(px(ww), px(wh))),
    )
}

struct BarLayout {
    edge: Edge,
    panel_thickness: Option<f32>,
    render_settings: TaskbarSettings,
    items: Vec<TaskItem>,
    paired: bool,
    row_font: f32,
    fallback_height: Option<u32>,
    bar_count: usize,
    dimensions: (f32, f32),
    bounds: Bounds<Pixels>,
    reserve: f32,
}

fn compute_bar_layout(
    screen: &Screen,
    settings: &TaskbarSettings,
    data: &[TaskItem],
    panel: Option<PanelInfo>,
    sni_count: usize,
    reserve_override: Option<f32>,
) -> BarLayout {
    let edge = requested_edge(settings.edge)
        .or_else(|| panel.map(|p| p.edge))
        .unwrap_or(Edge::Bottom);
    let vertical = matches!(edge, Edge::Left | Edge::Right);
    let length = if vertical {
        f32::from(screen.area.size.height)
    } else {
        f32::from(screen.area.size.width)
    };
    let thickness = panel.filter(|p| p.edge == edge).map(|p| {
        if vertical {
            f32::from(p.area.size.width)
        } else {
            f32::from(p.area.size.height)
        }
    });
    let auto_reserve = reserve_override
        .or_else(|| {
            panel
                .filter(|p| p.edge == edge && settings.placement == TaskPlacement::Tray)
                .and_then(|p| p.tray_reserve)
        })
        .unwrap_or_else(|| {
            estimate_auto_reserve(
                edge,
                settings.placement,
                sni_count,
                thickness,
                length,
                screen.primary,
            )
        });
    let reserve = total_reserve(auto_reserve, settings.offset);
    let (render_settings, paired, fallback_height) = fit_style(settings, vertical, thickness);
    let row_font = effective_row_font(&render_settings, paired, thickness);
    let items = expand_display_items(data, &render_settings, paired, vertical);
    let (bar_count, dimensions) = visible_bar(
        &items,
        &render_settings,
        vertical,
        paired,
        row_font,
        (length - reserve).max(32.),
    );
    let (edge, bounds) = placement(screen, settings, panel, dimensions, reserve);
    BarLayout {
        edge,
        panel_thickness: thickness,
        render_settings,
        items,
        paired,
        row_font,
        fallback_height,
        bar_count,
        dimensions,
        bounds,
        reserve,
    }
}

fn screen_edge_inset(screen: &Screen, bounds: Bounds<Pixels>, edge: Edge) -> f32 {
    let left = f32::from(screen.area.origin.x);
    let top = f32::from(screen.area.origin.y);
    let right = left + f32::from(screen.area.size.width);
    let bottom = top + f32::from(screen.area.size.height);
    let x = f32::from(bounds.origin.x);
    let y = f32::from(bounds.origin.y);
    match edge {
        Edge::Bottom => bottom - y - f32::from(bounds.size.height),
        Edge::Top => y - top,
        Edge::Left => x - left,
        Edge::Right => right - x - f32::from(bounds.size.width),
    }
    .max(0.)
}

fn hover_anchor_rect(
    items: &[TaskItem],
    visible_count: usize,
    s: &TaskbarSettings,
    vertical: bool,
    paired: bool,
    row_font: f32,
    target: &HoverTarget,
) -> Option<Bounds<Pixels>> {
    let visible = &items[..visible_count.min(items.len())];
    let pad = if paired { 1. } else { 2. };
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut include = |x: f32, y: f32, w: f32, h: f32| {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x + w);
        max_y = max_y.max(y + h);
    };
    if paired {
        let mut x = pad;
        for col in pack_paired_columns(visible, s) {
            match col {
                PairedColumn::Stacked { item, .. } => {
                    let (cw, ch) = item_cell_size(item, s, row_font, true, false);
                    if target.matches_metric(&item.metric) {
                        include(x, pad, cw, ch);
                    }
                    x += cw + 2.;
                }
                PairedColumn::Pair {
                    top: (_, top),
                    bottom,
                } => {
                    let (tw, th) = item_cell_size(top, s, row_font, true, false);
                    let mut col_w = tw;
                    if let Some((_, bot)) = bottom {
                        col_w = col_w.max(item_cell_size(bot, s, row_font, true, false).0);
                    }
                    if target.matches_metric(&top.metric) {
                        include(x, pad, col_w, th);
                    }
                    if let Some((_, bot)) = bottom {
                        let bh = item_cell_size(bot, s, row_font, true, false).1;
                        if target.matches_metric(&bot.metric) {
                            include(x, pad + th + 2., col_w, bh);
                        }
                    }
                    x += col_w + 2.;
                }
            }
        }
    } else if vertical {
        let max_w = visible
            .iter()
            .map(|i| item_cell_size(i, s, row_font, false, true).0)
            .fold(0., f32::max);
        let mut y = pad;
        for item in visible {
            let (cw, ch) = item_cell_size(item, s, row_font, false, true);
            let x = pad + ((max_w - cw) / 2.).max(0.);
            if target.matches_metric(&item.metric) {
                include(x, y, cw, ch);
            }
            y += ch + 2.;
        }
    } else {
        let mut x = pad;
        for item in visible {
            let (cw, ch) = item_cell_size(item, s, row_font, false, false);
            if target.matches_metric(&item.metric) {
                include(x, pad, cw, ch);
            }
            x += cw + 2.;
        }
    }
    if !min_x.is_finite() {
        return None;
    }
    Some(Bounds::new(
        point(px(min_x), px(min_y)),
        size(px((max_x - min_x).max(1.)), px((max_y - min_y).max(1.))),
    ))
}

fn hover_popup_bounds(
    screen: &Screen,
    bar_bounds: Bounds<Pixels>,
    local_anchor: Option<Bounds<Pixels>>,
    edge: Edge,
    card_size: (f32, f32),
) -> Bounds<Pixels> {
    let (pw, ph) = card_size;
    let bx = f32::from(bar_bounds.origin.x);
    let by = f32::from(bar_bounds.origin.y);
    let bw = f32::from(bar_bounds.size.width);
    let bh = f32::from(bar_bounds.size.height);
    let (ax, ay, aw, ah) = if let Some(a) = local_anchor {
        (
            bx + f32::from(a.origin.x),
            by + f32::from(a.origin.y),
            f32::from(a.size.width),
            f32::from(a.size.height),
        )
    } else {
        (bx, by, bw, bh)
    };
    let (raw_x, raw_y) = match edge {
        Edge::Bottom => (ax + (aw - pw) * 0.5, by - ph - 6.),
        Edge::Top => (ax + (aw - pw) * 0.5, by + bh + 6.),
        Edge::Right => (bx - pw - 6., ay + (ah - ph) * 0.5),
        Edge::Left => (bx + bw + 6., ay + (ah - ph) * 0.5),
    };
    let sx = f32::from(screen.area.origin.x);
    let sy = f32::from(screen.area.origin.y);
    let sw = f32::from(screen.area.size.width);
    let sh = f32::from(screen.area.size.height);
    let w = pw.min((sw - 12.).max(1.)).max(1.);
    let h = ph.min((sh - 12.).max(1.)).max(1.);
    let margin = 6.;
    let x = raw_x.clamp(sx + margin, (sx + sw - w - margin).max(sx));
    let y = raw_y.clamp(sy + margin, (sy + sh - h - margin).max(sy));
    Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
}

fn point_in_padded_bounds(pt: (f32, f32), bounds: Bounds<Pixels>, pad: f32) -> bool {
    let x0 = f32::from(bounds.origin.x) - pad;
    let y0 = f32::from(bounds.origin.y) - pad;
    let x1 = f32::from(bounds.origin.x) + f32::from(bounds.size.width) + pad;
    let y1 = f32::from(bounds.origin.y) + f32::from(bounds.size.height) + pad;
    pt.0 >= x0 && pt.0 <= x1 && pt.1 >= y0 && pt.1 <= y1
}

fn wayland_layer_options(
    edge: Edge,
    placement: TaskPlacement,
    reserve: f32,
    inset: f32,
) -> gpui::layer_shell::LayerShellOptions {
    use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
    let (anchor, margin) = match (edge, placement) {
        (Edge::Bottom, TaskPlacement::Tray) => (
            Anchor::BOTTOM | Anchor::RIGHT,
            (px(0.), px(reserve), px(inset), px(0.)),
        ),
        (Edge::Bottom, TaskPlacement::Start) => (
            Anchor::BOTTOM | Anchor::LEFT,
            (px(0.), px(0.), px(inset), px(reserve)),
        ),
        (Edge::Top, TaskPlacement::Tray) => (
            Anchor::TOP | Anchor::RIGHT,
            (px(inset), px(reserve), px(0.), px(0.)),
        ),
        (Edge::Top, TaskPlacement::Start) => (
            Anchor::TOP | Anchor::LEFT,
            (px(inset), px(0.), px(0.), px(reserve)),
        ),
        (Edge::Left, TaskPlacement::Tray) => (
            Anchor::LEFT | Anchor::BOTTOM,
            (px(0.), px(0.), px(reserve), px(inset)),
        ),
        (Edge::Left, TaskPlacement::Start) => (
            Anchor::LEFT | Anchor::TOP,
            (px(reserve), px(0.), px(0.), px(inset)),
        ),
        (Edge::Right, TaskPlacement::Tray) => (
            Anchor::RIGHT | Anchor::BOTTOM,
            (px(0.), px(inset), px(reserve), px(0.)),
        ),
        (Edge::Right, TaskPlacement::Start) => (
            Anchor::RIGHT | Anchor::TOP,
            (px(reserve), px(inset), px(0.), px(0.)),
        ),
    };
    LayerShellOptions {
        namespace: "argus-taskbar-monitor".into(),
        layer: Layer::Overlay,
        anchor,
        exclusive_zone: Some(px(-1.)),
        margin: Some(margin),
        keyboard_interactivity: KeyboardInteractivity::None,
        ..Default::default()
    }
}

fn wayland_popup_geometry(
    edge: Edge,
) -> (
    gpui::popup::PopupAnchor,
    gpui::popup::PopupGravity,
    gpui::Point<Pixels>,
) {
    use gpui::popup::{PopupAnchor, PopupGravity};
    match edge {
        Edge::Bottom => (PopupAnchor::Top, PopupGravity::Top, point(px(0.), px(-6.))),
        Edge::Top => (
            PopupAnchor::Bottom,
            PopupGravity::Bottom,
            point(px(0.), px(6.)),
        ),
        Edge::Right => (
            PopupAnchor::Left,
            PopupGravity::Left,
            point(px(-6.), px(0.)),
        ),
        Edge::Left => (
            PopupAnchor::Right,
            PopupGravity::Right,
            point(px(6.), px(0.)),
        ),
    }
}

fn wayland_popup_options(
    parent: gpui::AnyWindowHandle,
    anchor_rect: Bounds<Pixels>,
    edge: Edge,
) -> gpui::popup::PopupOptions {
    use gpui::popup::{PopupConstraintAdjustment, PopupOptions};
    let (anchor, gravity, offset) = wayland_popup_geometry(edge);
    PopupOptions {
        parent,
        anchor_rect,
        anchor,
        gravity,
        constraint_adjustment: PopupConstraintAdjustment::SLIDE_X
            | PopupConstraintAdjustment::SLIDE_Y
            | PopupConstraintAdjustment::FLIP_X
            | PopupConstraintAdjustment::FLIP_Y,
        offset,
        grab: false,
    }
}

fn wayland_popup_layer_options(
    screen: &Screen,
    bounds: Bounds<Pixels>,
) -> gpui::layer_shell::LayerShellOptions {
    use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
    let x = f32::from(bounds.origin.x - screen.area.origin.x);
    let y = f32::from(bounds.origin.y - screen.area.origin.y);
    LayerShellOptions {
        namespace: "argus-taskbar-popup".into(),
        layer: if is_kde_wayland() {
            Layer::Top
        } else {
            Layer::Overlay
        },
        anchor: Anchor::TOP | Anchor::LEFT,
        exclusive_zone: Some(px(-1.)),
        margin: Some((px(y), px(0.), px(0.), px(x))),
        keyboard_interactivity: KeyboardInteractivity::None,
        ..Default::default()
    }
}

const HOVER_OPEN_DELAY: Duration = Duration::from_millis(140);
const HOVER_CLOSE_DELAY: Duration = Duration::from_millis(220);

impl Monitor {
    fn sync_taskbar_hover_highlight(&mut self, cx: &mut Context<Self>) {
        let active = self.taskbar_hover.active_target.clone();
        if let Some(bar_handle) = self.taskbar {
            let _ = bar_handle.update(cx, |bar, _, cx| {
                if bar.active_hover != active {
                    bar.active_hover = active;
                    cx.notify();
                }
            });
        }
    }

    pub(in crate::desktop) fn on_taskbar_popup_closed(&mut self, cx: &mut Context<Self>) {
        self.taskbar_popup = None;
        if !self.window_open {
            self.background_trim_pending = Some(std::time::Instant::now());
        }
        self.taskbar_popup_generation = self.taskbar_popup_generation.wrapping_add(1);
        self.taskbar_hover.clear_popup(false);
        self.sync_taskbar_hover_highlight(cx);
    }

    pub(in crate::desktop) fn close_taskbar_popup(&mut self, cx: &mut Context<Self>) {
        self.close_taskbar_popup_inner(false, cx);
    }

    fn close_taskbar_popup_inner(&mut self, clear_bar_hover: bool, cx: &mut Context<Self>) {
        self.taskbar_popup_generation = self.taskbar_popup_generation.wrapping_add(1);
        self.taskbar_hover.clear_popup(clear_bar_hover);
        if let Some(handle) = self.taskbar_popup.take() {
            if !self.window_open {
                self.background_trim_pending = Some(std::time::Instant::now());
            }
            let _ = handle.update(cx, |_, w, _| w.remove_window());
        }
        self.sync_taskbar_hover_highlight(cx);
    }

    fn taskbar_enter_cell(&mut self, cell_id: usize, target: HoverTarget, cx: &mut Context<Self>) {
        if self.components_ui.task_offset_dragging {
            return;
        }
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
        if wayland && self.taskbar_hover.bar_hovered && self.taskbar_hover.bar_cell == Some(cell_id)
        {
            return;
        }
        // GPUI may retain a hit-test position after the pointer leaves a Wayland
        // surface. Only accept entries while the compositor reports it hovered.
        if wayland
            && !self.taskbar.is_some_and(|bar| {
                bar.update(cx, |_, w, _| w.is_window_hovered())
                    .unwrap_or(false)
            })
        {
            return;
        }
        let seq = self.taskbar_hover.enter_cell(cell_id);

        if self.taskbar_popup.is_some() {
            self.show_taskbar_hover_popup(target, false, cx);
            return;
        }
        // Avoid spawning duplicate open_window calls while an open is already in-flight.
        if self.taskbar_hover.popup_opening {
            self.taskbar_hover.active_target = Some(target);
            self.sync_taskbar_hover_highlight(cx);
            return;
        }
        cx.spawn(async move |view, cx| {
            cx.background_executor().timer(HOVER_OPEN_DELAY).await;
            let _ = view.update(cx, |m, cx| {
                if m.taskbar_hover.seq == seq
                    && m.taskbar_hover.bar_hovered
                    && !m.components_ui.task_offset_dragging
                {
                    m.show_taskbar_hover_popup(target, false, cx);
                }
            });
        })
        .detach();
    }

    fn taskbar_leave_cell(&mut self, cell_id: usize, cx: &mut Context<Self>) {
        if self.taskbar_hover.leave_cell(cell_id) {
            self.schedule_hover_close(cx);
        }
    }

    fn taskbar_leave_bar(&mut self, cx: &mut Context<Self>) {
        if self.taskbar_hover.leave_bar() {
            self.schedule_hover_close(cx);
        }
    }

    fn taskbar_popup_hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.taskbar_hover.set_popup_hovered(hovered) {
            self.schedule_hover_close(cx);
        }
    }

    fn schedule_hover_close(&mut self, cx: &mut Context<Self>) {
        if self.taskbar_hover.bar_hovered || self.taskbar_hover.popup_hovered {
            return;
        }
        self.taskbar_hover.seq = self.taskbar_hover.seq.wrapping_add(1);
        let seq = self.taskbar_hover.seq;
        if self.taskbar_popup.is_none()
            && !self.taskbar_hover.popup_opening
            && self.taskbar_hover.active_target.is_none()
        {
            return;
        }
        cx.spawn(async move |view, cx| {
            cx.background_executor().timer(HOVER_CLOSE_DELAY).await;
            let _ = view.update(cx, |m, cx| {
                if m.taskbar_hover.seq == seq
                    && !m.taskbar_hover.bar_hovered
                    && !m.taskbar_hover.popup_hovered
                {
                    m.close_taskbar_popup(cx);
                }
            });
        })
        .detach();
    }

    fn open_performance_from_taskbar(&mut self, target: &HoverTarget, cx: &mut Context<Self>) {
        self.close_taskbar_popup_inner(true, cx);
        self.switch_page(Page::Performance, cx);
        self.device = target.to_performance_device();
        self.cpu_details = false;
        self.memory_details = false;
        self.disk_details = false;
        self.gpu_details = false;
        self.memory_hover = None;
        self.disk_scroll.set_offset(point(px(0.), px(0.)));
        self.network_scroll.set_offset(point(px(0.), px(0.)));
        self.gpu_ui.scroll.set_offset(point(px(0.), px(0.)));
        self.tray.show_main();
        cx.notify();
    }

    fn open_history_from_taskbar(&mut self, target: &HoverTarget, cx: &mut Context<Self>) {
        self.close_taskbar_popup_inner(true, cx);
        self.switch_page(Page::History, cx);
        self.history_ui
            .select_group(target.to_history_group(), &self.history_store.catalog);
        self.tray.show_main();
        cx.notify();
    }

    fn show_taskbar_hover_popup(
        &mut self,
        target: HoverTarget,
        fallback_layer: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(bar_handle) = self.taskbar else {
            return;
        };
        let Ok((
            screen,
            bar_bounds,
            edge,
            settings,
            items,
            bar_count,
            paired,
            row_font,
            detected_dark,
        )) = bar_handle.update(cx, |bar, _, _| {
            (
                bar.screen.clone(),
                bar.bar_bounds,
                bar.edge,
                bar.settings.clone(),
                bar.items.clone(),
                bar.bar_count,
                bar.paired,
                bar.row_font,
                bar.detected_dark,
            )
        })
        else {
            return;
        };
        let vertical = matches!(edge, Edge::Left | Edge::Right);
        let local_anchor = hover_anchor_rect(
            &items, bar_count, &settings, vertical, paired, row_font, &target,
        );
        let card = build_hover_card(self, &target);
        let card_size = (HOVER_CARD_WIDTH, card.estimated_height());
        let pbounds = hover_popup_bounds(&screen, bar_bounds, local_anchor, edge, card_size);
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
        let use_layer = fallback_layer || self.taskbar_hover.use_layer_fallback;

        let prev_target = self.taskbar_hover.active_target.clone();
        self.taskbar_hover.active_target = Some(target.clone());
        self.sync_taskbar_hover_highlight(cx);

        // Reuse the open popup in-place on X11 (zero flicker), Wayland layer fallback, or same target updates.
        if let Some(popup_handle) = self.taskbar_popup
            && (!wayland || use_layer || prev_target.as_ref() == Some(&target))
        {
            let card_clone = card.clone();
            let settings_clone = settings.clone();
            let updated = popup_handle.update(cx, |popup, window, cx| {
                let win_scale = window.scale_factor();
                let size_changed = popup.bounds.size != pbounds.size;
                let moved = popup.bounds != pbounds;
                popup.card = card_clone;
                popup.settings = settings_clone;
                popup.detected_dark = detected_dark;
                popup.bounds = pbounds;
                if !wayland {
                    if let Some(native) = &popup.native {
                        if moved {
                            native.set_geometry(pbounds, win_scale);
                        } else {
                            native.ensure_above();
                        }
                    }
                    if size_changed {
                        window.resize(pbounds.size);
                    }
                } else if size_changed {
                    window.resize(pbounds.size);
                }
                if wayland && use_layer && moved {
                    window.set_layer_shell_position(point(
                        pbounds.origin.x - screen.area.origin.x,
                        pbounds.origin.y - screen.area.origin.y,
                    ));
                }
                cx.notify();
            });
            if updated.is_ok() {
                self.taskbar_hover.popup_bounds = Some(pbounds);
                return;
            }
            self.taskbar_popup = None;
        }

        self.taskbar_popup_generation = self.taskbar_popup_generation.wrapping_add(1);
        let generation = self.taskbar_popup_generation;
        self.taskbar_hover.popup_hovered = false;
        self.taskbar_hover.popup_opening = true;
        self.taskbar_hover.popup_bounds = Some(pbounds);
        if let Some(old) = self.taskbar_popup.take() {
            let _ = old.update(cx, |_, w, _| w.remove_window());
        }

        let tried_anchored_popup = wayland && !use_layer;
        let mut options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(pbounds)),
            display_id: Some(screen.display),
            titlebar: None,
            focus: false,
            is_resizable: false,
            is_minimizable: false,
            window_decorations: Some(gpui::WindowDecorations::Client),
            window_background: WindowBackgroundAppearance::Transparent,
            app_id: Some(crate::tray::APP_ID.to_owned()),
            ..Default::default()
        };
        if wayland {
            if !use_layer {
                options.window_bounds = Some(WindowBounds::Windowed(Bounds::new(
                    point(px(0.), px(0.)),
                    pbounds.size,
                )));
                let anchor_rect = local_anchor
                    .unwrap_or_else(|| Bounds::new(point(px(0.), px(0.)), bar_bounds.size));
                options.kind = WindowKind::AnchoredPopup(wayland_popup_options(
                    bar_handle.into(),
                    anchor_rect,
                    edge,
                ));
            } else {
                options.kind =
                    WindowKind::LayerShell(wayland_popup_layer_options(&screen, pbounds));
            }
        } else {
            options.kind = WindowKind::PopUp;
        }
        let monitor = cx.weak_entity();
        let icon_cache = self.icon_cache.clone();
        let opened_target = target;
        let opening = cx.open_window(options, move |window, cx| {
            let win_scale = window.scale_factor();
            let native = if !wayland {
                let n = NativePopupX11::new(window);
                if let Some(native) = &n {
                    native.set_geometry(pbounds, win_scale);
                }
                n
            } else {
                None
            };
            window.set_window_title("Argus Taskbar Detail");
            cx.new(|_: &mut Context<TaskbarPopup>| TaskbarPopup {
                settings,
                card,
                icon_cache,
                detected_dark,
                bounds: pbounds,
                hovered: false,
                native,
                monitor,
                generation,
            })
        });
        cx.spawn(async move |view, cx| {
            let result = opening.await;
            let _ = view.update(cx, |m, cx| {
                if m.taskbar_popup_generation != generation {
                    if let Ok(h) = result {
                        let _ = h.update(cx, |_, w, _| w.remove_window());
                    }
                    return;
                }
                m.taskbar_hover.popup_opening = false;
                let Some(latest_target) = m.taskbar_hover.active_target.clone() else {
                    if let Ok(h) = result {
                        let _ = h.update(cx, |_, w, _| w.remove_window());
                    }
                    return;
                };
                match result {
                    Ok(h) if h.update(cx, |_, _, _| ()).is_ok() => {
                        m.taskbar_popup = Some(h);
                        if wayland {
                            m.watch_wayland_popup_hover(generation, cx);
                        }
                        if latest_target != opened_target {
                            m.show_taskbar_hover_popup(latest_target, false, cx);
                        }
                    }
                    Ok(_) | Err(_) if tried_anchored_popup => {
                        m.taskbar_hover.use_layer_fallback = true;
                        m.show_taskbar_hover_popup(latest_target, true, cx);
                    }
                    Ok(_) | Err(_) => {
                        m.taskbar_popup = None;
                        m.taskbar_hover.clear_popup(false);
                        m.sync_taskbar_hover_highlight(cx);
                    }
                }
            });
        })
        .detach();
    }

    fn watch_wayland_popup_hover(&mut self, generation: u64, cx: &mut Context<Self>) {
        // Wayland cannot query the global pointer. Check the compositor's hover status
        // for both surfaces, including the gap between the bar and its popup.
        cx.spawn(async move |view, cx| {
            let mut outside = 0;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                let result = view.update(cx, |m, cx| {
                    if m.taskbar_popup_generation != generation {
                        return None;
                    }
                    let popup = m.taskbar_popup?;
                    let over_popup = popup
                        .update(cx, |_, w, _| w.is_window_hovered())
                        .unwrap_or(false);
                    let over_bar = m.taskbar.is_some_and(|bar| {
                        bar.update(cx, |_, w, _| w.is_window_hovered())
                            .unwrap_or(false)
                    });
                    if over_bar || over_popup {
                        outside = 0;
                    } else {
                        outside += 1;
                    }
                    if outside >= 2 {
                        m.close_taskbar_popup_inner(true, cx);
                        None
                    } else {
                        Some(())
                    }
                });
                if !matches!(result, Ok(Some(()))) {
                    break;
                }
            }
        })
        .detach();
    }

    pub(in crate::desktop) fn preview_taskbar_offset(
        &mut self,
        offset: Option<i16>,
        cx: &mut Context<Self>,
    ) {
        if self.components_ui.task_offset_preview == offset {
            return;
        }
        self.components_ui.task_offset_preview = offset;
        cx.notify();
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
        if !wayland {
            self.update_taskbar(cx);
        }
    }

    fn commit_taskbar_offset(&mut self, offset: i16, cx: &mut Context<Self>) {
        self.components_ui.task_offset_preview = None;
        self.components_ui.task_offset_dragging = false;
        let clamped = offset.clamp(-1200, 2400);
        if self.component_settings.taskbar.offset != clamped {
            self.change_components(|s| s.taskbar.offset = clamped, cx);
        } else {
            self.update_taskbar(cx);
            cx.notify();
        }
    }

    pub(in crate::desktop) fn update_taskbar(&mut self, cx: &mut Context<Self>) {
        if !self.component_settings.taskbar.enabled {
            self.taskbar_generation = self.taskbar_generation.wrapping_add(1);
            self.taskbar_opening = false;
            self.taskbar_surface_key.clear();
            self.taskbar_fallback_panel_height = None;
            self.components_ui.taskbar_panel_edge = None;
            self.components_ui.taskbar_panel_thickness = None;
            self.components_ui.taskbar_error = false;
            self.close_taskbar_popup(cx);
            if let Some(handle) = self.taskbar.take() {
                let _ = handle.update(cx, |_, w, _| w.remove_window());
            }
            return;
        }
        let user_offset = self.component_settings.taskbar.offset;
        let mut s = self.component_settings.taskbar.clone();
        s.offset = self
            .components_ui
            .task_offset_preview
            .unwrap_or(user_offset);
        let data = task_items(self);
        let sni_count = self.tray.sni_item_count();
        let tray_count = (s.placement == TaskPlacement::Tray).then_some(sni_count);
        let dragging = self.components_ui.task_offset_dragging
            || self.components_ui.task_offset_preview.is_some();
        let cached_screens = self
            .components_ui
            .cached_screens
            .get_or_insert_with(|| screens(cx))
            .clone();
        let Some(screen) = selected_screen_from(&cached_screens, &s.display).cloned() else {
            self.components_ui.taskbar_error = true;
            self.taskbar_fallback_panel_height = None;
            self.close_taskbar_popup(cx);
            if let Some(handle) = self.taskbar.take() {
                let _ = handle.update(cx, |_, w, _| w.remove_window());
            }
            cx.notify();
            return;
        };
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
        let wayland_panel = if is_kde_wayland() {
            let panels = WAYLAND_PLASMA_PANELS.lock().unwrap();
            let edges = if let Some(edge) = requested_edge(s.edge) {
                vec![edge]
            } else {
                vec![Edge::Bottom, Edge::Top, Edge::Left, Edge::Right]
            };
            edges
                .into_iter()
                .find_map(|edge| plasma_panel_position(&panels, &screen, edge, s.placement))
        } else {
            None
        };
        let wayland_reserve = wayland_panel.map(|(_, reserve)| reserve);
        let wayland_layout = wayland.then(|| {
            compute_bar_layout(
                &screen,
                &s,
                &data,
                wayland_panel.map(|(p, _)| p),
                sni_count,
                wayland_reserve,
            )
        });
        let surface_key = if wayland {
            let layout = wayland_layout.as_ref().unwrap();
            let inset = screen_edge_inset(&screen, layout.bounds, layout.edge);
            serde_json::to_string(&(
                &screen.key,
                layout.edge,
                s.placement,
                (layout.reserve * 10.).round() as i32,
                (inset * 10.).round() as i32,
            ))
            .unwrap_or_default()
        } else {
            screen.key.clone()
        };

        if let Some(handle) = self.taskbar
            && self.taskbar_surface_key == surface_key
        {
            let display_key = s.display.clone();
            let prev_screens = cached_screens.clone();
            let has_popup = self.taskbar_popup.is_some();
            let popup_bounds_snapshot = self.taskbar_hover.popup_bounds;
            let updated = handle.update(cx, |bar, window, cx| {
                let win_scale = window.scale_factor();
                if !wayland {
                    record_x11_scale(win_scale);
                }
                let mut current_screen = screen.clone();
                let mut current_screens = prev_screens;
                let mut refreshed_screens = None;
                if !wayland
                    && !dragging
                    && let Some(native) = &mut bar.native
                {
                    let now = Instant::now();
                    if native
                        .last_monitors_check
                        .is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_secs(3))
                    {
                        native.last_monitors_check = Some(now);
                        if let Some(new_screens) = x11_screens_from_conn(
                            &native.conn,
                            native.root,
                            current_screen.display,
                            win_scale,
                        ) && new_screens != current_screens
                        {
                            native.last_panel = None;
                            if let Some(matched) =
                                selected_screen_from(&new_screens, &display_key).cloned()
                            {
                                current_screen = matched;
                            }
                            current_screens = new_screens.clone();
                            refreshed_screens = Some(new_screens);
                        }
                    }
                }
                let need_dark = s.appearance == TaskAppearance::Auto;
                let panel = if wayland {
                    wayland_panel.map(|(p, _)| p)
                } else {
                    x11_panel(
                        &current_screen,
                        bar.native.as_mut(),
                        Some(bar.bar_bounds),
                        dragging,
                        need_dark,
                        tray_count,
                    )
                };
                let layout = compute_bar_layout(
                    &current_screen,
                    &s,
                    &data,
                    panel,
                    sni_count,
                    wayland_reserve,
                );
                let detected_dark = if !need_dark {
                    None
                } else if wayland {
                    detect_wayland_panel_dark()
                } else if let Some(p) = panel.filter(|p| p.edge == layout.edge) {
                    p.dark.or(bar.detected_dark)
                } else {
                    None
                };
                let resolved_edge = Some(edge_to_task_edge(layout.edge));
                let offset_bounds = offset_range_for_screen(
                    &current_screens,
                    &display_key,
                    s.edge,
                    resolved_edge,
                    layout.panel_thickness,
                    s.placement,
                    sni_count,
                );
                let mut close_popup_now = false;
                if !wayland {
                    if let Some(native) = &mut bar.native {
                        let size_changed = bar.bar_bounds.size != layout.bounds.size;
                        if bar.bar_bounds != layout.bounds {
                            native.set_geometry(layout.bounds, win_scale);
                        }
                        if size_changed {
                            window.resize(layout.bounds.size);
                        }
                        if !dragging {
                            native.set_fullscreen_hidden(&current_screen);
                            if native.mapped {
                                native.ensure_above();
                            } else {
                                close_popup_now = true;
                            }
                        }
                        if has_popup
                            && !close_popup_now
                            && let Some(pt) = native.query_root_pointer(win_scale)
                        {
                            let over_bar = point_in_padded_bounds(pt, layout.bounds, 10.);
                            let over_popup = popup_bounds_snapshot
                                .is_some_and(|pb| point_in_padded_bounds(pt, pb, 10.));
                            if !over_bar && !over_popup {
                                close_popup_now = true;
                            }
                        }
                    }
                } else if bar.bar_bounds.size != layout.bounds.size {
                    window.resize(layout.bounds.size);
                }
                bar.settings = layout.render_settings;
                bar.items = layout.items;
                bar.edge = layout.edge;
                bar.bar_count = layout.bar_count;
                bar.bar_size = layout.dimensions;
                bar.paired = layout.paired;
                bar.row_font = layout.row_font;
                bar.screen = current_screen;
                bar.bar_bounds = layout.bounds;
                bar.user_offset = user_offset;
                bar.offset_bounds = offset_bounds;
                bar.detected_dark = detected_dark;
                cx.notify();
                (
                    layout.fallback_height,
                    refreshed_screens,
                    resolved_edge,
                    layout.panel_thickness,
                    close_popup_now,
                )
            });
            if let Ok((
                fallback_height,
                refreshed_screens,
                resolved_edge,
                panel_thickness,
                close_popup_now,
            )) = updated
            {
                self.components_ui.taskbar_panel_edge = resolved_edge;
                self.components_ui.taskbar_panel_thickness = panel_thickness;
                if let Some(new_screens) = refreshed_screens {
                    self.components_ui.cached_screens = Some(new_screens);
                    cx.notify();
                }
                if self.taskbar_fallback_panel_height != fallback_height {
                    self.taskbar_fallback_panel_height = fallback_height;
                    cx.notify();
                }
                if close_popup_now {
                    self.close_taskbar_popup_inner(true, cx);
                } else if let Some(target) = self.taskbar_hover.active_target.clone()
                    && self.taskbar_popup.is_some()
                {
                    self.show_taskbar_hover_popup(target, false, cx);
                }
                return;
            }
            // Window handle became invalid; fall through to recreate.
            self.taskbar = None;
        }

        // Guard in-flight open or failed-key retry spam for the exact same surface key.
        if self.taskbar.is_none()
            && self.taskbar_surface_key == surface_key
            && (self.taskbar_opening || self.components_ui.taskbar_error)
        {
            return;
        }

        self.taskbar_surface_key = surface_key;
        self.taskbar_generation = self.taskbar_generation.wrapping_add(1);
        let generation = self.taskbar_generation;
        self.taskbar_opening = true;
        self.close_taskbar_popup(cx);
        if let Some(handle) = self.taskbar.take() {
            let _ = handle.update(cx, |_, w, _| w.remove_window());
        }

        let need_dark = s.appearance == TaskAppearance::Auto;
        let initial_panel = if wayland {
            None
        } else {
            x11_panel_initial(&screen, None, need_dark, tray_count)
        };
        let panel = if wayland {
            wayland_panel.map(|(p, _)| p)
        } else {
            initial_panel.map(|(info, _)| info)
        };
        let initial_dock = initial_panel.map(|(_, win)| win);
        let layout = compute_bar_layout(&screen, &s, &data, panel, sni_count, wayland_reserve);
        let detected_dark = if !need_dark {
            None
        } else if wayland {
            detect_wayland_panel_dark()
        } else {
            panel.filter(|p| p.edge == layout.edge).and_then(|p| p.dark)
        };
        let resolved_edge = Some(edge_to_task_edge(layout.edge));
        self.components_ui.taskbar_panel_edge = resolved_edge;
        self.components_ui.taskbar_panel_thickness = layout.panel_thickness;
        let offset_bounds = offset_range_for_screen(
            &cached_screens,
            &s.display,
            s.edge,
            resolved_edge,
            layout.panel_thickness,
            s.placement,
            sni_count,
        );
        self.taskbar_fallback_panel_height = layout.fallback_height;
        let mut options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(layout.bounds)),
            display_id: Some(screen.display),
            titlebar: None,
            focus: false,
            is_resizable: false,
            is_minimizable: false,
            window_decorations: Some(gpui::WindowDecorations::Client),
            window_background: WindowBackgroundAppearance::Transparent,
            app_id: Some(crate::tray::APP_ID.to_owned()),
            ..Default::default()
        };
        if wayland {
            let mut layer = wayland_layer_options(
                layout.edge,
                s.placement,
                layout.reserve,
                screen_edge_inset(&screen, layout.bounds, layout.edge),
            );
            if is_kde_wayland() {
                // KWin treats this scope as a dock, which survives Show Desktop.
                layer.namespace = "dock".into();
                // Keep the monitor above normal windows while allowing fullscreen
                // capture surfaces to cover it. Overlay would draw over them.
                layer.layer = gpui::layer_shell::Layer::Top;
            }
            options.kind = WindowKind::LayerShell(layer);
        } else {
            options.kind = WindowKind::PopUp;
        }
        let monitor = cx.weak_entity();
        let screen_for_view = screen.clone();
        let opening = cx.open_window(options, move |window, cx| {
            let win_scale = window.scale_factor();
            if !wayland {
                record_x11_scale(win_scale);
            }
            let native = if !wayland {
                let mut n = NativeTaskbarX11::new(window);
                if let Some(native) = &mut n {
                    native.set_geometry(layout.bounds, win_scale);
                    native.watch_dock(initial_dock);
                    native.last_panel = Some((Instant::now(), panel));
                    native.last_monitors_check = Some(Instant::now());
                }
                n
            } else {
                None
            };
            window.set_window_title("Argus Taskbar Monitor");
            cx.new(|cx: &mut Context<Taskbar>| {
                let dock_watch = if is_kde_wayland() {
                    Some(cx.spawn(async move |view, cx| {
                        let mut connection = None;
                        let mut failures = 0;
                        loop {
                            let (next_connection, panels) = cx
                                .background_executor()
                                .spawn(poll_plasma_panels(connection.take()))
                                .await;
                            connection = next_connection;
                            failures = if panels.is_some() { 0 } else { failures + 1 };
                            let changed = {
                                let mut cached = WAYLAND_PLASMA_PANELS.lock().unwrap();
                                match panels {
                                    Some(panels) if *cached != panels => {
                                        *cached = panels;
                                        true
                                    }
                                    None if failures >= 3 && !cached.is_empty() => {
                                        cached.clear();
                                        true
                                    }
                                    _ => false,
                                }
                            };
                            let monitor = view.update(cx, |bar, _| bar.monitor.clone());
                            let Ok(monitor) = monitor else { break };
                            if changed && let Some(m) = monitor.upgrade() {
                                let _ = m.update(cx, |m, cx| m.update_taskbar(cx));
                            }
                            cx.background_executor()
                                .timer(Duration::from_secs(if failures > 0 { 10 } else { 2 }))
                                .await;
                        }
                    }))
                } else if !wayland {
                    Some({
                        cx.spawn(async move |view, cx| {
                            loop {
                                cx.background_executor()
                                    .timer(Duration::from_millis(120))
                                    .await;
                                let trigger = view.update(cx, |bar, _| {
                                    if bar.drag_start.is_some() {
                                        return None;
                                    }
                                    let changed = bar
                                        .native
                                        .as_mut()
                                        .is_some_and(NativeTaskbarX11::drain_dock_events);
                                    changed.then(|| bar.monitor.clone())
                                });
                                match trigger {
                                    Ok(Some(monitor)) => {
                                        if let Some(m) = monitor.upgrade() {
                                            let _ = m.update(cx, |m, cx| m.update_taskbar(cx));
                                        }
                                    }
                                    Ok(None) => {}
                                    Err(_) => break,
                                }
                            }
                        })
                    })
                } else {
                    None
                };
                Taskbar {
                    settings: layout.render_settings,
                    items: layout.items,
                    edge: layout.edge,
                    bar_count: layout.bar_count,
                    bar_size: layout.dimensions,
                    paired: layout.paired,
                    row_font: layout.row_font,
                    screen: screen_for_view,
                    bar_bounds: layout.bounds,
                    user_offset,
                    offset_bounds,
                    drag_start: None,
                    drag_moved: false,
                    drag_offset: None,
                    active_hover: None,
                    detected_dark,
                    native,
                    monitor,
                    _dock_watch: dock_watch,
                }
            })
        });
        cx.spawn(async move |view, cx| {
            let result = opening.await;
            let _ = view.update(cx, |m, cx| {
                if m.taskbar_generation != generation {
                    if let Ok(h) = result {
                        let _ = h.update(cx, |_, w, _| w.remove_window());
                    }
                    return;
                }
                m.taskbar_opening = false;
                if !m.component_settings.taskbar.enabled {
                    if let Ok(h) = result {
                        let _ = h.update(cx, |_, w, _| w.remove_window());
                    }
                    return;
                }
                match result {
                    Ok(h) => {
                        m.taskbar = Some(h);
                        m.components_ui.taskbar_error = false;
                        m.update_taskbar(cx);
                    }
                    Err(e) => {
                        eprintln!("{}: {e}", tr("taskbarError"));
                        m.components_ui.taskbar_error = true;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Screen {
        Screen {
            key: "test".into(),
            name: "Display 1".into(),
            display: DisplayId::new(0),
            primary: true,
            scale: 1.,
            area: Bounds::new(point(px(1000.), px(0.)), size(px(1920.), px(1080.))),
        }
    }

    fn make_item(kind: &str, name: &str, text: &str) -> TaskItem {
        TaskItem {
            metric: Metric {
                kind: kind.into(),
                device: String::new(),
            },
            name: name.into(),
            text: text.into(),
            rate_pair: None,
            split_rate: false,
            history: vec![],
            ceiling: None,
            severity: crate::thresholds::Severity::Normal,
        }
    }

    fn make_rate_item(
        kind: &str,
        name: &str,
        top_tag: &str,
        top_val: &str,
        bot_tag: &str,
        bot_val: &str,
    ) -> TaskItem {
        TaskItem {
            metric: Metric {
                kind: kind.into(),
                device: String::new(),
            },
            name: name.into(),
            text: format!("{top_tag} {top_val} {bot_tag} {bot_val}"),
            rate_pair: Some(RatePair {
                top_tag: top_tag.into(),
                top_val: top_val.into(),
                bottom_tag: bot_tag.into(),
                bottom_val: bot_val.into(),
                top_history: vec![10., 20.],
                bottom_history: vec![5., 15.],
                top_severity: crate::thresholds::Severity::Normal,
                bottom_severity: crate::thresholds::Severity::Normal,
            }),
            split_rate: false,
            history: vec![15., 35.],
            ceiling: None,
            severity: crate::thresholds::Severity::Normal,
        }
    }

    #[test]
    fn placement_respects_edge_offset_and_panel_centering() {
        let scr = screen();
        let s = TaskbarSettings::default();
        let (edge, b) = placement(&scr, &s, None, (200., 32.), 160.);
        assert_eq!(edge, Edge::Bottom);
        assert_eq!(f32::from(b.origin.x), 2560.);
        assert_eq!(f32::from(b.origin.y), 1048.);

        // Center vertically inside a 44px bottom panel.
        let bottom_panel = PanelInfo {
            edge: Edge::Bottom,
            area: Bounds::new(point(px(1000.), px(1036.)), size(px(1920.), px(44.))),
            tray_reserve: None,
            dark: None,
        };
        let (edge, centered) = placement(&scr, &s, Some(bottom_panel), (200., 32.), 160.);
        assert_eq!(edge, Edge::Bottom);
        assert_eq!(f32::from(centered.origin.y), 1042.);

        // Center horizontally inside a 56px left panel.
        let left_panel = PanelInfo {
            edge: Edge::Left,
            area: Bounds::new(point(px(1000.), px(0.)), size(px(56.), px(1080.))),
            tray_reserve: None,
            dark: None,
        };
        let left_s = TaskbarSettings {
            edge: TaskEdge::Left,
            placement: TaskPlacement::Start,
            offset: 20,
            ..s.clone()
        };
        let (edge, left_b) = placement(&scr, &left_s, Some(left_panel), (40., 200.), 20.);
        assert_eq!(edge, Edge::Left);
        assert_eq!(f32::from(left_b.origin.x), 1008.);
        assert_eq!(f32::from(left_b.origin.y), 20.);

        // Hover popup sits 6px outside the bar toward screen interior, centered over the anchor.
        let p = hover_popup_bounds(&scr, centered, None, Edge::Bottom, (336., 320.));
        assert_eq!(f32::from(p.origin.y + p.size.height), 1036.);
        assert_eq!(f32::from(p.size.width), 336.);
        assert_eq!(f32::from(p.origin.x), 2492.);
    }

    #[test]
    fn tray_boundary_tracks_notification_visibility_and_scale() {
        for scale in [1usize, 2] {
            let width = 176 * scale;
            let mut pixels = vec![48; width * 4 * 16];
            assert_eq!(tray_icon_start(&pixels, width, scale as f32), None);
            for first in [128, 98] {
                for x in first * scale..(first + 18) * scale {
                    pixels[(width * 8 + x) * 4] = 220;
                }
                assert_eq!(
                    tray_icon_start(&pixels, width, scale as f32),
                    Some(first * scale)
                );
            }
        }
    }

    #[test]
    fn tray_boundary_rejects_noise_and_crowded_panels() {
        let mut pixels = vec![200; 176 * 4 * 16];
        pixels[100 * 4] = 0;
        assert_eq!(tray_icon_start(&pixels, 176, 1.), None);
        pixels[..176 * 4].fill(0);
        assert_eq!(tray_icon_start(&pixels, 176, 1.), None);
    }

    #[test]
    fn measured_tray_reserve_precedes_manual_offset() {
        let scr = screen();
        let settings = TaskbarSettings {
            offset: -10,
            ..TaskbarSettings::default()
        };
        let panel = PanelInfo {
            edge: Edge::Bottom,
            area: Bounds::new(point(px(1000.), px(1036.)), size(px(1920.), px(44.))),
            tray_reserve: Some(643.),
            dark: None,
        };
        let layout = compute_bar_layout(&scr, &settings, &[], Some(panel), 10, None);
        assert_eq!(layout.reserve, 633.);
        assert_eq!(layout.bounds.origin.x + layout.bounds.size.width, px(2287.));
    }

    #[test]
    fn kde_panel_parser_estimates_tray_and_start_reserves() {
        let applets_rc = r#"
[Containments][2]
lastScreen=0
location=4
plugin=org.kde.panel

[Containments][2][Applets][3]
plugin=org.kde.plasma.kickoff

[Containments][2][Applets][4]
plugin=org.kde.plasma.pager

[Containments][2][Applets][5]
plugin=org.kde.plasma.icontasks

[Containments][2][Applets][6]
plugin=org.kde.plasma.marginsseparator

[Containments][2][Applets][7]
plugin=org.kde.plasma.systemmonitor.cpu

[Containments][2][Applets][8]
plugin=org.kde.plasma.systemmonitor.memory

[Containments][2][Applets][9]
plugin=org.kde.plasma.systemtray

[Containments][2][Applets][9][Configuration]
SystrayContainmentId=12

[Containments][2][Applets][10]
plugin=org.kde.plasma.digitalclock

[Containments][2][Applets][11]
plugin=org.kde.plasma.showdesktop

[Containments][2][General]
AppletOrder=3;4;5;6;7;8;9;10;11

[Containments][12]
plugin=org.kde.plasma.private.systemtray

[Containments][12][General]
extraItems=org.kde.plasma.volume,org.kde.plasma.networkmanagement,org.kde.plasma.battery,org.kde.plasma.brightness,org.kde.plasma.bluetooth,org.kde.plasma.clipboard,org.kde.plasma.notifications
shownItems=org.kde.plasma.notifications
"#;
        let shell_rc = r#"
[PlasmaViews][Panel 2]
floating=1

[PlasmaViews][Panel 2][Defaults]
thickness=44
"#;
        let info = parse_kde_panel_info(applets_rc, shell_rc, Edge::Bottom, true).unwrap();
        assert!(info.floating);
        assert_eq!(info.thickness, Some(44.));
        assert_eq!(
            info.start_side_applets,
            vec!["org.kde.plasma.kickoff", "org.kde.plasma.pager"]
        );
        assert_eq!(
            info.tray_side_applets,
            vec![
                "org.kde.plasma.marginsseparator",
                "org.kde.plasma.systemmonitor.cpu",
                "org.kde.plasma.systemmonitor.memory",
                "org.kde.plasma.systemtray",
                "org.kde.plasma.digitalclock",
                "org.kde.plasma.showdesktop",
            ]
        );
        assert_eq!(info.tray_builtin_visible, 7);

        let tray_0 = kde_panel_reserve(&info, false, TaskPlacement::Tray, 0, 44.);
        let tray_9 = kde_panel_reserve(&info, false, TaskPlacement::Tray, 9, 44.);
        assert!(tray_9 > tray_0);
        // 18 + 8 + (2 * 42) + (28 + 16 * 28.16) + 90 + 36 + 18 = 732.56
        assert!((tray_9 - 732.56).abs() < 0.2);

        // Secondary screen must not reuse primary screen 0's panel config.
        assert!(parse_kde_panel_info(applets_rc, shell_rc, Edge::Bottom, false).is_none());

        // A marginsseparator or panelspacer placed between systemtray and clock must not drop systemtray.
        let right_sep_rc = r#"
[Containments][10]
location=4
lastScreen=0
plugin=org.kde.panel

[Containments][10][General]
AppletOrder=1;2;3;4;5

[Containments][10][Applets][1]
plugin=org.kde.plasma.kickoff

[Containments][10][Applets][2]
plugin=org.kde.plasma.icontasks

[Containments][10][Applets][3]
plugin=org.kde.plasma.systemtray

[Containments][10][Applets][4]
plugin=org.kde.plasma.panelspacer

[Containments][10][Applets][5]
plugin=org.kde.plasma.digitalclock
"#;
        let right_sep = parse_kde_panel_info(right_sep_rc, "", Edge::Bottom, true).unwrap();
        assert!(
            right_sep
                .tray_side_applets
                .iter()
                .any(|p| p == "org.kde.plasma.systemtray")
        );
        assert!(
            right_sep
                .tray_side_applets
                .iter()
                .any(|p| p == "org.kde.plasma.digitalclock")
        );

        let start = kde_panel_reserve(&info, false, TaskPlacement::Start, 9, 44.);
        // 18 + 44 + 56 + 14 = 132
        assert_eq!(start, 132.);
    }

    #[test]
    fn derive_panel_strip_applies_floating_gap_when_unmaximized() {
        let scr_area = Bounds::new(point(px(0.), px(920.)), size(px(1920.), px(1080.)));
        let floating = derive_panel_strip(
            scr_area,
            (1920., 2000.),
            (0., 1940., 1920., 60.),
            Some([0., 0., 0., 44.]),
            true,
        )
        .unwrap();
        assert_eq!(floating.edge, Edge::Bottom);
        assert_eq!(f32::from(floating.area.origin.y), 1948.);
        assert_eq!(f32::from(floating.area.size.height), 44.);

        let non_floating = derive_panel_strip(
            scr_area,
            (1920., 2000.),
            (0., 1940., 1920., 60.),
            Some([0., 0., 0., 44.]),
            false,
        )
        .unwrap();
        assert_eq!(f32::from(non_floating.area.origin.y), 1956.);
        assert_eq!(f32::from(non_floating.area.size.height), 44.);
    }

    #[test]
    fn derive_panel_strip_accounts_for_multi_monitor_root_gaps() {
        // Unequal dual monitors: left 1920x1080 at (0, 200), right 2560x1440 at (1920, 0).
        let left_area = Bounds::new(point(px(0.), px(200.)), size(px(1920.), px(1080.)));
        let bottom = derive_panel_strip(
            left_area,
            (4480., 1440.),
            (0., 1220., 1920., 60.),
            Some([0., 0., 0., 204.]),
            false,
        )
        .unwrap();
        assert_eq!(bottom.edge, Edge::Bottom);
        assert_eq!(f32::from(bottom.area.origin.y), 1236.);
        assert_eq!(f32::from(bottom.area.size.height), 44.);

        let top = derive_panel_strip(
            left_area,
            (4480., 1440.),
            (0., 200., 1920., 52.),
            Some([0., 0., 236., 0.]),
            false,
        )
        .unwrap();
        assert_eq!(top.edge, Edge::Top);
        assert_eq!(f32::from(top.area.origin.y), 200.);
        assert_eq!(f32::from(top.area.size.height), 36.);

        let right = derive_panel_strip(
            left_area,
            (4480., 1440.),
            (1860., 200., 60., 1080.),
            Some([0., 2608., 0., 0.]),
            false,
        )
        .unwrap();
        assert_eq!(right.edge, Edge::Right);
        assert_eq!(f32::from(right.area.origin.x), 1872.);
        assert_eq!(f32::from(right.area.size.width), 48.);
    }

    #[test]
    fn offset_range_supports_negative_and_positive_fine_tuning() {
        let screens = vec![screen()];
        let (min_off, max_off) = offset_range_for_screen(
            &screens,
            "test",
            TaskEdge::Bottom,
            None,
            Some(44.),
            TaskPlacement::Tray,
            4,
        );
        assert!(min_off < 0);
        assert!(min_off >= -1200);
        assert!(max_off >= 400);
        assert!(max_off <= 2400);

        let (start_min, start_max) = offset_range_for_screen(
            &screens,
            "test",
            TaskEdge::Bottom,
            None,
            Some(44.),
            TaskPlacement::Start,
            4,
        );
        assert!(start_min < 0);
        assert!(start_max >= max_off);

        // Auto edge must follow the detected vertical panel axis instead of assuming Bottom.
        let (_, auto_left_max) = offset_range_for_screen(
            &screens,
            "test",
            TaskEdge::Auto,
            Some(TaskEdge::Left),
            Some(44.),
            TaskPlacement::Tray,
            4,
        );
        assert!(auto_left_max < max_off);
    }

    #[test]
    fn standard_zero_decimal_cell_size_is_more_compact_than_two_decimal_custom() {
        let cpu = make_item("cpu.usage", "CPU 利用率", "9%");
        let standard = TaskbarSettings::default();
        let custom_2 = TaskbarSettings {
            format: TaskFormat::Custom,
            decimals: 2,
            ..Default::default()
        };
        let (std_w, _) = cell_size(&cpu, &standard, 13.);
        let (cust_w, _) = cell_size(&cpu, &custom_2, 13.);
        assert!(std_w < cust_w);

        let temp = make_item("cpu.temperature", "温度", "52 °C");
        let (t_std_w, _) = cell_size(&temp, &standard, 13.);
        let (t_cust_w, _) = cell_size(&temp, &custom_2, 13.);
        assert!(t_std_w < t_cust_w);
    }

    #[test]
    fn wayland_layer_options_uses_native_edge_anchors() {
        use gpui::layer_shell::Anchor;
        let cases = [
            (
                Edge::Bottom,
                TaskPlacement::Tray,
                180.,
                Anchor::BOTTOM | Anchor::RIGHT,
                (0., 180., 0., 0.),
            ),
            (
                Edge::Bottom,
                TaskPlacement::Start,
                20.,
                Anchor::BOTTOM | Anchor::LEFT,
                (0., 0., 0., 20.),
            ),
            (
                Edge::Top,
                TaskPlacement::Tray,
                170.,
                Anchor::TOP | Anchor::RIGHT,
                (0., 170., 0., 0.),
            ),
            (
                Edge::Top,
                TaskPlacement::Start,
                10.,
                Anchor::TOP | Anchor::LEFT,
                (0., 0., 0., 10.),
            ),
            (
                Edge::Left,
                TaskPlacement::Tray,
                175.,
                Anchor::LEFT | Anchor::BOTTOM,
                (0., 0., 175., 0.),
            ),
            (
                Edge::Left,
                TaskPlacement::Start,
                15.,
                Anchor::LEFT | Anchor::TOP,
                (15., 0., 0., 0.),
            ),
            (
                Edge::Right,
                TaskPlacement::Tray,
                185.,
                Anchor::RIGHT | Anchor::BOTTOM,
                (0., 0., 185., 0.),
            ),
            (
                Edge::Right,
                TaskPlacement::Start,
                25.,
                Anchor::RIGHT | Anchor::TOP,
                (25., 0., 0., 0.),
            ),
        ];
        for (edge, place, reserve, expected_anchor, (t, r, b, l)) in cases {
            let opts = wayland_layer_options(edge, place, reserve, 0.);
            assert_eq!(opts.anchor, expected_anchor);
            assert_eq!(opts.margin, Some((px(t), px(r), px(b), px(l))));
        }
    }

    #[test]
    fn wayland_popup_options_and_layer_fallback_cover_all_edges() {
        use gpui::layer_shell::Anchor;
        use gpui::popup::{PopupAnchor, PopupGravity};
        for (edge, anchor, gravity, offset) in [
            (
                Edge::Bottom,
                PopupAnchor::Top,
                PopupGravity::Top,
                point(px(0.), px(-6.)),
            ),
            (
                Edge::Top,
                PopupAnchor::Bottom,
                PopupGravity::Bottom,
                point(px(0.), px(6.)),
            ),
            (
                Edge::Right,
                PopupAnchor::Left,
                PopupGravity::Left,
                point(px(-6.), px(0.)),
            ),
            (
                Edge::Left,
                PopupAnchor::Right,
                PopupGravity::Right,
                point(px(6.), px(0.)),
            ),
        ] {
            assert_eq!(wayland_popup_geometry(edge), (anchor, gravity, offset));
        }
        let screen = screen();
        let bounds = Bounds::new(
            screen.area.origin + point(px(120.), px(80.)),
            size(px(352.), px(300.)),
        );
        let layer = wayland_popup_layer_options(&screen, bounds);
        assert_eq!(layer.anchor, Anchor::TOP | Anchor::LEFT);
        assert_eq!(layer.margin, Some((px(80.), px(0.), px(0.), px(120.))));
    }

    #[test]
    fn plasma_panel_positions_follow_visible_widgets_and_floating_inset() {
        let screen = screen();
        let panel = PlasmaPanel {
            location: "bottom".into(),
            screen: PlasmaRect {
                x: 1000.,
                y: 0.,
                width: 1920.,
                height: 1080.,
            },
            thickness: 44.,
            floating: true,
            alignment: "center".into(),
            offset: 0.,
            minimum: 1920.,
            maximum: 1920.,
            widgets: vec![
                PlasmaWidget {
                    kind: "org.kde.plasma.icontasks".into(),
                    geometry: PlasmaRect {
                        x: 65.,
                        y: 8.,
                        width: 1300.,
                        height: 44.,
                    },
                },
                PlasmaWidget {
                    kind: "org.kde.plasma.systemtray".into(),
                    geometry: PlasmaRect {
                        x: 1370.,
                        y: 16.,
                        width: 400.,
                        height: 28.,
                    },
                },
            ],
        };
        let (info, reserve) = plasma_panel_position(
            std::slice::from_ref(&panel),
            &screen,
            Edge::Bottom,
            TaskPlacement::Tray,
        )
        .unwrap();
        assert_eq!(reserve, 556.);
        let settings = TaskbarSettings::default();
        let layout = compute_bar_layout(&screen, &settings, &[], Some(info), 0, Some(reserve));
        assert_eq!(
            screen_edge_inset(&screen, layout.bounds, Edge::Bottom),
            8. + (44. - f32::from(layout.bounds.size.height)) / 2.
        );
        let (_, start_reserve) = plasma_panel_position(
            std::slice::from_ref(&panel),
            &screen,
            Edge::Bottom,
            TaskPlacement::Start,
        )
        .unwrap();
        assert_eq!(start_reserve, 71.);
        let mut changed = panel.clone();
        changed.widgets[1].geometry.x -= 28.;
        assert_eq!(
            plasma_panel_position(&[changed], &screen, Edge::Bottom, TaskPlacement::Tray)
                .unwrap()
                .1,
            584.
        );
        assert!(plasma_panel_position(&[panel], &screen, Edge::Top, TaskPlacement::Tray).is_none());
    }

    #[test]
    fn plasma_panel_gap_tracks_retracted_floating_panels() {
        let mut panel = PlasmaPanel {
            location: "bottom".into(),
            screen: PlasmaRect {
                x: 0.,
                y: 0.,
                width: 1920.,
                height: 1080.,
            },
            thickness: 44.,
            floating: true,
            alignment: "center".into(),
            offset: 0.,
            minimum: 1920.,
            maximum: 1920.,
            widgets: vec![PlasmaWidget {
                kind: "org.kde.plasma.systemtray".into(),
                geometry: PlasmaRect {
                    x: 100.,
                    y: 24.,
                    width: 400.,
                    height: 28.,
                },
            }],
        };
        // A 28px tray centered in a 44px panel has an 8px inner inset.
        assert_eq!(plasma_panel_gap(&panel, Edge::Bottom), 0.);
        panel.widgets[0].geometry.y = 20.;
        assert_eq!(plasma_panel_gap(&panel, Edge::Bottom), 4.);
        panel.widgets[0].geometry.y = 16.;
        assert_eq!(plasma_panel_gap(&panel, Edge::Bottom), 8.);
        assert_eq!(plasma_panel_gap(&panel, Edge::Top), 8.);
        panel.widgets[0].geometry.y = 8.;
        assert_eq!(plasma_panel_gap(&panel, Edge::Top), 0.);
        panel.widgets[0].geometry.x = 24.;
        panel.widgets[0].geometry.width = 28.;
        assert_eq!(plasma_panel_gap(&panel, Edge::Right), 0.);
        panel.widgets[0].geometry.x = 16.;
        assert_eq!(plasma_panel_gap(&panel, Edge::Right), 8.);
        panel.widgets[0].geometry.x = 8.;
        assert_eq!(plasma_panel_gap(&panel, Edge::Left), 0.);
        panel.floating = false;
        assert_eq!(plasma_panel_gap(&panel, Edge::Bottom), 0.);
    }

    #[test]
    fn formats_and_smooths_rate_pairs() {
        let metric = Metric {
            kind: "network.rate".into(),
            device: String::new(),
        };
        let reading = c::Reading {
            value: 3072.,
            text: "↓ 1 KB/s  ↑ 2 KB/s".into(),
            fraction: None,
            rates: Some((1024., 2048.)),
        };
        let mut next = reading.clone();
        next.rates = Some((3072., 4096.));
        assert_eq!(
            format_reading(
                &metric,
                Some(&reading),
                &[reading.clone(), next],
                &TaskbarSettings {
                    format: TaskFormat::Smooth,
                    ..Default::default()
                }
            ),
            "↓ 2 KB/s ↑ 3 KB/s"
        );
        assert_eq!(
            format_reading(
                &metric,
                Some(&reading),
                &[],
                &TaskbarSettings {
                    format: TaskFormat::Compact,
                    ..Default::default()
                }
            ),
            "↓ 1K ↑ 2K"
        );
        assert_eq!(
            format_reading(
                &metric,
                Some(&reading),
                &[reading.clone()],
                &TaskbarSettings {
                    format: TaskFormat::Custom,
                    decimals: 2,
                    compact_units: true,
                    ..Default::default()
                }
            ),
            "↓ 1.00K ↑ 2.00K"
        );

        let gib = 1024.0 * 1024.0 * 1024.0;
        let gbps = c::Reading {
            value: 3.5 * gib,
            text: String::new(),
            fraction: None,
            rates: Some((1.5 * gib, 2.0 * gib)),
        };
        assert_eq!(
            format_reading(&metric, Some(&gbps), &[], &TaskbarSettings::default()),
            "↓ 1.50 GB/s ↑ 2.00 GB/s"
        );
        assert_eq!(
            format_reading(
                &metric,
                Some(&gbps),
                &[],
                &TaskbarSettings {
                    format: TaskFormat::Compact,
                    ..Default::default()
                }
            ),
            "↓ 1.50G ↑ 2.00G"
        );

        let nan_rates = c::Reading {
            value: f64::NAN,
            text: String::new(),
            fraction: None,
            rates: Some((f64::NAN, -5.)),
        };
        assert_eq!(
            format_reading(&metric, Some(&nan_rates), &[], &TaskbarSettings::default()),
            "↓ 0 KB/s ↑ 0 KB/s"
        );

        let fan = Metric {
            kind: "gpu.fan".into(),
            device: "0".into(),
        };
        let fan_reading = c::Reading {
            value: 1800.,
            text: "1800 RPM".into(),
            fraction: None,
            rates: None,
        };
        assert_eq!(
            format_reading(
                &fan,
                Some(&fan_reading),
                &[],
                &TaskbarSettings {
                    format: TaskFormat::Compact,
                    ..Default::default()
                }
            ),
            "1800R"
        );

        let mem = Metric {
            kind: "memory.used".into(),
            device: String::new(),
        };
        let mem_reading = c::Reading {
            value: 12.34,
            text: "12.3 GiB".into(),
            fraction: None,
            rates: None,
        };
        assert_eq!(
            format_reading(
                &mem,
                Some(&mem_reading),
                std::slice::from_ref(&mem_reading),
                &TaskbarSettings {
                    format: TaskFormat::Smooth,
                    ..Default::default()
                }
            ),
            "12.3 GiB"
        );
    }

    #[test]
    fn other_uptime_formats_without_truncating_text() {
        let uptime = Metric {
            kind: "other.uptime".into(),
            device: String::new(),
        };
        let reading = c::Reading {
            value: 0.,
            text: "12d 4h 30m 5W".into(),
            fraction: None,
            rates: None,
        };
        assert_eq!(
            format_reading(
                &uptime,
                Some(&reading),
                &[reading.clone()],
                &TaskbarSettings {
                    format: TaskFormat::Compact,
                    ..Default::default()
                }
            ),
            "12d 4h 30m 5W"
        );
        assert_eq!(
            format_reading(
                &uptime,
                Some(&reading),
                &[reading.clone()],
                &TaskbarSettings {
                    format: TaskFormat::Custom,
                    compact_units: true,
                    decimals: 2,
                    ..Default::default()
                }
            ),
            "12d 4h 30m 5W"
        );
    }

    #[test]
    fn sparkline_ceiling_uses_vram_capacity_and_percent_limit() {
        let mut sample = Sample::default();
        let mut gpu = crate::gpu::Gpu::default();
        gpu.id = "gpu0".into();
        gpu.name = "Test GPU".into();
        gpu.dedicated_total = 8 * 1073741824;
        sample.hw.gpus.push(gpu);
        assert_eq!(
            metric_ceiling(
                &Metric {
                    kind: "cpu.usage".into(),
                    device: String::new(),
                },
                &sample,
            ),
            Some(100.)
        );
        assert_eq!(
            metric_ceiling(
                &Metric {
                    kind: "disk.active".into(),
                    device: "nvme0n1".into(),
                },
                &sample,
            ),
            Some(100.)
        );
        assert_eq!(
            metric_ceiling(
                &Metric {
                    kind: "gpu.vram".into(),
                    device: "gpu0".into(),
                },
                &sample,
            ),
            Some(8.)
        );
        assert_eq!(
            metric_ceiling(
                &Metric {
                    kind: "cpu.temperature".into(),
                    device: String::new(),
                },
                &sample,
            ),
            None
        );
    }

    #[test]
    fn curve_and_capsule_cell_sizes_accommodate_label_and_value() {
        let low = make_item("cpu.usage", "CPU", "5%");
        let high = make_item("cpu.usage", "CPU", "98%");
        let curve = TaskbarSettings {
            style: TaskStyle::Curve,
            ..Default::default()
        };
        let capsule = TaskbarSettings {
            style: TaskStyle::Capsule,
            ..Default::default()
        };
        let (cw_low, ch) = cell_size(&low, &curve, 13.);
        let (cw_high, _) = cell_size(&high, &curve, 13.);
        assert_eq!(cw_low, cw_high);
        assert!(cw_low >= 64.);
        assert_eq!(ch, 13. + 19.);

        let font = 13.0_f32;
        let label_plus_value: f32 = "CPU"
            .chars()
            .map(|c| estimated_char_width(c, font, false))
            .sum::<f32>()
            + "100%"
                .chars()
                .map(|c| estimated_char_width(c, font, false) * 1.03)
                .sum::<f32>();
        assert!(cw_low >= label_plus_value + 16.);

        let (cap_w, cap_h) = cell_size(&low, &capsule, 13.);
        // Full Capsule fixed chrome: px_2 (16) + dot (6) + gap_1 (4) + gap_2 (8) = 34px + margin.
        assert!(cap_w >= label_plus_value + 34.);
        assert_eq!(cap_h, 13. + 12.);
    }

    #[test]
    fn visible_bar_zero_count_does_not_double_add_ellipsis() {
        let items = vec![
            make_item("cpu.usage", "CPU", "50%"),
            make_item("memory.usage", "内存", "60%"),
        ];
        let s = TaskbarSettings::default();
        let (count, dim) = visible_bar(&items, &s, false, false, 13., 30.);
        assert_eq!(count, 0);
        assert_eq!(dim.0, 24.);
        let (vcount, vdim) = visible_bar(&items, &s, true, false, 13., 10.);
        assert_eq!(vcount, 0);
        assert_eq!(vdim.1, 24.);
    }

    #[test]
    fn short_panels_fall_back_and_report_height() {
        let large = TaskbarSettings {
            style: TaskStyle::Large,
            ..Default::default()
        };
        let (render, paired, fallback) = fit_style(&large, false, Some(28.));
        assert_eq!(render.style, TaskStyle::Label);
        assert!(!paired);
        assert_eq!(fallback, Some(28));
        assert_eq!(large.style, TaskStyle::Large);

        let (render, _, fallback) = fit_style(&large, false, Some(60.));
        assert_eq!(render.style, TaskStyle::Large);
        assert_eq!(fallback, None);

        let double = TaskbarSettings {
            style: TaskStyle::DoubleCurve,
            ..Default::default()
        };
        let (render, paired, fallback) = fit_style(&double, false, Some(40.));
        assert_eq!(render.style, TaskStyle::DoubleCurve);
        assert!(!paired);
        assert_eq!(fallback, None);
    }

    #[test]
    fn display_name_handles_unloaded_online_and_offline_screens() {
        let screens = vec![screen()];
        assert_eq!(display_name(None, ""), tr("primaryDisplay"));
        assert_eq!(display_name(None, "x11:DP-1"), "DP-1");
        assert_eq!(
            display_name(None, "12345678-1234-1234-1234-123456789abc"),
            tr("display")
        );

        assert_eq!(display_name(Some(&screens), ""), tr("primaryDisplay"));
        assert_eq!(display_name(Some(&screens), "test"), "Display 1");
        let offline_x11 = display_name(Some(&screens), "x11:HDMI-1");
        assert_eq!(offline_x11, format!("HDMI-1 ({})", tr("displayOffline")));
        assert_eq!(offline_x11.matches(tr("displayOffline")).count(), 1);
        let uuid = "12345678-1234-1234-1234-123456789abc";
        let resolved = display_name(Some(&screens), uuid);
        assert_eq!(resolved, tr("displayOffline"));
        assert!(!resolved.contains("12345678"));
    }

    #[test]
    fn hover_anchor_rect_unions_matching_hardware_group_and_bounds_check() {
        let items = vec![
            make_item("cpu.usage", "CPU", "12%"),
            make_item("cpu.temperature", "温度", "48 °C"),
            make_item("memory.usage", "内存", "45%"),
            make_item("memory.used", "用量", "14.2 GiB"),
        ];
        let s = TaskbarSettings::default();
        let cpu_target = HoverTarget {
            group: "cpu".into(),
            device: String::new(),
        };
        let mem_target = HoverTarget {
            group: "memory".into(),
            device: String::new(),
        };
        let cpu_rect = hover_anchor_rect(&items, 4, &s, false, false, 13., &cpu_target).unwrap();
        let mem_rect = hover_anchor_rect(&items, 4, &s, false, false, 13., &mem_target).unwrap();
        assert!(f32::from(mem_rect.origin.x) > f32::from(cpu_rect.origin.x));
        assert!(f32::from(cpu_rect.size.width) > cell_size(&items[0], &s, 13.).0);

        let paired_mem = hover_anchor_rect(&items, 4, &s, false, true, 13., &mem_target).unwrap();
        assert!(f32::from(paired_mem.size.height) > cell_size(&items[2], &s, 13.).1);

        let box_b = Bounds::new(point(px(100.), px(200.)), size(px(50.), px(30.)));
        assert!(point_in_padded_bounds((92., 195.), box_b, 10.));
        assert!(!point_in_padded_bounds((89., 195.), box_b, 10.));

        // Reverse bubble order: entering cell 1 of same hardware group before leaving cell 0
        // must keep bar_hovered true and must not schedule a close.
        let mut st = TaskbarHoverState::default();
        let seq0 = st.enter_cell(0);
        let seq1 = st.enter_cell(1);
        assert_ne!(seq0, seq1);
        assert!(!st.leave_cell(0));
        assert!(st.bar_hovered);
        assert_eq!(st.bar_cell, Some(1));
        assert!(st.leave_cell(1));
        assert!(!st.bar_hovered);
        assert_eq!(st.bar_cell, None);

        // Moving into popup suppresses bar leave close; leaving popup when bar not hovered closes.
        st.enter_cell(2);
        assert!(!st.set_popup_hovered(true));
        assert!(!st.leave_bar());
        assert!(st.set_popup_hovered(false));
    }

    #[test]
    fn panel_dark_classification_uses_hysteresis_and_32bpp_median() {
        assert!(classify_dark_with_hysteresis(51.0, None));
        assert!(!classify_dark_with_hysteresis(220.0, None));
        assert!(classify_dark_with_hysteresis(148.0, Some(true)));
        assert!(!classify_dark_with_hysteresis(153.0, Some(true)));
        assert!(!classify_dark_with_hysteresis(136.0, Some(false)));
        assert!(classify_dark_with_hysteresis(130.0, Some(false)));

        // BGRA (LSBFirst): 3 dark charcoal pixels + 1 bright outlier -> median stays dark.
        let lsb_dark = [
            51, 51, 51, 255, // charcoal
            51, 51, 51, 255, // charcoal
            51, 51, 51, 255, // charcoal
            255, 255, 255, 255, // outlier
        ];
        let lum = median_luminance_32bpp(&lsb_dark, false, true).unwrap();
        assert!((lum - 51.0).abs() < 0.1);

        // ARGB (MSBFirst) white pixel.
        let msb_light = [255, 240, 240, 240, 255, 240, 240, 240];
        let lum_msb = median_luminance_32bpp(&msb_light, true, true).unwrap();
        assert!((lum_msb - 240.0).abs() < 0.1);

        // Translucent dock pixels must be rejected when require_opaque=true so caller falls back to root.
        let translucent = [
            40, 40, 40, 120, // semi-transparent
            40, 40, 40, 120, // semi-transparent
            40, 40, 40, 120, // semi-transparent
        ];
        assert!(median_luminance_32bpp(&translucent, false, true).is_none());
        assert!(median_luminance_32bpp(&translucent, false, false).is_some());

        // 55% light opaque (premultiplied a=240, rgb=226) + 45% transparent a=0 shadow pixels must stay light.
        let mut mixed_light = Vec::new();
        for _ in 0..11 {
            mixed_light.extend_from_slice(&[226, 226, 226, 240]);
        }
        for _ in 0..9 {
            mixed_light.extend_from_slice(&[0, 0, 0, 0]);
        }
        let mixed_lum = median_luminance_32bpp(&mixed_light, false, true).unwrap();
        assert!(
            mixed_lum > 235.0,
            "expected light luminance, got {mixed_lum}"
        );

        // Sample rect clamping must never panic when drawable is narrower/shorter than sample rect.
        assert_eq!(
            clamp_sample_rect(24, 16, (-10, -5, 48, 4)),
            Some((0, 0, 24, 4))
        );
        assert_eq!(
            clamp_sample_rect(12, 10, (50, 50, 4, 48)),
            Some((8, 0, 4, 10))
        );
        assert_eq!(clamp_sample_rect(0, 44, (0, 0, 16, 4)), None);

        // Panel sample rects must strictly avoid Argus bar bounds so non-composited X11 never self-samples.
        let panel = PanelInfo {
            edge: Edge::Bottom,
            area: Bounds::new(point(px(0.), px(1036.)), size(px(1920.), px(44.))),
            tray_reserve: None,
            dark: None,
        };
        let bar = Bounds::new(point(px(1000.), px(1042.)), size(px(260.), px(32.)));
        let rects = panel_sample_rects(panel, Some(bar), 1.0);
        assert!(!rects.is_empty());
        for (x, _, w, _) in rects {
            assert!(x + i32::from(w) <= 998 || x >= 1262);
        }
    }

    #[test]
    fn wayland_panel_dark_heuristic_handles_gnome_and_kde_themes() {
        assert_eq!(detect_desktop_panel_dark_from("GNOME", "", ""), Some(true));
        assert_eq!(
            detect_desktop_panel_dark_from("ubuntu:GNOME", "", ""),
            Some(true)
        );
        assert_eq!(
            detect_desktop_panel_dark_from("KDE", "[Theme]\nname=WhiteSur-dark\n", ""),
            Some(true)
        );
        assert_eq!(
            detect_desktop_panel_dark_from("KDE", "[Theme]\nname=breeze-light\n", ""),
            Some(false)
        );
        assert_eq!(
            detect_desktop_panel_dark_from(
                "KDE",
                "[Theme]\nname=default\n",
                "[KDE]\nLookAndFeelPackage=org.kde.breezetwilight.desktop\n"
            ),
            Some(true)
        );
        assert_eq!(detect_desktop_panel_dark_from("XFCE", "", ""), None);
    }

    #[test]
    fn is_dark_prefers_detected_panel_over_window_appearance_in_auto_mode() {
        assert!(is_dark(
            TaskAppearance::Auto,
            Some(true),
            gpui::WindowAppearance::Light
        ));
        assert!(!is_dark(
            TaskAppearance::Auto,
            Some(false),
            gpui::WindowAppearance::Dark
        ));
        assert!(is_dark(
            TaskAppearance::Auto,
            None,
            gpui::WindowAppearance::Dark
        ));
        assert!(!is_dark(
            TaskAppearance::Auto,
            None,
            gpui::WindowAppearance::Light
        ));
        assert!(!is_dark(
            TaskAppearance::Light,
            Some(true),
            gpui::WindowAppearance::Dark
        ));
        assert!(is_dark(
            TaskAppearance::Dark,
            Some(false),
            gpui::WindowAppearance::Light
        ));
    }

    #[test]
    fn dark_panel_palette_keeps_mono_other_and_groups_high_contrast() {
        let mut s = TaskbarSettings::default();
        s.label_color = TaskColor::Color;
        s.value_color = TaskColor::Mono;
        assert_eq!(resolve_value_color(&s, "cpu", true), 0xf1f5f9);
        assert_eq!(resolve_value_color(&s, "cpu", false), INK);
        assert_eq!(resolve_label_color(&s, "cpu", true), DARK_COLORS[0]);
        assert_eq!(resolve_label_color(&s, "memory", true), DARK_COLORS[1]);
        assert_eq!(resolve_label_color(&s, "other", true), 0xf1f5f9);
        assert_eq!(resolve_label_color(&s, "other", false), INK);

        s.value_color = TaskColor::Custom;
        s.value_colors.insert("cpu".into(), 0xffaa00);
        assert_eq!(resolve_value_color(&s, "cpu", true), 0xffaa00);
        assert_eq!(resolve_value_color(&s, "memory", true), DARK_COLORS[1]);
    }

    #[test]
    fn stacked_rate_packs_into_full_two_row_column_and_narrows_width() {
        let cpu = make_item("cpu.usage", "CPU", "10%");
        let temp = make_item("cpu.temperature", "温度", "48 °C");
        let net = make_rate_item("network.rate", "网络", "↓", "22 KB/s", "↑", "228 KB/s");
        let double_curve = TaskbarSettings {
            style: TaskStyle::DoubleCurve,
            ..Default::default()
        };

        // Single-row vs stacked-two-row sizing for network.rate.
        let (single_w, single_h) = item_cell_size(&net, &double_curve, 12., false, false);
        let (stack_w, stack_h) = item_cell_size(&net, &double_curve, 12., true, false);
        assert!(stack_w < single_w * 0.65);
        assert_eq!(stack_h, single_h * 2. + 2.);

        // Column packing: [cpu, temp, net] -> Pair(cpu, temp) + Stacked(net), both columns same height.
        let items = vec![cpu.clone(), temp.clone(), net.clone()];
        let cols = pack_paired_columns(&items, &double_curve);
        assert_eq!(cols.len(), 2);
        assert!(matches!(
            cols[0],
            PairedColumn::Pair {
                bottom: Some(_),
                ..
            }
        ));
        assert!(matches!(cols[1], PairedColumn::Stacked { idx: 2, .. }));

        // Odd item before rate flushes its column instead of stretching alongside the stacked rate.
        let odd_items = vec![cpu.clone(), net.clone(), temp.clone()];
        let odd_cols = pack_paired_columns(&odd_items, &double_curve);
        assert_eq!(odd_cols.len(), 3);
        assert!(matches!(
            odd_cols[0],
            PairedColumn::Pair { bottom: None, .. }
        ));
        assert!(matches!(odd_cols[1], PairedColumn::Stacked { idx: 1, .. }));
        assert!(matches!(
            odd_cols[2],
            PairedColumn::Pair { bottom: None, .. }
        ));

        // Hover anchor for stacked rate covers full two-row height in paired mode.
        let net_target = HoverTarget {
            group: "network".into(),
            device: String::new(),
        };
        let rect =
            hover_anchor_rect(&items, 3, &double_curve, false, true, 12., &net_target).unwrap();
        assert_eq!(f32::from(rect.size.height), stack_h);
        assert_eq!(f32::from(rect.size.width), stack_w);

        // Large style also stacks rates cleanly into the exact Large cell height.
        let large = TaskbarSettings {
            style: TaskStyle::Large,
            ..Default::default()
        };
        let (_, cpu_large_h) = item_cell_size(&cpu, &large, 13., false, false);
        let (net_large_w, net_large_h) = item_cell_size(&net, &large, 13., false, false);
        assert_eq!(net_large_h, cpu_large_h);
        assert!(net_large_w < single_w);
    }

    #[test]
    fn short_metric_labels_map_all_groups_and_shrink_capsule_width() {
        let mut sample = Sample::default();
        let mut g0 = crate::gpu::Gpu::default();
        g0.id = "gpu0".into();
        let mut g1 = crate::gpu::Gpu::default();
        g1.id = "gpu1".into();
        sample.hw.gpus.push(g0);
        sample.hw.gpus.push(g1);

        let m = |kind: &str, dev: &str| Metric {
            kind: kind.into(),
            device: dev.into(),
        };
        let ordered = vec![
            m("cpu.usage", ""),
            m("cpu.temperature", ""),
            m("memory.usage", ""),
            m("memory.used", ""),
            m("gpu.usage", "gpu0"),
            m("gpu.usage", "gpu1"),
            m("gpu.vram", "gpu0"),
            m("disk.active", "nvme0n1"),
            m("network.rate", ""),
            m("other.uptime", ""),
        ];
        assert_eq!(short_metric_label(&ordered[0], &ordered, &sample), "C");
        assert_eq!(short_metric_label(&ordered[1], &ordered, &sample), "T");
        assert_eq!(short_metric_label(&ordered[2], &ordered, &sample), "R");
        assert_eq!(short_metric_label(&ordered[3], &ordered, &sample), "M");
        assert_eq!(short_metric_label(&ordered[4], &ordered, &sample), "G0");
        assert_eq!(short_metric_label(&ordered[5], &ordered, &sample), "G1");
        assert_eq!(short_metric_label(&ordered[6], &ordered, &sample), "V");
        assert_eq!(short_metric_label(&ordered[7], &ordered, &sample), "D");
        assert_eq!(short_metric_label(&ordered[8], &ordered, &sample), "");
        assert_eq!(short_metric_label(&ordered[9], &ordered, &sample), "U");

        // When only memory.used is selected (no memory.usage), it uses "R".
        let mem_only = vec![m("memory.used", "")];
        assert_eq!(short_metric_label(&mem_only[0], &mem_only, &sample), "R");

        let full_capsule = TaskbarSettings {
            style: TaskStyle::Capsule,
            short_labels: false,
            ..Default::default()
        };
        let short_capsule = TaskbarSettings {
            style: TaskStyle::Capsule,
            short_labels: true,
            ..Default::default()
        };
        let full_cpu = make_item("cpu.usage", "CPU 利用率", "3%");
        let short_cpu = make_item("cpu.usage", "C", "100%");
        let short_w = item_cell_size(&short_cpu, &short_capsule, 13., false, false).0;
        let full_w = item_cell_size(&full_cpu, &full_capsule, 13., false, false).0;
        assert!(short_w < full_w);
        // Short-label Capsule reserves 26px fixed chrome (px_2 + gap_2 + border_1) + breathing room.
        let min_short_text_w = estimated_char_width('C', 13., false) * 1.08
            + "100%"
                .chars()
                .map(|c| estimated_char_width(c, 13., false) * 1.03)
                .sum::<f32>();
        assert!(short_w >= min_short_text_w + 26.);

        // Curve and Capsule split bidirectional rates into two compact independent cells
        // sharing the same HoverTarget with dedicated RX/TX histories.
        let short_net = make_rate_item("network.rate", "", "↓", "22 KB/s", "↑", "228 KB/s");
        let split_capsule = expand_display_items(
            std::slice::from_ref(&short_net),
            &short_capsule,
            false,
            false,
        );
        assert_eq!(split_capsule.len(), 2);
        assert_eq!(split_capsule[0].name, "↓");
        assert_eq!(split_capsule[0].text, "22 KB/s");
        assert_eq!(split_capsule[0].history, vec![10., 20.]);
        assert!(split_capsule[0].split_rate);
        assert_eq!(split_capsule[1].name, "↑");
        assert_eq!(split_capsule[1].text, "228 KB/s");
        assert_eq!(split_capsule[1].history, vec![5., 15.]);
        let rx_cap_w = item_cell_size(&split_capsule[0], &short_capsule, 12., false, false).0;
        let rx_min_w = estimated_char_width('↓', 12., false) * 1.08
            + "999 KB/s"
                .chars()
                .map(|c| estimated_char_width(c, 12., false) * 1.03)
                .sum::<f32>();
        assert!(rx_cap_w >= rx_min_w + 26.);
        assert!(
            rx_cap_w < 104.,
            "split capsule cell should stay compact: {rx_cap_w}"
        );

        let curve = TaskbarSettings {
            style: TaskStyle::Curve,
            short_labels: true,
            ..Default::default()
        };
        let split_curve =
            expand_display_items(std::slice::from_ref(&short_net), &curve, false, false);
        assert_eq!(split_curve.len(), 2);
        assert_eq!(split_curve[0].history, vec![10., 20.]);
        assert_eq!(split_curve[1].history, vec![5., 15.]);
        let net_target = HoverTarget {
            group: "network".into(),
            device: String::new(),
        };
        let union_rect =
            hover_anchor_rect(&split_curve, 2, &curve, false, false, 12., &net_target).unwrap();
        let single_curve_w = item_cell_size(&split_curve[0], &curve, 12., false, false).0;
        assert!(
            (f32::from(union_rect.size.width) - (single_curve_w * 2. + 2.)).abs() < 0.5,
            "hover anchor must span both split RX and TX cells"
        );

        // Overflow truncation keeps split RX/TX pairs intact instead of leaving only RX visible.
        let cpu_and_net = vec![
            short_cpu.clone(),
            split_curve[0].clone(),
            split_curve[1].clone(),
        ];
        let limit_between_pair = bar_size(&cpu_and_net[..2], &curve, false, false, 12.).0 + 26.;
        let (kept, _) = visible_bar(&cpu_and_net, &curve, false, false, 12., limit_between_pair);
        assert_eq!(kept, 1, "should not split RX/TX pair across ellipsis");

        // Label paired & Large stacked stay compact while preserving horizontal clearance
        // (including monospace fonts).
        let label_paired = TaskbarSettings {
            style: TaskStyle::Label,
            short_labels: true,
            ..Default::default()
        };
        let label_stack_w = item_cell_size(&short_net, &label_paired, 12., true, false).0;
        assert!(label_stack_w >= rx_min_w + 14.);
        assert!(
            label_stack_w < 88.,
            "paired label stacked rate should stay compact: {label_stack_w}"
        );
        let mono_label = TaskbarSettings {
            font_family: "DejaVu Sans Mono".into(),
            ..label_paired.clone()
        };
        let mono_stack_w = item_cell_size(&short_net, &mono_label, 12., true, false).0;
        assert!(mono_stack_w > label_stack_w);
        let large_short = TaskbarSettings {
            style: TaskStyle::Large,
            short_labels: true,
            ..Default::default()
        };
        let large_stack_w = item_cell_size(&short_net, &large_short, 12., false, false).0;
        assert!(large_stack_w >= rx_min_w + 14.);
        assert!(
            large_stack_w < 92.,
            "large stacked rate should stay compact: {large_stack_w}"
        );

        // Vertical stacked Capsule with short_labels reserves >= vertical stacked chrome (22px).
        let v_short_w = item_cell_size(&short_net, &short_capsule, 13., false, true).0;
        let v_full_w = item_cell_size(&short_net, &full_capsule, 13., false, true).0;
        assert!(v_short_w >= v_full_w);

        // Multi-device disk.rate & network.rate remain distinguishable in short_labels mode.
        sample.hw.disks.insert("nvme0n1".into(), Default::default());
        sample.hw.disks.insert("sda".into(), Default::default());
        let mut n0 = crate::network::Adapter::default();
        n0.name = "eth0".into();
        let mut n1 = crate::network::Adapter::default();
        n1.name = "wlan0".into();
        sample.hw.nics.push(n0);
        sample.hw.nics.push(n1);
        let multi_rates = vec![
            m("disk.rate", "nvme0n1"),
            m("disk.rate", "sda"),
            m("network.rate", ""),
            m("network.rate", "eth0"),
            m("network.rate", "wlan0"),
        ];
        assert_eq!(
            short_metric_label(&multi_rates[0], &multi_rates, &sample),
            "D0"
        );
        assert_eq!(
            short_metric_label(&multi_rates[1], &multi_rates, &sample),
            "D1"
        );
        assert_eq!(
            short_metric_label(&multi_rates[2], &multi_rates, &sample),
            ""
        );
        assert_eq!(
            short_metric_label(&multi_rates[3], &multi_rates, &sample),
            "N0"
        );
        assert_eq!(
            short_metric_label(&multi_rates[4], &multi_rates, &sample),
            "N1"
        );

        // rate_direction_histories_from must NOT fall through to aggregate all NICs/disks for a missing device.
        let mut nics_hist = BTreeMap::new();
        nics_hist.insert(
            "eth0".into(),
            (
                1,
                vec![
                    crate::network::Point {
                        rx: Some(100.),
                        tx: Some(10.),
                    },
                    crate::network::Point {
                        rx: Some(200.),
                        tx: Some(20.),
                    },
                ],
            ),
        );
        nics_hist.insert(
            "wlan0".into(),
            (
                2,
                vec![crate::network::Point {
                    rx: Some(50.),
                    tx: Some(5.),
                }],
            ),
        );
        let disks_hist = BTreeMap::new();
        let (miss_a, miss_b) =
            rate_direction_histories_from(&nics_hist, &disks_hist, &m("network.rate", "usb0"), &[]);
        assert!(miss_a.is_empty() && miss_b.is_empty());

        let (agg_rx, agg_tx) =
            rate_direction_histories_from(&nics_hist, &disks_hist, &m("network.rate", ""), &[]);
        assert_eq!(agg_rx, vec![100., 250.]);
        assert_eq!(agg_tx, vec![10., 25.]);
    }

    #[test]
    fn threshold_alert_colors_split_rates_and_battery_support() {
        use crate::thresholds::Severity;

        assert_eq!(alert_color(Severity::Normal, false), None);
        assert_eq!(alert_color(Severity::Normal, true), None);
        assert_eq!(alert_color(Severity::High, false), Some(0xd97706));
        assert_eq!(alert_color(Severity::High, true), Some(0xfbbf24));
        assert_eq!(alert_color(Severity::Critical, false), Some(0xdc2626));
        assert_eq!(alert_color(Severity::Critical, true), Some(0xf87171));

        let mut net = make_rate_item("network.rate", "", "↓", "22 KB/s", "↑", "228 KB/s");
        net.severity = Severity::Critical;
        if let Some(rp) = &mut net.rate_pair {
            rp.top_severity = Severity::High;
            rp.bottom_severity = Severity::Critical;
        }
        let capsule = TaskbarSettings {
            style: TaskStyle::Capsule,
            short_labels: true,
            ..Default::default()
        };
        let split = expand_display_items(std::slice::from_ref(&net), &capsule, false, false);
        assert_eq!(split.len(), 2);
        assert_eq!(split[0].severity, Severity::High);
        assert_eq!(split[1].severity, Severity::Critical);

        let battery_metric = Metric {
            kind: "battery.charge".into(),
            device: String::new(),
        };
        let sample = Sample::default();
        assert_eq!(
            short_metric_label(
                &battery_metric,
                std::slice::from_ref(&battery_metric),
                &sample
            ),
            "B"
        );
        assert_eq!(metric_ceiling(&battery_metric, &sample), Some(100.));
        assert_eq!(default_group_color("battery"), 0x7ba415);
        assert_eq!(adaptive_group_color("battery", false), 0x7ba415);
        assert_eq!(adaptive_group_color("battery", true), 0xa3e635);
    }

    #[test]
    fn parse_blur_and_shape_bboxes_handle_rounded_regions_and_hidpi() {
        // Multi-rect rounded floating panel at scale 1.0 inside 2560x60 dock window.
        let blur_vals = [
            12, 8, 2536, 2, // top rounded cap
            8, 10, 2544, 40, // body
            12, 50, 2536, 2, // bottom rounded cap
        ];
        assert_eq!(
            parse_blur_behind_bbox(&blur_vals, 2560, 60, 1.0),
            Some((8., 8., 2552., 52.))
        );
        // HiDPI 2.0x scales physical pixels down to logical coordinates.
        assert_eq!(
            parse_blur_behind_bbox(&[16, 16, 5088, 88], 5120, 120, 2.0),
            Some((8., 8., 2552., 52.))
        );
        // Empty property (KWin full-window blur) or malformed length must return None.
        assert_eq!(parse_blur_behind_bbox(&[], 2560, 60, 1.0), None);
        assert_eq!(parse_blur_behind_bbox(&[0, 16, 2560], 2560, 60, 1.0), None);

        let shape_rects = [Rectangle {
            x: 0,
            y: 8,
            width: 2560,
            height: 52,
        }];
        assert_eq!(
            parse_shape_bounding_bbox(&shape_rects, 2560, 60, 1.0),
            Some((0., 8., 2560., 60.))
        );
        // Clamps negative or overflowing coordinates to window dimensions.
        let clamped_rects = [Rectangle {
            x: -4,
            y: 16,
            width: 5200,
            height: 120,
        }];
        assert_eq!(
            parse_shape_bounding_bbox(&clamped_rects, 5120, 120, 2.0),
            Some((0., 8., 2560., 60.))
        );
    }

    #[test]
    fn derive_panel_strip_with_hints_tracks_kde_blur_and_shape_masks_across_all_edges() {
        let scr_area = Bounds::new(point(px(0.), px(0.)), size(px(2560.), px(1440.)));

        // Bottom floating panel: blur region moves from y=16..60 (docked) to y=8..52 (floating),
        // even when floating_fallback is false (e.g. Show Desktop with viewable maximized windows).
        let (docked, resolved) = derive_panel_strip_with_hints(
            scr_area,
            (2560., 1440.),
            (0., 1380., 2560., 60.),
            Some([0., 0., 0., 44.]),
            false,
            DockVisualHints {
                blur_bbox: Some((0., 16., 2560., 60.)),
                shape_bbox: Some((0., 16., 2560., 60.)),
                configured_thickness: Some(44.),
            },
        )
        .unwrap();
        assert!(resolved);
        assert_eq!(f32::from(docked.area.origin.x), 0.);
        assert_eq!(f32::from(docked.area.size.width), 2560.);
        assert_eq!(f32::from(docked.area.origin.y), 1396.);
        assert_eq!(f32::from(docked.area.size.height), 44.);

        let (floating, resolved) = derive_panel_strip_with_hints(
            scr_area,
            (2560., 1440.),
            (0., 1380., 2560., 60.),
            Some([0., 0., 0., 44.]),
            false,
            DockVisualHints {
                blur_bbox: Some((8., 8., 2552., 52.)),
                shape_bbox: Some((0., 8., 2560., 60.)),
                configured_thickness: Some(44.),
            },
        )
        .unwrap();
        assert!(resolved);
        // Horizontal span stays aligned with the dock window so tray icons do not jump.
        assert_eq!(f32::from(floating.area.origin.x), 0.);
        assert_eq!(f32::from(floating.area.size.width), 2560.);
        assert_eq!(f32::from(floating.area.origin.y), 1388.);
        assert_eq!(f32::from(floating.area.size.height), 44.);

        // Custom theme with 1px blur border inset preserves exact 44px strut thickness.
        let (inset_blur, resolved) = derive_panel_strip_with_hints(
            scr_area,
            (2560., 1440.),
            (0., 1380., 2560., 60.),
            Some([0., 0., 0., 44.]),
            false,
            DockVisualHints {
                blur_bbox: Some((9., 9., 2551., 51.)),
                shape_bbox: None,
                configured_thickness: Some(44.),
            },
        )
        .unwrap();
        assert!(resolved);
        assert_eq!(f32::from(inset_blur.area.origin.y), 1388.);
        assert_eq!(f32::from(inset_blur.area.size.height), 44.);

        // Blur disabled: composited Fitts'-law ShapeBounding (y=8..60) + strut 44 -> y=1388..1432.
        let (shape_bottom, resolved) = derive_panel_strip_with_hints(
            scr_area,
            (2560., 1440.),
            (0., 1380., 2560., 60.),
            Some([0., 0., 0., 44.]),
            false,
            DockVisualHints {
                blur_bbox: None,
                shape_bbox: Some((0., 8., 2560., 60.)),
                configured_thickness: Some(44.),
            },
        )
        .unwrap();
        assert!(resolved);
        assert_eq!(f32::from(shape_bottom.area.origin.y), 1388.);
        assert_eq!(f32::from(shape_bottom.area.size.height), 44.);

        // DodgeWindows / AutoHide (no struts): ShapeBounding + configured_thickness -> y=1388..1432.
        let (dodge_bottom, resolved) = derive_panel_strip_with_hints(
            scr_area,
            (2560., 1440.),
            (0., 1380., 2560., 60.),
            Some([0., 0., 0., 0.]),
            false,
            DockVisualHints {
                blur_bbox: None,
                shape_bbox: Some((0., 8., 2560., 60.)),
                configured_thickness: Some(44.),
            },
        )
        .unwrap();
        assert!(resolved);
        assert_eq!(f32::from(dodge_bottom.area.origin.y), 1388.);
        assert_eq!(f32::from(dodge_bottom.area.size.height), 44.);

        // Top, Left, Right floating panels via ShapeBounding (blur disabled).
        let (top_float, resolved) = derive_panel_strip_with_hints(
            scr_area,
            (2560., 1440.),
            (0., 0., 2560., 60.),
            Some([0., 0., 44., 0.]),
            false,
            DockVisualHints {
                blur_bbox: None,
                shape_bbox: Some((0., 0., 2560., 52.)),
                configured_thickness: Some(44.),
            },
        )
        .unwrap();
        assert!(resolved);
        assert_eq!(f32::from(top_float.area.origin.y), 8.);
        assert_eq!(f32::from(top_float.area.size.height), 44.);

        let (left_float, resolved) = derive_panel_strip_with_hints(
            scr_area,
            (2560., 1440.),
            (0., 0., 60., 1440.),
            Some([44., 0., 0., 0.]),
            false,
            DockVisualHints {
                blur_bbox: None,
                shape_bbox: Some((0., 0., 52., 1440.)),
                configured_thickness: Some(44.),
            },
        )
        .unwrap();
        assert!(resolved);
        assert_eq!(f32::from(left_float.area.origin.x), 8.);
        assert_eq!(f32::from(left_float.area.size.width), 44.);

        let (right_float, resolved) = derive_panel_strip_with_hints(
            scr_area,
            (2560., 1440.),
            (2500., 0., 60., 1440.),
            Some([0., 44., 0., 0.]),
            false,
            DockVisualHints {
                blur_bbox: None,
                shape_bbox: Some((8., 0., 60., 1440.)),
                configured_thickness: Some(44.),
            },
        )
        .unwrap();
        assert!(resolved);
        assert_eq!(f32::from(right_float.area.origin.x), 2508.);
        assert_eq!(f32::from(right_float.area.size.width), 44.);

        // Unshaped full-window dock with smaller strut must NOT mis-resolve via shape/blur.
        let (unshaped, resolved) = derive_panel_strip_with_hints(
            scr_area,
            (2560., 1440.),
            (0., 1380., 2560., 60.),
            Some([0., 0., 0., 44.]),
            false,
            DockVisualHints {
                blur_bbox: Some((0., 0., 2560., 60.)),
                shape_bbox: Some((0., 0., 2560., 60.)),
                configured_thickness: None,
            },
        )
        .unwrap();
        assert!(!resolved);
        assert_eq!(f32::from(unshaped.area.origin.y), 1396.);
        assert_eq!(f32::from(unshaped.area.size.height), 44.);
    }
}
