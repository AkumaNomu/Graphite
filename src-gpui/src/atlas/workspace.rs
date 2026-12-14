use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gpui::{AppContext, Context, Entity, RenderImage, Window};
use graphite_core::state::AppState;
use graphite_core::vault::{
    VaultBoard, VaultBoardFrame, VaultBoardPosition, VaultBoardPreferences, VaultCanvasLayout,
    VaultConflictReview, VaultInitPreview, VaultPageMode, VaultSnapshot,
    VaultStagedOperationReview,
};

use crate::atlas::arrange::{ArrangementJobResult, compute_board_arrangement};
use crate::atlas::assets::rasterize_safe_svg;
use crate::atlas::board::BoardScene;
use crate::atlas::component_editor::{ComponentEditorTab, validate_component_extraction};
use crate::atlas::composition::{
    add_composition_element, remove_composition_element, reorder_composition_element,
};
use crate::atlas::diagnostics::DiagnosticSeverity;
use crate::atlas::frames::would_create_frame_cycle;
use crate::atlas::gestures::ActiveGesture;
use crate::atlas::launch::{
    RecentVault, forget_recent_vault, load_recent_vaults, remember_recent_vault,
    rename_vault_manifest,
};
use crate::atlas::navigation::RailMode;
use crate::atlas::page_editor::build_inline_edit_patch;
use crate::atlas::palette::{PaletteEntry, PaletteEntryKind, build_palette_entries};
use crate::atlas::presentation::AtlasLens;
use crate::atlas::projection::{ProjectedGraph, project_graph_with_viewport};
use crate::atlas::recovery::merge_resource_values;
use crate::atlas::service::AtlasVaultService;
use crate::atlas::session::{
    AtlasScope, AtlasSessionController, PageDisplayMode, TraceViewportMode,
};
use crate::atlas::skills::{SkillPreview, is_skill_resource, skill_content, skill_content_field};
use crate::atlas::viewport::Viewport;
use crate::platform::dialogs::{DialogOutcome, pick_folder, pick_open_file};
use crate::typeset::prose::{ProseDraft, ProseHit, ProseTarget};
use crate::ui::text_input::TextInput;

#[derive(Debug, Clone)]
pub struct AtlasErrorDetail {
    pub code: String,
    pub message: String,
    pub source: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SkillEditorMode {
    InPlace,
    Edit,
    Split,
    #[default]
    Preview,
}

#[derive(Clone)]
pub enum CachedAssetPreview {
    Loading,
    Image(Arc<RenderImage>),
    Text(String),
    Failed(String),
}

fn empty_board() -> VaultBoard {
    VaultBoard {
        version: 1,
        positions: Default::default(),
        frames: Vec::new(),
        extra: Default::default(),
    }
}

struct CachedBoardScene {
    snapshot_revision: u64,
    board_revision: u64,
    lens: AtlasLens,
    projection: ProjectedGraph,
    scene: Arc<BoardScene>,
    drag_scene: Option<DragScene>,
}

struct DragScene {
    drag_offsets: HashMap<String, (f32, f32)>,
    scene: Arc<BoardScene>,
}

#[derive(Clone)]
pub struct InlineResourceEdit {
    pub rail: bool,
    initial: String,
    pub identity: String,
    pub field: String,
    fingerprint: String,
    base: serde_json::Value,
}

impl CachedBoardScene {
    fn scene(&mut self, drag_offsets: &HashMap<String, (f32, f32)>) -> Arc<BoardScene> {
        if drag_offsets.is_empty() {
            self.drag_scene = None;
            return Arc::clone(&self.scene);
        }
        if let Some(drag_scene) = &self.drag_scene
            && drag_scene.drag_offsets == *drag_offsets
        {
            return Arc::clone(&drag_scene.scene);
        }
        let scene = Arc::new(BoardScene::from_drag(
            &self.projection,
            drag_offsets,
            &self.scene,
        ));
        self.drag_scene = Some(DragScene {
            drag_offsets: drag_offsets.clone(),
            scene: Arc::clone(&scene),
        });
        scene
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_scene_reuses_projection_and_restores_base_scene() {
        let projection = ProjectedGraph {
            cards: Vec::new(),
            wires: Vec::new(),
            frames: Vec::new(),
        };
        let mut offsets = HashMap::new();
        let base = Arc::new(BoardScene::from_projection(&projection, &offsets));
        let mut cached = CachedBoardScene {
            snapshot_revision: 0,
            board_revision: 0,
            lens: AtlasLens::All,
            projection,
            scene: Arc::clone(&base),
            drag_scene: None,
        };
        assert!(Arc::ptr_eq(&base, &cached.scene(&offsets)));

        offsets.insert("page:home".into(), (20.0, 10.0));
        let preview = cached.scene(&offsets);
        assert!(!Arc::ptr_eq(&base, &preview));
        assert!(Arc::ptr_eq(&preview, &cached.scene(&offsets)));

        offsets.insert("page:home".into(), (40.0, 20.0));
        assert!(!Arc::ptr_eq(&preview, &cached.scene(&offsets)));
        offsets.clear();
        assert!(Arc::ptr_eq(&base, &cached.scene(&offsets)));
    }
}

#[derive(Debug, Clone)]
pub enum PendingInkOpen {
    File(PathBuf),
    Markdown { title: String, content: String },
}

pub struct AtlasWorkspace {
    pub state: Arc<AppState>,
    pub service: AtlasVaultService,
    pub snapshot: Option<VaultSnapshot>,
    pub board: VaultBoard,
    pub board_fingerprint: Option<String>,
    pub board_busy: bool,
    pub session: AtlasSessionController,
    pub viewport: Viewport,
    pub lens: AtlasLens,
    pub lens_menu_open: bool,
    pub board_preferences: VaultBoardPreferences,
    pub rail_open: bool,
    pub rail_pinned: bool,
    pub rail_progress: f32,
    pub rail_mode: RailMode,
    pub rail_settings_open: bool,
    pub inspector_open: bool,
    pub inspector_progress: f32,
    pub last_inspected_identity: Option<String>,
    pub palette_open: bool,
    pub zoom_presets_open: bool,
    pub palette_index: usize,
    pub selected: HashSet<String>,
    pub hovered_identity: Option<String>,
    pub component_drop_target: Option<String>,
    pub gesture: ActiveGesture,
    pub pan_tool: bool,
    pub connect_tool: bool,
    temporary_pan_previous: Option<(bool, bool)>,
    pub minimap_layout: Arc<Mutex<Option<crate::atlas::canvas_element::MinimapLayout>>>,
    pub offscreen_chips: Arc<Mutex<Vec<crate::atlas::canvas_element::OffscreenEdgeChip>>>,
    pub canvas_origin: Arc<Mutex<(f32, f32)>>,
    pub inline_edit: Option<InlineResourceEdit>,
    pub inline_edit_input: Entity<TextInput>,
    pub edit_error: Option<String>,
    pub recent_vaults: Vec<RecentVault>,
    pub recent_vault_rename_path: Option<String>,
    pub recent_vault_error: Option<String>,
    recent_vaults_path: PathBuf,
    pub drag_offsets: HashMap<String, (f32, f32)>,
    pub loading: bool,
    pub error: Option<String>,
    pub status_notice: Option<String>,
    pub layer_error: Option<String>,
    pub request_generation: u64,
    pub rail_search: Entity<TextInput>,
    pub component_picker_open: bool,
    pub component_picker_search: Entity<TextInput>,
    pub font_picker_open: bool,
    pub font_picker_search: Entity<TextInput>,
    pub cached_system_fonts: Vec<String>,
    pub entry_picker_open: bool,
    pub entry_picker_search: Entity<TextInput>,
    pub project_path_copied: bool,
    pub variant_presets_open: bool,
    pub parent_page_picker_open: bool,
    pub trigger_picker_open: bool,
    pub access_picker_open: bool,
    pub color_format_mode: u8,
    pub color_copied: bool,
    pub palette_search: Entity<TextInput>,
    pub component_tab: ComponentEditorTab,
    pub board_revision: u64,
    cached_scene: Option<CachedBoardScene>,
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub scope: AtlasScope,
    pub page_display_mode: PageDisplayMode,
    pub viewport_mode: TraceViewportMode,
    pub focus_subgraph: bool,
    pub init_preview: Option<VaultInitPreview>,
    pub init_name_input: Entity<TextInput>,
    pub error_detail: Option<AtlasErrorDetail>,
    pub error_modal_open: bool,
    pub quick_create_open: bool,
    pub quick_create_kind: String,
    pub quick_create_page_type: String,
    pub quick_create_board_pos: Option<(f64, f64)>,
    pub quick_create_token_type: String,
    pub quick_create_name: Entity<TextInput>,
    pub quick_create_value: Entity<TextInput>,
    pub quick_create_seed_theme: bool,
    pub quick_create_error: Option<String>,
    pub delete_confirm_identity: Option<String>,
    pub port_picker_source: Option<(String, String)>,
    pub port_picker_new_name: Entity<TextInput>,
    pub conflict_review: Option<VaultConflictReview>,
    pub conflict_error: Option<String>,
    pub staged_review: Option<VaultStagedOperationReview>,
    pub staged_error: Option<String>,
    pub arrange_preview: Option<ArrangementJobResult>,
    pub asset_previews: HashMap<String, CachedAssetPreview>,
    pub rail_kind_filter: Option<String>,
    pub collapsed_rail_groups: HashSet<String>,
    pub diag_severity_filter: Option<DiagnosticSeverity>,
    pub collapsed_diag_groups: HashSet<String>,
    pub dismissed_diagnostics: HashSet<String>,
    pub skill_editor_mode: SkillEditorMode,
    pub skill_editor_input: Entity<TextInput>,
    pub skill_editor_identity: Option<String>,
    pub skill_editor_base: Option<graphite_core::vault::VaultResource>,
    pub skill_preview: SkillPreview,
    pub skill_prose: Option<ProseDraft>,
    pub pending_open_in_ink: Option<PendingInkOpen>,
    pub settings_manifest_name: Entity<TextInput>,
    pub settings_manifest_entry: Entity<TextInput>,
    pub saved_layout: Option<VaultCanvasLayout>,
    pub view_preset_name: Entity<TextInput>,
    pub inline_title_editing: bool,
    pub inline_title_input: Entity<TextInput>,
    pub add_element_open: bool,
    pub add_element_parent: Option<String>,
    pub add_element_label: Entity<TextInput>,
    pub add_element_type: String,
    pub add_element_component: Option<String>,
}

impl AtlasWorkspace {
    pub fn new(state: Arc<AppState>, cx: &mut Context<Self>) -> Self {
        let service = AtlasVaultService::new(Arc::clone(&state));
        let recent_vaults_path = state
            .storage
            .paths
            .config_dir
            .join("gpui-recent-vaults.json");
        let recent_vaults = load_recent_vaults(&recent_vaults_path);
        let rail_search = cx.new(|cx| TextInput::new(cx, "Filter resources…"));
        let component_picker_search = cx.new(|cx| TextInput::new(cx, "Search components…"));
        let palette_search = cx.new(|cx| TextInput::new(cx, "Search pages, resources, commands…"));
        let inline_edit_input = cx.new(|cx| {
            let mut input = TextInput::new(cx, "Value");
            input.multiline = true;
            input
        });
        let init_name_input = cx.new(|cx| TextInput::new(cx, "Vault name"));
        let quick_create_name = cx.new(|cx| TextInput::new(cx, "Resource name"));
        let quick_create_value = cx.new(|cx| TextInput::new(cx, "e.g. 200ms, 1.5, 1280px"));
        let font_picker_search = cx.new(|cx| TextInput::new(cx, "Search fonts…"));
        let entry_picker_search = cx.new(|cx| TextInput::new(cx, "Search pages…"));
        let port_picker_new_name = cx.new(|cx| TextInput::new(cx, "New page name"));
        let skill_editor_input = cx.new(|cx| {
            let mut input = TextInput::new(cx, "Markdown skill instructions…");
            input.multiline = true;
            input
        });
        let settings_manifest_name = cx.new(|cx| TextInput::new(cx, "Project name"));
        let settings_manifest_entry = cx.new(|cx| TextInput::new(cx, "page:home"));
        let view_preset_name = cx.new(|cx| TextInput::new(cx, "Saved view name"));
        let inline_title_input = cx.new(|cx| TextInput::new(cx, "Title"));
        let add_element_label = cx.new(|cx| TextInput::new(cx, "Element label"));

        let ws = Self {
            state,
            service,
            snapshot: None,
            board: empty_board(),
            board_fingerprint: None,
            board_busy: false,
            session: AtlasSessionController::default(),
            viewport: Viewport::default(),
            lens: AtlasLens::All,
            lens_menu_open: false,
            board_preferences: VaultBoardPreferences::default(),
            rail_open: true,
            rail_pinned: true,
            rail_progress: 1.0,
            rail_mode: RailMode::Resources,
            rail_settings_open: false,
            inspector_open: false,
            inspector_progress: 0.0,
            last_inspected_identity: None,
            palette_open: false,
            zoom_presets_open: false,
            palette_index: 0,
            selected: HashSet::new(),
            hovered_identity: None,
            component_drop_target: None,
            gesture: ActiveGesture::None,
            pan_tool: false,
            connect_tool: false,
            temporary_pan_previous: None,
            minimap_layout: Arc::new(Mutex::new(None)),
            offscreen_chips: Arc::new(Mutex::new(Vec::new())),
            canvas_origin: Arc::new(Mutex::new((0.0, 0.0))),
            inline_edit: None,
            inline_edit_input,
            edit_error: None,
            recent_vaults,
            recent_vault_rename_path: None,
            recent_vault_error: None,
            recent_vaults_path,
            drag_offsets: HashMap::new(),
            loading: false,
            error: None,
            status_notice: None,
            layer_error: None,
            request_generation: 0,
            rail_search,
            component_picker_open: false,
            component_picker_search,
            font_picker_open: false,
            font_picker_search,
            cached_system_fonts: Vec::new(),
            entry_picker_open: false,
            entry_picker_search,
            project_path_copied: false,
            variant_presets_open: false,
            parent_page_picker_open: false,
            trigger_picker_open: false,
            access_picker_open: false,
            color_format_mode: 0,
            color_copied: false,
            palette_search,
            component_tab: ComponentEditorTab::Overview,
            board_revision: 0,
            cached_scene: None,
            viewport_width: 960.0,
            viewport_height: 640.0,
            scope: AtlasScope::Board,
            page_display_mode: PageDisplayMode::default(),
            viewport_mode: TraceViewportMode::default(),
            focus_subgraph: false,
            init_preview: None,
            init_name_input,
            error_detail: None,
            error_modal_open: false,
            quick_create_open: false,
            quick_create_kind: "page".to_string(),
            quick_create_page_type: "page".to_string(),
            quick_create_board_pos: None,
            quick_create_token_type: "color".to_string(),
            quick_create_name,
            quick_create_value,
            quick_create_seed_theme: true,
            quick_create_error: None,
            delete_confirm_identity: None,
            port_picker_source: None,
            port_picker_new_name,
            conflict_review: None,
            conflict_error: None,
            staged_review: None,
            staged_error: None,
            arrange_preview: None,
            asset_previews: HashMap::new(),
            rail_kind_filter: None,
            collapsed_rail_groups: HashSet::new(),
            diag_severity_filter: None,
            collapsed_diag_groups: HashSet::new(),
            dismissed_diagnostics: HashSet::new(),
            skill_editor_mode: SkillEditorMode::default(),
            skill_editor_input,
            skill_editor_identity: None,
            skill_editor_base: None,
            skill_preview: SkillPreview::default(),
            skill_prose: None,
            pending_open_in_ink: None,
            settings_manifest_name,
            settings_manifest_entry,
            saved_layout: None,
            view_preset_name,
            inline_title_editing: false,
            inline_title_input,
            add_element_open: false,
            add_element_parent: None,
            add_element_label,
            add_element_type: "section".to_string(),
            add_element_component: None,
        };
        cx.observe(&ws.palette_search, |this, _input, cx| {
            this.palette_index = 0;
            cx.notify();
        })
        .detach();
        cx.observe(&ws.inline_edit_input, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&ws.component_picker_search, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&ws.skill_editor_input, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&ws.settings_manifest_name, |_, _, cx| cx.notify())
            .detach();
        let rename_owner = cx.entity().clone();
        ws.settings_manifest_name.update(cx, |input, _| {
            input.on_submit = Some(Box::new(move |_, _, cx| {
                rename_owner.update(cx, |this, cx| {
                    this.save_project_name(cx);
                });
            }));
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(500))
                    .await;
                let request = this.update(cx, |ws, _| {
                    if ws.loading || ws.board_busy {
                        return None;
                    }
                    ws.snapshot
                        .as_ref()
                        .map(|snapshot| (ws.service.clone(), snapshot.handle.clone()))
                });
                let Ok(Some((service, handle))) = request else {
                    if request.is_err() {
                        break;
                    }
                    continue;
                };
                let worker_handle = handle.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        let batch = service.poll_changes(&worker_handle)?;
                        let board = if batch.as_ref().is_some_and(|batch| {
                            batch.changed_paths.iter().any(|path| path == "board.json")
                        }) {
                            Some(service.read_board(&worker_handle)?)
                        } else {
                            None
                        };
                        Ok::<_, graphite_core::error::AppError>((batch, board))
                    })
                    .await;
                if this
                    .update(cx, |ws, cx| {
                        if ws.loading
                            || ws
                                .snapshot
                                .as_ref()
                                .is_none_or(|snapshot| snapshot.handle != handle)
                        {
                            return;
                        }
                        match result {
                            Ok((Some(batch), board)) => {
                                if ws
                                    .snapshot
                                    .as_ref()
                                    .is_some_and(|snapshot| snapshot.revision > batch.revision)
                                {
                                    return;
                                }
                                let live_ids: HashSet<String> = batch
                                    .snapshot
                                    .resources
                                    .iter()
                                    .map(|r| r.identity.clone())
                                    .collect();
                                let fps: HashMap<String, Option<String>> = batch
                                    .snapshot
                                    .resources
                                    .iter()
                                    .map(|r| (r.identity.clone(), Some(r.fingerprint.clone())))
                                    .collect();
                                ws.session.reconcile_with_snapshot(
                                    &batch.snapshot.root_path,
                                    &live_ids,
                                    &fps,
                                );
                                ws.snapshot = Some(batch.snapshot);
                                if !batch.changed_paths.is_empty() {
                                    ws.status_notice = Some(format!(
                                        "Vault refreshed ({} changed)",
                                        batch.changed_paths.len()
                                    ));
                                }
                                if !ws.board_busy
                                    && let Some(board) = board
                                {
                                    ws.board = board.board;
                                    ws.board_fingerprint = board.fingerprint;
                                }
                                ws.invalidate_scene();
                                cx.notify();
                            }
                            Err(err) => {
                                ws.layer_error = Some(err.to_string());
                                cx.notify();
                            }
                            _ => {}
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        ws
    }

    pub fn invalidate_scene(&mut self) {
        self.board_revision = self.board_revision.wrapping_add(1);
        self.cached_scene = None;
    }

    pub fn create_component(&mut self, cx: &mut Context<Self>) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let mut number = snapshot.resources.len() + 1;
        while snapshot
            .resources
            .iter()
            .any(|resource| resource.identity == format!("component:component-{number}"))
        {
            number += 1;
        }
        let id = format!("component-{number}");
        match self.service.create_resource(
            &snapshot.handle,
            "component",
            &id,
            Some("New Component"),
            None,
        ) {
            Ok(result) if result.conflict.is_none() => {
                let identity = result.identity;
                self.snapshot = Some(result.snapshot);
                self.selected.clear();
                self.selected.insert(identity.clone());
                self.inspector_open = true;
                self.invalidate_scene();
                cx.notify();
            }
            Ok(_) => {
                self.layer_error =
                    Some("Component creation conflicted with another change.".into());
                cx.notify();
            }
            Err(error) => {
                self.layer_error = Some(format!("Could not create component: {error}"));
                cx.notify();
            }
        }
    }

    pub fn begin_inline_edit(
        &mut self,
        identity: &str,
        field: &str,
        initial: &str,
        multiline: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.inline_edit.is_some() {
            self.save_resource_edit(cx);
            if self.inline_edit.is_some() {
                return;
            }
        }
        let Some(resource) = self.snapshot.as_ref().and_then(|snapshot| {
            snapshot
                .resources
                .iter()
                .find(|resource| resource.identity == identity)
        }) else {
            return;
        };
        if resource.stale || matches!(field, "id" | "kind") {
            return;
        }

        self.inline_edit_input.update(cx, |input, cx| {
            input.multiline = multiline;
            input.set_text(initial, cx);
        });
        self.inline_edit = Some(InlineResourceEdit {
            rail: false,
            initial: initial.to_owned(),
            identity: identity.to_string(),
            field: field.to_string(),
            fingerprint: resource.fingerprint.clone(),
            base: resource.value.clone(),
        });
        self.edit_error = None;
        let focus = self.inline_edit_input.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
        cx.notify();
    }

    pub fn save_resource_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.inline_edit.clone() else {
            return;
        };
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let handle = snapshot.handle.clone();
        let text = self.inline_edit_input.read(cx).text().to_string();
        if text == edit.initial {
            self.cancel_inline_edit(cx);
            return;
        }
        let patch = match build_inline_edit_patch(&edit.base, &edit.field, &text) {
            Ok(patch) => patch,
            Err(error) => {
                self.edit_error = Some(error);
                cx.notify();
                return;
            }
        };

        match self.service.apply_resource_patch(
            &handle,
            &edit.identity,
            patch,
            &edit.fingerprint,
            Some(edit.base),
        ) {
            Ok(result) if result.conflict.is_none() => {
                self.snapshot = Some(result.snapshot);
                self.inline_edit = None;
                self.edit_error = None;
                self.invalidate_scene();
            }
            Ok(_) => {
                self.edit_error = Some(
                    "Resource changed on disk. Cancel this edit and reopen it to review the latest version."
                        .into(),
                );
            }
            Err(error) => self.edit_error = Some(error.to_string()),
        }
        cx.notify();
    }

    pub fn cancel_inline_edit(&mut self, cx: &mut Context<Self>) {
        self.inline_edit = None;
        self.edit_error = None;
        cx.notify();
    }
    pub fn add_component_to_page(&mut self, component_identity: &str, cx: &mut Context<Self>) {
        let Some(target_identity) = self
            .selected
            .iter()
            .find(|id| id.starts_with("page:") || id.starts_with("component:"))
            .cloned()
        else {
            return;
        };
        if target_identity == component_identity {
            return;
        }
        self.add_component_to_specific_page(&target_identity, component_identity, cx);
    }

    pub fn add_component_to_specific_page(
        &mut self,
        page_identity: &str,
        component_identity: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        if page_identity == component_identity {
            return false;
        }
        let Some(snapshot) = self.snapshot.as_ref() else {
            return false;
        };
        let Some(page) = snapshot.resources.iter().find(|r| {
            r.identity == page_identity && matches!(r.kind.as_str(), "page" | "component")
        }) else {
            return false;
        };
        let Some(component) = snapshot
            .resources
            .iter()
            .find(|r| r.identity == component_identity && r.kind == "component")
        else {
            return false;
        };
        let key = if page.value.get("children").is_some() {
            "children"
        } else if page.value.get("composition").is_some() {
            "composition"
        } else {
            "children"
        };
        let mut children = page
            .value
            .get(key)
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        children.push(serde_json::json!({
            "id": format!("instance-{}-{stamp}", component.id),
            "type": "component",
            "name": component.name,
            "component": { "kind": "component", "id": component.id },
            "props": {}
        }));
        self.patch_resource(page_identity, serde_json::json!({ key: children }), cx);
        true
    }

    pub fn patch_resource(
        &mut self,
        identity: &str,
        patch: serde_json::Value,
        cx: &mut Context<Self>,
    ) {
        let Some(snapshot) = self.snapshot.as_ref() else {
            return;
        };
        let Some(resource) = snapshot.resources.iter().find(|r| r.identity == identity) else {
            return;
        };
        let handle = snapshot.handle.clone();
        let fingerprint = resource.fingerprint.clone();
        let base = resource.value.clone();
        match self
            .service
            .apply_resource_patch(&handle, identity, patch, &fingerprint, Some(base))
        {
            Ok(result) if result.conflict.is_none() => {
                self.snapshot = Some(result.snapshot);
                self.layer_error = None;
                self.invalidate_scene();
            }
            Ok(_) => {
                self.layer_error =
                    Some("Resource changed on disk. Reload it before editing.".into())
            }
            Err(error) => self.layer_error = Some(format!("Could not save page changes: {error}")),
        }
        cx.notify();
    }

    pub fn toggle_rail(&mut self, cx: &mut Context<Self>) {
        self.rail_open = !self.rail_open;
        self.rail_pinned = self.rail_open;
        cx.notify();
    }

    pub fn toggle_board_layer(
        &mut self,
        layer: fn(&mut VaultBoardPreferences) -> &mut bool,
        cx: &mut Context<Self>,
    ) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let result = self
            .service
            .read_session(&snapshot.handle)
            .and_then(|mut session| {
                let visible = layer(&mut session.board_preferences);
                *visible = !*visible;
                let preferences = session.board_preferences.clone();
                self.service.save_session(&snapshot.handle, session)?;
                Ok(preferences)
            });
        match result {
            Ok(preferences) => {
                self.board_preferences = preferences;
                self.invalidate_scene();
                self.layer_error = None;
            }
            Err(err) => self.layer_error = Some(format!("Could not save board visibility: {err}")),
        }
        cx.notify();
    }

    pub fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette_open = !self.palette_open;
        self.palette_index = 0;
        if self.palette_open {
            self.palette_search
                .update(cx, |input, cx| input.set_text("", cx));
            let focus = self.palette_search.read(cx).focus_handle.clone();
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    pub fn set_pan_tool(&mut self, pan: bool, cx: &mut Context<Self>) {
        self.temporary_pan_previous = None;
        self.pan_tool = pan;
        self.connect_tool = false;
        cx.notify();
    }

    pub fn begin_temporary_pan(&mut self, cx: &mut Context<Self>) {
        if self.temporary_pan_previous.is_some() {
            return;
        }
        self.temporary_pan_previous = Some((self.pan_tool, self.connect_tool));
        self.pan_tool = true;
        self.connect_tool = false;
        cx.notify();
    }

    pub fn end_temporary_pan(&mut self, cx: &mut Context<Self>) {
        if let Some((pan_tool, connect_tool)) = self.temporary_pan_previous.take() {
            self.pan_tool = pan_tool;
            self.connect_tool = connect_tool;
            cx.notify();
        }
    }

    pub fn set_connect_tool(&mut self, cx: &mut Context<Self>) {
        self.temporary_pan_previous = None;
        self.pan_tool = false;
        self.connect_tool = true;
        self.status_notice = Some("Drag a page row to a destination page".into());
        cx.notify();
    }

    pub fn connect_page_row(
        &mut self,
        source: &str,
        row: &str,
        target: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(snapshot) = self.snapshot.as_ref() else {
            return;
        };
        let Some(page) = snapshot.resources.iter().find(|resource| {
            resource.identity == source && resource.kind == "page" && !resource.stale
        }) else {
            return;
        };
        let Some(destination) = snapshot.resources.iter().find(|resource| {
            resource.identity == target && resource.kind == "page" && !resource.stale
        }) else {
            return;
        };
        let overlay = destination
            .value
            .get("presentation")
            .and_then(serde_json::Value::as_str)
            == Some("overlay");
        match crate::atlas::page_editor::build_page_connection_patch(
            &page.value,
            row,
            &destination.id,
            overlay,
        ) {
            Ok(patch) => self.patch_resource(source, patch, cx),
            Err(err) => {
                self.layer_error = Some(err);
                cx.notify();
            }
        }
    }

    pub fn zoom_at_center(&mut self, factor: f32, cx: &mut Context<Self>) {
        self.viewport.zoom_around_screen_point(
            self.viewport_width / 2.0,
            self.viewport_height / 2.0,
            factor,
        );
        cx.notify();
    }

    pub fn reset_zoom(&mut self, cx: &mut Context<Self>) {
        self.viewport.zoom = 1.0;
        cx.notify();
    }

    pub fn pan_board(&mut self, dx: f32, dy: f32, cx: &mut Context<Self>) {
        self.viewport.pan_x += dx;
        self.viewport.pan_y += dy;
        cx.notify();
    }

    pub fn center_selection(&mut self, cx: &mut Context<Self>) {
        let Some(scene) = self.current_scene() else {
            return;
        };
        let mut selected = (*scene).clone();
        selected
            .cards
            .retain(|card| self.selected.contains(&card.identity));
        if let Some(bounds) = selected.bounding_box() {
            self.viewport.pan_x =
                self.viewport_width / 2.0 - (bounds.x + bounds.width / 2.0) * self.viewport.zoom;
            self.viewport.pan_y =
                self.viewport_height / 2.0 - (bounds.y + bounds.height / 2.0) * self.viewport.zoom;
            cx.notify();
        }
    }

    pub fn center_entry(&mut self, cx: &mut Context<Self>) {
        let entry = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.entry.clone());
        let Some(entry) = entry else {
            return;
        };
        let Some(scene) = self.current_scene() else {
            return;
        };
        let Some(card) = scene.cards.iter().find(|card| card.identity == entry) else {
            return;
        };
        self.viewport.pan_x =
            self.viewport_width / 2.0 - (card.x + card.width / 2.0) * self.viewport.zoom;
        self.viewport.pan_y =
            self.viewport_height / 2.0 - (card.y + card.height / 2.0) * self.viewport.zoom;
        cx.notify();
    }

    pub fn palette_move(&mut self, delta: isize, cx: &mut Context<Self>) {
        if !self.palette_open {
            return;
        }
        let count = self.palette_entries(cx).len();
        if count == 0 {
            return;
        }
        let base = self.palette_index as isize;
        self.palette_index = (base + delta).rem_euclid(count as isize) as usize;
        cx.notify();
    }

    pub fn palette_confirm(&mut self, cx: &mut Context<Self>) {
        if !self.palette_open {
            return;
        }
        let entries = self.palette_entries(cx);
        if entries.is_empty() {
            return;
        }
        let index = self.palette_index.min(entries.len() - 1);
        let entry = entries[index].clone();
        self.execute_palette_entry(&entry, cx);
    }

    pub fn set_entry_page(&mut self, identity: &str, cx: &mut Context<Self>) {
        if let Some(snapshot) = &self.snapshot {
            match self.state.vaults.set_entry_page(&snapshot.handle, identity) {
                Ok(snapshot) => {
                    self.settings_manifest_entry
                        .update(cx, |input, cx| input.set_text(identity, cx));
                    self.snapshot = Some(snapshot);
                    self.invalidate_scene();
                    self.layer_error = None;
                }
                Err(error) => self.layer_error = Some(format!("Could not set entry page: {error}")),
            }
            cx.notify();
        }
    }

    pub fn set_project_name(&mut self, name: &str, cx: &mut Context<Self>) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(snapshot) = &self.snapshot {
            match self.service.set_project_name(&snapshot.handle, trimmed) {
                Ok(snapshot) => {
                    let updated_name = snapshot.name.clone();
                    self.settings_manifest_name
                        .update(cx, |input, cx| input.set_text(&updated_name, cx));
                    self.snapshot = Some(snapshot);
                    self.invalidate_scene();
                    self.layer_error = None;
                }
                Err(error) => {
                    self.layer_error = Some(format!("Could not rename project: {error}"));
                }
            }
            cx.notify();
        }
    }

    pub fn save_project_name(&mut self, cx: &mut Context<Self>) {
        let name = self
            .settings_manifest_name
            .read(cx)
            .text()
            .trim()
            .to_string();
        if !name.is_empty() {
            self.set_project_name(&name, cx);
        }
    }

    pub fn open_page_preview(&mut self, identity: &str, cx: &mut Context<Self>) {
        if !identity.starts_with("page:") {
            return;
        }
        self.selected.clear();
        self.selected.insert(identity.to_string());
        self.inspector_open = true;
        self.scope = AtlasScope::Resource(identity.to_string());
        self.gesture = ActiveGesture::None;
        cx.notify();
    }

    pub fn close_page_preview(&mut self, cx: &mut Context<Self>) {
        if matches!(self.scope, AtlasScope::Resource(_)) {
            self.scope = AtlasScope::Board;
            self.invalidate_scene();
            cx.notify();
        }
    }

    pub fn dismiss_overlays(&mut self, cx: &mut Context<Self>) {
        if self.init_preview.is_some() {
            self.cancel_initialize_vault(cx);
            return;
        }
        if self.error_modal_open {
            self.error_modal_open = false;
            cx.notify();
            return;
        }
        if self.font_picker_open {
            self.font_picker_open = false;
            cx.notify();
            return;
        }
        if self.entry_picker_open {
            self.entry_picker_open = false;
            cx.notify();
            return;
        }
        if self.lens_menu_open {
            self.lens_menu_open = false;
            cx.notify();
            return;
        }
        if self.parent_page_picker_open {
            self.parent_page_picker_open = false;
            cx.notify();
            return;
        }
        if self.trigger_picker_open {
            self.trigger_picker_open = false;
            cx.notify();
            return;
        }
        if self.access_picker_open {
            self.access_picker_open = false;
            cx.notify();
            return;
        }
        if matches!(self.scope, AtlasScope::Resource(_)) {
            self.close_page_preview(cx);
            return;
        }
        if self.quick_create_open {
            self.quick_create_open = false;
            self.quick_create_board_pos = None;
            self.quick_create_error = None;
            cx.notify();
            return;
        }
        if self.delete_confirm_identity.take().is_some()
            || self.port_picker_source.take().is_some()
            || self.conflict_review.take().is_some()
            || self.staged_review.take().is_some()
        {
            cx.notify();
            return;
        }
        if self.recent_vault_rename_path.is_some() {
            self.cancel_recent_vault_rename(cx);
            return;
        }
        if self.skill_prose.take().is_some() {
            self.layer_error = None;
            cx.notify();
            return;
        }
        if self.palette_open {
            self.palette_open = false;
            cx.notify();
            return;
        }
        if self.inline_edit.is_some() {
            self.cancel_inline_edit(cx);
            return;
        }
        if self.component_picker_open {
            self.component_picker_open = false;
            cx.notify();
            return;
        }
        if self.zoom_presets_open {
            self.zoom_presets_open = false;
            cx.notify();
            return;
        }
        self.inspector_open = false;
        self.inspector_progress = 0.0;
        self.last_inspected_identity = None;
        self.connect_tool = false;
        self.selected.clear();
        self.gesture = ActiveGesture::None;
        self.drag_offsets.clear();
        cx.notify();
    }

    pub fn flush_pending_saves(&mut self) -> Result<(), graphite_core::error::AppError> {
        if let Some(snap) = &self.snapshot {
            let live_ids = snap
                .resources
                .iter()
                .map(|resource| resource.identity.clone())
                .collect();
            self.session
                .reconcile_with_snapshot(&snap.root_path, &live_ids, &HashMap::new());
            let base = self.service.read_session(&snap.handle)?;
            let session = self.session.to_vault_session(base);
            self.service.save_session(&snap.handle, session)?;
        }
        Ok(())
    }

    pub fn open_vault_dialog(&mut self, cx: &mut Context<Self>) {
        self.choose_vault_folder(false, cx);
    }

    pub fn initialize_vault_dialog(&mut self, cx: &mut Context<Self>) {
        self.choose_vault_folder(true, cx);
    }

    fn choose_vault_folder(&mut self, initialize: bool, cx: &mut Context<Self>) {
        if self.loading || self.board_busy {
            return;
        }
        self.loading = true;
        self.request_generation += 1;
        let generation = self.request_generation;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let title = if initialize {
                        "Initialize Blueprint Vault"
                    } else {
                        "Open Blueprint Vault"
                    };
                    std::thread::spawn(move || pick_folder(title, None))
                        .join()
                        .unwrap_or_else(|_| {
                            Err(graphite_core::error::AppError::Infrastructure {
                                code: "DIALOG_ERROR",
                                message: "Folder picker thread failed".to_string(),
                            })
                        })
                })
                .await;
            let _ = this.update(cx, |ws, cx| {
                if ws.request_generation != generation {
                    return;
                }
                ws.loading = false;
                match result {
                    Ok(DialogOutcome::Selected(path)) if initialize => {
                        ws.preview_vault_initialization(path, cx)
                    }
                    Ok(DialogOutcome::Selected(path)) => ws.open_vault_path(&path, cx),
                    Ok(DialogOutcome::Cancelled) => cx.notify(),
                    Err(err) => ws.record_error(
                        "DIALOG_ERROR",
                        err.to_string(),
                        "atlas::choose_vault_folder",
                        false,
                        cx,
                    ),
                }
            });
        })
        .detach();
    }

    fn preview_vault_initialization(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.request_generation += 1;
        let req_gen = self.request_generation;
        self.loading = true;
        self.error = None;
        cx.notify();

        let service = self.service.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { service.preview_initialization(&path) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                if ws.request_generation != req_gen {
                    return;
                }
                ws.loading = false;
                match res {
                    Ok(preview) => {
                        let name = preview.manifest.name.clone();
                        ws.init_name_input.update(cx, |input, cx| {
                            input.set_text(&name, cx);
                        });
                        ws.init_preview = Some(preview);
                        cx.notify();
                    }
                    Err(err) => {
                        ws.record_error(
                            "INIT_PREVIEW_FAILED",
                            err.to_string(),
                            "atlas::initialize_vault_dialog",
                            true,
                            cx,
                        );
                    }
                }
            });
        })
        .detach();
    }

    pub fn confirm_initialize_vault(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = self.init_preview.clone() else {
            return;
        };
        let custom_name = self.init_name_input.read(cx).text().trim().to_string();
        let name_opt = if custom_name.is_empty() {
            None
        } else {
            Some(custom_name)
        };
        let root = PathBuf::from(&preview.root_path);
        self.init_preview = None;
        self.loading = true;
        self.request_generation += 1;
        let req_gen = self.request_generation;
        cx.notify();

        let service = self.service.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { service.initialize_vault(&root, name_opt.as_deref()) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                if ws.request_generation != req_gen {
                    return;
                }
                ws.loading = false;
                match res {
                    Ok(snap) => ws.apply_opened_snapshot(snap, cx),
                    Err(err) => ws.record_error(
                        "INIT_VAULT_FAILED",
                        err.to_string(),
                        "atlas::confirm_initialize_vault",
                        true,
                        cx,
                    ),
                }
            });
        })
        .detach();
    }

    pub fn cancel_initialize_vault(&mut self, cx: &mut Context<Self>) {
        self.init_preview = None;
        cx.notify();
    }

    pub fn open_vault_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.skill_draft_dirty(cx) {
            self.layer_error =
                Some("Save or discard the skill draft before opening another vault.".into());
            cx.notify();
            return;
        }
        if self.loading || self.board_busy {
            return;
        }
        self.request_generation += 1;
        let req_gen = self.request_generation;
        self.loading = true;
        self.error = None;
        cx.notify();

        let service = self.service.clone();
        let path_owned = path.to_path_buf();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { service.open_vault(&path_owned) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                if ws.request_generation != req_gen {
                    return;
                }
                ws.loading = false;
                match res {
                    Ok(snap) => ws.apply_opened_snapshot(snap, cx),
                    Err(err) => {
                        if ws.snapshot.is_some() {
                            ws.layer_error = Some(err.to_string());
                        } else {
                            ws.error = Some(err.to_string());
                        }
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub fn open_recent_vault(&mut self, path: &str, cx: &mut Context<Self>) {
        self.recent_vault_rename_path = None;
        self.open_vault_path(Path::new(path), cx);
    }

    pub fn begin_recent_vault_rename(
        &mut self,
        path: &str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.loading {
            return;
        }
        let save_path = path.to_string();
        let owner = cx.entity().clone();
        self.init_name_input.update(cx, |input, cx| {
            input.set_text(name, cx);
            input.on_submit = Some(Box::new(move |_, _, cx| {
                owner.update(cx, |this, cx| {
                    this.save_recent_vault_rename(&save_path, cx);
                });
            }));
        });
        self.recent_vault_rename_path = Some(path.to_string());
        self.recent_vault_error = None;
        let focus = self.init_name_input.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
        cx.notify();
    }

    pub fn save_recent_vault_rename(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.recent_vault_rename_path.as_deref() != Some(path) {
            return;
        }
        let name = self.init_name_input.read(cx).text().to_string();
        match rename_vault_manifest(path, &name) {
            Ok(name) => {
                if let Some(vault) = self
                    .recent_vaults
                    .iter_mut()
                    .find(|vault| vault.path == path)
                {
                    vault.name = name;
                }
                self.recent_vault_rename_path = None;
                self.recent_vault_error = None;
            }
            Err(error) => self.recent_vault_error = Some(error),
        }
        cx.notify();
    }

    pub fn cancel_recent_vault_rename(&mut self, cx: &mut Context<Self>) {
        self.recent_vault_rename_path = None;
        self.recent_vault_error = None;
        cx.notify();
    }

    pub fn forget_recent_suggestion(&mut self, path: &str, cx: &mut Context<Self>) {
        match forget_recent_vault(&self.recent_vaults_path, path) {
            Ok(recent_vaults) => {
                self.recent_vaults = recent_vaults;
                self.layer_error = None;
            }
            Err(error) => {
                self.layer_error = Some(format!("Could not update recent vaults: {error}"));
            }
        }
        cx.notify();
    }

    fn apply_opened_snapshot(&mut self, snap: VaultSnapshot, cx: &mut Context<Self>) {
        let handle = snap.handle.clone();
        let root_path = PathBuf::from(&snap.root_path);
        match remember_recent_vault(&self.recent_vaults_path, &root_path, &snap.name) {
            Ok(recent_vaults) => self.recent_vaults = recent_vaults,
            Err(error) => {
                self.layer_error = Some(format!(
                    "Vault opened, but its recent entry could not be saved: {error}"
                ));
            }
        }
        if let Ok(board_read) = self.service.read_board(&handle) {
            self.board = board_read.board;
            self.board_fingerprint = board_read.fingerprint;
        } else {
            self.board = empty_board();
            self.board_fingerprint = None;
        }
        self.board_preferences = VaultBoardPreferences::default();
        self.layer_error = None;
        self.error_detail = None;
        self.error_modal_open = false;
        self.asset_previews.clear();
        self.skill_editor_identity = None;
        self.skill_editor_base = None;
        self.skill_prose = None;
        self.skill_editor_mode = SkillEditorMode::default();
        self.skill_preview = SkillPreview::default();
        self.conflict_review = None;
        self.staged_review = None;
        self.arrange_preview = None;
        if let Ok(sess) = self.service.read_session(&handle) {
            self.session.apply_loaded_session(&sess);
            self.board_preferences = sess.board_preferences;
        }
        self.page_display_mode = match self.board_preferences.page_mode {
            VaultPageMode::Normal => PageDisplayMode::Normal,
            VaultPageMode::Compact => PageDisplayMode::Compact,
        };
        self.saved_layout = self.service.read_layout(&handle).ok();
        let snap_name = snap.name.clone();
        let snap_entry = snap.entry.clone().unwrap_or_default();
        self.settings_manifest_name
            .update(cx, |input, cx| input.set_text(&snap_name, cx));
        self.settings_manifest_entry
            .update(cx, |input, cx| input.set_text(&snap_entry, cx));
        self.snapshot = Some(snap);
        self.selected.clear();
        self.invalidate_scene();
        self.fit_all_cards(cx);
        cx.notify();
    }

    pub fn current_scene(&mut self) -> Option<Arc<BoardScene>> {
        let snap = self.snapshot.as_ref()?;
        let snap_rev = snap.revision;
        if self.cached_scene.as_ref().is_none_or(|cached| {
            cached.snapshot_revision != snap_rev
                || cached.board_revision != self.board_revision
                || cached.lens != self.lens
        }) {
            let projection = project_graph_with_viewport(
                snap,
                &self.board,
                self.lens,
                &self.board_preferences,
                &self.selected,
                self.viewport_mode,
            );
            let scene = Arc::new(BoardScene::from_projection(&projection, &HashMap::new()));
            self.cached_scene = Some(CachedBoardScene {
                snapshot_revision: snap_rev,
                board_revision: self.board_revision,
                lens: self.lens,
                projection,
                scene,
                drag_scene: None,
            });
        }

        self.cached_scene
            .as_mut()
            .map(|cached| cached.scene(&self.drag_offsets))
    }

    pub fn fit_all_cards(&mut self, cx: &mut Context<Self>) {
        if let Some(scene) = self.current_scene()
            && let Some(bounds) = scene.bounding_box()
        {
            self.viewport
                .fit_bounds(bounds, self.viewport_width, self.viewport_height, 48.0);
            cx.notify();
        }
    }

    pub fn group_selection(&mut self, cx: &mut Context<Self>) {
        if self.board_busy || self.selected.is_empty() {
            return;
        }
        let Some(scene) = self.current_scene() else {
            return;
        };
        let cards: Vec<_> = scene
            .cards
            .iter()
            .filter(|card| self.selected.contains(&card.identity))
            .collect();
        if cards.is_empty() {
            return;
        }
        let min_x = cards
            .iter()
            .map(|card| card.x)
            .fold(f32::INFINITY, f32::min);
        let min_y = cards
            .iter()
            .map(|card| card.y)
            .fold(f32::INFINITY, f32::min);
        let max_x = cards
            .iter()
            .map(|card| card.x + card.width)
            .fold(f32::NEG_INFINITY, f32::max);
        let max_y = cards
            .iter()
            .map(|card| card.y + card.height)
            .fold(f32::NEG_INFINITY, f32::max);
        let mut board = self.board.clone();
        let mut number = board.frames.len() + 1;
        while board
            .frames
            .iter()
            .any(|frame| frame.id == format!("group-{number}"))
        {
            number += 1;
        }
        let id = format!("group-{number}");
        board.frames.push(VaultBoardFrame {
            id: id.clone(),
            name: format!("Group {number}"),
            x: f64::from(min_x - 24.0),
            y: f64::from(min_y - 58.0),
            width: f64::from(max_x - min_x + 48.0),
            height: f64::from(max_y - min_y + 82.0),
            parent_frame_id: None,
            extra: Default::default(),
        });
        for card in cards {
            board
                .positions
                .entry(card.identity.clone())
                .or_insert_with(|| VaultBoardPosition {
                    x: f64::from(card.x),
                    y: f64::from(card.y),
                    parent_frame_id: None,
                    extra: Default::default(),
                })
                .parent_frame_id = Some(id.clone());
        }
        let Some(handle) = self
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.handle.clone())
        else {
            return;
        };
        let service = self.service.clone();
        let expected = self.board_fingerprint.clone();
        self.board_busy = true;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let batch = service.commit_board_arrangement(&handle, board, expected)?;
                    let board = service.read_board(&handle)?;
                    Ok::<_, graphite_core::error::AppError>((batch, board))
                })
                .await;
            let _ = this.update(cx, |ws, cx| {
                ws.board_busy = false;
                match result {
                    Ok((batch, board)) => {
                        if batch.conflict.is_some() {
                            ws.layer_error = Some("Board changed externally. Resolve the saved conflict before editing the board.".into());
                        } else if let Some(operation) = &batch.staged_operation && operation.status != "complete" {
                            ws.layer_error = Some(operation.failure.clone().unwrap_or_else(|| "Board edit was only partially applied. Review recovery diagnostics.".into()));
                        }
                        if ws
                            .snapshot
                            .as_ref()
                            .is_none_or(|current| current.revision <= batch.snapshot.revision)
                        {
                            ws.snapshot = Some(batch.snapshot);
                        }
                        ws.board = board.board;
                        ws.board_fingerprint = board.fingerprint;
                        ws.invalidate_scene();
                    }
                    Err(err) => ws.layer_error = Some(format!("Could not group selection: {err}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn arrange_board_async(&mut self, cx: &mut Context<Self>) {
        if self.board_busy {
            return;
        }
        let Some(origin_rev) = self.snapshot.as_ref().map(|s| s.revision) else {
            return;
        };
        let Some(scene) = self.current_scene() else {
            return;
        };
        let origin_fp = self.board_fingerprint.clone();
        let arrange_snapshot = self.snapshot.as_ref().unwrap().clone();
        let selected: Vec<String> = self.selected.iter().cloned().collect();
        let board_clone = self.board.clone();
        let Some(handle) = self
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.handle.clone())
        else {
            return;
        };
        let service = self.service.clone();
        self.board_busy = true;

        cx.spawn(async move |this, cx| {
            let job: ArrangementJobResult = cx
                .background_executor()
                .spawn(async move {
                    let pages: Vec<_> = arrange_snapshot.resources.iter().filter(|r| r.kind == "page").collect();
                    let components = arrange_snapshot.resources.iter().filter(|r| r.kind == "component")
                        .map(|r| (r.identity.as_str(), r)).collect();
                    let navigation = crate::atlas::page_flow::derive_page_flow_wires(
                        &pages, arrange_snapshot.entry.as_deref(), &components,
                    ).into_iter().map(|wire| (wire.from_page, wire.to_page)).collect::<Vec<_>>();
                    let prefs = graphite_core::vault::VaultBoardPreferences { navigation: true, conditions: true, components: true, assets: true, ..Default::default() };
                    let graph = crate::atlas::projection::project_graph(&arrange_snapshot, &board_clone, crate::atlas::presentation::AtlasLens::All, &prefs, &Default::default());
                    let mut connections = graph.wires.into_iter().map(|wire| (wire.from_identity, wire.to_identity)).collect::<Vec<_>>();
                    for resource in &arrange_snapshot.resources {
                        connections.extend(resource.references.iter().map(|target| (resource.identity.clone(), target.clone())));
                    }
                    let updated = compute_board_arrangement(&scene.cards, &selected, board_clone, &navigation, &connections, arrange_snapshot.entry.as_deref());
                    ArrangementJobResult {
                        origin_revision: origin_rev,
                        origin_fingerprint: origin_fp,
                        updated_board: updated,
                    }
                })
                .await;

            let can_commit = this.update(cx, |ws, cx| {
                let Some(current_snap) = &ws.snapshot else {
                    ws.board_busy = false;
                    return false;
                };
                if current_snap.handle != handle
                    || current_snap.revision != job.origin_revision
                    || ws.board_fingerprint != job.origin_fingerprint
                {
                    ws.board_busy = false;
                    ws.status_notice =
                        Some("Arrangement discarded because board changed".to_string());
                    cx.notify();
                    return false;
                }
                true
            });
            if !matches!(can_commit, Ok(true)) {
                return;
            }
            let result = cx
                .background_executor()
                .spawn(async move {
                    let batch = service.commit_board_arrangement(
                        &handle,
                        job.updated_board,
                        job.origin_fingerprint,
                    )?;
                    let board = service.read_board(&handle)?;
                    Ok::<_, graphite_core::error::AppError>((batch, board))
                })
                .await;
            let _ = this.update(cx, |ws, cx| {
                ws.board_busy = false;
                match result {
                    Ok((batch, board)) => {
                        if batch.conflict.is_some() {
                            ws.layer_error = Some("Board changed externally. Resolve the saved conflict before editing the board.".into());
                        } else if let Some(operation) = &batch.staged_operation && operation.status != "complete" {
                            ws.layer_error = Some(operation.failure.clone().unwrap_or_else(|| "Board edit was only partially applied. Review recovery diagnostics.".into()));
                        }
                        if ws
                            .snapshot
                            .as_ref()
                            .is_none_or(|current| current.revision <= batch.snapshot.revision)
                        {
                            ws.snapshot = Some(batch.snapshot);
                        }
                        ws.board = board.board;
                        ws.board_fingerprint = board.fingerprint;
                        ws.invalidate_scene();
                    }
                    Err(err) => ws.layer_error = Some(format!("Could not arrange board: {err}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn finish_pointer_gesture(&mut self, cx: &mut Context<Self>) {
        if matches!(self.gesture, ActiveGesture::None) {
            return;
        }
        if matches!(self.gesture, ActiveGesture::DragCards { .. }) {
            self.commit_drag_offsets(cx);
        }
        self.gesture = ActiveGesture::None;
        self.hovered_identity = None;
        self.component_drop_target = None;
        cx.notify();
    }

    pub fn commit_drag_offsets(&mut self, cx: &mut Context<Self>) {
        if self.drag_offsets.is_empty() || self.board_busy {
            return;
        }
        let Some(handle) = self.snapshot.as_ref().map(|snap| snap.handle.clone()) else {
            return;
        };
        // current_scene projects transient offsets. Read the original positions
        // before applying the drag once to cards without a saved position.
        let offsets = std::mem::take(&mut self.drag_offsets);
        let base_positions: HashMap<String, (f32, f32)> = self
            .current_scene()
            .map(|scene| {
                scene
                    .cards
                    .iter()
                    .map(|card| (card.identity.clone(), (card.x, card.y)))
                    .collect()
            })
            .unwrap_or_default();
        let mut next_board = self.board.clone();
        for (identity, (dx, dy)) in offsets {
            if let Some(pos) = next_board.positions.get_mut(&identity) {
                pos.x += f64::from(dx);
                pos.y += f64::from(dy);
            } else {
                let (bx, by) = base_positions
                    .get(&identity)
                    .copied()
                    .unwrap_or((60.0, 60.0));
                let (x, y) = (bx + dx, by + dy);
                next_board.positions.insert(
                    identity,
                    VaultBoardPosition {
                        x: f64::from(x),
                        y: f64::from(y),
                        parent_frame_id: None,
                        extra: Default::default(),
                    },
                );
            }
        }
        self.save_board_async(handle, next_board, cx);
    }

    fn save_board_async(&mut self, handle: String, next_board: VaultBoard, cx: &mut Context<Self>) {
        if self.board_busy {
            return;
        }
        let previous_board = std::mem::replace(&mut self.board, next_board.clone());
        let expected = self.board_fingerprint.clone();
        let service = self.service.clone();
        self.board_busy = true;
        self.invalidate_scene();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let committed = service.commit_board_arrangement(&handle, next_board, expected)?;
                    let board_read = if committed.conflict.is_none() {
                        service.read_board(&handle).ok()
                    } else {
                        None
                    };
                    Ok::<_, graphite_core::error::AppError>((committed, board_read))
                })
                .await;
            let _ = this.update(cx, |ws, cx| {
                ws.board_busy = false;
                match result {
                    Ok((committed, board_read)) => {
                        if ws
                            .snapshot
                            .as_ref()
                            .is_none_or(|current| current.revision <= committed.snapshot.revision)
                        {
                            ws.snapshot = Some(committed.snapshot);
                        }
                        if let Some(read) = board_read {
                            ws.board = read.board;
                            ws.board_fingerprint = read.fingerprint;
                        } else if let Some(conflict) = committed.conflict {
                            ws.board = previous_board;
                            ws.layer_error = Some(
                                "Board changed externally. Resolve the saved conflict before editing the board."
                                    .into(),
                            );
                            ws.open_conflict_review(&conflict.id, cx);
                        }
                    }
                    Err(err) => {
                        ws.board = previous_board;
                        ws.layer_error = Some(err.to_string());
                    }
                }
                ws.invalidate_scene();
                cx.notify();
            });
        })
        .detach();
    }

    pub fn undo_edit(&mut self, cx: &mut Context<Self>) {
        if self.board_busy {
            return;
        }
        let Some(handle) = self.snapshot.as_ref().map(|s| s.handle.clone()) else {
            return;
        };
        match self.service.undo_resource_edit(&handle) {
            Ok(res) => {
                let conflict_id = res.conflict.as_ref().map(|c| c.id.clone());
                if let Ok(board) = self.service.read_board(&res.snapshot.handle) {
                    self.board = board.board;
                    self.board_fingerprint = board.fingerprint;
                }
                self.selected.retain(|id| {
                    res.snapshot.resources.iter().any(|r| &r.identity == id)
                        || self.board.frames.iter().any(|f| &f.id == id)
                });
                if self
                    .last_inspected_identity
                    .as_ref()
                    .is_some_and(|id| !res.snapshot.resources.iter().any(|r| &r.identity == id))
                {
                    self.last_inspected_identity = self.selected.iter().next().cloned();
                }
                self.snapshot = Some(res.snapshot);
                if let Some(cid) = conflict_id {
                    self.open_conflict_review(&cid, cx);
                }
                self.invalidate_scene();
                cx.notify();
            }
            Err(graphite_core::error::AppError::Application { code, .. })
                if code == "UNDO_EMPTY" => {}
            Err(err) => {
                self.record_error(
                    "UNDO_FAILED",
                    format!("Undo failed: {err}"),
                    "atlas::undo_edit",
                    false,
                    cx,
                );
            }
        }
    }

    pub fn redo_edit(&mut self, cx: &mut Context<Self>) {
        if self.board_busy {
            return;
        }
        let Some(handle) = self.snapshot.as_ref().map(|s| s.handle.clone()) else {
            return;
        };
        match self.service.redo_resource_edit(&handle) {
            Ok(res) => {
                let conflict_id = res.conflict.as_ref().map(|c| c.id.clone());
                if let Ok(board) = self.service.read_board(&res.snapshot.handle) {
                    self.board = board.board;
                    self.board_fingerprint = board.fingerprint;
                }
                self.selected.retain(|id| {
                    res.snapshot.resources.iter().any(|r| &r.identity == id)
                        || self.board.frames.iter().any(|f| &f.id == id)
                });
                if self
                    .last_inspected_identity
                    .as_ref()
                    .is_some_and(|id| !res.snapshot.resources.iter().any(|r| &r.identity == id))
                {
                    self.last_inspected_identity = self.selected.iter().next().cloned();
                }
                self.snapshot = Some(res.snapshot);
                if let Some(cid) = conflict_id {
                    self.open_conflict_review(&cid, cx);
                }
                self.invalidate_scene();
                cx.notify();
            }
            Err(graphite_core::error::AppError::Application { code, .. })
                if code == "REDO_EMPTY" => {}
            Err(err) => {
                self.record_error(
                    "REDO_FAILED",
                    format!("Redo failed: {err}"),
                    "atlas::redo_edit",
                    false,
                    cx,
                );
            }
        }
    }

    pub fn delete_resource_by_id(&mut self, identity: &str, cx: &mut Context<Self>) {
        let Some(snap) = self.snapshot.clone() else {
            return;
        };
        if snap.entry.as_deref() == Some(identity) {
            self.record_error(
                "ENTRY_PAGE_PROTECTED",
                "Cannot delete the active entry page. Set another entry page first.",
                "atlas::delete_resource_by_id",
                false,
                cx,
            );
            return;
        }
        let fp = snap
            .resources
            .iter()
            .find(|r| r.identity == identity)
            .map(|r| r.fingerprint.clone())
            .unwrap_or_default();
        match self.service.delete_resource(&snap.handle, identity, &fp) {
            Ok(next_snap) => {
                self.selected.remove(identity);
                if self.last_inspected_identity.as_deref() == Some(identity) {
                    self.last_inspected_identity = self.selected.iter().next().cloned();
                }
                self.snapshot = Some(next_snap);
                self.invalidate_scene();
                cx.notify();
            }
            Err(err) => {
                self.record_error(
                    "DELETE_FAILED",
                    format!("Could not delete {identity}: {err}"),
                    "atlas::delete_resource_by_id",
                    false,
                    cx,
                );
            }
        }
    }

    pub fn delete_selected(&mut self, cx: &mut Context<Self>) {
        if self.inline_edit.is_some()
            || self.quick_create_open
            || self.palette_open
            || self.delete_confirm_identity.is_some()
            || self.port_picker_source.is_some()
            || self.conflict_review.is_some()
            || self.staged_review.is_some()
            || self.error_modal_open
            || self.init_preview.is_some()
            || self.selected.is_empty()
        {
            return;
        }
        let ids: Vec<String> = self.selected.iter().cloned().collect();
        let mut skipped_entry = false;
        for id in ids {
            if self.board.frames.iter().any(|f| f.id == id) {
                self.ungroup_frame(&id, cx);
                self.selected.remove(&id);
                continue;
            }
            if self.snapshot.as_ref().and_then(|s| s.entry.as_deref()) == Some(id.as_str()) {
                skipped_entry = true;
                continue;
            }
            self.delete_resource_by_id(&id, cx);
        }
        if skipped_entry {
            self.record_error(
                "ENTRY_PAGE_PROTECTED",
                "Cannot delete the active entry page. Set another entry page first.",
                "atlas::delete_selected",
                false,
                cx,
            );
        }
    }

    pub fn create_page(&mut self, cx: &mut Context<Self>) {
        let Some(snap) = &self.snapshot else {
            return;
        };
        let mut number = snap.resources.len() + 1;
        while snap
            .resources
            .iter()
            .any(|resource| resource.identity == format!("page:page-{number}"))
        {
            number += 1;
        }
        let id = format!("page-{number}");
        match self
            .service
            .create_resource(&snap.handle, "page", &id, Some("New Page"), None)
        {
            Ok(res) => {
                self.selected.clear();
                self.selected.insert(res.identity);
                self.snapshot = Some(res.snapshot);
                self.invalidate_scene();
                self.inspector_open = true;
                self.layer_error = None;
            }
            Err(error) => self.layer_error = Some(format!("Could not create page: {error}")),
        }
        cx.notify();
    }

    pub fn execute_palette_entry(&mut self, entry: &PaletteEntry, cx: &mut Context<Self>) {
        match &entry.kind {
            PaletteEntryKind::Lens(lens) => {
                self.lens = *lens;
                self.scope = AtlasScope::Board;
                self.invalidate_scene();
            }
            PaletteEntryKind::Command("fit") => self.fit_all_cards(cx),
            PaletteEntryKind::Command("arrange") => self.arrange_board_async(cx),
            PaletteEntryKind::Command("new_page") => self.create_resource_of_kind("page", "", cx),
            PaletteEntryKind::Command("new_component") => {
                self.create_resource_of_kind("component", "", cx)
            }
            PaletteEntryKind::Command("new_token") => self.create_resource_of_kind("token", "", cx),
            PaletteEntryKind::Command("new_theme") => self.create_resource_of_kind("theme", "", cx),
            PaletteEntryKind::Command("new_flow") => self.create_resource_of_kind("flow", "", cx),
            PaletteEntryKind::Command("new_data") => self.create_resource_of_kind("data", "", cx),
            PaletteEntryKind::Command("new_model") => self.create_resource_of_kind("model", "", cx),
            PaletteEntryKind::Command("new_endpoint") => {
                self.create_resource_of_kind("endpoint", "", cx)
            }
            PaletteEntryKind::Command("new_skill") => {
                self.create_resource_of_kind("documentation", "", cx)
            }
            PaletteEntryKind::Command("undo") => self.undo_edit(cx),
            PaletteEntryKind::Command("redo") => self.redo_edit(cx),
            PaletteEntryKind::Command("toggle_minimap") => {
                self.toggle_board_layer(|p| &mut p.minimap, cx);
            }
            PaletteEntryKind::Command("toggle_focus_subgraph") => {
                self.toggle_focus_subgraph(cx);
            }
            PaletteEntryKind::Resource(identity) => {
                self.select_and_focus_resource(identity, true, cx);
            }
            _ => {}
        }
        self.palette_open = false;
        self.palette_index = 0;
        cx.notify();
    }

    pub fn palette_entries(&self, cx: &gpui::App) -> Vec<PaletteEntry> {
        let Some(snap) = &self.snapshot else {
            return Vec::new();
        };
        let query = self.palette_search.read(cx).text();
        build_palette_entries(&snap.resources, query)
    }

    pub fn record_error(
        &mut self,
        code: impl Into<String>,
        message: impl Into<String>,
        source: impl Into<String>,
        fatal: bool,
        cx: &mut Context<Self>,
    ) {
        let msg = message.into();
        let code_str = code.into();
        let src_str = source.into();
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| format!("{}s", d.as_secs()))
            .unwrap_or_else(|_| "now".to_string());
        self.error_detail = Some(AtlasErrorDetail {
            code: code_str,
            message: msg.clone(),
            source: src_str,
            timestamp: ts,
        });
        if fatal {
            self.error = Some(msg);
        } else {
            self.layer_error = Some(msg);
        }
        cx.notify();
    }

    pub fn close_vault(&mut self, cx: &mut Context<Self>) {
        if let Some(snap) = self.snapshot.take() {
            let _ = self.service.close_vault(&snap.handle);
        }
        self.board = empty_board();
        self.board_fingerprint = None;
        self.selected.clear();
        self.cached_scene = None;
        self.init_preview = None;
        self.conflict_review = None;
        self.staged_review = None;
        self.arrange_preview = None;
        self.asset_previews.clear();
        self.scope = AtlasScope::Board;
        self.inspector_open = false;
        self.inspector_progress = 0.0;
        self.last_inspected_identity = None;
        self.inline_edit = None;
        self.edit_error = None;
        self.error = None;
        self.layer_error = None;
        self.status_notice = None;
        self.pending_open_in_ink = None;
        cx.notify();
    }

    pub fn set_scope(&mut self, scope: AtlasScope, cx: &mut Context<Self>) {
        self.scope = scope.clone();
        self.session.navigate(scope.clone());
        match scope {
            AtlasScope::DesignSystem => {
                self.lens = AtlasLens::Design;
                self.invalidate_scene();
            }
            AtlasScope::Board => {
                if self.lens == AtlasLens::Design {
                    self.lens = AtlasLens::All;
                    self.invalidate_scene();
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub fn open_resource_in_ink(&mut self, identity: &str, cx: &mut Context<Self>) {
        let Some(snap) = &self.snapshot else {
            return;
        };
        let Some(res) = snap.resources.iter().find(|r| r.identity == identity) else {
            return;
        };
        let path = PathBuf::from(&snap.root_path).join(&res.relative_path);
        let is_plain_doc = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "md" | "mdx" | "markdown" | "mdown" | "mkd" | "txt"
                )
            });
        if is_plain_doc {
            if path.is_file() {
                self.pending_open_in_ink = Some(PendingInkOpen::File(path));
                cx.notify();
            } else {
                self.status_notice = Some(format!("File not found: {}", res.relative_path));
                cx.notify();
            }
            return;
        }
        let content = skill_content(res);
        let markdown = if content.trim().is_empty() {
            format!("# {}\n", res.name)
        } else {
            content.to_string()
        };
        self.pending_open_in_ink = Some(PendingInkOpen::Markdown {
            title: res.name.clone(),
            content: markdown,
        });
        cx.notify();
    }

    fn save_board_layout(&mut self, next_board: VaultBoard, cx: &mut Context<Self>) {
        if let Some(snap) = &self.snapshot {
            let handle = snap.handle.clone();
            self.save_board_async(handle, next_board, cx);
        }
    }

    pub fn toggle_entry_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.entry_picker_open = !self.entry_picker_open;
        if self.entry_picker_open {
            self.entry_picker_search.update(cx, |input, cx| {
                input.set_text("", cx);
                window.focus(&input.focus_handle, cx);
            });
        }
        cx.notify();
    }

    pub fn copy_project_root_path(&mut self, path: &str, cx: &mut Context<Self>) {
        if crate::platform::clipboard::write_text(path).is_ok() {
            self.project_path_copied = true;
            cx.notify();
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(2))
                    .await;
                let _ = this.update(cx, |ws, cx| {
                    ws.project_path_copied = false;
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub fn copy_color_value(&mut self, value: &str, cx: &mut Context<Self>) {
        if crate::platform::clipboard::write_text(value).is_ok() {
            self.color_copied = true;
            cx.notify();
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(1500))
                    .await;
                let _ = this.update(cx, |ws, cx| {
                    ws.color_copied = false;
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub fn ensure_system_fonts_loaded(&mut self, cx: &mut Context<Self>) {
        if !self.cached_system_fonts.is_empty() {
            return;
        }
        let mut names: std::collections::BTreeSet<String> = cx
            .text_system()
            .all_font_names()
            .into_iter()
            .filter(|n| !n.trim().is_empty() && !n.starts_with('.'))
            .collect();
        if let Ok(catalog) =
            crate::settings::fonts::load_font_catalog(&self.state.storage.paths.data_dir)
        {
            for custom in catalog.custom {
                let _ = crate::settings::fonts::register_custom_font_into_gpui(&custom, cx);
                if !custom.family.trim().is_empty() {
                    names.insert(custom.family);
                }
            }
        }
        self.cached_system_fonts = names.into_iter().collect();
    }

    pub fn toggle_font_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_system_fonts_loaded(cx);
        self.font_picker_open = !self.font_picker_open;
        if self.font_picker_open {
            self.font_picker_search.update(cx, |input, cx| {
                input.set_text("", cx);
                window.focus(&input.focus_handle, cx);
            });
        }
        cx.notify();
    }

    pub fn import_font_files(&mut self, target_identity: Option<String>, cx: &mut Context<Self>) {
        use crate::platform::dialogs::{DialogOutcome, FileFilterSpec, pick_open_files};
        let filters = [FileFilterSpec {
            name: "Font files".to_string(),
            pattern: "*.ttf;*.otf;*.woff;*.woff2".to_string(),
        }];
        let Ok(DialogOutcome::Selected(paths)) =
            pick_open_files("Select Font File(s)", None, &filters)
        else {
            return;
        };
        if paths.is_empty() {
            return;
        }
        self.ensure_system_fonts_loaded(cx);
        let data_dir = self.state.storage.paths.data_dir.clone();
        let mut first_family: Option<String> = None;
        for path in paths {
            match crate::settings::fonts::import_and_register_font(&path, &data_dir, cx) {
                Ok(custom) => {
                    if !self.cached_system_fonts.contains(&custom.family) {
                        self.cached_system_fonts.push(custom.family.clone());
                    }
                    if first_family.is_none() {
                        first_family = Some(custom.family);
                    }
                }
                Err(err) => {
                    self.record_error(
                        "FONT_IMPORT_FAILED",
                        format!("Could not load font '{}': {err}", path.display()),
                        "atlas::import_font_files",
                        false,
                        cx,
                    );
                }
            }
        }
        self.cached_system_fonts.sort();
        self.cached_system_fonts.dedup();
        if let Some(family) = first_family {
            self.font_picker_open = false;
            if let Some(identity) = target_identity {
                let is_theme = identity.starts_with("theme:");
                let patch = if is_theme {
                    serde_json::json!({ "fontFamily": family })
                } else {
                    serde_json::json!({
                        "type": "typography",
                        "value": family,
                        "fontFamily": family
                    })
                };
                self.patch_resource(&identity, patch, cx);
            } else {
                self.quick_create_value.update(cx, |input, cx| {
                    input.set_text(&family, cx);
                });
                let empty_name = self.quick_create_name.read(cx).text().trim().is_empty();
                if empty_name {
                    self.quick_create_name.update(cx, |input, cx| {
                        input.set_text(&family, cx);
                    });
                }
            }
        }
        cx.notify();
    }

    pub fn set_viewport_mode(&mut self, mode: TraceViewportMode, cx: &mut Context<Self>) {
        if self.viewport_mode == mode {
            return;
        }
        self.viewport_mode = mode;
        self.invalidate_scene();
        cx.notify();
    }

    pub fn set_page_display_mode(&mut self, mode: PageDisplayMode, cx: &mut Context<Self>) {
        self.page_display_mode = mode;
        self.board_preferences.page_mode = match mode {
            PageDisplayMode::Normal => VaultPageMode::Normal,
            PageDisplayMode::Compact => VaultPageMode::Compact,
        };
        if let Some(snap) = &self.snapshot
            && let Ok(mut session) = self.service.read_session(&snap.handle)
        {
            session.board_preferences.page_mode = self.board_preferences.page_mode.clone();
            let _ = self.service.save_session(&snap.handle, session);
        }
        self.invalidate_scene();
        cx.notify();
    }

    pub fn toggle_focus_subgraph(&mut self, cx: &mut Context<Self>) {
        self.focus_subgraph = !self.focus_subgraph;
        cx.notify();
    }

    pub fn select_and_focus_resource(
        &mut self,
        identity: &str,
        open_inspector: bool,
        cx: &mut Context<Self>,
    ) {
        self.selected.clear();
        self.selected.insert(identity.to_string());
        self.session.open_resource_tab(identity);
        if open_inspector {
            self.inspector_open = true;
        }
        if let Some(scene) = self.current_scene()
            && let Some(card) = scene.cards.iter().find(|c| c.identity == identity)
        {
            let cx_world = card.x + card.width * 0.5;
            let cy_world = card.y + card.height * 0.5;
            self.viewport.pan_x = self.viewport_width * 0.5 - cx_world * self.viewport.zoom;
            self.viewport.pan_y = self.viewport_height * 0.5 - cy_world * self.viewport.zoom;
        }
        cx.notify();
    }

    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        if self.session.go_back() {
            self.scope = self.session.scope.clone();
            if let AtlasScope::Resource(ref id) = self.scope {
                let id = id.clone();
                self.selected.clear();
                self.selected.insert(id.clone());
                self.inspector_open = true;
                if let Some(scene) = self.current_scene()
                    && let Some(card) = scene.cards.iter().find(|c| c.identity == id)
                {
                    let cx_world = card.x + card.width * 0.5;
                    let cy_world = card.y + card.height * 0.5;
                    self.viewport.pan_x = self.viewport_width * 0.5 - cx_world * self.viewport.zoom;
                    self.viewport.pan_y =
                        self.viewport_height * 0.5 - cy_world * self.viewport.zoom;
                }
            }
            cx.notify();
        }
    }

    pub fn go_forward(&mut self, cx: &mut Context<Self>) {
        if self.session.go_forward() {
            self.scope = self.session.scope.clone();
            if let AtlasScope::Resource(ref id) = self.scope {
                let id = id.clone();
                self.selected.clear();
                self.selected.insert(id.clone());
                self.inspector_open = true;
                if let Some(scene) = self.current_scene()
                    && let Some(card) = scene.cards.iter().find(|c| c.identity == id)
                {
                    let cx_world = card.x + card.width * 0.5;
                    let cy_world = card.y + card.height * 0.5;
                    self.viewport.pan_x = self.viewport_width * 0.5 - cx_world * self.viewport.zoom;
                    self.viewport.pan_y =
                        self.viewport_height * 0.5 - cy_world * self.viewport.zoom;
                }
            }
            cx.notify();
        }
    }

    pub fn close_resource_tab(&mut self, identity: &str, cx: &mut Context<Self>) {
        self.session.close_resource_tab(identity);
        if let Some(active) = self.session.active_tab.clone() {
            self.selected.clear();
            self.selected.insert(active);
        }
        cx.notify();
    }

    pub fn open_design_quick_create(
        &mut self,
        kind: &str,
        token_type: &str,
        default_value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.quick_create_kind = kind.to_string();
        self.quick_create_board_pos = None;
        self.quick_create_token_type = token_type.to_string();
        self.quick_create_name
            .update(cx, |input, cx| input.set_text("", cx));
        self.quick_create_value
            .update(cx, |input, cx| input.set_text(default_value, cx));
        self.quick_create_error = None;
        self.quick_create_open = true;
        window.focus(&self.quick_create_name.read(cx).focus_handle.clone(), cx);
        cx.notify();
    }

    pub fn create_design_resource(
        &mut self,
        kind: &str,
        raw_name: &str,
        token_type: &str,
        raw_value: &str,
        seed_starter_theme: bool,
        cx: &mut Context<Self>,
    ) {
        let extra = match kind {
            "token" => {
                let trimmed = raw_value.trim();
                let value = if trimmed.is_empty() {
                    match token_type {
                        "color" => "#82A8F5",
                        "typography" => "Inter",
                        "spacing" => "16px",
                        "radius" => "8px",
                        "shadow" => "0 4px 12px rgba(0, 0, 0, 0.35)",
                        _ => "",
                    }
                } else {
                    trimmed
                };
                if token_type == "typography" {
                    Some(serde_json::json!({
                        "type": token_type,
                        "value": value,
                        "fontFamily": value,
                    }))
                } else if token_type == "radius" {
                    Some(serde_json::json!({
                        "type": token_type,
                        "value": value,
                        "cornerRadius": value,
                    }))
                } else {
                    Some(serde_json::json!({
                        "type": token_type,
                        "value": value,
                    }))
                }
            }
            "theme" => {
                if seed_starter_theme {
                    Some(serde_json::json!({
                        "tokens": {
                            "bg.canvas": "#0B0C0E",
                            "bg.surface": "#14161A",
                            "text.primary": "#F3F4F6",
                            "text.muted": "#8E95A2",
                            "accent": "#82A8F5",
                            "border": "#262A33"
                        },
                        "fontFamily": "Inter",
                        "cornerRadius": "8px"
                    }))
                } else {
                    Some(serde_json::json!({ "tokens": {} }))
                }
            }
            _ => None,
        };
        let effective_name = if raw_name.trim().is_empty() && kind == "token" {
            let trimmed = raw_value.trim();
            match token_type {
                "spacing" => {
                    let digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
                    if digits.is_empty() {
                        String::new()
                    } else {
                        format!("spacing-{digits}")
                    }
                }
                "radius" => {
                    let digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
                    if digits.is_empty() {
                        String::new()
                    } else {
                        format!("radius-{digits}")
                    }
                }
                "typography" if !trimmed.is_empty() => trimmed.to_string(),
                "shadow" => {
                    if trimmed.contains("0 1px 2px") {
                        "shadow-sm".to_string()
                    } else if trimmed.contains("0 4px 12px") {
                        "shadow-md".to_string()
                    } else if trimmed.contains("0 10px 24px") {
                        "shadow-lg".to_string()
                    } else if trimmed.contains("0 18px 36px") {
                        "shadow-xl".to_string()
                    } else {
                        String::new()
                    }
                }
                _ => String::new(),
            }
        } else {
            raw_name.to_string()
        };
        self.create_resource_with_extra(kind, &effective_name, extra, cx);
    }

    pub fn seed_starter_design_system(&mut self, cx: &mut Context<Self>) {
        self.create_design_resource("theme", "Base Theme", "color", "", true, cx);
        self.create_design_resource("token", "Accent Primary", "color", "#82A8F5", false, cx);
        self.create_design_resource("token", "Surface Dark", "color", "#14161A", false, cx);
        self.create_design_resource("token", "Body Font", "typography", "Inter", false, cx);
        self.create_design_resource("token", "Base Spacing", "spacing", "16px", false, cx);
        self.create_design_resource("token", "Card Radius", "radius", "8px", false, cx);
        self.inspector_open = false;
        self.selected.clear();
        self.fit_all_cards(cx);
    }

    pub fn create_page_of_type(
        &mut self,
        presentation: &str,
        raw_name: &str,
        cx: &mut Context<Self>,
    ) {
        let presentation = presentation.trim();
        if presentation.is_empty() || presentation == "page" {
            self.create_resource_of_kind("page", raw_name, cx);
            return;
        }
        let default_name = match presentation {
            "not-found" => "404 Not Found",
            "error" => "Error",
            "loading" => "Loading",
            "unauthorized" => "Unauthorized",
            "maintenance" => "Maintenance",
            "redirect" => "Redirect",
            "overlay" => "Overlay",
            _ => "Page",
        };
        let effective_name = if raw_name.trim().is_empty() {
            default_name
        } else {
            raw_name.trim()
        };
        let mut extra = serde_json::Map::new();
        extra.insert("presentation".into(), serde_json::json!(presentation));
        if presentation == "not-found"
            && let Some(snap) = &self.snapshot
        {
            let route_taken = |candidate: &str| {
                snap.resources.iter().any(|r| {
                    r.kind == "page"
                        && r.value
                            .get("route")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .is_some_and(|existing| {
                                existing == candidate || (candidate == "/*" && existing == "*")
                            })
                })
            };
            if !route_taken("/*") {
                extra.insert("route".into(), serde_json::json!("/*"));
            } else if !route_taken("/404") {
                extra.insert("route".into(), serde_json::json!("/404"));
            }
        }
        self.create_resource_with_extra(
            "page",
            effective_name,
            Some(serde_json::Value::Object(extra)),
            cx,
        );
    }

    pub fn create_resource_of_kind(&mut self, kind: &str, raw_name: &str, cx: &mut Context<Self>) {
        let extra = match kind {
            "documentation" => {
                let heading = raw_name.trim();
                if self.lens == AtlasLens::Skills {
                    let title = if heading.is_empty() { "Skill" } else { heading };
                    Some(serde_json::json!({
                        "category": "skill",
                        "content": format!("# {title}\n\nDescribe instructions here.\n")
                    }))
                } else {
                    let title = if heading.is_empty() {
                        "Document"
                    } else {
                        heading
                    };
                    Some(serde_json::json!({
                        "content": format!("# {title}\n\n")
                    }))
                }
            }
            "theme" => Some(serde_json::json!({ "tokens": {} })),
            "token" => Some(serde_json::json!({ "type": "string", "value": "" })),
            _ => None,
        };
        self.create_resource_with_extra(kind, raw_name, extra, cx);
    }

    fn create_resource_with_extra(
        &mut self,
        kind: &str,
        raw_name: &str,
        extra: Option<serde_json::Value>,
        cx: &mut Context<Self>,
    ) {
        if kind == "documentation" && self.skill_draft_dirty(cx) {
            self.layer_error =
                Some("Save or discard the skill draft before creating another.".into());
            cx.notify();
            return;
        }
        let Some(snap) = &self.snapshot else {
            return;
        };
        let label_base = raw_name.trim();
        let display_name = if label_base.is_empty() {
            let prefix = if kind == "token" {
                match extra
                    .as_ref()
                    .and_then(|e| e.get("type"))
                    .and_then(|v| v.as_str())
                {
                    Some("color") => "Color",
                    Some("typography") => "Font",
                    Some("spacing") => "Spacing",
                    Some("radius") => "Radius",
                    Some("shadow") => "Shadow",
                    _ => "Token",
                }
            } else if kind == "theme" {
                "Theme"
            } else {
                match kind {
                    "page" => "Page",
                    "component" => "Component",
                    "endpoint" => "Endpoint",
                    "data" => "Data",
                    "flow" => "Flow",
                    "documentation" => "Doc",
                    _ => "Resource",
                }
            };
            let mut n = 1usize;
            loop {
                let candidate = format!("{prefix} {n}");
                let exists = snap
                    .resources
                    .iter()
                    .any(|r| r.kind == kind && r.name.eq_ignore_ascii_case(&candidate));
                if !exists {
                    break candidate;
                }
                n += 1;
            }
        } else {
            label_base.to_string()
        };
        let slug: String = display_name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .to_string();
        let base_id = if slug.is_empty() {
            format!("{kind}-1")
        } else {
            slug
        };
        let mut id = base_id.clone();
        let mut suffix = 2usize;
        while snap
            .resources
            .iter()
            .any(|r| r.identity == format!("{kind}:{id}"))
        {
            id = format!("{base_id}-{suffix}");
            suffix += 1;
        }
        match self
            .service
            .create_resource(&snap.handle, kind, &id, Some(&display_name), extra)
        {
            Ok(res) => {
                self.snapshot = Some(res.snapshot);
                if self.scope == AtlasScope::Board
                    && let Some((bx, by)) = self.quick_create_board_pos.take()
                {
                    let mut next_board = self.board.clone();
                    next_board.positions.insert(
                        res.identity.clone(),
                        VaultBoardPosition {
                            x: bx.round(),
                            y: by.round(),
                            parent_frame_id: None,
                            extra: Default::default(),
                        },
                    );
                    self.board = next_board.clone();
                    self.save_board_layout(next_board, cx);
                }
                self.selected.clear();
                self.selected.insert(res.identity.clone());
                self.session.open_resource_tab(&res.identity);
                self.inspector_open = true;
                self.quick_create_open = false;
                self.quick_create_error = None;
                self.invalidate_scene();
            }
            Err(err) => {
                self.quick_create_error = Some(err.to_string());
                self.record_error(
                    "CREATE_RESOURCE_FAILED",
                    err.to_string(),
                    "atlas::create_resource_of_kind",
                    false,
                    cx,
                );
                return;
            }
        }
        cx.notify();
    }

    pub fn request_delete_resource(&mut self, identity: &str, cx: &mut Context<Self>) {
        if let Some(snap) = &self.snapshot
            && snap.entry.as_deref() == Some(identity)
        {
            self.record_error(
                "ENTRY_PAGE_PROTECTED",
                "Cannot delete the active entry page. Set another entry page first.",
                "atlas::request_delete_resource",
                false,
                cx,
            );
            return;
        }
        self.delete_confirm_identity = Some(identity.to_string());
        cx.notify();
    }

    pub fn confirm_delete_resource(&mut self, cx: &mut Context<Self>) {
        let Some(identity) = self.delete_confirm_identity.take() else {
            return;
        };
        self.delete_resource_by_id(&identity, cx);
    }

    pub fn toggle_frame_collapsed(&mut self, frame_id: &str, cx: &mut Context<Self>) {
        let mut board = self.board.clone();
        if let Some(frame) = board.frames.iter_mut().find(|f| f.id == frame_id) {
            let collapsed = frame
                .extra
                .get("collapsed")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            frame
                .extra
                .insert("collapsed".to_string(), serde_json::json!(!collapsed));
            self.save_board_layout(board, cx);
        }
    }

    pub fn fit_frame_to_contents(&mut self, frame_id: &str, cx: &mut Context<Self>) {
        let Some(scene) = self.current_scene() else {
            return;
        };
        let cards: Vec<_> = scene
            .cards
            .iter()
            .filter(|c| c.frame_id.as_deref() == Some(frame_id))
            .collect();
        if cards.is_empty() {
            return;
        }
        let min_x = cards.iter().map(|c| c.x).fold(f32::INFINITY, f32::min);
        let min_y = cards.iter().map(|c| c.y).fold(f32::INFINITY, f32::min);
        let max_x = cards
            .iter()
            .map(|c| c.x + c.width)
            .fold(f32::NEG_INFINITY, f32::max);
        let max_y = cards
            .iter()
            .map(|c| c.y + c.height)
            .fold(f32::NEG_INFINITY, f32::max);
        let mut board = self.board.clone();
        if let Some(frame) = board.frames.iter_mut().find(|f| f.id == frame_id) {
            frame.x = f64::from(min_x - 24.0);
            frame.y = f64::from(min_y - 58.0);
            frame.width = f64::from((max_x - min_x + 48.0).max(160.0));
            frame.height = f64::from((max_y - min_y + 82.0).max(120.0));
            self.save_board_layout(board, cx);
        }
    }

    pub fn ungroup_frame(&mut self, frame_id: &str, cx: &mut Context<Self>) {
        let mut board = self.board.clone();
        board.frames.retain(|f| f.id != frame_id);
        for pos in board.positions.values_mut() {
            if pos.parent_frame_id.as_deref() == Some(frame_id) {
                pos.parent_frame_id = None;
            }
        }
        self.save_board_layout(board, cx);
    }

    pub fn reparent_frame(
        &mut self,
        frame_id: &str,
        parent_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        if let Some(pid) = parent_id
            && would_create_frame_cycle(&self.board.frames, frame_id, pid)
        {
            self.record_error(
                "FRAME_CYCLE_BLOCKED",
                "Cannot nest a frame inside itself or a descendant frame.",
                "atlas::reparent_frame",
                false,
                cx,
            );
            return;
        }
        let mut board = self.board.clone();
        if let Some(frame) = board.frames.iter_mut().find(|f| f.id == frame_id) {
            frame.parent_frame_id = parent_id.map(str::to_string);
            self.save_board_layout(board, cx);
        }
    }

    pub fn align_selection(&mut self, mode: &str, cx: &mut Context<Self>) {
        if self.selected.len() < 2 {
            return;
        }
        let Some(scene) = self.current_scene() else {
            return;
        };
        let cards: Vec<_> = scene
            .cards
            .iter()
            .filter(|c| self.selected.contains(&c.identity))
            .collect();
        if cards.len() < 2 {
            return;
        }
        let min_x = cards.iter().map(|c| c.x).fold(f32::INFINITY, f32::min);
        let max_x = cards
            .iter()
            .map(|c| c.x + c.width)
            .fold(f32::NEG_INFINITY, f32::max);
        let min_y = cards.iter().map(|c| c.y).fold(f32::INFINITY, f32::min);
        let max_y = cards
            .iter()
            .map(|c| c.y + c.height)
            .fold(f32::NEG_INFINITY, f32::max);
        let mut board = self.board.clone();
        for card in cards {
            let entry = board
                .positions
                .entry(card.identity.clone())
                .or_insert_with(|| VaultBoardPosition {
                    x: f64::from(card.x),
                    y: f64::from(card.y),
                    parent_frame_id: card.frame_id.clone(),
                    extra: Default::default(),
                });
            match mode {
                "left" => entry.x = f64::from(min_x),
                "center_x" => entry.x = f64::from((min_x + max_x) * 0.5 - card.width * 0.5),
                "right" => entry.x = f64::from(max_x - card.width),
                "top" => entry.y = f64::from(min_y),
                "center_y" => entry.y = f64::from((min_y + max_y) * 0.5 - card.height * 0.5),
                "bottom" => entry.y = f64::from(max_y - card.height),
                _ => {}
            }
        }
        self.save_board_layout(board, cx);
    }

    pub fn distribute_selection(&mut self, horizontal: bool, cx: &mut Context<Self>) {
        if self.selected.len() < 3 {
            return;
        }
        let Some(scene) = self.current_scene() else {
            return;
        };
        let mut cards: Vec<_> = scene
            .cards
            .iter()
            .filter(|c| self.selected.contains(&c.identity))
            .collect();
        if cards.len() < 3 {
            return;
        }
        let mut board = self.board.clone();
        if horizontal {
            cards.sort_by(|a, b| a.x.total_cmp(&b.x));
            let first = cards[0].x;
            let last = cards[cards.len() - 1].x;
            let step = (last - first) / (cards.len() - 1) as f32;
            for (i, card) in cards.iter().enumerate() {
                let entry = board
                    .positions
                    .entry(card.identity.clone())
                    .or_insert_with(|| VaultBoardPosition {
                        x: f64::from(card.x),
                        y: f64::from(card.y),
                        parent_frame_id: card.frame_id.clone(),
                        extra: Default::default(),
                    });
                entry.x = f64::from(first + step * i as f32);
            }
        } else {
            cards.sort_by(|a, b| a.y.total_cmp(&b.y));
            let first = cards[0].y;
            let last = cards[cards.len() - 1].y;
            let step = (last - first) / (cards.len() - 1) as f32;
            for (i, card) in cards.iter().enumerate() {
                let entry = board
                    .positions
                    .entry(card.identity.clone())
                    .or_insert_with(|| VaultBoardPosition {
                        x: f64::from(card.x),
                        y: f64::from(card.y),
                        parent_frame_id: card.frame_id.clone(),
                        extra: Default::default(),
                    });
                entry.y = f64::from(first + step * i as f32);
            }
        }
        self.save_board_layout(board, cx);
    }

    pub fn open_port_destination_picker(
        &mut self,
        source_identity: &str,
        label: &str,
        cx: &mut Context<Self>,
    ) {
        self.port_picker_source = Some((source_identity.to_string(), label.to_string()));
        self.port_picker_new_name
            .update(cx, |input, cx| input.set_text("", cx));
        cx.notify();
    }

    pub fn connect_port_to_existing(&mut self, target_identity: &str, cx: &mut Context<Self>) {
        let Some((source_identity, label)) = self.port_picker_source.take() else {
            return;
        };
        let Some(snap) = &self.snapshot else {
            return;
        };
        let Some(res) = snap
            .resources
            .iter()
            .find(|r| r.identity == source_identity)
        else {
            return;
        };
        let target_id = target_identity
            .strip_prefix("page:")
            .unwrap_or(target_identity);
        let mut interactions = res
            .value
            .get("interactions")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        interactions.push(serde_json::json!({
            "id": format!("nav-{}", interactions.len() + 1),
            "trigger": "click",
            "label": label,
            "target": { "kind": "page", "id": target_id }
        }));
        self.patch_resource(
            &source_identity,
            serde_json::json!({ "interactions": interactions }),
            cx,
        );
    }

    pub fn connect_port_to_new_page(&mut self, cx: &mut Context<Self>) {
        let name = self.port_picker_new_name.read(cx).text().trim().to_string();
        if name.is_empty() {
            return;
        }
        let Some(snap) = &self.snapshot else {
            return;
        };
        let slug: String = name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .to_string();
        let id = if slug.is_empty() {
            format!("page-{}", snap.resources.len() + 1)
        } else {
            slug
        };
        if let Ok(created) =
            self.service
                .create_resource(&snap.handle, "page", &id, Some(&name), None)
        {
            self.snapshot = Some(created.snapshot);
            let target_identity = created.identity;
            self.connect_port_to_existing(&target_identity, cx);
        }
    }

    pub fn add_composition_row(
        &mut self,
        resource_identity: &str,
        parent_id: Option<&str>,
        element_type: &str,
        label: &str,
        component_ref: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let Some(snap) = &self.snapshot else {
            return;
        };
        let Some(res) = snap
            .resources
            .iter()
            .find(|r| r.identity == resource_identity)
        else {
            return;
        };
        let field = if res.value.get("children").is_some() {
            "children"
        } else {
            "composition"
        };
        let current = res
            .value
            .get(field)
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        let el_id = format!(
            "el-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or_default()
        );
        match add_composition_element(
            &current,
            parent_id,
            &el_id,
            element_type,
            label,
            component_ref,
        ) {
            Ok(next) => {
                self.patch_resource(resource_identity, serde_json::json!({ (field): next }), cx);
                self.add_element_open = false;
            }
            Err(err) => {
                self.record_error(
                    "COMPOSITION_ERROR",
                    err,
                    "atlas::add_composition_row",
                    false,
                    cx,
                );
            }
        }
    }

    pub fn remove_composition_row(
        &mut self,
        resource_identity: &str,
        element_id: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(snap) = &self.snapshot else {
            return;
        };
        let Some(res) = snap
            .resources
            .iter()
            .find(|r| r.identity == resource_identity)
        else {
            return;
        };
        let field = if res.value.get("children").is_some() {
            "children"
        } else {
            "composition"
        };
        let current = res
            .value
            .get(field)
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        let next = remove_composition_element(&current, element_id);
        self.patch_resource(resource_identity, serde_json::json!({ (field): next }), cx);
    }

    pub fn move_inspector_composition_row(
        &mut self,
        vault_handle: &str,
        identity: &str,
        fingerprint: &str,
        field: &str,
        from: usize,
        to: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(snapshot) = self.snapshot.as_ref() else {
            return;
        };
        if snapshot.handle != vault_handle {
            return;
        }
        let Some(resource) = snapshot.resources.iter().find(|r| r.identity == identity) else {
            return;
        };
        if resource.stale || resource.fingerprint != fingerprint {
            self.layer_error = Some("Composition changed. Try dragging again.".into());
            cx.notify();
            return;
        }
        if !matches!(field, "children" | "composition") {
            return;
        }
        let Some(rows) = resource.value.get(field).and_then(|value| value.as_array()) else {
            return;
        };
        let Some(next) = crate::atlas::composition::move_composition_row(rows, from, to) else {
            return;
        };
        self.patch_resource(identity, serde_json::json!({ (field): next }), cx);
    }

    pub fn reorder_composition_row(
        &mut self,
        resource_identity: &str,
        element_id: &str,
        delta: isize,
        cx: &mut Context<Self>,
    ) {
        let Some(snap) = &self.snapshot else {
            return;
        };
        let Some(res) = snap
            .resources
            .iter()
            .find(|r| r.identity == resource_identity)
        else {
            return;
        };
        let field = if res.value.get("children").is_some() {
            "children"
        } else {
            "composition"
        };
        let current = res
            .value
            .get(field)
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        let next = reorder_composition_element(&current, element_id, delta);
        self.patch_resource(resource_identity, serde_json::json!({ (field): next }), cx);
    }

    pub fn extract_component_from_row(
        &mut self,
        resource_identity: &str,
        element_label: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(snap) = &self.snapshot else {
            return;
        };
        let existing_ids: Vec<String> = snap
            .resources
            .iter()
            .filter(|r| r.kind == "component")
            .map(|r| r.id.clone())
            .collect();
        let dummy_el = serde_json::json!({ "id": "extracted", "label": element_label });
        if let Err(err) =
            validate_component_extraction(element_label, &existing_ids, Some(&dummy_el))
        {
            self.record_error(
                "EXTRACT_COMPONENT_INVALID",
                err,
                "atlas::extract_component_from_row",
                false,
                cx,
            );
            return;
        }
        let name = element_label.trim();
        self.create_resource_of_kind("component", name, cx);
        let _ = resource_identity;
    }

    pub fn ensure_asset_preview(&mut self, identity: &str, cx: &mut Context<Self>) {
        if self.asset_previews.contains_key(identity) {
            return;
        }
        let Some(snap) = &self.snapshot else {
            return;
        };
        let handle = snap.handle.clone();
        let identity_owned = identity.to_string();
        self.asset_previews
            .insert(identity_owned.clone(), CachedAssetPreview::Loading);
        let service = self.service.clone();
        cx.spawn(async move |this, cx| {
            let key_for_task = identity_owned.clone();
            let res = cx
                .background_executor()
                .spawn(async move { service.read_asset(&handle, &key_for_task) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                match res {
                    Ok(asset) => {
                        let bytes = base64_decode(&asset.content_base64);
                        let mime = asset.mime_type.to_lowercase();
                        let preview = if mime.contains("svg") {
                            match rasterize_safe_svg(&bytes, 512) {
                                Ok(raster) => {
                                    if let Some(rgba) = image::RgbaImage::from_raw(
                                        raster.width,
                                        raster.height,
                                        raster.rgba,
                                    ) {
                                        CachedAssetPreview::Image(Arc::new(RenderImage::new(vec![
                                            image::Frame::new(rgba),
                                        ])))
                                    } else {
                                        CachedAssetPreview::Failed("Invalid SVG raster".into())
                                    }
                                }
                                Err(err) => CachedAssetPreview::Failed(err.to_string()),
                            }
                        } else if mime.starts_with("image/") {
                            match image::load_from_memory(&bytes) {
                                Ok(dyn_img) => {
                                    let rgba = dyn_img.to_rgba8();
                                    let frame = image::Frame::new(rgba);
                                    let render = Arc::new(RenderImage::new(vec![frame]));
                                    CachedAssetPreview::Image(render)
                                }
                                Err(err) => CachedAssetPreview::Failed(err.to_string()),
                            }
                        } else {
                            let text = String::from_utf8_lossy(&bytes)
                                .chars()
                                .take(512)
                                .collect::<String>();
                            CachedAssetPreview::Text(text)
                        };
                        ws.asset_previews.insert(identity_owned, preview);
                    }
                    Err(err) => {
                        ws.asset_previews
                            .insert(identity_owned, CachedAssetPreview::Failed(err.to_string()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn replace_asset_dialog(&mut self, identity: &str, cx: &mut Context<Self>) {
        let Some(snap) = &self.snapshot else {
            return;
        };
        let expected_fp = snap
            .resources
            .iter()
            .find(|r| r.identity == identity)
            .map(|r| r.fingerprint.clone())
            .unwrap_or_default();
        match pick_open_file("Replace Asset", None, &[]) {
            Ok(DialogOutcome::Selected(path)) => {
                match self
                    .service
                    .replace_asset(&snap.handle, identity, &expected_fp, &path)
                {
                    Ok(next_snap) => {
                        self.snapshot = Some(next_snap);
                        self.asset_previews.remove(identity);
                        self.invalidate_scene();
                        self.status_notice = Some(format!(
                            "Replaced asset '{}'",
                            path.file_name().and_then(|n| n.to_str()).unwrap_or("asset")
                        ));
                    }
                    Err(err) => self.record_error(
                        "REPLACE_ASSET_FAILED",
                        err.to_string(),
                        "atlas::replace_asset_dialog",
                        false,
                        cx,
                    ),
                }
            }
            Ok(DialogOutcome::Cancelled) => {}
            Err(err) => self.record_error(
                "DIALOG_ERROR",
                err.to_string(),
                "atlas::replace_asset_dialog",
                false,
                cx,
            ),
        }
        cx.notify();
    }

    pub fn open_conflict_review(&mut self, conflict_id: &str, cx: &mut Context<Self>) {
        let Some(snap) = &self.snapshot else {
            return;
        };
        match self.service.inspect_conflict(&snap.handle, conflict_id) {
            Ok(review) => {
                self.conflict_review = Some(review);
                self.conflict_error = None;
            }
            Err(err) => self.record_error(
                "INSPECT_CONFLICT_FAILED",
                err.to_string(),
                "atlas::open_conflict_review",
                false,
                cx,
            ),
        }
        cx.notify();
    }

    pub fn resolve_active_conflict(&mut self, resolution: &str, cx: &mut Context<Self>) {
        let Some(snap) = &self.snapshot else {
            return;
        };
        let Some(review) = &self.conflict_review else {
            return;
        };
        let merged_value = if resolution == "merged" {
            let base = review
                .base_resource
                .as_ref()
                .unwrap_or(&serde_json::Value::Null);
            let ours = review
                .intended_resource
                .as_ref()
                .unwrap_or(&serde_json::Value::Null);
            let theirs = review
                .external_resource
                .as_ref()
                .unwrap_or(&serde_json::Value::Null);
            let merged = merge_resource_values(base, ours, theirs);
            if !merged.conflicts.is_empty() {
                self.conflict_error = Some(format!(
                    "Automatic merge still has overlapping fields: {}",
                    merged.conflicts.join(", ")
                ));
                cx.notify();
                return;
            }
            Some(merged.merged)
        } else {
            None
        };
        match self
            .service
            .resolve_conflict(&snap.handle, &review.id, resolution, merged_value)
        {
            Ok(res) => {
                self.snapshot = Some(res.snapshot);
                self.conflict_review = None;
                self.conflict_error = None;
                self.invalidate_scene();
            }
            Err(err) => {
                self.conflict_error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    pub fn open_staged_review(&mut self, operation_id: &str, cx: &mut Context<Self>) {
        let Some(snap) = &self.snapshot else {
            return;
        };
        match self
            .service
            .inspect_staged_operation(&snap.handle, operation_id, 64)
        {
            Ok(review) => {
                self.staged_review = Some(review);
                self.staged_error = None;
            }
            Err(err) => self.record_error(
                "INSPECT_STAGED_FAILED",
                err.to_string(),
                "atlas::open_staged_review",
                false,
                cx,
            ),
        }
        cx.notify();
    }

    pub fn resolve_active_staged(&mut self, resolution: &str, cx: &mut Context<Self>) {
        let Some(snap) = &self.snapshot else {
            return;
        };
        let Some(review) = &self.staged_review else {
            return;
        };
        match self
            .service
            .resolve_staged_operation(&snap.handle, &review.operation.id, resolution)
        {
            Ok(res) => {
                self.snapshot = Some(res.snapshot);
                self.staged_review = None;
                self.staged_error = None;
                self.invalidate_scene();
            }
            Err(err) => {
                self.staged_error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    pub fn select_skill(&mut self, identity: &str, cx: &mut Context<Self>) {
        if self.skill_editor_identity.as_deref() == Some(identity) {
            if !self.skill_draft_dirty(cx) {
                self.load_skill(identity, cx);
            }
            return;
        }
        if self.skill_draft_dirty(cx) {
            self.layer_error = Some("Save or discard the skill draft before switching.".into());
            cx.notify();
            return;
        }
        self.load_skill(identity, cx);
    }

    pub fn skill_draft_dirty(&self, cx: &gpui::App) -> bool {
        self.skill_prose
            .as_ref()
            .is_some_and(|draft| draft.is_changed(cx))
            || self
                .skill_editor_base
                .as_ref()
                .is_some_and(|base| self.skill_editor_input.read(cx).text() != skill_content(base))
    }

    pub fn load_skill(&mut self, identity: &str, cx: &mut Context<Self>) {
        let Some(resource) = self.snapshot.as_ref().and_then(|snap| {
            snap.resources
                .iter()
                .find(|r| r.identity == identity && is_skill_resource(r))
        }) else {
            return;
        };
        self.skill_editor_input
            .update(cx, |input, cx| input.set_text(skill_content(resource), cx));
        self.skill_editor_identity = Some(resource.identity.clone());
        self.skill_editor_base = Some(resource.clone());
        self.skill_prose = None;
        self.layer_error = None;
        cx.notify();
    }

    pub fn save_skill_content(&mut self, cx: &mut Context<Self>) {
        if !self.apply_skill_prose(cx) {
            return;
        }
        let (Some(snapshot), Some(base)) = (&self.snapshot, &self.skill_editor_base) else {
            return;
        };
        let text = self.skill_editor_input.read(cx).text();
        if text == skill_content(base) {
            return;
        }
        let identity = base.identity.clone();
        match self.service.apply_resource_patch(
            &snapshot.handle,
            &identity,
            serde_json::json!({ (skill_content_field(base)): text }),
            &base.fingerprint,
            Some(base.value.clone()),
        ) {
            Ok(result) if result.conflict.is_none() => {
                self.snapshot = Some(result.snapshot);
                self.load_skill(&identity, cx);
                self.invalidate_scene();
                self.status_notice = Some("Skill saved".into());
            }
            Ok(result) => {
                self.snapshot = Some(result.snapshot);
                self.layer_error = Some("Skill changed on disk. Review the vault conflict.".into());
            }
            Err(error) => self.layer_error = Some(format!("Could not save skill: {error}")),
        }
        cx.notify();
    }

    pub fn set_skill_editor_mode(
        &mut self,
        identity: &str,
        mode: SkillEditorMode,
        cx: &mut Context<Self>,
    ) {
        if self.skill_editor_mode == SkillEditorMode::InPlace && !self.apply_skill_prose(cx) {
            return;
        }
        self.select_skill(identity, cx);
        if self.skill_editor_identity.as_deref() == Some(identity) {
            self.skill_editor_mode = mode;
            cx.notify();
        }
    }

    pub fn begin_skill_prose(
        &mut self,
        hit: ProseHit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.skill_prose.is_some() {
            return;
        }
        let raw = self.skill_editor_input.read(cx).text();
        let Some(target) = ProseTarget::find(raw, hit.block, hit.context, hit.run, &hit.text)
        else {
            self.layer_error =
                Some("This text uses Markdown structure that requires source editing.".into());
            cx.notify();
            return;
        };
        self.skill_prose = Some(ProseDraft::begin(
            target,
            hit.cursor,
            |_, cx| cx.notify(),
            |this: &mut Self, cx| {
                this.apply_skill_prose(cx);
            },
            window,
            cx,
        ));
        cx.notify();
    }

    fn apply_skill_prose(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(edit) = &self.skill_prose else {
            return true;
        };
        if edit.is_changed(cx) {
            let raw = self.skill_editor_input.read(cx).text();
            let Some(content) = edit.rewrite(raw, cx) else {
                self.layer_error =
                    Some("Enter text that keeps the current Markdown block intact.".into());
                cx.notify();
                return false;
            };
            self.skill_editor_input
                .update(cx, |input, cx| input.set_text(content, cx));
        }
        self.skill_prose = None;
        self.layer_error = None;
        cx.notify();
        true
    }

    pub fn save_manifest_settings(&mut self, cx: &mut Context<Self>) {
        let Some(snap) = &self.snapshot else {
            return;
        };
        let entry = self
            .settings_manifest_entry
            .read(cx)
            .text()
            .trim()
            .to_string();
        if !entry.is_empty() {
            self.set_entry_page(&entry, cx);
        } else {
            let _ = snap;
        }
        cx.notify();
    }

    pub fn save_view_preset(&mut self, cx: &mut Context<Self>) {
        let Some(snap) = &self.snapshot else {
            return;
        };
        let name = self.view_preset_name.read(cx).text().trim().to_string();
        if name.is_empty() {
            return;
        }
        let mut layout = self.saved_layout.clone().unwrap_or(VaultCanvasLayout {
            version: 1,
            positions: Default::default(),
            saved_views: Vec::new(),
            visual_groups: Vec::new(),
        });
        let id = format!("view-{}", layout.saved_views.len() + 1);
        layout
            .saved_views
            .push(graphite_core::vault::VaultSavedView {
                id,
                name,
                lens: self.lens.label().to_string(),
                focus_identity: self.selected.iter().next().cloned(),
            });
        if self
            .service
            .save_layout(&snap.handle, layout.clone())
            .is_ok()
        {
            self.saved_layout = Some(layout);
            self.view_preset_name
                .update(cx, |input, cx| input.set_text("", cx));
        }
        cx.notify();
    }

    pub fn apply_view_preset(
        &mut self,
        view: &graphite_core::vault::VaultSavedView,
        cx: &mut Context<Self>,
    ) {
        if let Some(lens) = AtlasLens::ALL
            .iter()
            .copied()
            .find(|l| l.label().eq_ignore_ascii_case(&view.lens))
        {
            self.lens = lens;
        }
        self.invalidate_scene();
        if let Some(focus_id) = &view.focus_identity {
            self.select_and_focus_resource(focus_id, false, cx);
        } else {
            cx.notify();
        }
    }
}

fn base64_decode(input: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => continue,
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    out
}
