use super::columns::count;
use super::*;
use crate::{disk::Disk, smart::Health};
use gpui::relative;
const GREEN: u32 = 0x209f57;
const WARN: u32 = 0xc36b0b;
const RED: u32 = 0xcb3541;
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
    column()
        .flex_shrink_0()
        .rounded_lg()
        .border_1()
        .border_color(rgb(EDGE))
        .bg(gpui::rgba(0xffffff88))
        .p_4()
        .gap_2()
}
fn meter(
    title: String,
    value: String,
    amount: Option<f64>,
    threshold: Option<f64>,
    color: u32,
    note: String,
) -> gpui::Div {
    column()
        .flex_1()
        .min_w_0()
        .gap_1()
        .text_size(px(12.))
        .text_color(rgb(MUTED))
        .child(title)
        .child(
            horizontal()
                .gap_2()
                .text_size(px(19.))
                .line_height(px(25.))
                .text_color(rgb(INK))
                .when(value.starts_with("● "), |d| {
                    d.child(div().size(px(10.)).rounded_full().bg(rgb(color)))
                })
                .child(value.trim_start_matches("● ").to_string()),
        )
        .child(
            div()
                .relative()
                .h(px(6.))
                .w_full()
                .rounded_full()
                .bg(rgb(0xdadada))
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
                            .top(px(-2.))
                            .h(px(10.))
                            .w(px(2.))
                            .left(relative(n.clamp(0., 100.) as f32 / 100.))
                            .bg(rgb(MUTED)),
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
fn health_status(data: &Health, disk: &Disk) -> (&'static str, u32) {
    let n = |k| data.numbers.get(k).copied();
    if data.failing == Some(true) || disk.temp.zip(disk.critical).is_some_and(|(t, c)| t >= c) {
        return ("bad", RED);
    }
    if n("mediaErrors").unwrap_or(0) > 0
        || n("percentageUsed").unwrap_or(0) >= 90
        || n("availableSpare")
            .zip(n("spareThreshold"))
            .is_some_and(|(v, t)| v <= t)
        || disk.temp.zip(disk.warning).is_some_and(|(t, w)| t >= w)
        || data.temps.len() > 1
    {
        return ("caution", WARN);
    }
    if data.failing == Some(false) {
        ("good", GREEN)
    } else {
        ("unknown", MUTED)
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
        let t = &self.perf["disk"];
        let mut section = panel().child(
            horizontal()
                .justify_between()
                .child(label(&t["health"]))
                .child(div().text_color(rgb(MUTED)).text_size(px(11.)).child(
                    if self.refreshing || self.read_at.is_empty() {
                        label(&t["loading"])
                    } else {
                        label(&t["readAt"]).replace("{time}", &self.read_at)
                    },
                )),
        );
        let Some(data) = data else {
            return section.child(
                div()
                    .text_color(rgb(MUTED))
                    .child(label(&t["healthMissing"]["unavailable"])),
            );
        };
        let (status, color) = health_status(data, disk);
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
            RED
        } else if data.temps.len() > 1 || disk.temp.zip(disk.warning).is_some_and(|(a, b)| a >= b) {
            WARN
        } else {
            GREEN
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
                        WARN
                    } else {
                        GREEN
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
            .border_color(rgb(EDGE))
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
                        .w(px(if width < 1300. { 126. } else { 148. }))
                        .gap_1()
                        .child(
                            div()
                                .text_color(rgb(MUTED))
                                .text_size(px(12.))
                                .child(label(&t[k])),
                        )
                        .child(div().text_size(px(15.)).child(display(t, k, v))),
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
        let t = &self.perf["disk"];
        let mut head = horizontal()
            .gap_2()
            .child(label(&t["smart"]))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .child(if data.nvme {
                        label(&t["smartSource"])
                    } else {
                        label(&t["sources"]["ata"])
                    }),
            )
            .child(div().flex_1());
        for (hex, k) in [(false, "rawDecimal"), (true, "rawHex")] {
            head = head.child(
                div()
                    .id(k)
                    .cursor_pointer()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(EDGE))
                    .when(self.hex == hex, |d| d.bg(rgb(0xffffff)).shadow_sm())
                    .child(label(&t[k]))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.hex = hex;
                        cx.notify();
                    })),
            );
        }
        let mut area = panel().child(head);
        if !data.nvme {
            let row = |cells: Vec<String>| {
                horizontal()
                    .h(px(30.))
                    .text_size(px(12.))
                    .border_b_1()
                    .border_color(rgb(EDGE))
                    .children(cells.into_iter().enumerate().map(|(i, v)| {
                        div()
                            .when(i == 0, |d| d.w(px(205.)).truncate())
                            .when(i > 0, |d| d.flex_1().text_right())
                            .child(v)
                    }))
            };
            area = area.child(row([
                "attribute",
                "current",
                "worst",
                "threshold",
                "value",
                "raw",
            ]
            .map(|k| label(&t["column"][k]))
            .to_vec()));
            for (cells, v) in data.ata.iter().zip(&data.ata_values) {
                let mut values = cells.to_vec();
                values.push(if *v >= 0 {
                    raw(*v as u64, self.hex)
                } else {
                    "—".into()
                });
                area = area.child(row(values));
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
            let row = |name: String, value: String, n: String| {
                horizontal()
                    .h(px(30.))
                    .text_size(px(12.))
                    .border_b_1()
                    .border_color(rgb(EDGE))
                    .child(div().flex_1().truncate().child(name))
                    .child(div().w(relative(0.29)).text_right().child(value))
                    .child(
                        div()
                            .w(relative(0.36))
                            .text_right()
                            .text_color(rgb(MUTED))
                            .child(n),
                    )
            };
            let mut table = column()
                .when(width >= 1540., |d| d.flex_1().max_w(px(555.)))
                .child(row(
                    label(&t["group"][group]),
                    label(&t["column"]["value"]),
                    label(&t["column"]["raw"]),
                ));
            for &k in fields {
                if matches!(k, "thermalTransitions" | "thermalTime") {
                    for i in 1..=2 {
                        table = table.child(row(
                            label(&t["attribute"][k]).replace("{index}", &i.to_string()),
                            "—".into(),
                            "—".into(),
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
        assert_eq!(health_status(&h, &disk).1, MUTED);
        h.failing = Some(false);
        assert_eq!(health_status(&h, &disk).1, GREEN);
        h.numbers.insert("percentageUsed", 95);
        assert_eq!(health_status(&h, &disk).1, WARN);
        h.failing = Some(true);
        assert_eq!(health_status(&h, &disk).1, RED);
    }
}
