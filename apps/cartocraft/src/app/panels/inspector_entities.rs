//! Selection Inspector sections for Floor, Roof, Stamp, Path, and Label payloads.

use core_geom::RoofStyle;
use core_schema::{ColorRgba, EntityPayload};

pub(super) fn draw_creative_payload_inspector(
    ui: &mut egui::Ui,
    payload: &mut EntityPayload,
) -> bool {
    let mut changed = false;
    match payload {
        EntityPayload::Floor(f) => {
            ui.label(format!(
                "Exterior Vertices: {} | Holes: {}",
                f.polygon.exterior.len(),
                f.polygon.holes.len()
            ));
            ui.label(format!("Net Area: {:.0} px²", f.polygon.area()));
            ui.horizontal_wrapped(|ui| {
                ui.label("Fill:");
                for (label, col) in [
                    ("Stone", ColorRgba::new(0.24, 0.23, 0.27, 1.0)),
                    ("Wood", ColorRgba::new(0.36, 0.25, 0.17, 1.0)),
                    ("Marble", ColorRgba::new(0.46, 0.48, 0.52, 1.0)),
                    ("Earth", ColorRgba::new(0.27, 0.22, 0.18, 1.0)),
                ] {
                    if ui.selectable_label(f.color == col, label).clicked() {
                        f.color = col;
                        changed = true;
                    }
                }
            });
        }
        EntityPayload::Roof(r) => {
            egui::ComboBox::from_label("Roof Style")
                .selected_text(format!("{:?}", r.style))
                .show_ui(ui, |ui| {
                    for st in RoofStyle::ALL {
                        if ui
                            .selectable_value(&mut r.style, st, format!("{st:?}"))
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
            if ui
                .add(egui::Slider::new(&mut r.pitch_deg, 15.0..=65.0).text("Pitch°"))
                .changed()
            {
                changed = true;
            }
            if ui
                .add(egui::Slider::new(&mut r.overhang, 0.0..=40.0).text("Overhang px"))
                .changed()
            {
                changed = true;
            }
            if r.style == RoofStyle::Dormer
                && ui
                    .add(egui::Slider::new(&mut r.dormer_count, 1..=4).text("Dormers"))
                    .changed()
            {
                changed = true;
            }
            if ui
                .add(egui::Slider::new(&mut r.sun_azimuth_deg, 0.0..=360.0).text("Sun Az°"))
                .changed()
            {
                changed = true;
            }
            if ui
                .add(egui::Slider::new(&mut r.sun_elevation_deg, 10.0..=85.0).text("Sun El°"))
                .changed()
            {
                changed = true;
            }
            let mut rot_deg = r.rotation_rad.to_degrees();
            if ui
                .add(egui::Slider::new(&mut rot_deg, -180.0..=180.0).text("Rotation°"))
                .changed()
            {
                r.rotation_rad = rot_deg.to_radians();
                changed = true;
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Material:");
                for (label, col) in [
                    ("Tile", ColorRgba::new(0.62, 0.31, 0.23, 1.0)),
                    ("Slate", ColorRgba::new(0.30, 0.36, 0.44, 1.0)),
                    ("Thatch", ColorRgba::new(0.68, 0.56, 0.34, 1.0)),
                    ("Timber", ColorRgba::new(0.38, 0.28, 0.20, 1.0)),
                ] {
                    if ui.selectable_label(r.color == col, label).clicked() {
                        r.color = col;
                        changed = true;
                    }
                }
            });
        }
        EntityPayload::Stamp(s) => {
            ui.label(format!("Asset ID: #{}", s.asset.0));
            if ui
                .add(egui::Slider::new(&mut s.scale.x, 0.25..=4.0).text("Scale X"))
                .changed()
            {
                changed = true;
            }
            if ui
                .add(egui::Slider::new(&mut s.scale.y, 0.25..=4.0).text("Scale Y"))
                .changed()
            {
                changed = true;
            }
            let mut deg = s.rotation_rad.to_degrees();
            if ui
                .add(egui::Slider::new(&mut deg, -180.0..=180.0).text("Rotation°"))
                .changed()
            {
                s.rotation_rad = deg.to_radians();
                changed = true;
            }
            if ui
                .add(egui::Slider::new(&mut s.opacity, 0.05..=1.0).text("Opacity"))
                .changed()
            {
                changed = true;
            }
        }
        EntityPayload::Path(p) => {
            ui.label(format!("Control Points: {}", p.points.len()));
            if ui
                .add(egui::Slider::new(&mut p.width, 4.0..=160.0).text("Width px"))
                .changed()
            {
                changed = true;
            }
            if ui
                .add(egui::Slider::new(&mut p.smooth_iterations, 0..=4).text("Chaikin"))
                .changed()
            {
                changed = true;
            }
            if ui
                .add(egui::Slider::new(&mut p.taper, 0.0..=0.45).text("Taper"))
                .changed()
            {
                changed = true;
            }
            if ui.checkbox(&mut p.closed, "Closed Loop").changed() {
                changed = true;
            }
            if ui.checkbox(&mut p.is_river, "River Channel").changed() {
                changed = true;
            }
        }
        EntityPayload::Label(lb) => {
            ui.horizontal(|ui| {
                ui.label("Text:");
                if ui.text_edit_singleline(&mut lb.text).changed() {
                    changed = true;
                }
            });
            if ui
                .add(egui::Slider::new(&mut lb.font_size, 10.0..=128.0).text("Font px"))
                .changed()
            {
                changed = true;
            }
            if ui
                .add(egui::Slider::new(&mut lb.curvature, -1.0..=1.0).text("Curvature"))
                .changed()
            {
                changed = true;
            }
            let mut deg = lb.rotation_rad.to_degrees();
            if ui
                .add(egui::Slider::new(&mut deg, -180.0..=180.0).text("Rotation°"))
                .changed()
            {
                lb.rotation_rad = deg.to_radians();
                changed = true;
            }
        }
        _ => {}
    }
    changed
}
