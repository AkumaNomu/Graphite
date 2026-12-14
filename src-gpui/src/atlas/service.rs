use std::path::Path;
use std::sync::Arc;

use graphite_core::error::AppError;
use graphite_core::state::AppState;
use graphite_core::vault::{
    VaultAssetContent, VaultBatchMutationResult, VaultBoard, VaultBoardRead, VaultBoardWrite,
    VaultCanvasLayout, VaultChangeBatch, VaultConflictReview, VaultCreateResourceResult,
    VaultInitPreview, VaultManifest, VaultMutationResult, VaultResource, VaultResourcePatch,
    VaultSessionState, VaultSnapshot, VaultStagedOperationReview,
};

/// Direct typed adapter over `graphite_core::vault::VaultService`.
#[derive(Clone)]
pub struct AtlasVaultService {
    state: Arc<AppState>,
}

impl AtlasVaultService {
    pub fn new(state: Arc<AppState>) -> Self {
        Self { state }
    }

    fn default_manifest(root: &Path, name: Option<&str>) -> VaultManifest {
        let fallback = root
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Graffiti Vault");
        VaultManifest {
            format: "graphite.blueprint".to_string(),
            version: 1,
            id: "graphite-vault".to_string(),
            name: name.unwrap_or(fallback).to_string(),
            description: None,
            platforms: vec!["web".to_string()],
            entry: None,
        }
    }

    pub fn preview_initialization(&self, root: &Path) -> Result<VaultInitPreview, AppError> {
        let manifest = Self::default_manifest(root, None);
        self.state.vaults.preview_initialization(root, manifest)
    }

    pub fn initialize_vault(
        &self,
        root: &Path,
        name: Option<&str>,
    ) -> Result<VaultSnapshot, AppError> {
        let manifest = Self::default_manifest(root, name);
        self.state.vaults.initialize_vault(root, manifest)
    }

    pub fn open_vault(&self, root: &Path) -> Result<VaultSnapshot, AppError> {
        self.state.vaults.open_vault(root)
    }

    pub fn close_vault(&self, handle: &str) -> Result<(), AppError> {
        self.state.vaults.close_vault(handle)
    }

    pub fn poll_changes(&self, handle: &str) -> Result<Option<VaultChangeBatch>, AppError> {
        self.state.vaults.poll_changes(handle)
    }

    pub fn read_resource(&self, handle: &str, identity: &str) -> Result<VaultResource, AppError> {
        self.state.vaults.read_resource(handle, identity)
    }

    pub fn read_asset(&self, handle: &str, identity: &str) -> Result<VaultAssetContent, AppError> {
        self.state.vaults.read_asset(handle, identity)
    }

    pub fn replace_asset(
        &self,
        handle: &str,
        identity: &str,
        expected_fingerprint: &str,
        replacement_path: &Path,
    ) -> Result<VaultSnapshot, AppError> {
        self.state
            .vaults
            .replace_asset(handle, identity, expected_fingerprint, replacement_path)
    }

    pub fn read_board(&self, handle: &str) -> Result<VaultBoardRead, AppError> {
        self.state.vaults.read_board(handle)
    }

    pub fn save_board(
        &self,
        handle: &str,
        board: VaultBoard,
        expected_fingerprint: Option<String>,
    ) -> Result<VaultBoardWrite, AppError> {
        self.state
            .vaults
            .save_board(handle, board, expected_fingerprint)
    }

    pub fn commit_board_arrangement(
        &self,
        handle: &str,
        board: VaultBoard,
        expected_fingerprint: Option<String>,
    ) -> Result<VaultBatchMutationResult, AppError> {
        self.state
            .vaults
            .commit_board_arrangement(handle, board, expected_fingerprint)
    }

    pub fn read_layout(&self, handle: &str) -> Result<VaultCanvasLayout, AppError> {
        self.state.vaults.read_layout(handle)
    }

    pub fn save_layout(&self, handle: &str, layout: VaultCanvasLayout) -> Result<(), AppError> {
        self.state.vaults.save_layout(handle, layout).map(|_| ())
    }

    pub fn read_session(&self, handle: &str) -> Result<VaultSessionState, AppError> {
        self.state.vaults.read_session(handle)
    }

    pub fn save_session(&self, handle: &str, session: VaultSessionState) -> Result<(), AppError> {
        self.state.vaults.save_session(handle, session).map(|_| ())
    }

    pub fn apply_resource_patch(
        &self,
        handle: &str,
        identity: &str,
        patch: serde_json::Value,
        expected_fingerprint: &str,
        base_resource: Option<serde_json::Value>,
    ) -> Result<VaultMutationResult, AppError> {
        self.state.vaults.apply_resource_patch_with_base(
            handle,
            identity,
            expected_fingerprint,
            patch,
            base_resource,
        )
    }

    pub fn apply_resource_patches(
        &self,
        handle: &str,
        patches: Vec<VaultResourcePatch>,
    ) -> Result<VaultBatchMutationResult, AppError> {
        self.state.vaults.apply_resource_patches(handle, patches)
    }

    pub fn create_resource(
        &self,
        handle: &str,
        kind: &str,
        id: &str,
        name: Option<&str>,
        initial: Option<serde_json::Value>,
    ) -> Result<VaultCreateResourceResult, AppError> {
        let mut obj = initial
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        obj.insert("kind".to_string(), serde_json::json!(kind));
        obj.insert("id".to_string(), serde_json::json!(id));
        if let Some(n) = name {
            obj.insert("name".to_string(), serde_json::json!(n));
        }
        if kind == "page" {
            let has_states = obj
                .get("states")
                .and_then(serde_json::Value::as_array)
                .is_some_and(|states| !states.is_empty());
            if !has_states {
                obj.insert("states".to_string(), serde_json::json!(["default"]));
            }
        }
        self.state
            .vaults
            .create_resource(handle, serde_json::Value::Object(obj))
    }

    pub fn delete_resource(
        &self,
        handle: &str,
        identity: &str,
        expected_fingerprint: &str,
    ) -> Result<VaultSnapshot, AppError> {
        self.state
            .vaults
            .delete_resource(handle, identity, expected_fingerprint)
    }

    pub fn undo_resource_edit(&self, handle: &str) -> Result<VaultMutationResult, AppError> {
        self.state.vaults.undo_resource_edit(handle)
    }

    pub fn redo_resource_edit(&self, handle: &str) -> Result<VaultMutationResult, AppError> {
        self.state.vaults.redo_resource_edit(handle)
    }

    pub fn inspect_staged_operation(
        &self,
        handle: &str,
        operation_id: &str,
        file_limit: usize,
    ) -> Result<VaultStagedOperationReview, AppError> {
        self.state
            .vaults
            .inspect_staged_operation(handle, operation_id, file_limit)
    }

    pub fn resolve_staged_operation(
        &self,
        handle: &str,
        operation_id: &str,
        resolution: &str,
    ) -> Result<VaultBatchMutationResult, AppError> {
        self.state
            .vaults
            .resolve_staged_operation(handle, operation_id, resolution)
    }

    pub fn inspect_conflict(
        &self,
        handle: &str,
        conflict_id: &str,
    ) -> Result<VaultConflictReview, AppError> {
        self.state.vaults.inspect_conflict(handle, conflict_id)
    }

    pub fn resolve_conflict(
        &self,
        handle: &str,
        conflict_id: &str,
        resolution: &str,
        merged_value: Option<serde_json::Value>,
    ) -> Result<VaultMutationResult, AppError> {
        self.state
            .vaults
            .resolve_conflict(handle, conflict_id, resolution, merged_value)
    }

    pub fn set_entry_page(&self, handle: &str, identity: &str) -> Result<VaultSnapshot, AppError> {
        self.state.vaults.set_entry_page(handle, identity)
    }

    pub fn set_project_name(&self, handle: &str, name: &str) -> Result<VaultSnapshot, AppError> {
        self.state.vaults.set_project_name(handle, name)
    }
}
