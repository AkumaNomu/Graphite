use std::path::Path;

use gpui::{App, Hsla, Pixels, SharedString, px, rgb};
use graphite_core::storage::settings::UiDensity;
use graphite_core::ui_preferences::DEFAULT_TYPESET_FONT_FAMILY;

use crate::app::chrome::Workspace;
use crate::settings::fonts::{load_font_catalog, register_custom_font_into_gpui};

pub const CHROME_HEIGHT_PX: f32 = 34.0;
pub const RAIL_WIDTH_PX: f32 = 248.0;
pub const INSPECTOR_WIDTH_PX: f32 = 288.0;
pub const SETTINGS_RAIL_WIDTH_PX: f32 = 224.0;

/// Brand & display headings.
pub const FONT_FAMILY_DISPLAY: &str = "Space Grotesk";
/// Application UI chrome, controls, labels, and inspectors.
pub const FONT_FAMILY_UI: &str = "Inter";
/// Technical paths, code, routes, JSON, and monospaced tokens.
pub const FONT_FAMILY_MONO: &str = "IBM Plex Mono";
/// Default document reading family for Ink.
pub const FONT_FAMILY_READING: &str = DEFAULT_TYPESET_FONT_FAMILY;

const SPACE_GROTESK_VF_BYTES: &[u8] = include_bytes!("../../assets/fonts/SpaceGrotesk-VF.ttf");
const SPACE_GROTESK_LICENSE: &str = include_str!("../../assets/fonts/SpaceGrotesk-OFL.txt");
const INTER_VF_BYTES: &[u8] = include_bytes!("../../assets/fonts/Inter-VF.ttf");
const INTER_ITALIC_VF_BYTES: &[u8] = include_bytes!("../../assets/fonts/Inter-Italic-VF.ttf");
const INTER_LICENSE: &str = include_str!("../../assets/fonts/Inter-OFL.txt");
const IBM_PLEX_MONO_REGULAR_BYTES: &[u8] =
    include_bytes!("../../assets/fonts/IBMPlexMono-Regular.ttf");
const IBM_PLEX_MONO_MEDIUM_BYTES: &[u8] =
    include_bytes!("../../assets/fonts/IBMPlexMono-Medium.ttf");
const IBM_PLEX_MONO_SEMIBOLD_BYTES: &[u8] =
    include_bytes!("../../assets/fonts/IBMPlexMono-SemiBold.ttf");
const IBM_PLEX_MONO_BOLD_BYTES: &[u8] = include_bytes!("../../assets/fonts/IBMPlexMono-Bold.ttf");
const IBM_PLEX_MONO_ITALIC_BYTES: &[u8] =
    include_bytes!("../../assets/fonts/IBMPlexMono-Italic.ttf");
const IBM_PLEX_MONO_LICENSE: &str = include_str!("../../assets/fonts/IBMPlexMono-OFL.txt");
const SOURCE_SERIF_4_VF_BYTES: &[u8] = include_bytes!("../../assets/fonts/SourceSerif4-VF.ttf");
const SOURCE_SERIF_4_ITALIC_VF_BYTES: &[u8] =
    include_bytes!("../../assets/fonts/SourceSerif4-Italic-VF.ttf");
const SOURCE_SERIF_4_LICENSE: &str = include_str!("../../assets/fonts/SourceSerif4-OFL.txt");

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
    /// Secondary resource colors for identifying resource types within Trace.
    pub resource_pages: Hsla,
    pub resource_components: Hsla,
    pub resource_data: Hsla,
    pub resource_assets: Hsla,
    pub resource_interactions: Hsla,
    pub resource_documents: Hsla,
}

impl Default for GraphiteTheme {
    fn default() -> Self {
        Self {
            bg_canvas: rgb(0x0b0b0b).into(),
            bg_surface: rgb(0x1a1a1d).into(),
            bg_elevated: rgb(0x2e2e33).into(),
            bg_subtle: rgb(0x242428).into(),
            border_subtle: rgb(0x2e2e33).into(),
            border_strong: rgb(0x3d3d43).into(),
            text_primary: rgb(0xededed).into(),
            text_secondary: rgb(0xc2c2c8).into(),
            text_muted: rgb(0x96969f).into(),
            accent: rgb(0xb7ff3c).into(),
            accent_hover: rgb(0xc6ff61).into(),
            accent_subtle: rgb(0x1e2910).into(),
            accent_contrast: rgb(0x0b0b0b).into(),
            status_success: rgb(0x4ade80).into(),
            status_success_bg: rgb(0x0d2115).into(),
            status_warning: rgb(0xfbbf24).into(),
            status_warning_bg: rgb(0x241c09).into(),
            status_error: rgb(0xff5252).into(),
            status_error_bg: rgb(0x2c1212).into(),
            resource_pages: rgb(0x82a8f5).into(),
            resource_components: rgb(0xb49af1).into(),
            resource_data: rgb(0x70c9b1).into(),
            resource_assets: rgb(0xe6b775).into(),
            resource_interactions: rgb(0xe78a88).into(),
            resource_documents: rgb(0xc6c5bd).into(),
        }
    }
}

impl GraphiteTheme {
    /// Theme variant for Ink (spray magenta accent).
    pub fn typeset() -> Self {
        Self {
            accent: rgb(0xff3eb5).into(),
            accent_hover: rgb(0xff63c4).into(),
            accent_subtle: rgb(0x2b1021).into(),
            accent_contrast: rgb(0x0b0b0b).into(),
            ..Self::default()
        }
    }

    /// Returns the theme tuned for the given workspace.
    pub fn for_workspace(workspace: Workspace) -> Self {
        match workspace {
            Workspace::Atlas | Workspace::Settings => Self::default(),
            Workspace::Typeset => Self::typeset(),
        }
    }

    /// Secondary resource color identifying a Trace resource kind without competing with the brand accent.
    pub fn resource_color(&self, kind: &str) -> Hsla {
        match kind {
            "page" => self.resource_pages,
            "component" | "token" | "tokens" | "theme" => self.resource_components,
            "data" | "model" | "endpoint" | "state" => self.resource_data,
            "asset" => self.resource_assets,
            "interaction" | "flow" | "relationship" => self.resource_interactions,
            "document" | "documentation" | "requirement" | "skill" => self.resource_documents,
            _ => self.resource_documents,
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

pub fn display_font_family() -> SharedString {
    SharedString::from(FONT_FAMILY_DISPLAY)
}

pub fn ui_font_family() -> SharedString {
    SharedString::from(FONT_FAMILY_UI)
}

pub fn mono_font_family() -> SharedString {
    SharedString::from(FONT_FAMILY_MONO)
}

/// Registers Space Grotesk, Inter, IBM Plex Mono, Source Serif 4, and legacy bundled families.
pub fn register_bundled_fonts(cx: &mut App) {
    let _ = (
        SPACE_GROTESK_LICENSE,
        INTER_LICENSE,
        IBM_PLEX_MONO_LICENSE,
        SOURCE_SERIF_4_LICENSE,
        CANTARELL_LICENSE,
        HOST_GROTESK_LICENSE,
    );
    let fonts = vec![
        std::borrow::Cow::Borrowed(SPACE_GROTESK_VF_BYTES),
        std::borrow::Cow::Borrowed(INTER_VF_BYTES),
        std::borrow::Cow::Borrowed(INTER_ITALIC_VF_BYTES),
        std::borrow::Cow::Borrowed(IBM_PLEX_MONO_REGULAR_BYTES),
        std::borrow::Cow::Borrowed(IBM_PLEX_MONO_MEDIUM_BYTES),
        std::borrow::Cow::Borrowed(IBM_PLEX_MONO_SEMIBOLD_BYTES),
        std::borrow::Cow::Borrowed(IBM_PLEX_MONO_BOLD_BYTES),
        std::borrow::Cow::Borrowed(IBM_PLEX_MONO_ITALIC_BYTES),
        std::borrow::Cow::Borrowed(SOURCE_SERIF_4_VF_BYTES),
        std::borrow::Cow::Borrowed(SOURCE_SERIF_4_ITALIC_VF_BYTES),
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
