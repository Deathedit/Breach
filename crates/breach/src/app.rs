//! Screen router, app state, and background job polling.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use breach_core::compat::CompatDb;
use breach_core::config::{self, Config};
use breach_core::launch::{self, LogLine, RunningGame};
use breach_core::library::{self, Game};
use breach_core::runtime::{self, Installed, Progress, Stage};
use crossbeam_channel::Receiver;
use egui::{Align2, CornerRadius, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, pos2, vec2};

use crate::jobs::{Jobs, Msg};
use crate::theme::{self, Weight};
use crate::widgets::{self, Icon, Pill, PillKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Library,
    Trophies,
    Controls,
    Settings,
}

impl Screen {
    pub const ALL: [Screen; 4] = [
        Screen::Library,
        Screen::Trophies,
        Screen::Controls,
        Screen::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Screen::Library => "Library",
            Screen::Trophies => "Trophies",
            Screen::Controls => "Controls",
            Screen::Settings => "Settings",
        }
    }

    /// Screens closed while a game runs: their changes only apply to the next
    /// start, so editing them mid-game would look like it did nothing.
    pub fn locked_while_running(self) -> bool {
        matches!(self, Screen::Controls | Screen::Settings)
    }
}

/// Hover text on anything that leads to a locked screen.
pub const LOCKED_HINT: &str = "Stop the game to change settings and controls";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryView {
    Shelf,
    List,
}

pub enum RuntimeState {
    Detecting,
    Missing,
    Installing(Option<Progress>),
    Installed(Installed),
    Failed(String),
}

#[derive(Default)]
pub struct GameArt {
    pub cover: Option<TextureHandle>,
    pub backdrop: Option<TextureHandle>,
}

struct Toast {
    text: String,
    at: Instant,
}

const MAX_LOG_LINES: usize = 5000;

pub struct BreachApp {
    pub jobs: Jobs,
    rx: Receiver<Msg>,

    pub config: Config,
    config_path: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,

    pub screen: Screen,
    pub view: LibraryView,
    pub search: String,
    pub settings_page: crate::screens::settings::Page,
    /// The Settings screen's working copy.
    pub editor: crate::screens::settings::Editor,

    pub games: Vec<Game>,
    pub scanning: bool,
    pub selected: Option<PathBuf>,
    pub art: HashMap<PathBuf, GameArt>,
    pub trophy_sets: HashMap<PathBuf, crate::trophy_data::TrophySet>,
    pub earned: crate::trophy_data::EarnedCache,
    pub trophy_icons: HashMap<PathBuf, crate::trophy_data::TrophyIcons>,
    icons_requested: std::collections::HashSet<PathBuf>,
    /// The game shown on the Trophies screen.
    pub trophy_game: Option<PathBuf>,
    pub trophy_filter: crate::screens::trophies::Filter,
    pub controls: crate::screens::controls::ControlsState,
    pub compat: CompatDb,

    pub runtime: RuntimeState,
    pub unsupported_flags: Vec<String>,
    /// Bytes in the cache, once measured.
    pub cache_size: Option<u64>,
    /// Vulkan GPUs in `--gpu` order; `None` until listed, `Some(Err)` if Vulkan failed.
    pub gpus: Option<Result<Vec<breach_core::gpu::Gpu>, String>>,
    /// Newest release tag, once checked.
    pub latest_tag: Option<String>,
    pub checking_update: bool,
    update_checked: bool,

    pub running: Option<RunningGame>,
    pub log: VecDeque<LogLine>,
    pub show_log: bool,
    picking_folder: bool,

    toasts: Vec<Toast>,
    devshot: Option<crate::devshot::DevShot>,
}

impl BreachApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);
        let (jobs, rx) = Jobs::new(cc.egui_ctx.clone());

        let mut toasts = Vec::new();
        // BREACH_CONFIG / BREACH_DATA_DIR override the OS paths (testing, portable installs).
        let config_path = match std::env::var_os("BREACH_CONFIG")
            .map(PathBuf::from)
            .map_or_else(config::default_path, Ok)
        {
            Ok(p) => Some(p),
            Err(e) => {
                toasts.push(Toast {
                    text: format!("{e}"),
                    at: Instant::now(),
                });
                None
            }
        };
        let config = match config_path.as_deref().map(config::load) {
            Some(Ok(c)) => c,
            Some(Err(e)) => {
                tracing::error!("loading config: {e}");
                toasts.push(Toast {
                    text: format!("Couldn't read config, using defaults: {e}"),
                    at: Instant::now(),
                });
                Config::default()
            }
            None => Config::default(),
        };
        let wrapper = launch::resolve_wrapper(config.launcher.wrapper.as_deref());
        if !wrapper.is_empty() {
            tracing::info!("running kyty_emulator through: {}", wrapper.join(" "));
        }
        launch::set_wrapper(wrapper);
        let view = if config.launcher.library_view == "list" {
            LibraryView::List
        } else {
            LibraryView::Shelf
        };

        let editor = crate::screens::settings::Editor::new(&config);
        let mut app = Self {
            jobs,
            rx,
            config,
            config_path,
            data_dir: std::env::var_os("BREACH_DATA_DIR")
                .map(PathBuf::from)
                .or_else(breach_core::paths::data_dir),
            screen: Screen::Library,
            view,
            search: String::new(),
            settings_page: crate::screens::settings::Page::GameFolders,
            editor,
            games: Vec::new(),
            scanning: false,
            selected: None,
            art: HashMap::new(),
            trophy_sets: HashMap::new(),
            earned: Default::default(),
            trophy_icons: HashMap::new(),
            icons_requested: Default::default(),
            trophy_game: None,
            trophy_filter: Default::default(),
            controls: Default::default(),
            compat: CompatDb::default(),
            runtime: RuntimeState::Detecting,
            unsupported_flags: Vec::new(),
            cache_size: None,
            gpus: None,
            latest_tag: None,
            checking_update: false,
            update_checked: false,
            running: None,
            log: VecDeque::new(),
            show_log: false,
            picking_folder: false,
            toasts,
            devshot: crate::devshot::DevShot::from_env(),
        };
        if let Some(shot) = app.devshot.take() {
            shot.apply(&mut app);
            app.devshot = Some(shot);
        }
        app.detect_runtime();
        app.load_compat();
        app.rescan();
        app.jobs.spawn("gpu-list", |r| {
            r.send(Msg::Gpus(
                breach_core::gpu::list().map_err(|e| e.to_string()),
            ));
        });
        app
    }

    // Actions -------------------------------------------------------------------

    pub fn toast(&mut self, text: impl Into<String>) {
        let text = text.into();
        tracing::warn!("{text}");
        self.toasts.push(Toast {
            text,
            at: Instant::now(),
        });
    }

    pub fn save_config(&mut self) {
        let Some(path) = self.config_path.clone() else {
            return;
        };
        if let Err(e) = config::save(&self.config, &path) {
            self.toast(format!("Couldn't save settings: {e}"));
        }
    }

    pub fn rescan(&mut self) {
        let folders = self.config.launcher.game_folders.clone();
        if folders.is_empty() {
            self.games.clear();
            return;
        }
        if self.scanning {
            return;
        }
        self.scanning = true;
        let data_dir = self.data_dir.clone();
        self.jobs.spawn("scan", move |r| {
            let start = Instant::now();
            let games = library::scan(&folders);
            let elapsed = start.elapsed();
            tracing::info!("scanned {} games in {:?}", games.len(), elapsed);
            // Art and trophies follow the list so titles show up first: cached
            // games right away, then the rest are extracted and cached.
            let all = games.clone();
            r.send(Msg::Scanned { games, elapsed });
            let cache = data_dir.as_deref().map(crate::cache::Cache::new);
            let mut todo = Vec::new();
            for g in &all {
                match cache.as_ref().and_then(|c| c.load(g)) {
                    Some(hit) => {
                        r.send(Msg::Art(hit.art.to_decoded(g.path.clone())));
                        if let Some(set) = hit.trophies {
                            r.send(Msg::Trophies {
                                key: g.path.clone(),
                                set,
                            });
                        }
                    }
                    None => todo.push(g),
                }
            }
            tracing::info!(
                "{} games from cache, {} to extract",
                all.len() - todo.len(),
                todo.len()
            );
            for g in todo {
                let art = crate::art::render(g);
                r.send(Msg::Art(art.to_decoded(g.path.clone())));
                let pack = match crate::trophy_data::TrophyPack::read(g) {
                    Ok(p) => p,
                    Err(e) => {
                        tracing::warn!("{}: trophies: {e}", g.path.display());
                        None
                    }
                };
                if let Some(p) = &pack {
                    r.send(Msg::Trophies {
                        key: g.path.clone(),
                        set: p.set.clone(),
                    });
                }
                if let Some(c) = &cache
                    && let Err(e) = c.store(g, &art, pack.as_ref())
                {
                    tracing::warn!("caching {}: {e}", g.path.display());
                }
            }
            if let Some(c) = &cache {
                c.prune(&all);
                r.send(Msg::CacheSize(c.size_bytes()));
            }
        });
    }

    fn detect_runtime(&mut self) {
        let Some(root) = self.data_dir.clone() else {
            self.runtime = RuntimeState::Failed("No data directory on this system".into());
            return;
        };
        self.runtime = RuntimeState::Detecting;
        self.jobs.spawn("runtime-detect", move |r| {
            let res = runtime::installed(&root).map_err(|e| e.to_string());
            if let Ok(Some(inst)) = &res {
                match runtime::emulator_path(inst).map(|p| launch::unsupported_flags(&p)) {
                    Ok(Ok(missing)) => r.send(Msg::UnsupportedFlags(missing)),
                    Ok(Err(e)) => tracing::warn!("checking --help: {e}"),
                    Err(e) => tracing::warn!("finding kyty_emulator: {e}"),
                }
            }
            r.send(Msg::RuntimeDetected(res));
        });
    }

    pub fn install_runtime(&mut self) {
        let Some(root) = self.data_dir.clone() else {
            return;
        };
        if matches!(self.runtime, RuntimeState::Installing(_)) {
            return;
        }
        self.runtime = RuntimeState::Installing(None);
        self.jobs.spawn("runtime-install", move |r| {
            let res = runtime::latest_release().and_then(|release| {
                tracing::info!("installing {} ({})", release.tag, release.asset.name);
                runtime::install(&root, &release, &mut |p| r.send(Msg::InstallProgress(p)))
            });
            r.send(Msg::InstallFinished(res.map_err(|e| e.to_string())));
        });
    }

    /// Ask GitHub for the newest KytyPS5 release (Settings › About, or on startup).
    pub fn check_update(&mut self) {
        if self.checking_update {
            return;
        }
        self.checking_update = true;
        self.update_checked = true;
        self.jobs.spawn("runtime-update-check", |r| {
            let res = runtime::latest_release()
                .map(|rel| rel.tag)
                .map_err(|e| e.to_string());
            r.send(Msg::LatestRelease(res));
        });
    }

    /// The newest release, if it isn't the runtime in use.
    pub fn update_available(&self) -> Option<&str> {
        let latest = self.latest_tag.as_deref()?;
        let current = self.installed()?.tag.as_str();
        (latest != current).then_some(latest)
    }

    /// Delete the cache, then rescan to rebuild it.
    pub fn clear_cache(&mut self) {
        let Some(dir) = self.data_dir.clone() else {
            return;
        };
        if let Err(e) = crate::cache::Cache::new(&dir).clear() {
            self.toast(format!("Couldn't clear the cache: {e}"));
            return;
        }
        self.cache_size = Some(0);
        self.icons_requested.clear();
        self.trophy_icons.clear();
        self.rescan();
    }

    /// Switch to another installed runtime (rollback).
    pub fn use_runtime(&mut self, tag: &str) {
        let Some(root) = self.data_dir.clone() else {
            return;
        };
        match runtime::set_current(&root, tag) {
            Ok(()) => self.detect_runtime(),
            Err(e) => self.toast(format!("Couldn't switch runtime: {e}")),
        }
    }

    fn load_compat(&mut self) {
        let Some(dir) = self.data_dir.clone() else {
            return;
        };
        self.jobs.spawn("compat", move |r| {
            match breach_core::compat::load_cached(&dir) {
                Ok(db) => r.send(Msg::Compat { db, fresh: false }),
                Err(e) => tracing::warn!("compat cache: {e}"),
            }
            match breach_core::compat::refresh(&dir) {
                Ok(db) => r.send(Msg::Compat { db, fresh: true }),
                Err(e) => tracing::warn!("compat refresh: {e}"),
            }
        });
    }

    pub fn pick_folder(&mut self) {
        if self.picking_folder {
            return;
        }
        self.picking_folder = true;
        self.jobs.spawn("folder-dialog", |r| {
            let picked = rfd::FileDialog::new()
                .set_title("Add game folder")
                .pick_folder();
            r.send(Msg::FolderPicked(picked));
        });
    }

    pub fn remove_folder(&mut self, idx: usize) {
        if idx < self.config.launcher.game_folders.len() {
            self.config.launcher.game_folders.remove(idx);
            self.save_config();
            self.rescan_after_change();
        }
    }

    fn rescan_after_change(&mut self) {
        self.scanning = false; // a stale scan result is replaced by the next one
        self.rescan();
    }

    pub fn set_view(&mut self, view: LibraryView) {
        self.view = view;
        self.config.launcher.library_view = match view {
            LibraryView::Shelf => "shelf",
            LibraryView::List => "list",
        }
        .into();
        self.save_config();
    }

    pub fn installed(&self) -> Option<&Installed> {
        match &self.runtime {
            RuntimeState::Installed(i) => Some(i),
            _ => None,
        }
    }

    /// The emulator's working directory: saves, trophies and caches.
    pub fn user_dir(&self) -> Option<PathBuf> {
        self.data_dir.as_deref().map(runtime::user_dir)
    }

    /// Decode a game's trophy icons in the background, once.
    pub fn request_trophy_icons(&mut self, game: &Game) {
        if !self.icons_requested.insert(game.path.clone()) {
            return;
        }
        let game = game.clone();
        let data_dir = self.data_dir.clone();
        self.jobs.spawn("trophy-icons", move |r| {
            // From the cache if the scan already stored this game, else from the package.
            let cached = data_dir
                .as_deref()
                .map(crate::cache::Cache::new)
                .and_then(|c| c.load_icons(&game));
            let icons = match cached {
                Some((set, icons)) => {
                    crate::trophy_data::DecodedIcons::new(game.path.clone(), set.as_ref(), &icons)
                }
                None => match crate::trophy_data::TrophyPack::read(&game) {
                    Ok(Some(p)) => crate::trophy_data::DecodedIcons::new(
                        game.path.clone(),
                        p.set_icon.as_ref(),
                        &p.icons,
                    ),
                    Ok(None) => return,
                    Err(e) => {
                        tracing::warn!("{}: trophy icons: {e}", game.path.display());
                        return;
                    }
                },
            };
            r.send(Msg::TrophyIcons(icons));
        });
    }

    pub fn selected_game(&self) -> Option<&Game> {
        let sel = self.selected.as_ref()?;
        self.games.iter().find(|g| &g.path == sel)
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    pub fn play(&mut self, game: &Game) {
        if self.running.is_some() {
            self.toast("A game is already running");
            return;
        }
        let Some(inst) = self.installed().cloned() else {
            self.toast("Install the KytyPS5 runtime first");
            return;
        };
        let exe = match runtime::emulator_path(&inst) {
            Ok(p) => p,
            Err(e) => {
                self.toast(format!("{e}"));
                return;
            }
        };
        let settings = self.config.effective(&game.title_id);
        // The emulator aborts on a bad --keymap entry; catch that here instead.
        if let Some(e) = breach_core::keymap::validate(&settings.keymap).first() {
            self.toast(format!("Fix this binding in Controls first: {e}"));
            return;
        }
        let args = launch::build_args(&settings, game);
        tracing::info!("launching {} {}", exe.display(), args.join(" "));
        self.log.clear();
        self.log.push_back(LogLine::Stdout(format!(
            "$ {} {}",
            exe.display(),
            args.join(" ")
        )));
        let user_dir = self.user_dir();
        if let Some(dir) = &user_dir {
            match runtime::migrate_user_data(&inst.dir, dir) {
                Ok(moved) if !moved.is_empty() => {
                    tracing::info!("moved {} into {}", moved.join(", "), dir.display());
                }
                Ok(_) => {}
                Err(e) => tracing::warn!("moving emulator data to {}: {e}", dir.display()),
            }
        }
        match launch::spawn_in(&exe, user_dir.as_deref(), &args, &game.title_id) {
            Ok(running) => {
                // Forward output into the job channel so new lines trigger a repaint.
                let output = running.output.clone();
                self.jobs.spawn("emulator-log", move |r| {
                    for line in output.iter() {
                        let done = matches!(line, LogLine::Exited(_));
                        r.send(Msg::Log(line));
                        if done {
                            break;
                        }
                    }
                });
                self.running = Some(running);
                self.show_log = true;
            }
            Err(e) => self.toast(format!("Couldn't start the emulator: {e}")),
        }
    }

    pub fn stop(&mut self) {
        if let Some(r) = self.running.as_mut()
            && let Err(e) = r.kill()
        {
            self.toast(format!("Couldn't stop the emulator: {e}"));
        }
    }

    // Messages --------------------------------------------------------------------

    fn handle(&mut self, ctx: &egui::Context, msg: Msg) {
        match msg {
            Msg::Scanned { games, elapsed } => {
                self.scanning = false;
                tracing::info!("{} games ({elapsed:?})", games.len());
                if self.selected_game().is_none()
                    || !games
                        .iter()
                        .any(|g| Some(&g.path) == self.selected.as_ref())
                {
                    self.selected = games.first().map(|g| g.path.clone());
                }
                self.art.retain(|k, _| games.iter().any(|g| &g.path == k));
                self.games = games;
            }
            Msg::Art(art) => {
                let name = art.key.to_string_lossy().into_owned();
                let entry = self.art.entry(art.key).or_default();
                let opts = egui::TextureOptions::LINEAR;
                if let Some(img) = art.cover {
                    entry.cover = Some(ctx.load_texture(format!("cover:{name}"), img, opts));
                }
                if let Some(img) = art.backdrop {
                    entry.backdrop = Some(ctx.load_texture(format!("backdrop:{name}"), img, opts));
                }
            }
            Msg::Trophies { key, set } => {
                self.trophy_sets.insert(key, set);
                self.earned.invalidate();
            }
            Msg::TrophyIcons(icons) => {
                let name = icons.key.to_string_lossy().into_owned();
                let opts = egui::TextureOptions::LINEAR;
                let entry = self.trophy_icons.entry(icons.key).or_default();
                if let Some(img) = icons.set {
                    entry.set = Some(ctx.load_texture(format!("trophy-set:{name}"), img, opts));
                }
                for (id, img) in icons.trophies {
                    let tex = ctx.load_texture(format!("trophy:{name}:{id}"), img, opts);
                    entry.by_id.insert(id, tex);
                }
            }
            Msg::RuntimeDetected(res) => {
                self.runtime = match res {
                    Ok(Some(i)) => RuntimeState::Installed(i),
                    Ok(None) => RuntimeState::Missing,
                    Err(e) => RuntimeState::Failed(e),
                };
                if matches!(self.runtime, RuntimeState::Installed(_))
                    && self.config.launcher.check_updates_on_startup
                    && !self.update_checked
                {
                    self.check_update();
                }
            }
            Msg::CacheSize(n) => self.cache_size = Some(n),
            Msg::Gpus(res) => {
                match &res {
                    Ok(list) => tracing::info!(
                        "Vulkan GPUs: {}",
                        list.iter()
                            .map(|g| format!("{} {}", g.index, g.name))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    Err(e) => tracing::warn!("listing GPUs: {e}"),
                }
                self.gpus = Some(res);
            }
            Msg::LatestRelease(res) => {
                self.checking_update = false;
                match res {
                    Ok(tag) => {
                        self.latest_tag = Some(tag);
                        if let Some(t) = self.update_available().map(str::to_owned) {
                            self.toast(format!("KytyPS5 {t} is available in Settings › About"));
                        }
                    }
                    Err(e) => self.toast(format!("Couldn't check for updates: {e}")),
                }
            }
            Msg::InstallProgress(p) => self.runtime = RuntimeState::Installing(Some(p)),
            Msg::InstallFinished(res) => match res {
                Ok(i) => {
                    self.runtime = RuntimeState::Installed(i);
                    // Re-detect so the version line and --help check come from the binary.
                    self.detect_runtime();
                }
                Err(e) => {
                    self.toast(format!("Runtime install failed: {e}"));
                    self.runtime = RuntimeState::Failed(e);
                }
            },
            Msg::Compat { db, fresh } => {
                if fresh || self.compat.entries.is_empty() {
                    self.compat = db;
                }
            }
            Msg::UnsupportedFlags(flags) => {
                if !flags.is_empty() {
                    tracing::warn!("runtime doesn't list these flags: {}", flags.join(", "));
                }
                self.unsupported_flags = flags;
            }
            Msg::PathPicked { key, path } => self.editor.set_path(key, path),
            Msg::FolderPicked(p) => {
                self.picking_folder = false;
                if let Some(p) = p {
                    if !self.config.launcher.game_folders.contains(&p) {
                        self.config.launcher.game_folders.push(p);
                        self.save_config();
                    }
                    self.rescan_after_change();
                }
            }
            Msg::Log(line) => {
                if let LogLine::Exited(code) = line {
                    self.running = None;
                    if code == Some(0) && self.config.launcher.close_log_on_exit {
                        self.show_log = false;
                    }
                }
                self.log.push_back(line);
                while self.log.len() > MAX_LOG_LINES {
                    self.log.pop_front();
                }
            }
            Msg::Error(e) => self.toast(e),
        }
    }

    // Shared chrome -------------------------------------------------------------

    /// Top bar: logo and the four screens. Returns the rect left for screen-specific controls.
    pub fn header(&mut self, ui: &mut Ui, area: Rect) -> Rect {
        let h = theme::CONTROL_H;
        let y = area.min.y + theme::TOP_BAR_PAD;
        let mut x = area.min.x + theme::GUTTER;
        let p = ui.painter().clone();
        let logo = Rect::from_min_size(pos2(x, y + (h - 28.0) / 2.0), vec2(28.0, 28.0));
        widgets::icons::paint(&p, Icon::Logo, logo, 28.0, theme::ACCENT);
        x += 38.0;
        let g = widgets::text(
            &p,
            "breach",
            theme::sora(21.0, Weight::Bold),
            theme::TEXT,
            -0.02,
            None,
            None,
        );
        p.galley(pos2(x, y + (h - g.size().y) / 2.0), g.clone(), theme::TEXT);
        x += g.size().x + 32.0;

        for screen in Screen::ALL {
            let on = self.screen == screen;
            let locked = self.running.is_some() && screen.locked_while_running();
            let font = theme::inter(14.0, if on { Weight::SemiBold } else { Weight::Medium });
            let g = widgets::text(&p, screen.label(), font, theme::TEXT, 0.0, None, None);
            let r =
                Rect::from_min_size(pos2(x, y + (h - 38.0) / 2.0), vec2(g.size().x + 32.0, 38.0));
            let sense = if locked {
                Sense::hover()
            } else {
                Sense::click()
            };
            let resp = ui.interact(r, widgets::id_at("nav", r), sense);
            let color = if locked {
                theme::white_a(28)
            } else if on {
                theme::WHITE
            } else if resp.hovered() {
                theme::TEXT
            } else {
                theme::TEXT_MUTED
            };
            if on {
                p.rect_filled(r, theme::PILL, theme::white_a(9));
            } else if resp.hovered() && !locked {
                p.rect_filled(r, theme::PILL, theme::white_a(4));
            }
            let g = widgets::text(
                &p,
                screen.label(),
                theme::inter(14.0, if on { Weight::SemiBold } else { Weight::Medium }),
                color,
                0.0,
                None,
                None,
            );
            p.galley(r.center() - g.size() / 2.0, g, color);
            let label = screen.label().to_owned();
            resp.widget_info(move || {
                egui::WidgetInfo::selected(egui::accesskit::Role::Tab, !locked, on, label.clone())
            });
            if locked {
                resp.on_hover_text(LOCKED_HINT);
            } else if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.screen = screen;
            }
            x += r.width() + 4.0;
        }
        Rect::from_min_max(pos2(x + 32.0, y), pos2(area.max.x - theme::GUTTER, y + h))
    }

    /// The profile chip ("K Kyty"). Its right edge sits at `right`.
    pub fn profile_chip(&mut self, ui: &mut Ui, right: f32, y: f32) -> Rect {
        let p = ui.painter().clone();
        let name = if self.config.global.user_name.is_empty() {
            "Player".to_owned()
        } else {
            self.config.global.user_name.clone()
        };
        let g = widgets::text(
            &p,
            &name,
            theme::inter(14.0, Weight::SemiBold),
            theme::TEXT,
            0.0,
            None,
            None,
        );
        let w = 6.0 + 32.0 + 10.0 + g.size().x + 14.0;
        let r = Rect::from_min_size(pos2(right - w, y), vec2(w, theme::CONTROL_H));
        let locked = self.running.is_some();
        let sense = if locked {
            Sense::hover()
        } else {
            Sense::click()
        };
        let resp = ui.interact(r, widgets::id_at("profile", r), sense);
        p.rect(
            r,
            theme::PILL,
            theme::white_a(if resp.hovered() { 10 } else { 6 }),
            Stroke::new(1.0, theme::white_a(10)),
            StrokeKind::Inside,
        );
        let c = pos2(r.min.x + 6.0 + 16.0, r.center().y);
        p.circle_filled(c, 16.0, theme::AVATAR);
        let initial: String = name
            .chars()
            .next()
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_default();
        p.text(
            c,
            Align2::CENTER_CENTER,
            initial,
            theme::inter(13.0, Weight::SemiBold),
            theme::ACCENT,
        );
        p.galley(
            pos2(r.min.x + 48.0, r.center().y - g.size().y / 2.0),
            g,
            theme::TEXT,
        );
        let label = format!("Profile: {name}");
        resp.widget_info(move || {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, !locked, label.clone())
        });
        if locked {
            resp.on_hover_text(LOCKED_HINT);
        } else if resp
            .on_hover_text("Profile settings")
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.screen = Screen::Settings;
            crate::screens::settings::open_global(self, crate::screens::settings::Page::Profile);
        }
        r
    }

    /// Bottom drawer with the emulator's output.
    fn log_drawer(&mut self, ui: &mut Ui, area: Rect) {
        let h = (area.height() * 0.42).clamp(220.0, 420.0);
        let rect = Rect::from_min_max(
            pos2(area.min.x + theme::GUTTER, area.max.y - h - 56.0),
            pos2(area.max.x - theme::GUTTER, area.max.y - 56.0),
        );
        let p = ui.painter().clone();
        p.add(
            egui::epaint::Shadow {
                offset: [0, 20],
                blur: 60,
                spread: 0,
                color: egui::Color32::from_black_alpha(160),
            }
            .as_shape(rect, CornerRadius::same(20)),
        );
        widgets::card(&p, rect, theme::CARD_RADIUS_SMALL);
        let title = match &self.running {
            Some(r) => format!("Emulator output · {} · running", r.title_id),
            None => "Emulator output".to_owned(),
        };
        let g = widgets::text(
            &p,
            &title,
            theme::inter(14.0, Weight::SemiBold),
            theme::TEXT,
            0.0,
            None,
            None,
        );
        p.galley(pos2(rect.min.x + 20.0, rect.min.y + 18.0), g, theme::TEXT);

        let close =
            Rect::from_min_size(pos2(rect.max.x - 52.0, rect.min.y + 10.0), vec2(36.0, 36.0));
        if widgets::icon_button(ui, close, Icon::Close, "Hide log", true).clicked() {
            self.show_log = false;
        }
        if self.running.is_some() {
            let stop = Pill::new("Stop game", PillKind::Secondary)
                .height(36.0)
                .pad(16.0, 16.0);
            let w = stop.width(ui);
            if stop
                .show_at(ui, pos2(close.min.x - 10.0 - w, rect.min.y + 10.0))
                .clicked()
            {
                self.stop();
            }
        }

        let body = Rect::from_min_max(
            pos2(rect.min.x + 16.0, rect.min.y + 56.0),
            pos2(rect.max.x - 16.0, rect.max.y - 12.0),
        );
        p.line_segment(
            [
                pos2(rect.min.x, body.min.y - 4.0),
                pos2(rect.max.x, body.min.y - 4.0),
            ],
            Stroke::new(1.0, theme::white_a(6)),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let font = egui::FontId::monospace(12.5);
                    for line in &self.log {
                        let (text, color) = match line {
                            LogLine::Stdout(s) => (s.clone(), theme::TEXT_SECONDARY),
                            LogLine::Stderr(s) => (s.clone(), theme::STATUS_MAIN_MENU),
                            LogLine::Exited(Some(c)) => {
                                (format!("— exited with code {c}"), theme::TEXT_SUBTLE)
                            }
                            LogLine::Exited(None) => {
                                ("— terminated".to_owned(), theme::TEXT_SUBTLE)
                            }
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(text).font(font.clone()).color(color),
                            )
                            .wrap(),
                        );
                    }
                });
        });
    }

    fn toasts(&mut self, ui: &mut Ui, area: Rect) {
        self.toasts
            .retain(|t| t.at.elapsed() < Duration::from_secs(8));
        let p = ui.painter().clone();
        let mut y = area.max.y - 60.0;
        let mut dismiss = None;
        for (i, t) in self.toasts.iter().enumerate().rev() {
            let g = widgets::text(
                &p,
                &t.text,
                theme::inter(13.0, Weight::Medium),
                theme::TEXT,
                0.0,
                Some(380.0),
                None,
            );
            let size = g.size() + vec2(36.0, 24.0);
            let r =
                Rect::from_min_size(pos2(area.max.x - theme::GUTTER - size.x, y - size.y), size);
            let resp = ui.interact(r, egui::Id::unique(("toast", i)), Sense::click());
            p.rect(
                r,
                14,
                theme::RAISED,
                Stroke::new(1.0, theme::white_a(12)),
                StrokeKind::Inside,
            );
            p.circle_filled(
                pos2(r.min.x + 14.0, r.min.y + 12.0 + 8.0),
                3.0,
                theme::STATUS_MAIN_MENU,
            );
            p.galley(r.min + vec2(24.0, 12.0), g, theme::TEXT);
            if resp.clicked() {
                dismiss = Some(i);
            }
            y = r.min.y - 10.0;
        }
        if let Some(i) = dismiss {
            self.toasts.remove(i);
        }
        if !self.toasts.is_empty() {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
    }
}

/// Format a byte count the way the design does (binary units, labelled GB/MB).
pub fn format_size(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GB", b / GIB)
    } else {
        format!("{:.0} MB", (b / MIB).max(1.0))
    }
}

pub fn stage_label(p: &Progress) -> String {
    let pct = p
        .total
        .filter(|t| *t > 0)
        .map(|t| p.done as f64 / t as f64 * 100.0);
    match (p.stage, pct) {
        (Stage::Downloading, Some(pct)) => format!(
            "Downloading… {pct:.0}%  ({} / {})",
            format_size(p.done),
            format_size(p.total.unwrap_or(0))
        ),
        (Stage::Downloading, None) => format!("Downloading… {}", format_size(p.done)),
        (Stage::Verifying, _) => "Verifying SHA-256…".into(),
        (Stage::Unpacking, _) => "Unpacking…".into(),
        (Stage::Done, _) => "Done".into(),
    }
}

impl eframe::App for BreachApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(msg) = self.rx.try_recv() {
            self.handle(ctx, msg);
        }
        if let Some(r) = self.running.as_mut()
            && let Ok(Some(_)) = r.try_wait()
        {
            // The log forwarder delivers `Exited`; keep polling until it arrives.
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if self.running.is_some() && self.screen.locked_while_running() {
            self.controls.cancel_capture();
            self.screen = Screen::Library;
        }
        let user_dir = self.user_dir();
        self.earned.refresh(
            &self.games,
            &self.trophy_sets,
            &self.config,
            user_dir.as_deref(),
        );
        if self.screen == Screen::Trophies || self.running.is_some() {
            ctx.request_repaint_after(crate::trophy_data::EarnedCache::INTERVAL);
        }
        if let Some(id) = self.devshot.as_ref().and_then(|s| s.settings_game.clone())
            && let Some(game) = self.games.iter().find(|g| g.title_id == id).cloned()
        {
            let page = self.settings_page;
            crate::screens::settings::open_for_game(self, &game);
            self.settings_page = page;
            if let Some(s) = self.devshot.as_mut() {
                s.settings_game = None;
            }
        }
        if let Some(shot) = self.devshot.as_mut() {
            shot.tick(ctx);
            if shot.autoplay
                && self.installed().is_some()
                && let Some(game) = self.selected_game().cloned()
            {
                if let Some(s) = self.devshot.as_mut() {
                    s.autoplay = false;
                }
                self.play(&game);
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0.0, theme::BG);
        match self.screen {
            Screen::Library => crate::screens::library::show(self, ui, area),
            Screen::Trophies => crate::screens::trophies::show(self, ui, area),
            Screen::Controls => crate::screens::controls::show(self, ui, area),
            Screen::Settings => crate::screens::settings::show(self, ui, area),
        }
        if self.show_log {
            self.log_drawer(ui, area);
        }
        self.toasts(ui, area);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::BG.to_normalized_gamma_f32()
    }
}

/// Footer: the runtime version only.
pub fn footer(app: &BreachApp, ui: &mut Ui, area: Rect) {
    let rect = Rect::from_min_max(pos2(area.min.x, area.max.y - 44.0), area.max);
    let p = ui.painter();
    p.hline(
        rect.x_range(),
        rect.min.y,
        Stroke::new(1.0, theme::white_a(7)),
    );
    let text = match &app.runtime {
        RuntimeState::Installed(i) => match &i.version {
            Some(v) => {
                let mut s = format!("Kyty {} · {}", v.ver, v.git);
                if let Some(d) = &v.date {
                    s.push_str(" · ");
                    s.push_str(d);
                }
                s
            }
            None => format!("Kyty · {}", i.tag),
        },
        RuntimeState::Detecting => "Checking KytyPS5 runtime…".into(),
        RuntimeState::Installing(_) => "Installing KytyPS5…".into(),
        RuntimeState::Missing => "KytyPS5 not installed".into(),
        RuntimeState::Failed(_) => "KytyPS5 runtime unavailable".into(),
    };
    let g = widgets::text(
        p,
        &text,
        theme::inter(12.0, Weight::Regular),
        theme::TEXT_SUBTLE,
        0.0,
        None,
        None,
    );
    p.galley(
        pos2(
            rect.min.x + theme::GUTTER,
            rect.center().y - g.size().y / 2.0,
        ),
        g,
        theme::TEXT_SUBTLE,
    );
}
