//! Deterministic integration tests for `TiledExportRenderer`:
//! 1. Seamless multi-tile stitching matches single-pass reference pixel-for-pixel.
//! 2. Editor-only `TraceImageDoc` never leaks into exported pixels.
//! 3. Multiplane export emits one transparent PNG per visible layer and skips hidden layers.
//! 4. 16-bit Heightmap outputs valid 16-bit grayscale PNG with roof > terrain > water elevation.
//! 5. WebP encoding, 16K RAM budget enforcement, and native atomic streaming writes.

use core_geom::{DoorState, Polygon2D, RoofStyle};
use core_render::{
    ExportError, ExportFormat, ResolutionPreset, SoftwareSurfaceBackend, TiledExportConfig,
    TiledExportRenderer,
};
use core_schema::{
    ColorRgba, EntityId, EntityPayload, FloorPolyEntity, LayerId, LevelId, LightEntity,
    PortalEntity, PortalKind, RoofEntity, SceneDocument, SceneId, TraceImageDoc, WallEntity,
};
use glam::Vec2;
use std::io::Cursor;

fn build_rich_test_scene() -> SceneDocument {
    let mut scene = SceneDocument::new_tactical(SceneId(7), "Keep Courtyard", 640, 480);

    // Sculpt a pond in the bottom-left quadrant (120, 360)
    if let Some(water) = scene.water.as_mut() {
        water.field.paint_disc(Vec2::new(120.0, 360.0), 70.0, 1.0);
    }

    // Paint a second terrain material slot in top-left
    if let Some(terrain) = scene.terrain.as_mut() {
        terrain.paint_disc(
            Vec2::new(200.0, 140.0),
            Vec2::new(640.0, 480.0),
            110.0,
            2,
            0.9,
        );
    }

    // Floor polygon crossing tile boundaries (x = 256, y = 256)
    let floor = FloorPolyEntity {
        polygon: Polygon2D::from_exterior(vec![
            Vec2::new(180.0, 180.0),
            Vec2::new(420.0, 180.0),
            Vec2::new(420.0, 340.0),
            Vec2::new(180.0, 340.0),
        ]),
        color: ColorRgba::new(0.45, 0.42, 0.38, 1.0),
        fill_asset: None,
    };
    scene.entities.push((
        EntityId(1),
        LayerId(2),
        LevelId(0).bit(),
        EntityPayload::Floor(floor),
    ));

    // Wall crossing x = 256 tile boundary
    scene.entities.push((
        EntityId(2),
        LayerId(3),
        LevelId(0).bit(),
        EntityPayload::Wall(WallEntity::new_solid(
            Vec2::new(180.0, 180.0),
            Vec2::new(420.0, 180.0),
        )),
    ));

    // Closed door portal on the wall
    scene.entities.push((
        EntityId(3),
        LayerId(3),
        LevelId(0).bit(),
        EntityPayload::Portal(PortalEntity {
            a: Vec2::new(240.0, 180.0),
            b: Vec2::new(280.0, 180.0),
            state: DoorState::Closed,
            asset: None,
            kind: PortalKind::Door,
            freestanding: false,
        }),
    ));

    // Point light casting shadows across tile boundaries
    scene.entities.push((
        EntityId(4),
        LayerId(3),
        LevelId(0).bit(),
        EntityPayload::Light(LightEntity {
            position: Vec2::new(260.0, 260.0),
            bright_radius: 75.0,
            dim_radius: 150.0,
            color: ColorRgba::new(1.0, 0.78, 0.35, 1.0),
            intensity: 1.0,
            casts_shadows: true,
        }),
    ));

    // Pitched hip roof in the right half (center 480, 240)
    scene.entities.push((
        EntityId(5),
        LayerId(3),
        LevelId(0).bit(),
        EntityPayload::Roof(RoofEntity {
            center: Vec2::new(480.0, 240.0),
            size: Vec2::new(160.0, 120.0),
            rotation_rad: 0.0,
            style: RoofStyle::Hip,
            pitch_deg: 40.0,
            overhang: 10.0,
            dormer_count: 0,
            sun_azimuth_deg: 225.0,
            sun_elevation_deg: 45.0,
            color: ColorRgba::new(0.68, 0.28, 0.22, 1.0),
            fill_asset: None,
        }),
    ));

    scene
}

fn decode_png_rgba8(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let mut reader = decoder.read_info().expect("valid PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("buf size")];
    let info = reader.next_frame(&mut buf).expect("PNG frame");
    buf.truncate(info.buffer_size());
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    (info.width, info.height, buf)
}

fn make_magenta_png(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().expect("header");
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            data.extend_from_slice(&[255, 0, 255, 255]);
        }
        writer.write_image_data(&data).expect("write magenta");
    }
    out
}

#[test]
fn tiled_stitching_matches_single_pass_reference_pixel_for_pixel() {
    let scene = build_rich_test_scene();
    let renderer = TiledExportRenderer::from_scene(&scene);
    let mut backend = SoftwareSurfaceBackend;

    let single_cfg = TiledExportConfig {
        tile_size: 1024,
        halo_px: 0,
        ..TiledExportConfig::default()
    };
    let tiled_cfg = TiledExportConfig {
        tile_size: 256,
        halo_px: 32,
        ..TiledExportConfig::default()
    };

    let mut tile_reports = 0usize;
    let single_png = renderer
        .render_png_bytes(&single_cfg, &mut backend, |_| {})
        .expect("single-pass render");
    let tiled_png = renderer
        .render_png_bytes(&tiled_cfg, &mut backend, |_| {
            tile_reports += 1;
        })
        .expect("tiled render");

    assert_eq!(
        tile_reports, 6,
        "640x480 with 256px tiles must render 3x2=6 tiles"
    );

    let (sw, sh, single_rgba) = decode_png_rgba8(&single_png);
    let (tw, th, tiled_rgba) = decode_png_rgba8(&tiled_png);
    assert_eq!((sw, sh), (640, 480));
    assert_eq!((tw, th), (640, 480));
    assert_eq!(
        tiled_rgba, single_rgba,
        "tiled stitched output must match single-pass reference without border seams"
    );
}

#[test]
fn editor_only_trace_image_never_leaks_into_exported_pixels() {
    let base_scene = build_rich_test_scene();
    let mut traced_scene = base_scene.clone();
    traced_scene.trace_image = Some(TraceImageDoc {
        visible: true,
        locked: false,
        opacity: 1.0,
        offset: Vec2::ZERO,
        scale: 1.0,
        label: "Secret Blueprint".to_string(),
        image_png: Some(make_magenta_png(64, 64)),
    });

    let cfg = TiledExportConfig {
        resolution: ResolutionPreset::CustomDimensions(320, 240),
        tile_size: 256,
        halo_px: 16,
        ..TiledExportConfig::default()
    };
    let mut backend = SoftwareSurfaceBackend;

    let clean_png = TiledExportRenderer::from_scene(&base_scene)
        .render_png_bytes(&cfg, &mut backend, |_| {})
        .expect("clean export");
    let traced_png = TiledExportRenderer::from_scene(&traced_scene)
        .render_png_bytes(&cfg, &mut backend, |_| {})
        .expect("traced export");
    assert_eq!(
        clean_png, traced_png,
        "TraceImageDoc must never affect PNG export"
    );

    let clean_hm = TiledExportRenderer::from_scene(&base_scene)
        .render_heightmap16_bytes(&cfg, |_| {})
        .expect("clean heightmap");
    let traced_hm = TiledExportRenderer::from_scene(&traced_scene)
        .render_heightmap16_bytes(&cfg, |_| {})
        .expect("traced heightmap");
    assert_eq!(
        clean_hm, traced_hm,
        "TraceImageDoc must never affect 16-bit heightmap export"
    );
}

#[test]
fn multiplane_exports_only_visible_layers_on_transparent_canvas() {
    let mut scene = build_rich_test_scene();
    // Hide the Grid layer (LayerId(4)) -> 3 visible layers remain (1, 2, 3)
    let hidden_layer = scene.layer_by_id_mut(LayerId(4)).expect("grid layer");
    hidden_layer.visible = false;

    // Also place an entity on the hidden layer to confirm it is completely excluded
    scene.entities.push((
        EntityId(99),
        LayerId(4),
        LevelId(0).bit(),
        EntityPayload::Wall(WallEntity::new_solid(
            Vec2::new(10.0, 10.0),
            Vec2::new(600.0, 10.0),
        )),
    ));

    let cfg = TiledExportConfig {
        format: ExportFormat::MultiplanePng,
        resolution: ResolutionPreset::CustomDimensions(320, 240),
        tile_size: 256,
        halo_px: 16,
        ..TiledExportConfig::default()
    };
    let mut backend = SoftwareSurfaceBackend;
    let planes = TiledExportRenderer::from_scene(&scene)
        .render_multiplane_pngs(&cfg, &mut backend, |_| {})
        .expect("multiplane export");

    assert_eq!(planes.len(), 3, "hidden layer must be skipped");
    assert!(planes.iter().all(|p| p.layer_id != LayerId(4)));

    // Layer 3 (Structures & Props) should have transparent corners (alpha == 0) and opaque roof pixels
    let obj_plane = planes
        .iter()
        .find(|p| p.layer_id == LayerId(3))
        .expect("object plane");
    let (w, h, rgba) = decode_png_rgba8(&obj_plane.png_bytes);
    assert_eq!((w, h), (320, 240));
    // Top-left corner (2, 2) has no structures -> transparent
    let corner_alpha = rgba[((2 * w + 2) * 4 + 3) as usize];
    assert_eq!(
        corner_alpha, 0,
        "multiplane layer background must be transparent"
    );
    // Center of roof at world (480, 240) -> output (240, 120) -> opaque
    let roof_alpha = rgba[((120 * w + 240) * 4 + 3) as usize];
    assert!(
        roof_alpha > 200,
        "multiplane object layer must render its roof"
    );
}

#[test]
fn heightmap16_produces_valid_16bit_grayscale_png_with_expected_elevation_ordering() {
    let scene = build_rich_test_scene();
    let cfg = TiledExportConfig {
        format: ExportFormat::Heightmap16Png,
        resolution: ResolutionPreset::CustomDimensions(320, 240),
        tile_size: 256,
        halo_px: 16,
        ..TiledExportConfig::default()
    };
    let png_bytes = TiledExportRenderer::from_scene(&scene)
        .render_heightmap16_bytes(&cfg, |_| {})
        .expect("heightmap16 export");

    let decoder = png::Decoder::new(Cursor::new(&png_bytes));
    let mut reader = decoder.read_info().expect("valid heightmap PNG");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("buf size")];
    let info = reader.next_frame(&mut buf).expect("heightmap frame");
    buf.truncate(info.buffer_size());

    assert_eq!(info.width, 320);
    assert_eq!(info.height, 240);
    assert_eq!(info.color_type, png::ColorType::Grayscale);
    assert_eq!(info.bit_depth, png::BitDepth::Sixteen);
    assert_eq!(buf.len(), 320 * 240 * 2);

    let sample_u16 = |x: usize, y: usize| -> u16 {
        let off = (y * 320 + x) * 2;
        u16::from_be_bytes([buf[off], buf[off + 1]])
    };

    // Pond center world (120, 360) -> (60, 180)
    let water_h = sample_u16(60, 180);
    // Dry terrain world (60, 60) -> (30, 30)
    let land_h = sample_u16(30, 30);
    // Roof ridge center world (480, 240) -> (240, 120)
    let roof_h = sample_u16(240, 120);

    assert!(
        roof_h > land_h && land_h > water_h,
        "expected roof ({roof_h}) > land ({land_h}) > water ({water_h})"
    );
}

#[test]
fn webp_export_decodes_and_enforces_16k_limit() {
    let scene = build_rich_test_scene();
    let renderer = TiledExportRenderer::from_scene(&scene);
    let mut backend = SoftwareSurfaceBackend;

    let small_cfg = TiledExportConfig {
        format: ExportFormat::Webp,
        resolution: ResolutionPreset::CustomDimensions(256, 192),
        tile_size: 256,
        halo_px: 16,
        ..TiledExportConfig::default()
    };
    let webp_bytes = renderer
        .render_webp_bytes(&small_cfg, &mut backend, |_| {})
        .expect("webp export");
    let decoded = image::load_from_memory(&webp_bytes).expect("valid WebP");
    assert_eq!((decoded.width(), decoded.height()), (256, 192));

    let huge_cfg = TiledExportConfig {
        format: ExportFormat::Webp,
        resolution: ResolutionPreset::Preset16K,
        ..TiledExportConfig::default()
    };
    let err = renderer
        .render_webp_bytes(&huge_cfg, &mut backend, |_| {})
        .expect_err("16K WebP must be rejected by limit guard");
    assert!(matches!(err, ExportError::WebpLimitExceeded { .. }));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_atomic_exports_write_clean_files_without_temp_artifacts() {
    let scene = build_rich_test_scene();
    let renderer = TiledExportRenderer::from_scene(&scene);
    let mut backend = SoftwareSurfaceBackend;

    let tmp_dir =
        std::env::temp_dir().join(format!("cartocraft_export_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).expect("create tmp dir");

    let png_path = tmp_dir.join("courtyard.png");
    let cfg = TiledExportConfig {
        format: ExportFormat::Png,
        resolution: ResolutionPreset::CustomDimensions(256, 192),
        tile_size: 256,
        halo_px: 16,
        ..TiledExportConfig::default()
    };
    renderer
        .export_to_path_atomic(&png_path, &cfg, &mut backend, |_| {})
        .expect("atomic png export");
    let bytes = std::fs::read(&png_path).expect("read png");
    let (w, h, _) = decode_png_rgba8(&bytes);
    assert_eq!((w, h), (256, 192));

    let mp_dir = tmp_dir.join("planes");
    let mp_paths = renderer
        .export_multiplane_to_dir_atomic(&mp_dir, &cfg, &mut backend, |_| {})
        .expect("atomic multiplane export");
    assert_eq!(mp_paths.len(), 4);

    // Ensure zero leftover .tmp files in either directory
    for dir in [&tmp_dir, &mp_dir] {
        for entry in std::fs::read_dir(dir).expect("read dir").flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            assert!(
                !name.ends_with(".tmp"),
                "unexpected leftover temp file: {name}"
            );
        }
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
