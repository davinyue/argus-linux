use super::{
    Monitor, column, columns, horizontal, label,
    services_page::{
        COPY_SUBMENU_WIDTH, MENU_WIDTH, NOTE_MAX_CHARS, ServiceTip, cmp_ci, menu_divider,
        menu_item_shell, point_in_bounds, scaled_glyph,
    },
    theme,
};
use crate::startup::{DeleteTarget, LocationFilter, StartupItem, StartupMarks, StartupSnapshot};
use gpui::{
    Bounds, ClipboardItem, Context, FontWeight, MouseButton, Pixels, Point, ScrollStrategy,
    UniformListScrollHandle, Window, div, img, prelude::*, px, rgb, rgba, uniform_list,
};
use std::{cell::Cell, cmp::Ordering, path::PathBuf, rc::Rc, sync::Arc, time::Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StartupSort {
    Name,
    Publisher,
    Enabled,
    Location,
}

#[derive(Clone, Debug)]
pub(super) struct StartupContextMenu {
    pub id: String,
    pub position: Point<Pixels>,
    pub column: usize,
    pub copy_open: bool,
}

#[derive(Clone, Debug)]
pub(super) struct StartupDeleteModal {
    pub item: StartupItem,
}

#[derive(Clone, Debug)]
pub(super) struct StartupNoteModal {
    pub id: String,
    pub name: String,
    pub location_label: String,
    pub draft: String,
    pub had_note: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct VisibleCacheKey {
    snapshot_rev: u64,
    marks_rev: u64,
    filter: LocationFilter,
    query: String,
    sort: StartupSort,
    descending: bool,
    location_labels: [String; 6],
}

pub(super) struct StartupUi {
    pub snapshot: Arc<StartupSnapshot>,
    pub snapshot_rev: u64,
    pub marks: StartupMarks,
    pub query: String,
    pub sort: StartupSort,
    pub descending: bool,
    pub filter: LocationFilter,
    pub selected: Option<String>,
    pub scroll: UniformListScrollHandle,
    pub filter_menu_open: bool,
    pub filter_button_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub context_menu: Option<StartupContextMenu>,
    pub delete_modal: Option<StartupDeleteModal>,
    pub note_modal: Option<StartupNoteModal>,
    pub busy: bool,
    pub refresh_in_flight: usize,
    pub refresh_seq: u64,
    pub last_refresh: Option<Instant>,
    cached_visible: Option<(VisibleCacheKey, Arc<VisibleStartup>)>,
}

impl StartupUi {
    pub fn new() -> Self {
        Self {
            snapshot: Arc::new(StartupSnapshot::default()),
            snapshot_rev: 0,
            marks: StartupMarks::load(),
            query: String::new(),
            sort: StartupSort::Name,
            descending: false,
            filter: LocationFilter::All,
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
        self.snapshot = Arc::new(StartupSnapshot::default());
        self.snapshot_rev = self.snapshot_rev.wrapping_add(1);
        self.refresh_seq = self.refresh_seq.wrapping_add(1);
        self.cached_visible = None;
        self.last_refresh = None;
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct VisibleStartupRow {
    pub index: usize,
    pub pinned: bool,
    pub note: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct VisibleStartup {
    pub rows: Vec<VisibleStartupRow>,
    pub last_pinned_index: Option<usize>,
}

pub(super) fn column_widths(card_width: f32) -> [f32; 4] {
    [
        (card_width * 0.23).clamp(210., 340.),
        (card_width * 0.14).clamp(130., 220.),
        112.,
        (card_width * 0.16).clamp(160., 225.),
    ]
}

pub(super) fn column_at_x(pointer_x: f32, content_left: f32, widths: [f32; 4]) -> usize {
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
    4
}

fn enabled_sort_key(item: &StartupItem) -> u8 {
    if item.blocked.is_some() {
        2
    } else if item.enabled {
        0
    } else {
        1
    }
}

pub(super) fn visible_startup(
    items: &[StartupItem],
    marks: &StartupMarks,
    filter: LocationFilter,
    query: &str,
    sort: StartupSort,
    descending: bool,
    startup_l10n: &serde_json::Value,
) -> VisibleStartup {
    let tokens: Vec<String> = query
        .trim()
        .to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect();

    let mut indices: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| filter.matches(item.location))
        .filter(|(_, item)| {
            if tokens.is_empty() {
                return true;
            }
            let name = item.name.to_lowercase();
            let entry = item.entry.to_lowercase();
            let publisher = item.publisher.as_deref().map(str::to_lowercase);
            let location = item.location.localized_label(startup_l10n).to_lowercase();
            let command = item.command.to_lowercase();
            let note = marks.note(&item.id).map(str::to_lowercase);
            tokens.iter().all(|tok| {
                name.contains(tok)
                    || entry.contains(tok)
                    || publisher.as_deref().is_some_and(|p| p.contains(tok))
                    || location.contains(tok)
                    || command.contains(tok)
                    || note.as_deref().is_some_and(|n| n.contains(tok))
            })
        })
        .map(|(i, _)| i)
        .collect();

    indices.sort_by(|&a, &b| {
        let (ia, ib) = (&items[a], &items[b]);
        let cmp = match sort {
            StartupSort::Name => cmp_ci(&ia.name, &ib.name),
            StartupSort::Publisher => match (ia.publisher.as_deref(), ib.publisher.as_deref()) {
                (Some(pa), Some(pb)) => cmp_ci(pa, pb),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            },
            StartupSort::Enabled => enabled_sort_key(ia).cmp(&enabled_sort_key(ib)),
            StartupSort::Location => cmp_ci(
                &ia.location.localized_label(startup_l10n),
                &ib.location.localized_label(startup_l10n),
            ),
        };
        (if descending { cmp.reverse() } else { cmp })
            .then_with(|| cmp_ci(&ia.name, &ib.name))
            .then_with(|| ia.id.cmp(&ib.id))
    });

    indices.sort_by_key(|&i| !marks.is_pinned(&items[i].id));
    let last_pinned_index = indices.iter().rposition(|&i| marks.is_pinned(&items[i].id));

    let rows = indices
        .into_iter()
        .map(|index| {
            let id = &items[index].id;
            VisibleStartupRow {
                index,
                pinned: marks.is_pinned(id),
                note: marks.note(id).map(str::to_owned),
            }
        })
        .collect();

    VisibleStartup {
        rows,
        last_pinned_index,
    }
}

pub(super) fn startup_column_titles(
    common: &serde_json::Value,
    startup_l10n: &serde_json::Value,
) -> [String; 5] {
    [
        label(&common["name"]),
        label(&startup_l10n["column"]["publisher"]),
        label(&common["status"]),
        label(&startup_l10n["column"]["location"]),
        label(&common["command"]),
    ]
}

pub(super) fn status_label(
    item: &StartupItem,
    common: &serde_json::Value,
    startup_l10n: &serde_json::Value,
) -> String {
    if item.blocked.is_some() {
        label(&startup_l10n["stateUnavailable"])
    } else if item.enabled {
        label(&common["enabled"])
    } else {
        label(&common["disabled"])
    }
}

pub(super) fn cell_value(
    item: &StartupItem,
    col: usize,
    common: &serde_json::Value,
    startup_l10n: &serde_json::Value,
) -> String {
    match col {
        0 => item.name.clone(),
        1 => item.publisher.as_deref().unwrap_or("—").to_owned(),
        2 => status_label(item, common, startup_l10n),
        3 => item.location.localized_label(startup_l10n),
        _ => {
            if item.command.trim().is_empty() {
                "—".to_owned()
            } else {
                item.command.clone()
            }
        }
    }
}

pub(super) fn format_startup_details(
    item: &StartupItem,
    titles: &[String; 5],
    common: &serde_json::Value,
    startup_l10n: &serde_json::Value,
) -> String {
    let mut lines = Vec::new();
    for (col, title) in titles.iter().enumerate() {
        let val = cell_value(item, col, common, startup_l10n);
        let trimmed = val.trim();
        if trimmed.is_empty() || trimmed == "—" {
            continue;
        }
        lines.push(format!("{title}：{trimmed}"));
    }
    lines.join("\n")
}

fn col_copy_spec(
    item: &StartupItem,
    column: usize,
    titles: &[String; 5],
    common: &serde_json::Value,
    startup_l10n: &serde_json::Value,
) -> Option<(String, String, bool)> {
    if !(1..=3).contains(&column) {
        return None;
    }
    let title = titles[column].clone();
    let val = cell_value(item, column, common, startup_l10n);
    let trimmed = val.trim().to_owned();
    let valid = !trimmed.is_empty() && trimmed != "—";
    Some((title, trimmed, valid))
}

fn close_copy_hover(
    cx: &mut Context<Monitor>,
) -> impl Fn(&bool, &mut Window, &mut gpui::App) + 'static {
    cx.listener(|this, over: &bool, _, cx| {
        if *over
            && let Some(m) = &mut this.startup_ui.context_menu
            && m.copy_open
        {
            m.copy_open = false;
            cx.notify();
        }
    })
}

fn resolve_item_icon(
    icons: &crate::icons::Icons,
    icon_cache: &gpui::Entity<super::icon_cache::LruIconCache>,
    icon_key: Option<&str>,
) -> Option<gpui::Img> {
    let key = icon_key?;
    if key.starts_with('/') {
        return Some(img(PathBuf::from(key)).image_cache(icon_cache));
    }
    icons.get(key).map(|p| img(p).image_cache(icon_cache))
}

impl Monitor {
    pub(super) fn visible_startup(&mut self) -> Arc<VisibleStartup> {
        let location_labels = [
            crate::startup::StartupLocation::UserAutostart,
            crate::startup::StartupLocation::SystemAutostart,
            crate::startup::StartupLocation::FlatpakAutostart,
            crate::startup::StartupLocation::UserScript,
            crate::startup::StartupLocation::UserTimer,
            crate::startup::StartupLocation::SystemTimer,
        ]
        .map(|loc| loc.localized_label(&self.startup_l10n));
        let key = VisibleCacheKey {
            snapshot_rev: self.startup_ui.snapshot_rev,
            marks_rev: self.startup_ui.marks.rev(),
            filter: self.startup_ui.filter,
            query: self.startup_ui.query.clone(),
            sort: self.startup_ui.sort,
            descending: self.startup_ui.descending,
            location_labels,
        };
        if let Some((cached_key, cached_val)) = &self.startup_ui.cached_visible
            && *cached_key == key
        {
            return Arc::clone(cached_val);
        }
        let computed = Arc::new(visible_startup(
            &self.startup_ui.snapshot.items,
            &self.startup_ui.marks,
            self.startup_ui.filter,
            &self.startup_ui.query,
            self.startup_ui.sort,
            self.startup_ui.descending,
            &self.startup_l10n,
        ));
        self.startup_ui.cached_visible = Some((key, Arc::clone(&computed)));
        computed
    }

    pub(super) fn selected_visible_startup(&mut self) -> Option<&StartupItem> {
        let selected = self.startup_ui.selected.clone()?;
        let visible = self.visible_startup();
        let idx = visible
            .rows
            .iter()
            .map(|r| r.index)
            .find(|&i| self.startup_ui.snapshot.items[i].id == selected)?;
        Some(&self.startup_ui.snapshot.items[idx])
    }

    pub(super) fn copy_startup_name(&mut self, item: &StartupItem, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(item.name.clone()));
        let msg = label(&self.actions_l10n["copied"])
            .replace("{what}", &label(&self.actions_l10n["copyWhat"]["name"]));
        self.show_toast(msg, false, cx);
    }

    pub(super) fn copy_startup_details(&mut self, item: &StartupItem, cx: &mut Context<Self>) {
        let titles = startup_column_titles(&self.common, &self.startup_l10n);
        let details = format_startup_details(item, &titles, &self.common, &self.startup_l10n);
        cx.write_to_clipboard(ClipboardItem::new_string(details));
        let msg = label(&self.actions_l10n["copied"])
            .replace("{what}", &label(&self.processes_l10n["menu"]["details"]));
        self.show_toast(msg, false, cx);
    }

    pub(super) fn move_startup_selection(
        &mut self,
        delta: isize,
        jump_end: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        let visible = self.visible_startup();
        if visible.rows.is_empty() {
            return;
        }
        let len = visible.rows.len();
        let cur = self.startup_ui.selected.as_deref().and_then(|id| {
            visible
                .rows
                .iter()
                .position(|r| self.startup_ui.snapshot.items[r.index].id == id)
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
        let id = self.startup_ui.snapshot.items[visible.rows[next].index]
            .id
            .clone();
        self.startup_ui.selected = Some(id);
        self.startup_ui
            .scroll
            .scroll_to_item(next, ScrollStrategy::Nearest);
        cx.notify();
    }

    pub(super) fn startup_page(&mut self, cx: &mut Context<Self>, width: f32) -> gpui::Div {
        let p = theme::palette();
        let card_width = (width - 28.).max(320.);
        let widths = column_widths(card_width);
        let titles = startup_column_titles(&self.common, &self.startup_l10n);
        let snap = self.startup_ui.snapshot.clone();
        let visible = self.visible_startup();

        let filter_active = self.startup_ui.filter != LocationFilter::All;
        let filter_tip = label(&self.common["filterColumn"]).replace("{column}", &titles[3]);
        let filter_bounds = self.startup_ui.filter_button_bounds.clone();

        let sort_cols = [
            Some(StartupSort::Name),
            Some(StartupSort::Publisher),
            Some(StartupSort::Enabled),
            Some(StartupSort::Location),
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
            let active = sort_kind.is_some_and(|s| s == self.startup_ui.sort);
            let indicator = if active {
                if self.startup_ui.descending {
                    " ⌄"
                } else {
                    " ⌃"
                }
            } else {
                ""
            };
            let cell_title = format!("{title}{indicator}");

            let mut cell = horizontal()
                .id(("startup-col", col_idx))
                .h_full()
                .when(col_idx == 4, |d| {
                    d.flex_1().min_w(px(100.)).pr(theme::spx(12.))
                })
                .when(col_idx < 4, |d| {
                    d.w(px(widths[col_idx])).flex_shrink_0().pr(theme::spx(8.))
                })
                .gap(theme::spx(4.))
                .when(active, |d| d.text_color(rgb(p.ink)))
                .when_some(sort_kind, |d, sort| {
                    d.cursor_pointer()
                        .hover(move |h| h.bg(rgb(p.surface_hover)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.startup_ui.sort == sort {
                                this.startup_ui.descending = !this.startup_ui.descending;
                            } else {
                                this.startup_ui.sort = sort;
                                this.startup_ui.descending = false;
                            }
                            this.startup_ui.filter_menu_open = false;
                            this.startup_ui.context_menu = None;
                            this.startup_ui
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
                            .id("startup-location-filter")
                            .relative()
                            .justify_center()
                            .size(theme::spx(22.))
                            .rounded(theme::spx(4.))
                            .cursor_pointer()
                            .when(filter_active, |d| d.bg(rgba(p.blue_soft_rgba)))
                            .hover(move |h| h.bg(rgb(p.surface_muted)))
                            .when(!self.startup_ui.filter_menu_open, |d| {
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
                                this.startup_ui.filter_menu_open =
                                    !this.startup_ui.filter_menu_open;
                                this.startup_ui.context_menu = None;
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
                    .child(label(&self.startup_l10n["loading"]))
            } else if let Some(err) = &snap.error {
                horizontal()
                    .p(theme::spx(20.))
                    .gap(theme::spx(12.))
                    .child(
                        div()
                            .text_size(theme::fpx(13.))
                            .text_color(rgb(p.red))
                            .child(err.clone()),
                    )
                    .child(
                        div()
                            .id("startup-retry")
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
                            .child(label(&self.common["retry"]))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_startup(true, cx);
                            })),
                    )
            } else {
                let has_filter = self.startup_ui.filter != LocationFilter::All
                    || !self.startup_ui.query.trim().is_empty();
                horizontal()
                    .p(theme::spx(20.))
                    .gap(theme::spx(12.))
                    .child(
                        div()
                            .text_size(theme::fpx(13.))
                            .text_color(rgb(p.muted))
                            .child(label(&self.startup_l10n["noMatch"])),
                    )
                    .when(has_filter, |d| {
                        d.child(
                            div()
                                .id("startup-clear-filter")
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
                                .child(label(&self.startup_l10n["clearFilter"]))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.startup_ui.filter = LocationFilter::All;
                                    this.startup_ui.query.clear();
                                    this.startup_ui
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
            let selected = self.startup_ui.selected.clone();
            let icons = self.icons.clone();
            let icon_cache = self.icon_cache.clone();
            let common = self.common;
            let l10n = self.startup_l10n;
            let busy = self.startup_ui.busy;
            let suppress_row_tips = self.startup_ui.context_menu.is_some()
                || self.startup_ui.filter_menu_open
                || self.startup_ui.delete_modal.is_some()
                || self.startup_ui.note_modal.is_some();
            let overlay_open =
                self.startup_ui.context_menu.is_some() || self.startup_ui.filter_menu_open;
            let snap_items = snap.clone();
            let table_left_list = table_left.clone();

            let missing_label = label(&l10n["missing"]["label"]);
            let missing_tip = label(&l10n["missing"]["title"]);
            let blocked_tip = label(&l10n["blocked"]["unavailable"]);
            let pinned_tip = label(&common["marks"]["pinned"]);

            let list = uniform_list("startup-items", total_visible, move |range, _, _| {
                range
                    .map(|row_idx| {
                        let row = &visible.rows[row_idx];
                        let item = &snap_items.items[row.index];
                        let item_id = item.id.clone();
                        let is_selected = selected.as_deref() == Some(item_id.as_str());
                        let is_pinned = row.pinned;
                        let note = row.note.clone();
                        let show_pin_sep = visible.last_pinned_index == Some(row_idx)
                            && row_idx + 1 < total_visible;

                        let icon = resolve_item_icon(&icons, &icon_cache, item.icon_key.as_deref());
                        let missing_icon = icon.is_none();
                        let name_tip = if item.entry != item.name {
                            format!("{}\n{}", item.name, item.entry)
                        } else {
                            item.name.clone()
                        };
                        let is_missing = !item.exists && item.exec_path.is_some();
                        let publisher_text = item.publisher.as_deref().unwrap_or("—").to_owned();
                        let is_blocked = item.blocked.is_some();
                        let can_toggle = !is_blocked && !busy;
                        let status_text = status_label(item, &common, &l10n);
                        let status_text_color = if !is_blocked && item.enabled {
                            p.ink
                        } else {
                            p.muted
                        };
                        let loc_text = item.location.localized_label(&l10n);
                        let cmd_text = item.command.clone();
                        let has_cmd = !cmd_text.is_empty();

                        let note_max_w = (widths[0] * 0.40).clamp(58., 116.);
                        let left_view = view.clone();
                        let switch_view = view.clone();
                        let right_view = view.clone();
                        let row_table_left = table_left_list.clone();
                        let left_id = item_id.clone();
                        let right_id = item_id;
                        let double_item = item.clone();
                        let switch_item = item.clone();
                        let m_label = missing_label.clone();
                        let m_tip = missing_tip.clone();
                        let b_tip = blocked_tip.clone();
                        let p_tip = pinned_tip.clone();

                        horizontal()
                            .id(("startup-row", row.index))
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
                                    .when_some(icon, |d, image| {
                                        d.child(image.size(theme::spx(16.)).flex_shrink_0())
                                    })
                                    .when(missing_icon, |d| {
                                        d.child(
                                            horizontal()
                                                .justify_center()
                                                .size(theme::spx(16.))
                                                .flex_shrink_0()
                                                .child(scaled_glyph("app_window", 15., p.muted)),
                                        )
                                    })
                                    .child(
                                        div()
                                            .id(("startup-name", row.index))
                                            .min_w_0()
                                            .flex_shrink(1.)
                                            .truncate()
                                            .text_color(rgb(if item.enabled {
                                                p.ink
                                            } else {
                                                p.muted
                                            }))
                                            .when(!suppress_row_tips, |d| {
                                                d.tooltip(move |_, cx| {
                                                    cx.new(|_| ServiceTip(name_tip.clone())).into()
                                                })
                                            })
                                            .child(item.name.clone()),
                                    )
                                    .when(is_missing, |d| {
                                        d.child(
                                            div()
                                                .id(("startup-missing", row.index))
                                                .flex_shrink_0()
                                                .rounded_full()
                                                .px(theme::spx(6.))
                                                .py(theme::spx(1.))
                                                .border_1()
                                                .border_color(rgb(p.amber_edge))
                                                .bg(rgb(p.badge_warn_bg))
                                                .text_size(theme::fpx(11.))
                                                .line_height(theme::fpx(14.))
                                                .text_color(rgb(p.badge_warn_fg))
                                                .when(!suppress_row_tips, |d| {
                                                    d.tooltip(move |_, cx| {
                                                        cx.new(|_| ServiceTip(m_tip.clone())).into()
                                                    })
                                                })
                                                .child(m_label),
                                        )
                                    })
                                    .when_some(note, |d, note_text| {
                                        let full_note = note_text.clone();
                                        d.child(
                                            horizontal()
                                                .id(("startup-note", row.index))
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
                                                .when(!suppress_row_tips, |d| {
                                                    d.tooltip(move |_, cx| {
                                                        cx.new(|_| ServiceTip(full_note.clone()))
                                                            .into()
                                                    })
                                                })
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
                                                .id(("startup-pin", row.index))
                                                .ml_auto()
                                                .flex_shrink_0()
                                                .when(!suppress_row_tips, |d| {
                                                    d.tooltip(move |_, cx| {
                                                        cx.new(|_| ServiceTip(p_tip.clone())).into()
                                                    })
                                                })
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
                                    .child(publisher_text),
                            )
                            .child(
                                horizontal()
                                    .w(px(widths[2]))
                                    .flex_shrink_0()
                                    .pr(theme::spx(8.))
                                    .gap(theme::spx(8.))
                                    .child({
                                        let mut switch = div()
                                            .id(("startup-switch", row.index))
                                            .flex()
                                            .items_center()
                                            .flex_shrink_0()
                                            .w(theme::spx(30.))
                                            .h(theme::spx(16.))
                                            .rounded_full()
                                            .px(theme::spx(2.))
                                            .when(item.enabled, |d| d.justify_end())
                                            .when(!item.enabled, |d| d.justify_start())
                                            .when(!can_toggle, |d| d.bg(rgb(p.disabled)))
                                            .when(can_toggle && item.enabled, |d| d.bg(rgb(p.blue)))
                                            .when(can_toggle && !item.enabled, |d| {
                                                d.bg(rgb(p.toggle_off))
                                            })
                                            .when(is_blocked && !suppress_row_tips, |d| {
                                                d.tooltip(move |_, cx| {
                                                    cx.new(|_| ServiceTip(b_tip.clone())).into()
                                                })
                                            })
                                            .child(
                                                div()
                                                    .size(theme::spx(12.))
                                                    .rounded_full()
                                                    .bg(rgb(p.on_accent)),
                                            );
                                        if can_toggle {
                                            if overlay_open {
                                                switch = switch.cursor_pointer().on_mouse_down(
                                                    MouseButton::Left,
                                                    move |_, _, cx| {
                                                        cx.stop_propagation();
                                                        let _ =
                                                            switch_view.update(cx, |this, cx| {
                                                                this.startup_ui.clear_transient();
                                                                cx.notify();
                                                            });
                                                    },
                                                );
                                            } else {
                                                switch = switch
                                                    .cursor_pointer()
                                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                        cx.stop_propagation();
                                                    })
                                                    .on_click(move |_, _, cx| {
                                                        cx.stop_propagation();
                                                        let next_enabled = !switch_item.enabled;
                                                        let item_for_toggle = switch_item.clone();
                                                        let _ =
                                                            switch_view.update(cx, |this, cx| {
                                                                if this
                                                                    .startup_ui
                                                                    .context_menu
                                                                    .is_some()
                                                                    || this
                                                                        .startup_ui
                                                                        .filter_menu_open
                                                                {
                                                                    this.startup_ui
                                                                        .clear_transient();
                                                                    cx.notify();
                                                                    return;
                                                                }
                                                                this.search = false;
                                                                this.startup_ui.filter_menu_open =
                                                                    false;
                                                                this.startup_ui.context_menu = None;
                                                                this.startup_ui.selected = Some(
                                                                    item_for_toggle.id.clone(),
                                                                );
                                                                this.toggle_startup_item(
                                                                    item_for_toggle,
                                                                    next_enabled,
                                                                    cx,
                                                                );
                                                            });
                                                    });
                                            }
                                        }
                                        switch
                                    })
                                    .child(
                                        div()
                                            .truncate()
                                            .text_color(rgb(status_text_color))
                                            .child(status_text),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(widths[3]))
                                    .flex_shrink_0()
                                    .pr(theme::spx(8.))
                                    .truncate()
                                    .text_color(rgb(p.muted))
                                    .child(loc_text),
                            )
                            .child({
                                let cmd_tip = cmd_text.clone();
                                div()
                                    .id(("startup-cmd", row.index))
                                    .flex_1()
                                    .min_w(px(100.))
                                    .pr(theme::spx(12.))
                                    .font_family(theme::mono_font())
                                    .text_size(theme::fpx(12.))
                                    .truncate()
                                    .text_color(rgb(p.muted))
                                    .when(has_cmd && !suppress_row_tips, |d| {
                                        d.tooltip(move |_, cx| {
                                            cx.new(|_| ServiceTip(cmd_tip.clone())).into()
                                        })
                                    })
                                    .child(cmd_text)
                            })
                            .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                                let _ = left_view.update(cx, |this, cx| {
                                    let had_overlay = overlay_open
                                        || this.startup_ui.context_menu.is_some()
                                        || this.startup_ui.filter_menu_open;
                                    this.search = false;
                                    this.startup_ui.filter_menu_open = false;
                                    this.startup_ui.context_menu = None;
                                    this.startup_ui.selected = Some(left_id.clone());
                                    if !had_overlay && event.click_count >= 2 && can_toggle {
                                        this.toggle_startup_item(
                                            double_item.clone(),
                                            !double_item.enabled,
                                            cx,
                                        );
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
                                    this.startup_ui.filter_menu_open = false;
                                    this.startup_ui.selected = Some(right_id.clone());
                                    this.startup_ui.context_menu = Some(StartupContextMenu {
                                        id: right_id.clone(),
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
            .track_scroll(&self.startup_ui.scroll)
            .w_full()
            .flex_1();

            div()
                .flex()
                .relative()
                .flex_1()
                .min_h_0()
                .child(list)
                .child(columns::scrollbar_with_id(
                    "startup-scrollbar",
                    self.startup_ui.scroll.clone(),
                ))
        };

        let summary_text = label(&self.startup_l10n["summary"])
            .replace("{enabled}", &snap.enabled.to_string())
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
            .child(label(&self.startup_l10n["note"]));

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

    pub(super) fn startup_filter_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme::palette();
        let viewport = window.viewport_size();
        let bounds = self.startup_ui.filter_button_bounds.get();
        let scale = theme::ui_scale().max(theme::font_ratio());
        let menu_w = px(150. * scale);
        let row_h = f32::from(theme::row_height(30.));
        let est_h = px(LocationFilter::ALL.len() as f32 * row_h + 16. * theme::ui_scale());
        let left = (bounds.right() - menu_w)
            .min(viewport.width - menu_w - px(14.))
            .max(px(14.));
        let top = if bounds.bottom() + px(4.) + est_h <= viewport.height - px(14.) {
            bounds.bottom() + px(4.)
        } else {
            (bounds.top() - est_h - px(4.)).max(px(14.))
        };

        column()
            .id("startup-filter-menu")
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
                    this.startup_ui.filter_menu_open = false;
                    cx.notify();
                }),
            )
            .children(LocationFilter::ALL.into_iter().enumerate().map(|(i, opt)| {
                let checked = self.startup_ui.filter == opt;
                horizontal()
                    .id(("startup-filter-opt", i))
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
                            .child(opt.localized_label(&self.startup_l10n)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.startup_ui.filter = opt;
                        this.startup_ui.filter_menu_open = false;
                        this.startup_ui
                            .scroll
                            .scroll_to_item(0, ScrollStrategy::Top);
                        cx.notify();
                    }))
            }))
    }

    pub(super) fn startup_context_menu(
        &self,
        menu: StartupContextMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let Some(item) = self
            .startup_ui
            .snapshot
            .items
            .iter()
            .find(|it| it.id == menu.id)
            .cloned()
        else {
            return div().into_any_element();
        };

        let p = theme::palette();
        let viewport = window.viewport_size();
        let vw = f32::from(viewport.width);
        let vh = f32::from(viewport.height);

        let is_pinned = self.startup_ui.marks.is_pinned(&item.id);
        let existing_note = self.startup_ui.marks.note(&item.id).map(str::to_owned);
        let has_note = existing_note.is_some();

        let scale = theme::ui_scale().max(theme::font_ratio());
        let ui_scale = theme::ui_scale();
        let menu_w = MENU_WIDTH * scale;
        let sub_w = COPY_SUBMENU_WIDTH * scale;
        let row_h = f32::from(theme::row_height(30.));
        let div_h = 9. * ui_scale;
        let item_count = if has_note { 7 } else { 6 };
        let est_h = item_count as f32 * row_h + 3. * div_h + 10. * ui_scale;
        let left = f32::from(menu.position.x).min(vw - menu_w - 14.).max(14.);
        let top = f32::from(menu.position.y).min(vh - est_h - 14.).max(14.);

        let busy = self.startup_ui.busy;
        let can_toggle = !busy && item.blocked.is_none();
        let file_loc = item.exists.then(|| item.file_location.clone()).flatten();
        let can_open_loc = file_loc.is_some();
        let can_delete = !busy && item.deletable && item.delete_target.is_some();
        let has_cmd = !item.command.trim().is_empty();

        let titles = startup_column_titles(&self.common, &self.startup_l10n);
        let col_copy_spec = col_copy_spec(
            &item,
            menu.column,
            &titles,
            &self.common,
            &self.startup_l10n,
        );

        let main_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let sub_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));

        let mut panel = column()
            .id("startup-context-menu")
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
                    this.startup_ui.context_menu = None;
                    cx.notify();
                })
            });

        // 1: Enable / Disable
        {
            let toggle_text = label(&self.common[if item.enabled { "disable" } else { "enable" }]);
            let item_clone = item.clone();
            let next_enabled = !item.enabled;
            let mut row = menu_item_shell(("startup-ctx", 0), can_toggle, false)
                .on_hover(close_copy_hover(cx))
                .child(div().w(theme::spx(15.)).flex_shrink_0())
                .child(div().flex_1().child(toggle_text));
            if can_toggle {
                row = row.on_click(cx.listener(move |this, _, _, cx| {
                    this.startup_ui.context_menu = None;
                    this.toggle_startup_item(item_clone.clone(), next_enabled, cx);
                }));
            }
            panel = panel.child(row);
        }

        panel = panel.child(menu_divider());

        // 2: Open file location
        {
            let mut row = menu_item_shell(("startup-ctx", 1), can_open_loc, false)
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
                    this.startup_ui.context_menu = None;
                    this.run_open_startup_location(path.clone(), cx);
                }));
            }
            panel = panel.child(row);
        }

        // 3: Copy submenu trigger
        {
            let copy_row = menu_item_shell(("startup-ctx", 2), true, false)
                .when(menu.copy_open, |d| d.bg(rgb(p.menu_hover)))
                .child(scaled_glyph("copy", 14., p.ink))
                .child(div().flex_1().child(label(&self.common["edit"]["copy"])))
                .child(scaled_glyph("chevron_right", 13., p.muted))
                .on_hover(cx.listener(|this, over: &bool, _, cx| {
                    if *over
                        && let Some(m) = &mut this.startup_ui.context_menu
                        && !m.copy_open
                    {
                        m.copy_open = true;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(m) = &mut this.startup_ui.context_menu {
                        m.copy_open = true;
                        cx.notify();
                    }
                }));
            panel = panel.child(copy_row);
        }

        panel = panel.child(menu_divider());

        // 4: Delete
        {
            let mut row = menu_item_shell(("startup-ctx", 3), can_delete, true)
                .on_hover(close_copy_hover(cx))
                .child(scaled_glyph(
                    "trash",
                    14.,
                    if can_delete { p.red } else { p.disabled },
                ))
                .child(div().flex_1().child(label(&self.common["delete"])))
                .when(!item.deletable, |d| {
                    d.child(
                        div()
                            .text_size(theme::fpx(11.))
                            .text_color(rgb(p.muted))
                            .child(label(&self.startup_l10n["delete"]["disableOnly"])),
                    )
                });
            if can_delete {
                let del_item = item.clone();
                row = row.on_click(cx.listener(move |this, _, _, cx| {
                    this.startup_ui.context_menu = None;
                    this.startup_ui.delete_modal = Some(StartupDeleteModal {
                        item: del_item.clone(),
                    });
                    cx.notify();
                }));
            }
            panel = panel.child(row);
        }

        panel = panel.child(menu_divider());

        // 5: Pin / Unpin
        {
            let pin_id = item.id.clone();
            let row = menu_item_shell(("startup-ctx", 4), true, false)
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
                    this.startup_ui.context_menu = None;
                    if let Err(err) = this.startup_ui.marks.toggle_pin(&pin_id) {
                        this.show_toast(err, true, cx);
                    } else {
                        cx.notify();
                    }
                }));
            panel = panel.child(row);
        }

        // 6: Add / Edit note
        {
            let note_id = item.id.clone();
            let note_name = item.name.clone();
            let loc_label = item.location.localized_label(&self.startup_l10n);
            let draft = existing_note.unwrap_or_default();
            let row = menu_item_shell(("startup-ctx", 5), true, false)
                .child(scaled_glyph("note", 14., p.ink))
                .child(div().flex_1().child(label(
                    &self.common["marks"][if has_note { "editNote" } else { "addNote" }],
                )))
                .on_hover(close_copy_hover(cx))
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.startup_ui.context_menu = None;
                    this.focus.focus(w, cx);
                    this.text_input = Default::default();
                    this.startup_ui.note_modal = Some(StartupNoteModal {
                        id: note_id.clone(),
                        name: note_name.clone(),
                        location_label: loc_label.clone(),
                        draft: draft.clone(),
                        had_note: has_note,
                    });
                    cx.notify();
                }));
            panel = panel.child(row);
        }

        // 7: Delete note (only when note exists)
        if has_note {
            let del_note_id = item.id.clone();
            let row = menu_item_shell(("startup-ctx", 6), true, false)
                .child(scaled_glyph("trash", 14., p.ink))
                .child(
                    div()
                        .flex_1()
                        .child(label(&self.common["marks"]["deleteNote"])),
                )
                .on_hover(close_copy_hover(cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.startup_ui.context_menu = None;
                    if let Err(err) = this.startup_ui.marks.clear_note(&del_note_id) {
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

        let copy_item_top = top + 4. * ui_scale + 2. * row_h + div_h;
        let sub_count = if col_copy_spec.is_some() { 4 } else { 3 };
        let sub_h = sub_count as f32 * row_h + div_h + 10. * ui_scale;
        let sub_left = if left + menu_w + 4. + sub_w <= vw - 14. {
            left + menu_w + 4.
        } else {
            (left - sub_w - 4.).max(14.)
        };
        let sub_top = copy_item_top.min(vh - sub_h - 14.).max(14.);

        let mut submenu = column()
            .id("startup-copy-submenu")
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
                    this.startup_ui.context_menu = None;
                    cx.notify();
                })
            });

        // Submenu item 0: Command
        {
            let cmd_copy = item.command.clone();
            let mut row = menu_item_shell(("startup-copy", 0), has_cmd, false)
                .child(div().flex_1().child(label(&self.common["command"])));
            if has_cmd {
                row = row.on_click(cx.listener(move |this, _, _, cx| {
                    this.startup_ui.context_menu = None;
                    cx.write_to_clipboard(ClipboardItem::new_string(cmd_copy.clone()));
                    let msg = label(&this.actions_l10n["copied"])
                        .replace("{what}", &label(&this.startup_l10n["copied"]["command"]));
                    this.show_toast(msg, false, cx);
                }));
            }
            submenu = submenu.child(row);
        }

        // Submenu item 1: Name (Ctrl+C)
        {
            let item_clone = item.clone();
            submenu = submenu.child(
                menu_item_shell(("startup-copy", 1), true, false)
                    .child(div().flex_1().child(label(&self.common["name"])))
                    .child(
                        div()
                            .text_size(theme::fpx(11.))
                            .text_color(rgb(p.muted))
                            .child("Ctrl+C"),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.startup_ui.context_menu = None;
                        this.copy_startup_name(&item_clone, cx);
                    })),
            );
        }

        // Submenu item 2: Clicked column (1..=3)
        if let Some((col_title, col_val, valid)) = col_copy_spec {
            let item_label =
                label(&self.processes_l10n["menu"]["copyColumn"]).replace("{column}", &col_title);
            let mut row = menu_item_shell(("startup-copy", 2), valid, false)
                .child(div().flex_1().truncate().child(item_label));
            if valid {
                row = row.on_click(cx.listener(move |this, _, _, cx| {
                    this.startup_ui.context_menu = None;
                    cx.write_to_clipboard(ClipboardItem::new_string(col_val.clone()));
                    let what = label(&this.processes_l10n["menu"]["columnWhat"])
                        .replace("{column}", &col_title);
                    let msg = label(&this.actions_l10n["copied"]).replace("{what}", &what);
                    this.show_toast(msg, false, cx);
                }));
            }
            submenu = submenu.child(row);
        }

        submenu = submenu.child(menu_divider());

        // Submenu item 3: Details (Ctrl+Shift+C)
        {
            let item_clone = item;
            submenu = submenu.child(
                menu_item_shell(("startup-copy", 3), true, false)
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
                        this.startup_ui.context_menu = None;
                        this.copy_startup_details(&item_clone, cx);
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

    pub(super) fn startup_delete_modal(
        &self,
        modal: StartupDeleteModal,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme::palette();
        let item = modal.item;
        let title = label(&self.startup_l10n["delete"]["title"]).replace("{name}", &item.name);

        let (body, is_system_timer) = match &item.delete_target {
            Some(DeleteTarget::UserDesktop { entry, .. }) => (
                label(&self.startup_l10n["delete"]["bodyUserAutostart"]).replace("{entry}", entry),
                false,
            ),
            Some(DeleteTarget::UserScript {
                entry, is_symlink, ..
            }) => {
                let key = if *is_symlink {
                    "bodyUserScriptSymlink"
                } else {
                    "bodyUserScript"
                };
                (
                    label(&self.startup_l10n["delete"][key]).replace("{entry}", entry),
                    false,
                )
            }
            Some(DeleteTarget::CustomTimer {
                unit, is_system, ..
            }) => (
                label(&self.startup_l10n["delete"]["bodyTimer"]).replace("{unit}", unit),
                *is_system,
            ),
            Some(DeleteTarget::UserCron { .. }) => {
                (label(&self.startup_l10n["delete"]["bodyCron"]), false)
            }
            None => (
                label(&self.startup_l10n["delete"]["bodyGeneric"]).replace("{name}", &item.entry),
                false,
            ),
        };

        let detail_path = item
            .file_location
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| item.exec_path.as_deref().filter(|s| !s.trim().is_empty()))
            .or_else(|| (!item.command.trim().is_empty()).then_some(item.command.as_str()))
            .map(str::to_owned);

        div()
            .id("startup-delete-backdrop")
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
                    if !this.startup_ui.busy {
                        this.startup_ui.delete_modal = None;
                        cx.notify();
                    }
                }),
            )
            .child(
                column()
                    .id("startup-delete-modal")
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
                    .when_some(detail_path, |d, path| {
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
                    .when(is_system_timer, |d| {
                        d.child(
                            div()
                                .p(theme::spx(12.))
                                .rounded_md()
                                .bg(rgb(p.red_bg))
                                .border_1()
                                .border_color(rgb(p.red_edge))
                                .text_size(theme::fpx(12.))
                                .text_color(rgb(p.red))
                                .child(label(&self.startup_l10n["delete"]["systemTimerHint"])),
                        )
                    })
                    .child(
                        horizontal()
                            .justify_end()
                            .gap(theme::spx(8.))
                            .mt(theme::spx(8.))
                            .child(
                                div()
                                    .id("startup-delete-cancel")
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
                                        this.startup_ui.delete_modal = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id("startup-delete-confirm")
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
                                        this.startup_ui.delete_modal = None;
                                        this.run_startup_delete(item.clone(), cx);
                                    })),
                            ),
                    ),
            )
    }

    pub(super) fn startup_note_modal(
        &self,
        modal: StartupNoteModal,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme::palette();
        let count = modal.draft.chars().count();
        let placeholder = label(&self.common["marks"]["placeholder"]);
        let subtitle = format!("{} · {}", modal.name, modal.location_label);

        div()
            .id("startup-note-backdrop")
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
                    this.startup_ui.note_modal = None;
                    cx.notify();
                }),
            )
            .child(
                column()
                    .id("startup-note-modal")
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
                        div()
                            .text_size(theme::fpx(12.))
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
                                        super::text_input::Target::StartupNote,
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
                                let id = modal.id.clone();
                                d.child(
                                    div()
                                        .id("startup-note-delete")
                                        .px(theme::spx(8.))
                                        .py(theme::spx(6.))
                                        .rounded_md()
                                        .cursor_pointer()
                                        .hover(move |h| h.bg(rgb(p.red_bg)))
                                        .text_size(theme::fpx(12.5))
                                        .text_color(rgb(p.red))
                                        .child(label(&self.common["marks"]["deleteNote"]))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.startup_ui.note_modal = None;
                                            if let Err(err) = this.startup_ui.marks.clear_note(&id)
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
                                            .id("startup-note-cancel")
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
                                                this.startup_ui.note_modal = None;
                                                cx.notify();
                                            })),
                                    )
                                    .child({
                                        let id = modal.id;
                                        let draft = modal.draft;
                                        div()
                                            .id("startup-note-save")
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
                                                this.startup_ui.note_modal = None;
                                                if let Err(err) =
                                                    this.startup_ui.marks.set_note(&id, &draft)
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
    use super::*;
    use crate::startup::{StartupBlocked, StartupLocation, ToggleTarget};
    use std::{env, fs};

    fn make_item(
        id: &str,
        name: &str,
        publisher: Option<&str>,
        enabled: bool,
        location: StartupLocation,
        command: &str,
    ) -> StartupItem {
        StartupItem {
            id: id.to_owned(),
            name: name.to_owned(),
            entry: format!("{name}.desktop"),
            publisher: publisher.map(str::to_owned),
            enabled,
            blocked: None,
            location,
            command: command.to_owned(),
            exec_path: Some("/usr/bin/app".to_owned()),
            exists: true,
            file_location: Some("/etc/xdg/autostart/app.desktop".to_owned()),
            icon_key: None,
            deletable: false,
            delete_target: None,
            toggle_target: ToggleTarget::UserDesktop {
                path: PathBuf::from("/tmp/app.desktop"),
            },
        }
    }

    fn row_indices(v: &VisibleStartup) -> Vec<usize> {
        v.rows.iter().map(|r| r.index).collect()
    }

    fn test_startup_l10n() -> serde_json::Value {
        serde_json::from_str(include_str!("../../../../locales/zh-CN/startup.json")).unwrap()
    }

    fn test_marks(tag: &str) -> (StartupMarks, PathBuf) {
        let dir = env::temp_dir().join(format!("argus-startup-ui-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("startup_marks.json");
        (StartupMarks::from_path_for_test(path), dir)
    }

    #[test]
    fn filtering_location_and_multi_word_query() {
        let items = vec![
            make_item(
                "autostart:user:alpha.desktop",
                "AlphaSync",
                Some("Contoso Ltd"),
                true,
                StartupLocation::UserAutostart,
                "/usr/bin/alpha-sync --minimized",
            ),
            make_item(
                "flatpak:user:org.example.Chat",
                "ChatBox",
                Some("Example Org"),
                false,
                StartupLocation::FlatpakAutostart,
                "flatpak run org.example.Chat",
            ),
            make_item(
                "script:user:backup.sh",
                "backup.sh",
                None,
                true,
                StartupLocation::UserScript,
                "/home/user/.config/autostart-scripts/backup.sh",
            ),
            make_item(
                "timer:user:clean.timer",
                "clean-cache",
                Some("Systemd"),
                true,
                StartupLocation::UserTimer,
                "/usr/local/bin/clean-cache --quiet",
            ),
        ];

        let startup_l10n = test_startup_l10n();
        let (mut marks, dir) = test_marks("filter");
        marks
            .set_note("script:user:backup.sh", "nightly home snapshot")
            .unwrap();

        assert_eq!(
            row_indices(&visible_startup(
                &items,
                &marks,
                LocationFilter::Autostart,
                "",
                StartupSort::Name,
                false,
                &startup_l10n,
            )),
            vec![0]
        );
        assert_eq!(
            row_indices(&visible_startup(
                &items,
                &marks,
                LocationFilter::Package,
                "",
                StartupSort::Name,
                false,
                &startup_l10n,
            )),
            vec![1]
        );
        assert_eq!(
            row_indices(&visible_startup(
                &items,
                &marks,
                LocationFilter::Script,
                "",
                StartupSort::Name,
                false,
                &startup_l10n,
            )),
            vec![2]
        );
        assert_eq!(
            row_indices(&visible_startup(
                &items,
                &marks,
                LocationFilter::Task,
                "",
                StartupSort::Name,
                false,
                &startup_l10n,
            )),
            vec![3]
        );

        // Multi-word across name + publisher + command
        assert_eq!(
            row_indices(&visible_startup(
                &items,
                &marks,
                LocationFilter::All,
                "contoso --minimized alpha",
                StartupSort::Name,
                false,
                &startup_l10n,
            )),
            vec![0]
        );

        // Multi-word across location + note
        assert_eq!(
            row_indices(&visible_startup(
                &items,
                &marks,
                LocationFilter::All,
                "启动脚本 nightly",
                StartupSort::Name,
                false,
                &startup_l10n,
            )),
            vec![2]
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sorting_all_columns_and_pinned_on_top() {
        let mut blocked_item = make_item(
            "cron:system:check",
            "gamma-check",
            None,
            false,
            StartupLocation::SystemCron,
            "/usr/sbin/check",
        );
        blocked_item.blocked = Some(StartupBlocked::Unavailable);

        let items = vec![
            make_item(
                "autostart:user:b.desktop",
                "Beta",
                Some("Zulu Corp"),
                false,
                StartupLocation::UserAutostart,
                "/usr/bin/beta",
            ),
            make_item(
                "flatpak:user:a.desktop",
                "alpha",
                Some("Acme Inc"),
                true,
                StartupLocation::FlatpakAutostart,
                "/usr/bin/alpha",
            ),
            blocked_item,
        ];

        let startup_l10n = test_startup_l10n();
        let (mut marks, dir) = test_marks("sort");

        // Name asc / desc
        assert_eq!(
            row_indices(&visible_startup(
                &items,
                &marks,
                LocationFilter::All,
                "",
                StartupSort::Name,
                false,
                &startup_l10n,
            )),
            vec![1, 0, 2]
        );
        assert_eq!(
            row_indices(&visible_startup(
                &items,
                &marks,
                LocationFilter::All,
                "",
                StartupSort::Name,
                true,
                &startup_l10n,
            )),
            vec![2, 0, 1]
        );

        // Publisher asc / desc (Some before None on asc)
        assert_eq!(
            row_indices(&visible_startup(
                &items,
                &marks,
                LocationFilter::All,
                "",
                StartupSort::Publisher,
                false,
                &startup_l10n,
            )),
            vec![1, 0, 2]
        );
        assert_eq!(
            row_indices(&visible_startup(
                &items,
                &marks,
                LocationFilter::All,
                "",
                StartupSort::Publisher,
                true,
                &startup_l10n,
            )),
            vec![2, 0, 1]
        );

        // Enabled asc / desc (enabled -> disabled -> blocked)
        assert_eq!(
            row_indices(&visible_startup(
                &items,
                &marks,
                LocationFilter::All,
                "",
                StartupSort::Enabled,
                false,
                &startup_l10n,
            )),
            vec![1, 0, 2]
        );
        assert_eq!(
            row_indices(&visible_startup(
                &items,
                &marks,
                LocationFilter::All,
                "",
                StartupSort::Enabled,
                true,
                &startup_l10n,
            )),
            vec![2, 0, 1]
        );

        // Location asc / desc ("应用包（当前用户）", "计划任务（所有用户）", "自启动目录（当前用户）")
        let loc_asc = row_indices(&visible_startup(
            &items,
            &marks,
            LocationFilter::All,
            "",
            StartupSort::Location,
            false,
            &startup_l10n,
        ));
        let mut loc_desc = row_indices(&visible_startup(
            &items,
            &marks,
            LocationFilter::All,
            "",
            StartupSort::Location,
            true,
            &startup_l10n,
        ));
        loc_desc.reverse();
        assert_eq!(loc_asc, loc_desc);
        assert_ne!(loc_asc, vec![0, 1, 2]);

        // Pinned rows always on top + last_pinned_index
        marks.toggle_pin("cron:system:check").unwrap();
        marks.toggle_pin("autostart:user:b.desktop").unwrap();
        let pinned = visible_startup(
            &items,
            &marks,
            LocationFilter::All,
            "",
            StartupSort::Name,
            false,
            &startup_l10n,
        );
        assert_eq!(row_indices(&pinned), vec![0, 2, 1]);
        assert_eq!(pinned.last_pinned_index, Some(1));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn column_widths_and_hit_testing() {
        let narrow = column_widths(600.);
        assert_eq!(narrow, [210., 130., 112., 160.]);

        let standard = column_widths(1000.);
        assert_eq!(standard, [230., 140., 112., 160.]);

        let wide = column_widths(2000.);
        assert_eq!(wide, [340., 220., 112., 225.]);

        assert_eq!(column_at_x(10., 25., standard), 0);
        assert_eq!(column_at_x(254., 25., standard), 0);
        assert_eq!(column_at_x(255., 25., standard), 1);
        assert_eq!(column_at_x(395., 25., standard), 2);
        assert_eq!(column_at_x(507., 25., standard), 3);
        assert_eq!(column_at_x(667., 25., standard), 4);
    }

    #[test]
    fn details_formatting_omits_dash() {
        let common: serde_json::Value =
            serde_json::from_str(include_str!("../../../../locales/zh-CN/common.json")).unwrap();
        let startup_l10n: serde_json::Value =
            serde_json::from_str(include_str!("../../../../locales/zh-CN/startup.json")).unwrap();
        let titles = startup_column_titles(&common, &startup_l10n);

        let item = make_item(
            "script:user:hello.sh",
            "hello.sh",
            None,
            false,
            StartupLocation::UserScript,
            "",
        );
        let formatted = format_startup_details(&item, &titles, &common, &startup_l10n);
        let lines: Vec<&str> = formatted.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], format!("{}：hello.sh", titles[0]));
        assert_eq!(
            lines[1],
            format!("{}：{}", titles[2], common["disabled"].as_str().unwrap())
        );
        assert_eq!(
            lines[2],
            format!(
                "{}：{}",
                titles[3],
                StartupLocation::UserScript.localized_label(&startup_l10n)
            )
        );
        assert!(!formatted.contains(&titles[1]));
        assert!(!formatted.contains(&titles[4]));
        assert!(!formatted.contains('—'));
    }

    #[test]
    fn col_copy_spec_covers_middle_columns_only() {
        let common: serde_json::Value =
            serde_json::from_str(include_str!("../../../../locales/zh-CN/common.json")).unwrap();
        let startup_l10n: serde_json::Value =
            serde_json::from_str(include_str!("../../../../locales/zh-CN/startup.json")).unwrap();
        let titles = startup_column_titles(&common, &startup_l10n);

        let item = make_item(
            "autostart:user:alpha.desktop",
            "AlphaSync",
            Some("Contoso Ltd"),
            true,
            StartupLocation::UserAutostart,
            "/usr/bin/alpha-sync --minimized",
        );

        assert_eq!(
            col_copy_spec(&item, 0, &titles, &common, &startup_l10n),
            None
        );
        assert_eq!(
            col_copy_spec(&item, 4, &titles, &common, &startup_l10n),
            None
        );
        assert_eq!(
            col_copy_spec(&item, 1, &titles, &common, &startup_l10n),
            Some((titles[1].clone(), "Contoso Ltd".to_owned(), true))
        );
        assert_eq!(
            col_copy_spec(&item, 2, &titles, &common, &startup_l10n),
            Some((
                titles[2].clone(),
                common["enabled"].as_str().unwrap().to_owned(),
                true
            ))
        );
        assert_eq!(
            col_copy_spec(&item, 3, &titles, &common, &startup_l10n),
            Some((
                titles[3].clone(),
                StartupLocation::UserAutostart.localized_label(&startup_l10n),
                true
            ))
        );

        let no_pub_item = make_item(
            "script:user:backup.sh",
            "backup.sh",
            None,
            false,
            StartupLocation::UserScript,
            "/usr/local/bin/backup.sh",
        );
        assert_eq!(
            col_copy_spec(&no_pub_item, 1, &titles, &common, &startup_l10n),
            Some((titles[1].clone(), "—".to_owned(), false))
        );
    }
}
