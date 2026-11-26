pub mod controls;
pub mod library;
pub mod settings;
pub mod trophies;

use egui::epaint::Mesh;
use egui::{Color32, Painter, Rect, pos2, vec2};

use crate::theme;

/// `radial-gradient(45% 50% at 85% 0%, accent/0.08, transparent 70%)` from the Settings canvas.
pub fn accent_wash(p: &Painter, area: Rect) {
    let center = pos2(area.min.x + area.width() * 0.85, area.min.y);
    let r = vec2(area.width() * 0.45, area.height() * 0.5) * 0.7;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, theme::with_alpha(theme::ACCENT, 0.08));
    let n = 48u32;
    for i in 0..=n {
        let a = std::f32::consts::TAU * i as f32 / n as f32;
        mesh.colored_vertex(
            center + vec2(a.cos() * r.x, a.sin() * r.y),
            Color32::TRANSPARENT,
        );
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    p.add(mesh);
}
