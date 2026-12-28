# AGENTS.md — `crates/core-history` Local Rules

> Scoped supplement to root `AGENTS.md`. All root constitutional laws remain binding.

## 1. Crate Boundary & Safety
- `core-history` is a **Level 3 pure-state library** depending ONLY on `core-schema` and pure compression/error crates (`lz4_flex`, `serde`, `thiserror`).
- **FORBIDDEN:** `#![forbid(unsafe_code)]` at crate root; zero UI, filesystem, async runtime, or network dependencies; 100% `wasm32-unknown-unknown` compatible.
- Respect the **400-line soft cap / 500-line hard ceiling** per `.rs` file and document every `pub` API with `///` rustdoc.

## 2. MVCC Generational Invariants (`MvccArena`)
- Every versioned entity record is immutable over its half-open generation interval `[born_gen, del_gen)`, using `GenId::MAX` for currently live records.
- `undo()` and `redo()` MUST execute in **O(1)** time by adjusting `cur_gen` without cloning the scene.
- Starting any new generation while `cur_gen < max_gen` MUST cleanly prune orphaned future records (`born_gen > cur_gen`) and revive records deleted only in the discarded redo branch (`del_gen > cur_gen -> GenId::MAX`).
- Multi-entity edits MUST run inside `arena.transaction(|tx| ...)` under one generation, automatically rolling back `cur_gen`/`max_gen` if zero mutations occurred.

## 3. Staged 60 FPS Transactions
- Interactive pointer drags (translate, scale, rotate, vertex edit) MUST use `begin_staged_transaction()` -> repeated `stage_update(...)` -> keep on release or `cancel_staged_transaction()` on Esc/abort.
- Repeated `stage_update` calls in the same generation MUST update the staged record in place so a 60 FPS drag commits as **exactly one** undo step.
- `cancel_staged_transaction()` MUST restore `cur_gen - 1` cleanly with zero leaked records or dangling `del_gen` markers.

## 4. Snapshots & Raster History (`DirtyRectHistory`)
- Named snapshots MUST capture cloned active records so restoring a snapshot survives future redo-branch truncation and is itself undoable.
- `DirtyRectHistory` MUST store only changed `256×256` tiles compressed with LZ4 under an explicit `max_bytes` cap, evicting oldest deltas first without corrupting remaining strokes.

## 5. Testing & Anti-Regression
- Maintain deterministic integration/golden and property tests in `crates/core-history/tests/` verifying MVCC equivalence against a naive reference model, staged-drag commit/cancel invariants, snapshot durability, and LZ4 raster round-trips.
- **FORBIDDEN:** Deleting, weakening, or ignoring existing tests/assertions to make CI pass.
