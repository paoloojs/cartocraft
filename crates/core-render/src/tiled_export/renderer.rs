//! Streaming [`TiledExportRenderer`] orchestrating bounded tile rendering, band-by-band
//! PNG/heightmap streaming, Multiplane layer isolation, and atomic native writes.

use super::encode::{
    StreamingGray16Png, StreamingRgbaPng, WEBP_MAX_DIMENSION, encode_webp_rgba8, write_u16_band_be,
};
use super::heightmap::render_heightmap_tile;
use super::raster_scene::{SurfaceTileBackend, TileRenderTarget};
use super::tile_composite::{
    TileCompositeContext, blit_cropped_rgba, blit_cropped_u16, render_rgba_tile, sanitize_filename,
    stream_rgba_bands, visible_layers_for_level,
};
use super::types::{
    ExportError, ExportProgress, MultiplaneLayerOutput, TiledExportConfig, plan_tiled_export,
};
use crate::scene_eval::{EvaluatedScene, evaluate_scene_filtered};
use core_assets::{DecodedImage, synthesize_builtin_rgba};
use core_history::MvccArena;
use core_schema::{AssetId, EntityId, EntityPayload, LayerId, LevelId, SceneDocument};
use std::collections::HashMap;
use std::io::Write;

/// Export-safe, streaming high-resolution map renderer.
///
/// Consumes only [`SceneDocument`] and evaluated [`EvaluatedScene`] data — structurally
/// unreachable from interactive editor overlays and guaranteed to exclude `trace_image`.
pub struct TiledExportRenderer<'a> {
    scene: &'a SceneDocument,
    arena: MvccArena<EntityPayload>,
    background: Option<DecodedImage>,
    stamps: HashMap<AssetId, DecodedImage>,
}

impl<'a> TiledExportRenderer<'a> {
    /// Prepares an export-safe renderer from a [`SceneDocument`] snapshot.
    #[must_use]
    pub fn from_scene(scene: &'a SceneDocument) -> Self {
        let mut arena = MvccArena::new();
        let mut stamps = HashMap::new();
        for (_, layer_id, levels_mask, payload) in &scene.entities {
            if let EntityPayload::Stamp(s) = payload
                && !stamps.contains_key(&s.asset)
                && let Some(img) = synthesize_builtin_rgba(s.asset, 128, false)
            {
                stamps.insert(s.asset, img);
            }
            arena.insert(*layer_id, *levels_mask, payload.clone(), false);
        }
        let background = scene.background_image_png.as_deref().and_then(|bytes| {
            image::load_from_memory(bytes).ok().map(|img| {
                let rgba = img.to_rgba8();
                DecodedImage {
                    id: AssetId(0),
                    width: rgba.width(),
                    height: rgba.height(),
                    rgba: rgba.into_raw(),
                    is_thumbnail: false,
                }
            })
        });
        Self {
            scene,
            arena,
            background,
            stamps,
        }
    }

    /// Inserts or overrides a decoded stamp texture for export rendering.
    pub fn register_stamp_image(&mut self, asset: AssetId, image: DecodedImage) {
        self.stamps.insert(asset, image);
    }

    /// Streams a composite RGBA8 PNG directly into `writer` one tile-row band at a time.
    ///
    /// # Errors
    /// Returns [`ExportError`] on invalid dimensions or PNG/I/O failures.
    pub fn render_png_to_writer<W, B, F>(
        &self,
        config: &TiledExportConfig,
        backend: &mut B,
        writer: W,
        mut on_progress: F,
    ) -> Result<(), ExportError>
    where
        W: Write,
        B: SurfaceTileBackend,
        F: FnMut(ExportProgress),
    {
        let (out_w, out_h) = config.output_dimensions(self.scene);
        if out_w == 0 || out_h == 0 {
            return Err(ExportError::InvalidDimensions);
        }
        let visible_layers = visible_layers_for_level(self.scene, config.level);
        let (eval, entity_layers) = self.evaluate_with_layer_map(config.level);
        let ctx = self.composite_context(&eval, &entity_layers);
        let png = StreamingRgbaPng::new(writer, out_w, out_h)?;
        stream_rgba_bands(
            &ctx,
            config,
            (out_w, out_h),
            &visible_layers,
            backend,
            "Composite",
            (0, 0),
            &mut on_progress,
            png,
        )
    }

    /// Renders a composite RGBA8 PNG into an in-memory `Vec<u8>`.
    ///
    /// # Errors
    /// Returns [`ExportError`] on encoding failures.
    pub fn render_png_bytes<B, F>(
        &self,
        config: &TiledExportConfig,
        backend: &mut B,
        on_progress: F,
    ) -> Result<Vec<u8>, ExportError>
    where
        B: SurfaceTileBackend,
        F: FnMut(ExportProgress),
    {
        let mut out = Vec::new();
        self.render_png_to_writer(config, backend, &mut out, on_progress)?;
        Ok(out)
    }

    /// Renders a composite lossless WebP into an in-memory `Vec<u8>` via the bounded tile pipeline.
    ///
    /// # Errors
    /// Returns [`ExportError::WebpLimitExceeded`] if the image exceeds WebP caps or RAM budget.
    pub fn render_webp_bytes<B, F>(
        &self,
        config: &TiledExportConfig,
        backend: &mut B,
        mut on_progress: F,
    ) -> Result<Vec<u8>, ExportError>
    where
        B: SurfaceTileBackend,
        F: FnMut(ExportProgress),
    {
        let (out_w, out_h) = config.output_dimensions(self.scene);
        let est = (out_w as usize)
            .saturating_mul(out_h as usize)
            .saturating_mul(4);
        if out_w > WEBP_MAX_DIMENSION
            || out_h > WEBP_MAX_DIMENSION
            || est > config.webp_max_ram_bytes
        {
            return Err(ExportError::WebpLimitExceeded {
                width: out_w,
                height: out_h,
                estimated_bytes: est,
                max_bytes: config.webp_max_ram_bytes,
            });
        }
        let tiles = plan_tiled_export(out_w, out_h, config.tile_size, config.halo_px);
        let visible_layers = visible_layers_for_level(self.scene, config.level);
        let (eval, entity_layers) = self.evaluate_with_layer_map(config.level);
        let ctx = self.composite_context(&eval, &entity_layers);

        let mut full_rgba = vec![0u8; est];
        let mut tile_buf = Vec::new();
        let total = tiles.len();
        for (idx, tile) in tiles.iter().enumerate() {
            render_rgba_tile(
                &ctx,
                config,
                (out_w, out_h),
                *tile,
                &visible_layers,
                backend,
                &mut tile_buf,
            );
            blit_cropped_rgba(
                &tile_buf,
                tile.render_rect.2,
                tile.crop_offset,
                &mut full_rgba,
                out_w,
                (tile.dst_rect.0, tile.dst_rect.1),
                (tile.dst_rect.2, tile.dst_rect.3),
            );
            on_progress(ExportProgress {
                completed_tiles: idx + 1,
                total_tiles: total,
                stage: "WebP Composite".to_string(),
            });
        }
        encode_webp_rgba8(out_w, out_h, &full_rgba, config.webp_max_ram_bytes)
    }

    /// Streams a 16-bit grayscale PNG heightmap directly into `writer` one tile-row band at a time.
    ///
    /// # Errors
    /// Returns [`ExportError`] on invalid dimensions or encoding/I/O failures.
    pub fn render_heightmap16_to_writer<W, F>(
        &self,
        config: &TiledExportConfig,
        writer: W,
        mut on_progress: F,
    ) -> Result<(), ExportError>
    where
        W: Write,
        F: FnMut(ExportProgress),
    {
        let (out_w, out_h) = config.output_dimensions(self.scene);
        if out_w == 0 || out_h == 0 {
            return Err(ExportError::InvalidDimensions);
        }
        let tiles = plan_tiled_export(out_w, out_h, config.tile_size, config.halo_px);
        let eval = evaluate_scene_filtered(&self.arena, config.level, &self.scene.layers);
        let png = StreamingGray16Png::new(writer, out_w, out_h)?;
        let total = tiles.len();
        let mut completed = 0usize;

        png.write_stream(|stream| {
            let mut tile_u16 = Vec::new();
            let mut strip_u16 = Vec::new();
            let mut row_scratch = Vec::new();
            let mut cursor = 0usize;
            while cursor < tiles.len() {
                let row_idx = tiles[cursor].row;
                let strip_h = tiles[cursor].dst_rect.3;
                strip_u16.clear();
                strip_u16.resize((out_w as usize) * (strip_h as usize), 0u16);

                while cursor < tiles.len() && tiles[cursor].row == row_idx {
                    let tile = tiles[cursor];
                    let tw = tile.render_rect.2;
                    let th = tile.render_rect.3;
                    tile_u16.clear();
                    tile_u16.resize((tw as usize) * (th as usize), 0u16);
                    let target = TileRenderTarget {
                        render_rect: tile.render_rect,
                        output_dims: (out_w, out_h),
                        scene_dims: self.scene.dimensions,
                        water_time_sec: config.water_time_sec,
                    };
                    render_heightmap_tile(self.scene, &eval, target, &mut tile_u16);
                    blit_cropped_u16(
                        &tile_u16,
                        tw,
                        tile.crop_offset,
                        &mut strip_u16,
                        out_w,
                        (tile.dst_rect.0, 0),
                        (tile.dst_rect.2, tile.dst_rect.3),
                    );
                    completed += 1;
                    on_progress(ExportProgress {
                        completed_tiles: completed,
                        total_tiles: total,
                        stage: "16-bit Heightmap".to_string(),
                    });
                    cursor += 1;
                }
                write_u16_band_be(stream, &strip_u16, out_w as usize, &mut row_scratch)?;
            }
            Ok(())
        })
    }

    /// Renders a 16-bit grayscale heightmap PNG into an in-memory `Vec<u8>`.
    ///
    /// # Errors
    /// Returns [`ExportError`] on encoding failures.
    pub fn render_heightmap16_bytes<F>(
        &self,
        config: &TiledExportConfig,
        on_progress: F,
    ) -> Result<Vec<u8>, ExportError>
    where
        F: FnMut(ExportProgress),
    {
        let mut out = Vec::new();
        self.render_heightmap16_to_writer(config, &mut out, on_progress)?;
        Ok(out)
    }

    /// Renders one transparent RGBA8 PNG per visible layer (skipping hidden layers).
    ///
    /// # Errors
    /// Returns [`ExportError`] on encoding failures.
    pub fn render_multiplane_pngs<B, F>(
        &self,
        config: &TiledExportConfig,
        backend: &mut B,
        mut on_progress: F,
    ) -> Result<Vec<MultiplaneLayerOutput>, ExportError>
    where
        B: SurfaceTileBackend,
        F: FnMut(ExportProgress),
    {
        let (out_w, out_h) = config.output_dimensions(self.scene);
        if out_w == 0 || out_h == 0 {
            return Err(ExportError::InvalidDimensions);
        }
        let visible = visible_layers_for_level(self.scene, config.level);
        let (eval, entity_layers) = self.evaluate_with_layer_map(config.level);
        let ctx = self.composite_context(&eval, &entity_layers);
        let tiles_per_layer =
            plan_tiled_export(out_w, out_h, config.tile_size, config.halo_px).len();
        let total_all = tiles_per_layer * visible.len();
        let mut outputs = Vec::with_capacity(visible.len());

        for (i, &layer) in visible.iter().enumerate() {
            let mut png_bytes = Vec::new();
            let png = StreamingRgbaPng::new(&mut png_bytes, out_w, out_h)?;
            stream_rgba_bands(
                &ctx,
                config,
                (out_w, out_h),
                &[layer],
                backend,
                &layer.name,
                (i * tiles_per_layer, total_all),
                &mut on_progress,
                png,
            )?;
            outputs.push(MultiplaneLayerOutput {
                layer_id: layer.id,
                layer_name: layer.name.clone(),
                file_stem: format!("{:02}_{}", i + 1, sanitize_filename(&layer.name)),
                png_bytes,
            });
        }
        Ok(outputs)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn scene(&self) -> &'a SceneDocument {
        self.scene
    }

    pub(super) fn evaluate_with_layer_map(
        &self,
        level: LevelId,
    ) -> (EvaluatedScene, HashMap<EntityId, LayerId>) {
        let eval = evaluate_scene_filtered(&self.arena, level, &self.scene.layers);
        let entity_layers = self
            .arena
            .active_on_level(level.bit())
            .map(|rec| (rec.id, rec.layer_id))
            .collect();
        (eval, entity_layers)
    }

    pub(super) fn composite_context<'b>(
        &'b self,
        eval: &'b EvaluatedScene,
        entity_layers: &'b HashMap<EntityId, LayerId>,
    ) -> TileCompositeContext<'b> {
        TileCompositeContext {
            scene: self.scene,
            background: self.background.as_ref(),
            stamps: &self.stamps,
            eval,
            entity_layers,
        }
    }
}
