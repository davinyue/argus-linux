use super::*;

const KEYS: [&str; 11] = [
    "name",
    "pid",
    "threads",
    "cpu",
    "mem",
    "diskRead",
    "diskWrite",
    "io",
    "gpu",
    "net",
    "handles",
];
const WIDTH: [f32; 11] = [503., 72., 64., 64., 80., 96., 96., 96., 64., 96., 80.];
const ORDER: [usize; 11] = [0, 1, 3, 4, 5, 6, 7, 8, 9, 2, 10];

pub(super) fn scrollbar(scroll: UniformListScrollHandle) -> impl IntoElement {
    scroll_indicator(scroll.0.borrow().base_handle.clone())
}
pub(super) fn scroll_indicator(handle: gpui::ScrollHandle) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let max = f32::from(handle.max_offset().y);
            let height = f32::from(bounds.size.height);
            if max <= 0. || height <= 0. {
                return;
            }
            let thumb = (height * height / (height + max)).max(30.).min(height);
            let progress = (-f32::from(handle.offset().y) / max).clamp(0., 1.);
            let rect = gpui::Bounds::new(
                gpui::point(
                    bounds.origin.x,
                    bounds.origin.y + px((height - thumb) * progress),
                ),
                gpui::size(px(4.), px(thumb)),
            );
            window.paint_quad(gpui::fill(rect, gpui::rgba(0x41454c50)));
        },
    )
    .absolute()
    .top(px(4.))
    .bottom(px(4.))
    .right(px(2.))
    .w(px(4.))
}

pub(super) fn visible(space: f32) -> Vec<usize> {
    if space < 640. {
        return vec![0, 1, 3];
    }
    let mut left = space - 136.;
    let mut show = [false; 11];
    for i in [4, 2, 5, 6, 7, 10, 8, 9] {
        if left - WIDTH[i] >= 360. {
            show[i] = true;
            left -= WIDTH[i];
        }
    }
    ORDER
        .into_iter()
        .filter(|&i| matches!(i, 0 | 1 | 3) || show[i])
        .collect()
}

pub(super) fn cell(i: usize) -> gpui::Div {
    div()
        .px(px(5.))
        .when(i == 0, |d| {
            d.flex_1().max_w(px(WIDTH[0])).min_w_0().truncate()
        })
        .when(i != 0, |d| {
            d.w(px(WIDTH[i]))
                .flex_shrink_0()
                .text_right()
                .whitespace_nowrap()
        })
}

pub(super) fn count(v: u64) -> String {
    let digits = v.to_string();
    let mut result = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            result.push(',');
        }
        result.push(c);
    }
    result
}
fn speed(value: Option<f64>) -> String {
    match value {
        None => "—".into(),
        Some(0.) => "0".into(),
        Some(v) if v >= 1_000_000. => format!("{:.1} MB/s", v / 1e6),
        Some(v) if v < 1000. => format!("{v:.0} B/s"),
        Some(v) => format!("{:.0} KB/s", v / 1000.),
    }
}
pub(super) fn reading(r: &Row, i: usize) -> gpui::Div {
    let text = match i {
        1 => r.pid.to_string(),
        2 => r.threads.map_or_else(|| "—".into(), count),
        3 => {
            if r.cpu == Some(0.) {
                "0%".into()
            } else {
                percent(r.cpu)
            }
        }
        4 => r
            .rss_kib
            .map_or_else(|| "—".into(), |n| format!("{:.1} MB", n as f64 * 0.001024)),
        5..=7 => speed(r.io[i - 5]),
        10 => r.fds.map_or_else(|| "—".into(), count),
        _ => "—".into(),
    };
    let muted = i == 1 || matches!(text.as_str(), "0" | "0%" | "—");
    let fraction = match i {
        3 => r.cpu.unwrap_or_default() / 100.,
        4 => r.rss_kib.unwrap_or_default() as f64 / 8_388_608.,
        5..=7 => r.io[i - 5].unwrap_or_default() / 100_000_000.,
        _ => 0.,
    };
    cell(i)
        .line_height(px(28.))
        .text_size(px(12.))
        .when(muted, |d| d.text_color(rgb(0x8d93a7)))
        .when(!muted && fraction > 0., |d| {
            d.bg(gpui::rgba(
                0xe9ae3400 | (fraction.sqrt().min(1.) * 56.) as u32,
            ))
        })
        .child(text)
}
impl Monitor {
    pub(super) fn headings(
        &self,
        ids: &[usize],
        total: usize,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let s = &self.sample;
        let totals = [
            label(&self.config["group"]["count"]).replace("{count}", &count(total as u64)),
            String::new(),
            count(self.threads()),
            s.cpu.map_or_else(|| "—".into(), |v| format!("{v:.0}%")),
            if s.capacity > 0 {
                format!("{:.0}%", s.memory_kib as f64 * 100. / s.capacity as f64)
            } else {
                "—".into()
            },
            speed(s.rates[0]),
            speed(s.rates[1]),
            speed(s.rows.iter().filter_map(|r| r.io[2]).reduce(|a, b| a + b)),
            s.hw.busy.map_or_else(|| "—".into(), |v| format!("{v:.0}%")),
            speed(s.rates[2].zip(s.rates[3]).map(|(a, b)| a + b)),
            s.rows
                .iter()
                .filter_map(|r| r.fds)
                .reduce(|a, b| a + b)
                .map_or_else(|| "—".into(), count),
        ];
        horizontal()
            .h(px(53.))
            .flex_shrink_0()
            .px(px(6.))
            .border_b_1()
            .border_color(rgb(EDGE))
            .children(ids.iter().map(|&i| {
                let active = self.sort == i;
                let title = if i == 10 {
                    "FD".to_string()
                } else {
                    label(&self.columns[KEYS[i]]["label"])
                };
                cell(i)
                    .id(("sort", i))
                    .flex()
                    .flex_col()
                    .text_color(rgb(MUTED))
                    .text_size(px(12.))
                    .when(!matches!(i, 8 | 9), |d| {
                        d.cursor_pointer()
                            .hover(|d| d.bg(rgb(0xebf1f6)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.descending = if this.sort == i {
                                    !this.descending
                                } else {
                                    i > 1
                                };
                                this.held = false;
                                this.sort = i;
                                cx.notify();
                            }))
                    })
                    .child(
                        div()
                            .h(px(20.))
                            .text_size(px(14.))
                            .text_color(rgb(INK))
                            .child(totals[i].clone()),
                    )
                    .child(
                        div()
                            .when(active, |d| d.text_color(rgb(INK)))
                            .child(if active {
                                format!(
                                    "{} {}",
                                    title,
                                    if self.held {
                                        "Ⅱ"
                                    } else if self.descending {
                                        "↓"
                                    } else {
                                        "↑"
                                    }
                                )
                            } else {
                                title
                            }),
                    )
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn widths_and_order() {
        assert_eq!(visible(2160.), ORDER);
        assert_eq!(visible(612.), [0, 1, 3]);
        for width in [500., 620., 760., 920., 1110., 1350.] {
            let ids = visible(width);
            let used: f32 = ids.iter().skip(1).map(|&i| WIDTH[i]).sum();
            assert!(width - used >= 300.);
        }
        assert_eq!(count(176316), "176,316");
    }
}
