//! Top-level Atlas, Scene, Multi-Level, Composable Layer, and GPU Sheet Effect schemas.

use crate::entities::{ColorRgba, EntityPayload};
use crate::ids::{EntityId, LayerId, LevelId, SceneId};
use core_math::GridSpec;
use glam::Vec2;
use serde::{Deserialize, Serialize};

/// Current open schema version for `.cmap` and `.catlas` documents.
pub const SCHEMA_VERSION: u32 = 1;

/// Cartographic scale mode determining default tools and unit conventions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ScaleMode {
    /// Tactical battlemap scale (e.g., 5 ft / 1.5 m per cell, walls/lights/tokens).
    #[default]
    Tactical,
    /// Regional or continental overland scale (miles/km, coastlines, rivers, territories).
    Overland,
}

/// Hierarchical link connecting a sub-region of a parent scene to a detailed child scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetailLink {
    /// Parent scene containing the overview region.
    pub parent_scene: SceneId,
    /// Detailed child scene opened when zooming into this region.
    pub child_scene: SceneId,
    /// Bounding rectangle in parent world coordinates `(min, max)`.
    pub parent_bounds: (Vec2, Vec2),
    /// Human-readable label shown on pins/tooltips.
    pub label: String,
}

/// Hierarchical collection of linked multi-scale scenes (`.catlas`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AtlasDocument {
    /// Schema version.
    pub schema_version: u32,
    /// Atlas display title.
    pub title: String,
    /// Root scene opened first.
    pub root_scene: SceneId,
    /// All scenes owned by this atlas.
    pub scenes: Vec<SceneDocument>,
    /// Parent-child hierarchical detail links.
    pub detail_links: Vec<DetailLink>,
}

/// Vertical story/elevation plane inside a scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelDoc {
    /// Level slot identifier (`0..63`).
    pub id: LevelId,
    /// Display name (e.g. `"Ground Floor"`, `"Cellar"`, `"Roof"`).
    pub name: String,
    /// Lower vertical elevation bound in world units.
    pub elevation_bottom: f32,
    /// Upper vertical elevation bound in world units.
    pub elevation_top: f32,
    /// Optional ambient light color & intensity for this level.
    pub ambient_light: ColorRgba,
}

/// Five composable layer types unifying overland and battlemap workflows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayerKind {
    /// Solid canvas backdrop color.
    BaseColor,
    /// Sculptable landmass / elevation mask with SDF coastline & ripple effects.
    Land,
    /// Paintable texture/terrain splatting layer.
    Brush,
    /// Vector & stamp entity layer (walls, portals, props, lights, paths, territories, tokens).
    Object,
    /// Non-destructive color/atmospheric post-processing filter layer.
    Filter,
    /// Configurable grid overlay layer (can be ordered anywhere in the Z-stack).
    Grid,
}

/// 21 standard Porter-Duff / separable compositing blend modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum BlendMode {
    /// Standard alpha-over compositing.
    #[default]
    Normal,
    /// Lighten (`max`).
    Lighten,
    /// Darken (`min`).
    Darken,
    /// Multiply.
    Multiply,
    /// Divide.
    Divide,
    /// Average (`0.5 * (a + b)`).
    Average,
    /// Subtract.
    Subtract,
    /// Difference (`|a - b|`).
    Difference,
    /// Screen.
    Screen,
    /// Exclusion.
    Exclusion,
    /// Overlay.
    Overlay,
    /// Soft Light.
    SoftLight,
    /// Hard Light.
    HardLight,
    /// Color Dodge.
    ColorDodge,
    /// Color Burn.
    ColorBurn,
    /// Linear Dodge (Add).
    LinearDodge,
    /// Linear Burn.
    LinearBurn,
    /// Linear Light.
    LinearLight,
    /// Vivid Light.
    VividLight,
    /// Pin Light.
    PinLight,
    /// Glow.
    Glow,
}

/// Non-destructive GPU effect attached to any [`LayerDoc`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SheetEffect {
    /// Layer-wide compositing blend mode & opacity (`0.0..=1.0`).
    Blend {
        /// Compositing blend mode.
        mode: BlendMode,
        /// Opacity multiplier.
        opacity: f32,
    },
    /// Outer or inner glow driven by the layer's SDF.
    Glow {
        /// Glow tint color.
        color: ColorRgba,
        /// Radius in world pixels.
        radius: f32,
        /// Intensity multiplier.
        strength: f32,
        /// `true` for inner glow, `false` for outer glow.
        inside: bool,
    },
    /// Directional drop shadow or wall shadow.
    DirectionalShadow {
        /// Shadow tint & opacity.
        color: ColorRgba,
        /// Offset vector in world pixels.
        offset: Vec2,
        /// Blur radius in world pixels.
        blur_radius: f32,
    },
    /// Smooth alpha edge fade near boundaries.
    EdgeFade {
        /// Fade width in world pixels.
        width: f32,
        /// Inner opacity (`0.0..=1.0`).
        inner_opacity: f32,
        /// Outer opacity (`0.0..=1.0`).
        outer_opacity: f32,
    },
    /// Lighted bevel shading along geometry edges.
    LightedBevel {
        /// Bevel size in world pixels.
        size: f32,
        /// Intensity multiplier.
        strength: f32,
        /// Sun azimuth in degrees.
        sun_azimuth_deg: f32,
    },
    /// Hue / Saturation / Brightness / Contrast adjustment.
    Hsbc {
        /// Hue shift in degrees (`-180.0..=180.0`).
        hue_deg: f32,
        /// Saturation multiplier (`0.0..=2.0`).
        saturation: f32,
        /// Brightness offset (`-1.0..=1.0`).
        brightness: f32,
        /// Contrast multiplier (`0.0..=2.0`).
        contrast: f32,
    },
    /// Coastline / mask ripple rings driven by Eggers EDT SDF.
    CoastRipples {
        /// Ripple color.
        color: ColorRgba,
        /// Distance between concentric bands in pixels.
        spacing: f32,
        /// Number of ripple bands (`1..=6`).
        band_count: u8,
    },
}

/// A single compositing layer/sheet in a scene's Z-stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerDoc {
    /// Unique layer identifier.
    pub id: LayerId,
    /// Display name.
    pub name: String,
    /// Functional layer category.
    pub kind: LayerKind,
    /// Whether this layer is rendered.
    pub visible: bool,
    /// Whether editing is locked.
    pub locked: bool,
    /// Base opacity (`0.0..=1.0`).
    pub opacity: f32,
    /// Bitmask of vertical levels on which this layer is active.
    pub levels_mask: u64,
    /// Ordered chain of non-destructive GPU sheet effects.
    pub effects: Vec<SheetEffect>,
}

/// A self-contained multi-level scene document (`.cmap`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneDocument {
    /// Schema version.
    pub schema_version: u32,
    /// Unique scene identifier.
    pub id: SceneId,
    /// Human-readable scene title.
    pub name: String,
    /// Tactical or overland scale convention.
    pub scale_mode: ScaleMode,
    /// Scene pixel dimensions `(width, height)`.
    pub dimensions: (u32, u32),
    /// Grid geometry and distance measurement specification.
    pub grid: GridSpec,
    /// Optional embedded background raster image encoded as PNG/WebP bytes (base64 in JSON or binary chunk in `.cmap`).
    pub background_image_png: Option<Vec<u8>>,
    /// Vertical elevation levels (at least 1).
    pub levels: Vec<LevelDoc>,
    /// Ordered Z-stack of compositing layers (bottom to top).
    pub layers: Vec<LayerDoc>,
    /// Scene entities keyed with stable IDs.
    pub entities: Vec<(EntityId, LayerId, u64, EntityPayload)>,
}

impl SceneDocument {
    /// Creates a clean default tactical scene ready for editing or playback.
    #[must_use]
    pub fn new_tactical(id: SceneId, name: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            id,
            name: name.into(),
            scale_mode: ScaleMode::Tactical,
            dimensions: (width.max(64), height.max(64)),
            grid: GridSpec::default(),
            background_image_png: None,
            levels: vec![LevelDoc {
                id: LevelId(0),
                name: "Ground Floor".to_string(),
                elevation_bottom: 0.0,
                elevation_top: 10.0,
                ambient_light: ColorRgba::new(0.18, 0.20, 0.28, 1.0),
            }],
            layers: vec![
                LayerDoc {
                    id: LayerId(1),
                    name: "Background".to_string(),
                    kind: LayerKind::BaseColor,
                    visible: true,
                    locked: false,
                    opacity: 1.0,
                    levels_mask: u64::MAX,
                    effects: Vec::new(),
                },
                LayerDoc {
                    id: LayerId(2),
                    name: "Terrain & Floors".to_string(),
                    kind: LayerKind::Brush,
                    visible: true,
                    locked: false,
                    opacity: 1.0,
                    levels_mask: u64::MAX,
                    effects: Vec::new(),
                },
                LayerDoc {
                    id: LayerId(3),
                    name: "Structures & Props".to_string(),
                    kind: LayerKind::Object,
                    visible: true,
                    locked: false,
                    opacity: 1.0,
                    levels_mask: u64::MAX,
                    effects: Vec::new(),
                },
                LayerDoc {
                    id: LayerId(4),
                    name: "Grid".to_string(),
                    kind: LayerKind::Grid,
                    visible: true,
                    locked: false,
                    opacity: 0.35,
                    levels_mask: u64::MAX,
                    effects: Vec::new(),
                },
            ],
            entities: Vec::new(),
        }
    }
}
