//! Contextual Tool Options Bar dispatcher and architectural tool options.

use super::super::{ActiveTool, CartoCraftApp};
use crate::arch_tools::{FloorBoolMode, FloorShapeKind, WallToolMode};
use core_geom::{DoorState, Polygon2D, RoofStyle, SenseBlock, WallDirection};
use core_schema::{ColorRgba, PortalKind};

impl CartoCraftApp {
    pub(super) fn draw_tool_options_bar(&mut self, ui: &mut egui::Ui) {
        match self.tool {
            ActiveTool::FloorShape => {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("FloorShapeTool:");
                    ui.selectable_value(
                        &mut self.floor_cfg.shape,
                        FloorShapeKind::Rectangle,
                        "Rect",
                    );
                    ui.selectable_value(
                        &mut self.floor_cfg.shape,
                        FloorShapeKind::Polygon,
                        "Polygon",
                    );
                    ui.selectable_value(
                        &mut self.floor_cfg.shape,
                        FloorShapeKind::Circle,
                        "Circle",
                    );
                    ui.separator();
                    ui.selectable_value(
                        &mut self.floor_cfg.mode,
                        FloorBoolMode::Union,
                        "Union (+)",
                    );
                    ui.selectable_value(
                        &mut self.floor_cfg.mode,
                        FloorBoolMode::Subtract,
                        "Subtract (-)",
                    );
                    ui.separator();
                    ui.checkbox(&mut self.floor_cfg.auto_walls, "Auto Perimeter Walls");
                    ui.checkbox(&mut self.floor_cfg.snap_to_grid, "Grid Snap");
                    ui.separator();
                    ui.label("Fill:");
                    for (label, col) in [
                        ("Stone", ColorRgba::new(0.24, 0.23, 0.27, 1.0)),
                        ("Wood", ColorRgba::new(0.36, 0.25, 0.17, 1.0)),
                        ("Marble", ColorRgba::new(0.46, 0.48, 0.52, 1.0)),
                        ("Earth", ColorRgba::new(0.27, 0.22, 0.18, 1.0)),
                    ] {
                        if ui
                            .selectable_label(self.floor_cfg.color == col, label)
                            .clicked()
                        {
                            self.floor_cfg.color = col;
                        }
                    }
                    if self.floor_cfg.shape == FloorShapeKind::Polygon
                        && self.floor_poly_pts.len() >= 3
                        && ui.button("Close Polygon (Enter)").clicked()
                    {
                        let pts = std::mem::take(&mut self.floor_poly_pts);
                        self.commit_floor_polygon(Polygon2D::from_exterior(pts));
                    }
                });
            }
            ActiveTool::DrawWall => {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("WallTool:");
                    ui.selectable_value(
                        &mut self.wall_cfg.mode,
                        WallToolMode::DrawChain,
                        "Draw Chain",
                    );
                    ui.selectable_value(
                        &mut self.wall_cfg.mode,
                        WallToolMode::SplitSegment,
                        "Split Wall",
                    );
                    ui.separator();
                    ui.checkbox(&mut self.wall_cfg.auto_merge, "Auto-Merge");
                    ui.checkbox(&mut self.wall_cfg.auto_split, "Auto-Split");
                    ui.checkbox(&mut self.wall_cfg.snap_endpoints, "Snap Pts");
                    ui.checkbox(&mut self.wall_cfg.snap_grid, "Grid");
                    ui.separator();
                    egui::ComboBox::from_id_salt("wall_tool_sight")
                        .selected_text(format!("Sight: {:?}", self.wall_cfg.sight))
                        .width(105.0)
                        .show_ui(ui, |ui| {
                            for s in [SenseBlock::Opaque, SenseBlock::Terrain, SenseBlock::None] {
                                ui.selectable_value(&mut self.wall_cfg.sight, s, format!("{s:?}"));
                            }
                        });
                    egui::ComboBox::from_id_salt("wall_tool_dir")
                        .selected_text(format!("{:?}", self.wall_cfg.direction))
                        .width(85.0)
                        .show_ui(ui, |ui| {
                            for d in [
                                WallDirection::Both,
                                WallDirection::LeftOnly,
                                WallDirection::RightOnly,
                            ] {
                                ui.selectable_value(
                                    &mut self.wall_cfg.direction,
                                    d,
                                    format!("{d:?}"),
                                );
                            }
                        });
                    if self.pending_wall_start.is_some()
                        && ui.small_button("End Chain (Esc)").clicked()
                    {
                        self.pending_wall_start = None;
                    }
                });
            }
            ActiveTool::Portal => {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("PortalTool:");
                    ui.selectable_value(&mut self.portal_cfg.kind, PortalKind::Door, "Door");
                    ui.selectable_value(&mut self.portal_cfg.kind, PortalKind::Window, "Window");
                    ui.separator();
                    egui::ComboBox::from_id_salt("portal_tool_state")
                        .selected_text(format!("{:?}", self.portal_cfg.initial_state))
                        .width(95.0)
                        .show_ui(ui, |ui| {
                            for s in [
                                DoorState::Closed,
                                DoorState::Open,
                                DoorState::Locked,
                                DoorState::SecretClosed,
                            ] {
                                ui.selectable_value(
                                    &mut self.portal_cfg.initial_state,
                                    s,
                                    format!("{s:?}"),
                                );
                            }
                        });
                    ui.add(
                        egui::Slider::new(&mut self.portal_cfg.width, 32.0..=240.0)
                            .text("Width px"),
                    );
                    ui.checkbox(&mut self.portal_cfg.snap_to_wall, "Snap to Wall");
                    ui.add(
                        egui::Slider::new(&mut self.portal_cfg.freestanding_angle_deg, 0.0..=345.0)
                            .step_by(15.0)
                            .text("Angle° (Q/E)"),
                    );
                });
            }
            ActiveTool::Roof => {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("RoofTool:");
                    for style in RoofStyle::ALL {
                        ui.selectable_value(&mut self.roof_cfg.style, style, format!("{style:?}"));
                    }
                    ui.separator();
                    ui.add(
                        egui::Slider::new(&mut self.roof_cfg.pitch_deg, 15.0..=65.0).text("Pitch°"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.roof_cfg.overhang, 0.0..=40.0).text("Overhang"),
                    );
                    if self.roof_cfg.style == RoofStyle::Dormer {
                        ui.add(
                            egui::Slider::new(&mut self.roof_cfg.dormer_count, 1..=4)
                                .text("Dormers"),
                        );
                    }
                    ui.add(
                        egui::Slider::new(&mut self.roof_cfg.sun_azimuth_deg, 0.0..=360.0)
                            .text("Sun Az°"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.roof_cfg.sun_elevation_deg, 10.0..=85.0)
                            .text("Sun El°"),
                    );
                    ui.checkbox(&mut self.roof_cfg.snap_to_grid, "Grid");
                    for (label, col) in [
                        ("Tile", ColorRgba::new(0.62, 0.31, 0.23, 1.0)),
                        ("Slate", ColorRgba::new(0.30, 0.36, 0.44, 1.0)),
                        ("Thatch", ColorRgba::new(0.68, 0.56, 0.34, 1.0)),
                        ("Timber", ColorRgba::new(0.38, 0.28, 0.20, 1.0)),
                    ] {
                        if ui
                            .selectable_label(self.roof_cfg.color == col, label)
                            .clicked()
                        {
                            self.roof_cfg.color = col;
                        }
                    }
                });
            }
            _ => self.draw_creative_tool_options_bar(ui),
        }
    }
}
