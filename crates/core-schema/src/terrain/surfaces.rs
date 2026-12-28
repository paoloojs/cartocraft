//! Sculptable Marching Squares water/cave surfaces and non-exportable `TraceImage` blueprint config.

use super::default_revision;
use crate::entities::ColorRgba;
use core_geom::ScalarField2D;
use glam::Vec2;
use serde::{Deserialize, Serialize};

/// Sculptable animated water surface driven by Marching Squares & `water_animated_2d.wgsl`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WaterSurfaceDoc {
    /// Scalar depth field (`>= 0.5` is water, `< 0.5` is dry land).
    pub field: ScalarField2D,
    /// Deep water absorption color.
    pub deep_color: ColorRgba,
    /// Shallow shoreline color.
    pub shallow_color: ColorRgba,
    /// Animated shoreline foam tint.
    pub foam_color: ColorRgba,
    /// UV scroll speed multiplier.
    pub wave_speed: f32,
    /// Wave pattern spatial scale.
    pub wave_scale: f32,
    /// Incrementing revision for GPU texture synchronization.
    #[serde(skip, default = "default_revision")]
    pub revision: u64,
}

impl WaterSurfaceDoc {
    /// Creates an empty dry water field sized to cover `(scene_w, scene_h)` at `cell_size` px.
    #[must_use]
    pub fn new_for_scene(scene_w: u32, scene_h: u32, cell_size: f32) -> Self {
        let cs = cell_size.max(8.0);
        let w = ((scene_w as f32 / cs).ceil() as usize + 1).clamp(8, 256);
        let h = ((scene_h as f32 / cs).ceil() as usize + 1).clamp(8, 256);
        Self {
            field: ScalarField2D::new(w, h, cs, 0.0),
            deep_color: ColorRgba::new(0.08, 0.24, 0.42, 0.92),
            shallow_color: ColorRgba::new(0.18, 0.48, 0.62, 0.80),
            foam_color: ColorRgba::new(0.84, 0.94, 0.98, 0.90),
            wave_speed: 1.0,
            wave_scale: 1.0,
            revision: 1,
        }
    }
}

/// Sculptable Marching Squares cavern surface (`CaveBrush`) with optional auto-generated LoS walls.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaveSurfaceDoc {
    /// Scalar cavern field (`>= 0.5` is carved walkable cave interior).
    pub field: ScalarField2D,
    /// Carved cavern floor fill color.
    pub floor_color: ColorRgba,
    /// Organic cavern rock wall rim color.
    pub wall_color: ColorRgba,
    /// Whether Marching Squares contour segments automatically emit sight/light walls.
    pub auto_walls: bool,
    /// Incrementing revision for contour/wall synchronization.
    #[serde(skip, default = "default_revision")]
    pub revision: u64,
}

impl CaveSurfaceDoc {
    /// Creates an empty uncarved cave field covering `(scene_w, scene_h)`.
    #[must_use]
    pub fn new_for_scene(scene_w: u32, scene_h: u32, cell_size: f32) -> Self {
        let cs = cell_size.max(8.0);
        let w = ((scene_w as f32 / cs).ceil() as usize + 1).clamp(8, 256);
        let h = ((scene_h as f32 / cs).ceil() as usize + 1).clamp(8, 256);
        Self {
            field: ScalarField2D::new(w, h, cs, 0.0),
            floor_color: ColorRgba::new(0.20, 0.19, 0.22, 1.0),
            wall_color: ColorRgba::new(0.46, 0.40, 0.34, 1.0),
            auto_walls: true,
            revision: 1,
        }
    }
}

/// Non-exportable reference blueprint overlay (`TraceImage`) for tracing sketches & floorplans.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceImageDoc {
    /// Whether the reference overlay is displayed in the editor viewport.
    pub visible: bool,
    /// Prevents accidental movement while tracing.
    pub locked: bool,
    /// Display opacity (`0.05..=1.0`).
    pub opacity: f32,
    /// Top-left world-space offset in pixels.
    pub offset: Vec2,
    /// Uniform display scale multiplier (`0.1..=4.0`).
    pub scale: f32,
    /// Display label or source filename.
    pub label: String,
    /// Optional embedded PNG/WebP image bytes.
    pub image_png: Option<Vec<u8>>,
}

impl Default for TraceImageDoc {
    fn default() -> Self {
        Self {
            visible: true,
            locked: false,
            opacity: 0.42,
            offset: Vec2::ZERO,
            scale: 1.0,
            label: "Trace Blueprint".to_string(),
            image_png: None,
        }
    }
}
