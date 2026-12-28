//! Clean-room parametric architectural roof geometry (`Gable`, `Hip`, `Dormer`)
//! with exact 3D facet normals, directional Lambertian sunlight shading, and cast shadows.

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// Architectural roof style supported by `RoofTool`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum RoofStyle {
    /// Two sloped planes meeting along a central ridge.
    #[default]
    Gable,
    /// Four sloped planes meeting along an inset ridge (collapses to pyramid when square).
    Hip,
    /// Base gable roof with projecting perpendicular gable dormers along both eaves.
    Dormer,
}

impl RoofStyle {
    /// All supported roof styles in display order.
    pub const ALL: [Self; 3] = [Self::Gable, Self::Hip, Self::Dormer];
}

/// Input parameters describing a parametric roof footprint and directional sun.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoofParams {
    /// World-space center of the roof footprint.
    pub center: Vec2,
    /// Full `(width, depth)` of the roof base footprint in world pixels.
    pub size: Vec2,
    /// Footprint orientation angle in radians.
    pub rotation_rad: f32,
    /// Roof architectural style (`Gable`, `Hip`, `Dormer`).
    pub style: RoofStyle,
    /// Slope pitch angle in degrees (`10.0..=75.0`).
    pub pitch_deg: f32,
    /// Eave overhang extension in world pixels (`0.0..=64.0`).
    pub overhang: f32,
    /// Number of dormer pairs when `style == RoofStyle::Dormer` (`1..=4`).
    pub dormer_count: u8,
    /// Directional sunlight azimuth in degrees (`0 = +X East`, `90 = +Y South`).
    pub sun_azimuth_deg: f32,
    /// Directional sunlight elevation above horizon in degrees (`5..=85`).
    pub sun_elevation_deg: f32,
}

/// A single planar roof slope facet with its 3D surface normal and computed sunlight factor.
#[derive(Debug, Clone, PartialEq)]
pub struct RoofFacet {
    /// World-space 2D polygon vertices of this roof plane (convex, 3 or 4 vertices).
    pub vertices: Vec<Vec2>,
    /// Outward 3D unit surface normal (Z points up out of the map plane).
    pub normal: Vec3,
    /// Directional Lambertian illumination multiplier (typically `0.42..=1.20`).
    pub light_factor: f32,
    /// `true` if this facet belongs to an elevated projecting dormer sub-roof.
    pub is_dormer: bool,
}

/// Fully evaluated architectural roof ready for rendering and hit-testing.
#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedRoof {
    /// Four world-space outer eave corners (including overhang) in clockwise order.
    pub footprint: [Vec2; 4],
    /// Directional cast ground shadow polygon shifted opposite the sun direction.
    pub shadow_polygon: Vec<Vec2>,
    /// Ordered roof facets (base planes first, projecting dormer facets on top).
    pub facets: Vec<RoofFacet>,
    /// Primary and dormer ridge crest lines.
    pub ridge_lines: Vec<(Vec2, Vec2)>,
    /// Hip/valley structural crease lines.
    pub crease_lines: Vec<(Vec2, Vec2)>,
    /// Normalized 3D directional sunlight vector (`+Z` upward).
    pub sun_direction: Vec3,
}

/// Computes the normalized 3D directional sun vector from azimuth and elevation degrees.
#[must_use]
pub fn sun_direction_3d(azimuth_deg: f32, elevation_deg: f32) -> Vec3 {
    let az = azimuth_deg.to_radians();
    let el = elevation_deg.clamp(5.0, 89.0).to_radians();
    let cos_el = el.cos();
    Vec3::new(cos_el * az.cos(), cos_el * az.sin(), el.sin()).normalize()
}

/// Evaluates roof facet geometry, 3D normals, directional Lambertian lighting, ridges,
/// creases, and cast shadow polygon for `params`.
#[must_use]
pub fn evaluate_roof(params: RoofParams) -> EvaluatedRoof {
    let overhang = params.overhang.clamp(0.0, 64.0);
    let pitch = params.pitch_deg.clamp(10.0, 75.0).to_radians();
    let (sin_p, cos_p) = pitch.sin_cos();

    let raw_hw = params.size.x.abs().max(16.0) * 0.5 + overhang;
    let raw_hh = params.size.y.abs().max(16.0) * 0.5 + overhang;

    // Align canonical long axis (u) with the longer side of the footprint so the ridge
    // naturally runs along the building's primary span.
    let (hl, hs, eff_rot) = if raw_hw >= raw_hh {
        (raw_hw, raw_hh, params.rotation_rad)
    } else {
        (
            raw_hh,
            raw_hw,
            params.rotation_rad + std::f32::consts::FRAC_PI_2,
        )
    };

    let (sin_r, cos_r) = eff_rot.sin_cos();
    let to_world = |u: f32, v: f32| -> Vec2 {
        params.center + Vec2::new(u * cos_r - v * sin_r, u * sin_r + v * cos_r)
    };
    let normal_to_world = |nu: f32, nv: f32, nz: f32| -> Vec3 {
        Vec3::new(nu * cos_r - nv * sin_r, nu * sin_r + nv * cos_r, nz).normalize()
    };

    let sun_dir = sun_direction_3d(params.sun_azimuth_deg, params.sun_elevation_deg);
    let shade = |n: Vec3| -> f32 {
        let ndotl = n.dot(sun_dir).max(0.0);
        0.42 + 0.78 * ndotl
    };

    let c_tl = to_world(-hl, -hs);
    let c_tr = to_world(hl, -hs);
    let c_br = to_world(hl, hs);
    let c_bl = to_world(-hl, hs);
    let footprint = [c_tl, c_tr, c_br, c_bl];

    // Directional cast shadow shifted opposite the sun's horizontal projection
    let ridge_height = hs * pitch.tan();
    let el = params.sun_elevation_deg.clamp(5.0, 89.0).to_radians();
    let az = params.sun_azimuth_deg.to_radians();
    let shadow_len = (ridge_height * 0.55 / el.tan()).clamp(6.0, 120.0);
    let shadow_offset = Vec2::new(-az.cos(), -az.sin()) * shadow_len;
    let shadow_polygon = footprint.iter().map(|&p| p + shadow_offset).collect();

    let mut facets = Vec::new();
    let mut ridge_lines = Vec::new();
    let mut crease_lines = Vec::new();

    match params.style {
        RoofStyle::Gable | RoofStyle::Dormer => {
            let r_left = to_world(-hl, 0.0);
            let r_right = to_world(hl, 0.0);
            ridge_lines.push((r_left, r_right));

            let n_north = normal_to_world(0.0, -sin_p, cos_p);
            let n_south = normal_to_world(0.0, sin_p, cos_p);

            facets.push(RoofFacet {
                vertices: vec![c_tl, c_tr, r_right, r_left],
                normal: n_north,
                light_factor: shade(n_north),
                is_dormer: false,
            });
            facets.push(RoofFacet {
                vertices: vec![r_left, r_right, c_br, c_bl],
                normal: n_south,
                light_factor: shade(n_south),
                is_dormer: false,
            });

            if params.style == RoofStyle::Dormer {
                let count = params.dormer_count.clamp(1, 4) as usize;
                let span_u = hl * 1.65;
                let dw = (span_u / (count as f32 * 2.8)).min(hs * 0.42).max(6.0);
                let inner_v = hs * 0.14;
                let outer_v = hs * 0.88;

                let n_west = normal_to_world(-sin_p, 0.0, cos_p);
                let n_east = normal_to_world(sin_p, 0.0, cos_p);
                let light_west = shade(n_west);
                let light_east = shade(n_east);

                for i in 0..count {
                    let frac = (i as f32 + 0.5) / count as f32;
                    let cu = -hl * 0.825 + frac * span_u;

                    // Emit projecting gable dormer on both -v and +v slopes
                    for sign in [-1.0f32, 1.0f32] {
                        let v_in = sign * inner_v;
                        let v_out = sign * outer_v;

                        let ridge_in = to_world(cu, v_in);
                        let ridge_out = to_world(cu, v_out);
                        let eave_l = to_world(cu - dw, v_out);
                        let eave_r = to_world(cu + dw, v_out);
                        let valley_l =
                            to_world(cu - dw * 0.55, v_in + sign * (outer_v - inner_v) * 0.35);
                        let valley_r =
                            to_world(cu + dw * 0.55, v_in + sign * (outer_v - inner_v) * 0.35);

                        facets.push(RoofFacet {
                            vertices: vec![ridge_in, ridge_out, eave_l, valley_l],
                            normal: n_west,
                            light_factor: light_west,
                            is_dormer: true,
                        });
                        facets.push(RoofFacet {
                            vertices: vec![ridge_in, valley_r, eave_r, ridge_out],
                            normal: n_east,
                            light_factor: light_east,
                            is_dormer: true,
                        });

                        ridge_lines.push((ridge_in, ridge_out));
                        crease_lines.push((ridge_in, valley_l));
                        crease_lines.push((ridge_in, valley_r));
                        crease_lines.push((eave_l, ridge_out));
                        crease_lines.push((ridge_out, eave_r));
                    }
                }
            }
        }
        RoofStyle::Hip => {
            let ridge_half = (hl - hs).max(0.0);
            let r_left = to_world(-ridge_half, 0.0);
            let r_right = to_world(ridge_half, 0.0);

            if ridge_half > 1.0 {
                ridge_lines.push((r_left, r_right));
            }
            crease_lines.push((c_tl, r_left));
            crease_lines.push((c_bl, r_left));
            crease_lines.push((c_tr, r_right));
            crease_lines.push((c_br, r_right));

            let n_north = normal_to_world(0.0, -sin_p, cos_p);
            let n_south = normal_to_world(0.0, sin_p, cos_p);
            let n_west = normal_to_world(-sin_p, 0.0, cos_p);
            let n_east = normal_to_world(sin_p, 0.0, cos_p);

            let north_verts = if ridge_half > 1.0 {
                vec![c_tl, c_tr, r_right, r_left]
            } else {
                vec![c_tl, c_tr, r_left]
            };
            let south_verts = if ridge_half > 1.0 {
                vec![r_left, r_right, c_br, c_bl]
            } else {
                vec![r_left, c_br, c_bl]
            };

            facets.push(RoofFacet {
                vertices: north_verts,
                normal: n_north,
                light_factor: shade(n_north),
                is_dormer: false,
            });
            facets.push(RoofFacet {
                vertices: south_verts,
                normal: n_south,
                light_factor: shade(n_south),
                is_dormer: false,
            });
            facets.push(RoofFacet {
                vertices: vec![c_bl, c_tl, r_left],
                normal: n_west,
                light_factor: shade(n_west),
                is_dormer: false,
            });
            facets.push(RoofFacet {
                vertices: vec![c_tr, c_br, r_right],
                normal: n_east,
                light_factor: shade(n_east),
                is_dormer: false,
            });
        }
    }

    EvaluatedRoof {
        footprint,
        shadow_polygon,
        facets,
        ridge_lines,
        crease_lines,
        sun_direction: sun_dir,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_params(style: RoofStyle) -> RoofParams {
        RoofParams {
            center: Vec2::new(500.0, 400.0),
            size: Vec2::new(300.0, 180.0),
            rotation_rad: 0.0,
            style,
            pitch_deg: 35.0,
            overhang: 12.0,
            dormer_count: 2,
            sun_azimuth_deg: 225.0, // NW sunlight
            sun_elevation_deg: 45.0,
        }
    }

    #[test]
    fn gable_hip_and_dormer_generate_valid_facets_and_directional_shading() {
        let gable = evaluate_roof(base_params(RoofStyle::Gable));
        assert_eq!(gable.facets.len(), 2);
        assert_eq!(gable.ridge_lines.len(), 1);
        // Sun from NW (-X, -Y) illuminates the north-facing slope (-Y normal) brighter than south (+Y normal)
        assert!(gable.facets[0].light_factor > gable.facets[1].light_factor);

        let hip = evaluate_roof(base_params(RoofStyle::Hip));
        assert_eq!(hip.facets.len(), 4);
        assert_eq!(hip.crease_lines.len(), 4);
        // West hip (-X) should be brighter than East hip (+X) under NW sun
        assert!(hip.facets[2].light_factor > hip.facets[3].light_factor);

        let dormer = evaluate_roof(base_params(RoofStyle::Dormer));
        // 2 base slopes + 2 dormers * 2 sides * 2 facets = 10 facets
        assert_eq!(dormer.facets.len(), 10);
        assert_eq!(dormer.facets.iter().filter(|f| f.is_dormer).count(), 8);
    }

    #[test]
    fn square_hip_roof_collapses_cleanly_to_four_triangles() {
        let mut p = base_params(RoofStyle::Hip);
        p.size = Vec2::new(200.0, 200.0);
        let hip = evaluate_roof(p);
        assert_eq!(hip.facets.len(), 4);
        assert!(hip.ridge_lines.is_empty());
        assert!(hip.facets.iter().all(|f| f.vertices.len() == 3));
    }
}
