use std::path::PathBuf;

use breach_core::config::{
    self, AudioOutput, Config, ConfigError, GameOverrides, LogDirection, PresentMode, PssrUpscaler,
    Settings,
};

fn sample_config() -> Config {
    let mut config = Config::default();
    config.launcher.game_folders = vec![PathBuf::from("/games/ps5"), PathBuf::from("/mnt/more")];
    config.launcher.library_view = "list".into();
    config.global.gpu = Some(1);
    config.global.mic = Some("USB Mic".into());
    config.global.controller_color = Some("#5CE1E6".into());
    config.global.pssr_upscaler = PssrUpscaler::Dlss;
    config.global.dlss_folder = Some(PathBuf::from("/opt/dlss"));
    config.global.audio_output = AudioOutput::AvReceiver;
    config.global.shader_log_direction = LogDirection::File;
    config.global.shader_log_folder = Some(PathBuf::from("/tmp/shaders"));
    config.global.keymap.insert("Cross".into(), "Space".into());
    config.global.keymap.insert("L2".into(), "Q".into());
    let overrides: toml::Table = toml::from_str("fullscreen = true\nscreen_width = 1920").unwrap();
    config
        .game
        .insert("PPSA01341".into(), GameOverrides(overrides));
    config
}

#[test]
fn defaults_match_design() {
    let s = Settings::default();
    assert_eq!(s.user_name, "Kyty");
    assert_eq!(s.user_id, 1000);
    assert_eq!(s.console_language, 1);
    assert_eq!((s.screen_width, s.screen_height), (2560, 1440));
    assert_eq!(s.present_mode, PresentMode::Fifo);
    assert_eq!(s.gpu, None);
    assert!(s.pro_mode && s.native_rt && s.shader_cache && s.perf_overlay);
    assert!(s.readback_linear_images && s.readback_tiled_images && s.readback_storage_images);
    assert!(!s.tessellation && !s.occlusion_queries && !s.hdr && !s.relaxed_shader_float);
    assert_eq!(s.keyboard_player, 0);
    assert_eq!((s.controller_vibration, s.controller_volume), (100, 50));
    assert!(s.guest_tsc && !s.amd_cpu);
    assert!(s.trophy_notifications);
    assert_eq!(s.trophy_duration, 6);
    assert_eq!(s.flush_draws, 0);

    let l = Config::default().launcher;
    assert!(l.game_folders.is_empty());
    assert!(!l.check_updates_on_startup);
    assert!(l.close_log_on_exit);
    assert_eq!(l.library_view, "shelf");
}

#[test]
fn default_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested/dir/config.toml");
    config::save(&Config::default(), &path).unwrap();
    assert_eq!(config::load(&path).unwrap(), Config::default());
    // None options are omitted, not written.
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("gpu"), "{text}");
    assert!(!text.contains("mic"), "{text}");
}

#[test]
fn full_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let config = sample_config();
    config::save(&config, &path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    // Enums use the emulator's spelling.
    assert!(text.contains("pssr_upscaler = \"DLSS\""), "{text}");
    assert!(text.contains("audio_output = \"AVReceiver\""), "{text}");
    assert!(text.contains("[game.PPSA01341]"), "{text}");
    assert_eq!(config::load(&path).unwrap(), config);
    // No temp file left behind.
    let names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, vec![std::ffi::OsString::from("config.toml")]);
}

#[test]
fn missing_file_gives_default() {
    let dir = tempfile::tempdir().unwrap();
    let config = config::load(&dir.path().join("nope.toml")).unwrap();
    assert_eq!(config, Config::default());
}

#[test]
fn unknown_and_missing_keys_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    std::fs::write(
        &path,
        r#"
future_top_level = 1

[launcher]
game_folders = ["/games"]
some_new_launcher_key = "x"

[global]
user_name = "Tester"
present_mode = "Mailbox"
audio_output = "Tv"          # the Rust spelling is accepted too
brand_new_flag = true

[global.nested_future_table]
a = 1

[game.PPSA00001]
fullscreen = true
"#,
    )
    .unwrap();
    let config = config::load(&path).unwrap();
    assert_eq!(config.launcher.game_folders, vec![PathBuf::from("/games")]);
    assert!(
        config.launcher.close_log_on_exit,
        "missing key takes default"
    );
    assert_eq!(config.global.user_name, "Tester");
    assert_eq!(config.global.present_mode, PresentMode::Mailbox);
    assert_eq!(config.global.audio_output, AudioOutput::Tv);
    assert_eq!(config.global.screen_width, 2560);
    assert!(config.effective("PPSA00001").fullscreen);
}

#[test]
fn bad_toml_is_parse_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    std::fs::write(&path, "[global\nuser_name = ").unwrap();
    assert!(matches!(
        config::load(&path),
        Err(ConfigError::Parse { .. })
    ));
}

#[test]
fn overrides_apply() {
    let base = Settings::default();
    let o = GameOverrides(
        toml::from_str(
            "fullscreen = true\nscreen_width = 1920\npssr_upscaler = \"FSR\"\ngpu = 2\nmic = \"Headset\"",
        )
        .unwrap(),
    );
    let s = o.apply(&base).unwrap();
    assert!(s.fullscreen);
    assert_eq!(s.screen_width, 1920);
    assert_eq!(s.screen_height, 1440);
    assert_eq!(s.pssr_upscaler, PssrUpscaler::Fsr);
    assert_eq!(s.gpu, Some(2));
    assert_eq!(s.mic.as_deref(), Some("Headset"));
    assert_eq!(GameOverrides::default().apply(&base).unwrap(), base);
}

#[test]
fn bad_overrides_are_errors_and_effective_falls_back() {
    let base = Settings::default();
    let unknown = GameOverrides(toml::from_str("no_such_setting = 1").unwrap());
    assert!(matches!(
        unknown.apply(&base),
        Err(ConfigError::Override { .. })
    ));
    let wrong_type = GameOverrides(toml::from_str("screen_width = \"wide\"").unwrap());
    assert!(matches!(
        wrong_type.apply(&base),
        Err(ConfigError::Override { .. })
    ));
    let bad_enum = GameOverrides(toml::from_str("present_mode = \"Vsync\"").unwrap());
    assert!(matches!(
        bad_enum.apply(&base),
        Err(ConfigError::Override { .. })
    ));

    let mut config = Config::default();
    config.global.user_name = "Global".into();
    config.game.insert("PPSA00002".into(), wrong_type);
    assert_eq!(config.effective("PPSA00002"), config.global);
    assert_eq!(config.override_errors().len(), 1);
    assert_eq!(config.effective("PPSA99999"), config.global);
}

#[test]
fn diff_round_trips_through_apply() {
    let base = Settings::default();
    let mut changed = base.clone();
    changed.hdr = true;
    changed.gpu = Some(0);
    changed.keymap.insert("Cross".into(), "K".into());
    let diff = GameOverrides::diff(&base, &changed).unwrap();
    let mut keys: Vec<_> = diff.0.keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["gpu", "hdr", "keymap"]);
    assert_eq!(diff.apply(&base).unwrap(), changed);
    assert!(GameOverrides::diff(&base, &base).unwrap().is_empty());
}

#[test]
fn settings_fields_lists_every_key() {
    let fields = config::settings_fields();
    assert!(fields.contains(&"user_name"));
    assert!(fields.contains(&"gpu"));
    assert!(fields.contains(&"flush_draws"));
    // Every serialized key of a fully-populated Settings is a known field.
    let table = toml::Table::try_from(sample_config().global).unwrap();
    for key in table.keys() {
        assert!(fields.contains(&key.as_str()), "{key}");
    }
}
