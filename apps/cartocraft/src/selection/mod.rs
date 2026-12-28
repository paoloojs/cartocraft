//! Selection state, group resolution (*Enter Group*), TransformBox gizmo math,
//! JSON clipboard copy/paste/duplicate, and atomic MVCC editing operations.

mod hit_test;
mod ops;
#[cfg(test)]
mod tests;

pub use hit_test::{box_select_scoped, entity_bounds, hit_test_scoped, selection_bounds};
pub use ops::{
    build_clipboard_bundle, delete_selection, expand_leaves, flip_selection, group_selection,
    paste_clipboard_bundle, ungroup_selection,
};

use core_history::{MvccArena, VersionedRecord};
use core_math::Aabb2;
use core_schema::{EntityId, EntityPayload, LevelId};
use glam::Vec2;

/// Corner handle of the interactive `TransformBox`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleCorner {
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
}

impl ScaleCorner {
    /// All four box corners in clockwise order.
    pub const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomRight,
        Self::BottomLeft,
    ];

    /// World position of this corner on `bounds`.
    #[must_use]
    pub const fn position(self, bounds: Aabb2) -> Vec2 {
        match self {
            Self::TopLeft => bounds.min,
            Self::TopRight => Vec2::new(bounds.max.x, bounds.min.y),
            Self::BottomRight => bounds.max,
            Self::BottomLeft => Vec2::new(bounds.min.x, bounds.max.y),
        }
    }

    /// Fixed anchor pivot opposite this corner on `bounds`.
    #[must_use]
    pub const fn opposite_pivot(self, bounds: Aabb2) -> Vec2 {
        match self {
            Self::TopLeft => bounds.max,
            Self::TopRight => Vec2::new(bounds.min.x, bounds.max.y),
            Self::BottomRight => bounds.min,
            Self::BottomLeft => Vec2::new(bounds.max.x, bounds.min.y),
        }
    }
}

/// Active pointer drag gesture inside `SelectTool`.
#[derive(Debug, Clone)]
pub enum ActiveDrag {
    /// Marquee rectangular box selection.
    BoxSelect {
        start: Vec2,
        current: Vec2,
        additive: bool,
    },
    /// Translating all selected leaf entities live in a staged MVCC transaction.
    Translate {
        start_world: Vec2,
        initial: Vec<VersionedRecord<EntityPayload>>,
    },
    /// Scaling selected leaf entities around the opposite corner pivot.
    Scale {
        pivot: Vec2,
        start_span: Vec2,
        initial: Vec<VersionedRecord<EntityPayload>>,
    },
    /// Rotating selected leaf entities around the selection center.
    Rotate {
        pivot: Vec2,
        start_angle: f32,
        initial: Vec<VersionedRecord<EntityPayload>>,
    },
    /// Dragging a single editable vertex handle of a wall, portal, floor, or path.
    Vertex {
        entity_id: EntityId,
        vertex_index: usize,
        initial: VersionedRecord<EntityPayload>,
    },
}

/// Tracks active selection, *Enter Group* focus stack, drag gestures, and internal JSON clipboard.
#[derive(Debug, Default)]
pub struct SelectionState {
    /// Selected entity IDs at the current group-stack scope.
    pub selected: Vec<EntityId>,
    /// Nested *Enter Group* focus stack (empty = scene root).
    pub group_stack: Vec<EntityId>,
    /// Active drag operation, if any.
    pub drag: Option<ActiveDrag>,
    /// Serialized JSON clipboard buffer (works identically on Native and WASM).
    pub clipboard_json: Option<String>,
    /// Incremental paste counter to stagger repeated pastes cleanly.
    pub paste_counter: u32,
}

impl SelectionState {
    /// Removes stale IDs from selection and group stack (e.g., after Undo/Redo/Delete).
    pub fn prune_stale(&mut self, arena: &MvccArena<EntityPayload>, level: LevelId) {
        let level_bit = level.bit();
        self.group_stack.retain(|&gid| {
            arena
                .get(gid)
                .is_some_and(|r| matches!(r.payload, EntityPayload::Group(_)))
        });
        self.selected.retain(|&id| {
            arena
                .get(id)
                .is_some_and(|r| (r.levels_mask & level_bit) != 0)
        });
    }

    /// Selects a single entity (replacing or toggling if `additive`).
    pub fn select_single(&mut self, id: EntityId, additive: bool) {
        if additive {
            if let Some(pos) = self.selected.iter().position(|&x| x == id) {
                self.selected.remove(pos);
            } else {
                self.selected.push(id);
            }
        } else {
            self.selected.clear();
            self.selected.push(id);
        }
    }

    /// Clears active selection.
    pub fn clear(&mut self) {
        self.selected.clear();
    }

    /// Enters a `Group` container for direct member editing.
    pub fn enter_group(&mut self, group_id: EntityId) {
        if !self.group_stack.contains(&group_id) {
            self.group_stack.push(group_id);
        }
        self.selected.clear();
    }

    /// Exits the innermost active group focus level; returns `true` if exited.
    pub fn exit_group(&mut self) -> bool {
        if let Some(exited) = self.group_stack.pop() {
            self.selected = vec![exited];
            true
        } else {
            false
        }
    }
}

/// World-space position of the rotation handle stem above `bounds`.
#[must_use]
pub fn rotate_handle_pos(bounds: Aabb2, zoom: f32) -> Vec2 {
    let stem = 28.0 / zoom.max(0.25);
    Vec2::new(bounds.center().x, bounds.min.y - stem)
}
