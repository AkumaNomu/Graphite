use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, div, point, px,
};
use graphite_core::backup::{
    export_workspace_bundle, restore_workspace_bundle, run_cache_and_log_maintenance,
};
use graphite_core::fonts::FontCatalog;
use graphite_core::search::{SearchIndexStatus, get_search_index_status, rebuild_search_index};
use graphite_core::state::AppState;
use graphite_core::storage::settings::UiDensity;
use graphite_core::ui_preferences::{
    DEFAULT_TYPESET_FONT_FAMILY, DocumentWidth, SUPPORTED_UI_SCALES, TypesetTypographyPatch,
};

use crate::app::actions::{CUSTOMIZABLE_SHORTCUTS, normalize_shortcut_combo};
use crate::app::theme::{GraphiteTheme, SETTINGS_RAIL_WIDTH_PX, scale_px};
use crate::atlas::AtlasWorkspace;
use crate::platform::clipboard;
use crate::platform::dialogs::{DialogOutcome, FileFilterSpec, pick_open_file, pick_save_file};
use crate::platform::open::open_directory;
use crate::settings::fonts::{import_and_register_font, load_font_catalog};
use crate::settings::preferences::{SettingsCategory, SettingsPreferencesController};
use crate::settings::shortcuts::{
    capture_keystroke_combo, clean_shortcut_overrides, detect_shortcut_conflicts,
    effective_drafts_from_settings, global_shortcut_conflict_label,
    workspace_shortcut_conflict_label,
};
use crate::typeset::markdown::parse_markdown_to_document;
use crate::typeset::reader::render_document_blocks;
use crate::ui::controls::{ButtonSize, ButtonVariant, action_button, error_banner, switch_control};
use crate::ui::icons::{IconKind, render_icon};
use crate::ui::overlays::modal_backdrop;
use crate::ui::text_input::{TextInput, render_input_box};

struct SettingsTooltip(String);

impl Render for SettingsTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let theme = GraphiteTheme::default();
        div()
            .px(px(8.0))
            .py(px(5.0))
            .rounded(px(4.0))
            .border_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_surface)
            .font_family(crate::app::theme::mono_font_family())
            .text_size(px(11.0))
            .text_color(theme.text_primary)
            .child(self.0.clone())
    }
}

fn clean_display_path(raw: &str) -> String {
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        raw.to_string()
    }
}

fn split_path_display(full: &str, shared_base: &str) -> (String, String) {
    let base_with_sep = if shared_base.ends_with(['\\', '/']) {
        shared_base.to_string()
    } else {
        let sep = if full.contains('\\') { '\\' } else { '/' };
        format!("{shared_base}{sep}")
    };
    if let Some(tail) = full.strip_prefix(&base_with_sep)
        && !tail.is_empty()
    {
        return (base_with_sep, tail.to_string());
    }
    if let Some(idx) = full.rfind(['\\', '/'])
        && idx + 1 < full.len()
    {
        return (full[..=idx].to_string(), full[idx + 1..].to_string());
    }
    (String::new(), full.to_string())
}

fn format_human_timestamp(iso: &str) -> String {
    let trimmed = iso.trim();
    let Some((date_part, time_part)) = trimmed.split_once('T') else {
        return trimmed.to_string();
    };
    let mut date_it = date_part.split('-');
    let (Some(y), Some(m), Some(d)) = (
        date_it.next().and_then(|s| s.parse::<i64>().ok()),
        date_it.next().and_then(|s| s.parse::<u32>().ok()),
        date_it.next().and_then(|s| s.parse::<u32>().ok()),
    ) else {
        return trimmed.to_string();
    };
    let time_clean = time_part.trim_end_matches('Z');
    let time_hms = time_clean.split('.').next().unwrap_or(time_clean);
    let mut time_it = time_hms.split(':');
    let (Some(hh), Some(mm), Some(ss)) = (
        time_it.next().and_then(|s| s.parse::<i64>().ok()),
        time_it.next().and_then(|s| s.parse::<i64>().ok()),
        time_it.next().and_then(|s| s.parse::<i64>().ok()),
    ) else {
        return trimmed.to_string();
    };
    let y_adj = y - if m <= 2 { 1 } else { 0 };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = y_adj - era * 400;
    let mp = (m as i64) + if m > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + (d as i64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let ts_secs = days * 86_400 + hh * 3_600 + mm * 60 + ss;
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(ts_secs);
    let delta = now_secs - ts_secs;
    if (0..60).contains(&delta) {
        return "Just now".to_string();
    }
    if (60..3_600).contains(&delta) {
        let mins = delta / 60;
        return if mins == 1 {
            "1 minute ago".to_string()
        } else {
            format!("{mins} minutes ago")
        };
    }
    if (3_600..86_400).contains(&delta) {
        let hrs = delta / 3_600;
        return if hrs == 1 {
            "1 hour ago".to_string()
        } else {
            format!("{hrs} hours ago")
        };
    }
    if (86_400..172_800).contains(&delta) {
        return "Yesterday".to_string();
    }
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month_name = MONTHS.get((m.saturating_sub(1)) as usize).unwrap_or(&"");
    format!("{month_name} {d}, {y} · {hh:02}:{mm:02} UTC")
}

const TYPESET_PREVIEW_MD: &str = "\
# A quieter workspace\n\n\
The **Ink reader** uses the same Markdown renderer here as it does for your documents. Adjust font, spacing, and reading width above to preview your changes.\n\n\
## Clear hierarchy\n\n\
Readable line lengths and consistent spacing make longer notes easier to follow.\n";

pub struct SettingsWorkspace {
    pub state: Arc<AppState>,
    pub atlas: Entity<AtlasWorkspace>,
    pub focus_handle: FocusHandle,
    pub prefs: SettingsPreferencesController,
    pub active_category: SettingsCategory,
    pub font_catalog: FontCatalog,
    pub font_search: Entity<TextInput>,
    pub shortcut_search: Entity<TextInput>,
    pub editor_path_input: Entity<TextInput>,
    pub shortcut_drafts: BTreeMap<String, String>,
    pub quick_capture_draft: String,
    pub recording_shortcut: Option<String>,
    pub collapsed_groups: BTreeSet<&'static str>,
    pub search_status: Option<SearchIndexStatus>,
    pub rebuilding_index: bool,
    pub running_maintenance: bool,
    pub advanced_paths_open: bool,
    pub copied_path_label: Option<String>,
    pub copied_gen: u64,
    pub pending_restore_path: Option<PathBuf>,
    pub scroll_handle: ScrollHandle,
    pub request_back: bool,
    pub shortcuts_changed: bool,
    pub inline_error: Option<String>,
    pub status_message: Option<String>,
    pub error: Option<String>,
}

impl SettingsWorkspace {
    pub fn new(
        state: Arc<AppState>,
        atlas: Entity<AtlasWorkspace>,
        cx: &mut Context<Self>,
    ) -> Self {
        let font_catalog =
            load_font_catalog(&state.storage.paths.data_dir).unwrap_or(FontCatalog {
                installed: vec![
                    DEFAULT_TYPESET_FONT_FAMILY.to_string(),
                    "Inter".to_string(),
                    "Space Grotesk".to_string(),
                    "IBM Plex Mono".to_string(),
                    "Cantarell".to_string(),
                    "Host Grotesk".to_string(),
                    "Segoe UI".to_string(),
                    "Georgia".to_string(),
                ],
                custom: Vec::new(),
            });
        let prefs = SettingsPreferencesController::new(Arc::clone(&state));
        let app_settings = prefs.app_settings();
        let shortcut_drafts = effective_drafts_from_settings(&app_settings.shortcuts);
        let quick_capture_draft = app_settings.quick_capture_shortcut.clone();

        let font_search = cx.new(|cx| TextInput::new(cx, "Search installed fonts"));
        let shortcut_search = cx.new(|cx| TextInput::new(cx, "Search shortcuts"));
        let editor_path_input = cx.new(|cx| {
            let mut input = TextInput::new(cx, "code.exe");
            if let Some(p) = &app_settings.preferred_editor_path {
                input.set_text(p.clone(), cx);
            }
            input
        });
        let search_status = get_search_index_status(&state.storage.db).ok();

        cx.observe(&font_search, |_, _, cx| cx.notify()).detach();
        cx.observe(&shortcut_search, |_, _, cx| cx.notify())
            .detach();

        cx.observe(&atlas, |_, _, cx| cx.notify()).detach();

        Self {
            state,
            atlas,
            focus_handle: cx.focus_handle(),
            prefs,
            active_category: SettingsCategory::Appearance,
            font_catalog,
            font_search,
            shortcut_search,
            editor_path_input,
            shortcut_drafts,
            quick_capture_draft,
            recording_shortcut: None,
            collapsed_groups: BTreeSet::new(),
            search_status,
            rebuilding_index: false,
            running_maintenance: false,
            advanced_paths_open: false,
            copied_path_label: None,
            copied_gen: 0,
            pending_restore_path: None,
            scroll_handle: ScrollHandle::new(),
            request_back: false,
            shortcuts_changed: false,
            inline_error: None,
            status_message: None,
            error: None,
        }
    }

    pub fn dismiss_overlays(&mut self, cx: &mut Context<Self>) -> bool {
        let dismissed =
            self.recording_shortcut.take().is_some() || self.pending_restore_path.take().is_some();
        if dismissed {
            cx.notify();
        }
        dismissed
    }

    fn reload_all(&mut self, cx: &mut Context<Self>) {
        self.inline_error = None;
        self.error = None;
        let app_settings = self.prefs.app_settings();
        self.shortcut_drafts = effective_drafts_from_settings(&app_settings.shortcuts);
        self.quick_capture_draft = app_settings.quick_capture_shortcut.clone();
        self.editor_path_input.update(cx, |input, cx| {
            input.set_text(app_settings.preferred_editor_path.unwrap_or_default(), cx);
        });
        if let Ok(cat) = load_font_catalog(&self.state.storage.paths.data_dir) {
            self.font_catalog = cat;
        }
        self.search_status = get_search_index_status(&self.state.storage.db).ok();
        cx.notify();
    }

    fn select_category(&mut self, cat: SettingsCategory, cx: &mut Context<Self>) {
        self.active_category = cat;
        if cat == SettingsCategory::Project {
            self.atlas.update(cx, |atlas, cx| {
                let entry = atlas
                    .snapshot
                    .as_ref()
                    .and_then(|snap| snap.entry.clone())
                    .unwrap_or_default();
                atlas
                    .settings_manifest_entry
                    .update(cx, |input, cx| input.set_text(entry, cx));
            });
        }
        self.recording_shortcut = None;
        self.scroll_handle.set_offset(point(px(0.0), px(0.0)));
        if cat == SettingsCategory::Storage {
            self.search_status = get_search_index_status(&self.state.storage.db).ok();
        }
        cx.notify();
    }

    fn apply_result<T>(&mut self, res: Result<T, graphite_core::error::AppError>, ok_msg: &str) {
        match res {
            Ok(_) => {
                self.error = None;
                self.inline_error = None;
                self.status_message = Some(ok_msg.to_string());
            }
            Err(err) => {
                let msg = err.to_string();
                self.status_message = None;
                self.inline_error = Some(msg.clone());
                self.error = Some(msg);
            }
        }
    }

    fn choose_custom_font(&mut self, cx: &mut Context<Self>) {
        let filters = [FileFilterSpec::from_extensions(
            "Font Files",
            &["ttf", "otf", "woff", "woff2"],
        )];
        match pick_open_file("Add Custom Font", None, &filters) {
            Ok(DialogOutcome::Selected(path)) => {
                let res = import_and_register_font(&path, &self.state.storage.paths.data_dir, cx);
                match res {
                    Ok(font) => {
                        let _ = self.prefs.set_typography(TypesetTypographyPatch {
                            font_family: Some(font.family.clone()),
                            ..Default::default()
                        });
                        if let Ok(cat) = load_font_catalog(&self.state.storage.paths.data_dir) {
                            self.font_catalog = cat;
                        }
                        self.error = None;
                        self.inline_error = None;
                        self.status_message = Some(format!("Imported font '{}'", font.family));
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        self.inline_error = Some(msg.clone());
                        self.error = Some(msg);
                    }
                }
                cx.notify();
            }
            Ok(DialogOutcome::Cancelled) => {}
            Err(err) => {
                let msg = err.to_string();
                self.inline_error = Some(msg.clone());
                self.error = Some(msg);
                cx.notify();
            }
        }
    }

    fn handle_shortcut_key_down(
        &mut self,
        ev: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.recording_shortcut.clone() else {
            return;
        };
        cx.stop_propagation();
        match capture_keystroke_combo(ev) {
            None => {}
            Some(None) => {
                self.recording_shortcut = None;
                cx.notify();
            }
            Some(Some(combo)) => {
                if target == "global_capture" {
                    self.quick_capture_draft = combo;
                } else {
                    self.shortcut_drafts.insert(target, combo);
                }
                self.recording_shortcut = None;
                cx.notify();
            }
        }
    }

    fn save_workspace_shortcuts(&mut self, cx: &mut Context<Self>) {
        if !detect_shortcut_conflicts(&self.shortcut_drafts, &self.quick_capture_draft).is_empty() {
            self.error = Some("Resolve shortcut conflicts before saving.".to_string());
            cx.notify();
            return;
        }
        let cleaned = clean_shortcut_overrides(&self.shortcut_drafts);
        let res = self.prefs.set_shortcuts(cleaned);
        if res.is_ok() {
            self.shortcuts_changed = true;
        }
        self.apply_result(res, "Shortcuts saved.");
        cx.notify();
    }

    fn save_global_shortcut(&mut self, cx: &mut Context<Self>) {
        if let Some(conflict) =
            global_shortcut_conflict_label(&self.shortcut_drafts, &self.quick_capture_draft)
        {
            self.error = Some(format!("Quick Capture conflicts with {conflict}."));
            cx.notify();
            return;
        }
        let normalized = normalize_shortcut_combo(&self.quick_capture_draft);
        self.quick_capture_draft = normalized.clone();
        let res = self.prefs.set_quick_capture_shortcut(normalized);
        if res.is_ok() {
            self.shortcuts_changed = true;
        }
        self.apply_result(res, "Global shortcut saved.");
        cx.notify();
    }

    fn reset_global_shortcut(&mut self, cx: &mut Context<Self>) {
        let default_combo = "Alt+Shift+N".to_string();
        self.quick_capture_draft = default_combo.clone();
        if let Some(conflict) =
            global_shortcut_conflict_label(&self.shortcut_drafts, &self.quick_capture_draft)
        {
            self.error = Some(format!("Quick Capture conflicts with {conflict}."));
            cx.notify();
            return;
        }
        let res = self.prefs.set_quick_capture_shortcut(default_combo);
        if res.is_ok() {
            self.shortcuts_changed = true;
        }
        self.apply_result(res, "Global shortcut reset.");
        cx.notify();
    }

    fn reset_all_shortcuts(&mut self, cx: &mut Context<Self>) {
        let res = self.prefs.set_shortcuts(BTreeMap::new());
        if res.is_ok() {
            self.shortcut_drafts = effective_drafts_from_settings(&BTreeMap::new());
            self.shortcuts_changed = true;
        }
        self.apply_result(res, "Workspace shortcuts reset.");
        cx.notify();
    }

    fn choose_external_editor(&mut self, cx: &mut Context<Self>) {
        let filters = [FileFilterSpec::from_extensions(
            "Applications",
            &["exe", "cmd", "bat"],
        )];
        if let Ok(DialogOutcome::Selected(path)) =
            pick_open_file("Choose External Editor", None, &filters)
        {
            let p_str = path.display().to_string();
            self.editor_path_input
                .update(cx, |input, cx| input.set_text(p_str, cx));
            cx.notify();
        }
    }

    fn save_external_editor(&mut self, cx: &mut Context<Self>) {
        let raw = self.editor_path_input.read(cx).text().trim().to_string();
        let val = if raw.is_empty() { None } else { Some(raw) };
        let res = self.prefs.set_preferred_editor(val);
        if let Ok(updated) = &res {
            let next = updated.preferred_editor_path.clone().unwrap_or_default();
            self.editor_path_input
                .update(cx, |input, cx| input.set_text(next, cx));
        }
        self.apply_result(res, "External editor saved.");
        cx.notify();
    }

    fn clear_external_editor(&mut self, cx: &mut Context<Self>) {
        self.editor_path_input
            .update(cx, |input, cx| input.set_text("", cx));
        let res = self.prefs.set_preferred_editor(None);
        self.apply_result(res, "Cleared preferred external editor.");
        cx.notify();
    }

    fn rebuild_index_async(&mut self, cx: &mut Context<Self>) {
        if self.rebuilding_index {
            return;
        }
        self.rebuilding_index = true;
        cx.notify();
        let state = Arc::clone(&self.state);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { rebuild_search_index(&state.storage.db, &state.storage.paths) })
                .await;
            let _ = this.update(cx, |ws, cx| {
                ws.rebuilding_index = false;
                match res {
                    Ok(status) => {
                        let count = status.total_items;
                        ws.search_status = Some(status);
                        ws.error = None;
                        ws.inline_error = None;
                        ws.status_message = Some(format!("Indexed {count} workspace items."));
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        ws.inline_error = Some(msg.clone());
                        ws.error = Some(msg);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn export_backup(&mut self, cx: &mut Context<Self>) {
        let filters = [FileFilterSpec::from_extensions(
            "Graphite Backup Bundle",
            &["json"],
        )];
        if let Ok(DialogOutcome::Selected(dest)) = pick_save_file(
            "Export Graphite Workspace Backup",
            Some("graphite-workspace-backup.json"),
            None,
            &filters,
        ) {
            let res = export_workspace_bundle(
                &self.state.storage.db,
                &self.state.storage.settings,
                &self.state.storage.paths,
                Some(&dest.display().to_string()),
            );
            match res {
                Ok(summary) => {
                    self.error = None;
                    self.inline_error = None;
                    self.status_message = Some(format!(
                        "Exported {} projects, {} tasks, {} notes, and {} documents to {}.",
                        summary.project_count,
                        summary.task_count,
                        summary.note_count,
                        summary.app_document_count,
                        summary.output_path
                    ));
                }
                Err(err) => {
                    let msg = err.to_string();
                    self.inline_error = Some(msg.clone());
                    self.error = Some(msg);
                }
            }
            cx.notify();
        }
    }

    fn begin_restore_backup(&mut self, cx: &mut Context<Self>) {
        let filters = [FileFilterSpec::from_extensions(
            "Graphite Backup Bundle",
            &["json"],
        )];
        if let Ok(DialogOutcome::Selected(src)) =
            pick_open_file("Restore Graphite Workspace Backup", None, &filters)
        {
            self.pending_restore_path = Some(src);
            cx.notify();
        }
    }

    fn confirm_restore_backup(&mut self, cx: &mut Context<Self>) {
        let Some(src) = self.pending_restore_path.take() else {
            return;
        };
        let res = restore_workspace_bundle(
            &self.state.storage.db,
            &self.state.storage.settings,
            &self.state.storage.paths,
            &src.display().to_string(),
        );
        match res {
            Ok(summary) => {
                self.reload_all(cx);
                self.shortcuts_changed = true;
                self.status_message = Some(format!(
                    "Restored {} projects, {} tasks, {} notes, and {} documents. Safety snapshot: {}",
                    summary.projects_imported,
                    summary.tasks_imported,
                    summary.notes_imported,
                    summary.app_documents_restored,
                    summary.safety_backup_path
                ));
            }
            Err(err) => {
                let msg = err.to_string();
                self.inline_error = Some(msg.clone());
                self.error = Some(msg);
            }
        }
        cx.notify();
    }

    fn run_maintenance_async(&mut self, cx: &mut Context<Self>) {
        if self.running_maintenance {
            return;
        }
        self.running_maintenance = true;
        cx.notify();
        let state = Arc::clone(&self.state);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let summary =
                        run_cache_and_log_maintenance(&state.storage.db, &state.storage.paths)?;
                    let status = get_search_index_status(&state.storage.db).ok();
                    Ok::<_, graphite_core::error::AppError>((summary, status))
                })
                .await;
            let _ = this.update(cx, |ws, cx| {
                ws.running_maintenance = false;
                match res {
                    Ok((summary, status)) => {
                        ws.search_status = status;
                        ws.error = None;
                        ws.inline_error = None;
                        ws.status_message = Some(format!(
                            "Cleared {} cache entries, pruned {} rotated logs, and indexed {} items.",
                            summary.cleared_cache_entries,
                            summary.pruned_log_files,
                            summary.indexed_search_items
                        ));
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        ws.inline_error = Some(msg.clone());
                        ws.error = Some(msg);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn copy_storage_path(&mut self, label: &str, value: &str, cx: &mut Context<Self>) {
        match clipboard::write_text(value) {
            Ok(()) => {
                self.copied_path_label = Some(label.to_string());
                self.copied_gen = self.copied_gen.wrapping_add(1);
                let generation = self.copied_gen;
                self.status_message = Some(format!("{label} copied to clipboard."));
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(1600))
                        .await;
                    let _ = this.update(cx, |ws, cx| {
                        if ws.copied_gen == generation {
                            ws.copied_path_label = None;
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            Err(err) => {
                let msg = err.to_string();
                self.inline_error = Some(msg.clone());
                self.error = Some(msg);
            }
        }
        cx.notify();
    }
}

impl Render for SettingsWorkspace {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = GraphiteTheme::default();
        let app_settings = self.prefs.app_settings();
        let ui_prefs = self.prefs.ui_preferences();
        let ui_scale = ui_prefs.ui_scale;
        let active_cat = self.active_category;

        let sidebar = div()
            .id("settings-sidebar")
            .w(scale_px(SETTINGS_RAIL_WIDTH_PX, ui_scale))
            .h_full()
            .bg(theme.bg_surface)
            .border_r_1()
            .border_color(theme.border_subtle)
            .p(scale_px(14.0, ui_scale))
            .flex()
            .flex_col()
            .gap(scale_px(6.0, ui_scale))
            .child(
                div()
                    .pb(scale_px(8.0, ui_scale))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(scale_px(16.0, ui_scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("Settings"),
                    )
                    .child(
                        action_button(
                            "settings-back-btn",
                            "Back",
                            ButtonVariant::Ghost,
                            ButtonSize::Sm,
                            false,
                            &theme,
                            ui_scale,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.request_back = true;
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .children(SettingsCategory::ALL.into_iter().map(|cat| {
                let is_active = cat == active_cat;
                let h = cx.entity().clone();
                div()
                    .id(SharedString::from(format!("settings-nav-{}", cat.label())))
                    .px(scale_px(10.0, ui_scale))
                    .py(scale_px(7.0, ui_scale))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .text_size(scale_px(13.0, ui_scale))
                    .when(is_active, |el| {
                        el.bg(theme.bg_subtle).text_color(theme.text_primary)
                    })
                    .when(!is_active, |el| {
                        el.text_color(theme.text_secondary)
                            .hover(|s| s.bg(theme.bg_subtle))
                    })
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        h.update(cx, |s, cx| s.select_category(cat, cx));
                    })
                    .child(render_icon(
                        match cat {
                            SettingsCategory::Appearance => IconKind::Layers,
                            SettingsCategory::Project => IconKind::Folder,
                            SettingsCategory::Typeset => IconKind::File,
                            SettingsCategory::Shortcuts => IconKind::Edit,
                            SettingsCategory::System => IconKind::Settings,
                            SettingsCategory::Integrations => IconKind::Component,
                            SettingsCategory::Storage => IconKind::Folder,
                        },
                        scale_px(16.0, ui_scale),
                        theme.text_secondary,
                    ))
                    .child(cat.label())
            }));

        let content: AnyElement = match active_cat {
            SettingsCategory::Project => {
                let project = self.atlas.update(cx, |atlas, cx| {
                    if let Some(snap) = atlas.snapshot.clone() {
                        atlas.render_settings_scope(&snap, ui_scale, &theme, cx)
                    } else {
                        div()
                            .text_size(scale_px(12.0, ui_scale))
                            .text_color(theme.text_secondary)
                            .child("Open a Graphite project to manage its settings.")
                            .into_any_element()
                    }
                });
                div()
                    .flex()
                    .flex_col()
                    .gap(scale_px(16.0, ui_scale))
                    .child(section_title(
                        active_cat.label(),
                        active_cat.description(),
                        &theme,
                        ui_scale,
                    ))
                    .child(project)
                    .into_any_element()
            }
            SettingsCategory::Appearance => {
                let h_scale = cx.entity().clone();
                let h_density = cx.entity().clone();
                let editor_font_sz = app_settings.layout.editor_font_size;
                let sidebar_w = app_settings.layout.sidebar_width;
                div()
                    .flex()
                    .flex_col()
                    .gap(scale_px(16.0, ui_scale))
                    .child(section_title(
                        active_cat.label(),
                        active_cat.description(),
                        &theme,
                        ui_scale,
                    ))
                    .child(setting_row(
                        "Interface density",
                        "Choose the spacing used by Trace controls.",
                        div()
                            .flex()
                            .gap(scale_px(6.0, ui_scale))
                            .children(
                                [
                                    (UiDensity::Compact, "Compact"),
                                    (UiDensity::Comfortable, "Comfortable"),
                                    (UiDensity::Spacious, "Spacious"),
                                ]
                                .into_iter()
                                .map(|(dens, label)| {
                                    let h = h_density.clone();
                                    action_button(
                                        format!("density-{label}"),
                                        label,
                                        if app_settings.layout.density == dens {
                                            ButtonVariant::Primary
                                        } else {
                                            ButtonVariant::Secondary
                                        },
                                        ButtonSize::Sm,
                                        false,
                                        &theme,
                                        ui_scale,
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        move |_, _, cx| {
                                            h.update(cx, |ws, cx| {
                                                let r = ws.prefs.set_density(dens);
                                                ws.apply_result(r, "Updated layout density");
                                                cx.notify();
                                            });
                                        },
                                    )
                                }),
                            )
                            .into_any_element(),
                        &theme,
                        ui_scale,
                    ))
                    .child(setting_row(
                        "Interface scale",
                        "Scale the full interface without changing stored layout values.",
                        div()
                            .flex()
                            .gap(scale_px(6.0, ui_scale))
                            .children(SUPPORTED_UI_SCALES.into_iter().map(|s| {
                                let h = h_scale.clone();
                                action_button(
                                    format!("scale-{s}"),
                                    format!("{s}%"),
                                    if ui_scale == s {
                                        ButtonVariant::Primary
                                    } else {
                                        ButtonVariant::Secondary
                                    },
                                    ButtonSize::Sm,
                                    false,
                                    &theme,
                                    ui_scale,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    move |_, _, cx| {
                                        h.update(cx, |ws, cx| {
                                            let r = ws.prefs.set_ui_scale(s);
                                            ws.apply_result(r, "Updated UI scale");
                                            cx.notify();
                                        });
                                    },
                                )
                            }))
                            .into_any_element(),
                        &theme,
                        ui_scale,
                    ))
                    .child(setting_row(
                        "Trace text size",
                        "Set the default text size used in the Trace inspector (12–22 px).",
                        stepper_control(
                            "atlas-text-size",
                            format!("{editor_font_sz} px"),
                            editor_font_sz <= 12,
                            editor_font_sz >= 22,
                            &theme,
                            ui_scale,
                            cx.listener(move |this, _, _, cx| {
                                let next = editor_font_sz.saturating_sub(1).max(12);
                                let r = this.prefs.set_editor_font_size(next);
                                this.apply_result(r, "Updated Trace text size");
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                let next = (editor_font_sz + 1).min(22);
                                let r = this.prefs.set_editor_font_size(next);
                                this.apply_result(r, "Updated Trace text size");
                                cx.notify();
                            }),
                            cx.listener(|this, _, _, cx| {
                                let r = this.prefs.set_editor_font_size(14);
                                this.apply_result(r, "Reset Trace text size");
                                cx.notify();
                            }),
                        ),
                        &theme,
                        ui_scale,
                    ))
                    .child(setting_row(
                        "Inspector width",
                        "Set the width of Trace's resource inspector (170–360 px).",
                        stepper_control(
                            "atlas-sidebar-width",
                            format!("{sidebar_w} px"),
                            sidebar_w <= 170,
                            sidebar_w >= 360,
                            &theme,
                            ui_scale,
                            cx.listener(move |this, _, _, cx| {
                                let next = sidebar_w.saturating_sub(4).max(170);
                                let r = this.prefs.set_sidebar_width(next);
                                this.apply_result(r, "Updated inspector width");
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                let next = (sidebar_w + 4).min(360);
                                let r = this.prefs.set_sidebar_width(next);
                                this.apply_result(r, "Updated inspector width");
                                cx.notify();
                            }),
                            cx.listener(|this, _, _, cx| {
                                let r = this.prefs.set_sidebar_width(216);
                                this.apply_result(r, "Reset inspector width");
                                cx.notify();
                            }),
                        ),
                        &theme,
                        ui_scale,
                    ))
                    .into_any_element()
            }
            SettingsCategory::Typeset => {
                let h_w = cx.entity().clone();
                let h_font = cx.entity().clone();
                let preview_doc = parse_markdown_to_document(TYPESET_PREVIEW_MD, "Preview");

                let font_query = self.font_search.read(cx).text().to_ascii_lowercase();
                let mut seen_fonts = BTreeSet::new();
                let mut all_fonts = Vec::new();
                for f in [
                    DEFAULT_TYPESET_FONT_FAMILY,
                    "Inter",
                    "Space Grotesk",
                    "IBM Plex Mono",
                    "Cantarell",
                    "Host Grotesk",
                ]
                .into_iter()
                .map(str::to_owned)
                .chain(self.font_catalog.custom.iter().map(|c| c.family.clone()))
                .chain(self.font_catalog.installed.iter().cloned())
                .chain(std::iter::once(
                    ui_prefs.typeset_typography.font_family.clone(),
                )) {
                    if seen_fonts.insert(f.to_ascii_lowercase()) {
                        all_fonts.push(f);
                    }
                }
                all_fonts.sort_by_key(|a| a.to_ascii_lowercase());
                let visible_fonts: Vec<String> = all_fonts
                    .into_iter()
                    .filter(|f| {
                        font_query.is_empty() || f.to_ascii_lowercase().contains(&font_query)
                    })
                    .collect();

                let cur_size = ui_prefs.typeset_typography.font_size.round() as u32;
                let cur_lh = ui_prefs.typeset_typography.line_height;

                div()
                    .flex()
                    .flex_col()
                    .gap(scale_px(16.0, ui_scale))
                    .child(section_title(
                        active_cat.label(),
                        active_cat.description(),
                        &theme,
                        ui_scale,
                    ))
                    .child(setting_row(
                        "Reading width",
                        "Maximum reading width for Markdown and MDX documents.",
                        div()
                            .flex()
                            .gap(scale_px(6.0, ui_scale))
                            .children(
                                [
                                    (DocumentWidth::Narrow, "Narrow"),
                                    (DocumentWidth::Standard, "Standard"),
                                    (DocumentWidth::Wide, "Wide"),
                                    (DocumentWidth::Full, "Full"),
                                ]
                                .into_iter()
                                .map(|(w, label)| {
                                    let h = h_w.clone();
                                    action_button(
                                        format!("doc-width-{label}"),
                                        label,
                                        if ui_prefs.document_width == w {
                                            ButtonVariant::Primary
                                        } else {
                                            ButtonVariant::Secondary
                                        },
                                        ButtonSize::Sm,
                                        false,
                                        &theme,
                                        ui_scale,
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        move |_, _, cx| {
                                            h.update(cx, |ws, cx| {
                                                let r = ws.prefs.set_document_width(w);
                                                ws.apply_result(r, "Updated document width");
                                                cx.notify();
                                            });
                                        },
                                    )
                                }),
                            )
                            .into_any_element(),
                        &theme,
                        ui_scale,
                    ))
                    .child(
                        div()
                            .p(scale_px(12.0, ui_scale))
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(theme.border_subtle)
                            .bg(theme.bg_surface)
                            .flex()
                            .flex_col()
                            .gap(scale_px(10.0, ui_scale))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(scale_px(10.0, ui_scale))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_size(scale_px(13.0, ui_scale))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(theme.text_primary)
                                                    .child("Font family"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(scale_px(12.0, ui_scale))
                                                    .text_color(theme.text_secondary)
                                                    .child(format!(
                                                        "Active: {} ({} custom imported)",
                                                        ui_prefs.typeset_typography.font_family,
                                                        self.font_catalog.custom.len()
                                                    )),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(scale_px(6.0, ui_scale))
                                            .child(
                                                action_button(
                                                    "ts-add-font-btn",
                                                    "Add font file…",
                                                    ButtonVariant::Secondary,
                                                    ButtonSize::Sm,
                                                    false,
                                                    &theme,
                                                    ui_scale,
                                                )
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    move |_, _, cx| {
                                                        h_font.update(cx, |ws, cx| {
                                                            ws.choose_custom_font(cx)
                                                        });
                                                    },
                                                ),
                                            )
                                            .child(
                                                action_button(
                                                    "ts-reset-font-btn",
                                                    "Reset",
                                                    ButtonVariant::Ghost,
                                                    ButtonSize::Sm,
                                                    false,
                                                    &theme,
                                                    ui_scale,
                                                )
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, _, _, cx| {
                                                        let r = this.prefs.set_typography(
                                                            TypesetTypographyPatch {
                                                                font_family: Some(
                                                                    DEFAULT_TYPESET_FONT_FAMILY
                                                                        .to_string(),
                                                                ),
                                                                ..Default::default()
                                                            },
                                                        );
                                                        this.apply_result(
                                                            r,
                                                            "Reset Ink font family",
                                                        );
                                                        cx.notify();
                                                    }),
                                                ),
                                            ),
                                    ),
                            )
                            .child(render_input_box(&self.font_search, &theme))
                            .child(
                                div()
                                    .id("settings-font-list")
                                    .max_h(scale_px(148.0, ui_scale))
                                    .overflow_y_scroll()
                                    .rounded(px(6.0))
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .bg(theme.bg_canvas)
                                    .p(scale_px(4.0, ui_scale))
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .children(visible_fonts.into_iter().map(|family| {
                                        let active =
                                            ui_prefs.typeset_typography.font_family == family;
                                        let fam_click = family.clone();
                                        div()
                                            .id(SharedString::from(format!("font-opt-{family}")))
                                            .px(scale_px(8.0, ui_scale))
                                            .py(scale_px(4.0, ui_scale))
                                            .rounded(px(4.0))
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .when(active, |el| el.bg(theme.accent_subtle))
                                            .hover(|s| s.bg(theme.bg_subtle))
                                            .text_size(scale_px(12.5, ui_scale))
                                            .text_color(if active {
                                                theme.text_primary
                                            } else {
                                                theme.text_secondary
                                            })
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    let r = this.prefs.set_typography(
                                                        TypesetTypographyPatch {
                                                            font_family: Some(fam_click.clone()),
                                                            ..Default::default()
                                                        },
                                                    );
                                                    this.apply_result(r, "Updated font family");
                                                    cx.notify();
                                                }),
                                            )
                                            .child(family)
                                            .when(active, |el| {
                                                el.child(render_icon(
                                                    IconKind::Check,
                                                    scale_px(12.0, ui_scale),
                                                    theme.accent_hover,
                                                ))
                                            })
                                    })),
                            ),
                    )
                    .child(setting_row(
                        "Font size",
                        "Set the body text size in the document reader (12–24 px).",
                        stepper_control(
                            "ts-font-size",
                            format!("{cur_size} px"),
                            cur_size <= 12,
                            cur_size >= 24,
                            &theme,
                            ui_scale,
                            cx.listener(move |this, _, _, cx| {
                                let next = cur_size.saturating_sub(1).max(12) as f64;
                                let r = this.prefs.set_typography(TypesetTypographyPatch {
                                    font_size: Some(next),
                                    ..Default::default()
                                });
                                this.apply_result(r, "Updated font size");
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                let next = (cur_size + 1).min(24) as f64;
                                let r = this.prefs.set_typography(TypesetTypographyPatch {
                                    font_size: Some(next),
                                    ..Default::default()
                                });
                                this.apply_result(r, "Updated font size");
                                cx.notify();
                            }),
                            cx.listener(|this, _, _, cx| {
                                let r = this.prefs.set_typography(TypesetTypographyPatch {
                                    font_size: Some(16.0),
                                    ..Default::default()
                                });
                                this.apply_result(r, "Reset font size");
                                cx.notify();
                            }),
                        ),
                        &theme,
                        ui_scale,
                    ))
                    .child(setting_row(
                        "Line spacing",
                        "Adjust the vertical space between lines (1.30–2.00).",
                        stepper_control(
                            "ts-line-height",
                            format!("{cur_lh:.2}"),
                            cur_lh <= 1.301,
                            cur_lh >= 1.999,
                            &theme,
                            ui_scale,
                            cx.listener(move |this, _, _, cx| {
                                let next = ((cur_lh - 0.05) * 100.0).round() / 100.0;
                                let clamped = next.clamp(1.30, 2.00);
                                let r = this.prefs.set_typography(TypesetTypographyPatch {
                                    line_height: Some(clamped),
                                    ..Default::default()
                                });
                                this.apply_result(r, "Updated line spacing");
                                cx.notify();
                            }),
                            cx.listener(move |this, _, _, cx| {
                                let next = ((cur_lh + 0.05) * 100.0).round() / 100.0;
                                let clamped = next.clamp(1.30, 2.00);
                                let r = this.prefs.set_typography(TypesetTypographyPatch {
                                    line_height: Some(clamped),
                                    ..Default::default()
                                });
                                this.apply_result(r, "Updated line spacing");
                                cx.notify();
                            }),
                            cx.listener(|this, _, _, cx| {
                                let r = this.prefs.set_typography(TypesetTypographyPatch {
                                    line_height: Some(1.65),
                                    ..Default::default()
                                });
                                this.apply_result(r, "Reset line spacing");
                                cx.notify();
                            }),
                        ),
                        &theme,
                        ui_scale,
                    ))
                    .child(
                        div()
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(theme.border_subtle)
                            .bg(theme.bg_canvas)
                            .font_family(ui_prefs.typeset_typography.font_family.clone())
                            .line_height(gpui::relative(
                                ui_prefs.typeset_typography.line_height as f32,
                            ))
                            .child(render_document_blocks(
                                &preview_doc,
                                ui_prefs.document_width,
                                &ui_prefs.typeset_typography,
                                ui_scale,
                                &theme,
                            )),
                    )
                    .into_any_element()
            }
            SettingsCategory::Shortcuts => {
                let query = self.shortcut_search.read(cx).text().to_ascii_lowercase();
                let conflicts =
                    detect_shortcut_conflicts(&self.shortcut_drafts, &self.quick_capture_draft);
                let mut any_group_matched = false;

                let groups_ui: Vec<AnyElement> = ["General", "Trace", "Ink"]
                    .into_iter()
                    .filter_map(|group| {
                        let custom_matches: Vec<_> = CUSTOMIZABLE_SHORTCUTS
                            .iter()
                            .filter(|def| {
                                if def.category != group {
                                    return false;
                                }
                                let combo = self
                                    .shortcut_drafts
                                    .get(def.id)
                                    .map(String::as_str)
                                    .unwrap_or(def.default_combo);
                                query.is_empty()
                                    || format!("{} {}", def.label, combo)
                                        .to_ascii_lowercase()
                                        .contains(&query)
                            })
                            .collect();
                        let total = custom_matches.len();
                        if total == 0 {
                            return None;
                        }
                        any_group_matched = true;
                        let is_collapsed = self.collapsed_groups.contains(group);

                        Some(
                            div()
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(theme.border_subtle)
                                .bg(theme.bg_surface)
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .id(SharedString::from(format!("sc-group-{group}")))
                                        .px(scale_px(12.0, ui_scale))
                                        .py(scale_px(8.0, ui_scale))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .hover(|s| s.bg(theme.bg_subtle))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                if !this.collapsed_groups.remove(group) {
                                                    this.collapsed_groups.insert(group);
                                                }
                                                cx.notify();
                                            }),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(scale_px(6.0, ui_scale))
                                                .child(render_icon(
                                                    if is_collapsed {
                                                        IconKind::ChevronRight
                                                    } else {
                                                        IconKind::ChevronDown
                                                    },
                                                    scale_px(12.0, ui_scale),
                                                    theme.text_muted,
                                                ))
                                                .child(
                                                    div()
                                                        .text_size(scale_px(13.0, ui_scale))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(theme.text_primary)
                                                        .child(group),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(scale_px(11.5, ui_scale))
                                                .text_color(theme.text_muted)
                                                .child(format!("{total} shortcuts")),
                                        ),
                                )
                                .when(!is_collapsed, |el| {
                                    el.children(custom_matches.into_iter().map(|def| {
                                        let is_rec =
                                            self.recording_shortcut.as_deref() == Some(def.id);
                                        let combo = self
                                            .shortcut_drafts
                                            .get(def.id)
                                            .map(String::as_str)
                                            .unwrap_or(def.default_combo);
                                        let display_combo = if is_rec {
                                            "Press keys…".to_string()
                                        } else if combo.is_empty() {
                                            "Unassigned".to_string()
                                        } else {
                                            combo.split('+').collect::<Vec<_>>().join(" + ")
                                        };
                                        let conflict = workspace_shortcut_conflict_label(
                                            def.id,
                                            &self.shortcut_drafts,
                                            &self.quick_capture_draft,
                                        );
                                        let def_id = def.id;
                                        let def_default = def.default_combo;
                                        div()
                                            .px(scale_px(12.0, ui_scale))
                                            .py(scale_px(8.0, ui_scale))
                                            .border_t_1()
                                            .border_color(theme.border_subtle)
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(scale_px(10.0, ui_scale))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(2.0))
                                                    .child(
                                                        div()
                                                            .text_size(scale_px(12.5, ui_scale))
                                                            .text_color(theme.text_primary)
                                                            .child(def.label),
                                                    )
                                                    .when_some(conflict, |e, c| {
                                                        e.child(
                                                            div()
                                                                .text_size(scale_px(11.0, ui_scale))
                                                                .text_color(theme.status_error)
                                                                .child(format!(
                                                                    "Conflicts with {c}"
                                                                )),
                                                        )
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(scale_px(6.0, ui_scale))
                                                    .child(
                                                        action_button(
                                                            format!("sc-rec-{}", def.id),
                                                            display_combo,
                                                            if is_rec {
                                                                ButtonVariant::Primary
                                                            } else {
                                                                ButtonVariant::Secondary
                                                            },
                                                            ButtonSize::Sm,
                                                            false,
                                                            &theme,
                                                            ui_scale,
                                                        )
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(
                                                                move |this, _, window, cx| {
                                                                    this.recording_shortcut =
                                                                        Some(def_id.to_string());
                                                                    window.focus(
                                                                        &this.focus_handle,
                                                                        cx,
                                                                    );
                                                                    cx.notify();
                                                                },
                                                            ),
                                                        ),
                                                    )
                                                    .child(
                                                        action_button(
                                                            format!("sc-rst-{}", def.id),
                                                            "",
                                                            ButtonVariant::Ghost,
                                                            ButtonSize::Sm,
                                                            false,
                                                            &theme,
                                                            ui_scale,
                                                        )
                                                        .gap(px(0.0))
                                                        .child(render_icon(
                                                            IconKind::Undo,
                                                            scale_px(14.0, ui_scale),
                                                            theme.text_secondary,
                                                        ))
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(move |this, _, _, cx| {
                                                                this.shortcut_drafts.insert(
                                                                    def_id.to_string(),
                                                                    def_default.to_string(),
                                                                );
                                                                cx.notify();
                                                            }),
                                                        ),
                                                    ),
                                            )
                                    }))
                                })
                                .into_any_element(),
                        )
                    })
                    .collect();

                let global_matches = query.is_empty()
                    || format!("quick capture {}", self.quick_capture_draft)
                        .to_ascii_lowercase()
                        .contains(&query);
                if global_matches {
                    any_group_matched = true;
                }

                let is_rec_global = self.recording_shortcut.as_deref() == Some("global_capture");
                let global_display = if is_rec_global {
                    "Press keys…".to_string()
                } else if self.quick_capture_draft.is_empty() {
                    "Unassigned".to_string()
                } else {
                    self.quick_capture_draft
                        .split('+')
                        .collect::<Vec<_>>()
                        .join(" + ")
                };

                div()
                    .flex()
                    .flex_col()
                    .gap(scale_px(14.0, ui_scale))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(scale_px(12.0, ui_scale))
                            .child(section_title(
                                active_cat.label(),
                                "Click a binding to record keys. Escape cancels; Backspace clears.",
                                &theme,
                                ui_scale,
                            ))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(scale_px(6.0, ui_scale))
                                    .child(
                                        action_button(
                                            "sc-save-all",
                                            "Save changes",
                                            ButtonVariant::Primary,
                                            ButtonSize::Sm,
                                            false,
                                            &theme,
                                            ui_scale,
                                        )
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.save_workspace_shortcuts(cx)
                                            }),
                                        ),
                                    )
                                    .child(
                                        action_button(
                                            "sc-reset-all",
                                            "Reset all",
                                            ButtonVariant::Ghost,
                                            ButtonSize::Sm,
                                            false,
                                            &theme,
                                            ui_scale,
                                        )
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.reset_all_shortcuts(cx)
                                            }),
                                        ),
                                    ),
                            ),
                    )
                    .when(!conflicts.is_empty(), |el| {
                        let summary = conflicts
                            .iter()
                            .map(|c| format!("{} ({})", c.combo, c.labels.join(", ")))
                            .collect::<Vec<_>>()
                            .join("; ");
                        el.child(error_banner(
                            "Shortcut conflict",
                            &summary,
                            &theme,
                            ui_scale,
                        ))
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(scale_px(6.0, ui_scale))
                            .child(
                                div()
                                    .flex_1()
                                    .child(render_input_box(&self.shortcut_search, &theme)),
                            )
                            .when(!query.is_empty(), |el| {
                                el.child(
                                    action_button(
                                        "sc-clear-search",
                                        "Clear",
                                        ButtonVariant::Ghost,
                                        ButtonSize::Sm,
                                        false,
                                        &theme,
                                        ui_scale,
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.shortcut_search
                                                .update(cx, |input, cx| input.set_text("", cx));
                                            cx.notify();
                                        }),
                                    ),
                                )
                            }),
                    )
                    .children(groups_ui)
                    .when(global_matches, |el| {
                        let global_conflict = global_shortcut_conflict_label(
                            &self.shortcut_drafts,
                            &self.quick_capture_draft,
                        );
                        let shortcut_warning = self.state.shortcut_warning();
                        el.child(
                            div()
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(theme.border_subtle)
                                .bg(theme.bg_surface)
                                .p(scale_px(12.0, ui_scale))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(scale_px(10.0, ui_scale))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(scale_px(13.0, ui_scale))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .child("Global Actions · Quick Capture"),
                                        )
                                        .child(
                                            div()
                                                .text_size(scale_px(12.0, ui_scale))
                                                .text_color(theme.text_secondary)
                                                .child("Works when Graphite is not focused."),
                                        )
                                        .when_some(global_conflict, |e, c| {
                                            e.child(
                                                div()
                                                    .text_size(scale_px(11.0, ui_scale))
                                                    .text_color(theme.status_error)
                                                    .child(format!("Conflicts with {c}")),
                                            )
                                        })
                                        .when_some(shortcut_warning, |e, w| {
                                            e.child(
                                                div()
                                                    .text_size(scale_px(11.0, ui_scale))
                                                    .text_color(theme.status_warning)
                                                    .child(w),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(scale_px(6.0, ui_scale))
                                        .child(
                                            action_button(
                                                "sc-rec-global",
                                                global_display,
                                                if is_rec_global {
                                                    ButtonVariant::Primary
                                                } else {
                                                    ButtonVariant::Secondary
                                                },
                                                ButtonSize::Sm,
                                                false,
                                                &theme,
                                                ui_scale,
                                            )
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, window, cx| {
                                                    this.recording_shortcut =
                                                        Some("global_capture".to_string());
                                                    window.focus(&this.focus_handle, cx);
                                                    cx.notify();
                                                }),
                                            ),
                                        )
                                        .child(
                                            action_button(
                                                "sc-save-global",
                                                "Save",
                                                ButtonVariant::Secondary,
                                                ButtonSize::Sm,
                                                false,
                                                &theme,
                                                ui_scale,
                                            )
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _, cx| {
                                                    this.save_global_shortcut(cx)
                                                }),
                                            ),
                                        )
                                        .child(
                                            action_button(
                                                "sc-reset-global",
                                                "Reset",
                                                ButtonVariant::Ghost,
                                                ButtonSize::Sm,
                                                false,
                                                &theme,
                                                ui_scale,
                                            )
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _, cx| {
                                                    this.reset_global_shortcut(cx)
                                                }),
                                            ),
                                        ),
                                ),
                        )
                    })
                    .when(!any_group_matched && !global_matches, |el| {
                        el.child(
                            div()
                                .text_size(scale_px(12.5, ui_scale))
                                .text_color(theme.text_muted)
                                .child(format!(
                                    "No shortcuts match \"{}\".",
                                    self.shortcut_search.read(cx).text()
                                )),
                        )
                    })
                    .into_any_element()
            }
            SettingsCategory::System => {
                let h_tray = cx.entity().clone();
                let h_notif = cx.entity().clone();
                let h_prio = cx.entity().clone();
                let notify_enabled = app_settings.notify_on_inbox;
                div()
                    .flex()
                    .flex_col()
                    .gap(scale_px(14.0, ui_scale))
                    .child(section_title(
                        active_cat.label(),
                        active_cat.description(),
                        &theme,
                        ui_scale,
                    ))
                    .child(setting_row(
                        "Close to system tray",
                        "Closing the main window hides Graphite so it can keep running in the tray.",
                        switch_control(
                            "sys-close-tray",
                            app_settings.close_to_tray,
                            false,
                            &theme,
                            ui_scale,
                        )
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            h_tray.update(cx, |ws, cx| {
                                let next = !app_settings.close_to_tray;
                                let r = ws.prefs.set_close_to_tray(next);
                                ws.apply_result(r, "Updated tray behavior");
                                cx.notify();
                            });
                        })
                        .into_any_element(),
                        &theme,
                        ui_scale,
                    ))
                    .child(setting_row(
                        "Inbox notifications",
                        "Show system notifications for incoming items.",
                        switch_control("sys-notify", notify_enabled, false, &theme, ui_scale)
                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                h_notif.update(cx, |ws, cx| {
                                    let next = !notify_enabled;
                                    let r = ws.prefs.set_notify_on_inbox(next);
                                    ws.apply_result(r, "Updated notification preference");
                                    cx.notify();
                                });
                            })
                            .into_any_element(),
                        &theme,
                        ui_scale,
                    ))
                    .child(setting_row(
                        "High priority notifications only",
                        "Limit desktop notifications to high-priority items.",
                        switch_control(
                            "sys-notify-prio",
                            app_settings.notify_high_priority_only,
                            !notify_enabled,
                            &theme,
                            ui_scale,
                        )
                        .when(notify_enabled, |el| {
                            el.on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                h_prio.update(cx, |ws, cx| {
                                    let next = !app_settings.notify_high_priority_only;
                                    let r = ws.prefs.set_notify_high_priority_only(next);
                                    ws.apply_result(r, "Updated high-priority notification preference");
                                    cx.notify();
                                });
                            })
                        })
                        .into_any_element(),
                        &theme,
                        ui_scale,
                    ))
                    .into_any_element()
            }
            SettingsCategory::Integrations => {
                let current_ed = app_settings
                    .preferred_editor_path
                    .unwrap_or_else(|| "System default handler".to_string());
                div()
                    .flex()
                    .flex_col()
                    .gap(scale_px(14.0, ui_scale))
                    .child(section_title(
                        active_cat.label(),
                        active_cat.description(),
                        &theme,
                        ui_scale,
                    ))
                    .child(
                        div()
                            .p(scale_px(12.0, ui_scale))
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(theme.border_subtle)
                            .bg(theme.bg_surface)
                            .flex()
                            .flex_col()
                            .gap(scale_px(10.0, ui_scale))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(scale_px(13.0, ui_scale))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(theme.text_primary)
                                            .child("Preferred external editor"),
                                    )
                                    .child(
                                        div()
                                            .text_size(scale_px(12.0, ui_scale))
                                            .text_color(theme.text_secondary)
                                            .child(format!("Current: {current_ed}")),
                                    ),
                            )
                            .child(render_input_box(&self.editor_path_input, &theme))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(scale_px(8.0, ui_scale))
                                    .child(
                                        action_button(
                                            "int-choose-editor",
                                            "Browse…",
                                            ButtonVariant::Secondary,
                                            ButtonSize::Sm,
                                            false,
                                            &theme,
                                            ui_scale,
                                        )
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.choose_external_editor(cx)
                                            }),
                                        ),
                                    )
                                    .child(
                                        action_button(
                                            "int-save-editor",
                                            "Save",
                                            ButtonVariant::Primary,
                                            ButtonSize::Sm,
                                            false,
                                            &theme,
                                            ui_scale,
                                        )
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.save_external_editor(cx)
                                            }),
                                        ),
                                    )
                                    .child(
                                        action_button(
                                            "int-clear-editor",
                                            "Clear",
                                            ButtonVariant::Ghost,
                                            ButtonSize::Sm,
                                            false,
                                            &theme,
                                            ui_scale,
                                        )
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.clear_external_editor(cx)
                                            }),
                                        ),
                                    ),
                            ),
                    )
                    .into_any_element()
            }
            SettingsCategory::Storage => {
                let paths = &self.state.storage.paths;
                let data_dir = paths.data_dir.clone();
                let config_dir = paths.config_dir.clone();
                let clean_data_dir = clean_display_path(&paths.data_dir.display().to_string());
                let clean_config_dir = clean_display_path(&paths.config_dir.display().to_string());
                let shared_root = paths
                    .data_dir
                    .parent()
                    .map(|p| clean_display_path(&p.display().to_string()))
                    .unwrap_or_else(|| clean_data_dir.clone());
                let primary_paths = [
                    ("Data directory", clean_data_dir.clone()),
                    (
                        "Settings file",
                        clean_display_path(&paths.settings_path.display().to_string()),
                    ),
                    (
                        "SQLite database",
                        clean_display_path(&paths.database_path.display().to_string()),
                    ),
                    (
                        "Templates",
                        clean_display_path(&paths.templates_dir.display().to_string()),
                    ),
                ];
                let advanced_paths = [
                    ("Config directory", clean_config_dir),
                    (
                        "Documents",
                        clean_display_path(&paths.documents_dir.display().to_string()),
                    ),
                    (
                        "Diagrams",
                        clean_display_path(&paths.diagrams_dir.display().to_string()),
                    ),
                    (
                        "Inbox",
                        clean_display_path(&paths.inbox_dir.display().to_string()),
                    ),
                    (
                        "Backups",
                        clean_display_path(&paths.backups_dir.display().to_string()),
                    ),
                    (
                        "Cache",
                        clean_display_path(&paths.cache_dir.display().to_string()),
                    ),
                    (
                        "Logs",
                        clean_display_path(&paths.logs_dir.display().to_string()),
                    ),
                    (
                        "Temporary files",
                        clean_display_path(&paths.temp_dir.display().to_string()),
                    ),
                ];
                let (index_line, index_iso_tooltip) = match &self.search_status {
                    Some(st) => match &st.last_rebuilt_at {
                        Some(ts) => (
                            format!(
                                "{} items indexed · Last rebuilt {}",
                                st.total_items,
                                format_human_timestamp(ts)
                            ),
                            Some(ts.clone()),
                        ),
                        None => (format!("{} items indexed", st.total_items), None),
                    },
                    None => ("Search index status unavailable.".to_string(), None),
                };

                let build_path_row = |id_prefix: &'static str,
                                      label: &'static str,
                                      val: String,
                                      base: &str,
                                      copied: bool,
                                      cx: &mut Context<Self>| {
                    let lbl = label;
                    let v_click = val.clone();
                    let (dim_prefix, highlight_tail) = split_path_display(&val, base);
                    let group_name = SharedString::from(format!("grp-{id_prefix}-{label}"));
                    div()
                        .id(SharedString::from(format!("{id_prefix}-{label}")))
                        .group(group_name.clone())
                        .px(scale_px(8.0, ui_scale))
                        .py(scale_px(5.0, ui_scale))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.bg_subtle))
                        .flex()
                        .items_center()
                        .gap(scale_px(12.0, ui_scale))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.copy_storage_path(lbl, &v_click, cx);
                            }),
                        )
                        .child(
                            div()
                                .w(scale_px(128.0, ui_scale))
                                .flex_shrink_0()
                                .text_size(scale_px(12.0, ui_scale))
                                .text_color(theme.text_secondary)
                                .child(label),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .flex()
                                .items_center()
                                .font_family(crate::app::theme::mono_font_family())
                                .text_size(scale_px(11.5, ui_scale))
                                .when(!dim_prefix.is_empty(), |row| {
                                    row.child(div().text_color(theme.text_muted).child(dim_prefix))
                                })
                                .child(
                                    div()
                                        .text_color(theme.text_primary)
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .child(highlight_tail),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .when(copied, |el| {
                                    el.child(
                                        div()
                                            .text_size(scale_px(11.0, ui_scale))
                                            .text_color(theme.status_success)
                                            .child("Copied"),
                                    )
                                })
                                .child(
                                    div()
                                        .opacity(if copied { 1.0 } else { 0.0 })
                                        .group_hover(group_name, |s| s.opacity(1.0))
                                        .child(render_icon(
                                            if copied {
                                                IconKind::Check
                                            } else {
                                                IconKind::Copy
                                            },
                                            scale_px(12.0, ui_scale),
                                            if copied {
                                                theme.status_success
                                            } else {
                                                theme.text_muted
                                            },
                                        )),
                                ),
                        )
                };

                div()
                    .flex()
                    .flex_col()
                    .gap(scale_px(16.0, ui_scale))
                    .child(section_title(
                        active_cat.label(),
                        active_cat.description(),
                        &theme,
                        ui_scale,
                    ))
                    .child(
                        div()
                            .id("stor-search-index-card")
                            .p(scale_px(12.0, ui_scale))
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(theme.border_subtle)
                            .bg(theme.bg_surface)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(scale_px(12.0, ui_scale))
                            .when_some(index_iso_tooltip, |el, iso| {
                                el.tooltip(move |_, cx| {
                                    cx.new(|_| SettingsTooltip(format!("Exact timestamp: {iso}")))
                                        .into()
                                })
                                .tooltip_show_delay(std::time::Duration::ZERO)
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(scale_px(13.0, ui_scale))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(theme.text_primary)
                                            .child("Workspace search index"),
                                    )
                                    .child(
                                        div()
                                            .text_size(scale_px(11.5, ui_scale))
                                            .text_color(theme.text_secondary)
                                            .child(index_line),
                                    ),
                            )
                            .child(
                                action_button(
                                    "stor-rebuild-idx",
                                    if self.rebuilding_index {
                                        "Rebuilding…"
                                    } else {
                                        "Rebuild index"
                                    },
                                    ButtonVariant::Secondary,
                                    ButtonSize::Sm,
                                    self.rebuilding_index,
                                    &theme,
                                    ui_scale,
                                )
                                .when(!self.rebuilding_index, |el| {
                                    el.on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| this.rebuild_index_async(cx)),
                                    )
                                }),
                            ),
                    )
                    .child(
                        div()
                            .p(scale_px(12.0, ui_scale))
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(theme.border_subtle)
                            .bg(theme.bg_surface)
                            .flex()
                            .flex_col()
                            .gap(scale_px(10.0, ui_scale))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(scale_px(13.0, ui_scale))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(theme.text_primary)
                                            .child("Backup & maintenance"),
                                    )
                                    .child(
                                        div()
                                            .text_size(scale_px(11.5, ui_scale))
                                            .text_color(theme.text_secondary)
                                            .child(
                                                "Export or restore a full workspace snapshot, or clear temporary caches and old logs.",
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(scale_px(8.0, ui_scale))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(scale_px(8.0, ui_scale))
                                            .child(
                                                div()
                                                    .id("stor-export")
                                                    .px(scale_px(10.0, ui_scale))
                                                    .py(scale_px(5.0, ui_scale))
                                                    .rounded(px(4.0))
                                                    .bg(theme.bg_elevated)
                                                    .border_1()
                                                    .border_color(theme.border_subtle)
                                                    .cursor_pointer()
                                                    .hover(|s| {
                                                        s.bg(theme.bg_subtle)
                                                            .border_color(theme.border_strong)
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .text_size(scale_px(11.5, ui_scale))
                                                    .text_color(theme.text_primary)
                                                    .child(
                                                        div()
                                                            .text_color(theme.text_muted)
                                                            .child("↓"),
                                                    )
                                                    .child("Export backup…")
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(|this, _, _, cx| {
                                                            this.export_backup(cx)
                                                        }),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id("stor-restore")
                                                    .px(scale_px(10.0, ui_scale))
                                                    .py(scale_px(5.0, ui_scale))
                                                    .rounded(px(4.0))
                                                    .bg(theme.bg_elevated)
                                                    .border_1()
                                                    .border_color(theme.border_subtle)
                                                    .cursor_pointer()
                                                    .hover(|s| {
                                                        s.bg(theme.bg_subtle)
                                                            .border_color(theme.border_strong)
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .text_size(scale_px(11.5, ui_scale))
                                                    .text_color(theme.text_primary)
                                                    .child(
                                                        div()
                                                            .text_color(theme.text_muted)
                                                            .child("↑"),
                                                    )
                                                    .child("Restore backup…")
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(|this, _, _, cx| {
                                                            this.begin_restore_backup(cx)
                                                        }),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("stor-maint")
                                            .px(scale_px(10.0, ui_scale))
                                            .py(scale_px(5.0, ui_scale))
                                            .rounded(px(4.0))
                                            .border_1()
                                            .border_color(theme.border_subtle)
                                            .when(!self.running_maintenance, |el| {
                                                el.cursor_pointer().hover(|s| {
                                                    s.bg(theme.bg_subtle)
                                                        .border_color(theme.border_strong)
                                                        .text_color(theme.text_primary)
                                                })
                                            })
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .text_size(scale_px(11.5, ui_scale))
                                            .text_color(theme.text_secondary)
                                            .child(render_icon(
                                                IconKind::Trash,
                                                scale_px(11.5, ui_scale),
                                                theme.text_muted,
                                            ))
                                            .child(if self.running_maintenance {
                                                "Cleaning…"
                                            } else {
                                                "Clear cache & prune logs"
                                            })
                                            .when(!self.running_maintenance, |el| {
                                                el.on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, _, _, cx| {
                                                        this.run_maintenance_async(cx)
                                                    }),
                                                )
                                            }),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .p(scale_px(12.0, ui_scale))
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(theme.border_subtle)
                            .bg(theme.bg_surface)
                            .flex()
                            .flex_col()
                            .gap(scale_px(6.0, ui_scale))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .mb(px(2.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_size(scale_px(13.0, ui_scale))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(theme.text_primary)
                                                    .child("Storage locations"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(scale_px(11.5, ui_scale))
                                                    .text_color(theme.text_secondary)
                                                    .child(
                                                        "Hover or click any path to copy it to the clipboard.",
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap(scale_px(6.0, ui_scale))
                                            .child(
                                                action_button(
                                                    "stor-open-config",
                                                    "Open config folder",
                                                    ButtonVariant::Secondary,
                                                    ButtonSize::Sm,
                                                    false,
                                                    &theme,
                                                    ui_scale,
                                                )
                                                .on_mouse_down(MouseButton::Left, move |_, _, _| {
                                                    let _ = open_directory(&config_dir);
                                                }),
                                            )
                                            .child(
                                                action_button(
                                                    "stor-open-data",
                                                    "Open data folder",
                                                    ButtonVariant::Secondary,
                                                    ButtonSize::Sm,
                                                    false,
                                                    &theme,
                                                    ui_scale,
                                                )
                                                .on_mouse_down(MouseButton::Left, move |_, _, _| {
                                                    let _ = open_directory(&data_dir);
                                                }),
                                            ),
                                    ),
                            )
                            .children(primary_paths.into_iter().map(|(label, val)| {
                                let copied = self.copied_path_label.as_deref() == Some(label);
                                build_path_row("path-copy", label, val, &shared_root, copied, cx)
                            }))
                            .child(
                                div()
                                    .id("stor-adv-toggle")
                                    .px(scale_px(8.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.bg_subtle))
                                    .flex()
                                    .items_center()
                                    .gap(scale_px(6.0, ui_scale))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.advanced_paths_open = !this.advanced_paths_open;
                                            cx.notify();
                                        }),
                                    )
                                    .child(render_icon(
                                        if self.advanced_paths_open {
                                            IconKind::ChevronDown
                                        } else {
                                            IconKind::ChevronRight
                                        },
                                        scale_px(12.0, ui_scale),
                                        theme.text_muted,
                                    ))
                                    .child(
                                        div()
                                            .text_size(scale_px(12.0, ui_scale))
                                            .text_color(theme.text_secondary)
                                            .child("Advanced storage paths"),
                                    ),
                            )
                            .when(self.advanced_paths_open, |el| {
                                el.children(advanced_paths.into_iter().map(|(label, val)| {
                                    let copied = self.copied_path_label.as_deref() == Some(label);
                                    build_path_row("adv-path", label, val, &shared_root, copied, cx)
                                }))
                            }),
                    )
                    .into_any_element()
            }
        };

        let restore_modal = self.pending_restore_path.as_ref().map(|path| {
            let path_display = path.display().to_string();
            modal_backdrop(
                "settings-restore-confirm",
                div()
                    .w(scale_px(420.0, ui_scale))
                    .p(scale_px(16.0, ui_scale))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(theme.border_strong)
                    .bg(theme.bg_elevated)
                    .flex()
                    .flex_col()
                    .gap(scale_px(10.0, ui_scale))
                    .child(
                        div()
                            .text_size(scale_px(14.5, ui_scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("Restore workspace backup?"),
                    )
                    .child(
                        div()
                            .text_size(scale_px(12.5, ui_scale))
                            .text_color(theme.text_secondary)
                            .child(format!(
                                "Graphite will replace matching workspace data from '{}' and save a SQLite safety snapshot first.",
                                path_display
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(scale_px(8.0, ui_scale))
                            .child(
                                action_button(
                                    "restore-cancel",
                                    "Cancel",
                                    ButtonVariant::Ghost,
                                    ButtonSize::Sm,
                                    false,
                                    &theme,
                                    ui_scale,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.pending_restore_path = None;
                                        cx.notify();
                                    }),
                                ),
                            )
                            .child(
                                action_button(
                                    "restore-confirm",
                                    "Restore backup",
                                    ButtonVariant::Danger,
                                    ButtonSize::Sm,
                                    false,
                                    &theme,
                                    ui_scale,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| this.confirm_restore_backup(cx)),
                                ),
                            ),
                    )
                    .into_any_element(),
                &theme,
            )
        });

        div()
            .id("settings-workspace")
            .track_focus(&self.focus_handle)
            .size_full()
            .relative()
            .flex()
            .bg(theme.bg_canvas)
            .capture_key_down(cx.listener(Self::handle_shortcut_key_down))
            .child(sidebar)
            .child(
                div()
                    .id("settings-content-scroll")
                    .flex_1()
                    .h_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll_handle)
                    .p(scale_px(28.0, ui_scale))
                    .flex()
                    .flex_col()
                    .gap(scale_px(14.0, ui_scale))
                    .child(
                        div()
                            .w_full()
                            .max_w(px(740.0))
                            .mx_auto()
                            .flex()
                            .flex_col()
                            .gap(scale_px(14.0, ui_scale))
                            .when_some(self.inline_error.as_ref(), |el, err| {
                                el.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(scale_px(8.0, ui_scale))
                                        .child(error_banner(
                                            "Settings operation failed",
                                            err,
                                            &theme,
                                            ui_scale,
                                        ))
                                        .child(
                                            div().flex().justify_end().child(
                                                action_button(
                                                    "settings-err-reload",
                                                    "Reload",
                                                    ButtonVariant::Secondary,
                                                    ButtonSize::Sm,
                                                    false,
                                                    &theme,
                                                    ui_scale,
                                                )
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(|this, _, _, cx| {
                                                        this.reload_all(cx)
                                                    }),
                                                ),
                                            ),
                                        ),
                                )
                            })
                            .child(content),
                    ),
            )
            .when_some(restore_modal, |el, modal| el.child(modal))
            .into_any_element()
    }
}

fn section_title(
    title: &str,
    description: &str,
    theme: &GraphiteTheme,
    ui_scale: u32,
) -> AnyElement {
    div()
        .pb(scale_px(6.0, ui_scale))
        .border_b_1()
        .border_color(theme.border_subtle)
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .font_family(crate::app::theme::display_font_family())
                .text_size(scale_px(16.0, ui_scale))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(title.to_string()),
        )
        .child(
            div()
                .text_size(scale_px(12.0, ui_scale))
                .text_color(theme.text_secondary)
                .child(description.to_string()),
        )
        .into_any_element()
}

fn stepper_control(
    id_prefix: &'static str,
    value_label: String,
    at_min: bool,
    at_max: bool,
    theme: &GraphiteTheme,
    ui_scale: u32,
    on_dec: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
    on_inc: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
    on_reset: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(scale_px(6.0, ui_scale))
        .child(
            action_button(
                format!("{id_prefix}-dec"),
                "",
                ButtonVariant::Secondary,
                ButtonSize::Sm,
                at_min,
                theme,
                ui_scale,
            )
            .gap(px(0.0))
            .child(render_icon(
                IconKind::Minimize,
                scale_px(14.0, ui_scale),
                theme.text_primary,
            ))
            .when(!at_min, |el| el.on_mouse_down(MouseButton::Left, on_dec)),
        )
        .child(
            div()
                .min_w(scale_px(56.0, ui_scale))
                .text_center()
                .text_size(scale_px(12.5, ui_scale))
                .text_color(theme.text_primary)
                .child(value_label),
        )
        .child(
            action_button(
                format!("{id_prefix}-inc"),
                "",
                ButtonVariant::Secondary,
                ButtonSize::Sm,
                at_max,
                theme,
                ui_scale,
            )
            .gap(px(0.0))
            .child(render_icon(
                IconKind::Plus,
                scale_px(14.0, ui_scale),
                theme.text_primary,
            ))
            .when(!at_max, |el| el.on_mouse_down(MouseButton::Left, on_inc)),
        )
        .child(
            action_button(
                format!("{id_prefix}-rst"),
                "",
                ButtonVariant::Ghost,
                ButtonSize::Sm,
                false,
                theme,
                ui_scale,
            )
            .gap(px(0.0))
            .child(render_icon(
                IconKind::Undo,
                scale_px(14.0, ui_scale),
                theme.text_secondary,
            ))
            .on_mouse_down(MouseButton::Left, on_reset),
        )
        .into_any_element()
}

fn setting_row(
    label: &str,
    description: impl Into<String>,
    control: AnyElement,
    theme: &GraphiteTheme,
    ui_scale: u32,
) -> AnyElement {
    div()
        .p(scale_px(12.0, ui_scale))
        .rounded(px(6.0))
        .border_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_surface)
        .flex()
        .items_center()
        .justify_between()
        .gap(scale_px(16.0, ui_scale))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(scale_px(13.0, ui_scale))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_size(scale_px(12.0, ui_scale))
                        .text_color(theme.text_secondary)
                        .child(description.into()),
                ),
        )
        .child(control)
        .into_any_element()
}
