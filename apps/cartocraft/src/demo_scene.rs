//! Clean-room procedural starter battlemap showcasing walls, interactive doors,
//! dynamic lights, floors, and an observer token on startup (zero external assets required).

use core_geom::{DoorState, Polygon2D, SenseBlock, WallDirection};
use core_history::MvccArena;
use core_schema::{
    ColorRgba, EntityPayload, FloorPolyEntity, LayerId, LevelId, LightEntity, PortalEntity,
    SceneDocument, SceneId, SyncScope, TokenEntity, WallEntity,
};
use glam::Vec2;

/// Builds a self-contained starter dungeon scene with rooms, pillars, doors, and warm torches.
pub fn build_starter_scene() -> (SceneDocument, MvccArena<EntityPayload>) {
    let scene = SceneDocument::new_tactical(SceneId(1), "Starter Keep (Demo)", 1600, 1200);
    let mut arena = MvccArena::new();
    let floor_layer = LayerId(2);
    let obj_layer = LayerId(3);
    let lvl0 = LevelId(0).bit();

    // Main hall floor polygon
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

    // Outer perimeter walls + interior dividing wall with doorway gap + two stone pillars
    let wall_segments = [
        // Outer perimeter
        (Vec2::new(150.0, 150.0), Vec2::new(1450.0, 150.0)),
        (Vec2::new(1450.0, 150.0), Vec2::new(1450.0, 1050.0)),
        (Vec2::new(1450.0, 1050.0), Vec2::new(150.0, 1050.0)),
        (Vec2::new(150.0, 1050.0), Vec2::new(150.0, 150.0)),
        // Central dividing wall with doorway at y = 520..680
        (Vec2::new(800.0, 150.0), Vec2::new(800.0, 520.0)),
        (Vec2::new(800.0, 680.0), Vec2::new(800.0, 1050.0)),
        // Stone pillar 1 (left hall)
        (Vec2::new(420.0, 340.0), Vec2::new(500.0, 340.0)),
        (Vec2::new(500.0, 340.0), Vec2::new(500.0, 420.0)),
        (Vec2::new(500.0, 420.0), Vec2::new(420.0, 420.0)),
        (Vec2::new(420.0, 420.0), Vec2::new(420.0, 340.0)),
        // Stone pillar 2 (right chamber)
        (Vec2::new(1080.0, 680.0), Vec2::new(1180.0, 680.0)),
        (Vec2::new(1180.0, 680.0), Vec2::new(1180.0, 780.0)),
        (Vec2::new(1180.0, 780.0), Vec2::new(1080.0, 780.0)),
        (Vec2::new(1080.0, 780.0), Vec2::new(1080.0, 680.0)),
    ];

    for (a, b) in wall_segments {
        arena.insert(
            obj_layer,
            lvl0,
            EntityPayload::Wall(WallEntity {
                a,
                b,
                sight: SenseBlock::Opaque,
                light: SenseBlock::Opaque,
                sound: SenseBlock::Opaque,
                blocks_move: true,
                direction: WallDirection::Both,
            }),
            false,
        );
    }

    // Interactive central doorway (click to toggle Open/Closed!)
    arena.insert(
        obj_layer,
        lvl0,
        EntityPayload::Portal(PortalEntity {
            a: Vec2::new(800.0, 520.0),
            b: Vec2::new(800.0, 680.0),
            state: DoorState::Closed,
            asset: None,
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

    arena.create_snapshot("Initial Starter Keep");
    (scene, arena)
}
