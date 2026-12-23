use super::surface::glyph;
use super::*;
use crate::components::{self as c, Grouping, Layout, Metric, Reopen, Settings, Style, tr};
use gpui::MouseButton;

fn key_id(key: &str) -> usize {
    [
        "showTray",
        "keepRunning",
        "desktop",
        "topmost",
        "locked",
        "clickThrough",
        "reopen",
        "background",
        "layout",
        "style",
        "grouping",
        "color",
        "opacity",
    ]
    .iter()
    .position(|k| *k == key)
    .unwrap_or(0)
}

#[derive(Default)]
pub(super) struct ComponentsUi {
    pub query: String,
    section: usize,
    scroll: gpui::ScrollHandle,
    drag: Option<(Metric, bool)>,
    error: bool,
    color_group: usize,
    overlay_error: bool,
}

impl Monitor {
    pub(super) fn record_components(&mut self) {
        self.component_settings.initialize_devices(&self.sample);
        let values = c::available(&self.sample)
            .into_iter()
            .filter_map(|m| {
                let r = c::reading(&m, &self.sample)?;
                Some((m, r.value))
            })
            .collect();
        self.component_history.push_back(values);
        if self.component_history.len() > 60 {
            self.component_history.pop_front();
        }
    }

    pub(super) fn change_components(
        &mut self,
        change: impl FnOnce(&mut Settings),
        cx: &mut Context<Self>,
    ) {
        let tray = self.component_settings.tray;
        let position = self.component_settings.position;
        change(&mut self.component_settings);
        if position != self.component_settings.position {
            self.overlay_signature.clear();
            self.overlay_position_pending = false;
        }
        if tray != self.component_settings.tray {
            self.tray.set_enabled(self.component_settings.tray);
        }
        self.components_ui.error = self.component_settings.save().is_err();
        self.update_overlay(cx);
        cx.notify();
    }

    fn component_card(
        &self,
        key: &str,
        help: Option<&str>,
        content: gpui::AnyElement,
    ) -> gpui::Div {
        column()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(EDGE))
            .rounded_lg()
            .p_3()
            .gap_2()
            .child(
                horizontal().gap_2().child(glyph("panel", 18.)).child(
                    column()
                        .flex_1()
                        .gap_1()
                        .child(div().text_size(px(14.)).child(tr(key)))
                        .when_some(help, |d, h| {
                            d.child(div().text_color(rgb(MUTED)).text_size(px(12.)).child(tr(h)))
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
        horizontal()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(EDGE))
            .rounded_lg()
            .p_3()
            .gap_3()
            .child(glyph(
                if key == "desktop" { "monitor" } else { "panel" },
                19.,
            ))
            .child(
                column()
                    .flex_1()
                    .gap_1()
                    .child(tr(key))
                    .when_some(help, |d, h| {
                        d.child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(tr(h)))
                    }),
            )
            .child(
                horizontal()
                    .id(("component-toggle", key_id(key)))
                    .gap_2()
                    .cursor_pointer()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED))
                            .child(tr(if value { "on" } else { "off" })),
                    )
                    .child(
                        horizontal()
                            .w(px(42.))
                            .h(px(22.))
                            .px(px(3.))
                            .rounded_full()
                            .bg(rgb(if value { BLUE } else { 0xd2d7df }))
                            .justify_start()
                            .when(value, |d| d.justify_end())
                            .child(div().size(px(16.)).rounded_full().bg(rgb(0xffffff))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_components(
                            |s| match key {
                                "showTray" => s.tray = !s.tray,
                                "keepRunning" => s.keep_running = !s.keep_running,
                                "desktop" => s.desktop = !s.desktop,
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
                    .border_color(rgb(if i == selected { BLUE } else { EDGE }))
                    .bg(rgb(if i == selected { 0xe2f0ff } else { 0xffffff }))
                    .child(text)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if key == "background" && this.component_settings.desktop {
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
                                "style" => s.style = [Style::List, Style::Curve, Style::Gauge][i],
                                "grouping" => {
                                    s.grouping =
                                        [Grouping::Card, Grouping::Stripe, Grouping::Divider][i]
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
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(EDGE))
            .rounded_lg()
            .p_3()
            .gap_3()
            .child(
                column()
                    .flex_1()
                    .gap_1()
                    .child(tr(key))
                    .when_some(help, |d, h| {
                        d.child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(tr(h)))
                    }),
            )
            .child(row)
    }

    fn style_component(&self, cx: &mut Context<Self>) -> gpui::Div {
        let mut previews = horizontal().gap_2();
        for (i, style) in [Style::List, Style::Curve, Style::Gauge]
            .into_iter()
            .enumerate()
        {
            let selected = self.component_settings.style == style;
            let mut preview = column().gap_1().p_2().bg(rgb(0xe9edf1)).rounded_md();
            for (name, color, fraction) in
                [("CPU", COLORS[0], 0.13), (tr("memory"), COLORS[1], 0.46)]
            {
                let mut row = horizontal()
                    .h(px(30.))
                    .gap_1()
                    .px_2()
                    .rounded_sm()
                    .bg(rgb(0xffffff));
                if style == Style::Gauge {
                    row = row
                        .child(overlay::gauge(fraction, color).w(px(28.)).h(px(28.)))
                        .child(name);
                } else {
                    row = row.child(name).child(div().flex_1());
                    if style == Style::List {
                        row = row.child(
                            horizontal()
                                .w(px(55.))
                                .h(px(4.))
                                .rounded_full()
                                .bg(rgb(0xd5d9de))
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(fraction as f32))
                                        .rounded_full()
                                        .bg(rgb(color)),
                                ),
                        );
                    } else {
                        row = row.child(
                            overlay::sparkline(
                                &[10., 18., 9., 14., 12., 23., 13., 16., 12.],
                                color,
                                Some(fraction),
                            )
                            .w(px(40.))
                            .h(px(24.)),
                        );
                    }
                    row = row.child(if name == "CPU" { "13%" } else { "46%" });
                }
                preview = preview.child(row);
            }
            previews = previews.child(
                column()
                    .id(("style-preview", i))
                    .flex_1()
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if selected { BLUE } else { EDGE }))
                    .cursor_pointer()
                    .child(preview)
                    .child(tr(["list", "curve", "gauge"][i]))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_components(|s| s.style = style, cx)
                    })),
            );
        }
        self.component_card("style", None, previews.into_any_element())
    }

    fn readings_control(&self, cx: &mut Context<Self>) -> gpui::Div {
        let groups = c::groups(&self.sample);
        let available: Vec<_> = groups.iter().flat_map(|g| g.metrics.clone()).collect();
        let ordered = self.component_settings.ordered(&available);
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
                .border_color(rgb(EDGE))
                .py_2()
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if let Some((from, whole)) = this.components_ui.drag.take() {
                            let available = c::available(&this.sample);
                            this.change_components(
                                |s| s.move_metric(&available, &from, &drop, whole),
                                cx,
                            );
                        }
                    }),
                )
                .child(
                    div()
                        .id(("group-drag", i))
                        .cursor_pointer()
                        .text_color(rgb(MUTED))
                        .child("⠿")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.components_ui.drag = Some((drag.clone(), true));
                                cx.stop_propagation();
                            }),
                        ),
                )
                .child(
                    column()
                        .w(px(170.))
                        .flex_shrink_0()
                        .gap_1()
                        .child(group.name)
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(MUTED))
                                .truncate()
                                .child(group.detail),
                        ),
                );
            let mut metrics = group.metrics;
            metrics.sort_by_key(|m| ordered.iter().position(|x| x == m).unwrap_or(usize::MAX));
            let mut options = div().flex().flex_wrap().flex_1().gap_2();
            for (j, metric) in metrics.into_iter().enumerate() {
                let checked = self.component_settings.selected.contains(&metric);
                let toggle = metric.clone();
                let drag = metric.clone();
                let drop = metric.clone();
                options = options.child(
                    horizontal()
                        .id(("metric", i * 16 + j))
                        .gap_1()
                        .w(px(115.))
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if let Some((from, whole)) = this.components_ui.drag.take() {
                                    let available = c::available(&this.sample);
                                    this.change_components(
                                        |s| s.move_metric(&available, &from, &drop, whole),
                                        cx,
                                    );
                                    cx.stop_propagation();
                                }
                            }),
                        )
                        .child(
                            div()
                                .id(("metric-drag", i * 16 + j))
                                .text_color(rgb(MUTED))
                                .cursor_pointer()
                                .child("⠿")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.components_ui.drag = Some((drag.clone(), false));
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
                                        .size(px(16.))
                                        .rounded_sm()
                                        .border_1()
                                        .border_color(rgb(if checked { BLUE } else { EDGE }))
                                        .bg(rgb(if checked { BLUE } else { 0xffffff }))
                                        .justify_center()
                                        .when(checked, |d| d.text_color(rgb(0xffffff)).child("✓")),
                                )
                                .child(c::metric_label(&metric))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.change_components(
                                        |s| {
                                            if !s.selected.remove(&toggle) {
                                                s.selected.insert(toggle.clone());
                                            }
                                        },
                                        cx,
                                    )
                                })),
                        ),
                );
            }
            row = row.child(options);
            list = list.child(row);
        }
        self.component_card("readings", Some("readingsHelp"), list.into_any_element())
    }

    pub(super) fn components_page(&self, cx: &mut Context<Self>) -> gpui::Div {
        let s = &self.component_settings;
        let ui = &self.components_ui;
        let search = horizontal()
            .id("components-search")
            .relative()
            .gap_2()
            .px_2()
            .h(px(34.))
            .bg(rgb(0xffffff))
            .rounded_md()
            .border_1()
            .border_color(rgb(EDGE))
            .child(glyph("search", 16.))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .when(ui.query.is_empty(), |d| {
                        d.text_color(rgb(MUTED)).child(tr("search"))
                    })
                    .when(!ui.query.is_empty(), |d| {
                        d.child(self.input_text(&ui.query, self.search_caret.is_visible()))
                    })
                    .when(self.search, |d| {
                        d.child(self.text_input_surface(cx, text_input::Target::Components))
                    }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    this.focus_search(cx);
                    this.focus.clone().focus(w, cx);
                    cx.notify();
                }),
            );
        let mut sidebar = column().w(px(155.)).flex_shrink_0().gap_2().child(search);
        for (i, key) in ["tray", "desktop"].into_iter().enumerate() {
            sidebar = sidebar.child(
                horizontal()
                    .id(("component-section", i))
                    .gap_2()
                    .p_2()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(if ui.section == i { 0xffffff } else { PANEL }))
                    .child(glyph(if i == 0 { "panel" } else { "monitor" }, 16.))
                    .child(tr(key))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.components_ui.section = i;
                        this.components_ui.query.clear();
                        this.components_ui.scroll.scroll_to_top_of_item(i);
                        this.blur_search();
                        cx.notify();
                    })),
            );
        }
        let choices = |keys: &[&str]| keys.iter().map(|k| tr(k).to_owned()).collect();
        let background = self.choice_component(
            "background",
            Some(if s.desktop {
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
            .child(div().text_size(px(17.)).child(tr("tray")))
            .child(self.toggle_component("showTray", Some("showTrayHelp"), s.tray, cx))
            .when(s.tray && !self.tray.is_active(), |d| {
                d.child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(MUTED))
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
            .child(div().text_size(px(17.)).child(tr("desktop")))
            .child(self.toggle_component("desktop", Some("desktopHelp"), s.desktop, cx))
            .child(self.readings_control(cx))
            .child(self.choice_component(
                "layout",
                Some("layoutHelp"),
                choices(&["panel", "bar"]),
                s.layout as usize,
                cx,
            ))
            .child(self.style_component(cx))
            .child(self.choice_component(
                "grouping",
                Some("groupingHelp"),
                choices(&["card", "stripe", "divider"]),
                s.grouping as usize,
                cx,
            ))
            .child(self.choice_component(
                "color",
                Some("colorHelp"),
                choices(&["single", "custom"]),
                s.custom_colors as usize,
                cx,
            ))
            .when(s.custom_colors, |d| {
                let mut colors = column().gap_2().child(tr("colorPalette"));
                let keys = ["cpu", "memory", "gpu", "disk", "network", "other"];
                let mut groups = horizontal().gap_2();
                for (i, key) in keys.into_iter().enumerate() {
                    groups = groups.child(
                        div()
                            .id(("component-color-group", i))
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .bg(rgb(if ui.color_group == i {
                                0xe2f0ff
                            } else {
                                0xffffff
                            }))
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
                    COLORS[0], COLORS[1], COLORS[4], COLORS[2], COLORS[3], INK, 0x3979db, 0x9c55b8,
                ]
                .into_iter()
                .enumerate()
                {
                    swatches = swatches.child(
                        div()
                            .id(("component-swatch", i))
                            .size(px(23.))
                            .rounded_full()
                            .bg(rgb(color))
                            .cursor_pointer()
                            .border_2()
                            .border_color(rgb(if s.colors.get(key) == Some(&color) {
                                0xffffff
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
                    .bg(rgb(PANEL))
                    .rounded_lg()
                    .p_3()
                    .gap_2()
                    .child(
                        column().flex_1().child(tr("position")).child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(MUTED))
                                .child(tr("positionHelp")),
                        ),
                    )
                    .child(format!("{} × {}", s.position[0], s.position[1]))
                    .children(
                        [("←", -20, 0), ("→", 20, 0), ("↑", 0, -20), ("↓", 0, 20)]
                            .into_iter()
                            .enumerate()
                            .map(|(i, (text, x, y))| {
                                div()
                                    .id(("position", i))
                                    .p_2()
                                    .bg(rgb(0xffffff))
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
                "grouping",
                "color",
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
                "usage",
                "temperature",
                "frequency",
                "power",
                "fan",
                "vram",
            ]
            .iter()
            .any(|k| tr(k).to_lowercase().contains(&query) || k.contains(&query));
        horizontal()
            .items_start()
            .flex_1()
            .min_h_0()
            .gap_4()
            .py_3()
            .justify_center()
            .child(sidebar)
            .child(
                column()
                    .id("component-scroll")
                    .track_scroll(&ui.scroll)
                    .overflow_y_scroll()
                    .w_full()
                    .max_w(px(850.))
                    .h_full()
                    .gap_4()
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| this.components_ui.drag = None),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| this.components_ui.drag = None),
                    )
                    .when(ui.error, |d| d.child(tr("saveError")))
                    .when(ui.overlay_error, |d| d.child(tr("overlayError")))
                    .when(self.overlay_fallback && s.desktop, |d| {
                        d.child(tr("overlayFallback"))
                    })
                    .child(if show_tray { tray } else { column() })
                    .child(if show_desktop { desktop } else { column() }),
            )
    }
}

mod overlay;
pub(super) use overlay::Overlay;
