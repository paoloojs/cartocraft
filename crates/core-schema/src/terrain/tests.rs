use super::*;
use glam::Vec2;

#[test]
fn terrain_splat_painting_normalizes_eight_slots_and_height_modulates() {
    let mut map = TerrainSplatMap::new(64, 48, BiomePreset::TemperateForest);
    assert!(map.paint_disc(
        Vec2::new(500.0, 400.0),
        Vec2::new(1000.0, 800.0),
        120.0,
        5,
        0.85,
    ));
    let center_base = (24 * 64 + 32) * 4;
    // Slot 5 lives in weights_b channel 1
    assert!(map.weights_b[center_base + 1] > 150);

    let blended = TerrainSplatMap::height_modulated_blend(
        [0.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.2, 0.9, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        0.2,
    );
    // Slot 1 has much higher relief height so it dominates sharply over linear 50/50 blending
    assert!(blended[1] > 0.95);
    assert!((blended.iter().sum::<f32>() - 1.0).abs() < 1e-4);
}
