# Map File Formats: `.cmap` & Universal VTT (`.dd2vtt`)

All serialization and interchange codecs live in `crates/core-format` (`#![forbid(unsafe_code)]`, WASM-compatible with native filesystem helpers gated behind `#[cfg(not(target_arch = "wasm32"))]`).

---

## 1. Native `.cmap` Container (`crates/core-format/src/cmap.rs`)

### Binary Layout
A `.cmap` file is a flat, self-contained container:

```text
[ 8 bytes: CMAP_MAGIC = b"CMAP0001" ]
[ N bytes: lz4_flex::block::compress_prepend_size(serde_json::to_vec(&SceneDocument)) ]
```

- **Magic Header:** `CMAP_MAGIC: &[u8; 8] = b"CMAP0001"`. `decode_cmap` rejects buffers shorter than 8 bytes or with a mismatched header with `FormatError::InvalidMagic`.
- **Schema Versioning:** `SceneDocument::schema_version` is stamped with `core_schema::SCHEMA_VERSION` (currently `1`). Additive optional fields (`terrain`, `water`, `cave`, `trace_image`) carry `#[serde(default)]` for backward-compatible loading.
- **Transient GPU Revisions:** `TerrainSplatMap::revision`, `WaterSurfaceDoc::revision`, and `CaveSurfaceDoc::revision` use `#[serde(skip, default = "default_revision")]` (defaulting to `1` on load) so freshly decoded maps always trigger initial GPU texture upload.
- **Error Handling (`FormatError`):** `InvalidMagic`, `Decompress(String)`, `Json(serde_json::Error)`, `Base64(base64::DecodeError)`, `Io(std::io::Error)`.

### `SceneDocument` Payload (`crates/core-schema/src/atlas/scene.rs`)
Key fields persisted inside `.cmap`:
- Metadata: `schema_version`, `id: SceneId`, `name`, `scale_mode: ScaleMode` (`Tactical` | `Overland`), `dimensions: (u32, u32)`.
- Spatial grid: `grid: GridSpec` (5 `GridKind`s, 4 `DistanceMetric`s, `cell_size`, `offset`, `units_per_cell`).
- Structure: `levels: Vec<LevelDoc>`, `layers: Vec<LayerDoc>` (Z-ordered bottom-to-top with `SheetEffect` chains), `entities: Vec<(EntityId, LayerId, u64, EntityPayload)>`.
- Surfaces & references: `background_image_png: Option<Vec<u8>>`, `terrain: Option<TerrainSplatMap>`, `water: Option<WaterSurfaceDoc>`, `cave: Option<CaveSurfaceDoc>`, `trace_image: Option<TraceImageDoc>`.
- In `apps/cartocraft/src/app/io_native.rs`, `export_current_scene_doc()` snapshots `self.arena.active()` into `doc.entities` before calling `save_cmap_atomic`.

### Atomic Save Protocol (`save_cmap_atomic`)
Native saves NEVER truncate or overwrite the target `.cmap` in place (`AGENTS.md` Section 4.3):
1. Encode full payload in memory via `encode_cmap(scene)?`.
2. Resolve sibling temp path: `parent.join(format!(".{file_name}.tmp"))`.
3. Create temp file, `write_all(&bytes)?`, and flush to durable storage via `tmp.sync_all()?` before closing handle.
4. Atomically replace target via `std::fs::rename(&tmp_path, path)?`.

---

## 2. Universal VTT Interchange (`.dd2vtt`) (`crates/core-format/src/uvtt.rs`)

Clean-room JSON v0.3 importer (`import_uvtt_json`) and exporter (`export_uvtt_json`) for cross-VTT interoperability.

### Field Mapping

| `.dd2vtt` Field | Direction | `SceneDocument` Mapping |
| --- | --- | --- |
| `resolution.pixels_per_grid` | Both | `grid.cell_size` (clamped `>= 1.0` on import; `grid.safe_cell_size()` on export) |
| `resolution.map_size` | Both | `dimensions = ((map_size * ppg).round())` <-> `(dimensions / ppg)` |
| `resolution.map_origin` | Import | Subtracted from all point coords before scaling by `ppg`; exported as `(0.0, 0.0)` |
| `image` (base64) | Both | `background_image_png: Option<Vec<u8>>` via `base64::engine::general_purpose::STANDARD` |
| `environment.ambient_light` | Both | `levels[0].ambient_light` parsed/formatted as 8-hex `AARRGGBB` (6-hex `RRGGBB` accepted on import) |
| `line_of_sight` + `objects_line_of_sight` | Import | Each polyline chain split via `.windows(2)` into opaque bidirectional `WallEntity` segments on `LayerId(3)`, `levels_mask = 1` |
| `EntityPayload::Wall` | Export | Emitted as 2-point segments in `line_of_sight` (divided by `ppg`) |
| `portals[]` | Both | `bounds[0..2]` <-> `PortalEntity { a, b, state, freestanding, kind: PortalKind::Door }`; `closed = !matches!(state, DoorState::Open)` |
| `lights[]` | Both | `position` (`* ppg`), `dim_radius = range.max(0.1) * ppg`, `bright_radius = dim_radius * 0.55`, `color` (`AARRGGBB`), `intensity` (`0.0..=4.0`), `casts_shadows = shadows` |

### Known Limitations & Lossy Boundaries
- **Grid Geometry:** `.dd2vtt` assumes a square grid; `import_uvtt_json` always sets `GridKind::Square`, `units_per_cell = 5.0`, `DistanceMetric::Chebyshev`, `offset = Vec2::ZERO`.
- **Single Level / Single Layer:** `.dd2vtt` has no multi-level or composable layer concept. All imported entities land on `LevelId(0)` (`levels_mask = 1`) and `LayerId(3)` (Object layer). On export, all walls/portals/lights across `scene.entities` are flattened into one `.dd2vtt` plane.
- **Entity Coverage:** Only `Wall`, `Portal`, and `Light` entities serialize into `.dd2vtt`. Floors, roofs, stamps, paths, labels, tokens, terrain splats, water/cave fields, sheet effects, and `TraceImageDoc` are omitted (use `.cmap` for lossless persistence).
- **Portal Metadata:** `PortalKind::Window`, `DoorState::Locked`, and `DoorState::SecretClosed` collapse to `closed: true` in `.dd2vtt` and re-import as `PortalKind::Door` + `DoorState::Closed`.
- **Light Bright Radius:** `.dd2vtt` stores a single `range` (mapped to `dim_radius`); `bright_radius` is reconstructed as `dim_radius * 0.55` on import.
- **Background Rendering:** `export_uvtt_json` encodes `scene.background_image_png` as-is; `export_uvtt_json_with_image` and `save_uvtt_atomic` embed the rendered PNG produced by `TiledExportRenderer` (with optional scaled `pixels_per_grid_override` matching the exported image resolution).
