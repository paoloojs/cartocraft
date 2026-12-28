//! Leaf expansion, JSON clipboard copy/paste, grouping/ungrouping, deletion, and mirroring.

use super::hit_test::{build_parent_group_map, selection_bounds};
use core_history::{MvccArena, VersionedRecord};
use core_schema::{
    ClipboardBundle, ClipboardEntry, ClipboardGroup, EntityId, EntityPayload, GroupEntity, LayerId,
    LevelId,
};
use glam::Vec2;
use std::collections::{HashMap, HashSet};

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
