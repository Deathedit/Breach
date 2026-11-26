//! Controls: placeholder until keyboard and gamepad rebinding (phase 5).

use egui::{Rect, Ui, pos2, vec2};

use crate::app::BreachApp;
use crate::theme::{self, Weight};
use crate::widgets;

pub fn show(app: &mut BreachApp, ui: &mut Ui, area: Rect) {
    let p = ui.painter().clone();
    crate::screens::accent_wash(&p, area);
    let right = app.header(ui, area);
    app.profile_chip(ui, right.max.x, right.min.y);

    let body = Rect::from_min_max(
        pos2(
            area.min.x + theme::GUTTER,
            right.max.y + theme::TOP_BAR_PAD + 8.0,
        ),
        pos2(area.max.x - theme::GUTTER, area.max.y - 32.0),
    );
    let h = widgets::text(
        &p,
        "Controls",
        theme::sora(44.0, Weight::ExtraBold),
        theme::TEXT,
        -0.03,
        None,
        None,
    );
    p.galley(body.min, h.clone(), theme::TEXT);
    let sub = widgets::text(
        &p,
        "Keyboard and DualSense bindings",
        theme::inter(14.0, Weight::Regular),
        theme::TEXT_MUTED,
        0.0,
        None,
        None,
    );
    p.galley(
        pos2(body.min.x, body.min.y + h.size().y + 6.0),
        sub,
        theme::TEXT_MUTED,
    );

    let card = Rect::from_min_max(pos2(body.min.x, body.min.y + h.size().y + 40.0), body.max);
    widgets::card(&p, card, theme::CARD_RADIUS);
    let c = card.center();
    p.text(
        c - vec2(0.0, 14.0),
        egui::Align2::CENTER_CENTER,
        "Rebinding arrives in phase 5",
        theme::sora(24.0, Weight::Bold),
        theme::TEXT,
    );
    let s = &app.config.global;
    let line = format!(
        "Keyboard player {} · vibration {}% · speaker {}% · {} custom binding{}",
        s.keyboard_player,
        s.controller_vibration,
        s.controller_volume,
        s.keymap.len(),
        if s.keymap.len() == 1 { "" } else { "s" }
    );
    p.text(
        c + vec2(0.0, 20.0),
        egui::Align2::CENTER_CENTER,
        line,
        theme::inter(14.0, Weight::Regular),
        theme::TEXT_MUTED,
    );
}
