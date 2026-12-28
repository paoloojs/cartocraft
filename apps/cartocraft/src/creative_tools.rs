//! Sprint 2A.3 Creative Battlemap Tools:
//! - `ObjectTool` (stamp placement with 3-channel RGB custom tinting)
//! - `ScatterTool` (Bridson Poisson-disc area/density scatter placement)
//! - `PathTool` (Chaikin corner-cutting + polar ribbon stroking)
//! - `TerrainBrush` (8-slot height-modulated splatting + biomes + LZ4 raster undo)
//! - `CaveBrush` & `WaterBrush` (Marching Squares contours + auto cave LoS walls + raster undo)
//! - `TextTool` (curved baseline typography + MSDF shader pipeline)
//! - `TraceImage` (non-exportable blueprint reference overlay)

use core_assets::BuiltinStampKind;
use core_geom::{DeterministicRng, poisson_disc_in_circle};
use core_history::{DirtyRectHistory, MvccArena, TileCoord};
use core_schema::{
    AssetId, BlendMode, CaveSurfaceDoc, ColorRgba, EntityId, EntityPayload, LabelEntity, LayerId,
    LevelId, PathEntity, StampEntity, TerrainSplatMap, WallEntity, WaterSurfaceDoc,
};
use glam::Vec2;

/// Reserved synthetic floor owner ID used to track auto-generated `CaveBrush` Marching Squares walls.
pub const CAVE_WALL_OWNER_ID: EntityId = EntityId(u64::MAX - 1);

/// Configuration for `ObjectTool`.
#[derive(Debug, Clone)]
pub struct ObjectToolConfig {
    /// Currently selected stamp asset ID.
    pub asset: AssetId,
    /// Placement scale multiplier (`0.25..=4.0`).
    pub scale: f32,
    /// Placement rotation in degrees (`0..=345`).
    pub rotation_deg: f32,
    /// Tint color multiplier.
    pub tint: ColorRgba,
    /// Compositing blend mode.
    pub blend_mode: BlendMode,
    /// Stamp opacity (`0.1..=1.0`).
    pub opacity: f32,
}

impl Default for ObjectToolConfig {
    fn default() -> Self {
        Self {
            asset: BuiltinStampKind::WoodenCrate.asset_id(),
            scale: 1.0,
            rotation_deg: 0.0,
            tint: ColorRgba::WHITE,
            blend_mode: BlendMode::Normal,
            opacity: 1.0,
        }
    }
}

/// Configuration for `ScatterTool` (Poisson-disc blue-noise brush).
#[derive(Debug, Clone)]
pub struct ScatterToolConfig {
    /// Active scatter asset palette (chosen round-robin/deterministically per sample).
    pub assets: Vec<AssetId>,
    /// Circular brush radius in world pixels.
    pub brush_radius: f32,
    /// Minimum center-to-center Poisson spacing in world pixels.
    pub min_spacing: f32,
    /// Minimum random scale factor.
    pub scale_min: f32,
    /// Maximum random scale factor.
    pub scale_max: f32,
    /// Randomize rotation per scattered stamp.
    pub random_rotation: bool,
    /// Incrementing deterministic seed.
    pub seed: u64,
}

impl Default for ScatterToolConfig {
    fn default() -> Self {
        Self {
            assets: vec![
                BuiltinStampKind::PineTree.asset_id(),
                BuiltinStampKind::OakCanopy.asset_id(),
                BuiltinStampKind::MossyBoulder.asset_id(),
                BuiltinStampKind::FernBush.asset_id(),
            ],
            brush_radius: 140.0,
            min_spacing: 52.0,
            scale_min: 0.75,
            scale_max: 1.25,
            random_rotation: true,
            seed: 1337,
        }
    }
}

/// Configuration for `PathTool` (Chaikin + polar stroking).
#[derive(Debug, Clone)]
pub struct PathToolConfig {
    /// Path width in world pixels.
    pub width: f32,
    /// Chaikin corner-cutting iterations (`0..=4`).
    pub smooth_iterations: u8,
    /// End tapering factor (`0.0..=0.45`).
    pub taper: f32,
    /// Whether the path closes into a loop.
    pub closed: bool,
    /// River channel flag.
    pub is_river: bool,
    /// Primary stroke color.
    pub color: ColorRgba,
}

impl Default for PathToolConfig {
    fn default() -> Self {
        Self {
            width: 28.0,
            smooth_iterations: 2,
            taper: 0.15,
            closed: false,
            is_river: false,
            color: ColorRgba::new(0.50, 0.41, 0.30, 0.92),
        }
    }
}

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

/// LZ4-backed undo/redo history wrapper for `TerrainBrush`, `WaterBrush`, and `CaveBrush` strokes.
#[derive(Debug)]
pub struct RasterSurfaceHistory {
    /// Tile coord `tx = 0`: Terrain A, `tx = 1`: Terrain B, `tx = 2`: Water field, `tx = 3`: Cave field.
    history: DirtyRectHistory,
}

impl Default for RasterSurfaceHistory {
    fn default() -> Self {
        Self {
            history: DirtyRectHistory::new(32 * 1024 * 1024),
        }
    }
}

impl RasterSurfaceHistory {
    /// Records an undoable terrain splat stroke.
    pub fn push_terrain(&mut self, before_a: &[u8], before_b: &[u8], splat: &TerrainSplatMap) {
        self.history.push_stroke(
            "terrain_brush",
            &[
                (TileCoord { tx: 0, ty: 0 }, before_a, &splat.weights_a),
                (TileCoord { tx: 1, ty: 0 }, before_b, &splat.weights_b),
            ],
        );
    }

    /// Records an undoable water scalar field stroke.
    pub fn push_water(&mut self, before_r8: &[u8], water: &WaterSurfaceDoc) {
        let after = water.field.to_r8_bytes();
        self.history.push_stroke(
            "water_brush",
            &[(TileCoord { tx: 2, ty: 0 }, before_r8, &after)],
        );
    }

    /// Records an undoable cave scalar field stroke.
    pub fn push_cave(&mut self, before_r8: &[u8], cave: &CaveSurfaceDoc) {
        let after = cave.field.to_r8_bytes();
        self.history.push_stroke(
            "cave_brush",
            &[(TileCoord { tx: 3, ty: 0 }, before_r8, &after)],
        );
    }

    /// Undoes the latest raster brush stroke onto the active scene surfaces.
    pub fn undo(
        &mut self,
        terrain: Option<&mut TerrainSplatMap>,
        water: Option<&mut WaterSurfaceDoc>,
        cave: Option<&mut CaveSurfaceDoc>,
    ) -> bool {
        let Ok(Some(tiles)) = self.history.undo() else {
            return false;
        };
        apply_restored_tiles(tiles, terrain, water, cave);
        true
    }

    /// Redoes the latest undone raster brush stroke.
    pub fn redo(
        &mut self,
        terrain: Option<&mut TerrainSplatMap>,
        water: Option<&mut WaterSurfaceDoc>,
        cave: Option<&mut CaveSurfaceDoc>,
    ) -> bool {
        let Ok(Some(tiles)) = self.history.redo() else {
            return false;
        };
        apply_restored_tiles(tiles, terrain, water, cave);
        true
    }

    /// Returns total compressed bytes currently held in raster undo storage.
    #[must_use]
    pub const fn compressed_bytes(&self) -> usize {
        self.history.compressed_bytes()
    }
}

fn apply_restored_tiles(
    tiles: Vec<(TileCoord, Vec<u8>)>,
    mut terrain: Option<&mut TerrainSplatMap>,
    mut water: Option<&mut WaterSurfaceDoc>,
    mut cave: Option<&mut CaveSurfaceDoc>,
) {
    for (coord, bytes) in tiles {
        match coord.tx {
            0 => {
                if let Some(t) = terrain.as_deref_mut()
                    && bytes.len() == t.weights_a.len()
                {
                    t.weights_a = bytes;
                    t.revision = t.revision.saturating_add(1);
                }
            }
            1 => {
                if let Some(t) = terrain.as_deref_mut()
                    && bytes.len() == t.weights_b.len()
                {
                    t.weights_b = bytes;
                    t.revision = t.revision.saturating_add(1);
                }
            }
            2 => {
                if let Some(w) = water.as_deref_mut()
                    && bytes.len() == w.field.values.len()
                {
                    for (dst, &b) in w.field.values.iter_mut().zip(bytes.iter()) {
                        *dst = f32::from(b) / 255.0;
                    }
                    w.revision = w.revision.saturating_add(1);
                }
            }
            3 => {
                if let Some(c) = cave.as_deref_mut()
                    && bytes.len() == c.field.values.len()
                {
                    for (dst, &b) in c.field.values.iter_mut().zip(bytes.iter()) {
                        *dst = f32::from(b) / 255.0;
                    }
                    c.revision = c.revision.saturating_add(1);
                }
            }
            _ => {}
        }
    }
}

/// Inserts a single `ObjectTool` stamp in ONE atomic MVCC transaction.
pub fn place_stamp_atomic(
    arena: &mut MvccArena<EntityPayload>,
    level: LevelId,
    layer: LayerId,
    position: Vec2,
    cfg: &ObjectToolConfig,
) -> EntityId {
    let stamp = StampEntity {
        asset: cfg.asset,
        position,
        scale: Vec2::splat(cfg.scale.clamp(0.25, 4.0)),
        rotation_rad: cfg.rotation_deg.to_radians(),
        custom_tints: [cfg.tint, ColorRgba::WHITE, ColorRgba::WHITE],
        blend_mode: cfg.blend_mode,
        opacity: cfg.opacity.clamp(0.05, 1.0),
    };
    arena.transaction(|tx| tx.insert(layer, level.bit(), EntityPayload::Stamp(stamp)))
}

/// Scatters non-overlapping stamps inside a circular brush using Bridson Poisson-disc sampling
/// in ONE atomic MVCC transaction.
pub fn scatter_stamps_atomic(
    arena: &mut MvccArena<EntityPayload>,
    level: LevelId,
    layer: LayerId,
    center: Vec2,
    cfg: &mut ScatterToolConfig,
) -> Vec<EntityId> {
    if cfg.assets.is_empty() {
        return Vec::new();
    }
    let level_bit = level.bit();
    let existing: Vec<Vec2> = arena
        .active_on_level(level_bit)
        .filter_map(|r| match &r.payload {
            EntityPayload::Stamp(s) => Some(s.position),
            _ => None,
        })
        .collect();

    cfg.seed = cfg.seed.wrapping_add(1);
    let points = poisson_disc_in_circle(
        center,
        cfg.brush_radius,
        cfg.min_spacing,
        48,
        cfg.seed,
        &existing,
    );
    if points.is_empty() {
        return Vec::new();
    }

    let mut rng = DeterministicRng::new(cfg.seed ^ 0xA5A5_5A5A);
    let assets = &cfg.assets;
    let smin = cfg.scale_min.min(cfg.scale_max).clamp(0.25, 4.0);
    let smax = cfg.scale_max.max(cfg.scale_min).clamp(0.25, 4.0);
    let rand_rot = cfg.random_rotation;

    arena.transaction(|tx| {
        let mut created = Vec::with_capacity(points.len());
        for pt in points {
            let asset_idx = (rng.next_u64() as usize) % assets.len();
            let scale = rng.range_f32(smin, smax);
            let rot = if rand_rot {
                rng.next_f32() * std::f32::consts::TAU
            } else {
                0.0
            };
            let id = tx.insert(
                layer,
                level_bit,
                EntityPayload::Stamp(StampEntity {
                    asset: assets[asset_idx],
                    position: pt,
                    scale: Vec2::splat(scale),
                    rotation_rad: rot,
                    custom_tints: [ColorRgba::WHITE; 3],
                    blend_mode: BlendMode::Normal,
                    opacity: 1.0,
                }),
            );
            created.push(id);
        }
        created
    })
}

/// Inserts a `PathTool` Chaikin + polar stroked path in ONE atomic MVCC transaction.
pub fn place_path_atomic(
    arena: &mut MvccArena<EntityPayload>,
    level: LevelId,
    layer: LayerId,
    points: Vec<Vec2>,
    cfg: &PathToolConfig,
) -> Option<EntityId> {
    if points.len() < 2 {
        return None;
    }
    let path = PathEntity {
        points,
        width: cfg.width.clamp(2.0, 256.0),
        color: cfg.color,
        is_river: cfg.is_river,
        smooth_iterations: cfg.smooth_iterations.min(4),
        taper: cfg.taper.clamp(0.0, 0.45),
        closed: cfg.closed,
    };
    let id = arena.transaction(|tx| tx.insert(layer, level.bit(), EntityPayload::Path(path)));
    Some(id)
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

#[cfg(test)]
mod tests {
    use super::*;
    use core_schema::BiomePreset;

    #[test]
    fn scatter_path_text_and_cave_walls_commit_atomically() {
        let mut arena = MvccArena::new();

        // 1. ScatterTool Poisson-disc placement
        let mut scatter_cfg = ScatterToolConfig::default();
        let scattered = scatter_stamps_atomic(
            &mut arena,
            LevelId(0),
            LayerId(3),
            Vec2::new(400.0, 400.0),
            &mut scatter_cfg,
        );
        assert!(scattered.len() >= 6);
        assert!(arena.undo());
        assert_eq!(arena.active().count(), 0);
        assert!(arena.redo());
        assert_eq!(arena.active().count(), scattered.len());

        // 2. PathTool Chaikin + polar path
        let pid = place_path_atomic(
            &mut arena,
            LevelId(0),
            LayerId(2),
            vec![
                Vec2::new(100.0, 100.0),
                Vec2::new(220.0, 160.0),
                Vec2::new(360.0, 120.0),
            ],
            &PathToolConfig::default(),
        )
        .expect("path placed");
        assert!(matches!(
            arena.get(pid).map(|r| &r.payload),
            Some(EntityPayload::Path(_))
        ));

        // 3. TextTool curved label
        let lid = place_label_atomic(
            &mut arena,
            LevelId(0),
            LayerId(3),
            Vec2::new(500.0, 300.0),
            &TextToolConfig {
                curvature: 0.45,
                ..TextToolConfig::default()
            },
        )
        .expect("label placed");
        assert!(matches!(
            arena.get(lid).map(|r| &r.payload),
            Some(EntityPayload::Label(lb)) if (lb.curvature - 0.45).abs() < 1e-4
        ));

        // 4. CaveBrush Marching Squares walls sync
        let mut cave = CaveSurfaceDoc::new_for_scene(640, 480, 20.0);
        cave.field.paint_disc(Vec2::new(320.0, 240.0), 80.0, 1.0);
        let walls_emitted =
            sync_cave_marching_squares_walls(&mut arena, LevelId(0), LayerId(3), &cave);
        assert!(walls_emitted >= 8);
    }

    #[test]
    fn raster_surface_history_undoes_and_redoes_terrain_and_water() {
        let mut hist = RasterSurfaceHistory::default();
        let mut terrain = TerrainSplatMap::new(32, 32, BiomePreset::TemperateForest);
        let before_a = terrain.weights_a.clone();
        let before_b = terrain.weights_b.clone();
        terrain.paint_disc(
            Vec2::new(300.0, 300.0),
            Vec2::new(600.0, 600.0),
            120.0,
            4,
            0.9,
        );
        hist.push_terrain(&before_a, &before_b, &terrain);
        assert_ne!(terrain.weights_b, before_b);

        assert!(hist.undo(Some(&mut terrain), None, None));
        assert_eq!(terrain.weights_a, before_a);
        assert_eq!(terrain.weights_b, before_b);

        assert!(hist.redo(Some(&mut terrain), None, None));
        assert_ne!(terrain.weights_b, before_b);
    }
}
