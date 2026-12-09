mod app;
mod atlas;
mod platform;
mod settings;
mod typeset;
mod ui;

use std::ffi::OsString;
use std::sync::{Arc, Mutex, mpsc};

use gpui::AppContext;
use graphite_core::initialize;

use crate::app::actions::register_keybindings_from_settings;
use crate::app::aux_windows::restore_auxiliary_windows;
use crate::app::shell::{GraphiteShell, ShellChannels, WakeSignal};
use crate::app::theme::{GlobalUiScale, register_bundled_fonts, register_saved_custom_fonts};
use crate::platform::hotkey::start_global_hotkey;
use crate::platform::instance::{InstanceAcquisition, acquire_or_forward, extract_open_paths};
use crate::platform::local_ipc::start_local_ipc_server;
use crate::platform::paths::resolve_platform_app_directories;
use crate::platform::tray::start_tray;
use crate::platform::window::main_window_options;

fn main() {
    let args: Vec<OsString> = std::env::args_os().collect();
    let _instance_guard = match acquire_or_forward(&args) {
        Ok(InstanceAcquisition::Primary(guard)) => guard,
        Ok(InstanceAcquisition::SecondaryForwarded) => return,
        Err(err) => {
            eprintln!("Graphite single-instance initialization failed: {err}");
            return;
        }
    };

    let initial_open_paths = extract_open_paths(&args);
    let dirs = match resolve_platform_app_directories() {
        Ok(d) => d,
        Err(err) => {
            eprintln!("Graphite directory resolution failed: {err}");
            return;
        }
    };

    let state = match initialize(dirs) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("Graphite core initialization failed: {err}");
            return;
        }
    };

    let saved_settings = state.storage.settings.get().unwrap_or_default();
    let (ipc_tx, ipc_rx) = mpsc::channel();
    let (tray_tx, tray_rx) = mpsc::channel();
    let (hotkey_tx, hotkey_rx) = mpsc::channel();

    let app = gpui_platform::application();
    let wake_signal = Arc::new(WakeSignal::default());
    let wake_for_cb = Arc::clone(&wake_signal);
    let wake_ui: Arc<dyn Fn() + Send + Sync> = Arc::new(move || wake_for_cb.notify());

    let hotkey_ctrl = start_global_hotkey(
        &saved_settings.quick_capture_shortcut,
        hotkey_tx.clone(),
        Arc::clone(&wake_ui),
    );
    state.set_shortcut_warning(hotkey_ctrl.warning.clone());
    let shared_hotkey = Arc::new(Mutex::new(Some(hotkey_ctrl)));

    let state = Arc::new(state);
    let mut ipc_server =
        match start_local_ipc_server(Arc::clone(&state), ipc_tx, Arc::clone(&wake_ui)) {
            Ok(srv) => Some(srv),
            Err(err) => {
                log::warn!("Local IPC server disabled: {err}");
                None
            }
        };

    let mut tray_ctrl = match start_tray(tray_tx, Arc::clone(&wake_ui)) {
        Ok(ctrl) => Some(ctrl),
        Err(err) => {
            log::warn!("System tray disabled: {err}");
            None
        }
    };
    let tray_active = tray_ctrl.is_some();

    let window_opts = main_window_options(&saved_settings.window);
    let state_for_app = Arc::clone(&state);
    let shared_hotkey_for_app = Arc::clone(&shared_hotkey);
    let wake_signal_for_app = Arc::clone(&wake_signal);
    let wake_ui_for_app = Arc::clone(&wake_ui);

    app.run(move |cx| {
        register_bundled_fonts(cx);
        register_saved_custom_fonts(&state_for_app.storage.paths.data_dir, cx);
        register_keybindings_from_settings(&saved_settings, cx);
        let initial_scale = state_for_app
            .storage
            .ui_preferences
            .get()
            .map(|p| p.ui_scale)
            .unwrap_or(100);
        cx.set_global(GlobalUiScale(initial_scale));

        let channels = ShellChannels {
            ipc_rx,
            tray_rx,
            hotkey_rx,
            hotkey_tx,
            wake_signal: wake_signal_for_app,
            wake_ui: wake_ui_for_app,
            hotkey_ctrl: shared_hotkey_for_app,
            tray_active,
        };

        let state_for_window = Arc::clone(&state_for_app);
        let main_window_task = cx.open_window(window_opts, move |window, cx| {
            cx.new(|cx| {
                GraphiteShell::new(state_for_window, initial_open_paths, channels, window, cx)
            })
        });
        cx.spawn(async move |_| match main_window_task.await {
            Ok(_) => log::info!("Main GPUI window opened"),
            Err(err) => log::error!("Failed to open main GPUI window: {err:#}"),
        })
        .detach();

        restore_auxiliary_windows(&state_for_app, cx);
        cx.activate(true);
    });

    if let Ok(mut guard) = shared_hotkey.lock() {
        drop(guard.take());
    }
    if let Some(ref mut srv) = ipc_server {
        srv.stop();
    }
    if let Some(ref mut tray) = tray_ctrl {
        tray.stop();
    }
}
