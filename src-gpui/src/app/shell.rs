use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::task::{Poll, Waker};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyWindowHandle, App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyUpEvent, ParentElement, Render, Styled, Window, div,
};
use graphite_core::documents::{
    StandaloneWindowRecord, read_text_document, upsert_standalone_window,
};
use graphite_core::notes::{CreateNoteInput, create_note, get_note, list_notes};
use graphite_core::state::AppState;
use graphite_core::storage::settings::SettingsPatch;
use graphite_core::window::VIEWER_WINDOW_PREFIX;

use crate::app::actions::{
    AtlasAddNote, AtlasCenterEntry, AtlasCenterSelection, AtlasConnectTool, AtlasDeleteSelection,
    AtlasFitAll, AtlasGroupSelection, AtlasInsertTool, AtlasPanDown, AtlasPanLeft, AtlasPanRight,
    AtlasPanTool, AtlasPanUp, AtlasRedo, AtlasSelectTool, AtlasTemporaryPan, AtlasToggleMinimap,
    AtlasUndo, AtlasZoomIn, AtlasZoomOut, AtlasZoomReset, CaptureFullPageScreenshot,
    CaptureVisibleScreenshot, CloseActiveModal, FocusNext, FocusPrev, GlobalSearch, NewStickyNote,
    OpenActive, OpenCommandPalette, OpenSettings, PaletteConfirm, PaletteNext, PalettePrevious,
    QuitApplication, SaveActive, SaveActiveAs, SwitchToAtlas, SwitchToTypeset, ToggleFocusMode,
    ToggleRail, TypesetCloseTab, TypesetFileMenu, TypesetNextTab, TypesetPreviousTab,
    TypesetReopenTab, TypesetToggleEditing, TypesetToggleOutline,
};
use crate::app::aux_windows::{open_standalone_viewer_window, open_sticky_note_window};
use crate::app::capture;
use crate::app::chrome::{ChromeProps, SaveIndicatorState, Workspace, render_window_chrome};
use crate::app::theme::{CHROME_HEIGHT_PX, GlobalUiScale, GraphiteTheme, scale_px};
use crate::atlas::AtlasWorkspace;
use crate::platform::hotkey::{GlobalHotkeyController, start_global_hotkey};
use crate::platform::local_ipc::{UiIpcAction, UiIpcEnvelope};
use crate::platform::tray::TrayAction;
use crate::platform::window::{
    active_window_raw_hwnd, geometry_from_gpui_window, hide_window_by_hwnd,
    show_and_restore_window_by_hwnd,
};
use crate::settings::SettingsWorkspace;
use crate::typeset::TypesetWorkspace;
use crate::ui::controls::{ToastTone, toast_pill};

#[derive(Default)]
pub struct WakeSignal {
    notified: AtomicBool,
    waker: Mutex<Option<Waker>>,
}

impl WakeSignal {
    pub fn notify(&self) {
        self.notified.store(true, Ordering::Release);
        if let Ok(mut guard) = self.waker.lock()
            && let Some(waker) = guard.take()
        {
            waker.wake();
        }
    }

    pub async fn wait(&self) {
        std::future::poll_fn(|cx| {
            if self.notified.swap(false, Ordering::AcqRel) {
                return Poll::Ready(());
            }
            if let Ok(mut guard) = self.waker.lock() {
                *guard = Some(cx.waker().clone());
            }
            if self.notified.swap(false, Ordering::AcqRel) {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await;
    }
}

pub struct ShellChannels {
    pub ipc_rx: mpsc::Receiver<UiIpcEnvelope>,
    pub tray_rx: mpsc::Receiver<TrayAction>,
    pub hotkey_rx: mpsc::Receiver<()>,
    pub hotkey_tx: mpsc::Sender<()>,
    pub wake_signal: Arc<WakeSignal>,
    pub wake_ui: Arc<dyn Fn() + Send + Sync>,
    pub hotkey_ctrl: Arc<Mutex<Option<GlobalHotkeyController>>>,
    pub tray_active: bool,
}

fn workspace_window_title(workspace: Workspace) -> &'static str {
    match workspace {
        Workspace::Atlas => "Graffiti — Trace",
        Workspace::Typeset => "Graffiti — Ink",
        Workspace::Settings => "Graffiti — Settings",
    }
}

fn view_id_for_workspace(workspace: Workspace) -> Option<&'static str> {
    match workspace {
        Workspace::Atlas => Some("canvas"),
        Workspace::Typeset => Some("documents"),
        Workspace::Settings => None,
    }
}

/// Root GPUI workspace shell managing Atlas, Typeset, Settings, shortcuts,
/// queued file opens, window lifecycle, and IPC/tray/hotkey dispatches.
pub struct GraphiteShell {
    pub state: Arc<AppState>,
    pub focus_handle: FocusHandle,
    pub active_workspace: Workspace,
    pub previous_workspace: Workspace,
    pub nav_history: Vec<Workspace>,
    pub focus_mode: bool,
    pub ui_scale: u32,
    pub atlas: Entity<AtlasWorkspace>,
    pub typeset: Entity<TypesetWorkspace>,
    pub settings: Entity<SettingsWorkspace>,
    pub pending_open_paths: Vec<PathBuf>,
    pub pending_open_markdown: Vec<(String, String)>,
    pub toast_message: Option<(String, ToastTone)>,
    toast_generation: u64,
    bounds_save_gen: u64,
    lifecycle_generation: u64,
    lifecycle_pending: bool,
    screenshot_busy: bool,
    main_hwnd: Option<isize>,
    pub channels: ShellChannels,
}

enum PendingLifecycle {
    Navigate {
        target: Workspace,
        window: Option<AnyWindowHandle>,
    },
    CloseWindow {
        window: AnyWindowHandle,
        tray_active: bool,
    },
    Quit,
}

enum LifecycleFlush {
    Waiting,
    Ready,
    Failed,
    Cancelled,
}

impl GraphiteShell {
    pub fn new(
        state: Arc<AppState>,
        initial_open_paths: Vec<PathBuf>,
        channels: ShellChannels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let ui_scale = state
            .storage
            .ui_preferences
            .get()
            .map(|p| p.ui_scale)
            .unwrap_or(100);
        let saved_view = state
            .storage
            .settings
            .get()
            .map(|s| s.last_active_view)
            .unwrap_or_else(|_| "canvas".to_string());

        let atlas = cx.new(|cx| AtlasWorkspace::new(Arc::clone(&state), cx));
        let typeset = cx.new(|cx| TypesetWorkspace::new(Arc::clone(&state), cx));
        let settings = cx.new(|cx| SettingsWorkspace::new(Arc::clone(&state), atlas.clone(), cx));

        let active_workspace = if !initial_open_paths.is_empty() || saved_view == "documents" {
            Workspace::Typeset
        } else {
            Workspace::Atlas
        };

        window.set_window_title(workspace_window_title(active_workspace));
        let main_hwnd = active_window_raw_hwnd();

        let state_close = Arc::clone(&state);
        let shell_close = cx.entity().clone();
        let tray_active = channels.tray_active;
        window.on_window_should_close(cx, move |window, cx| {
            let close_to_tray = state_close
                .storage
                .settings
                .get()
                .map(|s| s.close_to_tray)
                .unwrap_or(false);
            let geom = geometry_from_gpui_window(window);
            let _ = state_close.storage.settings.update(SettingsPatch {
                window: Some(geom),
                ..Default::default()
            });
            let mut allow_close = true;
            shell_close.update(cx, |shell, cx| {
                if !shell.flush_before_lifecycle(
                    PendingLifecycle::CloseWindow {
                        window: window.window_handle(),
                        tray_active,
                    },
                    cx,
                ) {
                    allow_close = false;
                    return;
                }
                if close_to_tray && tray_active {
                    let hwnd = shell.main_hwnd.or_else(active_window_raw_hwnd);
                    shell.main_hwnd = hwnd;
                    if let Some(h) = hwnd {
                        hide_window_by_hwnd(h);
                        allow_close = false;
                    }
                }
            });
            allow_close
        });

        cx.observe_window_bounds(window, |shell, window, cx| {
            shell.bounds_save_gen = shell.bounds_save_gen.wrapping_add(1);
            let generation = shell.bounds_save_gen;
            let geom = geometry_from_gpui_window(window);
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(450))
                    .await;
                let _ = this.update(cx, |shell, _| {
                    if shell.bounds_save_gen == generation {
                        let _ = shell.state.storage.settings.update(SettingsPatch {
                            window: Some(geom),
                            ..Default::default()
                        });
                    }
                });
            })
            .detach();
        })
        .detach();

        let mut shell = Self {
            state,
            focus_handle: cx.focus_handle(),
            active_workspace,
            previous_workspace: active_workspace,
            nav_history: vec![active_workspace],
            focus_mode: false,
            ui_scale,
            atlas,
            typeset,
            settings,
            pending_open_paths: initial_open_paths,
            pending_open_markdown: Vec::new(),
            toast_message: None,
            toast_generation: 0,
            bounds_save_gen: 0,
            lifecycle_generation: 0,
            lifecycle_pending: false,
            screenshot_busy: false,
            main_hwnd,
            channels,
        };

        cx.observe(&shell.settings, |shell, settings, cx| {
            let (err, status, req_back, shortcuts_changed) = settings.update(cx, |settings, _| {
                let back = settings.request_back;
                settings.request_back = false;
                let sc = settings.shortcuts_changed;
                settings.shortcuts_changed = false;
                (
                    settings.error.take(),
                    settings.status_message.take(),
                    back,
                    sc,
                )
            });
            if shortcuts_changed {
                shell.reapply_shortcuts(cx);
            }
            if req_back {
                shell.return_from_settings(None, cx);
            }
            if let Some(err) = err {
                shell.show_toast_with_tone(err, ToastTone::Error, cx);
            } else if let Some(msg) = status {
                shell.show_toast_with_tone(msg, ToastTone::Success, cx);
            }
        })
        .detach();
        cx.observe(&shell.atlas, |shell, atlas, cx| {
            let (message, open_req) = atlas.update(cx, |atlas, _| {
                let open_req = atlas.pending_open_in_ink.take();
                let message = atlas
                    .layer_error
                    .take()
                    .or_else(|| atlas.edit_error.take())
                    .or_else(|| {
                        if atlas.snapshot.is_some() {
                            atlas.error.take()
                        } else {
                            None
                        }
                    })
                    .or_else(|| atlas.status_notice.take());
                (message, open_req)
            });
            if let Some(req) = open_req {
                match req {
                    crate::atlas::workspace::PendingInkOpen::File(path) => {
                        shell.pending_open_paths.push(path);
                    }
                    crate::atlas::workspace::PendingInkOpen::Markdown { title, content } => {
                        shell.pending_open_markdown.push((title, content));
                    }
                }
                cx.notify();
            }
            if let Some(message) = message {
                shell.show_toast(message, cx);
            }
        })
        .detach();
        cx.observe(&shell.typeset, |shell, typeset, cx| {
            let message = typeset.update(cx, |typeset, _| typeset.error.take());
            if let Some(message) = message {
                shell.show_toast_with_tone(message, ToastTone::Error, cx);
            }
        })
        .detach();

        let wake = Arc::clone(&shell.channels.wake_signal);
        let win_handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            loop {
                wake.wait().await;
                let alive = cx.update_window(win_handle, |_, window, cx| {
                    let _ = this.update(cx, |shell, cx| {
                        shell.drain_background_events(window, cx);
                        cx.notify();
                    });
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        if let Some(warning) = shell.state.shortcut_warning() {
            shell.show_toast_with_tone(
                format!("Global shortcut warning: {warning}"),
                ToastTone::Error,
                cx,
            );
        }
        shell.flush_pending_opens(window, cx);
        shell
    }

    pub fn flush_pending_opens(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_open_paths.is_empty() && self.pending_open_markdown.is_empty() {
            return;
        }
        let paths: Vec<PathBuf> = self.pending_open_paths.drain(..).collect();
        let markdown_docs: Vec<(String, String)> = self.pending_open_markdown.drain(..).collect();
        self.typeset.update(cx, |ts, cx| {
            for path in paths {
                ts.open_file_path(&path, cx);
            }
            for (title, content) in markdown_docs {
                ts.open_markdown_content(title, content, cx);
            }
        });
        self.navigate_to(Workspace::Typeset, Some(window), cx);
    }

    pub fn navigate_to(
        &mut self,
        target: Workspace,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.active_workspace != target {
            let pending = PendingLifecycle::Navigate {
                target,
                window: window.as_deref().map(Window::window_handle),
            };
            if !self.flush_before_lifecycle(pending, cx) {
                return;
            }
        }
        self.navigate_now(target, window, cx);
    }

    fn navigate_now(
        &mut self,
        target: Workspace,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if target != Workspace::Settings {
            self.previous_workspace = target;
        } else if self.active_workspace != Workspace::Settings {
            self.previous_workspace = self.active_workspace;
        }
        if self.active_workspace != target {
            self.nav_history.push(target);
            if self.nav_history.len() > 32 {
                self.nav_history.remove(0);
            }
        }
        self.active_workspace = target;
        if let Some(view_id) = view_id_for_workspace(target) {
            let _ = self.state.storage.settings.update(SettingsPatch {
                last_active_view: Some(view_id.to_string()),
                ..Default::default()
            });
        }
        if let Some(win) = window {
            win.set_window_title(workspace_window_title(target));
        }
        cx.notify();
    }

    pub fn return_from_settings(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        while self.nav_history.last() == Some(&Workspace::Settings) {
            self.nav_history.pop();
        }
        let target = self
            .nav_history
            .last()
            .copied()
            .filter(|w| *w != Workspace::Settings)
            .unwrap_or(self.previous_workspace);
        self.navigate_to(target, window, cx);
    }

    fn flush_before_lifecycle(&mut self, action: PendingLifecycle, cx: &mut Context<Self>) -> bool {
        if self.lifecycle_pending {
            return false;
        }
        if self.atlas.read(cx).board_busy || self.typeset.read(cx).has_pending_save_writes() {
            self.show_toast("Finishing pending saves…", cx);
            self.defer_lifecycle(action, cx);
            return false;
        }
        if !self.drain_pending_saves(cx) {
            if self.atlas.read(cx).board_busy || self.typeset.read(cx).has_pending_save_writes() {
                self.show_toast("Finishing pending saves…", cx);
                self.defer_lifecycle(action, cx);
            } else {
                self.show_toast("Save failed; pending action canceled.", cx);
            }
            return false;
        }
        true
    }

    fn defer_lifecycle(&mut self, action: PendingLifecycle, cx: &mut Context<Self>) {
        if self.lifecycle_pending {
            return;
        }
        self.lifecycle_pending = true;
        self.lifecycle_generation = self.lifecycle_generation.wrapping_add(1);
        let generation = self.lifecycle_generation;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(80))
                    .await;
                let outcome = this.update(cx, |shell, cx| {
                    if !shell.lifecycle_pending || shell.lifecycle_generation != generation {
                        return LifecycleFlush::Cancelled;
                    }
                    if shell.atlas.read(cx).board_busy
                        || shell.typeset.read(cx).has_pending_save_writes()
                    {
                        return LifecycleFlush::Waiting;
                    }
                    if !shell.drain_pending_saves(cx) {
                        if shell.atlas.read(cx).board_busy
                            || shell.typeset.read(cx).has_pending_save_writes()
                        {
                            return LifecycleFlush::Waiting;
                        }
                        shell.lifecycle_pending = false;
                        return LifecycleFlush::Failed;
                    }
                    shell.lifecycle_pending = false;
                    LifecycleFlush::Ready
                });
                let Ok(outcome) = outcome else {
                    return;
                };
                match outcome {
                    LifecycleFlush::Waiting => continue,
                    LifecycleFlush::Cancelled => return,
                    LifecycleFlush::Failed => {
                        let _ = this.update(cx, |shell, cx| {
                            shell.show_toast("Save failed; pending action canceled.", cx);
                        });
                        return;
                    }
                    LifecycleFlush::Ready => match action {
                        PendingLifecycle::Navigate { target, window } => {
                            let _ = this.update(cx, |shell, cx| {
                                shell.navigate_now(target, None, cx);
                            });
                            if let Some(handle) = window {
                                let _ = cx.update_window(handle, |_, window, _| {
                                    window.set_window_title(workspace_window_title(target));
                                });
                            }
                        }
                        PendingLifecycle::Quit => {
                            let _ = this.update(cx, |_, cx| cx.quit());
                        }
                        PendingLifecycle::CloseWindow {
                            window,
                            tray_active,
                        } => {
                            let hide_hwnd = this
                                .update(cx, |shell, _| {
                                    let close_to_tray = shell
                                        .state
                                        .storage
                                        .settings
                                        .get()
                                        .map(|settings| settings.close_to_tray)
                                        .unwrap_or(false);
                                    (close_to_tray && tray_active)
                                        .then(|| shell.main_hwnd.or_else(active_window_raw_hwnd))
                                        .flatten()
                                })
                                .ok()
                                .flatten();
                            if let Some(hwnd) = hide_hwnd {
                                hide_window_by_hwnd(hwnd);
                            } else {
                                let _ = cx.update_window(window, |_, window, _| {
                                    window.remove_window();
                                });
                            }
                        }
                    },
                }
                return;
            }
        })
        .detach();
    }

    pub fn request_close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let geom = geometry_from_gpui_window(window);
        let _ = self.state.storage.settings.update(SettingsPatch {
            window: Some(geom),
            ..Default::default()
        });
        if !self.flush_before_lifecycle(
            PendingLifecycle::CloseWindow {
                window: window.window_handle(),
                tray_active: self.channels.tray_active,
            },
            cx,
        ) {
            return;
        }
        let close_to_tray = self
            .state
            .storage
            .settings
            .get()
            .map(|s| s.close_to_tray)
            .unwrap_or(false);
        if close_to_tray && self.channels.tray_active {
            let hwnd = self.main_hwnd.or_else(active_window_raw_hwnd);
            self.main_hwnd = hwnd;
            if let Some(h) = hwnd {
                hide_window_by_hwnd(h);
                return;
            }
        }
        window.remove_window();
    }

    pub fn reapply_shortcuts(&mut self, cx: &mut Context<Self>) {
        if let Ok(settings) = self.state.storage.settings.get() {
            crate::app::actions::register_keybindings_from_settings(&settings, cx);
            let next_ctrl = start_global_hotkey(
                &settings.quick_capture_shortcut,
                self.channels.hotkey_tx.clone(),
                Arc::clone(&self.channels.wake_ui),
            );
            self.state.set_shortcut_warning(next_ctrl.warning.clone());
            if let Some(warning) = next_ctrl.warning.as_ref() {
                self.show_toast_with_tone(
                    format!("Global shortcut warning: {warning}"),
                    ToastTone::Error,
                    cx,
                );
            }
            if let Ok(mut guard) = self.channels.hotkey_ctrl.lock() {
                *guard = Some(next_ctrl);
            }
        }
    }

    fn toggle_focus_mode(&mut self, cx: &mut Context<Self>) {
        self.focus_mode = !self.focus_mode;
        if self.focus_mode {
            self.atlas.update(cx, |at, cx| {
                at.rail_open = false;
                at.rail_pinned = false;
                at.inspector_open = false;
                cx.notify();
            });
            self.typeset.update(cx, |ts, cx| {
                ts.outline.open = false;
                ts.rail_open = false;
                ts.rail_pinned = false;
                cx.notify();
            });
        }
        cx.notify();
    }

    fn capture_full_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.screenshot_busy {
            return;
        }
        let target = if self.active_workspace == Workspace::Typeset {
            self.typeset.read(cx).active_scroll_target()
        } else {
            None
        };
        let Some(target) = target else {
            match capture::capture_visible_to_clipboard() {
                Ok(()) => self.show_toast_with_tone(
                    "Full-page screenshot copied to clipboard",
                    ToastTone::Success,
                    cx,
                ),
                Err(err) => self.show_toast_with_tone(
                    format!("Screenshot failed: {err}"),
                    ToastTone::Error,
                    cx,
                ),
            }
            return;
        };

        let (viewport_h, max_offset_y, original_scroll_y) = target.scroll_metrics();
        if max_offset_y <= 1.0 || viewport_h <= 1.0 {
            match capture::capture_visible_to_clipboard() {
                Ok(()) => self.show_toast_with_tone(
                    "Full-page screenshot copied to clipboard",
                    ToastTone::Success,
                    cx,
                ),
                Err(err) => self.show_toast_with_tone(
                    format!("Screenshot failed: {err}"),
                    ToastTone::Error,
                    cx,
                ),
            }
            return;
        }

        self.screenshot_busy = true;
        self.show_toast("Preparing full-page screenshot…", cx);
        let chrome_h = (CHROME_HEIGHT_PX * (self.ui_scale as f32 / 100.0)).round() as u32;
        let win_handle = window.window_handle();

        cx.spawn(async move |this, cx| {
            let mut tiles: Vec<(u32, Vec<u8>)> = Vec::new();
            let mut captured_width: u32 = 0;
            let step = (viewport_h - 48.0).max(160.0);
            let mut offset = 0.0_f32;
            let mut first_tile = true;
            let mut capture_err: Option<String> = None;

            loop {
                let target_offset = offset.min(max_offset_y);
                target.set_scroll_y(target_offset);
                let _ = cx.update_window(win_handle, |_, window, _| window.refresh());
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(80))
                    .await;

                match capture::capture_foreground_client_rgba() {
                    Ok((w, h, rgba)) => {
                        if captured_width == 0 {
                            captured_width = w;
                        }
                        if w == captured_width {
                            if first_tile {
                                tiles.push((h, rgba));
                                first_tile = false;
                            } else {
                                let (cropped_h, cropped) =
                                    capture::crop_rgba_top(w, h, &rgba, chrome_h);
                                tiles.push((cropped_h, cropped));
                            }
                        }
                    }
                    Err(err) => {
                        capture_err = Some(err.to_string());
                        break;
                    }
                }

                if target_offset >= max_offset_y - 0.5 || tiles.len() >= 24 {
                    break;
                }
                offset += step;
            }

            target.set_scroll_y(original_scroll_y);
            let _ = cx.update_window(win_handle, |_, window, _| window.refresh());

            let res = match capture_err {
                Some(err) => Err(err),
                None => capture::compose_tiles_to_clipboard(captured_width, tiles)
                    .map_err(|e| e.to_string()),
            };

            let _ = this.update(cx, |shell, cx| {
                shell.screenshot_busy = false;
                match res {
                    Ok(()) => shell.show_toast_with_tone(
                        "Full-page screenshot copied to clipboard",
                        ToastTone::Success,
                        cx,
                    ),
                    Err(err) => shell.show_toast_with_tone(
                        format!("Screenshot failed: {err}"),
                        ToastTone::Error,
                        cx,
                    ),
                }
            });
        })
        .detach();
    }

    pub fn drain_background_events(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Ok(env) = self.channels.ipc_rx.try_recv() {
            let result = self.handle_ipc_action(env.action, window, cx);
            let _ = env.reply.send(result);
        }

        while let Ok(tray_action) = self.channels.tray_rx.try_recv() {
            match tray_action {
                TrayAction::OpenWorkspace => {
                    if let Some(h) = self.main_hwnd {
                        show_and_restore_window_by_hwnd(h);
                    }
                    window.activate_window();
                }
                TrayAction::NewQuickNote => {
                    if let Ok(note) = create_note(
                        &self.state.storage.db,
                        CreateNoteInput {
                            title: None,
                            content: None,
                            color: None,
                            project_id: None,
                            always_on_top: None,
                        },
                    ) {
                        open_sticky_note_window(Arc::clone(&self.state), note, cx);
                    }
                }
                TrayAction::ViewNotes => {
                    if let Some(h) = self.main_hwnd {
                        show_and_restore_window_by_hwnd(h);
                    }
                    window.activate_window();
                    if let Ok(notes) = list_notes(&self.state.storage.db) {
                        let open_notes: Vec<_> = notes
                            .iter()
                            .filter(|n| !n.archived && n.is_open)
                            .cloned()
                            .collect();
                        if !open_notes.is_empty() {
                            for note in open_notes {
                                open_sticky_note_window(Arc::clone(&self.state), note, cx);
                            }
                        } else if let Some(first) = notes.into_iter().find(|n| !n.archived) {
                            open_sticky_note_window(Arc::clone(&self.state), first, cx);
                        }
                    }
                }
                TrayAction::ExitGraphite => {
                    let geom = geometry_from_gpui_window(window);
                    let _ = self.state.storage.settings.update(SettingsPatch {
                        window: Some(geom),
                        ..Default::default()
                    });
                    if !self.flush_before_lifecycle(PendingLifecycle::Quit, cx) {
                        continue;
                    }
                    cx.quit();
                }
            }
        }

        while let Ok(()) = self.channels.hotkey_rx.try_recv() {
            if let Ok(note) = create_note(
                &self.state.storage.db,
                CreateNoteInput {
                    title: None,
                    content: None,
                    color: None,
                    project_id: None,
                    always_on_top: None,
                },
            ) {
                open_sticky_note_window(Arc::clone(&self.state), note, cx);
            }
        }
    }

    fn handle_ipc_action(
        &mut self,
        action: UiIpcAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<serde_json::Value, (String, String)> {
        match action {
            UiIpcAction::FocusMain => {
                if let Some(h) = self.main_hwnd {
                    show_and_restore_window_by_hwnd(h);
                }
                window.activate_window();
                Ok(serde_json::json!({ "focused": true }))
            }
            UiIpcAction::OpenDocument(path) => {
                let pb = PathBuf::from(&path);
                self.typeset.update(cx, |ts, cx| ts.open_file_path(&pb, cx));
                self.navigate_to(Workspace::Typeset, Some(window), cx);
                if let Some(h) = self.main_hwnd {
                    show_and_restore_window_by_hwnd(h);
                }
                window.activate_window();
                Ok(serde_json::json!({ "opened": path }))
            }
            UiIpcAction::ViewDocument(path) => {
                let doc =
                    read_text_document(&path).map_err(|e| (e.code().to_string(), e.to_string()))?;
                let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
                for b in doc.path.as_bytes() {
                    hash ^= u64::from(*b);
                    hash = hash.wrapping_mul(0x0100_0000_01b3);
                }
                let record = StandaloneWindowRecord {
                    window_id: format!("{VIEWER_WINDOW_PREFIX}{hash:016x}"),
                    doc_path: doc.path.clone(),
                    title: doc.title.clone(),
                    x: None,
                    y: None,
                    width: 860,
                    height: 680,
                    always_on_top: false,
                    mode: "reading".to_string(),
                };
                upsert_standalone_window(&self.state.storage.db, &record)
                    .map_err(|e| (e.code().to_string(), e.to_string()))?;
                let out: StandaloneWindowRecord = record.clone();
                open_standalone_viewer_window(Arc::clone(&self.state), record, cx);
                Ok(serde_json::json!(out))
            }
            UiIpcAction::OpenNote(note_id) => {
                let note = get_note(&self.state.storage.db, &note_id)
                    .map_err(|e| (e.code().to_string(), e.to_string()))?;
                open_sticky_note_window(Arc::clone(&self.state), note, cx);
                Ok(serde_json::json!({ "opened": true, "noteId": note_id }))
            }
            UiIpcAction::OpenProject(project_id) => {
                if let Some(h) = self.main_hwnd {
                    show_and_restore_window_by_hwnd(h);
                }
                window.activate_window();
                Ok(serde_json::json!({ "projectId": project_id }))
            }
        }
    }

    pub fn drain_pending_saves(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.typeset.update(cx, |ts, cx| ts.flush_pending_saves(cx)) {
            return false;
        }
        if let Err(error) = self
            .atlas
            .update(cx, |atlas, _| atlas.flush_pending_saves())
        {
            log::warn!("Could not save Trace session: {error}");
            self.show_toast_with_tone(
                format!("Could not save Trace session: {error}"),
                ToastTone::Error,
                cx,
            );
        }
        true
    }

    fn show_toast(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.show_toast_with_tone(msg, ToastTone::Info, cx);
    }

    fn show_toast_with_tone(
        &mut self,
        msg: impl Into<String>,
        tone: ToastTone,
        cx: &mut Context<Self>,
    ) {
        self.toast_message = Some((msg.into(), tone));
        self.toast_generation = self.toast_generation.wrapping_add(1);
        let generation = self.toast_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(5))
                .await;
            let _ = this.update(cx, |shell, cx| {
                if shell.toast_generation == generation {
                    shell.toast_message = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
}

impl Focusable for GraphiteShell {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for GraphiteShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.main_hwnd.is_none() {
            self.main_hwnd = active_window_raw_hwnd();
        }
        self.drain_background_events(window, cx);
        self.flush_pending_opens(window, cx);
        if let Ok(prefs) = self.state.storage.ui_preferences.get()
            && self.ui_scale != prefs.ui_scale
        {
            self.ui_scale = prefs.ui_scale;
            cx.set_global(GlobalUiScale(self.ui_scale));
        }

        let active_ws = self.active_workspace;
        let theme = GraphiteTheme::for_workspace(active_ws);
        let shell_handle = cx.entity().clone();
        let shell_close_handle = cx.entity().clone();
        window.set_window_title(workspace_window_title(active_ws));
        let prev_ws = self.previous_workspace;

        let on_open_palette: Option<Box<dyn Fn(&mut Window, &mut App)>> = match active_ws {
            Workspace::Atlas => {
                let h = shell_handle.clone();
                Some(Box::new(move |window, cx| {
                    h.update(cx, |shell, cx| {
                        shell
                            .atlas
                            .update(cx, |at, cx| at.toggle_palette(window, cx));
                        cx.notify();
                    });
                }))
            }
            Workspace::Typeset => {
                let h = shell_handle.clone();
                Some(Box::new(move |window, cx| {
                    h.update(cx, |shell, cx| {
                        shell
                            .typeset
                            .update(cx, |ts, cx| ts.toggle_palette(window, cx));
                        cx.notify();
                    });
                }))
            }
            Workspace::Settings => None,
        };

        let on_close_window: Option<Box<dyn Fn(&mut Window, &mut App)>> =
            Some(Box::new(move |window, cx| {
                shell_close_handle.update(cx, |shell, cx| {
                    shell.request_close_window(window, cx);
                });
            }));

        let (save_state, retry_save) = if active_ws == Workspace::Typeset {
            let workspace = self.typeset.read(cx);
            if let Some(tab) = workspace.active_tab().filter(|tab| tab.is_markdown()) {
                let save_error = workspace.error.as_deref().is_some_and(|error| {
                    error.starts_with("Could not save")
                        || error.starts_with("Could not autosave")
                        || error.starts_with("Could not preserve recovery")
                        || error.starts_with("Could not persist recovery")
                        || error.starts_with("Could not clear saved recovery")
                });
                let state = if tab.external_conflict {
                    SaveIndicatorState::Conflict
                } else if save_error {
                    SaveIndicatorState::Error
                } else if tab.dirty || workspace.has_pending_save_writes() {
                    SaveIndicatorState::Saving
                } else {
                    SaveIndicatorState::Saved
                };
                let retryable =
                    state == SaveIndicatorState::Error && workspace.active_save_is_retryable();
                (Some(state), retryable)
            } else {
                (None, false)
            }
        } else {
            (None, false)
        };
        let on_retry_save: Option<Box<dyn Fn(&mut Window, &mut App)>> = if retry_save {
            let handle = self.typeset.clone();
            Some(Box::new(move |_, cx| {
                handle.update(cx, |workspace, cx| {
                    workspace.retry_active_save(cx);
                });
            }))
        } else {
            None
        };

        let chrome = render_window_chrome(
            ChromeProps {
                active_workspace: active_ws,
                previous_workspace: prev_ws,
                rail_open: None,
                save_state,
                show_palette_button: false,
                ui_scale: self.ui_scale,
                top_bar_actions: Vec::new(),
            },
            window,
            &theme,
            move |target, window, cx| {
                shell_handle.update(cx, |shell, cx| shell.navigate_to(target, Some(window), cx));
            },
            on_retry_save,
            on_open_palette,
            None,
            on_close_window,
        );

        let active_view = match active_ws {
            Workspace::Atlas => self.atlas.clone().into_any_element(),
            Workspace::Typeset => self.typeset.clone().into_any_element(),
            Workspace::Settings => self.settings.clone().into_any_element(),
        };

        let workspace_context = match active_ws {
            Workspace::Atlas => "GraphiteShell Atlas",
            Workspace::Typeset => "GraphiteShell Typeset",
            Workspace::Settings => "GraphiteShell Settings",
        };

        let dismiss_handle = cx.entity().clone();

        div()
            .id("graphite-app-shell")
            .key_context(workspace_context)
            .track_focus(&self.focus_handle)
            .capture_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                if event.keystroke.key.as_str() == "space" {
                    this.atlas.update(cx, |at, cx| at.end_temporary_pan(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &SwitchToAtlas, window, cx| {
                this.navigate_to(Workspace::Atlas, Some(window), cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchToTypeset, window, cx| {
                this.navigate_to(Workspace::Typeset, Some(window), cx);
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                this.navigate_to(Workspace::Settings, Some(window), cx);
            }))
            .on_action(
                cx.listener(|this, _: &ToggleRail, _, cx| match this.active_workspace {
                    Workspace::Atlas => {
                        this.atlas.update(cx, |at, cx| at.toggle_rail(cx));
                    }
                    Workspace::Typeset => {
                        this.typeset.update(cx, |ts, cx| ts.toggle_rail(cx));
                    }
                    Workspace::Settings => {}
                }),
            )
            .on_action(cx.listener(|this, _: &OpenCommandPalette, window, cx| {
                match this.active_workspace {
                    Workspace::Atlas => {
                        this.atlas
                            .update(cx, |at, cx| at.toggle_palette(window, cx));
                    }
                    Workspace::Typeset => {
                        this.typeset
                            .update(cx, |ts, cx| ts.toggle_palette(window, cx));
                    }
                    Workspace::Settings => {
                        this.settings.update(cx, |ws, cx| {
                            ws.dismiss_overlays(cx);
                        });
                    }
                }
            }))
            .on_action(cx.listener(
                |this, _: &GlobalSearch, window, cx| match this.active_workspace {
                    Workspace::Atlas => {
                        this.atlas
                            .update(cx, |at, cx| at.toggle_palette(window, cx));
                    }
                    Workspace::Typeset => {
                        this.typeset
                            .update(cx, |ts, cx| ts.toggle_palette(window, cx));
                    }
                    Workspace::Settings => {
                        this.navigate_to(Workspace::Atlas, Some(window), cx);
                        this.atlas
                            .update(cx, |at, cx| at.toggle_palette(window, cx));
                    }
                },
            ))
            .on_action(cx.listener(|this, _: &NewStickyNote, _, cx| {
                if let Ok(note) = create_note(
                    &this.state.storage.db,
                    CreateNoteInput {
                        title: None,
                        content: None,
                        color: None,
                        project_id: None,
                        always_on_top: None,
                    },
                ) {
                    open_sticky_note_window(Arc::clone(&this.state), note, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleFocusMode, _, cx| {
                this.toggle_focus_mode(cx);
            }))
            .on_action(
                cx.listener(|this, _: &OpenActive, _, cx| match this.active_workspace {
                    Workspace::Atlas => {
                        this.atlas.update(cx, |at, cx| at.open_vault_dialog(cx));
                    }
                    Workspace::Typeset => {
                        this.typeset.update(cx, |ts, cx| ts.open_file_dialog(cx));
                    }
                    Workspace::Settings => {
                        this.settings.update(cx, |ws, cx| {
                            ws.dismiss_overlays(cx);
                        });
                    }
                }),
            )
            .on_action(cx.listener(|this, _: &SaveActive, _, cx| {
                if this.active_workspace == Workspace::Atlas {
                    this.atlas.update(cx, |at, cx| at.save_resource_edit(cx));
                    this.drain_pending_saves(cx);
                } else if this.active_workspace == Workspace::Typeset {
                    this.typeset
                        .update(cx, |typeset, cx| typeset.save_active(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &SaveActiveAs, _, cx| {
                if this.active_workspace == Workspace::Typeset {
                    this.typeset
                        .update(cx, |typeset, cx| typeset.save_active_as(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &AtlasSelectTool, _, cx| {
                this.atlas.update(cx, |at, cx| at.set_pan_tool(false, cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasPanTool, _, cx| {
                this.atlas.update(cx, |at, cx| at.set_pan_tool(true, cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasTemporaryPan, _, cx| {
                this.atlas.update(cx, |at, cx| at.begin_temporary_pan(cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasConnectTool, _, cx| {
                this.atlas
                    .update(cx, |atlas, cx| atlas.set_connect_tool(cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasInsertTool, window, cx| {
                this.atlas
                    .update(cx, |at, cx| at.toggle_palette(window, cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasGroupSelection, _, cx| {
                this.atlas.update(cx, |atlas, cx| atlas.group_selection(cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasAddNote, _, cx| {
                if let Ok(note) = create_note(
                    &this.state.storage.db,
                    CreateNoteInput {
                        title: None,
                        content: None,
                        color: None,
                        project_id: None,
                        always_on_top: None,
                    },
                ) {
                    open_sticky_note_window(Arc::clone(&this.state), note, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &AtlasToggleMinimap, _, cx| {
                this.atlas.update(cx, |atlas, cx| {
                    atlas.toggle_board_layer(|preferences| &mut preferences.minimap, cx)
                });
            }))
            .on_action(cx.listener(|this, _: &AtlasZoomIn, _, cx| {
                this.atlas.update(cx, |at, cx| at.zoom_at_center(1.1, cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasZoomOut, _, cx| {
                this.atlas.update(cx, |at, cx| at.zoom_at_center(0.9, cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasZoomReset, _, cx| {
                this.atlas.update(cx, |at, cx| at.reset_zoom(cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasFitAll, _, cx| {
                this.atlas.update(cx, |at, cx| at.fit_all_cards(cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasCenterSelection, _, cx| {
                this.atlas.update(cx, |at, cx| at.center_selection(cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasCenterEntry, _, cx| {
                this.atlas.update(cx, |at, cx| at.center_entry(cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasPanLeft, _, cx| {
                this.atlas.update(cx, |at, cx| at.pan_board(-48.0, 0.0, cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasPanRight, _, cx| {
                this.atlas.update(cx, |at, cx| at.pan_board(48.0, 0.0, cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasPanUp, _, cx| {
                this.atlas.update(cx, |at, cx| at.pan_board(0.0, -48.0, cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasPanDown, _, cx| {
                this.atlas.update(cx, |at, cx| at.pan_board(0.0, 48.0, cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasUndo, _, cx| {
                this.atlas.update(cx, |at, cx| at.undo_edit(cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasRedo, _, cx| {
                this.atlas.update(cx, |at, cx| at.redo_edit(cx));
            }))
            .on_action(cx.listener(|this, _: &AtlasDeleteSelection, _, cx| {
                this.atlas.update(cx, |at, cx| at.delete_selected(cx));
            }))
            .on_action(cx.listener(|this, _: &TypesetToggleOutline, _, cx| {
                if this.active_workspace == Workspace::Typeset {
                    this.typeset.update(cx, |ts, cx| ts.toggle_outline(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &TypesetToggleEditing, window, cx| {
                if this.active_workspace == Workspace::Typeset {
                    this.typeset
                        .update(cx, |ts, cx| ts.toggle_editing(window, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &TypesetFileMenu, _, cx| {
                if this.active_workspace == Workspace::Typeset {
                    this.typeset.update(cx, |ts, cx| ts.toggle_file_menu(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &TypesetCloseTab, _, cx| {
                if this.active_workspace == Workspace::Typeset {
                    this.typeset.update(cx, |ts, cx| ts.close_active_tab(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &TypesetReopenTab, _, cx| {
                if this.active_workspace == Workspace::Typeset {
                    this.typeset.update(cx, |ts, cx| ts.reopen_last_closed(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &TypesetNextTab, _, cx| {
                if this.active_workspace == Workspace::Typeset {
                    this.typeset.update(cx, |ts, cx| ts.cycle_tabs(1, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &TypesetPreviousTab, _, cx| {
                if this.active_workspace == Workspace::Typeset {
                    this.typeset.update(cx, |ts, cx| ts.cycle_tabs(-1, cx));
                }
            }))
            .on_action(
                cx.listener(|this, _: &PaletteNext, _, cx| match this.active_workspace {
                    Workspace::Atlas => {
                        this.atlas.update(cx, |at, cx| at.palette_move(1, cx));
                    }
                    Workspace::Typeset => {
                        this.typeset.update(cx, |ts, cx| ts.palette_move(1, cx));
                    }
                    Workspace::Settings => {
                        this.settings.update(cx, |ws, cx| {
                            ws.dismiss_overlays(cx);
                        });
                    }
                }),
            )
            .on_action(cx.listener(
                |this, _: &PalettePrevious, _, cx| match this.active_workspace {
                    Workspace::Atlas => {
                        this.atlas.update(cx, |at, cx| at.palette_move(-1, cx));
                    }
                    Workspace::Typeset => {
                        this.typeset.update(cx, |ts, cx| ts.palette_move(-1, cx));
                    }
                    Workspace::Settings => {
                        this.settings.update(cx, |ws, cx| {
                            ws.dismiss_overlays(cx);
                        });
                    }
                },
            ))
            .on_action(cx.listener(|this, _: &PaletteConfirm, window, cx| {
                match this.active_workspace {
                    Workspace::Atlas => {
                        this.atlas.update(cx, |at, cx| at.palette_confirm(cx));
                    }
                    Workspace::Typeset => {
                        this.typeset.update(cx, |ts, cx| {
                            if ts.group_edit.is_some() && !ts.palette_open {
                                ts.commit_group_edit(cx);
                            } else {
                                ts.palette_confirm(window, cx);
                            }
                        });
                    }
                    Workspace::Settings => {
                        this.settings.update(cx, |ws, cx| {
                            ws.dismiss_overlays(cx);
                        });
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &CaptureVisibleScreenshot, _, cx| {
                match capture::capture_visible_to_clipboard() {
                    Ok(()) => this.show_toast_with_tone(
                        "Visible screenshot copied to clipboard",
                        ToastTone::Success,
                        cx,
                    ),
                    Err(err) => this.show_toast_with_tone(
                        format!("Screenshot failed: {err}"),
                        ToastTone::Error,
                        cx,
                    ),
                }
            }))
            .on_action(
                cx.listener(|this, _: &CaptureFullPageScreenshot, window, cx| {
                    this.capture_full_page(window, cx);
                }),
            )
            .on_action(cx.listener(|_this, _: &FocusNext, window, cx| {
                window.focus_next(cx);
            }))
            .on_action(cx.listener(|_this, _: &FocusPrev, window, cx| {
                window.focus_prev(cx);
            }))
            .on_action(cx.listener(|this, _: &CloseActiveModal, window, cx| {
                match this.active_workspace {
                    Workspace::Atlas => {
                        this.atlas.update(cx, |at, cx| at.dismiss_overlays(cx));
                    }
                    Workspace::Typeset => {
                        this.typeset.update(cx, |ts, cx| {
                            ts.handle_escape(window, cx);
                        });
                    }
                    Workspace::Settings => {
                        this.settings.update(cx, |ws, cx| {
                            ws.dismiss_overlays(cx);
                        });
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &QuitApplication, window, cx| {
                let geom = geometry_from_gpui_window(window);
                let _ = this.state.storage.settings.update(SettingsPatch {
                    window: Some(geom),
                    ..Default::default()
                });
                if !this.flush_before_lifecycle(PendingLifecycle::Quit, cx) {
                    return;
                }
                cx.quit();
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.bg_canvas)
            .text_color(theme.text_primary)
            .font_family(crate::app::theme::ui_font_family())
            .child(chrome)
            .child(div().flex_1().min_h_0().w_full().child(active_view))
            .when_some(self.toast_message.as_ref(), |el, (msg, tone)| {
                let tone = *tone;
                let h = dismiss_handle.clone();
                el.child(
                    div()
                        .absolute()
                        .right(scale_px(16.0, self.ui_scale))
                        .bottom(scale_px(16.0, self.ui_scale))
                        .child(toast_pill(
                            msg,
                            tone,
                            &theme,
                            self.ui_scale,
                            move |_, cx| {
                                h.update(cx, |shell, cx| {
                                    shell.toast_message = None;
                                    cx.notify();
                                });
                            },
                        )),
                )
            })
    }
}
