use super::*;
use crate::{
    chart::chart_line,
    network::{
        Adapter, Point, byte_rate, link_speed, link_speed_per_direction, rate_pair, scale_ceiling,
    },
};
use gpui::{Bounds, ClipboardItem, Pixels, relative};
use std::{cell::Cell, rc::Rc, time::Duration};

const SHOWN_ADDRESSES: usize = 3;

struct CopyTip(String);
impl gpui::Render for CopyTip {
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

fn swatch(dashed: bool, color: u32) -> gpui::Div {
    if dashed {
        horizontal()
            .w(super::theme::spx(12.))
            .gap(super::theme::spx(2.))
            .child(
                div()
                    .w(super::theme::spx(5.))
                    .h(super::theme::spx(2.))
                    .rounded_full()
                    .bg(rgb(color)),
            )
            .child(
                div()
                    .w(super::theme::spx(5.))
                    .h(super::theme::spx(2.))
                    .rounded_full()
                    .bg(rgb(color)),
            )
    } else {
        horizontal().w(super::theme::spx(12.)).child(
            div()
                .w(super::theme::spx(12.))
                .h(super::theme::spx(2.))
                .rounded_full()
                .bg(rgb(color)),
        )
    }
}

fn split_rate(value: Option<f64>) -> (String, String, Option<String>) {
    let Some(bytes) = value else {
        return ("—".into(), String::new(), None);
    };
    let (primary, secondary) = rate_pair(bytes);
    let (number, unit) = primary.split_once(' ').unwrap_or((&primary, ""));
    (number.to_owned(), unit.to_owned(), Some(secondary))
}

fn rate_stat(name: String, value: Option<f64>) -> gpui::Div {
    let p = super::theme::palette();
    let (number, unit, alt) = split_rate(value);
    column()
        .w(super::theme::spx(136.))
        .gap(super::theme::spx(2.))
        .child(
            div()
                .text_size(super::theme::fpx(12.))
                .text_color(rgb(p.muted))
                .child(name),
        )
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(super::theme::spx(3.))
                .child(
                    div()
                        .text_size(super::theme::fpx(22.))
                        .line_height(super::theme::fpx(28.))
                        .text_color(rgb(p.ink))
                        .child(number),
                )
                .when(!unit.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(super::theme::fpx(12.))
                            .text_color(rgb(p.muted))
                            .child(unit),
                    )
                }),
        )
        .when_some(alt, |d, note| {
            d.child(
                div()
                    .text_size(super::theme::fpx(11.))
                    .text_color(rgb(p.subtle))
                    .child(note),
            )
        })
}

fn spec_row(name: String, value: gpui::AnyElement) -> gpui::Div {
    let p = super::theme::palette();
    div()
        .flex()
        .items_start()
        .min_h(super::theme::spx(24.))
        .text_size(super::theme::fpx(12.))
        .text_color(rgb(p.ink))
        .gap_3()
        .child(
            div()
                .w(super::theme::spx(100.))
                .flex_shrink_0()
                .text_color(rgb(p.muted))
                .whitespace_nowrap()
                .child(name),
        )
        .child(div().flex_1().min_w_0().child(value))
}

impl Monitor {
    pub(super) fn adapter_title(&self, adapter: &Adapter) -> String {
        let same_kind = self
            .sample
            .hw
            .nics
            .iter()
            .filter(|a| a.kind == adapter.kind)
            .count();
        match adapter.kind {
            "ethernet" | "wifi" => {
                let base = label(&self.perf["network"]["kind"][adapter.kind]);
                if same_kind > 1 {
                    format!("{base} ({})", adapter.name)
                } else {
                    base
                }
            }
            _ => adapter.name.clone(),
        }
    }

    pub(super) fn network_history(&self, name: &str) -> &[Point] {
        self.nics
            .get(name)
            .map(|(_, history)| history.as_slice())
            .unwrap_or_default()
    }

    pub(super) fn network_ceiling(history: &[Point]) -> (f64, String) {
        let peak = history
            .iter()
            .flat_map(|p| [p.rx, p.tx])
            .flatten()
            .fold(0.0_f64, f64::max);
        scale_ceiling(peak)
    }

    fn format_with_alt(&self, value: Option<f64>) -> String {
        let Some(bytes) = value else {
            return "—".into();
        };
        let (primary, secondary) = rate_pair(bytes);
        label(&self.perf["withAlt"])
            .replace("{value}", &primary)
            .replace("{alt}", &secondary)
    }

    fn copyable_address(
        &self,
        id: String,
        address: String,
        tip: String,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = super::theme::palette();
        let green = p.colors[3];
        let copied = self.network_copied.as_deref() == Some(id.as_str());
        let value = address.clone();
        let copy_id = id.clone();
        horizontal()
            .gap(super::theme::spx(6.))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_family(super::theme::mono_font())
                    .text_color(rgb(p.ink))
                    .child(address),
            )
            .child(
                horizontal()
                    .id(gpui::SharedString::from(id))
                    .justify_center()
                    .size(super::theme::spx(20.))
                    .my(super::theme::spx(-2.))
                    .flex_shrink_0()
                    .rounded_sm()
                    .cursor_pointer()
                    .text_color(rgb(if copied { green } else { p.muted }))
                    .hover(move |d| d.bg(rgb(p.surface_hover)).text_color(rgb(p.ink)))
                    .tooltip(move |_, cx| cx.new(|_| CopyTip(tip.clone())).into())
                    .child(if copied {
                        div()
                            .text_size(super::theme::fpx(12.))
                            .text_color(rgb(green))
                            .child("✓")
                            .into_any_element()
                    } else {
                        super::surface::glyph("copy", 12. * super::theme::ui_scale())
                            .text_color(rgb(p.muted))
                            .into_any_element()
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                        this.network_copied = Some(copy_id.clone());
                        cx.notify();
                        let key = copy_id.clone();
                        cx.spawn(async move |view, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(1500))
                                .await;
                            let _ = view.update(cx, |this, cx| {
                                if this.network_copied.as_deref() == Some(key.as_str()) {
                                    this.network_copied = None;
                                    cx.notify();
                                }
                            });
                        })
                        .detach();
                    })),
            )
            .into_any_element()
    }

    fn addresses_view(
        &self,
        id: String,
        list: &[String],
        copy_tip: String,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = super::theme::palette();
        if list.is_empty() {
            return div().child("—").into_any_element();
        }
        let t = &self.perf["network"];
        let expanded = self.network_expanded.contains(&id);
        let shown = if expanded {
            list.len()
        } else {
            list.len().min(SHOWN_ADDRESSES)
        };
        let toggle_key = id.clone();
        column()
            .gap(super::theme::spx(2.))
            .children(list.iter().take(shown).enumerate().map(|(index, addr)| {
                self.copyable_address(
                    format!("{id}-copy-{index}"),
                    addr.clone(),
                    copy_tip.clone(),
                    cx,
                )
            }))
            .when(list.len() > SHOWN_ADDRESSES, |d| {
                d.child(
                    div()
                        .id(gpui::SharedString::from(format!("{id}-toggle")))
                        .mt(super::theme::spx(2.))
                        .text_size(super::theme::fpx(12.))
                        .text_color(rgb(p.blue))
                        .cursor_pointer()
                        .child(if expanded {
                            format!("{} ⌃", label(&t["showFewer"]))
                        } else {
                            format!(
                                "{} ⌄",
                                label(&t["showAll"]).replace("{count}", &list.len().to_string())
                            )
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.network_expanded.insert(toggle_key.clone()) {
                                this.network_expanded.remove(&toggle_key);
                            }
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }

    fn network_plot(
        &self,
        history: &[Point],
        limit: f64,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = super::theme::palette();
        let dark = super::theme::is_dark();
        let green = p.colors[3];
        let outline = if dark { 0x285b43 } else { 0x89d1a9 };
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let area = bounds.clone();
        let rx_values: Vec<Option<f64>> = history.iter().map(|p| p.rx).collect();
        let tx_values: Vec<Option<f64>> = history.iter().map(|p| p.tx).collect();
        let mut graph = div()
            .id("network-throughput-plot")
            .relative()
            .flex_1()
            .min_h_0()
            .rounded_sm()
            .border_1()
            .border_color(rgb(outline))
            .bg(rgb(p.panel))
            .on_mouse_move(
                cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                    let b = area.get();
                    if b.size.width <= px(0.) {
                        return;
                    }
                    let slot = (((event.position.x - b.origin.x) / b.size.width) * 59.)
                        .round()
                        .clamp(0., 59.) as usize;
                    if this.network_hover != Some(slot) {
                        this.network_hover = Some(slot);
                        cx.notify();
                    }
                }),
            )
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over && this.network_hover.is_some() {
                    this.network_hover = None;
                    cx.notify();
                }
            }))
            .child(
                gpui::canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(chart_line(rx_values, green, limit, true, false, true))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(chart_line(tx_values, green, limit, false, true, false)),
            );

        if let Some(slot) = self.network_hover
            && let Some(index) = slot.checked_sub(60 - history.len())
            && let Some(point) = history.get(index)
            && (point.rx.is_some() || point.tx.is_some())
        {
            let x = slot as f32 / 59.;
            let t = &self.perf["network"];
            let ago = if slot == 59 {
                label(&self.perf["chart"]["latest"])
            } else {
                label(&self.perf["chart"]["ago"]).replace(
                    "{seconds}",
                    &crate::units::format_interval_seconds((59 - slot) as u64 * self.interval_ms),
                )
            };
            graph = graph.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(x))
                    .w(px(1.))
                    .bg(rgb(p.edge_strong)),
            );
            for value in [point.rx, point.tx].into_iter().flatten() {
                let y = 1. - (value / limit).clamp(0., 1.) as f32;
                graph = graph.child(
                    div()
                        .absolute()
                        .left(relative(x))
                        .top(relative(y))
                        .ml(super::theme::spx(-3.5))
                        .mt(super::theme::spx(-3.5))
                        .size(super::theme::spx(7.))
                        .rounded_full()
                        .bg(rgb(green))
                        .border_1()
                        .border_color(rgb(p.card)),
                );
            }
            graph = graph.child(
                column()
                    .absolute()
                    .left(relative(x))
                    .ml(super::theme::spx(if x > 0.72 { -228. } else { 10. }))
                    .top(super::theme::spx(8.))
                    .w(super::theme::spx(218.))
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(p.edge))
                    .bg(rgb(p.menu_bg))
                    .px(super::theme::spx(10.))
                    .py(super::theme::spx(7.))
                    .gap(super::theme::spx(3.))
                    .text_size(super::theme::fpx(11.))
                    .text_color(rgb(p.muted))
                    .child(ago)
                    .child(
                        horizontal()
                            .gap_2()
                            .child(swatch(false, green))
                            .child(label(&t["receive"]))
                            .child(div().flex_1())
                            .child(
                                div()
                                    .text_color(rgb(p.ink))
                                    .whitespace_nowrap()
                                    .child(self.format_with_alt(point.rx)),
                            ),
                    )
                    .child(
                        horizontal()
                            .gap_2()
                            .child(swatch(true, green))
                            .child(label(&t["send"]))
                            .child(div().flex_1())
                            .child(
                                div()
                                    .text_color(rgb(p.ink))
                                    .whitespace_nowrap()
                                    .child(self.format_with_alt(point.tx)),
                            ),
                    ),
            );
        }
        graph
    }

    pub(super) fn network_page(
        &self,
        adapter: &Adapter,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = super::theme::palette();
        let green = p.colors[3];
        let t = &self.perf["network"];
        let history = self.network_history(&adapter.name);
        let (limit, ceiling_label) = Self::network_ceiling(history);
        let narrow = window.viewport_size().width < px(920.);
        let plot_height = (f32::from(window.viewport_size().height) - 356.).max(220.);

        let graph = column()
            .h(px(plot_height))
            .flex_shrink_0()
            .gap(super::theme::spx(4.))
            .text_size(super::theme::fpx(11.))
            .text_color(rgb(p.muted))
            .child(
                horizontal()
                    .justify_between()
                    .child(label(&t["throughput"]))
                    .child(ceiling_label),
            )
            .child(self.network_plot(history, limit, cx))
            .child(horizontal().justify_between().child(self.span()).child("0"))
            .child(
                horizontal()
                    .mt(super::theme::spx(2.))
                    .gap_4()
                    .child(
                        horizontal()
                            .gap(super::theme::spx(6.))
                            .child(swatch(false, green))
                            .child(label(&t["receive"])),
                    )
                    .child(
                        horizontal()
                            .gap(super::theme::spx(6.))
                            .child(swatch(true, green))
                            .child(label(&t["send"])),
                    ),
            );

        let stats = div()
            .flex()
            .flex_wrap()
            .gap_x(super::theme::spx(20.))
            .gap_y_4()
            .when(!narrow, |d| d.w(relative(0.47)))
            .child(rate_stat(label(&t["receive"]), adapter.point.rx))
            .child(rate_stat(label(&t["send"]), adapter.point.tx));

        let speed_text = |bps: u64| -> String {
            if bps > 0 {
                label(&self.perf["withAlt"])
                    .replace("{value}", &link_speed(bps))
                    .replace("{alt}", &byte_rate(bps as f64 / 8.))
            } else {
                "—".into()
            }
        };

        let kind_key = match adapter.kind {
            "ethernet" | "wifi" | "virtual" | "other" => adapter.kind,
            _ => "other",
        };
        let mut specs = column()
            .when(!narrow, |d| d.flex_1())
            .min_w_0()
            .child(spec_row(
                label(&t["connectionType"]),
                div().child(label(&t["kind"][kind_key])).into_any_element(),
            ));

        if link_speed_per_direction(
            adapter.kind,
            adapter.receive_link_speed,
            adapter.transmit_link_speed,
        ) {
            specs = specs
                .child(spec_row(
                    label(&t["receiveLinkSpeed"]),
                    div()
                        .child(speed_text(adapter.receive_link_speed))
                        .into_any_element(),
                ))
                .child(spec_row(
                    label(&t["sendLinkSpeed"]),
                    div()
                        .child(speed_text(adapter.transmit_link_speed))
                        .into_any_element(),
                ));
        } else {
            specs = specs.child(spec_row(
                label(&t["linkSpeed"]),
                div()
                    .child(speed_text(adapter.receive_link_speed))
                    .into_any_element(),
            ));
        }

        let ipv4 = self.addresses_view(
            format!("nic-{}-ipv4", adapter.name),
            &adapter.ipv4,
            label(&t["copyIpv4"]),
            cx,
        );
        let ipv6 = self.addresses_view(
            format!("nic-{}-ipv6", adapter.name),
            &adapter.ipv6,
            label(&t["copyIpv6"]),
            cx,
        );
        let mac = match adapter.mac.as_deref() {
            Some(mac) => self.copyable_address(
                format!("nic-{}-mac-copy", adapter.name),
                mac.to_owned(),
                label(&t["copyMac"]),
                cx,
            ),
            None => div().child("—").into_any_element(),
        };

        specs = specs
            .child(spec_row(label(&t["ipv4"]), ipv4))
            .child(spec_row(label(&t["ipv6"]), ipv6))
            .child(spec_row(label(&t["mac"]), mac));

        column().flex_shrink_0().gap_5().child(graph).child(
            div()
                .flex()
                .gap_4()
                .when(narrow, |d| d.flex_col())
                .child(stats)
                .child(specs),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_rate_formats_primary_and_bit_rate() {
        assert_eq!(split_rate(None), ("—".into(), String::new(), None));
        assert_eq!(
            split_rate(Some(0.)),
            ("0".into(), "KB/s".into(), Some("0 Kbps".into()))
        );
        assert_eq!(
            split_rate(Some(25_250.)),
            ("25".into(), "KB/s".into(), Some("202 Kbps".into()))
        );
        assert_eq!(
            split_rate(Some(621_250.)),
            ("607".into(), "KB/s".into(), Some("4.97 Mbps".into()))
        );
    }

    #[test]
    fn network_ceiling_uses_max_of_both_directions() {
        let history = [
            Point {
                rx: Some(10_000.),
                tx: Some(2. * 1024. * 1024.),
            },
            Point {
                rx: Some(50_000.),
                tx: Some(100_000.),
            },
        ];
        assert_eq!(
            Monitor::network_ceiling(&history),
            (5. * 1024. * 1024., "5 MB/s".into())
        );
    }
}
