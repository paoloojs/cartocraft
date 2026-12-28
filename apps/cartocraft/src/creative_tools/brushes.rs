//! `TerrainBrush`, `CaveBrush`, `WaterBrush`, Marching Squares wall sync, and procedural `TraceImage` blueprint.

use core_history::MvccArena;
use core_schema::{CaveSurfaceDoc, EntityId, EntityPayload, LayerId, LevelId, WallEntity};

/// Reserved synthetic floor owner ID used to track auto-generated `CaveBrush` Marching Squares walls.
pub const CAVE_WALL_OWNER_ID: EntityId = EntityId(u64::MAX - 1);

/// Configuration for `TerrainBrush` (8-slot height-modulated splatting).
#[derive(Debug, Clone)]
pub struct TerrainBrushConfig {
    /// Active terrain slot (`0..8`).
    pub slot_index: usize,
    /// Brush radius in world pixels.
    pub radius: f32,
    /// Per-dab blend strength (`0.05..=1.0`).
    pub strength: f32,
}

impl Default for TerrainBrushConfig {
    fn default() -> Self {
        Self {
            slot_index: 1,
            radius: 110.0,
            strength: 0.45,
        }
    }
}

/// Configuration for `CaveBrush` (Marching Squares cavern sculpting).
#[derive(Debug, Clone)]
pub struct CaveBrushConfig {
    /// Brush radius in world pixels.
    pub radius: f32,
    /// Sculpt intensity per dab.
    pub strength: f32,
    /// `true` = carve walkable cavern, `false` = fill rock back in.
    pub carve: bool,
    /// Automatically emit Marching Squares LoS walls along cavern perimeter.
    pub auto_walls: bool,
}

impl Default for CaveBrushConfig {
    fn default() -> Self {
        Self {
            radius: 85.0,
            strength: 0.55,
            carve: true,
            auto_walls: true,
        }
    }
}

/// Configuration for `WaterBrush` (Marching Squares + animated UV water).
#[derive(Debug, Clone)]
pub struct WaterBrushConfig {
    /// Brush radius in world pixels.
    pub radius: f32,
    /// Paint intensity per dab.
    pub strength: f32,
    /// `true` = paint water, `false` = dry / erase water.
    pub add_water: bool,
}

impl Default for WaterBrushConfig {
    fn default() -> Self {
        Self {
            radius: 90.0,
            strength: 0.55,
            add_water: true,
        }
    }
}

/// Synchronizes Marching Squares cavern contour walls (`CAVE_WALL_OWNER_ID`) on `level`
/// in ONE atomic MVCC transaction so Line-of-Sight & lights respect organic carved caves.
pub fn sync_cave_marching_squares_walls(
    arena: &mut MvccArena<EntityPayload>,
    level: LevelId,
    wall_layer: LayerId,
    cave: &CaveSurfaceDoc,
) -> usize {
    let level_bit = level.bit();
    let old_cave_walls: Vec<EntityId> = arena
        .active_on_level(level_bit)
        .filter_map(|r| match &r.payload {
            EntityPayload::Wall(w) if w.generated_by_floor == Some(CAVE_WALL_OWNER_ID) => {
                Some(r.id)
            }
            _ => None,
        })
        .collect();

    let contours = if cave.auto_walls {
        core_geom::merge_collinear_segment_list(&cave.field.contour_segments(0.5), 1.5)
    } else {
        Vec::new()
    };

    if old_cave_walls.is_empty() && contours.is_empty() {
        return 0;
    }

    arena.transaction(|tx| {
        for wid in old_cave_walls {
            let _ = tx.delete(wid);
        }
        let mut count = 0usize;
        for (a, b) in contours {
            if a.distance(b) < 4.0 {
                continue;
            }
            let mut w = WallEntity::new_solid(a, b);
            w.generated_by_floor = Some(CAVE_WALL_OWNER_ID);
            tx.insert(wall_layer, level_bit, EntityPayload::Wall(w));
            count += 1;
        }
        count
    })
}

/// Generates a clean-room procedural architectural blueprint RGBA image for `TraceImage`
/// (works on Native & WASM without external copyrighted files).
#[must_use]
pub fn synthesize_demo_blueprint_rgba(width: usize, height: usize) -> Vec<u8> {
    let w = width.clamp(64, 1024);
    let h = height.clamp(64, 1024);
    let mut rgba = vec![0u8; w * h * 4];

    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            // Blueprint cyan paper background
            let mut r = 24u8;
            let mut g = 62u8;
            let mut b = 118u8;

            // Major & minor drafting grid
            let major = x % 64 == 0 || y % 64 == 0;
            let minor = x % 16 == 0 || y % 16 == 0;
            if major {
                r = 95;
                g = 175;
                b = 240;
            } else if minor {
                r = 45;
                g = 96;
                b = 158;
            }

            // Sketch room plan outlines (double-line drafting ink)
            let on_outer_h = (y == 96 || y == h - 96) && (x >= 96 && x <= w - 96);
            let on_outer_v = (x == 96 || x == w - 96) && (y >= 96 && y <= h - 96);
            let on_tower_circle = {
                let dx = x as f32 - (w as f32 * 0.72);
                let dy = y as f32 - (h as f32 * 0.35);
                let d = (dx * dx + dy * dy).sqrt();
                (d - 88.0).abs() < 2.2
            };
            if on_outer_h || on_outer_v || on_tower_circle {
                r = 225;
                g = 242;
                b = 255;
            }

            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = 255;
        }
    }
    rgba
}
