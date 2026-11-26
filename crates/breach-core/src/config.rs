//! Breach's own settings: TOML in the OS config dir. Owner: sub-agent A.
//!
//! File layout (`~/.config/breach/config.toml`):
//!
//! ```toml
//! [launcher]          # Breach-only settings (game folders, updates, log window)
//! [global]            # emulator settings, see `Settings`
//! [game.PPSA01341]    # per-titleId overrides, any subset of `[global]` keys
//! ```
//!
//! The field names on `Settings`, `LauncherSettings` and `Config` are the shared
//! contract with the UI. Add fields freely; don't rename or remove these.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("no config directory available on this system")]
    NoConfigDir,
    #[error("reading or writing {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("parsing {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("serializing config: {0}")]
    Serialize(#[from] toml::ser::Error),
    #[error("invalid per-game override for {title_id}: {message}")]
    Override { title_id: String, message: String },
}

/// The whole config file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub launcher: LauncherSettings,
    pub global: Settings,
    /// Per-game overrides keyed by `titleId`.
    pub game: BTreeMap<String, GameOverrides>,
}

/// Settings that only Breach uses (never turned into emulator flags).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherSettings {
    pub game_folders: Vec<PathBuf>,
    pub check_updates_on_startup: bool,
    /// "Close terminal automatically": close the log view when the game exits cleanly.
    pub close_log_on_exit: bool,
    /// "shelf" or "list".
    pub library_view: String,
    /// Command to run `kyty_emulator` through, e.g. `["steam-run"]`.
    /// Unset = auto (`steam-run` on NixOS if available); `[]` = run directly.
    pub wrapper: Option<Vec<String>>,
}

/// `--present-mode`. Serialized with the emulator's spelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PresentMode {
    Fifo,
    Mailbox,
    Immediate,
}

/// `--pssr-upscaler`. Serialized with the emulator's spelling (`DLSS`, `FSR`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PssrUpscaler {
    Linear,
    #[serde(rename = "DLSS", alias = "Dlss")]
    Dlss,
    #[serde(rename = "FSR", alias = "Fsr")]
    Fsr,
}

/// `--audio-output`. Serialized with the emulator's spelling (`TV`, `AVReceiver`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioOutput {
    #[serde(rename = "TV", alias = "Tv")]
    Tv,
    #[serde(rename = "AVReceiver", alias = "AvReceiver")]
    AvReceiver,
    SoundBar,
    Headphones,
}

/// `--shader-log-direction` / `--printf-direction`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogDirection {
    Silent,
    Console,
    File,
}

impl PresentMode {
    /// The `--present-mode` value.
    pub fn as_flag(self) -> &'static str {
        match self {
            PresentMode::Fifo => "Fifo",
            PresentMode::Mailbox => "Mailbox",
            PresentMode::Immediate => "Immediate",
        }
    }
}

impl PssrUpscaler {
    /// The `--pssr-upscaler` value.
    pub fn as_flag(self) -> &'static str {
        match self {
            PssrUpscaler::Linear => "Linear",
            PssrUpscaler::Dlss => "DLSS",
            PssrUpscaler::Fsr => "FSR",
        }
    }
}

impl AudioOutput {
    /// The `--audio-output` value.
    pub fn as_flag(self) -> &'static str {
        match self {
            AudioOutput::Tv => "TV",
            AudioOutput::AvReceiver => "AVReceiver",
            AudioOutput::SoundBar => "SoundBar",
            AudioOutput::Headphones => "Headphones",
        }
    }
}

impl LogDirection {
    /// The `--shader-log-direction` / `--printf-direction` value.
    pub fn as_flag(self) -> &'static str {
        match self {
            LogDirection::Silent => "Silent",
            LogDirection::Console => "Console",
            LogDirection::File => "File",
        }
    }
}

/// Emulator settings: everything that maps to a `kyty_emulator` flag.
/// Defaults match the design's Settings page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // User profile
    pub user_name: String,
    pub user_id: u32,
    pub console_language: u8,

    // Graphics & display
    pub screen_width: u32,
    pub screen_height: u32,
    pub present_mode: PresentMode,
    pub vblank_frequency: u32,
    /// `None` = Auto.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<u32>,
    pub readback_linear_images: bool,
    pub readback_tiled_images: bool,
    pub readback_storage_images: bool,
    pub tessellation: bool,
    pub occlusion_queries: bool,
    pub hdr: bool,
    pub shader_cache: bool,
    pub relaxed_shader_float: bool,
    pub native_rt: bool,

    // PS5 Pro & window
    pub pro_mode: bool,
    pub pssr_upscaler: PssrUpscaler,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dlss_folder: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fsr_folder: Option<PathBuf>,
    pub fullscreen: bool,
    pub hide_cursor: bool,
    pub stretch: bool,
    pub perf_overlay: bool,
    pub skip_notice_screen: bool,

    // Audio
    /// `None` = no microphone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mic: Option<String>,
    pub audio_output: AudioOutput,
    pub audio_3d: bool,

    // Controller
    /// `#RRGGBB`; `None` = Default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub controller_color: Option<String>,
    pub controller_vibration: u8,
    pub controller_volume: u8,
    pub keyboard_player: u8,
    /// `Control -> Input`, one `--keymap Control=Input` each.
    pub keymap: BTreeMap<String, String>,

    // Compatibility
    pub amd_cpu: bool,
    pub guest_tsc: bool,

    // Notifications
    pub trophy_notifications: bool,
    pub trophy_duration: u8,

    // Network
    pub network_connected: bool,
    pub emulate_psn: bool,

    // Debug
    pub vulkan_validation: bool,
    pub shader_validation: bool,
    pub renderdoc: bool,
    pub command_buffer_dump: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command_buffer_dump_folder: Option<PathBuf>,
    pub tracy_profiler: bool,
    pub shader_log_direction: LogDirection,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shader_log_folder: Option<PathBuf>,
    pub printf_direction: LogDirection,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub printf_output_file: Option<PathBuf>,
    pub sync_raw_image_buffers: bool,
    /// 0 = off.
    pub flush_draws: u32,
}

/// A per-game override table: any subset of `[global]` keys.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GameOverrides(pub toml::Table);

impl Default for LauncherSettings {
    fn default() -> Self {
        LauncherSettings {
            game_folders: Vec::new(),
            check_updates_on_startup: false,
            close_log_on_exit: true,
            library_view: "shelf".to_owned(),
            wrapper: None,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            user_name: "Kyty".to_owned(),
            user_id: 1000,
            // `kyty_emulator --help`: "Console language. Default: 1 (English US)."
            console_language: 1,

            screen_width: 2560,
            screen_height: 1440,
            present_mode: PresentMode::Fifo,
            vblank_frequency: 60,
            gpu: None,
            readback_linear_images: true,
            readback_tiled_images: true,
            readback_storage_images: true,
            tessellation: false,
            occlusion_queries: false,
            hdr: false,
            shader_cache: true,
            relaxed_shader_float: false,
            native_rt: true,

            pro_mode: true,
            pssr_upscaler: PssrUpscaler::Linear,
            dlss_folder: None,
            fsr_folder: None,
            fullscreen: false,
            hide_cursor: false,
            stretch: false,
            perf_overlay: true,
            skip_notice_screen: true,

            mic: None,
            audio_output: AudioOutput::Tv,
            audio_3d: false,

            controller_color: None,
            controller_vibration: 100,
            controller_volume: 50,
            // `--help`: "Keyboard player; 0 shares player 1 with the gamepad."
            keyboard_player: 0,
            keymap: BTreeMap::new(),

            amd_cpu: false,
            guest_tsc: true,

            trophy_notifications: true,
            trophy_duration: 6,

            network_connected: false,
            emulate_psn: false,

            vulkan_validation: false,
            shader_validation: false,
            renderdoc: false,
            command_buffer_dump: false,
            command_buffer_dump_folder: None,
            tracy_profiler: false,
            shader_log_direction: LogDirection::Silent,
            shader_log_folder: None,
            printf_direction: LogDirection::Silent,
            printf_output_file: None,
            sync_raw_image_buffers: false,
            flush_draws: 0,
        }
    }
}

impl GameOverrides {
    /// `base` with these overrides applied.
    ///
    /// Every key must be a `Settings` field and every value must have the right
    /// type, otherwise this is [`ConfigError::Override`] (with `title_id` empty;
    /// [`Config::effective`] fills it in when logging).
    pub fn apply(&self, base: &Settings) -> Result<Settings, ConfigError> {
        self.apply_for("", base)
    }

    fn apply_for(&self, title_id: &str, base: &Settings) -> Result<Settings, ConfigError> {
        let err = |message: String| ConfigError::Override {
            title_id: title_id.to_owned(),
            message,
        };
        if self.0.is_empty() {
            return Ok(base.clone());
        }
        let known = settings_fields();
        let mut unknown: Vec<&str> = self
            .0
            .keys()
            .map(String::as_str)
            .filter(|k| !known.contains(k))
            .collect();
        if !unknown.is_empty() {
            unknown.sort_unstable();
            return Err(err(format!("unknown setting(s): {}", unknown.join(", "))));
        }
        let mut table = toml::Table::try_from(base).map_err(|e| err(e.to_string()))?;
        for (key, value) in &self.0 {
            table.insert(key.clone(), value.clone());
        }
        toml::Value::Table(table)
            .try_into::<Settings>()
            .map_err(|e| err(e.to_string()))
    }

    /// The overrides that turn `base` into `settings`: every key whose value differs.
    ///
    /// A field that is set in `base` but `None` in `settings` can't be expressed
    /// in TOML and is left out (the game then inherits the global value).
    pub fn diff(base: &Settings, settings: &Settings) -> Result<GameOverrides, ConfigError> {
        let base = toml::Table::try_from(base)?;
        let new = toml::Table::try_from(settings)?;
        let table = new
            .into_iter()
            .filter(|(k, v)| base.get(k) != Some(v))
            .collect();
        Ok(GameOverrides(table))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Config {
    /// Effective settings for one game: `[global]` plus its `[game.<titleId>]` overrides.
    /// Falls back to `[global]` (and logs) if the override table is invalid.
    pub fn effective(&self, title_id: &str) -> Settings {
        match self.game.get(title_id) {
            None => self.global.clone(),
            Some(overrides) => match overrides.apply_for(title_id, &self.global) {
                Ok(settings) => settings,
                Err(e) => {
                    tracing::warn!("{e}; using the global settings");
                    self.global.clone()
                }
            },
        }
    }

    /// Validate every `[game.*]` table; returns the errors (empty when all are fine).
    pub fn override_errors(&self) -> Vec<ConfigError> {
        self.game
            .iter()
            .filter_map(|(id, o)| o.apply_for(id, &self.global).err())
            .collect()
    }
}

/// The serde field names of `Settings` (the keys allowed in `[global]` and `[game.*]`).
pub fn settings_fields() -> &'static [&'static str] {
    use serde::de::{self, Deserializer, Visitor};

    /// A deserializer that only records the field list serde passes to `deserialize_struct`.
    struct FieldNames<'a>(&'a mut &'static [&'static str]);

    impl<'de> Deserializer<'de> for FieldNames<'_> {
        type Error = de::value::Error;

        fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Self::Error> {
            Err(de::Error::custom("field introspection only"))
        }

        fn deserialize_struct<V: Visitor<'de>>(
            self,
            _name: &'static str,
            fields: &'static [&'static str],
            _visitor: V,
        ) -> Result<V::Value, Self::Error> {
            *self.0 = fields;
            Err(de::Error::custom("field introspection only"))
        }

        serde::forward_to_deserialize_any! {
            bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
            bytes byte_buf option unit unit_struct newtype_struct seq tuple
            tuple_struct map enum identifier ignored_any
        }
    }

    let mut fields: &'static [&'static str] = &[];
    // Always "fails"; we only want the side effect.
    let _ = Settings::deserialize(FieldNames(&mut fields));
    fields
}

/// `<config_dir>/config.toml`.
pub fn default_path() -> Result<PathBuf, ConfigError> {
    crate::paths::config_dir()
        .map(|d| d.join("config.toml"))
        .ok_or(ConfigError::NoConfigDir)
}

/// Load from `path`. A missing file gives `Config::default()`.
pub fn load(path: &Path) -> Result<Config, ConfigError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(source) => {
            return Err(ConfigError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let config: Config = toml::from_str(&text).map_err(|source| ConfigError::Parse {
        path: path.to_path_buf(),
        source,
    })?;
    for e in config.override_errors() {
        tracing::warn!("{}: {e}", path.display());
    }
    Ok(config)
}

/// Save to `path` atomically (write a temp file, then rename), creating the directory.
pub fn save(config: &Config, path: &Path) -> Result<(), ConfigError> {
    use std::io::Write;

    let text = toml::to_string_pretty(config)?;
    let io_err = |p: &Path| {
        let p = p.to_path_buf();
        move |source| ConfigError::Io { path: p, source }
    };
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(io_err(dir))?;
    }
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    let write = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()
    };
    if let Err(e) = write() {
        let _ = std::fs::remove_file(&tmp);
        return Err(io_err(&tmp)(e));
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io_err(path)(e)
    })
}
