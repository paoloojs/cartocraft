//! O(1) Generational MVCC Entity Arena supporting atomic transactions, branching undo/redo,
//! and unlimited named snapshots.

use core_schema::{EntityId, GenId, LayerId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

/// Errors returned by history operations.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum HistoryError {
    /// Attempted to update or delete an entity that does not exist at the current generation.
    #[error("entity {0:?} is not active at generation {1}")]
    EntityNotActive(EntityId, GenId),
    /// Requested snapshot name was not found.
    #[error("snapshot '{0}' does not exist")]
    SnapshotNotFound(String),
}

/// A single immutable version of an entity active over `[born_gen, del_gen)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VersionedRecord<T> {
    /// Stable logical entity identifier.
    pub id: EntityId,
    /// Owning compositing layer identifier.
    pub layer_id: LayerId,
    /// Bitmask of vertical levels on which this entity appears.
    pub levels_mask: u64,
    /// Generation at which this record became visible.
    pub born_gen: GenId,
    /// Generation at which this record was replaced or deleted (`GenId::MAX` while live).
    pub del_gen: GenId,
    /// Immutable payload for this version.
    pub payload: T,
}

impl<T> VersionedRecord<T> {
    /// Returns `true` if this record is visible at `generation`.
    #[must_use]
    pub const fn is_alive_at(&self, generation: GenId) -> bool {
        self.born_gen <= generation && generation < self.del_gen
    }
}

/// Named bookmark pointing to a captured generation or full state snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NamedSnapshot<T> {
    /// Human-readable snapshot name.
    pub name: String,
    /// Generation at which the snapshot was captured.
    pub generation: GenId,
    /// Frozen list of active records (survives future redo-branch truncation).
    pub records: Vec<VersionedRecord<T>>,
}

/// Generational MVCC arena guaranteeing O(1) undo/redo for vector scene entities.
#[derive(Debug, Clone)]
pub struct MvccArena<T> {
    cur_gen: GenId,
    max_gen: GenId,
    next_id: u64,
    records: Vec<VersionedRecord<T>>,
    snapshots: HashMap<String, NamedSnapshot<T>>,
}

impl<T> Default for MvccArena<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> MvccArena<T> {
    /// Creates an empty MVCC arena starting at generation `0`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            cur_gen: 0,
            max_gen: 0,
            next_id: 1,
            records: Vec::new(),
            snapshots: HashMap::new(),
        }
    }

    /// Returns the current active generation.
    #[must_use]
    pub const fn current_generation(&self) -> GenId {
        self.cur_gen
    }

    /// Returns the highest reachable redo generation.
    #[must_use]
    pub const fn max_generation(&self) -> GenId {
        self.max_gen
    }

    /// Returns `true` if at least one step can be undone.
    #[must_use]
    pub const fn can_undo(&self) -> bool {
        self.cur_gen > 0
    }

    /// Returns `true` if at least one undone step can be redone.
    #[must_use]
    pub const fn can_redo(&self) -> bool {
        self.cur_gen < self.max_gen
    }

    /// Steps backward one generation in O(1) time.
    pub fn undo(&mut self) -> bool {
        if self.cur_gen > 0 {
            self.cur_gen -= 1;
            true
        } else {
            false
        }
    }

    /// Steps forward one generation in O(1) time.
    pub fn redo(&mut self) -> bool {
        if self.cur_gen < self.max_gen {
            self.cur_gen += 1;
            true
        } else {
            false
        }
    }

    /// Iterates over all entities alive at the current generation.
    pub fn active(&self) -> impl Iterator<Item = &VersionedRecord<T>> {
        let g = self.cur_gen;
        self.records.iter().filter(move |r| r.is_alive_at(g))
    }

    /// Iterates over all entities alive at the current generation on `level_bit`.
    pub fn active_on_level(&self, level_bit: u64) -> impl Iterator<Item = &VersionedRecord<T>> {
        let g = self.cur_gen;
        self.records
            .iter()
            .filter(move |r| r.is_alive_at(g) && (r.levels_mask & level_bit) != 0)
    }

    /// Looks up the active record for `id` at the current generation.
    #[must_use]
    pub fn get(&self, id: EntityId) -> Option<&VersionedRecord<T>> {
        let g = self.cur_gen;
        self.records.iter().find(|r| r.id == id && r.is_alive_at(g))
    }

    /// Begins a new generation, pruning any orphaned redo branch beyond `cur_gen`.
    pub fn advance_generation(&mut self) -> GenId {
        if self.cur_gen < self.max_gen {
            let cut = self.cur_gen;
            // Remove records born in the discarded future branch
            self.records.retain(|r| r.born_gen <= cut);
            // Revive records that were only deleted in the discarded future branch
            for rec in &mut self.records {
                if rec.del_gen > cut && rec.del_gen != GenId::MAX {
                    rec.del_gen = GenId::MAX;
                }
            }
            self.max_gen = cut;
        }
        self.cur_gen = self.cur_gen.saturating_add(1);
        self.max_gen = self.cur_gen;
        self.cur_gen
    }

    /// Inserts a new entity in the current transaction generation (advancing generation automatically if `new_tx`).
    pub fn insert(
        &mut self,
        layer_id: LayerId,
        levels_mask: u64,
        payload: T,
        new_tx: bool,
    ) -> EntityId {
        let gen_id = if new_tx {
            self.advance_generation()
        } else {
            self.cur_gen
        };
        let id = EntityId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        self.records.push(VersionedRecord {
            id,
            layer_id,
            levels_mask,
            born_gen: gen_id,
            del_gen: GenId::MAX,
            payload,
        });
        id
    }

    /// Replaces an active entity's payload/layer/levels as a new MVCC version.
    ///
    /// # Errors
    /// Returns [`HistoryError::EntityNotActive`] if `id` is not alive at the current generation.
    pub fn update(
        &mut self,
        id: EntityId,
        layer_id: LayerId,
        levels_mask: u64,
        payload: T,
        new_tx: bool,
    ) -> Result<(), HistoryError> {
        let prev_gen = self.cur_gen;
        let exists = self
            .records
            .iter()
            .any(|r| r.id == id && r.is_alive_at(prev_gen));
        if !exists {
            return Err(HistoryError::EntityNotActive(id, prev_gen));
        }

        let gen_id = if new_tx {
            self.advance_generation()
        } else {
            self.cur_gen
        };

        for rec in &mut self.records {
            if rec.id == id && rec.is_alive_at(prev_gen) {
                rec.del_gen = gen_id;
            }
        }
        self.records.push(VersionedRecord {
            id,
            layer_id,
            levels_mask,
            born_gen: gen_id,
            del_gen: GenId::MAX,
            payload,
        });
        Ok(())
    }

    /// Soft-deletes an active entity by stamping its `del_gen`.
    ///
    /// # Errors
    /// Returns [`HistoryError::EntityNotActive`] if `id` is not alive at the current generation.
    pub fn delete(&mut self, id: EntityId, new_tx: bool) -> Result<(), HistoryError> {
        let prev_gen = self.cur_gen;
        let exists = self
            .records
            .iter()
            .any(|r| r.id == id && r.is_alive_at(prev_gen));
        if !exists {
            return Err(HistoryError::EntityNotActive(id, prev_gen));
        }

        let gen_id = if new_tx {
            self.advance_generation()
        } else {
            self.cur_gen
        };

        for rec in &mut self.records {
            if rec.id == id && rec.is_alive_at(prev_gen) {
                rec.del_gen = gen_id;
            }
        }
        Ok(())
    }

    /// Lists all named snapshot keys currently stored.
    pub fn snapshot_names(&self) -> impl Iterator<Item = &str> {
        self.snapshots.keys().map(String::as_str)
    }
}

impl<T: Clone> MvccArena<T> {
    /// Captures an immutable named snapshot of all currently active entities.
    pub fn create_snapshot(&mut self, name: impl Into<String>) {
        let key = name.into();
        let records = self.active().cloned().collect();
        self.snapshots.insert(
            key.clone(),
            NamedSnapshot {
                name: key,
                generation: self.cur_gen,
                records,
            },
        );
    }

    /// Restores a previously saved named snapshot as a new undoable generation.
    ///
    /// # Errors
    /// Returns [`HistoryError::SnapshotNotFound`] if no snapshot with `name` exists.
    pub fn restore_snapshot(&mut self, name: &str) -> Result<(), HistoryError> {
        let snap = self
            .snapshots
            .get(name)
            .cloned()
            .ok_or_else(|| HistoryError::SnapshotNotFound(name.to_string()))?;

        let prev_gen = self.cur_gen;
        let new_gen = self.advance_generation();
        for rec in &mut self.records {
            if rec.is_alive_at(prev_gen) {
                rec.del_gen = new_gen;
            }
        }
        for mut rec in snap.records {
            rec.born_gen = new_gen;
            rec.del_gen = GenId::MAX;
            self.records.push(rec);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn mvcc_insert_update_delete_undo_redo_and_snapshot() {
        let mut arena = MvccArena::new();
        let id = arena.insert(LayerId(1), 1, "wall-v1".to_string(), true);
        arena.create_snapshot("initial");

        arena
            .update(id, LayerId(1), 1, "wall-v2".to_string(), true)
            .expect("active");
        assert_eq!(arena.get(id).map(|r| r.payload.as_str()), Some("wall-v2"));

        arena.delete(id, true).expect("active");
        assert!(arena.get(id).is_none());

        assert!(arena.undo());
        assert_eq!(arena.get(id).map(|r| r.payload.as_str()), Some("wall-v2"));

        assert!(arena.undo());
        assert_eq!(arena.get(id).map(|r| r.payload.as_str()), Some("wall-v1"));

        // Branching edit discards redo future cleanly
        arena
            .update(id, LayerId(2), 0b11, "wall-branch".to_string(), true)
            .expect("active");
        assert!(!arena.can_redo());
        assert_eq!(
            arena.get(id).map(|r| r.payload.as_str()),
            Some("wall-branch")
        );

        // Snapshot restore is itself undoable
        arena.restore_snapshot("initial").expect("snapshot exists");
        assert_eq!(arena.get(id).map(|r| r.payload.as_str()), Some("wall-v1"));
        assert!(arena.undo());
        assert_eq!(
            arena.get(id).map(|r| r.payload.as_str()),
            Some("wall-branch")
        );
    }

    proptest! {
        #[test]
        fn mvcc_matches_naive_vec_reference_model(
            ops in prop::collection::vec((0u8..5u8, 0u32..50u32), 1..150)
        ) {
            let mut arena: MvccArena<u32> = MvccArena::new();
            let mut ref_history: Vec<HashMap<EntityId, u32>> = vec![HashMap::new()];
            let mut ref_cursor: usize = 0;

            for (op, val) in ops {
                match op {
                    0 => {
                        let id = arena.insert(LayerId(1), 1, val, true);
                        ref_history.truncate(ref_cursor + 1);
                        let mut next = ref_history[ref_cursor].clone();
                        next.insert(id, val);
                        ref_history.push(next);
                        ref_cursor += 1;
                    }
                    1 => {
                        if let Some((&id, _)) = ref_history[ref_cursor].iter().next() {
                            arena.update(id, LayerId(1), 1, val, true).expect("active");
                            ref_history.truncate(ref_cursor + 1);
                            let mut next = ref_history[ref_cursor].clone();
                            next.insert(id, val);
                            ref_history.push(next);
                            ref_cursor += 1;
                        }
                    }
                    2 => {
                        if let Some((&id, _)) = ref_history[ref_cursor].iter().next() {
                            arena.delete(id, true).expect("active");
                            ref_history.truncate(ref_cursor + 1);
                            let mut next = ref_history[ref_cursor].clone();
                            next.remove(&id);
                            ref_history.push(next);
                            ref_cursor += 1;
                        }
                    }
                    3 => {
                        let undone = arena.undo();
                        if ref_cursor > 0 {
                            prop_assert!(undone);
                            ref_cursor -= 1;
                        } else {
                            prop_assert!(!undone);
                        }
                    }
                    _ => {
                        let redone = arena.redo();
                        if ref_cursor + 1 < ref_history.len() {
                            prop_assert!(redone);
                            ref_cursor += 1;
                        } else {
                            prop_assert!(!redone);
                        }
                    }
                }

                let actual: HashMap<EntityId, u32> = arena
                    .active()
                    .map(|r| (r.id, r.payload))
                    .collect();
                prop_assert_eq!(actual, ref_history[ref_cursor].clone());
            }
        }
    }
}
