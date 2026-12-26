use super::*;
use crate::chart as history_chart;
use crate::history::{self as h, Axis, Group, Kind, Metric, Process, Unit};
use gpui::{Bounds, MouseButton, PathBuilder, Pixels, canvas, point, relative, rgba};
use std::{
    cell::Cell,
    collections::BTreeMap,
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
    l10n: serde_json::Value,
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
            l10n: serde_json::from_str(include_str!("../../../../locales/zh-CN/history.json"))
                .unwrap(),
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
    h::local_time(
        time,
        if long {
            c"%m月%d日 %H:%M:%S"
        } else {
            c"%H:%M:%S"
        },
    )
}

fn chip(text: String, active: bool) -> gpui::Stateful<gpui::Div> {
    horizontal()
        .id(gpui::ElementId::from(gpui::SharedString::from(
            text.clone(),
        )))
        .gap_1()
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(if active { 0xaacde8 } else { EDGE }))
        .bg(rgb(if active { 0xe6f2fb } else { 0xf9fafb }))
        .cursor_pointer()
        .hover(|d| d.bg(rgb(0xe8eff5)))
        .child(text)
}

fn dot(color: u32) -> gpui::Div {
    div()
        .size(px(9.))
        .rounded(px(2.))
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
                window.paint_path(path, rgb(EDGE));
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
                    window.paint_path(path, rgba(color << 8 | 0x12));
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
        let axis = Axis::for_values(unit, data.iter().filter_map(|(_, v)| *v));
        let right_unit = track.right.as_ref().map_or(Unit::Percent, Metric::unit);
        let right_axis = Axis::for_values(right_unit, right.iter().filter_map(|(_, v)| *v));
        let color = if ui.process_mode {
            COLORS[0]
        } else {
            track.main.color()
        };
        let right_color = track.right.as_ref().map_or(COLORS[1], Metric::color);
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
                .gap_2()
                .h(px(32.))
                .child(chip(title, false).child("⌄").on_click(cx.listener(
                    move |this, _, w, cx| {
                        this.focus.focus(w, cx);
                        this.history_ui.open(Menu::Main(index));
                        cx.notify();
                    },
                )))
                .child(
                    div()
                        .text_color(rgb(color))
                        .child(value.map_or_else(|| "—".into(), |v| unit.format(v))),
                );
        if !ui.process_mode && !track.main.device.is_empty() {
            head = head.child(
                div()
                    .text_color(rgb(MUTED))
                    .truncate()
                    .child(track.main.device.to_string()),
            );
        }
        if ui.process_mode
            && let Some((id, name)) = &ui.process
        {
            head = head.child(
                div()
                    .text_color(rgb(MUTED))
                    .truncate()
                    .child(format!("{name} · {}", id.0)),
            );
        }
        if let Some(m) = &track.right {
            let v = current
                .and_then(|r| r.value(m))
                .map_or_else(|| "—".into(), |v| m.unit().format(v));
            head = head.child(
                horizontal()
                    .id(("right-track", index))
                    .gap_1()
                    .px_2()
                    .py_1()
                    .rounded_full()
                    .border_1()
                    .border_color(rgba(right_color << 8 | 0x66))
                    .cursor_pointer()
                    .child(dot(right_color))
                    .child(ui.metric_label(m))
                    .child(v)
                    .child(ui.ui("right"))
                    .child(
                        div()
                            .id(("remove-right", index))
                            .px_1()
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
                    .text_color(rgb(MUTED))
                    .child(ui.ui("select_process")),
            );
        } else if self.history_store.records.is_empty() {
            graph = graph.child(
                div()
                    .absolute()
                    .top(relative(0.45))
                    .left(relative(0.28))
                    .text_color(rgb(MUTED))
                    .child(ui.ui("no_data")),
            );
        }
        if let Some(r) = read {
            let x = r.time.saturating_sub(start) as f32 / end.saturating_sub(start).max(1) as f32;
            let mut tip = column()
                .gap_1()
                .child(div().text_color(rgb(INK)).child(time_label(r.time, true)));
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
                    .gap_2()
                    .child(dot(color))
                    .child(if ui.process_mode {
                        ui.ui(ui.process_kind.label())
                    } else {
                        ui.metric_label(&track.main)
                    })
                    .child(v.map_or_else(|| "—".into(), |v| unit.format(v))),
            );
            if let Some(m) = &track.right {
                tip = tip.child(
                    horizontal()
                        .gap_2()
                        .child(dot(right_color))
                        .child(ui.metric_label(m))
                        .child(
                            r.value(m)
                                .map_or_else(|| "—".into(), |v| m.unit().format(v)),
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
                        for p in top.into_iter().take(3) {
                            tip = tip.child(div().text_color(rgb(MUTED)).child(format!(
                                "{}  {}",
                                p.name,
                                if gpu {
                                    Column::Gpu.format(p.gpu.map(f64::from))
                                } else {
                                    Column::Cpu.format(p.cpu.map(f64::from))
                                }
                            )));
                        }
                    }
                } else if let Some((_, top)) = disk_candidate {
                    for (name, val) in top {
                        tip = tip.child(div().text_color(rgb(MUTED)).child(format!(
                            "{}  {}",
                            name,
                            if gpu {
                                Column::Gpu.format(Some(*val))
                            } else {
                                Column::Cpu.format(Some(*val))
                            }
                        )));
                    }
                }
            }
            tip = tip.child(
                div()
                    .text_size(px(10.))
                    .text_color(rgb(MUTED))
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
                        .bg(rgb(MUTED)),
                )
                .child(
                    tip.absolute()
                        .left(relative(x))
                        .ml(px(if x > 0.62 { -220. } else { 8. }))
                        .top(px(12.))
                        .w(px(212.))
                        .p_2()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(EDGE))
                        .bg(rgb(0xffffff))
                        .shadow_md(),
                );
        }
        let axis_labels = |scale: Axis, u: Unit, c: u32| {
            column()
                .h_full()
                .justify_between()
                .text_size(px(10.))
                .text_color(rgb(c))
                .children((0..=4).map(move |i| {
                    let v = scale.max - (scale.max - scale.min) * i as f64 / 4.;
                    div().child(u.format(v))
                }))
        };
        let mut axes = horizontal()
            .flex_1()
            .min_h_0()
            .gap_1()
            .child(
                div()
                    .w(px(66.))
                    .h_full()
                    .flex_shrink_0()
                    .text_right()
                    .child(axis_labels(axis, unit, 0x777d8b)),
            )
            .child(graph);
        if track.right.is_some() {
            axes = axes.child(div().w(px(65.)).h_full().flex_shrink_0().child(axis_labels(
                right_axis,
                right_unit,
                right_color,
            )));
        }
        let ticks = horizontal()
            .justify_between()
            .ml(px(70.))
            .mr(px(if track.right.is_some() { 65. } else { 0. }))
            .text_size(px(10.))
            .text_color(rgb(MUTED))
            .children(
                (0..=4).map(|i| div().child(time_label(start + (end - start) * i / 4, false))),
            );
        column()
            .flex_1()
            .min_h(px(110.))
            .gap_1()
            .child(head)
            .child(axes)
            .child(ticks)
    }

    fn history_summary(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let latest = self.history_store.records.back();
        let mut bar = horizontal().h(px(38.)).gap_2().flex_shrink_0();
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
                    .child(dot(group.color()))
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
        let color = metric.color();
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
            .h(px(30.))
            .rounded_sm()
            .overflow_hidden()
            .border_1()
            .border_color(rgb(EDGE))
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
                    .border_color(rgb(BLUE))
                    .rounded_sm(),
            );
        horizontal()
            .h(px(38.))
            .gap_2()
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
                    .text_size(px(10.))
                    .text_color(rgb(MUTED))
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
        let ui = &self.history_ui;
        let mut header = horizontal()
            .h(px(34.))
            .gap_2()
            .flex_shrink_0()
            .child(div().child(if let Some(time) = ui.pin {
                time_label(time, true)
            } else {
                ui.ui("latest")
            }));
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
                    .w(px(155.))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if ui.process_search { BLUE } else { EDGE }))
                    .bg(rgb(0xffffff))
                    .cursor_text()
                    .text_color(rgb(MUTED))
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
            .h(px(26.))
            .px_2()
            .text_size(px(11.))
            .text_color(rgb(MUTED))
            .border_b_1()
            .border_color(rgb(EDGE))
            .child(div().flex_1().child(ui.ui("name")));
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
                    .w(px(76.))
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
        let view = cx.entity().downgrade();
        let list = uniform_list("history-process-list", rows.len(), move |range, _, _| {
            range
                .map(|i| {
                    let p = &rows[i];
                    let id = p.identity();
                    let name = p.name.clone();
                    let name2 = name.clone();
                    let v = view.clone();
                    let v2 = view.clone();
                    let mut row = horizontal()
                        .id(("history-pid", p.pid as usize))
                        .w_full()
                        .h(px(28.))
                        .px_2()
                        .when(selected == Some(id), |d| d.bg(rgb(0xd9ecfc)))
                        .when(selected != Some(id), |d| d.hover(|d| d.bg(rgb(0xe9eff2))))
                        .cursor_pointer()
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .child(format!("{}  ·  {}", name, p.pid)),
                        );
                    for &col in &columns {
                        let cell = if col == Column::Trend {
                            div().w(px(66.)).h(px(19.)).child(history_chart::chart_line(
                                trends.get(&id).cloned().unwrap_or_default(),
                                COLORS[0],
                                100.,
                                false,
                                false,
                                true,
                            ))
                        } else {
                            div().child(col.format(col.value(p)))
                        };
                        row = row.child(div().w(px(76.)).text_size(px(11.)).child(cell));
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
            .min_h(px(100.))
            .p_2()
            .gap_1()
            .rounded_lg()
            .border_1()
            .border_color(rgb(EDGE))
            .bg(rgba(0xffffffb8))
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
        let ui = &self.history_ui;
        let Some(menu) = ui.menu else {
            return div();
        };
        let mut popup = column()
            .id("history-popup")
            .absolute()
            .rounded_lg()
            .border_1()
            .border_color(rgb(EDGE))
            .bg(rgb(0xfafafb))
            .shadow_lg()
            .p_2()
            .gap_1()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        match menu {
            Menu::Duration => {
                popup = popup.left(px(12.)).bottom(px(32.)).w(px(150.));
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
                popup = popup.right(px(8.)).bottom(px(24.)).w(px(170.));
                popup = popup.child(div().text_color(rgb(MUTED)).child(ui.ui("columns")));
                for col in Column::ALL {
                    let checked = ui.columns.contains(&col);
                    popup = popup.child(
                        div()
                            .id(("history-column", col as usize))
                            .p_1()
                            .cursor_pointer()
                            .hover(|d| d.bg(rgb(EDGE)))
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
                    div()
                        .id("history-default-columns")
                        .p_1()
                        .cursor_pointer()
                        .text_color(rgb(BLUE))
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
                popup = popup.left(px(8.)).top(px(42.)).w(px(470.));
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
                            .px_2()
                            .py_2()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(BLUE))
                            .bg(rgb(0xffffff))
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
                    let mut groups = column().w(px(108.)).flex_shrink_0().gap_1();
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
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .cursor_pointer()
                                .when(active, |d| d.bg(rgb(0xe4ebf2)))
                                .child(format!("{name}   {count}"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.history_ui.group = group;
                                    cx.notify();
                                })),
                        );
                    }
                    let mut items = column()
                        .id("history-metrics")
                        .h(px(310.))
                        .flex_1()
                        .overflow_y_scroll()
                        .gap_1();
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
                                    .px_2()
                                    .pt_1()
                                    .text_color(rgb(MUTED))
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
                                .gap_2()
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .cursor_pointer()
                                .hover(|d| d.bg(rgb(EDGE)))
                                .child(dot(metric.color()))
                                .child(div().flex_1().child(ui.metric_label(&metric)))
                                .when(chosen, |d| d.child("✓"))
                                .child(
                                    div()
                                        .id(("history-plus", i))
                                        .px_2()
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
                            .gap_2()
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
            .min_h(px(150.))
            .gap_2()
            .p_2()
            .rounded_lg()
            .border_1()
            .border_color(rgb(EDGE))
            .bg(rgba(0xffffffb8));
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
        let splitter = horizontal()
            .id("history-splitter")
            .group("history-splitter")
            .h(px(14.))
            .flex_shrink_0()
            .justify_center()
            .cursor_row_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                    if event.click_count >= 2 {
                        this.history_ui.split_share = 0.62;
                        this.history_ui.split_drag = None;
                    } else {
                        let height = f32::from(this.history_ui.split_bounds.get().size.height);
                        let usable = (height - 14.).max(1.);
                        this.history_ui.split_drag =
                            Some((event.position.y, this.history_ui.split_share, usable));
                        this.history_ui.hover = None;
                    }
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w(px(40.))
                    .h(px(4.))
                    .rounded_full()
                    .bg(rgb(0xd4d7e0))
                    .group_hover("history-splitter", |d| d.bg(rgb(0x9ba7ba))),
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
            .gap_2()
            .child(self.history_summary(cx))
            .child(panes)
            .child(
                div()
                    .text_size(px(10.))
                    .text_color(rgb(MUTED))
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
        if k.modifiers.control && matches!(k.key.as_str(), "1" | "2" | "3" | "4" | "5" | "6") {
            return false;
        }
        let ui = &mut self.history_ui;
        if k.key == "escape" {
            if ui.menu.is_some() {
                ui.close_menu();
            } else if ui.process_search {
                ui.process_search = false;
                ui.process_query.clear();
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
}
