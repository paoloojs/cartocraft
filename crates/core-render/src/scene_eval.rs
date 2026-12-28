//! Real-time scene evaluation: extracts active MVCC entities for a vertical level,
//! respects layer visibility/opacity/Z-order, builds the R*-Tree spatial index,
//! computes Line-of-Sight & Light polygons, and builds adjacent-level ghost overlays.

use bytemuck::{Pod, Zeroable};
use core_geom::{
    EvaluatedRoof, SenseKind, WallSegment, WallSpatialIndex, compute_visibility_polygon,
    evaluate_roof,
};
use core_history::MvccArena;
use core_schema::{
    ColorRgba, EntityId, EntityPayload, FloorPolyEntity, LabelEntity, LayerDoc, LayerId, LevelId,
    LightEntity, PathEntity, PortalEntity, RoofEntity, StampEntity, TokenEntity,
};
use glam::Vec2;
use std::collections::HashMap;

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
    /// Owning layer opacity (`0.0..=1.0`).
    pub layer_opacity: f32,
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
    /// Owning layer opacity (`0.0..=1.0`).
    pub layer_opacity: f32,
    /// Token parameters.
    pub token: TokenEntity,
    /// Line-of-Sight polygon vertices (world pixels).
    pub polygon: Vec<Vec2>,
}

/// Evaluated architectural roof with precomputed facets, directional sunlight, and cast shadow.
#[derive(Debug, Clone)]
pub struct EvaluatedRoofItem {
    /// Owning roof entity ID.
    pub id: EntityId,
    /// Owning layer opacity (`0.0..=1.0`).
    pub layer_opacity: f32,
    /// Source roof entity metadata (base color, style, pitch, sun angles).
    pub roof: RoofEntity,
    /// Precomputed 2D facets, 3D normals, ridges, creases, and shadow polygon.
    pub evaluated: EvaluatedRoof,
}

/// Complete evaluated frame snapshot for one vertical level, sorted by layer Z-order.
#[derive(Debug, Clone, Default)]
pub struct EvaluatedScene {
    /// Active floor polygons `(id, layer_opacity, floor)` in layer Z-order.
    pub floors: Vec<(EntityId, f32, FloorPolyEntity)>,
    /// Active paths `(id, layer_opacity, path)` in layer Z-order.
    pub paths: Vec<(EntityId, f32, PathEntity)>,
    /// Active placed stamps/props `(id, layer_opacity, stamp)` in layer Z-order.
    pub stamps: Vec<(EntityId, f32, StampEntity)>,
    /// Active cartographic text labels `(id, layer_opacity, label)` in layer Z-order.
    pub labels: Vec<(EntityId, f32, LabelEntity)>,
    /// Active wall segments `(id, layer_opacity, a, b)` on this level.
    pub walls: Vec<(EntityId, f32, Vec2, Vec2)>,
    /// Active portals `(id, layer_opacity, portal)` (doors/windows) on this level.
    pub portals: Vec<(EntityId, f32, PortalEntity)>,
    /// Active architectural roofs with directional sunlight evaluation.
    pub roofs: Vec<EvaluatedRoofItem>,
    /// Active dynamic lights with precomputed shadow polygons.
    pub lights: Vec<EvaluatedLight>,
    /// Active observer tokens with precomputed vision polygons.
    pub visions: Vec<EvaluatedVision>,
    /// Total indexed barrier segments in the R*-Tree.
    pub indexed_barrier_count: usize,
}

/// Lightweight dimmed reference geometry extracted from an adjacent vertical level.
#[derive(Debug, Clone, Default)]
pub struct GhostLevelOverlay {
    /// Ghost floor polygons.
    pub floors: Vec<FloorPolyEntity>,
    /// Ghost wall segments.
    pub walls: Vec<(Vec2, Vec2)>,
    /// Ghost portal segments.
    pub portals: Vec<(Vec2, Vec2)>,
    /// Ghost roof footprints.
    pub roofs: Vec<EvaluatedRoof>,
}

/// Evaluates all entities on `level` without layer visibility filtering.
#[must_use]
pub fn evaluate_scene(arena: &MvccArena<EntityPayload>, level: LevelId) -> EvaluatedScene {
    evaluate_scene_filtered(arena, level, &[])
}

/// Evaluates all visible entities on `level` from the MVCC arena respecting layer
/// visibility, level bitmasks, Z-order, and opacity, then computes shadow-clipped
/// light and Line-of-Sight polygons.
#[must_use]
pub fn evaluate_scene_filtered(
    arena: &MvccArena<EntityPayload>,
    level: LevelId,
    layers: &[LayerDoc],
) -> EvaluatedScene {
    let level_bit = level.bit();
    let layer_map = build_layer_lookup(layers, level_bit);

    let mut ordered: Vec<(usize, f32, EntityId, &EntityPayload)> = Vec::new();
    for rec in arena.active_on_level(level_bit) {
        if let Some((z, opacity)) =
            resolve_layer_visibility(&layer_map, layers.is_empty(), rec.layer_id)
        {
            ordered.push((z, opacity, rec.id, &rec.payload));
        }
    }
    ordered.sort_by_key(|(z, _, id, _)| (*z, id.0));

    let mut barriers: Vec<WallSegment> = Vec::new();
    let mut floors = Vec::new();
    let mut paths = Vec::new();
    let mut stamps = Vec::new();
    let mut labels = Vec::new();
    let mut walls = Vec::new();
    let mut portals = Vec::new();
    let mut roofs = Vec::new();
    let mut raw_lights = Vec::new();
    let mut raw_tokens = Vec::new();

    for (_, opacity, id, payload) in ordered {
        match payload {
            EntityPayload::Floor(f) => floors.push((id, opacity, f.clone())),
            EntityPayload::Path(p) => paths.push((id, opacity, p.clone())),
            EntityPayload::Stamp(s) => stamps.push((id, opacity, s.clone())),
            EntityPayload::Label(lb) => labels.push((id, opacity, lb.clone())),
            EntityPayload::Wall(w) => {
                barriers.push(w.to_segment(id.0, level_bit));
                walls.push((id, opacity, w.a, w.b));
            }
            EntityPayload::Portal(p) => {
                barriers.push(p.to_segment(id.0, level_bit));
                portals.push((id, opacity, p.clone()));
            }
            EntityPayload::Roof(r) => {
                let evaluated = evaluate_roof(r.to_params());
                roofs.push(EvaluatedRoofItem {
                    id,
                    layer_opacity: opacity,
                    roof: r.clone(),
                    evaluated,
                });
            }
            EntityPayload::Light(l) => raw_lights.push((id, opacity, l.clone())),
            EntityPayload::Token(t) => raw_tokens.push((id, opacity, t.clone())),
            _ => {}
        }
    }

    let indexed_barrier_count = barriers.len();
    let index = WallSpatialIndex::bulk_load(barriers);

    let lights = raw_lights
        .into_iter()
        .map(|(id, layer_opacity, light)| {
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
            EvaluatedLight {
                id,
                layer_opacity,
                light,
                polygon,
            }
        })
        .collect();

    let visions = raw_tokens
        .into_iter()
        .map(|(id, layer_opacity, token)| {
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
            EvaluatedVision {
                id,
                layer_opacity,
                token,
                polygon,
            }
        })
        .collect();

    EvaluatedScene {
        floors,
        paths,
        stamps,
        labels,
        walls,
        portals,
        roofs,
        lights,
        visions,
        indexed_barrier_count,
    }
}

/// Extracts lightweight structural geometry from an adjacent `ghost_level` so multi-level
/// floors can be aligned visually while keeping Line-of-Sight strictly isolated.
#[must_use]
pub fn evaluate_ghost_level(
    arena: &MvccArena<EntityPayload>,
    ghost_level: LevelId,
    layers: &[LayerDoc],
) -> GhostLevelOverlay {
    let level_bit = ghost_level.bit();
    let layer_map = build_layer_lookup(layers, level_bit);
    let mut overlay = GhostLevelOverlay::default();

    for rec in arena.active_on_level(level_bit) {
        if resolve_layer_visibility(&layer_map, layers.is_empty(), rec.layer_id).is_none() {
            continue;
        }
        match &rec.payload {
            EntityPayload::Floor(f) => overlay.floors.push(f.clone()),
            EntityPayload::Wall(w) => overlay.walls.push((w.a, w.b)),
            EntityPayload::Portal(p) => overlay.portals.push((p.a, p.b)),
            EntityPayload::Roof(r) => overlay.roofs.push(evaluate_roof(r.to_params())),
            _ => {}
        }
    }
    overlay
}

fn build_layer_lookup(layers: &[LayerDoc], level_bit: u64) -> HashMap<LayerId, (usize, f32, bool)> {
    layers
        .iter()
        .enumerate()
        .map(|(z, l)| {
            let visible = l.visible && (l.levels_mask & level_bit) != 0;
            (l.id, (z, l.opacity.clamp(0.0, 1.0), visible))
        })
        .collect()
}

fn resolve_layer_visibility(
    layer_map: &HashMap<LayerId, (usize, f32, bool)>,
    allow_all: bool,
    layer_id: LayerId,
) -> Option<(usize, f32)> {
    if allow_all {
        return Some((0, 1.0));
    }
    match layer_map.get(&layer_id) {
        Some(&(z, opacity, true)) => Some((z, opacity)),
        Some(&(_, _, false)) => None,
        None => Some((layer_map.len(), 1.0)),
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

/// Modulates a base roof color by its directional Lambertian `light_factor` and `layer_opacity`.
#[must_use]
pub fn shade_roof_color(base: ColorRgba, light_factor: f32, layer_opacity: f32) -> ColorRgba {
    ColorRgba::new(
        (base.r * light_factor).clamp(0.0, 1.0),
        (base.g * light_factor).clamp(0.0, 1.0),
        (base.b * light_factor).clamp(0.0, 1.0),
        (base.a * layer_opacity).clamp(0.0, 1.0),
    )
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

#[cfg(test)]
mod tests {
    use super::*;
    use core_geom::RoofStyle;
    use core_schema::{SceneDocument, SceneId, WallEntity};

    #[test]
    fn hidden_layer_excludes_walls_and_ghost_isolates_adjacent_level() {
        let mut scene = SceneDocument::new_tactical(SceneId(1), "Tower", 1024, 1024);
        let upper = scene.add_level("Upper").expect("level 1");
        let mut arena = MvccArena::new();

        let wall = WallEntity::new_solid(Vec2::new(100.0, 100.0), Vec2::new(300.0, 100.0));
        arena.insert(
            LayerId(3),
            LevelId(0).bit(),
            EntityPayload::Wall(wall.clone()),
            false,
        );
        arena.insert(LayerId(3), upper.bit(), EntityPayload::Wall(wall), false);

        // Visible layer on level 0 sees 1 wall; ghost of level 1 sees 1 wall
        let eval0 = evaluate_scene_filtered(&arena, LevelId(0), &scene.layers);
        assert_eq!(eval0.walls.len(), 1);
        let ghost = evaluate_ghost_level(&arena, upper, &scene.layers);
        assert_eq!(ghost.walls.len(), 1);

        // Hiding LayerId(3) immediately removes walls from active evaluation
        if let Some(layer) = scene.layer_by_id_mut(LayerId(3)) {
            layer.visible = false;
        }
        let eval_hidden = evaluate_scene_filtered(&arena, LevelId(0), &scene.layers);
        assert_eq!(eval_hidden.walls.len(), 0);
        assert_eq!(eval_hidden.indexed_barrier_count, 0);
    }

    #[test]
    fn roof_evaluation_and_directional_shading_respect_layers() {
        let scene = SceneDocument::new_tactical(SceneId(1), "Manor", 1024, 1024);
        let mut arena = MvccArena::new();
        arena.insert(
            LayerId(3),
            LevelId(0).bit(),
            EntityPayload::Roof(RoofEntity {
                center: Vec2::new(400.0, 300.0),
                size: Vec2::new(240.0, 140.0),
                rotation_rad: 0.0,
                style: RoofStyle::Hip,
                pitch_deg: 35.0,
                overhang: 12.0,
                dormer_count: 1,
                sun_azimuth_deg: 225.0,
                sun_elevation_deg: 45.0,
                color: ColorRgba::new(0.7, 0.35, 0.25, 1.0),
                fill_asset: None,
            }),
            false,
        );

        let eval = evaluate_scene_filtered(&arena, LevelId(0), &scene.layers);
        assert_eq!(eval.roofs.len(), 1);
        assert_eq!(eval.roofs[0].evaluated.facets.len(), 4);
        let lit = shade_roof_color(
            eval.roofs[0].roof.color,
            eval.roofs[0].evaluated.facets[0].light_factor,
            eval.roofs[0].layer_opacity,
        );
        assert!(lit.r > 0.0 && lit.r <= 1.0);
    }
}
