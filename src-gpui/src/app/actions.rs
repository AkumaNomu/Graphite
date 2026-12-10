use std::collections::BTreeMap;

use gpui::{App, KeyBinding, actions};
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
        PaletteNext,
        PalettePrevious,
        PaletteConfirm,
        TypesetToggleOutline,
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReferenceShortcutDef {
    pub label: &'static str,
    pub combo: &'static str,
    pub category: &'static str,
    pub description: Option<&'static str>,
}

pub const CUSTOMIZABLE_SHORTCUTS: &[CustomizableShortcutDef] = &[
    CustomizableShortcutDef {
        id: "command_palette",
        label: "Open Command Palette",
        default_combo: "Ctrl+K",
        category: "General",
    },
    CustomizableShortcutDef {
        id: "quick_search",
        label: "Global Search",
        default_combo: "Ctrl+Shift+F",
        category: "General",
    },
    CustomizableShortcutDef {
        id: "toggle_sidebar",
        label: "Toggle Sidebar",
        default_combo: "Ctrl+B",
        category: "Atlas",
    },
    CustomizableShortcutDef {
        id: "new_quick_note",
        label: "New Sticky Note",
        default_combo: "Ctrl+Shift+N",
        category: "Atlas",
    },
    CustomizableShortcutDef {
        id: "focus_mode",
        label: "Toggle Focus Mode (Hide Sidebar)",
        default_combo: "F11",
        category: "Atlas",
    },
    CustomizableShortcutDef {
        id: "open_settings",
        label: "Go to Settings",
        default_combo: "Alt+7",
        category: "General",
    },
];

pub const REFERENCE_SHORTCUTS: &[ReferenceShortcutDef] = &[
    ReferenceShortcutDef {
        label: "Undo Atlas change",
        combo: "Ctrl+Z",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Redo Atlas change",
        combo: "Ctrl+Shift+Z",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Zoom in",
        combo: "Ctrl++",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Zoom out",
        combo: "Ctrl+-",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Reset zoom",
        combo: "Ctrl+0",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Hold to pan board",
        combo: "Space",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Fit to screen",
        combo: "Shift+1",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Center selection",
        combo: "Shift+2",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Center on entry",
        combo: "Home",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Toggle minimap",
        combo: "M",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Pan board",
        combo: "Arrow keys",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Select tool",
        combo: "V",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Pan tool",
        combo: "H",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Connect tool",
        combo: "C",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Insert tool",
        combo: "A",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Group tool",
        combo: "G",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Sticky note tool",
        combo: "N",
        category: "Atlas",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Open document",
        combo: "Ctrl+O",
        category: "Typeset",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Toggle document outline",
        combo: "Ctrl+Shift+O",
        category: "Typeset",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Close document tab",
        combo: "Ctrl+W",
        category: "Typeset",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Reopen closed document",
        combo: "Ctrl+Shift+T",
        category: "Typeset",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Next document tab",
        combo: "Ctrl+Tab",
        category: "Typeset",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Previous document tab",
        combo: "Ctrl+Shift+Tab",
        category: "Typeset",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Open file actions",
        combo: "Alt+F",
        category: "Typeset",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Full-page screenshot",
        combo: "Ctrl+Shift+U",
        category: "General",
        description: None,
    },
    ReferenceShortcutDef {
        label: "Window screenshot",
        combo: "Ctrl+Shift+Y",
        category: "General",
        description: None,
    },
];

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
                "+" | "plus" => "=".to_string(),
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
    let load_combo = |id: &str, fallback: &'static str, action: Box<dyn gpui::Action>| {
        let combo = effective.get(id)?;
        if combo.is_empty() {
            return None;
        }
        let key = combo_to_gpui_keystroke(combo).unwrap_or_else(|| fallback.to_string());
        Some(
            KeyBinding::load(&key, action.boxed_clone(), None, false, None, cx).unwrap_or_else(
                |_| {
                    KeyBinding::load(fallback, action, None, false, None, cx)
                        .expect("static fallback keybinding is valid")
                },
            ),
        )
    };

    let customizable = [
        load_combo("open_settings", "alt-7", Box::new(OpenSettings)),
        load_combo("toggle_sidebar", "ctrl-b", Box::new(ToggleRail)),
        load_combo("command_palette", "ctrl-k", Box::new(OpenCommandPalette)),
        Some(KeyBinding::new("ctrl-p", OpenCommandPalette, None)),
        load_combo("quick_search", "ctrl-shift-f", Box::new(GlobalSearch)),
        load_combo("new_quick_note", "ctrl-shift-n", Box::new(NewStickyNote)),
        load_combo("focus_mode", "f11", Box::new(ToggleFocusMode)),
    ];
    cx.bind_keys([
        // Workspace switching and shell commands.
        KeyBinding::new("ctrl-1", SwitchToAtlas, None),
        KeyBinding::new("ctrl-2", SwitchToTypeset, None),
    ]);
    cx.bind_keys(customizable.into_iter().flatten());
    cx.bind_keys([
        KeyBinding::new("ctrl-o", OpenActive, None),
        KeyBinding::new("ctrl-s", SaveActive, None),
        KeyBinding::new("ctrl-shift-y", CaptureVisibleScreenshot, None),
        KeyBinding::new("ctrl-shift-u", CaptureFullPageScreenshot, None),
        KeyBinding::new("ctrl-q", QuitApplication, None),
        KeyBinding::new("escape", CloseActiveModal, None),
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrev, None),
        // Command palette navigation.
        KeyBinding::new("down", PaletteNext, None),
        KeyBinding::new("up", PalettePrevious, None),
        KeyBinding::new("enter", PaletteConfirm, None),
        // Atlas canvas.
        KeyBinding::new("v", AtlasSelectTool, ATLAS_CANVAS),
        KeyBinding::new("h", AtlasPanTool, ATLAS_CANVAS),
        KeyBinding::new("space", AtlasTemporaryPan, ATLAS_CANVAS),
        KeyBinding::new("c", AtlasConnectTool, ATLAS_CANVAS),
        KeyBinding::new("a", AtlasInsertTool, ATLAS_CANVAS),
        KeyBinding::new("g", AtlasGroupSelection, ATLAS_CANVAS),
        KeyBinding::new("n", AtlasAddNote, ATLAS_CANVAS),
        KeyBinding::new("m", AtlasToggleMinimap, ATLAS_CANVAS),
        KeyBinding::new("ctrl-z", AtlasUndo, ATLAS_CANVAS),
        KeyBinding::new("ctrl-shift-z", AtlasRedo, ATLAS_CANVAS),
        KeyBinding::new("ctrl-y", AtlasRedo, ATLAS_CANVAS),
        KeyBinding::new("ctrl-=", AtlasZoomIn, ATLAS_CANVAS),
        KeyBinding::new("ctrl-shift-=", AtlasZoomIn, ATLAS_CANVAS),
        KeyBinding::new("ctrl--", AtlasZoomOut, ATLAS_CANVAS),
        KeyBinding::new("ctrl-0", AtlasZoomReset, ATLAS_CANVAS),
        KeyBinding::new("shift-1", AtlasFitAll, ATLAS_CANVAS),
        KeyBinding::new("shift-2", AtlasCenterSelection, ATLAS_CANVAS),
        KeyBinding::new("home", AtlasCenterEntry, ATLAS_CANVAS),
        KeyBinding::new("left", AtlasPanLeft, ATLAS_CANVAS),
        KeyBinding::new("right", AtlasPanRight, ATLAS_CANVAS),
        KeyBinding::new("up", AtlasPanUp, ATLAS_CANVAS),
        KeyBinding::new("down", AtlasPanDown, ATLAS_CANVAS),
        // Typeset read-only reader.
        KeyBinding::new("ctrl-shift-o", TypesetToggleOutline, None),
        KeyBinding::new("alt-f", TypesetFileMenu, None),
        KeyBinding::new("ctrl-w", TypesetCloseTab, None),
        KeyBinding::new("ctrl-shift-t", TypesetReopenTab, None),
        KeyBinding::new("ctrl-tab", TypesetNextTab, None),
        KeyBinding::new("ctrl-shift-tab", TypesetPreviousTab, None),
    ]);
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
