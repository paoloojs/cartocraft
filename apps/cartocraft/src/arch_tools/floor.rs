//! `FloorShapeTool`: exact integer boolean union/subtract with automatic perimeter walls.

use core_geom::{
    BooleanOp, Polygon2D, booleans::boolean_op, polygon_perimeter_edges,
    segment_covered_by_existing,
};
use core_history::MvccArena;
use core_math::Aabb2;
use core_schema::{
    ColorRgba, EntityId, EntityPayload, FloorPolyEntity, LayerId, LevelId, SceneDocument,
    WallEntity,
};
use glam::Vec2;
use std::collections::HashSet;

/// Geometric brush shape for `FloorShapeTool`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FloorShapeKind {
    /// Axis-aligned rectangle dragged from corner to corner.
    #[default]
    Rectangle,
    /// Multi-vertex closed polygon (click points, double-click/Enter to close).
    Polygon,
    /// 32-segment circle dragged from center to radius.
    Circle,
}

/// Boolean set operation applied by `FloorShapeTool`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FloorBoolMode {
    /// Merge (`A ∪ B`) with overlapping or touching floors.
    #[default]
    Union,
    /// Carve (`A \ B`) out of overlapping floors (creates notches or interior holes).
    Subtract,
}

/// Persistent settings for `FloorShapeTool`.
#[derive(Debug, Clone)]
pub struct FloorToolConfig {
    /// Active shape primitive.
    pub shape: FloorShapeKind,
    /// Union (add) vs. Subtract (carve).
    pub mode: FloorBoolMode,
    /// Automatically generate/update perimeter walls around resulting floor polygons.
    pub auto_walls: bool,
    /// Snap vertices to half-grid intersections.
    pub snap_to_grid: bool,
    /// Fill color for newly created or merged floors.
    pub color: ColorRgba,
}

impl Default for FloorToolConfig {
    fn default() -> Self {
        Self {
            shape: FloorShapeKind::Rectangle,
            mode: FloorBoolMode::Union,
            auto_walls: true,
            snap_to_grid: true,
            color: ColorRgba::new(0.24, 0.23, 0.27, 1.0),
        }
    }
}

/// Summary returned by [`apply_floor_boolean_op`].
#[derive(Debug, Clone, Default)]
pub struct FloorOpResult {
    /// Newly created floor entity IDs.
    pub created_floors: Vec<EntityId>,
    /// Newly generated automatic perimeter wall entity IDs.
    pub created_walls: Vec<EntityId>,
    /// Number of prior floor entities replaced.
    pub replaced_floors: usize,
}

/// Builds a normalized rectangle [`Polygon2D`] from two opposite corners.
#[must_use]
pub fn make_floor_rect(a: Vec2, b: Vec2, constrain_square: bool) -> Option<Polygon2D> {
    let mut end = b;
    if constrain_square {
        let d = b - a;
        let side = d.x.abs().max(d.y.abs());
        end = Vec2::new(a.x + side.copysign(d.x), a.y + side.copysign(d.y));
    }
    let bounds = Aabb2::from_corners(a, end);
    let size = bounds.size();
    if size.x < 8.0 || size.y < 8.0 {
        return None;
    }
    Some(Polygon2D::rect(bounds.min, bounds.max))
}

/// Builds a 32-segment circular [`Polygon2D`] centered at `center` with radius `center.distance(edge)`.
#[must_use]
pub fn make_floor_circle(center: Vec2, edge: Vec2) -> Option<Polygon2D> {
    let radius = center.distance(edge);
    if radius < 8.0 {
        return None;
    }
    let segments = 32usize;
    let mut ring = Vec::with_capacity(segments);
    let step = std::f32::consts::TAU / segments as f32;
    for i in 0..segments {
        let ang = i as f32 * step;
        ring.push(center + Vec2::new(ang.cos(), ang.sin()) * radius);
    }
    Some(Polygon2D::from_exterior(ring))
}

/// Applies an exact integer-backed `FloorShapeTool` boolean Union or Subtract operation on `level`,
/// regenerating automatic perimeter walls for affected floors in ONE atomic MVCC transaction.
pub fn apply_floor_boolean_op(
    arena: &mut MvccArena<EntityPayload>,
    scene: &SceneDocument,
    level: LevelId,
    layers: (LayerId, LayerId),
    brush_poly: Polygon2D,
    cfg: &FloorToolConfig,
) -> FloorOpResult {
    let (floor_layer, wall_layer) = layers;
    let mode = cfg.mode;
    let auto_walls = cfg.auto_walls;
    let fill_color = cfg.color;
    if brush_poly.exterior.len() < 3 || brush_poly.area() < 16.0 {
        return FloorOpResult::default();
    }
    let Some(brush_bounds) = Aabb2::from_points(brush_poly.exterior.iter().copied()) else {
        return FloorOpResult::default();
    };
    let expanded_brush = brush_bounds.expand(2.5);
    let level_bit = level.bit();

    // Collect editable floor polygons on this level whose bounds overlap or touch the brush
    let mut affected_floors: Vec<(EntityId, LayerId, u64, FloorPolyEntity)> = Vec::new();
    for rec in arena.active_on_level(level_bit) {
        if !scene.is_layer_editable(rec.layer_id, level) {
            continue;
        }
        if let EntityPayload::Floor(f) = &rec.payload
            && let Some(fb) = Aabb2::from_points(f.polygon.exterior.iter().copied())
            && fb.intersects(&expanded_brush)
        {
            affected_floors.push((rec.id, rec.layer_id, rec.levels_mask, f.clone()));
        }
    }

    let result_polys: Vec<Polygon2D> = match mode {
        FloorBoolMode::Union => {
            if affected_floors.is_empty() {
                vec![brush_poly]
            } else {
                let existing: Vec<Polygon2D> = affected_floors
                    .iter()
                    .map(|(_, _, _, f)| f.polygon.clone())
                    .collect();
                boolean_op(&existing, &[brush_poly], BooleanOp::Union)
            }
        }
        FloorBoolMode::Subtract => {
            if affected_floors.is_empty() {
                return FloorOpResult::default();
            }
            let existing: Vec<Polygon2D> = affected_floors
                .iter()
                .map(|(_, _, _, f)| f.polygon.clone())
                .collect();
            boolean_op(&existing, &[brush_poly], BooleanOp::Difference)
        }
    };

    let replaced_ids: HashSet<EntityId> = affected_floors.iter().map(|(id, _, _, _)| *id).collect();
    let target_floor_layer = affected_floors
        .first()
        .map_or(floor_layer, |(_, lid, _, _)| *lid);
    let target_color = affected_floors
        .first()
        .map_or(fill_color, |(_, _, _, f)| f.color);
    let target_asset = affected_floors
        .first()
        .and_then(|(_, _, _, f)| f.fill_asset);

    // Find old auto-generated walls owned by replaced floors, plus remaining manual walls
    let mut stale_auto_walls: Vec<EntityId> = Vec::new();
    let mut surviving_walls: Vec<(Vec2, Vec2)> = Vec::new();
    for rec in arena.active_on_level(level_bit) {
        if let EntityPayload::Wall(w) = &rec.payload {
            if w.generated_by_floor
                .is_some_and(|fid| replaced_ids.contains(&fid))
            {
                stale_auto_walls.push(rec.id);
            } else {
                surviving_walls.push((w.a, w.b));
            }
        }
    }

    let replaced_floors = affected_floors.len();

    let (created_floors, created_walls) = arena.transaction(|tx| {
        for &old_fid in &replaced_ids {
            let _ = tx.delete(old_fid);
        }
        for &old_wid in &stale_auto_walls {
            let _ = tx.delete(old_wid);
        }

        let mut new_floors = Vec::new();
        let mut new_walls = Vec::new();

        for poly in result_polys {
            if poly.exterior.len() < 3 || poly.area() < 16.0 {
                continue;
            }
            let edges = if auto_walls {
                polygon_perimeter_edges(&poly, 4.0)
            } else {
                Vec::new()
            };
            let fid = tx.insert(
                target_floor_layer,
                level_bit,
                EntityPayload::Floor(FloorPolyEntity {
                    polygon: poly,
                    color: target_color,
                    fill_asset: target_asset,
                }),
            );
            new_floors.push(fid);

            if auto_walls {
                for (a, b) in edges {
                    if segment_covered_by_existing(a, b, &surviving_walls, 3.0) {
                        continue;
                    }
                    let mut wall = WallEntity::new_solid(a, b);
                    wall.generated_by_floor = Some(fid);
                    let wid = tx.insert(wall_layer, level_bit, EntityPayload::Wall(wall));
                    new_walls.push(wid);
                    surviving_walls.push((a, b));
                }
            }
        }

        (new_floors, new_walls)
    });

    FloorOpResult {
        created_floors,
        created_walls,
        replaced_floors,
    }
}
