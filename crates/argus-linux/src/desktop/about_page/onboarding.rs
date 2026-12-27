use super::super::settings_page::{
    MemoryBusy, PrivilegedBusy, action_button, dropdown_trigger, format_version_tag, keycap_badge,
    keycap_combo, keycap_combo_strs, route_label, segmented_control, status_pill, toggle_switch,
};
use super::super::surface::glyph_colored;
use super::super::theme::{fpx, palette, row_height, spx, ui_scale};
use super::super::*;
use crate::about::tr;
use crate::memory_setup::ModuleStatus;
use crate::privileged::ServiceState;
use crate::rapl::RaplStatus;
use crate::settings::{Language, NavPosition, REFRESH_INTERVAL_MS_OPTIONS, ThemeMode};
use crate::taskmgr_shortcut::{DesktopEnv, ShortcutState};
use crate::updater::{DownloadRoute, UpdateChannel};
use gpui::{Bounds, FontWeight, MouseButton, Pixels, SharedString, rgba};
use std::{cell::Cell, rc::Rc};

const STEP_COUNT: usize = 9;

#[derive(Clone, Debug)]
pub(in super::super) enum OnboardingDropdown {
    Language {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    RefreshRate {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    DownloadRoute {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
}

impl OnboardingDropdown {
    fn viewport(&self) -> gpui::Size<Pixels> {
        match *self {
            Self::Language { viewport, .. }
            | Self::RefreshRate { viewport, .. }
            | Self::DownloadRoute { viewport, .. } => viewport,
        }
    }
}

#[derive(Clone, Debug)]
pub(in super::super) struct OnboardingModal {
    pub(super) step: usize,
    pub(super) scroll: gpui::ScrollHandle,
    pub(in super::super) dropdown: Option<OnboardingDropdown>,
}

impl OnboardingModal {
    pub(super) fn new() -> Self {
        Self {
            step: 0,
            scroll: gpui::ScrollHandle::new(),
            dropdown: None,
        }
    }

    fn set_step(&mut self, step: usize) {
        self.step = step.min(STEP_COUNT - 1);
        self.dropdown = None;
        self.scroll = gpui::ScrollHandle::new();
    }
}

fn primary_button(
    id: impl Into<gpui::ElementId>,
    label_text: impl Into<SharedString>,
    disabled: bool,
) -> gpui::Stateful<gpui::Div> {
    let p = palette();
    let mut btn = horizontal()
        .id(id)
        .flex_shrink_0()
        .px(spx(14.))
        .h(spx(30.))
        .rounded_md()
        .bg(rgb(p.blue))
        .text_size(fpx(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(p.on_accent))
        .justify_center()
        .items_center();
    if disabled {
        btn = btn.opacity(0.6);
    } else {
        btn = btn.cursor_pointer();
    }
    btn.child(label_text.into())
}

fn step_badge(icon: &'static str) -> gpui::Div {
    let p = palette();
    let scale = ui_scale();
    horizontal()
        .size(spx(44.))
        .rounded_xl()
        .bg(rgba(p.blue_soft_rgba))
        .justify_center()
        .items_center()
        .flex_shrink_0()
        .child(glyph_colored(icon, 22. * scale, p.blue))
}

fn onboarding_card(
    icon: &'static str,
    title: impl Into<SharedString>,
    subtitle: Option<SharedString>,
    right_el: gpui::AnyElement,
) -> gpui::Div {
    let p = palette();
    horizontal()
        .bg(rgb(p.panel))
        .border_1()
        .border_color(rgb(p.edge))
        .rounded_lg()
        .p(spx(12.))
        .gap(spx(12.))
        .items_center()
        .child(glyph_colored(icon, 18. * ui_scale(), p.ink))
        .child(
            column()
                .flex_1()
                .min_w_0()
                .gap(spx(3.))
                .child(
                    div()
                        .text_size(fpx(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(p.ink))
                        .child(title.into()),
                )
                .when_some(subtitle, |d, sub| {
                    d.child(
                        div()
                            .text_size(fpx(11.5))
                            .text_color(rgb(p.muted))
                            .child(sub),
                    )
                }),
        )
        .child(right_el)
}

fn bullet_row(text: impl Into<SharedString>) -> gpui::Div {
    let p = palette();
    div()
        .flex()
        .items_start()
        .gap(spx(8.))
        .child(
            div()
                .mt(spx(6.))
                .flex_shrink_0()
                .size(spx(5.))
                .rounded_full()
                .bg(rgb(p.blue)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(fpx(12.5))
                .line_height(fpx(18.))
                .text_color(rgb(p.ink))
                .child(text.into()),
        )
}

fn format_refresh_label(ms: u64) -> String {
    crate::settings::tr("everySeconds")
        .replace("{seconds}", &crate::units::format_interval_seconds(ms))
}

impl Monitor {
    pub(in super::super) fn open_onboarding_modal(&mut self, cx: &mut Context<Self>) {
        self.about_ui.doc_modal = None;
        self.about_ui.onboarding = Some(OnboardingModal::new());
        self.refresh_settings_autostart();
        self.refresh_permissions_status(cx);
    }

    pub(in super::super) fn complete_onboarding(&mut self, cx: &mut Context<Self>) {
        self.about_ui.onboarding = None;
        let was_first_onboarding = !self.app_settings.onboarding_completed;
        let mut next = self.app_settings.clone();
        let mut changed = false;
        if !next.onboarding_completed {
            next.onboarding_completed = true;
            changed = true;
        }
        if next.update.last_seen_version.is_none() {
            next.update.last_seen_version = Some(env!("CARGO_PKG_VERSION").to_owned());
            changed = true;
        }
        if changed {
            self.save_app_settings(next);
        }
        if was_first_onboarding && self.app_settings.update.auto_check {
            let now_secs = crate::updater::now_unix_secs();
            let due = self.app_settings.update.last_checked_at.is_none_or(|last| {
                now_secs.saturating_sub(last) >= crate::updater::AUTO_CHECK_INTERVAL_SECS
            });
            if due {
                self.start_update_check(true, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn onboarding_modal_overlays(
        &self,
        modal: OnboardingModal,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let p = palette();
        let scale = ui_scale();
        let viewport = window.viewport_size();
        let max_h = (f32::from(viewport.height) - 48. * scale).max(320.);
        let modal_h = max_h.min(600. * scale);

        let body_content = match modal.step {
            0 => self.onboarding_step_welcome(&modal, cx),
            1 => self.onboarding_step_display(&modal, cx),
            2 => self.onboarding_step_background(cx),
            3 => self.onboarding_step_tray_components(cx),
            4 => self.onboarding_step_updates(&modal, cx),
            5 => self.onboarding_step_privileged_service(cx),
            6 => self.onboarding_step_kernel_sensors(cx),
            7 => self.onboarding_step_taskmgr_shortcut(cx),
            _ => self.onboarding_step_ready(),
        };

        let body = column()
            .id("onboarding-body-scroll")
            .track_scroll(&modal.scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(spx(24.))
            .py(spx(22.))
            .gap(spx(14.))
            .child(body_content);

        let dots = horizontal()
            .gap(spx(6.))
            .items_center()
            .children((0..STEP_COUNT).map(|idx| {
                let active = idx == modal.step;
                div()
                    .id(("onboarding-dot", idx))
                    .h(spx(5.))
                    .w(spx(if active { 18. } else { 5. }))
                    .rounded_full()
                    .bg(rgb(if active { p.blue } else { p.edge_strong }))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(m) = &mut this.about_ui.onboarding {
                            m.set_step(idx);
                            cx.notify();
                        }
                    }))
            }));

        let step = modal.step;
        let mut actions = horizontal().gap(spx(8.)).items_center();
        if step < STEP_COUNT - 1 {
            actions = actions.child(
                div()
                    .id("onboarding-skip")
                    .px(spx(10.))
                    .h(spx(30.))
                    .rounded_md()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .hover(move |h| h.bg(rgb(p.surface_hover)))
                    .text_size(fpx(12.))
                    .text_color(rgb(p.muted))
                    .child(tr("guideSkip"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.complete_onboarding(cx);
                    })),
            );
            if step > 0 {
                actions = actions.child(
                    action_button("onboarding-prev", tr("guidePrev"), false, None).on_click(
                        cx.listener(|this, _, _, cx| {
                            if let Some(m) = &mut this.about_ui.onboarding
                                && m.step > 0
                            {
                                let prev = m.step - 1;
                                m.set_step(prev);
                                cx.notify();
                            }
                        }),
                    ),
                );
            }
            actions = actions.child(
                primary_button("onboarding-next", tr("guideNext"), false).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(m) = &mut this.about_ui.onboarding
                            && m.step + 1 < STEP_COUNT
                        {
                            let next = m.step + 1;
                            m.set_step(next);
                            cx.notify();
                        }
                    },
                )),
            );
        } else {
            actions = actions
                .child(
                    action_button("onboarding-prev", tr("guidePrev"), false, None).on_click(
                        cx.listener(|this, _, _, cx| {
                            if let Some(m) = &mut this.about_ui.onboarding
                                && m.step > 0
                            {
                                let prev = m.step - 1;
                                m.set_step(prev);
                                cx.notify();
                            }
                        }),
                    ),
                )
                .child(
                    primary_button("onboarding-start", tr("guideStart"), false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.complete_onboarding(cx);
                        }),
                    ),
                );
        }

        let footer = horizontal()
            .px(spx(24.))
            .py(spx(14.))
            .border_t_1()
            .border_color(rgb(p.edge))
            .justify_between()
            .items_center()
            .child(dots)
            .child(actions);

        let modal_el = div()
            .id("onboarding-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(p.modal_scrim_rgba))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if let Some(m) = &mut this.about_ui.onboarding
                        && m.dropdown.take().is_some()
                    {
                        cx.notify();
                        return;
                    }
                    this.complete_onboarding(cx);
                }),
            )
            .child(
                column()
                    .id("onboarding-modal")
                    .w(spx(560.))
                    .max_w_full()
                    .h(px(modal_h))
                    .mx(spx(20.))
                    .rounded_xl()
                    .bg(rgb(p.card))
                    .border_1()
                    .border_color(rgb(p.edge_strong))
                    .shadow_lg()
                    .occlude()
                    .overflow_hidden()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(m) = &mut this.about_ui.onboarding
                                && m.dropdown.take().is_some()
                            {
                                cx.notify();
                            }
                        }),
                    )
                    .child(body)
                    .child(footer),
            )
            .into_any_element();

        let mut out = vec![modal_el];
        if let Some(dropdown) = modal.dropdown {
            if dropdown.viewport() != viewport {
                let view = cx.entity().downgrade();
                cx.defer(move |cx| {
                    if let Some(view) = view.upgrade() {
                        view.update(cx, |this, cx| {
                            if let Some(m) = &mut this.about_ui.onboarding
                                && m.dropdown.take().is_some()
                            {
                                cx.notify();
                            }
                        });
                    }
                });
            } else {
                out.push(self.onboarding_dropdown_overlay(dropdown, viewport, cx));
            }
        }
        out
    }

    fn onboarding_step_welcome(
        &self,
        modal: &OnboardingModal,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = palette();
        let lang_label = self
            .app_settings
            .language
            .native_label()
            .map(str::to_owned)
            .unwrap_or_else(|| crate::settings::tr("followSystem").to_owned());
        let lang_open = matches!(modal.dropdown, Some(OnboardingDropdown::Language { .. }));
        let lang_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let lang_capture = lang_bounds.clone();

        let lang_trigger = dropdown_trigger(
            "onboarding-language-trigger",
            lang_label,
            lang_open,
            156.,
            "chevron_down",
            lang_capture,
        )
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            if let Some(m) = &mut this.about_ui.onboarding {
                if matches!(m.dropdown, Some(OnboardingDropdown::Language { .. })) {
                    m.dropdown = None;
                } else {
                    m.dropdown = Some(OnboardingDropdown::Language {
                        bounds: lang_bounds.get(),
                        viewport: window.viewport_size(),
                    });
                }
                cx.notify();
            }
        }));

        let theme_ctrl = segmented_control(
            "onboarding-theme",
            self.app_settings.theme,
            vec![
                (ThemeMode::System, None, "themeSystem"),
                (ThemeMode::Light, None, "themeLight"),
                (ThemeMode::Dark, None, "themeDark"),
            ],
            cx,
            |this, mode, window, cx| {
                if this.app_settings.theme != mode || this.settings_ui.error == Some("saveError") {
                    let mut next = this.app_settings.clone();
                    next.theme = mode;
                    if this.save_app_settings(next) {
                        this.sync_theme_from_settings(Some(window));
                        this.update_overlay(cx);
                    }
                    cx.notify();
                }
            },
        );

        column()
            .gap(spx(14.))
            .child(
                column()
                    .items_center()
                    .gap(spx(10.))
                    .pt(spx(6.))
                    .pb(spx(4.))
                    .child(
                        gpui::img(self.about_logo.clone())
                            .size(spx(64.))
                            .rounded_xl(),
                    )
                    .child(
                        div()
                            .text_size(fpx(19.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(p.ink))
                            .text_center()
                            .child(tr("guideWelcomeTitle")),
                    )
                    .child(
                        div()
                            .text_size(fpx(13.))
                            .line_height(fpx(19.))
                            .text_color(rgb(p.muted))
                            .text_center()
                            .child(tr("guideWelcomeBody")),
                    ),
            )
            .child(onboarding_card(
                "globe",
                tr("guideLanguage"),
                None,
                lang_trigger.into_any_element(),
            ))
            .child(onboarding_card(
                "contrast",
                tr("guideTheme"),
                None,
                theme_ctrl.into_any_element(),
            ))
    }

    fn onboarding_step_display(
        &self,
        modal: &OnboardingModal,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = palette();
        let nav_ctrl = segmented_control(
            "onboarding-nav-pos",
            self.app_settings.nav_position,
            vec![
                (NavPosition::Side, Some("sidebar"), "navSide"),
                (NavPosition::Top, Some("nav_top"), "navTop"),
            ],
            cx,
            |this, pos, _, cx| {
                if this.app_settings.nav_position != pos
                    || this.settings_ui.error == Some("saveError")
                {
                    let mut next = this.app_settings.clone();
                    next.nav_position = pos;
                    if this.save_app_settings(next) && pos == NavPosition::Side {
                        this.nav_expanded = false;
                    }
                    cx.notify();
                }
            },
        );

        let refresh_open = matches!(modal.dropdown, Some(OnboardingDropdown::RefreshRate { .. }));
        let refresh_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let refresh_capture = refresh_bounds.clone();
        let refresh_trigger = dropdown_trigger(
            "onboarding-refresh-trigger",
            format_refresh_label(self.interval_ms),
            refresh_open,
            136.,
            "chevron_down",
            refresh_capture,
        )
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            if let Some(m) = &mut this.about_ui.onboarding {
                if matches!(m.dropdown, Some(OnboardingDropdown::RefreshRate { .. })) {
                    m.dropdown = None;
                } else {
                    m.dropdown = Some(OnboardingDropdown::RefreshRate {
                        bounds: refresh_bounds.get(),
                        viewport: window.viewport_size(),
                    });
                }
                cx.notify();
            }
        }));

        column()
            .gap(spx(14.))
            .child(step_badge("contrast"))
            .child(
                div()
                    .text_size(fpx(18.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(p.ink))
                    .child(tr("guideDisplayTitle")),
            )
            .child(onboarding_card(
                "sidebar",
                tr("guideNavPosition"),
                Some(tr("guideNavPositionHelp").into()),
                nav_ctrl.into_any_element(),
            ))
            .child(onboarding_card(
                "stopwatch",
                tr("guideRefreshRate"),
                Some(tr("guideRefreshRateHelp").into()),
                refresh_trigger.into_any_element(),
            ))
    }

    fn onboarding_step_background(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = palette();
        let autostart_enabled = self.settings_ui.autostart_enabled;
        let autostart_switch = toggle_switch("onboarding-autostart", autostart_enabled).on_click(
            cx.listener(|this, _, _, cx| {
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
                        crate::logging::warn(
                            "onboarding",
                            "failed to toggle login autostart entry",
                        );
                        this.show_toast(crate::settings::tr("autostartError").to_owned(), true, cx);
                    }
                }
                cx.notify();
            }),
        );

        let keep_running = self.component_settings.keep_running;
        let keep_switch = toggle_switch("onboarding-keep-running", keep_running).on_click(
            cx.listener(|this, _, _, cx| {
                this.change_components(|s| s.keep_running = !s.keep_running, cx);
            }),
        );

        let hotkey_hint: gpui::AnyElement = if self.app_settings.global_hotkey_enabled
            && let Some(hk) = self.app_settings.parsed_global_hotkey()
        {
            horizontal()
                .flex_wrap()
                .gap(spx(6.))
                .items_center()
                .text_size(fpx(12.))
                .text_color(rgb(p.muted))
                .child(tr("guideHotkeyHintPrefix"))
                .child(keycap_combo(&hk.display_tokens(), true, false))
                .child(tr("guideHotkeyHintSuffix"))
                .into_any_element()
        } else {
            div()
                .text_size(fpx(12.))
                .line_height(fpx(18.))
                .text_color(rgb(p.muted))
                .child(tr("guideHotkeyNotSet"))
                .into_any_element()
        };

        column()
            .gap(spx(14.))
            .child(step_badge("app_window"))
            .child(
                column()
                    .gap(spx(6.))
                    .child(
                        div()
                            .text_size(fpx(18.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(p.ink))
                            .child(tr("guideBackgroundTitle")),
                    )
                    .child(
                        div()
                            .text_size(fpx(12.5))
                            .line_height(fpx(18.))
                            .text_color(rgb(p.muted))
                            .child(tr("guideBackgroundBody")),
                    ),
            )
            .child(onboarding_card(
                "power",
                tr("guideLaunchAtLogin"),
                Some(tr("guideLaunchAtLoginHelp").into()),
                autostart_switch.into_any_element(),
            ))
            .child(onboarding_card(
                "app_window",
                tr("guideKeepRunning"),
                None,
                keep_switch.into_any_element(),
            ))
            .child(hotkey_hint)
    }

    fn onboarding_step_tray_components(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = palette();
        let tray_on = self.component_settings.tray;
        let taskbar_on = self.component_settings.taskbar.enabled;
        let desktop_on = self.component_settings.desktop;

        let tray_switch =
            toggle_switch("onboarding-tray", tray_on).on_click(cx.listener(|this, _, _, cx| {
                this.change_components(|s| s.tray = !s.tray, cx);
            }));
        let taskbar_switch = toggle_switch("onboarding-taskbar", taskbar_on).on_click(cx.listener(
            |this, _, _, cx| {
                this.change_components(|s| s.taskbar.enabled = !s.taskbar.enabled, cx);
            },
        ));
        let desktop_switch = toggle_switch("onboarding-desktop", desktop_on).on_click(cx.listener(
            |this, _, _, cx| {
                this.change_components(|s| s.desktop = !s.desktop, cx);
            },
        ));

        column()
            .gap(spx(14.))
            .child(step_badge("components_nav"))
            .child(
                column()
                    .gap(spx(6.))
                    .child(
                        div()
                            .text_size(fpx(18.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(p.ink))
                            .child(tr("guideTrayTitle")),
                    )
                    .child(
                        div()
                            .text_size(fpx(12.5))
                            .line_height(fpx(18.))
                            .text_color(rgb(p.muted))
                            .child(tr("guideTrayBody")),
                    ),
            )
            .child(onboarding_card(
                "layers",
                tr("guideShowTray"),
                Some(tr("guideShowTrayHelp").into()),
                tray_switch.into_any_element(),
            ))
            .child(onboarding_card(
                "gauge",
                tr("guideTaskbarMonitor"),
                Some(tr("guideTaskbarMonitorHelp").into()),
                taskbar_switch.into_any_element(),
            ))
            .child(onboarding_card(
                "monitor",
                tr("guideDesktopMonitor"),
                Some(tr("guideDesktopMonitorHelp").into()),
                desktop_switch.into_any_element(),
            ))
            .child(
                div()
                    .text_size(fpx(11.5))
                    .line_height(fpx(17.))
                    .text_color(rgb(p.muted))
                    .child(tr("guideComponentsNote")),
            )
    }

    fn onboarding_step_updates(
        &self,
        modal: &OnboardingModal,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = palette();
        let u = &self.app_settings.update;

        let auto_switch = toggle_switch("onboarding-auto-check", u.auto_check).on_click(
            cx.listener(|this, _, _, cx| {
                let mut next = this.app_settings.clone();
                next.update.auto_check = !next.update.auto_check;
                this.save_app_settings(next);
                cx.notify();
            }),
        );

        let notify_switch = toggle_switch("onboarding-notify-version", u.notify_new_version)
            .on_click(cx.listener(|this, _, _, cx| {
                let mut next = this.app_settings.clone();
                next.update.notify_new_version = !next.update.notify_new_version;
                this.save_app_settings(next);
                cx.notify();
            }));

        let channel_ctrl = segmented_control(
            "onboarding-update-channel",
            u.channel,
            vec![
                (UpdateChannel::Stable, None, "updateChannelStable"),
                (UpdateChannel::Beta, None, "updateChannelBeta"),
            ],
            cx,
            |this, ch, _, cx| {
                if this.app_settings.update.channel != ch
                    || this.settings_ui.error == Some("saveError")
                {
                    let changed = this.app_settings.update.channel != ch;
                    let mut next = this.app_settings.clone();
                    next.update.channel = ch;
                    if this.save_app_settings(next) && changed {
                        this.settings_ui.update_state.available = None;
                        this.settings_ui.update_state.downloaded = None;
                        this.settings_ui.update_state.error = None;
                    }
                    cx.notify();
                }
            },
        );

        let route_open = matches!(
            modal.dropdown,
            Some(OnboardingDropdown::DownloadRoute { .. })
        );
        let route_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let route_capture = route_bounds.clone();
        let route_trigger = dropdown_trigger(
            "onboarding-download-route",
            route_label(u.download_route),
            route_open,
            210.,
            "chevron_down",
            route_capture,
        )
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| {
            if let Some(m) = &mut this.about_ui.onboarding {
                if matches!(m.dropdown, Some(OnboardingDropdown::DownloadRoute { .. })) {
                    m.dropdown = None;
                } else {
                    m.dropdown = Some(OnboardingDropdown::DownloadRoute {
                        bounds: route_bounds.get(),
                        viewport: window.viewport_size(),
                    });
                }
                cx.notify();
            }
        }));

        column()
            .gap(spx(12.))
            .child(step_badge("download"))
            .child(
                column()
                    .gap(spx(6.))
                    .child(
                        div()
                            .text_size(fpx(18.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(p.ink))
                            .child(tr("guideUpdatesTitle")),
                    )
                    .child(
                        div()
                            .text_size(fpx(12.5))
                            .line_height(fpx(18.))
                            .text_color(rgb(p.muted))
                            .child(tr("guideUpdatesBody")),
                    ),
            )
            .child(onboarding_card(
                "stopwatch",
                tr("guideAutoCheck"),
                Some(tr("guideAutoCheckHelp").into()),
                auto_switch.into_any_element(),
            ))
            .child(onboarding_card(
                "bell",
                tr("guideNotifyNewVersion"),
                Some(tr("guideNotifyNewVersionHelp").into()),
                notify_switch.into_any_element(),
            ))
            .child(onboarding_card(
                "sparkles",
                tr("guideUpdateChannel"),
                None,
                channel_ctrl.into_any_element(),
            ))
            .child(onboarding_card(
                "globe",
                tr("guideDownloadRoute"),
                None,
                route_trigger.into_any_element(),
            ))
            .child(
                div()
                    .text_size(fpx(11.5))
                    .line_height(fpx(17.))
                    .text_color(rgb(p.muted))
                    .child(tr("guideProxyNote")),
            )
    }

    fn onboarding_step_privileged_service(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = palette();
        let scale = ui_scale();
        let busy_op = self.settings_ui.privileged_busy;
        let busy = busy_op.is_some();

        let status_card =
            if let Some(snap) = &self.settings_ui.permissions {
                let svc = &snap.privileged;
                let ver = format_version_tag(svc.service_version.as_deref(), svc.app_version);
                let can_authorize = svc.pkexec_available || self.is_root;
                let disabled = busy || !can_authorize;

                match svc.state {
                    ServiceState::Connected => horizontal()
                        .bg(rgb(p.panel))
                        .border_1()
                        .border_color(rgb(p.edge))
                        .rounded_lg()
                        .p(spx(12.))
                        .gap(spx(12.))
                        .items_center()
                        .child(glyph_colored("check", 18. * scale, p.blue))
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .gap(spx(3.))
                                .child(
                                    div()
                                        .text_size(fpx(13.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(p.ink))
                                        .child(
                                            tr("guideServiceConnected").replace("{version}", &ver),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(fpx(11.5))
                                        .text_color(rgb(p.muted))
                                        .child(tr("guideServiceConnectedHint")),
                                ),
                        )
                        .child(
                            action_button(
                                "onboarding-service-uninstall",
                                if busy_op == Some(PrivilegedBusy::Uninstall) {
                                    crate::settings::tr("working")
                                } else {
                                    crate::settings::tr("uninstall")
                                },
                                disabled,
                                None,
                            )
                            .when(!disabled, |d| {
                                d.on_click(cx.listener(|this, _, _, cx| {
                                    this.start_privileged_uninstall(cx);
                                }))
                            }),
                        ),
                    ServiceState::ConnectedReadOnly
                    | ServiceState::NeedsUpdate
                    | ServiceState::InstalledStopped => {
                        let (pill, hint) = match svc.state {
                            ServiceState::ConnectedReadOnly => (
                                status_pill(
                                    p.amber,
                                    crate::settings::tr("serviceReadOnly")
                                        .replace("{version}", &ver),
                                ),
                                crate::settings::tr("serviceHintReadOnly").to_owned(),
                            ),
                            ServiceState::NeedsUpdate => {
                                let msg = match svc.service_version.as_deref() {
                                    Some(v) if v != svc.app_version => {
                                        crate::settings::tr("serviceHintNeedsUpdate")
                                            .replace("{service}", v)
                                            .replace("{app}", svc.app_version)
                                    }
                                    _ => crate::settings::tr("serviceHintNeedsUpdateGeneric")
                                        .to_owned(),
                                };
                                (
                                    status_pill(
                                        p.amber,
                                        crate::settings::tr("serviceNeedsUpdate")
                                            .replace("{version}", &ver),
                                    ),
                                    msg,
                                )
                            }
                            _ => (
                                status_pill(p.amber, crate::settings::tr("serviceStopped")),
                                crate::settings::tr("serviceHintStopped").to_owned(),
                            ),
                        };
                        column()
                            .bg(rgb(p.panel))
                            .border_1()
                            .border_color(rgb(p.edge))
                            .rounded_lg()
                            .p(spx(12.))
                            .gap(spx(10.))
                            .child(
                                horizontal()
                                    .justify_between()
                                    .items_center()
                                    .child(pill)
                                    .child(
                                        horizontal()
                                            .gap(spx(8.))
                                            .child(
                                                action_button(
                                                    "onboarding-service-update",
                                                    if busy_op == Some(PrivilegedBusy::Update) {
                                                        crate::settings::tr("working")
                                                    } else {
                                                        crate::settings::tr("updateService")
                                                    },
                                                    disabled,
                                                    None,
                                                )
                                                .when(!disabled, |d| {
                                                    d.on_click(cx.listener(|this, _, _, cx| {
                                                        this.start_privileged_install(true, cx);
                                                    }))
                                                }),
                                            )
                                            .child(
                                                action_button(
                                                    "onboarding-service-uninstall",
                                                    if busy_op == Some(PrivilegedBusy::Uninstall) {
                                                        crate::settings::tr("working")
                                                    } else {
                                                        crate::settings::tr("uninstall")
                                                    },
                                                    disabled,
                                                    None,
                                                )
                                                .when(!disabled, |d| {
                                                    d.on_click(cx.listener(|this, _, _, cx| {
                                                        this.start_privileged_uninstall(cx);
                                                    }))
                                                }),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(fpx(11.5))
                                    .text_color(rgb(p.muted))
                                    .child(hint),
                            )
                    }
                    ServiceState::NotInstalled => horizontal()
                        .bg(rgb(p.panel))
                        .border_1()
                        .border_color(rgb(p.edge))
                        .rounded_lg()
                        .p(spx(12.))
                        .gap(spx(12.))
                        .items_center()
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .gap(spx(3.))
                                .child(
                                    div()
                                        .text_size(fpx(13.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(p.ink))
                                        .child(crate::settings::tr("serviceNotInstalled")),
                                )
                                .child(
                                    div()
                                        .text_size(fpx(11.5))
                                        .text_color(rgb(p.muted))
                                        .child(tr("guideServiceNotInstalledHint")),
                                ),
                        )
                        .child(
                            primary_button(
                                "onboarding-service-install",
                                if busy_op == Some(PrivilegedBusy::Install) {
                                    crate::settings::tr("working")
                                } else {
                                    crate::settings::tr("installService")
                                },
                                disabled,
                            )
                            .when(!disabled, |d| {
                                d.on_click(cx.listener(|this, _, _, cx| {
                                    this.start_privileged_install(false, cx);
                                }))
                            }),
                        ),
                    ServiceState::Unavailable => column()
                        .bg(rgb(p.panel))
                        .border_1()
                        .border_color(rgb(p.edge))
                        .rounded_lg()
                        .p(spx(12.))
                        .gap(spx(4.))
                        .child(
                            div()
                                .text_size(fpx(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(p.ink))
                                .child(crate::settings::tr("serviceUnavailable")),
                        )
                        .child(
                            div()
                                .text_size(fpx(11.5))
                                .text_color(rgb(p.muted))
                                .child(crate::settings::tr("serviceHintUnavailable")),
                        ),
                }
            } else {
                div()
                    .bg(rgb(p.panel))
                    .border_1()
                    .border_color(rgb(p.edge))
                    .rounded_lg()
                    .p(spx(12.))
                    .text_size(fpx(12.))
                    .text_color(rgb(p.muted))
                    .child(crate::settings::tr("statusChecking"))
            };

        column()
            .gap(spx(12.))
            .child(step_badge("shield"))
            .child(
                column()
                    .gap(spx(6.))
                    .child(
                        div()
                            .text_size(fpx(18.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(p.ink))
                            .child(tr("guideServiceTitle")),
                    )
                    .child(
                        div()
                            .text_size(fpx(12.5))
                            .line_height(fpx(18.))
                            .text_color(rgb(p.muted))
                            .child(tr("guideServiceBody")),
                    ),
            )
            .child(
                column()
                    .gap(spx(5.))
                    .child(bullet_row(tr("guideServiceBullet1")))
                    .child(bullet_row(tr("guideServiceBullet2")))
                    .child(bullet_row(tr("guideServiceBullet3")))
                    .child(bullet_row(tr("guideServiceBullet4"))),
            )
            .child(
                horizontal()
                    .bg(rgb(p.amber_bg))
                    .border_1()
                    .border_color(rgb(p.amber_edge))
                    .rounded_lg()
                    .p(spx(10.))
                    .gap(spx(8.))
                    .items_start()
                    .child(glyph_colored("alert", 15. * scale, p.amber))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(fpx(11.5))
                            .line_height(fpx(17.))
                            .text_color(rgb(p.ink))
                            .child(tr("guideServiceWarn")),
                    ),
            )
            .child(status_card)
    }

    fn onboarding_step_kernel_sensors(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = palette();
        let enabled = self.app_settings.kernel_sensors_enabled;
        let busy = self.settings_ui.memory_busy.is_some()
            || self.memory_setup == crate::memory_setup::Setup::Installing;
        let installing = self.settings_ui.memory_busy == Some(MemoryBusy::Install)
            || self.memory_setup == crate::memory_setup::Setup::Installing;
        let uninstalling = self.settings_ui.memory_busy == Some(MemoryBusy::Uninstall);
        let rapl_enabling = self.rapl_setup == crate::rapl::Setup::Enabling;

        let toggle = toggle_switch("onboarding-sensors-toggle", enabled).on_click(cx.listener(
            |this, _, _, cx| {
                this.toggle_kernel_sensors(cx);
            },
        ));

        let status_card = if !enabled {
            div()
                .bg(rgb(p.panel))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_lg()
                .p(spx(12.))
                .text_size(fpx(12.))
                .text_color(rgb(p.muted))
                .child(crate::settings::tr("sensorStatusDisabled"))
        } else if let Some(snap) = &self.settings_ui.permissions {
            let mem_key = match snap.memory_module {
                ModuleStatus::Loaded => "memoryModuleLoaded",
                ModuleStatus::InstalledNotLoaded => "memoryModuleInstalledStopped",
                ModuleStatus::NotInstalledSupported => "memoryModuleSupported",
                ModuleStatus::Unsupported => "memoryModuleUnsupported",
            };
            let rapl_key = match snap.rapl {
                Some(RaplStatus::DirectReadable) => "raplDirect",
                Some(RaplStatus::PrivilegedService) => "raplPrivileged",
                Some(RaplStatus::RaplService) => "raplService",
                Some(RaplStatus::AvailableToEnable) => "raplNeedAuth",
                Some(RaplStatus::Unavailable) => "raplUnavailable",
                Some(RaplStatus::Unsupported) => "raplUnsupported",
                None => "statusChecking",
            };
            let can_authorize = snap.privileged.pkexec_available || self.is_root;

            let mut buttons = Vec::new();
            if snap.rapl == Some(RaplStatus::AvailableToEnable) && can_authorize {
                let rapl_label = if rapl_enabling {
                    tr("guideSensorsRaplEnabling")
                } else {
                    tr("guideSensorsEnableRapl")
                };
                buttons.push(
                    primary_button("onboarding-rapl-enable", rapl_label, rapl_enabling)
                        .when(!rapl_enabling, |d| {
                            d.on_click(cx.listener(|this, _, _, cx| {
                                this.start_rapl_authorize(cx);
                            }))
                        })
                        .into_any_element(),
                );
            }
            if matches!(
                snap.memory_module,
                ModuleStatus::NotInstalledSupported | ModuleStatus::InstalledNotLoaded
            ) && can_authorize
            {
                let text = if installing {
                    crate::settings::tr("working")
                } else {
                    crate::settings::tr("installModule")
                };
                buttons.push(
                    action_button("onboarding-memory-install", text, busy, None)
                        .when(!busy, |d| {
                            d.on_click(cx.listener(|this, _, _, cx| {
                                this.start_memory_install(cx);
                            }))
                        })
                        .into_any_element(),
                );
            } else if snap.memory_module == ModuleStatus::Loaded && can_authorize {
                let text = if uninstalling {
                    crate::settings::tr("working")
                } else {
                    crate::settings::tr("uninstallModule")
                };
                buttons.push(
                    action_button("onboarding-memory-uninstall", text, busy, None)
                        .when(!busy, |d| {
                            d.on_click(cx.listener(|this, _, _, cx| {
                                this.start_memory_uninstall(cx);
                            }))
                        })
                        .into_any_element(),
                );
            }

            column()
                .bg(rgb(p.panel))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_lg()
                .p(spx(12.))
                .gap(spx(8.))
                .child(
                    column()
                        .gap(spx(3.))
                        .child(
                            div()
                                .text_size(fpx(12.))
                                .text_color(rgb(p.ink))
                                .child(crate::settings::tr(rapl_key)),
                        )
                        .child(
                            div()
                                .text_size(fpx(12.))
                                .text_color(rgb(p.ink))
                                .child(crate::settings::tr(mem_key)),
                        )
                        .child(
                            div()
                                .text_size(fpx(11.5))
                                .text_color(rgb(p.muted))
                                .child(tr("guideSensorsEnabledHint")),
                        ),
                )
                .when(!buttons.is_empty(), |d| {
                    d.child(horizontal().flex_wrap().gap(spx(8.)).children(buttons))
                })
        } else {
            div()
                .bg(rgb(p.panel))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_lg()
                .p(spx(12.))
                .text_size(fpx(12.))
                .text_color(rgb(p.muted))
                .child(crate::settings::tr("statusChecking"))
        };

        column()
            .gap(spx(14.))
            .child(step_badge("bolt"))
            .child(
                column()
                    .gap(spx(6.))
                    .child(
                        div()
                            .text_size(fpx(18.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(p.ink))
                            .child(tr("guideSensorsTitle")),
                    )
                    .child(
                        div()
                            .text_size(fpx(12.5))
                            .line_height(fpx(18.))
                            .text_color(rgb(p.muted))
                            .child(tr("guideSensorsBody")),
                    ),
            )
            .child(onboarding_card(
                "bolt",
                tr("guideSensorsToggle"),
                Some(tr("guideSensorsToggleHelp").into()),
                toggle.into_any_element(),
            ))
            .child(status_card)
    }

    fn onboarding_step_taskmgr_shortcut(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = palette();
        let scale = ui_scale();
        let busy = self.settings_ui.shortcut_busy;

        let status_card = if let Some(snap) = &self.settings_ui.permissions {
            let desktop = snap.shortcut.desktop.display_name();
            match snap.shortcut.state {
                ShortcutState::Replaced => horizontal()
                    .bg(rgb(p.panel))
                    .border_1()
                    .border_color(rgb(p.edge))
                    .rounded_lg()
                    .p(spx(12.))
                    .gap(spx(12.))
                    .items_center()
                    .child(glyph_colored("check", 18. * scale, p.blue))
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap(spx(3.))
                            .child(
                                div()
                                    .text_size(fpx(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(p.ink))
                                    .child(tr("guideTaskmgrReplaced")),
                            )
                            .child(div().text_size(fpx(11.5)).text_color(rgb(p.muted)).child(
                                tr("guideTaskmgrReplacedHint").replace("{desktop}", desktop),
                            )),
                    )
                    .child(
                        action_button(
                            "onboarding-taskmgr-restore",
                            if busy {
                                crate::settings::tr("working")
                            } else {
                                crate::settings::tr("restoreDefaultShortcut")
                            },
                            busy,
                            None,
                        )
                        .when(!busy, |d| {
                            d.on_click(cx.listener(|this, _, _, cx| {
                                this.start_shortcut_restore(cx);
                            }))
                        }),
                    ),
                ShortcutState::Default => horizontal()
                    .bg(rgb(p.panel))
                    .border_1()
                    .border_color(rgb(p.edge))
                    .rounded_lg()
                    .p(spx(12.))
                    .gap(spx(12.))
                    .items_center()
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap(spx(3.))
                            .child(
                                div()
                                    .text_size(fpx(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(p.ink))
                                    .child(tr("guideTaskmgrDefaultTitle")),
                            )
                            .child(div().text_size(fpx(11.5)).text_color(rgb(p.muted)).child(
                                tr("guideTaskmgrDefaultHint").replace("{desktop}", desktop),
                            )),
                    )
                    .child(
                        primary_button(
                            "onboarding-taskmgr-enable",
                            if busy {
                                crate::settings::tr("working")
                            } else {
                                crate::settings::tr("setAsArgus")
                            },
                            busy,
                        )
                        .when(!busy, |d| {
                            d.on_click(cx.listener(|this, _, _, cx| {
                                this.start_shortcut_enable(cx);
                            }))
                        }),
                    ),
                ShortcutState::Unsupported => {
                    let empty_desktop = matches!(
                        &snap.shortcut.desktop,
                        DesktopEnv::Unsupported(name) if name.trim().is_empty()
                    );
                    let hint = if empty_desktop {
                        crate::settings::tr("taskmgrHintUnsupported").to_owned()
                    } else {
                        crate::settings::tr("taskmgrHintUnsupportedNamed")
                            .replace("{desktop}", desktop)
                    };
                    column()
                        .bg(rgb(p.panel))
                        .border_1()
                        .border_color(rgb(p.edge))
                        .rounded_lg()
                        .p(spx(12.))
                        .gap(spx(6.))
                        .child(
                            horizontal()
                                .gap(spx(8.))
                                .items_center()
                                .child(status_pill(
                                    p.amber,
                                    crate::settings::tr("taskmgrUnsupported"),
                                ))
                                .child(
                                    div()
                                        .text_size(fpx(13.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(p.ink))
                                        .child(tr("guideTaskmgrUnsupportedTitle")),
                                ),
                        )
                        .child(
                            div()
                                .text_size(fpx(11.5))
                                .line_height(fpx(17.))
                                .text_color(rgb(p.muted))
                                .child(hint),
                        )
                }
            }
        } else {
            div()
                .bg(rgb(p.panel))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_lg()
                .p(spx(12.))
                .text_size(fpx(12.))
                .text_color(rgb(p.muted))
                .child(crate::settings::tr("statusChecking"))
        };

        column()
            .gap(spx(12.))
            .child(step_badge("keyboard"))
            .child(
                div()
                    .text_size(fpx(18.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(p.ink))
                    .child(tr("guideTaskmgrTitle")),
            )
            .child(
                column()
                    .gap(spx(8.))
                    .child(
                        div()
                            .text_size(fpx(12.5))
                            .line_height(fpx(18.))
                            .text_color(rgb(p.muted))
                            .child(tr("guideTaskmgrBody1")),
                    )
                    .child(
                        div()
                            .text_size(fpx(12.5))
                            .line_height(fpx(18.))
                            .text_color(rgb(p.muted))
                            .child(tr("guideTaskmgrBody2")),
                    )
                    .child(
                        div()
                            .text_size(fpx(12.5))
                            .line_height(fpx(18.))
                            .text_color(rgb(p.muted))
                            .child(tr("guideTaskmgrBody3")),
                    ),
            )
            .child(status_card)
    }

    fn onboarding_step_ready(&self) -> gpui::Div {
        let p = palette();

        let shortcut_tip = div()
            .flex()
            .items_start()
            .gap(spx(8.))
            .child(
                div()
                    .mt(spx(7.))
                    .flex_shrink_0()
                    .size(spx(5.))
                    .rounded_full()
                    .bg(rgb(p.blue)),
            )
            .child(
                horizontal()
                    .flex_1()
                    .min_w_0()
                    .flex_wrap()
                    .gap(spx(5.))
                    .items_center()
                    .text_size(fpx(12.5))
                    .text_color(rgb(p.ink))
                    .child(keycap_badge("Ctrl", false))
                    .child(keycap_badge("1", false))
                    .child(div().text_color(rgb(p.muted)).child("–"))
                    .child(keycap_badge("9", false))
                    .child(div().text_color(rgb(p.muted)).child(tr("guideTipSwitchOr")))
                    .child(keycap_combo_strs(&["Ctrl", "Tab"], false, false))
                    .child(div().child(tr("guideTipSwitchPages")))
                    .child(keycap_combo_strs(&["Ctrl", "F"], false, false))
                    .child(div().child(tr("guideTipSearch"))),
            );

        column()
            .gap(spx(14.))
            .child(step_badge("sparkles"))
            .child(
                column()
                    .gap(spx(6.))
                    .child(
                        div()
                            .text_size(fpx(18.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(p.ink))
                            .child(tr("guideReadyTitle")),
                    )
                    .child(
                        div()
                            .text_size(fpx(12.5))
                            .line_height(fpx(18.))
                            .text_color(rgb(p.muted))
                            .child(tr("guideReadyBody")),
                    ),
            )
            .child(
                column()
                    .gap(spx(8.))
                    .child(shortcut_tip)
                    .child(bullet_row(tr("guideTipProcessMenu")))
                    .child(bullet_row(tr("guideTipRunAndPause")))
                    .child(bullet_row(tr("guideTipHistory")))
                    .child(bullet_row(tr("guideTipComponents"))),
            )
            .child(
                div()
                    .pt(spx(4.))
                    .text_size(fpx(12.))
                    .line_height(fpx(18.))
                    .text_color(rgb(p.muted))
                    .child(tr("guideReadyFooter")),
            )
    }

    fn onboarding_dropdown_overlay(
        &self,
        dropdown: OnboardingDropdown,
        viewport: gpui::Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        match dropdown {
            OnboardingDropdown::Language { bounds, .. } => {
                let current = self.app_settings.language;
                let items = Language::ALL
                    .into_iter()
                    .map(|lang| {
                        let text: SharedString = lang
                            .native_label()
                            .map(SharedString::from)
                            .unwrap_or_else(|| crate::settings::tr("followSystem").into());
                        (lang, text, current == lang)
                    })
                    .collect();
                self.onboarding_dropdown_menu(
                    "onboarding-language-menu",
                    bounds,
                    viewport,
                    160.,
                    Some(280.),
                    items,
                    cx,
                    |this, lang, _, cx| {
                        if let Some(m) = &mut this.about_ui.onboarding {
                            m.dropdown = None;
                        }
                        if this.app_settings.language != lang
                            || this.settings_ui.error == Some("saveError")
                        {
                            let mut next = this.app_settings.clone();
                            next.language = lang;
                            if this.save_app_settings(next) {
                                crate::i18n::set_language(lang);
                                this.reload_locale(cx);
                            }
                        }
                        cx.notify();
                    },
                )
            }
            OnboardingDropdown::RefreshRate { bounds, .. } => {
                let current = self.interval_ms;
                let items = REFRESH_INTERVAL_MS_OPTIONS
                    .into_iter()
                    .map(|ms| {
                        (
                            ms,
                            SharedString::from(format_refresh_label(ms)),
                            current == ms,
                        )
                    })
                    .collect();
                self.onboarding_dropdown_menu(
                    "onboarding-refresh-menu",
                    bounds,
                    viewport,
                    136.,
                    None,
                    items,
                    cx,
                    |this, ms, _, cx| {
                        if let Some(m) = &mut this.about_ui.onboarding {
                            m.dropdown = None;
                        }
                        this.set_refresh_interval_ms(ms, true, cx);
                    },
                )
            }
            OnboardingDropdown::DownloadRoute { bounds, .. } => {
                let current = self.app_settings.update.download_route;
                let items = DownloadRoute::ALL
                    .into_iter()
                    .map(|r| (r, SharedString::from(route_label(r)), current == r))
                    .collect();
                self.onboarding_dropdown_menu(
                    "onboarding-route-menu",
                    bounds,
                    viewport,
                    220.,
                    None,
                    items,
                    cx,
                    |this, route, _, cx| {
                        if let Some(m) = &mut this.about_ui.onboarding {
                            m.dropdown = None;
                        }
                        if this.app_settings.update.download_route != route
                            || this.settings_ui.error == Some("saveError")
                        {
                            let mut next = this.app_settings.clone();
                            next.update.download_route = route;
                            this.save_app_settings(next);
                        }
                        cx.notify();
                    },
                )
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn onboarding_dropdown_menu<T: Copy + 'static>(
        &self,
        id: &'static str,
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
        min_width: f32,
        max_height: Option<f32>,
        items: Vec<(T, SharedString, bool)>,
        cx: &mut Context<Self>,
        on_select: impl Fn(&mut Monitor, T, &mut Window, &mut Context<Monitor>) + 'static,
    ) -> gpui::AnyElement {
        let p = palette();
        let row_h_px = f32::from(row_height(30.));
        let pad_margin = f32::from(spx(14.));
        let menu_w = px(f32::from(bounds.size.width).max(f32::from(spx(min_width))));
        let natural_h = items.len() as f32 * row_h_px + f32::from(spx(10.));
        let cap_h = max_height.map_or(natural_h, |mh| natural_h.min(f32::from(spx(mh))));
        let left = bounds
            .origin
            .x
            .min(viewport.width - menu_w - px(pad_margin))
            .max(px(pad_margin));
        let gap = spx(4.);
        let top = if bounds.bottom() + gap + px(cap_h) <= viewport.height - px(pad_margin) {
            bounds.bottom() + gap
        } else {
            (bounds.top() - px(cap_h) - gap).max(px(pad_margin))
        };
        let on_select = Rc::new(on_select);

        let mut list = column().id((id, 1usize)).gap(spx(1.));
        if let Some(mh) = max_height {
            list = list.max_h(spx(mh)).overflow_y_scroll();
        }
        for (idx, (val, text, selected)) in items.into_iter().enumerate() {
            let cb = on_select.clone();
            list = list.child(
                horizontal()
                    .id((id, idx + 10))
                    .px(spx(8.))
                    .h(row_height(30.))
                    .rounded_md()
                    .cursor_pointer()
                    .gap(spx(8.))
                    .when(selected, |d| d.bg(rgb(p.row_selected)))
                    .when(!selected, |d| d.hover(move |h| h.bg(rgb(p.menu_hover))))
                    .text_size(fpx(12.))
                    .text_color(rgb(p.ink))
                    .child(
                        div()
                            .w(spx(3.))
                            .h(spx(16.))
                            .flex_shrink_0()
                            .rounded_full()
                            .when(selected, |d| d.bg(rgb(p.blue))),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(text))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cb(this, val, window, cx);
                    })),
            );
        }

        div()
            .id(id)
            .absolute()
            .top(top)
            .left(left)
            .w(menu_w)
            .p(spx(4.))
            .occlude()
            .bg(rgb(p.menu_bg))
            .border_1()
            .border_color(rgb(p.edge_strong))
            .rounded_lg()
            .shadow_md()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    if bounds.contains(&event.position) {
                        return;
                    }
                    if let Some(m) = &mut this.about_ui.onboarding
                        && m.dropdown.take().is_some()
                    {
                        // Stop capture-phase propagation so closing an open dropdown does
                        // not also click through to the backdrop or underlying modal buttons.
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            )
            .child(list)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onboarding_modal_clamps_step_and_clears_dropdown() {
        let mut modal = OnboardingModal::new();
        assert_eq!(modal.step, 0);
        modal.dropdown = Some(OnboardingDropdown::Language {
            bounds: Bounds::default(),
            viewport: gpui::Size::default(),
        });

        modal.set_step(4);
        assert_eq!(modal.step, 4);
        assert!(modal.dropdown.is_none());

        modal.dropdown = Some(OnboardingDropdown::DownloadRoute {
            bounds: Bounds::default(),
            viewport: gpui::Size::default(),
        });
        modal.set_step(999);
        assert_eq!(modal.step, STEP_COUNT - 1);
        assert!(modal.dropdown.is_none());
    }
}
