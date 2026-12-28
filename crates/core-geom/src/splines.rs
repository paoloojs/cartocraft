//! Smooth cartographic curves (Chordal Catmull-Rom, Chaikin corner-cutting)
//! and GPU-ready ribbon tessellation for rivers, roads, walls, and borders.

use glam::Vec2;

/// Evaluates a chordal (`alpha = 1.0`) Catmull-Rom spline through `control_points`
/// using the Barry-Goldman pyramidal formulation, producing smooth non-overshooting curves.
#[must_use]
pub fn chordal_catmull_rom(control_points: &[Vec2], samples_per_segment: usize) -> Vec<Vec2> {
    if control_points.len() < 2 {
        return control_points.to_vec();
    }
    let steps = samples_per_segment.max(1);
    let n = control_points.len();
    let mut out = Vec::with_capacity((n - 1) * steps + 1);

    for i in 0..(n - 1) {
        let p0 = if i == 0 {
            control_points[0] * 2.0 - control_points[1]
        } else {
            control_points[i - 1]
        };
        let p1 = control_points[i];
        let p2 = control_points[i + 1];
        let p3 = if i + 2 >= n {
            control_points[n - 1] * 2.0 - control_points[n - 2]
        } else {
            control_points[i + 2]
        };

        let t0 = 0.0f32;
        let t1 = t0 + p0.distance(p1).max(1.0e-4);
        let t2 = t1 + p1.distance(p2).max(1.0e-4);
        let t3 = t2 + p2.distance(p3).max(1.0e-4);

        let limit = if i + 2 == n { steps + 1 } else { steps };
        for s in 0..limit {
            let u = s as f32 / steps as f32;
            let t = t1 + (t2 - t1) * u;
            let a1 = lerp_knot(p0, p1, t0, t1, t);
            let a2 = lerp_knot(p1, p2, t1, t2, t);
            let a3 = lerp_knot(p2, p3, t2, t3, t);
            let b1 = lerp_knot(a1, a2, t0, t2, t);
            let b2 = lerp_knot(a2, a3, t1, t3, t);
            let c = lerp_knot(b1, b2, t1, t2, t);
            out.push(c);
        }
    }
    out
}

fn lerp_knot(a: Vec2, b: Vec2, ta: f32, tb: f32, t: f32) -> Vec2 {
    let denom = tb - ta;
    if denom.abs() < 1.0e-6 {
        a
    } else {
        a * ((tb - t) / denom) + b * ((t - ta) / denom)
    }
}

/// Applies `iterations` rounds of Chaikin corner-cutting smoothing to an open or closed polyline.
#[must_use]
pub fn chaikin_smooth(points: &[Vec2], iterations: usize, closed: bool) -> Vec<Vec2> {
    if points.len() < 3 || iterations == 0 {
        return points.to_vec();
    }
    let mut current = points.to_vec();
    for _ in 0..iterations {
        let mut next = Vec::with_capacity(current.len() * 2);
        if closed {
            for i in 0..current.len() {
                let a = current[i];
                let b = current[(i + 1) % current.len()];
                next.push(a * 0.75 + b * 0.25);
                next.push(a * 0.25 + b * 0.75);
            }
        } else {
            next.push(current[0]);
            for i in 0..(current.len() - 1) {
                let a = current[i];
                let b = current[i + 1];
                next.push(a * 0.75 + b * 0.25);
                next.push(a * 0.25 + b * 0.75);
            }
            if let Some(&last) = current.last() {
                next.push(last);
            }
        }
        current = next;
    }
    current
}

/// Tessellates a polyline with per-vertex half-widths into triangle-list `(positions, indices)`.
#[must_use]
pub fn tessellate_polyline_ribbon(points: &[Vec2], widths: &[f32]) -> (Vec<Vec2>, Vec<u32>) {
    if points.len() < 2 {
        return (Vec::new(), Vec::new());
    }
    let mut verts = Vec::with_capacity(points.len() * 2);
    let mut indices = Vec::with_capacity((points.len() - 1) * 6);

    for i in 0..points.len() {
        let tangent = if i == 0 {
            (points[1] - points[0]).normalize_or_zero()
        } else if i + 1 == points.len() {
            (points[i] - points[i - 1]).normalize_or_zero()
        } else {
            let t0 = (points[i] - points[i - 1]).normalize_or_zero();
            let t1 = (points[i + 1] - points[i]).normalize_or_zero();
            (t0 + t1).normalize_or_zero()
        };
        let normal = Vec2::new(-tangent.y, tangent.x);
        let half_w = widths.get(i).copied().unwrap_or(2.0).max(0.5) * 0.5;
        verts.push(points[i] + normal * half_w);
        verts.push(points[i] - normal * half_w);
    }

    for i in 0..(points.len() - 1) {
        let base = (i * 2) as u32;
        indices.extend_from_slice(&[base, base + 1, base + 2, base + 1, base + 3, base + 2]);
    }
    (verts, indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catmull_rom_interpolates_endpoints() {
        let pts = vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(50.0, 40.0),
            Vec2::new(120.0, 10.0),
        ];
        let curve = chordal_catmull_rom(&pts, 8);
        assert_eq!(curve.len(), 17);
        assert!(curve[0].distance(pts[0]) < 1.0e-3);
        assert!(curve[16].distance(pts[2]) < 1.0e-3);
    }

    #[test]
    fn chaikin_preserves_open_endpoints_and_expands_vertices() {
        let pts = vec![Vec2::ZERO, Vec2::new(10.0, 20.0), Vec2::new(20.0, 0.0)];
        let smoothed = chaikin_smooth(&pts, 2, false);
        assert!(smoothed.len() > pts.len());
        assert_eq!(smoothed[0], pts[0]);
        assert_eq!(smoothed[smoothed.len() - 1], pts[2]);
    }
}
