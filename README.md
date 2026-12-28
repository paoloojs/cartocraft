# CartoCraft

**CartoCraft** is a free, open-source, privacy-first, high-performance **Multi-Scale Cartography Studio & Self-Hosted Virtual Tabletop (VTT)** written from the ground up in **Rust**.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![Rust](https://img.shields.io/badge/Rust-2024%20Edition-orange.svg)](https://www.rust-lang.org/)

---

## Core Principles

1. **Extreme Performance & Instant Startup:** Built in pure Rust with **`wgpu`** (Vulkan, DirectX 12, Metal, WebGPU, and WebGL2). Asset libraries containing tens of thousands of sprites and textures are indexed asynchronously in background threads via memory-mapped readers (`memmap2`), an incremental **SQLite FTS5** catalog, and on-demand GPU texture streaming — ensuring `< 200 ms` cold startup even with massive user libraries.
2. **100% Free & Open Source (`MIT OR Apache-2.0`):** Every core library, shader, format specification (`.cmap`, `.catlas`, `.cpack`), editor tool, and VTT server/client is permanently free with zero paywalls, zero subscription gates, and zero feature lock-in.
3. **Absolute Privacy & Zero Telemetry:** CartoCraft performs **zero outbound network connections by default**. No analytics, no tracking cookies, no crash telemetry, no external font CDNs, and no mandatory cloud accounts.
4. **Self-Hosted First:** The VTT server compiles to a single lightweight binary (plus an official Docker image) designed to run seamlessly behind local reverse proxies or tunnels (such as `cloudflared`, Caddy, or Nginx) with zero paid relay services required.
5. **Clean-Room Original Engineering:** CartoCraft is a 100% original clean-room codebase. No source code, shaders, proprietary assets, or trademarks from any third-party product are copied or bundled. Interoperability bridges read user-owned files strictly through independent parsers of open/interchange formats.

---

## Architecture Overview

CartoCraft is organized as a single Cargo monorepo uniting two distinct, natively interoperable applications over a shared pure-Rust core:

- **`cartocraft` (Map Editor — Desktop Native + Web/WASM):** Combines the vector precision, multi-layer compositing, and non-destructive GPU sheet effects of professional CAD cartography with an intuitive, modern workflow for both **tactical battlemaps** (walls, portals, multi-level floors, lighting, caves, water) and **overland/regional maps** (multi-land SDF coastlines, meandering Catmull-Rom rivers, biomes, territories, curved typography, hierarchical *Detail Map* links).
- **`cartocraft-server` & `cartocraft-web` (Virtual Tabletop — Self-Hosted Server + Browser Client):** Directly opens native `.cmap` / `.catlas` files with zero raster flattening loss. Players join from any browser (including tablets) with zero installation: the `wgpu` Rust/WASM canvas handles rendering, dynamic lighting, Line of Sight, and Fog of War at 60+ FPS, while an accessible lightweight DOM UI handles character sheets, rich-text chat/journals, combat tracking, card decks, and sandboxed extensions.

```text
cartocraft/
├── crates/
│   ├── core-math/       # Fixed-point i64 coords, 5 grid geometries, 4 distance metrics
│   ├── core-geom/       # Exact 2D polygon booleans, Delaunay, R-Tree, Eggers EDT SDF, LoS sweep, splines
│   ├── core-schema/     # Unified Atlas/Scene/Level/Layer/Entity data model & ACL definitions
│   ├── core-history/    # O(1) MVCC generational undo arena + dirty-rect raster history + named snapshots
│   ├── core-assets/     # Asynchronous memmap2 + SQLite FTS5 asset indexer + LRU thumbnail cache
│   ├── core-format/     # Open .cmap/.catlas/.cpack codecs + Universal VTT (.dd2vtt) interchange bridge
│   └── core-render/     # Unified wgpu + WGSL 2D/2.5D renderer, deferred lighting & tiled 16K+ exporter
├── apps/
│   └── cartocraft/      # Native desktop & Web/WASM Map Editor (eframe + egui_dock + wgpu)
├── shaders/             # Shared WGSL shaders (WebGPU + WebGL2 downlevel compatible)
├── AGENTS.md            # Strict engineering & compliance constitution for AI coding agents
├── CONTRIBUTING.md      # Contributor guidelines, IP/clean-room policy & code standards
└── ROADMAP.md           # Phased implementation roadmap & milestone exit criteria
```

---

## Quick Start (Development)

### Prerequisites
- **Rust** (stable, edition 2024): `rustup target add wasm32-unknown-unknown`
- **C/C++ Linker:** MSVC Build Tools (Windows), `build-essential` (Linux), or Xcode CLT (macOS)
- **GPU Drivers:** DirectX 12 / Vulkan (Windows), Vulkan (Linux), or Metal (macOS)

### Build, Test & Run
```bash
# Run all workspace unit & property tests
cargo test --workspace

# Run strict linting (warnings treated as errors)
cargo clippy --workspace --all-targets -- -D warnings

# Verify WebAssembly cross-compilation of core crates & map editor
cargo check --target wasm32-unknown-unknown --workspace

# Launch CartoCraft (Vertical Slice)
cargo run -p cartocraft --release
```

---

## Governance & Documentation

- **[AGENTS.md](./AGENTS.md)** — Mandatory technical, legal, privacy, and verification constitution for all AI agents working on this repository.
- **[CONTRIBUTING.md](./CONTRIBUTING.md)** — How to contribute, clean-room IP requirements, PR checklist, and coding conventions.
- **[ROADMAP.md](./ROADMAP.md)** — Detailed phased roadmap from Phase 0/1 Vertical Slice through full Map Editor & VTT ecosystem parity.
- **Architectural Reference Specs (`docs/`):**
  - **[docs/mvcc-history.md](./docs/mvcc-history.md)** — `MvccArena` generational transactions, staged drags, named snapshots, and `DirtyRectHistory` / `RasterSurfaceHistory` LZ4 brush undo (including `CaveBrush` Marching Squares wall re-sync).
  - **[docs/formats-cmap-uvtt.md](./docs/formats-cmap-uvtt.md)** — `.cmap` container layout, versioning, atomic save protocol, and `.dd2vtt` (Universal VTT) interchange mapping & limitations.
  - **[docs/render-pipeline.md](./docs/render-pipeline.md)** — `core-render` scene evaluation, WebGL2-safe WGSL shaders, `ViewportGpuCallback` revision-tracked uploads, `AsyncTextureWorker` + `LruTextureBudget` streaming, and export-safe isolation.

---

## License

Dual-licensed under either of:

- **Apache License, Version 2.0** ([LICENSE-APACHE](./LICENSE-APACHE))
- **MIT License** ([LICENSE-MIT](./LICENSE-MIT))

at your option. Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in CartoCraft shall be dual-licensed as above, without any additional terms or conditions.
