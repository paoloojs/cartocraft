//! Streaming PNG (RGBA8 + 16-bit Grayscale), WebP encoding, and native atomic file writers.

use crate::tiled_export::ExportError;
use std::io::Write;

/// Maximum pixel dimension permitted by the WebP bitstream specification (`2^14 - 1`).
pub const WEBP_MAX_DIMENSION: u32 = 16_383;

/// Default maximum RGBA8 assembly buffer budget for WebP (`384 MiB`), keeping total
/// peak RAM comfortably below `512 MiB` alongside tile and scene overhead.
pub const DEFAULT_WEBP_MAX_RAM_BYTES: usize = 384 * 1024 * 1024;

/// Streaming RGBA8 PNG encoder that writes scanline bands directly to `W` without
/// allocating a full-image framebuffer.
pub struct StreamingRgbaPng<W: Write> {
    writer: png::Writer<W>,
}

impl<W: Write> StreamingRgbaPng<W> {
    /// Initializes the PNG header for an `(width, height)` 8-bit RGBA image.
    ///
    /// # Errors
    /// Returns [`ExportError::PngEncode`] if header creation fails.
    pub fn new(sink: W, width: u32, height: u32) -> Result<Self, ExportError> {
        let mut encoder = png::Encoder::new(sink, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let writer = encoder
            .write_header()
            .map_err(|e| ExportError::PngEncode(e.to_string()))?;
        Ok(Self { writer })
    }

    /// Streams raw RGBA8 scanline bands via `f`, then finalizes the PNG stream.
    ///
    /// # Errors
    /// Returns [`ExportError`] on streaming or encoding errors.
    pub fn write_stream<F>(mut self, f: F) -> Result<(), ExportError>
    where
        F: FnOnce(&mut dyn Write) -> Result<(), ExportError>,
    {
        let mut stream = self
            .writer
            .stream_writer()
            .map_err(|e| ExportError::PngEncode(e.to_string()))?;
        f(&mut stream)?;
        stream
            .finish()
            .map_err(|e| ExportError::PngEncode(e.to_string()))?;
        Ok(())
    }
}

/// Streaming 16-bit grayscale (`L16`) PNG encoder for heightmap exports.
pub struct StreamingGray16Png<W: Write> {
    writer: png::Writer<W>,
}

impl<W: Write> StreamingGray16Png<W> {
    /// Initializes the PNG header for an `(width, height)` 16-bit grayscale image.
    ///
    /// # Errors
    /// Returns [`ExportError::PngEncode`] if header creation fails.
    pub fn new(sink: W, width: u32, height: u32) -> Result<Self, ExportError> {
        let mut encoder = png::Encoder::new(sink, width, height);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Sixteen);
        encoder.set_compression(png::Compression::Fast);
        let writer = encoder
            .write_header()
            .map_err(|e| ExportError::PngEncode(e.to_string()))?;
        Ok(Self { writer })
    }

    /// Streams big-endian `u16` grayscale rows via `f`, then finalizes the PNG stream.
    ///
    /// # Errors
    /// Returns [`ExportError`] on streaming or encoding errors.
    pub fn write_stream<F>(mut self, f: F) -> Result<(), ExportError>
    where
        F: FnOnce(&mut dyn Write) -> Result<(), ExportError>,
    {
        let mut stream = self
            .writer
            .stream_writer()
            .map_err(|e| ExportError::PngEncode(e.to_string()))?;
        f(&mut stream)?;
        stream
            .finish()
            .map_err(|e| ExportError::PngEncode(e.to_string()))?;
        Ok(())
    }
}

/// Converts a slice of `u16` height samples into PNG big-endian bytes into `scratch`
/// and writes them to `stream`.
///
/// # Errors
/// Returns [`ExportError::Io`] if writing to the PNG stream fails.
pub fn write_u16_band_be(
    stream: &mut dyn Write,
    band_u16: &[u16],
    row_width: usize,
    row_scratch: &mut Vec<u8>,
) -> Result<(), ExportError> {
    row_scratch.resize(row_width * 2, 0);
    for row in band_u16.chunks(row_width) {
        for (i, &val) in row.iter().enumerate() {
            let be = val.to_be_bytes();
            let dst = i * 2;
            if dst + 1 < row_scratch.len() {
                row_scratch[dst] = be[0];
                row_scratch[dst + 1] = be[1];
            }
        }
        stream.write_all(&row_scratch[..row.len() * 2])?;
    }
    Ok(())
}

/// Encodes an RGBA8 buffer as lossless WebP bytes.
///
/// # Errors
/// Returns [`ExportError::WebpLimitExceeded`] if dimensions or buffer size exceed WebP limits,
/// or [`ExportError::WebpEncode`] if encoding fails.
pub fn encode_webp_rgba8(
    width: u32,
    height: u32,
    rgba: &[u8],
    max_ram_bytes: usize,
) -> Result<Vec<u8>, ExportError> {
    let estimated_bytes = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    if width > WEBP_MAX_DIMENSION || height > WEBP_MAX_DIMENSION || estimated_bytes > max_ram_bytes
    {
        return Err(ExportError::WebpLimitExceeded {
            width,
            height,
            estimated_bytes,
            max_bytes: max_ram_bytes,
        });
    }
    let mut out = Vec::new();
    let encoder = image::codecs::webp::WebPEncoder::new_lossless(&mut out);
    encoder
        .encode(rgba, width, height, image::ExtendedColorType::Rgba8)
        .map_err(|e| ExportError::WebpEncode(e.to_string()))?;
    Ok(out)
}

/// Runs `write_fn` against a buffered sibling temporary file, flushes and calls `sync_all()`,
/// then atomically renames it into place at `path`.
///
/// # Errors
/// Returns [`ExportError`] if writing, flushing, or renaming fails.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_stream_atomic<F>(path: &std::path::Path, write_fn: F) -> Result<(), ExportError>
where
    F: FnOnce(&mut std::io::BufWriter<std::fs::File>) -> Result<(), ExportError>,
{
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    std::fs::create_dir_all(parent)?;
    let file_name = path.file_name().map_or_else(
        || "export.bin".to_string(),
        |s| s.to_string_lossy().into_owned(),
    );
    let tmp_path = parent.join(format!(".{file_name}.tmp"));

    let write_res = (|| -> Result<(), ExportError> {
        let file = std::fs::File::create(&tmp_path)?;
        let mut buf = std::io::BufWriter::with_capacity(256 * 1024, file);
        write_fn(&mut buf)?;
        buf.flush()?;
        let inner = buf
            .into_inner()
            .map_err(|e| ExportError::Io(e.into_error()))?;
        inner.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }

    std::fs::rename(&tmp_path, path)?;
    Ok(())
}
