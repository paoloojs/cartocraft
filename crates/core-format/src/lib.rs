#![forbid(unsafe_code)]
//! Open file format codecs for CartoCraft (`.cmap` / `.catlas`) and clean-room
//! interchange importers/exporters (Universal VTT `.dd2vtt`).

pub mod cmap;
pub mod uvtt;

pub use cmap::{CMAP_MAGIC, FormatError, decode_cmap, encode_cmap};
#[cfg(not(target_arch = "wasm32"))]
pub use cmap::{load_cmap_file, save_cmap_atomic};
pub use uvtt::{export_uvtt_json, import_uvtt_json};
