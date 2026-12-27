use super::{Monitor, column, columns, horizontal, label, surface::glyph_colored, theme};
use crate::services::{
    ServiceAction, ServiceItem, ServiceKey, ServiceMarks, ServiceScope, ServiceSnapshot,
    ServiceState, StartType, StartTypeChoice,
};
use gpui::{
    Bounds, ClipboardItem, Context, FontWeight, MouseButton, Pixels, Point, ScrollStrategy,
    UniformListScrollHandle, Window, div, prelude::*, px, rgb, rgba, uniform_list,
};
use std::{cell::Cell, cmp::Ordering, rc::Rc, sync::Arc, time::Instant};

pub(super) const NOTE_MAX_CHARS: usize = 80;
pub(super) const MENU_WIDTH: f32 = 232.;
pub(super) const COPY_SUBMENU_WIDTH: f32 = 216.;

pub(super) fn scaled_glyph(id: &str, size: f32, color: u32) -> gpui::Svg {
    glyph_colored(id, size * theme::ui_scale(), color)
}

pub(super) struct ServiceTip(pub String);

impl gpui::Render for ServiceTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette();
        div()
            .px(theme::spx(8.))
            .py(theme::spx(4.))
            .rounded_md()
            .border_1()
            .border_color(rgb(p.edge_strong))
            .bg(rgb(p.menu_bg))
            .shadow_sm()
            .when_some(theme::ui_font(), |d, f| d.font_family(f))
            .text_size(theme::fpx(11.))
            .text_color(rgb(p.ink))
            .child(self.0.clone())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ServiceSort {
    DisplayName,
    Name,
    Pid,
    State,
    StartType,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ServiceFilter {
    All,
    Running,
    Stopped,
}

#[derive(Clone, Debug)]
pub(super) struct ServiceContextMenu {
    pub key: ServiceKey,
    pub position: Point<Pixels>,
    pub column: usize,
    pub copy_open: bool,
}

#[derive(Clone, Debug)]
pub(super) struct DeleteModal {
    pub scope: ServiceScope,
    pub unit: String,
    pub display_name: String,
    pub fragment_path: Option<String>,
    pub running: bool,
    pub is_system_unit: bool,
}

#[derive(Clone, Debug)]
pub(super) struct NoteModal {
    pub key: ServiceKey,
    pub display_name: String,
    pub draft: String,
    pub had_note: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Toast {
    pub id: u64,
    pub text: String,
    pub is_error: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct VisibleCacheKey {
    snapshot_rev: u64,
    marks_rev: u64,
    filter: ServiceFilter,
    query: String,
    sort: ServiceSort,
    descending: bool,
    user_scope_label: String,
}

pub(super) struct ServicesUi {
    pub snapshot: Arc<ServiceSnapshot>,
    pub snapshot_rev: u64,
    pub marks: ServiceMarks,
    pub query: String,
    pub sort: ServiceSort,
    pub descending: bool,
    pub filter: ServiceFilter,
    pub selected: Option<ServiceKey>,
    pub scroll: UniformListScrollHandle,
    pub filter_menu_open: bool,
    pub filter_button_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub context_menu: Option<ServiceContextMenu>,
    pub delete_modal: Option<DeleteModal>,
    pub note_modal: Option<NoteModal>,
    pub busy: bool,
    pub refresh_in_flight: usize,
    pub refresh_seq: u64,
    pub toast: Option<Toast>,
    toast_seq: u64,
    pub last_refresh: Option<Instant>,
    cached_visible: Option<(VisibleCacheKey, Arc<VisibleServices>)>,
}

impl ServicesUi {
    pub fn new() -> Self {
        Self {
            snapshot: Arc::new(ServiceSnapshot::default()),
            snapshot_rev: 0,
            marks: ServiceMarks::load(),
            query: String::new(),
            sort: ServiceSort::DisplayName,
            descending: false,
            filter: ServiceFilter::All,
            selected: None,
            scroll: UniformListScrollHandle::new(),
            filter_menu_open: false,
            filter_button_bounds: Rc::new(Cell::new(Bounds::default())),
            context_menu: None,
            delete_modal: None,
            note_modal: None,
            busy: false,
            refresh_in_flight: 0,
            refresh_seq: 0,
            toast: None,
            toast_seq: 0,
            last_refresh: None,
            cached_visible: None,
        }
    }

    pub fn clear_transient(&mut self) {
        self.filter_menu_open = false;
        self.context_menu = None;
        self.delete_modal = None;
        self.note_modal = None;
    }

    pub(super) fn release_caches(&mut self) {
        self.snapshot = Arc::new(ServiceSnapshot::default());
        self.snapshot_rev = self.snapshot_rev.wrapping_add(1);
        self.refresh_seq = self.refresh_seq.wrapping_add(1);
        self.cached_visible = None;
        self.last_refresh = None;
    }

    pub fn next_toast_id(&mut self) -> u64 {
        self.toast_seq += 1;
        self.toast_seq
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct VisibleServiceRow {
    pub index: usize,
    pub pinned: bool,
    pub note: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct VisibleServices {
    pub rows: Vec<VisibleServiceRow>,
    pub last_pinned_index: Option<usize>,
}

pub(super) fn push_sanitized(buf: &mut String, input: &str, max_chars: Option<usize>) -> bool {
    let mut changed = false;
    let mut count = if max_chars.is_some() {
        buf.chars().count()
    } else {
        0
    };
    for ch in input.chars().filter(|c| !c.is_control()) {
        if let Some(limit) = max_chars
            && count >= limit
        {
            break;
        }
        buf.push(ch);
        count += 1;
        changed = true;
    }
    changed
}

pub(super) fn point_in_bounds(bounds: Bounds<Pixels>, pos: Point<Pixels>, pad: f32) -> bool {
    let p = px(pad);
    pos.x >= bounds.origin.x - p
        && pos.x <= bounds.origin.x + bounds.size.width + p
        && pos.y >= bounds.origin.y - p
        && pos.y <= bounds.origin.y + bounds.size.height + p
}

pub(super) fn column_widths(card_width: f32) -> [f32; 5] {
    [
        (card_width * 0.22).clamp(170., 300.),
        (card_width * 0.17).clamp(136., 230.),
        68.,
        118.,
        128.,
    ]
}

pub(super) fn column_at_x(pointer_x: f32, content_left: f32, widths: [f32; 5]) -> usize {
    let mut rel = pointer_x - content_left;
    if rel < 0. {
        return 0;
    }
    for (idx, w) in widths.into_iter().enumerate() {
        if rel < w {
            return idx;
        }
        rel -= w;
    }
    5
}

pub(super) fn cmp_ci(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

pub(super) fn visible_services(
    items: &[ServiceItem],
    marks: &ServiceMarks,
    filter: ServiceFilter,
    query: &str,
    sort: ServiceSort,
    descending: bool,
    services_l10n: &serde_json::Value,
) -> VisibleServices {
    let tokens: Vec<String> = query
        .trim()
        .to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let localized_user_scope = label(&services_l10n["scope"]["user"]).to_lowercase();

    let mut indices: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| match filter {
            ServiceFilter::All => true,
            ServiceFilter::Running => item.state.is_running(),
            ServiceFilter::Stopped => !item.state.is_running(),
        })
        .filter(|(_, item)| {
            if tokens.is_empty() {
                return true;
            }
            let display = item.display_name.to_lowercase();
            let unit = item.unit.to_lowercase();
            let desc = item.description.to_lowercase();
            let pid = (item.pid > 0).then(|| item.pid.to_string());
            let note = marks.note(&item.mark_key()).map(str::to_lowercase);
            tokens.iter().all(|tok| {
                let scope_match = match item.scope {
                    ServiceScope::User => {
                        matches!(tok.as_str(), "用户" | "user" | "用户服务")
                            || (localized_user_scope != "—" && tok.as_str() == localized_user_scope)
                    }
                    ServiceScope::System => {
                        matches!(tok.as_str(), "系统" | "system" | "系统服务")
                    }
                };
                scope_match
                    || display.contains(tok)
                    || unit.contains(tok)
                    || desc.contains(tok)
                    || pid.as_deref().is_some_and(|p| p.contains(tok))
                    || note.as_deref().is_some_and(|n| n.contains(tok))
            })
        })
        .map(|(i, _)| i)
        .collect();

    indices.sort_by(|&a, &b| {
        let (ia, ib) = (&items[a], &items[b]);
        let cmp = match sort {
            ServiceSort::DisplayName => cmp_ci(&ia.display_name, &ib.display_name),
            ServiceSort::Name => cmp_ci(&ia.unit, &ib.unit),
            ServiceSort::Pid => ia.pid.cmp(&ib.pid),
            ServiceSort::State => ia.state.sort_key().cmp(ib.state.sort_key()),
            ServiceSort::StartType => ia
                .start_type
                .map(StartType::sort_key)
                .cmp(&ib.start_type.map(StartType::sort_key)),
        };
        (if descending { cmp.reverse() } else { cmp })
            .then_with(|| ia.unit.cmp(&ib.unit))
            .then_with(|| ia.scope.cmp(&ib.scope))
    });

    indices.sort_by_key(|&i| !marks.is_pinned(&items[i].mark_key()));
    let last_pinned_index = indices
        .iter()
        .rposition(|&i| marks.is_pinned(&items[i].mark_key()));

    let rows = indices
        .into_iter()
        .map(|index| {
            let key = items[index].mark_key();
            VisibleServiceRow {
                index,
                pinned: marks.is_pinned(&key),
                note: marks.note(&key).map(str::to_owned),
            }
        })
        .collect();

    VisibleServices {
        rows,
        last_pinned_index,
    }
}

pub(super) fn service_column_titles(
    services_l10n: &serde_json::Value,
    common: &serde_json::Value,
    processes_l10n: &serde_json::Value,
) -> [String; 6] {
    [
        label(&services_l10n["column"]["display"]),
        label(&common["name"]),
        label(&processes_l10n["column"]["pid"]["label"]),
        label(&common["status"]),
        label(&services_l10n["column"]["startType"]),
        label(&services_l10n["column"]["description"]),
    ]
}

pub(super) fn state_label(services_l10n: &serde_json::Value, state: ServiceState) -> String {
    match state.locale_key() {
        Some(key) => label(&services_l10n["state"][key]),
        None => label(&services_l10n["state"]["failed"]),
    }
}

pub(super) fn state_color(state: ServiceState) -> u32 {
    let p = theme::palette();
    match state {
        ServiceState::Running => p.green,
        ServiceState::StartPending | ServiceState::StopPending => p.amber,
        ServiceState::Failed => p.red,
        ServiceState::Stopped => p.subtle,
    }
}

pub(super) fn start_type_label(
    services_l10n: &serde_json::Value,
    start_type: Option<StartType>,
) -> String {
    match start_type {
        Some(StartType::Auto) => label(&services_l10n["startType"]["auto"]),
        Some(StartType::Manual) => label(&services_l10n["startType"]["manual"]),
        Some(StartType::Static) => label(&services_l10n["startType"]["static"]),
        Some(StartType::Disabled) => label(&services_l10n["startType"]["disabled"]),
        None => "—".to_owned(),
    }
}

pub(super) fn cell_value(
    item: &ServiceItem,
    col: usize,
    services_l10n: &serde_json::Value,
) -> String {
    match col {
        0 => item.display_name.clone(),
        1 => item.unit.clone(),
        2 => {
            if item.pid > 0 {
                item.pid.to_string()
            } else {
                "—".to_owned()
            }
        }
        3 => state_label(services_l10n, item.state),
        4 => start_type_label(services_l10n, item.start_type),
        _ => {
            if item.description.is_empty() {
                "—".to_owned()
            } else {
                item.description.clone()
            }
        }
    }
}

pub(super) fn format_service_details(
    item: &ServiceItem,
    titles: &[String; 6],
    services_l10n: &serde_json::Value,
) -> String {
    let mut lines = Vec::new();
    for (col, title) in titles.iter().enumerate() {
        let val = cell_value(item, col, services_l10n);
        let trimmed = val.trim();
        if trimmed.is_empty() || trimmed == "—" {
            continue;
        }
        lines.push(format!("{title}：{trimmed}"));
    }
    if item.is_user() {
        lines.push(label(&services_l10n["scope"]["userLine"]));
    }
    lines.join("\n")
}

fn close_copy_hover(
    cx: &mut Context<Monitor>,
) -> impl Fn(&bool, &mut Window, &mut gpui::App) + 'static {
    cx.listener(|this, over: &bool, _, cx| {
        if *over
            && let Some(m) = &mut this.services_ui.context_menu
            && m.copy_open
        {
            m.copy_open = false;
            cx.notify();
        }
    })
}

pub(super) fn menu_divider() -> gpui::Div {
    let p = theme::palette();
    div()
        .h(px(1.))
        .my(theme::spx(4.))
        .mx(theme::spx(6.))
        .bg(rgb(p.edge))
}

pub(super) fn menu_item_shell(
    id: (&'static str, usize),
    enabled: bool,
    danger: bool,
) -> gpui::Stateful<gpui::Div> {
    let p = theme::palette();
    horizontal()
        .id(id)
        .h(theme::row_height(30.))
        .px(theme::spx(8.))
        .gap(theme::spx(8.))
        .rounded_md()
        .text_size(theme::fpx(12.5))
        .text_color(rgb(if !enabled {
            p.disabled
        } else if danger {
            p.red
        } else {
            p.ink
        }))
        .when(enabled, |d| {
            d.cursor_pointer().hover(move |h| h.bg(rgb(p.menu_hover)))
        })
}

impl Monitor {
    pub(super) fn visible_services(&mut self) -> Arc<VisibleServices> {
        let key = VisibleCacheKey {
            snapshot_rev: self.services_ui.snapshot_rev,
            marks_rev: self.services_ui.marks.rev(),
            filter: self.services_ui.filter,
            query: self.services_ui.query.clone(),
            sort: self.services_ui.sort,
            descending: self.services_ui.descending,
            user_scope_label: label(&self.services_l10n["scope"]["user"]).to_lowercase(),
        };
        if let Some((cached_key, cached_val)) = &self.services_ui.cached_visible
            && *cached_key == key
        {
            return Arc::clone(cached_val);
        }
        let computed = Arc::new(visible_services(
            &self.services_ui.snapshot.items,
            &self.services_ui.marks,
            self.services_ui.filter,
            &self.services_ui.query,
            self.services_ui.sort,
            self.services_ui.descending,
            &self.services_l10n,
        ));
        self.services_ui.cached_visible = Some((key, Arc::clone(&computed)));
        computed
    }

    pub(super) fn selected_visible_service(&mut self) -> Option<&ServiceItem> {
        let selected = self.services_ui.selected.clone()?;
        let visible = self.visible_services();
        let idx = visible
            .rows
            .iter()
            .map(|r| r.index)
            .find(|&i| self.services_ui.snapshot.items[i].key() == selected)?;
        Some(&self.services_ui.snapshot.items[idx])
    }

    pub(super) fn copy_service_display_name(&mut self, item: &ServiceItem, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(item.display_name.clone()));
        let msg = label(&self.actions_l10n["copied"])
            .replace("{what}", &label(&self.actions_l10n["copyWhat"]["name"]));
        self.show_toast(msg, false, cx);
    }

    pub(super) fn copy_service_details(&mut self, item: &ServiceItem, cx: &mut Context<Self>) {
        let titles = service_column_titles(&self.services_l10n, &self.common, &self.processes_l10n);
        let details = format_service_details(item, &titles, &self.services_l10n);
        cx.write_to_clipboard(ClipboardItem::new_string(details));
        let msg = label(&self.actions_l10n["copied"])
            .replace("{what}", &label(&self.processes_l10n["menu"]["details"]));
        self.show_toast(msg, false, cx);
    }

    pub(super) fn move_service_selection(
        &mut self,
        delta: isize,
        jump_end: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        let visible = self.visible_services();
        if visible.rows.is_empty() {
            return;
        }
        let len = visible.rows.len();
        let cur = self.services_ui.selected.as_ref().and_then(|key| {
            visible
                .rows
                .iter()
                .position(|r| self.services_ui.snapshot.items[r.index].key() == *key)
        });
        let next = match jump_end {
            Some(false) => 0,
            Some(true) => len - 1,
            None => match cur {
                Some(idx) => (idx as isize + delta).clamp(0, (len - 1) as isize) as usize,
                None => {
                    if delta < 0 {
                        len - 1
                    } else {
                        0
                    }
                }
            },
        };
        let key = self.services_ui.snapshot.items[visible.rows[next].index].key();
        self.services_ui.selected = Some(key);
        self.services_ui
            .scroll
            .scroll_to_item(next, ScrollStrategy::Nearest);
        cx.notify();
    }

    pub(super) fn services_page(&mut self, cx: &mut Context<Self>, width: f32) -> gpui::Div {
        let p = theme::palette();
        let card_width = (width - 28.).max(320.);
        let widths = column_widths(card_width);
        let titles = service_column_titles(&self.services_l10n, &self.common, &self.processes_l10n);
        let snap = self.services_ui.snapshot.clone();
        let visible = self.visible_services();

        let filter_active = self.services_ui.filter != ServiceFilter::All;
        let filter_tip = label(&self.common["filterColumn"]).replace("{column}", &titles[3]);
        let filter_bounds = self.services_ui.filter_button_bounds.clone();

        let sort_cols = [
            Some(ServiceSort::DisplayName),
            Some(ServiceSort::Name),
            Some(ServiceSort::Pid),
            Some(ServiceSort::State),
            Some(ServiceSort::StartType),
            None,
        ];

        let table_left = Rc::new(Cell::new(25.0_f32));
        let table_left_cap = table_left.clone();

        let mut header = horizontal()
            .relative()
            .h(theme::row_height(36.))
            .flex_shrink_0()
            .px(theme::spx(10.))
            .bg(rgb(p.table_header_bg))
            .border_b_1()
            .border_color(rgb(p.edge))
            .text_size(theme::fpx(12.))
            .text_color(rgb(p.muted))
            .child(
                gpui::canvas(
                    move |bounds, _, _| {
                        table_left_cap.set(f32::from(bounds.origin.x) + f32::from(theme::spx(10.)))
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );

        for (col_idx, title) in titles.iter().enumerate() {
            let sort_kind = sort_cols[col_idx];
            let active = sort_kind.is_some_and(|s| s == self.services_ui.sort);
            let indicator = if active {
                if self.services_ui.descending {
                    " ⌄"
                } else {
                    " ⌃"
                }
            } else {
                ""
            };
            let cell_title = format!("{title}{indicator}");

            let mut cell = horizontal()
                .id(("svc-col", col_idx))
                .h_full()
                .when(col_idx == 2, |d| d.pr(theme::spx(14.)).justify_end())
                .when(col_idx == 5, |d| {
                    d.flex_1().min_w(px(100.)).pr(theme::spx(12.))
                })
                .when(col_idx != 2 && col_idx != 5, |d| d.pr(theme::spx(8.)))
                .gap(theme::spx(4.))
                .when(col_idx < 5, |d| d.w(px(widths[col_idx])).flex_shrink_0())
                .when(active, |d| d.text_color(rgb(p.ink)))
                .when_some(sort_kind, |d, sort| {
                    d.cursor_pointer()
                        .hover(move |h| h.bg(rgb(p.surface_hover)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.services_ui.sort == sort {
                                this.services_ui.descending = !this.services_ui.descending;
                            } else {
                                this.services_ui.sort = sort;
                                this.services_ui.descending = sort == ServiceSort::Pid;
                            }
                            this.services_ui.filter_menu_open = false;
                            this.services_ui.context_menu = None;
                            this.services_ui
                                .scroll
                                .scroll_to_item(0, ScrollStrategy::Top);
                            cx.notify();
                        }))
                });

            if col_idx == 3 {
                let bounds_cell = filter_bounds.clone();
                let tip = filter_tip.clone();
                cell = cell
                    .child(div().flex_1().truncate().child(cell_title))
                    .child(
                        horizontal()
                            .id("svc-status-filter")
                            .relative()
                            .justify_center()
                            .size(theme::spx(22.))
                            .rounded(theme::spx(4.))
                            .cursor_pointer()
                            .when(filter_active, |d| d.bg(rgba(p.blue_soft_rgba)))
                            .hover(move |h| h.bg(rgb(p.surface_muted)))
                            .when(!self.services_ui.filter_menu_open, |d| {
                                d.tooltip(move |_, cx| cx.new(|_| ServiceTip(tip.clone())).into())
                            })
                            .child(
                                gpui::canvas(move |b, _, _| bounds_cell.set(b), |_, _, _, _| {})
                                    .absolute()
                                    .inset_0(),
                            )
                            .child(if filter_active {
                                scaled_glyph("filter_funnel", 13., p.blue)
                            } else {
                                scaled_glyph("chevron_down", 13., p.muted)
                            })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.services_ui.filter_menu_open =
                                    !this.services_ui.filter_menu_open;
                                this.services_ui.context_menu = None;
                                cx.notify();
                            })),
                    );
            } else {
                cell = cell.child(div().truncate().child(cell_title));
            }
            header = header.child(cell);
        }

        let body = if visible.rows.is_empty() {
            let empty_view = if !snap.loaded {
                div()
                    .p(theme::spx(20.))
                    .text_size(theme::fpx(13.))
                    .text_color(rgb(p.muted))
                    .child(label(&self.services_l10n["loading"]))
            } else if let Some(err) = &snap.error {
                div()
                    .p(theme::spx(20.))
                    .text_size(theme::fpx(13.))
                    .text_color(rgb(p.red))
                    .child(err.clone())
            } else {
                let has_filter = self.services_ui.filter != ServiceFilter::All
                    || !self.services_ui.query.trim().is_empty();
                horizontal()
                    .p(theme::spx(20.))
                    .gap(theme::spx(12.))
                    .child(
                        div()
                            .text_size(theme::fpx(13.))
                            .text_color(rgb(p.muted))
                            .child(label(&self.services_l10n["noMatch"])),
                    )
                    .when(has_filter, |d| {
                        d.child(
                            div()
                                .id("svc-clear-filter")
                                .cursor_pointer()
                                .px(theme::spx(8.))
                                .py(theme::spx(4.))
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(p.edge))
                                .bg(rgb(p.card))
                                .text_size(theme::fpx(12.))
                                .text_color(rgb(p.blue))
                                .hover(move |h| h.bg(rgb(p.row_hover)))
                                .child(label(&self.services_l10n["clearFilter"]))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.services_ui.filter = ServiceFilter::All;
                                    this.services_ui.query.clear();
                                    this.services_ui
                                        .scroll
                                        .scroll_to_item(0, ScrollStrategy::Top);
                                    cx.notify();
                                })),
                        )
                    })
            };
            div().flex_1().min_h_0().child(empty_view)
        } else {
            let view = cx.entity().downgrade();
            let total_visible = visible.rows.len();
            let selected = self.services_ui.selected.clone();
            let l10n = self.services_l10n;
            let snap_items = snap.clone();
            let table_left_list = table_left.clone();

            let list = uniform_list("services", total_visible, move |range, _, _| {
                range
                    .map(|row_idx| {
                        let row = &visible.rows[row_idx];
                        let item = &snap_items.items[row.index];
                        let item_key = item.key();
                        let is_user = item.is_user();
                        let unit = item.unit.clone();
                        let pid = item.pid;
                        let is_selected = selected.as_ref() == Some(&item_key);
                        let is_pinned = row.pinned;
                        let note = row.note.clone();
                        let show_pin_sep = visible.last_pinned_index == Some(row_idx)
                            && row_idx + 1 < total_visible;

                        let st_label = state_label(&l10n, item.state);
                        let st_color = state_color(item.state);
                        let start_label = start_type_label(&l10n, item.start_type);
                        let start_color = match item.start_type {
                            Some(StartType::Disabled) => p.amber,
                            Some(StartType::Auto) => p.ink,
                            Some(StartType::Manual | StartType::Static) | None => p.muted,
                        };
                        let pid_text = if pid > 0 {
                            pid.to_string()
                        } else {
                            String::new()
                        };
                        let desc_text = item.description.clone();

                        let left_view = view.clone();
                        let right_view = view.clone();
                        let row_table_left = table_left_list.clone();
                        let left_key = item_key.clone();
                        let right_key = item_key;
                        let note_max_w = (widths[0] * 0.42).clamp(64., 120.);

                        horizontal()
                            .id(("svc-row", row.index))
                            .relative()
                            .h(theme::row_height(30.))
                            .w_full()
                            .px(theme::spx(10.))
                            .text_size(theme::fpx(13.))
                            .cursor_pointer()
                            .when(is_selected, |d| d.bg(rgb(p.row_selected)))
                            .when(!is_selected, |d| d.hover(move |h| h.bg(rgb(p.row_hover))))
                            .when(show_pin_sep, |d| {
                                d.border_b_1().border_color(rgb(p.edge_strong))
                            })
                            .when(is_selected, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top_0()
                                        .bottom_0()
                                        .w(theme::spx(3.))
                                        .bg(rgb(p.blue)),
                                )
                            })
                            .child(
                                horizontal()
                                    .w(px(widths[0]))
                                    .flex_shrink_0()
                                    .pr(theme::spx(8.))
                                    .gap(theme::spx(6.))
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .min_w_0()
                                            .flex_shrink(1.)
                                            .truncate()
                                            .text_color(rgb(p.ink))
                                            .child(item.display_name.clone()),
                                    )
                                    .when(is_user, |d| {
                                        d.child(
                                            horizontal()
                                                .flex_shrink_0()
                                                .h(theme::fpx(18.))
                                                .px(theme::spx(5.))
                                                .rounded(theme::spx(4.))
                                                .bg(rgb(p.badge_neutral_bg))
                                                .text_size(theme::fpx(10.))
                                                .line_height(theme::fpx(18.))
                                                .text_color(rgb(p.badge_neutral_fg))
                                                .child(label(&l10n["scope"]["user"])),
                                        )
                                    })
                                    .when_some(note, |d, note_text| {
                                        d.child(
                                            horizontal()
                                                .h(theme::fpx(20.))
                                                .px(theme::spx(6.))
                                                .gap(theme::spx(4.))
                                                .rounded(theme::spx(4.))
                                                .bg(rgb(p.badge_info_bg))
                                                .text_color(rgb(p.badge_info_fg))
                                                .text_size(theme::fpx(11.))
                                                .max_w(px(note_max_w))
                                                .min_w_0()
                                                .flex_shrink(1.)
                                                .child(div().flex_shrink_0().child(scaled_glyph(
                                                    "note",
                                                    11.,
                                                    p.badge_info_fg,
                                                )))
                                                .child(div().min_w_0().truncate().child(note_text)),
                                        )
                                    })
                                    .when(is_pinned, |d| {
                                        d.child(
                                            div()
                                                .ml_auto()
                                                .flex_shrink_0()
                                                .child(scaled_glyph("pin", 12., p.muted)),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .w(px(widths[1]))
                                    .flex_shrink_0()
                                    .pr(theme::spx(8.))
                                    .truncate()
                                    .text_color(rgb(p.muted))
                                    .child(unit),
                            )
                            .child(
                                div()
                                    .w(px(widths[2]))
                                    .flex_shrink_0()
                                    .pr(theme::spx(14.))
                                    .text_right()
                                    .text_color(rgb(p.muted))
                                    .child(pid_text),
                            )
                            .child(
                                horizontal()
                                    .w(px(widths[3]))
                                    .flex_shrink_0()
                                    .pr(theme::spx(8.))
                                    .gap(theme::spx(7.))
                                    .child(
                                        div()
                                            .size(theme::spx(7.))
                                            .rounded_full()
                                            .flex_shrink_0()
                                            .bg(rgb(st_color)),
                                    )
                                    .child(div().truncate().text_color(rgb(p.ink)).child(st_label)),
                            )
                            .child(
                                div()
                                    .w(px(widths[4]))
                                    .flex_shrink_0()
                                    .pr(theme::spx(8.))
                                    .truncate()
                                    .text_color(rgb(start_color))
                                    .child(start_label),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(100.))
                                    .pr(theme::spx(12.))
                                    .truncate()
                                    .text_color(rgb(p.muted))
                                    .child(desc_text),
                            )
                            .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                                let _ = left_view.update(cx, |this, cx| {
                                    this.search = false;
                                    this.services_ui.filter_menu_open = false;
                                    this.services_ui.context_menu = None;
                                    this.services_ui.selected = Some(left_key.clone());
                                    if event.click_count >= 2 && pid > 0 {
                                        this.reveal_process(pid, cx);
                                    } else {
                                        cx.notify();
                                    }
                                });
                            })
                            .on_mouse_down(MouseButton::Right, move |event, _, cx| {
                                let col = column_at_x(
                                    f32::from(event.position.x),
                                    row_table_left.get(),
                                    widths,
                                );
                                let pos = event.position;
                                let _ = right_view.update(cx, |this, cx| {
                                    this.search = false;
                                    this.services_ui.filter_menu_open = false;
                                    this.services_ui.selected = Some(right_key.clone());
                                    this.services_ui.context_menu = Some(ServiceContextMenu {
                                        key: right_key.clone(),
                                        position: pos,
                                        column: col,
                                        copy_open: false,
                                    });
                                    cx.notify();
                                });
                            })
                    })
                    .collect()
            })
            .track_scroll(&self.services_ui.scroll)
            .w_full()
            .flex_1();

            div()
                .flex()
                .relative()
                .flex_1()
                .min_h_0()
                .child(list)
                .child(columns::scrollbar_with_id(
                    "services-scrollbar",
                    self.services_ui.scroll.clone(),
                ))
        };

        let summary_text = label(&self.services_l10n["summary"])
            .replace("{running}", &snap.running.to_string())
            .replace("{total}", &snap.total.to_string());

        let card_footer = horizontal()
            .h(theme::row_height(32.))
            .flex_shrink_0()
            .px(theme::spx(12.))
            .justify_between()
            .border_t_1()
            .border_color(rgb(p.edge))
            .text_size(theme::fpx(12.))
            .text_color(rgb(p.muted))
            .child(summary_text)
            .child(label(&self.services_l10n["manageHint"]));

        column()
            .flex_1()
            .min_h_0()
            .border_1()
            .border_color(rgb(p.edge))
            .rounded_lg()
            .overflow_hidden()
            .bg(rgba(p.card_subtle_rgba))
            .child(header)
            .child(body)
            .child(card_footer)
    }

    pub(super) fn service_filter_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme::palette();
        let viewport = window.viewport_size();
        let bounds = self.services_ui.filter_button_bounds.get();
        let scale = theme::ui_scale().max(theme::font_ratio());
        let menu_w = px(140. * scale);
        let row_h = f32::from(theme::row_height(30.));
        let est_h = px(3. * row_h + 16. * theme::ui_scale());
        let left = (bounds.right() - menu_w)
            .min(viewport.width - menu_w - px(14.))
            .max(px(14.));
        let top = if bounds.bottom() + px(4.) + est_h <= viewport.height - px(14.) {
            bounds.bottom() + px(4.)
        } else {
            (bounds.top() - est_h - px(4.)).max(px(14.))
        };

        let options = [
            (
                ServiceFilter::All,
                label(&self.services_l10n["filter"]["all"]),
            ),
            (
                ServiceFilter::Running,
                label(&self.services_l10n["filter"]["running"]),
            ),
            (
                ServiceFilter::Stopped,
                label(&self.services_l10n["filter"]["stopped"]),
            ),
        ];

        column()
            .id("svc-filter-menu")
            .absolute()
            .top(top)
            .left(left)
            .w(menu_w)
            .p(theme::spx(4.))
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
                    this.services_ui.filter_menu_open = false;
                    cx.notify();
                }),
            )
            .children(options.into_iter().enumerate().map(|(i, (opt, title))| {
                let checked = self.services_ui.filter == opt;
                horizontal()
                    .id(("svc-filter-opt", i))
                    .h(theme::row_height(30.))
                    .px(theme::spx(8.))
                    .gap(theme::spx(8.))
                    .rounded_md()
                    .cursor_pointer()
                    .hover(move |h| h.bg(rgb(p.menu_hover)))
                    .child(
                        div()
                            .w(theme::spx(16.))
                            .flex()
                            .justify_center()
                            .when(checked, |d| d.child(scaled_glyph("check", 14., p.blue))),
                    )
                    .child(
                        div()
                            .text_size(theme::fpx(12.5))
                            .text_color(rgb(if checked { p.blue } else { p.ink }))
                            .child(title),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.services_ui.filter = opt;
                        this.services_ui.filter_menu_open = false;
                        this.services_ui
                            .scroll
                            .scroll_to_item(0, ScrollStrategy::Top);
                        cx.notify();
                    }))
            }))
    }

    pub(super) fn service_context_menu(
        &self,
        menu: ServiceContextMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let Some(item) = self
            .services_ui
            .snapshot
            .items
            .iter()
            .find(|it| it.key() == menu.key)
            .cloned()
        else {
            return div().into_any_element();
        };

        let p = theme::palette();
        let viewport = window.viewport_size();
        let vw = f32::from(viewport.width);
        let vh = f32::from(viewport.height);

        let mark_key = item.mark_key();
        let is_pinned = self.services_ui.marks.is_pinned(&mark_key);
        let existing_note = self.services_ui.marks.note(&mark_key).map(str::to_owned);
        let has_note = existing_note.is_some();

        let scale = theme::ui_scale().max(theme::font_ratio());
        let ui_scale = theme::ui_scale();
        let menu_w = MENU_WIDTH * scale;
        let sub_w = COPY_SUBMENU_WIDTH * scale;
        let row_h = f32::from(theme::row_height(30.));
        let div_h = 9. * ui_scale;
        let item_count = if has_note { 13 } else { 12 };
        let est_h = item_count as f32 * row_h + 4. * div_h + 10. * ui_scale;
        let left = f32::from(menu.position.x).min(vw - menu_w - 14.).max(14.);
        let top = f32::from(menu.position.y).min(vh - est_h - 14.).max(14.);

        let busy = self.services_ui.busy;
        let can_start = !busy && item.can_perform_start();
        let can_stop = !busy && item.can_perform_stop();
        let can_restart = !busy && item.can_perform_restart();
        let can_auto = !busy && item.can_set_auto();
        let can_manual = !busy && item.start_type != Some(StartType::Static);
        let can_disabled = !busy;
        let can_go_to = item.pid > 0;
        let file_loc = item.file_location().map(str::to_owned);
        let can_open_loc = file_loc.is_some();
        let can_delete = !busy && item.deletable_path.is_some();
        let unit_file_state = item.unit_file_state.clone();
        let deletable_path = item.deletable_path.clone();

        let titles = service_column_titles(&self.services_l10n, &self.common, &self.processes_l10n);
        let col_cell = if menu.column > 0 {
            let val = cell_value(&item, menu.column, &self.services_l10n);
            let trimmed = val.trim().to_owned();
            if !trimmed.is_empty() && trimmed != "—" {
                Some((titles[menu.column].clone(), trimmed))
            } else {
                None
            }
        } else {
            None
        };

        let main_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let sub_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));

        let mut panel = column()
            .id("svc-context-menu")
            .absolute()
            .top(px(top))
            .left(px(left))
            .w(px(menu_w))
            .p(theme::spx(4.))
            .occlude()
            .bg(rgb(p.menu_bg))
            .border_1()
            .border_color(rgb(p.edge_strong))
            .rounded_lg()
            .shadow_md()
            .child({
                let mb = main_bounds.clone();
                gpui::canvas(move |b, _, _| mb.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0()
            })
            .on_mouse_down_out({
                let sb = sub_bounds.clone();
                let copy_open = menu.copy_open;
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    if copy_open && point_in_bounds(sb.get(), event.position, 2.) {
                        return;
                    }
                    this.services_ui.context_menu = None;
                    cx.notify();
                })
            });

        // 1..3: Start, Stop, Restart
        for (idx, (icon, text, enabled, action)) in [
            (
                "play",
                label(&self.common["start"]),
                can_start,
                ServiceAction::Start,
            ),
            (
                "stop",
                label(&self.common["stop"]),
                can_stop,
                ServiceAction::Stop,
            ),
            (
                "restart",
                label(&self.common["restart"]),
                can_restart,
                ServiceAction::Restart,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let scope = item.scope;
            let unit = item.unit.clone();
            let disp = item.display_name.clone();
            let mut row = menu_item_shell(("svc-ctx", idx), enabled, false)
                .on_hover(close_copy_hover(cx))
                .child(scaled_glyph(
                    icon,
                    14.,
                    if enabled { p.ink } else { p.disabled },
                ))
                .child(div().flex_1().child(text));
            if enabled {
                row = row.on_click(cx.listener(move |this, _, _, cx| {
                    this.services_ui.context_menu = None;
                    this.run_service_control(scope, unit.clone(), disp.clone(), action, cx);
                }));
            }
            panel = panel.child(row);
        }

        panel = panel.child(menu_divider());

        // 4..6: Start types
        for (idx, (type_key, choice, target_variant, enabled)) in [
            ("auto", StartTypeChoice::Auto, StartType::Auto, can_auto),
            (
                "manual",
                StartTypeChoice::Manual,
                StartType::Manual,
                can_manual,
            ),
            (
                "disabled",
                StartTypeChoice::Disabled,
                StartType::Disabled,
                can_disabled,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let checked = item.start_type == Some(target_variant);
            let title = label(&self.services_l10n["menu"]["startType"])
                .replace("{type}", &label(&self.services_l10n["startType"][type_key]));
            let scope = item.scope;
            let unit = item.unit.clone();
            let disp = item.display_name.clone();
            let ufs = unit_file_state.clone();
            let current_st = item.start_type;
            let mut row = menu_item_shell(("svc-ctx", 10 + idx), enabled, false)
                .on_hover(close_copy_hover(cx))
                .child(
                    div()
                        .w(theme::spx(14.))
                        .flex()
                        .justify_center()
                        .when(checked, |d| {
                            d.child(scaled_glyph(
                                "check",
                                13.,
                                if enabled { p.blue } else { p.disabled },
                            ))
                        }),
                )
                .child(div().flex_1().child(title));
            if enabled {
                row = row.on_click(cx.listener(move |this, _, _, cx| {
                    this.services_ui.context_menu = None;
                    if current_st != Some(target_variant) {
                        this.run_service_start_type(
                            scope,
                            unit.clone(),
                            disp.clone(),
                            ufs.clone(),
                            current_st,
                            choice,
                            cx,
                        );
                    } else {
                        cx.notify();
                    }
                }));
            }
            panel = panel.child(row);
        }

        panel = panel.child(menu_divider());

        // 7: Go to process
        {
            let pid = item.pid;
            let mut row = menu_item_shell(("svc-ctx", 20), can_go_to, false)
                .on_hover(close_copy_hover(cx))
                .child(scaled_glyph(
                    "go_to",
                    14.,
                    if can_go_to { p.ink } else { p.disabled },
                ))
                .child(div().flex_1().child(label(&self.common["goToProcess"])));
            if can_go_to {
                row = row.on_click(cx.listener(move |this, _, _, cx| {
                    this.services_ui.context_menu = None;
                    this.reveal_process(pid, cx);
                }));
            }
            panel = panel.child(row);
        }

        // 8: Open file location
        {
            let mut row = menu_item_shell(("svc-ctx", 21), can_open_loc, false)
                .on_hover(close_copy_hover(cx))
                .child(scaled_glyph(
                    "folder",
                    14.,
                    if can_open_loc { p.ink } else { p.disabled },
                ))
                .child(
                    div()
                        .flex_1()
                        .child(label(&self.common["openFileLocation"])),
                );
            if let Some(path) = file_loc {
                row = row.on_click(cx.listener(move |this, _, _, cx| {
                    this.services_ui.context_menu = None;
                    this.run_open_file_location(path.clone(), cx);
                }));
            }
            panel = panel.child(row);
        }

        // 9: Copy submenu trigger
        {
            let copy_row = menu_item_shell(("svc-ctx", 22), true, false)
                .when(menu.copy_open, |d| d.bg(rgb(p.menu_hover)))
                .child(scaled_glyph("copy", 14., p.ink))
                .child(div().flex_1().child(label(&self.common["edit"]["copy"])))
                .child(scaled_glyph("chevron_right", 13., p.muted))
                .on_hover(cx.listener(|this, over: &bool, _, cx| {
                    if *over
                        && let Some(m) = &mut this.services_ui.context_menu
                        && !m.copy_open
                    {
                        m.copy_open = true;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(m) = &mut this.services_ui.context_menu {
                        m.copy_open = true;
                        cx.notify();
                    }
                }));
            panel = panel.child(copy_row);
        }

        panel = panel.child(menu_divider());

        // 10: Delete
        {
            let mut row = menu_item_shell(("svc-ctx", 30), can_delete, true)
                .on_hover(close_copy_hover(cx))
                .child(scaled_glyph(
                    "trash",
                    14.,
                    if can_delete { p.red } else { p.disabled },
                ))
                .child(div().flex_1().child(label(&self.common["delete"])));
            if can_delete {
                let del_item = item.clone();
                let del_path = deletable_path.clone();
                row = row.on_click(cx.listener(move |this, _, _, cx| {
                    this.services_ui.context_menu = None;
                    this.services_ui.delete_modal = Some(DeleteModal {
                        scope: del_item.scope,
                        unit: del_item.unit.clone(),
                        display_name: del_item.display_name.clone(),
                        fragment_path: del_path.clone(),
                        running: del_item.state.is_running() || del_item.state.is_pending(),
                        is_system_unit: del_item.is_system_unit,
                    });
                    cx.notify();
                }));
            }
            panel = panel.child(row);
        }

        panel = panel.child(menu_divider());

        // 11: Pin / Unpin
        {
            let pin_key = mark_key.clone();
            let row = menu_item_shell(("svc-ctx", 40), true, false)
                .child(scaled_glyph(
                    if is_pinned { "unpin" } else { "pin" },
                    14.,
                    p.ink,
                ))
                .child(div().flex_1().child(label(
                    &self.common["marks"][if is_pinned { "unpin" } else { "pin" }],
                )))
                .on_hover(close_copy_hover(cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.services_ui.context_menu = None;
                    if let Err(err) = this.services_ui.marks.toggle_pin(&pin_key) {
                        this.show_toast(err, true, cx);
                    } else {
                        cx.notify();
                    }
                }));
            panel = panel.child(row);
        }

        // 12: Add / Edit note
        {
            let note_key = item.key();
            let note_disp = item.display_name.clone();
            let draft = existing_note.unwrap_or_default();
            let row = menu_item_shell(("svc-ctx", 41), true, false)
                .child(scaled_glyph("note", 14., p.ink))
                .child(div().flex_1().child(label(
                    &self.common["marks"][if has_note { "editNote" } else { "addNote" }],
                )))
                .on_hover(close_copy_hover(cx))
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.services_ui.context_menu = None;
                    this.focus.focus(w, cx);
                    this.text_input = Default::default();
                    this.services_ui.note_modal = Some(NoteModal {
                        key: note_key.clone(),
                        display_name: note_disp.clone(),
                        draft: draft.clone(),
                        had_note: has_note,
                    });
                    cx.notify();
                }));
            panel = panel.child(row);
        }

        // 13: Delete note (only when note exists)
        if has_note {
            let del_note_key = mark_key;
            let row = menu_item_shell(("svc-ctx", 42), true, false)
                .child(scaled_glyph("trash", 14., p.ink))
                .child(
                    div()
                        .flex_1()
                        .child(label(&self.common["marks"]["deleteNote"])),
                )
                .on_hover(close_copy_hover(cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.services_ui.context_menu = None;
                    if let Err(err) = this.services_ui.marks.delete_note(&del_note_key) {
                        this.show_toast(err, true, cx);
                    } else {
                        cx.notify();
                    }
                }));
            panel = panel.child(row);
        }

        if !menu.copy_open {
            return panel.into_any_element();
        }

        let copy_item_top = top + 4. * ui_scale + 8. * row_h + 2. * div_h;
        let sub_count = if col_cell.is_some() { 4 } else { 3 };
        let sub_h = sub_count as f32 * row_h + div_h + 10. * ui_scale;
        let sub_left = if left + menu_w + 4. + sub_w <= vw - 14. {
            left + menu_w + 4.
        } else {
            (left - sub_w - 4.).max(14.)
        };
        let sub_top = copy_item_top.min(vh - sub_h - 14.).max(14.);

        let mut submenu = column()
            .id("svc-copy-submenu")
            .absolute()
            .top(px(sub_top))
            .left(px(sub_left))
            .w(px(sub_w))
            .p(theme::spx(4.))
            .occlude()
            .bg(rgb(p.menu_bg))
            .border_1()
            .border_color(rgb(p.edge_strong))
            .rounded_lg()
            .shadow_md()
            .child({
                let sb = sub_bounds.clone();
                gpui::canvas(move |b, _, _| sb.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0()
            })
            .on_mouse_down_out({
                let mb = main_bounds;
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    if point_in_bounds(mb.get(), event.position, 2.) {
                        return;
                    }
                    this.services_ui.context_menu = None;
                    cx.notify();
                })
            });

        // Submenu item 1: unit name
        {
            let unit_copy = item.unit.clone();
            submenu = submenu.child(
                menu_item_shell(("svc-copy", 0), true, false)
                    .child(div().flex_1().child(label(&self.common["name"])))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.services_ui.context_menu = None;
                        cx.write_to_clipboard(ClipboardItem::new_string(unit_copy.clone()));
                        let msg = label(&this.actions_l10n["copied"])
                            .replace("{what}", &label(&this.services_l10n["copied"]["name"]));
                        this.show_toast(msg, false, cx);
                    })),
            );
        }

        // Submenu item 2: display name (Ctrl+C)
        {
            let item_clone = item.clone();
            submenu = submenu.child(
                menu_item_shell(("svc-copy", 1), true, false)
                    .child(
                        div()
                            .flex_1()
                            .child(label(&self.services_l10n["column"]["display"])),
                    )
                    .child(
                        div()
                            .text_size(theme::fpx(11.))
                            .text_color(rgb(p.muted))
                            .child("Ctrl+C"),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.services_ui.context_menu = None;
                        this.copy_service_display_name(&item_clone, cx);
                    })),
            );
        }

        // Submenu item 3: clicked column (if col > 0 and non-empty / != "—")
        if let Some((col_title, col_val)) = col_cell {
            let item_label =
                label(&self.processes_l10n["menu"]["copyColumn"]).replace("{column}", &col_title);
            submenu = submenu.child(
                menu_item_shell(("svc-copy", 2), true, false)
                    .child(div().flex_1().truncate().child(item_label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.services_ui.context_menu = None;
                        cx.write_to_clipboard(ClipboardItem::new_string(col_val.clone()));
                        let what = label(&this.processes_l10n["menu"]["columnWhat"])
                            .replace("{column}", &col_title);
                        let msg = label(&this.actions_l10n["copied"]).replace("{what}", &what);
                        this.show_toast(msg, false, cx);
                    })),
            );
        }

        submenu = submenu.child(menu_divider());

        // Submenu item 5: Details (Ctrl+Shift+C)
        {
            let item_clone = item;
            submenu = submenu.child(
                menu_item_shell(("svc-copy", 3), true, false)
                    .child(
                        div()
                            .flex_1()
                            .child(label(&self.processes_l10n["menu"]["details"])),
                    )
                    .child(
                        div()
                            .text_size(theme::fpx(11.))
                            .text_color(rgb(p.muted))
                            .child("Ctrl+Shift+C"),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.services_ui.context_menu = None;
                        this.copy_service_details(&item_clone, cx);
                    })),
            );
        }

        div()
            .absolute()
            .inset_0()
            .child(panel)
            .child(submenu)
            .into_any_element()
    }

    pub(super) fn service_delete_modal(
        &self,
        modal: DeleteModal,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme::palette();
        let title = if modal.scope == ServiceScope::User {
            label(&self.services_l10n["delete"]["userTitle"]).replace("{name}", &modal.display_name)
        } else {
            label(&self.services_l10n["delete"]["title"]).replace("{name}", &modal.display_name)
        };
        let body = label(&self.services_l10n["delete"]["body"]).replace("{service}", &modal.unit);

        div()
            .id("svc-delete-backdrop")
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
                    if !this.services_ui.busy {
                        this.services_ui.delete_modal = None;
                        cx.notify();
                    }
                }),
            )
            .child(
                column()
                    .id("svc-delete-modal")
                    .w(theme::spx(430.))
                    .p(theme::spx(20.))
                    .gap(theme::spx(12.))
                    .rounded_xl()
                    .bg(rgb(p.card))
                    .border_1()
                    .border_color(rgb(p.edge_strong))
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .text_size(theme::fpx(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.ink))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(theme::fpx(13.))
                            .text_color(rgb(p.muted))
                            .child(body),
                    )
                    .when_some(modal.fragment_path.clone(), |d, path| {
                        d.child(
                            div()
                                .px(theme::spx(10.))
                                .py(theme::spx(6.))
                                .rounded_md()
                                .bg(rgb(p.panel))
                                .border_1()
                                .border_color(rgb(p.edge))
                                .font_family(theme::mono_font())
                                .text_size(theme::fpx(12.))
                                .text_color(rgb(p.muted))
                                .child(path),
                        )
                    })
                    .when(modal.running, |d| {
                        d.child(
                            div()
                                .p(theme::spx(12.))
                                .rounded_md()
                                .bg(rgb(p.amber_bg))
                                .border_1()
                                .border_color(rgb(p.amber_edge))
                                .text_size(theme::fpx(12.))
                                .text_color(rgb(p.amber))
                                .child(label(&self.services_l10n["delete"]["runningHint"])),
                        )
                    })
                    .when(modal.is_system_unit, |d| {
                        d.child(
                            div()
                                .p(theme::spx(12.))
                                .rounded_md()
                                .bg(rgb(p.red_bg))
                                .border_1()
                                .border_color(rgb(p.red_edge))
                                .text_size(theme::fpx(12.))
                                .text_color(rgb(p.red))
                                .child(label(&self.services_l10n["delete"]["systemHint"])),
                        )
                    })
                    .child(
                        horizontal()
                            .justify_end()
                            .gap(theme::spx(8.))
                            .mt(theme::spx(8.))
                            .child(
                                div()
                                    .id("svc-delete-cancel")
                                    .px(theme::spx(12.))
                                    .py(theme::spx(6.))
                                    .rounded_md()
                                    .border_1()
                                    .border_color(rgb(p.edge))
                                    .bg(rgb(p.card))
                                    .text_color(rgb(p.ink))
                                    .cursor_pointer()
                                    .hover(move |h| h.bg(rgb(p.surface_hover)))
                                    .text_size(theme::fpx(12.5))
                                    .child(label(&self.common["cancel"]))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.services_ui.delete_modal = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id("svc-delete-confirm")
                                    .px(theme::spx(12.))
                                    .py(theme::spx(6.))
                                    .rounded_md()
                                    .bg(rgb(p.red))
                                    .text_color(rgb(p.on_accent))
                                    .cursor_pointer()
                                    .hover(move |h| h.opacity(0.88))
                                    .text_size(theme::fpx(12.5))
                                    .child(label(&self.common["delete"]))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.services_ui.delete_modal = None;
                                        this.run_service_delete(
                                            modal.scope,
                                            modal.unit.clone(),
                                            modal.display_name.clone(),
                                            modal.fragment_path.clone(),
                                            cx,
                                        );
                                    })),
                            ),
                    ),
            )
    }

    pub(super) fn service_note_modal(
        &self,
        modal: NoteModal,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme::palette();
        let count = modal.draft.chars().count();
        let placeholder = label(&self.common["marks"]["placeholder"]);
        let unit_label = if modal.key.scope == ServiceScope::User {
            label(&self.services_l10n["scope"]["unitWithUser"]).replace("{unit}", &modal.key.unit)
        } else {
            modal.key.unit.clone()
        };

        div()
            .id("svc-note-backdrop")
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
                    this.services_ui.note_modal = None;
                    cx.notify();
                }),
            )
            .child(
                column()
                    .id("svc-note-modal")
                    .w(theme::spx(420.))
                    .p(theme::spx(20.))
                    .gap(theme::spx(12.))
                    .rounded_xl()
                    .bg(rgb(p.card))
                    .border_1()
                    .border_color(rgb(p.edge_strong))
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .text_size(theme::fpx(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.ink))
                            .child(label(&self.common["marks"]["note"])),
                    )
                    .child(
                        horizontal()
                            .gap(theme::spx(4.))
                            .min_w_0()
                            .overflow_hidden()
                            .text_size(theme::fpx(12.))
                            .text_color(rgb(p.muted))
                            .child(div().min_w_0().truncate().child(modal.display_name.clone()))
                            .child("·")
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_family(theme::mono_font())
                                    .child(unit_label),
                            ),
                    )
                    .child(
                        horizontal()
                            .relative()
                            .on_mouse_down(
                                gpui::MouseButton::Left,
                                cx.listener(|this, _, w, cx| {
                                    this.focus.focus(w, cx);
                                    cx.notify();
                                }),
                            )
                            .min_h(theme::spx(64.))
                            .items_start()
                            .py(theme::spx(8.))
                            .px(theme::spx(12.))
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(p.blue))
                            .bg(rgb(p.input_bg))
                            .text_color(rgb(p.ink))
                            .text_size(theme::fpx(13.))
                            .child(
                                div()
                                    .relative()
                                    .flex()
                                    .items_start()
                                    .flex_1()
                                    .min_w_0()
                                    .child(self.text_input_surface(
                                        cx,
                                        super::text_input::Target::ServiceNote,
                                    ))
                                    .when(modal.draft.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .w(px(1.5))
                                                .h(theme::fpx(16.))
                                                .mt(theme::spx(1.))
                                                .mr(theme::spx(2.))
                                                .bg(rgb(p.blue)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_color(rgb(p.placeholder))
                                                .child(placeholder),
                                        )
                                    })
                                    .when(!modal.draft.is_empty(), |d| {
                                        d.child(self.input_text(&modal.draft, true))
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .text_size(theme::fpx(11.))
                            .text_color(rgb(p.muted))
                            .text_right()
                            .child(format!("{count}/{NOTE_MAX_CHARS}")),
                    )
                    .child(
                        horizontal()
                            .items_center()
                            .mt(theme::spx(4.))
                            .when(modal.had_note, |d| {
                                let key = modal.key.mark_key();
                                d.child(
                                    div()
                                        .id("svc-note-delete")
                                        .px(theme::spx(8.))
                                        .py(theme::spx(6.))
                                        .rounded_md()
                                        .cursor_pointer()
                                        .hover(move |h| h.bg(rgb(p.red_bg)))
                                        .text_size(theme::fpx(12.5))
                                        .text_color(rgb(p.red))
                                        .child(label(&self.common["marks"]["deleteNote"]))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.services_ui.note_modal = None;
                                            if let Err(err) =
                                                this.services_ui.marks.delete_note(&key)
                                            {
                                                this.show_toast(err, true, cx);
                                            } else {
                                                cx.notify();
                                            }
                                        })),
                                )
                            })
                            .child(div().flex_1())
                            .child(
                                horizontal()
                                    .gap(theme::spx(8.))
                                    .child(
                                        div()
                                            .id("svc-note-cancel")
                                            .px(theme::spx(12.))
                                            .py(theme::spx(6.))
                                            .rounded_md()
                                            .border_1()
                                            .border_color(rgb(p.edge))
                                            .bg(rgb(p.card))
                                            .text_color(rgb(p.ink))
                                            .cursor_pointer()
                                            .hover(move |h| h.bg(rgb(p.surface_hover)))
                                            .text_size(theme::fpx(12.5))
                                            .child(label(&self.common["cancel"]))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.services_ui.note_modal = None;
                                                cx.notify();
                                            })),
                                    )
                                    .child({
                                        let key = modal.key.mark_key();
                                        let draft = modal.draft;
                                        div()
                                            .id("svc-note-save")
                                            .px(theme::spx(12.))
                                            .py(theme::spx(6.))
                                            .rounded_md()
                                            .bg(rgb(p.blue))
                                            .text_color(rgb(p.on_accent))
                                            .cursor_pointer()
                                            .hover(move |h| h.opacity(0.88))
                                            .text_size(theme::fpx(12.5))
                                            .child(label(&self.common["marks"]["save"]))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.services_ui.note_modal = None;
                                                if let Err(err) =
                                                    this.services_ui.marks.set_note(&key, &draft)
                                                {
                                                    this.show_toast(err, true, cx);
                                                } else {
                                                    cx.notify();
                                                }
                                            }))
                                    }),
                            ),
                    ),
            )
    }

    pub(super) fn service_toast(&self, toast: &Toast) -> gpui::Div {
        let p = theme::palette();
        div()
            .absolute()
            .bottom(theme::spx(44.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .max_w(theme::spx(540.))
                    .px(theme::spx(12.))
                    .py(theme::spx(8.))
                    .rounded_lg()
                    .shadow_md()
                    .border_1()
                    .text_size(theme::fpx(12.5))
                    .when(toast.is_error, |d| {
                        d.bg(rgb(p.red_bg))
                            .border_color(rgb(p.red_edge))
                            .text_color(rgb(p.red))
                    })
                    .when(!toast.is_error, |d| {
                        d.bg(rgb(p.menu_bg))
                            .border_color(rgb(p.edge_strong))
                            .text_color(rgb(p.ink))
                    })
                    .child(toast.text.clone()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs};

    fn make_item(
        unit: &str,
        display_name: &str,
        pid: u32,
        state: ServiceState,
        start_type: Option<StartType>,
        description: &str,
    ) -> ServiceItem {
        ServiceItem {
            scope: ServiceScope::System,
            unit: unit.to_owned(),
            display_name: display_name.to_owned(),
            pid,
            state,
            sub_state: String::new(),
            start_type,
            unit_file_state: String::new(),
            description: description.to_owned(),
            fragment_path: None,
            exec_path: None,
            file_location: None,
            deletable_path: None,
            can_stop: state.is_running(),
            can_start: !state.is_running(),
            is_system_unit: false,
        }
    }

    fn row_indices(v: &VisibleServices) -> Vec<usize> {
        v.rows.iter().map(|r| r.index).collect()
    }

    fn test_services_l10n() -> serde_json::Value {
        serde_json::from_str(include_str!("../../../../locales/zh-CN/services.json")).unwrap()
    }

    fn test_marks(tag: &str) -> (ServiceMarks, std::path::PathBuf) {
        let dir = env::temp_dir().join(format!("argus-svc-ui-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("marks.json");
        (ServiceMarks::load_from(path.clone()), dir)
    }

    #[test]
    fn filtering_and_multi_token_search() {
        let items = vec![
            make_item(
                "sshd.service",
                "sshd",
                412,
                ServiceState::Running,
                Some(StartType::Auto),
                "OpenSSH server daemon",
            ),
            make_item(
                "cups.service",
                "cups",
                0,
                ServiceState::Stopped,
                Some(StartType::Manual),
                "CUPS Scheduler",
            ),
            make_item(
                "docker.service",
                "docker",
                911,
                ServiceState::Running,
                Some(StartType::Disabled),
                "Docker Application Container Engine",
            ),
        ];

        let l10n = test_services_l10n();
        let (mut marks, dir) = test_marks("filter");
        marks.set_note("cups.service", "printer queue").unwrap();

        let running = visible_services(
            &items,
            &marks,
            ServiceFilter::Running,
            "",
            ServiceSort::DisplayName,
            false,
            &l10n,
        );
        assert_eq!(row_indices(&running), vec![2, 0]);

        let stopped = visible_services(
            &items,
            &marks,
            ServiceFilter::Stopped,
            "",
            ServiceSort::DisplayName,
            false,
            &l10n,
        );
        assert_eq!(row_indices(&stopped), vec![1]);

        let by_pid_and_desc = visible_services(
            &items,
            &marks,
            ServiceFilter::All,
            "412 openssh",
            ServiceSort::DisplayName,
            false,
            &l10n,
        );
        assert_eq!(row_indices(&by_pid_and_desc), vec![0]);

        let by_note = visible_services(
            &items,
            &marks,
            ServiceFilter::All,
            "cups printer",
            ServiceSort::DisplayName,
            false,
            &l10n,
        );
        assert_eq!(row_indices(&by_note), vec![1]);

        let zero_pid = visible_services(
            &items,
            &marks,
            ServiceFilter::All,
            "0",
            ServiceSort::DisplayName,
            false,
            &l10n,
        );
        assert!(zero_pid.rows.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sorting_all_columns_and_pinned_first() {
        let items = vec![
            make_item(
                "b.service",
                "Beta",
                200,
                ServiceState::Stopped,
                Some(StartType::Manual),
                "",
            ),
            make_item(
                "a.service",
                "alpha",
                50,
                ServiceState::Running,
                Some(StartType::Auto),
                "",
            ),
            make_item(
                "c.service",
                "Gamma",
                0,
                ServiceState::Failed,
                Some(StartType::Disabled),
                "",
            ),
        ];
        let l10n = test_services_l10n();
        let (mut marks, dir) = test_marks("sort");

        assert_eq!(
            row_indices(&visible_services(
                &items,
                &marks,
                ServiceFilter::All,
                "",
                ServiceSort::DisplayName,
                false,
                &l10n,
            )),
            vec![1, 0, 2]
        );
        assert_eq!(
            row_indices(&visible_services(
                &items,
                &marks,
                ServiceFilter::All,
                "",
                ServiceSort::DisplayName,
                true,
                &l10n,
            )),
            vec![2, 0, 1]
        );
        assert_eq!(
            row_indices(&visible_services(
                &items,
                &marks,
                ServiceFilter::All,
                "",
                ServiceSort::Name,
                false,
                &l10n,
            )),
            vec![1, 0, 2]
        );
        assert_eq!(
            row_indices(&visible_services(
                &items,
                &marks,
                ServiceFilter::All,
                "",
                ServiceSort::Pid,
                true,
                &l10n,
            )),
            vec![0, 1, 2]
        );
        assert_eq!(
            row_indices(&visible_services(
                &items,
                &marks,
                ServiceFilter::All,
                "",
                ServiceSort::Pid,
                false,
                &l10n,
            )),
            vec![2, 1, 0]
        );
        // State sort keys: failed < running < stopped
        assert_eq!(
            row_indices(&visible_services(
                &items,
                &marks,
                ServiceFilter::All,
                "",
                ServiceSort::State,
                false,
                &l10n,
            )),
            vec![2, 1, 0]
        );
        assert_eq!(
            row_indices(&visible_services(
                &items,
                &marks,
                ServiceFilter::All,
                "",
                ServiceSort::State,
                true,
                &l10n,
            )),
            vec![0, 1, 2]
        );
        // StartType sort keys: auto < disabled < manual
        assert_eq!(
            row_indices(&visible_services(
                &items,
                &marks,
                ServiceFilter::All,
                "",
                ServiceSort::StartType,
                false,
                &l10n,
            )),
            vec![1, 2, 0]
        );
        assert_eq!(
            row_indices(&visible_services(
                &items,
                &marks,
                ServiceFilter::All,
                "",
                ServiceSort::StartType,
                true,
                &l10n,
            )),
            vec![0, 2, 1]
        );

        marks.toggle_pin("c.service").unwrap();
        marks.toggle_pin("b.service").unwrap();
        let pinned = visible_services(
            &items,
            &marks,
            ServiceFilter::All,
            "",
            ServiceSort::DisplayName,
            false,
            &l10n,
        );
        assert_eq!(row_indices(&pinned), vec![0, 2, 1]);
        assert_eq!(pinned.last_pinned_index, Some(1));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn details_formatting_omits_empty_and_dash() {
        let services_l10n: serde_json::Value =
            serde_json::from_str(include_str!("../../../../locales/zh-CN/services.json")).unwrap();
        let common: serde_json::Value =
            serde_json::from_str(include_str!("../../../../locales/zh-CN/common.json")).unwrap();
        let processes_l10n: serde_json::Value =
            serde_json::from_str(include_str!("../../../../locales/zh-CN/processes.json")).unwrap();
        let titles = service_column_titles(&services_l10n, &common, &processes_l10n);

        let item = make_item(
            "anacron.service",
            "anacron",
            0,
            ServiceState::Stopped,
            None,
            "",
        );
        let formatted = format_service_details(&item, &titles, &services_l10n);
        let lines: Vec<&str> = formatted.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], format!("{}：anacron", titles[0]));
        assert_eq!(lines[1], format!("{}：anacron.service", titles[1]));
        assert!(lines[2].starts_with(&format!("{}：", titles[3])));
        assert!(!formatted.contains(&titles[2]));
        assert!(!formatted.contains(&titles[4]));
        assert!(!formatted.contains(&titles[5]));
        assert!(!formatted.contains('—'));
    }

    #[test]
    fn control_chars_are_filtered_from_input() {
        let mut buf = String::new();
        assert!(!push_sanitized(&mut buf, "\x00\x1b\n\r\t", None));
        assert!(buf.is_empty());

        assert!(push_sanitized(&mut buf, "hello\x00 world\n!", Some(8)));
        assert_eq!(buf, "hello wo");
    }

    #[test]
    fn scope_search_deterministic_ties_and_independent_marks() {
        let sys_dbus = make_item(
            "dbus.service",
            "dbus",
            100,
            ServiceState::Running,
            Some(StartType::Auto),
            "System D-Bus",
        );
        let mut user_dbus = make_item(
            "dbus.service",
            "dbus",
            200,
            ServiceState::Running,
            Some(StartType::Static),
            "User D-Bus",
        );
        user_dbus.scope = ServiceScope::User;

        let mut user_pipewire = make_item(
            "pipewire.service",
            "pipewire",
            300,
            ServiceState::Running,
            Some(StartType::Auto),
            "PipeWire Multimedia",
        );
        user_pipewire.scope = ServiceScope::User;

        let l10n = test_services_l10n();
        let items = vec![user_dbus.clone(), sys_dbus.clone(), user_pipewire.clone()];
        let (mut marks, dir) = test_marks("scope");

        let all = visible_services(
            &items,
            &marks,
            ServiceFilter::All,
            "",
            ServiceSort::DisplayName,
            false,
            &l10n,
        );
        // System precedes User on equal unit/display_name tie
        assert_eq!(row_indices(&all), vec![1, 0, 2]);

        let only_user = visible_services(
            &items,
            &marks,
            ServiceFilter::All,
            "用户",
            ServiceSort::DisplayName,
            false,
            &l10n,
        );
        assert_eq!(row_indices(&only_user), vec![0, 2]);

        let only_user_en = visible_services(
            &items,
            &marks,
            ServiceFilter::All,
            "user dbus",
            ServiceSort::DisplayName,
            false,
            &l10n,
        );
        assert_eq!(row_indices(&only_user_en), vec![0]);

        let de_l10n = serde_json::json!({ "scope": { "user": "Benutzer" } });
        let only_user_de = visible_services(
            &items,
            &marks,
            ServiceFilter::All,
            "benutzer",
            ServiceSort::DisplayName,
            false,
            &de_l10n,
        );
        assert_eq!(row_indices(&only_user_de), vec![0, 2]);

        let only_sys = visible_services(
            &items,
            &marks,
            ServiceFilter::All,
            "系统",
            ServiceSort::DisplayName,
            false,
            &l10n,
        );
        assert_eq!(row_indices(&only_sys), vec![1]);

        // Independent pin and note on same-named System vs User dbus.service
        marks.toggle_pin(&user_dbus.mark_key()).unwrap();
        marks
            .set_note(&user_dbus.mark_key(), "user session bus")
            .unwrap();
        assert!(marks.is_pinned(&user_dbus.mark_key()));
        assert!(!marks.is_pinned(&sys_dbus.mark_key()));
        assert_eq!(marks.note(&user_dbus.mark_key()), Some("user session bus"));
        assert_eq!(marks.note(&sys_dbus.mark_key()), None);

        let pinned_order = visible_services(
            &items,
            &marks,
            ServiceFilter::All,
            "",
            ServiceSort::DisplayName,
            false,
            &l10n,
        );
        assert_eq!(row_indices(&pinned_order), vec![0, 1, 2]);
        assert_eq!(pinned_order.last_pinned_index, Some(0));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn column_widths_and_hit_testing() {
        let narrow = column_widths(600.);
        assert_eq!(narrow, [170., 136., 68., 118., 128.]);

        let standard = column_widths(1000.);
        assert_eq!(standard, [220., 170., 68., 118., 128.]);

        let wide = column_widths(2000.);
        assert_eq!(wide, [300., 230., 68., 118., 128.]);

        assert_eq!(column_at_x(10., 24., standard), 0);
        assert_eq!(column_at_x(100., 24., standard), 0);
        assert_eq!(column_at_x(244., 24., standard), 1);
        assert_eq!(column_at_x(414., 24., standard), 2);
        assert_eq!(column_at_x(482., 24., standard), 3);
        assert_eq!(column_at_x(600., 24., standard), 4);
        assert_eq!(column_at_x(728., 24., standard), 5);
    }
}
