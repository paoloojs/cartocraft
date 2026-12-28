//! Main `eframe` + `egui_dock` application state and interactive 2D viewport.

mod actions;
mod export_dialog;
#[cfg(not(target_arch = "wasm32"))]
mod export_worker;
#[cfg(not(target_arch = "wasm32"))]
mod io_native;
mod panels;
mod shortcuts;
mod textures;
mod top_bar;
mod viewport;

use crate::arch_tools::{
    FloorBoolMode, FloorToolConfig, PortalToolConfig, RoofToolConfig, WallToolConfig,
    apply_floor_boolean_op,
};
use crate::creative_tools::{
    CaveBrushConfig, ObjectToolConfig, PathToolConfig, RasterSurfaceHistory, ScatterToolConfig,
    TerrainBrushConfig, TextToolConfig, WaterBrushConfig,
};
use crate::demo_scene::build_starter_scene;
use crate::selection::SelectionState;
use crate::wgpu_viewport::init_viewport_gpu_resources;
use core_assets::{
    AssetCategory, AssetEntry, AsyncTextureWorker, LruTextureBudget, MemoryAssetCatalog,
    builtin_starter_entries,
};
#[cfg(not(target_arch = "wasm32"))]
use core_assets::{IndexProgress, NativeAssetIndex};
use core_geom::Polygon2D;
use core_history::MvccArena;
use core_render::Camera2D;
use core_schema::{AssetId, EntityPayload, LayerId, LayerKind, LevelId, SceneDocument};
use egui_dock::{DockArea, DockState, Style};
use export_dialog::ExportDialogState;
use glam::Vec2;
use panels::StudioTabViewer;
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex};

/// Active editor interaction tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActiveTool {
    Select,
    FloorShape,
    DrawWall,
    Portal,
    Roof,
    Object,
    Scatter,
    Path,
    TerrainBrush,
    CaveBrush,
    WaterBrush,
    Text,
    PlaceLight,
    MeasureRuler,
}

/// Dockable workspace panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StudioTab {
    Viewport,
    LayersAndLevels,
    Inspector,
    AssetBrowser,
    HistoryAndSnapshots,
}

/// Root CartoCraft application state.
pub struct CartoCraftApp {
    pub(crate) dock_state: DockState<StudioTab>,
    pub(crate) scene: SceneDocument,
    pub(crate) arena: MvccArena<EntityPayload>,
    pub(crate) active_level: LevelId,
    pub(crate) active_layer: LayerId,
    pub(crate) show_ghost_level: bool,
    pub(crate) camera: Camera2D,
    pub(crate) camera_initialized: bool,
    pub(crate) tool: ActiveTool,
    pub(crate) selection: SelectionState,
    pub(crate) show_grid: bool,
    pub(crate) show_lighting: bool,
    pub(crate) show_vision: bool,
    pub(crate) floor_cfg: FloorToolConfig,
    pub(crate) wall_cfg: WallToolConfig,
    pub(crate) portal_cfg: PortalToolConfig,
    pub(crate) roof_cfg: RoofToolConfig,
    pub(crate) object_cfg: ObjectToolConfig,
    pub(crate) scatter_cfg: ScatterToolConfig,
    pub(crate) path_cfg: PathToolConfig,
    pub(crate) terrain_cfg: TerrainBrushConfig,
    pub(crate) cave_cfg: CaveBrushConfig,
    pub(crate) water_cfg: WaterBrushConfig,
    pub(crate) text_cfg: TextToolConfig,
    pub(crate) floor_drag: Option<(Vec2, Vec2)>,
    pub(crate) floor_poly_pts: Vec<Vec2>,
    pub(crate) path_draft_pts: Vec<Vec2>,
    pub(crate) pending_wall_start: Option<Vec2>,
    pub(crate) portal_free_drag: Option<(Vec2, Vec2)>,
    pub(crate) roof_drag: Option<(Vec2, Vec2)>,
    pub(crate) ruler_points: Option<(Vec2, Vec2)>,
    pub(crate) terrain_stroke_before: Option<(Vec<u8>, Vec<u8>)>,
    pub(crate) water_stroke_before: Option<Vec<u8>>,
    pub(crate) cave_stroke_before: Option<Vec<u8>>,
    pub(crate) raster_history: RasterSurfaceHistory,
    pub(crate) gpu_pipeline_ready: bool,
    pub(crate) last_uploaded_terrain_rev: u64,
    pub(crate) last_uploaded_water_rev: u64,
    pub(crate) frame_index: u64,
    pub(crate) tex_worker: AsyncTextureWorker,
    pub(crate) tex_budget: LruTextureBudget,
    pub(crate) gpu_textures: HashMap<AssetId, egui::TextureHandle>,
    pub(crate) trace_tex: Option<egui::TextureHandle>,
    pub(crate) new_layer_name: String,
    pub(crate) new_layer_kind: LayerKind,
    pub(crate) new_level_name: String,
    pub(crate) status_message: String,
    pub(crate) snapshot_name_buf: String,
    pub(crate) asset_search_query: String,
    pub(crate) asset_category_filter: Option<AssetCategory>,
    pub(crate) asset_results: Vec<AssetEntry>,
    pub(crate) memory_catalog: MemoryAssetCatalog,
    pub(crate) background_tex: Option<egui::TextureHandle>,
    pub(crate) export_dialog: ExportDialogState,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) export_gpu: Option<(eframe::wgpu::Device, eframe::wgpu::Queue)>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) native_index: Option<NativeAssetIndex>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) index_progress: Arc<Mutex<IndexProgress>>,
}

impl CartoCraftApp {
    /// Initializes CartoCraft with zero blocking disk I/O (`< 200 ms` boot).
    #[must_use]
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let gpu_pipeline_ready = init_viewport_gpu_resources(cc);
        #[cfg(not(target_arch = "wasm32"))]
        let export_gpu = cc
            .wgpu_render_state
            .as_ref()
            .map(|rs| (rs.device.clone(), rs.queue.clone()));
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

        let mut memory_catalog = MemoryAssetCatalog::new();
        for entry in builtin_starter_entries() {
            memory_catalog.push(entry);
        }
        let initial_results = memory_catalog.search("", 100);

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
            object_cfg: ObjectToolConfig::default(),
            scatter_cfg: ScatterToolConfig::default(),
            path_cfg: PathToolConfig::default(),
            terrain_cfg: TerrainBrushConfig::default(),
            cave_cfg: CaveBrushConfig::default(),
            water_cfg: WaterBrushConfig::default(),
            text_cfg: TextToolConfig::default(),
            floor_drag: None,
            floor_poly_pts: Vec::new(),
            path_draft_pts: Vec::new(),
            pending_wall_start: None,
            portal_free_drag: None,
            roof_drag: None,
            ruler_points: None,
            terrain_stroke_before: None,
            water_stroke_before: None,
            cave_stroke_before: None,
            raster_history: RasterSurfaceHistory::default(),
            gpu_pipeline_ready,
            last_uploaded_terrain_rev: 0,
            last_uploaded_water_rev: 0,
            frame_index: 0,
            tex_worker: AsyncTextureWorker::new(),
            tex_budget: LruTextureBudget::new(64 * 1024 * 1024),
            gpu_textures: HashMap::new(),
            trace_tex: None,
            new_layer_name: "New Layer".to_string(),
            new_layer_kind: LayerKind::Object,
            new_level_name: "New Level".to_string(),
            status_message:
                "Ready — wgpu 8-slot terrain & animated water active; use F/W/P/R/O/S/A/T/C/B/X tools"
                    .to_string(),
            snapshot_name_buf: "Checkpoint 1".to_string(),
            asset_search_query: String::new(),
            asset_category_filter: None,
            asset_results: initial_results,
            memory_catalog,
            background_tex: None,
            export_dialog: ExportDialogState::default(),
            #[cfg(not(target_arch = "wasm32"))]
            export_gpu,
            #[cfg(not(target_arch = "wasm32"))]
            native_index,
            #[cfg(not(target_arch = "wasm32"))]
            index_progress: Arc::new(Mutex::new(IndexProgress::default())),
        }
    }

    pub(crate) fn adjacent_ghost_level(&self) -> Option<LevelId> {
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

    pub(crate) fn effective_draw_layer(&self) -> LayerId {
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

    pub(crate) fn effective_floor_layer(&self) -> LayerId {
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

    pub(crate) fn clear_tool_drafts(&mut self) {
        self.floor_drag = None;
        self.floor_poly_pts.clear();
        self.path_draft_pts.clear();
        self.pending_wall_start = None;
        self.portal_free_drag = None;
        self.roof_drag = None;
    }

    pub(crate) fn commit_floor_polygon(&mut self, poly: Polygon2D) {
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

    pub(crate) fn refresh_asset_search(&mut self) {
        let base: Vec<AssetEntry> = self
            .memory_catalog
            .search(&self.asset_search_query, 100)
            .into_iter()
            .filter(|e| {
                self.asset_category_filter
                    .is_none_or(|cat| e.category == cat)
            })
            .collect();

        #[cfg(not(target_arch = "wasm32"))]
        let results = {
            let mut combined = base;
            if let Some(idx) = &self.native_index
                && let Ok(hits) =
                    idx.search(&self.asset_search_query, self.asset_category_filter, 100)
            {
                combined.extend(hits);
            }
            combined
        };
        #[cfg(target_arch = "wasm32")]
        let results = base;

        self.asset_results = results;
    }
}

impl eframe::App for CartoCraftApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.pump_async_texture_uploads(&ctx);
        if self.tex_worker.pending_count() > 0 {
            ctx.request_repaint();
        }
        // Keep animated UV water shader smoothly running when water exists on the map
        if self
            .scene
            .water
            .as_ref()
            .is_some_and(|w| w.field.values.iter().any(|&v| v >= 0.45))
        {
            ctx.request_repaint();
        }
        self.handle_shortcuts(&ctx);
        self.selection.prune_stale(&self.arena, self.active_level);

        // Top Menu & Multi-Level Toolbar
        self.draw_top_bar(ui, &ctx);
        self.draw_export_modal(&ctx);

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
