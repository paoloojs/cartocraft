//! Scoped hit-testing, marquee box selection, group scope resolution, and world-space bounds.

use super::ops::expand_leaves;
use core_history::MvccArena;
use core_math::Aabb2;
use core_schema::{EntityId, EntityPayload, LevelId, SceneDocument};
use glam::Vec2;
use std::collections::{HashMap, HashSet};

/// Builds a child -> parent-group map across all active groups in `arena`.
#[must_use]
pub fn build_parent_group_map(arena: &MvccArena<EntityPayload>) -> HashMap<EntityId, EntityId> {
    let mut map = HashMap::new();
    for rec in arena.active() {
        if let EntityPayload::Group(g) = &rec.payload {
            for &member in &g.members {
                map.insert(member, rec.id);
            }
        }
    }
    map
}

/// Resolves a leaf entity up to the selectable entity ID visible inside `group_stack`.
///
/// Returns `None` if the leaf is outside the currently entered group.
#[must_use]
pub fn resolve_to_scope(
    leaf_id: EntityId,
    group_stack: &[EntityId],
    parent_map: &HashMap<EntityId, EntityId>,
) -> Option<EntityId> {
    let mut chain = vec![leaf_id];
    let mut cur = leaf_id;
    let mut guard = 0usize;
    while let Some(&parent) = parent_map.get(&cur) {
        if guard > 64 {
            break;
        }
        chain.push(parent);
        cur = parent;
        guard += 1;
    }
    // chain is [leaf, parent, grandparent, ..., root_entity]
    if let Some(&active_group) = group_stack.last() {
        let pos = chain.iter().position(|&id| id == active_group)?;
        // Direct child of active_group is at pos - 1
        if pos == 0 { None } else { Some(chain[pos - 1]) }
    } else {
        chain.last().copied()
    }
}

/// Computes the combined world-space AABB for any entity or group.
#[must_use]
pub fn entity_bounds(arena: &MvccArena<EntityPayload>, id: EntityId) -> Option<Aabb2> {
    let leaves = expand_leaves(arena, &[id]);
    let mut acc: Option<Aabb2> = None;
    for leaf_id in leaves {
        if let Some(rec) = arena.get(leaf_id)
            && let Some(b) = rec.payload.world_bounds()
        {
            acc = Some(acc.map_or(b, |prev| prev.union(&b)));
        }
    }
    acc
}

/// Computes the combined world-space AABB of the current selection.
#[must_use]
pub fn selection_bounds(arena: &MvccArena<EntityPayload>, selected: &[EntityId]) -> Option<Aabb2> {
    let mut acc: Option<Aabb2> = None;
    for &id in selected {
        if let Some(b) = entity_bounds(arena, id) {
            acc = Some(acc.map_or(b, |prev| prev.union(&b)));
        }
    }
    acc
}

/// Priority rank for overlapping hit-testing (higher = picked first).
const fn hit_priority(payload: &EntityPayload) -> u8 {
    match payload {
        EntityPayload::Token(_) => 50,
        EntityPayload::Light(_) => 45,
        EntityPayload::Portal(_) => 40,
        EntityPayload::Wall(_) => 35,
        EntityPayload::Path(_) | EntityPayload::Stamp(_) | EntityPayload::Label(_) => 30,
        EntityPayload::Roof(_) => 25,
        EntityPayload::Region(_) | EntityPayload::Territory(_) => 20,
        EntityPayload::Floor(_) => 10,
        EntityPayload::Group(_) => 0,
    }
}

/// Finds the topmost editable entity under `world_pt` within `tolerance`, respecting layers & `group_stack`.
#[must_use]
pub fn hit_test_scoped(
    arena: &MvccArena<EntityPayload>,
    scene: &SceneDocument,
    level: LevelId,
    group_stack: &[EntityId],
    world_pt: Vec2,
    tolerance: f32,
) -> Option<EntityId> {
    let parent_map = build_parent_group_map(arena);
    let mut best: Option<(u8, u64, EntityId)> = None;

    for rec in arena.active_on_level(level.bit()) {
        if matches!(rec.payload, EntityPayload::Group(_)) {
            continue;
        }
        if !scene.is_layer_editable(rec.layer_id, level) {
            continue;
        }
        if !rec.payload.hit_test(world_pt, tolerance) {
            continue;
        }
        let Some(scoped_id) = resolve_to_scope(rec.id, group_stack, &parent_map) else {
            continue;
        };
        let prio = hit_priority(&rec.payload);
        let candidate = (prio, rec.id.0, scoped_id);
        if best.is_none_or(|b| (candidate.0, candidate.1) > (b.0, b.1)) {
            best = Some(candidate);
        }
    }

    best.map(|(_, _, id)| id)
}

/// Finds all editable scoped entities whose bounding box intersects `marquee`.
#[must_use]
pub fn box_select_scoped(
    arena: &MvccArena<EntityPayload>,
    scene: &SceneDocument,
    level: LevelId,
    group_stack: &[EntityId],
    marquee: Aabb2,
) -> Vec<EntityId> {
    let parent_map = build_parent_group_map(arena);
    let mut found = Vec::new();
    let mut seen = HashSet::new();

    for rec in arena.active_on_level(level.bit()) {
        if matches!(rec.payload, EntityPayload::Group(_)) {
            continue;
        }
        if !scene.is_layer_editable(rec.layer_id, level) {
            continue;
        }
        let Some(b) = rec.payload.world_bounds() else {
            continue;
        };
        if !b.intersects(&marquee) {
            continue;
        }
        if let Some(scoped_id) = resolve_to_scope(rec.id, group_stack, &parent_map)
            && seen.insert(scoped_id)
        {
            found.push(scoped_id);
        }
    }
    found
}
