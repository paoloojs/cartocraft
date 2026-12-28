use super::*;
use core_history::MvccArena;
use core_schema::{EntityPayload, LayerId, LevelId, WallEntity};
use glam::Vec2;

#[test]
fn group_copy_paste_ungroup_and_delete_are_atomic_and_undoable() {
    let mut arena = MvccArena::new();
    let w1 = arena.insert(
        LayerId(3),
        1,
        EntityPayload::Wall(WallEntity::new_solid(
            Vec2::new(0.0, 0.0),
            Vec2::new(100.0, 0.0),
        )),
        true,
    );
    let w2 = arena.insert(
        LayerId(3),
        1,
        EntityPayload::Wall(WallEntity::new_solid(
            Vec2::new(100.0, 0.0),
            Vec2::new(100.0, 100.0),
        )),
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
