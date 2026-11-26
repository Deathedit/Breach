//! Settings → `kyty_emulator` CLI flags, spawn, capture output. Owner: sub-agent A.
//!
//! The whole settings → flag mapping is the [`FLAGS`] table below: adding or
//! renaming a flag is a one-line change there.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender};

use crate::config::{LogDirection, PssrUpscaler, Settings};
use crate::library::Game;

#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error("starting {path}: {source}")]
    Spawn {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("waiting for or killing the emulator: {0}")]
    Process(#[source] std::io::Error),
}

/// One line of emulator output, or the exit notice (always the last message).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogLine {
    Stdout(String),
    Stderr(String),
    /// Exit code, `None` if killed by a signal.
    Exited(Option<i32>),
}

/// How long `--help` / version probes may run before they are killed.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// How a flag gets its value from [`Settings`].
#[derive(Clone, Copy)]
pub enum FlagKind {
    /// `--flag` when the setting is true.
    Bool(fn(&Settings) -> bool),
    /// `--flag` when the setting is false (e.g. `--no-trophy-notifications`).
    InvertedBool(fn(&Settings) -> bool),
    /// `--flag <value>`, always passed.
    Value(fn(&Settings) -> String),
    /// `--flag <value>` when `Some`.
    OptValue(fn(&Settings) -> Option<String>),
    /// `--flag <value>` once per item.
    Repeated(fn(&Settings) -> Vec<String>),
}

/// One row of the flag table.
#[derive(Clone, Copy)]
pub struct FlagSpec {
    pub flag: &'static str,
    pub kind: FlagKind,
}

const fn spec(flag: &'static str, kind: FlagKind) -> FlagSpec {
    FlagSpec { flag, kind }
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn non_empty(s: &Option<String>) -> Option<String> {
    s.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn pssr_folder(s: &Settings, upscaler: PssrUpscaler, folder: &Option<PathBuf>) -> Option<String> {
    (s.pro_mode && s.pssr_upscaler == upscaler)
        .then_some(folder.as_deref())
        .flatten()
        .filter(|p| !p.as_os_str().is_empty())
        .map(path_str)
}

fn log_target(direction: LogDirection, target: &Option<PathBuf>) -> Option<String> {
    (direction == LogDirection::File)
        .then_some(target.as_deref())
        .flatten()
        .filter(|p| !p.as_os_str().is_empty())
        .map(path_str)
}

use FlagKind::{Bool, InvertedBool, OptValue, Repeated, Value};

/// Settings → CLI flag map (STACK.md "Settings → CLI flag map"), in output order.
/// `--game` is added by [`build_args`] itself; DLC and patch flags come later.
pub static FLAGS: &[FlagSpec] = &[
    spec("--screen-width", Value(|s| s.screen_width.to_string())),
    spec("--screen-height", Value(|s| s.screen_height.to_string())),
    spec("--user-name", Value(|s| s.user_name.clone())),
    spec("--user-id", Value(|s| s.user_id.to_string())),
    spec(
        "--console-language",
        Value(|s| s.console_language.to_string()),
    ),
    spec("--mic", OptValue(|s| non_empty(&s.mic))),
    spec(
        "--audio-output",
        Value(|s| s.audio_output.as_flag().to_owned()),
    ),
    spec("--audio-3d", Bool(|s| s.audio_3d)),
    spec(
        "--controller-color",
        OptValue(|s| non_empty(&s.controller_color)),
    ),
    spec(
        "--controller-vibration",
        Value(|s| s.controller_vibration.to_string()),
    ),
    spec(
        "--controller-volume",
        Value(|s| s.controller_volume.to_string()),
    ),
    spec(
        "--keyboard-player",
        Value(|s| s.keyboard_player.to_string()),
    ),
    spec(
        "--keymap",
        Repeated(|s| s.keymap.iter().map(|(c, i)| format!("{c}={i}")).collect()),
    ),
    // The emulator defaults to Mailbox, so this is always passed.
    spec(
        "--present-mode",
        Value(|s| s.present_mode.as_flag().to_owned()),
    ),
    spec("--gpu", OptValue(|s| s.gpu.map(|g| g.to_string()))),
    spec(
        "--vblank-frequency",
        Value(|s| s.vblank_frequency.to_string()),
    ),
    spec("--fullscreen", Bool(|s| s.fullscreen)),
    spec("--hdr", Bool(|s| s.hdr)),
    spec("--hide-cursor", Bool(|s| s.hide_cursor)),
    spec("--stretch", Bool(|s| s.stretch)),
    spec(
        "--readback-linear-images",
        Bool(|s| s.readback_linear_images),
    ),
    spec("--readback-tiled-images", Bool(|s| s.readback_tiled_images)),
    spec(
        "--readback-storage-images",
        Bool(|s| s.readback_storage_images),
    ),
    spec(
        "--sync-raw-image-buffers",
        Bool(|s| s.sync_raw_image_buffers),
    ),
    spec("--tessellation", Bool(|s| s.tessellation)),
    spec("--occlusion-queries", Bool(|s| s.occlusion_queries)),
    spec("--relaxed-shader-float", Bool(|s| s.relaxed_shader_float)),
    spec("--native-rt", Bool(|s| s.native_rt)),
    spec("--shader-cache", Bool(|s| s.shader_cache)),
    spec("--trinity", Bool(|s| s.pro_mode)),
    // `--help`: "With --trinity, upscale PSSR with …", so only with Pro mode.
    spec(
        "--pssr-upscaler",
        OptValue(|s| s.pro_mode.then(|| s.pssr_upscaler.as_flag().to_owned())),
    ),
    spec(
        "--dlss-folder",
        OptValue(|s| pssr_folder(s, PssrUpscaler::Dlss, &s.dlss_folder)),
    ),
    spec(
        "--fsr-folder",
        OptValue(|s| pssr_folder(s, PssrUpscaler::Fsr, &s.fsr_folder)),
    ),
    spec("--amd-cpu", Bool(|s| s.amd_cpu)),
    spec("--guest-tsc", Bool(|s| s.guest_tsc)),
    spec(
        "--no-trophy-notifications",
        InvertedBool(|s| s.trophy_notifications),
    ),
    spec(
        "--trophy-duration",
        Value(|s| s.trophy_duration.to_string()),
    ),
    spec("--perf-overlay", Bool(|s| s.perf_overlay)),
    spec("--skip-notice-screen", Bool(|s| s.skip_notice_screen)),
    spec("--network-connected", Bool(|s| s.network_connected)),
    spec("--emulate-psn", Bool(|s| s.emulate_psn)),
    spec("--vulkan-validation", Bool(|s| s.vulkan_validation)),
    spec("--shader-validation", Bool(|s| s.shader_validation)),
    spec(
        "--shader-log-direction",
        Value(|s| s.shader_log_direction.as_flag().to_owned()),
    ),
    spec(
        "--shader-log-folder",
        OptValue(|s| log_target(s.shader_log_direction, &s.shader_log_folder)),
    ),
    spec(
        "--printf-direction",
        Value(|s| s.printf_direction.as_flag().to_owned()),
    ),
    spec(
        "--printf-output-file",
        OptValue(|s| log_target(s.printf_direction, &s.printf_output_file)),
    ),
    spec("--command-buffer-dump", Bool(|s| s.command_buffer_dump)),
    spec(
        "--command-buffer-dump-folder",
        OptValue(|s| {
            s.command_buffer_dump
                .then_some(s.command_buffer_dump_folder.as_deref())
                .flatten()
                .filter(|p| !p.as_os_str().is_empty())
                .map(path_str)
        }),
    ),
    spec("--profile", Bool(|s| s.tracy_profiler)),
    spec("--rd", Bool(|s| s.renderdoc)),
    spec(
        "--flush-draws",
        OptValue(|s| (s.flush_draws > 0).then(|| s.flush_draws.to_string())),
    ),
];

/// A running emulator process.
pub struct RunningGame {
    pub title_id: String,
    pub output: Receiver<LogLine>,
    child: Arc<Mutex<Child>>,
}

impl std::fmt::Debug for RunningGame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunningGame")
            .field("title_id", &self.title_id)
            .finish_non_exhaustive()
    }
}

fn lock(child: &Mutex<Child>) -> MutexGuard<'_, Child> {
    // A panic while holding the lock can't leave `Child` inconsistent.
    child
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl RunningGame {
    /// Kill the emulator. Not an error if it already exited. The waiter thread
    /// still reaps it and sends [`LogLine::Exited`].
    pub fn kill(&mut self) -> Result<(), LaunchError> {
        let mut child = lock(&self.child);
        if child.try_wait().map_err(LaunchError::Process)?.is_some() {
            return Ok(());
        }
        match child.kill() {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::InvalidInput => Ok(()),
            Err(e) => Err(LaunchError::Process(e)),
        }
    }

    /// `Some(code)` once the process has exited.
    pub fn try_wait(&mut self) -> Result<Option<Option<i32>>, LaunchError> {
        let status = lock(&self.child).try_wait().map_err(LaunchError::Process)?;
        Ok(status.map(|s| s.code()))
    }

    /// OS process id.
    pub fn id(&self) -> u32 {
        lock(&self.child).id()
    }
}

/// Every flag Breach can pass, from the flag table (plus `--game`).
pub fn known_flags() -> Vec<&'static str> {
    std::iter::once("--game")
        .chain(FLAGS.iter().map(|f| f.flag))
        .collect()
}

/// Full argument list (without the program name) for `settings` (already
/// merged with per-game overrides) and `game`.
pub fn build_args(settings: &Settings, game: &Game) -> Vec<String> {
    let mut args = vec!["--game".to_owned(), path_str(&game.path)];
    for FlagSpec { flag, kind } in FLAGS {
        let flag = (*flag).to_owned();
        match kind {
            Bool(get) => {
                if get(settings) {
                    args.push(flag);
                }
            }
            InvertedBool(get) => {
                if !get(settings) {
                    args.push(flag);
                }
            }
            Value(get) => args.extend([flag, get(settings)]),
            OptValue(get) => {
                if let Some(v) = get(settings) {
                    args.extend([flag, v]);
                }
            }
            Repeated(get) => {
                for v in get(settings) {
                    args.extend([flag.clone(), v]);
                }
            }
        }
    }
    args
}

static WRAPPER: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// Set the command every emulator run goes through, e.g. `["steam-run"]` on
/// NixOS, where the stock dynamically linked binary can't start on its own.
/// An empty list runs `kyty_emulator` directly.
pub fn set_wrapper(wrapper: Vec<String>) {
    let mut w = WRAPPER.write().unwrap_or_else(|p| p.into_inner());
    *w = wrapper;
}

/// The wrapper set with [`set_wrapper`].
pub fn wrapper() -> Vec<String> {
    WRAPPER.read().unwrap_or_else(|p| p.into_inner()).clone()
}

/// Resolve the `launcher.wrapper` setting: `Some(cmd)` is used as-is (empty =
/// none); `None` means auto, which picks `steam-run` on NixOS when it is on
/// `PATH`, and nothing elsewhere.
pub fn resolve_wrapper(setting: Option<&[String]>) -> Vec<String> {
    if let Some(cmd) = setting {
        return cmd
            .iter()
            .filter(|s| !s.trim().is_empty())
            .cloned()
            .collect();
    }
    if cfg!(target_os = "linux") && Path::new("/etc/NIXOS").exists() && on_path("steam-run") {
        return vec!["steam-run".to_owned()];
    }
    Vec::new()
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|d| d.join(program).is_file()))
}

/// A `Command` for `emulator`: working directory = the emulator's directory and,
/// on Linux, that directory (and its `lib/`) prepended to `LD_LIBRARY_PATH`.
pub fn emulator_command(emulator: &Path) -> Command {
    let wrapper = wrapper();
    let mut cmd = match wrapper.split_first() {
        Some((program, rest)) => {
            let mut c = Command::new(program);
            c.args(rest).arg(emulator);
            c
        }
        None => Command::new(emulator),
    };
    if let Some(dir) = emulator.parent().filter(|d| !d.as_os_str().is_empty()) {
        cmd.current_dir(dir);
        if cfg!(target_os = "linux") {
            let mut paths = vec![dir.to_path_buf()];
            let lib = dir.join("lib");
            if lib.is_dir() {
                paths.push(lib);
            }
            if let Some(old) = std::env::var_os("LD_LIBRARY_PATH") {
                paths.extend(std::env::split_paths(&old));
            }
            if let Ok(joined) = std::env::join_paths(paths) {
                cmd.env("LD_LIBRARY_PATH", joined);
            }
        }
    }
    cmd
}

fn spawn_err(cmd: &Command) -> impl FnOnce(std::io::Error) -> LaunchError + '_ {
    move |source| LaunchError::Spawn {
        path: PathBuf::from(cmd.get_program()),
        source,
    }
}

/// Send each line of `pipe` on `tx`, lossily decoded, without the line ending.
fn pump(pipe: impl Read, tx: &Sender<LogLine>, wrap: fn(String) -> LogLine) {
    let mut reader = BufReader::new(pipe);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                while buf.last().is_some_and(|b| *b == b'\n' || *b == b'\r') {
                    buf.pop();
                }
                // The UI may have dropped the receiver; keep draining the pipe anyway
                // so the emulator never blocks on a full pipe.
                let _ = tx.send(wrap(String::from_utf8_lossy(&buf).into_owned()));
            }
        }
    }
}

/// Start `emulator` with `args`; stdout and stderr arrive on `output`.
///
/// One thread per pipe sends lines; a waiter thread reaps the process (no
/// zombies, even if the `RunningGame` is dropped) and sends [`LogLine::Exited`]
/// after both pipes are drained.
pub fn spawn(emulator: &Path, args: &[String], title_id: &str) -> Result<RunningGame, LaunchError> {
    spawn_in(emulator, None, args, title_id)
}

/// [`spawn`] with the working directory set to `work_dir` instead of the
/// emulator's directory. KytyPS5 keeps `_SaveData`, `_Trophies`, `_PipelineCache`,
/// `_TempData` and `_DownloadData` relative to its working directory (assets are
/// found next to the binary), so a stable `work_dir` keeps them across runtimes.
pub fn spawn_in(
    emulator: &Path,
    work_dir: Option<&Path>,
    args: &[String],
    title_id: &str,
) -> Result<RunningGame, LaunchError> {
    let mut cmd = emulator_command(emulator);
    if let Some(dir) = work_dir {
        std::fs::create_dir_all(dir).map_err(|source| LaunchError::Spawn {
            path: dir.to_path_buf(),
            source,
        })?;
        cmd.current_dir(dir);
    }
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(spawn_err(&cmd))?;
    tracing::info!(
        "started {} (pid {}) for {title_id}",
        emulator.display(),
        child.id()
    );

    let (tx, rx) = crossbeam_channel::unbounded();
    let (done_tx, done_rx) = crossbeam_channel::bounded::<()>(2);
    let mut readers = 0;
    if let Some(out) = child.stdout.take() {
        let (tx, done) = (tx.clone(), done_tx.clone());
        readers += 1;
        thread::spawn(move || {
            pump(out, &tx, LogLine::Stdout);
            let _ = done.send(());
        });
    }
    if let Some(err) = child.stderr.take() {
        let (tx, done) = (tx.clone(), done_tx.clone());
        readers += 1;
        thread::spawn(move || {
            pump(err, &tx, LogLine::Stderr);
            let _ = done.send(());
        });
    }
    drop(done_tx);

    let child = Arc::new(Mutex::new(child));
    let waiter_child = Arc::clone(&child);
    thread::spawn(move || {
        let code = loop {
            let status = lock(&waiter_child).try_wait();
            match status {
                Ok(Some(status)) => break status.code(),
                Ok(None) => thread::sleep(Duration::from_millis(100)),
                Err(e) => {
                    tracing::warn!("waiting for the emulator: {e}");
                    break None;
                }
            }
        };
        // Pipes close at exit unless a grandchild inherited them; don't hang on that.
        for _ in 0..readers {
            if done_rx.recv_timeout(Duration::from_secs(2)).is_err() {
                break;
            }
        }
        let _ = tx.send(LogLine::Exited(code));
    });

    Ok(RunningGame {
        title_id: title_id.to_owned(),
        output: rx,
        child,
    })
}

/// Run `cmd` with null stdin, capturing stdout then stderr (lossy UTF-8),
/// killing it after `timeout`. Returns the output collected so far either way.
pub(crate) fn run_with_timeout(mut cmd: Command, timeout: Duration) -> Result<String, LaunchError> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(spawn_err(&cmd))?;

    let (tx, rx) = crossbeam_channel::unbounded::<(usize, Vec<u8>)>();
    let pipes: [Option<Box<dyn Read + Send>>; 2] = [
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    ];
    let mut readers = 0;
    for (i, pipe) in pipes.into_iter().enumerate() {
        if let Some(mut pipe) = pipe {
            let tx = tx.clone();
            readers += 1;
            thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = pipe.read_to_end(&mut buf);
                let _ = tx.send((i, buf));
            });
        }
    }
    drop(tx);

    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait().map_err(LaunchError::Process)? {
            Some(_) => break,
            None if Instant::now() >= deadline => {
                tracing::warn!(
                    "{:?} did not exit within {timeout:?}; killing it",
                    cmd.get_program()
                );
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
            None => thread::sleep(Duration::from_millis(25)),
        }
    }

    let mut out: [Vec<u8>; 2] = [Vec::new(), Vec::new()];
    for _ in 0..readers {
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok((i, buf)) => out[i] = buf,
            Err(_) => break,
        }
    }
    let mut text = String::from_utf8_lossy(&out[0]).into_owned();
    if !out[1].is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&String::from_utf8_lossy(&out[1]));
    }
    Ok(text)
}

/// Flags (`--foo`) listed in `kyty_emulator --help` output: the first token of
/// each line that starts with `--` (flags only mentioned in descriptions don't count).
pub fn parse_help_flags(help: &str) -> BTreeSet<String> {
    help.lines()
        .filter_map(|line| {
            let rest = line.trim_start().strip_prefix("--")?;
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            (!name.is_empty()).then(|| format!("--{name}"))
        })
        .collect()
}

/// Run `emulator --help` and return the flags from `known_flags()` it doesn't list.
/// Blocking (up to [`PROBE_TIMEOUT`]).
pub fn unsupported_flags(emulator: &Path) -> Result<Vec<String>, LaunchError> {
    let mut cmd = emulator_command(emulator);
    cmd.arg("--help");
    let help = run_with_timeout(cmd, PROBE_TIMEOUT)?;
    Ok(missing_flags(&parse_help_flags(&help)))
}

/// The flags from `known_flags()` that are not in `listed`.
pub fn missing_flags(listed: &BTreeSet<String>) -> Vec<String> {
    known_flags()
        .into_iter()
        .filter(|f| !listed.contains(*f))
        .map(str::to_owned)
        .collect()
}
