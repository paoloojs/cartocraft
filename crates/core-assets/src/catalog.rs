//! Platform-agnostic asset metadata types, errors, and in-memory search catalog.

use core_schema::{AssetId, PackId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors returned by asset indexing and catalog queries.
#[derive(Debug, Error)]
pub enum AssetError {
    /// Underlying filesystem I/O failure.
    #[error("asset I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Invalid or unsupported archive header.
    #[error("invalid archive format: {0}")]
    InvalidArchive(String),
    /// Database error on native SQLite catalog.
    #[error("asset catalog database error: {0}")]
    Database(String),
}

/// High-level functional category assigned to an indexed asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AssetCategory {
    /// Generic prop, furniture, or decorative stamp.
    #[default]
    Object,
    /// Seamless ground/terrain/floor texture.
    Texture,
    /// Wall or border trim texture.
    Wall,
    /// Door, window, or portal sprite.
    Portal,
    /// Path, road, or linear trim texture.
    Path,
    /// Overland map symbol (mountain, tree, settlement).
    Symbol,
    /// Atmospheric overlay or lighting mask.
    Filter,
}

impl AssetCategory {
    /// Infers a default category from a normalized relative path string.
    #[must_use]
    pub fn infer_from_path(rel_path: &str) -> Self {
        let lower = rel_path.to_ascii_lowercase();
        if lower.contains("/walls/") || lower.contains("wall") {
            Self::Wall
        } else if lower.contains("/portals/") || lower.contains("door") || lower.contains("window")
        {
            Self::Portal
        } else if lower.contains("/paths/") || lower.contains("road") {
            Self::Path
        } else if lower.contains("/terrain/")
            || lower.contains("/textures/")
            || lower.contains("/tilesets/")
            || lower.contains("/floors/")
        {
            Self::Texture
        } else if lower.contains("/symbols/")
            || lower.contains("/mountains/")
            || lower.contains("/trees/")
        {
            Self::Symbol
        } else {
            Self::Object
        }
    }

    /// Encodes category as a compact stable string for SQLite storage.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Object => "object",
            Self::Texture => "texture",
            Self::Wall => "wall",
            Self::Portal => "portal",
            Self::Path => "path",
            Self::Symbol => "symbol",
            Self::Filter => "filter",
        }
    }

    /// Parses category from its SQLite string representation.
    #[must_use]
    pub fn parse(s: &str) -> Self {
        match s {
            "texture" => Self::Texture,
            "wall" => Self::Wall,
            "portal" => Self::Portal,
            "path" => Self::Path,
            "symbol" => Self::Symbol,
            "filter" => Self::Filter,
            _ => Self::Object,
        }
    }
}

/// Summary metadata for a registered asset pack or directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackMetadata {
    /// Stable pack ID.
    pub id: PackId,
    /// Display name of the pack.
    pub name: String,
    /// Source filesystem path or virtual URI.
    pub source_path: String,
    /// Total indexed entries belonging to this pack.
    pub asset_count: u64,
}

/// Single searchable asset entry stored in the catalog (no pixel bytes kept in RAM).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetEntry {
    /// Unique catalog asset ID.
    pub id: AssetId,
    /// Owning pack ID.
    pub pack_id: PackId,
    /// Display name (stem of filename).
    pub name: String,
    /// Relative path inside the pack or directory.
    pub rel_path: String,
    /// Category bucket.
    pub category: AssetCategory,
    /// Space-separated search tags.
    pub tags: String,
    /// Byte offset inside archive (`0` for loose files).
    pub byte_offset: u64,
    /// Byte size of the payload.
    pub byte_size: u64,
}

/// Lightweight in-memory catalog used on WebAssembly and in unit tests.
#[derive(Debug, Default, Clone)]
pub struct MemoryAssetCatalog {
    entries: Vec<AssetEntry>,
}

impl MemoryAssetCatalog {
    /// Creates an empty in-memory catalog.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts an asset entry.
    pub fn push(&mut self, entry: AssetEntry) {
        self.entries.push(entry);
    }

    /// Returns total indexed entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Case-insensitive substring search across name, path, and tags.
    #[must_use]
    pub fn search(&self, query: &str, limit: usize) -> Vec<AssetEntry> {
        let q = query.trim().to_ascii_lowercase();
        self.entries
            .iter()
            .filter(|e| {
                q.is_empty()
                    || e.name.to_ascii_lowercase().contains(&q)
                    || e.tags.to_ascii_lowercase().contains(&q)
                    || e.rel_path.to_ascii_lowercase().contains(&q)
            })
            .take(limit)
            .cloned()
            .collect()
    }
}
