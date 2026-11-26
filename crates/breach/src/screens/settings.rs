//! Settings: the canvas's paged layout. Game folders and About work now;
//! the other pages show current values read-only until phase 4.

use breach_core::config::{AudioOutput, LogDirection, PresentMode, PssrUpscaler, Settings};
use egui::{Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::app::{BreachApp, RuntimeState};
use crate::theme::{self, Weight};
use crate::widgets::{self, Pill, PillKind};

pub const GAME_FOLDERS_PAGE: usize = 7;
const ABOUT_PAGE: usize = 10;

const PAGES: [(&str, &str); 11] = [
    ("User profile", "Who the console thinks is playing"),
    (
        "Graphics & display",
        "Resolution, presentation and GPU features",
    ),
    (
        "PS5 Pro & window",
        "Pro hardware mode, upscaling and the game window",
    ),
    ("Audio", "Input and output devices"),
    ("Controller", "DualSense lightbar, vibration and speaker"),
    ("Compatibility", "Workarounds for specific hardware"),
    ("Notifications", "Trophy pop-ups while you play"),
    ("Game folders", "Where the launcher looks for games"),
    ("Network", "Online access for games"),
    ("Debug", "Logging and troubleshooting tools"),
    ("About", ""),
];

pub fn show(app: &mut BreachApp, ui: &mut Ui, area: Rect) {
    let p = ui.painter().clone();
    crate::screens::accent_wash(&p, area);
    let right = app.header(ui, area);
    scope_toggle(ui, right);

    let body = Rect::from_min_max(
        pos2(
            area.min.x + theme::GUTTER,
            right.max.y + theme::TOP_BAR_PAD + 8.0,
        ),
        pos2(area.max.x - theme::GUTTER, area.max.y - 24.0),
    );
    let nav = Rect::from_min_size(body.min, vec2(230.0, body.height()));
    let h = widgets::text(
        &p,
        "Settings",
        theme::sora(34.0, Weight::ExtraBold),
        theme::TEXT,
        -0.03,
        None,
        None,
    );
    p.galley(pos2(nav.min.x + 16.0, nav.min.y), h.clone(), theme::TEXT);
    let mut y = nav.min.y + h.size().y + 16.0;
    for (i, (title, _)) in PAGES.iter().enumerate() {
        let r = Rect::from_min_size(pos2(nav.min.x, y), vec2(nav.width(), 42.0));
        let resp = ui.interact(r, widgets::id_at("settings-page", r), Sense::click());
        let on = i == app.settings_page;
        if on {
            p.rect_filled(r, theme::PILL, theme::with_alpha(theme::ACCENT, 0.12));
            p.circle_filled(pos2(r.min.x + 19.0, r.center().y), 3.0, theme::ACCENT);
        } else if resp.hovered() {
            p.rect_filled(r, theme::PILL, theme::white_a(4));
        }
        let color = if on { theme::ACCENT } else { theme::TEXT_MUTED };
        let g = widgets::text(
            &p,
            title,
            theme::inter(14.0, if on { Weight::SemiBold } else { Weight::Medium }),
            color,
            0.0,
            None,
            None,
        );
        p.galley(
            pos2(r.min.x + 34.0, r.center().y - g.size().y / 2.0),
            g,
            color,
        );
        let label = (*title).to_owned();
        resp.widget_info(move || {
            egui::WidgetInfo::selected(egui::accesskit::Role::Tab, true, on, label.clone())
        });
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            app.settings_page = i;
        }
        y += 44.0;
    }

    let card = Rect::from_min_max(pos2(nav.max.x + 40.0, body.min.y), body.max);
    widgets::card(&p, card, theme::CARD_RADIUS);
    let (title, mut blurb) = (
        PAGES[app.settings_page].0,
        PAGES[app.settings_page].1.to_owned(),
    );
    if app.settings_page == ABOUT_PAGE {
        blurb = about_line(app);
    }
    let t = widgets::text(
        &p,
        title,
        theme::sora(30.0, Weight::Bold),
        theme::TEXT,
        -0.02,
        None,
        None,
    );
    p.galley(
        pos2(card.min.x + 32.0, card.min.y + 28.0),
        t.clone(),
        theme::TEXT,
    );
    let b = widgets::text(
        &p,
        &blurb,
        theme::inter(14.0, Weight::Regular),
        theme::TEXT_MUTED,
        0.0,
        None,
        None,
    );
    p.galley(
        pos2(card.min.x + 32.0, card.min.y + 28.0 + t.size().y + 6.0),
        b.clone(),
        theme::TEXT_MUTED,
    );
    let head_bottom = card.min.y + 28.0 + t.size().y + 6.0 + b.size().y + 20.0;
    p.hline(
        card.x_range(),
        head_bottom,
        Stroke::new(1.0, theme::white_a(6)),
    );

    let content = Rect::from_min_max(
        pos2(card.min.x + 32.0, head_bottom + 8.0),
        pos2(card.max.x - 32.0, card.max.y - 24.0),
    );
    match app.settings_page {
        GAME_FOLDERS_PAGE => game_folders(app, ui, content),
        ABOUT_PAGE => about(app, ui, content),
        page => read_only(ui, content, &rows(page, &app.config.global)),
    }
}

/// "Global | Per game ▾" (per-game editing arrives in phase 4).
fn scope_toggle(ui: &mut Ui, right: Rect) {
    let p = ui.painter();
    let global = Pill::new("Global", PillKind::Light)
        .height(36.0)
        .pad(16.0, 16.0)
        .font(theme::inter(13.0, Weight::SemiBold));
    let per = Pill::new("Per game", PillKind::Ghost)
        .height(36.0)
        .pad(16.0, 16.0)
        .font(theme::inter(13.0, Weight::SemiBold))
        .enabled(false);
    let w = global.width(ui) + per.width(ui) + 8.0;
    let r = Rect::from_min_size(pos2(right.max.x - w, right.min.y + 0.0), vec2(w, 44.0));
    p.rect_filled(r, theme::PILL, theme::white_a(6));
    let g = global.show_at(ui, r.min + vec2(4.0, 4.0));
    per.show_at(ui, pos2(g.rect.max.x, r.min.y + 4.0))
        .on_hover_text("Per-game settings arrive in phase 4");
}

fn row_line(ui: &Ui, rect: Rect) {
    ui.painter().hline(
        rect.x_range(),
        rect.max.y,
        Stroke::new(1.0, theme::white_a(5)),
    );
}

fn game_folders(app: &mut BreachApp, ui: &mut Ui, content: Rect) {
    let p = ui.painter().clone();
    let mut y = content.min.y;
    let mut remove = None;
    for (i, folder) in app.config.launcher.game_folders.iter().enumerate() {
        let r = Rect::from_min_size(pos2(content.min.x, y), vec2(content.width(), 64.0));
        let g = widgets::text_elided(
            &p,
            &folder.display().to_string(),
            theme::inter(14.0, Weight::Medium),
            theme::TEXT,
            r.width() - 120.0,
        );
        p.galley(
            pos2(r.min.x, r.center().y - g.size().y / 2.0),
            g,
            theme::TEXT,
        );
        let btn = Pill::new("Remove", PillKind::Secondary)
            .height(34.0)
            .pad(14.0, 14.0)
            .font(theme::inter(12.0, Weight::Regular));
        let w = btn.width(ui);
        if btn
            .show_at(ui, pos2(r.max.x - w, r.center().y - 17.0))
            .clicked()
        {
            remove = Some(i);
        }
        row_line(ui, r);
        y += 64.0;
    }
    if let Some(i) = remove {
        app.remove_folder(i);
    }
    if app.config.launcher.game_folders.is_empty() {
        let g = widgets::text(
            &p,
            "No folders yet.",
            theme::inter(14.0, Weight::Regular),
            theme::TEXT_SUBTLE,
            0.0,
            None,
            None,
        );
        p.galley(pos2(content.min.x, y + 16.0), g, theme::TEXT_SUBTLE);
        y += 48.0;
    }
    let add =
        Pill::new("+ Add game folder", PillKind::Dashed).font(theme::inter(13.0, Weight::SemiBold));
    if add.show_at(ui, pos2(content.min.x, y + 16.0)).clicked() {
        app.pick_folder();
    }
    let note = widgets::text(
        &p,
        "Folders are scanned recursively for eboot.bin and .zar archives. Breach only reads them.",
        theme::inter(12.0, Weight::Regular),
        theme::TEXT_SUBTLE,
        0.0,
        Some(content.width()),
        None,
    );
    p.galley(
        pos2(content.min.x, y + 16.0 + 44.0 + 16.0),
        note,
        theme::TEXT_SUBTLE,
    );
}

fn about_line(app: &BreachApp) -> String {
    match &app.runtime {
        RuntimeState::Installed(i) => match &i.version {
            Some(v) => format!(
                "Kyty {} · {}{}",
                v.ver,
                v.git,
                v.date
                    .as_ref()
                    .map(|d| format!(" · {d}"))
                    .unwrap_or_default()
            ),
            None => format!("Kyty · {}", i.tag),
        },
        RuntimeState::Missing => "KytyPS5 is not installed".into(),
        RuntimeState::Installing(_) => "Installing KytyPS5…".into(),
        RuntimeState::Detecting => "Checking KytyPS5…".into(),
        RuntimeState::Failed(e) => format!("Runtime unavailable: {e}"),
    }
}

fn about(app: &mut BreachApp, ui: &mut Ui, content: Rect) {
    let p = ui.painter().clone();
    let col_w = (content.width() - 40.0) / 2.0;
    let mut changed = false;
    for (i, (label, value)) in [
        (
            "Check for updates on startup",
            &mut app.config.launcher.check_updates_on_startup,
        ),
        (
            "Close log automatically",
            &mut app.config.launcher.close_log_on_exit,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let r = Rect::from_min_size(
            pos2(content.min.x + i as f32 * (col_w + 40.0), content.min.y),
            vec2(col_w, 64.0),
        );
        let g = widgets::text(
            &p,
            label,
            theme::inter(14.0, Weight::Medium),
            theme::TEXT,
            0.0,
            None,
            None,
        );
        p.galley(
            pos2(r.min.x, r.center().y - g.size().y / 2.0),
            g,
            theme::TEXT,
        );
        if widgets::switch(ui, pos2(r.max.x - 48.0, r.center().y - 14.0), value, label).changed() {
            changed = true;
        }
        row_line(ui, r);
    }
    if changed {
        app.save_config();
    }

    let mut y = content.min.y + 64.0 + 24.0;
    let mut info: Vec<(String, String)> = Vec::new();
    if let Some(i) = app.installed() {
        info.push(("Runtime".into(), i.tag.clone()));
        info.push(("Installed in".into(), i.dir.display().to_string()));
    }
    if let Some(d) = &app.data_dir {
        info.push(("Data folder".into(), d.display().to_string()));
    }
    info.push((
        "Compatibility entries".into(),
        app.compat.entries.len().to_string(),
    ));
    if !app.unsupported_flags.is_empty() {
        info.push((
            "Flags this runtime doesn't list".into(),
            app.unsupported_flags.join(", "),
        ));
    }
    for (k, v) in info {
        let kg = widgets::caps_label(&p, &k);
        p.galley(pos2(content.min.x, y), kg, theme::TEXT_SUBTLE);
        let vg = widgets::text(
            &p,
            &v,
            theme::inter(14.0, Weight::Regular),
            theme::TEXT_SECONDARY,
            0.0,
            Some(content.width()),
            None,
        );
        p.galley(
            pos2(content.min.x, y + 19.0),
            vg.clone(),
            theme::TEXT_SECONDARY,
        );
        y += 19.0 + vg.size().y + 16.0;
    }

    let busy = matches!(
        app.runtime,
        RuntimeState::Installing(_) | RuntimeState::Detecting
    );
    let label = if app.installed().is_some() {
        "Reinstall latest runtime"
    } else {
        "Install KytyPS5"
    };
    if Pill::new(label, PillKind::Secondary)
        .enabled(!busy)
        .show_at(ui, pos2(content.min.x, y + 8.0))
        .clicked()
    {
        app.install_runtime();
    }
}

fn read_only(ui: &mut Ui, content: Rect, rows: &[(&str, String)]) {
    let p = ui.painter().clone();
    let col_w = (content.width() - 40.0) / 2.0;
    for (i, (label, value)) in rows.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(
                content.min.x + (i % 2) as f32 * (col_w + 40.0),
                content.min.y + (i / 2) as f32 * 64.0,
            ),
            vec2(col_w, 64.0),
        );
        let g = widgets::text(
            &p,
            label,
            theme::inter(14.0, Weight::Medium),
            theme::TEXT,
            0.0,
            None,
            None,
        );
        p.galley(
            pos2(r.min.x, r.center().y - g.size().y / 2.0),
            g,
            theme::TEXT,
        );
        let v = widgets::text(
            &p,
            value,
            theme::inter(14.0, Weight::SemiBold),
            theme::TEXT_SECONDARY,
            0.0,
            None,
            None,
        );
        let vr = Rect::from_min_size(
            pos2(r.max.x - v.size().x - 32.0, r.center().y - 20.0),
            vec2(v.size().x + 32.0, 40.0),
        );
        p.rect(
            vr,
            theme::PILL,
            theme::RAISED,
            Stroke::new(1.0, theme::white_a(12)),
            egui::StrokeKind::Inside,
        );
        p.galley(
            pos2(vr.min.x + 16.0, vr.center().y - v.size().y / 2.0),
            v,
            theme::TEXT_SECONDARY,
        );
        row_line(ui, r);
    }
    let y = content.min.y + rows.len().div_ceil(2) as f32 * 64.0 + 20.0;
    let note = widgets::text(
        &p,
        "Editing arrives in phase 4. These are the values Breach passes to the emulator now (from config.toml).",
        theme::inter(12.0, Weight::Regular),
        theme::TEXT_SUBTLE,
        0.0,
        Some(content.width()),
        None,
    );
    p.galley(pos2(content.min.x, y), note, theme::TEXT_SUBTLE);
}

fn on(b: bool) -> String {
    if b { "On".into() } else { "Off".into() }
}

fn rows(page: usize, s: &Settings) -> Vec<(&'static str, String)> {
    let present = match s.present_mode {
        PresentMode::Fifo => "Fifo",
        PresentMode::Mailbox => "Mailbox",
        PresentMode::Immediate => "Immediate",
    };
    let pssr = match s.pssr_upscaler {
        PssrUpscaler::Linear => "Linear",
        PssrUpscaler::Dlss => "DLSS",
        PssrUpscaler::Fsr => "FSR",
    };
    let audio = match s.audio_output {
        AudioOutput::Tv => "TV",
        AudioOutput::AvReceiver => "AV receiver",
        AudioOutput::SoundBar => "Sound bar",
        AudioOutput::Headphones => "Headphones",
    };
    let dir = |d: LogDirection| match d {
        LogDirection::Silent => "Silent",
        LogDirection::Console => "Console",
        LogDirection::File => "File",
    };
    match page {
        0 => vec![
            ("User name", s.user_name.clone()),
            ("User ID", s.user_id.to_string()),
            ("Console language", s.console_language.to_string()),
        ],
        1 => vec![
            (
                "Screen resolution",
                format!("{} × {}", s.screen_width, s.screen_height),
            ),
            ("Present mode", present.into()),
            ("Vblank frequency", format!("{} Hz", s.vblank_frequency)),
            ("GPU", s.gpu.map_or("Auto".into(), |g| g.to_string())),
            ("Readback", on(s.readback_linear_images)),
            ("Tiled readback", on(s.readback_tiled_images)),
            ("Storage readback", on(s.readback_storage_images)),
            ("Tessellation support", on(s.tessellation)),
            ("Occlusion queries", on(s.occlusion_queries)),
            ("HDR display support", on(s.hdr)),
            ("Cache shaders", on(s.shader_cache)),
            ("Relaxed shader float math", on(s.relaxed_shader_float)),
            ("Native ray tracing", on(s.native_rt)),
        ],
        2 => vec![
            ("PS5 Pro mode", on(s.pro_mode)),
            ("PSSR upscaler", pssr.into()),
            ("Run in fullscreen", on(s.fullscreen)),
            ("Auto-hide cursor", on(s.hide_cursor)),
            ("Stretch to window", on(s.stretch)),
            ("Show performance panel", on(s.perf_overlay)),
            ("Skip boot logos", on(s.skip_notice_screen)),
        ],
        3 => vec![
            ("Microphone", s.mic.clone().unwrap_or_else(|| "None".into())),
            ("Output", audio.into()),
            ("3D audio", on(s.audio_3d)),
        ],
        4 => vec![
            (
                "DualSense lightbar",
                s.controller_color
                    .clone()
                    .unwrap_or_else(|| "Default".into()),
            ),
            (
                "Vibration intensity",
                format!("{}%", s.controller_vibration),
            ),
            ("Speaker volume", format!("{}%", s.controller_volume)),
            ("Keyboard player", s.keyboard_player.to_string()),
        ],
        5 => vec![
            ("Intel CPU compatibility", on(s.amd_cpu)),
            ("PS5 TSC rate", on(s.guest_tsc)),
        ],
        6 => vec![
            ("Trophy notifications", on(s.trophy_notifications)),
            ("Notification duration", format!("{} s", s.trophy_duration)),
        ],
        8 => vec![
            ("Enable network connection", on(s.network_connected)),
            ("Emulate PSN", on(s.emulate_psn)),
        ],
        9 => vec![
            ("Vulkan validation", on(s.vulkan_validation)),
            ("Shader validation", on(s.shader_validation)),
            ("RenderDoc capture", on(s.renderdoc)),
            ("Command buffer dump", on(s.command_buffer_dump)),
            ("Tracy profiler", on(s.tracy_profiler)),
            ("Shader logging", dir(s.shader_log_direction).into()),
            ("Printf output", dir(s.printf_direction).into()),
            ("Accurate texture sync", on(s.sync_raw_image_buffers)),
            (
                "Submit GPU work every N draws",
                if s.flush_draws == 0 {
                    "0 (off)".into()
                } else {
                    s.flush_draws.to_string()
                },
            ),
        ],
        _ => Vec::new(),
    }
}
