//! Deterministic integration tests for `.dd2vtt` Universal VTT interchange round-trips
//! in `core-format`.

use core_format::{export_uvtt_json, import_uvtt_json};
use core_geom::{DoorState, SenseBlock};
use core_schema::EntityPayload;

#[test]
fn uvtt_dd2vtt_round_trip_preserves_walls_portals_lights_grid_and_image() {
    let raw_uvtt = r#"{
        "format": 0.3,
        "resolution": {
            "map_origin": { "x": 1.0, "y": 2.0 },
            "map_size": { "x": 12.0, "y": 9.0 },
            "pixels_per_grid": 80.0
        },
        "line_of_sight": [
            [ { "x": 2.0, "y": 3.0 }, { "x": 8.0, "y": 3.0 }, { "x": 8.0, "y": 7.0 } ]
        ],
        "objects_line_of_sight": [
            [ { "x": 4.0, "y": 5.0 }, { "x": 5.0, "y": 5.0 } ]
        ],
        "portals": [
            {
                "position": { "x": 5.0, "y": 3.0 },
                "bounds": [ { "x": 4.5, "y": 3.0 }, { "x": 5.5, "y": 3.0 } ],
                "rotation": 0.0,
                "closed": true,
                "freestanding": false
            },
            {
                "position": { "x": 7.0, "y": 6.0 },
                "bounds": [ { "x": 6.5, "y": 6.0 }, { "x": 7.5, "y": 6.0 } ],
                "rotation": 0.0,
                "closed": false,
                "freestanding": true
            }
        ],
        "lights": [
            {
                "position": { "x": 3.5, "y": 4.5 },
                "range": 5.0,
                "intensity": 1.25,
                "color": "ffff9933",
                "shadows": true
            },
            {
                "position": { "x": 9.0, "y": 8.0 },
                "range": 3.0,
                "intensity": 0.6,
                "color": "ff44aaff",
                "shadows": false
            }
        ],
        "environment": {
            "baked_lighting": false,
            "ambient_light": "ff182030"
        },
        "image": "iVBORw0KGgo="
    }"#;

    let imported = import_uvtt_json("Dungeon Vault", raw_uvtt).expect("import uvtt");
    assert_eq!(imported.dimensions, (960, 720));
    assert!((imported.grid.cell_size - 80.0).abs() < 1e-3);
    assert!(imported.background_image_png.is_some());
    assert_eq!(imported.entities.len(), 7);

    let exported = export_uvtt_json(&imported).expect("export uvtt");
    let reimported = import_uvtt_json("Dungeon Vault RT", &exported).expect("reimport uvtt");

    assert_eq!(reimported.dimensions, imported.dimensions);
    assert!((reimported.grid.cell_size - imported.grid.cell_size).abs() < 1e-3);
    assert_eq!(
        reimported.background_image_png,
        imported.background_image_png
    );
    assert_eq!(reimported.levels.len(), 1);
    assert_eq!(
        reimported.levels[0].ambient_light,
        imported.levels[0].ambient_light
    );

    let walls_a: Vec<_> = imported
        .entities
        .iter()
        .filter_map(|(_, _, _, p)| match p {
            EntityPayload::Wall(w) => Some((w.a, w.b, w.sight)),
            _ => None,
        })
        .collect();
    let walls_b: Vec<_> = reimported
        .entities
        .iter()
        .filter_map(|(_, _, _, p)| match p {
            EntityPayload::Wall(w) => Some((w.a, w.b, w.sight)),
            _ => None,
        })
        .collect();
    assert_eq!(walls_a.len(), 3);
    assert_eq!(walls_b.len(), 3);
    for ((a1, b1, s1), (a2, b2, s2)) in walls_a.iter().zip(walls_b.iter()) {
        assert!(a1.distance(*a2) < 1e-2);
        assert!(b1.distance(*b2) < 1e-2);
        assert_eq!(*s1, SenseBlock::Opaque);
        assert_eq!(s1, s2);
    }

    let portals_a: Vec<_> = imported
        .entities
        .iter()
        .filter_map(|(_, _, _, p)| match p {
            EntityPayload::Portal(pr) => Some((pr.a, pr.b, pr.state, pr.freestanding)),
            _ => None,
        })
        .collect();
    let portals_b: Vec<_> = reimported
        .entities
        .iter()
        .filter_map(|(_, _, _, p)| match p {
            EntityPayload::Portal(pr) => Some((pr.a, pr.b, pr.state, pr.freestanding)),
            _ => None,
        })
        .collect();
    assert_eq!(portals_a.len(), 2);
    assert_eq!(portals_b.len(), 2);
    assert_eq!(portals_a[0].2, DoorState::Closed);
    assert!(!portals_a[0].3);
    assert_eq!(portals_a[1].2, DoorState::Open);
    assert!(portals_a[1].3);
    for ((a1, b1, st1, fs1), (a2, b2, st2, fs2)) in portals_a.iter().zip(portals_b.iter()) {
        assert!(a1.distance(*a2) < 1e-2);
        assert!(b1.distance(*b2) < 1e-2);
        assert_eq!(st1, st2);
        assert_eq!(fs1, fs2);
    }

    let lights_a: Vec<_> = imported
        .entities
        .iter()
        .filter_map(|(_, _, _, p)| match p {
            EntityPayload::Light(l) => {
                Some((l.position, l.dim_radius, l.intensity, l.casts_shadows))
            }
            _ => None,
        })
        .collect();
    let lights_b: Vec<_> = reimported
        .entities
        .iter()
        .filter_map(|(_, _, _, p)| match p {
            EntityPayload::Light(l) => {
                Some((l.position, l.dim_radius, l.intensity, l.casts_shadows))
            }
            _ => None,
        })
        .collect();
    assert_eq!(lights_a.len(), 2);
    assert_eq!(lights_b.len(), 2);
    for ((p1, r1, i1, sh1), (p2, r2, i2, sh2)) in lights_a.iter().zip(lights_b.iter()) {
        assert!(p1.distance(*p2) < 1e-2);
        assert!((r1 - r2).abs() < 1e-2);
        assert!((i1 - i2).abs() < 1e-3);
        assert_eq!(sh1, sh2);
    }
}
