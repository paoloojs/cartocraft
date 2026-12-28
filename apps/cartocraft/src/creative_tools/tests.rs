use super::*;
use core_history::MvccArena;
use core_schema::{BiomePreset, CaveSurfaceDoc, EntityPayload, LayerId, LevelId, TerrainSplatMap};
use glam::Vec2;

#[test]
fn scatter_path_text_and_cave_walls_commit_atomically() {
    let mut arena = MvccArena::new();

    // 1. ScatterTool Poisson-disc placement
    let mut scatter_cfg = ScatterToolConfig::default();
    let scattered = scatter_stamps_atomic(
        &mut arena,
        LevelId(0),
        LayerId(3),
        Vec2::new(400.0, 400.0),
        &mut scatter_cfg,
    );
    assert!(scattered.len() >= 6);
    assert!(arena.undo());
    assert_eq!(arena.active().count(), 0);
    assert!(arena.redo());
    assert_eq!(arena.active().count(), scattered.len());

    // 2. PathTool Chaikin + polar path
    let pid = place_path_atomic(
        &mut arena,
        LevelId(0),
        LayerId(2),
        vec![
            Vec2::new(100.0, 100.0),
            Vec2::new(220.0, 160.0),
            Vec2::new(360.0, 120.0),
        ],
        &PathToolConfig::default(),
    )
    .expect("path placed");
    assert!(matches!(
        arena.get(pid).map(|r| &r.payload),
        Some(EntityPayload::Path(_))
    ));

    // 3. TextTool curved label
    let lid = place_label_atomic(
        &mut arena,
        LevelId(0),
        LayerId(3),
        Vec2::new(500.0, 300.0),
        &TextToolConfig {
            curvature: 0.45,
            ..TextToolConfig::default()
        },
    )
    .expect("label placed");
    assert!(matches!(
        arena.get(lid).map(|r| &r.payload),
        Some(EntityPayload::Label(lb)) if (lb.curvature - 0.45).abs() < 1e-4
    ));

    // 4. CaveBrush Marching Squares walls sync
    let mut cave = CaveSurfaceDoc::new_for_scene(640, 480, 20.0);
    cave.field.paint_disc(Vec2::new(320.0, 240.0), 80.0, 1.0);
    let walls_emitted = sync_cave_marching_squares_walls(&mut arena, LevelId(0), LayerId(3), &cave);
    assert!(walls_emitted >= 8);
}

#[test]
fn raster_surface_history_undoes_and_redoes_terrain_and_water() {
    let mut hist = RasterSurfaceHistory::default();
    let mut terrain = TerrainSplatMap::new(32, 32, BiomePreset::TemperateForest);
    let before_a = terrain.weights_a.clone();
    let before_b = terrain.weights_b.clone();
    terrain.paint_disc(
        Vec2::new(300.0, 300.0),
        Vec2::new(600.0, 600.0),
        120.0,
        4,
        0.9,
    );
    hist.push_terrain(&before_a, &before_b, &terrain);
    assert_ne!(terrain.weights_b, before_b);

    assert!(hist.undo(Some(&mut terrain), None, None));
    assert_eq!(terrain.weights_a, before_a);
    assert_eq!(terrain.weights_b, before_b);

    assert!(hist.redo(Some(&mut terrain), None, None));
    assert_ne!(terrain.weights_b, before_b);
}
