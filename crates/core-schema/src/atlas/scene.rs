//! Multi-level [`SceneDocument`] container and layer/level management helpers.

use super::{LayerDoc, LayerKind, LevelDoc, SCHEMA_VERSION, ScaleMode};
use crate::entities::{ColorRgba, EntityPayload};
use crate::ids::{EntityId, LayerId, LevelId, SceneId};
use crate::terrain::{
    BiomePreset, CaveSurfaceDoc, TerrainSplatMap, TraceImageDoc, WaterSurfaceDoc,
};
use core_math::GridSpec;
use serde::{Deserialize, Serialize};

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
