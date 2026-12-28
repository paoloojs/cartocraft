//! Exact linear-time 2D Euclidean Distance Transform (Felzenszwalb-Huttenlocher),
//! Signed Distance Fields (SDF) for coastline/mask effects, and Marching Squares contour extraction.

use glam::Vec2;

const INF: f32 = 1.0e20;

/// 2D floating-point signed distance field (`negative` inside, `positive` outside).
#[derive(Debug, Clone)]
pub struct DistanceField {
    /// Grid width in pixels.
    pub width: usize,
    /// Grid height in pixels.
    pub height: usize,
    /// Signed Euclidean distances in row-major order (`len == width * height`).
    pub values: Vec<f32>,
}

impl DistanceField {
    /// Computes an exact O(W * H) signed Euclidean distance field from a binary mask.
    ///
    /// Cells where `inside_mask[idx] == true` yield negative distances (depth inside land);
    /// cells where `false` yield positive distances (distance from shoreline into water).
    #[must_use]
    pub fn from_binary_mask(width: usize, height: usize, inside_mask: &[bool]) -> Self {
        let len = width.saturating_mul(height);
        if len == 0 || inside_mask.len() < len {
            return Self {
                width,
                height,
                values: vec![0.0; len],
            };
        }

        let outside_dist = edt_2d(width, height, |idx| inside_mask[idx]);
        let inside_dist = edt_2d(width, height, |idx| !inside_mask[idx]);

        let mut values = Vec::with_capacity(len);
        for i in 0..len {
            if inside_mask[i] {
                values.push(-inside_dist[i].sqrt());
            } else {
                values.push(outside_dist[i].sqrt());
            }
        }
        Self {
            width,
            height,
            values,
        }
    }

    /// Reads the signed distance at `(x, y)` clamped to bounds.
    #[must_use]
    pub fn get(&self, x: usize, y: usize) -> f32 {
        if self.width == 0 || self.height == 0 {
            return 0.0;
        }
        let cx = x.min(self.width - 1);
        let cy = y.min(self.height - 1);
        self.values[cy * self.width + cx]
    }
}

/// Computes exact squared Euclidean distance from every cell to the nearest `seed == true` cell.
fn edt_2d(width: usize, height: usize, is_seed: impl Fn(usize) -> bool) -> Vec<f32> {
    let len = width * height;
    let mut grid = vec![INF; len];
    for (i, cell) in grid.iter_mut().enumerate() {
        if is_seed(i) {
            *cell = 0.0;
        }
    }

    // Pass 1: transform each column vertically
    let max_dim = width.max(height);
    let mut f = vec![0.0f32; max_dim];
    let mut d = vec![0.0f32; max_dim];
    let mut v = vec![0usize; max_dim];
    let mut z = vec![0.0f32; max_dim + 1];

    for x in 0..width {
        for y in 0..height {
            f[y] = grid[y * width + x];
        }
        edt_1d(
            &f[..height],
            &mut d[..height],
            &mut v[..height],
            &mut z[..=height],
        );
        for y in 0..height {
            grid[y * width + x] = d[y];
        }
    }

    // Pass 2: transform each row horizontally
    for y in 0..height {
        let row = &mut grid[y * width..(y + 1) * width];
        f[..width].copy_from_slice(row);
        edt_1d(
            &f[..width],
            &mut d[..width],
            &mut v[..width],
            &mut z[..=width],
        );
        row.copy_from_slice(&d[..width]);
    }

    grid
}

/// 1D squared Euclidean distance transform via lower envelope of parabolas (O(n)).
fn edt_1d(f: &[f32], out: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;

    for q in 1..n {
        if f[q] >= INF * 0.5 {
            continue;
        }
        let mut s = intersection(f, q, v[k]);
        while k > 0 && s <= z[k] {
            k -= 1;
            s = intersection(f, q, v[k]);
        }
        if k == 0 && f[v[0]] >= INF * 0.5 {
            v[0] = q;
            z[0] = f32::NEG_INFINITY;
            z[1] = f32::INFINITY;
        } else {
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = f32::INFINITY;
        }
    }

    let mut scan = 0usize;
    for (q, dst) in out.iter_mut().enumerate().take(n) {
        while z[scan + 1] < q as f32 {
            scan += 1;
        }
        let dq = q as f32 - v[scan] as f32;
        *dst = (dq * dq + f[v[scan]]).min(INF);
    }
}

fn intersection(f: &[f32], q: usize, r: usize) -> f32 {
    let qf = q as f32;
    let rf = r as f32;
    ((f[q] + qf * qf) - (f[r] + rf * rf)) / (2.0 * (qf - rf))
}

/// Extracts iso-contour line segments from a scalar field at `threshold` using Marching Squares.
///
/// Returned coordinates are scaled by `cell_size` in world pixels.
#[must_use]
pub fn marching_squares_segments(
    width: usize,
    height: usize,
    field: &[f32],
    threshold: f32,
    cell_size: f32,
) -> Vec<(Vec2, Vec2)> {
    if width < 2 || height < 2 || field.len() < width * height {
        return Vec::new();
    }
    let mut segments = Vec::new();
    for y in 0..(height - 1) {
        for x in 0..(width - 1) {
            let v0 = field[y * width + x]; // top-left
            let v1 = field[y * width + (x + 1)]; // top-right
            let v2 = field[(y + 1) * width + (x + 1)]; // bottom-right
            let v3 = field[(y + 1) * width + x]; // bottom-left

            let mut mask = 0u8;
            if v0 >= threshold {
                mask |= 1;
            }
            if v1 >= threshold {
                mask |= 2;
            }
            if v2 >= threshold {
                mask |= 4;
            }
            if v3 >= threshold {
                mask |= 8;
            }
            if mask == 0 || mask == 15 {
                continue;
            }

            let xf = x as f32;
            let yf = y as f32;
            let top = Vec2::new(xf + interp(v0, v1, threshold), yf) * cell_size;
            let right = Vec2::new(xf + 1.0, yf + interp(v1, v2, threshold)) * cell_size;
            let bottom = Vec2::new(xf + interp(v3, v2, threshold), yf + 1.0) * cell_size;
            let left = Vec2::new(xf, yf + interp(v0, v3, threshold)) * cell_size;

            match mask {
                1 | 14 => segments.push((left, top)),
                2 | 13 => segments.push((top, right)),
                3 | 12 => segments.push((left, right)),
                4 | 11 => segments.push((right, bottom)),
                5 => {
                    segments.push((left, bottom));
                    segments.push((top, right));
                }
                6 | 9 => segments.push((top, bottom)),
                7 | 8 => segments.push((left, bottom)),
                10 => {
                    segments.push((left, top));
                    segments.push((right, bottom));
                }
                _ => {}
            }
        }
    }
    segments
}

fn interp(a: f32, b: f32, threshold: f32) -> f32 {
    let denom = b - a;
    if denom.abs() < 1.0e-6 {
        0.5
    } else {
        ((threshold - a) / denom).clamp(0.0, 1.0)
    }
}

/// Paintable 2D scalar field (`0.0..=1.0`) supporting smooth disc sculpting and
/// Marching Squares contour / closed-loop extraction for `CaveBrush` and `WaterBrush`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ScalarField2D {
    /// Grid column count.
    pub width: usize,
    /// Grid row count.
    pub height: usize,
    /// World pixel spacing between adjacent grid samples.
    pub cell_size: f32,
    /// Row-major scalar values in `0.0..=1.0` (`len == width * height`).
    pub values: Vec<f32>,
}

impl ScalarField2D {
    /// Allocates a uniform scalar field filled with `initial` (clamped to `0.0..=1.0`).
    #[must_use]
    pub fn new(width: usize, height: usize, cell_size: f32, initial: f32) -> Self {
        let w = width.max(2);
        let h = height.max(2);
        Self {
            width: w,
            height: h,
            cell_size: cell_size.max(2.0),
            values: vec![initial.clamp(0.0, 1.0); w * h],
        }
    }

    /// Paints a smooth cubic-falloff circular brush onto the field (`delta > 0` raises, `< 0` lowers).
    /// Returns `true` if any cell changed.
    pub fn paint_disc(&mut self, world_center: Vec2, radius: f32, delta: f32) -> bool {
        let r = radius.max(self.cell_size * 0.5);
        let cs = self.cell_size;
        let min_x = (((world_center.x - r) / cs).floor() as isize).max(0) as usize;
        let max_x =
            (((world_center.x + r) / cs).ceil() as isize).min(self.width as isize - 1) as usize;
        let min_y = (((world_center.y - r) / cs).floor() as isize).max(0) as usize;
        let max_y =
            (((world_center.y + r) / cs).ceil() as isize).min(self.height as isize - 1) as usize;

        let mut changed = false;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let p = Vec2::new(x as f32 * cs, y as f32 * cs);
                let dist = p.distance(world_center);
                if dist >= r {
                    continue;
                }
                let t = 1.0 - (dist / r);
                let falloff = t * t * (3.0 - 2.0 * t); // smoothstep
                let idx = y * self.width + x;
                let prev = self.values[idx];
                let next = (prev + delta * falloff).clamp(0.0, 1.0);
                if (next - prev).abs() > 1e-4 {
                    self.values[idx] = next;
                    changed = true;
                }
            }
        }
        changed
    }

    /// Extracts raw Marching Squares iso-contour segments at `threshold`.
    #[must_use]
    pub fn contour_segments(&self, threshold: f32) -> Vec<(Vec2, Vec2)> {
        marching_squares_segments(
            self.width,
            self.height,
            &self.values,
            threshold,
            self.cell_size,
        )
    }

    /// Chains Marching Squares contour segments into continuous polylines/closed loops.
    #[must_use]
    pub fn contour_polylines(&self, threshold: f32) -> Vec<Vec<Vec2>> {
        let raw = self.contour_segments(threshold);
        chain_segments_into_polylines(&raw, self.cell_size * 0.08)
    }

    /// Packs the scalar field into normalized `0..=255` `u8` bytes (suitable for `R8Unorm` / `RGBA8` GPU upload).
    #[must_use]
    pub fn to_r8_bytes(&self) -> Vec<u8> {
        self.values
            .iter()
            .map(|&v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
            .collect()
    }
}

/// Chains unordered 2D line segments into continuous polylines/closed loops by endpoint proximity.
#[must_use]
pub fn chain_segments_into_polylines(segments: &[(Vec2, Vec2)], tol: f32) -> Vec<Vec<Vec2>> {
    if segments.is_empty() {
        return Vec::new();
    }
    let tol_sq = tol.max(1e-3) * tol.max(1e-3);
    let mut used = vec![false; segments.len()];
    let mut loops = Vec::new();

    for start_idx in 0..segments.len() {
        if used[start_idx] {
            continue;
        }
        used[start_idx] = true;
        let (sa, sb) = segments[start_idx];
        let mut chain = vec![sa, sb];

        // Extend forward from chain end
        loop {
            let tail = chain[chain.len() - 1];
            let mut found: Option<(usize, Vec2)> = None;
            for (i, &(a, b)) in segments.iter().enumerate() {
                if used[i] {
                    continue;
                }
                if a.distance_squared(tail) <= tol_sq {
                    found = Some((i, b));
                    break;
                } else if b.distance_squared(tail) <= tol_sq {
                    found = Some((i, a));
                    break;
                }
            }
            if let Some((i, next_pt)) = found {
                used[i] = true;
                chain.push(next_pt);
            } else {
                break;
            }
        }

        // Extend backward from chain head
        loop {
            let head = chain[0];
            let mut found: Option<(usize, Vec2)> = None;
            for (i, &(a, b)) in segments.iter().enumerate() {
                if used[i] {
                    continue;
                }
                if b.distance_squared(head) <= tol_sq {
                    found = Some((i, a));
                    break;
                } else if a.distance_squared(head) <= tol_sq {
                    found = Some((i, b));
                    break;
                }
            }
            if let Some((i, prev_pt)) = found {
                used[i] = true;
                chain.insert(0, prev_pt);
            } else {
                break;
            }
        }

        if chain.len() >= 2 {
            loops.push(chain);
        }
    }
    loops
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_edt_matches_brute_force_euclidean_distance() {
        let w = 16;
        let h = 16;
        let mut mask = vec![false; w * h];
        for y in 5..11 {
            for x in 6..10 {
                mask[y * w + x] = true;
            }
        }
        let sdf = DistanceField::from_binary_mask(w, h, &mask);
        // Point (2, 5) is outside; nearest inside point is (6, 5) -> distance 4.0
        assert!((sdf.get(2, 5) - 4.0).abs() < 1.0e-4);
        // Point (2, 2) is outside; nearest inside point is (6, 5) -> distance 5.0 (3-4-5 triangle!)
        assert!((sdf.get(2, 2) - 5.0).abs() < 1.0e-4);
        // Point (7, 7) is inside; nearest outside point is (5, 7) -> signed distance -2.0
        assert!((sdf.get(7, 7) - (-2.0)).abs() < 1.0e-4);
    }

    #[test]
    fn marching_squares_extracts_closed_island_contour() {
        let w = 5;
        let h = 5;
        let mut field = vec![0.0f32; w * h];
        field[2 * w + 2] = 1.0;
        let segs = marching_squares_segments(w, h, &field, 0.5, 10.0);
        assert_eq!(segs.len(), 4);

        let mut sf = ScalarField2D::new(16, 16, 16.0, 0.0);
        assert!(sf.paint_disc(Vec2::new(128.0, 128.0), 48.0, 1.0));
        let loops = sf.contour_polylines(0.5);
        assert_eq!(loops.len(), 1);
        assert!(loops[0].len() >= 8);
    }
}
