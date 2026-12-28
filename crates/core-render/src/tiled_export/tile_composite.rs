//! Per-tile layer compositing, band-streaming loops, and cropped tile blitting helpers.

use super::encode::StreamingRgbaPng;
use super::raster_details::{
    render_grid_tile, render_label_tile, render_stamp_tile, render_token_tile,
};
use super::raster_scene::{SurfaceTileBackend, TileRenderTarget, composite_background_tile};
use super::raster_vectors::{
    render_cave_tile, render_floor_tile, render_light_tile, render_path_tile, render_portal_tile,
    render_roof_tile, render_wall_tile,
};
use super::types::{ExportError, ExportProgress, ExportTile, TiledExportConfig, plan_tiled_export};
use crate::scene_eval::EvaluatedScene;
use core_assets::DecodedImage;
use core_schema::{AssetId, EntityId, LayerDoc, LayerId, LayerKind, LevelId, SceneDocument};
use std::collections::HashMap;
use std::io::Write;

/// Read-only scene inputs shared across tiles during a streaming export pass.
pub struct TileCompositeContext<'a> {
    /// Source scene document (`trace_image` is intentionally never accessed).
    pub scene: &'a SceneDocument,
    /// Optional decoded background image.
    pub background: Option<&'a DecodedImage>,
    /// Decoded stamp sprite lookup cache.
    pub stamps: &'a HashMap<AssetId, DecodedImage>,
    /// Evaluated visible geometry, roofs, lights, and visions on the active level.
    pub eval: &'a EvaluatedScene,
    /// Owning layer ID for every active entity on the target level.
    pub entity_layers: &'a HashMap<EntityId, LayerId>,
}

/// Streams RGBA8 tile-row bands into `png`, keeping peak RAM bounded to one strip + one tile.
///
/// # Errors
/// Returns [`ExportError`] on PNG encoding or I/O failures.
#[allow(clippy::too_many_arguments)] // Streaming coordinator keeps tile/strip buffers local.
pub fn stream_rgba_bands<W, B, F>(
    ctx: &TileCompositeContext<'_>,
    config: &TiledExportConfig,
    out_dims: (u32, u32),
    layers: &[&LayerDoc],
    backend: &mut B,
    stage: &str,
    progress_offset_total: (usize, usize),
    on_progress: &mut F,
    png: StreamingRgbaPng<W>,
) -> Result<(), ExportError>
where
    W: Write,
    B: SurfaceTileBackend,
    F: FnMut(ExportProgress),
{
    let tiles = plan_tiled_export(out_dims.0, out_dims.1, config.tile_size, config.halo_px);
    let total = if progress_offset_total.1 > 0 {
        progress_offset_total.1
    } else {
        tiles.len()
    };
    let mut completed = progress_offset_total.0;

    png.write_stream(|stream| {
        let mut tile_buf = Vec::new();
        let mut strip_rgba = Vec::new();
        let mut cursor = 0usize;
        while cursor < tiles.len() {
            let row_idx = tiles[cursor].row;
            let strip_h = tiles[cursor].dst_rect.3;
            strip_rgba.clear();
            strip_rgba.resize((out_dims.0 as usize) * (strip_h as usize) * 4, 0u8);

            while cursor < tiles.len() && tiles[cursor].row == row_idx {
                let tile = tiles[cursor];
                render_rgba_tile(ctx, config, out_dims, tile, layers, backend, &mut tile_buf);
                blit_cropped_rgba(
                    &tile_buf,
                    tile.render_rect.2,
                    tile.crop_offset,
                    &mut strip_rgba,
                    out_dims.0,
                    (tile.dst_rect.0, 0),
                    (tile.dst_rect.2, tile.dst_rect.3),
                );
                completed += 1;
                on_progress(ExportProgress {
                    completed_tiles: completed,
                    total_tiles: total,
                    stage: stage.to_string(),
                });
                cursor += 1;
            }
            stream.write_all(&strip_rgba)?;
        }
        Ok(())
    })
}

/// Renders one padded RGBA8 tile for the requested `layers` slice in Z-order.
pub fn render_rgba_tile<B: SurfaceTileBackend>(
    ctx: &TileCompositeContext<'_>,
    config: &TiledExportConfig,
    out_dims: (u32, u32),
    tile: ExportTile,
    layers: &[&LayerDoc],
    backend: &mut B,
    tile_rgba: &mut Vec<u8>,
) {
    let tw = tile.render_rect.2;
    let th = tile.render_rect.3;
    tile_rgba.clear();
    tile_rgba.resize((tw as usize) * (th as usize) * 4, 0u8);

    let target = TileRenderTarget {
        render_rect: tile.render_rect,
        output_dims: out_dims,
        scene_dims: ctx.scene.dimensions,
        water_time_sec: config.water_time_sec,
    };

    let primary_base = ctx
        .scene
        .layers
        .iter()
        .find(|l| l.kind == LayerKind::BaseColor)
        .map(|l| l.id);
    let primary_surface = ctx
        .scene
        .layers
        .iter()
        .find(|l| matches!(l.kind, LayerKind::Brush | LayerKind::Land))
        .map(|l| l.id);

    for layer in layers {
        let op = layer.opacity.clamp(0.0, 1.0);
        let on_layer = |id: EntityId| ctx.entity_layers.get(&id).copied() == Some(layer.id);

        if Some(layer.id) == primary_base
            && let Some(bg) = ctx.background
        {
            composite_background_tile(bg, target, op, tile_rgba);
        }
        if Some(layer.id) == primary_surface {
            if let Some(splat) = &ctx.scene.terrain {
                backend.render_terrain_tile(splat, target, op, tile_rgba);
            }
            if let Some(water) = &ctx.scene.water {
                backend.render_water_tile(water, target, op, tile_rgba);
            }
            if let Some(cave) = &ctx.scene.cave {
                render_cave_tile(cave, op, target, tile_rgba);
            }
        }
        if layer.kind == LayerKind::Grid && config.include_grid {
            render_grid_tile(ctx.scene, op, target, tile_rgba);
        }
        for (id, fop, fl) in &ctx.eval.floors {
            if on_layer(*id) {
                render_floor_tile(fl, *fop, target, tile_rgba);
            }
        }
        for (id, pop, path) in &ctx.eval.paths {
            if on_layer(*id) {
                render_path_tile(path, *pop, target, tile_rgba);
            }
        }
        for (id, sop, stamp) in &ctx.eval.stamps {
            if on_layer(*id) {
                render_stamp_tile(stamp, *sop, ctx.stamps, target, tile_rgba);
            }
        }
        if config.include_lighting {
            for light in &ctx.eval.lights {
                if on_layer(light.id) {
                    render_light_tile(light, target, tile_rgba);
                }
            }
        }
        for (id, wop, a, b) in &ctx.eval.walls {
            if on_layer(*id) {
                render_wall_tile(*a, *b, *wop, target, tile_rgba);
            }
        }
        for (id, pop, portal) in &ctx.eval.portals {
            if on_layer(*id) {
                render_portal_tile(portal, *pop, target, tile_rgba);
            }
        }
        for roof in &ctx.eval.roofs {
            if on_layer(roof.id) {
                render_roof_tile(roof, target, tile_rgba);
            }
        }
        for (id, lop, label) in &ctx.eval.labels {
            if on_layer(*id) {
                render_label_tile(label, *lop, target, tile_rgba);
            }
        }
        if config.include_tokens {
            for vis in &ctx.eval.visions {
                if on_layer(vis.id) {
                    render_token_tile(vis, target, tile_rgba);
                }
            }
        }
    }
}

/// Returns all visible layers active on `level` in bottom-to-top Z-order.
#[must_use]
pub fn visible_layers_for_level(scene: &SceneDocument, level: LevelId) -> Vec<&LayerDoc> {
    let bit = level.bit();
    scene
        .layers
        .iter()
        .filter(|l| l.visible && (l.levels_mask & bit) != 0)
        .collect()
}

/// Converts a layer name into a filesystem-safe ASCII stem.
#[must_use]
pub fn sanitize_filename(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "layer".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Copies the inner unpadded rectangle of an RGBA8 tile into `dst`.
pub fn blit_cropped_rgba(
    src: &[u8],
    src_w: u32,
    crop: (u32, u32),
    dst: &mut [u8],
    dst_w: u32,
    dst_origin: (u32, u32),
    size: (u32, u32),
) {
    let row_bytes = (size.0 as usize) * 4;
    for y in 0..size.1 {
        let src_off = ((crop.1 + y) as usize * src_w as usize + crop.0 as usize) * 4;
        let dst_off = ((dst_origin.1 + y) as usize * dst_w as usize + dst_origin.0 as usize) * 4;
        if src_off + row_bytes <= src.len() && dst_off + row_bytes <= dst.len() {
            dst[dst_off..dst_off + row_bytes].copy_from_slice(&src[src_off..src_off + row_bytes]);
        }
    }
}

/// Copies the inner unpadded rectangle of a 16-bit heightmap tile into `dst`.
pub fn blit_cropped_u16(
    src: &[u16],
    src_w: u32,
    crop: (u32, u32),
    dst: &mut [u16],
    dst_w: u32,
    dst_origin: (u32, u32),
    size: (u32, u32),
) {
    let count = size.0 as usize;
    for y in 0..size.1 {
        let src_off = (crop.1 + y) as usize * src_w as usize + crop.0 as usize;
        let dst_off = (dst_origin.1 + y) as usize * dst_w as usize + dst_origin.0 as usize;
        if src_off + count <= src.len() && dst_off + count <= dst.len() {
            dst[dst_off..dst_off + count].copy_from_slice(&src[src_off..src_off + count]);
        }
    }
}
