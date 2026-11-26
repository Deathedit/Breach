//! Trophies: placeholder in the canvas layout until trophy parsing and earned state land (phase 6).

use egui::{Rect, Ui, pos2, vec2};

use crate::app::BreachApp;
use crate::theme::{self, Weight};
use crate::widgets::{self, CoverArt, Icon};

pub fn show(app: &mut BreachApp, ui: &mut Ui, area: Rect) {
    let p = ui.painter().clone();
    let right = app.header(ui, area);
    app.profile_chip(ui, right.max.x, right.min.y);

    let body = Rect::from_min_max(
        pos2(
            area.min.x + theme::GUTTER,
            right.max.y + theme::TOP_BAR_PAD + 8.0,
        ),
        pos2(area.max.x - theme::GUTTER, area.max.y - 32.0),
    );
    let aside = Rect::from_min_size(body.min, vec2(360.0, body.height()));
    let h = widgets::text(
        &p,
        "Trophies",
        theme::sora(44.0, Weight::ExtraBold),
        theme::TEXT,
        -0.03,
        None,
        None,
    );
    p.galley(aside.min, h.clone(), theme::TEXT);

    // Summary card.
    let card = Rect::from_min_size(
        pos2(aside.min.x, aside.min.y + h.size().y + 20.0),
        vec2(aside.width(), 200.0),
    );
    widgets::card(&p, card, theme::CARD_RADIUS_SMALL);
    let big = widgets::text(
        &p,
        "—",
        theme::sora(48.0, Weight::Bold),
        theme::TEXT,
        0.0,
        None,
        None,
    );
    p.galley(card.min + vec2(22.0, 22.0), big.clone(), theme::TEXT);
    let n = app.games.len();
    let sub = format!("earned across {n} game{}", if n == 1 { "" } else { "s" });
    let s = widgets::text(
        &p,
        &sub,
        theme::inter(14.0, Weight::Regular),
        theme::TEXT_MUTED,
        0.0,
        None,
        None,
    );
    p.galley(
        pos2(
            card.min.x + 22.0 + big.size().x + 10.0,
            card.min.y + 22.0 + big.size().y - s.size().y - 6.0,
        ),
        s,
        theme::TEXT_MUTED,
    );
    let tiers = [
        ("Platinum", theme::TROPHY_PLATINUM),
        ("Gold", theme::TROPHY_GOLD),
        ("Silver", theme::TROPHY_SILVER),
        ("Bronze", theme::TROPHY_BRONZE),
    ];
    let tw = (card.width() - 44.0 - 24.0) / 4.0;
    for (i, (name, color)) in tiers.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(
                card.min.x + 22.0 + i as f32 * (tw + 8.0),
                card.max.y - 22.0 - 76.0,
            ),
            vec2(tw, 76.0),
        );
        p.rect_filled(r, 12, theme::white_a(4));
        let ir = Rect::from_center_size(pos2(r.center().x, r.min.y + 20.0), vec2(20.0, 20.0));
        widgets::icons::paint(&p, Icon::Trophy, ir, 20.0, *color);
        p.text(
            pos2(r.center().x, r.min.y + 44.0),
            egui::Align2::CENTER_CENTER,
            "–",
            theme::inter(16.0, Weight::Bold),
            theme::TEXT,
        );
        p.text(
            pos2(r.center().x, r.min.y + 63.0),
            egui::Align2::CENTER_CENTER,
            *name,
            theme::inter(11.0, Weight::Regular),
            theme::TEXT_MUTED,
        );
    }

    // Game list.
    let mut y = card.max.y + 20.0;
    for g in &app.games {
        if y + 80.0 > aside.max.y {
            break;
        }
        let r = Rect::from_min_size(pos2(aside.min.x, y), vec2(aside.width(), 80.0));
        p.rect_stroke(
            r,
            16,
            egui::Stroke::new(1.0, theme::white_a(7)),
            egui::StrokeKind::Inside,
        );
        let thumb = Rect::from_min_size(r.min + vec2(12.0, 12.0), vec2(56.0, 56.0));
        let art = app.art.get(&g.path).and_then(|a| a.cover.as_ref());
        widgets::paint_cover(
            &p,
            thumb,
            12,
            &CoverArt {
                texture: art,
                title: "",
            },
            egui::epaint::Shadow::NONE,
        );
        let t = widgets::text_elided(
            &p,
            &g.title,
            theme::inter(15.0, Weight::SemiBold),
            theme::TEXT,
            r.width() - 100.0,
        );
        p.galley(pos2(thumb.max.x + 14.0, r.min.y + 16.0), t, theme::TEXT);
        widgets::progress_bar(
            &p,
            Rect::from_min_size(
                pos2(thumb.max.x + 14.0, r.min.y + 40.0),
                vec2(r.width() - 100.0, 4.0),
            ),
            0.0,
        );
        let line = match app.trophy_totals.get(&g.path) {
            Some(t) => format!("{} · {t} trophies", g.title_id),
            None => g.title_id.clone(),
        };
        let s = widgets::text(
            &p,
            &line,
            theme::inter(12.0, Weight::Regular),
            theme::TEXT_MUTED,
            0.0,
            None,
            None,
        );
        p.galley(
            pos2(thumb.max.x + 14.0, r.min.y + 50.0),
            s,
            theme::TEXT_MUTED,
        );
        y += 90.0;
    }

    // Main panel.
    let panel = Rect::from_min_max(pos2(aside.max.x + 32.0, body.min.y), body.max);
    widgets::card(&p, panel, theme::CARD_RADIUS);
    let c = panel.center();
    let ir = Rect::from_center_size(c - vec2(0.0, 60.0), vec2(48.0, 48.0));
    widgets::icons::paint(&p, Icon::Trophy, ir, 48.0, theme::TROPHY_PLATINUM);
    p.text(
        c,
        egui::Align2::CENTER_CENTER,
        "Trophy lists arrive in phase 6",
        theme::sora(24.0, Weight::Bold),
        theme::TEXT,
    );
    let note = widgets::text(
        &p,
        "Breach will read each game's trophyNN.ucp and the emulator's earned state.",
        theme::inter(14.0, Weight::Regular),
        theme::TEXT_MUTED,
        0.0,
        Some(420.0),
        None,
    );
    p.galley(
        pos2(c.x - note.size().x / 2.0, c.y + 28.0),
        note,
        theme::TEXT_MUTED,
    );
}
