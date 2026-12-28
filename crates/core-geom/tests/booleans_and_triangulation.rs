//! Deterministic integration & golden tests for exact integer polygon booleans
//! and concave/multi-hole ear-clipping triangulation in `core-geom`.

use core_geom::booleans::boolean_op;
use core_geom::{BooleanOp, Polygon2D, triangulate_polygon};
use glam::Vec2;

fn triangle_signed_area(tri: [Vec2; 3]) -> f64 {
    let [a, b, c] = tri;
    0.5 * (f64::from(b.x - a.x) * f64::from(c.y - a.y)
        - f64::from(b.y - a.y) * f64::from(c.x - a.x))
}

fn triangles_total_area(tris: &[[Vec2; 3]]) -> f64 {
    tris.iter().map(|&t| triangle_signed_area(t).abs()).sum()
}

fn concave_l_poly(origin: Vec2) -> Polygon2D {
    Polygon2D::from_exterior(vec![
        origin + Vec2::new(0.0, 0.0),
        origin + Vec2::new(200.0, 0.0),
        origin + Vec2::new(200.0, 80.0),
        origin + Vec2::new(80.0, 80.0),
        origin + Vec2::new(80.0, 200.0),
        origin + Vec2::new(0.0, 200.0),
    ])
}

#[test]
fn boolean_set_identities_hold_for_concave_polygons() {
    let a = concave_l_poly(Vec2::new(0.0, 0.0));
    let b = concave_l_poly(Vec2::new(60.0, 40.0));

    let area_a = a.area();
    let area_b = b.area();
    assert!((area_a - 25_600.0).abs() < 1.0);
    assert!((area_b - 25_600.0).abs() < 1.0);

    let union = boolean_op(
        std::slice::from_ref(&a),
        std::slice::from_ref(&b),
        BooleanOp::Union,
    );
    let inter = boolean_op(
        std::slice::from_ref(&a),
        std::slice::from_ref(&b),
        BooleanOp::Intersection,
    );
    let diff_ab = boolean_op(
        std::slice::from_ref(&a),
        std::slice::from_ref(&b),
        BooleanOp::Difference,
    );
    let diff_ba = boolean_op(
        std::slice::from_ref(&b),
        std::slice::from_ref(&a),
        BooleanOp::Difference,
    );
    let xor = boolean_op(&[a], &[b], BooleanOp::Xor);

    let u_area: f64 = union.iter().map(Polygon2D::area).sum();
    let i_area: f64 = inter.iter().map(Polygon2D::area).sum();
    let dab_area: f64 = diff_ab.iter().map(Polygon2D::area).sum();
    let dba_area: f64 = diff_ba.iter().map(Polygon2D::area).sum();
    let x_area: f64 = xor.iter().map(Polygon2D::area).sum();

    // Inclusion-exclusion: |A ∪ B| + |A ∩ B| == |A| + |B|
    assert!((u_area + i_area - (area_a + area_b)).abs() < 2.0);
    // Symmetric difference: |A ⊕ B| == |A \ B| + |B \ A| == |A ∪ B| - |A ∩ B|
    assert!((x_area - (dab_area + dba_area)).abs() < 2.0);
    assert!((x_area - (u_area - i_area)).abs() < 2.0);
}

#[test]
fn boolean_handles_collinear_touching_edges_without_slivers() {
    let left = Polygon2D::rect(Vec2::new(0.0, 0.0), Vec2::new(100.0, 120.0));
    let right = Polygon2D::rect(Vec2::new(100.0, 0.0), Vec2::new(220.0, 120.0));

    let united = boolean_op(
        std::slice::from_ref(&left),
        std::slice::from_ref(&right),
        BooleanOp::Union,
    );
    assert_eq!(united.len(), 1);
    assert!(united[0].holes.is_empty());
    assert!((united[0].area() - 26_400.0).abs() < 1.0);

    let inter = boolean_op(
        std::slice::from_ref(&left),
        std::slice::from_ref(&right),
        BooleanOp::Intersection,
    );
    let inter_area: f64 = inter.iter().map(Polygon2D::area).sum();
    assert!(inter_area < 1.0);

    let diff = boolean_op(&[left], &[right], BooleanOp::Difference);
    assert_eq!(diff.len(), 1);
    assert!((diff[0].area() - 12_000.0).abs() < 1.0);
}

#[test]
fn boolean_with_interior_holes_preserves_topology_and_determinism() {
    let outer = Polygon2D::rect(Vec2::new(0.0, 0.0), Vec2::new(400.0, 400.0));
    let h1 = Polygon2D::rect(Vec2::new(50.0, 50.0), Vec2::new(150.0, 150.0));
    let h2 = Polygon2D::rect(Vec2::new(250.0, 220.0), Vec2::new(350.0, 340.0));

    let carved_a = boolean_op(
        std::slice::from_ref(&outer),
        &[h1.clone(), h2.clone()],
        BooleanOp::Difference,
    );
    let carved_b = boolean_op(&[outer], &[h1, h2], BooleanOp::Difference);
    // Exact fixed-point determinism
    assert_eq!(carved_a, carved_b);
    assert_eq!(carved_a.len(), 1);
    assert_eq!(carved_a[0].holes.len(), 2);

    let expected_area = 400.0 * 400.0 - 100.0 * 100.0 - 100.0 * 120.0;
    assert!((carved_a[0].area() - expected_area).abs() < 1.0);

    // Unioning a bridge across hole 1 partially fills it and shrinks total hole area
    let patch = Polygon2D::rect(Vec2::new(50.0, 50.0), Vec2::new(100.0, 150.0));
    let patched = boolean_op(&carved_a, &[patch], BooleanOp::Union);
    assert_eq!(patched.len(), 1);
    assert!((patched[0].area() - (expected_area + 5_000.0)).abs() < 1.0);
    assert!(patched[0].contains_point(Vec2::new(75.0, 100.0)));
    assert!(!patched[0].contains_point(Vec2::new(125.0, 100.0)));
}

#[test]
fn triangulation_preserves_count_winding_and_area_for_concave_and_holed_polygons() {
    // 1. Simple convex rect -> 2 triangles
    let rect = Polygon2D::rect(Vec2::new(10.0, 20.0), Vec2::new(110.0, 170.0));
    let rect_tris = triangulate_polygon(&rect);
    assert_eq!(rect_tris.len(), 2);
    assert!((triangles_total_area(&rect_tris) - 15_000.0).abs() < 1.0);
    assert!(rect_tris.iter().all(|&t| triangle_signed_area(t) > 0.0));

    // 2. Concave U-shape (8 vertices -> exactly 6 triangles), both windings
    let mut u_ring = vec![
        Vec2::new(0.0, 0.0),
        Vec2::new(240.0, 0.0),
        Vec2::new(240.0, 200.0),
        Vec2::new(180.0, 200.0),
        Vec2::new(180.0, 60.0),
        Vec2::new(60.0, 60.0),
        Vec2::new(60.0, 200.0),
        Vec2::new(0.0, 200.0),
    ];
    let u_ccw = Polygon2D::from_exterior(u_ring.clone());
    u_ring.reverse();
    let u_cw = Polygon2D::from_exterior(u_ring);

    for u_poly in [&u_ccw, &u_cw] {
        let tris = triangulate_polygon(u_poly);
        assert_eq!(tris.len(), 6);
        assert!((triangles_total_area(&tris) - u_poly.area()).abs() < 1.0);
        assert!(tris.iter().all(|&t| triangle_signed_area(t) > 0.0));
        for [a, b, c] in tris {
            let centroid = (a + b + c) / 3.0;
            assert!(u_poly.contains_point(centroid));
        }
    }

    // 3. Polygon with 3 interior holes -> exact area & zero triangles inside holes
    let outer = Polygon2D::rect(Vec2::new(0.0, 0.0), Vec2::new(500.0, 400.0));
    let holes = vec![
        Polygon2D::rect(Vec2::new(40.0, 40.0), Vec2::new(120.0, 120.0)),
        Polygon2D::rect(Vec2::new(200.0, 60.0), Vec2::new(280.0, 180.0)),
        Polygon2D::rect(Vec2::new(340.0, 220.0), Vec2::new(450.0, 340.0)),
    ];
    let carved = boolean_op(&[outer], &holes, BooleanOp::Difference);
    assert_eq!(carved.len(), 1);
    let poly = &carved[0];
    assert_eq!(poly.holes.len(), 3);

    let tris = triangulate_polygon(poly);
    assert!(!tris.is_empty());
    assert!((triangles_total_area(&tris) - poly.area()).abs() < 2.0);
    for [a, b, c] in tris {
        let centroid = (a + b + c) / 3.0;
        assert!(poly.contains_point(centroid));
    }

    // 4. Degenerate inputs never panic
    assert!(triangulate_polygon(&Polygon2D::default()).is_empty());
    assert!(triangulate_polygon(&Polygon2D::from_exterior(vec![Vec2::ZERO, Vec2::X])).is_empty());
    assert!(
        triangulate_polygon(&Polygon2D::from_exterior(vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(50.0, 0.0),
            Vec2::new(100.0, 0.0),
        ]))
        .is_empty()
    );
}
