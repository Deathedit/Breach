//! Background work: every slow call runs on a worker thread and reports back
//! through one channel, followed by `ctx.request_repaint()`.

use std::path::PathBuf;
use std::time::Duration;

use breach_core::compat::CompatDb;
use breach_core::launch::LogLine;
use breach_core::library::Game;
use breach_core::runtime::{Installed, Progress};
use crossbeam_channel::{Receiver, Sender};

use crate::art::DecodedArt;

pub enum Msg {
    Scanned {
        games: Vec<Game>,
        elapsed: Duration,
    },
    Art(DecodedArt),
    /// The trophy list from the game's `trophyNN.ucp`.
    Trophies {
        key: PathBuf,
        set: crate::trophy_data::TrophySet,
    },
    TrophyIcons(crate::trophy_data::DecodedIcons),
    RuntimeDetected(Result<Option<Installed>, String>),
    InstallProgress(Progress),
    InstallFinished(Result<Installed, String>),
    Compat {
        db: CompatDb,
        fresh: bool,
    },
    UnsupportedFlags(Vec<String>),
    /// Bytes used by the cache under the data dir.
    CacheSize(u64),
    /// Vulkan GPUs, for the Settings GPU picker.
    Gpus(Result<Vec<breach_core::gpu::Gpu>, String>),
    /// Tag of the newest KytyPS5 release.
    LatestRelease(Result<String, String>),
    FolderPicked(Option<PathBuf>),
    /// A settings path picked in a file dialog, for `[global]` key `key`.
    PathPicked {
        key: &'static str,
        path: Option<PathBuf>,
    },
    Log(LogLine),
    Error(String),
}

#[derive(Clone)]
pub struct Jobs {
    tx: Sender<Msg>,
    ctx: egui::Context,
}

impl Jobs {
    pub fn new(ctx: egui::Context) -> (Self, Receiver<Msg>) {
        let (tx, rx) = crossbeam_channel::unbounded();
        (Self { tx, ctx }, rx)
    }

    /// Send a message from the UI thread itself.
    pub fn send(&self, msg: Msg) {
        let _ = self.tx.send(msg);
        self.ctx.request_repaint();
    }

    /// Run `work` on a named worker thread. A panic becomes a `Msg::Error`.
    pub fn spawn(&self, name: &str, work: impl FnOnce(&Reporter) + Send + 'static) {
        let reporter = Reporter {
            tx: self.tx.clone(),
            ctx: self.ctx.clone(),
        };
        let label = name.to_owned();
        let spawned = std::thread::Builder::new()
            .name(format!("breach-{name}"))
            .spawn(move || {
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&reporter)));
                if result.is_err() {
                    reporter.send(Msg::Error(format!("Background task “{label}” crashed")));
                }
                reporter.ctx.request_repaint();
            });
        if let Err(e) = spawned {
            self.send(Msg::Error(format!("Could not start background task: {e}")));
        }
    }
}

/// Handed to worker closures.
pub struct Reporter {
    tx: Sender<Msg>,
    ctx: egui::Context,
}

impl Reporter {
    pub fn send(&self, msg: Msg) {
        let _ = self.tx.send(msg);
        self.ctx.request_repaint();
    }
}
