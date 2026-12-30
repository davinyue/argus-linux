mod data_history;
mod rules_update_io;

pub(super) use rules_update_io::{ReleaseNotesModalState, UpdatePhase, channel_label, route_label};

use super::surface::glyph_colored;
use super::theme::{self, fpx, palette, row_height, spx, ui_scale};
use super::*;
use crate::memory_setup::ModuleStatus;
use crate::privileged::ServiceState;
use crate::rapl::RaplStatus;
use crate::settings::{
    AppSettings, DefaultPage, GroupByUserMode, Language, NameBadgesSettings, NavPosition,
    OverviewStripMode, ProcessHideRules, ThemeMode, tr,
};
use crate::taskmgr_shortcut::{DesktopEnv, NativeMonitor, ShortcutState};
use gpui::{Bounds, FontWeight, MouseButton, Pixels, SharedString, canvas, rgba, uniform_list};
use std::{cell::Cell, rc::Rc, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FontKind {
    Ui,
    Mono,
}

#[derive(Clone, Debug)]
pub(super) enum SettingsOverlay {
    LanguageMenu {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    OverviewStripMenu {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    GroupByUserMenu {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    DefaultPageMenu {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    FontPicker {
        kind: FontKind,
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    RefreshIntervalMenu {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    MinimizedRefreshMenu {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    HideReleaseMemoryMenu {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    ByteUnitMenu {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    HistoryMaxProcessesMenu {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    HistoryRetentionDaysMenu {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    HistoryRetentionSpaceMenu {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    HistoryRollupMenu {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    RulePriorityMenu {
        index: usize,
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    UpdateChannelMenu {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    DownloadRouteMenu {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
    MirrorProxyMenu {
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
    },
}

impl SettingsOverlay {
    fn viewport(&self) -> gpui::Size<Pixels> {
        match *self {
            Self::LanguageMenu { viewport, .. }
            | Self::OverviewStripMenu { viewport, .. }
            | Self::GroupByUserMenu { viewport, .. }
            | Self::DefaultPageMenu { viewport, .. }
            | Self::FontPicker { viewport, .. }
            | Self::RefreshIntervalMenu { viewport, .. }
            | Self::MinimizedRefreshMenu { viewport, .. }
            | Self::HideReleaseMemoryMenu { viewport, .. }
            | Self::ByteUnitMenu { viewport, .. }
            | Self::HistoryMaxProcessesMenu { viewport, .. }
            | Self::HistoryRetentionDaysMenu { viewport, .. }
            | Self::HistoryRetentionSpaceMenu { viewport, .. }
            | Self::HistoryRollupMenu { viewport, .. }
            | Self::RulePriorityMenu { viewport, .. }
            | Self::UpdateChannelMenu { viewport, .. }
            | Self::DownloadRouteMenu { viewport, .. }
            | Self::MirrorProxyMenu { viewport, .. } => viewport,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SettingsNumberKind {
    UiScale,
    FontSize,
}

#[derive(Clone, Debug)]
pub(super) struct SettingsNumberEdit {
    pub(super) kind: SettingsNumberKind,
    pub(super) draft: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HideRuleField {
    Show,
    Hide,
}

#[derive(Clone, Debug)]
pub(super) struct HideRulesModalState {
    pub(super) active_field: HideRuleField,
    pub(super) show_draft: String,
    pub(super) hide_draft: String,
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

#[derive(Clone, Debug, Default)]
pub(super) struct HotkeyRecordingState {
    pub(super) pending: Option<crate::global_hotkey::GlobalHotkey>,
    pub(super) invalid: bool,
}

#[derive(Clone, Debug)]
pub(super) struct ShortcutsModalState {
    pub(super) scroll: gpui::ScrollHandle,
    pub(super) list_open: bool,
    pub(super) history_keys_open: bool,
    pub(super) history_mouse_open: bool,
}

impl ShortcutsModalState {
    pub(super) fn new() -> Self {
        Self {
            scroll: gpui::ScrollHandle::new(),
            list_open: false,
            history_keys_open: false,
            history_mouse_open: false,
        }
    }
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
    pub(super) search_query: String,
    pub(super) autostart_enabled: bool,
    pub(super) startup_dirty: bool,
    pub(super) error: Option<&'static str>,
    pub(super) scroll: gpui::ScrollHandle,
    pub(super) pending_scroll_section: Option<usize>,
    pub(super) overlay: Option<SettingsOverlay>,
    pub(super) number_edit: Option<SettingsNumberEdit>,
    pub(super) font_search: String,
    pub(super) font_search_focused: bool,
    pub(super) cached_fonts: Option<Vec<String>>,
    pub(super) font_scroll: gpui::UniformListScrollHandle,
    pub(super) badges_expanded: bool,
    pub(super) hide_rules_modal: Option<HideRulesModalState>,
    pub(super) permissions: Option<PermissionsSnapshot>,
    pub(super) permissions_loading: bool,
    pub(super) permissions_gen: u64,
    pub(super) privileged_busy: Option<PrivilegedBusy>,
    pub(super) memory_busy: Option<MemoryBusy>,
    pub(super) shortcut_busy: bool,
    pub(super) hotkey_recording: Option<HotkeyRecordingState>,
    pub(super) hotkey_busy: bool,
    pub(super) hotkey_error: Option<String>,
    pub(super) shortcuts_modal: Option<ShortcutsModalState>,
    pub(super) history_stats: Option<crate::history::HistoryStorageStats>,
    pub(super) history_stats_loading: bool,
    pub(super) history_stats_gen: u64,
    pub(super) history_busy: bool,
    pub(super) history_notice: Option<(String, bool)>,
    pub(super) clear_history_modal: bool,
    pub(super) rule_draft: String,
    pub(super) rule_input_focused: bool,
    pub(super) update_state: rules_update_io::UpdateRuntimeState,
    pub(super) release_notes_modal: Option<ReleaseNotesModalState>,
    pub(super) config_io_busy: bool,
    pub(super) config_io_notice: Option<(String, bool)>,
    pub(super) import_confirm_modal: Option<rules_update_io::ImportConfirmModalState>,
}

impl SettingsUi {
    pub(super) fn new() -> Self {
        Self {
            section: 0,
            search_query: String::new(),
            autostart_enabled: crate::settings::is_autostart_enabled(),
            startup_dirty: false,
            error: None,
            scroll: gpui::ScrollHandle::new(),
            pending_scroll_section: None,
            overlay: None,
            number_edit: None,
            font_search: String::new(),
            font_search_focused: false,
            cached_fonts: None,
            font_scroll: gpui::UniformListScrollHandle::new(),
            badges_expanded: false,
            hide_rules_modal: None,
            permissions: None,
            permissions_loading: false,
            permissions_gen: 0,
            privileged_busy: None,
            memory_busy: None,
            shortcut_busy: false,
            hotkey_recording: None,
            hotkey_busy: false,
            hotkey_error: None,
            shortcuts_modal: None,
            history_stats: None,
            history_stats_loading: false,
            history_stats_gen: 0,
            history_busy: false,
            history_notice: None,
            clear_history_modal: false,
            rule_draft: String::new(),
            rule_input_focused: false,
            update_state: rules_update_io::UpdateRuntimeState::default(),
            release_notes_modal: None,
            config_io_busy: false,
            config_io_notice: None,
            import_confirm_modal: None,
        }
    }

    pub(super) fn is_recording_hotkey(&self) -> bool {
        self.hotkey_recording.is_some()
    }

    pub(super) fn clear_transient(&mut self) {
        self.pending_scroll_section = None;
        self.overlay = None;
        self.hide_rules_modal = None;
        self.shortcuts_modal = None;
        self.clear_history_modal = false;
        self.release_notes_modal = None;
        self.import_confirm_modal = None;
        self.hotkey_recording = None;
        self.number_edit = None;
        self.font_search.clear();
        self.font_search_focused = false;
        self.rule_input_focused = false;
        self.error = None;
        self.history_notice = None;
        self.config_io_notice = None;
    }

    pub(super) fn release_caches(&mut self) {
        self.cached_fonts = None;
    }

    pub(super) fn has_overlay(&self) -> bool {
        self.overlay.is_some()
            || self.hide_rules_modal.is_some()
            || self.shortcuts_modal.is_some()
            || self.clear_history_modal
            || self.release_notes_modal.is_some()
            || self.import_confirm_modal.is_some()
    }

    pub(super) fn close_overlays(&mut self) -> bool {
        let mut closed = self.overlay.take().is_some();
        closed |= self.hide_rules_modal.take().is_some();
        closed |= self.shortcuts_modal.take().is_some();
        if self.clear_history_modal {
            self.clear_history_modal = false;
            closed = true;
        }
        closed |= self.release_notes_modal.take().is_some();
        closed |= self.import_confirm_modal.take().is_some();
        closed |= self.hotkey_recording.take().is_some();
        closed |= self.number_edit.take().is_some();
        if self.font_search_focused {
            self.font_search_focused = false;
            closed = true;
        }
        if self.rule_input_focused {
            self.rule_input_focused = false;
            closed = true;
        }
        self.font_search.clear();
        closed
    }

    pub(super) fn active_text_target(&self, search_focused: bool) -> Option<text_input::Target> {
        if let Some(modal) = &self.hide_rules_modal {
            return Some(match modal.active_field {
                HideRuleField::Show => text_input::Target::SettingsHideRuleShow,
                HideRuleField::Hide => text_input::Target::SettingsHideRuleHide,
            });
        }
        if matches!(self.overlay, Some(SettingsOverlay::FontPicker { .. }))
            && self.font_search_focused
        {
            return Some(text_input::Target::SettingsFontSearch);
        }
        if search_focused && let Some(edit) = &self.number_edit {
            return Some(match edit.kind {
                SettingsNumberKind::UiScale => text_input::Target::SettingsUiScale,
                SettingsNumberKind::FontSize => text_input::Target::SettingsFontSize,
            });
        }
        if search_focused && self.rule_input_focused {
            return Some(text_input::Target::SettingsRuleName);
        }
        None
    }

    pub(super) fn number_edit_draft(&self) -> Option<&str> {
        self.number_edit.as_ref().map(|e| e.draft.as_str())
    }

    pub(super) fn number_edit_draft_mut(&mut self) -> Option<&mut String> {
        self.number_edit.as_mut().map(|e| &mut e.draft)
    }

    pub(super) fn hide_rule_draft(&self, show: bool) -> Option<&str> {
        self.hide_rules_modal.as_ref().map(|m| {
            if show {
                m.show_draft.as_str()
            } else {
                m.hide_draft.as_str()
            }
        })
    }

    pub(super) fn hide_rule_draft_mut(&mut self, show: bool) -> Option<&mut String> {
        self.hide_rules_modal.as_mut().map(|m| {
            if show {
                &mut m.show_draft
            } else {
                &mut m.hide_draft
            }
        })
    }
}

pub(super) fn format_version_tag(version: Option<&str>, fallback: &str) -> String {
    let raw = version.unwrap_or(fallback).trim_start_matches('v');
    format!("v{raw}")
}

fn is_likely_mono_font(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "mono",
        "code",
        "consolas",
        "courier",
        "fira",
        "jetbrains",
        "hack",
        "iosevka",
        "cascadia",
        "ubuntu mono",
        "dejavu sans mono",
        "liberation mono",
        "noto sans mono",
        "inconsolata",
        "source code",
        "menlo",
        "terminus",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

fn is_symbol_font(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "d050000l",
        "dingbat",
        "symbol",
        "wingding",
        "webding",
        "emoji",
        "marlett",
        "braille",
        "fontawesome",
        "weather",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

fn matches_query(query: &str, terms: &[&str]) -> bool {
    if query.is_empty() {
        return true;
    }
    terms.iter().any(|term| term.to_lowercase().contains(query))
}

fn settings_notice_banner(text: impl Into<SharedString>, error: bool) -> gpui::Div {
    let p = palette();
    let (bg, border, fg) = if error {
        (p.red_bg, p.red_edge, p.red)
    } else {
        (p.amber_bg, p.amber_edge, p.amber)
    };
    div()
        .rounded_md()
        .border_1()
        .border_color(rgb(border))
        .bg(rgb(bg))
        .px(spx(12.))
        .py(spx(8.))
        .text_size(fpx(12.))
        .text_color(rgb(fg))
        .child(text.into())
}

pub(super) fn keycap_badge(text: impl Into<SharedString>, muted: bool) -> gpui::Div {
    let p = palette();
    div()
        .px(spx(8.))
        .py(spx(3.))
        .rounded(px(5.))
        .border_1()
        .border_color(rgb(if muted { p.edge } else { p.edge_strong }))
        .bg(rgb(p.card))
        .text_size(fpx(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(if muted { p.muted } else { p.ink }))
        .child(text.into())
}

pub(super) fn keycap_combo(tokens: &[String], with_plus: bool, muted: bool) -> gpui::Div {
    let p = palette();
    let mut row = horizontal().flex_shrink_0().gap(spx(4.)).items_center();
    for (idx, token) in tokens.iter().enumerate() {
        if with_plus && idx > 0 {
            row = row.child(
                div()
                    .text_size(fpx(11.))
                    .text_color(rgb(p.muted))
                    .child("+"),
            );
        }
        row = row.child(keycap_badge(token.clone(), muted));
    }
    row
}

pub(super) fn keycap_combo_strs(tokens: &[&str], with_plus: bool, muted: bool) -> gpui::Div {
    let p = palette();
    let mut row = horizontal().flex_shrink_0().gap(spx(4.)).items_center();
    for (idx, &token) in tokens.iter().enumerate() {
        if with_plus && idx > 0 {
            row = row.child(
                div()
                    .text_size(fpx(11.))
                    .text_color(rgb(p.muted))
                    .child("+"),
            );
        }
        row = row.child(keycap_badge(token, muted));
    }
    row
}

pub(super) fn format_hotkey_error(err: &crate::global_hotkey::HotkeyError) -> String {
    match err {
        crate::global_hotkey::HotkeyError::Conflict(shortcut) => {
            tr("shortcutConflict").replace("{shortcut}", shortcut)
        }
        crate::global_hotkey::HotkeyError::UnsupportedWayland { desktop, command } => {
            if desktop.trim().is_empty() {
                tr("shortcutWaylandUnsupported").replace("{command}", command)
            } else {
                tr("shortcutWaylandUnsupportedNamed")
                    .replace("{desktop}", desktop)
                    .replace("{command}", command)
            }
        }
        crate::global_hotkey::HotkeyError::Backend(msg) => {
            tr("shortcutRegisterFailed").replace("{error}", msg)
        }
    }
}

pub(super) fn status_pill(color: u32, text: impl Into<SharedString>) -> gpui::Div {
    let p = palette();
    horizontal()
        .flex_shrink_0()
        .px(spx(8.))
        .py(spx(3.))
        .rounded_full()
        .bg(rgb(p.card))
        .border_1()
        .border_color(rgb(p.edge))
        .gap(spx(6.))
        .child(div().size(spx(7.)).rounded_full().bg(rgb(color)))
        .child(
            div()
                .text_size(fpx(11.))
                .text_color(rgb(p.ink))
                .child(text.into()),
        )
}

pub(super) fn action_button(
    id: impl Into<gpui::ElementId>,
    label_text: impl Into<SharedString>,
    disabled: bool,
    icon: Option<&str>,
) -> gpui::Stateful<gpui::Div> {
    let p = palette();
    let fg = if disabled { p.disabled } else { p.ink };
    let mut btn = horizontal()
        .id(id)
        .flex_shrink_0()
        .px(spx(12.))
        .h(spx(30.))
        .rounded_md()
        .bg(rgb(p.card))
        .border_1()
        .border_color(rgb(p.edge_strong))
        .gap(spx(6.))
        .text_size(fpx(12.))
        .text_color(rgb(fg));
    if disabled {
        btn = btn.opacity(0.6);
    } else {
        btn = btn
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(p.surface_hover)));
    }
    if let Some(icon_id) = icon {
        btn = btn.child(glyph_colored(icon_id, 13. * ui_scale(), fg));
    }
    btn.child(label_text.into())
}

pub(super) fn toggle_switch(
    id: impl Into<gpui::ElementId>,
    enabled: bool,
) -> gpui::Stateful<gpui::Div> {
    let p = palette();
    horizontal()
        .id(id)
        .flex_shrink_0()
        .gap(spx(8.))
        .cursor_pointer()
        .child(
            div()
                .text_size(fpx(12.))
                .text_color(rgb(p.muted))
                .child(tr(if enabled { "on" } else { "off" })),
        )
        .child(
            horizontal()
                .w(spx(42.))
                .h(spx(22.))
                .px(spx(3.))
                .rounded_full()
                .bg(rgb(if enabled { p.blue } else { p.toggle_off }))
                .justify_start()
                .when(enabled, |d| d.justify_end())
                .child(div().size(spx(16.)).rounded_full().bg(rgb(p.on_accent))),
        )
}

fn settings_card(
    icon: &str,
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
        .child(glyph_colored(icon, 19. * ui_scale(), p.ink))
        .child(
            column()
                .flex_1()
                .min_w_0()
                .gap(spx(4.))
                .child(
                    div()
                        .text_size(fpx(13.))
                        .text_color(rgb(p.ink))
                        .child(title.into()),
                )
                .when_some(subtitle, |d, sub| {
                    d.child(
                        div()
                            .text_size(fpx(12.))
                            .text_color(rgb(p.muted))
                            .child(sub),
                    )
                }),
        )
        .child(right_el)
}

pub(super) fn dropdown_trigger(
    id: impl Into<gpui::ElementId>,
    text: impl Into<SharedString>,
    open: bool,
    min_width: f32,
    icon: &str,
    capture: Rc<Cell<Bounds<Pixels>>>,
) -> gpui::Stateful<gpui::Div> {
    let p = palette();
    horizontal()
        .id(id)
        .relative()
        .flex_shrink_0()
        .min_w(spx(min_width))
        .h(spx(32.))
        .px(spx(12.))
        .rounded_md()
        .border_1()
        .border_color(rgb(if open { p.blue } else { p.edge_strong }))
        .bg(rgb(p.input_bg))
        .cursor_pointer()
        .justify_between()
        .gap(spx(8.))
        .child(
            canvas(move |b, _, _| capture.set(b), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
        .child(
            div()
                .text_size(fpx(12.))
                .text_color(rgb(p.ink))
                .truncate()
                .child(text.into()),
        )
        .child(glyph_colored(icon, 12. * ui_scale(), p.muted))
}

pub(super) fn segmented_control<T: Copy + PartialEq + 'static>(
    id_prefix: &'static str,
    current: T,
    options: Vec<(T, Option<&'static str>, &'static str)>,
    cx: &mut Context<Monitor>,
    on_select: impl Fn(&mut Monitor, T, &mut Window, &mut Context<Monitor>) + 'static,
) -> gpui::Div {
    let p = palette();
    let on_select = Rc::new(on_select);
    let mut group = horizontal()
        .flex_shrink_0()
        .p(spx(3.))
        .gap(spx(2.))
        .rounded_lg()
        .bg(rgba(p.segmented_bg_rgba))
        .border_1()
        .border_color(rgb(p.edge));
    for (idx, (val, icon, label_key)) in options.into_iter().enumerate() {
        let active = current == val;
        let cb = on_select.clone();
        let fg = if active { p.ink } else { p.muted };
        let mut item = horizontal()
            .id((id_prefix, idx))
            .px(spx(10.))
            .h(spx(26.))
            .rounded_md()
            .gap(spx(6.))
            .cursor_pointer()
            .border_1();
        if active {
            item = item
                .bg(rgb(p.card))
                .border_color(rgb(p.edge_strong))
                .shadow_xs()
                .text_color(rgb(p.ink));
        } else {
            item = item
                .border_color(rgba(0x00000000))
                .text_color(rgb(p.muted))
                .hover(move |d| d.text_color(rgb(p.ink)));
        }
        if let Some(icon_id) = icon {
            item = item.child(glyph_colored(icon_id, 13. * ui_scale(), fg));
        }
        group = group.child(
            item.child(div().text_size(fpx(12.)).child(tr(label_key)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    let canceled = this.cancel_hotkey_recording_quiet();
                    let blurred = this.blur_settings_search();
                    cb(this, val, window, cx);
                    if canceled || blurred {
                        cx.notify();
                    }
                })),
        );
    }
    group
}

fn permission_card(
    icon: &str,
    title_key: &str,
    subtitle_key: &str,
    right_el: gpui::AnyElement,
    bottom_left: gpui::AnyElement,
    bottom_buttons: Vec<gpui::AnyElement>,
) -> gpui::Div {
    let p = palette();
    let top = horizontal()
        .p(spx(12.))
        .gap(spx(12.))
        .items_start()
        .child(
            div()
                .pt(spx(2.))
                .child(glyph_colored(icon, 19. * ui_scale(), p.ink)),
        )
        .child(
            column()
                .flex_1()
                .min_w_0()
                .gap(spx(4.))
                .child(
                    div()
                        .text_size(fpx(13.))
                        .text_color(rgb(p.ink))
                        .child(tr(title_key)),
                )
                .child(
                    div()
                        .text_size(fpx(12.))
                        .text_color(rgb(p.muted))
                        .child(tr(subtitle_key)),
                ),
        )
        .child(right_el);

    let mut bottom = horizontal()
        .px(spx(12.))
        .py(spx(10.))
        .border_t_1()
        .border_color(rgb(p.edge))
        .gap(spx(12.))
        .justify_between()
        .child(div().flex_1().min_w_0().child(bottom_left));

    if !bottom_buttons.is_empty() {
        bottom = bottom.child(
            horizontal()
                .flex_shrink_0()
                .flex_wrap()
                .gap(spx(8.))
                .children(bottom_buttons),
        );
    }

    column()
        .bg(rgb(p.panel))
        .border_1()
        .border_color(rgb(p.edge))
        .rounded_lg()
        .child(top)
        .child(bottom)
}

impl Monitor {
    fn resolved_dark_mode(&self, window: Option<&Window>) -> bool {
        match self.app_settings.theme {
            ThemeMode::System => window.map_or_else(theme::is_dark, |w| {
                matches!(
                    w.appearance(),
                    gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
                )
            }),
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
        }
    }

    pub(super) fn sync_theme_from_settings(&self, window: Option<&Window>) {
        theme::sync(
            self.resolved_dark_mode(window),
            self.app_settings.ui_scale,
            self.app_settings.font_size,
            self.app_settings.ui_font.as_deref(),
            self.app_settings.mono_font.as_deref(),
        );
    }

    pub(super) fn save_app_settings(&mut self, next: AppSettings) -> bool {
        match next.save() {
            Ok(()) => {
                self.app_settings = next;
                self.settings_ui.error = None;
                true
            }
            Err(_) => {
                self.settings_ui.error = Some("saveError");
                false
            }
        }
    }

    pub(super) fn commit_settings_number_input(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.settings_ui.number_edit.take() else {
            return;
        };
        let digits: String = edit.draft.chars().filter(|c| c.is_ascii_digit()).collect();
        if let Ok(parsed) = digits.parse::<u16>() {
            let mut next = self.app_settings.clone();
            let changed = match edit.kind {
                SettingsNumberKind::UiScale => {
                    let clamped =
                        parsed.clamp(AppSettings::UI_SCALE_MIN, AppSettings::UI_SCALE_MAX);
                    let diff = next.ui_scale != clamped;
                    next.ui_scale = clamped;
                    diff
                }
                SettingsNumberKind::FontSize => {
                    let clamped =
                        parsed.clamp(AppSettings::FONT_SIZE_MIN, AppSettings::FONT_SIZE_MAX);
                    let diff = next.font_size != clamped;
                    next.font_size = clamped;
                    diff
                }
            };
            if (changed || self.settings_ui.error == Some("saveError"))
                && self.save_app_settings(next)
            {
                self.sync_theme_from_settings(None);
            }
        }
        self.blur_search();
        cx.notify();
    }

    pub(super) fn cancel_settings_number_input(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.number_edit.take().is_some() {
            self.blur_search();
            cx.notify();
        }
    }

    fn blur_settings_search(&mut self) -> bool {
        if self.text_target() == Some(text_input::Target::SettingsSearch) {
            return self.blur_search();
        }
        false
    }

    fn close_settings_anchored_overlay(&mut self) -> bool {
        let Some(overlay) = self.settings_ui.overlay.take() else {
            return false;
        };
        if matches!(overlay, SettingsOverlay::FontPicker { .. }) {
            self.settings_ui.font_search.clear();
            self.settings_ui.font_search_focused = false;
            self.blur_search();
        }
        true
    }

    pub(super) fn close_settings_overlays(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.close_overlays() {
            self.global_hotkey.set_suspended(false);
            self.blur_search();
            cx.notify();
        }
    }

    pub(super) fn start_hotkey_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_ui.hotkey_busy {
            return;
        }
        self.commit_settings_number_input(cx);
        self.close_settings_anchored_overlay();
        self.blur_search();
        self.settings_ui.hotkey_error = None;
        self.settings_ui.hotkey_recording = Some(HotkeyRecordingState::default());
        self.global_hotkey.set_suspended(true);
        self.focus.clone().focus(window, cx);
        cx.notify();
    }

    pub(super) fn cancel_hotkey_recording_quiet(&mut self) -> bool {
        if self.settings_ui.hotkey_recording.take().is_some() {
            self.global_hotkey.set_suspended(false);
            true
        } else {
            false
        }
    }

    pub(super) fn cancel_hotkey_recording(&mut self, cx: &mut Context<Self>) {
        if self.cancel_hotkey_recording_quiet() {
            cx.notify();
        }
    }

    pub(super) fn clear_global_hotkey_recording(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.hotkey_busy {
            return;
        }
        self.settings_ui.hotkey_recording = None;
        self.global_hotkey.set_suspended(false);
        self.apply_global_hotkey_change(false, None, true, cx);
    }

    pub(super) fn commit_recorded_hotkey(
        &mut self,
        hotkey: crate::global_hotkey::GlobalHotkey,
        cx: &mut Context<Self>,
    ) {
        if self.settings_ui.hotkey_busy {
            return;
        }
        self.settings_ui.hotkey_recording = None;
        self.global_hotkey.set_suspended(false);
        self.apply_global_hotkey_change(true, Some(hotkey), false, cx);
    }

    pub(super) fn toggle_global_hotkey(&mut self, enable: bool, cx: &mut Context<Self>) {
        if self.settings_ui.hotkey_busy {
            return;
        }
        if self.settings_ui.hotkey_recording.take().is_some() {
            self.global_hotkey.set_suspended(false);
        }
        if enable {
            let hk = self
                .app_settings
                .parsed_global_hotkey()
                .unwrap_or_else(crate::global_hotkey::GlobalHotkey::default_toggle);
            self.apply_global_hotkey_change(true, Some(hk), false, cx);
        } else {
            self.apply_global_hotkey_change(
                false,
                self.app_settings.parsed_global_hotkey(),
                false,
                cx,
            );
        }
    }

    fn apply_global_hotkey_change(
        &mut self,
        enabled: bool,
        hotkey: Option<crate::global_hotkey::GlobalHotkey>,
        clear_hotkey_when_disabled: bool,
        cx: &mut Context<Self>,
    ) {
        if self.settings_ui.hotkey_busy {
            return;
        }
        self.settings_ui.hotkey_busy = true;
        self.settings_ui.hotkey_error = None;
        let manager = self.global_hotkey.clone();
        let mut saved_xfce = self.app_settings.saved_xfce_toggle_shortcut.clone();
        let register_arg = if enabled { hotkey.clone() } else { None };
        cx.notify();

        cx.spawn(async move |view, cx| {
            let (res, updated_xfce) = cx
                .background_executor()
                .spawn(async move {
                    let res = manager.apply(register_arg, &mut saved_xfce);
                    (res, saved_xfce)
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.settings_ui.hotkey_busy = false;
                if !this.settings_ui.is_recording_hotkey() {
                    this.global_hotkey.set_suspended(false);
                }
                let mut next = this.app_settings.clone();
                next.saved_xfce_toggle_shortcut = updated_xfce;
                match res {
                    Ok(()) => {
                        next.global_hotkey_enabled = enabled;
                        if enabled {
                            next.global_hotkey = hotkey.map(|h| h.to_canonical_string());
                        } else if clear_hotkey_when_disabled {
                            next.global_hotkey = None;
                        }
                        this.settings_ui.hotkey_error = None;
                        this.save_app_settings(next);
                    }
                    Err(err) => {
                        this.settings_ui.hotkey_error = Some(format_hotkey_error(&err));
                        if enabled {
                            next.global_hotkey_enabled = false;
                            if let Some(hk) = hotkey {
                                next.global_hotkey = Some(hk.to_canonical_string());
                            }
                            this.save_app_settings(next);
                        } else if next.saved_xfce_toggle_shortcut
                            != this.app_settings.saved_xfce_toggle_shortcut
                        {
                            this.save_app_settings(next);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn open_shortcuts_modal(&mut self, cx: &mut Context<Self>) {
        self.commit_settings_number_input(cx);
        self.blur_settings_search();
        self.close_settings_anchored_overlay();
        if self.settings_ui.hotkey_recording.take().is_some() {
            self.global_hotkey.set_suspended(false);
        }
        self.settings_ui.shortcuts_modal = Some(ShortcutsModalState::new());
        cx.notify();
    }

    pub(super) fn close_shortcuts_modal(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.shortcuts_modal.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn close_settings_font_picker(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.settings_ui.overlay,
            Some(SettingsOverlay::FontPicker { .. })
        ) {
            self.settings_ui.overlay = None;
        }
        self.settings_ui.font_search.clear();
        self.settings_ui.font_search_focused = false;
        self.blur_search();
        cx.notify();
    }

    pub(super) fn close_settings_hide_rules_modal(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.hide_rules_modal.take().is_some() {
            self.blur_search();
            cx.notify();
        }
    }

    pub(super) fn settings_add_hide_rule(&mut self, always_show: bool, cx: &mut Context<Self>) {
        let Some(modal) = &self.settings_ui.hide_rules_modal else {
            return;
        };
        let raw = if always_show {
            modal.show_draft.clone()
        } else {
            modal.hide_draft.clone()
        };
        let mut next = self.app_settings.clone();
        let changed = if always_show {
            next.hide_rules.add_always_show(&raw)
        } else {
            next.hide_rules.add_always_hide(&raw)
        };
        if changed {
            if self.save_app_settings(next) {
                if let Some(modal) = &mut self.settings_ui.hide_rules_modal {
                    if always_show {
                        modal.show_draft.clear();
                    } else {
                        modal.hide_draft.clear();
                    }
                }
                self.text_input = Default::default();
                self.reset_search_caret(cx);
            }
        } else if ProcessHideRules::normalize_pattern(&raw).is_some() {
            if let Some(modal) = &mut self.settings_ui.hide_rules_modal {
                if always_show {
                    modal.show_draft.clear();
                } else {
                    modal.hide_draft.clear();
                }
            }
            self.text_input = Default::default();
            self.reset_search_caret(cx);
        }
        cx.notify();
    }

    fn settings_remove_hide_rule(
        &mut self,
        always_show: bool,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        let mut next = self.app_settings.clone();
        let changed = if always_show {
            next.hide_rules.remove_always_show(index)
        } else {
            next.hide_rules.remove_always_hide(index)
        };
        if changed {
            self.save_app_settings(next);
            cx.notify();
        }
    }

    fn settings_clear_hide_rules(&mut self, cx: &mut Context<Self>) {
        if self.app_settings.hide_rules.always_show.is_empty()
            && self.app_settings.hide_rules.always_hide.is_empty()
        {
            return;
        }
        let mut next = self.app_settings.clone();
        next.hide_rules.clear();
        self.save_app_settings(next);
        cx.notify();
    }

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

    pub(super) fn start_privileged_install(&mut self, is_update: bool, cx: &mut Context<Self>) {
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

    pub(super) fn start_privileged_uninstall(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn toggle_kernel_sensors(&mut self, cx: &mut Context<Self>) {
        let mut next = self.app_settings.clone();
        next.kernel_sensors_enabled = !next.kernel_sensors_enabled;
        if self.save_app_settings(next) {
            crate::settings::sync_kernel_sensors_enabled(self.app_settings.kernel_sensors_enabled);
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
        } else {
            cx.notify();
        }
    }

    pub(super) fn start_memory_install(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn start_memory_uninstall(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn start_rapl_authorize(&mut self, cx: &mut Context<Self>) {
        if self.rapl_setup == crate::rapl::Setup::Enabling {
            return;
        }
        self.rapl_setup = crate::rapl::Setup::Enabling;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let success = cx
                .background_executor()
                .spawn(async { crate::rapl::authorize() })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.rapl_setup = if success {
                    crate::rapl::Setup::Hidden
                } else {
                    crate::rapl::Setup::Failed
                };
                if success {
                    crate::logging::info("rapl", "RAPL authorization succeeded");
                    this.show_toast(
                        crate::about::tr("guideSensorsRaplEnabledToast").to_owned(),
                        false,
                        cx,
                    );
                } else {
                    crate::logging::warn("rapl", "RAPL authorization failed");
                    this.show_toast(
                        crate::about::tr("guideSensorsRaplFailedToast").to_owned(),
                        true,
                        cx,
                    );
                }
                this.refresh_permissions_status(cx);
            });
        })
        .detach();
    }

    pub(super) fn start_shortcut_enable(&mut self, cx: &mut Context<Self>) {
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
                    this.save_app_settings(next);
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

    pub(super) fn start_shortcut_restore(&mut self, cx: &mut Context<Self>) {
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
                    this.save_app_settings(next);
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

    fn settings_number_input(
        &self,
        kind: SettingsNumberKind,
        value: u16,
        unit: &'static str,
        default_value: u16,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = palette();
        let active_edit = self
            .settings_ui
            .number_edit
            .as_ref()
            .filter(|e| e.kind == kind);
        let focused = self.search && active_edit.is_some();
        let caret = self.search_caret.is_visible() && focused;
        let target = match kind {
            SettingsNumberKind::UiScale => text_input::Target::SettingsUiScale,
            SettingsNumberKind::FontSize => text_input::Target::SettingsFontSize,
        };
        let input_id = match kind {
            SettingsNumberKind::UiScale => "settings-ui-scale-input",
            SettingsNumberKind::FontSize => "settings-font-size-input",
        };
        let reset_id = match kind {
            SettingsNumberKind::UiScale => "settings-ui-scale-reset",
            SettingsNumberKind::FontSize => "settings-font-size-reset",
        };

        let mut field = horizontal()
            .id(input_id)
            .relative()
            .w(spx(64.))
            .h(spx(30.))
            .flex_shrink_0()
            .px(spx(8.))
            .overflow_hidden()
            .rounded_md()
            .border_1()
            .border_color(rgb(if focused { p.blue } else { p.edge_strong }))
            .bg(rgb(p.input_bg))
            .text_size(fpx(12.))
            .cursor_text();

        if let Some(edit) = active_edit
            && focused
        {
            field = field
                .child(
                    horizontal()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .child(self.input_text(&edit.draft, caret)),
                )
                .child(self.text_input_surface(cx, target));
        } else {
            field = field.child(
                div()
                    .text_color(rgb(p.ink))
                    .truncate()
                    .child(value.to_string()),
            );
        }

        let initial_draft = value.to_string();
        field = field.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                this.cancel_hotkey_recording_quiet();
                let already_editing = this
                    .settings_ui
                    .number_edit
                    .as_ref()
                    .is_some_and(|e| e.kind == kind);
                if !already_editing {
                    this.commit_settings_number_input(cx);
                    this.settings_ui.number_edit = Some(SettingsNumberEdit {
                        kind,
                        draft: initial_draft.clone(),
                    });
                }
                this.settings_ui.overlay = None;
                this.focus_search(cx);
                this.focus.clone().focus(window, cx);
                cx.stop_propagation();
                cx.notify();
            }),
        );

        if focused {
            field = field.on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.commit_settings_number_input(cx);
            }));
        }

        let is_default = value == default_value && active_edit.is_none();
        horizontal()
            .flex_shrink_0()
            .gap(spx(8.))
            .child(field)
            .child(
                div()
                    .text_size(fpx(12.))
                    .text_color(rgb(p.muted))
                    .child(unit),
            )
            .child(
                action_button(reset_id, tr("restoreDefault"), is_default, None).when(
                    !is_default,
                    |d| {
                        d.on_click(cx.listener(move |this, _, window, cx| {
                            this.cancel_hotkey_recording_quiet();
                            this.settings_ui.overlay = None;
                            this.blur_settings_search();
                            if this
                                .settings_ui
                                .number_edit
                                .as_ref()
                                .is_some_and(|e| e.kind == kind)
                            {
                                this.settings_ui.number_edit = None;
                                this.blur_search();
                            }
                            let mut next = this.app_settings.clone();
                            match kind {
                                SettingsNumberKind::UiScale => next.ui_scale = default_value,
                                SettingsNumberKind::FontSize => next.font_size = default_value,
                            }
                            if (this.app_settings != next
                                || this.settings_ui.error == Some("saveError"))
                                && this.save_app_settings(next)
                            {
                                this.sync_theme_from_settings(Some(window));
                            }
                            cx.notify();
                        }))
                    },
                ),
            )
    }

    fn font_picker_controls(&self, kind: FontKind, cx: &mut Context<Self>) -> gpui::Div {
        let current = match kind {
            FontKind::Ui => self.app_settings.ui_font.as_deref(),
            FontKind::Mono => self.app_settings.mono_font.as_deref(),
        };
        let default_label = tr("defaultFontLabel").replace(
            "{name}",
            tr(match kind {
                FontKind::Ui => "systemDefaultFont",
                FontKind::Mono => "monospaceDefaultFont",
            }),
        );
        let display = current.map(str::to_owned).unwrap_or(default_label);
        let open = matches!(
            self.settings_ui.overlay,
            Some(SettingsOverlay::FontPicker { kind: k, .. }) if k == kind
        );
        let trigger_id = match kind {
            FontKind::Ui => "settings-ui-font-trigger",
            FontKind::Mono => "settings-mono-font-trigger",
        };
        let reset_id = match kind {
            FontKind::Ui => "settings-ui-font-reset",
            FontKind::Mono => "settings-mono-font-reset",
        };
        let trigger_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let capture = trigger_bounds.clone();

        let trigger = dropdown_trigger(trigger_id, display, open, 180., "chevron_right", capture)
            .max_w(spx(240.))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.cancel_hotkey_recording_quiet();
                this.commit_settings_number_input(cx);
                let was_open = matches!(
                    this.settings_ui.overlay,
                    Some(SettingsOverlay::FontPicker { kind: k, .. }) if k == kind
                );
                if was_open {
                    this.close_settings_font_picker(cx);
                    return;
                }
                this.blur_settings_search();
                if this.settings_ui.cached_fonts.is_none() {
                    let mut names: Vec<String> = cx
                        .text_system()
                        .all_font_names()
                        .into_iter()
                        .map(|n| n.trim().to_owned())
                        .filter(|n| !n.is_empty() && !n.chars().any(char::is_control))
                        .collect();
                    names.sort_by(|a, b| {
                        a.to_ascii_lowercase()
                            .cmp(&b.to_ascii_lowercase())
                            .then_with(|| a.cmp(b))
                    });
                    names.dedup();
                    this.settings_ui.cached_fonts = Some(names);
                }
                this.settings_ui.font_search.clear();
                this.settings_ui.font_search_focused = true;
                this.settings_ui
                    .font_scroll
                    .scroll_to_item(0, gpui::ScrollStrategy::Top);
                this.settings_ui.overlay = Some(SettingsOverlay::FontPicker {
                    kind,
                    bounds: trigger_bounds.get(),
                    viewport: window.viewport_size(),
                });
                this.focus_search(cx);
                this.focus.clone().focus(window, cx);
                cx.notify();
            }));

        let is_default = current.is_none();
        horizontal()
            .flex_shrink_0()
            .gap(spx(8.))
            .child(trigger)
            .child(
                action_button(reset_id, tr("restoreDefault"), is_default, None).when(
                    !is_default,
                    |d| {
                        d.on_click(cx.listener(move |this, _, window, cx| {
                            this.cancel_hotkey_recording_quiet();
                            this.commit_settings_number_input(cx);
                            this.blur_settings_search();
                            this.settings_ui.overlay = None;
                            let mut next = this.app_settings.clone();
                            match kind {
                                FontKind::Ui => next.ui_font = None,
                                FontKind::Mono => next.mono_font = None,
                            }
                            if (this.app_settings != next
                                || this.settings_ui.error == Some("saveError"))
                                && this.save_app_settings(next)
                            {
                                this.sync_theme_from_settings(Some(window));
                            }
                            cx.notify();
                        }))
                    },
                ),
            )
    }

    fn language_appearance_cards(
        &self,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let p = palette();
        let s = &self.app_settings;
        let mut cards = Vec::new();
        let section_match =
            !query.is_empty() && tr("languageAndAppearance").to_lowercase().contains(query);

        // 1. Interface language
        if section_match
            || matches_query(
                query,
                &[
                    tr("interfaceLanguage"),
                    tr("followSystem"),
                    s.language.native_label().unwrap_or(""),
                ],
            )
        {
            let lang_label = s
                .language
                .native_label()
                .map(str::to_owned)
                .unwrap_or_else(|| tr("followSystem").to_owned());
            let open = matches!(
                self.settings_ui.overlay,
                Some(SettingsOverlay::LanguageMenu { .. })
            );
            let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
            let capture = bounds.clone();
            let trigger = dropdown_trigger(
                "settings-language-trigger",
                lang_label,
                open,
                148.,
                "chevron_down",
                capture,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.cancel_hotkey_recording_quiet();
                this.commit_settings_number_input(cx);
                this.blur_settings_search();
                let was_open = matches!(
                    this.settings_ui.overlay,
                    Some(SettingsOverlay::LanguageMenu { .. })
                );
                this.settings_ui.overlay = if was_open {
                    None
                } else {
                    Some(SettingsOverlay::LanguageMenu {
                        bounds: bounds.get(),
                        viewport: window.viewport_size(),
                    })
                };
                cx.notify();
            }));
            cards.push(
                settings_card(
                    "globe",
                    tr("interfaceLanguage"),
                    None,
                    trigger.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 2. Theme
        if section_match
            || matches_query(
                query,
                &[
                    tr("theme"),
                    tr("themeSystem"),
                    tr("themeLight"),
                    tr("themeDark"),
                ],
            )
        {
            let control = segmented_control(
                "settings-theme",
                s.theme,
                vec![
                    (ThemeMode::System, None, "themeSystem"),
                    (ThemeMode::Light, None, "themeLight"),
                    (ThemeMode::Dark, None, "themeDark"),
                ],
                cx,
                |this, mode, window, cx| {
                    this.commit_settings_number_input(cx);
                    this.settings_ui.overlay = None;
                    if this.app_settings.theme != mode
                        || this.settings_ui.error == Some("saveError")
                    {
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
            cards.push(
                settings_card("contrast", tr("theme"), None, control.into_any_element())
                    .into_any_element(),
            );
        }

        // 3. Navigation bar position
        if section_match
            || matches_query(
                query,
                &[
                    tr("navPosition"),
                    tr("navPositionHelp"),
                    tr("navSide"),
                    tr("navTop"),
                ],
            )
        {
            let control = segmented_control(
                "settings-nav-pos",
                s.nav_position,
                vec![
                    (NavPosition::Side, Some("sidebar"), "navSide"),
                    (NavPosition::Top, Some("nav_top"), "navTop"),
                ],
                cx,
                |this, pos, _, cx| {
                    this.commit_settings_number_input(cx);
                    this.settings_ui.overlay = None;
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
            cards.push(
                settings_card(
                    "sidebar",
                    tr("navPosition"),
                    Some(tr("navPositionHelp").into()),
                    control.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 4. UI Scale
        if section_match
            || matches_query(
                query,
                &[tr("uiScale"), tr("uiScaleHelp"), tr("restoreDefault")],
            )
        {
            let right = self.settings_number_input(
                SettingsNumberKind::UiScale,
                s.ui_scale,
                "%",
                AppSettings::UI_SCALE_DEFAULT,
                cx,
            );
            cards.push(
                settings_card(
                    "zoom_in",
                    tr("uiScale"),
                    Some(tr("uiScaleHelp").into()),
                    right.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 5. Font Size
        if section_match
            || matches_query(
                query,
                &[tr("fontSize"), tr("fontSizeHelp"), tr("restoreDefault")],
            )
        {
            let right = self.settings_number_input(
                SettingsNumberKind::FontSize,
                s.font_size,
                "px",
                AppSettings::FONT_SIZE_DEFAULT,
                cx,
            );
            cards.push(
                settings_card(
                    "font_size",
                    tr("fontSize"),
                    Some(tr("fontSizeHelp").into()),
                    right.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 6. UI Font
        if section_match
            || matches_query(
                query,
                &[
                    tr("uiFont"),
                    tr("uiFontHelp"),
                    tr("systemDefaultFont"),
                    tr("restoreDefault"),
                ],
            )
        {
            let right = self.font_picker_controls(FontKind::Ui, cx);
            cards.push(
                settings_card(
                    "type_t",
                    tr("uiFont"),
                    Some(tr("uiFontHelp").into()),
                    right.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 7. Monospace Font
        if section_match
            || matches_query(
                query,
                &[
                    tr("monoFont"),
                    tr("monoFontHelp"),
                    tr("monospaceDefaultFont"),
                    tr("restoreDefault"),
                ],
            )
        {
            let right = self.font_picker_controls(FontKind::Mono, cx);
            cards.push(
                settings_card(
                    "code",
                    tr("monoFont"),
                    Some(tr("monoFontHelp").into()),
                    right.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 8. Process Overview Strip
        if section_match
            || matches_query(
                query,
                &[
                    tr("processOverviewStrip"),
                    tr("processOverviewStripHelp"),
                    tr("overviewAuto"),
                    tr("overviewAlways"),
                    tr("overviewHide"),
                ],
            )
        {
            let current_text = tr(match s.process_overview_strip {
                OverviewStripMode::Auto => "overviewAuto",
                OverviewStripMode::AlwaysShow => "overviewAlways",
                OverviewStripMode::Hide => "overviewHide",
            });
            let open = matches!(
                self.settings_ui.overlay,
                Some(SettingsOverlay::OverviewStripMenu { .. })
            );
            let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
            let capture = bounds.clone();
            let trigger = dropdown_trigger(
                "settings-overview-strip-trigger",
                current_text,
                open,
                140.,
                "chevron_down",
                capture,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.cancel_hotkey_recording_quiet();
                this.commit_settings_number_input(cx);
                this.blur_settings_search();
                let was_open = matches!(
                    this.settings_ui.overlay,
                    Some(SettingsOverlay::OverviewStripMenu { .. })
                );
                this.settings_ui.overlay = if was_open {
                    None
                } else {
                    Some(SettingsOverlay::OverviewStripMenu {
                        bounds: bounds.get(),
                        viewport: window.viewport_size(),
                    })
                };
                cx.notify();
            }));
            cards.push(
                settings_card(
                    "gauge",
                    tr("processOverviewStrip"),
                    Some(tr("processOverviewStripHelp").into()),
                    trigger.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 9. System Process Hide Rules
        if section_match
            || matches_query(
                query,
                &[tr("hideRules"), tr("hideRulesHelp"), tr("editHideRules")],
            )
        {
            let btn = action_button("settings-hide-rules-edit", tr("editHideRules"), false, None)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.cancel_hotkey_recording_quiet();
                    this.commit_settings_number_input(cx);
                    this.blur_settings_search();
                    this.settings_ui.overlay = None;
                    this.settings_ui.hide_rules_modal = Some(HideRulesModalState {
                        active_field: HideRuleField::Show,
                        show_draft: String::new(),
                        hide_draft: String::new(),
                    });
                    this.focus_search(cx);
                    this.focus.clone().focus(window, cx);
                    cx.notify();
                }));
            cards.push(
                settings_card(
                    "filter",
                    tr("hideRules"),
                    Some(tr("hideRulesHelp").into()),
                    btn.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 10. Group Processes by User
        if section_match
            || matches_query(
                query,
                &[
                    tr("groupByUser"),
                    tr("groupByUserHelp"),
                    tr("groupAuto"),
                    tr("groupAlways"),
                    tr("groupNever"),
                ],
            )
        {
            let current_text = tr(match s.group_by_user {
                GroupByUserMode::Auto => "groupAuto",
                GroupByUserMode::Always => "groupAlways",
                GroupByUserMode::Never => "groupNever",
            });
            let open = matches!(
                self.settings_ui.overlay,
                Some(SettingsOverlay::GroupByUserMenu { .. })
            );
            let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
            let capture = bounds.clone();
            let trigger = dropdown_trigger(
                "settings-group-by-user-trigger",
                current_text,
                open,
                140.,
                "chevron_down",
                capture,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.cancel_hotkey_recording_quiet();
                this.commit_settings_number_input(cx);
                this.blur_settings_search();
                let was_open = matches!(
                    this.settings_ui.overlay,
                    Some(SettingsOverlay::GroupByUserMenu { .. })
                );
                this.settings_ui.overlay = if was_open {
                    None
                } else {
                    Some(SettingsOverlay::GroupByUserMenu {
                        bounds: bounds.get(),
                        viewport: window.viewport_size(),
                    })
                };
                cx.notify();
            }));
            cards.push(
                settings_card(
                    "users",
                    tr("groupByUser"),
                    Some(tr("groupByUserHelp").into()),
                    trigger.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 11. Pause Sort on Hover
        if section_match
            || matches_query(query, &[tr("pauseSortOnHover"), tr("pauseSortOnHoverHelp")])
        {
            let switch = toggle_switch("settings-pause-sort-toggle", s.pause_sort_on_hover)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.cancel_hotkey_recording_quiet();
                    this.commit_settings_number_input(cx);
                    this.blur_settings_search();
                    this.settings_ui.overlay = None;
                    let mut next = this.app_settings.clone();
                    next.pause_sort_on_hover = !next.pause_sort_on_hover;
                    this.save_app_settings(next);
                    cx.notify();
                }));
            cards.push(
                settings_card(
                    "sort_pause",
                    tr("pauseSortOnHover"),
                    Some(tr("pauseSortOnHoverHelp").into()),
                    switch.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 12. Confirm End Process
        if section_match || matches_query(query, &[tr("confirmEndProcess")]) {
            let switch = toggle_switch("settings-confirm-end-toggle", s.confirm_end_process)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.cancel_hotkey_recording_quiet();
                    this.commit_settings_number_input(cx);
                    this.blur_settings_search();
                    this.settings_ui.overlay = None;
                    let mut next = this.app_settings.clone();
                    next.confirm_end_process = !next.confirm_end_process;
                    this.save_app_settings(next);
                    cx.notify();
                }));
            cards.push(
                settings_card(
                    "end_circle",
                    tr("confirmEndProcess"),
                    None,
                    switch.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 13. Resource Leak Alert
        if section_match
            || matches_query(
                query,
                &[tr("resourceLeakAlert"), tr("resourceLeakAlertHelp")],
            )
        {
            let switch = toggle_switch("settings-leak-alert-toggle", s.resource_leak_alert)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.cancel_hotkey_recording_quiet();
                    this.commit_settings_number_input(cx);
                    this.blur_settings_search();
                    this.settings_ui.overlay = None;
                    let mut next = this.app_settings.clone();
                    next.resource_leak_alert = !next.resource_leak_alert;
                    this.save_app_settings(next);
                    cx.notify();
                }));
            cards.push(
                settings_card(
                    "alert",
                    tr("resourceLeakAlert"),
                    Some(tr("resourceLeakAlertHelp").into()),
                    switch.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 14. Name Badges (collapsible)
        if section_match
            || matches_query(
                query,
                &[
                    tr("nameBadges"),
                    tr("nameBadgesHelp"),
                    tr("badgeElevated"),
                    tr("badgeElevatedHelp"),
                    tr("badgeSuspended"),
                    tr("badgeSuspendedHelp"),
                    tr("badgeSandbox"),
                    tr("badgeSandboxHelp"),
                    tr("badgeService"),
                    tr("badgeServiceHelp"),
                ],
            )
        {
            let expanded = self.settings_ui.badges_expanded;
            let enabled_count = s.name_badges.enabled_count();
            let summary = tr("badgesSummary")
                .replace("{enabled}", &enabled_count.to_string())
                .replace("{total}", &NameBadgesSettings::TOTAL.to_string());
            let toggle_btn_label =
                label(&self.common[if expanded { "collapse" } else { "expand" }]);
            let toggle_icon = if expanded {
                "chevron_up"
            } else {
                "chevron_down"
            };

            let header = horizontal()
                .p(spx(12.))
                .gap(spx(12.))
                .child(glyph_colored("tag", 19. * ui_scale(), p.ink))
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .gap(spx(4.))
                        .child(
                            div()
                                .text_size(fpx(13.))
                                .text_color(rgb(p.ink))
                                .child(tr("nameBadges")),
                        )
                        .child(
                            div()
                                .text_size(fpx(12.))
                                .text_color(rgb(p.muted))
                                .child(tr("nameBadgesHelp")),
                        ),
                )
                .child(
                    horizontal()
                        .flex_shrink_0()
                        .gap(spx(10.))
                        .child(
                            div()
                                .text_size(fpx(12.))
                                .text_color(rgb(p.muted))
                                .child(summary),
                        )
                        .child(
                            horizontal()
                                .id("settings-badges-expand")
                                .px(spx(10.))
                                .h(spx(30.))
                                .rounded_md()
                                .bg(rgb(p.card))
                                .border_1()
                                .border_color(rgb(p.edge_strong))
                                .gap(spx(6.))
                                .cursor_pointer()
                                .hover(move |d| d.bg(rgb(p.surface_hover)))
                                .text_size(fpx(12.))
                                .text_color(rgb(p.ink))
                                .child(toggle_btn_label)
                                .child(glyph_colored(toggle_icon, 12. * ui_scale(), p.muted))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.cancel_hotkey_recording_quiet();
                                    this.commit_settings_number_input(cx);
                                    this.blur_settings_search();
                                    this.settings_ui.overlay = None;
                                    this.settings_ui.badges_expanded =
                                        !this.settings_ui.badges_expanded;
                                    cx.notify();
                                })),
                        ),
                );

            let mut card = column()
                .bg(rgb(p.panel))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_lg()
                .child(header);

            if expanded {
                let badge_rows = [
                    (
                        0usize,
                        "badgeElevated",
                        "badgeElevatedHelp",
                        s.name_badges.elevated,
                    ),
                    (
                        1usize,
                        "badgeSuspended",
                        "badgeSuspendedHelp",
                        s.name_badges.suspended,
                    ),
                    (
                        2usize,
                        "badgeSandbox",
                        "badgeSandboxHelp",
                        s.name_badges.sandbox,
                    ),
                    (
                        3usize,
                        "badgeService",
                        "badgeServiceHelp",
                        s.name_badges.service,
                    ),
                ];
                let mut rows_col = column()
                    .border_t_1()
                    .border_color(rgb(p.edge))
                    .px(spx(12.))
                    .py(spx(8.))
                    .gap(spx(10.));
                for (idx, title_key, help_key, val) in badge_rows {
                    let row = horizontal()
                        .gap(spx(12.))
                        .pl(spx(31.))
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .gap(spx(2.))
                                .child(
                                    div()
                                        .text_size(fpx(12.5))
                                        .text_color(rgb(p.ink))
                                        .child(tr(title_key)),
                                )
                                .child(
                                    div()
                                        .text_size(fpx(11.5))
                                        .text_color(rgb(p.muted))
                                        .child(tr(help_key)),
                                ),
                        )
                        .child(toggle_switch(("settings-badge-toggle", idx), val).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.cancel_hotkey_recording_quiet();
                                this.commit_settings_number_input(cx);
                                this.blur_settings_search();
                                this.settings_ui.overlay = None;
                                let mut next = this.app_settings.clone();
                                match idx {
                                    0 => next.name_badges.elevated = !next.name_badges.elevated,
                                    1 => {
                                        next.name_badges.suspended = !next.name_badges.suspended;
                                    }
                                    2 => next.name_badges.sandbox = !next.name_badges.sandbox,
                                    _ => next.name_badges.service = !next.name_badges.service,
                                }
                                this.save_app_settings(next);
                                cx.notify();
                            }),
                        ));
                    rows_col = rows_col.child(row);
                }
                card = card.child(rows_col);
            }

            cards.push(card.into_any_element());
        }

        cards
    }

    fn startup_cards(&self, query: &str, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let p = palette();
        let mut cards = Vec::new();
        let section_match =
            !query.is_empty() && tr("startupAndBackground").to_lowercase().contains(query);

        if section_match
            || matches_query(
                query,
                &[
                    tr("launchAtLogin"),
                    tr("launchAtLoginHelp"),
                    tr("launchAtLoginTrayDisabled"),
                ],
            )
        {
            let autostart_enabled = self.settings_ui.autostart_enabled;
            let switch = toggle_switch("settings-autostart-toggle", autostart_enabled).on_click(
                cx.listener(|this, _, _, cx| {
                    this.cancel_hotkey_recording_quiet();
                    this.commit_settings_number_input(cx);
                    this.blur_settings_search();
                    this.settings_ui.overlay = None;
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
            );
            cards.push(
                settings_card(
                    "power",
                    tr("launchAtLogin"),
                    Some(tr("launchAtLoginHelp").into()),
                    switch.into_any_element(),
                )
                .into_any_element(),
            );
            if self.settings_ui.autostart_enabled && !self.component_settings.tray {
                cards.push(
                    div()
                        .text_size(fpx(12.))
                        .text_color(rgb(p.muted))
                        .child(tr("launchAtLoginTrayDisabled"))
                        .into_any_element(),
                );
            }
        }

        let current_page_label =
            label(&self.shell["page"][self.app_settings.default_page.shell_key()]);
        if section_match || matches_query(query, &[tr("defaultPage"), &current_page_label]) {
            let open = matches!(
                self.settings_ui.overlay,
                Some(SettingsOverlay::DefaultPageMenu { .. })
            );
            let trigger_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
            let capture = trigger_bounds.clone();
            let trigger = dropdown_trigger(
                "settings-default-page-trigger",
                current_page_label,
                open,
                120.,
                "chevron_down",
                capture,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.cancel_hotkey_recording_quiet();
                this.commit_settings_number_input(cx);
                this.blur_settings_search();
                let was_open = matches!(
                    this.settings_ui.overlay,
                    Some(SettingsOverlay::DefaultPageMenu { .. })
                );
                this.settings_ui.overlay = if was_open {
                    None
                } else {
                    Some(SettingsOverlay::DefaultPageMenu {
                        bounds: trigger_bounds.get(),
                        viewport: window.viewport_size(),
                    })
                };
                cx.notify();
            }));
            cards.push(
                settings_card(
                    "layout_list",
                    tr("defaultPage"),
                    None,
                    trigger.into_any_element(),
                )
                .into_any_element(),
            );
        }

        cards
    }

    fn privilege_status_card(&self) -> gpui::Div {
        let p = palette();
        let pill = if self.is_root {
            status_pill(p.green, tr("badgeRoot"))
        } else if let Some(snap) = &self.settings_ui.permissions {
            if !snap.privileged.peer_authorized_manage && !snap.privileged.pkexec_available {
                status_pill(p.amber, tr("badgePkexecMissing"))
            } else {
                status_pill(p.blue, tr("badgeStandard"))
            }
        } else {
            status_pill(p.muted, tr("statusChecking"))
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
                .text_size(fpx(12.))
                .text_color(rgb(p.muted))
                .child(detail)
                .into_any_element(),
            Vec::new(),
        )
    }

    fn privileged_service_card(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = palette();
        let busy_op = self.settings_ui.privileged_busy;
        let busy = busy_op.is_some();
        let loading = self.settings_ui.permissions_loading;

        let (pill, hint) = if let Some(snap) = &self.settings_ui.permissions {
            let svc = &snap.privileged;
            let ver = format_version_tag(svc.service_version.as_deref(), svc.app_version);
            match svc.state {
                ServiceState::Connected => (
                    status_pill(p.green, tr("serviceConnected").replace("{version}", &ver)),
                    tr("serviceHintConnected").to_owned(),
                ),
                ServiceState::ConnectedReadOnly => (
                    status_pill(p.amber, tr("serviceReadOnly").replace("{version}", &ver)),
                    tr("serviceHintReadOnly").to_owned(),
                ),
                ServiceState::NeedsUpdate => {
                    let hint = match svc.service_version.as_deref() {
                        Some(v) if v != svc.app_version => tr("serviceHintNeedsUpdate")
                            .replace("{service}", v)
                            .replace("{app}", svc.app_version),
                        _ => tr("serviceHintNeedsUpdateGeneric").to_owned(),
                    };
                    (
                        status_pill(p.amber, tr("serviceNeedsUpdate").replace("{version}", &ver)),
                        hint,
                    )
                }
                ServiceState::InstalledStopped => (
                    status_pill(p.amber, tr("serviceStopped")),
                    tr("serviceHintStopped").to_owned(),
                ),
                ServiceState::NotInstalled => (
                    status_pill(p.muted, tr("serviceNotInstalled")),
                    tr("serviceHintNotInstalled").to_owned(),
                ),
                ServiceState::Unavailable => (
                    status_pill(p.muted, tr("serviceUnavailable")),
                    tr("serviceHintUnavailable").to_owned(),
                ),
            }
        } else {
            (
                status_pill(p.muted, tr("statusChecking")),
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
                    this.cancel_hotkey_recording_quiet();
                    this.commit_settings_number_input(cx);
                    this.settings_ui.overlay = None;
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
                                this.cancel_hotkey_recording_quiet();
                                this.commit_settings_number_input(cx);
                                this.settings_ui.overlay = None;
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
                                this.cancel_hotkey_recording_quiet();
                                this.commit_settings_number_input(cx);
                                this.settings_ui.overlay = None;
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
                                this.cancel_hotkey_recording_quiet();
                                this.commit_settings_number_input(cx);
                                this.settings_ui.overlay = None;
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
                                this.cancel_hotkey_recording_quiet();
                                this.commit_settings_number_input(cx);
                                this.settings_ui.overlay = None;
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
                .text_size(fpx(12.))
                .text_color(rgb(p.muted))
                .child(hint)
                .into_any_element(),
            buttons,
        )
    }

    fn kernel_sensors_card(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = palette();
        let enabled = self.app_settings.kernel_sensors_enabled;
        let busy = self.settings_ui.memory_busy.is_some()
            || self.memory_setup == crate::memory_setup::Setup::Installing;
        let installing = self.settings_ui.memory_busy == Some(MemoryBusy::Install)
            || self.memory_setup == crate::memory_setup::Setup::Installing;
        let uninstalling = self.settings_ui.memory_busy == Some(MemoryBusy::Uninstall);

        let switch = toggle_switch("settings-kernel-sensors-toggle", enabled).on_click(
            cx.listener(|this, _, _, cx| {
                this.commit_settings_number_input(cx);
                this.blur_settings_search();
                this.settings_ui.overlay = None;
                this.toggle_kernel_sensors(cx);
            }),
        );

        let bottom_left = if !enabled {
            div()
                .text_size(fpx(12.))
                .text_color(rgb(p.muted))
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
                .gap(spx(2.))
                .child(
                    div()
                        .text_size(fpx(12.))
                        .text_color(rgb(p.muted))
                        .child(tr(mem_key)),
                )
                .child(
                    div()
                        .text_size(fpx(12.))
                        .text_color(rgb(p.muted))
                        .child(tr(rapl_key)),
                )
                .into_any_element()
        } else {
            div()
                .text_size(fpx(12.))
                .text_color(rgb(p.muted))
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
                                    this.cancel_hotkey_recording_quiet();
                                    this.commit_settings_number_input(cx);
                                    this.settings_ui.overlay = None;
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
                                    this.cancel_hotkey_recording_quiet();
                                    this.commit_settings_number_input(cx);
                                    this.settings_ui.overlay = None;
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
                                    this.cancel_hotkey_recording_quiet();
                                    this.commit_settings_number_input(cx);
                                    this.settings_ui.overlay = None;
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
                                    this.cancel_hotkey_recording_quiet();
                                    this.commit_settings_number_input(cx);
                                    this.settings_ui.overlay = None;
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
        let p = palette();
        let busy = self.settings_ui.shortcut_busy;

        let (pill, hint) = if let Some(snap) = &self.settings_ui.permissions {
            let desktop = snap.shortcut.desktop.display_name();
            match snap.shortcut.state {
                ShortcutState::Replaced => (
                    status_pill(p.green, tr("taskmgrReplaced")),
                    tr("taskmgrHintReplaced").replace("{desktop}", desktop),
                ),
                ShortcutState::Default => (
                    status_pill(p.muted, tr("taskmgrDefault")),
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
                    (status_pill(p.amber, tr("taskmgrUnsupported")), msg)
                }
            }
        } else {
            (
                status_pill(p.muted, tr("statusChecking")),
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
                                    this.cancel_hotkey_recording_quiet();
                                    this.commit_settings_number_input(cx);
                                    this.settings_ui.overlay = None;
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
                                    this.cancel_hotkey_recording_quiet();
                                    this.commit_settings_number_input(cx);
                                    this.settings_ui.overlay = None;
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
                        this.cancel_hotkey_recording_quiet();
                        this.commit_settings_number_input(cx);
                        this.settings_ui.overlay = None;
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
                .text_size(fpx(12.))
                .text_color(rgb(p.muted))
                .child(hint)
                .into_any_element(),
            buttons,
        )
    }

    fn shortcuts_cards(&self, query: &str, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let p = palette();
        let scale = ui_scale();
        let mut cards = Vec::new();
        let section_match = !query.is_empty() && tr("shortcuts").to_lowercase().contains(query);
        let current_hk = self.app_settings.parsed_global_hotkey();
        let current_hk_text = current_hk
            .as_ref()
            .map(crate::global_hotkey::GlobalHotkey::to_canonical_string)
            .unwrap_or_else(|| "Ctrl+Alt+Esc".to_owned());

        if section_match
            || matches_query(
                query,
                &[
                    tr("showOrHideArgus"),
                    &current_hk_text,
                    "Ctrl+Alt+Esc",
                    "hotkey",
                    "global",
                ],
            )
        {
            let enabled = self.app_settings.global_hotkey_enabled;
            let busy = self.settings_ui.hotkey_busy;
            let recording = self.settings_ui.is_recording_hotkey();

            let keycaps_el = if let Some(hk) = &current_hk {
                keycap_combo(&hk.display_tokens(), false, !enabled)
            } else {
                horizontal().child(keycap_badge(tr("shortcutNotSet"), true))
            };

            let change_btn = action_button(
                "settings-hotkey-change",
                tr("change"),
                busy || recording,
                None,
            )
            .when(!(busy || recording), |d| {
                d.on_click(cx.listener(|this, _, window, cx| {
                    this.start_hotkey_recording(window, cx);
                }))
            });

            let mut toggle = toggle_switch("settings-hotkey-toggle", enabled);
            if busy {
                toggle = toggle.opacity(0.6);
            } else {
                toggle = toggle.on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_global_hotkey(!enabled, cx);
                }));
            }

            let top_row = horizontal()
                .gap(spx(12.))
                .items_center()
                .child(glyph_colored("keyboard", 19. * scale, p.ink))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(fpx(13.))
                        .text_color(rgb(p.ink))
                        .child(tr("showOrHideArgus")),
                )
                .child(
                    horizontal()
                        .flex_shrink_0()
                        .gap(spx(8.))
                        .items_center()
                        .child(keycaps_el)
                        .child(change_btn)
                        .child(toggle),
                );

            let mut card = column()
                .bg(rgb(p.panel))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_lg()
                .p(spx(12.))
                .gap(spx(10.))
                .child(top_row);

            if let Some(rec) = &self.settings_ui.hotkey_recording {
                let mut held_tokens = Vec::new();
                if self.held_modifiers.control {
                    held_tokens.push("Ctrl".to_owned());
                }
                if self.held_modifiers.alt {
                    held_tokens.push("Alt".to_owned());
                }
                if self.held_modifiers.shift {
                    held_tokens.push("Shift".to_owned());
                }
                if self.held_modifiers.platform {
                    held_tokens.push("Super".to_owned());
                }

                let mut pill = horizontal()
                    .self_start()
                    .px(spx(12.))
                    .py(spx(6.))
                    .rounded_md()
                    .border_1()
                    .border_dashed()
                    .border_color(rgb(if rec.invalid { p.red_edge } else { p.blue }))
                    .bg(rgb(p.card))
                    .gap(spx(6.))
                    .items_center();

                if let Some(pending) = &rec.pending {
                    pill = pill.child(keycap_combo(&pending.display_tokens(), true, false));
                } else if !held_tokens.is_empty() {
                    pill = pill
                        .child(keycap_combo(&held_tokens, true, false))
                        .child(
                            div()
                                .text_size(fpx(11.))
                                .text_color(rgb(p.muted))
                                .child("+"),
                        )
                        .child(
                            div()
                                .text_size(fpx(12.))
                                .text_color(rgb(p.muted))
                                .child("..."),
                        );
                } else {
                    pill = pill.child(
                        div()
                            .text_size(fpx(12.))
                            .text_color(rgb(p.muted))
                            .child(tr("shortcutRecordingPlaceholder")),
                    );
                }

                let cancel_btn = action_button("settings-hotkey-cancel", tr("cancel"), false, None)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.cancel_hotkey_recording(cx);
                    }));

                card = card.child(
                    horizontal()
                        .pt(spx(10.))
                        .pl(spx(31.))
                        .border_t_1()
                        .border_color(rgb(p.edge))
                        .justify_between()
                        .items_center()
                        .gap(spx(12.))
                        .child(
                            column().flex_1().min_w_0().gap(spx(6.)).child(pill).child(
                                div()
                                    .text_size(fpx(12.))
                                    .text_color(rgb(if rec.invalid { p.red } else { p.muted }))
                                    .child(tr(if rec.invalid {
                                        "shortcutInvalid"
                                    } else {
                                        "shortcutRecordingHint"
                                    })),
                            ),
                        )
                        .child(cancel_btn),
                );
            }

            if let Some(err) = &self.settings_ui.hotkey_error {
                card = card.child(
                    div()
                        .pt(spx(8.))
                        .pl(spx(31.))
                        .border_t_1()
                        .border_color(rgb(p.edge))
                        .child(settings_notice_banner(err.clone(), true)),
                );
            }

            cards.push(card.into_any_element());
        }

        if section_match
            || matches_query(
                query,
                &[
                    tr("shortcutReference"),
                    tr("viewShortcuts"),
                    tr("shortcutsModalSubtitle"),
                    "Ctrl+F",
                    "Ctrl+N",
                    "Alt+E",
                ],
            )
        {
            let btn = action_button("settings-shortcuts-open", tr("viewShortcuts"), false, None)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_shortcuts_modal(cx);
                }));
            cards.push(
                settings_card(
                    "keyboard",
                    tr("shortcutReference"),
                    None,
                    btn.into_any_element(),
                )
                .into_any_element(),
            );
        }

        cards
    }

    fn permission_cards(&self, query: &str, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let mut cards = Vec::new();
        let section_match = !query.is_empty() && tr("permissions").to_lowercase().contains(query);

        if section_match
            || matches_query(
                query,
                &[
                    tr("privilegeStatus"),
                    tr("privilegeStatusHelp"),
                    "pkexec",
                    "root",
                ],
            )
        {
            cards.push(self.privilege_status_card().into_any_element());
        }
        if section_match
            || matches_query(
                query,
                &[tr("privilegedService"), tr("privilegedServiceHelp")],
            )
        {
            cards.push(self.privileged_service_card(cx).into_any_element());
        }
        if section_match
            || matches_query(
                query,
                &[
                    tr("kernelSensors"),
                    tr("kernelSensorsHelp"),
                    "RAPL",
                    "argus_memory",
                ],
            )
        {
            cards.push(self.kernel_sensors_card(cx).into_any_element());
        }
        if section_match
            || matches_query(
                query,
                &[
                    tr("replaceTaskManager"),
                    tr("replaceTaskManagerHelp"),
                    "Ctrl+Shift+Esc",
                ],
            )
        {
            cards.push(self.taskmgr_shortcut_card(cx).into_any_element());
        }

        cards
    }

    pub(super) fn settings_page(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = palette();
        let scale = ui_scale();
        let search_focused = self.text_target() == Some(text_input::Target::SettingsSearch);
        let search_caret = self.search_caret.is_visible() && search_focused;
        let query_trimmed = self.settings_ui.search_query.trim();
        let query = query_trimmed.to_lowercase();

        let search_box =
            horizontal()
                .id("settings-search")
                .relative()
                .h(spx(34.))
                .px(spx(8.))
                .gap(spx(6.))
                .rounded_md()
                .border_1()
                .border_color(rgb(if search_focused { p.blue } else { p.edge }))
                .bg(rgb(p.input_bg))
                .cursor_text()
                .child(glyph_colored("search", 15. * scale, p.muted))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_size(fpx(12.5))
                        .child(
                            horizontal()
                                .min_w_0()
                                .overflow_hidden()
                                .when(
                                    !self.settings_ui.search_query.is_empty() || search_focused,
                                    |d| {
                                        d.child(self.input_text(
                                            &self.settings_ui.search_query,
                                            search_caret,
                                        ))
                                    },
                                )
                                .when(self.settings_ui.search_query.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_color(rgb(p.placeholder))
                                            .truncate()
                                            .child(tr("searchPlaceholder")),
                                    )
                                }),
                        )
                        .when(search_focused, |d| {
                            d.child(self.text_input_surface(cx, text_input::Target::SettingsSearch))
                        }),
                )
                .when(!self.settings_ui.search_query.is_empty(), |d| {
                    d.child(
                        div()
                            .id("settings-search-clear")
                            .flex_shrink_0()
                            .cursor_pointer()
                            .p(spx(2.))
                            .rounded_sm()
                            .hover(move |h| h.bg(rgb(p.surface_hover)))
                            .child(glyph_colored("dismiss", 12. * scale, p.muted))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel_hotkey_recording_quiet();
                                this.settings_ui.search_query.clear();
                                this.text_input = Default::default();
                                this.reset_search_caret(cx);
                                cx.notify();
                            })),
                    )
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.cancel_hotkey_recording_quiet();
                        this.commit_settings_number_input(cx);
                        this.settings_ui.overlay = None;
                        this.settings_ui.rule_input_focused = false;
                        this.focus_search(cx);
                        this.focus.clone().focus(window, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    if this.blur_settings_search() {
                        cx.notify();
                    }
                }));

        let sidebar_items = [
            (0usize, "globe", tr("languageAndAppearance")),
            (1usize, "power", tr("startupAndBackground")),
            (2usize, "keyboard", tr("shortcuts")),
            (3usize, "shield", tr("permissions")),
            (4usize, "history_clock", tr("dataAndHistory")),
            (5usize, "bolt", tr("rules")),
            (6usize, "download", tr("updates")),
            (7usize, "archive_box", tr("importAndExport")),
        ];
        let mut sidebar = column()
            .w(spx(208.))
            .flex_shrink_0()
            .gap(spx(8.))
            .child(search_box);
        for (i, icon, text) in sidebar_items {
            let active = self.settings_ui.section == i;
            sidebar = sidebar.child(
                horizontal()
                    .id(("settings-section", i))
                    .gap(spx(8.))
                    .p(spx(8.))
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if active { p.edge } else { p.panel }))
                    .cursor_pointer()
                    .bg(rgb(if active { p.card } else { p.panel }))
                    .when(!active, |d| d.hover(move |h| h.bg(rgb(p.surface_hover))))
                    .child(
                        div()
                            .w(spx(3.))
                            .h(spx(16.))
                            .rounded_full()
                            .bg(rgb(if active { p.blue } else { p.panel })),
                    )
                    .child(glyph_colored(
                        icon,
                        16. * scale,
                        if active { p.ink } else { p.muted },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(fpx(13.))
                            .text_color(rgb(if active { p.ink } else { p.muted }))
                            .child(text),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.commit_settings_number_input(cx);
                        this.close_settings_anchored_overlay();
                        this.cancel_hotkey_recording(cx);
                        this.settings_ui.rule_input_focused = false;
                        this.blur_search();
                        let was_filtered = !this.settings_ui.search_query.is_empty();
                        this.settings_ui.search_query.clear();
                        this.settings_ui.section = i;
                        if was_filtered {
                            this.settings_ui.pending_scroll_section = Some(i);
                            let view = cx.entity().downgrade();
                            window.on_next_frame(move |_window, cx| {
                                if let Some(view) = view.upgrade() {
                                    view.update(cx, |this, cx| {
                                        if let Some(target) =
                                            this.settings_ui.pending_scroll_section.take()
                                            && this.settings_ui.search_query.is_empty()
                                            && this.settings_ui.section == target
                                        {
                                            this.settings_ui.scroll.scroll_to_top_of_item(target);
                                            cx.notify();
                                        }
                                    });
                                }
                            });
                        } else {
                            this.settings_ui.pending_scroll_section = None;
                            this.settings_ui.scroll.scroll_to_top_of_item(i);
                        }
                        if i == 3
                            && this.settings_ui.permissions.is_none()
                            && !this.settings_ui.permissions_loading
                        {
                            this.refresh_permissions_status(cx);
                        }
                        if i == 4 && !this.settings_ui.history_stats_loading {
                            this.refresh_history_storage_stats(cx);
                        }
                        cx.notify();
                    })),
            );
        }

        let lang_cards = self.language_appearance_cards(&query, cx);
        let startup_cards = self.startup_cards(&query, cx);
        let shortcut_cards = self.shortcuts_cards(&query, cx);
        let perm_cards = self.permission_cards(&query, cx);
        let data_history_cards = self.data_history_cards(&query, cx);
        let rules_cards = self.rules_cards(&query, cx);
        let update_cards = self.update_cards(&query, cx);
        let import_export_cards = self.import_export_cards(&query, cx);

        let build_section = |title: &'static str, cards: Vec<gpui::AnyElement>| -> gpui::Div {
            column()
                .gap(spx(8.))
                .child(
                    div()
                        .text_size(fpx(17.))
                        .text_color(rgb(p.ink))
                        .child(tr(title)),
                )
                .children(cards)
        };

        let mut scroll_col = column()
            .id("settings-scroll")
            .track_scroll(&self.settings_ui.scroll)
            .overflow_y_scroll()
            .on_scroll(cx.listener(|this, _, _, cx| {
                // Only dismiss anchored popups/font picker on scroll; keep centered modal open.
                if this.close_settings_anchored_overlay() {
                    cx.notify();
                }
            }))
            .w_full()
            .flex_1()
            .min_h_0()
            .gap(spx(16.));

        if query.is_empty() {
            scroll_col = scroll_col
                .child(build_section("languageAndAppearance", lang_cards))
                .child(build_section("startupAndBackground", startup_cards))
                .child(build_section("shortcuts", shortcut_cards))
                .child(build_section("permissions", perm_cards))
                .child(build_section("dataAndHistory", data_history_cards))
                .child(build_section("rules", rules_cards))
                .child(build_section("updates", update_cards))
                .child(build_section("importAndExport", import_export_cards));
        } else if lang_cards.is_empty()
            && startup_cards.is_empty()
            && shortcut_cards.is_empty()
            && perm_cards.is_empty()
            && data_history_cards.is_empty()
            && rules_cards.is_empty()
            && update_cards.is_empty()
            && import_export_cards.is_empty()
        {
            scroll_col = scroll_col.child(
                div()
                    .p(spx(24.))
                    .rounded_lg()
                    .bg(rgb(p.panel))
                    .border_1()
                    .border_color(rgb(p.edge))
                    .text_size(fpx(13.))
                    .text_color(rgb(p.muted))
                    .child(tr("searchNoMatch").replace("{query}", query_trimmed)),
            );
        } else {
            if !lang_cards.is_empty() {
                scroll_col = scroll_col.child(build_section("languageAndAppearance", lang_cards));
            }
            if !startup_cards.is_empty() {
                scroll_col = scroll_col.child(build_section("startupAndBackground", startup_cards));
            }
            if !shortcut_cards.is_empty() {
                scroll_col = scroll_col.child(build_section("shortcuts", shortcut_cards));
            }
            if !perm_cards.is_empty() {
                scroll_col = scroll_col.child(build_section("permissions", perm_cards));
            }
            if !data_history_cards.is_empty() {
                scroll_col = scroll_col.child(build_section("dataAndHistory", data_history_cards));
            }
            if !rules_cards.is_empty() {
                scroll_col = scroll_col.child(build_section("rules", rules_cards));
            }
            if !update_cards.is_empty() {
                scroll_col = scroll_col.child(build_section("updates", update_cards));
            }
            if !import_export_cards.is_empty() {
                scroll_col =
                    scroll_col.child(build_section("importAndExport", import_export_cards));
            }
        }

        horizontal()
            .items_start()
            .flex_1()
            .min_h_0()
            .gap(spx(16.))
            .py(spx(12.))
            .justify_center()
            .child(sidebar)
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .max_w(spx(850.))
                    .h_full()
                    .min_h_0()
                    .gap(spx(8.))
                    .when_some(self.settings_ui.error, |d, key| {
                        d.child(settings_notice_banner(tr(key), true))
                    })
                    .child(scroll_col),
            )
    }

    pub(super) fn settings_overlays(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let mut out = Vec::new();
        if let Some(overlay) = self.settings_ui.overlay.clone() {
            let saved_viewport = overlay.viewport();
            let viewport = window.viewport_size();
            if viewport != saved_viewport {
                let view = cx.entity().downgrade();
                cx.defer(move |cx| {
                    if let Some(view) = view.upgrade() {
                        view.update(cx, |this, cx| {
                            if this.close_settings_anchored_overlay() {
                                cx.notify();
                            }
                        });
                    }
                });
            } else {
                match overlay {
                    SettingsOverlay::LanguageMenu { bounds, .. } => {
                        let current = self.app_settings.language;
                        let items = Language::ALL
                            .into_iter()
                            .map(|lang| {
                                let label_text: SharedString = lang
                                    .native_label()
                                    .map(SharedString::from)
                                    .unwrap_or_else(|| tr("followSystem").into());
                                (lang, label_text, current == lang)
                            })
                            .collect();
                        out.push(self.settings_dropdown_menu(
                            "settings-language-menu",
                            bounds,
                            viewport,
                            160.,
                            Some(320.),
                            items,
                            cx,
                            |this, lang, _, cx| {
                                this.settings_ui.overlay = None;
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
                        ));
                    }
                    SettingsOverlay::OverviewStripMenu { bounds, .. } => {
                        let current = self.app_settings.process_overview_strip;
                        let items = [
                            (OverviewStripMode::Auto, "overviewAuto"),
                            (OverviewStripMode::AlwaysShow, "overviewAlways"),
                            (OverviewStripMode::Hide, "overviewHide"),
                        ]
                        .into_iter()
                        .map(|(val, key)| (val, SharedString::from(tr(key)), current == val))
                        .collect();
                        out.push(self.settings_dropdown_menu(
                            "settings-overview-strip-menu",
                            bounds,
                            viewport,
                            140.,
                            None,
                            items,
                            cx,
                            |this, mode, _, cx| {
                                this.settings_ui.overlay = None;
                                if this.app_settings.process_overview_strip != mode
                                    || this.settings_ui.error == Some("saveError")
                                {
                                    let mut next = this.app_settings.clone();
                                    next.process_overview_strip = mode;
                                    this.save_app_settings(next);
                                }
                                cx.notify();
                            },
                        ));
                    }
                    SettingsOverlay::GroupByUserMenu { bounds, .. } => {
                        let current = self.app_settings.group_by_user;
                        let items = [
                            (GroupByUserMode::Auto, "groupAuto"),
                            (GroupByUserMode::Always, "groupAlways"),
                            (GroupByUserMode::Never, "groupNever"),
                        ]
                        .into_iter()
                        .map(|(val, key)| (val, SharedString::from(tr(key)), current == val))
                        .collect();
                        out.push(self.settings_dropdown_menu(
                            "settings-group-by-user-menu",
                            bounds,
                            viewport,
                            140.,
                            None,
                            items,
                            cx,
                            |this, mode, _, cx| {
                                this.settings_ui.overlay = None;
                                if this.app_settings.group_by_user != mode
                                    || this.settings_ui.error == Some("saveError")
                                {
                                    let mut next = this.app_settings.clone();
                                    next.group_by_user = mode;
                                    this.save_app_settings(next);
                                }
                                cx.notify();
                            },
                        ));
                    }
                    SettingsOverlay::DefaultPageMenu { bounds, .. } => {
                        let current = self.app_settings.default_page;
                        let items = DefaultPage::ALL
                            .into_iter()
                            .map(|page| {
                                let text: SharedString =
                                    label(&self.shell["page"][page.shell_key()]).into();
                                (page, text, current == page)
                            })
                            .collect();
                        out.push(self.settings_dropdown_menu(
                            "settings-default-page-menu",
                            bounds,
                            viewport,
                            120.,
                            None,
                            items,
                            cx,
                            |this, page, _, cx| {
                                this.settings_ui.overlay = None;
                                if this.app_settings.default_page != page
                                    || this.settings_ui.error == Some("saveError")
                                {
                                    let mut next = this.app_settings.clone();
                                    next.default_page = page;
                                    this.save_app_settings(next);
                                }
                                cx.notify();
                            },
                        ));
                    }
                    SettingsOverlay::FontPicker { kind, bounds, .. } => {
                        out.push(self.font_picker_overlay(kind, bounds, viewport, cx));
                    }
                    other => {
                        if let Some(el) = self
                            .data_history_overlay(&other, viewport, cx)
                            .or_else(|| self.rules_update_overlay(&other, viewport, cx))
                        {
                            out.push(el);
                        }
                    }
                }
            }
        }
        if let Some(modal) = self.settings_ui.hide_rules_modal.clone() {
            out.push(self.hide_rules_modal_overlay(modal, cx));
        }
        if let Some(modal) = self.settings_ui.shortcuts_modal.clone() {
            out.push(self.shortcuts_modal_overlay(modal, window, cx));
        }
        if self.settings_ui.clear_history_modal {
            out.push(self.clear_history_modal_overlay(cx));
        }
        if let Some(modal) = self.settings_ui.release_notes_modal.clone() {
            out.push(self.release_notes_modal_overlay(modal, window, cx));
        }
        if let Some(modal) = self.settings_ui.import_confirm_modal.clone() {
            out.push(self.import_confirm_modal_overlay(modal, cx));
        }
        out
    }

    fn shortcuts_modal_overlay(
        &self,
        modal: ShortcutsModalState,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = palette();
        let scale = ui_scale();
        let viewport = window.viewport_size();
        let max_h = (f32::from(viewport.height) - 48. * scale).max(200.);
        let modal_h = max_h.min(660. * scale);

        let featured_card = |icon: &'static str,
                             title_key: &'static str,
                             tokens: &[&str],
                             desc_key: &'static str| {
            column()
                .flex_1()
                .min_w_0()
                .bg(rgb(p.panel))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_lg()
                .p(spx(14.))
                .gap(spx(10.))
                .child(
                    horizontal()
                        .gap(spx(8.))
                        .items_center()
                        .child(glyph_colored(icon, 16. * scale, p.blue))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(fpx(13.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(p.ink))
                                .child(tr(title_key)),
                        ),
                )
                .child(keycap_combo_strs(tokens, true, false))
                .child(
                    div()
                        .text_size(fpx(12.))
                        .text_color(rgb(p.muted))
                        .child(tr(desc_key)),
                )
        };

        let global_card = {
            let enabled = self.app_settings.global_hotkey_enabled;
            let parsed = self.app_settings.parsed_global_hotkey();
            let (caps_el, desc_key) = if enabled && let Some(hk) = &parsed {
                (
                    keycap_combo(&hk.display_tokens(), true, false),
                    "shortcutGlobalDesc",
                )
            } else {
                (
                    horizontal().child(keycap_badge(tr("shortcutDisabled"), true)),
                    "shortcutGlobalDisabledDesc",
                )
            };
            column()
                .bg(rgb(p.panel))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_lg()
                .p(spx(14.))
                .gap(spx(10.))
                .child(
                    horizontal()
                        .justify_between()
                        .items_center()
                        .gap(spx(8.))
                        .child(
                            horizontal()
                                .gap(spx(8.))
                                .items_center()
                                .child(glyph_colored("keyboard", 16. * scale, p.blue))
                                .child(
                                    div()
                                        .text_size(fpx(13.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(p.ink))
                                        .child(tr("showOrHideArgus")),
                                ),
                        )
                        .child(
                            div()
                                .px(spx(8.))
                                .py(spx(2.))
                                .rounded_full()
                                .bg(rgb(p.card))
                                .border_1()
                                .border_color(rgb(p.edge))
                                .text_size(fpx(11.5))
                                .text_color(rgb(p.muted))
                                .child(tr("shortcutGlobalBadge")),
                        ),
                )
                .child(caps_el)
                .child(
                    div()
                        .text_size(fpx(12.))
                        .text_color(rgb(p.muted))
                        .child(tr(desc_key)),
                )
        };

        let page_cell = |key: &str, icon: &'static str, num: &'static str| {
            horizontal()
                .flex_1()
                .min_w_0()
                .px(spx(8.))
                .py(spx(6.))
                .rounded_md()
                .bg(rgb(p.card))
                .border_1()
                .border_color(rgb(p.edge))
                .justify_between()
                .items_center()
                .gap(spx(6.))
                .child(
                    horizontal()
                        .flex_1()
                        .min_w_0()
                        .gap(spx(6.))
                        .items_center()
                        .child(glyph_colored(icon, 14. * scale, p.muted))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(fpx(12.))
                                .text_color(rgb(p.ink))
                                .child(label(&self.shell["page"][key])),
                        ),
                )
                .child(keycap_combo_strs(&["Ctrl", num], true, false))
        };

        let switch_pages_card = column()
            .bg(rgb(p.panel))
            .border_1()
            .border_color(rgb(p.edge))
            .rounded_lg()
            .p(spx(14.))
            .gap(spx(10.))
            .child(
                horizontal()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(fpx(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.ink))
                            .child(tr("shortcutSwitchPages")),
                    )
                    .child(keycap_combo_strs(&["Ctrl", "1–9"], true, false)),
            )
            .child(
                horizontal()
                    .gap(spx(8.))
                    .child(page_cell("processes", "apps", "1"))
                    .child(page_cell("performance", "pulse", "2"))
                    .child(page_cell("services", "services_nav", "3")),
            )
            .child(
                horizontal()
                    .gap(spx(8.))
                    .child(page_cell("startup", "power", "4"))
                    .child(page_cell("network", "globe", "5"))
                    .child(page_cell("history", "history_clock", "6")),
            )
            .child(
                horizontal()
                    .gap(spx(8.))
                    .child(page_cell("components", "components_nav", "7"))
                    .child(page_cell("settings", "settings_nav", "8"))
                    .child(page_cell("about", "about_nav", "9")),
            )
            .child(
                horizontal()
                    .pt(spx(4.))
                    .gap(spx(8.))
                    .items_center()
                    .flex_wrap()
                    .child(keycap_combo_strs(&["Ctrl", "Tab"], true, false))
                    .child(
                        div()
                            .text_size(fpx(11.5))
                            .text_color(rgb(p.muted))
                            .child("/"),
                    )
                    .child(keycap_combo_strs(&["Ctrl", "Shift", "Tab"], true, false))
                    .child(
                        div()
                            .text_size(fpx(12.))
                            .text_color(rgb(p.muted))
                            .child(tr("shortcutNextPrevPage")),
                    ),
            );

        let slash_pair = |a: &'static str, b: &'static str| -> gpui::Div {
            horizontal()
                .flex_shrink_0()
                .gap(spx(4.))
                .items_center()
                .child(keycap_badge(a, false))
                .child(
                    div()
                        .text_size(fpx(11.))
                        .text_color(rgb(p.muted))
                        .child("/"),
                )
                .child(keycap_badge(b, false))
        };

        let shortcut_row = |desc_key: &'static str, keys_el: gpui::Div| -> gpui::Div {
            horizontal()
                .justify_between()
                .items_center()
                .gap(spx(12.))
                .py(spx(4.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(fpx(12.5))
                        .text_color(rgb(p.ink))
                        .child(tr(desc_key)),
                )
                .child(keys_el)
        };

        let build_accordion = |id: &'static str,
                               icon: &'static str,
                               title_key: &'static str,
                               open: bool,
                               rows: Vec<gpui::Div>,
                               section_idx: usize| {
            let mut card = column()
                .bg(rgb(p.panel))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_lg()
                .overflow_hidden()
                .child(
                    horizontal()
                        .id(id)
                        .px(spx(14.))
                        .py(spx(11.))
                        .cursor_pointer()
                        .hover(move |h| h.bg(rgb(p.surface_hover)))
                        .justify_between()
                        .items_center()
                        .gap(spx(10.))
                        .child(
                            horizontal()
                                .flex_1()
                                .min_w_0()
                                .gap(spx(8.))
                                .items_center()
                                .child(glyph_colored(icon, 16. * scale, p.blue))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(fpx(13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(p.ink))
                                        .child(tr(title_key)),
                                ),
                        )
                        .child(glyph_colored(
                            if open { "chevron_up" } else { "chevron_down" },
                            14. * scale,
                            p.muted,
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(m) = &mut this.settings_ui.shortcuts_modal {
                                match section_idx {
                                    0 => m.list_open = !m.list_open,
                                    1 => m.history_keys_open = !m.history_keys_open,
                                    _ => m.history_mouse_open = !m.history_mouse_open,
                                }
                                cx.notify();
                            }
                        })),
                );
            if open {
                card = card.child(
                    column()
                        .px(spx(14.))
                        .pb(spx(12.))
                        .pt(spx(6.))
                        .border_t_1()
                        .border_color(rgb(p.edge))
                        .gap(spx(4.))
                        .children(rows),
                );
            }
            card
        };

        let list_rows = vec![
            shortcut_row("shortcutListPrevNext", slash_pair("↑", "↓")),
            shortcut_row("shortcutListPageUpDown", slash_pair("PgUp", "PgDn")),
            shortcut_row("shortcutListFirstLast", slash_pair("Home", "End")),
            shortcut_row("shortcutListExpandCollapse", slash_pair("←", "→")),
            shortcut_row(
                "shortcutListEnter",
                horizontal().child(keycap_badge("Enter", false)),
            ),
            shortcut_row(
                "shortcutListCopyName",
                keycap_combo_strs(&["Ctrl", "C"], true, false),
            ),
            shortcut_row(
                "shortcutListCopyDetails",
                keycap_combo_strs(&["Ctrl", "Shift", "C"], true, false),
            ),
            shortcut_row(
                "shortcutListEndConfirm",
                horizontal().child(keycap_badge("Del", false)),
            ),
            shortcut_row(
                "shortcutListEndDirect",
                keycap_combo_strs(&["Shift", "Del"], true, false),
            ),
            shortcut_row(
                "shortcutListEsc",
                horizontal().child(keycap_badge("Esc", false)),
            ),
        ];

        let history_key_rows = vec![
            shortcut_row("shortcutHistoryPrevNext", slash_pair("←", "→")),
            shortcut_row(
                "shortcutHistoryJump",
                horizontal()
                    .flex_shrink_0()
                    .gap(spx(4.))
                    .items_center()
                    .child(keycap_combo_strs(&["Shift", "←"], true, false))
                    .child(
                        div()
                            .text_size(fpx(11.))
                            .text_color(rgb(p.muted))
                            .child("/"),
                    )
                    .child(keycap_combo_strs(&["Shift", "→"], true, false)),
            ),
            shortcut_row("shortcutHistoryJump", slash_pair("PgUp", "PgDn")),
            shortcut_row(
                "shortcutHistoryEarliest",
                horizontal().child(keycap_badge("Home", false)),
            ),
            shortcut_row(
                "shortcutHistoryLatest",
                horizontal().child(keycap_badge("End", false)),
            ),
            shortcut_row("shortcutHistoryZoom", slash_pair("+", "-")),
            shortcut_row(
                "shortcutHistoryFullRange",
                horizontal().child(keycap_badge("0", false)),
            ),
            shortcut_row(
                "shortcutHistoryClearCursor",
                horizontal().child(keycap_badge("Esc", false)),
            ),
        ];

        let history_mouse_rows = [
            ("shortcutMouseHoverDesc", "shortcutMouseHoverKey"),
            ("shortcutMouseClickDesc", "shortcutMouseClickKey"),
            ("shortcutMouseRightClickDesc", "shortcutMouseRightClickKey"),
            ("shortcutMouseWheelDesc", "shortcutMouseWheelKey"),
            ("shortcutMouseShiftWheelDesc", "shortcutMouseShiftWheelKey"),
            (
                "shortcutMouseDoubleClickDesc",
                "shortcutMouseDoubleClickKey",
            ),
            (
                "shortcutMouseDragTimelineDesc",
                "shortcutMouseDragTimelineKey",
            ),
            (
                "shortcutMouseDragDividerDesc",
                "shortcutMouseDragDividerKey",
            ),
            (
                "shortcutMouseResetDividerDesc",
                "shortcutMouseResetDividerKey",
            ),
            (
                "shortcutMouseDoubleClickProcessDesc",
                "shortcutMouseDoubleClickProcessKey",
            ),
        ]
        .into_iter()
        .map(|(desc_key, key_key)| {
            shortcut_row(
                desc_key,
                horizontal().child(keycap_badge(tr(key_key), false)),
            )
        })
        .collect();

        let header = horizontal()
            .px(spx(20.))
            .py(spx(16.))
            .border_b_1()
            .border_color(rgb(p.edge))
            .gap(spx(12.))
            .items_center()
            .child(
                horizontal()
                    .justify_center()
                    .size(spx(40.))
                    .flex_shrink_0()
                    .rounded_lg()
                    .bg(rgba(p.blue_soft_rgba))
                    .border_1()
                    .border_color(rgb(p.edge))
                    .child(glyph_colored("keyboard", 20. * scale, p.blue)),
            )
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap(spx(2.))
                    .child(
                        div()
                            .text_size(fpx(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.ink))
                            .child(tr("shortcutsModalTitle")),
                    )
                    .child(
                        div()
                            .text_size(fpx(12.))
                            .text_color(rgb(p.muted))
                            .child(tr("shortcutsModalSubtitle")),
                    ),
            )
            .child(
                horizontal()
                    .id("settings-shortcuts-close-x")
                    .justify_center()
                    .size(spx(28.))
                    .rounded_md()
                    .cursor_pointer()
                    .hover(move |h| h.bg(rgb(p.surface_hover)))
                    .child(glyph_colored("dismiss", 14. * scale, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_shortcuts_modal(cx);
                    })),
            );

        let body = column()
            .id("settings-shortcuts-scroll")
            .track_scroll(&modal.scroll)
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .p(spx(20.))
            .gap(spx(12.))
            .child(
                horizontal()
                    .gap(spx(12.))
                    .items_stretch()
                    .child(featured_card(
                        "pause",
                        "shortcutTempPause",
                        &["Ctrl"],
                        "shortcutTempPauseDesc",
                    ))
                    .child(featured_card(
                        "end_circle",
                        "shortcutEndProcess",
                        &["Alt", "E"],
                        "shortcutEndProcessDesc",
                    )),
            )
            .child(
                horizontal()
                    .gap(spx(12.))
                    .items_stretch()
                    .child(featured_card(
                        "search",
                        "shortcutSearch",
                        &["Ctrl", "F"],
                        "shortcutSearchDesc",
                    ))
                    .child(featured_card(
                        "terminal",
                        "shortcutRunTask",
                        &["Ctrl", "N"],
                        "shortcutRunTaskDesc",
                    )),
            )
            .child(global_card)
            .child(switch_pages_card)
            .child(build_accordion(
                "settings-shortcuts-acc-list",
                "layout_list",
                "shortcutListSection",
                modal.list_open,
                list_rows,
                0,
            ))
            .child(build_accordion(
                "settings-shortcuts-acc-hist-keys",
                "history_clock",
                "shortcutHistoryKeysSection",
                modal.history_keys_open,
                history_key_rows,
                1,
            ))
            .child(build_accordion(
                "settings-shortcuts-acc-hist-mouse",
                "pointer",
                "shortcutHistoryMouseSection",
                modal.history_mouse_open,
                history_mouse_rows,
                2,
            ))
            .child(
                column()
                    .gap(spx(6.))
                    .pt(spx(4.))
                    .child(
                        horizontal()
                            .gap(spx(8.))
                            .items_center()
                            .child(keycap_combo_strs(&["Ctrl", "Shift", "Esc"], true, false))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(fpx(12.))
                                    .text_color(rgb(p.muted))
                                    .child(tr("shortcutTaskmgrNote")),
                            ),
                    )
                    .child(
                        div()
                            .text_size(fpx(12.))
                            .text_color(rgb(p.muted))
                            .child(tr("shortcutWindowScopeNote")),
                    ),
            );

        let footer = horizontal()
            .px(spx(20.))
            .py(spx(12.))
            .border_t_1()
            .border_color(rgb(p.edge))
            .justify_between()
            .items_center()
            .bg(rgb(p.card))
            .child(
                horizontal()
                    .gap(spx(8.))
                    .items_center()
                    .child(keycap_badge("Esc", false))
                    .child(
                        div()
                            .text_size(fpx(12.))
                            .text_color(rgb(p.muted))
                            .child(tr("shortcutsCloseHint")),
                    ),
            )
            .child(
                div()
                    .id("settings-shortcuts-close-btn")
                    .px(spx(16.))
                    .h(spx(32.))
                    .flex()
                    .items_center()
                    .rounded_md()
                    .bg(rgb(p.blue))
                    .text_color(rgb(p.on_accent))
                    .cursor_pointer()
                    .hover(|h| h.opacity(0.9))
                    .text_size(fpx(12.5))
                    .child(tr("close"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_shortcuts_modal(cx);
                    })),
            );

        div()
            .id("settings-shortcuts-backdrop")
            .absolute()
            .inset_0()
            .bg(rgba(p.modal_scrim_rgba))
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.close_shortcuts_modal(cx);
                }),
            )
            .child(
                column()
                    .id("settings-shortcuts-modal")
                    .w(spx(740.))
                    .max_w_full()
                    .h(px(modal_h))
                    .mx(spx(20.))
                    .rounded_xl()
                    .bg(rgb(p.card))
                    .border_1()
                    .border_color(rgb(p.edge_strong))
                    .shadow_lg()
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(header)
                    .child(body)
                    .child(footer),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn settings_dropdown_menu<T: Copy + 'static>(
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
            .on_mouse_down_out(
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    if bounds.contains(&event.position) {
                        return;
                    }
                    this.settings_ui.overlay = None;
                    cx.notify();
                }),
            )
            .child(list)
            .into_any_element()
    }

    fn font_picker_overlay(
        &self,
        kind: FontKind,
        bounds: Bounds<Pixels>,
        viewport: gpui::Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = palette();
        let scale = ui_scale();
        let current = match kind {
            FontKind::Ui => self.app_settings.ui_font.as_deref(),
            FontKind::Mono => self.app_settings.mono_font.as_deref(),
        };
        let default_label = tr("defaultFontLabel").replace(
            "{name}",
            tr(match kind {
                FontKind::Ui => "systemDefaultFont",
                FontKind::Mono => "monospaceDefaultFont",
            }),
        );
        let search_query = self.settings_ui.font_search.trim().to_lowercase();

        let mut entries: Vec<(Option<String>, SharedString, bool)> = Vec::new();
        if search_query.is_empty() || default_label.to_lowercase().contains(&search_query) {
            entries.push((None, SharedString::from(default_label), current.is_none()));
        }

        if let Some(cached) = &self.settings_ui.cached_fonts {
            let push_filtered = |out: &mut Vec<(Option<String>, SharedString, bool)>,
                                 want_mono: Option<bool>| {
                for name in cached {
                    if let Some(expected) = want_mono
                        && is_likely_mono_font(name) != expected
                    {
                        continue;
                    }
                    if !search_query.is_empty() && !name.to_lowercase().contains(&search_query) {
                        continue;
                    }
                    let selected = current == Some(name.as_str());
                    out.push((
                        Some(name.clone()),
                        SharedString::from(name.clone()),
                        selected,
                    ));
                }
            };
            if kind == FontKind::Mono {
                push_filtered(&mut entries, Some(true));
                push_filtered(&mut entries, Some(false));
            } else {
                push_filtered(&mut entries, None);
            }
        }

        let menu_w = px(f32::from(bounds.size.width).max(f32::from(spx(290.))));
        let row_h = row_height(30.);
        let row_h_px = f32::from(row_h);
        let search_h = f32::from(spx(34.));
        let avail_list_h =
            (f32::from(viewport.height) - search_h - f32::from(spx(56.))).max(row_h_px * 3.);
        let max_list_h = f32::from(spx(300.)).min(avail_list_h);
        let list_h = if entries.is_empty() {
            row_h_px * 2.
        } else {
            (entries.len() as f32 * row_h_px).min(max_list_h)
        };
        let est_h = search_h + list_h + f32::from(spx(24.));
        let pad_margin = f32::from(spx(14.));
        let left = bounds
            .origin
            .x
            .min(viewport.width - menu_w - px(pad_margin))
            .max(px(pad_margin));
        let gap = spx(4.);
        let top = if bounds.bottom() + gap + px(est_h) <= viewport.height - px(pad_margin) {
            bounds.bottom() + gap
        } else {
            (bounds.top() - px(est_h) - gap).max(px(pad_margin))
        };

        let search_focused = self.text_target() == Some(text_input::Target::SettingsFontSearch);
        let search_caret = self.search_caret.is_visible() && search_focused;
        let search_box = horizontal()
            .id("settings-font-search")
            .relative()
            .h(spx(32.))
            .px(spx(8.))
            .gap(spx(6.))
            .rounded_md()
            .border_1()
            .border_color(rgb(if search_focused {
                p.blue
            } else {
                p.edge_strong
            }))
            .bg(rgb(p.input_bg))
            .cursor_text()
            .child(glyph_colored("search", 14. * scale, p.muted))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_size(fpx(12.))
                    .child(
                        horizontal()
                            .min_w_0()
                            .overflow_hidden()
                            .when(
                                !self.settings_ui.font_search.is_empty() || search_focused,
                                |d| {
                                    d.child(
                                        self.input_text(
                                            &self.settings_ui.font_search,
                                            search_caret,
                                        ),
                                    )
                                },
                            )
                            .when(self.settings_ui.font_search.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_color(rgb(p.placeholder))
                                        .truncate()
                                        .child(tr("fontSearchPlaceholder")),
                                )
                            }),
                    )
                    .when(search_focused, |d| {
                        d.child(self.text_input_surface(cx, text_input::Target::SettingsFontSearch))
                    }),
            )
            .when(!self.settings_ui.font_search.is_empty(), |d| {
                d.child(
                    div()
                        .id("settings-font-search-clear")
                        .flex_shrink_0()
                        .cursor_pointer()
                        .p(spx(2.))
                        .rounded_sm()
                        .hover(move |h| h.bg(rgb(p.surface_hover)))
                        .child(glyph_colored("dismiss", 11. * scale, p.muted))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings_ui.font_search.clear();
                            this.text_input = Default::default();
                            this.settings_ui
                                .font_scroll
                                .scroll_to_item(0, gpui::ScrollStrategy::Top);
                            this.reset_search_caret(cx);
                            cx.notify();
                        })),
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.settings_ui.font_search_focused = true;
                    this.focus_search(cx);
                    this.focus.clone().focus(window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            );

        let list_el = if entries.is_empty() {
            div()
                .h(px(list_h))
                .flex()
                .items_center()
                .justify_center()
                .text_size(fpx(12.))
                .text_color(rgb(p.muted))
                .child(tr("fontNoMatch"))
                .into_any_element()
        } else {
            let entries = Arc::new(entries);
            let count = entries.len();
            let view = cx.entity().downgrade();
            uniform_list("settings-font-picker-list", count, move |range, _, _| {
                range
                    .map(|i| {
                        let (font_opt, label_text, selected) = &entries[i];
                        let selected = *selected;
                        let font_choice = font_opt.clone();
                        let v = view.clone();
                        horizontal()
                            .id(("settings-font-opt", i))
                            .w_full()
                            .h(row_h)
                            .px(spx(8.))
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
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .when_some(
                                        font_opt
                                            .as_ref()
                                            .filter(|n| !n.trim().is_empty() && !is_symbol_font(n))
                                            .cloned(),
                                        |d, name| d.font_family(name),
                                    )
                                    .child(label_text.clone()),
                            )
                            .on_click(move |_, window, cx| {
                                if let Some(view) = v.upgrade() {
                                    view.update(cx, |this, cx| {
                                        let mut next = this.app_settings.clone();
                                        match kind {
                                            FontKind::Ui => next.ui_font = font_choice.clone(),
                                            FontKind::Mono => next.mono_font = font_choice.clone(),
                                        }
                                        if (this.app_settings != next
                                            || this.settings_ui.error == Some("saveError"))
                                            && this.save_app_settings(next)
                                        {
                                            this.sync_theme_from_settings(Some(window));
                                        }
                                        this.close_settings_font_picker(cx);
                                    });
                                }
                            })
                    })
                    .collect()
            })
            .track_scroll(&self.settings_ui.font_scroll)
            .w_full()
            .h(px(list_h))
            .into_any_element()
        };

        column()
            .id("settings-font-picker")
            .absolute()
            .top(top)
            .left(left)
            .w(menu_w)
            .p(spx(8.))
            .gap(spx(8.))
            .occlude()
            .bg(rgb(p.menu_bg))
            .border_1()
            .border_color(rgb(p.edge_strong))
            .rounded_lg()
            .shadow_lg()
            .on_mouse_down_out(
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    if bounds.contains(&event.position) {
                        return;
                    }
                    this.close_settings_font_picker(cx);
                }),
            )
            .child(search_box)
            .child(list_el)
            .into_any_element()
    }

    fn hide_rules_column(
        &self,
        always_show: bool,
        modal: &HideRulesModalState,
        rules: &[String],
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = palette();
        let scale = ui_scale();
        let (title_key, target, field, draft, input_id, add_id, list_id, rm_prefix) = if always_show
        {
            (
                "hideRulesAlwaysShow",
                text_input::Target::SettingsHideRuleShow,
                HideRuleField::Show,
                modal.show_draft.as_str(),
                "settings-hide-show-input",
                "settings-hide-show-add",
                "settings-hide-show-list",
                "settings-hide-show-rm",
            )
        } else {
            (
                "hideRulesAlwaysHide",
                text_input::Target::SettingsHideRuleHide,
                HideRuleField::Hide,
                modal.hide_draft.as_str(),
                "settings-hide-hide-input",
                "settings-hide-hide-add",
                "settings-hide-hide-list",
                "settings-hide-hide-rm",
            )
        };

        let focused = self.text_target() == Some(target);
        let caret = self.search_caret.is_visible() && focused;
        let can_add = ProcessHideRules::normalize_pattern(draft).is_some();

        let input_box = horizontal()
            .id(input_id)
            .relative()
            .flex_1()
            .min_w_0()
            .h(spx(32.))
            .px(spx(10.))
            .rounded_md()
            .border_1()
            .border_color(rgb(if focused { p.blue } else { p.edge_strong }))
            .bg(rgb(p.input_bg))
            .cursor_text()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_size(fpx(12.))
                    .child(
                        horizontal()
                            .min_w_0()
                            .overflow_hidden()
                            .when(!draft.is_empty() || focused, |d| {
                                d.child(self.input_text(draft, caret))
                            })
                            .when(draft.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_color(rgb(p.placeholder))
                                        .truncate()
                                        .child(tr("hideRulesPlaceholder")),
                                )
                            }),
                    )
                    .when(focused, |d| d.child(self.text_input_surface(cx, target))),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    if let Some(m) = &mut this.settings_ui.hide_rules_modal {
                        m.active_field = field;
                    }
                    this.focus_search(cx);
                    this.focus.clone().focus(window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            );

        let add_btn =
            action_button(add_id, tr("hideRulesAdd"), !can_add, Some("plus")).when(can_add, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_add_hide_rule(always_show, cx);
                }))
            });

        let mut list = column()
            .id(list_id)
            .h(spx(180.))
            .overflow_y_scroll()
            .rounded_md()
            .border_1()
            .border_color(rgb(p.edge))
            .bg(rgb(p.panel))
            .p(spx(6.))
            .gap(spx(4.));

        if rules.is_empty() {
            list = list.child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(fpx(12.))
                    .text_color(rgb(p.muted))
                    .child(tr("hideRulesEmpty")),
            );
        } else {
            for (idx, rule) in rules.iter().enumerate() {
                list = list.child(
                    horizontal()
                        .px(spx(8.))
                        .py(spx(5.))
                        .rounded_sm()
                        .bg(rgb(p.card))
                        .border_1()
                        .border_color(rgb(p.edge))
                        .gap(spx(8.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_family(theme::mono_font())
                                .text_size(fpx(12.))
                                .text_color(rgb(p.ink))
                                .child(rule.clone()),
                        )
                        .child(
                            div()
                                .id((rm_prefix, idx))
                                .flex_shrink_0()
                                .cursor_pointer()
                                .p(spx(2.))
                                .rounded_sm()
                                .hover(move |h| h.bg(rgb(p.surface_hover)))
                                .child(glyph_colored("dismiss", 12. * scale, p.muted))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.settings_remove_hide_rule(always_show, idx, cx);
                                })),
                        ),
                );
            }
        }

        column()
            .flex_1()
            .min_w_0()
            .gap(spx(8.))
            .child(
                div()
                    .text_size(fpx(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(p.ink))
                    .child(tr(title_key)),
            )
            .child(horizontal().gap(spx(6.)).child(input_box).child(add_btn))
            .child(list)
    }

    fn hide_rules_modal_overlay(
        &self,
        modal: HideRulesModalState,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = palette();
        let rules = &self.app_settings.hide_rules;
        let has_any = !rules.always_show.is_empty() || !rules.always_hide.is_empty();

        div()
            .id("settings-hide-rules-backdrop")
            .absolute()
            .inset_0()
            .bg(rgba(p.modal_scrim_rgba))
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.close_settings_hide_rules_modal(cx);
                }),
            )
            .child(
                column()
                    .id("settings-hide-rules-modal")
                    .w(spx(640.))
                    .max_w_full()
                    .mx(spx(20.))
                    .p(spx(20.))
                    .gap(spx(14.))
                    .rounded_xl()
                    .bg(rgb(p.card))
                    .border_1()
                    .border_color(rgb(p.edge_strong))
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .text_size(fpx(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.ink))
                            .child(tr("hideRulesModalTitle")),
                    )
                    .child(
                        div()
                            .text_size(fpx(12.5))
                            .text_color(rgb(p.muted))
                            .child(tr("hideRulesModalDesc")),
                    )
                    .when_some(self.settings_ui.error, |d, key| {
                        d.child(settings_notice_banner(tr(key), true))
                    })
                    .child(
                        horizontal()
                            .items_start()
                            .gap(spx(14.))
                            .child(self.hide_rules_column(true, &modal, &rules.always_show, cx))
                            .child(self.hide_rules_column(false, &modal, &rules.always_hide, cx)),
                    )
                    .child(
                        horizontal()
                            .justify_between()
                            .pt(spx(4.))
                            .child(
                                action_button(
                                    "settings-hide-rules-clear",
                                    tr("hideRulesClear"),
                                    !has_any,
                                    Some("trash"),
                                )
                                .when(has_any, |d| {
                                    d.on_click(cx.listener(|this, _, _, cx| {
                                        this.settings_clear_hide_rules(cx);
                                    }))
                                }),
                            )
                            .child(
                                div()
                                    .id("settings-hide-rules-done")
                                    .px(spx(16.))
                                    .h(spx(32.))
                                    .flex()
                                    .items_center()
                                    .rounded_md()
                                    .bg(rgb(p.blue))
                                    .text_color(rgb(p.on_accent))
                                    .cursor_pointer()
                                    .hover(|h| h.opacity(0.9))
                                    .text_size(fpx(12.5))
                                    .child(tr("done"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_settings_hide_rules_modal(cx);
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_font_heuristic_matches_common_families() {
        assert!(is_likely_mono_font("JetBrains Mono"));
        assert!(is_likely_mono_font("Fira Code"));
        assert!(is_likely_mono_font("Ubuntu Mono"));
        assert!(is_likely_mono_font("DejaVu Sans Mono"));
        assert!(is_likely_mono_font("Iosevka"));
        assert!(!is_likely_mono_font("Noto Sans CJK SC"));
        assert!(!is_likely_mono_font("Inter"));
    }

    #[test]
    fn settings_ui_overlay_lifecycle_and_targets() {
        let mut ui = SettingsUi::new();
        assert!(!ui.has_overlay());
        assert_eq!(ui.active_text_target(true), None);

        ui.number_edit = Some(SettingsNumberEdit {
            kind: SettingsNumberKind::UiScale,
            draft: "120".into(),
        });
        assert_eq!(
            ui.active_text_target(true),
            Some(text_input::Target::SettingsUiScale)
        );
        assert_eq!(ui.active_text_target(false), None);

        ui.overlay = Some(SettingsOverlay::FontPicker {
            kind: FontKind::Mono,
            bounds: Bounds::default(),
            viewport: gpui::Size::default(),
        });
        ui.font_search_focused = true;
        assert!(ui.has_overlay());
        assert_eq!(
            ui.active_text_target(true),
            Some(text_input::Target::SettingsFontSearch)
        );

        ui.hide_rules_modal = Some(HideRulesModalState {
            active_field: HideRuleField::Hide,
            show_draft: String::new(),
            hide_draft: "foo".into(),
        });
        assert_eq!(
            ui.active_text_target(false),
            Some(text_input::Target::SettingsHideRuleHide)
        );

        ui.shortcuts_modal = Some(ShortcutsModalState::new());
        assert!(ui.has_overlay());
        assert!(!ui.shortcuts_modal.as_ref().unwrap().list_open);
        assert!(!ui.shortcuts_modal.as_ref().unwrap().history_keys_open);
        assert!(!ui.shortcuts_modal.as_ref().unwrap().history_mouse_open);

        ui.hotkey_recording = Some(HotkeyRecordingState::default());
        assert!(ui.is_recording_hotkey());

        ui.pending_scroll_section = Some(3);
        assert!(ui.close_overlays());
        assert!(!ui.has_overlay());
        assert!(!ui.is_recording_hotkey());
        assert!(!ui.close_overlays());

        ui.shortcuts_modal = Some(ShortcutsModalState::new());
        ui.hotkey_recording = Some(HotkeyRecordingState::default());
        ui.clear_history_modal = true;
        ui.release_notes_modal = Some(ReleaseNotesModalState::loading(0));
        ui.rule_input_focused = true;
        assert!(ui.has_overlay());
        assert_eq!(
            ui.active_text_target(true),
            Some(text_input::Target::SettingsRuleName)
        );
        ui.clear_transient();
        assert_eq!(ui.pending_scroll_section, None);
        assert!(!ui.has_overlay());
        assert!(!ui.is_recording_hotkey());
        assert!(!ui.clear_history_modal);
        assert!(ui.release_notes_modal.is_none());
        assert!(!ui.rule_input_focused);
    }

    #[test]
    fn data_history_option_formatters_cover_all_variants() {
        crate::i18n::set_language(Language::ZhCn);
        assert_eq!(data_history::format_every_seconds(500), "每 0.5 秒");
        assert_eq!(data_history::format_every_seconds(1000), "每 1 秒");
        assert_eq!(data_history::format_release_memory_option(None), "从不");
        assert_eq!(data_history::format_release_memory_option(Some(0)), "立即");
        assert_eq!(
            data_history::format_release_memory_option(Some(10)),
            "10 分钟后"
        );
        assert_eq!(
            data_history::format_max_processes_option(Some(0)),
            "不记录进程"
        );
        assert_eq!(
            data_history::format_max_processes_option(Some(20)),
            "约 20 个（默认）"
        );
        assert_eq!(data_history::format_max_processes_option(None), "全部进程");
        assert_eq!(
            data_history::format_retention_days_option(Some(30)),
            "30 天"
        );
        assert_eq!(
            data_history::format_retention_days_option(Some(365)),
            "1 年"
        );
        assert_eq!(data_history::format_retention_days_option(None), "不限制");
        assert_eq!(
            data_history::format_rollup_option(Some(7)),
            "7 天后合并为每分钟"
        );
        assert_eq!(data_history::format_rollup_option(None), "不合并");
    }
}
