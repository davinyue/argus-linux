use super::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const KEYS: [&str; 11] = [
    "name",
    "pid",
    "threads",
    "cpu",
    "mem",
    "diskRead",
    "diskWrite",
    "io",
    "gpu",
    "net",
    "handles",
];
const WIDTH: [f32; 11] = [503., 72., 64., 64., 80., 96., 96., 96., 64., 96., 80.];
const ORDER: [usize; 11] = [0, 1, 3, 4, 5, 6, 7, 8, 9, 2, 10];

const TRACK_WIDTH: f32 = 12.;
const TRACK_MARGIN_Y: f32 = 4.;
const THUMB_RIGHT_INSET: f32 = 2.;
const THUMB_WIDTH_IDLE: f32 = 4.;
const THUMB_WIDTH_ACTIVE: f32 = 6.;
const MIN_THUMB_HEIGHT: f32 = 30.;

#[derive(Default)]
struct BarState {
    hovered: bool,
    /// Pointer offset from the thumb's top edge while dragging.
    grab: Option<f32>,
}

impl BarState {
    fn is_active(&self) -> bool {
        self.hovered || self.grab.is_some()
    }
}

fn sync_active_flag(flag: Option<&Rc<Cell<bool>>>, bar: &BarState) {
    if let Some(flag) = flag {
        flag.set(bar.is_active());
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ScrollGeometry {
    track: gpui::Bounds<gpui::Pixels>,
    thumb_top: f32,
    thumb_height: f32,
    max_offset: f32,
}

fn compute_geometry(
    track: gpui::Bounds<gpui::Pixels>,
    offset_y: f32,
    max_offset: f32,
) -> Option<ScrollGeometry> {
    let track_height = f32::from(track.size.height);
    if max_offset < 0.5
        || track_height <= 0.
        || !max_offset.is_finite()
        || !track_height.is_finite()
    {
        return None;
    }
    let thumb_height = (track_height * track_height / (track_height + max_offset))
        .max(MIN_THUMB_HEIGHT)
        .min(track_height);
    let travel = (track_height - thumb_height).max(0.);
    let progress = (-offset_y / max_offset).clamp(0., 1.);
    let thumb_top = f32::from(track.origin.y) + travel * progress;
    Some(ScrollGeometry {
        track,
        thumb_top,
        thumb_height,
        max_offset,
    })
}

fn offset_for_thumb_top(thumb_top: f32, geom: ScrollGeometry) -> f32 {
    let track_top = f32::from(geom.track.origin.y);
    let travel = f32::from(geom.track.size.height) - geom.thumb_height;
    if travel <= 0. {
        return 0.;
    }
    ((thumb_top - track_top) / travel).clamp(0., 1.) * geom.max_offset
}

fn track_click_grab_and_offset(pointer_y: f32, geom: ScrollGeometry) -> (f32, f32) {
    let track_top = f32::from(geom.track.origin.y);
    let travel = (f32::from(geom.track.size.height) - geom.thumb_height).max(0.);
    let target_top = (pointer_y - geom.thumb_height * 0.5).clamp(track_top, track_top + travel);
    let grab = (pointer_y - target_top).clamp(0., geom.thumb_height);
    let offset = offset_for_thumb_top(target_top, geom);
    (grab, offset)
}

pub(super) struct InteractiveScrollbar {
    id: gpui::ElementId,
    handle: gpui::ScrollHandle,
    active_flag: Option<Rc<Cell<bool>>>,
}

impl InteractiveScrollbar {
    pub(super) fn with_active_flag(mut self, flag: Rc<Cell<bool>>) -> Self {
        self.active_flag = Some(flag);
        self
    }
}

pub(super) struct ScrollbarPrepaint {
    geometry: ScrollGeometry,
    hitbox: gpui::Hitbox,
    state: Rc<RefCell<BarState>>,
}

impl gpui::Element for InteractiveScrollbar {
    type RequestLayoutState = ();
    type PrepaintState = Option<ScrollbarPrepaint>;

    fn id(&self) -> Option<gpui::ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> (gpui::LayoutId, Self::RequestLayoutState) {
        let mut style = gpui::Style {
            position: gpui::Position::Absolute,
            ..Default::default()
        };
        style.inset.top = px(TRACK_MARGIN_Y).into();
        style.inset.bottom = px(TRACK_MARGIN_Y).into();
        style.inset.right = px(0.).into();
        style.size.width = px(TRACK_WIDTH).into();
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: gpui::Bounds<gpui::Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        _: &mut gpui::App,
    ) -> Self::PrepaintState {
        let state = window.with_element_state(id?, |state: Option<Rc<RefCell<BarState>>>, _| {
            let state = state.unwrap_or_default();
            (state.clone(), state)
        });
        let max_offset = f32::from(self.handle.max_offset().y);
        let offset_y = f32::from(self.handle.offset().y);
        let Some(geometry) = compute_geometry(bounds, offset_y, max_offset) else {
            let mut bar = state.borrow_mut();
            *bar = BarState::default();
            sync_active_flag(self.active_flag.as_ref(), &bar);
            return None;
        };
        // Block clicks over the scrollbar track so rows underneath are not selected,
        // while still letting wheel scrolling pass through.
        let hitbox =
            window.insert_hitbox(geometry.track, gpui::HitboxBehavior::BlockMouseExceptScroll);
        Some(ScrollbarPrepaint {
            geometry,
            hitbox,
            state,
        })
    }

    fn paint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: gpui::Bounds<gpui::Pixels>,
        _: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        _: &mut gpui::App,
    ) {
        let Some(ScrollbarPrepaint {
            geometry,
            hitbox,
            state,
        }) = prepaint.take()
        else {
            return;
        };

        let p = super::theme::palette();
        let (hovered, dragging) = {
            let bar = state.borrow();
            (bar.hovered, bar.grab.is_some())
        };
        let thumb_w = if hovered || dragging {
            THUMB_WIDTH_ACTIVE
        } else {
            THUMB_WIDTH_IDLE
        };
        let color = if dragging {
            (p.scrollbar_hover << 8) | 0xff
        } else if hovered {
            (p.scrollbar_hover << 8) | 0xe6
        } else {
            (p.scrollbar << 8) | 0xcc
        };
        let thumb_rect = gpui::Bounds::new(
            gpui::point(
                geometry.track.right() - px(THUMB_RIGHT_INSET + thumb_w),
                px(geometry.thumb_top),
            ),
            gpui::size(px(thumb_w), px(geometry.thumb_height)),
        );
        let mut quad = gpui::fill(thumb_rect, gpui::rgba(color));
        quad.corner_radii = px(thumb_w * 0.5).into();
        window.paint_quad(quad);
        window.set_cursor_style(gpui::CursorStyle::Arrow, &hitbox);

        let view = window.current_view();
        let handle = self.handle.clone();
        let active_flag = self.active_flag.clone();

        window.on_mouse_event({
            let state = state.clone();
            let hitbox = hitbox.clone();
            let handle = handle.clone();
            let active_flag = active_flag.clone();
            move |event: &gpui::MouseDownEvent, phase, window, cx| {
                if phase != gpui::DispatchPhase::Bubble || !hitbox.is_hovered(window) {
                    return;
                }
                cx.stop_propagation();
                if event.button != gpui::MouseButton::Left {
                    return;
                }
                let pointer_y = f32::from(event.position.y);
                let mut bar = state.borrow_mut();
                bar.hovered = true;
                if pointer_y >= geometry.thumb_top
                    && pointer_y <= geometry.thumb_top + geometry.thumb_height
                {
                    bar.grab = Some(pointer_y - geometry.thumb_top);
                } else {
                    let (grab, target_offset) = track_click_grab_and_offset(pointer_y, geometry);
                    bar.grab = Some(grab);
                    let mut offset = handle.offset();
                    offset.y = px(-target_offset);
                    handle.set_offset(offset);
                }
                sync_active_flag(active_flag.as_ref(), &bar);
                cx.notify(view);
            }
        });

        window.on_mouse_event({
            let state = state.clone();
            let hitbox = hitbox.clone();
            let handle = handle.clone();
            let active_flag = active_flag.clone();
            move |event: &gpui::MouseMoveEvent, phase, window, cx| {
                if phase != gpui::DispatchPhase::Bubble {
                    return;
                }
                let mut bar = state.borrow_mut();
                if let Some(grab) = bar.grab {
                    if event.pressed_button == Some(gpui::MouseButton::Left) {
                        let target_offset =
                            offset_for_thumb_top(f32::from(event.position.y) - grab, geometry);
                        let mut offset = handle.offset();
                        offset.y = px(-target_offset);
                        handle.set_offset(offset);
                        sync_active_flag(active_flag.as_ref(), &bar);
                        cx.notify(view);
                        cx.stop_propagation();
                        return;
                    }
                    bar.grab = None;
                    bar.hovered = hitbox.is_hovered(window);
                    sync_active_flag(active_flag.as_ref(), &bar);
                    cx.notify(view);
                    return;
                }
                let over = hitbox.is_hovered(window);
                if over != bar.hovered {
                    bar.hovered = over;
                    sync_active_flag(active_flag.as_ref(), &bar);
                    cx.notify(view);
                }
            }
        });

        window.on_mouse_event({
            let state = state.clone();
            let hitbox = hitbox.clone();
            let active_flag = active_flag.clone();
            move |event: &gpui::MouseUpEvent, phase, window, cx| {
                if phase != gpui::DispatchPhase::Bubble || event.button != gpui::MouseButton::Left {
                    return;
                }
                let mut bar = state.borrow_mut();
                if bar.grab.take().is_some() {
                    bar.hovered = hitbox.is_hovered(window);
                    sync_active_flag(active_flag.as_ref(), &bar);
                    cx.notify(view);
                    cx.stop_propagation();
                }
            }
        });

        window.on_mouse_event({
            let state = state.clone();
            let active_flag = active_flag.clone();
            move |event: &gpui::MouseExitEvent, phase, _window, cx| {
                if phase != gpui::DispatchPhase::Bubble {
                    return;
                }
                let mut bar = state.borrow_mut();
                let mut changed = false;
                if bar.grab.is_some() && event.pressed_button != Some(gpui::MouseButton::Left) {
                    bar.grab = None;
                    changed = true;
                }
                if bar.grab.is_none() && bar.hovered {
                    bar.hovered = false;
                    changed = true;
                }
                if changed {
                    sync_active_flag(active_flag.as_ref(), &bar);
                    cx.notify(view);
                }
            }
        });
    }
}

pub(super) fn scrollbar_with_id(
    id: &'static str,
    scroll: UniformListScrollHandle,
) -> InteractiveScrollbar {
    scroll_indicator_with_id(id, scroll.0.borrow().base_handle.clone())
}

pub(super) fn scroll_indicator_with_id(
    id: &'static str,
    handle: gpui::ScrollHandle,
) -> InteractiveScrollbar {
    InteractiveScrollbar {
        id: gpui::ElementId::Name(id.into()),
        handle,
        active_flag: None,
    }
}

fn column_scale() -> f32 {
    super::theme::ui_scale() * super::theme::font_ratio().max(1.0)
}

fn scaled_width(i: usize, scale: f32) -> f32 {
    WIDTH[i] * scale
}

pub(super) fn visible(space: f32) -> Vec<usize> {
    visible_for_scale(space, column_scale())
}

fn visible_for_scale(space: f32, scale: f32) -> Vec<usize> {
    let scale = scale.max(0.5);
    if space < 640. * scale {
        return if space >= 540. * scale {
            vec![0, 1, 3, 4, 8]
        } else if space >= 420. * scale {
            vec![0, 1, 3, 8]
        } else if space >= 340. * scale {
            vec![0, 3, 8]
        } else {
            vec![0, 1, 3]
        };
    }
    let mut left = space - (scaled_width(1, scale) + scaled_width(3, scale));
    let mut show = [false; 11];
    for i in [4, 8, 2, 5, 6, 7, 10, 9] {
        let w = scaled_width(i, scale);
        if left - w >= 360. * scale {
            show[i] = true;
            left -= w;
        }
    }
    ORDER
        .into_iter()
        .filter(|&i| matches!(i, 0 | 1 | 3) || show[i])
        .collect()
}

pub(super) fn cell(i: usize) -> gpui::Div {
    let width = scaled_width(i, column_scale());
    div()
        .px(super::theme::spx(5.))
        .overflow_hidden()
        .when(i == 0, |d| d.flex_1().max_w(px(width)).min_w_0().truncate())
        .when(i != 0, |d| {
            d.w(px(width))
                .flex_shrink_0()
                .text_right()
                .whitespace_nowrap()
        })
}

pub(super) fn count(v: u64) -> String {
    let digits = v.to_string();
    let mut result = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            result.push(',');
        }
        result.push(c);
    }
    result
}
fn speed(value: Option<f64>) -> String {
    match value {
        None => "—".into(),
        Some(0.) => "0".into(),
        Some(v) if v >= 1_000_000. => format!("{:.1} MB/s", v / 1e6),
        Some(v) if v < 1000. => format!("{v:.0} B/s"),
        Some(v) => format!("{:.0} KB/s", v / 1000.),
    }
}
pub(super) fn reading(r: &Row, i: usize) -> gpui::Div {
    let p = super::theme::palette();
    let text = match i {
        1 => r.pid.to_string(),
        2 => r.threads.map_or_else(|| "—".into(), count),
        3 => {
            if r.cpu == Some(0.) {
                "0%".into()
            } else {
                percent(r.cpu)
            }
        }
        4 => r
            .rss_kib
            .map_or_else(|| "—".into(), |n| format!("{:.1} MB", n as f64 * 0.001024)),
        5..=7 => speed(r.io[i - 5]),
        8 => {
            if r.gpu == Some(0.) {
                "0%".into()
            } else {
                percent(r.gpu)
            }
        }
        10 => r.fds.map_or_else(|| "—".into(), count),
        _ => "—".into(),
    };
    let muted = i == 1 || matches!(text.as_str(), "0" | "0%" | "—");
    let fraction = match i {
        3 => r.cpu.unwrap_or_default() / 100.,
        4 => r.rss_kib.unwrap_or_default() as f64 / 8_388_608.,
        5..=7 => r.io[i - 5].unwrap_or_default() / 100_000_000.,
        8 => r.gpu.unwrap_or_default() / 100.,
        _ => 0.,
    };
    cell(i)
        .line_height(super::theme::row_height(28.))
        .text_size(super::theme::fpx(12.))
        .text_color(rgb(if muted { p.subtle } else { p.ink }))
        .when(!muted && fraction > 0., |d| {
            d.bg(gpui::rgba(
                (p.amber << 8) | (fraction.sqrt().min(1.) * 56.) as u32,
            ))
        })
        .child(text)
}
impl Monitor {
    pub(super) fn headings(
        &self,
        ids: &[usize],
        total: usize,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = super::theme::palette();
        let s = &self.sample;
        let totals = [
            label(&self.config["group"]["count"]).replace("{count}", &count(total as u64)),
            String::new(),
            count(self.threads()),
            s.cpu.map_or_else(|| "—".into(), |v| format!("{v:.0}%")),
            if s.capacity > 0 {
                format!("{:.0}%", s.memory_kib as f64 * 100. / s.capacity as f64)
            } else {
                "—".into()
            },
            speed(s.rates[0]),
            speed(s.rates[1]),
            speed(s.rows.iter().filter_map(|r| r.io[2]).reduce(|a, b| a + b)),
            s.hw.busy.map_or_else(|| "—".into(), |v| format!("{v:.0}%")),
            speed(s.rates[2].zip(s.rates[3]).map(|(a, b)| a + b)),
            s.rows
                .iter()
                .filter_map(|r| r.fds)
                .reduce(|a, b| a + b)
                .map_or_else(|| "—".into(), count),
        ];
        let head_h = px(f32::from(super::theme::row_height(28.))
            + f32::from(super::theme::fpx(20.))
            + 5. * super::theme::ui_scale());
        horizontal()
            .h(head_h)
            .flex_shrink_0()
            .px(super::theme::spx(6.))
            .border_b_1()
            .border_color(rgb(p.edge))
            .children(ids.iter().map(|&i| {
                let active = self.sort == i;
                let title = if i == 10 {
                    "FD".to_string()
                } else {
                    label(&self.columns[KEYS[i]]["label"])
                };
                cell(i)
                    .id(("sort", i))
                    .flex()
                    .flex_col()
                    .text_color(rgb(p.muted))
                    .text_size(super::theme::fpx(12.))
                    .when(i != 9, |d| {
                        d.cursor_pointer()
                            .hover(move |d| d.bg(rgb(p.row_hover)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.descending = if this.sort == i {
                                    !this.descending
                                } else {
                                    i > 1
                                };
                                this.held = false;
                                this.scrollbar_held.set(false);
                                this.sort = i;
                                cx.notify();
                            }))
                    })
                    .child(
                        div()
                            .h(super::theme::fpx(20.))
                            .text_size(super::theme::fpx(14.))
                            .text_color(rgb(p.ink))
                            .child(totals[i].clone()),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .truncate()
                            .when(active, |d| d.text_color(rgb(p.ink)))
                            .child(if active {
                                format!(
                                    "{} {}",
                                    title,
                                    if self.order_held() {
                                        "Ⅱ"
                                    } else if self.descending {
                                        "↓"
                                    } else {
                                        "↑"
                                    }
                                )
                            } else {
                                title
                            }),
                    )
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn widths_and_order() {
        assert_eq!(visible_for_scale(2160., 1.0), ORDER);
        assert_eq!(visible_for_scale(612., 1.0), [0, 1, 3, 4, 8]);
        for width in [500., 620., 760., 920., 1110., 1350.] {
            let ids = visible_for_scale(width, 1.0);
            let used: f32 = ids.iter().skip(1).map(|&i| scaled_width(i, 1.0)).sum();
            assert!(width - used >= if width < 640. { 250. } else { 300. });
        }
        assert_eq!(count(176316), "176,316");
    }

    #[test]
    fn scaled_widths_and_order_at_150_pct() {
        let scale = 1.5;
        assert_eq!(visible_for_scale(2160. * scale, scale), ORDER);
        assert_eq!(visible_for_scale(612. * scale, scale), [0, 1, 3, 4, 8]);
        // A 612px space at 150% scale keeps fewer numeric columns so the name column never collapses.
        assert_eq!(visible_for_scale(612., scale), [0, 3, 8]);
        for width in [500., 620., 760., 920., 1110., 1350., 1600.] {
            let ids = visible_for_scale(width, scale);
            let used: f32 = ids.iter().skip(1).map(|&i| scaled_width(i, scale)).sum();
            assert!(
                width - used
                    >= if width < 640. * scale {
                        250.
                    } else {
                        300. * scale
                    }
            );
        }
    }

    #[test]
    fn scrollbar_geometry_and_drag_mapping() {
        let track = gpui::Bounds::new(
            gpui::point(px(900.), px(100.)),
            gpui::size(px(12.), px(400.)),
        );

        // Non-scrollable or invalid ranges hide the scrollbar.
        assert!(compute_geometry(track, 0., 0.).is_none());
        assert!(compute_geometry(track, 0., 0.2).is_none());
        assert!(compute_geometry(track, 0., f32::NAN).is_none());

        // Mid-scroll geometry.
        let geom = compute_geometry(track, -600., 1200.).unwrap();
        assert!((geom.thumb_height - 100.).abs() < 0.01);
        assert!((geom.thumb_top - 250.).abs() < 0.01);

        // Dragging from top to bottom maps smoothly across [0, max_offset].
        assert!((offset_for_thumb_top(100., geom) - 0.).abs() < 0.01);
        assert!((offset_for_thumb_top(250., geom) - 600.).abs() < 0.01);
        assert!((offset_for_thumb_top(400., geom) - 1200.).abs() < 0.01);
        assert!((offset_for_thumb_top(0., geom) - 0.).abs() < 0.01);
        assert!((offset_for_thumb_top(900., geom) - 1200.).abs() < 0.01);

        // Track clicks center the thumb and clamp cleanly near edges.
        let (grab_mid, off_mid) = track_click_grab_and_offset(300., geom);
        assert!((grab_mid - 50.).abs() < 0.01);
        assert!((off_mid - 600.).abs() < 0.01);

        let (grab_top, off_top) = track_click_grab_and_offset(110., geom);
        assert!((grab_top - 10.).abs() < 0.01);
        assert!((off_top - 0.).abs() < 0.01);

        let (grab_bot, off_bot) = track_click_grab_and_offset(495., geom);
        assert!((grab_bot - 95.).abs() < 0.01);
        assert!((off_bot - 1200.).abs() < 0.01);

        // Very large lists clamp thumb height to MIN_THUMB_HEIGHT without overflow.
        let tall = compute_geometry(track, -50000., 100000.).unwrap();
        assert!((tall.thumb_height - MIN_THUMB_HEIGHT).abs() < 0.01);
        assert!((tall.thumb_top - (100. + (400. - MIN_THUMB_HEIGHT) * 0.5)).abs() < 0.01);

        // Tiny track smaller than MIN_THUMB_HEIGHT still maps safely to 0 without NaN.
        let tiny_track = gpui::Bounds::new(
            gpui::point(px(900.), px(100.)),
            gpui::size(px(12.), px(20.)),
        );
        let tiny = compute_geometry(tiny_track, -10., 50.).unwrap();
        assert!((tiny.thumb_height - 20.).abs() < 0.01);
        assert_eq!(offset_for_thumb_top(110., tiny), 0.);

        // Active flag tracks hover and drag state accurately.
        let flag = Rc::new(Cell::new(false));
        let mut state = BarState::default();
        sync_active_flag(Some(&flag), &state);
        assert!(!flag.get());
        state.hovered = true;
        sync_active_flag(Some(&flag), &state);
        assert!(flag.get());
        state.hovered = false;
        state.grab = Some(12.);
        sync_active_flag(Some(&flag), &state);
        assert!(flag.get());
        state.grab = None;
        sync_active_flag(Some(&flag), &state);
        assert!(!flag.get());
    }
}
