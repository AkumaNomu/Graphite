use serde::Serialize;

use crate::error::AppError;

pub const MAIN_WINDOW_ID: &str = "main";
pub const VIEWER_WINDOW_PREFIX: &str = "viewer_";
pub const STICKY_WINDOW_PREFIX: &str = "sticky_";
pub const MAX_WINDOW_TITLE_LEN: usize = 120;

/// Logical window category used to establish consistent window lifecycle conventions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowKind {
    Main,
    DocumentViewer,
    StickyNote,
}

/// Serializable metadata describing a managed desktop window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    pub id: String,
    pub kind: WindowKind,
    pub title: String,
    pub visible: bool,
    pub focused: bool,
    pub maximized: bool,
    pub minimized: bool,
}

/// Physical monitor rectangle used for safe window restoration across display changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub fn window_kind_for_id(id: &str) -> WindowKind {
    if id.starts_with(VIEWER_WINDOW_PREFIX) {
        WindowKind::DocumentViewer
    } else if id.starts_with(STICKY_WINDOW_PREFIX) {
        WindowKind::StickyNote
    } else {
        WindowKind::Main
    }
}

fn is_valid_prefixed_id(value: &str, prefix: &str) -> bool {
    value.starts_with(prefix)
        && value.len() > prefix.len()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Validates a target window identifier (`"main"`, `"viewer_<id>"`, or `"sticky_<id>"`).
pub fn validate_managed_window_id(window_id: Option<&str>) -> Result<String, AppError> {
    match window_id.map(str::trim) {
        None | Some(MAIN_WINDOW_ID) => Ok(MAIN_WINDOW_ID.to_string()),
        Some("") => Err(AppError::validation("window id cannot be empty")),
        Some(other)
            if is_valid_prefixed_id(other, VIEWER_WINDOW_PREFIX)
                || is_valid_prefixed_id(other, STICKY_WINDOW_PREFIX) =>
        {
            Ok(other.to_string())
        }
        Some(other) => Err(AppError::Application {
            code: "UNSUPPORTED_WINDOW_ID",
            message: format!("window '{other}' is not managed in the current runtime"),
        }),
    }
}

/// Validates and normalizes a window title before passing it to the native host.
pub fn validate_window_title(title: &str) -> Result<String, AppError> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation("window title cannot be empty"));
    }

    if trimmed.chars().any(char::is_control) {
        return Err(AppError::validation(
            "window title cannot contain control characters",
        ));
    }

    if trimmed.chars().count() > MAX_WINDOW_TITLE_LEN {
        return Err(AppError::validation(format!(
            "window title cannot exceed {MAX_WINDOW_TITLE_LEN} characters"
        )));
    }

    Ok(trimmed.to_string())
}

/// Ensures restored window coordinates lie visibly on at least one active monitor,
/// resetting disconnected/off-screen placements into the primary monitor.
pub fn sanitize_window_placement(
    x: Option<i32>,
    y: Option<i32>,
    width: u32,
    height: u32,
    min_width: u32,
    min_height: u32,
    monitors: &[MonitorRect],
) -> (Option<i32>, Option<i32>, u32, u32) {
    let clamped_w = width.max(min_width);
    let clamped_h = height.max(min_height);

    let (Some(px), Some(py)) = (x, y) else {
        return (None, None, clamped_w, clamped_h);
    };

    if monitors.is_empty() {
        return (Some(px), Some(py), clamped_w, clamped_h);
    }

    let visible_margin_x = 80_i64;
    let visible_margin_y = 48_i64;
    let win_right = i64::from(px) + i64::from(clamped_w);
    let win_bottom = i64::from(py) + i64::from(clamped_h);

    let on_any_monitor = monitors.iter().any(|m| {
        let m_left = i64::from(m.x);
        let m_top = i64::from(m.y);
        let m_right = m_left + i64::from(m.width);
        let m_bottom = m_top + i64::from(m.height);

        let overlap_x = win_right.min(m_right) - i64::from(px).max(m_left);
        let overlap_y = win_bottom.min(m_bottom) - i64::from(py).max(m_top);
        overlap_x >= visible_margin_x && overlap_y >= visible_margin_y
    });

    if on_any_monitor {
        (Some(px), Some(py), clamped_w, clamped_h)
    } else {
        let primary = monitors[0];
        let safe_w = clamped_w.min(primary.width.max(min_width));
        let safe_h = clamped_h.min(primary.height.max(min_height));
        (Some(primary.x + 40), Some(primary.y + 40), safe_w, safe_h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_main_viewer_and_sticky_window_ids() {
        assert_eq!(
            validate_managed_window_id(None).as_deref(),
            Ok(MAIN_WINDOW_ID)
        );
        assert_eq!(
            validate_managed_window_id(Some("viewer_doc123")).as_deref(),
            Ok("viewer_doc123")
        );
        assert_eq!(
            validate_managed_window_id(Some("sticky_note_1")).as_deref(),
            Ok("sticky_note_1")
        );
    }

    #[test]
    fn rejects_unknown_or_empty_window_ids() {
        let empty = validate_managed_window_id(Some("   ")).expect_err("blank id should fail");
        assert_eq!(empty.code(), "INVALID_INPUT");

        let other =
            validate_managed_window_id(Some("bad:1")).expect_err("non-managed id should fail");
        assert_eq!(other.code(), "UNSUPPORTED_WINDOW_ID");
    }

    #[test]
    fn validates_and_trims_window_title() {
        assert_eq!(
            validate_window_title("  Graphite — Home  ").as_deref(),
            Ok("Graphite — Home")
        );
    }

    #[test]
    fn rejects_invalid_window_titles() {
        assert_eq!(
            validate_window_title("   ")
                .expect_err("blank title should fail")
                .code(),
            "INVALID_INPUT"
        );
        assert_eq!(
            validate_window_title("Graphite\nHome")
                .expect_err("control chars should fail")
                .code(),
            "INVALID_INPUT"
        );
        let too_long = "a".repeat(MAX_WINDOW_TITLE_LEN + 1);
        assert_eq!(
            validate_window_title(&too_long)
                .expect_err("long title should fail")
                .code(),
            "INVALID_INPUT"
        );
    }

    #[test]
    fn recovers_offscreen_window_from_disconnected_monitor() {
        let monitors = [MonitorRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        }];

        // Valid on-screen placement stays unchanged
        let kept = sanitize_window_placement(Some(200), Some(150), 320, 280, 240, 200, &monitors);
        assert_eq!(kept, (Some(200), Some(150), 320, 280));

        // Disconnected second monitor (-2500, 100) snaps safely onto primary monitor
        let recovered =
            sanitize_window_placement(Some(-2500), Some(100), 320, 280, 240, 200, &monitors);
        assert_eq!(recovered, (Some(40), Some(40), 320, 280));
    }
}
