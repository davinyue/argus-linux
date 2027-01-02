use super::*;
use crate::settings::{NavPosition, OverviewStripMode, ThemeMode, tr};
use gpui::{ClipboardItem, FontWeight, MouseButton, linear_color_stop, linear_gradient, rgba};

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
        "pause" => "M8 5H10V19H8ZM14 5H16V19H14Z",
        "stop" => "M6 6H18V18H6Z",
        "terminal" => {
            "M4 5H20Q21 5 21 6V18Q21 19 20 19H4Q3 19 3 18V6Q3 5 4 5ZM7 10L10 12.5L7 15M12 15H17"
        }
        "pointer" => "M5 4L19 10L12.5 12.5L10 19L5 4Z",
        "restart" => "M21 12A9 9 0 1 1 18.3 5.7M21 4V9H16",
        "go_to" => "M5 12H19M13 6L19 12L13 18",
        "folder" => "M3 6H9L11 8H21V19H3Z",
        "trash" => "M4 7H20M9 7V4H15V7M6 7L7 20H17L18 7M10 11V16M14 11V16",
        "pin" => "M9 4H15L14 10L17 13V15H13V21H11V15H7V13L10 10Z",
        "unpin" => "M9 4H15L14 10L17 13V15H13V21H11V15H7V13L10 10ZM3 3L21 21",
        "note" => "M5 3H16L19 6V21H5ZM8 10H16M8 14H14",
        "chevron_down" => "M6 9L12 15L18 9",
        "chevron_up" => "M6 15L12 9L18 15",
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
        "globe" => {
            "M12 21A9 9 0 1 0 12 3A9 9 0 1 0 12 21ZM3.6 9H20.4M3.6 15H20.4M12 3A14 14 0 0 1 12 21M12 3A14 14 0 0 0 12 21"
        }
        "contrast" => {
            "M12 21A9 9 0 1 0 12 3A9 9 0 1 0 12 21ZM12 3V21M12 8L18 8M12 12L20 12M12 16L18 16"
        }
        "sidebar" => "M4 4H20Q21 4 21 5V19Q21 20 20 20H4Q3 20 3 19V5Q3 4 4 4ZM9 4V20",
        "nav_top" => "M4 4H20Q21 4 21 5V19Q21 20 20 20H4Q3 20 3 19V5Q3 4 4 4ZM3 9H21",
        "menu_hamburger" => "M4 6H20M4 12H20M4 18H20",
        "zoom_in" => "M17 10A7 7 0 1 1 3 10A7 7 0 1 1 17 10M15 15L21 21M10 7V13M7 10H13",
        "font_size" => "M3 7V5H13V7M8 5V19M5.5 19H10.5M14 12V10.5H21V12M17.5 10.5V19M15.5 19H19.5",
        "type_t" => "M5 6V4H19V6M12 4V20M9 20H15",
        "code" => "M8 7L3 12L8 17M16 7L21 12L16 17M13.5 5L10.5 19",
        "gauge" => "M4.5 16.5A9 9 0 1 1 19.5 16.5M12 13L16 9M12 13A1 1 0 1 1 12 13.01",
        "users" => {
            "M9 11A4 4 0 1 0 9 3A4 4 0 1 0 9 11ZM3 20C3 16.7 5.7 14 9 14C12.3 14 15 16.7 15 20M16 4A3.5 3.5 0 0 1 16 10.5M17.5 14.3C19.6 15.1 21 17.3 21 20"
        }
        "sort_pause" => "M7 4V20M7 20L4 17M7 20L10 17M14 6V18M19 6V18",
        "tag" => "M4 12V5Q4 4 5 4H12L20 12L13 19L4 12ZM8.5 8.5H8.51",
        "plus" => "M12 5V19M5 12H19",
        "services_nav" => {
            "M12 15A3 3 0 1 0 12 9A3 3 0 1 0 12 15ZM12 2V5M12 19V22M2 12H5M19 12H22M4.9 4.9L7 7M17 17L19.1 19.1M19.1 4.9L17 7M7 17L4.9 19.1"
        }
        "components_nav" => "M4 4H10V10H4ZM14 4H20V10H14ZM4 14H10V20H4ZM14 17H20M17 14V20",
        "settings_nav" => "M4 6H20M4 12H20M4 18H20M9 4V8M15 10V14M10 16V20",
        "about_nav" => "M12 21A9 9 0 1 0 12 3A9 9 0 1 0 12 21ZM12 11V16M12 8H12.01",
        "stopwatch" => "M10 2H14M12 14L15 11M12 21A8 8 0 1 0 12 5A8 8 0 1 0 12 21Z",
        "minimize_arrows" => "M4 14H10V20M20 10H14V4M14 10L21 3M3 21L10 14",
        "binary_bytes" => {
            "M6 4A2 3 0 1 0 6 10A2 3 0 1 0 6 4ZM14 4H16V10M14 10H18M5 14H7V20M5 20H9M16 14A2 3 0 1 0 16 20A2 3 0 1 0 16 14Z"
        }
        "arrows_up_down" => "M7 20V4M7 4L3 8M7 4L11 8M17 4V20M17 20L13 16M17 20L21 16",
        "layers" => "M12 3L2 8.5L12 14L22 8.5L12 3ZM2 13.5L12 19L22 13.5M2 17.5L12 23L22 17.5",
        "calendar" => {
            "M4 5H20Q21 5 21 6V20Q21 21 20 21H4Q3 21 3 20V6Q3 5 4 5ZM16 2V6M8 2V6M3 10H21"
        }
        "chart_line" => "M3 3V20H21M7 15L11 10L15 13L20 7",
        "database" => {
            "M4 6A8 3 0 1 0 20 6A8 3 0 1 0 4 6ZM4 6V18A8 3 0 0 0 20 18V6M4 12A8 3 0 0 0 20 12"
        }
        "download" => "M12 3V15M12 15L7 10M12 15L17 10M4 17V20H20V17",
        "upload" => "M12 15V3M12 3L7 8M12 3L17 8M4 17V20H20V17",
        "bell" => "M18 8A6 6 0 0 0 6 8C6 15 3 17 3 17H21C21 17 18 15 18 8ZM10 21A2 2 0 0 0 14 21",
        "sparkles" => {
            "M12 3L13.8 8.2L19 10L13.8 11.8L12 17L10.2 11.8L5 10L10.2 8.2L12 3ZM19 15L19.9 17.1L22 18L19.9 18.9L19 21L18.1 18.9L16 18L18.1 17.1L19 15Z"
        }
        "star" => {
            "M12 3L14.9 8.9L21.4 9.8L16.7 14.4L17.8 20.9L12 17.8L6.2 20.9L7.3 14.4L2.6 9.8L9.1 8.9L12 3Z"
        }
        "archive_box" => "M3 6H21V10H3ZM5 10V19Q5 20 6 20H18Q19 20 19 19V10M10 14H14",
        "scroll_text" => {
            "M6 3H18Q20 3 20 5V17Q20 20 17 20H7Q4 20 4 17V15H16V17M6 3Q4 3 4 5V15M8 7H16M8 11H14"
        }
        _ => "M3 3H21V21H3ZM3 8H21M7 12H13M7 16H17",
    };
    gpui::svg()
        .size(px(size))
        .data(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><path d="{path}" fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>"#).as_bytes())
        .text_color(rgb(color))
}
pub(super) fn glyph(id: &str, size: f32) -> gpui::Svg {
    let p = theme::palette();
    let color = match id {
        "cpu" => p.colors[0],
        "memory" => p.colors[1],
        "disk" => p.colors[2],
        "panel" => p.blue,
        _ => p.ink,
    };
    glyph_colored(id, size, color)
}
fn button(id: &'static str, text: &str) -> gpui::Stateful<gpui::Div> {
    toolbar_button(id, text, true)
}

fn toolbar_button(id: &'static str, text: &str, enabled: bool) -> gpui::Stateful<gpui::Div> {
    let p = theme::palette();
    let scale = theme::ui_scale();
    horizontal()
        .id(id)
        .justify_center()
        .size(theme::spx(31.))
        .rounded_md()
        .border_1()
        .border_color(rgb(p.edge))
        .bg(rgba(p.button_bg_rgba))
        .when(enabled, |d| {
            d.cursor_pointer().hover(move |d| d.bg(rgb(p.button_hover)))
        })
        .when(!enabled, |d| d.text_color(rgb(p.muted)).opacity(0.45))
        .text_size(theme::fpx(17.))
        .child(if matches!(id, "favorite" | "more") || text == "▶" {
            div().child(text.to_owned()).into_any_element()
        } else {
            glyph(id, 16. * scale).into_any_element()
        })
}
fn toolbar_glyph_button(
    id: &'static str,
    icon_id: &'static str,
    active: bool,
) -> gpui::Stateful<gpui::Div> {
    let p = theme::palette();
    let scale = theme::ui_scale();
    horizontal()
        .id(id)
        .justify_center()
        .size(theme::spx(31.))
        .rounded_md()
        .border_1()
        .border_color(rgb(if active { p.edge_soft } else { p.edge }))
        .bg(if active {
            rgb(p.card).into()
        } else {
            rgba(p.button_bg_rgba)
        })
        .cursor_pointer()
        .hover(move |d| d.bg(rgb(p.button_hover)))
        .child(glyph_colored(
            icon_id,
            16. * scale,
            if active { p.blue } else { p.ink },
        ))
}
impl Monitor {
    fn setup_banner(&self, cx: &mut Context<Self>) -> gpui::Div {
        use crate::memory_setup::Setup;
        let p = theme::palette();
        let t = &self.perf["memory"];
        let key = match self.memory_setup {
            Setup::Failed => "setupFailed",
            Setup::Installing => "installing",
            _ => "setupOffer",
        };
        horizontal()
            .bg(rgb(p.panel))
            .border_1()
            .border_color(rgb(p.edge))
            .rounded_md()
            .px_3()
            .py_2()
            .mb_2()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .text_size(theme::fpx(12.))
                    .child(label(&t[key])),
            )
            .when(
                self.memory_setup != Setup::Installing && self.settings_ui.memory_busy.is_none(),
                |d| {
                    d.child(
                        div()
                            .id("install-memory")
                            .cursor_pointer()
                            .px_3()
                            .py_1()
                            .bg(rgb(p.blue))
                            .text_color(rgb(p.on_accent))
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
        let p = theme::palette();
        let t = &self.perf["cpu"];
        let key = match self.rapl_setup {
            Setup::Failed => "raplFailed",
            Setup::Enabling => "enablingRapl",
            _ => "raplOffer",
        };
        horizontal()
            .flex_shrink_0()
            .bg(rgb(p.panel))
            .border_1()
            .border_color(rgb(p.edge))
            .rounded_md()
            .px_3()
            .py_2()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .text_size(theme::fpx(12.))
                    .child(label(&t[key])),
            )
            .when(self.rapl_setup != Setup::Enabling, |d| {
                d.child(
                    div()
                        .id("enable-rapl")
                        .cursor_pointer()
                        .px_3()
                        .py_1()
                        .bg(rgb(p.blue))
                        .text_color(rgb(p.on_accent))
                        .rounded_md()
                        .child(label(&t["enableRapl"]))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.start_rapl_authorize(cx);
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
        let p = theme::palette();
        let scale = theme::ui_scale();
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
                crate::units::format_kib_gb(self.sample.capacity),
                format!(
                    "{}  /  {}",
                    crate::units::format_kib_gb(self.sample.memory_kib),
                    crate::units::format_kib_gb(self.sample.capacity)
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
        let icon_alpha = if theme::is_dark() { 36 } else { 24 };
        column()
            .id("overview")
            .w(theme::spx(346.))
            .flex_shrink_0()
            .h_full()
            .border_l_1()
            .border_color(rgb(p.edge))
            .overflow_y_scroll()
            .p_4()
            .gap_5()
            .child(
                horizontal()
                    .gap_3()
                    .child(glyph("monitor", 30. * scale))
                    .child(div().text_size(theme::fpx(18.)).child(label(&t["title"])))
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
                    .text_color(rgb(p.muted))
                    .text_size(theme::fpx(12.))
                    .gap_2()
                    .p_3()
                    .border_1()
                    .border_color(rgb(p.edge_soft))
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
            .children(rows.into_iter().map(move |(a, b, c, i)| {
                div()
                    .flex()
                    .flex_shrink_0()
                    .px_2()
                    .gap_3()
                    .child(
                        horizontal()
                            .size(theme::spx(32.))
                            .justify_center()
                            .rounded_lg()
                            .bg(rgba(p.colors[i] << 8 | icon_alpha))
                            .text_color(rgb(p.colors[i]))
                            .text_size(theme::fpx(18.))
                            .child(glyph(["cpu", "memory", "disk", "", "gpu"][i], 17. * scale)),
                    )
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_color(rgb(p.muted))
                                    .text_size(theme::fpx(12.))
                                    .child(a),
                            )
                            .child(b)
                            .child(
                                div()
                                    .text_color(rgb(p.muted))
                                    .text_size(theme::fpx(12.))
                                    .child(c),
                            ),
                    )
            }))
    }
    fn drag_window(event: &gpui::MouseDownEvent, w: &mut Window, _: &mut gpui::App) {
        if event.click_count >= 2 {
            w.zoom_window();
        } else {
            w.start_window_move();
        }
    }

    fn active_page_index(&self) -> usize {
        match self.page {
            Page::Processes => 0,
            Page::Performance => 1,
            Page::Services => 2,
            Page::Startup => 3,
            Page::Connections => 4,
            Page::History => 5,
            Page::Components => 6,
            Page::Settings => 7,
            Page::About => 8,
        }
    }

    fn title_bar(&mut self, cx: &mut Context<Self>, width: f32) -> gpui::Div {
        let p = theme::palette();
        let scale = theme::ui_scale();
        let mut title = horizontal().h(theme::spx(41.)).flex_shrink_0().child(
            horizontal()
                .flex_1()
                .h_full()
                .pl_1()
                .gap_3()
                .on_mouse_down(MouseButton::Left, Self::drag_window)
                .child(img(self.logo.clone()).size(theme::spx(22.)))
                .child("Argus"),
        );
        if !matches!(
            self.page,
            Page::Performance | Page::History | Page::Components | Page::Settings | Page::About
        ) {
            let query = match self.page {
                Page::Processes => &self.view.query,
                Page::Services => &self.services_ui.query,
                Page::Startup => &self.startup_ui.query,
                Page::Connections => &self.connections_ui.query,
                Page::Performance
                | Page::History
                | Page::Components
                | Page::Settings
                | Page::About => {
                    unreachable!()
                }
            };
            let placeholder = match self.page {
                Page::Processes => label(&self.shell["search"]["processes"]),
                Page::Services => label(&self.services_l10n["search"]),
                Page::Startup => label(&self.startup_l10n["search"]),
                Page::Connections => label(&self.connections_l10n["search"]),
                Page::Performance
                | Page::History
                | Page::Components
                | Page::Settings
                | Page::About => {
                    unreachable!()
                }
            };
            let is_empty = query.is_empty();
            let focused = self.search;
            let caret_lit = self.search_caret.is_visible();
            let caret = || {
                div()
                    .w(px(1.5))
                    .h(theme::spx(15.))
                    .flex_shrink_0()
                    .rounded_full()
                    .when(caret_lit, |d| d.bg(rgb(p.blue)))
            };
            let query_owned = query.clone();
            title = title.child(
                horizontal()
                    .id("search")
                    .relative()
                    .w(px((width * 0.30).clamp(240. * scale, 480. * scale)))
                    .h(theme::spx(32.))
                    .px_2()
                    .gap_2()
                    .rounded_md()
                    .border_1()
                    .when(focused, |d| {
                        d.bg(rgb(p.input_bg)).border_color(rgb(p.blue)).shadow_xs()
                    })
                    .when(!focused, |d| {
                        d.bg(rgba(p.input_idle_rgba))
                            .border_color(rgb(p.edge))
                            .hover(move |h| h.bg(rgb(p.input_bg)).border_color(rgb(p.edge_hover)))
                    })
                    .cursor_text()
                    .child(glyph_colored(
                        "search",
                        15. * scale,
                        if focused { p.blue } else { p.muted },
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
                                        .text_color(rgb(p.placeholder))
                                        .child(placeholder.clone()),
                                )
                            })
                            .when(is_empty && !focused, |d| {
                                d.child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_color(rgb(p.subtle))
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
                                        .text_color(rgb(p.ink))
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
                                    | Page::Settings
                                    | Page::About => {
                                        unreachable!()
                                    }
                                };
                                d.child(self.text_input_surface(cx, target))
                            }),
                    )
                    .when(is_empty && !focused, |d| {
                        d.child(
                            div()
                                .px(theme::spx(6.))
                                .py(px(1.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(rgb(p.edge))
                                .bg(rgba(p.button_bg_rgba))
                                .text_size(theme::fpx(11.))
                                .text_color(rgb(p.muted))
                                .child("Ctrl+F"),
                        )
                    })
                    .when(!is_empty, |d| {
                        d.child(
                            div()
                                .id("clear")
                                .px(theme::spx(4.))
                                .cursor_pointer()
                                .text_size(theme::fpx(12.))
                                .text_color(rgb(p.muted))
                                .hover(move |h| h.text_color(rgb(p.ink)))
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
                                            | Page::Settings
                                            | Page::About => {}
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
        title.child(
            horizontal()
                .flex_1()
                .h_full()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .on_mouse_down(MouseButton::Left, Self::drag_window),
                )
                .children(["−", "□", "×"].into_iter().enumerate().map(|(i, s)| {
                    horizontal()
                        .id(("win", i))
                        .flex_shrink_0()
                        .justify_center()
                        .w(theme::spx(46.))
                        .h_full()
                        .hover(move |d| d.bg(rgb(if i == 2 { p.close_hover } else { p.edge })))
                        .text_size(theme::fpx(16.))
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
        )
    }

    fn page_toolbar(
        &mut self,
        favorite_target: Option<crate::process_view::Identity>,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let p = theme::palette();
        let scale = theme::ui_scale();
        let mut items: Vec<gpui::AnyElement> = Vec::new();
        if self.page == Page::Processes {
            for (tree, id) in [(false, "apps"), (true, "tree"), (false, "list")] {
                let active = tree == self.view.tree && self.view.apps == (id == "apps");
                items.push(
                    toolbar_glyph_button(id, id, active)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.view.tree = tree;
                            this.view.apps = id == "apps";
                            this.process_context_menu = None;
                            this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                            cx.notify();
                        }))
                        .into_any_element(),
                );
            }
            let favorite = favorite_target.is_some_and(|id| self.view.favorites.contains(&id));
            let tip = label(
                &self.processes_l10n["favorite"][match favorite_target {
                    None => "select",
                    Some(_) if favorite => "remove",
                    Some(_) => "add",
                }],
            );
            items.push(
                toolbar_button(
                    "favorite",
                    if favorite { "★" } else { "☆" },
                    favorite_target.is_some(),
                )
                .when(favorite, |d| d.text_color(rgb(p.blue)))
                .tooltip(move |_, cx| cx.new(|_| services_page::ServiceTip(tip.clone())).into())
                .when_some(favorite_target, |d, id| {
                    d.on_click(cx.listener(move |this, _, _, cx| {
                        if this.selected != Some(id) {
                            return;
                        }
                        if !this.view.favorites.insert(id) {
                            this.view.favorites.remove(&id);
                        }
                        if let Some(index) = this.visible_process_entries().iter().position(|e| {
                            matches!(e, GroupedEntry::Process(entry) if {
                                let r = &this.sample.rows[entry.index];
                                (r.pid, r.start) == id
                            })
                        }) {
                            this.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
                        }
                        cx.notify();
                    }))
                })
                .into_any_element(),
            );

            let hide_sys = self.view.hide_system;
            let hide_tip = if hide_sys {
                label(&self.processes_l10n["visibility"]["show"])
            } else {
                label(&self.processes_l10n["visibility"]["processHint"])
            };
            items.push(
                horizontal()
                    .id("filter")
                    .justify_center()
                    .size(theme::spx(31.))
                    .rounded_md()
                    .border_1()
                    .cursor_pointer()
                    .when(hide_sys, |d| {
                        d.border_color(rgb(p.blue)).bg(rgba(p.blue_soft_rgba))
                    })
                    .when(!hide_sys, |d| {
                        d.border_color(rgb(p.edge))
                            .bg(rgba(p.button_bg_rgba))
                            .hover(move |h| h.bg(rgb(p.button_hover)))
                    })
                    .tooltip(move |_, cx| {
                        cx.new(|_| services_page::ServiceTip(hide_tip.clone()))
                            .into()
                    })
                    .child(glyph_colored(
                        "filter",
                        16. * scale,
                        if hide_sys { p.blue } else { p.ink },
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.view.hide_system = !this.view.hide_system;
                        this.process_context_menu = None;
                        this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                        cx.notify();
                    }))
                    .into_any_element(),
            );

            items.push(
                toolbar_glyph_button("panel", "panel", self.panel)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.panel = !this.panel;
                        cx.notify();
                    }))
                    .into_any_element(),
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
                    .size(theme::spx(31.))
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(p.edge))
                    .bg(rgba(if enabled {
                        p.button_bg_rgba
                    } else {
                        p.button_disabled_rgba
                    }))
                    .tooltip(move |_, cx| cx.new(|_| services_page::ServiceTip(tip.clone())).into())
                    .child(glyph_colored(
                        icon,
                        16. * scale,
                        if enabled { p.ink } else { p.disabled },
                    ));
                if enabled && let Some((scope, unit, disp)) = target_item.clone() {
                    btn = btn
                        .cursor_pointer()
                        .hover(move |d| d.bg(rgb(p.button_hover)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.run_service_control(scope, unit.clone(), disp.clone(), action, cx);
                        }));
                }
                items.push(btn.into_any_element());
            }
            items.push(
                div()
                    .w(px(1.))
                    .h(theme::spx(18.))
                    .mx(theme::spx(2.))
                    .bg(rgb(p.edge))
                    .into_any_element(),
            );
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
                .border_color(rgb(p.edge))
                .bg(rgba(p.segmented_bg_rgba));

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
                        .size(theme::spx(27.))
                        .rounded(px(4.))
                        .cursor_pointer()
                        .when(selected, |d| {
                            d.bg(rgb(p.card)).border_1().border_color(rgb(p.edge_soft))
                        })
                        .when(!selected, |d| d.hover(move |h| h.bg(rgb(p.button_hover))))
                        .tooltip(move |_, cx| {
                            cx.new(|_| services_page::ServiceTip(tip.clone())).into()
                        })
                        .child(glyph_colored(
                            icon,
                            15. * scale,
                            if selected { p.blue } else { p.muted },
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
                .size(theme::spx(31.))
                .rounded_md()
                .border_1()
                .cursor_pointer()
                .when(hide_sys, |d| {
                    d.border_color(rgb(p.blue)).bg(rgba(p.blue_soft_rgba))
                })
                .when(!hide_sys, |d| {
                    d.border_color(rgb(p.edge))
                        .bg(rgba(p.button_bg_rgba))
                        .hover(move |h| h.bg(rgb(p.button_hover)))
                })
                .tooltip(move |_, cx| {
                    cx.new(|_| services_page::ServiceTip(hide_tip.clone()))
                        .into()
                })
                .child(glyph_colored(
                    "filter",
                    16. * scale,
                    if hide_sys { p.blue } else { p.ink },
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

            items.push(seg.into_any_element());
            items.push(hide_btn.into_any_element());
            items.push(
                div()
                    .w(px(1.))
                    .h(theme::spx(18.))
                    .mx(theme::spx(2.))
                    .bg(rgb(p.edge))
                    .into_any_element(),
            );
        }

        items.push(
            button(
                "refresh",
                if self.is_refresh_paused() {
                    "▶"
                } else {
                    "⟳"
                },
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.paused = !this.paused;
                if !this.paused {
                    this.sample_wake_gen = this.sample_wake_gen.wrapping_add(1);
                }
                cx.notify();
            }))
            .into_any_element(),
        );
        items.push(
            button("more", "⋯")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.menu = !this.menu;
                    cx.notify();
                }))
                .into_any_element(),
        );
        items
    }

    fn top_nav(
        &mut self,
        favorite_target: Option<crate::process_view::Identity>,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = theme::palette();
        let active_index = self.active_page_index();
        let mut tabs = horizontal()
            .id("top-nav-tabs")
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_2()
            .overflow_x_scroll();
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
            tabs = tabs.child(
                column()
                    .id(("page", i))
                    .flex_shrink_0()
                    .min_w(theme::spx(44.))
                    .px(theme::spx(4.))
                    .items_center()
                    .gap_1()
                    .pt_1()
                    .text_color(rgb(if active { p.ink } else { p.muted }))
                    .child(label(&self.shell["page"][key]))
                    .child(
                        div()
                            .w(theme::spx(16.))
                            .h(theme::spx(3.))
                            .rounded_full()
                            .when(active, |d| d.bg(rgb(p.blue))),
                    )
                    .when(i < 9, |d| {
                        let target = match i {
                            0 => Page::Processes,
                            1 => Page::Performance,
                            2 => Page::Services,
                            3 => Page::Startup,
                            4 => Page::Connections,
                            5 => Page::History,
                            6 => Page::Components,
                            7 => Page::Settings,
                            _ => Page::About,
                        };
                        d.cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.switch_page(target, cx);
                            }))
                    }),
            );
        }
        tabs = tabs.child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .on_mouse_down(MouseButton::Left, Self::drag_window),
        );
        horizontal()
            .h(theme::spx(41.))
            .gap_2()
            .flex_shrink_0()
            .child(tabs)
            .child(
                horizontal()
                    .flex_shrink_0()
                    .gap_2()
                    .children(self.page_toolbar(favorite_target, cx)),
            )
    }

    fn side_rail(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = theme::palette();
        let scale = theme::ui_scale();
        let active_index = self.active_page_index();
        let expanded = self.nav_expanded;
        let rail_w = if expanded { 152. } else { 46. };
        let toggle_tip = tr(if expanded { "navCollapse" } else { "navExpand" }).to_owned();

        let toggle_btn = horizontal()
            .id("nav-toggle")
            .flex_shrink_0()
            .h(theme::spx(34.))
            .w_full()
            .rounded_md()
            .cursor_pointer()
            .hover(move |h| h.bg(rgb(p.surface_hover)))
            .when(!expanded, |d| d.justify_center())
            .when(expanded, |d| d.px_2().gap_2())
            .tooltip(move |_, cx| {
                cx.new(|_| services_page::ServiceTip(toggle_tip.clone()))
                    .into()
            })
            .child(glyph_colored("menu_hamburger", 16. * scale, p.ink))
            .on_click(cx.listener(|this, _, _, cx| {
                this.nav_expanded = !this.nav_expanded;
                cx.notify();
            }));

        let items = [
            ("processes", "apps"),
            ("performance", "pulse"),
            ("services", "services_nav"),
            ("startup", "power"),
            ("network", "globe"),
            ("history", "history_clock"),
            ("components", "components_nav"),
            ("settings", "settings_nav"),
            ("about", "about_nav"),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (key, icon))| {
            let active = i == active_index;
            let enabled = i < 9;
            let page_label = label(&self.shell["page"][key]);
            let tip_label = page_label.clone();
            let icon_color = if active {
                p.blue
            } else if enabled {
                p.muted
            } else {
                p.subtle
            };
            let text_color = if active {
                p.ink
            } else if enabled {
                p.muted
            } else {
                p.subtle
            };
            horizontal()
                .id(("side-page", i))
                .relative()
                .flex_shrink_0()
                .h(theme::spx(36.))
                .w_full()
                .rounded_md()
                .border_1()
                .when(active, |d| d.bg(rgb(p.card)).border_color(rgb(p.edge)))
                .when(!active, |d| d.border_color(gpui::transparent_black()))
                .when(enabled && !active, |d| {
                    d.hover(move |h| h.bg(rgb(p.surface_hover)))
                })
                .when(enabled, |d| {
                    let target = match i {
                        0 => Page::Processes,
                        1 => Page::Performance,
                        2 => Page::Services,
                        3 => Page::Startup,
                        4 => Page::Connections,
                        5 => Page::History,
                        6 => Page::Components,
                        7 => Page::Settings,
                        _ => Page::About,
                    };
                    d.cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.switch_page(target, cx);
                        }))
                })
                .when(!expanded, |d| {
                    d.justify_center().tooltip(move |_, cx| {
                        cx.new(|_| services_page::ServiceTip(tip_label.clone()))
                            .into()
                    })
                })
                .when(expanded, |d| d.px_2().gap_2())
                .when(active, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(0.))
                            .w(theme::spx(3.))
                            .h(theme::spx(16.))
                            .rounded_full()
                            .bg(rgb(p.blue)),
                    )
                })
                .child(glyph_colored(
                    icon,
                    if expanded { 16. } else { 17. } * scale,
                    icon_color,
                ))
                .when(expanded, |d| {
                    d.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(theme::fpx(12.5))
                            .text_color(rgb(text_color))
                            .when(active, |d| d.font_weight(FontWeight::MEDIUM))
                            .child(page_label),
                    )
                })
        });

        column()
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .py_1()
            .gap_1()
            .w(theme::spx(rail_w))
            .child(toggle_btn)
            .child(
                column()
                    .id("side-rail-items")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap_1()
                    .children(items),
            )
    }

    fn side_subheader(
        &mut self,
        favorite_target: Option<crate::process_view::Identity>,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = theme::palette();
        let active_key = [
            "processes",
            "performance",
            "services",
            "startup",
            "network",
            "history",
            "components",
            "settings",
            "about",
        ][self.active_page_index()];
        horizontal()
            .h(theme::spx(38.))
            .flex_shrink_0()
            .gap_2()
            .child(
                div()
                    .text_size(theme::fpx(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(p.ink))
                    .child(label(&self.shell["page"][active_key])),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .on_mouse_down(MouseButton::Left, Self::drag_window),
            )
            .children(self.page_toolbar(favorite_target, cx))
    }

    fn footer(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = theme::palette();
        let t = &self.shell["status"];
        let h = &self.sample.hw;
        let cached_text = h
            .cached_kib
            .map_or_else(|| h.cached.clone(), crate::units::format_kib);
        let slab_text = h
            .slab_kib
            .map_or_else(|| h.slab.clone(), crate::units::format_kib);
        horizontal()
            .h(theme::spx(31.))
            .flex_shrink_0()
            .gap_3()
            .px_1()
            .text_size(theme::fpx(11.))
            .text_color(rgb(p.muted))
            .child(
                div()
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(p.edge))
                    .px_2()
                    .child(format!("v{}", env!("CARGO_PKG_VERSION"))),
            )
            .child(div().flex_1().truncate().child(format!(
                "{} {}     FD {}     {} {}     Slab {}     {} {}",
                label(&t["threads"]),
                self.threads(),
                h.handles,
                label(&t["cached"]),
                cached_text,
                slab_text,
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
                                .text_color(rgb(p.blue))
                                .child(label(&t["orderHeld"])),
                        )
                    })
                    .cursor_pointer()
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(p.edge))
                    .px_2()
                    .child(format!(
                        "●  {}  ⌄",
                        label(&t["interval"]).replace(
                            "{seconds}",
                            &crate::units::format_interval_seconds(self.interval_ms)
                        )
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let next = match this.interval_ms {
                            500 => 1000,
                            1000 => 2000,
                            2000 => 5000,
                            _ => 500,
                        };
                        this.set_refresh_interval_ms(next, true, cx);
                    })),
            )
            .child(
                div()
                    .id("pause")
                    .cursor_pointer()
                    .child(if self.is_refresh_paused() {
                        "▶"
                    } else {
                        "Ⅱ"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.paused = !this.paused;
                        if !this.paused {
                            this.sample_wake_gen = this.sample_wake_gen.wrapping_add(1);
                        }
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .border_1()
                    .border_color(rgb(p.green_edge))
                    .rounded_full()
                    .px_2()
                    .text_color(rgb(p.green_text))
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
        let dark = match self.app_settings.theme {
            ThemeMode::System => self.window_dark,
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
        };
        theme::sync(
            dark,
            self.app_settings.ui_scale,
            self.app_settings.font_size,
            self.app_settings.ui_font.as_deref(),
            self.app_settings.mono_font.as_deref(),
        );
        let scale = theme::ui_scale();
        w.set_rem_size(px(16.0 * scale));
        let p = theme::palette();

        if self.text_target().is_none() {
            self.input_layout.borrow_mut().clear_surface();
        }
        self.remember_window_size(w);
        let viewport = w.viewport_size();
        let width = f32::from(viewport.width);
        let side_nav = self.app_settings.nav_position == NavPosition::Side;
        let rail_w = if side_nav {
            (if self.nav_expanded { 152. } else { 46. } + 8.) * scale
        } else {
            0.
        };
        let content_width = (width - rail_w).max(320.);
        let wide = self.panel && content_width >= 880. * scale;

        let show_cards = match self.app_settings.process_overview_strip {
            OverviewStripMode::AlwaysShow => true,
            OverviewStripMode::Hide => false,
            OverviewStripMode::Auto => {
                f32::from(viewport.height) >= 620. * scale
                    && f32::from(viewport.width) >= 840. * scale
            }
        };

        // Reuse the table's filtered selection for both toolbar layouts.
        let (process_table, favorite_target) = if self.page == Page::Processes {
            let (table, target) = self.table(cx, wide, content_width);
            (Some(table), target)
        } else {
            (None, None)
        };
        let render_page = |this: &mut Self, cx: &mut Context<Self>| -> gpui::AnyElement {
            match this.page {
                Page::Performance => this.performance_page(cx, w).into_any_element(),
                Page::Processes => column()
                    .flex_1()
                    .min_h_0()
                    .when(show_cards, |d| d.child(this.cards(cx)))
                    .children(process_table)
                    .into_any_element(),
                Page::Services => this.services_page(cx, content_width).into_any_element(),
                Page::Startup => this.startup_page(cx, content_width).into_any_element(),
                Page::Connections => this.connections_page(cx, content_width).into_any_element(),
                Page::History => this.history_page(cx, content_width).into_any_element(),
                Page::Components => this.components_page(cx).into_any_element(),
                Page::Settings => this.settings_page(cx).into_any_element(),
                Page::About => this.about_page(cx).into_any_element(),
            }
        };

        let mut root = column()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::keys))
            .on_key_up(cx.listener(Self::key_up))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .size_full()
            .px(theme::spx(14.))
            .text_size(theme::fpx(13.))
            .line_height(theme::fpx(18.))
            .text_color(rgb(p.ink))
            .when_some(theme::ui_font(), |d, font| d.font_family(font))
            .bg(linear_gradient(
                147.,
                linear_color_stop(rgb(p.bg_start), 0.),
                linear_color_stop(rgb(p.bg_end), 0.52),
            ))
            .child(self.title_bar(cx, width));

        if side_nav {
            let rail = self.side_rail(cx);
            let subheader = self.side_subheader(favorite_target, cx);
            let setup = (self.memory_setup != crate::memory_setup::Setup::Hidden)
                .then(|| self.setup_banner(cx));
            let page_el = render_page(self, cx);
            let content_col = column()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(subheader)
                .when_some(setup, |d, banner| d.child(banner))
                .child(page_el);
            root = root.child(
                horizontal()
                    .flex_1()
                    .min_h_0()
                    .gap_2()
                    .child(rail)
                    .child(content_col),
            );
        } else {
            let nav = self.top_nav(favorite_target, cx);
            let setup = (self.memory_setup != crate::memory_setup::Setup::Hidden)
                .then(|| self.setup_banner(cx));
            let page_el = render_page(self, cx);
            root = root
                .child(nav)
                .when_some(setup, |d, banner| d.child(banner))
                .child(page_el);
        }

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
        if self.star_banner_visible {
            root = root.child(self.star_reminder_banner(cx));
        }
        if self.page == Page::Settings {
            root = root.children(self.settings_overlays(w, cx));
        } else if let Some(modal) = self.settings_ui.release_notes_modal.clone() {
            root = root.child(self.release_notes_modal_overlay(modal, w, cx));
        }
        root = root.children(self.about_overlays(w, cx));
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
        if self.page == Page::Processes
            && let Some(menu) = self.process_context_menu.clone()
        {
            root = root.child(self.process_context_menu_view(menu, w, cx));
        }
        if self.page == Page::Connections {
            if let Some(menu) = self.connections_ui.filter_menu {
                root = root.child(self.connection_filter_menu(menu, w, cx));
            }
            if let Some(menu) = self.connections_ui.context_menu.clone() {
                root = root.child(self.connection_context_menu(menu, w, cx));
            }
            if let Some(modal) = self.connections_ui.note_modal.clone() {
                root = root.child(self.connection_note_modal(modal, cx));
            }
        }
        if matches!(self.page, Page::Connections | Page::Processes)
            && let Some(modal) = self.connections_ui.end_modal.clone()
        {
            root = root.child(self.connection_end_modal(modal, cx));
        }
        if let Some(toast) = &self.services_ui.toast {
            root = root.child(self.service_toast(toast));
        }
        if self.menu {
            root = root.child(
                column()
                    .id("periods")
                    .absolute()
                    .top(theme::spx(if side_nav { 77. } else { 80. }))
                    .right(theme::spx(14.))
                    .w(theme::spx(162.))
                    .p_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(p.edge_strong))
                    .bg(rgb(p.menu_bg))
                    .shadow_md()
                    .occlude()
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.menu = false;
                        cx.notify();
                    }))
                    .children(
                        crate::settings::REFRESH_INTERVAL_MS_OPTIONS
                            .into_iter()
                            .map(|ms| {
                                div()
                                    .id(("seconds", ms as usize))
                                    .p_2()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .hover(move |d| d.bg(rgb(p.menu_hover)))
                                    .when(ms == self.interval_ms, |d| d.text_color(rgb(p.blue)))
                                    .child(label(&self.shell["status"]["interval"]).replace(
                                        "{seconds}",
                                        &crate::units::format_interval_seconds(ms),
                                    ))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.menu = false;
                                        this.set_refresh_interval_ms(ms, true, cx);
                                    }))
                            }),
                    ),
            );
        }
        if let Some(modal) = self.run_task_modal.clone() {
            root = root.child(self.run_task_modal_overlay(modal, cx));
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
