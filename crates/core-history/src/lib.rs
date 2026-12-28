#![forbid(unsafe_code)]
//! Deterministic, mandatory Undo/Redo & Snapshot engines for CartoCraft:
//! - [`MvccArena`]: O(1) generational MVCC arena for vector entities (inspired by CAD generational history).
//! - [`DirtyRectHistory`]: LZ4-compressed `256×256` tile delta history for large raster masks.

pub mod mvcc;
pub mod raster;

pub use mvcc::{HistoryError, MvccArena, MvccTx, NamedSnapshot, VersionedRecord};
pub use raster::{DirtyRectHistory, RasterDelta, TILE_SIZE, TileCoord};
