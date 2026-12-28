//! Selection state, group resolution (*Enter Group*), TransformBox gizmo math,
//! JSON clipboard copy/paste/duplicate, and atomic MVCC editing operations.

use core_history::{MvccArena, VersionedRecord};
use core_math::Aabb2;
use core_schema::{
    ClipboardBundle, ClipboardEntry, ClipboardGroup, EntityId, EntityPayload, GroupEntity, LayerId,
    LevelId, SceneDocument,
};
use glam::Vec2;
use std::collections::{HashMap, HashSet};

/// Corner handle of the interactive `TransformBox`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleCorner {
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
}

impl ScaleCorner {
    /// All four box corners in clockwise order.
    pub const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomRight,
        Self::BottomLeft,
    ];

    /// World position of this corner on `bounds`.
    #[must_use]
    pub const fn position(self, bounds: Aabb2) -> Vec2 {
        match self {
            Self::TopLeft => bounds.min,
            Self::TopRight => Vec2::new(bounds.max.x, bounds.min.y),
            Self::BottomRight => bounds.max,
            Self::BottomLeft => Vec2::new(bounds.min.x, bounds.max.y),
        }
    }

    /// Fixed anchor pivot opposite this corner on `bounds`.
    #[must_use]
    pub const fn opposite_pivot(self, bounds: Aabb2) -> Vec2 {
        match self {
            Self::TopLeft => bounds.max,
            Self::TopRight => Vec2::new(bounds.min.x, bounds.max.y),
            Self::BottomRight => bounds.min,
            Self::BottomLeft => Vec2::new(bounds.max.x, bounds.min.y),
        }
    }
}

/// Active pointer drag gesture inside `SelectTool`.
#[derive(Debug, Clone)]
pub enum ActiveDrag {
    /// Marquee rectangular box selection.
    BoxSelect {
        start: Vec2,
        current: Vec2,
        additive: bool,
    },
    /// Translating all selected leaf entities live in a staged MVCC transaction.
    Translate {
        start_world: Vec2,
        initial: Vec<VersionedRecord<EntityPayload>>,
    },
    /// Scaling selected leaf entities around the opposite corner pivot.
    Scale {
        pivot: Vec2,
        start_span: Vec2,
        initial: Vec<VersionedRecord<EntityPayload>>,
    },
    /// Rotating selected leaf entities around the selection center.
    Rotate {
        pivot: Vec2,
        start_angle: f32,
        initial: Vec<VersionedRecord<EntityPayload>>,
    },
    /// Dragging a single editable vertex handle of a wall, portal, floor, or path.
    Vertex {
        entity_id: EntityId,
        vertex_index: usize,
        initial: VersionedRecord<EntityPayload>,
    },
}

/// Tracks active selection, *Enter Group* focus stack, drag gestures, and internal JSON clipboard.
#[derive(Debug, Default)]
pub struct SelectionState {
    /// Selected entity IDs at the current group-stack scope.
    pub selected: Vec<EntityId>,
    /// Nested *Enter Group* focus stack (empty = scene root).
    pub group_stack: Vec<EntityId>,
    /// Active drag operation, if any.
    pub drag: Option<ActiveDrag>,
    /// Serialized JSON clipboard buffer (works identically on Native and WASM).
    pub clipboard_json: Option<String>,
    /// Incremental paste counter to stagger repeated pastes cleanly.
    pub paste_counter: u32,
}

impl SelectionState {
    /// Removes stale IDs from selection and group stack (e.g., after Undo/Redo/Delete).
    pub fn prune_stale(&mut self, arena: &MvccArena<EntityPayload>, level: LevelId) {
        let level_bit = level.bit();
        self.group_stack.retain(|&gid| {
            arena
                .get(gid)
                .is_some_and(|r| matches!(r.payload, EntityPayload::Group(_)))
        });
        self.selected.retain(|&id| {
            arena
                .get(id)
                .is_some_and(|r| (r.levels_mask & level_bit) != 0)
        });
    }

    /// Selects a single entity (replacing or toggling if `additive`).
    pub fn select_single(&mut self, id: EntityId, additive: bool) {
        if additive {
            if let Some(pos) = self.selected.iter().position(|&x| x == id) {
                self.selected.remove(pos);
            } else {
                self.selected.push(id);
            }
        } else {
            self.selected.clear();
            self.selected.push(id);
        }
    }

    /// Clears active selection.
    pub fn clear(&mut self) {
        self.selected.clear();
    }

    /// Enters a `Group` container for direct member editing.
    pub fn enter_group(&mut self, group_id: EntityId) {
        if !self.group_stack.contains(&group_id) {
            self.group_stack.push(group_id);
        }
        self.selected.clear();
    }

    /// Exits the innermost active group focus level; returns `true` if exited.
    pub fn exit_group(&mut self) -> bool {
        if let Some(exited) = self.group_stack.pop() {
            self.selected = vec![exited];
            true
        } else {
            false
        }
    }
}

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

/// Expands a list of selected IDs (which may include nested groups) into unique active leaf IDs.
#[must_use]
pub fn expand_leaves(arena: &MvccArena<EntityPayload>, ids: &[EntityId]) -> Vec<EntityId> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut stack: Vec<EntityId> = ids.iter().rev().copied().collect();

    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(rec) = arena.get(id) else {
            continue;
        };
        if let EntityPayload::Group(g) = &rec.payload {
            for &member in g.members.iter().rev() {
                stack.push(member);
            }
        } else {
            out.push(id);
        }
    }
    out
}

/// Expands selected IDs to every ID that must be deleted (both groups and their descendants).
#[must_use]
pub fn expand_all_including_groups(
    arena: &MvccArena<EntityPayload>,
    ids: &[EntityId],
) -> Vec<EntityId> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut stack: Vec<EntityId> = ids.iter().rev().copied().collect();

    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(rec) = arena.get(id) else {
            continue;
        };
        out.push(id);
        if let EntityPayload::Group(g) = &rec.payload {
            for &member in g.members.iter().rev() {
                stack.push(member);
            }
        }
    }
    out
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

/// Captures the current selection (preserving top-level groups) into a [`ClipboardBundle`].
#[must_use]
pub fn build_clipboard_bundle(
    arena: &MvccArena<EntityPayload>,
    selected: &[EntityId],
) -> ClipboardBundle {
    let mut entries = Vec::new();
    let mut groups = Vec::new();
    let mut leaf_to_idx: HashMap<EntityId, usize> = HashMap::new();

    let mut push_leaf = |leaf_id: EntityId| -> Option<usize> {
        if let Some(&idx) = leaf_to_idx.get(&leaf_id) {
            return Some(idx);
        }
        let rec = arena.get(leaf_id)?;
        if matches!(rec.payload, EntityPayload::Group(_)) {
            return None;
        }
        let idx = entries.len();
        entries.push(ClipboardEntry {
            layer_id: rec.layer_id,
            levels_mask: rec.levels_mask,
            payload: rec.payload.clone(),
        });
        leaf_to_idx.insert(leaf_id, idx);
        Some(idx)
    };

    for &id in selected {
        let Some(rec) = arena.get(id) else {
            continue;
        };
        if let EntityPayload::Group(g) = &rec.payload {
            let leaves = expand_leaves(arena, &[id]);
            let mut member_indices = Vec::new();
            for leaf_id in leaves {
                if let Some(idx) = push_leaf(leaf_id) {
                    member_indices.push(idx);
                }
            }
            if !member_indices.is_empty() {
                groups.push(ClipboardGroup {
                    name: g.name.clone(),
                    layer_id: rec.layer_id,
                    levels_mask: rec.levels_mask,
                    member_indices,
                });
            }
        } else {
            let _ = push_leaf(id);
        }
    }

    ClipboardBundle::new(entries, groups)
}

/// Pastes a [`ClipboardBundle`] with `offset` onto `target_level` in ONE atomic MVCC transaction.
///
/// Returns the newly inserted top-level entity/group IDs.
pub fn paste_clipboard_bundle(
    arena: &mut MvccArena<EntityPayload>,
    bundle: &ClipboardBundle,
    offset: Vec2,
    target_level: LevelId,
) -> Vec<EntityId> {
    if bundle.entries.is_empty() {
        return Vec::new();
    }
    let level_bit = target_level.bit();
    arena.transaction(|tx| {
        let mut new_leaf_ids = Vec::with_capacity(bundle.entries.len());
        for entry in &bundle.entries {
            let mut payload = entry.payload.clone();
            payload.translate(offset);
            let id = tx.insert(entry.layer_id, level_bit, payload);
            new_leaf_ids.push(id);
        }

        let mut grouped_indices = HashSet::new();
        let mut top_level = Vec::new();
        for grp in &bundle.groups {
            let mut members = Vec::new();
            for &idx in &grp.member_indices {
                if let Some(&nid) = new_leaf_ids.get(idx) {
                    members.push(nid);
                    grouped_indices.insert(idx);
                }
            }
            if !members.is_empty() {
                let gid = tx.insert(
                    grp.layer_id,
                    level_bit,
                    EntityPayload::Group(GroupEntity {
                        name: grp.name.clone(),
                        members,
                    }),
                );
                top_level.push(gid);
            }
        }

        for (idx, &nid) in new_leaf_ids.iter().enumerate() {
            if !grouped_indices.contains(&idx) {
                top_level.push(nid);
            }
        }
        top_level
    })
}

/// Groups 2 or more selected entities into a new [`GroupEntity`] in one atomic MVCC transaction.
pub fn group_selection(
    arena: &mut MvccArena<EntityPayload>,
    selected: &[EntityId],
    layer_id: LayerId,
    level_bit: u64,
    group_name: impl Into<String>,
) -> Option<EntityId> {
    if selected.len() < 2 {
        return None;
    }
    let members: Vec<EntityId> = selected
        .iter()
        .copied()
        .filter(|&id| arena.get(id).is_some())
        .collect();
    if members.len() < 2 {
        return None;
    }
    let name = group_name.into();
    let gid = arena.transaction(|tx| {
        tx.insert(
            layer_id,
            level_bit,
            EntityPayload::Group(GroupEntity { name, members }),
        )
    });
    Some(gid)
}

/// Ungroups any selected [`GroupEntity`] containers in one atomic MVCC transaction, returning unpacked member IDs.
pub fn ungroup_selection(
    arena: &mut MvccArena<EntityPayload>,
    selected: &[EntityId],
) -> Vec<EntityId> {
    let mut to_dissolve: Vec<(EntityId, Vec<EntityId>)> = Vec::new();
    let mut kept = Vec::new();

    for &id in selected {
        if let Some(rec) = arena.get(id) {
            if let EntityPayload::Group(g) = &rec.payload {
                to_dissolve.push((id, g.members.clone()));
            } else {
                kept.push(id);
            }
        }
    }
    if to_dissolve.is_empty() {
        return kept;
    }

    arena.transaction(|tx| {
        for (gid, members) in to_dissolve {
            let _ = tx.delete(gid);
            for m in members {
                if tx.get(m).is_some() {
                    kept.push(m);
                }
            }
        }
    });
    kept
}

/// Deletes all selected entities (including group members) in one atomic MVCC transaction.
pub fn delete_selection(arena: &mut MvccArena<EntityPayload>, selected: &[EntityId]) -> usize {
    let all_ids = expand_all_including_groups(arena, selected);
    if all_ids.is_empty() {
        return 0;
    }
    let parent_map = build_parent_group_map(arena);
    let delete_set: HashSet<EntityId> = all_ids.iter().copied().collect();

    // Identify parent groups outside delete_set whose member lists should drop deleted children
    let mut affected_parents: HashSet<EntityId> = HashSet::new();
    for &id in &all_ids {
        if let Some(&parent_id) = parent_map.get(&id)
            && !delete_set.contains(&parent_id)
        {
            affected_parents.insert(parent_id);
        }
    }

    arena.transaction(|tx| {
        for parent_id in affected_parents {
            if let Some(rec) = tx.get(parent_id).cloned()
                && let EntityPayload::Group(mut g) = rec.payload
            {
                g.members.retain(|m| !delete_set.contains(m));
                if g.members.is_empty() {
                    let _ = tx.delete(parent_id);
                } else {
                    let _ = tx.update(
                        parent_id,
                        rec.layer_id,
                        rec.levels_mask,
                        EntityPayload::Group(g),
                    );
                }
            }
        }
        let mut count = 0usize;
        for id in all_ids {
            if tx.delete(id).is_ok() {
                count += 1;
            }
        }
        count
    })
}

/// Mirrors all selected leaf entities horizontally or vertically around their combined center in one atomic transaction.
pub fn flip_selection(
    arena: &mut MvccArena<EntityPayload>,
    selected: &[EntityId],
    horizontal: bool,
) -> bool {
    let Some(bounds) = selection_bounds(arena, selected) else {
        return false;
    };
    let center = bounds.center();
    let leaves = expand_leaves(arena, selected);
    if leaves.is_empty() {
        return false;
    }
    let snapshots: Vec<VersionedRecord<EntityPayload>> = leaves
        .iter()
        .filter_map(|&id| arena.get(id).cloned())
        .collect();

    arena.transaction(|tx| {
        for rec in snapshots {
            let mut payload = rec.payload;
            if horizontal {
                payload.flip_horizontal(center.x);
            } else {
                payload.flip_vertical(center.y);
            }
            let _ = tx.update(rec.id, rec.layer_id, rec.levels_mask, payload);
        }
    });
    true
}

/// World-space position of the rotation handle stem above `bounds`.
#[must_use]
pub fn rotate_handle_pos(bounds: Aabb2, zoom: f32) -> Vec2 {
    let stem = 28.0 / zoom.max(0.25);
    Vec2::new(bounds.center().x, bounds.min.y - stem)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_geom::{SenseBlock, WallDirection};
    use core_schema::WallEntity;

    #[test]
    fn group_copy_paste_ungroup_and_delete_are_atomic_and_undoable() {
        let mut arena = MvccArena::new();
        let w1 = arena.insert(
            LayerId(3),
            1,
            EntityPayload::Wall(WallEntity {
                a: Vec2::new(0.0, 0.0),
                b: Vec2::new(100.0, 0.0),
                sight: SenseBlock::Opaque,
                light: SenseBlock::Opaque,
                sound: SenseBlock::Opaque,
                blocks_move: true,
                direction: WallDirection::Both,
            }),
            true,
        );
        let w2 = arena.insert(
            LayerId(3),
            1,
            EntityPayload::Wall(WallEntity {
                a: Vec2::new(100.0, 0.0),
                b: Vec2::new(100.0, 100.0),
                sight: SenseBlock::Opaque,
                light: SenseBlock::Opaque,
                sound: SenseBlock::Opaque,
                blocks_move: true,
                direction: WallDirection::Both,
            }),
            true,
        );

        let gid = group_selection(&mut arena, &[w1, w2], LayerId(3), 1, "Corner").expect("grouped");
        let bundle = build_clipboard_bundle(&arena, &[gid]);
        assert_eq!(bundle.entries.len(), 2);
        assert_eq!(bundle.groups.len(), 1);

        let pasted = paste_clipboard_bundle(&mut arena, &bundle, Vec2::new(50.0, 50.0), LevelId(0));
        assert_eq!(pasted.len(), 1);
        let pasted_gid = pasted[0];
        assert!(matches!(
            arena.get(pasted_gid).map(|r| &r.payload),
            Some(EntityPayload::Group(_))
        ));

        let deleted = delete_selection(&mut arena, &[pasted_gid]);
        assert_eq!(deleted, 3); // 1 group + 2 wall leaves
        assert!(arena.get(pasted_gid).is_none());

        // Single undo restores the whole deleted group and its 2 walls
        assert!(arena.undo());
        assert!(arena.get(pasted_gid).is_some());

        let unpacked = ungroup_selection(&mut arena, &[gid]);
        assert_eq!(unpacked.len(), 2);
        assert!(arena.get(gid).is_none());
    }
}
