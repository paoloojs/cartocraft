#![forbid(unsafe_code)]
//! Unified multi-scale data model for CartoCraft and CartoCraft VTT.
//!
//! Supports hierarchical Atlases (`.catlas`), multi-level tactical & overland
//! Scenes (`.cmap`), five composable layer types, GPU sheet effects, 8-slot
//! terrain splatting, Marching Squares cave/water surfaces, unified
//! regions/templates, and synced vs. local entity separation.

pub mod atlas;
pub mod entities;
pub mod ids;
pub mod ops;
pub mod terrain;

pub use atlas::{
    AtlasDocument, BlendMode, DetailLink, LayerDoc, LayerKind, LevelDoc, SCHEMA_VERSION, ScaleMode,
    SceneDocument, SheetEffect,
};
pub use core_geom::RoofStyle;
pub use entities::{
    ColorRgba, EntityPayload, FloorPolyEntity, GroupEntity, LabelEntity, LightEntity, PathEntity,
    PortalEntity, PortalKind, RegionEntity, RegionShape, RoofEntity, StampEntity, SyncScope,
    TerritoryEntity, TokenEntity, WallEntity,
};
pub use ids::{AssetId, EntityId, GenId, LayerId, LevelId, PackId, SceneId};
pub use ops::{ClipboardBundle, ClipboardEntry, ClipboardGroup, point_to_segment_distance};
pub use terrain::{
    BiomePreset, CaveSurfaceDoc, TERRAIN_SLOT_COUNT, TerrainSlot, TerrainSplatMap, TraceImageDoc,
    WaterSurfaceDoc,
};
