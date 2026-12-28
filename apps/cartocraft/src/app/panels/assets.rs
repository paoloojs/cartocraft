//! GPU Thumbnail Asset Browser panel (FTS5 search, category filters, LRU stats).

use super::super::ActiveTool;
use super::StudioTabViewer;
use core_assets::AssetCategory;
use core_schema::AssetId;
use egui::Vec2 as EguiVec2;

impl StudioTabViewer<'_> {
    pub(super) fn draw_asset_browser(&mut self, ui: &mut egui::Ui) {
        ui.heading("GPU Thumbnail Browser (FTS5 + LRU)");
        ui.horizontal(|ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.app.asset_search_query)
                    .hint_text("Search stamps, trees, rocks..."),
            );
            if resp.changed() {
                self.app.refresh_asset_search();
            }
        });

        ui.horizontal_wrapped(|ui| {
            let mut cat_changed = false;
            for (label, cat) in [
                ("All", None),
                ("Objects", Some(AssetCategory::Object)),
                ("Symbols", Some(AssetCategory::Symbol)),
                ("Textures", Some(AssetCategory::Texture)),
            ] {
                if ui
                    .selectable_label(self.app.asset_category_filter == cat, label)
                    .clicked()
                {
                    self.app.asset_category_filter = cat;
                    cat_changed = true;
                }
            }
            if cat_changed {
                self.app.refresh_asset_search();
            }
        });

        ui.horizontal(|ui| {
            #[cfg(not(target_arch = "wasm32"))]
            if ui.small_button("Index Pack Folder...").clicked() {
                self.app.index_pack_folder_dialog();
            }
            ui.label(format!(
                "GPU Cache: {} tex ({:.2}/{:.0} MB)",
                self.app.tex_budget.resident_count(),
                self.app.tex_budget.used_bytes() as f32 / (1024.0 * 1024.0),
                self.app.tex_budget.max_bytes() as f32 / (1024.0 * 1024.0),
            ));
        });
        ui.separator();

        if self.app.asset_results.is_empty() {
            ui.label("No matching assets found.");
            return;
        }

        let items = self.app.asset_results.clone();
        let mut pick_object: Option<(AssetId, String)> = None;
        let mut toggle_scatter: Option<AssetId> = None;

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for item in &items {
                    let is_active = self.app.object_cfg.asset == item.id;
                    let in_scatter = self.app.scatter_cfg.assets.contains(&item.id);
                    let tex_id = self.app.ensure_asset_texture(item.id, Some(64));

                    ui.group(|ui| {
                        ui.set_width(96.0);
                        ui.vertical_centered(|ui| {
                            if let Some(tid) = tex_id {
                                let img = egui::Image::new((tid, EguiVec2::splat(56.0)));
                                if ui
                                    .add(egui::Button::image(img).selected(is_active))
                                    .on_hover_text("Click to select for ObjectTool")
                                    .clicked()
                                {
                                    pick_object = Some((item.id, item.name.clone()));
                                }
                            } else if ui
                                .add_sized(
                                    EguiVec2::splat(56.0),
                                    egui::Button::new("...").selected(is_active),
                                )
                                .clicked()
                            {
                                pick_object = Some((item.id, item.name.clone()));
                            }
                            ui.small(&item.name);
                            let sc_label = if in_scatter {
                                "Scatter ✓"
                            } else {
                                "+ Scatter"
                            };
                            if ui.small_button(sc_label).clicked() {
                                toggle_scatter = Some(item.id);
                            }
                        });
                    });
                }
            });
        });

        if let Some((id, name)) = pick_object {
            self.app.object_cfg.asset = id;
            self.app.tool = ActiveTool::Object;
            self.app.status_message =
                format!("ObjectTool selected '{name}' — click canvas to place");
        }
        if let Some(id) = toggle_scatter {
            if let Some(pos) = self.app.scatter_cfg.assets.iter().position(|&x| x == id) {
                if self.app.scatter_cfg.assets.len() > 1 {
                    self.app.scatter_cfg.assets.remove(pos);
                }
            } else {
                self.app.scatter_cfg.assets.push(id);
            }
        }
    }
}
