//! Clean-room Bridson O(N) Poisson-disc blue-noise sampling for natural `ScatterTool` placement.

use core_math::Aabb2;
use glam::Vec2;

/// Deterministic 64-bit SplitMix PRNG (zero external RNG dependencies, cross-platform identical).
#[derive(Debug, Clone, Copy)]
pub struct DeterministicRng {
    state: u64,
}

impl DeterministicRng {
    /// Creates a new deterministic PRNG from `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self {
            state: seed ^ 0x9E37_79B9_7F4A_7C15,
        }
    }

    /// Generates the next uniform `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Generates a uniform `f32` in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    /// Generates a uniform `f32` in `[min, max]`.
    pub fn range_f32(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.next_f32()
    }
}

/// Samples blue-noise points inside `bounds` separated by at least `min_distance`,
/// avoiding `existing` occupied points and satisfying `predicate`.
///
/// Implements Bridson's fast O(N) grid-accelerated Poisson-disc algorithm.
#[must_use]
pub fn poisson_disc_sample(
    bounds: Aabb2,
    min_distance: f32,
    max_points: usize,
    seed: u64,
    existing: &[Vec2],
    predicate: impl Fn(Vec2) -> bool,
) -> Vec<Vec2> {
    let min_dist = min_distance.max(4.0);
    let size = bounds.size();
    if size.x < 1.0 || size.y < 1.0 || max_points == 0 {
        return Vec::new();
    }

    let cell_size = min_dist / std::f32::consts::SQRT_2;
    let grid_w = ((size.x / cell_size).ceil() as usize).clamp(1, 512);
    let grid_h = ((size.y / cell_size).ceil() as usize).clamp(1, 512);
    let mut grid: Vec<Option<Vec2>> = vec![None; grid_w * grid_h];

    let to_cell = |p: Vec2| -> (usize, usize) {
        let gx = (((p.x - bounds.min.x) / cell_size).floor() as isize).clamp(0, grid_w as isize - 1)
            as usize;
        let gy = (((p.y - bounds.min.y) / cell_size).floor() as isize).clamp(0, grid_h as isize - 1)
            as usize;
        (gx, gy)
    };

    // Pre-populate grid with any existing points inside bounds
    for &p in existing {
        if bounds.contains(p) {
            let (gx, gy) = to_cell(p);
            grid[gy * grid_w + gx] = Some(p);
        }
    }

    let min_dist_sq = min_dist * min_dist;
    let is_valid = |p: Vec2, grid: &[Option<Vec2>]| -> bool {
        if !bounds.contains(p) || !predicate(p) {
            return false;
        }
        // Check against any existing points outside/overlapping cells directly if few
        let (gx, gy) = to_cell(p);
        let x0 = gx.saturating_sub(2);
        let y0 = gy.saturating_sub(2);
        let x1 = (gx + 2).min(grid_w - 1);
        let y1 = (gy + 2).min(grid_h - 1);
        for yy in y0..=y1 {
            for xx in x0..=x1 {
                if let Some(other) = grid[yy * grid_w + xx]
                    && other.distance_squared(p) < min_dist_sq
                {
                    return false;
                }
            }
        }
        for &ep in existing {
            if ep.distance_squared(p) < min_dist_sq {
                return false;
            }
        }
        true
    };

    let mut rng = DeterministicRng::new(seed);
    let mut active: Vec<Vec2> = Vec::new();
    let mut accepted: Vec<Vec2> = Vec::new();

    // Seed initial valid point (up to 64 attempts)
    for _ in 0..64 {
        let cand = Vec2::new(
            rng.range_f32(bounds.min.x, bounds.max.x),
            rng.range_f32(bounds.min.y, bounds.max.y),
        );
        if is_valid(cand, &grid) {
            let (gx, gy) = to_cell(cand);
            grid[gy * grid_w + gx] = Some(cand);
            active.push(cand);
            accepted.push(cand);
            break;
        }
    }

    const K_ATTEMPTS: usize = 24;
    while !active.is_empty() && accepted.len() < max_points {
        let idx = (rng.next_u64() as usize) % active.len();
        let origin = active[idx];
        let mut placed = false;

        for _ in 0..K_ATTEMPTS {
            let angle = rng.next_f32() * std::f32::consts::TAU;
            let r = min_dist * (1.0 + rng.next_f32());
            let cand = origin + Vec2::new(angle.cos(), angle.sin()) * r;
            if is_valid(cand, &grid) {
                let (gx, gy) = to_cell(cand);
                grid[gy * grid_w + gx] = Some(cand);
                active.push(cand);
                accepted.push(cand);
                placed = true;
                if accepted.len() >= max_points {
                    break;
                }
            }
        }

        if !placed {
            active.swap_remove(idx);
        }
    }

    accepted
}

/// Convenience wrapper sampling Poisson-disc points inside a circular brush `(center, radius)`.
#[must_use]
pub fn poisson_disc_in_circle(
    center: Vec2,
    radius: f32,
    min_distance: f32,
    max_points: usize,
    seed: u64,
    existing: &[Vec2],
) -> Vec<Vec2> {
    let r = radius.max(4.0);
    let r_sq = r * r;
    let bounds = Aabb2::from_center_half_size(center, Vec2::splat(r));
    poisson_disc_sample(bounds, min_distance, max_points, seed, existing, |p| {
        p.distance_squared(center) <= r_sq
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poisson_disc_enforces_minimum_spacing_and_respects_existing() {
        let existing = vec![Vec2::new(100.0, 100.0)];
        let pts = poisson_disc_in_circle(Vec2::new(100.0, 100.0), 120.0, 28.0, 64, 42, &existing);
        assert!(pts.len() >= 10);
        for (i, &a) in pts.iter().enumerate() {
            assert!(a.distance(Vec2::new(100.0, 100.0)) <= 120.0 + 1e-3);
            assert!(a.distance(existing[0]) >= 28.0 - 1e-3);
            for &b in &pts[i + 1..] {
                assert!(a.distance(b) >= 28.0 - 1e-3);
            }
        }
    }
}
