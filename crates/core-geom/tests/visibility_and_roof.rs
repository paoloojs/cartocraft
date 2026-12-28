//! Deterministic integration & golden tests for Line-of-Sight visibility polygons,
//! directional roof geometry across all `RoofStyle::ALL` variants, and segment topology.

use core_geom::{
    DoorState, RoofParams, RoofStyle, SenseBlock, SenseKind, WallDirection, WallSegment,
    WallSpatialIndex, compute_visibility_polygon, evaluate_roof, point_in_ring,
    poisson_disc_in_circle, snap_portal_to_walls, try_merge_collinear_segments,
};
use glam::Vec2;

#[test]
fn visibility_handles_pillars_doors_one_way_walls_windows_and_levels() {
    let mut closed_door = WallSegment::opaque(1, Vec2::new(100.0, -40.0), Vec2::new(100.0, 40.0));
    closed_door.door_state = DoorState::Closed;

    let mut locked_door = WallSegment::opaque(2, Vec2::new(-100.0, -40.0), Vec2::new(-100.0, 40.0));
    locked_door.door_state = DoorState::Locked;

    let mut window = WallSegment::opaque(3, Vec2::new(-40.0, 100.0), Vec2::new(40.0, 100.0));
    window.sight = SenseBlock::None;
    window.light = SenseBlock::None;

    let mut one_way = WallSegment::opaque(4, Vec2::new(-40.0, -100.0), Vec2::new(40.0, -100.0));
    one_way.direction = WallDirection::LeftOnly;

    let mut upper_only = WallSegment::opaque(5, Vec2::new(50.0, -50.0), Vec2::new(50.0, 50.0));
    upper_only.levels_mask = 0b10; // Level 1 only

    let idx =
        WallSpatialIndex::bulk_load(vec![closed_door, locked_door, window, one_way, upper_only]);

    let sight_l0 = compute_visibility_polygon(Vec2::ZERO, 250.0, SenseKind::Sight, 0b01, &idx);
    // Closed and locked doors block vision on level 0
    assert!(!point_in_ring(Vec2::new(160.0, 0.0), &sight_l0));
    assert!(!point_in_ring(Vec2::new(-160.0, 0.0), &sight_l0));
    // Upper-level wall does NOT block level 0 observer (point at x=75 is visible!)
    assert!(point_in_ring(Vec2::new(75.0, 0.0), &sight_l0));
    // Glazed window allows sight through at y=+160
    assert!(point_in_ring(Vec2::new(0.0, 160.0), &sight_l0));

    // Movement sense IS blocked by the glazed window
    let move_l0 = compute_visibility_polygon(Vec2::ZERO, 250.0, SenseKind::Move, 0b01, &idx);
    assert!(!point_in_ring(Vec2::new(0.0, 160.0), &move_l0));

    // Level 1 observer IS blocked by upper_only wall at x=50
    let sight_l1 = compute_visibility_polygon(Vec2::ZERO, 250.0, SenseKind::Sight, 0b10, &idx);
    assert!(!point_in_ring(Vec2::new(75.0, 0.0), &sight_l1));

    // One-way wall blocks from one side and is transparent from the opposite side
    let from_south =
        compute_visibility_polygon(Vec2::new(0.0, -40.0), 200.0, SenseKind::Sight, 0b01, &idx);
    let from_north =
        compute_visibility_polygon(Vec2::new(0.0, -160.0), 200.0, SenseKind::Sight, 0b01, &idx);
    let blocked_south = !point_in_ring(Vec2::new(0.0, -150.0), &from_south);
    let blocked_north = !point_in_ring(Vec2::new(0.0, -50.0), &from_north);
    assert_ne!(blocked_south, blocked_north);

    // Opening the closed door reveals east side immediately
    let mut open_door = closed_door;
    open_door.door_state = DoorState::Open;
    let idx_open = WallSpatialIndex::bulk_load(vec![open_door]);
    let sight_open =
        compute_visibility_polygon(Vec2::ZERO, 250.0, SenseKind::Sight, 0b01, &idx_open);
    assert!(point_in_ring(Vec2::new(160.0, 0.0), &sight_open));
}

#[test]
fn roof_evaluation_covers_all_styles_orientations_and_sun_directions() {
    for style in RoofStyle::ALL {
        for (size, rot_deg) in [
            (Vec2::new(320.0, 180.0), 0.0f32),
            (Vec2::new(180.0, 320.0), 0.0f32),
            (Vec2::new(220.0, 220.0), 30.0f32),
        ] {
            let params = RoofParams {
                center: Vec2::new(400.0, 300.0),
                size,
                rotation_rad: rot_deg.to_radians(),
                style,
                pitch_deg: 36.0,
                overhang: 14.0,
                dormer_count: 2,
                sun_azimuth_deg: 225.0,
                sun_elevation_deg: 45.0,
            };

            let eval = evaluate_roof(params);
            assert_eq!(eval.shadow_polygon.len(), 4);

            let expected_facets = match style {
                RoofStyle::Gable => 2,
                RoofStyle::Hip => 4,
                RoofStyle::Dormer => 2 + 2 * 2 * 2, // 2 base + 2 dormers * 2 sides * 2 planes
            };
            assert_eq!(eval.facets.len(), expected_facets);

            for facet in &eval.facets {
                assert!(facet.vertices.len() >= 3);
                // Normals must be unit length pointing skyward (+Z)
                assert!((facet.normal.length() - 1.0).abs() < 1e-4);
                assert!(facet.normal.z > 0.1);
                assert!((0.40..=1.25).contains(&facet.light_factor));
            }

            // Cast shadow must be displaced opposite the sun azimuth (225 deg -> +X, +Y)
            let shadow_delta = eval.shadow_polygon[0] - eval.footprint[0];
            assert!(shadow_delta.x > 0.0);
            assert!(shadow_delta.y > 0.0);
        }
    }

    // Rotating sun 180° flips which slope is brightest on a Gable roof
    let base = RoofParams {
        center: Vec2::ZERO,
        size: Vec2::new(300.0, 160.0),
        rotation_rad: 0.0,
        style: RoofStyle::Gable,
        pitch_deg: 40.0,
        overhang: 10.0,
        dormer_count: 1,
        sun_azimuth_deg: 270.0, // North (-Y)
        sun_elevation_deg: 40.0,
    };
    let sun_north = evaluate_roof(base);
    let sun_south = evaluate_roof(RoofParams {
        sun_azimuth_deg: 90.0, // South (+Y)
        ..base
    });
    assert!(sun_north.facets[0].light_factor > sun_north.facets[1].light_factor);
    assert!(sun_south.facets[1].light_factor > sun_south.facets[0].light_factor);
}

#[test]
fn architectural_segment_and_poisson_helpers_are_deterministic() {
    // Collinear merge across touching endpoint
    let merged = try_merge_collinear_segments(
        Vec2::new(0.0, 0.0),
        Vec2::new(100.0, 50.0),
        Vec2::new(100.0, 50.0),
        Vec2::new(200.0, 100.0),
        2.0,
        0.999,
    )
    .expect("collinear diagonal walls merge");
    assert!(merged.0.distance(Vec2::new(0.0, 0.0)) < 1e-3);
    assert!(merged.1.distance(Vec2::new(200.0, 100.0)) < 1e-3);

    // Portal snapping carves exact remainders
    let walls = vec![(Vec2::new(0.0, 100.0), Vec2::new(300.0, 100.0))];
    let snap = snap_portal_to_walls(Vec2::new(150.0, 104.0), 80.0, 16.0, &walls)
        .expect("snaps onto horizontal wall");
    assert_eq!(snap.wall_remainders.len(), 2);
    assert!((snap.portal_a.x - 110.0).abs() < 1e-2);
    assert!((snap.portal_b.x - 190.0).abs() < 1e-2);

    // Bridson Poisson-disc sampling is bit-identical across runs with identical seed
    let run1 = poisson_disc_in_circle(Vec2::new(200.0, 200.0), 120.0, 32.0, 40, 9001, &[]);
    let run2 = poisson_disc_in_circle(Vec2::new(200.0, 200.0), 120.0, 32.0, 40, 9001, &[]);
    assert_eq!(run1, run2);
    assert!(run1.len() >= 8);
}
