use std::collections::BTreeMap;

use gpui::KeyDownEvent;

use crate::app::actions::{
    CUSTOMIZABLE_SHORTCUTS, normalize_shortcut_combo, resolve_effective_shortcuts,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutConflict {
    pub combo: String,
    pub labels: Vec<&'static str>,
}

fn contexts_overlap(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (None, _) | (_, None) => true,
        (Some(a), Some(b)) => a == b,
    }
}

/// Captures a `KeyDownEvent` during shortcut recording.
/// Returns `Some(None)` on Escape (cancel), `Some(Some(""))` on Backspace (clear),
/// `Some(Some(combo))` on a valid key combo, or `None` for bare modifier presses.
pub fn capture_keystroke_combo(ev: &KeyDownEvent) -> Option<Option<String>> {
    let key = ev.keystroke.key.as_str();
    if key.eq_ignore_ascii_case("escape") {
        return Some(None);
    }
    if key.eq_ignore_ascii_case("backspace") {
        return Some(Some(String::new()));
    }
    if matches!(
        key.to_ascii_lowercase().as_str(),
        "control" | "ctrl" | "alt" | "shift" | "meta" | "super" | "win"
    ) {
        return None;
    }

    let mut parts = Vec::new();
    if ev.keystroke.modifiers.control {
        parts.push("Ctrl".to_string());
    }
    if ev.keystroke.modifiers.alt {
        parts.push("Alt".to_string());
    }
    if ev.keystroke.modifiers.shift {
        parts.push("Shift".to_string());
    }
    let key_part = if key == "+" || key == "=" {
        "Plus".to_string()
    } else if key.len() == 1 {
        key.to_ascii_uppercase()
    } else {
        key.to_string()
    };
    parts.push(key_part);
    Some(Some(normalize_shortcut_combo(&parts.join("+"))))
}

pub fn detect_shortcut_conflicts(
    workspace_drafts: &BTreeMap<String, String>,
    quick_capture: &str,
) -> Vec<ShortcutConflict> {
    let mut by_combo: BTreeMap<String, Vec<(&'static str, Option<&'static str>)>> = BTreeMap::new();
    for def in CUSTOMIZABLE_SHORTCUTS {
        let combo = workspace_drafts
            .get(def.id)
            .map(|s| normalize_shortcut_combo(s))
            .unwrap_or_default();
        if !combo.is_empty() {
            by_combo
                .entry(combo)
                .or_default()
                .push((def.label, def.context));
        }
    }
    let global_norm = normalize_shortcut_combo(quick_capture);
    if !global_norm.is_empty() {
        by_combo
            .entry(global_norm)
            .or_default()
            .push(("Quick Capture", None));
    }

    by_combo
        .into_iter()
        .filter(|(_, bindings)| {
            bindings.iter().enumerate().any(|(i, (_, context))| {
                bindings
                    .iter()
                    .skip(i + 1)
                    .any(|(_, other)| contexts_overlap(*context, *other))
            })
        })
        .map(|(combo, bindings)| ShortcutConflict {
            combo,
            labels: bindings.into_iter().map(|(label, _)| label).collect(),
        })
        .collect()
}

pub fn workspace_shortcut_conflict_label(
    id: &str,
    workspace_drafts: &BTreeMap<String, String>,
    quick_capture: &str,
) -> Option<&'static str> {
    let combo = workspace_drafts
        .get(id)
        .map(|s| normalize_shortcut_combo(s))
        .unwrap_or_default();
    if combo.is_empty() {
        return None;
    }
    for def in CUSTOMIZABLE_SHORTCUTS {
        if def.id == id {
            continue;
        }
        let other = workspace_drafts
            .get(def.id)
            .map(|s| normalize_shortcut_combo(s))
            .unwrap_or_default();
        if other == combo
            && contexts_overlap(
                def.context,
                CUSTOMIZABLE_SHORTCUTS
                    .iter()
                    .find(|item| item.id == id)
                    .and_then(|item| item.context),
            )
        {
            return Some(def.label);
        }
    }
    if normalize_shortcut_combo(quick_capture) == combo {
        return Some("Quick Capture");
    }
    None
}

pub fn global_shortcut_conflict_label(
    workspace_drafts: &BTreeMap<String, String>,
    quick_capture: &str,
) -> Option<&'static str> {
    let combo = normalize_shortcut_combo(quick_capture);
    if combo.is_empty() {
        return None;
    }
    for def in CUSTOMIZABLE_SHORTCUTS {
        let other = workspace_drafts
            .get(def.id)
            .map(|s| normalize_shortcut_combo(s))
            .unwrap_or_default();
        if other == combo {
            return Some(def.label);
        }
    }
    None
}

pub fn clean_shortcut_overrides(
    workspace_drafts: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut cleaned = BTreeMap::new();
    for def in CUSTOMIZABLE_SHORTCUTS {
        let Some(draft) = workspace_drafts.get(def.id) else {
            continue;
        };
        let norm = normalize_shortcut_combo(draft);
        if (draft.trim().is_empty() || !norm.is_empty()) && norm != def.default_combo {
            cleaned.insert(def.id.to_string(), norm);
        }
    }
    cleaned
}

pub fn effective_drafts_from_settings(
    overrides: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    resolve_effective_shortcuts(overrides)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_detects_shortcut_conflicts() {
        let mut drafts = effective_drafts_from_settings(&BTreeMap::new());
        assert!(detect_shortcut_conflicts(&drafts, "Alt+Shift+N").is_empty());

        drafts.insert("quick_search".to_string(), "ctrl + k".to_string());
        let conflicts = detect_shortcut_conflicts(&drafts, "Alt+Shift+N");
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].combo, "Ctrl+K");
        assert_eq!(
            workspace_shortcut_conflict_label("quick_search", &drafts, "Alt+Shift+N"),
            Some("Open Command Palette")
        );

        let conflicts_with_global = detect_shortcut_conflicts(&drafts, "Ctrl+B");
        assert_eq!(conflicts_with_global.len(), 2);
        assert_eq!(
            global_shortcut_conflict_label(&drafts, "Ctrl+B"),
            Some("Toggle Sidebar")
        );
    }

    #[test]
    fn clean_shortcut_overrides_filters_defaults_and_normalizes() {
        let mut drafts = effective_drafts_from_settings(&BTreeMap::new());
        assert!(clean_shortcut_overrides(&drafts).is_empty());

        drafts.insert("open_settings".to_string(), "".to_string());
        drafts.insert(
            "command_palette".to_string(),
            "ctrl + shift + p".to_string(),
        );
        let cleaned = clean_shortcut_overrides(&drafts);
        assert_eq!(cleaned.len(), 2);
        assert_eq!(cleaned["open_settings"], "");
        assert_eq!(
            cleaned.get("command_palette").map(String::as_str),
            Some("Ctrl+Shift+P")
        );
        let partial = BTreeMap::from([("open_settings".to_string(), String::new())]);
        assert_eq!(clean_shortcut_overrides(&partial), partial);
        assert_eq!(
            effective_drafts_from_settings(&partial)["open_settings"],
            ""
        );
    }

    #[test]
    fn detects_cross_conflicts_for_workspace_and_global_shortcuts() {
        let mut drafts = effective_drafts_from_settings(&BTreeMap::new());
        drafts.insert("open_settings".to_string(), "Alt+Shift+N".to_string());

        assert_eq!(
            workspace_shortcut_conflict_label("open_settings", &drafts, "Alt+Shift+N"),
            Some("Quick Capture")
        );
        assert_eq!(
            global_shortcut_conflict_label(&drafts, "alt + shift + n"),
            Some("Go to Settings")
        );
    }
}
