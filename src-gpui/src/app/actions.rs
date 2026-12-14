use std::{collections::BTreeMap, rc::Rc};

use gpui::{App, KeyBinding, KeyBindingContextPredicate, actions};
use graphite_core::storage::settings::AppSettings;

actions!(
    graphite,
    [
        SwitchToAtlas,
        SwitchToTypeset,
        OpenSettings,
        ToggleRail,
        OpenCommandPalette,
        GlobalSearch,
        NewStickyNote,
        ToggleFocusMode,
        OpenActive,
        SaveActive,
        SaveActiveAs,
        AtlasSelectTool,
        AtlasPanTool,
        AtlasTemporaryPan,
        AtlasConnectTool,
        AtlasInsertTool,
        AtlasGroupSelection,
        AtlasAddNote,
        AtlasToggleMinimap,
        AtlasZoomIn,
        AtlasZoomOut,
        AtlasZoomReset,
        AtlasFitAll,
        AtlasCenterSelection,
        AtlasCenterEntry,
        AtlasPanLeft,
        AtlasPanRight,
        AtlasPanUp,
        AtlasPanDown,
        AtlasUndo,
        AtlasRedo,
        AtlasDeleteSelection,
        PaletteNext,
        PalettePrevious,
        PaletteConfirm,
        TypesetToggleOutline,
        TypesetToggleEditing,
        TypesetFileMenu,
        TypesetCloseTab,
        TypesetReopenTab,
        TypesetNextTab,
        TypesetPreviousTab,
        CaptureVisibleScreenshot,
        CaptureFullPageScreenshot,
        QuitApplication,
        CloseActiveModal,
        FocusNext,
        FocusPrev,
    ]
);

/// Atlas canvas shortcuts: only in Atlas, and never while a text field owns the keyboard.
const ATLAS_CANVAS: Option<&str> = Some("Atlas && !TextInput");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CustomizableShortcutDef {
    pub id: &'static str,
    pub label: &'static str,
    pub default_combo: &'static str,
    pub category: &'static str,
    pub context: Option<&'static str>,
    action: ShortcutAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShortcutAction {
    SwitchToAtlas,
    SwitchToTypeset,
    OpenSettings,
    ToggleRail,
    OpenCommandPalette,
    GlobalSearch,
    NewStickyNote,
    ToggleFocusMode,
    OpenActive,
    SaveActive,
    SaveActiveAs,
    AtlasSelectTool,
    AtlasPanTool,
    AtlasTemporaryPan,
    AtlasConnectTool,
    AtlasInsertTool,
    AtlasGroupSelection,
    AtlasAddNote,
    AtlasToggleMinimap,
    AtlasZoomIn,
    AtlasZoomOut,
    AtlasZoomReset,
    AtlasFitAll,
    AtlasCenterSelection,
    AtlasCenterEntry,
    AtlasPanLeft,
    AtlasPanRight,
    AtlasPanUp,
    AtlasPanDown,
    AtlasUndo,
    AtlasRedo,
    AtlasDeleteSelection,
    PaletteNext,
    PalettePrevious,
    PaletteConfirm,
    TypesetToggleOutline,
    TypesetToggleEditing,
    TypesetFileMenu,
    TypesetCloseTab,
    TypesetReopenTab,
    TypesetNextTab,
    TypesetPreviousTab,
    CaptureVisibleScreenshot,
    CaptureFullPageScreenshot,
    QuitApplication,
    CloseActiveModal,
    FocusNext,
    FocusPrev,
}

macro_rules! shortcut {
    ($id:literal, $label:literal, $key:literal, $category:literal, $ctx:expr, $action:ident) => {
        CustomizableShortcutDef {
            id: $id,
            label: $label,
            default_combo: $key,
            category: $category,
            context: $ctx,
            action: ShortcutAction::$action,
        }
    };
}

pub const CUSTOMIZABLE_SHORTCUTS: &[CustomizableShortcutDef] = &[
    shortcut!(
        "switch_atlas",
        "Switch to Trace",
        "Ctrl+1",
        "General",
        None,
        SwitchToAtlas
    ),
    shortcut!(
        "switch_typeset",
        "Switch to Ink",
        "Ctrl+2",
        "General",
        None,
        SwitchToTypeset
    ),
    shortcut!(
        "open_settings",
        "Go to Settings",
        "Alt+7",
        "General",
        None,
        OpenSettings
    ),
    shortcut!(
        "toggle_sidebar",
        "Toggle Sidebar",
        "Ctrl+B",
        "Trace",
        None,
        ToggleRail
    ),
    shortcut!(
        "command_palette",
        "Open Command Palette",
        "Ctrl+K",
        "General",
        None,
        OpenCommandPalette
    ),
    shortcut!(
        "command_palette_alt",
        "Open Command Palette (alternate)",
        "Ctrl+P",
        "General",
        None,
        OpenCommandPalette
    ),
    shortcut!(
        "quick_search",
        "Global Search",
        "Ctrl+Shift+F",
        "General",
        None,
        GlobalSearch
    ),
    shortcut!(
        "new_quick_note",
        "New Sticky Note",
        "Ctrl+Shift+N",
        "Trace",
        None,
        NewStickyNote
    ),
    shortcut!(
        "focus_mode",
        "Toggle Focus Mode (Hide Sidebar)",
        "F11",
        "Trace",
        None,
        ToggleFocusMode
    ),
    shortcut!(
        "open_active",
        "Open Active Item",
        "Ctrl+O",
        "Ink",
        None,
        OpenActive
    ),
    shortcut!(
        "save_active",
        "Save Active Item",
        "Ctrl+S",
        "Ink",
        None,
        SaveActive
    ),
    shortcut!(
        "save_active_as",
        "Save Active Document As",
        "Ctrl+Shift+S",
        "Ink",
        None,
        SaveActiveAs
    ),
    shortcut!(
        "screenshot_window",
        "Capture Window Screenshot",
        "Ctrl+Shift+Y",
        "General",
        None,
        CaptureVisibleScreenshot
    ),
    shortcut!(
        "screenshot_page",
        "Capture Full-page Screenshot",
        "Ctrl+Shift+U",
        "General",
        None,
        CaptureFullPageScreenshot
    ),
    shortcut!(
        "quit_application",
        "Quit Graffiti",
        "Ctrl+Q",
        "General",
        None,
        QuitApplication
    ),
    shortcut!(
        "close_modal",
        "Close Dialog or Modal",
        "Escape",
        "General",
        None,
        CloseActiveModal
    ),
    shortcut!(
        "focus_next",
        "Focus Next Control",
        "Tab",
        "General",
        None,
        FocusNext
    ),
    shortcut!(
        "focus_previous",
        "Focus Previous Control",
        "Shift+Tab",
        "General",
        None,
        FocusPrev
    ),
    shortcut!(
        "palette_next",
        "Next Command",
        "Down",
        "General",
        Some("CommandPalette"),
        PaletteNext
    ),
    shortcut!(
        "palette_previous",
        "Previous Command",
        "Up",
        "General",
        Some("CommandPalette"),
        PalettePrevious
    ),
    shortcut!(
        "palette_confirm",
        "Run Command",
        "Enter",
        "General",
        Some("CommandPalette"),
        PaletteConfirm
    ),
    shortcut!(
        "atlas_select",
        "Select Tool",
        "V",
        "Trace",
        ATLAS_CANVAS,
        AtlasSelectTool
    ),
    shortcut!(
        "atlas_pan",
        "Pan Tool",
        "H",
        "Trace",
        ATLAS_CANVAS,
        AtlasPanTool
    ),
    shortcut!(
        "atlas_temp_pan",
        "Hold to Pan Board",
        "Space",
        "Trace",
        ATLAS_CANVAS,
        AtlasTemporaryPan
    ),
    shortcut!(
        "atlas_connect",
        "Connect Tool",
        "C",
        "Trace",
        ATLAS_CANVAS,
        AtlasConnectTool
    ),
    shortcut!(
        "atlas_insert",
        "Insert Tool",
        "A",
        "Trace",
        ATLAS_CANVAS,
        AtlasInsertTool
    ),
    shortcut!(
        "atlas_group",
        "Group Selection",
        "G",
        "Trace",
        ATLAS_CANVAS,
        AtlasGroupSelection
    ),
    shortcut!(
        "atlas_add_note",
        "New Sticky Note Tool",
        "N",
        "Trace",
        ATLAS_CANVAS,
        AtlasAddNote
    ),
    shortcut!(
        "atlas_minimap",
        "Toggle Minimap",
        "M",
        "Trace",
        ATLAS_CANVAS,
        AtlasToggleMinimap
    ),
    shortcut!(
        "atlas_undo",
        "Undo Trace Change",
        "Ctrl+Z",
        "Trace",
        ATLAS_CANVAS,
        AtlasUndo
    ),
    shortcut!(
        "atlas_redo",
        "Redo Trace Change",
        "Ctrl+Shift+Z",
        "Trace",
        ATLAS_CANVAS,
        AtlasRedo
    ),
    shortcut!(
        "atlas_redo_alt",
        "Redo Trace Change (alternate)",
        "Ctrl+Y",
        "Trace",
        ATLAS_CANVAS,
        AtlasRedo
    ),
    shortcut!(
        "atlas_delete_selection",
        "Delete Selected Item",
        "Delete",
        "Trace",
        ATLAS_CANVAS,
        AtlasDeleteSelection
    ),
    shortcut!(
        "atlas_delete_selection_alt",
        "Delete Selected Item (alternate)",
        "Backspace",
        "Trace",
        ATLAS_CANVAS,
        AtlasDeleteSelection
    ),
    shortcut!(
        "atlas_zoom_in",
        "Zoom In",
        "Ctrl+Plus",
        "Trace",
        ATLAS_CANVAS,
        AtlasZoomIn
    ),
    shortcut!(
        "atlas_zoom_in_shift",
        "Zoom In (alternate)",
        "Ctrl+Shift+Plus",
        "Trace",
        ATLAS_CANVAS,
        AtlasZoomIn
    ),
    shortcut!(
        "atlas_zoom_out",
        "Zoom Out",
        "Ctrl+-",
        "Trace",
        ATLAS_CANVAS,
        AtlasZoomOut
    ),
    shortcut!(
        "atlas_zoom_reset",
        "Reset Zoom",
        "Ctrl+0",
        "Trace",
        ATLAS_CANVAS,
        AtlasZoomReset
    ),
    shortcut!(
        "atlas_fit_all",
        "Fit to Screen",
        "Shift+1",
        "Trace",
        ATLAS_CANVAS,
        AtlasFitAll
    ),
    shortcut!(
        "atlas_center_selection",
        "Center Selection",
        "Shift+2",
        "Trace",
        ATLAS_CANVAS,
        AtlasCenterSelection
    ),
    shortcut!(
        "atlas_center_entry",
        "Center on Entry",
        "Home",
        "Trace",
        ATLAS_CANVAS,
        AtlasCenterEntry
    ),
    shortcut!(
        "atlas_pan_left",
        "Pan Board Left",
        "Left",
        "Trace",
        ATLAS_CANVAS,
        AtlasPanLeft
    ),
    shortcut!(
        "atlas_pan_right",
        "Pan Board Right",
        "Right",
        "Trace",
        ATLAS_CANVAS,
        AtlasPanRight
    ),
    shortcut!(
        "atlas_pan_up",
        "Pan Board Up",
        "Up",
        "Trace",
        ATLAS_CANVAS,
        AtlasPanUp
    ),
    shortcut!(
        "atlas_pan_down",
        "Pan Board Down",
        "Down",
        "Trace",
        ATLAS_CANVAS,
        AtlasPanDown
    ),
    shortcut!(
        "typeset_outline",
        "Toggle Document Outline",
        "Ctrl+Shift+O",
        "Ink",
        None,
        TypesetToggleOutline
    ),
    shortcut!(
        "typeset_toggle_editing",
        "Toggle Ink Editing",
        "Ctrl+E",
        "Ink",
        Some("Typeset"),
        TypesetToggleEditing
    ),
    shortcut!(
        "typeset_file_menu",
        "Open File Actions",
        "Alt+F",
        "Ink",
        None,
        TypesetFileMenu
    ),
    shortcut!(
        "typeset_close_tab",
        "Close Document Tab",
        "Ctrl+W",
        "Ink",
        None,
        TypesetCloseTab
    ),
    shortcut!(
        "typeset_reopen_tab",
        "Reopen Closed Document",
        "Ctrl+Shift+T",
        "Ink",
        None,
        TypesetReopenTab
    ),
    shortcut!(
        "typeset_next_tab",
        "Next Document Tab",
        "Ctrl+Tab",
        "Ink",
        None,
        TypesetNextTab
    ),
    shortcut!(
        "typeset_previous_tab",
        "Previous Document Tab",
        "Ctrl+Shift+Tab",
        "Ink",
        None,
        TypesetPreviousTab
    ),
];

impl ShortcutAction {
    fn build(self) -> Box<dyn gpui::Action> {
        match self {
            Self::SwitchToAtlas => Box::new(SwitchToAtlas),
            Self::SwitchToTypeset => Box::new(SwitchToTypeset),
            Self::OpenSettings => Box::new(OpenSettings),
            Self::ToggleRail => Box::new(ToggleRail),
            Self::OpenCommandPalette => Box::new(OpenCommandPalette),
            Self::GlobalSearch => Box::new(GlobalSearch),
            Self::NewStickyNote => Box::new(NewStickyNote),
            Self::ToggleFocusMode => Box::new(ToggleFocusMode),
            Self::OpenActive => Box::new(OpenActive),
            Self::SaveActive => Box::new(SaveActive),
            Self::SaveActiveAs => Box::new(SaveActiveAs),
            Self::AtlasSelectTool => Box::new(AtlasSelectTool),
            Self::AtlasPanTool => Box::new(AtlasPanTool),
            Self::AtlasTemporaryPan => Box::new(AtlasTemporaryPan),
            Self::AtlasConnectTool => Box::new(AtlasConnectTool),
            Self::AtlasInsertTool => Box::new(AtlasInsertTool),
            Self::AtlasGroupSelection => Box::new(AtlasGroupSelection),
            Self::AtlasAddNote => Box::new(AtlasAddNote),
            Self::AtlasToggleMinimap => Box::new(AtlasToggleMinimap),
            Self::AtlasZoomIn => Box::new(AtlasZoomIn),
            Self::AtlasZoomOut => Box::new(AtlasZoomOut),
            Self::AtlasZoomReset => Box::new(AtlasZoomReset),
            Self::AtlasFitAll => Box::new(AtlasFitAll),
            Self::AtlasCenterSelection => Box::new(AtlasCenterSelection),
            Self::AtlasCenterEntry => Box::new(AtlasCenterEntry),
            Self::AtlasPanLeft => Box::new(AtlasPanLeft),
            Self::AtlasPanRight => Box::new(AtlasPanRight),
            Self::AtlasPanUp => Box::new(AtlasPanUp),
            Self::AtlasPanDown => Box::new(AtlasPanDown),
            Self::AtlasUndo => Box::new(AtlasUndo),
            Self::AtlasRedo => Box::new(AtlasRedo),
            Self::AtlasDeleteSelection => Box::new(AtlasDeleteSelection),
            Self::PaletteNext => Box::new(PaletteNext),
            Self::PalettePrevious => Box::new(PalettePrevious),
            Self::PaletteConfirm => Box::new(PaletteConfirm),
            Self::TypesetToggleOutline => Box::new(TypesetToggleOutline),
            Self::TypesetToggleEditing => Box::new(TypesetToggleEditing),
            Self::TypesetFileMenu => Box::new(TypesetFileMenu),
            Self::TypesetCloseTab => Box::new(TypesetCloseTab),
            Self::TypesetReopenTab => Box::new(TypesetReopenTab),
            Self::TypesetNextTab => Box::new(TypesetNextTab),
            Self::TypesetPreviousTab => Box::new(TypesetPreviousTab),
            Self::CaptureVisibleScreenshot => Box::new(CaptureVisibleScreenshot),
            Self::CaptureFullPageScreenshot => Box::new(CaptureFullPageScreenshot),
            Self::QuitApplication => Box::new(QuitApplication),
            Self::CloseActiveModal => Box::new(CloseActiveModal),
            Self::FocusNext => Box::new(FocusNext),
            Self::FocusPrev => Box::new(FocusPrev),
        }
    }
}

pub fn normalize_shortcut_combo(raw: &str) -> String {
    let mut has_ctrl = false;
    let mut has_alt = false;
    let mut has_shift = false;
    let mut key_token = String::new();

    for raw_part in raw.split('+') {
        let part = raw_part.trim();
        if part.is_empty() {
            continue;
        }
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => has_ctrl = true,
            "alt" | "option" => has_alt = true,
            "shift" => has_shift = true,
            "+" | "=" | "plus" => key_token = "Plus".to_string(),
            _ => {
                if part.len() == 1 {
                    key_token = part.to_ascii_uppercase();
                } else if part.eq_ignore_ascii_case("escape") || part.eq_ignore_ascii_case("esc") {
                    key_token = "Escape".to_string();
                } else if part.len() >= 2
                    && (part.starts_with('f') || part.starts_with('F'))
                    && part[1..].chars().all(|c| c.is_ascii_digit())
                {
                    key_token = part.to_ascii_uppercase();
                } else {
                    let mut chars = part.chars();
                    if let Some(first) = chars.next() {
                        key_token = format!("{}{}", first.to_ascii_uppercase(), chars.as_str());
                    }
                }
            }
        }
    }

    if key_token.is_empty() {
        return String::new();
    }

    let mut ordered = Vec::new();
    if has_ctrl {
        ordered.push("Ctrl".to_string());
    }
    if has_alt {
        ordered.push("Alt".to_string());
    }
    if has_shift {
        ordered.push("Shift".to_string());
    }
    ordered.push(key_token);
    ordered.join("+")
}

pub fn combo_to_gpui_keystroke(combo: &str) -> Option<String> {
    let normalized = normalize_shortcut_combo(combo);
    if normalized.is_empty() {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    let tokens: Vec<&str> = normalized.split('+').collect();
    for (idx, tok) in tokens.iter().enumerate() {
        if idx + 1 < tokens.len() {
            parts.push(tok.to_ascii_lowercase());
        } else {
            let key = match tok.to_ascii_lowercase().as_str() {
                "escape" | "esc" => "escape".to_string(),
                "space" | " " => "space".to_string(),
                "plus" => "=".to_string(),
                other => other.to_string(),
            };
            parts.push(key);
        }
    }
    Some(parts.join("-"))
}

pub fn resolve_effective_shortcuts(
    overrides: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for def in CUSTOMIZABLE_SHORTCUTS {
        let custom = overrides.get(def.id).and_then(|binding| {
            let normalized = normalize_shortcut_combo(binding);
            (binding.trim().is_empty() || !normalized.is_empty()).then_some(normalized)
        });
        out.insert(
            def.id.to_string(),
            custom.unwrap_or_else(|| def.default_combo.to_string()),
        );
    }
    out
}

pub fn register_keybindings_from_settings(settings: &AppSettings, cx: &mut App) {
    let effective = resolve_effective_shortcuts(&settings.shortcuts);
    cx.clear_key_bindings();
    let bindings = CUSTOMIZABLE_SHORTCUTS
        .iter()
        .filter_map(|def| {
            let combo = effective.get(def.id)?;
            let key = combo_to_gpui_keystroke(combo)?;
            let context = def
                .context
                .and_then(|value| KeyBindingContextPredicate::parse(value).ok().map(Rc::new));
            KeyBinding::load(&key, def.action.build(), context, false, None, cx).ok()
        })
        .collect::<Vec<_>>();
    cx.bind_keys(bindings);
    cx.bind_keys([KeyBinding::new(
        "enter",
        crate::typeset::prose::CommitProseEdit,
        Some("TypesetProseInput"),
    )]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{KeyBindingContextPredicate, KeyContext};

    fn stack(layers: &[&str]) -> Vec<KeyContext> {
        layers
            .iter()
            .map(|layer| KeyContext::parse(layer).expect("valid key context"))
            .collect()
    }

    #[test]
    fn atlas_shortcuts_require_atlas_without_text_input() {
        let predicate =
            KeyBindingContextPredicate::parse(ATLAS_CANVAS.unwrap()).expect("valid predicate");
        assert!(predicate.eval(&stack(&["GraphiteShell Atlas"])));
        assert!(predicate.eval(&stack(&["GraphiteShell Atlas", "Atlas"])));
        assert!(!predicate.eval(&stack(&["GraphiteShell Atlas", "Atlas", "TextInput"])));
        assert!(!predicate.eval(&stack(&["GraphiteShell Typeset", "Typeset"])));
        assert!(!predicate.eval(&stack(&["GraphiteShell Settings"])));
    }
}
