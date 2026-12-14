use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::AppError;

const MANIFEST_FILE: &str = "graphite.json";
const BOARD_FILE: &str = "board.json";
const MANIFEST_FORMAT: &str = "graphite.blueprint";
const MANIFEST_VERSION: u64 = 1;
const MAX_RESOURCE_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_ASSET_BYTES: u64 = 15 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultManifest {
    pub format: String,
    pub version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub platforms: Vec<String>,
    #[serde(default)]
    pub entry: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultResource {
    pub identity: String,
    pub kind: String,
    pub id: String,
    pub name: String,
    pub relative_path: String,
    pub value: Value,
    pub references: Vec<String>,
    pub fingerprint: String,
    pub stale: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultDiagnostic {
    pub code: String,
    pub message: String,
    pub relative_path: String,
    pub resource_identity: Option<String>,
    pub recovery_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultInventory {
    pub manifest: VaultManifest,
    pub resources: Vec<VaultInventoryResource>,
    pub diagnostics: Vec<VaultDiagnostic>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultInventoryResource {
    pub identity: String,
    pub name: String,
    pub relative_path: String,
    pub references: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultSnapshot {
    pub handle: String,
    pub name: String,
    pub entry: Option<String>,
    pub root_path: String,
    pub revision: u64,
    pub resources: Vec<VaultResource>,
    pub reverse_references: BTreeMap<String, Vec<String>>,
    pub conflicts: Vec<VaultConflict>,
    pub diagnostics: Vec<VaultDiagnostic>,
    pub can_undo: bool,
    pub can_redo: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultChangeBatch {
    pub revision: u64,
    pub changed_paths: Vec<String>,
    pub snapshot: VaultSnapshot,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultInitPreview {
    pub root_path: String,
    pub manifest: VaultManifest,
    pub files_to_create: Vec<String>,
    pub existing_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultConflict {
    pub id: String,
    pub identity: String,
    pub relative_path: String,
    pub expected_fingerprint: String,
    pub observed_fingerprint: String,
    pub recovery_directory: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultMutationResult {
    pub snapshot: VaultSnapshot,
    pub conflict: Option<VaultConflict>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultResourcePatch {
    pub identity: String,
    pub expected_fingerprint: String,
    pub patch: Value,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultStagedOperation {
    pub id: String,
    pub status: String,
    pub applied_paths: Vec<String>,
    pub failed_path: Option<String>,
    pub failure: Option<String>,
    pub recovery_directory: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultBatchMutationResult {
    pub snapshot: VaultSnapshot,
    pub conflict: Option<VaultConflict>,
    pub staged_operation: Option<VaultStagedOperation>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultStagedFileSummary {
    pub index: usize,
    pub path: String,
    pub applied: bool,
    pub before_fingerprint: String,
    pub after_fingerprint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultStagedFileReview {
    pub index: usize,
    pub path: String,
    pub applied: bool,
    pub before_content: String,
    pub after_content: String,
    pub current_content: Option<String>,
    pub current_fingerprint: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultStagedOperationReview {
    pub operation: VaultStagedOperation,
    pub files: Vec<VaultStagedFileSummary>,
    pub selected_file: VaultStagedFileReview,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultConflictReview {
    pub id: String,
    pub identity: String,
    pub external_content: String,
    pub intended_content: String,
    pub current_content: String,
    pub base_resource: Option<Value>,
    pub external_resource: Option<Value>,
    pub intended_resource: Option<Value>,
    pub observed_fingerprint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultAssetContent {
    pub identity: String,
    pub relative_path: String,
    pub mime_type: String,
    pub fingerprint: String,
    pub content_base64: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultCreateResourceResult {
    pub snapshot: VaultSnapshot,
    pub identity: String,
    pub conflict: Option<VaultConflict>,
    pub staged_operation: Option<VaultStagedOperation>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VaultCanvasLayout {
    pub version: u32,
    #[serde(default)]
    pub positions: BTreeMap<String, VaultNodePosition>,
    #[serde(default)]
    pub saved_views: Vec<VaultSavedView>,
    #[serde(default)]
    pub visual_groups: Vec<VaultVisualGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultSavedView {
    pub id: String,
    pub name: String,
    pub lens: String,
    #[serde(default)]
    pub focus_identity: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultVisualGroup {
    pub id: String,
    pub name: String,
    pub members: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultNodePosition {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VaultBoard {
    pub version: u32,
    #[serde(default)]
    pub positions: BTreeMap<String, VaultBoardPosition>,
    #[serde(default)]
    pub frames: Vec<VaultBoardFrame>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultBoardPosition {
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_frame_id: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultBoardFrame {
    pub id: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_frame_id: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultBoardRead {
    pub board: VaultBoard,
    pub fingerprint: Option<String>,
    pub from_legacy: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultBoardWrite {
    pub board: Option<VaultBoardRead>,
    pub conflict: Option<VaultConflict>,
    pub snapshot: VaultSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultSessionState {
    pub version: u32,
    #[serde(default)]
    pub persisted: bool,
    pub zoom: f64,
    pub pan_x: f64,
    pub pan_y: f64,
    #[serde(default)]
    pub selected_identity: Option<String>,
    #[serde(default)]
    pub open_tabs: Vec<String>,
    #[serde(default)]
    pub resource_viewports: BTreeMap<String, VaultResourceViewport>,
    #[serde(default)]
    pub expanded_rows: BTreeMap<String, bool>,
    #[serde(default)]
    pub collapsed_frames: BTreeMap<String, bool>,
    #[serde(default)]
    pub board_preferences: VaultBoardPreferences,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VaultBoardPreferences {
    pub page_mode: VaultPageMode,
    pub minimap: bool,
    pub navigation: bool,
    pub conditions: bool,
    pub components: bool,
    pub assets: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VaultPageMode {
    #[default]
    #[serde(alias = "structural", alias = "schematic")]
    Normal,
    Compact,
}

impl Default for VaultBoardPreferences {
    fn default() -> Self {
        Self {
            page_mode: VaultPageMode::default(),
            minimap: false,
            navigation: true,
            conditions: true,
            components: true,
            assets: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultResourceViewport {
    pub zoom: f64,
    pub pan_x: f64,
    pub pan_y: f64,
}

impl Default for VaultSessionState {
    fn default() -> Self {
        Self {
            version: 1,
            persisted: false,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            selected_identity: None,
            open_tabs: Vec::new(),
            resource_viewports: BTreeMap::new(),
            expanded_rows: BTreeMap::new(),
            collapsed_frames: BTreeMap::new(),
            board_preferences: VaultBoardPreferences::default(),
        }
    }
}

struct ConflictFiles<'a> {
    identity: &'a str,
    relative_path: &'a str,
    resource_location: &'a str,
    expected_fingerprint: &'a str,
    observed_fingerprint: &'a str,
    external: &'a [u8],
    intended: &'a str,
    base_resource: Option<&'a Value>,
}

#[derive(Clone)]
struct VaultEditHistory {
    identity: String,
    relative_path: String,
    created: bool,
    before: Vec<u8>,
    after: Vec<u8>,
}

#[derive(Clone)]
struct VaultDeleteHistory {
    identity: String,
    relative_path: String,
    before: Vec<u8>,
}

#[derive(Clone)]
enum VaultHistory {
    Single(VaultEditHistory),
    Deleted(VaultDeleteHistory),
    Staged(String),
}

struct StagedFileData {
    relative_path: String,
    primary_identity: String,
    before: Vec<u8>,
    before_absent: bool,
    after: Vec<u8>,
    applied: bool,
}

struct OpenVault {
    root: PathBuf,
    manifest: VaultManifest,
    handle: String,
    revision: u64,
    resources: BTreeMap<String, VaultResource>,
    reverse_references: BTreeMap<String, Vec<String>>,
    conflicts: Vec<VaultConflict>,
    diagnostics: Vec<VaultDiagnostic>,
    self_writes: BTreeMap<String, String>,
    undo_history: Vec<VaultHistory>,
    redo_history: Vec<VaultHistory>,
    pending_history: Option<(String, bool)>,
    _watcher: RecommendedWatcher,
    receiver: Receiver<notify::Result<notify::Event>>,
}

#[derive(Default)]
pub struct VaultService {
    active: Mutex<Option<OpenVault>>,
    sequence: AtomicU64,
}

impl VaultService {
    pub fn preview_initialization(
        &self,
        root: &Path,
        manifest: VaultManifest,
    ) -> Result<VaultInitPreview, AppError> {
        validate_manifest(&manifest)?;
        let root = canonical_directory(root)?;
        Ok(VaultInitPreview {
            root_path: root.display().to_string(),
            manifest,
            files_to_create: vec![MANIFEST_FILE.to_string()],
            existing_files: if root.join(MANIFEST_FILE).exists() {
                vec![MANIFEST_FILE.to_string()]
            } else {
                Vec::new()
            },
        })
    }

    pub fn initialize_vault(
        &self,
        root: &Path,
        manifest: VaultManifest,
    ) -> Result<VaultSnapshot, AppError> {
        validate_manifest(&manifest)?;
        let root = canonical_directory(root)?;
        let path = root.join(MANIFEST_FILE);
        if path.exists() {
            return Err(AppError::Application {
                code: "VAULT_FILE_EXISTS",
                message: "Graphite will not overwrite an existing graphite.json.".into(),
            });
        }
        let bytes =
            serde_json::to_vec_pretty(&manifest).map_err(|err| AppError::Infrastructure {
                code: "VAULT_SERIALIZE_ERROR",
                message: format!("failed to serialize vault manifest: {err}"),
            })?;
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut file| {
                use std::io::Write;
                file.write_all(&bytes)?;
                file.sync_all()
            })
            .map_err(|err| AppError::Infrastructure {
                code: "VAULT_CREATE_ERROR",
                message: format!("failed to create graphite.json: {err}"),
            })?;
        self.open_vault(&root)
    }

    pub fn open_vault(&self, requested_root: &Path) -> Result<VaultSnapshot, AppError> {
        let root = canonical_directory(requested_root)?;
        let manifest = read_vault_manifest(&root)?;

        let (sender, receiver) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |event| {
            let _ = sender.send(event);
        })
        .map_err(|err| AppError::Infrastructure {
            code: "VAULT_WATCHER_ERROR",
            message: format!("failed to create vault watcher: {err}"),
        })?;
        watcher
            .watch(&root, RecursiveMode::Recursive)
            .map_err(|err| AppError::Infrastructure {
                code: "VAULT_WATCHER_ERROR",
                message: format!("failed to watch selected vault: {err}"),
            })?;

        let (resources, mut diagnostics) = scan_vault(&root)?;
        diagnostics.extend(staged_operation_diagnostics(&root)?);
        let reverse_references = build_reverse_index(&resources);
        let (conflicts, conflict_diagnostics) = load_pending_conflicts(&root)?;
        diagnostics.extend(conflicts.iter().map(conflict_diagnostic));
        diagnostics.extend(conflict_diagnostics);
        let handle = format!(
            "vault-{}-{}",
            std::process::id(),
            self.sequence.fetch_add(1, Ordering::Relaxed)
        );
        let mut active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        *active = Some(OpenVault {
            root,
            manifest,
            handle,
            revision: 1,
            resources,
            reverse_references,
            conflicts,
            diagnostics,
            self_writes: BTreeMap::new(),
            undo_history: Vec::new(),
            redo_history: Vec::new(),
            pending_history: None,
            _watcher: watcher,
            receiver,
        });
        drop(active);
        self.snapshot()
    }

    pub fn snapshot(&self) -> Result<VaultSnapshot, AppError> {
        let active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_ref().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        Ok(snapshot_of(vault))
    }

    pub fn set_entry_page(&self, handle: &str, identity: &str) -> Result<VaultSnapshot, AppError> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_mut().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        if !vault
            .resources
            .get(identity)
            .is_some_and(|page| page.kind == "page")
        {
            return Err(AppError::validation(
                "entry must reference an existing page",
            ));
        }
        let path = vault.root.join(MANIFEST_FILE);
        let bytes = read_optional_spec_file(&vault.root, &path)?
            .ok_or_else(|| AppError::validation("vault manifest is missing"))?;
        let mut manifest: Value = serde_json::from_slice(&bytes)
            .map_err(|err| AppError::validation(format!("vault manifest is invalid: {err}")))?;
        let object = manifest
            .as_object_mut()
            .ok_or_else(|| AppError::validation("vault manifest must be an object"))?;
        object.insert("entry".into(), Value::String(identity.to_owned()));
        let intended =
            serde_json::to_vec_pretty(&manifest).map_err(|err| AppError::Infrastructure {
                code: "VAULT_SERIALIZE_ERROR",
                message: format!("failed to serialize vault manifest: {err}"),
            })?;
        let parsed: VaultManifest = serde_json::from_slice(&intended)
            .map_err(|err| AppError::validation(format!("vault manifest is invalid: {err}")))?;
        validate_manifest(&parsed)?;
        crate::storage::atomic::write_atomic(&path, &intended)?;
        vault.manifest = parsed;
        vault
            .self_writes
            .insert(MANIFEST_FILE.into(), stable_fingerprint(&intended));
        vault.revision = vault.revision.saturating_add(1);
        Ok(snapshot_of(vault))
    }

    pub fn set_project_name(&self, handle: &str, name: &str) -> Result<VaultSnapshot, AppError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(AppError::validation("project name must not be empty"));
        }
        let mut active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_mut().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        let path = vault.root.join(MANIFEST_FILE);
        let bytes = read_optional_spec_file(&vault.root, &path)?
            .ok_or_else(|| AppError::validation("vault manifest is missing"))?;
        let mut manifest: Value = serde_json::from_slice(&bytes)
            .map_err(|err| AppError::validation(format!("vault manifest is invalid: {err}")))?;
        let object = manifest
            .as_object_mut()
            .ok_or_else(|| AppError::validation("vault manifest must be an object"))?;
        object.insert("name".into(), Value::String(trimmed.to_owned()));
        let intended =
            serde_json::to_vec_pretty(&manifest).map_err(|err| AppError::Infrastructure {
                code: "VAULT_SERIALIZE_ERROR",
                message: format!("failed to serialize vault manifest: {err}"),
            })?;
        let parsed: VaultManifest = serde_json::from_slice(&intended)
            .map_err(|err| AppError::validation(format!("vault manifest is invalid: {err}")))?;
        validate_manifest(&parsed)?;
        crate::storage::atomic::write_atomic(&path, &intended)?;
        vault.manifest = parsed;
        vault
            .self_writes
            .insert(MANIFEST_FILE.into(), stable_fingerprint(&intended));
        vault.revision = vault.revision.saturating_add(1);
        Ok(snapshot_of(vault))
    }

    pub fn close_vault(&self, handle: &str) -> Result<(), AppError> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_ref().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "No blueprint vault is open.".into(),
        })?;
        validate_handle(vault, handle)?;
        *active = None;
        Ok(())
    }

    pub fn read_resource(&self, handle: &str, identity: &str) -> Result<VaultResource, AppError> {
        let active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_ref().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        vault
            .resources
            .get(identity)
            .cloned()
            .ok_or_else(|| AppError::Application {
                code: "RESOURCE_NOT_FOUND",
                message: format!("resource '{identity}' is not indexed in this vault."),
            })
    }

    pub fn read_asset(&self, handle: &str, identity: &str) -> Result<VaultAssetContent, AppError> {
        let active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_ref().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        let resource = vault
            .resources
            .get(identity)
            .ok_or_else(|| AppError::Application {
                code: "RESOURCE_NOT_FOUND",
                message: format!("resource '{identity}' is not indexed in this vault."),
            })?;
        if resource.kind != "asset" {
            return Err(AppError::validation("resource is not an asset"));
        }
        let relative_asset = resource
            .value
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::Application {
                code: "ASSET_PATH_MISSING",
                message: "asset resource has no path".into(),
            })?;
        if !is_safe_relative_path(relative_asset) {
            return Err(AppError::Application {
                code: "PATH_TRAVERSAL_BLOCKED",
                message: "asset path is not a safe relative path".into(),
            });
        }
        let resource_file = resource.relative_path.split('#').next().unwrap_or_default();
        let base = Path::new(resource_file)
            .parent()
            .unwrap_or_else(|| Path::new(""));
        let combined = base.join(relative_asset);
        let candidate = vault.root.join(&combined);
        let canonical = candidate
            .canonicalize()
            .map_err(|err| AppError::Application {
                code: "ASSET_MISSING",
                message: format!("asset file is unavailable: {err}"),
            })?;
        if !canonical.starts_with(&vault.root) || !canonical.is_file() {
            return Err(AppError::Application {
                code: "PATH_TRAVERSAL_BLOCKED",
                message: "asset path escapes the selected vault".into(),
            });
        }
        let metadata = fs::metadata(&canonical).map_err(|err| AppError::Infrastructure {
            code: "ASSET_READ_ERROR",
            message: format!("failed to inspect asset: {err}"),
        })?;
        if metadata.len() > MAX_ASSET_BYTES {
            return Err(AppError::Application {
                code: "ASSET_TOO_LARGE",
                message: "asset exceeds the 15 MiB preview limit".into(),
            });
        }
        let mime_type = asset_mime_type(&canonical).ok_or_else(|| AppError::Application {
            code: "ASSET_PREVIEW_UNSUPPORTED",
            message: "asset type is not supported for safe preview".into(),
        })?;
        let bytes = fs::read(&canonical).map_err(|err| AppError::Infrastructure {
            code: "ASSET_READ_ERROR",
            message: format!("failed to read asset: {err}"),
        })?;
        Ok(VaultAssetContent {
            identity: identity.into(),
            relative_path: combined.to_string_lossy().replace('\\', "/"),
            mime_type: mime_type.into(),
            fingerprint: stable_fingerprint(&bytes),
            content_base64: encode_base64(&bytes),
        })
    }

    pub fn replace_asset(
        &self,
        handle: &str,
        identity: &str,
        expected_fingerprint: &str,
        selected_file: &Path,
    ) -> Result<VaultSnapshot, AppError> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_mut().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        let resource =
            vault
                .resources
                .get(identity)
                .cloned()
                .ok_or_else(|| AppError::Application {
                    code: "RESOURCE_NOT_FOUND",
                    message: format!("resource '{identity}' is not indexed in this vault."),
                })?;
        if resource.kind != "asset" {
            return Err(AppError::validation("resource is not an asset"));
        }
        let source = selected_file
            .canonicalize()
            .map_err(|err| AppError::Application {
                code: "ASSET_SOURCE_UNAVAILABLE",
                message: format!("selected replacement file is unavailable: {err}"),
            })?;
        if !source.is_file() || asset_mime_type(&source).is_none() {
            return Err(AppError::validation(
                "replacement must be a supported image or SVG file",
            ));
        }
        let replacement = fs::read(&source).map_err(|err| AppError::Infrastructure {
            code: "ASSET_SOURCE_READ_ERROR",
            message: format!("failed to read selected replacement file: {err}"),
        })?;
        if replacement.len() as u64 > MAX_ASSET_BYTES {
            return Err(AppError::validation(
                "replacement asset exceeds the 15 MiB limit",
            ));
        }
        let relative = resource
            .value
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::Application {
                code: "ASSET_PATH_MISSING",
                message: "asset resource has no path".into(),
            })?;
        if !is_safe_relative_path(relative) {
            return Err(AppError::Application {
                code: "PATH_TRAVERSAL_BLOCKED",
                message: "asset path is not a safe relative path".into(),
            });
        }
        let resource_file = resource.relative_path.split('#').next().unwrap_or_default();
        let base = Path::new(resource_file)
            .parent()
            .unwrap_or_else(|| Path::new(""));
        let combined = base.join(relative);
        let target = vault.root.join(&combined);
        ensure_contained_file(&vault.root, &target)?;
        if asset_mime_type(&target) != asset_mime_type(&source) {
            return Err(AppError::Application {
                code: "ASSET_REPLACEMENT_TYPE_MISMATCH",
                message: "replacement must use the same image format as the asset path".into(),
            });
        }
        let current = fs::read(&target).map_err(|err| AppError::Infrastructure {
            code: "ASSET_READ_ERROR",
            message: format!("failed to read current asset: {err}"),
        })?;
        let observed = stable_fingerprint(&current);
        if observed != expected_fingerprint {
            let recovery_id = format!("asset-{}", self.sequence.fetch_add(1, Ordering::Relaxed));
            let recovery_relative = format!(".graphite/recovery/assets/{recovery_id}");
            ensure_vault_directory(&vault.root, &recovery_relative)?;
            let recovery = vault.root.join(&recovery_relative);
            crate::storage::atomic::write_atomic(&recovery.join("current.asset"), &current)?;
            crate::storage::atomic::write_atomic(
                &recovery.join("replacement.asset"),
                &replacement,
            )?;
            crate::storage::atomic::write_atomic(
                &recovery.join("record.json"),
                serde_json::to_vec_pretty(&serde_json::json!({
                    "identity": identity,
                    "relativePath": combined.to_string_lossy().replace('\\', "/"),
                    "expectedFingerprint": expected_fingerprint,
                    "observedFingerprint": observed,
                }))
                .map_err(|err| {
                    AppError::internal(format!("failed to serialize asset recovery record: {err}"))
                })?
                .as_slice(),
            )?;
            return Err(AppError::Application {
                code: "ASSET_REPLACEMENT_CONFLICT",
                message: format!(
                    "The asset changed externally. Current and selected versions were preserved in {recovery_relative}; reload and retry after reviewing them."
                ),
            });
        }
        crate::storage::atomic::write_atomic(&target, &replacement)?;
        let relative_path = combined.to_string_lossy().replace('\\', "/");
        vault
            .self_writes
            .insert(relative_path.clone(), stable_fingerprint(&replacement));
        let (resources, diagnostics) = scan_vault(&vault.root)?;
        vault.resources = resources;
        vault.reverse_references = build_reverse_index(&vault.resources);
        vault.diagnostics = diagnostics;
        vault
            .diagnostics
            .extend(vault.conflicts.iter().map(conflict_diagnostic));
        vault.revision = vault.revision.saturating_add(1);
        Ok(snapshot_of(vault))
    }

    pub fn read_board(&self, handle: &str) -> Result<VaultBoardRead, AppError> {
        let active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_ref().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        read_board_file(&vault.root)
    }

    pub fn save_board(
        &self,
        handle: &str,
        board: VaultBoard,
        expected_fingerprint: Option<String>,
    ) -> Result<VaultBoardWrite, AppError> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_mut().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        ensure_history_ready(vault)?;
        validate_board(&board)?;
        let intended =
            serde_json::to_vec_pretty(&board).map_err(|err| AppError::Infrastructure {
                code: "VAULT_SERIALIZE_ERROR",
                message: format!("failed to serialize board: {err}"),
            })?;
        let path = vault.root.join(BOARD_FILE);
        let current = read_optional_board_bytes(&vault.root)?;
        let observed = current.as_ref().map(|bytes| stable_fingerprint(bytes));
        if observed != expected_fingerprint {
            let conflict = persist_conflict(
                &vault.root,
                &self.sequence,
                ConflictFiles {
                    identity: "board:layout",
                    relative_path: BOARD_FILE,
                    resource_location: BOARD_FILE,
                    expected_fingerprint: expected_fingerprint.as_deref().unwrap_or("<absent>"),
                    observed_fingerprint: observed.as_deref().unwrap_or("<absent>"),
                    external: current.as_deref().unwrap_or_default(),
                    intended: std::str::from_utf8(&intended).map_err(|err| {
                        AppError::internal(format!("board encoding failed: {err}"))
                    })?,
                    base_resource: None,
                },
            )?;
            vault.diagnostics.push(conflict_diagnostic(&conflict));
            vault.conflicts.push(conflict.clone());
            return Ok(VaultBoardWrite {
                board: None,
                conflict: Some(conflict),
                snapshot: snapshot_of(vault),
            });
        }
        write_board_checked(&path, &intended, observed.is_none())?;
        let fingerprint = stable_fingerprint(&intended);
        vault
            .self_writes
            .insert(BOARD_FILE.into(), fingerprint.clone());
        Ok(VaultBoardWrite {
            board: Some(VaultBoardRead {
                board,
                fingerprint: Some(fingerprint),
                from_legacy: false,
            }),
            conflict: None,
            snapshot: snapshot_of(vault),
        })
    }

    pub fn commit_board_arrangement(
        &self,
        handle: &str,
        board: VaultBoard,
        expected_fingerprint: Option<String>,
    ) -> Result<VaultBatchMutationResult, AppError> {
        self.apply_resource_changes_with_writer(
            handle,
            Vec::new(),
            None,
            Some((board, expected_fingerprint)),
            crate::storage::atomic::write_atomic,
        )
    }

    pub fn read_layout(&self, handle: &str) -> Result<VaultCanvasLayout, AppError> {
        let active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_ref().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        read_state_file(
            &vault.root,
            ".graphite/layouts/default.json",
            VaultCanvasLayout::default(),
        )
    }

    pub fn save_layout(
        &self,
        handle: &str,
        layout: VaultCanvasLayout,
    ) -> Result<VaultCanvasLayout, AppError> {
        let active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_ref().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        if layout.version != 1
            || layout.positions.len() > 10_000
            || layout.saved_views.len() > 32
            || layout.visual_groups.len() > 64
        {
            return Err(AppError::validation(
                "layout version, node count, saved view count, or visual group count is invalid",
            ));
        }
        for (identity, position) in &layout.positions {
            if !vault.resources.contains_key(identity)
                || !position.x.is_finite()
                || !position.y.is_finite()
                || position.x.abs() > 100_000.0
                || position.y.abs() > 100_000.0
            {
                return Err(AppError::validation(
                    "layout position identity or coordinate is invalid",
                ));
            }
        }
        let valid_lenses = [
            "all",
            "overview",
            "pages",
            "navigation",
            "composition",
            "behavior",
            "components",
            "design",
            "architecture",
            "documentation",
            "tokens",
            "assets",
            "data",
            "requirements",
        ];
        let mut view_ids = BTreeSet::new();
        for view in &layout.saved_views {
            if view.id.is_empty()
                || view.id.len() > 100
                || view.name.trim().is_empty()
                || view.name.len() > 100
                || !valid_lenses.contains(&view.lens.as_str())
                || !view_ids.insert(&view.id)
                || view
                    .focus_identity
                    .as_ref()
                    .is_some_and(|identity| !vault.resources.contains_key(identity))
            {
                return Err(AppError::validation("saved graph view is invalid"));
            }
        }
        let mut group_ids = BTreeSet::new();
        for group in &layout.visual_groups {
            let members: BTreeSet<_> = group.members.iter().collect();
            if group.id.is_empty()
                || group.id.len() > 100
                || group.name.trim().is_empty()
                || group.name.len() > 100
                || !group_ids.insert(&group.id)
                || group.members.len() < 2
                || group.members.len() > 100
                || members.len() != group.members.len()
                || group
                    .members
                    .iter()
                    .any(|identity| !vault.resources.contains_key(identity))
            {
                return Err(AppError::validation("visual resource group is invalid"));
            }
        }
        write_state_file(&vault.root, ".graphite/layouts/default.json", &layout)?;
        Ok(layout)
    }

    pub fn read_session(&self, handle: &str) -> Result<VaultSessionState, AppError> {
        let active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_ref().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        let mut session = read_state_file(
            &vault.root,
            ".graphite/sessions/local.json",
            VaultSessionState::default(),
        )?;
        session.persisted = vault.root.join(".graphite/sessions/local.json").is_file();
        if session
            .selected_identity
            .as_ref()
            .is_some_and(|identity| !vault.resources.contains_key(identity))
        {
            session.selected_identity = None;
        }
        session
            .open_tabs
            .retain(|identity| vault.resources.contains_key(identity));
        session
            .resource_viewports
            .retain(|identity, _| session.open_tabs.contains(identity));
        validate_session_state(vault, &session)?;
        Ok(session)
    }

    pub fn save_session(
        &self,
        handle: &str,
        session: VaultSessionState,
    ) -> Result<VaultSessionState, AppError> {
        let active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_ref().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        validate_session_state(vault, &session)?;
        write_state_file(&vault.root, ".graphite/sessions/local.json", &session)?;
        Ok(session)
    }

    pub fn poll_changes(&self, handle: &str) -> Result<Option<VaultChangeBatch>, AppError> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_mut().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        let mut changed = BTreeSet::new();
        if let Ok(result) = vault.receiver.recv_timeout(Duration::from_millis(40)) {
            collect_changed_paths(result, &vault.root, &mut changed);
            while let Ok(result) = vault.receiver.try_recv() {
                collect_changed_paths(result, &vault.root, &mut changed);
            }
        }
        #[cfg(test)]
        if std::env::var_os("GRAPHITE_VAULT_PROFILE").is_some() {
            eprintln!("VAULT_PROFILE coalesced_paths={changed:?}");
        }
        if changed.is_empty() {
            return Ok(None);
        }
        changed.retain(|path| {
            let Some(expected) = vault.self_writes.get(path) else {
                return true;
            };
            let differs = if expected == "<deleted>" {
                vault.root.join(path).exists()
            } else {
                fs::read(vault.root.join(path))
                    .map(|bytes| stable_fingerprint(&bytes) != *expected)
                    .unwrap_or(true)
            };
            if differs {
                vault.self_writes.remove(path);
            }
            differs
        });
        if changed.is_empty() {
            return Ok(None);
        }
        let (resources, diagnostics) =
            scan_changed_files(&vault.root, &changed, &vault.resources, &vault.diagnostics)?;
        vault.resources = resources;
        vault.reverse_references = build_reverse_index(&vault.resources);
        vault.diagnostics = diagnostics;
        if changed.contains(MANIFEST_FILE) {
            refresh_manifest_state(vault);
        }
        let (conflicts, recovery_diagnostics) = load_pending_conflicts(&vault.root)?;
        vault.conflicts = conflicts;
        vault
            .diagnostics
            .extend(vault.conflicts.iter().map(conflict_diagnostic));
        vault.diagnostics.extend(recovery_diagnostics);
        vault.revision = vault.revision.saturating_add(1);
        let snapshot = snapshot_of(vault);
        Ok(Some(VaultChangeBatch {
            revision: vault.revision,
            changed_paths: changed.into_iter().collect(),
            snapshot,
        }))
    }

    #[cfg(test)]
    pub fn apply_resource_patch(
        &self,
        handle: &str,
        identity: &str,
        expected_fingerprint: &str,
        patch: Value,
    ) -> Result<VaultMutationResult, AppError> {
        self.apply_resource_patch_with_base(handle, identity, expected_fingerprint, patch, None)
    }

    pub fn apply_resource_patch_with_base(
        &self,
        handle: &str,
        identity: &str,
        expected_fingerprint: &str,
        mut patch: Value,
        base_resource: Option<Value>,
    ) -> Result<VaultMutationResult, AppError> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_mut().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        if !is_resource_identity(identity) {
            return Err(AppError::validation(
                "resource identity must use a valid kind:id form",
            ));
        }
        ensure_history_ready(vault)?;
        let indexed =
            vault
                .resources
                .get(identity)
                .cloned()
                .ok_or_else(|| AppError::Application {
                    code: "RESOURCE_NOT_FOUND",
                    message: format!("resource '{identity}' is not indexed in this vault."),
                })?;
        if !is_editable_kind(&indexed.kind) {
            return Err(AppError::Application {
                code: "UNSUPPORTED_RESOURCE_READ_ONLY",
                message: format!("resource kind '{}' is read-only", indexed.kind),
            });
        }
        if !patch.is_object() {
            return Err(AppError::validation("resource patch must be a JSON object"));
        }
        if indexed.kind == "page" {
            normalize_page_fields(&mut patch);
        }
        if let Some(base) = &base_resource {
            validate_mutated_resource(base, identity)?;
        }
        let source_relative = indexed.relative_path.split('#').next().unwrap_or_default();
        if !is_safe_relative_path(source_relative) {
            return Err(AppError::Application {
                code: "INVALID_RESOURCE_PATH",
                message: "resource path is not a safe vault-relative path".into(),
            });
        }
        let source_path = vault.root.join(source_relative);
        ensure_contained_file(&vault.root, &source_path)?;
        let current_bytes = fs::read(&source_path).map_err(|err| AppError::Infrastructure {
            code: "VAULT_READ_ERROR",
            message: format!("failed to read resource source: {err}"),
        })?;
        let observed_fingerprint = stable_fingerprint(&current_bytes);
        if observed_fingerprint != expected_fingerprint {
            let intended = patch_indexed_resource(&indexed, &patch)?;
            let conflict = persist_conflict(
                &vault.root,
                &self.sequence,
                ConflictFiles {
                    identity,
                    relative_path: source_relative,
                    resource_location: &indexed.relative_path,
                    expected_fingerprint,
                    observed_fingerprint: &observed_fingerprint,
                    external: &current_bytes,
                    intended: &intended,
                    base_resource: base_resource.as_ref().or_else(|| {
                        (indexed.fingerprint == expected_fingerprint).then_some(&indexed.value)
                    }),
                },
            )?;
            vault.diagnostics.push(VaultDiagnostic {
                code: "EXTERNAL_CONFLICT".into(),
                message: "The source changed externally; both versions were preserved for review."
                    .into(),
                relative_path: source_relative.into(),
                resource_identity: Some(identity.into()),
                recovery_id: None,
            });
            vault.conflicts.push(conflict.clone());
            return Ok(VaultMutationResult {
                snapshot: snapshot_of(vault),
                conflict: Some(conflict),
            });
        }
        let before_bytes = current_bytes;
        if indexed.kind == "component" {
            let mut proposed = vault.resources.clone();
            if let Some(resource) = proposed.get_mut(identity) {
                merge_json(&mut resource.value, &patch);
            }
            validate_new_component_cycles(&vault.resources, &proposed)?;
        }
        if indexed.kind == "page"
            && (patch.get("route").is_some() || patch.get("presentation").is_some())
        {
            let mut proposed = indexed.value.clone();
            merge_json(&mut proposed, &patch);
            validate_page_route(&proposed, Some(&indexed.value), &vault.resources, identity)?;
        }
        let current =
            String::from_utf8(before_bytes.clone()).map_err(|err| AppError::Application {
                code: "RESOURCE_ENCODING_INVALID",
                message: format!("resource source is not UTF-8: {err}"),
            })?;
        let intended = patch_source_value(&indexed, &current, &patch)?;
        if indexed.kind == "asset"
            && let Some(relative_asset) = patch.get("path").and_then(Value::as_str)
        {
            if !is_safe_relative_path(relative_asset) {
                return Err(AppError::Application {
                    code: "INVALID_ASSET_PATH",
                    message: "asset path must be a safe vault-relative path".into(),
                });
            }
            let resource_file = indexed.relative_path.split('#').next().unwrap_or_default();
            let base = Path::new(resource_file)
                .parent()
                .unwrap_or_else(|| Path::new(""));
            let asset_path = vault.root.join(base.join(relative_asset));
            let canonical = asset_path
                .canonicalize()
                .map_err(|err| AppError::Application {
                    code: "ASSET_MISSING",
                    message: format!(
                        "asset path does not resolve to an existing vault file: {err}"
                    ),
                })?;
            if !canonical.starts_with(&vault.root) || !canonical.is_file() {
                return Err(AppError::Application {
                    code: "PATH_TRAVERSAL_BLOCKED",
                    message: "asset path escapes the vault or is not a file".into(),
                });
            }
        }
        let pre_write_bytes = fs::read(&source_path).map_err(|err| AppError::Infrastructure {
            code: "VAULT_READ_ERROR",
            message: format!("failed to recheck resource before writing: {err}"),
        })?;
        let pre_write_fingerprint = stable_fingerprint(&pre_write_bytes);
        if pre_write_fingerprint != expected_fingerprint {
            let conflict = persist_conflict(
                &vault.root,
                &self.sequence,
                ConflictFiles {
                    identity,
                    relative_path: source_relative,
                    resource_location: &indexed.relative_path,
                    expected_fingerprint,
                    observed_fingerprint: &pre_write_fingerprint,
                    external: &pre_write_bytes,
                    intended: &intended,
                    base_resource: base_resource.as_ref().or_else(|| {
                        (indexed.fingerprint == expected_fingerprint).then_some(&indexed.value)
                    }),
                },
            )?;
            vault.diagnostics.push(VaultDiagnostic {
                code: "EXTERNAL_CONFLICT".into(),
                message: "The source changed during save preparation; both versions were preserved for review.".into(),
                relative_path: source_relative.into(),
                resource_identity: Some(identity.into()),
                recovery_id: None,
            });
            vault.conflicts.push(conflict.clone());
            return Ok(VaultMutationResult {
                snapshot: snapshot_of(vault),
                conflict: Some(conflict),
            });
        }
        let after_bytes = intended.into_bytes();
        crate::storage::atomic::write_atomic(&source_path, &after_bytes)?;
        vault
            .self_writes
            .insert(source_relative.into(), stable_fingerprint(&after_bytes));
        vault
            .undo_history
            .push(VaultHistory::Single(VaultEditHistory {
                identity: identity.into(),
                relative_path: source_relative.into(),
                created: false,
                before: before_bytes,
                after: after_bytes,
            }));
        if vault.undo_history.len() > 50 {
            vault.undo_history.remove(0);
        }
        vault.redo_history.clear();
        let changed = BTreeSet::from([source_relative.to_owned()]);
        let (resources, diagnostics) =
            scan_changed_files(&vault.root, &changed, &vault.resources, &vault.diagnostics)?;
        vault.resources = resources;
        vault.reverse_references = build_reverse_index(&vault.resources);
        vault.diagnostics = diagnostics;
        vault
            .diagnostics
            .extend(vault.conflicts.iter().map(conflict_diagnostic));
        vault.revision = vault.revision.saturating_add(1);
        Ok(VaultMutationResult {
            snapshot: snapshot_of(vault),
            conflict: None,
        })
    }

    pub fn apply_resource_patches(
        &self,
        handle: &str,
        patches: Vec<VaultResourcePatch>,
    ) -> Result<VaultBatchMutationResult, AppError> {
        self.apply_resource_patches_with_writer(handle, patches, |path, bytes| {
            crate::storage::atomic::write_atomic(path, bytes)
        })
    }

    pub fn create_page_and_connect(
        &self,
        handle: &str,
        resource: Value,
        patch: VaultResourcePatch,
        board: VaultBoard,
        expected_board_fingerprint: Option<String>,
    ) -> Result<VaultBatchMutationResult, AppError> {
        if resource.get("kind").and_then(Value::as_str) != Some("page")
            || !patch.identity.starts_with("page:")
            || resource
                .get("route")
                .and_then(Value::as_str)
                .is_some_and(|route| !route.trim().is_empty())
        {
            return Err(AppError::validation(
                "connections create a route-free page or overlay from a page",
            ));
        }
        let id = resource
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let identity = format!("page:{id}");
        let mut references = BTreeSet::new();
        extract_references(&patch.patch, &mut references);
        if !is_resource_identity(&identity)
            || !references.contains(&identity)
            || !board.positions.contains_key(&identity)
        {
            return Err(AppError::validation(
                "connection patch and board must reference the new page",
            ));
        }
        self.apply_resource_changes_with_writer(
            handle,
            vec![patch],
            Some(resource),
            Some((board, expected_board_fingerprint)),
            crate::storage::atomic::write_atomic,
        )
    }

    pub fn create_component_and_extract(
        &self,
        handle: &str,
        resource: Value,
        patch: VaultResourcePatch,
        board: VaultBoard,
        expected_board_fingerprint: Option<String>,
    ) -> Result<VaultBatchMutationResult, AppError> {
        if resource.get("kind").and_then(Value::as_str) != Some("component")
            || !(patch.identity.starts_with("page:") || patch.identity.starts_with("component:"))
            || !resource.get("children").is_some_and(Value::is_array)
        {
            return Err(AppError::validation(
                "extraction requires a component and a page or component source",
            ));
        }
        let id = resource
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let identity = format!("component:{id}");
        let mut references = BTreeSet::new();
        extract_references(&patch.patch, &mut references);
        if !is_resource_identity(&identity)
            || !references.contains(&identity)
            || !board.positions.contains_key(&identity)
        {
            return Err(AppError::validation(
                "extraction patch and board must reference the new component",
            ));
        }
        self.apply_resource_changes_with_writer(
            handle,
            vec![patch],
            Some(resource),
            Some((board, expected_board_fingerprint)),
            crate::storage::atomic::write_atomic,
        )
    }

    fn apply_resource_patches_with_writer<F>(
        &self,
        handle: &str,
        patches: Vec<VaultResourcePatch>,
        write_target: F,
    ) -> Result<VaultBatchMutationResult, AppError>
    where
        F: FnMut(&Path, &[u8]) -> Result<(), AppError>,
    {
        self.apply_resource_changes_with_writer(handle, patches, None, None, write_target)
    }

    fn apply_resource_changes_with_writer<F>(
        &self,
        handle: &str,
        mut patches: Vec<VaultResourcePatch>,
        mut created: Option<Value>,
        board_update: Option<(VaultBoard, Option<String>)>,
        mut write_target: F,
    ) -> Result<VaultBatchMutationResult, AppError>
    where
        F: FnMut(&Path, &[u8]) -> Result<(), AppError>,
    {
        const MAX_BATCH_PATCHES: usize = 32;
        if (patches.is_empty() && created.is_none() && board_update.is_none())
            || patches.len() + usize::from(created.is_some()) + usize::from(board_update.is_some())
                > MAX_BATCH_PATCHES
        {
            return Err(AppError::validation(format!(
                "a batch must contain between 1 and {MAX_BATCH_PATCHES} edits"
            )));
        }
        let mut active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_mut().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;

        ensure_history_ready(vault)?;
        for edit in &mut patches {
            if vault
                .resources
                .get(&edit.identity)
                .is_some_and(|item| item.kind == "page")
            {
                normalize_page_fields(&mut edit.patch);
            }
        }
        // Validate page routes against the complete proposed batch, including swaps.
        let mut proposed_resources = vault.resources.clone();
        for edit in &patches {
            if let Some(resource) = proposed_resources.get_mut(&edit.identity) {
                merge_json(&mut resource.value, &edit.patch);
            }
        }

        let new_resource = if let Some(value) = created.as_mut() {
            if value.get("kind").and_then(Value::as_str) == Some("page") {
                normalize_page_fields(value);
            }
            let kind = value
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let id = value.get("id").and_then(Value::as_str).unwrap_or_default();
            let identity = format!("{kind}:{id}");
            if !is_resource_identity(&identity) || !is_editable_kind(kind) {
                return Err(AppError::validation("new resource kind and ID are invalid"));
            }
            validate_mutated_resource(value, &identity)?;
            if kind == "page" {
                validate_page_route(value, None, &proposed_resources, &identity)?;
            }
            if proposed_resources.contains_key(&identity) {
                return Err(AppError::Application {
                    code: "RESOURCE_ALREADY_EXISTS",
                    message: format!("resource '{identity}' already exists"),
                });
            }
            let is_skill_doc = kind == "documentation"
                && (value.get("category").and_then(Value::as_str) == Some("skill")
                    || id.starts_with("skill-"));
            let relative = if kind == "documentation" {
                if is_skill_doc {
                    format!("skills/{id}.md")
                } else {
                    format!("docs/{id}.md")
                }
            } else {
                format!("resources/{kind}/{id}.json")
            };
            if !is_safe_relative_path(&relative) {
                return Err(AppError::validation("new resource path is invalid"));
            }
            let bytes = if kind == "documentation" {
                serialize_markdown_doc(value).into_bytes()
            } else {
                serde_json::to_vec_pretty(value).map_err(|err| AppError::Infrastructure {
                    code: "VAULT_SERIALIZE_ERROR",
                    message: format!("failed to serialize new resource: {err}"),
                })?
            };
            let resource = VaultResource {
                identity,
                kind: kind.into(),
                id: id.into(),
                name: value
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(id)
                    .into(),
                relative_path: relative.clone(),
                value: value.clone(),
                references: Vec::new(),
                fingerprint: "absent".into(),
                stale: false,
            };
            Some((relative, resource, bytes))
        } else {
            None
        };
        if let Some((_, resource, _)) = &new_resource {
            proposed_resources.insert(resource.identity.clone(), resource.clone());
        }
        validate_new_component_cycles(&vault.resources, &proposed_resources)?;
        for edit in &patches {
            if (edit.patch.get("route").is_some() || edit.patch.get("presentation").is_some())
                && let (Some(previous), Some(proposed)) = (
                    vault.resources.get(&edit.identity),
                    proposed_resources.get(&edit.identity),
                )
                && proposed.kind == "page"
            {
                validate_page_route(
                    &proposed.value,
                    Some(&previous.value),
                    &proposed_resources,
                    &edit.identity,
                )?;
            }
        }

        let mut identities = BTreeSet::new();
        let mut by_path: BTreeMap<String, Vec<(VaultResource, Value, String)>> = BTreeMap::new();
        for edit in patches {
            if !is_resource_identity(&edit.identity) {
                return Err(AppError::validation(
                    "resource identity must use a valid kind:id form",
                ));
            }
            if !identities.insert(edit.identity.clone()) {
                return Err(AppError::validation(format!(
                    "resource '{}' appears more than once in the batch",
                    edit.identity
                )));
            }
            if !edit.patch.is_object() {
                return Err(AppError::validation(format!(
                    "patch for '{}' must be a JSON object",
                    edit.identity
                )));
            }
            let indexed = vault
                .resources
                .get(&edit.identity)
                .cloned()
                .ok_or_else(|| AppError::Application {
                    code: "RESOURCE_NOT_FOUND",
                    message: format!("resource '{}' is not indexed in this vault.", edit.identity),
                })?;
            if !is_editable_kind(&indexed.kind) {
                return Err(AppError::Application {
                    code: "UNSUPPORTED_RESOURCE_READ_ONLY",
                    message: format!("resource kind '{}' is read-only", indexed.kind),
                });
            }
            let source = indexed.relative_path.split('#').next().unwrap_or_default();
            if !is_safe_relative_path(source) {
                return Err(AppError::Application {
                    code: "INVALID_RESOURCE_PATH",
                    message: "resource path is not a safe vault-relative path".into(),
                });
            }
            if indexed.kind == "asset"
                && let Some(asset_path) = edit.patch.get("path").and_then(Value::as_str)
            {
                validate_asset_target(&vault.root, &indexed, asset_path)?;
            }
            by_path.entry(source.into()).or_default().push((
                indexed,
                edit.patch,
                edit.expected_fingerprint,
            ));
        }

        let mut staged_files = Vec::with_capacity(by_path.len());
        for (relative, edits) in &by_path {
            let source_path = vault.root.join(relative);
            ensure_contained_file(&vault.root, &source_path)?;
            let before = fs::read(&source_path).map_err(|err| AppError::Infrastructure {
                code: "VAULT_READ_ERROR",
                message: format!("failed to read batch resource source: {err}"),
            })?;
            let fingerprint = stable_fingerprint(&before);
            if edits
                .iter()
                .any(|(_, _, expected_fingerprint)| expected_fingerprint != &fingerprint)
            {
                let (indexed, _, expected) = &edits[0];
                let intended = describe_batch_intent(edits)?;
                let conflict = persist_conflict(
                    &vault.root,
                    &self.sequence,
                    ConflictFiles {
                        identity: &indexed.identity,
                        relative_path: relative,
                        resource_location: &indexed.relative_path,
                        expected_fingerprint: expected,
                        observed_fingerprint: &fingerprint,
                        external: &before,
                        intended: &intended,
                        base_resource: (indexed.fingerprint == *expected).then_some(&indexed.value),
                    },
                )?;
                vault.conflicts.push(conflict.clone());
                vault.diagnostics.push(conflict_diagnostic(&conflict));
                return Ok(VaultBatchMutationResult {
                    snapshot: snapshot_of(vault),
                    conflict: Some(conflict),
                    staged_operation: None,
                });
            }
            let mut after =
                String::from_utf8(before.clone()).map_err(|err| AppError::Application {
                    code: "RESOURCE_ENCODING_INVALID",
                    message: format!("resource source is not UTF-8: {err}"),
                })?;
            for (indexed, patch, _) in edits {
                after = patch_source_value(indexed, &after, patch)?;
            }
            staged_files.push((
                relative.clone(),
                edits[0].0.clone(),
                Some(before),
                after.into_bytes(),
            ));
        }

        if let Some((relative, indexed, after)) = new_resource {
            let first_page = indexed.kind == "page"
                && indexed.value.get("presentation").and_then(Value::as_str) != Some("overlay")
                && !vault.resources.values().any(|resource| {
                    resource.kind == "page"
                        && resource.value.get("presentation").and_then(Value::as_str)
                            != Some("overlay")
                });
            let manifest_update = if first_page {
                let path = vault.root.join(MANIFEST_FILE);
                let before = read_optional_spec_file(&vault.root, &path)?
                    .ok_or_else(|| AppError::validation("vault manifest is missing"))?;
                let mut value: Value = serde_json::from_slice(&before).map_err(|err| {
                    AppError::validation(format!("vault manifest is invalid: {err}"))
                })?;
                let parsed: VaultManifest =
                    serde_json::from_value(value.clone()).map_err(|err| {
                        AppError::validation(format!("vault manifest is invalid: {err}"))
                    })?;
                validate_manifest(&parsed)?;
                if parsed
                    .entry
                    .as_deref()
                    .is_none_or(|entry| entry.trim().is_empty())
                {
                    value["entry"] = Value::String(indexed.identity.clone());
                    let after = serde_json::to_vec_pretty(&value).map_err(|err| {
                        AppError::internal(format!("manifest serialization failed: {err}"))
                    })?;
                    let synthetic = VaultResource {
                        identity: "manifest:project".into(),
                        kind: "manifest".into(),
                        id: "project".into(),
                        name: parsed.name,
                        relative_path: MANIFEST_FILE.into(),
                        value,
                        references: Vec::new(),
                        fingerprint: stable_fingerprint(&before),
                        stale: false,
                    };
                    Some((MANIFEST_FILE.into(), synthetic, Some(before), after))
                } else {
                    None
                }
            } else {
                None
            };
            let parent = Path::new(&relative)
                .parent()
                .ok_or_else(|| AppError::validation("new resource path has no parent"))?;
            ensure_vault_directory(&vault.root, &parent.to_string_lossy().replace('\\', "/"))?;
            let path = vault.root.join(&relative);
            if read_optional_spec_file(&vault.root, &path)?.is_some() {
                return Err(AppError::Application {
                    code: "VAULT_FILE_EXISTS",
                    message: format!("Graphite will not overwrite {relative}."),
                });
            }
            staged_files.insert(0, (relative, indexed, None, after));
            if let Some(manifest) = manifest_update {
                staged_files.insert(1, manifest);
            }
        }

        if let Some((board, expected_fingerprint)) = board_update {
            validate_board(&board)?;
            let intended =
                serde_json::to_vec_pretty(&board).map_err(|err| AppError::Infrastructure {
                    code: "VAULT_SERIALIZE_ERROR",
                    message: format!("failed to serialize board: {err}"),
                })?;
            if intended.len() as u64 > MAX_RESOURCE_FILE_BYTES {
                return Err(AppError::validation("board.json exceeds 8 MiB"));
            }
            let current = read_optional_board_bytes(&vault.root)?;
            let observed = current.as_ref().map(|bytes| stable_fingerprint(bytes));
            if observed != expected_fingerprint {
                let conflict = persist_conflict(
                    &vault.root,
                    &self.sequence,
                    ConflictFiles {
                        identity: "board:layout",
                        relative_path: BOARD_FILE,
                        resource_location: BOARD_FILE,
                        expected_fingerprint: expected_fingerprint.as_deref().unwrap_or("absent"),
                        observed_fingerprint: observed.as_deref().unwrap_or("absent"),
                        external: current.as_deref().unwrap_or_default(),
                        intended: std::str::from_utf8(&intended).map_err(|err| {
                            AppError::internal(format!("board encoding failed: {err}"))
                        })?,
                        base_resource: None,
                    },
                )?;
                vault.conflicts.push(conflict.clone());
                vault.diagnostics.push(conflict_diagnostic(&conflict));
                return Ok(VaultBatchMutationResult {
                    snapshot: snapshot_of(vault),
                    conflict: Some(conflict),
                    staged_operation: None,
                });
            }
            let indexed = VaultResource {
                identity: "board:layout".into(),
                kind: "board".into(),
                id: "layout".into(),
                name: "Board".into(),
                relative_path: BOARD_FILE.into(),
                value: serde_json::to_value(&board).map_err(|err| {
                    AppError::internal(format!("board serialization failed: {err}"))
                })?,
                references: Vec::new(),
                fingerprint: observed.unwrap_or_else(|| "absent".into()),
                stale: false,
            };
            staged_files.push((BOARD_FILE.into(), indexed, current, intended));
        }

        // Recheck every source before staging or changing any of them. This catches
        // edits that race with preparation without leaving a partially applied batch.
        for (relative, indexed, before, after) in &staged_files {
            let source_path = vault.root.join(relative);
            validate_no_symlink_components(&vault.root, &source_path)?;
            let current = read_optional_spec_file(&vault.root, &source_path)?;
            let observed = current
                .as_ref()
                .map(|bytes| stable_fingerprint(bytes))
                .unwrap_or_else(|| "absent".into());
            let expected = before
                .as_ref()
                .map(|bytes| stable_fingerprint(bytes))
                .unwrap_or_else(|| "absent".into());
            if observed != expected {
                let intended = String::from_utf8_lossy(after).into_owned();
                let conflict = persist_conflict(
                    &vault.root,
                    &self.sequence,
                    ConflictFiles {
                        identity: &indexed.identity,
                        relative_path: relative,
                        resource_location: &indexed.relative_path,
                        expected_fingerprint: &expected,
                        observed_fingerprint: &observed,
                        external: current.as_deref().unwrap_or_default(),
                        intended: &intended,
                        base_resource: before.as_ref().map(|_| &indexed.value),
                    },
                )?;
                vault.conflicts.push(conflict.clone());
                vault.diagnostics.push(conflict_diagnostic(&conflict));
                return Ok(VaultBatchMutationResult {
                    snapshot: snapshot_of(vault),
                    conflict: Some(conflict),
                    staged_operation: None,
                });
            }
        }

        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let operation_id = format!(
            "batch-{}-{nonce}-{}",
            std::process::id(),
            self.sequence.fetch_add(1, Ordering::Relaxed)
        );
        let recovery_directory = format!(".graphite/recovery/staged/{operation_id}");
        let operation_path = ensure_vault_directory(&vault.root, &recovery_directory)?;
        let files_directory =
            ensure_vault_directory(&vault.root, &format!("{recovery_directory}/files"))?;
        let mut record_files = Vec::with_capacity(staged_files.len());
        for (index, (relative, indexed, before, after)) in staged_files.iter().enumerate() {
            let before_name = format!("files/{index:03}.before");
            let after_name = format!("files/{index:03}.after");
            if let Some(before) = before {
                crate::storage::atomic::write_atomic(
                    &files_directory.join(format!("{index:03}.before")),
                    before,
                )?;
            }
            crate::storage::atomic::write_atomic(
                &files_directory.join(format!("{index:03}.after")),
                after,
            )?;
            record_files.push(serde_json::json!({
                "path": relative,
                "identities": by_path.get(relative).map(|edits| edits.iter().map(|(resource, _, _)| resource.identity.clone()).collect::<Vec<_>>()).unwrap_or_else(|| vec![indexed.identity.clone()]),
                "primaryIdentity": indexed.identity,
                "beforeFingerprint": before.as_ref().map(|bytes| stable_fingerprint(bytes)).unwrap_or_else(|| "absent".into()),
                "afterFingerprint": stable_fingerprint(after),
                "beforeFile": before.as_ref().map(|_| before_name),
                "afterFile": after_name,
                "applied": false
            }));
        }
        let mut record = serde_json::json!({
            "version": 1,
            "id": operation_id,
            "status": "prepared",
            "createdAt": crate::storage::util::utc_now_rfc3339(),
            "appliedPaths": [],
            "files": record_files
        });
        write_staged_operation_record(&operation_path, &record)?;

        let mut applied_paths = Vec::new();
        let mut failed_path = None;
        let mut failure = None;
        let mut write_conflict = None;
        for (index, (relative, _, _, after)) in staged_files.iter().enumerate() {
            let source_path = vault.root.join(relative);
            if let Err(err) = validate_no_symlink_components(&vault.root, &source_path) {
                failed_path = Some(relative.clone());
                failure = Some(err.to_string());
                break;
            }
            let current = match fs::read(&source_path) {
                Ok(bytes) => bytes,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(err) => {
                    failed_path = Some(relative.clone());
                    failure = Some(format!("failed to recheck source before write: {err}"));
                    break;
                }
            };
            let expected = staged_files[index]
                .2
                .as_ref()
                .map(|bytes| stable_fingerprint(bytes))
                .unwrap_or_else(|| "absent".into());
            let observed = if source_path.exists() {
                stable_fingerprint(&current)
            } else {
                "absent".into()
            };
            if observed != expected {
                let indexed = &staged_files[index].1;
                let intended = &staged_files[index].3;
                let intended_text = String::from_utf8_lossy(intended).into_owned();
                let conflict = persist_conflict(
                    &vault.root,
                    &self.sequence,
                    ConflictFiles {
                        identity: &indexed.identity,
                        relative_path: relative,
                        resource_location: &indexed.relative_path,
                        expected_fingerprint: &expected,
                        observed_fingerprint: &observed,
                        external: &current,
                        intended: &intended_text,
                        base_resource: staged_files[index].2.as_ref().map(|_| &indexed.value),
                    },
                )?;
                vault.conflicts.push(conflict.clone());
                vault.diagnostics.push(conflict_diagnostic(&conflict));
                write_conflict = Some(conflict);
                failed_path = Some(relative.clone());
                failure = Some(
                    "source changed after batch preparation; staged write was not applied".into(),
                );
                break;
            }
            let write_result = if staged_files[index].2.is_none() {
                use std::io::Write;
                fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&source_path)
                    .and_then(|mut file| file.write_all(after).and_then(|_| file.sync_all()))
                    .map_err(|err| AppError::Infrastructure {
                        code: "VAULT_CREATE_ERROR",
                        message: format!("failed to create staged resource: {err}"),
                    })
            } else {
                write_target(&source_path, after)
            };
            if let Err(err) = write_result {
                failed_path = Some(relative.clone());
                failure = Some(err.to_string());
                break;
            }
            applied_paths.push(relative.clone());
            if let Some(file) = record
                .get_mut("files")
                .and_then(Value::as_array_mut)
                .and_then(|files| files.get_mut(index))
            {
                file["applied"] = Value::Bool(true);
            }
            record["appliedPaths"] = serde_json::json!(applied_paths);
            record["status"] = Value::String("applying".into());
            write_staged_operation_record(&operation_path, &record)?;
            vault
                .self_writes
                .insert(relative.clone(), stable_fingerprint(after));
        }
        let status = if failed_path.is_some() {
            "partial"
        } else {
            "complete"
        };
        record["status"] = Value::String(status.into());
        if let Some(path) = &failed_path {
            record["failedPath"] = Value::String(path.clone());
            record["failure"] = Value::String(failure.clone().unwrap_or_default());
        }
        write_staged_operation_record(&operation_path, &record)?;

        if status == "complete" {
            vault
                .undo_history
                .push(VaultHistory::Staged(operation_id.clone()));
            if vault.undo_history.len() > 50 {
                let overflow = vault.undo_history.len() - 50;
                vault.undo_history.drain(0..overflow);
            }
            vault.redo_history.clear();
        } else if status != "complete" {
            vault.diagnostics.push(VaultDiagnostic {
                code: "STAGED_OPERATION_PARTIAL".into(),
                message: format!(
                    "A multi-file edit stopped after {} file(s). Before and intended versions are in {recovery_directory}.",
                    applied_paths.len()
                ),
                relative_path: recovery_directory.clone(),
                resource_identity: None,
                recovery_id: Some(operation_id.clone()),
            });
        }

        let changed = applied_paths.iter().cloned().collect::<BTreeSet<_>>();
        if !changed.is_empty() {
            let (resources, diagnostics) =
                scan_changed_files(&vault.root, &changed, &vault.resources, &vault.diagnostics)?;
            vault.resources = resources;
            vault.reverse_references = build_reverse_index(&vault.resources);
            vault.diagnostics = diagnostics;
            if changed.contains(MANIFEST_FILE) {
                refresh_manifest_state(vault);
            }
            vault
                .diagnostics
                .extend(vault.conflicts.iter().map(conflict_diagnostic));
            vault.revision = vault.revision.saturating_add(1);
        }
        Ok(VaultBatchMutationResult {
            snapshot: snapshot_of(vault),
            conflict: write_conflict,
            staged_operation: Some(VaultStagedOperation {
                id: operation_id,
                status: status.into(),
                applied_paths,
                failed_path,
                failure,
                recovery_directory,
            }),
        })
    }

    pub fn undo_resource_edit(&self, handle: &str) -> Result<VaultMutationResult, AppError> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_mut().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        if vault.pending_history.is_some() {
            return Err(AppError::Application {
                code: "HISTORY_RECOVERY_PENDING",
                message: "Resolve the pending history operation first.".into(),
            });
        }
        let entry = vault
            .undo_history
            .last()
            .cloned()
            .ok_or_else(|| AppError::Application {
                code: "UNDO_EMPTY",
                message: "There are no blueprint edits to undo.".into(),
            })?;
        if let VaultHistory::Staged(id) = &entry {
            let operation_id = prepare_history_operation(&vault.root, &self.sequence, id, true)?;
            vault.pending_history = Some((operation_id.clone(), true));
            let result = self.resolve_staged_operation_locked(vault, &operation_id, "restore")?;
            return Ok(VaultMutationResult {
                snapshot: result.snapshot,
                conflict: result.conflict,
            });
        }
        let mut result = match &entry {
            VaultHistory::Single(single) => {
                apply_history_entry(vault, &self.sequence, single, true)?
            }
            VaultHistory::Deleted(deleted) => {
                apply_deleted_history_entry(vault, &self.sequence, deleted, true)?
            }
            VaultHistory::Staged(_) => {
                return Err(AppError::internal("unexpected staged undo history entry"));
            }
        };
        if result.conflict.is_none() {
            vault.undo_history.pop();
            vault.redo_history.push(entry);
            result.snapshot = snapshot_of(vault);
        }
        Ok(result)
    }

    pub fn redo_resource_edit(&self, handle: &str) -> Result<VaultMutationResult, AppError> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_mut().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        if vault.pending_history.is_some() {
            return Err(AppError::Application {
                code: "HISTORY_RECOVERY_PENDING",
                message: "Resolve the pending history operation first.".into(),
            });
        }
        let entry = vault
            .redo_history
            .last()
            .cloned()
            .ok_or_else(|| AppError::Application {
                code: "REDO_EMPTY",
                message: "There are no blueprint edits to redo.".into(),
            })?;
        if let VaultHistory::Staged(id) = &entry {
            let operation_id = prepare_history_operation(&vault.root, &self.sequence, id, false)?;
            vault.pending_history = Some((operation_id.clone(), false));
            let result = self.resolve_staged_operation_locked(vault, &operation_id, "finish")?;
            return Ok(VaultMutationResult {
                snapshot: result.snapshot,
                conflict: result.conflict,
            });
        }
        let mut result = match &entry {
            VaultHistory::Single(single) => {
                apply_history_entry(vault, &self.sequence, single, false)?
            }
            VaultHistory::Deleted(deleted) => {
                apply_deleted_history_entry(vault, &self.sequence, deleted, false)?
            }
            VaultHistory::Staged(_) => {
                return Err(AppError::internal("unexpected staged redo history entry"));
            }
        };
        if result.conflict.is_none() {
            vault.redo_history.pop();
            vault.undo_history.push(entry);
            result.snapshot = snapshot_of(vault);
        }
        Ok(result)
    }

    pub fn create_resource(
        &self,
        handle: &str,
        mut value: Value,
    ) -> Result<VaultCreateResourceResult, AppError> {
        let kind = value
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let id = value
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if kind == "page"
            && let Some(obj) = value.as_object_mut()
        {
            let has_states = obj
                .get("states")
                .and_then(Value::as_array)
                .is_some_and(|states| !states.is_empty());
            if !has_states {
                obj.insert("states".to_string(), serde_json::json!(["default"]));
            }
        }
        let identity = format!("{kind}:{id}");
        let result = self.apply_resource_changes_with_writer(
            handle,
            Vec::new(),
            Some(value),
            None,
            crate::storage::atomic::write_atomic,
        )?;
        Ok(VaultCreateResourceResult {
            snapshot: result.snapshot,
            identity,
            conflict: result.conflict,
            staged_operation: result.staged_operation,
        })
    }

    /// Deletes an editable resource after rechecking its indexed fingerprint.
    pub fn delete_resource(
        &self,
        handle: &str,
        identity: &str,
        expected_fingerprint: &str,
    ) -> Result<VaultSnapshot, AppError> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_mut().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        ensure_history_ready(vault)?;
        let resource =
            vault
                .resources
                .get(identity)
                .cloned()
                .ok_or_else(|| AppError::Application {
                    code: "RESOURCE_NOT_FOUND",
                    message: format!("resource '{identity}' is not indexed in this vault."),
                })?;
        if !is_editable_kind(&resource.kind) || resource.stale {
            return Err(AppError::Application {
                code: "RESOURCE_NOT_DELETABLE",
                message: "This resource is read-only or has a stale source.".into(),
            });
        }
        if resource.fingerprint != expected_fingerprint {
            return Err(AppError::Application {
                code: "RESOURCE_CHANGED",
                message: "The resource changed on disk. Refresh it before deleting.".into(),
            });
        }
        if vault.manifest.entry.as_deref() == Some(identity) {
            return Err(AppError::Application {
                code: "ENTRY_PAGE_DELETE_BLOCKED",
                message: "Choose another entry page before deleting the current entry page.".into(),
            });
        }
        let source = resource.relative_path.split('#').next().unwrap_or_default();
        if !is_safe_relative_path(source) {
            return Err(AppError::validation(
                "resource path is not a safe vault-relative path",
            ));
        }
        let path = vault.root.join(source);
        ensure_contained_file(&vault.root, &path)?;
        validate_no_symlink_components(&vault.root, &path)?;
        let bytes = fs::read(&path).map_err(|err| AppError::Infrastructure {
            code: "VAULT_READ_ERROR",
            message: format!("failed to recheck resource before delete: {err}"),
        })?;
        if stable_fingerprint(&bytes) != expected_fingerprint {
            return Err(AppError::Application {
                code: "RESOURCE_CHANGED",
                message: "The resource changed on disk. Refresh it before deleting.".into(),
            });
        }
        let relative = source.to_string();
        if let Some((_, location)) = resource.relative_path.split_once('#') {
            let mut source_value: Value =
                serde_json::from_slice(&bytes).map_err(|err| AppError::Application {
                    code: "RESOURCE_JSON_INVALID",
                    message: format!("resource source is invalid JSON: {err}"),
                })?;
            if let Some(token_id) = location
                .strip_prefix("tokens[")
                .and_then(|value| value.strip_suffix(']'))
            {
                if resource.kind != "token" {
                    return Err(AppError::validation(
                        "resource location does not match its kind",
                    ));
                }
                source_value
                    .get_mut("tokens")
                    .and_then(Value::as_object_mut)
                    .and_then(|tokens| tokens.remove(token_id))
                    .ok_or_else(|| AppError::Application {
                        code: "RESOURCE_LOCATION_STALE",
                        message: "token moved; refresh the vault before deleting".into(),
                    })?;
            } else {
                let Some(open) = location.rfind('[') else {
                    return Err(AppError::validation(
                        "collection resource location is invalid",
                    ));
                };
                let collection_id = &location[..open];
                let index = location[open + 1..]
                    .strip_suffix(']')
                    .and_then(|value| value.parse::<usize>().ok())
                    .ok_or_else(|| AppError::validation("collection resource index is invalid"))?;
                if source_value.get("kind").and_then(Value::as_str) != Some("collection")
                    || source_value.get("id").and_then(Value::as_str) != Some(collection_id)
                {
                    return Err(AppError::Application {
                        code: "RESOURCE_LOCATION_STALE",
                        message: "collection changed; refresh the vault before deleting".into(),
                    });
                }
                let members = source_value
                    .get_mut("resources")
                    .and_then(Value::as_array_mut)
                    .ok_or_else(|| AppError::validation("collection resources must be an array"))?;
                let member = members.get(index).ok_or_else(|| AppError::Application {
                    code: "RESOURCE_LOCATION_STALE",
                    message: "collection member moved; refresh the vault before deleting".into(),
                })?;
                if member.get("kind").and_then(Value::as_str) != Some(resource.kind.as_str())
                    || member.get("id").and_then(Value::as_str) != Some(resource.id.as_str())
                {
                    return Err(AppError::Application {
                        code: "RESOURCE_LOCATION_STALE",
                        message: "collection member moved; refresh the vault before deleting"
                            .into(),
                    });
                }
                members.remove(index);
            }
            let after = serde_json::to_vec_pretty(&source_value).map_err(|err| {
                AppError::Infrastructure {
                    code: "VAULT_SERIALIZE_ERROR",
                    message: format!("failed to serialize collection after deletion: {err}"),
                }
            })?;
            crate::storage::atomic::write_atomic(&path, &after)?;
            vault
                .self_writes
                .insert(relative.clone(), stable_fingerprint(&after));
            vault
                .undo_history
                .push(VaultHistory::Single(VaultEditHistory {
                    identity: identity.into(),
                    relative_path: relative.clone(),
                    created: false,
                    before: bytes.clone(),
                    after,
                }));
        } else {
            fs::remove_file(&path).map_err(|err| AppError::Infrastructure {
                code: "VAULT_DELETE_ERROR",
                message: format!("failed to delete resource source: {err}"),
            })?;
            vault
                .self_writes
                .insert(relative.clone(), "<deleted>".into());
            vault
                .undo_history
                .push(VaultHistory::Deleted(VaultDeleteHistory {
                    identity: identity.into(),
                    relative_path: relative.clone(),
                    before: bytes,
                }));
        }
        if vault.undo_history.len() > 50 {
            vault.undo_history.remove(0);
        }
        vault.redo_history.clear();
        let changed = BTreeSet::from([relative]);
        let (resources, diagnostics) =
            scan_changed_files(&vault.root, &changed, &vault.resources, &vault.diagnostics)?;
        vault.resources = resources;
        vault.reverse_references = build_reverse_index(&vault.resources);
        vault.diagnostics = diagnostics;
        vault.revision = vault.revision.saturating_add(1);
        Ok(snapshot_of(vault))
    }

    pub fn inspect_staged_operation(
        &self,
        handle: &str,
        operation_id: &str,
        file_index: usize,
    ) -> Result<VaultStagedOperationReview, AppError> {
        let active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_ref().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        let (_directory, operation_record, files) =
            read_staged_operation(&vault.root, operation_id)?;
        let operation = staged_operation_dto(operation_id, &operation_record);
        let selected = files.get(file_index).ok_or_else(|| AppError::Application {
            code: "STAGED_FILE_NOT_FOUND",
            message: "staged operation file index is out of range".into(),
        })?;
        let source = vault.root.join(&selected.relative_path);
        let (current_content, current_fingerprint) =
            match read_optional_spec_file(&vault.root, &source)? {
                Some(bytes) => (
                    Some(String::from_utf8_lossy(&bytes).into_owned()),
                    Some(stable_fingerprint(&bytes)),
                ),
                None => (None, None),
            };
        let summaries = files
            .iter()
            .enumerate()
            .map(|(index, file)| VaultStagedFileSummary {
                index,
                path: file.relative_path.clone(),
                applied: file.applied,
                before_fingerprint: if file.before_absent {
                    "absent".into()
                } else {
                    stable_fingerprint(&file.before)
                },
                after_fingerprint: stable_fingerprint(&file.after),
            })
            .collect();
        let selected_file = VaultStagedFileReview {
            index: file_index,
            path: selected.relative_path.clone(),
            applied: selected.applied,
            before_content: if selected.before_absent {
                "<file absent>".into()
            } else {
                String::from_utf8_lossy(&selected.before).into_owned()
            },
            after_content: String::from_utf8_lossy(&selected.after).into_owned(),
            current_content,
            current_fingerprint,
        };
        Ok(VaultStagedOperationReview {
            operation,
            files: summaries,
            selected_file,
        })
    }

    pub fn resolve_staged_operation(
        &self,
        handle: &str,
        operation_id: &str,
        resolution: &str,
    ) -> Result<VaultBatchMutationResult, AppError> {
        if !matches!(resolution, "finish" | "restore") {
            return Err(AppError::validation(
                "staged operation resolution must be finish or restore",
            ));
        }
        let mut active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_mut().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        if vault
            .pending_history
            .as_ref()
            .is_some_and(|(id, _)| id != operation_id)
        {
            return Err(AppError::Application {
                code: "HISTORY_RECOVERY_PENDING",
                message: "Resolve the pending history operation first.".into(),
            });
        }
        self.resolve_staged_operation_locked(vault, operation_id, resolution)
    }

    fn resolve_staged_operation_locked(
        &self,
        vault: &mut OpenVault,
        operation_id: &str,
        resolution: &str,
    ) -> Result<VaultBatchMutationResult, AppError> {
        let (directory, mut operation_record, files) =
            read_staged_operation(&vault.root, operation_id)?;
        let status = operation_record
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !matches!(status, "prepared" | "applying" | "partial") {
            return Err(AppError::Application {
                code: "STAGED_OPERATION_NOT_PENDING",
                message: format!("staged operation is already '{status}'"),
            });
        }
        operation_record["resolution"] = Value::String(resolution.into());
        operation_record["status"] = Value::String("applying".into());
        write_staged_operation_record(&directory, &operation_record)?;

        let indices: Vec<usize> = if resolution == "restore" {
            (0..files.len()).rev().collect()
        } else {
            (0..files.len()).collect()
        };
        let mut changed = BTreeSet::new();
        let mut conflict = None;
        let mut failed_path = None;
        let mut failure = None;
        for index in indices {
            let staged = &files[index];
            let source = vault.root.join(&staged.relative_path);
            if staged.before_absent {
                let current = match read_optional_spec_file(&vault.root, &source) {
                    Ok(value) => value,
                    Err(err) => {
                        failed_path = Some(staged.relative_path.clone());
                        failure = Some(err.to_string());
                        break;
                    }
                };
                let current_matches_after = current.as_ref().is_some_and(|bytes| {
                    stable_fingerprint(bytes) == stable_fingerprint(&staged.after)
                });
                let already_target = if resolution == "finish" {
                    current_matches_after
                } else {
                    current.is_none()
                };
                if !already_target {
                    let matches_alternate = if resolution == "finish" {
                        current.is_none()
                    } else {
                        current_matches_after
                    };
                    if !matches_alternate {
                        conflict = Some(persist_staged_resolution_conflict(
                            vault,
                            &self.sequence,
                            operation_id,
                            staged,
                            if resolution == "finish" {
                                &[]
                            } else {
                                &staged.after
                            },
                            if resolution == "finish" {
                                &staged.after
                            } else {
                                &[]
                            },
                            current.as_deref(),
                        )?);
                        failed_path = Some(staged.relative_path.clone());
                        failure = Some("created file differs from the staged version; it was preserved for conflict review".into());
                        break;
                    }
                    let rechecked = read_optional_spec_file(&vault.root, &source)?;
                    if rechecked != current {
                        conflict = Some(persist_staged_resolution_conflict(
                            vault,
                            &self.sequence,
                            operation_id,
                            staged,
                            if resolution == "finish" {
                                &[]
                            } else {
                                &staged.after
                            },
                            if resolution == "finish" {
                                &staged.after
                            } else {
                                &[]
                            },
                            rechecked.as_deref(),
                        )?);
                        failed_path = Some(staged.relative_path.clone());
                        failure = Some("created file changed during recovery preparation".into());
                        break;
                    }
                    let write_result = if resolution == "finish" {
                        use std::io::Write;
                        fs::OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .open(&source)
                            .and_then(|mut file| {
                                file.write_all(&staged.after).and_then(|_| file.sync_all())
                            })
                    } else {
                        fs::remove_file(&source)
                    };
                    if let Err(err) = write_result {
                        failed_path = Some(staged.relative_path.clone());
                        failure = Some(format!("failed to recover created file: {err}"));
                        break;
                    }
                    vault.self_writes.insert(
                        staged.relative_path.clone(),
                        if resolution == "finish" {
                            stable_fingerprint(&staged.after)
                        } else {
                            "absent".into()
                        },
                    );
                    changed.insert(staged.relative_path.clone());
                }
                set_staged_file_resolution(&mut operation_record, index, resolution, true)?;
                update_staged_applied_paths(&mut operation_record, &files, index, resolution);
                write_staged_operation_record(&directory, &operation_record)?;
                continue;
            }
            let (target, alternate) = if resolution == "finish" {
                (&staged.after, &staged.before)
            } else {
                (&staged.before, &staged.after)
            };
            let current = match read_optional_spec_file(&vault.root, &source) {
                Ok(Some(bytes)) => bytes,
                Ok(None) => {
                    let conflict_result = persist_staged_resolution_conflict(
                        vault,
                        &self.sequence,
                        operation_id,
                        staged,
                        alternate,
                        target,
                        None,
                    )?;
                    conflict = Some(conflict_result);
                    failed_path = Some(staged.relative_path.clone());
                    failure = Some("source file is missing".into());
                    break;
                }
                Err(err) => {
                    failed_path = Some(staged.relative_path.clone());
                    failure = Some(err.to_string());
                    break;
                }
            };
            let current_fingerprint = stable_fingerprint(&current);
            let target_fingerprint = stable_fingerprint(target);
            let alternate_fingerprint = stable_fingerprint(alternate);
            if current_fingerprint == target_fingerprint {
                set_staged_file_resolution(&mut operation_record, index, resolution, true)?;
                update_staged_applied_paths(&mut operation_record, &files, index, resolution);
                write_staged_operation_record(&directory, &operation_record)?;
                continue;
            }
            if current_fingerprint != alternate_fingerprint {
                conflict = Some(persist_staged_resolution_conflict(
                    vault,
                    &self.sequence,
                    operation_id,
                    staged,
                    alternate,
                    target,
                    Some(&current),
                )?);
                failed_path = Some(staged.relative_path.clone());
                failure = Some(
                    "source differs from both staged versions; it was preserved for conflict review".into(),
                );
                break;
            }

            let rechecked = match read_optional_spec_file(&vault.root, &source) {
                Ok(Some(bytes)) => bytes,
                Ok(None) => {
                    conflict = Some(persist_staged_resolution_conflict(
                        vault,
                        &self.sequence,
                        operation_id,
                        staged,
                        alternate,
                        target,
                        None,
                    )?);
                    failed_path = Some(staged.relative_path.clone());
                    failure = Some("source disappeared during recovery preparation".into());
                    break;
                }
                Err(err) => {
                    failed_path = Some(staged.relative_path.clone());
                    failure = Some(err.to_string());
                    break;
                }
            };
            if stable_fingerprint(&rechecked) != alternate_fingerprint {
                conflict = Some(persist_staged_resolution_conflict(
                    vault,
                    &self.sequence,
                    operation_id,
                    staged,
                    alternate,
                    target,
                    Some(&rechecked),
                )?);
                failed_path = Some(staged.relative_path.clone());
                failure = Some("source changed during recovery preparation".into());
                break;
            }
            if let Err(err) = crate::storage::atomic::write_atomic(&source, target) {
                failed_path = Some(staged.relative_path.clone());
                failure = Some(err.to_string());
                break;
            }
            vault
                .self_writes
                .insert(staged.relative_path.clone(), stable_fingerprint(target));
            changed.insert(staged.relative_path.clone());
            set_staged_file_resolution(&mut operation_record, index, resolution, true)?;
            update_staged_applied_paths(&mut operation_record, &files, index, resolution);
            write_staged_operation_record(&directory, &operation_record)?;
        }

        let final_status = if failed_path.is_some() {
            "partial"
        } else if resolution == "finish" {
            "complete"
        } else {
            "restored"
        };
        operation_record["status"] = Value::String(final_status.into());
        operation_record["resolution"] = Value::String(resolution.into());
        if let Some(path) = &failed_path {
            operation_record["failedPath"] = Value::String(path.clone());
            operation_record["failure"] = Value::String(failure.clone().unwrap_or_default());
        } else {
            if let Some(object) = operation_record.as_object_mut() {
                object.remove("failedPath");
                object.remove("failure");
            }
        }
        write_staged_operation_record(&directory, &operation_record)?;
        if final_status != "partial"
            && vault
                .pending_history
                .as_ref()
                .is_some_and(|(id, _)| id == operation_id)
            && let Some((_, undo)) = vault.pending_history.take()
            && ((undo && resolution == "restore") || (!undo && resolution == "finish"))
        {
            if undo {
                if let Some(entry) = vault.undo_history.pop() {
                    vault.redo_history.push(entry);
                }
            } else if let Some(entry) = vault.redo_history.pop() {
                vault.undo_history.push(entry);
            }
        }
        if final_status == "complete"
            && operation_record
                .get("historyReplay")
                .and_then(Value::as_bool)
                != Some(true)
        {
            vault
                .undo_history
                .push(VaultHistory::Staged(operation_id.into()));
            if vault.undo_history.len() > 50 {
                vault.undo_history.remove(0);
            }
            vault.redo_history.clear();
        }
        if !changed.is_empty() {
            let (resources, diagnostics) =
                scan_changed_files(&vault.root, &changed, &vault.resources, &vault.diagnostics)?;
            vault.resources = resources;
            vault.reverse_references = build_reverse_index(&vault.resources);
            vault.diagnostics = diagnostics;
            if changed.contains(MANIFEST_FILE) {
                refresh_manifest_state(vault);
            }
        }
        vault.diagnostics.retain(|diagnostic| {
            diagnostic.recovery_id.as_deref() != Some(operation_id)
                && !(diagnostic.code == "STAGED_OPERATION_PARTIAL"
                    && diagnostic.relative_path.ends_with(operation_id))
        });
        if final_status == "partial" {
            vault.diagnostics.push(VaultDiagnostic {
                code: "STAGED_OPERATION_RECOVERY".into(),
                message: format!(
                    "Multi-file recovery stopped at {}. Both staged versions are retained for review.",
                    failed_path.as_deref().unwrap_or("an unknown path")
                ),
                relative_path: format!(".graphite/recovery/staged/{operation_id}"),
                resource_identity: None,
                recovery_id: Some(operation_id.into()),
            });
        }
        vault
            .diagnostics
            .extend(vault.conflicts.iter().map(conflict_diagnostic));
        vault.revision = vault.revision.saturating_add(1);
        let applied_paths = operation_record
            .get("appliedPaths")
            .and_then(Value::as_array)
            .map(|paths| {
                paths
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        Ok(VaultBatchMutationResult {
            snapshot: snapshot_of(vault),
            conflict,
            staged_operation: Some(VaultStagedOperation {
                id: operation_id.into(),
                status: final_status.into(),
                applied_paths,
                failed_path,
                failure,
                recovery_directory: format!(".graphite/recovery/staged/{operation_id}"),
            }),
        })
    }

    pub fn inspect_conflict(
        &self,
        handle: &str,
        conflict_id: &str,
    ) -> Result<VaultConflictReview, AppError> {
        let active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_ref().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        let (directory, record) = read_conflict_record(&vault.root, conflict_id)?;
        let source = record
            .get("relativePath")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::Application {
                code: "CONFLICT_RECORD_INVALID",
                message: "conflict record has no source path".into(),
            })?;
        if !is_safe_relative_path(source) {
            return Err(AppError::Application {
                code: "CONFLICT_RECORD_INVALID",
                message: "conflict source path is unsafe".into(),
            });
        }
        let current_path = vault.root.join(source);
        let current_content = match fs::symlink_metadata(&current_path) {
            Ok(_) => read_conflict_content(&vault.root, &current_path)?,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(err) => {
                return Err(AppError::Infrastructure {
                    code: "VAULT_READ_ERROR",
                    message: format!("failed to inspect conflict source: {err}"),
                });
            }
        };
        let identity = record
            .get("identity")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::Application {
                code: "CONFLICT_RECORD_INVALID",
                message: "conflict record has no identity".into(),
            })?;
        let observed_fingerprint = record
            .get("observedFingerprint")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::Application {
                code: "CONFLICT_RECORD_INVALID",
                message: "conflict record has no observed fingerprint".into(),
            })?;
        let external_content =
            read_conflict_content(&vault.root, &directory.join("external.json"))?;
        let intended_content =
            read_conflict_content(&vault.root, &directory.join("intended.json"))?;
        let base_resource =
            read_optional_conflict_json(&vault.root, &directory.join("base-resource.json"))?;
        Ok(VaultConflictReview {
            id: conflict_id.into(),
            identity: identity.into(),
            external_resource: resource_value_in_source(&external_content, identity),
            intended_resource: resource_value_in_source(&intended_content, identity),
            base_resource,
            external_content,
            intended_content,
            current_content,
            observed_fingerprint: observed_fingerprint.into(),
        })
    }

    pub fn resolve_conflict(
        &self,
        handle: &str,
        conflict_id: &str,
        resolution: &str,
        merged_resource: Option<Value>,
    ) -> Result<VaultMutationResult, AppError> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| AppError::internal("vault state is unavailable"))?;
        let vault = active.as_mut().ok_or_else(|| AppError::Application {
            code: "NO_OPEN_VAULT",
            message: "Open a blueprint vault first.".into(),
        })?;
        validate_handle(vault, handle)?;
        let (directory, record) = read_conflict_record(&vault.root, conflict_id)?;
        let identity = record
            .get("identity")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::Application {
                code: "CONFLICT_RECORD_INVALID",
                message: "conflict record has no resource identity".into(),
            })?
            .to_string();
        match resolution {
            "reload" => {}
            "merge" => {
                if identity == "manifest:project" {
                    let value = merged_resource.as_ref().ok_or_else(|| {
                        AppError::validation("merge resolution requires a manifest object")
                    })?;
                    let manifest: VaultManifest = serde_json::from_value(value.clone())
                        .map_err(|err| AppError::validation(format!("invalid manifest: {err}")))?;
                    validate_manifest(&manifest)?;
                    let intended = serde_json::to_vec_pretty(value).map_err(|err| {
                        AppError::internal(format!("manifest serialization failed: {err}"))
                    })?;
                    let current =
                        read_optional_spec_file(&vault.root, &vault.root.join(MANIFEST_FILE))?;
                    let actual = current
                        .as_ref()
                        .map(|bytes| stable_fingerprint(bytes))
                        .unwrap_or_else(|| "absent".into());
                    let expected = record
                        .get("observedFingerprint")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if actual != expected {
                        let conflict = persist_conflict(
                            &vault.root,
                            &self.sequence,
                            ConflictFiles {
                                identity: "manifest:project",
                                relative_path: MANIFEST_FILE,
                                resource_location: MANIFEST_FILE,
                                expected_fingerprint: expected,
                                observed_fingerprint: &actual,
                                external: current.as_deref().unwrap_or_default(),
                                intended: std::str::from_utf8(&intended).map_err(|err| {
                                    AppError::internal(format!("manifest encoding failed: {err}"))
                                })?,
                                base_resource: None,
                            },
                        )?;
                        vault.conflicts.push(conflict.clone());
                        vault.diagnostics.push(conflict_diagnostic(&conflict));
                        return Ok(VaultMutationResult {
                            snapshot: snapshot_of(vault),
                            conflict: Some(conflict),
                        });
                    }
                    write_board_checked(
                        &vault.root.join(MANIFEST_FILE),
                        &intended,
                        current.is_none(),
                    )?;
                    vault
                        .self_writes
                        .insert(MANIFEST_FILE.into(), stable_fingerprint(&intended));
                } else if identity == "board:layout" {
                    let value = merged_resource.as_ref().ok_or_else(|| {
                        AppError::validation("merge resolution requires a board object")
                    })?;
                    let board: VaultBoard = serde_json::from_value(value.clone())
                        .map_err(|err| AppError::validation(format!("invalid board: {err}")))?;
                    validate_board(&board)?;
                    let intended = serde_json::to_vec_pretty(&board).map_err(|err| {
                        AppError::internal(format!("failed to serialize board: {err}"))
                    })?;
                    let expected = record
                        .get("observedFingerprint")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let current = read_optional_board_bytes(&vault.root)?;
                    let actual = current
                        .as_ref()
                        .map(|bytes| stable_fingerprint(bytes))
                        .unwrap_or_else(|| "<absent>".into());
                    if actual != expected {
                        let conflict = persist_conflict(
                            &vault.root,
                            &self.sequence,
                            ConflictFiles {
                                identity: "board:layout",
                                relative_path: BOARD_FILE,
                                resource_location: BOARD_FILE,
                                expected_fingerprint: expected,
                                observed_fingerprint: &actual,
                                external: current.as_deref().unwrap_or_default(),
                                intended: std::str::from_utf8(&intended).map_err(|err| {
                                    AppError::internal(format!("board encoding failed: {err}"))
                                })?,
                                base_resource: None,
                            },
                        )?;
                        vault.diagnostics.push(conflict_diagnostic(&conflict));
                        vault.conflicts.push(conflict.clone());
                        return Ok(VaultMutationResult {
                            snapshot: snapshot_of(vault),
                            conflict: Some(conflict),
                        });
                    }
                    write_board_checked(
                        &vault.root.join(BOARD_FILE),
                        &intended,
                        current.is_none(),
                    )?;
                    vault
                        .self_writes
                        .insert(BOARD_FILE.into(), stable_fingerprint(&intended));
                } else {
                    let indexed = vault.resources.get(&identity).cloned().ok_or_else(|| {
                        AppError::Application {
                            code: "RESOURCE_NOT_FOUND",
                            message: format!(
                                "conflicted resource '{identity}' is no longer indexed"
                            ),
                        }
                    })?;
                    let merged = merged_resource.as_ref().ok_or_else(|| {
                        AppError::validation("merge resolution requires a resource object")
                    })?;
                    let source = record
                        .get("relativePath")
                        .and_then(Value::as_str)
                        .ok_or_else(|| AppError::Application {
                            code: "CONFLICT_RECORD_INVALID",
                            message: "conflict record has no source path".into(),
                        })?;
                    let expected = record
                        .get("observedFingerprint")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let path = vault.root.join(source);
                    ensure_contained_file(&vault.root, &path)?;
                    let bytes = fs::read(&path).map_err(|err| AppError::Infrastructure {
                        code: "VAULT_READ_ERROR",
                        message: format!("failed to read conflict source: {err}"),
                    })?;
                    let actual = stable_fingerprint(&bytes);
                    if actual != expected {
                        let external = String::from_utf8_lossy(&bytes).into_owned();
                        let intended = patch_indexed_resource(&indexed, merged)?;
                        let new_conflict = persist_conflict(
                            &vault.root,
                            &self.sequence,
                            ConflictFiles {
                                identity: &identity,
                                relative_path: source,
                                resource_location: &indexed.relative_path,
                                expected_fingerprint: expected,
                                observed_fingerprint: &actual,
                                external: external.as_bytes(),
                                intended: &intended,
                                base_resource: None,
                            },
                        )?;
                        vault.conflicts.push(new_conflict.clone());
                        vault.diagnostics.push(conflict_diagnostic(&new_conflict));
                        return Ok(VaultMutationResult {
                            snapshot: snapshot_of(vault),
                            conflict: Some(new_conflict),
                        });
                    }
                    let current =
                        String::from_utf8(bytes).map_err(|err| AppError::Application {
                            code: "RESOURCE_ENCODING_INVALID",
                            message: format!("resource source is not UTF-8: {err}"),
                        })?;
                    let content = patch_source_value(&indexed, &current, merged)?;
                    crate::storage::atomic::write_atomic(&path, content.as_bytes())?;
                    vault
                        .self_writes
                        .insert(source.into(), stable_fingerprint(content.as_bytes()));
                }
            }
            _ => return Err(AppError::validation("resolution must be reload or merge")),
        }
        mark_conflict_resolved(&directory, resolution)?;
        vault
            .conflicts
            .retain(|conflict| conflict.id != conflict_id);
        let (resources, diagnostics) = scan_vault(&vault.root)?;
        vault.resources = resources;
        vault.reverse_references = build_reverse_index(&vault.resources);
        vault.diagnostics = diagnostics;
        refresh_manifest_state(vault);
        vault
            .diagnostics
            .extend(vault.conflicts.iter().map(conflict_diagnostic));
        vault.revision = vault.revision.saturating_add(1);
        Ok(VaultMutationResult {
            snapshot: snapshot_of(vault),
            conflict: None,
        })
    }
}

fn collect_changed_paths(
    result: notify::Result<notify::Event>,
    root: &Path,
    changed: &mut BTreeSet<String>,
) {
    if let Ok(event) = result {
        // Linux inotify reports reads and closes too. Indexing and fingerprinting
        // must not turn those access notifications into external edits.
        if matches!(event.kind, notify::EventKind::Access(_)) {
            return;
        }
        for path in event.paths {
            if let Ok(relative) = path.strip_prefix(root)
                && let Some(relative) = relative.to_str()
                && is_spec_path(relative)
            {
                let normalized = relative.replace('\\', "/");
                let is_real_directory = fs::symlink_metadata(&path)
                    .is_ok_and(|metadata| metadata.is_dir() && !metadata.file_type().is_symlink());
                if !is_real_directory {
                    changed.insert(normalized);
                }
            }
        }
    }
}

fn ensure_history_ready(vault: &OpenVault) -> Result<(), AppError> {
    if vault.pending_history.is_some() {
        return Err(AppError::Application {
            code: "HISTORY_RECOVERY_PENDING",
            message: "Resolve the pending history operation first.".into(),
        });
    }
    Ok(())
}

fn prepare_history_operation(
    root: &Path,
    sequence: &AtomicU64,
    source_id: &str,
    undo: bool,
) -> Result<String, AppError> {
    let (_, mut record, files) = read_staged_operation(root, source_id)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let id = format!(
        "history-{}-{nonce}-{}",
        std::process::id(),
        sequence.fetch_add(1, Ordering::Relaxed)
    );
    let relative = format!(".graphite/recovery/staged/{id}");
    let directory = ensure_vault_directory(root, &relative)?;
    let backups = ensure_vault_directory(root, &format!("{relative}/files"))?;
    for (index, file) in files.iter().enumerate() {
        if !file.before_absent {
            crate::storage::atomic::write_atomic(
                &backups.join(format!("{index:03}.before")),
                &file.before,
            )?;
        }
        crate::storage::atomic::write_atomic(
            &backups.join(format!("{index:03}.after")),
            &file.after,
        )?;
    }
    let raw_files = record
        .get_mut("files")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| AppError::internal("staged history has no files"))?;
    for file in raw_files {
        file["applied"] = Value::Bool(undo);
        file["restored"] = Value::Bool(false);
    }
    record["id"] = Value::String(id.clone());
    record["historyReplay"] = Value::Bool(true);
    record["status"] = Value::String("prepared".into());
    record["appliedPaths"] = if undo {
        serde_json::json!(
            files
                .iter()
                .map(|file| &file.relative_path)
                .collect::<Vec<_>>()
        )
    } else {
        serde_json::json!([])
    };
    record["restoredPaths"] = serde_json::json!([]);
    if let Some(object) = record.as_object_mut() {
        object.remove("resolution");
        object.remove("failedPath");
        object.remove("failure");
    }
    write_staged_operation_record(&directory, &record)?;
    Ok(id)
}

fn apply_deleted_history_entry(
    vault: &mut OpenVault,
    sequence: &AtomicU64,
    entry: &VaultDeleteHistory,
    undo: bool,
) -> Result<VaultMutationResult, AppError> {
    if !is_safe_relative_path(&entry.relative_path) || !is_spec_path(&entry.relative_path) {
        return Err(AppError::Application {
            code: "RESOURCE_PATH_INVALID",
            message: "deleted resource path is no longer safe".into(),
        });
    }
    let source_path = vault.root.join(&entry.relative_path);
    let current = read_optional_spec_file(&vault.root, &source_path)?;
    let matches = if undo {
        current.is_none()
    } else {
        current
            .as_deref()
            .is_some_and(|bytes| stable_fingerprint(bytes) == stable_fingerprint(&entry.before))
    };
    if !matches {
        return deleted_history_conflict(vault, sequence, entry, undo, current.as_deref());
    }

    let rechecked = read_optional_spec_file(&vault.root, &source_path)?;
    let still_matches = if undo {
        rechecked.is_none()
    } else {
        rechecked
            .as_deref()
            .is_some_and(|bytes| stable_fingerprint(bytes) == stable_fingerprint(&entry.before))
    };
    if !still_matches {
        return deleted_history_conflict(vault, sequence, entry, undo, rechecked.as_deref());
    }

    if undo {
        use std::io::Write;
        let parent = source_path.parent().ok_or_else(|| AppError::Application {
            code: "RESOURCE_PATH_INVALID",
            message: "deleted resource has no parent directory".into(),
        })?;
        let canonical_parent = parent
            .canonicalize()
            .map_err(|err| AppError::Infrastructure {
                code: "VAULT_CREATE_ERROR",
                message: format!("failed to resolve deleted resource directory: {err}"),
            })?;
        if !canonical_parent.starts_with(&vault.root) {
            return Err(AppError::Application {
                code: "PATH_TRAVERSAL_BLOCKED",
                message: "deleted resource directory escapes the selected vault".into(),
            });
        }
        let file_name = source_path
            .file_name()
            .ok_or_else(|| AppError::Application {
                code: "RESOURCE_PATH_INVALID",
                message: "deleted resource has no file name".into(),
            })?;
        let restore_path = canonical_parent.join(file_name);
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&restore_path)
        {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                let external = read_optional_spec_file(&vault.root, &restore_path)?;
                return deleted_history_conflict(vault, sequence, entry, true, external.as_deref());
            }
            Err(err) => {
                return Err(AppError::Infrastructure {
                    code: "VAULT_CREATE_ERROR",
                    message: format!("failed to restore deleted resource: {err}"),
                });
            }
        };
        if let Err(err) = file.write_all(&entry.before).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(&restore_path);
            return Err(AppError::Infrastructure {
                code: "VAULT_CREATE_ERROR",
                message: format!("failed to restore deleted resource: {err}"),
            });
        }
        vault.self_writes.insert(
            entry.relative_path.clone(),
            stable_fingerprint(&entry.before),
        );
    } else {
        fs::remove_file(&source_path).map_err(|err| AppError::Infrastructure {
            code: "VAULT_DELETE_ERROR",
            message: format!("failed to redo resource deletion: {err}"),
        })?;
        vault
            .self_writes
            .insert(entry.relative_path.clone(), "<deleted>".into());
    }

    let changed = BTreeSet::from([entry.relative_path.clone()]);
    let (resources, diagnostics) =
        scan_changed_files(&vault.root, &changed, &vault.resources, &vault.diagnostics)?;
    vault.resources = resources;
    vault.reverse_references = build_reverse_index(&vault.resources);
    vault.diagnostics = diagnostics;
    vault
        .diagnostics
        .extend(vault.conflicts.iter().map(conflict_diagnostic));
    vault.revision = vault.revision.saturating_add(1);
    Ok(VaultMutationResult {
        snapshot: snapshot_of(vault),
        conflict: None,
    })
}

fn deleted_history_conflict(
    vault: &mut OpenVault,
    sequence: &AtomicU64,
    entry: &VaultDeleteHistory,
    undo: bool,
    external: Option<&[u8]>,
) -> Result<VaultMutationResult, AppError> {
    let expected_fingerprint = if undo {
        "absent".to_owned()
    } else {
        stable_fingerprint(&entry.before)
    };
    let observed_fingerprint = external
        .map(stable_fingerprint)
        .unwrap_or_else(|| "absent".into());
    let intended = if undo {
        String::from_utf8_lossy(&entry.before).into_owned()
    } else {
        "<delete resource>".into()
    };
    let conflict = persist_conflict(
        &vault.root,
        sequence,
        ConflictFiles {
            identity: &entry.identity,
            relative_path: &entry.relative_path,
            resource_location: &entry.relative_path,
            expected_fingerprint: &expected_fingerprint,
            observed_fingerprint: &observed_fingerprint,
            external: external.unwrap_or_default(),
            intended: &intended,
            base_resource: None,
        },
    )?;
    vault.diagnostics.push(VaultDiagnostic {
        code: "EXTERNAL_CONFLICT".into(),
        message: "The deleted resource changed during undo or redo; both versions were preserved for review.".into(),
        relative_path: entry.relative_path.clone(),
        resource_identity: Some(entry.identity.clone()),
        recovery_id: None,
    });
    vault.conflicts.push(conflict.clone());
    Ok(VaultMutationResult {
        snapshot: snapshot_of(vault),
        conflict: Some(conflict),
    })
}

fn apply_history_entry(
    vault: &mut OpenVault,
    sequence: &AtomicU64,
    entry: &VaultEditHistory,
    undo: bool,
) -> Result<VaultMutationResult, AppError> {
    if entry.created {
        return apply_created_history_entry(vault, sequence, entry, undo);
    }
    let (expected, intended) = if undo {
        (&entry.after, &entry.before)
    } else {
        (&entry.before, &entry.after)
    };
    let source_path = vault.root.join(&entry.relative_path);
    ensure_contained_file(&vault.root, &source_path)?;
    let current = fs::read(&source_path).map_err(|err| AppError::Infrastructure {
        code: "VAULT_READ_ERROR",
        message: format!("failed to read resource for history operation: {err}"),
    })?;
    let expected_fingerprint = stable_fingerprint(expected);
    let observed_fingerprint = stable_fingerprint(&current);
    if observed_fingerprint != expected_fingerprint {
        let intended_text = String::from_utf8_lossy(intended).into_owned();
        let location = vault
            .resources
            .get(&entry.identity)
            .map(|resource| resource.relative_path.as_str())
            .unwrap_or(&entry.relative_path);
        let conflict = persist_conflict(
            &vault.root,
            sequence,
            ConflictFiles {
                identity: &entry.identity,
                relative_path: &entry.relative_path,
                resource_location: location,
                expected_fingerprint: &expected_fingerprint,
                observed_fingerprint: &observed_fingerprint,
                external: &current,
                intended: &intended_text,
                base_resource: None,
            },
        )?;
        vault.diagnostics.push(VaultDiagnostic {
            code: "EXTERNAL_CONFLICT".into(),
            message: "The source changed after this edit; both versions were preserved for review."
                .into(),
            relative_path: entry.relative_path.clone(),
            resource_identity: Some(entry.identity.clone()),
            recovery_id: None,
        });
        vault.conflicts.push(conflict.clone());
        return Ok(VaultMutationResult {
            snapshot: snapshot_of(vault),
            conflict: Some(conflict),
        });
    }
    let rechecked = fs::read(&source_path).map_err(|err| AppError::Infrastructure {
        code: "VAULT_READ_ERROR",
        message: format!("failed to recheck resource for history operation: {err}"),
    })?;
    let rechecked_fingerprint = stable_fingerprint(&rechecked);
    if rechecked_fingerprint != expected_fingerprint {
        let intended_text = String::from_utf8_lossy(intended).into_owned();
        let location = vault
            .resources
            .get(&entry.identity)
            .map(|resource| resource.relative_path.as_str())
            .unwrap_or(&entry.relative_path);
        let conflict = persist_conflict(
            &vault.root,
            sequence,
            ConflictFiles {
                identity: &entry.identity,
                relative_path: &entry.relative_path,
                resource_location: location,
                expected_fingerprint: &expected_fingerprint,
                observed_fingerprint: &rechecked_fingerprint,
                external: &rechecked,
                intended: &intended_text,
                base_resource: None,
            },
        )?;
        vault.diagnostics.push(VaultDiagnostic {
            code: "EXTERNAL_CONFLICT".into(),
            message: "The source changed during history preparation; both versions were preserved for review.".into(),
            relative_path: entry.relative_path.clone(),
            resource_identity: Some(entry.identity.clone()),
            recovery_id: None,
        });
        vault.conflicts.push(conflict.clone());
        return Ok(VaultMutationResult {
            snapshot: snapshot_of(vault),
            conflict: Some(conflict),
        });
    }
    crate::storage::atomic::write_atomic(&source_path, intended)?;
    vault
        .self_writes
        .insert(entry.relative_path.clone(), stable_fingerprint(intended));
    let changed = BTreeSet::from([entry.relative_path.clone()]);
    let (resources, diagnostics) =
        scan_changed_files(&vault.root, &changed, &vault.resources, &vault.diagnostics)?;
    vault.resources = resources;
    vault.reverse_references = build_reverse_index(&vault.resources);
    vault.diagnostics = diagnostics;
    vault
        .diagnostics
        .extend(vault.conflicts.iter().map(conflict_diagnostic));
    vault.revision = vault.revision.saturating_add(1);
    Ok(VaultMutationResult {
        snapshot: snapshot_of(vault),
        conflict: None,
    })
}

fn apply_created_history_entry(
    vault: &mut OpenVault,
    sequence: &AtomicU64,
    entry: &VaultEditHistory,
    undo: bool,
) -> Result<VaultMutationResult, AppError> {
    let source_path = vault.root.join(&entry.relative_path);
    validate_no_symlink_components(&vault.root, &source_path)?;
    let current = match fs::symlink_metadata(&source_path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => Some(
            fs::read(&source_path).map_err(|err| AppError::Infrastructure {
                code: "VAULT_READ_ERROR",
                message: format!("failed to read created resource for history operation: {err}"),
            })?,
        ),
        Ok(_) => {
            return Err(AppError::Application {
                code: "RESOURCE_PATH_INVALID",
                message: "created resource path is no longer a regular file".into(),
            });
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => {
            return Err(AppError::Infrastructure {
                code: "VAULT_READ_ERROR",
                message: format!("failed to inspect created resource: {err}"),
            });
        }
    };
    let expected = if undo { Some(&entry.after) } else { None };
    let matches = match (expected, current.as_ref()) {
        (Some(expected), Some(current)) => {
            stable_fingerprint(expected) == stable_fingerprint(current)
        }
        (None, None) => true,
        _ => false,
    };
    if !matches {
        return created_history_conflict(vault, sequence, entry, undo, current.as_deref());
    }

    // Recheck immediately before the destructive or exclusive operation. Redo uses
    // create_new, so an external file can never be overwritten by Graphite.
    if undo {
        let rechecked = match fs::read(&source_path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return created_history_conflict(vault, sequence, entry, true, None);
            }
            Err(err) => {
                return Err(AppError::Infrastructure {
                    code: "VAULT_READ_ERROR",
                    message: format!("failed to recheck created resource before undo: {err}"),
                });
            }
        };
        if stable_fingerprint(&rechecked) != stable_fingerprint(&entry.after) {
            return created_history_conflict(vault, sequence, entry, true, Some(&rechecked));
        }
        fs::remove_file(&source_path).map_err(|err| AppError::Infrastructure {
            code: "VAULT_WRITE_ERROR",
            message: format!("failed to remove created resource during undo: {err}"),
        })?;
    } else {
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&source_path)
        {
            Ok(mut file) => {
                use std::io::Write;
                if let Err(err) = file.write_all(&entry.after).and_then(|_| file.sync_all()) {
                    let _ = fs::remove_file(&source_path);
                    return Err(AppError::Infrastructure {
                        code: "VAULT_CREATE_ERROR",
                        message: format!("failed to restore created resource: {err}"),
                    });
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                let unexpected =
                    fs::read(&source_path).map_err(|read_err| AppError::Infrastructure {
                        code: "VAULT_READ_ERROR",
                        message: format!("failed to preserve colliding resource: {read_err}"),
                    })?;
                return created_history_conflict(vault, sequence, entry, false, Some(&unexpected));
            }
            Err(err) => {
                return Err(AppError::Infrastructure {
                    code: "VAULT_CREATE_ERROR",
                    message: format!("failed to recreate resource: {err}"),
                });
            }
        }
    }

    let intended = if undo { &[][..] } else { &entry.after[..] };
    vault.self_writes.insert(
        entry.relative_path.clone(),
        if undo {
            "<deleted>".into()
        } else {
            stable_fingerprint(intended)
        },
    );
    let changed = BTreeSet::from([entry.relative_path.clone()]);
    let (resources, diagnostics) =
        scan_changed_files(&vault.root, &changed, &vault.resources, &vault.diagnostics)?;
    vault.resources = resources;
    vault.reverse_references = build_reverse_index(&vault.resources);
    vault.diagnostics = diagnostics;
    vault
        .diagnostics
        .extend(vault.conflicts.iter().map(conflict_diagnostic));
    vault.revision = vault.revision.saturating_add(1);
    Ok(VaultMutationResult {
        snapshot: snapshot_of(vault),
        conflict: None,
    })
}

fn created_history_conflict(
    vault: &mut OpenVault,
    sequence: &AtomicU64,
    entry: &VaultEditHistory,
    undo: bool,
    external: Option<&[u8]>,
) -> Result<VaultMutationResult, AppError> {
    let expected_fingerprint = if undo {
        stable_fingerprint(&entry.after)
    } else {
        "absent".into()
    };
    let observed_fingerprint = external
        .map(stable_fingerprint)
        .unwrap_or_else(|| "absent".into());
    let intended = if undo {
        String::from("<delete created resource>")
    } else {
        String::from_utf8_lossy(&entry.after).into_owned()
    };
    let conflict = persist_conflict(
        &vault.root,
        sequence,
        ConflictFiles {
            identity: &entry.identity,
            relative_path: &entry.relative_path,
            resource_location: &entry.relative_path,
            expected_fingerprint: &expected_fingerprint,
            observed_fingerprint: &observed_fingerprint,
            external: external.unwrap_or_default(),
            intended: &intended,
            base_resource: None,
        },
    )?;
    vault.diagnostics.push(VaultDiagnostic {
        code: "EXTERNAL_CONFLICT".into(),
        message: "The created resource changed during undo or redo; both versions were preserved for review.".into(),
        relative_path: entry.relative_path.clone(),
        resource_identity: Some(entry.identity.clone()),
        recovery_id: None,
    });
    vault.conflicts.push(conflict.clone());
    Ok(VaultMutationResult {
        snapshot: snapshot_of(vault),
        conflict: Some(conflict),
    })
}

fn snapshot_of(vault: &OpenVault) -> VaultSnapshot {
    VaultSnapshot {
        handle: vault.handle.clone(),
        name: vault.manifest.name.clone(),
        entry: vault.manifest.entry.clone(),
        root_path: vault.root.display().to_string(),
        revision: vault.revision,
        resources: vault.resources.values().cloned().collect(),
        reverse_references: vault.reverse_references.clone(),
        conflicts: vault.conflicts.clone(),
        diagnostics: vault.diagnostics.clone(),
        can_undo: vault.pending_history.is_none() && !vault.undo_history.is_empty(),
        can_redo: vault.pending_history.is_none() && !vault.redo_history.is_empty(),
    }
}

fn stable_fingerprint(bytes: &[u8]) -> String {
    let mut a = 0xcbf29ce484222325_u64;
    let mut b = 0x84222325cbf29ce4_u64;
    for byte in bytes {
        a = (a ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
        b = (b ^ u64::from(*byte).wrapping_add(0x9e3779b9)).rotate_left(7);
        b = b.wrapping_mul(0x517cc1b727220a95);
    }
    format!("{a:016x}{b:016x}")
}

fn build_reverse_index(
    resources: &BTreeMap<String, VaultResource>,
) -> BTreeMap<String, Vec<String>> {
    let mut reverse = BTreeMap::<String, Vec<String>>::new();
    for (identity, resource) in resources {
        for target in &resource.references {
            reverse
                .entry(target.clone())
                .or_default()
                .push(identity.clone());
        }
    }
    reverse
}

pub fn is_resource_identity(identity: &str) -> bool {
    let Some((kind, id)) = identity.split_once(':') else {
        return false;
    };
    !kind.is_empty()
        && !id.is_empty()
        && kind
            .chars()
            .chain(id.chars())
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | '/'))
}

fn is_editable_kind(kind: &str) -> bool {
    matches!(
        kind,
        "page"
            | "module"
            | "layout"
            | "section"
            | "component"
            | "instance"
            | "token"
            | "tokenCollection"
            | "theme"
            | "asset"
            | "model"
            | "endpoint"
            | "requirement"
            | "flow"
            | "relationship"
            | "documentation"
            | "data"
            | "state"
    )
}

pub fn is_safe_relative_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && !path.starts_with('/')
        && !path.as_bytes().get(1).is_some_and(|byte| *byte == b':')
        && path
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

fn asset_mime_type(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "svg" => Some("image/svg+xml"),
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}

fn encode_base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0];
        let second = *chunk.get(1).unwrap_or(&0);
        let third = *chunk.get(2).unwrap_or(&0);
        encoded.push(ALPHABET[(first >> 2) as usize] as char);
        encoded.push(ALPHABET[(((first & 0b11) << 4) | (second >> 4)) as usize] as char);
        encoded.push(if chunk.len() > 1 {
            ALPHABET[(((second & 0b1111) << 2) | (third >> 6)) as usize] as char
        } else {
            '='
        });
        encoded.push(if chunk.len() > 2 {
            ALPHABET[(third & 0b11_1111) as usize] as char
        } else {
            '='
        });
    }
    encoded
}

fn ensure_contained_file(root: &Path, path: &Path) -> Result<(), AppError> {
    let canonical = path.canonicalize().map_err(|err| AppError::Application {
        code: "RESOURCE_PATH_INVALID",
        message: format!("resource file is unavailable: {err}"),
    })?;
    if !canonical.starts_with(root) || !canonical.is_file() {
        return Err(AppError::Application {
            code: "PATH_TRAVERSAL_BLOCKED",
            message: "resource path escapes the selected vault or is not a file".into(),
        });
    }
    Ok(())
}

fn validate_asset_target(
    root: &Path,
    resource: &VaultResource,
    relative_asset: &str,
) -> Result<(), AppError> {
    if !is_safe_relative_path(relative_asset) {
        return Err(AppError::Application {
            code: "INVALID_ASSET_PATH",
            message: "asset path must be a safe vault-relative path".into(),
        });
    }
    let resource_file = resource.relative_path.split('#').next().unwrap_or_default();
    let base = Path::new(resource_file)
        .parent()
        .unwrap_or_else(|| Path::new(""));
    let asset_path = root.join(base.join(relative_asset));
    let canonical = asset_path
        .canonicalize()
        .map_err(|err| AppError::Application {
            code: "ASSET_MISSING",
            message: format!("asset path does not resolve to an existing vault file: {err}"),
        })?;
    if !canonical.starts_with(root) || !canonical.is_file() {
        return Err(AppError::Application {
            code: "PATH_TRAVERSAL_BLOCKED",
            message: "asset path escapes the vault or is not a file".into(),
        });
    }
    Ok(())
}

fn write_staged_operation_record(directory: &Path, record: &Value) -> Result<(), AppError> {
    let bytes = serde_json::to_vec_pretty(record).map_err(|err| AppError::Infrastructure {
        code: "VAULT_RECOVERY_ERROR",
        message: format!("failed to serialize staged operation record: {err}"),
    })?;
    crate::storage::atomic::write_atomic(&directory.join("operation.json"), &bytes)
}

fn resource_value_in_source(source: &str, identity: &str) -> Option<Value> {
    let value: Value = serde_json::from_str(source).ok()?;
    let (kind, id) = identity.split_once(':')?;
    let matches = |candidate: &Value| {
        candidate.get("kind").and_then(Value::as_str) == Some(kind)
            && candidate.get("id").and_then(Value::as_str) == Some(id)
    };
    if matches(&value) {
        return Some(value);
    }
    if let Some(resource) = value
        .get("resources")
        .and_then(Value::as_array)
        .and_then(|resources| resources.iter().find(|resource| matches(resource)))
    {
        return Some(resource.clone());
    }
    if kind == "token" {
        let token = value.get("tokens")?.get(id)?.clone();
        let mut resource = serde_json::Map::new();
        resource.insert("kind".into(), Value::String("token".into()));
        resource.insert("id".into(), Value::String(id.into()));
        resource.insert("name".into(), Value::String(id.into()));
        if let Some(fields) = token.as_object() {
            resource.extend(fields.clone());
        } else {
            resource.insert("value".into(), token);
        }
        return Some(Value::Object(resource));
    }
    None
}

fn patch_indexed_resource(indexed: &VaultResource, patch: &Value) -> Result<String, AppError> {
    let mut value = indexed.value.clone();
    merge_json(&mut value, patch);
    validate_mutated_resource(&value, &indexed.identity)?;
    serde_json::to_string_pretty(&value).map_err(|err| AppError::Infrastructure {
        code: "VAULT_SERIALIZE_ERROR",
        message: format!("failed to serialize intended resource: {err}"),
    })
}

fn describe_batch_intent(edits: &[(VaultResource, Value, String)]) -> Result<String, AppError> {
    let changes = edits
        .iter()
        .map(|(resource, patch, _)| {
            serde_json::json!({
                "identity": resource.identity,
                "patch": patch,
            })
        })
        .collect::<Vec<_>>();
    serde_json::to_string_pretty(&serde_json::json!({
        "format": "graphite.batch-edit",
        "version": 1,
        "changes": changes,
    }))
    .map_err(|err| AppError::Infrastructure {
        code: "VAULT_SERIALIZE_ERROR",
        message: format!("failed to serialize batch intent: {err}"),
    })
}

fn is_markdown_doc_relative_path(relative_path: &str) -> bool {
    let lower = relative_path.to_ascii_lowercase();
    lower.ends_with(".md")
        && (lower.starts_with("docs/")
            || lower.starts_with("skills/")
            || lower.starts_with("resources/documentation/"))
}

fn parse_markdown_doc_value(relative_path: &str, raw: &str) -> Value {
    let stem = Path::new(relative_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("doc");
    let slug: String = stem
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    let id = if slug.is_empty() {
        "doc".to_string()
    } else {
        slug
    };
    let heading = raw.lines().find_map(|line| {
        let trimmed = line.trim();
        trimmed
            .strip_prefix("# ")
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .map(str::to_string)
    });
    let name = heading.unwrap_or_else(|| {
        stem.split(['-', '_'])
            .filter(|part| !part.is_empty())
            .map(|part| {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    });
    let name = if name.trim().is_empty() {
        id.clone()
    } else {
        name
    };
    let mut map = serde_json::Map::new();
    map.insert("kind".into(), Value::String("documentation".into()));
    map.insert("id".into(), Value::String(id));
    map.insert("name".into(), Value::String(name));
    if relative_path.to_ascii_lowercase().starts_with("skills/") {
        map.insert("category".into(), Value::String("skill".into()));
    }
    map.insert("content".into(), Value::String(raw.to_string()));
    Value::Object(map)
}

fn serialize_markdown_doc(value: &Value) -> String {
    if let Some(content) = value
        .get("content")
        .or_else(|| value.get("markdown"))
        .and_then(Value::as_str)
        && !content.trim().is_empty()
    {
        return content.to_string();
    }
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| value.get("id").and_then(Value::as_str))
        .unwrap_or("Document");
    format!("# {name}\n\n")
}

fn replace_markdown_h1(raw: &str, new_title: &str) -> String {
    let mut replaced = false;
    let mut out = String::with_capacity(raw.len() + new_title.len() + 8);
    for line in raw.split_inclusive('\n') {
        let trimmed = line.trim();
        if !replaced && trimmed.starts_with("# ") {
            out.push_str("# ");
            out.push_str(new_title.trim());
            if line.ends_with("\r\n") {
                out.push_str("\r\n");
            } else if line.ends_with('\n') {
                out.push('\n');
            }
            replaced = true;
        } else {
            out.push_str(line);
        }
    }
    if replaced {
        out
    } else if raw.trim().is_empty() {
        format!("# {}\n\n", new_title.trim())
    } else {
        format!("# {}\n\n{}", new_title.trim(), raw)
    }
}

fn patch_source_value(
    indexed: &VaultResource,
    raw: &str,
    patch: &Value,
) -> Result<String, AppError> {
    if indexed.relative_path.to_ascii_lowercase().ends_with(".md") {
        let mut source = parse_markdown_doc_value(&indexed.relative_path, raw);
        merge_json(&mut source, patch);
        validate_mutated_resource(&source, &indexed.identity)?;
        if let Some(content) = patch
            .get("content")
            .or_else(|| patch.get("markdown"))
            .and_then(Value::as_str)
        {
            return Ok(content.to_string());
        }
        if let Some(new_name) = patch.get("name").and_then(Value::as_str) {
            return Ok(replace_markdown_h1(raw, new_name));
        }
        return Ok(raw.to_string());
    }
    let mut source: Value = serde_json::from_str(raw).map_err(|err| AppError::Application {
        code: "RESOURCE_JSON_INVALID",
        message: format!("resource source is invalid JSON: {err}"),
    })?;
    let mut virtual_token = false;
    let target = if let Some((_, suffix)) = indexed.relative_path.split_once('#') {
        if let Some(token_id) = suffix
            .strip_prefix("tokens[")
            .and_then(|value| value.strip_suffix(']'))
        {
            virtual_token = true;
            source
                .get_mut("tokens")
                .and_then(Value::as_object_mut)
                .and_then(|tokens| tokens.get_mut(token_id))
                .ok_or_else(|| AppError::Application {
                    code: "RESOURCE_LOCATION_STALE",
                    message: "token moved; refresh the vault before editing".into(),
                })?
        } else {
            let Some(open) = suffix.rfind('[') else {
                return Err(AppError::Application {
                    code: "RESOURCE_LOCATION_INVALID",
                    message: "collection resource location is invalid".into(),
                });
            };
            let index = suffix[open + 1..]
                .strip_suffix(']')
                .and_then(|value| value.parse::<usize>().ok())
                .ok_or_else(|| AppError::Application {
                    code: "RESOURCE_LOCATION_INVALID",
                    message: "collection resource index is invalid".into(),
                })?;
            source
                .get_mut("resources")
                .and_then(Value::as_array_mut)
                .and_then(|items| items.get_mut(index))
                .ok_or_else(|| AppError::Application {
                    code: "RESOURCE_LOCATION_STALE",
                    message: "collection member moved; refresh the vault before editing".into(),
                })?
        }
    } else {
        &mut source
    };
    merge_json(target, patch);
    if virtual_token {
        if !target.is_object() {
            return Err(AppError::validation("token data must remain an object"));
        }
    } else {
        validate_mutated_resource(target, &indexed.identity)?;
    }
    serde_json::to_string_pretty(&source).map_err(|err| AppError::Infrastructure {
        code: "VAULT_SERIALIZE_ERROR",
        message: format!("failed to serialize resource edit: {err}"),
    })
}

fn merge_json(target: &mut Value, patch: &Value) {
    if let (Some(target), Some(patch)) = (target.as_object_mut(), patch.as_object()) {
        for (key, value) in patch {
            if let Some(existing) = target.get_mut(key) {
                if existing.is_object() && value.is_object() {
                    merge_json(existing, value);
                } else {
                    *existing = value.clone();
                }
            } else {
                target.insert(key.clone(), value.clone());
            }
        }
    }
}

fn validate_mutated_resource(value: &Value, identity: &str) -> Result<(), AppError> {
    let kind = value
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let id = value.get("id").and_then(Value::as_str).unwrap_or_default();
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if format!("{kind}:{id}") != identity {
        return Err(AppError::Application {
            code: "RESOURCE_IDENTITY_IMMUTABLE",
            message: "A resource edit cannot change its kind or stable ID.".into(),
        });
    }
    if name.trim().is_empty() || name.len() > 120 || name.chars().any(char::is_control) {
        return Err(AppError::validation(
            "resource name must be 1..=120 non-control characters",
        ));
    }
    Ok(())
}

fn read_optional_board_bytes(root: &Path) -> Result<Option<Vec<u8>>, AppError> {
    let path = root.join(BOARD_FILE);
    match fs::symlink_metadata(&path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(AppError::Infrastructure {
            code: "VAULT_READ_ERROR",
            message: format!("failed to inspect board: {err}"),
        }),
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            Err(AppError::validation("board.json must be a regular file"))
        }
        Ok(metadata) if metadata.len() > MAX_RESOURCE_FILE_BYTES => {
            Err(AppError::validation("board.json exceeds 8 MiB"))
        }
        Ok(_) => fs::read(&path)
            .map(Some)
            .map_err(|err| AppError::Infrastructure {
                code: "VAULT_READ_ERROR",
                message: format!("failed to read board: {err}"),
            }),
    }
}

fn read_board_file(root: &Path) -> Result<VaultBoardRead, AppError> {
    if let Some(bytes) = read_optional_board_bytes(root)? {
        let board: VaultBoard =
            serde_json::from_slice(&bytes).map_err(|err| AppError::Application {
                code: "BOARD_INVALID",
                message: format!("board.json is invalid: {err}"),
            })?;
        validate_board(&board).map_err(|err| AppError::Application {
            code: "BOARD_INVALID",
            message: format!("board.json is invalid: {err}"),
        })?;
        return Ok(VaultBoardRead {
            board,
            fingerprint: Some(stable_fingerprint(&bytes)),
            from_legacy: false,
        });
    }
    let legacy: VaultCanvasLayout = read_state_file(
        root,
        ".graphite/layouts/default.json",
        VaultCanvasLayout::default(),
    )?;
    let mut positions: BTreeMap<String, VaultBoardPosition> = legacy
        .positions
        .into_iter()
        .map(|(identity, position)| {
            (
                identity,
                VaultBoardPosition {
                    x: position.x,
                    y: position.y,
                    parent_frame_id: None,
                    extra: BTreeMap::new(),
                },
            )
        })
        .collect();
    let mut frames = Vec::new();
    for group in legacy.visual_groups {
        let members: Vec<_> = group
            .members
            .iter()
            .filter_map(|identity| {
                positions
                    .get(identity)
                    .map(|position| (identity, position.x, position.y))
            })
            .collect();
        if members.is_empty() {
            continue;
        }
        let left = members
            .iter()
            .map(|(_, x, _)| *x)
            .fold(f64::INFINITY, f64::min)
            - 24.0;
        let top = members
            .iter()
            .map(|(_, _, y)| *y)
            .fold(f64::INFINITY, f64::min)
            - 36.0;
        let right = members
            .iter()
            .map(|(_, x, _)| *x + 288.0)
            .fold(f64::NEG_INFINITY, f64::max)
            + 24.0;
        let bottom = members
            .iter()
            .map(|(_, _, y)| *y + 80.0)
            .fold(f64::NEG_INFINITY, f64::max)
            + 24.0;
        for (identity, _, _) in members {
            if let Some(position) = positions.get_mut(identity)
                && position.parent_frame_id.is_none()
            {
                position.parent_frame_id = Some(group.id.clone());
            }
        }
        frames.push(VaultBoardFrame {
            id: group.id,
            name: group.name,
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
            parent_frame_id: None,
            extra: BTreeMap::new(),
        });
    }
    let board = VaultBoard {
        version: 1,
        positions,
        frames,
        extra: BTreeMap::new(),
    };
    validate_board(&board)?;
    Ok(VaultBoardRead {
        board,
        fingerprint: None,
        from_legacy: true,
    })
}

fn validate_board(board: &VaultBoard) -> Result<(), AppError> {
    if board.version != 1 || board.positions.len() > 10_000 || board.frames.len() > 1_000 {
        return Err(AppError::validation(
            "board version or item count is invalid",
        ));
    }
    let valid_coordinate = |value: f64| value.is_finite() && value.abs() <= 100_000.0;
    let mut frames = BTreeMap::new();
    for frame in &board.frames {
        if frame.id.trim().is_empty()
            || frame.id.len() > 100
            || frame.id.chars().any(char::is_control)
            || frame.name.trim().is_empty()
            || frame.name.len() > 120
            || frame.name.chars().any(char::is_control)
            || !valid_coordinate(frame.x)
            || !valid_coordinate(frame.y)
            || !valid_coordinate(frame.width)
            || !valid_coordinate(frame.height)
            || frame.width <= 0.0
            || frame.height <= 0.0
            || frames.insert(frame.id.as_str(), frame).is_some()
        {
            return Err(AppError::validation("board frame is invalid"));
        }
    }
    for (identity, position) in &board.positions {
        if !is_resource_identity(identity)
            || !valid_coordinate(position.x)
            || !valid_coordinate(position.y)
            || position
                .parent_frame_id
                .as_deref()
                .is_some_and(|id| !frames.contains_key(id))
        {
            return Err(AppError::validation(
                "board position or parent frame is invalid",
            ));
        }
    }
    for frame in &board.frames {
        let mut seen = BTreeSet::new();
        let mut current = Some(frame.id.as_str());
        while let Some(id) = current {
            if !seen.insert(id) {
                return Err(AppError::validation("board frame nesting contains a cycle"));
            }
            let item = frames
                .get(id)
                .ok_or_else(|| AppError::validation("board frame parent does not exist"))?;
            current = item.parent_frame_id.as_deref();
        }
    }
    Ok(())
}

fn write_board_checked(path: &Path, bytes: &[u8], create: bool) -> Result<(), AppError> {
    if create {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|err| AppError::Infrastructure {
                code: "VAULT_CREATE_ERROR",
                message: format!("failed to create board: {err}"),
            })?;
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|err| AppError::Infrastructure {
                code: "VAULT_CREATE_ERROR",
                message: format!("failed to write board: {err}"),
            })
    } else {
        crate::storage::atomic::write_atomic(path, bytes)
    }
}

fn normalize_page_fields(value: &mut Value) {
    if let Some(object) = value.as_object_mut() {
        for key in ["name", "route"] {
            if let Some(Value::String(field)) = object.get_mut(key) {
                *field = field.trim().to_owned();
            }
        }
    }
}

fn page_presentation(value: &Value) -> &str {
    value
        .get("presentation")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("page")
}

fn is_route_free_presentation(presentation: &str) -> bool {
    matches!(presentation, "overlay" | "loading")
}

fn allows_wildcard_route(presentation: &str) -> bool {
    matches!(presentation, "not-found" | "redirect")
}

fn is_system_page_presentation(presentation: &str) -> bool {
    matches!(
        presentation,
        "not-found" | "error" | "loading" | "unauthorized" | "maintenance" | "redirect"
    )
}

fn canonical_route_key(route: &str) -> &str {
    let trimmed = route.trim();
    if trimmed == "*" { "/*" } else { trimmed }
}

fn validate_page_route(
    value: &Value,
    previous: Option<&Value>,
    resources: &BTreeMap<String, VaultResource>,
    identity: &str,
) -> Result<(), AppError> {
    let presentation = page_presentation(value);
    let route = match value.get("route") {
        None | Some(Value::Null) => "",
        Some(Value::String(route)) => route.trim(),
        Some(_) => return Err(AppError::validation("page route must be a string")),
    };
    if is_route_free_presentation(presentation) && !route.is_empty() {
        let label = if presentation == "loading" {
            "a loading page"
        } else {
            "an overlay"
        };
        return Err(AppError::validation(format!("{label} cannot have a route")));
    }
    if route.is_empty() {
        return Ok(());
    }
    let old_route = previous
        .and_then(|item| item.get("route"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    let old_presentation = previous.map(page_presentation).unwrap_or(presentation);
    if route == old_route && presentation == old_presentation {
        return Ok(());
    }
    let has_wildcard = route.contains('*');
    if has_wildcard {
        if !allows_wildcard_route(presentation) {
            return Err(AppError::validation(
                "wildcard routes (* or /*) are only allowed on 404 (not-found) or redirect pages",
            ));
        }
        let valid_wildcard = route == "*"
            || route == "/*"
            || (route.starts_with('/')
                && route.ends_with("/*")
                && !route[..route.len() - 2].contains('*'));
        if !valid_wildcard
            || route.len() > 180
            || route.chars().any(char::is_whitespace)
            || route.chars().any(char::is_control)
        {
            return Err(AppError::validation(
                "wildcard route must be *, /*, or /prefix/* with no whitespace or control characters",
            ));
        }
    } else if !route.starts_with('/')
        || route.len() > 180
        || route.chars().any(char::is_whitespace)
        || route.chars().any(char::is_control)
    {
        return Err(AppError::validation(
            "page route must start with / and contain no whitespace or control characters",
        ));
    }
    let route_key = canonical_route_key(route);
    if resources.values().any(|resource| {
        resource.kind == "page"
            && resource.identity != identity
            && resource
                .value
                .get("route")
                .and_then(Value::as_str)
                .is_some_and(|other| canonical_route_key(other) == route_key)
    }) {
        return Err(AppError::Application {
            code: "DUPLICATE_ROUTE",
            message: format!("Route '{route}' is already assigned to another page."),
        });
    }
    Ok(())
}

fn persist_conflict(
    root: &Path,
    sequence: &AtomicU64,
    files: ConflictFiles<'_>,
) -> Result<VaultConflict, AppError> {
    ensure_vault_directory(root, ".graphite/recovery/conflicts")?;
    let id = format!(
        "conflict-{}-{}",
        std::process::id(),
        sequence.fetch_add(1, Ordering::Relaxed)
    );
    let recovery_relative = format!(".graphite/recovery/conflicts/{id}");
    let recovery = root.join(&recovery_relative);
    ensure_vault_directory(root, &recovery_relative)?;
    let record = serde_json::json!({
        "format": "graphite.conflict",
        "version": 1,
        "id": id,
        "identity": files.identity,
        "relativePath": files.relative_path,
        "resourceLocation": files.resource_location,
        "expectedFingerprint": files.expected_fingerprint,
        "observedFingerprint": files.observed_fingerprint,
    });
    let record_bytes =
        serde_json::to_vec_pretty(&record).map_err(|err| AppError::Infrastructure {
            code: "VAULT_RECOVERY_ERROR",
            message: format!("failed to serialize conflict record: {err}"),
        })?;
    crate::storage::atomic::write_atomic(&recovery.join("conflict.json"), &record_bytes)?;
    crate::storage::atomic::write_atomic(&recovery.join("external.json"), files.external)?;
    crate::storage::atomic::write_atomic(
        &recovery.join("intended.json"),
        files.intended.as_bytes(),
    )?;
    if let Some(base_resource) = files.base_resource {
        let base_bytes =
            serde_json::to_vec_pretty(base_resource).map_err(|err| AppError::Infrastructure {
                code: "VAULT_RECOVERY_ERROR",
                message: format!("failed to serialize conflict base resource: {err}"),
            })?;
        crate::storage::atomic::write_atomic(&recovery.join("base-resource.json"), &base_bytes)?;
    }
    Ok(VaultConflict {
        id,
        identity: files.identity.into(),
        relative_path: files.relative_path.into(),
        expected_fingerprint: files.expected_fingerprint.into(),
        observed_fingerprint: files.observed_fingerprint.into(),
        recovery_directory: recovery_relative,
    })
}

fn ensure_vault_directory(root: &Path, relative: &str) -> Result<PathBuf, AppError> {
    if !is_safe_relative_path(relative) {
        return Err(AppError::Application {
            code: "INVALID_RESOURCE_PATH",
            message: "state directory path is invalid".into(),
        });
    }
    let mut current = root.to_path_buf();
    for segment in relative.split('/') {
        current.push(segment);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(AppError::Application {
                    code: "PATH_TRAVERSAL_BLOCKED",
                    message: "vault state directories cannot traverse symlinks".into(),
                });
            }
            Ok(metadata) if !metadata.is_dir() => {
                return Err(AppError::Application {
                    code: "VAULT_STATE_PATH_INVALID",
                    message: "vault state path collides with a file".into(),
                });
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&current).map_err(|create_err| AppError::Infrastructure {
                    code: "VAULT_RECOVERY_ERROR",
                    message: format!("failed to create vault state directory: {create_err}"),
                })?;
            }
            Err(err) => {
                return Err(AppError::Infrastructure {
                    code: "VAULT_RECOVERY_ERROR",
                    message: format!("failed to inspect vault state path: {err}"),
                });
            }
        }
        let canonical = current
            .canonicalize()
            .map_err(|err| AppError::Infrastructure {
                code: "VAULT_RECOVERY_ERROR",
                message: format!("failed to resolve vault state path: {err}"),
            })?;
        if !canonical.starts_with(root) {
            return Err(AppError::Application {
                code: "PATH_TRAVERSAL_BLOCKED",
                message: "vault state path escapes the selected vault".into(),
            });
        }
    }
    Ok(current)
}

fn read_state_file<T: serde::de::DeserializeOwned>(
    root: &Path,
    relative: &str,
    default: T,
) -> Result<T, AppError> {
    let target = root.join(relative);
    validate_no_symlink_components(root, &target)?;
    match fs::read(&target) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|err| AppError::Application {
            code: "VAULT_STATE_INVALID",
            message: format!("Graphite layout/session state is invalid: {err}"),
        }),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(default),
        Err(err) => Err(AppError::Infrastructure {
            code: "VAULT_STATE_READ_ERROR",
            message: format!("failed to read Graphite vault state: {err}"),
        }),
    }
}

fn write_state_file<T: Serialize>(root: &Path, relative: &str, value: &T) -> Result<(), AppError> {
    let parent = Path::new(relative)
        .parent()
        .unwrap_or_else(|| Path::new(".graphite"));
    let parent = parent.to_string_lossy().replace('\\', "/");
    ensure_vault_directory(root, &parent)?;
    let target = root.join(relative);
    validate_no_symlink_components(root, &target)?;
    let bytes = serde_json::to_vec_pretty(value).map_err(|err| AppError::Infrastructure {
        code: "VAULT_STATE_SERIALIZE_ERROR",
        message: format!("failed to serialize Graphite vault state: {err}"),
    })?;
    crate::storage::atomic::write_atomic(&target, &bytes)
}

fn read_conflict_record(root: &Path, id: &str) -> Result<(PathBuf, Value), AppError> {
    if id.len() > 80
        || !id.starts_with("conflict-")
        || !id.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
    {
        return Err(AppError::validation("conflict ID is invalid"));
    }
    let relative = format!(".graphite/recovery/conflicts/{id}");
    let directory = root.join(&relative);
    validate_no_symlink_components(root, &directory)?;
    let canonical = directory
        .canonicalize()
        .map_err(|err| AppError::Application {
            code: "CONFLICT_NOT_FOUND",
            message: format!("conflict recovery data is unavailable: {err}"),
        })?;
    if !canonical.starts_with(root) {
        return Err(AppError::Application {
            code: "PATH_TRAVERSAL_BLOCKED",
            message: "conflict recovery path escapes the selected vault".into(),
        });
    }
    let record_path = canonical.join("conflict.json");
    validate_no_symlink_components(root, &record_path)?;
    let raw = fs::read_to_string(&record_path).map_err(|err| AppError::Application {
        code: "CONFLICT_NOT_FOUND",
        message: format!("conflict record is unavailable: {err}"),
    })?;
    let record: Value = serde_json::from_str(&raw).map_err(|err| AppError::Application {
        code: "CONFLICT_RECORD_INVALID",
        message: format!("conflict record is invalid: {err}"),
    })?;
    if record.get("format").and_then(Value::as_str) != Some("graphite.conflict")
        || record.get("id").and_then(Value::as_str) != Some(id)
    {
        return Err(AppError::Application {
            code: "CONFLICT_RECORD_INVALID",
            message: "conflict record identity does not match".into(),
        });
    }
    let identity = record
        .get("identity")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let source = record
        .get("relativePath")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let expected = record
        .get("expectedFingerprint")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let observed = record
        .get("observedFingerprint")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !is_resource_identity(identity)
        || !is_safe_relative_path(source)
        || !(expected.len() == 32 || (identity == "board:layout" && expected == "<absent>"))
        || !(observed.len() == 32 || (identity == "board:layout" && observed == "<absent>"))
    {
        return Err(AppError::Application {
            code: "CONFLICT_RECORD_INVALID",
            message: "conflict record fields are invalid".into(),
        });
    }
    Ok((canonical, record))
}

fn load_pending_conflicts(
    root: &Path,
) -> Result<(Vec<VaultConflict>, Vec<VaultDiagnostic>), AppError> {
    let conflict_root = root.join(".graphite/recovery/conflicts");
    let metadata = match fs::symlink_metadata(root.join(".graphite")) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(AppError::Application {
                code: "PATH_TRAVERSAL_BLOCKED",
                message: ".graphite cannot be a symlink".into(),
            });
        }
        Ok(_) => match fs::symlink_metadata(&conflict_root) {
            Ok(metadata) => Some(metadata),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => {
                return Err(AppError::Infrastructure {
                    code: "VAULT_RECOVERY_ERROR",
                    message: format!("failed to inspect conflict recovery directory: {err}"),
                });
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => {
            return Err(AppError::Infrastructure {
                code: "VAULT_RECOVERY_ERROR",
                message: format!("failed to inspect .graphite state: {err}"),
            });
        }
    };
    let Some(metadata) = metadata else {
        return Ok((Vec::new(), Vec::new()));
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(AppError::Application {
            code: "PATH_TRAVERSAL_BLOCKED",
            message: "conflict recovery directory must be a real directory".into(),
        });
    }
    validate_no_symlink_components(root, &conflict_root)?;
    let mut conflicts = Vec::new();
    let mut diagnostics = Vec::new();
    let entries = fs::read_dir(&conflict_root).map_err(|err| AppError::Infrastructure {
        code: "VAULT_RECOVERY_ERROR",
        message: format!("failed to list conflict recovery entries: {err}"),
    })?;
    for entry in entries {
        let entry = entry.map_err(|err| AppError::Infrastructure {
            code: "VAULT_RECOVERY_ERROR",
            message: format!("failed to inspect conflict recovery entry: {err}"),
        })?;
        let entry_type = entry.file_type().map_err(|err| AppError::Infrastructure {
            code: "VAULT_RECOVERY_ERROR",
            message: format!("failed to inspect conflict entry type: {err}"),
        })?;
        if !entry_type.is_dir() || entry_type.is_symlink() {
            continue;
        }
        let id = entry.file_name().to_string_lossy().into_owned();
        let (directory, record) = match read_conflict_record(root, &id) {
            Ok(record) => record,
            Err(err) => {
                diagnostics.push(diagnostic(
                    "CONFLICT_RECOVERY_INVALID",
                    err.message().to_string(),
                    format!(".graphite/recovery/conflicts/{id}"),
                    None,
                ));
                continue;
            }
        };
        let resolution_path = directory.join("resolution.json");
        match fs::symlink_metadata(&resolution_path) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                diagnostics.push(diagnostic(
                    "CONFLICT_RECOVERY_INVALID",
                    "resolution marker cannot be a symlink".into(),
                    format!(".graphite/recovery/conflicts/{id}/resolution.json"),
                    None,
                ));
                continue;
            }
            Ok(_) => continue,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                diagnostics.push(diagnostic(
                    "CONFLICT_RECOVERY_INVALID",
                    format!("failed to inspect resolution marker: {err}"),
                    format!(".graphite/recovery/conflicts/{id}/resolution.json"),
                    None,
                ));
                continue;
            }
        }
        let string = |key: &str| {
            record
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        conflicts.push(VaultConflict {
            id,
            identity: string("identity"),
            relative_path: string("relativePath"),
            expected_fingerprint: string("expectedFingerprint"),
            observed_fingerprint: string("observedFingerprint"),
            recovery_directory: format!(
                ".graphite/recovery/conflicts/{}",
                entry.file_name().to_string_lossy()
            ),
        });
    }
    conflicts.sort_by(|a, b| a.id.cmp(&b.id));
    Ok((conflicts, diagnostics))
}

fn read_staged_operation(
    root: &Path,
    operation_id: &str,
) -> Result<(PathBuf, Value, Vec<StagedFileData>), AppError> {
    if operation_id.is_empty()
        || operation_id.len() > 100
        || !operation_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
    {
        return Err(AppError::validation("staged operation id is invalid"));
    }
    let relative = format!(".graphite/recovery/staged/{operation_id}");
    let directory = root.join(&relative);
    validate_no_symlink_components(root, &directory)?;
    let operation_path = directory.join("operation.json");
    validate_no_symlink_components(root, &operation_path)?;
    let bytes = fs::read(&operation_path).map_err(|err| AppError::Application {
        code: "STAGED_OPERATION_NOT_FOUND",
        message: format!("staged operation is unavailable: {err}"),
    })?;
    let record: Value = serde_json::from_slice(&bytes).map_err(|err| AppError::Application {
        code: "STAGED_OPERATION_RECORD_INVALID",
        message: format!("staged operation record is invalid JSON: {err}"),
    })?;
    if record.get("version").and_then(Value::as_u64) != Some(1)
        || record.get("id").and_then(Value::as_str) != Some(operation_id)
    {
        return Err(AppError::Application {
            code: "STAGED_OPERATION_RECORD_INVALID",
            message: "staged operation version or identity is invalid".into(),
        });
    }
    let raw_files = record
        .get("files")
        .and_then(Value::as_array)
        .filter(|files| !files.is_empty() && files.len() <= 32)
        .ok_or_else(|| AppError::Application {
            code: "STAGED_OPERATION_RECORD_INVALID",
            message: "staged operation file list is invalid".into(),
        })?;
    let mut files = Vec::with_capacity(raw_files.len());
    for (index, file) in raw_files.iter().enumerate() {
        let relative_path = file
            .get("path")
            .and_then(Value::as_str)
            .filter(|path| is_safe_relative_path(path) && is_spec_path(path))
            .ok_or_else(|| AppError::Application {
                code: "STAGED_OPERATION_RECORD_INVALID",
                message: "staged operation contains an unsafe project path".into(),
            })?
            .to_string();
        let primary_identity = file
            .get("primaryIdentity")
            .and_then(Value::as_str)
            .filter(|identity| is_resource_identity(identity))
            .ok_or_else(|| AppError::Application {
                code: "STAGED_OPERATION_RECORD_INVALID",
                message: "staged operation contains an invalid resource identity".into(),
            })?
            .to_string();
        let identities = file
            .get("identities")
            .and_then(Value::as_array)
            .ok_or_else(|| AppError::Application {
                code: "STAGED_OPERATION_RECORD_INVALID",
                message: "staged operation resource identities are invalid".into(),
            })?
            .iter()
            .map(|identity| {
                identity
                    .as_str()
                    .filter(|identity| is_resource_identity(identity))
                    .map(str::to_owned)
                    .ok_or_else(|| AppError::Application {
                        code: "STAGED_OPERATION_RECORD_INVALID",
                        message: "staged operation contains an invalid resource identity".into(),
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        if !identities.contains(&primary_identity) {
            return Err(AppError::Application {
                code: "STAGED_OPERATION_RECORD_INVALID",
                message: "staged operation primary identity is missing from its identity list"
                    .into(),
            });
        }
        let before_path = directory.join(format!("files/{index:03}.before"));
        let after_path = directory.join(format!("files/{index:03}.after"));
        let after = read_staged_backup(root, &after_path)?;
        let before_fingerprint = file
            .get("beforeFingerprint")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let after_fingerprint = file
            .get("afterFingerprint")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let before_absent = before_fingerprint == "absent";
        let before = if before_absent {
            Vec::new()
        } else {
            read_staged_backup(root, &before_path)?
        };
        if (!before_absent && stable_fingerprint(&before) != before_fingerprint)
            || stable_fingerprint(&after) != after_fingerprint
        {
            return Err(AppError::Application {
                code: "STAGED_OPERATION_BACKUP_INVALID",
                message: "a staged before/after file does not match its journal fingerprint".into(),
            });
        }
        files.push(StagedFileData {
            relative_path,
            primary_identity,
            before,
            before_absent,
            after,
            applied: file.get("applied").and_then(Value::as_bool) == Some(true),
        });
    }
    Ok((directory, record, files))
}

fn staged_operation_dto(operation_id: &str, record: &Value) -> VaultStagedOperation {
    VaultStagedOperation {
        id: operation_id.into(),
        status: record
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .into(),
        applied_paths: record
            .get("appliedPaths")
            .and_then(Value::as_array)
            .map(|paths| {
                paths
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
        failed_path: record
            .get("failedPath")
            .and_then(Value::as_str)
            .map(str::to_owned),
        failure: record
            .get("failure")
            .and_then(Value::as_str)
            .map(str::to_owned),
        recovery_directory: format!(".graphite/recovery/staged/{operation_id}"),
    }
}

fn read_staged_backup(root: &Path, path: &Path) -> Result<Vec<u8>, AppError> {
    validate_no_symlink_components(root, path)?;
    let metadata = fs::symlink_metadata(path).map_err(|err| AppError::Application {
        code: "STAGED_OPERATION_BACKUP_MISSING",
        message: format!("staged recovery copy is unavailable: {err}"),
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(AppError::Application {
            code: "PATH_TRAVERSAL_BLOCKED",
            message: "staged recovery copy must be a regular file".into(),
        });
    }
    if metadata.len() > MAX_RESOURCE_FILE_BYTES {
        return Err(AppError::Application {
            code: "STAGED_OPERATION_BACKUP_TOO_LARGE",
            message: "staged JSON recovery copy exceeds 8 MiB".into(),
        });
    }
    let canonical = path
        .canonicalize()
        .map_err(|err| AppError::Infrastructure {
            code: "VAULT_RECOVERY_ERROR",
            message: format!("failed to resolve staged recovery copy: {err}"),
        })?;
    if !canonical.starts_with(root) {
        return Err(AppError::Application {
            code: "PATH_TRAVERSAL_BLOCKED",
            message: "staged recovery copy escapes the vault".into(),
        });
    }
    fs::read(canonical).map_err(|err| AppError::Infrastructure {
        code: "VAULT_RECOVERY_ERROR",
        message: format!("failed to read staged recovery copy: {err}"),
    })
}

fn read_optional_spec_file(root: &Path, path: &Path) -> Result<Option<Vec<u8>>, AppError> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| AppError::Application {
            code: "PATH_TRAVERSAL_BLOCKED",
            message: "staged resource path escapes the vault".into(),
        })?
        .to_string_lossy()
        .replace('\\', "/");
    if !is_safe_relative_path(&relative) || !is_spec_path(&relative) {
        return Err(AppError::Application {
            code: "PATH_TRAVERSAL_BLOCKED",
            message: "staged resource path is not a safe specification path".into(),
        });
    }
    validate_no_symlink_components(root, path)?;
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(AppError::Infrastructure {
                code: "VAULT_READ_ERROR",
                message: format!("failed to inspect staged resource path: {err}"),
            });
        }
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(AppError::Application {
            code: "PATH_TRAVERSAL_BLOCKED",
            message: "staged resource path must be a regular file".into(),
        });
    }
    if metadata.len() > MAX_RESOURCE_FILE_BYTES {
        return Err(AppError::Application {
            code: "RESOURCE_TOO_LARGE",
            message: "resource source exceeds 8 MiB".into(),
        });
    }
    let canonical = path
        .canonicalize()
        .map_err(|err| AppError::Infrastructure {
            code: "VAULT_READ_ERROR",
            message: format!("failed to resolve staged resource path: {err}"),
        })?;
    if !canonical.starts_with(root) {
        return Err(AppError::Application {
            code: "PATH_TRAVERSAL_BLOCKED",
            message: "staged resource path escapes the vault".into(),
        });
    }
    fs::read(canonical)
        .map(Some)
        .map_err(|err| AppError::Infrastructure {
            code: "VAULT_READ_ERROR",
            message: format!("failed to read staged resource path: {err}"),
        })
}

fn set_staged_file_resolution(
    record: &mut Value,
    index: usize,
    resolution: &str,
    applied: bool,
) -> Result<(), AppError> {
    let file = record
        .get_mut("files")
        .and_then(Value::as_array_mut)
        .and_then(|files| files.get_mut(index))
        .ok_or_else(|| AppError::Application {
            code: "STAGED_OPERATION_RECORD_INVALID",
            message: "staged operation file index is unavailable".into(),
        })?;
    file["applied"] = Value::Bool(applied && resolution == "finish");
    file["restored"] = Value::Bool(applied && resolution == "restore");
    Ok(())
}

fn update_staged_applied_paths(
    record: &mut Value,
    files: &[StagedFileData],
    index: usize,
    resolution: &str,
) {
    let Some(raw_files) = record.get("files").and_then(Value::as_array) else {
        return;
    };
    let applied = raw_files
        .iter()
        .enumerate()
        .filter(|(i, file)| {
            if *i == index {
                resolution == "finish"
            } else {
                file.get("applied").and_then(Value::as_bool) == Some(true)
            }
        })
        .filter_map(|(i, _)| files.get(i).map(|file| file.relative_path.clone()))
        .collect::<Vec<_>>();
    let restored = raw_files
        .iter()
        .enumerate()
        .filter(|(i, file)| {
            if *i == index {
                resolution == "restore"
            } else {
                file.get("restored").and_then(Value::as_bool) == Some(true)
            }
        })
        .filter_map(|(i, _)| files.get(i).map(|file| file.relative_path.clone()))
        .collect::<Vec<_>>();
    record["appliedPaths"] = serde_json::json!(applied);
    record["restoredPaths"] = serde_json::json!(restored);
}

fn persist_staged_resolution_conflict(
    vault: &mut OpenVault,
    sequence: &AtomicU64,
    operation_id: &str,
    staged: &StagedFileData,
    expected: &[u8],
    intended: &[u8],
    external: Option<&[u8]>,
) -> Result<VaultConflict, AppError> {
    let expected_fingerprint = if staged.before_absent && expected.is_empty() {
        "absent".into()
    } else {
        stable_fingerprint(expected)
    };
    let observed_fingerprint = external
        .map(stable_fingerprint)
        .unwrap_or_else(|| "absent".into());
    let intended_text = if staged.before_absent && intended.is_empty() {
        "<delete created file>".into()
    } else {
        String::from_utf8_lossy(intended).into_owned()
    };
    let conflict = persist_conflict(
        &vault.root,
        sequence,
        ConflictFiles {
            identity: &staged.primary_identity,
            relative_path: &staged.relative_path,
            resource_location: &staged.relative_path,
            expected_fingerprint: &expected_fingerprint,
            observed_fingerprint: &observed_fingerprint,
            external: external.unwrap_or_default(),
            intended: &intended_text,
            base_resource: None,
        },
    )?;
    vault.conflicts.push(conflict.clone());
    vault.diagnostics.push(conflict_diagnostic(&conflict));
    vault.diagnostics.push(VaultDiagnostic {
        code: "STAGED_OPERATION_RECOVERY".into(),
        message: format!(
            "Recovery for operation '{operation_id}' stopped because '{}' changed.",
            staged.relative_path
        ),
        relative_path: format!(".graphite/recovery/staged/{operation_id}"),
        resource_identity: None,
        recovery_id: Some(operation_id.into()),
    });
    Ok(conflict)
}

fn staged_operation_diagnostics(root: &Path) -> Result<Vec<VaultDiagnostic>, AppError> {
    let state_root = root.join(".graphite");
    match fs::symlink_metadata(&state_root) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(AppError::Application {
                code: "PATH_TRAVERSAL_BLOCKED",
                message: ".graphite cannot be a symlink".into(),
            });
        }
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => {
            return Err(AppError::Infrastructure {
                code: "VAULT_RECOVERY_ERROR",
                message: format!("failed to inspect staged recovery state: {err}"),
            });
        }
    }
    let staged_root = state_root.join("recovery/staged");
    let metadata = match fs::symlink_metadata(&staged_root) {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => {
            return Err(AppError::Infrastructure {
                code: "VAULT_RECOVERY_ERROR",
                message: format!("failed to inspect staged operation directory: {err}"),
            });
        }
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(AppError::Application {
            code: "PATH_TRAVERSAL_BLOCKED",
            message: "staged recovery path must be a real directory".into(),
        });
    }
    validate_no_symlink_components(root, &staged_root)?;
    let entries = fs::read_dir(&staged_root).map_err(|err| AppError::Infrastructure {
        code: "VAULT_RECOVERY_ERROR",
        message: format!("failed to list staged operations: {err}"),
    })?;
    let mut diagnostics = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|err| AppError::Infrastructure {
            code: "VAULT_RECOVERY_ERROR",
            message: format!("failed to inspect staged operation: {err}"),
        })?;
        let entry_type = entry.file_type().map_err(|err| AppError::Infrastructure {
            code: "VAULT_RECOVERY_ERROR",
            message: format!("failed to inspect staged operation type: {err}"),
        })?;
        if entry_type.is_symlink() || !entry_type.is_dir() {
            continue;
        }
        let relative = format!(
            ".graphite/recovery/staged/{}",
            entry.file_name().to_string_lossy()
        );
        let recovery_id = entry.file_name().to_string_lossy().into_owned();
        if !is_safe_relative_path(&relative) {
            continue;
        }
        let directory = root.join(&relative);
        validate_no_symlink_components(root, &directory)?;
        let record_path = directory.join("operation.json");
        validate_no_symlink_components(root, &record_path)?;
        let bytes = match fs::read(&record_path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => {
                return Err(AppError::Infrastructure {
                    code: "VAULT_RECOVERY_ERROR",
                    message: format!("failed to read staged operation record: {err}"),
                });
            }
        };
        let record: Value = match serde_json::from_slice(&bytes) {
            Ok(record) => record,
            Err(_) => {
                diagnostics.push(VaultDiagnostic {
                    code: "STAGED_OPERATION_RECORD_INVALID".into(),
                    message: "A staged edit journal is invalid JSON; inspect its preserved files manually.".into(),
                    relative_path: relative,
                    resource_identity: None,
                    recovery_id: Some(recovery_id),
                });
                continue;
            }
        };
        let status = record
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        if matches!(status, "prepared" | "applying" | "partial") {
            let applied_count = record
                .get("appliedPaths")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            diagnostics.push(VaultDiagnostic {
                code: "STAGED_OPERATION_RECOVERY".into(),
                message: format!(
                    "A multi-file edit journal is {status} with {applied_count} recorded applied file(s). Compare its before/after files before recovery."
                ),
                relative_path: relative,
                resource_identity: None,
                recovery_id: Some(recovery_id),
            });
        }
    }
    Ok(diagnostics)
}

fn conflict_diagnostic(conflict: &VaultConflict) -> VaultDiagnostic {
    VaultDiagnostic {
        code: "EXTERNAL_CONFLICT".into(),
        message: "An unresolved edit conflict has preserved external and intended versions.".into(),
        relative_path: conflict.relative_path.clone(),
        resource_identity: Some(conflict.identity.clone()),
        recovery_id: None,
    }
}

fn read_conflict_content(root: &Path, path: &Path) -> Result<String, AppError> {
    validate_no_symlink_components(root, path)?;
    let canonical = path
        .canonicalize()
        .map_err(|err| AppError::Infrastructure {
            code: "VAULT_RECOVERY_ERROR",
            message: format!("failed to resolve conflict content: {err}"),
        })?;
    if !canonical.starts_with(root) {
        return Err(AppError::Application {
            code: "PATH_TRAVERSAL_BLOCKED",
            message: "conflict content escapes the selected vault".into(),
        });
    }
    let bytes = fs::read(canonical).map_err(|err| AppError::Infrastructure {
        code: "VAULT_RECOVERY_ERROR",
        message: format!("failed to read conflict content: {err}"),
    })?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_optional_conflict_json(root: &Path, path: &Path) -> Result<Option<Value>, AppError> {
    match fs::symlink_metadata(path) {
        Ok(_) => {
            let content = read_conflict_content(root, path)?;
            serde_json::from_str(&content)
                .map(Some)
                .map_err(|err| AppError::Application {
                    code: "CONFLICT_RECORD_INVALID",
                    message: format!("conflict base resource is invalid JSON: {err}"),
                })
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(AppError::Infrastructure {
            code: "VAULT_RECOVERY_ERROR",
            message: format!("failed to inspect optional conflict base: {err}"),
        }),
    }
}

fn validate_no_symlink_components(root: &Path, target: &Path) -> Result<(), AppError> {
    let relative = target
        .strip_prefix(root)
        .map_err(|_| AppError::Application {
            code: "PATH_TRAVERSAL_BLOCKED",
            message: "state path escapes the selected vault".into(),
        })?;
    let mut current = root.to_path_buf();
    for component in relative.components() {
        current.push(component);
        if let Ok(metadata) = fs::symlink_metadata(&current)
            && metadata.file_type().is_symlink()
        {
            return Err(AppError::Application {
                code: "PATH_TRAVERSAL_BLOCKED",
                message: "vault recovery paths cannot traverse symlinks".into(),
            });
        }
    }
    Ok(())
}

fn mark_conflict_resolved(directory: &Path, resolution: &str) -> Result<(), AppError> {
    let bytes = serde_json::to_vec_pretty(&serde_json::json!({
        "resolution": resolution,
        "resolvedAt": crate::storage::util::utc_now_rfc3339(),
    }))
    .map_err(|err| AppError::Infrastructure {
        code: "VAULT_RECOVERY_ERROR",
        message: format!("failed to serialize conflict resolution: {err}"),
    })?;
    crate::storage::atomic::write_atomic(&directory.join("resolution.json"), &bytes)
}

fn validate_handle(vault: &OpenVault, handle: &str) -> Result<(), AppError> {
    if handle != vault.handle {
        return Err(AppError::Application {
            code: "INVALID_VAULT_HANDLE",
            message: "The open-vault handle is invalid or expired.".into(),
        });
    }
    Ok(())
}

fn validate_session_state(vault: &OpenVault, session: &VaultSessionState) -> Result<(), AppError> {
    let duplicate_tabs =
        session.open_tabs.iter().collect::<BTreeSet<_>>().len() != session.open_tabs.len();
    if session.version != 1
        || !session.zoom.is_finite()
        || !(0.1..=3.0).contains(&session.zoom)
        || !session.pan_x.is_finite()
        || !session.pan_y.is_finite()
        || session.pan_x.abs() > 100_000.0
        || session.pan_y.abs() > 100_000.0
        || session
            .selected_identity
            .as_ref()
            .is_some_and(|identity| !vault.resources.contains_key(identity))
        || session.open_tabs.len() > 16
        || duplicate_tabs
        || session
            .open_tabs
            .iter()
            .any(|identity| !vault.resources.contains_key(identity))
        || session.resource_viewports.len() > 16
        || session.expanded_rows.len() > 20_000
        || session.expanded_rows.keys().any(|key| key.len() > 512)
        || session.collapsed_frames.len() > 20_000
        || session.collapsed_frames.keys().any(|key| key.len() > 512)
        || session
            .resource_viewports
            .iter()
            .any(|(identity, viewport)| {
                !vault.resources.contains_key(identity)
                    || !session.open_tabs.contains(identity)
                    || !viewport.zoom.is_finite()
                    || !(0.1..=3.0).contains(&viewport.zoom)
                    || !viewport.pan_x.is_finite()
                    || !viewport.pan_y.is_finite()
                    || viewport.pan_x.abs() > 100_000.0
                    || viewport.pan_y.abs() > 100_000.0
            })
    {
        return Err(AppError::Application {
            code: "VAULT_SESSION_INVALID",
            message: "vault session contains invalid tabs or viewport values".into(),
        });
    }
    Ok(())
}

pub fn inspect_vault(requested_root: &Path) -> Result<VaultInventory, AppError> {
    let root = canonical_directory(requested_root)?;
    let manifest = read_vault_manifest(&root)?;
    let (resources, diagnostics) = scan_vault(&root)?;
    Ok(VaultInventory {
        manifest,
        resources: resources
            .into_values()
            .map(|resource| VaultInventoryResource {
                identity: resource.identity,
                name: resource.name,
                relative_path: resource.relative_path,
                references: resource.references,
            })
            .collect(),
        diagnostics,
    })
}

fn read_vault_manifest(root: &Path) -> Result<VaultManifest, AppError> {
    let raw =
        fs::read_to_string(root.join(MANIFEST_FILE)).map_err(|err| AppError::Application {
            code: "VAULT_MANIFEST_MISSING",
            message: format!("could not read graphite.json: {err}"),
        })?;
    let manifest = serde_json::from_str(&raw).map_err(|err| AppError::Application {
        code: "VAULT_MANIFEST_INVALID",
        message: format!("graphite.json is invalid: {err}"),
    })?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

fn validate_manifest(manifest: &VaultManifest) -> Result<(), AppError> {
    if manifest.format != MANIFEST_FORMAT || u64::from(manifest.version) != MANIFEST_VERSION {
        return Err(AppError::Application {
            code: "UNSUPPORTED_VAULT_VERSION",
            message: "Expected graphite.blueprint version 1.".into(),
        });
    }
    if manifest.id.is_empty()
        || manifest.id.len() > 80
        || !manifest
            .id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
        || manifest.name.trim().is_empty()
        || manifest.name.len() > 120
        || manifest.name.chars().any(char::is_control)
    {
        return Err(AppError::validation("vault id or name is invalid"));
    }
    Ok(())
}

fn refresh_manifest_state(vault: &mut OpenVault) {
    let read = (|| -> Result<VaultManifest, AppError> {
        let bytes = read_optional_spec_file(&vault.root, &vault.root.join(MANIFEST_FILE))?
            .ok_or_else(|| AppError::validation("vault manifest is missing"))?;
        let manifest: VaultManifest = serde_json::from_slice(&bytes)
            .map_err(|err| AppError::validation(format!("vault manifest is invalid: {err}")))?;
        validate_manifest(&manifest)?;
        Ok(manifest)
    })();
    vault
        .diagnostics
        .retain(|item| item.code != "VAULT_MANIFEST_REFRESH_INVALID");
    match read {
        Ok(manifest) => vault.manifest = manifest,
        Err(err) => vault.diagnostics.push(diagnostic(
            "VAULT_MANIFEST_REFRESH_INVALID",
            err.to_string(),
            MANIFEST_FILE.into(),
            None,
        )),
    }
}

fn canonical_directory(path: &Path) -> Result<PathBuf, AppError> {
    let root = path.canonicalize().map_err(|err| AppError::Application {
        code: "VAULT_DIRECTORY_INVALID",
        message: format!("selected directory is unavailable: {err}"),
    })?;
    if !root.is_dir() {
        return Err(AppError::validation(
            "selected vault location must be a directory",
        ));
    }
    Ok(root)
}

fn scan_vault(
    root: &Path,
) -> Result<(BTreeMap<String, VaultResource>, Vec<VaultDiagnostic>), AppError> {
    let root = root
        .canonicalize()
        .map_err(|err| AppError::Infrastructure {
            code: "VAULT_READ_ERROR",
            message: format!("failed to resolve vault root: {err}"),
        })?;
    let mut files = Vec::new();
    let mut resources = BTreeMap::new();
    let mut diagnostics = Vec::new();
    collect_json_files(&root, &root, &mut files, &mut diagnostics)?;
    for (path, relative_path) in files {
        let metadata = match fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(err) => {
                diagnostics.push(diagnostic(
                    "RESOURCE_READ_ERROR",
                    err.to_string(),
                    relative_path,
                    None,
                ));
                continue;
            }
        };
        if metadata.len() > MAX_RESOURCE_FILE_BYTES {
            diagnostics.push(diagnostic(
                "RESOURCE_TOO_LARGE",
                "JSON resource exceeds 8 MiB.".into(),
                relative_path,
                None,
            ));
            continue;
        }
        let raw = match fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(err) => {
                diagnostics.push(diagnostic(
                    "RESOURCE_READ_ERROR",
                    err.to_string(),
                    relative_path,
                    None,
                ));
                continue;
            }
        };
        let value: Value = if is_markdown_doc_relative_path(&relative_path) {
            parse_markdown_doc_value(&relative_path, &raw)
        } else {
            match serde_json::from_str(&raw) {
                Ok(value) => value,
                Err(err) => {
                    diagnostics.push(diagnostic(
                        "INVALID_JSON",
                        format!("invalid JSON: {err}"),
                        relative_path,
                        None,
                    ));
                    continue;
                }
            }
        };
        index_value(
            &value,
            &relative_path,
            &stable_fingerprint(raw.as_bytes()),
            None,
            &mut resources,
            &mut diagnostics,
        );
    }
    let identities = resources.keys().cloned().collect::<BTreeSet<_>>();
    for resource in resources.values() {
        for target in &resource.references {
            if !identities.contains(target) {
                diagnostics.push(diagnostic(
                    missing_reference_code(target),
                    format!("reference target '{target}' was not found"),
                    resource.relative_path.clone(),
                    Some(resource.identity.clone()),
                ));
            }
        }
    }
    add_semantic_diagnostics(&root, &resources, &mut diagnostics);
    Ok((resources, diagnostics))
}

fn scan_changed_files(
    root: &Path,
    changed_paths: &BTreeSet<String>,
    previous_resources: &BTreeMap<String, VaultResource>,
    previous_diagnostics: &[VaultDiagnostic],
) -> Result<(BTreeMap<String, VaultResource>, Vec<VaultDiagnostic>), AppError> {
    let duplicate_reconciliation = previous_diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == "DUPLICATE_RESOURCE_ID");
    let directory_candidates = changed_paths
        .iter()
        .filter(|path| {
            let full_path = root.join(path);
            full_path.is_dir() || !full_path.exists()
        })
        .collect::<Vec<_>>();
    let previous_source_paths = directory_candidates
        .is_empty()
        .then(BTreeSet::new)
        .unwrap_or_else(|| {
            previous_resources
                .values()
                .filter_map(|resource| resource.relative_path.split('#').next())
                .map(str::to_owned)
                .collect::<BTreeSet<_>>()
        });
    let directory_reconciliation = directory_candidates.iter().any(|path| {
        let path = path.as_str();
        let prefix = format!("{path}/");
        Path::new(path).extension().is_none()
            || previous_source_paths
                .range(prefix.clone()..)
                .next()
                .is_some_and(|resource_path| resource_path.starts_with(&prefix))
    });
    if duplicate_reconciliation || directory_reconciliation {
        #[cfg(test)]
        if std::env::var_os("GRAPHITE_VAULT_PROFILE").is_some() {
            eprintln!(
                "VAULT_PROFILE full_reconciliation duplicate={duplicate_reconciliation} directory={directory_reconciliation}"
            );
        }
        return scan_vault(root);
    }
    let changed_json = changed_paths
        .iter()
        .filter(|path| {
            path.as_str() != BOARD_FILE
                && path.as_str() != MANIFEST_FILE
                && (Path::new(path)
                    .extension()
                    .is_some_and(|extension| extension == "json")
                    || is_markdown_doc_relative_path(path))
        })
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut old_by_file = BTreeMap::<&str, Vec<(String, VaultResource)>>::new();
    let mut resources = BTreeMap::new();
    for (identity, resource) in previous_resources {
        let path = resource.relative_path.split('#').next().unwrap_or_default();
        if changed_json.contains(path) {
            old_by_file
                .entry(path)
                .or_default()
                .push((identity.clone(), resource.clone()));
        } else {
            resources.insert(identity.clone(), resource.clone());
        }
    }
    let mut diagnostics = previous_diagnostics
        .iter()
        .filter(|diagnostic| {
            !is_recomputed_diagnostic(&diagnostic.code)
                && !changed_json.contains(
                    diagnostic
                        .relative_path
                        .split('#')
                        .next()
                        .unwrap_or_default(),
                )
        })
        .cloned()
        .collect::<Vec<_>>();
    for relative in &changed_json {
        let path = root.join(relative);
        let old_from_file = old_by_file.remove(relative.as_str()).unwrap_or_default();
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => {
                diagnostics.push(diagnostic(
                    "RESOURCE_READ_ERROR",
                    err.to_string(),
                    relative.clone(),
                    None,
                ));
                continue;
            }
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            diagnostics.push(diagnostic(
                "SYMLINK_NOT_DISCOVERED",
                "symbolic links and non-files are not resource files".into(),
                relative.clone(),
                None,
            ));
            continue;
        }
        let canonical = path
            .canonicalize()
            .map_err(|err| AppError::Infrastructure {
                code: "VAULT_READ_ERROR",
                message: format!("failed to resolve changed resource path: {err}"),
            })?;
        if !canonical.starts_with(root) {
            diagnostics.push(diagnostic(
                "PATH_TRAVERSAL_BLOCKED",
                "changed resource path escapes the vault".into(),
                relative.clone(),
                None,
            ));
            continue;
        }
        if metadata.len() > MAX_RESOURCE_FILE_BYTES {
            diagnostics.push(diagnostic(
                "RESOURCE_TOO_LARGE",
                "JSON resource exceeds 8 MiB.".into(),
                relative.clone(),
                None,
            ));
            retain_stale_resources(old_from_file, &mut resources, &mut diagnostics, relative);
            continue;
        }
        let raw = match fs::read_to_string(&canonical) {
            Ok(raw) => raw,
            Err(err) => {
                diagnostics.push(diagnostic(
                    "RESOURCE_READ_ERROR",
                    err.to_string(),
                    relative.clone(),
                    None,
                ));
                retain_stale_resources(old_from_file, &mut resources, &mut diagnostics, relative);
                continue;
            }
        };
        let value: Value = if is_markdown_doc_relative_path(relative) {
            parse_markdown_doc_value(relative, &raw)
        } else {
            match serde_json::from_str(&raw) {
                Ok(value) => value,
                Err(err) => {
                    diagnostics.push(diagnostic(
                        "INVALID_JSON",
                        format!("invalid JSON: {err}"),
                        relative.clone(),
                        None,
                    ));
                    retain_stale_resources(
                        old_from_file,
                        &mut resources,
                        &mut diagnostics,
                        relative,
                    );
                    continue;
                }
            }
        };
        let mut file_resources = BTreeMap::new();
        let mut file_diagnostics = Vec::new();
        index_value(
            &value,
            relative,
            &stable_fingerprint(raw.as_bytes()),
            None,
            &mut file_resources,
            &mut file_diagnostics,
        );
        let invalid_resource_file = file_diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "INVALID_RESOURCE");
        diagnostics.extend(file_diagnostics);
        if invalid_resource_file {
            retain_stale_resources(old_from_file, &mut resources, &mut diagnostics, relative);
            continue;
        }
        for (identity, resource) in file_resources {
            match resources.entry(identity.clone()) {
                std::collections::btree_map::Entry::Occupied(_) => {
                    diagnostics.push(diagnostic(
                        "DUPLICATE_RESOURCE_ID",
                        format!("duplicate resource identity '{identity}'"),
                        relative.clone(),
                        Some(identity),
                    ));
                }
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert(resource);
                }
            }
        }
    }
    for resource in resources.values() {
        for target in &resource.references {
            if !resources.contains_key(target) {
                diagnostics.push(diagnostic(
                    missing_reference_code(target),
                    format!("reference target '{target}' was not found"),
                    resource.relative_path.clone(),
                    Some(resource.identity.clone()),
                ));
            }
        }
    }
    add_semantic_diagnostics(root, &resources, &mut diagnostics);
    Ok((resources, diagnostics))
}

fn retain_stale_resources(
    previous: Vec<(String, VaultResource)>,
    resources: &mut BTreeMap<String, VaultResource>,
    diagnostics: &mut Vec<VaultDiagnostic>,
    relative_path: &str,
) {
    for (identity, mut resource) in previous {
        resource.stale = true;
        diagnostics.push(diagnostic(
            "STALE_RESOURCE",
            "The changed file is invalid; the last valid resource is retained.".into(),
            relative_path.into(),
            Some(identity.clone()),
        ));
        resources.insert(identity, resource);
    }
}

fn missing_reference_code(target: &str) -> &'static str {
    if target.starts_with("endpoint:") {
        "MISSING_ENDPOINT"
    } else if target.starts_with("asset:") {
        "MISSING_ASSET"
    } else {
        "MISSING_REFERENCE"
    }
}

fn is_recomputed_diagnostic(code: &str) -> bool {
    matches!(
        code,
        "MISSING_REFERENCE"
            | "MISSING_ENDPOINT"
            | "MISSING_TOKEN_ALIAS"
            | "DUPLICATE_ROUTE"
            | "UNREACHABLE_PAGE"
            | "UNUSED_RESOURCE"
            | "TOKEN_ALIAS_CYCLE"
            | "MISSING_ASSET"
            | "INVALID_ASSET_PATH"
            | "MISSING_STATES"
            | "DUPLICATE_NESTED_ID"
            | "UNSUPPORTED_ACTION"
            | "MISSING_REQUIRED_PROP"
            | "INCOMPATIBLE_COMPONENT_PROP"
            | "INVALID_COMPONENT_PROP_CONTRACT"
            | "INVALID_COLLECTION_SOURCE"
            | "INVALID_COLLECTION_TEMPLATE"
            | "INVALID_VARIANT_EDIT"
            | "MISSING_COMPONENT_VARIANT"
            | "INVALID_SOURCE_PATH"
            | "UNRESOLVED_SOURCE_PATH"
            | "COMPONENT_CYCLE"
            | "UNDEFINED_INTERACTION"
            | "MISSING_ERROR_STATE"
            | "UNDECLARED_ROUTE_PARAM"
            | "DUPLICATE_PATH_PARAM"
            | "UNUSED_PATH_PARAM"
            | "INVALID_QUERY_DEFAULT"
            | "INVALID_REFERENCE_KIND"
            | "MISSING_COMPOSITION_ROW"
            | "DUPLICATE_FLOW_STEP_ID"
            | "INVALID_FLOW_STEP_REF"
            | "UNREACHABLE_FLOW_STEP"
            | "UNTERMINATED_FLOW_BRANCH"
            | "FLOW_CYCLE_WITHOUT_OUTCOME"
            | "UNSPECIFIED_WRITE_FAILURE"
    )
}

fn add_semantic_diagnostics(
    root: &Path,
    resources: &BTreeMap<String, VaultResource>,
    diagnostics: &mut Vec<VaultDiagnostic>,
) {
    let mut routes = BTreeMap::<String, String>::new();
    let mut reverse = BTreeMap::<String, usize>::new();
    for resource in resources.values() {
        for target in &resource.references {
            *reverse.entry(target.clone()).or_default() += 1;
        }
        if resource.kind == "page"
            && let Some(route) = resource.value.get("route").and_then(Value::as_str)
            && !route.trim().is_empty()
            && let Some(previous) = routes.insert(route.into(), resource.identity.clone())
        {
            diagnostics.push(diagnostic(
                "DUPLICATE_ROUTE",
                format!("route '{route}' is also used by '{previous}'"),
                resource.relative_path.clone(),
                Some(resource.identity.clone()),
            ));
        }
        if resource.kind == "asset"
            && let Some(asset_path) = resource.value.get("path").and_then(Value::as_str)
        {
            let source = resource.relative_path.split('#').next().unwrap_or_default();
            let base = Path::new(source).parent().unwrap_or_else(|| Path::new(""));
            let relative = base.join(asset_path);
            let target = root.join(relative);
            let safe = is_safe_relative_path(asset_path)
                && target
                    .canonicalize()
                    .is_ok_and(|path| path.starts_with(root) && path.is_file());
            if !safe {
                diagnostics.push(diagnostic(
                    if is_safe_relative_path(asset_path) {
                        "MISSING_ASSET"
                    } else {
                        "INVALID_ASSET_PATH"
                    },
                    format!("asset path '{asset_path}' is unavailable or outside the vault"),
                    resource.relative_path.clone(),
                    Some(resource.identity.clone()),
                ));
            }
        }
    }
    add_composition_diagnostics(resources, diagnostics);
    add_behavior_diagnostics(resources, diagnostics);
    let manifest_entry = fs::read_to_string(root.join(MANIFEST_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|manifest| {
            manifest
                .get("entry")
                .and_then(Value::as_str)
                .map(str::to_owned)
        });
    if let Some(entry) = manifest_entry.as_deref()
        && resources.contains_key(entry)
    {
        let mut reachable = BTreeSet::from([entry.to_owned()]);
        let mut pending = vec![entry.to_owned()];
        while let Some(identity) = pending.pop() {
            if let Some(resource) = resources.get(&identity) {
                for target in &resource.references {
                    if resources.contains_key(target) && reachable.insert(target.clone()) {
                        pending.push(target.clone());
                    }
                }
            }
            for child in resources.values().filter(|r| r.kind == "page") {
                let is_state_of_current = child
                    .value
                    .get("stateOf")
                    .and_then(|v| v.get("page"))
                    .and_then(Value::as_str)
                    == Some(identity.as_str());
                if is_state_of_current && reachable.insert(child.identity.clone()) {
                    pending.push(child.identity.clone());
                }
            }
        }
        for page in resources.values().filter(|resource| {
            resource.kind == "page"
                && !is_system_page_presentation(page_presentation(&resource.value))
        }) {
            if !reachable.contains(&page.identity) {
                diagnostics.push(diagnostic(
                    "UNREACHABLE_PAGE",
                    format!(
                        "page '{}' cannot be reached from entry '{entry}'",
                        page.name
                    ),
                    page.relative_path.clone(),
                    Some(page.identity.clone()),
                ));
            }
        }
    }
    for resource in resources.values() {
        let is_state_of_existing_page = resource.kind == "page"
            && resource
                .value
                .get("stateOf")
                .and_then(|v| v.get("page"))
                .and_then(Value::as_str)
                .is_some_and(|parent| resources.contains_key(parent));
        if manifest_entry.as_deref() != Some(resource.identity.as_str())
            && !is_state_of_existing_page
            && reverse.get(&resource.identity).copied().unwrap_or_default() == 0
        {
            diagnostics.push(diagnostic(
                "UNUSED_RESOURCE",
                format!("resource '{}' has no incoming references", resource.name),
                resource.relative_path.clone(),
                Some(resource.identity.clone()),
            ));
        }
    }
    let aliases = resources
        .values()
        .filter(|resource| resource.kind == "token")
        .filter_map(|resource| {
            let alias = resource.value.get("alias")?;
            let identity = if let Some(alias) = alias.as_str() {
                if alias.starts_with("token:") {
                    alias.to_owned()
                } else {
                    format!("token:{alias}")
                }
            } else {
                format!(
                    "{}:{}",
                    alias.get("kind")?.as_str()?,
                    alias.get("id")?.as_str()?
                )
            };
            Some((resource.identity.clone(), identity))
        })
        .collect::<BTreeMap<_, _>>();
    for (identity, target) in &aliases {
        if !resources.contains_key(target)
            && let Some(resource) = resources.get(identity)
        {
            diagnostics.push(diagnostic(
                "MISSING_TOKEN_ALIAS",
                format!("token alias target '{target}' was not found"),
                resource.relative_path.clone(),
                Some(identity.clone()),
            ));
        }
    }
    let mut completed = BTreeSet::new();
    for start in aliases.keys() {
        let mut path = Vec::<String>::new();
        let mut seen = BTreeMap::<String, usize>::new();
        let mut current = start.clone();
        while let Some(next) = aliases.get(&current) {
            if let Some(index) = seen.get(&current).copied() {
                for identity in path[index..].iter() {
                    if completed.insert(identity.clone())
                        && let Some(resource) = resources.get(identity)
                    {
                        diagnostics.push(diagnostic(
                            "TOKEN_ALIAS_CYCLE",
                            "token aliases form a cycle".into(),
                            resource.relative_path.clone(),
                            Some(identity.clone()),
                        ));
                    }
                }
                break;
            }
            seen.insert(current.clone(), path.len());
            path.push(current);
            current = next.clone();
        }
    }
}

fn component_graph(
    resources: &BTreeMap<String, VaultResource>,
) -> BTreeMap<String, BTreeSet<String>> {
    fn collect(value: &Value, edges: &mut BTreeSet<String>) {
        if let Some(items) = value.as_array() {
            for item in items {
                collect(item, edges);
            }
            return;
        }
        if let Some(reference) = value.get("component")
            && reference.get("kind").and_then(Value::as_str) == Some("component")
            && let Some(id) = reference.get("id").and_then(Value::as_str)
            && !id.is_empty()
        {
            edges.insert(format!("component:{id}"));
        }
        for key in [
            "children",
            "composition",
            "itemTemplate",
            "variants",
            "edits",
            "row",
        ] {
            if let Some(child) = value.get(key) {
                collect(child, edges);
            }
        }
    }
    resources
        .values()
        .filter(|resource| resource.kind == "component")
        .map(|resource| {
            let mut edges = BTreeSet::new();
            collect(&resource.value, &mut edges);
            (resource.identity.clone(), edges)
        })
        .collect()
}

fn component_reaches(
    graph: &BTreeMap<String, BTreeSet<String>>,
    start: &str,
    target: &str,
) -> bool {
    let mut pending = vec![start];
    let mut seen = BTreeSet::new();
    while let Some(current) = pending.pop() {
        if current == target {
            return true;
        }
        if !seen.insert(current) {
            continue;
        }
        if let Some(edges) = graph.get(current) {
            pending.extend(edges.iter().map(String::as_str));
        }
    }
    false
}

fn validate_new_component_cycles(
    before: &BTreeMap<String, VaultResource>,
    after: &BTreeMap<String, VaultResource>,
) -> Result<(), AppError> {
    let previous = component_graph(before);
    let proposed = component_graph(after);
    for (source, edges) in &proposed {
        for target in edges {
            if !previous.get(source).is_some_and(|old| old.contains(target))
                && component_reaches(&proposed, target, source)
            {
                return Err(AppError::validation(
                    "component references cannot introduce a cycle",
                ));
            }
        }
    }
    Ok(())
}

fn extract_route_placeholders(pattern: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut seen = BTreeSet::new();
    for segment in pattern.split('/') {
        let trimmed = segment.trim();
        if trimmed.is_empty() {
            continue;
        }
        let extracted = if let Some(inner) = trimmed
            .strip_prefix("[[...")
            .and_then(|s| s.strip_suffix("]]"))
        {
            Some(inner)
        } else if let Some(inner) = trimmed
            .strip_prefix("[...")
            .and_then(|s| s.strip_suffix(']'))
        {
            Some(inner)
        } else if let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            Some(inner)
        } else if let Some(inner) = trimmed.strip_prefix(':') {
            Some(inner)
        } else {
            trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}'))
        };
        if let Some(name) = extracted
            && !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
            && seen.insert(name.to_owned())
        {
            names.push(name.to_owned());
        }
    }
    names
}

fn collect_composition_row_ids(value: Option<&Value>, out: &mut BTreeSet<String>, depth: usize) {
    if depth > 64 {
        return;
    }
    let Some(items) = value.and_then(Value::as_array) else {
        return;
    };
    for item in items {
        if let Some(id) = item
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.insert(id.to_owned());
        }
        collect_composition_row_ids(item.get("children"), out, depth + 1);
        if let Some(template) = item.get("itemTemplate").filter(|v| v.is_object()) {
            if let Some(id) = template
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                out.insert(id.to_owned());
            }
            collect_composition_row_ids(template.get("children"), out, depth + 1);
        }
    }
}

fn add_behavior_diagnostics(
    resources: &BTreeMap<String, VaultResource>,
    diagnostics: &mut Vec<VaultDiagnostic>,
) {
    for resource in resources.values() {
        if resource.kind == "page" {
            let route = resource
                .value
                .get("route")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default();
            let placeholders = extract_route_placeholders(route);
            let mut declared = BTreeSet::new();
            if let Some(path_params) = resource.value.get("pathParams").and_then(Value::as_array) {
                for item in path_params {
                    let name = item
                        .as_str()
                        .or_else(|| item.get("name").and_then(Value::as_str))
                        .map(str::trim)
                        .unwrap_or_default();
                    if name.is_empty() {
                        continue;
                    }
                    if !declared.insert(name.to_owned()) {
                        diagnostics.push(diagnostic(
                            "DUPLICATE_PATH_PARAM",
                            format!("path parameter '{name}' is declared more than once"),
                            resource.relative_path.clone(),
                            Some(resource.identity.clone()),
                        ));
                    }
                    if !placeholders.iter().any(|p| p == name) {
                        diagnostics.push(diagnostic(
                            "UNUSED_PATH_PARAM",
                            format!(
                                "declared path parameter '{name}' is absent from route '{}'",
                                if route.is_empty() { "(none)" } else { route }
                            ),
                            resource.relative_path.clone(),
                            Some(resource.identity.clone()),
                        ));
                    }
                }
            }
            let has_structured_params = resource.value.get("pathParams").is_some()
                || route.contains('[')
                || route.contains('{');
            if has_structured_params {
                for placeholder in &placeholders {
                    if !declared.contains(placeholder) {
                        diagnostics.push(diagnostic(
                            "UNDECLARED_ROUTE_PARAM",
                            format!(
                                "route placeholder '{placeholder}' in '{route}' lacks a pathParams declaration"
                            ),
                            resource.relative_path.clone(),
                            Some(resource.identity.clone()),
                        ));
                    }
                }
            }
            if let Some(query_params) = resource.value.get("queryParams").and_then(Value::as_array)
            {
                for qp in query_params {
                    let name = qp
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .unwrap_or_default();
                    if name.is_empty() {
                        continue;
                    }
                    if let Some(default_val) = qp.get("default").and_then(Value::as_str)
                        && let Some(allowed) = qp.get("allowedValues").and_then(Value::as_array)
                    {
                        let values: Vec<&str> = allowed
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .collect();
                        if !values.is_empty() && !values.contains(&default_val.trim()) {
                            diagnostics.push(diagnostic(
                                "INVALID_QUERY_DEFAULT",
                                format!(
                                    "query parameter '{name}' default '{default_val}' is outside allowedValues"
                                ),
                                resource.relative_path.clone(),
                                Some(resource.identity.clone()),
                            ));
                        }
                    }
                }
            }
            if let Some(redirects) = resource.value.get("redirects").and_then(Value::as_array) {
                for redir in redirects {
                    if let Some(target) = redir.get("target")
                        && let (Some(kind), Some(id)) = (
                            target.get("kind").and_then(Value::as_str),
                            target.get("id").and_then(Value::as_str),
                        )
                        && kind != "page"
                    {
                        diagnostics.push(diagnostic(
                            "INVALID_REFERENCE_KIND",
                            format!("redirect target '{kind}:{id}' must reference a page"),
                            resource.relative_path.clone(),
                            Some(resource.identity.clone()),
                        ));
                    }
                }
            }
            let mut row_ids = BTreeSet::new();
            collect_composition_row_ids(resource.value.get("children"), &mut row_ids, 0);
            if let Some(states) = resource.value.get("states").and_then(Value::as_array) {
                for state in states {
                    if let Some(affected) = state
                        .get("affectedRowIds")
                        .or_else(|| state.get("affectedRows"))
                        .and_then(Value::as_array)
                    {
                        for row_id in affected.iter().filter_map(Value::as_str).map(str::trim) {
                            if !row_id.is_empty() && !row_ids.contains(row_id) {
                                diagnostics.push(diagnostic(
                                    "MISSING_COMPOSITION_ROW",
                                    format!(
                                        "page state references missing composition row '{row_id}'"
                                    ),
                                    resource.relative_path.clone(),
                                    Some(resource.identity.clone()),
                                ));
                            }
                        }
                    }
                }
            }
        }

        if resource.kind == "flow" {
            let steps = resource
                .value
                .get("steps")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let transitions = resource
                .value
                .get("transitions")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let entry_step_id = resource
                .value
                .get("entryStepId")
                .or_else(|| resource.value.get("entry"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());

            let mut step_ids = BTreeSet::new();
            let mut step_labels = BTreeMap::<String, String>::new();
            let mut step_outcomes = BTreeMap::<String, String>::new();
            let mut has_write = false;

            for step in steps {
                let Some(id) = step
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let label = step
                    .get("label")
                    .or_else(|| step.get("name"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(id);
                if !step_ids.insert(id.to_owned()) {
                    diagnostics.push(diagnostic(
                        "DUPLICATE_FLOW_STEP_ID",
                        format!("flow step ID '{id}' is duplicated"),
                        resource.relative_path.clone(),
                        Some(resource.identity.clone()),
                    ));
                } else {
                    step_labels.insert(id.to_owned(), label.to_owned());
                    if let Some(outcome) = step
                        .get("outcome")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| matches!(*s, "success" | "failure" | "cancelled"))
                    {
                        step_outcomes.insert(id.to_owned(), outcome.to_owned());
                    }
                }

                let row_id = step
                    .get("rowId")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                if let Some(page_ref) = step.get("page") {
                    let kind = page_ref
                        .get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let pid = page_ref
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if kind != "page" {
                        diagnostics.push(diagnostic(
                            "INVALID_REFERENCE_KIND",
                            format!("flow step '{id}' page reference '{kind}:{pid}' must have kind 'page'"),
                            resource.relative_path.clone(),
                            Some(resource.identity.clone()),
                        ));
                    } else if let Some(row_id) = row_id
                        && let Some(page) = resources.get(&format!("page:{pid}"))
                    {
                        let mut page_rows = BTreeSet::new();
                        collect_composition_row_ids(page.value.get("children"), &mut page_rows, 0);
                        if !page_rows.contains(row_id) {
                            diagnostics.push(diagnostic(
                                "MISSING_COMPOSITION_ROW",
                                format!(
                                    "flow step '{id}' references missing composition row '{row_id}' on '{}'",
                                    page.name
                                ),
                                resource.relative_path.clone(),
                                Some(resource.identity.clone()),
                            ));
                        }
                    }
                } else if let Some(row_id) = row_id {
                    diagnostics.push(diagnostic(
                        "MISSING_COMPOSITION_ROW",
                        format!(
                            "flow step '{id}' specifies rowId '{row_id}' without a page reference"
                        ),
                        resource.relative_path.clone(),
                        Some(resource.identity.clone()),
                    ));
                }

                if let Some(ep_ref) = step.get("endpoint")
                    && ep_ref.get("kind").and_then(Value::as_str) != Some("endpoint")
                {
                    diagnostics.push(diagnostic(
                        "INVALID_REFERENCE_KIND",
                        format!("flow step '{id}' endpoint reference must have kind 'endpoint'"),
                        resource.relative_path.clone(),
                        Some(resource.identity.clone()),
                    ));
                }

                if let Some(data_refs) = step.get("data").and_then(Value::as_array) {
                    for data_ref in data_refs {
                        if data_ref.get("role").and_then(Value::as_str) == Some("writes") {
                            has_write = true;
                        }
                    }
                }
            }

            if let Some(entry) = entry_step_id
                && !step_ids.contains(entry)
            {
                diagnostics.push(diagnostic(
                    "INVALID_FLOW_STEP_REF",
                    format!("flow entryStepId '{entry}' does not match any step"),
                    resource.relative_path.clone(),
                    Some(resource.identity.clone()),
                ));
            }

            let mut adj = BTreeMap::<String, Vec<String>>::new();
            for tr in transitions {
                let from = tr
                    .get("from")
                    .or_else(|| tr.get("source"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or_default();
                let to = tr
                    .get("to")
                    .or_else(|| tr.get("target"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or_default();
                if from.is_empty() || to.is_empty() {
                    continue;
                }
                if !step_ids.contains(from) || !step_ids.contains(to) {
                    diagnostics.push(diagnostic(
                        "INVALID_FLOW_STEP_REF",
                        format!("flow transition '{from} -> {to}' references a missing step"),
                        resource.relative_path.clone(),
                        Some(resource.identity.clone()),
                    ));
                    continue;
                }
                adj.entry(from.to_owned()).or_default().push(to.to_owned());
            }

            if !step_ids.is_empty()
                && let Some(entry) = entry_step_id
                && step_ids.contains(entry)
            {
                let mut reachable = BTreeSet::new();
                let mut queue = std::collections::VecDeque::from([entry.to_owned()]);
                while let Some(cur) = queue.pop_front() {
                    if !reachable.insert(cur.clone()) {
                        continue;
                    }
                    if let Some(nexts) = adj.get(&cur) {
                        for next in nexts {
                            if !reachable.contains(next) {
                                queue.push_back(next.clone());
                            }
                        }
                    }
                }

                for id in &step_ids {
                    if !reachable.contains(id) {
                        let label = step_labels.get(id).map(String::as_str).unwrap_or(id);
                        diagnostics.push(diagnostic(
                            "UNREACHABLE_FLOW_STEP",
                            format!(
                                "flow step '{label}' ({id}) is unreachable from entry '{entry}'"
                            ),
                            resource.relative_path.clone(),
                            Some(resource.identity.clone()),
                        ));
                    }
                }

                let mut can_reach_outcome: BTreeSet<String> = step_outcomes
                    .keys()
                    .filter(|id| reachable.contains(*id))
                    .cloned()
                    .collect();
                loop {
                    let mut changed = false;
                    for id in &reachable {
                        if can_reach_outcome.contains(id) {
                            continue;
                        }
                        if adj.get(id).is_some_and(|nexts| {
                            nexts.iter().any(|n| can_reach_outcome.contains(n))
                        }) {
                            can_reach_outcome.insert(id.clone());
                            changed = true;
                        }
                    }
                    if !changed {
                        break;
                    }
                }

                for id in &reachable {
                    let label = step_labels.get(id).map(String::as_str).unwrap_or(id);
                    let outs_len = adj.get(id).map_or(0, Vec::len);
                    if outs_len == 0 && !step_outcomes.contains_key(id) {
                        diagnostics.push(diagnostic(
                            "UNTERMINATED_FLOW_BRANCH",
                            format!("reachable flow step '{label}' ({id}) stops without an explicit outcome"),
                            resource.relative_path.clone(),
                            Some(resource.identity.clone()),
                        ));
                    } else if outs_len > 0 && !can_reach_outcome.contains(id) {
                        diagnostics.push(diagnostic(
                            "FLOW_CYCLE_WITHOUT_OUTCOME",
                            format!(
                                "reachable flow step '{label}' ({id}) is in a branch or cycle with no route to an outcome"
                            ),
                            resource.relative_path.clone(),
                            Some(resource.identity.clone()),
                        ));
                    }
                }

                if has_write {
                    let has_success = reachable
                        .iter()
                        .any(|id| step_outcomes.get(id).map(String::as_str) == Some("success"));
                    let has_failure = reachable
                        .iter()
                        .any(|id| step_outcomes.get(id).map(String::as_str) == Some("failure"));
                    if has_success && !has_failure {
                        diagnostics.push(diagnostic(
                            "UNSPECIFIED_WRITE_FAILURE",
                            format!(
                                "flow '{}' documents a write with success outcome but no failure outcome",
                                resource.name
                            ),
                            resource.relative_path.clone(),
                            Some(resource.identity.clone()),
                        ));
                    }
                }
            }
        }
    }
}

fn add_composition_diagnostics(
    resources: &BTreeMap<String, VaultResource>,
    diagnostics: &mut Vec<VaultDiagnostic>,
) {
    let graph = component_graph(resources);
    for (identity, edges) in &graph {
        if edges
            .iter()
            .any(|target| component_reaches(&graph, target, identity))
            && let Some(resource) = resources.get(identity)
        {
            diagnostics.push(diagnostic(
                "COMPONENT_CYCLE",
                "component references form a cycle".into(),
                resource.relative_path.clone(),
                Some(identity.clone()),
            ));
        }
    }
    for component in resources
        .values()
        .filter(|resource| resource.kind == "component")
    {
        inspect_component_variants(component, diagnostics);
        if let Some(props) = component.value.get("props").and_then(Value::as_object) {
            for (name, contract) in props {
                if !component_prop_contract_valid(contract) {
                    diagnostics.push(diagnostic(
                        "INVALID_COMPONENT_PROP_CONTRACT",
                        format!(
                            "component property '{name}' has an invalid or unsupported contract"
                        ),
                        component.relative_path.clone(),
                        Some(component.identity.clone()),
                    ));
                } else if let Some(default) = contract.get("default")
                    && !component_prop_value_matches(contract, default)
                {
                    diagnostics.push(diagnostic(
                        "INVALID_COMPONENT_PROP_CONTRACT",
                        format!("default for component property '{name}' does not match its declared type"),
                        component.relative_path.clone(),
                        Some(component.identity.clone()),
                    ));
                }
            }
        } else if component.value.get("props").is_some() {
            diagnostics.push(diagnostic(
                "INVALID_COMPONENT_PROP_CONTRACT",
                "component props must be an object of typed property contracts".into(),
                component.relative_path.clone(),
                Some(component.identity.clone()),
            ));
        }
    }
    for resource in resources.values() {
        if resource.kind == "page"
            && !resource
                .value
                .get("states")
                .and_then(Value::as_array)
                .is_some_and(|states| !states.is_empty())
        {
            diagnostics.push(diagnostic(
                "MISSING_STATES",
                "page has no declared states; add a default and relevant loading, empty, or error states".into(),
                resource.relative_path.clone(),
                Some(resource.identity.clone()),
            ));
        }
        if resource.kind == "page"
            && resource
                .value
                .get("compositionMode")
                .and_then(Value::as_str)
                == Some("components-only")
            && let Some(rows) = resource.value.get("children").and_then(Value::as_array)
        {
            for row in rows {
                if row.get("component").and_then(Value::as_object).is_none() {
                    diagnostics.push(diagnostic(
                        "PAGE_NON_COMPONENT_ROW",
                        "page composition rows should reference a component; legacy primitive rows remain supported".into(),
                        resource.relative_path.clone(),
                        Some(resource.identity.clone()),
                    ));
                }
            }
        }
        let mut local_ids = BTreeSet::new();
        if let Some(children) = resource
            .value
            .get("children")
            .or_else(|| {
                (resource.kind == "component")
                    .then(|| resource.value.get("composition"))
                    .flatten()
            })
            .and_then(Value::as_array)
        {
            inspect_composition_nodes(resource, children, resources, &mut local_ids, diagnostics);
        }
        let mut has_unhandled_async = false;
        if let Some(interactions) = resource.value.get("interactions").and_then(Value::as_array) {
            for interaction in interactions {
                if let Some(path) = interaction.get("sourcePath") {
                    inspect_source_path(resource, resource, None, path, resources, diagnostics);
                }
                match interaction.get("action") {
                    Some(action)
                        if action.is_array()
                            || action
                                .get("type")
                                .and_then(Value::as_str)
                                .is_some_and(|t| !t.trim().is_empty()) =>
                    {
                        inspect_declarative_action(resource, action, diagnostics);
                        if action_lacks_error_handling(action) {
                            has_unhandled_async = true;
                        }
                    }
                    _ => {
                        diagnostics.push(diagnostic(
                            "UNDEFINED_INTERACTION",
                            format!(
                                "interaction on '{}' has no configured action",
                                resource.name
                            ),
                            resource.relative_path.clone(),
                            Some(resource.identity.clone()),
                        ));
                    }
                }
            }
        }
        if resource.kind == "page" && has_unhandled_async && !page_has_error_state(resource) {
            diagnostics.push(diagnostic(
                "MISSING_ERROR_STATE",
                format!(
                    "page '{}' specifies request/submit behavior without an error state or onError handler",
                    resource.name
                ),
                resource.relative_path.clone(),
                Some(resource.identity.clone()),
            ));
        }
    }
}

fn valid_source_path(value: &Value) -> bool {
    value.as_array().is_some_and(|path| {
        !path.is_empty()
            && path.len() <= 32
            && path
                .iter()
                .all(|part| part.as_str().is_some_and(|part| !part.is_empty()))
    })
}

fn find_composition_row<'a>(value: &'a Value, id: &str) -> Option<&'a Value> {
    if let Some(items) = value.as_array() {
        return items.iter().find_map(|item| find_composition_row(item, id));
    }
    if value.get("id").and_then(Value::as_str) == Some(id) {
        return Some(value);
    }
    for field in ["children", "itemTemplate"] {
        if let Some(found) = value
            .get(field)
            .and_then(|child| find_composition_row(child, id))
        {
            return Some(found);
        }
    }
    None
}

fn source_path_resolves<'a>(
    start: &'a VaultResource,
    initial_variant: Option<&'a str>,
    path: &[Value],
    resources: &'a BTreeMap<String, VaultResource>,
) -> bool {
    let mut current = start;
    let mut variant: Option<&str> = initial_variant;
    for (index, part) in path.iter().enumerate() {
        let Some(id) = part.as_str() else {
            return false;
        };
        let base = current.value.get("children").or_else(|| {
            (current.kind == "component")
                .then(|| current.value.get("composition"))
                .flatten()
        });
        let mut row = base.and_then(|value| find_composition_row(value, id));
        if row.is_none()
            && let Some(variant_id) = variant
            && let Some(variants) = current.value.get("variants").and_then(Value::as_array)
            && let Some(entry) = variants
                .iter()
                .find(|entry| entry.get("id").and_then(Value::as_str) == Some(variant_id))
            && let Some(edits) = entry.get("edits").and_then(Value::as_array)
        {
            row = edits
                .iter()
                .filter_map(|edit| edit.get("row"))
                .find_map(|inserted| find_composition_row(inserted, id));
        }
        let Some(found) = row else {
            return false;
        };
        if index + 1 == path.len() {
            return true;
        }
        let Some(reference) = found.get("component") else {
            return false;
        };
        if !typed_reference_is(reference, "component") {
            return false;
        }
        let Some(next) = reference
            .get("id")
            .and_then(Value::as_str)
            .and_then(|id| resources.get(&format!("component:{id}")))
        else {
            return false;
        };
        variant = found.get("variantId").and_then(Value::as_str);
        current = next;
    }
    false
}

fn inspect_source_path<'a>(
    owner: &VaultResource,
    start: &'a VaultResource,
    initial_variant: Option<&'a str>,
    path: &Value,
    resources: &'a BTreeMap<String, VaultResource>,
    diagnostics: &mut Vec<VaultDiagnostic>,
) {
    let (code, message) = if !valid_source_path(path) {
        (
            "INVALID_SOURCE_PATH",
            "sourcePath must contain nonempty row IDs",
        )
    } else if !source_path_resolves(
        start,
        initial_variant,
        path.as_array().map(Vec::as_slice).unwrap_or_default(),
        resources,
    ) {
        (
            "UNRESOLVED_SOURCE_PATH",
            "sourcePath does not resolve to a component occurrence and row",
        )
    } else {
        return;
    };
    diagnostics.push(diagnostic(
        code,
        message.into(),
        owner.relative_path.clone(),
        Some(owner.identity.clone()),
    ));
}

fn inspect_component_variants(component: &VaultResource, diagnostics: &mut Vec<VaultDiagnostic>) {
    fn collect_ids(value: &Value, ids: &mut BTreeSet<String>) {
        if let Some(items) = value.as_array() {
            for item in items {
                collect_ids(item, ids);
            }
            return;
        }
        if let Some(id) = value.get("id").and_then(Value::as_str) {
            ids.insert(id.to_owned());
        }
        for key in ["children", "itemTemplate"] {
            if let Some(child) = value.get(key) {
                collect_ids(child, ids);
            }
        }
    }
    let Some(variants) = component.value.get("variants").and_then(Value::as_array) else {
        return;
    };
    let mut all_ids = BTreeSet::new();
    if let Some(base) = component
        .value
        .get("children")
        .or_else(|| component.value.get("composition"))
    {
        collect_ids(base, &mut all_ids);
    }
    let base_ids = all_ids.clone();
    let mut variant_ids = BTreeSet::new();
    for variant in variants {
        if let Some(id) = variant.as_str() {
            variant_ids.insert(id.to_owned());
            continue;
        }
        let id = variant
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty());
        let valid_name = variant
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(|name| !name.trim().is_empty());
        let edits = variant.get("edits").and_then(Value::as_array);
        if id.is_none()
            || !variant_ids.insert(id.unwrap_or_default().to_owned())
            || !valid_name
            || edits.is_none()
        {
            diagnostics.push(diagnostic(
                "INVALID_VARIANT_EDIT",
                "structured variant requires a unique ID, name, and edit list".into(),
                component.relative_path.clone(),
                Some(component.identity.clone()),
            ));
            continue;
        }
        let mut available = base_ids.clone();
        for edit in edits.into_iter().flatten() {
            let target = edit.get("target").and_then(Value::as_str);
            let kind = edit.get("type").and_then(Value::as_str);
            let mut valid = target.is_some_and(|target| available.contains(target));
            match kind {
                Some("hide") => {}
                Some("update") => {
                    valid &= edit.get("label").is_some_and(Value::is_string)
                        || edit.get("props").is_some_and(Value::is_object)
                }
                Some("action") => {
                    valid &= edit
                        .get("action")
                        .is_some_and(|action| action.is_object() || action.is_null())
                }
                Some("insertAfter") => {
                    let mut inserted = BTreeSet::new();
                    if let Some(row) = edit.get("row") {
                        collect_ids(row, &mut inserted);
                    }
                    valid &= edit
                        .get("row")
                        .and_then(|row| row.get("id"))
                        .and_then(Value::as_str)
                        .is_some_and(|id| !id.is_empty())
                        && inserted.is_disjoint(&all_ids);
                    if valid {
                        available.extend(inserted.iter().cloned());
                        all_ids.extend(inserted);
                    }
                }
                _ => valid = false,
            }
            if !valid {
                diagnostics.push(diagnostic(
                    "INVALID_VARIANT_EDIT",
                    "variant edit has an invalid type, target, or inserted row ID".into(),
                    component.relative_path.clone(),
                    Some(component.identity.clone()),
                ));
            }
        }
    }
}

fn component_prop_contract_valid(contract: &Value) -> bool {
    let Some(kind) = contract.get("type").and_then(Value::as_str) else {
        return false;
    };
    match kind {
        "string" | "number" | "integer" | "boolean" | "object" | "array" | "any"
        | "assetReference" | "tokenReference" | "pageReference" | "endpointReference" => true,
        "enum" => contract
            .get("values")
            .or_else(|| contract.get("enum"))
            .and_then(Value::as_array)
            .is_some_and(|values| !values.is_empty()),
        _ => false,
    }
}

fn component_prop_value_matches(contract: &Value, value: &Value) -> bool {
    match contract.get("type").and_then(Value::as_str) {
        Some("string") => value.is_string(),
        Some("number") => value.is_number(),
        Some("integer") => value.as_i64().is_some() || value.as_u64().is_some(),
        Some("boolean") => value.is_boolean(),
        Some("object") => value.is_object(),
        Some("array") => value.is_array(),
        Some("any") => true,
        Some("enum") => contract
            .get("values")
            .or_else(|| contract.get("enum"))
            .and_then(Value::as_array)
            .is_some_and(|values| values.contains(value)),
        Some("assetReference") => typed_reference_is(value, "asset"),
        Some("tokenReference") => typed_reference_is(value, "token"),
        Some("pageReference") => typed_reference_is(value, "page"),
        Some("endpointReference") => typed_reference_is(value, "endpoint"),
        _ => false,
    }
}

fn typed_reference_is(value: &Value, expected_kind: &str) -> bool {
    value.get("kind").and_then(Value::as_str) == Some(expected_kind)
        && value
            .get("id")
            .and_then(Value::as_str)
            .is_some_and(|id| !id.is_empty())
}

fn inspect_composition_nodes(
    owner: &VaultResource,
    nodes: &[Value],
    resources: &BTreeMap<String, VaultResource>,
    local_ids: &mut BTreeSet<String>,
    diagnostics: &mut Vec<VaultDiagnostic>,
) {
    for node in nodes {
        if let Some(id) = node.get("id").and_then(Value::as_str)
            && !local_ids.insert(id.to_owned())
        {
            diagnostics.push(diagnostic(
                "DUPLICATE_NESTED_ID",
                format!("nested element id '{id}' is duplicated in this resource"),
                owner.relative_path.clone(),
                Some(owner.identity.clone()),
            ));
        }
        if let Some(action) = node.get("action") {
            inspect_declarative_action(owner, action, diagnostics);
        }
        if let Some(component_ref) = node.get("component")
            && let (Some(kind), Some(id)) = (
                component_ref.get("kind").and_then(Value::as_str),
                component_ref.get("id").and_then(Value::as_str),
            )
            && let Some(component) = resources.get(&format!("{kind}:{id}"))
            && component.kind == "component"
        {
            if let Some(variant_id) = node.get("variantId").and_then(Value::as_str)
                && !variant_id.is_empty()
                && !component
                    .value
                    .get("variants")
                    .and_then(Value::as_array)
                    .is_some_and(|variants| {
                        variants.iter().any(|variant| {
                            variant.as_str() == Some(variant_id)
                                || variant.get("id").and_then(Value::as_str) == Some(variant_id)
                        })
                    })
            {
                diagnostics.push(diagnostic(
                    "MISSING_COMPONENT_VARIANT",
                    format!("component instance refers to missing variant '{variant_id}'"),
                    owner.relative_path.clone(),
                    Some(owner.identity.clone()),
                ));
            }
            let declared = component.value.get("props").and_then(Value::as_object);
            let actual = node.get("props").and_then(Value::as_object);
            if let Some(actual) = actual {
                for (prop, value) in actual {
                    match declared.and_then(|declared| declared.get(prop)) {
                        None => diagnostics.push(diagnostic(
                            "INCOMPATIBLE_COMPONENT_PROP",
                            format!("component instance provides undeclared property '{prop}'"),
                            owner.relative_path.clone(),
                            Some(owner.identity.clone()),
                        )),
                        Some(contract)
                            if component_prop_contract_valid(contract)
                                && !component_prop_value_matches(contract, value) =>
                        {
                            diagnostics.push(diagnostic(
                                "INCOMPATIBLE_COMPONENT_PROP",
                                format!("component instance property '{prop}' does not match its declared type"),
                                owner.relative_path.clone(),
                                Some(owner.identity.clone()),
                            ));
                        }
                        Some(_) => {}
                    }
                }
            }
            if let Some(declared) = declared {
                for (prop, contract) in declared {
                    if contract.get("required").and_then(Value::as_bool) == Some(true)
                        && !actual.is_some_and(|actual| actual.contains_key(prop))
                    {
                        diagnostics.push(diagnostic(
                            "MISSING_REQUIRED_PROP",
                            format!("component instance is missing required property '{prop}'"),
                            owner.relative_path.clone(),
                            Some(owner.identity.clone()),
                        ));
                    }
                }
            }
        }
        if let Some(bindings) = node.get("actionBindings") {
            if let Some(bindings) = bindings.as_array() {
                for binding in bindings {
                    if !binding.get("sourcePath").is_some_and(valid_source_path) {
                        diagnostics.push(diagnostic(
                            "INVALID_SOURCE_PATH",
                            "action binding sourcePath must contain nonempty row IDs".into(),
                            owner.relative_path.clone(),
                            Some(owner.identity.clone()),
                        ));
                    } else if let Some(start) = node
                        .get("component")
                        .filter(|reference| typed_reference_is(reference, "component"))
                        .and_then(|reference| reference.get("id"))
                        .and_then(Value::as_str)
                        .and_then(|id| resources.get(&format!("component:{id}")))
                        && let Some(path) = binding.get("sourcePath")
                    {
                        inspect_source_path(
                            owner,
                            start,
                            node.get("variantId").and_then(Value::as_str),
                            path,
                            resources,
                            diagnostics,
                        );
                    }
                    if let Some(action) = binding.get("action") {
                        inspect_declarative_action(owner, action, diagnostics);
                    }
                }
            } else {
                diagnostics.push(diagnostic(
                    "INVALID_SOURCE_PATH",
                    "actionBindings must be a list".into(),
                    owner.relative_path.clone(),
                    Some(owner.identity.clone()),
                ));
            }
        }
        if let Some(children) = node.get("children").and_then(Value::as_array) {
            inspect_composition_nodes(owner, children, resources, local_ids, diagnostics);
        }
        if node.get("type").and_then(Value::as_str) == Some("collection") {
            if node
                .get("source")
                .is_some_and(|source| !source.is_null() && !typed_reference_is(source, "model"))
            {
                diagnostics.push(diagnostic(
                    "INVALID_COLLECTION_SOURCE",
                    "collection source must reference a model".into(),
                    owner.relative_path.clone(),
                    Some(owner.identity.clone()),
                ));
            }
            if let Some(template) = node.get("itemTemplate") {
                if template
                    .get("id")
                    .and_then(Value::as_str)
                    .is_none_or(str::is_empty)
                    || template
                        .get("name")
                        .and_then(Value::as_str)
                        .is_none_or(|name| name.trim().is_empty())
                    || !template.get("children").is_some_and(Value::is_array)
                {
                    diagnostics.push(diagnostic(
                        "INVALID_COLLECTION_TEMPLATE",
                        "collection item template requires an ID, name, and children".into(),
                        owner.relative_path.clone(),
                        Some(owner.identity.clone()),
                    ));
                } else {
                    inspect_composition_nodes(
                        owner,
                        std::slice::from_ref(template),
                        resources,
                        local_ids,
                        diagnostics,
                    );
                }
            }
        }
    }
}

fn action_lacks_error_handling(action: &Value) -> bool {
    match action {
        Value::Array(items) => items.iter().any(action_lacks_error_handling),
        Value::Object(object) => {
            let kind = object
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let is_async_without_error =
                matches!(kind, "request" | "submit") && object.get("onError").is_none();
            is_async_without_error
                || ["action", "then", "else", "steps", "branches"]
                    .into_iter()
                    .any(|key| object.get(key).is_some_and(action_lacks_error_handling))
        }
        _ => false,
    }
}

fn page_has_error_state(resource: &VaultResource) -> bool {
    resource
        .value
        .get("states")
        .and_then(Value::as_array)
        .is_some_and(|states| {
            states.iter().any(|state| {
                let name = state
                    .as_str()
                    .or_else(|| state.get("name").and_then(Value::as_str))
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                matches!(name.as_str(), "error" | "failed" | "failure")
            })
        })
}

fn inspect_declarative_action(
    owner: &VaultResource,
    action: &Value,
    diagnostics: &mut Vec<VaultDiagnostic>,
) {
    const ACTIONS: &[&str] = &[
        "navigate", "open", "close", "submit", "request", "setState", "toggle", "validate",
        "notify", "branch", "sequence", "external",
    ];
    match action {
        Value::Array(items) => {
            for item in items {
                inspect_declarative_action(owner, item, diagnostics);
            }
        }
        Value::Object(object) => {
            if let Some(kind) = object.get("type").and_then(Value::as_str)
                && !ACTIONS.contains(&kind)
            {
                diagnostics.push(diagnostic(
                    "UNSUPPORTED_ACTION",
                    format!("action type '{kind}' is not in the declarative action vocabulary"),
                    owner.relative_path.clone(),
                    Some(owner.identity.clone()),
                ));
            }
            for key in ["action", "then", "else", "steps", "branches"] {
                if let Some(nested) = object.get(key) {
                    inspect_declarative_action(owner, nested, diagnostics);
                }
            }
        }
        _ => {}
    }
}

fn collect_json_files(
    root: &Path,
    directory: &Path,
    output: &mut Vec<(PathBuf, String)>,
    diagnostics: &mut Vec<VaultDiagnostic>,
) -> Result<(), AppError> {
    let entries = fs::read_dir(directory).map_err(|err| AppError::Infrastructure {
        code: "VAULT_READ_ERROR",
        message: format!("failed to read vault directory: {err}"),
    })?;
    for entry in entries {
        let entry = entry.map_err(|err| AppError::Infrastructure {
            code: "VAULT_READ_ERROR",
            message: format!("failed to inspect vault entry: {err}"),
        })?;
        let file_type = entry.file_type().map_err(|err| AppError::Infrastructure {
            code: "VAULT_READ_ERROR",
            message: format!("failed to inspect vault entry type: {err}"),
        })?;
        let name = entry.file_name();
        if name == ".graphite" || name.to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        if file_type.is_symlink() {
            let relative_path = path
                .strip_prefix(root)
                .ok()
                .and_then(Path::to_str)
                .unwrap_or_default()
                .replace('\\', "/");
            match path.canonicalize() {
                Ok(target) if !target.starts_with(root) => diagnostics.push(diagnostic(
                    "PATH_TRAVERSAL_BLOCKED",
                    "symbolic link escapes the selected vault and was not followed".into(),
                    relative_path,
                    None,
                )),
                Ok(_) => diagnostics.push(diagnostic(
                    "SYMLINK_NOT_DISCOVERED",
                    "symbolic links are not resource files and were not followed".into(),
                    relative_path,
                    None,
                )),
                Err(err) => diagnostics.push(diagnostic(
                    "SYMLINK_INVALID",
                    format!("symbolic link target is unavailable: {err}"),
                    relative_path,
                    None,
                )),
            }
            continue;
        }
        if file_type.is_dir() {
            collect_json_files(root, &path, output, diagnostics)?;
        } else if file_type.is_file()
            && path != root.join(BOARD_FILE)
            && path != root.join(MANIFEST_FILE)
            && path
                .extension()
                .is_some_and(|extension| extension == "json" || extension == "md")
        {
            let canonical = path
                .canonicalize()
                .map_err(|err| AppError::Infrastructure {
                    code: "VAULT_READ_ERROR",
                    message: format!("failed to resolve resource path: {err}"),
                })?;
            if !canonical.starts_with(root) {
                continue;
            }
            let relative = canonical
                .strip_prefix(root)
                .ok()
                .and_then(Path::to_str)
                .unwrap_or_default()
                .replace('\\', "/");
            if path.extension().is_some_and(|extension| extension == "md")
                && !is_markdown_doc_relative_path(&relative)
            {
                continue;
            }
            output.push((canonical, relative));
        }
    }
    Ok(())
}

fn index_value(
    value: &Value,
    relative_path: &str,
    fingerprint: &str,
    collection: Option<(&str, usize)>,
    resources: &mut BTreeMap<String, VaultResource>,
    diagnostics: &mut Vec<VaultDiagnostic>,
) {
    let Some(object) = value.as_object() else {
        if collection.is_some() {
            diagnostics.push(diagnostic(
                "INVALID_RESOURCE",
                "collection member must be a resource object".into(),
                relative_path.into(),
                None,
            ));
        }
        return;
    };
    if object.get("kind").and_then(Value::as_str) == Some("collection") {
        let collection_id = object.get("id").and_then(Value::as_str);
        let collection_name = object.get("name").and_then(Value::as_str);
        let members = object.get("resources").and_then(Value::as_array);
        if !collection_id.is_some_and(|id| is_resource_identity(&format!("collection:{id}")))
            || !collection_name.is_some_and(|name| !name.trim().is_empty() && name.len() <= 120)
            || members.is_none()
        {
            diagnostics.push(diagnostic(
                "INVALID_RESOURCE",
                "collection must have a valid id, non-empty name, and resources array".into(),
                relative_path.into(),
                collection_id.map(|id| format!("collection:{id}")),
            ));
            return;
        }
        if collection.is_some() {
            diagnostics.push(diagnostic(
                "INVALID_RESOURCE",
                "nested collection envelopes are not supported".into(),
                relative_path.into(),
                collection_id.map(|id| format!("collection:{id}")),
            ));
            return;
        }
        for (position, member) in members.into_iter().flatten().enumerate() {
            index_value(
                member,
                relative_path,
                fingerprint,
                collection_id.map(|id| (id, position)),
                resources,
                diagnostics,
            );
        }
        return;
    }
    let Some(kind) = object.get("kind").and_then(Value::as_str) else {
        if object.contains_key("kind") || collection.is_some() {
            diagnostics.push(diagnostic(
                "INVALID_RESOURCE",
                "resource must have a valid string kind".into(),
                relative_path.into(),
                None,
            ));
        }
        return;
    };
    let Some(id) = object.get("id").and_then(Value::as_str) else {
        diagnostics.push(diagnostic(
            "INVALID_RESOURCE",
            "resource must have a stable string id".into(),
            relative_path.into(),
            None,
        ));
        return;
    };
    let Some(name) = object.get("name").and_then(Value::as_str) else {
        diagnostics.push(diagnostic(
            "INVALID_RESOURCE",
            "resource must have a string name".into(),
            relative_path.into(),
            Some(format!("{kind}:{id}")),
        ));
        return;
    };
    if !is_resource_identity(&format!("{kind}:{id}")) || name.trim().is_empty() || name.len() > 120
    {
        diagnostics.push(diagnostic(
            "INVALID_RESOURCE",
            "resource kind/id or display name does not match the v1 envelope schema".into(),
            relative_path.into(),
            Some(format!("{kind}:{id}")),
        ));
        return;
    }
    let identity = format!("{kind}:{id}");
    let mut references = BTreeSet::new();
    extract_references(value, &mut references);
    if kind == "tokenCollection"
        && let Some(tokens) = object.get("tokens").and_then(Value::as_object)
    {
        for (token_id, token) in tokens {
            let token_identity = format!("token:{token_id}");
            let mut token_refs = BTreeSet::new();
            extract_references(token, &mut token_refs);
            insert_resource(
                VaultResource {
                    identity: token_identity,
                    kind: "token".into(),
                    id: token_id.clone(),
                    name: token_id.clone(),
                    relative_path: format!("{relative_path}#tokens[{token_id}]"),
                    value: token.clone(),
                    references: token_refs.into_iter().collect(),
                    fingerprint: fingerprint.to_owned(),
                    stale: false,
                },
                resources,
                diagnostics,
            );
        }
    }
    let mut resource_path = relative_path.to_string();
    if let Some((collection_id, position)) = collection {
        resource_path = format!("{relative_path}#{collection_id}[{position}]");
    }
    insert_resource(
        VaultResource {
            identity: identity.clone(),
            kind: kind.into(),
            id: id.into(),
            name: name.into(),
            relative_path: resource_path,
            value: value.clone(),
            references: references.into_iter().collect(),
            fingerprint: fingerprint.to_owned(),
            stale: false,
        },
        resources,
        diagnostics,
    );
    if !matches!(
        kind,
        "page"
            | "module"
            | "layout"
            | "section"
            | "component"
            | "instance"
            | "token"
            | "tokenCollection"
            | "theme"
            | "asset"
            | "model"
            | "endpoint"
            | "requirement"
            | "flow"
            | "relationship"
            | "documentation"
            | "data"
            | "state"
    ) {
        diagnostics.push(diagnostic(
            "UNSUPPORTED_RESOURCE_KIND",
            format!("resource kind '{kind}' is indexed read-only"),
            relative_path.into(),
            Some(identity.clone()),
        ));
    }
}

fn insert_resource(
    resource: VaultResource,
    resources: &mut BTreeMap<String, VaultResource>,
    diagnostics: &mut Vec<VaultDiagnostic>,
) {
    let identity = resource.identity.clone();
    if resources.contains_key(&identity) {
        diagnostics.push(diagnostic(
            "DUPLICATE_RESOURCE_ID",
            format!("duplicate resource identity '{identity}'"),
            resource.relative_path.clone(),
            Some(identity.clone()),
        ));
        return;
    }
    resources.insert(identity, resource);
}

fn extract_references(value: &Value, references: &mut BTreeSet<String>) {
    match value {
        Value::Array(values) => values
            .iter()
            .for_each(|value| extract_references(value, references)),
        Value::Object(object) => {
            if !object.contains_key("name")
                && let (Some(kind), Some(id)) = (
                    object.get("kind").and_then(Value::as_str),
                    object.get("id").and_then(Value::as_str),
                )
            {
                references.insert(format!("{kind}:{id}"));
            }
            object
                .values()
                .for_each(|value| extract_references(value, references));
        }
        _ => {}
    }
}

fn diagnostic(
    code: &str,
    message: String,
    relative_path: String,
    resource_identity: Option<String>,
) -> VaultDiagnostic {
    VaultDiagnostic {
        code: code.into(),
        message,
        relative_path,
        resource_identity,
        recovery_id: None,
    }
}

fn is_spec_path(path: &str) -> bool {
    let normalized = path.replace('\\', "/");
    normalized != ".graphite"
        && !normalized.starts_with(".graphite/")
        && !normalized
            .split('/')
            .any(|segment| segment.starts_with('.'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Instant;

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "graphite_vault_{label}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn copy_directory_tree(source: &Path, destination: &Path) -> std::io::Result<()> {
        fs::create_dir_all(destination)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            let entry_type = entry.file_type()?;
            let target = destination.join(entry.file_name());
            if entry_type.is_dir() {
                copy_directory_tree(&entry.path(), &target)?;
            } else if entry_type.is_file() {
                fs::copy(entry.path(), target)?;
            }
        }
        Ok(())
    }

    #[test]
    fn opens_representative_sample_vault_from_ordinary_files() {
        let source =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/blueprint-vault");
        let root = temp_dir("sample_open");
        copy_directory_tree(&source, &root).unwrap();
        let editor_state = root.join(".graphite");
        if editor_state.exists() {
            fs::remove_dir_all(editor_state).unwrap();
        }
        let service = VaultService::default();
        let snapshot = service.open_vault(&root).unwrap();
        assert_eq!(snapshot.entry.as_deref(), Some("page:landing"));
        assert_eq!(snapshot.resources.len(), 37);
        assert!(
            snapshot
                .resources
                .iter()
                .any(|resource| { resource.identity == "relationship:landing-opens-search" })
        );
        assert!(snapshot.resources.iter().all(|resource| !resource.stale));
        assert!(
            snapshot.diagnostics.iter().all(|diagnostic| matches!(
                diagnostic.code.as_str(),
                "UNREACHABLE_PAGE" | "UNUSED_RESOURCE"
            )),
            "{:?}",
            snapshot.diagnostics
        );
        service.close_vault(&snapshot.handle).unwrap();
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn copied_vault_rebuilds_resources_and_graph_after_editor_state_is_removed() {
        let source =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/blueprint-vault");
        let root = temp_dir("portable_copy");
        copy_directory_tree(&source, &root).unwrap();
        let service = VaultService::default();
        let first = service.open_vault(&root).unwrap();
        let expected: BTreeMap<_, _> = first
            .resources
            .iter()
            .map(|resource| (resource.identity.clone(), resource.references.clone()))
            .collect();
        assert_eq!(expected.len(), 37);

        service
            .save_layout(
                &first.handle,
                VaultCanvasLayout {
                    version: 1,
                    positions: BTreeMap::from([(
                        "page:landing".into(),
                        VaultNodePosition { x: 420.0, y: 210.0 },
                    )]),
                    saved_views: Vec::new(),
                    visual_groups: Vec::new(),
                },
            )
            .unwrap();
        service.close_vault(&first.handle).unwrap();
        fs::remove_dir_all(root.join(".graphite")).unwrap();

        let rebuilt = service.open_vault(&root).unwrap();
        let actual: BTreeMap<_, _> = rebuilt
            .resources
            .iter()
            .map(|resource| (resource.identity.clone(), resource.references.clone()))
            .collect();
        assert_eq!(actual, expected);
        assert!(!rebuilt.reverse_references.is_empty());
        assert!(
            rebuilt
                .resources
                .iter()
                .any(|resource| resource.identity == "relationship:landing-opens-search")
        );
        let layout = service.read_layout(&rebuilt.handle).unwrap();
        assert!(layout.positions.is_empty());
        service.close_vault(&rebuilt.handle).unwrap();
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn directory_rename_reconciles_moved_resources_by_identity() {
        let root = temp_dir("directory_rename");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        let original_directory = root.join("resources/pages");
        fs::create_dir_all(&original_directory).unwrap();
        fs::write(
            original_directory.join("home.json"),
            br#"{"kind":"page","id":"home","name":"Home","states":["default"]}"#,
        )
        .unwrap();
        let (previous_resources, previous_diagnostics) = scan_vault(&root).unwrap();
        fs::rename(&original_directory, root.join("resources/screens")).unwrap();

        let (resources, diagnostics) = scan_changed_files(
            &root,
            &BTreeSet::from(["resources/pages".to_owned()]),
            &previous_resources,
            &previous_diagnostics,
        )
        .unwrap();
        let moved = resources.get("page:home").unwrap();
        assert_eq!(moved.relative_path, "resources/screens/home.json");
        assert!(diagnostics.iter().all(|diagnostic| {
            diagnostic.resource_identity.as_deref() != Some("page:home")
                || !matches!(
                    diagnostic.code.as_str(),
                    "STALE_RESOURCE" | "RESOURCE_READ_ERROR" | "INVALID_JSON"
                )
        }));
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(windows)]
    fn process_working_set_bytes() -> Option<usize> {
        use std::ffi::c_void;

        #[repr(C)]
        struct ProcessMemoryCounters {
            cb: u32,
            page_fault_count: u32,
            peak_working_set_size: usize,
            working_set_size: usize,
            quota_peak_paged_pool_usage: usize,
            quota_paged_pool_usage: usize,
            quota_peak_non_paged_pool_usage: usize,
            quota_non_paged_pool_usage: usize,
            pagefile_usage: usize,
            peak_pagefile_usage: usize,
        }

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut c_void;
        }
        #[link(name = "psapi")]
        unsafe extern "system" {
            fn GetProcessMemoryInfo(
                process: *mut c_void,
                counters: *mut ProcessMemoryCounters,
                size: u32,
            ) -> i32;
        }

        let mut counters = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            page_fault_count: 0,
            peak_working_set_size: 0,
            working_set_size: 0,
            quota_peak_paged_pool_usage: 0,
            quota_paged_pool_usage: 0,
            quota_peak_non_paged_pool_usage: 0,
            quota_non_paged_pool_usage: 0,
            pagefile_usage: 0,
            peak_pagefile_usage: 0,
        };
        // SAFETY: the process handle is the current process and the structure matches the Windows API layout.
        let structure_size = counters.cb;
        let success =
            unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, structure_size) };
        (success != 0).then_some(counters.working_set_size)
    }

    fn manifest() -> VaultManifest {
        VaultManifest {
            format: MANIFEST_FORMAT.into(),
            version: 1,
            id: "sample".into(),
            name: "Sample".into(),
            description: None,
            platforms: Vec::new(),
            entry: None,
        }
    }

    #[test]
    fn initializes_only_missing_manifest_and_indexes_typed_references() {
        let root = temp_dir("create");
        fs::write(root.join("page.json"), r#"{"kind":"page","id":"home","name":"Home","action":{"target":{"kind":"page","id":"next"}}}"#).unwrap();
        fs::write(
            root.join("next.json"),
            r#"{"kind":"page","id":"next","name":"Next"}"#,
        )
        .unwrap();
        let service = VaultService::default();
        let preview = service.preview_initialization(&root, manifest()).unwrap();
        assert_eq!(preview.files_to_create, [MANIFEST_FILE]);
        assert!(preview.existing_files.is_empty());
        let snapshot = service.initialize_vault(&root, manifest()).unwrap();
        assert_eq!(snapshot.resources.len(), 2);
        assert_eq!(
            service
                .read_resource(&snapshot.handle, "page:home")
                .unwrap()
                .references,
            ["page:next"]
        );
        assert!(service.initialize_vault(&root, manifest()).is_err());
        service.close_vault(&snapshot.handle).unwrap();
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn creates_resources_at_generated_contained_paths_without_overwrite() {
        let root = temp_dir("resource_create");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        let created = service
            .create_resource(
                &opened.handle,
                serde_json::json!({
                    "kind": "page", "id": "settings", "name": "Settings", "children": []
                }),
            )
            .unwrap();
        assert_eq!(created.identity, "page:settings");
        assert!(root.join("resources/page/settings.json").is_file());
        assert!(
            created
                .snapshot
                .resources
                .iter()
                .any(|resource| resource.identity == "page:settings")
        );
        let duplicate = service.create_resource(
            &opened.handle,
            serde_json::json!({
                "kind": "page", "id": "settings", "name": "Overwrite", "children": []
            }),
        );
        assert!(duplicate.is_err());
        let traversal = service.create_resource(
            &opened.handle,
            serde_json::json!({
                "kind": "page", "id": "../outside", "name": "Escape"
            }),
        );
        assert!(traversal.is_err());
        assert!(!root.parent().unwrap().join("outside.json").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn board_is_shared_versioned_and_preserves_unknown_fields_and_missing_resources() {
        let root = temp_dir("shared_board");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        let initial = service.read_board(&opened.handle).unwrap();
        assert!(initial.from_legacy);
        assert!(!root.join(BOARD_FILE).exists());
        let board: VaultBoard = serde_json::from_value(serde_json::json!({
            "version":1, "future":{"kept":true},
            "positions":{"page:missing":{"x":120,"y":80,"futurePosition":4}},
            "frames":[{"id":"main","name":"Main","x":0,"y":0,"width":500,"height":400,"futureFrame":true}]
        })).unwrap();
        let saved = service
            .save_board(&opened.handle, board, initial.fingerprint)
            .unwrap();
        assert!(saved.conflict.is_none());
        let reread = service.read_board(&opened.handle).unwrap();
        assert_eq!(reread.board.extra["future"]["kept"], true);
        assert_eq!(
            reread.board.positions["page:missing"].extra["futurePosition"],
            4
        );
        assert_eq!(reread.board.frames[0].extra["futureFrame"], true);
        assert!(
            !service
                .snapshot()
                .unwrap()
                .resources
                .iter()
                .any(|item| item.identity == "board:layout")
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn board_imports_legacy_groups_without_writing_and_uses_first_membership() {
        let root = temp_dir("legacy_board");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        for id in ["one", "two"] {
            service
                .create_resource(
                    &opened.handle,
                    serde_json::json!({"kind":"page","id":id,"name":id}),
                )
                .unwrap();
        }
        service
            .save_layout(
                &opened.handle,
                VaultCanvasLayout {
                    version: 1,
                    positions: BTreeMap::from([
                        ("page:one".into(), VaultNodePosition { x: 100.0, y: 50.0 }),
                        ("page:two".into(), VaultNodePosition { x: 500.0, y: 100.0 }),
                    ]),
                    saved_views: Vec::new(),
                    visual_groups: vec![
                        VaultVisualGroup {
                            id: "first".into(),
                            name: "First".into(),
                            members: vec!["page:one".into(), "page:two".into()],
                        },
                        VaultVisualGroup {
                            id: "second".into(),
                            name: "Second".into(),
                            members: vec!["page:two".into(), "page:one".into()],
                        },
                    ],
                },
            )
            .unwrap();
        let legacy_path = root.join(".graphite/layouts/default.json");
        let before = fs::read(&legacy_path).unwrap();
        let loaded = service.read_board(&opened.handle).unwrap();
        assert!(loaded.from_legacy);
        assert_eq!(loaded.board.frames.len(), 2);
        assert_eq!(
            loaded.board.positions["page:two"]
                .parent_frame_id
                .as_deref(),
            Some("first")
        );
        assert!(!root.join(BOARD_FILE).exists());
        service
            .save_board(&opened.handle, loaded.board, loaded.fingerprint)
            .unwrap();
        assert_eq!(fs::read(legacy_path).unwrap(), before);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn board_conflicts_preserve_external_content_and_allow_checked_merge() {
        let root = temp_dir("board_conflict");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        let baseline = service.read_board(&opened.handle).unwrap();
        let external = br#"{"version":1,"positions":{},"frames":[],"external":true}"#;
        fs::write(root.join(BOARD_FILE), external).unwrap();
        let result = service
            .save_board(&opened.handle, baseline.board, baseline.fingerprint)
            .unwrap();
        let conflict = result.conflict.unwrap();
        assert_eq!(fs::read(root.join(BOARD_FILE)).unwrap(), external);
        let review = service
            .inspect_conflict(&opened.handle, &conflict.id)
            .unwrap();
        assert!(review.external_content.contains("external"));
        let resolved = service
            .resolve_conflict(
                &opened.handle,
                &conflict.id,
                "merge",
                Some(serde_json::json!({
                    "version":1,"positions":{"page:later":{"x":1,"y":2}},"frames":[],"external":true
                })),
            )
            .unwrap();
        assert!(resolved.conflict.is_none());
        let board = service.read_board(&opened.handle).unwrap().board;
        assert_eq!(board.extra["external"], true);
        assert!(board.positions.contains_key("page:later"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn board_rejects_frame_cycles_and_invalid_json_is_not_a_resource() {
        let root = temp_dir("invalid_board");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        let invalid: VaultBoard = serde_json::from_value(serde_json::json!({"version":1,"positions":{},"frames":[
            {"id":"one","name":"One","x":0,"y":0,"width":100,"height":100,"parentFrameId":"two"},
            {"id":"two","name":"Two","x":0,"y":0,"width":100,"height":100,"parentFrameId":"one"}
        ]})).unwrap();
        assert!(service.save_board(&opened.handle, invalid, None).is_err());
        fs::write(root.join(BOARD_FILE), "{invalid").unwrap();
        assert!(service.read_board(&opened.handle).is_err());
        let (_, diagnostics) = scan_vault(&root).unwrap();
        assert!(
            !diagnostics
                .iter()
                .any(|item| item.relative_path == BOARD_FILE)
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn special_page_types_enforce_route_rules_and_exempt_unreachable_diagnostics() {
        let root = temp_dir("special_page_route_rules");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        let _home = service
            .create_resource(
                &opened.handle,
                serde_json::json!({
                    "kind": "page", "id": "home", "name": "Home", "route": "/"
                }),
            )
            .unwrap();

        // Standard pages reject wildcards.
        assert!(
            service
                .create_resource(
                    &opened.handle,
                    serde_json::json!({
                        "kind": "page", "id": "wild-std", "name": "Bad Wild", "route": "/*"
                    }),
                )
                .is_err()
        );

        // 404 (not-found) accepts wildcard fallback /* and rejects duplicate catch-all (*).
        let not_found = service
            .create_resource(
                &opened.handle,
                serde_json::json!({
                    "kind": "page",
                    "id": "not-found",
                    "name": "404 Not Found",
                    "presentation": "not-found",
                    "route": "/*"
                }),
            )
            .unwrap();
        assert!(
            !not_found
                .snapshot
                .diagnostics
                .iter()
                .any(|d| d.code == "UNREACHABLE_PAGE"
                    && d.resource_identity.as_deref() == Some("page:not-found"))
        );
        assert!(
            service
                .create_resource(
                    &opened.handle,
                    serde_json::json!({
                        "kind": "page",
                        "id": "not-found-2",
                        "name": "Duplicate Catch-all",
                        "presentation": "not-found",
                        "route": "*"
                    }),
                )
                .is_err()
        );

        // Redirect accepts prefixed wildcard /old/*.
        assert!(
            service
                .create_resource(
                    &opened.handle,
                    serde_json::json!({
                        "kind": "page",
                        "id": "legacy-redirect",
                        "name": "Legacy Redirect",
                        "presentation": "redirect",
                        "route": "/old/*"
                    }),
                )
                .is_ok()
        );

        // Loading page is route-free.
        assert!(
            service
                .create_resource(
                    &opened.handle,
                    serde_json::json!({
                        "kind": "page",
                        "id": "bad-loading",
                        "name": "Bad Loading",
                        "presentation": "loading",
                        "route": "/loading"
                    }),
                )
                .is_err()
        );
        let loading = service
            .create_resource(
                &opened.handle,
                serde_json::json!({
                    "kind": "page",
                    "id": "loading-shell",
                    "name": "Loading",
                    "presentation": "loading"
                }),
            )
            .unwrap();
        assert!(
            !loading
                .snapshot
                .diagnostics
                .iter()
                .any(|d| d.code == "UNREACHABLE_PAGE"
                    && d.resource_identity.as_deref() == Some("page:loading-shell"))
        );

        // Error page accepts optional route or route-free.
        assert!(
            service
                .create_resource(
                    &opened.handle,
                    serde_json::json!({
                        "kind": "page",
                        "id": "server-error",
                        "name": "Error 500",
                        "presentation": "error",
                        "route": "/500"
                    }),
                )
                .is_ok()
        );

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn page_route_edits_are_trimmed_optional_and_conflict_checked() {
        let root = temp_dir("page_route_edits");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        let first = service
            .create_resource(
                &opened.handle,
                serde_json::json!({
                    "kind":"page", "id":"first", "name":" First ", "route":" / "
                }),
            )
            .unwrap();
        let page = first
            .snapshot
            .resources
            .iter()
            .find(|item| item.identity == "page:first")
            .unwrap();
        assert_eq!(page.name, "First");
        assert_eq!(page.value["route"], "/");
        assert!(
            service
                .create_resource(
                    &opened.handle,
                    serde_json::json!({
                        "kind":"page", "id":"duplicate", "name":"Duplicate", "route":"/"
                    })
                )
                .is_err()
        );
        assert!(
            service
                .create_resource(
                    &opened.handle,
                    serde_json::json!({
                        "kind":"page", "id":"bad", "name":"Bad", "route":"not-absolute"
                    })
                )
                .is_err()
        );
        assert!(service.create_resource(&opened.handle, serde_json::json!({
            "kind":"page", "id":"bad-overlay", "name":"Bad overlay", "presentation":"overlay", "route":"/modal"
        })).is_err());
        let overlay = service
            .create_resource(
                &opened.handle,
                serde_json::json!({
                    "kind":"page", "id":"overlay", "name":"Overlay", "presentation":"overlay"
                }),
            )
            .unwrap();
        let overlay_page = overlay
            .snapshot
            .resources
            .iter()
            .find(|item| item.identity == "page:overlay")
            .unwrap();
        assert!(
            service
                .apply_resource_patch(
                    &opened.handle,
                    "page:overlay",
                    &overlay_page.fingerprint,
                    serde_json::json!({"route":"/"})
                )
                .is_err()
        );
        let second = service
            .create_resource(
                &opened.handle,
                serde_json::json!({
                    "kind":"page", "id":"second", "name":"Second", "route":"/second"
                }),
            )
            .unwrap();
        let page = second
            .snapshot
            .resources
            .iter()
            .find(|item| item.identity == "page:second")
            .unwrap();
        assert!(
            service
                .apply_resource_patch(
                    &opened.handle,
                    "page:second",
                    &page.fingerprint,
                    serde_json::json!({"route":" / "})
                )
                .is_err()
        );
        let result = service
            .apply_resource_patch(
                &opened.handle,
                "page:second",
                &page.fingerprint,
                serde_json::json!({"route":" "}),
            )
            .unwrap();
        assert_eq!(
            result
                .snapshot
                .resources
                .iter()
                .find(|item| item.identity == "page:second")
                .unwrap()
                .value["route"],
            ""
        );
        assert!(
            !result
                .snapshot
                .diagnostics
                .iter()
                .any(|item| item.code == "DUPLICATE_ROUTE")
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn externally_duplicated_routes_remain_editable_and_repairable() {
        let root = temp_dir("external_duplicate_routes");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("pages.json"),
            serde_json::json!({
                "kind":"collection", "id":"pages", "name":"Pages", "resources":[
                    {"kind":"page", "id":"one", "name":"One", "route":"/same"},
                    {"kind":"page", "id":"two", "name":"Two", "route":"/same"}
                ]
            })
            .to_string(),
        )
        .unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();
        assert!(
            opened
                .diagnostics
                .iter()
                .any(|item| item.code == "DUPLICATE_ROUTE")
        );
        let one = opened
            .resources
            .iter()
            .find(|item| item.identity == "page:one")
            .unwrap();
        let edited = service
            .apply_resource_patch(
                &opened.handle,
                "page:one",
                &one.fingerprint,
                serde_json::json!({"route":"/same", "purpose":"Existing duplicate"}),
            )
            .unwrap();
        let one = edited
            .snapshot
            .resources
            .iter()
            .find(|item| item.identity == "page:one")
            .unwrap();
        let repaired = service
            .apply_resource_patch(
                &opened.handle,
                "page:one",
                &one.fingerprint,
                serde_json::json!({"route":"/one"}),
            )
            .unwrap();
        assert!(
            !repaired
                .snapshot
                .diagnostics
                .iter()
                .any(|item| item.code == "DUPLICATE_ROUTE")
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn resource_creation_supports_safe_undo_redo_and_preserves_collisions() {
        let root = temp_dir("created_resource_history");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        let created = service
            .create_resource(
                &opened.handle,
                serde_json::json!({
                    "kind": "page", "id": "new-page", "name": "New page", "children": []
                }),
            )
            .unwrap();
        let path = root.join("resources/page/new-page.json");
        assert!(created.snapshot.can_undo);
        assert!(
            service
                .read_resource(&opened.handle, "page:new-page")
                .is_ok()
        );

        let undone = service.undo_resource_edit(&opened.handle).unwrap();
        assert!(undone.conflict.is_none());
        assert!(!path.exists());
        assert!(undone.snapshot.can_redo);
        assert!(
            service
                .read_resource(&opened.handle, "page:new-page")
                .is_err()
        );

        let redone = service.redo_resource_edit(&opened.handle).unwrap();
        assert!(redone.conflict.is_none());
        assert!(path.exists());
        assert!(
            service
                .read_resource(&opened.handle, "page:new-page")
                .is_ok()
        );
        service.undo_resource_edit(&opened.handle).unwrap();

        fs::write(
            &path,
            br#"{"kind":"page","id":"new-page","name":"External","children":[]}"#,
        )
        .unwrap();
        let conflict = service.redo_resource_edit(&opened.handle).unwrap();
        assert!(conflict.conflict.is_some());
        let preserved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(preserved["name"], "External");
        let recovery = root
            .join(
                conflict
                    .snapshot
                    .conflicts
                    .last()
                    .unwrap()
                    .recovery_directory
                    .clone(),
            )
            .join("intended.json");
        assert!(recovery.exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn session_read_ignores_missing_resources_without_rewriting_saved_state() {
        let root = temp_dir("session_stale_resources");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        service.create_resource(&opened.handle, serde_json::json!({"kind":"page","id":"temporary","name":"Temporary","children":[]})).unwrap();
        let session = VaultSessionState {
            selected_identity: Some("page:temporary".into()),
            open_tabs: vec!["page:temporary".into()],
            resource_viewports: BTreeMap::from([(
                "page:temporary".into(),
                VaultResourceViewport {
                    zoom: 1.0,
                    pan_x: 10.0,
                    pan_y: 20.0,
                },
            )]),
            ..VaultSessionState::default()
        };
        service.save_session(&opened.handle, session).unwrap();
        let path = root.join(".graphite/sessions/local.json");
        let before = fs::read(&path).unwrap();
        service.undo_resource_edit(&opened.handle).unwrap();
        let restored = service.read_session(&opened.handle).unwrap();
        assert!(restored.persisted);
        assert!(restored.selected_identity.is_none());
        assert!(restored.open_tabs.is_empty());
        assert!(restored.resource_viewports.is_empty());
        assert_eq!(fs::read(path).unwrap(), before);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn collection_template_diagnostics_cover_nested_ids_and_source_kind() {
        let root = temp_dir("collection_template_diagnostics");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        let created = service.create_resource(&opened.handle, serde_json::json!({"kind":"page","id":"home","name":"Home","children":[{"id":"feed","type":"collection","source":{"kind":"endpoint","id":"posts"},"itemTemplate":{"id":"item","name":"Item","children":[{"id":"feed","type":"heading"}]}}]})).unwrap();
        assert!(
            created
                .snapshot
                .diagnostics
                .iter()
                .any(|item| item.code == "INVALID_COLLECTION_SOURCE")
        );
        assert!(
            created
                .snapshot
                .diagnostics
                .iter()
                .any(|item| item.code == "DUPLICATE_NESTED_ID")
        );
        let source = service.read_resource(&opened.handle, "page:home").unwrap();
        let fixed = service.apply_resource_patch(&opened.handle, "page:home", &source.fingerprint, serde_json::json!({"children":[{"id":"feed","type":"collection","itemTemplate":{"id":"item","name":"Item","children":[{"id":"title","type":"heading"}]}}]})).unwrap();
        assert!(
            !fixed
                .snapshot
                .diagnostics
                .iter()
                .any(|item| item.code == "INVALID_COLLECTION_SOURCE"
                    || item.code == "DUPLICATE_NESTED_ID")
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn first_page_sets_entry_as_recoverable_history_and_preserves_manifest_extensions() {
        let root = temp_dir("first_page_entry");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        let manifest_path = root.join(MANIFEST_FILE);
        let mut value: Value = serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        value["extension"] = serde_json::json!({"keep": true});
        fs::write(&manifest_path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
        let overlay = service.create_resource(&opened.handle, serde_json::json!({"kind":"page","id":"modal","name":"Modal","presentation":"overlay","children":[]})).unwrap();
        assert!(overlay.snapshot.entry.is_none());
        let page = service
            .create_resource(
                &opened.handle,
                serde_json::json!({"kind":"page","id":"first","name":"First","children":[]}),
            )
            .unwrap();
        assert_eq!(page.staged_operation.unwrap().status, "complete");
        assert_eq!(page.snapshot.entry.as_deref(), Some("page:first"));
        let saved: Value = serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        assert_eq!(saved["extension"]["keep"], true);
        let undone = service.undo_resource_edit(&opened.handle).unwrap();
        assert!(undone.snapshot.entry.is_none());
        assert!(!root.join("resources/page/first.json").exists());
        let redone = service.redo_resource_edit(&opened.handle).unwrap();
        assert_eq!(redone.snapshot.entry.as_deref(), Some("page:first"));
        assert!(root.join("resources/page/first.json").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn interrupted_first_page_recovers_manifest_after_reopen() {
        for resolution in ["finish", "restore"] {
            let root = temp_dir(&format!("first_page_recovery_{resolution}"));
            let service = VaultService::default();
            let opened = service.initialize_vault(&root, manifest()).unwrap();
            let result = service.apply_resource_changes_with_writer(&opened.handle, vec![], Some(serde_json::json!({"kind":"page","id":"first","name":"First","children":[]})), None, |_, _| Err(AppError::internal("injected manifest failure"))).unwrap();
            let operation = result.staged_operation.unwrap();
            assert_eq!(operation.status, "partial");
            assert_eq!(operation.failed_path.as_deref(), Some(MANIFEST_FILE));
            assert!(result.snapshot.entry.is_none());
            service.close_vault(&opened.handle).unwrap();
            let reopened = service.open_vault(&root).unwrap();
            let recovered = service
                .resolve_staged_operation(&reopened.handle, &operation.id, resolution)
                .unwrap();
            assert_eq!(
                recovered.snapshot.entry.as_deref(),
                if resolution == "finish" {
                    Some("page:first")
                } else {
                    None
                }
            );
            assert_eq!(
                root.join("resources/page/first.json").exists(),
                resolution == "finish"
            );
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn component_extraction_stages_source_definition_and_board_as_one_edit() {
        let root = temp_dir("component_extract");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        service.create_resource(&opened.handle, serde_json::json!({"kind":"page","id":"source","name":"Source","children":[{"id":"group","type":"group","children":[{"id":"label","type":"text"}]}]})).unwrap();
        let source = service
            .read_resource(&opened.handle, "page:source")
            .unwrap();
        let component = serde_json::json!({"kind":"component","id":"group","name":"Group","children":[{"id":"group","type":"group","children":[{"id":"label","type":"text"}]}]});
        let patch = VaultResourcePatch {
            identity: source.identity,
            expected_fingerprint: source.fingerprint,
            patch: serde_json::json!({"children":[{"id":"instance","component":{"kind":"component","id":"group"},"props":{}}]}),
        };
        let mut board = service.read_board(&opened.handle).unwrap().board;
        board.positions.insert(
            "component:group".into(),
            VaultBoardPosition {
                x: 350.0,
                y: 40.0,
                parent_frame_id: None,
                extra: BTreeMap::new(),
            },
        );
        let result = service
            .create_component_and_extract(&opened.handle, component, patch, board, None)
            .unwrap();
        assert_eq!(result.staged_operation.unwrap().status, "complete");
        assert_eq!(
            service
                .read_resource(&opened.handle, "page:source")
                .unwrap()
                .value["children"][0]["component"]["id"],
            "group"
        );
        assert_eq!(
            service
                .read_resource(&opened.handle, "component:group")
                .unwrap()
                .value["children"][0]["id"],
            "group"
        );
        service.undo_resource_edit(&opened.handle).unwrap();
        assert!(!root.join("resources/component/group.json").exists());
        assert_eq!(
            service
                .read_resource(&opened.handle, "page:source")
                .unwrap()
                .value["children"][0]["id"],
            "group"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn create_page_and_connect_validates_and_records_one_edit() {
        let root = temp_dir("create_page_and_connect");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        service.create_resource(&opened.handle, serde_json::json!({"kind":"page","id":"source","name":"Source","children":[{"id":"go","type":"button","name":"Go"}]})).unwrap();
        let source = service
            .read_resource(&opened.handle, "page:source")
            .unwrap();
        let target = serde_json::json!({"kind":"page","id":"target","name":"Target","children":[]});
        let patch = VaultResourcePatch {
            identity: source.identity,
            expected_fingerprint: source.fingerprint,
            patch: serde_json::json!({"children":[{"id":"go","type":"button","name":"Go","action":{"type":"navigate","target":{"kind":"page","id":"target"}}}]}),
        };
        let mut board = service.read_board(&opened.handle).unwrap().board;
        board.positions.insert(
            "page:target".into(),
            VaultBoardPosition {
                x: 20.0,
                y: 40.0,
                parent_frame_id: None,
                extra: BTreeMap::new(),
            },
        );
        let result = service
            .create_page_and_connect(&opened.handle, target, patch, board, None)
            .unwrap();
        assert_eq!(result.staged_operation.unwrap().status, "complete");
        let source = service
            .read_resource(&opened.handle, "page:source")
            .unwrap();
        assert_eq!(
            source.value["children"][0]["action"]["target"]["id"],
            "target"
        );
        assert_eq!(
            service.read_board(&opened.handle).unwrap().board.positions["page:target"].x,
            20.0
        );
        service.undo_resource_edit(&opened.handle).unwrap();
        assert!(!root.join("resources/page/target.json").exists());
        assert!(!root.join(BOARD_FILE).exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn staged_board_race_preserves_external_board_and_recovers_sources() {
        let root = temp_dir("staged_board_race");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        service
            .create_resource(
                &opened.handle,
                serde_json::json!({"kind":"page","id":"source","name":"Source","children":[]}),
            )
            .unwrap();
        let board: VaultBoard =
            serde_json::from_value(serde_json::json!({"version":1,"positions":{},"frames":[]}))
                .unwrap();
        let initial = service
            .save_board(&opened.handle, board.clone(), None)
            .unwrap()
            .board
            .unwrap();
        let source = service
            .read_resource(&opened.handle, "page:source")
            .unwrap();
        let patch = VaultResourcePatch {
            identity: source.identity,
            expected_fingerprint: source.fingerprint,
            patch: serde_json::json!({"name":"Changed"}),
        };
        let external = br#"{"version":1,"positions":{},"frames":[],"external":true}"#;
        let result = service
            .apply_resource_changes_with_writer(
                &opened.handle,
                vec![patch],
                Some(
                    serde_json::json!({"kind":"page","id":"target","name":"Target","children":[]}),
                ),
                Some((board, initial.fingerprint)),
                |path, bytes| {
                    if path.file_name().is_some_and(|name| name == "source.json") {
                        fs::write(root.join(BOARD_FILE), external).unwrap();
                    }
                    crate::storage::atomic::write_atomic(path, bytes)
                },
            )
            .unwrap();
        assert!(result.conflict.is_some());
        let operation = result.staged_operation.unwrap();
        assert_eq!(operation.status, "partial");
        assert_eq!(operation.failed_path.as_deref(), Some(BOARD_FILE));
        assert_eq!(fs::read(root.join(BOARD_FILE)).unwrap(), external);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn board_arrangement_uses_one_history_entry_and_checks_fingerprint() {
        for existing in [false, true] {
            let root = temp_dir(if existing {
                "arrange_existing_board"
            } else {
                "arrange_new_board"
            });
            let service = VaultService::default();
            let opened = service.initialize_vault(&root, manifest()).unwrap();
            let initial: VaultBoard = serde_json::from_value(serde_json::json!({
                "version": 1, "positions": {}, "frames": [], "extension": true
            }))
            .unwrap();
            let fingerprint = if existing {
                service
                    .save_board(&opened.handle, initial.clone(), None)
                    .unwrap()
                    .board
                    .unwrap()
                    .fingerprint
            } else {
                None
            };
            let mut arranged = initial;
            arranged.positions.insert(
                "page:home".into(),
                VaultBoardPosition {
                    x: 54.0,
                    y: 112.0,
                    parent_frame_id: None,
                    extra: BTreeMap::new(),
                },
            );
            let result = service
                .commit_board_arrangement(&opened.handle, arranged.clone(), fingerprint.clone())
                .unwrap();
            let operation = result.staged_operation.unwrap();
            assert_eq!(operation.status, "complete");
            assert_eq!(operation.applied_paths, [BOARD_FILE]);
            let saved = fs::read(root.join(BOARD_FILE)).unwrap();
            let stale = service
                .commit_board_arrangement(&opened.handle, arranged, fingerprint)
                .unwrap();
            assert!(stale.conflict.is_some());
            assert_eq!(fs::read(root.join(BOARD_FILE)).unwrap(), saved);
            assert!(
                service
                    .undo_resource_edit(&opened.handle)
                    .unwrap()
                    .conflict
                    .is_none()
            );
            assert_eq!(root.join(BOARD_FILE).exists(), existing);
            assert!(
                service
                    .read_board(&opened.handle)
                    .unwrap()
                    .board
                    .positions
                    .is_empty()
            );
            assert!(
                service
                    .redo_resource_edit(&opened.handle)
                    .unwrap()
                    .conflict
                    .is_none()
            );
            assert_eq!(fs::read(root.join(BOARD_FILE)).unwrap(), saved);
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn staged_board_is_last_and_undoes_with_resources() {
        for existing in [false, true] {
            let root = temp_dir(if existing {
                "staged_existing_board"
            } else {
                "staged_new_board"
            });
            let service = VaultService::default();
            let opened = service.initialize_vault(&root, manifest()).unwrap();
            service.create_resource(&opened.handle, serde_json::json!({"kind":"page", "id":"source", "name":"Source", "children":[]})).unwrap();
            let initial = if existing {
                let board: VaultBoard = serde_json::from_value(serde_json::json!({"version":1, "positions":{}, "frames":[], "extension":{"keep":true}})).unwrap();
                service
                    .save_board(&opened.handle, board, None)
                    .unwrap()
                    .board
                    .unwrap()
            } else {
                service.read_board(&opened.handle).unwrap()
            };
            let mut board = initial.board.clone();
            board.positions.insert(
                "page:target".into(),
                VaultBoardPosition {
                    x: 120.0,
                    y: 80.0,
                    parent_frame_id: None,
                    extra: BTreeMap::new(),
                },
            );
            let source = service
                .read_resource(&opened.handle, "page:source")
                .unwrap();
            let patch = VaultResourcePatch {
                identity: source.identity,
                expected_fingerprint: source.fingerprint,
                patch: serde_json::json!({"name":"Changed"}),
            };
            let result = service.apply_resource_changes_with_writer(&opened.handle, vec![patch], Some(serde_json::json!({"kind":"page", "id":"target", "name":"Target", "children":[]})), Some((board, initial.fingerprint.clone())), |path, bytes| {
                if existing && path.file_name().is_some_and(|name| name == BOARD_FILE) { return Err(AppError::internal("injected board failure")); }
                crate::storage::atomic::write_atomic(path, bytes)
            }).unwrap();
            let operation = result.staged_operation.unwrap();
            if existing {
                assert_eq!(operation.status, "partial");
                assert_eq!(
                    operation.applied_paths,
                    ["resources/page/target.json", "resources/page/source.json"]
                );
                assert!(
                    !service
                        .read_board(&opened.handle)
                        .unwrap()
                        .board
                        .positions
                        .contains_key("page:target")
                );
                let result = service
                    .resolve_staged_operation(&opened.handle, &operation.id, "finish")
                    .unwrap();
                assert_eq!(result.staged_operation.unwrap().status, "complete");
            } else {
                assert_eq!(operation.status, "complete");
            }
            let saved = service.read_board(&opened.handle).unwrap();
            assert_eq!(saved.board.positions["page:target"].x, 120.0);
            if existing {
                assert_eq!(saved.board.extra["extension"]["keep"], true);
            }
            let undone = service.undo_resource_edit(&opened.handle).unwrap();
            assert!(undone.conflict.is_none());
            assert!(!root.join("resources/page/target.json").exists());
            assert_eq!(root.join(BOARD_FILE).exists(), existing);
            assert!(
                !service
                    .read_board(&opened.handle)
                    .unwrap()
                    .board
                    .positions
                    .contains_key("page:target")
            );
            let redone = service.redo_resource_edit(&opened.handle).unwrap();
            assert!(redone.conflict.is_none());
            assert_eq!(
                service.read_board(&opened.handle).unwrap().board.positions["page:target"].y,
                80.0
            );
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn staged_create_and_patch_undo_and_redo_as_one_history_entry() {
        let root = temp_dir("staged_group_history");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        service
            .create_resource(
                &opened.handle,
                serde_json::json!({"kind":"page", "id":"source", "name":"Source", "children":[]}),
            )
            .unwrap();
        let source = service
            .read_resource(&opened.handle, "page:source")
            .unwrap();
        let patch = VaultResourcePatch {
            identity: source.identity,
            expected_fingerprint: source.fingerprint,
            patch: serde_json::json!({"name":"Changed"}),
        };
        let result = service.apply_resource_changes_with_writer(&opened.handle, vec![patch], Some(serde_json::json!({"kind":"page", "id":"target", "name":"Target", "children":[]})), None, crate::storage::atomic::write_atomic).unwrap();
        assert_eq!(result.staged_operation.unwrap().status, "complete");
        let undone = service.undo_resource_edit(&opened.handle).unwrap();
        assert!(undone.conflict.is_none());
        assert!(!root.join("resources/page/target.json").exists());
        assert_eq!(
            service
                .read_resource(&opened.handle, "page:source")
                .unwrap()
                .name,
            "Source"
        );
        let redone = service.redo_resource_edit(&opened.handle).unwrap();
        assert!(redone.conflict.is_none());
        assert!(root.join("resources/page/target.json").exists());
        assert_eq!(
            service
                .read_resource(&opened.handle, "page:source")
                .unwrap()
                .name,
            "Changed"
        );

        let source_path = root.join("resources/page/source.json");
        let saved = fs::read(&source_path).unwrap();
        fs::write(
            &source_path,
            br#"{"kind":"page","id":"source","name":"External","children":[]}"#,
        )
        .unwrap();
        let conflict = service.undo_resource_edit(&opened.handle).unwrap();
        assert!(conflict.conflict.is_some());
        assert!(!conflict.snapshot.can_undo);
        assert!(root.join("resources/page/target.json").exists());
        let recovery = conflict
            .snapshot
            .diagnostics
            .iter()
            .find_map(|item| {
                (item.code == "STAGED_OPERATION_RECOVERY")
                    .then(|| item.recovery_id.clone())
                    .flatten()
            })
            .unwrap();
        fs::write(&source_path, saved).unwrap();
        let recovered = service
            .resolve_staged_operation(&opened.handle, &recovery, "restore")
            .unwrap();
        assert_eq!(recovered.staged_operation.unwrap().status, "restored");
        assert!(recovered.snapshot.can_redo);
        assert!(!root.join("resources/page/target.json").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn staged_writer_journals_create_before_patch_and_recovers_both_paths() {
        for resolution in ["finish", "restore"] {
            let root = temp_dir(&format!("staged_create_patch_{resolution}"));
            let service = VaultService::default();
            let opened = service.initialize_vault(&root, manifest()).unwrap();
            service.create_resource(&opened.handle, serde_json::json!({"kind":"page", "id":"source", "name":"Source", "children":[]})).unwrap();
            let source = service
                .read_resource(&opened.handle, "page:source")
                .unwrap();
            let patch = VaultResourcePatch {
                identity: source.identity,
                expected_fingerprint: source.fingerprint,
                patch: serde_json::json!({"name":"Changed"}),
            };
            let result = service.apply_resource_changes_with_writer(&opened.handle, vec![patch], Some(serde_json::json!({"kind":"page", "id":"target", "name":"Target", "children":[]})), None, |_, _| Err(AppError::internal("injected patch failure"))).unwrap();
            let operation = result.staged_operation.unwrap();
            assert_eq!(operation.status, "partial");
            assert_eq!(operation.applied_paths, ["resources/page/target.json"]);
            let review = service
                .inspect_staged_operation(&opened.handle, &operation.id, 0)
                .unwrap();
            assert_eq!(review.files[0].before_fingerprint, "absent");
            assert_eq!(review.files[1].path, "resources/page/source.json");
            service.close_vault(&opened.handle).unwrap();
            let reopened = service.open_vault(&root).unwrap();
            let recovered = service
                .resolve_staged_operation(&reopened.handle, &operation.id, resolution)
                .unwrap();
            assert_eq!(
                recovered.staged_operation.unwrap().status,
                if resolution == "finish" {
                    "complete"
                } else {
                    "restored"
                }
            );
            assert_eq!(
                root.join("resources/page/target.json").exists(),
                resolution == "finish"
            );
            assert_eq!(
                service
                    .read_resource(&reopened.handle, "page:source")
                    .unwrap()
                    .name,
                if resolution == "finish" {
                    "Changed"
                } else {
                    "Source"
                }
            );
            if resolution == "finish" {
                let undone = service.undo_resource_edit(&reopened.handle).unwrap();
                assert!(undone.conflict.is_none());
                assert!(!root.join("resources/page/target.json").exists());
                assert_eq!(
                    service
                        .read_resource(&reopened.handle, "page:source")
                        .unwrap()
                        .name,
                    "Source"
                );
            }
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn staged_new_file_recovery_finishes_restores_and_preserves_external_edits() {
        let root = temp_dir("staged_create_recovery");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        fs::create_dir_all(root.join("resources/page")).unwrap();
        let after = br#"{"kind":"page","id":"new","name":"New","children":[]}"#;
        let make_record = |id: &str| {
            let directory = root.join(".graphite/recovery/staged").join(id);
            fs::create_dir_all(directory.join("files")).unwrap();
            fs::write(directory.join("files/000.after"), after).unwrap();
            let record = serde_json::json!({
                "version": 1, "id": id, "status": "partial", "appliedPaths": [],
                "files": [{"path":"resources/page/new.json", "primaryIdentity":"page:new", "identities":["page:new"], "beforeFingerprint":"absent", "afterFingerprint":stable_fingerprint(after), "applied":false}]
            });
            write_staged_operation_record(&directory, &record).unwrap();
        };
        make_record("create-finish");
        let review = service
            .inspect_staged_operation(&opened.handle, "create-finish", 0)
            .unwrap();
        assert_eq!(review.files[0].before_fingerprint, "absent");
        let finished = service
            .resolve_staged_operation(&opened.handle, "create-finish", "finish")
            .unwrap();
        assert_eq!(finished.staged_operation.unwrap().status, "complete");
        assert_eq!(
            fs::read(root.join("resources/page/new.json")).unwrap(),
            after
        );

        make_record("create-restore");
        let restored = service
            .resolve_staged_operation(&opened.handle, "create-restore", "restore")
            .unwrap();
        assert_eq!(restored.staged_operation.unwrap().status, "restored");
        assert!(!root.join("resources/page/new.json").exists());

        make_record("create-conflict");
        fs::write(root.join("resources/page/new.json"), b"external").unwrap();
        let conflict = service
            .resolve_staged_operation(&opened.handle, "create-conflict", "finish")
            .unwrap();
        assert!(conflict.conflict.is_some());
        assert_eq!(
            fs::read(root.join("resources/page/new.json")).unwrap(),
            b"external"
        );
        make_record("restore-conflict");
        let conflict = service
            .resolve_staged_operation(&opened.handle, "restore-conflict", "restore")
            .unwrap();
        assert!(conflict.conflict.is_some());
        assert_eq!(
            fs::read(root.join("resources/page/new.json")).unwrap(),
            b"external"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn batch_resource_patches_journal_complete_multi_file_edits() {
        let root = temp_dir("batch_resource_patches");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        for id in ["first", "second"] {
            service
                .create_resource(
                    &opened.handle,
                    serde_json::json!({
                        "kind": "page", "id": id, "name": id, "children": [], "extension": {"keep": true}
                    }),
                )
                .unwrap();
        }
        let patches = ["first", "second"]
            .into_iter()
            .map(|id| {
                let resource = service
                    .read_resource(&opened.handle, &format!("page:{id}"))
                    .unwrap();
                VaultResourcePatch {
                    identity: resource.identity,
                    expected_fingerprint: resource.fingerprint,
                    patch: serde_json::json!({"name": format!("{id} updated")}),
                }
            })
            .collect();
        let result = service
            .apply_resource_patches(&opened.handle, patches)
            .unwrap();
        let operation = result.staged_operation.unwrap();
        assert_eq!(operation.status, "complete");
        assert_eq!(operation.applied_paths.len(), 2);
        assert!(
            root.join(&operation.recovery_directory)
                .join("operation.json")
                .exists()
        );
        for id in ["first", "second"] {
            let value: Value = serde_json::from_slice(
                &fs::read(root.join(format!("resources/page/{id}.json"))).unwrap(),
            )
            .unwrap();
            assert_eq!(value["name"], format!("{id} updated"));
            assert_eq!(value["extension"]["keep"], true);
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn resource_deletion_removes_collection_member_and_preserves_siblings() {
        let root = temp_dir("delete_collection_member");
        let service = VaultService::default();
        let initialized = service.initialize_vault(&root, manifest()).unwrap();
        let path = root.join("components/components.collection.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            serde_json::to_vec_pretty(&serde_json::json!({
                "kind": "collection", "id": "components", "name": "Components", "extension": true,
                "resources": [
                    {"kind": "component", "id": "remove-me", "name": "Remove me", "children": []},
                    {"kind": "component", "id": "keep-me", "name": "Keep me", "children": []}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        service.close_vault(&initialized.handle).unwrap();
        let opened = service.open_vault(&root).unwrap();
        let resource = service
            .read_resource(&opened.handle, "component:remove-me")
            .unwrap();
        let snapshot = service
            .delete_resource(&opened.handle, &resource.identity, &resource.fingerprint)
            .unwrap();
        assert!(
            !snapshot
                .resources
                .iter()
                .any(|item| item.identity == "component:remove-me")
        );
        assert!(
            snapshot
                .resources
                .iter()
                .any(|item| item.identity == "component:keep-me")
        );
        let collection: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(collection["extension"], true);
        assert_eq!(collection["resources"].as_array().unwrap().len(), 1);
        assert_eq!(collection["resources"][0]["id"], "keep-me");

        let restored = service.undo_resource_edit(&opened.handle).unwrap();
        assert!(restored.conflict.is_none());
        let collection: Value = serde_json::from_slice(
            &fs::read(root.join("components/components.collection.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(collection["resources"].as_array().unwrap().len(), 2);
        assert_eq!(collection["resources"][0]["id"], "remove-me");

        let removed = service.redo_resource_edit(&opened.handle).unwrap();
        assert!(removed.conflict.is_none());
        let collection: Value = serde_json::from_slice(
            &fs::read(root.join("components/components.collection.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(collection["resources"].as_array().unwrap().len(), 1);
        assert_eq!(collection["resources"][0]["id"], "keep-me");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn standalone_resource_deletion_supports_safe_undo_redo_and_conflict_review() {
        let root = temp_dir("delete_resource_history");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        let created = service
            .create_resource(
                &opened.handle,
                serde_json::json!({
                    "kind": "component", "id": "undo-me", "name": "Undo me", "children": []
                }),
            )
            .unwrap();
        let resource = service
            .read_resource(&opened.handle, &created.identity)
            .unwrap();
        let path = root.join(&resource.relative_path);
        let original = fs::read(&path).unwrap();

        let deleted = service
            .delete_resource(&opened.handle, &resource.identity, &resource.fingerprint)
            .unwrap();
        assert!(deleted.can_undo);
        assert!(!path.exists());

        let undone = service.undo_resource_edit(&opened.handle).unwrap();
        assert!(undone.conflict.is_none());
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(undone.snapshot.can_redo);

        let redone = service.redo_resource_edit(&opened.handle).unwrap();
        assert!(redone.conflict.is_none());
        assert!(!path.exists());
        assert!(redone.snapshot.can_undo);

        let external = br#"{"kind":"component","id":"undo-me","name":"External"}"#;
        fs::write(&path, external).unwrap();
        let conflict = service.undo_resource_edit(&opened.handle).unwrap();
        assert!(conflict.conflict.is_some());
        assert_eq!(fs::read(&path).unwrap(), external);
        assert!(
            !conflict
                .snapshot
                .resources
                .iter()
                .any(|item| { item.identity == "component:undo-me" && item.name == "Undo me" })
        );

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn batch_resource_patches_group_collection_members_into_one_source_write() {
        let root = temp_dir("batch_collection_members");
        let service = VaultService::default();
        let initialized = service.initialize_vault(&root, manifest()).unwrap();
        let collection_path = root.join("pages/pages.collection.json");
        fs::create_dir_all(collection_path.parent().unwrap()).unwrap();
        fs::write(
            &collection_path,
            serde_json::to_vec_pretty(&serde_json::json!({
                "kind": "collection",
                "id": "pages",
                "name": "Pages",
                "unknown": {"preserve": true},
                "resources": [
                    {"kind":"page", "id":"first", "name":"First", "children":[], "extension":{"a":1}},
                    {"kind":"page", "id":"second", "name":"Second", "children":[], "extension":{"b":2}}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        service.close_vault(&initialized.handle).unwrap();
        let opened = service.open_vault(&root).unwrap();
        let patches = ["first", "second"]
            .into_iter()
            .map(|id| {
                let resource = service
                    .read_resource(&opened.handle, &format!("page:{id}"))
                    .unwrap();
                VaultResourcePatch {
                    identity: resource.identity,
                    expected_fingerprint: resource.fingerprint,
                    patch: serde_json::json!({"name": format!("{id} updated")}),
                }
            })
            .collect();
        let result = service
            .apply_resource_patches(&opened.handle, patches)
            .unwrap();
        let operation = result.staged_operation.unwrap();
        assert_eq!(operation.status, "complete");
        assert_eq!(operation.applied_paths, vec!["pages/pages.collection.json"]);
        let source: Value = serde_json::from_slice(&fs::read(collection_path).unwrap()).unwrap();
        assert_eq!(source["unknown"]["preserve"], true);
        assert_eq!(source["resources"][0]["name"], "first updated");
        assert_eq!(source["resources"][0]["extension"]["a"], 1);
        assert_eq!(source["resources"][1]["name"], "second updated");
        assert_eq!(source["resources"][1]["extension"]["b"], 2);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn partial_batch_write_reports_applied_files_and_recovers_after_reopen() {
        let root = temp_dir("partial_batch_resource_patches");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        for id in ["first", "second"] {
            service
                .create_resource(
                    &opened.handle,
                    serde_json::json!({
                        "kind": "page", "id": id, "name": id, "children": []
                    }),
                )
                .unwrap();
        }
        let patches = ["first", "second"]
            .into_iter()
            .map(|id| {
                let resource = service
                    .read_resource(&opened.handle, &format!("page:{id}"))
                    .unwrap();
                VaultResourcePatch {
                    identity: resource.identity,
                    expected_fingerprint: resource.fingerprint,
                    patch: serde_json::json!({"name": format!("{id} updated")}),
                }
            })
            .collect();
        let mut writes = 0;
        let result = service
            .apply_resource_patches_with_writer(&opened.handle, patches, |path, bytes| {
                writes += 1;
                if writes == 2 {
                    return Err(AppError::Infrastructure {
                        code: "TEST_WRITE_FAILURE",
                        message: "injected failure".into(),
                    });
                }
                crate::storage::atomic::write_atomic(path, bytes)
            })
            .unwrap();
        let operation = result.staged_operation.unwrap();
        assert_eq!(operation.status, "partial");
        assert_eq!(operation.applied_paths.len(), 1);
        assert!(operation.failed_path.is_some());
        assert!(
            result
                .snapshot
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "STAGED_OPERATION_PARTIAL")
        );
        let record: Value = serde_json::from_slice(
            &fs::read(
                root.join(&operation.recovery_directory)
                    .join("operation.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(record["status"], "partial");
        assert_eq!(record["files"].as_array().unwrap().len(), 2);
        assert!(
            root.join(&operation.recovery_directory)
                .join("files/000.before")
                .exists()
        );
        assert!(
            root.join(&operation.recovery_directory)
                .join("files/001.after")
                .exists()
        );

        service.close_vault(&opened.handle).unwrap();
        let reopened = service.open_vault(&root).unwrap();
        assert!(
            reopened
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "STAGED_OPERATION_RECOVERY")
        );
        let review = service
            .inspect_staged_operation(&reopened.handle, &operation.id, 0)
            .unwrap();
        assert_eq!(review.files.len(), 2);
        assert!(review.selected_file.applied);
        assert!(
            review
                .selected_file
                .before_content
                .contains("\"name\": \"first\"")
        );
        assert!(review.selected_file.after_content.contains("first updated"));
        assert_eq!(
            review.selected_file.current_content.as_deref(),
            Some(review.selected_file.after_content.as_str())
        );

        let recovered = service
            .resolve_staged_operation(&reopened.handle, &operation.id, "finish")
            .unwrap();
        assert_eq!(recovered.staged_operation.unwrap().status, "complete");
        assert!(
            !recovered
                .snapshot
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.recovery_id.as_deref() == Some(&operation.id))
        );
        let second = service
            .read_resource(&reopened.handle, "page:second")
            .unwrap();
        assert_eq!(second.value["name"], "second updated");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn staged_restore_reverts_applied_files_and_marks_journal_restored() {
        let root = temp_dir("staged_restore");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        for id in ["first", "second"] {
            service
                .create_resource(
                    &opened.handle,
                    serde_json::json!({
                        "kind": "page", "id": id, "name": id, "children": []
                    }),
                )
                .unwrap();
        }
        let patches = ["first", "second"]
            .into_iter()
            .map(|id| {
                let resource = service
                    .read_resource(&opened.handle, &format!("page:{id}"))
                    .unwrap();
                VaultResourcePatch {
                    identity: resource.identity,
                    expected_fingerprint: resource.fingerprint,
                    patch: serde_json::json!({"name": format!("{id} updated")}),
                }
            })
            .collect();
        let mut writes = 0;
        let result = service
            .apply_resource_patches_with_writer(&opened.handle, patches, |path, bytes| {
                writes += 1;
                if writes == 2 {
                    return Err(AppError::Infrastructure {
                        code: "TEST_WRITE_FAILURE",
                        message: "injected failure".into(),
                    });
                }
                crate::storage::atomic::write_atomic(path, bytes)
            })
            .unwrap();
        let operation = result.staged_operation.unwrap();
        let restored = service
            .resolve_staged_operation(&opened.handle, &operation.id, "restore")
            .unwrap();
        assert_eq!(restored.staged_operation.unwrap().status, "restored");
        assert_eq!(
            service
                .read_resource(&opened.handle, "page:first")
                .unwrap()
                .value["name"],
            "first"
        );
        assert_eq!(
            service
                .read_resource(&opened.handle, "page:second")
                .unwrap()
                .value["name"],
            "second"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn staged_resolution_preserves_external_changes_as_conflicts() {
        let root = temp_dir("staged_resolution_conflict");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        for id in ["first", "second"] {
            service
                .create_resource(
                    &opened.handle,
                    serde_json::json!({
                        "kind": "page", "id": id, "name": id, "children": []
                    }),
                )
                .unwrap();
        }
        let patches = ["first", "second"]
            .into_iter()
            .map(|id| {
                let resource = service
                    .read_resource(&opened.handle, &format!("page:{id}"))
                    .unwrap();
                VaultResourcePatch {
                    identity: resource.identity,
                    expected_fingerprint: resource.fingerprint,
                    patch: serde_json::json!({"name": format!("{id} updated")}),
                }
            })
            .collect();
        let mut writes = 0;
        let result = service
            .apply_resource_patches_with_writer(&opened.handle, patches, |path, bytes| {
                writes += 1;
                if writes == 2 {
                    return Err(AppError::Infrastructure {
                        code: "TEST_WRITE_FAILURE",
                        message: "injected failure".into(),
                    });
                }
                crate::storage::atomic::write_atomic(path, bytes)
            })
            .unwrap();
        let operation = result.staged_operation.unwrap();
        let first = service.read_resource(&opened.handle, "page:first").unwrap();
        let external = serde_json::to_vec_pretty(&serde_json::json!({
            "kind": "page", "id": "first", "name": "external version", "children": []
        }))
        .unwrap();
        fs::write(root.join(&first.relative_path), &external).unwrap();

        let resolved = service
            .resolve_staged_operation(&opened.handle, &operation.id, "finish")
            .unwrap();
        let conflict = resolved.conflict.expect("external version should conflict");
        assert_eq!(
            fs::read_to_string(root.join(&first.relative_path)).unwrap(),
            String::from_utf8(external).unwrap()
        );
        let review = service
            .inspect_conflict(&opened.handle, &conflict.id)
            .unwrap();
        assert!(review.external_content.contains("external version"));
        assert!(review.intended_content.contains("first updated"));
        assert!(review.current_content.contains("external version"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn batch_write_race_preserves_external_second_file_and_stops() {
        let root = temp_dir("batch_write_race");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        for id in ["first", "second"] {
            service
                .create_resource(
                    &opened.handle,
                    serde_json::json!({
                        "kind": "page", "id": id, "name": id, "children": []
                    }),
                )
                .unwrap();
        }
        let patches = ["first", "second"]
            .into_iter()
            .map(|id| {
                let resource = service
                    .read_resource(&opened.handle, &format!("page:{id}"))
                    .unwrap();
                VaultResourcePatch {
                    identity: resource.identity,
                    expected_fingerprint: resource.fingerprint,
                    patch: serde_json::json!({"name": format!("{id} updated")}),
                }
            })
            .collect();
        let mut writes = 0;
        let second_path = root.join("resources/page/second.json");
        let result = service
            .apply_resource_patches_with_writer(&opened.handle, patches, |path, bytes| {
                writes += 1;
                crate::storage::atomic::write_atomic(path, bytes)?;
                if writes == 1 {
                    fs::write(
                        &second_path,
                        br#"{"kind":"page","id":"second","name":"External","children":[]}"#,
                    )
                    .map_err(|err| {
                        AppError::internal(format!("test external write failed: {err}"))
                    })?;
                }
                Ok(())
            })
            .unwrap();
        let operation = result.staged_operation.unwrap();
        assert_eq!(operation.status, "partial");
        assert_eq!(operation.applied_paths.len(), 1);
        assert!(result.conflict.is_some());
        let external: Value = serde_json::from_slice(&fs::read(&second_path).unwrap()).unwrap();
        assert_eq!(external["name"], "External");
        let conflict = result.conflict.unwrap();
        let recovery = root.join(conflict.recovery_directory).join("intended.json");
        assert!(recovery.exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn resource_edits_support_fingerprint_checked_undo_and_redo() {
        let root = temp_dir("resource_history");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        service
            .create_resource(
                &opened.handle,
                serde_json::json!({
                    "kind": "page", "id": "home", "name": "Home", "children": [], "extension": {"keep": true}
                }),
            )
            .unwrap();
        let page = service.read_resource(&opened.handle, "page:home").unwrap();
        let changed = service
            .apply_resource_patch(
                &opened.handle,
                &page.identity,
                &page.fingerprint,
                serde_json::json!({"name":"Dashboard"}),
            )
            .unwrap();
        assert!(changed.snapshot.can_undo);
        assert!(!changed.snapshot.can_redo);

        let undone = service.undo_resource_edit(&opened.handle).unwrap();
        assert!(undone.conflict.is_none());
        assert!(undone.snapshot.can_undo); // The page creation remains undoable.
        assert!(undone.snapshot.can_redo);
        let source: Value =
            serde_json::from_slice(&fs::read(root.join("resources/page/home.json")).unwrap())
                .unwrap();
        assert_eq!(source["name"], "Home");
        assert_eq!(source["extension"]["keep"], true);

        let redone = service.redo_resource_edit(&opened.handle).unwrap();
        assert!(redone.conflict.is_none());
        assert!(redone.snapshot.can_undo);
        assert!(!redone.snapshot.can_redo);
        let source: Value =
            serde_json::from_slice(&fs::read(root.join("resources/page/home.json")).unwrap())
                .unwrap();
        assert_eq!(source["name"], "Dashboard");
        assert_eq!(source["extension"]["keep"], true);

        fs::write(
            root.join("resources/page/home.json"),
            br#"{"kind":"page","id":"home","name":"External","children":[]}"#,
        )
        .unwrap();
        let conflict = service.undo_resource_edit(&opened.handle).unwrap();
        assert!(conflict.conflict.is_some());
        assert!(
            root.join(
                conflict
                    .snapshot
                    .conflicts
                    .last()
                    .unwrap()
                    .recovery_directory
                    .clone()
            )
            .join("external.json")
            .exists()
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn layout_and_session_state_are_rebuildable_separate_from_vault_content() {
        let prior_layout: VaultCanvasLayout =
            serde_json::from_str(r#"{"version":1,"positions":{}}"#).unwrap();
        assert!(prior_layout.saved_views.is_empty());
        assert!(prior_layout.visual_groups.is_empty());

        let root = temp_dir("layout");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        let created = service
            .create_resource(
                &opened.handle,
                serde_json::json!({
                    "kind": "page", "id": "home", "name": "Home", "children": []
                }),
            )
            .unwrap();
        service
            .create_resource(
                &opened.handle,
                serde_json::json!({
                    "kind": "component", "id": "header", "name": "Header", "props": {}
                }),
            )
            .unwrap();
        let layout = VaultCanvasLayout {
            version: 1,
            positions: BTreeMap::from([(
                "page:home".into(),
                VaultNodePosition { x: 240.0, y: 120.0 },
            )]),
            saved_views: vec![
                VaultSavedView {
                    id: "view-pages".into(),
                    name: "Pages".into(),
                    lens: "pages".into(),
                    focus_identity: Some("page:home".into()),
                },
                VaultSavedView {
                    id: "view-architecture".into(),
                    name: "Architecture".into(),
                    lens: "architecture".into(),
                    focus_identity: None,
                },
            ],
            visual_groups: vec![VaultVisualGroup {
                id: "group-shell".into(),
                name: "Shell".into(),
                members: vec!["page:home".into(), "component:header".into()],
            }],
        };
        service.save_layout(&opened.handle, layout.clone()).unwrap();
        service
            .save_session(
                &opened.handle,
                VaultSessionState {
                    version: 1,
                    persisted: false,
                    zoom: 1.2,
                    pan_x: 12.0,
                    pan_y: -5.0,
                    selected_identity: Some("page:home".into()),
                    open_tabs: vec!["page:home".into()],
                    resource_viewports: BTreeMap::from([(
                        "page:home".into(),
                        VaultResourceViewport {
                            zoom: 0.8,
                            pan_x: 45.0,
                            pan_y: -9.0,
                        },
                    )]),
                    expanded_rows: BTreeMap::from([("[\"page:home\",\"header\"]".into(), true)]),
                    collapsed_frames: BTreeMap::from([("main".into(), true)]),
                    board_preferences: VaultBoardPreferences::default(),
                },
            )
            .unwrap();
        service.close_vault(&created.snapshot.handle).unwrap();
        service.open_vault(&root).unwrap();
        assert_eq!(
            service
                .read_layout(&service.snapshot().unwrap().handle)
                .unwrap()
                .positions["page:home"]
                .x,
            240.0
        );
        let read_layout = service
            .read_layout(&service.snapshot().unwrap().handle)
            .unwrap();
        assert_eq!(read_layout.saved_views[0].lens, "pages");
        assert_eq!(read_layout.saved_views[1].lens, "architecture");
        assert_eq!(read_layout.visual_groups[0].members.len(), 2);
        let mut invalid_layout = layout;
        invalid_layout.saved_views[0].lens = "shell".into();
        assert_eq!(
            service
                .save_layout(&service.snapshot().unwrap().handle, invalid_layout)
                .unwrap_err()
                .code(),
            "INVALID_INPUT"
        );
        let session = service
            .read_session(&service.snapshot().unwrap().handle)
            .unwrap();
        assert_eq!(session.open_tabs, ["page:home"]);
        assert_eq!(session.resource_viewports["page:home"].zoom, 0.8);
        assert_eq!(session.collapsed_frames.get("main"), Some(&true));
        assert_eq!(
            session.expanded_rows.get("[\"page:home\",\"header\"]"),
            Some(&true)
        );
        let mut invalid_session = session;
        invalid_session
            .resource_viewports
            .get_mut("page:home")
            .unwrap()
            .zoom = f64::NAN;
        assert_eq!(
            service
                .save_session(&service.snapshot().unwrap().handle, invalid_session)
                .unwrap_err()
                .code(),
            "VAULT_SESSION_INVALID"
        );
        assert_eq!(
            service
                .read_session(&service.snapshot().unwrap().handle)
                .unwrap()
                .zoom,
            1.2
        );
        fs::remove_dir_all(root.join(".graphite")).unwrap();
        service
            .close_vault(&service.snapshot().unwrap().handle)
            .unwrap();
        let reopened = service.open_vault(&root).unwrap();
        assert!(
            reopened
                .resources
                .iter()
                .any(|resource| resource.identity == "page:home")
        );
        assert_eq!(
            service
                .read_layout(&reopened.handle)
                .unwrap()
                .positions
                .len(),
            0
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn virtual_token_edits_patch_only_that_token_and_keep_collection_extensions() {
        let root = temp_dir("token_patch");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        fs::write(root.join("tokens.json"), r##"{"kind":"tokenCollection","id":"core","name":"Core","extension":{"keep":true},"tokens":{"color.brand":{"type":"color","value":"#112233","vendor":{"keep":7}},"space.md":{"type":"dimension","value":"16px"}}}"##).unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();
        let token = service
            .read_resource(&opened.handle, "token:color.brand")
            .unwrap();
        assert!(token.relative_path.ends_with("#tokens[color.brand]"));
        let changed = service
            .apply_resource_patch(
                &opened.handle,
                &token.identity,
                &token.fingerprint,
                serde_json::json!({"value":"#AABBCC"}),
            )
            .unwrap();
        assert!(changed.conflict.is_none());
        let source: Value =
            serde_json::from_slice(&fs::read(root.join("tokens.json")).unwrap()).unwrap();
        assert_eq!(source["tokens"]["color.brand"]["value"], "#AABBCC");
        assert_eq!(source["tokens"]["color.brand"]["vendor"]["keep"], 7);
        assert_eq!(source["tokens"]["space.md"]["value"], "16px");
        assert_eq!(source["extension"]["keep"], true);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn derives_route_reachability_usage_and_alias_cycle_diagnostics() {
        let root = temp_dir("semantic_diagnostics");
        let mut project = manifest();
        project.entry = Some("page:home".into());
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&project).unwrap(),
        )
        .unwrap();
        fs::write(root.join("pages.json"), r#"{"kind":"collection","id":"pages","name":"Pages","resources":[{"kind":"page","id":"home","name":"Home","route":"/","references":[{"kind":"page","id":"next"}]},{"kind":"page","id":"next","name":"Next","route":"/next"},{"kind":"page","id":"orphan","name":"Orphan","route":"/next"}]}"#).unwrap();
        fs::write(root.join("tokens.json"), r#"{"kind":"tokenCollection","id":"core","name":"Tokens","tokens":{"a":{"type":"color","alias":"b"},"b":{"type":"color","alias":"a"},"missing":{"type":"color","alias":"absent"}}}"#).unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();
        let codes = opened
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code.as_str())
            .collect::<BTreeSet<_>>();
        assert!(codes.contains("DUPLICATE_ROUTE"));
        assert!(codes.contains("UNREACHABLE_PAGE"));
        assert!(codes.contains("UNUSED_RESOURCE"));
        assert!(codes.contains("TOKEN_ALIAS_CYCLE"));
        assert!(codes.contains("MISSING_TOKEN_ALIAS"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn diagnoses_invalid_composition_actions_and_component_instances() {
        let root = temp_dir("composition_diagnostics");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("page.json"),
            r#"{"kind":"page","id":"home","name":"Home","states":[],"references":[{"kind":"endpoint","id":"missing"}],"children":[{"id":"repeat","type":"button","action":{"type":"runShell"}},{"id":"repeat","component":{"kind":"component","id":"button"},"props":{"mystery":true}}]}"#,
        )
        .unwrap();
        fs::write(
            root.join("component.json"),
            r#"{"kind":"component","id":"button","name":"Button","props":{"label":{"type":"string","required":true}}}"#,
        )
        .unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();
        let codes = opened
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code.as_str())
            .collect::<BTreeSet<_>>();
        assert!(codes.contains("MISSING_STATES"));
        assert!(codes.contains("DUPLICATE_NESTED_ID"));
        assert!(codes.contains("UNSUPPORTED_ACTION"));
        assert!(codes.contains("MISSING_REQUIRED_PROP"));
        assert!(codes.contains("INCOMPATIBLE_COMPONENT_PROP"));
        assert!(codes.contains("MISSING_ENDPOINT"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn diagnoses_undefined_interactions_and_missing_error_states() {
        let root = temp_dir("spec_diagnostics");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("checkout.json"),
            r#"{"kind":"page","id":"checkout","name":"Checkout","states":["default"],"children":[{"id":"pay-btn","type":"button"}],"interactions":[{"id":"empty-int","source":"pay-btn"},{"id":"pay-int","source":"pay-btn","event":"submit","action":{"type":"submit"}}]}"#,
        )
        .unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();
        let codes = opened
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code.as_str())
            .collect::<BTreeSet<_>>();
        assert!(codes.contains("UNDEFINED_INTERACTION"));
        assert!(codes.contains("MISSING_ERROR_STATE"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn resolves_nested_and_variant_inserted_source_paths() {
        let root = temp_dir("source_path_resolution");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        fs::write(root.join("inner.json"), r#"{"kind":"component","id":"inner","name":"Inner","children":[{"id":"base","type":"button"}],"variants":[{"id":"event","name":"Event","edits":[{"type":"insertAfter","target":"base","row":{"id":"added","type":"button"}}]}]}"#).unwrap();
        fs::write(root.join("outer.json"), r#"{"kind":"component","id":"outer","name":"Outer","children":[{"id":"nested","component":{"kind":"component","id":"inner"},"variantId":"event"}]}"#).unwrap();
        fs::write(root.join("page.json"), r#"{"kind":"page","id":"home","name":"Home","states":["default"],"children":[{"id":"instance","component":{"kind":"component","id":"outer"},"actionBindings":[{"sourcePath":["nested","added"],"action":{"type":"close"}},{"sourcePath":["nested","missing"],"action":{"type":"close"}}]}],"interactions":[{"sourcePath":["instance","nested","added"],"action":{"type":"close"}},{"sourcePath":["instance","nested","missing"],"action":{"type":"close"}}]}"#).unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();
        assert_eq!(
            opened
                .diagnostics
                .iter()
                .filter(|item| item.code == "UNRESOLVED_SOURCE_PATH")
                .count(),
            2
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn reports_external_component_cycles_and_rejects_new_cycles() {
        let root = temp_dir("component_cycles");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        fs::write(root.join("a.json"), r#"{"kind":"component","id":"a","name":"A","children":[{"id":"b","component":{"kind":"component","id":"b"}}]}"#).unwrap();
        fs::write(
            root.join("b.json"),
            r#"{"kind":"component","id":"b","name":"B","children":[]}"#,
        )
        .unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();
        let b = opened
            .resources
            .iter()
            .find(|item| item.identity == "component:b")
            .unwrap();
        let result = service.apply_resource_patch(
            &opened.handle,
            "component:b",
            &b.fingerprint,
            serde_json::json!({"children":[{"id":"a","component":{"kind":"component","id":"a"}}]}),
        );
        assert!(result.is_err());
        let batch = service.apply_resource_patches(&opened.handle, vec![VaultResourcePatch {
            identity: "component:b".into(), expected_fingerprint: b.fingerprint.clone(),
            patch: serde_json::json!({"children":[{"id":"a","component":{"kind":"component","id":"a"}}]}),
        }]);
        assert!(batch.is_err());
        let after = service.snapshot().unwrap();
        assert_eq!(
            after
                .resources
                .iter()
                .find(|item| item.identity == "component:b")
                .unwrap()
                .value["children"],
            serde_json::json!([])
        );
        fs::write(root.join("b.json"), r#"{"kind":"component","id":"b","name":"B","children":[{"id":"a","component":{"kind":"component","id":"a"}}]}"#).unwrap();
        let reopened = VaultService::default().open_vault(&root).unwrap();
        assert!(
            reopened
                .diagnostics
                .iter()
                .any(|item| item.code == "COMPONENT_CYCLE")
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn diagnoses_missing_variants_invalid_edits_and_source_paths() {
        let root = temp_dir("variant_diagnostics");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        fs::write(root.join("component.json"), r#"{"kind":"component","id":"card","name":"Card","composition":[{"id":"title","type":"text"}],"variants":["base",{"id":"event","name":"Event","edits":[{"type":"update","target":"missing","label":"Event"}]}]}"#).unwrap();
        fs::write(root.join("page.json"), r#"{"kind":"page","id":"home","name":"Home","states":["default"],"children":[{"id":"card","component":{"kind":"component","id":"card"},"variantId":"removed","actionBindings":[{"sourcePath":[""],"action":{"type":"navigate","target":{"kind":"page","id":"home"}}}]}],"interactions":[{"sourcePath":[],"action":{"type":"close"}}]}"#).unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();
        let codes = opened
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code.as_str())
            .collect::<BTreeSet<_>>();
        assert!(codes.contains("MISSING_COMPONENT_VARIANT"));
        assert!(codes.contains("INVALID_VARIANT_EDIT"));
        assert!(codes.contains("INVALID_SOURCE_PATH"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn diagnoses_component_prop_type_mismatches_and_invalid_contracts() {
        let root = temp_dir("component_prop_types");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("component.json"),
            br#"{"kind":"component","id":"button","name":"Button","props":{"label":{"type":"string","required":true},"count":{"type":"number"},"mode":{"type":"enum","values":["compact","expanded"]},"mystery":{"type":"not-a-type"}}}"#,
        )
        .unwrap();
        fs::write(
            root.join("page.json"),
            br#"{"kind":"page","id":"home","name":"Home","states":["default"],"children":[{"id":"action","component":{"kind":"component","id":"button"},"props":{"label":42,"count":"many","mode":"wide"}}]}"#,
        )
        .unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();
        let diagnostics = opened.diagnostics;
        let incompatible = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == "INCOMPATIBLE_COMPONENT_PROP")
            .count();
        assert_eq!(incompatible, 3);
        assert!(diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "INVALID_COMPONENT_PROP_CONTRACT"
                && diagnostic.message.contains("mystery")
        }));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn watcher_suppresses_confirmed_graphite_atomic_writes() {
        let root = temp_dir("watch_self_write");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("page.json"),
            br#"{"kind":"page","id":"home","name":"Home","states":["default"]}"#,
        )
        .unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();
        let page = service.read_resource(&opened.handle, "page:home").unwrap();
        let saved = service
            .apply_resource_patch(
                &opened.handle,
                "page:home",
                &page.fingerprint,
                serde_json::json!({"description":"written by Graphite"}),
            )
            .unwrap();
        for _ in 0..4 {
            assert!(
                service.poll_changes(&opened.handle).unwrap().is_none(),
                "confirmed Graphite writes must not create external change batches"
            );
        }
        assert_eq!(
            service.snapshot().unwrap().revision,
            saved.snapshot.revision
        );
        fs::write(
            root.join("page.json"),
            br#"{"kind":"page","id":"home","name":"External"}"#,
        )
        .unwrap();
        let mut external = None;
        for _ in 0..15 {
            if let Some(batch) = service.poll_changes(&opened.handle).unwrap() {
                external = Some(batch);
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        assert!(
            external
                .expect("external change should not be suppressed")
                .snapshot
                .resources
                .iter()
                .any(|item| item.name == "External")
        );
        service.close_vault(&opened.handle).unwrap();
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn watcher_ignores_file_access_events() {
        let root = temp_dir("watch_access");
        let path = root.join("page.json");
        fs::write(&path, "{}").unwrap();
        let event = notify::Event::new(notify::EventKind::Access(notify::event::AccessKind::Read))
            .add_path(path);
        let mut changed = BTreeSet::new();
        collect_changed_paths(Ok(event), &root, &mut changed);
        assert!(changed.is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn watcher_emits_revisioned_external_changes_and_keeps_invalid_files_diagnostic() {
        let root = temp_dir("watch");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("page.json"),
            r#"{"kind":"page","id":"home","name":"Home"}"#,
        )
        .unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();
        fs::write(root.join("page.json"), "{").unwrap();
        let mut change = None;
        for _ in 0..15 {
            if let Some(batch) = service.poll_changes(&opened.handle).unwrap() {
                change = Some(batch);
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        let change = change.expect("watcher should report the external edit");
        assert!(change.revision > opened.revision);
        assert!(
            change
                .snapshot
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "INVALID_JSON")
        );
        assert!(
            change
                .snapshot
                .resources
                .iter()
                .any(|resource| resource.identity == "page:home" && resource.stale)
        );
        fs::write(
            root.join("page.json"),
            r#"{"kind":"page","id":"home","name":" "}"#,
        )
        .unwrap();
        let mut invalid_envelope = None;
        for _ in 0..15 {
            if let Some(batch) = service.poll_changes(&opened.handle).unwrap() {
                invalid_envelope = Some(batch);
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        let invalid_envelope =
            invalid_envelope.expect("watcher should report a malformed resource envelope");
        assert!(
            invalid_envelope
                .snapshot
                .diagnostics
                .iter()
                .any(|diagnostic| {
                    diagnostic.code == "INVALID_RESOURCE" && diagnostic.relative_path == "page.json"
                })
        );
        assert!(
            invalid_envelope
                .snapshot
                .resources
                .iter()
                .any(|resource| { resource.identity == "page:home" && resource.stale })
        );
        fs::remove_file(root.join("page.json")).unwrap();
        let mut deletion = None;
        for _ in 0..15 {
            if let Some(batch) = service.poll_changes(&opened.handle).unwrap() {
                deletion = Some(batch);
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        let deletion = deletion.expect("watcher should report the deleted file");
        assert!(
            deletion
                .snapshot
                .resources
                .iter()
                .all(|resource| resource.identity != "page:home")
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn incremental_watcher_adds_new_resources_and_resolves_missing_references() {
        let root = temp_dir("incremental_watch");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("home.json"),
            r#"{"kind":"page","id":"home","name":"Home","next":{"kind":"page","id":"next"}}"#,
        )
        .unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();
        assert!(
            opened
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "MISSING_REFERENCE")
        );
        fs::write(
            root.join("next.json"),
            r#"{"kind":"page","id":"next","name":"Next"}"#,
        )
        .unwrap();
        let mut change = None;
        for _ in 0..15 {
            if let Some(batch) = service.poll_changes(&opened.handle).unwrap() {
                change = Some(batch);
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        let change = change.expect("watcher should index a newly created file");
        assert!(
            change
                .snapshot
                .resources
                .iter()
                .any(|resource| resource.identity == "page:next")
        );
        assert!(
            change
                .snapshot
                .diagnostics
                .iter()
                .all(|diagnostic| diagnostic.code != "MISSING_REFERENCE")
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn typed_patch_preserves_unknown_fields_and_rejects_identity_changes() {
        let root = temp_dir("patch");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("page.json"),
            r#"{"kind":"page","id":"home","name":"Home","extension":{"keep":true}}"#,
        )
        .unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();
        let resource = service.read_resource(&opened.handle, "page:home").unwrap();
        let changed = service
            .apply_resource_patch(
                &opened.handle,
                "page:home",
                &resource.fingerprint,
                serde_json::json!({"name":"Start"}),
            )
            .unwrap();
        assert!(changed.conflict.is_none());
        let saved = fs::read_to_string(root.join("page.json")).unwrap();
        let saved: Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(saved["name"], "Start");
        assert_eq!(saved["extension"]["keep"], true);
        assert!(
            service
                .apply_resource_patch(
                    &opened.handle,
                    "page:home",
                    &changed.snapshot.resources[0].fingerprint,
                    serde_json::json!({"id":"other"}),
                )
                .is_err()
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn external_edit_conflict_preserves_both_versions_and_never_overwrites() {
        let root = temp_dir("conflict");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        let original = br#"{"kind":"page","id":"home","name":"Home"}"#;
        fs::write(root.join("page.json"), original).unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();
        let resource = service.read_resource(&opened.handle, "page:home").unwrap();
        let external = br#"{"kind":"page","id":"home","name":"Externally edited"}"#;
        fs::write(root.join("page.json"), external).unwrap();
        let result = service
            .apply_resource_patch(
                &opened.handle,
                "page:home",
                &resource.fingerprint,
                serde_json::json!({"name":"Graphite edit"}),
            )
            .unwrap();
        let conflict = result.conflict.unwrap();
        assert_eq!(fs::read(root.join("page.json")).unwrap(), external);
        let recovery = root.join(&conflict.recovery_directory);
        assert_eq!(fs::read(recovery.join("external.json")).unwrap(), external);
        let intended: Value =
            serde_json::from_slice(&fs::read(recovery.join("intended.json")).unwrap()).unwrap();
        assert_eq!(intended["name"], "Graphite edit");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn unresolved_conflict_reopens_for_compare_and_reload() {
        let root = temp_dir("conflict-reopen");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("page.json"),
            r#"{"kind":"page","id":"home","name":"Home"}"#,
        )
        .unwrap();
        let first_service = VaultService::default();
        let opened = first_service.open_vault(&root).unwrap();
        let resource = first_service
            .read_resource(&opened.handle, "page:home")
            .unwrap();
        fs::write(
            root.join("page.json"),
            r#"{"kind":"page","id":"home","name":"External"}"#,
        )
        .unwrap();
        let result = first_service
            .apply_resource_patch(
                &opened.handle,
                "page:home",
                &resource.fingerprint,
                serde_json::json!({"name":"Intended"}),
            )
            .unwrap();
        let conflict = result.conflict.unwrap();
        first_service.close_vault(&opened.handle).unwrap();

        let reopened_service = VaultService::default();
        let reopened = reopened_service.open_vault(&root).unwrap();
        assert_eq!(reopened.conflicts.len(), 1);
        let review = reopened_service
            .inspect_conflict(&reopened.handle, &conflict.id)
            .unwrap();
        assert_eq!(review.base_resource.as_ref().unwrap()["name"], "Home");
        assert_eq!(
            review.external_resource.as_ref().unwrap()["name"],
            "External"
        );
        assert_eq!(
            review.intended_resource.as_ref().unwrap()["name"],
            "Intended"
        );
        assert!(review.external_content.contains("External"));
        assert!(review.intended_content.contains("Intended"));
        let resolved = reopened_service
            .resolve_conflict(&reopened.handle, &conflict.id, "reload", None)
            .unwrap();
        assert!(resolved.snapshot.conflicts.is_empty());
        assert!(
            fs::read_to_string(root.join("page.json"))
                .unwrap()
                .contains("External")
        );
        assert!(
            root.join(conflict.recovery_directory)
                .join("resolution.json")
                .exists()
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn conflict_review_and_merge_resolve_collection_members_by_identity() {
        let root = temp_dir("collection-conflict");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("screens.json"),
            br#"{"kind":"collection","id":"screens","name":"Screens","extension":{"keep":true},"resources":[{"kind":"page","id":"home","name":"Home","purpose":"Base"}]}"#,
        )
        .unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();
        let resource = service.read_resource(&opened.handle, "page:home").unwrap();
        fs::write(
            root.join("screens.json"),
            br#"{"kind":"collection","id":"screens","name":"Screens","extension":{"keep":true},"resources":[{"kind":"page","id":"home","name":"Home","purpose":"External"}]}"#,
        )
        .unwrap();
        let changed = service
            .apply_resource_patch(
                &opened.handle,
                "page:home",
                &resource.fingerprint,
                serde_json::json!({"name":"Graphite"}),
            )
            .unwrap();
        let conflict = changed.conflict.unwrap();
        let review = service
            .inspect_conflict(&opened.handle, &conflict.id)
            .unwrap();
        assert_eq!(review.base_resource.as_ref().unwrap()["purpose"], "Base");
        assert_eq!(
            review.external_resource.as_ref().unwrap()["purpose"],
            "External"
        );
        assert_eq!(
            review.intended_resource.as_ref().unwrap()["name"],
            "Graphite"
        );

        service
            .resolve_conflict(
                &opened.handle,
                &conflict.id,
                "merge",
                Some(serde_json::json!({
                    "kind":"page",
                    "id":"home",
                    "name":"Graphite",
                    "purpose":"External"
                })),
            )
            .unwrap();
        let written: Value =
            serde_json::from_slice(&fs::read(root.join("screens.json")).unwrap()).unwrap();
        assert_eq!(written["extension"]["keep"], true);
        assert_eq!(written["resources"][0]["name"], "Graphite");
        assert_eq!(written["resources"][0]["purpose"], "External");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn manifest_rejects_unsupported_version_and_invalid_identity() {
        let mut invalid = manifest();
        invalid.version = 2;
        assert_eq!(
            validate_manifest(&invalid).unwrap_err().code(),
            "UNSUPPORTED_VAULT_VERSION"
        );
        let mut invalid = manifest();
        invalid.id = "../escape".into();
        assert_eq!(
            validate_manifest(&invalid).unwrap_err().code(),
            "INVALID_INPUT"
        );
    }

    #[test]
    fn asset_preview_encoding_and_path_validation_are_bounded_and_safe() {
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(
            asset_mime_type(Path::new("icon.SVG")),
            Some("image/svg+xml")
        );
        assert_eq!(asset_mime_type(Path::new("run.js")), None);
        assert!(is_safe_relative_path("assets/icon.svg"));
        assert!(!is_safe_relative_path("../outside.svg"));
        assert!(!is_safe_relative_path("C:/outside.svg"));
        assert!(!is_spec_path(".graphite\\layouts\\local.json"));
        assert!(!is_spec_path("resources\\page\\.write.tmp.1.2"));
        assert!(is_spec_path("resources\\page\\home.json"));
    }

    #[test]
    fn asset_replacement_is_fingerprint_checked_and_preserves_both_conflicting_versions() {
        let root = temp_dir("asset_replace");
        let service = VaultService::default();
        let opened = service.initialize_vault(&root, manifest()).unwrap();
        let resource = service
            .create_resource(
                &opened.handle,
                serde_json::json!({
                    "kind": "asset", "id": "brand", "name": "Brand", "path": "brand.svg"
                }),
            )
            .unwrap();
        let target = root.join("resources/asset/brand.svg");
        fs::write(&target, b"<svg><text>old</text></svg>").unwrap();
        let selected = root.join("replacement.svg");
        fs::write(&selected, b"<svg><text>new</text></svg>").unwrap();
        let wrong_format = root.join("replacement.png");
        fs::write(&wrong_format, b"not decoded; extension is enough to reject").unwrap();

        let metadata = service
            .read_resource(&opened.handle, &resource.identity)
            .unwrap();
        assert_eq!(
            service
                .apply_resource_patch(
                    &opened.handle,
                    &resource.identity,
                    &metadata.fingerprint,
                    serde_json::json!({"path":"../outside.svg"}),
                )
                .unwrap_err()
                .code(),
            "INVALID_ASSET_PATH"
        );
        let metadata_edit = service
            .apply_resource_patch(
                &opened.handle,
                &resource.identity,
                &metadata.fingerprint,
                serde_json::json!({"tags":["brand"],"license":"CC0","extension":{"keep":true}}),
            )
            .unwrap();
        assert!(metadata_edit.snapshot.can_undo);

        let initial = service
            .read_asset(&opened.handle, &resource.identity)
            .unwrap();
        assert_eq!(
            service
                .replace_asset(
                    &opened.handle,
                    &resource.identity,
                    &initial.fingerprint,
                    &wrong_format,
                )
                .unwrap_err()
                .code(),
            "ASSET_REPLACEMENT_TYPE_MISMATCH"
        );
        let updated = service
            .replace_asset(
                &opened.handle,
                &resource.identity,
                &initial.fingerprint,
                &selected,
            )
            .unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"<svg><text>new</text></svg>");
        let next = service
            .read_asset(&opened.handle, &resource.identity)
            .unwrap();
        assert_ne!(initial.fingerprint, next.fingerprint);

        fs::write(&target, b"<svg><text>external</text></svg>").unwrap();
        let error = service
            .replace_asset(
                &opened.handle,
                &resource.identity,
                &next.fingerprint,
                &selected,
            )
            .unwrap_err();
        assert_eq!(error.code(), "ASSET_REPLACEMENT_CONFLICT");
        let recovered = root.join(".graphite/recovery/assets");
        let recovery = fs::read_dir(recovered)
            .unwrap()
            .filter_map(Result::ok)
            .find(|entry| entry.path().join("record.json").exists())
            .unwrap()
            .path();
        assert_eq!(
            fs::read(recovery.join("current.asset")).unwrap(),
            b"<svg><text>external</text></svg>"
        );
        assert_eq!(
            fs::read(recovery.join("replacement.asset")).unwrap(),
            b"<svg><text>new</text></svg>"
        );
        assert_eq!(
            updated
                .resources
                .iter()
                .find(|item| item.identity == resource.identity)
                .unwrap()
                .identity,
            "asset:brand"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    #[ignore = "manual release performance baseline; run with cargo test --release vault::tests::release_vault_baseline -- --ignored --nocapture"]
    fn release_vault_baseline() {
        for count in [10_usize, 300, 2_000] {
            let root = temp_dir(&format!("baseline_{count}"));
            let mut project = manifest();
            project.entry = Some("page:p00000".into());
            fs::write(
                root.join(MANIFEST_FILE),
                serde_json::to_vec_pretty(&project).unwrap(),
            )
            .unwrap();
            let pages = root.join("resources/page");
            fs::create_dir_all(&pages).unwrap();
            for index in 0..count {
                let id = format!("p{index:05}");
                let mut resource = serde_json::json!({
                    "kind":"page", "id":id, "name":format!("Page {index}"),
                    "route":format!("/page/{index}"), "states":["default"], "children":[]
                });
                if index > 0 {
                    resource["references"] = serde_json::json!([{
                        "kind":"page", "id":format!("p{:05}", index - 1)
                    }]);
                }
                fs::write(
                    pages.join(format!("{id}.json")),
                    serde_json::to_vec(&resource).unwrap(),
                )
                .unwrap();
            }

            let service = VaultService::default();
            let start = Instant::now();
            let opened = service.open_vault(&root).unwrap();
            let open_index = start.elapsed();
            assert_eq!(opened.resources.len(), count);
            let snapshot_json_bytes = serde_json::to_vec(&opened).unwrap().len();
            let mut serialization_samples = Vec::with_capacity(20);
            for _ in 0..20 {
                let start = Instant::now();
                std::hint::black_box(serde_json::to_vec(&opened).unwrap());
                serialization_samples.push(start.elapsed());
            }
            serialization_samples.sort_unstable();
            let snapshot_serialize_median = serialization_samples[10];
            #[cfg(windows)]
            let working_set_mib =
                process_working_set_bytes().unwrap_or_default() as f64 / (1024.0 * 1024.0);
            #[cfg(not(windows))]
            let working_set_mib = f64::NAN;

            let start = Instant::now();
            for _ in 0..1_000 {
                std::hint::black_box(
                    service
                        .read_resource(&opened.handle, "page:p00000")
                        .unwrap(),
                );
            }
            let lookup_1000 = start.elapsed();

            let page = service
                .read_resource(&opened.handle, "page:p00000")
                .unwrap();
            let start = Instant::now();
            service
                .apply_resource_patch(
                    &opened.handle,
                    &page.identity,
                    &page.fingerprint,
                    serde_json::json!({"description":"release baseline"}),
                )
                .unwrap();
            let save = start.elapsed();

            let probe_path = pages.join("baseline-probe.json");
            fs::write(
                &probe_path,
                br#"{"kind":"page","id":"probe","name":"Probe","states":["default"],"references":[{"kind":"page","id":"p00000"}]}"#,
            )
            .unwrap();
            let start = Instant::now();
            let mut incremental = false;
            for _ in 0..20 {
                if service.poll_changes(&opened.handle).unwrap().is_some() {
                    incremental = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let incremental_update = start.elapsed();
            assert!(incremental, "watcher should index the probe resource");

            println!(
                "VAULT_BASELINE resources={count} open_index_ms={} snapshot_json_bytes={snapshot_json_bytes} snapshot_serialize_median_ms={} lookup_1000_ms={} save_ms={} incremental_update_ms={} working_set_mib={working_set_mib}",
                open_index.as_secs_f64() * 1000.0,
                snapshot_serialize_median.as_secs_f64() * 1000.0,
                lookup_1000.as_secs_f64() * 1000.0,
                save.as_secs_f64() * 1000.0,
                incremental_update.as_secs_f64() * 1000.0,
            );
            service.close_vault(&opened.handle).unwrap();
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn diagnoses_structured_route_flow_state_and_coverage_rules() {
        let root = temp_dir("behavior_diagnostics");
        fs::write(
            root.join(MANIFEST_FILE),
            br#"{"format":"graphite.blueprint","version":1,"id":"diag-test","name":"Diag Test"}"#,
        )
        .unwrap();
        fs::create_dir_all(root.join("pages")).unwrap();
        fs::create_dir_all(root.join("flows")).unwrap();
        fs::write(
                root.join("pages/event.json"),
                br#"{
                  "kind": "page",
                  "id": "event-detail",
                  "name": "Event Detail",
                  "route": "/events/[id]",
                  "pathParams": [{"name": "other"}],
                  "queryParams": [{"name": "tab", "allowedValues": ["info", "comments"], "default": "bad"}],
                  "redirects": [{"target": {"kind": "data", "id": "events"}}],
                  "states": [{"id": "s1", "name": "Cancelled", "affectedRowIds": ["missing-row"]}],
                  "children": []
                }"#,
            )
            .unwrap();
        fs::write(
                root.join("flows/save.json"),
                br#"{
                  "kind": "flow",
                  "id": "save-event",
                  "name": "Save Event",
                  "entryStepId": "start",
                  "steps": [
                    {"id": "start", "label": "Start", "page": {"kind": "page", "id": "event-detail"}, "rowId": "missing-row"},
                    {"id": "write-ok", "label": "Write OK", "data": [{"kind": "data", "id": "events", "role": "writes"}], "outcome": "success"},
                    {"id": "orphan", "label": "Orphan"}
                  ],
                  "transitions": [
                    {"from": "start", "to": "write-ok"},
                    {"from": "start", "to": "missing-step"}
                  ]
                }"#,
            )
            .unwrap();

        let service = VaultService::default();
        let snapshot = service.open_vault(&root).unwrap();
        let codes: BTreeSet<_> = snapshot
            .diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .collect();
        for expected in [
            "UNDECLARED_ROUTE_PARAM",
            "UNUSED_PATH_PARAM",
            "INVALID_QUERY_DEFAULT",
            "INVALID_REFERENCE_KIND",
            "MISSING_COMPOSITION_ROW",
            "INVALID_FLOW_STEP_REF",
            "UNREACHABLE_FLOW_STEP",
            "UNSPECIFIED_WRITE_FAILURE",
        ] {
            assert!(codes.contains(expected), "missing {expected} in {codes:?}");
        }
        service.close_vault(&snapshot.handle).unwrap();
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn opens_polebook_reference_vault_without_errors() {
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/polebook");
        let root = temp_dir("polebook_open");
        copy_directory_tree(&source, &root).unwrap();
        let service = VaultService::default();
        let snapshot = service.open_vault(&root).unwrap();
        assert_eq!(snapshot.entry.as_deref(), Some("page:home"));
        assert!(!snapshot.resources.is_empty());
        assert!(
            !snapshot.diagnostics.iter().any(|diagnostic| matches!(
                diagnostic.code.as_str(),
                "INVALID_RESOURCE"
                    | "STALE_RESOURCE"
                    | "INVALID_FLOW_STEP_REF"
                    | "UNDECLARED_ROUTE_PARAM"
            )),
            "unexpected diagnostics in polebook: {:?}",
            snapshot.diagnostics
        );
        service.close_vault(&snapshot.handle).unwrap();
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn documentation_resources_are_stored_indexed_and_patched_as_markdown_files() {
        let root = temp_dir("markdown_docs");
        fs::write(
            root.join(MANIFEST_FILE),
            serde_json::to_vec(&manifest()).unwrap(),
        )
        .unwrap();
        let service = VaultService::default();
        let opened = service.open_vault(&root).unwrap();

        let created_doc = service
            .create_resource(
                &opened.handle,
                serde_json::json!({
                    "kind": "documentation",
                    "id": "architecture-guide",
                    "name": "Architecture Guide",
                    "content": "# Architecture Guide\n\nSystem notes.\n"
                }),
            )
            .unwrap();
        let created_doc_res = created_doc
            .snapshot
            .resources
            .iter()
            .find(|r| r.identity == "documentation:architecture-guide")
            .unwrap();
        assert_eq!(created_doc_res.relative_path, "docs/architecture-guide.md");
        assert!(root.join("docs/architecture-guide.md").exists());
        assert_eq!(
            fs::read_to_string(root.join("docs/architecture-guide.md")).unwrap(),
            "# Architecture Guide\n\nSystem notes.\n"
        );

        let created_skill = service
            .create_resource(
                &opened.handle,
                serde_json::json!({
                    "kind": "documentation",
                    "id": "release-checklist",
                    "name": "Release Checklist",
                    "category": "skill",
                    "content": "# Release Checklist\n\nVerify tests.\n"
                }),
            )
            .unwrap();
        let created_skill_res = created_skill
            .snapshot
            .resources
            .iter()
            .find(|r| r.identity == "documentation:release-checklist")
            .unwrap();
        assert_eq!(
            created_skill_res.relative_path,
            "skills/release-checklist.md"
        );
        assert!(root.join("skills/release-checklist.md").exists());

        let doc_res = created_skill
            .snapshot
            .resources
            .iter()
            .find(|r| r.identity == "documentation:architecture-guide")
            .unwrap();
        let renamed = service
            .apply_resource_patch(
                &opened.handle,
                "documentation:architecture-guide",
                &doc_res.fingerprint,
                serde_json::json!({ "name": "Core Architecture" }),
            )
            .unwrap();
        assert_eq!(
            fs::read_to_string(root.join("docs/architecture-guide.md")).unwrap(),
            "# Core Architecture\n\nSystem notes.\n"
        );

        let updated_res = renamed
            .snapshot
            .resources
            .iter()
            .find(|r| r.identity == "documentation:architecture-guide")
            .unwrap();
        assert_eq!(updated_res.name, "Core Architecture");

        service
            .apply_resource_patch(
                &opened.handle,
                "documentation:architecture-guide",
                &updated_res.fingerprint,
                serde_json::json!({ "content": "# Core Architecture\n\nUpdated body.\n" }),
            )
            .unwrap();
        assert_eq!(
            fs::read_to_string(root.join("docs/architecture-guide.md")).unwrap(),
            "# Core Architecture\n\nUpdated body.\n"
        );

        service.close_vault(&opened.handle).unwrap();
        let reopened = service.open_vault(&root).unwrap();
        let indexed_doc = reopened
            .resources
            .iter()
            .find(|r| r.identity == "documentation:architecture-guide")
            .unwrap();
        assert_eq!(indexed_doc.relative_path, "docs/architecture-guide.md");
        assert_eq!(indexed_doc.name, "Core Architecture");
        assert_eq!(
            indexed_doc.value.get("content").and_then(Value::as_str),
            Some("# Core Architecture\n\nUpdated body.\n")
        );
        let indexed_skill = reopened
            .resources
            .iter()
            .find(|r| r.identity == "documentation:release-checklist")
            .unwrap();
        assert_eq!(indexed_skill.relative_path, "skills/release-checklist.md");
        assert_eq!(
            indexed_skill.value.get("category").and_then(Value::as_str),
            Some("skill")
        );
        service.close_vault(&reopened.handle).unwrap();
        let _ = fs::remove_dir_all(root);
    }
}
