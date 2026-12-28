//! Clean-room ear-clipping triangulation with hole-bridging for arbitrary concave 2D polygons.

use crate::booleans::{Polygon2D, ring_signed_area};
use glam::Vec2;

const EPS: f32 = 1e-4;

/// Triangulates an arbitrary simple or concave [`Polygon2D`] with zero or more interior holes
/// into a list of counter-clockwise 2D triangles.
///
/// Uses textbook mutually-visible hole bridging followed by ear-clipping. Never panics on
/// degenerate or self-touching inputs (returns an empty vector if fewer than 3 unique vertices remain).
#[must_use]
pub fn triangulate_polygon(poly: &Polygon2D) -> Vec<[Vec2; 3]> {
    let mut outer = clean_ring(&poly.exterior);
    if outer.len() < 3 {
        return Vec::new();
    }
    // Normalize exterior winding to CCW (positive signed area in standard math coordinates;
    // in screen Y-down, signed area sign flips uniformly, so we enforce positive signed area consistently).
    if ring_signed_area(&outer) < 0.0 {
        outer.reverse();
    }

    // Collect and normalize holes to CW (negative signed area)
    let mut holes: Vec<Vec<Vec2>> = poly
        .holes
        .iter()
        .filter_map(|h| {
            let mut cleaned = clean_ring(h);
            if cleaned.len() < 3 {
                return None;
            }
            if ring_signed_area(&cleaned) > 0.0 {
                cleaned.reverse();
            }
            Some(cleaned)
        })
        .collect();

    // Sort holes by descending maximum X coordinate so each hole bridges cleanly without crossing later holes
    holes.sort_by(|a, b| {
        let max_a = a.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
        let max_b = b.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
        max_b.total_cmp(&max_a)
    });

    let mut combined = outer;
    for hole in holes {
        combined = splice_hole(combined, &hole);
    }

    ear_clip(&combined)
}

fn clean_ring(ring: &[Vec2]) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = Vec::with_capacity(ring.len());
    for &p in ring {
        if out
            .last()
            .is_none_or(|&prev| prev.distance_squared(p) > EPS * EPS)
        {
            out.push(p);
        }
    }
    while out.len() >= 2
        && out
            .first()
            .zip(out.last())
            .is_some_and(|(&f, &l)| f.distance_squared(l) <= EPS * EPS)
    {
        out.pop();
    }
    out
}

/// Bridges a CW `hole` into a CCW `outer` ring via a mutually visible bridge edge.
fn splice_hole(outer: Vec<Vec2>, hole: &[Vec2]) -> Vec<Vec2> {
    if outer.len() < 3 || hole.len() < 3 {
        return outer;
    }

    // 1. Pick rightmost vertex M in the hole
    let Some((hole_idx, &m)) = hole
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.x.total_cmp(&b.x).then_with(|| a.y.total_cmp(&b.y)))
    else {
        return outer;
    };

    // 2. Cast horizontal ray (+X) from M to find closest intersection with an outer edge
    let n = outer.len();
    let mut best_x = f32::INFINITY;
    let mut best_edge_start: Option<usize> = None;

    for i in 0..n {
        let a = outer[i];
        let b = outer[(i + 1) % n];
        // Edge must span M.y (strictly on one side) and have an intersection at x >= M.x
        let spans = (a.y <= m.y && b.y > m.y) || (b.y <= m.y && a.y > m.y);
        if !spans {
            continue;
        }
        let denom = b.y - a.y;
        if denom.abs() < 1e-7 {
            continue;
        }
        let t = (m.y - a.y) / denom;
        let ix = a.x + t * (b.x - a.x);
        if ix >= m.x - EPS && ix < best_x {
            best_x = ix;
            best_edge_start = Some(i);
        }
    }

    // 3. Determine mutually visible outer vertex P
    let outer_idx = if let Some(edge_i) = best_edge_start {
        let a = outer[edge_i];
        let b = outer[(edge_i + 1) % n];
        let i_pt = Vec2::new(best_x, m.y);
        // Choose the endpoint of the hit edge with larger X (or closer to M)
        let candidate_idx = if a.x >= b.x { edge_i } else { (edge_i + 1) % n };
        let p = outer[candidate_idx];

        // Check if any reflex vertex of outer lies strictly inside triangle (M, I, P)
        let mut chosen = candidate_idx;
        let mut best_angle = f32::INFINITY;
        let mut best_dist = f32::INFINITY;

        for (idx, &v) in outer.iter().enumerate() {
            if idx == candidate_idx {
                continue;
            }
            if v.distance_squared(m) <= EPS * EPS || v.distance_squared(p) <= EPS * EPS {
                continue;
            }
            if point_in_triangle_any_winding(v, m, i_pt, p) {
                let d = v - m;
                let angle = d.y.atan2(d.x).abs();
                let dist = d.length_squared();
                if angle < best_angle - 1e-5
                    || ((angle - best_angle).abs() <= 1e-5 && dist < best_dist)
                {
                    best_angle = angle;
                    best_dist = dist;
                    chosen = idx;
                }
            }
        }
        chosen
    } else {
        // Fallback: nearest outer vertex to M
        outer
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.distance_squared(m).total_cmp(&b.distance_squared(m)))
            .map_or(0, |(idx, _)| idx)
    };

    // 4. Splice: outer[0..=outer_idx] -> hole[hole_idx..end..=hole_idx] -> outer[outer_idx..end]
    let mut merged = Vec::with_capacity(outer.len() + hole.len() + 2);
    merged.extend_from_slice(&outer[..=outer_idx]);
    for k in 0..=hole.len() {
        merged.push(hole[(hole_idx + k) % hole.len()]);
    }
    merged.extend_from_slice(&outer[outer_idx..]);
    merged
}

fn ear_clip(ring: &[Vec2]) -> Vec<[Vec2; 3]> {
    let n = ring.len();
    if n < 3 {
        return Vec::new();
    }
    if n == 3 {
        return if cross2(ring[1] - ring[0], ring[2] - ring[0]).abs() > EPS {
            vec![[ring[0], ring[1], ring[2]]]
        } else {
            Vec::new()
        };
    }

    let mut indices: Vec<usize> = (0..n).collect();
    let mut triangles = Vec::with_capacity(n.saturating_sub(2));
    let mut guard = n * n + n;

    while indices.len() > 3 && guard > 0 {
        guard -= 1;
        let len = indices.len();
        let mut ear_found = false;

        for i in 0..len {
            let prev = ring[indices[(i + len - 1) % len]];
            let curr = ring[indices[i]];
            let next = ring[indices[(i + 1) % len]];

            let area2 = cross2(curr - prev, next - prev);
            if area2 <= 1e-5 {
                // Reflex or collinear vertex — not an ear
                continue;
            }

            // Ensure no other remaining vertex lies inside or on the ear triangle
            let mut contains_other = false;
            for j in 0..len {
                if j == i || j == (i + len - 1) % len || j == (i + 1) % len {
                    continue;
                }
                let p = ring[indices[j]];
                if p.distance_squared(prev) <= EPS * EPS
                    || p.distance_squared(curr) <= EPS * EPS
                    || p.distance_squared(next) <= EPS * EPS
                {
                    continue;
                }
                if point_in_ccw_triangle(p, prev, curr, next) {
                    contains_other = true;
                    break;
                }
            }

            if !contains_other {
                triangles.push([prev, curr, next]);
                indices.remove(i);
                ear_found = true;
                break;
            }
        }

        if !ear_found {
            // Remove any degenerate collinear vertex so near-degenerate bridged polygons finish cleanly
            let mut dropped_collinear = false;
            for i in 0..len {
                let prev = ring[indices[(i + len - 1) % len]];
                let curr = ring[indices[i]];
                let next = ring[indices[(i + 1) % len]];
                if cross2(curr - prev, next - prev).abs() <= 1e-4 {
                    indices.remove(i);
                    dropped_collinear = true;
                    break;
                }
            }
            if !dropped_collinear {
                // Fallback: clip the most convex vertex remaining to guarantee termination
                let best_i = (0..len)
                    .max_by(|&a, &b| {
                        let ca = cross2(
                            ring[indices[a]] - ring[indices[(a + len - 1) % len]],
                            ring[indices[(a + 1) % len]] - ring[indices[(a + len - 1) % len]],
                        );
                        let cb = cross2(
                            ring[indices[b]] - ring[indices[(b + len - 1) % len]],
                            ring[indices[(b + 1) % len]] - ring[indices[(b + len - 1) % len]],
                        );
                        ca.total_cmp(&cb)
                    })
                    .unwrap_or(0);
                let prev = ring[indices[(best_i + len - 1) % len]];
                let curr = ring[indices[best_i]];
                let next = ring[indices[(best_i + 1) % len]];
                if cross2(curr - prev, next - prev).abs() > EPS {
                    triangles.push([prev, curr, next]);
                }
                indices.remove(best_i);
            }
        }
    }

    if indices.len() == 3 {
        let a = ring[indices[0]];
        let b = ring[indices[1]];
        let c = ring[indices[2]];
        if cross2(b - a, c - a).abs() > EPS {
            triangles.push([a, b, c]);
        }
    }

    triangles
}

#[inline]
fn cross2(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}

#[inline]
fn point_in_ccw_triangle(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let c1 = cross2(b - a, p - a);
    let c2 = cross2(c - b, p - b);
    let c3 = cross2(a - c, p - c);
    c1 >= -1e-5 && c2 >= -1e-5 && c3 >= -1e-5
}

#[inline]
fn point_in_triangle_any_winding(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let c1 = cross2(b - a, p - a);
    let c2 = cross2(c - b, p - b);
    let c3 = cross2(a - c, p - c);
    let has_neg = c1 < -1e-5 || c2 < -1e-5 || c3 < -1e-5;
    let has_pos = c1 > 1e-5 || c2 > 1e-5 || c3 > 1e-5;
    !(has_neg && has_pos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::booleans::{BooleanOp, boolean_op};

    fn triangles_area(tris: &[[Vec2; 3]]) -> f64 {
        tris.iter()
            .map(|[a, b, c]| {
                0.5 * (f64::from(b.x - a.x) * f64::from(c.y - a.y)
                    - f64::from(b.y - a.y) * f64::from(c.x - a.x))
                .abs()
            })
            .sum()
    }

    #[test]
    fn triangulates_concave_l_shape_with_exact_area() {
        let l_poly = Polygon2D::from_exterior(vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(200.0, 0.0),
            Vec2::new(200.0, 80.0),
            Vec2::new(80.0, 80.0),
            Vec2::new(80.0, 200.0),
            Vec2::new(0.0, 200.0),
        ]);
        let tris = triangulate_polygon(&l_poly);
        assert_eq!(tris.len(), 4);
        assert!((triangles_area(&tris) - l_poly.area()).abs() < 1.0);
    }

    #[test]
    fn triangulates_polygon_with_multiple_holes_accurately() {
        let outer = Polygon2D::rect(Vec2::new(0.0, 0.0), Vec2::new(400.0, 300.0));
        let hole1 = Polygon2D::rect(Vec2::new(40.0, 40.0), Vec2::new(140.0, 140.0));
        let hole2 = Polygon2D::rect(Vec2::new(220.0, 120.0), Vec2::new(340.0, 240.0));
        let carved = boolean_op(&[outer], &[hole1, hole2], BooleanOp::Difference);
        assert_eq!(carved.len(), 1);
        let poly = &carved[0];
        assert_eq!(poly.holes.len(), 2);

        let tris = triangulate_polygon(poly);
        assert!(!tris.is_empty());
        let expected_area = 400.0 * 300.0 - 100.0 * 100.0 - 120.0 * 120.0;
        assert!((triangles_area(&tris) - expected_area).abs() < 2.0);
    }
}
