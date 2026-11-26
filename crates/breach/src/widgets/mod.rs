//! Breach's small widget set: everything paints itself so the look lives in one place.

pub mod icons;

use std::sync::Arc;

use egui::epaint::{RectShape, Shadow};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Color32, CornerRadius, CursorIcon, FontId, Galley, Id, Painter, Pos2, Rect, Response, Sense,
    Stroke, StrokeKind, TextureHandle, Ui, Vec2, accesskit::Role, pos2, vec2,
};

pub use icons::Icon;

use crate::theme::{self, Weight};

// Text ------------------------------------------------------------------------

/// Lay out text with letter spacing (`tracking` in em, like CSS) and optional wrapping.
pub fn text(
    painter: &Painter,
    s: &str,
    font: FontId,
    color: Color32,
    tracking: f32,
    wrap: Option<f32>,
    line_height: Option<f32>,
) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    let size = font.size;
    job.append(
        s,
        0.0,
        TextFormat {
            font_id: font,
            color,
            extra_letter_spacing: tracking * size,
            line_height,
            ..Default::default()
        },
    );
    match wrap {
        Some(w) => job.wrap.max_width = w,
        None => job.wrap.max_width = f32::INFINITY,
    }
    painter.layout_job(job)
}

/// Single-line text truncated with an ellipsis at `max_width`.
pub fn text_elided(
    painter: &Painter,
    s: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(s.to_owned(), font, color);
    job.wrap.max_width = max_width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    painter.layout_job(job)
}

fn a11y(resp: &Response, role: Role, label: &str, enabled: bool) {
    let label = label.to_owned();
    resp.widget_info(move || egui::WidgetInfo::labeled(role, enabled, label.clone()));
}

fn hover_t(ui: &Ui, resp: &Response) -> f32 {
    ui.ctx()
        .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12)
}

// Pill buttons ----------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PillKind {
    /// Accent fill, dark text (Play, Save).
    Primary,
    /// Outlined on a translucent fill.
    Secondary,
    /// Text only.
    Ghost,
    /// Dashed outline, accent text ("+ Add game folder").
    Dashed,
    /// Light fill, dark text (selected segment).
    Light,
}

pub struct Pill<'a> {
    pub label: &'a str,
    pub icon: Option<Icon>,
    pub kind: PillKind,
    pub height: f32,
    pub font: FontId,
    pub pad: (f32, f32),
    pub enabled: bool,
}

impl<'a> Pill<'a> {
    pub fn new(label: &'a str, kind: PillKind) -> Self {
        Self {
            label,
            icon: None,
            kind,
            height: theme::CONTROL_H,
            font: theme::inter(14.0, Weight::SemiBold),
            pad: (20.0, 20.0),
            enabled: true,
        }
    }

    /// The 58 px primary action button.
    pub fn primary_large(label: &'a str, icon: Icon) -> Self {
        Self {
            label,
            icon: Some(icon),
            kind: PillKind::Primary,
            height: theme::PRIMARY_BUTTON_H,
            font: theme::inter(17.0, Weight::Bold),
            pad: (24.0, 30.0),
            enabled: true,
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }

    pub fn font(mut self, f: FontId) -> Self {
        self.font = f;
        self
    }

    pub fn pad(mut self, l: f32, r: f32) -> Self {
        self.pad = (l, r);
        self
    }

    pub fn enabled(mut self, e: bool) -> Self {
        self.enabled = e;
        self
    }

    fn icon_size(&self) -> f32 {
        if self.height >= 50.0 { 18.0 } else { 16.0 }
    }

    fn galley(&self, painter: &Painter, color: Color32) -> Arc<Galley> {
        text(
            painter,
            self.label,
            self.font.clone(),
            color,
            0.0,
            None,
            None,
        )
    }

    pub fn width(&self, ui: &Ui) -> f32 {
        let g = self.galley(ui.painter(), theme::TEXT);
        let icon = self.icon.map_or(0.0, |_| self.icon_size() + 12.0);
        self.pad.0 + icon + g.size().x + self.pad.1
    }

    /// Place at `min` (top-left).
    pub fn show_at(self, ui: &mut Ui, min: Pos2) -> Response {
        let rect = Rect::from_min_size(min, vec2(self.width(ui), self.height));
        self.show_in(ui, rect)
    }

    pub fn show_in(self, ui: &mut Ui, rect: Rect) -> Response {
        let id = ui
            .scope_id()
            .with(("pill", self.label, rect.min.x as i32, rect.min.y as i32));
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let resp = ui.interact(rect, id, sense);
        let t = hover_t(ui, &resp);
        let p = ui.painter();
        let (fill, fg, stroke) = match self.kind {
            PillKind::Primary => (
                lerp_color(theme::ACCENT, Color32::from_rgb(0x9B, 0xF0, 0xF2), t * 0.6),
                theme::ON_ACCENT,
                Stroke::NONE,
            ),
            PillKind::Light => (theme::TEXT, theme::BG, Stroke::NONE),
            PillKind::Secondary => (
                theme::white_a(6 + (t * 6.0) as u8),
                theme::TEXT,
                Stroke::new(1.0, theme::white_a(14)),
            ),
            PillKind::Ghost => (
                theme::white_a((t * 6.0) as u8),
                lerp_color(theme::TEXT_MUTED, theme::TEXT, t),
                Stroke::NONE,
            ),
            PillKind::Dashed => (theme::white_a((t * 4.0) as u8), theme::ACCENT, Stroke::NONE),
        };
        let alpha = if self.enabled { 1.0 } else { 0.45 };
        let fill = fill.gamma_multiply(alpha);
        let fg = fg.gamma_multiply(alpha);
        p.rect(
            rect,
            CornerRadius::same(theme::PILL),
            fill,
            stroke,
            StrokeKind::Inside,
        );
        if self.kind == PillKind::Dashed {
            dashed_pill(p, rect, Stroke::new(1.5, theme::white_a(20)));
        }
        let g = self.galley(p, fg);
        let mut x = rect.min.x + self.pad.0;
        if let Some(icon) = self.icon {
            let s = self.icon_size();
            let r = Rect::from_min_size(pos2(x, rect.center().y - s / 2.0), Vec2::splat(s));
            icons::paint(p, icon, r, s, fg);
            x += s + 12.0;
        }
        p.galley(pos2(x, rect.center().y - g.size().y / 2.0), g, fg);
        if self.enabled {
            resp.clone().on_hover_cursor(CursorIcon::PointingHand);
        }
        a11y(&resp, Role::Button, self.label, self.enabled);
        resp
    }
}

fn dashed_pill(p: &Painter, rect: Rect, stroke: Stroke) {
    let r = rect.height() / 2.0;
    let mut pts = Vec::new();
    let (l, rr) = (rect.min.x + r, rect.max.x - r);
    let c = rect.center().y;
    let n = 16;
    for i in 0..=n {
        let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / n as f32;
        pts.push(pos2(l + r * a.cos(), c - r * a.sin()));
    }
    for i in 0..=n {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / n as f32;
        pts.push(pos2(rr + r * a.cos(), c - r * a.sin()));
    }
    pts.push(pts[0]);
    p.extend(egui::Shape::dashed_line(&pts, stroke, 6.0, 4.0));
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}

// Icon buttons ------------------------------------------------------------------

/// Round outlined icon button (`d` = diameter). `label` is the accessible name and tooltip.
pub fn icon_button(ui: &mut Ui, rect: Rect, icon: Icon, label: &str, enabled: bool) -> Response {
    let id = ui
        .scope_id()
        .with(("icon_btn", label, rect.min.x as i32, rect.min.y as i32));
    let resp = ui.interact(
        rect,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let t = hover_t(ui, &resp);
    let p = ui.painter();
    let alpha = if enabled { 1.0 } else { 0.45 };
    let border = if rect.height() >= 50.0 { 14 } else { 10 };
    p.rect(
        rect,
        CornerRadius::same(theme::PILL),
        theme::white_a(6 + (t * 6.0) as u8).gamma_multiply(alpha),
        Stroke::new(1.0, theme::white_a(border)),
        StrokeKind::Inside,
    );
    let s = if rect.height() >= 50.0 { 20.0 } else { 18.0 };
    icons::paint(p, icon, rect, s, theme::TEXT.gamma_multiply(alpha));
    a11y(&resp, Role::Button, label, enabled);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(label)
    } else {
        resp.on_hover_text(label)
    }
}

// Covers --------------------------------------------------------------------------

pub struct CoverArt<'a> {
    pub texture: Option<&'a TextureHandle>,
    /// Shown when there's no art.
    pub title: &'a str,
}

/// Paint a cover: art (or a titled placeholder) with rounded corners and a soft shadow.
pub fn paint_cover(p: &Painter, rect: Rect, radius: u8, art: &CoverArt<'_>, shadow: Shadow) {
    p.add(shadow.as_shape(rect, CornerRadius::same(radius)));
    match art.texture {
        Some(tex) => {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            p.add(
                RectShape::filled(rect, CornerRadius::same(radius), Color32::WHITE)
                    .with_texture(tex.id(), uv),
            );
        }
        None => {
            p.rect_filled(rect, CornerRadius::same(radius), theme::RAISED);
            // Soft accent glow so empty tiles aren't flat.
            let glow = Rect::from_center_size(
                rect.center_bottom(),
                vec2(rect.width() * 0.9, rect.height() * 0.6),
            )
            .intersect(rect);
            p.rect_filled(
                glow,
                CornerRadius::same(radius),
                theme::with_alpha(theme::ACCENT, 0.05),
            );
            let pad = (rect.width() * 0.08).max(10.0);
            let size = (rect.width() / 8.0).clamp(12.0, 44.0);
            let g = text(
                p,
                art.title,
                theme::sora(size, Weight::ExtraBold),
                theme::TEXT,
                -0.02,
                Some(rect.width() - pad * 2.0),
                Some(size * 1.0),
            );
            p.galley(
                pos2(rect.min.x + pad, rect.max.y - pad - g.size().y),
                g,
                theme::TEXT,
            );
        }
    }
    p.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.0, theme::white_a(8)),
        StrokeKind::Inside,
    );
}

/// Selection ring: a 3 px background gap, then a 2 px accent ring (`0 0 0 3px bg, 0 0 0 5px accent`).
pub fn paint_selection_ring(p: &Painter, rect: Rect, radius: u8, t: f32) {
    if t <= 0.0 {
        return;
    }
    let r = |grow: f32| CornerRadius::same((f32::from(radius) + grow).min(255.0) as u8);
    p.rect_stroke(
        rect.expand(1.5),
        r(1.5),
        Stroke::new(3.0, theme::BG),
        StrokeKind::Middle,
    );
    p.rect_stroke(
        rect.expand(4.0),
        r(4.0),
        Stroke::new(2.0, theme::ACCENT.gamma_multiply(t)),
        StrokeKind::Middle,
    );
}

pub fn tile_shadow() -> Shadow {
    Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(102),
    }
}

pub fn hero_shadow() -> Shadow {
    Shadow {
        offset: [0, 30],
        blur: 80,
        spread: 0,
        color: Color32::from_black_alpha(140),
    }
}

// Small bits ----------------------------------------------------------------------

pub fn status_dot(p: &Painter, center: Pos2, color: Color32) {
    p.circle_filled(center, 4.0, color);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BadgeStyle {
    /// Accent outline (hero).
    Outline,
    /// Dark translucent fill (on cover art).
    OnArt,
}

/// The "PS5 PRO" badge. Returns its rect.
pub fn pro_badge(p: &Painter, min: Pos2, style: BadgeStyle, anchor_right: bool) -> Rect {
    let (font, track, pad) = match style {
        BadgeStyle::Outline => (theme::inter(11.0, Weight::Bold), 0.14, vec2(9.0, 5.0)),
        BadgeStyle::OnArt => (theme::inter(11.0, Weight::Bold), 0.12, vec2(8.0, 4.0)),
    };
    let color = match style {
        BadgeStyle::Outline => theme::ACCENT,
        BadgeStyle::OnArt => theme::WHITE,
    };
    let g = text(p, "PS5 PRO", font, color, track, None, None);
    let size = g.size() + pad * 2.0;
    let min = if anchor_right {
        min - vec2(size.x, 0.0)
    } else {
        min
    };
    let rect = Rect::from_min_size(min, size);
    match style {
        BadgeStyle::Outline => {
            p.rect_stroke(rect, 6, Stroke::new(1.0, theme::ACCENT), StrokeKind::Inside);
        }
        BadgeStyle::OnArt => {
            p.rect_filled(rect, 6, Color32::from_black_alpha(140));
        }
    }
    p.galley(rect.min + pad, g, color);
    rect
}

/// 4 px progress bar.
pub fn progress_bar(p: &Painter, rect: Rect, frac: f32) {
    p.rect_filled(rect, 4, theme::white_a(12));
    let frac = frac.clamp(0.0, 1.0);
    if frac > 0.0 {
        let mut fill = rect;
        fill.set_width((rect.width() * frac).max(rect.height()));
        p.rect_filled(fill, 4, theme::ACCENT);
    }
}

/// On/off switch (48×28). Returns the response; flips `on` when clicked.
pub fn switch(ui: &mut Ui, pos: Pos2, on: &mut bool, label: &str) -> Response {
    let rect = Rect::from_min_size(pos, vec2(48.0, 28.0));
    let id = ui.scope_id().with(("switch", label));
    let mut resp = ui.interact(rect, id, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(id, *on, 0.15);
    let p = ui.painter();
    p.rect_filled(
        rect,
        theme::PILL,
        lerp_color(theme::TRACK_OFF, theme::ACCENT, t),
    );
    let x = egui::lerp((rect.min.x + 14.0)..=(rect.max.x - 14.0), t);
    p.circle_filled(pos2(x, rect.center().y), 11.0, Color32::WHITE);
    let on_now = *on;
    let label = label.to_owned();
    resp.widget_info(move || egui::WidgetInfo::selected(Role::Switch, true, on_now, label.clone()));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Segmented icon toggle (shelf/list). Returns the newly picked index, if any.
pub fn segmented_icons(
    ui: &mut Ui,
    min: Pos2,
    items: &[(Icon, &str)],
    selected: usize,
) -> Option<usize> {
    let seg = vec2(36.0, 30.0);
    let rect = Rect::from_min_size(min, vec2(seg.x * items.len() as f32 + 6.0, seg.y + 6.0));
    ui.painter()
        .rect_filled(rect, theme::PILL, theme::white_a(6));
    let mut picked = None;
    for (i, (icon, label)) in items.iter().enumerate() {
        let r = Rect::from_min_size(rect.min + vec2(3.0 + seg.x * i as f32, 3.0), seg);
        let id = ui.scope_id().with(("seg", *label));
        let resp = ui.interact(r, id, Sense::click());
        let on = i == selected;
        let p = ui.painter();
        if on {
            p.rect_filled(r, theme::PILL, theme::white_a(14));
        } else if resp.hovered() {
            p.rect_filled(r, theme::PILL, theme::white_a(6));
        }
        let color = if on { theme::WHITE } else { theme::TEXT_MUTED };
        icons::paint(p, *icon, r, 16.0, color);
        let l = (*label).to_owned();
        resp.widget_info(move || egui::WidgetInfo::selected(Role::Button, true, on, l.clone()));
        if resp
            .on_hover_text(*label)
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            picked = Some(i);
        }
    }
    picked
}

/// Uppercase tracked label (11 px, subtle) used above values.
pub fn caps_label(p: &Painter, s: &str) -> Arc<Galley> {
    text(
        p,
        &s.to_uppercase(),
        theme::inter(11.0, Weight::Medium),
        theme::TEXT_SUBTLE,
        0.12,
        None,
        None,
    )
}

/// A card frame painted at `rect` (surface fill, hairline, radius).
pub fn card(p: &Painter, rect: Rect, radius: u8) {
    p.rect(
        rect,
        CornerRadius::same(radius),
        theme::SURFACE,
        Stroke::new(1.0, theme::white_a(7)),
        StrokeKind::Inside,
    );
}

/// Unique id helper for widgets painted at computed rects.
pub fn id_at(salt: &str, rect: Rect) -> Id {
    Id::unique((salt, rect.min.x as i32, rect.min.y as i32))
}
