use super::components_page::notice_banner;
use super::surface::{glyph, glyph_colored};
use super::*;
use crate::settings::{DefaultPage, tr};
use gpui::{Bounds, Pixels, canvas};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Debug)]
pub(super) struct DefaultPageMenu {
    pub(super) bounds: Bounds<Pixels>,
    pub(super) viewport: gpui::Size<Pixels>,
}

pub(super) struct SettingsUi {
    pub(super) autostart_enabled: bool,
    pub(super) startup_dirty: bool,
    pub(super) error: Option<&'static str>,
    pub(super) scroll: gpui::ScrollHandle,
    pub(super) default_page_menu: Option<DefaultPageMenu>,
}

impl SettingsUi {
    pub(super) fn new() -> Self {
        Self {
            autostart_enabled: crate::settings::is_autostart_enabled(),
            startup_dirty: false,
            error: None,
            scroll: gpui::ScrollHandle::new(),
            default_page_menu: None,
        }
    }

    pub(super) fn clear_transient(&mut self) {
        self.default_page_menu = None;
        self.error = None;
    }
}

impl Monitor {
    pub(super) fn refresh_settings_autostart(&mut self) {
        self.settings_ui.autostart_enabled = crate::settings::is_autostart_enabled();
    }

    pub(super) fn settings_page(&self, cx: &mut Context<Self>) -> gpui::Div {
        let sidebar = column().w(px(155.)).flex_shrink_0().gap_2().child(
            horizontal()
                .id("settings-section-startup")
                .gap_2()
                .p_2()
                .rounded_md()
                .border_1()
                .border_color(rgb(EDGE))
                .cursor_pointer()
                .bg(rgb(0xffffff))
                .child(div().w(px(3.)).h(px(16.)).rounded_full().bg(rgb(BLUE)))
                .child(glyph("power", 16.))
                .child(tr("startupAndBackground"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings_ui.default_page_menu = None;
                    this.settings_ui.scroll.scroll_to_top_of_item(0);
                    cx.notify();
                })),
        );

        let autostart_enabled = self.settings_ui.autostart_enabled;
        let autostart_card = horizontal()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(EDGE))
            .rounded_lg()
            .p_3()
            .gap_3()
            .child(glyph("power", 19.))
            .child(
                column().flex_1().gap_1().child(tr("launchAtLogin")).child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(MUTED))
                        .child(tr("launchAtLoginHelp")),
                ),
            )
            .child(
                horizontal()
                    .id("settings-autostart-toggle")
                    .gap_2()
                    .cursor_pointer()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED))
                            .child(tr(if autostart_enabled { "on" } else { "off" })),
                    )
                    .child(
                        horizontal()
                            .w(px(42.))
                            .h(px(22.))
                            .px(px(3.))
                            .rounded_full()
                            .bg(rgb(if autostart_enabled { BLUE } else { 0xd2d7df }))
                            .justify_start()
                            .when(autostart_enabled, |d| d.justify_end())
                            .child(div().size(px(16.)).rounded_full().bg(rgb(0xffffff))),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings_ui.default_page_menu = None;
                        let target = !this.settings_ui.autostart_enabled;
                        match crate::settings::set_autostart_enabled(target) {
                            Ok(()) => {
                                this.settings_ui.autostart_enabled =
                                    crate::settings::is_autostart_enabled();
                                this.settings_ui.error = None;
                                this.settings_ui.startup_dirty = true;
                            }
                            Err(_) => {
                                this.settings_ui.autostart_enabled =
                                    crate::settings::is_autostart_enabled();
                                this.settings_ui.error = Some("autostartError");
                            }
                        }
                        cx.notify();
                    })),
            );

        let open = self.settings_ui.default_page_menu.is_some();
        let trigger_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let capture = trigger_bounds.clone();
        let current_page_label =
            label(&self.shell["page"][self.app_settings.default_page.shell_key()]);
        let default_page_trigger = horizontal()
            .id("settings-default-page-trigger")
            .relative()
            .min_w(px(120.))
            .h(px(32.))
            .px_3()
            .rounded_md()
            .border_1()
            .border_color(rgb(if open { BLUE } else { 0xd4d8e1 }))
            .bg(rgb(0xffffff))
            .cursor_pointer()
            .justify_between()
            .gap_2()
            .child(
                canvas(move |b, _, _| capture.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(INK))
                    .truncate()
                    .child(current_page_label),
            )
            .child(glyph_colored("chevron_down", 12., MUTED))
            .on_click(cx.listener(move |this, _, window, cx| {
                let was_open = this.settings_ui.default_page_menu.is_some();
                this.settings_ui.default_page_menu = if was_open {
                    None
                } else {
                    Some(DefaultPageMenu {
                        bounds: trigger_bounds.get(),
                        viewport: window.viewport_size(),
                    })
                };
                cx.notify();
            }));

        let default_page_card = horizontal()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(EDGE))
            .rounded_lg()
            .p_3()
            .gap_3()
            .child(glyph("layout_list", 19.))
            .child(column().flex_1().gap_1().child(tr("defaultPage")))
            .child(default_page_trigger);

        let section = column()
            .gap_2()
            .child(div().text_size(px(17.)).child(tr("startupAndBackground")))
            .child(autostart_card)
            .when(
                self.settings_ui.autostart_enabled && !self.component_settings.tray,
                |d| {
                    d.child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED))
                            .child(tr("launchAtLoginTrayDisabled")),
                    )
                },
            )
            .child(default_page_card);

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
                    .flex_1()
                    .min_w_0()
                    .max_w(px(850.))
                    .h_full()
                    .min_h_0()
                    .gap_2()
                    .when_some(self.settings_ui.error, |d, key| {
                        d.child(notice_banner(tr(key), true))
                    })
                    .child(
                        column()
                            .id("settings-scroll")
                            .track_scroll(&self.settings_ui.scroll)
                            .overflow_y_scroll()
                            .on_scroll(cx.listener(|this, _, _, cx| {
                                if this.settings_ui.default_page_menu.take().is_some() {
                                    cx.notify();
                                }
                            }))
                            .w_full()
                            .flex_1()
                            .min_h_0()
                            .gap_4()
                            .child(section),
                    ),
            )
    }

    pub(super) fn default_page_menu(
        &self,
        menu: DefaultPageMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let viewport = window.viewport_size();
        if viewport != menu.viewport {
            let view = cx.entity().downgrade();
            cx.defer(move |cx| {
                if let Some(view) = view.upgrade() {
                    view.update(cx, |this, cx| {
                        this.settings_ui.default_page_menu = None;
                        cx.notify();
                    });
                }
            });
            return div().into_any_element();
        }
        let menu_w = px(f32::from(menu.bounds.size.width).max(120.));
        let est_h = DefaultPage::ALL.len() as f32 * 30. + 10.;
        let left = menu
            .bounds
            .origin
            .x
            .min(viewport.width - menu_w - px(14.))
            .max(px(14.));
        let top = if menu.bounds.bottom() + px(4.) + px(est_h) <= viewport.height - px(14.) {
            menu.bounds.bottom() + px(4.)
        } else {
            (menu.bounds.top() - px(est_h) - px(4.)).max(px(14.))
        };
        let current = self.app_settings.default_page;
        let bounds = menu.bounds;

        column()
            .id("settings-default-page-menu")
            .absolute()
            .top(top)
            .left(left)
            .w(menu_w)
            .p_1()
            .occlude()
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(rgb(0xd4d6dd))
            .rounded_lg()
            .shadow_md()
            .on_mouse_down_out(
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    if bounds.contains(&event.position) {
                        return;
                    }
                    this.settings_ui.default_page_menu = None;
                    cx.notify();
                }),
            )
            .children(DefaultPage::ALL.into_iter().enumerate().map(|(i, page)| {
                let selected = current == page;
                let text = label(&self.shell["page"][page.shell_key()]);
                horizontal()
                    .id(("settings-default-page-opt", i))
                    .px_2()
                    .h(px(30.))
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(0xe8edf3)))
                    .text_size(px(12.))
                    .child(div().w(px(22.)).child(if selected { "✓" } else { "" }))
                    .child(div().truncate().child(text))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings_ui.default_page_menu = None;
                        if this.app_settings.default_page != page
                            || this.settings_ui.error == Some("saveError")
                        {
                            let next = crate::settings::AppSettings { default_page: page };
                            match next.save() {
                                Ok(()) => {
                                    this.app_settings = next;
                                    this.settings_ui.error = None;
                                }
                                Err(_) => {
                                    this.settings_ui.error = Some("saveError");
                                }
                            }
                        }
                        cx.notify();
                    }))
            }))
            .into_any_element()
    }
}
