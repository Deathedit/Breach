//! Settings: the canvas's paged editor, for `[global]` or one game's overrides.
//!
//! Rows are data: a label, a control, and the config keys the row owns. "Reset
//! page" and the per-game "overridden" markers work on those keys through
//! `toml::Table`s, so they need no per-field code.

use std::path::PathBuf;

use breach_core::config::{
    AudioOutput, Config, GameOverrides, LogDirection, PresentMode, PssrUpscaler, Settings,
};
use breach_core::library::Game;
use egui::{Color32, CursorIcon, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::app::{BreachApp, RuntimeState};
use crate::jobs::Msg;
use crate::theme::{self, Weight};
use crate::widgets::{self, Icon, Pill, PillKind};

/// Row height. Rows stack one per line; a page holds at most [`MAX_ROWS`] so it
/// fits the default 1440×900 window without scrolling (the card's content area
/// is 559 px tall there).
const ROW_H: f32 = 56.0;
#[cfg(test)]
const MAX_ROWS: usize = 9;

/// The Settings pages, in menu order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Profile,
    Graphics,
    Rendering,
    Pro,
    Audio,
    Controller,
    Notifications,
    Network,
    Compatibility,
    Debug,
    Logging,
    GameFolders,
    Launcher,
    About,
}

impl Page {
    pub const ALL: [Page; 14] = [
        Page::Profile,
        Page::Graphics,
        Page::Rendering,
        Page::Pro,
        Page::Audio,
        Page::Controller,
        Page::Notifications,
        Page::Network,
        Page::Compatibility,
        Page::Debug,
        Page::Logging,
        Page::GameFolders,
        Page::Launcher,
        Page::About,
    ];

    fn title(self) -> &'static str {
        match self {
            Page::Profile => "User profile",
            Page::Graphics => "Graphics & display",
            Page::Rendering => "Rendering",
            Page::Pro => "PS5 Pro & window",
            Page::Audio => "Audio",
            Page::Controller => "Controller",
            Page::Notifications => "Notifications",
            Page::Network => "Network",
            Page::Compatibility => "Compatibility",
            Page::Debug => "Debug",
            Page::Logging => "Logging",
            Page::GameFolders => "Game folders",
            Page::Launcher => "Launcher",
            Page::About => "About",
        }
    }

    fn blurb(self) -> &'static str {
        match self {
            Page::Profile => "Who the console thinks is playing",
            Page::Graphics => "Resolution, presentation and shaders",
            Page::Rendering => "GPU features and readbacks",
            Page::Pro => "Pro hardware mode, upscaling and the game window",
            Page::Audio => "Input and output devices",
            Page::Controller => "DualSense lightbar, vibration and speaker",
            Page::Notifications => "Trophy pop-ups while you play",
            Page::Network => "Online access for games",
            Page::Compatibility => "Workarounds for specific hardware",
            Page::Debug => "Validation, capture and troubleshooting tools",
            Page::Logging => "Where shader and printf output goes",
            Page::GameFolders => "Where the launcher looks for games",
            Page::Launcher => "How Breach starts games and checks for updates",
            Page::About => "",
        }
    }

    /// Breach's own settings rather than the emulator's: global only, no Save bar.
    fn launcher_only(self) -> bool {
        matches!(self, Page::GameFolders | Page::Launcher | Page::About)
    }

    /// `BREACH_SETTINGS_PAGE=<n>` (devshot): the page at menu position `n`.
    pub fn from_index(n: usize) -> Option<Page> {
        Page::ALL.get(n).copied()
    }
}

// Editor state ----------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    Global,
    /// `titleId` and display title.
    Game(String, String),
}

/// The working copy being edited, and what it was loaded from.
pub struct Editor {
    pub scope: Scope,
    pub draft: Settings,
    baseline: Settings,
}

impl Editor {
    pub fn new(config: &Config) -> Self {
        Self {
            scope: Scope::Global,
            draft: config.global.clone(),
            baseline: config.global.clone(),
        }
    }

    pub fn dirty(&self) -> bool {
        self.draft != self.baseline
    }

    /// Switch scope, reloading the draft from the config (unsaved edits are dropped).
    pub fn set_scope(&mut self, config: &Config, scope: Scope) {
        let s = match &scope {
            Scope::Global => config.global.clone(),
            Scope::Game(id, _) => config.effective(id),
        };
        self.scope = scope;
        self.draft = s.clone();
        self.baseline = s;
    }

    /// The Controls screen changed the keymap: take it into the draft and baseline
    /// so Settings neither shows it as an edit nor saves a stale copy.
    pub fn sync_keymap(&mut self, config: &Config) {
        let keymap = match &self.scope {
            Scope::Global => config.global.keymap.clone(),
            Scope::Game(id, _) => config.effective(id).keymap,
        };
        self.draft.keymap = keymap.clone();
        self.baseline.keymap = keymap;
    }

    /// What "Reset page" goes back to: defaults for Global, `[global]` for a game.
    fn reset_base(&self, config: &Config) -> Settings {
        match self.scope {
            Scope::Global => Settings::default(),
            Scope::Game(..) => config.global.clone(),
        }
    }

    pub fn set_path(&mut self, key: &str, path: Option<PathBuf>) {
        let Some(path) = path else { return };
        let mut t = table(&self.draft);
        t.insert(
            key.to_owned(),
            toml::Value::String(path.to_string_lossy().into_owned()),
        );
        if let Some(s) = from_table(t) {
            self.draft = s;
        }
    }
}

fn table(s: &Settings) -> toml::Table {
    toml::Table::try_from(s).unwrap_or_default()
}

fn from_table(t: toml::Table) -> Option<Settings> {
    match t.try_into() {
        Ok(s) => Some(s),
        Err(e) => {
            tracing::warn!("settings edit rejected: {e}");
            None
        }
    }
}

/// Copy `keys` from `base` into `draft` (a key missing from `base` means "unset").
fn copy_keys(draft: &mut Settings, base: &Settings, keys: &[&str]) {
    let (mut d, b) = (table(draft), table(base));
    for k in keys {
        match b.get(*k) {
            Some(v) => d.insert((*k).to_owned(), v.clone()),
            None => d.remove(*k),
        };
    }
    if let Some(s) = from_table(d) {
        *draft = s;
    }
}

// Rows ------------------------------------------------------------------------

type Get<T> = fn(&Settings) -> T;
type Set<T> = fn(&mut Settings, T);

enum Ctl {
    Toggle(Get<bool>, Set<bool>),
    Choice {
        options: &'static [&'static str],
        get: Get<Option<usize>>,
        set: Set<usize>,
        /// Label when the value matches no option.
        show: Get<String>,
    },
    Slider {
        min: i64,
        max: i64,
        suffix: &'static str,
        get: Get<i64>,
        set: Set<i64>,
    },
    Text {
        get: Get<String>,
        set: Set<String>,
        hint: &'static str,
        digits_only: bool,
    },
    Path {
        get: Get<Option<PathBuf>>,
        folder: bool,
    },
    Lightbar,
    /// Picker over the detected Vulkan devices.
    Gpu,
}

struct Row {
    label: &'static str,
    desc: Option<&'static str>,
    exp: bool,
    /// The `[global]` keys this row edits.
    keys: &'static [&'static str],
    visible: Get<bool>,
    ctl: Ctl,
}

fn always(_: &Settings) -> bool {
    true
}

const fn row(label: &'static str, keys: &'static [&'static str], ctl: Ctl) -> Row {
    Row {
        label,
        desc: None,
        exp: false,
        keys,
        visible: always,
        ctl,
    }
}

impl Row {
    const fn desc(mut self, d: &'static str) -> Self {
        self.desc = Some(d);
        self
    }
    const fn exp(mut self) -> Self {
        self.exp = true;
        self
    }
    const fn when(mut self, f: Get<bool>) -> Self {
        self.visible = f;
        self
    }
}

macro_rules! toggle {
    ($label:expr, $field:ident) => {
        row(
            $label,
            &[stringify!($field)],
            Ctl::Toggle(|s| s.$field, |s, v| s.$field = v),
        )
    };
}

/// PS4/PS5 system language codes (`--console-language <0-29>`; 1 = English (US)).
const LANGUAGES: [&str; 30] = [
    "Japanese",
    "English (United States)",
    "French (France)",
    "Spanish (Spain)",
    "German",
    "Italian",
    "Dutch",
    "Portuguese (Portugal)",
    "Russian",
    "Korean",
    "Chinese (Traditional)",
    "Chinese (Simplified)",
    "Finnish",
    "Swedish",
    "Danish",
    "Norwegian",
    "Polish",
    "Portuguese (Brazil)",
    "English (United Kingdom)",
    "Turkish",
    "Spanish (Latin America)",
    "Arabic",
    "French (Canada)",
    "Czech",
    "Hungarian",
    "Greek",
    "Romanian",
    "Thai",
    "Vietnamese",
    "Indonesian",
];

const RESOLUTIONS: [(u32, u32); 5] = [
    (1280, 720),
    (1600, 900),
    (1920, 1080),
    (2560, 1440),
    (3840, 2160),
];
const RES_LABELS: [&str; 5] = [
    "1280 × 720",
    "1600 × 900",
    "1920 × 1080",
    "2560 × 1440",
    "3840 × 2160",
];
const VBLANK: [u32; 5] = [30, 60, 90, 120, 144];
const VBLANK_LABELS: [&str; 5] = ["30 Hz", "60 Hz", "90 Hz", "120 Hz", "144 Hz"];
const FLUSH: [u32; 7] = [0, 1, 2, 4, 8, 16, 32];
const FLUSH_LABELS: [&str; 7] = ["0 (off)", "1", "2", "4", "8", "16", "32"];
const LOG_LABELS: [&str; 3] = ["Silent", "Console", "File"];

fn log_index(d: LogDirection) -> Option<usize> {
    Some(match d {
        LogDirection::Silent => 0,
        LogDirection::Console => 1,
        LogDirection::File => 2,
    })
}

fn log_from(i: usize) -> LogDirection {
    match i {
        1 => LogDirection::Console,
        2 => LogDirection::File,
        _ => LogDirection::Silent,
    }
}

fn no_show(_: &Settings) -> String {
    String::new()
}

fn rows(page: Page) -> Vec<Row> {
    match page {
        Page::Profile => vec![
            row(
                "User name",
                &["user_name"],
                Ctl::Text {
                    get: |s| s.user_name.clone(),
                    set: |s, v| s.user_name = clamp_bytes(&v, 16),
                    hint: "Kyty",
                    digits_only: false,
                },
            )
            .desc("1–16 bytes"),
            row(
                "User ID",
                &["user_id"],
                Ctl::Text {
                    get: |s| s.user_id.to_string(),
                    set: |s, v| {
                        if let Ok(n) = v.parse() {
                            s.user_id = n;
                        }
                    },
                    hint: "1000",
                    digits_only: true,
                },
            )
            .desc("Trophies and saves are stored per user ID"),
            row(
                "Console language",
                &["console_language"],
                Ctl::Choice {
                    options: &LANGUAGES,
                    get: |s| Some(usize::from(s.console_language)).filter(|i| *i < LANGUAGES.len()),
                    set: |s, i| s.console_language = i as u8,
                    show: |s| format!("Language {}", s.console_language),
                },
            ),
        ],
        Page::Graphics => vec![
            row(
                "Screen resolution",
                &["screen_width", "screen_height"],
                Ctl::Choice {
                    options: &RES_LABELS,
                    get: |s| {
                        RESOLUTIONS
                            .iter()
                            .position(|r| *r == (s.screen_width, s.screen_height))
                    },
                    set: |s, i| (s.screen_width, s.screen_height) = RESOLUTIONS[i],
                    show: |s| format!("{} × {}", s.screen_width, s.screen_height),
                },
            ),
            row(
                "Present mode",
                &["present_mode"],
                Ctl::Choice {
                    options: &["Fifo", "Mailbox", "Immediate"],
                    get: |s| Some(s.present_mode as usize),
                    set: |s, i| {
                        s.present_mode = [
                            PresentMode::Fifo,
                            PresentMode::Mailbox,
                            PresentMode::Immediate,
                        ][i]
                    },
                    show: no_show,
                },
            )
            .desc("Fifo waits for vsync; the others can tear"),
            row(
                "Vblank frequency",
                &["vblank_frequency"],
                Ctl::Choice {
                    options: &VBLANK_LABELS,
                    get: |s| VBLANK.iter().position(|v| *v == s.vblank_frequency),
                    set: |s, i| s.vblank_frequency = VBLANK[i],
                    show: |s| format!("{} Hz", s.vblank_frequency),
                },
            ),
            row("GPU", &["gpu"], Ctl::Gpu).desc("Vulkan device the emulator renders on"),
            toggle!("HDR display support", hdr),
            toggle!("Cache shaders", shader_cache).desc("Keep compiled shaders between boots"),
            toggle!("Relaxed shader float math", relaxed_shader_float)
                .desc("Faster, can be inaccurate"),
        ],
        Page::Rendering => vec![
            toggle!("Readback", readback_linear_images).desc("Read back writable linear images"),
            toggle!("Tiled readback", readback_tiled_images),
            toggle!("Storage readback", readback_storage_images),
            toggle!("Tessellation support", tessellation).exp(),
            toggle!("Occlusion queries", occlusion_queries),
            toggle!("Native ray tracing", native_rt).exp(),
        ],
        Page::Pro => vec![
            toggle!("PS5 Pro mode", pro_mode)
                .exp()
                .desc("For supported titles"),
            row(
                "PSSR upscaler",
                &["pssr_upscaler"],
                Ctl::Choice {
                    options: &["Linear", "DLSS", "FSR"],
                    get: |s| Some(s.pssr_upscaler as usize),
                    set: |s, i| {
                        s.pssr_upscaler =
                            [PssrUpscaler::Linear, PssrUpscaler::Dlss, PssrUpscaler::Fsr][i]
                    },
                    show: no_show,
                },
            )
            .when(|s| s.pro_mode),
            row(
                "DLSS model folder",
                &["dlss_folder"],
                Ctl::Path {
                    get: |s| s.dlss_folder.clone(),
                    folder: true,
                },
            )
            .when(|s| s.pro_mode && s.pssr_upscaler == PssrUpscaler::Dlss),
            row(
                "FidelityFX folder",
                &["fsr_folder"],
                Ctl::Path {
                    get: |s| s.fsr_folder.clone(),
                    folder: true,
                },
            )
            .desc("Windows only")
            .when(|s| s.pro_mode && s.pssr_upscaler == PssrUpscaler::Fsr),
            toggle!("Run in fullscreen", fullscreen),
            toggle!("Auto-hide cursor", hide_cursor),
            toggle!("Stretch to window", stretch),
            toggle!("Show performance panel", perf_overlay).desc("Toggle in game with F2"),
            toggle!("Skip boot logos", skip_notice_screen).desc("In supported games"),
        ],
        Page::Audio => vec![
            row(
                "Microphone",
                &["mic"],
                Ctl::Text {
                    get: |s| s.mic.clone().unwrap_or_default(),
                    set: |s, v| s.mic = Some(v.trim().to_owned()).filter(|v| !v.is_empty()),
                    hint: "None",
                    digits_only: false,
                },
            )
            .desc("Capture device name; empty for silence"),
            row(
                "Output",
                &["audio_output"],
                Ctl::Choice {
                    options: &["TV", "AV receiver (7.1)", "Sound bar (5.1)", "Headphones"],
                    get: |s| Some(s.audio_output as usize),
                    set: |s, i| {
                        s.audio_output = [
                            AudioOutput::Tv,
                            AudioOutput::AvReceiver,
                            AudioOutput::SoundBar,
                            AudioOutput::Headphones,
                        ][i]
                    },
                    show: no_show,
                },
            ),
            toggle!("3D audio", audio_3d),
        ],
        Page::Controller => vec![
            row("DualSense lightbar", &["controller_color"], Ctl::Lightbar),
            row(
                "Vibration intensity",
                &["controller_vibration"],
                Ctl::Slider {
                    min: 0,
                    max: 100,
                    suffix: "%",
                    get: |s| i64::from(s.controller_vibration),
                    set: |s, v| s.controller_vibration = v as u8,
                },
            ),
            row(
                "Speaker volume",
                &["controller_volume"],
                Ctl::Slider {
                    min: 0,
                    max: 100,
                    suffix: "%",
                    get: |s| i64::from(s.controller_volume),
                    set: |s, v| s.controller_volume = v as u8,
                },
            ),
            row(
                "Keyboard player",
                &["keyboard_player"],
                Ctl::Choice {
                    options: &[
                        "Shared with player 1",
                        "Player 1",
                        "Player 2",
                        "Player 3",
                        "Player 4",
                    ],
                    get: |s| Some(usize::from(s.keyboard_player)).filter(|i| *i < 5),
                    set: |s, i| s.keyboard_player = i as u8,
                    show: |s| format!("Player {}", s.keyboard_player),
                },
            )
            .desc("Cycle in game with F8"),
        ],
        Page::Compatibility => vec![
            toggle!("AMD CPU patches", amd_cpu)
                .exp()
                .desc("Apply AMD CPU instruction patches"),
            toggle!("PS5 TSC rate", guest_tsc)
                .exp()
                .desc("Run the guest clock at the PS5's 1.6 GHz"),
        ],
        Page::Notifications => vec![
            toggle!("Trophy notifications", trophy_notifications)
                .desc("Toasts and sound on unlock"),
            row(
                "Notification duration",
                &["trophy_duration"],
                Ctl::Choice {
                    options: &["5 s", "6 s", "7 s", "8 s", "9 s", "10 s"],
                    get: |s| (5..=10).position(|d| d == s.trophy_duration),
                    set: |s, i| s.trophy_duration = 5 + i as u8,
                    show: |s| format!("{} s", s.trophy_duration),
                },
            )
            .when(|s| s.trophy_notifications),
        ],
        Page::Network => vec![
            toggle!("Enable network connection", network_connected)
                .desc("Use the host's local network"),
            toggle!("Emulate PSN", emulate_psn).desc("Simulate PSN sign-in for compatibility"),
        ],
        Page::Debug => vec![
            toggle!("Vulkan validation", vulkan_validation),
            toggle!("Shader validation", shader_validation),
            toggle!("RenderDoc capture", renderdoc).desc("Capture with F1"),
            toggle!("Tracy profiler", tracy_profiler),
            toggle!("Command buffer dump", command_buffer_dump),
            row(
                "Dump folder",
                &["command_buffer_dump_folder"],
                Ctl::Path {
                    get: |s| s.command_buffer_dump_folder.clone(),
                    folder: true,
                },
            )
            .when(|s| s.command_buffer_dump),
            toggle!("Sync raw image reads", sync_raw_image_buffers)
                .desc("Fixes some rendering bugs; slower"),
            row(
                "Submit GPU work every N draws",
                &["flush_draws"],
                Ctl::Choice {
                    options: &FLUSH_LABELS,
                    get: |s| FLUSH.iter().position(|v| *v == s.flush_draws),
                    set: |s, i| s.flush_draws = FLUSH[i],
                    show: |s| s.flush_draws.to_string(),
                },
            )
            .desc("Game-specific; best set per game"),
        ],
        Page::Logging => vec![
            row(
                "Shader logging",
                &["shader_log_direction"],
                Ctl::Choice {
                    options: &LOG_LABELS,
                    get: |s| log_index(s.shader_log_direction),
                    set: |s, i| s.shader_log_direction = log_from(i),
                    show: no_show,
                },
            ),
            row(
                "Shader log folder",
                &["shader_log_folder"],
                Ctl::Path {
                    get: |s| s.shader_log_folder.clone(),
                    folder: true,
                },
            )
            .when(|s| s.shader_log_direction == LogDirection::File),
            row(
                "Printf output",
                &["printf_direction"],
                Ctl::Choice {
                    options: &LOG_LABELS,
                    get: |s| log_index(s.printf_direction),
                    set: |s, i| s.printf_direction = log_from(i),
                    show: no_show,
                },
            ),
            row(
                "Printf file",
                &["printf_output_file"],
                Ctl::Path {
                    get: |s| s.printf_output_file.clone(),
                    folder: false,
                },
            )
            .when(|s| s.printf_direction == LogDirection::File),
        ],
        Page::GameFolders | Page::Launcher | Page::About => Vec::new(),
    }
}

fn clamp_bytes(s: &str, max: usize) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if out.len() + c.len_utf8() > max {
            break;
        }
        out.push(c);
    }
    out
}

// Screen ----------------------------------------------------------------------

pub fn show(app: &mut BreachApp, ui: &mut Ui, area: Rect) {
    let p = ui.painter().clone();
    crate::screens::accent_wash(&p, area);
    let right = app.header(ui, area);
    scope_toggle(app, ui, right);

    let body = Rect::from_min_max(
        pos2(
            area.min.x + theme::GUTTER,
            right.max.y + theme::TOP_BAR_PAD + 8.0,
        ),
        pos2(area.max.x - theme::GUTTER, area.max.y - 24.0),
    );
    let nav = Rect::from_min_size(body.min, vec2(230.0, body.height()));
    page_nav(app, ui, nav);

    let card = Rect::from_min_max(pos2(nav.max.x + 40.0, body.min.y), body.max);
    widgets::card(&p, card, theme::CARD_RADIUS);
    let page = app.settings_page;
    let per_game = matches!(app.editor.scope, Scope::Game(..));
    let title = page.title().to_owned();
    let blurb = match page {
        Page::About => about_line(app),
        _ => page.blurb().to_owned(),
    };
    let blurb = match &app.editor.scope {
        Scope::Game(_, name) if !page.launcher_only() => {
            format!("{blurb} · overrides for {name}")
        }
        _ => blurb,
    };
    let t = widgets::text(
        &p,
        &title,
        theme::sora(30.0, Weight::Bold),
        theme::TEXT,
        -0.02,
        None,
        None,
    );
    let title_pos = pos2(card.min.x + 32.0, card.min.y + 28.0);
    p.galley(title_pos, t.clone(), theme::TEXT);
    let b = widgets::text_elided(
        &p,
        &blurb,
        theme::inter(14.0, Weight::Regular),
        theme::TEXT_MUTED,
        card.width() - 64.0,
    );
    let blurb_y = title_pos.y + t.size().y + 6.0;
    p.galley(pos2(title_pos.x, blurb_y), b.clone(), theme::TEXT_MUTED);
    let head_bottom = blurb_y + b.size().y + 20.0;
    p.hline(
        card.x_range(),
        head_bottom,
        Stroke::new(1.0, theme::white_a(6)),
    );

    let editable = !page.launcher_only();
    let footer_h = if editable { 76.0 } else { 0.0 };
    let content = Rect::from_min_max(
        pos2(card.min.x + 32.0, head_bottom + 8.0),
        pos2(card.max.x - 32.0, card.max.y - 24.0 - footer_h),
    );
    match page {
        Page::GameFolders => game_folders(app, ui, content),
        Page::Launcher => launcher(app, ui, content),
        Page::About => about(app, ui, content),
        _ => editor_rows(app, ui, content, page, per_game),
    }
    if editable {
        let bar = Rect::from_min_max(pos2(card.min.x, card.max.y - footer_h), card.max);
        footer(app, ui, bar, page);
    }
}

fn page_nav(app: &mut BreachApp, ui: &mut Ui, nav: Rect) {
    let p = ui.painter().clone();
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
    let per_game = matches!(app.editor.scope, Scope::Game(..));
    for page in Page::ALL {
        let title = page.title();
        let r = Rect::from_min_size(pos2(nav.min.x, y), vec2(nav.width(), 42.0));
        // Launcher-only pages don't apply per game.
        let enabled = !(per_game && page.launcher_only());
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let resp = ui.interact(r, widgets::id_at("settings-page", r), sense);
        let on = page == app.settings_page;
        if on {
            p.rect_filled(r, theme::PILL, theme::with_alpha(theme::ACCENT, 0.12));
            p.circle_filled(pos2(r.min.x + 19.0, r.center().y), 3.0, theme::ACCENT);
        } else if resp.hovered() && enabled {
            p.rect_filled(r, theme::PILL, theme::white_a(4));
        }
        let color = if on {
            theme::ACCENT
        } else if !enabled {
            theme::with_alpha(theme::TEXT_SUBTLE, 0.5)
        } else {
            theme::TEXT_MUTED
        };
        let weight = if on { Weight::SemiBold } else { Weight::Medium };
        let g = widgets::text(
            &p,
            title,
            theme::inter(14.0, weight),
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
        let label = title.to_owned();
        resp.widget_info(move || {
            egui::WidgetInfo::selected(egui::accesskit::Role::Tab, enabled, on, label.clone())
        });
        let resp = if enabled {
            resp.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            resp.on_hover_text("Launcher setting; switch to Global")
        };
        if resp.clicked() {
            app.settings_page = page;
        }
        y += 44.0;
    }
}

/// "Global | Per game" segmented control with a game picker.
fn scope_toggle(app: &mut BreachApp, ui: &mut Ui, right: Rect) {
    let font = theme::inter(13.0, Weight::SemiBold);
    let per_label = match &app.editor.scope {
        Scope::Global => "Per game".to_owned(),
        Scope::Game(_, name) => name.clone(),
    };
    let per_label =
        widgets::text_elided(ui.painter(), &per_label, font.clone(), theme::TEXT, 220.0)
            .text()
            .to_owned();
    let is_global = app.editor.scope == Scope::Global;
    let global = Pill::new(
        "Global",
        if is_global {
            PillKind::Light
        } else {
            PillKind::Ghost
        },
    )
    .height(36.0)
    .pad(16.0, 16.0)
    .font(font.clone());
    let per = Pill::new(
        &per_label,
        if is_global {
            PillKind::Ghost
        } else {
            PillKind::Light
        },
    )
    .height(36.0)
    .pad(16.0, 16.0)
    .font(font)
    .enabled(!app.games.is_empty());
    let w = global.width(ui) + per.width(ui) + 8.0;
    let r = Rect::from_min_size(pos2(right.max.x - w, right.min.y), vec2(w, 44.0));
    ui.painter().rect_filled(r, theme::PILL, theme::white_a(6));
    let g = global.show_at(ui, r.min + vec2(4.0, 4.0));
    if g.clicked() && !is_global {
        switch_scope(app, Scope::Global);
    }
    let per_resp = per.show_at(ui, pos2(g.rect.max.x, r.min.y + 4.0));
    let games: Vec<(String, String)> = app
        .games
        .iter()
        .map(|g| (g.title_id.clone(), g.title.clone()))
        .collect();
    let current = match &app.editor.scope {
        Scope::Game(id, _) => Some(id.clone()),
        Scope::Global => None,
    };
    let mut picked = None;
    egui::Popup::from_toggle_button_response(&per_resp)
        .frame(popup_frame())
        .width(300.0)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            for (id, title) in &games {
                let sub = if app.config.game.contains_key(id) {
                    format!("{id} · has overrides")
                } else {
                    id.clone()
                };
                if menu_item(ui, title, Some(&sub), current.as_ref() == Some(id)) {
                    picked = Some(Scope::Game(id.clone(), title.clone()));
                }
            }
        });
    if let Some(scope) = picked {
        egui::Popup::close_id(ui.ctx(), egui::Popup::default_response_id(&per_resp));
        switch_scope(app, scope);
    }
}

fn switch_scope(app: &mut BreachApp, scope: Scope) {
    if app.editor.scope == scope {
        return;
    }
    if app.editor.dirty() {
        app.toast("Unsaved changes were discarded");
    }
    app.editor.set_scope(&app.config, scope);
    if matches!(app.editor.scope, Scope::Game(..)) && app.settings_page.launcher_only() {
        app.settings_page = Page::Graphics;
    }
}

/// Open the editor on one game's overrides (the Library's "Game config" button).
pub fn open_for_game(app: &mut BreachApp, game: &Game) {
    switch_scope(app, Scope::Game(game.title_id.clone(), game.title.clone()));
}

/// Open the editor on `[global]` at `page` (e.g. the profile chip).
pub fn open_global(app: &mut BreachApp, page: Page) {
    switch_scope(app, Scope::Global);
    app.settings_page = page;
}

pub(crate) fn popup_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::RAISED)
        .stroke(Stroke::new(1.0, theme::white_a(12)))
        .corner_radius(16)
        .inner_margin(6)
        .shadow(egui::epaint::Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 0,
            color: Color32::from_black_alpha(140),
        })
}

/// One row in a popup menu. Returns true when clicked.
pub(crate) fn menu_item(ui: &mut Ui, label: &str, sub: Option<&str>, selected: bool) -> bool {
    let h = if sub.is_some() { 48.0 } else { 36.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(r, 10, theme::with_alpha(theme::ACCENT, 0.12));
    } else if resp.hovered() {
        p.rect_filled(r, 10, theme::white_a(6));
    }
    let color = if selected { theme::ACCENT } else { theme::TEXT };
    let g = widgets::text_elided(
        p,
        label,
        theme::inter(14.0, Weight::Medium),
        color,
        r.width() - 24.0,
    );
    let top = if sub.is_some() {
        r.min.y + 7.0
    } else {
        r.center().y - g.size().y / 2.0
    };
    p.galley(pos2(r.min.x + 12.0, top), g, color);
    if let Some(sub) = sub {
        let s = widgets::text(
            p,
            sub,
            theme::inter(12.0, Weight::Regular),
            theme::TEXT_SUBTLE,
            0.0,
            None,
            None,
        );
        p.galley(pos2(r.min.x + 12.0, r.min.y + 27.0), s, theme::TEXT_SUBTLE);
    }
    let l = label.to_owned();
    resp.widget_info(move || {
        egui::WidgetInfo::selected(egui::accesskit::Role::MenuItem, true, selected, l.clone())
    });
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn editor_rows(app: &mut BreachApp, ui: &mut Ui, content: Rect, page: Page, per_game: bool) {
    let rows: Vec<Row> = rows(page)
        .into_iter()
        .filter(|r| (r.visible)(&app.editor.draft))
        .collect();
    let global_t = per_game.then(|| table(&app.config.global));
    let draft_t = per_game.then(|| table(&app.editor.draft));
    let mut reset_row: Option<&'static [&'static str]> = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
        egui::ScrollArea::vertical()
            .id_salt(("settings-rows", page))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Pages are sized to fit; the scroll area only matters in
                // windows smaller than the default.
                let (area, _) = ui.allocate_exact_size(
                    vec2(content.width(), rows.len() as f32 * ROW_H),
                    Sense::hover(),
                );
                for (i, r) in rows.iter().enumerate() {
                    let rect = Rect::from_min_size(
                        pos2(area.min.x, area.min.y + i as f32 * ROW_H),
                        vec2(content.width(), ROW_H),
                    );
                    let overridden = match (&global_t, &draft_t) {
                        (Some(g), Some(d)) => r.keys.iter().any(|k| g.get(*k) != d.get(*k)),
                        _ => false,
                    };
                    if draw_row(app, ui, rect, r, overridden) {
                        reset_row = Some(r.keys);
                    }
                }
            });
    });
    if let Some(keys) = reset_row {
        let base = app.config.global.clone();
        copy_keys(&mut app.editor.draft, &base, keys);
    }
}

/// Returns true when the row's "Use global" link was clicked.
fn draw_row(app: &mut BreachApp, ui: &mut Ui, rect: Rect, r: &Row, overridden: bool) -> bool {
    let p = ui.painter().clone();
    p.hline(
        rect.x_range(),
        rect.max.y - 0.5,
        Stroke::new(1.0, theme::white_a(5)),
    );
    let control_w = control_width(&r.ctl);
    let label_w = (rect.width() - control_w - 16.0).max(80.0);

    // Label, tags, description.
    let lg = widgets::text_elided(
        &p,
        r.label,
        theme::inter(14.0, Weight::Medium),
        theme::TEXT,
        label_w,
    );
    let desc = r.desc.map(|d| {
        widgets::text_elided(
            &p,
            d,
            theme::inter(12.0, Weight::Regular),
            theme::TEXT_SUBTLE,
            label_w,
        )
    });
    let block_h = lg.size().y + desc.as_ref().map_or(0.0, |d| d.size().y + 3.0);
    let top = rect.center().y - block_h / 2.0;
    let mut x = rect.min.x;
    if overridden {
        p.circle_filled(pos2(x + 3.0, top + lg.size().y / 2.0), 3.0, theme::ACCENT);
        x += 12.0;
    }
    p.galley(pos2(x, top), lg.clone(), theme::TEXT);
    let mut tag_x = x + lg.size().x + 8.0;
    if r.exp {
        let tg = widgets::text(
            &p,
            "Experimental",
            theme::inter(11.0, Weight::SemiBold),
            theme::EXPERIMENTAL,
            0.0,
            None,
            None,
        );
        let tr = Rect::from_min_size(
            pos2(tag_x, top + lg.size().y / 2.0 - tg.size().y / 2.0 - 2.0),
            tg.size() + vec2(16.0, 4.0),
        );
        p.rect_filled(
            tr,
            theme::PILL,
            theme::with_alpha(theme::EXPERIMENTAL, 0.14),
        );
        p.galley(tr.min + vec2(8.0, 2.0), tg, theme::EXPERIMENTAL);
        tag_x = tr.max.x + 8.0;
    }
    let mut reset = false;
    if overridden {
        let rg = widgets::text(
            &p,
            "Use global",
            theme::inter(11.0, Weight::SemiBold),
            theme::ACCENT,
            0.0,
            None,
            None,
        );
        let rr = Rect::from_min_size(
            pos2(tag_x, top + lg.size().y / 2.0 - rg.size().y / 2.0),
            rg.size(),
        );
        let resp = ui.interact(
            rr.expand(4.0),
            widgets::id_at("use-global", rr),
            Sense::click(),
        );
        let color = if resp.hovered() {
            theme::TEXT
        } else {
            theme::ACCENT
        };
        p.galley(rr.min, rg, color);
        reset = resp
            .on_hover_text("Remove this game's override")
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked();
    }
    if let Some(d) = desc {
        p.galley(pos2(x, top + lg.size().y + 3.0), d, theme::TEXT_SUBTLE);
    }

    let cr = Rect::from_min_max(pos2(rect.max.x - control_w, rect.min.y), rect.max);
    control(app, ui, cr, r);
    reset
}

fn control_width(ctl: &Ctl) -> f32 {
    match ctl {
        Ctl::Toggle(..) => 48.0,
        Ctl::Choice { .. } | Ctl::Slider { .. } => 220.0,
        Ctl::Text { .. } => 200.0,
        Ctl::Path { .. } => 260.0,
        Ctl::Lightbar => 230.0,
        Ctl::Gpu => 260.0,
    }
}

fn control(app: &mut BreachApp, ui: &mut Ui, cr: Rect, r: &Row) {
    let cy = cr.center().y;
    match &r.ctl {
        Ctl::Toggle(get, set) => {
            let mut v = get(&app.editor.draft);
            if widgets::switch(ui, pos2(cr.max.x - 48.0, cy - 14.0), &mut v, r.label).changed() {
                set(&mut app.editor.draft, v);
            }
        }
        Ctl::Choice {
            options,
            get,
            set,
            show,
        } => {
            let draft = &mut app.editor.draft;
            let current = get(draft);
            let label = current
                .and_then(|i| options.get(i))
                .map_or_else(|| show(draft), |s| (*s).to_owned());
            let pr = Rect::from_min_max(pos2(cr.min.x, cy - 20.0), pos2(cr.max.x, cy + 20.0));
            let resp = select_pill(ui, pr, &label, r.label);
            let mut picked = None;
            egui::Popup::from_toggle_button_response(&resp)
                .frame(popup_frame())
                .width(pr.width())
                .show(|ui| {
                    egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .show(ui, |ui| {
                            for (i, opt) in options.iter().enumerate() {
                                if menu_item(ui, opt, None, current == Some(i)) {
                                    picked = Some(i);
                                }
                            }
                        });
                });
            if let Some(i) = picked {
                set(draft, i);
                egui::Popup::close_id(ui.ctx(), egui::Popup::default_response_id(&resp));
            }
        }
        Ctl::Slider {
            min,
            max,
            suffix,
            get,
            set,
        } => {
            let mut v = get(&app.editor.draft);
            if slider(
                ui,
                cr,
                &mut v,
                *min,
                *max,
                |v| format!("{v}{suffix}"),
                r.label,
            ) {
                set(&mut app.editor.draft, v);
            }
        }
        Ctl::Text {
            get,
            set,
            hint,
            digits_only,
        } => {
            let mut s = get(&app.editor.draft);
            let fr = Rect::from_min_max(pos2(cr.min.x, cy - 20.0), pos2(cr.max.x, cy + 20.0));
            if text_field(ui, fr, &mut s, hint, r.label) {
                if *digits_only {
                    s.retain(|c| c.is_ascii_digit());
                }
                set(&mut app.editor.draft, s);
            }
        }
        Ctl::Path { get, folder } => {
            let current = get(&app.editor.draft);
            let key = r.keys[0];
            let label = current
                .as_ref()
                .map_or_else(|| "Not set".to_owned(), |p| p.display().to_string());
            let browse = Pill::new("Browse", PillKind::Secondary)
                .height(34.0)
                .pad(14.0, 14.0)
                .font(theme::inter(12.0, Weight::SemiBold));
            let bw = browse.width(ui);
            let tw = cr.width() - bw - 8.0;
            let color = if current.is_some() {
                theme::TEXT_SECONDARY
            } else {
                theme::TEXT_SUBTLE
            };
            let g = widgets::text_elided(
                ui.painter(),
                &label,
                theme::inter(13.0, Weight::Regular),
                color,
                tw,
            );
            let gr = Rect::from_min_size(pos2(cr.min.x, cy - g.size().y / 2.0), g.size());
            ui.painter().galley(gr.min, g, color);
            ui.interact(gr, widgets::id_at("path-label", gr), Sense::hover())
                .on_hover_text(&label);
            if browse.show_at(ui, pos2(cr.max.x - bw, cy - 17.0)).clicked() {
                let folder = *folder;
                let title = r.label;
                app.jobs.spawn("path-dialog", move |rep| {
                    let d = rfd::FileDialog::new().set_title(title);
                    let path = if folder {
                        d.pick_folder()
                    } else {
                        d.save_file()
                    };
                    rep.send(Msg::PathPicked { key, path });
                });
            }
        }
        Ctl::Lightbar => lightbar(app, ui, cr),
        Ctl::Gpu => gpu_picker(app, ui, cr),
    }
}

pub(crate) fn select_pill(ui: &mut Ui, rect: Rect, label: &str, name: &str) -> egui::Response {
    let resp = ui.interact(
        rect,
        widgets::id_at(&format!("select-{name}"), rect),
        Sense::click(),
    );
    let p = ui.painter();
    let border = if resp.hovered() {
        theme::white_a(20)
    } else {
        theme::white_a(12)
    };
    p.rect(
        rect,
        theme::PILL,
        theme::RAISED,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let g = widgets::text_elided(
        p,
        label,
        theme::inter(14.0, Weight::SemiBold),
        theme::TEXT,
        rect.width() - 50.0,
    );
    p.galley(
        pos2(rect.min.x + 16.0, rect.center().y - g.size().y / 2.0),
        g,
        theme::TEXT,
    );
    let ir = Rect::from_center_size(pos2(rect.max.x - 22.0, rect.center().y), vec2(14.0, 14.0));
    widgets::icons::paint(p, Icon::ChevronDown, ir, 14.0, theme::TEXT_MUTED);
    let (n, l) = (name.to_owned(), label.to_owned());
    resp.widget_info(move || {
        egui::WidgetInfo::labeled(egui::accesskit::Role::ComboBox, true, format!("{n}: {l}"))
    });
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub(crate) fn text_field(ui: &mut Ui, rect: Rect, s: &mut String, hint: &str, name: &str) -> bool {
    let p = ui.painter();
    p.rect(
        rect,
        theme::PILL,
        theme::RAISED,
        Stroke::new(1.0, theme::white_a(12)),
        StrokeKind::Inside,
    );
    let inner = rect.shrink2(vec2(16.0, 11.0));
    let mut changed = false;
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        let resp = ui.add(
            egui::TextEdit::singleline(s)
                .id_salt(("text-field", name))
                .hint_text(egui::RichText::new(hint).color(theme::TEXT_SUBTLE))
                .frame(egui::Frame::NONE)
                .font(theme::inter(14.0, Weight::SemiBold))
                .text_color(theme::TEXT)
                .desired_width(inner.width()),
        );
        changed = resp.changed();
    });
    changed
}

/// Accent slider with the value on the right. Returns true when changed.
pub(crate) fn slider(
    ui: &mut Ui,
    cr: Rect,
    v: &mut i64,
    min: i64,
    max: i64,
    show: impl Fn(i64) -> String,
    name: &str,
) -> bool {
    let value_w = 48.0;
    let track = Rect::from_min_max(
        pos2(cr.min.x + 8.0, cr.center().y - 2.0),
        pos2(cr.max.x - value_w - 8.0, cr.center().y + 2.0),
    );
    let hit = track.expand2(vec2(8.0, 14.0));
    let id = widgets::id_at(&format!("slider-{name}"), hit);
    let mut resp = ui.interact(hit, id, Sense::click_and_drag());
    let span = (max - min).max(1) as f32;
    if let Some(pos) = resp.interact_pointer_pos()
        && (resp.dragged() || resp.clicked())
    {
        let t = ((pos.x - track.min.x) / track.width()).clamp(0.0, 1.0);
        let nv = min + (t * span).round() as i64;
        if nv != *v {
            *v = nv;
            resp.mark_changed();
        }
    }
    if resp.has_focus() {
        let (l, r) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
            )
        });
        let step = ((max - min) / 20).max(1);
        if l || r {
            *v = (*v + if r { step } else { -step }).clamp(min, max);
            resp.mark_changed();
        }
    }
    let t = (*v - min) as f32 / span;
    let p = ui.painter();
    p.rect_filled(track, 4, theme::white_a(12));
    let mut fill = track;
    fill.set_width(track.width() * t);
    p.rect_filled(fill, 4, theme::ACCENT);
    let knob = pos2(track.min.x + track.width() * t, track.center().y);
    let knob_r = if resp.hovered() || resp.dragged() {
        9.0
    } else {
        8.0
    };
    p.circle_filled(knob, knob_r, Color32::WHITE);
    let vg = widgets::text(
        p,
        &show(*v),
        theme::inter(13.0, Weight::SemiBold),
        theme::TEXT,
        0.0,
        None,
        None,
    );
    p.galley(
        pos2(cr.max.x - vg.size().x, cr.center().y - vg.size().y / 2.0),
        vg,
        theme::TEXT,
    );
    let (n, val) = (name.to_owned(), *v);
    resp.widget_info(move || egui::WidgetInfo::slider(true, val as f64, n.clone()));
    resp.changed()
}

/// Lightbar swatch, "Custom" (colour picker) and "Default".
fn lightbar(app: &mut BreachApp, ui: &mut Ui, cr: Rect) {
    let cy = cr.center().y;
    let draft = &mut app.editor.draft;
    let current = draft.controller_color.as_deref().and_then(parse_hex);
    let small = |label, on| {
        Pill::new(
            label,
            if on {
                PillKind::Light
            } else {
                PillKind::Secondary
            },
        )
        .height(34.0)
        .pad(14.0, 14.0)
        .font(theme::inter(12.0, Weight::SemiBold))
    };
    let default_btn = small("Default", current.is_none());
    let custom_btn = small("Custom", current.is_some());
    let dw = default_btn.width(ui);
    let cw = custom_btn.width(ui);
    let d = default_btn.show_at(ui, pos2(cr.max.x - dw, cy - 17.0));
    let c = custom_btn.show_at(ui, pos2(cr.max.x - dw - 8.0 - cw, cy - 17.0));
    let swatch = pos2(cr.max.x - dw - cw - 16.0 - 14.0, cy);
    let color = current.unwrap_or(Color32::from_rgb(0x3B, 0x6C, 0xFF));
    let p = ui.painter();
    p.circle_filled(swatch, 14.0, theme::with_alpha(color, 0.3));
    p.circle_filled(swatch, 11.0, color);
    if d.clicked() {
        draft.controller_color = None;
    }
    let mut picked = color;
    let mut changed = false;
    egui::Popup::from_toggle_button_response(&c)
        .frame(popup_frame())
        .show(|ui| {
            changed = egui::color_picker::color_picker_color32(
                ui,
                &mut picked,
                egui::color_picker::Alpha::Opaque,
            );
        });
    if changed || (c.clicked() && current.is_none()) {
        draft.controller_color = Some(format!(
            "#{:02X}{:02X}{:02X}",
            picked.r(),
            picked.g(),
            picked.b()
        ));
    }
}

/// "Auto" plus each Vulkan device by name, in `--gpu` order.
fn gpu_picker(app: &mut BreachApp, ui: &mut Ui, cr: Rect) {
    let cy = cr.center().y;
    let gpus: Vec<breach_core::gpu::Gpu> = match &app.gpus {
        Some(Ok(list)) => list.clone(),
        _ => Vec::new(),
    };
    let current = app.editor.draft.gpu;
    let label = match current {
        None => "Auto".to_owned(),
        Some(i) => gpus
            .iter()
            .find(|g| g.index == i)
            .map_or_else(|| format!("Device {i} (not found)"), |g| g.name.clone()),
    };
    let pr = Rect::from_min_max(pos2(cr.min.x, cy - 20.0), pos2(cr.max.x, cy + 20.0));
    let resp = select_pill(ui, pr, &label, "GPU");
    let mut picked: Option<Option<u32>> = None;
    let status = match &app.gpus {
        None => Some("Detecting GPUs…".to_owned()),
        Some(Err(e)) => Some(format!("Couldn't list GPUs: {e}")),
        Some(Ok(l)) if l.is_empty() => Some("No Vulkan GPUs found".to_owned()),
        Some(Ok(_)) => None,
    };
    egui::Popup::from_toggle_button_response(&resp)
        .frame(popup_frame())
        .width(340.0)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            if menu_item(
                ui,
                "Auto",
                Some("Let the emulator choose"),
                current.is_none(),
            ) {
                picked = Some(None);
            }
            for g in &gpus {
                let sub = format!("{} · --gpu {}", g.kind.label(), g.index);
                if menu_item(ui, &g.name, Some(&sub), current == Some(g.index)) {
                    picked = Some(Some(g.index));
                }
            }
            if let Some(s) = &status {
                menu_item(ui, s, None, false);
            }
        });
    if let Some(v) = picked {
        app.editor.draft.gpu = v;
        egui::Popup::close_id(ui.ctx(), egui::Popup::default_response_id(&resp));
    }
}

fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

fn footer(app: &mut BreachApp, ui: &mut Ui, bar: Rect, page: Page) {
    let p = ui.painter().clone();
    p.hline(
        bar.x_range(),
        bar.min.y,
        Stroke::new(1.0, theme::white_a(6)),
    );
    let y = bar.center().y - 22.0;
    let dirty = app.editor.dirty();
    let mut x = bar.max.x - 32.0;
    let save_btn = Pill::new("Save", PillKind::Primary)
        .pad(24.0, 24.0)
        .font(theme::inter(14.0, Weight::Bold))
        .enabled(dirty);
    x -= save_btn.width(ui);
    let save_resp = save_btn.show_at(ui, pos2(x, y));
    let cancel = Pill::new("Cancel", PillKind::Secondary)
        .pad(18.0, 18.0)
        .enabled(dirty);
    x -= cancel.width(ui) + 12.0;
    let cancel_resp = cancel.show_at(ui, pos2(x, y));
    let reset_label = match app.editor.scope {
        Scope::Global => "Reset page",
        Scope::Game(..) => "Use global for page",
    };
    let reset = Pill::new(reset_label, PillKind::Ghost).pad(18.0, 18.0);
    x -= reset.width(ui) + 12.0;
    let reset_resp = reset.show_at(ui, pos2(x, y));

    let (status, color) = if dirty {
        ("Unsaved changes", theme::EXPERIMENTAL)
    } else if let Scope::Game(..) = app.editor.scope {
        (
            "Rows marked with a dot differ from Global",
            theme::TEXT_SUBTLE,
        )
    } else {
        ("", theme::TEXT_SUBTLE)
    };
    if !status.is_empty() {
        let g = widgets::text(
            &p,
            status,
            theme::inter(13.0, Weight::Regular),
            color,
            0.0,
            None,
            None,
        );
        p.galley(
            pos2(bar.min.x + 32.0, bar.center().y - g.size().y / 2.0),
            g,
            color,
        );
    }

    if reset_resp.clicked() {
        let base = app.editor.reset_base(&app.config);
        let keys: Vec<&str> = rows(page)
            .iter()
            .flat_map(|r| r.keys.iter().copied())
            .collect();
        copy_keys(&mut app.editor.draft, &base, &keys);
    }
    if cancel_resp.clicked() {
        app.editor.draft = app.editor.baseline.clone();
    }
    if save_resp.clicked() {
        save(app);
    }
}

/// Write the draft to `[global]` or the game's `[game.<id>]` table and save.
pub fn save(app: &mut BreachApp) {
    // The keymap belongs to the Controls screen.
    app.editor.sync_keymap(&app.config);
    let draft = app.editor.draft.clone();
    match app.editor.scope.clone() {
        Scope::Global => app.config.global = draft.clone(),
        Scope::Game(id, _) => match GameOverrides::diff(&app.config.global, &draft) {
            Ok(o) if o.is_empty() => {
                app.config.game.remove(&id);
            }
            Ok(o) => {
                app.config.game.insert(id, o);
            }
            Err(e) => {
                app.toast(format!("Couldn't save overrides: {e}"));
                return;
            }
        },
    }
    app.editor.baseline = draft;
    app.save_config();
}

// Launcher pages --------------------------------------------------------------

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
        let r = Rect::from_min_size(pos2(content.min.x, y), vec2(content.width(), ROW_H));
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
        y += ROW_H;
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

/// Breach's own launch behaviour: update check, the log drawer, the wrapper.
fn launcher(app: &mut BreachApp, ui: &mut Ui, content: Rect) {
    let p = ui.painter().clone();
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
            pos2(content.min.x, content.min.y + i as f32 * ROW_H),
            vec2(content.width(), ROW_H),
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

    // Launch wrapper (NixOS: steam-run).
    let r = Rect::from_min_size(
        pos2(content.min.x, content.min.y + 2.0 * ROW_H),
        vec2(content.width(), ROW_H + 8.0),
    );
    let g = widgets::text(
        &p,
        "Launch wrapper",
        theme::inter(14.0, Weight::Medium),
        theme::TEXT,
        0.0,
        None,
        None,
    );
    p.galley(pos2(r.min.x, r.center().y - 18.0), g, theme::TEXT);
    let active = breach_core::launch::wrapper();
    let desc = match (&app.config.launcher.wrapper, active.is_empty()) {
        (None, true) => "Auto: runs kyty_emulator directly".to_owned(),
        (None, false) => format!("Auto: through {} (NixOS)", active.join(" ")),
        (Some(_), _) => "Command kyty_emulator runs through; empty runs it directly".to_owned(),
    };
    let d = widgets::text(
        &p,
        &desc,
        theme::inter(12.0, Weight::Regular),
        theme::TEXT_SUBTLE,
        0.0,
        None,
        None,
    );
    p.galley(pos2(r.min.x, r.center().y + 3.0), d, theme::TEXT_SUBTLE);
    let mut w = app
        .config
        .launcher
        .wrapper
        .as_ref()
        .map(|v| v.join(" "))
        .unwrap_or_default();
    let fr = Rect::from_min_max(
        pos2(r.max.x - 300.0 - 90.0, r.center().y - 20.0),
        pos2(r.max.x - 90.0, r.center().y + 20.0),
    );
    if text_field(ui, fr, &mut w, "Auto", "Launch wrapper") {
        app.config.launcher.wrapper = Some(w.split_whitespace().map(str::to_owned).collect());
        changed = true;
    }
    let auto_on = app.config.launcher.wrapper.is_none();
    let auto = Pill::new(
        "Auto",
        if auto_on {
            PillKind::Light
        } else {
            PillKind::Secondary
        },
    )
    .height(34.0)
    .pad(16.0, 16.0)
    .font(theme::inter(12.0, Weight::SemiBold));
    let aw = auto.width(ui);
    if auto
        .show_at(ui, pos2(r.max.x - aw, r.center().y - 17.0))
        .clicked()
        && !auto_on
    {
        app.config.launcher.wrapper = None;
        changed = true;
    }
    row_line(ui, r);
    if changed {
        breach_core::launch::set_wrapper(breach_core::launch::resolve_wrapper(
            app.config.launcher.wrapper.as_deref(),
        ));
        app.save_config();
    }
}

fn about(app: &mut BreachApp, ui: &mut Ui, content: Rect) {
    let p = ui.painter().clone();
    let mut y = content.min.y + 8.0;
    let mut info: Vec<(String, String)> = Vec::new();
    if let Some(i) = app.installed() {
        info.push(("Runtime".into(), i.tag.clone()));
        info.push(("Installed in".into(), i.dir.display().to_string()));
    }
    if let Some(d) = &app.data_dir {
        info.push(("Data folder".into(), d.display().to_string()));
    }
    let cache_line = app.cache_size.map(|n| {
        format!(
            "{} of covers, backdrops and trophy icons",
            crate::app::format_size(n)
        )
    });
    if let Some(l) = &cache_line {
        info.push(("Cache".into(), l.clone()));
    }
    info.push(("Compatibility entries".into(), app.compat.len().to_string()));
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

    // Runtime: update, install, and switch between installed versions.
    let busy = matches!(
        app.runtime,
        RuntimeState::Installing(_) | RuntimeState::Detecting
    );
    let mut x = content.min.x;
    let by = y + 8.0;
    let update = app.update_available().map(str::to_owned);
    let primary = match (&update, app.installed().is_some()) {
        (Some(tag), _) => Some(format!("Install {tag}")),
        (None, false) => Some("Install KytyPS5".to_owned()),
        (None, true) => None,
    };
    if let Some(label) = primary {
        let b = Pill::new(&label, PillKind::Primary).enabled(!busy);
        let w = b.width(ui);
        if b.show_at(ui, pos2(x, by)).clicked() {
            app.install_runtime();
        }
        x += w + 12.0;
    }
    let check_label = if app.checking_update {
        "Checking…"
    } else {
        "Check for updates"
    };
    let check = Pill::new(check_label, PillKind::Secondary).enabled(!app.checking_update && !busy);
    let clear = Pill::new("Clear cache", PillKind::Ghost).enabled(!app.scanning);
    let cw = check.width(ui);
    if check.show_at(ui, pos2(x, by)).clicked() {
        app.check_update();
    }
    x += cw + 12.0;
    let clear_w = clear.width(ui);
    let clear_resp = clear.show_at(ui, pos2(x, by));
    let clear_resp = match &cache_line {
        Some(l) => clear_resp.on_hover_text(format!("Cache: {l}. Rebuilt on the next scan.")),
        None => clear_resp,
    };
    if clear_resp.clicked() {
        app.clear_cache();
    }
    x += clear_w + 16.0;
    if update.is_none()
        && let Some(latest) = &app.latest_tag
    {
        let g = widgets::text(
            &p,
            &format!("Up to date ({latest})"),
            theme::inter(13.0, Weight::Regular),
            theme::STATUS_IN_GAME,
            0.0,
            None,
            None,
        );
        p.galley(
            pos2(x, by + 22.0 - g.size().y / 2.0),
            g,
            theme::STATUS_IN_GAME,
        );
    }

    let Some(root) = app.data_dir.clone() else {
        return;
    };
    let tags = breach_core::runtime::installed_tags_newest_first(&root);
    if tags.len() < 2 {
        return;
    }
    let mut y = by + 44.0 + 28.0;
    let kg = widgets::caps_label(&p, "Installed versions");
    p.galley(pos2(content.min.x, y), kg, theme::TEXT_SUBTLE);
    y += 24.0;
    let current = app.installed().map(|i| i.tag.clone());
    let mut switch_to = None;
    for tag in &tags {
        let r = Rect::from_min_size(
            pos2(content.min.x, y),
            vec2(content.width().min(640.0), 48.0),
        );
        let g = widgets::text(
            &p,
            tag,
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
        if current.as_deref() == Some(tag.as_str()) {
            p.text(
                pos2(r.max.x, r.center().y),
                egui::Align2::RIGHT_CENTER,
                "In use",
                theme::inter(13.0, Weight::SemiBold),
                theme::ACCENT,
            );
        } else {
            let b = Pill::new("Use this version", PillKind::Secondary)
                .height(32.0)
                .pad(14.0, 14.0)
                .font(theme::inter(12.0, Weight::SemiBold))
                .enabled(!busy && !app.is_running());
            let w = b.width(ui);
            if b.show_at(ui, pos2(r.max.x - w, r.center().y - 16.0))
                .clicked()
            {
                switch_to = Some(tag.clone());
            }
        }
        row_line(ui, r);
        y += 48.0;
    }
    if let Some(tag) = switch_to {
        app.use_runtime(&tag);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every page fits the default window without scrolling, even with all of
    /// its conditional rows showing.
    #[test]
    fn pages_fit_without_scrolling() {
        for page in Page::ALL {
            let n = rows(page).len();
            assert!(n <= MAX_ROWS, "{page:?} has {n} rows (max {MAX_ROWS})");
        }
    }

    #[test]
    fn row_keys_are_settings_fields() {
        let fields = breach_core::config::settings_fields();
        for page in Page::ALL {
            for r in rows(page) {
                for k in r.keys {
                    assert!(fields.contains(k), "{page:?}: unknown key {k}");
                }
            }
        }
    }

    #[test]
    fn reset_and_use_global_copy_only_row_keys() {
        let base = Settings::default();
        let mut draft = base.clone();
        draft.screen_width = 1280;
        draft.screen_height = 720;
        draft.hdr = !base.hdr;
        draft.dlss_folder = Some("/x".into());
        copy_keys(
            &mut draft,
            &base,
            &["screen_width", "screen_height", "dlss_folder"],
        );
        assert_eq!(draft.screen_width, base.screen_width);
        assert_eq!(draft.dlss_folder, None);
        assert_ne!(draft.hdr, base.hdr);
    }

    #[test]
    fn every_choice_round_trips() {
        for page in Page::ALL {
            for r in rows(page) {
                if let Ctl::Choice {
                    options, get, set, ..
                } = r.ctl
                {
                    for i in 0..options.len() {
                        let mut s = Settings::default();
                        set(&mut s, i);
                        assert_eq!(get(&s), Some(i), "{} option {i}", r.label);
                    }
                }
            }
        }
    }
}
