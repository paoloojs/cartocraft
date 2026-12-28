//! Compiler-enforced exhaustive `match` tests (ZERO `_ =>` wildcards!).
//!
//! Adding a new variant to any core domain enum (`EntityPayload`, `LayerKind`, `BlendMode`,
//! `RoofStyle`, `BiomePreset`, `PortalKind`, `DoorState`, `SenseBlock`, `WallDirection`,
//! `RegionShape`, `SheetEffect`) intentionally causes a compile error here until its
//! core contracts and serialization round-trip are explicitly covered.

use core_geom::{
    DoorState, Polygon2D, RoofParams, RoofStyle, SenseBlock, SenseKind, WallDirection, WallSegment,
    evaluate_roof,
};
use core_schema::{
    AssetId, BiomePreset, BlendMode, ColorRgba, EntityId, EntityPayload, FloorPolyEntity,
    GroupEntity, LabelEntity, LayerKind, LightEntity, PathEntity, PortalEntity, PortalKind,
    RegionEntity, RegionShape, RoofEntity, ScaleMode, SceneDocument, SceneId, SheetEffect,
    StampEntity, SyncScope, TERRAIN_SLOT_COUNT, TerrainSplatMap, TerritoryEntity, TokenEntity,
    WallEntity,
};
use glam::Vec2;

fn assert_json_round_trip<T>(val: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let raw = serde_json::to_string(val).expect("serialize");
    let back: T = serde_json::from_str(&raw).expect("deserialize");
    assert_eq!(&back, val);
}

#[test]
fn exhaustive_entity_payload_contracts_and_round_trip() {
    let rect = Polygon2D::rect(Vec2::new(10.0, 10.0), Vec2::new(110.0, 90.0));
    let samples: Vec<EntityPayload> = vec![
        EntityPayload::Wall(WallEntity::new_solid(
            Vec2::new(0.0, 0.0),
            Vec2::new(100.0, 0.0),
        )),
        EntityPayload::Portal(PortalEntity {
            a: Vec2::new(0.0, 0.0),
            b: Vec2::new(80.0, 0.0),
            state: DoorState::Closed,
            asset: None,
            kind: PortalKind::Door,
            freestanding: false,
        }),
        EntityPayload::Light(LightEntity {
            position: Vec2::new(50.0, 50.0),
            bright_radius: 100.0,
            dim_radius: 200.0,
            color: ColorRgba::WHITE,
            intensity: 1.0,
            casts_shadows: true,
        }),
        EntityPayload::Floor(FloorPolyEntity {
            polygon: rect.clone(),
            color: ColorRgba::WHITE,
            fill_asset: None,
        }),
        EntityPayload::Path(PathEntity {
            points: vec![Vec2::new(0.0, 0.0), Vec2::new(100.0, 50.0)],
            width: 24.0,
            color: ColorRgba::WHITE,
            is_river: false,
            smooth_iterations: 2,
            taper: 0.1,
            closed: false,
        }),
        EntityPayload::Stamp(StampEntity {
            asset: AssetId(10_001),
            position: Vec2::new(60.0, 60.0),
            scale: Vec2::ONE,
            rotation_rad: 0.25,
            custom_tints: [ColorRgba::WHITE; 3],
            blend_mode: BlendMode::Normal,
            opacity: 1.0,
        }),
        EntityPayload::Territory(TerritoryEntity {
            name: "Northmarch".to_string(),
            polygon: rect.clone(),
            fill_color: ColorRgba::WHITE,
            border_color: ColorRgba::BLACK,
            border_width: 2.0,
        }),
        EntityPayload::Label(LabelEntity {
            text: "Citadel".to_string(),
            position: Vec2::new(120.0, 80.0),
            font_size: 24.0,
            curvature: 0.2,
            rotation_rad: 0.0,
            color: ColorRgba::WHITE,
            outline_color: ColorRgba::BLACK,
        }),
        EntityPayload::Region(RegionEntity {
            name: "Hazard".to_string(),
            shapes: vec![RegionShape::Rectangle {
                min: Vec2::ZERO,
                max: Vec2::splat(80.0),
            }],
            color: ColorRgba::WHITE,
        }),
        EntityPayload::Token(TokenEntity {
            name: "Hero".to_string(),
            position: Vec2::new(90.0, 90.0),
            radius: 24.0,
            vision_range: 400.0,
            color: ColorRgba::WHITE,
            scope: SyncScope::Synced,
        }),
        EntityPayload::Roof(RoofEntity {
            center: Vec2::new(200.0, 200.0),
            size: Vec2::new(160.0, 100.0),
            rotation_rad: 0.0,
            style: RoofStyle::Gable,
            pitch_deg: 35.0,
            overhang: 10.0,
            dormer_count: 1,
            sun_azimuth_deg: 225.0,
            sun_elevation_deg: 45.0,
            color: ColorRgba::WHITE,
            fill_asset: None,
        }),
        EntityPayload::Group(GroupEntity {
            name: "Cluster".to_string(),
            members: vec![EntityId(1), EntityId(2)],
        }),
    ];

    for mut payload in samples {
        assert_json_round_trip(&payload);
        let expected_label = match &payload {
            EntityPayload::Wall(_) => "Wall",
            EntityPayload::Portal(_) => "Portal",
            EntityPayload::Light(_) => "Light",
            EntityPayload::Floor(_) => "Floor",
            EntityPayload::Path(_) => "Path",
            EntityPayload::Stamp(_) => "Stamp",
            EntityPayload::Territory(_) => "Territory",
            EntityPayload::Label(_) => "Label",
            EntityPayload::Region(_) => "Region",
            EntityPayload::Token(_) => "Token",
            EntityPayload::Roof(_) => "Roof",
            EntityPayload::Group(_) => "Group",
        };
        assert_eq!(payload.kind_label(), expected_label);

        let before_bounds = payload.world_bounds();
        payload.translate(Vec2::new(25.0, -15.0));
        payload.rotate_around(Vec2::ZERO, 0.1);
        payload.scale_around(Vec2::ZERO, Vec2::new(1.1, 1.1));
        if matches!(payload, EntityPayload::Group(_)) {
            assert!(before_bounds.is_none());
        } else {
            assert!(before_bounds.is_some());
            assert!(payload.world_bounds().is_some());
        }
    }
}

#[test]
fn exhaustive_layer_blend_roof_biome_portal_and_door_enums() {
    // 1. LayerKind (exhaustive, no wildcard)
    let mut scene = SceneDocument::new_tactical(SceneId(1), "Enum Check", 512, 512);
    for kind in [
        LayerKind::BaseColor,
        LayerKind::Land,
        LayerKind::Brush,
        LayerKind::Object,
        LayerKind::Filter,
        LayerKind::Grid,
    ] {
        let name = match kind {
            LayerKind::BaseColor => "base",
            LayerKind::Land => "land",
            LayerKind::Brush => "brush",
            LayerKind::Object => "object",
            LayerKind::Filter => "filter",
            LayerKind::Grid => "grid",
        };
        let lid = scene.add_layer(name, kind);
        assert_eq!(scene.layer_by_id(lid).map(|l| l.kind), Some(kind));
        assert_json_round_trip(&kind);
    }

    // 2. BlendMode (exhaustive, no wildcard)
    for mode in BlendMode::ALL {
        let rank = match mode {
            BlendMode::Normal => 0,
            BlendMode::Lighten => 1,
            BlendMode::Darken => 2,
            BlendMode::Multiply => 3,
            BlendMode::Divide => 4,
            BlendMode::Average => 5,
            BlendMode::Subtract => 6,
            BlendMode::Difference => 7,
            BlendMode::Screen => 8,
            BlendMode::Exclusion => 9,
            BlendMode::Overlay => 10,
            BlendMode::SoftLight => 11,
            BlendMode::HardLight => 12,
            BlendMode::ColorDodge => 13,
            BlendMode::ColorBurn => 14,
            BlendMode::LinearDodge => 15,
            BlendMode::LinearBurn => 16,
            BlendMode::LinearLight => 17,
            BlendMode::VividLight => 18,
            BlendMode::PinLight => 19,
            BlendMode::Glow => 20,
        };
        assert_eq!(BlendMode::ALL[rank], mode);
        assert_json_round_trip(&mode);
    }

    // 3. RoofStyle (exhaustive, no wildcard)
    for style in RoofStyle::ALL {
        let min_facets = match style {
            RoofStyle::Gable => 2,
            RoofStyle::Hip => 4,
            RoofStyle::Dormer => 6,
        };
        let eval = evaluate_roof(RoofParams {
            center: Vec2::ZERO,
            size: Vec2::new(200.0, 120.0),
            rotation_rad: 0.0,
            style,
            pitch_deg: 35.0,
            overhang: 10.0,
            dormer_count: 1,
            sun_azimuth_deg: 225.0,
            sun_elevation_deg: 45.0,
        });
        assert!(eval.facets.len() >= min_facets);
        assert_json_round_trip(&style);
    }

    // 4. BiomePreset (exhaustive, no wildcard)
    for biome in BiomePreset::ALL {
        let _tag = match biome {
            BiomePreset::TemperateForest => "temperate",
            BiomePreset::AridDesert => "desert",
            BiomePreset::AlpineSnow => "alpine",
            BiomePreset::UnderdarkCavern => "underdark",
            BiomePreset::CoastalMarsh => "marsh",
        };
        assert!(!biome.label().is_empty());
        assert_eq!(biome.slots().len(), TERRAIN_SLOT_COUNT);
        let map = TerrainSplatMap::new(16, 16, biome);
        assert_eq!(map.biome, biome);
        assert_json_round_trip(&biome);
    }

    // 5. PortalKind & DoorState (exhaustive, no wildcard)
    for kind in [PortalKind::Door, PortalKind::Window] {
        let portal = PortalEntity {
            a: Vec2::ZERO,
            b: Vec2::new(80.0, 0.0),
            state: DoorState::Closed,
            asset: None,
            kind,
            freestanding: false,
        };
        let seg = portal.to_segment(1, 1);
        match kind {
            PortalKind::Door => assert_eq!(seg.sight, SenseBlock::Opaque),
            PortalKind::Window => assert_eq!(seg.sight, SenseBlock::None),
        }
        assert_json_round_trip(&kind);
    }

    for state in [
        DoorState::None,
        DoorState::Closed,
        DoorState::Open,
        DoorState::Locked,
        DoorState::SecretClosed,
    ] {
        let mut seg = WallSegment::opaque(1, Vec2::new(50.0, -50.0), Vec2::new(50.0, 50.0));
        seg.door_state = state;
        let blocks = seg.blocks_from(Vec2::ZERO, SenseKind::Sight, 1);
        match state {
            DoorState::Open => assert!(!blocks),
            DoorState::None | DoorState::Closed | DoorState::Locked | DoorState::SecretClosed => {
                assert!(blocks);
            }
        }
        assert_json_round_trip(&state);
    }

    // 6. Supporting domain enums (exhaustive, no wildcard)
    for sb in [SenseBlock::None, SenseBlock::Opaque, SenseBlock::Terrain] {
        let _ = match sb {
            SenseBlock::None => 0,
            SenseBlock::Opaque => 1,
            SenseBlock::Terrain => 2,
        };
        assert_json_round_trip(&sb);
    }
    for wd in [
        WallDirection::Both,
        WallDirection::LeftOnly,
        WallDirection::RightOnly,
    ] {
        let _ = match wd {
            WallDirection::Both => 0,
            WallDirection::LeftOnly => 1,
            WallDirection::RightOnly => 2,
        };
        assert_json_round_trip(&wd);
    }
    for sm in [ScaleMode::Tactical, ScaleMode::Overland] {
        let _ = match sm {
            ScaleMode::Tactical => 0,
            ScaleMode::Overland => 1,
        };
        assert_json_round_trip(&sm);
    }
    for ss in [SyncScope::Synced, SyncScope::LocalOnly] {
        let _ = match ss {
            SyncScope::Synced => 0,
            SyncScope::LocalOnly => 1,
        };
        assert_json_round_trip(&ss);
    }
    for shape in [
        RegionShape::Rectangle {
            min: Vec2::ZERO,
            max: Vec2::ONE,
        },
        RegionShape::Circle {
            center: Vec2::ZERO,
            radius: 10.0,
        },
        RegionShape::Cone {
            origin: Vec2::ZERO,
            length: 50.0,
            direction_rad: 0.0,
            angle_rad: 1.0,
        },
        RegionShape::Polygon(Polygon2D::rect(Vec2::ZERO, Vec2::splat(10.0))),
    ] {
        let _ = match &shape {
            RegionShape::Rectangle { .. } => 0,
            RegionShape::Circle { .. } => 1,
            RegionShape::Cone { .. } => 2,
            RegionShape::Polygon(_) => 3,
        };
        assert_json_round_trip(&shape);
    }
    for eff in [
        SheetEffect::Blend {
            mode: BlendMode::Normal,
            opacity: 1.0,
        },
        SheetEffect::Glow {
            color: ColorRgba::WHITE,
            radius: 4.0,
            strength: 1.0,
            inside: false,
        },
        SheetEffect::DirectionalShadow {
            color: ColorRgba::BLACK,
            offset: Vec2::ONE,
            blur_radius: 2.0,
        },
        SheetEffect::EdgeFade {
            width: 4.0,
            inner_opacity: 1.0,
            outer_opacity: 0.0,
        },
        SheetEffect::LightedBevel {
            size: 4.0,
            strength: 1.0,
            sun_azimuth_deg: 225.0,
        },
        SheetEffect::Hsbc {
            hue_deg: 0.0,
            saturation: 1.0,
            brightness: 0.0,
            contrast: 1.0,
        },
        SheetEffect::CoastRipples {
            color: ColorRgba::WHITE,
            spacing: 8.0,
            band_count: 3,
        },
    ] {
        let _ = match &eff {
            SheetEffect::Blend { .. } => 0,
            SheetEffect::Glow { .. } => 1,
            SheetEffect::DirectionalShadow { .. } => 2,
            SheetEffect::EdgeFade { .. } => 3,
            SheetEffect::LightedBevel { .. } => 4,
            SheetEffect::Hsbc { .. } => 5,
            SheetEffect::CoastRipples { .. } => 6,
        };
        assert_json_round_trip(&eff);
    }
}
