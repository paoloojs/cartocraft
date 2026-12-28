//! Property-based round-trip tests (`proptest`) for `.cmap` container serialization
//! in `core-format`.

use core_format::{CMAP_MAGIC, decode_cmap, encode_cmap};
use core_geom::{DoorState, SenseBlock, WallDirection};
use core_math::{DistanceMetric, GridKind, GridSpec};
use core_schema::{
    BlendMode, ColorRgba, EntityId, EntityPayload, LayerId, LayerKind, LightEntity, PortalEntity,
    PortalKind, SceneDocument, SceneId, WallEntity,
};
use glam::Vec2;
use proptest::prelude::*;

fn grid_kind_strategy() -> impl Strategy<Value = GridKind> {
    prop_oneof![
        Just(GridKind::Square),
        Just(GridKind::HexHorizontal),
        Just(GridKind::HexVertical),
        Just(GridKind::Isometric),
        Just(GridKind::Dimetric),
    ]
}

fn distance_metric_strategy() -> impl Strategy<Value = DistanceMetric> {
    prop_oneof![
        Just(DistanceMetric::Chebyshev),
        Just(DistanceMetric::Alternating510),
        Just(DistanceMetric::Euclidean),
        Just(DistanceMetric::Manhattan),
    ]
}

fn layer_kind_strategy() -> impl Strategy<Value = LayerKind> {
    prop_oneof![
        Just(LayerKind::BaseColor),
        Just(LayerKind::Land),
        Just(LayerKind::Brush),
        Just(LayerKind::Object),
        Just(LayerKind::Filter),
        Just(LayerKind::Grid),
    ]
}

fn door_state_strategy() -> impl Strategy<Value = DoorState> {
    prop_oneof![
        Just(DoorState::Closed),
        Just(DoorState::Open),
        Just(DoorState::Locked),
        Just(DoorState::SecretClosed),
    ]
}

fn wall_dir_strategy() -> impl Strategy<Value = WallDirection> {
    prop_oneof![
        Just(WallDirection::Both),
        Just(WallDirection::LeftOnly),
        Just(WallDirection::RightOnly),
    ]
}

fn entity_strategy() -> impl Strategy<Value = EntityPayload> {
    prop_oneof![
        (
            -500i32..2500,
            -500i32..2500,
            -500i32..2500,
            -500i32..2500,
            wall_dir_strategy(),
            any::<bool>(),
        )
            .prop_map(|(ax, ay, bx, by, direction, blocks_move)| {
                EntityPayload::Wall(WallEntity {
                    a: Vec2::new(ax as f32, ay as f32),
                    b: Vec2::new(bx as f32, by as f32),
                    sight: SenseBlock::Opaque,
                    light: SenseBlock::Opaque,
                    sound: SenseBlock::Opaque,
                    blocks_move,
                    direction,
                    generated_by_floor: None,
                })
            }),
        (
            0i32..2000,
            0i32..2000,
            20i32..200,
            door_state_strategy(),
            any::<bool>(),
            any::<bool>(),
        )
            .prop_map(|(x, y, span, state, is_win, freestanding)| {
                EntityPayload::Portal(PortalEntity {
                    a: Vec2::new(x as f32, y as f32),
                    b: Vec2::new((x + span) as f32, y as f32),
                    state,
                    asset: None,
                    kind: if is_win {
                        PortalKind::Window
                    } else {
                        PortalKind::Door
                    },
                    freestanding,
                })
            }),
        (
            0i32..2000,
            0i32..2000,
            50u16..400,
            50u16..400,
            any::<bool>(),
        )
            .prop_map(|(x, y, bright, extra, casts_shadows)| {
                let b = f32::from(bright);
                EntityPayload::Light(LightEntity {
                    position: Vec2::new(x as f32, y as f32),
                    bright_radius: b,
                    dim_radius: b + f32::from(extra),
                    color: ColorRgba::new(1.0, 0.8, 0.5, 1.0),
                    intensity: 1.0,
                    casts_shadows,
                })
            }),
    ]
}

fn scene_strategy() -> impl Strategy<Value = SceneDocument> {
    (
        1u64..10_000,
        "[A-Za-z0-9 _-]{1,24}",
        128u32..4096,
        128u32..4096,
        grid_kind_strategy(),
        distance_metric_strategy(),
        24u16..200,
        0usize..3,
        prop::collection::vec((layer_kind_strategy(), 0usize..BlendMode::ALL.len()), 0..3),
        prop::collection::vec(entity_strategy(), 0..20),
    )
        .prop_map(
            |(
                scene_id,
                name,
                w,
                h,
                grid_kind,
                metric,
                cell_px,
                extra_levels,
                extra_layers,
                payloads,
            )| {
                let mut scene = SceneDocument::new_tactical(SceneId(scene_id), name, w, h);
                scene.grid = GridSpec {
                    kind: grid_kind,
                    cell_size: f32::from(cell_px),
                    offset: Vec2::new(4.0, 8.0),
                    units_per_cell: 5.0,
                    metric,
                };
                for i in 0..extra_levels {
                    let _ = scene.add_level(format!("Story {}", i + 2));
                }
                for (i, (kind, blend_idx)) in extra_layers.into_iter().enumerate() {
                    let lid = scene.add_layer(format!("Extra {i}"), kind);
                    if let Some(layer) = scene.layer_by_id_mut(lid) {
                        layer.set_blend_mode(BlendMode::ALL[blend_idx]);
                    }
                }
                let level_count = scene.levels.len();
                for (idx, payload) in payloads.into_iter().enumerate() {
                    let lvl_bit = scene.levels[idx % level_count].id.bit();
                    scene
                        .entities
                        .push((EntityId(idx as u64 + 1), LayerId(3), lvl_bit, payload));
                }
                scene
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn cmap_round_trip_preserves_arbitrary_scenes_without_data_loss(scene in scene_strategy()) {
        let bytes = encode_cmap(&scene).expect("encode cmap");
        prop_assert!(bytes.starts_with(CMAP_MAGIC));

        let decoded = decode_cmap(&bytes).expect("decode cmap");
        prop_assert_eq!(decoded.schema_version, scene.schema_version);
        prop_assert_eq!(decoded.id, scene.id);
        prop_assert_eq!(&decoded.name, &scene.name);
        prop_assert_eq!(decoded.dimensions, scene.dimensions);
        prop_assert_eq!(decoded.grid, scene.grid);
        prop_assert_eq!(&decoded.levels, &scene.levels);
        prop_assert_eq!(&decoded.layers, &scene.layers);
        prop_assert_eq!(&decoded.entities, &scene.entities);
        prop_assert_eq!(decoded, scene);
    }
}
