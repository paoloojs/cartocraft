#![forbid(unsafe_code)]
//! Zero-wait asynchronous asset library indexing, procedural CC0 starter kit,
//! and LRU-budgeted asynchronous GPU texture/thumbnail decoding.
//!
//! On native targets, [`NativeAssetIndex`] maintains an incremental SQLite WAL +
//! FTS5 database and scans asset folders and packaged binary archives (`GDPC` / `.cpack`)
//! on background `rayon` threads without decoding texture pixels on the UI thread.
//! On WebAssembly targets, [`MemoryAssetCatalog`] provides the same search API in memory.

pub mod archive;
pub mod catalog;
pub mod procedural;
pub mod tex_cache;

#[cfg(not(target_arch = "wasm32"))]
pub mod native_index;

#[cfg(not(target_arch = "wasm32"))]
pub use archive::is_gdpc_file;
pub use archive::{ArchiveEntry, scan_gdpc_headers};
pub use catalog::{AssetCategory, AssetEntry, AssetError, MemoryAssetCatalog, PackMetadata};
pub use procedural::{
    BUILTIN_ASSET_ID_BASE, BUILTIN_PACK_ID, BuiltinStampKind, builtin_starter_entries,
    synthesize_builtin_rgba,
};
pub use tex_cache::{AsyncTextureWorker, DecodedImage, LruTextureBudget, TextureDecodeRequest};

#[cfg(not(target_arch = "wasm32"))]
pub use native_index::{IndexProgress, NativeAssetIndex};
