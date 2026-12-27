use super::*;
use crate::chart as history_chart;
use crate::history::{self as h, Axis, Group, Kind, Metric, Process, Unit};
use gpui::{Bounds, MouseButton, PathBuilder, Pixels, canvas, point, relative, rgba};
use std::{
    cell::Cell,
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
};

const DURATIONS: [u64; 5] = [300_000, 900_000, 3_600_000, 21_600_000, 86_400_000];

#[derive(Clone)]
struct Track {
    main: Metric,
    right: Option<Metric>,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            main: Metric::new(Group::Cpu, Kind::Usage, ""),
            right: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Main(usize),
    Right(usize),
    Add,
    Duration,
    Columns,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Column {
    Cpu,
    Memory,
    Read,
    Write,
    Io,
    Threads,
    Handles,
    Gpu,
    Trend,
}

impl Column {
    const ALL: [Self; 9] = [
        Self::Trend,
        Self::Cpu,
        Self::Memory,
        Self::Io,
        Self::Read,
        Self::Write,
        Self::Threads,
        Self::Handles,
        Self::Gpu,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Memory => "memory",
            Self::Read => "read",
            Self::Write => "write",
            Self::Io => "io",
            Self::Threads => "threads",
            Self::Handles => "handles",
            Self::Gpu => "gpu",
            Self::Trend => "trend",
        }
    }
    fn value(self, p: &Process) -> Option<f64> {
        match self {
            Self::Cpu => p.cpu.map(f64::from),
            Self::Gpu => p.gpu.map(f64::from),
            Self::Memory => p.rss.map(|n| n as f64),
            Self::Read => p.io[0].map(f64::from),
            Self::Write => p.io[1].map(f64::from),
            Self::Io => p.io[2].map(f64::from),
            Self::Threads => p.threads.map(f64::from),
            Self::Handles => p.handles.map(f64::from),
            Self::Trend => None,
        }
    }
    fn process_metric(self) -> h::ProcessMetric {
        match self {
            Self::Cpu | Self::Trend => h::ProcessMetric::Cpu,
            Self::Gpu => h::ProcessMetric::Gpu,
            Self::Memory => h::ProcessMetric::Memory,
            Self::Read => h::ProcessMetric::Read,
            Self::Write => h::ProcessMetric::Write,
            Self::Io => h::ProcessMetric::Io,
            Self::Threads => h::ProcessMetric::Threads,
            Self::Handles => h::ProcessMetric::Handles,
        }
    }
    fn format(self, value: Option<f64>) -> String {
        value.map_or_else(
            || "—".into(),
            |v| match self {
                Self::Cpu | Self::Gpu => Unit::Percent.format(v),
                Self::Memory => Unit::Bytes.format(v),
                Self::Read | Self::Write | Self::Io => Unit::BytesPerSecond.format(v),
                _ => Unit::Count.format(v),
            },
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DiskQueryKey {
    start: u64,
    end: u64,
    instant: u64,
    range: bool,
    need_trends: bool,
    gpu_trend: bool,
    observed_process: Option<(u32, u64)>,
    observed_metric: h::ProcessMetric,
    need_top_cpu: bool,
    need_top_gpu: bool,
}

pub(super) struct HistoryUi {
    l10n: &'static serde_json::Value,
    tracks: Vec<Track>,
    menu: Option<Menu>,
    group: Option<Group>,
    query: String,
    duration: usize,
    hover: Option<u64>,
    pin: Option<u64>,
    end: Option<u64>,
    dragging: bool,
    split_share: f32,
    split_drag: Option<(Pixels, f32, f32)>,
    split_bounds: Rc<Cell<Bounds<Pixels>>>,
    process_mode: bool,
    process_kind: Column,
    process: Option<((u32, u64), String)>,
    process_query: String,
    process_search: bool,
    search: bool,
    range: bool,
    columns: Vec<Column>,
    sort: Option<Column>,
    descending: bool,
    cache_key: Option<(u64, u64, bool)>,
    cached: Vec<Process>,
    trends: BTreeMap<(u32, u64), Vec<Option<f64>>>,
    trend_key: Option<(u64, u64, bool)>,
    disk_query_seq: u64,
    disk_query_key: Option<DiskQueryKey>,
    disk_result_key: Option<DiskQueryKey>,
    disk_in_flight: bool,
    disk_process_series: Vec<(u64, Option<f64>)>,
    disk_top_cpu_by_time: Vec<(u64, Vec<(Arc<str>, f64)>)>,
    disk_top_gpu_by_time: Vec<(u64, Vec<(Arc<str>, f64)>)>,
}

impl Default for HistoryUi {
    fn default() -> Self {
        Self {
            l10n: crate::i18n::value(crate::i18n::LocaleFile::History),
            tracks: vec![Track::default()],
            menu: None,
            group: None,
            query: String::new(),
            duration: 0,
            hover: None,
            pin: None,
            end: None,
            dragging: false,
            split_share: 0.62,
            split_drag: None,
            split_bounds: Rc::new(Cell::new(Bounds::default())),
            process_mode: false,
            process_kind: Column::Cpu,
            process: None,
            process_query: String::new(),
            process_search: false,
            search: false,
            range: false,
            columns: vec![
                Column::Trend,
                Column::Cpu,
                Column::Memory,
                Column::Io,
                Column::Gpu,
            ],
            sort: Some(Column::Cpu),
            descending: true,
            cache_key: None,
            cached: vec![],
            trends: BTreeMap::new(),
            trend_key: None,
            disk_query_seq: 0,
            disk_query_key: None,
            disk_result_key: None,
            disk_in_flight: false,
            disk_process_series: vec![],
            disk_top_cpu_by_time: vec![],
            disk_top_gpu_by_time: vec![],
        }
    }
}

impl HistoryUi {
    pub(super) fn reload_locale(&mut self) {
        self.l10n = crate::i18n::value(crate::i18n::LocaleFile::History);
    }

    pub(super) fn release_caches(&mut self) {
        self.cached = Vec::new();
        self.trends = BTreeMap::new();
        self.disk_process_series = Vec::new();
        self.disk_top_cpu_by_time = Vec::new();
        self.disk_top_gpu_by_time = Vec::new();
        self.cache_key = None;
        self.trend_key = None;
        self.disk_query_key = None;
        self.disk_result_key = None;
        self.disk_in_flight = false;
        self.disk_query_seq = self.disk_query_seq.wrapping_add(1);
    }

    pub(super) fn text_target(&self) -> Option<super::text_input::Target> {
        use super::text_input::Target;
        if self.search && self.menu.is_some() {
            Some(Target::HistoryMetric)
        } else if self.process_search {
            Some(Target::HistoryProcess)
        } else {
            None
        }
    }

    pub(super) fn text(&self, target: super::text_input::Target) -> Option<&str> {
        use super::text_input::Target;
        match target {
            Target::HistoryMetric => Some(&self.query),
            Target::HistoryProcess => Some(&self.process_query),
            _ => None,
        }
    }

    pub(super) fn text_mut(&mut self, target: super::text_input::Target) -> Option<&mut String> {
        use super::text_input::Target;
        match target {
            Target::HistoryMetric => Some(&mut self.query),
            Target::HistoryProcess => Some(&mut self.process_query),
            _ => None,
        }
    }

    pub(super) fn close_menu(&mut self) {
        self.menu = None;
        self.search = false;
        self.dragging = false;
        self.split_drag = None;
        self.query.clear();
    }
    fn ui(&self, key: &str) -> String {
        label(&self.l10n["ui"][key])
    }
    fn group_label(&self, group: Group) -> String {
        label(&self.l10n["group"][group.label()])
    }
    fn metric_label(&self, m: &Metric) -> String {
        let kind = label(&self.l10n["kind"][m.kind.label()]);
        if !m.device.is_empty() {
            return kind;
        }
        match (m.group, m.kind) {
            (Group::Cpu, _) | (Group::Gpu, _) => format!("{} {kind}", self.ui(m.group.label())),
            (Group::Memory, Kind::Used) => format!("{} {kind}", self.ui("memory")),
            (Group::Disk, Kind::Traffic) => format!("{}{}", self.ui("disk"), kind),
            (Group::Network, Kind::Traffic) => format!("{}{}", self.ui("network"), kind),
            _ => kind,
        }
    }
    fn duration(&self) -> u64 {
        DURATIONS[self.duration]
    }
    fn duration_label(&self, i: usize) -> String {
        let minutes = DURATIONS[i] / 60_000;
        if minutes < 60 {
            self.ui("duration")
                .replace("{minutes}", &minutes.to_string())
        } else {
            self.ui("hours")
                .replace("{hours}", &(minutes / 60).to_string())
        }
    }
    fn open(&mut self, menu: Menu) {
        if self.menu == Some(menu) {
            self.close_menu();
            return;
        }
        self.menu = Some(menu);
        self.process_search = false;
        self.group = None;
        self.query.clear();
        self.search = matches!(menu, Menu::Main(_) | Menu::Right(_) | Menu::Add);
        self.hover = None;
    }
    pub(super) fn select_group(
        &mut self,
        group: Group,
        catalog: &std::collections::BTreeSet<Metric>,
    ) {
        let kind = match group {
            Group::Cpu | Group::Gpu => Kind::Usage,
            Group::Memory => Kind::Used,
            Group::Battery => Kind::Charge,
            Group::System => Kind::Processes,
            Group::Disk | Group::Network => Kind::Traffic,
        };
        let mut target = Metric::new(group, kind, "");
        if !catalog.contains(&target)
            && let Some(matched) = catalog
                .iter()
                .find(|m| m.group == group && m.kind == kind)
                .or_else(|| catalog.iter().find(|m| m.group == group))
        {
            target = matched.clone();
        }
        self.process_mode = false;
        if self.tracks.is_empty() {
            self.tracks.push(Track {
                main: target,
                right: None,
            });
        } else {
            if self.tracks[0].right.as_ref() == Some(&target) {
                self.tracks[0].right = None;
            }
            self.tracks[0].main = target;
        }
        self.close_menu();
        self.hover = None;
    }

    pub(super) fn split_dragging(&self) -> bool {
        self.split_drag.is_some()
    }

    pub(super) fn split_drag_to(&mut self, y: Pixels) {
        if let Some((start_y, share, usable)) = self.split_drag {
            self.split_share = split_share_at(share, f32::from(y - start_y), usable);
        }
    }

    pub(super) fn end_split_drag(&mut self) {
        self.split_drag = None;
    }

    fn window(&self, latest: u64) -> (u64, u64) {
        let end = self.end.unwrap_or(latest).min(latest);
        (end.saturating_sub(self.duration()), end)
    }
    fn seek(&mut self, time: u64, first: u64, last: u64) {
        let half = self.duration() / 2;
        let end = time
            .saturating_add(half)
            .max(first.saturating_add(self.duration()))
            .min(last);
        self.end = (end < last).then_some(end);
        self.pin = None;
        self.hover = None;
    }
    fn show_latest(&mut self) {
        self.end = None;
        self.pin = None;
        self.hover = None;
    }

    fn show_full_range(&mut self, clear_pin: bool) {
        self.duration = DURATIONS.len() - 1;
        self.end = None;
        if clear_pin {
            self.pin = None;
        }
        self.hover = None;
    }

    fn zoom(&mut self, zoom_in: bool, bounds: Option<(u64, u64)>) -> bool {
        let next = zoom_step(self.duration, zoom_in);
        if next == self.duration {
            return false;
        }
        let old_duration = self.duration();
        let new_duration = DURATIONS[next];
        self.end =
            zoom_end_preserving_focus(self.end, old_duration, new_duration, self.pin, bounds);
        self.duration = next;
        self.hover = None;
        true
    }

    fn pan_by_wheel(&mut self, first: u64, last: u64, delta: f32) {
        let next = pan_end_by_step(self.end, self.duration(), first, last, delta > 0.0);
        self.end = Some(next);
        self.hover = None;
    }
}

fn record_time_bounds(records: &VecDeque<h::Record>) -> Option<(u64, u64)> {
    Some((records.front()?.time, records.back()?.time))
}

fn nearest_record_index(records: &VecDeque<h::Record>, time: u64) -> Option<usize> {
    if records.is_empty() {
        return None;
    }
    let i = records.partition_point(|r| r.time < time);
    match (i.checked_sub(1), (i < records.len()).then_some(i)) {
        (Some(a), Some(b)) => {
            if time - records[a].time <= records[b].time - time {
                Some(a)
            } else {
                Some(b)
            }
        }
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

fn step_pin_timestamp(
    records: &VecDeque<h::Record>,
    pin: Option<u64>,
    hover: Option<u64>,
    start: u64,
    end: u64,
    delta: isize,
) -> Option<u64> {
    if records.is_empty() {
        return None;
    }
    let anchor_idx = if let Some(t) = pin.or(hover) {
        nearest_record_index(records, t)?
    } else {
        let after_end = records.partition_point(|r| r.time <= end);
        if after_end > 0 && records[after_end - 1].time >= start {
            after_end - 1
        } else {
            nearest_record_index(records, end)?
        }
    };
    let max_idx = records.len() - 1;
    let next_idx = if delta < 0 {
        anchor_idx.saturating_sub(delta.unsigned_abs())
    } else {
        anchor_idx.saturating_add(delta as usize).min(max_idx)
    };
    Some(records[next_idx].time)
}

fn visible_record_count(records: &VecDeque<h::Record>, start: u64, end: u64) -> usize {
    let lo = records.partition_point(|r| r.time < start);
    let hi = records.partition_point(|r| r.time <= end);
    hi.saturating_sub(lo)
}

fn page_step_size(visible_count: usize) -> isize {
    (visible_count / 10).max(5) as isize
}

fn home_pin_timestamp(
    records: &VecDeque<h::Record>,
    pin: Option<u64>,
    start: u64,
    end: u64,
) -> Option<u64> {
    if records.is_empty() {
        return None;
    }
    let lo = records.partition_point(|r| r.time < start);
    if lo < records.len() && records[lo].time <= end {
        let window_first = records[lo].time;
        if pin == Some(window_first) {
            records.front().map(|r| r.time)
        } else {
            Some(window_first)
        }
    } else {
        records.front().map(|r| r.time)
    }
}

fn pan_end_for_timestamp(
    end: Option<u64>,
    duration: u64,
    first: u64,
    last: u64,
    target: u64,
) -> Option<u64> {
    let cur_end = end.unwrap_or(last).min(last);
    let start = cur_end.saturating_sub(duration);
    let min_end = first.saturating_add(duration).min(last);
    if target < start {
        let next = target.saturating_add(duration).max(min_end).min(last);
        (next < last).then_some(next)
    } else if target > cur_end {
        let next = target.max(min_end).min(last);
        (next < last).then_some(next)
    } else {
        end
    }
}

fn zoom_step(duration_idx: usize, zoom_in: bool) -> usize {
    if zoom_in {
        duration_idx.saturating_sub(1)
    } else {
        (duration_idx + 1).min(DURATIONS.len() - 1)
    }
}

fn zoom_end_preserving_focus(
    old_end: Option<u64>,
    old_duration: u64,
    new_duration: u64,
    pin: Option<u64>,
    bounds: Option<(u64, u64)>,
) -> Option<u64> {
    let Some((first, last)) = bounds else {
        return old_end;
    };
    let min_end = first.saturating_add(new_duration).min(last);
    match old_end {
        None => {
            if let Some(p) = pin
                && p < last.saturating_sub(new_duration)
            {
                let clamped = p.saturating_add(new_duration / 2).max(min_end).min(last);
                (clamped < last).then_some(clamped)
            } else {
                None
            }
        }
        Some(prev_end) => {
            let focus = pin.unwrap_or_else(|| prev_end.min(last).saturating_sub(old_duration / 2));
            let clamped = focus
                .saturating_add(new_duration / 2)
                .max(min_end)
                .min(last);
            (clamped < last).then_some(clamped)
        }
    }
}

fn pan_end_by_step(
    end: Option<u64>,
    duration: u64,
    first: u64,
    last: u64,
    pan_earlier: bool,
) -> u64 {
    let step = ((duration as f64 * 0.15).round() as u64).max(1);
    let cur_end = end.unwrap_or(last).min(last);
    let min_end = first.saturating_add(duration).min(last);
    if pan_earlier {
        cur_end.saturating_sub(step).clamp(min_end, last)
    } else {
        cur_end.saturating_add(step).clamp(min_end, last)
    }
}

fn split_share_at(share: f32, delta: f32, usable: f32) -> f32 {
    let usable = usable.max(1.);
    let min = (150. / usable).clamp(0.2, 0.45);
    let max = (1. - 100. / usable).clamp(0.55, 0.85);
    (share + delta / usable).clamp(min, max)
}

#[cfg(test)]
mod split_tests {
    use super::*;

    #[test]
    fn dragging_resizes_in_both_directions_and_keeps_panes_visible() {
        assert!(split_share_at(0.62, -50., 500.) < 0.62);
        assert!(split_share_at(0.62, 50., 500.) > 0.62);
        assert_eq!(split_share_at(0.62, -1000., 500.), 0.3);
        assert_eq!(split_share_at(0.62, 1000., 500.), 0.8);
        assert!(split_share_at(0.62, 20., 0.).is_finite());
    }
}

fn time_label(time: u64, long: bool) -> String {
    h::local_time(time, if long { c"%m-%d %H:%M:%S" } else { c"%H:%M:%S" })
}

fn group_color(group: Group, p: super::theme::Palette) -> u32 {
    match group {
        Group::Cpu => p.colors[0],
        Group::Memory => p.colors[1],
        Group::Disk => p.colors[2],
        Group::Network => p.colors[3],
        Group::Gpu => p.colors[4],
        Group::Battery => p.green,
        Group::System => p.muted,
    }
}

fn metric_color(metric: &Metric, p: super::theme::Palette) -> u32 {
    match metric.kind {
        Kind::Temperature => p.amber,
        Kind::Power => p.green_text,
        _ => group_color(metric.group, p),
    }
}

#[derive(Clone, Debug)]
struct BadgeLabels {
    root: String,
    suspended: String,
    zombie: String,
    flatpak: String,
    snap: String,
    container: String,
    wine: String,
    service: String,
    kernel: String,
}

impl BadgeLabels {
    fn from_l10n(processes_l10n: &serde_json::Value) -> Self {
        let badges = &processes_l10n["badges"];
        let get = |key: &str, fallback: &str| -> String {
            badges[key].as_str().unwrap_or(fallback).to_owned()
        };
        Self {
            root: get("root", "Root"),
            suspended: get("suspended", "Suspended"),
            zombie: get("zombie", "Zombie"),
            flatpak: get("flatpak", "Flatpak"),
            snap: get("snap", "Snap"),
            container: get("container", "Container"),
            wine: get("wine", "Wine"),
            service: get("service", "Service"),
            kernel: get("kernel", "Kernel"),
        }
    }
}

fn resolve_process_badges(
    proc: &Process,
    live_badges: &std::collections::HashMap<(u32, u64), crate::sample::ProcessBadges>,
) -> crate::sample::ProcessBadges {
    if proc.badges != 0 {
        crate::sample::ProcessBadges::from_bits(proc.badges)
    } else {
        live_badges
            .get(&proc.identity())
            .copied()
            .unwrap_or_default()
    }
}

fn process_badge_pills(
    badges: crate::sample::ProcessBadges,
    settings: crate::settings::NameBadgesSettings,
    labels: &BadgeLabels,
    p: super::theme::Palette,
) -> Vec<(String, u32, u32)> {
    use crate::sample::ProcessBadges;
    let mut pills = Vec::new();
    if settings.elevated && badges.has(ProcessBadges::ELEVATED) {
        pills.push((labels.root.clone(), p.badge_root_bg, p.badge_root_fg));
    }
    if settings.suspended {
        if badges.has(ProcessBadges::ZOMBIE) {
            pills.push((labels.zombie.clone(), p.badge_warn_bg, p.badge_warn_fg));
        } else if badges.has(ProcessBadges::SUSPENDED) {
            pills.push((labels.suspended.clone(), p.badge_warn_bg, p.badge_warn_fg));
        }
    }
    if settings.sandbox {
        if badges.has(ProcessBadges::FLATPAK) {
            pills.push((labels.flatpak.clone(), p.badge_info_bg, p.badge_info_fg));
        } else if badges.has(ProcessBadges::SNAP) {
            pills.push((labels.snap.clone(), p.badge_info_bg, p.badge_info_fg));
        } else if badges.has(ProcessBadges::CONTAINER) {
            pills.push((labels.container.clone(), p.badge_info_bg, p.badge_info_fg));
        } else if badges.has(ProcessBadges::WINE) {
            pills.push((labels.wine.clone(), p.badge_info_bg, p.badge_info_fg));
        }
    }
    if settings.service {
        if badges.has(ProcessBadges::KERNEL) {
            pills.push((
                labels.kernel.clone(),
                p.badge_neutral_bg,
                p.badge_neutral_fg,
            ));
        } else if badges.has(ProcessBadges::SERVICE) {
            pills.push((
                labels.service.clone(),
                p.badge_neutral_bg,
                p.badge_neutral_fg,
            ));
        }
    }
    pills
}

fn chip(text: String, active: bool) -> gpui::Stateful<gpui::Div> {
    let p = super::theme::palette();
    horizontal()
        .id(gpui::ElementId::from(gpui::SharedString::from(
            text.clone(),
        )))
        .gap(super::theme::spx(4.))
        .px(super::theme::spx(8.))
        .py(super::theme::spx(4.))
        .rounded_md()
        .border_1()
        .border_color(rgb(if active { p.blue } else { p.edge }))
        .when(active, |d| d.bg(rgba(p.blue_soft_rgba)))
        .when(!active, |d| d.bg(rgb(p.surface_pill)))
        .text_size(super::theme::fpx(12.))
        .text_color(rgb(if active { p.blue } else { p.ink }))
        .cursor_pointer()
        .hover(move |d| {
            d.bg(rgb(if active {
                p.row_selected
            } else {
                p.surface_hover
            }))
        })
        .child(text)
}

fn dot(color: u32) -> gpui::Div {
    div()
        .size(super::theme::spx(9.))
        .rounded(super::theme::spx(2.))
        .bg(rgb(color))
        .flex_shrink_0()
}

fn series_chart(
    points: Vec<(u64, Option<f64>)>,
    right: Vec<(u64, Option<f64>)>,
    axis: Axis,
    right_axis: Axis,
    start: u64,
    end: u64,
    color: u32,
    right_color: u32,
    bounds: Rc<Cell<Bounds<Pixels>>>,
) -> impl IntoElement {
    canvas(
        move |b, _, _| bounds.set(b),
        move |b, _, window, _| {
            let at = |x: f32, y: f32| {
                point(
                    b.origin.x + b.size.width * x,
                    b.origin.y + b.size.height * y,
                )
            };
            let mut grid = PathBuilder::stroke(px(1.));
            for i in 0..=4 {
                let y = i as f32 / 4.;
                grid.move_to(at(0., y));
                grid.line_to(at(1., y));
            }
            for i in 0..=6 {
                let x = i as f32 / 6.;
                grid.move_to(at(x, 0.));
                grid.line_to(at(x, 1.));
            }
            if let Ok(path) = grid.build() {
                window.paint_path(path, rgb(super::theme::palette().edge));
            }
            for (data, scale, color, fill_area) in [
                (&points, axis, color, true),
                (&right, right_axis, right_color, false),
            ] {
                let mut line = PathBuilder::stroke(px(1.5));
                let mut fill = PathBuilder::fill();
                let mut last: Option<(u64, f32)> = None;
                let close = |fill: &mut PathBuilder, x| {
                    fill.line_to(at(x, 1.));
                    fill.close();
                };
                for &(t, value) in data {
                    let x =
                        t.saturating_sub(start) as f32 / end.saturating_sub(start).max(1) as f32;
                    let Some(v) = value else {
                        if let Some((_, x)) = last.take() {
                            if fill_area {
                                close(&mut fill, x);
                            }
                        }
                        continue;
                    };
                    let y = 1. - scale.fraction(v);
                    if last.is_some_and(|(prev, _)| t.saturating_sub(prev) > 90_000) {
                        if let Some((_, x)) = last.take() {
                            if fill_area {
                                close(&mut fill, x);
                            }
                        }
                    }
                    if last.is_none() {
                        line.move_to(at(x, y));
                        if fill_area {
                            fill.move_to(at(x, 1.));
                        }
                    } else {
                        line.line_to(at(x, y));
                    }
                    if fill_area {
                        fill.line_to(at(x, y));
                    }
                    last = Some((t, x));
                }
                if let Some((_, x)) = last {
                    if fill_area {
                        close(&mut fill, x);
                    }
                }
                if fill_area && let Ok(path) = fill.build() {
                    let alpha = if super::theme::is_dark() { 0x22 } else { 0x12 };
                    window.paint_path(path, rgba(color << 8 | alpha));
                }
                if let Ok(path) = line.build() {
                    window.paint_path(path, rgb(color));
                }
            }
        },
    )
    .size_full()
}

fn nearest_time_entry<T>(entries: &[(u64, T)], time: u64, max_diff: u64) -> Option<&(u64, T)> {
    let i = entries.partition_point(|(t, _)| *t < time);
    match (
        i.checked_sub(1).and_then(|n| entries.get(n)),
        entries.get(i),
    ) {
        (Some(a), Some(b)) => Some(if time - a.0 <= b.0 - time { a } else { b }),
        (a, b) => a.or(b),
    }
    .filter(|(t, _)| t.abs_diff(time) <= max_diff)
}

fn matching_disk_process_series(
    disk_result_key: Option<&DiskQueryKey>,
    disk_process_series: &[(u64, Option<f64>)],
    observed: Option<(u32, u64)>,
    observed_metric: h::ProcessMetric,
    start: u64,
    end: u64,
) -> Option<Vec<(u64, Option<f64>)>> {
    if disk_process_series.is_empty() || observed.is_none() {
        return None;
    }
    let res = disk_result_key?;
    if res.observed_process != observed
        || res.observed_metric != observed_metric
        || res.end < start
        || res.start > end
    {
        return None;
    }
    let filtered: Vec<_> = disk_process_series
        .iter()
        .copied()
        .filter(|(t, _)| *t >= start && *t <= end)
        .collect();
    (!filtered.is_empty()).then_some(filtered)
}

fn prefer_memory_candidate(time: u64, mem_time: Option<u64>, disk_time: Option<u64>) -> bool {
    match (mem_time, disk_time) {
        (Some(mt), Some(dt)) => mt.abs_diff(time) <= dt.abs_diff(time),
        (Some(_), None) => true,
        (None, _) => false,
    }
}

impl Monitor {
    fn history_series(&self, metric: &Metric, start: u64, end: u64) -> Vec<(u64, Option<f64>)> {
        let ui = &self.history_ui;
        if ui.process_mode {
            let observed = ui.process.as_ref().map(|(id, _)| *id);
            let observed_metric = ui.process_kind.process_metric();
            if let Some(series) = matching_disk_process_series(
                ui.disk_result_key.as_ref(),
                &ui.disk_process_series,
                observed,
                observed_metric,
                start,
                end,
            ) {
                return series;
            }
        }
        self.history_store
            .records
            .iter()
            .filter(|r| {
                r.time >= start && r.time <= end && (!ui.process_mode || !r.processes.is_empty())
            })
            .map(|r| {
                let value = if ui.process_mode {
                    let id = ui.process.as_ref().map(|(id, _)| *id);
                    r.processes
                        .iter()
                        .find(|p| Some(p.identity()) == id)
                        .and_then(|p| ui.process_kind.value(p))
                } else {
                    r.value(metric)
                };
                (r.time, value)
            })
            .collect()
    }

    fn history_track(
        &self,
        index: usize,
        start: u64,
        end: u64,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let ui = &self.history_ui;
        let process_track = Track::default();
        let track = if ui.process_mode {
            &process_track
        } else {
            &ui.tracks[index]
        };
        let data = self.history_series(&track.main, start, end);
        let right = track
            .right
            .as_ref()
            .map_or_else(Vec::new, |m| self.history_series(m, start, end));
        let unit = if ui.process_mode {
            match ui.process_kind {
                Column::Cpu | Column::Gpu => Unit::Percent,
                Column::Memory => Unit::Bytes,
                Column::Read | Column::Write | Column::Io => Unit::BytesPerSecond,
                _ => Unit::Count,
            }
        } else {
            track.main.unit()
        };
        let p = super::theme::palette();
        let axis = Axis::for_values(unit, data.iter().filter_map(|(_, v)| *v));
        let right_unit = track.right.as_ref().map_or(Unit::Percent, Metric::unit);
        let right_axis = Axis::for_values(right_unit, right.iter().filter_map(|(_, v)| *v));
        let color = if ui.process_mode {
            p.colors[0]
        } else {
            metric_color(&track.main, p)
        };
        let right_color = track
            .right
            .as_ref()
            .map_or(p.colors[1], |m| metric_color(m, p));
        let selected = ui.pin.or(ui.hover);
        let read = selected
            .and_then(|t| h::nearest(&self.history_store.records, t))
            .filter(|r| r.time >= start && r.time <= end);
        let latest = self.history_store.records.back();
        let current = if selected.is_some() { read } else { latest };
        let value = current.and_then(|r| {
            if ui.process_mode {
                nearest_time_entry(&data, r.time, 90 * h::SECOND).and_then(|(_, v)| *v)
            } else {
                data.iter()
                    .find(|(t, _)| *t == r.time)
                    .and_then(|(_, v)| *v)
            }
        });
        let title = if ui.process_mode {
            ui.ui(ui.process_kind.label())
        } else {
            ui.metric_label(&track.main)
        };
        let mut head =
            horizontal()
                .gap(super::theme::spx(8.))
                .h(super::theme::row_height(32.))
                .child(chip(title, false).child("⌄").on_click(cx.listener(
                    move |this, _, w, cx| {
                        this.focus.focus(w, cx);
                        this.history_ui.open(Menu::Main(index));
                        cx.notify();
                    },
                )))
                .child(
                    div()
                        .text_size(super::theme::fpx(13.))
                        .text_color(rgb(color))
                        .font_family(super::theme::mono_font())
                        .child(value.map_or_else(|| "—".into(), |v| unit.format(v))),
                );
        if !ui.process_mode && !track.main.device.is_empty() {
            head = head.child(
                div()
                    .text_size(super::theme::fpx(12.5))
                    .text_color(rgb(p.muted))
                    .truncate()
                    .child(track.main.device.to_string()),
            );
        }
        if ui.process_mode
            && let Some((id, name)) = &ui.process
        {
            head = head.child(
                horizontal()
                    .min_w_0()
                    .gap(super::theme::spx(4.))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(super::theme::fpx(12.5))
                            .text_color(rgb(p.ink))
                            .child(name.clone()),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(super::theme::fpx(12.))
                            .text_color(rgb(p.muted))
                            .font_family(super::theme::mono_font())
                            .child(format!("· {}", id.0)),
                    ),
            );
        }
        if let Some(m) = &track.right {
            let v = current
                .and_then(|r| r.value(m))
                .map_or_else(|| "—".into(), |v| m.unit().format(v));
            head = head.child(
                horizontal()
                    .id(("right-track", index))
                    .gap(super::theme::spx(4.))
                    .px(super::theme::spx(8.))
                    .py(super::theme::spx(4.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgba(right_color << 8 | 0x66))
                    .bg(rgb(p.surface_pill))
                    .text_size(super::theme::fpx(12.))
                    .text_color(rgb(p.ink))
                    .cursor_pointer()
                    .child(dot(right_color))
                    .child(ui.metric_label(m))
                    .child(div().font_family(super::theme::mono_font()).child(v))
                    .child(div().text_color(rgb(p.muted)).child(ui.ui("right")))
                    .child(
                        div()
                            .id(("remove-right", index))
                            .px(super::theme::spx(4.))
                            .text_color(rgb(p.muted))
                            .child("×")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.history_ui.tracks[index].right = None;
                                cx.stop_propagation();
                                cx.notify();
                            })),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.focus.focus(w, cx);
                        this.history_ui.open(Menu::Right(index));
                        cx.notify();
                    })),
            );
        } else if !ui.process_mode {
            head = head.child(chip("+".into(), false).on_click(cx.listener(
                move |this, _, w, cx| {
                    this.focus.focus(w, cx);
                    this.history_ui.open(Menu::Right(index));
                    cx.notify();
                },
            )));
        }
        if index > 0 {
            head = head.child(chip("×".into(), false).on_click(cx.listener(
                move |this, _, _, cx| {
                    if index < this.history_ui.tracks.len() {
                        this.history_ui.tracks.remove(index);
                    }
                    this.history_ui.close_menu();
                    cx.notify();
                },
            )));
        }
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let hover_bounds = bounds.clone();
        let click_bounds = bounds.clone();
        let pick_time = move |x: Pixels, b: Bounds<Pixels>| {
            let fraction = ((x - b.origin.x) / b.size.width).clamp(0., 1.);
            start + ((end - start) as f64 * f64::from(fraction)) as u64
        };
        let mut graph = div()
            .id(("history-graph", index))
            .h_full()
            .relative()
            .flex_1()
            .min_h_0()
            .on_mouse_move(cx.listener(move |this, e: &gpui::MouseMoveEvent, _, cx| {
                let b = hover_bounds.get();
                if b.size.width <= px(0.)
                    || this.history_ui.pin.is_some()
                    || this.history_ui.menu.is_some()
                {
                    return;
                }
                let t = pick_time(e.position.x, b);
                let t = h::nearest(&this.history_store.records, t).map(|r| r.time);
                if this.history_ui.hover != t {
                    this.history_ui.hover = t;
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over && this.history_ui.hover.take().is_some() {
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                    if e.click_count >= 2 {
                        this.history_ui.show_full_range(true);
                        cx.notify();
                        return;
                    }
                    let b = click_bounds.get();
                    if b.size.width <= px(0.) {
                        return;
                    }
                    this.history_ui.pin =
                        h::nearest(&this.history_store.records, pick_time(e.position.x, b))
                            .map(|r| r.time);
                    this.history_ui.hover = None;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.history_ui.show_latest();
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(|this, e: &gpui::ScrollEvent, _, cx| {
                if this.history_ui.menu.is_some() {
                    return;
                }
                let delta = e.delta.pixel_delta(px(20.));
                let bounds = record_time_bounds(&this.history_store.records);
                if e.modifiers.shift {
                    let dx = f32::from(delta.x);
                    let dy = f32::from(delta.y);
                    let d = if dx.abs() > 0.01 { dx } else { dy };
                    if d.abs() <= 0.01 {
                        return;
                    }
                    if let Some((first, last)) = bounds {
                        this.history_ui.pan_by_wheel(first, last, d);
                        cx.notify();
                    }
                    cx.stop_propagation();
                    return;
                }
                if delta.y == px(0.) {
                    return;
                }
                this.history_ui.zoom(delta.y > px(0.), bounds);
                cx.stop_propagation();
                cx.notify();
            }))
            .child(series_chart(
                data,
                right,
                axis,
                right_axis,
                start,
                end,
                color,
                right_color,
                bounds,
            ));
        if ui.process_mode && ui.process.is_none() {
            graph = graph.child(
                div()
                    .absolute()
                    .top(relative(0.45))
                    .left(relative(0.28))
                    .text_size(super::theme::fpx(13.))
                    .text_color(rgb(p.muted))
                    .child(ui.ui("select_process")),
            );
        } else if self.history_store.records.is_empty() {
            graph = graph.child(
                div()
                    .absolute()
                    .top(relative(0.45))
                    .left(relative(0.28))
                    .text_size(super::theme::fpx(13.))
                    .text_color(rgb(p.muted))
                    .child(ui.ui("no_data")),
            );
        }
        if let Some(r) = read {
            let x = r.time.saturating_sub(start) as f32 / end.saturating_sub(start).max(1) as f32;
            let mut tip = column().gap(super::theme::spx(4.)).child(
                div()
                    .text_size(super::theme::fpx(12.))
                    .text_color(rgb(p.ink))
                    .font_family(super::theme::mono_font())
                    .child(time_label(r.time, true)),
            );
            let v = if ui.process_mode {
                let observed = ui.process.as_ref().map(|(id, _)| *id);
                let observed_metric = ui.process_kind.process_metric();
                let mem_candidate = h::process_record(&self.history_store.records, r.time);
                let disk_valid = observed.is_some()
                    && ui.disk_result_key.as_ref().is_some_and(|res| {
                        res.observed_process == observed && res.observed_metric == observed_metric
                    });
                let disk_candidate = disk_valid
                    .then(|| nearest_time_entry(&ui.disk_process_series, r.time, 90 * h::SECOND))
                    .flatten();
                if prefer_memory_candidate(
                    r.time,
                    mem_candidate.map(|pr| pr.time),
                    disk_candidate.map(|(t, _)| *t),
                ) {
                    mem_candidate.and_then(|pr| {
                        pr.processes
                            .iter()
                            .find(|p| Some(p.identity()) == observed)
                            .and_then(|p| ui.process_kind.value(p))
                    })
                } else {
                    disk_candidate.and_then(|(_, val)| *val)
                }
            } else {
                r.value(&track.main)
            };
            tip = tip.child(
                horizontal()
                    .gap(super::theme::spx(6.))
                    .text_size(super::theme::fpx(12.))
                    .text_color(rgb(p.ink))
                    .child(dot(color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(if ui.process_mode {
                                ui.ui(ui.process_kind.label())
                            } else {
                                ui.metric_label(&track.main)
                            }),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_family(super::theme::mono_font())
                            .child(v.map_or_else(|| "—".into(), |v| unit.format(v))),
                    ),
            );
            if let Some(m) = &track.right {
                tip = tip.child(
                    horizontal()
                        .gap(super::theme::spx(6.))
                        .text_size(super::theme::fpx(12.))
                        .text_color(rgb(p.ink))
                        .child(dot(right_color))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(ui.metric_label(m)),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .font_family(super::theme::mono_font())
                                .child(
                                    r.value(m)
                                        .map_or_else(|| "—".into(), |v| m.unit().format(v)),
                                ),
                        ),
                );
            }
            let gpu = track.main.group == Group::Gpu;
            if !ui.process_mode {
                let mem_candidate = h::process_record(&self.history_store.records, r.time);
                let disk_valid = ui.disk_result_key.as_ref().is_some_and(|res| {
                    if gpu {
                        res.need_top_gpu
                    } else {
                        res.need_top_cpu
                    }
                });
                let disk_top = if gpu {
                    &ui.disk_top_gpu_by_time
                } else {
                    &ui.disk_top_cpu_by_time
                };
                let disk_candidate = disk_valid
                    .then(|| nearest_time_entry(disk_top, r.time, 90 * h::SECOND))
                    .flatten();
                if prefer_memory_candidate(
                    r.time,
                    mem_candidate.map(|pr| pr.time),
                    disk_candidate.map(|(t, _)| *t),
                ) {
                    if let Some(pr) = mem_candidate {
                        let mut top: Vec<_> = pr
                            .processes
                            .iter()
                            .filter(|p| {
                                if gpu {
                                    p.gpu.is_some()
                                } else {
                                    p.cpu.is_some()
                                }
                            })
                            .collect();
                        top.sort_by(|a, b| {
                            (if gpu { b.gpu } else { b.cpu })
                                .unwrap_or_default()
                                .total_cmp(&(if gpu { a.gpu } else { a.cpu }).unwrap_or_default())
                        });
                        for proc in top.into_iter().take(3) {
                            let val_str = if gpu {
                                Column::Gpu.format(proc.gpu.map(f64::from))
                            } else {
                                Column::Cpu.format(proc.cpu.map(f64::from))
                            };
                            tip = tip.child(
                                horizontal()
                                    .justify_between()
                                    .gap(super::theme::spx(8.))
                                    .text_size(super::theme::fpx(11.5))
                                    .text_color(rgb(p.muted))
                                    .child(div().min_w_0().truncate().child(proc.name.to_string()))
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .font_family(super::theme::mono_font())
                                            .child(val_str),
                                    ),
                            );
                        }
                    }
                } else if let Some((_, top)) = disk_candidate {
                    for (name, val) in top {
                        let val_str = if gpu {
                            Column::Gpu.format(Some(*val))
                        } else {
                            Column::Cpu.format(Some(*val))
                        };
                        tip = tip.child(
                            horizontal()
                                .justify_between()
                                .gap(super::theme::spx(8.))
                                .text_size(super::theme::fpx(11.5))
                                .text_color(rgb(p.muted))
                                .child(div().min_w_0().truncate().child(name.to_string()))
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .font_family(super::theme::mono_font())
                                        .child(val_str),
                                ),
                        );
                    }
                }
            }
            tip = tip.child(
                div()
                    .text_size(super::theme::fpx(10.))
                    .text_color(rgb(p.subtle))
                    .child(ui.ui("hint")),
            );
            graph = graph
                .child(
                    div()
                        .absolute()
                        .left(relative(x))
                        .top_0()
                        .bottom_0()
                        .w(px(1.))
                        .bg(rgb(p.muted)),
                )
                .child(
                    tip.absolute()
                        .left(relative(x))
                        .ml(super::theme::spx(if x > 0.62 { -220. } else { 8. }))
                        .top(super::theme::spx(12.))
                        .w(super::theme::spx(212.))
                        .p(super::theme::spx(8.))
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(p.edge_strong))
                        .bg(rgb(p.menu_bg))
                        .text_color(rgb(p.ink))
                        .shadow_md(),
                );
        }
        let axis_labels = |scale: Axis, u: Unit, c: u32| {
            column()
                .h_full()
                .justify_between()
                .text_size(super::theme::fpx(10.))
                .font_family(super::theme::mono_font())
                .text_color(rgb(c))
                .children((0..=4).map(move |i| {
                    let v = scale.max - (scale.max - scale.min) * i as f64 / 4.;
                    div().child(u.format(v))
                }))
        };
        let mut axes = horizontal()
            .flex_1()
            .min_h_0()
            .gap(super::theme::spx(4.))
            .child(
                div()
                    .w(super::theme::spx(66.))
                    .h_full()
                    .flex_shrink_0()
                    .text_right()
                    .child(axis_labels(axis, unit, p.muted)),
            )
            .child(graph);
        if track.right.is_some() {
            axes = axes.child(
                div()
                    .w(super::theme::spx(65.))
                    .h_full()
                    .flex_shrink_0()
                    .child(axis_labels(right_axis, right_unit, right_color)),
            );
        }
        let ticks = horizontal()
            .justify_between()
            .ml(super::theme::spx(70.))
            .mr(super::theme::spx(if track.right.is_some() {
                65.
            } else {
                0.
            }))
            .text_size(super::theme::fpx(10.))
            .font_family(super::theme::mono_font())
            .text_color(rgb(p.muted))
            .children(
                (0..=4).map(|i| div().child(time_label(start + (end - start) * i / 4, false))),
            );
        column()
            .flex_1()
            .min_h(super::theme::spx(110.))
            .gap(super::theme::spx(4.))
            .child(head)
            .child(axes)
            .child(ticks)
    }

    fn history_summary(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let p = super::theme::palette();
        let latest = self.history_store.records.back();
        let mut bar = horizontal()
            .h(super::theme::row_height(38.))
            .gap(super::theme::spx(8.))
            .flex_shrink_0();
        for group in [
            Group::Cpu,
            Group::Memory,
            Group::Disk,
            Group::Network,
            Group::Gpu,
            Group::Battery,
        ] {
            let kind = match group {
                Group::Cpu | Group::Gpu => Kind::Usage,
                Group::Memory => Kind::Used,
                Group::Battery => Kind::Charge,
                _ => Kind::Traffic,
            };
            let metric = Metric::new(group, kind, "");
            let value = latest.and_then(|r| r.value(&metric)).or_else(|| {
                self.history_store
                    .catalog
                    .iter()
                    .filter(|m| m.group == group && m.kind == kind)
                    .find_map(|m| latest.and_then(|r| r.value(m)))
            });
            if group == Group::Battery && value.is_none() {
                continue;
            }
            let active =
                !self.history_ui.process_mode && self.history_ui.tracks[0].main.group == group;
            let text = format!(
                "{}  {}",
                self.history_ui.ui(group.label()),
                value.map_or_else(|| "—".into(), |v| metric.unit().format(v))
            );
            let mut target = metric;
            if !self.history_store.catalog.contains(&target)
                && let Some(m) = self
                    .history_store
                    .catalog
                    .iter()
                    .find(|m| m.group == group && m.kind == kind)
            {
                target = m.clone();
            }
            bar = bar.child(
                chip(text, active)
                    .child(dot(group_color(group, p)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.history_ui.process_mode = false;
                        this.history_ui.tracks[0].main = target.clone();
                        this.history_ui.close_menu();
                        cx.notify();
                    })),
            );
        }
        bar = bar.child(div().flex_1());
        let ui = &self.history_ui;
        for (mode, key) in [(false, "system"), (true, "process")] {
            bar = bar.child(
                chip(ui.ui(key), ui.process_mode == mode).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.history_ui.process_mode = mode;
                        this.history_ui.close_menu();
                        this.history_ui.hover = None;
                        cx.notify();
                    },
                )),
            );
        }
        if !ui.process_mode {
            bar = bar.child(
                chip(format!("{} ⌄", ui.ui("more")), false).on_click(cx.listener(
                    |this, _, w, cx| {
                        this.focus.focus(w, cx);
                        this.history_ui.open(Menu::Main(0));
                        cx.notify();
                    },
                )),
            );
        }
        if !ui.process_mode && ui.tracks.len() < 3 {
            bar = bar.child(
                chip(format!("+ {}", ui.ui("add")), false).on_click(cx.listener(
                    |this, _, w, cx| {
                        this.focus.focus(w, cx);
                        this.history_ui.open(Menu::Add);
                        cx.notify();
                    },
                )),
            );
        }
        bar
    }

    fn history_timeline(&self, start: u64, end: u64, cx: &mut Context<Self>) -> gpui::Div {
        let p = super::theme::palette();
        let ui = &self.history_ui;
        let first = self
            .history_store
            .records
            .front()
            .map_or(start, |r| r.time)
            .min(start);
        let last = self
            .history_store
            .records
            .back()
            .map_or(end, |r| r.time)
            .max(end)
            .max(first + 1);
        let metric = &ui.tracks[0].main;
        let data: Vec<_> = self
            .history_store
            .records
            .iter()
            .map(|r| (r.time, r.value(metric)))
            .collect();
        let axis = Axis::for_values(metric.unit(), data.iter().filter_map(|(_, v)| *v));
        let color = metric_color(metric, p);
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let move_bounds = bounds.clone();
        let down_bounds = bounds.clone();
        let seek = move |x: Pixels, b: Bounds<Pixels>| {
            let f = ((x - b.origin.x) / b.size.width).clamp(0., 1.);
            first + ((last - first) as f64 * f64::from(f)) as u64
        };
        let x = start.saturating_sub(first) as f32 / (last - first) as f32;
        let w = end.saturating_sub(start) as f32 / (last - first) as f32;
        let slider = div()
            .id("history-timeline")
            .relative()
            .flex_1()
            .h(super::theme::spx(30.))
            .rounded_sm()
            .overflow_hidden()
            .border_1()
            .border_color(rgb(p.edge))
            .bg(rgb(p.input_bg))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                    let b = down_bounds.get();
                    if b.size.width <= px(0.) {
                        return;
                    }
                    this.history_ui.dragging = true;
                    this.history_ui.seek(seek(e.position.x, b), first, last);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |this, e: &gpui::MouseMoveEvent, _, cx| {
                let b = move_bounds.get();
                if this.history_ui.dragging && b.size.width > px(0.) {
                    if e.pressed_button != Some(MouseButton::Left) {
                        this.history_ui.dragging = false;
                        return;
                    }
                    this.history_ui.seek(seek(e.position.x, b), first, last);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.history_ui.dragging = false;
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.history_ui.dragging = false;
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    move |b, _, _| bounds.set(b),
                    move |b, _, window, _| {
                        let at = |x: f32, y: f32| {
                            point(
                                b.origin.x + b.size.width * x,
                                b.origin.y + b.size.height * y,
                            )
                        };
                        let mut line = PathBuilder::stroke(px(1.2));
                        let mut connected = false;
                        // Limit drawing work to the horizontal resolution of the preview.
                        let stride =
                            (data.len() / (f32::from(b.size.width).max(1.) as usize)).max(1);
                        for &(t, v) in data.iter().step_by(stride) {
                            if let Some(v) = v {
                                let p = at(
                                    (t - first) as f32 / (last - first) as f32,
                                    1. - axis.fraction(v),
                                );
                                if connected {
                                    line.line_to(p);
                                } else {
                                    line.move_to(p);
                                    connected = true;
                                }
                            } else {
                                connected = false;
                            }
                        }
                        if let Ok(path) = line.build() {
                            window.paint_path(path, rgb(color));
                        }
                    },
                )
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(x.clamp(0., 1.)))
                    .w(relative(w.clamp(0., 1. - x.clamp(0., 1.))))
                    .border_2()
                    .border_color(rgb(p.blue))
                    .rounded_sm(),
            );
        horizontal()
            .h(super::theme::row_height(38.))
            .gap(super::theme::spx(8.))
            .flex_shrink_0()
            .child(
                chip(format!("{} ⌄", ui.duration_label(ui.duration)), false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.history_ui.open(Menu::Duration);
                        cx.notify();
                    },
                )),
            )
            .child(
                div()
                    .text_size(super::theme::fpx(10.))
                    .font_family(super::theme::mono_font())
                    .text_color(rgb(p.muted))
                    .child(time_label(start.max(first), true)),
            )
            .child(slider)
            .child(
                chip(ui.ui("now"), false).on_click(cx.listener(|this, _, _, cx| {
                    this.history_ui.show_latest();
                    cx.notify();
                })),
            )
    }

    fn update_history_processes(&mut self, start: u64, end: u64, cx: &mut Context<Self>) {
        let instant = self.history_ui.pin.unwrap_or(end);
        let need_trends = self.history_ui.columns.contains(&Column::Trend);
        let gpu_trend = self
            .history_ui
            .tracks
            .first()
            .is_some_and(|t| t.main.group == Group::Gpu);
        let observed_process = if self.history_ui.process_mode {
            self.history_ui.process.as_ref().map(|(id, _)| *id)
        } else {
            None
        };
        let observed_metric = self.history_ui.process_kind.process_metric();
        let need_top_cpu = !self.history_ui.process_mode
            && self
                .history_ui
                .tracks
                .iter()
                .any(|t| t.main.group != Group::Gpu);
        let need_top_gpu = !self.history_ui.process_mode
            && self
                .history_ui
                .tracks
                .iter()
                .any(|t| t.main.group == Group::Gpu);
        let cutoff = self.history_store.in_memory_process_cutoff();
        let oldest = self.history_store.records.front().map(|r| r.time);
        let has_older_records = oldest.is_some_and(|t| cutoff.is_none_or(|c| t < c));
        let need_disk = self.history_store.dir().is_some()
            && has_older_records
            && cutoff.is_none_or(|c| start < c || (!self.history_ui.range && instant < c));

        if !need_disk {
            let ui = &mut self.history_ui;
            if !ui.disk_process_series.is_empty() {
                ui.disk_process_series = Vec::new();
            }
            if !ui.disk_top_cpu_by_time.is_empty() {
                ui.disk_top_cpu_by_time = Vec::new();
            }
            if !ui.disk_top_gpu_by_time.is_empty() {
                ui.disk_top_gpu_by_time = Vec::new();
            }
            ui.disk_result_key = None;
            if ui.disk_query_key.is_some() || ui.disk_in_flight {
                ui.disk_query_key = None;
                ui.disk_in_flight = false;
                ui.disk_query_seq = ui.disk_query_seq.wrapping_add(1);
            }
            let key = if ui.range {
                (start, end, true)
            } else {
                (instant, instant, false)
            };
            let trend_key = Some((start, end, gpu_trend));
            let need_cache = ui.cache_key != Some(key);
            let need_trend_update = need_trends && ui.trend_key != trend_key;
            if need_cache || need_trend_update {
                let in_mem_query = h::ProcessQuery {
                    start,
                    end,
                    instant,
                    range: ui.range,
                    need_trends,
                    gpu_trend,
                    observed_process: None,
                    observed_metric,
                    need_top_cpu: false,
                    need_top_gpu: false,
                };
                let res = self.history_store.query_processes_in_memory(&in_mem_query);
                let ui = &mut self.history_ui;
                if need_cache {
                    ui.cached = res.processes;
                    ui.cache_key = Some(key);
                }
                if need_trend_update {
                    ui.trends = res.trends;
                    ui.trend_key = trend_key;
                }
            }
            return;
        }

        let query = h::ProcessQuery {
            start,
            end,
            instant,
            range: self.history_ui.range,
            need_trends,
            gpu_trend,
            observed_process,
            observed_metric,
            need_top_cpu,
            need_top_gpu,
        };

        // Keep live instant process rows responsive from memory while disk trends refresh asynchronously.
        if !self.history_ui.range && cutoff.is_some_and(|c| instant >= c) {
            let cache_key = (instant, instant, false);
            if self.history_ui.cache_key != Some(cache_key) {
                self.history_ui.cached = h::process_record(&self.history_store.records, instant)
                    .map_or_else(Vec::new, |r| r.processes.clone());
                self.history_ui.cache_key = Some(cache_key);
            }
        }

        let key = DiskQueryKey {
            start,
            end,
            instant,
            range: query.range,
            need_trends: query.need_trends,
            gpu_trend: query.gpu_trend,
            observed_process: query.observed_process,
            observed_metric: query.observed_metric,
            need_top_cpu: query.need_top_cpu,
            need_top_gpu: query.need_top_gpu,
        };
        if self.history_ui.disk_query_key.as_ref() == Some(&key) {
            return;
        }
        let same_params = self.history_ui.disk_query_key.as_ref().is_some_and(|prev| {
            prev.range == key.range
                && prev.need_trends == key.need_trends
                && prev.gpu_trend == key.gpu_trend
                && prev.observed_process == key.observed_process
                && prev.observed_metric == key.observed_metric
                && prev.need_top_cpu == key.need_top_cpu
                && prev.need_top_gpu == key.need_top_gpu
        });
        let span = end.saturating_sub(start);
        let drift_threshold = if span <= 15 * 60 * h::SECOND {
            h::PROCESS_PERIOD
        } else if span <= 3600 * h::SECOND {
            15 * h::SECOND
        } else if key.range || self.history_ui.process_mode {
            15 * h::SECOND
        } else {
            30 * h::SECOND
        };
        let live_drift_only = self.history_ui.end.is_none()
            && same_params
            && self.history_ui.disk_query_key.as_ref().is_some_and(|prev| {
                (self.history_ui.pin.is_none() || prev.instant == key.instant)
                    && key.end >= prev.end
                    && key.end - prev.end < drift_threshold
                    && key.start >= prev.start
                    && key.start - prev.start < drift_threshold
            });
        if live_drift_only || (self.history_ui.disk_in_flight && same_params) {
            return;
        }

        if self.history_ui.disk_result_key.as_ref().is_some_and(|res| {
            !self.history_ui.process_mode
                || res.observed_process != key.observed_process
                || res.observed_metric != key.observed_metric
        }) {
            self.history_ui.disk_process_series.clear();
        }
        if !key.need_top_cpu {
            self.history_ui.disk_top_cpu_by_time.clear();
        }
        if !key.need_top_gpu {
            self.history_ui.disk_top_gpu_by_time.clear();
        }

        self.history_ui.disk_query_seq = self.history_ui.disk_query_seq.wrapping_add(1);
        let seq = self.history_ui.disk_query_seq;
        self.history_ui.disk_query_key = Some(key.clone());
        self.history_ui.disk_in_flight = true;

        let dir: Option<PathBuf> = self.history_store.dir().map(Path::to_path_buf);
        let scan_start = start.min(instant.saturating_sub(90 * h::SECOND));
        let scan_end = end.max(instant.saturating_add(90 * h::SECOND));
        let in_mem: Vec<h::Record> = self
            .history_store
            .records
            .iter()
            .filter(|r| !r.processes.is_empty() && r.time >= scan_start && r.time <= scan_end)
            .cloned()
            .collect();

        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { h::query_processes_with_disk(dir.as_deref(), &in_mem, &query) })
                .await;
            let _ = view.update(cx, |this, cx| {
                if this.page != Page::History || this.history_ui.disk_query_seq != seq {
                    return;
                }
                let latest = this
                    .history_store
                    .records
                    .back()
                    .map_or_else(h::now, |r| r.time);
                let (_, live_end) = this.history_ui.window(latest);
                let cur_instant = this.history_ui.pin.unwrap_or(live_end);
                let cutoff = this.history_store.in_memory_process_cutoff();
                let keep_live_cached =
                    !this.history_ui.range && cutoff.is_some_and(|c| cur_instant >= c);
                if !keep_live_cached {
                    this.history_ui.cached = result.processes;
                    this.history_ui.cache_key = Some(if this.history_ui.range {
                        (start, end, true)
                    } else {
                        (instant, instant, false)
                    });
                }
                this.history_ui.trends = result.trends;
                this.history_ui.disk_process_series = result.process_series;
                this.history_ui.disk_top_cpu_by_time = result.top_cpu_by_time;
                this.history_ui.disk_top_gpu_by_time = result.top_gpu_by_time;
                this.history_ui.trend_key = Some((start, end, gpu_trend));
                this.history_ui.disk_result_key = Some(key);
                this.history_ui.disk_in_flight = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn history_process_table(&mut self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let p = super::theme::palette();
        let ui = &self.history_ui;
        let mut header = horizontal()
            .h(super::theme::row_height(34.))
            .gap(super::theme::spx(8.))
            .flex_shrink_0()
            .child(
                div()
                    .text_size(super::theme::fpx(13.))
                    .text_color(rgb(p.ink))
                    .when(ui.pin.is_some(), |d| {
                        d.font_family(super::theme::mono_font())
                    })
                    .child(if let Some(time) = ui.pin {
                        time_label(time, true)
                    } else {
                        ui.ui("latest")
                    }),
            );
        for (range, key) in [(false, "instant"), (true, "range")] {
            header = header.child(chip(ui.ui(key), ui.range == range).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.history_ui.range = range;
                    this.history_ui.cache_key = None;
                    cx.notify();
                },
            )));
        }
        header = header
            .child(div().flex_1())
            .child(
                chip(ui.ui("observe"), false).on_click(cx.listener(|this, _, _, cx| {
                    if this.history_ui.process.is_some() {
                        this.history_ui.process_mode = true;
                        this.history_ui.close_menu();
                        cx.notify();
                    }
                })),
            )
            .child(
                div()
                    .id("history-process-search")
                    .relative()
                    .flex()
                    .items_center()
                    .w(super::theme::spx(155.))
                    .px(super::theme::spx(8.))
                    .py(super::theme::spx(4.))
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if ui.process_search { p.blue } else { p.edge }))
                    .bg(rgb(p.input_bg))
                    .cursor_text()
                    .text_size(super::theme::fpx(12.5))
                    .text_color(rgb(if ui.process_query.is_empty() {
                        p.placeholder
                    } else {
                        p.ink
                    }))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .flex_1()
                            .min_w_0()
                            .when(ui.process_search && ui.process_query.is_empty(), |d| {
                                d.child(Self::history_caret())
                            })
                            .when(ui.process_query.is_empty(), |d| {
                                d.child(div().min_w_0().truncate().child(ui.ui("search_process")))
                            })
                            .when(!ui.process_query.is_empty(), |d| {
                                if ui.process_search {
                                    d.child(self.input_text(&ui.process_query, true))
                                } else {
                                    d.child(
                                        div().min_w_0().truncate().child(ui.process_query.clone()),
                                    )
                                }
                            })
                            .when(ui.process_search, |d| {
                                d.child(self.text_input_surface(
                                    cx,
                                    super::text_input::Target::HistoryProcess,
                                ))
                            }),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, w, cx| {
                            this.focus.focus(w, cx);
                            this.history_ui.process_search = true;
                            cx.notify();
                        }),
                    ),
            )
            .child(
                chip(format!("▥ {}", ui.ui("columns")), false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.history_ui.open(Menu::Columns);
                        this.history_ui.process_search = false;
                        cx.notify();
                    },
                )),
            );
        let columns: Vec<_> = Column::ALL
            .into_iter()
            .filter(|c| ui.columns.contains(c))
            .collect();
        let mut headings = horizontal()
            .h(super::theme::row_height(26.))
            .px(super::theme::spx(8.))
            .text_size(super::theme::fpx(11.))
            .text_color(rgb(p.muted))
            .border_b_1()
            .border_color(rgb(p.edge))
            .child(div().flex_1().min_w_0().child(ui.ui("name")));
        for &col in &columns {
            let text = format!(
                "{}{}",
                ui.ui(col.label()),
                if ui.sort == Some(col) {
                    if ui.descending { " ↓" } else { " ↑" }
                } else {
                    ""
                }
            );
            headings = headings.child(
                div()
                    .id(("history-sort", col as usize))
                    .w(super::theme::spx(76.))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .child(text)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.history_ui.sort == Some(col) {
                            this.history_ui.descending = !this.history_ui.descending;
                        } else {
                            this.history_ui.sort = Some(col);
                            this.history_ui.descending = true;
                        }
                        cx.notify();
                    })),
            );
        }
        let query = ui.process_query.trim().to_lowercase();
        let mut rows: Vec<_> = ui
            .cached
            .iter()
            .filter(|p| {
                query.is_empty()
                    || p.name.to_lowercase().contains(&query)
                    || p.pid.to_string().contains(&query)
            })
            .cloned()
            .collect();
        let sort = ui.sort;
        let descending = ui.descending;
        rows.sort_by(|a, b| {
            let cmp = sort
                .and_then(|col| col.value(a))
                .partial_cmp(&sort.and_then(|col| col.value(b)))
                .unwrap_or(std::cmp::Ordering::Equal);
            (if descending { cmp.reverse() } else { cmp }).then(a.pid.cmp(&b.pid))
        });
        let selected = ui.process.as_ref().map(|(id, _)| *id);
        let trends = Arc::new(ui.trends.clone());
        let live_badges: std::collections::HashMap<(u32, u64), crate::sample::ProcessBadges> = self
            .sample
            .rows
            .iter()
            .map(|r| ((r.pid, r.start), r.badges))
            .collect();
        let name_badges = self.app_settings.name_badges;
        let badge_labels = Arc::new(BadgeLabels::from_l10n(&self.processes_l10n));
        let view = cx.entity().downgrade();
        let list = uniform_list("history-process-list", rows.len(), move |range, _, _| {
            range
                .map(|i| {
                    let proc = &rows[i];
                    let id = proc.identity();
                    let name = proc.name.clone();
                    let name2 = name.clone();
                    let v = view.clone();
                    let v2 = view.clone();
                    let badges = resolve_process_badges(proc, &live_badges);
                    let pills = process_badge_pills(badges, name_badges, &badge_labels, p);
                    let mut name_cell = horizontal()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .gap(super::theme::spx(5.))
                        .pr(super::theme::spx(8.))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(rgb(p.ink))
                                .child(name.to_string()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_color(rgb(p.muted))
                                .text_size(super::theme::fpx(11.5))
                                .font_family(super::theme::mono_font())
                                .child(format!("·  {}", proc.pid)),
                        );
                    for (badge_text, bg, fg) in pills {
                        name_cell = name_cell.child(
                            div()
                                .flex_shrink_0()
                                .px(super::theme::spx(5.))
                                .py(super::theme::spx(1.))
                                .rounded(super::theme::spx(4.))
                                .bg(rgb(bg))
                                .text_color(rgb(fg))
                                .text_size(super::theme::fpx(10.))
                                .child(badge_text),
                        );
                    }
                    let mut row = horizontal()
                        .id(("history-pid", proc.pid as usize))
                        .w_full()
                        .h(super::theme::row_height(28.))
                        .px(super::theme::spx(8.))
                        .text_size(super::theme::fpx(12.5))
                        .when(selected == Some(id), |d| d.bg(rgb(p.row_selected)))
                        .when(selected != Some(id), |d| {
                            d.hover(move |d| d.bg(rgb(p.row_hover)))
                        })
                        .cursor_pointer()
                        .child(name_cell);
                    for &col in &columns {
                        let cell = if col == Column::Trend {
                            div()
                                .w(super::theme::spx(66.))
                                .h(super::theme::spx(19.))
                                .child(history_chart::chart_line(
                                    trends.get(&id).cloned().unwrap_or_default(),
                                    p.colors[0],
                                    100.,
                                    false,
                                    false,
                                    true,
                                ))
                        } else {
                            div()
                                .font_family(super::theme::mono_font())
                                .text_color(rgb(p.ink))
                                .child(col.format(col.value(proc)))
                        };
                        row = row.child(
                            div()
                                .w(super::theme::spx(76.))
                                .flex_shrink_0()
                                .text_size(super::theme::fpx(11.))
                                .child(cell),
                        );
                    }
                    row.on_mouse_down(MouseButton::Left, move |e: &gpui::MouseDownEvent, _, cx| {
                        let double = e.click_count >= 2;
                        let _ = v.update(cx, |this, cx| {
                            this.history_ui.process = Some((id, name.to_string()));
                            this.history_ui.process_search = false;
                            if double {
                                this.history_ui.process_mode = true;
                            }
                            cx.notify();
                        });
                    })
                    .on_click(move |_, _, cx| {
                        let _ = v2.update(cx, |this, cx| {
                            this.history_ui.process = Some((id, name2.to_string()));
                            cx.notify();
                        });
                    })
                })
                .collect()
        })
        .w_full()
        .flex_1()
        .min_h_0();
        column()
            .id("history-process-panel")
            .flex_1()
            .min_h(super::theme::spx(100.))
            .p(super::theme::spx(8.))
            .gap(super::theme::spx(4.))
            .rounded_lg()
            .border_1()
            .border_color(rgb(p.edge))
            .bg(rgba(p.card_subtle_rgba))
            .child(header)
            .child(headings)
            .child(list)
    }

    fn select_history_metric(&mut self, menu: Menu, metric: Metric, secondary: bool) {
        let ui = &mut self.history_ui;
        match menu {
            Menu::Main(i) if secondary => ui.tracks[i].right = Some(metric),
            Menu::Main(i) => {
                if ui.tracks[i].right.as_ref() == Some(&metric) {
                    ui.tracks[i].right = None;
                }
                ui.tracks[i].main = metric;
            }
            Menu::Right(i) => {
                if ui.tracks[i].main != metric {
                    ui.tracks[i].right = Some(metric);
                }
            }
            Menu::Add => {
                if ui.tracks.len() < 3 {
                    ui.tracks.push(Track {
                        main: metric,
                        right: None,
                    });
                }
            }
            _ => {}
        }
        ui.close_menu();
    }

    fn history_popup(&self, cx: &mut Context<Self>) -> gpui::Div {
        let p = super::theme::palette();
        let ui = &self.history_ui;
        let Some(menu) = ui.menu else {
            return div();
        };
        let mut popup = column()
            .id("history-popup")
            .absolute()
            .rounded_lg()
            .border_1()
            .border_color(rgb(p.edge_strong))
            .bg(rgb(p.menu_bg))
            .text_color(rgb(p.ink))
            .shadow_lg()
            .p(super::theme::spx(8.))
            .gap(super::theme::spx(4.))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        match menu {
            Menu::Duration => {
                popup = popup
                    .left(super::theme::spx(12.))
                    .bottom(super::theme::spx(32.))
                    .w(super::theme::spx(150.));
                for i in 0..DURATIONS.len() {
                    popup = popup.child(chip(ui.duration_label(i), ui.duration == i).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.history_ui.duration = i;
                            this.history_ui.close_menu();
                            this.history_ui.hover = None;
                            this.history_ui.pin = None;
                            this.history_ui.cache_key = None;
                            cx.notify();
                        }),
                    ));
                }
            }
            Menu::Columns => {
                popup = popup
                    .right(super::theme::spx(8.))
                    .bottom(super::theme::spx(24.))
                    .w(super::theme::spx(170.));
                popup = popup.child(
                    div()
                        .px(super::theme::spx(6.))
                        .py(super::theme::spx(2.))
                        .text_size(super::theme::fpx(12.))
                        .text_color(rgb(p.muted))
                        .child(ui.ui("columns")),
                );
                for col in Column::ALL {
                    let checked = ui.columns.contains(&col);
                    popup = popup.child(
                        horizontal()
                            .id(("history-column", col as usize))
                            .min_h(super::theme::row_height(28.))
                            .px(super::theme::spx(6.))
                            .py(super::theme::spx(4.))
                            .rounded_sm()
                            .text_size(super::theme::fpx(12.5))
                            .text_color(rgb(p.ink))
                            .cursor_pointer()
                            .hover(move |d| d.bg(rgb(p.menu_hover)))
                            .child(format!(
                                "{}  {}",
                                if checked { "✓" } else { "  " },
                                ui.ui(col.label())
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let cols = &mut this.history_ui.columns;
                                if checked {
                                    cols.retain(|c| *c != col);
                                } else {
                                    cols.push(col);
                                }
                                this.history_ui.trend_key = None;
                                cx.notify();
                            })),
                    );
                }
                popup = popup.child(
                    horizontal()
                        .id("history-default-columns")
                        .min_h(super::theme::row_height(28.))
                        .px(super::theme::spx(6.))
                        .py(super::theme::spx(4.))
                        .rounded_sm()
                        .text_size(super::theme::fpx(12.5))
                        .cursor_pointer()
                        .text_color(rgb(p.blue))
                        .hover(move |d| d.bg(rgb(p.menu_hover)))
                        .child(ui.ui("defaults"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.history_ui.columns = vec![
                                Column::Trend,
                                Column::Cpu,
                                Column::Memory,
                                Column::Io,
                                Column::Gpu,
                            ];
                            this.history_ui.trend_key = None;
                            this.history_ui.close_menu();
                            cx.notify();
                        })),
                );
            }
            Menu::Main(_) | Menu::Right(_) | Menu::Add => {
                popup = popup
                    .left(super::theme::spx(8.))
                    .top(super::theme::spx(42.))
                    .w(super::theme::spx(470.));
                if ui.process_mode {
                    for col in [
                        Column::Cpu,
                        Column::Memory,
                        Column::Read,
                        Column::Write,
                        Column::Io,
                        Column::Threads,
                        Column::Handles,
                        Column::Gpu,
                    ] {
                        popup =
                            popup.child(chip(ui.ui(col.label()), ui.process_kind == col).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.history_ui.process_kind = col;
                                    this.history_ui.close_menu();
                                    cx.notify();
                                }),
                            ));
                    }
                } else {
                    popup = popup.child(
                        div()
                            .id("history-metric-search")
                            .relative()
                            .flex()
                            .items_center()
                            .px(super::theme::spx(8.))
                            .py(super::theme::spx(8.))
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(p.blue))
                            .bg(rgb(p.input_bg))
                            .text_size(super::theme::fpx(12.5))
                            .text_color(rgb(if ui.query.is_empty() {
                                p.placeholder
                            } else {
                                p.ink
                            }))
                            .cursor_text()
                            .child(
                                div()
                                    .relative()
                                    .flex()
                                    .items_center()
                                    .when(ui.search && ui.query.is_empty(), |d| {
                                        d.child(Self::history_caret())
                                    })
                                    .when(ui.query.is_empty(), |d| d.child(ui.ui("search")))
                                    .when(!ui.query.is_empty(), |d| {
                                        if ui.search {
                                            d.child(self.input_text(&ui.query, true))
                                        } else {
                                            d.child(ui.query.clone())
                                        }
                                    })
                                    .when(ui.search, |d| {
                                        d.child(self.text_input_surface(
                                            cx,
                                            super::text_input::Target::HistoryMetric,
                                        ))
                                    }),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, w, cx| {
                                    this.focus.focus(w, cx);
                                    this.history_ui.search = true;
                                    cx.notify();
                                }),
                            ),
                    );
                    let query = ui.query.trim().to_lowercase();
                    let mut catalog: Vec<_> = self
                        .history_store
                        .catalog
                        .iter()
                        .filter(|m| {
                            query.is_empty()
                                || format!(
                                    "{} {} {}",
                                    ui.group_label(m.group),
                                    ui.metric_label(m),
                                    m.device
                                )
                                .to_lowercase()
                                .contains(&query)
                        })
                        .cloned()
                        .collect();
                    catalog.sort_by(|a, b| {
                        (a.group, &a.device, a.kind).cmp(&(b.group, &b.device, b.kind))
                    });
                    let mut groups = column()
                        .w(super::theme::spx(108.))
                        .flex_shrink_0()
                        .gap(super::theme::spx(4.));
                    for group in std::iter::once(None).chain(Group::ALL.into_iter().map(Some)) {
                        let count = catalog
                            .iter()
                            .filter(|m| group.is_none_or(|g| m.group == g))
                            .count();
                        let name = group.map_or_else(|| ui.ui("all"), |g| ui.group_label(g));
                        let active = ui.group == group;
                        groups = groups.child(
                            div()
                                .id(("history-group", group.map_or(0, |g| g as usize + 1)))
                                .px(super::theme::spx(8.))
                                .py(super::theme::spx(4.))
                                .rounded_sm()
                                .text_size(super::theme::fpx(12.))
                                .text_color(rgb(if active { p.blue } else { p.ink }))
                                .cursor_pointer()
                                .when(active, |d| d.bg(rgba(p.blue_soft_rgba)))
                                .when(!active, |d| d.hover(move |d| d.bg(rgb(p.menu_hover))))
                                .child(format!("{name}   {count}"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.history_ui.group = group;
                                    cx.notify();
                                })),
                        );
                    }
                    let mut items = column()
                        .id("history-metrics")
                        .h(super::theme::spx(310.))
                        .flex_1()
                        .overflow_y_scroll()
                        .gap(super::theme::spx(4.));
                    let mut prev_device: Option<(Group, Arc<str>)> = None;
                    for (i, metric) in catalog
                        .into_iter()
                        .filter(|m| ui.group.is_none_or(|g| m.group == g))
                        .enumerate()
                    {
                        let device = (metric.group, metric.device.clone());
                        if !metric.device.is_empty() && prev_device.as_ref() != Some(&device) {
                            items = items.child(
                                div()
                                    .px(super::theme::spx(8.))
                                    .pt(super::theme::spx(4.))
                                    .text_size(super::theme::fpx(11.))
                                    .text_color(rgb(p.muted))
                                    .child(metric.device.to_string()),
                            );
                        }
                        prev_device = Some(device);
                        let chosen = ui
                            .tracks
                            .iter()
                            .any(|t| t.main == metric || t.right.as_ref() == Some(&metric));
                        let m = metric.clone();
                        let m2 = metric.clone();
                        items = items.child(
                            horizontal()
                                .id(("history-metric", i))
                                .min_h(super::theme::row_height(28.))
                                .gap(super::theme::spx(8.))
                                .px(super::theme::spx(8.))
                                .py(super::theme::spx(4.))
                                .rounded_sm()
                                .text_size(super::theme::fpx(12.5))
                                .text_color(rgb(p.ink))
                                .cursor_pointer()
                                .hover(move |d| d.bg(rgb(p.menu_hover)))
                                .child(dot(metric_color(&metric, p)))
                                .child(div().flex_1().child(ui.metric_label(&metric)))
                                .when(chosen, |d| {
                                    d.child(div().text_color(rgb(p.blue)).child("✓"))
                                })
                                .child(
                                    div()
                                        .id(("history-plus", i))
                                        .px(super::theme::spx(8.))
                                        .text_color(rgb(p.muted))
                                        .child("+")
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.select_history_metric(menu, m2.clone(), true);
                                            cx.notify();
                                        })),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.select_history_metric(menu, m.clone(), false);
                                    cx.notify();
                                })),
                        );
                    }
                    popup = popup.child(
                        horizontal()
                            .items_start()
                            .gap(super::theme::spx(8.))
                            .child(groups)
                            .child(items),
                    );
                }
            }
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.history_ui.close_menu();
                    cx.notify();
                }),
            )
            .child(popup)
    }

    pub(super) fn history_page(&mut self, cx: &mut Context<Self>, _width: f32) -> gpui::Div {
        let p = super::theme::palette();
        let latest = self
            .history_store
            .records
            .back()
            .map_or_else(h::now, |r| r.time);
        let (start, end) = self.history_ui.window(latest);
        self.update_history_processes(start, end, cx);
        let mut tracks = column()
            .id("history-tracks")
            .overflow_y_scroll()
            .flex_1()
            .flex_grow(self.history_ui.split_share)
            .min_h(super::theme::spx(150.))
            .gap(super::theme::spx(8.))
            .p(super::theme::spx(8.))
            .rounded_lg()
            .border_1()
            .border_color(rgb(p.edge))
            .bg(rgba(p.card_subtle_rgba));
        let count = if self.history_ui.process_mode {
            1
        } else {
            self.history_ui.tracks.len()
        };
        for i in 0..count {
            tracks = tracks.child(self.history_track(i, start, end, cx));
        }
        tracks = tracks.child(self.history_timeline(start, end, cx));
        let split_bounds = self.history_ui.split_bounds.clone();
        let splitter_h = f32::from(super::theme::spx(14.));
        let splitter = horizontal()
            .id("history-splitter")
            .group("history-splitter")
            .h(super::theme::spx(14.))
            .flex_shrink_0()
            .justify_center()
            .cursor_row_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    if event.click_count >= 2 {
                        this.history_ui.split_share = 0.62;
                        this.history_ui.split_drag = None;
                    } else {
                        let height = f32::from(this.history_ui.split_bounds.get().size.height);
                        let usable = (height - splitter_h).max(1.);
                        this.history_ui.split_drag =
                            Some((event.position.y, this.history_ui.split_share, usable));
                        this.history_ui.hover = None;
                    }
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w(super::theme::spx(40.))
                    .h(super::theme::spx(4.))
                    .rounded_full()
                    .bg(rgb(p.edge_strong))
                    .group_hover("history-splitter", move |d| d.bg(rgb(p.edge_hover))),
            );
        let panes = column()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                canvas(
                    move |bounds, _, _| split_bounds.set(bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(tracks)
            .child(splitter)
            .child(
                self.history_process_table(cx)
                    .flex_grow(1. - self.history_ui.split_share),
            );
        let mut page = column()
            .relative()
            .flex_1()
            .min_h_0()
            .gap(super::theme::spx(8.))
            .child(self.history_summary(cx))
            .child(panes)
            .child(
                div()
                    .text_size(super::theme::fpx(10.))
                    .text_color(rgb(p.muted))
                    .child(format!(
                        "{}  {}",
                        self.history_ui.ui("recording"),
                        self.history_ui.ui("detail")
                    )),
            );
        if self.history_ui.menu.is_some() {
            page = page.child(self.history_popup(cx));
        }
        page
    }

    pub(super) fn history_keys(&mut self, k: &gpui::Keystroke, cx: &mut Context<Self>) -> bool {
        if k.modifiers.control
            && !k.modifiers.shift
            && !k.modifiers.alt
            && !k.modifiers.platform
            && matches!(
                k.key.as_str(),
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8"
            )
        {
            return false;
        }
        if k.modifiers.control && !k.modifiers.alt && !k.modifiers.platform && k.key == "tab" {
            return false;
        }
        let no_input_or_menu = !self.history_ui.search
            && !self.history_ui.process_search
            && self.history_ui.menu.is_none();
        if no_input_or_menu
            && k.modifiers.control
            && !k.modifiers.shift
            && !k.modifiers.alt
            && !k.modifiers.platform
            && k.key.eq_ignore_ascii_case("n")
        {
            return false;
        }
        let ui = &mut self.history_ui;
        if k.key == "escape" {
            if ui.menu.is_some() {
                ui.close_menu();
                ui.hover = None;
            } else if ui.process_search {
                ui.process_search = false;
                ui.process_query.clear();
                ui.hover = None;
            } else {
                ui.show_latest();
            }
            cx.notify();
            return true;
        }
        if k.modifiers.control && k.key == "f" {
            ui.close_menu();
            ui.process_search = true;
            cx.notify();
            return true;
        }
        if !ui.search
            && !ui.process_search
            && ui.menu.is_none()
            && !k.modifiers.control
            && !k.modifiers.alt
            && !k.modifiers.platform
            && k.key == "/"
        {
            ui.close_menu();
            ui.process_search = true;
            cx.notify();
            return true;
        }
        if ui.menu.is_none() && !ui.search && !ui.process_search {
            if !k.modifiers.control && !k.modifiers.alt && !k.modifiers.platform {
                let records = &self.history_store.records;
                let bounds = record_time_bounds(records);
                match k.key.as_str() {
                    "left" | "right" | "pageup" | "pagedown" => {
                        if let Some((first, last)) = bounds {
                            let (start, end) = ui.window(last);
                            let delta = match k.key.as_str() {
                                "left" => {
                                    if k.modifiers.shift {
                                        -10
                                    } else {
                                        -1
                                    }
                                }
                                "right" => {
                                    if k.modifiers.shift {
                                        10
                                    } else {
                                        1
                                    }
                                }
                                "pageup" => {
                                    -page_step_size(visible_record_count(records, start, end))
                                }
                                _ => page_step_size(visible_record_count(records, start, end)),
                            };
                            if let Some(t) =
                                step_pin_timestamp(records, ui.pin, ui.hover, start, end, delta)
                            {
                                ui.pin = Some(t);
                                ui.end =
                                    pan_end_for_timestamp(ui.end, ui.duration(), first, last, t);
                                ui.hover = None;
                                cx.notify();
                            }
                        }
                        return true;
                    }
                    "home" => {
                        if let Some((first, last)) = bounds {
                            let (start, end) = ui.window(last);
                            if let Some(t) = home_pin_timestamp(records, ui.pin, start, end) {
                                ui.pin = Some(t);
                                ui.end =
                                    pan_end_for_timestamp(ui.end, ui.duration(), first, last, t);
                                ui.hover = None;
                                cx.notify();
                            }
                        }
                        return true;
                    }
                    "end" => {
                        ui.show_latest();
                        cx.notify();
                        return true;
                    }
                    "+" | "=" => {
                        if ui.zoom(true, bounds) {
                            cx.notify();
                        }
                        return true;
                    }
                    "-" | "_" => {
                        if ui.zoom(false, bounds) {
                            cx.notify();
                        }
                        return true;
                    }
                    "0" => {
                        ui.show_full_range(false);
                        cx.notify();
                        return true;
                    }
                    _ => {}
                }
            }
            return true;
        }
        let query = if ui.search && ui.menu.is_some() {
            &mut ui.query
        } else if ui.process_search {
            &mut ui.process_query
        } else {
            return true;
        };
        if k.modifiers.control {
            match k.key.as_str() {
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|v| v.text()) {
                        services_page::push_sanitized(
                            query,
                            text.lines().next().unwrap_or_default(),
                            None,
                        );
                    }
                }
                "u" => query.clear(),
                _ => return true,
            }
        } else {
            match k.key.as_str() {
                "backspace" => {
                    query.pop();
                }
                "enter" => {
                    ui.search = false;
                    ui.process_search = false;
                }
                "space" => query.push(' '),
                _ => {
                    if let Some(text) = &k.key_char {
                        services_page::push_sanitized(query, text, None);
                    }
                }
            }
        }
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn select_group_handles_empty_catalog_device_fallback_and_right_axis_dedup() {
        let mut ui = HistoryUi::default();
        let empty = BTreeSet::new();
        ui.select_group(Group::Network, &empty);
        assert!(!ui.process_mode);
        assert_eq!(
            ui.tracks[0].main,
            Metric::new(Group::Network, Kind::Traffic, "")
        );

        let mut catalog = BTreeSet::new();
        let gpu_dev = Metric::new(Group::Gpu, Kind::Usage, "card0");
        catalog.insert(gpu_dev.clone());
        ui.tracks[0].right = Some(gpu_dev.clone());
        ui.select_group(Group::Gpu, &catalog);
        assert_eq!(ui.tracks[0].main, gpu_dev);
        assert_eq!(ui.tracks[0].right, None);
    }

    #[test]
    fn disk_result_key_guards_stale_series_and_bounds() {
        let key = DiskQueryKey {
            start: 100 * h::SECOND,
            end: 200 * h::SECOND,
            instant: 200 * h::SECOND,
            range: true,
            need_trends: false,
            gpu_trend: false,
            observed_process: Some((42, 7)),
            observed_metric: h::ProcessMetric::Cpu,
            need_top_cpu: false,
            need_top_gpu: false,
        };
        let series = vec![
            (100 * h::SECOND, Some(10.0)),
            (150 * h::SECOND, Some(20.0)),
            (200 * h::SECOND, Some(30.0)),
        ];

        // Mismatched metric or process must be rejected even if series is non-empty.
        assert_eq!(
            matching_disk_process_series(
                Some(&key),
                &series,
                Some((42, 7)),
                h::ProcessMetric::Memory,
                100 * h::SECOND,
                200 * h::SECOND,
            ),
            None
        );
        assert_eq!(
            matching_disk_process_series(
                Some(&key),
                &series,
                Some((99, 7)),
                h::ProcessMetric::Cpu,
                100 * h::SECOND,
                200 * h::SECOND,
            ),
            None
        );
        assert_eq!(
            matching_disk_process_series(
                None,
                &series,
                Some((42, 7)),
                h::ProcessMetric::Cpu,
                100 * h::SECOND,
                200 * h::SECOND,
            ),
            None
        );

        // Non-overlapping window must be rejected.
        assert_eq!(
            matching_disk_process_series(
                Some(&key),
                &series,
                Some((42, 7)),
                h::ProcessMetric::Cpu,
                201 * h::SECOND,
                300 * h::SECOND,
            ),
            None
        );

        // Live-drifted overlapping window filters out points outside [start, end].
        assert_eq!(
            matching_disk_process_series(
                Some(&key),
                &series,
                Some((42, 7)),
                h::ProcessMetric::Cpu,
                105 * h::SECOND,
                205 * h::SECOND,
            ),
            Some(vec![
                (150 * h::SECOND, Some(20.0)),
                (200 * h::SECOND, Some(30.0)),
            ])
        );
    }

    #[test]
    fn prefer_memory_candidate_picks_closer_timestamp_and_prefers_memory_on_tie() {
        // Disk has exact match while memory is 5s away -> pick disk.
        assert!(!prefer_memory_candidate(
            95 * h::SECOND,
            Some(100 * h::SECOND),
            Some(95 * h::SECOND)
        ));
        // Memory is closer -> pick memory.
        assert!(prefer_memory_candidate(
            90 * h::SECOND,
            Some(100 * h::SECOND),
            Some(60 * h::SECOND)
        ));
        // Tie -> prefer memory.
        assert!(prefer_memory_candidate(
            80 * h::SECOND,
            Some(100 * h::SECOND),
            Some(60 * h::SECOND)
        ));
        // Missing disk or missing memory.
        assert!(prefer_memory_candidate(
            80 * h::SECOND,
            Some(100 * h::SECOND),
            None
        ));
        assert!(!prefer_memory_candidate(
            80 * h::SECOND,
            None,
            Some(60 * h::SECOND)
        ));
        assert!(!prefer_memory_candidate(80 * h::SECOND, None, None));
    }

    #[test]
    fn history_ui_loads_and_reloads_locale_from_i18n() {
        static NULL_JSON: serde_json::Value = serde_json::Value::Null;

        let mut ui = HistoryUi::default();
        assert_eq!(
            ui.l10n,
            crate::i18n::value(crate::i18n::LocaleFile::History)
        );

        ui.l10n = &NULL_JSON;
        ui.reload_locale();
        assert_eq!(
            ui.l10n,
            crate::i18n::value(crate::i18n::LocaleFile::History)
        );
    }

    #[test]
    fn resolve_process_badges_prefers_recorded_and_falls_back_to_live() {
        use crate::sample::ProcessBadges;
        use std::collections::HashMap;

        let mut live = HashMap::new();
        live.insert(
            (42, 7),
            ProcessBadges::from_bits(ProcessBadges::ELEVATED | ProcessBadges::SERVICE),
        );

        let recorded = Process {
            pid: 42,
            start: 7,
            name: Arc::from("sshd"),
            cpu: None,
            gpu: None,
            rss: None,
            io: [None; 3],
            threads: None,
            handles: None,
            badges: ProcessBadges::FLATPAK,
        };
        assert_eq!(
            resolve_process_badges(&recorded, &live),
            ProcessBadges::from_bits(ProcessBadges::FLATPAK)
        );

        let fallback = Process {
            badges: 0,
            ..recorded.clone()
        };
        assert_eq!(
            resolve_process_badges(&fallback, &live),
            ProcessBadges::from_bits(ProcessBadges::ELEVATED | ProcessBadges::SERVICE)
        );

        let missing = Process {
            pid: 99,
            start: 1,
            badges: 0,
            ..recorded
        };
        assert_eq!(
            resolve_process_badges(&missing, &live),
            ProcessBadges::default()
        );
    }

    #[test]
    fn process_badge_pills_respect_settings_precedence_and_palette() {
        use crate::sample::ProcessBadges;
        use crate::settings::NameBadgesSettings;

        let processes_l10n = crate::i18n::value_for(
            crate::i18n::ResolvedLanguage::En,
            crate::i18n::LocaleFile::Processes,
        );
        let labels = BadgeLabels::from_l10n(processes_l10n);
        let palette = super::super::theme::Palette::dark();

        let all_bits = ProcessBadges::from_bits(
            ProcessBadges::ELEVATED
                | ProcessBadges::SUSPENDED
                | ProcessBadges::ZOMBIE
                | ProcessBadges::FLATPAK
                | ProcessBadges::SNAP
                | ProcessBadges::CONTAINER
                | ProcessBadges::WINE
                | ProcessBadges::SERVICE
                | ProcessBadges::KERNEL,
        );

        // Zombie takes precedence over suspended, flatpak over other sandboxes, kernel over service.
        let pills = process_badge_pills(all_bits, NameBadgesSettings::default(), &labels, palette);
        assert_eq!(
            pills,
            vec![
                (
                    labels.root.clone(),
                    palette.badge_root_bg,
                    palette.badge_root_fg
                ),
                (
                    labels.zombie.clone(),
                    palette.badge_warn_bg,
                    palette.badge_warn_fg
                ),
                (
                    labels.flatpak.clone(),
                    palette.badge_info_bg,
                    palette.badge_info_fg
                ),
                (
                    labels.kernel.clone(),
                    palette.badge_neutral_bg,
                    palette.badge_neutral_fg
                ),
            ]
        );

        // Sandbox fallback order: snap -> container -> wine, suspended when not zombie, service when not kernel.
        let secondary = ProcessBadges::from_bits(
            ProcessBadges::SUSPENDED | ProcessBadges::CONTAINER | ProcessBadges::SERVICE,
        );
        let pills = process_badge_pills(
            secondary,
            NameBadgesSettings {
                elevated: false,
                suspended: true,
                sandbox: true,
                service: true,
            },
            &labels,
            palette,
        );
        assert_eq!(
            pills,
            vec![
                (
                    labels.suspended.clone(),
                    palette.badge_warn_bg,
                    palette.badge_warn_fg
                ),
                (
                    labels.container.clone(),
                    palette.badge_info_bg,
                    palette.badge_info_fg
                ),
                (
                    labels.service.clone(),
                    palette.badge_neutral_bg,
                    palette.badge_neutral_fg
                ),
            ]
        );

        // Disabled toggles suppress all pills.
        let none = NameBadgesSettings {
            elevated: false,
            suspended: false,
            sandbox: false,
            service: false,
        };
        assert!(process_badge_pills(all_bits, none, &labels, palette).is_empty());
    }

    fn make_records(times: &[u64]) -> VecDeque<h::Record> {
        times
            .iter()
            .map(|&time| h::Record {
                time,
                metrics: Vec::new(),
                processes: Vec::new(),
            })
            .collect()
    }

    #[test]
    fn step_pin_timestamp_steps_from_pin_hover_and_window_latest() {
        let empty = VecDeque::new();
        assert_eq!(step_pin_timestamp(&empty, None, None, 0, 100, -1), None);

        let records = make_records(&[1_000, 2_000, 3_000, 4_000, 5_000, 6_000]);
        // Starts from latest record inside visible window [1_000, 5_000].
        assert_eq!(
            step_pin_timestamp(&records, None, None, 1_000, 5_000, -1),
            Some(4_000)
        );
        // Starts from hover when pin is absent.
        assert_eq!(
            step_pin_timestamp(&records, None, Some(2_900), 1_000, 6_000, 1),
            Some(4_000)
        );
        // Steps by 10 clamp to the first and last record.
        assert_eq!(
            step_pin_timestamp(&records, Some(3_000), Some(5_000), 1_000, 6_000, -10),
            Some(1_000)
        );
        assert_eq!(
            step_pin_timestamp(&records, Some(3_000), None, 1_000, 6_000, 10),
            Some(6_000)
        );
    }

    #[test]
    fn home_pin_and_window_pan_follow_selected_point() {
        let records = make_records(&[10_000, 20_000, 30_000, 40_000, 50_000]);
        // First Home picks earliest record in [25_000, 50_000] -> 30_000.
        assert_eq!(
            home_pin_timestamp(&records, None, 25_000, 50_000),
            Some(30_000)
        );
        // Second Home when already at window start jumps to store start -> 10_000.
        assert_eq!(
            home_pin_timestamp(&records, Some(30_000), 25_000, 50_000),
            Some(10_000)
        );

        // Window panning keeps end unchanged when target is inside [start, end].
        assert_eq!(
            pan_end_for_timestamp(Some(45_000), 20_000, 10_000, 50_000, 30_000),
            Some(45_000)
        );
        // Stepping earlier than start shifts window left so target is at window start.
        assert_eq!(
            pan_end_for_timestamp(Some(45_000), 20_000, 10_000, 50_000, 20_000),
            Some(40_000)
        );
        // Stepping past end shifts window right; reaching last clears explicit end.
        assert_eq!(
            pan_end_for_timestamp(Some(35_000), 20_000, 10_000, 50_000, 42_000),
            Some(42_000)
        );
        assert_eq!(
            pan_end_for_timestamp(Some(40_000), 20_000, 10_000, 50_000, 50_000),
            None
        );

        assert_eq!(page_step_size(0), 5);
        assert_eq!(page_step_size(40), 5);
        assert_eq!(page_step_size(120), 12);
    }

    #[test]
    fn zoom_bounds_focus_preservation_and_full_range_reset() {
        assert_eq!(zoom_step(0, true), 0);
        assert_eq!(zoom_step(2, true), 1);
        assert_eq!(zoom_step(DURATIONS.len() - 1, false), DURATIONS.len() - 1);
        assert_eq!(zoom_step(1, false), 2);

        let mut ui = HistoryUi::default();
        let bounds = Some((0, 100_000_000));
        // Zooming out from live mode preserves live mode.
        assert!(ui.zoom(false, bounds));
        assert_eq!(ui.duration, 1);
        assert_eq!(ui.end, None);

        // Zooming in when pinned far back centers window around pinned timestamp.
        ui.pin = Some(50_000_000);
        assert!(ui.zoom(true, bounds));
        assert_eq!(ui.duration, 0);
        assert_eq!(ui.end, Some(50_000_000 + DURATIONS[0] / 2));

        // Keyboard full-range reset preserves pin; double-click full-range clears pin and hover.
        ui.hover = Some(50_000_000);
        ui.show_full_range(false);
        assert_eq!(ui.duration, DURATIONS.len() - 1);
        assert_eq!(ui.end, None);
        assert_eq!(ui.pin, Some(50_000_000));
        assert_eq!(ui.hover, None);

        ui.duration = 1;
        ui.end = Some(60_000_000);
        ui.hover = Some(50_000_000);
        ui.show_full_range(true);
        assert_eq!(ui.duration, DURATIONS.len() - 1);
        assert_eq!(ui.end, None);
        assert_eq!(ui.pin, None);
        assert_eq!(ui.hover, None);
    }

    #[test]
    fn pan_end_by_step_clamps_to_bounds_and_pauses_live_updates() {
        let duration = DURATIONS[0]; // 300_000 ms (15% = 45_000 ms)
        let first = 1_000_000;
        let last = 2_000_000;

        let earlier = pan_end_by_step(None, duration, first, last, true);
        assert_eq!(earlier, last - 45_000);

        // Clamp to [first + duration, last].
        assert_eq!(
            pan_end_by_step(Some(first + duration + 10_000), duration, first, last, true),
            first + duration
        );
        assert_eq!(
            pan_end_by_step(Some(last - 10_000), duration, first, last, false),
            last
        );

        // Short history smaller than duration clamps safely to last.
        assert_eq!(pan_end_by_step(None, duration, 1_900_000, last, true), last);

        let mut ui = HistoryUi::default();
        ui.hover = Some(1_950_000);
        ui.pan_by_wheel(first, last, 20.0);
        assert_eq!(ui.end, Some(last - 45_000));
        assert_eq!(ui.hover, None);
    }
}
