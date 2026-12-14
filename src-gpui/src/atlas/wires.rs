use crate::atlas::viewport::BoardRect;

const STUB_PX: f32 = 24.0;
const OBSTACLE_PAD: f32 = 10.0;

#[derive(Debug, Clone, PartialEq)]
pub struct OrthogonalWireGeometry {
    pub waypoints: Vec<(f32, f32)>,
}

impl OrthogonalWireGeometry {
    pub fn start(&self) -> (f32, f32) {
        self.waypoints.first().copied().unwrap_or((0.0, 0.0))
    }

    pub fn end(&self) -> (f32, f32) {
        self.waypoints.last().copied().unwrap_or((0.0, 0.0))
    }

    pub fn bounding_rect(&self, pad: f32) -> BoardRect {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for &(x, y) in &self.waypoints {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        if !min_x.is_finite() {
            return BoardRect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            };
        }
        BoardRect {
            x: min_x - pad,
            y: min_y - pad,
            width: (max_x - min_x) + pad * 2.0,
            height: (max_y - min_y) + pad * 2.0,
        }
    }

    pub fn midpoint(&self) -> (f32, f32) {
        if self.waypoints.len() < 2 {
            return self.start();
        }
        let mut total = 0.0_f32;
        for pair in self.waypoints.windows(2) {
            total += (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
        }
        let half = total * 0.5;
        let mut acc = 0.0_f32;
        for pair in self.waypoints.windows(2) {
            let seg = (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
            if acc + seg >= half && seg > 0.001 {
                let t = (half - acc) / seg;
                return (
                    pair[0].0 + (pair[1].0 - pair[0].0) * t,
                    pair[0].1 + (pair[1].1 - pair[0].1) * t,
                );
            }
            acc += seg;
        }
        self.end()
    }

    pub fn end_tangent(&self) -> (f32, f32) {
        for pair in self.waypoints.windows(2).rev() {
            let dx = pair[1].0 - pair[0].0;
            let dy = pair[1].1 - pair[0].1;
            let len = dx.hypot(dy);
            if len > 0.001 {
                return (dx / len, dy / len);
            }
        }
        (1.0, 0.0)
    }
}

/// Computes a direct horizontal-exit/entry orthogonal route between two board-space ports.
/// `start_dir` is `+1.0` for right-edge exit and `-1.0` for left-edge exit.
/// `end_dir` is `-1.0` for left-edge entry (coming from left) and `+1.0` for right-edge entry.
pub fn route_orthogonal_wire(
    start_x: f32,
    start_y: f32,
    start_dir: f32,
    end_x: f32,
    end_y: f32,
    end_dir: f32,
    corridor_offset: f32,
) -> OrthogonalWireGeometry {
    let sx_out = start_x + start_dir * STUB_PX;
    let ex_out = end_x + end_dir * STUB_PX;
    let facing_direct = (start_dir > 0.0 && end_dir < 0.0 && ex_out >= sx_out)
        || (start_dir < 0.0 && end_dir > 0.0 && ex_out <= sx_out);

    let waypoints = if facing_direct {
        if (start_y - end_y).abs() < 1.0 {
            vec![(start_x, start_y), (end_x, end_y)]
        } else {
            let lo = sx_out.min(ex_out);
            let hi = sx_out.max(ex_out);
            let mid_x = ((start_x + end_x) * 0.5 + corridor_offset).clamp(lo, hi);
            vec![
                (start_x, start_y),
                (mid_x, start_y),
                (mid_x, end_y),
                (end_x, end_y),
            ]
        }
    } else {
        let mid_y = (start_y + end_y) * 0.5 + corridor_offset;
        vec![
            (start_x, start_y),
            (sx_out, start_y),
            (sx_out, mid_y),
            (ex_out, mid_y),
            (ex_out, end_y),
            (end_x, end_y),
        ]
    };

    OrthogonalWireGeometry {
        waypoints: simplify_waypoints(waypoints),
    }
}

/// Picks an orthogonal route that avoids card bounds while preferring clean corridors.
#[allow(clippy::too_many_arguments)]
pub fn route_orthogonal_wire_avoiding(
    start_x: f32,
    start_y: f32,
    start_dir: f32,
    end_x: f32,
    end_y: f32,
    end_dir: f32,
    corridor_offset: f32,
    obstacles: &[BoardRect],
) -> OrthogonalWireGeometry {
    let direct = route_orthogonal_wire(
        start_x,
        start_y,
        start_dir,
        end_x,
        end_y,
        end_dir,
        corridor_offset,
    );
    if obstacles.is_empty() || route_collision_count(&direct, obstacles) == 0 {
        return direct;
    }

    let sx_out = start_x + start_dir * STUB_PX;
    let ex_out = end_x + end_dir * STUB_PX;
    let mut best = direct.clone();
    let mut best_score = route_score(&direct, obstacles);

    // Try shifted vertical corridors when endpoints face each other.
    let facing_direct = (start_dir > 0.0 && end_dir < 0.0 && ex_out >= sx_out)
        || (start_dir < 0.0 && end_dir > 0.0 && ex_out <= sx_out);
    if facing_direct {
        let lo = sx_out.min(ex_out);
        let hi = sx_out.max(ex_out);
        let mut x_lanes = Vec::new();
        for o in obstacles {
            for cand in [o.x - 24.0, o.x + o.width + 24.0] {
                if cand >= lo && cand <= hi {
                    x_lanes.push(cand);
                }
            }
        }
        for mid_x in x_lanes {
            let candidate = OrthogonalWireGeometry {
                waypoints: simplify_waypoints(vec![
                    (start_x, start_y),
                    (mid_x, start_y),
                    (mid_x, end_y),
                    (end_x, end_y),
                ]),
            };
            let score = route_score(&candidate, obstacles);
            if score < best_score {
                best = candidate;
                best_score = score;
            }
        }
    }

    // Try horizontal bypass corridors above/below blocking cards.
    let mut y_lanes = Vec::new();
    let mut global_top = f32::INFINITY;
    let mut global_bottom = f32::NEG_INFINITY;
    for o in obstacles {
        global_top = global_top.min(o.y);
        global_bottom = global_bottom.max(o.y + o.height);
        y_lanes.push(o.y - 28.0 + corridor_offset * 0.5);
        y_lanes.push(o.y + o.height + 28.0 + corridor_offset * 0.5);
    }
    if global_top.is_finite() {
        y_lanes.push(global_top - 48.0 + corridor_offset * 0.5);
        y_lanes.push(global_bottom + 48.0 + corridor_offset * 0.5);
    }
    for mid_y in y_lanes {
        let candidate = OrthogonalWireGeometry {
            waypoints: simplify_waypoints(vec![
                (start_x, start_y),
                (sx_out, start_y),
                (sx_out, mid_y),
                (ex_out, mid_y),
                (ex_out, end_y),
                (end_x, end_y),
            ]),
        };
        let score = route_score(&candidate, obstacles);
        if score < best_score {
            best = candidate;
            best_score = score;
        }
    }

    best
}

fn simplify_waypoints(points: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    let mut deduped: Vec<(f32, f32)> = Vec::with_capacity(points.len());
    for pt in points {
        if let Some(&last) = deduped.last()
            && (last.0 - pt.0).hypot(last.1 - pt.1) < 0.5
        {
            continue;
        }
        deduped.push(pt);
    }
    if deduped.len() <= 2 {
        return deduped;
    }
    let mut out = vec![deduped[0]];
    for i in 1..deduped.len() - 1 {
        let prev = *out.last().unwrap();
        let curr = deduped[i];
        let next = deduped[i + 1];
        let collinear_x = (prev.0 - curr.0).abs() < 0.5 && (curr.0 - next.0).abs() < 0.5;
        let collinear_y = (prev.1 - curr.1).abs() < 0.5 && (curr.1 - next.1).abs() < 0.5;
        if !collinear_x && !collinear_y {
            out.push(curr);
        }
    }
    out.push(*deduped.last().unwrap());
    out
}

fn route_score(route: &OrthogonalWireGeometry, obstacles: &[BoardRect]) -> f32 {
    let collisions = route_collision_count(route, obstacles);
    let mut length = 0.0_f32;
    for pair in route.waypoints.windows(2) {
        length += (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
    }
    let bends = route.waypoints.len().saturating_sub(2) as f32;
    collisions as f32 * 100_000.0 + length + bends * 18.0
}

fn segment_hits_rect(a: (f32, f32), b: (f32, f32), rect: BoardRect) -> bool {
    let left = rect.x - OBSTACLE_PAD;
    let right = rect.x + rect.width + OBSTACLE_PAD;
    let top = rect.y - OBSTACLE_PAD;
    let bottom = rect.y + rect.height + OBSTACLE_PAD;

    let min_x = a.0.min(b.0);
    let max_x = a.0.max(b.0);
    let min_y = a.1.min(b.1);
    let max_y = a.1.max(b.1);
    if max_x < left || min_x > right || max_y < top || min_y > bottom {
        return false;
    }
    // Orthogonal segments: bounding-box overlap equals intersection.
    if (a.0 - b.0).abs() < 0.5 || (a.1 - b.1).abs() < 0.5 {
        return true;
    }
    false
}

fn route_collision_count(route: &OrthogonalWireGeometry, obstacles: &[BoardRect]) -> usize {
    let mut collisions = 0usize;
    for pair in route.waypoints.windows(2) {
        for obstacle in obstacles {
            if segment_hits_rect(pair[0], pair[1], *obstacle) {
                collisions += 1;
            }
        }
    }
    collisions
}

pub fn route_hits_rect(route: &OrthogonalWireGeometry, obstacle: BoardRect) -> bool {
    route_collision_count(route, &[obstacle]) != 0
}

/// Converts orthogonal screen-space waypoints into a smooth rounded-corner polyline.
pub fn sample_rounded_polyline(waypoints: &[(f32, f32)], corner_radius: f32) -> Vec<(f32, f32)> {
    if waypoints.len() <= 2 || corner_radius <= 0.5 {
        return waypoints.to_vec();
    }
    let mut out = Vec::with_capacity(waypoints.len() * 4);
    out.push(waypoints[0]);
    for i in 1..waypoints.len() - 1 {
        let prev = waypoints[i - 1];
        let curr = waypoints[i];
        let next = waypoints[i + 1];
        let d1x = curr.0 - prev.0;
        let d1y = curr.1 - prev.1;
        let len1 = d1x.hypot(d1y);
        let d2x = next.0 - curr.0;
        let d2y = next.1 - curr.1;
        let len2 = d2x.hypot(d2y);
        if len1 < 1.0 || len2 < 1.0 {
            out.push(curr);
            continue;
        }
        let r = corner_radius.min(len1 * 0.45).min(len2 * 0.45);
        let p_in = (curr.0 - (d1x / len1) * r, curr.1 - (d1y / len1) * r);
        let p_out = (curr.0 + (d2x / len2) * r, curr.1 + (d2y / len2) * r);
        out.push(p_in);
        const STEPS: usize = 5;
        for step in 1..=STEPS {
            let t = step as f32 / STEPS as f32;
            let u = 1.0 - t;
            let x = u * u * p_in.0 + 2.0 * u * t * curr.0 + t * t * p_out.0;
            let y = u * u * p_in.1 + 2.0 * u * t * curr.1 + t * t * p_out.1;
            out.push((x, y));
        }
    }
    out.push(*waypoints.last().unwrap());
    out
}
