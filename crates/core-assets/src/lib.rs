#![forbid(unsafe_code)]
//! Zero-wait asynchronous asset library indexing and catalog search.
//!
//! On native targets, [`NativeAssetIndex`] maintains an incremental SQLite WAL +
//! FTS5 database and scans asset folders and packaged binary archives (`GDPC` / `.cpack`)
//! on background `rayon` threads without decoding texture pixels on the UI thread.
//! On WebAssembly targets, [`MemoryAssetCatalog`] provides the same search API in memory.

pub mod archive;
pub mod catalog;

#[cfg(not(target_arch = "wasm32"))]
pub mod native_index;

#[cfg(not(target_arch = "wasm32"))]
pub use archive::is_gdpc_file;
pub use archive::{ArchiveEntry, scan_gdpc_headers};
pub use catalog::{AssetCategory, AssetEntry, AssetError, MemoryAssetCatalog, PackMetadata};

#[cfg(not(target_arch = "wasm32"))]
pub use native_index::{IndexProgress, NativeAssetIndex};
