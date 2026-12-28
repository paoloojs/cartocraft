//! `PortalTool`: angular wall snapping with automatic wall carving + freestanding placement.

use core_geom::{DoorState, PortalSnapResult, snap_portal_to_walls};
use core_history::{MvccArena, VersionedRecord};
use core_schema::{
    EntityId, EntityPayload, LayerId, LevelId, PortalEntity, PortalKind, SceneDocument,
};
use glam::Vec2;

/// Persistent settings for `PortalTool`.
#[derive(Debug, Clone)]
pub struct PortalToolConfig {
    /// Door vs. Window.
    pub kind: PortalKind,
    /// Initial door state (`Closed`, `Open`, `Locked`, `SecretClosed`).
    pub initial_state: DoorState,
    /// Portal opening width in world pixels.
    pub width: f32,
    /// Snap angularly onto nearby wall segments and carve an opening automatically.
    pub snap_to_wall: bool,
    /// Orientation angle in degrees when placing freestanding portals by single click.
    pub freestanding_angle_deg: f32,
}

impl Default for PortalToolConfig {
    fn default() -> Self {
        Self {
            kind: PortalKind::Door,
            initial_state: DoorState::Closed,
            width: 100.0,
            snap_to_wall: true,
            freestanding_angle_deg: 0.0,
        }
    }
}

/// Live preview state for `PortalTool`.
#[derive(Debug, Clone)]
pub enum PortalPreview {
    /// Snapped collinearly to an existing wall segment (which will be carved on placement).
    Snapped {
        /// Host wall entity ID.
        wall_id: EntityId,
        /// Host wall full MVCC record (for preserving layer/levels/attributes).
        wall_rec: VersionedRecord<EntityPayload>,
        /// Geometric snap and carved wall remainders.
        snap: PortalSnapResult,
    },
    /// Placed freely in open space without modifying any wall.
    Freestanding {
        /// Start hinge point.
        a: Vec2,
        /// End latch point.
        b: Vec2,
    },
}

impl PortalPreview {
    /// Returns the preview portal endpoints `(a, b)`.
    #[must_use]
    pub const fn endpoints(&self) -> (Vec2, Vec2) {
        match self {
            Self::Snapped { snap, .. } => (snap.portal_a, snap.portal_b),
            Self::Freestanding { a, b } => (*a, *b),
        }
    }
}

/// Computes the live placement preview for `PortalTool` (angular wall-snapped or freestanding).
#[must_use]
pub fn compute_portal_preview(
    arena: &MvccArena<EntityPayload>,
    scene: &SceneDocument,
    level: LevelId,
    cursor: Vec2,
    cfg: &PortalToolConfig,
    snap_radius: f32,
) -> PortalPreview {
    if cfg.snap_to_wall {
        let wall_records: Vec<VersionedRecord<EntityPayload>> = arena
            .active_on_level(level.bit())
            .filter(|r| scene.is_layer_editable(r.layer_id, level))
            .filter(|r| matches!(r.payload, EntityPayload::Wall(_)))
            .cloned()
            .collect();

        let wall_segs: Vec<(Vec2, Vec2)> = wall_records
            .iter()
            .filter_map(|r| match &r.payload {
                EntityPayload::Wall(w) => Some((w.a, w.b)),
                _ => None,
            })
            .collect();

        if let Some(snap) = snap_portal_to_walls(cursor, cfg.width, snap_radius, &wall_segs)
            && let Some(rec) = wall_records.get(snap.wall_index).cloned()
        {
            return PortalPreview::Snapped {
                wall_id: rec.id,
                wall_rec: rec,
                snap,
            };
        }
    }

    let rad = cfg.freestanding_angle_deg.to_radians();
    let dir = Vec2::new(rad.cos(), rad.sin());
    let half = cfg.width.max(16.0) * 0.5;
    PortalPreview::Freestanding {
        a: cursor - dir * half,
        b: cursor + dir * half,
    }
}

/// Commits a wall-snapped (with automatic host wall carving) or freestanding portal
/// in ONE atomic MVCC transaction.
pub fn place_portal_atomic(
    arena: &mut MvccArena<EntityPayload>,
    level: LevelId,
    layer: LayerId,
    preview: &PortalPreview,
    kind: PortalKind,
    state: DoorState,
) -> EntityId {
    let level_bit = level.bit();
    arena.transaction(|tx| match preview {
        PortalPreview::Snapped {
            wall_id,
            wall_rec,
            snap,
        } => {
            if let EntityPayload::Wall(orig) = &wall_rec.payload {
                let _ = tx.delete(*wall_id);
                for &(ra, rb) in &snap.wall_remainders {
                    let mut piece = orig.clone();
                    piece.a = ra;
                    piece.b = rb;
                    piece.generated_by_floor = None;
                    tx.insert(
                        wall_rec.layer_id,
                        wall_rec.levels_mask,
                        EntityPayload::Wall(piece),
                    );
                }
            }
            tx.insert(
                layer,
                level_bit,
                EntityPayload::Portal(PortalEntity {
                    a: snap.portal_a,
                    b: snap.portal_b,
                    state,
                    asset: None,
                    kind,
                    freestanding: false,
                }),
            )
        }
        PortalPreview::Freestanding { a, b } => tx.insert(
            layer,
            level_bit,
            EntityPayload::Portal(PortalEntity {
                a: *a,
                b: *b,
                state,
                asset: None,
                kind,
                freestanding: true,
            }),
        ),
    })
}
