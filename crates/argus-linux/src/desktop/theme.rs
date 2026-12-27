use gpui::{Pixels, SharedString, px};
use std::sync::{
    OnceLock, RwLock,
    atomic::{AtomicBool, AtomicU16, Ordering},
};

const MIN_UI_SCALE_PCT: u16 = 80;
const MAX_UI_SCALE_PCT: u16 = 150;
const DEFAULT_UI_SCALE_PCT: u16 = 100;

const MIN_FONT_SIZE_PX: u16 = 11;
const MAX_FONT_SIZE_PX: u16 = 20;
const DEFAULT_FONT_SIZE_PX: u16 = 13;

const BASE_FONT_PX: f32 = 13.0;
const DEFAULT_MONO_FONT: &str = "monospace";

/// Semantic RGB/RGBA color palette for Argus Linux light and dark themes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Palette {
    // Window background gradient
    pub(crate) bg_start: u32,
    pub(crate) bg_end: u32,

    // Core surfaces
    pub(crate) panel: u32,
    pub(crate) card: u32,
    pub(crate) card_subtle_rgba: u32,
    pub(crate) table_header_bg: u32,
    pub(crate) row_hover: u32,
    pub(crate) row_selected: u32,
    pub(crate) surface_hover: u32,
    pub(crate) surface_pill: u32,
    pub(crate) surface_muted: u32,
    pub(crate) input_bg: u32,
    pub(crate) input_idle_rgba: u32,
    pub(crate) button_bg_rgba: u32,
    pub(crate) button_disabled_rgba: u32,
    pub(crate) button_hover: u32,
    pub(crate) toggle_off: u32,
    pub(crate) segmented_bg_rgba: u32,
    pub(crate) menu_bg: u32,
    pub(crate) menu_hover: u32,
    pub(crate) modal_scrim_rgba: u32,
    pub(crate) selection_bg: u32,

    // Borders
    pub(crate) edge: u32,
    pub(crate) edge_strong: u32,
    pub(crate) edge_soft: u32,
    pub(crate) edge_hover: u32,

    // Typography
    pub(crate) ink: u32,
    pub(crate) muted: u32,
    pub(crate) subtle: u32,
    pub(crate) disabled: u32,
    pub(crate) placeholder: u32,
    pub(crate) on_accent: u32,

    // Accents & semantic status
    pub(crate) blue: u32,
    pub(crate) blue_soft_rgba: u32,
    pub(crate) green: u32,
    pub(crate) green_text: u32,
    pub(crate) green_edge: u32,
    pub(crate) green_bg: u32,
    pub(crate) amber: u32,
    pub(crate) amber_bg: u32,
    pub(crate) amber_edge: u32,
    pub(crate) red: u32,
    pub(crate) red_bg: u32,
    pub(crate) red_edge: u32,
    pub(crate) close_hover: u32,
    pub(crate) scrollbar: u32,
    pub(crate) scrollbar_hover: u32,
    pub(crate) colors: [u32; 5],

    // Status badges
    pub(crate) badge_root_bg: u32,
    pub(crate) badge_root_fg: u32,
    pub(crate) badge_warn_bg: u32,
    pub(crate) badge_warn_fg: u32,
    pub(crate) badge_info_bg: u32,
    pub(crate) badge_info_fg: u32,
    pub(crate) badge_neutral_bg: u32,
    pub(crate) badge_neutral_fg: u32,
}

impl Palette {
    pub(crate) const fn light() -> Self {
        Self {
            bg_start: 0xf9efe6,
            bg_end: 0xe5f7fc,
            panel: 0xf7fafc,
            card: 0xffffff,
            card_subtle_rgba: 0xffffffa8,
            table_header_bg: 0xf4f7fb,
            row_hover: 0xe9eff2,
            row_selected: 0xd9ecfc,
            surface_hover: 0xf0f4f8,
            surface_pill: 0xeaf0f5,
            surface_muted: 0xe4ecf5,
            input_bg: 0xffffff,
            input_idle_rgba: 0xffffffcc,
            button_bg_rgba: 0xffffffaa,
            button_disabled_rgba: 0xffffff66,
            button_hover: 0xe4eff9,
            toggle_off: 0xd2d7df,
            segmented_bg_rgba: 0xffffff77,
            menu_bg: 0xffffff,
            menu_hover: 0xe8edf3,
            modal_scrim_rgba: 0x0f172a44,
            selection_bg: 0xd6e9fb,
            edge: 0xe2e5eb,
            edge_strong: 0xd4d8e1,
            edge_soft: 0xd4dde7,
            edge_hover: 0x9fb3c8,
            ink: 0x20212d,
            muted: 0x5c6178,
            subtle: 0x858998,
            disabled: 0xa9aebc,
            placeholder: 0x9aa0b4,
            on_accent: 0xffffff,
            blue: 0x006ac7,
            blue_soft_rgba: 0x006ac722,
            green: 0x1f9d55,
            green_text: 0x188254,
            green_edge: 0xb6dacc,
            green_bg: 0xeaf7f0,
            amber: 0xc27a00,
            amber_bg: 0xfef5e4,
            amber_edge: 0xf0d29c,
            red: 0xc93535,
            red_bg: 0xfdecec,
            red_edge: 0xf3b8b8,
            close_hover: 0xffaaaa,
            scrollbar: 0xc4cbd6,
            scrollbar_hover: 0x9aa4b5,
            colors: [0x008ec6, 0x7251ff, 0xd58100, 0x0ba651, 0xe82f72],
            badge_root_bg: 0xeaf7f0,
            badge_root_fg: 0x188254,
            badge_warn_bg: 0xfef5e4,
            badge_warn_fg: 0xc27a00,
            badge_info_bg: 0xe5f1fc,
            badge_info_fg: 0x006ac7,
            badge_neutral_bg: 0xeaf0f5,
            badge_neutral_fg: 0x5c6178,
        }
    }

    pub(crate) const fn dark() -> Self {
        Self {
            bg_start: 0x14171f,
            bg_end: 0x0f1824,
            panel: 0x1b202a,
            card: 0x222836,
            card_subtle_rgba: 0x1b202acc,
            table_header_bg: 0x1e2430,
            row_hover: 0x293244,
            row_selected: 0x1d3b61,
            surface_hover: 0x2c3446,
            surface_pill: 0x2a3142,
            surface_muted: 0x283244,
            input_bg: 0x161b24,
            input_idle_rgba: 0x161b24cc,
            button_bg_rgba: 0x252d3dcc,
            button_disabled_rgba: 0x1f253388,
            button_hover: 0x2d3c54,
            toggle_off: 0x3d475c,
            segmented_bg_rgba: 0x181d27aa,
            menu_bg: 0x222836,
            menu_hover: 0x2d364a,
            modal_scrim_rgba: 0x00000088,
            selection_bg: 0x234876,
            edge: 0x2f3748,
            edge_strong: 0x3e4960,
            edge_soft: 0x344055,
            edge_hover: 0x526582,
            ink: 0xe7ebf3,
            muted: 0x9aa4ba,
            subtle: 0x79839b,
            disabled: 0x566075,
            placeholder: 0x6f7991,
            on_accent: 0xffffff,
            blue: 0x4da3ff,
            blue_soft_rgba: 0x4da3ff2e,
            green: 0x34c77b,
            green_text: 0x4cd98d,
            green_edge: 0x285b43,
            green_bg: 0x173126,
            amber: 0xf0a830,
            amber_bg: 0x382a14,
            amber_edge: 0x6a4d1e,
            red: 0xf06565,
            red_bg: 0x3b1b1f,
            red_edge: 0x6e2d33,
            close_hover: 0x99333a,
            scrollbar: 0x465166,
            scrollbar_hover: 0x606e88,
            colors: [0x32b5e8, 0x9b82ff, 0xf2a129, 0x2fd178, 0xf55b93],
            badge_root_bg: 0x173126,
            badge_root_fg: 0x4cd98d,
            badge_warn_bg: 0x382a14,
            badge_warn_fg: 0xf0a830,
            badge_info_bg: 0x1a304d,
            badge_info_fg: 0x4da3ff,
            badge_neutral_bg: 0x2a3142,
            badge_neutral_fg: 0x9aa4ba,
        }
    }

    pub(crate) const fn for_dark(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }
}

static DARK_MODE: AtomicBool = AtomicBool::new(false);
static UI_SCALE_PCT: AtomicU16 = AtomicU16::new(DEFAULT_UI_SCALE_PCT);
static FONT_SIZE_PX: AtomicU16 = AtomicU16::new(DEFAULT_FONT_SIZE_PX);
static UI_FONT: OnceLock<RwLock<Option<SharedString>>> = OnceLock::new();
static MONO_FONT: OnceLock<RwLock<SharedString>> = OnceLock::new();

fn ui_font_lock() -> &'static RwLock<Option<SharedString>> {
    UI_FONT.get_or_init(|| RwLock::new(None))
}

fn mono_font_lock() -> &'static RwLock<SharedString> {
    MONO_FONT.get_or_init(|| RwLock::new(SharedString::from(DEFAULT_MONO_FONT)))
}

fn normalize_font_name(name: Option<&str>) -> Option<SharedString> {
    name.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| SharedString::from(value.to_owned()))
}

/// Synchronizes global runtime appearance state and propagates dark mode to charts.
pub(crate) fn sync(
    dark: bool,
    ui_scale_pct: u16,
    font_size_px: u16,
    ui_font: Option<&str>,
    mono_font: Option<&str>,
) {
    let clamped_scale = ui_scale_pct.clamp(MIN_UI_SCALE_PCT, MAX_UI_SCALE_PCT);
    let clamped_font = font_size_px.clamp(MIN_FONT_SIZE_PX, MAX_FONT_SIZE_PX);

    DARK_MODE.store(dark, Ordering::Relaxed);
    UI_SCALE_PCT.store(clamped_scale, Ordering::Relaxed);
    FONT_SIZE_PX.store(clamped_font, Ordering::Relaxed);
    crate::chart::set_dark_mode(dark);

    let next_ui = normalize_font_name(ui_font);
    *ui_font_lock()
        .write()
        .unwrap_or_else(|err| err.into_inner()) = next_ui;

    let next_mono =
        normalize_font_name(mono_font).unwrap_or_else(|| SharedString::from(DEFAULT_MONO_FONT));
    *mono_font_lock()
        .write()
        .unwrap_or_else(|err| err.into_inner()) = next_mono;
}

pub(crate) fn is_dark() -> bool {
    DARK_MODE.load(Ordering::Relaxed)
}

pub(crate) fn palette() -> Palette {
    Palette::for_dark(is_dark())
}

pub(crate) fn ui_scale() -> f32 {
    UI_SCALE_PCT.load(Ordering::Relaxed) as f32 / 100.0
}

pub(crate) fn font_size() -> f32 {
    FONT_SIZE_PX.load(Ordering::Relaxed) as f32
}

pub(crate) fn font_ratio() -> f32 {
    font_size() / BASE_FONT_PX
}

pub(crate) fn scale_px(v: f32, ui_scale_pct: u16) -> f32 {
    let scale = ui_scale_pct.clamp(MIN_UI_SCALE_PCT, MAX_UI_SCALE_PCT) as f32 / 100.0;
    v * scale
}

pub(crate) fn font_px(base: f32, font_size_px: u16, ui_scale_pct: u16) -> f32 {
    let ratio = font_size_px.clamp(MIN_FONT_SIZE_PX, MAX_FONT_SIZE_PX) as f32 / BASE_FONT_PX;
    let scale = ui_scale_pct.clamp(MIN_UI_SCALE_PCT, MAX_UI_SCALE_PCT) as f32 / 100.0;
    base * ratio * scale
}

pub(crate) fn compute_row_height(base: f32, font_size_px: u16, ui_scale_pct: u16) -> f32 {
    scale_px(base, ui_scale_pct)
        .max(font_px(18.0, font_size_px, ui_scale_pct) + scale_px(10.0, ui_scale_pct))
}

pub(crate) fn spx(v: f32) -> Pixels {
    px(scale_px(v, UI_SCALE_PCT.load(Ordering::Relaxed)))
}

pub(crate) fn fpx(base: f32) -> Pixels {
    px(font_px(
        base,
        FONT_SIZE_PX.load(Ordering::Relaxed),
        UI_SCALE_PCT.load(Ordering::Relaxed),
    ))
}

pub(crate) fn row_height(base: f32) -> Pixels {
    px(compute_row_height(
        base,
        FONT_SIZE_PX.load(Ordering::Relaxed),
        UI_SCALE_PCT.load(Ordering::Relaxed),
    ))
}

pub(crate) fn ui_font() -> Option<SharedString> {
    ui_font_lock()
        .read()
        .unwrap_or_else(|err| err.into_inner())
        .clone()
}

pub(crate) fn mono_font() -> SharedString {
    mono_font_lock()
        .read()
        .unwrap_or_else(|err| err.into_inner())
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn light_and_dark_palettes_are_distinct_and_preserve_anchors() {
        let light = Palette::light();
        let dark = Palette::dark();

        assert_eq!(Palette::for_dark(false), light);
        assert_eq!(Palette::for_dark(true), dark);
        assert_ne!(light, dark);

        // Preserve exact existing light window gradient and semantic chart palette.
        assert_eq!(light.bg_start, 0xf9efe6);
        assert_eq!(light.bg_end, 0xe5f7fc);
        assert_eq!(
            light.colors,
            [0x008ec6, 0x7251ff, 0xd58100, 0x0ba651, 0xe82f72]
        );

        assert_eq!(dark.bg_start, 0x14171f);
        assert_eq!(dark.bg_end, 0x0f1824);
        assert_eq!(
            dark.colors,
            [0x32b5e8, 0x9b82ff, 0xf2a129, 0x2fd178, 0xf55b93]
        );
        assert_eq!(light.on_accent, 0xffffff);
        assert_eq!(dark.on_accent, 0xffffff);
    }

    #[test]
    fn scale_px_handles_boundaries_and_clamping() {
        assert!(approx_eq(scale_px(20.0, 80), 16.0));
        assert!(approx_eq(scale_px(20.0, 100), 20.0));
        assert!(approx_eq(scale_px(20.0, 150), 30.0));

        // Out-of-bounds values clamp to 80..=150.
        assert!(approx_eq(scale_px(20.0, 40), 16.0));
        assert!(approx_eq(scale_px(20.0, 220), 30.0));
    }

    #[test]
    fn font_px_handles_boundaries_and_clamping() {
        // Baseline: 13px font at 100% scale preserves base.
        assert!(approx_eq(font_px(13.0, 13, 100), 13.0));
        assert!(approx_eq(font_px(26.0, 13, 100), 26.0));

        // Font boundaries at 100% scale.
        assert!(approx_eq(font_px(13.0, 11, 100), 11.0));
        assert!(approx_eq(font_px(13.0, 20, 100), 20.0));

        // Combined font and scale boundaries.
        assert!(approx_eq(font_px(13.0, 11, 80), 11.0 * 0.8));
        assert!(approx_eq(font_px(13.0, 20, 150), 20.0 * 1.5));

        // Out-of-bounds clamping (font 11..=20, scale 80..=150).
        assert!(approx_eq(font_px(13.0, 5, 50), 11.0 * 0.8));
        assert!(approx_eq(font_px(13.0, 32, 300), 20.0 * 1.5));
    }

    #[test]
    fn compute_row_height_respects_base_and_font_floor() {
        // At default 13px / 100%, floor is 18 + 10 = 28.
        assert!(approx_eq(compute_row_height(32.0, 13, 100), 32.0));
        assert!(approx_eq(compute_row_height(24.0, 13, 100), 28.0));

        // At 80% scale and 11px font, base 32 -> 25.6; floor -> (18 * 11/13 + 10) * 0.8.
        let floor_min = (18.0 * (11.0 / 13.0) + 10.0) * 0.8;
        assert!(approx_eq(compute_row_height(32.0, 11, 80), 25.6));
        assert!(approx_eq(compute_row_height(16.0, 11, 80), floor_min));

        // At 150% scale and 20px font, large font drives row height above scaled 32 (48.0).
        let floor_max = (18.0 * (20.0 / 13.0) + 10.0) * 1.5;
        assert!(floor_max > 48.0);
        assert!(approx_eq(compute_row_height(32.0, 20, 150), floor_max));
    }

    #[test]
    fn sync_updates_state_and_clamps_values() {
        sync(true, 175, 25, Some("  Inter  "), Some(""));
        assert!(is_dark());
        assert!(crate::chart::is_dark_mode());
        assert_eq!(palette(), Palette::dark());
        assert!(approx_eq(ui_scale(), 1.5));
        assert!(approx_eq(font_size(), 20.0));
        assert!(approx_eq(font_ratio(), 20.0 / 13.0));
        assert_eq!(ui_font(), Some(SharedString::from("Inter")));
        assert_eq!(mono_font(), SharedString::from("monospace"));
        assert_eq!(spx(20.0), px(30.0));
        assert_eq!(fpx(13.0), px(30.0));
        assert_eq!(row_height(32.0), px(compute_row_height(32.0, 20, 150)));

        // Restore defaults so shared static state stays clean.
        sync(false, 100, 13, None, Some("JetBrains Mono"));
        assert!(!is_dark());
        assert!(!crate::chart::is_dark_mode());
        assert_eq!(palette(), Palette::light());
        assert_eq!(ui_font(), None);
        assert_eq!(mono_font(), SharedString::from("JetBrains Mono"));

        sync(false, 100, 13, None, None);
        assert_eq!(mono_font(), SharedString::from("monospace"));
    }
}
