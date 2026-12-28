# Rendering Pipeline, Async Textures & Export Isolation

CartoCraft splits rendering cleanly across pure-Rust scene evaluation (`crates/core-render`), downlevel-compatible WGSL shaders (`shaders/`), and the thin `egui_wgpu` viewport host (`apps/cartocraft/src/wgpu_viewport.rs` + `apps/cartocraft/src/app/viewport/`).

---

## 1. Scene Evaluation & `wgpu` Viewport Pipeline

### Frame Order (`apps/cartocraft/src/app/viewport/mod.rs`)
Every viewport frame executes in strict deterministic order so pointer edits reflect with **0-frame latency**:
1. **Camera & Input:** Fit bounds on first frame (`Camera2D::fit_bounds`), handle scroll zoom (`zoom_at`) and middle/right pan, then dispatch primary pointer input (`handle_tool_pointer_input`) to mutate `MvccArena` or raster surfaces.
2. **Scene Evaluation (`crates/core-render/src/scene_eval.rs`):**
   - `evaluate_scene_filtered(&arena, active_level, &scene.layers)` filters `arena.active_on_level(level.bit())` by layer `visible && (levels_mask & level_bit) != 0`, sorts by `(layer_z, entity_id)`, bulk-loads wall + portal segments into `WallSpatialIndex` (`rstar`), computes shadow-clipped `EvaluatedLight` and `EvaluatedVision` polygons via `compute_visibility_polygon`, and evaluates roofs via `evaluate_roof`.
   - When `show_ghost_level` is enabled, `evaluate_ghost_level` extracts dimmed reference floors, walls, portals, and roofs from the adjacent vertical level while keeping Line-of-Sight strictly isolated.
3. **Real `wgpu` GPU Pass (`app/viewport/gpu_pass.rs` + `wgpu_viewport.rs`):**
   - `init_viewport_gpu_resources(cc)` registers persistent `ViewportGpuResources` in `eframe::egui_wgpu::CallbackResources` at startup (`< 5 ms`, placeholder `2×2` `Rgba8Unorm` textures).
   - Each frame, `paint_gpu_viewport_pass` builds `TerrainSplatUniform::from_scene` and `WaterAnimatedUniform::from_scene` (both `#[repr(C)]` `Pod + Zeroable`, verified 16-byte aligned for WebGL2) and submits one `egui_wgpu::Callback::new_paint_callback(rect, ViewportGpuCallback { ... })`.
   - **Revision-Tracked Uploads:** `TerrainUploadPayload` (packed `weights_a` + `weights_b`) and `WaterUploadPayload` (`field.to_r8_bytes()` expanded to RGBA8 for WebGL2 compatibility) are cloned and uploaded ONLY when `splat.revision != last_uploaded_terrain_rev` or `water.revision != last_uploaded_water_rev`. In `CallbackTrait::prepare`, textures and bind groups are recreated only when `(width, height)` changes; `CallbackTrait::paint` issues fullscreen quad draws (`draw(0..6, 0..1)`) with `BlendState::ALPHA_BLENDING`.
4. **Vector / Mesh Scene Pass (`app/viewport/paint_scene.rs`):**
   - Renders background texture, `CaveBrush` Marching Squares contours, ghost level, triangulated floors, Chaikin polar paths, rotated textured stamps, star-fan light & LoS meshes, grid, walls, portals, sunlit roofs, curved labels, `TraceImage` overlay, and tokens.
5. **Editor Overlay Pass (`app/viewport/paint_overlays.rs` & `paint_previews.rs`):**
   - Renders cursor/drag tool previews, selection bounds, `TransformBox` corner/rotate/vertex handles, marquee rectangle, and active ruler measurement.

### WGSL Shaders & WebGL2 Downlevel Invariants (`shaders/`)
All six WGSL shaders are embedded via `include_str!` in `crates/core-render/src/lib.rs` and obey `wgpu::Limits::downlevel_webgl2_defaults()` (zero mandatory compute shaders or storage buffers; 16-byte aligned uniform structs; `Rgba8Unorm` textures):

| Shader File | Constant (`core_render`) | Status / Role |
| --- | --- | --- |
| `shaders/terrain_splat_2d.wgsl` | `TERRAIN_SPLAT_2D_WGSL` | Live in `ViewportGpuCallback`: 8-slot height-modulated splatting (`2 × RGBA8` weight textures + `TerrainSplatUniform`) |
| `shaders/water_animated_2d.wgsl` | `WATER_ANIMATED_2D_WGSL` | Live in `ViewportGpuCallback`: Marching Squares scalar field clip, dual-scrolling UV caustics, depth absorption, shoreline foam (`WaterAnimatedUniform`) |
| `shaders/flat_color_2d.wgsl` | `FLAT_COLOR_2D_WGSL` | Shared 2D colored geometry shader (`RenderVertex2D` + `CameraUniform`) |
| `shaders/deferred_light_2d.wgsl` | `DEFERRED_LIGHT_2D_WGSL` | Radial 2D illumination & shadow-polygon falloff |
| `shaders/coastline_sdf.wgsl` | `COASTLINE_SDF_WGSL` | O(1) Eggers EDT SDF coastline outline & concentric water ripples |
| `shaders/msdf_text_2d.wgsl` | `MSDF_TEXT_2D_WGSL` | Multi-channel SDF crisp typography (`median3` + `fwidth`) |

---

## 2. Async Texture Streaming & Zero-Wait Startup (`crates/core-assets/src/tex_cache.rs`)

Startup never walks asset directories or decodes images on the main UI thread (`AGENTS.md` Section 3.3):
- **`AsyncTextureWorker`:** Spawns one background thread (`"cartocraft-tex-decode"`) over `std::sync::mpsc` on native targets (and uses the same API with lazy on-demand synthesis on `wasm32-unknown-unknown`). Deduplicates pending jobs via `in_flight: HashSet<AssetId>`.
- **On-Demand Request (`app/textures.rs` -> `ensure_asset_texture`):**
  - Cache hit in `gpu_textures`: calls `tex_budget.touch(id, frame_index)` and returns `Some(handle.id())`.
  - Cache miss: resolves archive `(source_path, byte_offset, byte_size)` from `NativeAssetIndex` (or built-in procedural fallback) and enqueues `TextureDecodeRequest` (`thumbnail_max_dim: Some(64)` in Asset Browser, `None` for viewport stamps).
- **Per-Frame Bounded Upload (`pump_async_texture_uploads`):**
  - Calls `tex_worker.drain_ready(8)` (capped at 8 textures/frame to prevent frame spikes), uploads via `ctx.load_texture(..., TextureOptions::LINEAR)`, registers byte size in `LruTextureBudget` (64 MiB default cap in `CartoCraftApp::new`), and removes all returned evicted `AssetId`s from `gpu_textures`.
  - Requests repaint while `tex_worker.pending_count() > 0` so thumbnails pop in smoothly without polling loops.

---

## 3. Export-Safe Streaming Tiled Renderer (`crates/core-render/src/tiled_export/`)

- **Tiled Export Planner (`plan_tiled_export`):** Partitions arbitrary `(total_width, total_height)` exports (`Native`, `4K`, `8K`, `16K+`, or custom px/grid) into bounded `ExportTile` slices (`tile_size.max(256)` + `halo_px` border padding, default `2048px + 64px` halo) with exact `dst_rect`, `render_rect`, and `crop_offset` so tile boundaries stitch seamlessly without seams or oversized GPU textures.
- **Bounded-Memory Band Streaming (`< 512 MB` at 16K):**
  - `TiledExportRenderer` renders one tile-row band at a time into a single reusable padded tile buffer (`2176 × 2176 × 4` ≈ `18.9 MB` RGBA8) and a single tile-row strip (`16_384 × 2048 × 4` = `128 MB` RGBA8, or `64 MB` for 16-bit heightmap), streaming scanlines directly into `png::StreamWriter` (`encode.rs`). Total peak RAM for 16K PNG / Multiplane / 16-bit Heightmap stays ~`150 MB`.
  - Lossless **WebP** exports run through the same bounded tile pipeline and enforce explicit WebP dimension (`<= 16_383 px`) and assembly RAM caps (`ExportError::WebpLimitExceeded`, guiding users to streaming PNG at 16K+).
  - **Multiplane** streams one transparent RGBA8 PNG per visible layer active on the target `LevelId`, skipping hidden layers.
  - **16-bit Heightmap** streams big-endian `L16` grayscale PNG bands derived deterministically from terrain splat elevation, water bathymetry depression, cave relief, floor plinths, and pitched architectural roofs.
- **Pluggable Surface Backend (`SurfaceTileBackend`):**
  - `SoftwareSurfaceBackend` (`crates/core-render/src/tiled_export/raster_scene.rs`) evaluates world-space terrain splatting and animated water deterministically on CPU for headless CI tests, WASM builds, and fallback.
  - `WgpuTileSurfaceBackend` (`apps/cartocraft/src/export_gpu/`) executes `terrain_splat_2d.wgsl` and `water_animated_2d.wgsl` on native `wgpu` using a single reusable offscreen `Rgba8Unorm` tile texture and staging readback buffer on a background export worker thread (`apps/cartocraft/src/app/export_worker.rs`).
- **Crash-Safe Atomic Writes:** All native export outputs (`PNG`, `WebP`, `Multiplane`, `16-bit Heightmap`, and `.dd2vtt` with embedded rendered PNG via `core_format::save_uvtt_atomic`) stream to a sibling `.tmp` file, flush via `sync_all()`, and atomically `rename` into place.
- **Structural Gizmo Isolation (`AGENTS.md` Section 4.4):**
  - `TiledExportRenderer` consumes only `SceneDocument` + `EvaluatedScene` from `core-render` — it has **zero dependency** on `apps/cartocraft/src/app/viewport/paint_overlays.rs` or `paint_previews.rs`. Selection boxes, `TransformBox` handles, tool previews, and ruler overlays are structurally unreachable from export paths.
  - **`TraceImageDoc` Exclusion:** `SceneDocument::trace_image` is strictly an editor reference overlay rendered only in the interactive viewport (`paint_scene.rs`) and is never read by `TiledExportRenderer` or `.dd2vtt` exports.
