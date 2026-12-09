use std::sync::Arc;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

pub struct GlobalHotkeyController {
    #[cfg(windows)]
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
    pub warning: Option<String>,
}

impl GlobalHotkeyController {
    pub fn stop(&mut self) {
        #[cfg(windows)]
        if self.thread_id != 0 {
            use windows::Win32::Foundation::{LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for GlobalHotkeyController {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Parses a shortcut combo like `"Alt+Shift+N"` into Win32 `(modifiers, vk)`.
pub fn parse_win32_hotkey(combo: &str) -> Result<(u32, u32), String> {
    let mut mods: u32 = 0;
    let mut key_token: Option<&str> = None;

    for raw in combo.split('+') {
        let part = raw.trim();
        if part.is_empty() {
            continue;
        }
        match part.to_ascii_lowercase().as_str() {
            "alt" | "option" => mods |= 0x0001,         // MOD_ALT
            "ctrl" | "control" => mods |= 0x0002,       // MOD_CONTROL
            "shift" => mods |= 0x0004,                  // MOD_SHIFT
            "super" | "win" | "meta" => mods |= 0x0008, // MOD_WIN
            _ => key_token = Some(part),
        }
    }

    let key = key_token.ok_or_else(|| format!("shortcut '{combo}' has no key"))?;
    let vk = if key.len() == 1 {
        let ch = key.chars().next().unwrap().to_ascii_uppercase();
        if ch.is_ascii_alphanumeric() {
            ch as u32
        } else {
            return Err(format!("unsupported key '{key}' in '{combo}'"));
        }
    } else if let Some(num) = key.strip_prefix('F').or_else(|| key.strip_prefix('f'))
        && let Ok(n) = num.parse::<u32>()
        && (1..=12).contains(&n)
    {
        0x70 + (n - 1)
    } else {
        return Err(format!("unsupported key '{key}' in '{combo}'"));
    };

    Ok((mods, vk))
}

#[cfg(windows)]
pub fn start_global_hotkey(
    combo: &str,
    on_trigger_tx: mpsc::Sender<()>,
    wake_ui: Arc<dyn Fn() + Send + Sync>,
) -> GlobalHotkeyController {
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        HOT_KEY_MODIFIERS, RegisterHotKey, UnregisterHotKey,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

    let parsed = match parse_win32_hotkey(combo) {
        Ok(v) => v,
        Err(err) => {
            return GlobalHotkeyController {
                thread_id: 0,
                thread: None,
                warning: Some(format!("Global quick-capture shortcut disabled: {err}")),
            };
        }
    };

    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<u32, String>>(1);
    let combo_owned = combo.to_string();

    let thread = thread::spawn(move || unsafe {
        let tid = GetCurrentThreadId();
        let (mods, vk) = parsed;
        if let Err(err) = RegisterHotKey(None, 1, HOT_KEY_MODIFIERS(mods), vk) {
            let _ = ready_tx.send(Err(format!(
                "Could not register global shortcut '{combo_owned}': {err}"
            )));
            return;
        }
        let _ = ready_tx.send(Ok(tid));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                let _ = on_trigger_tx.send(());
                wake_ui();
            }
        }
        let _ = UnregisterHotKey(None, 1);
    });

    match ready_rx.recv() {
        Ok(Ok(thread_id)) => GlobalHotkeyController {
            thread_id,
            thread: Some(thread),
            warning: None,
        },
        Ok(Err(warn)) => {
            let _ = thread.join();
            GlobalHotkeyController {
                thread_id: 0,
                thread: None,
                warning: Some(warn),
            }
        }
        Err(_) => GlobalHotkeyController {
            thread_id: 0,
            thread: None,
            warning: Some("Global quick-capture thread exited unexpectedly".to_string()),
        },
    }
}

#[cfg(not(windows))]
pub fn start_global_hotkey(
    _combo: &str,
    _on_trigger_tx: mpsc::Sender<()>,
    _wake_ui: Arc<dyn Fn() + Send + Sync>,
) -> GlobalHotkeyController {
    GlobalHotkeyController {
        thread: None,
        warning: None,
    }
}
