//! Architectural Battlemap Tools (Sprint 2A.2):
//! - `FloorShapeTool`: exact integer boolean union/subtract with automatic perimeter walls
//! - `WallTool`: endpoint/grid snapping, collinear auto-merge, and crossing/click segment split
//! - `PortalTool`: angular wall snapping with automatic wall carving + freestanding placement
//! - `RoofTool`: Gable, Hip, and Dormer roofs with live directional sunlight shading
//!
//! Every operation mutates the scene strictly inside a single atomic `MvccArena::transaction`.

use core_geom::{
    BooleanOp, DoorState, Polygon2D, PortalSnapResult, RoofStyle, SenseBlock, WallDirection,
    booleans::boolean_op, polygon_perimeter_edges, project_point_on_segment,
    segment_covered_by_existing, segment_intersection, snap_portal_to_walls, snap_to_grid_point,
    split_segment_at_params, try_merge_collinear_segments,
};
use core_history::{MvccArena, VersionedRecord};
use core_math::Aabb2;
use core_schema::{
    ColorRgba, EntityId, EntityPayload, FloorPolyEntity, LayerId, LevelId, PortalEntity,
    PortalKind, RoofEntity, SceneDocument, WallEntity,
};
use glam::Vec2;
use std::collections::{HashMap, HashSet};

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

/// Sub-mode for `WallTool`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WallToolMode {
    /// Draw connected wall polylines with automatic splitting and collinear merging.
    #[default]
    DrawChain,
    /// Click any existing wall segment to split it cleanly at the clicked point.
    SplitSegment,
}

/// Persistent settings for `WallTool`.
#[derive(Debug, Clone)]
pub struct WallToolConfig {
    /// Active wall tool sub-mode.
    pub mode: WallToolMode,
    /// Automatically merge newly drawn segments with touching/overlapping collinear walls.
    pub auto_merge: bool,
    /// Automatically split existing and new walls at crossing and T-junction intersections.
    pub auto_split: bool,
    /// Snap endpoints magnetically to nearby existing wall endpoints.
    pub snap_endpoints: bool,
    /// Snap to grid / half-grid intersections when not snapped to an endpoint.
    pub snap_grid: bool,
    /// Sight occlusion mode for new walls.
    pub sight: SenseBlock,
    /// Directional blocking mode for new walls.
    pub direction: WallDirection,
    /// Whether new walls block movement.
    pub blocks_move: bool,
}

impl Default for WallToolConfig {
    fn default() -> Self {
        Self {
            mode: WallToolMode::DrawChain,
            auto_merge: true,
            auto_split: true,
            snap_endpoints: true,
            snap_grid: true,
            sight: SenseBlock::Opaque,
            direction: WallDirection::Both,
            blocks_move: true,
        }
    }
}

/// Persistent settings for `PortalTool`.
#[derive(Debug, Clone)]
pub struct PortalToolConfig {
    /// Door vs. Window.
    pub kind: PortalKind,
    /// Initial door state (`Closed`, `Open`, `Locked`, `SecretClosed`).
    pub initial_state: DoorState,
    /// Portal opening width in world pixels.
    pub width: f32,
    /// Snap angularly onto nearby wall segments and carve an opening automatically.
    pub snap_to_wall: bool,
    /// Orientation angle in degrees when placing freestanding portals by single click.
    pub freestanding_angle_deg: f32,
}

impl Default for PortalToolConfig {
    fn default() -> Self {
        Self {
            kind: PortalKind::Door,
            initial_state: DoorState::Closed,
            width: 100.0,
            snap_to_wall: true,
            freestanding_angle_deg: 0.0,
        }
    }
}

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

/// Summary returned by [`insert_wall_with_topology`].
#[derive(Debug, Clone, Default)]
pub struct WallOpResult {
    /// Newly created or merged wall entity IDs.
    pub resulting_walls: Vec<EntityId>,
    /// Number of existing walls split at intersections or T-junctions.
    pub split_existing: usize,
    /// Number of collinear wall merges performed.
    pub merged_count: usize,
}

/// Live preview state for `PortalTool`.
#[derive(Debug, Clone)]
pub enum PortalPreview {
    /// Snapped collinearly to an existing wall segment (which will be carved on placement).
    Snapped {
        /// Host wall entity ID.
        wall_id: EntityId,
        /// Host wall full MVCC record (for preserving layer/levels/attributes).
        wall_rec: VersionedRecord<EntityPayload>,
        /// Geometric snap and carved wall remainders.
        snap: PortalSnapResult,
    },
    /// Placed freely in open space without modifying any wall.
    Freestanding {
        /// Start hinge point.
        a: Vec2,
        /// End latch point.
        b: Vec2,
    },
}

impl PortalPreview {
    /// Returns the preview portal endpoints `(a, b)`.
    #[must_use]
    pub const fn endpoints(&self) -> (Vec2, Vec2) {
        match self {
            Self::Snapped { snap, .. } => (snap.portal_a, snap.portal_b),
            Self::Freestanding { a, b } => (*a, *b),
        }
    }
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

/// Snaps a candidate wall cursor point to nearby existing wall endpoints (highest priority)
/// or half-grid intersections (secondary).
#[must_use]
pub fn snap_wall_point(
    arena: &MvccArena<EntityPayload>,
    scene: &SceneDocument,
    level: LevelId,
    raw_pt: Vec2,
    snap_endpoints: bool,
    snap_grid: bool,
    endpoint_radius: f32,
) -> (Vec2, bool) {
    if snap_endpoints {
        let mut best: Option<(f32, Vec2)> = None;
        for rec in arena.active_on_level(level.bit()) {
            if !scene.is_layer_editable(rec.layer_id, level) {
                continue;
            }
            let endpoints: Option<(Vec2, Vec2)> = match &rec.payload {
                EntityPayload::Wall(w) => Some((w.a, w.b)),
                EntityPayload::Portal(p) => Some((p.a, p.b)),
                _ => None,
            };
            if let Some((a, b)) = endpoints {
                for pt in [a, b] {
                    let d = pt.distance(raw_pt);
                    if d <= endpoint_radius && best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, pt));
                    }
                }
            }
        }
        if let Some((_, snapped)) = best {
            return (snapped, true);
        }
    }

    if snap_grid {
        let cell = scene.grid.safe_cell_size();
        return (snap_to_grid_point(raw_pt, cell, 2), false);
    }
    (raw_pt, false)
}

/// Inserts a new wall segment `a..b` with automatic crossing/T-junction splitting and collinear
/// auto-merging inside a single atomic MVCC transaction.
pub fn insert_wall_with_topology(
    arena: &mut MvccArena<EntityPayload>,
    scene: &SceneDocument,
    level: LevelId,
    layer: LayerId,
    segment: (Vec2, Vec2),
    cfg: &WallToolConfig,
) -> WallOpResult {
    let (a, b) = segment;
    let auto_split = cfg.auto_split;
    let auto_merge = cfg.auto_merge;
    let template = WallEntity {
        a,
        b,
        sight: cfg.sight,
        light: cfg.sight,
        sound: SenseBlock::Opaque,
        blocks_move: cfg.blocks_move,
        direction: cfg.direction,
        generated_by_floor: None,
    };
    if a.distance(b) < 4.0 {
        return WallOpResult::default();
    }
    let level_bit = level.bit();

    // Snapshot editable walls currently on this level
    let existing: Vec<(EntityId, LayerId, u64, WallEntity)> = arena
        .active_on_level(level_bit)
        .filter(|r| scene.is_layer_editable(r.layer_id, level))
        .filter_map(|r| match &r.payload {
            EntityPayload::Wall(w) => Some((r.id, r.layer_id, r.levels_mask, w.clone())),
            _ => None,
        })
        .collect();

    // Step 1: Collect interior split parameters on existing walls and on the new segment a..b
    let mut existing_splits: HashMap<EntityId, Vec<f32>> = HashMap::new();
    let mut new_seg_splits: Vec<f32> = Vec::new();
    let mut junction_points: Vec<Vec2> = Vec::new();

    if auto_split {
        let new_len = a.distance(b);
        for (eid, _, _, ew) in &existing {
            let ew_len = ew.a.distance(ew.b);
            if ew_len < 4.0 {
                continue;
            }
            // Proper crossing or T-junction intersection
            if let Some(hit) = segment_intersection(a, b, ew.a, ew.b, 1e-3) {
                let interior_new = hit.t_a * new_len >= 3.0 && (1.0 - hit.t_a) * new_len >= 3.0;
                let interior_old = hit.t_b * ew_len >= 3.0 && (1.0 - hit.t_b) * ew_len >= 3.0;
                if interior_new {
                    new_seg_splits.push(hit.t_a);
                }
                if interior_old {
                    existing_splits.entry(*eid).or_default().push(hit.t_b);
                }
                if interior_new || interior_old {
                    junction_points.push(hit.point);
                }
            }

            // Endpoint T-junction checks (new endpoints falling inside existing wall)
            for end_pt in [a, b] {
                let proj = project_point_on_segment(end_pt, ew.a, ew.b);
                if proj.distance <= 2.5 && proj.t * ew_len >= 3.0 && (1.0 - proj.t) * ew_len >= 3.0
                {
                    existing_splits.entry(*eid).or_default().push(proj.t);
                    junction_points.push(proj.point);
                }
            }

            // Existing endpoints falling strictly inside the new segment
            for old_pt in [ew.a, ew.b] {
                let proj = project_point_on_segment(old_pt, a, b);
                if proj.distance <= 2.5
                    && proj.t * new_len >= 3.0
                    && (1.0 - proj.t) * new_len >= 3.0
                {
                    new_seg_splits.push(proj.t);
                    junction_points.push(proj.point);
                }
            }
        }
    }

    let new_pieces = split_segment_at_params(a, b, &new_seg_splits, 4.0);
    if new_pieces.is_empty() {
        return WallOpResult::default();
    }

    // Step 2: Prepare collinear auto-merge candidates (only among unsplit walls on same layer & props)
    let split_ids: HashSet<EntityId> = existing_splits.keys().copied().collect();
    let mut mergeable_pool: Vec<(EntityId, WallEntity)> = existing
        .iter()
        .filter(|(eid, lid, _, w)| {
            auto_merge
                && !split_ids.contains(eid)
                && *lid == layer
                && w.same_barrier_properties(&template)
        })
        .map(|(eid, _, _, w)| (*eid, w.clone()))
        .collect();

    let mut consumed_by_merge: HashSet<EntityId> = HashSet::new();
    let mut merged_count = 0usize;
    let mut final_new_segments: Vec<(Vec2, Vec2)> = Vec::with_capacity(new_pieces.len());

    for (mut pa, mut pb) in new_pieces {
        if auto_merge {
            let mut merged_any = true;
            while merged_any {
                merged_any = false;
                let mut hit_idx: Option<usize> = None;
                let mut merged_seg: Option<(Vec2, Vec2)> = None;

                for (idx, (eid, ew)) in mergeable_pool.iter().enumerate() {
                    if consumed_by_merge.contains(eid) {
                        continue;
                    }
                    // Do not merge across an active T/X junction created in this edit
                    let crosses_junction = junction_points.iter().any(|&jp| {
                        let p_new = project_point_on_segment(jp, pa, pb);
                        let p_old = project_point_on_segment(jp, ew.a, ew.b);
                        p_new.distance <= 2.5 && p_old.distance <= 2.5
                    });
                    if crosses_junction {
                        continue;
                    }
                    if let Some(m) = try_merge_collinear_segments(pa, pb, ew.a, ew.b, 2.5, 0.999) {
                        hit_idx = Some(idx);
                        merged_seg = Some(m);
                        break;
                    }
                }

                if let (Some(idx), Some((ma, mb))) = (hit_idx, merged_seg) {
                    consumed_by_merge.insert(mergeable_pool[idx].0);
                    mergeable_pool.remove(idx);
                    pa = ma;
                    pb = mb;
                    merged_count += 1;
                    merged_any = true;
                }
            }
        }
        final_new_segments.push((pa, pb));
    }

    let split_existing = existing_splits.len();

    // Step 3: Commit all splits, merge deletions, and new walls in ONE atomic MVCC transaction
    let resulting_walls = arena.transaction(|tx| {
        // Apply splits to existing walls
        for (eid, lid, lmask, ew) in &existing {
            if let Some(params) = existing_splits.get(eid) {
                let sub = split_segment_at_params(ew.a, ew.b, params, 4.0);
                if sub.len() >= 2 {
                    let _ = tx.delete(*eid);
                    for (sa, sb) in sub {
                        let mut piece = ew.clone();
                        piece.a = sa;
                        piece.b = sb;
                        piece.generated_by_floor = None;
                        tx.insert(*lid, *lmask, EntityPayload::Wall(piece));
                    }
                }
            }
        }

        // Delete collinear walls absorbed by auto-merge
        for &cid in &consumed_by_merge {
            let _ = tx.delete(cid);
        }

        // Insert resulting new/merged segments
        let mut created = Vec::with_capacity(final_new_segments.len());
        for (sa, sb) in final_new_segments {
            let mut w = template.clone();
            w.a = sa;
            w.b = sb;
            w.generated_by_floor = None;
            created.push(tx.insert(layer, level_bit, EntityPayload::Wall(w)));
        }
        created
    });

    WallOpResult {
        resulting_walls,
        split_existing,
        merged_count,
    }
}

/// Splits the nearest editable wall segment at `world_pt` (within `tolerance`) into two clean
/// segments inside ONE atomic MVCC transaction.
pub fn split_wall_at_point(
    arena: &mut MvccArena<EntityPayload>,
    scene: &SceneDocument,
    level: LevelId,
    world_pt: Vec2,
    tolerance: f32,
) -> Option<(EntityId, EntityId)> {
    let mut best: Option<(f32, VersionedRecord<EntityPayload>, Vec2)> = None;
    for rec in arena.active_on_level(level.bit()) {
        if !scene.is_layer_editable(rec.layer_id, level) {
            continue;
        }
        if let EntityPayload::Wall(w) = &rec.payload {
            let len = w.a.distance(w.b);
            if len < 16.0 {
                continue;
            }
            let proj = project_point_on_segment(world_pt, w.a, w.b);
            if proj.distance <= tolerance
                && proj.t * len >= 6.0
                && (1.0 - proj.t) * len >= 6.0
                && best.as_ref().is_none_or(|(bd, _, _)| proj.distance < *bd)
            {
                best = Some((proj.distance, rec.clone(), proj.point));
            }
        }
    }

    let (_, rec, split_pt) = best?;
    let EntityPayload::Wall(orig) = rec.payload else {
        return None;
    };

    let pair = arena.transaction(|tx| {
        let _ = tx.delete(rec.id);
        let mut w1 = orig.clone();
        w1.b = split_pt;
        w1.generated_by_floor = None;
        let mut w2 = orig;
        w2.a = split_pt;
        w2.generated_by_floor = None;
        let id1 = tx.insert(rec.layer_id, rec.levels_mask, EntityPayload::Wall(w1));
        let id2 = tx.insert(rec.layer_id, rec.levels_mask, EntityPayload::Wall(w2));
        (id1, id2)
    });
    Some(pair)
}

/// Computes the live placement preview for `PortalTool` (angular wall-snapped or freestanding).
#[must_use]
pub fn compute_portal_preview(
    arena: &MvccArena<EntityPayload>,
    scene: &SceneDocument,
    level: LevelId,
    cursor: Vec2,
    cfg: &PortalToolConfig,
    snap_radius: f32,
) -> PortalPreview {
    if cfg.snap_to_wall {
        let wall_records: Vec<VersionedRecord<EntityPayload>> = arena
            .active_on_level(level.bit())
            .filter(|r| scene.is_layer_editable(r.layer_id, level))
            .filter(|r| matches!(r.payload, EntityPayload::Wall(_)))
            .cloned()
            .collect();

        let wall_segs: Vec<(Vec2, Vec2)> = wall_records
            .iter()
            .filter_map(|r| match &r.payload {
                EntityPayload::Wall(w) => Some((w.a, w.b)),
                _ => None,
            })
            .collect();

        if let Some(snap) = snap_portal_to_walls(cursor, cfg.width, snap_radius, &wall_segs)
            && let Some(rec) = wall_records.get(snap.wall_index).cloned()
        {
            return PortalPreview::Snapped {
                wall_id: rec.id,
                wall_rec: rec,
                snap,
            };
        }
    }

    let rad = cfg.freestanding_angle_deg.to_radians();
    let dir = Vec2::new(rad.cos(), rad.sin());
    let half = cfg.width.max(16.0) * 0.5;
    PortalPreview::Freestanding {
        a: cursor - dir * half,
        b: cursor + dir * half,
    }
}

/// Commits a wall-snapped (with automatic host wall carving) or freestanding portal
/// in ONE atomic MVCC transaction.
pub fn place_portal_atomic(
    arena: &mut MvccArena<EntityPayload>,
    level: LevelId,
    layer: LayerId,
    preview: &PortalPreview,
    kind: PortalKind,
    state: DoorState,
) -> EntityId {
    let level_bit = level.bit();
    arena.transaction(|tx| match preview {
        PortalPreview::Snapped {
            wall_id,
            wall_rec,
            snap,
        } => {
            if let EntityPayload::Wall(orig) = &wall_rec.payload {
                let _ = tx.delete(*wall_id);
                for &(ra, rb) in &snap.wall_remainders {
                    let mut piece = orig.clone();
                    piece.a = ra;
                    piece.b = rb;
                    piece.generated_by_floor = None;
                    tx.insert(
                        wall_rec.layer_id,
                        wall_rec.levels_mask,
                        EntityPayload::Wall(piece),
                    );
                }
            }
            tx.insert(
                layer,
                level_bit,
                EntityPayload::Portal(PortalEntity {
                    a: snap.portal_a,
                    b: snap.portal_b,
                    state,
                    asset: None,
                    kind,
                    freestanding: false,
                }),
            )
        }
        PortalPreview::Freestanding { a, b } => tx.insert(
            layer,
            level_bit,
            EntityPayload::Portal(PortalEntity {
                a: *a,
                b: *b,
                state,
                asset: None,
                kind,
                freestanding: true,
            }),
        ),
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use core_schema::SceneId;

    #[test]
    fn floor_shape_union_and_subtract_regenerate_perimeter_walls_atomically() {
        let scene = SceneDocument::new_tactical(SceneId(1), "Dungeon", 1024, 1024);
        let mut arena = MvccArena::new();
        let floor_layer = LayerId(2);
        let wall_layer = LayerId(3);
        let color = ColorRgba::new(0.25, 0.25, 0.30, 1.0);

        let mut cfg = FloorToolConfig {
            mode: FloorBoolMode::Union,
            auto_walls: true,
            color,
            ..FloorToolConfig::default()
        };

        // 1. Place first rectangular room with auto perimeter walls
        let r1 = make_floor_rect(Vec2::new(100.0, 100.0), Vec2::new(300.0, 300.0), false)
            .expect("valid rect");
        let res1 = apply_floor_boolean_op(
            &mut arena,
            &scene,
            LevelId(0),
            (floor_layer, wall_layer),
            r1,
            &cfg,
        );
        assert_eq!(res1.created_floors.len(), 1);
        assert_eq!(res1.created_walls.len(), 4);

        // 2. Union an overlapping corridor -> merges into 1 L-shape with 8 perimeter walls (old 4 deleted)
        let r2 = make_floor_rect(Vec2::new(200.0, 200.0), Vec2::new(450.0, 350.0), false)
            .expect("valid rect");
        let res2 = apply_floor_boolean_op(
            &mut arena,
            &scene,
            LevelId(0),
            (floor_layer, wall_layer),
            r2,
            &cfg,
        );
        assert_eq!(res2.replaced_floors, 1);
        assert_eq!(res2.created_floors.len(), 1);
        assert_eq!(res2.created_walls.len(), 8); // L/stepped union has 8 edges

        let active_floors: Vec<_> = arena
            .active()
            .filter(|r| matches!(r.payload, EntityPayload::Floor(_)))
            .collect();
        let active_walls: Vec<_> = arena
            .active()
            .filter(|r| matches!(r.payload, EntityPayload::Wall(_)))
            .collect();
        assert_eq!(active_floors.len(), 1);
        assert_eq!(active_walls.len(), 8);

        // 3. Subtract an interior courtyard hole -> 1 floor with 1 hole + 4 additional hole walls
        let hole = make_floor_rect(Vec2::new(140.0, 140.0), Vec2::new(220.0, 220.0), false)
            .expect("valid hole");
        cfg.mode = FloorBoolMode::Subtract;
        let res3 = apply_floor_boolean_op(
            &mut arena,
            &scene,
            LevelId(0),
            (floor_layer, wall_layer),
            hole,
            &cfg,
        );
        assert_eq!(res3.created_floors.len(), 1);
        if let Some(rec) = arena.get(res3.created_floors[0])
            && let EntityPayload::Floor(fl) = &rec.payload
        {
            assert_eq!(fl.polygon.holes.len(), 1);
        } else {
            panic!("expected carved floor entity");
        }

        // Single undo restores the pre-subtract L-shape & its 8 walls cleanly
        assert!(arena.undo());
        assert_eq!(
            arena
                .active()
                .filter(|r| matches!(r.payload, EntityPayload::Wall(_)))
                .count(),
            8
        );
    }

    #[test]
    fn wall_tool_auto_merges_collinear_and_splits_crossings() {
        let scene = SceneDocument::new_tactical(SceneId(1), "Walls", 1024, 1024);
        let mut arena = MvccArena::new();
        let layer = LayerId(3);
        let cfg = WallToolConfig::default();

        // Insert horizontal wall 0..200
        let r1 = insert_wall_with_topology(
            &mut arena,
            &scene,
            LevelId(0),
            layer,
            (Vec2::new(0.0, 100.0), Vec2::new(200.0, 100.0)),
            &cfg,
        );
        assert_eq!(r1.resulting_walls.len(), 1);

        // Extend collinearly 200..400 -> auto-merges into 1 single wall 0..400!
        let r2 = insert_wall_with_topology(
            &mut arena,
            &scene,
            LevelId(0),
            layer,
            (Vec2::new(200.0, 100.0), Vec2::new(400.0, 100.0)),
            &cfg,
        );
        assert_eq!(r2.merged_count, 1);
        assert_eq!(arena.active().count(), 1);
        if let Some(EntityPayload::Wall(w)) = arena.active().next().map(|r| &r.payload) {
            assert!((w.a.distance(w.b) - 400.0).abs() < 1e-2);
        } else {
            panic!("expected single merged wall");
        }

        // Draw crossing vertical wall at x=200 (0..200) -> splits both into 4 clean segments!
        let r3 = insert_wall_with_topology(
            &mut arena,
            &scene,
            LevelId(0),
            layer,
            (Vec2::new(200.0, 0.0), Vec2::new(200.0, 200.0)),
            &cfg,
        );
        assert_eq!(r3.split_existing, 1);
        assert_eq!(r3.resulting_walls.len(), 2);
        assert_eq!(arena.active().count(), 4);

        // Explicit click split on one of the 4 walls -> 5 walls
        let split_res =
            split_wall_at_point(&mut arena, &scene, LevelId(0), Vec2::new(100.0, 100.0), 8.0);
        assert!(split_res.is_some());
        assert_eq!(arena.active().count(), 5);
    }

    #[test]
    fn portal_tool_snaps_carves_wall_and_supports_freestanding() {
        let scene = SceneDocument::new_tactical(SceneId(1), "Portals", 1024, 1024);
        let mut arena = MvccArena::new();
        let layer = LayerId(3);
        let cfg = PortalToolConfig::default();

        arena.insert(
            layer,
            LevelId(0).bit(),
            EntityPayload::Wall(WallEntity::new_solid(
                Vec2::new(100.0, 200.0),
                Vec2::new(500.0, 200.0),
            )),
            true,
        );

        // Hover near center of wall -> snaps angularly and carves 2 wall remainders + 1 portal
        let preview = compute_portal_preview(
            &arena,
            &scene,
            LevelId(0),
            Vec2::new(300.0, 205.0),
            &cfg,
            24.0,
        );
        assert!(matches!(preview, PortalPreview::Snapped { .. }));

        let pid = place_portal_atomic(
            &mut arena,
            LevelId(0),
            layer,
            &preview,
            PortalKind::Door,
            DoorState::Closed,
        );
        let walls_count = arena
            .active()
            .filter(|r| matches!(r.payload, EntityPayload::Wall(_)))
            .count();
        assert_eq!(walls_count, 2);
        assert!(matches!(
            arena.get(pid).map(|r| &r.payload),
            Some(EntityPayload::Portal(p)) if !p.freestanding
        ));

        // Single undo restores the uncut original wall and removes the portal
        assert!(arena.undo());
        assert_eq!(
            arena
                .active()
                .filter(|r| matches!(r.payload, EntityPayload::Wall(_)))
                .count(),
            1
        );
        assert!(arena.get(pid).is_none());

        // Hover far away from walls -> freestanding portal
        let free_preview = compute_portal_preview(
            &arena,
            &scene,
            LevelId(0),
            Vec2::new(300.0, 600.0),
            &cfg,
            24.0,
        );
        assert!(matches!(free_preview, PortalPreview::Freestanding { .. }));
        let free_pid = place_portal_atomic(
            &mut arena,
            LevelId(0),
            layer,
            &free_preview,
            PortalKind::Window,
            DoorState::Closed,
        );
        assert!(matches!(
            arena.get(free_pid).map(|r| &r.payload),
            Some(EntityPayload::Portal(p)) if p.freestanding && p.kind == PortalKind::Window
        ));
    }

    #[test]
    fn roof_tool_places_gable_hip_and_dormer_atomically() {
        let mut arena = MvccArena::new();
        let cfg = RoofToolConfig {
            style: RoofStyle::Dormer,
            ..RoofToolConfig::default()
        };
        let roof = build_roof_entity(Vec2::new(100.0, 100.0), Vec2::new(420.0, 280.0), &cfg)
            .expect("valid roof");
        let rid = place_roof_atomic(&mut arena, LevelId(0), LayerId(3), roof);
        assert!(matches!(
            arena.get(rid).map(|r| &r.payload),
            Some(EntityPayload::Roof(r)) if r.style == RoofStyle::Dormer
        ));
        assert!(arena.undo());
        assert!(arena.get(rid).is_none());
    }
}
