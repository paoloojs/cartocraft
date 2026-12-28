//! Export modal UI (`PNG`, `WebP`, `Multiplane`, `16-bit Heightmap`, `.dd2vtt`) with
//! live tile-plan & peak-RAM readout and non-blocking progress feedback.

use super::CartoCraftApp;
#[cfg(not(target_arch = "wasm32"))]
use super::export_worker::ExportJobState;
use core_render::{
    DEFAULT_WEBP_MAX_RAM_BYTES, ExportFormat, ResolutionPreset, TiledExportConfig,
    WEBP_MAX_DIMENSION, plan_tiled_export,
};
use core_schema::LevelId;
use egui::Color32;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex};

/// Output format options exposed in the Export modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExportChoice {
    Png,
    Webp,
    MultiplanePng,
    Heightmap16Png,
    UniversalVtt,
}

impl ExportChoice {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG (Streaming, 16K+ safe)",
            Self::Webp => "WebP (Lossless)",
            Self::MultiplanePng => "Multiplane (Separate Layer PNGs)",
            Self::Heightmap16Png => "16-bit Heightmap (Grayscale PNG)",
            Self::UniversalVtt => "Universal VTT (.dd2vtt + Rendered Image)",
        }
    }

    pub(crate) const fn to_core_format(self) -> ExportFormat {
        match self {
            Self::Png | Self::UniversalVtt => ExportFormat::Png,
            Self::Webp => ExportFormat::Webp,
            Self::MultiplanePng => ExportFormat::MultiplanePng,
            Self::Heightmap16Png => ExportFormat::Heightmap16Png,
        }
    }
}

/// Resolution preset choices exposed in the Export modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResolutionChoice {
    Native,
    Preset4K,
    Preset8K,
    Preset16K,
    CustomPxPerGrid,
}

impl ResolutionChoice {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Native => "Native Scene Size",
            Self::Preset4K => "4K (4096 px max)",
            Self::Preset8K => "8K (8192 px max)",
            Self::Preset16K => "16K (16384 px max)",
            Self::CustomPxPerGrid => "Custom px / grid",
        }
    }
}

/// Persistent UI state for the Export modal dialog.
pub(crate) struct ExportDialogState {
    pub(crate) open: bool,
    pub(crate) format: ExportChoice,
    pub(crate) resolution: ResolutionChoice,
    pub(crate) custom_ppg: f32,
    pub(crate) tile_size: u32,
    pub(crate) halo_px: u32,
    pub(crate) include_grid: bool,
    pub(crate) include_lighting: bool,
    pub(crate) include_tokens: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) active_job: Option<Arc<Mutex<ExportJobState>>>,
}

impl Default for ExportDialogState {
    fn default() -> Self {
        Self {
            open: false,
            format: ExportChoice::Png,
            resolution: ResolutionChoice::Native,
            custom_ppg: 140.0,
            tile_size: 2048,
            halo_px: 64,
            include_grid: true,
            include_lighting: true,
            include_tokens: false,
            #[cfg(not(target_arch = "wasm32"))]
            active_job: None,
        }
    }
}

impl ExportDialogState {
    pub(crate) fn build_config(&self, level: LevelId) -> TiledExportConfig {
        let resolution = match self.resolution {
            ResolutionChoice::Native => ResolutionPreset::Native,
            ResolutionChoice::Preset4K => ResolutionPreset::Preset4K,
            ResolutionChoice::Preset8K => ResolutionPreset::Preset8K,
            ResolutionChoice::Preset16K => ResolutionPreset::Preset16K,
            ResolutionChoice::CustomPxPerGrid => ResolutionPreset::CustomPxPerGrid(self.custom_ppg),
        };
        TiledExportConfig {
            level,
            format: self.format.to_core_format(),
            resolution,
            tile_size: self.tile_size.max(256),
            halo_px: self.halo_px,
            include_grid: self.include_grid,
            include_lighting: self.include_lighting,
            include_tokens: self.include_tokens,
            water_time_sec: 0.0,
            webp_max_ram_bytes: DEFAULT_WEBP_MAX_RAM_BYTES,
        }
    }
}

impl CartoCraftApp {
    pub(crate) fn draw_export_modal(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        let job_snapshot = self.poll_export_job(ctx);
        #[cfg(target_arch = "wasm32")]
        let job_snapshot: Option<(usize, usize, String)> = None;

        if !self.export_dialog.open {
            return;
        }

        let mut open = self.export_dialog.open;
        let mut close_clicked = false;
        #[cfg(not(target_arch = "wasm32"))]
        let mut trigger_export = false;
        let is_running = job_snapshot.is_some();

        egui::Window::new("Export Map (Export-Safe Tiled Renderer)")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.add_enabled_ui(!is_running, |ui| {
                    egui::Grid::new("export_modal_grid")
                        .num_columns(2)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Format:");
                            egui::ComboBox::from_id_salt("export_format_cb")
                                .selected_text(self.export_dialog.format.label())
                                .show_ui(ui, |ui| {
                                    for choice in [
                                        ExportChoice::Png,
                                        ExportChoice::Webp,
                                        ExportChoice::MultiplanePng,
                                        ExportChoice::Heightmap16Png,
                                        ExportChoice::UniversalVtt,
                                    ] {
                                        ui.selectable_value(
                                            &mut self.export_dialog.format,
                                            choice,
                                            choice.label(),
                                        );
                                    }
                                });
                            ui.end_row();

                            ui.label("Resolution:");
                            egui::ComboBox::from_id_salt("export_res_cb")
                                .selected_text(self.export_dialog.resolution.label())
                                .show_ui(ui, |ui| {
                                    for res in [
                                        ResolutionChoice::Native,
                                        ResolutionChoice::Preset4K,
                                        ResolutionChoice::Preset8K,
                                        ResolutionChoice::Preset16K,
                                        ResolutionChoice::CustomPxPerGrid,
                                    ] {
                                        ui.selectable_value(
                                            &mut self.export_dialog.resolution,
                                            res,
                                            res.label(),
                                        );
                                    }
                                });
                            ui.end_row();

                            if self.export_dialog.resolution == ResolutionChoice::CustomPxPerGrid {
                                ui.label("Pixels / Grid:");
                                ui.add(
                                    egui::DragValue::new(&mut self.export_dialog.custom_ppg)
                                        .range(32.0..=512.0)
                                        .speed(2.0),
                                );
                                ui.end_row();
                            }

                            ui.label("Tile / Halo:");
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt("export_tile_sz")
                                    .width(80.0)
                                    .selected_text(format!("{} px", self.export_dialog.tile_size))
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut self.export_dialog.tile_size,
                                            1024,
                                            "1024 px",
                                        );
                                        ui.selectable_value(
                                            &mut self.export_dialog.tile_size,
                                            2048,
                                            "2048 px",
                                        );
                                    });
                                ui.label("Halo:");
                                ui.add(
                                    egui::DragValue::new(&mut self.export_dialog.halo_px)
                                        .range(0..=128)
                                        .suffix(" px"),
                                );
                            });
                            ui.end_row();
                        });

                    if self.export_dialog.format != ExportChoice::Heightmap16Png {
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.export_dialog.include_grid, "Grid");
                            ui.checkbox(&mut self.export_dialog.include_lighting, "Lights");
                            ui.checkbox(&mut self.export_dialog.include_tokens, "Tokens");
                        });
                    }
                });

                let cfg = self.export_dialog.build_config(self.active_level);
                let (out_w, out_h) = cfg.output_dimensions(&self.scene);
                let tiles = plan_tiled_export(out_w, out_h, cfg.tile_size, cfg.halo_px);
                let peak_mb = cfg.estimated_peak_ram_bytes(&self.scene) / (1024 * 1024);

                ui.separator();
                ui.label(format!(
                    "Plan: {out_w} x {out_h} px | {} tile(s) ({}px + {}px halo) | Est. peak RAM: ~{} MB",
                    tiles.len(),
                    cfg.tile_size,
                    cfg.halo_px,
                    peak_mb.max(1)
                ));
                ui.small("Editor overlays, selection gizmos, and TraceImage are strictly excluded.");

                let webp_blocked = self.export_dialog.format == ExportChoice::Webp
                    && (out_w > WEBP_MAX_DIMENSION
                        || out_h > WEBP_MAX_DIMENSION
                        || cfg.estimated_peak_ram_bytes(&self.scene) > 512 * 1024 * 1024);
                if webp_blocked {
                    ui.colored_label(
                        Color32::from_rgb(245, 165, 80),
                        "WebP exceeds 16383 px / 512 MB cap — switch to streaming PNG for 16K+.",
                    );
                }

                if let Some((done, total, stage)) = &job_snapshot {
                    ui.separator();
                    let frac = (*done as f32 / (*total).max(1) as f32).clamp(0.0, 1.0);
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .text(format!("{stage}: {done}/{total} tiles")),
                    );
                }

                ui.separator();
                ui.horizontal(|ui| {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        if ui
                            .add_enabled(
                                !is_running && !webp_blocked,
                                egui::Button::new("Choose Destination & Export..."),
                            )
                            .clicked()
                        {
                            trigger_export = true;
                        }
                    }
                    #[cfg(target_arch = "wasm32")]
                    {
                        ui.small("Local disk export is available in the desktop native build.");
                    }
                    if ui.button("Close").clicked() {
                        close_clicked = true;
                    }
                });
            });

        self.export_dialog.open = open && !close_clicked;

        #[cfg(not(target_arch = "wasm32"))]
        if trigger_export {
            self.start_export_dialog();
        }
    }
}
