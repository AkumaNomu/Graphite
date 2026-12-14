use std::sync::Arc;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    OpenWorkspace,
    NewQuickNote,
    ViewNotes,
    ExitGraphite,
}

pub struct TrayController {
    #[cfg(windows)]
    hwnd_raw: usize,
    thread: Option<JoinHandle<()>>,
}

impl TrayController {
    pub fn stop(&mut self) {
        #[cfg(windows)]
        if self.hwnd_raw != 0 {
            use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(self.hwnd_raw as *mut std::ffi::c_void)),
                    WM_CLOSE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for TrayController {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(windows)]
pub fn start_tray(
    action_tx: mpsc::Sender<TrayAction>,
    wake_ui: Arc<dyn Fn() + Send + Sync>,
) -> Result<TrayController, String> {
    use std::cell::RefCell;
    use std::sync::OnceLock;
    use std::time::Duration;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        DispatchMessageW, GetCursorPos, GetMessageW, IDI_APPLICATION, LoadIconW, MF_SEPARATOR,
        MF_STRING, MSG, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
        SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TrackPopupMenu, WINDOW_EX_STYLE,
        WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
        WS_OVERLAPPED,
    };
    use windows::core::HSTRING;

    const WM_TRAY_ICON: u32 = WM_APP + 101;
    const CMD_OPEN: usize = 1001;
    const CMD_NEW_NOTE: usize = 1002;
    const CMD_VIEW_NOTES: usize = 1003;
    const CMD_EXIT: usize = 1004;

    static TX_SLOT: OnceLock<(mpsc::Sender<TrayAction>, Arc<dyn Fn() + Send + Sync>)> =
        OnceLock::new();
    let _ = TX_SLOT.set((action_tx, wake_ui));

    thread_local! {
        static TRAY_STATE: RefCell<Option<(u32, NOTIFYICONDATAW)>> = const { RefCell::new(None) };
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let readd = TRAY_STATE.with(|cell| {
            if let Some((taskbar_msg, nid)) = cell.borrow().as_ref()
                && *taskbar_msg != 0
                && msg == *taskbar_msg
            {
                return Some(*nid);
            }
            None
        });
        if let Some(nid) = readd {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_ADD, &nid);
            }
            return LRESULT(0);
        }

        match msg {
            WM_TRAY_ICON => {
                let event = (lparam.0 & 0xFFFF) as u32;
                if event == WM_LBUTTONUP {
                    if let Some((tx, wake)) = TX_SLOT.get() {
                        let _ = tx.send(TrayAction::OpenWorkspace);
                        wake();
                    }
                } else if event == WM_RBUTTONUP {
                    let mut pt = POINT::default();
                    unsafe {
                        let _ = GetCursorPos(&mut pt);
                        if let Ok(menu) = CreatePopupMenu() {
                            let _ = AppendMenuW(
                                menu,
                                MF_STRING,
                                CMD_OPEN,
                                &HSTRING::from("Open Workspace"),
                            );
                            let _ = AppendMenuW(
                                menu,
                                MF_STRING,
                                CMD_NEW_NOTE,
                                &HSTRING::from("New Quick Note"),
                            );
                            let _ = AppendMenuW(
                                menu,
                                MF_STRING,
                                CMD_VIEW_NOTES,
                                &HSTRING::from("View Notes"),
                            );
                            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
                            let _ = AppendMenuW(
                                menu,
                                MF_STRING,
                                CMD_EXIT,
                                &HSTRING::from("Exit Graffiti"),
                            );
                            let _ = SetForegroundWindow(hwnd);
                            let _ = TrackPopupMenu(
                                menu,
                                TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                                pt.x,
                                pt.y,
                                None,
                                hwnd,
                                None,
                            );
                            let _ = DestroyMenu(menu);
                        }
                    }
                }
                LRESULT(0)
            }
            WM_COMMAND => {
                let cmd = wparam.0 & 0xFFFF;
                let action = match cmd {
                    CMD_OPEN => Some(TrayAction::OpenWorkspace),
                    CMD_NEW_NOTE => Some(TrayAction::NewQuickNote),
                    CMD_VIEW_NOTES => Some(TrayAction::ViewNotes),
                    CMD_EXIT => Some(TrayAction::ExitGraphite),
                    _ => None,
                };
                if let Some(action) = action
                    && let Some((tx, wake)) = TX_SLOT.get()
                {
                    let _ = tx.send(action);
                    wake();
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<usize, String>>(1);

    let thread = thread::spawn(move || unsafe {
        let hinstance = match GetModuleHandleW(None) {
            Ok(h) => h,
            Err(err) => {
                let _ = ready_tx.send(Err(format!("tray GetModuleHandleW failed: {err}")));
                return;
            }
        };
        let class_name = HSTRING::from("GraphiteTrayMessageWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: windows::core::PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            &class_name,
            &HSTRING::from("Graffiti Tray"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance.into()),
            None,
        ) {
            Ok(h) => h,
            Err(err) => {
                let _ = ready_tx.send(Err(format!("tray CreateWindowExW failed: {err}")));
                return;
            }
        };

        let hicon = load_embedded_tray_icon()
            .unwrap_or_else(|| LoadIconW(None, IDI_APPLICATION).unwrap_or_default());
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            hIcon: hicon,
            ..Default::default()
        };
        let tip: Vec<u16> = "Graffiti".encode_utf16().collect();
        for (idx, unit) in tip.iter().take(nid.szTip.len() - 1).enumerate() {
            nid.szTip[idx] = *unit;
        }
        let taskbar_created_msg = RegisterWindowMessageW(&HSTRING::from("TaskbarCreated"));
        TRAY_STATE.with(|cell| {
            *cell.borrow_mut() = Some((taskbar_created_msg, nid));
        });

        let mut added = false;
        for attempt in 0..5 {
            if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                added = true;
                break;
            }
            if attempt < 4 {
                thread::sleep(Duration::from_millis(200));
            }
        }
        if !added {
            TRAY_STATE.with(|cell| {
                *cell.borrow_mut() = None;
            });
            let _ = DestroyWindow(hwnd);
            let _ = ready_tx.send(Err(
                "Shell_NotifyIconW(NIM_ADD) failed to register tray icon".to_string(),
            ));
            return;
        }
        let _ = ready_tx.send(Ok(hwnd.0 as usize));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }

        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        TRAY_STATE.with(|cell| {
            *cell.borrow_mut() = None;
        });
    });

    let hwnd_raw = ready_rx
        .recv()
        .map_err(|_| "tray thread failed to start".to_string())??;
    Ok(TrayController {
        hwnd_raw,
        thread: Some(thread),
    })
}

#[cfg(windows)]
fn load_embedded_tray_icon() -> Option<windows::Win32::UI::WindowsAndMessaging::HICON> {
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, LR_DEFAULTCOLOR};

    const ICON_BYTES: &[u8] = include_bytes!("../../../packaging/windows/graphite.ico");
    if ICON_BYTES.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([ICON_BYTES[4], ICON_BYTES[5]]) as usize;
    let mut best: Option<(usize, usize, u32)> = None;
    for idx in 0..count {
        let off = 6 + idx * 16;
        if off + 16 > ICON_BYTES.len() {
            break;
        }
        let w = if ICON_BYTES[off] == 0 {
            256
        } else {
            ICON_BYTES[off] as u32
        };
        let bytes_in_res = u32::from_le_bytes([
            ICON_BYTES[off + 8],
            ICON_BYTES[off + 9],
            ICON_BYTES[off + 10],
            ICON_BYTES[off + 11],
        ]) as usize;
        let img_offset = u32::from_le_bytes([
            ICON_BYTES[off + 12],
            ICON_BYTES[off + 13],
            ICON_BYTES[off + 14],
            ICON_BYTES[off + 15],
        ]) as usize;
        if img_offset + bytes_in_res > ICON_BYTES.len() {
            continue;
        }
        // Prefer 32x32 or 16x16 PNG/DIB tray size.
        let score = if w == 32 {
            0
        } else if w == 16 {
            1
        } else {
            w.abs_diff(32) + 2
        };
        if best.is_none_or(|(_, _, bs)| score < bs) {
            best = Some((img_offset, bytes_in_res, score));
        }
    }
    let (img_offset, bytes_in_res, _) = best?;
    let slice = &ICON_BYTES[img_offset..img_offset + bytes_in_res];
    unsafe { CreateIconFromResourceEx(slice, true, 0x0003_0000, 32, 32, LR_DEFAULTCOLOR).ok() }
}

#[cfg(not(windows))]
pub fn start_tray(
    _action_tx: mpsc::Sender<TrayAction>,
    _wake_ui: Arc<dyn Fn() + Send + Sync>,
) -> Result<TrayController, String> {
    Ok(TrayController { thread: None })
}

#[cfg(all(test, windows))]
mod tests {
    use super::load_embedded_tray_icon;

    #[test]
    fn embedded_tray_icon_loads() {
        assert!(load_embedded_tray_icon().is_some());
    }
}
