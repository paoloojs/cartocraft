# CartoCraft

**CartoCraft** is a free, open-source, privacy-first, high-performance **Multi-Scale Cartography Studio & Self-Hosted Virtual Tabletop (VTT)** written from the ground up in **Rust**.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![Rust](https://img.shields.io/badge/Rust-2024%20Edition-orange.svg)](https://www.rust-lang.org/)

---

## What's Included in `v0.1.0` (Tactical Battlemap Suite MVP)

- **Native Desktop Map Editor (`eframe` + `egui_dock` + `wgpu`):** Interactive 2D/2.5D viewport with WebGPU/WebGL2-compatible WGSL shaders for **8-slot height-modulated terrain splatting** and **animated UV water with shoreline foam**.
- **Full Tactical Editing Toolset:**
  - `SelectTool` (`TransformBox` translate/scale/rotate, direct vertex editing, marquee select, hierarchical Grouping / *Enter Group*, Flip H/V, JSON Copy/Paste/Duplicate).
  - Architectural tools: `FloorShapeTool` (exact integer polygon boolean Union/Subtract + auto perimeter walls), `WallTool` (auto-merge & segment splitting), `PortalTool` (angular wall-snapping doors/windows + freestanding), and `RoofTool` (Gable, Hip, Dormer with directional sunlight & cast shadows).
  - Creative tools: `ObjectTool`, `ScatterTool` (Poisson-disc placement), `PathTool` (Chaikin + polar ribbon stroking), `TerrainBrush` (8-slot biomes), `CaveBrush` & `WaterBrush` (Marching Squares + auto-walls), `TextTool` (straight & curved labels), `PlaceLight`, `MeasureRuler`, and non-exportable `TraceImage` blueprint reference.
- **Multi-Level & Composable Layers:** Vertical `Level[]` switcher with Ghost Adjacent Level overlay, Z-ordered layer manager (visibility, lock, opacity, 21 blend modes), live entity Inspector, real-time Line-of-Sight (`ClockwiseSweep`) and dynamic shadows, and O(1) MVCC generational undo/redo + named snapshots.
- **Zero-Wait Asset Browser & Open Formats:** Background SQLite WAL + FTS5 indexer, CC0 procedural starter kit, LRU-budgeted async texture streaming, crash-safe atomic `.cmap` saves, and Universal VTT (`.dd2vtt`) import/export.
- **Export-Safe Streaming `TiledExportRenderer`:** Local `4K`/`8K`/`16K+` streaming PNG (`< 512 MB` peak RAM via `2048×2048` tiles + halo padding), lossless WebP, **Multiplane** (separate transparent PNG per visible layer), **16-bit Heightmap** PNG, and full `.dd2vtt` with embedded rendered PNG — structurally excluding editor gizmos and `TraceImage`.
- **Zero Telemetry & Offline-First:** Zero outbound network calls, zero third-party CDNs, zero accounts, dual-licensed `MIT OR Apache-2.0`.

### Planned Roadmap (Post-`v0.1.0`)
- **Phase 2B:** Overland multi-land SDF coastlines, meandering Catmull-Rom rivers, `TerritoryTool`, 26+ GPU sheet effects, hierarchical *Create Detail Map*, and off-thread procedural generators (`core-procgen`).
- **Phase 3:** Self-hosted VTT server (`apps/cartocraft-server`) and Rust/WASM + Svelte 5 browser client (`apps/cartocraft-web`) opening `.cmap` / `.catlas` natively with 3-channel realtime sync and Fog of War.
- **Phase 4:** Expanded clean-room interchange importers, declarative RPG system engine, sandboxed WASM/Luau/iframe extensions, and opt-in self-hosted WebRTC A/V.

---

## Workspace Layout

```text
cartocraft/
├── crates/
│   ├── core-math/       # Fixed-point i64 coords, 5 grid geometries, 4 distance metrics
│   ├── core-geom/       # Exact 2D polygon booleans, R-Tree, EDT SDF, Marching Squares, LoS, roofs, splines
│   ├── core-schema/     # Unified Atlas/Scene/Level/Layer/Entity/Surface data model
│   ├── core-history/    # O(1) MVCC generational undo arena + dirty-rect raster history + named snapshots
│   ├── core-assets/     # Asynchronous SQLite WAL + FTS5 asset indexer + LRU async texture worker
│   ├── core-format/     # Open .cmap LZ4 codec with atomic saves + Universal VTT (.dd2vtt) bridge
│   └── core-render/     # Scene evaluator, WGSL uniforms & export-safe streaming TiledExportRenderer
├── apps/
│   └── cartocraft/      # Native desktop & WASM-checked Map Editor (eframe + egui_dock + wgpu)
├── shaders/             # Shared WGSL shaders (WebGPU + WebGL2 downlevel compatible)
├── docs/                # Architectural specs (MVCC history, formats, render pipeline)
├── CHANGELOG.md         # Release notes (Keep a Changelog)
└── ROADMAP.md           # Phased implementation roadmap & exit criteria
```

---

## Quick Start

### Prerequisites
- **Rust** (stable, edition 2024) + WASM target: `rustup target add wasm32-unknown-unknown`
- **C/C++ Linker:** MSVC Build Tools (Windows), `build-essential` + X11/Wayland/GTK3 dev headers (Linux), or Xcode CLT (macOS)
- **GPU Drivers:** DirectX 12 / Vulkan (Windows), Vulkan (Linux), or Metal (macOS)

### Build, Verify & Run
```bash
# Format check & strict linting (warnings treated as errors)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# Run all workspace unit, integration, and property tests
cargo test --workspace

# Verify WebAssembly cross-compilation across all workspace crates
cargo check --target wasm32-unknown-unknown --workspace

# Build & launch CartoCraft in release mode
cargo build --release -p cartocraft
cargo run --release -p cartocraft

# Run automated native GPU startup smoke test (renders 3 frames & exits cleanly)
cargo run --release -p cartocraft -- --smoke-test
cargo run --release -p cartocraft -- --smoke-test --max-startup-ms 250
```

---

## Governance & Documentation

- **[CHANGELOG.md](./CHANGELOG.md)** — Release history and verified changes per version.
- **[AGENTS.md](./AGENTS.md)** & **[apps/cartocraft/AGENTS.md](./apps/cartocraft/AGENTS.md)** — Engineering, clean-room IP, privacy, and verification constitution.
- **[CONTRIBUTING.md](./CONTRIBUTING.md)** — Contributor guidelines, clean-room policy, and PR checklist.
- **[ROADMAP.md](./ROADMAP.md)** — Phased milestones from Phase 0 through Phase 4.
- **Architectural Reference Specs (`docs/`):**
  - **[docs/mvcc-history.md](./docs/mvcc-history.md)** — `MvccArena`, staged drags, named snapshots, and `DirtyRectHistory` / `RasterSurfaceHistory`.
  - **[docs/formats-cmap-uvtt.md](./docs/formats-cmap-uvtt.md)** — `.cmap` container layout, atomic save protocol, and `.dd2vtt` interchange.
  - **[docs/render-pipeline.md](./docs/render-pipeline.md)** — `core-render` scene evaluation, WebGL2-safe WGSL shaders, async LRU textures, and streaming `TiledExportRenderer`.

---

## License

Dual-licensed under either of:

- **Apache License, Version 2.0** ([LICENSE-APACHE](./LICENSE-APACHE))
- **MIT License** ([LICENSE-MIT](./LICENSE-MIT))

at your option. Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in CartoCraft shall be dual-licensed as above, without any additional terms or conditions.
