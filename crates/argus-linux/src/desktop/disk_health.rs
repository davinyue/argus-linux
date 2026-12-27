use super::columns::count;
use super::*;
use crate::{disk::Disk, smart::Health};
use gpui::relative;

fn raw(v: u64, hex: bool) -> String {
    if hex { format!("0x{v:X}") } else { count(v) }
}
fn original_value(key: &str, n: u64) -> Option<u64> {
    // UDisks reports bytes, whereas NVMe SMART encodes units of 1000 sectors.
    if matches!(key, "totalRead" | "totalWritten") {
        n.is_multiple_of(512_000).then_some(n / 512_000)
    } else {
        Some(n)
    }
}

fn panel() -> gpui::Div {
    let p = super::theme::palette();
    column()
        .flex_shrink_0()
        .rounded_lg()
        .border_1()
        .border_color(rgb(p.edge))
        .bg(gpui::rgba(p.card_subtle_rgba))
        .p(super::theme::spx(16.))
        .gap_2()
        .text_color(rgb(p.ink))
}
fn meter(
    title: String,
    value: String,
    amount: Option<f64>,
    threshold: Option<f64>,
    color: u32,
    note: String,
) -> gpui::Div {
    let p = super::theme::palette();
    column()
        .flex_1()
        .min_w_0()
        .gap_1()
        .text_size(super::theme::fpx(12.))
        .text_color(rgb(p.muted))
        .child(title)
        .child(
            horizontal()
                .gap_2()
                .text_size(super::theme::fpx(19.))
                .line_height(super::theme::fpx(25.))
                .text_color(rgb(p.ink))
                .when(value.starts_with("● "), |d| {
                    d.child(
                        div()
                            .size(super::theme::spx(10.))
                            .rounded_full()
                            .bg(rgb(color)),
                    )
                })
                .child(value.trim_start_matches("● ").to_string()),
        )
        .child(
            div()
                .relative()
                .h(super::theme::spx(6.))
                .w_full()
                .rounded_full()
                .bg(rgb(p.toggle_off))
                .when_some(amount, |d, n| {
                    d.child(
                        div()
                            .rounded_full()
                            .h_full()
                            .w(relative(n.clamp(0., 100.) as f32 / 100.))
                            .bg(rgb(color)),
                    )
                })
                .when_some(threshold, |d, n| {
                    d.child(
                        div()
                            .absolute()
                            .top(super::theme::spx(-2.))
                            .h(super::theme::spx(10.))
                            .w(super::theme::spx(2.))
                            .left(relative(n.clamp(0., 100.) as f32 / 100.))
                            .bg(rgb(p.muted)),
                    )
                }),
        )
        .child(div().truncate().child(note))
}
fn display(t: &serde_json::Value, k: &str, v: u64) -> String {
    match k {
        "totalRead" | "totalWritten" => format!("{:.1} TB", v as f64 / 1e12),
        "powerOnHours" => format!("{} {}", count(v), label(&t["unit"]["hours"])),
        "controllerBusyTime" | "warningTemperatureTime" | "criticalTemperatureTime" => {
            format!("{} {}", count(v), label(&t["unit"]["minutes"]))
        }
        "percentageUsed" | "availableSpare" | "spareThreshold" => format!("{v}%"),
        "compositeTemperature" | "sensor" => format!("{:.0} °C", v as f64 - 273.15),
        "criticalWarning" if v == 0 => label(&t["noWarnings"]),
        _ => count(v),
    }
}
fn health_status(data: &Health, disk: &Disk, p: &super::theme::Palette) -> (&'static str, u32) {
    let n = |k| data.numbers.get(k).copied();
    if data.failing == Some(true) || disk.temp.zip(disk.critical).is_some_and(|(t, c)| t >= c) {
        return ("bad", p.red);
    }
    if n("mediaErrors").unwrap_or(0) > 0
        || n("percentageUsed").unwrap_or(0) >= 90
        || n("availableSpare")
            .zip(n("spareThreshold"))
            .is_some_and(|(v, t)| v <= t)
        || disk.temp.zip(disk.warning).is_some_and(|(t, w)| t >= w)
        || data.temps.len() > 1
    {
        return ("caution", p.amber);
    }
    if data.failing == Some(false) {
        ("good", p.green)
    } else {
        ("unknown", p.muted)
    }
}
impl Monitor {
    pub(super) fn health_panel(
        &self,
        key: &str,
        disk: &Disk,
        data: Option<&Health>,
        width: f32,
    ) -> gpui::Div {
        let p = super::theme::palette();
        let t = &self.perf["disk"];
        let mut section = panel().child(
            horizontal()
                .justify_between()
                .child(
                    div()
                        .text_size(super::theme::fpx(14.))
                        .child(label(&t["health"])),
                )
                .child(
                    div()
                        .text_color(rgb(p.muted))
                        .text_size(super::theme::fpx(11.))
                        .child(if self.refreshing || self.read_at.is_empty() {
                            label(&t["loading"])
                        } else {
                            label(&t["readAt"]).replace("{time}", &self.read_at)
                        }),
                ),
        );
        let Some(data) = data else {
            return section.child(
                div()
                    .text_color(rgb(p.muted))
                    .text_size(super::theme::fpx(13.))
                    .child(label(&t["healthMissing"]["unavailable"])),
            );
        };
        let (status, color) = health_status(data, disk, &p);
        let get = |k| data.numbers.get(k).copied();
        let life = get("percentageUsed").map(|v| 100u64.saturating_sub(v));
        let spare = get("availableSpare");
        let threshold = get("spareThreshold");
        let temp = disk
            .temp
            .or_else(|| get("compositeTemperature").map(|v| v as f64 - 273.15));
        let warning = disk
            .warning
            .map(|v| label(&t["warningAt"]).replace("{value}", &format!("{v:.0}")))
            .unwrap_or_default();
        let critical = disk
            .critical
            .map(|v| label(&t["criticalAt"]).replace("{value}", &format!("{v:.0}")))
            .unwrap_or_default();
        let note = if data.temps.len() > 1 {
            data.temps
                .iter()
                .map(|(i, t)| format!("SMART {i}  {t:.0} °C"))
                .collect::<Vec<_>>()
                .join(" · ")
        } else {
            [warning, critical]
                .into_iter()
                .filter(|v| !v.is_empty())
                .collect::<Vec<_>>()
                .join(" · ")
        };
        let temp_color = if disk.temp.zip(disk.critical).is_some_and(|(a, b)| a >= b) {
            p.red
        } else if data.temps.len() > 1 || disk.temp.zip(disk.warning).is_some_and(|(a, b)| a >= b) {
            p.amber
        } else {
            p.green
        };
        section = section.child(
            div()
                .flex()
                .gap_6()
                .child(meter(
                    label(&self.common["status"]),
                    format!("● {}", label(&t["status"][status])),
                    life.map(|v| v as f64),
                    None,
                    color,
                    life.map(|v| label(&t["lifeLeft"]).replace("{percent}", &v.to_string()))
                        .unwrap_or_default(),
                ))
                .child(meter(
                    label(&self.perf["cpu"]["telemetryTemperature"]),
                    temp.map_or_else(
                        || self.disk_temperature(key, disk),
                        |v| format!("{v:.0} °C"),
                    ),
                    temp,
                    disk.warning,
                    temp_color,
                    note,
                ))
                .child(meter(
                    label(&t["spare"]),
                    spare.map_or("—".into(), |v| format!("{v}%")),
                    spare.map(|v| v as f64),
                    threshold.map(|v| v as f64),
                    if spare.zip(threshold).is_some_and(|(s, t)| s <= t) {
                        p.amber
                    } else {
                        p.green
                    },
                    threshold
                        .map(|v| label(&t["spareThreshold"]).replace("{percent}", &v.to_string()))
                        .unwrap_or_default(),
                )),
        );
        let mut stats = horizontal()
            .flex_wrap()
            .gap_y_2()
            .border_t_1()
            .border_color(rgb(p.edge))
            .mt_2()
            .pt_3();
        for k in [
            "totalRead",
            "totalWritten",
            "powerOnHours",
            "powerCycles",
            "unsafeShutdowns",
            "mediaErrors",
        ] {
            if let Some(v) = get(k) {
                stats = stats.child(
                    column()
                        .w(super::theme::spx(if width < 1300. { 126. } else { 148. }))
                        .gap_1()
                        .child(
                            div()
                                .text_color(rgb(p.muted))
                                .text_size(super::theme::fpx(12.))
                                .child(label(&t[k])),
                        )
                        .child(
                            div()
                                .text_size(super::theme::fpx(15.))
                                .text_color(rgb(p.ink))
                                .child(display(t, k, v)),
                        ),
                );
            }
        }
        section.child(stats)
    }
    pub(super) fn smart_panel(
        &self,
        data: &Health,
        width: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = super::theme::palette();
        let t = &self.perf["disk"];
        let mut head = horizontal()
            .gap_2()
            .child(
                div()
                    .text_size(super::theme::fpx(14.))
                    .child(label(&t["smart"])),
            )
            .child(
                div()
                    .text_size(super::theme::fpx(12.))
                    .text_color(rgb(p.muted))
                    .child(if data.nvme {
                        label(&t["smartSource"])
                    } else {
                        label(&t["sources"]["ata"])
                    }),
            )
            .child(div().flex_1());
        for (hex, k) in [(false, "rawDecimal"), (true, "rawHex")] {
            let active = self.hex == hex;
            head = head.child(
                div()
                    .id(k)
                    .cursor_pointer()
                    .px(super::theme::spx(12.))
                    .py(super::theme::spx(4.))
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(p.edge))
                    .text_size(super::theme::fpx(12.))
                    .when(active, |d| {
                        d.bg(rgb(p.card)).shadow_sm().text_color(rgb(p.ink))
                    })
                    .when(!active, |d| {
                        d.bg(gpui::rgba(p.segmented_bg_rgba))
                            .text_color(rgb(p.muted))
                    })
                    .child(label(&t[k]))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.hex = hex;
                        cx.notify();
                    })),
            );
        }
        let mut area = panel().child(head);
        if !data.nvme {
            let row = |cells: Vec<String>, header: bool| {
                horizontal()
                    .min_h(super::theme::spx(30.))
                    .text_size(super::theme::fpx(12.))
                    .text_color(rgb(if header { p.muted } else { p.ink }))
                    .border_b_1()
                    .border_color(rgb(p.edge))
                    .children(cells.into_iter().enumerate().map(|(i, v)| {
                        div()
                            .when(i == 0, |d| d.w(super::theme::spx(205.)).truncate())
                            .when(i > 0, |d| d.flex_1().text_right())
                            .when(!header && i == 5, |d| {
                                d.font_family(super::theme::mono_font())
                            })
                            .child(v)
                    }))
            };
            area = area.child(row(
                ["attribute", "current", "worst", "threshold", "value", "raw"]
                    .map(|k| label(&t["column"][k]))
                    .to_vec(),
                true,
            ));
            for (cells, v) in data.ata.iter().zip(&data.ata_values) {
                let mut values = cells.to_vec();
                values.push(if *v >= 0 {
                    raw(*v as u64, self.hex)
                } else {
                    "—".into()
                });
                area = area.child(row(values, false));
            }
            return area;
        }
        let mut groups = div()
            .flex()
            .justify_between()
            .gap_4()
            .when(width < 1540., |d| d.flex_col());
        for (group, fields) in [
            (
                "health",
                &[
                    "criticalWarning",
                    "availableSpare",
                    "spareThreshold",
                    "percentageUsed",
                    "mediaErrors",
                ][..],
            ),
            (
                "usage",
                &[
                    "totalRead",
                    "totalWritten",
                    "hostReadCommands",
                    "hostWriteCommands",
                    "controllerBusyTime",
                    "powerCycles",
                    "powerOnHours",
                    "unsafeShutdowns",
                    "errorLogEntries",
                ][..],
            ),
            (
                "temperature",
                &[
                    "compositeTemperature",
                    "sensor",
                    "warningTemperatureTime",
                    "criticalTemperatureTime",
                    "thermalTransitions",
                    "thermalTime",
                ][..],
            ),
        ] {
            let row = |name: String, value: String, n: String, header: bool| {
                horizontal()
                    .min_h(super::theme::spx(30.))
                    .text_size(super::theme::fpx(12.))
                    .text_color(rgb(if header { p.muted } else { p.ink }))
                    .border_b_1()
                    .border_color(rgb(p.edge))
                    .child(div().flex_1().truncate().child(name))
                    .child(div().w(relative(0.29)).text_right().child(value))
                    .child(
                        div()
                            .w(relative(0.36))
                            .text_right()
                            .text_color(rgb(p.muted))
                            .when(!header, |d| d.font_family(super::theme::mono_font()))
                            .child(n),
                    )
            };
            let mut table = column()
                .when(width >= 1540., |d| {
                    d.flex_1().max_w(super::theme::spx(555.))
                })
                .child(row(
                    label(&t["group"][group]),
                    label(&t["column"]["value"]),
                    label(&t["column"]["raw"]),
                    true,
                ));
            for &k in fields {
                if matches!(k, "thermalTransitions" | "thermalTime") {
                    for i in 1..=2 {
                        table = table.child(row(
                            label(&t["attribute"][k]).replace("{index}", &i.to_string()),
                            "—".into(),
                            "—".into(),
                            false,
                        ));
                    }
                    continue;
                }
                if k == "sensor" {
                    for &(i, v) in &data.sensors {
                        table = table.child(row(
                            label(&t["attribute"][k]).replace("{index}", &i.to_string()),
                            display(t, k, v),
                            raw(v, self.hex),
                            false,
                        ));
                    }
                    continue;
                }
                let key = match k {
                    "totalRead" => "dataUnitsRead",
                    "totalWritten" => "dataUnitsWritten",
                    _ => k,
                };
                let v = data.numbers.get(k).copied();
                let value = if k == "criticalWarning" && !data.warnings.is_empty() {
                    data.warnings.join(", ")
                } else {
                    v.map_or("—".into(), |n| display(t, k, n))
                };
                let original = v.and_then(|n| original_value(k, n));
                table = table.child(row(
                    label(&t["attribute"][key]),
                    value,
                    original.map_or("—".into(), |n| raw(n, self.hex)),
                    false,
                ));
            }
            groups = groups.child(table);
        }
        area.child(groups)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn radix_and_nvme_units() {
        let units = original_value("totalRead", 45_885_912 * 512_000).unwrap();
        assert_eq!(raw(units, false), "45,885,912");
        assert_eq!(raw(units, true), "0x2BC29D8");
        assert_eq!(original_value("totalWritten", 512_001), None);
        assert_eq!(original_value("powerCycles", 18), Some(18));
    }
    #[test]
    fn missing_health_is_not_good() {
        let disk = Disk::default();
        let mut h = Health::default();
        let p = super::super::theme::Palette::light();
        assert_eq!(health_status(&h, &disk, &p).1, p.muted);
        h.failing = Some(false);
        assert_eq!(health_status(&h, &disk, &p).1, p.green);
        h.numbers.insert("percentageUsed", 95);
        assert_eq!(health_status(&h, &disk, &p).1, p.amber);
        h.failing = Some(true);
        assert_eq!(health_status(&h, &disk, &p).1, p.red);
    }
}
