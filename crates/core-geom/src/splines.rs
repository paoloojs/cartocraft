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

/// A vertex produced by [`tessellate_polar_path`] carrying world position and polar ribbon UV.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PolarStrokeVertex {
    /// World-space 2D position.
    pub pos: Vec2,
    /// Polar texture coordinates: `u` = cumulative arc length normalized by width, `v` ∈ `[0, 1]` across width.
    pub uv: Vec2,
}

/// Applies Chaikin smoothing and polar arc-length ribbon stroking with optional end tapering
/// and clamped miter joins (`PathTool`).
#[must_use]
pub fn tessellate_polar_path(
    control_points: &[Vec2],
    width: f32,
    smooth_iterations: usize,
    closed: bool,
    taper: f32,
) -> (Vec<PolarStrokeVertex>, Vec<u32>) {
    if control_points.len() < 2 {
        return (Vec::new(), Vec::new());
    }
    let smoothed = chaikin_smooth(control_points, smooth_iterations.min(4), closed);
    if smoothed.len() < 2 {
        return (Vec::new(), Vec::new());
    }
    let n = smoothed.len();
    let w = width.max(1.0);
    let taper_clamped = taper.clamp(0.0, 0.45);

    // Precompute cumulative arc lengths
    let mut arc_len = Vec::with_capacity(n + usize::from(closed));
    arc_len.push(0.0f32);
    for i in 1..n {
        let prev = arc_len[i - 1];
        arc_len.push(prev + smoothed[i - 1].distance(smoothed[i]));
    }
    if closed {
        let prev = *arc_len.last().unwrap_or(&0.0);
        arc_len.push(prev + smoothed[n - 1].distance(smoothed[0]));
    }
    let total_len = arc_len.last().copied().unwrap_or(1.0).max(1.0);

    let ring_count = if closed { n + 1 } else { n };
    let mut verts = Vec::with_capacity(ring_count * 2);
    let mut indices = Vec::with_capacity((ring_count - 1) * 6);

    for (step, &dist) in arc_len.iter().enumerate().take(ring_count) {
        let idx = step % n;
        let prev_pt = if idx == 0 {
            if closed { smoothed[n - 1] } else { smoothed[0] }
        } else {
            smoothed[idx - 1]
        };
        let curr_pt = smoothed[idx];
        let next_pt = if idx + 1 == n {
            if closed { smoothed[0] } else { smoothed[n - 1] }
        } else {
            smoothed[idx + 1]
        };

        let t0 = (curr_pt - prev_pt).normalize_or_zero();
        let t1 = (next_pt - curr_pt).normalize_or_zero();
        let tangent = if t0.length_squared() < 1e-6 {
            t1
        } else if t1.length_squared() < 1e-6 {
            t0
        } else {
            let sum = t0 + t1;
            if sum.length_squared() < 1e-6 {
                t1
            } else {
                sum.normalize()
            }
        };

        // Clamped miter compensation so sharp corners stay crisp without exploding
        let n0 = Vec2::new(-t0.y, t0.x);
        let normal = Vec2::new(-tangent.y, tangent.x);
        let miter_scale = if t0.length_squared() > 1e-6 && t1.length_squared() > 1e-6 {
            (1.0 / normal.dot(n0).abs().max(0.45)).min(2.0)
        } else {
            1.0
        };

        let s = dist / total_len;
        let width_scale = if !closed && taper_clamped > 1e-3 {
            let start_fade = (s / taper_clamped).clamp(0.0, 1.0);
            let end_fade = ((1.0 - s) / taper_clamped).clamp(0.0, 1.0);
            0.2 + 0.8 * start_fade.min(end_fade)
        } else {
            1.0
        };
        let half_w = 0.5 * w * width_scale * miter_scale;
        let u = dist / w;

        verts.push(PolarStrokeVertex {
            pos: curr_pt + normal * half_w,
            uv: Vec2::new(u, 0.0),
        });
        verts.push(PolarStrokeVertex {
            pos: curr_pt - normal * half_w,
            uv: Vec2::new(u, 1.0),
        });
    }

    for i in 0..(ring_count - 1) {
        let base = (i * 2) as u32;
        indices.extend_from_slice(&[base, base + 1, base + 2, base + 1, base + 3, base + 2]);
    }

    (verts, indices)
}

/// World-space center and tangent orientation of a single glyph along a curved text baseline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurvedGlyphPlacement {
    /// Glyph center position in world pixels.
    pub pos: Vec2,
    /// Glyph rotation angle in radians tangent to the baseline.
    pub angle_rad: f32,
}

/// Computes per-glyph world positions and tangent angles along a straight or circularly curved
/// baseline (`curvature ∈ [-1.0, 1.0]`, `0.0` = straight).
#[must_use]
pub fn curved_text_glyph_transforms(
    glyph_count: usize,
    center: Vec2,
    font_size: f32,
    curvature: f32,
    rotation_rad: f32,
) -> Vec<CurvedGlyphPlacement> {
    if glyph_count == 0 {
        return Vec::new();
    }
    let advance = (font_size * 0.62).max(4.0);
    let total_width = (glyph_count.saturating_sub(1) as f32) * advance;
    let curv = curvature.clamp(-1.0, 1.0);
    let (sin_r, cos_r) = rotation_rad.sin_cos();
    let rot_local = |local: Vec2| -> Vec2 {
        center
            + Vec2::new(
                local.x * cos_r - local.y * sin_r,
                local.x * sin_r + local.y * cos_r,
            )
    };

    let mut out = Vec::with_capacity(glyph_count);
    if curv.abs() < 0.01 || glyph_count == 1 {
        for i in 0..glyph_count {
            let x = -total_width * 0.5 + i as f32 * advance;
            out.push(CurvedGlyphPlacement {
                pos: rot_local(Vec2::new(x, 0.0)),
                angle_rad: rotation_rad,
            });
        }
        return out;
    }

    // Arc radius inversely proportional to |curvature| so max curvature spans ~160°
    let max_arc_angle = curv.abs() * (std::f32::consts::PI * 0.9);
    let radius = (total_width / max_arc_angle).max(font_size * 1.2);
    let sign = curv.signum();

    for i in 0..glyph_count {
        let s = -total_width * 0.5 + i as f32 * advance;
        let theta = (s / radius) * sign;
        // Center of arc sits at (0, +sign * radius); vertex at s=0 stays at (0, 0)
        let lx = radius * theta.sin() * sign;
        let ly = sign * radius * (1.0 - theta.cos());
        out.push(CurvedGlyphPlacement {
            pos: rot_local(Vec2::new(lx, ly)),
            angle_rad: rotation_rad + theta,
        });
    }
    out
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

    #[test]
    fn polar_path_and_curved_text_produce_valid_geometry() {
        let pts = vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(80.0, 40.0),
            Vec2::new(160.0, 0.0),
        ];
        let (verts, indices) = tessellate_polar_path(&pts, 20.0, 2, false, 0.25);
        assert!(verts.len() >= 10);
        assert_eq!(indices.len() % 3, 0);
        // Cumulative polar U must increase monotonically along the path
        assert!(verts[verts.len() - 1].uv.x > verts[0].uv.x);

        let glyphs = curved_text_glyph_transforms(8, Vec2::new(200.0, 200.0), 24.0, 0.6, 0.0);
        assert_eq!(glyphs.len(), 8);
        // Curved baseline produces distinct tangent angles at left vs. right ends
        assert!((glyphs[0].angle_rad - glyphs[7].angle_rad).abs() > 0.2);
    }
}
