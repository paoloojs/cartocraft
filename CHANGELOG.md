# Changelog

All notable changes to **CartoCraft** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-12-28

First public MVP release of **CartoCraft** — **Tactical Battlemap Suite MVP** with native desktop (`wgpu`) execution, WebAssembly compilation parity across core crates, zero-telemetry local persistence, and streaming high-resolution export.

### Added

#### Phase 0 — Governance, Toolchain & Monorepo Foundations
- Dual-licensed (`MIT OR Apache-2.0`) clean-room Rust 2024 workspace with strict acyclic crate DAG (`core-math`, `core-geom`, `core-schema`, `core-history`, `core-assets`, `core-format`, `core-render`, `apps/cartocraft`).
- Governance constitution (`AGENTS.md`, scoped `apps/cartocraft/AGENTS.md`, `CONTRIBUTING.md`, `ROADMAP.md`) and architectural specifications under `docs/`.
- Cross-platform GitHub Actions CI (`windows-latest`, `ubuntu-latest`, `macos-latest`) enforcing formatting, `clippy -D warnings`, workspace tests, `wasm32-unknown-unknown` parity, and the Anti-God-File (`<= 500` lines) size check.

#### Phase 1 — Shared Core & Interactive Vertical Slice
- **`core-math`:** Fixed-point integer coordinate helpers, all 5 grid geometries (`Square`, `HexHorizontal`, `HexVertical`, `Isometric`, `Dimetric`), and 4 distance metrics (`Chebyshev`, `Alternating510`, `Euclidean`, `Manhattan`).
- **`core-geom`:** Exact fixed-point 2D polygon booleans (`i_overlay`), R*-Tree spatial index (`rstar`), `ClockwiseSweep` Line-of-Sight with door/elevation/one-way predicates, exact linear-time Euclidean Distance Transform (EDT) SDF, Marching Squares contour extraction, Catmull-Rom & Chaikin splines, and parametric roof facet evaluation.
- **`core-schema`:** Multi-level `SceneDocument` (`.cmap`) and `AtlasDocument` (`.catlas`) models with vertical `Level[]`, composable Z-ordered layers, 21 blend modes, sheet effect descriptors, and synced/local entity separation.
- **`core-history`:** O(1) MVCC generational undo/redo arena (`born_gen`/`del_gen`), dirty-rect LZ4 raster tile history (`DirtyRectHistory`), and unlimited named snapshots.
- **`core-assets`:** Zero-wait asynchronous SQLite WAL + FTS5 asset indexer with background `rayon` archive scanning, CC0 procedural starter stamp kit, and LRU-budgeted off-thread texture/thumbnail decoding (`AsyncTextureWorker`).
- **`core-format`:** Open `.cmap` LZ4 container codec with crash-safe atomic saves (`temp file -> sync_all() -> rename`) and clean-room Universal VTT (`.dd2vtt`) importer/exporter.
- **`core-render` & `apps/cartocraft`:** Interactive `eframe` + `egui_dock` + `wgpu` desktop editor opening `.cmap` and `.dd2vtt` maps with live token dragging, real-time Line-of-Sight & dynamic lighting, FTS5 asset browser, and telemetry bar.

#### Phase 2A — Tactical Battlemap Suite MVP (Sprints 2A.1–2A.4)
- **Sprint 2A.1 (Selection, Layers, Levels & Inspector):** `SelectTool` with affine `TransformBox` (translate/scale/rotate), direct vertex dragging, marquee box-select, hierarchical grouping + *Enter Group* breadcrumb navigation, Flip H/V, JSON clipboard Copy/Paste/Duplicate, full composable Layer Manager, Multi-Level switcher with Ghost Adjacent Level overlay, and live entity Inspector.
- **Sprint 2A.2 (Architectural Suite):** `FloorShapeTool` (boolean union/subtract with automatic perimeter walls), `WallTool` (collinear auto-merge and crossing segment split), `PortalTool` (angular wall snapping with wall carving & freestanding doors/windows), and `RoofTool` (Gable, Hip, Dormer roofs with directional Lambertian sunlight shading and cast shadows).
- **Sprint 2A.3 (GPU Viewport & Creative Suite):** Live `egui_wgpu` viewport pipeline (`shaders/terrain_splat_2d.wgsl` 8-slot height-modulated splatting + `shaders/water_animated_2d.wgsl` animated UV water & foam), `ObjectTool`, `ScatterTool` (Poisson-disc placement), `PathTool` (Chaikin + polar ribbon stroking), `TerrainBrush` (8-slot biome splatting), `CaveBrush` & `WaterBrush` (Marching Squares + auto-walls), `TextTool` (straight & curved arc typography), non-exportable `TraceImage` blueprint overlay, and `egui::Mesh` rendering for artifact-free floors, lights, and LoS fans.
- **Sprint 2A.4 (Streaming Tiled Export & Embedded `.dd2vtt`):**
  - Export-safe `TiledExportRenderer` (`2048×2048` tiles + configurable halo padding) streaming tile-row bands directly into PNG encoders with `< 512 MB` peak RAM at `16K`, structurally excluding editor gizmos and `TraceImageDoc`.
  - Support for composite `PNG` (`Native`, `4K`, `8K`, `16K`, custom px/grid), lossless `WebP` (with dimension & RAM cap guards), **Multiplane** (separate transparent PNGs per visible layer), **16-bit Grayscale Heightmap** PNGs (terrain, water bathymetry, caves, floors, and pitched roofs), and full **Universal VTT (`.dd2vtt`)** export with embedded base64 rendered PNG and scaled `pixels_per_grid`.
  - Native Export modal (`File -> Export...` / top-bar `Export...`), background worker thread with live tile progress, crash-safe atomic writes, and offscreen `wgpu` surface tile acceleration (`WgpuTileSurfaceBackend`).

#### CLI & Verification Tooling
- Native `--smoke-test` CLI flag (with optional `--max-startup-ms <MS>`) launching `eframe`/`wgpu`, rendering 3 complete frames, printing structured `SMOKE_TEST` startup telemetry to `stdout`/`stderr`, and closing cleanly with deterministic exit codes.
- Multi-platform GitHub Release workflow (`.github/workflows/release.yml`) for Linux, Windows, and macOS release archives on `v*` tags.
