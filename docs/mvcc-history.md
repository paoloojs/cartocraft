# MVCC Vector & LZ4 Raster History Architecture

CartoCraft enforces a **Mandatory History Gate** (`AGENTS.md` Section 4.1): no tool, generator, or UI action may mutate live vector entities or raster masks outside the deterministic history engines.

---

## 1. Vector History (`crates/core-history/src/mvcc.rs`)

### Data Model
`MvccArena<T>` (instantiated as `MvccArena<EntityPayload>` in `CartoCraftApp`) stores append-only immutable versions in `records: Vec<VersionedRecord<T>>` with monotonic generation counters `cur_gen: GenId`, `max_gen: GenId`, and `next_id: u64`:

```rust
pub struct VersionedRecord<T> {
    pub id: EntityId,      // Stable logical entity ID
    pub layer_id: LayerId, // Owning compositing layer
    pub levels_mask: u64,  // Bitmask of vertical LevelId(0..63) membership
    pub born_gen: GenId,   // Inclusive creation generation
    pub del_gen: GenId,    // Exclusive deletion/replacement generation (GenId::MAX while live)
    pub payload: T,
}
```

- **Visibility Predicate (`is_alive_at`):** A record is live at `generation` iff `born_gen <= generation && generation < del_gen`.
- **O(1) Undo / Redo:** `undo()` decrements `cur_gen` (`cur_gen > 0`); `redo()` increments `cur_gen` (`cur_gen < max_gen`). No entity payloads are cloned or replayed.
- **Branch Pruning (`advance_generation`):** Whenever a new mutation occurs while `cur_gen < max_gen`, records with `born_gen > cur_gen` are dropped and records with `del_gen > cur_gen` (except `GenId::MAX`) are revived back to `GenId::MAX` before advancing `cur_gen = max_gen = cur_gen + 1`.
- **Level Filtering:** `active()` iterates all live records at `cur_gen`; `active_on_level(level_bit)` additionally requires `(levels_mask & level_bit) != 0`.

### Atomic Transactions vs. Staged Interactive Drags
1. **Discrete / Multi-Entity Mutations -> `arena.transaction(|tx: &mut MvccTx<'_, T>| ...)`**
   - Opens one generation via `advance_generation()`.
   - Supports `tx.insert`, `tx.update`, `tx.delete`, and `tx.get` within `new_gen`.
   - **No-op rollback invariant:** If `tx.mutated == false` when the closure returns, `cur_gen` and `max_gen` roll back automatically so empty transactions never create blank undo steps.
   - Used by all one-shot tools (`place_stamp_atomic`, `scatter_stamps_atomic`, `place_path_atomic`, `place_label_atomic`, `apply_floor_boolean_op`, `insert_wall_with_topology`, `place_portal_atomic`, `place_roof_atomic`, `sync_cave_marching_squares_walls`, group/ungroup/paste/delete).
2. **Continuous 60 FPS Drags -> Staged Transactions**
   - **On drag start** (`response.drag_started_by(Primary)` in `apps/cartocraft/src/app/viewport/input_select.rs`): snapshot initial leaf records via `snapshot_selected_leaves()`, then call `arena.begin_staged_transaction()` (advances `cur_gen` once).
   - **On every drag frame** (`response.dragged_by(Primary)`): call `arena.stage_update(id, layer_id, levels_mask, payload)`.
     - First call for `id` in `cur_gen` closes the prior version (`prev.del_gen = cur_gen`) and appends a new record (`born_gen = cur_gen`, `del_gen = GenId::MAX`).
     - Subsequent calls for `id` in the same `cur_gen` overwrite that staged record in place — 60 FPS live preview with **zero extra generations**.
   - **On drag end** (`response.drag_stopped_by(Primary)`): clear `selection.drag` (`take()`). The staged generation stays committed as a single `Ctrl+Z` undo step.
   - **On Escape cancel** (`apps/cartocraft/src/app/shortcuts.rs`): if `selection.drag` is a staged drag (any `ActiveDrag` variant other than `BoxSelect`), call `arena.cancel_staged_transaction()`, which prunes `born_gen > cur_gen - 1`, revives `del_gen > cur_gen - 1`, and resets `cur_gen = max_gen = cur_gen - 1`.

**Rule:** Never call `arena.update(..., new_tx: true)` inside a per-frame drag handler — that floods the undo stack with 60 steps/sec. Always pair `begin_staged_transaction()` on drag start with `stage_update(...)` during drag and `cancel_staged_transaction()` on `Escape`.

### Named Snapshots
- `create_snapshot(name)` freezes `Vec<VersionedRecord<T>>` of all currently active records into `NamedSnapshot<T>`, surviving future redo-branch truncation.
- `restore_snapshot(name)` advances a **new** generation, closes all records live at `prev_gen`, and inserts the frozen records with `born_gen = new_gen`, `del_gen = GenId::MAX` — making snapshot restoration itself undoable.

---

## 2. Raster History (`DirtyRectHistory` & `RasterSurfaceHistory`)

### Core Engine (`crates/core-history/src/raster.rs`)
- `DirtyRectHistory` stores a bounded-memory `VecDeque<RasterDelta>` (`undo_stack`) + `Vec<RasterDelta>` (`redo_stack`), enforcing `max_bytes` (minimum `1 MiB`) by evicting oldest undo entries while keeping at least 1 entry.
- `TILE_SIZE = 256` (`256×256` RGBA8 = `256 KiB` uncompressed).
- `push_stroke(label, &[(TileCoord, before, after)])`: skips unchanged tiles (`before == after`), compresses both `before` and `after` via `lz4_flex::block::compress_prepend_size`, clears `redo_stack`, and tracks exact `compressed_bytes()`.
- `undo()` / `redo()` decompress and return `Result<Option<RestoredTiles>, RasterHistoryError>` (`Vec<(TileCoord, Vec<u8>)>`).

### App Surface Wrapper (`apps/cartocraft/src/creative_tools/raster_history.rs`)
`RasterSurfaceHistory` wraps `DirtyRectHistory::new(32 * 1024 * 1024)` and multiplexes the three scene raster surfaces by `TileCoord { tx, ty: 0 }`:

| `tx` | Surface Buffer | Push Method | Revision Field Bumped on Undo/Redo |
| --- | --- | --- | --- |
| `0` | `TerrainSplatMap::weights_a` (slots `0..4`) | `push_terrain` | `terrain.revision` |
| `1` | `TerrainSplatMap::weights_b` (slots `4..8`) | `push_terrain` | `terrain.revision` |
| `2` | `WaterSurfaceDoc::field.to_r8_bytes()` | `push_water` | `water.revision` |
| `3` | `CaveSurfaceDoc::field.to_r8_bytes()` | `push_cave` | `cave.revision` |

### Brush Stroke Capture Protocol (`apps/cartocraft/src/app/viewport/input_brushes.rs`)
Each brush tool tracks an optional pre-stroke buffer on `CartoCraftApp`:
- `terrain_stroke_before: Option<(Vec<u8>, Vec<u8>)>`
- `water_stroke_before: Option<Vec<u8>>`
- `cave_stroke_before: Option<Vec<u8>>`

Lifecycle per pointer interaction:
1. **`drag_started_by(Primary)`:** Snapshot pre-stroke bytes into `*_stroke_before`.
2. **`dragged_by(Primary)` or single `clicked_by(Primary)`:** Mutate the surface (`paint_disc`). If `*_stroke_before` is `None` (a single click without drag), capture `single_before` immediately prior to `paint_disc` and push one delta right away.
3. **`drag_stopped_by(Primary)`:** Take `*_stroke_before` and call `raster_history.push_terrain` / `push_water` / `push_cave`, recording the entire drag as a single LZ4 delta.
4. **GPU Sync:** Both `paint_disc` and `apply_restored_tiles` increment `revision` (`saturating_add(1)`), triggering lazy GPU texture re-upload on the next frame.

### Critical `CaveBrush` Invariant
`CaveBrush` generates Line-of-Sight wall entities in `MvccArena` tagged with `WallEntity::generated_by_floor == Some(CAVE_WALL_OWNER_ID)` (`EntityId(u64::MAX - 1)`).
- **On every cave brush mutation AND whenever a `CaveBrush` raster stroke is undone or redone**, the caller MUST invoke `sync_cave_marching_squares_walls(&mut arena, active_level, wall_layer, cave)` (as done in `app/viewport/input_brushes.rs` and `app/top_bar/tool_options_creative.rs`).
- Failure to re-sync leaves stale Marching Squares LoS/light walls desynchronized from the restored `CaveSurfaceDoc::field`.
- Note: `RasterSurfaceHistory` is currently separate from `MvccArena` (triggered via the brush tool's `Undo Brush` / `Redo Brush` buttons rather than `Ctrl+Z`).
