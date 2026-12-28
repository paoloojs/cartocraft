//! Real-time scene evaluation: extracts active MVCC entities for a vertical level,
//! builds the R*-Tree spatial index, and computes Line-of-Sight & Light polygons.

use bytemuck::{Pod, Zeroable};
use core_geom::{SenseKind, WallSegment, WallSpatialIndex, compute_visibility_polygon};
use core_history::MvccArena;
use core_schema::{
    ColorRgba, EntityId, EntityPayload, LevelId, LightEntity, PortalEntity, TokenEntity,
};
use glam::Vec2;

/// GPU-ready interleaved 2D vertex matching `shaders/flat_color_2d.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct RenderVertex2D {
    /// World-space 2D position.
    pub position: [f32; 2],
    /// Linear RGBA color.
    pub color: [f32; 4],
}

/// Evaluated dynamic light polygon ready for GPU rendering.
#[derive(Debug, Clone)]
pub struct EvaluatedLight {
    /// Owning light entity ID.
    pub id: EntityId,
    /// Light parameters.
    pub light: LightEntity,
    /// Shadow-clipped illumination polygon vertices (world pixels).
    pub polygon: Vec<Vec2>,
}

/// Evaluated observer token vision polygon.
#[derive(Debug, Clone)]
pub struct EvaluatedVision {
    /// Owning token entity ID.
    pub id: EntityId,
    /// Token parameters.
    pub token: TokenEntity,
    /// Line-of-Sight polygon vertices (world pixels).
    pub polygon: Vec<Vec2>,
}

/// Complete evaluated frame snapshot for one vertical level.
#[derive(Debug, Clone, Default)]
pub struct EvaluatedScene {
    /// Active wall segments on this level.
    pub walls: Vec<(EntityId, Vec2, Vec2)>,
    /// Active portals (doors/windows) on this level.
    pub portals: Vec<(EntityId, PortalEntity)>,
    /// Active dynamic lights with precomputed shadow polygons.
    pub lights: Vec<EvaluatedLight>,
    /// Active observer tokens with precomputed vision polygons.
    pub visions: Vec<EvaluatedVision>,
    /// Total indexed barrier segments in the R*-Tree.
    pub indexed_barrier_count: usize,
}

/// Evaluates all visible entities on `level` from the MVCC arena and computes
/// shadow-clipped light and Line-of-Sight polygons.
#[must_use]
pub fn evaluate_scene(arena: &MvccArena<EntityPayload>, level: LevelId) -> EvaluatedScene {
    let level_bit = level.bit();
    let mut barriers: Vec<WallSegment> = Vec::new();
    let mut walls = Vec::new();
    let mut portals = Vec::new();
    let mut raw_lights = Vec::new();
    let mut raw_tokens = Vec::new();

    for rec in arena.active_on_level(level_bit) {
        match &rec.payload {
            EntityPayload::Wall(w) => {
                barriers.push(w.to_segment(rec.id.0, rec.levels_mask));
                walls.push((rec.id, w.a, w.b));
            }
            EntityPayload::Portal(p) => {
                barriers.push(p.to_segment(rec.id.0, rec.levels_mask));
                portals.push((rec.id, p.clone()));
            }
            EntityPayload::Light(l) => {
                raw_lights.push((rec.id, l.clone()));
            }
            EntityPayload::Token(t) => {
                raw_tokens.push((rec.id, t.clone()));
            }
            _ => {}
        }
    }

    let indexed_barrier_count = barriers.len();
    let index = WallSpatialIndex::bulk_load(barriers);

    let lights = raw_lights
        .into_iter()
        .map(|(id, light)| {
            let polygon = if light.casts_shadows {
                compute_visibility_polygon(
                    light.position,
                    light.dim_radius,
                    SenseKind::Light,
                    level_bit,
                    &index,
                )
            } else {
                circle_ring(light.position, light.dim_radius, 48)
            };
            EvaluatedLight { id, light, polygon }
        })
        .collect();

    let visions = raw_tokens
        .into_iter()
        .map(|(id, token)| {
            let polygon = if token.vision_range > 0.0 {
                compute_visibility_polygon(
                    token.position,
                    token.vision_range,
                    SenseKind::Sight,
                    level_bit,
                    &index,
                )
            } else {
                Vec::new()
            };
            EvaluatedVision { id, token, polygon }
        })
        .collect();

    EvaluatedScene {
        walls,
        portals,
        lights,
        visions,
        indexed_barrier_count,
    }
}

/// Converts a star-shaped visibility/light polygon around `origin` into GPU triangle-fan vertices.
#[must_use]
pub fn triangulate_star_polygon(
    origin: Vec2,
    ring: &[Vec2],
    center_color: ColorRgba,
    edge_color: ColorRgba,
) -> Vec<RenderVertex2D> {
    if ring.len() < 3 {
        return Vec::new();
    }
    let mut verts = Vec::with_capacity(ring.len() * 3);
    let c = RenderVertex2D {
        position: [origin.x, origin.y],
        color: center_color.to_array(),
    };
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        verts.push(c);
        verts.push(RenderVertex2D {
            position: [a.x, a.y],
            color: edge_color.to_array(),
        });
        verts.push(RenderVertex2D {
            position: [b.x, b.y],
            color: edge_color.to_array(),
        });
    }
    verts
}

fn circle_ring(origin: Vec2, radius: f32, segments: usize) -> Vec<Vec2> {
    let mut pts = Vec::with_capacity(segments);
    let step = std::f32::consts::TAU / segments as f32;
    for i in 0..segments {
        let a = i as f32 * step;
        pts.push(origin + Vec2::new(a.cos(), a.sin()) * radius);
    }
    pts
}
