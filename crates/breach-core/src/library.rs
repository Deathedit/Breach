//! Game folder scan. Owner: sub-agent B.
//!
//! A game is either a directory containing `eboot.bin`, or a `.zar` archive
//! whose root contains `eboot.bin`. Everything here is read-only: folders and
//! archives are opened for reading only and nothing is ever written next to them.

use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

use rayon::prelude::*;
use walkdir::WalkDir;

use crate::param;
use crate::zarchive::{ZArchive, ZArchiveError};

/// `icon0.png` larger than this is ignored (real ones are ~0.5 MB).
pub const MAX_ICON_BYTES: u64 = 8 * 1024 * 1024;
/// `pic0.png` larger than this is ignored. Real 4K backdrops are 4–13 MB
/// (Demon's Souls ships a 12.8 MB one), so the limit sits above that.
pub const MAX_BACKDROP_BYTES: u64 = 16 * 1024 * 1024;
/// `param.json` larger than this is treated as broken (real ones are ~5 KB).
const MAX_PARAM_BYTES: u64 = 1024 * 1024;

/// One game found in a game folder.
#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    /// `localizedParameters.<defaultLanguage>.titleName`, else the folder/file name.
    pub title: String,
    /// `titleId`, e.g. `PPSA01341`.
    pub title_id: String,
    /// `contentVersion`, e.g. `01.007.000`.
    pub version: String,
    /// `requiredSystemSoftwareVersion`, formatted for display, e.g. `12.02`.
    pub firmware: String,
    /// Directory total, or the `.zar` file size.
    pub size_bytes: u64,
    /// The game directory, or the `.zar` file. This is what `--game` gets.
    pub path: PathBuf,
    pub is_archive: bool,
    /// `sce_sys/icon0.png` bytes.
    pub icon_png: Option<Vec<u8>>,
    /// `sce_sys/pic0.png` bytes, if present (larger backdrop art).
    pub backdrop_png: Option<Vec<u8>>,
}

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("reading {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{path}: {source}")]
    Archive {
        path: PathBuf,
        #[source]
        source: ZArchiveError,
    },
    #[error("{0} is not a game (no eboot.bin at its root)")]
    NotAGame(PathBuf),
}

/// Scan `folders` recursively, in parallel. Never panics on bad data:
/// unreadable entries are skipped and logged with `tracing::warn!`.
/// Results are sorted by title. Never writes to the folders.
pub fn scan(folders: &[PathBuf]) -> Vec<Game> {
    let started = Instant::now();
    let mut seen = HashSet::new();
    let candidates: Vec<(PathBuf, bool)> = folders
        .par_iter()
        .flat_map_iter(|folder| find_candidates(folder))
        .collect::<Vec<_>>()
        .into_iter()
        .filter(|(path, _)| {
            seen.insert(std::fs::canonicalize(path).unwrap_or_else(|_| path.clone()))
        })
        .collect();

    let mut games: Vec<Game> = candidates
        .par_iter()
        .filter_map(|(path, is_archive)| {
            let result = if *is_archive {
                load_archive(path)
            } else {
                load_dir(path)
            };
            match result {
                Ok(game) => Some(game),
                Err(LibraryError::NotAGame(p)) => {
                    tracing::debug!(path = %p.display(), "archive has no eboot.bin; skipped");
                    None
                }
                Err(e) => {
                    tracing::warn!("skipping {}: {e}", path.display());
                    None
                }
            }
        })
        .collect();

    games.sort_by(|a, b| {
        a.title
            .to_lowercase()
            .cmp(&b.title.to_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    tracing::info!(
        games = games.len(),
        elapsed_ms = started.elapsed().as_millis() as u64,
        "library scan finished"
    );
    games
}

/// Load one game from a directory containing `eboot.bin` or from a `.zar` file.
pub fn load_game(path: &Path) -> Result<Game, LibraryError> {
    if path.is_dir() {
        if !path.join("eboot.bin").is_file() {
            return Err(LibraryError::NotAGame(path.to_path_buf()));
        }
        load_dir(path)
    } else {
        load_archive(path)
    }
}

/// Walk one folder and return `(path, is_archive)` for every game directory
/// and `.zar` file. Does not descend into game directories or hidden dirs.
fn find_candidates(folder: &Path) -> Vec<(PathBuf, bool)> {
    let mut out = Vec::new();
    let mut walker = WalkDir::new(folder).follow_links(false).into_iter();
    while let Some(entry) = walker.next() {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                tracing::warn!("library scan: {e}");
                continue;
            }
        };
        let hidden = entry.depth() > 0 && entry.file_name().to_string_lossy().starts_with('.');
        let ft = entry.file_type();
        if ft.is_dir() {
            if hidden {
                walker.skip_current_dir();
            } else if entry.path().join("eboot.bin").is_file() {
                out.push((entry.path().to_path_buf(), false));
                walker.skip_current_dir();
            }
        } else if ft.is_file()
            && !hidden
            && entry
                .path()
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("zar"))
        {
            out.push((entry.path().to_path_buf(), true));
        }
    }
    out
}

/// Metadata read from `sce_sys/`, before the fallbacks are applied.
#[derive(Default)]
struct SceSys {
    param: Option<param::Param>,
    icon: Option<Vec<u8>>,
    backdrop: Option<Vec<u8>>,
}

fn parse_param(bytes: &[u8], path: &Path) -> Option<param::Param> {
    match param::parse(bytes) {
        Ok(p) => Some(p),
        Err(e) => {
            tracing::warn!("{}: sce_sys/param.json: {e}", path.display());
            None
        }
    }
}

fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

fn load_dir(dir: &Path) -> Result<Game, LibraryError> {
    let sce = dir.join("sce_sys");
    let read = |name: &str, limit: u64| -> Option<Vec<u8>> {
        let path = sce.join(name);
        match read_capped(&path, limit) {
            Ok(b) => b,
            Err(e) => {
                tracing::warn!("{}: {e}", path.display());
                None
            }
        }
    };
    let meta = SceSys {
        param: read("param.json", MAX_PARAM_BYTES).and_then(|b| parse_param(&b, dir)),
        icon: read("icon0.png", MAX_ICON_BYTES).filter(|b| is_png(b)),
        backdrop: read("pic0.png", MAX_BACKDROP_BYTES).filter(|b| is_png(b)),
    };
    Ok(build_game(dir, false, dir_size(dir), meta))
}

/// Read a file if it exists and is at most `limit` bytes. `Ok(None)` when it
/// is missing or too large.
fn read_capped(path: &Path, limit: u64) -> Result<Option<Vec<u8>>, LibraryError> {
    let io = |source| LibraryError::Io {
        path: path.to_path_buf(),
        source,
    };
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io(e)),
    };
    let len = file.metadata().map_err(io)?.len();
    if len > limit {
        tracing::debug!(path = %path.display(), len, limit, "file over size limit; ignored");
        return Ok(None);
    }
    let mut buf = Vec::with_capacity(len as usize);
    file.take(limit).read_to_end(&mut buf).map_err(io)?;
    Ok(Some(buf))
}

fn dir_size(dir: &Path) -> u64 {
    WalkDir::new(dir)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

fn load_archive(path: &Path) -> Result<Game, LibraryError> {
    let arch = |source| LibraryError::Archive {
        path: path.to_path_buf(),
        source,
    };
    let size = std::fs::metadata(path)
        .map_err(|source| LibraryError::Io {
            path: path.to_path_buf(),
            source,
        })?
        .len();
    let mut zar = ZArchive::open(path).map_err(arch)?;
    if !zar.is_file("eboot.bin") {
        return Err(LibraryError::NotAGame(path.to_path_buf()));
    }
    let mut read = |name: &str, limit: u64| -> Option<Vec<u8>> {
        let inner = format!("sce_sys/{name}");
        match zar.read_file_limited(&inner, limit) {
            Ok(b) => Some(b),
            Err(ZArchiveError::NotFound(_)) => None,
            Err(ZArchiveError::TooLarge { size, .. }) => {
                tracing::debug!(path = %path.display(), inner, size, "file over size limit; ignored");
                None
            }
            Err(e) => {
                tracing::warn!("{}: {inner}: {e}", path.display());
                None
            }
        }
    };
    let param = read("param.json", MAX_PARAM_BYTES).and_then(|b| parse_param(&b, path));
    let icon = read("icon0.png", MAX_ICON_BYTES).filter(|b| is_png(b));
    let backdrop = read("pic0.png", MAX_BACKDROP_BYTES).filter(|b| is_png(b));
    Ok(build_game(
        path,
        true,
        size,
        SceSys {
            param,
            icon,
            backdrop,
        },
    ))
}

fn build_game(path: &Path, is_archive: bool, size_bytes: u64, meta: SceSys) -> Game {
    let name = display_name(path, is_archive);
    let p = meta.param.unwrap_or_else(|| param::Param {
        title: String::new(),
        title_id: String::new(),
        content_version: String::new(),
        required_system_software_version: String::new(),
    });
    let firmware = p.firmware();
    Game {
        title: if p.title.is_empty() {
            name.clone()
        } else {
            p.title
        },
        title_id: if p.title_id.is_empty() {
            title_id_in(&name)
                .or_else(|| {
                    path.file_name()
                        .and_then(|n| title_id_in(&n.to_string_lossy()))
                })
                .unwrap_or_default()
        } else {
            p.title_id
        },
        version: p.content_version,
        firmware,
        size_bytes,
        path: path.to_path_buf(),
        is_archive,
        icon_png: meta.icon,
        backdrop_png: meta.backdrop,
    }
}

/// File stem of an archive, or the directory name. A directory called `app0`
/// (as in `PPSA01341/app0`) is named after its parent instead.
fn display_name(path: &Path, is_archive: bool) -> String {
    let own = if is_archive {
        path.file_stem()
    } else {
        path.file_name()
    };
    let own = own
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if !is_archive
        && own.eq_ignore_ascii_case("app0")
        && let Some(parent) = path.parent().and_then(Path::file_name)
    {
        return parent.to_string_lossy().into_owned();
    }
    if own.is_empty() {
        path.display().to_string()
    } else {
        own
    }
}

/// First `AAAA00000`-style serial (4 ASCII uppercase letters + 5 digits) in `s`.
pub fn title_id_in(s: &str) -> Option<String> {
    let b = s.as_bytes();
    (0..b.len().saturating_sub(8)).find_map(|i| {
        let w = &b[i..i + 9];
        let ok = w[..4].iter().all(u8::is_ascii_uppercase)
            && w[4..].iter().all(u8::is_ascii_digit)
            && (i == 0 || !b[i - 1].is_ascii_alphanumeric())
            && b.get(i + 9).is_none_or(|c| !c.is_ascii_digit());
        // The window is ASCII, so this cannot fail.
        ok.then(|| String::from_utf8_lossy(w).into_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_from_name() {
        assert_eq!(title_id_in("PPSA01341-app0").as_deref(), Some("PPSA01341"));
        assert_eq!(title_id_in("PPSA38500").as_deref(), Some("PPSA38500"));
        assert_eq!(
            title_id_in("Demon's Souls [PPSA01341]").as_deref(),
            Some("PPSA01341")
        );
        assert_eq!(title_id_in("XPPSA01341"), None);
        assert_eq!(title_id_in("PPSA013411"), None);
        assert_eq!(title_id_in("game"), None);
        assert_eq!(title_id_in(""), None);
        assert_eq!(title_id_in("ÄÄPPSA01341").as_deref(), Some("PPSA01341"));
    }

    #[test]
    fn app0_uses_parent_name() {
        assert_eq!(
            display_name(Path::new("/g/PPSA01341/app0"), false),
            "PPSA01341"
        );
        assert_eq!(display_name(Path::new("/g/Game.zar"), true), "Game");
    }
}
