use super::*;
use crate::desktop::theme::Palette;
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

const COLORS: [u32; 5] = Palette::light().colors;
const INK: u32 = Palette::light().ink;

#[derive(Clone)]
struct Item {
    metric: Metric,
    name: String,
    reading: Option<c::Reading>,
    history: Vec<f64>,
    color: u32,
    severity: crate::thresholds::Severity,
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
        if let Some(opacity) = atom(b"_NET_WM_WINDOW_OPACITY") {
            let value = ((u32::MAX as u64 * settings.opacity as u64) / 100) as u32;
            let _ = conn.change_property32(
                PropMode::REPLACE,
                id,
                opacity,
                AtomEnum::CARDINAL,
                &[value],
            );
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
        Some(Self {
            conn,
            window: id,
            root,
        })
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
    layout_signature: String,
    monitor: gpui::WeakEntity<Monitor>,
    tray: crate::tray::TrayHandle,
    native: Option<NativeX11>,
    menu: bool,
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
            let default = match metric.group() {
                "cpu" => COLORS[0],
                "memory" => COLORS[1],
                "gpu" => COLORS[4],
                "disk" => COLORS[2],
                "network" => COLORS[3],
                "battery" => 0x7ba415,
                _ => INK,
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
                history: m
                    .component_history
                    .iter()
                    .filter_map(|s| s.get(metric).copied())
                    .collect(),
            }
        })
        .collect()
}

fn text_width(text: &str) -> f32 {
    text.chars()
        .map(|c| if c.is_ascii() { 9.5 } else { 15. })
        .sum()
}

fn bar_width(item: &Item, style: Style) -> f32 {
    let value = item.reading.as_ref().map_or("—", |r| r.text.as_str());
    let graphic = match style {
        Style::List => 8.,
        Style::Curve => 76.,
        Style::Gauge => 44.,
    };
    (text_width(&item.name).max(text_width(value)) + graphic + 36.).clamp(120., 920.)
}

fn dimensions(settings: &Settings, items: &[Item]) -> (f32, f32) {
    let count = items.len();
    if count == 0 {
        return (260., 110.);
    }
    match (settings.layout, settings.style) {
        (Layout::Bar, style) => {
            let widths: Vec<_> = items.iter().map(|item| bar_width(item, style)).collect();
            let width = (widths.iter().sum::<f32>() + 5. * count.saturating_sub(1) as f32 + 16.)
                .clamp(260., 960.);
            let mut rows = 1;
            let mut used = 0.;
            for w in widths {
                if used > 0. && used + 5. + w > width - 16. {
                    rows += 1;
                    used = 0.;
                }
                used += if used > 0. { 5. + w } else { w };
            }
            (width, rows as f32 * 77. + (rows - 1) as f32 * 5. + 16.)
        }
        (Layout::Panel, Style::Gauge) => (420., ((count + 1) / 2) as f32 * 82. + 16.),
        (Layout::Panel, Style::Curve) => (390., count as f32 * 68. + 16.),
        (Layout::Panel, Style::List) => (350., count as f32 * 49. + 16.),
    }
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
    let (width, height) = dimensions(settings, data);
    let width = width
        .min(1000.)
        .min(area.map_or(1000., |a| (f32::from(a.size.width) - 32.).max(1.)));
    let height = height
        .clamp(65., 800.)
        .min(area.map_or(800., |a| f32::from(a.size.height).max(1.)));
    size(px(width), px(height))
}

fn layout_signature(settings: &Settings, data: &[Item]) -> String {
    serde_json::to_string(&(
        settings.layout,
        settings.style,
        data.iter()
            .map(|i| (&i.metric, &i.name))
            .collect::<Vec<_>>(),
    ))
    .unwrap_or_default()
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

impl Monitor {
    pub(in crate::desktop) fn update_overlay(&mut self, cx: &mut Context<Self>) {
        if !self.component_settings.desktop {
            self.overlay_generation = self.overlay_generation.wrapping_add(1);
            self.overlay_position_pending = true;
            self.overlay_area = None;
            if let Some(handle) = self.overlay.take() {
                let _ = handle.update(cx, |_, w, _| w.remove_window());
            }
            self.overlay_signature.clear();
            return;
        }
        let data = items(self);
        let s = &self.component_settings;
        let signature =
            serde_json::to_string(&(s.topmost, s.click_through, s.opacity)).unwrap_or_default();
        let layout = layout_signature(s, &data);
        if self.overlay_signature == signature {
            if let Some(handle) = self.overlay {
                let settings = s.clone();
                let area = self.overlay_area.map(|(_, area)| area);
                let size = window_size(s, &data, area);
                let adjusted = handle.update(cx, |overlay, window, cx| {
                    let mut adjusted = None;
                    if overlay.layout_signature != layout {
                        overlay.layout_signature = layout;
                        overlay.native_moving = false;
                        let scale = window.scale_factor();
                        let position = overlay
                            .native
                            .as_ref()
                            .and_then(|n| n.position(scale))
                            .unwrap_or(overlay.settings.position);
                        if let Some(area) = area {
                            let fitted = fit_position(position, area, size);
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
        let size = window_size(
            &self.component_settings,
            &data,
            self.overlay_area.map(|(_, area)| area),
        );
        if let Some((_, area)) = self.overlay_area {
            if self.overlay_position_pending {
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
                    if !this.native_moving {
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
                    layout_signature: layout,
                    monitor,
                    tray,
                    native,
                    menu: false,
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

pub(super) fn sparkline(values: &[f64], color: u32, fraction: Option<f64>) -> gpui::Div {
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
    let limit = if fraction.is_some() {
        100.
    } else {
        values.iter().copied().fold(1., f64::max)
    };
    div().size(px(48.)).flex_shrink_0().child(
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
                        bounds.origin.x + px(2. + x * (width - 4.)),
                        bounds.origin.y + px(2. + y * (height - 4.)),
                    )
                };
                let mut grid = gpui::PathBuilder::stroke(px(1.));
                for i in 0..=3 {
                    let y = i as f32 / 3.;
                    grid.move_to(at(0., y));
                    grid.line_to(at(1., y));
                }
                if let Ok(path) = grid.build() {
                    window.paint_path(path, rgb(0xd5d9de));
                }
                if values.is_empty() {
                    return;
                }
                let mut line = gpui::PathBuilder::stroke(px(1.6));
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
                if let Ok(path) = area.build() {
                    window.paint_path(path, gpui::rgba(color << 8 | 0x20));
                }
                if let Ok(path) = line.build() {
                    window.paint_path(path, rgb(color));
                }
            },
        )
        .size_full(),
    )
}

pub(super) fn gauge(fraction: f64, color: u32) -> gpui::Div {
    gauge_with_track(fraction, color, 0xd5d9de)
}

pub(super) fn gauge_with_track(fraction: f64, color: u32, track: u32) -> gpui::Div {
    let fraction = if fraction.is_finite() {
        fraction.clamp(0., 1.)
    } else {
        0.
    };
    div().size(px(44.)).flex_shrink_0().child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let width = f32::from(bounds.size.width);
                let height = f32::from(bounds.size.height);
                let radius = width.min(height) / 2. - 4.;
                if radius <= 0. {
                    return;
                }
                let center = point(
                    bounds.origin.x + px(width / 2.),
                    bounds.origin.y + px(height / 2.),
                );
                for (amount, tint) in [(1., track), (fraction, color)] {
                    if amount <= 0. {
                        continue;
                    }
                    let mut path = gpui::PathBuilder::stroke(px(5.));
                    let segments = (64. * amount).ceil().max(1.) as usize;
                    for i in 0..=segments {
                        let angle = -std::f64::consts::FRAC_PI_2
                            + std::f64::consts::TAU * amount * i as f64 / segments as f64;
                        let p = point(
                            center.x + px(radius * angle.cos() as f32),
                            center.y + px(radius * angle.sin() as f32),
                        );
                        if i == 0 {
                            path.move_to(p);
                        } else {
                            path.line_to(p);
                        }
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, rgb(tint));
                    }
                }
            },
        )
        .size_full(),
    )
}

fn gauge_fraction(item: &Item) -> f64 {
    let Some(reading) = &item.reading else {
        return 0.;
    };
    if let Some(fraction) = reading.fraction {
        return fraction.clamp(0., 1.);
    }
    let limit = if item.metric.kind.ends_with("temperature") {
        100.
    } else {
        item.history
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold(reading.value.max(1.), f64::max)
    };
    (reading.value / limit).clamp(0., 1.)
}

fn alert_color(severity: crate::thresholds::Severity) -> Option<u32> {
    match severity {
        crate::thresholds::Severity::High => Some(0xd97706),
        crate::thresholds::Severity::Critical => Some(0xdc2626),
        crate::thresholds::Severity::Normal => None,
    }
}

impl Overlay {
    fn drag_move(&mut self, event: &MouseMoveEvent, window: &mut Window) {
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

    fn finish_drag(&mut self, cx: &mut Context<Self>) {
        self.drag = None;
        self.last_drag_pointer = None;
        if let Some(pos) = self.drag_position.take() {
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
        if let Some(monitor) = self.monitor.upgrade() {
            cx.defer(move |cx| {
                monitor.update(cx, |m, cx| {
                    if m.overlay_generation == generation {
                        m.overlay_position_pending = false;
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

    fn item(&self, item: &Item, index: usize) -> gpui::Stateful<gpui::Div> {
        let text = item
            .reading
            .as_ref()
            .map_or("—", |r| r.text.as_str())
            .to_owned();
        let fraction = item.reading.as_ref().and_then(|r| r.fraction);
        let alert = alert_color(item.severity);
        let graphic_color = alert.unwrap_or(item.color);
        let value_color = alert.unwrap_or(if self.settings.custom_colors {
            item.color
        } else {
            INK
        });
        let value = || {
            div()
                .whitespace_nowrap()
                .flex_shrink_0()
                .text_size(px(16.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(value_color))
                .child(text.clone())
        };
        let label = || div().min_w_0().truncate().child(item.name.clone());
        let mut card = horizontal()
            .id(("overlay-item", index))
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .flex_shrink_0()
            .rounded_md()
            .when(self.settings.grouping == Grouping::Card, |d| {
                d.bg(rgb(0xf7f8fa))
            })
            .when(self.settings.grouping == Grouping::Stripe, |d| {
                d.border_l_2().border_color(rgb(graphic_color))
            })
            .when(self.settings.grouping == Grouping::Divider, |d| {
                d.border_b_1().border_color(rgb(0xd5d9de))
            });
        if self.settings.layout == Layout::Bar {
            card = card.w(px(bar_width(item, self.settings.style))).h(px(72.));
            card = match self.settings.style {
                Style::Gauge => card.child(
                    gauge(gauge_fraction(item), graphic_color)
                        .w(px(36.))
                        .h(px(36.)),
                ),
                Style::Curve => card.child(
                    sparkline(&item.history, graphic_color, fraction)
                        .w(px(64.))
                        .h(px(38.)),
                ),
                Style::List => card.when_some(fraction, |d, f| {
                    d.child(
                        div()
                            .w(px(5.))
                            .h(px(36.))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(rgb(0xd5d9de))
                            .flex()
                            .flex_col()
                            .justify_end()
                            .child(
                                div()
                                    .w_full()
                                    .h(px(36. * f.clamp(0., 1.) as f32))
                                    .rounded_full()
                                    .bg(rgb(graphic_color)),
                            ),
                    )
                }),
            };
            return card.child(
                column()
                    .min_w_0()
                    .flex_1()
                    .gap_1()
                    .child(label())
                    .child(value()),
            );
        }
        if self.settings.style == Style::Gauge {
            return card
                .w(px(196.))
                .h(px(77.))
                .child(gauge(gauge_fraction(item), graphic_color))
                .child(
                    column()
                        .min_w_0()
                        .flex_1()
                        .gap_1()
                        .child(label())
                        .child(value()),
                );
        }
        card = card
            .child(label())
            .child(div().flex_1().min_w_0())
            .child(value())
            .when(
                self.settings.style == Style::List && fraction.is_some(),
                |d| {
                    d.child(
                        horizontal()
                            .w(px(60.))
                            .h(px(5.))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(rgb(0xd5d9de))
                            .child(div().h_full().rounded_full().bg(rgb(graphic_color)).w(
                                gpui::relative(fraction.unwrap_or_default().clamp(0., 1.) as f32),
                            )),
                    )
                },
            )
            .when(self.settings.style == Style::Curve, |d| {
                d.child(
                    sparkline(&item.history, graphic_color, fraction)
                        .w(px(100.))
                        .h(px(45.)),
                )
            });
        card.h(px(if self.settings.style == Style::Curve {
            64.
        } else {
            45.
        }))
    }
}

impl Render for Overlay {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = column()
            .id("desktop-monitor")
            .size_full()
            .overflow_y_scroll()
            .p(px(8.))
            .gap(px(5.))
            .text_size(px(13.))
            .text_color(rgb(INK))
            .rounded_lg()
            .bg(rgb(0xe5e7eb))
            .when(self.native.is_none(), |d| {
                d.opacity(self.settings.opacity as f32 / 100.)
            })
            .when(self.menu, |d| d.flex_row().items_center())
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.menu = !this.menu;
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
                            let _ = moving.update(cx, |this, _| this.drag_move(e, window));
                        }
                    });
                    let finishing = view.clone();
                    window.on_mouse_event(move |e: &gpui::MouseUpEvent, phase, _, cx| {
                        if phase == gpui::DispatchPhase::Capture && e.button == MouseButton::Left {
                            let _ = finishing.update(cx, |this, cx| this.finish_drag(cx));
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
            for (i, key) in ["open", "edit", "hide"].into_iter().enumerate() {
                root = root.child(
                    div()
                        .id(("overlay-menu", i))
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .bg(rgb(0xffffff))
                        .cursor_pointer()
                        .child(tr(key))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.menu = false;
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
            return root;
        }
        if self.items.is_empty() {
            return root.child(tr("readings"));
        }
        match self.settings.layout {
            Layout::Panel if self.settings.style == Style::Gauge => {
                root = root.child(
                    div().flex().flex_wrap().gap(px(5.)).children(
                        self.items
                            .iter()
                            .enumerate()
                            .map(|(i, item)| self.item(item, i)),
                    ),
                );
            }
            Layout::Panel => {
                root = root.children(
                    self.items
                        .iter()
                        .enumerate()
                        .map(|(i, item)| self.item(item, i)),
                );
            }
            Layout::Bar => {
                root = root.child(
                    div().flex().flex_wrap().gap(px(5.)).children(
                        self.items
                            .iter()
                            .enumerate()
                            .map(|(i, item)| self.item(item, i)),
                    ),
                );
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
        assert_eq!(right_center(screen, 420., 360.), [4044, 640]);
        assert_eq!(right_center(screen, 960., 90.), [3504, 775]);

        let local = Bounds::new(point(px(0.), px(0.)), size(px(2560.), px(1440.)));
        assert_eq!(right_center(local, 420., 360.), [2124, 540]);
        assert_eq!(right_center(local, 3000., 1600.), [0, 0]);
    }

    #[test]
    fn changing_readings_keeps_position_unless_the_window_would_leave_the_screen() {
        let area = Bounds::new(point(px(0.), px(0.)), size(px(1920.), px(1080.)));
        assert_eq!(
            fit_position([700, 200], area, size(px(420.), px(500.))),
            [700, 200]
        );
        assert_eq!(
            fit_position([1500, 900], area, size(px(500.), px(300.))),
            [1404, 780]
        );
        assert_eq!(
            fit_position([2100, 100], area, size(px(500.), px(300.))),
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
        Item {
            metric: Metric {
                kind: kind.into(),
                device: String::new(),
            },
            name: name.into(),
            reading: Some(c::Reading {
                value,
                text: format!("{value:.0} KB/s"),
                fraction,
                rates: None,
            }),
            history: vec![10., 40.],
            color: 0x0088aa,
            severity: crate::thresholds::Severity::Normal,
        }
    }

    #[test]
    fn alert_color_and_battery_group_name() {
        use crate::thresholds::Severity;

        assert_eq!(alert_color(Severity::Normal), None);
        assert_eq!(alert_color(Severity::High), Some(0xd97706));
        assert_eq!(alert_color(Severity::Critical), Some(0xdc2626));

        let metric = Metric {
            kind: "battery.charge".into(),
            device: String::new(),
        };
        assert_eq!(group_name(&metric, &Sample::default()), tr("battery"));
    }

    #[test]
    fn gauges_use_percent_temperature_and_history_limits() {
        assert_eq!(
            gauge_fraction(&item("CPU", "cpu.usage", 25., Some(0.25))),
            0.25
        );
        assert_eq!(
            gauge_fraction(&item("CPU", "cpu.temperature", 60., None)),
            0.6
        );
        assert_eq!(gauge_fraction(&item("Disk", "disk.rate", 20., None)), 0.5);
        assert_eq!(gauge_fraction(&item("Disk", "disk.rate", 80., None)), 1.);
    }

    #[test]
    fn bars_reserve_space_for_graphs_and_long_readings() {
        let short = item("CPU", "cpu.usage", 25., Some(0.25));
        let long = item("磁盘 nvme0n1", "disk.rate", 12345., None);
        assert!(bar_width(&long, Style::List) > bar_width(&short, Style::List));
        assert!(bar_width(&long, Style::Curve) > bar_width(&long, Style::List));
        let settings = Settings {
            layout: Layout::Bar,
            style: Style::Curve,
            ..Default::default()
        };
        let items = (0..12).map(|_| long.clone()).collect::<Vec<_>>();
        let (width, height) = dimensions(&settings, &items);
        assert!(width <= 960.);
        assert!(height > 100.);
    }
}
