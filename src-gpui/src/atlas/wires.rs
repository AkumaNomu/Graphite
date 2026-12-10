#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicWireGeometry {
    pub start_x: f32,
    pub start_y: f32,
    pub ctrl1_x: f32,
    pub ctrl1_y: f32,
    pub ctrl2_x: f32,
    pub ctrl2_y: f32,
    pub end_x: f32,
    pub end_y: f32,
}

/// Computes a smooth horizontal-tangent cubic Bezier route between two board-space ports.
pub fn route_cubic_wire(start_x: f32, start_y: f32, end_x: f32, end_y: f32) -> CubicWireGeometry {
    let dx = (end_x - start_x).abs();
    let dir = if end_x >= start_x { 1.0 } else { -1.0 };
    let handle = if end_x >= start_x {
        (dx * 0.42).clamp(40.0, 180.0)
    } else {
        (dx * 0.25).clamp(18.0, 64.0)
    };
    CubicWireGeometry {
        start_x,
        start_y,
        ctrl1_x: start_x + handle * dir,
        ctrl1_y: start_y,
        ctrl2_x: end_x - handle * dir,
        ctrl2_y: end_y,
        end_x,
        end_y,
    }
}
use crate::atlas::viewport::BoardRect;

/// Picks a cubic lane that avoids card bounds while keeping the short direct
/// route when the corridor is clear.
pub fn route_cubic_wire_avoiding(
    start_x: f32,
    start_y: f32,
    end_x: f32,
    end_y: f32,
    obstacles: &[BoardRect],
) -> CubicWireGeometry {
    let direct = route_cubic_wire(start_x, start_y, end_x, end_y);
    if obstacles.is_empty() {
        return direct;
    }
    if route_collision_count(direct, obstacles) == 0 {
        return direct;
    }
    let mut lanes = vec![direct.ctrl1_y, direct.ctrl2_y];
    for obstacle in obstacles {
        lanes.push(obstacle.y - 56.0);
        lanes.push(obstacle.y + obstacle.height + 56.0);
        lanes.push(obstacle.y - 96.0);
        lanes.push(obstacle.y + obstacle.height + 96.0);
    }
    lanes.push(obstacles.iter().map(|o| o.y).fold(f32::INFINITY, f32::min) - 64.0);
    lanes.push(
        obstacles
            .iter()
            .map(|o| o.y + o.height)
            .fold(f32::NEG_INFINITY, f32::max)
            + 64.0,
    );

    let mut best = direct;
    let mut best_score = route_score(direct, obstacles);
    for lane in lanes {
        let candidate = CubicWireGeometry {
            ctrl1_y: lane,
            ctrl2_y: lane,
            ..direct
        };
        let score = route_score(candidate, obstacles);
        if score < best_score {
            best = candidate;
            best_score = score;
        }
    }
    best
}

fn route_score(route: CubicWireGeometry, obstacles: &[BoardRect]) -> f32 {
    let collisions = route_collision_count(route, obstacles);
    let mut length = 0.0f32;
    let mut prev = (route.start_x, route.start_y);
    for step in 1..=40 {
        let point = cubic_point(route, step as f32 / 40.0);
        length += (point.0 - prev.0).hypot(point.1 - prev.1);
        prev = point;
    }
    collisions as f32 * 100_000.0 + length
}

fn route_collision_count(route: CubicWireGeometry, obstacles: &[BoardRect]) -> usize {
    let mut collisions = 0usize;
    for step in 1..40 {
        let point = cubic_point(route, step as f32 / 40.0);
        if obstacles.iter().any(|obstacle| {
            BoardRect {
                x: obstacle.x - 12.0,
                y: obstacle.y - 12.0,
                width: obstacle.width + 24.0,
                height: obstacle.height + 24.0,
            }
            .contains_point(point.0, point.1)
        }) {
            collisions += 1;
        }
    }
    collisions
}

pub fn route_hits_rect(route: CubicWireGeometry, obstacle: BoardRect) -> bool {
    route_collision_count(route, &[obstacle]) != 0
}

pub fn cubic_point(route: CubicWireGeometry, t: f32) -> (f32, f32) {
    let u = 1.0 - t;
    let x = u.powi(3) * route.start_x
        + 3.0 * u.powi(2) * t * route.ctrl1_x
        + 3.0 * u * t.powi(2) * route.ctrl2_x
        + t.powi(3) * route.end_x;
    let y = u.powi(3) * route.start_y
        + 3.0 * u.powi(2) * t * route.ctrl1_y
        + 3.0 * u * t.powi(2) * route.ctrl2_y
        + t.powi(3) * route.end_y;
    (x, y)
}
