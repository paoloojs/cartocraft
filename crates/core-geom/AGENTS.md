# AGENTS.md — `crates/core-geom` Local Rules

> Scoped supplement to root `AGENTS.md`. All root constitutional laws remain binding.

## 1. Crate Boundary & Safety
- `core-geom` is a **Level 1 pure-geometry library** depending ONLY on `core-math` and pure math/geometry crates (`glam`, `i_overlay`, `rstar`, `serde`).
- **FORBIDDEN:** `#![forbid(unsafe_code)]` at crate root; zero UI (`egui`, `wgpu`), filesystem, threading, or network imports.
- Every `pub` item MUST carry `///` rustdoc stating invariants and units (world pixels vs. normalized scalars).
- Respect the **400-line soft cap / 500-line hard ceiling** per `.rs` file.

## 2. Exact Integer Geometry & Numerical Robustness
- **Mandatory Fixed-Point Booleans:** All 2D polygon set operations (`Union`, `Difference`, `Intersection`, `Xor`) MUST quantize coordinates through `core_math::FixedPoint2` (`i64`) and execute via `i_overlay` before converting back to `Vec2`. Never implement float-only polygon boolean clipping.
- **Intersection Precision:** Segment-segment intersection determinants MUST evaluate in `f64` to avoid catastrophic cancellation on long walls or near-collinear edges.
- **Zero Panics on Degenerates:** Empty rings, `< 3` vertices, zero-length segments, self-touching bridges, and near-zero areas MUST return empty results or clean fallbacks — never panic, divide by zero, or infinite-loop.

## 3. Determinism & Cross-Platform Parity
- Every algorithm (triangulation, LoS sweep, EDT SDF, Marching Squares, Bridson Poisson-disc, Chaikin/Catmull-Rom, roof facets) MUST produce bit-stable or epsilon-identical results across Windows, Linux, macOS, and `wasm32-unknown-unknown`.
- Use `DeterministicRng` (seeded SplitMix64) for stochastic sampling — NEVER read OS entropy or system clocks.
- Use `f32::total_cmp` when sorting floating-point angles/coordinates; never `.partial_cmp(...).unwrap()`.

## 4. Golden & Regression Testing
- Maintain deterministic integration/golden tests in `crates/core-geom/tests/` covering:
  - Concave & multi-hole boolean round-trips + triangulation area conservation.
  - Line-of-Sight occlusion, open/closed doors, and vertical level bitmask isolation.
  - Collinear wall merging, X/T-junction splitting, and angular portal snapping.
  - Marching Squares contour extraction, Poisson-disc min-spacing, and Gable/Hip/Dormer directional shading.
- **FORBIDDEN:** Weakening tolerances, deleting, or `#[ignore]`-ing existing assertions to force green CI.
