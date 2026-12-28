//! Property-based invariant tests (`proptest`) for `core-geom`:
//! verifies exact integer polygon booleans and triangulation area conservation
//! across arbitrary rectangles and simple convex polygons.

use core_geom::booleans::boolean_op;
use core_geom::{BooleanOp, Polygon2D, triangulate_polygon};
use glam::Vec2;
use proptest::prelude::*;

fn rect_strategy() -> impl Strategy<Value = Polygon2D> {
    (-1500i32..1500, -1500i32..1500, 20i32..500, 20i32..500).prop_map(|(x, y, w, h)| {
        Polygon2D::rect(
            Vec2::new(x as f32, y as f32),
            Vec2::new((x + w) as f32, (y + h) as f32),
        )
    })
}

fn convex_polygon_strategy() -> impl Strategy<Value = Polygon2D> {
    (
        -800i32..800,
        -800i32..800,
        prop::collection::vec(30i32..240, 3..=8),
    )
        .prop_map(|(cx, cy, radii)| {
            let n = radii.len();
            let center = Vec2::new(cx as f32, cy as f32);
            let step = std::f32::consts::TAU / n as f32;
            let ring = radii
                .into_iter()
                .enumerate()
                .map(|(i, r)| {
                    let ang = i as f32 * step;
                    center + Vec2::new(ang.cos(), ang.sin()) * (r as f32)
                })
                .collect();
            Polygon2D::from_exterior(ring)
        })
}

fn triangle_area(tri: [Vec2; 3]) -> f64 {
    let [a, b, c] = tri;
    0.5 * (f64::from(b.x - a.x) * f64::from(c.y - a.y)
        - f64::from(b.y - a.y) * f64::from(c.x - a.x))
    .abs()
}

fn assert_valid_boolean_outputs(polys: &[Polygon2D]) -> Result<(), TestCaseError> {
    for poly in polys {
        for &p in &poly.exterior {
            prop_assert!(p.x.is_finite() && p.y.is_finite());
        }
        for hole in &poly.holes {
            for &p in hole {
                prop_assert!(p.x.is_finite() && p.y.is_finite());
            }
        }
        let net_area = poly.area();
        if net_area > 4.0 {
            let tris = triangulate_polygon(poly);
            prop_assert!(!tris.is_empty());
            let mut sum_area = 0.0f64;
            for &tri in &tris {
                for p in tri {
                    prop_assert!(p.x.is_finite() && p.y.is_finite());
                }
                let a = triangle_area(tri);
                prop_assert!(a >= 0.0);
                sum_area += a;
            }
            let tol = (net_area * 0.01).max(2.0);
            prop_assert!(
                (sum_area - net_area).abs() <= tol,
                "triangulated area {sum_area} differed from polygon net area {net_area}"
            );
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn rect_booleans_satisfy_set_identities_and_triangulate_cleanly(
        a in rect_strategy(),
        b in rect_strategy(),
    ) {
        let area_a = a.area();
        let area_b = b.area();

        let union = boolean_op(std::slice::from_ref(&a), std::slice::from_ref(&b), BooleanOp::Union);
        let inter = boolean_op(std::slice::from_ref(&a), std::slice::from_ref(&b), BooleanOp::Intersection);
        let diff = boolean_op(std::slice::from_ref(&a), std::slice::from_ref(&b), BooleanOp::Difference);
        let xor = boolean_op(&[a], &[b], BooleanOp::Xor);

        assert_valid_boolean_outputs(&union)?;
        assert_valid_boolean_outputs(&inter)?;
        assert_valid_boolean_outputs(&diff)?;
        assert_valid_boolean_outputs(&xor)?;

        let u_area: f64 = union.iter().map(Polygon2D::area).sum();
        let i_area: f64 = inter.iter().map(Polygon2D::area).sum();
        let d_area: f64 = diff.iter().map(Polygon2D::area).sum();
        let x_area: f64 = xor.iter().map(Polygon2D::area).sum();

        prop_assert!((u_area + i_area - (area_a + area_b)).abs() < 2.0);
        prop_assert!((d_area + i_area - area_a).abs() < 2.0);
        prop_assert!((x_area - (u_area - i_area)).abs() < 2.0);
    }

    #[test]
    fn simple_polygon_booleans_never_panic_and_preserve_triangulated_area(
        a in convex_polygon_strategy(),
        b in convex_polygon_strategy(),
    ) {
        for op in [
            BooleanOp::Union,
            BooleanOp::Difference,
            BooleanOp::Intersection,
            BooleanOp::Xor,
        ] {
            let res = boolean_op(std::slice::from_ref(&a), std::slice::from_ref(&b), op);
            assert_valid_boolean_outputs(&res)?;
        }
    }
}
