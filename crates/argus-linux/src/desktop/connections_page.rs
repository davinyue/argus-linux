use super::{
    Monitor, column, columns, horizontal, label,
    services_page::{COPY_SUBMENU_WIDTH, MENU_WIDTH, NOTE_MAX_CHARS, cmp_ci, point_in_bounds},
    surface::glyph_colored,
};
use crate::{
    connections::{
        ConnectionItem, ConnectionMarks, ConnectionSnapshot, ConnectionView, EndProcessTarget,
        ProtocolFilter, StateFilter, TcpState,
    },
    settings::ProcessHideRules,
};
use gpui::{
    Bounds, ClipboardItem, Context, FontWeight, MouseButton, Pixels, Point, ScrollStrategy,
    UniformListScrollHandle, Window, div, img, prelude::*, px, rgb, rgba, uniform_list,
};
use std::{
    cell::Cell,
    cmp::Ordering,
    collections::{BTreeSet, HashMap, HashSet},
    rc::Rc,
    sync::Arc,
    time::Instant,
};

struct ConnectionTip(String);

impl gpui::Render for ConnectionTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = super::theme::palette();
        div()
            .px(super::theme::spx(8.))
            .py(super::theme::spx(4.))
            .rounded_md()
            .border_1()
            .border_color(rgb(p.edge))
            .bg(rgb(p.menu_bg))
            .when_some(super::theme::ui_font(), |d, f| d.font_family(f))
            .text_size(super::theme::fpx(11.))
            .text_color(rgb(p.ink))
            .child(self.0.clone())
    }
}

fn conn_menu_divider(p: super::theme::Palette) -> gpui::Div {
    div()
        .h(px(1.))
        .my(super::theme::spx(4.))
        .mx(super::theme::spx(6.))
        .bg(rgb(p.edge))
}

fn conn_menu_item_shell(
    id: (&'static str, usize),
    enabled: bool,
    danger: bool,
    p: super::theme::Palette,
) -> gpui::Stateful<gpui::Div> {
    horizontal()
        .id(id)
        .h(super::theme::row_height(30.))
        .px(super::theme::spx(8.))
        .gap(super::theme::spx(8.))
        .rounded_md()
        .text_size(super::theme::fpx(12.5))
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ConnectionSort {
    Process,
    Pid,
    Protocol,
    LocalAddress,
    LocalPort,
    RemoteAddress,
    RemotePort,
    State,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ConnectionFilterMenu {
    Protocol,
    State,
}

#[derive(Clone, Debug)]
pub(super) enum ConnectionMenuTarget {
    Connection { row_key: String },
    Group { app_key: String },
}

#[derive(Clone, Debug)]
pub(super) struct ConnectionContextMenu {
    pub target: ConnectionMenuTarget,
    pub position: Point<Pixels>,
    pub column: usize,
    pub copy_open: bool,
}

#[derive(Clone, Debug)]
pub(super) struct EndProcessModal {
    pub name: String,
    pub targets: Vec<EndProcessTarget>,
}

#[derive(Clone, Debug)]
pub(super) struct ConnectionNoteModal {
    pub mark_key: String,
    pub title: String,
    pub subtitle: String,
    pub draft: String,
    pub had_note: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct VisibleCacheKey {
    snapshot_rev: u64,
    marks_rev: u64,
    view: ConnectionView,
    hide_system: bool,
    hide_rules: ProcessHideRules,
    protocol_filter: ProtocolFilter,
    state_filter: StateFilter,
    query: String,
    sort: ConnectionSort,
    descending: bool,
    opened_groups: BTreeSet<String>,
}

pub(super) struct ConnectionsUi {
    pub snapshot: Arc<ConnectionSnapshot>,
    pub snapshot_rev: u64,
    pub marks: ConnectionMarks,
    pub view: ConnectionView,
    pub hide_system: bool,
    pub protocol_filter: ProtocolFilter,
    pub state_filter: StateFilter,
    pub query: String,
    pub sort: ConnectionSort,
    pub descending: bool,
    pub opened_groups: BTreeSet<String>,
    pub selected: Option<String>,
    pub scroll: UniformListScrollHandle,
    pub filter_menu: Option<ConnectionFilterMenu>,
    pub protocol_filter_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub state_filter_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub context_menu: Option<ConnectionContextMenu>,
    pub end_modal: Option<EndProcessModal>,
    pub note_modal: Option<ConnectionNoteModal>,
    pub busy: bool,
    pub refresh_in_flight: usize,
    pub refresh_seq: u64,
    pub last_refresh: Option<Instant>,
    cached_visible: Option<(VisibleCacheKey, Arc<VisibleConnections>)>,
}

impl ConnectionsUi {
    pub fn new() -> Self {
        Self {
            snapshot: Arc::new(ConnectionSnapshot::default()),
            snapshot_rev: 0,
            marks: ConnectionMarks::load(),
            view: ConnectionView::List,
            hide_system: false,
            protocol_filter: ProtocolFilter::All,
            state_filter: StateFilter::All,
            query: String::new(),
            sort: ConnectionSort::LocalPort,
            descending: false,
            opened_groups: BTreeSet::new(),
            selected: None,
            scroll: UniformListScrollHandle::new(),
            filter_menu: None,
            protocol_filter_bounds: Rc::new(Cell::new(Bounds::default())),
            state_filter_bounds: Rc::new(Cell::new(Bounds::default())),
            context_menu: None,
            end_modal: None,
            note_modal: None,
            busy: false,
            refresh_in_flight: 0,
            refresh_seq: 0,
            last_refresh: None,
            cached_visible: None,
        }
    }

    pub fn has_overlay(&self) -> bool {
        self.filter_menu.is_some()
            || self.context_menu.is_some()
            || self.end_modal.is_some()
            || self.note_modal.is_some()
    }

    pub fn clear_transient(&mut self) {
        self.filter_menu = None;
        self.context_menu = None;
        self.end_modal = None;
        self.note_modal = None;
    }

    pub(super) fn release_caches(&mut self) {
        self.snapshot = Arc::new(ConnectionSnapshot::default());
        self.snapshot_rev = self.snapshot_rev.wrapping_add(1);
        self.refresh_seq = self.refresh_seq.wrapping_add(1);
        self.cached_visible = None;
        self.last_refresh = None;
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum VisibleConnectionRow {
    Group {
        key: String,
        app_key: String,
        display_name: String,
        pid: Option<u32>,
        icon_keys: Vec<String>,
        count: usize,
        expanded: bool,
        has_pinned: bool,
    },
    Item {
        index: usize,
        depth: usize,
        pinned: bool,
        note: Option<String>,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct VisibleConnections {
    pub rows: Vec<VisibleConnectionRow>,
    pub last_pinned_index: Option<usize>,
}

pub(super) fn column_widths(card_width: f32) -> [f32; 7] {
    let flex = (card_width - 410.).max(300.);
    [
        (flex * 0.40).clamp(136., 420.),
        68.,
        78.,
        (flex * 0.26).clamp(92., 300.),
        84.,
        (flex * 0.28).clamp(98., 320.),
        82.,
    ]
}

pub(super) fn column_at_x(pointer_x: f32, content_left: f32, widths: [f32; 7]) -> usize {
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
    7
}

pub(super) fn connection_column_titles(
    connections_l10n: &serde_json::Value,
    common: &serde_json::Value,
    processes_l10n: &serde_json::Value,
) -> [String; 8] {
    [
        label(&connections_l10n["column"]["process"]),
        label(&processes_l10n["column"]["pid"]["label"]),
        label(&connections_l10n["column"]["protocol"]),
        label(&connections_l10n["column"]["localAddress"]),
        label(&connections_l10n["column"]["localPort"]),
        label(&connections_l10n["column"]["remoteAddress"]),
        label(&connections_l10n["column"]["remotePort"]),
        label(&common["status"]),
    ]
}

pub(super) fn connection_display_name(
    item: &ConnectionItem,
    connections_l10n: &serde_json::Value,
) -> String {
    if item.pid == 0 {
        label(&connections_l10n["unowned"])
    } else if item.process_name.is_empty() {
        label(&connections_l10n["exited"])
    } else {
        item.process_name.clone()
    }
}

pub(super) fn connection_state_label(
    state: TcpState,
    connections_l10n: &serde_json::Value,
) -> String {
    label(&connections_l10n["state"][state.locale_key()])
}

pub(super) fn pure_port_query(query: &str) -> Option<u16> {
    let trimmed = query.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    trimmed.parse::<u16>().ok().filter(|&p| p > 0)
}

fn item_is_pinned(item: &ConnectionItem, marks: &ConnectionMarks) -> bool {
    item.mark_key.as_deref().is_some_and(|k| marks.is_pinned(k))
}

fn item_note<'a>(item: &ConnectionItem, marks: &'a ConnectionMarks) -> Option<&'a str> {
    item.mark_key.as_deref().and_then(|k| marks.note(k))
}

fn parse_search_branches(query: &str) -> Vec<Vec<String>> {
    query
        .split('|')
        .map(|branch| {
            branch
                .split_whitespace()
                .map(|tok| tok.to_lowercase())
                .collect::<Vec<_>>()
        })
        .filter(|tokens| !tokens.is_empty())
        .collect()
}

fn item_matches_branches(
    item: &ConnectionItem,
    branches: &[Vec<String>],
    marks: &ConnectionMarks,
    connections_l10n: &serde_json::Value,
) -> bool {
    if branches.is_empty() {
        return true;
    }
    let display = connection_display_name(item, connections_l10n).to_lowercase();
    let proc_name = item.process_name.to_lowercase();
    let executable = item.executable.to_lowercase();
    let local_addr = item.local_address.to_lowercase();
    let remote_addr = item.remote_address.as_deref().map(str::to_lowercase);
    let proto_label = item.protocol.copy_label(item.ipv6).to_lowercase();
    let state_text = item
        .state
        .map(|s| connection_state_label(s, connections_l10n).to_lowercase());
    let note = item_note(item, marks).map(str::to_lowercase);

    branches.iter().any(|tokens| {
        tokens.iter().all(|tok| {
            if let Ok(n) = tok.parse::<u64>() {
                let port_hit = u16::try_from(n)
                    .is_ok_and(|p| item.local_port == p || item.remote_port == Some(p));
                return port_hit || item.pid as u64 == n;
            }
            display.contains(tok)
                || proc_name.contains(tok)
                || executable.contains(tok)
                || local_addr.contains(tok)
                || remote_addr.as_deref().is_some_and(|a| a.contains(tok))
                || proto_label.contains(tok)
                || state_text.as_deref().is_some_and(|s| s.contains(tok))
                || note.as_deref().is_some_and(|n| n.contains(tok))
        })
    })
}

fn compare_connections(
    a: &ConnectionItem,
    b: &ConnectionItem,
    sort: ConnectionSort,
    descending: bool,
    connections_l10n: &serde_json::Value,
) -> Ordering {
    let cmp = match sort {
        ConnectionSort::Process => {
            let na = if a.pid == 0 {
                String::new()
            } else {
                connection_display_name(a, connections_l10n)
            };
            let nb = if b.pid == 0 {
                String::new()
            } else {
                connection_display_name(b, connections_l10n)
            };
            cmp_ci(&na, &nb)
        }
        ConnectionSort::Pid => a.pid.cmp(&b.pid),
        ConnectionSort::Protocol => (a.protocol, a.ipv6).cmp(&(b.protocol, b.ipv6)),
        ConnectionSort::LocalAddress => cmp_ci(&a.local_address, &b.local_address),
        ConnectionSort::LocalPort => a.local_port.cmp(&b.local_port),
        ConnectionSort::RemoteAddress => cmp_ci(
            a.remote_address.as_deref().unwrap_or(""),
            b.remote_address.as_deref().unwrap_or(""),
        ),
        ConnectionSort::RemotePort => a.remote_port.unwrap_or(0).cmp(&b.remote_port.unwrap_or(0)),
        ConnectionSort::State => a
            .state
            .map(TcpState::sort_key)
            .unwrap_or("")
            .cmp(b.state.map(TcpState::sort_key).unwrap_or("")),
    };
    (if descending { cmp.reverse() } else { cmp })
        .then_with(|| a.pid.cmp(&b.pid))
        .then_with(|| a.local_port.cmp(&b.local_port))
        .then_with(|| a.protocol.cmp(&b.protocol))
        .then_with(|| a.ipv6.cmp(&b.ipv6))
        .then_with(|| a.local_address.cmp(&b.local_address))
        .then_with(|| a.row_key.cmp(&b.row_key))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn visible_connections(
    items: &[ConnectionItem],
    marks: &ConnectionMarks,
    view: ConnectionView,
    hide_system: bool,
    hide_rules: &ProcessHideRules,
    protocol_filter: ProtocolFilter,
    state_filter: StateFilter,
    query: &str,
    sort: ConnectionSort,
    descending: bool,
    opened_groups: &BTreeSet<String>,
    connections_l10n: &serde_json::Value,
) -> VisibleConnections {
    let branches = parse_search_branches(query);
    let is_searching = !branches.is_empty();

    let mut indices: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            !(hide_system
                && hide_rules.should_hide(&item.process_name, &item.executable, item.is_system))
        })
        .filter(|(_, item)| protocol_filter.matches(item.protocol, item.ipv6))
        .filter(|(_, item)| state_filter.matches(item.state))
        .filter(|(_, item)| item_matches_branches(item, &branches, marks, connections_l10n))
        .map(|(i, _)| i)
        .collect();

    indices.sort_by(|&a, &b| {
        compare_connections(&items[a], &items[b], sort, descending, connections_l10n)
    });

    match view {
        ConnectionView::List => {
            indices.sort_by_key(|&i| !item_is_pinned(&items[i], marks));
            let last_pinned_index = indices
                .iter()
                .rposition(|&i| item_is_pinned(&items[i], marks));
            let rows = indices
                .into_iter()
                .map(|index| {
                    let item = &items[index];
                    VisibleConnectionRow::Item {
                        index,
                        depth: 0,
                        pinned: item_is_pinned(item, marks),
                        note: item_note(item, marks).map(str::to_owned),
                    }
                })
                .collect();
            VisibleConnections {
                rows,
                last_pinned_index,
            }
        }
        ConnectionView::Apps => {
            struct AppGroup {
                app_key: String,
                members: Vec<usize>,
                has_pinned: bool,
            }

            let mut groups: Vec<AppGroup> = Vec::new();
            let mut key_to_pos: HashMap<String, usize> = HashMap::new();
            for index in indices {
                let app_key = &items[index].app_key;
                let pinned = item_is_pinned(&items[index], marks);
                if let Some(&pos) = key_to_pos.get(app_key) {
                    groups[pos].members.push(index);
                    groups[pos].has_pinned |= pinned;
                } else {
                    let pos = groups.len();
                    key_to_pos.insert(app_key.clone(), pos);
                    groups.push(AppGroup {
                        app_key: app_key.clone(),
                        members: vec![index],
                        has_pinned: pinned,
                    });
                }
            }

            for group in &mut groups {
                group
                    .members
                    .sort_by_key(|&i| !item_is_pinned(&items[i], marks));
            }
            groups.sort_by_key(|g| !g.has_pinned);

            let has_unpinned_group = groups.iter().any(|g| !g.has_pinned);
            let mut last_pinned_index: Option<usize> = None;
            let mut rows = Vec::new();

            for group in groups {
                if group.members.len() == 1 {
                    let index = group.members[0];
                    let item = &items[index];
                    let pinned = item_is_pinned(item, marks);
                    rows.push(VisibleConnectionRow::Item {
                        index,
                        depth: 0,
                        pinned,
                        note: item_note(item, marks).map(str::to_owned),
                    });
                    if group.has_pinned && has_unpinned_group {
                        last_pinned_index = Some(rows.len() - 1);
                    }
                    continue;
                }

                let first = &items[group.members[0]];
                let first_pid = first.pid;
                let pid = group
                    .members
                    .iter()
                    .all(|&i| items[i].pid == first_pid)
                    .then_some(first_pid);
                let display_name = connection_display_name(first, connections_l10n);
                let icon_keys = group
                    .members
                    .iter()
                    .map(|&i| items[i].icon_lookup_keys())
                    .find(|keys| !keys.is_empty())
                    .unwrap_or_default();
                let expanded = is_searching || opened_groups.contains(&group.app_key);
                let count = group.members.len();

                rows.push(VisibleConnectionRow::Group {
                    key: format!("group:{}", group.app_key),
                    app_key: group.app_key,
                    display_name,
                    pid,
                    icon_keys,
                    count,
                    expanded,
                    has_pinned: group.has_pinned,
                });

                if expanded {
                    for index in group.members {
                        let item = &items[index];
                        rows.push(VisibleConnectionRow::Item {
                            index,
                            depth: 1,
                            pinned: item_is_pinned(item, marks),
                            note: item_note(item, marks).map(str::to_owned),
                        });
                    }
                }
                if group.has_pinned && has_unpinned_group {
                    last_pinned_index = Some(rows.len() - 1);
                }
            }

            VisibleConnections {
                rows,
                last_pinned_index,
            }
        }
    }
}

pub(super) fn connection_cell_value(
    item: &ConnectionItem,
    col: usize,
    connections_l10n: &serde_json::Value,
) -> String {
    match col {
        0 => connection_display_name(item, connections_l10n),
        1 => {
            if item.pid > 0 {
                item.pid.to_string()
            } else {
                String::new()
            }
        }
        2 => item.protocol.copy_label(item.ipv6).to_owned(),
        3 => item.local_address.clone(),
        4 => item.local_port.to_string(),
        5 => item.remote_address.clone().unwrap_or_default(),
        6 => item.remote_port.map(|p| p.to_string()).unwrap_or_default(),
        _ => item
            .state
            .map(|s| connection_state_label(s, connections_l10n))
            .unwrap_or_default(),
    }
}

pub(super) fn format_connection_details(
    item: &ConnectionItem,
    titles: &[String; 8],
    connections_l10n: &serde_json::Value,
) -> String {
    let mut lines = Vec::new();
    for (col, title) in titles.iter().enumerate() {
        let val = connection_cell_value(item, col, connections_l10n);
        let trimmed = val.trim();
        if trimmed.is_empty() {
            continue;
        }
        lines.push(format!("{title}：{trimmed}"));
    }
    lines.join("\n")
}

fn format_group_details(display_name: &str, pid: Option<u32>, titles: &[String; 8]) -> String {
    let mut lines = vec![format!("{}：{display_name}", titles[0])];
    if let Some(p) = pid.filter(|&p| p > 0) {
        lines.push(format!("{}：{p}", titles[1]));
    }
    lines.join("\n")
}

#[allow(clippy::too_many_arguments)]
pub(super) fn is_hidden_by_system(
    items: &[ConnectionItem],
    marks: &ConnectionMarks,
    hide_system: bool,
    hide_rules: &ProcessHideRules,
    protocol_filter: ProtocolFilter,
    state_filter: StateFilter,
    query: &str,
    connections_l10n: &serde_json::Value,
) -> bool {
    if !hide_system || items.is_empty() {
        return false;
    }
    let branches = parse_search_branches(query);
    items.iter().any(|it| {
        hide_rules.should_hide(&it.process_name, &it.executable, it.is_system)
            && protocol_filter.matches(it.protocol, it.ipv6)
            && state_filter.matches(it.state)
            && item_matches_branches(it, &branches, marks, connections_l10n)
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn group_members_for_menu_with_rules<'a>(
    items: &'a [ConnectionItem],
    app_key: &str,
    marks: &ConnectionMarks,
    hide_system: bool,
    hide_rules: &ProcessHideRules,
    protocol_filter: ProtocolFilter,
    state_filter: StateFilter,
    query: &str,
    sort: ConnectionSort,
    descending: bool,
    connections_l10n: &serde_json::Value,
) -> Vec<&'a ConnectionItem> {
    let branches = parse_search_branches(query);
    let mut members: Vec<&ConnectionItem> = items
        .iter()
        .filter(|it| it.app_key == app_key)
        .filter(|it| {
            !(hide_system && hide_rules.should_hide(&it.process_name, &it.executable, it.is_system))
        })
        .filter(|it| protocol_filter.matches(it.protocol, it.ipv6))
        .filter(|it| state_filter.matches(it.state))
        .filter(|it| item_matches_branches(it, &branches, marks, connections_l10n))
        .collect();
    members.sort_by(|a, b| compare_connections(a, b, sort, descending, connections_l10n));
    members.sort_by_key(|it| !item_is_pinned(it, marks));
    members
}

pub(super) fn clicked_column_copy_item(
    item: &ConnectionItem,
    column: usize,
    titles: &[String; 8],
    connections_l10n: &serde_json::Value,
) -> Option<(String, String)> {
    if column == 0 || matches!(column, 3 | 5) || column >= titles.len() {
        return None;
    }
    let val = connection_cell_value(item, column, connections_l10n);
    let trimmed = val.trim().to_owned();
    if trimmed.is_empty() {
        return None;
    }
    Some((titles[column].clone(), trimmed))
}

fn resolve_connection_icon(
    icons: &crate::icons::Icons,
    icon_cache: &gpui::Entity<super::icon_cache::LruIconCache>,
    pid: Option<u32>,
    icon_keys: &[String],
    logo: &Arc<gpui::Image>,
) -> Option<gpui::Img> {
    if pid == Some(std::process::id()) {
        return Some(img(logo.clone()));
    }
    icon_keys
        .iter()
        .find_map(|key| icons.get(key).map(|p| img(p).image_cache(icon_cache)))
}

fn state_dot_color(state: Option<TcpState>, p: super::theme::Palette) -> u32 {
    match state {
        Some(TcpState::Established) => p.green,
        Some(TcpState::Listen) => p.colors[0],
        Some(_) | None => p.subtle,
    }
}

fn close_copy_hover(
    cx: &mut Context<Monitor>,
) -> impl Fn(&bool, &mut Window, &mut gpui::App) + 'static {
    cx.listener(|this, over: &bool, _, cx| {
        if *over
            && let Some(m) = &mut this.connections_ui.context_menu
            && m.copy_open
        {
            m.copy_open = false;
            cx.notify();
        }
    })
}

fn row_key_of(row: &VisibleConnectionRow, items: &[ConnectionItem]) -> String {
    match row {
        VisibleConnectionRow::Group { key, .. } => key.clone(),
        VisibleConnectionRow::Item { index, .. } => items[*index].row_key.clone(),
    }
}

impl Monitor {
    pub(super) fn visible_connections(&mut self) -> Arc<VisibleConnections> {
        let key = VisibleCacheKey {
            snapshot_rev: self.connections_ui.snapshot_rev,
            marks_rev: self.connections_ui.marks.rev(),
            view: self.connections_ui.view,
            hide_system: self.connections_ui.hide_system,
            hide_rules: self.app_settings.hide_rules.clone(),
            protocol_filter: self.connections_ui.protocol_filter,
            state_filter: self.connections_ui.state_filter,
            query: self.connections_ui.query.clone(),
            sort: self.connections_ui.sort,
            descending: self.connections_ui.descending,
            opened_groups: self.connections_ui.opened_groups.clone(),
        };
        if let Some((cached_key, cached_val)) = &self.connections_ui.cached_visible
            && *cached_key == key
        {
            return Arc::clone(cached_val);
        }
        let computed = Arc::new(visible_connections(
            &self.connections_ui.snapshot.items,
            &self.connections_ui.marks,
            self.connections_ui.view,
            self.connections_ui.hide_system,
            &self.app_settings.hide_rules,
            self.connections_ui.protocol_filter,
            self.connections_ui.state_filter,
            &self.connections_ui.query,
            self.connections_ui.sort,
            self.connections_ui.descending,
            &self.connections_ui.opened_groups,
            &self.connections_l10n,
        ));
        self.connections_ui.cached_visible = Some((key, Arc::clone(&computed)));
        computed
    }

    pub(super) fn copy_connection_process_name(&mut self, name: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(name));
        let msg = label(&self.actions_l10n["copied"]).replace(
            "{what}",
            &label(&self.connections_l10n["column"]["process"]),
        );
        self.show_toast(msg, false, cx);
    }

    pub(super) fn copy_connection_details(&mut self, details: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(details));
        let msg = label(&self.actions_l10n["copied"])
            .replace("{what}", &label(&self.processes_l10n["menu"]["details"]));
        self.show_toast(msg, false, cx);
    }

    pub(super) fn copy_selected_connection(&mut self, details: bool, cx: &mut Context<Self>) {
        let Some(selected) = self.connections_ui.selected.clone() else {
            return;
        };
        let visible = self.visible_connections();
        let items = &self.connections_ui.snapshot.items;
        let Some(row) = visible
            .rows
            .iter()
            .find(|r| row_key_of(r, items) == selected)
        else {
            return;
        };
        let titles =
            connection_column_titles(&self.connections_l10n, &self.common, &self.processes_l10n);
        match row {
            VisibleConnectionRow::Group {
                display_name, pid, ..
            } => {
                if details {
                    let text = format_group_details(display_name, *pid, &titles);
                    self.copy_connection_details(text, cx);
                } else {
                    self.copy_connection_process_name(display_name.clone(), cx);
                }
            }
            VisibleConnectionRow::Item { index, .. } => {
                let item = &items[*index];
                if details {
                    let text = format_connection_details(item, &titles, &self.connections_l10n);
                    self.copy_connection_details(text, cx);
                } else {
                    let name = connection_display_name(item, &self.connections_l10n);
                    self.copy_connection_process_name(name, cx);
                }
            }
        }
    }

    pub(super) fn move_connection_selection(
        &mut self,
        delta: isize,
        jump_end: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        let visible = self.visible_connections();
        if visible.rows.is_empty() {
            return;
        }
        let items = &self.connections_ui.snapshot.items;
        let len = visible.rows.len();
        let cur = self.connections_ui.selected.as_deref().and_then(|key| {
            visible
                .rows
                .iter()
                .position(|r| row_key_of(r, items) == key)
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
        let key = row_key_of(&visible.rows[next], items);
        self.connections_ui.selected = Some(key);
        self.connections_ui
            .scroll
            .scroll_to_item(next, ScrollStrategy::Nearest);
        cx.notify();
    }

    pub(super) fn handle_connection_left_right(&mut self, expand: bool, cx: &mut Context<Self>) {
        if self.connections_ui.view != ConnectionView::Apps
            || !self.connections_ui.query.trim().is_empty()
        {
            return;
        }
        let Some(selected) = self.connections_ui.selected.clone() else {
            return;
        };
        let visible = self.visible_connections();
        let items = &self.connections_ui.snapshot.items;
        let Some(pos) = visible
            .rows
            .iter()
            .position(|r| row_key_of(r, items) == selected)
        else {
            return;
        };
        match &visible.rows[pos] {
            VisibleConnectionRow::Group {
                app_key, expanded, ..
            } => {
                if expand {
                    if !*expanded {
                        self.connections_ui.opened_groups.insert(app_key.clone());
                        cx.notify();
                    } else if pos + 1 < visible.rows.len()
                        && let VisibleConnectionRow::Item {
                            index, depth: 1, ..
                        } = &visible.rows[pos + 1]
                    {
                        self.connections_ui.selected = Some(items[*index].row_key.clone());
                        self.connections_ui
                            .scroll
                            .scroll_to_item(pos + 1, ScrollStrategy::Nearest);
                        cx.notify();
                    }
                } else if *expanded {
                    self.connections_ui.opened_groups.remove(app_key);
                    cx.notify();
                }
            }
            VisibleConnectionRow::Item { index, depth, .. } if !expand && *depth == 1 => {
                let target_app_key = &items[*index].app_key;
                let group_key = format!("group:{target_app_key}");
                if let Some(grp_pos) = visible.rows[..pos].iter().rposition(
                    |r| matches!(r, VisibleConnectionRow::Group { key, .. } if *key == group_key),
                ) {
                    self.connections_ui.selected = Some(group_key);
                    self.connections_ui
                        .scroll
                        .scroll_to_item(grp_pos, ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    pub(super) fn activate_selected_connection(&mut self, cx: &mut Context<Self>) {
        let Some(selected) = self.connections_ui.selected.clone() else {
            return;
        };
        let is_searching = !self.connections_ui.query.trim().is_empty();
        let visible = self.visible_connections();
        let items = &self.connections_ui.snapshot.items;
        let Some(row) = visible
            .rows
            .iter()
            .find(|r| row_key_of(r, items) == selected)
        else {
            return;
        };
        match row {
            VisibleConnectionRow::Group { app_key, .. } => {
                if !is_searching {
                    if !self.connections_ui.opened_groups.insert(app_key.clone()) {
                        self.connections_ui.opened_groups.remove(app_key);
                    }
                    cx.notify();
                }
            }
            VisibleConnectionRow::Item { index, .. } => {
                let pid = items[*index].pid;
                if pid != 0 {
                    self.reveal_process(pid, cx);
                }
            }
        }
    }

    pub(super) fn connections_page(&mut self, cx: &mut Context<Self>, width: f32) -> gpui::Div {
        let p = super::theme::palette();
        let scale = super::theme::ui_scale();
        let card_width = (width - 28.).max(320.);
        let widths = column_widths(card_width);
        let titles =
            connection_column_titles(&self.connections_l10n, &self.common, &self.processes_l10n);
        let snap = self.connections_ui.snapshot.clone();
        let visible = self.visible_connections();

        let suppress_tips = self.connections_ui.has_overlay();
        let proto_filter_active = self.connections_ui.protocol_filter != ProtocolFilter::All;
        let state_filter_active = self.connections_ui.state_filter != StateFilter::All;
        let proto_filter_tip = label(&self.common["filterColumn"]).replace("{column}", &titles[2]);
        let state_filter_tip = label(&self.common["filterColumn"]).replace("{column}", &titles[7]);
        let proto_bounds = self.connections_ui.protocol_filter_bounds.clone();
        let state_bounds = self.connections_ui.state_filter_bounds.clone();

        let sort_cols = [
            ConnectionSort::Process,
            ConnectionSort::Pid,
            ConnectionSort::Protocol,
            ConnectionSort::LocalAddress,
            ConnectionSort::LocalPort,
            ConnectionSort::RemoteAddress,
            ConnectionSort::RemotePort,
            ConnectionSort::State,
        ];

        let table_left = Rc::new(Cell::new(25.0_f32));
        let table_left_cap = table_left.clone();

        let mut header = horizontal()
            .relative()
            .h(super::theme::row_height(36.))
            .flex_shrink_0()
            .px(super::theme::spx(10.))
            .border_b_1()
            .border_color(rgb(p.edge))
            .bg(rgb(p.table_header_bg))
            .text_size(super::theme::fpx(12.))
            .text_color(rgb(p.muted))
            .child(
                gpui::canvas(
                    move |bounds, _, _| {
                        table_left_cap
                            .set(f32::from(bounds.origin.x) + f32::from(super::theme::spx(10.)))
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );

        for (col_idx, title) in titles.iter().enumerate() {
            let sort = sort_cols[col_idx];
            let active = self.connections_ui.sort == sort;
            let indicator = if active {
                if self.connections_ui.descending {
                    " ⌄"
                } else {
                    " ⌃"
                }
            } else {
                ""
            };
            let cell_title = format!("{title}{indicator}");
            let right_aligned = matches!(col_idx, 1 | 4 | 6);

            let mut cell = horizontal()
                .id(("conn-col", col_idx))
                .h_full()
                .when(right_aligned, |d| {
                    d.pr(super::theme::spx(12.)).justify_end()
                })
                .when(col_idx == 7, |d| {
                    d.flex_1().min_w(px(96.)).pr(super::theme::spx(12.))
                })
                .when(!right_aligned && col_idx != 7, |d| d.pr_2())
                .gap_1()
                .when(col_idx < 7, |d| d.w(px(widths[col_idx])).flex_shrink_0())
                .when(active, |d| d.text_color(rgb(p.ink)))
                .cursor_pointer()
                .hover(move |h| h.bg(rgb(p.row_hover)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.connections_ui.sort == sort {
                        this.connections_ui.descending = !this.connections_ui.descending;
                    } else {
                        this.connections_ui.sort = sort;
                        this.connections_ui.descending = matches!(
                            sort,
                            ConnectionSort::Pid
                                | ConnectionSort::LocalPort
                                | ConnectionSort::RemotePort
                        );
                    }
                    this.connections_ui.filter_menu = None;
                    this.connections_ui.context_menu = None;
                    this.connections_ui
                        .scroll
                        .scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }));

            if col_idx == 2 || col_idx == 7 {
                let (btn_id, menu_kind, filter_active, tip, bounds_cell) = if col_idx == 2 {
                    (
                        "conn-proto-filter",
                        ConnectionFilterMenu::Protocol,
                        proto_filter_active,
                        proto_filter_tip.clone(),
                        proto_bounds.clone(),
                    )
                } else {
                    (
                        "conn-state-filter",
                        ConnectionFilterMenu::State,
                        state_filter_active,
                        state_filter_tip.clone(),
                        state_bounds.clone(),
                    )
                };
                cell = cell
                    .child(div().flex_1().truncate().child(cell_title))
                    .child(
                        horizontal()
                            .id(btn_id)
                            .relative()
                            .justify_center()
                            .size(super::theme::spx(22.))
                            .rounded(super::theme::spx(4.))
                            .cursor_pointer()
                            .when(filter_active, |d| d.bg(rgba(p.blue_soft_rgba)))
                            .hover(move |h| h.bg(rgb(p.button_hover)))
                            .when(!suppress_tips, |d| {
                                d.tooltip(move |_, cx| {
                                    cx.new(|_| ConnectionTip(tip.clone())).into()
                                })
                            })
                            .child(
                                gpui::canvas(move |b, _, _| bounds_cell.set(b), |_, _, _, _| {})
                                    .absolute()
                                    .inset_0(),
                            )
                            .child(if filter_active {
                                glyph_colored("filter_funnel", 13. * scale, p.blue)
                            } else {
                                glyph_colored("chevron_down", 13. * scale, p.muted)
                            })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if this.connections_ui.filter_menu == Some(menu_kind) {
                                    this.connections_ui.filter_menu = None;
                                } else {
                                    this.connections_ui.filter_menu = Some(menu_kind);
                                }
                                this.connections_ui.context_menu = None;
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
                    .p_5()
                    .text_color(rgb(p.muted))
                    .child(label(&self.connections_l10n["loading"]))
            } else if let Some(err) = &snap.error
                && snap.items.is_empty()
            {
                horizontal()
                    .p_5()
                    .gap_3()
                    .child(div().text_color(rgb(p.red)).child(err.clone()))
                    .child(
                        div()
                            .id("conn-retry")
                            .cursor_pointer()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(p.edge))
                            .bg(rgb(p.card))
                            .text_size(super::theme::fpx(12.))
                            .text_color(rgb(p.blue))
                            .hover(move |h| h.bg(rgb(p.button_hover)))
                            .child(label(&self.common["retry"]))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_connections(true, cx);
                            })),
                    )
            } else {
                let pure_port = pure_port_query(&self.connections_ui.query);
                let hidden_by_system = is_hidden_by_system(
                    &snap.items,
                    &self.connections_ui.marks,
                    self.connections_ui.hide_system,
                    &self.app_settings.hide_rules,
                    self.connections_ui.protocol_filter,
                    self.connections_ui.state_filter,
                    &self.connections_ui.query,
                    &self.connections_l10n,
                );

                if hidden_by_system {
                    horizontal()
                        .p_5()
                        .gap_3()
                        .child(
                            div()
                                .text_color(rgb(p.muted))
                                .child(label(&self.processes_l10n["visibility"]["empty"])),
                        )
                        .child(
                            div()
                                .id("conn-show-all-clear")
                                .cursor_pointer()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(p.edge))
                                .bg(rgb(p.card))
                                .text_size(super::theme::fpx(12.))
                                .text_color(rgb(p.blue))
                                .hover(move |h| h.bg(rgb(p.button_hover)))
                                .child(label(&self.processes_l10n["visibility"]["clear"]))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.connections_ui.hide_system = false;
                                    this.connections_ui.protocol_filter = ProtocolFilter::All;
                                    this.connections_ui.state_filter = StateFilter::All;
                                    this.connections_ui.query.clear();
                                    this.connections_ui
                                        .scroll
                                        .scroll_to_item(0, ScrollStrategy::Top);
                                    cx.notify();
                                })),
                        )
                } else {
                    let msg = if let Some(port) = pure_port {
                        label(&self.connections_l10n["noMatchPort"])
                            .replace("{port}", &port.to_string())
                    } else {
                        label(&self.connections_l10n["noMatch"])
                    };
                    let has_filter = proto_filter_active
                        || state_filter_active
                        || !self.connections_ui.query.trim().is_empty();
                    horizontal()
                        .p_5()
                        .gap_3()
                        .child(div().text_color(rgb(p.muted)).child(msg))
                        .when(has_filter, |d| {
                            d.child(
                                div()
                                    .id("conn-clear-filter")
                                    .cursor_pointer()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(rgb(p.edge))
                                    .bg(rgb(p.card))
                                    .text_size(super::theme::fpx(12.))
                                    .text_color(rgb(p.blue))
                                    .hover(move |h| h.bg(rgb(p.button_hover)))
                                    .child(label(&self.connections_l10n["clearFilter"]))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.connections_ui.protocol_filter = ProtocolFilter::All;
                                        this.connections_ui.state_filter = StateFilter::All;
                                        this.connections_ui.query.clear();
                                        this.connections_ui
                                            .scroll
                                            .scroll_to_item(0, ScrollStrategy::Top);
                                        cx.notify();
                                    })),
                            )
                        })
                }
            };
            div().flex_1().min_h_0().child(empty_view)
        } else {
            let view = cx.entity().downgrade();
            let total_visible = visible.rows.len();
            let selected = self.connections_ui.selected.clone();
            let icons = self.icons.clone();
            let icon_cache = self.icon_cache.clone();
            let logo = self.logo.clone();
            let common = self.common;
            let l10n = self.connections_l10n;
            let is_apps_view = self.connections_ui.view == ConnectionView::Apps;
            let is_searching = !self.connections_ui.query.trim().is_empty();
            let overlay_open = self.connections_ui.filter_menu.is_some()
                || self.connections_ui.context_menu.is_some();
            let suppress_row_tips = suppress_tips;
            let pinned_tip = label(&common["marks"]["pinned"]);
            let snap_items = snap.clone();
            let visible_rows = visible.clone();
            let table_left_list = table_left.clone();

            let list = uniform_list("connections", total_visible, move |range, _, _| {
                range
                    .map(|row_idx| {
                        let show_pin_sep = visible_rows.last_pinned_index == Some(row_idx)
                            && row_idx + 1 < total_visible;

                        match &visible_rows.rows[row_idx] {
                            VisibleConnectionRow::Group {
                                key,
                                app_key,
                                display_name,
                                pid,
                                icon_keys,
                                count,
                                expanded,
                                has_pinned,
                            } => {
                                let is_selected = selected.as_deref() == Some(key.as_str());
                                let icon = resolve_connection_icon(
                                    &icons,
                                    &icon_cache,
                                    *pid,
                                    icon_keys,
                                    &logo,
                                );
                                let missing_icon = icon.is_none();
                                let fallback_color =
                                    if *pid == Some(0) { p.subtle } else { p.muted };
                                let pid_text = pid
                                    .filter(|&p| p > 0)
                                    .map(|p| p.to_string())
                                    .unwrap_or_default();
                                let name_color = if *pid == Some(0) { p.subtle } else { p.ink };

                                let toggle_view = view.clone();
                                let toggle_app = app_key.clone();
                                let left_view = view.clone();
                                let right_view = view.clone();
                                let row_table_left = table_left_list.clone();
                                let left_key = key.clone();
                                let left_app = app_key.clone();
                                let right_key = key.clone();
                                let right_app = app_key.clone();

                                horizontal()
                                    .id(("conn-grp", row_idx))
                                    .relative()
                                    .h(super::theme::row_height(30.))
                                    .w_full()
                                    .px(super::theme::spx(10.))
                                    .cursor_pointer()
                                    .when(is_selected, |d| d.bg(rgb(p.row_selected)))
                                    .when(!is_selected, |d| {
                                        d.hover(move |h| h.bg(rgb(p.row_hover)))
                                    })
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
                                                .w(super::theme::spx(3.))
                                                .bg(rgb(p.blue)),
                                        )
                                    })
                                    .child(
                                        horizontal()
                                            .w(px(widths[0]))
                                            .flex_shrink_0()
                                            .pr_2()
                                            .gap(super::theme::spx(6.))
                                            .min_w_0()
                                            .overflow_hidden()
                                            .child({
                                                let mut chev = horizontal()
                                                    .id(("conn-grp-toggle", row_idx))
                                                    .justify_center()
                                                    .size(super::theme::spx(16.))
                                                    .flex_shrink_0()
                                                    .rounded(super::theme::spx(3.))
                                                    .child(glyph_colored(
                                                        if *expanded {
                                                            "chevron_down"
                                                        } else {
                                                            "chevron_right"
                                                        },
                                                        12. * scale,
                                                        p.muted,
                                                    ));
                                                if !is_searching {
                                                    chev = chev
                                                        .hover(move |h| h.bg(rgb(p.button_hover)))
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            |_, _, cx| cx.stop_propagation(),
                                                        )
                                                        .on_click(move |_, _, cx| {
                                                            cx.stop_propagation();
                                                            let _ = toggle_view.update(
                                                                cx,
                                                                |this, cx| {
                                                                    if !this
                                                                        .connections_ui
                                                                        .opened_groups
                                                                        .insert(toggle_app.clone())
                                                                    {
                                                                        this.connections_ui
                                                                            .opened_groups
                                                                            .remove(&toggle_app);
                                                                    }
                                                                    cx.notify();
                                                                },
                                                            );
                                                        });
                                                }
                                                chev
                                            })
                                            .when_some(icon, |d, image| {
                                                d.child(
                                                    image
                                                        .size(super::theme::spx(16.))
                                                        .flex_shrink_0(),
                                                )
                                            })
                                            .when(missing_icon, |d| {
                                                d.child(
                                                    horizontal()
                                                        .justify_center()
                                                        .size(super::theme::spx(16.))
                                                        .flex_shrink_0()
                                                        .child(glyph_colored(
                                                            "app_window",
                                                            15. * scale,
                                                            fallback_color,
                                                        )),
                                                )
                                            })
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .flex_shrink(1.)
                                                    .truncate()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(name_color))
                                                    .child(display_name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .rounded_full()
                                                    .px(super::theme::spx(6.))
                                                    .bg(rgb(p.surface_pill))
                                                    .text_size(super::theme::fpx(11.))
                                                    .text_color(rgb(p.muted))
                                                    .child(count.to_string()),
                                            )
                                            .when(*has_pinned, |d| {
                                                let p_tip = pinned_tip.clone();
                                                d.child(
                                                    div()
                                                        .id(("conn-grp-pin", row_idx))
                                                        .ml_auto()
                                                        .flex_shrink_0()
                                                        .when(!suppress_row_tips, |d| {
                                                            d.tooltip(move |_, cx| {
                                                                cx.new(|_| {
                                                                    ConnectionTip(p_tip.clone())
                                                                })
                                                                .into()
                                                            })
                                                        })
                                                        .child(glyph_colored(
                                                            "pin",
                                                            12. * scale,
                                                            p.muted,
                                                        )),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .w(px(widths[1]))
                                            .flex_shrink_0()
                                            .pr(super::theme::spx(12.))
                                            .truncate()
                                            .text_right()
                                            .text_color(rgb(p.subtle))
                                            .child(pid_text),
                                    )
                                    .child(div().w(px(widths[2])).flex_shrink_0())
                                    .child(div().w(px(widths[3])).flex_shrink_0())
                                    .child(div().w(px(widths[4])).flex_shrink_0())
                                    .child(div().w(px(widths[5])).flex_shrink_0())
                                    .child(div().w(px(widths[6])).flex_shrink_0())
                                    .child(div().flex_1().min_w(px(96.)))
                                    .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                                        let _ = left_view.update(cx, |this, cx| {
                                            let had_overlay = overlay_open
                                                || this.connections_ui.context_menu.is_some()
                                                || this.connections_ui.filter_menu.is_some();
                                            this.search = false;
                                            this.connections_ui.filter_menu = None;
                                            this.connections_ui.context_menu = None;
                                            this.connections_ui.selected = Some(left_key.clone());
                                            if !had_overlay
                                                && event.click_count >= 2
                                                && !is_searching
                                            {
                                                if !this
                                                    .connections_ui
                                                    .opened_groups
                                                    .insert(left_app.clone())
                                                {
                                                    this.connections_ui
                                                        .opened_groups
                                                        .remove(&left_app);
                                                }
                                            }
                                            cx.notify();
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
                                            this.connections_ui.filter_menu = None;
                                            this.connections_ui.selected = Some(right_key.clone());
                                            this.connections_ui.context_menu =
                                                Some(ConnectionContextMenu {
                                                    target: ConnectionMenuTarget::Group {
                                                        app_key: right_app.clone(),
                                                    },
                                                    position: pos,
                                                    column: col,
                                                    copy_open: false,
                                                });
                                            cx.notify();
                                        });
                                    })
                            }
                            VisibleConnectionRow::Item {
                                index,
                                depth,
                                pinned,
                                note,
                            } => {
                                let item = &snap_items.items[*index];
                                let item_key = item.row_key.clone();
                                let is_selected = selected.as_deref() == Some(item_key.as_str());
                                let is_pinned = *pinned;
                                let note = note.clone();
                                let pid = item.pid;

                                let icon_keys = item.icon_lookup_keys();
                                let icon = resolve_connection_icon(
                                    &icons,
                                    &icon_cache,
                                    Some(pid),
                                    &icon_keys,
                                    &logo,
                                );
                                let missing_icon = icon.is_none();
                                let is_dimmed_name = pid == 0 || item.process_name.is_empty();
                                let fallback_color = if pid == 0 { p.subtle } else { p.muted };
                                let disp_name = connection_display_name(item, &l10n);
                                let pid_text = if pid > 0 {
                                    pid.to_string()
                                } else {
                                    String::new()
                                };

                                let proto_text = item.protocol.display_upper();
                                let is_v6 = item.ipv6;
                                let local_addr = item.local_address.clone();
                                let local_port = item.local_port.to_string();
                                let remote_addr = item.remote_address.clone().unwrap_or_default();
                                let remote_port =
                                    item.remote_port.map(|p| p.to_string()).unwrap_or_default();

                                let dot_color = state_dot_color(item.state, p);
                                let (state_text, state_text_color) = match item.state {
                                    Some(st @ (TcpState::Established | TcpState::Listen)) => {
                                        (connection_state_label(st, &l10n), p.ink)
                                    }
                                    Some(st) => (connection_state_label(st, &l10n), p.muted),
                                    None => (String::new(), p.muted),
                                };

                                let note_max_w = (widths[0] * 0.40).clamp(54., 112.);
                                let left_view = view.clone();
                                let right_view = view.clone();
                                let row_table_left = table_left_list.clone();
                                let left_key = item_key.clone();
                                let right_key = item_key;
                                let p_tip = pinned_tip.clone();
                                let local_tip = local_addr.clone();
                                let remote_tip = remote_addr.clone();
                                let has_remote_addr = !remote_addr.is_empty();

                                horizontal()
                                    .id(("conn-row", *index))
                                    .relative()
                                    .h(super::theme::row_height(30.))
                                    .w_full()
                                    .px(super::theme::spx(10.))
                                    .cursor_pointer()
                                    .when(is_selected, |d| d.bg(rgb(p.row_selected)))
                                    .when(!is_selected, |d| {
                                        d.hover(move |h| h.bg(rgb(p.row_hover)))
                                    })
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
                                                .w(super::theme::spx(3.))
                                                .bg(rgb(p.blue)),
                                        )
                                    })
                                    .child(
                                        horizontal()
                                            .w(px(widths[0]))
                                            .flex_shrink_0()
                                            .pr_2()
                                            .when(*depth > 0, |d| d.pl(super::theme::spx(18.)))
                                            .gap(super::theme::spx(6.))
                                            .min_w_0()
                                            .overflow_hidden()
                                            .when(is_apps_view && *depth == 0, |d| {
                                                d.child(
                                                    div().w(super::theme::spx(16.)).flex_shrink_0(),
                                                )
                                            })
                                            .when_some(icon, |d, image| {
                                                d.child(
                                                    image
                                                        .size(super::theme::spx(16.))
                                                        .flex_shrink_0(),
                                                )
                                            })
                                            .when(missing_icon, |d| {
                                                d.child(
                                                    horizontal()
                                                        .justify_center()
                                                        .size(super::theme::spx(16.))
                                                        .flex_shrink_0()
                                                        .child(glyph_colored(
                                                            "app_window",
                                                            15. * scale,
                                                            fallback_color,
                                                        )),
                                                )
                                            })
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .flex_shrink(1.)
                                                    .truncate()
                                                    .text_color(rgb(if is_dimmed_name {
                                                        p.subtle
                                                    } else {
                                                        p.ink
                                                    }))
                                                    .child(disp_name),
                                            )
                                            .when_some(note, |d, note_text| {
                                                let full_note = note_text.clone();
                                                d.child(
                                                    horizontal()
                                                        .id(("conn-note", *index))
                                                        .h(super::theme::fpx(20.))
                                                        .px(super::theme::spx(6.))
                                                        .gap(super::theme::spx(4.))
                                                        .rounded(super::theme::spx(4.))
                                                        .bg(rgba(p.blue_soft_rgba))
                                                        .text_color(rgb(p.blue))
                                                        .text_size(super::theme::fpx(11.))
                                                        .max_w(px(note_max_w))
                                                        .min_w_0()
                                                        .flex_shrink(1.)
                                                        .when(!suppress_row_tips, |d| {
                                                            d.tooltip(move |_, cx| {
                                                                cx.new(|_| {
                                                                    ConnectionTip(full_note.clone())
                                                                })
                                                                .into()
                                                            })
                                                        })
                                                        .child(div().flex_shrink_0().child(
                                                            glyph_colored(
                                                                "note",
                                                                11. * scale,
                                                                p.blue,
                                                            ),
                                                        ))
                                                        .child(
                                                            div()
                                                                .min_w_0()
                                                                .truncate()
                                                                .child(note_text),
                                                        ),
                                                )
                                            })
                                            .when(is_pinned, |d| {
                                                d.child(
                                                    div()
                                                        .id(("conn-pin", *index))
                                                        .ml_auto()
                                                        .flex_shrink_0()
                                                        .when(!suppress_row_tips, |d| {
                                                            d.tooltip(move |_, cx| {
                                                                cx.new(|_| {
                                                                    ConnectionTip(p_tip.clone())
                                                                })
                                                                .into()
                                                            })
                                                        })
                                                        .child(glyph_colored(
                                                            "pin",
                                                            12. * scale,
                                                            p.muted,
                                                        )),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .w(px(widths[1]))
                                            .flex_shrink_0()
                                            .pr(super::theme::spx(12.))
                                            .truncate()
                                            .text_right()
                                            .text_color(rgb(p.subtle))
                                            .child(pid_text),
                                    )
                                    .child(
                                        horizontal()
                                            .w(px(widths[2]))
                                            .flex_shrink_0()
                                            .pr_2()
                                            .gap(super::theme::spx(5.))
                                            .child(div().text_color(rgb(p.ink)).child(proto_text))
                                            .when(is_v6, |d| {
                                                d.child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .px(super::theme::spx(5.))
                                                        .rounded_full()
                                                        .border_1()
                                                        .border_color(rgb(p.edge_strong))
                                                        .text_size(super::theme::fpx(10.5))
                                                        .line_height(super::theme::fpx(14.))
                                                        .text_color(rgb(p.muted))
                                                        .child("v6"),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id(("conn-local", *index))
                                            .w(px(widths[3]))
                                            .flex_shrink_0()
                                            .pr_2()
                                            .font_family(super::theme::mono_font())
                                            .text_size(super::theme::fpx(12.))
                                            .truncate()
                                            .text_color(rgb(p.ink))
                                            .when(!suppress_row_tips, |d| {
                                                d.tooltip(move |_, cx| {
                                                    cx.new(|_| ConnectionTip(local_tip.clone()))
                                                        .into()
                                                })
                                            })
                                            .child(local_addr),
                                    )
                                    .child(
                                        div()
                                            .w(px(widths[4]))
                                            .flex_shrink_0()
                                            .pr(super::theme::spx(12.))
                                            .font_family(super::theme::mono_font())
                                            .text_size(super::theme::fpx(12.))
                                            .text_right()
                                            .text_color(rgb(p.ink))
                                            .child(local_port),
                                    )
                                    .child(
                                        div()
                                            .id(("conn-remote", *index))
                                            .w(px(widths[5]))
                                            .flex_shrink_0()
                                            .pr_2()
                                            .font_family(super::theme::mono_font())
                                            .text_size(super::theme::fpx(12.))
                                            .truncate()
                                            .text_color(rgb(p.subtle))
                                            .when(has_remote_addr && !suppress_row_tips, |d| {
                                                d.tooltip(move |_, cx| {
                                                    cx.new(|_| ConnectionTip(remote_tip.clone()))
                                                        .into()
                                                })
                                            })
                                            .child(remote_addr),
                                    )
                                    .child(
                                        div()
                                            .w(px(widths[6]))
                                            .flex_shrink_0()
                                            .pr(super::theme::spx(12.))
                                            .font_family(super::theme::mono_font())
                                            .text_size(super::theme::fpx(12.))
                                            .text_right()
                                            .text_color(rgb(p.subtle))
                                            .child(remote_port),
                                    )
                                    .child(
                                        horizontal()
                                            .flex_1()
                                            .min_w(px(96.))
                                            .pr(super::theme::spx(12.))
                                            .gap(super::theme::spx(7.))
                                            .child(
                                                div()
                                                    .size(super::theme::spx(7.))
                                                    .rounded_full()
                                                    .flex_shrink_0()
                                                    .bg(rgb(dot_color)),
                                            )
                                            .when(!state_text.is_empty(), |d| {
                                                d.child(
                                                    div()
                                                        .truncate()
                                                        .text_color(rgb(state_text_color))
                                                        .child(state_text),
                                                )
                                            }),
                                    )
                                    .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                                        let _ = left_view.update(cx, |this, cx| {
                                            let had_overlay = overlay_open
                                                || this.connections_ui.context_menu.is_some()
                                                || this.connections_ui.filter_menu.is_some();
                                            this.search = false;
                                            this.connections_ui.filter_menu = None;
                                            this.connections_ui.context_menu = None;
                                            this.connections_ui.selected = Some(left_key.clone());
                                            if !had_overlay && event.click_count >= 2 && pid != 0 {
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
                                            this.connections_ui.filter_menu = None;
                                            this.connections_ui.selected = Some(right_key.clone());
                                            this.connections_ui.context_menu =
                                                Some(ConnectionContextMenu {
                                                    target: ConnectionMenuTarget::Connection {
                                                        row_key: right_key.clone(),
                                                    },
                                                    position: pos,
                                                    column: col,
                                                    copy_open: false,
                                                });
                                            cx.notify();
                                        });
                                    })
                            }
                        }
                    })
                    .collect()
            })
            .track_scroll(&self.connections_ui.scroll)
            .w_full()
            .flex_1();

            div()
                .flex()
                .relative()
                .flex_1()
                .min_h_0()
                .child(list)
                .child(columns::scrollbar_with_id(
                    "connections-scrollbar",
                    self.connections_ui.scroll.clone(),
                ))
        };

        let summary_text = format!(
            "{} {} · {} {} · UDP {}",
            label(&self.connections_l10n["state"]["listen"]),
            snap.counts.listen,
            label(&self.connections_l10n["state"]["established"]),
            snap.counts.established,
            snap.counts.udp,
        );

        let card_footer = horizontal()
            .h(super::theme::row_height(32.))
            .flex_shrink_0()
            .px(super::theme::spx(12.))
            .justify_between()
            .border_t_1()
            .border_color(rgb(p.edge))
            .text_size(super::theme::fpx(12.))
            .text_color(rgb(p.muted))
            .child(summary_text)
            .child(label(&self.connections_l10n["note"]));

        column()
            .flex_1()
            .min_h_0()
            .text_size(super::theme::fpx(13.))
            .line_height(super::theme::fpx(18.))
            .text_color(rgb(p.ink))
            .border_1()
            .border_color(rgb(p.edge))
            .rounded_lg()
            .overflow_hidden()
            .bg(rgba(p.card_subtle_rgba))
            .child(header)
            .child(body)
            .child(card_footer)
    }

    pub(super) fn connection_filter_menu(
        &self,
        menu: ConnectionFilterMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = super::theme::palette();
        let ui_scale = super::theme::ui_scale();
        let scale = ui_scale.max(super::theme::font_ratio());
        let viewport = window.viewport_size();
        let proto_bounds = self.connections_ui.protocol_filter_bounds.get();
        let state_bounds = self.connections_ui.state_filter_bounds.get();
        let bounds = match menu {
            ConnectionFilterMenu::Protocol => proto_bounds,
            ConnectionFilterMenu::State => state_bounds,
        };
        let menu_w = px(136. * scale);
        let row_h = f32::from(super::theme::row_height(30.));
        let est_h = match menu {
            ConnectionFilterMenu::Protocol => px(5. * row_h + 16. * ui_scale),
            ConnectionFilterMenu::State => px(3. * row_h + 16. * ui_scale),
        };
        let left = (bounds.right() - menu_w)
            .min(viewport.width - menu_w - px(14.))
            .max(px(14.));
        let top = if bounds.bottom() + px(4.) + est_h <= viewport.height - px(14.) {
            bounds.bottom() + px(4.)
        } else {
            (bounds.top() - est_h - px(4.)).max(px(14.))
        };

        let all_label = label(&self.connections_l10n["filter"]["all"]["label"]);

        let mut panel = column()
            .id("conn-filter-menu")
            .absolute()
            .top(top)
            .left(left)
            .w(menu_w)
            .p(super::theme::spx(4.))
            .occlude()
            .bg(rgb(p.menu_bg))
            .border_1()
            .border_color(rgb(p.edge_strong))
            .rounded_lg()
            .shadow_md()
            .text_color(rgb(p.ink))
            .on_mouse_down_out(
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    if proto_bounds.contains(&event.position)
                        || state_bounds.contains(&event.position)
                    {
                        return;
                    }
                    this.connections_ui.filter_menu = None;
                    cx.notify();
                }),
            );

        match menu {
            ConnectionFilterMenu::Protocol => {
                let options = [
                    ProtocolFilter::All,
                    ProtocolFilter::Tcp,
                    ProtocolFilter::Tcp6,
                    ProtocolFilter::Udp,
                    ProtocolFilter::Udp6,
                ]
                .into_iter()
                .map(|opt| {
                    let title = match opt.locale_key() {
                        Some(k) => label(&self.connections_l10n["protocolFilter"][k]),
                        None => all_label.clone(),
                    };
                    (opt, title)
                });
                panel = panel.children(options.enumerate().map(|(i, (opt, title))| {
                    let checked = self.connections_ui.protocol_filter == opt;
                    horizontal()
                        .id(("conn-proto-opt", i))
                        .h(super::theme::row_height(30.))
                        .px(super::theme::spx(8.))
                        .gap(super::theme::spx(8.))
                        .rounded_md()
                        .cursor_pointer()
                        .hover(move |h| h.bg(rgb(p.menu_hover)))
                        .child(
                            div()
                                .w(super::theme::spx(16.))
                                .flex()
                                .justify_center()
                                .when(checked, |d| {
                                    d.child(glyph_colored("check", 14. * ui_scale, p.blue))
                                }),
                        )
                        .child(
                            div()
                                .text_size(super::theme::fpx(12.5))
                                .text_color(rgb(if checked { p.blue } else { p.ink }))
                                .child(title),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.connections_ui.protocol_filter = opt;
                            this.connections_ui.filter_menu = None;
                            this.connections_ui
                                .scroll
                                .scroll_to_item(0, ScrollStrategy::Top);
                            cx.notify();
                        }))
                }));
            }
            ConnectionFilterMenu::State => {
                let options = [
                    StateFilter::All,
                    StateFilter::Listen,
                    StateFilter::Established,
                ]
                .into_iter()
                .map(|opt| {
                    let title = label(&self.connections_l10n["filter"][opt.locale_key()]["label"]);
                    (opt, title)
                });
                panel = panel.children(options.enumerate().map(|(i, (opt, title))| {
                    let checked = self.connections_ui.state_filter == opt;
                    horizontal()
                        .id(("conn-state-opt", i))
                        .h(super::theme::row_height(30.))
                        .px(super::theme::spx(8.))
                        .gap(super::theme::spx(8.))
                        .rounded_md()
                        .cursor_pointer()
                        .hover(move |h| h.bg(rgb(p.menu_hover)))
                        .child(
                            div()
                                .w(super::theme::spx(16.))
                                .flex()
                                .justify_center()
                                .when(checked, |d| {
                                    d.child(glyph_colored("check", 14. * ui_scale, p.blue))
                                }),
                        )
                        .child(
                            div()
                                .text_size(super::theme::fpx(12.5))
                                .text_color(rgb(if checked { p.blue } else { p.ink }))
                                .child(title),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.connections_ui.state_filter = opt;
                            this.connections_ui.filter_menu = None;
                            this.connections_ui
                                .scroll
                                .scroll_to_item(0, ScrollStrategy::Top);
                            cx.notify();
                        }))
                }));
            }
        }
        panel
    }

    pub(super) fn connection_context_menu(
        &self,
        menu: ConnectionContextMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = super::theme::palette();
        let ui_scale = super::theme::ui_scale();
        let scale = ui_scale.max(super::theme::font_ratio());
        let menu_w = MENU_WIDTH * scale;
        let sub_w = COPY_SUBMENU_WIDTH * scale;
        let row_h = f32::from(super::theme::row_height(30.));
        let div_h = f32::from(super::theme::spx(9.));
        let viewport = window.viewport_size();
        let vw = f32::from(viewport.width);
        let vh = f32::from(viewport.height);
        let titles =
            connection_column_titles(&self.connections_l10n, &self.common, &self.processes_l10n);
        let busy = self.connections_ui.busy;

        match menu.target {
            ConnectionMenuTarget::Connection { row_key } => {
                let Some(item) = self
                    .connections_ui
                    .snapshot
                    .items
                    .iter()
                    .find(|it| it.row_key == row_key)
                    .cloned()
                else {
                    return div().into_any_element();
                };

                let mark_key = item.mark_key.clone();
                let is_pinned = mark_key
                    .as_deref()
                    .is_some_and(|k| self.connections_ui.marks.is_pinned(k));
                let existing_note = mark_key
                    .as_deref()
                    .and_then(|k| self.connections_ui.marks.note(k))
                    .map(str::to_owned);
                let has_note = existing_note.is_some();

                let item_count = if has_note { 7 } else { 6 };
                let est_h = item_count as f32 * row_h + 2. * div_h + 10. * ui_scale;
                let left = f32::from(menu.position.x).min(vw - menu_w - 14.).max(14.);
                let top = f32::from(menu.position.y).min(vh - est_h - 14.).max(14.);

                let can_go_to = item.pid != 0 && !item.process_name.is_empty();
                let can_end = item.can_end_process() && !busy;
                let can_close = item.can_close() && !busy;
                let can_mark = mark_key.is_some();
                let disp_name = connection_display_name(&item, &self.connections_l10n);
                let end_label = if !item.process_name.is_empty() {
                    label(&self.connections_l10n["menu"]["end"])
                        .replace("{name}", &item.process_name)
                } else {
                    label(&self.common["endProcess"])
                };

                let main_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
                let sub_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));

                let mut panel = column()
                    .id("conn-context-menu")
                    .absolute()
                    .top(px(top))
                    .left(px(left))
                    .w(px(menu_w))
                    .p(super::theme::spx(4.))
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
                            this.connections_ui.context_menu = None;
                            cx.notify();
                        })
                    });

                // 1: Go to process
                {
                    let pid = item.pid;
                    let mut row = conn_menu_item_shell(("conn-ctx", 0), can_go_to, false, p)
                        .on_hover(close_copy_hover(cx))
                        .child(glyph_colored(
                            "go_to",
                            14. * ui_scale,
                            if can_go_to { p.ink } else { p.disabled },
                        ))
                        .child(div().flex_1().child(label(&self.common["goToProcess"])));
                    if can_go_to {
                        row = row.on_click(cx.listener(move |this, _, _, cx| {
                            this.connections_ui.context_menu = None;
                            this.reveal_process(pid, cx);
                        }));
                    }
                    panel = panel.child(row);
                }

                // 2: End process
                {
                    let target = EndProcessTarget {
                        pid: item.pid,
                        start_time: item.start_time,
                        name: item.process_name.clone(),
                        uid: item.uid,
                    };
                    let modal_name = item.process_name.clone();
                    let mut row = conn_menu_item_shell(("conn-ctx", 1), can_end, true, p)
                        .on_hover(close_copy_hover(cx))
                        .child(glyph_colored(
                            "end_circle",
                            14. * ui_scale,
                            if can_end { p.red } else { p.disabled },
                        ))
                        .child(div().flex_1().truncate().child(end_label));
                    if can_end {
                        row = row.on_click(cx.listener(move |this, _, _, cx| {
                            this.connections_ui.context_menu = None;
                            if this.app_settings.confirm_end_process {
                                this.connections_ui.end_modal = Some(EndProcessModal {
                                    name: modal_name.clone(),
                                    targets: vec![target.clone()],
                                });
                                cx.notify();
                            } else {
                                this.run_end_processes(
                                    modal_name.clone(),
                                    vec![target.clone()],
                                    cx,
                                );
                            }
                        }));
                    }
                    panel = panel.child(row);
                }

                // 3: Close connection
                {
                    let close_item = item.clone();
                    let mut row = conn_menu_item_shell(("conn-ctx", 2), can_close, false, p)
                        .on_hover(close_copy_hover(cx))
                        .child(glyph_colored(
                            "dismiss",
                            14. * ui_scale,
                            if can_close { p.ink } else { p.disabled },
                        ))
                        .child(
                            div()
                                .flex_1()
                                .child(label(&self.connections_l10n["menu"]["close"])),
                        );
                    if can_close {
                        row = row.on_click(cx.listener(move |this, _, _, cx| {
                            this.connections_ui.context_menu = None;
                            this.run_close_connection(close_item.clone(), cx);
                        }));
                    }
                    panel = panel.child(row);
                }

                panel = panel.child(conn_menu_divider(p));

                // 4: Copy >
                {
                    let copy_row = conn_menu_item_shell(("conn-ctx", 3), true, false, p)
                        .when(menu.copy_open, move |d| d.bg(rgb(p.menu_hover)))
                        .child(glyph_colored("copy", 14. * ui_scale, p.ink))
                        .child(div().flex_1().child(label(&self.common["edit"]["copy"])))
                        .child(glyph_colored("chevron_right", 13. * ui_scale, p.muted))
                        .on_hover(cx.listener(|this, over: &bool, _, cx| {
                            if *over
                                && let Some(m) = &mut this.connections_ui.context_menu
                                && !m.copy_open
                            {
                                m.copy_open = true;
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(m) = &mut this.connections_ui.context_menu {
                                m.copy_open = true;
                                cx.notify();
                            }
                        }));
                    panel = panel.child(copy_row);
                }

                panel = panel.child(conn_menu_divider(p));

                // 5: Pin / Unpin
                {
                    let pin_key = mark_key.clone();
                    let mut row = conn_menu_item_shell(("conn-ctx", 4), can_mark, false, p)
                        .on_hover(close_copy_hover(cx))
                        .child(glyph_colored(
                            if is_pinned { "unpin" } else { "pin" },
                            14. * ui_scale,
                            if can_mark { p.ink } else { p.disabled },
                        ))
                        .child(div().flex_1().child(label(
                            &self.common["marks"][if is_pinned { "unpin" } else { "pin" }],
                        )));
                    if let Some(key) = pin_key {
                        row = row.on_click(cx.listener(move |this, _, _, cx| {
                            this.connections_ui.context_menu = None;
                            if let Err(err) = this.connections_ui.marks.toggle_pin(&key) {
                                this.show_toast(err, true, cx);
                            } else {
                                cx.notify();
                            }
                        }));
                    }
                    panel = panel.child(row);
                }

                // 6: Add / Edit note
                {
                    let note_key = mark_key.clone();
                    let note_title = disp_name.clone();
                    let endpoint = if note_key.as_deref().is_some_and(|k| k.contains("|remote|"))
                        && let Some(remote_ep) = item.format_remote_endpoint()
                    {
                        remote_ep
                    } else {
                        item.format_local_endpoint()
                    };
                    let note_sub = format!("{} · {endpoint}", item.protocol.copy_label(item.ipv6));
                    let draft = existing_note.unwrap_or_default();
                    let mut row = conn_menu_item_shell(("conn-ctx", 5), can_mark, false, p)
                        .on_hover(close_copy_hover(cx))
                        .child(glyph_colored(
                            "note",
                            14. * ui_scale,
                            if can_mark { p.ink } else { p.disabled },
                        ))
                        .child(div().flex_1().child(label(
                            &self.common["marks"][if has_note { "editNote" } else { "addNote" }],
                        )));
                    if let Some(key) = note_key {
                        row = row.on_click(cx.listener(move |this, _, w, cx| {
                            this.connections_ui.context_menu = None;
                            this.focus.focus(w, cx);
                            this.text_input = Default::default();
                            this.connections_ui.note_modal = Some(ConnectionNoteModal {
                                mark_key: key.clone(),
                                title: note_title.clone(),
                                subtitle: note_sub.clone(),
                                draft: draft.clone(),
                                had_note: has_note,
                            });
                            cx.notify();
                        }));
                    }
                    panel = panel.child(row);
                }

                // 7: Delete note (only if note exists)
                if has_note && let Some(del_key) = mark_key {
                    let row = conn_menu_item_shell(("conn-ctx", 6), true, false, p)
                        .on_hover(close_copy_hover(cx))
                        .child(glyph_colored("trash", 14. * ui_scale, p.ink))
                        .child(
                            div()
                                .flex_1()
                                .child(label(&self.common["marks"]["deleteNote"])),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.connections_ui.context_menu = None;
                            if let Err(err) = this.connections_ui.marks.remove_note(&del_key) {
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

                let clicked_col_copy =
                    clicked_column_copy_item(&item, menu.column, &titles, &self.connections_l10n);

                let copy_item_top = top + 4. * ui_scale + 3. * row_h + div_h;
                let sub_count = if clicked_col_copy.is_some() { 5 } else { 4 };
                let sub_h = sub_count as f32 * row_h + div_h + 10. * ui_scale;
                let sub_left = if left + menu_w + 4. + sub_w <= vw - 14. {
                    left + menu_w + 4.
                } else {
                    (left - sub_w - 4.).max(14.)
                };
                let sub_top = copy_item_top.min(vh - sub_h - 14.).max(14.);

                let mut submenu = column()
                    .id("conn-copy-submenu")
                    .absolute()
                    .top(px(sub_top))
                    .left(px(sub_left))
                    .w(px(sub_w))
                    .p(super::theme::spx(4.))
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
                            this.connections_ui.context_menu = None;
                            cx.notify();
                        })
                    });

                // Sub 0: Local endpoint
                {
                    let local_ep = item.format_local_endpoint();
                    submenu = submenu.child(
                        conn_menu_item_shell(("conn-copy", 0), true, false, p)
                            .child(
                                div()
                                    .flex_1()
                                    .child(label(&self.connections_l10n["copied"]["local"])),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.connections_ui.context_menu = None;
                                cx.write_to_clipboard(ClipboardItem::new_string(local_ep.clone()));
                                let msg = label(&this.actions_l10n["copied"]).replace(
                                    "{what}",
                                    &label(&this.connections_l10n["copied"]["local"]),
                                );
                                this.show_toast(msg, false, cx);
                            })),
                    );
                }

                // Sub 1: Remote endpoint
                {
                    let remote_ep = item.format_remote_endpoint();
                    let has_remote = remote_ep.is_some();
                    let mut row = conn_menu_item_shell(("conn-copy", 1), has_remote, false, p)
                        .child(
                            div()
                                .flex_1()
                                .child(label(&self.connections_l10n["copied"]["remote"])),
                        );
                    if let Some(ep) = remote_ep {
                        row = row.on_click(cx.listener(move |this, _, _, cx| {
                            this.connections_ui.context_menu = None;
                            cx.write_to_clipboard(ClipboardItem::new_string(ep.clone()));
                            let msg = label(&this.actions_l10n["copied"]).replace(
                                "{what}",
                                &label(&this.connections_l10n["copied"]["remote"]),
                            );
                            this.show_toast(msg, false, cx);
                        }));
                    }
                    submenu = submenu.child(row);
                }

                // Sub 2: Process (Ctrl+C)
                {
                    let proc_copy = disp_name;
                    submenu = submenu.child(
                        conn_menu_item_shell(("conn-copy", 2), true, false, p)
                            .child(
                                div()
                                    .flex_1()
                                    .child(label(&self.connections_l10n["column"]["process"])),
                            )
                            .child(
                                div()
                                    .text_size(super::theme::fpx(11.))
                                    .text_color(rgb(p.muted))
                                    .child("Ctrl+C"),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.connections_ui.context_menu = None;
                                this.copy_connection_process_name(proc_copy.clone(), cx);
                            })),
                    );
                }

                // Sub 3: Clicked column > 0
                if let Some((col_title, col_val)) = clicked_col_copy {
                    let item_label = label(&self.processes_l10n["menu"]["copyColumn"])
                        .replace("{column}", &col_title);
                    let row = conn_menu_item_shell(("conn-copy", 3), true, false, p)
                        .child(div().flex_1().truncate().child(item_label))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.connections_ui.context_menu = None;
                            cx.write_to_clipboard(ClipboardItem::new_string(col_val.clone()));
                            let what = label(&this.processes_l10n["menu"]["columnWhat"])
                                .replace("{column}", &col_title);
                            let msg = label(&this.actions_l10n["copied"]).replace("{what}", &what);
                            this.show_toast(msg, false, cx);
                        }));
                    submenu = submenu.child(row);
                }

                submenu = submenu.child(conn_menu_divider(p));

                // Sub 4: Details (Ctrl+Shift+C)
                {
                    let details = format_connection_details(&item, &titles, &self.connections_l10n);
                    submenu = submenu.child(
                        conn_menu_item_shell(("conn-copy", 4), true, false, p)
                            .child(
                                div()
                                    .flex_1()
                                    .child(label(&self.processes_l10n["menu"]["details"])),
                            )
                            .child(
                                div()
                                    .text_size(super::theme::fpx(11.))
                                    .text_color(rgb(p.muted))
                                    .child("Ctrl+Shift+C"),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.connections_ui.context_menu = None;
                                this.copy_connection_details(details.clone(), cx);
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
            ConnectionMenuTarget::Group { app_key } => {
                let members = group_members_for_menu_with_rules(
                    &self.connections_ui.snapshot.items,
                    &app_key,
                    &self.connections_ui.marks,
                    self.connections_ui.hide_system,
                    &self.app_settings.hide_rules,
                    self.connections_ui.protocol_filter,
                    self.connections_ui.state_filter,
                    &self.connections_ui.query,
                    self.connections_ui.sort,
                    self.connections_ui.descending,
                    &self.connections_l10n,
                );
                let Some(&first) = members.first() else {
                    return div().into_any_element();
                };

                let is_searching = !self.connections_ui.query.trim().is_empty();
                let expanded = is_searching || self.connections_ui.opened_groups.contains(&app_key);
                let disp_name = connection_display_name(first, &self.connections_l10n);
                let first_pid = first.pid;
                let single_pid = members
                    .iter()
                    .all(|m| m.pid == first_pid)
                    .then_some(first_pid);
                let can_go_to = single_pid.is_some_and(|p| p != 0)
                    && members.iter().all(|m| !m.process_name.is_empty());

                let mut seen_pids = HashSet::new();
                let mut end_targets = Vec::new();
                for m in &members {
                    if m.can_end_process() && seen_pids.insert(m.pid) {
                        end_targets.push(EndProcessTarget {
                            pid: m.pid,
                            start_time: m.start_time,
                            name: m.process_name.clone(),
                            uid: m.uid,
                        });
                    }
                }
                let can_end = !end_targets.is_empty() && !busy;
                let end_label = if !first.process_name.is_empty() {
                    label(&self.connections_l10n["menu"]["end"])
                        .replace("{name}", &first.process_name)
                } else {
                    label(&self.common["endProcess"])
                };

                let est_h = 4. * row_h + div_h + 10. * ui_scale;
                let left = f32::from(menu.position.x).min(vw - menu_w - 14.).max(14.);
                let top = f32::from(menu.position.y).min(vh - est_h - 14.).max(14.);

                let main_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
                let sub_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));

                let mut panel = column()
                    .id("conn-grp-context-menu")
                    .absolute()
                    .top(px(top))
                    .left(px(left))
                    .w(px(menu_w))
                    .p(super::theme::spx(4.))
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
                            this.connections_ui.context_menu = None;
                            cx.notify();
                        })
                    });

                // 1: Expand / Collapse
                {
                    let can_toggle = !is_searching;
                    let toggle_key = app_key.clone();
                    let mut row = conn_menu_item_shell(("conn-gctx", 0), can_toggle, false, p)
                        .on_hover(close_copy_hover(cx))
                        .child(glyph_colored(
                            if expanded {
                                "chevron_down"
                            } else {
                                "chevron_right"
                            },
                            14. * ui_scale,
                            if can_toggle { p.ink } else { p.disabled },
                        ))
                        .child(div().flex_1().child(label(
                            &self.common[if expanded { "collapse" } else { "expand" }],
                        )));
                    if can_toggle {
                        row = row.on_click(cx.listener(move |this, _, _, cx| {
                            this.connections_ui.context_menu = None;
                            if !this.connections_ui.opened_groups.insert(toggle_key.clone()) {
                                this.connections_ui.opened_groups.remove(&toggle_key);
                            }
                            cx.notify();
                        }));
                    }
                    panel = panel.child(row);
                }

                panel = panel.child(conn_menu_divider(p));

                // 2: Go to process
                {
                    let mut row = conn_menu_item_shell(("conn-gctx", 1), can_go_to, false, p)
                        .on_hover(close_copy_hover(cx))
                        .child(glyph_colored(
                            "go_to",
                            14. * ui_scale,
                            if can_go_to { p.ink } else { p.disabled },
                        ))
                        .child(div().flex_1().child(label(&self.common["goToProcess"])));
                    if can_go_to && let Some(pid) = single_pid {
                        row = row.on_click(cx.listener(move |this, _, _, cx| {
                            this.connections_ui.context_menu = None;
                            this.reveal_process(pid, cx);
                        }));
                    }
                    panel = panel.child(row);
                }

                // 3: End {name}
                {
                    let modal_name = disp_name.clone();
                    let mut row = conn_menu_item_shell(("conn-gctx", 2), can_end, true, p)
                        .on_hover(close_copy_hover(cx))
                        .child(glyph_colored(
                            "end_circle",
                            14. * ui_scale,
                            if can_end { p.red } else { p.disabled },
                        ))
                        .child(div().flex_1().truncate().child(end_label));
                    if can_end {
                        row = row.on_click(cx.listener(move |this, _, _, cx| {
                            this.connections_ui.context_menu = None;
                            if this.app_settings.confirm_end_process {
                                this.connections_ui.end_modal = Some(EndProcessModal {
                                    name: modal_name.clone(),
                                    targets: end_targets.clone(),
                                });
                                cx.notify();
                            } else {
                                this.run_end_processes(modal_name.clone(), end_targets.clone(), cx);
                            }
                        }));
                    }
                    panel = panel.child(row);
                }

                // 4: Copy >
                {
                    let copy_row = conn_menu_item_shell(("conn-gctx", 3), true, false, p)
                        .when(menu.copy_open, move |d| d.bg(rgb(p.menu_hover)))
                        .child(glyph_colored("copy", 14. * ui_scale, p.ink))
                        .child(div().flex_1().child(label(&self.common["edit"]["copy"])))
                        .child(glyph_colored("chevron_right", 13. * ui_scale, p.muted))
                        .on_hover(cx.listener(|this, over: &bool, _, cx| {
                            if *over
                                && let Some(m) = &mut this.connections_ui.context_menu
                                && !m.copy_open
                            {
                                m.copy_open = true;
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(m) = &mut this.connections_ui.context_menu {
                                m.copy_open = true;
                                cx.notify();
                            }
                        }));
                    panel = panel.child(copy_row);
                }

                if !menu.copy_open {
                    return panel.into_any_element();
                }

                let clicked_col_copy = if menu.column == 1
                    && let Some(pid) = single_pid.filter(|&p| p > 0)
                {
                    Some((titles[1].clone(), pid.to_string()))
                } else {
                    None
                };

                let copy_item_top = top + 4. * ui_scale + 3. * row_h + div_h;
                let sub_count = if clicked_col_copy.is_some() { 3 } else { 2 };
                let sub_h = sub_count as f32 * row_h + div_h + 10. * ui_scale;
                let sub_left = if left + menu_w + 4. + sub_w <= vw - 14. {
                    left + menu_w + 4.
                } else {
                    (left - sub_w - 4.).max(14.)
                };
                let sub_top = copy_item_top.min(vh - sub_h - 14.).max(14.);

                let mut submenu = column()
                    .id("conn-grp-copy-submenu")
                    .absolute()
                    .top(px(sub_top))
                    .left(px(sub_left))
                    .w(px(sub_w))
                    .p(super::theme::spx(4.))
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
                            this.connections_ui.context_menu = None;
                            cx.notify();
                        })
                    });

                // Sub 0: Process (Ctrl+C)
                {
                    let proc_copy = disp_name.clone();
                    submenu = submenu.child(
                        conn_menu_item_shell(("conn-gcopy", 0), true, false, p)
                            .child(
                                div()
                                    .flex_1()
                                    .child(label(&self.connections_l10n["column"]["process"])),
                            )
                            .child(
                                div()
                                    .text_size(super::theme::fpx(11.))
                                    .text_color(rgb(p.muted))
                                    .child("Ctrl+C"),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.connections_ui.context_menu = None;
                                this.copy_connection_process_name(proc_copy.clone(), cx);
                            })),
                    );
                }

                // Sub 1: Clicked column > 0 with non-empty value
                if let Some((col_title, col_val)) = clicked_col_copy {
                    let item_label = label(&self.processes_l10n["menu"]["copyColumn"])
                        .replace("{column}", &col_title);
                    submenu = submenu.child(
                        conn_menu_item_shell(("conn-gcopy", 1), true, false, p)
                            .child(div().flex_1().truncate().child(item_label))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.connections_ui.context_menu = None;
                                cx.write_to_clipboard(ClipboardItem::new_string(col_val.clone()));
                                let what = label(&this.processes_l10n["menu"]["columnWhat"])
                                    .replace("{column}", &col_title);
                                let msg =
                                    label(&this.actions_l10n["copied"]).replace("{what}", &what);
                                this.show_toast(msg, false, cx);
                            })),
                    );
                }

                submenu = submenu.child(conn_menu_divider(p));

                // Sub 2: Details (Ctrl+Shift+C)
                {
                    let details = format_group_details(&disp_name, single_pid, &titles);
                    submenu = submenu.child(
                        conn_menu_item_shell(("conn-gcopy", 2), true, false, p)
                            .child(
                                div()
                                    .flex_1()
                                    .child(label(&self.processes_l10n["menu"]["details"])),
                            )
                            .child(
                                div()
                                    .text_size(super::theme::fpx(11.))
                                    .text_color(rgb(p.muted))
                                    .child("Ctrl+Shift+C"),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.connections_ui.context_menu = None;
                                this.copy_connection_details(details.clone(), cx);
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
        }
    }

    pub(super) fn connection_end_modal(
        &self,
        modal: EndProcessModal,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = super::theme::palette();
        let count = modal.targets.len();
        let is_multi = count > 1;
        let busy = self.connections_ui.busy;

        let title = label(&self.actions_l10n["end"]["title"]).replace("{name}", &modal.name);
        let body = if is_multi {
            label(&self.actions_l10n["endGroup"]["body"])
                .replace("{name}", &modal.name)
                .replace("{count}", &count.to_string())
        } else {
            let pid = modal.targets.first().map_or(0, |t| t.pid);
            label(&self.actions_l10n["end"]["body"]).replace("{pid}", &pid.to_string())
        };
        let confirm_text = if is_multi {
            label(&self.actions_l10n["endAll"])
        } else {
            label(&self.common["endProcess"])
        };

        div()
            .id("conn-end-backdrop")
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
                    if !this.connections_ui.busy {
                        this.connections_ui.end_modal = None;
                        cx.notify();
                    }
                }),
            )
            .child(
                column()
                    .id("conn-end-modal")
                    .w(super::theme::spx(420.))
                    .p_5()
                    .gap_3()
                    .rounded_xl()
                    .bg(rgb(p.menu_bg))
                    .border_1()
                    .border_color(rgb(p.edge_strong))
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .text_size(super::theme::fpx(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.ink))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(super::theme::fpx(13.))
                            .text_color(rgb(p.muted))
                            .child(body),
                    )
                    .child(
                        horizontal()
                            .justify_end()
                            .gap_2()
                            .mt_2()
                            .child({
                                let mut btn = div()
                                    .id("conn-end-cancel")
                                    .px_3()
                                    .py(super::theme::spx(6.))
                                    .rounded_md()
                                    .border_1()
                                    .border_color(rgb(p.edge))
                                    .bg(rgba(p.button_bg_rgba))
                                    .text_size(super::theme::fpx(12.5))
                                    .text_color(rgb(if busy { p.disabled } else { p.ink }))
                                    .child(label(&self.common["cancel"]));
                                if !busy {
                                    btn = btn
                                        .cursor_pointer()
                                        .hover(move |h| h.bg(rgb(p.button_hover)))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.connections_ui.end_modal = None;
                                            cx.notify();
                                        }));
                                }
                                btn
                            })
                            .child({
                                let name = modal.name;
                                let targets = modal.targets;
                                let mut btn = div()
                                    .id("conn-end-confirm")
                                    .px_3()
                                    .py(super::theme::spx(6.))
                                    .rounded_md()
                                    .bg(rgb(if busy { p.red_edge } else { p.red }))
                                    .text_color(rgb(p.on_accent))
                                    .text_size(super::theme::fpx(12.5))
                                    .child(confirm_text);
                                if !busy {
                                    btn = btn.cursor_pointer().hover(|h| h.opacity(0.88)).on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            this.run_end_processes(
                                                name.clone(),
                                                targets.clone(),
                                                cx,
                                            );
                                        }),
                                    );
                                }
                                btn
                            }),
                    ),
            )
    }

    pub(super) fn connection_note_modal(
        &self,
        modal: ConnectionNoteModal,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = super::theme::palette();
        let count = modal.draft.chars().count();
        let placeholder = label(&self.common["marks"]["placeholder"]);
        let subtitle = format!("{} · {}", modal.title, modal.subtitle);

        div()
            .id("conn-note-backdrop")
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
                    this.connections_ui.note_modal = None;
                    cx.notify();
                }),
            )
            .child(
                column()
                    .id("conn-note-modal")
                    .w(super::theme::spx(420.))
                    .p_5()
                    .gap_3()
                    .rounded_xl()
                    .bg(rgb(p.menu_bg))
                    .border_1()
                    .border_color(rgb(p.edge_strong))
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .text_size(super::theme::fpx(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.ink))
                            .child(label(&self.common["marks"]["note"])),
                    )
                    .child(
                        div()
                            .text_size(super::theme::fpx(12.))
                            .text_color(rgb(p.muted))
                            .truncate()
                            .child(subtitle),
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
                            .min_h(super::theme::spx(64.))
                            .items_start()
                            .py_2()
                            .px_3()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(p.blue))
                            .bg(rgb(p.input_bg))
                            .text_size(super::theme::fpx(13.))
                            .text_color(rgb(p.ink))
                            .child(
                                div()
                                    .relative()
                                    .flex()
                                    .items_start()
                                    .flex_1()
                                    .min_w_0()
                                    .child(self.text_input_surface(
                                        cx,
                                        super::text_input::Target::ConnectionNote,
                                    ))
                                    .when(modal.draft.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .w(px(1.5))
                                                .h(super::theme::fpx(16.))
                                                .mt(super::theme::spx(1.))
                                                .mr(super::theme::spx(2.))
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
                            .text_size(super::theme::fpx(11.))
                            .text_color(rgb(p.muted))
                            .text_right()
                            .child(format!("{count}/{NOTE_MAX_CHARS}")),
                    )
                    .child(
                        horizontal()
                            .items_center()
                            .mt_1()
                            .when(modal.had_note, |d| {
                                let key = modal.mark_key.clone();
                                d.child(
                                    div()
                                        .id("conn-note-delete")
                                        .px_2()
                                        .py(super::theme::spx(6.))
                                        .rounded_md()
                                        .cursor_pointer()
                                        .hover(move |h| h.bg(rgb(p.red_bg)))
                                        .text_size(super::theme::fpx(12.5))
                                        .text_color(rgb(p.red))
                                        .child(label(&self.common["marks"]["deleteNote"]))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.connections_ui.note_modal = None;
                                            if let Err(err) =
                                                this.connections_ui.marks.remove_note(&key)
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
                                    .gap_2()
                                    .child(
                                        div()
                                            .id("conn-note-cancel")
                                            .px_3()
                                            .py(super::theme::spx(6.))
                                            .rounded_md()
                                            .border_1()
                                            .border_color(rgb(p.edge))
                                            .bg(rgba(p.button_bg_rgba))
                                            .text_color(rgb(p.ink))
                                            .cursor_pointer()
                                            .hover(move |h| h.bg(rgb(p.button_hover)))
                                            .text_size(super::theme::fpx(12.5))
                                            .child(label(&self.common["cancel"]))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.connections_ui.note_modal = None;
                                                cx.notify();
                                            })),
                                    )
                                    .child({
                                        let key = modal.mark_key;
                                        let draft = modal.draft;
                                        div()
                                            .id("conn-note-save")
                                            .px_3()
                                            .py(super::theme::spx(6.))
                                            .rounded_md()
                                            .bg(rgb(p.blue))
                                            .text_color(rgb(p.on_accent))
                                            .cursor_pointer()
                                            .hover(|h| h.opacity(0.88))
                                            .text_size(super::theme::fpx(12.5))
                                            .child(label(&self.common["marks"]["save"]))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.connections_ui.note_modal = None;
                                                if let Err(err) =
                                                    this.connections_ui.marks.set_note(&key, &draft)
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
}

#[cfg(test)]
mod tests {
    use super::{
        ConnectionSort, VisibleConnectionRow, VisibleConnections, clicked_column_copy_item,
        column_at_x, column_widths, connection_column_titles, format_connection_details,
        group_members_for_menu_with_rules, is_hidden_by_system, pure_port_query,
        visible_connections,
    };
    use crate::{
        connections::{
            ConnectionItem, ConnectionMarks, ConnectionView, Protocol, ProtocolFilter, StateFilter,
            TcpState,
        },
        settings::ProcessHideRules,
    };
    use std::{collections::BTreeSet, env, fs, path::PathBuf};

    struct TempDirGuard {
        path: PathBuf,
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn l10n() -> serde_json::Value {
        serde_json::from_str(include_str!("../../../../locales/zh-CN/connections.json")).unwrap()
    }

    fn make_conn(
        row_key: &str,
        protocol: Protocol,
        ipv6: bool,
        local_addr: &str,
        local_port: u16,
        remote_addr: Option<&str>,
        remote_port: Option<u16>,
        state: Option<TcpState>,
        pid: u32,
        process_name: &str,
        app_key: &str,
        is_system: bool,
    ) -> ConnectionItem {
        let mark_key = (pid != 0 && !process_name.is_empty()).then(|| {
            format!(
                "{}|{}|local|{}",
                protocol.as_str(),
                process_name.to_lowercase(),
                local_port
            )
        });
        ConnectionItem {
            protocol,
            ipv6,
            local_address: local_addr.to_owned(),
            local_port,
            remote_address: remote_addr.map(str::to_owned),
            remote_port,
            state,
            pid,
            start_time: 100,
            uid: 1000,
            inode: 1000 + local_port as u64,
            process_name: process_name.to_owned(),
            executable: if process_name.is_empty() {
                String::new()
            } else {
                format!("/usr/bin/{process_name}")
            },
            is_system,
            row_key: row_key.to_owned(),
            app_key: app_key.to_owned(),
            mark_key,
        }
    }

    fn test_marks(tag: &str) -> (ConnectionMarks, TempDirGuard) {
        let dir = env::temp_dir().join(format!("argus-conn-ui-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("connection_marks.json");
        (ConnectionMarks::load_from(path), TempDirGuard { path: dir })
    }

    fn item_indices(v: &VisibleConnections) -> Vec<usize> {
        v.rows
            .iter()
            .filter_map(|r| match r {
                VisibleConnectionRow::Item { index, .. } => Some(*index),
                VisibleConnectionRow::Group { .. } => None,
            })
            .collect()
    }

    #[test]
    fn column_widths_responsive_and_hit_testing() {
        for card_w in [800. - 28., 800., 1000. - 28., 1280. - 28., 1600. - 28.] {
            let widths = column_widths(card_w);
            let sum: f32 = widths.iter().sum();
            // Inner row padding is 20px + 2px card border; leave >= 96px for State column.
            assert!(
                sum + 96. <= card_w - 22. + 0.01,
                "card_w={card_w}, sum={sum}"
            );
            assert!(widths[0] >= 136.);
            assert_eq!(widths[1], 68.);
            assert_eq!(widths[2], 78.);
            assert!(widths[3] >= 92.);
            assert_eq!(widths[4], 84.);
            assert!(widths[5] >= 98.);
            assert_eq!(widths[6], 82.);
        }

        let w1280 = column_widths(1280. - 28.);
        let w1600 = column_widths(1600. - 28.);
        assert!(w1600[0] > w1280[0]);
        assert!(w1600[3] > w1280[3]);
        assert!(w1600[5] > w1280[5]);

        let left = 25.;
        let mut cursor = left;
        assert_eq!(column_at_x(left - 5., left, w1280), 0);
        for (col, width) in w1280.iter().enumerate() {
            assert_eq!(column_at_x(cursor + 0.5, left, w1280), col);
            assert_eq!(column_at_x(cursor + width - 0.5, left, w1280), col);
            cursor += width;
        }
        assert_eq!(column_at_x(cursor + 0.5, left, w1280), 7);
        assert_eq!(column_at_x(cursor + 200., left, w1280), 7);
    }

    #[test]
    fn sorting_all_columns_and_default_local_port_asc() {
        let conn_l10n = l10n();
        let (marks, _dir) = test_marks("sort");
        let empty_groups = BTreeSet::new();
        let rules = ProcessHideRules::default();

        let items = vec![
            make_conn(
                "r0",
                Protocol::Udp,
                true,
                "192.0.2.20",
                5353,
                None,
                None,
                None,
                300,
                "avahi",
                "/usr/bin/avahi",
                false,
            ),
            make_conn(
                "r1",
                Protocol::Tcp,
                true,
                "::1",
                443,
                Some("2001:db8::2"),
                Some(51000),
                Some(TcpState::Established),
                200,
                "nginx",
                "/usr/bin/nginx",
                false,
            ),
            make_conn(
                "r2",
                Protocol::Udp,
                false,
                "127.0.0.1",
                68,
                Some("198.51.100.1"),
                Some(67),
                None,
                100,
                "dhclient",
                "/usr/bin/dhclient",
                false,
            ),
            make_conn(
                "r3",
                Protocol::Tcp,
                false,
                "0.0.0.0",
                80,
                None,
                None,
                Some(TcpState::Listen),
                400,
                "Caddy",
                "/usr/bin/caddy",
                false,
            ),
        ];

        // Default LocalPort ascending: 68, 80, 443, 5353
        let local_port_asc = visible_connections(
            &items,
            &marks,
            ConnectionView::List,
            false,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            ConnectionSort::LocalPort,
            false,
            &empty_groups,
            &conn_l10n,
        );
        assert_eq!(item_indices(&local_port_asc), vec![2, 3, 1, 0]);

        // Protocol ascending: TCP (r3), TCPv6 (r1), UDP (r2), UDPv6 (r0)
        let proto_asc = visible_connections(
            &items,
            &marks,
            ConnectionView::List,
            false,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            ConnectionSort::Protocol,
            false,
            &empty_groups,
            &conn_l10n,
        );
        assert_eq!(item_indices(&proto_asc), vec![3, 1, 2, 0]);

        // Process case-insensitive ascending: avahi, Caddy, dhclient, nginx
        let proc_asc = visible_connections(
            &items,
            &marks,
            ConnectionView::List,
            false,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            ConnectionSort::Process,
            false,
            &empty_groups,
            &conn_l10n,
        );
        assert_eq!(item_indices(&proc_asc), vec![0, 3, 2, 1]);

        // PID descending: 400, 300, 200, 100
        let pid_desc = visible_connections(
            &items,
            &marks,
            ConnectionView::List,
            false,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            ConnectionSort::Pid,
            true,
            &empty_groups,
            &conn_l10n,
        );
        assert_eq!(item_indices(&pid_desc), vec![3, 0, 1, 2]);

        // RemotePort descending: 51000, 67, 0, 0
        let rport_desc = visible_connections(
            &items,
            &marks,
            ConnectionView::List,
            false,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            ConnectionSort::RemotePort,
            true,
            &empty_groups,
            &conn_l10n,
        );
        assert_eq!(item_indices(&rport_desc), vec![1, 2, 0, 3]);

        // LocalAddress ascending: "0.0.0.0", "127.0.0.1", "192.0.2.20", "::1"
        let laddr_asc = visible_connections(
            &items,
            &marks,
            ConnectionView::List,
            false,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            ConnectionSort::LocalAddress,
            false,
            &empty_groups,
            &conn_l10n,
        );
        assert_eq!(item_indices(&laddr_asc), vec![3, 2, 0, 1]);

        // State ascending: "" (None: r2/r0) < "established" (r1) < "listen" (r3)
        let state_asc = visible_connections(
            &items,
            &marks,
            ConnectionView::List,
            false,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            ConnectionSort::State,
            false,
            &empty_groups,
            &conn_l10n,
        );
        assert_eq!(item_indices(&state_asc), vec![2, 0, 1, 3]);
    }

    #[test]
    fn pinned_priority_and_last_pinned_index() {
        let conn_l10n = l10n();
        let (mut marks, _dir) = test_marks("pin");
        let empty_groups = BTreeSet::new();

        let items = vec![
            make_conn(
                "r0",
                Protocol::Tcp,
                false,
                "127.0.0.1",
                8080,
                None,
                None,
                Some(TcpState::Listen),
                100,
                "alpha",
                "/usr/bin/alpha",
                false,
            ),
            make_conn(
                "r1",
                Protocol::Tcp,
                false,
                "127.0.0.1",
                9090,
                None,
                None,
                Some(TcpState::Listen),
                200,
                "beta",
                "/usr/bin/beta",
                false,
            ),
            make_conn(
                "r2",
                Protocol::Tcp,
                false,
                "127.0.0.1",
                80,
                None,
                None,
                Some(TcpState::Listen),
                300,
                "gamma",
                "/usr/bin/gamma",
                false,
            ),
        ];

        marks
            .toggle_pin(items[1].mark_key.as_deref().unwrap())
            .unwrap();
        marks
            .toggle_pin(items[0].mark_key.as_deref().unwrap())
            .unwrap();

        let res = visible_connections(
            &items,
            &marks,
            ConnectionView::List,
            false,
            &ProcessHideRules::default(),
            ProtocolFilter::All,
            StateFilter::All,
            "",
            ConnectionSort::LocalPort,
            false,
            &empty_groups,
            &conn_l10n,
        );
        assert_eq!(item_indices(&res), vec![0, 1, 2]);
        assert_eq!(res.last_pinned_index, Some(1));
    }

    #[test]
    fn filters_and_search_syntax() {
        let conn_l10n = l10n();
        let (mut marks, _dir) = test_marks("search");
        let empty_groups = BTreeSet::new();
        let rules = ProcessHideRules::default();

        let items = vec![
            make_conn(
                "r0",
                Protocol::Tcp,
                false,
                "127.0.0.1",
                8080,
                Some("198.51.100.10"),
                Some(443),
                Some(TcpState::Established),
                123456,
                "firefox",
                "/usr/bin/firefox",
                false,
            ),
            make_conn(
                "r1",
                Protocol::Tcp,
                true,
                "::",
                22,
                None,
                None,
                Some(TcpState::Listen),
                88,
                "sshd",
                "/usr/sbin/sshd",
                true,
            ),
            make_conn(
                "r2",
                Protocol::Udp,
                false,
                "0.0.0.0",
                5353,
                None,
                None,
                None,
                0,
                "",
                "|unowned",
                true,
            ),
        ];
        marks
            .set_note(items[0].mark_key.as_deref().unwrap(), "生产 API 通道")
            .unwrap();

        // Hide system filters out r1 and r2
        let user_only = visible_connections(
            &items,
            &marks,
            ConnectionView::List,
            true,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            ConnectionSort::LocalPort,
            false,
            &empty_groups,
            &conn_l10n,
        );
        assert_eq!(item_indices(&user_only), vec![0]);

        // Protocol + State combined
        let tcp6_listen = visible_connections(
            &items,
            &marks,
            ConnectionView::List,
            false,
            &rules,
            ProtocolFilter::Tcp6,
            StateFilter::Listen,
            "",
            ConnectionSort::LocalPort,
            false,
            &empty_groups,
            &conn_l10n,
        );
        assert_eq!(item_indices(&tcp6_listen), vec![1]);

        // Numeric exact port match (8080 matches r0, 80 does not substring-match 8080)
        assert_eq!(pure_port_query("8080"), Some(8080));
        assert_eq!(pure_port_query("123456"), None);
        assert_eq!(pure_port_query("0"), None);
        assert_eq!(
            item_indices(&visible_connections(
                &items,
                &marks,
                ConnectionView::List,
                false,
                &rules,
                ProtocolFilter::All,
                StateFilter::All,
                "80",
                ConnectionSort::LocalPort,
                false,
                &empty_groups,
                &conn_l10n,
            )),
            Vec::<usize>::new()
        );
        assert_eq!(
            item_indices(&visible_connections(
                &items,
                &marks,
                ConnectionView::List,
                false,
                &rules,
                ProtocolFilter::All,
                StateFilter::All,
                "443",
                ConnectionSort::LocalPort,
                false,
                &empty_groups,
                &conn_l10n,
            )),
            vec![0]
        );
        // Numeric > u16::MAX matches PID only without wrapping
        assert_eq!(
            item_indices(&visible_connections(
                &items,
                &marks,
                ConnectionView::List,
                false,
                &rules,
                ProtocolFilter::All,
                StateFilter::All,
                "123456",
                ConnectionSort::LocalPort,
                false,
                &empty_groups,
                &conn_l10n,
            )),
            vec![0]
        );

        // OR syntax with `|` and multi-word AND inside branch (address + note)
        let or_and = visible_connections(
            &items,
            &marks,
            ConnectionView::List,
            false,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "198.51.100 生产 | tcpv6 监听",
            ConnectionSort::LocalPort,
            false,
            &empty_groups,
            &conn_l10n,
        );
        assert_eq!(item_indices(&or_and), vec![1, 0]);
    }

    #[test]
    fn apps_grouping_single_multi_pid_and_expansion() {
        let conn_l10n = l10n();
        let (mut marks, _dir) = test_marks("apps");
        let mut opened = BTreeSet::new();
        let rules = ProcessHideRules::default();

        let items = vec![
            // Single connection for curl -> should NOT create a Group row
            make_conn(
                "curl0",
                Protocol::Tcp,
                false,
                "127.0.0.1",
                50000,
                Some("198.51.100.1"),
                Some(443),
                Some(TcpState::Established),
                500,
                "curl",
                "/usr/bin/curl",
                false,
            ),
            // Two connections for same PID nginx -> Group with Some(200)
            make_conn(
                "nginx0",
                Protocol::Tcp,
                false,
                "0.0.0.0",
                80,
                None,
                None,
                Some(TcpState::Listen),
                200,
                "nginx",
                "/usr/bin/nginx",
                false,
            ),
            make_conn(
                "nginx1",
                Protocol::Tcp,
                true,
                "::",
                443,
                None,
                None,
                Some(TcpState::Listen),
                200,
                "nginx",
                "/usr/bin/nginx",
                false,
            ),
            // Two connections for different PIDs firefox -> Group with pid == None
            make_conn(
                "ff0",
                Protocol::Tcp,
                false,
                "127.0.0.1",
                51000,
                Some("198.51.100.2"),
                Some(443),
                Some(TcpState::Established),
                301,
                "firefox",
                "/usr/bin/firefox",
                false,
            ),
            make_conn(
                "ff1",
                Protocol::Tcp,
                false,
                "127.0.0.1",
                52000,
                Some("198.51.100.3"),
                Some(443),
                Some(TcpState::Established),
                302,
                "firefox",
                "/usr/bin/firefox",
                false,
            ),
        ];

        // Pin ff1 so firefox group is prioritized first and ff1 comes before ff0 inside group
        marks
            .toggle_pin(items[4].mark_key.as_deref().unwrap())
            .unwrap();

        let collapsed = visible_connections(
            &items,
            &marks,
            ConnectionView::Apps,
            false,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            ConnectionSort::LocalPort,
            false,
            &opened,
            &conn_l10n,
        );
        // Order of groups by local_port asc: nginx (80), curl (50000), firefox (51000),
        // then pinned-containing firefox moves first.
        assert_eq!(collapsed.rows.len(), 3);
        assert_eq!(collapsed.last_pinned_index, Some(0));
        assert!(matches!(
            &collapsed.rows[0],
            VisibleConnectionRow::Group {
                key,
                pid: None,
                count: 2,
                expanded: false,
                has_pinned: true,
                ..
            } if key == "group:/usr/bin/firefox"
        ));
        assert!(matches!(
            &collapsed.rows[1],
            VisibleConnectionRow::Group {
                key,
                pid: Some(200),
                count: 2,
                expanded: false,
                has_pinned: false,
                ..
            } if key == "group:/usr/bin/nginx"
        ));
        assert!(matches!(
            &collapsed.rows[2],
            VisibleConnectionRow::Item {
                index: 0,
                depth: 0,
                ..
            }
        ));

        // Manual expand firefox group: children appear with depth = 1 and pinned member first (4 before 3)
        opened.insert("/usr/bin/firefox".to_owned());
        let manual_expanded = visible_connections(
            &items,
            &marks,
            ConnectionView::Apps,
            false,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            ConnectionSort::LocalPort,
            false,
            &opened,
            &conn_l10n,
        );
        assert_eq!(manual_expanded.rows.len(), 5);
        assert_eq!(manual_expanded.last_pinned_index, Some(2));
        assert!(matches!(
            manual_expanded.rows[1],
            VisibleConnectionRow::Item {
                index: 4,
                depth: 1,
                pinned: true,
                ..
            }
        ));
        assert!(matches!(
            manual_expanded.rows[2],
            VisibleConnectionRow::Item {
                index: 3,
                depth: 1,
                pinned: false,
                ..
            }
        ));

        // Search forces expansion even when opened_groups is empty
        let empty_opened = BTreeSet::new();
        let search_expanded = visible_connections(
            &items,
            &marks,
            ConnectionView::Apps,
            false,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "nginx",
            ConnectionSort::LocalPort,
            false,
            &empty_opened,
            &conn_l10n,
        );
        assert_eq!(search_expanded.rows.len(), 3);
        assert!(matches!(
            search_expanded.rows[0],
            VisibleConnectionRow::Group {
                expanded: true,
                count: 2,
                ..
            }
        ));
        assert!(matches!(
            search_expanded.rows[1],
            VisibleConnectionRow::Item {
                index: 1,
                depth: 1,
                ..
            }
        ));
        assert!(matches!(
            search_expanded.rows[2],
            VisibleConnectionRow::Item {
                index: 2,
                depth: 1,
                ..
            }
        ));
    }

    #[test]
    fn details_formatting_omits_empty_cells() {
        let conn_l10n = l10n();
        let common: serde_json::Value =
            serde_json::from_str(include_str!("../../../../locales/zh-CN/common.json")).unwrap();
        let processes_l10n: serde_json::Value =
            serde_json::from_str(include_str!("../../../../locales/zh-CN/processes.json")).unwrap();
        let titles = connection_column_titles(&conn_l10n, &common, &processes_l10n);

        let udp = make_conn(
            "u0",
            Protocol::Udp,
            true,
            "::",
            5353,
            None,
            None,
            None,
            0,
            "",
            "|unowned",
            true,
        );
        let details = format_connection_details(&udp, &titles, &conn_l10n);
        let lines: Vec<&str> = details.lines().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], format!("{}：无所属进程", titles[0]));
        assert_eq!(lines[1], format!("{}：UDPv6", titles[2]));
        assert_eq!(lines[2], format!("{}：::", titles[3]));
        assert_eq!(lines[3], format!("{}：5353", titles[4]));
        assert!(!details.contains(&titles[1]));
        assert!(!details.contains(&titles[5]));
        assert!(!details.contains(&titles[6]));
        assert!(!details.contains(&titles[7]));
    }

    #[test]
    fn is_hidden_by_system_checks_remaining_filters() {
        let conn_l10n = l10n();
        let (marks, _dir) = test_marks("hidden-by-sys");
        let rules = ProcessHideRules::default();

        let items = vec![make_conn(
            "sys0",
            Protocol::Tcp,
            false,
            "127.0.0.1",
            22,
            None,
            None,
            Some(TcpState::Listen),
            88,
            "sshd",
            "/usr/sbin/sshd",
            true,
        )];

        // Disabled hide_system never reports hidden_by_system.
        assert!(!is_hidden_by_system(
            &items,
            &marks,
            false,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            &conn_l10n
        ));

        // Empty query with matching protocol/state -> truly hidden by system.
        assert!(is_hidden_by_system(
            &items,
            &marks,
            true,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            &conn_l10n
        ));

        // Non-matching query (non-numeric) -> even with hide_system off, nothing matches!
        assert!(!is_hidden_by_system(
            &items,
            &marks,
            true,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "nonexistent-app",
            &conn_l10n
        ));

        // Non-matching protocol/state filter -> not hidden by system.
        assert!(!is_hidden_by_system(
            &items,
            &marks,
            true,
            &rules,
            ProtocolFilter::Udp,
            StateFilter::All,
            "",
            &conn_l10n
        ));
        assert!(!is_hidden_by_system(
            &items,
            &marks,
            true,
            &rules,
            ProtocolFilter::All,
            StateFilter::Established,
            "",
            &conn_l10n
        ));

        // Matching query + filters on system item -> hidden by system.
        assert!(is_hidden_by_system(
            &items,
            &marks,
            true,
            &rules,
            ProtocolFilter::Tcp,
            StateFilter::Listen,
            "sshd",
            &conn_l10n
        ));
    }

    #[test]
    fn group_members_for_menu_respects_search_and_filters() {
        let conn_l10n = l10n();
        let (marks, _dir) = test_marks("grp-menu");
        let rules = ProcessHideRules::default();

        let items = vec![
            make_conn(
                "ff0",
                Protocol::Tcp,
                false,
                "127.0.0.1",
                51000,
                Some("198.51.100.2"),
                Some(443),
                Some(TcpState::Established),
                301,
                "firefox",
                "/usr/bin/firefox",
                false,
            ),
            make_conn(
                "ff1",
                Protocol::Tcp,
                false,
                "127.0.0.1",
                52000,
                Some("198.51.100.3"),
                Some(8443),
                Some(TcpState::Established),
                302,
                "firefox",
                "/usr/bin/firefox",
                false,
            ),
            make_conn(
                "ff_sys",
                Protocol::Udp,
                false,
                "127.0.0.1",
                53000,
                None,
                None,
                None,
                303,
                "firefox",
                "/usr/bin/firefox",
                true,
            ),
        ];

        // Searching "8443" must only yield ff1 (PID 302), never PID 301 or 303.
        let members = group_members_for_menu_with_rules(
            &items,
            "/usr/bin/firefox",
            &marks,
            false,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "8443",
            ConnectionSort::LocalPort,
            false,
            &conn_l10n,
        );
        assert_eq!(members.len(), 1);
        assert_eq!(members[0].pid, 302);
        assert_eq!(members[0].row_key, "ff1");

        // With hide_system=true and empty query, ff_sys is excluded.
        let non_sys = group_members_for_menu_with_rules(
            &items,
            "/usr/bin/firefox",
            &marks,
            true,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            ConnectionSort::LocalPort,
            false,
            &conn_l10n,
        );
        let pids: Vec<u32> = non_sys.iter().map(|m| m.pid).collect();
        assert_eq!(pids, vec![301, 302]);
    }

    #[test]
    fn hide_rules_override_system_and_non_system_processes() {
        let conn_l10n = l10n();
        let (marks, _dir) = test_marks("hide-rules");
        let empty_groups = BTreeSet::new();

        let items = vec![
            make_conn(
                "app0",
                Protocol::Tcp,
                false,
                "127.0.0.1",
                8080,
                Some("198.51.100.10"),
                Some(443),
                Some(TcpState::Established),
                1001,
                "firefox",
                "/usr/bin/firefox",
                false,
            ),
            make_conn(
                "sys0",
                Protocol::Tcp,
                false,
                "0.0.0.0",
                22,
                None,
                None,
                Some(TcpState::Listen),
                88,
                "sshd",
                "/usr/sbin/sshd",
                true,
            ),
            make_conn(
                "unowned0",
                Protocol::Udp,
                false,
                "0.0.0.0",
                5353,
                None,
                None,
                None,
                0,
                "",
                "|unowned",
                true,
            ),
        ];

        let mut rules = ProcessHideRules::default();
        assert!(rules.add_always_show("sshd"));
        assert!(rules.add_always_hide("firefox"));

        // With hide_system=true: sshd (is_system=true) is forced visible, firefox (is_system=false)
        // is forced hidden, and PID 0 unowned remains hidden.
        let filtered = visible_connections(
            &items,
            &marks,
            ConnectionView::List,
            true,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            ConnectionSort::LocalPort,
            false,
            &empty_groups,
            &conn_l10n,
        );
        assert_eq!(item_indices(&filtered), vec![1]);

        // is_hidden_by_system reflects rules accurately for both forced-hidden and unowned items.
        assert!(is_hidden_by_system(
            &items[..1],
            &marks,
            true,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            &conn_l10n,
        ));
        assert!(!is_hidden_by_system(
            &items[1..2],
            &marks,
            true,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            &conn_l10n,
        ));

        // group_members_for_menu_with_rules respects always_hide on non-system apps.
        let ff_members = group_members_for_menu_with_rules(
            &items,
            "/usr/bin/firefox",
            &marks,
            true,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            ConnectionSort::LocalPort,
            false,
            &conn_l10n,
        );
        assert!(ff_members.is_empty());

        // With hide_system=false, all connections remain visible regardless of always_hide.
        let unfiltered = visible_connections(
            &items,
            &marks,
            ConnectionView::List,
            false,
            &rules,
            ProtocolFilter::All,
            StateFilter::All,
            "",
            ConnectionSort::LocalPort,
            false,
            &empty_groups,
            &conn_l10n,
        );
        assert_eq!(item_indices(&unfiltered), vec![1, 2, 0]);
    }

    #[test]
    fn clicked_column_copy_item_dedups_endpoints_and_skips_empty() {
        let conn_l10n = l10n();
        let common: serde_json::Value =
            serde_json::from_str(include_str!("../../../../locales/zh-CN/common.json")).unwrap();
        let processes_l10n: serde_json::Value =
            serde_json::from_str(include_str!("../../../../locales/zh-CN/processes.json")).unwrap();
        let titles = connection_column_titles(&conn_l10n, &common, &processes_l10n);

        let tcp = make_conn(
            "c0",
            Protocol::Tcp,
            true,
            "::1",
            8080,
            Some("2001:db8::1"),
            Some(443),
            Some(TcpState::Established),
            4242,
            "curl",
            "/usr/bin/curl",
            false,
        );
        // Column 0 (Process), 3 (LocalAddress), 5 (RemoteAddress) are suppressed.
        assert_eq!(clicked_column_copy_item(&tcp, 0, &titles, &conn_l10n), None);
        assert_eq!(
            clicked_column_copy_item(&tcp, 1, &titles, &conn_l10n),
            Some((titles[1].clone(), "4242".to_owned()))
        );
        assert_eq!(
            clicked_column_copy_item(&tcp, 2, &titles, &conn_l10n),
            Some((titles[2].clone(), "TCPv6".to_owned()))
        );
        assert_eq!(clicked_column_copy_item(&tcp, 3, &titles, &conn_l10n), None);
        assert_eq!(
            clicked_column_copy_item(&tcp, 4, &titles, &conn_l10n),
            Some((titles[4].clone(), "8080".to_owned()))
        );
        assert_eq!(clicked_column_copy_item(&tcp, 5, &titles, &conn_l10n), None);
        assert_eq!(
            clicked_column_copy_item(&tcp, 6, &titles, &conn_l10n),
            Some((titles[6].clone(), "443".to_owned()))
        );
        assert_eq!(
            clicked_column_copy_item(&tcp, 7, &titles, &conn_l10n),
            Some((titles[7].clone(), "已连接".to_owned()))
        );
        assert_eq!(clicked_column_copy_item(&tcp, 8, &titles, &conn_l10n), None);

        // Empty cells (PID 0, no remote port, UDP no state) return None.
        let udp_unowned = make_conn(
            "u0",
            Protocol::Udp,
            false,
            "0.0.0.0",
            5353,
            None,
            None,
            None,
            0,
            "",
            "|unowned",
            true,
        );
        assert_eq!(
            clicked_column_copy_item(&udp_unowned, 1, &titles, &conn_l10n),
            None
        );
        assert_eq!(
            clicked_column_copy_item(&udp_unowned, 6, &titles, &conn_l10n),
            None
        );
        assert_eq!(
            clicked_column_copy_item(&udp_unowned, 7, &titles, &conn_l10n),
            None
        );
    }
}
