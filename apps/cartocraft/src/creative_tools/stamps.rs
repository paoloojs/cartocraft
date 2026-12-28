//! `ObjectTool` and `ScatterTool` (Poisson-disc blue-noise stamp placement).

use core_assets::BuiltinStampKind;
use core_geom::{DeterministicRng, poisson_disc_in_circle};
use core_history::MvccArena;
use core_schema::{
    AssetId, BlendMode, ColorRgba, EntityId, EntityPayload, LayerId, LevelId, StampEntity,
};
use glam::Vec2;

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
