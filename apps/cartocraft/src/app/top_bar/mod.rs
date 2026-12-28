//! Top menu bar, wrapping tool strip, contextual options bar, and group breadcrumb.

mod tool_options;
mod tool_options_creative;

use super::{ActiveTool, CartoCraftApp};
use crate::demo_scene::build_starter_scene;
use crate::selection::SelectionState;
use core_render::plan_tiled_export;
use core_schema::{EntityPayload, LayerId, LevelId};
use egui::Color32;

impl CartoCraftApp {
    pub(crate) fn draw_top_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Panel::top("top_bar").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("New Starter Keep").clicked() {
                        let (scene, arena) = build_starter_scene();
                        self.scene = scene;
                        self.arena = arena;
                        self.active_level = LevelId(0);
                        self.active_layer = LayerId(3);
                        self.selection = SelectionState::default();
                        self.background_tex = None;
                        self.camera_initialized = false;
                        self.status_message = "Reset to Starter Keep".to_string();
                        ui.close();
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        if ui.button("Open .cmap / .dd2vtt...").clicked() {
                            self.open_map_dialog(ctx);
                            ui.close();
                        }
                        if ui.button("Save .cmap (Atomic)...").clicked() {
                            self.save_cmap_dialog();
                            ui.close();
                        }
                        if ui.button("Export Universal VTT (.dd2vtt)...").clicked() {
                            self.export_uvtt_dialog();
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Index Asset Pack Folder...").clicked() {
                            self.index_pack_folder_dialog();
                            ui.close();
                        }
                    }
                });

                ui.menu_button("Edit", |ui| {
                    if ui
                        .add_enabled(self.arena.can_undo(), egui::Button::new("Undo (Ctrl+Z)"))
                        .clicked()
                    {
                        self.arena.undo();
                        ui.close();
                    }
                    if ui
                        .add_enabled(self.arena.can_redo(), egui::Button::new("Redo (Ctrl+Y)"))
                        .clicked()
                    {
                        self.arena.redo();
                        ui.close();
                    }
                    ui.separator();
                    let has_sel = !self.selection.selected.is_empty();
                    if ui
                        .add_enabled(has_sel, egui::Button::new("Copy JSON (Ctrl+C)"))
                        .clicked()
                    {
                        self.copy_selection(ctx);
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            self.selection.clipboard_json.is_some(),
                            egui::Button::new("Paste (Ctrl+V)"),
                        )
                        .clicked()
                    {
                        self.paste_clipboard();
                        ui.close();
                    }
                    if ui
                        .add_enabled(has_sel, egui::Button::new("Duplicate (Ctrl+D)"))
                        .clicked()
                    {
                        self.duplicate_selection();
                        ui.close();
                    }
                    if ui
                        .add_enabled(has_sel, egui::Button::new("Delete (Del)"))
                        .clicked()
                    {
                        self.delete_current_selection();
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .add_enabled(
                            self.selection.selected.len() >= 2,
                            egui::Button::new("Group (Ctrl+G)"),
                        )
                        .clicked()
                    {
                        self.group_current_selection();
                        ui.close();
                    }
                    if ui
                        .add_enabled(has_sel, egui::Button::new("Ungroup (Ctrl+Shift+G)"))
                        .clicked()
                    {
                        self.ungroup_current_selection();
                        ui.close();
                    }
                    if ui
                        .add_enabled(has_sel, egui::Button::new("Flip Horizontal"))
                        .clicked()
                    {
                        self.flip_current_selection(true);
                        ui.close();
                    }
                    if ui
                        .add_enabled(has_sel, egui::Button::new("Flip Vertical"))
                        .clicked()
                    {
                        self.flip_current_selection(false);
                        ui.close();
                    }
                });

                ui.separator();
                ui.checkbox(&mut self.show_grid, "Grid");
                ui.checkbox(&mut self.show_lighting, "Lights");
                ui.checkbox(&mut self.show_vision, "LoS");
                ui.checkbox(&mut self.show_ghost_level, "Ghost Level");

                ui.separator();
                ui.label("Level:");
                let levels_snapshot: Vec<(LevelId, String)> = self
                    .scene
                    .levels
                    .iter()
                    .map(|l| (l.id, l.name.clone()))
                    .collect();
                for (lid, lname) in levels_snapshot {
                    if ui
                        .selectable_label(self.active_level == lid, lname)
                        .clicked()
                    {
                        self.active_level = lid;
                        self.selection.clear();
                        self.selection.group_stack.clear();
                    }
                }
                if ui
                    .small_button("+")
                    .on_hover_text("Add vertical level")
                    .clicked()
                {
                    let next_num = self.scene.levels.len() + 1;
                    if let Some(lid) = self.scene.add_level(format!("Level {next_num}")) {
                        self.active_level = lid;
                        self.selection.clear();
                    }
                }

                ui.separator();
                if ui.button("Plan 16K Export").clicked() {
                    let tiles = plan_tiled_export(16_384, 16_384, 2048, 64);
                    self.status_message = format!(
                        "16K Tiled Export Planner: {} tiles (2048px + 64px halo)",
                        tiles.len()
                    );
                }
            });

            // Dedicated wrapping Tool Strip (never clips horizontally at any window width)
            ui.horizontal_wrapped(|ui| {
                let prev_tool = self.tool;
                ui.selectable_value(&mut self.tool, ActiveTool::Select, "Select (V)");
                ui.separator();
                ui.selectable_value(&mut self.tool, ActiveTool::FloorShape, "Floor (F)");
                ui.selectable_value(&mut self.tool, ActiveTool::DrawWall, "Wall (W)");
                ui.selectable_value(&mut self.tool, ActiveTool::Portal, "Portal (P)");
                ui.selectable_value(&mut self.tool, ActiveTool::Roof, "Roof (R)");
                ui.separator();
                ui.selectable_value(&mut self.tool, ActiveTool::Object, "Object (O)");
                ui.selectable_value(&mut self.tool, ActiveTool::Scatter, "Scatter (S)");
                ui.selectable_value(&mut self.tool, ActiveTool::Path, "Path (A)");
                ui.selectable_value(&mut self.tool, ActiveTool::TerrainBrush, "Terrain (T)");
                ui.selectable_value(&mut self.tool, ActiveTool::CaveBrush, "Cave (C)");
                ui.selectable_value(&mut self.tool, ActiveTool::WaterBrush, "Water (B)");
                ui.selectable_value(&mut self.tool, ActiveTool::Text, "Text (X)");
                ui.separator();
                ui.selectable_value(&mut self.tool, ActiveTool::PlaceLight, "Light (L)");
                ui.selectable_value(&mut self.tool, ActiveTool::MeasureRuler, "Ruler (M)");
                if self.tool != prev_tool {
                    self.clear_tool_drafts();
                }
            });

            // Contextual Tool Options Bar
            self.draw_tool_options_bar(ui);

            // Breadcrumb bar when inside a Group (Enter Group mode)
            if !self.selection.group_stack.is_empty() {
                ui.horizontal(|ui| {
                    ui.colored_label(Color32::from_rgb(100, 220, 255), "Group Focus:");
                    if ui.small_button("Root").clicked() {
                        self.selection.group_stack.clear();
                        self.selection.clear();
                    }
                    let stack_copy = self.selection.group_stack.clone();
                    for (idx, gid) in stack_copy.iter().enumerate() {
                        ui.label(">");
                        let label = self
                            .arena
                            .get(*gid)
                            .and_then(|r| match &r.payload {
                                EntityPayload::Group(g) => Some(g.name.clone()),
                                _ => None,
                            })
                            .unwrap_or_else(|| format!("Group #{}", gid.0));
                        if ui.small_button(label).clicked() {
                            self.selection.group_stack.truncate(idx + 1);
                            self.selection.clear();
                        }
                    }
                    if ui.small_button("Exit Group (Esc)").clicked() {
                        self.selection.exit_group();
                    }
                });
            }
        });
    }
}
