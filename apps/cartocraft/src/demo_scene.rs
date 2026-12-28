//! Clean-room procedural starter battlemap showcasing multi-level floors (`Ground Floor` +
//! `Upper Battlements`), grouped pillars, interactive doors, dynamic lights, and an observer
//! token on startup (zero external assets required).

use core_assets::BuiltinStampKind;
use core_geom::{DoorState, Polygon2D, RoofStyle};
use core_history::MvccArena;
use core_schema::{
    BlendMode, ColorRgba, EntityPayload, FloorPolyEntity, GroupEntity, LabelEntity, LayerId,
    LevelId, LightEntity, PathEntity, PortalEntity, PortalKind, RoofEntity, SceneDocument, SceneId,
    StampEntity, SyncScope, TokenEntity, WallEntity,
};
use glam::Vec2;

/// Builds a self-contained two-level starter dungeon scene with rooms, a grouped pillar,
/// doors, torches, and an upper walkway ready for multi-level ghost overlay testing.
pub fn build_starter_scene() -> (SceneDocument, MvccArena<EntityPayload>) {
    let mut scene = SceneDocument::new_tactical(SceneId(1), "Starter Keep (Demo)", 1600, 1200);
    let upper_level = scene.add_level("Upper Battlements").unwrap_or(LevelId(1));

    // Seed natural 8-slot terrain splatting & scenic water pond outside the keep walls
    let scene_sz = Vec2::new(1600.0, 1200.0);
    if let Some(terrain) = &mut scene.terrain {
        terrain.paint_disc(Vec2::new(800.0, 600.0), scene_sz, 980.0, 1, 0.85); // Meadow grass
        terrain.paint_disc(Vec2::new(110.0, 950.0), scene_sz, 340.0, 2, 0.75); // Forest moss
        terrain.paint_disc(Vec2::new(800.0, 1120.0), scene_sz, 240.0, 3, 0.80); // Dirt road
        terrain.paint_disc(Vec2::new(1460.0, 980.0), scene_sz, 280.0, 6, 0.70); // River gravel
    }
    if let Some(water) = &mut scene.water {
        water.field.paint_disc(Vec2::new(1490.0, 990.0), 145.0, 1.0);
        water
            .field
            .paint_disc(Vec2::new(1360.0, 1110.0), 110.0, 0.9);
        water.revision = water.revision.saturating_add(1);
    }

    let mut arena = MvccArena::new();
    let floor_layer = LayerId(2);
    let obj_layer = LayerId(3);
    let lvl0 = LevelId(0).bit();
    let lvl1 = upper_level.bit();

    // --- LEVEL 0: Ground Floor ---
    arena.insert(
        floor_layer,
        lvl0,
        EntityPayload::Floor(FloorPolyEntity {
            polygon: Polygon2D::rect(Vec2::new(150.0, 150.0), Vec2::new(1450.0, 1050.0)),
            color: ColorRgba::new(0.22, 0.21, 0.24, 1.0),
            fill_asset: None,
        }),
        false,
    );

    let wall_segments = [
        // Outer perimeter
        (Vec2::new(150.0, 150.0), Vec2::new(1450.0, 150.0)),
        (Vec2::new(1450.0, 150.0), Vec2::new(1450.0, 1050.0)),
        (Vec2::new(1450.0, 1050.0), Vec2::new(150.0, 1050.0)),
        (Vec2::new(150.0, 1050.0), Vec2::new(150.0, 150.0)),
        // Central dividing wall with doorway at y = 520..680
        (Vec2::new(800.0, 150.0), Vec2::new(800.0, 520.0)),
        (Vec2::new(800.0, 680.0), Vec2::new(800.0, 1050.0)),
        // Stone pillar 2 (right chamber)
        (Vec2::new(1080.0, 680.0), Vec2::new(1180.0, 680.0)),
        (Vec2::new(1180.0, 680.0), Vec2::new(1180.0, 780.0)),
        (Vec2::new(1180.0, 780.0), Vec2::new(1080.0, 780.0)),
        (Vec2::new(1080.0, 780.0), Vec2::new(1080.0, 680.0)),
    ];

    for (a, b) in wall_segments {
        arena.insert(obj_layer, lvl0, make_wall(a, b), false);
    }

    // Grouped stone pillar 1 (click to move/rotate/scale as one group, double-click to Enter Group!)
    let west_pillar_walls = [
        (Vec2::new(420.0, 340.0), Vec2::new(500.0, 340.0)),
        (Vec2::new(500.0, 340.0), Vec2::new(500.0, 420.0)),
        (Vec2::new(500.0, 420.0), Vec2::new(420.0, 420.0)),
        (Vec2::new(420.0, 420.0), Vec2::new(420.0, 340.0)),
    ];
    let mut pillar_ids = Vec::with_capacity(4);
    for (a, b) in west_pillar_walls {
        pillar_ids.push(arena.insert(obj_layer, lvl0, make_wall(a, b), false));
    }
    arena.insert(
        obj_layer,
        lvl0,
        EntityPayload::Group(GroupEntity {
            name: "West Stone Pillar".to_string(),
            members: pillar_ids,
        }),
        false,
    );

    // Interactive central doorway (double-click to toggle Open/Closed!)
    arena.insert(
        obj_layer,
        lvl0,
        EntityPayload::Portal(PortalEntity {
            a: Vec2::new(800.0, 520.0),
            b: Vec2::new(800.0, 680.0),
            state: DoorState::Closed,
            asset: None,
            kind: PortalKind::Door,
            freestanding: false,
        }),
        false,
    );

    // Warm torchlight in left hall & cool brazier in right chamber
    arena.insert(
        obj_layer,
        lvl0,
        EntityPayload::Light(LightEntity {
            position: Vec2::new(310.0, 600.0),
            bright_radius: 260.0,
            dim_radius: 480.0,
            color: ColorRgba::new(1.0, 0.72, 0.36, 1.0),
            intensity: 0.75,
            casts_shadows: true,
        }),
        false,
    );
    arena.insert(
        obj_layer,
        lvl0,
        EntityPayload::Light(LightEntity {
            position: Vec2::new(1150.0, 420.0),
            bright_radius: 240.0,
            dim_radius: 440.0,
            color: ColorRgba::new(0.42, 0.74, 1.0, 1.0),
            intensity: 0.70,
            casts_shadows: true,
        }),
        false,
    );

    // Draggable observer token with real-time 60 FPS Line of Sight
    arena.insert(
        obj_layer,
        lvl0,
        EntityPayload::Token(TokenEntity {
            name: "Explorer".to_string(),
            position: Vec2::new(610.0, 600.0),
            radius: 28.0,
            vision_range: 620.0,
            color: ColorRgba::new(0.32, 0.85, 0.62, 1.0),
            scope: SyncScope::Synced,
        }),
        false,
    );

    // Starter Chaikin + polar stroked cobblestone approach road
    arena.insert(
        floor_layer,
        lvl0,
        EntityPayload::Path(PathEntity {
            points: vec![
                Vec2::new(800.0, 1185.0),
                Vec2::new(805.0, 1120.0),
                Vec2::new(835.0, 1080.0),
                Vec2::new(800.0, 1052.0),
            ],
            width: 56.0,
            color: ColorRgba::new(0.46, 0.42, 0.36, 0.92),
            is_river: false,
            smooth_iterations: 2,
            taper: 0.12,
            closed: false,
        }),
        false,
    );

    // Starter procedural CC0 stamps (props & exterior trees)
    for (kind, pos, scale, rot) in [
        (
            BuiltinStampKind::TavernTable,
            Vec2::new(340.0, 820.0),
            1.25,
            0.0,
        ),
        (
            BuiltinStampKind::TreasureChest,
            Vec2::new(1340.0, 260.0),
            0.95,
            0.0,
        ),
        (
            BuiltinStampKind::Campfire,
            Vec2::new(1120.0, 920.0),
            1.05,
            0.0,
        ),
        (
            BuiltinStampKind::PineTree,
            Vec2::new(82.0, 240.0),
            1.35,
            0.4,
        ),
        (
            BuiltinStampKind::OakCanopy,
            Vec2::new(92.0, 920.0),
            1.45,
            1.2,
        ),
        (
            BuiltinStampKind::MossyBoulder,
            Vec2::new(1520.0, 250.0),
            1.10,
            0.7,
        ),
    ] {
        arena.insert(
            obj_layer,
            lvl0,
            EntityPayload::Stamp(StampEntity {
                asset: kind.asset_id(),
                position: pos,
                scale: Vec2::splat(scale),
                rotation_rad: rot,
                custom_tints: [ColorRgba::WHITE; 3],
                blend_mode: BlendMode::Normal,
                opacity: 1.0,
            }),
            false,
        );
    }

    // Curved cartographic title label
    arena.insert(
        obj_layer,
        lvl0,
        EntityPayload::Label(LabelEntity {
            text: "STARTER KEEP".to_string(),
            position: Vec2::new(800.0, 82.0),
            font_size: 32.0,
            curvature: -0.22,
            rotation_rad: 0.0,
            color: ColorRgba::new(0.95, 0.90, 0.78, 1.0),
            outline_color: ColorRgba::new(0.08, 0.07, 0.10, 0.95),
        }),
        false,
    );

    // --- LEVEL 1: Upper Battlements (demonstrates multi-level isolation & ghost overlay) ---
    arena.insert(
        floor_layer,
        lvl1,
        EntityPayload::Floor(FloorPolyEntity {
            polygon: Polygon2D::rect(Vec2::new(220.0, 220.0), Vec2::new(1380.0, 560.0)),
            color: ColorRgba::new(0.26, 0.25, 0.30, 1.0),
            fill_asset: None,
        }),
        false,
    );
    for (a, b) in [
        (Vec2::new(220.0, 220.0), Vec2::new(1380.0, 220.0)),
        (Vec2::new(1380.0, 220.0), Vec2::new(1380.0, 560.0)),
        (Vec2::new(1380.0, 560.0), Vec2::new(220.0, 560.0)),
        (Vec2::new(220.0, 560.0), Vec2::new(220.0, 220.0)),
    ] {
        arena.insert(obj_layer, lvl1, make_wall(a, b), false);
    }
    arena.insert(
        obj_layer,
        lvl1,
        EntityPayload::Light(LightEntity {
            position: Vec2::new(800.0, 390.0),
            bright_radius: 280.0,
            dim_radius: 520.0,
            color: ColorRgba::new(1.0, 0.84, 0.52, 1.0),
            intensity: 0.80,
            casts_shadows: true,
        }),
        false,
    );
    arena.insert(
        obj_layer,
        lvl1,
        EntityPayload::Token(TokenEntity {
            name: "Watchman".to_string(),
            position: Vec2::new(560.0, 390.0),
            radius: 26.0,
            vision_range: 640.0,
            color: ColorRgba::new(0.45, 0.72, 0.96, 1.0),
            scope: SyncScope::Synced,
        }),
        false,
    );

    // Architectural dormer roof crowning a side guardhouse on the upper level
    arena.insert(
        obj_layer,
        lvl1,
        EntityPayload::Roof(RoofEntity {
            center: Vec2::new(1120.0, 820.0),
            size: Vec2::new(320.0, 180.0),
            rotation_rad: 0.0,
            style: RoofStyle::Dormer,
            pitch_deg: 36.0,
            overhang: 14.0,
            dormer_count: 2,
            sun_azimuth_deg: 225.0,
            sun_elevation_deg: 45.0,
            color: ColorRgba::new(0.62, 0.31, 0.23, 1.0),
            fill_asset: None,
        }),
        false,
    );

    arena.create_snapshot("Initial Starter Keep");
    (scene, arena)
}

const fn make_wall(a: Vec2, b: Vec2) -> EntityPayload {
    EntityPayload::Wall(WallEntity::new_solid(a, b))
}
