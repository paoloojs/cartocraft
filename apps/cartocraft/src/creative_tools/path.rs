//! `PathTool`: Chaikin corner-cutting + polar ribbon stroking.

use core_history::MvccArena;
use core_schema::{ColorRgba, EntityId, EntityPayload, LayerId, LevelId, PathEntity};
use glam::Vec2;

/// Configuration for `PathTool` (Chaikin + polar stroking).
#[derive(Debug, Clone)]
pub struct PathToolConfig {
    /// Path width in world pixels.
    pub width: f32,
    /// Chaikin corner-cutting iterations (`0..=4`).
    pub smooth_iterations: u8,
    /// End tapering factor (`0.0..=0.45`).
    pub taper: f32,
    /// Whether the path closes into a loop.
    pub closed: bool,
    /// River channel flag.
    pub is_river: bool,
    /// Primary stroke color.
    pub color: ColorRgba,
}

impl Default for PathToolConfig {
    fn default() -> Self {
        Self {
            width: 28.0,
            smooth_iterations: 2,
            taper: 0.15,
            closed: false,
            is_river: false,
            color: ColorRgba::new(0.50, 0.41, 0.30, 0.92),
        }
    }
}

/// Inserts a `PathTool` Chaikin + polar stroked path in ONE atomic MVCC transaction.
pub fn place_path_atomic(
    arena: &mut MvccArena<EntityPayload>,
    level: LevelId,
    layer: LayerId,
    points: Vec<Vec2>,
    cfg: &PathToolConfig,
) -> Option<EntityId> {
    if points.len() < 2 {
        return None;
    }
    let path = PathEntity {
        points,
        width: cfg.width.clamp(2.0, 256.0),
        color: cfg.color,
        is_river: cfg.is_river,
        smooth_iterations: cfg.smooth_iterations.min(4),
        taper: cfg.taper.clamp(0.0, 0.45),
        closed: cfg.closed,
    };
    let id = arena.transaction(|tx| tx.insert(layer, level.bit(), EntityPayload::Path(path)));
    Some(id)
}
