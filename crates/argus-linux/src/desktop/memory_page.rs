use super::*;
use crate::memory::inventory;
use gpui::{Bounds, Pixels, pattern_slash, relative, rgba};
use std::{cell::Cell, rc::Rc};

const PURPLE: u32 = 0x7658ff;
const OUTLINE: u32 = 0xb6abff;
const WARN: u32 = 0xc36b0b;
const WARN_BG: u32 = 0xfef5e7;
const WARN_EDGE: u32 = 0xf3d4a0;
const PARTS: [u32; 5] = [0xa99bef, 0x927fff, 0x775df7, 0xdddafa, 0xf8faff];

struct CrcTip(String);
impl gpui::Render for CrcTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(320.))
            .px(px(10.))
            .py(px(6.))
            .rounded_md()
            .border_1()
            .border_color(rgb(WARN_EDGE))
            .bg(rgb(0xfffcf7))
            .text_size(px(12.))
            .text_color(rgb(INK))
            .child(self.0.clone())
    }
}

fn size(kib: u64) -> String {
    match kib {
        0 => "0 MiB".into(),
        1..1024 => format!("{kib} KiB"),
        1024..1048576 => format!("{:.1} MiB", kib as f64 / 1024.),
        _ => format!("{:.1} GiB", kib as f64 / 1048576.),
    }
}
fn nonempty(v: &str) -> String {
    if v.is_empty() {
        "—".into()
    } else {
        v.to_owned()
    }
}
fn pair(k: String, v: String) -> gpui::Div {
    horizontal()
        .min_h(px(24.))
        .text_size(px(12.))
        .child(
            div()
                .w(px(150.))
                .flex_shrink_0()
                .text_color(rgb(MUTED))
                .child(k),
        )
        .child(div().flex_1().min_w_0().child(nonempty(&v)))
}
fn pair_muted(k: String, v: String) -> gpui::Div {
    horizontal()
        .min_h(px(22.))
        .text_size(px(12.))
        .text_color(rgb(MUTED))
        .child(div().w(px(150.)).flex_shrink_0().child(k))
        .child(div().flex_1().min_w_0().child(v))
}
fn reading(k: String, v: String) -> gpui::Div {
    column()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(k))
        .child(div().text_size(px(18.)).line_height(px(24.)).child(v))
}
fn block(title: String) -> gpui::Div {
    column()
        .flex_shrink_0()
        .bg(rgba(0xffffff88))
        .rounded_lg()
        .border_1()
        .border_color(rgb(EDGE))
        .p_4()
        .gap_3()
        .child(title)
}
impl Monitor {
    fn memory_plot(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let area = bounds.clone();
        let mut graph = div()
            .id("memory-history")
            .relative()
            .flex_1()
            .min_h_0()
            .rounded_sm()
            .border_1()
            .border_color(rgb(OUTLINE))
            .bg(rgb(0xf9f9fb))
            .on_mouse_move(
                cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                    let b = area.get();
                    if b.size.width <= px(0.) {
                        return;
                    }
                    let slot = (((event.position.x - b.origin.x) / b.size.width) * 59.)
                        .round()
                        .clamp(0., 59.) as usize;
                    if this.memory_hover != Some(slot) {
                        this.memory_hover = Some(slot);
                        cx.notify();
                    }
                }),
            )
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over {
                    this.memory_hover = None;
                    cx.notify();
                }
            }))
            .child(
                gpui::canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(chart(
                self.history.iter().map(|v| v[1]).collect(),
                PURPLE,
                100.,
                true,
            ));
        if let Some(slot) = self.memory_hover
            && let Some(index) = slot.checked_sub(60 - self.history.len())
            && let Some(value) = self.history.get(index).and_then(|v| v[1])
        {
            let x = slot as f32 / 59.;
            let used = (self.sample.capacity as f64 * value / 100.).round() as u64;
            let ago = label(&self.perf["chart"]["ago"]).replace(
                "{seconds}",
                &((59 - slot) as u64 * self.interval).to_string(),
            );
            graph = graph
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(relative(x))
                        .w(px(1.))
                        .bg(rgb(0xb0b3bd)),
                )
                .child(
                    div()
                        .absolute()
                        .left(relative(x))
                        .top(relative(1. - value as f32 / 100.))
                        .ml(px(-4.))
                        .mt(px(-4.))
                        .size(px(8.))
                        .bg(rgb(PURPLE))
                        .border_1()
                        .border_color(rgb(0xffffff))
                        .rounded_full(),
                )
                .child(
                    column()
                        .absolute()
                        .left(relative(x))
                        .ml(px(if x > 0.78 { -112. } else { 10. }))
                        .top(px(6.))
                        .w(px(100.))
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(0xd7d9e0))
                        .bg(rgb(0xfafafd))
                        .p_2()
                        .text_size(px(11.))
                        .text_color(rgb(MUTED))
                        .child(ago)
                        .child(
                            horizontal()
                                .justify_between()
                                .child(div().text_color(rgb(PURPLE)).child("━━"))
                                .child(div().text_color(rgb(INK)).child(size(used))),
                        ),
                );
        }
        graph
    }
    fn composition(&self) -> gpui::Div {
        let t = &self.perf["memory"];
        let parts = self.sample.memory.parts;
        let total = self.sample.capacity.max(1) as f32;
        let mut bar = div()
            .flex()
            .w_full()
            .h(px(28.))
            .rounded_sm()
            .border_1()
            .border_color(rgb(OUTLINE))
            .overflow_hidden();
        let mut legend = horizontal()
            .flex_wrap()
            .gap_x_4()
            .gap_y_1()
            .text_size(px(11.))
            .text_color(rgb(MUTED));
        for (i, key) in [
            "legendInUse",
            "legendCompressed",
            "legendModified",
            "legendStandby",
            "legendFree",
        ]
        .into_iter()
        .enumerate()
        {
            let swatch = || {
                div()
                    .when(i == 1, |d| d.bg(pattern_slash(rgb(PARTS[i]), 2., 4.)))
                    .when(i != 1, |d| d.bg(rgb(PARTS[i])))
            };
            if parts[i] > 0 {
                bar = bar.child(swatch().h_full().w(relative(parts[i] as f32 / total)));
            }
            legend = legend.child(
                horizontal()
                    .gap_1()
                    .child(
                        swatch()
                            .size(px(10.))
                            .rounded_sm()
                            .when(i == 4, |d| d.border_1().border_color(rgb(0xcbd2df))),
                    )
                    .child(label(&t[key]).replace("{value}", &size(parts[i]))),
            );
        }
        column().gap_1().child(bar).child(legend)
    }
    pub(super) fn memory_overview(&self, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let s = &self.sample;
        let m = &s.memory;
        let t = &self.perf["memory"];
        let info = inventory();
        let narrow = window.viewport_size().width < px(1200.);
        let graph = column()
            .h(px(
                (f32::from(window.viewport_size().height) - 406.).max(190.)
            ))
            .text_color(rgb(MUTED))
            .text_size(px(11.))
            .child(
                horizontal()
                    .justify_between()
                    .child(label(&t["usage"]))
                    .child(size(s.capacity)),
            )
            .child(self.memory_plot(cx))
            .child(horizontal().justify_between().child(self.span()).child("0"));
        let committed = m
            .committed
            .zip(m.limit)
            .map(|(a, b)| {
                format!(
                    "{:.1} / {:.1} GiB",
                    a as f64 / 1048576.,
                    b as f64 / 1048576.
                )
            })
            .unwrap_or("—".into());
        let stats = column()
            .when(!narrow, |d| d.w(relative(0.52)))
            .gap_4()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(reading(
                        label(&t["inUseCompressed"]),
                        format!("{} ({})", size(s.memory_kib), size(m.parts[1])),
                    ))
                    .child(reading(label(&t["available"]), size(m.available)))
                    .child(reading(label(&t["committed"]), committed)),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(reading(label(&t["cached"]), size(m.cached)))
                    .child(reading("SReclaimable".into(), size(m.reclaim)))
                    .child(reading("SUnreclaim".into(), size(m.unreclaim))),
            );
        let slots = if info.slots.is_empty() {
            "—".into()
        } else {
            format!("{} / {}", info.count, info.slots.len())
        };
        let specs = column()
            .when(!narrow, |d| d.flex_1())
            .child(pair(label(&t["configured"]), info.speed.clone()))
            .child(pair(label(&t["slotsUsed"]), slots))
            .child(pair(label(&t["formFactor"]), info.form.clone()))
            .child(pair(label(&t["type"]), info.kind.clone()))
            .child(pair(
                format!("{} − MemTotal", label(&t["installed"])),
                info.installed
                    .checked_sub(s.capacity)
                    .map(size)
                    .unwrap_or_default(),
            ));
        column()
            .flex_shrink_0()
            .gap_4()
            .child(graph)
            .child(self.composition())
            .child(
                div()
                    .flex()
                    .gap_4()
                    .when(narrow, |d| d.flex_col())
                    .child(stats)
                    .child(specs),
            )
    }
    pub(super) fn memory_details(&self, cx: &mut Context<Self>) -> gpui::Div {
        let t = &self.perf["memory"];
        let info = inventory();
        let m = &self.sample.memory;
        let has_empty = info.slots.len() > info.count && info.count > 0;
        let show_all = self.memory_all_slots || info.count == 0;
        let mut slots_header = horizontal().justify_between().child(label(&t["slots"]));
        if has_empty {
            let mut toggle = horizontal()
                .p(px(2.))
                .border_1()
                .border_color(rgb(EDGE))
                .rounded_md()
                .bg(rgba(0xf9f9f999))
                .text_size(px(12.));
            for (all, key) in [(false, "installed"), (true, "all")] {
                let active = self.memory_all_slots == all;
                toggle = toggle.child(
                    div()
                        .id(("memory-slots-filter", usize::from(all)))
                        .cursor_pointer()
                        .px_2()
                        .py(px(2.))
                        .rounded_sm()
                        .when(active, |d| {
                            d.bg(rgb(0xffffff))
                                .shadow_sm()
                                .border_1()
                                .border_color(rgb(EDGE))
                                .text_color(rgb(INK))
                        })
                        .when(!active, |d| d.text_color(rgb(MUTED)))
                        .child(label(&t[key]))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.memory_all_slots = all;
                            cx.notify();
                        })),
                );
            }
            slots_header = slots_header.child(
                horizontal()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED))
                            .child(format!("{} / {}", info.count, info.slots.len())),
                    )
                    .child(toggle),
            );
        }
        let mut slots = column()
            .flex_shrink_0()
            .bg(rgba(0xffffff88))
            .rounded_lg()
            .border_1()
            .border_color(rgb(EDGE))
            .p_4()
            .gap_3()
            .child(slots_header);
        let configured_rates: std::collections::BTreeSet<u32> = info
            .slots
            .values()
            .filter(|s| s.size > 0)
            .filter_map(|s| s.configured)
            .collect();
        let configured_summary = if configured_rates.len() == 1 {
            crate::dram::clock(*configured_rates.iter().next().unwrap())
        } else {
            info.speed.clone()
        };
        let shared_timing = crate::dram::uniform_timing(&info.timings);
        let mut current = block(label(&t["configuredProfile"]))
            .child(pair(label(&t["configured"]), configured_summary));
        if info.timings.is_empty() {
            current = current.child(pair(label(&t["timings"]), label(&t["noTiming"])));
        } else {
            current = current.child(pair_muted(
                label(&t["timings"]),
                label(&t["timingOrder"]).replace("{order}", "tCL - tRCDRD - tRP - tRAS"),
            ));
            for channel in &info.timings {
                current = current.child(pair(channel.channel.clone(), channel.detail()));
            }
        }
        if info.slots.is_empty() {
            slots = slots.child(label(&t["noModules"]));
        }
        for (id, slot) in info.slots.iter().filter(|(_, s)| show_all || s.size > 0) {
            let mut item = column()
                .border_t_1()
                .border_color(rgb(EDGE))
                .pt_2()
                .gap_1()
                .child(
                    horizontal()
                        .justify_between()
                        .child(format!(
                            "{}    {}    {}",
                            label(&t["slot"]).replace("{index}", &(id + 1).to_string()),
                            slot.bank,
                            slot.location
                        ))
                        .child(
                            div()
                                .text_color(rgb(if slot.size > 0 { PURPLE } else { MUTED }))
                                .child(if slot.size > 0 {
                                    format!("{}  {}", size(slot.size), slot.kind)
                                } else {
                                    label(&t["empty"])
                                }),
                        ),
                );
            if slot.size > 0 {
                item = item.child(pair(label(&self.perf["disk"]["model"]), slot.part.clone()));
                if slot.profiles.is_empty() {
                    item = item.child(pair("SPD".into(), label(&t["spdMissing"])));
                } else {
                    item = item.child(pair_muted(
                        label(&t["spdLegend"]),
                        label(&t["spdLegendValue"]),
                    ));
                    for (idx, profile) in slot.profiles.iter().enumerate() {
                        let mut value = horizontal()
                            .flex_1()
                            .min_w_0()
                            .flex_wrap()
                            .gap_2()
                            .child(div().child(nonempty(&profile.summary)));
                        let mut crc_detail = None;
                        if let Some(crc) = &profile.crc_mismatch {
                            let detail = label(&t["crcMismatchDetail"])
                                .replace("{computed}", &format!("{:04X}", crc.computed))
                                .replace("{stored}", &format!("{:04X}", crc.stored));
                            let tip = detail.clone();
                            let key = (*id, idx);
                            let badge = div()
                                .id(("spd-crc", id * 16 + idx))
                                .cursor_pointer()
                                .px(px(6.))
                                .py(px(1.))
                                .rounded_sm()
                                .border_1()
                                .border_color(rgb(WARN_EDGE))
                                .bg(rgb(WARN_BG))
                                .text_color(rgb(WARN))
                                .child(format!("⚠ {}", label(&t["crcMismatch"])))
                                .tooltip(move |_, cx| cx.new(|_| CrcTip(tip.clone())).into())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.memory_crc_open = if this.memory_crc_open == Some(key) {
                                        None
                                    } else {
                                        Some(key)
                                    };
                                    cx.notify();
                                }));
                            value = value.child(badge);
                            if self.memory_crc_open == Some(key) {
                                crc_detail = Some(detail);
                            }
                        }
                        item = item.child(
                            horizontal()
                                .min_h(px(24.))
                                .text_size(px(12.))
                                .child(
                                    div()
                                        .w(px(150.))
                                        .flex_shrink_0()
                                        .text_color(rgb(MUTED))
                                        .child(profile.name.clone()),
                                )
                                .child(value),
                        );
                        if let Some(detail) = crc_detail {
                            item = item.child(
                                horizontal()
                                    .text_size(px(12.))
                                    .child(div().w(px(150.)).flex_shrink_0())
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .px(px(10.))
                                            .py(px(6.))
                                            .rounded_md()
                                            .border_1()
                                            .border_color(rgb(WARN_EDGE))
                                            .bg(rgb(WARN_BG))
                                            .text_color(rgb(WARN))
                                            .child(detail),
                                    ),
                            );
                        }
                    }
                }
                if !slot.profiles.iter().any(|p| p.name.contains("XMP"))
                    && let Some(rated) = &slot.rated
                {
                    item =
                        item.child(pair(label(&t["rated"]), rated.clone()).text_color(rgb(PURPLE)));
                }
                let (active_value, active_source) = match (
                    slot.configured.map(crate::dram::clock),
                    shared_timing.as_deref(),
                ) {
                    (Some(clock), Some(timing)) => {
                        (format!("{clock}  ·  {timing}"), Some("BIOS · UMC"))
                    }
                    (Some(clock), None) => (clock, Some("BIOS")),
                    (None, Some(timing)) => (timing.to_owned(), Some("UMC")),
                    (None, None) => (String::new(), None),
                };
                item = item.child(
                    horizontal()
                        .mx(px(-9.))
                        .my(px(2.))
                        .px(px(8.))
                        .py(px(3.))
                        .min_h(px(26.))
                        .rounded_md()
                        .border_1()
                        .border_color(rgba(0x7658ff28))
                        .bg(rgba(0x7658ff0c))
                        .text_size(px(12.))
                        .child(
                            div()
                                .w(px(150.))
                                .flex_shrink_0()
                                .text_color(rgb(PURPLE))
                                .child(label(&t["activeConfig"])),
                        )
                        .child(div().flex_1().min_w_0().child(nonempty(&active_value)))
                        .when_some(active_source, |d, source| {
                            d.child(
                                div()
                                    .flex_shrink_0()
                                    .ml_2()
                                    .text_color(rgb(MUTED))
                                    .child(source),
                            )
                        }),
                );
                item = item.child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            column()
                                .flex_1()
                                .child(pair(label(&t["firmwareSpeed"]), slot.maximum.clone()))
                                .child(pair(label(&t["formFactor"]), slot.form.clone())),
                        )
                        .child(
                            column()
                                .flex_1()
                                .child(pair(label(&t["ranks"]), slot.rank.clone()))
                                .child(pair(
                                    label(&t["widths"]),
                                    if slot.width.is_empty() {
                                        String::new()
                                    } else {
                                        format!(
                                            "{} / {} bit",
                                            slot.width,
                                            nonempty(&slot.total_width)
                                        )
                                    },
                                )),
                        ),
                );
            }
            slots = slots.child(item);
        }
        let mut counters = block("/proc/meminfo".into());
        for (key, value) in [
            ("MemTotal", self.sample.capacity),
            ("MemAvailable", m.available),
            ("MemFree", m.parts[4]),
            ("Dirty + Writeback", m.parts[2]),
            ("Cached", m.cached),
            ("SReclaimable", m.reclaim),
            ("SUnreclaim", m.unreclaim),
            ("SwapTotal", m.swap),
            ("SwapFree", m.swap_free),
            ("Zswap", m.parts[1]),
        ] {
            counters = counters.child(pair(key.into(), size(value)));
        }
        column()
            .flex_shrink_0()
            .gap_3()
            .child(current)
            .child(slots)
            .child(counters)
    }
}
