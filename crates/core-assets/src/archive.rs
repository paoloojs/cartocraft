//! Header-only zero-pixel-decode table-of-contents readers for binary asset archives.
//!
//! Reads only directory headers so massive packs (hundreds of megabytes) are indexed
//! in milliseconds without allocating or decoding image bytes.

use crate::catalog::AssetError;
use std::io::{Read, Seek};

/// A single member entry discovered in a packaged binary archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveEntry {
    /// Normalized virtual relative path (leading `res://` stripped).
    pub rel_path: String,
    /// Byte offset of payload from the start of the archive.
    pub offset: u64,
    /// Byte length of payload.
    pub size: u64,
}

/// Returns `true` if the file at `path` starts with the 4-byte `GDPC` archive signature.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn is_gdpc_file(path: &std::path::Path) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic).is_ok() && &magic == b"GDPC"
}

/// Parses the header directory of a standard `GDPC` v1/v2 pack archive without reading payloads.
///
/// # Errors
/// Returns [`AssetError::InvalidArchive`] if magic bytes, version, or table counts are malformed.
pub fn scan_gdpc_headers<R: Read + Seek>(mut reader: R) -> Result<Vec<ArchiveEntry>, AssetError> {
    let mut header = [0u8; 88];
    reader.read_exact(&mut header)?;

    if &header[0..4] != b"GDPC" {
        return Err(AssetError::InvalidArchive(
            "missing GDPC magic header".to_string(),
        ));
    }

    let pck_version = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
    if pck_version > 2 {
        return Err(AssetError::InvalidArchive(format!(
            "unsupported GDPC version {pck_version}"
        )));
    }

    let (file_base_offset, file_count) = if pck_version == 2 {
        // v2 stores flags (4B) + file_base (8B) inside the reserved area before count
        let mut extra = [0u8; 12];
        reader.read_exact(&mut extra)?;
        let base = u64::from_le_bytes([
            header[24], header[25], header[26], header[27], header[28], header[29], header[30],
            header[31],
        ]);
        let cnt = u32::from_le_bytes([extra[8], extra[9], extra[10], extra[11]]);
        (base, cnt)
    } else {
        let cnt = u32::from_le_bytes([header[84], header[85], header[86], header[87]]);
        (0u64, cnt)
    };

    if file_count > 500_000 {
        return Err(AssetError::InvalidArchive(format!(
            "implausible archive entry count {file_count}"
        )));
    }

    let mut entries = Vec::with_capacity((file_count as usize).min(65_536));
    let mut len_buf = [0u8; 4];
    let mut meta_buf = [0u8; 32]; // offset(8) + size(8) + md5(16)
    let mut v2_flags_buf = [0u8; 4];

    for _ in 0..file_count {
        reader.read_exact(&mut len_buf)?;
        let path_len = u32::from_le_bytes(len_buf) as usize;
        if path_len == 0 || path_len > 4096 {
            return Err(AssetError::InvalidArchive(format!(
                "invalid path length {path_len}"
            )));
        }
        let mut path_bytes = vec![0u8; path_len];
        reader.read_exact(&mut path_bytes)?;
        while path_bytes.last() == Some(&0) {
            path_bytes.pop();
        }
        let raw_path = String::from_utf8_lossy(&path_bytes).into_owned();
        let rel_path = raw_path
            .strip_prefix("res://")
            .unwrap_or(&raw_path)
            .replace('\\', "/");

        reader.read_exact(&mut meta_buf)?;
        if pck_version == 2 {
            reader.read_exact(&mut v2_flags_buf)?;
        }

        let offset = u64::from_le_bytes([
            meta_buf[0],
            meta_buf[1],
            meta_buf[2],
            meta_buf[3],
            meta_buf[4],
            meta_buf[5],
            meta_buf[6],
            meta_buf[7],
        ])
        .saturating_add(file_base_offset);
        let size = u64::from_le_bytes([
            meta_buf[8],
            meta_buf[9],
            meta_buf[10],
            meta_buf[11],
            meta_buf[12],
            meta_buf[13],
            meta_buf[14],
            meta_buf[15],
        ]);

        entries.push(ArchiveEntry {
            rel_path,
            offset,
            size,
        });
    }

    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn parses_synthetic_gdpc_v1_archive_without_reading_payloads() {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"GDPC");
        buf.extend_from_slice(&1u32.to_le_bytes()); // version 1
        buf.extend_from_slice(&3u32.to_le_bytes()); // major
        buf.extend_from_slice(&4u32.to_le_bytes()); // minor
        buf.extend_from_slice(&2u32.to_le_bytes()); // patch
        buf.extend_from_slice(&[0u8; 64]); // reserved
        buf.extend_from_slice(&2u32.to_le_bytes()); // 2 entries

        for (name, offset, size) in [
            ("res://textures/objects/chair.png", 4096u64, 1234u64),
            ("res://textures/terrain/grass.png", 8192u64, 5678u64),
        ] {
            let b = name.as_bytes();
            buf.extend_from_slice(&(b.len() as u32).to_le_bytes());
            buf.extend_from_slice(b);
            buf.extend_from_slice(&offset.to_le_bytes());
            buf.extend_from_slice(&size.to_le_bytes());
            buf.extend_from_slice(&[0u8; 16]); // md5
        }

        let entries = scan_gdpc_headers(Cursor::new(buf)).expect("valid gdpc");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].rel_path, "textures/objects/chair.png");
        assert_eq!(entries[0].offset, 4096);
        assert_eq!(entries[1].size, 5678);
    }
}
