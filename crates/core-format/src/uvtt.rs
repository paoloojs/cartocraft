//! Clean-room Universal VTT (`.dd2vtt`) JSON interchange importer and exporter.
//!
//! Translates grid resolution, embedded map image, wall polylines, doors/portals,
//! point lights, and ambient environment color to and from [`SceneDocument`].

use crate::cmap::FormatError;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use core_geom::{DoorState, SenseBlock, WallDirection};
use core_math::{DistanceMetric, GridKind, GridSpec};
use core_schema::{
    ColorRgba, EntityId, EntityPayload, LayerId, LightEntity, PortalEntity, PortalKind,
    SceneDocument, SceneId, WallEntity,
};
use glam::Vec2;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UvttPoint {
    x: f32,
    y: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UvttResolution {
    map_origin: UvttPoint,
    map_size: UvttPoint,
    pixels_per_grid: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UvttPortal {
    position: UvttPoint,
    bounds: Vec<UvttPoint>,
    #[serde(default)]
    rotation: f32,
    #[serde(default = "default_true")]
    closed: bool,
    #[serde(default)]
    freestanding: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UvttLight {
    position: UvttPoint,
    range: f32,
    intensity: f32,
    color: String,
    #[serde(default = "default_true")]
    shadows: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UvttEnvironment {
    #[serde(default)]
    baked_lighting: bool,
    #[serde(default)]
    ambient_light: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UvttDocument {
    #[serde(default = "default_format_ver")]
    format: f32,
    resolution: UvttResolution,
    #[serde(default)]
    line_of_sight: Vec<Vec<UvttPoint>>,
    #[serde(default)]
    objects_line_of_sight: Vec<Vec<UvttPoint>>,
    #[serde(default)]
    portals: Vec<UvttPortal>,
    #[serde(default)]
    lights: Vec<UvttLight>,
    #[serde(default)]
    environment: Option<UvttEnvironment>,
    #[serde(default)]
    image: String,
}

const fn default_true() -> bool {
    true
}

const fn default_format_ver() -> f32 {
    0.3
}

/// Imports a Universal VTT JSON document (`.dd2vtt`) into a native [`SceneDocument`].
///
/// # Errors
/// Returns [`FormatError`] if JSON or embedded base64 image data is malformed.
pub fn import_uvtt_json(
    name: impl Into<String>,
    json_str: &str,
) -> Result<SceneDocument, FormatError> {
    let uvtt: UvttDocument = serde_json::from_str(json_str)?;
    let ppg = uvtt.resolution.pixels_per_grid.max(1.0);
    let width = (uvtt.resolution.map_size.x.max(1.0) * ppg).round() as u32;
    let height = (uvtt.resolution.map_size.y.max(1.0) * ppg).round() as u32;
    let origin = Vec2::new(uvtt.resolution.map_origin.x, uvtt.resolution.map_origin.y);

    let mut scene = SceneDocument::new_tactical(SceneId(1), name, width, height);
    scene.grid = GridSpec {
        kind: GridKind::Square,
        cell_size: ppg,
        offset: Vec2::ZERO,
        units_per_cell: 5.0,
        metric: DistanceMetric::Chebyshev,
    };

    if !uvtt.image.trim().is_empty() {
        let decoded = BASE64.decode(uvtt.image.trim())?;
        scene.background_image_png = Some(decoded);
    }

    if let Some(env) = &uvtt.environment
        && let Some(hex) = &env.ambient_light
        && let Some(level) = scene.levels.first_mut()
    {
        level.ambient_light = parse_argb_or_rgb_hex(hex);
    }

    let obj_layer = LayerId(3);
    let mut next_id = 1u64;

    let to_px = |pt: &UvttPoint| -> Vec2 { (Vec2::new(pt.x, pt.y) - origin) * ppg };

    for chain in uvtt
        .line_of_sight
        .iter()
        .chain(uvtt.objects_line_of_sight.iter())
    {
        for pair in chain.windows(2) {
            let wall = WallEntity {
                a: to_px(&pair[0]),
                b: to_px(&pair[1]),
                sight: SenseBlock::Opaque,
                light: SenseBlock::Opaque,
                sound: SenseBlock::Opaque,
                blocks_move: true,
                direction: WallDirection::Both,
                generated_by_floor: None,
            };
            scene
                .entities
                .push((EntityId(next_id), obj_layer, 1, EntityPayload::Wall(wall)));
            next_id += 1;
        }
    }

    for portal in &uvtt.portals {
        if portal.bounds.len() >= 2 {
            let p = PortalEntity {
                a: to_px(&portal.bounds[0]),
                b: to_px(&portal.bounds[1]),
                state: if portal.closed {
                    DoorState::Closed
                } else {
                    DoorState::Open
                },
                asset: None,
                kind: PortalKind::Door,
                freestanding: portal.freestanding,
            };
            scene
                .entities
                .push((EntityId(next_id), obj_layer, 1, EntityPayload::Portal(p)));
            next_id += 1;
        }
    }

    for light in &uvtt.lights {
        let radius_px = light.range.max(0.1) * ppg;
        let l = LightEntity {
            position: to_px(&light.position),
            bright_radius: radius_px * 0.55,
            dim_radius: radius_px,
            color: parse_argb_or_rgb_hex(&light.color),
            intensity: light.intensity.clamp(0.0, 4.0),
            casts_shadows: light.shadows,
        };
        scene
            .entities
            .push((EntityId(next_id), obj_layer, 1, EntityPayload::Light(l)));
        next_id += 1;
    }

    Ok(scene)
}

/// Exports a [`SceneDocument`] back to Universal VTT v0.3 JSON format, embedding
/// `scene.background_image_png` when present.
///
/// # Errors
/// Returns [`FormatError::Json`] if serialization fails.
pub fn export_uvtt_json(scene: &SceneDocument) -> Result<String, FormatError> {
    export_uvtt_json_with_image(scene, scene.background_image_png.as_deref(), None)
}

/// Exports a [`SceneDocument`] to Universal VTT v0.3 JSON format with an explicit
/// rendered map image (PNG/WebP bytes encoded as base64) and optional scaled
/// `pixels_per_grid_override` matching the rendered image resolution.
///
/// # Errors
/// Returns [`FormatError::Json`] if serialization fails.
pub fn export_uvtt_json_with_image(
    scene: &SceneDocument,
    rendered_image_bytes: Option<&[u8]>,
    pixels_per_grid_override: Option<f32>,
) -> Result<String, FormatError> {
    let base_ppg = scene.grid.safe_cell_size();
    let export_ppg = pixels_per_grid_override
        .filter(|v| v.is_finite() && *v >= 1.0)
        .unwrap_or(base_ppg);
    let mut line_of_sight = Vec::new();
    let mut portals = Vec::new();
    let mut lights = Vec::new();

    for (_, _, _, payload) in &scene.entities {
        match payload {
            EntityPayload::Wall(w) => {
                line_of_sight.push(vec![
                    UvttPoint {
                        x: w.a.x / base_ppg,
                        y: w.a.y / base_ppg,
                    },
                    UvttPoint {
                        x: w.b.x / base_ppg,
                        y: w.b.y / base_ppg,
                    },
                ]);
            }
            EntityPayload::Portal(p) => {
                let mid = (p.a + p.b) * 0.5;
                portals.push(UvttPortal {
                    position: UvttPoint {
                        x: mid.x / base_ppg,
                        y: mid.y / base_ppg,
                    },
                    bounds: vec![
                        UvttPoint {
                            x: p.a.x / base_ppg,
                            y: p.a.y / base_ppg,
                        },
                        UvttPoint {
                            x: p.b.x / base_ppg,
                            y: p.b.y / base_ppg,
                        },
                    ],
                    rotation: (p.b - p.a).y.atan2((p.b - p.a).x),
                    closed: !matches!(p.state, DoorState::Open),
                    freestanding: p.freestanding,
                });
            }
            EntityPayload::Light(l) => {
                lights.push(UvttLight {
                    position: UvttPoint {
                        x: l.position.x / base_ppg,
                        y: l.position.y / base_ppg,
                    },
                    range: l.dim_radius / base_ppg,
                    intensity: l.intensity,
                    color: format_argb_hex(l.color),
                    shadows: l.casts_shadows,
                });
            }
            _ => {}
        }
    }

    let ambient = scene
        .levels
        .first()
        .map(|lv| format_argb_hex(lv.ambient_light));
    let image = rendered_image_bytes.map_or_else(String::new, |bytes| BASE64.encode(bytes));

    let doc = UvttDocument {
        format: 0.3,
        resolution: UvttResolution {
            map_origin: UvttPoint { x: 0.0, y: 0.0 },
            map_size: UvttPoint {
                x: scene.dimensions.0 as f32 / base_ppg,
                y: scene.dimensions.1 as f32 / base_ppg,
            },
            pixels_per_grid: export_ppg,
        },
        line_of_sight,
        objects_line_of_sight: Vec::new(),
        portals,
        lights,
        environment: Some(UvttEnvironment {
            baked_lighting: false,
            ambient_light: ambient,
        }),
        image,
    };

    Ok(serde_json::to_string_pretty(&doc)?)
}

/// Atomically writes a Universal VTT (`.dd2vtt`) JSON file with an optional rendered map image
/// (`temp file -> sync_all -> rename`).
///
/// # Errors
/// Returns [`FormatError`] if serialization or atomic file replacement fails.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_uvtt_atomic(
    path: &std::path::Path,
    scene: &SceneDocument,
    rendered_image_bytes: Option<&[u8]>,
    pixels_per_grid_override: Option<f32>,
) -> Result<(), FormatError> {
    let json = export_uvtt_json_with_image(scene, rendered_image_bytes, pixels_per_grid_override)?;
    crate::cmap::write_file_atomic(path, json.as_bytes())
}

fn parse_argb_or_rgb_hex(raw: &str) -> ColorRgba {
    let hex = raw.trim().trim_start_matches('#');
    let Ok(val) = u32::from_str_radix(hex, 16) else {
        return ColorRgba::WHITE;
    };
    if hex.len() == 8 {
        let a = ((val >> 24) & 0xFF) as f32 / 255.0;
        let r = ((val >> 16) & 0xFF) as f32 / 255.0;
        let g = ((val >> 8) & 0xFF) as f32 / 255.0;
        let b = (val & 0xFF) as f32 / 255.0;
        ColorRgba::new(r, g, b, a)
    } else {
        let r = ((val >> 16) & 0xFF) as f32 / 255.0;
        let g = ((val >> 8) & 0xFF) as f32 / 255.0;
        let b = (val & 0xFF) as f32 / 255.0;
        ColorRgba::new(r, g, b, 1.0)
    }
}

fn format_argb_hex(c: ColorRgba) -> String {
    let a = (c.a.clamp(0.0, 1.0) * 255.0).round() as u8;
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("{a:02x}{r:02x}{g:02x}{b:02x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uvtt_import_and_export_preserve_walls_portals_and_lights() {
        let sample = r#"{
            "format": 0.3,
            "resolution": {
                "map_origin": { "x": 0.0, "y": 0.0 },
                "map_size": { "x": 10.0, "y": 8.0 },
                "pixels_per_grid": 100.0
            },
            "line_of_sight": [
                [ { "x": 1.0, "y": 1.0 }, { "x": 5.0, "y": 1.0 }, { "x": 5.0, "y": 4.0 } ]
            ],
            "portals": [
                {
                    "position": { "x": 3.0, "y": 1.0 },
                    "bounds": [ { "x": 2.5, "y": 1.0 }, { "x": 3.5, "y": 1.0 } ],
                    "closed": true
                }
            ],
            "lights": [
                {
                    "position": { "x": 2.0, "y": 2.0 },
                    "range": 4.0,
                    "intensity": 1.2,
                    "color": "ffffaa44",
                    "shadows": true
                }
            ],
            "environment": { "ambient_light": "ff222638" },
            "image": ""
        }"#;

        let scene = import_uvtt_json("Dungeon Room", sample).expect("import uvtt");
        assert_eq!(scene.dimensions, (1000, 800));
        // 2 wall segments + 1 portal + 1 light
        assert_eq!(scene.entities.len(), 4);

        let exported = export_uvtt_json(&scene).expect("export uvtt");
        let reimported = import_uvtt_json("Dungeon Room 2", &exported).expect("reimport");
        assert_eq!(reimported.entities.len(), 4);
    }
}
