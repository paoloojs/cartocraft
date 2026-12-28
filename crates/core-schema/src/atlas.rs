//! Top-level Atlas, Scene, Multi-Level, Composable Layer, and GPU Sheet Effect schemas.

use crate::entities::{ColorRgba, EntityPayload};
use crate::ids::{EntityId, LayerId, LevelId, SceneId};
use crate::terrain::{
    BiomePreset, CaveSurfaceDoc, TerrainSplatMap, TraceImageDoc, WaterSurfaceDoc,
};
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

impl BlendMode {
    /// Complete ordered list of all 21 compositing blend modes.
    pub const ALL: [Self; 21] = [
        Self::Normal,
        Self::Lighten,
        Self::Darken,
        Self::Multiply,
        Self::Divide,
        Self::Average,
        Self::Subtract,
        Self::Difference,
        Self::Screen,
        Self::Exclusion,
        Self::Overlay,
        Self::SoftLight,
        Self::HardLight,
        Self::ColorDodge,
        Self::ColorBurn,
        Self::LinearDodge,
        Self::LinearBurn,
        Self::LinearLight,
        Self::VividLight,
        Self::PinLight,
        Self::Glow,
    ];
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

impl LayerDoc {
    /// Returns the active [`BlendMode`] for this layer (defaults to [`BlendMode::Normal`]).
    #[must_use]
    pub fn blend_mode(&self) -> BlendMode {
        self.effects
            .iter()
            .find_map(|e| match e {
                SheetEffect::Blend { mode, .. } => Some(*mode),
                _ => None,
            })
            .unwrap_or(BlendMode::Normal)
    }

    /// Sets the compositing [`BlendMode`] for this layer, updating or appending a [`SheetEffect::Blend`].
    pub fn set_blend_mode(&mut self, mode: BlendMode) {
        for effect in &mut self.effects {
            if let SheetEffect::Blend {
                mode: existing,
                opacity,
            } = effect
            {
                *existing = mode;
                *opacity = self.opacity;
                return;
            }
        }
        if mode != BlendMode::Normal {
            self.effects.push(SheetEffect::Blend {
                mode,
                opacity: self.opacity,
            });
        }
    }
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
    /// Optional 8-slot height-modulated terrain splat map (`TerrainBrush`).
    #[serde(default)]
    pub terrain: Option<TerrainSplatMap>,
    /// Optional animated UV water scalar field (`WaterBrush`).
    #[serde(default)]
    pub water: Option<WaterSurfaceDoc>,
    /// Optional Marching Squares cavern scalar field (`CaveBrush`).
    #[serde(default)]
    pub cave: Option<CaveSurfaceDoc>,
    /// Optional non-exportable reference blueprint image (`TraceImage`).
    #[serde(default)]
    pub trace_image: Option<TraceImageDoc>,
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
            terrain: Some(TerrainSplatMap::new(128, 96, BiomePreset::TemperateForest)),
            water: Some(WaterSurfaceDoc::new_for_scene(
                width.max(64),
                height.max(64),
                20.0,
            )),
            cave: Some(CaveSurfaceDoc::new_for_scene(
                width.max(64),
                height.max(64),
                20.0,
            )),
            trace_image: None,
        }
    }

    /// Looks up a layer by its stable [`LayerId`].
    #[must_use]
    pub fn layer_by_id(&self, id: LayerId) -> Option<&LayerDoc> {
        self.layers.iter().find(|l| l.id == id)
    }

    /// Mutably looks up a layer by its stable [`LayerId`].
    pub fn layer_by_id_mut(&mut self, id: LayerId) -> Option<&mut LayerDoc> {
        self.layers.iter_mut().find(|l| l.id == id)
    }

    /// Returns `true` if the layer exists (or is unspecified) and is visible on `level`.
    #[must_use]
    pub fn is_layer_visible(&self, id: LayerId, level: LevelId) -> bool {
        self.layer_by_id(id)
            .is_none_or(|l| l.visible && (l.levels_mask & level.bit()) != 0)
    }

    /// Returns `true` if entities on `id` can currently be selected and mutated.
    #[must_use]
    pub fn is_layer_editable(&self, id: LayerId, level: LevelId) -> bool {
        self.layer_by_id(id)
            .is_none_or(|l| l.visible && !l.locked && (l.levels_mask & level.bit()) != 0)
    }

    /// Appends a new layer to the top of the Z-stack and returns its allocated [`LayerId`].
    pub fn add_layer(&mut self, name: impl Into<String>, kind: LayerKind) -> LayerId {
        let next_id = self.layers.iter().map(|l| l.id.0).max().unwrap_or(0) + 1;
        let id = LayerId(next_id);
        self.layers.push(LayerDoc {
            id,
            name: name.into(),
            kind,
            visible: true,
            locked: false,
            opacity: if kind == LayerKind::Grid { 0.35 } else { 1.0 },
            levels_mask: u64::MAX,
            effects: Vec::new(),
        });
        id
    }

    /// Removes a layer by ID if more than one layer remains; returns `true` on removal.
    pub fn remove_layer(&mut self, id: LayerId) -> bool {
        if self.layers.len() <= 1 {
            return false;
        }
        if let Some(pos) = self.layers.iter().position(|l| l.id == id) {
            self.layers.remove(pos);
            true
        } else {
            false
        }
    }

    /// Moves a layer up (`delta > 0`) or down (`delta < 0`) in the Z-stack; returns `true` if moved.
    pub fn move_layer(&mut self, id: LayerId, delta: isize) -> bool {
        let Some(pos) = self.layers.iter().position(|l| l.id == id) else {
            return false;
        };
        let target = pos.saturating_add_signed(delta);
        if target >= self.layers.len() || target == pos {
            return false;
        }
        let item = self.layers.remove(pos);
        self.layers.insert(target, item);
        true
    }

    /// Allocates and appends a new vertical [`LevelDoc`] (up to 64 levels per scene).
    pub fn add_level(&mut self, name: impl Into<String>) -> Option<LevelId> {
        let used: u64 = self.levels.iter().fold(0u64, |acc, l| acc | l.id.bit());
        let free_slot = (0u8..64).find(|&i| (used & (1u64 << i)) == 0)?;
        let top = self
            .levels
            .iter()
            .map(|l| l.elevation_top)
            .fold(0.0f32, f32::max);
        let id = LevelId(free_slot);
        self.levels.push(LevelDoc {
            id,
            name: name.into(),
            elevation_bottom: top,
            elevation_top: top + 10.0,
            ambient_light: ColorRgba::new(0.20, 0.22, 0.30, 1.0),
        });
        Some(id)
    }

    /// Removes a vertical level if at least one other level remains; returns `true` on removal.
    pub fn remove_level(&mut self, id: LevelId) -> bool {
        if self.levels.len() <= 1 {
            return false;
        }
        if let Some(pos) = self.levels.iter().position(|l| l.id == id) {
            self.levels.remove(pos);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_and_level_management_preserves_invariants() {
        let mut scene = SceneDocument::new_tactical(SceneId(1), "Keep", 1024, 1024);
        let new_layer = scene.add_layer("Roof Details", LayerKind::Object);
        assert!(scene.move_layer(new_layer, -1));
        if let Some(layer) = scene.layer_by_id_mut(new_layer) {
            layer.set_blend_mode(BlendMode::Multiply);
            assert_eq!(layer.blend_mode(), BlendMode::Multiply);
        }
        assert!(scene.remove_layer(new_layer));

        let upper = scene.add_level("Upper Floor").expect("slot available");
        assert_eq!(upper, LevelId(1));
        assert_eq!(scene.levels.len(), 2);
        assert!(scene.remove_level(upper));
        assert!(!scene.remove_level(LevelId(0)));
    }
}
