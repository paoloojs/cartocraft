//! Pure `egui::Mesh` and vector shape painting helpers for the 2D viewport.

use core_geom::{curved_text_glyph_transforms, tessellate_polar_path};
use core_render::shade_roof_color;
use core_schema::ColorRgba;
use egui::{Color32, Pos2, Stroke, Vec2 as EguiVec2};
use glam::Vec2;

/// Paints a Chaikin-smoothed polar ribbon path as a seamless `egui::Mesh` with subtle cross-section shading.
pub(super) fn paint_polar_path_mesh(
    painter: &egui::Painter,
    path: &core_schema::PathEntity,
    to_screen: &impl Fn(Vec2) -> Pos2,
    center_fill: Color32,
    edge_fill: Color32,
) {
    let (verts, indices) = tessellate_polar_path(
        &path.points,
        path.width,
        path.smooth_iterations as usize,
        path.closed,
        path.taper,
    );
    if verts.is_empty() || indices.is_empty() {
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve(verts.len());
    for v in &verts {
        let col = if v.uv.y < 0.5 { center_fill } else { edge_fill };
        mesh.colored_vertex(to_screen(v.pos), col);
    }
    mesh.indices = indices;
    painter.add(egui::Shape::mesh(mesh));
}

/// Paints a rotated, scaled, custom-tinted textured stamp quad using `egui::Mesh`.
pub(super) fn paint_rotated_textured_quad(
    painter: &egui::Painter,
    tex_id: egui::TextureId,
    center: Vec2,
    half_size: Vec2,
    rotation_rad: f32,
    to_screen: &impl Fn(Vec2) -> Pos2,
    tint: Color32,
) {
    let (sin, cos) = rotation_rad.sin_cos();
    let corner = |lx: f32, ly: f32| -> Pos2 {
        let w = center + Vec2::new(lx * cos - ly * sin, lx * sin + ly * cos);
        to_screen(w)
    };
    let mut mesh = egui::Mesh::with_texture(tex_id);
    let uvs = [
        Pos2::new(0.0, 0.0),
        Pos2::new(1.0, 0.0),
        Pos2::new(1.0, 1.0),
        Pos2::new(0.0, 1.0),
    ];
    let positions = [
        corner(-half_size.x, -half_size.y),
        corner(half_size.x, -half_size.y),
        corner(half_size.x, half_size.y),
        corner(-half_size.x, half_size.y),
    ];
    for i in 0..4 {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: positions[i],
            uv: uvs[i],
            color: tint,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Paints a straight or circularly curved cartographic label with crisp outline halo.
pub(super) fn paint_curved_label(
    painter: &egui::Painter,
    label: &core_schema::LabelEntity,
    to_screen: &impl Fn(Vec2) -> Pos2,
    zoom: f32,
    layer_opacity: f32,
) {
    let chars: Vec<char> = label.text.chars().collect();
    if chars.is_empty() {
        return;
    }
    let font_px = (label.font_size * zoom).clamp(7.0, 160.0);
    let font_id = egui::FontId::proportional(font_px);
    let fill = Color32::from_rgba_unmultiplied(
        (label.color.r * 255.0) as u8,
        (label.color.g * 255.0) as u8,
        (label.color.b * 255.0) as u8,
        (label.color.a * layer_opacity * 255.0) as u8,
    );
    let outline = Color32::from_rgba_unmultiplied(
        (label.outline_color.r * 255.0) as u8,
        (label.outline_color.g * 255.0) as u8,
        (label.outline_color.b * 255.0) as u8,
        (label.outline_color.a * layer_opacity * 255.0) as u8,
    );

    let placements = curved_text_glyph_transforms(
        chars.len(),
        label.position,
        label.font_size,
        label.curvature,
        label.rotation_rad,
    );

    let halo = (font_px * 0.065).clamp(1.0, 3.5);
    let offsets = [
        EguiVec2::new(-halo, 0.0),
        EguiVec2::new(halo, 0.0),
        EguiVec2::new(0.0, -halo),
        EguiVec2::new(0.0, halo),
    ];

    for (ch, place) in chars.iter().zip(placements.iter()) {
        if ch.is_whitespace() {
            continue;
        }
        let s = ch.to_string();
        let center_s = to_screen(place.pos);
        for off in offsets {
            let galley = painter.layout_no_wrap(s.clone(), font_id.clone(), outline);
            let half = galley.size() * 0.5;
            let (sin, cos) = place.angle_rad.sin_cos();
            let rot_half = EguiVec2::new(half.x * cos - half.y * sin, half.x * sin + half.y * cos);
            painter.add(egui::Shape::Text(
                egui::epaint::TextShape::new(center_s - rot_half + off, galley, outline)
                    .with_angle(place.angle_rad),
            ));
        }
        let galley = painter.layout_no_wrap(s, font_id.clone(), fill);
        let half = galley.size() * 0.5;
        let (sin, cos) = place.angle_rad.sin_cos();
        let rot_half = EguiVec2::new(half.x * cos - half.y * sin, half.x * sin + half.y * cos);
        painter.add(egui::Shape::Text(
            egui::epaint::TextShape::new(center_s - rot_half, galley, fill)
                .with_angle(place.angle_rad),
        ));
    }
}

/// Paints a list of 2D world triangles as a single seamless `egui::Mesh` (zero AA miter spikes).
pub(super) fn paint_triangles_mesh(
    painter: &egui::Painter,
    tris: &[[Vec2; 3]],
    to_screen: &impl Fn(Vec2) -> Pos2,
    fill: Color32,
) {
    if tris.is_empty() {
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve(tris.len() * 3);
    mesh.indices.reserve(tris.len() * 3);
    for tri in tris {
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(to_screen(tri[0]), fill);
        mesh.colored_vertex(to_screen(tri[1]), fill);
        mesh.colored_vertex(to_screen(tri[2]), fill);
        mesh.add_triangle(base, base + 1, base + 2);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Paints a star-shaped visibility or illumination polygon as a single `egui::Mesh` triangle fan
/// with optional radial color falloff and zero AA miter spike artifacts.
pub(super) fn paint_star_fan_mesh(
    painter: &egui::Painter,
    origin: Vec2,
    ring: &[Vec2],
    to_screen: &impl Fn(Vec2) -> Pos2,
    center_color: Color32,
    edge_color: Color32,
) {
    if ring.len() < 3 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve(ring.len() + 1);
    mesh.indices.reserve(ring.len() * 3);
    mesh.colored_vertex(to_screen(origin), center_color);
    for &p in ring {
        mesh.colored_vertex(to_screen(p), edge_color);
    }
    let n = ring.len() as u32;
    for i in 0..n {
        let next = if i + 1 < n { i + 1 } else { 0 };
        mesh.add_triangle(0, 1 + i, 1 + next);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Paints an evaluated architectural roof (cast directional shadow, sunlit facets, creases, ridges).
pub(super) fn paint_evaluated_roof(
    painter: &egui::Painter,
    to_screen: &impl Fn(Vec2) -> Pos2,
    roof: &core_geom::EvaluatedRoof,
    base_color: ColorRgba,
    layer_opacity: f32,
) {
    let alpha = layer_opacity.clamp(0.0, 1.0);
    // 1. Directional ground cast shadow
    if roof.shadow_polygon.len() >= 3 {
        let shadow_pts: Vec<Pos2> = roof.shadow_polygon.iter().map(|&p| to_screen(p)).collect();
        painter.add(egui::Shape::convex_polygon(
            shadow_pts,
            Color32::from_rgba_unmultiplied(10, 12, 18, (95.0 * alpha) as u8),
            Stroke::NONE,
        ));
    }

    // 2. Shaded roof facets (base slopes first, projecting dormers on top)
    let facet_edge = Stroke::new(
        1.0,
        Color32::from_rgba_unmultiplied(20, 18, 16, (120.0 * alpha) as u8),
    );
    for facet in &roof.facets {
        if facet.vertices.len() < 3 {
            continue;
        }
        let shaded = shade_roof_color(base_color, facet.light_factor, alpha);
        let fill = Color32::from_rgba_unmultiplied(
            (shaded.r * 255.0) as u8,
            (shaded.g * 255.0) as u8,
            (shaded.b * 255.0) as u8,
            (shaded.a * 255.0) as u8,
        );
        let pts: Vec<Pos2> = facet.vertices.iter().map(|&p| to_screen(p)).collect();
        painter.add(egui::Shape::convex_polygon(pts, fill, facet_edge));
    }

    // 3. Outer eave border
    let eave_pts: Vec<Pos2> = roof.footprint.iter().map(|&p| to_screen(p)).collect();
    painter.add(egui::Shape::closed_line(
        eave_pts,
        Stroke::new(
            2.0,
            Color32::from_rgba_unmultiplied(30, 26, 22, (220.0 * alpha) as u8),
        ),
    ));

    // 4. Hip & valley structural creases
    let crease_stroke = Stroke::new(
        1.6,
        Color32::from_rgba_unmultiplied(245, 225, 195, (145.0 * alpha) as u8),
    );
    for &(a, b) in &roof.crease_lines {
        painter.line_segment([to_screen(a), to_screen(b)], crease_stroke);
    }

    // 5. Highlighted roof ridge crests
    let ridge_stroke = Stroke::new(
        2.6,
        Color32::from_rgba_unmultiplied(255, 240, 210, (225.0 * alpha) as u8),
    );
    for &(a, b) in &roof.ridge_lines {
        painter.line_segment([to_screen(a), to_screen(b)], ridge_stroke);
    }
}
