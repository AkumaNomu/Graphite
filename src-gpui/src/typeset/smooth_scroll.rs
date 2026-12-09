use std::cell::RefCell;
use std::panic::Location;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Corners, DispatchPhase, Edges, Element, ElementId,
    GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId, IntoElement, LayoutId, ListState,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta,
    ScrollEvent, ScrollHandle, Window, point, px, quad, size,
};

use crate::app::theme::GraphiteTheme;

const MOUSE_WHEEL_LINE_PX: f32 = 52.0;
const MAX_PENDING_SCROLL_PX: f32 = 3200.0;
// Lenis-style exponential damping (~0.132 lerp per 60Hz frame): weighted, silky glide.
const SMOOTH_SCROLL_DECAY_RATE: f32 = 8.5;
const SMOOTH_SCROLL_SETTLE_PX: f32 = 0.15;

const AUTOSCROLL_DEADZONE_PX: f32 = 10.0;
const AUTOSCROLL_DRAG_THRESHOLD_PX: f32 = 12.0;
const MIN_THUMB_HEIGHT_PX: f32 = 28.0;
const SCROLLBAR_TRACK_INSET_PX: f32 = 4.0;
const SCROLLBAR_THUMB_WIDTH_PX: f32 = 6.0;
const SCROLLBAR_THUMB_HOVER_WIDTH_PX: f32 = 8.0;

#[derive(Clone)]
pub enum SmoothScrollTarget {
    List(ListState),
    Div(ScrollHandle),
}

impl SmoothScrollTarget {
    pub fn scroll_by(&self, delta_y: f32) {
        if delta_y == 0.0 {
            return;
        }
        match self {
            SmoothScrollTarget::List(list_state) => {
                list_state.scroll_by(px(delta_y));
            }
            SmoothScrollTarget::Div(handle) => {
                let offset = handle.offset();
                let max_y = handle.max_offset().y;
                let next_y = (offset.y - px(delta_y)).clamp(-max_y, px(0.0));
                handle.set_offset(point(offset.x, next_y));
            }
        }
    }

    pub fn scroll_metrics(&self) -> (f32, f32, f32) {
        match self {
            SmoothScrollTarget::List(list_state) => {
                let viewport_h = f32::from(list_state.viewport_bounds().size.height);
                let max_offset_y = f32::from(list_state.max_offset_for_scrollbar().y).max(0.0);
                let scroll_y = (-f32::from(list_state.scroll_px_offset_for_scrollbar().y))
                    .clamp(0.0, max_offset_y);
                (viewport_h, max_offset_y, scroll_y)
            }
            SmoothScrollTarget::Div(handle) => {
                let viewport_h = f32::from(handle.bounds().size.height);
                let max_offset_y = f32::from(handle.max_offset().y).max(0.0);
                let scroll_y = (-f32::from(handle.offset().y)).clamp(0.0, max_offset_y);
                (viewport_h, max_offset_y, scroll_y)
            }
        }
    }

    pub fn set_scroll_y(&self, scroll_y: f32) {
        let (_, max_offset_y, _) = self.scroll_metrics();
        let clamped = scroll_y.clamp(0.0, max_offset_y);
        match self {
            SmoothScrollTarget::List(list_state) => {
                list_state.set_offset_from_scrollbar(point(px(0.0), px(-clamped)));
            }
            SmoothScrollTarget::Div(handle) => {
                let x = handle.offset().x;
                handle.set_offset(point(x, px(-clamped)));
            }
        }
    }

    pub fn scrollbar_drag_started(&self) {
        if let SmoothScrollTarget::List(list_state) = self {
            list_state.scrollbar_drag_started();
        }
    }

    pub fn scrollbar_drag_ended(&self) {
        if let SmoothScrollTarget::List(list_state) = self {
            list_state.scrollbar_drag_ended();
        }
    }
}

#[derive(Default)]
struct AutoScrollState {
    active: bool,
    dragged: bool,
    anchor: Point<Pixels>,
    cursor: Point<Pixels>,
}

#[derive(Default)]
struct SmoothScrollInner {
    remaining_y: f32,
    animating: bool,
    last_frame: Option<Instant>,
    target: Option<SmoothScrollTarget>,
    autoscroll: AutoScrollState,
    scrollbar_drag: Option<ScrollbarDragState>,
}

#[derive(Clone, Copy)]
struct ScrollbarDragState {
    start_pointer_y: f32,
    start_scroll_y: f32,
}

#[derive(Clone, Default)]
pub struct SmoothScrollController(Rc<RefCell<SmoothScrollInner>>);

/// Compute `(step, remaining)` for one animation frame using frame-rate-independent Lenis-style exponential damping.
pub fn compute_smooth_scroll_step(remaining_y: f32, dt_secs: f32) -> (f32, f32) {
    if remaining_y.abs() <= SMOOTH_SCROLL_SETTLE_PX {
        return (remaining_y, 0.0);
    }
    let dt = dt_secs.clamp(0.001, 0.05);
    let factor = 1.0 - (-SMOOTH_SCROLL_DECAY_RATE * dt).exp();
    let step = remaining_y * factor;
    let next_remaining = remaining_y - step;
    if next_remaining.abs() <= SMOOTH_SCROLL_SETTLE_PX {
        (remaining_y, 0.0)
    } else {
        (step, next_remaining)
    }
}

/// Compute middle-click auto-scroll velocity in pixels/sec from pointer offset relative to anchor.
pub fn compute_autoscroll_velocity(delta_y: f32) -> f32 {
    if delta_y.abs() <= AUTOSCROLL_DEADZONE_PX {
        return 0.0;
    }
    let active = delta_y.abs() - AUTOSCROLL_DEADZONE_PX;
    let speed = (active * 4.5).min(2400.0) + (active * active * 0.035).min(3600.0);
    speed * delta_y.signum()
}

/// Compute `(thumb_top, thumb_height)` inside a track of height `track_h`, or `None` when content fits.
pub fn compute_scrollbar_thumb(
    viewport_h: f32,
    max_offset_y: f32,
    scroll_y: f32,
    track_h: f32,
) -> Option<(f32, f32)> {
    if viewport_h <= 0.0 || max_offset_y <= 0.5 || track_h <= 0.0 {
        return None;
    }
    let total_h = viewport_h + max_offset_y;
    let thumb_h =
        ((viewport_h / total_h) * track_h).clamp(MIN_THUMB_HEIGHT_PX.min(track_h), track_h);
    let scrollable_track = (track_h - thumb_h).max(0.0);
    let progress = (scroll_y / max_offset_y).clamp(0.0, 1.0);
    Some((progress * scrollable_track, thumb_h))
}

impl SmoothScrollController {
    pub fn enqueue_lines(&self, lines_y: f32, target: SmoothScrollTarget, window: &mut Window) {
        if lines_y == 0.0 {
            return;
        }
        self.enqueue_pixels(-lines_y * MOUSE_WHEEL_LINE_PX, target, window);
    }

    pub fn enqueue_pixels(&self, delta_y: f32, target: SmoothScrollTarget, window: &mut Window) {
        if delta_y == 0.0 {
            return;
        }
        let should_start = {
            let mut inner = self.0.borrow_mut();
            if inner.remaining_y != 0.0 && inner.remaining_y.signum() != delta_y.signum() {
                inner.remaining_y = 0.0;
            }
            inner.remaining_y =
                (inner.remaining_y + delta_y).clamp(-MAX_PENDING_SCROLL_PX, MAX_PENDING_SCROLL_PX);
            inner.target = Some(target);
            if !inner.animating {
                inner.animating = true;
                inner.last_frame = Some(Instant::now());
                true
            } else {
                false
            }
        };
        if should_start {
            self.schedule_frame(window);
        }
    }

    pub fn start_autoscroll(
        &self,
        anchor: Point<Pixels>,
        target: SmoothScrollTarget,
        window: &mut Window,
    ) {
        let should_start = {
            let mut inner = self.0.borrow_mut();
            inner.remaining_y = 0.0;
            inner.target = Some(target);
            inner.autoscroll = AutoScrollState {
                active: true,
                dragged: false,
                anchor,
                cursor: anchor,
            };
            if !inner.animating {
                inner.animating = true;
                inner.last_frame = Some(Instant::now());
                true
            } else {
                false
            }
        };
        window.refresh();
        if should_start {
            self.schedule_frame(window);
        }
    }

    pub fn update_autoscroll_cursor(&self, cursor: Point<Pixels>) {
        let mut inner = self.0.borrow_mut();
        if !inner.autoscroll.active {
            return;
        }
        inner.autoscroll.cursor = cursor;
        if (f32::from(cursor.y) - f32::from(inner.autoscroll.anchor.y)).abs()
            > AUTOSCROLL_DRAG_THRESHOLD_PX
        {
            inner.autoscroll.dragged = true;
        }
    }

    pub fn stop_autoscroll(&self, window: Option<&mut Window>) {
        let mut inner = self.0.borrow_mut();
        if inner.autoscroll.active {
            inner.autoscroll.active = false;
            inner.autoscroll.dragged = false;
            if inner.remaining_y == 0.0 {
                inner.animating = false;
                inner.last_frame = None;
            }
            if let Some(w) = window {
                w.refresh();
            }
        }
    }

    pub fn is_autoscroll_active(&self) -> bool {
        self.0.borrow().autoscroll.active
    }

    pub fn is_autoscroll_dragged(&self) -> bool {
        let inner = self.0.borrow();
        inner.autoscroll.active && inner.autoscroll.dragged
    }

    pub fn autoscroll_anchor(&self) -> Option<Point<Pixels>> {
        let inner = self.0.borrow();
        inner.autoscroll.active.then_some(inner.autoscroll.anchor)
    }

    pub fn cancel(&self) {
        let mut inner = self.0.borrow_mut();
        inner.remaining_y = 0.0;
        inner.autoscroll.active = false;
        inner.autoscroll.dragged = false;
        inner.animating = false;
        inner.last_frame = None;
        if let Some(target) = inner.target.take()
            && inner.scrollbar_drag.take().is_some()
        {
            target.scrollbar_drag_ended();
        }
    }

    fn schedule_frame(&self, window: &mut Window) {
        let controller = self.clone();
        window.on_next_frame(move |window, _cx| {
            controller.step_frame(window);
        });
    }

    fn step_frame(&self, window: &mut Window) {
        let (step, target, continue_anim) = {
            let mut inner = self.0.borrow_mut();
            let has_autoscroll = inner.autoscroll.active;
            if !inner.animating || (!has_autoscroll && inner.remaining_y == 0.0) {
                inner.animating = false;
                inner.last_frame = None;
                return;
            }
            let now = Instant::now();
            let dt = inner
                .last_frame
                .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
                .unwrap_or(1.0 / 60.0)
                .clamp(0.001, 0.05);
            inner.last_frame = Some(now);

            let step = if has_autoscroll {
                let delta_y =
                    f32::from(inner.autoscroll.cursor.y) - f32::from(inner.autoscroll.anchor.y);
                compute_autoscroll_velocity(delta_y) * dt
            } else {
                let (step, next_remaining) = compute_smooth_scroll_step(inner.remaining_y, dt);
                inner.remaining_y = next_remaining;
                step
            };

            let continue_anim = has_autoscroll || inner.remaining_y != 0.0;
            if !continue_anim {
                inner.animating = false;
                inner.last_frame = None;
            }
            (step, inner.target.clone(), continue_anim)
        };

        if let Some(target) = target
            && step != 0.0
        {
            let (_, max_offset_y, scroll_y) = target.scroll_metrics();
            let at_top = scroll_y <= 0.01 && step < 0.0;
            let at_bottom = max_offset_y > 0.0 && scroll_y >= max_offset_y - 0.01 && step > 0.0;
            if at_top || at_bottom {
                let mut inner = self.0.borrow_mut();
                if !inner.autoscroll.active {
                    inner.remaining_y = 0.0;
                    inner.animating = false;
                    inner.last_frame = None;
                }
            } else {
                target.scroll_by(step);
                window.refresh();
            }
        }

        if continue_anim {
            self.schedule_frame(window);
        }
    }
}

pub fn smooth_scroll_container(
    id: impl Into<ElementId>,
    controller: SmoothScrollController,
    target: SmoothScrollTarget,
    child: impl IntoElement,
) -> SmoothScrollContainer {
    SmoothScrollContainer {
        id: id.into(),
        controller,
        target,
        child: child.into_any_element(),
    }
}

pub struct SmoothScrollContainer {
    id: ElementId,
    controller: SmoothScrollController,
    target: SmoothScrollTarget,
    child: AnyElement,
}

impl Element for SmoothScrollContainer {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.child.prepaint(window, cx);
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        hitbox: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let controller_wheel = self.controller.clone();
        let target_wheel = self.target.clone();
        let hitbox_wheel = hitbox.clone();
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if phase != DispatchPhase::Capture || !hitbox_wheel.should_handle_scroll(window) {
                return;
            }
            if controller_wheel.is_autoscroll_active() {
                controller_wheel.stop_autoscroll(Some(window));
            }
            match event.delta {
                ScrollDelta::Lines(lines) if lines.y != 0.0 && !event.modifiers.control => {
                    cx.stop_propagation();
                    controller_wheel.enqueue_lines(lines.y, target_wheel.clone(), window);
                }
                ScrollDelta::Pixels(_) => {
                    controller_wheel.cancel();
                }
                _ => {}
            }
        });

        let controller_down = self.controller.clone();
        let target_down = self.target.clone();
        let hitbox_down = hitbox.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Capture {
                return;
            }
            if controller_down.is_autoscroll_active() {
                cx.stop_propagation();
                controller_down.stop_autoscroll(Some(window));
                return;
            }
            if event.button == MouseButton::Middle && hitbox_down.is_hovered(window) {
                cx.stop_propagation();
                controller_down.start_autoscroll(event.position, target_down.clone(), window);
            }
        });

        let controller_move = self.controller.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _window, _cx| {
            if phase == DispatchPhase::Capture && controller_move.is_autoscroll_active() {
                controller_move.update_autoscroll_cursor(event.position);
            }
        });

        let controller_up = self.controller.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, _cx| {
            if phase == DispatchPhase::Capture
                && event.button == MouseButton::Middle
                && controller_up.is_autoscroll_dragged()
            {
                controller_up.stop_autoscroll(Some(window));
            }
        });

        self.child.paint(window, cx);

        if let Some(anchor) = self.controller.autoscroll_anchor() {
            let outer_size = px(28.0);
            let outer_bounds = Bounds {
                origin: point(anchor.x - outer_size * 0.5, anchor.y - outer_size * 0.5),
                size: size(outer_size, outer_size),
            };
            let theme = GraphiteTheme::default();
            window.paint_quad(quad(
                outer_bounds,
                Corners::all(px(14.0)),
                theme.bg_elevated,
                Edges::all(px(1.5)),
                theme.border_strong,
                BorderStyle::Solid,
            ));
            let dot_size = px(6.0);
            let dot_bounds = Bounds {
                origin: point(anchor.x - dot_size * 0.5, anchor.y - dot_size * 0.5),
                size: size(dot_size, dot_size),
            };
            window.paint_quad(quad(
                dot_bounds,
                Corners::all(px(3.0)),
                theme.text_primary,
                Edges::all(px(0.0)),
                theme.text_primary,
                BorderStyle::Solid,
            ));
        }
    }
}

pub fn vertical_scrollbar(
    id: impl Into<ElementId>,
    target: SmoothScrollTarget,
    controller: SmoothScrollController,
    theme: GraphiteTheme,
) -> VerticalScrollbar {
    VerticalScrollbar {
        id: id.into(),
        target,
        controller,
        theme,
    }
}

pub struct VerticalScrollbar {
    id: ElementId,
    target: SmoothScrollTarget,
    controller: SmoothScrollController,
    theme: GraphiteTheme,
}

impl Element for VerticalScrollbar {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = gpui::Style::default();
        style.size.width = px(14.0).into();
        style.size.height = gpui::relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        hitbox: &mut Self::PrepaintState,
        window: &mut Window,
        _cx: &mut App,
    ) {
        let track_top = f32::from(bounds.origin.y) + SCROLLBAR_TRACK_INSET_PX;
        let track_h = (f32::from(bounds.size.height) - SCROLLBAR_TRACK_INSET_PX * 2.0).max(0.0);
        let (viewport_h, max_offset_y, scroll_y) = self.target.scroll_metrics();
        let Some((thumb_top_rel, thumb_h)) =
            compute_scrollbar_thumb(viewport_h, max_offset_y, scroll_y, track_h)
        else {
            return;
        };

        let is_hovered = hitbox.is_hovered(window);
        let is_dragging = self.controller.0.borrow().scrollbar_drag.is_some();
        let thumb_w = if is_hovered || is_dragging {
            SCROLLBAR_THUMB_HOVER_WIDTH_PX
        } else {
            SCROLLBAR_THUMB_WIDTH_PX
        };
        let thumb_x = f32::from(bounds.origin.x) + f32::from(bounds.size.width) - thumb_w - 3.0;
        let thumb_bounds = Bounds {
            origin: point(px(thumb_x), px(track_top + thumb_top_rel)),
            size: size(px(thumb_w), px(thumb_h)),
        };
        let thumb_color = if is_dragging {
            self.theme.text_secondary
        } else if is_hovered {
            self.theme.text_muted
        } else {
            self.theme.border_strong
        };
        window.paint_quad(quad(
            thumb_bounds,
            Corners::all(px(thumb_w * 0.5)),
            thumb_color,
            Edges::all(px(0.0)),
            thumb_color,
            BorderStyle::Solid,
        ));

        let controller_down = self.controller.clone();
        let target_down = self.target.clone();
        let hitbox_down = hitbox.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble
                || event.button != MouseButton::Left
                || !hitbox_down.is_hovered(window)
            {
                return;
            }
            cx.stop_propagation();
            let pointer_y = f32::from(event.position.y);
            let thumb_abs_top = track_top + thumb_top_rel;
            let thumb_abs_bottom = thumb_abs_top + thumb_h;

            if pointer_y >= thumb_abs_top && pointer_y <= thumb_abs_bottom {
                controller_down.cancel();
                target_down.scrollbar_drag_started();
                let mut inner = controller_down.0.borrow_mut();
                inner.target = Some(target_down.clone());
                inner.scrollbar_drag = Some(ScrollbarDragState {
                    start_pointer_y: pointer_y,
                    start_scroll_y: scroll_y,
                });
                window.refresh();
            } else {
                let scrollable_track = (track_h - thumb_h).max(0.0);
                let target_thumb_top =
                    (pointer_y - track_top - thumb_h * 0.5).clamp(0.0, scrollable_track);
                let target_scroll_y = if scrollable_track > 0.0 {
                    (target_thumb_top / scrollable_track) * max_offset_y
                } else {
                    0.0
                };
                controller_down.enqueue_pixels(
                    target_scroll_y - scroll_y,
                    target_down.clone(),
                    window,
                );
            }
        });

        let controller_move = self.controller.clone();
        let target_move = self.target.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, _cx| {
            if phase != DispatchPhase::Capture {
                return;
            }
            let drag = controller_move.0.borrow().scrollbar_drag;
            let Some(drag) = drag else {
                return;
            };
            let scrollable_track = (track_h - thumb_h).max(0.0);
            if scrollable_track > 0.0 {
                let delta_track = f32::from(event.position.y) - drag.start_pointer_y;
                let delta_scroll = (delta_track / scrollable_track) * max_offset_y;
                target_move.set_scroll_y(drag.start_scroll_y + delta_scroll);
                window.refresh();
            }
        });

        let controller_up = self.controller.clone();
        let target_up = self.target.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, _cx| {
            if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
                return;
            }
            let was_dragging = controller_up.0.borrow_mut().scrollbar_drag.take().is_some();
            if was_dragging {
                target_up.scrollbar_drag_ended();
                window.refresh();
            }
        });
    }
}
