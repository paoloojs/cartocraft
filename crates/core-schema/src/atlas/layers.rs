//! Composable layer types, 21 Porter-Duff/separable blend modes, and GPU sheet effects.

use crate::entities::ColorRgba;
use crate::ids::LayerId;
use glam::Vec2;
use serde::{Deserialize, Serialize};

/// Five composable layer types unifying overland and battlemap workflows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayerKind {
    /// Solid canvas backdrop color.
    BaseColor,
    /// Sculptable landmass / elevation mask with SDF coastline & ripple effects.
    Land,
    /// Paintable texture/terrain splatting layer.
    Brush,
    /// Vector & stamp entity layer (walls, portals, props, lights, paths, territories, tokens).
    Object,
    /// Non-destructive color/atmospheric post-processing filter layer.
    Filter,
    /// Configurable grid overlay layer (can be ordered anywhere in the Z-stack).
    Grid,
}

/// 21 standard Porter-Duff / separable compositing blend modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum BlendMode {
    /// Standard alpha-over compositing.
    #[default]
    Normal,
    /// Lighten (`max`).
    Lighten,
    /// Darken (`min`).
    Darken,
    /// Multiply.
    Multiply,
    /// Divide.
    Divide,
    /// Average (`0.5 * (a + b)`).
    Average,
    /// Subtract.
    Subtract,
    /// Difference (`|a - b|`).
    Difference,
    /// Screen.
    Screen,
    /// Exclusion.
    Exclusion,
    /// Overlay.
    Overlay,
    /// Soft Light.
    SoftLight,
    /// Hard Light.
    HardLight,
    /// Color Dodge.
    ColorDodge,
    /// Color Burn.
    ColorBurn,
    /// Linear Dodge (Add).
    LinearDodge,
    /// Linear Burn.
    LinearBurn,
    /// Linear Light.
    LinearLight,
    /// Vivid Light.
    VividLight,
    /// Pin Light.
    PinLight,
    /// Glow.
    Glow,
}

impl BlendMode {
    /// Complete ordered list of all 21 compositing blend modes.
    pub const ALL: [Self; 21] = [
        Self::Normal,
        Self::Lighten,
        Self::Darken,
        Self::Multiply,
        Self::Divide,
        Self::Average,
        Self::Subtract,
        Self::Difference,
        Self::Screen,
        Self::Exclusion,
        Self::Overlay,
        Self::SoftLight,
        Self::HardLight,
        Self::ColorDodge,
        Self::ColorBurn,
        Self::LinearDodge,
        Self::LinearBurn,
        Self::LinearLight,
        Self::VividLight,
        Self::PinLight,
        Self::Glow,
    ];
}

/// Non-destructive GPU effect attached to any [`LayerDoc`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SheetEffect {
    /// Layer-wide compositing blend mode & opacity (`0.0..=1.0`).
    Blend {
        /// Compositing blend mode.
        mode: BlendMode,
        /// Opacity multiplier.
        opacity: f32,
    },
    /// Outer or inner glow driven by the layer's SDF.
    Glow {
        /// Glow tint color.
        color: ColorRgba,
        /// Radius in world pixels.
        radius: f32,
        /// Intensity multiplier.
        strength: f32,
        /// `true` for inner glow, `false` for outer glow.
        inside: bool,
    },
    /// Directional drop shadow or wall shadow.
    DirectionalShadow {
        /// Shadow tint & opacity.
        color: ColorRgba,
        /// Offset vector in world pixels.
        offset: Vec2,
        /// Blur radius in world pixels.
        blur_radius: f32,
    },
    /// Smooth alpha edge fade near boundaries.
    EdgeFade {
        /// Fade width in world pixels.
        width: f32,
        /// Inner opacity (`0.0..=1.0`).
        inner_opacity: f32,
        /// Outer opacity (`0.0..=1.0`).
        outer_opacity: f32,
    },
    /// Lighted bevel shading along geometry edges.
    LightedBevel {
        /// Bevel size in world pixels.
        size: f32,
        /// Intensity multiplier.
        strength: f32,
        /// Sun azimuth in degrees.
        sun_azimuth_deg: f32,
    },
    /// Hue / Saturation / Brightness / Contrast adjustment.
    Hsbc {
        /// Hue shift in degrees (`-180.0..=180.0`).
        hue_deg: f32,
        /// Saturation multiplier (`0.0..=2.0`).
        saturation: f32,
        /// Brightness offset (`-1.0..=1.0`).
        brightness: f32,
        /// Contrast multiplier (`0.0..=2.0`).
        contrast: f32,
    },
    /// Coastline / mask ripple rings driven by Eggers EDT SDF.
    CoastRipples {
        /// Ripple color.
        color: ColorRgba,
        /// Distance between concentric bands in pixels.
        spacing: f32,
        /// Number of ripple bands (`1..=6`).
        band_count: u8,
    },
}

/// A single compositing layer/sheet in a scene's Z-stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerDoc {
    /// Unique layer identifier.
    pub id: LayerId,
    /// Display name.
    pub name: String,
    /// Functional layer category.
    pub kind: LayerKind,
    /// Whether this layer is rendered.
    pub visible: bool,
    /// Whether editing is locked.
    pub locked: bool,
    /// Base opacity (`0.0..=1.0`).
    pub opacity: f32,
    /// Bitmask of vertical levels on which this layer is active.
    pub levels_mask: u64,
    /// Ordered chain of non-destructive GPU sheet effects.
    pub effects: Vec<SheetEffect>,
}

impl LayerDoc {
    /// Returns the active [`BlendMode`] for this layer (defaults to [`BlendMode::Normal`]).
    #[must_use]
    pub fn blend_mode(&self) -> BlendMode {
        self.effects
            .iter()
            .find_map(|e| match e {
                SheetEffect::Blend { mode, .. } => Some(*mode),
                _ => None,
            })
            .unwrap_or(BlendMode::Normal)
    }

    /// Sets the compositing [`BlendMode`] for this layer, updating or appending a [`SheetEffect::Blend`].
    pub fn set_blend_mode(&mut self, mode: BlendMode) {
        for effect in &mut self.effects {
            if let SheetEffect::Blend {
                mode: existing,
                opacity,
            } = effect
            {
                *existing = mode;
                *opacity = self.opacity;
                return;
            }
        }
        if mode != BlendMode::Normal {
            self.effects.push(SheetEffect::Blend {
                mode,
                opacity: self.opacity,
            });
        }
    }
}
