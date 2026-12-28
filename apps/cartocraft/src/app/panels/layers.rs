//! Vertical Levels, Composable Layers, Grid Config, and TraceImage Reference panel.

use super::StudioTabViewer;
use core_math::{DistanceMetric, GridKind};
use core_schema::{BlendMode, LayerId, LayerKind, LevelId};

impl StudioTabViewer<'_> {
    pub(super) fn draw_layers_and_levels(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            // --- MULTI-LEVEL MANAGER ---
            ui.heading("Vertical Levels");
            let mut level_to_remove: Option<LevelId> = None;
            let level_count = self.app.scene.levels.len();
            for level in &mut self.app.scene.levels {
                ui.horizontal(|ui| {
                    let active = self.app.active_level == level.id;
                    if ui
                        .selectable_label(active, format!("L{}", level.id.0))
                        .clicked()
                    {
                        self.app.active_level = level.id;
                        self.app.selection.clear();
                        self.app.selection.group_stack.clear();
                    }
                    ui.add(egui::TextEdit::singleline(&mut level.name).desired_width(115.0));
                    if level_count > 1 && ui.small_button("X").clicked() {
                        level_to_remove = Some(level.id);
                    }
                });
            }
            if let Some(rem) = level_to_remove {
                self.app.scene.remove_level(rem);
                if self.app.active_level == rem {
                    self.app.active_level =
                        self.app.scene.levels.first().map_or(LevelId(0), |l| l.id);
                }
            }
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.app.new_level_name).desired_width(115.0),
                );
                if ui.button("+ Level").clicked() {
                    let name = if self.app.new_level_name.trim().is_empty() {
                        format!("Level {}", self.app.scene.levels.len() + 1)
                    } else {
                        self.app.new_level_name.trim().to_string()
                    };
                    if let Some(lid) = self.app.scene.add_level(name) {
                        self.app.active_level = lid;
                    }
                }
            });
            ui.checkbox(&mut self.app.show_ghost_level, "Show Ghost Adjacent Level");

            ui.separator();

            // --- COMPOSABLE LAYER MANAGER ---
            ui.heading("Composable Layers (Top -> Bottom)");
            let mut move_req: Option<(LayerId, isize)> = None;
            let mut remove_req: Option<LayerId> = None;
            let layer_count = self.app.scene.layers.len();

            // Display top-most layer first (standard editor Z-stack convention)
            for idx in (0..layer_count).rev() {
                let lid = self.app.scene.layers[idx].id;
                let is_active = self.app.active_layer == lid;
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        let layer = &mut self.app.scene.layers[idx];
                        ui.checkbox(&mut layer.visible, "")
                            .on_hover_text("Toggle visibility");
                        let lock_txt = if layer.locked { "L" } else { "U" };
                        if ui
                            .selectable_label(layer.locked, lock_txt)
                            .on_hover_text("Toggle Lock (L=Locked, U=Unlocked)")
                            .clicked()
                        {
                            layer.locked = !layer.locked;
                        }
                        if ui
                            .selectable_label(is_active, format!("[{:?}]", layer.kind))
                            .on_hover_text("Set active drawing layer")
                            .clicked()
                        {
                            self.app.active_layer = lid;
                        }
                        if ui.small_button("^").on_hover_text("Move Up").clicked() {
                            move_req = Some((lid, 1));
                        }
                        if ui.small_button("v").on_hover_text("Move Down").clicked() {
                            move_req = Some((lid, -1));
                        }
                        if layer_count > 1 && ui.small_button("X").clicked() {
                            remove_req = Some(lid);
                        }
                    });

                    let layer = &mut self.app.scene.layers[idx];
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut layer.name).desired_width(110.0));
                        ui.add(
                            egui::Slider::new(&mut layer.opacity, 0.0..=1.0)
                                .show_value(false)
                                .text("α"),
                        );
                    });
                    let mut blend = layer.blend_mode();
                    egui::ComboBox::from_id_salt(("blend", lid.0))
                        .selected_text(format!("{blend:?}"))
                        .width(120.0)
                        .show_ui(ui, |ui| {
                            for mode in BlendMode::ALL {
                                ui.selectable_value(&mut blend, mode, format!("{mode:?}"));
                            }
                        });
                    if blend != layer.blend_mode() {
                        layer.set_blend_mode(blend);
                    }
                });
            }

            if let Some((lid, delta)) = move_req {
                self.app.scene.move_layer(lid, delta);
            }
            if let Some(lid) = remove_req {
                self.app.scene.remove_layer(lid);
            }

            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.app.new_layer_name).desired_width(95.0),
                );
                egui::ComboBox::from_id_salt("new_layer_kind")
                    .selected_text(format!("{:?}", self.app.new_layer_kind))
                    .width(70.0)
                    .show_ui(ui, |ui| {
                        for k in [
                            LayerKind::Object,
                            LayerKind::Brush,
                            LayerKind::Land,
                            LayerKind::Filter,
                            LayerKind::Grid,
                        ] {
                            ui.selectable_value(&mut self.app.new_layer_kind, k, format!("{k:?}"));
                        }
                    });
                if ui.button("+").on_hover_text("Add Layer").clicked() {
                    let name = if self.app.new_layer_name.trim().is_empty() {
                        format!("{:?} Layer", self.app.new_layer_kind)
                    } else {
                        self.app.new_layer_name.trim().to_string()
                    };
                    let lid = self.app.scene.add_layer(name, self.app.new_layer_kind);
                    self.app.active_layer = lid;
                }
            });

            ui.separator();

            // --- GRID CONFIG ---
            ui.heading("Grid Configuration");
            egui::ComboBox::from_label("Grid Kind")
                .selected_text(format!("{:?}", self.app.scene.grid.kind))
                .show_ui(ui, |ui| {
                    for kind in [
                        GridKind::Square,
                        GridKind::HexHorizontal,
                        GridKind::HexVertical,
                        GridKind::Isometric,
                        GridKind::Dimetric,
                    ] {
                        ui.selectable_value(
                            &mut self.app.scene.grid.kind,
                            kind,
                            format!("{kind:?}"),
                        );
                    }
                });
            egui::ComboBox::from_label("Distance Metric")
                .selected_text(format!("{:?}", self.app.scene.grid.metric))
                .show_ui(ui, |ui| {
                    for m in [
                        DistanceMetric::Chebyshev,
                        DistanceMetric::Alternating510,
                        DistanceMetric::Euclidean,
                        DistanceMetric::Manhattan,
                    ] {
                        ui.selectable_value(&mut self.app.scene.grid.metric, m, format!("{m:?}"));
                    }
                });
            ui.add(
                egui::Slider::new(&mut self.app.scene.grid.cell_size, 24.0..=256.0).text("Cell px"),
            );

            ui.separator();

            // --- TRACE IMAGE REFERENCE (Non-exportable) ---
            ui.heading("TraceImage (Reference)");
            let ctx = ui.ctx().clone();
            ui.horizontal_wrapped(|ui| {
                #[cfg(not(target_arch = "wasm32"))]
                if ui.button("Load Image...").clicked() {
                    self.app.load_trace_image_dialog(&ctx);
                }
                if ui.button("Demo Blueprint").clicked() {
                    self.app.load_demo_trace_blueprint(&ctx);
                }
                if self.app.scene.trace_image.is_some() && ui.small_button("Clear").clicked() {
                    self.app.scene.trace_image = None;
                    self.app.trace_tex = None;
                }
            });
            if let Some(trace) = &mut self.app.scene.trace_image {
                ui.label(&trace.label);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut trace.visible, "Visible");
                    ui.checkbox(&mut trace.locked, "Locked");
                });
                ui.add(egui::Slider::new(&mut trace.opacity, 0.05..=1.0).text("Opacity"));
                if !trace.locked {
                    ui.add(egui::Slider::new(&mut trace.scale, 0.2..=4.0).text("Scale"));
                    ui.horizontal(|ui| {
                        ui.label("Offset:");
                        ui.add(
                            egui::DragValue::new(&mut trace.offset.x)
                                .speed(4.0)
                                .prefix("X:"),
                        );
                        ui.add(
                            egui::DragValue::new(&mut trace.offset.y)
                                .speed(4.0)
                                .prefix("Y:"),
                        );
                    });
                }
            }
        });
    }
}
