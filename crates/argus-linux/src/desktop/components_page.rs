use super::surface::glyph_colored;
use super::theme;
use super::*;
use crate::components::{self as c, Layout, Metric, Reopen, Settings, Style, tr};
use gpui::MouseButton;

fn key_id(key: &str) -> usize {
    [
        "showTray",
        "keepRunning",
        "desktop",
        "autoSnap",
        "topmost",
        "locked",
        "clickThrough",
        "reopen",
        "background",
        "layout",
        "style",
        "color",
        "opacity",
        "taskbar",
    ]
    .iter()
    .position(|k| *k == key)
    .unwrap_or(0)
}

#[derive(Default)]
pub(super) struct ComponentsUi {
    pub query: String,
    pub(super) section: usize,
    pub(super) scroll: gpui::ScrollHandle,
    drag: Option<(bool, Metric, bool)>,
    pub(super) error: bool,
    color_group: usize,
    pub(super) overlay_error: bool,
    pub(super) label_edit: Option<(Metric, String)>,
    pub(super) label_edit_focused: bool,
    pub(super) taskbar_error: bool,
    task_font_menu: bool,
    task_display_menu: bool,
    task_color_group: usize,
    task_color_for_value: bool,
    pub(super) task_offset_preview: Option<i16>,
    pub(super) task_offset_dragging: bool,
    pub(super) taskbar_panel_edge: Option<c::TaskEdge>,
    pub(super) taskbar_panel_thickness: Option<f32>,
    cached_fonts: Option<Vec<String>>,
    pub(super) cached_screens: Option<Vec<taskbar::Screen>>,
    pub(super) threshold_edit: Option<ThresholdEdit>,
    pub(super) threshold_duration_menu: Option<ThresholdDurationMenu>,
}

impl ComponentsUi {
    pub(super) fn clear_transient(&mut self) {
        self.label_edit = None;
        self.label_edit_focused = false;
        self.task_offset_dragging = false;
        self.task_offset_preview = None;
        self.drag = None;
        self.task_font_menu = false;
        self.task_display_menu = false;
        self.threshold_edit = None;
        self.threshold_duration_menu = None;
    }

    pub(super) fn release_caches(&mut self) {
        self.cached_fonts = None;
    }
}

pub(super) fn notice_banner(text: impl Into<gpui::SharedString>, error: bool) -> gpui::Div {
    let p = theme::palette();
    let (bg, border, fg) = if error {
        (rgb(p.red_bg), p.red_edge, p.red)
    } else {
        (gpui::rgba(p.blue_soft_rgba), p.edge, p.ink)
    };
    div()
        .rounded_md()
        .border_1()
        .border_color(rgb(border))
        .bg(bg)
        .px_3()
        .py_2()
        .text_size(theme::fpx(12.))
        .text_color(rgb(fg))
        .child(text.into())
}

impl Monitor {
    fn sync_tray_alert(&self) {
        let level = match self.threshold_tracker.cpu_usage_severity() {
            crate::thresholds::Severity::Normal => crate::tray::TrayAlertLevel::Normal,
            crate::thresholds::Severity::High => crate::tray::TrayAlertLevel::High,
            crate::thresholds::Severity::Critical => crate::tray::TrayAlertLevel::Critical,
        };
        self.tray.update_alert_level(level);
    }

    pub(super) fn record_components(&mut self) {
        self.component_settings.initialize_devices(&self.sample);
        let readings: std::collections::BTreeMap<_, _> = c::available(&self.sample)
            .into_iter()
            .filter_map(|m| {
                let r = c::reading(&m, &self.sample)?;
                Some((m, r))
            })
            .collect();
        let values = readings.iter().map(|(m, r)| (m.clone(), r.value)).collect();
        self.taskbar_recent.push_back(readings);
        if self.taskbar_recent.len() > 10 {
            self.taskbar_recent.pop_front();
        }
        self.component_history.push_back(values);
        if self.component_history.len() > 60 {
            self.component_history.pop_front();
        }
        self.threshold_tracker.update(
            &self.component_settings.thresholds,
            &self.sample,
            std::time::Instant::now(),
        );
        self.sync_tray_alert();
    }

    pub(super) fn change_components(
        &mut self,
        change: impl FnOnce(&mut Settings),
        cx: &mut Context<Self>,
    ) {
        let tray = self.component_settings.tray;
        let position = self.component_settings.position;
        let taskbar_enabled = self.component_settings.taskbar.enabled;
        change(&mut self.component_settings);
        if position != self.component_settings.position {
            self.overlay_signature.clear();
            self.overlay_position_pending = false;
        }
        if tray != self.component_settings.tray {
            self.tray.set_enabled(self.component_settings.tray);
        }
        if taskbar_enabled != self.component_settings.taskbar.enabled
            || self.components_ui.taskbar_error
        {
            self.taskbar_surface_key.clear();
        }
        if self.components_ui.cached_screens.is_none() && self.component_settings.taskbar.enabled {
            self.components_ui.cached_screens = Some(taskbar::screens(cx));
        }
        self.components_ui.error = self.component_settings.save().is_err();
        self.threshold_tracker.update(
            &self.component_settings.thresholds,
            &self.sample,
            std::time::Instant::now(),
        );
        self.sync_tray_alert();
        self.update_overlay(cx);
        self.update_taskbar(cx);
        cx.notify();
    }

    fn component_card(
        &self,
        key: &str,
        help: Option<&str>,
        content: gpui::AnyElement,
    ) -> gpui::Div {
        let p = theme::palette();
        column()
            .bg(rgb(p.panel))
            .border_1()
            .border_color(rgb(p.edge))
            .rounded_lg()
            .p_3()
            .gap_2()
            .child(
                horizontal()
                    .gap_2()
                    .child(glyph_colored("panel", 18. * theme::ui_scale(), p.blue))
                    .child(
                        column()
                            .flex_1()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(theme::fpx(14.))
                                    .text_color(rgb(p.ink))
                                    .child(tr(key)),
                            )
                            .when_some(help, |d, h| {
                                d.child(
                                    div()
                                        .text_color(rgb(p.muted))
                                        .text_size(theme::fpx(12.))
                                        .child(tr(h)),
                                )
                            }),
                    ),
            )
            .child(content)
    }

    fn toggle_component(
        &self,
        key: &'static str,
        help: Option<&'static str>,
        value: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = theme::palette();
        let (icon_id, icon_color) = if key == "desktop" {
            ("monitor", p.ink)
        } else {
            ("panel", p.blue)
        };
        horizontal()
            .bg(rgb(p.panel))
            .border_1()
            .border_color(rgb(p.edge))
            .rounded_lg()
            .p_3()
            .gap_3()
            .child(glyph_colored(icon_id, 19. * theme::ui_scale(), icon_color))
            .child(
                column()
                    .flex_1()
                    .gap_1()
                    .child(
                        div()
                            .text_size(theme::fpx(13.))
                            .text_color(rgb(p.ink))
                            .child(tr(key)),
                    )
                    .when_some(help, |d, h| {
                        d.child(
                            div()
                                .text_size(theme::fpx(12.))
                                .text_color(rgb(p.muted))
                                .child(tr(h)),
                        )
                    }),
            )
            .child(
                horizontal()
                    .id(("component-toggle", key_id(key)))
                    .gap_2()
                    .cursor_pointer()
                    .child(
                        div()
                            .text_size(theme::fpx(12.))
                            .text_color(rgb(p.muted))
                            .child(tr(if value { "on" } else { "off" })),
                    )
                    .child(
                        horizontal()
                            .w(theme::spx(42.))
                            .h(theme::spx(22.))
                            .px(theme::spx(3.))
                            .rounded_full()
                            .bg(rgb(if value { p.blue } else { p.toggle_off }))
                            .justify_start()
                            .when(value, |d| d.justify_end())
                            .child(
                                div()
                                    .size(theme::spx(16.))
                                    .rounded_full()
                                    .bg(rgb(p.on_accent)),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_components(
                            |s| match key {
                                "showTray" => s.tray = !s.tray,
                                "keepRunning" => s.keep_running = !s.keep_running,
                                "desktop" => s.desktop = !s.desktop,
                                "taskbar" => s.taskbar.enabled = !s.taskbar.enabled,
                                "autoSnap" => s.auto_snap = !s.auto_snap,
                                "topmost" => s.topmost = !s.topmost,
                                "locked" => s.locked = !s.locked,
                                "clickThrough" => s.click_through = !s.click_through,
                                _ => {}
                            },
                            cx,
                        )
                    })),
            )
    }

    fn choice_component(
        &self,
        key: &'static str,
        help: Option<&'static str>,
        choices: Vec<String>,
        selected: usize,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = theme::palette();
        let mut row = horizontal().gap_1();
        for (i, text) in choices.into_iter().enumerate() {
            row = row.child(
                div()
                    .id(("component-choice", key_id(key) * 16 + i))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .border_1()
                    .border_color(rgb(if i == selected { p.blue } else { p.edge }))
                    .bg(if i == selected {
                        gpui::rgba(p.blue_soft_rgba)
                    } else {
                        rgb(p.input_bg)
                    })
                    .text_size(theme::fpx(13.))
                    .text_color(rgb(p.ink))
                    .child(text)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if key == "background"
                            && (this.component_settings.desktop
                                || this.component_settings.taskbar.enabled)
                        {
                            return;
                        }
                        this.change_components(
                            |s| match key {
                                "reopen" => {
                                    s.reopen = [
                                        Reopen::Current,
                                        Reopen::Processes,
                                        Reopen::Performance,
                                        Reopen::Components,
                                    ][i]
                                }
                                "background" => s.background_seconds = [3, 5, 10, 30, 60][i],
                                "layout" => s.layout = [Layout::Panel, Layout::Bar][i],
                                "style" => {
                                    s.style =
                                        [Style::SparkGrid, Style::FillStrip, Style::MicroMeter][i]
                                }
                                "color" => s.custom_colors = i == 1,
                                "opacity" => s.opacity = [30, 40, 50, 60, 70, 80, 90, 100][i],
                                _ => {}
                            },
                            cx,
                        )
                    })),
            );
        }
        horizontal()
            .bg(rgb(p.panel))
            .border_1()
            .border_color(rgb(p.edge))
            .rounded_lg()
            .p_3()
            .gap_3()
            .child(
                column()
                    .flex_1()
                    .gap_1()
                    .child(
                        div()
                            .text_size(theme::fpx(13.))
                            .text_color(rgb(p.ink))
                            .child(tr(key)),
                    )
                    .when_some(help, |d, h| {
                        d.child(
                            div()
                                .text_size(theme::fpx(12.))
                                .text_color(rgb(p.muted))
                                .child(tr(h)),
                        )
                    }),
            )
            .child(row)
    }

    fn style_component(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = theme::palette();
        let oc = overlay::OverlayColors::current();
        let scale = theme::ui_scale();
        let row_h = (theme::fpx(12.) + theme::spx(10.)).max(theme::spx(22.));
        let spark_h = (theme::fpx(12.) + theme::spx(18.)).max(theme::spx(30.));
        let preview_min_h = (row_h * 2. + theme::spx(18.)).max(theme::spx(62.));
        let inner_r = theme::spx(5.);
        let mut previews = horizontal().gap_2();
        let styles = [
            (Style::SparkGrid, "sparkGrid"),
            (Style::FillStrip, "fillStrip"),
            (Style::MicroMeter, "microMeter"),
        ];
        for (i, (style, key)) in styles.into_iter().enumerate() {
            let selected = self.component_settings.style == style;
            let cpu_hist = [10., 16., 12., 18., 13., 15., 13.];
            let mem_hist = [42., 44., 43., 45., 46., 47., 46.];
            let sample_box = match style {
                Style::SparkGrid => {
                    let cell =
                        |label: &str, val: &str, color: u32, hist: &[f64], right_border: bool| {
                            let (r_bl, r_br) = if right_border {
                                (f32::from(inner_r), 0.)
                            } else {
                                (0., f32::from(inner_r))
                            };
                            div()
                                .relative()
                                .overflow_hidden()
                                .flex_1()
                                .min_w_0()
                                .h(spark_h)
                                .px(theme::spx(6.))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(theme::spx(4.))
                                .when(right_border, |d| {
                                    d.rounded_l(inner_r)
                                        .border_r_1()
                                        .border_color(gpui::rgba(oc.hairline))
                                })
                                .when(!right_border, |d| d.rounded_r(inner_r))
                                .child(div().absolute().top_0().left_0().size_full().child(
                                    overlay::bg_sparkline(
                                        hist,
                                        color,
                                        Some(100.),
                                        oc.spark_fill_alpha,
                                        oc.spark_stroke_alpha,
                                        (r_bl, r_br),
                                    ),
                                ))
                                .child(
                                    div()
                                        .relative()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(theme::fpx(12.))
                                        .text_color(rgb(p.muted))
                                        .child(label.to_owned()),
                                )
                                .child(
                                    div()
                                        .relative()
                                        .whitespace_nowrap()
                                        .flex_shrink_0()
                                        .text_size(theme::fpx(12.))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(p.ink))
                                        .child(val.to_owned()),
                                )
                        };
                    horizontal()
                        .w_full()
                        .rounded(theme::spx(6.))
                        .overflow_hidden()
                        .border_1()
                        .border_color(rgb(p.edge))
                        .bg(rgb(p.card))
                        .child(cell("CPU", "13%", p.colors[0], &cpu_hist, true))
                        .child(cell(tr("memory"), "46%", p.colors[1], &mem_hist, false))
                        .into_any_element()
                }
                Style::FillStrip => {
                    let row = |label: &str, val: &str, color: u32, frac: f32, top_border: bool| {
                        div()
                            .relative()
                            .overflow_hidden()
                            .w_full()
                            .h(row_h)
                            .pl(theme::spx(9.))
                            .pr(theme::spx(6.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(theme::spx(4.))
                            .when(!top_border, |d| d.rounded_t(inner_r))
                            .when(top_border, |d| {
                                d.rounded_b(inner_r)
                                    .border_t_1()
                                    .border_color(gpui::rgba(oc.hairline))
                            })
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left_0()
                                    .w(gpui::relative(frac))
                                    .when(!top_border, |d| d.rounded_tl(inner_r))
                                    .when(top_border, |d| d.rounded_bl(inner_r))
                                    .bg(gpui::rgba((color << 8) | u32::from(oc.fill_alpha))),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .left(theme::spx(if top_border { 3. } else { 0. }))
                                    .right(theme::spx(if top_border { 3. } else { 0. }))
                                    .bottom(px(1.))
                                    .h(px(1.5))
                                    .child(
                                        div()
                                            .h_full()
                                            .rounded_full()
                                            .w(gpui::relative(frac))
                                            .bg(rgb(color)),
                                    ),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .left(theme::spx(3.))
                                    .top(theme::spx(5.))
                                    .bottom(theme::spx(5.))
                                    .w(px(2.))
                                    .rounded_full()
                                    .bg(rgb(color)),
                            )
                            .child(
                                div()
                                    .relative()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(theme::fpx(12.))
                                    .text_color(rgb(p.muted))
                                    .child(label.to_owned()),
                            )
                            .child(
                                div()
                                    .relative()
                                    .whitespace_nowrap()
                                    .flex_shrink_0()
                                    .text_size(theme::fpx(12.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(p.ink))
                                    .child(val.to_owned()),
                            )
                    };
                    column()
                        .w_full()
                        .max_w(theme::spx(164.))
                        .rounded(theme::spx(6.))
                        .overflow_hidden()
                        .border_1()
                        .border_color(rgb(p.edge))
                        .bg(rgb(p.card))
                        .child(row("CPU", "13%", p.colors[0], 0.13, false))
                        .child(row(tr("memory"), "46%", p.colors[1], 0.46, true))
                        .into_any_element()
                }
                Style::MicroMeter => {
                    let row = |label: &str, val: &str, color: u32, frac: f64, top_border: bool| {
                        horizontal()
                            .w_full()
                            .h(row_h)
                            .px(theme::spx(6.))
                            .justify_between()
                            .gap(theme::spx(4.))
                            .when(top_border, |d| {
                                d.border_t_1().border_color(gpui::rgba(oc.hairline))
                            })
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(theme::fpx(12.))
                                    .text_color(rgb(p.muted))
                                    .child(label.to_owned()),
                            )
                            .child(overlay::micro_ticks(
                                frac,
                                10,
                                color,
                                oc.track,
                                2.5 * scale,
                                4.5 * scale,
                                1.5 * scale,
                            ))
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .flex_shrink_0()
                                    .text_size(theme::fpx(12.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(p.ink))
                                    .child(val.to_owned()),
                            )
                    };
                    column()
                        .w_full()
                        .rounded(theme::spx(6.))
                        .overflow_hidden()
                        .border_1()
                        .border_color(rgb(p.edge))
                        .bg(rgb(p.card))
                        .child(row("CPU", "13%", p.colors[0], 0.13, false))
                        .child(row(tr("memory"), "46%", p.colors[1], 0.46, true))
                        .into_any_element()
                }
            };
            let preview = horizontal()
                .w_full()
                .min_h(preview_min_h)
                .p_2()
                .justify_center()
                .items_center()
                .bg(rgb(p.surface_pill))
                .rounded_md()
                .child(sample_box);
            previews = previews.child(
                column()
                    .id(("style-preview", i))
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if selected { p.blue } else { p.edge }))
                    .when(selected, |d| d.bg(gpui::rgba(p.blue_soft_rgba)))
                    .cursor_pointer()
                    .child(preview)
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(theme::fpx(13.))
                            .text_color(rgb(p.ink))
                            .child(tr(key)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_components(|s| s.style = style, cx)
                    })),
            );
        }
        self.component_card("style", None, previews.into_any_element())
    }

    fn readings_control(&self, taskbar: bool, cx: &mut Context<Self>) -> gpui::Div {
        let p = theme::palette();
        let groups = c::groups(&self.sample);
        let available: Vec<_> = groups.iter().flat_map(|g| g.metrics.clone()).collect();
        let ordered = if taskbar {
            self.component_settings.taskbar.ordered(&available)
        } else {
            self.component_settings.ordered(&available)
        };
        let ordered_selected: Vec<Metric> = if taskbar {
            ordered
                .iter()
                .filter(|m| self.component_settings.taskbar.selected.contains(*m))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        let mut groups: Vec<_> = groups
            .into_iter()
            .filter(|g| !g.metrics.is_empty())
            .collect();
        groups.sort_by_key(|g| {
            ordered
                .iter()
                .position(|m| g.metrics.contains(m))
                .unwrap_or(usize::MAX)
        });
        let mut list = column().gap_2();
        for (i, group) in groups.into_iter().enumerate() {
            let first = group.metrics[0].clone();
            let drag = first.clone();
            let drop = first.clone();
            let mut row = horizontal()
                .items_start()
                .gap_3()
                .border_b_1()
                .border_color(rgb(p.edge))
                .py_2()
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if let Some((from_taskbar, from, whole)) = this.components_ui.drag.take()
                            && from_taskbar == taskbar
                        {
                            let available = c::available(&this.sample);
                            this.change_components(
                                |s| {
                                    if taskbar {
                                        s.taskbar.move_metric(&available, &from, &drop, whole)
                                    } else {
                                        s.move_metric(&available, &from, &drop, whole)
                                    }
                                },
                                cx,
                            );
                        }
                    }),
                )
                .child(
                    div()
                        .id(("group-drag", i + if taskbar { 1000 } else { 0 }))
                        .cursor_pointer()
                        .text_color(rgb(p.muted))
                        .child("⠿")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.components_ui.drag = Some((taskbar, drag.clone(), true));
                                cx.stop_propagation();
                            }),
                        ),
                )
                .child(
                    column()
                        .w(theme::spx(170.))
                        .flex_shrink_0()
                        .gap_1()
                        .child(
                            div()
                                .text_size(theme::fpx(13.))
                                .text_color(rgb(p.ink))
                                .child(group.name),
                        )
                        .child(
                            div()
                                .text_size(theme::fpx(11.))
                                .text_color(rgb(p.muted))
                                .truncate()
                                .child(group.detail),
                        ),
                );
            let mut metrics = group.metrics;
            let editing_in_group = taskbar
                && self
                    .components_ui
                    .label_edit
                    .as_ref()
                    .is_some_and(|(m, _)| metrics.contains(m));
            metrics.sort_by_key(|m| ordered.iter().position(|x| x == m).unwrap_or(usize::MAX));
            let mut options = div().flex().flex_wrap().flex_1().gap_2();
            for (j, metric) in metrics.into_iter().enumerate() {
                let checked = if taskbar {
                    self.component_settings.taskbar.selected.contains(&metric)
                } else {
                    self.component_settings.selected.contains(&metric)
                };
                let toggle = metric.clone();
                let drag = metric.clone();
                let drop = metric.clone();
                let rename = metric.clone();
                let ordered_selected = ordered_selected.clone();
                options = options.child(
                    horizontal()
                        .id(("metric", i * 16 + j + if taskbar { 10000 } else { 0 }))
                        .gap_1()
                        .w(theme::spx(115.))
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if let Some((from_taskbar, from, whole)) =
                                    this.components_ui.drag.take()
                                {
                                    if from_taskbar == taskbar {
                                        let available = c::available(&this.sample);
                                        this.change_components(
                                            |s| {
                                                if taskbar {
                                                    s.taskbar.move_metric(
                                                        &available, &from, &drop, whole,
                                                    )
                                                } else {
                                                    s.move_metric(&available, &from, &drop, whole)
                                                }
                                            },
                                            cx,
                                        );
                                    }
                                    cx.stop_propagation();
                                }
                            }),
                        )
                        .child(
                            div()
                                .id(("metric-drag", i * 16 + j + if taskbar { 10000 } else { 0 }))
                                .text_color(rgb(p.muted))
                                .cursor_pointer()
                                .child("⠿")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.components_ui.drag =
                                            Some((taskbar, drag.clone(), false));
                                        cx.stop_propagation();
                                    }),
                                ),
                        )
                        .child(
                            horizontal()
                                .id("check")
                                .gap_1()
                                .cursor_pointer()
                                .child(
                                    horizontal()
                                        .size(theme::spx(16.))
                                        .rounded_sm()
                                        .border_1()
                                        .border_color(rgb(if checked {
                                            p.blue
                                        } else {
                                            p.edge_strong
                                        }))
                                        .bg(rgb(if checked { p.blue } else { p.input_bg }))
                                        .justify_center()
                                        .when(checked, |d| {
                                            d.text_size(theme::fpx(11.))
                                                .text_color(rgb(p.on_accent))
                                                .child("✓")
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(theme::fpx(13.))
                                        .text_color(rgb(p.ink))
                                        .child(c::metric_label(&metric)),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if taskbar
                                        && this
                                            .component_settings
                                            .taskbar
                                            .selected
                                            .contains(&toggle)
                                        && this
                                            .components_ui
                                            .label_edit
                                            .as_ref()
                                            .is_some_and(|(m, _)| m == &toggle)
                                    {
                                        this.components_ui.label_edit = None;
                                        if std::mem::take(
                                            &mut this.components_ui.label_edit_focused,
                                        ) {
                                            this.blur_search();
                                        }
                                    }
                                    this.change_components(
                                        |s| {
                                            let selected = if taskbar {
                                                &mut s.taskbar.selected
                                            } else {
                                                &mut s.selected
                                            };
                                            if !selected.remove(&toggle) {
                                                selected.insert(toggle.clone());
                                            }
                                        },
                                        cx,
                                    )
                                })),
                        )
                        .when(taskbar && checked, |d| {
                            d.child(
                                div()
                                    .id(("task-rename", i * 16 + j))
                                    .cursor_pointer()
                                    .text_color(rgb(p.muted))
                                    .child("✎")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let draft = this
                                            .component_settings
                                            .taskbar
                                            .label(&rename)
                                            .map(str::to_owned)
                                            .unwrap_or_else(|| {
                                                taskbar::default_metric_label(
                                                    &rename,
                                                    &ordered_selected,
                                                    &this.sample,
                                                )
                                            });
                                        this.components_ui.label_edit =
                                            Some((rename.clone(), draft));
                                        this.components_ui.label_edit_focused = true;
                                        this.focus_search(cx);
                                        this.focus.clone().focus(window, cx);
                                        cx.notify();
                                    })),
                            )
                        }),
                );
            }
            row = row.child(options);
            list = list.child(row);
            if editing_in_group && let Some(editor) = self.task_label_editor(cx) {
                list = list.child(editor);
            }
        }
        self.component_card("readings", Some("readingsHelp"), list.into_any_element())
    }

    pub(super) fn components_page(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = theme::palette();
        let s = &self.component_settings;
        let ui = &self.components_ui;
        let search = horizontal()
            .id("components-search")
            .relative()
            .gap_2()
            .px_2()
            .h(theme::row_height(34.))
            .bg(rgb(p.input_bg))
            .rounded_md()
            .border_1()
            .border_color(rgb(p.edge))
            .child(glyph_colored("search", 16. * theme::ui_scale(), p.ink))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_size(theme::fpx(13.))
                    .text_color(rgb(p.ink))
                    .when(ui.query.is_empty(), |d| {
                        d.text_color(rgb(p.muted)).child(tr("search"))
                    })
                    .when(!ui.query.is_empty(), |d| {
                        d.child(self.input_text(
                            &ui.query,
                            self.search_caret.is_visible()
                                && !ui.label_edit_focused
                                && ui.threshold_edit.is_none(),
                        ))
                    })
                    .when(
                        self.search && !ui.label_edit_focused && ui.threshold_edit.is_none(),
                        |d| d.child(self.text_input_surface(cx, text_input::Target::Components)),
                    ),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    this.finish_threshold_edit(true, cx);
                    this.components_ui.threshold_duration_menu = None;
                    this.components_ui.label_edit_focused = false;
                    this.focus_search(cx);
                    this.focus.clone().focus(w, cx);
                    cx.notify();
                }),
            );
        let mut sidebar = column()
            .w(theme::spx(155.))
            .flex_shrink_0()
            .gap_2()
            .child(search);
        for (i, key) in ["tray", "desktop", "taskbar", "thresholds"]
            .into_iter()
            .enumerate()
        {
            let active = ui.section == i;
            let icon = match i {
                0 => "panel",
                1 | 2 => "monitor",
                _ => "alert",
            };
            let icon_color = if icon == "panel" { p.blue } else { p.ink };
            sidebar = sidebar.child(
                horizontal()
                    .id(("component-section", i))
                    .gap_2()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if active { p.edge } else { p.panel }))
                    .cursor_pointer()
                    .bg(rgb(if active { p.card } else { p.panel }))
                    .text_size(theme::fpx(13.))
                    .text_color(rgb(p.ink))
                    .child(
                        div()
                            .w(theme::spx(3.))
                            .h(theme::spx(16.))
                            .rounded_full()
                            .bg(rgb(if active { p.blue } else { p.panel })),
                    )
                    .child(glyph_colored(icon, 16. * theme::ui_scale(), icon_color))
                    .child(tr(key))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.finish_threshold_edit(true, cx);
                        this.components_ui.threshold_duration_menu = None;
                        this.components_ui.section = i;
                        this.components_ui.query.clear();
                        this.components_ui.task_font_menu = false;
                        this.components_ui.task_display_menu = false;
                        this.components_ui.label_edit_focused = false;
                        this.components_ui.scroll.scroll_to_top_of_item(i);
                        this.blur_search();
                        cx.notify();
                    })),
            );
        }
        let choices = |keys: &[&str]| keys.iter().map(|k| tr(k).to_owned()).collect();
        let background = self.choice_component(
            "background",
            Some(if s.desktop || s.taskbar.enabled {
                "backgroundActive"
            } else {
                "backgroundHelp"
            }),
            [3, 5, 10, 30, 60]
                .into_iter()
                .map(|n| tr("seconds").replace("{n}", &n.to_string()))
                .collect(),
            [3, 5, 10, 30, 60]
                .iter()
                .position(|n| *n == s.background_seconds)
                .unwrap_or(1),
            cx,
        );
        let tray = column()
            .gap_2()
            .child(
                div()
                    .text_size(theme::fpx(17.))
                    .text_color(rgb(p.ink))
                    .child(tr("tray")),
            )
            .child(self.toggle_component("showTray", Some("showTrayHelp"), s.tray, cx))
            .when(s.tray && !self.tray.is_active(), |d| {
                d.child(
                    div()
                        .text_size(theme::fpx(12.))
                        .text_color(rgb(p.muted))
                        .child(tr("trayUnavailable")),
                )
            })
            .child(self.toggle_component(
                "keepRunning",
                Some("keepRunningHelp"),
                s.keep_running,
                cx,
            ))
            .child(self.choice_component(
                "reopen",
                Some("reopenHelp"),
                choices(&["current", "processes", "performance", "components"]),
                s.reopen as usize,
                cx,
            ))
            .child(background);
        let desktop = column()
            .gap_2()
            .child(
                div()
                    .text_size(theme::fpx(17.))
                    .text_color(rgb(p.ink))
                    .child(tr("desktop")),
            )
            .child(self.toggle_component("desktop", Some("desktopHelp"), s.desktop, cx))
            .when(ui.overlay_error, |d| {
                d.child(notice_banner(tr("overlayError"), true))
            })
            .when(self.overlay_fallback && s.desktop, |d| {
                d.child(notice_banner(tr("overlayFallback"), false))
            })
            .child(self.readings_control(false, cx))
            .child(self.choice_component(
                "layout",
                Some("layoutHelp"),
                choices(&["panel", "bar"]),
                s.layout as usize,
                cx,
            ))
            .child(self.style_component(cx))
            .child(self.choice_component(
                "color",
                Some("colorHelp"),
                choices(&["single", "custom"]),
                s.custom_colors as usize,
                cx,
            ))
            .when(s.custom_colors, |d| {
                let mut colors = column().gap_2().child(
                    div()
                        .text_size(theme::fpx(13.))
                        .text_color(rgb(p.ink))
                        .child(tr("colorPalette")),
                );
                let keys = [
                    "cpu", "memory", "gpu", "disk", "network", "battery", "other",
                ];
                let mut groups = horizontal().gap_2();
                for (i, key) in keys.into_iter().enumerate() {
                    groups = groups.child(
                        div()
                            .id(("component-color-group", i))
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .bg(if ui.color_group == i {
                                gpui::rgba(p.blue_soft_rgba)
                            } else {
                                rgb(p.input_bg)
                            })
                            .text_size(theme::fpx(13.))
                            .text_color(rgb(p.ink))
                            .cursor_pointer()
                            .child(tr(key))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.components_ui.color_group = i;
                                cx.notify();
                            })),
                    );
                }
                let key = keys[ui.color_group.min(keys.len() - 1)];
                let mut swatches = horizontal().gap_2();
                for (i, color) in [
                    p.colors[0],
                    p.colors[1],
                    p.colors[4],
                    p.colors[2],
                    p.colors[3],
                    p.ink,
                    0x3979db,
                    0x9c55b8,
                ]
                .into_iter()
                .enumerate()
                {
                    swatches = swatches.child(
                        div()
                            .id(("component-swatch", i))
                            .size(theme::spx(23.))
                            .rounded_full()
                            .bg(rgb(color))
                            .cursor_pointer()
                            .border_2()
                            .border_color(rgb(if s.colors.get(key) == Some(&color) {
                                p.on_accent
                            } else {
                                color
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.change_components(
                                    |s| {
                                        s.colors.insert(key.into(), color);
                                    },
                                    cx,
                                )
                            })),
                    );
                }
                colors = colors.child(groups).child(swatches);
                d.child(colors)
            })
            .child(self.toggle_component("topmost", None, s.topmost, cx))
            .child(self.toggle_component("autoSnap", None, s.auto_snap, cx))
            .child(self.toggle_component("locked", None, s.locked, cx))
            .child(self.toggle_component(
                "clickThrough",
                Some("clickThroughHelp"),
                s.click_through,
                cx,
            ))
            .child(
                self.choice_component(
                    "opacity",
                    None,
                    [30, 40, 50, 60, 70, 80, 90, 100]
                        .iter()
                        .map(|v| format!("{v}%"))
                        .collect(),
                    [30, 40, 50, 60, 70, 80, 90, 100]
                        .iter()
                        .position(|v| *v == s.opacity)
                        .unwrap_or(7),
                    cx,
                ),
            )
            .child(
                horizontal()
                    .bg(rgb(p.panel))
                    .border_1()
                    .border_color(rgb(p.edge))
                    .rounded_lg()
                    .p_3()
                    .gap_2()
                    .child(
                        column()
                            .flex_1()
                            .child(
                                div()
                                    .text_size(theme::fpx(13.))
                                    .text_color(rgb(p.ink))
                                    .child(tr("position")),
                            )
                            .child(
                                div()
                                    .text_size(theme::fpx(12.))
                                    .text_color(rgb(p.muted))
                                    .child(tr("positionHelp")),
                            ),
                    )
                    .child(
                        div()
                            .text_size(theme::fpx(13.))
                            .text_color(rgb(p.ink))
                            .child(format!("{} × {}", s.position[0], s.position[1])),
                    )
                    .children(
                        [("←", -20, 0), ("→", 20, 0), ("↑", 0, -20), ("↓", 0, 20)]
                            .into_iter()
                            .enumerate()
                            .map(|(i, (text, x, y))| {
                                div()
                                    .id(("position", i))
                                    .p_2()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(rgb(p.edge))
                                    .bg(rgb(p.card))
                                    .text_size(theme::fpx(13.))
                                    .text_color(rgb(p.ink))
                                    .cursor_pointer()
                                    .child(text)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.change_components(
                                            |s| {
                                                s.position[0] = (s.position[0] + x).max(0);
                                                s.position[1] = (s.position[1] + y).max(0);
                                            },
                                            cx,
                                        )
                                    }))
                            }),
                    ),
            );
        let query = ui.query.trim().to_lowercase();
        let show_tray = query.is_empty()
            || ["tray", "showTray", "keepRunning", "reopen", "background"]
                .iter()
                .any(|k| tr(k).to_lowercase().contains(&query));
        let show_desktop = query.is_empty()
            || [
                "desktop",
                "readings",
                "layout",
                "style",
                "sparkGrid",
                "fillStrip",
                "microMeter",
                "color",
                "autoSnap",
                "topmost",
                "locked",
                "clickThrough",
                "opacity",
                "position",
                "cpu",
                "memory",
                "gpu",
                "disk",
                "network",
                "battery",
                "usage",
                "temperature",
                "frequency",
                "power",
                "fan",
                "vram",
                "charge",
            ]
            .iter()
            .any(|k| tr(k).to_lowercase().contains(&query) || k.to_lowercase().contains(&query));
        let show_taskbar = query.is_empty()
            || [
                "taskbar",
                "taskLabelMode",
                "taskLabelShort",
                "taskLabelFull",
                "taskbarStyle",
                "taskLabel",
                "taskDoubleCurve",
                "curve",
                "taskCapsule",
                "taskLarge",
                "taskbarFormat",
                "taskStandard",
                "taskCompact",
                "taskSmooth",
                "taskbarPosition",
                "taskTray",
                "taskStart",
                "taskbarEdge",
                "taskbarOffset",
                "taskbarFont",
                "taskFontSize",
                "taskWeight",
                "taskLabelColor",
                "taskValueColor",
                "taskAppearance",
                "lightPanel",
                "darkPanel",
                "taskDecimals",
                "taskSmoothing",
                "taskUnits",
                "opacity",
                "display",
                "readings",
                "cpu",
                "memory",
                "gpu",
                "disk",
                "network",
                "battery",
                "other",
                "usage",
                "temperature",
                "frequency",
                "power",
                "fan",
                "vram",
                "charge",
                "uptime",
            ]
            .iter()
            .any(|k| tr(k).to_lowercase().contains(&query) || k.to_lowercase().contains(&query));
        let show_thresholds = query.is_empty()
            || [
                "thresholds",
                "thresholdsTitle",
                "thresholdsHelp",
                "thresholdMetric",
                "thresholdCurrent",
                "thresholdHigh",
                "thresholdCritical",
                "thresholdDuration",
                "durationImmediate",
                "auto",
                "cpu",
                "memory",
                "gpu",
                "disk",
                "network",
                "battery",
                "usage",
                "memoryUsage",
                "temperature",
                "frequency",
                "power",
                "vram",
                "fan",
                "diskRate",
                "active",
                "networkRate",
                "charge",
            ]
            .iter()
            .any(|k| tr(k).to_lowercase().contains(&query) || k.to_lowercase().contains(&query));
        horizontal()
            .items_start()
            .flex_1()
            .min_h_0()
            .gap_4()
            .py_3()
            .justify_center()
            .text_size(theme::fpx(13.))
            .text_color(rgb(p.ink))
            .child(sidebar)
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .max_w(theme::spx(850.))
                    .h_full()
                    .min_h_0()
                    .gap_2()
                    .when(ui.error, |d| d.child(notice_banner(tr("saveError"), true)))
                    .child(
                        column()
                            .id("component-scroll")
                            .track_scroll(&ui.scroll)
                            .overflow_y_scroll()
                            .on_scroll(cx.listener(|this, _, _, cx| {
                                if this.components_ui.threshold_duration_menu.take().is_some() {
                                    cx.notify();
                                }
                            }))
                            .w_full()
                            .flex_1()
                            .min_h_0()
                            .gap_4()
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _, _, _| this.components_ui.drag = None),
                            )
                            .on_mouse_up_out(
                                MouseButton::Left,
                                cx.listener(|this, _, _, _| this.components_ui.drag = None),
                            )
                            .child(if show_tray { tray } else { column() })
                            .child(if show_desktop { desktop } else { column() })
                            .child(if show_taskbar {
                                self.taskbar_settings(cx)
                            } else {
                                column()
                            })
                            .child(if show_thresholds {
                                self.thresholds_section(cx)
                            } else {
                                column()
                            }),
                    ),
            )
    }
}

mod overlay;
pub(super) use overlay::Overlay;
mod taskbar;
pub(super) use taskbar::{Taskbar, TaskbarHoverState, TaskbarPopup};
mod taskbar_hover;
mod taskbar_settings;
mod thresholds;
pub(super) use thresholds::{ThresholdDurationMenu, ThresholdEdit};
