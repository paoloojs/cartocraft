//! Non-blocking native background export worker with atomic saves and tile progress.

use super::CartoCraftApp;
use super::export_dialog::ExportChoice;
use crate::export_gpu::WgpuTileSurfaceBackend;
use core_format::save_uvtt_atomic;
use core_render::{
    ExportProgress, SoftwareSurfaceBackend, SurfaceTileBackend, TiledExportConfig,
    TiledExportRenderer,
};
use core_schema::SceneDocument;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Shared progress and completion state for a background export thread.
#[derive(Debug, Default)]
pub(crate) struct ExportJobState {
    pub(crate) running: bool,
    pub(crate) completed_tiles: usize,
    pub(crate) total_tiles: usize,
    pub(crate) stage: String,
    pub(crate) finished_message: Option<String>,
    pub(crate) error_message: Option<String>,
}

impl CartoCraftApp {
    /// Polls any active background export job, requesting repaints while running and
    /// reporting final completion or errors to `self.status_message`.
    pub(crate) fn poll_export_job(
        &mut self,
        ctx: &egui::Context,
    ) -> Option<(usize, usize, String)> {
        let job_arc = self.export_dialog.active_job.clone()?;
        let Ok(state) = job_arc.lock() else {
            return None;
        };
        if state.running {
            ctx.request_repaint();
            return Some((
                state.completed_tiles,
                state.total_tiles,
                state.stage.clone(),
            ));
        }
        if let Some(msg) = &state.finished_message {
            self.status_message = msg.clone();
        } else if let Some(err) = &state.error_message {
            self.status_message = format!("Export failed: {err}");
        }
        drop(state);
        self.export_dialog.active_job = None;
        None
    }

    /// Prompts the user for an output path/folder via native `rfd` dialog and launches
    /// the tiled export on a dedicated background worker thread.
    pub(crate) fn start_export_dialog(&mut self) {
        let format = self.export_dialog.format;
        let base_name = sanitize_stem(&self.scene.name);

        let target: Option<PathBuf> = match format {
            ExportChoice::Png => rfd::FileDialog::new()
                .add_filter("PNG Image (.png)", &["png"])
                .set_file_name(format!("{base_name}.png"))
                .save_file(),
            ExportChoice::Webp => rfd::FileDialog::new()
                .add_filter("WebP Image (.webp)", &["webp"])
                .set_file_name(format!("{base_name}.webp"))
                .save_file(),
            ExportChoice::Heightmap16Png => rfd::FileDialog::new()
                .add_filter("16-bit Heightmap PNG (.png)", &["png"])
                .set_file_name(format!("{base_name}_heightmap16.png"))
                .save_file(),
            ExportChoice::UniversalVtt => rfd::FileDialog::new()
                .add_filter("Universal VTT (.dd2vtt)", &["dd2vtt"])
                .set_file_name(format!("{base_name}.dd2vtt"))
                .save_file(),
            ExportChoice::MultiplanePng => rfd::FileDialog::new().pick_folder(),
        };

        let Some(path) = target else {
            return;
        };

        let doc = self.export_current_scene_doc();
        let config = self.export_dialog.build_config(self.active_level);
        let gpu_handles = self.export_gpu.clone();

        let job = Arc::new(Mutex::new(ExportJobState {
            running: true,
            completed_tiles: 0,
            total_tiles: 1,
            stage: "Preparing export".to_string(),
            finished_message: None,
            error_message: None,
        }));
        self.export_dialog.active_job = Some(Arc::clone(&job));
        self.status_message = format!("Exporting to {}...", path.display());

        let spawn_res = std::thread::Builder::new()
            .name("cartocraft-export".to_string())
            .spawn(move || {
                let outcome =
                    run_export_job(&doc, &config, format, &path, gpu_handles, Arc::clone(&job));
                if let Ok(mut st) = job.lock() {
                    st.running = false;
                    match outcome {
                        Ok(msg) => st.finished_message = Some(msg),
                        Err(err) => st.error_message = Some(err),
                    }
                }
            });

        if let Err(err) = spawn_res {
            self.export_dialog.active_job = None;
            self.status_message = format!("Failed to spawn export worker: {err}");
        }
    }
}

fn run_export_job(
    doc: &SceneDocument,
    config: &TiledExportConfig,
    choice: ExportChoice,
    path: &std::path::Path,
    gpu_handles: Option<(eframe::wgpu::Device, eframe::wgpu::Queue)>,
    job: Arc<Mutex<ExportJobState>>,
) -> Result<String, String> {
    let renderer = TiledExportRenderer::from_scene(doc);
    let mut on_progress = move |p: ExportProgress| {
        if let Ok(mut st) = job.lock() {
            st.completed_tiles = p.completed_tiles;
            st.total_tiles = p.total_tiles.max(1);
            st.stage = p.stage;
        }
    };

    if let Some((device, queue)) = gpu_handles {
        let mut backend = WgpuTileSurfaceBackend::new(device, queue);
        execute_with_backend(
            &renderer,
            doc,
            config,
            choice,
            path,
            &mut backend,
            &mut on_progress,
        )
    } else {
        let mut backend = SoftwareSurfaceBackend;
        execute_with_backend(
            &renderer,
            doc,
            config,
            choice,
            path,
            &mut backend,
            &mut on_progress,
        )
    }
}

fn execute_with_backend<B: SurfaceTileBackend>(
    renderer: &TiledExportRenderer<'_>,
    doc: &SceneDocument,
    config: &TiledExportConfig,
    choice: ExportChoice,
    path: &std::path::Path,
    backend: &mut B,
    on_progress: &mut impl FnMut(ExportProgress),
) -> Result<String, String> {
    let (out_w, out_h) = config.output_dimensions(doc);
    match choice {
        ExportChoice::MultiplanePng => {
            let paths = renderer
                .export_multiplane_to_dir_atomic(path, config, backend, on_progress)
                .map_err(|e| e.to_string())?;
            Ok(format!(
                "Exported {} multiplane layer PNG(s) ({out_w}x{out_h}) to {}",
                paths.len(),
                path.display()
            ))
        }
        ExportChoice::UniversalVtt => {
            let png_bytes = renderer
                .render_png_bytes(config, backend, on_progress)
                .map_err(|e| e.to_string())?;
            let scaled_ppg =
                doc.grid.safe_cell_size() * (out_w as f32 / doc.dimensions.0.max(1) as f32);
            save_uvtt_atomic(path, doc, Some(&png_bytes), Some(scaled_ppg))
                .map_err(|e| e.to_string())?;
            Ok(format!(
                "Exported Universal VTT ({out_w}x{out_h}, embedded PNG) to {}",
                path.display()
            ))
        }
        ExportChoice::Png | ExportChoice::Webp | ExportChoice::Heightmap16Png => {
            renderer
                .export_to_path_atomic(path, config, backend, on_progress)
                .map_err(|e| e.to_string())?;
            Ok(format!(
                "Exported {} ({out_w}x{out_h}) atomically to {}",
                choice.label(),
                path.display()
            ))
        }
    }
}

fn sanitize_stem(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "map".to_string()
    } else {
        trimmed.to_string()
    }
}
