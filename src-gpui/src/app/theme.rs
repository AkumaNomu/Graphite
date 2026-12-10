use std::path::Path;

use gpui::{App, Hsla, Pixels, SharedString, px, rgb};
use graphite_core::storage::settings::UiDensity;
use graphite_core::ui_preferences::DEFAULT_TYPESET_FONT_FAMILY;

use crate::settings::fonts::{load_font_catalog, register_custom_font_into_gpui};

pub const CHROME_HEIGHT_PX: f32 = 34.0;
pub const RAIL_WIDTH_PX: f32 = 248.0;
pub const INSPECTOR_WIDTH_PX: f32 = 288.0;
pub const SETTINGS_RAIL_WIDTH_PX: f32 = 224.0;
pub const FONT_FAMILY_UI: &str = DEFAULT_TYPESET_FONT_FAMILY;

const CANTARELL_VF_BYTES: &[u8] = include_bytes!("../../../public/fonts/Cantarell-VF.otf");
const CANTARELL_LICENSE: &str = include_str!("../../../public/fonts/Cantarell-LICENSE.txt");
pub const HOST_GROTESK_VF_BYTES: &[u8] = include_bytes!("../../assets/HostGrotesk-VF.ttf");
pub const HOST_GROTESK_ITALIC_VF_BYTES: &[u8] =
    include_bytes!("../../assets/HostGrotesk-Italic-VF.ttf");
pub const HOST_GROTESK_LICENSE: &str = include_str!("../../assets/OFL.txt");

#[derive(Debug, Clone, Copy)]
pub struct GraphiteTheme {
    pub bg_canvas: Hsla,
    pub bg_surface: Hsla,
    pub bg_elevated: Hsla,
    pub bg_subtle: Hsla,
    pub border_subtle: Hsla,
    pub border_strong: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_subtle: Hsla,
    pub accent_contrast: Hsla,
    pub status_success: Hsla,
    pub status_success_bg: Hsla,
    pub status_warning: Hsla,
    pub status_warning_bg: Hsla,
    pub status_error: Hsla,
    pub status_error_bg: Hsla,
}

impl Default for GraphiteTheme {
    fn default() -> Self {
        Self {
            bg_canvas: rgb(0x101012).into(),
            bg_surface: rgb(0x202024).into(),
            bg_elevated: rgb(0x28282d).into(),
            bg_subtle: rgb(0x2d2d33).into(),
            border_subtle: rgb(0x39393f).into(),
            border_strong: rgb(0x39393f).into(),
            text_primary: rgb(0xf2f0eb).into(),
            text_secondary: rgb(0xc2bfc0).into(),
            text_muted: rgb(0x929096).into(),
            accent: rgb(0xb94a50).into(),
            accent_hover: rgb(0xc85c62).into(),
            accent_subtle: rgb(0x2b1719).into(),
            accent_contrast: rgb(0xf2f0eb).into(),
            status_success: rgb(0x22c55e).into(),
            status_success_bg: rgb(0x0b1f13).into(),
            status_warning: rgb(0xf59e0b).into(),
            status_warning_bg: rgb(0x221908).into(),
            status_error: rgb(0xff6b6b).into(),
            status_error_bg: rgb(0x3a1d1d).into(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GlobalUiScale(pub u32);

impl gpui::Global for GlobalUiScale {}

pub fn current_ui_scale(cx: &App) -> u32 {
    cx.try_global::<GlobalUiScale>().map_or(100, |g| g.0)
}

pub fn scale_px(base: f32, ui_scale: u32) -> Pixels {
    px(base * (ui_scale as f32 / 100.0))
}

pub fn density_scale(density: UiDensity) -> f32 {
    match density {
        UiDensity::Compact => 0.85,
        UiDensity::Comfortable => 1.0,
        UiDensity::Spacious => 1.2,
    }
}

pub fn scale_density_px(base: f32, ui_scale: u32, density: UiDensity) -> Pixels {
    px(base * (ui_scale as f32 / 100.0) * density_scale(density))
}

pub fn ui_font_family() -> SharedString {
    SharedString::from(FONT_FAMILY_UI)
}

/// Registers Cantarell and the legacy Host Grotesk reading family.
pub fn register_bundled_fonts(cx: &mut App) {
    let _ = (CANTARELL_LICENSE, HOST_GROTESK_LICENSE);
    let fonts = vec![
        std::borrow::Cow::Borrowed(CANTARELL_VF_BYTES),
        std::borrow::Cow::Borrowed(HOST_GROTESK_VF_BYTES),
        std::borrow::Cow::Borrowed(HOST_GROTESK_ITALIC_VF_BYTES),
    ];
    if let Err(err) = cx.text_system().add_fonts(fonts) {
        log::warn!("Failed to register bundled fonts: {err}");
    }
}

/// Registers previously imported custom fonts persisted in `data_dir` at startup.
pub fn register_saved_custom_fonts(data_dir: &Path, cx: &mut App) {
    match load_font_catalog(data_dir) {
        Ok(catalog) => {
            for font in &catalog.custom {
                if let Err(err) = register_custom_font_into_gpui(font, cx) {
                    log::warn!(
                        "Failed to register saved custom font '{}': {err}",
                        font.family
                    );
                }
            }
        }
        Err(err) => {
            log::warn!("Failed to load custom font catalog: {err}");
        }
    }
}
