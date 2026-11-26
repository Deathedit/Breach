//! Trophies: totals across the library, and one game's list with earned state.

use breach_core::library::Game;
use breach_core::trophies::{Grade, Summary, Trophy};
use egui::epaint::RectShape;
use egui::{Align2, Color32, CursorIcon, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::app::BreachApp;
use crate::theme::{self, Weight};
use crate::trophy_data::format_date;
use crate::widgets::{self, CoverArt, Icon, Pill, PillKind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Earned,
    Locked,
}

const TIERS: [(&str, Color32); 4] = [
    ("Platinum", theme::TROPHY_PLATINUM),
    ("Gold", theme::TROPHY_GOLD),
    ("Silver", theme::TROPHY_SILVER),
    ("Bronze", theme::TROPHY_BRONZE),
];

fn grade_color(g: Grade) -> Color32 {
    g.index().map_or(theme::TEXT_SUBTLE, |i| TIERS[i].1)
}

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

    // Which game the panel shows.
    let with_sets: Vec<Game> = app
        .games
        .iter()
        .filter(|g| app.trophy_sets.contains_key(&g.path))
        .cloned()
        .collect();
    let current = app
        .trophy_game
        .clone()
        .filter(|k| app.trophy_sets.contains_key(k))
        .or_else(|| {
            app.selected
                .clone()
                .filter(|k| app.trophy_sets.contains_key(k))
        })
        .or_else(|| with_sets.first().map(|g| g.path.clone()));

    // Library totals.
    let mut total = Summary::default();
    for g in &with_sets {
        if let Some(set) = app.trophy_sets.get(&g.path) {
            let s = set.summary(app.earned.get(&g.path));
            total.earned += s.earned;
            total.total += s.total;
            for i in 0..4 {
                total.earned_by_grade[i] += s.earned_by_grade[i];
                total.total_by_grade[i] += s.total_by_grade[i];
            }
        }
    }
    let card = Rect::from_min_size(
        pos2(aside.min.x, aside.min.y + h.size().y + 20.0),
        vec2(aside.width(), 200.0),
    );
    summary_card(&p, card, &total, with_sets.len());

    // Game list.
    let list = Rect::from_min_max(pos2(aside.min.x, card.max.y + 20.0), aside.max);
    let mut clicked = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("trophy-games")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for g in &with_sets {
                    let on = current.as_ref() == Some(&g.path);
                    if game_row(app, ui, g, on) {
                        clicked = Some(g.path.clone());
                    }
                    ui.add_space(10.0);
                }
                if with_sets.is_empty() {
                    let msg = if app.games.is_empty() {
                        "No games in the library yet."
                    } else if app.scanning {
                        "Reading trophy lists…"
                    } else {
                        "None of your games has a trophy list."
                    };
                    ui.label(
                        egui::RichText::new(msg)
                            .font(theme::inter(14.0, Weight::Regular))
                            .color(theme::TEXT_SUBTLE),
                    );
                }
            });
    });
    if let Some(k) = clicked {
        app.trophy_game = Some(k);
    }

    // Main panel.
    let panel = Rect::from_min_max(pos2(aside.max.x + 32.0, body.min.y), body.max);
    widgets::card(&p, panel, theme::CARD_RADIUS);
    let game = current.and_then(|k| app.games.iter().find(|g| g.path == k).cloned());
    match game {
        Some(game) => game_panel(app, ui, panel, &game),
        None => {
            let c = panel.center();
            let ir = Rect::from_center_size(c - vec2(0.0, 48.0), vec2(48.0, 48.0));
            widgets::icons::paint(&p, Icon::Trophy, ir, 48.0, theme::TROPHY_PLATINUM);
            p.text(
                c + vec2(0.0, 8.0),
                Align2::CENTER_CENTER,
                "No trophy lists yet",
                theme::sora(24.0, Weight::Bold),
                theme::TEXT,
            );
        }
    }
}

fn summary_card(p: &egui::Painter, card: Rect, total: &Summary, games: usize) {
    widgets::card(p, card, theme::CARD_RADIUS_SMALL);
    let big = widgets::text(
        p,
        &total.earned.to_string(),
        theme::sora(48.0, Weight::Bold),
        theme::TEXT,
        0.0,
        None,
        None,
    );
    p.galley(card.min + vec2(22.0, 22.0), big.clone(), theme::TEXT);
    let sub = format!(
        "of {} earned across {games} game{}",
        total.total,
        if games == 1 { "" } else { "s" }
    );
    let s = widgets::text(
        p,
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
    let tw = (card.width() - 44.0 - 24.0) / 4.0;
    for (i, (name, color)) in TIERS.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(
                card.min.x + 22.0 + i as f32 * (tw + 8.0),
                card.max.y - 22.0 - 76.0,
            ),
            vec2(tw, 76.0),
        );
        p.rect_filled(r, 12, theme::white_a(4));
        let ir = Rect::from_center_size(pos2(r.center().x, r.min.y + 20.0), vec2(20.0, 20.0));
        widgets::icons::paint(p, Icon::Trophy, ir, 20.0, *color);
        p.text(
            pos2(r.center().x, r.min.y + 44.0),
            Align2::CENTER_CENTER,
            total.earned_by_grade[i].to_string(),
            theme::inter(16.0, Weight::Bold),
            theme::TEXT,
        );
        p.text(
            pos2(r.center().x, r.min.y + 63.0),
            Align2::CENTER_CENTER,
            *name,
            theme::inter(11.0, Weight::Regular),
            theme::TEXT_MUTED,
        );
    }
}

/// One game in the aside list. Returns true when clicked.
fn game_row(app: &BreachApp, ui: &mut Ui, g: &Game, on: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 80.0), Sense::click());
    let p = ui.painter();
    if on {
        p.rect(
            r,
            16,
            theme::with_alpha(theme::ACCENT, 0.08),
            Stroke::new(1.0, theme::with_alpha(theme::ACCENT, 0.5)),
            StrokeKind::Inside,
        );
    } else {
        let a = if resp.hovered() { 14 } else { 7 };
        p.rect_stroke(
            r,
            16,
            Stroke::new(1.0, theme::white_a(a)),
            StrokeKind::Inside,
        );
    }
    let thumb = Rect::from_min_size(r.min + vec2(12.0, 12.0), vec2(56.0, 56.0));
    let art = app.art.get(&g.path).and_then(|a| a.cover.as_ref());
    widgets::paint_cover(
        p,
        thumb,
        12,
        &CoverArt {
            texture: art,
            title: "",
        },
        egui::epaint::Shadow::NONE,
    );
    let text_w = r.width() - 100.0;
    let t = widgets::text_elided(
        p,
        &g.title,
        theme::inter(15.0, Weight::SemiBold),
        theme::TEXT,
        text_w,
    );
    p.galley(pos2(thumb.max.x + 14.0, r.min.y + 16.0), t, theme::TEXT);
    let s = app
        .trophy_sets
        .get(&g.path)
        .map(|set| set.summary(app.earned.get(&g.path)))
        .unwrap_or_default();
    widgets::progress_bar(
        p,
        Rect::from_min_size(pos2(thumb.max.x + 14.0, r.min.y + 41.0), vec2(text_w, 4.0)),
        s.percent() as f32 / 100.0,
    );
    let line = format!("{} / {} · {}%", s.earned, s.total, s.percent());
    let lg = widgets::text(
        p,
        &line,
        theme::inter(12.0, Weight::Regular),
        theme::TEXT_MUTED,
        0.0,
        None,
        None,
    );
    p.galley(
        pos2(thumb.max.x + 14.0, r.min.y + 51.0),
        lg,
        theme::TEXT_MUTED,
    );
    let label = format!("{}: {line}", g.title);
    resp.widget_info(move || {
        egui::WidgetInfo::selected(egui::accesskit::Role::Button, true, on, label.clone())
    });
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn game_panel(app: &mut BreachApp, ui: &mut Ui, panel: Rect, game: &Game) {
    app.request_trophy_icons(game);
    let p = ui.painter().clone();
    let Some(set) = app.trophy_sets.get(&game.path).cloned() else {
        return;
    };
    let earned = app.earned.get(&game.path).cloned();
    let summary = set.summary(earned.as_ref());
    let icons = app.trophy_icons.get(&game.path);

    // Header: set icon (or cover), title, progress, filter.
    let inner = panel.shrink2(vec2(32.0, 28.0));
    let icon_r = Rect::from_min_size(inner.min, vec2(96.0, 96.0));
    match icons.and_then(|i| i.set.as_ref()) {
        Some(tex) => paint_texture(&p, icon_r, 18, tex.id(), Color32::WHITE),
        None => widgets::paint_cover(
            &p,
            icon_r,
            18,
            &CoverArt {
                texture: app.art.get(&game.path).and_then(|a| a.cover.as_ref()),
                title: &game.title,
            },
            egui::epaint::Shadow::NONE,
        ),
    }
    let tx = icon_r.max.x + 22.0;
    let filter_w = 270.0;
    let title = widgets::text_elided(
        &p,
        &game.title,
        theme::sora(28.0, Weight::Bold),
        theme::TEXT,
        inner.max.x - tx - filter_w - 16.0,
    );
    p.galley(pos2(tx, icon_r.min.y + 2.0), title.clone(), theme::TEXT);
    let line = format!(
        "{} of {} trophies · {}%",
        summary.earned,
        summary.total,
        summary.percent()
    );
    let lg = widgets::text(
        &p,
        &line,
        theme::inter(14.0, Weight::Regular),
        theme::TEXT_MUTED,
        0.0,
        None,
        None,
    );
    let ly = icon_r.min.y + 2.0 + title.size().y + 6.0;
    p.galley(pos2(tx, ly), lg.clone(), theme::TEXT_MUTED);
    let bar_w = (inner.max.x - tx - filter_w - 16.0).min(420.0);
    let bar_y = ly + lg.size().y + 10.0;
    widgets::progress_bar(
        &p,
        Rect::from_min_size(pos2(tx, bar_y), vec2(bar_w, 6.0)),
        summary.percent() as f32 / 100.0,
    );
    // Per-grade chips.
    let mut cx = tx;
    // Grade chips sit 16 px under the bar (chip text is ~16 px tall).
    let cy = bar_y + 6.0 + 16.0 + 8.0;
    for (i, (_, color)) in TIERS.iter().enumerate() {
        if summary.total_by_grade[i] == 0 {
            continue;
        }
        let ir = Rect::from_center_size(pos2(cx + 8.0, cy), vec2(16.0, 16.0));
        widgets::icons::paint(&p, Icon::Trophy, ir, 16.0, *color);
        let t = format!(
            "{} / {}",
            summary.earned_by_grade[i], summary.total_by_grade[i]
        );
        let g = widgets::text(
            &p,
            &t,
            theme::inter(13.0, Weight::SemiBold),
            theme::TEXT_SECONDARY,
            0.0,
            None,
            None,
        );
        p.galley(
            pos2(cx + 22.0, cy - g.size().y / 2.0),
            g.clone(),
            theme::TEXT,
        );
        cx += 22.0 + g.size().x + 20.0;
    }

    // Filter.
    let mut fx = inner.max.x;
    let mut pick = None;
    for (f, label) in [
        (Filter::Locked, "Locked"),
        (Filter::Earned, "Earned"),
        (Filter::All, "All"),
    ] {
        let pill = Pill::new(
            label,
            if app.trophy_filter == f {
                PillKind::Light
            } else {
                PillKind::Ghost
            },
        )
        .height(36.0)
        .pad(16.0, 16.0)
        .font(theme::inter(13.0, Weight::SemiBold));
        fx -= pill.width(ui);
        if pill.show_at(ui, pos2(fx, inner.min.y)).clicked() {
            pick = Some(f);
        }
        fx -= 4.0;
    }
    if let Some(f) = pick {
        app.trophy_filter = f;
    }

    let head_bottom = icon_r.max.y.max(cy + 8.0) + 24.0;
    p.hline(
        panel.x_range(),
        head_bottom,
        Stroke::new(1.0, theme::white_a(6)),
    );

    let list = Rect::from_min_max(
        pos2(inner.min.x, head_bottom + 8.0),
        pos2(inner.max.x, panel.max.y - 16.0),
    );
    let filter = app.trophy_filter;
    let shown: Vec<&Trophy> = set
        .trophies
        .iter()
        .filter(|t| {
            let got = earned.as_ref().is_some_and(|e| e.is_unlocked(t.id));
            match filter {
                Filter::All => true,
                Filter::Earned => got,
                Filter::Locked => !got,
            }
        })
        .collect();
    let icons = app.trophy_icons.get(&game.path);
    ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
        egui::ScrollArea::vertical()
            .id_salt(("trophy-list", &game.path))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if earned.is_none() && filter != Filter::Locked {
                    note(ui, app.earned.file(&game.path));
                }
                for t in &shown {
                    let tex = icons.and_then(|i| i.by_id.get(&t.id));
                    trophy_row(ui, t, earned.as_ref(), tex);
                }
                if shown.is_empty() {
                    ui.add_space(24.0);
                    let msg = match filter {
                        Filter::Earned => "Nothing earned yet.",
                        _ => "Every trophy is earned.",
                    };
                    ui.label(
                        egui::RichText::new(msg)
                            .font(theme::inter(14.0, Weight::Regular))
                            .color(theme::TEXT_SUBTLE),
                    );
                }
            });
    });
}

/// "Nothing earned yet" hint, with the unlock file's path on hover.
fn note(ui: &mut Ui, file: Option<&std::path::Path>) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r.shrink2(vec2(0.0, 4.0)), 12, theme::white_a(4));
    let g = widgets::text(
        p,
        "No trophies earned yet. Unlocks show up here while you play.",
        theme::inter(13.0, Weight::Regular),
        theme::TEXT_MUTED,
        0.0,
        None,
        None,
    );
    p.galley(
        pos2(r.min.x + 16.0, r.center().y - g.size().y / 2.0),
        g,
        theme::TEXT_MUTED,
    );
    if let Some(f) = file {
        resp.on_hover_text(format!("Read from {}", f.display()));
    }
}

fn paint_texture(p: &egui::Painter, rect: Rect, radius: u8, id: egui::TextureId, tint: Color32) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    p.add(RectShape::filled(rect, radius, tint).with_texture(id, uv));
}

fn trophy_row(
    ui: &mut Ui,
    t: &Trophy,
    earned: Option<&breach_core::trophies::Earned>,
    tex: Option<&egui::TextureHandle>,
) {
    // Leave room for the scrollbar on the right.
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 16.0, 80.0), Sense::hover());
    let p = ui.painter();
    p.hline(
        r.x_range(),
        r.max.y - 0.5,
        Stroke::new(1.0, theme::white_a(5)),
    );
    let got = earned.is_some_and(|e| e.is_unlocked(t.id));
    let secret = t.hidden && !got;

    // Icon: full colour when earned, dimmed when locked.
    let ir = Rect::from_min_size(pos2(r.min.x, r.center().y - 28.0), vec2(56.0, 56.0));
    match tex {
        Some(tex) if !secret => {
            let tint = if got {
                Color32::WHITE
            } else {
                Color32::from_white_alpha(70)
            };
            paint_texture(p, ir, 12, tex.id(), tint);
        }
        _ => {
            p.rect_filled(ir, 12, theme::white_a(5));
            let c = if secret {
                theme::TEXT_SUBTLE
            } else {
                grade_color(t.grade)
            };
            let tr = Rect::from_center_size(ir.center(), vec2(24.0, 24.0));
            widgets::icons::paint(p, Icon::Trophy, tr, 24.0, c);
        }
    }

    // Right column: grade, then date or progress.
    let col_w = 180.0;
    let rx = r.max.x - col_w;
    let gc = grade_color(t.grade);
    let gi = Rect::from_min_size(pos2(r.max.x - 16.0, r.min.y + 20.0), vec2(16.0, 16.0));
    widgets::icons::paint(p, Icon::Trophy, gi, 16.0, gc);
    p.text(
        pos2(gi.min.x - 6.0, gi.center().y),
        Align2::RIGHT_CENTER,
        t.grade.label(),
        theme::inter(13.0, Weight::SemiBold),
        gc,
    );
    let below = pos2(r.max.x, r.min.y + 50.0);
    let progress = earned.and_then(|e| e.progress(t));
    if got {
        let when = earned.and_then(|e| e.unlocked_unix(t.id)).map_or_else(
            || "Earned".to_owned(),
            |u| format!("Earned {}", format_date(u)),
        );
        p.text(
            below,
            Align2::RIGHT_CENTER,
            when,
            theme::inter(12.0, Weight::Regular),
            theme::STATUS_IN_GAME,
        );
    } else if let (Some(target), Some(done)) = (t.target, progress) {
        let bar = Rect::from_min_size(pos2(rx + 40.0, below.y - 2.0), vec2(col_w - 110.0, 4.0));
        widgets::progress_bar(p, bar, done as f32 / target.max(1) as f32);
        p.text(
            below,
            Align2::RIGHT_CENTER,
            format!("{done} / {target}"),
            theme::inter(12.0, Weight::SemiBold),
            theme::TEXT_MUTED,
        );
    } else {
        p.text(
            below,
            Align2::RIGHT_CENTER,
            "Locked",
            theme::inter(12.0, Weight::Regular),
            theme::TEXT_SUBTLE,
        );
    }

    // Name and description.
    let tx = ir.max.x + 18.0;
    let tw = rx - tx - 16.0;
    let (name, desc) = if secret {
        (
            "Hidden trophy".to_owned(),
            "Keep playing to reveal this trophy.".to_owned(),
        )
    } else {
        let name = if t.name.is_empty() {
            format!("Trophy {}", t.id)
        } else {
            t.name.clone()
        };
        (name, t.description.clone())
    };
    let name_color = if got {
        theme::TEXT
    } else {
        theme::TEXT_SECONDARY
    };
    let ng = widgets::text_elided(
        p,
        &name,
        theme::inter(15.0, Weight::SemiBold),
        name_color,
        tw,
    );
    let dg = widgets::text(
        p,
        &desc,
        theme::inter(13.0, Weight::Regular),
        theme::TEXT_MUTED,
        0.0,
        Some(tw),
        None,
    );
    let block = ng.size().y + 4.0 + dg.size().y.min(36.0);
    let top = r.center().y - block / 2.0;
    p.galley(pos2(tx, top), ng, name_color);
    p.with_clip_rect(Rect::from_min_size(pos2(tx, top), vec2(tw, block + 2.0)))
        .galley(
            pos2(tx, top + block - dg.size().y.min(36.0)),
            dg,
            theme::TEXT_MUTED,
        );
}
