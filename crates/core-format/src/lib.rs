#![forbid(unsafe_code)]
//! Open file format codecs for CartoCraft (`.cmap` / `.catlas`) and clean-room
//! interchange importers/exporters (Universal VTT `.dd2vtt`).

pub mod cmap;
pub mod uvtt;

pub use cmap::{CMAP_MAGIC, FormatError, decode_cmap, encode_cmap};
#[cfg(not(target_arch = "wasm32"))]
pub use cmap::{load_cmap_file, save_cmap_atomic, write_file_atomic};
#[cfg(not(target_arch = "wasm32"))]
pub use uvtt::save_uvtt_atomic;
pub use uvtt::{export_uvtt_json, export_uvtt_json_with_image, import_uvtt_json};
