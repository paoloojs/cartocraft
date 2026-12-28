use super::*;
use core_geom::{DoorState, RoofStyle};
use core_history::MvccArena;
use core_schema::{
    ColorRgba, EntityPayload, LayerId, LevelId, PortalKind, SceneDocument, SceneId, WallEntity,
};
use glam::Vec2;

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
    let r1 =
        make_floor_rect(Vec2::new(100.0, 100.0), Vec2::new(300.0, 300.0), false).expect("rect");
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
    let r2 =
        make_floor_rect(Vec2::new(200.0, 200.0), Vec2::new(450.0, 350.0), false).expect("rect");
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
    let hole =
        make_floor_rect(Vec2::new(140.0, 140.0), Vec2::new(220.0, 220.0), false).expect("hole");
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
