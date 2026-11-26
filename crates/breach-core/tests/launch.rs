use std::collections::BTreeSet;
use std::path::PathBuf;

use breach_core::config::{Config, PssrUpscaler, Settings};
use breach_core::launch::{self, FLAGS, LogLine};
use breach_core::library::Game;

const HELP: &str = include_str!("fixtures/runtime/kyty_emulator_help.txt");

fn game() -> Game {
    Game {
        title: "Demo".into(),
        title_id: "PPSA01341".into(),
        version: "01.000.000".into(),
        firmware: "12.02".into(),
        size_bytes: 0,
        path: PathBuf::from("/games/PPSA01341"),
        is_archive: false,
        icon_png: None,
        backdrop_png: None,
    }
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn default_settings_golden() {
    let args = launch::build_args(&Settings::default(), &game());
    let expected = strings(&[
        "--game",
        "/games/PPSA01341",
        "--screen-width",
        "2560",
        "--screen-height",
        "1440",
        "--user-name",
        "Kyty",
        "--user-id",
        "1000",
        "--console-language",
        "1",
        "--audio-output",
        "TV",
        "--controller-vibration",
        "100",
        "--controller-volume",
        "50",
        "--keyboard-player",
        "0",
        "--present-mode",
        "Fifo",
        "--vblank-frequency",
        "60",
        "--readback-linear-images",
        "--readback-tiled-images",
        "--readback-storage-images",
        "--native-rt",
        "--shader-cache",
        "--trinity",
        "--pssr-upscaler",
        "Linear",
        "--guest-tsc",
        "--trophy-duration",
        "6",
        "--perf-overlay",
        "--skip-notice-screen",
        "--shader-log-direction",
        "Silent",
        "--printf-direction",
        "Silent",
    ]);
    assert_eq!(args, expected);
}

#[test]
fn pro_mode_dlss_golden() {
    let mut s = Settings {
        pssr_upscaler: PssrUpscaler::Dlss,
        dlss_folder: Some(PathBuf::from("/opt/dlss")),
        // Not selected, so not passed.
        fsr_folder: Some(PathBuf::from("/opt/fsr")),
        gpu: Some(1),
        mic: Some("USB Mic".into()),
        controller_color: Some("#5CE1E6".into()),
        trophy_notifications: false,
        flush_draws: 200,
        ..Settings::default()
    };
    s.keymap.insert("Cross".into(), "Space".into());
    s.keymap.insert("Circle".into(), "Escape".into());
    let args = launch::build_args(&s, &game());
    let expected = strings(&[
        "--game",
        "/games/PPSA01341",
        "--screen-width",
        "2560",
        "--screen-height",
        "1440",
        "--user-name",
        "Kyty",
        "--user-id",
        "1000",
        "--console-language",
        "1",
        "--mic",
        "USB Mic",
        "--audio-output",
        "TV",
        "--controller-color",
        "#5CE1E6",
        "--controller-vibration",
        "100",
        "--controller-volume",
        "50",
        "--keyboard-player",
        "0",
        "--keymap",
        "Circle=Escape",
        "--keymap",
        "Cross=Space",
        "--present-mode",
        "Fifo",
        "--gpu",
        "1",
        "--vblank-frequency",
        "60",
        "--readback-linear-images",
        "--readback-tiled-images",
        "--readback-storage-images",
        "--native-rt",
        "--shader-cache",
        "--trinity",
        "--pssr-upscaler",
        "DLSS",
        "--dlss-folder",
        "/opt/dlss",
        "--guest-tsc",
        "--no-trophy-notifications",
        "--trophy-duration",
        "6",
        "--perf-overlay",
        "--skip-notice-screen",
        "--shader-log-direction",
        "Silent",
        "--printf-direction",
        "Silent",
        "--flush-draws",
        "200",
    ]);
    assert_eq!(args, expected);
}

#[test]
fn pro_mode_off_drops_pssr_flags() {
    let s = Settings {
        pro_mode: false,
        pssr_upscaler: PssrUpscaler::Dlss,
        dlss_folder: Some(PathBuf::from("/opt/dlss")),
        ..Settings::default()
    };
    let args = launch::build_args(&s, &game());
    for flag in ["--trinity", "--pssr-upscaler", "--dlss-folder"] {
        assert!(!args.iter().any(|a| a == flag), "{flag} in {args:?}");
    }
}

#[test]
fn per_game_override_golden() {
    let config: Config = toml::from_str(
        r#"
[global]
user_name = "Player"

[game.PPSA01341]
screen_width = 1920
screen_height = 1080
present_mode = "Mailbox"
pro_mode = false
fullscreen = true
shader_log_direction = "File"
shader_log_folder = "/tmp/shaderlogs"
debug_dump = true   # not a Settings key
"#,
    )
    .unwrap();
    // An unknown key makes the override invalid, so effective() falls back to global.
    assert_eq!(config.effective("PPSA01341"), config.global);

    let config: Config = toml::from_str(
        r#"
[global]
user_name = "Player"

[game.PPSA01341]
screen_width = 1920
screen_height = 1080
present_mode = "Mailbox"
pro_mode = false
fullscreen = true
shader_log_direction = "File"
shader_log_folder = "/tmp/shaderlogs"
"#,
    )
    .unwrap();
    let args = launch::build_args(&config.effective("PPSA01341"), &game());
    let expected = strings(&[
        "--game",
        "/games/PPSA01341",
        "--screen-width",
        "1920",
        "--screen-height",
        "1080",
        "--user-name",
        "Player",
        "--user-id",
        "1000",
        "--console-language",
        "1",
        "--audio-output",
        "TV",
        "--controller-vibration",
        "100",
        "--controller-volume",
        "50",
        "--keyboard-player",
        "0",
        "--present-mode",
        "Mailbox",
        "--vblank-frequency",
        "60",
        "--fullscreen",
        "--readback-linear-images",
        "--readback-tiled-images",
        "--readback-storage-images",
        "--native-rt",
        "--shader-cache",
        "--guest-tsc",
        "--trophy-duration",
        "6",
        "--perf-overlay",
        "--skip-notice-screen",
        "--shader-log-direction",
        "File",
        "--shader-log-folder",
        "/tmp/shaderlogs",
        "--printf-direction",
        "Silent",
    ]);
    assert_eq!(args, expected);
    // Other games get the global settings.
    let other = launch::build_args(&config.effective("PPSA99999"), &game());
    assert!(other.contains(&"--trinity".to_owned()));
}

#[test]
fn folder_flags_need_their_toggle() {
    let mut s = Settings {
        command_buffer_dump_folder: Some(PathBuf::from("/tmp/cb")),
        printf_output_file: Some(PathBuf::from("/tmp/printf.txt")),
        ..Settings::default()
    };
    let args = launch::build_args(&s, &game());
    assert!(!args.iter().any(|a| a == "--command-buffer-dump-folder"));
    assert!(!args.iter().any(|a| a == "--printf-output-file"));

    s.command_buffer_dump = true;
    s.printf_direction = breach_core::config::LogDirection::File;
    let args = launch::build_args(&s, &game());
    let tail: Vec<&str> = args.iter().map(String::as_str).collect();
    assert!(
        tail.windows(2)
            .any(|w| w == ["--command-buffer-dump-folder", "/tmp/cb"])
    );
    assert!(
        tail.windows(2)
            .any(|w| w == ["--printf-output-file", "/tmp/printf.txt"])
    );
}

#[test]
fn known_flags_are_unique_and_start_with_game() {
    let flags = launch::known_flags();
    assert_eq!(flags[0], "--game");
    assert_eq!(flags.len(), FLAGS.len() + 1);
    let unique: BTreeSet<_> = flags.iter().collect();
    assert_eq!(unique.len(), flags.len());
}

#[test]
fn parse_help_fixture() {
    let flags = launch::parse_help_flags(HELP);
    assert_eq!(flags.len(), 65, "{flags:?}");
    for f in [
        "--game",
        "--keymap",
        "--rd",
        "--no-splash",
        "--addcont",
        "--addcont-dir",
    ] {
        assert!(flags.contains(f), "{f}");
    }
    // Descriptions mention flags ("With --trinity"), but only line starts count;
    // the usage line ("kyty_emulator --game …") doesn't start with --.
    assert!(!flags.iter().any(|f| f.contains('<')));
}

/// Every flag Breach passes is listed by KytyPS5-2026-11-25-3057d08's `--help`.
#[test]
fn every_table_flag_is_in_real_help() {
    let listed = launch::parse_help_flags(HELP);
    assert_eq!(launch::missing_flags(&listed), Vec::<String>::new());
}

#[test]
fn missing_flags_reports_unlisted() {
    let listed: BTreeSet<String> = ["--game", "--screen-width"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let missing = launch::missing_flags(&listed);
    assert!(missing.contains(&"--rd".to_owned()));
    assert!(!missing.contains(&"--game".to_owned()));
}

#[cfg(unix)]
#[test]
fn spawn_captures_output_and_exit() {
    let sh = PathBuf::from("/bin/sh");
    let args = strings(&["-c", "echo hi; echo err >&2; exit 3"]);
    let mut game = launch::spawn(&sh, &args, "PPSA01341").unwrap();
    assert_eq!(game.title_id, "PPSA01341");
    let mut lines = Vec::new();
    while let Ok(line) = game.output.recv_timeout(std::time::Duration::from_secs(10)) {
        let last = matches!(line, LogLine::Exited(_));
        lines.push(line);
        if last {
            break;
        }
    }
    assert!(lines.contains(&LogLine::Stdout("hi".into())), "{lines:?}");
    assert!(lines.contains(&LogLine::Stderr("err".into())), "{lines:?}");
    assert_eq!(lines.last(), Some(&LogLine::Exited(Some(3))));
    assert_eq!(game.try_wait().unwrap(), Some(Some(3)));
    // Killing an exited process is fine.
    game.kill().unwrap();
}

#[cfg(unix)]
#[test]
fn kill_stops_a_running_process() {
    let sh = PathBuf::from("/bin/sh");
    let args = strings(&["-c", "echo started; exec sleep 30"]);
    let mut game = launch::spawn(&sh, &args, "X").unwrap();
    assert_eq!(
        game.output
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap(),
        LogLine::Stdout("started".into())
    );
    assert_eq!(game.try_wait().unwrap(), None);
    game.kill().unwrap();
    let last = loop {
        match game.output.recv_timeout(std::time::Duration::from_secs(10)) {
            Ok(LogLine::Exited(code)) => break code,
            Ok(_) => continue,
            Err(e) => panic!("no exit notice: {e}"),
        }
    };
    assert_eq!(last, None, "killed by a signal");
}

#[cfg(unix)]
#[test]
fn unsupported_flags_runs_help() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("fake_emulator");
    std::fs::write(
        &exe,
        "#!/bin/sh\necho 'Options:'\necho '  --game <dir>   Game.'\necho '  --rd           RenderDoc.'\n",
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let missing = launch::unsupported_flags(&exe).unwrap();
    assert!(!missing.contains(&"--rd".to_owned()));
    assert!(!missing.contains(&"--game".to_owned()));
    assert!(missing.contains(&"--trinity".to_owned()));
}

#[test]
fn explicit_wrapper_setting_wins() {
    use breach_core::launch::resolve_wrapper;
    let steam = vec!["steam-run".to_owned()];
    assert_eq!(resolve_wrapper(Some(&steam)), steam);
    // An explicit empty list (or blank entries) means "run directly", even on NixOS.
    assert!(resolve_wrapper(Some(&[])).is_empty());
    assert!(resolve_wrapper(Some(&["  ".to_owned()])).is_empty());
}

#[cfg(unix)]
#[test]
fn spawn_in_uses_the_given_working_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let work = tmp.path().join("emulator");
    let sh = PathBuf::from("/bin/sh");
    let args = strings(&["-c", "pwd"]);
    let game = launch::spawn_in(&sh, Some(&work), &args, "X").unwrap();
    let line = game
        .output
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
    let want = work.canonicalize().unwrap();
    assert_eq!(line, LogLine::Stdout(want.display().to_string()));
}

/// Needs a Vulkan driver: `cargo test -- --ignored real_gpu_list`.
#[test]
#[ignore]
fn real_gpu_list() {
    let gpus = breach_core::gpu::list().unwrap();
    assert!(!gpus.is_empty());
    for (i, g) in gpus.iter().enumerate() {
        assert_eq!(g.index as usize, i);
        assert!(!g.name.is_empty());
        println!("{} {} ({})", g.index, g.name, g.kind.label());
    }
}
