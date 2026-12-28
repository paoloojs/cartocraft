//! Main `eframe` + `egui_dock` application state and interactive 2D viewport.

use crate::demo_scene::build_starter_scene;
use core_assets::{AssetCategory, AssetEntry, MemoryAssetCatalog};
use core_geom::{DoorState, SenseBlock, WallDirection};
use core_history::MvccArena;
use core_math::{Aabb2, DistanceMetric, GridKind};
use core_render::{Camera2D, evaluate_scene, plan_tiled_export};
#[cfg(not(target_arch = "wasm32"))]
use core_schema::TokenEntity;
use core_schema::{
    EntityId, EntityPayload, LayerId, LevelId, LightEntity, SceneDocument, WallEntity,
};
use egui::{Color32, Pos2, Rect, Sense, Stroke, Vec2 as EguiVec2};
use egui_dock::{DockArea, DockState, Style, TabViewer};
use glam::Vec2;

#[cfg(not(target_arch = "wasm32"))]
use core_assets::is_gdpc_file;
#[cfg(not(target_arch = "wasm32"))]
use core_assets::{IndexProgress, NativeAssetIndex};
#[cfg(not(target_arch = "wasm32"))]
use core_format::{export_uvtt_json, import_uvtt_json, load_cmap_file, save_cmap_atomic};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex};

/// Active editor interaction tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTool {
    SelectAndToken,
    DrawWall,
    PlaceLight,
    MeasureRuler,
}

/// Dockable workspace panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StudioTab {
    Viewport,
    LayersAndTools,
    AssetBrowser,
    HistoryAndSnapshots,
}

/// Root CartoCraft application state.
pub struct CartoCraftApp {
    dock_state: DockState<StudioTab>,
    scene: SceneDocument,
    arena: MvccArena<EntityPayload>,
    active_level: LevelId,
    camera: Camera2D,
    camera_initialized: bool,
    tool: ActiveTool,
    show_grid: bool,
    show_lighting: bool,
    show_vision: bool,
    dragging_token: Option<EntityId>,
    pending_wall_start: Option<Vec2>,
    ruler_points: Option<(Vec2, Vec2)>,
    status_message: String,
    snapshot_name_buf: String,
    asset_search_query: String,
    asset_category_filter: Option<AssetCategory>,
    asset_results: Vec<AssetEntry>,
    memory_catalog: MemoryAssetCatalog,
    background_tex: Option<egui::TextureHandle>,
    #[cfg(not(target_arch = "wasm32"))]
    native_index: Option<NativeAssetIndex>,
    #[cfg(not(target_arch = "wasm32"))]
    index_progress: Arc<Mutex<IndexProgress>>,
}

impl CartoCraftApp {
    /// Initializes the studio with zero blocking disk I/O (`< 200 ms` boot).
    #[must_use]
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let (scene, arena) = build_starter_scene();

        // Build 3-column dock layout: Left (Tools/Layers) | Center (Viewport) | Right (Assets & History)
        let mut dock_state = DockState::new(vec![StudioTab::Viewport]);
        let surface = dock_state.main_surface_mut();
        let [_center, _left] = surface.split_left(
            egui_dock::NodeIndex::root(),
            0.20,
            vec![StudioTab::LayersAndTools],
        );
        let [_main, _right] = surface.split_right(
            egui_dock::NodeIndex::root(),
            0.78,
            vec![StudioTab::AssetBrowser, StudioTab::HistoryAndSnapshots],
        );

        #[cfg(not(target_arch = "wasm32"))]
        let native_index = NativeAssetIndex::open_in_memory().ok();

        Self {
            dock_state,
            scene,
            arena,
            active_level: LevelId(0),
            camera: Camera2D::default(),
            camera_initialized: false,
            tool: ActiveTool::SelectAndToken,
            show_grid: true,
            show_lighting: true,
            show_vision: true,
            dragging_token: None,
            pending_wall_start: None,
            ruler_points: None,
            status_message: "Ready — drag Explorer token or click doors to test live 60 FPS LoS"
                .to_string(),
            snapshot_name_buf: "Checkpoint 1".to_string(),
            asset_search_query: String::new(),
            asset_category_filter: None,
            asset_results: Vec::new(),
            memory_catalog: MemoryAssetCatalog::new(),
            background_tex: None,
            #[cfg(not(target_arch = "wasm32"))]
            native_index,
            #[cfg(not(target_arch = "wasm32"))]
            index_progress: Arc::new(Mutex::new(IndexProgress::default())),
        }
    }

    fn refresh_asset_search(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(idx) = &self.native_index
            && let Ok(hits) = idx.search(&self.asset_search_query, self.asset_category_filter, 100)
        {
            self.asset_results = hits;
            return;
        }
        self.asset_results = self
            .memory_catalog
            .search(&self.asset_search_query, 100)
            .into_iter()
            .filter(|e| {
                self.asset_category_filter
                    .is_none_or(|cat| e.category == cat)
            })
            .collect();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn load_scene_into_arena(&mut self, ctx: &egui::Context, scene: SceneDocument) {
        let mut arena = MvccArena::new();
        for (_id, layer_id, levels_mask, payload) in &scene.entities {
            arena.insert(*layer_id, *levels_mask, payload.clone(), false);
        }
        // Add a local observer token if imported scene has none
        let has_token = arena
            .active()
            .any(|r| matches!(r.payload, EntityPayload::Token(_)));
        if !has_token {
            let center = Vec2::new(
                scene.dimensions.0 as f32 * 0.5,
                scene.dimensions.1 as f32 * 0.5,
            );
            arena.insert(
                LayerId(3),
                LevelId(0).bit(),
                EntityPayload::Token(TokenEntity {
                    name: "Observer".to_string(),
                    position: center,
                    radius: (scene.grid.safe_cell_size() * 0.35).clamp(12.0, 48.0),
                    vision_range: scene.grid.safe_cell_size() * 8.0,
                    color: core_schema::ColorRgba::new(0.32, 0.85, 0.62, 1.0),
                    scope: core_schema::SyncScope::LocalOnly,
                }),
                false,
            );
        }
        arena.create_snapshot("Imported Initial");

        self.background_tex = None;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(raw_img) = &scene.background_image_png
            && let Ok(img) = image::load_from_memory(raw_img)
        {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            self.background_tex =
                Some(ctx.load_texture("scene_bg", color_img, egui::TextureOptions::LINEAR));
        }

        self.scene = scene;
        self.arena = arena;
        self.camera_initialized = false;
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn export_current_scene_doc(&self) -> SceneDocument {
        let mut doc = self.scene.clone();
        doc.entities = self
            .arena
            .active()
            .map(|r| (r.id, r.layer_id, r.levels_mask, r.payload.clone()))
            .collect();
        doc
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn open_map_dialog(&mut self, ctx: &egui::Context) {
        let picked = rfd::FileDialog::new()
            .add_filter("CartoCraft & Universal VTT", &["cmap", "dd2vtt"])
            .pick_file();
        let Some(path) = picked else {
            return;
        };
        let ext = path
            .extension()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let title = path.file_stem().map_or_else(
            || "Imported Map".to_string(),
            |s| s.to_string_lossy().into_owned(),
        );

        let result = if ext == "cmap" {
            load_cmap_file(&path)
        } else {
            match std::fs::read_to_string(&path) {
                Ok(text) => import_uvtt_json(title, &text),
                Err(e) => Err(core_format::FormatError::Io(e)),
            }
        };

        match result {
            Ok(doc) => {
                self.status_message = format!(
                    "Loaded '{}' ({}x{}, {} entities)",
                    doc.name,
                    doc.dimensions.0,
                    doc.dimensions.1,
                    doc.entities.len()
                );
                self.load_scene_into_arena(ctx, doc);
            }
            Err(err) => {
                self.status_message = format!("Load failed: {err}");
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save_cmap_dialog(&mut self) {
        let picked = rfd::FileDialog::new()
            .add_filter("CartoCraft Scene (.cmap)", &["cmap"])
            .set_file_name(format!("{}.cmap", self.scene.name))
            .save_file();
        let Some(path) = picked else {
            return;
        };
        let doc = self.export_current_scene_doc();
        match save_cmap_atomic(&path, &doc) {
            Ok(()) => {
                self.status_message = format!("Saved atomically to {}", path.display());
            }
            Err(err) => {
                self.status_message = format!("Save failed: {err}");
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn export_uvtt_dialog(&mut self) {
        let picked = rfd::FileDialog::new()
            .add_filter("Universal VTT (.dd2vtt)", &["dd2vtt"])
            .set_file_name(format!("{}.dd2vtt", self.scene.name))
            .save_file();
        let Some(path) = picked else {
            return;
        };
        let doc = self.export_current_scene_doc();
        match export_uvtt_json(&doc)
            .and_then(|json| std::fs::write(&path, json).map_err(core_format::FormatError::Io))
        {
            Ok(()) => {
                self.status_message = format!("Exported Universal VTT to {}", path.display());
            }
            Err(err) => {
                self.status_message = format!("Export failed: {err}");
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn index_pack_folder_dialog(&mut self) {
        let Some(folder) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        let mut pack_files = Vec::new();
        if let Ok(read_dir) = std::fs::read_dir(&folder) {
            for entry in read_dir.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let ext = p
                        .extension()
                        .map(|s| s.to_string_lossy().to_ascii_lowercase())
                        .unwrap_or_default();
                    if matches!(ext.as_str(), "cpack" | "pck") || is_gdpc_file(&p) {
                        pack_files.push(p);
                    }
                }
            }
        }
        if let Some(idx) = &mut self.native_index {
            match idx.index_paths(&pack_files, Some(Arc::clone(&self.index_progress))) {
                Ok(n) => {
                    self.status_message =
                        format!("Indexed {n} assets across {} packs", pack_files.len());
                    self.refresh_asset_search();
                }
                Err(err) => {
                    self.status_message = format!("Indexing error: {err}");
                }
            }
        }
    }
}

impl eframe::App for CartoCraftApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Global undo/redo keyboard shortcuts
        if ctx.input_mut(|i| {
            i.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND,
                egui::Key::Z,
            ))
        }) && self.arena.undo()
        {
            self.status_message = format!("Undo -> gen {}", self.arena.current_generation());
        }
        if ctx.input_mut(|i| {
            i.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND,
                egui::Key::Y,
            ))
        }) && self.arena.redo()
        {
            self.status_message = format!("Redo -> gen {}", self.arena.current_generation());
        }

        // Top Menu Bar
        egui::Panel::top("top_bar").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("New Starter Keep").clicked() {
                        let (scene, arena) = build_starter_scene();
                        self.scene = scene;
                        self.arena = arena;
                        self.background_tex = None;
                        self.camera_initialized = false;
                        self.status_message = "Reset to Starter Keep".to_string();
                        ui.close();
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        if ui.button("Open .cmap / .dd2vtt...").clicked() {
                            self.open_map_dialog(&ctx);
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
                });

                ui.separator();
                ui.selectable_value(&mut self.tool, ActiveTool::SelectAndToken, "Select / Token");
                ui.selectable_value(&mut self.tool, ActiveTool::DrawWall, "Wall");
                ui.selectable_value(&mut self.tool, ActiveTool::PlaceLight, "Light");
                ui.selectable_value(&mut self.tool, ActiveTool::MeasureRuler, "Measure");

                ui.separator();
                ui.checkbox(&mut self.show_grid, "Grid");
                ui.checkbox(&mut self.show_lighting, "Lights");
                ui.checkbox(&mut self.show_vision, "LoS Vision");
            });
        });

        // Bottom Status & Telemetry Bar
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status_message);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let tiles_16k = plan_tiled_export(16_384, 16_384, 2048, 64).len();
                    ui.label(format!(
                        "Offline Privacy Mode | MVCC Gen {}/{} | Zoom {:.0}% | 16K Export Plan: {} tiles",
                        self.arena.current_generation(),
                        self.arena.max_generation(),
                        self.camera.zoom * 100.0,
                        tiles_16k
                    ));
                });
            });
        });

        // Main Dockable Workspace
        let mut dock_state = std::mem::replace(&mut self.dock_state, DockState::new(Vec::new()));
        egui::CentralPanel::default().show(ui, |ui| {
            let mut viewer = StudioTabViewer { app: self };
            DockArea::new(&mut dock_state)
                .style(Style::from_egui(ui.style().as_ref()))
                .show_inside(ui, &mut viewer);
        });
        self.dock_state = dock_state;
    }
}

struct StudioTabViewer<'a> {
    app: &'a mut CartoCraftApp,
}

impl TabViewer for StudioTabViewer<'_> {
    type Tab = StudioTab;

    fn id(&mut self, tab: &mut Self::Tab) -> egui::Id {
        egui::Id::NULL.with(*tab as u8)
    }

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        match tab {
            StudioTab::Viewport => format!("Canvas — {}", self.app.scene.name).into(),
            StudioTab::LayersAndTools => "Layers & Grid".into(),
            StudioTab::AssetBrowser => "Assets (FTS5)".into(),
            StudioTab::HistoryAndSnapshots => "History & Snapshots".into(),
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        match tab {
            StudioTab::Viewport => self.draw_viewport(ui),
            StudioTab::LayersAndTools => self.draw_layers_and_grid(ui),
            StudioTab::AssetBrowser => self.draw_asset_browser(ui),
            StudioTab::HistoryAndSnapshots => self.draw_history(ui),
        }
    }
}

impl StudioTabViewer<'_> {
    fn draw_viewport(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_size();
        let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        let vp_size = Vec2::new(rect.width().max(1.0), rect.height().max(1.0));

        if !self.app.camera_initialized {
            let bounds = Aabb2::from_corners(
                Vec2::ZERO,
                Vec2::new(
                    self.app.scene.dimensions.0 as f32,
                    self.app.scene.dimensions.1 as f32,
                ),
            );
            self.app.camera.fit_bounds(bounds, vp_size, 0.12);
            self.app.camera_initialized = true;
        }

        // Handle scroll zoom at cursor
        if response.hovered() {
            let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll_y.abs() > 0.1
                && let Some(pointer) = response.hover_pos()
            {
                let local = Vec2::new(pointer.x - rect.min.x, pointer.y - rect.min.y);
                let factor = if scroll_y > 0.0 { 1.12 } else { 1.0 / 1.12 };
                self.app.camera.zoom_at(factor, local, vp_size);
            }
        }

        // Middle or right mouse drag pans camera
        if response.dragged_by(egui::PointerButton::Middle)
            || response.dragged_by(egui::PointerButton::Secondary)
        {
            let d = response.drag_delta();
            self.app.camera.center -= Vec2::new(d.x, d.y) / self.app.camera.zoom;
        }

        let to_screen = |world: Vec2| -> Pos2 {
            let s = self.app.camera.world_to_screen(world, vp_size);
            Pos2::new(rect.min.x + s.x, rect.min.y + s.y)
        };
        let to_world = |screen: Pos2| -> Vec2 {
            let local = Vec2::new(screen.x - rect.min.x, screen.y - rect.min.y);
            self.app.camera.screen_to_world(local, vp_size)
        };

        // Evaluate MVCC scene + R*-Tree LoS & Light polygons
        let eval = evaluate_scene(&self.app.arena, self.app.active_level);

        // Primary mouse interaction depending on tool
        if let Some(pos) = response.interact_pointer_pos() {
            let world_pt = to_world(pos);
            match self.app.tool {
                ActiveTool::SelectAndToken => {
                    if response.drag_started_by(egui::PointerButton::Primary) {
                        self.app.dragging_token = eval
                            .visions
                            .iter()
                            .find(|v| world_pt.distance(v.token.position) <= v.token.radius * 1.4)
                            .map(|v| v.id);
                    }
                    if response.dragged_by(egui::PointerButton::Primary)
                        && let Some(tok_id) = self.app.dragging_token
                        && let Some(rec) = self.app.arena.get(tok_id).cloned()
                        && let EntityPayload::Token(mut tok) = rec.payload
                    {
                        tok.position = world_pt;
                        let _ = self.app.arena.update(
                            tok_id,
                            rec.layer_id,
                            rec.levels_mask,
                            EntityPayload::Token(tok),
                            false,
                        );
                    }
                    if response.drag_stopped_by(egui::PointerButton::Primary) {
                        if self.app.dragging_token.is_some() {
                            self.app.arena.advance_generation();
                        }
                        self.app.dragging_token = None;
                    }
                    if response.clicked_by(egui::PointerButton::Primary) {
                        // Toggle clicked door/portal Open <-> Closed (undoable!)
                        for (pid, portal) in &eval.portals {
                            let mid = (portal.a + portal.b) * 0.5;
                            if world_pt.distance(mid) <= 36.0 / self.app.camera.zoom.max(0.5) {
                                let mut next = portal.clone();
                                next.state = match portal.state {
                                    DoorState::Open => DoorState::Closed,
                                    _ => DoorState::Open,
                                };
                                let state_label = if matches!(next.state, DoorState::Open) {
                                    "OPEN"
                                } else {
                                    "CLOSED"
                                };
                                let _ = self.app.arena.update(
                                    *pid,
                                    LayerId(3),
                                    self.app.active_level.bit(),
                                    EntityPayload::Portal(next),
                                    true,
                                );
                                self.app.status_message =
                                    format!("Toggled door {:?} -> {state_label}", pid);
                                break;
                            }
                        }
                    }
                }
                ActiveTool::DrawWall => {
                    if response.clicked_by(egui::PointerButton::Primary) {
                        if let Some(start) = self.app.pending_wall_start.take() {
                            self.app.arena.insert(
                                LayerId(3),
                                self.app.active_level.bit(),
                                EntityPayload::Wall(WallEntity {
                                    a: start,
                                    b: world_pt,
                                    sight: SenseBlock::Opaque,
                                    light: SenseBlock::Opaque,
                                    sound: SenseBlock::Opaque,
                                    blocks_move: true,
                                    direction: WallDirection::Both,
                                }),
                                true,
                            );
                            self.app.status_message =
                                "Added wall segment (Ctrl+Z to undo)".to_string();
                        } else {
                            self.app.pending_wall_start = Some(world_pt);
                            self.app.status_message =
                                "Click second point to finish wall".to_string();
                        }
                    }
                }
                ActiveTool::PlaceLight => {
                    if response.clicked_by(egui::PointerButton::Primary) {
                        self.app.arena.insert(
                            LayerId(3),
                            self.app.active_level.bit(),
                            EntityPayload::Light(LightEntity {
                                position: world_pt,
                                bright_radius: 220.0,
                                dim_radius: 420.0,
                                color: core_schema::ColorRgba::new(1.0, 0.80, 0.45, 1.0),
                                intensity: 0.75,
                                casts_shadows: true,
                            }),
                            true,
                        );
                        self.app.status_message = "Placed dynamic shadow-casting light".to_string();
                    }
                }
                ActiveTool::MeasureRuler => {
                    if response.drag_started_by(egui::PointerButton::Primary) {
                        self.app.ruler_points = Some((world_pt, world_pt));
                    } else if response.dragged_by(egui::PointerButton::Primary)
                        && let Some((start, _)) = self.app.ruler_points
                    {
                        self.app.ruler_points = Some((start, world_pt));
                    }
                }
            }
        }

        // Paint scene
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(20, 22, 28));

        // Scene bounds & optional background texture
        let map_tl = to_screen(Vec2::ZERO);
        let map_br = to_screen(Vec2::new(
            self.app.scene.dimensions.0 as f32,
            self.app.scene.dimensions.1 as f32,
        ));
        let map_rect = Rect::from_two_pos(map_tl, map_br);
        painter.rect_filled(map_rect, 0.0, Color32::from_rgb(32, 34, 42));
        if let Some(tex) = &self.app.background_tex {
            painter.image(
                tex.id(),
                map_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        // Floors
        for rec in self.app.arena.active_on_level(self.app.active_level.bit()) {
            if let EntityPayload::Floor(fl) = &rec.payload
                && fl.polygon.exterior.len() >= 3
            {
                let pts: Vec<Pos2> = fl.polygon.exterior.iter().map(|&p| to_screen(p)).collect();
                let c = fl.color;
                let fill = Color32::from_rgba_unmultiplied(
                    (c.r * 255.0) as u8,
                    (c.g * 255.0) as u8,
                    (c.b * 255.0) as u8,
                    (c.a * 255.0) as u8,
                );
                painter.add(egui::Shape::convex_polygon(pts, fill, Stroke::NONE));
            }
        }

        // Dynamic Lights (shadow-clipped polygons)
        if self.app.show_lighting {
            for light in &eval.lights {
                if light.polygon.len() >= 3 {
                    let c = light.light.color;
                    let fill = Color32::from_rgba_unmultiplied(
                        (c.r * 255.0) as u8,
                        (c.g * 255.0) as u8,
                        (c.b * 255.0) as u8,
                        (light.light.intensity.clamp(0.1, 1.0) * 70.0) as u8,
                    );
                    let origin_s = to_screen(light.light.position);
                    for i in 0..light.polygon.len() {
                        let a = to_screen(light.polygon[i]);
                        let b = to_screen(light.polygon[(i + 1) % light.polygon.len()]);
                        painter.add(egui::Shape::convex_polygon(
                            vec![origin_s, a, b],
                            fill,
                            Stroke::NONE,
                        ));
                    }
                    painter.circle_filled(origin_s, 6.0, Color32::from_rgb(255, 220, 120));
                }
            }
        }

        // Observer Line-of-Sight polygons
        if self.app.show_vision {
            for vis in &eval.visions {
                if vis.polygon.len() >= 3 {
                    let origin_s = to_screen(vis.token.position);
                    let fill = Color32::from_rgba_unmultiplied(90, 230, 175, 42);
                    for i in 0..vis.polygon.len() {
                        let a = to_screen(vis.polygon[i]);
                        let b = to_screen(vis.polygon[(i + 1) % vis.polygon.len()]);
                        painter.add(egui::Shape::convex_polygon(
                            vec![origin_s, a, b],
                            fill,
                            Stroke::NONE,
                        ));
                    }
                    let outline: Vec<Pos2> = vis.polygon.iter().map(|&p| to_screen(p)).collect();
                    painter.add(egui::Shape::closed_line(
                        outline,
                        Stroke::new(1.5, Color32::from_rgba_unmultiplied(90, 230, 175, 160)),
                    ));
                }
            }
        }

        // Grid Overlay
        if self.app.show_grid {
            let step = self.app.scene.grid.safe_cell_size();
            let grid_stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 36));
            let w = self.app.scene.dimensions.0 as f32;
            let h = self.app.scene.dimensions.1 as f32;
            let mut x = 0.0f32;
            while x <= w {
                painter.line_segment(
                    [to_screen(Vec2::new(x, 0.0)), to_screen(Vec2::new(x, h))],
                    grid_stroke,
                );
                x += step;
            }
            let mut y = 0.0f32;
            while y <= h {
                painter.line_segment(
                    [to_screen(Vec2::new(0.0, y)), to_screen(Vec2::new(w, y))],
                    grid_stroke,
                );
                y += step;
            }
        }

        // Walls
        let wall_stroke = Stroke::new(3.0, Color32::from_rgb(235, 185, 95));
        for (_, a, b) in &eval.walls {
            painter.line_segment([to_screen(*a), to_screen(*b)], wall_stroke);
        }

        // Portals / Doors
        for (_, portal) in &eval.portals {
            let color = match portal.state {
                DoorState::Open => Color32::from_rgb(80, 215, 130),
                _ => Color32::from_rgb(235, 90, 90),
            };
            painter.line_segment(
                [to_screen(portal.a), to_screen(portal.b)],
                Stroke::new(5.0, color),
            );
            let mid = to_screen((portal.a + portal.b) * 0.5);
            painter.circle_filled(mid, 6.0, color);
        }

        // Tokens
        for vis in &eval.visions {
            let center = to_screen(vis.token.position);
            let r = (vis.token.radius * self.app.camera.zoom).max(8.0);
            painter.circle_filled(center, r, Color32::from_rgb(65, 195, 145));
            painter.circle_stroke(center, r, Stroke::new(2.0, Color32::WHITE));
            painter.text(
                center + EguiVec2::new(0.0, r + 10.0),
                egui::Align2::CENTER_TOP,
                &vis.token.name,
                egui::FontId::proportional(13.0),
                Color32::WHITE,
            );
        }

        // Active ruler overlay
        if let Some((a, b)) = self.app.ruler_points {
            let dist = self.app.scene.grid.measure_world_units(a, b);
            let sa = to_screen(a);
            let sb = to_screen(b);
            painter.line_segment([sa, sb], Stroke::new(2.0, Color32::YELLOW));
            painter.text(
                sb + EguiVec2::new(8.0, -8.0),
                egui::Align2::LEFT_BOTTOM,
                format!("{dist:.1} ft"),
                egui::FontId::proportional(14.0),
                Color32::YELLOW,
            );
        }
    }

    fn draw_layers_and_grid(&mut self, ui: &mut egui::Ui) {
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
                    ui.selectable_value(&mut self.app.scene.grid.kind, kind, format!("{kind:?}"));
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
        ui.add(egui::Slider::new(&mut self.app.scene.grid.cell_size, 24.0..=256.0).text("Cell px"));

        ui.separator();
        ui.heading("Composable Layers");
        for layer in &mut self.app.scene.layers {
            ui.horizontal(|ui| {
                ui.checkbox(&mut layer.visible, "");
                ui.label(format!("{} ({:?})", layer.name, layer.kind));
            });
        }
    }

    fn draw_asset_browser(&mut self, ui: &mut egui::Ui) {
        ui.heading("Instant Asset Search (FTS5)");
        let resp = ui.text_edit_singleline(&mut self.app.asset_search_query);
        if resp.changed() {
            self.app.refresh_asset_search();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if ui.button("Index Local Pack Folder...").clicked() {
            self.app.index_pack_folder_dialog();
        }
        ui.separator();
        if self.app.asset_results.is_empty() {
            ui.label("No packs indexed yet. Use File -> Index Asset Pack Folder to index .cpack / GDPC archive packs without startup lag.");
        } else {
            egui::ScrollArea::vertical().show(ui, |ui| {
                for item in &self.app.asset_results {
                    ui.label(format!("[{:?}] {}", item.category, item.name));
                }
            });
        }
    }

    fn draw_history(&mut self, ui: &mut egui::Ui) {
        ui.heading("MVCC Generational History");
        ui.label(format!(
            "Current Generation: {} / Max: {}",
            self.app.arena.current_generation(),
            self.app.arena.max_generation()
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
                self.app
                    .arena
                    .create_snapshot(self.app.snapshot_name_buf.trim().to_string());
                self.app.status_message =
                    format!("Saved snapshot '{}'", self.app.snapshot_name_buf.trim());
            }
        });

        let names: Vec<String> = self
            .app
            .arena
            .snapshot_names()
            .map(ToString::to_string)
            .collect();
        for name in names {
            ui.horizontal(|ui| {
                ui.label(&name);
                if ui.button("Restore").clicked() {
                    let _ = self.app.arena.restore_snapshot(&name);
                    self.app.status_message = format!("Restored snapshot '{name}'");
                }
            });
        }
    }
}
