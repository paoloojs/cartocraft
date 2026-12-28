//! Contextual Tool Options Bar for creative, brush, and typography tools.

use super::super::{ActiveTool, CartoCraftApp};
use crate::creative_tools::{place_path_atomic, sync_cave_marching_squares_walls};
use core_schema::{BiomePreset, ColorRgba};

impl CartoCraftApp {
    pub(super) fn draw_creative_tool_options_bar(&mut self, ui: &mut egui::Ui) {
        match self.tool {
            ActiveTool::Object => {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("ObjectTool:");
                    let name = self
                        .asset_results
                        .iter()
                        .find(|e| e.id == self.object_cfg.asset)
                        .map_or_else(
                            || format!("Asset #{}", self.object_cfg.asset.0),
                            |e| e.name.clone(),
                        );
                    ui.label(format!("Stamp: {name}"));
                    ui.add(egui::Slider::new(&mut self.object_cfg.scale, 0.25..=3.5).text("Scale"));
                    ui.add(
                        egui::Slider::new(&mut self.object_cfg.rotation_deg, 0.0..=345.0)
                            .step_by(15.0)
                            .text("Rot° (Q/E)"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.object_cfg.opacity, 0.1..=1.0).text("Alpha"),
                    );
                    for (lbl, col) in [
                        ("None", ColorRgba::WHITE),
                        ("Warm", ColorRgba::new(1.0, 0.86, 0.72, 1.0)),
                        ("Moss", ColorRgba::new(0.75, 0.98, 0.75, 1.0)),
                        ("Frost", ColorRgba::new(0.75, 0.90, 1.0, 1.0)),
                    ] {
                        if ui
                            .selectable_label(self.object_cfg.tint == col, lbl)
                            .clicked()
                        {
                            self.object_cfg.tint = col;
                        }
                    }
                });
            }
            ActiveTool::Scatter => {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("ScatterTool (Poisson-Disc):");
                    ui.label(format!("Palette: {} stamps", self.scatter_cfg.assets.len()));
                    ui.add(
                        egui::Slider::new(&mut self.scatter_cfg.brush_radius, 40.0..=360.0)
                            .text("Radius"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.scatter_cfg.min_spacing, 20.0..=140.0)
                            .text("Spacing"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.scatter_cfg.scale_min, 0.4..=1.8)
                            .text("Min Scale"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.scatter_cfg.scale_max, 0.5..=2.4)
                            .text("Max Scale"),
                    );
                    ui.checkbox(&mut self.scatter_cfg.random_rotation, "Rand Rot");
                });
            }
            ActiveTool::Path => {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("PathTool (Chaikin + Polar):");
                    ui.add(egui::Slider::new(&mut self.path_cfg.width, 6.0..=140.0).text("Width"));
                    ui.add(
                        egui::Slider::new(&mut self.path_cfg.smooth_iterations, 0..=4)
                            .text("Chaikin"),
                    );
                    ui.add(egui::Slider::new(&mut self.path_cfg.taper, 0.0..=0.45).text("Taper"));
                    ui.checkbox(&mut self.path_cfg.closed, "Closed");
                    ui.checkbox(&mut self.path_cfg.is_river, "River");
                    for (lbl, col) in [
                        ("Road", ColorRgba::new(0.50, 0.41, 0.30, 0.92)),
                        ("Cobble", ColorRgba::new(0.45, 0.46, 0.50, 0.95)),
                        ("River", ColorRgba::new(0.18, 0.46, 0.68, 0.88)),
                        ("Cliff", ColorRgba::new(0.32, 0.28, 0.26, 0.95)),
                    ] {
                        if ui
                            .selectable_label(self.path_cfg.color == col, lbl)
                            .clicked()
                        {
                            self.path_cfg.color = col;
                            self.path_cfg.is_river = lbl == "River";
                        }
                    }
                    if self.path_draft_pts.len() >= 2 && ui.button("Finish Path (Enter)").clicked()
                    {
                        let pts = std::mem::take(&mut self.path_draft_pts);
                        let layer = self.effective_floor_layer();
                        if let Some(id) = place_path_atomic(
                            &mut self.arena,
                            self.active_level,
                            layer,
                            pts,
                            &self.path_cfg,
                        ) {
                            self.selection.selected = vec![id];
                        }
                    }
                });
            }
            ActiveTool::TerrainBrush => {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("TerrainBrush (8-Slot GPU):");
                    if let Some(terrain) = &mut self.scene.terrain {
                        let mut biome = terrain.biome;
                        egui::ComboBox::from_id_salt("terrain_biome_box")
                            .selected_text(biome.label())
                            .width(130.0)
                            .show_ui(ui, |ui| {
                                for b in BiomePreset::ALL {
                                    ui.selectable_value(&mut biome, b, b.label());
                                }
                            });
                        if biome != terrain.biome {
                            terrain.set_biome(biome);
                        }
                        ui.separator();
                        for (idx, slot) in terrain.slots.iter().enumerate() {
                            ui.selectable_value(
                                &mut self.terrain_cfg.slot_index,
                                idx,
                                format!("{}:{}", idx + 1, slot.name),
                            );
                        }
                    }
                    ui.separator();
                    ui.add(
                        egui::Slider::new(&mut self.terrain_cfg.radius, 24.0..=320.0)
                            .text("Radius"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.terrain_cfg.strength, 0.05..=1.0)
                            .text("Strength"),
                    );
                    if ui.small_button("Undo Brush").clicked()
                        && self.raster_history.undo(
                            self.scene.terrain.as_mut(),
                            self.scene.water.as_mut(),
                            self.scene.cave.as_mut(),
                        )
                    {
                        self.status_message = "Undid raster brush stroke".to_string();
                    }
                    if ui.small_button("Redo Brush").clicked()
                        && self.raster_history.redo(
                            self.scene.terrain.as_mut(),
                            self.scene.water.as_mut(),
                            self.scene.cave.as_mut(),
                        )
                    {
                        self.status_message = "Redid raster brush stroke".to_string();
                    }
                });
            }
            ActiveTool::CaveBrush => {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("CaveBrush (Marching Squares):");
                    ui.selectable_value(&mut self.cave_cfg.carve, true, "Carve (+)");
                    ui.selectable_value(&mut self.cave_cfg.carve, false, "Fill (-)");
                    ui.checkbox(&mut self.cave_cfg.auto_walls, "Auto LoS Walls");
                    ui.add(
                        egui::Slider::new(&mut self.cave_cfg.radius, 24.0..=240.0).text("Radius"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.cave_cfg.strength, 0.1..=1.0).text("Strength"),
                    );
                    if ui.small_button("Undo Brush").clicked()
                        && self.raster_history.undo(
                            self.scene.terrain.as_mut(),
                            self.scene.water.as_mut(),
                            self.scene.cave.as_mut(),
                        )
                        && let Some(cave) = &self.scene.cave
                    {
                        let wl = self.effective_draw_layer();
                        sync_cave_marching_squares_walls(
                            &mut self.arena,
                            self.active_level,
                            wl,
                            cave,
                        );
                    }
                });
            }
            ActiveTool::WaterBrush => {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("WaterBrush (GPU Animated UV):");
                    ui.selectable_value(&mut self.water_cfg.add_water, true, "Paint Water (+)");
                    ui.selectable_value(&mut self.water_cfg.add_water, false, "Dry (-)");
                    ui.add(
                        egui::Slider::new(&mut self.water_cfg.radius, 24.0..=260.0).text("Radius"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.water_cfg.strength, 0.1..=1.0).text("Strength"),
                    );
                    if let Some(water) = &mut self.scene.water {
                        ui.add(
                            egui::Slider::new(&mut water.wave_speed, 0.0..=3.0).text("Wave Speed"),
                        );
                    }
                    if ui.small_button("Undo Brush").clicked() {
                        self.raster_history.undo(
                            self.scene.terrain.as_mut(),
                            self.scene.water.as_mut(),
                            self.scene.cave.as_mut(),
                        );
                    }
                });
            }
            ActiveTool::Text => {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("TextTool (Curved / MSDF):");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.text_cfg.text).desired_width(140.0),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.text_cfg.font_size, 12.0..=96.0).text("Size"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.text_cfg.curvature, -1.0..=1.0).text("Curve"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.text_cfg.rotation_deg, -180.0..=180.0)
                            .text("Rot°"),
                    );
                });
            }
            _ => {}
        }
    }
}
