//! Asynchronous on-demand texture/thumbnail decoder with explicit LRU memory budgeting.
//!
//! Guarantees zero main-thread disk or image-decoding stalls: requests are dispatched to a
//! background worker on native targets (and synthesized lazily on WebAssembly) while an
//! [`LruTextureBudget`] caps resident GPU texture memory deterministically.

use crate::procedural::synthesize_builtin_rgba;
use core_schema::AssetId;
use std::collections::{HashMap, HashSet};

/// Decoded RGBA8 image payload ready for GPU texture upload.
#[derive(Debug, Clone)]
pub struct DecodedImage {
    /// Owning catalog asset ID.
    pub id: AssetId,
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Tightly packed RGBA8 pixel bytes (`len == width * height * 4`).
    pub rgba: Vec<u8>,
    /// `true` if downsampled specifically for the thumbnail browser grid.
    pub is_thumbnail: bool,
}

impl DecodedImage {
    /// Returns resident GPU memory footprint in bytes (uncompressed RGBA8).
    #[must_use]
    pub const fn byte_size(&self) -> usize {
        (self.width as usize) * (self.height as usize) * 4
    }
}

/// Request dispatched to [`AsyncTextureWorker`] for non-blocking decode.
#[derive(Debug, Clone)]
pub struct TextureDecodeRequest {
    /// Target asset ID.
    pub id: AssetId,
    /// Optional filesystem path of loose file or binary pack archive.
    pub source_path: Option<String>,
    /// Byte offset inside binary archive (`0` for loose files or built-ins).
    pub byte_offset: u64,
    /// Byte length inside binary archive (`0` for loose files or built-ins).
    pub byte_size: u64,
    /// Desired max dimension (`Some(96)` for thumbnails, `None` for full-res).
    pub thumbnail_max_dim: Option<u32>,
}

#[derive(Debug, Clone, Copy)]
struct ResidentEntry {
    bytes: usize,
    last_used_frame: u64,
}

/// Deterministic LRU memory budget tracker for uploaded GPU textures & thumbnails.
#[derive(Debug, Clone)]
pub struct LruTextureBudget {
    max_bytes: usize,
    used_bytes: usize,
    entries: HashMap<AssetId, ResidentEntry>,
}

impl LruTextureBudget {
    /// Creates an LRU tracker capped at `max_bytes` (minimum `1 MiB`).
    #[must_use]
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes: max_bytes.max(1024 * 1024),
            used_bytes: 0,
            entries: HashMap::new(),
        }
    }

    /// Marks `id` as actively used on `frame` (preventing premature eviction).
    pub fn touch(&mut self, id: AssetId, frame: u64) {
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.last_used_frame = frame;
        }
    }

    /// Registers a newly uploaded texture and returns any evicted LRU [`AssetId`]s
    /// that must be freed from GPU memory to stay within [`Self::max_bytes`].
    pub fn insert(&mut self, id: AssetId, bytes: usize, frame: u64) -> Vec<AssetId> {
        if let Some(prev) = self.entries.insert(
            id,
            ResidentEntry {
                bytes,
                last_used_frame: frame,
            },
        ) {
            self.used_bytes = self.used_bytes.saturating_sub(prev.bytes);
        }
        self.used_bytes = self.used_bytes.saturating_add(bytes);

        let mut evicted = Vec::new();
        while self.used_bytes > self.max_bytes && self.entries.len() > 1 {
            let victim = self
                .entries
                .iter()
                .filter(|&(&eid, _)| eid != id)
                .min_by_key(|(_, e)| e.last_used_frame)
                .map(|(&eid, _)| eid);
            if let Some(vid) = victim
                && let Some(removed) = self.entries.remove(&vid)
            {
                self.used_bytes = self.used_bytes.saturating_sub(removed.bytes);
                evicted.push(vid);
            } else {
                break;
            }
        }
        evicted
    }

    /// Returns currently tracked resident bytes.
    #[must_use]
    pub const fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    /// Returns configured memory budget cap in bytes.
    #[must_use]
    pub const fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    /// Returns count of resident textures.
    #[must_use]
    pub fn resident_count(&self) -> usize {
        self.entries.len()
    }
}

/// Non-blocking texture/thumbnail decode worker.
///
/// On native targets, spawns a dedicated background thread communicating over `mpsc` channels
/// so file I/O and PNG/WebP decoding never touch the main UI thread. On WebAssembly, decodes
/// built-in procedural assets synchronously on demand with the exact same API.
pub struct AsyncTextureWorker {
    in_flight: HashSet<AssetId>,
    #[cfg(not(target_arch = "wasm32"))]
    tx: std::sync::mpsc::Sender<TextureDecodeRequest>,
    #[cfg(not(target_arch = "wasm32"))]
    rx: std::sync::mpsc::Receiver<DecodedImage>,
    #[cfg(target_arch = "wasm32")]
    ready: Vec<DecodedImage>,
}

impl Default for AsyncTextureWorker {
    fn default() -> Self {
        Self::new()
    }
}

impl AsyncTextureWorker {
    /// Starts the background decode worker (instant, zero disk I/O).
    #[must_use]
    pub fn new() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (req_tx, req_rx) = std::sync::mpsc::channel::<TextureDecodeRequest>();
            let (res_tx, res_rx) = std::sync::mpsc::channel::<DecodedImage>();
            let _ = std::thread::Builder::new()
                .name("cartocraft-tex-decode".to_string())
                .spawn(move || {
                    while let Ok(req) = req_rx.recv() {
                        if let Some(img) = decode_request_native(&req)
                            && res_tx.send(img).is_err()
                        {
                            break;
                        }
                    }
                });
            Self {
                in_flight: HashSet::new(),
                tx: req_tx,
                rx: res_rx,
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self {
                in_flight: HashSet::new(),
                ready: Vec::new(),
            }
        }
    }

    /// Enqueues a non-blocking decode request if not already in flight.
    pub fn request(&mut self, req: TextureDecodeRequest) {
        if !self.in_flight.insert(req.id) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = self.tx.send(req);
        }
        #[cfg(target_arch = "wasm32")]
        {
            let dim = req.thumbnail_max_dim.unwrap_or(64);
            if let Some(img) = synthesize_builtin_rgba(req.id, dim, req.thumbnail_max_dim.is_some())
            {
                self.ready.push(img);
            }
        }
    }

    /// Drains all decoded images ready for GPU upload on this frame without blocking.
    pub fn drain_ready(&mut self, max_per_frame: usize) -> Vec<DecodedImage> {
        let mut out = Vec::new();
        #[cfg(not(target_arch = "wasm32"))]
        {
            while out.len() < max_per_frame {
                match self.rx.try_recv() {
                    Ok(img) => {
                        self.in_flight.remove(&img.id);
                        out.push(img);
                    }
                    Err(_) => break,
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let count = max_per_frame.min(self.ready.len());
            for img in self.ready.drain(0..count) {
                self.in_flight.remove(&img.id);
                out.push(img);
            }
        }
        out
    }

    /// Returns number of pending in-flight decode jobs.
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.in_flight.len()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn decode_request_native(req: &TextureDecodeRequest) -> Option<DecodedImage> {
    let dim = req.thumbnail_max_dim.unwrap_or(96);
    if let Some(builtin) = synthesize_builtin_rgba(req.id, dim, req.thumbnail_max_dim.is_some()) {
        return Some(builtin);
    }

    let path = req.source_path.as_deref()?;
    let bytes = if req.byte_size > 0 {
        use std::io::{Read, Seek, SeekFrom};
        let mut file = std::fs::File::open(path).ok()?;
        file.seek(SeekFrom::Start(req.byte_offset)).ok()?;
        let cap = (req.byte_size as usize).min(32 * 1024 * 1024);
        let mut buf = vec![0u8; cap];
        file.read_exact(&mut buf).ok()?;
        buf
    } else {
        std::fs::read(path).ok()?
    };

    let mut dyn_img = image::load_from_memory(&bytes).ok()?;
    if let Some(max_dim) = req.thumbnail_max_dim
        && (dyn_img.width() > max_dim || dyn_img.height() > max_dim)
    {
        dyn_img = dyn_img.thumbnail(max_dim, max_dim);
    }
    let rgba = dyn_img.to_rgba8();
    Some(DecodedImage {
        id: req.id,
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
        is_thumbnail: req.thumbnail_max_dim.is_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::procedural::BuiltinStampKind;

    #[test]
    fn lru_budget_evicts_oldest_textures_deterministically() {
        let mut budget = LruTextureBudget::new(1024 * 1024); // 1 MiB
        let a = AssetId(1);
        let b = AssetId(2);
        let c = AssetId(3);

        assert!(budget.insert(a, 500_000, 1).is_empty());
        assert!(budget.insert(b, 500_000, 2).is_empty());
        // Touch `a` so `b` becomes least-recently-used
        budget.touch(a, 5);
        let evicted = budget.insert(c, 500_000, 6);
        assert_eq!(evicted, vec![b]);
        assert!(budget.used_bytes() <= budget.max_bytes());
    }

    #[test]
    fn async_worker_decodes_builtin_stamp_off_main_thread() {
        let mut worker = AsyncTextureWorker::new();
        let id = BuiltinStampKind::PineTree.asset_id();
        worker.request(TextureDecodeRequest {
            id,
            source_path: None,
            byte_offset: 0,
            byte_size: 0,
            thumbnail_max_dim: Some(64),
        });

        let mut received = Vec::new();
        for _ in 0..50 {
            received.extend(worker.drain_ready(8));
            if !received.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(received.len(), 1);
        assert_eq!(received[0].id, id);
        assert_eq!(received[0].width, 64);
    }
}
