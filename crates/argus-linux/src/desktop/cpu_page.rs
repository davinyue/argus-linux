use super::*;
use gpui::{Bounds, MouseButton, Pixels, Point, point};
use std::{cell::Cell, collections::BTreeMap, rc::Rc};

#[derive(Default)]
pub(super) struct CpuPage {
    pub scroll: gpui::ScrollHandle,
    pub menu: Option<Point<Pixels>>,
    multi: bool,
    hide_kernel: bool,
    hover: Option<(usize, usize)>,
    series: BTreeMap<usize, Vec<[Option<f64>; 2]>>,
    pub thermal: Vec<[Option<f64>; 3]>,
}
impl CpuPage {
    pub fn clear(&mut self) {
        self.series.clear();
        self.thermal.clear();
        self.hover = None;
    }
    pub fn record(&mut self, h: &crate::hardware::Hardware) {
        let cpu = &h.telemetry;
        self.series.retain(|id, _| cpu.logical.contains_key(id));
        for (&id, t) in &cpu.logical {
            let items = self.series.entry(id).or_default();
            items.push([t.busy, t.kernel]);
            if items.len() > 60 {
                items.remove(0);
            }
        }
        let parse = |s: &str| s.split_whitespace().next()?.parse::<f64>().ok();
        self.thermal
            .push([parse(&h.temperature), parse(&h.watts), cpu.power[1]]);
        if self.thermal.len() > 60 {
            self.thermal.remove(0);
        }
    }
}
fn compact(n: Option<f64>) -> String {
    n.map_or_else(|| "—".into(), |v| format!("{v:.0}%"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn window_tracks_logical_ids_and_missing_sensors() {
        let mut h = crate::hardware::Hardware::default();
        let mut page = CpuPage::default();
        for i in 0..65 {
            h.telemetry.logical.entry(9).or_default().busy = Some(i as f64);
            page.record(&h);
        }
        assert_eq!(page.series[&9].len(), 60);
        assert_eq!(page.series[&9][0], [Some(5.), None]);
        assert_eq!(page.thermal, vec![[None; 3]; 60]);
        h.telemetry.logical.clear();
        page.record(&h);
        assert!(page.series.is_empty());
        page.clear();
        assert!(page.thermal.is_empty());
    }
}
fn field(k: String, v: String) -> gpui::Div {
    let p = super::theme::palette();
    horizontal()
        .text_size(super::theme::fpx(12.))
        .min_h(super::theme::spx(24.))
        .child(
            div()
                .w(super::theme::spx(100.))
                .text_color(rgb(p.muted))
                .child(k),
        )
        .child(div().text_color(rgb(p.ink)).child(v))
}
impl Monitor {
    pub(super) fn span(&self) -> String {
        label(&self.perf["span"]["seconds"]).replace("{count}", &(60 * self.interval).to_string())
    }
    pub(super) fn cpu_menu(&self, pos: Point<Pixels>, cx: &mut Context<Self>) -> impl IntoElement {
        let p = super::theme::palette();
        let c = &self.perf["cpu"];
        column()
            .absolute()
            .top(pos.y)
            .left(pos.x)
            .w(super::theme::spx(220.))
            .p(super::theme::spx(4.))
            .occlude()
            .bg(rgb(p.menu_bg))
            .border_1()
            .border_color(rgb(p.edge_strong))
            .rounded_lg()
            .shadow_md()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.cpu_ui.menu = None;
                cx.notify();
            }))
            .children(
                [
                    (&c["view"]["overall"], !self.cpu_ui.multi),
                    (&c["view"]["logical"], self.cpu_ui.multi),
                    (&c["showKernelTime"], !self.cpu_ui.hide_kernel),
                ]
                .into_iter()
                .enumerate()
                .map(|(i, (title, checked))| {
                    horizontal()
                        .id(("cpu-mode", i))
                        .when(i == 2, |d| d.border_t_1().border_color(rgb(p.edge)).mt_1())
                        .px(super::theme::spx(12.))
                        .min_h(super::theme::row_height(32.))
                        .rounded_md()
                        .text_size(super::theme::fpx(13.))
                        .text_color(rgb(p.ink))
                        .hover(move |d| d.bg(rgb(p.menu_hover)))
                        .child(div().w(super::theme::spx(24.)).child(if checked {
                            "✓"
                        } else {
                            ""
                        }))
                        .child(label(title))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if i == 2 {
                                this.cpu_ui.hide_kernel = !this.cpu_ui.hide_kernel;
                            } else {
                                this.cpu_ui.multi = i == 1;
                            }
                            this.cpu_ui.menu = None;
                            this.cpu_ui.hover = None;
                            cx.notify();
                        }))
                }),
            )
    }
    fn plot(
        &self,
        id: usize,
        values: Vec<[Option<f64>; 2]>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = super::theme::palette();
        let dark = super::theme::is_dark();
        let outline = if dark { 0x2a5475 } else { 0x86c9f1 };
        let kernel_color = if self.cpu_ui.multi {
            if dark { 0x5cc2f0 } else { 0x76c7ee }
        } else if dark {
            0x7ca6d1
        } else {
            0x7197c0
        };
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let area = bounds.clone();
        let c = &self.perf["cpu"];
        let mut graph = div()
            .id(("usage", id))
            .flex_1()
            .min_h_0()
            .relative()
            .rounded_sm()
            .border_1()
            .border_color(rgb(outline))
            .bg(rgb(p.panel))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &gpui::MouseDownEvent, w, cx| {
                    let size = w.viewport_size();
                    this.cpu_ui.menu = Some(point(
                        event.position.x.min(size.width - px(226.)),
                        event.position.y.min(size.height - px(116.)),
                    ));
                    this.cpu_ui.hover = None;
                    cx.notify();
                }),
            )
            .on_mouse_move(
                cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                    let b = area.get();
                    if b.size.width <= px(0.) || this.cpu_ui.menu.is_some() {
                        return;
                    }
                    let slot = (((event.position.x - b.origin.x) / b.size.width) * 59.)
                        .round()
                        .clamp(0., 59.) as usize;
                    if this.cpu_ui.hover != Some((id, slot)) {
                        this.cpu_ui.hover = Some((id, slot));
                        cx.notify();
                    }
                }),
            )
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if !over && this.cpu_ui.hover.is_some_and(|v| v.0 == id) {
                    this.cpu_ui.hover = None;
                    cx.notify();
                }
            }))
            .child(
                gpui::canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(chart(
                values.iter().map(|v| v[0]).collect(),
                p.colors[0],
                100.,
                true,
            ));
        if !self.cpu_ui.hide_kernel {
            graph = graph.child(div().absolute().inset_0().child(crate::chart::chart_line(
                values.iter().map(|v| v[1]).collect(),
                kernel_color,
                100.,
                false,
                !self.cpu_ui.multi,
                true,
            )));
        }
        if let Some((key, slot)) = self.cpu_ui.hover
            && key == id
            && let Some(index) = slot.checked_sub(60 - values.len())
            && let Some(pair) = values.get(index)
        {
            let x = slot as f32 / 59.;
            graph = graph.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(gpui::relative(x))
                    .w(px(1.))
                    .bg(rgb(p.edge_strong)),
            );
            let mut tip = column()
                .absolute()
                .top(super::theme::spx(5.))
                .when(self.cpu_ui.multi, |d| d.left(super::theme::spx(3.)))
                .when(!self.cpu_ui.multi, |d| {
                    d.left(gpui::relative(x)).ml(super::theme::spx(if x > 0.76 {
                        -110.
                    } else {
                        9.
                    }))
                })
                .w(super::theme::spx(100.))
                .p(super::theme::spx(4.))
                .text_size(super::theme::fpx(11.))
                .line_height(super::theme::fpx(17.))
                .text_color(rgb(p.muted))
                .bg(rgb(p.menu_bg))
                .rounded_md()
                .border_1()
                .border_color(rgb(p.edge))
                .child(label(&self.perf["chart"]["ago"]).replace(
                    "{seconds}",
                    &((59 - slot) as u64 * self.interval).to_string(),
                ));
            for i in 0..if self.cpu_ui.hide_kernel { 1 } else { 2 } {
                if let Some(value) = pair[i] {
                    graph = graph.child(
                        div()
                            .absolute()
                            .left(gpui::relative(x))
                            .top(gpui::relative(1. - value as f32 / 100.))
                            .ml(super::theme::spx(-3.))
                            .mt(super::theme::spx(-3.))
                            .size(super::theme::spx(7.))
                            .rounded_full()
                            .border_1()
                            .border_color(rgb(p.card))
                            .bg(rgb(p.colors[0])),
                    );
                }
                tip = tip.child(
                    horizontal()
                        .justify_between()
                        .child(
                            div()
                                .text_color(rgb(if i == 0 { p.colors[0] } else { kernel_color }))
                                .child(if i == 0 { "━" } else { "┄" }),
                        )
                        .child(label(&c[["total", "kernel"][i]]))
                        .child(div().text_color(rgb(p.ink)).child(compact(pair[i]))),
                );
            }
            graph = graph.child(tip);
        }
        graph
    }
    pub(super) fn cpu_overview(&self, cx: &mut Context<Self>, window: &Window) -> gpui::Div {
        let p = super::theme::palette();
        let dark = super::theme::is_dark();
        let kernel_color = if dark { 0x7ca6d1 } else { 0x7197c0 };
        let h = &self.sample.hw;
        let c = &self.perf["cpu"];
        let width = f32::from(window.viewport_size().width);
        let height = (f32::from(window.viewport_size().height) - 413.).max(230.);
        let mut plots = column()
            .h(px(height))
            .flex_shrink_0()
            .gap(super::theme::spx(6.))
            .text_size(super::theme::fpx(11.));
        if self.cpu_ui.multi {
            let cols = if width >= 1320. {
                8
            } else if width >= 1040. {
                6
            } else {
                4
            };
            let threads: Vec<_> = h.telemetry.logical.iter().collect();
            for group in threads.chunks(cols) {
                let mut row = div()
                    .flex()
                    .flex_1()
                    .min_h(super::theme::spx(91.))
                    .gap(super::theme::spx(6.));
                for &(id, t) in group {
                    let freq = t
                        .mhz
                        .map(|n| format!("{:.2} GHz", n / 1000.))
                        .unwrap_or("—".into());
                    row = row.child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                horizontal()
                                    .gap_2()
                                    .text_color(rgb(p.ink))
                                    .child(id.to_string())
                                    .child(
                                        div()
                                            .flex_1()
                                            .truncate()
                                            .text_color(rgb(p.muted))
                                            .child(freq),
                                    )
                                    .child(compact(t.busy)),
                            )
                            .child(self.plot(
                                *id,
                                self.cpu_ui.series.get(id).cloned().unwrap_or_default(),
                                cx,
                            )),
                    );
                }
                for _ in group.len()..cols {
                    row = row.child(div().flex_1());
                }
                plots = plots.child(row);
            }
            plots = plots.h(px(height.max(threads.len().div_ceil(cols) as f32 * 100.)));
        } else {
            plots = plots
                .text_color(rgb(p.muted))
                .child(
                    horizontal()
                        .justify_between()
                        .child(label(&c["utilizationChart"]))
                        .child("100%"),
                )
                .child(self.plot(
                    usize::MAX,
                    self.history.iter().map(|v| [v[0], v[5]]).collect(),
                    cx,
                ))
                .child(horizontal().justify_between().child(self.span()).child("0"))
                .child(
                    horizontal()
                        .gap_2()
                        .child(div().text_color(rgb(p.colors[0])).child("━━"))
                        .child(label(&c["total"]))
                        .when(!self.cpu_ui.hide_kernel, |d| {
                            d.child(div().text_color(rgb(kernel_color)).child("┄┄"))
                                .child(label(&c["kernelTime"]))
                        }),
                );
        }
        let mut stats = column().flex_1().gap_4();
        let fields = [
            ("utilization", compact(self.sample.cpu)),
            ("speed", h.speed.clone()),
            ("telemetryTemperature", h.temperature.clone()),
            ("power", h.watts.clone()),
            ("processes", self.sample.rows.len().to_string()),
            ("threads", super::columns::count(self.threads())),
            (
                "FD",
                h.handles
                    .parse()
                    .map(super::columns::count)
                    .unwrap_or_else(|_| h.handles.clone()),
            ),
            ("uptime", h.uptime.clone()),
        ];
        for group in fields.chunks(4) {
            stats = stats.child(div().flex().children(group.iter().map(|(k, v)| {
                column()
                    .flex_1()
                    .gap_1()
                    .child(
                        div()
                            .text_color(rgb(p.muted))
                            .text_size(super::theme::fpx(12.))
                            .child(if *k == "FD" {
                                k.to_string()
                            } else {
                                label(&c[*k])
                            }),
                    )
                    .child(
                        div()
                            .text_size(super::theme::fpx(18.))
                            .line_height(super::theme::fpx(23.))
                            .text_color(rgb(p.ink))
                            .child(v.clone()),
                    )
            })));
        }
        let mut spec = column().flex_1().when(width < 1230., |d| d.flex_none());
        for (k, v) in [
            ("baseSpeed", h.base.clone()),
            ("sockets", h.sockets.to_string()),
            ("cores", h.cores.to_string()),
            ("logicalProcessors", h.logical.to_string()),
            (
                "virtualization",
                h.telemetry
                    .flags
                    .iter()
                    .find(|f| *f == "SVM" || *f == "VMX")
                    .cloned()
                    .unwrap_or("—".into()),
            ),
        ] {
            spec = spec.child(field(label(&c[k]), v));
        }
        for (i, v) in h.cache.iter().enumerate() {
            spec = spec.child(field(
                label(&c["cache"]).replace("{level}", &(i + 1).to_string()),
                if *v >= 1024 {
                    format!("{:.1} MiB", *v as f64 / 1024.)
                } else {
                    format!("{v} KiB")
                },
            ));
        }
        column().gap_4().flex_shrink_0().child(plots).child(
            div()
                .flex()
                .gap_4()
                .when(width < 1230., |d| d.flex_col())
                .child(stats)
                .child(spec),
        )
    }
}
