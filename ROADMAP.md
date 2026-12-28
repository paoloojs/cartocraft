# CartoCraft Roadmap

This roadmap defines the phased engineering plan for **CartoCraft** — a unified, open-source (`MIT OR Apache-2.0`), privacy-first, Rust-native **Multi-Scale Map Studio & Self-Hosted Virtual Tabletop (VTT)**.

Each phase is organized as a **verifiable vertical slice** with concrete technical exit criteria.

---

## Phase 0 — Governance, Toolchain & Monorepo Foundations *(Completed)*
**Goal:** Establish an airtight, cross-platform Rust monorepo with clear IP, privacy, and quality gates.

- [x] Repository initialization with dual `MIT OR Apache-2.0` licensing.
- [x] Formal governance documentation (`README.md`, `CONTRIBUTING.md`, `ROADMAP.md`, `AGENTS.md`).
- [x] Root Cargo workspace (`resolver = "2"`) with Native (`x86_64`) and WebAssembly (`wasm32-unknown-unknown`) build profiles.
- [x] Cross-platform CI pipeline definition (Windows, Linux, macOS, WASM).

**Exit Criteria:** Clean workspace builds, lints (`clippy -D warnings`), and runs tests on both native host and `wasm32-unknown-unknown`.

---

## Phase 1 — Shared Core & Interactive Vertical Slice *(Completed)*
**Goal:** Deliver a real, 60+ FPS runnable application (`cartocraft`) validating every hard architectural pillar before building the full toolset.

- [x] **`core-math`:** Fixed-point integer geometry helpers, all **5 grid geometries** (`Square`, `HexHorizontal`, `HexVertical`, `Isometric`, `Dimetric`), and **4 distance metrics** (`Chebyshev`, `Alternating510`, `Euclidean`, `Manhattan`).
- [x] **`core-geom`:** Exact integer 2D polygon booleans (`i_overlay`), R-Tree spatial index (`rstar`), **Line of Sight (`ClockwiseSweep`)** with door/elevation/one-way predicates, **Exact Linear-Time Euclidean Distance Transform (EDT)** SDF, Marching Squares, Catmull-Rom & Chaikin splines.
- [x] **`core-schema`:** Unified multi-scale `AtlasDocument` (`.catlas`) and `SceneDocument` (`.cmap`) with vertical `Level[]`, 5 composable layer types (`Land`, `Brush`, `Object`, `Filter`, `Grid`), sheet effect chains, walls/portals/lights, regions/templates, and synced vs. local entity separation.
- [x] **`core-history`:** O(1) **MVCC Generational Arena** (`born_gen`/`del_gen`) for vector entities + **Dirty-Rect Tile History** for large raster masks + unlimited **Named Snapshots**.
- [x] **`core-assets`:** Zero-wait asynchronous asset indexer (**SQLite WAL + FTS5** + background `rayon` worker pool + header-only archive scanner) supporting native `.cpack` and user-owned external archive packs without startup stalls.
- [x] **`core-format`:** Open `.cmap` LZ4 container codec with atomic saves + clean-room **Universal VTT (`.dd2vtt`)** importer/exporter.
- [x] **`core-render`:** `wgpu` + WGSL shaders (WebGPU/WebGL2 downlevel), orthographic camera, real-time scene/visibility evaluator, and streaming **Tiled Export Planner** (`2048×2048` tiles with halo padding).
- [x] **`apps/cartocraft`:** Interactive `eframe` + `egui_dock` + `wgpu` shell opening `.cmap` / `.dd2vtt` maps, live token drag with real-time LoS/door toggling, FTS5 asset browser, and telemetry bar.

**Exit Criteria:**
- Cold startup `< 250 ms`; warm startup `< 200 ms` with 10,000 indexed assets.
- `cargo test --workspace`, `cargo clippy --all-targets -- -D warnings`, and `wasm32-unknown-unknown` check all green.
- Live `.dd2vtt` import renders with accurate walls, interactive doors, and 60+ FPS dynamic lighting.

---

## Phase 2 — CartoCraft MVP (Complete Multi-Scale Map Editor)
**Goal:** Make `cartocraft` a daily-driver mapmaking tool combining tactical battlemap speed with overland/CAD depth.

### 2A — Tactical Battlemap Suite
- [x] **Sprint 2A.1:** `SelectTool` (affine `TransformBox` translate/scale/rotate, direct vertex dragging, marquee box-select, grouping + *Enter Group*, Flip H/V, JSON clipboard Copy/Paste/Duplicate, atomic MVCC undo), full **Composable Layer Manager** (reorder, visibility, lock, opacity, 21 blend modes), **Multi-Level (`Level[]`)** switcher with **Ghost Adjacent Level** overlay, and live entity **Inspector**.
- [x] **Sprint 2A.2:** `FloorShapeTool` (boolean union/subtract with automatic perimeter walls), `WallTool` (auto-merge, segment split), `PortalTool` (angular wall snapping & freestanding), `RoofTool` (gable/hip/dormer with directional sunlight).
- [x] **Sprint 2A.3:** Real `wgpu` viewport pipeline + asynchronous GPU texture cache & thumbnail browser, `ObjectTool`, `ScatterTool` (area/density Poisson-disc placement), `PathTool` (Chaikin + polar stroking), `TerrainBrush` (8-slot height-modulated splatting + biomes), `CaveBrush` & `WaterBrush` (Marching Squares + animated UV water shader), `TextTool` (MSDF & curved typography), `TraceImage`.
- [x] **Sprint 2A.4:** Local GPU `TiledExportRenderer` (`4K`/`8K`/`16K+` PNG/WebP, Multiplane separate layers, 16-bit Heightmap, full `.dd2vtt` with rendered image).

### 2B — Overland, GPU Sheet Effects & Procedural Generators
- Multi-**`LandLayer`** sculpting with real-time GPU SDF coastline styles (7 styles + automatic estuary/delta blending) and **Catmull-Rom meandering rivers** + lakes.
- **`TerritoryTool`** with coastline snapping and Shoelace area readout.
- **26+ GPU Sheet Effects** (21 blend modes, outer/inner glow, lighted bevel, directional & point-light wall shadows, HSBC, 3-channel RGB custom color tinting, texturize, displace, edge fade) + non-destructive **`FilterLayer`** atmospheric overlays.
- **Hierarchical `Create Detail Map`:** crop and link a sub-region of a World Map directly to a Regional or Tactical Battlemap inside `.catlas`.
- **Procedural Generators (`core-procgen`):** Dungeon (Delaunay + Prim MST + room furnishing), Cave (Cellular Automata + OpenSimplex + FloodFill), Overland Continents, and Procedural Streets/Settlements (all executing off-thread with full Undo).
- **Local High-Res Exporters:** Streaming local `16K+` PNG/WebP, **Multiplane** (separate layer PNGs), 16-bit **Heightmap**, and **Universal VTT (`.dd2vtt`)**.

**Exit Criteria:** Full non-destructive editing of both a multi-level battlemap and an 8K overland map with `< 512 MB` peak RAM during 16K tiled export.

---

## Phase 3 — CartoCraft VTT MVP (Self-Hosted Server + Browser Client)
**Goal:** Deliver a lightweight, zero-telemetry, self-hosted VTT that opens `.cmap` / `.catlas` files natively without raster conversion loss.

- **`apps/cartocraft-server`:** Single static Rust binary (`axum` + `tokio` + `SQLite WAL` + optional S3 `object_store`) + official minimal `Dockerfile`. First-class reverse-proxy support (`--trust-proxy`, ready for `cloudflared`, Caddy, Nginx), local Argon2id authentication, and zero external dependencies.
- **3-Channel Realtime Sync (`core-net`):** Dedicated `Scene`, `Party`, and `Connection` WebSocket channels with RFC 6902 / MessagePack patches, logical clocks (`commit`/`discard`/`rebase`), per-user ACL filtering, and 60 FPS ephemeral `Interaction` streams (never hitting the database).
- **`apps/cartocraft-web` (Rust/WASM Canvas + Svelte 5 DOM UI):** Zero-install browser join (desktop + tablet touch), Multi-Level (`Level[]`) vertical vision with 4-channel occlusion mask, unified **Regions & Measured Templates**, boolean Fog of War (`fit`/`trim`/`join`/`overlay`/`cut`), **Dice Engine (`core-dice`)**, rich-text Chat & Journals (TipTap/ProseMirror), Combat Tracker, Card Decks, GM *Player View*, 3-step *Align to Grid*, Audio/Playlists, and Detached Popout Windows.

**Exit Criteria:** 8 concurrent browser players connected through `cloudflared` on a multi-level `.cmap` scene at 60 FPS with `< 80 MB` server RAM and zero outbound third-party network traffic.

---

## Phase 4 — Cross-Ecosystem Interoperability, RPG Systems & Sandboxed Extensions
**Goal:** Enable effortless migration of user-owned assets/maps and empower an open community ecosystem.

- **Clean-Room Interop Importers (`core-format`):** Optional user-side importers for common community map/pack interchange formats (`.dd2vtt`, JSON battlemap/overland schemas, binary CAD/PCK user archives, SVG procedural generators, and standard VTT scene JSON) with automatic KTX2 mipmap conversion.
- **Declarative RPG System Engine:** Data-driven Custom Sheet Builder (TOML/HTML/CSS `@layer`) with isolated multi-sheet support + **1 open-licensed pilot RPG system** (SRD / ORC).
- **Dual Sandboxed Modding (`core-script`):**
  - Sandboxed iframe UI extension SDK (`postMessage` typed bus covering synced items, local items, 60 FPS interactions, custom tools, popovers, and context menus).
  - High-performance **WASM Component Model** plugins + fuel-limited **Luau/Rhai** macros and server hooks.
- **Optional Self-Hosted WebRTC A/V:** Disabled by default; configurable local STUN/TURN/SFU integration with zero mandatory third-party cloud services.
- **Optional Desktop GM Host Wrapper:** Lightweight native wrapper (~20 MB) bundling `cartocraft-server` and a system WebView for one-click local hosting.
