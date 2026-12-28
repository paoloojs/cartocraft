//! Native filesystem dialogs and scene/asset I/O helpers (non-WASM targets).

use super::CartoCraftApp;
use crate::selection::SelectionState;
use core_assets::is_gdpc_file;
use core_format::{import_uvtt_json, load_cmap_file, save_cmap_atomic, save_uvtt_atomic};
use core_history::MvccArena;
use core_render::{SoftwareSurfaceBackend, TiledExportConfig, TiledExportRenderer};
use core_schema::{
    EntityPayload, LayerId, LayerKind, LevelId, SceneDocument, TokenEntity, TraceImageDoc,
};
use glam::Vec2;
use std::sync::Arc;

impl CartoCraftApp {
    pub(crate) fn load_trace_image_dialog(&mut self, ctx: &egui::Context) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Reference Images", &["png", "jpg", "jpeg", "webp"])
            .pick_file()
        else {
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            self.status_message = "Failed to read TraceImage file".to_string();
            return;
        };
        let Ok(img) = image::load_from_memory(&bytes) else {
            self.status_message = "Unsupported TraceImage format".to_string();
            return;
        };
        let rgba = img.to_rgba8();
        let color_img = egui::ColorImage::from_rgba_unmultiplied(
            [rgba.width() as usize, rgba.height() as usize],
            rgba.as_raw(),
        );
        self.trace_tex = Some(ctx.load_texture(
            "trace_blueprint_tex",
            color_img,
            egui::TextureOptions::LINEAR,
        ));
        let label = path.file_name().map_or_else(
            || "Trace Image".to_string(),
            |s| s.to_string_lossy().into_owned(),
        );
        self.scene.trace_image = Some(TraceImageDoc {
            visible: true,
            locked: false,
            opacity: 0.45,
            offset: Vec2::ZERO,
            scale: 1.0,
            label,
            image_png: Some(bytes),
        });
        self.status_message =
            "Loaded TraceImage reference overlay (excluded from exports)".to_string();
    }

    pub(crate) fn load_scene_into_arena(&mut self, ctx: &egui::Context, scene: SceneDocument) {
        let mut arena = MvccArena::new();
        for (_id, layer_id, levels_mask, payload) in &scene.entities {
            arena.insert(*layer_id, *levels_mask, payload.clone(), false);
        }
        let has_token = arena
            .active()
            .any(|r| matches!(r.payload, EntityPayload::Token(_)));
        if !has_token {
            let center = Vec2::new(
                scene.dimensions.0 as f32 * 0.5,
                scene.dimensions.1 as f32 * 0.5,
            );
            arena.insert(
                LayerId(3),
                LevelId(0).bit(),
                EntityPayload::Token(TokenEntity {
                    name: "Observer".to_string(),
                    position: center,
                    radius: (scene.grid.safe_cell_size() * 0.35).clamp(12.0, 48.0),
                    vision_range: scene.grid.safe_cell_size() * 8.0,
                    color: core_schema::ColorRgba::new(0.32, 0.85, 0.62, 1.0),
                    scope: core_schema::SyncScope::LocalOnly,
                }),
                false,
            );
        }
        arena.create_snapshot("Imported Initial");

        self.background_tex = None;
        if let Some(raw_img) = &scene.background_image_png
            && let Ok(img) = image::load_from_memory(raw_img)
        {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            self.background_tex =
                Some(ctx.load_texture("scene_bg", color_img, egui::TextureOptions::LINEAR));
        }

        self.active_level = scene.levels.first().map_or(LevelId(0), |l| l.id);
        self.active_layer = scene
            .layers
            .iter()
            .find(|l| l.kind == LayerKind::Object)
            .or_else(|| scene.layers.first())
            .map_or(LayerId(3), |l| l.id);
        self.scene = scene;
        self.arena = arena;
        self.selection = SelectionState::default();
        self.camera_initialized = false;
    }

    pub(crate) fn export_current_scene_doc(&self) -> SceneDocument {
        let mut doc = self.scene.clone();
        doc.entities = self
            .arena
            .active()
            .map(|r| (r.id, r.layer_id, r.levels_mask, r.payload.clone()))
            .collect();
        doc
    }

    pub(crate) fn open_map_dialog(&mut self, ctx: &egui::Context) {
        let picked = rfd::FileDialog::new()
            .add_filter("CartoCraft & Universal VTT", &["cmap", "dd2vtt"])
            .pick_file();
        let Some(path) = picked else {
            return;
        };
        let ext = path
            .extension()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let title = path.file_stem().map_or_else(
            || "Imported Map".to_string(),
            |s| s.to_string_lossy().into_owned(),
        );

        let result = if ext == "cmap" {
            load_cmap_file(&path)
        } else {
            match std::fs::read_to_string(&path) {
                Ok(text) => import_uvtt_json(title, &text),
                Err(e) => Err(core_format::FormatError::Io(e)),
            }
        };

        match result {
            Ok(doc) => {
                self.status_message = format!(
                    "Loaded '{}' ({}x{}, {} entities)",
                    doc.name,
                    doc.dimensions.0,
                    doc.dimensions.1,
                    doc.entities.len()
                );
                self.load_scene_into_arena(ctx, doc);
            }
            Err(err) => {
                self.status_message = format!("Load failed: {err}");
            }
        }
    }

    pub(crate) fn save_cmap_dialog(&mut self) {
        let picked = rfd::FileDialog::new()
            .add_filter("CartoCraft Scene (.cmap)", &["cmap"])
            .set_file_name(format!("{}.cmap", self.scene.name))
            .save_file();
        let Some(path) = picked else {
            return;
        };
        let doc = self.export_current_scene_doc();
        match save_cmap_atomic(&path, &doc) {
            Ok(()) => {
                self.status_message = format!("Saved atomically to {}", path.display());
            }
            Err(err) => {
                self.status_message = format!("Save failed: {err}");
            }
        }
    }

    pub(crate) fn export_uvtt_dialog(&mut self) {
        let picked = rfd::FileDialog::new()
            .add_filter("Universal VTT (.dd2vtt)", &["dd2vtt"])
            .set_file_name(format!("{}.dd2vtt", self.scene.name))
            .save_file();
        let Some(path) = picked else {
            return;
        };
        let doc = self.export_current_scene_doc();
        let renderer = TiledExportRenderer::from_scene(&doc);
        let cfg = TiledExportConfig {
            level: self.active_level,
            ..TiledExportConfig::default()
        };
        let mut backend = SoftwareSurfaceBackend;
        match renderer.render_png_bytes(&cfg, &mut backend, |_| {}) {
            Ok(png_bytes) => match save_uvtt_atomic(&path, &doc, Some(&png_bytes), None) {
                Ok(()) => {
                    self.status_message = format!(
                        "Exported Universal VTT (embedded PNG) atomically to {}",
                        path.display()
                    );
                }
                Err(err) => {
                    self.status_message = format!("Export failed: {err}");
                }
            },
            Err(err) => {
                self.status_message = format!("Render failed: {err}");
            }
        }
    }

    pub(crate) fn index_pack_folder_dialog(&mut self) {
        let Some(folder) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        let mut pack_files = Vec::new();
        if let Ok(read_dir) = std::fs::read_dir(&folder) {
            for entry in read_dir.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let ext = p
                        .extension()
                        .map(|s| s.to_string_lossy().to_ascii_lowercase())
                        .unwrap_or_default();
                    if matches!(ext.as_str(), "cpack" | "pck") || is_gdpc_file(&p) {
                        pack_files.push(p);
                    }
                }
            }
        }
        if let Some(idx) = &mut self.native_index {
            match idx.index_paths(&pack_files, Some(Arc::clone(&self.index_progress))) {
                Ok(n) => {
                    self.status_message =
                        format!("Indexed {n} assets across {} packs", pack_files.len());
                    self.refresh_asset_search();
                }
                Err(err) => {
                    self.status_message = format!("Indexing error: {err}");
                }
            }
        }
    }
}
