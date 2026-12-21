use super::*;
use crate::disk::Disk;

const READ: u32 = 0xd58100;
const WRITE: u32 = 0xd58000;

pub(super) fn temperature(t: Option<f64>) -> String {
    t.map_or("—".into(), |v| format!("{v:.0} °C"))
}

fn pair(name: String, value: String) -> gpui::Div {
    horizontal()
        .min_h(px(24.))
        .text_size(px(12.))
        .child(div().w(px(90.)).text_color(rgb(MUTED)).child(name))
        .child(div().min_w_0().flex_1().child(if value.is_empty() {
            "—".into()
        } else {
            value
        }))
}
fn stat(name: String, value: String) -> gpui::Div {
    let (amount, unit) = value.split_once(' ').unwrap_or((&value, ""));
    column()
        .flex_1()
        .gap_1()
        .child(div().text_color(rgb(MUTED)).text_size(px(12.)).child(name))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap_1()
                .child(
                    div()
                        .text_size(px(18.))
                        .line_height(px(23.))
                        .child(amount.to_owned()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(MUTED))
                        .child(unit.to_owned()),
                ),
        )
}
fn section(name: String) -> gpui::Div {
    column()
        .flex_shrink_0()
        .rounded_lg()
        .border_1()
        .border_color(rgb(EDGE))
        .bg(gpui::rgba(0xffffff88))
        .p_4()
        .gap_2()
        .child(div().text_size(px(14.)).child(name))
}
impl Monitor {
    pub(super) fn disk_temperature(&self, key: &str, disk: &Disk) -> String {
        if disk.temp.is_some() {
            return temperature(disk.temp);
        }
        let Some(h) = self.health.get(key).filter(|h| h.sequence == disk.sequence) else {
            return "—".into();
        };
        match h.temps.as_slice() {
            [] => "—".into(),
            [(_, v)] => temperature(Some(*v)),
            values => format!(
                "⚠ {}",
                values
                    .iter()
                    .map(|(_, v)| format!("{v:.0}°C"))
                    .collect::<Vec<_>>()
                    .join(" / ")
            ),
        }
    }
    pub(super) fn disk_page(
        &self,
        key: &str,
        disk: &Disk,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let t = &self.perf["disk"];
        let title = |k: &str| label(&t[k]);
        let temp = label(&self.perf["cpu"]["telemetryTemperature"]);
        let overview = column()
            .flex_1()
            .child(pair(title("capacity"), disk.capacity.clone()))
            .child(pair(title("type"), disk.kind.clone()))
            .child(pair(
                title("volumes"),
                disk.volumes
                    .iter()
                    .map(|v| v.name.as_str())
                    .collect::<Vec<_>>()
                    .join("  "),
            ))
            .child(pair(title("warningTemperature"), temperature(disk.warning)));
        if self.disk_details {
            let bytes = |v: &str| {
                if v.is_empty() {
                    "—".into()
                } else {
                    title("bytes").replace("{count}", v)
                }
            };
            let sectors = title("sectorSizes")
                .replace("{logical}", &bytes(&disk.sectors[0]))
                .replace("{physical}", &bytes(&disk.sectors[1]));
            let identity = (key.to_owned(), disk.sequence.clone());
            let revealed = self.revealed_disk.as_ref() == Some(&identity);
            let width = f32::from(window.viewport_size().width);
            let data = self.health.get(key).filter(|h| h.sequence == disk.sequence);
            let features = [
                ("SMART", disk.smart || data.is_some()),
                ("TRIM", disk.trim),
                ("writeCache", disk.write_cache),
            ];
            let capacity = disk
                .bytes
                .map(|n| {
                    format!(
                        "{}  ({})",
                        disk.capacity,
                        title("bytes").replace("{count}", &super::columns::count(n))
                    )
                })
                .unwrap_or_else(|| disk.capacity.clone());
            let left = column()
                .flex_1()
                .child(pair(title("model"), disk.model.clone()))
                .child(pair(title("firmware"), disk.firmware.clone()))
                .when(!disk.serial.is_empty(), |d| {
                    d.child(
                        horizontal()
                            .min_h(px(24.))
                            .text_size(px(12.))
                            .child(
                                div()
                                    .w(px(90.))
                                    .text_color(rgb(MUTED))
                                    .child(title("serial")),
                            )
                            .child(if revealed {
                                disk.serial.clone()
                            } else {
                                "••••••••••••".into()
                            })
                            .child(
                                div()
                                    .id("serial")
                                    .ml_3()
                                    .text_color(rgb(BLUE))
                                    .cursor_pointer()
                                    .child(title(if revealed { "hide" } else { "show" }))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.revealed_disk = if revealed {
                                            None
                                        } else {
                                            Some(identity.clone())
                                        };
                                        cx.notify();
                                    })),
                            ),
                    )
                })
                .child(pair(title("capacity"), capacity))
                .child(pair(
                    title("volumes"),
                    disk.volumes
                        .iter()
                        .map(|v| v.name.as_str())
                        .collect::<Vec<_>>()
                        .join("  "),
                ));
            let right = column()
                .flex_1()
                .child(pair(title("interface"), disk.bus.clone()))
                .when(!disk.link.is_empty(), |d| {
                    d.child(pair(
                        title(if disk.bus == "USB" {
                            "usbLink"
                        } else {
                            "transfer"
                        }),
                        disk.link.clone(),
                    ))
                })
                .when(disk.bus == "NVMe", |d| {
                    d.child(pair(title("standard"), "NVMe".into()))
                })
                .child(pair(title("sectors"), sectors))
                .when(features.iter().any(|(_, yes)| *yes), |d| {
                    d.child(
                        horizontal()
                            .min_h(px(24.))
                            .text_size(px(12.))
                            .child(
                                div()
                                    .w(px(90.))
                                    .text_color(rgb(MUTED))
                                    .child(title("features")),
                            )
                            .children(features.into_iter().filter(|(_, yes)| *yes).map(
                                |(k, _)| {
                                    div().rounded_sm().bg(rgb(0xeceef2)).px_1().mr_1().child(
                                        if k == "writeCache" {
                                            label(&t["feature"][k])
                                        } else {
                                            k.into()
                                        },
                                    )
                                },
                            )),
                    )
                });
            let device = section(title("device")).child(
                div()
                    .flex()
                    .gap_4()
                    .when(width < 1140., |d| d.flex_col())
                    .child(left)
                    .child(right),
            );
            let mut volumes = section(title("volumes"));
            for volume in &disk.volumes {
                volumes = volumes.child(
                    horizontal()
                        .border_t_1()
                        .border_color(rgb(EDGE))
                        .py_2()
                        .gap_3()
                        .child(div().w(px(148.)).child(format!("/dev/{}", volume.name)))
                        .child(div().w(px(98.)).child(volume.size.clone()))
                        .child(div().w(px(80.)).child(if volume.format.is_empty() {
                            "—".into()
                        } else {
                            volume.format.clone()
                        }))
                        .child(div().flex_1().min_w_0().child(if volume.mounts.is_empty() {
                            "—".into()
                        } else {
                            volume.mounts.clone()
                        })),
                );
            }
            return column()
                .flex_shrink_0()
                .gap_3()
                .child(self.health_panel(key, disk, data, width))
                .child(device)
                .when_some(data, |d, h| d.child(self.smart_panel(h, width, cx)))
                .child(volumes);
        }
        let history = self
            .disks
            .get(key)
            .map(|(_, v)| v.as_slice())
            .unwrap_or_default();
        let peak = history
            .iter()
            .flat_map(|p| [p.read, p.write])
            .flatten()
            .fold(500_000., f64::max);
        let base = 10_f64.powf(peak.log10().floor());
        let limit = [1., 2., 5., 10.]
            .into_iter()
            .map(|n| n * base)
            .find(|n| *n >= peak)
            .unwrap_or(peak);
        let plot = |active: bool| {
            let max = if active { 100. } else { limit };
            let mut graph = div()
                .relative()
                .flex_1()
                .min_h_0()
                .border_1()
                .border_color(rgb(0xf3b565))
                .rounded_sm()
                .bg(rgb(0xf9f9fa))
                .child(chart(
                    history
                        .iter()
                        .map(|p| if active { p.active } else { p.read })
                        .collect(),
                    READ,
                    max,
                    true,
                ));
            if !active {
                graph = graph.child(div().absolute().inset_0().child(chart(
                    history.iter().map(|p| p.write).collect(),
                    WRITE,
                    max,
                    false,
                )));
            }
            column()
                .flex_1()
                .text_size(px(11.))
                .text_color(rgb(MUTED))
                .child(
                    horizontal()
                        .justify_between()
                        .child(title(if active { "activeTime" } else { "transferRate" }))
                        .child(if active {
                            "100%".into()
                        } else {
                            rate(Some(limit))
                        }),
                )
                .child(graph)
                .child(horizontal().justify_between().child(self.span()).child("0"))
                .when(!active, |d| {
                    d.child(
                        horizontal()
                            .mt_1()
                            .gap_2()
                            .child(div().text_color(rgb(READ)).child("━━"))
                            .child(title("read"))
                            .child(div().text_color(rgb(WRITE)).child("┄┄"))
                            .child(title("write")),
                    )
                })
        };
        let p = disk.point;
        let stats = div()
            .flex()
            .flex_wrap()
            .gap_y_4()
            .when(window.viewport_size().width >= px(1100.), |d| {
                d.w(gpui::relative(0.52))
            })
            .children(
                [
                    (
                        title("activeTime"),
                        p.active.map_or("—".into(), |v| format!("{v:.0} %")),
                    ),
                    (
                        title("responseTime"),
                        p.response
                            .map_or("—".into(), |v| format!("{v:.1} {}", title("ms"))),
                    ),
                    (title("readSpeed"), rate(p.read)),
                    (title("writeSpeed"), rate(p.write)),
                    (temp, self.disk_temperature(key, disk)),
                ]
                .into_iter()
                .map(|(name, value)| div().w(px(146.)).child(stat(name, value))),
            );
        column()
            .flex_shrink_0()
            .gap_4()
            .child(
                column()
                    .h(px(
                        (f32::from(window.viewport_size().height) - 330.).max(300.)
                    ))
                    .gap_5()
                    .child(plot(true))
                    .child(plot(false)),
            )
            .child(
                div()
                    .flex()
                    .gap_4()
                    .when(window.viewport_size().width < px(1100.), |d| d.flex_col())
                    .child(stats)
                    .child(overview),
            )
    }
}
