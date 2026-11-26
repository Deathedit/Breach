//! Library: backdrop, hero, shelf/list, footer, and the first-run cards.

use breach_core::library::Game;
use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Align2, Color32, Key, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::app::{self, BreachApp, LibraryView, RuntimeState, Screen};
use crate::theme::{self, Weight};
use crate::widgets::{self, BadgeStyle, CoverArt, Icon, Pill, PillKind};

const TILE: f32 = 168.0;
const TILE_CAPTION: f32 = 10.0 + 38.0;
const LIST_THUMB: f32 = 56.0;
const LIST_COLS: [f32; 6] = [2.4, 1.0, 1.0, 0.8, 1.0, 1.0];

pub fn show(app: &mut BreachApp, ui: &mut Ui, area: Rect) {
    let visible: Vec<Game> = filtered(app);
    keyboard(app, ui, &visible);

    let selected = app.selected_game().cloned();
    backdrop(app, ui, area, selected.as_ref());

    // Header with search, rescan and profile on the right.
    let right = app.header(ui, area);
    header_tools(app, ui, right);

    let footer_h = 44.0;
    let lib_h = 8.0 + 36.0 + 16.0 + TILE + TILE_CAPTION + 4.0 + 22.0;
    let has_games = !app.games.is_empty();
    let lib_top = if has_games {
        area.max.y - footer_h - lib_h
    } else {
        area.max.y - footer_h
    };
    let hero_area = Rect::from_min_max(
        pos2(area.min.x, right.max.y + theme::TOP_BAR_PAD),
        pos2(area.max.x, lib_top),
    );
    hero(app, ui, hero_area, selected.as_ref());

    if has_games {
        let lib = Rect::from_min_max(
            pos2(area.min.x + theme::GUTTER, lib_top + 8.0),
            pos2(area.max.x - theme::GUTTER, area.max.y - footer_h - 22.0),
        );
        library_section(app, ui, lib, &visible);
    }
    app::footer(app, ui, area);
}

fn filtered(app: &BreachApp) -> Vec<Game> {
    let q = app.search.trim().to_lowercase();
    app.games
        .iter()
        .filter(|g| {
            q.is_empty()
                || g.title.to_lowercase().contains(&q)
                || g.title_id.to_lowercase().contains(&q)
        })
        .cloned()
        .collect()
}

/// Left/right moves the selection, Enter plays (unless a text field has focus).
/// A gamepad works too while Breach has focus and no game runs: D-pad or
/// L1/R1 move, Cross plays, Triangle opens Trophies, Square the game's config.
fn keyboard(app: &mut BreachApp, ui: &Ui, visible: &[Game]) {
    // Always drain pad events so presses made in-game don't replay later.
    let pad = app.controls.poll_pad();
    let pad = pad.filter(|_| ui.input(|i| i.focused) && !app.is_running());
    if pad.is_some() {
        ui.ctx().request_repaint();
    }
    let poll_ms = if app.controls.has_pad() { 100 } else { 1000 };
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(poll_ms));
    if ui.ctx().text_edit_focused() || visible.is_empty() {
        return;
    }
    let (mut left, mut right, mut enter) = ui.input(|i| {
        (
            i.key_pressed(Key::ArrowLeft),
            i.key_pressed(Key::ArrowRight),
            i.key_pressed(Key::Enter),
        )
    });
    match pad {
        Some("DpadLeft" | "LeftShoulder") => left = true,
        Some("DpadRight" | "RightShoulder") => right = true,
        Some("South" | "Start") => enter = true,
        Some("North") => app.screen = Screen::Trophies,
        Some("West") if !app.is_running() => {
            if let Some(g) = app.selected_game().cloned() {
                crate::screens::settings::open_for_game(app, &g);
                app.screen = Screen::Settings;
            }
        }
        _ => {}
    }
    let idx = app
        .selected
        .as_ref()
        .and_then(|s| visible.iter().position(|g| &g.path == s));
    if left || right {
        let n = visible.len();
        let next = match idx {
            Some(i) if right => (i + 1).min(n - 1),
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        app.selected = Some(visible[next].path.clone());
    }
    if enter && let Some(i) = idx {
        let g = visible[i].clone();
        app.play(&g);
    }
}

// Backdrop ------------------------------------------------------------------------

fn backdrop(app: &BreachApp, ui: &Ui, area: Rect, game: Option<&Game>) {
    let p = ui.painter();
    let tex = game
        .and_then(|g| app.art.get(&g.path))
        .and_then(|a| a.backdrop.as_ref());
    if let Some(tex) = tex {
        // Cover-fill the window, biased to the right where the hero art sits.
        let [w, h] = tex.size();
        let img_aspect = w as f32 / h.max(1) as f32;
        let area_aspect = area.width() / area.height();
        let uv = if img_aspect > area_aspect {
            let f = area_aspect / img_aspect;
            Rect::from_min_max(pos2(1.0 - f, 0.0), pos2(1.0, 1.0))
        } else {
            let f = img_aspect / area_aspect;
            Rect::from_min_max(pos2(0.0, 0.5 - f / 2.0), pos2(1.0, 0.5 + f / 2.0))
        };
        p.image(tex.id(), area, uv, Color32::WHITE);
    } else {
        // No art yet: the canvas's soft accent glow.
        radial_glow(
            p,
            pos2(
                area.max.x - area.width() * 0.25,
                area.min.y + area.height() * 0.45,
            ),
            area.width() * 0.45,
            theme::with_alpha(theme::ACCENT, 0.07),
        );
    }
    // linear-gradient(90deg, bg 0%, bg/.88 38%, bg/.35 72%, bg/.55 100%)
    h_gradient(
        p,
        area,
        &[(0.0, 1.0), (0.38, 0.88), (0.72, 0.35), (1.0, 0.55)],
    );
    // linear-gradient(0deg, bg 0%, transparent 45%)
    let bottom = Rect::from_min_max(
        pos2(area.min.x, area.max.y - area.height() * 0.45),
        area.max,
    );
    v_gradient(p, bottom, theme::bg_a(0.0), theme::bg_a(1.0));
}

fn h_gradient(p: &egui::Painter, rect: Rect, stops: &[(f32, f32)]) {
    let mut mesh = Mesh::default();
    for (i, &(t, a)) in stops.iter().enumerate() {
        let x = rect.min.x + rect.width() * t;
        let c = theme::bg_a(a);
        mesh.vertices.push(Vertex {
            pos: pos2(x, rect.min.y),
            uv: WHITE_UV,
            color: c,
        });
        mesh.vertices.push(Vertex {
            pos: pos2(x, rect.max.y),
            uv: WHITE_UV,
            color: c,
        });
        if i > 0 {
            let b = (i as u32) * 2;
            mesh.add_triangle(b - 2, b - 1, b);
            mesh.add_triangle(b - 1, b, b + 1);
        }
    }
    p.add(mesh);
}

fn v_gradient(p: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    p.add(mesh);
}

fn radial_glow(p: &egui::Painter, center: egui::Pos2, radius: f32, color: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    let n = 48u32;
    for i in 0..=n {
        let a = std::f32::consts::TAU * i as f32 / n as f32;
        mesh.colored_vertex(
            center + vec2(a.cos(), a.sin() * 0.8) * radius,
            Color32::TRANSPARENT,
        );
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    p.add(mesh);
}

// Header tools ----------------------------------------------------------------------

fn header_tools(app: &mut BreachApp, ui: &mut Ui, right: Rect) {
    let y = right.min.y;
    let profile = app.profile_chip(ui, right.max.x, y);
    let rescan = Rect::from_min_size(pos2(profile.min.x - 12.0 - 44.0, y), vec2(44.0, 44.0));
    let can_rescan = !app.config.launcher.game_folders.is_empty();
    if widgets::icon_button(
        ui,
        rescan,
        Icon::Refresh,
        "Rescan game folders",
        can_rescan && !app.scanning,
    )
    .clicked()
    {
        app.rescan();
    }
    if app.scanning {
        // Spinning arc over the rescan button.
        let t = ui.input(|i| i.time) as f32;
        let p = ui.painter();
        let pts: Vec<_> = (0..=12)
            .map(|i| {
                let a = t * 5.0 + i as f32 * 0.2;
                rescan.center() + vec2(a.cos(), a.sin()) * 21.0
            })
            .collect();
        p.add(egui::Shape::line(pts, Stroke::new(2.0, theme::ACCENT)));
        ui.ctx().request_repaint();
    }

    let w = 280.0f32.min(rescan.min.x - 12.0 - right.min.x).max(160.0);
    let search = Rect::from_min_size(pos2(rescan.min.x - 12.0 - w, y), vec2(w, 44.0));
    let p = ui.painter();
    p.rect(
        search,
        theme::PILL,
        theme::white_a(6),
        Stroke::new(1.0, theme::white_a(10)),
        StrokeKind::Inside,
    );
    let icon = Rect::from_min_size(
        pos2(search.min.x + 16.0, search.center().y - 9.0),
        vec2(18.0, 18.0),
    );
    widgets::icons::paint(p, Icon::Search, icon, 18.0, theme::TEXT_MUTED);
    let field = Rect::from_min_max(
        pos2(icon.max.x + 10.0, search.min.y + 12.0),
        pos2(search.max.x - 16.0, search.max.y - 12.0),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(field), |ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.search)
                .hint_text(
                    egui::RichText::new("Search name or serial")
                        .color(Color32::from_rgb(0x7F, 0x8C, 0x98)),
                )
                .frame(egui::Frame::NONE)
                .font(theme::inter(14.0, Weight::Regular))
                .text_color(theme::TEXT)
                .desired_width(field.width()),
        )
        .on_hover_text("Search games");
    });
}

// Hero --------------------------------------------------------------------------------

fn hero(app: &mut BreachApp, ui: &mut Ui, area: Rect, game: Option<&Game>) {
    let inner = area.shrink2(vec2(theme::GUTTER, 0.0));
    let hero_h = (area.height() - 16.0).clamp(200.0, 360.0);
    let top = area.center().y - hero_h / 2.0;
    let cover_size = hero_h;
    let cover = Rect::from_min_size(
        pos2(inner.max.x - cover_size, top),
        vec2(cover_size, cover_size),
    );
    let left_w = (cover.min.x - 48.0 - inner.min.x).min(660.0);
    let left = Rect::from_min_size(pos2(inner.min.x, top), vec2(left_w, hero_h));

    let runtime_card = !matches!(app.runtime, RuntimeState::Installed(_));
    if runtime_card {
        install_card(app, ui, cover);
    }

    if app.config.launcher.game_folders.is_empty() {
        empty_state(
            app,
            ui,
            left,
            "Add your games",
            "Breach looks for game folders that contain eboot.bin, and for .zar archives. Folders are only read, never changed.",
            true,
        );
        return;
    }
    let Some(game) = game else {
        if app.scanning {
            empty_state(
                app,
                ui,
                left,
                "Scanning…",
                "Looking for games in your folders.",
                false,
            );
        } else if app.games.is_empty() {
            let n = app.config.launcher.game_folders.len();
            let body = format!(
                "Nothing with an eboot.bin or a .zar archive turned up in {n} folder{}.",
                if n == 1 { "" } else { "s" }
            );
            empty_state(app, ui, left, "No games found", &body, true);
        }
        return;
    };

    let pro = app.config.effective(&game.title_id).pro_mode;
    if !runtime_card {
        let art = app.art.get(&game.path).and_then(|a| a.cover.as_ref());
        let p = ui.painter();
        widgets::paint_cover(
            p,
            cover,
            theme::CARD_RADIUS,
            &CoverArt {
                texture: art,
                title: &game.title,
            },
            widgets::hero_shadow(),
        );
        if pro {
            widgets::pro_badge(
                p,
                pos2(cover.max.x - 14.0, cover.min.y + 14.0),
                BadgeStyle::OnArt,
                true,
            );
        }
    }

    hero_text(app, ui, left, game, pro);
}

/// Title block + action row, bottom-aligned so the actions sit level with the cover's bottom.
fn hero_text(app: &mut BreachApp, ui: &mut Ui, left: Rect, game: &Game, pro: bool) {
    let p = ui.painter().clone();
    let status = app.compat.status(&game.title_id);
    let entry = app.compat.get(&game.title_id).cloned();

    // Fit the title: shrink until the block fits the hero height.
    let fixed = 24.0 + 22.0 + 22.0 + 38.0 + 32.0 + theme::PRIMARY_BUTTON_H;
    let mut title = None;
    for size in [76.0, 68.0, 60.0, 52.0, 44.0, 38.0] {
        let g = widgets::text(
            &p,
            &game.title,
            theme::sora(size, Weight::ExtraBold),
            theme::TEXT,
            -0.035,
            Some(left.width()),
            Some(size * 0.98),
        );
        let fits = fixed + g.size().y <= left.height() && g.rows.len() <= 3;
        title = Some(g);
        if fits {
            break;
        }
    }
    let Some(title) = title else { return };

    // Bottom-up layout.
    let actions_y = left.max.y - theme::PRIMARY_BUTTON_H;
    let dl_y = actions_y - 32.0 - 38.0;
    let title_y = dl_y - 22.0 - title.size().y;
    let badges_y = title_y - 22.0 - 24.0;

    // Badges row: PS5 PRO + status.
    let mut x = left.min.x;
    if pro {
        let r = widgets::pro_badge(&p, pos2(x, badges_y), BadgeStyle::Outline, false);
        x = r.max.x + 14.0;
    }
    let sg = widgets::text(
        &p,
        status.label(),
        theme::inter(13.0, Weight::Regular),
        theme::TEXT_SECONDARY,
        0.0,
        None,
        None,
    );
    let srect = Rect::from_min_size(
        pos2(x, badges_y + 12.0 - sg.size().y / 2.0),
        vec2(16.0 + sg.size().x, sg.size().y),
    );
    widgets::status_dot(
        &p,
        pos2(x + 4.0, srect.center().y),
        theme::status_color(status),
    );
    p.galley(pos2(x + 16.0, srect.min.y), sg, theme::TEXT_SECONDARY);
    let hover = entry.map_or_else(|| "No compatibility reports yet".to_owned(), |e| e.comment);
    ui.interact(srect, egui::Id::unique("hero-status"), Sense::hover())
        .on_hover_text(hover);

    p.galley(pos2(left.min.x, title_y), title, theme::TEXT);

    // Serial / Version / Firmware / Size.
    let dl_w = left.width().min(560.0);
    let col = (dl_w - 60.0) / 4.0;
    let size = app::format_size(game.size_bytes);
    let cells = [
        ("Serial", game.title_id.as_str()),
        ("Version", game.version.as_str()),
        ("Firmware", game.firmware.as_str()),
        ("Size", size.as_str()),
    ];
    for (i, (label, value)) in cells.iter().enumerate() {
        let cx = left.min.x + i as f32 * (col + 20.0);
        let l = widgets::caps_label(&p, label);
        p.galley(pos2(cx, dl_y), l, theme::TEXT_SUBTLE);
        let value = if value.is_empty() { "—" } else { value };
        let v = widgets::text_elided(
            &p,
            value,
            theme::inter(15.0, Weight::SemiBold),
            theme::TEXT,
            col,
        );
        p.galley(pos2(cx, dl_y + 13.0 + 6.0), v, theme::TEXT);
    }

    // Action row.
    let mut x = left.min.x;
    let running_this = app
        .running
        .as_ref()
        .is_some_and(|r| r.title_id == game.title_id);
    let play_resp = if running_this {
        Pill::primary_large("Stop", Icon::Close).show_at(ui, pos2(x, actions_y))
    } else {
        let can_play = app.installed().is_some() && !app.is_running();
        let r = Pill::primary_large("Play", Icon::Play)
            .enabled(can_play)
            .show_at(ui, pos2(x, actions_y));
        if !can_play {
            let why = if app.is_running() {
                "Another game is running"
            } else {
                "Install the KytyPS5 runtime first"
            };
            r.clone().on_hover_text(why);
        }
        r
    };
    if play_resp.clicked() {
        if running_this {
            app.stop();
        } else {
            app.play(game);
        }
    }
    x = play_resp.rect.max.x + 12.0;
    let d = theme::PRIMARY_BUTTON_H;
    let btn = |x: f32| Rect::from_min_size(pos2(x, actions_y), vec2(d, d));
    let running = app.is_running();
    let config_label = if running {
        crate::app::LOCKED_HINT
    } else {
        "Game config"
    };
    if widgets::icon_button(ui, btn(x), Icon::Sliders, config_label, !running).clicked() {
        crate::screens::settings::open_for_game(app, game);
        app.screen = Screen::Settings;
    }
    x += d + 12.0;
    widgets::icon_button(ui, btn(x), Icon::Patches, "Patches (coming later)", false);
    x += d + 12.0;
    if widgets::icon_button(ui, btn(x), Icon::Trophy, "Trophies", true).clicked() {
        app.screen = Screen::Trophies;
    }
    x += d + 12.0;
    if !app.log.is_empty() && !app.show_log {
        if widgets::icon_button(ui, btn(x), Icon::Terminal, "Show emulator output", true).clicked()
        {
            app.show_log = true;
        }
        x += d + 12.0;
    }

    // Trophy progress (counts arrive with trophy parsing).
    let tx = x + 12.0;
    if tx + 150.0 <= left.max.x + 40.0 {
        let mut job = egui::text::LayoutJob::default();
        job.append(
            "Trophies ",
            0.0,
            egui::TextFormat {
                font_id: theme::inter(13.0, Weight::Regular),
                color: theme::TEXT_MUTED,
                ..Default::default()
            },
        );
        let count = app.trophy_sets.get(&game.path).map_or_else(
            || "—".to_owned(),
            |set| {
                let s = set.summary(app.earned.get(&game.path));
                format!("{} / {}", s.earned, s.total)
            },
        );
        job.append(
            &count,
            0.0,
            egui::TextFormat {
                font_id: theme::inter(13.0, Weight::SemiBold),
                color: theme::TEXT,
                ..Default::default()
            },
        );
        let g = p.layout_job(job);
        let cy = actions_y + d / 2.0;
        p.galley(pos2(tx, cy - 6.0 - g.size().y), g, theme::TEXT);
        widgets::progress_bar(
            &p,
            Rect::from_min_size(pos2(tx, cy + 4.0), vec2(150.0, 4.0)),
            0.0,
        );
    }
}

fn empty_state(
    app: &mut BreachApp,
    ui: &mut Ui,
    left: Rect,
    title: &str,
    body: &str,
    actions: bool,
) {
    let p = ui.painter().clone();
    let t = widgets::text(
        &p,
        title,
        theme::sora(56.0, Weight::ExtraBold),
        theme::TEXT,
        -0.035,
        Some(left.width()),
        Some(56.0),
    );
    let b = widgets::text(
        &p,
        body,
        theme::inter(16.0, Weight::Regular),
        theme::TEXT_MUTED,
        0.0,
        Some(left.width().min(520.0)),
        Some(24.0),
    );
    let actions_y = left.max.y - theme::PRIMARY_BUTTON_H;
    let body_y = if actions {
        actions_y - 32.0 - b.size().y
    } else {
        left.max.y - b.size().y
    };
    let title_y = body_y - 18.0 - t.size().y;
    p.galley(pos2(left.min.x, title_y), t, theme::TEXT);
    p.galley(pos2(left.min.x, body_y), b, theme::TEXT_MUTED);
    if !actions {
        return;
    }
    let add = Pill::primary_large("Add game folder", Icon::Folder)
        .show_at(ui, pos2(left.min.x, actions_y));
    if add.clicked() {
        app.pick_folder();
    }
    if !app.config.launcher.game_folders.is_empty() {
        let r = Pill::new("Rescan", PillKind::Secondary)
            .icon(Icon::Refresh)
            .height(theme::PRIMARY_BUTTON_H)
            .pad(22.0, 26.0)
            .show_at(ui, pos2(add.rect.max.x + 12.0, actions_y));
        if r.clicked() {
            app.rescan();
        }
    }
}

/// First-run card in place of the hero cover: install the runtime, with progress.
fn install_card(app: &mut BreachApp, ui: &mut Ui, rect: Rect) {
    let p = ui.painter().clone();
    p.add(widgets::hero_shadow().as_shape(rect, egui::CornerRadius::same(theme::CARD_RADIUS)));
    widgets::card(&p, rect, theme::CARD_RADIUS);
    let pad = 28.0;
    let inner = rect.shrink(pad);
    let mut y = inner.min.y;
    let icon = Rect::from_min_size(pos2(inner.min.x, y), vec2(44.0, 44.0));
    p.rect_filled(icon, 12, theme::with_alpha(theme::ACCENT, 0.12));
    widgets::icons::paint(&p, Icon::Download, icon, 22.0, theme::ACCENT);
    y += 44.0 + 18.0;
    let t = widgets::text(
        &p,
        "KytyPS5 runtime",
        theme::sora(24.0, Weight::Bold),
        theme::TEXT,
        -0.02,
        Some(inner.width()),
        None,
    );
    p.galley(pos2(inner.min.x, y), t.clone(), theme::TEXT);
    y += t.size().y + 10.0;

    let (body, button, progress) = match &app.runtime {
        RuntimeState::Detecting => ("Checking for an installed runtime…".to_owned(), None, None),
        RuntimeState::Missing => ("Breach runs games with the official KytyPS5 release. It downloads it from GitHub and checks its SHA-256 before installing.".to_owned(), Some("Install KytyPS5"), None),
        RuntimeState::Installing(pr) => (pr.as_ref().map_or_else(|| "Asking GitHub for the latest release…".to_owned(), app::stage_label), None, Some(pr.and_then(|p| p.total.filter(|t| *t > 0).map(|t| p.done as f32 / t as f32)).unwrap_or(0.0))),
        RuntimeState::Failed(e) => (format!("Install failed: {e}"), Some("Try again"), None),
        RuntimeState::Installed(_) => return,
    };
    let b = widgets::text(
        &p,
        &body,
        theme::inter(14.0, Weight::Regular),
        theme::TEXT_MUTED,
        0.0,
        Some(inner.width()),
        Some(21.0),
    );
    p.galley(pos2(inner.min.x, y), b, theme::TEXT_MUTED);

    if let Some(frac) = progress {
        widgets::progress_bar(
            &p,
            Rect::from_min_size(
                pos2(inner.min.x, inner.max.y - 4.0),
                vec2(inner.width(), 4.0),
            ),
            frac,
        );
        ui.ctx().request_repaint();
    }
    if let Some(label) = button {
        let pill = Pill::new(label, PillKind::Primary)
            .icon(Icon::Download)
            .pad(18.0, 22.0);
        if pill
            .show_at(ui, pos2(inner.min.x, inner.max.y - theme::CONTROL_H))
            .clicked()
        {
            app.install_runtime();
        }
    }
}

// Library section ----------------------------------------------------------------------

fn library_section(app: &mut BreachApp, ui: &mut Ui, rect: Rect, visible: &[Game]) {
    let p = ui.painter().clone();
    let head_h = 36.0;
    let h = widgets::text(
        &p,
        "Library",
        theme::sora(17.0, Weight::SemiBold),
        theme::TEXT,
        0.0,
        None,
        None,
    );
    p.galley(
        pos2(rect.min.x, rect.min.y + (head_h - h.size().y) / 2.0),
        h.clone(),
        theme::TEXT,
    );
    let n = app.games.len();
    let f = app.config.launcher.game_folders.len();
    let mut count = format!(
        "{n} game{} · {f} folder{}",
        if n == 1 { "" } else { "s" },
        if f == 1 { "" } else { "s" }
    );
    if visible.len() != n {
        count = format!("{} of {count}", visible.len());
    }
    let c = widgets::text(
        &p,
        &count,
        theme::inter(13.0, Weight::Regular),
        theme::TEXT_SUBTLE,
        0.0,
        None,
        None,
    );
    p.galley(
        pos2(
            rect.min.x + h.size().x + 14.0,
            rect.min.y + (head_h - c.size().y) / 2.0,
        ),
        c,
        theme::TEXT_SUBTLE,
    );

    let seg_w = 36.0 * 2.0 + 6.0;
    let current = if app.view == LibraryView::Shelf { 0 } else { 1 };
    if let Some(i) = widgets::segmented_icons(
        ui,
        pos2(rect.max.x - seg_w, rect.min.y),
        &[(Icon::Grid, "Shelf view"), (Icon::List, "List view")],
        current,
    ) {
        app.set_view(if i == 0 {
            LibraryView::Shelf
        } else {
            LibraryView::List
        });
    }

    let body = Rect::from_min_max(
        pos2(rect.min.x - 4.0, rect.min.y + head_h),
        pos2(rect.max.x + 4.0, rect.max.y),
    );
    if visible.is_empty() {
        let g = widgets::text(
            &p,
            "No games match your search.",
            theme::inter(14.0, Weight::Regular),
            theme::TEXT_SUBTLE,
            0.0,
            None,
            None,
        );
        p.galley(pos2(rect.min.x, body.min.y + 24.0), g, theme::TEXT_SUBTLE);
        return;
    }
    match app.view {
        LibraryView::Shelf => shelf(app, ui, body, visible),
        LibraryView::List => list(app, ui, body, visible),
    }
}

fn shelf(app: &mut BreachApp, ui: &mut Ui, body: Rect, visible: &[Game]) {
    ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
        egui::ScrollArea::horizontal()
            .id_salt("shelf")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 20.0;
                    ui.add_space(4.0);
                    for g in visible {
                        tile(app, ui, g);
                    }
                    ui.add_space(4.0);
                });
            });
    });
}

fn tile(app: &mut BreachApp, ui: &mut Ui, g: &Game) {
    let (rect, resp) = ui.allocate_exact_size(vec2(TILE, TILE + TILE_CAPTION), Sense::click());
    let on = app.selected.as_ref() == Some(&g.path);
    let cover = Rect::from_min_size(rect.min, vec2(TILE, TILE));
    let t = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("sel"), on, 0.15);
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hov"), resp.hovered(), 0.12);
    let lift = cover.translate(vec2(0.0, -2.0 * hover));
    let p = ui.painter();
    let art = app.art.get(&g.path).and_then(|a| a.cover.as_ref());
    let shadow = if on {
        egui::epaint::Shadow::NONE
    } else {
        widgets::tile_shadow()
    };
    widgets::paint_cover(
        p,
        lift,
        theme::TILE_RADIUS,
        &CoverArt {
            texture: art,
            title: &g.title,
        },
        shadow,
    );
    widgets::paint_selection_ring(p, lift, theme::TILE_RADIUS, t);

    let tg = widgets::text_elided(
        p,
        &g.title,
        theme::inter(14.0, Weight::SemiBold),
        theme::TEXT,
        TILE - 4.0,
    );
    let y = cover.max.y + 10.0;
    p.galley(pos2(rect.min.x + 2.0, y), tg, theme::TEXT);
    let sub = format!("{} · {}", g.title_id, app::format_size(g.size_bytes));
    let sg = widgets::text_elided(
        p,
        &sub,
        theme::inter(12.0, Weight::Regular),
        theme::TEXT_SUBTLE,
        TILE - 4.0,
    );
    p.galley(pos2(rect.min.x + 2.0, y + 20.0), sg, theme::TEXT_SUBTLE);

    let label = g.title.clone();
    resp.widget_info(move || {
        egui::WidgetInfo::selected(egui::accesskit::Role::Button, true, on, label.clone())
    });
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        app.selected = Some(g.path.clone());
    }
    if resp.double_clicked() {
        let g = g.clone();
        app.play(&g);
    }
    if on && resp.gained_focus() {
        resp.scroll_to_me(None);
    }
}

fn list(app: &mut BreachApp, ui: &mut Ui, body: Rect, visible: &[Game]) {
    let p = ui.painter().clone();
    let inner = body.shrink2(vec2(4.0, 0.0));
    let cols = columns(inner.width() - 32.0);
    let header_y = inner.min.y + 14.0;
    for (i, name) in ["Game", "Serial", "Version", "Firmware", "Size", "Status"]
        .iter()
        .enumerate()
    {
        let g = widgets::caps_label(&p, name);
        p.galley(
            pos2(inner.min.x + 16.0 + cols[i].0, header_y),
            g,
            theme::TEXT_SUBTLE,
        );
    }
    let rows = Rect::from_min_max(pos2(body.min.x, header_y + 13.0 + 6.0), body.max);
    ui.scope_builder(egui::UiBuilder::new().max_rect(rows), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for g in visible {
                    list_row(app, ui, g, &cols, inner.width());
                }
            });
    });
}

/// Column `(x, width)` pairs from the canvas's `2.4fr 1fr 1fr 0.8fr 1fr 1fr` with 16 px gaps.
fn columns(width: f32) -> Vec<(f32, f32)> {
    let gaps = 16.0 * (LIST_COLS.len() - 1) as f32;
    let total: f32 = LIST_COLS.iter().sum();
    let unit = (width - gaps).max(0.0) / total;
    let mut x = 0.0;
    LIST_COLS
        .iter()
        .map(|fr| {
            let w = fr * unit;
            let c = (x, w);
            x += w + 16.0;
            c
        })
        .collect()
}

fn list_row(app: &mut BreachApp, ui: &mut Ui, g: &Game, cols: &[(f32, f32)], width: f32) {
    let h = LIST_THUMB + 16.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, h), Sense::click());
    let rect = rect.translate(vec2(4.0, 0.0));
    let on = app.selected.as_ref() == Some(&g.path);
    let p = ui.painter();
    let (fill, border) = if on {
        (
            theme::with_alpha(theme::ACCENT, 0.08),
            theme::with_alpha(theme::ACCENT, 0.4),
        )
    } else if resp.hovered() {
        (theme::white_a(5), theme::white_a(9))
    } else {
        (theme::white_a(3), theme::white_a(6))
    };
    p.rect(rect, 14, fill, Stroke::new(1.0, border), StrokeKind::Inside);
    let x0 = rect.min.x + 16.0;
    let cy = rect.center().y;

    let thumb = Rect::from_min_size(
        pos2(x0, cy - LIST_THUMB / 2.0),
        vec2(LIST_THUMB, LIST_THUMB),
    );
    let art = app.art.get(&g.path).and_then(|a| a.cover.as_ref());
    widgets::paint_cover(
        p,
        thumb,
        8,
        &CoverArt {
            texture: art,
            title: "",
        },
        egui::epaint::Shadow::NONE,
    );
    let tg = widgets::text_elided(
        p,
        &g.title,
        theme::inter(15.0, Weight::SemiBold),
        theme::TEXT,
        cols[0].1 - LIST_THUMB - 14.0,
    );
    p.galley(
        pos2(thumb.max.x + 14.0, cy - tg.size().y / 2.0),
        tg,
        theme::TEXT,
    );

    let size = app::format_size(g.size_bytes);
    for (i, value) in [
        g.title_id.as_str(),
        g.version.as_str(),
        g.firmware.as_str(),
        size.as_str(),
    ]
    .iter()
    .enumerate()
    {
        let (cx, cw) = cols[i + 1];
        let v = widgets::text_elided(
            p,
            value,
            theme::inter(13.0, Weight::Regular),
            theme::TEXT_SECONDARY,
            cw,
        );
        p.galley(
            pos2(x0 + cx, cy - v.size().y / 2.0),
            v,
            theme::TEXT_SECONDARY,
        );
    }
    let status = app.compat.status(&g.title_id);
    let (sx, _) = cols[5];
    widgets::status_dot(p, pos2(x0 + sx + 4.0, cy), theme::status_color(status));
    p.text(
        pos2(x0 + sx + 16.0, cy),
        Align2::LEFT_CENTER,
        status.label(),
        theme::inter(13.0, Weight::Regular),
        theme::TEXT_SECONDARY,
    );

    let label = g.title.clone();
    resp.widget_info(move || {
        egui::WidgetInfo::selected(egui::accesskit::Role::Button, true, on, label.clone())
    });
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        app.selected = Some(g.path.clone());
    }
    if resp.double_clicked() {
        let g = g.clone();
        app.play(&g);
    }
}
