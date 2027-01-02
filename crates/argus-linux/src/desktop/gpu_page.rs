use super::*;
use crate::{
    chart::chart_filled,
    gpu::{Gpu, Policy, UtilSource, clock_mhz, gigabytes, pcie_link_text, power_ceiling, watts},
};
use gpui::{Bounds, FontWeight, MouseButton, Pixels, relative};
use std::{cell::Cell, collections::BTreeMap, rc::Rc};

const BUSY_PERCENT: f64 = 1.0;
const SHARE_DEFAULT: f32 = 0.58;
const SHARE_MIN: f32 = 0.30;
const SHARE_MAX: f32 = 0.85;
const SPLITTER_HEIGHT: f32 = 18.0;

fn gpu_plot_outline() -> u32 {
    if super::theme::is_dark() {
        0x693449
    } else {
        0xe8a4be
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum EngineLayout {
    #[default]
    Grid,
    Focus,
    Rows,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct EngineChoice {
    pub smart: bool,
    pub count: Option<usize>,
    pub order: Vec<String>,
}

impl Default for EngineChoice {
    fn default() -> Self {
        Self {
            smart: true,
            count: None,
            order: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum GpuHover {
    Engine {
        slot: usize,
        point: usize,
        plot_w: f32,
    },
    Dedicated {
        slot: usize,
        plot_w: f32,
    },
    Shared {
        slot: usize,
        plot_w: f32,
    },
    Power {
        slot: usize,
        plot_w: f32,
    },
}

#[derive(Clone, Debug)]
pub(super) enum GpuMenu {
    Count {
        gpu_id: String,
        bounds: Bounds<Pixels>,
    },
    Engine {
        slot: usize,
        gpu_id: String,
        bounds: Bounds<Pixels>,
    },
}

pub(super) struct GpuPage {
    pub scroll: gpui::ScrollHandle,
    pub choices: BTreeMap<String, EngineChoice>,
    pub layout: EngineLayout,
    pub engine_share: f32,
    pub dragging: Option<(Pixels, f32)>,
    pub charts_usable: Rc<Cell<f32>>,
    pub hover: Option<GpuHover>,
    pub menu: Option<GpuMenu>,
}

impl Default for GpuPage {
    fn default() -> Self {
        Self {
            scroll: Default::default(),
            choices: Default::default(),
            layout: EngineLayout::default(),
            engine_share: SHARE_DEFAULT,
            dragging: None,
            charts_usable: Rc::new(Cell::new(280.0)),
            hover: None,
            menu: None,
        }
    }
}

impl GpuPage {
    pub fn clear_transient(&mut self) {
        self.hover = None;
        self.menu = None;
        self.dragging = None;
    }

    pub fn drag_to(&mut self, y: Pixels) {
        if let Some((start_y, start_share)) = self.dragging {
            let usable = self.charts_usable.get().max(192.0);
            let dy = f32::from(y - start_y);
            self.engine_share = clamp_share(start_share + dy / usable);
        }
    }

    pub fn end_drag(&mut self) {
        self.dragging = None;
    }
}

struct HintTip(String);

impl gpui::Render for HintTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = super::theme::palette();
        div()
            .max_w(super::theme::spx(320.))
            .px(super::theme::spx(10.))
            .py(super::theme::spx(6.))
            .rounded_md()
            .border_1()
            .border_color(rgb(p.edge))
            .bg(rgb(p.menu_bg))
            .when_some(super::theme::ui_font(), |d, f| d.font_family(f))
            .text_size(super::theme::fpx(11.))
            .text_color(rgb(p.ink))
            .child(self.0.clone())
    }
}

fn clamp_share(share: f32) -> f32 {
    if share.is_finite() {
        share.clamp(SHARE_MIN, SHARE_MAX)
    } else {
        SHARE_DEFAULT
    }
}

fn arrange(engines: &[String], choice: Option<&EngineChoice>) -> Vec<String> {
    let mut first = Vec::new();
    for engine in choice.map(|c| c.order.as_slice()).unwrap_or_default() {
        if engines.contains(engine) && !first.contains(engine) {
            first.push(engine.clone());
        }
    }
    let rest: Vec<String> = engines
        .iter()
        .filter(|engine| !first.contains(engine))
        .cloned()
        .collect();
    first.extend(rest);
    first
}

fn is_smart(choice: Option<&EngineChoice>) -> bool {
    choice.is_none_or(|c| c.smart)
}

fn chart_count(engines: &[String], choice: Option<&EngineChoice>) -> usize {
    match choice.and_then(|c| c.count) {
        Some(count) => count.clamp(1, engines.len().max(1)),
        None => engines.len(),
    }
}

pub(super) fn shown_engines(
    engines: &[String],
    choice: Option<&EngineChoice>,
    busy: impl Fn(&str) -> bool,
) -> Vec<String> {
    let order = arrange(engines, choice);
    if is_smart(choice) {
        let active: Vec<String> = order.iter().filter(|e| busy(e)).cloned().collect();
        return if active.is_empty() {
            order.into_iter().take(1).collect()
        } else {
            active
        };
    }
    order
        .into_iter()
        .take(chart_count(engines, choice))
        .collect()
}

fn from_screen(
    engines: &[String],
    choice: Option<&EngineChoice>,
    shown: &[String],
) -> Option<EngineChoice> {
    if !is_smart(choice) {
        return choice.cloned();
    }
    let first: Vec<String> = shown
        .iter()
        .filter(|e| engines.contains(e))
        .cloned()
        .collect();
    let rest: Vec<String> = arrange(engines, choice)
        .into_iter()
        .filter(|e| !first.contains(e))
        .collect();
    let count = (first.len() != engines.len()).then_some(first.len());
    let mut order = first;
    order.extend(rest);
    Some(EngineChoice {
        smart: false,
        count,
        order,
    })
}

fn with_smart(engines: &[String], choice: Option<&EngineChoice>) -> EngineChoice {
    EngineChoice {
        smart: true,
        count: choice.and_then(|c| c.count),
        order: arrange(engines, choice),
    }
}

fn with_count(
    engines: &[String],
    choice: Option<&EngineChoice>,
    count: usize,
    shown: &[String],
) -> EngineChoice {
    let all = engines.len().max(1);
    let count = count.clamp(1, all);
    EngineChoice {
        smart: false,
        count: (count != all).then_some(count),
        order: arrange(engines, from_screen(engines, choice, shown).as_ref()),
    }
}

/// Expands to all engines when a layout button is clicked while only one chart is visible.
fn expand_for_layout(
    engines: &[String],
    choice: Option<&EngineChoice>,
    shown: &[String],
) -> Option<EngineChoice> {
    if engines.len() > 1 && shown.len() <= 1 {
        Some(with_count(engines, choice, engines.len(), shown))
    } else {
        None
    }
}

fn with_engine(
    engines: &[String],
    current: Option<&EngineChoice>,
    slot: usize,
    engine: &str,
    on_screen: &[String],
) -> EngineChoice {
    let choice = from_screen(engines, current, on_screen);
    let mut order = arrange(engines, choice.as_ref());
    let count = choice.as_ref().and_then(|c| c.count);
    let Some(from) = order.iter().position(|e| e == engine) else {
        return EngineChoice {
            smart: false,
            count,
            order,
        };
    };
    if slot >= order.len() || from == slot {
        return EngineChoice {
            smart: false,
            count,
            order,
        };
    }
    let shown = chart_count(engines, choice.as_ref());
    if from < shown {
        order.swap(slot, from);
    } else {
        let replaced = std::mem::replace(&mut order[slot], engine.to_owned());
        if let Some(duplicate) = order
            .iter()
            .enumerate()
            .skip(slot + 1)
            .find(|(_, e)| *e == engine)
            .map(|(i, _)| i)
        {
            order.remove(duplicate);
        }
        order.insert(shown.min(order.len()), replaced);
    }
    EngineChoice {
        smart: false,
        count,
        order,
    }
}

pub(super) fn grid_columns(count: usize, width: f32) -> usize {
    if count <= 1 {
        1
    } else if count <= 4 {
        2
    } else if count <= 6 {
        if width < 960.0 { 2 } else { 3 }
    } else if width < 960.0 {
        2
    } else if width < 1260.0 {
        3
    } else {
        4
    }
}

pub(super) fn detail_columns(count: usize, width: f32) -> usize {
    let fit = ((width + 18.0) / 143.0).floor().max(1.0) as usize;
    count.div_ceil(count.div_ceil(fit).max(1)).max(1)
}

pub(super) fn policy_keys(policy: &Policy) -> Vec<String> {
    policy
        .reasons
        .iter()
        .map(|reason| match *reason {
            "power" | "thermal" | "current" => format!("cpu.limits.{reason}"),
            other => format!("gpu.{other}"),
        })
        .collect()
}

fn policy_text(policy: &Policy, perf: &serde_json::Value, common: &serde_json::Value) -> String {
    let keys = policy_keys(policy);
    if keys.is_empty() {
        return label(&perf["gpu"]["noLimit"]);
    }
    keys.into_iter()
        .map(|path| {
            let mut cur = perf;
            for seg in path.split('.') {
                cur = &cur[seg];
            }
            label(cur)
        })
        .collect::<Vec<_>>()
        .join(&label(&common["listSeparator"]))
}

pub(super) fn kpi(title: String, value: String, unit: &str, sub: Option<String>) -> gpui::Div {
    let p = super::theme::palette();
    column()
        .flex_1()
        .min_w_0()
        .gap(super::theme::spx(2.))
        .child(
            div()
                .text_size(super::theme::fpx(12.))
                .text_color(rgb(p.muted))
                .truncate()
                .child(title),
        )
        .child(
            div()
                .flex()
                .items_baseline()
                .gap_1()
                .child(
                    div()
                        .text_size(super::theme::fpx(18.))
                        .line_height(super::theme::fpx(23.))
                        .text_color(rgb(p.ink))
                        .child(value),
                )
                .when(!unit.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(super::theme::fpx(12.))
                            .text_color(rgb(p.muted))
                            .child(unit.to_owned()),
                    )
                }),
        )
        .when_some(sub, |d, note| {
            d.child(
                div()
                    .text_size(super::theme::fpx(11.))
                    .text_color(rgb(p.subtle))
                    .truncate()
                    .child(note),
            )
        })
}

pub(super) fn spec_pair(title: String, value: gpui::AnyElement) -> gpui::Div {
    let p = super::theme::palette();
    horizontal()
        .min_h(super::theme::spx(24.))
        .text_size(super::theme::fpx(12.))
        .text_color(rgb(p.ink))
        .gap_2()
        .child(
            div()
                .w(super::theme::spx(108.))
                .flex_shrink_0()
                .text_color(rgb(p.muted))
                .child(title),
        )
        .child(div().min_w_0().flex_1().child(value))
}

fn detail_card(title: String, right_summary: Option<String>) -> gpui::Div {
    let p = super::theme::palette();
    column()
        .flex_shrink_0()
        .bg(gpui::rgba(p.card_subtle_rgba))
        .border_1()
        .border_color(rgb(p.edge))
        .rounded_lg()
        .p(super::theme::spx(16.))
        .gap_3()
        .text_color(rgb(p.ink))
        .child(
            horizontal()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_size(super::theme::fpx(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title),
                )
                .when_some(right_summary, |d, summary| {
                    d.child(
                        div()
                            .text_size(super::theme::fpx(12.))
                            .text_color(rgb(p.muted))
                            .child(summary),
                    )
                }),
        )
}

fn sensor_reading(title: String, value: String, unit: &str) -> gpui::AnyElement {
    let p = super::theme::palette();
    column()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(
            div()
                .text_size(super::theme::fpx(11.))
                .text_color(rgb(p.muted))
                .truncate()
                .child(title),
        )
        .child(
            div()
                .flex()
                .items_baseline()
                .gap_1()
                .child(
                    div()
                        .text_size(super::theme::fpx(15.))
                        .text_color(rgb(p.ink))
                        .child(value),
                )
                .when(!unit.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(super::theme::fpx(11.))
                            .text_color(rgb(p.muted))
                            .child(unit.to_owned()),
                    )
                }),
        )
        .into_any_element()
}

fn detail_grid(items: Vec<gpui::AnyElement>, width: f32) -> gpui::AnyElement {
    let cols = detail_columns(items.len(), width);
    let mut rows = column().gap(super::theme::spx(12.));
    let mut iter = items.into_iter().peekable();
    while iter.peek().is_some() {
        let mut row = div().flex().gap(super::theme::spx(18.));
        let mut count = 0;
        for _ in 0..cols {
            if let Some(item) = iter.next() {
                row = row.child(item);
                count += 1;
            }
        }
        for _ in count..cols {
            row = row.child(div().flex_1().min_w_0());
        }
        rows = rows.child(row);
    }
    rows.into_any_element()
}

fn swatch(dashed: bool, color: u32) -> gpui::Div {
    if dashed {
        horizontal()
            .w(super::theme::spx(12.))
            .gap(super::theme::spx(2.))
            .child(
                div()
                    .w(super::theme::spx(5.))
                    .h(super::theme::spx(2.))
                    .rounded_full()
                    .bg(rgb(color)),
            )
            .child(
                div()
                    .w(super::theme::spx(5.))
                    .h(super::theme::spx(2.))
                    .rounded_full()
                    .bg(rgb(color)),
            )
    } else {
        horizontal().w(super::theme::spx(12.)).child(
            div()
                .w(super::theme::spx(12.))
                .h(super::theme::spx(2.))
                .rounded_full()
                .bg(rgb(color)),
        )
    }
}

fn clamped_tip_left(x: f32, plot_w: f32, tip_w: f32) -> f32 {
    (x * plot_w + if x > 0.56 { -(tip_w + 8.) } else { 8. })
        .clamp(4., (plot_w - tip_w - 4.).max(4.))
}

fn memory_kpi_text(used: Option<u64>, total: u64) -> (String, &'static str) {
    let gb_unit = crate::units::byte_unit().gb_symbol();
    match used {
        None => ("—".into(), ""),
        Some(u) if total == 0 => (crate::units::format_bytes_gb_number(u), gb_unit),
        Some(u) => (
            format!(
                "{} / {}",
                crate::units::format_bytes_gb_number(u),
                crate::units::format_bytes_gb_number(total)
            ),
            gb_unit,
        ),
    }
}

fn engine_history_values(
    history: Option<&[crate::gpu::Point]>,
    engine_name: &str,
) -> Vec<Option<f64>> {
    history
        .map(|points| {
            points
                .iter()
                .map(|p| p.engines.get(engine_name).copied())
                .collect()
        })
        .unwrap_or_default()
}

fn engine_is_busy_in(gpu: &Gpu, history: Option<&[crate::gpu::Point]>, name: &str) -> bool {
    if !gpu.engines.iter().any(|e| e == name) {
        return false;
    }
    if gpu
        .point
        .engines
        .get(name)
        .copied()
        .is_some_and(|v| v >= BUSY_PERCENT)
    {
        return true;
    }
    history.is_some_and(|points| {
        points.iter().any(|p| {
            p.engines
                .get(name)
                .copied()
                .is_some_and(|v| v >= BUSY_PERCENT)
        })
    })
}

impl Monitor {
    fn ago_label(&self, slot: usize) -> String {
        if slot == 59 {
            label(&self.perf["chart"]["latest"])
        } else {
            label(&self.perf["chart"]["ago"]).replace(
                "{seconds}",
                &crate::units::format_interval_seconds((59 - slot) as u64 * self.interval_ms),
            )
        }
    }

    fn engine_is_busy(&self, gpu: &Gpu, name: &str) -> bool {
        engine_is_busy_in(gpu, self.gpus.get(&gpu.id).map(Vec::as_slice), name)
    }

    fn engine_tile(
        &self,
        gpu: &Gpu,
        slot: usize,
        engine_name: &str,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = super::theme::palette();
        let pink = p.colors[4];
        let outline = gpu_plot_outline();
        let values = engine_history_values(self.gpus.get(&gpu.id).map(Vec::as_slice), engine_name);
        let current_text = gpu
            .point
            .engines
            .get(engine_name)
            .copied()
            .map_or_else(|| "—".into(), |v| format!("{v:.0}%"));
        let multi_engine = gpu.engines.len() > 1;
        let trigger_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let trigger_capture = trigger_bounds.clone();
        let gpu_id = gpu.id.clone();

        let selector = horizontal()
            .id(("gpu-engine-select", slot))
            .px(super::theme::spx(4.))
            .py(super::theme::spx(1.))
            .rounded_sm()
            .text_size(super::theme::fpx(12.))
            .text_color(rgb(p.ink))
            .gap(super::theme::spx(4.))
            .when(multi_engine, |d| {
                d.cursor_pointer()
                    .hover(move |d| d.bg(rgb(p.surface_hover)))
                    .child(
                        gpui::canvas(move |b, _, _| trigger_capture.set(b), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let next_bounds = trigger_bounds.get();
                        let same = matches!(
                            &this.gpu_ui.menu,
                            Some(GpuMenu::Engine { slot: s, gpu_id: g, .. })
                                if *s == slot && *g == gpu_id
                        );
                        this.gpu_ui.menu = if same {
                            None
                        } else {
                            Some(GpuMenu::Engine {
                                slot,
                                gpu_id: gpu_id.clone(),
                                bounds: next_bounds,
                            })
                        };
                        this.gpu_ui.hover = None;
                        cx.notify();
                    }))
            })
            .relative()
            .child(engine_name.to_owned())
            .when(multi_engine, |d| {
                d.child(div().text_color(rgb(p.muted)).child("⌄"))
            });

        let head = horizontal()
            .min_h(super::theme::spx(22.))
            .flex_shrink_0()
            .justify_between()
            .px(super::theme::spx(1.))
            .child(selector)
            .child(
                div()
                    .text_size(super::theme::fpx(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(p.ink))
                    .child(current_text),
            );

        let plot_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let area = plot_bounds.clone();
        let mut plot = div()
            .id(("gpu-engine-plot", slot))
            .relative()
            .flex_1()
            .min_h_0()
            .rounded_sm()
            .border_1()
            .border_color(rgb(outline))
            .bg(rgb(p.panel))
            .on_mouse_move(
                cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                    if this.gpu_ui.menu.is_some() || this.gpu_ui.dragging.is_some() {
                        return;
                    }
                    let b = area.get();
                    if b.size.width <= px(0.) {
                        return;
                    }
                    let plot_w = f32::from(b.size.width);
                    let point = (((event.position.x - b.origin.x) / b.size.width) * 59.)
                        .round()
                        .clamp(0., 59.) as usize;
                    let next = Some(GpuHover::Engine {
                        slot,
                        point,
                        plot_w,
                    });
                    if this.gpu_ui.hover != next {
                        this.gpu_ui.hover = next;
                        cx.notify();
                    }
                }),
            )
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if !over
                    && matches!(
                        this.gpu_ui.hover,
                        Some(GpuHover::Engine { slot: s, .. }) if s == slot
                    )
                {
                    this.gpu_ui.hover = None;
                    cx.notify();
                }
            }))
            .child(
                gpui::canvas(move |b, _, _| plot_bounds.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(chart_filled(
                values.clone(),
                pink,
                100.,
                true,
                false,
                if super::theme::is_dark() { 0x1a } else { 0x0e },
            ));

        if let Some(GpuHover::Engine {
            slot: s,
            point,
            plot_w,
        }) = self.gpu_ui.hover
            && s == slot
            && let Some(index) = point.checked_sub(60usize.saturating_sub(values.len()))
            && let Some(Some(value)) = values.get(index).copied()
        {
            let x = point as f32 / 59.;
            let y = 1. - (value / 100.).clamp(0., 1.) as f32;
            let tip_w = 118. * super::theme::ui_scale();
            let tip_left = clamped_tip_left(x, plot_w, tip_w);
            plot = plot
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(relative(x))
                        .w(px(1.))
                        .bg(rgb(p.edge_strong)),
                )
                .child(
                    div()
                        .absolute()
                        .left(relative(x))
                        .top(relative(y))
                        .ml(super::theme::spx(-3.5))
                        .mt(super::theme::spx(-3.5))
                        .size(super::theme::spx(7.))
                        .rounded_full()
                        .bg(rgb(pink))
                        .border_1()
                        .border_color(rgb(p.card)),
                )
                .child(
                    column()
                        .absolute()
                        .top(super::theme::spx(6.))
                        .left(px(tip_left))
                        .w(px(tip_w))
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(p.edge))
                        .bg(rgb(p.menu_bg))
                        .px(super::theme::spx(8.))
                        .py(super::theme::spx(5.))
                        .gap(super::theme::spx(2.))
                        .text_size(super::theme::fpx(11.))
                        .text_color(rgb(p.muted))
                        .child(self.ago_label(point))
                        .child(
                            horizontal()
                                .justify_between()
                                .gap_1()
                                .child(div().truncate().child(engine_name.to_owned()))
                                .child(div().text_color(rgb(p.ink)).child(format!("{value:.0}%"))),
                        ),
                );
        }

        column()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_1()
            .child(head)
            .child(plot)
    }

    fn gpu_memory_chart(
        &self,
        id: &'static str,
        title: String,
        total: u64,
        values: Vec<Option<f64>>,
        dedicated: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = super::theme::palette();
        let pink = p.colors[4];
        let outline = gpu_plot_outline();
        let cap_text = if total > 0 {
            format!("{} GB", gigabytes(total))
        } else {
            "—".into()
        };
        let limit = total.max(1) as f64;
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let area = bounds.clone();
        let mut plot = div()
            .id(id)
            .relative()
            .flex_1()
            .min_h_0()
            .rounded_sm()
            .border_1()
            .border_color(rgb(outline))
            .bg(rgb(p.panel))
            .on_mouse_move(
                cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                    if this.gpu_ui.menu.is_some() || this.gpu_ui.dragging.is_some() {
                        return;
                    }
                    let b = area.get();
                    if b.size.width <= px(0.) {
                        return;
                    }
                    let plot_w = f32::from(b.size.width);
                    let slot = (((event.position.x - b.origin.x) / b.size.width) * 59.)
                        .round()
                        .clamp(0., 59.) as usize;
                    let next = Some(if dedicated {
                        GpuHover::Dedicated { slot, plot_w }
                    } else {
                        GpuHover::Shared { slot, plot_w }
                    });
                    if this.gpu_ui.hover != next {
                        this.gpu_ui.hover = next;
                        cx.notify();
                    }
                }),
            )
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                let matches_self = if dedicated {
                    matches!(this.gpu_ui.hover, Some(GpuHover::Dedicated { .. }))
                } else {
                    matches!(this.gpu_ui.hover, Some(GpuHover::Shared { .. }))
                };
                if !over && matches_self {
                    this.gpu_ui.hover = None;
                    cx.notify();
                }
            }))
            .child(
                gpui::canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(chart_filled(values.clone(), pink, limit, true, false, 0x22));

        let hovered_slot = match self.gpu_ui.hover {
            Some(GpuHover::Dedicated { slot, plot_w }) if dedicated => Some((slot, plot_w)),
            Some(GpuHover::Shared { slot, plot_w }) if !dedicated => Some((slot, plot_w)),
            _ => None,
        };
        if let Some((slot, plot_w)) = hovered_slot
            && let Some(index) = slot.checked_sub(60usize.saturating_sub(values.len()))
            && let Some(Some(used)) = values.get(index).copied()
        {
            let x = slot as f32 / 59.;
            let y = 1. - (used / limit).clamp(0., 1.) as f32;
            let tip_w = 138. * super::theme::ui_scale();
            let tip_left = clamped_tip_left(x, plot_w, tip_w);
            let text = if total > 0 {
                format!(
                    "{} / {} GB",
                    gigabytes(used.round() as u64),
                    gigabytes(total)
                )
            } else {
                format!("{} GB", gigabytes(used.round() as u64))
            };
            plot = plot
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(relative(x))
                        .w(px(1.))
                        .bg(rgb(p.edge_strong)),
                )
                .child(
                    div()
                        .absolute()
                        .left(relative(x))
                        .top(relative(y))
                        .ml(super::theme::spx(-3.5))
                        .mt(super::theme::spx(-3.5))
                        .size(super::theme::spx(7.))
                        .rounded_full()
                        .bg(rgb(pink))
                        .border_1()
                        .border_color(rgb(p.card)),
                )
                .child(
                    column()
                        .absolute()
                        .top(super::theme::spx(6.))
                        .left(px(tip_left))
                        .w(px(tip_w))
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(p.edge))
                        .bg(rgb(p.menu_bg))
                        .px(super::theme::spx(8.))
                        .py(super::theme::spx(5.))
                        .gap(super::theme::spx(2.))
                        .text_size(super::theme::fpx(11.))
                        .text_color(rgb(p.muted))
                        .child(self.ago_label(slot))
                        .child(div().text_color(rgb(p.ink)).whitespace_nowrap().child(text)),
                );
        }

        column()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_1()
            .text_size(super::theme::fpx(11.))
            .text_color(rgb(p.muted))
            .child(horizontal().justify_between().child(title).child(cap_text))
            .child(plot)
            .child(horizontal().justify_between().child(self.span()).child("0"))
    }

    pub(super) fn gpu_menu(
        &self,
        menu: GpuMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = super::theme::palette();
        let viewport = window.viewport_size();
        let g = &self.perf["gpu"];
        match menu {
            GpuMenu::Count { gpu_id, bounds } => {
                let Some(gpu) = self.sample.hw.gpus.iter().find(|item| item.id == gpu_id) else {
                    return div().into_any_element();
                };
                let choice = self.gpu_ui.choices.get(&gpu.id);
                let smart = is_smart(choice);
                let shown =
                    shown_engines(&gpu.engines, choice, |name| self.engine_is_busy(gpu, name));
                let mut rows = Vec::new();
                rows.push((
                    label(&g["engineSmart"]),
                    smart,
                    with_smart(&gpu.engines, choice),
                ));
                for count in 1..=gpu.engines.len() {
                    let title = if count == gpu.engines.len() {
                        label(&g["engineCountAll"]).replace("{count}", &count.to_string())
                    } else {
                        label(&g["engineCountOption"]).replace("{count}", &count.to_string())
                    };
                    let checked = !smart && shown.len() == count;
                    rows.push((
                        title,
                        checked,
                        with_count(&gpu.engines, choice, count, &shown),
                    ));
                }
                let menu_w = px(180.);
                let est_h = (rows.len() as f32 * 30. + 12.).min(280.);
                let left = bounds
                    .origin
                    .x
                    .min(viewport.width - menu_w - px(14.))
                    .max(px(14.));
                let top = if bounds.bottom() + px(4.) + px(est_h) <= viewport.height - px(14.) {
                    bounds.bottom() + px(4.)
                } else {
                    (bounds.top() - px(est_h) - px(4.)).max(px(14.))
                };
                column()
                    .id("gpu-count-menu")
                    .absolute()
                    .top(top)
                    .left(left)
                    .w(menu_w)
                    .max_h(px(280.))
                    .overflow_y_scroll()
                    .p(super::theme::spx(4.))
                    .occlude()
                    .bg(rgb(p.menu_bg))
                    .border_1()
                    .border_color(rgb(p.edge_strong))
                    .rounded_lg()
                    .shadow_md()
                    .on_mouse_down_out(cx.listener(
                        move |this, event: &gpui::MouseDownEvent, _, cx| {
                            if bounds.contains(&event.position) {
                                return;
                            }
                            this.gpu_ui.menu = None;
                            cx.notify();
                        },
                    ))
                    .children(
                        rows.into_iter()
                            .enumerate()
                            .map(|(i, (title, checked, next))| {
                                let id_gpu = gpu.id.clone();
                                horizontal()
                                    .id(("gpu-count-opt", i))
                                    .when(i == 1, |d| {
                                        d.border_t_1().border_color(rgb(p.edge)).mt_1()
                                    })
                                    .px(super::theme::spx(8.))
                                    .min_h(super::theme::row_height(30.))
                                    .rounded_md()
                                    .cursor_pointer()
                                    .hover(move |d| d.bg(rgb(p.menu_hover)))
                                    .text_size(super::theme::fpx(12.))
                                    .text_color(rgb(p.ink))
                                    .child(div().w(super::theme::spx(22.)).child(if checked {
                                        "✓"
                                    } else {
                                        ""
                                    }))
                                    .child(div().truncate().child(title))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.gpu_ui.choices.insert(id_gpu.clone(), next.clone());
                                        this.gpu_ui.menu = None;
                                        this.gpu_ui.hover = None;
                                        cx.notify();
                                    }))
                            }),
                    )
                    .into_any_element()
            }
            GpuMenu::Engine {
                slot,
                gpu_id,
                bounds,
            } => {
                let Some(gpu) = self.sample.hw.gpus.iter().find(|item| item.id == gpu_id) else {
                    return div().into_any_element();
                };
                let choice = self.gpu_ui.choices.get(&gpu.id);
                let shown =
                    shown_engines(&gpu.engines, choice, |name| self.engine_is_busy(gpu, name));
                let active_name = shown.get(slot).cloned();
                let menu_w = px(188.);
                let est_h = (gpu.engines.len() as f32 * 30. + 10.).min(280.);
                let left = bounds
                    .origin
                    .x
                    .min(viewport.width - menu_w - px(14.))
                    .max(px(14.));
                let top = if bounds.bottom() + px(4.) + px(est_h) <= viewport.height - px(14.) {
                    bounds.bottom() + px(4.)
                } else {
                    (bounds.top() - px(est_h) - px(4.)).max(px(14.))
                };
                column()
                    .id("gpu-engine-menu")
                    .absolute()
                    .top(top)
                    .left(left)
                    .w(menu_w)
                    .max_h(px(280.))
                    .overflow_y_scroll()
                    .p(super::theme::spx(4.))
                    .occlude()
                    .bg(rgb(p.menu_bg))
                    .border_1()
                    .border_color(rgb(p.edge_strong))
                    .rounded_lg()
                    .shadow_md()
                    .on_mouse_down_out(cx.listener(
                        move |this, event: &gpui::MouseDownEvent, _, cx| {
                            if bounds.contains(&event.position) {
                                return;
                            }
                            this.gpu_ui.menu = None;
                            cx.notify();
                        },
                    ))
                    .children(gpu.engines.iter().enumerate().map(|(i, engine)| {
                        let checked = active_name.as_deref() == Some(engine.as_str());
                        let next = with_engine(&gpu.engines, choice, slot, engine, &shown);
                        let id_gpu = gpu.id.clone();
                        horizontal()
                            .id(("gpu-engine-opt", i))
                            .px(super::theme::spx(8.))
                            .min_h(super::theme::row_height(30.))
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |d| d.bg(rgb(p.menu_hover)))
                            .text_size(super::theme::fpx(12.))
                            .text_color(rgb(p.ink))
                            .child(div().w(super::theme::spx(22.)).child(if checked {
                                "✓"
                            } else {
                                ""
                            }))
                            .child(div().truncate().child(engine.clone()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.gpu_ui.choices.insert(id_gpu.clone(), next.clone());
                                this.gpu_ui.menu = None;
                                this.gpu_ui.hover = None;
                                cx.notify();
                            }))
                    }))
                    .into_any_element()
            }
        }
    }

    pub(super) fn gpu_page(&self, gpu: &Gpu, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        if self.gpu_details {
            self.gpu_details(gpu, window, cx)
        } else {
            self.gpu_overview(gpu, window, cx)
        }
    }

    fn gpu_overview(&self, gpu: &Gpu, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let p = super::theme::palette();
        let g = &self.perf["gpu"];
        let width = f32::from(window.viewport_size().width);
        let viewport_h = f32::from(window.viewport_size().height);
        let choice = self.gpu_ui.choices.get(&gpu.id);
        let smart = is_smart(choice);
        let shown = shown_engines(&gpu.engines, choice, |name| self.engine_is_busy(gpu, name));

        let total_budget = (viewport_h - 432.0).clamp(210.0, 390.0);
        let usable = (total_budget - SPLITTER_HEIGHT).max(192.0);
        self.gpu_ui.charts_usable.set(usable);
        let share = clamp_share(self.gpu_ui.engine_share);
        let engine_area_h = (usable * share).max(112.0);
        let memory_area_h = (usable * (1.0 - share)).max(84.0);

        let mut page = column().flex_shrink_0().gap_3();

        if gpu.engines.len() > 1 {
            let count_label = if smart {
                label(&g["engineSmart"])
            } else if shown.len() == gpu.engines.len() {
                label(&g["engineCountAll"]).replace("{count}", &shown.len().to_string())
            } else {
                label(&g["engineCountOption"]).replace("{count}", &shown.len().to_string())
            };
            let trigger_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
            let trigger_capture = trigger_bounds.clone();
            let gpu_id = gpu.id.clone();
            let smart_tip = label(&g["engineSmartTitle"]);

            let count_button = horizontal()
                .id("gpu-engine-count-btn")
                .relative()
                .h(super::theme::spx(28.))
                .px(super::theme::spx(12.))
                .gap_2()
                .rounded_md()
                .border_1()
                .border_color(rgb(p.edge))
                .bg(gpui::rgba(p.button_bg_rgba))
                .hover(move |d| d.bg(rgb(p.button_hover)))
                .cursor_pointer()
                .text_size(super::theme::fpx(12.))
                .text_color(rgb(p.ink))
                .when(smart && self.gpu_ui.menu.is_none(), |d| {
                    d.tooltip(move |_, cx| cx.new(|_| HintTip(smart_tip.clone())).into())
                })
                .child(
                    gpui::canvas(move |b, _, _| trigger_capture.set(b), |_, _, _, _| {})
                        .absolute()
                        .inset_0(),
                )
                .child(count_label)
                .child(div().text_color(rgb(p.muted)).child("⌄"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let b = trigger_bounds.get();
                    let same = matches!(
                        &this.gpu_ui.menu,
                        Some(GpuMenu::Count { gpu_id: g, .. }) if *g == gpu_id
                    );
                    this.gpu_ui.menu = if same {
                        None
                    } else {
                        Some(GpuMenu::Count {
                            gpu_id: gpu_id.clone(),
                            bounds: b,
                        })
                    };
                    this.gpu_ui.hover = None;
                    cx.notify();
                }));

            let expand_choice = expand_for_layout(&gpu.engines, choice, &shown);
            let mut layouts = horizontal()
                .p(super::theme::spx(2.))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_md()
                .bg(gpui::rgba(p.segmented_bg_rgba));
            for (idx, (layout, key)) in [
                (EngineLayout::Grid, "grid"),
                (EngineLayout::Focus, "focus"),
                (EngineLayout::Rows, "rows"),
            ]
            .into_iter()
            .enumerate()
            {
                let active = self.gpu_ui.layout == layout;
                let gpu_id = gpu.id.clone();
                let expand = expand_choice.clone();
                layouts = layouts.child(
                    div()
                        .id(("gpu-layout", idx))
                        .cursor_pointer()
                        .py(super::theme::spx(4.))
                        .px(super::theme::spx(8.))
                        .rounded_md()
                        .text_size(super::theme::fpx(12.))
                        .when(active, |d| {
                            d.bg(rgb(p.card))
                                .shadow_sm()
                                .border_1()
                                .border_color(rgb(p.edge))
                                .text_color(rgb(p.ink))
                        })
                        .when(!active, |d| d.text_color(rgb(p.muted)))
                        .child(label(&g["layouts"][key]))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.gpu_ui.layout = layout;
                            if let Some(next) = expand.clone() {
                                this.gpu_ui.choices.insert(gpu_id.clone(), next);
                            }
                            this.gpu_ui.hover = None;
                            this.gpu_ui.menu = None;
                            cx.notify();
                        })),
                );
            }

            page = page.child(
                horizontal()
                    .justify_end()
                    .gap_2()
                    .flex_shrink_0()
                    .child(count_button)
                    .child(layouts),
            );
        }

        let engine_header = horizontal()
            .flex_shrink_0()
            .justify_between()
            .text_size(super::theme::fpx(11.))
            .text_color(rgb(p.muted))
            .child(label(&g["engineUtilization"]))
            .child("100%");

        let engine_area = match self.gpu_ui.layout {
            EngineLayout::Grid => {
                let cols = grid_columns(shown.len(), width);
                let rows = shown.len().max(1).div_ceil(cols);
                let row_min = 96.0;
                let total_h =
                    engine_area_h.max(rows as f32 * row_min + rows.saturating_sub(1) as f32 * 8.0);
                let mut container = column()
                    .flex_shrink_0()
                    .h(px(total_h))
                    .gap(super::theme::spx(8.));
                if shown.is_empty() {
                    container = container.child(self.engine_tile(gpu, 0, "3D", cx));
                } else {
                    for (row_idx, group) in shown.chunks(cols).enumerate() {
                        let mut row = div()
                            .flex()
                            .flex_1()
                            .min_h(px(row_min))
                            .gap(super::theme::spx(8.));
                        for (col_idx, name) in group.iter().enumerate() {
                            let slot = row_idx * cols + col_idx;
                            row = row.child(self.engine_tile(gpu, slot, name, cx));
                        }
                        for _ in group.len()..cols {
                            row = row.child(div().flex_1().min_w_0());
                        }
                        container = container.child(row);
                    }
                }
                container
            }
            EngineLayout::Focus => {
                if shown.len() <= 1 {
                    let name = shown.first().map(String::as_str).unwrap_or("3D");
                    column()
                        .flex_shrink_0()
                        .h(px(engine_area_h))
                        .child(self.engine_tile(gpu, 0, name, cx))
                } else {
                    let right_count = shown.len() - 1;
                    let right_cols = if shown.len() <= 4 { 1 } else { 2 };
                    let right_rows = right_count.div_ceil(right_cols);
                    let min_right_row = 84.0;
                    let total_h = engine_area_h.max(
                        right_rows as f32 * min_right_row
                            + right_rows.saturating_sub(1) as f32 * 8.0,
                    );
                    let mut right_col = column()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .gap(super::theme::spx(8.));
                    if right_cols == 1 {
                        for (offset, name) in shown[1..].iter().enumerate() {
                            right_col = right_col.child(
                                div()
                                    .flex_1()
                                    .min_h(px(min_right_row))
                                    .child(self.engine_tile(gpu, offset + 1, name, cx)),
                            );
                        }
                    } else {
                        for (row_idx, group) in shown[1..].chunks(2).enumerate() {
                            let mut row = div()
                                .flex()
                                .flex_1()
                                .min_h(px(min_right_row))
                                .gap(super::theme::spx(8.));
                            for (col_idx, name) in group.iter().enumerate() {
                                let slot = 1 + row_idx * 2 + col_idx;
                                row = row.child(self.engine_tile(gpu, slot, name, cx));
                            }
                            if group.len() < 2 {
                                row = row.child(div().flex_1().min_w_0());
                            }
                            right_col = right_col.child(row);
                        }
                    }
                    div()
                        .flex()
                        .flex_shrink_0()
                        .h(px(total_h))
                        .gap(super::theme::spx(8.))
                        .child(
                            div()
                                .w(relative(0.62))
                                .min_w_0()
                                .h_full()
                                .child(self.engine_tile(gpu, 0, &shown[0], cx)),
                        )
                        .child(right_col)
                }
            }
            EngineLayout::Rows => {
                if shown.len() <= 1 {
                    let name = shown.first().map(String::as_str).unwrap_or("3D");
                    column()
                        .flex_shrink_0()
                        .h(px(engine_area_h))
                        .child(self.engine_tile(gpu, 0, name, cx))
                } else {
                    let mut list = column().flex_shrink_0().gap(super::theme::spx(8.));
                    for (slot, name) in shown.iter().enumerate() {
                        list = list.child(
                            div()
                                .h(super::theme::spx(110.))
                                .flex_shrink_0()
                                .child(self.engine_tile(gpu, slot, name, cx)),
                        );
                    }
                    list
                }
            }
        };

        let splitter = horizontal()
            .id("gpu-share-splitter")
            .group("gpu-splitter")
            .h(px(SPLITTER_HEIGHT))
            .flex_shrink_0()
            .justify_center()
            .cursor_row_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                    if event.click_count >= 2 {
                        this.gpu_ui.engine_share = SHARE_DEFAULT;
                        this.gpu_ui.dragging = None;
                    } else {
                        this.gpu_ui.dragging = Some((event.position.y, this.gpu_ui.engine_share));
                        this.gpu_ui.menu = None;
                        this.gpu_ui.hover = None;
                    }
                    cx.notify();
                }),
            )
            .on_click(cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
                if event.click_count() >= 2 {
                    this.gpu_ui.engine_share = SHARE_DEFAULT;
                    this.gpu_ui.dragging = None;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .w(super::theme::spx(36.))
                    .h(super::theme::spx(4.))
                    .rounded_full()
                    .bg(rgb(p.edge_strong))
                    .group_hover("gpu-splitter", move |d| d.bg(rgb(p.edge_hover))),
            );

        let history = self.gpus.get(&gpu.id);
        let dedicated_values: Vec<Option<f64>> = history
            .map(|items| {
                items
                    .iter()
                    .map(|p| p.dedicated_used.map(|v| v as f64))
                    .collect()
            })
            .unwrap_or_default();
        let shared_values: Vec<Option<f64>> = history
            .map(|items| {
                items
                    .iter()
                    .map(|p| p.shared_used.map(|v| v as f64))
                    .collect()
            })
            .unwrap_or_default();
        let dedicated_chart = self.gpu_memory_chart(
            "gpu-dedicated-memory",
            label(&g["dedicatedMemory"]),
            gpu.dedicated_total,
            dedicated_values,
            true,
            cx,
        );
        let shared_chart = self.gpu_memory_chart(
            "gpu-shared-memory",
            label(&g["sharedMemory"]),
            gpu.shared_total,
            shared_values,
            false,
            cx,
        );
        let memory_pair = if width < 780.0 {
            column()
                .flex_shrink_0()
                .gap_4()
                .child(div().h(px(memory_area_h.max(120.))).child(dedicated_chart))
                .child(div().h(px(memory_area_h.max(120.))).child(shared_chart))
        } else {
            div()
                .flex()
                .flex_shrink_0()
                .h(px(memory_area_h))
                .gap_4()
                .child(dedicated_chart)
                .child(shared_chart)
        };

        page = page
            .child(
                column()
                    .flex_shrink_0()
                    .gap_1()
                    .child(engine_header)
                    .child(engine_area),
            )
            .child(splitter)
            .child(memory_pair);

        // Bottom KPI stats (left) & spec list (right)
        let util_text = gpu
            .point
            .util
            .map_or_else(|| "—".into(), |v| format!("{v:.0}"));
        let util_unit = if gpu.point.util.is_some() { "%" } else { "" };
        let util_source = match gpu.util_source {
            UtilSource::Process => label(&g["utilSource"]["process"]),
            UtilSource::Nvml => label(&g["utilSource"]["nvml"]),
            UtilSource::Driver => {
                if gpu.driver.is_empty() {
                    "Linux DRM".into()
                } else {
                    format!("Linux {}", gpu.driver)
                }
            }
        };
        let util_hint = label(&g["utilizationHint"]);
        let mut stats: Vec<gpui::AnyElement> = vec![
            kpi(
                label(&g["utilization"]),
                util_text,
                util_unit,
                Some(util_source),
            )
            .id("gpu-stat-util")
            .tooltip(move |_, cx| cx.new(|_| HintTip(util_hint.clone())).into())
            .into_any_element(),
        ];
        if gpu.dedicated_total > 0 || gpu.point.dedicated_used.is_some() {
            let (value, unit) = memory_kpi_text(gpu.point.dedicated_used, gpu.dedicated_total);
            stats.push(kpi(label(&g["dedicatedMemory"]), value, unit, None).into_any_element());
        }
        if gpu.shared_total > 0 || gpu.point.shared_used.is_some() {
            let (value, unit) = memory_kpi_text(gpu.point.shared_used, gpu.shared_total);
            stats.push(kpi(label(&g["sharedMemory"]), value, unit, None).into_any_element());
        }
        if let Some(t) = gpu.temperature {
            stats.push(
                kpi(label(&g["temperature"]), format!("{t:.0}"), "°C", None).into_any_element(),
            );
        }
        if let Some(rpm) = gpu.fan_rpm {
            stats.push(
                kpi(
                    label(&g["fan"]),
                    super::columns::count(rpm as u64),
                    "RPM",
                    None,
                )
                .into_any_element(),
            );
        }
        if let Some(mhz) = gpu.clock_mhz {
            stats.push(kpi(label(&g["coreClock"]), clock_mhz(mhz), "MHz", None).into_any_element());
        }
        if let Some(mhz) = gpu.memory_clock_mhz {
            stats.push(
                kpi(label(&g["memoryClock"]), clock_mhz(mhz), "MHz", None).into_any_element(),
            );
        }
        if let Some(mv) = gpu.voltage_mv {
            stats.push(
                kpi(
                    label(&g["coreVoltage"]),
                    format!("{:.3}", mv as f64 / 1000.),
                    "V",
                    None,
                )
                .into_any_element(),
            );
        }
        if let Some(w) = gpu.board_power {
            stats.push(kpi(label(&g["power"]), watts(w), "W", None).into_any_element());
        } else if let Some(pct) = gpu.power_percent {
            stats.push(
                kpi(label(&g["power"]), format!("{pct:.0}"), "% TDP", None).into_any_element(),
            );
        }

        let stat_cols = if width >= 1120.0 {
            4
        } else if width >= 920.0 {
            3
        } else {
            2
        };
        let mut kpi_grid = column().gap(super::theme::spx(10.));
        let mut stats_iter = stats.into_iter().peekable();
        while stats_iter.peek().is_some() {
            let mut row = div().flex().gap_4();
            let mut count = 0;
            for _ in 0..stat_cols {
                if let Some(item) = stats_iter.next() {
                    row = row.child(item);
                    count += 1;
                }
            }
            for _ in count..stat_cols {
                row = row.child(div().flex_1().min_w_0());
            }
            kpi_grid = kpi_grid.child(row);
        }

        let mut spec = column().flex_1().min_w_0();
        if gpu.low_power {
            let hint = label(&g["lowPowerHint"]);
            spec = spec.child(spec_pair(
                label(&g["powerState"]),
                div()
                    .id("gpu-power-state")
                    .child(label(&g["lowPower"]))
                    .tooltip(move |_, cx| cx.new(|_| HintTip(hint.clone())).into())
                    .into_any_element(),
            ));
        }
        if let Some(src) = &gpu.power_source {
            let src_label = if src == crate::gpu::NVML_BOARD_KEY {
                label(&g["nvmlBoard"])
            } else {
                src.clone()
            };
            spec = spec.child(spec_pair(
                label(&g["powerSource"]),
                div().child(src_label).into_any_element(),
            ));
        }
        spec = spec.child(spec_pair(
            label(&g["driverVersion"]),
            div()
                .child(
                    gpu.driver_version
                        .clone()
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "—".into()),
                )
                .into_any_element(),
        ));
        spec = spec.child(spec_pair(
            label(&g["driverDate"]),
            div()
                .child(
                    gpu.driver_date
                        .clone()
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "—".into()),
                )
                .into_any_element(),
        ));
        if let Some((api_label, api_val)) = &gpu.graphics_api {
            let resolved_label = if api_label == crate::gpu::VULKAN_VERSION_KEY {
                label(&g["vulkanVersion"])
            } else {
                api_label.clone()
            };
            spec = spec.child(spec_pair(
                resolved_label,
                div().child(api_val.clone()).into_any_element(),
            ));
        }
        if let Some(limit) = gpu.board_power_limit.filter(|v| *v > 0.0) {
            spec = spec.child(spec_pair(
                label(&g["powerLimit"]),
                div()
                    .child(format!("{} W", watts(limit)))
                    .into_any_element(),
            ));
        }
        if let Some(max_t) = gpu.temperature_max.filter(|v| *v > 0.0) {
            spec = spec.child(spec_pair(
                label(&g["maxTemperature"]),
                div().child(format!("{max_t:.0} °C")).into_any_element(),
            ));
        }
        if !gpu.engines.is_empty() {
            spec = spec.child(spec_pair(
                label(&g["engines"]),
                div()
                    .child(gpu.engines.len().to_string())
                    .into_any_element(),
            ));
        }
        if let Some(max_clk) = gpu.clock_max_mhz.filter(|v| *v > 0.0) {
            spec = spec.child(spec_pair(
                label(&g["maxCoreClock"]),
                div()
                    .child(format!("{} MHz", clock_mhz(max_clk)))
                    .into_any_element(),
            ));
        }

        let bottom = if width < 920.0 {
            column().flex_shrink_0().gap_6().child(kpi_grid).child(spec)
        } else {
            div()
                .flex()
                .flex_shrink_0()
                .items_start()
                .gap_6()
                .child(div().w(relative(0.55)).min_w_0().child(kpi_grid))
                .child(spec)
        };

        page.child(bottom)
    }

    fn policy_row(&self, policy: &Policy) -> gpui::AnyElement {
        let p = super::theme::palette();
        let g = &self.perf["gpu"];
        let title_key = if policy.last_interval {
            "lastPolicy"
        } else {
            "policy"
        };
        let text = policy_text(policy, &self.perf, &self.common);
        let source = policy.source.to_owned();
        horizontal()
            .id("gpu-policy-row")
            .flex_wrap()
            .gap_2()
            .text_size(super::theme::fpx(12.))
            .tooltip(move |_, cx| cx.new(|_| HintTip(source.clone())).into())
            .child(div().text_color(rgb(p.muted)).child(label(&g[title_key])))
            .child(div().min_w_0().text_color(rgb(p.ink)).child(text))
            .into_any_element()
    }

    fn gpu_details(&self, gpu: &Gpu, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let p = super::theme::palette();
        let pink = p.colors[4];
        let outline = gpu_plot_outline();
        let g = &self.perf["gpu"];
        if gpu.low_power {
            return column().flex_shrink_0().child(
                div()
                    .text_size(super::theme::fpx(12.))
                    .text_color(rgb(p.muted))
                    .child(label(&g["lowPowerHint"])),
            );
        }

        let d = &gpu.details;
        let width = (f32::from(window.viewport_size().width) - 362.0).max(200.0);
        let mut cards: Vec<gpui::AnyElement> = Vec::new();
        let mut policy_row = d.policy.as_ref().map(|p| self.policy_row(p));

        // Card 1: 显卡传感器
        let mut stats = Vec::new();
        for (key, value, digits, unit) in [
            (
                "coreClock",
                gpu.clock_mhz.filter(|_| d.effective_mhz.is_some()),
                1usize,
                "MHz",
            ),
            ("effective", d.effective_mhz, 1, "MHz"),
            ("vramVoltage", d.memory_mv.map(|mv| mv / 1000.0), 3, "V"),
            ("activity", d.memory_activity, 1, "%"),
            ("readBandwidth", d.read_gbps, 2, "GB/s"),
            ("writeBandwidth", d.write_gbps, 2, "GB/s"),
        ] {
            if let Some(v) = value {
                let formatted = match digits {
                    3 => format!("{v:.3}"),
                    2 => format!("{v:.2}"),
                    _ => format!("{v:.1}"),
                };
                stats.push(sensor_reading(label(&g[key]), formatted, unit));
            }
        }
        if !stats.is_empty() {
            let body = column()
                .gap(super::theme::spx(12.))
                .child(detail_grid(stats, width))
                .children(policy_row.take());
            cards.push(
                detail_card(label(&g["sensors"]), d.source.map(str::to_owned))
                    .child(body)
                    .into_any_element(),
            );
        }

        // Card 2: 温度与风扇
        let mut thermal = Vec::new();
        for (key, temp) in [
            (
                "temperature",
                gpu.temperature
                    .filter(|_| d.hotspot_c.is_some() || d.thermal_margin_c.is_some()),
            ),
            ("hotspot", d.hotspot_c),
            ("vramTemp", d.memory_c),
            ("coreVr", d.core_vr_c),
            ("memoryVr", d.memory_vr_c),
            ("socVr", d.soc_vr_c),
            ("thermalMargin", d.thermal_margin_c),
        ] {
            if let Some(v) = temp {
                thermal.push(sensor_reading(label(&g[key]), format!("{v:.1}"), "°C"));
            }
        }
        if let Some(rpm) = gpu.fan_rpm.filter(|_| d.fan_percent.is_some()) {
            thermal.push(sensor_reading(
                label(&g["fan"]),
                super::columns::count(rpm as u64),
                "RPM",
            ));
        }
        if let Some(pct) = d.fan_percent {
            thermal.push(sensor_reading(
                label(&g["fanRatio"]),
                format!("{pct:.0}"),
                "%",
            ));
        }
        if !thermal.is_empty() {
            let title = if d.fan_percent.is_some() {
                label(&g["thermal"])
            } else {
                label(&self.common["resource"]["temperature"])
            };
            let body = column()
                .gap(super::theme::spx(12.))
                .child(detail_grid(thermal, width))
                .children(policy_row.take());
            cards.push(detail_card(title, None).child(body).into_any_element());
        }

        // Card 3: 功耗曲线
        if gpu.board_power.is_some() || d.average_watts.is_some() || d.instant_watts.is_some() {
            let history = self.gpus.get(&gpu.id);
            let primary: Option<(String, Vec<Option<f64>>, f64)> = if let Some(v) = d.average_watts
            {
                let series = history
                    .map(|items| items.iter().map(|p| p.average_watts).collect())
                    .unwrap_or_default();
                Some((label(&g["average"]), series, v))
            } else if d.instant_watts.is_none()
                && let Some(v) = gpu.board_power
            {
                let series = history
                    .map(|items| items.iter().map(|p| p.board_power).collect())
                    .unwrap_or_default();
                Some((label(&g["power"]), series, v))
            } else {
                None
            };
            let secondary: Option<(String, Vec<Option<f64>>, f64)> = d.instant_watts.map(|v| {
                let series = history
                    .map(|items| items.iter().map(|p| p.instant_watts).collect())
                    .unwrap_or_default();
                (label(&g["instant"]), series, v)
            });

            let peak = primary
                .iter()
                .flat_map(|(_, s, cur)| s.iter().flatten().copied().chain(std::iter::once(*cur)))
                .chain(secondary.iter().flat_map(|(_, s, cur)| {
                    s.iter().flatten().copied().chain(std::iter::once(*cur))
                }))
                .fold(0.0_f64, f64::max);
            let ceiling = power_ceiling(peak);

            let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
            let area = bounds.clone();
            let mut plot = div()
                .id("gpu-detail-power")
                .relative()
                .h(super::theme::spx(156.))
                .rounded_sm()
                .border_1()
                .border_color(rgb(outline))
                .bg(rgb(p.panel))
                .on_mouse_move(
                    cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                        let b = area.get();
                        if b.size.width <= px(0.) {
                            return;
                        }
                        let plot_w = f32::from(b.size.width);
                        let slot = (((event.position.x - b.origin.x) / b.size.width) * 59.)
                            .round()
                            .clamp(0., 59.) as usize;
                        let next = Some(GpuHover::Power { slot, plot_w });
                        if this.gpu_ui.hover != next {
                            this.gpu_ui.hover = next;
                            cx.notify();
                        }
                    }),
                )
                .on_hover(cx.listener(|this, over: &bool, _, cx| {
                    if !over && matches!(this.gpu_ui.hover, Some(GpuHover::Power { .. })) {
                        this.gpu_ui.hover = None;
                        cx.notify();
                    }
                }))
                .child(
                    gpui::canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                        .absolute()
                        .inset_0(),
                );

            let mut grid_drawn = false;
            let fill_alpha = if super::theme::is_dark() { 0x1a } else { 0x0e };
            if let Some((_, ref series, _)) = primary {
                plot = plot.child(chart_filled(
                    series.clone(),
                    pink,
                    ceiling,
                    !grid_drawn,
                    false,
                    fill_alpha,
                ));
                grid_drawn = true;
            }
            if let Some((_, ref series, _)) = secondary {
                let dashed = primary.is_some();
                plot = plot.child(div().absolute().inset_0().child(chart_filled(
                    series.clone(),
                    pink,
                    ceiling,
                    !grid_drawn,
                    dashed,
                    if dashed { 0x00 } else { fill_alpha },
                )));
            }

            if let Some(GpuHover::Power { slot, plot_w }) = self.gpu_ui.hover {
                let at_slot = |series: &[Option<f64>]| -> Option<f64> {
                    let idx = slot.checked_sub(60usize.saturating_sub(series.len()))?;
                    series.get(idx).copied().flatten()
                };
                let p_val = primary.as_ref().and_then(|(_, s, _)| at_slot(s));
                let s_val = secondary.as_ref().and_then(|(_, s, _)| at_slot(s));
                if p_val.is_some() || s_val.is_some() {
                    let x = slot as f32 / 59.;
                    let tip_w = 174. * super::theme::ui_scale();
                    let tip_left = clamped_tip_left(x, plot_w, tip_w);
                    plot = plot.child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(relative(x))
                            .w(px(1.))
                            .bg(rgb(p.edge_strong)),
                    );
                    for val in [p_val, s_val].into_iter().flatten() {
                        let y = 1. - (val / ceiling).clamp(0., 1.) as f32;
                        plot = plot.child(
                            div()
                                .absolute()
                                .left(relative(x))
                                .top(relative(y))
                                .ml(super::theme::spx(-3.5))
                                .mt(super::theme::spx(-3.5))
                                .size(super::theme::spx(7.))
                                .rounded_full()
                                .bg(rgb(pink))
                                .border_1()
                                .border_color(rgb(p.card)),
                        );
                    }
                    let mut tip = column()
                        .absolute()
                        .top(super::theme::spx(8.))
                        .left(px(tip_left))
                        .w(px(tip_w))
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(p.edge))
                        .bg(rgb(p.menu_bg))
                        .px(super::theme::spx(9.))
                        .py(super::theme::spx(6.))
                        .gap(super::theme::spx(3.))
                        .text_size(super::theme::fpx(11.))
                        .text_color(rgb(p.muted))
                        .child(self.ago_label(slot));
                    if let (Some((name, _, _)), Some(v)) = (&primary, p_val) {
                        tip = tip.child(
                            horizontal()
                                .gap_2()
                                .child(swatch(false, pink))
                                .child(div().flex_1().truncate().child(name.clone()))
                                .child(
                                    div()
                                        .text_color(rgb(p.ink))
                                        .whitespace_nowrap()
                                        .child(format!("{} W", watts(v))),
                                ),
                        );
                    }
                    if let (Some((name, _, _)), Some(v)) = (&secondary, s_val) {
                        tip = tip.child(
                            horizontal()
                                .gap_2()
                                .child(swatch(primary.is_some(), pink))
                                .child(div().flex_1().truncate().child(name.clone()))
                                .child(
                                    div()
                                        .text_color(rgb(p.ink))
                                        .whitespace_nowrap()
                                        .child(format!("{} W", watts(v))),
                                ),
                        );
                    }
                    plot = plot.child(tip);
                }
            }

            let show_legend = d.average_watts.is_some() || d.instant_watts.is_some();
            let mut legend = horizontal()
                .gap_4()
                .text_size(super::theme::fpx(11.))
                .text_color(rgb(p.muted));
            if let Some((name, _, cur)) = &primary {
                legend = legend.child(
                    horizontal()
                        .gap(super::theme::spx(6.))
                        .child(swatch(false, pink))
                        .child(format!("{name}  {} W", watts(*cur))),
                );
            }
            if let Some((name, _, cur)) = &secondary {
                legend = legend.child(
                    horizontal()
                        .gap(super::theme::spx(6.))
                        .child(swatch(primary.is_some(), pink))
                        .child(format!("{name}  {} W", watts(*cur))),
                );
            }

            let chart_block = column()
                .gap(super::theme::spx(4.))
                .text_size(super::theme::fpx(11.))
                .text_color(rgb(p.muted))
                .child(horizontal().justify_end().child(format!("{ceiling:.0} W")))
                .child(plot)
                .child(horizontal().justify_between().child(self.span()).child("0"))
                .when(show_legend, |c| c.child(legend.mt(super::theme::spx(2.))));

            cards.push(
                detail_card(label(&self.perf["cpu"]["charts"]["power"]), None)
                    .child(
                        column()
                            .gap(super::theme::spx(10.))
                            .child(chart_block)
                            .children(policy_row.take()),
                    )
                    .into_any_element(),
            );
        }

        // Standalone policy card if not yet consumed
        if let Some(row) = policy_row {
            cards.push(
                column()
                    .flex_shrink_0()
                    .bg(gpui::rgba(p.card_subtle_rgba))
                    .border_1()
                    .border_color(rgb(p.edge))
                    .rounded_lg()
                    .p(super::theme::spx(16.))
                    .child(row)
                    .into_any_element(),
            );
        }

        // Card 4: PCIe 链路
        let mut link = Vec::new();
        if let Some(text) = pcie_link_text(d.pcie_gen, d.pcie_lanes) {
            link.push(sensor_reading(label(&g["link"]), text, ""));
        }
        if let Some(kb) = d.pcie_tx_kbps {
            link.push(sensor_reading(
                label(&self.perf["network"]["send"]),
                super::columns::count(kb),
                "KB/s",
            ));
        }
        if let Some(kb) = d.pcie_rx_kbps {
            link.push(sensor_reading(
                label(&self.perf["network"]["receive"]),
                super::columns::count(kb),
                "KB/s",
            ));
        }
        if let Some(replays) = d.pcie_replays {
            link.push(sensor_reading(
                label(&g["replays"]),
                super::columns::count(replays),
                "",
            ));
        }
        if !link.is_empty() {
            let summary = (d.pcie_tx_kbps.is_some() || d.pcie_rx_kbps.is_some())
                .then(|| label(&g["pcieWindow"]));
            cards.push(
                detail_card(label(&g["pcie"]), summary)
                    .child(detail_grid(link, width))
                    .into_any_element(),
            );
        }

        if cards.is_empty() {
            return column().flex_shrink_0().child(
                div()
                    .text_size(super::theme::fpx(12.))
                    .text_color(rgb(p.muted))
                    .child(label(&g["noSensors"])),
            );
        }

        column().flex_shrink_0().gap_3().children(cards)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn smart_display_picks_busy_or_falls_back_to_first() {
        let engines = names(&["3D", "Copy", "Video Decode", "Compute"]);
        assert_eq!(shown_engines(&engines, None, |_| false), names(&["3D"]));
        assert_eq!(
            shown_engines(&engines, None, |e| e == "Copy" || e == "Compute"),
            names(&["Copy", "Compute"])
        );

        let manual = with_count(&engines, None, 2, &names(&["3D"]));
        assert!(!manual.smart);
        assert_eq!(manual.count, Some(2));
        assert_eq!(
            shown_engines(&engines, Some(&manual), |_| false),
            names(&["3D", "Copy"])
        );
    }

    #[test]
    fn with_engine_replaces_or_swaps_slots_and_disables_smart() {
        let engines = names(&["3D", "Copy", "Video Decode", "Compute"]);
        // Starting from smart mode with ["3D"] on screen, picking "Copy" at slot 0 switches off smart.
        let picked = with_engine(&engines, None, 0, "Copy", &names(&["3D"]));
        assert!(!picked.smart);
        assert_eq!(picked.count, Some(1));
        assert_eq!(
            shown_engines(&engines, Some(&picked), |_| false),
            names(&["Copy"])
        );

        // With 2 charts shown (["3D", "Copy"]), picking "Copy" in slot 0 swaps them.
        let two = with_count(&engines, None, 2, &names(&["3D", "Copy"]));
        let swapped = with_engine(&engines, Some(&two), 0, "Copy", &names(&["3D", "Copy"]));
        assert_eq!(&swapped.order[..2], &names(&["Copy", "3D"])[..]);

        // Picking an unshown engine ("Compute") in slot 1 replaces slot 1 and pushes "Copy" past shown.
        let replaced = with_engine(&engines, Some(&two), 1, "Compute", &names(&["3D", "Copy"]));
        assert_eq!(&replaced.order[..3], &names(&["3D", "Compute", "Copy"])[..]);
    }

    #[test]
    fn grid_and_detail_column_counts_adapt_to_viewport() {
        assert_eq!(grid_columns(1, 800.0), 1);
        assert_eq!(grid_columns(2, 800.0), 2);
        assert_eq!(grid_columns(4, 1400.0), 2);
        assert_eq!(grid_columns(5, 900.0), 2);
        assert_eq!(grid_columns(5, 1100.0), 3);
        assert_eq!(grid_columns(8, 900.0), 2);
        assert_eq!(grid_columns(8, 1100.0), 3);
        assert_eq!(grid_columns(8, 1300.0), 4);

        assert_eq!(detail_columns(6, 780.0), 3);
        assert_eq!(detail_columns(3, 950.0), 3);
        assert_eq!(detail_columns(6, 250.0), 1);
    }

    #[test]
    fn policy_keys_handles_empty_and_populated_reasons() {
        let empty = Policy {
            last_interval: false,
            source: "NVIDIA NVML",
            reasons: Vec::new(),
        };
        assert!(policy_keys(&empty).is_empty());

        let populated = Policy {
            last_interval: true,
            source: "AMD gpu_metrics",
            reasons: vec!["power", "thermal", "current", "idle", "otherPolicy"],
        };
        assert_eq!(
            policy_keys(&populated),
            vec![
                "cpu.limits.power",
                "cpu.limits.thermal",
                "cpu.limits.current",
                "gpu.idle",
                "gpu.otherPolicy",
            ]
        );
    }

    #[test]
    fn engine_history_and_smart_display_align_by_name_across_reordering() {
        use crate::gpu::Point;

        let p0 = Point {
            engines: BTreeMap::from([("3D".into(), 10.0)]),
            ..Default::default()
        };
        let p1 = Point {
            engines: BTreeMap::from([("Copy".into(), 50.0), ("3D".into(), 20.0)]),
            ..Default::default()
        };
        let p2 = Point {
            engines: BTreeMap::from([
                ("Video Decode".into(), 0.2),
                ("Copy".into(), 0.0),
                ("Compute".into(), 0.5),
            ]),
            ..Default::default()
        };
        let history = vec![p0, p1, p2];

        // Current sample has engines in a different order and missing "3D" in current point.engines
        let mut gpu = Gpu::default();
        gpu.id = "0000:09:00.0".into();
        gpu.engines = names(&["3D", "Compute", "Copy", "Video Decode"]);
        gpu.point = Point {
            engines: BTreeMap::from([("Compute".into(), 0.4), ("Copy".into(), 0.0)]),
            ..Default::default()
        };

        assert_eq!(
            engine_history_values(Some(&history), "3D"),
            vec![Some(10.0), Some(20.0), None]
        );
        assert_eq!(
            engine_history_values(Some(&history), "Copy"),
            vec![None, Some(50.0), Some(0.0)]
        );
        assert_eq!(
            engine_history_values(Some(&history), "Video Decode"),
            vec![None, None, Some(0.2)]
        );

        assert!(engine_is_busy_in(&gpu, Some(&history), "3D"));
        assert!(engine_is_busy_in(&gpu, Some(&history), "Copy"));
        assert!(!engine_is_busy_in(&gpu, Some(&history), "Video Decode"));
        assert!(!engine_is_busy_in(&gpu, Some(&history), "Compute"));

        assert_eq!(
            shown_engines(&gpu.engines, None, |name| engine_is_busy_in(
                &gpu,
                Some(&history),
                name
            )),
            names(&["3D", "Copy"])
        );
    }

    #[test]
    fn memory_kpi_and_hover_tip_clamp_handle_edge_cases() {
        assert_eq!(memory_kpi_text(None, 8 * 1_073_741_824), ("—".into(), ""));
        assert_eq!(
            memory_kpi_text(Some(2 * 1_073_741_824), 0),
            ("2.0".into(), "GB")
        );
        assert_eq!(
            memory_kpi_text(Some(2 * 1_073_741_824), 8 * 1_073_741_824),
            ("2.0 / 8.0".into(), "GB")
        );

        // Narrow tile: tooltip stays within [4, max(4, plot_w - tip_w - 4)]
        assert_eq!(clamped_tip_left(0.95, 160.0, 118.0), 26.0);
        assert_eq!(clamped_tip_left(0.95, 100.0, 118.0), 4.0);
        assert_eq!(clamped_tip_left(0.0, 200.0, 118.0), 8.0);
    }

    #[test]
    fn expand_for_layout_expands_only_when_single_chart_shown_on_multi_engine_gpu() {
        let engines = names(&["3D", "Compute", "Copy", "Video Decode"]);

        // Smart display showing only 1 engine expands to all engines, keeping current engine first
        let expanded = expand_for_layout(&engines, None, &names(&["Copy"])).expect("should expand");
        assert!(!expanded.smart);
        assert_eq!(expanded.count, None);
        assert_eq!(
            expanded.order,
            names(&["Copy", "3D", "Compute", "Video Decode"])
        );

        // Already showing 2+ engines preserves user's count / smart setting
        assert_eq!(
            expand_for_layout(&engines, None, &names(&["3D", "Compute"])),
            None
        );

        // Single-engine GPU never expands
        assert_eq!(
            expand_for_layout(&names(&["3D"]), None, &names(&["3D"])),
            None
        );
    }
}
