//! Typed entity payloads shared between the Map Editor and Virtual Tabletop.

use crate::atlas::BlendMode;
use crate::ids::{AssetId, EntityId};
use core_geom::{DoorState, Polygon2D, SenseBlock, WallDirection, WallSegment};
use glam::Vec2;
use serde::{Deserialize, Serialize};

/// Linear RGBA color with components in `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ColorRgba {
    /// Red channel.
    pub r: f32,
    /// Green channel.
    pub g: f32,
    /// Blue channel.
    pub b: f32,
    /// Alpha channel.
    pub a: f32,
}

impl ColorRgba {
    /// White opaque color.
    pub const WHITE: Self = Self::new(1.0, 1.0, 1.0, 1.0);
    /// Black opaque color.
    pub const BLACK: Self = Self::new(0.0, 0.0, 0.0, 1.0);

    /// Constructs a new RGBA color.
    #[must_use]
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Returns `[r, g, b, a]` suitable for GPU uniform upload.
    #[must_use]
    pub const fn to_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }
}

/// Synchronization scope distinguishing persistent room entities from ephemeral local items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SyncScope {
    /// Replicated across all authorized VTT peers and persisted to disk.
    #[default]
    Synced,
    /// Local client-only visual overlay (e.g., personal vision guides or hover previews).
    LocalOnly,
}

/// Structural barrier segment (wall, terrain line, ethereal barrier).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallEntity {
    /// Start point in world pixels.
    pub a: Vec2,
    /// End point in world pixels.
    pub b: Vec2,
    /// Sight blocking rule.
    pub sight: SenseBlock,
    /// Light blocking rule.
    pub light: SenseBlock,
    /// Sound blocking rule.
    pub sound: SenseBlock,
    /// Movement collision flag.
    pub blocks_move: bool,
    /// Directional blocking rule.
    pub direction: WallDirection,
}

impl WallEntity {
    /// Converts this wall entity into a spatial index [`WallSegment`].
    #[must_use]
    pub const fn to_segment(&self, id: u64, levels_mask: u64) -> WallSegment {
        WallSegment {
            id,
            a: self.a,
            b: self.b,
            sight: self.sight,
            light: self.light,
            sound: self.sound,
            blocks_move: self.blocks_move,
            door_state: DoorState::None,
            direction: self.direction,
            levels_mask,
        }
    }
}

/// Interactive door or window portal anchored to a wall or freestanding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortalEntity {
    /// Start hinge point in world pixels.
    pub a: Vec2,
    /// End latch point in world pixels.
    pub b: Vec2,
    /// Current door state (`Closed`, `Open`, `Locked`, `SecretClosed`).
    pub state: DoorState,
    /// Optional visual stamp asset for the door/window sprite.
    pub asset: Option<AssetId>,
}

impl PortalEntity {
    /// Converts this portal into a [`WallSegment`] for visibility & collision evaluation.
    #[must_use]
    pub const fn to_segment(&self, id: u64, levels_mask: u64) -> WallSegment {
        WallSegment {
            id,
            a: self.a,
            b: self.b,
            sight: SenseBlock::Opaque,
            light: SenseBlock::Opaque,
            sound: SenseBlock::Opaque,
            blocks_move: true,
            door_state: self.state,
            direction: WallDirection::Both,
            levels_mask,
        }
    }
}

/// Dynamic 2D point or directional light source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LightEntity {
    /// World pixel position.
    pub position: Vec2,
    /// Bright illumination radius in world pixels.
    pub bright_radius: f32,
    /// Total dim illumination radius in world pixels.
    pub dim_radius: f32,
    /// Light tint color.
    pub color: ColorRgba,
    /// Energy intensity multiplier (`0.0..=4.0`).
    pub intensity: f32,
    /// Whether walls cast shadows from this light.
    pub casts_shadows: bool,
}

/// Vector floor/room polygon (supports holes and tiled fill asset).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorPolyEntity {
    /// Polygon geometry with optional interior holes.
    pub polygon: Polygon2D,
    /// Fill tint color.
    pub color: ColorRgba,
    /// Optional tiled texture asset.
    pub fill_asset: Option<AssetId>,
}

/// Smooth path/road/river polyline with variable width.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathEntity {
    /// Control points in world pixels.
    pub points: Vec<Vec2>,
    /// Stroke width in world pixels.
    pub width: f32,
    /// Stroke color.
    pub color: ColorRgba,
    /// Whether this path represents a freshwater river channel.
    pub is_river: bool,
}

/// Placed sprite/stamp supporting 3-channel RGB custom tinting and blend modes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StampEntity {
    /// Referenced asset identifier.
    pub asset: AssetId,
    /// World position.
    pub position: Vec2,
    /// Non-uniform scale `(sx, sy)`.
    pub scale: Vec2,
    /// Rotation in radians.
    pub rotation_rad: f32,
    /// 3-channel custom color tints `(red_mask, green_mask, blue_mask)`.
    pub custom_tints: [ColorRgba; 3],
    /// Compositing blend mode.
    pub blend_mode: BlendMode,
    /// Opacity (`0.0..=1.0`).
    pub opacity: f32,
}

/// Overland political territory or named region polygon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerritoryEntity {
    /// Display name.
    pub name: String,
    /// Boundary polygon.
    pub polygon: Polygon2D,
    /// Translucent fill color.
    pub fill_color: ColorRgba,
    /// Border stroke color.
    pub border_color: ColorRgba,
    /// Border stroke width in pixels.
    pub border_width: f32,
}

/// Cartographic text label supporting curved baseline arcs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LabelEntity {
    /// Displayed text content.
    pub text: String,
    /// Center position in world pixels.
    pub position: Vec2,
    /// Font size in pixels.
    pub font_size: f32,
    /// Baseline arc curvature (`-1.0..=1.0`, `0.0` = straight).
    pub curvature: f32,
    /// Rotation in radians.
    pub rotation_rad: f32,
    /// Fill color.
    pub color: ColorRgba,
    /// Outline color.
    pub outline_color: ColorRgba,
}

/// Geometric shape for unified Regions & Measured Spell Templates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RegionShape {
    /// Axis-aligned rectangle `(min, max)`.
    Rectangle {
        /// Minimum corner.
        min: Vec2,
        /// Maximum corner.
        max: Vec2,
    },
    /// Circle centered at `center` with `radius`.
    Circle {
        /// Center in world pixels.
        center: Vec2,
        /// Radius in world pixels.
        radius: f32,
    },
    /// Cone originating at `origin`.
    Cone {
        /// Apex position.
        origin: Vec2,
        /// Length in world pixels.
        length: f32,
        /// Direction angle in radians.
        direction_rad: f32,
        /// Total cone spread angle in radians.
        angle_rad: f32,
    },
    /// Arbitrary polygon with optional interior holes.
    Polygon(Polygon2D),
}

/// Unified Scene Region / Measured Template entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegionEntity {
    /// Region name.
    pub name: String,
    /// Composite shapes (supports holes via polygon rings).
    pub shapes: Vec<RegionShape>,
    /// Highlight color.
    pub color: ColorRgba,
}

/// Interactive VTT token (character, creature, or test observer in the editor).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TokenEntity {
    /// Display name.
    pub name: String,
    /// World pixel center position.
    pub position: Vec2,
    /// Visual token radius in world pixels.
    pub radius: f32,
    /// Vision range in world pixels (`0.0` = blind).
    pub vision_range: f32,
    /// Token tint/ring color.
    pub color: ColorRgba,
    /// Synced vs. local-only scope.
    pub scope: SyncScope,
}

/// Hierarchical container grouping multiple scene entities for unified transform & Enter-Group editing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupEntity {
    /// Human-readable group name.
    pub name: String,
    /// Ordered member entity IDs (may include nested groups).
    pub members: Vec<EntityId>,
}

/// Polymorphic payload stored inside `MvccArena` and `SceneDocument`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EntityPayload {
    /// Barrier wall segment.
    Wall(WallEntity),
    /// Interactive door/window portal.
    Portal(PortalEntity),
    /// Dynamic light source.
    Light(LightEntity),
    /// Floor/room polygon.
    Floor(FloorPolyEntity),
    /// Path/road/river curve.
    Path(PathEntity),
    /// Placed symbol/prop sprite.
    Stamp(StampEntity),
    /// Political territory polygon.
    Territory(TerritoryEntity),
    /// Curved cartographic label.
    Label(LabelEntity),
    /// Unified scene region / measured template.
    Region(RegionEntity),
    /// Interactive token.
    Token(TokenEntity),
    /// Logical entity group.
    Group(GroupEntity),
}
