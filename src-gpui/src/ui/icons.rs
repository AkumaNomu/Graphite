use gpui::{AnyElement, Hsla, IntoElement, Pixels, Styled, svg};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Rail,
    Settings,
    Search,
    Minimize,
    Maximize,
    Restore,
    Close,
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    Trash,
    Edit,
    Copy,
    Folder,
    File,
    Alert,
    Info,
    Check,
    Pin,
    Layers,
    Maximize2,
    Crosshair,
    Frame,
    Arrange,
    Component,
    Undo,
    Redo,
    Select,
    Pan,
    ZoomIn,
    ZoomOut,
    Entry,
    Plus,
    Play,
    Pause,
    SkipBack,
    SkipForward,
    GripVertical,
    GripHorizontal,
    AlignLeft,
    AlignCenter,
    AlignRight,
}

pub(crate) fn lucide_svg(kind: IconKind) -> &'static str {
    match kind {
        IconKind::Layers => include_str!("../../assets/lucide/layers.svg"),
        IconKind::Rail => include_str!("../../assets/lucide/panel-left.svg"),
        IconKind::Settings => include_str!("../../assets/lucide/settings.svg"),
        IconKind::Search => include_str!("../../assets/lucide/search.svg"),
        IconKind::Minimize => include_str!("../../assets/lucide/minus.svg"),
        IconKind::Maximize => include_str!("../../assets/lucide/square.svg"),
        IconKind::Restore => include_str!("../../assets/lucide/panels-top-left.svg"),
        IconKind::Close => include_str!("../../assets/lucide/x.svg"),
        IconKind::ChevronLeft => include_str!("../../assets/lucide/chevron-left.svg"),
        IconKind::ChevronRight => include_str!("../../assets/lucide/chevron-right.svg"),
        IconKind::ChevronDown => include_str!("../../assets/lucide/chevron-down.svg"),
        IconKind::Trash => include_str!("../../assets/lucide/trash.svg"),
        IconKind::Edit => include_str!("../../assets/lucide/pencil.svg"),
        IconKind::Copy => include_str!("../../assets/lucide/copy.svg"),
        IconKind::Folder => include_str!("../../assets/lucide/folder.svg"),
        IconKind::File => include_str!("../../assets/lucide/file-text.svg"),
        IconKind::Alert => include_str!("../../assets/lucide/siren.svg"),
        IconKind::Info => include_str!("../../assets/lucide/info.svg"),
        IconKind::Check => include_str!("../../assets/lucide/check.svg"),
        IconKind::Pin => include_str!("../../assets/lucide/pin.svg"),
        IconKind::Maximize2 => include_str!("../../assets/lucide/maximize-2.svg"),
        IconKind::Crosshair => include_str!("../../assets/lucide/crosshair.svg"),
        IconKind::Frame => include_str!("../../assets/lucide/square-dashed.svg"),
        IconKind::Arrange => include_str!("../../assets/lucide/layout-grid.svg"),
        IconKind::Component => include_str!("../../assets/lucide/component.svg"),
        IconKind::Undo => include_str!("../../assets/lucide/undo-2.svg"),
        IconKind::Redo => include_str!("../../assets/lucide/redo-2.svg"),
        IconKind::Select => include_str!("../../assets/lucide/mouse-pointer-2.svg"),
        IconKind::Pan => include_str!("../../assets/lucide/hand.svg"),
        IconKind::ZoomIn => include_str!("../../assets/lucide/zoom-in.svg"),
        IconKind::ZoomOut => include_str!("../../assets/lucide/zoom-out.svg"),
        IconKind::Entry => include_str!("../../assets/lucide/house.svg"),
        IconKind::Plus => include_str!("../../assets/lucide/plus.svg"),
        IconKind::Play => include_str!("../../assets/lucide/play.svg"),
        IconKind::Pause => include_str!("../../assets/lucide/pause.svg"),
        IconKind::SkipBack => include_str!("../../assets/lucide/skip-back.svg"),
        IconKind::SkipForward => include_str!("../../assets/lucide/skip-forward.svg"),
        IconKind::GripVertical => include_str!("../../assets/lucide/grip-vertical.svg"),
        IconKind::GripHorizontal => include_str!("../../assets/lucide/grip-horizontal.svg"),
        IconKind::AlignLeft => include_str!("../../assets/lucide/align-left.svg"),
        IconKind::AlignCenter => include_str!("../../assets/lucide/align-center.svg"),
        IconKind::AlignRight => include_str!("../../assets/lucide/align-right.svg"),
    }
}

/// Renders an icon from the bundled Lucide SVG set.
pub fn render_icon(kind: IconKind, size: Pixels, color: Hsla) -> AnyElement {
    svg()
        .data(lucide_svg(kind).as_bytes())
        .w(size)
        .h(size)
        .text_color(color)
        .into_any_element()
}
