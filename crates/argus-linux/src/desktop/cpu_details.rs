use super::*;
use crate::cpu::Thread;
use std::collections::{BTreeMap, BTreeSet};

fn section(title: String, summary: String) -> gpui::Div {
    let p = super::theme::palette();
    column()
        .flex_shrink_0()
        .p(super::theme::spx(16.))
        .gap_3()
        .bg(gpui::rgba(p.card_subtle_rgba))
        .border_1()
        .border_color(rgb(p.edge))
        .rounded_lg()
        .text_color(rgb(p.ink))
        .child(
            horizontal()
                .justify_between()
                .child(div().text_size(super::theme::fpx(14.)).child(title))
                .child(
                    div()
                        .text_size(super::theme::fpx(12.))
                        .text_color(rgb(p.muted))
                        .child(summary),
                ),
        )
}
fn pair(title: String, value: String) -> gpui::Div {
    let p = super::theme::palette();
    horizontal()
        .min_h(super::theme::spx(24.))
        .text_size(super::theme::fpx(13.))
        .child(
            div()
                .w(super::theme::spx(124.))
                .text_color(rgb(p.muted))
                .child(title),
        )
        .child(div().text_color(rgb(p.ink)).child(value))
}
fn metric(title: String, value: String) -> gpui::Div {
    let p = super::theme::palette();
    column()
        .flex_1()
        .gap_1()
        .child(
            div()
                .text_size(super::theme::fpx(11.))
                .text_color(rgb(p.muted))
                .child(title),
        )
        .child(
            div()
                .text_size(super::theme::fpx(15.))
                .text_color(rgb(p.ink))
                .child(value),
        )
}
fn table_row(values: Vec<String>, head: bool) -> gpui::Div {
    let p = super::theme::palette();
    horizontal()
        .min_h(super::theme::spx(32.))
        .border_b_1()
        .border_color(rgb(p.edge))
        .text_size(super::theme::fpx(12.))
        .text_color(rgb(if head { p.muted } else { p.ink }))
        .children(values.into_iter().enumerate().map(|(i, v)| {
            div()
                .px(super::theme::spx(8.))
                .flex_1()
                .when(i > 0, |d| d.text_right())
                .child(v)
        }))
}
fn mean(values: impl Iterator<Item = f64>) -> Option<f64> {
    let (sum, n) = values.fold((0., 0), |(sum, n), value| (sum + value, n + 1));
    (n > 0).then(|| sum / n as f64)
}
fn range(values: impl Iterator<Item = f64>, unit: &str) -> String {
    let (low, high) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
        (a.min(v), b.max(v))
    });
    if low.is_finite() {
        format!("{low:.1} – {high:.1} {unit}")
    } else {
        "—".into()
    }
}
impl Monitor {
    pub(super) fn cpu_details(&self) -> gpui::Div {
        let p = super::theme::palette();
        let dark = super::theme::is_dark();
        let outline = if dark { 0x2a5475 } else { 0x83c9f6 };
        let secondary_line = if dark { 0x7ca6d1 } else { 0x7197c0 };
        let h = &self.sample.hw;
        let cpu = &h.telemetry;
        let c = &self.perf["cpu"];
        let title = |key: &str| label(&c[key]);
        let missing = title("thermalNone");
        let mut info = column();
        for (key, value) in [
            ("vendor", cpu.vendor.clone()),
            ("identity", cpu.identity.clone()),
            ("microcode", cpu.microcode.clone()),
            (
                "thermalSource",
                if cpu.driver.is_empty() {
                    missing.clone()
                } else {
                    format!("Linux hwmon · {}", cpu.driver)
                },
            ),
            (
                "driverStatus",
                if cpu.sensors.is_empty() {
                    missing.clone()
                } else {
                    label(&c["sensorState"]["ready"])
                },
            ),
        ] {
            info = info.child(pair(title(key), value));
        }
        let info = section(title("sectionInfo"), String::new()).child(
            info.child(
                div()
                    .text_size(super::theme::fpx(13.))
                    .text_color(rgb(p.muted))
                    .child(title("instructions")),
            )
            .child(
                horizontal()
                    .flex_wrap()
                    .gap_1()
                    .children(cpu.flags.iter().map(|flag| {
                        div()
                            .px(super::theme::spx(4.))
                            .py(super::theme::spx(1.))
                            .bg(rgb(p.surface_pill))
                            .rounded_sm()
                            .text_size(super::theme::fpx(11.))
                            .text_color(rgb(p.muted))
                            .child(flag.clone())
                    })),
            ),
        );
        let series = |i: usize| {
            self.cpu_ui
                .thermal
                .iter()
                .map(move |v| v[i])
                .collect::<Vec<_>>()
        };
        let limits = |i: usize, u: &str| range(series(i).into_iter().flatten(), u);
        let summary = label(&c["chartsRange"])
            .replace("{span}", &self.span())
            .replace(
                "{values}",
                &format!("{} · {}", limits(0, "°C"), limits(1, "W")),
            );
        let mut graphs = div().flex().gap_4();
        for (i, k, u) in [(0, "telemetryTemperature", "°C"), (1, "power", "W")] {
            let values = series(i);
            let peak = values.iter().flatten().copied().fold(0., f64::max);
            let max = if i == 0 {
                100.
            } else {
                (peak / 10.).ceil().max(2.) * 10.
            };
            let mut plot = div()
                .relative()
                .h(super::theme::spx(170.))
                .rounded_sm()
                .border_1()
                .border_color(rgb(outline))
                .bg(rgb(p.panel));
            if values.iter().all(Option::is_none) {
                plot = plot.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(missing.clone()),
                );
            }
            plot = plot.child(chart(values, p.colors[0], max, true));
            if i == 1 {
                plot = plot.child(div().absolute().inset_0().child(crate::chart::chart_line(
                    series(2),
                    secondary_line,
                    max,
                    false,
                    true,
                    true,
                )));
            }
            graphs = graphs.child(
                column()
                    .flex_1()
                    .gap_1()
                    .text_size(super::theme::fpx(11.))
                    .text_color(rgb(p.muted))
                    .child(
                        horizontal()
                            .justify_between()
                            .child(title(k))
                            .child(format!("{max:.0} {u}")),
                    )
                    .child(plot)
                    .child(horizontal().justify_between().child(self.span()).child("0")),
            );
        }
        let charts = section(label(&c["charts"]["both"]), summary).child(graphs);
        let mut sensors = column()
            .flex_1()
            .gap_2()
            .child(title("telemetryTemperature"));
        for chunk in cpu.sensors.chunks(3) {
            sensors = sensors.child(
                div().flex().children(
                    chunk
                        .iter()
                        .map(|(k, v)| metric(k.clone(), format!("{v:.1} °C"))),
                ),
            );
        }
        let telemetry = section(
            title("telemetryTitle"),
            format!(
                "{} {} · {} {}",
                title("telemetryTemperature"),
                h.temperature,
                title("packagePower"),
                h.watts
            ),
        )
        .child(
            div()
                .flex()
                .gap_4()
                .child(
                    column()
                        .flex_1()
                        .gap_2()
                        .child(title("telemetryClock"))
                        .child(
                            div()
                                .flex()
                                .child(metric(label(&c["metrics"]["averageMhz"]), h.speed.clone()))
                                .child(metric(label(&c["metrics"]["effectiveMhz"]), "—".into())),
                        )
                        .child(metric(title("baseSpeed"), h.base.clone())),
                )
                .child(sensors),
        );
        let mut groups: BTreeMap<_, Vec<&Thread>> = BTreeMap::new();
        let mut states = BTreeSet::new();
        for t in cpu.logical.values() {
            groups.entry(t.core).or_default().push(t);
            states.extend(t.idle_us.keys().cloned());
        }
        let clock =
            |threads: &Vec<&Thread>| mean(threads.iter().filter_map(|t| t.mhz)).map(|v| v / 1000.);
        let core_name = |i: usize| title("coreName").replace("{index}", &(i + 1).to_string());
        let mut readings = column().child(table_row(
            vec![
                title("columnCore"),
                format!("{} GHz", title("columnClock")),
                format!("{} GHz", title("columnEffective")),
                format!("{} W", title("columnPower")),
                format!("{} ×", title("columnMultiplier")),
                format!("{} %", title("utilization")),
            ],
            true,
        ));
        let mut idle_head = vec![title("columnCore")];
        let mut idle_metrics = div().flex();
        let mut summary = Vec::new();
        for state in &states {
            idle_head.push(format!("{state} (Linux) %"));
            let v = percent(mean(
                cpu.logical
                    .values()
                    .filter_map(|t| t.idle.get(state).copied()),
            ));
            summary.push(format!("{state} {v}"));
            idle_metrics = idle_metrics.child(metric(state.clone(), v));
        }
        let mut idle = column().child(table_row(idle_head, true));
        for (i, threads) in groups.values().enumerate() {
            let usage = mean(threads.iter().filter_map(|t| t.busy));
            readings = readings.child(table_row(
                vec![
                    core_name(i),
                    clock(threads).map_or("—".into(), |v| format!("{v:.2}")),
                    "—".into(),
                    "—".into(),
                    "—".into(),
                    percent(usage),
                ],
                false,
            ));
            let mut row = vec![core_name(i)];
            for state in &states {
                row.push(percent(mean(
                    threads.iter().filter_map(|t| t.idle.get(state).copied()),
                )));
            }
            idle = idle.child(table_row(row, false));
        }
        let cores = section(
            title("perCore"),
            format!(
                "{} · {}",
                title("coreCount").replace("{count}", &groups.len().to_string()),
                range(groups.values().filter_map(clock), "GHz")
            ),
        )
        .child(readings);
        let idle = section(
            title("idleTitle"),
            title("idleSummary")
                .replace("{source}", "Linux")
                .replace("{values}", &summary.join(" · ")),
        )
        .when(states.is_empty(), |d| d.child(missing))
        .when(!states.is_empty(), |d| {
            d.child(format!("{} (Linux)", title("idleTitle")))
                .child(idle_metrics)
                .child(title("idlePerCore"))
                .child(idle)
        });
        column()
            .flex_shrink_0()
            .gap_3()
            .child(info)
            .child(charts)
            .child(telemetry)
            .child(cores)
            .child(idle)
    }
}
