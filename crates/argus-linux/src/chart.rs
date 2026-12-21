use gpui::{PathBuilder, canvas, point, prelude::*, px, rgb, rgba};

pub fn chart(values: Vec<Option<f64>>, color: u32, limit: f64, grid: bool) -> impl IntoElement {
    let dashed = matches!(color, 0x7197c0 | 0xd58000);
    chart_filled(values, color, limit, grid, dashed, 0x09)
}

pub fn chart_line(
    values: Vec<Option<f64>>,
    color: u32,
    limit: f64,
    grid: bool,
    dashed: bool,
    area_fill: bool,
) -> impl IntoElement {
    chart_filled(
        values,
        color,
        limit,
        grid,
        dashed,
        if area_fill { 0x09 } else { 0x00 },
    )
}

pub fn chart_filled(
    values: Vec<Option<f64>>,
    color: u32,
    limit: f64,
    grid: bool,
    dashed: bool,
    fill_alpha: u8,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let at = |x: f32, y: f32| {
                point(
                    bounds.origin.x + bounds.size.width * x,
                    bounds.origin.y + bounds.size.height * y,
                )
            };
            if grid {
                let mut lines = PathBuilder::stroke(px(1.));
                for i in 0..=6 {
                    let t = i as f32 / 6.;
                    lines.move_to(at(t, 0.));
                    lines.line_to(at(t, 1.));
                }
                for i in 0..=4 {
                    let t = i as f32 / 4.;
                    lines.move_to(at(0., t));
                    lines.line_to(at(1., t));
                }
                if let Ok(path) = lines.build() {
                    window.paint_path(
                        path,
                        rgb(match color {
                            0xd58100 | 0xd58000 => 0xf3e3cf,
                            0x0ba651 => 0xd7ece0,
                            0xe82f72 => 0xf5dce6,
                            _ => 0xd5e5f2,
                        }),
                    );
                }
            }
            let mut line = PathBuilder::stroke(px(1.3));
            if dashed {
                line = line.dash_array(&[px(4.), px(4.)]);
            }
            let values = &values[values.len().saturating_sub(60)..];
            let start = 60usize.saturating_sub(values.len());
            let mut fill = PathBuilder::fill();
            let mut last = None;
            for (i, value) in values.iter().enumerate() {
                let x = (start + i) as f32 / 59.;
                if let Some(value) = value {
                    let p = at(x, 1. - (value / limit).clamp(0., 1.) as f32);
                    if last.is_none() {
                        line.move_to(p);
                        fill.move_to(at(x, 1.));
                    } else {
                        line.line_to(p);
                    }
                    fill.line_to(p);
                    last = Some(x);
                } else if let Some(end) = last.take() {
                    fill.line_to(at(end, 1.));
                    fill.close();
                }
            }
            if let Some(end) = last {
                fill.line_to(at(end, 1.));
                fill.close();
            }
            if fill_alpha > 0
                && let Ok(path) = fill.build()
            {
                window.paint_path(path, rgba(color << 8 | u32::from(fill_alpha)));
            }
            if let Ok(path) = line.build() {
                window.paint_path(path, rgb(color));
            }
        },
    )
    .size_full()
}
