//! Main `eframe` + `egui_dock` application state and interactive 2D viewport.

use crate::arch_tools::{
    FloorBoolMode, FloorShapeKind, FloorToolConfig, PortalPreview, PortalToolConfig,
    RoofToolConfig, WallToolConfig, WallToolMode, apply_floor_boolean_op, build_roof_entity,
    compute_portal_preview, insert_wall_with_topology, make_floor_circle, make_floor_rect,
    place_portal_atomic, place_roof_atomic, snap_wall_point, split_wall_at_point,
};
use crate::demo_scene::build_starter_scene;
use crate::selection::{
    ActiveDrag, ScaleCorner, SelectionState, box_select_scoped, build_clipboard_bundle,
    delete_selection, entity_bounds, expand_leaves, flip_selection, group_selection,
    hit_test_scoped, paste_clipboard_bundle, rotate_handle_pos, selection_bounds,
    ungroup_selection,
};
use core_assets::{AssetCategory, AssetEntry, MemoryAssetCatalog};
use core_geom::{
    DoorState, Polygon2D, RoofStyle, SenseBlock, WallDirection, evaluate_roof,
    project_point_on_segment, snap_to_grid_point, triangulate_polygon,
};
use core_history::{MvccArena, VersionedRecord};
use core_math::{Aabb2, DistanceMetric, GridKind};
use core_render::{
    Camera2D, evaluate_ghost_level, evaluate_scene_filtered, plan_tiled_export, shade_roof_color,
};
#[cfg(not(target_arch = "wasm32"))]
use core_schema::TokenEntity;
use core_schema::{
    BlendMode, ClipboardBundle, ColorRgba, EntityPayload, LayerId, LayerKind, LevelId, LightEntity,
    PortalKind, SceneDocument,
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
    Select,
    FloorShape,
    DrawWall,
    Portal,
    Roof,
    PlaceLight,
    MeasureRuler,
}

/// Dockable workspace panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StudioTab {
    Viewport,
    LayersAndLevels,
    Inspector,
    AssetBrowser,
    HistoryAndSnapshots,
}

/// Root CartoCraft application state.
pub struct CartoCraftApp {
    dock_state: DockState<StudioTab>,
    scene: SceneDocument,
    arena: MvccArena<EntityPayload>,
    active_level: LevelId,
    active_layer: LayerId,
    show_ghost_level: bool,
    camera: Camera2D,
    camera_initialized: bool,
    tool: ActiveTool,
    selection: SelectionState,
    show_grid: bool,
    show_lighting: bool,
    show_vision: bool,
    floor_cfg: FloorToolConfig,
    wall_cfg: WallToolConfig,
    portal_cfg: PortalToolConfig,
    roof_cfg: RoofToolConfig,
    floor_drag: Option<(Vec2, Vec2)>,
    floor_poly_pts: Vec<Vec2>,
    pending_wall_start: Option<Vec2>,
    portal_free_drag: Option<(Vec2, Vec2)>,
    roof_drag: Option<(Vec2, Vec2)>,
    ruler_points: Option<(Vec2, Vec2)>,
    new_layer_name: String,
    new_layer_kind: LayerKind,
    new_level_name: String,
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
    /// Initializes CartoCraft with zero blocking disk I/O (`< 200 ms` boot).
    #[must_use]
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let (scene, arena) = build_starter_scene();

        // 3-column dock layout: Left (Layers & Levels) | Center (Viewport) | Right (Inspector, Assets, History)
        let mut dock_state = DockState::new(vec![StudioTab::Viewport]);
        let surface = dock_state.main_surface_mut();
        let [_center, _left] = surface.split_left(
            egui_dock::NodeIndex::root(),
            0.22,
            vec![StudioTab::LayersAndLevels],
        );
        let [_main, _right] = surface.split_right(
            egui_dock::NodeIndex::root(),
            0.76,
            vec![
                StudioTab::Inspector,
                StudioTab::AssetBrowser,
                StudioTab::HistoryAndSnapshots,
            ],
        );

        #[cfg(not(target_arch = "wasm32"))]
        let native_index = NativeAssetIndex::open_in_memory().ok();

        Self {
            dock_state,
            scene,
            arena,
            active_level: LevelId(0),
            active_layer: LayerId(3),
            show_ghost_level: true,
            camera: Camera2D::default(),
            camera_initialized: false,
            tool: ActiveTool::Select,
            selection: SelectionState::default(),
            show_grid: true,
            show_lighting: true,
            show_vision: true,
            floor_cfg: FloorToolConfig::default(),
            wall_cfg: WallToolConfig::default(),
            portal_cfg: PortalToolConfig::default(),
            roof_cfg: RoofToolConfig::default(),
            floor_drag: None,
            floor_poly_pts: Vec::new(),
            pending_wall_start: None,
            portal_free_drag: None,
            roof_drag: None,
            ruler_points: None,
            new_layer_name: "New Layer".to_string(),
            new_layer_kind: LayerKind::Object,
            new_level_name: "New Level".to_string(),
            status_message:
                "Ready — Select/drag entities or West Stone Pillar (double-click to Enter Group, double-click doors to toggle)"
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

    fn adjacent_ghost_level(&self) -> Option<LevelId> {
        let pos = self
            .scene
            .levels
            .iter()
            .position(|l| l.id == self.active_level)?;
        if pos > 0 {
            Some(self.scene.levels[pos - 1].id)
        } else if pos + 1 < self.scene.levels.len() {
            Some(self.scene.levels[pos + 1].id)
        } else {
            None
        }
    }

    fn effective_draw_layer(&self) -> LayerId {
        if self
            .scene
            .is_layer_editable(self.active_layer, self.active_level)
        {
            return self.active_layer;
        }
        self.scene
            .layers
            .iter()
            .find(|l| self.scene.is_layer_editable(l.id, self.active_level))
            .map_or(LayerId(3), |l| l.id)
    }

    fn effective_floor_layer(&self) -> LayerId {
        if self
            .scene
            .is_layer_editable(self.active_layer, self.active_level)
            && self
                .scene
                .layer_by_id(self.active_layer)
                .is_some_and(|l| matches!(l.kind, LayerKind::Brush | LayerKind::Land))
        {
            return self.active_layer;
        }
        self.scene
            .layers
            .iter()
            .find(|l| {
                l.kind == LayerKind::Brush && self.scene.is_layer_editable(l.id, self.active_level)
            })
            .map_or_else(|| self.effective_draw_layer(), |l| l.id)
    }

    fn clear_tool_drafts(&mut self) {
        self.floor_drag = None;
        self.floor_poly_pts.clear();
        self.pending_wall_start = None;
        self.portal_free_drag = None;
        self.roof_drag = None;
    }

    fn commit_floor_polygon(&mut self, poly: Polygon2D) {
        let floor_layer = self.effective_floor_layer();
        let wall_layer = self.effective_draw_layer();
        let res = apply_floor_boolean_op(
            &mut self.arena,
            &self.scene,
            self.active_level,
            (floor_layer, wall_layer),
            poly,
            &self.floor_cfg,
        );
        if !res.created_floors.is_empty() || res.replaced_floors > 0 {
            self.selection.selected = res.created_floors.clone();
            let op_name = match self.floor_cfg.mode {
                FloorBoolMode::Union => "Unioned",
                FloorBoolMode::Subtract => "Subtracted",
            };
            self.status_message = format!(
                "{op_name} floor -> {} floor(s), {} auto-wall(s) (Ctrl+Z to undo)",
                res.created_floors.len(),
                res.created_walls.len()
            );
        } else {
            self.status_message = "Floor boolean produced no changes".to_string();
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

    fn copy_selection(&mut self, ctx: &egui::Context) {
        if self.selection.selected.is_empty() {
            return;
        }
        let bundle = build_clipboard_bundle(&self.arena, &self.selection.selected);
        if bundle.entries.is_empty() {
            return;
        }
        if let Ok(json) = bundle.to_json() {
            ctx.copy_text(json.clone());
            self.selection.clipboard_json = Some(json);
            self.selection.paste_counter = 0;
            self.status_message = format!(
                "Copied {} entity(ies) to JSON clipboard",
                bundle.entries.len()
            );
        }
    }

    fn paste_clipboard(&mut self) {
        let Some(raw) = self.selection.clipboard_json.clone() else {
            self.status_message = "Clipboard is empty".to_string();
            return;
        };
        let Ok(bundle) = ClipboardBundle::from_json(&raw) else {
            self.status_message = "Clipboard JSON could not be parsed".to_string();
            return;
        };
        self.selection.paste_counter = self.selection.paste_counter.saturating_add(1);
        let step = (self.scene.grid.safe_cell_size() * 0.5).clamp(16.0, 64.0);
        let offset = Vec2::splat(step * self.selection.paste_counter as f32);
        let created = paste_clipboard_bundle(&mut self.arena, &bundle, offset, self.active_level);
        if !created.is_empty() {
            self.selection.selected = created;
            self.status_message = format!("Pasted {} item(s)", self.selection.selected.len());
        }
    }

    fn duplicate_selection(&mut self) {
        if self.selection.selected.is_empty() {
            return;
        }
        let bundle = build_clipboard_bundle(&self.arena, &self.selection.selected);
        let offset = Vec2::splat((self.scene.grid.safe_cell_size() * 0.5).clamp(16.0, 64.0));
        let created = paste_clipboard_bundle(&mut self.arena, &bundle, offset, self.active_level);
        if !created.is_empty() {
            self.selection.selected = created;
            self.status_message = format!("Duplicated {} item(s)", self.selection.selected.len());
        }
    }

    fn group_current_selection(&mut self) {
        let layer = self.effective_draw_layer();
        let count = self.selection.selected.len();
        if let Some(gid) = group_selection(
            &mut self.arena,
            &self.selection.selected,
            layer,
            self.active_level.bit(),
            format!("Group ({count} items)"),
        ) {
            self.selection.selected = vec![gid];
            self.status_message = format!("Grouped {count} items into {:?}", gid);
        } else {
            self.status_message = "Select at least 2 items to group (Ctrl+G)".to_string();
        }
    }

    fn ungroup_current_selection(&mut self) {
        let unpacked = ungroup_selection(&mut self.arena, &self.selection.selected);
        if unpacked != self.selection.selected {
            self.selection.selected = unpacked;
            self.status_message = "Ungrouped selection".to_string();
        }
    }

    fn delete_current_selection(&mut self) {
        let count = delete_selection(&mut self.arena, &self.selection.selected);
        if count > 0 {
            self.selection.clear();
            self.status_message = format!("Deleted {count} entity(ies) (Ctrl+Z to undo)");
        }
    }

    fn flip_current_selection(&mut self, horizontal: bool) {
        if flip_selection(&mut self.arena, &self.selection.selected, horizontal) {
            self.status_message = if horizontal {
                "Flipped selection horizontally".to_string()
            } else {
                "Flipped selection vertically".to_string()
            };
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn load_scene_into_arena(&mut self, ctx: &egui::Context, scene: SceneDocument) {
        let mut arena = MvccArena::new();
        for (_id, layer_id, levels_mask, payload) in &scene.entities {
            arena.insert(*layer_id, *levels_mask, payload.clone(), false);
        }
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
        if let Some(raw_img) = &scene.background_image_png
            && let Ok(img) = image::load_from_memory(raw_img)
        {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            self.background_tex =
                Some(ctx.load_texture("scene_bg", color_img, egui::TextureOptions::LINEAR));
        }

        self.active_level = scene.levels.first().map_or(LevelId(0), |l| l.id);
        self.active_layer = scene
            .layers
            .iter()
            .find(|l| l.kind == LayerKind::Object)
            .or_else(|| scene.layers.first())
            .map_or(LayerId(3), |l| l.id);
        self.scene = scene;
        self.arena = arena;
        self.selection = SelectionState::default();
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
        match export_uvtt_json(&doc) {
            Ok(json) => match std::fs::write(&path, json) {
                Ok(()) => {
                    self.status_message = format!("Exported Universal VTT to {}", path.display());
                }
                Err(e) => {
                    self.status_message = format!("Write failed: {e}");
                }
            },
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

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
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

            if ctx.input(|i| i.key_pressed(egui::Key::Enter))
                && self.tool == ActiveTool::FloorShape
                && self.floor_cfg.shape == FloorShapeKind::Polygon
                && self.floor_poly_pts.len() >= 3
            {
                let pts = std::mem::take(&mut self.floor_poly_pts);
                self.commit_floor_polygon(Polygon2D::from_exterior(pts));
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
            }
        }
    }
}

impl eframe::App for CartoCraftApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_shortcuts(&ctx);
        self.selection.prune_stale(&self.arena, self.active_level);

        // Top Menu & Multi-Level Toolbar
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
                    ui.separator();
                    let has_sel = !self.selection.selected.is_empty();
                    if ui
                        .add_enabled(has_sel, egui::Button::new("Copy JSON (Ctrl+C)"))
                        .clicked()
                    {
                        self.copy_selection(&ctx);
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
                let prev_tool = self.tool;
                ui.selectable_value(&mut self.tool, ActiveTool::Select, "Select (V)");
                ui.selectable_value(&mut self.tool, ActiveTool::FloorShape, "Floor (F)");
                ui.selectable_value(&mut self.tool, ActiveTool::DrawWall, "Wall (W)");
                ui.selectable_value(&mut self.tool, ActiveTool::Portal, "Portal (P)");
                ui.selectable_value(&mut self.tool, ActiveTool::Roof, "Roof (R)");
                ui.selectable_value(&mut self.tool, ActiveTool::PlaceLight, "Light (L)");
                ui.selectable_value(&mut self.tool, ActiveTool::MeasureRuler, "Measure (M)");
                if self.tool != prev_tool {
                    self.clear_tool_drafts();
                }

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

            // Contextual Tool Options Bar for Sprint 2A.2 Architectural Tools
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
                                for s in [SenseBlock::Opaque, SenseBlock::Terrain, SenseBlock::None]
                                {
                                    ui.selectable_value(
                                        &mut self.wall_cfg.sight,
                                        s,
                                        format!("{s:?}"),
                                    );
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
                        ui.selectable_value(
                            &mut self.portal_cfg.kind,
                            PortalKind::Window,
                            "Window",
                        );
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
                            egui::Slider::new(
                                &mut self.portal_cfg.freestanding_angle_deg,
                                0.0..=345.0,
                            )
                            .step_by(15.0)
                            .text("Angle° (Q/E)"),
                        );
                    });
                }
                ActiveTool::Roof => {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong("RoofTool:");
                        for style in RoofStyle::ALL {
                            ui.selectable_value(
                                &mut self.roof_cfg.style,
                                style,
                                format!("{style:?}"),
                            );
                        }
                        ui.separator();
                        ui.add(
                            egui::Slider::new(&mut self.roof_cfg.pitch_deg, 15.0..=65.0)
                                .text("Pitch°"),
                        );
                        ui.add(
                            egui::Slider::new(&mut self.roof_cfg.overhang, 0.0..=40.0)
                                .text("Overhang"),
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
                _ => {}
            }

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

        // Bottom Telemetry & Status Bar
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status_message);
                ui.separator();
                ui.label(format!(
                    "Sel: {} | Gen: {}/{} | Active: {} | Zoom: {:.0}%",
                    self.selection.selected.len(),
                    self.arena.current_generation(),
                    self.arena.max_generation(),
                    self.arena.active_on_level(self.active_level.bit()).count(),
                    self.camera.zoom * 100.0
                ));
            });
        });

        // Dockable Workspace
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
            StudioTab::LayersAndLevels => "Layers & Levels".into(),
            StudioTab::Inspector => "Inspector".into(),
            StudioTab::AssetBrowser => "Assets (FTS5)".into(),
            StudioTab::HistoryAndSnapshots => "History & Snapshots".into(),
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        match tab {
            StudioTab::Viewport => self.draw_viewport(ui),
            StudioTab::LayersAndLevels => self.draw_layers_and_levels(ui),
            StudioTab::Inspector => self.draw_inspector(ui),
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

        // Scroll zoom at cursor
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

        let camera = self.app.camera;
        let to_screen = |world: Vec2| -> Pos2 {
            let s = camera.world_to_screen(world, vp_size);
            Pos2::new(rect.min.x + s.x, rect.min.y + s.y)
        };
        let to_world = |screen: Pos2| -> Vec2 {
            let local = Vec2::new(screen.x - rect.min.x, screen.y - rect.min.y);
            camera.screen_to_world(local, vp_size)
        };

        let zoom = self.app.camera.zoom.max(0.25);
        let hit_tol = 10.0 / zoom;
        let handle_tol = 11.0 / zoom;

        // Primary mouse interaction depending on tool
        if let Some(pos) = response.interact_pointer_pos() {
            let world_pt = to_world(pos);
            let shift = ui.input(|i| i.modifiers.shift);
            let alt = ui.input(|i| i.modifiers.alt);
            match self.app.tool {
                ActiveTool::Select => {
                    self.handle_select_tool(&response, world_pt, shift, hit_tol, handle_tol, zoom);
                }
                ActiveTool::FloorShape => {
                    let pt = if self.app.floor_cfg.snap_to_grid && !alt {
                        snap_to_grid_point(world_pt, self.app.scene.grid.safe_cell_size(), 2)
                    } else {
                        world_pt
                    };
                    match self.app.floor_cfg.shape {
                        FloorShapeKind::Rectangle | FloorShapeKind::Circle => {
                            if response.drag_started_by(egui::PointerButton::Primary) {
                                self.app.floor_drag = Some((pt, pt));
                            } else if response.dragged_by(egui::PointerButton::Primary)
                                && let Some((start, _)) = self.app.floor_drag
                            {
                                self.app.floor_drag = Some((start, pt));
                            } else if response.drag_stopped_by(egui::PointerButton::Primary)
                                && let Some((start, end)) = self.app.floor_drag.take()
                            {
                                let maybe_poly = match self.app.floor_cfg.shape {
                                    FloorShapeKind::Rectangle => make_floor_rect(start, end, shift),
                                    FloorShapeKind::Circle => make_floor_circle(start, end),
                                    FloorShapeKind::Polygon => None,
                                };
                                if let Some(poly) = maybe_poly {
                                    self.app.commit_floor_polygon(poly);
                                }
                            }
                        }
                        FloorShapeKind::Polygon => {
                            if response.double_clicked_by(egui::PointerButton::Primary) {
                                if self.app.floor_poly_pts.len() >= 3 {
                                    let pts = std::mem::take(&mut self.app.floor_poly_pts);
                                    self.app.commit_floor_polygon(Polygon2D::from_exterior(pts));
                                }
                            } else if response.clicked_by(egui::PointerButton::Primary) {
                                // Closing by clicking back onto the first vertex
                                if self.app.floor_poly_pts.len() >= 3
                                    && self.app.floor_poly_pts[0].distance(pt) <= hit_tol * 1.4
                                {
                                    let pts = std::mem::take(&mut self.app.floor_poly_pts);
                                    self.app.commit_floor_polygon(Polygon2D::from_exterior(pts));
                                } else {
                                    self.app.floor_poly_pts.push(pt);
                                    self.app.status_message = format!(
                                        "Floor polygon: {} vertices (click first point, double-click, or Enter to finish)",
                                        self.app.floor_poly_pts.len()
                                    );
                                }
                            }
                        }
                    }
                }
                ActiveTool::DrawWall => {
                    if response.clicked_by(egui::PointerButton::Secondary)
                        && self.app.pending_wall_start.take().is_some()
                    {
                        self.app.status_message = "Finished wall chain".to_string();
                    }
                    match self.app.wall_cfg.mode {
                        WallToolMode::DrawChain => {
                            if response.clicked_by(egui::PointerButton::Primary) {
                                let (snapped, _) = snap_wall_point(
                                    &self.app.arena,
                                    &self.app.scene,
                                    self.app.active_level,
                                    world_pt,
                                    self.app.wall_cfg.snap_endpoints && !alt,
                                    self.app.wall_cfg.snap_grid && !alt,
                                    14.0 / zoom,
                                );
                                if let Some(start) = self.app.pending_wall_start {
                                    let layer = self.app.effective_draw_layer();
                                    let res = insert_wall_with_topology(
                                        &mut self.app.arena,
                                        &self.app.scene,
                                        self.app.active_level,
                                        layer,
                                        (start, snapped),
                                        &self.app.wall_cfg,
                                    );
                                    if !res.resulting_walls.is_empty() {
                                        self.app.selection.selected = res.resulting_walls.clone();
                                        self.app.pending_wall_start =
                                            if shift { None } else { Some(snapped) };
                                        self.app.status_message = format!(
                                            "Wall added (split: {}, merged: {}) — click next point or Esc/Right-Click to end chain",
                                            res.split_existing, res.merged_count
                                        );
                                    }
                                } else {
                                    self.app.pending_wall_start = Some(snapped);
                                    self.app.status_message =
                                        "Wall chain started — click next vertex (Esc or Right-Click to finish)"
                                            .to_string();
                                }
                            }
                        }
                        WallToolMode::SplitSegment => {
                            if response.clicked_by(egui::PointerButton::Primary) {
                                if let Some((id1, id2)) = split_wall_at_point(
                                    &mut self.app.arena,
                                    &self.app.scene,
                                    self.app.active_level,
                                    world_pt,
                                    hit_tol * 1.4,
                                ) {
                                    self.app.selection.selected = vec![id1, id2];
                                    self.app.status_message =
                                        "Split wall segment into 2 clean walls (Ctrl+Z to undo)"
                                            .to_string();
                                } else {
                                    self.app.status_message =
                                        "Click the interior of a wall segment to split it"
                                            .to_string();
                                }
                            }
                        }
                    }
                }
                ActiveTool::Portal => {
                    let snap_radius = 22.0 / zoom;
                    // Drag creates a custom-angle freestanding portal; click snaps to wall or places freestanding
                    if response.drag_started_by(egui::PointerButton::Primary) {
                        self.app.portal_free_drag = Some((world_pt, world_pt));
                    } else if response.dragged_by(egui::PointerButton::Primary)
                        && let Some((start, _)) = self.app.portal_free_drag
                    {
                        self.app.portal_free_drag = Some((start, world_pt));
                    } else if response.drag_stopped_by(egui::PointerButton::Primary)
                        && let Some((start, end)) = self.app.portal_free_drag.take()
                    {
                        if start.distance(end) >= 16.0 {
                            let layer = self.app.effective_draw_layer();
                            let preview = PortalPreview::Freestanding { a: start, b: end };
                            let pid = place_portal_atomic(
                                &mut self.app.arena,
                                self.app.active_level,
                                layer,
                                &preview,
                                self.app.portal_cfg.kind,
                                self.app.portal_cfg.initial_state,
                            );
                            self.app.selection.selected = vec![pid];
                            self.app.status_message =
                                "Placed freestanding portal (Ctrl+Z to undo)".to_string();
                        }
                    } else if response.clicked_by(egui::PointerButton::Primary) {
                        let preview = compute_portal_preview(
                            &self.app.arena,
                            &self.app.scene,
                            self.app.active_level,
                            world_pt,
                            &self.app.portal_cfg,
                            snap_radius,
                        );
                        let snapped = matches!(preview, PortalPreview::Snapped { .. });
                        let layer = self.app.effective_draw_layer();
                        let pid = place_portal_atomic(
                            &mut self.app.arena,
                            self.app.active_level,
                            layer,
                            &preview,
                            self.app.portal_cfg.kind,
                            self.app.portal_cfg.initial_state,
                        );
                        self.app.selection.selected = vec![pid];
                        self.app.status_message = if snapped {
                            format!(
                                "Snapped {:?} onto wall and carved opening (Ctrl+Z to undo)",
                                self.app.portal_cfg.kind
                            )
                        } else {
                            format!(
                                "Placed freestanding {:?} (Ctrl+Z to undo)",
                                self.app.portal_cfg.kind
                            )
                        };
                    }
                }
                ActiveTool::Roof => {
                    let pt = if self.app.roof_cfg.snap_to_grid && !alt {
                        snap_to_grid_point(world_pt, self.app.scene.grid.safe_cell_size(), 2)
                    } else {
                        world_pt
                    };
                    if response.drag_started_by(egui::PointerButton::Primary) {
                        self.app.roof_drag = Some((pt, pt));
                    } else if response.dragged_by(egui::PointerButton::Primary)
                        && let Some((start, _)) = self.app.roof_drag
                    {
                        self.app.roof_drag = Some((start, pt));
                    } else if response.drag_stopped_by(egui::PointerButton::Primary)
                        && let Some((start, end)) = self.app.roof_drag.take()
                        && let Some(roof) = build_roof_entity(start, end, &self.app.roof_cfg)
                    {
                        let layer = self.app.effective_draw_layer();
                        let rid = place_roof_atomic(
                            &mut self.app.arena,
                            self.app.active_level,
                            layer,
                            roof,
                        );
                        self.app.selection.selected = vec![rid];
                        self.app.status_message = format!(
                            "Placed {:?} roof with directional sunlight (Ctrl+Z to undo)",
                            self.app.roof_cfg.style
                        );
                    }
                }
                ActiveTool::PlaceLight => {
                    if response.clicked_by(egui::PointerButton::Primary) {
                        let layer = self.app.effective_draw_layer();
                        let id = self.app.arena.insert(
                            layer,
                            self.app.active_level.bit(),
                            EntityPayload::Light(LightEntity {
                                position: world_pt,
                                bright_radius: 220.0,
                                dim_radius: 420.0,
                                color: ColorRgba::new(1.0, 0.80, 0.45, 1.0),
                                intensity: 0.75,
                                casts_shadows: true,
                            }),
                            true,
                        );
                        self.app.selection.selected = vec![id];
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

        // Evaluate MVCC scene + optional Ghost Level overlay AFTER input mutations for 0-frame lag!
        let eval = evaluate_scene_filtered(
            &self.app.arena,
            self.app.active_level,
            &self.app.scene.layers,
        );
        let ghost = if self.app.show_ghost_level {
            self.app
                .adjacent_ghost_level()
                .map(|gl| evaluate_ghost_level(&self.app.arena, gl, &self.app.scene.layers))
        } else {
            None
        };

        // Paint scene
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(20, 22, 28));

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

        // Dimmed Ghost Adjacent Level Overlay (for multi-level alignment)
        if let Some(g) = &ghost {
            let ghost_fill = Color32::from_rgba_unmultiplied(90, 145, 210, 24);
            let ghost_stroke = Stroke::new(1.5, Color32::from_rgba_unmultiplied(110, 175, 240, 80));
            for fl in &g.floors {
                let tris = triangulate_polygon(&fl.polygon);
                paint_triangles_mesh(&painter, &tris, &to_screen, ghost_fill);
            }
            for &(a, b) in &g.walls {
                painter.line_segment([to_screen(a), to_screen(b)], ghost_stroke);
            }
            for &(a, b) in &g.portals {
                painter.line_segment([to_screen(a), to_screen(b)], ghost_stroke);
            }
            for roof in &g.roofs {
                let pts: Vec<Pos2> = roof.footprint.iter().map(|&p| to_screen(p)).collect();
                painter.add(egui::Shape::closed_line(pts, ghost_stroke));
            }
        }

        // Floors (concave & hole-aware triangulated mesh fill + subtle perimeter edge)
        for (_, opacity, fl) in &eval.floors {
            let c = fl.color;
            let fill = Color32::from_rgba_unmultiplied(
                (c.r * 255.0) as u8,
                (c.g * 255.0) as u8,
                (c.b * 255.0) as u8,
                (c.a * *opacity * 255.0) as u8,
            );
            let tris = triangulate_polygon(&fl.polygon);
            paint_triangles_mesh(&painter, &tris, &to_screen, fill);
            let edge_stroke = Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(180, 185, 200, (*opacity * 65.0) as u8),
            );
            if fl.polygon.exterior.len() >= 3 {
                let ring: Vec<Pos2> = fl.polygon.exterior.iter().map(|&p| to_screen(p)).collect();
                painter.add(egui::Shape::closed_line(ring, edge_stroke));
            }
            for hole in &fl.polygon.holes {
                if hole.len() >= 3 {
                    let ring: Vec<Pos2> = hole.iter().map(|&p| to_screen(p)).collect();
                    painter.add(egui::Shape::closed_line(ring, edge_stroke));
                }
            }
        }

        // Paths
        for (_, opacity, path) in &eval.paths {
            if path.points.len() >= 2 {
                let c = path.color;
                let stroke = Stroke::new(
                    (path.width * self.app.camera.zoom).max(1.5),
                    Color32::from_rgba_unmultiplied(
                        (c.r * 255.0) as u8,
                        (c.g * 255.0) as u8,
                        (c.b * 255.0) as u8,
                        (c.a * *opacity * 255.0) as u8,
                    ),
                );
                let pts: Vec<Pos2> = path.points.iter().map(|&p| to_screen(p)).collect();
                painter.add(egui::Shape::line(pts, stroke));
            }
        }

        // Dynamic Lights (single mesh fan per light -> zero AA miter spikes, smooth radial falloff)
        if self.app.show_lighting {
            for light in &eval.lights {
                if light.polygon.len() >= 3 {
                    let c = light.light.color;
                    let r = (c.r * 255.0) as u8;
                    let g = (c.g * 255.0) as u8;
                    let b = (c.b * 255.0) as u8;
                    let peak_a =
                        (light.light.intensity.clamp(0.1, 1.0) * light.layer_opacity * 95.0) as u8;
                    let center_fill = Color32::from_rgba_unmultiplied(r, g, b, peak_a);
                    let edge_fill = Color32::from_rgba_unmultiplied(r, g, b, peak_a / 4);
                    paint_star_fan_mesh(
                        &painter,
                        light.light.position,
                        &light.polygon,
                        &to_screen,
                        center_fill,
                        edge_fill,
                    );
                    let origin_s = to_screen(light.light.position);
                    painter.circle_filled(origin_s, 6.0, Color32::from_rgb(255, 220, 120));
                }
            }
        }

        // Observer Line-of-Sight polygons (single mesh fan -> zero AA miter spikes)
        if self.app.show_vision {
            for vis in &eval.visions {
                if vis.polygon.len() >= 3 {
                    let fill = Color32::from_rgba_unmultiplied(90, 230, 175, 42);
                    paint_star_fan_mesh(
                        &painter,
                        vis.token.position,
                        &vis.polygon,
                        &to_screen,
                        fill,
                        fill,
                    );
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
            let grid_layer_alpha = self
                .app
                .scene
                .layers
                .iter()
                .find(|l| l.kind == LayerKind::Grid)
                .map_or(0.35, |l| if l.visible { l.opacity } else { 0.0 });
            if grid_layer_alpha > 0.01 {
                let grid_stroke = Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(
                        255,
                        255,
                        255,
                        (grid_layer_alpha * 110.0) as u8,
                    ),
                );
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
        }

        // Walls
        for (_, opacity, a, b) in &eval.walls {
            let stroke = Stroke::new(
                3.0,
                Color32::from_rgba_unmultiplied(235, 185, 95, (*opacity * 255.0) as u8),
            );
            painter.line_segment([to_screen(*a), to_screen(*b)], stroke);
        }

        // Portals / Doors & Windows
        for (_, opacity, portal) in &eval.portals {
            let a = (*opacity * 255.0) as u8;
            let color = match (portal.kind, portal.state) {
                (PortalKind::Window, DoorState::Open) => {
                    Color32::from_rgba_unmultiplied(130, 235, 255, a)
                }
                (PortalKind::Window, _) => Color32::from_rgba_unmultiplied(95, 190, 245, a),
                (PortalKind::Door, DoorState::Open) => {
                    Color32::from_rgba_unmultiplied(80, 215, 130, a)
                }
                (PortalKind::Door, DoorState::Locked) => {
                    Color32::from_rgba_unmultiplied(220, 140, 45, a)
                }
                (PortalKind::Door, DoorState::SecretClosed) => {
                    Color32::from_rgba_unmultiplied(175, 115, 235, a)
                }
                (PortalKind::Door, _) => Color32::from_rgba_unmultiplied(235, 90, 90, a),
            };
            let sa = to_screen(portal.a);
            let sb = to_screen(portal.b);
            painter.line_segment([sa, sb], Stroke::new(5.0, color));
            if portal.kind == PortalKind::Window {
                painter.line_segment(
                    [sa, sb],
                    Stroke::new(1.5, Color32::from_rgba_unmultiplied(235, 250, 255, a)),
                );
            }
            let mid = to_screen((portal.a + portal.b) * 0.5);
            painter.circle_filled(mid, 5.5, color);
        }

        // Architectural Roofs (directional cast shadow + Lambertian sunlit facets + ridges/creases)
        for item in &eval.roofs {
            paint_evaluated_roof(
                &painter,
                &to_screen,
                &item.evaluated,
                item.roof.color,
                item.layer_opacity,
            );
        }

        // Tokens
        for vis in &eval.visions {
            let center = to_screen(vis.token.position);
            let r = (vis.token.radius * self.app.camera.zoom).max(8.0);
            let c = vis.token.color;
            let fill = Color32::from_rgba_unmultiplied(
                (c.r * 255.0) as u8,
                (c.g * 255.0) as u8,
                (c.b * 255.0) as u8,
                (vis.layer_opacity * 255.0) as u8,
            );
            painter.circle_filled(center, r, fill);
            painter.circle_stroke(center, r, Stroke::new(2.0, Color32::WHITE));
            painter.text(
                center + EguiVec2::new(0.0, r + 10.0),
                egui::Align2::CENTER_TOP,
                &vis.token.name,
                egui::FontId::proportional(13.0),
                Color32::WHITE,
            );
        }

        // --- EDITOR OVERLAY PASS (structurally isolated from exports) ---
        self.paint_tool_previews(
            &painter,
            &to_screen,
            &to_world,
            response.hover_pos(),
            ui.input(|i| i.modifiers),
            zoom,
        );
        self.paint_selection_gizmos(&painter, &to_screen, zoom);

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

    fn handle_select_tool(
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
                &self.app.arena,
                &self.app.scene,
                self.app.active_level,
                &self.app.selection.group_stack,
                world_pt,
                hit_tol,
            )
            && let Some(rec) = self.app.arena.get(hit_id).cloned()
        {
            match rec.payload {
                EntityPayload::Group(g) => {
                    self.app.selection.enter_group(hit_id);
                    self.app.status_message = format!("Entered group '{}' (Esc to exit)", g.name);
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
                    let _ = self.app.arena.update(
                        hit_id,
                        rec.layer_id,
                        rec.levels_mask,
                        EntityPayload::Portal(portal),
                        true,
                    );
                    self.app.status_message = format!("Toggled door {:?} -> {label}", hit_id);
                    return;
                }
                _ => {}
            }
        }

        // Drag start: Priority = 1) Single-entity Vertex Handle, 2) Rotate Handle, 3) Corner Scale Handle,
        // 4) Translate existing selection / clicked entity, 5) Marquee Box-Select on empty space
        if response.drag_started_by(egui::PointerButton::Primary) {
            // 1. Check editable vertex handle when exactly 1 non-group entity is selected
            if self.app.selection.selected.len() == 1 {
                let sel_id = self.app.selection.selected[0];
                if let Some(rec) = self.app.arena.get(sel_id).cloned() {
                    let verts = rec.payload.editable_vertices();
                    if let Some((v_idx, _)) = verts
                        .iter()
                        .enumerate()
                        .find(|(_, v)| v.distance(world_pt) <= handle_tol)
                    {
                        self.app.arena.begin_staged_transaction();
                        self.app.selection.drag = Some(ActiveDrag::Vertex {
                            entity_id: sel_id,
                            vertex_index: v_idx,
                            initial: rec,
                        });
                        return;
                    }
                }
            }

            // 2 & 3. Check TransformBox Rotate / Scale handles around active selection
            if let Some(bounds) = selection_bounds(&self.app.arena, &self.app.selection.selected) {
                let rot_pos = rotate_handle_pos(bounds, zoom);
                if world_pt.distance(rot_pos) <= handle_tol * 1.25 {
                    let pivot = bounds.center();
                    let start_angle = (world_pt - pivot).y.atan2((world_pt - pivot).x);
                    let initial = self.snapshot_selected_leaves();
                    if !initial.is_empty() {
                        self.app.arena.begin_staged_transaction();
                        self.app.selection.drag = Some(ActiveDrag::Rotate {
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
                            self.app.arena.begin_staged_transaction();
                            self.app.selection.drag = Some(ActiveDrag::Scale {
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
                &self.app.arena,
                &self.app.scene,
                self.app.active_level,
                &self.app.selection.group_stack,
                world_pt,
                hit_tol,
            );
            let inside_sel = selection_bounds(&self.app.arena, &self.app.selection.selected)
                .is_some_and(|b| b.contains(world_pt));

            if let Some(hit_id) = hit {
                if !self.app.selection.selected.contains(&hit_id) {
                    self.app.selection.select_single(hit_id, shift);
                }
                let initial = self.snapshot_selected_leaves();
                if !initial.is_empty() {
                    self.app.arena.begin_staged_transaction();
                    self.app.selection.drag = Some(ActiveDrag::Translate {
                        start_world: world_pt,
                        initial,
                    });
                    return;
                }
            } else if inside_sel && !self.app.selection.selected.is_empty() {
                let initial = self.snapshot_selected_leaves();
                if !initial.is_empty() {
                    self.app.arena.begin_staged_transaction();
                    self.app.selection.drag = Some(ActiveDrag::Translate {
                        start_world: world_pt,
                        initial,
                    });
                    return;
                }
            } else {
                // 5. Empty canvas -> Marquee Box Select
                self.app.selection.drag = Some(ActiveDrag::BoxSelect {
                    start: world_pt,
                    current: world_pt,
                    additive: shift,
                });
                return;
            }
        }

        // Ongoing drag update (60 FPS live preview inside staged MVCC generation)
        if response.dragged_by(egui::PointerButton::Primary)
            && let Some(drag) = self.app.selection.drag.clone()
        {
            match drag {
                ActiveDrag::BoxSelect {
                    start, additive, ..
                } => {
                    self.app.selection.drag = Some(ActiveDrag::BoxSelect {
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
                        let _ = self.app.arena.stage_update(
                            rec.id,
                            rec.layer_id,
                            rec.levels_mask,
                            payload,
                        );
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
                        let _ = self.app.arena.stage_update(
                            rec.id,
                            rec.layer_id,
                            rec.levels_mask,
                            payload,
                        );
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
                        let _ = self.app.arena.stage_update(
                            rec.id,
                            rec.layer_id,
                            rec.levels_mask,
                            payload,
                        );
                    }
                }
                ActiveDrag::Vertex {
                    entity_id,
                    vertex_index,
                    initial,
                } => {
                    let mut payload = initial.payload.clone();
                    if payload.set_vertex(vertex_index, world_pt) {
                        let _ = self.app.arena.stage_update(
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
            && let Some(drag) = self.app.selection.drag.take()
        {
            match drag {
                ActiveDrag::BoxSelect {
                    start,
                    current,
                    additive,
                } => {
                    let marquee = Aabb2::from_corners(start, current);
                    let hits = box_select_scoped(
                        &self.app.arena,
                        &self.app.scene,
                        self.app.active_level,
                        &self.app.selection.group_stack,
                        marquee,
                    );
                    if additive {
                        for id in hits {
                            if !self.app.selection.selected.contains(&id) {
                                self.app.selection.selected.push(id);
                            }
                        }
                    } else {
                        self.app.selection.selected = hits;
                    }
                    self.app.status_message =
                        format!("Selected {} item(s)", self.app.selection.selected.len());
                }
                ActiveDrag::Translate { .. } => {
                    self.app.status_message = "Moved selection (Ctrl+Z to undo)".to_string();
                }
                ActiveDrag::Scale { .. } => {
                    self.app.status_message = "Scaled selection (Ctrl+Z to undo)".to_string();
                }
                ActiveDrag::Rotate { .. } => {
                    self.app.status_message = "Rotated selection (Ctrl+Z to undo)".to_string();
                }
                ActiveDrag::Vertex { .. } => {
                    self.app.status_message = "Edited vertex (Ctrl+Z to undo)".to_string();
                }
            }
            return;
        }

        // Single click selection
        if response.clicked_by(egui::PointerButton::Primary) {
            if let Some(hit_id) = hit_test_scoped(
                &self.app.arena,
                &self.app.scene,
                self.app.active_level,
                &self.app.selection.group_stack,
                world_pt,
                hit_tol,
            ) {
                self.app.selection.select_single(hit_id, shift);
                if let Some(rec) = self.app.arena.get(hit_id) {
                    self.app.status_message =
                        format!("Selected {} #{:?}", rec.payload.kind_label(), hit_id.0);
                }
            } else if !shift {
                self.app.selection.clear();
            }
        }
    }

    fn snapshot_selected_leaves(&self) -> Vec<VersionedRecord<EntityPayload>> {
        let leaves = expand_leaves(&self.app.arena, &self.app.selection.selected);
        leaves
            .into_iter()
            .filter_map(|id| self.app.arena.get(id).cloned())
            .collect()
    }

    fn paint_selection_gizmos(
        &self,
        painter: &egui::Painter,
        to_screen: &impl Fn(Vec2) -> Pos2,
        zoom: f32,
    ) {
        let cyan = Color32::from_rgb(70, 215, 255);
        let gold = Color32::from_rgb(255, 215, 70);

        // Highlight individual selected items
        for &id in &self.app.selection.selected {
            if let Some(b) = entity_bounds(&self.app.arena, id) {
                let r = Rect::from_two_pos(to_screen(b.min), to_screen(b.max));
                painter.rect_stroke(
                    r.expand(2.0),
                    0.0,
                    Stroke::new(1.2, Color32::from_rgba_unmultiplied(70, 215, 255, 160)),
                    egui::StrokeKind::Outside,
                );
            }
        }

        // Combined TransformBox gizmo
        if let Some(bounds) = selection_bounds(&self.app.arena, &self.app.selection.selected) {
            let box_rect = Rect::from_two_pos(to_screen(bounds.min), to_screen(bounds.max));
            painter.rect_stroke(
                box_rect,
                0.0,
                Stroke::new(1.8, cyan),
                egui::StrokeKind::Outside,
            );

            // 4 corner scale handles
            for corner in ScaleCorner::ALL {
                let p = to_screen(corner.position(bounds));
                let handle = Rect::from_center_size(p, EguiVec2::splat(9.0));
                painter.rect_filled(handle, 1.5, Color32::from_rgb(22, 26, 34));
                painter.rect_stroke(
                    handle,
                    1.5,
                    Stroke::new(1.8, cyan),
                    egui::StrokeKind::Inside,
                );
            }

            // Rotation handle above top center
            let top_mid = to_screen(Vec2::new(bounds.center().x, bounds.min.y));
            let rot_pos = to_screen(rotate_handle_pos(bounds, zoom));
            painter.line_segment([top_mid, rot_pos], Stroke::new(1.5, cyan));
            painter.circle_filled(rot_pos, 5.5, Color32::from_rgb(22, 26, 34));
            painter.circle_stroke(rot_pos, 5.5, Stroke::new(1.8, cyan));

            // Direct vertex handles when exactly 1 leaf entity is selected
            if self.app.selection.selected.len() == 1
                && let Some(rec) = self.app.arena.get(self.app.selection.selected[0])
            {
                for v in rec.payload.editable_vertices() {
                    let sp = to_screen(v);
                    painter.circle_filled(sp, 5.0, gold);
                    painter.circle_stroke(sp, 5.0, Stroke::new(1.5, Color32::BLACK));
                }
            }
        }

        // Marquee selection rectangle
        if let Some(ActiveDrag::BoxSelect { start, current, .. }) = &self.app.selection.drag {
            let r = Rect::from_two_pos(to_screen(*start), to_screen(*current));
            painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(70, 215, 255, 35));
            painter.rect_stroke(r, 0.0, Stroke::new(1.5, cyan), egui::StrokeKind::Inside);
        }
    }

    fn paint_tool_previews(
        &self,
        painter: &egui::Painter,
        to_screen: &impl Fn(Vec2) -> Pos2,
        to_world: &impl Fn(Pos2) -> Vec2,
        hover_pos: Option<Pos2>,
        modifiers: egui::Modifiers,
        zoom: f32,
    ) {
        let shift = modifiers.shift;
        let alt = modifiers.alt;
        let hover_world = hover_pos.map(to_world);
        match self.app.tool {
            ActiveTool::FloorShape => {
                let (fill, stroke_col) = match self.app.floor_cfg.mode {
                    FloorBoolMode::Union => (
                        Color32::from_rgba_unmultiplied(80, 220, 145, 55),
                        Color32::from_rgb(95, 235, 160),
                    ),
                    FloorBoolMode::Subtract => (
                        Color32::from_rgba_unmultiplied(235, 85, 85, 55),
                        Color32::from_rgb(245, 105, 105),
                    ),
                };
                if let Some((start, cur)) = self.app.floor_drag {
                    let preview_poly = match self.app.floor_cfg.shape {
                        FloorShapeKind::Rectangle => make_floor_rect(start, cur, shift),
                        FloorShapeKind::Circle => make_floor_circle(start, cur),
                        FloorShapeKind::Polygon => None,
                    };
                    if let Some(poly) = preview_poly {
                        let tris = triangulate_polygon(&poly);
                        paint_triangles_mesh(painter, &tris, to_screen, fill);
                        let ring: Vec<Pos2> = poly.exterior.iter().map(|&p| to_screen(p)).collect();
                        painter.add(egui::Shape::closed_line(ring, Stroke::new(2.0, stroke_col)));
                    }
                } else if self.app.floor_cfg.shape == FloorShapeKind::Polygon
                    && !self.app.floor_poly_pts.is_empty()
                {
                    let mut pts: Vec<Pos2> = self
                        .app
                        .floor_poly_pts
                        .iter()
                        .map(|&p| to_screen(p))
                        .collect();
                    if let Some(hw) = hover_world {
                        let pt = if self.app.floor_cfg.snap_to_grid && !alt {
                            snap_to_grid_point(hw, self.app.scene.grid.safe_cell_size(), 2)
                        } else {
                            hw
                        };
                        pts.push(to_screen(pt));
                    }
                    painter.add(egui::Shape::line(pts, Stroke::new(2.0, stroke_col)));
                    for &p in &self.app.floor_poly_pts {
                        painter.circle_filled(to_screen(p), 4.5, stroke_col);
                    }
                }
            }
            ActiveTool::DrawWall => {
                if let Some(hw) = hover_world {
                    match self.app.wall_cfg.mode {
                        WallToolMode::DrawChain => {
                            let (snapped, is_ep) = snap_wall_point(
                                &self.app.arena,
                                &self.app.scene,
                                self.app.active_level,
                                hw,
                                self.app.wall_cfg.snap_endpoints && !alt,
                                self.app.wall_cfg.snap_grid && !alt,
                                14.0 / zoom,
                            );
                            let sp = to_screen(snapped);
                            if let Some(start) = self.app.pending_wall_start {
                                painter.line_segment(
                                    [to_screen(start), sp],
                                    Stroke::new(2.5, Color32::from_rgb(255, 220, 110)),
                                );
                            }
                            if is_ep {
                                painter.circle_stroke(
                                    sp,
                                    7.5,
                                    Stroke::new(2.0, Color32::from_rgb(255, 215, 70)),
                                );
                            } else if self.app.wall_cfg.snap_grid && !alt {
                                painter.circle_filled(sp, 3.5, Color32::from_rgb(90, 220, 255));
                            }
                        }
                        WallToolMode::SplitSegment => {
                            let tol = 14.0 / zoom;
                            let mut best: Option<(f32, Vec2)> = None;
                            for rec in self.app.arena.active_on_level(self.app.active_level.bit()) {
                                if !self
                                    .app
                                    .scene
                                    .is_layer_editable(rec.layer_id, self.app.active_level)
                                {
                                    continue;
                                }
                                if let EntityPayload::Wall(w) = &rec.payload {
                                    let len = w.a.distance(w.b);
                                    let proj = project_point_on_segment(hw, w.a, w.b);
                                    if proj.distance <= tol
                                        && proj.t * len >= 6.0
                                        && (1.0 - proj.t) * len >= 6.0
                                        && best.is_none_or(|(bd, _)| proj.distance < bd)
                                    {
                                        best = Some((proj.distance, proj.point));
                                    }
                                }
                            }
                            if let Some((_, pt)) = best {
                                let sp = to_screen(pt);
                                painter.circle_stroke(
                                    sp,
                                    7.0,
                                    Stroke::new(2.0, Color32::from_rgb(255, 110, 90)),
                                );
                                painter.circle_filled(sp, 3.0, Color32::from_rgb(255, 220, 120));
                            }
                        }
                    }
                }
            }
            ActiveTool::Portal => {
                if let Some((a, b)) = self.app.portal_free_drag {
                    painter.line_segment(
                        [to_screen(a), to_screen(b)],
                        Stroke::new(5.0, Color32::from_rgba_unmultiplied(120, 220, 255, 210)),
                    );
                } else if let Some(hw) = hover_world {
                    let preview = compute_portal_preview(
                        &self.app.arena,
                        &self.app.scene,
                        self.app.active_level,
                        hw,
                        &self.app.portal_cfg,
                        22.0 / zoom,
                    );
                    let (pa, pb) = preview.endpoints();
                    let col = match &preview {
                        PortalPreview::Snapped { .. } => {
                            Color32::from_rgba_unmultiplied(95, 240, 165, 220)
                        }
                        PortalPreview::Freestanding { .. } => {
                            Color32::from_rgba_unmultiplied(110, 200, 255, 200)
                        }
                    };
                    painter.line_segment([to_screen(pa), to_screen(pb)], Stroke::new(5.5, col));
                    painter.circle_filled(to_screen((pa + pb) * 0.5), 5.0, col);
                }
            }
            ActiveTool::Roof => {
                if let Some((start, end)) = self.app.roof_drag
                    && let Some(roof) = build_roof_entity(start, end, &self.app.roof_cfg)
                {
                    let eval_roof = evaluate_roof(roof.to_params());
                    paint_evaluated_roof(painter, to_screen, &eval_roof, roof.color, 0.72);
                }
            }
            _ => {}
        }
    }

    fn draw_layers_and_levels(&mut self, ui: &mut egui::Ui) {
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
        });
    }

    fn draw_inspector(&mut self, ui: &mut egui::Ui) {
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
            _ => {}
        }

        if changed {
            let _ = self
                .app
                .arena
                .update(sel_id, new_layer, new_mask, next_payload, true);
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
            ui.label(
                "No packs indexed yet. Use File -> Index Asset Pack Folder to index .cpack / GDPC archive packs without startup lag.",
            );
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

/// Paints a list of 2D world triangles as a single seamless `egui::Mesh` (zero AA miter spikes).
fn paint_triangles_mesh(
    painter: &egui::Painter,
    tris: &[[Vec2; 3]],
    to_screen: &impl Fn(Vec2) -> Pos2,
    fill: Color32,
) {
    if tris.is_empty() {
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve(tris.len() * 3);
    mesh.indices.reserve(tris.len() * 3);
    for tri in tris {
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(to_screen(tri[0]), fill);
        mesh.colored_vertex(to_screen(tri[1]), fill);
        mesh.colored_vertex(to_screen(tri[2]), fill);
        mesh.add_triangle(base, base + 1, base + 2);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Paints a star-shaped visibility or illumination polygon as a single `egui::Mesh` triangle fan
/// with optional radial color falloff and zero AA miter spike artifacts.
fn paint_star_fan_mesh(
    painter: &egui::Painter,
    origin: Vec2,
    ring: &[Vec2],
    to_screen: &impl Fn(Vec2) -> Pos2,
    center_color: Color32,
    edge_color: Color32,
) {
    if ring.len() < 3 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve(ring.len() + 1);
    mesh.indices.reserve(ring.len() * 3);
    mesh.colored_vertex(to_screen(origin), center_color);
    for &p in ring {
        mesh.colored_vertex(to_screen(p), edge_color);
    }
    let n = ring.len() as u32;
    for i in 0..n {
        let next = if i + 1 < n { i + 1 } else { 0 };
        mesh.add_triangle(0, 1 + i, 1 + next);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Paints an evaluated architectural roof (cast directional shadow, sunlit facets, creases, ridges).
fn paint_evaluated_roof(
    painter: &egui::Painter,
    to_screen: &impl Fn(Vec2) -> Pos2,
    roof: &core_geom::EvaluatedRoof,
    base_color: ColorRgba,
    layer_opacity: f32,
) {
    let alpha = layer_opacity.clamp(0.0, 1.0);
    // 1. Directional ground cast shadow
    if roof.shadow_polygon.len() >= 3 {
        let shadow_pts: Vec<Pos2> = roof.shadow_polygon.iter().map(|&p| to_screen(p)).collect();
        painter.add(egui::Shape::convex_polygon(
            shadow_pts,
            Color32::from_rgba_unmultiplied(10, 12, 18, (95.0 * alpha) as u8),
            Stroke::NONE,
        ));
    }

    // 2. Shaded roof facets (base slopes first, projecting dormers on top)
    let facet_edge = Stroke::new(
        1.0,
        Color32::from_rgba_unmultiplied(20, 18, 16, (120.0 * alpha) as u8),
    );
    for facet in &roof.facets {
        if facet.vertices.len() < 3 {
            continue;
        }
        let shaded = shade_roof_color(base_color, facet.light_factor, alpha);
        let fill = Color32::from_rgba_unmultiplied(
            (shaded.r * 255.0) as u8,
            (shaded.g * 255.0) as u8,
            (shaded.b * 255.0) as u8,
            (shaded.a * 255.0) as u8,
        );
        let pts: Vec<Pos2> = facet.vertices.iter().map(|&p| to_screen(p)).collect();
        painter.add(egui::Shape::convex_polygon(pts, fill, facet_edge));
    }

    // 3. Outer eave border
    let eave_pts: Vec<Pos2> = roof.footprint.iter().map(|&p| to_screen(p)).collect();
    painter.add(egui::Shape::closed_line(
        eave_pts,
        Stroke::new(
            2.0,
            Color32::from_rgba_unmultiplied(30, 26, 22, (220.0 * alpha) as u8),
        ),
    ));

    // 4. Hip & valley structural creases
    let crease_stroke = Stroke::new(
        1.6,
        Color32::from_rgba_unmultiplied(245, 225, 195, (145.0 * alpha) as u8),
    );
    for &(a, b) in &roof.crease_lines {
        painter.line_segment([to_screen(a), to_screen(b)], crease_stroke);
    }

    // 5. Highlighted roof ridge crests
    let ridge_stroke = Stroke::new(
        2.6,
        Color32::from_rgba_unmultiplied(255, 240, 210, (225.0 * alpha) as u8),
    );
    for &(a, b) in &roof.ridge_lines {
        painter.line_segment([to_screen(a), to_screen(b)], ridge_stroke);
    }
}
