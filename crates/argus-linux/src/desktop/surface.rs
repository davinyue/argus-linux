use super::*;
use gpui::{ClipboardItem, MouseButton, linear_color_stop, linear_gradient, rgba};

pub(super) fn glyph_colored(id: &str, size: f32, color: u32) -> gpui::Svg {
    let path = match id {
        "monitor" => "M4 3H20Q22 3 22 5V16Q22 18 20 18H4Q2 18 2 16V5Q2 3 4 3ZM12 18V22M8 22H16",
        "search" => "M17 10A7 7 0 1 1 3 10A7 7 0 1 1 17 10M15 15L21 21",
        "cpu" => {
            "M5 5H19V19H5ZM9 9H15V15H9ZM8 2V5M12 2V5M16 2V5M8 19V22M12 19V22M16 19V22M2 8H5M2 12H5M2 16H5M19 8H22M19 12H22M19 16H22"
        }
        "memory" => {
            "M2 6H22V17H2ZM6 10V13M10 10V13M14 10V13M18 10V13M6 17V19M10 17V19M14 17V19M18 17V19"
        }
        "disk" => "M2 13L6 5H18L22 13V19H2ZM2 13H22M16 16H18",
        "network" => "M9 3H15V8H9ZM12 8V13M5 13H19M5 13V16M19 13V16M2 16H8V21H2ZM16 16H22V21H16Z",
        "gpu" => {
            "M3 6H19V17H3ZM19 9H22V14H19M7 17V20M11 17V20M15 17V20M10 11.5A2.5 2.5 0 1 1 5 11.5A2.5 2.5 0 1 1 10 11.5M14 10H16M14 13H16"
        }
        "pulse" => "M3 12H7L10 5L14 19L17 12H21",
        "history_clock" => "M3 12A9 9 0 1 0 6 5.3M3 4V9H8M12 7V12L15 14",
        "apps" => "M3 3H10V10H3ZM14 3H21V10H14ZM3 14H10V21H3ZM14 14H21V21H14Z",
        "tree" => "M4 4V19H9M4 10H9M11 5H20M11 12H20M11 19H20",
        "list" => "M3 5H5M9 5H21M3 12H5M9 12H21M3 19H5M9 19H21",
        "panel" => "M3 4H21V20H3ZM14 4V20",
        "copy" => "M8 8H21V21H8ZM5 16H3V3H16V5",
        "hide" => "M2 12Q12 -2 22 12Q12 26 2 12ZM15 12A3 3 0 1 1 9 12A3 3 0 1 1 15 12",
        "filter" => "M3 3L21 21M8 6Q16 2 22 12L19 16M5 8L2 12Q8 22 16 18",
        "refresh" => "M21 12A9 9 0 1 1 3 12A9 9 0 1 1 21 12M12 2V7M12 17V22M2 12H7M17 12H22",
        "play" => "M7 5L19 12L7 19Z",
        "stop" => "M6 6H18V18H6Z",
        "restart" => "M21 12A9 9 0 1 1 18.3 5.7M21 4V9H16",
        "go_to" => "M5 12H19M13 6L19 12L13 18",
        "folder" => "M3 6H9L11 8H21V19H3Z",
        "trash" => "M4 7H20M9 7V4H15V7M6 7L7 20H17L18 7M10 11V16M14 11V16",
        "pin" => "M9 4H15L14 10L17 13V15H13V21H11V15H7V13L10 10Z",
        "unpin" => "M9 4H15L14 10L17 13V15H13V21H11V15H7V13L10 10ZM3 3L21 21",
        "note" => "M5 3H16L19 6V21H5ZM8 10H16M8 14H14",
        "chevron_down" => "M6 9L12 15L18 9",
        "chevron_right" => "M9 6L15 12L9 18",
        "filter_funnel" => "M4 5H20L14 12V19L10 17V12Z",
        "check" => "M5 13L9 17L19 7",
        "app_window" => "M3 5H21V19H3ZM3 9H21",
        "end_circle" => "M12 22A10 10 0 1 1 12 2A10 10 0 1 1 12 22ZM9 9L15 15M15 9L9 15",
        "dismiss" => "M6 6L18 18M18 6L6 18",
        "alert" => {
            "M10.3 3.9L1.8 18.4A2 2 0 0 0 3.5 21.4H20.5A2 2 0 0 0 22.2 18.4L13.7 3.9A2 2 0 0 0 10.3 3.9ZM12 9.5V13.5M12 17H12.01"
        }
        "power" => "M12 3V12M18.36 5.64A9 9 0 1 1 5.64 5.64",
        "layout_list" => "M3 5H9V10H3ZM3 14H9V19H3ZM13 6H21M13 9H21M13 15H21M13 18H21",
        "shield" => "M12 3L4 6.5V12C4 16.9 7.4 20.6 12 22C16.6 20.6 20 16.9 20 12V6.5L12 3Z",
        "bolt" => "M13 2L4.5 13.5H12L11 22L19.5 10.5H12L13 2Z",
        "keyboard" => {
            "M3 6H21Q22 6 22 7V17Q22 18 21 18H3Q2 18 2 17V7Q2 6 3 6ZM6 10H6.01M10 10H10.01M14 10H14.01M18 10H18.01M6 14H8M11 14H13M16 14H18"
        }
        "external_link" => "M14 4H20V10M10 14L20 4M18 13V19Q18 20 17 20H5Q4 20 4 19V7Q4 6 5 6H11",
        _ => "M3 3H21V21H3ZM3 8H21M7 12H13M7 16H17",
    };
    gpui::svg()
        .size(px(size))
        .data(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><path d="{path}" fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>"#).as_bytes())
        .text_color(rgb(color))
}
pub(super) fn glyph(id: &str, size: f32) -> gpui::Svg {
    let color = match id {
        "cpu" => COLORS[0],
        "memory" => COLORS[1],
        "disk" => COLORS[2],
        "panel" => BLUE,
        _ => INK,
    };
    glyph_colored(id, size, color)
}
fn button(id: &'static str, text: &str) -> gpui::Stateful<gpui::Div> {
    horizontal()
        .id(id)
        .justify_center()
        .size(px(31.))
        .rounded_md()
        .border_1()
        .border_color(rgb(EDGE))
        .bg(rgba(0xffffffaa))
        .cursor_pointer()
        .hover(|d| d.bg(rgb(0xe4eff9)))
        .text_size(px(17.))
        .child(if matches!(id, "favorite" | "more") || text == "▶" {
            div().child(text.to_owned()).into_any_element()
        } else {
            glyph(id, 16.).into_any_element()
        })
}
impl Monitor {
    fn setup_banner(&self, cx: &mut Context<Self>) -> gpui::Div {
        use crate::memory_setup::Setup;
        let t = &self.perf["memory"];
        let key = match self.memory_setup {
            Setup::Failed => "setupFailed",
            Setup::Installing => "installing",
            _ => "setupOffer",
        };
        horizontal()
            .bg(rgb(PANEL))
            .rounded_md()
            .px_3()
            .py_2()
            .mb_2()
            .gap_2()
            .child(div().flex_1().text_size(px(12.)).child(label(&t[key])))
            .when(
                self.memory_setup != Setup::Installing && self.settings_ui.memory_busy.is_none(),
                |d| {
                    d.child(
                        div()
                            .id("install-memory")
                            .cursor_pointer()
                            .px_3()
                            .py_1()
                            .bg(rgb(BLUE))
                            .text_color(rgb(0xffffff))
                            .rounded_md()
                            .child(label(&t["installMemory"]))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.memory_setup == Setup::Installing
                                    || this.settings_ui.memory_busy.is_some()
                                {
                                    return;
                                }
                                this.memory_setup = Setup::Installing;
                                this.settings_ui.memory_busy =
                                    Some(settings_page::MemoryBusy::Install);
                                cx.notify();
                                cx.spawn(async move |view, cx| {
                                    let success = cx
                                        .background_executor()
                                        .spawn(async {
                                            let success = crate::memory_setup::authorize();
                                            if success {
                                                crate::memory::invalidate_inventory();
                                                crate::memory::inventory();
                                            }
                                            success
                                        })
                                        .await;
                                    let _ = view.update(cx, |this, cx| {
                                        this.settings_ui.memory_busy = None;
                                        this.memory_setup = if success {
                                            Setup::Hidden
                                        } else {
                                            Setup::Failed
                                        };
                                        this.refresh_permissions_status(cx);
                                        cx.notify();
                                    });
                                })
                                .detach();
                            })),
                    )
                    .child(
                        div()
                            .id("dismiss-memory")
                            .cursor_pointer()
                            .px_2()
                            .child("×")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.memory_setup = Setup::Hidden;
                                cx.notify();
                            })),
                    )
                },
            )
    }
    pub(super) fn rapl_setup_banner(&self, cx: &mut Context<Self>) -> gpui::Div {
        use crate::rapl::Setup;
        let t = &self.perf["cpu"];
        let key = match self.rapl_setup {
            Setup::Failed => "raplFailed",
            Setup::Enabling => "enablingRapl",
            _ => "raplOffer",
        };
        horizontal()
            .flex_shrink_0()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(EDGE))
            .rounded_md()
            .px_3()
            .py_2()
            .gap_2()
            .child(div().flex_1().text_size(px(12.)).child(label(&t[key])))
            .when(self.rapl_setup != Setup::Enabling, |d| {
                d.child(
                    div()
                        .id("enable-rapl")
                        .cursor_pointer()
                        .px_3()
                        .py_1()
                        .bg(rgb(BLUE))
                        .text_color(rgb(0xffffff))
                        .rounded_md()
                        .child(label(&t["enableRapl"]))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.rapl_setup == Setup::Enabling {
                                return;
                            }
                            this.rapl_setup = Setup::Enabling;
                            cx.notify();
                            cx.spawn(async move |view, cx| {
                                let success = cx
                                    .background_executor()
                                    .spawn(async { crate::rapl::authorize() })
                                    .await;
                                let _ = view.update(cx, |this, cx| {
                                    this.rapl_setup = if success {
                                        Setup::Hidden
                                    } else {
                                        Setup::Failed
                                    };
                                    this.refresh_permissions_status(cx);
                                    cx.notify();
                                });
                            })
                            .detach();
                        })),
                )
                .child(
                    div()
                        .id("dismiss-rapl")
                        .cursor_pointer()
                        .px_2()
                        .child("×")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.rapl_setup = Setup::Hidden;
                            cx.notify();
                        })),
                )
            })
    }
    pub(super) fn overview(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let h = &self.sample.hw;
        let t = &self.config["overview"];
        let mut rows = vec![
            (
                label(&t["cpu"]),
                h.cpu.clone(),
                format!(
                    "{} · {} · {}",
                    label(&t["cores"]).replace("{count}", &h.cores.to_string()),
                    label(&t["threads"]).replace("{count}", &h.logical.to_string()),
                    label(&t["base"]).replace("{speed}", &h.base)
                ),
                0,
            ),
            (
                label(&self.common["resource"]["memory"]),
                format!("{:.1} GiB", self.sample.capacity as f64 / 1048576.),
                format!(
                    "{:.1} GiB  /  {:.1} GiB",
                    self.sample.memory_kib as f64 / 1048576.,
                    self.sample.capacity as f64 / 1048576.
                ),
                1,
            ),
        ];
        for (id, disk) in &h.disks {
            rows.push((
                label(&t["disk"]),
                disk.model.clone(),
                format!("{} · {} · {id}", disk.capacity, disk.kind),
                2,
            ));
        }
        rows.push((label(&t["gpu"]), h.gpu.clone(), h.gpu_temp.clone(), 4));
        let text = rows
            .iter()
            .map(|(a, b, c, _)| format!("{a}  {b}  {c}"))
            .collect::<Vec<_>>()
            .join("\n");
        column()
            .id("overview")
            .w(px(346.))
            .flex_shrink_0()
            .h_full()
            .border_l_1()
            .border_color(rgb(EDGE))
            .overflow_y_scroll()
            .p_4()
            .gap_5()
            .child(
                horizontal()
                    .gap_3()
                    .child(glyph("monitor", 30.))
                    .child(div().text_size(px(18.)).child(label(&t["title"])))
                    .child(div().flex_1())
                    .child(
                        button("copy", "⧉").on_click(cx.listener(move |_, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                        })),
                    )
                    .child(button("hide", "◉").on_click(cx.listener(|this, _, _, cx| {
                        this.panel = false;
                        cx.notify();
                    }))),
            )
            .child(
                column()
                    .flex_shrink_0()
                    .text_color(rgb(MUTED))
                    .text_size(px(12.))
                    .gap_2()
                    .p_3()
                    .border_1()
                    .border_color(rgb(0xd4dde7))
                    .rounded_md()
                    .child(
                        horizontal()
                            .id("tips")
                            .cursor_pointer()
                            .justify_between()
                            .child(format!("♧   {}", label(&t["tips"])))
                            .child(if self.tips { "⌃" } else { "⌄" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tips = !this.tips;
                                cx.notify();
                            })),
                    )
                    .when(self.tips, |d| {
                        d.child(format!("➤   {}", label(&t["selectTip"])))
                            .child(format!(
                                "◫   {}",
                                label(&t["closeTip"]).replace("{icon}", "◫")
                            ))
                    }),
            )
            .children(rows.into_iter().map(|(a, b, c, i)| {
                div()
                    .flex()
                    .flex_shrink_0()
                    .px_2()
                    .gap_3()
                    .child(
                        horizontal()
                            .size(px(32.))
                            .justify_center()
                            .rounded_lg()
                            .bg(rgba(COLORS[i] << 8 | 24))
                            .text_color(rgb(COLORS[i]))
                            .text_size(px(18.))
                            .child(glyph(["cpu", "memory", "disk", "", "gpu"][i], 17.)),
                    )
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_color(rgb(MUTED)).text_size(px(12.)).child(a))
                            .child(b)
                            .child(div().text_color(rgb(MUTED)).text_size(px(12.)).child(c)),
                    )
            }))
    }
    fn header(&mut self, cx: &mut Context<Self>, width: f32) -> gpui::Div {
        let drag_window = |event: &gpui::MouseDownEvent, w: &mut Window, _: &mut gpui::App| {
            if event.click_count >= 2 {
                w.zoom_window();
            } else {
                w.start_window_move();
            }
        };
        let mut title = horizontal().h(px(41.)).child(
            horizontal()
                .flex_1()
                .h_full()
                .pl_1()
                .gap_3()
                .on_mouse_down(MouseButton::Left, drag_window)
                .child(img(self.logo.clone()).size(px(22.)))
                .child("Argus"),
        );
        if !matches!(
            self.page,
            Page::Performance | Page::History | Page::Components | Page::Settings
        ) {
            let query = match self.page {
                Page::Processes => &self.view.query,
                Page::Services => &self.services_ui.query,
                Page::Startup => &self.startup_ui.query,
                Page::Connections => &self.connections_ui.query,
                Page::Performance | Page::History | Page::Components | Page::Settings => {
                    unreachable!()
                }
            };
            let placeholder = match self.page {
                Page::Processes => label(&self.shell["search"]["processes"]),
                Page::Services => label(&self.services_l10n["search"]),
                Page::Startup => label(&self.startup_l10n["search"]),
                Page::Connections => label(&self.connections_l10n["search"]),
                Page::Performance | Page::History | Page::Components | Page::Settings => {
                    unreachable!()
                }
            };
            let is_empty = query.is_empty();
            let focused = self.search;
            let caret_lit = self.search_caret.is_visible();
            let caret = || {
                div()
                    .w(px(1.5))
                    .h(px(15.))
                    .flex_shrink_0()
                    .rounded_full()
                    .when(caret_lit, |d| d.bg(rgb(BLUE)))
            };
            let query_owned = query.clone();
            title = title.child(
                horizontal()
                    .id("search")
                    .relative()
                    .w(px((width * 0.30).clamp(240., 480.)))
                    .h(px(32.))
                    .px_2()
                    .gap_2()
                    .rounded_md()
                    .border_1()
                    .when(focused, |d| {
                        d.bg(rgb(0xffffff)).border_color(rgb(BLUE)).shadow_xs()
                    })
                    .when(!focused, |d| {
                        d.bg(rgba(0xffffffcc))
                            .border_color(rgb(EDGE))
                            .hover(|h| h.bg(rgb(0xffffff)).border_color(rgb(0x9fb3c8)))
                    })
                    .cursor_text()
                    .child(glyph_colored(
                        "search",
                        15.,
                        if focused { BLUE } else { MUTED },
                    ))
                    .child(
                        horizontal()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .when(is_empty && focused, |d| {
                                d.child(caret()).child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .ml(px(1.))
                                        .truncate()
                                        .text_color(rgb(0x9aa0b4))
                                        .child(placeholder.clone()),
                                )
                            })
                            .when(is_empty && !focused, |d| {
                                d.child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_color(rgb(0x858aa2))
                                        .child(placeholder),
                                )
                            })
                            .when(!is_empty && focused, |d| {
                                d.child(self.input_text(&query_owned, caret_lit))
                            })
                            .when(!is_empty && !focused, |d| {
                                d.child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_color(rgb(INK))
                                        .child(query_owned),
                                )
                            })
                            .when(focused, |d| {
                                use super::text_input::Target;
                                let target = match self.page {
                                    Page::Processes => Target::Processes,
                                    Page::Services => Target::Services,
                                    Page::Startup => Target::Startup,
                                    Page::Connections => Target::Connections,
                                    Page::Performance
                                    | Page::History
                                    | Page::Components
                                    | Page::Settings => {
                                        unreachable!()
                                    }
                                };
                                d.child(self.text_input_surface(cx, target))
                            }),
                    )
                    .when(is_empty && !focused, |d| {
                        d.child(
                            div()
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(rgb(EDGE))
                                .bg(rgba(0xffffff99))
                                .text_size(px(11.))
                                .text_color(rgb(MUTED))
                                .child("Ctrl+F"),
                        )
                    })
                    .when(!is_empty, |d| {
                        d.child(
                            div()
                                .id("clear")
                                .px(px(4.))
                                .cursor_pointer()
                                .text_size(px(12.))
                                .text_color(rgb(MUTED))
                                .hover(|h| h.text_color(rgb(INK)))
                                .child("×")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        match this.page {
                                            Page::Processes => {
                                                this.view.query.clear();
                                                this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                                            }
                                            Page::Services => {
                                                this.services_ui.query.clear();
                                                this.services_ui
                                                    .scroll
                                                    .scroll_to_item(0, ScrollStrategy::Top);
                                            }
                                            Page::Startup => {
                                                this.startup_ui.query.clear();
                                                this.startup_ui
                                                    .scroll
                                                    .scroll_to_item(0, ScrollStrategy::Top);
                                            }
                                            Page::Connections => {
                                                this.connections_ui.query.clear();
                                                this.connections_ui
                                                    .scroll
                                                    .scroll_to_item(0, ScrollStrategy::Top);
                                            }
                                            Page::Performance
                                            | Page::History
                                            | Page::Components
                                            | Page::Settings => {}
                                        }
                                        if this.search {
                                            this.reset_search_caret(cx);
                                        }
                                        cx.notify();
                                    }),
                                ),
                        )
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, w, cx| {
                            cx.stop_propagation();
                            this.focus.focus(w, cx);
                            this.focus_search(cx);
                            cx.notify();
                        }),
                    )
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        if this.blur_search() {
                            cx.notify();
                        }
                    })),
            );
        }
        title = title.child(
            horizontal()
                .flex_1()
                .h_full()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .on_mouse_down(MouseButton::Left, drag_window),
                )
                .children(["−", "□", "×"].into_iter().enumerate().map(|(i, s)| {
                    horizontal()
                        .id(("win", i))
                        .flex_shrink_0()
                        .justify_center()
                        .w(px(46.))
                        .h_full()
                        .hover(move |d| d.bg(rgb(if i == 2 { 0xffaaaa } else { EDGE })))
                        .text_size(px(16.))
                        .child(s)
                        .on_click(cx.listener(move |this, _, w, _| match i {
                            0 => w.minimize_window(),
                            1 => w.zoom_window(),
                            _ => {
                                this.remember_window_size(w);
                                w.remove_window();
                            }
                        }))
                })),
        );
        let mut nav = horizontal().h(px(41.)).gap_2();
        let active_index = match self.page {
            Page::Processes => 0,
            Page::Performance => 1,
            Page::Services => 2,
            Page::Startup => 3,
            Page::Connections => 4,
            Page::History => 5,
            Page::Components => 6,
            Page::Settings => 7,
        };
        for (i, key) in [
            "processes",
            "performance",
            "services",
            "startup",
            "network",
            "history",
            "components",
            "settings",
            "about",
        ]
        .into_iter()
        .enumerate()
        {
            let active = i == active_index;
            nav = nav.child(
                column()
                    .id(("page", i))
                    .w(px(44.))
                    .items_center()
                    .gap_1()
                    .pt_1()
                    .text_color(rgb(if active {
                        INK
                    } else if i < 8 {
                        MUTED
                    } else {
                        0x858998
                    }))
                    .child(label(&self.shell["page"][key]))
                    .child(
                        div()
                            .w(px(16.))
                            .h(px(3.))
                            .rounded_full()
                            .when(active, |d| d.bg(rgb(BLUE))),
                    )
                    .when(i < 8, |d| {
                        let target = match i {
                            0 => Page::Processes,
                            1 => Page::Performance,
                            2 => Page::Services,
                            3 => Page::Startup,
                            4 => Page::Connections,
                            5 => Page::History,
                            6 => Page::Components,
                            _ => Page::Settings,
                        };
                        d.cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.switch_page(target, cx);
                            }))
                    }),
            );
        }
        nav = nav.child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .on_mouse_down(MouseButton::Left, drag_window),
        );
        if self.page == Page::Processes {
            for (tree, id, symbol) in [
                (false, "apps", "⊞"),
                (true, "tree", "⊢"),
                (false, "list", "☷"),
            ] {
                nav = nav.child(
                    button(id, symbol)
                        .when(
                            tree == self.view.tree && self.view.apps == (id == "apps"),
                            |d| d.text_color(rgb(BLUE)).bg(rgb(0xffffff)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.view.tree = tree;
                            this.view.apps = id == "apps";
                            this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                            cx.notify();
                        })),
                );
            }
            let favorite = self
                .selected
                .is_some_and(|id| self.view.favorites.contains(&id));
            nav = nav
                .child(
                    button("favorite", if favorite { "★" } else { "☆" })
                        .when(self.selected.is_none(), |d| d.text_color(rgb(MUTED)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(id) = this.selected
                                && !this.view.favorites.insert(id)
                            {
                                this.view.favorites.remove(&id);
                            }
                            cx.notify();
                        })),
                )
                .child(
                    button("filter", if self.view.hide_idle { "◉" } else { "⊘" })
                        .when(self.view.hide_idle, |d| d.text_color(rgb(BLUE)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.view.hide_idle = !this.view.hide_idle;
                            cx.notify();
                        })),
                );
            nav = nav.child(
                button("panel", "◫")
                    .when(self.panel, |d| d.text_color(rgb(BLUE)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.panel = !this.panel;
                        cx.notify();
                    })),
            );
        } else if self.page == Page::Services {
            let selected_info = self.selected_visible_service().map(|s| {
                (
                    s.scope,
                    s.unit.clone(),
                    s.display_name.clone(),
                    s.can_perform_start(),
                    s.can_perform_stop(),
                    s.can_perform_restart(),
                )
            });
            let busy = self.services_ui.busy;
            let specs = [
                (
                    "svc-start",
                    "play",
                    label(&self.services_l10n["control"]["start"]),
                    selected_info.as_ref().is_some_and(|s| s.3) && !busy,
                    ServiceAction::Start,
                ),
                (
                    "svc-stop",
                    "stop",
                    label(&self.services_l10n["control"]["stop"]),
                    selected_info.as_ref().is_some_and(|s| s.4) && !busy,
                    ServiceAction::Stop,
                ),
                (
                    "svc-restart",
                    "restart",
                    label(&self.services_l10n["control"]["restart"]),
                    selected_info.as_ref().is_some_and(|s| s.5) && !busy,
                    ServiceAction::Restart,
                ),
            ];
            let target_item = selected_info.map(|(scope, unit, disp, _, _, _)| (scope, unit, disp));
            for (btn_id, icon, tip, enabled, action) in specs {
                let mut btn = horizontal()
                    .id(btn_id)
                    .justify_center()
                    .size(px(31.))
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(EDGE))
                    .bg(rgba(if enabled { 0xffffffaa } else { 0xffffff66 }))
                    .tooltip(move |_, cx| cx.new(|_| services_page::ServiceTip(tip.clone())).into())
                    .child(glyph_colored(
                        icon,
                        16.,
                        if enabled { INK } else { 0xa9aebc },
                    ));
                if enabled && let Some((scope, unit, disp)) = target_item.clone() {
                    btn = btn
                        .cursor_pointer()
                        .hover(|d| d.bg(rgb(0xe4eff9)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.run_service_control(scope, unit.clone(), disp.clone(), action, cx);
                        }));
                }
                nav = nav.child(btn);
            }
            nav = nav.child(div().w(px(1.)).h(px(18.)).mx(px(2.)).bg(rgb(EDGE)));
        } else if self.page == Page::Connections {
            use crate::connections::ConnectionView;

            let view_apps_tip = label(&self.shell["viewMode"]["apps"]["label"]);
            let view_list_tip = label(&self.shell["viewMode"]["list"]["label"]);
            let current_view = self.connections_ui.view;

            let mut seg = horizontal()
                .p(px(2.))
                .gap(px(2.))
                .rounded_md()
                .border_1()
                .border_color(rgb(EDGE))
                .bg(rgba(0xffffff77));

            for (btn_id, icon, target_view, tip) in [
                (
                    "conn-view-apps",
                    "apps",
                    ConnectionView::Apps,
                    view_apps_tip,
                ),
                (
                    "conn-view-list",
                    "list",
                    ConnectionView::List,
                    view_list_tip,
                ),
            ] {
                let selected = current_view == target_view;
                seg = seg.child(
                    horizontal()
                        .id(btn_id)
                        .justify_center()
                        .size(px(27.))
                        .rounded(px(4.))
                        .cursor_pointer()
                        .when(selected, |d| {
                            d.bg(rgb(0xffffff)).border_1().border_color(rgb(0xd4dde7))
                        })
                        .when(!selected, |d| d.hover(|h| h.bg(rgb(0xe4eff9))))
                        .tooltip(move |_, cx| {
                            cx.new(|_| services_page::ServiceTip(tip.clone())).into()
                        })
                        .child(glyph_colored(
                            icon,
                            15.,
                            if selected { BLUE } else { MUTED },
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.connections_ui.view = target_view;
                            this.connections_ui.filter_menu = None;
                            this.connections_ui.context_menu = None;
                            this.connections_ui
                                .scroll
                                .scroll_to_item(0, ScrollStrategy::Top);
                            cx.notify();
                        })),
                );
            }

            let hide_sys = self.connections_ui.hide_system;
            let hide_tip = if hide_sys {
                label(&self.processes_l10n["visibility"]["show"])
            } else {
                label(&self.processes_l10n["visibility"]["networkHint"])
            };
            let hide_btn = horizontal()
                .id("conn-hide-system")
                .justify_center()
                .size(px(31.))
                .rounded_md()
                .border_1()
                .cursor_pointer()
                .when(hide_sys, |d| d.border_color(rgb(BLUE)).bg(rgba(0x006ac722)))
                .when(!hide_sys, |d| {
                    d.border_color(rgb(EDGE))
                        .bg(rgba(0xffffffaa))
                        .hover(|h| h.bg(rgb(0xe4eff9)))
                })
                .tooltip(move |_, cx| {
                    cx.new(|_| services_page::ServiceTip(hide_tip.clone()))
                        .into()
                })
                .child(glyph_colored(
                    "filter",
                    16.,
                    if hide_sys { BLUE } else { INK },
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.connections_ui.hide_system = !this.connections_ui.hide_system;
                    this.connections_ui.filter_menu = None;
                    this.connections_ui.context_menu = None;
                    this.connections_ui
                        .scroll
                        .scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }));

            nav = nav
                .child(seg)
                .child(hide_btn)
                .child(div().w(px(1.)).h(px(18.)).mx(px(2.)).bg(rgb(EDGE)));
        }
        nav = nav.child(
            button("refresh", if self.paused { "▶" } else { "⟳" }).on_click(cx.listener(
                |this, _, _, cx| {
                    this.paused = !this.paused;
                    cx.notify();
                },
            )),
        );
        nav = nav.child(button("more", "⋯").on_click(cx.listener(|this, _, _, cx| {
            this.menu = !this.menu;
            cx.notify();
        })));
        column().flex_shrink_0().child(title).child(nav)
    }
    fn footer(&self, cx: &mut Context<Self>) -> gpui::Div {
        let t = &self.shell["status"];
        let h = &self.sample.hw;
        horizontal()
            .h(px(31.))
            .flex_shrink_0()
            .gap_3()
            .px_1()
            .text_size(px(11.))
            .text_color(rgb(MUTED))
            .child(
                div()
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(EDGE))
                    .px_2()
                    .child(format!("v{}", env!("CARGO_PKG_VERSION"))),
            )
            .child(div().flex_1().truncate().child(format!(
                "{} {}     FD {}     {} {}     Slab {}     {} {}",
                label(&t["threads"]),
                self.threads(),
                h.handles,
                label(&t["cached"]),
                h.cached,
                h.slab,
                label(&t["uptime"]),
                h.uptime
            )))
            .child(
                horizontal()
                    .id("interval")
                    .when(self.order_held() && self.page == Page::Processes, |d| {
                        d.child(
                            div()
                                .mr_2()
                                .text_color(rgb(BLUE))
                                .child(label(&t["orderHeld"])),
                        )
                    })
                    .cursor_pointer()
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(EDGE))
                    .px_2()
                    .child(format!(
                        "●  {}  ⌄",
                        label(&t["interval"]).replace("{seconds}", &self.interval.to_string())
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.interval = match this.interval {
                            1 => 2,
                            2 => 5,
                            _ => 1,
                        };
                        this.history.clear();
                        this.cpu_ui.clear();
                        this.disks.clear();
                        this.nics.clear();
                        this.gpus.clear();
                        this.network_hover = None;
                        this.gpu_ui.clear_transient();
                        this.trace.clear();
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("pause")
                    .cursor_pointer()
                    .child(if self.paused { "▶" } else { "Ⅱ" })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.paused = !this.paused;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .border_1()
                    .border_color(rgb(0xb6dacc))
                    .rounded_full()
                    .px_2()
                    .text_color(rgb(0x188254))
                    .child(if self.is_root {
                        label(&self.shell["elevation"]["admin"])
                    } else {
                        label(&self.shell["elevation"]["standard"])
                    }),
            )
    }
}
impl Render for Monitor {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.text_target().is_none() {
            self.input_layout.borrow_mut().clear_surface();
        }
        self.remember_window_size(w);
        let viewport = w.viewport_size();
        let wide = self.panel && viewport.width >= px(880.);
        let width = f32::from(viewport.width);
        let root = column()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::keys))
            .size_full()
            .px(px(14.))
            .text_size(px(13.))
            .line_height(px(18.))
            .text_color(rgb(INK))
            .bg(linear_gradient(
                147.,
                linear_color_stop(rgb(0xf9efe6), 0.),
                linear_color_stop(rgb(0xe5f7fc), 0.52),
            ))
            .child(self.header(cx, width))
            .when(
                self.memory_setup != crate::memory_setup::Setup::Hidden,
                |d| d.child(self.setup_banner(cx)),
            );
        let root = match self.page {
            Page::Performance => root.child(self.performance_page(cx, w)),
            Page::Processes => root
                .child(self.cards(cx))
                .child(self.table(cx, wide, width)),
            Page::Services => root.child(self.services_page(cx, width)),
            Page::Startup => root.child(self.startup_page(cx, width)),
            Page::Connections => root.child(self.connections_page(cx, width)),
            Page::History => root.child(self.history_page(cx, width)),
            Page::Components => root.child(self.components_page(cx)),
            Page::Settings => root.child(self.settings_page(cx)),
        };
        let mut root = root
            .child(self.footer(cx))
            .relative()
            .when(
                self.gpu_ui.dragging.is_some() || self.history_ui.split_dragging(),
                |d| d.cursor_row_resize(),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                if this.history_ui.split_dragging() {
                    if this.page == Page::History && event.pressed_button == Some(MouseButton::Left)
                    {
                        this.history_ui.split_drag_to(event.position.y);
                    } else {
                        this.history_ui.end_split_drag();
                    }
                    cx.notify();
                    return;
                }
                if this.gpu_ui.dragging.is_none() {
                    return;
                }
                if this.page != Page::Performance
                    || !matches!(this.device, Device::Gpu(_))
                    || this.gpu_details
                    || event.pressed_button != Some(MouseButton::Left)
                {
                    this.gpu_ui.end_drag();
                    cx.notify();
                    return;
                }
                this.gpu_ui.drag_to(event.position.y);
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.history_ui.split_dragging() {
                        this.history_ui.end_split_drag();
                        cx.notify();
                    }
                    if this.gpu_ui.dragging.is_some() {
                        this.gpu_ui.end_drag();
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.history_ui.split_dragging() {
                        this.history_ui.end_split_drag();
                        cx.notify();
                    }
                    if this.gpu_ui.dragging.is_some() {
                        this.gpu_ui.end_drag();
                        cx.notify();
                    }
                }),
            );
        if self.page == Page::Performance
            && self.device == Device::Cpu
            && !self.cpu_details
            && let Some(pos) = self.cpu_ui.menu
        {
            root = root.child(self.cpu_menu(pos, cx));
        }
        if self.page == Page::Performance
            && matches!(self.device, Device::Gpu(_))
            && !self.gpu_details
            && let Some(menu) = self.gpu_ui.menu.clone()
        {
            root = root.child(self.gpu_menu(menu, w, cx));
        }
        if self.page == Page::Components
            && let Some(menu) = self.components_ui.threshold_duration_menu.clone()
        {
            root = root.child(self.threshold_duration_menu(menu, w, cx));
        }
        if self.page == Page::Settings
            && let Some(menu) = self.settings_ui.default_page_menu.clone()
        {
            root = root.child(self.default_page_menu(menu, w, cx));
        }
        if self.page == Page::Services {
            if self.services_ui.filter_menu_open {
                root = root.child(self.service_filter_menu(w, cx));
            }
            if let Some(menu) = self.services_ui.context_menu.clone() {
                root = root.child(self.service_context_menu(menu, w, cx));
            }
            if let Some(modal) = self.services_ui.delete_modal.clone() {
                root = root.child(self.service_delete_modal(modal, cx));
            }
            if let Some(modal) = self.services_ui.note_modal.clone() {
                root = root.child(self.service_note_modal(modal, cx));
            }
        }
        if self.page == Page::Startup {
            if self.startup_ui.filter_menu_open {
                root = root.child(self.startup_filter_menu(w, cx));
            }
            if let Some(menu) = self.startup_ui.context_menu.clone() {
                root = root.child(self.startup_context_menu(menu, w, cx));
            }
            if let Some(modal) = self.startup_ui.delete_modal.clone() {
                root = root.child(self.startup_delete_modal(modal, cx));
            }
            if let Some(modal) = self.startup_ui.note_modal.clone() {
                root = root.child(self.startup_note_modal(modal, cx));
            }
        }
        if self.page == Page::Connections {
            if let Some(menu) = self.connections_ui.filter_menu {
                root = root.child(self.connection_filter_menu(menu, w, cx));
            }
            if let Some(menu) = self.connections_ui.context_menu.clone() {
                root = root.child(self.connection_context_menu(menu, w, cx));
            }
            if let Some(modal) = self.connections_ui.end_modal.clone() {
                root = root.child(self.connection_end_modal(modal, cx));
            }
            if let Some(modal) = self.connections_ui.note_modal.clone() {
                root = root.child(self.connection_note_modal(modal, cx));
            }
        }
        if let Some(toast) = &self.services_ui.toast {
            root = root.child(self.service_toast(toast));
        }
        if self.menu {
            root = root.child(
                column()
                    .id("periods")
                    .absolute()
                    .top(px(80.))
                    .right(px(14.))
                    .w(px(162.))
                    .p_2()
                    .rounded_lg()
                    .bg(rgb(0xffffff))
                    .shadow_md()
                    .occlude()
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.menu = false;
                        cx.notify();
                    }))
                    .children([1u64, 2, 5].into_iter().map(|seconds| {
                        div()
                            .id(("seconds", seconds as usize))
                            .p_2()
                            .cursor_pointer()
                            .hover(|d| d.bg(rgb(EDGE)))
                            .when(seconds == self.interval, |d| d.text_color(rgb(BLUE)))
                            .child(
                                label(&self.shell["status"]["interval"])
                                    .replace("{seconds}", &seconds.to_string()),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.menu = false;
                                if this.interval != seconds {
                                    this.interval = seconds;
                                    this.history.clear();
                                    this.cpu_ui.clear();
                                    this.trace.clear();
                                    this.disks.clear();
                                    this.nics.clear();
                                    this.gpus.clear();
                                    this.network_hover = None;
                                    this.gpu_ui.clear_transient();
                                }
                                cx.notify();
                            }))
                    })),
            );
        }
        use gpui::ResizeEdge;
        for (i, edge) in [
            ResizeEdge::Top,
            ResizeEdge::Right,
            ResizeEdge::Bottom,
            ResizeEdge::Left,
            ResizeEdge::BottomRight,
        ]
        .into_iter()
        .enumerate()
        {
            root = root.child(
                div()
                    .absolute()
                    .when(i == 0 || i == 2, |d| d.left_0().right_0().h(px(4.)))
                    .when(i == 1 || i == 3, |d| d.top_0().bottom_0().w(px(4.)))
                    .when(i == 0, |d| d.top_0())
                    .when(i == 1, |d| d.right_0())
                    .when(i == 2, |d| d.bottom_0())
                    .when(i == 3, |d| d.left_0())
                    .when(i == 4, |d| d.right_0().bottom_0().size(px(10.)))
                    .on_mouse_down(MouseButton::Left, move |_, w, _| {
                        w.start_window_resize(edge)
                    }),
            );
        }
        root
    }
}
