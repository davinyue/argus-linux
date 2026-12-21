use super::*;
use gpui::{FontWeight, rgba};

struct Metric {
    kind: usize,
    title: String,
    model: String,
    value: String,
    unit: String,
    sub: String,
    values: Vec<Option<f64>>,
    limit: f64,
}
impl Metric {
    fn graph(&self, grid: bool) -> impl IntoElement {
        chart(self.values.clone(), COLORS[self.kind], self.limit, grid)
    }
    fn ceiling(&self) -> String {
        if self.kind == 2 || self.kind == 3 {
            rate(Some(self.limit))
        } else {
            "100%".into()
        }
    }
}
impl Monitor {
    pub(super) fn threads(&self) -> u64 {
        self.sample.rows.iter().filter_map(|r| r.threads).sum()
    }
    fn metric(&self, i: usize) -> Metric {
        let s = &self.sample;
        let h = &s.hw;
        let title = label(&self.common["resource"][["cpu", "memory", "disk", "network", "gpu"][i]]);
        let values: Vec<_> = self.history.iter().map(|a| a[i]).collect();
        let mut m = Metric {
            kind: i,
            title,
            model: String::new(),
            value: values
                .last()
                .copied()
                .flatten()
                .map(|n| format!("{n:.0}"))
                .unwrap_or("—".into()),
            unit: "%".into(),
            sub: String::new(),
            values,
            limit: 100.,
        };
        match i {
            0 => {
                m.model = h.cpu.clone();
                m.sub = [&h.speed, &h.temperature, &h.watts]
                    .into_iter()
                    .filter(|v| !v.is_empty() && v.as_str() != "—")
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join("   ");
            }
            1 => {
                m.model = format!("{:.1} GiB", s.capacity as f64 / 1048576.);
                m.sub = format!("{}%", m.value);
                m.value = format!("{:.1}", s.memory_kib as f64 / 1048576.);
                m.unit = format!("/ {}", m.model);
            }
            2 | 3 => {
                let j = (i - 2) * 2;
                let a = rate(s.rates[j]);
                let b = rate(s.rates[j + 1]);
                m.sub = if i == 2 {
                    format!(
                        "{} {}   {} {}",
                        label(&self.perf["disk"]["read"]),
                        a,
                        label(&self.perf["disk"]["write"]),
                        b
                    )
                } else {
                    label(&self.perf["network"]["sub"])
                        .replace("{rx}", &a)
                        .replace("{tx}", &b)
                };
                m.model = if i == 2 {
                    h.disks.keys().cloned().collect::<Vec<_>>().join(" · ")
                } else {
                    label(&self.perf["network"]["throughput"])
                };
                m.bandwidth();
            }
            _ => {
                m.model = h.gpu.clone();
                m.sub = format!("{}   {}", h.gpu_temp, h.gpu_power);
            }
        }
        m
    }
    pub(super) fn cards(&self, cx: &mut Context<Self>) -> gpui::Div {
        let mut cards = div()
            .flex()
            .h(px(128.))
            .flex_shrink_0()
            .mb(px(10.))
            .rounded_lg()
            .border_1()
            .border_color(rgb(EDGE))
            .overflow_hidden()
            .bg(rgba(0xffffffbf));
        for i in 0..5 {
            let mut m = self.metric(i);
            if i == 2 {
                m.sub = format!(
                    "{} {}",
                    label(&self.perf["disk"]["activeTime"]),
                    percent(self.sample.disk_active)
                );
            }
            let cap = if i == 1 { m.model.clone() } else { m.ceiling() };
            let color = COLORS[i];
            cards = cards.child(
                column()
                    .id(("metric", i))
                    .flex_1()
                    .min_w_0()
                    .relative()
                    .when(i == 0, |d| {
                        d.flex_grow_0()
                            .w(gpui::relative(0.245))
                            .flex_basis(gpui::relative(0.245))
                    })
                    .border_r_1()
                    .border_color(rgb(EDGE))
                    .cursor_pointer()
                    .hover(|d| d.bg(rgba(0xffffff88)))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(20.))
                            .bottom(px(8.))
                            .border_t_1()
                            .border_color(rgba(color << 8 | 43))
                            .child(m.graph(false)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(22.))
                            .h(px(69.))
                            .bg(gpui::linear_gradient(
                                90.,
                                gpui::linear_color_stop(rgba(0xf9fafbfa), 0.45),
                                gpui::linear_color_stop(rgba(0xf9fafb00), 0.93),
                            )),
                    )
                    .child(
                        column()
                            .px(px(15.))
                            .pt(px(9.))
                            .gap_1()
                            .text_color(rgb(MUTED))
                            .text_size(px(11.))
                            .child(
                                horizontal()
                                    .gap_1()
                                    .child(div().size(px(6.)).rounded_full().bg(rgb(color)))
                                    .child(m.title)
                                    .child(div().flex_1())
                                    .child(
                                        div().relative().top(px(-8.)).text_size(px(10.)).child(cap),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap_1()
                                    .h(px(40.))
                                    .child(
                                        div()
                                            .font_family("Noto Sans")
                                            .text_size(px(32.))
                                            .font_weight(FontWeight::LIGHT)
                                            .line_height(px(40.))
                                            .text_color(rgb(INK))
                                            .child(m.value),
                                    )
                                    .child(div().text_size(px(14.)).child(m.unit)),
                            )
                            .child(div().truncate().child(m.sub)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.performance = true;
                        this.device = i;
                        this.selected_disk = None;
                        this.revealed_disk = None;
                        this.disk_scroll.set_offset(gpui::point(px(0.), px(0.)));
                        this.memory_hover = None;
                        cx.notify();
                    })),
            );
        }
        cards
    }
    pub(super) fn performance_page(&self, cx: &mut Context<Self>, window: &Window) -> gpui::Div {
        let h = &self.sample.hw;
        let mut all: Vec<_> = (0..5).map(|i| self.metric(i)).collect();
        let mut ids = vec![0, 1];
        for (name, disk) in &h.disks {
            let mut m = self.metric(2);
            m.title = format!("{} {} ({name})", m.title, ids.len() - 2);
            m.model = disk.model.clone();
            m.sub = format!(
                "{}  {}  {}",
                disk.kind,
                disk.point.active.map_or("—".into(), |v| format!("{v:.0}%")),
                if self
                    .health
                    .get(name)
                    .is_some_and(|h| h.sequence == disk.sequence && h.temps.len() > 1)
                    && disk.temp.is_none()
                {
                    "⚠ SMART".into()
                } else {
                    self.disk_temperature(name, disk)
                }
            );
            m.values = self
                .disks
                .get(name)
                .map(|(_, history)| history.iter().map(|p| p.active).collect())
                .unwrap_or_default();
            m.limit = 100.;
            ids.push(all.len());
            all.push(m);
        }
        if ids.len() == 2 {
            ids.push(2);
        }
        ids.extend([3, 4]);
        let current = if self.device == 2 || self.device >= 5 {
            self.selected_disk
                .as_ref()
                .and_then(|key| h.disks.keys().position(|id| id == key))
                .map(|n| n + 5)
                .unwrap_or(ids[2])
        } else {
            self.device
        };
        let disk_key = current.checked_sub(5).and_then(|n| h.disks.keys().nth(n));
        let m = all.get(current).unwrap_or(&all[0]);
        let mut side = column()
            .id("devices")
            .w(px(246.))
            .flex_shrink_0()
            .overflow_y_scroll()
            .gap_1()
            .pr_2()
            .border_r_1()
            .border_color(rgb(EDGE));
        for id in ids {
            let a = &all[id];
            let active = id == current;
            let key = id
                .checked_sub(5)
                .and_then(|n| h.disks.keys().nth(n))
                .cloned();
            side = side.child(
                horizontal()
                    .id(("dev", id))
                    .h(px(70.))
                    .flex_shrink_0()
                    .rounded_md()
                    .border_1()
                    .border_color(rgba(if active { 0xe4e6ebff } else { 0 }))
                    .when(active, |d| d.bg(rgba(0xffffffc8)))
                    .hover(|d| d.bg(rgba(0xffffffbb)))
                    .cursor_pointer()
                    .gap_2()
                    .pr_2()
                    .child(
                        div()
                            .w(px(3.))
                            .h(px(20.))
                            .rounded_full()
                            .when(active, |d| d.bg(rgb(BLUE))),
                    )
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.))
                            .text_color(rgb(MUTED))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(rgb(INK))
                                    .truncate()
                                    .child(a.title.clone()),
                            )
                            .child(div().truncate().child(if id == 1 {
                                crate::memory::inventory().title(self.sample.capacity)
                            } else {
                                a.model.clone()
                            }))
                            .child(div().truncate().child(if id >= 5 {
                                a.sub.clone()
                            } else if id == 1 {
                                format!("{} {}  ({})", a.value, a.unit, a.sub)
                            } else {
                                format!("{}{}  {}", a.value, a.unit, a.sub)
                            })),
                    )
                    .child(
                        div()
                            .w(px(76.))
                            .h(px(40.))
                            .rounded_sm()
                            .border_1()
                            .border_color(rgba(COLORS[a.kind] << 8 | 138))
                            .bg(rgb(0xf9fafb))
                            .child(a.graph(false)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.device = id;
                        this.selected_disk = key.clone();
                        this.revealed_disk = None;
                        this.disk_scroll.set_offset(gpui::point(px(0.), px(0.)));
                        this.memory_hover = None;
                        this.memory_scroll.set_offset(gpui::point(px(0.), px(0.)));
                        cx.notify();
                    })),
            );
        }
        let cpu = &self.perf["cpu"];
        let mut heading = horizontal().gap_2().child(
            div()
                .text_size(px(25.))
                .line_height(px(32.))
                .font_weight(FontWeight::MEDIUM)
                .child(m.title.clone()),
        );
        if m.kind <= 1 || disk_key.is_some() {
            // All disks share a tab selection independent of CPU and memory.
            let is_disk = disk_key.is_some();
            let is_memory = m.kind == 1;
            let active_details = if is_disk {
                self.disk_details
            } else if is_memory {
                self.memory_details
            } else {
                self.cpu_details
            };
            let mut tabs = horizontal()
                .ml_1()
                .p(px(2.))
                .border_1()
                .border_color(rgb(EDGE))
                .rounded_md()
                .bg(rgba(0xf9f9f999));
            for (details, key) in [(false, "overview"), (true, "details")] {
                tabs = tabs.child(
                    div()
                        .id(key)
                        .cursor_pointer()
                        .py_1()
                        .px_2()
                        .rounded_md()
                        .when(details == active_details, |d| {
                            d.bg(rgb(0xffffff))
                                .shadow_sm()
                                .border_1()
                                .border_color(rgb(EDGE))
                        })
                        .child(label(&cpu["page"][key]))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if is_disk {
                                this.disk_details = details;
                            } else if is_memory {
                                this.memory_details = details;
                            } else {
                                this.cpu_details = details;
                            }
                            this.revealed_disk = None;
                            this.disk_scroll.set_offset(gpui::point(px(0.), px(0.)));
                            this.memory_hover = None;
                            this.memory_scroll.set_offset(gpui::point(px(0.), px(0.)));
                            this.cpu_ui.scroll.set_offset(gpui::point(px(0.), px(0.)));
                            cx.notify();
                        })),
                );
            }
            heading = heading.child(tabs);

            if is_disk && self.disk_details {
                heading = heading.child(
                    div()
                        .id("refresh-health")
                        .rounded_md()
                        .px_2()
                        .py_1()
                        .cursor_pointer()
                        .hover(|d| d.bg(rgb(EDGE)))
                        .text_size(px(18.))
                        .child(if self.refreshing { "…" } else { "↻" })
                        .on_click(cx.listener(|this, _, _, cx| this.refresh_health(cx))),
                );
            }
        }
        heading = heading.child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_right()
                .text_size(px(15.))
                .text_color(rgb(MUTED))
                .child(if m.kind == 1 {
                    crate::memory::inventory().title(self.sample.capacity)
                } else {
                    m.model.clone()
                }),
        );
        let mut body = column()
            .id(if disk_key.is_some() {
                "disk-page"
            } else if m.kind == 1 {
                "memory-page"
            } else if m.kind != 0 {
                "performance"
            } else if self.cpu_details {
                "cpu-details"
            } else {
                "cpu-overview"
            })
            .overflow_y_scroll()
            .when(m.kind == 1, |d| d.track_scroll(&self.memory_scroll))
            .when(disk_key.is_some(), |d| d.track_scroll(&self.disk_scroll))
            .when(m.kind == 0 && self.cpu_details, |d| {
                d.track_scroll(&self.cpu_ui.scroll)
            })
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(rgba(0xffffffad))
            .rounded_lg()
            .border_1()
            .border_color(rgb(EDGE))
            .p_5()
            .gap_4()
            .child(heading.flex_shrink_0());
        if let Some(key) = disk_key {
            body = body.child(self.disk_page(key, &h.disks[key], window, cx));
        } else if m.kind == 1 {
            body = body.child(if self.memory_details {
                self.memory_details(cx)
            } else {
                self.memory_overview(window, cx)
            });
        } else if m.kind == 0 {
            body = body.child(if self.cpu_details {
                self.cpu_details()
            } else {
                self.cpu_overview(cx, window)
            });
        } else {
            body = body
                .child(
                    div()
                        .relative()
                        .h(px(240.))
                        .flex_shrink_0()
                        .border_1()
                        .border_color(rgb(EDGE))
                        .child(m.graph(true))
                        .child(
                            horizontal()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .justify_between()
                                .child(m.title.clone())
                                .child(m.ceiling()),
                        )
                        .child(
                            horizontal()
                                .absolute()
                                .bottom_0()
                                .left_0()
                                .right_0()
                                .justify_between()
                                .child(self.span())
                                .child("0"),
                        ),
                )
                .child(
                    div()
                        .text_size(px(22.))
                        .child(format!("{} {}", m.value, m.unit)),
                )
                .child(m.sub.clone());
        }
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .gap(px(14.))
            .child(side)
            .child(
                div()
                    .flex()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(body)
                    .when(disk_key.is_some(), |d| {
                        d.child(super::columns::scroll_indicator(self.disk_scroll.clone()))
                    })
                    .when(m.kind == 1, |d| {
                        d.child(super::columns::scroll_indicator(self.memory_scroll.clone()))
                    })
                    .when(m.kind == 0 && self.cpu_details, |d| {
                        d.child(super::columns::scroll_indicator(self.cpu_ui.scroll.clone()))
                    }),
            )
    }
}

impl Metric {
    fn bandwidth(&mut self) {
        let rate_now = rate(self.values.last().copied().flatten());
        let (n, u) = rate_now.split_once(' ').unwrap_or(("—", ""));
        self.value = n.to_owned();
        self.unit = u.to_owned();
        let peak = self.values.iter().flatten().copied().fold(1e6, f64::max);
        let base = 10_f64.powf(peak.log10().floor());
        self.limit = [1., 2., 5., 10.]
            .into_iter()
            .map(|v| v * base)
            .find(|v| *v >= peak)
            .unwrap_or(peak);
    }
}
