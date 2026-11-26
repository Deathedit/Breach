//! Stroke icons from the canvas, drawn with the painter on a 24-unit grid.

use std::f32::consts::{PI, TAU};

use egui::epaint::{CubicBezierShape, PathShape, PathStroke};
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Logo,
    Search,
    Refresh,
    Play,
    Sliders,
    Patches,
    Trophy,
    Grid,
    List,
    Folder,
    Close,
    Terminal,
    Download,
    ChevronDown,
}

struct Pen<'a> {
    painter: &'a Painter,
    origin: Pos2,
    scale: f32,
    stroke: Stroke,
}

impl Pen<'_> {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }

    fn line(&self, pts: &[(f32, f32)]) {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.p(x, y)).collect();
        self.painter
            .add(PathShape::line(pts, PathStroke::from(self.stroke)));
    }

    fn closed(&self, pts: &[(f32, f32)]) {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.p(x, y)).collect();
        self.painter
            .add(PathShape::closed_line(pts, PathStroke::from(self.stroke)));
    }

    fn circle(&self, cx: f32, cy: f32, r: f32) {
        self.painter
            .circle_stroke(self.p(cx, cy), r * self.scale, self.stroke);
    }

    /// Points along an arc (angles in radians, y down).
    fn arc_pts(&self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Vec<(f32, f32)> {
        let n = ((a1 - a0).abs() / 0.15).ceil().max(2.0) as usize;
        (0..=n)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / n as f32;
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect()
    }

    fn cubic(&self, a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) {
        self.painter.add(CubicBezierShape::from_points_stroke(
            [
                self.p(a.0, a.1),
                self.p(b.0, b.1),
                self.p(c.0, c.1),
                self.p(d.0, d.1),
            ],
            false,
            Color32::TRANSPARENT,
            self.stroke,
        ));
    }

    fn rrect(&self, x: f32, y: f32, w: f32, h: f32) {
        let r = Rect::from_min_size(self.p(x, y), vec2(w, h) * self.scale);
        self.painter.rect_stroke(
            r,
            (self.scale * 1.0) as u8,
            self.stroke,
            egui::StrokeKind::Middle,
        );
    }
}

/// Paint `icon` centred in `rect` at `size` px, stroke width scaled from 2/24.
pub fn paint(painter: &Painter, icon: Icon, rect: Rect, size: f32, color: Color32) {
    let grid = if icon == Icon::Logo { 28.0 } else { 24.0 };
    let scale = size / grid;
    let width = if icon == Icon::Logo { 2.4 } else { 2.0 } * scale;
    let origin = rect.center() - Vec2::splat(size / 2.0);
    let pen = Pen {
        painter,
        origin,
        scale,
        stroke: Stroke::new(width, color),
    };
    match icon {
        Icon::Logo => {
            pen.line(&[(3.0, 22.0), (25.0, 22.0)]);
            // M8 22 c0-8 4-14 13-17 -3 4-4 9-4 17
            pen.cubic((8.0, 22.0), (8.0, 14.0), (12.0, 8.0), (21.0, 5.0));
            pen.cubic((21.0, 5.0), (18.0, 9.0), (17.0, 14.0), (17.0, 22.0));
        }
        Icon::Search => {
            pen.circle(11.0, 11.0, 7.0);
            pen.line(&[(20.0, 20.0), (16.5, 16.5)]);
        }
        Icon::Refresh => {
            let end = TAU - (5.7f32).atan2(5.6);
            pen.line(&pen.arc_pts(12.0, 12.0, 8.0, 0.0, end));
            pen.line(&[(20.0, 4.0), (20.0, 9.0), (15.0, 9.0)]);
        }
        Icon::Play => {
            let pts = vec![pen.p(7.0, 4.0), pen.p(20.0, 12.0), pen.p(7.0, 20.0)];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Sliders => {
            pen.line(&[(4.0, 6.0), (13.0, 6.0)]);
            pen.line(&[(17.0, 6.0), (20.0, 6.0)]);
            pen.line(&[(4.0, 12.0), (7.0, 12.0)]);
            pen.line(&[(11.0, 12.0), (20.0, 12.0)]);
            pen.line(&[(4.0, 18.0), (15.0, 18.0)]);
            pen.line(&[(19.0, 18.0), (20.0, 18.0)]);
            pen.circle(15.0, 6.0, 2.0);
            pen.circle(9.0, 12.0, 2.0);
            pen.circle(17.0, 18.0, 2.0);
        }
        Icon::Patches => {
            pen.line(&[
                (13.0, 4.0),
                (6.0, 4.0),
                (6.0, 20.0),
                (18.0, 20.0),
                (18.0, 13.0),
            ]);
            pen.closed(&[
                (18.0, 3.0),
                (21.0, 6.0),
                (14.0, 13.0),
                (11.0, 13.0),
                (11.0, 10.0),
            ]);
        }
        Icon::Trophy => {
            let mut cup = vec![(8.0, 9.0), (8.0, 4.0), (16.0, 4.0), (16.0, 9.0)];
            cup.extend(pen.arc_pts(12.0, 9.0, 4.0, 0.0, PI));
            pen.line(&cup);
            // Handles: M8 6H5 a3 3 0 0 0 3 4, and the mirror.
            pen.line(&[(8.0, 6.0), (5.0, 6.0)]);
            pen.cubic((5.0, 6.0), (5.0, 8.4), (6.4, 10.0), (8.0, 10.0));
            pen.line(&[(16.0, 6.0), (19.0, 6.0)]);
            pen.cubic((19.0, 6.0), (19.0, 8.4), (17.6, 10.0), (16.0, 10.0));
            pen.line(&[(12.0, 13.0), (12.0, 17.0)]);
            pen.line(&[(9.0, 20.0), (15.0, 20.0)]);
        }
        Icon::Grid => {
            for (x, y) in [(4.0, 4.0), (14.0, 4.0), (4.0, 14.0), (14.0, 14.0)] {
                pen.rrect(x, y, 6.0, 6.0);
            }
        }
        Icon::List => {
            for y in [6.0, 12.0, 18.0] {
                pen.line(&[(9.0, y), (20.0, y)]);
                pen.line(&[(4.0, y), (5.0, y)]);
            }
        }
        Icon::Folder => {
            pen.closed(&[
                (3.0, 6.0),
                (9.0, 6.0),
                (11.0, 8.0),
                (21.0, 8.0),
                (21.0, 19.0),
                (3.0, 19.0),
            ]);
        }
        Icon::Close => {
            pen.line(&[(6.0, 6.0), (18.0, 18.0)]);
            pen.line(&[(18.0, 6.0), (6.0, 18.0)]);
        }
        Icon::Terminal => {
            pen.line(&[(5.0, 7.0), (10.0, 12.0), (5.0, 17.0)]);
            pen.line(&[(12.0, 17.0), (19.0, 17.0)]);
        }
        Icon::Download => {
            pen.line(&[(12.0, 4.0), (12.0, 15.0)]);
            pen.line(&[(7.0, 10.0), (12.0, 15.0), (17.0, 10.0)]);
            pen.line(&[(5.0, 20.0), (19.0, 20.0)]);
        }
        Icon::ChevronDown => {
            pen.line(&[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)]);
        }
    }
}
