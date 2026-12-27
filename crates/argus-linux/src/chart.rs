use gpui::{PathBuilder, canvas, point, prelude::*, px, rgb, rgba};
use std::sync::atomic::{AtomicBool, Ordering};

static DARK_MODE: AtomicBool = AtomicBool::new(false);

pub fn set_dark_mode(dark: bool) {
    DARK_MODE.store(dark, Ordering::Relaxed);
}

pub fn is_dark_mode() -> bool {
    DARK_MODE.load(Ordering::Relaxed)
}

fn grid_color(color: u32, dark: bool) -> u32 {
    if dark {
        match color {
            0xd58100 | 0xd58000 | 0xf2a129 => 0x3b2f1f,
            0x0ba651 | 0x2fd178 => 0x1a3529,
            0xe82f72 | 0xf55b93 => 0x3d1f2d,
            _ => 0x213145,
        }
    } else {
        match color {
            0xd58100 | 0xd58000 => 0xf3e3cf,
            0x0ba651 => 0xd7ece0,
            0xe82f72 => 0xf5dce6,
            _ => 0xd5e5f2,
        }
    }
}

fn effective_fill_alpha(fill_alpha: u8, dark: bool) -> u8 {
    if dark && fill_alpha == 0x09 {
        0x1a
    } else {
        fill_alpha
    }
}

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
                    window.paint_path(path, rgb(grid_color(color, is_dark_mode())));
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
                let alpha = effective_fill_alpha(fill_alpha, is_dark_mode());
                window.paint_path(path, rgba(color << 8 | u32::from(alpha)));
            }
            if let Ok(path) = line.build() {
                window.paint_path(path, rgb(color));
            }
        },
    )
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_mode_grid_colors_match_palette() {
        assert_eq!(grid_color(0xd58100, false), 0xf3e3cf);
        assert_eq!(grid_color(0xd58100, true), 0x3b2f1f);
        assert_eq!(grid_color(0xd58000, true), 0x3b2f1f);
        assert_eq!(grid_color(0xf2a129, true), 0x3b2f1f);
        assert_eq!(grid_color(0x0ba651, false), 0xd7ece0);
        assert_eq!(grid_color(0x0ba651, true), 0x1a3529);
        assert_eq!(grid_color(0x2fd178, true), 0x1a3529);
        assert_eq!(grid_color(0xe82f72, false), 0xf5dce6);
        assert_eq!(grid_color(0xe82f72, true), 0x3d1f2d);
        assert_eq!(grid_color(0xf55b93, true), 0x3d1f2d);
        assert_eq!(grid_color(0x008ec6, false), 0xd5e5f2);
        assert_eq!(grid_color(0x32b5e8, true), 0x213145);
    }

    #[test]
    fn dark_mode_fill_alpha_boosts_default_subtle_fill() {
        assert_eq!(effective_fill_alpha(0x09, false), 0x09);
        assert_eq!(effective_fill_alpha(0x09, true), 0x1a);
        assert_eq!(effective_fill_alpha(0x22, true), 0x22);
        assert_eq!(effective_fill_alpha(0x00, true), 0x00);
    }

    #[test]
    fn dark_mode_flag_toggles() {
        set_dark_mode(true);
        assert!(is_dark_mode());
        set_dark_mode(false);
        assert!(!is_dark_mode());
    }
}
