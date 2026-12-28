//! Top-level Atlas, Scene, Multi-Level, Composable Layer, and GPU Sheet Effect schemas.

mod layers;
mod scene;
#[cfg(test)]
mod tests;

pub use layers::{BlendMode, LayerDoc, LayerKind, SheetEffect};
pub use scene::SceneDocument;

use crate::entities::ColorRgba;
use crate::ids::{LevelId, SceneId};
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
