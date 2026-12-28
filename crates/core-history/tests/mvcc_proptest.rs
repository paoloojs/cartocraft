//! Property-based invariant tests (`proptest`) for `MvccArena`:
//! verifies panic-freedom, exact undo/redo state restoration, and staged-transaction
//! commit/cancel invariants under arbitrary operation sequences.

use core_history::MvccArena;
use core_schema::{EntityId, LayerId};
use proptest::prelude::*;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
enum ArenaOp {
    Insert {
        layer: u32,
        mask: u64,
        value: i32,
    },
    Update {
        idx: usize,
        layer: u32,
        mask: u64,
        value: i32,
    },
    Delete {
        idx: usize,
    },
    Undo,
    Redo,
    StagedCommit {
        idx: usize,
        frames: u8,
        final_val: i32,
    },
    StagedCancel {
        idx: usize,
        frames: u8,
        temp_val: i32,
    },
}

fn op_strategy() -> impl Strategy<Value = ArenaOp> {
    prop_oneof![
        4 => (1u32..=4, 1u64..=7, -1000i32..=1000).prop_map(|(layer, mask, value)| {
            ArenaOp::Insert { layer, mask, value }
        }),
        3 => (0usize..16, 1u32..=4, 1u64..=7, -1000i32..=1000).prop_map(
            |(idx, layer, mask, value)| ArenaOp::Update { idx, layer, mask, value },
        ),
        2 => (0usize..16).prop_map(|idx| ArenaOp::Delete { idx }),
        3 => Just(ArenaOp::Undo),
        2 => Just(ArenaOp::Redo),
        2 => (0usize..16, 1u8..=8, -1000i32..=1000).prop_map(|(idx, frames, final_val)| {
            ArenaOp::StagedCommit { idx, frames, final_val }
        }),
        2 => (0usize..16, 1u8..=8, -1000i32..=1000).prop_map(|(idx, frames, temp_val)| {
            ArenaOp::StagedCancel { idx, frames, temp_val }
        }),
    ]
}

fn snapshot_active(arena: &MvccArena<i32>) -> BTreeMap<EntityId, (LayerId, u64, i32)> {
    arena
        .active()
        .map(|r| (r.id, (r.layer_id, r.levels_mask, r.payload)))
        .collect()
}

fn pick_active_id(arena: &MvccArena<i32>, idx: usize) -> Option<(EntityId, LayerId, u64)> {
    let mut active: Vec<_> = arena
        .active()
        .map(|r| (r.id, r.layer_id, r.levels_mask))
        .collect();
    active.sort_by_key(|(id, _, _)| id.0);
    if active.is_empty() {
        None
    } else {
        Some(active[idx % active.len()])
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn mvcc_undo_redo_and_staged_cancel_preserve_exact_state(
        ops in prop::collection::vec(op_strategy(), 1..80)
    ) {
        let mut arena: MvccArena<i32> = MvccArena::new();

        for op in ops {
            match op {
                ArenaOp::Insert { layer, mask, value } => {
                    let before_gen = arena.current_generation();
                    let before_state = snapshot_active(&arena);
                    arena.insert(LayerId(layer), mask, value, true);
                    let after_gen = arena.current_generation();
                    let after_state = snapshot_active(&arena);

                    prop_assert_eq!(after_gen, before_gen + 1);
                    prop_assert!(arena.undo());
                    prop_assert_eq!(arena.current_generation(), before_gen);
                    prop_assert_eq!(snapshot_active(&arena), before_state);
                    prop_assert!(arena.redo());
                    prop_assert_eq!(arena.current_generation(), after_gen);
                    prop_assert_eq!(snapshot_active(&arena), after_state);
                }
                ArenaOp::Update { idx, layer, mask, value } => {
                    if let Some((id, _, _)) = pick_active_id(&arena, idx) {
                        let before_gen = arena.current_generation();
                        let before_state = snapshot_active(&arena);
                        arena
                            .update(id, LayerId(layer), mask, value, true)
                            .expect("selected id is active");
                        let after_gen = arena.current_generation();
                        let after_state = snapshot_active(&arena);

                        prop_assert_eq!(after_gen, before_gen + 1);
                        prop_assert!(arena.undo());
                        prop_assert_eq!(snapshot_active(&arena), before_state);
                        prop_assert!(arena.redo());
                        prop_assert_eq!(snapshot_active(&arena), after_state);
                    }
                }
                ArenaOp::Delete { idx } => {
                    if let Some((id, _, _)) = pick_active_id(&arena, idx) {
                        let before_state = snapshot_active(&arena);
                        arena.delete(id, true).expect("selected id is active");
                        let after_state = snapshot_active(&arena);

                        prop_assert!(!after_state.contains_key(&id));
                        prop_assert!(arena.undo());
                        prop_assert_eq!(snapshot_active(&arena), before_state);
                        prop_assert!(arena.redo());
                        prop_assert_eq!(snapshot_active(&arena), after_state);
                    }
                }
                ArenaOp::Undo => {
                    let g = arena.current_generation();
                    let before = snapshot_active(&arena);
                    if arena.undo() {
                        prop_assert_eq!(arena.current_generation(), g - 1);
                        // Immediately redoing restores the exact pre-undo state
                        prop_assert!(arena.redo());
                        prop_assert_eq!(arena.current_generation(), g);
                        prop_assert_eq!(snapshot_active(&arena), before);
                        // Leave at undone state so subsequent ops explore branching
                        prop_assert!(arena.undo());
                    } else {
                        prop_assert_eq!(g, 0);
                    }
                }
                ArenaOp::Redo => {
                    let g = arena.current_generation();
                    let max_g = arena.max_generation();
                    if arena.redo() {
                        prop_assert_eq!(arena.current_generation(), g + 1);
                    } else {
                        prop_assert_eq!(g, max_g);
                    }
                }
                ArenaOp::StagedCommit { idx, frames, final_val } => {
                    if let Some((id, layer, mask)) = pick_active_id(&arena, idx) {
                        let before_gen = arena.current_generation();
                        let before_state = snapshot_active(&arena);
                        arena.begin_staged_transaction();
                        for step in 1..=frames {
                            let v = if step == frames {
                                final_val
                            } else {
                                final_val.wrapping_add(i32::from(step))
                            };
                            arena
                                .stage_update(id, layer, mask, v)
                                .expect("staged entity active");
                        }
                        // Multiple frames collapse into exactly one generation
                        prop_assert_eq!(arena.current_generation(), before_gen + 1);
                        let after_state = snapshot_active(&arena);
                        prop_assert_eq!(after_state.get(&id).map(|e| e.2), Some(final_val));

                        prop_assert!(arena.undo());
                        prop_assert_eq!(arena.current_generation(), before_gen);
                        prop_assert_eq!(snapshot_active(&arena), before_state);
                        prop_assert!(arena.redo());
                        prop_assert_eq!(snapshot_active(&arena), after_state);
                    }
                }
                ArenaOp::StagedCancel { idx, frames, temp_val } => {
                    if let Some((id, layer, mask)) = pick_active_id(&arena, idx) {
                        let before_gen = arena.current_generation();
                        let before_state = snapshot_active(&arena);

                        arena.begin_staged_transaction();
                        for step in 0..frames {
                            arena
                                .stage_update(id, layer, mask, temp_val.wrapping_add(i32::from(step)))
                                .expect("staged entity active");
                        }
                        arena.cancel_staged_transaction();

                        prop_assert_eq!(arena.current_generation(), before_gen);
                        prop_assert_eq!(arena.max_generation(), before_gen);
                        prop_assert_eq!(snapshot_active(&arena), before_state);
                    }
                }
            }
        }
    }
}
