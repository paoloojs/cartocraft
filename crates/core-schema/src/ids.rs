//! Strongly-typed numeric identifiers used across documents, history, and asset indexes.

use serde::{Deserialize, Serialize};

/// Unique identifier for a scene entity (wall, light, stamp, token, region, etc.).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
pub struct EntityId(pub u64);

/// Unique identifier for a vertical elevation level inside a scene (`0..63` bit index).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
pub struct LevelId(pub u8);

impl LevelId {
    /// Returns the single-bit mask corresponding to this vertical level (`1 << self.0`).
    #[must_use]
    pub const fn bit(self) -> u64 {
        1u64 << (self.0 & 63)
    }
}

/// Unique identifier for a compositing layer/sheet inside a scene.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
pub struct LayerId(pub u32);

/// Unique identifier for a scene inside an Atlas.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
pub struct SceneId(pub u64);

/// Content-addressed or catalog-local identifier for an indexed asset.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
pub struct AssetId(pub u64);

/// Identifier for an indexed asset pack (`.cpack` or external archive).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
pub struct PackId(pub u64);

/// Monotonic MVCC undo/redo generation stamp.
pub type GenId = u32;
