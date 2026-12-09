use gpui::{Bounds, Pixels, WindowBounds, WindowDecorations, WindowOptions, px, size};
use graphite_core::storage::settings::WindowGeometry;
use graphite_core::window::{MonitorRect, sanitize_window_placement};

pub const DEFAULT_MAIN_WIDTH: u32 = 1200;
pub const DEFAULT_MAIN_HEIGHT: u32 = 760;
pub const MIN_MAIN_WIDTH: f32 = 680.0;
pub const MIN_MAIN_HEIGHT: f32 = 440.0;

/// Enumerates physical monitor rectangles on Windows for `sanitize_window_placement`.
#[cfg(windows)]
pub fn available_monitor_rects() -> Vec<MonitorRect> {
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    use windows::core::BOOL;

    unsafe extern "system" fn callback(
        _hmonitor: HMONITOR,
        _hdc: HDC,
        rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        if !rect.is_null() && data.0 != 0 {
            let rects = unsafe { &mut *(data.0 as *mut Vec<MonitorRect>) };
            let r = unsafe { *rect };
            let width = (r.right - r.left).max(0) as u32;
            let height = (r.bottom - r.top).max(0) as u32;
            rects.push(MonitorRect {
                x: r.left,
                y: r.top,
                width,
                height,
            });
        }
        BOOL(1)
    }

    let mut rects = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(callback),
            LPARAM(&mut rects as *mut Vec<MonitorRect> as isize),
        );
    }
    rects
}

#[cfg(not(windows))]
pub fn available_monitor_rects() -> Vec<MonitorRect> {
    Vec::new()
}

/// Builds `WindowOptions` for the main undecorated Graphite window, restoring validated geometry.
pub fn main_window_options(saved: &WindowGeometry) -> WindowOptions {
    let clamped = saved.clone().clamped();
    let width = if clamped.width == 960 && clamped.height == 640 && clamped.x.is_none() {
        DEFAULT_MAIN_WIDTH
    } else {
        clamped.width
    };
    let height = if clamped.width == 960 && clamped.height == 640 && clamped.x.is_none() {
        DEFAULT_MAIN_HEIGHT
    } else {
        clamped.height
    };

    let monitors = available_monitor_rects();
    let (safe_x, safe_y, safe_w, safe_h) = sanitize_window_placement(
        clamped.x,
        clamped.y,
        width.max(MIN_MAIN_WIDTH as u32),
        height.max(MIN_MAIN_HEIGHT as u32),
        MIN_MAIN_WIDTH as u32,
        MIN_MAIN_HEIGHT as u32,
        &monitors,
    );

    let bounds = Bounds {
        origin: gpui::Point {
            x: px(safe_x.unwrap_or(80) as f32),
            y: px(safe_y.unwrap_or(60) as f32),
        },
        size: size(px(safe_w as f32), px(safe_h as f32)),
    };

    let window_bounds = if clamped.maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    };

    WindowOptions {
        window_bounds: Some(window_bounds),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some("Graphite".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_decorations: Some(WindowDecorations::Client),
        window_min_size: Some(gpui::Size {
            width: Pixels::from(MIN_MAIN_WIDTH),
            height: Pixels::from(MIN_MAIN_HEIGHT),
        }),
        ..Default::default()
    }
}

/// Captures the Win32 HWND of the currently active window on this UI thread.
#[cfg(windows)]
pub fn active_window_raw_hwnd() -> Option<isize> {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    let hwnd = unsafe { GetActiveWindow() };
    if hwnd.0.is_null() {
        None
    } else {
        Some(hwnd.0 as isize)
    }
}

#[cfg(not(windows))]
pub fn active_window_raw_hwnd() -> Option<isize> {
    None
}

/// Hides a window without destroying it (used for close-to-tray on Windows).
#[cfg(windows)]
pub fn hide_window_by_hwnd(raw_hwnd: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
    if raw_hwnd != 0 {
        unsafe {
            let _ = ShowWindow(HWND(raw_hwnd as *mut std::ffi::c_void), SW_HIDE);
        }
    }
}

#[cfg(not(windows))]
pub fn hide_window_by_hwnd(_raw_hwnd: isize) {}

/// Restores and foregrounds a previously hidden window on Windows.
#[cfg(windows)]
pub fn show_and_restore_window_by_hwnd(raw_hwnd: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        IsIconic, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };
    if raw_hwnd != 0 {
        let hwnd = HWND(raw_hwnd as *mut std::ffi::c_void);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(windows))]
pub fn show_and_restore_window_by_hwnd(_raw_hwnd: isize) {}

/// Toggles Win32 `HWND_TOPMOST` / `HWND_NOTOPMOST` for auxiliary windows.
#[cfg(windows)]
pub fn set_window_always_on_top_by_hwnd(raw_hwnd: isize, always_on_top: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };
    if raw_hwnd != 0 {
        let hwnd = HWND(raw_hwnd as *mut std::ffi::c_void);
        let insert_after = if always_on_top {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(insert_after),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

#[cfg(not(windows))]
pub fn set_window_always_on_top_by_hwnd(_raw_hwnd: isize, _always_on_top: bool) {}

/// Converts a GPUI `Window` bounds + maximized state into a clamped `WindowGeometry`.
pub fn geometry_from_gpui_window(window: &gpui::Window) -> WindowGeometry {
    let bounds = window.bounds();
    WindowGeometry {
        x: Some(f32::from(bounds.origin.x).round() as i32),
        y: Some(f32::from(bounds.origin.y).round() as i32),
        width: (f32::from(bounds.size.width).round() as i32).max(1) as u32,
        height: (f32::from(bounds.size.height).round() as i32).max(1) as u32,
        maximized: window.is_maximized(),
    }
    .clamped()
}
