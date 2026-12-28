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

    /// Executes an atomic multi-entity mutation batch under a single undoable generation.
    ///
    /// If the closure performs zero mutations, the generation is automatically rolled back
    /// so no empty no-op undo steps accumulate.
    pub fn transaction<R>(&mut self, f: impl FnOnce(&mut MvccTx<'_, T>) -> R) -> R {
        let prev_gen = self.cur_gen;
        let new_gen = self.advance_generation();
        let mut tx = MvccTx {
            arena: self,
            new_gen,
            mutated: false,
        };
        let result = f(&mut tx);
        let mutated = tx.mutated;
        if !mutated {
            self.cur_gen = prev_gen;
            self.max_gen = prev_gen;
        }
        result
    }

    /// Begins a live interactive preview transaction (e.g., dragging/rotating/scaling a selection)
    /// that can be updated at 60 FPS via [`Self::stage_update`] and committed as one single undo step
    /// or rolled back cleanly via [`Self::cancel_staged_transaction`].
    pub fn begin_staged_transaction(&mut self) -> GenId {
        self.advance_generation()
    }

    /// Updates an active entity inside the currently open staged generation (`cur_gen`).
    ///
    /// - If the entity was already modified in `cur_gen`, its current version is replaced in place.
    /// - Otherwise, its previous version (from `cur_gen - 1`) is closed at `cur_gen` and a new
    ///   version is appended with `born_gen = cur_gen`.
    ///
    /// # Errors
    /// Returns [`HistoryError::EntityNotActive`] if `id` is not alive at `cur_gen`.
    pub fn stage_update(
        &mut self,
        id: EntityId,
        layer_id: LayerId,
        levels_mask: u64,
        payload: T,
    ) -> Result<(), HistoryError> {
        let g = self.cur_gen;
        if let Some(rec) = self
            .records
            .iter_mut()
            .find(|r| r.id == id && r.born_gen == g && r.del_gen == GenId::MAX)
        {
            rec.layer_id = layer_id;
            rec.levels_mask = levels_mask;
            rec.payload = payload;
            return Ok(());
        }

        let Some(prev) = self
            .records
            .iter_mut()
            .find(|r| r.id == id && r.is_alive_at(g))
        else {
            return Err(HistoryError::EntityNotActive(id, g));
        };
        prev.del_gen = g;
        self.records.push(VersionedRecord {
            id,
            layer_id,
            levels_mask,
            born_gen: g,
            del_gen: GenId::MAX,
            payload,
        });
        Ok(())
    }

    /// Aborts an open staged transaction, restoring `cur_gen - 1` and removing staged records.
    pub fn cancel_staged_transaction(&mut self) {
        if self.cur_gen == 0 {
            return;
        }
        let target = self.cur_gen - 1;
        self.records.retain(|r| r.born_gen <= target);
        for rec in &mut self.records {
            if rec.del_gen > target && rec.del_gen != GenId::MAX {
                rec.del_gen = GenId::MAX;
            }
        }
        self.cur_gen = target;
        self.max_gen = target;
    }

    /// Lists all named snapshot keys currently stored.
    pub fn snapshot_names(&self) -> impl Iterator<Item = &str> {
        self.snapshots.keys().map(String::as_str)
    }
}

/// Scoped transaction handle bundling multiple [`MvccArena`] mutations into one atomic generation.
pub struct MvccTx<'a, T> {
    arena: &'a mut MvccArena<T>,
    new_gen: GenId,
    mutated: bool,
}

impl<T> MvccTx<'_, T> {
    /// Returns the currently live record for `id` inside this transaction.
    #[must_use]
    pub fn get(&self, id: EntityId) -> Option<&VersionedRecord<T>> {
        self.arena.get(id)
    }

    /// Inserts a new entity into this transaction's generation.
    pub fn insert(&mut self, layer_id: LayerId, levels_mask: u64, payload: T) -> EntityId {
        self.mutated = true;
        let id = EntityId(self.arena.next_id);
        self.arena.next_id = self.arena.next_id.saturating_add(1);
        self.arena.records.push(VersionedRecord {
            id,
            layer_id,
            levels_mask,
            born_gen: self.new_gen,
            del_gen: GenId::MAX,
            payload,
        });
        id
    }

    /// Updates an entity inside this transaction's generation.
    ///
    /// # Errors
    /// Returns [`HistoryError::EntityNotActive`] if `id` is not alive.
    pub fn update(
        &mut self,
        id: EntityId,
        layer_id: LayerId,
        levels_mask: u64,
        payload: T,
    ) -> Result<(), HistoryError> {
        self.arena
            .stage_update(id, layer_id, levels_mask, payload)?;
        self.mutated = true;
        Ok(())
    }

    /// Soft-deletes an entity inside this transaction's generation.
    ///
    /// # Errors
    /// Returns [`HistoryError::EntityNotActive`] if `id` is not alive.
    pub fn delete(&mut self, id: EntityId) -> Result<(), HistoryError> {
        let g = self.new_gen;
        if let Some(pos) = self
            .arena
            .records
            .iter()
            .position(|r| r.id == id && r.born_gen == g && r.del_gen == GenId::MAX)
        {
            self.arena.records.remove(pos);
            self.mutated = true;
            return Ok(());
        }
        let Some(rec) = self
            .arena
            .records
            .iter_mut()
            .find(|r| r.id == id && r.is_alive_at(g))
        else {
            return Err(HistoryError::EntityNotActive(id, g));
        };
        rec.del_gen = g;
        self.mutated = true;
        Ok(())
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

    #[test]
    fn atomic_transaction_and_staged_drag_undo_as_single_step() {
        let mut arena = MvccArena::new();
        let (a, b) = arena.transaction(|tx| {
            let a = tx.insert(LayerId(3), 1, 10i32);
            let b = tx.insert(LayerId(3), 1, 20i32);
            (a, b)
        });
        assert_eq!(arena.current_generation(), 1);

        // No-op transaction does not advance generation
        arena.transaction(|_| {});
        assert_eq!(arena.current_generation(), 1);

        // Live staged drag updates 60 FPS without creating 60 undo steps
        arena.begin_staged_transaction();
        for step in 1..=5 {
            arena
                .stage_update(a, LayerId(3), 1, 10 + step)
                .expect("a active");
            arena
                .stage_update(b, LayerId(3), 1, 20 + step)
                .expect("b active");
        }
        assert_eq!(arena.current_generation(), 2);
        assert_eq!(arena.get(a).map(|r| r.payload), Some(15));
        assert_eq!(arena.get(b).map(|r| r.payload), Some(25));

        // Single undo restores both entities to pre-drag state
        assert!(arena.undo());
        assert_eq!(arena.get(a).map(|r| r.payload), Some(10));
        assert_eq!(arena.get(b).map(|r| r.payload), Some(20));

        // Single redo re-applies final dragged state
        assert!(arena.redo());
        assert_eq!(arena.get(a).map(|r| r.payload), Some(15));
        assert_eq!(arena.get(b).map(|r| r.payload), Some(25));

        // Cancelling a staged transaction rolls back cleanly
        arena.begin_staged_transaction();
        arena.stage_update(a, LayerId(3), 1, 999).expect("active");
        arena.cancel_staged_transaction();
        assert_eq!(arena.current_generation(), 2);
        assert_eq!(arena.get(a).map(|r| r.payload), Some(15));
        assert!(!arena.can_redo());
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
