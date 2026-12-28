//! Deterministic integration tests for `FixedPoint2`, `Aabb2`, all 5 `GridKind`s,
//! and all 4 `DistanceMetric`s in `core-math`.

use core_math::{Aabb2, CellCoord, DistanceMetric, FixedPoint2, GridKind, GridSpec};
use glam::Vec2;

#[test]
fn fixed_point_quantization_and_aabb_operations_are_exact() {
    let samples = [
        Vec2::new(0.0, 0.0),
        Vec2::new(123.5, -456.25),
        Vec2::new(16_384.125, 8_192.75),
    ];
    for p in samples {
        let fp = FixedPoint2::from_vec2(p);
        let back = fp.to_vec2();
        assert!(p.distance(back) < 1e-3);
    }

    let a = Aabb2::from_corners(Vec2::new(100.0, 200.0), Vec2::new(0.0, 50.0));
    assert_eq!(a.min, Vec2::new(0.0, 50.0));
    assert_eq!(a.max, Vec2::new(100.0, 200.0));
    assert_eq!(a.size(), Vec2::new(100.0, 150.0));
    assert_eq!(a.center(), Vec2::new(50.0, 125.0));
    assert!(a.contains(Vec2::new(50.0, 125.0)));

    let b = Aabb2::from_corners(Vec2::new(100.0, 200.0), Vec2::new(150.0, 250.0));
    assert!(a.intersects(&b));
    let u = a.union(&b);
    assert_eq!(u.min, Vec2::new(0.0, 50.0));
    assert_eq!(u.max, Vec2::new(150.0, 250.0));
}

#[test]
fn all_five_grid_geometries_and_four_distance_metrics_match_invariants() {
    for kind in [
        GridKind::Square,
        GridKind::HexHorizontal,
        GridKind::HexVertical,
        GridKind::Isometric,
        GridKind::Dimetric,
    ] {
        let spec = GridSpec {
            kind,
            cell_size: 80.0,
            offset: Vec2::new(15.0, 25.0),
            units_per_cell: 5.0,
            metric: DistanceMetric::Euclidean,
        };
        for q in -3..=3 {
            for r in -3..=3 {
                let cell = CellCoord::new(q, r);
                let center = spec.cell_to_world_center(cell);
                let round_trip = spec.world_to_cell(center);
                assert_eq!(round_trip, cell, "failed round-trip for {kind:?}");
            }
        }
    }

    // Distance metrics on a 3x2 diagonal move on Square grid (5 ft/cell):
    let make_sq = |metric| GridSpec {
        kind: GridKind::Square,
        cell_size: 100.0,
        offset: Vec2::ZERO,
        units_per_cell: 5.0,
        metric,
    };
    let origin = make_sq(DistanceMetric::Chebyshev).cell_to_world_center(CellCoord::new(0, 0));
    let target = make_sq(DistanceMetric::Chebyshev).cell_to_world_center(CellCoord::new(3, 2));

    assert!(
        (make_sq(DistanceMetric::Chebyshev).measure_world_units(origin, target) - 15.0).abs()
            < 1e-3
    );
    assert!(
        (make_sq(DistanceMetric::Alternating510).measure_world_units(origin, target) - 20.0).abs()
            < 1e-3
    );
    assert!(
        (make_sq(DistanceMetric::Manhattan).measure_world_units(origin, target) - 25.0).abs()
            < 1e-3
    );
    let euclid = make_sq(DistanceMetric::Euclidean).measure_world_units(origin, target);
    assert!((euclid - (13.0f32.sqrt() * 5.0)).abs() < 1e-2);
}
