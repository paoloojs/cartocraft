//! Deterministic integration tests for Universal VTT (`.dd2vtt`) export with an
//! embedded rendered map image and crash-safe atomic disk persistence.

use core_format::{export_uvtt_json_with_image, import_uvtt_json};
use core_geom::DoorState;
use core_schema::{
    ColorRgba, EntityId, EntityPayload, LayerId, LevelId, LightEntity, PortalEntity, PortalKind,
    SceneDocument, SceneId, WallEntity,
};
use glam::Vec2;
use std::io::Cursor;

fn encode_test_png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, width, height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().expect("png header");
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                pixels.extend_from_slice(&[(x % 256) as u8, (y % 256) as u8, 120, 255]);
            }
        }
        writer.write_image_data(&pixels).expect("write png");
    }
    bytes
}

fn build_vtt_scene() -> SceneDocument {
    let mut scene = SceneDocument::new_tactical(SceneId(11), "Tavern Cellar", 700, 560);
    scene.grid.cell_size = 70.0;
    scene.entities.push((
        EntityId(1),
        LayerId(3),
        LevelId(0).bit(),
        EntityPayload::Wall(WallEntity::new_solid(
            Vec2::new(70.0, 70.0),
            Vec2::new(490.0, 70.0),
        )),
    ));
    scene.entities.push((
        EntityId(2),
        LayerId(3),
        LevelId(0).bit(),
        EntityPayload::Portal(PortalEntity {
            a: Vec2::new(210.0, 70.0),
            b: Vec2::new(280.0, 70.0),
            state: DoorState::Closed,
            asset: None,
            kind: PortalKind::Door,
            freestanding: false,
        }),
    ));
    scene.entities.push((
        EntityId(3),
        LayerId(3),
        LevelId(0).bit(),
        EntityPayload::Light(LightEntity {
            position: Vec2::new(280.0, 280.0),
            bright_radius: 140.0,
            dim_radius: 280.0,
            color: ColorRgba::new(1.0, 0.8, 0.4, 1.0),
            intensity: 1.1,
            casts_shadows: true,
        }),
    ));
    scene
}

#[test]
fn uvtt_export_embeds_rendered_png_scales_ppg_and_round_trips_cleanly() {
    let scene = build_vtt_scene();
    // Simulate a 2x resolution rendered PNG (1400x1120 -> 140 px/grid)
    let rendered_png = encode_test_png(140, 112);

    let json = export_uvtt_json_with_image(&scene, Some(&rendered_png), Some(140.0))
        .expect("export uvtt with image");
    let reimported = import_uvtt_json("Tavern Cellar RT", &json).expect("reimport uvtt");

    assert_eq!(reimported.dimensions, (1400, 1120));
    assert!((reimported.grid.cell_size - 140.0).abs() < 1e-3);
    assert_eq!(reimported.entities.len(), 3);

    let embedded = reimported
        .background_image_png
        .as_deref()
        .expect("embedded rendered image must survive round-trip");
    assert_eq!(embedded, rendered_png.as_slice());

    // Confirm embedded bytes decode as a valid PNG image
    let decoder = png::Decoder::new(Cursor::new(embedded));
    let reader = decoder.read_info().expect("embedded PNG must be valid");
    assert_eq!(reader.info().width, 140);
    assert_eq!(reader.info().height, 112);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn uvtt_atomic_save_writes_embedded_image_without_leaving_temp_files() {
    let scene = build_vtt_scene();
    let rendered_png = encode_test_png(70, 56);

    let tmp_dir =
        std::env::temp_dir().join(format!("cartocraft_uvtt_atomic_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).expect("create tmp dir");
    let uvtt_path = tmp_dir.join("cellar.dd2vtt");

    core_format::save_uvtt_atomic(&uvtt_path, &scene, Some(&rendered_png), None)
        .expect("atomic uvtt save");

    let text = std::fs::read_to_string(&uvtt_path).expect("read uvtt");
    let loaded = import_uvtt_json("Loaded Cellar", &text).expect("parse uvtt");
    assert_eq!(
        loaded.background_image_png.as_deref(),
        Some(rendered_png.as_slice())
    );
    assert_eq!(loaded.entities.len(), 3);

    for entry in std::fs::read_dir(&tmp_dir).expect("read dir").flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        assert!(!name.ends_with(".tmp"), "leftover temp file: {name}");
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
