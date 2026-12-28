# AGENTS.md — `apps/cartocraft` Local Rules

> Scoped supplement to root `AGENTS.md`. All root constitutional laws remain binding.

## 1. Thin Shell Rule
- `apps/cartocraft` is a **Level 5 UI shell** (`eframe` + `egui_dock` + `wgpu`).
- Keep ALL computational geometry, schema rules, MVCC/raster history, asset indexing, format codecs, and GPU uniform math in `crates/core-*`.
- Tool modules here (`selection`, `arch_tools`, `creative_tools`) may orchestrate `MvccArena` / `DirtyRectHistory` transactions and call `core-*`, never re-implement core algorithms.

## 2. Module Layout & Size Ceiling
- Respect the root **400-line soft cap / 500-line hard ceiling** per `.rs` file.
- Do NOT add new features to any file exceeding 500 lines without first extracting a cohesive submodule (or obtaining explicit human approval).
- Separate UI responsibilities cleanly into dedicated modules:
  - `app.rs` — root `CartoCraftApp` state, dock wiring, and frame lifecycle.
  - `shortcuts.rs` — keyboard shortcut dispatch & tool hotkeys.
  - `io_dialogs.rs` — native `rfd` open/save/export/pack/trace dialogs (`#[cfg(not(target_arch = "wasm32"))]`).
  - `viewport/input.rs` — pointer/drag/click routing per active tool.
  - `viewport/paint.rs` — scene rendering, overlay gizmos, and tool previews.
  - `panels/{layers,inspector,assets,history}.rs` — individual dock tabs.
  - `wgpu_viewport.rs` — real `egui_wgpu::CallbackTrait` pipelines & GPU uploads.

## 3. UI & Rendering Separation
- **Export-Safe Overlays:** Selection boxes, vertex handles, snap reticles, tool previews, and `TraceImage` MUST render strictly in the editor overlay pass and remain unreachable from export renderers.
- **Mesh Integrity:** Render triangulated floors, polar paths, and light/LoS fans via `egui::Mesh` (never per-triangle `egui::Shape::convex_polygon`, which causes AA miter spikes on acute rays).
- **WebGL2 Parity:** Every `wgpu` pipeline in `wgpu_viewport.rs` MUST stay within `wgpu::Limits::downlevel_webgl2_defaults()` (uniforms + `Rgba8Unorm` 2D textures; no mandatory compute shaders).

## 4. Non-Blocking Main Thread & WASM Parity
- **Zero Blocking I/O:** Never scan directories, parse archives, or decode PNG/WebP on the UI thread during startup (`< 250 ms` first frame). Dispatch all asset/thumbnail decodes through `AsyncTextureWorker` under `LruTextureBudget`.
- **Mandatory History Gate:** Every canvas or Inspector mutation MUST flow through `MvccArena` or `RasterSurfaceHistory` so Undo/Redo is deterministic.
- **WASM Gate:** Gate native-only APIs (`rfd`, `std::fs`, `NativeAssetIndex`) with `#[cfg(not(target_arch = "wasm32"))]` and verify `cargo check --target wasm32-unknown-unknown --workspace`.
- **Native CLI Smoke Test:** Verify startup latency, `eframe`/`wgpu` pipeline initialization, and clean self-closing execution via:
  ```bash
  cargo run -p cartocraft -- --smoke-test
  cargo run -p cartocraft -- --smoke-test --max-startup-ms 250
  ```
