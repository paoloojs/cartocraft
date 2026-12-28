//! Self-contained JSON clipboard bundle structures for Copy / Paste / Duplicate workflows.

use crate::atlas::SCHEMA_VERSION;
use crate::entities::EntityPayload;
use crate::ids::LayerId;
use serde::{Deserialize, Serialize};

/// A single entity entry serialized into the JSON clipboard.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClipboardEntry {
    /// Owning compositing layer identifier.
    pub layer_id: LayerId,
    /// Bitmask of vertical levels on which this entity appears.
    pub levels_mask: u64,
    /// Cloned leaf entity payload (never a raw `Group` referencing stale IDs).
    pub payload: EntityPayload,
}

/// Group definition preserved across clipboard copy/paste using indices into [`ClipboardBundle::entries`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardGroup {
    /// Group display name.
    pub name: String,
    /// Owning layer identifier for the group container.
    pub layer_id: LayerId,
    /// Bitmask of vertical levels for the group container.
    pub levels_mask: u64,
    /// Indices into [`ClipboardBundle::entries`] that belong to this group.
    pub member_indices: Vec<usize>,
}

/// Self-contained JSON clipboard payload for Copy / Paste / Duplicate workflows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClipboardBundle {
    /// Schema version matching [`SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Copied leaf entities.
    pub entries: Vec<ClipboardEntry>,
    /// Preserved top-level group memberships over `entries`.
    #[serde(default)]
    pub groups: Vec<ClipboardGroup>,
}

impl ClipboardBundle {
    /// Creates a new clipboard bundle stamped with the current [`SCHEMA_VERSION`].
    #[must_use]
    pub const fn new(entries: Vec<ClipboardEntry>, groups: Vec<ClipboardGroup>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            entries,
            groups,
        }
    }

    /// Serializes this clipboard bundle into compact JSON text.
    ///
    /// # Errors
    /// Returns [`serde_json::Error`] if serialization fails.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// Deserializes a clipboard bundle from JSON text.
    ///
    /// # Errors
    /// Returns [`serde_json::Error`] if the text is not a valid [`ClipboardBundle`].
    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(raw)
    }
}
