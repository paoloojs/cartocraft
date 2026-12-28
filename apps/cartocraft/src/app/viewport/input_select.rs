//! SelectTool pointer interactions (hit-testing, TransformBox, vertex editing, marquee).

use super::super::CartoCraftApp;
use crate::selection::{
    ActiveDrag, ScaleCorner, box_select_scoped, expand_leaves, hit_test_scoped, rotate_handle_pos,
    selection_bounds,
};
use core_geom::DoorState;
use core_history::VersionedRecord;
use core_math::Aabb2;
use core_schema::EntityPayload;
use glam::Vec2;

impl CartoCraftApp {
    pub(super) fn handle_select_tool(
        &mut self,
        response: &egui::Response,
        world_pt: Vec2,
        shift: bool,
        hit_tol: f32,
        handle_tol: f32,
        zoom: f32,
    ) {
        // Double-click: Enter Group OR Toggle Portal Open/Closed
        if response.double_clicked_by(egui::PointerButton::Primary)
            && let Some(hit_id) = hit_test_scoped(
                &self.arena,
                &self.scene,
                self.active_level,
                &self.selection.group_stack,
                world_pt,
                hit_tol,
            )
            && let Some(rec) = self.arena.get(hit_id).cloned()
        {
            match rec.payload {
                EntityPayload::Group(g) => {
                    self.selection.enter_group(hit_id);
                    self.status_message = format!("Entered group '{}' (Esc to exit)", g.name);
                    return;
                }
                EntityPayload::Portal(mut portal) => {
                    portal.state = match portal.state {
                        DoorState::Open => DoorState::Closed,
                        _ => DoorState::Open,
                    };
                    let label = if matches!(portal.state, DoorState::Open) {
                        "OPEN"
                    } else {
                        "CLOSED"
                    };
                    let _ = self.arena.update(
                        hit_id,
                        rec.layer_id,
                        rec.levels_mask,
                        EntityPayload::Portal(portal),
                        true,
                    );
                    self.status_message = format!("Toggled door {:?} -> {label}", hit_id);
                    return;
                }
                _ => {}
            }
        }

        // Drag start: Priority = 1) Single-entity Vertex Handle, 2) Rotate Handle, 3) Corner Scale Handle,
        // 4) Translate existing selection / clicked entity, 5) Marquee Box-Select on empty space
        if response.drag_started_by(egui::PointerButton::Primary) {
            // 1. Check editable vertex handle when exactly 1 non-group entity is selected
            if self.selection.selected.len() == 1 {
                let sel_id = self.selection.selected[0];
                if let Some(rec) = self.arena.get(sel_id).cloned() {
                    let verts = rec.payload.editable_vertices();
                    if let Some((v_idx, _)) = verts
                        .iter()
                        .enumerate()
                        .find(|(_, v)| v.distance(world_pt) <= handle_tol)
                    {
                        self.arena.begin_staged_transaction();
                        self.selection.drag = Some(ActiveDrag::Vertex {
                            entity_id: sel_id,
                            vertex_index: v_idx,
                            initial: rec,
                        });
                        return;
                    }
                }
            }

            // 2 & 3. Check TransformBox Rotate / Scale handles around active selection
            if let Some(bounds) = selection_bounds(&self.arena, &self.selection.selected) {
                let rot_pos = rotate_handle_pos(bounds, zoom);
                if world_pt.distance(rot_pos) <= handle_tol * 1.25 {
                    let pivot = bounds.center();
                    let start_angle = (world_pt - pivot).y.atan2((world_pt - pivot).x);
                    let initial = self.snapshot_selected_leaves();
                    if !initial.is_empty() {
                        self.arena.begin_staged_transaction();
                        self.selection.drag = Some(ActiveDrag::Rotate {
                            pivot,
                            start_angle,
                            initial,
                        });
                        return;
                    }
                }
                for corner in ScaleCorner::ALL {
                    if world_pt.distance(corner.position(bounds)) <= handle_tol {
                        let pivot = corner.opposite_pivot(bounds);
                        let start_span = corner.position(bounds) - pivot;
                        let initial = self.snapshot_selected_leaves();
                        if !initial.is_empty() {
                            self.arena.begin_staged_transaction();
                            self.selection.drag = Some(ActiveDrag::Scale {
                                pivot,
                                start_span,
                                initial,
                            });
                            return;
                        }
                    }
                }
            }

            // 4. Hit entity or inside selection bounds -> Translate
            let hit = hit_test_scoped(
                &self.arena,
                &self.scene,
                self.active_level,
                &self.selection.group_stack,
                world_pt,
                hit_tol,
            );
            let inside_sel = selection_bounds(&self.arena, &self.selection.selected)
                .is_some_and(|b| b.contains(world_pt));

            if let Some(hit_id) = hit {
                if !self.selection.selected.contains(&hit_id) {
                    self.selection.select_single(hit_id, shift);
                }
                let initial = self.snapshot_selected_leaves();
                if !initial.is_empty() {
                    self.arena.begin_staged_transaction();
                    self.selection.drag = Some(ActiveDrag::Translate {
                        start_world: world_pt,
                        initial,
                    });
                    return;
                }
            } else if inside_sel && !self.selection.selected.is_empty() {
                let initial = self.snapshot_selected_leaves();
                if !initial.is_empty() {
                    self.arena.begin_staged_transaction();
                    self.selection.drag = Some(ActiveDrag::Translate {
                        start_world: world_pt,
                        initial,
                    });
                    return;
                }
            } else {
                // 5. Empty canvas -> Marquee Box Select
                self.selection.drag = Some(ActiveDrag::BoxSelect {
                    start: world_pt,
                    current: world_pt,
                    additive: shift,
                });
                return;
            }
        }

        // Ongoing drag update (60 FPS live preview inside staged MVCC generation)
        if response.dragged_by(egui::PointerButton::Primary)
            && let Some(drag) = self.selection.drag.clone()
        {
            match drag {
                ActiveDrag::BoxSelect {
                    start, additive, ..
                } => {
                    self.selection.drag = Some(ActiveDrag::BoxSelect {
                        start,
                        current: world_pt,
                        additive,
                    });
                }
                ActiveDrag::Translate {
                    start_world,
                    initial,
                } => {
                    let delta = world_pt - start_world;
                    for rec in &initial {
                        let mut payload = rec.payload.clone();
                        payload.translate(delta);
                        let _ =
                            self.arena
                                .stage_update(rec.id, rec.layer_id, rec.levels_mask, payload);
                    }
                }
                ActiveDrag::Scale {
                    pivot,
                    start_span,
                    initial,
                } => {
                    let cur_span = world_pt - pivot;
                    let sx = if start_span.x.abs() > 1.0 {
                        cur_span.x / start_span.x
                    } else {
                        1.0
                    };
                    let sy = if start_span.y.abs() > 1.0 {
                        cur_span.y / start_span.y
                    } else {
                        1.0
                    };
                    let scale = if shift {
                        let u = (sx.abs() + sy.abs()) * 0.5;
                        Vec2::new(u.copysign(sx), u.copysign(sy))
                    } else {
                        Vec2::new(sx, sy)
                    };
                    for rec in &initial {
                        let mut payload = rec.payload.clone();
                        payload.scale_around(pivot, scale);
                        let _ =
                            self.arena
                                .stage_update(rec.id, rec.layer_id, rec.levels_mask, payload);
                    }
                }
                ActiveDrag::Rotate {
                    pivot,
                    start_angle,
                    initial,
                } => {
                    let cur_angle = (world_pt - pivot).y.atan2((world_pt - pivot).x);
                    let mut delta_angle = cur_angle - start_angle;
                    if shift {
                        let snap = std::f32::consts::PI / 12.0; // 15-degree snap
                        delta_angle = (delta_angle / snap).round() * snap;
                    }
                    for rec in &initial {
                        let mut payload = rec.payload.clone();
                        payload.rotate_around(pivot, delta_angle);
                        let _ =
                            self.arena
                                .stage_update(rec.id, rec.layer_id, rec.levels_mask, payload);
                    }
                }
                ActiveDrag::Vertex {
                    entity_id,
                    vertex_index,
                    initial,
                } => {
                    let mut payload = initial.payload.clone();
                    if payload.set_vertex(vertex_index, world_pt) {
                        let _ = self.arena.stage_update(
                            entity_id,
                            initial.layer_id,
                            initial.levels_mask,
                            payload,
                        );
                    }
                }
            }
        }

        // Drag end: finalize marquee OR keep committed single MVCC generation
        if response.drag_stopped_by(egui::PointerButton::Primary)
            && let Some(drag) = self.selection.drag.take()
        {
            match drag {
                ActiveDrag::BoxSelect {
                    start,
                    current,
                    additive,
                } => {
                    let marquee = Aabb2::from_corners(start, current);
                    let hits = box_select_scoped(
                        &self.arena,
                        &self.scene,
                        self.active_level,
                        &self.selection.group_stack,
                        marquee,
                    );
                    if additive {
                        for id in hits {
                            if !self.selection.selected.contains(&id) {
                                self.selection.selected.push(id);
                            }
                        }
                    } else {
                        self.selection.selected = hits;
                    }
                    self.status_message =
                        format!("Selected {} item(s)", self.selection.selected.len());
                }
                ActiveDrag::Translate { .. } => {
                    self.status_message = "Moved selection (Ctrl+Z to undo)".to_string();
                }
                ActiveDrag::Scale { .. } => {
                    self.status_message = "Scaled selection (Ctrl+Z to undo)".to_string();
                }
                ActiveDrag::Rotate { .. } => {
                    self.status_message = "Rotated selection (Ctrl+Z to undo)".to_string();
                }
                ActiveDrag::Vertex { .. } => {
                    self.status_message = "Edited vertex (Ctrl+Z to undo)".to_string();
                }
            }
            return;
        }

        // Single click selection
        if response.clicked_by(egui::PointerButton::Primary) {
            if let Some(hit_id) = hit_test_scoped(
                &self.arena,
                &self.scene,
                self.active_level,
                &self.selection.group_stack,
                world_pt,
                hit_tol,
            ) {
                self.selection.select_single(hit_id, shift);
                if let Some(rec) = self.arena.get(hit_id) {
                    self.status_message =
                        format!("Selected {} #{:?}", rec.payload.kind_label(), hit_id.0);
                }
            } else if !shift {
                self.selection.clear();
            }
        }
    }

    fn snapshot_selected_leaves(&self) -> Vec<VersionedRecord<EntityPayload>> {
        let leaves = expand_leaves(&self.arena, &self.selection.selected);
        leaves
            .into_iter()
            .filter_map(|id| self.arena.get(id).cloned())
            .collect()
    }
}
