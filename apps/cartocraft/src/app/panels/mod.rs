//! Dockable studio panels dispatcher (`egui_dock::TabViewer`).

mod assets;
mod history;
mod inspector;
mod inspector_entities;
mod layers;

use super::{CartoCraftApp, StudioTab};
use egui_dock::TabViewer;

pub(crate) struct StudioTabViewer<'a> {
    pub(crate) app: &'a mut CartoCraftApp,
}

impl TabViewer for StudioTabViewer<'_> {
    type Tab = StudioTab;

    fn id(&mut self, tab: &mut Self::Tab) -> egui::Id {
        egui::Id::NULL.with(*tab as u8)
    }

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        match tab {
            StudioTab::Viewport => format!("Canvas — {}", self.app.scene.name).into(),
            StudioTab::LayersAndLevels => "Layers & Levels".into(),
            StudioTab::Inspector => "Inspector".into(),
            StudioTab::AssetBrowser => "Assets (FTS5)".into(),
            StudioTab::HistoryAndSnapshots => "History & Snapshots".into(),
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        match tab {
            StudioTab::Viewport => self.app.draw_viewport(ui),
            StudioTab::LayersAndLevels => self.draw_layers_and_levels(ui),
            StudioTab::Inspector => self.draw_inspector(ui),
            StudioTab::AssetBrowser => self.draw_asset_browser(ui),
            StudioTab::HistoryAndSnapshots => self.draw_history(ui),
        }
    }
}
