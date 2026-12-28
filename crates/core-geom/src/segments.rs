//! Pure 2D segment topology utilities for architectural tools:
//! projection, exact intersection/splitting, collinear auto-merging, portal wall snapping,
//! and polygon perimeter edge extraction.

use crate::booleans::Polygon2D;
use glam::Vec2;

/// Result of projecting a 2D point onto a finite line segment `a..b`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentProjection {
    /// Closest point on the segment.
    pub point: Vec2,
    /// Clamped parametric coordinate along `a..b` in `0.0..=1.0`.
    pub t: f32,
    /// Euclidean distance from the input point to `point`.
    pub distance: f32,
}

/// Projects `pt` onto line segment `a..b`.
#[must_use]
pub fn project_point_on_segment(pt: Vec2, a: Vec2, b: Vec2) -> SegmentProjection {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq <= 1e-8 {
        return SegmentProjection {
            point: a,
            t: 0.0,
            distance: pt.distance(a),
        };
    }
    let t = ((pt - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let point = a + ab * t;
    SegmentProjection {
        point,
        t,
        distance: pt.distance(point),
    }
}

/// Parametric intersection between two non-parallel segments `a1..a2` and `b1..b2`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentIntersection {
    /// World-space intersection point.
    pub point: Vec2,
    /// Parameter along `a1..a2` in `0.0..=1.0`.
    pub t_a: f32,
    /// Parameter along `b1..b2` in `0.0..=1.0`.
    pub t_b: f32,
}

/// Computes the exact intersection between two finite segments `a1..a2` and `b1..b2`
/// using double-precision determinants. Returns `None` if parallel or disjoint.
#[must_use]
pub fn segment_intersection(
    a1: Vec2,
    a2: Vec2,
    b1: Vec2,
    b2: Vec2,
    eps: f32,
) -> Option<SegmentIntersection> {
    let rx = f64::from(a2.x - a1.x);
    let ry = f64::from(a2.y - a1.y);
    let sx = f64::from(b2.x - b1.x);
    let sy = f64::from(b2.y - b1.y);

    let denom = rx * sy - ry * sx;
    if denom.abs() <= 1e-9 {
        return None;
    }

    let qpx = f64::from(b1.x - a1.x);
    let qpy = f64::from(b1.y - a1.y);

    let t = (qpx * sy - qpy * sx) / denom;
    let u = (qpx * ry - qpy * rx) / denom;
    let e = f64::from(eps.max(1e-6));

    if (-e..=1.0 + e).contains(&t) && (-e..=1.0 + e).contains(&u) {
        let tc = t.clamp(0.0, 1.0) as f32;
        let uc = u.clamp(0.0, 1.0) as f32;
        let point = a1 + (a2 - a1) * tc;
        Some(SegmentIntersection {
            point,
            t_a: tc,
            t_b: uc,
        })
    } else {
        None
    }
}

/// Attempts to merge two collinear segments that touch or overlap within `dist_tol`.
///
/// Returns `Some((start, end))` covering the full span of both segments if they are collinear
/// (within `dist_tol` perpendicular distance and cosine alignment `>= angle_cos_tol`) and their
/// 1D projections touch or overlap.
#[must_use]
pub fn try_merge_collinear_segments(
    a1: Vec2,
    a2: Vec2,
    b1: Vec2,
    b2: Vec2,
    dist_tol: f32,
    angle_cos_tol: f32,
) -> Option<(Vec2, Vec2)> {
    let da = a2 - a1;
    let db = b2 - b1;
    let len_a = da.length();
    let len_b = db.length();
    if len_a <= 1e-4 || len_b <= 1e-4 {
        return None;
    }

    let dir_a = da / len_a;
    let dir_b = db / len_b;
    if dir_a.dot(dir_b).abs() < angle_cos_tol {
        return None;
    }

    // Check perpendicular distance of b1 and b2 to infinite line through a1..a2
    let perp = Vec2::new(-dir_a.y, dir_a.x);
    let d1 = (b1 - a1).dot(perp).abs();
    let d2 = (b2 - a1).dot(perp).abs();
    if d1 > dist_tol || d2 > dist_tol {
        return None;
    }

    // Project all 4 endpoints onto axis dir_a relative to a1
    let ta0 = 0.0f32;
    let ta1 = len_a;
    let tb0 = (b1 - a1).dot(dir_a);
    let tb1 = (b2 - a1).dot(dir_a);

    let (min_a, max_a) = (ta0.min(ta1), ta0.max(ta1));
    let (min_b, max_b) = (tb0.min(tb1), tb0.max(tb1));

    // Check 1D overlap or touching within dist_tol
    if max_a + dist_tol < min_b || max_b + dist_tol < min_a {
        return None;
    }

    let merged_min = min_a.min(min_b);
    let merged_max = max_a.max(max_b);
    let start = a1 + dir_a * merged_min;
    let end = a1 + dir_a * merged_max;
    Some((start, end))
}

/// Iteratively merges all collinear touching or overlapping segments in `segments`.
#[must_use]
pub fn merge_collinear_segment_list(segments: &[(Vec2, Vec2)], dist_tol: f32) -> Vec<(Vec2, Vec2)> {
    let mut work: Vec<(Vec2, Vec2)> = segments
        .iter()
        .copied()
        .filter(|&(a, b)| a.distance(b) > dist_tol.max(1e-3))
        .collect();

    let mut changed = true;
    while changed {
        changed = false;
        'outer: for i in 0..work.len() {
            for j in (i + 1)..work.len() {
                if let Some(merged) = try_merge_collinear_segments(
                    work[i].0, work[i].1, work[j].0, work[j].1, dist_tol, 0.9995,
                ) {
                    work[i] = merged;
                    work.remove(j);
                    changed = true;
                    break 'outer;
                }
            }
        }
    }
    work
}

/// Splits segment `a..b` at interior parametric values `params` (in `0.0..1.0`),
/// discarding pieces shorter than `min_len`.
#[must_use]
pub fn split_segment_at_params(
    a: Vec2,
    b: Vec2,
    params: &[f32],
    min_len: f32,
) -> Vec<(Vec2, Vec2)> {
    let total_len = a.distance(b);
    if total_len < min_len {
        return Vec::new();
    }

    let mut ts: Vec<f32> = Vec::with_capacity(params.len() + 2);
    ts.push(0.0);
    for &t in params {
        if t.is_finite() && t > 0.0 && t < 1.0 {
            ts.push(t);
        }
    }
    ts.push(1.0);
    ts.sort_by(f32::total_cmp);

    let mut out = Vec::new();
    let mut prev_t = ts[0];
    for &t in &ts[1..] {
        if (t - prev_t) * total_len >= min_len {
            let p0 = a + (b - a) * prev_t;
            let p1 = a + (b - a) * t;
            out.push((p0, p1));
            prev_t = t;
        }
    }
    out
}

/// Result of angularly snapping a portal onto a host wall segment.
#[derive(Debug, Clone, PartialEq)]
pub struct PortalSnapResult {
    /// Index of the snapped wall in the input slice.
    pub wall_index: usize,
    /// Snapped portal start hinge point (collinear with host wall).
    pub portal_a: Vec2,
    /// Snapped portal end latch point (collinear with host wall).
    pub portal_b: Vec2,
    /// Orientation angle of the portal in radians.
    pub angle_rad: f32,
    /// Remaining wall sub-segments after carving the portal opening out of the host wall.
    pub wall_remainders: Vec<(Vec2, Vec2)>,
}

/// Finds the nearest wall within `snap_radius` of `cursor` and computes an exact collinear
/// portal span of `desired_width` along that wall, plus the carved wall remainders.
#[must_use]
pub fn snap_portal_to_walls(
    cursor: Vec2,
    desired_width: f32,
    snap_radius: f32,
    walls: &[(Vec2, Vec2)],
) -> Option<PortalSnapResult> {
    let mut best: Option<(usize, SegmentProjection)> = None;
    for (idx, &(a, b)) in walls.iter().enumerate() {
        let wall_len = a.distance(b);
        if wall_len < 12.0 {
            continue;
        }
        let proj = project_point_on_segment(cursor, a, b);
        if proj.distance <= snap_radius
            && best.is_none_or(|(_, prev)| proj.distance < prev.distance)
        {
            best = Some((idx, proj));
        }
    }

    let (wall_index, proj) = best?;
    let (wa, wb) = walls[wall_index];
    let delta = wb - wa;
    let wall_len = delta.length();
    let dir = delta / wall_len;
    let angle_rad = dir.y.atan2(dir.x);

    let effective_width = desired_width.clamp(12.0, wall_len);
    let half = effective_width * 0.5;
    let center_dist = (proj.t * wall_len).clamp(half, (wall_len - half).max(half));
    let start_dist = (center_dist - half).max(0.0);
    let end_dist = (center_dist + half).min(wall_len);

    let portal_a = wa + dir * start_dist;
    let portal_b = wa + dir * end_dist;

    let mut wall_remainders = Vec::with_capacity(2);
    if start_dist >= 4.0 {
        wall_remainders.push((wa, portal_a));
    }
    if (wall_len - end_dist) >= 4.0 {
        wall_remainders.push((portal_b, wb));
    }

    Some(PortalSnapResult {
        wall_index,
        portal_a,
        portal_b,
        angle_rad,
        wall_remainders,
    })
}

/// Extracts all clean perimeter wall segments (exterior ring + interior holes) from a [`Polygon2D`],
/// merging adjacent collinear edges automatically.
#[must_use]
pub fn polygon_perimeter_edges(poly: &Polygon2D, min_len: f32) -> Vec<(Vec2, Vec2)> {
    let mut raw = Vec::new();
    push_ring_edges(&poly.exterior, min_len, &mut raw);
    for hole in &poly.holes {
        push_ring_edges(hole, min_len, &mut raw);
    }
    merge_collinear_segment_list(&raw, 1.5)
}

fn push_ring_edges(ring: &[Vec2], min_len: f32, out: &mut Vec<(Vec2, Vec2)>) {
    if ring.len() < 3 {
        return;
    }
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        if a.distance(b) >= min_len {
            out.push((a, b));
        }
    }
}

/// Returns `true` if segment `a..b` is already completely covered by an existing collinear segment.
#[must_use]
pub fn segment_covered_by_existing(a: Vec2, b: Vec2, existing: &[(Vec2, Vec2)], tol: f32) -> bool {
    let da = b - a;
    let len_a = da.length();
    if len_a <= 1e-4 {
        return true;
    }
    let dir_a = da / len_a;
    let perp = Vec2::new(-dir_a.y, dir_a.x);

    for &(ea, eb) in existing {
        let de = eb - ea;
        let len_e = de.length();
        if len_e + tol < len_a {
            continue;
        }
        let dir_e = de / len_e;
        if dir_a.dot(dir_e).abs() < 0.999 {
            continue;
        }
        if (ea - a).dot(perp).abs() > tol || (eb - a).dot(perp).abs() > tol {
            continue;
        }
        let t0 = (ea - a).dot(dir_a);
        let t1 = (eb - a).dot(dir_a);
        let (min_e, max_e) = (t0.min(t1), t0.max(t1));
        if min_e <= tol && max_e >= len_a - tol {
            return true;
        }
    }
    false
}

/// Snaps `pt` to the nearest grid or sub-grid intersection.
#[must_use]
pub fn snap_to_grid_point(pt: Vec2, cell_size: f32, subdivisions: u32) -> Vec2 {
    let step = (cell_size / subdivisions.max(1) as f32).max(1.0);
    Vec2::new((pt.x / step).round() * step, (pt.y / step).round() * step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collinear_merge_and_intersection_split_work_precisely() {
        let merged = try_merge_collinear_segments(
            Vec2::new(0.0, 100.0),
            Vec2::new(100.0, 100.0),
            Vec2::new(100.0, 100.0),
            Vec2::new(250.0, 100.0),
            2.0,
            0.999,
        )
        .expect("collinear touching walls merge");
        assert!((merged.0 - Vec2::new(0.0, 100.0)).length() < 1e-3);
        assert!((merged.1 - Vec2::new(250.0, 100.0)).length() < 1e-3);

        let hit = segment_intersection(
            Vec2::new(0.0, 50.0),
            Vec2::new(100.0, 50.0),
            Vec2::new(50.0, 0.0),
            Vec2::new(50.0, 100.0),
            1e-4,
        )
        .expect("crossing walls intersect");
        assert!((hit.point - Vec2::new(50.0, 50.0)).length() < 1e-3);
        assert!((hit.t_a - 0.5).abs() < 1e-3);
        assert!((hit.t_b - 0.5).abs() < 1e-3);

        let pieces = split_segment_at_params(
            Vec2::new(0.0, 50.0),
            Vec2::new(100.0, 50.0),
            &[hit.t_a],
            4.0,
        );
        assert_eq!(pieces.len(), 2);
        assert!((pieces[0].1 - Vec2::new(50.0, 50.0)).length() < 1e-3);
        assert!((pieces[1].0 - Vec2::new(50.0, 50.0)).length() < 1e-3);
    }

    #[test]
    fn portal_snap_aligns_angularly_and_carves_wall_remainders() {
        // Diagonal 45-degree wall
        let walls = vec![(Vec2::new(0.0, 0.0), Vec2::new(200.0, 200.0))];
        let snap = snap_portal_to_walls(Vec2::new(102.0, 98.0), 60.0, 20.0, &walls)
            .expect("snaps to diagonal wall");

        assert_eq!(snap.wall_index, 0);
        assert!((snap.angle_rad - std::f32::consts::FRAC_PI_4).abs() < 1e-3);
        assert!((snap.portal_a.distance(snap.portal_b) - 60.0).abs() < 1e-2);
        assert_eq!(snap.wall_remainders.len(), 2);
        // Remainders + portal length == original wall length
        let rem_len: f32 = snap
            .wall_remainders
            .iter()
            .map(|(a, b)| a.distance(*b))
            .sum();
        assert!((rem_len + 60.0 - walls[0].0.distance(walls[0].1)).abs() < 0.1);
    }
}
