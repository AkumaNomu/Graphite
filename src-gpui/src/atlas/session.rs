use std::collections::{BTreeMap, HashMap, HashSet};

use graphite_core::vault::{VaultResourceViewport, VaultSessionState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtlasScope {
    Board,
    Collection(String),
    Resource(String),
    DesignSystem,
}

impl AtlasScope {
    pub fn shows_board(&self) -> bool {
        matches!(self, Self::Board | Self::Collection(_) | Self::DesignSystem)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageDisplayMode {
    #[default]
    Normal,
    Compact,
}

impl PageDisplayMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Compact => "Compact",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Normal => Self::Compact,
            Self::Compact => Self::Normal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TraceViewportMode {
    #[default]
    Desktop,
    Mobile,
}

impl TraceViewportMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Desktop => "Desktop",
            Self::Mobile => "Mobile",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResourceDraft {
    pub draft_key: String,
    pub identity: String,
    pub original_fingerprint: Option<String>,
    pub base_value: serde_json::Value,
    pub edited_value: serde_json::Value,
    pub dirty: bool,
    pub source_changed: bool,
}

#[derive(Debug, Clone)]
pub struct AtlasSessionController {
    pub scope: AtlasScope,
    pub history_back: Vec<AtlasScope>,
    pub history_forward: Vec<AtlasScope>,
    pub open_tabs: Vec<String>,
    pub active_tab: Option<String>,
    pub expanded_rows: HashSet<String>,
    pub drafts: HashMap<String, ResourceDraft>,
    pub tab_viewports: BTreeMap<String, VaultResourceViewport>,
    pub collapsed_frames: HashSet<String>,
}

impl Default for AtlasSessionController {
    fn default() -> Self {
        Self {
            scope: AtlasScope::Board,
            history_back: Vec::new(),
            history_forward: Vec::new(),
            open_tabs: Vec::new(),
            active_tab: None,
            expanded_rows: HashSet::new(),
            drafts: HashMap::new(),
            tab_viewports: BTreeMap::new(),
            collapsed_frames: HashSet::new(),
        }
    }
}

impl AtlasSessionController {
    pub fn draft_key(vault_root: &str, identity: &str) -> String {
        format!("{vault_root}::{identity}")
    }

    pub fn navigate(&mut self, next: AtlasScope) {
        if self.scope != next {
            self.history_back.push(self.scope.clone());
            if self.history_back.len() > 64 {
                self.history_back.remove(0);
            }
            self.history_forward.clear();
            self.scope = next;
        }
    }

    pub fn go_back(&mut self) -> bool {
        if let Some(prev) = self.history_back.pop() {
            self.history_forward.push(self.scope.clone());
            self.scope = prev;
            true
        } else {
            false
        }
    }

    pub fn go_forward(&mut self) -> bool {
        if let Some(next) = self.history_forward.pop() {
            self.history_back.push(self.scope.clone());
            self.scope = next;
            true
        } else {
            false
        }
    }

    pub fn open_resource_tab(&mut self, identity: &str) {
        if !self.open_tabs.iter().any(|id| id == identity) {
            self.open_tabs.push(identity.to_string());
        }
        self.active_tab = Some(identity.to_string());
    }

    pub fn close_resource_tab(&mut self, identity: &str) {
        if let Some(idx) = self.open_tabs.iter().position(|id| id == identity) {
            self.open_tabs.remove(idx);
            self.tab_viewports.remove(identity);
            if self.active_tab.as_deref() == Some(identity) {
                self.active_tab = self
                    .open_tabs
                    .get(idx.min(self.open_tabs.len().saturating_sub(1)))
                    .cloned();
            }
        }
    }

    pub fn toggle_row_expanded(&mut self, row_key: &str) {
        if !self.expanded_rows.insert(row_key.to_string()) {
            self.expanded_rows.remove(row_key);
        }
    }

    pub fn apply_loaded_session(&mut self, session: &VaultSessionState) {
        self.open_tabs = session.open_tabs.clone();
        self.active_tab = session.selected_identity.clone();
        self.expanded_rows = session
            .expanded_rows
            .iter()
            .filter_map(|(k, v)| (*v).then_some(k.clone()))
            .collect();
        self.collapsed_frames = session
            .collapsed_frames
            .iter()
            .filter_map(|(k, v)| (*v).then_some(k.clone()))
            .collect();
        self.tab_viewports = session.resource_viewports.clone();
    }

    pub fn to_vault_session(&self, mut base: VaultSessionState) -> VaultSessionState {
        // The vault session format supports at most 16 tabs. Keep the most recent
        // tabs and ensure the active tab survives without closing any live tabs.
        const MAX_SAVED_TABS: usize = 16;
        let start = self.open_tabs.len().saturating_sub(MAX_SAVED_TABS);
        base.open_tabs = self.open_tabs[start..].to_vec();
        if let Some(active) = &self.active_tab
            && self.open_tabs.contains(active)
            && !base.open_tabs.contains(active)
        {
            base.open_tabs.remove(0);
            base.open_tabs.insert(0, active.clone());
        }
        base.selected_identity = self
            .active_tab
            .as_ref()
            .filter(|active| base.open_tabs.contains(active))
            .cloned();
        base.expanded_rows = self
            .expanded_rows
            .iter()
            .map(|k| (k.clone(), true))
            .collect();
        base.collapsed_frames = self
            .collapsed_frames
            .iter()
            .map(|k| (k.clone(), true))
            .collect();
        base.resource_viewports = self
            .tab_viewports
            .iter()
            .filter(|(identity, _)| base.open_tabs.contains(identity))
            .map(|(identity, viewport)| (identity.clone(), viewport.clone()))
            .collect();
        base
    }

    pub fn reconcile_with_snapshot(
        &mut self,
        vault_root: &str,
        live_identities: &HashSet<String>,
        fingerprints: &HashMap<String, Option<String>>,
    ) {
        self.open_tabs.retain(|id| live_identities.contains(id));
        self.tab_viewports
            .retain(|id, _| self.open_tabs.contains(id));
        if let Some(active) = &self.active_tab
            && !live_identities.contains(active)
        {
            self.active_tab = self.open_tabs.first().cloned();
        }
        for (id, fp) in fingerprints {
            let key = Self::draft_key(vault_root, id);
            if let Some(draft) = self.drafts.get_mut(&key)
                && draft.original_fingerprint != *fp
            {
                draft.source_changed = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_session_bounds_tabs_and_keeps_active_tab() {
        let mut session = AtlasSessionController::default();
        for i in 0..20 {
            session.open_resource_tab(&format!("page:{i}"));
        }
        session.open_resource_tab("page:0");
        let saved = session.to_vault_session(VaultSessionState::default());
        assert_eq!(session.open_tabs.len(), 20);
        assert_eq!(saved.open_tabs.len(), 16);
        assert!(saved.open_tabs.contains(&"page:0".to_string()));
        assert_eq!(saved.selected_identity.as_deref(), Some("page:0"));
        assert!(
            saved
                .resource_viewports
                .keys()
                .all(|id| saved.open_tabs.contains(id))
        );
    }
}
