//! Async texture streaming and TraceImage reference blueprint helpers.

use super::CartoCraftApp;
use crate::creative_tools::synthesize_demo_blueprint_rgba;
use core_assets::TextureDecodeRequest;
use core_schema::{AssetId, TraceImageDoc};
use glam::Vec2;

impl CartoCraftApp {
    pub(crate) fn pump_async_texture_uploads(&mut self, ctx: &egui::Context) {
        self.frame_index = self.frame_index.saturating_add(1);
        for img in self.tex_worker.drain_ready(8) {
            let color_img = egui::ColorImage::from_rgba_unmultiplied(
                [img.width as usize, img.height as usize],
                &img.rgba,
            );
            let handle = ctx.load_texture(
                format!("asset_tex_{}", img.id.0),
                color_img,
                egui::TextureOptions::LINEAR,
            );
            let evicted = self
                .tex_budget
                .insert(img.id, img.byte_size(), self.frame_index);
            self.gpu_textures.insert(img.id, handle);
            for old_id in evicted {
                self.gpu_textures.remove(&old_id);
            }
        }
    }

    pub(crate) fn ensure_asset_texture(
        &mut self,
        id: AssetId,
        thumbnail_max_dim: Option<u32>,
    ) -> Option<egui::TextureId> {
        if let Some(handle) = self.gpu_textures.get(&id) {
            self.tex_budget.touch(id, self.frame_index);
            return Some(handle.id());
        }
        let (source_path, byte_offset, byte_size) =
            if let Some(entry) = self.asset_results.iter().find(|e| e.id == id) {
                #[cfg(not(target_arch = "wasm32"))]
                let sp = self
                    .native_index
                    .as_ref()
                    .and_then(|idx| idx.pack_source_path(entry.pack_id));
                #[cfg(target_arch = "wasm32")]
                let sp: Option<String> = None;
                (sp, entry.byte_offset, entry.byte_size)
            } else {
                (None, 0, 0)
            };
        self.tex_worker.request(TextureDecodeRequest {
            id,
            source_path,
            byte_offset,
            byte_size,
            thumbnail_max_dim,
        });
        None
    }

    pub(crate) fn load_demo_trace_blueprint(&mut self, ctx: &egui::Context) {
        let (w, h) = (800usize, 600usize);
        let rgba = synthesize_demo_blueprint_rgba(w, h);
        let color_img = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
        self.trace_tex = Some(ctx.load_texture(
            "trace_blueprint_tex",
            color_img,
            egui::TextureOptions::LINEAR,
        ));
        self.scene.trace_image = Some(TraceImageDoc {
            visible: true,
            locked: false,
            opacity: 0.42,
            offset: Vec2::new(120.0, 120.0),
            scale: 1.5,
            label: "Demo Architectural Blueprint".to_string(),
            image_png: None,
        });
        self.status_message = "Loaded procedural TraceImage blueprint (non-exportable)".to_string();
    }
}
