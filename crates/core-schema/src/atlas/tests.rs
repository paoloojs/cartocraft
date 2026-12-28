use super::*;
use crate::ids::{LevelId, SceneId};

#[test]
fn layer_and_level_management_preserves_invariants() {
    let mut scene = SceneDocument::new_tactical(SceneId(1), "Keep", 1024, 1024);
    let new_layer = scene.add_layer("Roof Details", LayerKind::Object);
    assert!(scene.move_layer(new_layer, -1));
    if let Some(layer) = scene.layer_by_id_mut(new_layer) {
        layer.set_blend_mode(BlendMode::Multiply);
        assert_eq!(layer.blend_mode(), BlendMode::Multiply);
    }
    assert!(scene.remove_layer(new_layer));

    let upper = scene.add_level("Upper Floor").expect("slot available");
    assert_eq!(upper, LevelId(1));
    assert_eq!(scene.levels.len(), 2);
    assert!(scene.remove_level(upper));
    assert!(!scene.remove_level(LevelId(0)));
}
