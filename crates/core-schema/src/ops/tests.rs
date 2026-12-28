use super::*;
use crate::entities::{ColorRgba, EntityPayload, FloorPolyEntity, RoofEntity, WallEntity};
use crate::ids::LayerId;
use core_geom::{Polygon2D, RoofStyle};
use glam::Vec2;

#[test]
fn wall_translate_rotate_scale_and_vertex_edit() {
    let mut wall = EntityPayload::Wall(WallEntity::new_solid(
        Vec2::new(0.0, 0.0),
        Vec2::new(100.0, 0.0),
    ));

    assert!(wall.hit_test(Vec2::new(50.0, 3.0), 5.0));
    assert!(!wall.hit_test(Vec2::new(50.0, 20.0), 5.0));

    wall.translate(Vec2::new(10.0, 20.0));
    assert_eq!(
        wall.editable_vertices(),
        vec![Vec2::new(10.0, 20.0), Vec2::new(110.0, 20.0)]
    );

    wall.rotate_around(Vec2::new(10.0, 20.0), std::f32::consts::FRAC_PI_2);
    let verts = wall.editable_vertices();
    assert!((verts[1].x - 10.0).abs() < 1e-3);
    assert!((verts[1].y - 120.0).abs() < 1e-3);

    assert!(wall.set_vertex(1, Vec2::new(10.0, 220.0)));
    assert_eq!(wall.editable_vertices()[1], Vec2::new(10.0, 220.0));
}

#[test]
fn floor_polygon_hit_test_respects_holes_and_clipboard_round_trip() {
    let poly = Polygon2D {
        exterior: vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(200.0, 0.0),
            Vec2::new(200.0, 200.0),
            Vec2::new(0.0, 200.0),
        ],
        holes: vec![vec![
            Vec2::new(60.0, 60.0),
            Vec2::new(140.0, 60.0),
            Vec2::new(140.0, 140.0),
            Vec2::new(60.0, 140.0),
        ]],
    };
    let floor = EntityPayload::Floor(FloorPolyEntity {
        polygon: poly,
        color: ColorRgba::WHITE,
        fill_asset: None,
    });

    assert!(floor.hit_test(Vec2::new(20.0, 20.0), 4.0));
    assert!(!floor.hit_test(Vec2::new(100.0, 100.0), 4.0));

    let bundle = ClipboardBundle::new(
        vec![ClipboardEntry {
            layer_id: LayerId(2),
            levels_mask: 1,
            payload: floor,
        }],
        vec![ClipboardGroup {
            name: "Hall".to_string(),
            layer_id: LayerId(3),
            levels_mask: 1,
            member_indices: vec![0],
        }],
    );
    let json = bundle.to_json().expect("serialize clipboard");
    let parsed = ClipboardBundle::from_json(&json).expect("deserialize clipboard");
    assert_eq!(parsed, bundle);
}

#[test]
fn roof_entity_hit_test_transform_and_corner_resize() {
    let mut roof = EntityPayload::Roof(RoofEntity {
        center: Vec2::new(200.0, 200.0),
        size: Vec2::new(160.0, 100.0),
        rotation_rad: 0.0,
        style: RoofStyle::Dormer,
        pitch_deg: 35.0,
        overhang: 10.0,
        dormer_count: 2,
        sun_azimuth_deg: 225.0,
        sun_elevation_deg: 45.0,
        color: ColorRgba::new(0.65, 0.30, 0.22, 1.0),
        fill_asset: None,
    });

    assert_eq!(roof.kind_label(), "Roof");
    assert!(roof.hit_test(Vec2::new(200.0, 200.0), 4.0));
    assert!(!roof.hit_test(Vec2::new(400.0, 400.0), 4.0));
    assert_eq!(roof.editable_vertices().len(), 4);

    roof.translate(Vec2::new(50.0, -20.0));
    assert!(roof.hit_test(Vec2::new(250.0, 180.0), 4.0));

    // Dragging bottom-right corner keeps top-left corner anchored
    let before_tl = roof.editable_vertices()[0];
    assert!(roof.set_vertex(2, Vec2::new(400.0, 300.0)));
    let after_tl = roof.editable_vertices()[0];
    assert!((before_tl - after_tl).length() < 1e-2);
}
