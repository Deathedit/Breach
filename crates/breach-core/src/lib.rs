//! Breach core: everything Breach knows about KytyPS5, with no UI.
//!
//! The `breach` crate only sees the plain structs and functions exported here.
//!
//! Module owners (see KICKOFF.md):
//! - `config`, `runtime`, `launch`: sub-agent A
//! - `library`, `param`, `zarchive`, `compat`, `trophies`: sub-agent B
//! - `paths` (this file): main agent

pub mod compat;
pub mod config;
pub mod gpu;
pub mod keymap;
pub mod launch;
pub mod library;
pub mod param;
pub mod runtime;
pub mod trophies;
pub mod zarchive;

/// Breach's own directories, from the `directories` crate.
pub mod paths {
    use std::path::PathBuf;

    fn dirs() -> Option<directories::ProjectDirs> {
        directories::ProjectDirs::from("", "", "breach")
    }

    /// `~/.config/breach` on Linux (and the Windows/macOS equivalents).
    pub fn config_dir() -> Option<PathBuf> {
        dirs().map(|d| d.config_dir().to_path_buf())
    }

    /// `~/.local/share/breach` on Linux. Runtimes live in `<data_dir>/runtime/`,
    /// the compatibility cache in `<data_dir>/compatibility.json`.
    pub fn data_dir() -> Option<PathBuf> {
        dirs().map(|d| d.data_dir().to_path_buf())
    }

    /// `~/.cache/breach` on Linux (downloads in progress, blurred backdrops).
    pub fn cache_dir() -> Option<PathBuf> {
        dirs().map(|d| d.cache_dir().to_path_buf())
    }
}
