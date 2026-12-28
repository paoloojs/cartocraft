//! Keyboard shortcut routing, Escape cancellation chain, and tool hotkeys.

use super::{ActiveTool, CartoCraftApp};
use crate::arch_tools::FloorShapeKind;
use crate::creative_tools::place_path_atomic;
use crate::selection::ActiveDrag;
use core_geom::Polygon2D;

impl CartoCraftApp {
    pub(crate) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();

        if !typing {
            if ctx.input_mut(|i| {
                i.consume_shortcut(&egui::KeyboardShortcut::new(
                    egui::Modifiers::COMMAND,
                    egui::Key::Z,
                ))
            }) && self.arena.undo()
            {
                self.selection.drag = None;
                self.selection.prune_stale(&self.arena, self.active_level);
                self.status_message = format!("Undo -> Gen {}", self.arena.current_generation());
            }
            if ctx.input_mut(|i| {
                i.consume_shortcut(&egui::KeyboardShortcut::new(
                    egui::Modifiers::COMMAND,
                    egui::Key::Y,
                ))
            }) && self.arena.redo()
            {
                self.selection.drag = None;
                self.selection.prune_stale(&self.arena, self.active_level);
                self.status_message = format!("Redo -> Gen {}", self.arena.current_generation());
            }
            if ctx.input_mut(|i| {
                i.consume_shortcut(&egui::KeyboardShortcut::new(
                    egui::Modifiers::COMMAND,
                    egui::Key::C,
                ))
            }) {
                self.copy_selection(ctx);
            }
            if ctx.input_mut(|i| {
                i.consume_shortcut(&egui::KeyboardShortcut::new(
                    egui::Modifiers::COMMAND,
                    egui::Key::V,
                ))
            }) {
                self.paste_clipboard();
            }
            if ctx.input_mut(|i| {
                i.consume_shortcut(&egui::KeyboardShortcut::new(
                    egui::Modifiers::COMMAND,
                    egui::Key::D,
                ))
            }) {
                self.duplicate_selection();
            }
            if ctx.input_mut(|i| {
                i.consume_shortcut(&egui::KeyboardShortcut::new(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::G,
                ))
            }) {
                self.ungroup_current_selection();
            } else if ctx.input_mut(|i| {
                i.consume_shortcut(&egui::KeyboardShortcut::new(
                    egui::Modifiers::COMMAND,
                    egui::Key::G,
                ))
            }) {
                self.group_current_selection();
            }

            if ctx
                .input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
            {
                self.delete_current_selection();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                if self.selection.drag.is_some() {
                    let was_staged = !matches!(
                        self.selection.drag,
                        Some(ActiveDrag::BoxSelect { .. }) | None
                    );
                    self.selection.drag = None;
                    if was_staged {
                        self.arena.cancel_staged_transaction();
                        self.status_message = "Cancelled transform".to_string();
                    }
                } else if self.pending_wall_start.take().is_some() {
                    self.status_message = "Ended wall chain".to_string();
                } else if !self.floor_poly_pts.is_empty() || self.floor_drag.take().is_some() {
                    self.floor_poly_pts.clear();
                    self.status_message = "Cancelled floor shape".to_string();
                } else if !self.path_draft_pts.is_empty() {
                    self.path_draft_pts.clear();
                    self.status_message = "Cancelled path draft".to_string();
                } else if self.roof_drag.take().is_some() {
                    self.status_message = "Cancelled roof placement".to_string();
                } else if self.portal_free_drag.take().is_some() {
                    self.status_message = "Cancelled portal placement".to_string();
                } else if self.selection.exit_group() {
                    self.status_message = "Exited group editing".to_string();
                } else if !self.selection.selected.is_empty() {
                    self.selection.clear();
                }
            }

            if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                if self.tool == ActiveTool::FloorShape
                    && self.floor_cfg.shape == FloorShapeKind::Polygon
                    && self.floor_poly_pts.len() >= 3
                {
                    let pts = std::mem::take(&mut self.floor_poly_pts);
                    self.commit_floor_polygon(Polygon2D::from_exterior(pts));
                } else if self.tool == ActiveTool::Path && self.path_draft_pts.len() >= 2 {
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
                        self.status_message =
                            "Committed Chaikin + polar stroked path (Ctrl+Z to undo)".to_string();
                    }
                }
            }

            // Single-key tool hotkeys
            if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::V)) {
                self.clear_tool_drafts();
                self.tool = ActiveTool::Select;
            }
            if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::F)) {
                self.clear_tool_drafts();
                self.tool = ActiveTool::FloorShape;
            }
            if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::W)) {
                self.clear_tool_drafts();
                self.tool = ActiveTool::DrawWall;
            }
            if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::P)) {
                self.clear_tool_drafts();
                self.tool = ActiveTool::Portal;
            }
            if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::R)) {
                self.clear_tool_drafts();
                self.tool = ActiveTool::Roof;
            }
            if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::O)) {
                self.clear_tool_drafts();
                self.tool = ActiveTool::Object;
            }
            if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::S)) {
                self.clear_tool_drafts();
                self.tool = ActiveTool::Scatter;
            }
            if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::A)) {
                self.clear_tool_drafts();
                self.tool = ActiveTool::Path;
            }
            if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::T)) {
                self.clear_tool_drafts();
                self.tool = ActiveTool::TerrainBrush;
            }
            if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::C)) {
                self.clear_tool_drafts();
                self.tool = ActiveTool::CaveBrush;
            }
            if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::B)) {
                self.clear_tool_drafts();
                self.tool = ActiveTool::WaterBrush;
            }
            if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::X)) {
                self.clear_tool_drafts();
                self.tool = ActiveTool::Text;
            }
            if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::L)) {
                self.clear_tool_drafts();
                self.tool = ActiveTool::PlaceLight;
            }
            if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::M)) {
                self.clear_tool_drafts();
                self.tool = ActiveTool::MeasureRuler;
            }
            if self.tool == ActiveTool::Portal {
                if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::Q)) {
                    self.portal_cfg.freestanding_angle_deg =
                        (self.portal_cfg.freestanding_angle_deg - 15.0).rem_euclid(360.0);
                }
                if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::E)) {
                    self.portal_cfg.freestanding_angle_deg =
                        (self.portal_cfg.freestanding_angle_deg + 15.0).rem_euclid(360.0);
                }
            } else if self.tool == ActiveTool::Object {
                if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::Q)) {
                    self.object_cfg.rotation_deg =
                        (self.object_cfg.rotation_deg - 15.0).rem_euclid(360.0);
                }
                if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::E)) {
                    self.object_cfg.rotation_deg =
                        (self.object_cfg.rotation_deg + 15.0).rem_euclid(360.0);
                }
            }
        }
    }
}
