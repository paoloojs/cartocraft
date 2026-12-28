//! Pure-Rust geometric hit-testing, bounding boxes, affine transforms, vertex editing,
//! and JSON clipboard serialization for [`crate::entities::EntityPayload`].

mod clipboard;
mod geometry;
mod payload;
#[cfg(test)]
mod tests;

pub use clipboard::{ClipboardBundle, ClipboardEntry, ClipboardGroup};
pub use geometry::point_to_segment_distance;
