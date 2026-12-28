//! Native open `.cmap` container codec (magic header + LZ4-compressed JSON payload)
//! with crash-safe atomic file replacement on native targets.

use core_schema::SceneDocument;
use lz4_flex::block::{compress_prepend_size, decompress_size_prepended};
use thiserror::Error;

/// 8-byte file signature identifying a CartoCraft scene container (`.cmap`).
pub const CMAP_MAGIC: &[u8; 8] = b"CMAP0001";

/// Errors returned while encoding, decoding, or saving map containers.
#[derive(Debug, Error)]
pub enum FormatError {
    /// Missing or unrecognized magic header.
    #[error("invalid container magic header")]
    InvalidMagic,
    /// Decompression failure.
    #[error("container decompression failed: {0}")]
    Decompress(String),
    /// JSON serialization/deserialization error.
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
    /// Base64 decoding error in interchange formats.
    #[error("base64 decode error: {0}")]
    Base64(#[from] base64::DecodeError),
    /// Filesystem I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Encodes a [`SceneDocument`] into a compact LZ4-compressed `.cmap` byte stream.
///
/// # Errors
/// Returns [`FormatError::Json`] if serialization fails.
pub fn encode_cmap(scene: &SceneDocument) -> Result<Vec<u8>, FormatError> {
    let json = serde_json::to_vec(scene)?;
    let compressed = compress_prepend_size(&json);
    let mut out = Vec::with_capacity(CMAP_MAGIC.len() + compressed.len());
    out.extend_from_slice(CMAP_MAGIC);
    out.extend_from_slice(&compressed);
    Ok(out)
}

/// Decodes a `.cmap` byte stream back into a [`SceneDocument`].
///
/// # Errors
/// Returns [`FormatError`] on bad magic, corrupted LZ4 data, or invalid schema JSON.
pub fn decode_cmap(bytes: &[u8]) -> Result<SceneDocument, FormatError> {
    if bytes.len() < CMAP_MAGIC.len() || &bytes[0..8] != CMAP_MAGIC {
        return Err(FormatError::InvalidMagic);
    }
    let raw = decompress_size_prepended(&bytes[8..])
        .map_err(|e| FormatError::Decompress(e.to_string()))?;
    let scene: SceneDocument = serde_json::from_slice(&raw)?;
    Ok(scene)
}

/// Atomically writes `bytes` to `path` (`temp file -> sync_all -> rename`) so a crash or
/// power loss can never truncate or corrupt an existing file in place.
///
/// # Errors
/// Returns [`FormatError::Io`] if creating, flushing, or renaming the sibling temp file fails.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_file_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<(), FormatError> {
    use std::io::Write;

    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    let file_name = path.file_name().map_or_else(
        || "export.tmp".to_string(),
        |s| s.to_string_lossy().into_owned(),
    );
    let tmp_path = parent.join(format!(".{file_name}.tmp"));

    {
        let mut tmp = std::fs::File::create(&tmp_path)?;
        tmp.write_all(bytes)?;
        tmp.sync_all()?;
    }

    std::fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Atomically writes a `.cmap` file to disk (`temp file -> sync_all -> rename`)
/// so a crash or power loss can never corrupt an existing user map.
///
/// # Errors
/// Returns [`FormatError`] if serialization, flushing, or atomic rename fails.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_cmap_atomic(path: &std::path::Path, scene: &SceneDocument) -> Result<(), FormatError> {
    let bytes = encode_cmap(scene)?;
    write_file_atomic(path, &bytes)
}

/// Reads and decodes a `.cmap` file from disk.
///
/// # Errors
/// Returns [`FormatError`] if reading or decoding fails.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_cmap_file(path: &std::path::Path) -> Result<SceneDocument, FormatError> {
    let bytes = std::fs::read(path)?;
    decode_cmap(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_schema::SceneId;

    #[test]
    fn cmap_encode_decode_round_trip() {
        let scene = SceneDocument::new_tactical(SceneId(42), "Crypt Level 1", 2048, 1536);
        let bytes = encode_cmap(&scene).expect("encode");
        assert!(bytes.starts_with(CMAP_MAGIC));
        let decoded = decode_cmap(&bytes).expect("decode");
        assert_eq!(decoded, scene);
    }
}
