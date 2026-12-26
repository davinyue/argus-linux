use super::components_page::notice_banner;
use super::surface::{glyph, glyph_colored};
use super::*;
use crate::memory_setup::ModuleStatus;
use crate::privileged::ServiceState;
use crate::rapl::RaplStatus;
use crate::settings::{DefaultPage, tr};
use crate::taskmgr_shortcut::{DesktopEnv, NativeMonitor, ShortcutState};
use gpui::{Bounds, Pixels, canvas};
use std::{cell::Cell, rc::Rc};

const GREEN: u32 = 0x1f9d55;
const AMBER: u32 = 0xc27a00;

#[derive(Clone, Debug)]
pub(super) struct DefaultPageMenu {
    pub(super) bounds: Bounds<Pixels>,
    pub(super) viewport: gpui::Size<Pixels>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PrivilegedBusy {
    Install,
    Update,
    Uninstall,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MemoryBusy {
    Install,
    Uninstall,
}

#[derive(Clone, Debug)]
pub(super) struct PermissionsSnapshot {
    pub(super) privileged: crate::privileged::ServiceStatus,
    pub(super) rapl: Option<RaplStatus>,
    pub(super) memory_module: ModuleStatus,
    pub(super) shortcut: crate::taskmgr_shortcut::ShortcutStatus,
}

pub(super) struct SettingsUi {
    pub(super) section: usize,
    pub(super) autostart_enabled: bool,
    pub(super) startup_dirty: bool,
    pub(super) error: Option<&'static str>,
    pub(super) scroll: gpui::ScrollHandle,
    pub(super) default_page_menu: Option<DefaultPageMenu>,
    pub(super) permissions: Option<PermissionsSnapshot>,
    pub(super) permissions_loading: bool,
    pub(super) permissions_gen: u64,
    pub(super) privileged_busy: Option<PrivilegedBusy>,
    pub(super) memory_busy: Option<MemoryBusy>,
    pub(super) shortcut_busy: bool,
}

impl SettingsUi {
    pub(super) fn new() -> Self {
        Self {
            section: 0,
            autostart_enabled: crate::settings::is_autostart_enabled(),
            startup_dirty: false,
            error: None,
            scroll: gpui::ScrollHandle::new(),
            default_page_menu: None,
            permissions: None,
            permissions_loading: false,
            permissions_gen: 0,
            privileged_busy: None,
            memory_busy: None,
            shortcut_busy: false,
        }
    }

    pub(super) fn clear_transient(&mut self) {
        self.default_page_menu = None;
        self.error = None;
    }
}

fn format_version_tag(version: Option<&str>, fallback: &str) -> String {
    let raw = version.unwrap_or(fallback).trim_start_matches('v');
    format!("v{raw}")
}

fn status_pill(color: u32, text: impl Into<gpui::SharedString>) -> gpui::Div {
    horizontal()
        .flex_shrink_0()
        .px_2()
        .py(px(3.))
        .rounded_full()
        .bg(rgb(0xffffff))
        .border_1()
        .border_color(rgb(EDGE))
        .gap(px(6.))
        .child(div().size(px(7.)).rounded_full().bg(rgb(color)))
        .child(
            div()
                .text_size(px(11.))
                .text_color(rgb(INK))
                .child(text.into()),
        )
}

fn action_button(
    id: impl Into<gpui::ElementId>,
    label_text: impl Into<gpui::SharedString>,
    disabled: bool,
    icon: Option<&str>,
) -> gpui::Stateful<gpui::Div> {
    let fg = if disabled { MUTED } else { INK };
    let mut btn = horizontal()
        .id(id)
        .flex_shrink_0()
        .px_3()
        .h(px(30.))
        .rounded_md()
        .bg(rgb(0xffffff))
        .border_1()
        .border_color(rgb(0xd4d8e1))
        .gap(px(6.))
        .text_size(px(12.))
        .text_color(rgb(fg));
    if disabled {
        btn = btn.opacity(0.6);
    } else {
        btn = btn.cursor_pointer().hover(|d| d.bg(rgb(0xf0f4f8)));
    }
    if let Some(icon_id) = icon {
        btn = btn.child(glyph_colored(icon_id, 13., fg));
    }
    btn.child(label_text.into())
}

fn toggle_switch(id: &'static str, enabled: bool) -> gpui::Stateful<gpui::Div> {
    horizontal()
        .id(id)
        .flex_shrink_0()
        .gap_2()
        .cursor_pointer()
        .child(
            div()
                .text_size(px(12.))
                .text_color(rgb(MUTED))
                .child(tr(if enabled { "on" } else { "off" })),
        )
        .child(
            horizontal()
                .w(px(42.))
                .h(px(22.))
                .px(px(3.))
                .rounded_full()
                .bg(rgb(if enabled { BLUE } else { 0xd2d7df }))
                .justify_start()
                .when(enabled, |d| d.justify_end())
                .child(div().size(px(16.)).rounded_full().bg(rgb(0xffffff))),
        )
}

fn permission_card(
    icon: &str,
    title_key: &str,
    subtitle_key: &str,
    right_el: gpui::AnyElement,
    bottom_left: gpui::AnyElement,
    bottom_buttons: Vec<gpui::AnyElement>,
) -> gpui::Div {
    let top = horizontal()
        .p_3()
        .gap_3()
        .items_start()
        .child(div().pt(px(2.)).child(glyph(icon, 19.)))
        .child(
            column()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(div().text_color(rgb(INK)).child(tr(title_key)))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(MUTED))
                        .child(tr(subtitle_key)),
                ),
        )
        .child(right_el);

    let mut bottom = horizontal()
        .px_3()
        .py(px(10.))
        .border_t_1()
        .border_color(rgb(EDGE))
        .gap_3()
        .justify_between()
        .child(div().flex_1().min_w_0().child(bottom_left));

    if !bottom_buttons.is_empty() {
        bottom = bottom.child(
            horizontal()
                .flex_shrink_0()
                .flex_wrap()
                .gap_2()
                .children(bottom_buttons),
        );
    }

    column()
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(EDGE))
        .rounded_lg()
        .child(top)
        .child(bottom)
}

impl Monitor {
    pub(super) fn refresh_settings_autostart(&mut self) {
        self.settings_ui.autostart_enabled = crate::settings::is_autostart_enabled();
    }

    pub(super) fn refresh_permissions_status(&mut self, cx: &mut Context<Self>) {
        self.settings_ui.permissions_gen = self.settings_ui.permissions_gen.wrapping_add(1);
        let generation = self.settings_ui.permissions_gen;
        let sensors_enabled = self.app_settings.kernel_sensors_enabled;
        self.settings_ui.permissions_loading = true;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let (snap, mem_setup, rapl_setup) = cx
                .background_executor()
                .spawn(async move {
                    let privileged = crate::privileged::probe_status();
                    let rapl = sensors_enabled.then(crate::rapl::status);
                    let memory_module = if sensors_enabled {
                        crate::memory_setup::status()
                    } else {
                        crate::memory_setup::status_without_sysfs_read()
                    };
                    let shortcut = crate::taskmgr_shortcut::detect_status();
                    let rapl_setup = rapl.map_or(crate::rapl::Setup::Hidden, |s| {
                        crate::rapl::setup_from_status(s, sensors_enabled)
                    });
                    let mem_setup =
                        crate::memory_setup::setup_from_status(memory_module, sensors_enabled);
                    let snap = PermissionsSnapshot {
                        privileged,
                        rapl,
                        memory_module,
                        shortcut,
                    };
                    (snap, mem_setup, rapl_setup)
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                if this.settings_ui.permissions_gen != generation {
                    return;
                }
                this.settings_ui.permissions = Some(snap);
                this.settings_ui.permissions_loading = false;
                if this.app_settings.kernel_sensors_enabled == sensors_enabled {
                    if this.memory_setup != crate::memory_setup::Setup::Installing
                        && !(this.memory_setup == crate::memory_setup::Setup::Failed
                            && mem_setup == crate::memory_setup::Setup::Offer)
                    {
                        this.memory_setup = mem_setup;
                    }
                    if this.rapl_setup != crate::rapl::Setup::Enabling
                        && !(this.rapl_setup == crate::rapl::Setup::Failed
                            && rapl_setup == crate::rapl::Setup::Offer)
                    {
                        this.rapl_setup = rapl_setup;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_privileged_install(&mut self, is_update: bool, cx: &mut Context<Self>) {
        if self.settings_ui.privileged_busy.is_some() {
            return;
        }
        self.settings_ui.privileged_busy = Some(if is_update {
            PrivilegedBusy::Update
        } else {
            PrivilegedBusy::Install
        });
        cx.notify();
        cx.spawn(async move |view, cx| {
            let res = cx
                .background_executor()
                .spawn(async { crate::privileged::install_authorize() })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.settings_ui.privileged_busy = None;
                crate::rapl::reset_retry();
                match res {
                    Ok(()) => {
                        let key = if is_update {
                            "serviceUpdateSuccess"
                        } else {
                            "serviceInstallSuccess"
                        };
                        this.show_toast(tr(key).to_owned(), false, cx);
                    }
                    Err(err) => {
                        let key = if is_update {
                            "serviceUpdateFailed"
                        } else {
                            "serviceInstallFailed"
                        };
                        this.show_toast(tr(key).replace("{error}", &err), true, cx);
                    }
                }
                this.refresh_permissions_status(cx);
            });
        })
        .detach();
    }

    fn start_privileged_uninstall(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.privileged_busy.is_some() {
            return;
        }
        self.settings_ui.privileged_busy = Some(PrivilegedBusy::Uninstall);
        cx.notify();
        cx.spawn(async move |view, cx| {
            let res = cx
                .background_executor()
                .spawn(async { crate::privileged::uninstall_authorize() })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.settings_ui.privileged_busy = None;
                crate::rapl::reset_retry();
                match res {
                    Ok(()) => {
                        this.show_toast(tr("serviceUninstallSuccess").to_owned(), false, cx);
                    }
                    Err(err) => {
                        this.show_toast(
                            tr("serviceUninstallFailed").replace("{error}", &err),
                            true,
                            cx,
                        );
                    }
                }
                this.refresh_permissions_status(cx);
            });
        })
        .detach();
    }

    fn toggle_kernel_sensors(&mut self, cx: &mut Context<Self>) {
        let mut next = self.app_settings.clone();
        next.kernel_sensors_enabled = !next.kernel_sensors_enabled;
        match next.save() {
            Ok(()) => {
                self.app_settings = next;
                self.settings_ui.error = None;
                crate::settings::sync_kernel_sensors_enabled(
                    self.app_settings.kernel_sensors_enabled,
                );
                crate::memory::invalidate_inventory();
                cx.background_executor()
                    .spawn(async {
                        crate::memory::inventory();
                    })
                    .detach();
                crate::rapl::reset_retry();
                if !self.app_settings.kernel_sensors_enabled {
                    self.memory_setup = crate::memory_setup::Setup::Hidden;
                    self.rapl_setup = crate::rapl::Setup::Hidden;
                }
                self.refresh_permissions_status(cx);
            }
            Err(_) => {
                self.settings_ui.error = Some("saveError");
                cx.notify();
            }
        }
    }

    fn start_memory_install(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.memory_busy.is_some()
            || self.memory_setup == crate::memory_setup::Setup::Installing
        {
            return;
        }
        self.settings_ui.memory_busy = Some(MemoryBusy::Install);
        self.memory_setup = crate::memory_setup::Setup::Installing;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let success = cx
                .background_executor()
                .spawn(async {
                    let ok = crate::memory_setup::authorize();
                    if ok {
                        crate::memory::invalidate_inventory();
                        crate::memory::inventory();
                    }
                    ok
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.settings_ui.memory_busy = None;
                if success {
                    this.memory_setup = crate::memory_setup::Setup::Hidden;
                    this.show_toast(tr("moduleInstallSuccess").to_owned(), false, cx);
                } else {
                    this.memory_setup = crate::memory_setup::Setup::Failed;
                    this.show_toast(tr("moduleInstallFailed").to_owned(), true, cx);
                }
                this.refresh_permissions_status(cx);
            });
        })
        .detach();
    }

    fn start_memory_uninstall(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.memory_busy.is_some()
            || self.memory_setup == crate::memory_setup::Setup::Installing
        {
            return;
        }
        self.settings_ui.memory_busy = Some(MemoryBusy::Uninstall);
        cx.notify();
        cx.spawn(async move |view, cx| {
            let res = cx
                .background_executor()
                .spawn(async {
                    let res = crate::memory_setup::uninstall_authorize();
                    if res.is_ok() {
                        crate::memory::invalidate_inventory();
                        crate::memory::inventory();
                    }
                    res
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.settings_ui.memory_busy = None;
                match res {
                    Ok(()) => {
                        this.show_toast(tr("moduleUninstallSuccess").to_owned(), false, cx);
                    }
                    Err(err) => {
                        this.show_toast(
                            tr("moduleUninstallFailed").replace("{error}", &err),
                            true,
                            cx,
                        );
                    }
                }
                this.refresh_permissions_status(cx);
            });
        })
        .detach();
    }

    fn start_shortcut_enable(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.shortcut_busy {
            return;
        }
        self.settings_ui.shortcut_busy = true;
        let mut saved_xfce = self.app_settings.saved_xfce_shortcut.clone();
        cx.notify();
        cx.spawn(async move |view, cx| {
            let (res, updated_xfce) = cx
                .background_executor()
                .spawn(async move {
                    let res = crate::taskmgr_shortcut::enable_shortcut(&mut saved_xfce);
                    (res, saved_xfce)
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.settings_ui.shortcut_busy = false;
                if res.is_ok() && updated_xfce != this.app_settings.saved_xfce_shortcut {
                    let mut next = this.app_settings.clone();
                    next.saved_xfce_shortcut = updated_xfce;
                    if next.save().is_ok() {
                        this.app_settings = next;
                    } else {
                        this.settings_ui.error = Some("saveError");
                    }
                }
                match res {
                    Ok(()) => {
                        this.show_toast(tr("taskmgrEnableSuccess").to_owned(), false, cx);
                    }
                    Err(err) => {
                        this.show_toast(
                            tr("taskmgrEnableFailed").replace("{error}", &err),
                            true,
                            cx,
                        );
                    }
                }
                this.refresh_permissions_status(cx);
            });
        })
        .detach();
    }

    fn start_shortcut_restore(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.shortcut_busy {
            return;
        }
        self.settings_ui.shortcut_busy = true;
        let mut saved_xfce = self.app_settings.saved_xfce_shortcut.clone();
        cx.notify();
        cx.spawn(async move |view, cx| {
            let (res, updated_xfce) = cx
                .background_executor()
                .spawn(async move {
                    let res = crate::taskmgr_shortcut::restore_shortcut(&mut saved_xfce);
                    (res, saved_xfce)
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.settings_ui.shortcut_busy = false;
                if res.is_ok() && updated_xfce != this.app_settings.saved_xfce_shortcut {
                    let mut next = this.app_settings.clone();
                    next.saved_xfce_shortcut = updated_xfce;
                    if next.save().is_ok() {
                        this.app_settings = next;
                    } else {
                        this.settings_ui.error = Some("saveError");
                    }
                }
                match res {
                    Ok(()) => {
                        this.show_toast(tr("taskmgrRestoreSuccess").to_owned(), false, cx);
                    }
                    Err(err) => {
                        this.show_toast(
                            tr("taskmgrRestoreFailed").replace("{error}", &err),
                            true,
                            cx,
                        );
                    }
                }
                this.refresh_permissions_status(cx);
            });
        })
        .detach();
    }

    fn open_native_monitor(&mut self, monitor: NativeMonitor, cx: &mut Context<Self>) {
        cx.spawn(async move |view, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { crate::taskmgr_shortcut::launch_native_monitor(&monitor) })
                .await;
            if let Err(err) = res {
                let _ = view.update(cx, |this, cx| {
                    this.show_toast(
                        tr("taskmgrOpenNativeFailed").replace("{error}", &err),
                        true,
                        cx,
                    );
                });
            }
        })
        .detach();
    }

    fn privilege_status_card(&self) -> gpui::Div {
        let pill = if self.is_root {
            status_pill(GREEN, tr("badgeRoot"))
        } else if let Some(snap) = &self.settings_ui.permissions {
            if !snap.privileged.peer_authorized_manage && !snap.privileged.pkexec_available {
                status_pill(AMBER, tr("badgePkexecMissing"))
            } else {
                status_pill(BLUE, tr("badgeStandard"))
            }
        } else {
            status_pill(MUTED, tr("statusChecking"))
        };

        let process_part = format!(
            "{}{}",
            tr("currentProcessPrefix"),
            tr(if self.is_root {
                "processRoot"
            } else {
                "processStandard"
            })
        );
        let auth_detail = if self.is_root {
            tr("authModeRoot").to_owned()
        } else if let Some(snap) = &self.settings_ui.permissions {
            if snap.privileged.peer_authorized_manage {
                let ver = snap
                    .privileged
                    .service_version
                    .as_deref()
                    .unwrap_or(snap.privileged.app_version)
                    .trim_start_matches('v');
                tr("authModeService").replace("{version}", ver)
            } else if snap.privileged.pkexec_available {
                tr("authModePkexec").to_owned()
            } else {
                tr("authModeNone").to_owned()
            }
        } else {
            tr("statusChecking").to_owned()
        };
        let detail = format!("{process_part}  ·  {}{}", tr("authModePrefix"), auth_detail);

        permission_card(
            "shield",
            "privilegeStatus",
            "privilegeStatusHelp",
            pill.into_any_element(),
            div()
                .text_size(px(12.))
                .text_color(rgb(MUTED))
                .child(detail)
                .into_any_element(),
            Vec::new(),
        )
    }

    fn privileged_service_card(&self, cx: &mut Context<Self>) -> gpui::Div {
        let busy_op = self.settings_ui.privileged_busy;
        let busy = busy_op.is_some();
        let loading = self.settings_ui.permissions_loading;

        let (pill, hint) = if let Some(snap) = &self.settings_ui.permissions {
            let p = &snap.privileged;
            let ver = format_version_tag(p.service_version.as_deref(), p.app_version);
            match p.state {
                ServiceState::Connected => (
                    status_pill(GREEN, tr("serviceConnected").replace("{version}", &ver)),
                    tr("serviceHintConnected").to_owned(),
                ),
                ServiceState::ConnectedReadOnly => (
                    status_pill(AMBER, tr("serviceReadOnly").replace("{version}", &ver)),
                    tr("serviceHintReadOnly").to_owned(),
                ),
                ServiceState::NeedsUpdate => {
                    let hint = match p.service_version.as_deref() {
                        Some(svc) if svc != p.app_version => tr("serviceHintNeedsUpdate")
                            .replace("{service}", svc)
                            .replace("{app}", p.app_version),
                        _ => tr("serviceHintNeedsUpdateGeneric").to_owned(),
                    };
                    (
                        status_pill(AMBER, tr("serviceNeedsUpdate").replace("{version}", &ver)),
                        hint,
                    )
                }
                ServiceState::InstalledStopped => (
                    status_pill(AMBER, tr("serviceStopped")),
                    tr("serviceHintStopped").to_owned(),
                ),
                ServiceState::NotInstalled => (
                    status_pill(MUTED, tr("serviceNotInstalled")),
                    tr("serviceHintNotInstalled").to_owned(),
                ),
                ServiceState::Unavailable => (
                    status_pill(MUTED, tr("serviceUnavailable")),
                    tr("serviceHintUnavailable").to_owned(),
                ),
            }
        } else {
            (
                status_pill(MUTED, tr("statusChecking")),
                tr("statusChecking").to_owned(),
            )
        };

        let mut buttons = Vec::new();
        let refresh_disabled = busy || loading;
        buttons.push(
            action_button(
                "settings-service-refresh",
                tr("refreshStatus"),
                refresh_disabled,
                Some("refresh"),
            )
            .when(!refresh_disabled, |d| {
                d.on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_permissions_status(cx);
                }))
            })
            .into_any_element(),
        );

        if let Some(snap) = &self.settings_ui.permissions {
            let can_authorize = snap.privileged.pkexec_available || self.is_root;
            let action_disabled = busy || !can_authorize;
            match snap.privileged.state {
                ServiceState::NotInstalled => {
                    let label_text = if busy_op == Some(PrivilegedBusy::Install) {
                        tr("working")
                    } else {
                        tr("installService")
                    };
                    buttons.push(
                        action_button(
                            "settings-service-install",
                            label_text,
                            action_disabled,
                            None,
                        )
                        .when(!action_disabled, |d| {
                            d.on_click(cx.listener(|this, _, _, cx| {
                                this.start_privileged_install(false, cx);
                            }))
                        })
                        .into_any_element(),
                    );
                }
                ServiceState::ConnectedReadOnly
                | ServiceState::NeedsUpdate
                | ServiceState::InstalledStopped => {
                    let update_label = if busy_op == Some(PrivilegedBusy::Update) {
                        tr("working")
                    } else {
                        tr("updateService")
                    };
                    buttons.push(
                        action_button(
                            "settings-service-update",
                            update_label,
                            action_disabled,
                            None,
                        )
                        .when(!action_disabled, |d| {
                            d.on_click(cx.listener(|this, _, _, cx| {
                                this.start_privileged_install(true, cx);
                            }))
                        })
                        .into_any_element(),
                    );
                    let uninstall_label = if busy_op == Some(PrivilegedBusy::Uninstall) {
                        tr("working")
                    } else {
                        tr("uninstall")
                    };
                    buttons.push(
                        action_button(
                            "settings-service-uninstall",
                            uninstall_label,
                            action_disabled,
                            None,
                        )
                        .when(!action_disabled, |d| {
                            d.on_click(cx.listener(|this, _, _, cx| {
                                this.start_privileged_uninstall(cx);
                            }))
                        })
                        .into_any_element(),
                    );
                }
                ServiceState::Connected => {
                    let label_text = if busy_op == Some(PrivilegedBusy::Uninstall) {
                        tr("working")
                    } else {
                        tr("uninstall")
                    };
                    buttons.push(
                        action_button(
                            "settings-service-uninstall",
                            label_text,
                            action_disabled,
                            None,
                        )
                        .when(!action_disabled, |d| {
                            d.on_click(cx.listener(|this, _, _, cx| {
                                this.start_privileged_uninstall(cx);
                            }))
                        })
                        .into_any_element(),
                    );
                }
                ServiceState::Unavailable => {}
            }
        }

        permission_card(
            "shield",
            "privilegedService",
            "privilegedServiceHelp",
            pill.into_any_element(),
            div()
                .text_size(px(12.))
                .text_color(rgb(MUTED))
                .child(hint)
                .into_any_element(),
            buttons,
        )
    }

    fn kernel_sensors_card(&self, cx: &mut Context<Self>) -> gpui::Div {
        let enabled = self.app_settings.kernel_sensors_enabled;
        let busy = self.settings_ui.memory_busy.is_some()
            || self.memory_setup == crate::memory_setup::Setup::Installing;
        let installing = self.settings_ui.memory_busy == Some(MemoryBusy::Install)
            || self.memory_setup == crate::memory_setup::Setup::Installing;
        let uninstalling = self.settings_ui.memory_busy == Some(MemoryBusy::Uninstall);

        let switch = toggle_switch("settings-kernel-sensors-toggle", enabled).on_click(
            cx.listener(|this, _, _, cx| {
                this.settings_ui.default_page_menu = None;
                this.toggle_kernel_sensors(cx);
            }),
        );

        let bottom_left = if !enabled {
            div()
                .text_size(px(12.))
                .text_color(rgb(MUTED))
                .child(tr("sensorStatusDisabled"))
                .into_any_element()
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
            column()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(MUTED))
                        .child(tr(mem_key)),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(MUTED))
                        .child(tr(rapl_key)),
                )
                .into_any_element()
        } else {
            div()
                .text_size(px(12.))
                .text_color(rgb(MUTED))
                .child(tr("statusChecking"))
                .into_any_element()
        };

        let mut buttons = Vec::new();
        if enabled && let Some(snap) = &self.settings_ui.permissions {
            let can_authorize = snap.privileged.pkexec_available || self.is_root;
            let disabled = busy || !can_authorize;
            match snap.memory_module {
                ModuleStatus::NotInstalledSupported => {
                    let text = if installing {
                        tr("working")
                    } else {
                        tr("installModule")
                    };
                    buttons.push(
                        action_button("settings-memory-install", text, disabled, None)
                            .when(!disabled, |d| {
                                d.on_click(cx.listener(|this, _, _, cx| {
                                    this.start_memory_install(cx);
                                }))
                            })
                            .into_any_element(),
                    );
                }
                ModuleStatus::InstalledNotLoaded => {
                    let install_text = if installing {
                        tr("working")
                    } else {
                        tr("installModule")
                    };
                    buttons.push(
                        action_button("settings-memory-install", install_text, disabled, None)
                            .when(!disabled, |d| {
                                d.on_click(cx.listener(|this, _, _, cx| {
                                    this.start_memory_install(cx);
                                }))
                            })
                            .into_any_element(),
                    );
                    let uninstall_text = if uninstalling {
                        tr("working")
                    } else {
                        tr("uninstallModule")
                    };
                    buttons.push(
                        action_button("settings-memory-uninstall", uninstall_text, disabled, None)
                            .when(!disabled, |d| {
                                d.on_click(cx.listener(|this, _, _, cx| {
                                    this.start_memory_uninstall(cx);
                                }))
                            })
                            .into_any_element(),
                    );
                }
                ModuleStatus::Loaded => {
                    let text = if uninstalling {
                        tr("working")
                    } else {
                        tr("uninstallModule")
                    };
                    buttons.push(
                        action_button("settings-memory-uninstall", text, disabled, None)
                            .when(!disabled, |d| {
                                d.on_click(cx.listener(|this, _, _, cx| {
                                    this.start_memory_uninstall(cx);
                                }))
                            })
                            .into_any_element(),
                    );
                }
                ModuleStatus::Unsupported => {}
            }
        }

        permission_card(
            "bolt",
            "kernelSensors",
            "kernelSensorsHelp",
            switch.into_any_element(),
            bottom_left,
            buttons,
        )
    }

    fn taskmgr_shortcut_card(&self, cx: &mut Context<Self>) -> gpui::Div {
        let busy = self.settings_ui.shortcut_busy;

        let (pill, hint) = if let Some(snap) = &self.settings_ui.permissions {
            let desktop = snap.shortcut.desktop.display_name();
            match snap.shortcut.state {
                ShortcutState::Replaced => (
                    status_pill(GREEN, tr("taskmgrReplaced")),
                    tr("taskmgrHintReplaced").replace("{desktop}", desktop),
                ),
                ShortcutState::Default => (
                    status_pill(MUTED, tr("taskmgrDefault")),
                    tr("taskmgrHintDefault").replace("{desktop}", desktop),
                ),
                ShortcutState::Unsupported => {
                    let empty_desktop = matches!(
                        &snap.shortcut.desktop,
                        DesktopEnv::Unsupported(name) if name.trim().is_empty()
                    );
                    let msg = if empty_desktop {
                        tr("taskmgrHintUnsupported").to_owned()
                    } else {
                        tr("taskmgrHintUnsupportedNamed").replace("{desktop}", desktop)
                    };
                    (status_pill(AMBER, tr("taskmgrUnsupported")), msg)
                }
            }
        } else {
            (
                status_pill(MUTED, tr("statusChecking")),
                tr("statusChecking").to_owned(),
            )
        };

        let mut buttons = Vec::new();
        if let Some(snap) = &self.settings_ui.permissions {
            match snap.shortcut.state {
                ShortcutState::Default => {
                    let text = if busy {
                        tr("working")
                    } else {
                        tr("setAsArgus")
                    };
                    buttons.push(
                        action_button("settings-taskmgr-enable", text, busy, None)
                            .when(!busy, |d| {
                                d.on_click(cx.listener(|this, _, _, cx| {
                                    this.start_shortcut_enable(cx);
                                }))
                            })
                            .into_any_element(),
                    );
                }
                ShortcutState::Replaced => {
                    let text = if busy {
                        tr("working")
                    } else {
                        tr("restoreDefaultShortcut")
                    };
                    buttons.push(
                        action_button("settings-taskmgr-restore", text, busy, None)
                            .when(!busy, |d| {
                                d.on_click(cx.listener(|this, _, _, cx| {
                                    this.start_shortcut_restore(cx);
                                }))
                            })
                            .into_any_element(),
                    );
                }
                ShortcutState::Unsupported => {}
            }

            if let Some(monitor) = snap.shortcut.native_monitor.clone() {
                buttons.push(
                    action_button(
                        "settings-taskmgr-native",
                        tr("openNativeMonitor"),
                        false,
                        Some("external_link"),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_native_monitor(monitor.clone(), cx);
                    }))
                    .into_any_element(),
                );
            }
        }

        permission_card(
            "keyboard",
            "replaceTaskManager",
            "replaceTaskManagerHelp",
            pill.into_any_element(),
            div()
                .text_size(px(12.))
                .text_color(rgb(MUTED))
                .child(hint)
                .into_any_element(),
            buttons,
        )
    }

    pub(super) fn settings_page(&self, cx: &mut Context<Self>) -> gpui::Div {
        let sidebar_items = [
            (0usize, "power", tr("startupAndBackground")),
            (1usize, "shield", tr("permissions")),
        ];
        let mut sidebar = column().w(px(155.)).flex_shrink_0().gap_2();
        for (i, icon, text) in sidebar_items {
            let active = self.settings_ui.section == i;
            sidebar = sidebar.child(
                horizontal()
                    .id(("settings-section", i))
                    .gap_2()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if active { EDGE } else { PANEL }))
                    .cursor_pointer()
                    .bg(rgb(if active { 0xffffff } else { PANEL }))
                    .child(div().w(px(3.)).h(px(16.)).rounded_full().bg(rgb(if active {
                        BLUE
                    } else {
                        PANEL
                    })))
                    .child(glyph(icon, 16.))
                    .child(text)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings_ui.default_page_menu = None;
                        this.settings_ui.section = i;
                        this.settings_ui.scroll.scroll_to_top_of_item(i);
                        if i == 1
                            && this.settings_ui.permissions.is_none()
                            && !this.settings_ui.permissions_loading
                        {
                            this.refresh_permissions_status(cx);
                        }
                        cx.notify();
                    })),
            );
        }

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
                toggle_switch("settings-autostart-toggle", autostart_enabled).on_click(
                    cx.listener(|this, _, _, cx| {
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
                    }),
                ),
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

        let startup_section = column()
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

        let permissions_section = column()
            .gap_2()
            .child(div().text_size(px(17.)).child(tr("permissions")))
            .child(self.privilege_status_card())
            .child(self.privileged_service_card(cx))
            .child(self.kernel_sensors_card(cx))
            .child(self.taskmgr_shortcut_card(cx));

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
                            .child(startup_section)
                            .child(permissions_section),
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
                            let mut next = this.app_settings.clone();
                            next.default_page = page;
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
