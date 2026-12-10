#[cfg(windows)]
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtlasCursor {
    Default,
    Select,
    OpenHand,
    Dragging,
    Crosshair,
}

#[cfg(windows)]
fn load_cursor(svg: &str, name: &str, hotspot: (u16, u16)) -> Option<isize> {
    use std::{fs, os::windows::ffi::OsStrExt};

    use windows::Win32::UI::WindowsAndMessaging::LoadCursorFromFileW;
    use windows::core::PCWSTR;

    let source = svg.replace("currentColor", "#B94A50");
    let mut options = resvg::usvg::Options::default();
    options.resources_dir = None;
    let tree = resvg::usvg::Tree::from_data(source.as_bytes(), &options).ok()?;
    let size = tree.size();
    let scale = (20.0 / size.width().max(size.height()).max(1.0)).min(4.0);
    let width = (size.width() * scale).ceil().clamp(1.0, 256.0) as u32;
    let height = (size.height() * scale).ceil().clamp(1.0, 256.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)?;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&pixmap.take()).ok()?;
    }

    // Windows CUR files wrap an icon-directory header around the PNG payload.
    let mut cur_bytes = Vec::with_capacity(22 + png_bytes.len());
    cur_bytes.extend_from_slice(&[0, 0, 2, 0, 1, 0]);
    cur_bytes.extend_from_slice(&[width as u8, height as u8, 0, 0]);
    cur_bytes.extend_from_slice(&hotspot.0.to_le_bytes());
    cur_bytes.extend_from_slice(&hotspot.1.to_le_bytes());
    cur_bytes.extend_from_slice(&(png_bytes.len() as u32).to_le_bytes());
    cur_bytes.extend_from_slice(&22_u32.to_le_bytes());
    cur_bytes.extend_from_slice(&png_bytes);

    let path =
        std::env::temp_dir().join(format!("graphite-atlas-{name}-{}.cur", std::process::id()));
    fs::write(&path, cur_bytes).ok()?;
    let wide_path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let loaded = unsafe { LoadCursorFromFileW(PCWSTR(wide_path.as_ptr())) }.ok();
    let _ = fs::remove_file(path);
    loaded.map(|cursor| cursor.0 as isize)
}

#[cfg(windows)]
fn select_cursor() -> Option<isize> {
    static CURSOR: OnceLock<Option<isize>> = OnceLock::new();
    CURSOR
        .get_or_init(|| {
            load_cursor(
                include_str!("../../assets/lucide/mouse-pointer-2.svg"),
                "select",
                (3, 3),
            )
        })
        .to_owned()
}

#[cfg(windows)]
fn open_hand_cursor() -> Option<isize> {
    static CURSOR: OnceLock<Option<isize>> = OnceLock::new();
    CURSOR
        .get_or_init(|| {
            load_cursor(
                include_str!("../../assets/lucide/hand.svg"),
                "open-hand",
                (10, 10),
            )
        })
        .to_owned()
}

#[cfg(windows)]
fn dragging_cursor() -> Option<isize> {
    static CURSOR: OnceLock<Option<isize>> = OnceLock::new();
    CURSOR
        .get_or_init(|| {
            load_cursor(
                include_str!("../../assets/lucide/move.svg"),
                "dragging",
                (10, 10),
            )
        })
        .to_owned()
}

#[cfg(windows)]
fn crosshair_cursor() -> Option<isize> {
    static CURSOR: OnceLock<Option<isize>> = OnceLock::new();
    CURSOR
        .get_or_init(|| {
            load_cursor(
                include_str!("../../assets/lucide/crosshair.svg"),
                "crosshair",
                (10, 10),
            )
        })
        .to_owned()
}

#[cfg(windows)]
pub fn set_atlas_cursor(cursor: AtlasCursor) {
    use windows::Win32::UI::WindowsAndMessaging::{
        HCURSOR, IDC_ARROW, IDC_CROSS, IDC_HAND, IDC_SIZEALL, LoadCursorW, SetCursor,
    };

    let native_cursor = match cursor {
        AtlasCursor::Default => unsafe { LoadCursorW(None, IDC_ARROW).ok() },
        AtlasCursor::Select => select_cursor()
            .map(|cursor| HCURSOR(cursor as _))
            .or_else(|| unsafe { LoadCursorW(None, IDC_ARROW).ok() }),
        AtlasCursor::OpenHand => open_hand_cursor()
            .map(|cursor| HCURSOR(cursor as _))
            .or_else(|| unsafe { LoadCursorW(None, IDC_HAND).ok() }),
        AtlasCursor::Dragging => dragging_cursor()
            .map(|cursor| HCURSOR(cursor as _))
            .or_else(|| unsafe { LoadCursorW(None, IDC_SIZEALL).ok() }),
        AtlasCursor::Crosshair => crosshair_cursor()
            .map(|cursor| HCURSOR(cursor as _))
            .or_else(|| unsafe { LoadCursorW(None, IDC_CROSS).ok() }),
    };
    unsafe {
        SetCursor(native_cursor);
    }
}

#[cfg(not(windows))]
pub fn set_atlas_cursor(_cursor: AtlasCursor) {}
