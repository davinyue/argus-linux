use super::super::surface::glyph_colored;
use super::*;
use crate::components::tr;
use crate::thresholds::{
    ALL_KINDS, Comparator, CurrentValue, DURATION_OPTIONS, Severity, ThresholdKind,
    ThresholdSettings,
};
use gpui::{Bounds, FontWeight, MouseButton, Pixels, canvas};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Debug)]
pub(in crate::desktop) struct ThresholdEdit {
    pub kind: ThresholdKind,
    pub critical: bool,
    pub draft: String,
}

#[derive(Clone, Debug)]
pub(in crate::desktop) struct ThresholdDurationMenu {
    pub kind: ThresholdKind,
    pub bounds: Bounds<Pixels>,
    pub viewport: gpui::Size<gpui::Pixels>,
}

fn format_duration(secs: u64) -> String {
    match secs {
        0 => tr("durationImmediate").to_owned(),
        60 => tr("durationMinute").to_owned(),
        n => tr("durationSeconds").replace("{n}", &n.to_string()),
    }
}

fn threshold_checkbox(
    id: (&'static str, usize),
    checked: bool,
    on_click: impl Fn(&mut Monitor, &gpui::ClickEvent, &mut Window, &mut Context<Monitor>) + 'static,
    cx: &mut Context<Monitor>,
) -> gpui::Stateful<gpui::Div> {
    let p = theme::palette();
    horizontal()
        .id(id)
        .size(theme::spx(16.))
        .flex_shrink_0()
        .rounded_sm()
        .border_1()
        .border_color(rgb(if checked { p.blue } else { p.edge_strong }))
        .bg(rgb(if checked { p.blue } else { p.input_bg }))
        .justify_center()
        .cursor_pointer()
        .when(checked, |d| {
            d.text_size(theme::fpx(11.))
                .text_color(rgb(p.on_accent))
                .child("✓")
        })
        .on_click(cx.listener(on_click))
}

impl Monitor {
    pub(in crate::desktop) fn finish_threshold_edit(&mut self, save: bool, cx: &mut Context<Self>) {
        let Some(edit) = self.components_ui.threshold_edit.take() else {
            return;
        };
        if save && let Ok(parsed) = ThresholdSettings::parse_input(edit.kind, &edit.draft) {
            let rule = self.component_settings.thresholds.rule(edit.kind);
            let current = if edit.critical {
                rule.critical
            } else {
                rule.high
            };
            if parsed != current {
                self.change_components(
                    |s| {
                        if edit.critical {
                            s.thresholds.set_critical_value(edit.kind, parsed);
                        } else {
                            s.thresholds.set_high_value(edit.kind, parsed);
                        }
                    },
                    cx,
                );
            }
        }
        self.blur_search();
        cx.notify();
    }

    pub(in crate::desktop) fn finish_threshold_edit_for(
        &mut self,
        kind: ThresholdKind,
        critical: bool,
        save: bool,
        cx: &mut Context<Self>,
    ) {
        if self
            .components_ui
            .threshold_edit
            .as_ref()
            .is_some_and(|e| e.kind == kind && e.critical == critical)
        {
            self.finish_threshold_edit(save, cx);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn threshold_numeric_input(
        &self,
        idx: usize,
        kind: ThresholdKind,
        critical: bool,
        enabled: bool,
        placeholder: String,
        custom_text: Option<String>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let p = theme::palette();
        let active_edit = self
            .components_ui
            .threshold_edit
            .as_ref()
            .filter(|e| e.kind == kind && e.critical == critical);
        let focused = self.search && active_edit.is_some();
        let caret = self.search_caret.is_visible() && focused;
        let id = (
            if critical {
                "threshold-crit-input"
            } else {
                "threshold-high-input"
            },
            idx,
        );
        let border = if focused {
            p.blue
        } else if enabled {
            p.edge_strong
        } else {
            p.edge
        };
        let bg = if enabled {
            p.input_bg
        } else {
            p.table_header_bg
        };

        let mut field = horizontal()
            .id(id)
            .relative()
            .w(theme::spx(64.))
            .h(theme::row_height(30.))
            .flex_shrink_0()
            .px_2()
            .overflow_hidden()
            .rounded_md()
            .border_1()
            .border_color(rgb(border))
            .bg(rgb(bg))
            .text_size(theme::fpx(12.))
            .text_color(rgb(p.ink));

        if enabled {
            field = field.cursor_text();
        }

        if let Some(edit) = active_edit
            && focused
        {
            field = field
                .child(
                    horizontal()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .child(self.input_text(&edit.draft, caret))
                        .when(edit.draft.is_empty(), |d| {
                            d.child(
                                div()
                                    .text_color(rgb(p.placeholder))
                                    .truncate()
                                    .child(placeholder.clone()),
                            )
                        }),
                )
                .child(self.text_input_surface(cx, text_input::Target::ThresholdValue));
        } else {
            let (display, color) = match (enabled, custom_text.as_ref()) {
                (true, Some(text)) => (text.clone(), p.ink),
                (true, None) => (placeholder, p.placeholder),
                (false, Some(text)) => (text.clone(), p.disabled),
                (false, None) => (placeholder, p.disabled),
            };
            field = field.child(div().text_color(rgb(color)).truncate().child(display));
        }

        if enabled {
            let initial_draft = custom_text.unwrap_or_default();
            field = field.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    let already_editing = this
                        .components_ui
                        .threshold_edit
                        .as_ref()
                        .is_some_and(|e| e.kind == kind && e.critical == critical);
                    if !already_editing {
                        this.finish_threshold_edit(true, cx);
                        this.components_ui.threshold_edit = Some(ThresholdEdit {
                            kind,
                            critical,
                            draft: initial_draft.clone(),
                        });
                    }
                    this.components_ui.threshold_duration_menu = None;
                    this.components_ui.label_edit_focused = false;
                    this.focus_search(cx);
                    this.focus.clone().focus(window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        }

        if focused {
            field = field.on_mouse_down_out(cx.listener(move |this, _, _, cx| {
                this.finish_threshold_edit_for(kind, critical, true, cx);
            }));
        }

        field
    }

    pub(super) fn thresholds_section(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = theme::palette();
        let settings = &self.component_settings.thresholds;

        let header = horizontal()
            .items_start()
            .gap_2()
            .child(glyph_colored("alert", 18. * theme::ui_scale(), p.ink))
            .child(
                column()
                    .flex_1()
                    .gap_1()
                    .child(
                        div()
                            .text_size(theme::fpx(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(p.ink))
                            .child(tr("thresholdsTitle")),
                    )
                    .child(
                        div()
                            .text_size(theme::fpx(12.))
                            .text_color(rgb(p.muted))
                            .child(tr("thresholdsHelp")),
                    ),
            );

        let table_header = horizontal()
            .items_center()
            .gap_2()
            .pb_2()
            .border_b_1()
            .border_color(rgb(p.edge))
            .text_size(theme::fpx(12.))
            .text_color(rgb(p.muted))
            .child(
                div()
                    .flex_1()
                    .min_w(theme::spx(108.))
                    .child(tr("thresholdMetric")),
            )
            .child(
                div()
                    .w(theme::spx(88.))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .child(tr("thresholdCurrent")),
            )
            .child(
                horizontal()
                    .w(theme::spx(140.))
                    .flex_shrink_0()
                    .gap_1()
                    .child(div().size(theme::spx(7.)).rounded_full().bg(rgb(p.amber)))
                    .child(tr("thresholdHigh")),
            )
            .child(
                horizontal()
                    .w(theme::spx(150.))
                    .flex_shrink_0()
                    .gap_1()
                    .child(div().size(theme::spx(7.)).rounded_full().bg(rgb(p.red)))
                    .child(tr("thresholdCritical")),
            )
            .child(
                div()
                    .w(theme::spx(80.))
                    .flex_shrink_0()
                    .child(tr("thresholdDuration")),
            );

        let mut table = column()
            .w_full()
            .min_w(theme::spx(598.))
            .child(table_header);
        for (idx, kind) in ALL_KINDS.into_iter().enumerate() {
            let spec = kind.spec();
            let rule = settings.rule(kind);
            let high_enabled = settings.is_high_enabled(kind);
            let crit_enabled = settings.is_critical_enabled(kind);
            let duration_secs = settings.duration_secs(kind);

            let current_el = match self.threshold_tracker.current_display(
                kind,
                &self.sample,
                tr("diskRead"),
                tr("diskWrite"),
            ) {
                CurrentValue::Text(text) => {
                    let color = match self.threshold_tracker.kind_severity(kind) {
                        Severity::Normal => p.ink,
                        Severity::High => p.amber,
                        Severity::Critical => p.red,
                    };
                    div()
                        .text_size(theme::fpx(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(color))
                        .truncate()
                        .child(text)
                        .into_any_element()
                }
                CurrentValue::Unsupported => div()
                    .text_size(theme::fpx(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(p.ink))
                    .child(tr("unsupported"))
                    .into_any_element(),
                CurrentValue::Unavailable => div()
                    .text_size(theme::fpx(13.))
                    .text_color(rgb(p.ink))
                    .child("—")
                    .into_any_element(),
            };

            let high_slot = div()
                .w(theme::spx(20.))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .when(spec.has_high_toggle, |d| {
                    d.child(threshold_checkbox(
                        ("threshold-high-toggle", idx),
                        high_enabled,
                        move |this, _, _, cx| {
                            this.finish_threshold_edit(true, cx);
                            this.components_ui.threshold_duration_menu = None;
                            this.change_components(
                                |s| s.thresholds.set_high_enabled(kind, !high_enabled),
                                cx,
                            );
                        },
                        cx,
                    ))
                })
                .when(
                    !spec.has_high_toggle && spec.comparator == Comparator::AtMost,
                    |d| {
                        d.child(
                            div()
                                .text_size(theme::fpx(12.))
                                .text_color(rgb(p.ink))
                                .child("≤"),
                        )
                    },
                );

            let high_placeholder = spec
                .default_high
                .map(ThresholdSettings::format_number)
                .unwrap_or_else(|| tr("auto").to_owned());
            let high_custom = rule.high.map(ThresholdSettings::format_number);
            let high_input = self.threshold_numeric_input(
                idx,
                kind,
                false,
                high_enabled,
                high_placeholder,
                high_custom,
                cx,
            );

            let crit_placeholder = ThresholdSettings::format_number(spec.default_critical);
            let crit_custom = rule.critical.map(ThresholdSettings::format_number);
            let crit_input = self.threshold_numeric_input(
                idx,
                kind,
                true,
                crit_enabled,
                crit_placeholder,
                crit_custom,
                cx,
            );

            let open = self
                .components_ui
                .threshold_duration_menu
                .as_ref()
                .is_some_and(|m| m.kind == kind);
            let trigger_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
            let capture = trigger_bounds.clone();
            let duration_btn = horizontal()
                .id(("threshold-duration", idx))
                .relative()
                .w(theme::spx(78.))
                .h(theme::row_height(30.))
                .px_2()
                .rounded_md()
                .border_1()
                .border_color(rgb(if open { p.blue } else { p.edge_strong }))
                .bg(rgb(p.input_bg))
                .cursor_pointer()
                .justify_between()
                .child(
                    canvas(move |b, _, _| capture.set(b), |_, _, _, _| {})
                        .absolute()
                        .inset_0(),
                )
                .child(
                    div()
                        .text_size(theme::fpx(12.))
                        .text_color(rgb(p.ink))
                        .truncate()
                        .child(format_duration(duration_secs)),
                )
                .child(glyph_colored(
                    "chevron_down",
                    12. * theme::ui_scale(),
                    p.muted,
                ))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.finish_threshold_edit(true, cx);
                    this.blur_search();
                    this.components_ui.label_edit_focused = false;
                    let same = this
                        .components_ui
                        .threshold_duration_menu
                        .as_ref()
                        .is_some_and(|m| m.kind == kind);
                    this.components_ui.threshold_duration_menu = if same {
                        None
                    } else {
                        Some(ThresholdDurationMenu {
                            kind,
                            bounds: trigger_bounds.get(),
                            viewport: window.viewport_size(),
                        })
                    };
                    cx.notify();
                }));

            let row = horizontal()
                .h(theme::row_height(44.))
                .items_center()
                .gap_2()
                .when(idx + 1 < ALL_KINDS.len(), |d| {
                    d.border_b_1().border_color(rgb(p.edge))
                })
                .child(
                    horizontal()
                        .flex_1()
                        .min_w(theme::spx(108.))
                        .gap_2()
                        .child(
                            div()
                                .size(theme::spx(7.))
                                .flex_shrink_0()
                                .rounded_full()
                                .bg(rgb(spec.dot_color)),
                        )
                        .child(
                            div()
                                .text_size(theme::fpx(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(p.ink))
                                .child(tr(spec.group)),
                        )
                        .child(
                            div()
                                .text_size(theme::fpx(13.))
                                .text_color(rgb(p.muted))
                                .truncate()
                                .child(tr(spec.metric_key)),
                        ),
                )
                .child(
                    div()
                        .w(theme::spx(88.))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .child(current_el),
                )
                .child(
                    horizontal()
                        .w(theme::spx(140.))
                        .flex_shrink_0()
                        .gap_1()
                        .child(high_slot)
                        .child(high_input)
                        .child(
                            div()
                                .w(theme::spx(36.))
                                .flex_shrink_0()
                                .text_size(theme::fpx(12.))
                                .text_color(rgb(if high_enabled { p.ink } else { p.disabled }))
                                .child(spec.unit),
                        ),
                )
                .child(
                    horizontal()
                        .w(theme::spx(150.))
                        .flex_shrink_0()
                        .gap_1()
                        .child(threshold_checkbox(
                            ("threshold-crit-toggle", idx),
                            crit_enabled,
                            move |this, _, _, cx| {
                                this.finish_threshold_edit(true, cx);
                                this.components_ui.threshold_duration_menu = None;
                                this.change_components(
                                    |s| s.thresholds.set_critical_enabled(kind, !crit_enabled),
                                    cx,
                                );
                            },
                            cx,
                        ))
                        .child(
                            div()
                                .w(theme::spx(12.))
                                .flex_shrink_0()
                                .flex()
                                .justify_center()
                                .text_size(theme::fpx(12.))
                                .text_color(rgb(if crit_enabled { p.ink } else { p.disabled }))
                                .when(spec.comparator == Comparator::AtMost, |d| d.child("≤")),
                        )
                        .child(crit_input)
                        .child(
                            div()
                                .w(theme::spx(36.))
                                .flex_shrink_0()
                                .text_size(theme::fpx(12.))
                                .text_color(rgb(if crit_enabled { p.ink } else { p.disabled }))
                                .child(spec.unit),
                        ),
                )
                .child(div().w(theme::spx(80.)).flex_shrink_0().child(duration_btn));

            table = table.child(row);
        }

        let table_scroll = div()
            .id("threshold-table-scroll")
            .w_full()
            .overflow_x_scroll()
            .on_scroll(cx.listener(|this, _, _, cx| {
                if this.components_ui.threshold_duration_menu.take().is_some() {
                    cx.notify();
                }
            }))
            .child(table);

        let card = column()
            .bg(rgb(p.panel))
            .border_1()
            .border_color(rgb(p.edge))
            .rounded_lg()
            .p_4()
            .gap_3()
            .child(header)
            .child(table_scroll);

        column()
            .gap_2()
            .child(
                div()
                    .text_size(theme::fpx(17.))
                    .text_color(rgb(p.ink))
                    .child(tr("thresholds")),
            )
            .child(card)
    }

    pub(in crate::desktop) fn threshold_duration_menu(
        &self,
        menu: ThresholdDurationMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = theme::palette();
        let viewport = window.viewport_size();
        if viewport != menu.viewport {
            let view = cx.entity().downgrade();
            cx.defer(move |cx| {
                if let Some(view) = view.upgrade() {
                    view.update(cx, |this, cx| {
                        this.components_ui.threshold_duration_menu = None;
                        cx.notify();
                    });
                }
            });
            return div().into_any_element();
        }
        let menu_w = theme::spx(108.);
        let opt_h = theme::row_height(30.);
        let est_h = px(DURATION_OPTIONS.len() as f32 * f32::from(opt_h) + 10. * theme::ui_scale());
        let left = menu
            .bounds
            .origin
            .x
            .min(viewport.width - menu_w - px(14.))
            .max(px(14.));
        let top = if menu.bounds.bottom() + px(4.) + est_h <= viewport.height - px(14.) {
            menu.bounds.bottom() + px(4.)
        } else {
            (menu.bounds.top() - est_h - px(4.)).max(px(14.))
        };
        let current = self.component_settings.thresholds.duration_secs(menu.kind);
        let bounds = menu.bounds;

        column()
            .id("threshold-duration-menu")
            .absolute()
            .top(top)
            .left(left)
            .w(menu_w)
            .p_1()
            .occlude()
            .bg(rgb(p.menu_bg))
            .border_1()
            .border_color(rgb(p.edge_strong))
            .rounded_lg()
            .shadow_md()
            .on_mouse_down_out(
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    if bounds.contains(&event.position) {
                        return;
                    }
                    this.components_ui.threshold_duration_menu = None;
                    cx.notify();
                }),
            )
            .children(DURATION_OPTIONS.into_iter().enumerate().map(|(i, secs)| {
                let selected = current == secs;
                let kind = menu.kind;
                horizontal()
                    .id(("threshold-duration-opt", i))
                    .px_2()
                    .h(opt_h)
                    .rounded_md()
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(p.menu_hover)))
                    .text_size(theme::fpx(12.))
                    .text_color(rgb(p.ink))
                    .child(
                        div()
                            .w(theme::spx(22.))
                            .when(selected, |d| d.text_color(rgb(p.blue)))
                            .child(if selected { "✓" } else { "" }),
                    )
                    .child(div().truncate().child(format_duration(secs)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.components_ui.threshold_duration_menu = None;
                        this.change_components(|s| s.thresholds.set_duration_secs(kind, secs), cx);
                    }))
            }))
            .into_any_element()
    }
}
