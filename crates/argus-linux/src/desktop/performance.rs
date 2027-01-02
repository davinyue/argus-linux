use super::*;
use crate::chart::chart_line;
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
    ceiling_label: Option<String>,
}
impl Metric {
    fn graph(&self, grid: bool) -> impl IntoElement {
        let p = super::theme::palette();
        chart(self.values.clone(), p.colors[self.kind], self.limit, grid)
    }
    fn ceiling(&self) -> String {
        if let Some(label) = &self.ceiling_label {
            label.clone()
        } else if self.kind == 2 || self.kind == 3 {
            rate(Some(self.limit))
        } else {
            "100%".into()
        }
    }
}

struct SidebarRow {
    device: Device,
    kind: usize,
    title: String,
    model: String,
    sub: String,
    values: Vec<Option<f64>>,
    secondary: Option<Vec<Option<f64>>>,
    limit: f64,
    fallback: Metric,
}
impl SidebarRow {
    fn preview(&self) -> gpui::AnyElement {
        let p = super::theme::palette();
        let color = p.colors[self.kind];
        if let Some(secondary) = &self.secondary {
            div()
                .relative()
                .size_full()
                .child(chart_line(
                    self.values.clone(),
                    color,
                    self.limit,
                    false,
                    false,
                    true,
                ))
                .child(div().absolute().inset_0().child(chart_line(
                    secondary.clone(),
                    color,
                    self.limit,
                    false,
                    true,
                    false,
                )))
                .into_any_element()
        } else {
            chart(self.values.clone(), color, self.limit, false).into_any_element()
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
            ceiling_label: None,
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
                let style = crate::units::byte_unit();
                let base = style.base();
                let cap_gb = (s.capacity as f64 * 1024.0) / (base * base * base);
                let used_gb = (s.memory_kib as f64 * 1024.0) / (base * base * base);
                m.model = format!("{cap_gb:.1} {}", style.gb_symbol());
                m.sub = format!("{}%", m.value);
                m.value = format!("{used_gb:.1}");
                m.unit = format!("/ {}", m.model);
            }
            2 | 3 => {
                let j = (i - 2) * 2;
                let (a, b) = if i == 3 {
                    (
                        s.rates[j].map_or_else(|| "—".into(), crate::network::primary_rate),
                        s.rates[j + 1].map_or_else(|| "—".into(), crate::network::primary_rate),
                    )
                } else {
                    (rate(s.rates[j]), rate(s.rates[j + 1]))
                };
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
        let p = super::theme::palette();
        let dark = super::theme::is_dark();
        let card_bg = if dark { p.card_subtle_rgba } else { 0xffffffbf };
        let card_hover = if dark {
            (p.surface_hover << 8) | 0xcc
        } else {
            0xffffff88
        };
        let mut cards = div()
            .flex()
            .min_h(super::theme::spx(128.))
            .flex_shrink_0()
            .mb(super::theme::spx(10.))
            .rounded_lg()
            .border_1()
            .border_color(rgb(p.edge))
            .overflow_hidden()
            .bg(rgba(card_bg));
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
            let color = p.colors[i];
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
                    .border_color(rgb(p.edge))
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgba(card_hover)))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(super::theme::spx(20.))
                            .bottom(super::theme::spx(8.))
                            .border_t_1()
                            .border_color(rgba(color << 8 | 43))
                            .child(m.graph(false)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(super::theme::spx(22.))
                            .h(super::theme::spx(69.))
                            .bg(gpui::linear_gradient(
                                90.,
                                gpui::linear_color_stop(rgba((p.panel << 8) | 0xfa), 0.45),
                                gpui::linear_color_stop(rgba((p.panel << 8) | 0x00), 0.93),
                            )),
                    )
                    .child(
                        column()
                            .px(super::theme::spx(15.))
                            .pt(super::theme::spx(9.))
                            .gap_1()
                            .text_color(rgb(p.muted))
                            .text_size(super::theme::fpx(11.))
                            .child(
                                horizontal()
                                    .gap_1()
                                    .child(
                                        div()
                                            .size(super::theme::spx(6.))
                                            .rounded_full()
                                            .bg(rgb(color)),
                                    )
                                    .child(m.title)
                                    .child(div().flex_1())
                                    .child(
                                        div()
                                            .relative()
                                            .top(super::theme::spx(-8.))
                                            .text_size(super::theme::fpx(10.))
                                            .child(cap),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap_1()
                                    .min_h(super::theme::fpx(40.))
                                    .child(
                                        div()
                                            .text_size(super::theme::fpx(32.))
                                            .font_weight(FontWeight::LIGHT)
                                            .line_height(super::theme::fpx(40.))
                                            .text_color(rgb(p.ink))
                                            .child(m.value),
                                    )
                                    .child(div().text_size(super::theme::fpx(14.)).child(m.unit)),
                            )
                            .child(div().truncate().child(m.sub)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.page = Page::Performance;
                        this.sample_wake_gen = this.sample_wake_gen.wrapping_add(1);
                        this.device = match i {
                            0 => Device::Cpu,
                            1 => Device::Memory,
                            2 => Device::Disk(None),
                            3 => Device::Network(None),
                            _ => Device::Gpu(None),
                        };
                        this.revealed_disk = None;
                        this.disk_scroll.set_offset(gpui::point(px(0.), px(0.)));
                        this.memory_hover = None;
                        this.network_hover = None;
                        this.network_scroll.set_offset(gpui::point(px(0.), px(0.)));
                        this.gpu_ui.clear_transient();
                        this.gpu_ui.scroll.set_offset(gpui::point(px(0.), px(0.)));
                        this.npu_scroll.set_offset(gpui::point(px(0.), px(0.)));
                        cx.notify();
                    })),
            );
        }
        cards
    }
    pub(super) fn performance_page(&self, cx: &mut Context<Self>, window: &Window) -> gpui::Div {
        let h = &self.sample.hw;
        let mut rows = Vec::new();
        {
            let m = self.metric(0);
            let sub = format!("{}{}  {}", m.value, m.unit, m.sub);
            rows.push(SidebarRow {
                device: Device::Cpu,
                kind: 0,
                title: m.title.clone(),
                model: m.model.clone(),
                sub,
                values: m.values.clone(),
                secondary: None,
                limit: m.limit,
                fallback: m,
            });
        }
        {
            let m = self.metric(1);
            let model = crate::memory::inventory().title(self.sample.capacity);
            let sub = format!("{} {}  ({})", m.value, m.unit, m.sub);
            rows.push(SidebarRow {
                device: Device::Memory,
                kind: 1,
                title: m.title.clone(),
                model,
                sub,
                values: m.values.clone(),
                secondary: None,
                limit: m.limit,
                fallback: m,
            });
        }
        if h.disks.is_empty() {
            let m = self.metric(2);
            let sub = format!("{}{}  {}", m.value, m.unit, m.sub);
            rows.push(SidebarRow {
                device: Device::Disk(None),
                kind: 2,
                title: m.title.clone(),
                model: m.model.clone(),
                sub,
                values: m.values.clone(),
                secondary: None,
                limit: m.limit,
                fallback: m,
            });
        } else {
            for (index, (name, disk)) in h.disks.iter().enumerate() {
                let mut m = self.metric(2);
                m.title = format!("{} {} ({name})", m.title, index);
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
                rows.push(SidebarRow {
                    device: Device::Disk(Some(name.clone())),
                    kind: 2,
                    title: m.title.clone(),
                    model: m.model.clone(),
                    sub: m.sub.clone(),
                    values: m.values.clone(),
                    secondary: None,
                    limit: m.limit,
                    fallback: m,
                });
            }
        }
        if h.nics.is_empty() {
            let m = self.metric(3);
            rows.push(SidebarRow {
                device: Device::Network(None),
                kind: 3,
                title: m.title.clone(),
                model: m.model.clone(),
                sub: m.sub.clone(),
                values: m.values.clone(),
                secondary: None,
                limit: m.limit,
                fallback: m,
            });
        } else {
            for nic in &h.nics {
                let history = self.network_history(&nic.name);
                let (limit, _) = Self::network_ceiling(history);
                let rx_text = nic
                    .point
                    .rx
                    .map_or_else(|| "—".into(), crate::network::primary_rate);
                let tx_text = nic
                    .point
                    .tx
                    .map_or_else(|| "—".into(), crate::network::primary_rate);
                let sub = label(&self.perf["network"]["sub"])
                    .replace("{rx}", &rx_text)
                    .replace("{tx}", &tx_text);
                let title = self.adapter_title(nic);
                let rx_vals: Vec<_> = history.iter().map(|p| p.rx).collect();
                let tx_vals: Vec<_> = history.iter().map(|p| p.tx).collect();
                let fallback = self.metric(3);
                rows.push(SidebarRow {
                    device: Device::Network(Some(nic.name.clone())),
                    kind: 3,
                    title,
                    model: nic.model.clone(),
                    sub,
                    values: rx_vals,
                    secondary: Some(tx_vals),
                    limit,
                    fallback,
                });
            }
        }
        if h.gpus.is_empty() {
            let m = self.metric(4);
            let sub = format!("{}{}  {}", m.value, m.unit, m.sub);
            rows.push(SidebarRow {
                device: Device::Gpu(None),
                kind: 4,
                title: m.title.clone(),
                model: m.model.clone(),
                sub,
                values: m.values.clone(),
                secondary: None,
                limit: m.limit,
                fallback: m,
            });
        } else {
            let gpu_title = label(&self.common["resource"]["gpu"]);
            for (index, gpu) in h.gpus.iter().enumerate() {
                let mut m = self.metric(4);
                m.title = format!("{gpu_title} {index}");
                m.model = gpu.name.clone();
                let mut parts = vec![
                    gpu.point
                        .util
                        .map_or_else(|| "—".into(), |v| format!("{v:.0}%")),
                ];
                if let Some(t) = gpu.temperature {
                    parts.push(format!("{t:.0} °C"));
                }
                if let Some(w) = gpu.board_power {
                    parts.push(format!("{} W", crate::gpu::watts(w)));
                }
                m.sub = parts.join("  ");
                m.values = self
                    .gpus
                    .get(&gpu.id)
                    .map(|history| history.iter().map(|p| p.util).collect())
                    .unwrap_or_default();
                m.limit = 100.;
                rows.push(SidebarRow {
                    device: Device::Gpu(Some(gpu.id.clone())),
                    kind: 4,
                    title: m.title.clone(),
                    model: m.model.clone(),
                    sub: m.sub.clone(),
                    values: m.values.clone(),
                    secondary: None,
                    limit: m.limit,
                    fallback: m,
                });
            }
        }

        if let Some(npus) = &self.npus {
            for npu in npus.iter() {
                let title = format!("{} ({})", label(&self.perf["npu"]["title"]), npu.node);
                let value = npu
                    .utilization
                    .map_or_else(|| "—".into(), |v| format!("{v:.0}"));
                let frequency = npu
                    .frequency_mhz
                    .map_or_else(|| "—".into(), |v| format!("{v} MHz"));
                let sub = format!("{}  {frequency}", percent(npu.utilization));
                let m = Metric {
                    kind: 4,
                    title,
                    model: npu.name.clone(),
                    value,
                    unit: "%".into(),
                    sub,
                    values: npu.history.clone(),
                    limit: 100.,
                    ceiling_label: None,
                };
                rows.push(SidebarRow {
                    device: Device::Npu(npu.id.clone()),
                    kind: m.kind,
                    title: m.title.clone(),
                    model: m.model.clone(),
                    sub: m.sub.clone(),
                    values: m.values.clone(),
                    secondary: None,
                    limit: m.limit,
                    fallback: m,
                });
            }
        }

        let selected = rows
            .iter()
            .position(|row| row.device == self.device)
            .or_else(|| match &self.device {
                Device::Disk(_) => rows.iter().position(|row| row.kind == 2),
                Device::Network(_) => rows.iter().position(|row| row.kind == 3),
                Device::Gpu(_) => rows
                    .iter()
                    .position(|row| matches!(&row.device, Device::Gpu(_))),
                Device::Npu(_) => rows
                    .iter()
                    .position(|row| matches!(&row.device, Device::Npu(_))),
                _ => None,
            })
            .unwrap_or(0);
        let current = &rows[selected];
        let disk_key = match &current.device {
            Device::Disk(Some(name)) if h.disks.contains_key(name) => Some(name.as_str()),
            _ => None,
        };
        let nic = match &current.device {
            Device::Network(Some(name)) => h.nics.iter().find(|a| a.name == *name),
            _ => None,
        };
        let gpu_selected = match &current.device {
            Device::Gpu(Some(id)) => h.gpus.iter().find(|g| g.id == *id),
            _ => None,
        };
        let npu_selected = match (&current.device, &self.npus) {
            (Device::Npu(id), Some(npus)) => npus.iter().find(|npu| npu.id == *id),
            _ => None,
        };
        let p = super::theme::palette();
        let dark = super::theme::is_dark();
        let active_bg = if dark {
            (p.card << 8) | 0xe6
        } else {
            0xffffffc8
        };
        let hover_bg = if dark {
            (p.surface_hover << 8) | 0xcc
        } else {
            0xffffffbb
        };
        let mut side = column()
            .id("devices")
            .w(super::theme::spx(246.))
            .flex_shrink_0()
            .overflow_y_scroll()
            .gap_1()
            .pr_2()
            .border_r_1()
            .border_color(rgb(p.edge));
        for (index, row) in rows.iter().enumerate() {
            let active = index == selected;
            let target = row.device.clone();
            side = side.child(
                horizontal()
                    .id(("dev", index))
                    .min_h(super::theme::spx(70.))
                    .py(super::theme::spx(4.))
                    .flex_shrink_0()
                    .rounded_md()
                    .border_1()
                    .border_color(rgba(if active { (p.edge << 8) | 0xff } else { 0 }))
                    .when(active, |d| d.bg(rgba(active_bg)))
                    .hover(move |d| d.bg(rgba(hover_bg)))
                    .cursor_pointer()
                    .gap_2()
                    .pr_2()
                    .child(
                        div()
                            .w(super::theme::spx(3.))
                            .h(super::theme::spx(20.))
                            .rounded_full()
                            .when(active, |d| d.bg(rgb(p.blue))),
                    )
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .text_size(super::theme::fpx(11.))
                            .text_color(rgb(p.muted))
                            .child(
                                div()
                                    .text_size(super::theme::fpx(13.))
                                    .text_color(rgb(p.ink))
                                    .truncate()
                                    .child(row.title.clone()),
                            )
                            .child(div().truncate().child(row.model.clone()))
                            .child(div().truncate().child(row.sub.clone())),
                    )
                    .child(
                        div()
                            .w(super::theme::spx(76.))
                            .h(super::theme::spx(40.))
                            .rounded_sm()
                            .border_1()
                            .border_color(rgba(p.colors[row.kind] << 8 | 138))
                            .bg(rgb(p.panel))
                            .child(row.preview()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.device = target.clone();
                        this.revealed_disk = None;
                        this.disk_scroll.set_offset(gpui::point(px(0.), px(0.)));
                        this.memory_hover = None;
                        this.memory_scroll.set_offset(gpui::point(px(0.), px(0.)));
                        this.network_hover = None;
                        this.network_scroll.set_offset(gpui::point(px(0.), px(0.)));
                        this.gpu_ui.clear_transient();
                        this.gpu_ui.scroll.set_offset(gpui::point(px(0.), px(0.)));
                        this.npu_scroll.set_offset(gpui::point(px(0.), px(0.)));
                        cx.notify();
                    })),
            );
        }
        let cpu = &self.perf["cpu"];
        let mut heading = horizontal().gap_2().child(
            div()
                .text_size(super::theme::fpx(25.))
                .line_height(super::theme::fpx(32.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(p.ink))
                .child(current.title.clone()),
        );
        if current.kind <= 1 || disk_key.is_some() || gpu_selected.is_some() {
            // All disks share a tab selection independent of CPU, memory, and GPU.
            let is_disk = disk_key.is_some();
            let is_gpu = gpu_selected.is_some();
            let is_memory = current.kind == 1;
            let active_details = if is_disk {
                self.disk_details
            } else if is_gpu {
                self.gpu_details
            } else if is_memory {
                self.memory_details
            } else {
                self.cpu_details
            };
            let mut tabs = horizontal()
                .ml_1()
                .p(super::theme::spx(2.))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_md()
                .bg(rgba(p.segmented_bg_rgba))
                .text_size(super::theme::fpx(13.));
            for (details, key) in [(false, "overview"), (true, "details")] {
                let is_active = details == active_details;
                tabs = tabs.child(
                    div()
                        .id(key)
                        .cursor_pointer()
                        .py(super::theme::spx(4.))
                        .px(super::theme::spx(8.))
                        .rounded_md()
                        .when(is_active, |d| {
                            d.bg(rgb(p.card))
                                .shadow_sm()
                                .border_1()
                                .border_color(rgb(p.edge))
                                .text_color(rgb(p.ink))
                        })
                        .when(!is_active, |d| d.text_color(rgb(p.muted)))
                        .child(label(&cpu["page"][key]))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if is_disk {
                                this.disk_details = details;
                            } else if is_gpu {
                                this.gpu_details = details;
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
                            this.gpu_ui.clear_transient();
                            this.gpu_ui.scroll.set_offset(gpui::point(px(0.), px(0.)));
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
                        .px(super::theme::spx(8.))
                        .py(super::theme::spx(4.))
                        .cursor_pointer()
                        .hover(move |d| d.bg(rgb(p.surface_hover)))
                        .text_size(super::theme::fpx(18.))
                        .text_color(rgb(p.ink))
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
                .text_size(super::theme::fpx(15.))
                .text_color(rgb(p.muted))
                .child(current.model.clone()),
        );
        let mut body = column()
            .id(if disk_key.is_some() {
                "disk-page"
            } else if nic.is_some() {
                "network-page"
            } else if gpu_selected.is_some() {
                if self.gpu_details {
                    "gpu-details"
                } else {
                    "gpu-overview"
                }
            } else if npu_selected.is_some() {
                "npu-overview"
            } else if current.kind == 1 {
                "memory-page"
            } else if current.kind != 0 {
                "performance"
            } else if self.cpu_details {
                "cpu-details"
            } else {
                "cpu-overview"
            })
            .overflow_y_scroll()
            .when(current.kind == 1, |d| d.track_scroll(&self.memory_scroll))
            .when(disk_key.is_some(), |d| d.track_scroll(&self.disk_scroll))
            .when(nic.is_some(), |d| d.track_scroll(&self.network_scroll))
            .when(npu_selected.is_some(), |d| d.track_scroll(&self.npu_scroll))
            .when(gpu_selected.is_some(), |d| {
                d.track_scroll(&self.gpu_ui.scroll)
            })
            .when(current.kind == 0 && self.cpu_details, |d| {
                d.track_scroll(&self.cpu_ui.scroll)
            })
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(rgba(p.card_subtle_rgba))
            .text_color(rgb(p.ink))
            .rounded_lg()
            .border_1()
            .border_color(rgb(p.edge))
            .p(super::theme::spx(20.))
            .gap(super::theme::spx(16.))
            .child(heading.flex_shrink_0());
        if let Some(key) = disk_key {
            body = body.child(self.disk_page(key, &h.disks[key], window, cx));
        } else if let Some(adapter) = nic {
            body = body.child(self.network_page(adapter, window, cx));
        } else if let Some(gpu) = gpu_selected {
            body = body.child(self.gpu_page(gpu, window, cx));
        } else if let Some(npu) = npu_selected {
            body = body.child(npu_page(npu, self.perf));
        } else if current.kind == 1 {
            body = body.child(if self.memory_details {
                self.memory_details(cx)
            } else {
                self.memory_overview(window, cx)
            });
        } else if current.kind == 0 {
            body = body
                .when(self.rapl_setup != crate::rapl::Setup::Hidden, |d| {
                    d.child(self.rapl_setup_banner(cx))
                })
                .child(if self.cpu_details {
                    self.cpu_details()
                } else {
                    self.cpu_overview(cx, window)
                });
        } else {
            let m = &current.fallback;
            body = body
                .child(
                    div()
                        .relative()
                        .h(super::theme::spx(240.))
                        .flex_shrink_0()
                        .border_1()
                        .border_color(rgb(p.edge))
                        .bg(rgb(p.panel))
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
                        .text_size(super::theme::fpx(22.))
                        .child(format!("{} {}", m.value, m.unit)),
                )
                .child(m.sub.clone());
        }
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .gap(super::theme::spx(14.))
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
                        d.child(super::columns::scroll_indicator_with_id(
                            "disk-scrollbar",
                            self.disk_scroll.clone(),
                        ))
                    })
                    .when(nic.is_some(), |d| {
                        d.child(super::columns::scroll_indicator_with_id(
                            "network-scrollbar",
                            self.network_scroll.clone(),
                        ))
                    })
                    .when(gpu_selected.is_some(), |d| {
                        d.child(super::columns::scroll_indicator_with_id(
                            "gpu-scrollbar",
                            self.gpu_ui.scroll.clone(),
                        ))
                    })
                    .when(npu_selected.is_some(), |d| {
                        d.child(super::columns::scroll_indicator_with_id(
                            "npu-scrollbar",
                            self.npu_scroll.clone(),
                        ))
                    })
                    .when(current.kind == 1, |d| {
                        d.child(super::columns::scroll_indicator_with_id(
                            "memory-scrollbar",
                            self.memory_scroll.clone(),
                        ))
                    })
                    .when(current.kind == 0 && self.cpu_details, |d| {
                        d.child(super::columns::scroll_indicator_with_id(
                            "cpu-scrollbar",
                            self.cpu_ui.scroll.clone(),
                        ))
                    }),
            )
    }
}

fn npu_page(npu: &crate::npu::Npu, perf: &serde_json::Value) -> gpui::Div {
    use super::gpu_page::{kpi, spec_pair};
    let p = super::theme::palette();
    let n = &perf["npu"];
    let readings = |value: Option<u64>| value.map_or_else(|| "—".into(), |v| v.to_string());
    let text_value = |value: Option<&str>| {
        div()
            .child(value.unwrap_or("—").to_owned())
            .into_any_element()
    };

    let utilization_chart = column()
        .gap_1()
        .flex_shrink_0()
        .text_size(super::theme::fpx(12.))
        .text_color(rgb(p.muted))
        .child(
            horizontal()
                .justify_between()
                .child(label(&n["utilization"]))
                .child("100%"),
        )
        .child(
            div()
                .h(super::theme::spx(220.))
                .flex_shrink_0()
                .rounded_sm()
                .border_1()
                .border_color(rgb(p.edge))
                .bg(rgb(p.panel))
                .child(chart(npu.history.clone(), p.colors[4], 100., true)),
        )
        .child(
            horizontal()
                .justify_between()
                .child(label(&n["recentSamples"]))
                .child(label(&perf["chart"]["latest"])),
        );

    column()
        .flex_shrink_0()
        .gap(super::theme::spx(16.))
        .child(utilization_chart)
        .child(
            horizontal()
                .gap_3()
                .child(kpi(
                    label(&n["utilization"]),
                    percent(npu.utilization),
                    "",
                    None,
                ))
                .child(kpi(
                    label(&n["currentFrequency"]),
                    readings(npu.frequency_mhz),
                    if npu.frequency_mhz.is_some() {
                        "MHz"
                    } else {
                        ""
                    },
                    None,
                )),
        )
        .child(
            horizontal()
                .gap_3()
                .child(kpi(
                    label(&n["maxFrequency"]),
                    readings(npu.max_frequency_mhz),
                    if npu.max_frequency_mhz.is_some() {
                        "MHz"
                    } else {
                        ""
                    },
                    None,
                ))
                .child(kpi(
                    label(&n["allocatedMemory"]),
                    npu.memory_bytes.map_or_else(
                        || "—".into(),
                        |bytes| crate::units::format_bytes(bytes as f64),
                    ),
                    "",
                    None,
                )),
        )
        .child(
            column()
                .gap_1()
                .child(spec_pair(
                    label(&n["driver"]),
                    text_value(Some(&npu.driver)),
                ))
                .child(spec_pair(
                    label(&n["pciSlot"]),
                    text_value(npu.pci_slot.as_deref()),
                ))
                .child(spec_pair(
                    label(&n["pciId"]),
                    text_value(npu.pci_id.as_deref()),
                ))
                .child(spec_pair(
                    label(&n["powerState"]),
                    text_value(npu.power_state.as_deref()),
                ))
                .child(spec_pair(
                    label(&n["schedMode"]),
                    text_value(npu.sched_mode.as_deref()),
                )),
        )
}

impl Metric {
    fn bandwidth(&mut self) {
        if self.kind == 3 {
            let rate_now = self
                .values
                .last()
                .copied()
                .flatten()
                .map_or_else(|| "—".into(), crate::network::primary_rate);
            let (n, u) = rate_now.split_once(' ').unwrap_or(("—", ""));
            self.value = n.to_owned();
            self.unit = u.to_owned();
            let peak = self
                .values
                .iter()
                .flatten()
                .copied()
                .fold(0.0_f64, f64::max);
            let (limit, ceiling) = crate::network::scale_ceiling(peak);
            self.limit = limit;
            self.ceiling_label = Some(ceiling);
            return;
        }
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

#[cfg(test)]
mod npu_tests {
    use super::*;

    struct NpuProbe {
        npu: crate::npu::Npu,
        renders: usize,
    }

    impl Render for NpuProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.renders += 1;
            npu_page(&self.npu, crate::i18n::value(LocaleFile::Performance))
        }
    }

    #[test]
    fn npu_overview_renders_loaded_and_unavailable_readings() {
        let mut app = gpui::TestApp::new();
        let mut window = app.open_window(|_, _| NpuProbe {
            npu: crate::npu::Npu {
                id: "test".into(),
                node: "accel0".into(),
                name: "Example Intel NPU".into(),
                driver: "intel_vpu".into(),
                pci_id: Some("8086:7D1D".into()),
                pci_slot: Some("0000:00:0b.0".into()),
                utilization: Some(25.),
                frequency_mhz: Some(700),
                max_frequency_mhz: Some(1600),
                memory_bytes: Some(616_271_872),
                power_state: Some("D0".into()),
                sched_mode: Some("HW".into()),
                history: vec![None, Some(0.), Some(25.)],
            },
            renders: 0,
        });

        window.draw();
        let before = window.read(|view, _| view.renders);
        assert!(before > 0);
        window.update(|view, _, cx| {
            view.npu.utilization = None;
            view.npu.frequency_mhz = None;
            view.npu.max_frequency_mhz = None;
            view.npu.memory_bytes = None;
            view.npu.power_state = None;
            view.npu.sched_mode = None;
            view.npu.history.push(None);
            cx.notify();
        });
        window.draw();
        window.read(|view, _| assert!(view.renders > before));
        drop(window);
        app.update(|cx| cx.shutdown());
    }
}
