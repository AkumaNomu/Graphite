#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoardRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl BoardRect {
    pub fn intersects(&self, other: &BoardRect) -> bool {
        self.x < other.x + other.width
            && self.x + self.width > other.x
            && self.y < other.y + other.height
            && self.y + self.height > other.y
    }

    pub fn contains_point(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.width && py >= self.y && py <= self.y + self.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            pan_x: 0.0,
            pan_y: 0.0,
            zoom: 1.0,
        }
    }
}

impl Viewport {
    pub const MIN_ZOOM: f32 = 0.18;
    pub const MAX_ZOOM: f32 = 2.5;

    pub fn board_to_screen(&self, bx: f32, by: f32) -> (f32, f32) {
        (bx * self.zoom + self.pan_x, by * self.zoom + self.pan_y)
    }

    pub fn screen_to_board(&self, sx: f32, sy: f32) -> (f32, f32) {
        ((sx - self.pan_x) / self.zoom, (sy - self.pan_y) / self.zoom)
    }

    pub fn zoom_around_screen_point(&mut self, sx: f32, sy: f32, factor: f32) {
        let (bx, by) = self.screen_to_board(sx, sy);
        let next_zoom = (self.zoom * factor).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        self.zoom = next_zoom;
        self.pan_x = sx - bx * next_zoom;
        self.pan_y = sy - by * next_zoom;
    }

    pub fn visible_board_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
        overscan_px: f32,
    ) -> BoardRect {
        let (x0, y0) = self.screen_to_board(-overscan_px, -overscan_px);
        let (x1, y1) = self.screen_to_board(viewport_w + overscan_px, viewport_h + overscan_px);
        BoardRect {
            x: x0.min(x1),
            y: y0.min(y1),
            width: (x1 - x0).abs(),
            height: (y1 - y0).abs(),
        }
    }

    pub fn fit_bounds(
        &mut self,
        bounds: BoardRect,
        viewport_w: f32,
        viewport_h: f32,
        padding: f32,
    ) {
        if bounds.width <= 0.0 || bounds.height <= 0.0 || viewport_w <= 0.0 || viewport_h <= 0.0 {
            return;
        }
        let avail_w = (viewport_w - padding * 2.0).max(120.0);
        let avail_h = (viewport_h - padding * 2.0).max(120.0);
        let zoom = (avail_w / bounds.width)
            .min(avail_h / bounds.height)
            .clamp(Self::MIN_ZOOM, 1.25);
        self.zoom = zoom;
        self.pan_x = (viewport_w - bounds.width * zoom) * 0.5 - bounds.x * zoom;
        self.pan_y = (viewport_h - bounds.height * zoom) * 0.5 - bounds.y * zoom;
    }
}
