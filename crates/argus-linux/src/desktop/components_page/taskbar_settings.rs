use super::*;
use c::{
    TaskAppearance, TaskColor, TaskEdge, TaskFormat, TaskPlacement, TaskStyle, TaskbarSettings,
};
use gpui::{Bounds, FontWeight, Pixels, canvas};

impl Monitor {
    fn task_style_choice(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = theme::palette();
        let styles = [
            TaskStyle::Label,
            TaskStyle::DoubleCurve,
            TaskStyle::Curve,
            TaskStyle::Capsule,
            TaskStyle::Large,
        ];
        let mut row = div().flex().flex_wrap().gap_2();
        for (i, style) in styles.into_iter().enumerate() {
            row = row.child(
                column()
                    .id(("task-style-preview", i))
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .cursor_pointer()
                    .border_1()
                    .border_color(rgb(if self.component_settings.taskbar.style == style {
                        p.blue
                    } else {
                        p.edge
                    }))
                    .child(taskbar::style_preview(
                        style,
                        self.component_settings.taskbar.short_labels,
                    ))
                    .child(
                        div()
                            .text_size(theme::fpx(13.))
                            .text_color(rgb(p.ink))
                            .child(tr([
                                "taskLabel",
                                "taskDoubleCurve",
                                "curve",
                                "taskCapsule",
                                "taskLarge",
                            ][i])),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_components(|s| s.taskbar.style = style, cx);
                    })),
            );
        }
        let content = if self.component_settings.taskbar.enabled
            && let Some(h) = self.taskbar_fallback_panel_height
        {
            column()
                .gap_2()
                .child(row)
                .child(notice_banner(
                    tr("taskStyleFallback").replace("{h}", &h.to_string()),
                    false,
                ))
                .into_any_element()
        } else {
            row.into_any_element()
        };
        self.component_card("taskbarStyle", Some("taskbarStyleHelp"), content)
    }

    fn task_choice(
        &self,
        key: &'static str,
        help: Option<&'static str>,
        labels: &[&'static str],
        selected: usize,
        set: fn(&mut TaskbarSettings, usize),
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = theme::palette();
        let mut row = horizontal().flex_wrap().gap_1();
        for (i, label) in labels.iter().enumerate() {
            row = row.child(
                div()
                    .id((key, i))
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
                    .child(
                        if label.ends_with('%') || label.chars().all(|c| c.is_ascii_digit()) {
                            (*label).to_owned()
                        } else {
                            tr(label).to_owned()
                        },
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_components(|s| set(&mut s.taskbar, i), cx);
                    })),
            );
        }
        self.component_card(key, help, row.into_any_element())
    }

    pub(in crate::desktop) fn finish_task_label(&mut self, save: bool, cx: &mut Context<Self>) {
        if let Some((metric, text)) = self.components_ui.label_edit.take()
            && save
        {
            self.change_components(|s| s.taskbar.set_label(metric, text), cx);
        }
        self.components_ui.label_edit_focused = false;
        self.blur_search();
        cx.notify();
    }

    pub(super) fn task_label_editor(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let p = theme::palette();
        let (metric, draft) = self.components_ui.label_edit.as_ref()?;
        let name = format!(
            "{} {}",
            overlay::group_name(metric, &self.sample),
            c::metric_label(metric)
        );
        let header = div()
            .text_size(theme::fpx(12.))
            .text_color(rgb(p.muted))
            .child(tr("taskEditingLabel").replace("{name}", &name));
        let focused = self.search && self.components_ui.label_edit_focused;
        let caret = self.search_caret.is_visible() && focused;
        let field = horizontal()
            .relative()
            .id("task-label-input")
            .h(theme::row_height(34.))
            .px_2()
            .overflow_hidden()
            .border_1()
            .border_color(rgb(if focused { p.blue } else { p.edge }))
            .rounded_md()
            .bg(rgb(p.input_bg))
            .text_size(theme::fpx(13.))
            .text_color(rgb(p.ink))
            .child(self.input_text(draft, caret))
            .when(focused, |d| {
                d.child(self.text_input_surface(cx, text_input::Target::TaskbarLabel))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.components_ui.label_edit_focused = true;
                    this.focus_search(cx);
                    this.focus.clone().focus(window, cx);
                    cx.notify();
                }),
            )
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if this.components_ui.label_edit_focused {
                    this.components_ui.label_edit_focused = false;
                    this.blur_search();
                    cx.notify();
                }
            }));
        let restore_metric = metric.clone();
        let save = div()
            .id("save-task-label")
            .cursor_pointer()
            .px_3()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(p.blue))
            .bg(gpui::rgba(p.blue_soft_rgba))
            .text_size(theme::fpx(13.))
            .text_color(rgb(p.ink))
            .child(tr("save"))
            .on_click(cx.listener(|this, _, _, cx| this.finish_task_label(true, cx)));
        let restore = div()
            .id("restore-task-label")
            .cursor_pointer()
            .px_3()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(p.edge))
            .bg(rgb(p.card))
            .text_size(theme::fpx(13.))
            .text_color(rgb(p.ink))
            .child(tr("reset"))
            .on_click(cx.listener(move |this, _, _, cx| {
                let metric = restore_metric.clone();
                this.components_ui.label_edit = None;
                this.components_ui.label_edit_focused = false;
                this.blur_search();
                this.change_components(|s| s.taskbar.set_label(metric, String::new()), cx);
            }));
        let cancel = div()
            .id("cancel-task-label")
            .cursor_pointer()
            .px_3()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(p.edge))
            .bg(rgb(p.card))
            .text_size(theme::fpx(13.))
            .text_color(rgb(p.ink))
            .child(tr("cancel"))
            .on_click(cx.listener(|this, _, _, cx| this.finish_task_label(false, cx)));
        Some(
            column()
                .gap_2()
                .p_2()
                .rounded_md()
                .border_1()
                .border_color(rgb(p.edge))
                .bg(rgb(p.table_header_bg))
                .child(header)
                .child(field)
                .child(
                    horizontal()
                        .gap_2()
                        .child(save)
                        .child(restore)
                        .child(cancel),
                ),
        )
    }

    fn task_offset(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = theme::palette();
        let s = &self.component_settings.taskbar;
        let screens = self.components_ui.cached_screens.as_deref().unwrap_or(&[]);
        let (min_offset, max_offset) = taskbar::offset_range_for_screen(
            screens,
            &s.display,
            s.edge,
            self.components_ui.taskbar_panel_edge,
            self.components_ui.taskbar_panel_thickness,
            s.placement,
            self.tray.sni_item_count(),
        );
        let value = self
            .components_ui
            .task_offset_preview
            .unwrap_or(s.offset)
            .clamp(min_offset, max_offset);
        let span = (f32::from(max_offset) - f32::from(min_offset)).max(1.);
        let ratio = ((f32::from(value) - f32::from(min_offset)) / span).clamp(0., 1.);
        let zero_ratio = ((0. - f32::from(min_offset)) / span).clamp(0., 1.);

        let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
        let down = bounds.clone();
        let paint_bounds = bounds.clone();
        let view = cx.weak_entity();
        let knob_px = theme::spx(14.);
        let seek = move |x: Pixels, b: Bounds<Pixels>| -> i16 {
            if b.size.width <= px(0.) {
                return 0;
            }
            let usable = (b.size.width - knob_px).max(px(1.));
            let pos = ((x - b.origin.x - knob_px * 0.5) / usable).clamp(0., 1.);
            (f32::from(min_offset) + pos * span)
                .round()
                .clamp(f32::from(min_offset), f32::from(max_offset)) as i16
        };

        let slider = div()
            .id("task-offset-slider")
            .relative()
            .h(theme::spx(22.))
            .flex_1()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                    this.components_ui.task_offset_dragging = true;
                    let v = seek(e.position.x, down.get());
                    this.preview_taskbar_offset(Some(v), cx);
                }),
            )
            .child(
                canvas(
                    move |b, _, _| bounds.set(b),
                    move |b, _, window, _| {
                        paint_bounds.set(b);
                        let moving = view.clone();
                        let move_bounds = paint_bounds.clone();
                        window.on_mouse_event(move |e: &gpui::MouseMoveEvent, phase, _, cx| {
                            if phase == gpui::DispatchPhase::Capture {
                                let _ = moving.update(cx, |this, cx| {
                                    if !this.components_ui.task_offset_dragging {
                                        return;
                                    }
                                    if e.pressed_button == Some(MouseButton::Left) {
                                        let v = seek(e.position.x, move_bounds.get());
                                        this.preview_taskbar_offset(Some(v), cx);
                                    } else {
                                        this.components_ui.task_offset_dragging = false;
                                        this.finish_task_offset(cx);
                                    }
                                });
                            }
                        });
                        let finishing = view.clone();
                        window.on_mouse_event(move |e: &gpui::MouseUpEvent, phase, _, cx| {
                            if phase == gpui::DispatchPhase::Capture
                                && e.button == MouseButton::Left
                            {
                                let _ = finishing.update(cx, |this, cx| {
                                    if this.components_ui.task_offset_dragging {
                                        this.components_ui.task_offset_dragging = false;
                                        this.finish_task_offset(cx);
                                    }
                                });
                            }
                        });
                    },
                )
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(theme::spx(9.))
                    .h(theme::spx(4.))
                    .rounded_full()
                    .bg(rgb(p.edge)),
            )
            .when(min_offset <= 0 && max_offset >= 0, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(theme::spx(7.))
                        .right(theme::spx(7.))
                        .top(theme::spx(6.))
                        .h(theme::spx(10.))
                        .child(
                            div()
                                .absolute()
                                .left(gpui::relative(zero_ratio))
                                .ml(theme::spx(-1.))
                                .top_0()
                                .w(theme::spx(2.))
                                .h(theme::spx(10.))
                                .rounded_full()
                                .bg(rgb(p.subtle)),
                        ),
                )
            })
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right(knob_px)
                    .top(theme::spx(4.))
                    .h(knob_px)
                    .child(
                        div()
                            .absolute()
                            .left(gpui::relative(ratio))
                            .top_0()
                            .size(knob_px)
                            .rounded_full()
                            .bg(rgb(p.blue)),
                    ),
            );
        let value_text = if value > 0 {
            format!("+{value} px")
        } else {
            format!("{value} px")
        };
        self.component_card(
            "taskbarOffset",
            Some("taskbarOffsetHelp"),
            horizontal()
                .gap_2()
                .child(slider)
                .child(
                    div()
                        .min_w(theme::spx(64.))
                        .text_right()
                        .text_size(theme::fpx(13.))
                        .text_color(rgb(p.ink))
                        .child(value_text),
                )
                .child(
                    div()
                        .id("dec-task-offset")
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(p.edge))
                        .bg(rgb(p.card))
                        .text_size(theme::fpx(13.))
                        .text_color(rgb(p.ink))
                        .cursor_pointer()
                        .child("-10")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.components_ui.task_offset_dragging = false;
                            this.components_ui.task_offset_preview = None;
                            this.change_components(
                                |s| {
                                    s.taskbar.offset = s
                                        .taskbar
                                        .offset
                                        .clamp(min_offset, max_offset)
                                        .saturating_sub(10)
                                        .max(min_offset);
                                },
                                cx,
                            );
                        })),
                )
                .child(
                    div()
                        .id("inc-task-offset")
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(p.edge))
                        .bg(rgb(p.card))
                        .text_size(theme::fpx(13.))
                        .text_color(rgb(p.ink))
                        .cursor_pointer()
                        .child("+10")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.components_ui.task_offset_dragging = false;
                            this.components_ui.task_offset_preview = None;
                            this.change_components(
                                |s| {
                                    s.taskbar.offset = s
                                        .taskbar
                                        .offset
                                        .clamp(min_offset, max_offset)
                                        .saturating_add(10)
                                        .min(max_offset);
                                },
                                cx,
                            );
                        })),
                )
                .child(
                    div()
                        .id("reset-task-offset")
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(p.edge))
                        .bg(rgb(p.card))
                        .text_size(theme::fpx(13.))
                        .text_color(rgb(p.ink))
                        .cursor_pointer()
                        .child(tr("reset"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.components_ui.task_offset_dragging = false;
                            this.components_ui.task_offset_preview = None;
                            this.change_components(|s| s.taskbar.offset = 0, cx);
                        })),
                )
                .into_any_element(),
        )
    }

    fn finish_task_offset(&mut self, cx: &mut Context<Self>) {
        self.components_ui.task_offset_dragging = false;
        if let Some(value) = self.components_ui.task_offset_preview.take() {
            let screens = self.components_ui.cached_screens.as_deref().unwrap_or(&[]);
            let s = &self.component_settings.taskbar;
            let (min_offset, max_offset) = taskbar::offset_range_for_screen(
                screens,
                &s.display,
                s.edge,
                self.components_ui.taskbar_panel_edge,
                self.components_ui.taskbar_panel_thickness,
                s.placement,
                self.tray.sni_item_count(),
            );
            self.change_components(
                |s| s.taskbar.offset = value.clamp(min_offset, max_offset),
                cx,
            );
        }
    }

    pub(super) fn taskbar_settings(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = theme::palette();
        let s = &self.component_settings.taskbar;
        let mut section = column()
            .gap_2()
            .child(
                div()
                    .text_size(theme::fpx(17.))
                    .text_color(rgb(p.ink))
                    .child(tr("taskbar")),
            )
            .child(self.toggle_component("taskbar", Some("taskbarHelp"), s.enabled, cx))
            .when(self.components_ui.taskbar_error && s.enabled, |d| {
                d.child(notice_banner(tr("taskbarError"), true))
            })
            .child(self.readings_control(true, cx))
            .child(self.task_style_choice(cx))
            .child(self.task_choice(
                "taskAppearance",
                Some("taskAppearanceHelp"),
                &["auto", "lightPanel", "darkPanel"],
                s.appearance as usize,
                |s, i| {
                    s.appearance = [
                        TaskAppearance::Auto,
                        TaskAppearance::Light,
                        TaskAppearance::Dark,
                    ][i]
                },
                cx,
            ))
            .child(self.task_choice(
                "taskLabelColor",
                None,
                &["single", "colored", "custom"],
                s.label_color as usize,
                |s, i| s.label_color = [TaskColor::Mono, TaskColor::Color, TaskColor::Custom][i],
                cx,
            ))
            .child(self.task_choice(
                "taskValueColor",
                None,
                &["single", "colored", "custom"],
                s.value_color as usize,
                |s, i| s.value_color = [TaskColor::Mono, TaskColor::Color, TaskColor::Custom][i],
                cx,
            ));
        if s.label_color == TaskColor::Custom || s.value_color == TaskColor::Custom {
            let mut palette = column().gap_2();
            if s.label_color == TaskColor::Custom && s.value_color == TaskColor::Custom {
                let for_value = self.components_ui.task_color_for_value;
                palette = palette.child(
                    horizontal()
                        .gap_1()
                        .child(
                            div()
                                .id("task-color-target-label")
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .cursor_pointer()
                                .border_1()
                                .border_color(rgb(if !for_value { p.blue } else { p.edge }))
                                .bg(if !for_value {
                                    gpui::rgba(p.blue_soft_rgba)
                                } else {
                                    rgb(p.input_bg)
                                })
                                .text_size(theme::fpx(13.))
                                .text_color(rgb(p.ink))
                                .child(tr("taskLabelColor"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.components_ui.task_color_for_value = false;
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("task-color-target-value")
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .cursor_pointer()
                                .border_1()
                                .border_color(rgb(if for_value { p.blue } else { p.edge }))
                                .bg(if for_value {
                                    gpui::rgba(p.blue_soft_rgba)
                                } else {
                                    rgb(p.input_bg)
                                })
                                .text_size(theme::fpx(13.))
                                .text_color(rgb(p.ink))
                                .child(tr("taskValueColor"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.components_ui.task_color_for_value = true;
                                    cx.notify();
                                })),
                        ),
                );
            }
            let editing_value = match (
                s.label_color == TaskColor::Custom,
                s.value_color == TaskColor::Custom,
            ) {
                (true, true) => self.components_ui.task_color_for_value,
                (false, true) => true,
                _ => false,
            };
            let groups = [
                "cpu", "memory", "gpu", "disk", "network", "battery", "other",
            ];
            let mut choices = horizontal().flex_wrap().gap_1();
            for (i, key) in groups.into_iter().enumerate() {
                choices = choices.child(
                    div()
                        .id(("task-color-group", i))
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .bg(if self.components_ui.task_color_group == i {
                            gpui::rgba(p.blue_soft_rgba)
                        } else {
                            rgb(p.input_bg)
                        })
                        .text_size(theme::fpx(13.))
                        .text_color(rgb(p.ink))
                        .child(tr(key))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.components_ui.task_color_group = i;
                            cx.notify();
                        })),
                );
            }
            let group = groups[self.components_ui.task_color_group.min(groups.len() - 1)];
            let color_map = if editing_value {
                &s.value_colors
            } else {
                &s.colors
            };
            let current_color = color_map
                .get(group)
                .copied()
                .unwrap_or_else(|| taskbar::default_group_color(group));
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
                let selected = current_color == color;
                swatches = swatches.child(
                    div()
                        .id(("task-swatch", i))
                        .p(theme::spx(2.))
                        .rounded_full()
                        .bg(rgb(if selected { p.blue } else { p.panel }))
                        .cursor_pointer()
                        .child(
                            div()
                                .size(theme::spx(20.))
                                .rounded_full()
                                .bg(rgb(color))
                                .when(selected, |d| d.border_2().border_color(rgb(p.on_accent))),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.change_components(
                                |s| {
                                    let map = if editing_value {
                                        &mut s.taskbar.value_colors
                                    } else {
                                        &mut s.taskbar.colors
                                    };
                                    map.insert(group.into(), color);
                                },
                                cx,
                            );
                        })),
                );
            }
            section = section.child(self.component_card(
                "colorPalette",
                None,
                palette.child(choices).child(swatches).into_any_element(),
            ));
        }
        section = section
            .child(self.task_choice(
                "taskLabelMode",
                Some("taskLabelModeHelp"),
                &["taskLabelFull", "taskLabelShort"],
                s.short_labels as usize,
                |s, i| s.short_labels = i == 1,
                cx,
            ))
            .child(self.task_choice(
                "taskbarFormat",
                None,
                &["taskStandard", "taskCompact", "taskSmooth", "custom"],
                s.format as usize,
                |s, i| {
                    s.format = [
                        TaskFormat::Standard,
                        TaskFormat::Compact,
                        TaskFormat::Smooth,
                        TaskFormat::Custom,
                    ][i]
                },
                cx,
            ))
            .child(self.task_choice(
                "taskFontSize",
                None,
                &["small", "medium", "large"],
                if s.font_size <= 11 {
                    0
                } else if s.font_size >= 16 {
                    2
                } else {
                    1
                },
                |s, i| s.font_size = [11, 13, 16][i],
                cx,
            ))
            .child(self.task_choice(
                "taskWeight",
                None,
                &["normal", "bold"],
                s.bold as usize,
                |s, i| s.bold = i == 1,
                cx,
            ));
        if s.format == TaskFormat::Custom {
            section = section
                .child(self.task_choice(
                    "taskDecimals",
                    None,
                    &["zero", "one", "two"],
                    usize::from(s.decimals.min(2)),
                    |s, i| s.decimals = i as u8,
                    cx,
                ))
                .child(
                    self.task_choice(
                        "taskSmoothing",
                        None,
                        &["1", "3", "5", "10"],
                        [1, 3, 5, 10]
                            .iter()
                            .position(|n| *n == s.smoothing)
                            .unwrap_or(0),
                        |s, i| s.smoothing = [1, 3, 5, 10][i],
                        cx,
                    ),
                )
                .child(self.task_choice(
                    "taskUnits",
                    None,
                    &["taskStandard", "taskCompact"],
                    s.compact_units as usize,
                    |s, i| s.compact_units = i == 1,
                    cx,
                ));
        }
        let font = if s.font_family.is_empty() {
            tr("defaultFont").to_owned()
        } else {
            s.font_family.clone()
        };
        let mut fonts = column().gap_1().child(
            div()
                .id("task-font-menu")
                .cursor_pointer()
                .p_2()
                .rounded_md()
                .border_1()
                .border_color(rgb(p.edge))
                .bg(rgb(p.input_bg))
                .text_size(theme::fpx(13.))
                .text_color(rgb(p.ink))
                .child(font)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.components_ui.task_font_menu = !this.components_ui.task_font_menu;
                    if this.components_ui.task_font_menu
                        && this.components_ui.cached_fonts.is_none()
                    {
                        let mut names: Vec<String> = cx
                            .text_system()
                            .all_font_names()
                            .into_iter()
                            .filter(|n| !n.trim().is_empty())
                            .collect();
                        names.sort();
                        names.dedup();
                        this.components_ui.cached_fonts = Some(names);
                    }
                    cx.notify();
                })),
        );
        if self.components_ui.task_font_menu {
            let mut list = column()
                .id("task-font-list")
                .max_h(theme::spx(240.))
                .overflow_y_scroll()
                .gap_1();
            for (i, font) in std::iter::once(String::new())
                .chain(self.components_ui.cached_fonts.iter().flatten().cloned())
                .enumerate()
            {
                let selected = s.font_family == font;
                let label = if font.is_empty() {
                    tr("defaultFont").to_owned()
                } else {
                    font.clone()
                };
                list = list.child(
                    horizontal()
                        .id(("task-font", i))
                        .px_2()
                        .h(theme::row_height(28.))
                        .rounded_sm()
                        .cursor_pointer()
                        .text_size(theme::fpx(13.))
                        .text_color(rgb(p.ink))
                        .when(selected, |d| {
                            d.bg(rgb(p.selection_bg)).font_weight(FontWeight::MEDIUM)
                        })
                        .when(!selected, |d| d.hover(move |h| h.bg(rgb(p.menu_hover))))
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.components_ui.task_font_menu = false;
                            this.change_components(|s| s.taskbar.font_family = font.clone(), cx);
                        })),
                );
            }
            fonts = fonts.child(list);
        }
        section = section
            .child(self.component_card("taskbarFont", None, fonts.into_any_element()))
            .child(self.task_choice(
                "opacity",
                None,
                &["30%", "40%", "50%", "60%", "70%", "80%", "90%", "100%"],
                usize::from(s.opacity.saturating_sub(30) / 10).min(7),
                |s, i| s.opacity = [30, 40, 50, 60, 70, 80, 90, 100][i],
                cx,
            ))
            .child(self.task_choice(
                "taskbarPosition",
                Some("taskbarPositionHelp"),
                &["taskTray", "taskStart"],
                s.placement as usize,
                |s, i| s.placement = [TaskPlacement::Tray, TaskPlacement::Start][i],
                cx,
            ))
            .child(self.task_choice(
                "taskbarEdge",
                Some("taskbarEdgeHelp"),
                &["auto", "bottom", "top", "left", "right"],
                s.edge as usize,
                |s, i| {
                    s.edge = [
                        TaskEdge::Auto,
                        TaskEdge::Bottom,
                        TaskEdge::Top,
                        TaskEdge::Left,
                        TaskEdge::Right,
                    ][i]
                },
                cx,
            ))
            .child(self.task_offset(cx));
        let display =
            taskbar::display_name(self.components_ui.cached_screens.as_deref(), &s.display);
        let mut displays = column().gap_1().child(
            div()
                .id("task-display-menu")
                .p_2()
                .rounded_md()
                .border_1()
                .border_color(rgb(p.edge))
                .bg(rgb(p.input_bg))
                .text_size(theme::fpx(13.))
                .text_color(rgb(p.ink))
                .cursor_pointer()
                .child(display)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.components_ui.task_display_menu = !this.components_ui.task_display_menu;
                    if this.components_ui.task_display_menu {
                        this.components_ui.cached_screens = Some(taskbar::screens(cx));
                    }
                    cx.notify();
                })),
        );
        if self.components_ui.task_display_menu {
            let screens = self.components_ui.cached_screens.as_deref().unwrap_or(&[]);
            for (i, (key, label)) in
                std::iter::once((String::new(), tr("primaryDisplay").to_owned()))
                    .chain(screens.iter().map(|d| (d.key.clone(), d.name.clone())))
                    .enumerate()
            {
                let selected = s.display == key;
                displays = displays.child(
                    horizontal()
                        .id(("task-display", i))
                        .px_2()
                        .h(theme::row_height(28.))
                        .rounded_sm()
                        .cursor_pointer()
                        .text_size(theme::fpx(13.))
                        .text_color(rgb(p.ink))
                        .when(selected, |d| {
                            d.bg(rgb(p.selection_bg)).font_weight(FontWeight::MEDIUM)
                        })
                        .when(!selected, |d| d.hover(move |h| h.bg(rgb(p.menu_hover))))
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.components_ui.task_display_menu = false;
                            this.change_components(|s| s.taskbar.display = key.clone(), cx);
                        })),
                );
            }
        }
        section.child(self.component_card(
            "display",
            Some("taskbarDisplayHelp"),
            displays.into_any_element(),
        ))
    }
}
