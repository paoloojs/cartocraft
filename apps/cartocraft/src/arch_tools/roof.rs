//! `RoofTool`: Gable, Hip, and Dormer roofs with live directional sunlight shading.

use core_geom::RoofStyle;
use core_history::MvccArena;
use core_math::Aabb2;
use core_schema::{ColorRgba, EntityId, EntityPayload, LayerId, LevelId, RoofEntity};
use glam::Vec2;

/// Persistent settings for `RoofTool`.
#[derive(Debug, Clone)]
pub struct RoofToolConfig {
    /// Architectural roof style (`Gable`, `Hip`, `Dormer`).
    pub style: RoofStyle,
    /// Roof slope pitch in degrees.
    pub pitch_deg: f32,
    /// Eave overhang in world pixels.
    pub overhang: f32,
    /// Number of dormer pairs when `style == RoofStyle::Dormer`.
    pub dormer_count: u8,
    /// Directional sunlight azimuth in degrees.
    pub sun_azimuth_deg: f32,
    /// Directional sunlight elevation above horizon in degrees.
    pub sun_elevation_deg: f32,
    /// Base roof material color.
    pub color: ColorRgba,
    /// Snap footprint corners to half-grid intersections.
    pub snap_to_grid: bool,
}

impl Default for RoofToolConfig {
    fn default() -> Self {
        Self {
            style: RoofStyle::Gable,
            pitch_deg: 35.0,
            overhang: 14.0,
            dormer_count: 2,
            sun_azimuth_deg: 225.0,
            sun_elevation_deg: 45.0,
            color: ColorRgba::new(0.62, 0.31, 0.23, 1.0),
            snap_to_grid: true,
        }
    }
}

/// Builds a [`RoofEntity`] from two dragged opposite corners and `cfg`.
#[must_use]
pub fn build_roof_entity(start: Vec2, end: Vec2, cfg: &RoofToolConfig) -> Option<RoofEntity> {
    let bounds = Aabb2::from_corners(start, end);
    let size = bounds.size();
    if size.x < 24.0 || size.y < 24.0 {
        return None;
    }
    Some(RoofEntity {
        center: bounds.center(),
        size,
        rotation_rad: 0.0,
        style: cfg.style,
        pitch_deg: cfg.pitch_deg.clamp(10.0, 75.0),
        overhang: cfg.overhang.clamp(0.0, 64.0),
        dormer_count: cfg.dormer_count.clamp(1, 4),
        sun_azimuth_deg: cfg.sun_azimuth_deg,
        sun_elevation_deg: cfg.sun_elevation_deg.clamp(5.0, 85.0),
        color: cfg.color,
        fill_asset: None,
    })
}

/// Inserts a [`RoofEntity`] in ONE atomic MVCC transaction.
pub fn place_roof_atomic(
    arena: &mut MvccArena<EntityPayload>,
    level: LevelId,
    layer: LayerId,
    roof: RoofEntity,
) -> EntityId {
    arena.transaction(|tx| tx.insert(layer, level.bit(), EntityPayload::Roof(roof)))
}
