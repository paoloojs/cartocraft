//! MVCC Generational History and Named Snapshots panel.

use super::StudioTabViewer;

impl StudioTabViewer<'_> {
    pub(super) fn draw_history(&mut self, ui: &mut egui::Ui) {
        ui.heading("MVCC Generational History");
        ui.label(format!(
            "Current Generation: {} / Max: {} | Raster LZ4: {:.1} KiB",
            self.app.arena.current_generation(),
            self.app.arena.max_generation(),
            self.app.raster_history.compressed_bytes() as f32 / 1024.0
        ));
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.app.arena.can_undo(), egui::Button::new("Undo"))
                .clicked()
            {
                self.app.arena.undo();
            }
            if ui
                .add_enabled(self.app.arena.can_redo(), egui::Button::new("Redo"))
                .clicked()
            {
                self.app.arena.redo();
            }
        });
        ui.separator();
        ui.heading("Named Snapshots");
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.app.snapshot_name_buf);
            if ui.button("Save").clicked() && !self.app.snapshot_name_buf.trim().is_empty() {
                let name = self.app.snapshot_name_buf.trim().to_string();
                self.app.arena.create_snapshot(name.clone());
                self.app.status_message = format!("Saved snapshot '{name}'");
            }
        });
        let names: Vec<String> = self
            .app
            .arena
            .snapshot_names()
            .map(ToOwned::to_owned)
            .collect();
        for name in names {
            if ui.button(format!("Restore: {name}")).clicked()
                && self.app.arena.restore_snapshot(&name).is_ok()
            {
                self.app.status_message = format!("Restored snapshot '{name}'");
            }
        }
    }
}
