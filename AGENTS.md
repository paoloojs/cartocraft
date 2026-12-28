# AGENTS.md — Engineering, Legal, Privacy & Verification Constitution for AI Agents

> **Binding Status:** This document is the authoritative, non-negotiable operational constitution for **every AI coding agent, autonomous subagent, and automated workflow** operating on the **CartoCraft** repository. If a task instruction conflicts with Section 1 (Clean-Room IP), Section 2 (Privacy & Zero Telemetry), or Section 6 (Security), **STOP immediately and escalate to the human maintainer**.

---

## 1. Absolute Clean-Room Intellectual Property & Copyright Laws

1. **ZERO Code Copying:** NEVER copy, adapt, translate line-by-line, or reproduce source code, shaders, decompiled pseudocode, binary layouts copied verbatim from proprietary headers, or proprietary algorithms from any third-party commercial or closed-source application. Every line of Rust, WGSL, TypeScript, CSS, and SQL in this repository MUST be written clean-room from first principles or standard public computer-science literature (e.g., Delaunay triangulation, Prim's MST, Eggers Euclidean Distance Transform, Barry-Goldman Catmull-Rom splines, Chaikin subdivision, RFC 6902 JSON Patch, MVCC generational indexing).
2. **ZERO Third-Party Trademark & Name Reuse:**
   - NEVER use third-party product names, studio names, proprietary class names, or trademarked terminology in CartoCraft crate names, type names, UI labels, file extensions, or branding.
   - CartoCraft owns and uses exclusively original identifiers: `cartocraft`, `cartocraft-server`, `cartocraft-web`, `.cmap`, `.catlas`, `.cpack`, `.csys`.
   - When implementing optional interoperability bridges for user-owned files, use generic technical module names (e.g., `interchange::uvtt`, `interchange::svg`, `interchange::pck_archive`) and document them strictly as compatibility parsers.
3. **ZERO Proprietary Assets in Git:** NEVER commit third-party copyrighted textures, icons, sprites, fonts, audio, or sample maps. Every bundled asset MUST be explicitly verified as **CC0 1.0**, **MIT**, **Apache-2.0**, or **SIL OFL 1.1** (fonts) and listed in `ASSETS_LICENSE.md`.
4. **Dependency License Gate:** Every Cargo crate and npm package added to the repository MUST use a license compatible with **`MIT OR Apache-2.0`** (allowed: `MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`, `BSL-1.0`, `Unicode-3.0`, `CC0-1.0`). **FORBIDDEN** without explicit human approval: `GPL`, `AGPL`, `LGPL`, `SSPL`, `BSL`, proprietary, or unlicensed dependencies.

---

## 2. Absolute Privacy & Zero-Telemetry Laws

1. **Zero Outbound Network Calls by Default:** Neither `cartocraft` nor `cartocraft-server` nor `cartocraft-web` may initiate ANY outbound HTTP, DNS, telemetry, update-check, analytics, or crash-report request on startup or during normal operation.
2. **Zero Third-Party CDNs:** All fonts, icons, scripts, styles, and WASM modules served by `cartocraft-server` MUST be bundled and served locally from the host binary/filesystem. Never inject `<link>` or `<script>` tags pointing to external origins (e.g., Google Fonts, unpkg, jsDelivr, PostHog, Sentry, Cloudflare Turnstile).
3. **Zero Tracking Cookies or PII Collection:** The VTT server may set ONLY strictly necessary functional authentication cookies (`HttpOnly; SameSite=Lax; Path=/`, plus `Secure` when behind HTTPS/proxy). Never log passwords, session tokens, IP addresses beyond transient operational debug logs (opt-in), or personal user metadata.
4. **Local-First & Self-Hostable:** Every core feature must operate 100% offline or on a user-controlled LAN/tunnel (such as `cloudflared`, Caddy, or Nginx). Paid third-party relay/cloud services may NEVER be a mandatory dependency.

---

## 3. Architecture & Dependency DAG Laws

### 3.1 Strict Crate Dependency Hierarchy (Acyclic — No Exceptions)

```text
Level 0 (Leaf):        core-math
Level 1 (Geometry):    core-geom       -> core-math
Level 2 (Data Model):  core-schema     -> core-math, core-geom
Level 3 (State/IO):    core-history    -> core-schema
                       core-assets     -> core-schema
                       core-format     -> core-schema, core-assets
                       core-dice       -> (standalone)
                       core-procgen    -> core-math, core-geom, core-schema
                       core-net        -> core-schema
                       core-script     -> core-schema
Level 4 (Rendering):   core-render     -> core-math, core-geom, core-schema, core-assets
Level 5 (Apps):        apps/*          -> core-*
```

- **FORBIDDEN:** Reverse dependencies, circular crate links, or importing UI frameworks (`egui`, `eframe`, `axum`, `web-sys`) inside `core-math`, `core-geom`, `core-schema`, `core-history`, `core-format`, `core-dice`, or `core-procgen`.
- **Thin App Shells:** `apps/cartocraft`, `apps/cartocraft-server`, and `apps/cartocraft-web` MUST contain only UI wiring, platform lifecycle, and I/O glue. All domain logic, math, rendering, and persistence rules belong in `crates/core-*` (see `apps/cartocraft/AGENTS.md`).

### 3.2 Cross-Platform & WebAssembly Parity Law
- Every `core-*` crate and `apps/cartocraft` MUST compile cleanly for BOTH native targets (`x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`) AND **`wasm32-unknown-unknown`**.
- Platform-specific code (filesystem, `memmap2`, `rusqlite`, `rayon` thread pools) MUST be cleanly gated with `#[cfg(not(target_arch = "wasm32"))]` behind platform-agnostic traits so WASM builds never break.
- **WebGL2 Downlevel Shader Invariant:** Every WGSL shader in `shaders/` MUST respect `wgpu::Limits::downlevel_webgl2_defaults()` in the baseline rendering path (no mandatory compute shaders without a fragment-shader fallback for WebGL2 browsers).

### 3.3 Zero-Wait Startup & Non-Blocking UI Law
- **NEVER** perform synchronous recursive directory walks, archive scanning, PNG/WebP decoding, or thumbnail generation on the main UI thread during startup.
- Startup MUST open the application window and render the first frame in **`< 250 ms`**.
- All asset pack discovery and indexing MUST run asynchronously via `core-assets` background workers updating an incremental **SQLite WAL + FTS5** catalog, with textures uploaded to the GPU strictly on demand (viewport/browser visible items only) under an explicit LRU memory budget.

---

## 4. Data Integrity, Determinism & Undo/Redo Invariants

1. **Mandatory History Gate:** No tool, generator, or UI action may mutate live map entities or raster masks without going through `core-history` (`MvccArena` for vector entities, `DirtyRectHistory` for raster layers; see `crates/core-history/AGENTS.md`). Every user action — including vertex edits, procedural generation, and bulk transforms — MUST be undoable and redoable deterministically.
2. **Exact Integer Geometry:** All 2D polygon boolean operations (`Union`, `Difference`, `Intersection`, `Xor`) inside `core-geom` MUST execute in fixed-point integer coordinates (`i64`) before converting to `f32` GPU vertex buffers, preventing floating-point self-intersection degeneracies (see `crates/core-geom/AGENTS.md`).
3. **Atomic Persistence:** Every file save on native platforms (`.cmap`, `.catlas`, `.cpack`, preferences, SQLite checkpoints) MUST write to a sibling temporary file, flush via `sync_all()`, and atomically replace the target path. Never truncate or overwrite a user's map file in place.
4. **Export-Safe Rendering:** Editor gizmos (selection boxes, vertex handles, snap guides, light attenuation rings) MUST render in a separate overlay pass that is structurally unreachable from `TiledExportRenderer`, guaranteeing editor widgets can never leak into exported maps.

---

## 5. Rust Safety, Error Handling & Code Quality Laws

1. **Memory Safety:** Every `core-*` crate MUST declare `#![forbid(unsafe_code)]` at its crate root (`lib.rs`). The sole permitted exception is an isolated, minimal `mmap` or FFI adapter module (`#![deny(unsafe_code)]` at crate root with a narrow `#[allow(unsafe_code)]` block accompanied by an explicit `// SAFETY:` proof comment).
2. **Zero Panics in Production Paths:**
   - **FORBIDDEN** in non-test code: `.unwrap()`, `.expect()`, `panic!()`, `todo!()`, `unimplemented!()`, or unchecked slice indexing `slice[i]` where `i` comes from external/user data.
   - Library crates (`core-*`) MUST define structured error enums via `thiserror`.
   - Application entrypoints (`apps/*`) MUST handle errors gracefully with actionable user-facing messages and never crash the editor or server on malformed input files.
3. **Clippy & Formatting Zero-Tolerance:**
   - All code MUST be formatted with `cargo fmt --all`.
   - `cargo clippy --workspace --all-targets -- -D warnings` MUST pass with zero warnings.
   - Do **NOT** suppress warnings with `#[allow(clippy::...)]` unless accompanied by a single-line comment justifying the technical necessity.
4. **Documentation:** Every `pub` module, struct, enum, trait, and function in `core-*` MUST carry `///` rustdoc documentation stating its contract, invariants, and coordinate/unit conventions (e.g., pixels vs. world units vs. grid cells).
5. **Anti-God-File & Modularity Law:**
   - **File Size Budget:** Every `.rs` source file MUST target a soft cap of **400 lines (~15 KB)**, with **500 lines** as the absolute ceiling.
   - **Mechanical CI Enforcement:** `.github/workflows/ci.yml` enforces the 500-line ceiling across all `crates/` and `apps/` `.rs` files; only the temporary `GRANDFATHERED` allowlist is exempted while being incrementally refactored down (never add new files to `GRANDFATHERED`).
   - **Extraction-First Rule:** No agent may add new features to any `.rs` file already exceeding **500 lines** without first extracting a cohesive submodule (or obtaining explicit human maintainer approval).
   - **UI Separation (`apps/*`):** Application shells MUST strictly separate: application state, keyboard/shortcut routing, native I/O dialogs, viewport input handling, viewport painting, and individual dock panels (`layers`, `inspector`, `assets`, `history`) — see `apps/cartocraft/AGENTS.md`.

---

## 6. Security & Self-Hosting Laws (VTT Server, Client & Modding)

1. **Authoritative Server ACL:** The VTT server MUST validate user ownership and permissions on every `DocumentMutation` before persisting, and MUST filter outbound WebSocket `Patch` / `Snapshot` deltas per recipient user (e.g., never leak GM-only layers, hidden tokens, or unrevealed Fog of War polygons to player clients).
2. **Authentication & Reverse Proxy Safety:**
   - Hash local passwords exclusively with **Argon2id** (unique per-user CSPRNG salt).
   - Trust `X-Forwarded-For` / `X-Forwarded-Proto` headers ONLY when `--trust-proxy` is explicitly enabled by the host administrator (e.g., behind `cloudflared` or Nginx).
   - Enforce strict Content-Security-Policy (CSP), `X-Content-Type-Options: nosniff`, and path-traversal canonicalization on all user-uploaded static files (never serve user-uploaded HTML/SVG inline with script execution privileges on the app origin).
3. **Sandboxed Extensions & Scripting:**
   - Native dynamic libraries (`cdylib` / `.dll` / `.so`) are **FORBIDDEN** as third-party plugins.
   - Server/editor compute plugins MUST execute inside a **WASM sandbox** or fuel-limited **Luau/Rhai** runtime with strict CPU instruction and memory caps and explicit capability grants.
   - Browser UI extensions MUST run inside sandboxed `<iframe>` elements communicating strictly over a typed `postMessage` bus with explicit `targetOrigin` verification.
4. **Opt-In WebRTC:** Voice/video WebRTC subsystems MUST default to **disabled** (`enabled = false`) and expose zero listening ports or STUN/TURN traffic unless explicitly enabled and configured by the GM.

---

## 7. Mandatory Agent Operational Protocol

Every AI agent working on this repository MUST follow this exact execution loop:

1. **Read Before Writing:** Always inspect existing module code, `Cargo.toml`, `ROADMAP.md`, this root `AGENTS.md`, any scoped local `AGENTS.md` in the crate or app being edited (`apps/cartocraft/AGENTS.md`, `crates/core-geom/AGENTS.md`, `crates/core-history/AGENTS.md`), and the relevant architectural reference spec in `docs/` (`docs/mvcc-history.md`, `docs/formats-cmap-uvtt.md`, `docs/render-pipeline.md`) before proposing or applying edits. Never guess struct fields, function signatures, or crate versions.
2. **Minimal, Focused Diffs:** Keep changes scoped to the active milestone. Do not perform unrequested sweeping refactors, dependency upgrades, or unrelated formatting changes across untouched files.
3. **Test-Driven Verification & Anti-Regression Law:**
   - **Test Integrity (Zero Weakening):** **FORBIDDEN:** Deleting, weakening, ignoring (`#[ignore]`), or loosening assertions in existing tests to make CI pass. If a test fails, fix the implementation — or escalate to the human maintainer if the specification genuinely changed.
   - Every bug fix MUST include a regression test reproducing the bug before/with the fix.
   - Every new geometry, MVCC history, format parser, or sync protocol feature MUST include deterministic unit tests (and property tests where combinatorial edge cases exist).
   - **Golden & Integration Suite:** Every pure-logic crate (`core-geom`, `core-format`, `core-history`, `core-math`) MUST maintain deterministic integration/golden tests in `tests/` covering edge cases and serialization round-trips.
   - **Behavior-Preserving Refactors:** Structural splits and refactoring tasks MUST be strictly behavior-preserving (zero functional or behavioral changes mixed into structural refactors).
   - **Mandatory Pre-Completion Gate:** Before declaring ANY coding task complete, the agent MUST execute and verify passing output for ALL four commands:
     1. `cargo fmt --all -- --check`
     2. `cargo clippy --workspace --all-targets -- -D warnings`
     3. `cargo test --workspace`
     4. `cargo check --target wasm32-unknown-unknown --workspace`
4. **Epistemic Honesty:**
   - Never claim a command, test, or build passed unless you executed it in the current session after your final edit and observed exit code `0`.
   - Clearly distinguish **verified runtime/test behavior** from **compile-checked or unverified paths** (e.g., manual GPU visual checks on hardware).
5. **Keep Governance Alive:** Whenever a milestone completes or an architectural contract changes, update `ROADMAP.md` and relevant crate `README.md` / rustdoc comments in the same change set.
