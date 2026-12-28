//! Deterministic world-space cavern, floor, path, light, wall, portal, and roof rasterization.

use super::raster_primitives::{
    raster_capsule, raster_closed_ring, raster_disc, raster_triangle_gradient,
    raster_triangle_solid,
};
use super::raster_scene::TileRenderTarget;
use crate::scene_eval::{EvaluatedLight, EvaluatedRoofItem, shade_roof_color};
use core_geom::{DoorState, Polygon2D, tessellate_polar_path, triangulate_polygon};
use core_schema::{
    CaveSurfaceDoc, ColorRgba, FloorPolyEntity, PathEntity, PortalEntity, PortalKind,
};
use glam::Vec2;

/// Renders a Marching Squares cavern surface (interior polygons + rim stroke) into `tile_rgba`.
pub fn render_cave_tile(
    cave: &CaveSurfaceDoc,
    opacity: f32,
    target: TileRenderTarget,
    tile_rgba: &mut [u8],
) {
    let polylines = cave.field.contour_polylines(0.5);
    if polylines.is_empty() {
        return;
    }
    let fill = [
        cave.floor_color.r,
        cave.floor_color.g,
        cave.floor_color.b,
        (cave.floor_color.a * 0.92 * opacity).clamp(0.0, 1.0),
    ];
    let rim = [
        cave.wall_color.r,
        cave.wall_color.g,
        cave.wall_color.b,
        opacity.clamp(0.0, 1.0),
    ];
    let rim_r = (2.75 * target.world_to_export_scale().x).max(1.25);

    for pts in &polylines {
        if pts.len() < 3 {
            continue;
        }
        let poly = Polygon2D::from_exterior(pts.clone());
        for tri in triangulate_polygon(&poly) {
            raster_triangle_solid(tile_rgba, target, tri, fill);
        }
        raster_closed_ring(tile_rgba, target, pts, rim_r, rim);
    }
}

/// Renders a vector floor polygon with optional holes and subtle perimeter outline.
pub fn render_floor_tile(
    floor: &FloorPolyEntity,
    opacity: f32,
    target: TileRenderTarget,
    tile_rgba: &mut [u8],
) {
    let fill = rgba_with_opacity(floor.color, opacity);
    for tri in triangulate_polygon(&floor.polygon) {
        raster_triangle_solid(tile_rgba, target, tri, fill);
    }
    let edge = [0.71, 0.73, 0.78, (0.25 * opacity).clamp(0.0, 1.0)];
    let r = (0.6 * target.world_to_export_scale().x).max(0.5);
    raster_closed_ring(tile_rgba, target, &floor.polygon.exterior, r, edge);
    for hole in &floor.polygon.holes {
        raster_closed_ring(tile_rgba, target, hole, r, edge);
    }
}

/// Renders a Chaikin-smoothed polar ribbon path into `tile_rgba`.
pub fn render_path_tile(
    path: &PathEntity,
    opacity: f32,
    target: TileRenderTarget,
    tile_rgba: &mut [u8],
) {
    if path.points.len() < 2 {
        return;
    }
    let (verts, indices) = tessellate_polar_path(
        &path.points,
        path.width,
        path.smooth_iterations as usize,
        path.closed,
        path.taper,
    );
    let fill = rgba_with_opacity(path.color, opacity);
    for chunk in indices.as_chunks::<3>().0 {
        let (Some(v0), Some(v1), Some(v2)) = (
            verts.get(chunk[0] as usize),
            verts.get(chunk[1] as usize),
            verts.get(chunk[2] as usize),
        ) else {
            continue;
        };
        raster_triangle_solid(tile_rgba, target, [v0.pos, v1.pos, v2.pos], fill);
    }
}

/// Renders a shadow-clipped dynamic point light with smooth radial falloff.
pub fn render_light_tile(light: &EvaluatedLight, target: TileRenderTarget, tile_rgba: &mut [u8]) {
    if light.polygon.len() < 3 {
        return;
    }
    let c = light.light.color;
    let peak_a =
        (light.light.intensity.clamp(0.1, 1.0) * light.layer_opacity * 0.38).clamp(0.0, 0.85);
    let edge_a = peak_a * 0.25;
    let center = light.light.position;
    let n = light.polygon.len();
    for i in 0..n {
        let a = light.polygon[i];
        let b = light.polygon[(i + 1) % n];
        raster_triangle_gradient(
            tile_rgba,
            target,
            [center, a, b],
            [
                [c.r, c.g, c.b, peak_a],
                [c.r, c.g, c.b, edge_a],
                [c.r, c.g, c.b, edge_a],
            ],
        );
    }
}

/// Renders a wall segment onto `tile_rgba`.
pub fn render_wall_tile(
    a: Vec2,
    b: Vec2,
    opacity: f32,
    target: TileRenderTarget,
    tile_rgba: &mut [u8],
) {
    let r = (1.6 * target.world_to_export_scale().x).max(1.0);
    raster_capsule(
        tile_rgba,
        target,
        a,
        b,
        r,
        [0.92, 0.73, 0.37, opacity.clamp(0.0, 1.0)],
    );
}

/// Renders a door or window portal onto `tile_rgba`.
pub fn render_portal_tile(
    portal: &PortalEntity,
    opacity: f32,
    target: TileRenderTarget,
    tile_rgba: &mut [u8],
) {
    let a = opacity.clamp(0.0, 1.0);
    let col = match (portal.kind, portal.state) {
        (PortalKind::Window, DoorState::Open) => [0.51, 0.92, 1.0, a],
        (PortalKind::Window, _) => [0.37, 0.75, 0.96, a],
        (PortalKind::Door, DoorState::Open) => [0.31, 0.84, 0.51, a],
        (PortalKind::Door, DoorState::Locked) => [0.86, 0.55, 0.18, a],
        (PortalKind::Door, DoorState::SecretClosed) => [0.69, 0.45, 0.92, a],
        (PortalKind::Door, _) => [0.92, 0.35, 0.35, a],
    };
    let s = target.world_to_export_scale().x;
    raster_capsule(
        tile_rgba,
        target,
        portal.a,
        portal.b,
        (2.5 * s).max(1.2),
        col,
    );
    if portal.kind == PortalKind::Window {
        raster_capsule(
            tile_rgba,
            target,
            portal.a,
            portal.b,
            (0.8 * s).max(0.6),
            [0.92, 0.98, 1.0, a],
        );
    }
    let mid = (portal.a + portal.b) * 0.5;
    raster_disc(tile_rgba, target, mid, (3.2 * s).max(1.5), col);
}

/// Renders an evaluated architectural roof (shadow, sunlit facets, eaves, creases, ridges).
pub fn render_roof_tile(item: &EvaluatedRoofItem, target: TileRenderTarget, tile_rgba: &mut [u8]) {
    let alpha = item.layer_opacity.clamp(0.0, 1.0);
    let eval = &item.evaluated;
    let s = target.world_to_export_scale().x;

    if eval.shadow_polygon.len() >= 3 {
        let poly = Polygon2D::from_exterior(eval.shadow_polygon.clone());
        for tri in triangulate_polygon(&poly) {
            raster_triangle_solid(tile_rgba, target, tri, [0.04, 0.05, 0.07, 0.37 * alpha]);
        }
    }

    for facet in &eval.facets {
        if facet.vertices.len() < 3 {
            continue;
        }
        let shaded = shade_roof_color(item.roof.color, facet.light_factor, alpha);
        let fill = shaded.to_array();
        for i in 1..facet.vertices.len() - 1 {
            raster_triangle_solid(
                tile_rgba,
                target,
                [facet.vertices[0], facet.vertices[i], facet.vertices[i + 1]],
                fill,
            );
        }
    }

    raster_closed_ring(
        tile_rgba,
        target,
        &eval.footprint,
        (1.0 * s).max(0.7),
        [0.12, 0.10, 0.09, 0.86 * alpha],
    );
    for &(a, b) in &eval.crease_lines {
        raster_capsule(
            tile_rgba,
            target,
            a,
            b,
            (0.85 * s).max(0.6),
            [0.96, 0.88, 0.76, 0.57 * alpha],
        );
    }
    for &(a, b) in &eval.ridge_lines {
        raster_capsule(
            tile_rgba,
            target,
            a,
            b,
            (1.35 * s).max(0.9),
            [1.0, 0.94, 0.82, 0.88 * alpha],
        );
    }
}

fn rgba_with_opacity(c: ColorRgba, opacity: f32) -> [f32; 4] {
    [c.r, c.g, c.b, (c.a * opacity).clamp(0.0, 1.0)]
}
