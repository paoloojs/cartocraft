//! Selection Inspector panel (multi-select actions, layer/level assignment, core entity payloads).

use super::StudioTabViewer;
use super::inspector_entities::draw_creative_payload_inspector;
use core_geom::{DoorState, SenseBlock, WallDirection};
use core_schema::{EntityPayload, PortalKind};

impl StudioTabViewer<'_> {
    pub(super) fn draw_inspector(&mut self, ui: &mut egui::Ui) {
        ui.heading("Selection Inspector");
        if self.app.selection.selected.is_empty() {
            ui.label("Click or box-drag entities in the canvas to inspect and edit properties.");
            return;
        }

        // Multi-selection quick actions
        ui.horizontal_wrapped(|ui| {
            if ui.button("Duplicate").clicked() {
                self.app.duplicate_selection();
            }
            if ui.button("Flip H").clicked() {
                self.app.flip_current_selection(true);
            }
            if ui.button("Flip V").clicked() {
                self.app.flip_current_selection(false);
            }
            if self.app.selection.selected.len() >= 2 && ui.button("Group").clicked() {
                self.app.group_current_selection();
            }
            if ui.button("Ungroup").clicked() {
                self.app.ungroup_current_selection();
            }
            if ui.button("Delete").clicked() {
                self.app.delete_current_selection();
            }
        });
        ui.separator();

        if self.app.selection.selected.len() > 1 {
            ui.label(format!(
                "{} items selected (drag TransformBox handles to move, scale, or rotate).",
                self.app.selection.selected.len()
            ));
            return;
        }

        let sel_id = self.app.selection.selected[0];
        let Some(rec) = self.app.arena.get(sel_id).cloned() else {
            return;
        };

        ui.label(format!("{} #{:?}", rec.payload.kind_label(), rec.id.0));

        // Layer assignment selector
        let mut new_layer = rec.layer_id;
        let current_layer_name = self
            .app
            .scene
            .layer_by_id(new_layer)
            .map_or_else(|| format!("Layer {}", new_layer.0), |l| l.name.clone());
        egui::ComboBox::from_label("Layer")
            .selected_text(current_layer_name)
            .show_ui(ui, |ui| {
                for l in &self.app.scene.layers {
                    ui.selectable_value(&mut new_layer, l.id, &l.name);
                }
            });

        // Vertical level membership checkboxes
        let mut new_mask = rec.levels_mask;
        ui.label("Visible on Levels:");
        ui.horizontal_wrapped(|ui| {
            for lvl in &self.app.scene.levels {
                let mut present = (new_mask & lvl.id.bit()) != 0;
                if ui.checkbox(&mut present, &lvl.name).changed() {
                    if present {
                        new_mask |= lvl.id.bit();
                    } else if (new_mask & !lvl.id.bit()) != 0 {
                        new_mask &= !lvl.id.bit();
                    }
                }
            }
        });

        let mut next_payload = rec.payload.clone();
        let mut changed = new_layer != rec.layer_id || new_mask != rec.levels_mask;

        ui.separator();
        match &mut next_payload {
            EntityPayload::Group(g) => {
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    if ui.text_edit_singleline(&mut g.name).changed() {
                        changed = true;
                    }
                });
                ui.label(format!("Members: {}", g.members.len()));
                if ui.button("Enter Group (Edit Members)").clicked() {
                    self.app.selection.enter_group(sel_id);
                    return;
                }
            }
            EntityPayload::Wall(w) => {
                egui::ComboBox::from_label("Sight")
                    .selected_text(format!("{:?}", w.sight))
                    .show_ui(ui, |ui| {
                        for s in [SenseBlock::None, SenseBlock::Opaque, SenseBlock::Terrain] {
                            if ui
                                .selectable_value(&mut w.sight, s, format!("{s:?}"))
                                .changed()
                            {
                                changed = true;
                            }
                        }
                    });
                egui::ComboBox::from_label("Direction")
                    .selected_text(format!("{:?}", w.direction))
                    .show_ui(ui, |ui| {
                        for d in [
                            WallDirection::Both,
                            WallDirection::LeftOnly,
                            WallDirection::RightOnly,
                        ] {
                            if ui
                                .selectable_value(&mut w.direction, d, format!("{d:?}"))
                                .changed()
                            {
                                changed = true;
                            }
                        }
                    });
                if ui.checkbox(&mut w.blocks_move, "Blocks Movement").changed() {
                    changed = true;
                }
            }
            EntityPayload::Portal(p) => {
                egui::ComboBox::from_label("Kind")
                    .selected_text(format!("{:?}", p.kind))
                    .show_ui(ui, |ui| {
                        for k in [PortalKind::Door, PortalKind::Window] {
                            if ui
                                .selectable_value(&mut p.kind, k, format!("{k:?}"))
                                .changed()
                            {
                                changed = true;
                            }
                        }
                    });
                egui::ComboBox::from_label("Door State")
                    .selected_text(format!("{:?}", p.state))
                    .show_ui(ui, |ui| {
                        for s in [
                            DoorState::Closed,
                            DoorState::Open,
                            DoorState::Locked,
                            DoorState::SecretClosed,
                        ] {
                            if ui
                                .selectable_value(&mut p.state, s, format!("{s:?}"))
                                .changed()
                            {
                                changed = true;
                            }
                        }
                    });
                ui.label(if p.freestanding {
                    "Placement: Freestanding"
                } else {
                    "Placement: Wall-Snapped"
                });
                if ui.button("Toggle Open / Closed").clicked() {
                    p.state = match p.state {
                        DoorState::Open => DoorState::Closed,
                        _ => DoorState::Open,
                    };
                    changed = true;
                }
            }
            EntityPayload::Light(l) => {
                if ui
                    .add(egui::Slider::new(&mut l.bright_radius, 10.0..=800.0).text("Bright px"))
                    .changed()
                {
                    l.dim_radius = l.dim_radius.max(l.bright_radius);
                    changed = true;
                }
                if ui
                    .add(egui::Slider::new(&mut l.dim_radius, 10.0..=1200.0).text("Dim px"))
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .add(egui::Slider::new(&mut l.intensity, 0.05..=2.0).text("Intensity"))
                    .changed()
                {
                    changed = true;
                }
                if ui.checkbox(&mut l.casts_shadows, "Casts Shadows").changed() {
                    changed = true;
                }
            }
            EntityPayload::Token(t) => {
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    if ui.text_edit_singleline(&mut t.name).changed() {
                        changed = true;
                    }
                });
                if ui
                    .add(egui::Slider::new(&mut t.radius, 10.0..=128.0).text("Radius px"))
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .add(egui::Slider::new(&mut t.vision_range, 0.0..=1600.0).text("Vision px"))
                    .changed()
                {
                    changed = true;
                }
            }
            other => {
                if draw_creative_payload_inspector(ui, other) {
                    changed = true;
                }
            }
        }

        if changed {
            let _ = self
                .app
                .arena
                .update(sel_id, new_layer, new_mask, next_payload, true);
        }
    }
}
