//! Native atomic disk export helpers (`temp file -> sync_all() -> rename`) for
//! [`TiledExportRenderer`].

use super::encode::{StreamingRgbaPng, write_stream_atomic};
use super::raster_scene::SurfaceTileBackend;
use super::renderer::TiledExportRenderer;
use super::tile_composite::{sanitize_filename, stream_rgba_bands, visible_layers_for_level};
use super::types::{
    ExportError, ExportFormat, ExportProgress, TiledExportConfig, plan_tiled_export,
};
use std::io::Write;
use std::path::{Path, PathBuf};

impl TiledExportRenderer<'_> {
    /// Atomically exports PNG, WebP, or 16-bit Heightmap directly to `path` on native targets
    /// (`temp file -> sync_all() -> rename`).
    ///
    /// # Errors
    /// Returns [`ExportError`] on encoding or filesystem failure.
    pub fn export_to_path_atomic<B, F>(
        &self,
        path: &Path,
        config: &TiledExportConfig,
        backend: &mut B,
        on_progress: F,
    ) -> Result<(), ExportError>
    where
        B: SurfaceTileBackend,
        F: FnMut(ExportProgress),
    {
        match config.format {
            ExportFormat::Png => write_stream_atomic(path, |w| {
                self.render_png_to_writer(config, backend, w, on_progress)
            }),
            ExportFormat::Heightmap16Png => write_stream_atomic(path, |w| {
                self.render_heightmap16_to_writer(config, w, on_progress)
            }),
            ExportFormat::Webp => {
                let bytes = self.render_webp_bytes(config, backend, on_progress)?;
                write_stream_atomic(path, |w| {
                    w.write_all(&bytes)?;
                    Ok(())
                })
            }
            ExportFormat::MultiplanePng => {
                let dir = path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or_else(|| Path::new("."));
                let _ = self.export_multiplane_to_dir_atomic(dir, config, backend, on_progress)?;
                Ok(())
            }
        }
    }

    /// Atomically streams one transparent PNG per visible layer into `dir` on native targets.
    ///
    /// # Errors
    /// Returns [`ExportError`] on encoding or filesystem failure.
    pub fn export_multiplane_to_dir_atomic<B, F>(
        &self,
        dir: &Path,
        config: &TiledExportConfig,
        backend: &mut B,
        mut on_progress: F,
    ) -> Result<Vec<PathBuf>, ExportError>
    where
        B: SurfaceTileBackend,
        F: FnMut(ExportProgress),
    {
        let (out_w, out_h) = config.output_dimensions(self.scene());
        if out_w == 0 || out_h == 0 {
            return Err(ExportError::InvalidDimensions);
        }
        std::fs::create_dir_all(dir)?;
        let visible = visible_layers_for_level(self.scene(), config.level);
        let (eval, entity_layers) = self.evaluate_with_layer_map(config.level);
        let ctx = self.composite_context(&eval, &entity_layers);
        let tiles_per_layer =
            plan_tiled_export(out_w, out_h, config.tile_size, config.halo_px).len();
        let total_all = tiles_per_layer * visible.len();
        let mut written = Vec::with_capacity(visible.len());

        for (i, &layer) in visible.iter().enumerate() {
            let file_name = format!("{:02}_{}.png", i + 1, sanitize_filename(&layer.name));
            let target_path = dir.join(file_name);
            write_stream_atomic(&target_path, |w| {
                let png = StreamingRgbaPng::new(w, out_w, out_h)?;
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
                )
            })?;
            written.push(target_path);
        }
        Ok(written)
    }
}
