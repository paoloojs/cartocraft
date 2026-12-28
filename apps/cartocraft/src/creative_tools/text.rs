//! `TextTool`: straight and curved baseline cartographic typography.

use core_history::MvccArena;
use core_schema::{ColorRgba, EntityId, EntityPayload, LabelEntity, LayerId, LevelId};
use glam::Vec2;

/// Configuration for `TextTool` (curved baseline typography).
#[derive(Debug, Clone)]
pub struct TextToolConfig {
    /// Label text content.
    pub text: String,
    /// Font size in world pixels.
    pub font_size: f32,
    /// Baseline arc curvature (`-1.0..=1.0`).
    pub curvature: f32,
    /// Base rotation angle in degrees.
    pub rotation_deg: f32,
    /// Text fill color.
    pub color: ColorRgba,
    /// Text outline color.
    pub outline_color: ColorRgba,
}

impl Default for TextToolConfig {
    fn default() -> Self {
        Self {
            text: "Ancient Hall".to_string(),
            font_size: 32.0,
            curvature: 0.0,
            rotation_deg: 0.0,
            color: ColorRgba::new(0.95, 0.90, 0.78, 1.0),
            outline_color: ColorRgba::new(0.08, 0.07, 0.10, 0.95),
        }
    }
}

/// Inserts a `TextTool` cartographic label (straight or curved arc) in ONE atomic MVCC transaction.
pub fn place_label_atomic(
    arena: &mut MvccArena<EntityPayload>,
    level: LevelId,
    layer: LayerId,
    position: Vec2,
    cfg: &TextToolConfig,
) -> Option<EntityId> {
    let trimmed = cfg.text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let label = LabelEntity {
        text: trimmed.to_string(),
        position,
        font_size: cfg.font_size.clamp(8.0, 192.0),
        curvature: cfg.curvature.clamp(-1.0, 1.0),
        rotation_rad: cfg.rotation_deg.to_radians(),
        color: cfg.color,
        outline_color: cfg.outline_color,
    };
    let id = arena.transaction(|tx| tx.insert(layer, level.bit(), EntityPayload::Label(label)));
    Some(id)
}
