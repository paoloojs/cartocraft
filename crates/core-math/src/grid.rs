//! Multi-geometry tabletop grid conversions and distance metrics.
//!
//! Supports all five standard cartography and VTT grid topologies:
//! Square, Pointy-Top Hex (`HexVertical`), Flat-Top Hex (`HexHorizontal`),
//! Isometric, and Dimetric (2:1), paired with four distance metrics.

use glam::Vec2;
use serde::{Deserialize, Serialize};

/// Discrete integer cell coordinate `(col, row)` in grid space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct CellCoord {
    /// Column index (axial `q` for hexagonal grids).
    pub col: i32,
    /// Row index (axial `r` for hexagonal grids).
    pub row: i32,
}

impl CellCoord {
    /// Constructs a new grid cell coordinate.
    #[must_use]
    pub const fn new(col: i32, row: i32) -> Self {
        Self { col, row }
    }
}

/// Supported geometric grid layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum GridKind {
    /// Orthogonal square grid.
    #[default]
    Square,
    /// Flat-top hexagonal grid (columns interleaved horizontally).
    HexHorizontal,
    /// Pointy-top hexagonal grid (rows interleaved vertically).
    HexVertical,
    /// True isometric diamond grid (`30°` projection, aspect `sqrt(3) : 1`).
    Isometric,
    /// Digital 2:1 dimetric diamond grid (`2 : 1` width-to-height ratio).
    Dimetric,
}

/// Rule used to measure tabletop movement and range distances.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum DistanceMetric {
    /// Chessboard / L-infinity distance (`max(|dx|, |dy|)` on square; hex steps on hex).
    #[default]
    Chebyshev,
    /// Alternating diagonal cost (`5-10-5` style: every second diagonal costs 2 cells).
    Alternating510,
    /// True straight-line Euclidean distance.
    Euclidean,
    /// Taxicab / L1 orthogonal distance (`|dx| + |dy|`).
    Manhattan,
}

/// Complete scene grid specification.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GridSpec {
    /// Grid geometry kind.
    pub kind: GridKind,
    /// Cell size in world pixels (width of a square cell or flat/pointy hex diameter).
    pub cell_size: f32,
    /// World-space pixel origin offset of cell `(0, 0)`.
    pub offset: Vec2,
    /// Real-world scale value per single grid cell (e.g. `5.0` feet or `1.5` meters).
    pub units_per_cell: f32,
    /// Distance measurement rule.
    pub metric: DistanceMetric,
}

impl Default for GridSpec {
    fn default() -> Self {
        Self {
            kind: GridKind::Square,
            cell_size: 100.0,
            offset: Vec2::ZERO,
            units_per_cell: 5.0,
            metric: DistanceMetric::Chebyshev,
        }
    }
}

const SQRT_3: f32 = 1.732_050_8;

impl GridSpec {
    /// Returns the sanitized positive cell size (clamped to `>= 1.0` px to avoid division by zero).
    #[must_use]
    pub fn safe_cell_size(&self) -> f32 {
        self.cell_size.max(1.0)
    }

    /// Converts a world-space pixel point into its enclosing discrete `CellCoord`.
    #[must_use]
    pub fn world_to_cell(&self, world: Vec2) -> CellCoord {
        let p = world - self.offset;
        let s = self.safe_cell_size();
        match self.kind {
            GridKind::Square => CellCoord::new((p.x / s).floor() as i32, (p.y / s).floor() as i32),
            GridKind::HexHorizontal => {
                // Flat-top hex with radius r = s / 2
                let r = s * 0.5;
                let q = (2.0 / 3.0 * p.x) / r;
                let rr = (-1.0 / 3.0 * p.x + SQRT_3 / 3.0 * p.y) / r;
                axial_round(q, rr)
            }
            GridKind::HexVertical => {
                // Pointy-top hex with radius r = s / 2
                let r = s * 0.5;
                let q = (SQRT_3 / 3.0 * p.x - 1.0 / 3.0 * p.y) / r;
                let rr = (2.0 / 3.0 * p.y) / r;
                axial_round(q, rr)
            }
            GridKind::Isometric => {
                let half_w = s * 0.5;
                let half_h = half_w / SQRT_3;
                let col = (p.x / half_w + p.y / half_h) * 0.5;
                let row = (p.y / half_h - p.x / half_w) * 0.5;
                CellCoord::new(col.floor() as i32, row.floor() as i32)
            }
            GridKind::Dimetric => {
                let half_w = s * 0.5;
                let half_h = s * 0.25;
                let col = (p.x / half_w + p.y / half_h) * 0.5;
                let row = (p.y / half_h - p.x / half_w) * 0.5;
                CellCoord::new(col.floor() as i32, row.floor() as i32)
            }
        }
    }

    /// Converts a discrete `CellCoord` back to its world-space center pixel position.
    #[must_use]
    pub fn cell_to_world_center(&self, cell: CellCoord) -> Vec2 {
        let s = self.safe_cell_size();
        let c = cell.col as f32;
        let r = cell.row as f32;
        let local = match self.kind {
            GridKind::Square => Vec2::new((c + 0.5) * s, (r + 0.5) * s),
            GridKind::HexHorizontal => {
                let rad = s * 0.5;
                Vec2::new(rad * 1.5 * c, rad * SQRT_3 * (r + c * 0.5))
            }
            GridKind::HexVertical => {
                let rad = s * 0.5;
                Vec2::new(rad * SQRT_3 * (c + r * 0.5), rad * 1.5 * r)
            }
            GridKind::Isometric => {
                let half_w = s * 0.5;
                let half_h = half_w / SQRT_3;
                let cc = c + 0.5;
                let rr = r + 0.5;
                Vec2::new((cc - rr) * half_w, (cc + rr) * half_h)
            }
            GridKind::Dimetric => {
                let half_w = s * 0.5;
                let half_h = s * 0.25;
                let cc = c + 0.5;
                let rr = r + 0.5;
                Vec2::new((cc - rr) * half_w, (cc + rr) * half_h)
            }
        };
        local + self.offset
    }

    /// Snaps a world-space point to the nearest cell center.
    #[must_use]
    pub fn snap_to_center(&self, world: Vec2) -> Vec2 {
        self.cell_to_world_center(self.world_to_cell(world))
    }

    /// Computes distance in grid cells between two `CellCoord`s according to `self.metric`.
    #[must_use]
    pub fn cell_distance(&self, a: CellCoord, b: CellCoord) -> f32 {
        let dq = (b.col - a.col).abs();
        let dr = (b.row - a.row).abs();
        match self.kind {
            GridKind::HexHorizontal | GridKind::HexVertical => match self.metric {
                DistanceMetric::Euclidean => {
                    let wa = self.cell_to_world_center(a);
                    let wb = self.cell_to_world_center(b);
                    wa.distance(wb) / (self.safe_cell_size() * SQRT_3 * 0.5)
                }
                _ => {
                    let ds = ((b.col - a.col) + (b.row - a.row)).abs();
                    dq.max(dr).max(ds) as f32
                }
            },
            GridKind::Square | GridKind::Isometric | GridKind::Dimetric => match self.metric {
                DistanceMetric::Chebyshev => dq.max(dr) as f32,
                DistanceMetric::Alternating510 => {
                    let diag = dq.min(dr);
                    let straight = dq.max(dr) - diag;
                    (straight + diag + (diag / 2)) as f32
                }
                DistanceMetric::Euclidean => ((dq * dq + dr * dr) as f32).sqrt(),
                DistanceMetric::Manhattan => (dq + dr) as f32,
            },
        }
    }

    /// Measures tabletop distance in scaled world units (e.g., feet or meters) between two world points.
    #[must_use]
    pub fn measure_world_units(&self, a: Vec2, b: Vec2) -> f32 {
        match self.metric {
            DistanceMetric::Euclidean if matches!(self.kind, GridKind::Square) => {
                (a.distance(b) / self.safe_cell_size()) * self.units_per_cell
            }
            _ => {
                let ca = self.world_to_cell(a);
                let cb = self.world_to_cell(b);
                self.cell_distance(ca, cb) * self.units_per_cell
            }
        }
    }
}

fn axial_round(q: f32, r: f32) -> CellCoord {
    let s = -q - r;
    let mut rq = q.round();
    let mut rr = r.round();
    let rs = s.round();

    let q_diff = (rq - q).abs();
    let r_diff = (rr - r).abs();
    let s_diff = (rs - s).abs();

    if q_diff > r_diff && q_diff > s_diff {
        rq = -rr - rs;
    } else if r_diff > s_diff {
        rr = -rq - rs;
    }
    CellCoord::new(rq as i32, rr as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn square_and_alternating_distances_are_exact() {
        let mut grid = GridSpec::default();
        assert_eq!(
            grid.cell_distance(CellCoord::new(0, 0), CellCoord::new(3, 2)),
            3.0
        );
        grid.metric = DistanceMetric::Alternating510;
        // 2 diagonals (1+2=3 cells) + 1 straight = 4 cells (20 ft)
        assert_eq!(
            grid.cell_distance(CellCoord::new(0, 0), CellCoord::new(3, 2)),
            4.0
        );
        grid.metric = DistanceMetric::Manhattan;
        assert_eq!(
            grid.cell_distance(CellCoord::new(0, 0), CellCoord::new(3, 2)),
            5.0
        );
    }

    #[test]
    fn hex_step_distance_is_exact() {
        let grid = GridSpec {
            kind: GridKind::HexVertical,
            cell_size: 100.0,
            ..GridSpec::default()
        };
        assert_eq!(
            grid.cell_distance(CellCoord::new(0, 0), CellCoord::new(2, -1)),
            2.0
        );
        assert_eq!(
            grid.cell_distance(CellCoord::new(0, 0), CellCoord::new(2, 1)),
            3.0
        );
    }

    proptest! {
        #[test]
        fn all_five_grid_kinds_round_trip_cell_centers(
            col in -200i32..200i32,
            row in -200i32..200i32,
            kind_idx in 0usize..5usize,
        ) {
            let kind = [
                GridKind::Square,
                GridKind::HexHorizontal,
                GridKind::HexVertical,
                GridKind::Isometric,
                GridKind::Dimetric,
            ][kind_idx];
            let grid = GridSpec {
                kind,
                cell_size: 64.0,
                offset: Vec2::new(13.5, -7.25),
                units_per_cell: 5.0,
                metric: DistanceMetric::Chebyshev,
            };
            let cell = CellCoord::new(col, row);
            let center = grid.cell_to_world_center(cell);
            let recovered = grid.world_to_cell(center);
            prop_assert_eq!(recovered, cell);
        }
    }
}
