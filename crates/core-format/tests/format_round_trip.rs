//! Deterministic integration tests for `.cmap` atomic persistence and `.dd2vtt`
//! Universal VTT interchange round-trips in `core-format`.

use core_format::{CMAP_MAGIC, FormatError, decode_cmap, encode_cmap};
use core_geom::{DoorState, Polygon2D, RoofStyle, WallDirection};
use core_math::{DistanceMetric, GridKind, GridSpec};
use core_schema::{
    AssetId, BiomePreset, BlendMode, ColorRgba, EntityId, EntityPayload, FloorPolyEntity,
    GroupEntity, LabelEntity, LayerId, LayerKind, LevelId, LightEntity, PathEntity, PortalEntity,
    PortalKind, RoofEntity, SceneDocument, SceneId, SheetEffect, StampEntity, SyncScope,
    TokenEntity, TraceImageDoc, WallEntity,
};
use glam::Vec2;

fn build_rich_scene() -> SceneDocument {
    let mut scene = SceneDocument::new_tactical(SceneId(77), "Golden Keep", 1600, 1200);
    scene.grid = GridSpec {
        kind: GridKind::HexHorizontal,
        cell_size: 72.0,
        offset: Vec2::new(12.0, 8.0),
        units_per_cell: 10.0,
        metric: DistanceMetric::Alternating510,
    };

    let upper = scene.add_level("Upper Battlements").expect("level 1");
    let roof_layer = scene.add_layer("Roofs", LayerKind::Object);
    if let Some(layer) = scene.layer_by_id_mut(roof_layer) {
        layer.opacity = 0.92;
        layer.set_blend_mode(BlendMode::Multiply);
        layer.effects.push(SheetEffect::DirectionalShadow {
            color: ColorRgba::new(0.0, 0.0, 0.0, 0.45),
            offset: Vec2::new(12.0, 12.0),
            blur_radius: 6.0,
        });
    }

    if let Some(terrain) = &mut scene.terrain {
        terrain.set_biome(BiomePreset::AlpineSnow);
        terrain.paint_disc(
            Vec2::new(500.0, 400.0),
            Vec2::new(1600.0, 1200.0),
            180.0,
            4,
            0.75,
        );
        terrain.revision = 1;
    }
    if let Some(water) = &mut scene.water {
        water.field.paint_disc(Vec2::new(1100.0, 800.0), 110.0, 0.9);
        water.revision = 1;
    }
    if let Some(cave) = &mut scene.cave {
        cave.field.paint_disc(Vec2::new(300.0, 900.0), 90.0, 0.85);
        cave.revision = 1;
    }
    scene.trace_image = Some(TraceImageDoc {
        visible: true,
        locked: true,
        opacity: 0.35,
        offset: Vec2::new(20.0, 30.0),
        scale: 1.25,
        label: "Keep Sketch".to_string(),
        image_png: Some(vec![137, 80, 78, 71]),
    });

    let l0 = LevelId(0).bit();
    let l1 = upper.bit();

    let mut one_way_wall = WallEntity::new_solid(Vec2::new(100.0, 100.0), Vec2::new(600.0, 100.0));
    one_way_wall.direction = WallDirection::LeftOnly;
    one_way_wall.generated_by_floor = Some(EntityId(4));

    scene.entities = vec![
        (
            EntityId(1),
            LayerId(3),
            l0,
            EntityPayload::Wall(one_way_wall),
        ),
        (
            EntityId(2),
            LayerId(3),
            l0,
            EntityPayload::Portal(PortalEntity {
                a: Vec2::new(600.0, 100.0),
                b: Vec2::new(600.0, 200.0),
                state: DoorState::Locked,
                asset: None,
                kind: PortalKind::Door,
                freestanding: false,
            }),
        ),
        (
            EntityId(3),
            LayerId(3),
            l0,
            EntityPayload::Portal(PortalEntity {
                a: Vec2::new(240.0, 320.0),
                b: Vec2::new(320.0, 360.0),
                state: DoorState::Open,
                asset: Some(AssetId(10_002)),
                kind: PortalKind::Window,
                freestanding: true,
            }),
        ),
        (
            EntityId(4),
            LayerId(2),
            l0,
            EntityPayload::Floor(FloorPolyEntity {
                polygon: Polygon2D {
                    exterior: vec![
                        Vec2::new(100.0, 100.0),
                        Vec2::new(600.0, 100.0),
                        Vec2::new(600.0, 500.0),
                        Vec2::new(100.0, 500.0),
                    ],
                    holes: vec![vec![
                        Vec2::new(250.0, 220.0),
                        Vec2::new(350.0, 220.0),
                        Vec2::new(350.0, 320.0),
                        Vec2::new(250.0, 320.0),
                    ]],
                },
                color: ColorRgba::new(0.25, 0.24, 0.28, 1.0),
                fill_asset: None,
            }),
        ),
        (
            EntityId(5),
            LayerId(3),
            l0,
            EntityPayload::Light(LightEntity {
                position: Vec2::new(320.0, 180.0),
                bright_radius: 200.0,
                dim_radius: 420.0,
                color: ColorRgba::new(1.0, 0.78, 0.42, 1.0),
                intensity: 1.15,
                casts_shadows: true,
            }),
        ),
        (
            EntityId(6),
            LayerId(2),
            l0,
            EntityPayload::Path(PathEntity {
                points: vec![
                    Vec2::new(120.0, 520.0),
                    Vec2::new(260.0, 600.0),
                    Vec2::new(420.0, 560.0),
                ],
                width: 34.0,
                color: ColorRgba::new(0.45, 0.38, 0.30, 0.9),
                is_river: false,
                smooth_iterations: 3,
                taper: 0.2,
                closed: false,
            }),
        ),
        (
            EntityId(7),
            LayerId(3),
            l0,
            EntityPayload::Stamp(StampEntity {
                asset: AssetId(10_004),
                position: Vec2::new(480.0, 420.0),
                scale: Vec2::new(1.2, 1.2),
                rotation_rad: 0.5,
                custom_tints: [ColorRgba::WHITE; 3],
                blend_mode: BlendMode::Normal,
                opacity: 0.95,
            }),
        ),
        (
            EntityId(8),
            LayerId(3),
            l0,
            EntityPayload::Label(LabelEntity {
                text: "GOLDEN KEEP".to_string(),
                position: Vec2::new(350.0, 60.0),
                font_size: 28.0,
                curvature: -0.3,
                rotation_rad: 0.0,
                color: ColorRgba::WHITE,
                outline_color: ColorRgba::BLACK,
            }),
        ),
        (
            EntityId(9),
            roof_layer,
            l1,
            EntityPayload::Roof(RoofEntity {
                center: Vec2::new(350.0, 300.0),
                size: Vec2::new(500.0, 400.0),
                rotation_rad: 0.0,
                style: RoofStyle::Dormer,
                pitch_deg: 38.0,
                overhang: 16.0,
                dormer_count: 2,
                sun_azimuth_deg: 225.0,
                sun_elevation_deg: 45.0,
                color: ColorRgba::new(0.62, 0.31, 0.23, 1.0),
                fill_asset: None,
            }),
        ),
        (
            EntityId(10),
            LayerId(3),
            l0 | l1,
            EntityPayload::Token(TokenEntity {
                name: "Scout".to_string(),
                position: Vec2::new(200.0, 200.0),
                radius: 24.0,
                vision_range: 520.0,
                color: ColorRgba::new(0.3, 0.85, 0.6, 1.0),
                scope: SyncScope::Synced,
            }),
        ),
        (
            EntityId(11),
            LayerId(3),
            l0,
            EntityPayload::Group(GroupEntity {
                name: "Gatehouse".to_string(),
                members: vec![EntityId(1), EntityId(2)],
            }),
        ),
    ];

    scene
}

#[test]
fn cmap_in_memory_round_trip_and_corruption_rejection() {
    let scene = build_rich_scene();
    let encoded = encode_cmap(&scene).expect("encode rich cmap");
    assert!(encoded.starts_with(CMAP_MAGIC));

    let decoded = decode_cmap(&encoded).expect("decode rich cmap");
    assert_eq!(decoded, scene);

    // Corrupted magic must return InvalidMagic cleanly (never panic)
    assert!(matches!(
        decode_cmap(b"BADMAGIC123456"),
        Err(FormatError::InvalidMagic)
    ));
    // Truncated compressed payload must return Decompress error cleanly
    let mut truncated = CMAP_MAGIC.to_vec();
    truncated.extend_from_slice(&[0xFF, 0x00, 0x01]);
    assert!(matches!(
        decode_cmap(&truncated),
        Err(FormatError::Decompress(_))
    ));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn cmap_atomic_save_and_load_overwrites_cleanly_without_leaving_temp_files() {
    use core_format::{load_cmap_file, save_cmap_atomic};

    let unique = format!("cartocraft_atomic_test_{}", std::process::id());
    let dir = std::env::temp_dir().join(unique);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let map_path = dir.join("golden_keep.cmap");
    let tmp_path = dir.join(".golden_keep.cmap.tmp");

    let v1 = build_rich_scene();
    save_cmap_atomic(&map_path, &v1).expect("atomic save v1");
    assert!(map_path.exists());
    assert!(!tmp_path.exists());
    assert_eq!(load_cmap_file(&map_path).expect("load v1"), v1);

    // Atomic overwrite with v2
    let mut v2 = v1;
    v2.name = "Golden Keep v2".to_string();
    save_cmap_atomic(&map_path, &v2).expect("atomic save v2");
    assert!(!tmp_path.exists());
    assert_eq!(load_cmap_file(&map_path).expect("load v2"), v2);

    let _ = std::fs::remove_dir_all(&dir);
}
