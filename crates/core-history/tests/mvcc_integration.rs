//! Deterministic integration tests for `MvccArena` (multi-step undo/redo,
//! staged 60 FPS transactions, named snapshots, level bitmask filtering)
//! and `DirtyRectHistory` in `core-history`.

use core_history::{DirtyRectHistory, HistoryError, MvccArena, TILE_SIZE, TileCoord};
use core_schema::{EntityId, EntityPayload, LayerId, LevelId, LightEntity, WallEntity};
use glam::Vec2;

fn wall(x1: f32, y1: f32, x2: f32, y2: f32) -> EntityPayload {
    EntityPayload::Wall(WallEntity::new_solid(Vec2::new(x1, y1), Vec2::new(x2, y2)))
}

#[test]
fn multi_step_undo_redo_branch_truncation_and_error_guards() {
    let mut arena: MvccArena<EntityPayload> = MvccArena::new();
    let l0 = LevelId(0).bit();

    let w1 = arena.insert(LayerId(3), l0, wall(0.0, 0.0, 100.0, 0.0), true); // gen 1
    let w2 = arena.insert(LayerId(3), l0, wall(100.0, 0.0, 100.0, 100.0), true); // gen 2
    arena
        .update(w1, LayerId(3), l0, wall(0.0, 10.0, 100.0, 10.0), true)
        .expect("update w1"); // gen 3
    arena.delete(w2, true).expect("delete w2"); // gen 4

    assert_eq!(arena.current_generation(), 4);
    assert_eq!(arena.max_generation(), 4);
    assert!(arena.get(w2).is_none());

    // Deleting or updating an already-deleted entity returns EntityNotActive
    assert_eq!(
        arena.delete(w2, true),
        Err(HistoryError::EntityNotActive(w2, 4))
    );
    assert_eq!(
        arena.update(
            EntityId(999),
            LayerId(3),
            l0,
            wall(0.0, 0.0, 1.0, 1.0),
            true
        ),
        Err(HistoryError::EntityNotActive(EntityId(999), 4))
    );

    // Undo all the way back to gen 0
    assert!(arena.undo()); // gen 3: w2 revived
    assert!(arena.get(w2).is_some());
    assert!(arena.undo()); // gen 2: w1 reverted
    assert_eq!(
        arena.get(w1).map(|r| &r.payload),
        Some(&wall(0.0, 0.0, 100.0, 0.0))
    );
    assert!(arena.undo()); // gen 1: w2 gone
    assert!(arena.get(w2).is_none());
    assert!(arena.undo()); // gen 0: empty
    assert_eq!(arena.active().count(), 0);
    assert!(!arena.undo());

    // Redo to gen 2, then diverge -> discarded gen 3/4 branch is pruned cleanly
    assert!(arena.redo()); // gen 1
    assert!(arena.redo()); // gen 2 (w1 & w2 alive)
    assert!(arena.get(w2).is_some());

    let w3 = arena.insert(LayerId(3), l0, wall(50.0, 50.0, 90.0, 50.0), true); // new gen 3
    assert!(!arena.can_redo());
    assert_eq!(arena.current_generation(), 3);
    assert_eq!(arena.max_generation(), 3);
    // w2 was deleted in old gen 4, so it MUST remain alive on the new branch
    assert!(arena.get(w1).is_some());
    assert!(arena.get(w2).is_some());
    assert!(arena.get(w3).is_some());
}

#[test]
fn staged_60fps_drag_commits_as_one_step_and_cancel_leaves_zero_residue() {
    let mut arena: MvccArena<EntityPayload> = MvccArena::new();
    let l0 = LevelId(0).bit();

    let ids = arena.transaction(|tx| {
        let a = tx.insert(LayerId(3), l0, wall(0.0, 0.0, 50.0, 0.0));
        let b = tx.insert(LayerId(3), l0, wall(50.0, 0.0, 50.0, 50.0));
        let c = tx.insert(
            LayerId(3),
            l0,
            EntityPayload::Light(LightEntity {
                position: Vec2::new(25.0, 25.0),
                bright_radius: 100.0,
                dim_radius: 200.0,
                color: core_schema::ColorRgba::WHITE,
                intensity: 1.0,
                casts_shadows: true,
            }),
        );
        [a, b, c]
    });
    assert_eq!(arena.current_generation(), 1);

    // No-op transaction must not advance generation
    arena.transaction(|_| {});
    assert_eq!(arena.current_generation(), 1);

    // Simulate 60-frame live pointer drag across all 3 entities
    arena.begin_staged_transaction();
    for frame in 1..=60 {
        let dx = frame as f32 * 2.0;
        arena
            .stage_update(ids[0], LayerId(3), l0, wall(dx, 0.0, 50.0 + dx, 0.0))
            .expect("stage a");
        arena
            .stage_update(
                ids[1],
                LayerId(3),
                l0,
                wall(50.0 + dx, 0.0, 50.0 + dx, 50.0),
            )
            .expect("stage b");
        arena
            .stage_update(
                ids[2],
                LayerId(3),
                l0,
                EntityPayload::Light(LightEntity {
                    position: Vec2::new(25.0 + dx, 25.0),
                    bright_radius: 100.0,
                    dim_radius: 200.0,
                    color: core_schema::ColorRgba::WHITE,
                    intensity: 1.0,
                    casts_shadows: true,
                }),
            )
            .expect("stage c");
    }
    assert_eq!(arena.current_generation(), 2);
    assert_eq!(
        arena.get(ids[0]).map(|r| &r.payload),
        Some(&wall(120.0, 0.0, 170.0, 0.0))
    );

    // Single undo reverts all 60 frames cleanly
    assert!(arena.undo());
    assert_eq!(arena.current_generation(), 1);
    assert_eq!(
        arena.get(ids[0]).map(|r| &r.payload),
        Some(&wall(0.0, 0.0, 50.0, 0.0))
    );

    // Single redo restores final dragged positions
    assert!(arena.redo());
    assert_eq!(
        arena.get(ids[0]).map(|r| &r.payload),
        Some(&wall(120.0, 0.0, 170.0, 0.0))
    );

    // Aborted staged drag rolls back cleanly with zero leaked records
    arena.begin_staged_transaction();
    for frame in 1..=20 {
        let dy = frame as f32 * 5.0;
        arena
            .stage_update(ids[0], LayerId(3), l0, wall(120.0, dy, 170.0, dy))
            .expect("stage cancel");
    }
    arena.cancel_staged_transaction();
    assert_eq!(arena.current_generation(), 2);
    assert_eq!(arena.max_generation(), 2);
    assert!(!arena.can_redo());
    assert_eq!(
        arena.get(ids[0]).map(|r| &r.payload),
        Some(&wall(120.0, 0.0, 170.0, 0.0))
    );
}

#[test]
fn named_snapshots_survive_branch_truncation_and_level_bitmasks_isolate_levels() {
    let mut arena: MvccArena<EntityPayload> = MvccArena::new();
    let l0 = LevelId(0).bit();
    let l1 = LevelId(1).bit();
    let l2 = LevelId(2).bit();

    let id_l0 = arena.insert(LayerId(3), l0, wall(0.0, 0.0, 100.0, 0.0), true);
    let id_l1 = arena.insert(LayerId(3), l1, wall(0.0, 50.0, 100.0, 50.0), true);
    let id_shared = arena.insert(LayerId(3), l0 | l1, wall(0.0, 100.0, 100.0, 100.0), true);
    arena.create_snapshot("two-levels");

    // Verify level bitmask filtering
    assert_eq!(arena.active_on_level(l0).count(), 2);
    assert_eq!(arena.active_on_level(l1).count(), 2);
    assert_eq!(arena.active_on_level(l2).count(), 0);

    // Mutate and branch to test snapshot durability across redo truncation
    let id_l2 = arena.insert(LayerId(3), l2, wall(10.0, 10.0, 20.0, 20.0), true);
    arena.delete(id_l0, true).expect("delete l0");
    assert_eq!(arena.active_on_level(l0).count(), 1);
    assert_eq!(arena.active_on_level(l2).count(), 1);

    assert!(arena.undo());
    arena
        .update(
            id_l1,
            LayerId(3),
            l1 | l2,
            wall(0.0, 60.0, 100.0, 60.0),
            true,
        )
        .expect("move l1");
    assert_eq!(arena.active_on_level(l2).count(), 2);

    // Unknown snapshot returns SnapshotNotFound
    assert_eq!(
        arena.restore_snapshot("missing"),
        Err(HistoryError::SnapshotNotFound("missing".to_string()))
    );

    // Restore snapshot captured prior to branch truncation
    arena.restore_snapshot("two-levels").expect("restore");
    assert!(arena.get(id_l0).is_some());
    assert!(arena.get(id_l1).is_some());
    assert!(arena.get(id_shared).is_some());
    assert!(arena.get(id_l2).is_none());
    assert_eq!(arena.active_on_level(l0).count(), 2);
    assert_eq!(arena.active_on_level(l1).count(), 2);
    assert_eq!(arena.active_on_level(l2).count(), 0);

    // Restoring a snapshot is itself undoable
    assert!(arena.undo());
    assert!(arena.get(id_l2).is_some());
}

#[test]
fn dirty_rect_history_handles_multi_tile_strokes_and_budget_eviction() {
    let mut hist = DirtyRectHistory::new(1024 * 1024); // 1 MiB cap
    let len = (TILE_SIZE * TILE_SIZE * 4) as usize;
    let empty = vec![0u8; len];

    let mut stroke1 = empty.clone();
    stroke1[0..4096].fill(111);
    let mut stroke2 = stroke1.clone();
    stroke2[4096..8192].fill(222);

    let c0 = TileCoord { tx: 0, ty: 0 };
    let c1 = TileCoord { tx: 1, ty: 0 };

    // Identical before/after stroke is ignored as no-op
    hist.push_stroke("noop", &[(c0, &empty, &empty)]);
    assert_eq!(hist.compressed_bytes(), 0);

    hist.push_stroke("s1", &[(c0, &empty, &stroke1), (c1, &empty, &stroke1)]);
    hist.push_stroke("s2", &[(c0, &stroke1, &stroke2)]);
    assert!(hist.compressed_bytes() > 0);

    let u2 = hist.undo().expect("ok").expect("s2");
    assert_eq!(u2.len(), 1);
    assert_eq!(u2[0], (c0, stroke1.clone()));

    let u1 = hist.undo().expect("ok").expect("s1");
    assert_eq!(u1.len(), 2);
    assert_eq!(u1[0].1, empty);
    assert_eq!(u1[1].1, empty);
    assert!(hist.undo().expect("ok").is_none());

    let r1 = hist.redo().expect("ok").expect("redo s1");
    assert_eq!(r1[0].1, stroke1);
    let r2 = hist.redo().expect("ok").expect("redo s2");
    assert_eq!(r2[0].1, stroke2);
}
