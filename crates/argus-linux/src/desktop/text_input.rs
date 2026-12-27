//! Native text input for the monitor's single-line fields.
use super::*;
use gpui::{
    Bounds, ElementInputHandler, EntityInputHandler, Pixels, Point, UTF16Selection, canvas,
};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Processes,
    Services,
    Startup,
    Connections,
    Components,
    SettingsSearch,
    SettingsUiScale,
    SettingsFontSize,
    SettingsFontSearch,
    SettingsHideRuleShow,
    SettingsHideRuleHide,
    SettingsRuleName,
    TaskbarLabel,
    ThresholdValue,
    HistoryMetric,
    HistoryProcess,
    ServiceNote,
    StartupNote,
    ConnectionNote,
    RunTask,
}

impl Target {
    fn limit(self) -> Option<usize> {
        match self {
            Self::TaskbarLabel => Some(24),
            Self::ThresholdValue => Some(10),
            Self::SettingsUiScale => Some(3),
            Self::SettingsFontSize => Some(2),
            Self::ServiceNote
            | Self::StartupNote
            | Self::ConnectionNote
            | Self::SettingsHideRuleShow
            | Self::SettingsHideRuleHide => Some(80),
            Self::SettingsRuleName => Some(128),
            Self::RunTask => Some(512),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct TextState {
    target: Option<Target>,
    snapshot: String,
    selection: Range<usize>,
    marked: Option<Range<usize>>,
}

#[derive(Default)]
pub(super) struct InputLayout {
    style: gpui::TextStyle,
    surface: Option<(Option<Target>, Bounds<Pixels>)>,
}

impl InputLayout {
    pub(super) fn clear_surface(&mut self) {
        self.surface = None;
    }

    fn update_surface(&mut self, target: Option<Target>, bounds: Bounds<Pixels>) -> bool {
        let surface = Some((target, bounds));
        let changed = self.surface != surface;
        self.surface = surface;
        changed
    }
}

fn len16(text: &str) -> usize {
    text.encode_utf16().count()
}

// Clamp offsets to Unicode scalar boundaries, including surrogate pairs.
fn byte_at(text: &str, offset: usize) -> usize {
    let mut units = 0;
    for (byte, ch) in text.char_indices() {
        if units + ch.len_utf16() > offset {
            return byte;
        }
        units += ch.len_utf16();
    }
    text.len()
}

fn normalized(text: &str, range: Range<usize>) -> Range<usize> {
    let a = byte_at(text, range.start);
    let b = byte_at(text, range.end);
    len16(&text[..a.min(b)])..len16(&text[..a.max(b)])
}

fn caret_bounds(
    text: &str,
    offset: usize,
    bounds: Bounds<Pixels>,
    style: &gpui::TextStyle,
    window: &Window,
) -> Bounds<Pixels> {
    let byte = byte_at(text, offset);
    let font_size = style.font_size.to_pixels(window.rem_size());
    let line = window.text_system().shape_line(
        text.to_owned().into(),
        font_size,
        &[style.to_run(text.len())],
        None,
    );
    let x = line.x_for_index(byte).min(bounds.size.width);
    let height = style
        .line_height_in_pixels(window.rem_size())
        .min(bounds.size.height);
    Bounds {
        origin: gpui::point(
            bounds.origin.x + x,
            bounds.origin.y + (bounds.size.height - height) / 2.,
        ),
        size: gpui::size(px(1.), height),
    }
}

fn input_surface<V: EntityInputHandler>(
    view: gpui::Entity<V>,
    focus: FocusHandle,
    layout: std::rc::Rc<std::cell::RefCell<InputLayout>>,
    target: Option<Target>,
) -> gpui::Div {
    div().absolute().inset_0().child(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let changed = {
                    let mut layout = layout.borrow_mut();
                    layout.style = window.text_style();
                    layout.update_surface(target, bounds)
                };
                window.handle_input(&focus, ElementInputHandler::new(bounds, view.clone()), cx);
                // The handler is installed when this paint finishes. Update the
                // IME on the following frame, using the new field's bounds.
                if changed && focus.is_focused(window) {
                    window.invalidate_character_coordinates();
                }
            },
        )
        .size_full(),
    )
}

impl TextState {
    fn move_cursor(&mut self, key: &str) {
        let text = &self.snapshot;
        let range = self.selection.clone();
        let pos = match key {
            "home" => 0,
            "end" => len16(text),
            "left" if range.start != range.end => range.start,
            "left" => {
                let prefix = &text[..byte_at(text, range.start)];
                range
                    .start
                    .saturating_sub(prefix.chars().next_back().map_or(0, char::len_utf16))
            }
            "right" if range.start != range.end => range.end,
            "right" => {
                let suffix = &text[byte_at(text, range.end)..];
                range.end + suffix.chars().next().map_or(0, char::len_utf16)
            }
            _ => return,
        };
        self.selection = pos..pos;
        self.marked = None;
    }

    fn replace(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        marked: bool,
        selected: Option<Range<usize>>,
        limit: Option<usize>,
    ) {
        let range = normalized(
            &self.snapshot,
            range
                .or_else(|| self.marked.clone())
                .unwrap_or_else(|| self.selection.clone()),
        );
        let a = byte_at(&self.snapshot, range.start);
        let b = byte_at(&self.snapshot, range.end);
        let remaining = limit.map(|limit| {
            limit.saturating_sub(
                self.snapshot[..a].chars().count() + self.snapshot[b..].chars().count(),
            )
        });
        let insert: String = text
            .chars()
            .filter(|c| !c.is_control())
            .take(remaining.unwrap_or(usize::MAX))
            .collect();
        let inserted = len16(&insert);
        self.snapshot.replace_range(a..b, &insert);
        self.selection = if marked {
            let rel = normalized(&insert, selected.unwrap_or(inserted..inserted));
            range.start + rel.start..range.start + rel.end
        } else {
            range.start + inserted..range.start + inserted
        };
        self.marked = (marked && inserted > 0).then_some(range.start..range.start + inserted);
    }
}

impl Monitor {
    pub(super) fn input_text(&self, text: &str, caret_visible: bool) -> gpui::Div {
        let p = super::theme::palette();
        let selection =
            if self.text_input.target == self.text_target() && self.text_input.snapshot == text {
                normalized(text, self.text_input.selection.clone())
            } else {
                let end = len16(text);
                end..end
            };
        let start = byte_at(text, selection.start);
        let end = byte_at(text, selection.end);
        horizontal()
            .min_w_0()
            .overflow_hidden()
            .text_color(rgb(p.ink))
            .child(div().child(text[..start].to_owned()))
            .when(start != end, |d| {
                d.child(
                    div()
                        .bg(rgb(p.selection_bg))
                        .child(text[start..end].to_owned()),
                )
            })
            .when(caret_visible, |d| d.child(Self::history_caret()))
            .child(div().child(text[end..].to_owned()))
    }

    pub(super) fn history_caret() -> gpui::Div {
        let p = super::theme::palette();
        div()
            .w(super::theme::spx(1.5))
            .h(super::theme::fpx(15.))
            .flex_shrink_0()
            .rounded_full()
            .bg(rgb(p.blue))
    }

    pub(super) fn text_target(&self) -> Option<Target> {
        if self.about_ui.has_modal() || self.settings_ui.release_notes_modal.is_some() {
            return None;
        }
        if self.run_task_modal.is_some() {
            return Some(Target::RunTask);
        }
        if self.page == Page::Components
            && self.search
            && self.components_ui.label_edit.is_some()
            && self.components_ui.label_edit_focused
        {
            return Some(Target::TaskbarLabel);
        }
        if self.page == Page::Components
            && self.search
            && self.components_ui.threshold_edit.is_some()
        {
            return Some(Target::ThresholdValue);
        }
        if self.page == Page::Settings {
            if self.settings_ui.is_recording_hotkey()
                || self.settings_ui.shortcuts_modal.is_some()
                || self.settings_ui.release_notes_modal.is_some()
                || self.settings_ui.import_confirm_modal.is_some()
                || self.settings_ui.clear_history_modal
            {
                return None;
            }
            if let Some(target) = self.settings_ui.active_text_target(self.search) {
                return Some(target);
            }
        }
        if self.services_ui.note_modal.is_some() {
            return Some(Target::ServiceNote);
        }
        if self.startup_ui.note_modal.is_some() {
            return Some(Target::StartupNote);
        }
        if self.connections_ui.note_modal.is_some() {
            return Some(Target::ConnectionNote);
        }
        if self.page == Page::History {
            return self.history_ui.text_target();
        }
        if !self.search {
            return None;
        }
        match self.page {
            Page::Processes => Some(Target::Processes),
            Page::Services => Some(Target::Services),
            Page::Startup => Some(Target::Startup),
            Page::Connections => Some(Target::Connections),
            Page::Components => Some(Target::Components),
            Page::Settings => Some(Target::SettingsSearch),
            _ => None,
        }
    }

    fn target_text(&self, target: Target) -> Option<&str> {
        match target {
            Target::Processes => Some(&self.view.query),
            Target::Services => Some(&self.services_ui.query),
            Target::Startup => Some(&self.startup_ui.query),
            Target::Connections => Some(&self.connections_ui.query),
            Target::Components => Some(&self.components_ui.query),
            Target::SettingsSearch => Some(&self.settings_ui.search_query),
            Target::SettingsUiScale | Target::SettingsFontSize => {
                self.settings_ui.number_edit_draft()
            }
            Target::SettingsFontSearch => Some(&self.settings_ui.font_search),
            Target::SettingsHideRuleShow => self.settings_ui.hide_rule_draft(true),
            Target::SettingsHideRuleHide => self.settings_ui.hide_rule_draft(false),
            Target::SettingsRuleName => Some(&self.settings_ui.rule_draft),
            Target::TaskbarLabel => self
                .components_ui
                .label_edit
                .as_ref()
                .map(|(_, s)| s.as_str()),
            Target::ThresholdValue => self
                .components_ui
                .threshold_edit
                .as_ref()
                .map(|e| e.draft.as_str()),
            Target::HistoryMetric | Target::HistoryProcess => self.history_ui.text(target),
            Target::ServiceNote => self
                .services_ui
                .note_modal
                .as_ref()
                .map(|m| m.draft.as_str()),
            Target::StartupNote => self
                .startup_ui
                .note_modal
                .as_ref()
                .map(|m| m.draft.as_str()),
            Target::ConnectionNote => self
                .connections_ui
                .note_modal
                .as_ref()
                .map(|m| m.draft.as_str()),
            Target::RunTask => self.run_task_modal.as_ref().map(|m| m.draft.as_str()),
        }
    }

    fn target_text_mut(&mut self, target: Target) -> Option<&mut String> {
        match target {
            Target::Processes => Some(&mut self.view.query),
            Target::Services => Some(&mut self.services_ui.query),
            Target::Startup => Some(&mut self.startup_ui.query),
            Target::Connections => Some(&mut self.connections_ui.query),
            Target::Components => Some(&mut self.components_ui.query),
            Target::SettingsSearch => Some(&mut self.settings_ui.search_query),
            Target::SettingsUiScale | Target::SettingsFontSize => {
                self.settings_ui.number_edit_draft_mut()
            }
            Target::SettingsFontSearch => Some(&mut self.settings_ui.font_search),
            Target::SettingsHideRuleShow => self.settings_ui.hide_rule_draft_mut(true),
            Target::SettingsHideRuleHide => self.settings_ui.hide_rule_draft_mut(false),
            Target::SettingsRuleName => Some(&mut self.settings_ui.rule_draft),
            Target::TaskbarLabel => self.components_ui.label_edit.as_mut().map(|(_, s)| s),
            Target::ThresholdValue => self
                .components_ui
                .threshold_edit
                .as_mut()
                .map(|e| &mut e.draft),
            Target::HistoryMetric | Target::HistoryProcess => self.history_ui.text_mut(target),
            Target::ServiceNote => self.services_ui.note_modal.as_mut().map(|m| &mut m.draft),
            Target::StartupNote => self.startup_ui.note_modal.as_mut().map(|m| &mut m.draft),
            Target::ConnectionNote => self
                .connections_ui
                .note_modal
                .as_mut()
                .map(|m| &mut m.draft),
            Target::RunTask => self.run_task_modal.as_mut().map(|m| &mut m.draft),
        }
    }

    fn sync_text(&mut self, target: Target) {
        let Some(text) = self.target_text(target) else {
            return;
        };
        if self.text_input.target != Some(target) || self.text_input.snapshot != text {
            let snapshot = text.to_owned();
            let end = len16(&snapshot);
            self.text_input = TextState {
                target: Some(target),
                snapshot,
                selection: end..end,
                marked: None,
            };
        }
    }

    fn text_changed(&mut self, target: Target, cx: &mut Context<Self>) {
        match target {
            Target::Processes => self.scroll.scroll_to_item(0, ScrollStrategy::Top),
            Target::Services => self
                .services_ui
                .scroll
                .scroll_to_item(0, ScrollStrategy::Top),
            Target::Startup => self
                .startup_ui
                .scroll
                .scroll_to_item(0, ScrollStrategy::Top),
            Target::Connections => self
                .connections_ui
                .scroll
                .scroll_to_item(0, ScrollStrategy::Top),
            Target::Components => {
                self.components_ui.threshold_duration_menu = None;
            }
            Target::SettingsSearch => {
                self.settings_ui.overlay = None;
                self.settings_ui.pending_scroll_section = None;
                self.settings_ui.scroll.scroll_to_top_of_item(0);
            }
            Target::SettingsFontSearch => self
                .settings_ui
                .font_scroll
                .scroll_to_item(0, ScrollStrategy::Top),
            Target::SettingsUiScale | Target::SettingsFontSize => {
                if let Some(value) = self.target_text_mut(target)
                    && value.bytes().any(|b| !b.is_ascii_digit())
                {
                    value.retain(|c| c.is_ascii_digit());
                    let sanitized = value.clone();
                    let end = len16(&sanitized);
                    self.text_input = TextState {
                        target: Some(target),
                        snapshot: sanitized,
                        selection: end..end,
                        marked: None,
                    };
                }
            }
            Target::RunTask => {
                if let Some(modal) = &mut self.run_task_modal {
                    modal.error = None;
                }
            }
            _ => {}
        }
        if self.search {
            self.reset_search_caret(cx);
        }
        cx.notify();
    }

    fn replace_native(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        marked: bool,
        selected: Option<Range<usize>>,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.text_target() else {
            return;
        };
        self.sync_text(target);
        if matches!(target, Target::SettingsUiScale | Target::SettingsFontSize) && !marked {
            let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
            self.text_input
                .replace(range, &digits, false, selected, target.limit());
        } else {
            self.text_input
                .replace(range, text, marked, selected, target.limit());
        }
        let updated = self.text_input.snapshot.clone();
        if let Some(value) = self.target_text_mut(target) {
            *value = updated;
        }
        self.text_changed(target, cx);
    }

    pub(super) fn text_input_surface(&self, cx: &mut Context<Self>, target: Target) -> gpui::Div {
        if self.text_target() != Some(target) {
            return div();
        }
        input_surface(
            cx.entity(),
            self.focus.clone(),
            self.input_layout.clone(),
            Some(target),
        )
    }

    // Leave printable keys to the platform text handler. IME commits can contain
    // multiple characters and do not necessarily have a corresponding key event.
    pub(super) fn native_text_keys(&mut self, k: &gpui::Keystroke, cx: &mut Context<Self>) -> bool {
        if self.run_task_modal.is_none()
            && self.page == Page::Settings
            && k.key == "escape"
            && self.settings_ui.has_overlay()
        {
            self.close_settings_overlays(cx);
            return true;
        }
        let Some(target) = self.text_target() else {
            return false;
        };
        if target == Target::RunTask && matches!(k.key.as_str(), "enter" | "escape") {
            if k.key == "enter" {
                self.submit_run_task(cx);
            } else {
                self.close_run_task_modal(cx);
            }
            return true;
        }
        if target == Target::TaskbarLabel && matches!(k.key.as_str(), "enter" | "escape") {
            self.finish_task_label(k.key == "enter", cx);
            return true;
        }
        if target == Target::ThresholdValue && matches!(k.key.as_str(), "enter" | "escape") {
            self.finish_threshold_edit(k.key == "enter", cx);
            return true;
        }
        if matches!(target, Target::SettingsUiScale | Target::SettingsFontSize)
            && matches!(k.key.as_str(), "enter" | "escape")
        {
            if k.key == "enter" {
                self.commit_settings_number_input(cx);
            } else {
                self.cancel_settings_number_input(cx);
            }
            return true;
        }
        if target == Target::SettingsFontSearch && matches!(k.key.as_str(), "enter" | "escape") {
            if k.key == "escape" {
                self.close_settings_font_picker(cx);
            }
            return true;
        }
        if matches!(
            target,
            Target::SettingsHideRuleShow | Target::SettingsHideRuleHide
        ) && matches!(k.key.as_str(), "enter" | "escape")
        {
            if k.key == "enter" {
                self.settings_add_hide_rule(target == Target::SettingsHideRuleShow, cx);
            } else {
                self.close_settings_hide_rules_modal(cx);
            }
            return true;
        }
        if target == Target::SettingsRuleName && matches!(k.key.as_str(), "enter" | "escape") {
            if k.key == "enter" {
                self.settings_add_process_rule(cx);
            } else {
                self.settings_ui.rule_input_focused = false;
                self.blur_search();
                cx.notify();
            }
            return true;
        }
        if target == Target::SettingsSearch && matches!(k.key.as_str(), "enter" | "escape") {
            if k.key == "escape" {
                self.settings_ui.search_query.clear();
            }
            self.blur_search();
            cx.notify();
            return true;
        }
        self.sync_text(target);
        if k.modifiers.alt || k.modifiers.platform {
            return false;
        }
        if k.modifiers.control {
            match k.key.as_str() {
                "a" => {
                    let end = len16(&self.text_input.snapshot);
                    self.text_input.selection = 0..end;
                    self.text_input.marked = None;
                }
                "u" => {
                    let end = len16(&self.text_input.snapshot);
                    self.replace_native(Some(0..end), "", false, None, cx);
                    return true;
                }
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|v| v.text()) {
                        self.replace_native(
                            None,
                            text.lines().next().unwrap_or_default(),
                            false,
                            None,
                            cx,
                        );
                    }
                    return true;
                }
                "c" | "x" => {
                    let range = self.text_input.selection.clone();
                    let text = &self.text_input.snapshot;
                    let a = byte_at(text, range.start);
                    let b = byte_at(text, range.end);
                    if a != b {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                            text[a..b].to_owned(),
                        ));
                        if k.key == "x" {
                            self.replace_native(Some(range), "", false, None, cx);
                            return true;
                        }
                    }
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        match k.key.as_str() {
            "enter" | "escape" => return false,
            "backspace" | "delete" => {
                let text = &self.text_input.snapshot;
                let range = self.text_input.selection.clone();
                let range = if range.start != range.end {
                    range
                } else if k.key == "backspace" {
                    let prefix = &text[..byte_at(text, range.start)];
                    let prev = prefix.chars().next_back().map_or(0, char::len_utf16);
                    range.start.saturating_sub(prev)..range.end
                } else {
                    let suffix = &text[byte_at(text, range.end)..];
                    range.start..range.end + suffix.chars().next().map_or(0, char::len_utf16)
                };
                self.replace_native(Some(range), "", false, None, cx);
            }
            "left" | "right" | "home" | "end" => {
                self.text_input.move_cursor(&k.key);
                if self.search {
                    self.reset_search_caret(cx);
                }
                cx.notify();
            }
            _ => {}
        }
        true
    }
}

impl EntityInputHandler for Monitor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let text = self.target_text(self.text_target()?)?;
        let range = normalized(text, range);
        *adjusted = Some(range.clone());
        Some(text[byte_at(text, range.start)..byte_at(text, range.end)].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let target = self.text_target()?;
        self.sync_text(target);
        Some(UTF16Selection {
            range: self.text_input.selection.clone(),
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (self.text_target() == self.text_input.target)
            .then(|| self.text_input.marked.clone())
            .flatten()
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.text_input.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace_native(range, text, false, None, cx);
        window.invalidate_character_coordinates();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace_native(range, text, true, selected, cx);
        window.invalidate_character_coordinates();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let text = self.target_text(self.text_target()?)?;
        // GPUI asks for the start of the composing line. These fields are
        // single-line, so anchor the candidate window at the active caret.
        let offset = if self
            .text_input
            .marked
            .as_ref()
            .is_some_and(|marked| range.start == range.end && range.start == marked.start)
        {
            self.text_input.selection.end
        } else {
            range.end
        };
        Some(caret_bounds(
            text,
            offset,
            bounds,
            &self.input_layout.borrow().style,
            window,
        ))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.target_text(self.text_target()?).map(len16)
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        self.target_text(self.text_target()?).map(len16)
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.text_target() else {
            return;
        };
        self.sync_text(target);
        self.text_input.selection = normalized(&self.text_input.snapshot, range);
        cx.notify();
    }

    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        self.text_target().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct InputProbe {
        focus: FocusHandle,
        state: TextState,
    }

    impl Render for InputProbe {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .relative()
                .size_full()
                .track_focus(&self.focus)
                .child(input_surface(
                    cx.entity(),
                    self.focus.clone(),
                    Default::default(),
                    None,
                ))
        }
    }

    impl EntityInputHandler for InputProbe {
        fn text_for_range(
            &mut self,
            range: Range<usize>,
            _: &mut Option<Range<usize>>,
            _: &mut Window,
            _: &mut Context<Self>,
        ) -> Option<String> {
            let range = normalized(&self.state.snapshot, range);
            Some(
                self.state.snapshot[byte_at(&self.state.snapshot, range.start)
                    ..byte_at(&self.state.snapshot, range.end)]
                    .to_owned(),
            )
        }

        fn selected_text_range(
            &mut self,
            _: bool,
            _: &mut Window,
            _: &mut Context<Self>,
        ) -> Option<UTF16Selection> {
            Some(UTF16Selection {
                range: self.state.selection.clone(),
                reversed: false,
            })
        }

        fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
            self.state.marked.clone()
        }

        fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
            self.state.marked = None;
        }

        fn replace_text_in_range(
            &mut self,
            range: Option<Range<usize>>,
            text: &str,
            _: &mut Window,
            cx: &mut Context<Self>,
        ) {
            self.state.replace(range, text, false, None, None);
            cx.notify();
        }

        fn replace_and_mark_text_in_range(
            &mut self,
            range: Option<Range<usize>>,
            text: &str,
            selected: Option<Range<usize>>,
            _: &mut Window,
            cx: &mut Context<Self>,
        ) {
            self.state.replace(range, text, true, selected, None);
            cx.notify();
        }

        fn bounds_for_range(
            &mut self,
            _: Range<usize>,
            bounds: Bounds<Pixels>,
            _: &mut Window,
            _: &mut Context<Self>,
        ) -> Option<Bounds<Pixels>> {
            Some(bounds)
        }

        fn character_index_for_point(
            &mut self,
            _: Point<Pixels>,
            _: &mut Window,
            _: &mut Context<Self>,
        ) -> Option<usize> {
            Some(self.state.selection.end)
        }
    }

    #[gpui::test]
    fn focused_surface_receives_unicode_input(cx: &mut gpui::TestAppContext) {
        let window = cx.open_window(gpui::size(px(300.), px(100.)), |window, cx| {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            InputProbe {
                focus,
                state: TextState::default(),
            }
        });
        cx.run_until_parked();
        cx.dispatch_keystroke(
            window.into(),
            gpui::Keystroke {
                key: "中".into(),
                key_char: Some("中文输入".into()),
                ..Default::default()
            },
        );
        let value = window
            .update(cx, |view, _, _| view.state.snapshot.clone())
            .unwrap();
        assert_eq!(value, "中文输入");
    }

    #[gpui::test]
    fn candidate_bounds_follow_the_caret(cx: &mut gpui::TestAppContext) {
        let window = cx.open_window(gpui::size(px(300.), px(100.)), |window, cx| {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            InputProbe {
                focus,
                state: TextState::default(),
            }
        });
        window
            .update(cx, |_, window, _| {
                let bounds = Bounds {
                    origin: gpui::point(px(40.), px(20.)),
                    size: gpui::size(px(200.), px(30.)),
                };
                let style = gpui::TextStyle::default();
                let start = caret_bounds("中文abc", 0, bounds, &style, window);
                let middle = caret_bounds("中文abc", 2, bounds, &style, window);
                let end = caret_bounds("中文abc", 5, bounds, &style, window);
                assert_eq!(start.origin.x, bounds.origin.x);
                assert!(middle.origin.x > start.origin.x);
                assert!(end.origin.x > middle.origin.x);
                assert!(end.origin.x < bounds.origin.x + bounds.size.width);
                assert_eq!(start.origin.y, end.origin.y);
                assert_eq!(end.size.width, px(1.));
            })
            .unwrap();
    }
    #[test]
    fn input_surface_refreshes_when_fields_or_bounds_change() {
        let mut layout = InputLayout::default();
        let bounds = Bounds {
            origin: gpui::point(px(10.), px(20.)),
            size: gpui::size(px(100.), px(24.)),
        };
        assert!(layout.update_surface(Some(Target::Processes), bounds));
        assert!(!layout.update_surface(Some(Target::Processes), bounds));
        assert!(layout.update_surface(Some(Target::Services), bounds));
        let moved = Bounds {
            origin: gpui::point(px(40.), px(20.)),
            ..bounds
        };
        assert!(layout.update_surface(Some(Target::Services), moved));
        layout.clear_surface();
        assert!(layout.update_surface(Some(Target::Services), moved));
    }

    #[test]
    fn utf16_offsets_do_not_split_surrogates() {
        let s = "中😀文";
        assert_eq!(len16(s), 4);
        assert_eq!(byte_at(s, 2), "中".len());
        assert_eq!(normalized(s, 2..3), 1..3);
        assert_eq!(normalized(s, 99..0), 0..4);
    }

    #[test]
    fn composition_is_replaced_by_committed_chinese() {
        let mut state = TextState {
            snapshot: "搜索".into(),
            selection: 2..2,
            ..Default::default()
        };
        state.replace(None, "zhong", true, None, None);
        state.replace(None, "中文", true, None, None);
        state.replace(None, "中文输入", false, None, None);
        assert_eq!(state.snapshot, "搜索中文输入");
        assert_eq!(state.selection, 6..6);
        assert_eq!(state.marked, None);
    }

    #[test]
    fn replacement_respects_selection_and_note_limit() {
        let mut state = TextState {
            snapshot: "甲😀乙".into(),
            selection: 1..3,
            ..Default::default()
        };
        state.replace(None, "中文输入", false, None, Some(4));
        assert_eq!(state.snapshot, "甲中文乙");
        assert_eq!(state.selection, 3..3);
    }

    #[test]
    fn arrows_move_the_caret_before_inserting() {
        let mut state = TextState {
            snapshot: "甲😀乙".into(),
            selection: 4..4,
            ..Default::default()
        };
        state.move_cursor("left");
        assert_eq!(state.selection, 3..3);
        state.move_cursor("left");
        assert_eq!(state.selection, 1..1);
        state.replace(None, "中文", false, None, None);
        assert_eq!(state.snapshot, "甲中文😀乙");
        state.move_cursor("right");
        assert_eq!(state.selection, 5..5);
        state.move_cursor("home");
        assert_eq!(state.selection, 0..0);
        state.move_cursor("end");
        assert_eq!(state.selection, 6..6);
    }

    #[test]
    fn taskbar_label_enforces_24_char_limit_on_mixed_unicode() {
        assert_eq!(Target::TaskbarLabel.limit(), Some(24));
        let mut state = TextState::default();
        let initial = "处理器😀内存占用率"; // 9 chars (10 UTF-16 units)
        state.replace(None, initial, false, None, Target::TaskbarLabel.limit());
        assert_eq!(state.snapshot, initial);

        let extra = "一二三四五六七八九十甲乙丙丁😀戊己庚"; // 18 chars
        state.replace(None, extra, false, None, Target::TaskbarLabel.limit());
        assert_eq!(state.snapshot.chars().count(), 24);
        assert_eq!(
            state.snapshot,
            "处理器😀内存占用率一二三四五六七八九十甲乙丙丁😀"
        );
        assert_eq!(state.selection, 26..26);
    }

    #[test]
    fn settings_targets_enforce_expected_limits() {
        assert_eq!(Target::SettingsUiScale.limit(), Some(3));
        assert_eq!(Target::SettingsFontSize.limit(), Some(2));
        assert_eq!(Target::SettingsHideRuleShow.limit(), Some(80));
        assert_eq!(Target::SettingsHideRuleHide.limit(), Some(80));
        assert_eq!(Target::SettingsSearch.limit(), None);
        assert_eq!(Target::SettingsFontSearch.limit(), None);
    }
}
