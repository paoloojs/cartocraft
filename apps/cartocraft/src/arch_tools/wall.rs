//! `WallTool`: endpoint/grid snapping, collinear auto-merge, and crossing/click segment split.

use core_geom::{
    SenseBlock, WallDirection, project_point_on_segment, segment_intersection, snap_to_grid_point,
    split_segment_at_params, try_merge_collinear_segments,
};
use core_history::{MvccArena, VersionedRecord};
use core_schema::{EntityId, EntityPayload, LayerId, LevelId, SceneDocument, WallEntity};
use glam::Vec2;
use std::collections::{HashMap, HashSet};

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
