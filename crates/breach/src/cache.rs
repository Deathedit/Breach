//! Breach's cache of what it extracts from each game's `sce_sys`: the cover and
//! blurred backdrop (from `icon0.png`/`pic0.png`) and the trophy list, set icon
//! and trophy icons (from `trophyNN.ucp`), already resized.
//!
//! Layout: `<data dir>/cache/<titleId>-<path hash>/` with `cover.png`, `backdrop.png`,
//! `trophy-set.png`, `trophy-NNNN.png` and `meta.json`. `meta.json` is written
//! last and holds a fingerprint (sizes and mtimes of the source files), so an
//! entry is used only if it is complete and the game hasn't changed. Only the
//! cache directory is written; game folders are only `stat`ed.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use breach_core::library::Game;
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::art::Rendered;
use crate::trophy_data::{TrophyPack, TrophySet};

/// Bump when what's stored changes (sizes, blur, fields).
const VERSION: u32 = 1;
const META: &str = "meta.json";

#[derive(Serialize, Deserialize)]
struct Meta {
    version: u32,
    path: PathBuf,
    fingerprint: String,
    /// `None`: the game has no trophy package.
    trophies: Option<TrophySet>,
    has_set_icon: bool,
    icon_ids: Vec<u32>,
}

/// A set icon and `(trophy id, icon)` pairs.
pub type Icons = (Option<RgbaImage>, Vec<(u32, RgbaImage)>);

/// A cache hit for the library: art and the trophy list (icons load on demand).
pub struct Entry {
    pub art: Rendered,
    pub trophies: Option<TrophySet>,
}

pub struct Cache {
    root: PathBuf,
}

/// Sizes and mtimes of the files Breach reads from a game. `None` if the game
/// can't be `stat`ed (then nothing is cached for it).
pub fn fingerprint(game: &Game) -> Option<String> {
    let stamp = |p: &Path| -> Option<String> {
        let m = fs::metadata(p).ok()?;
        let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(format!("{}:{}.{}", m.len(), t.as_secs(), t.subsec_nanos()))
    };
    if game.is_archive {
        return stamp(&game.path);
    }
    let sys = game.path.join("sce_sys");
    let parts: Vec<String> = ["param.json", "icon0.png", "pic0.png", "trophy2", "trophy"]
        .iter()
        .map(|f| stamp(&sys.join(f)).unwrap_or_else(|| "-".into()))
        .collect();
    stamp(&sys.join("param.json"))?;
    Some(parts.join("|"))
}

fn read_png(path: &Path) -> Option<RgbaImage> {
    let bytes = fs::read(path).ok()?;
    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .ok()
        .map(|i| i.to_rgba8())
}

fn write_png(path: &Path, img: &RgbaImage) -> io::Result<()> {
    img.save_with_format(path, image::ImageFormat::Png)
        .map_err(io::Error::other)
}

impl Cache {
    /// The cache under Breach's data directory: `<data_dir>/cache`.
    pub fn new(data_dir: &Path) -> Self {
        Self {
            root: data_dir.join("cache"),
        }
    }

    /// `<titleId>-<6 hex of the path hash>`, e.g. `PPSA01341-ba6398`. The title
    /// id keeps it readable; the hash keeps two copies of one game (a folder
    /// and a `.zar`, or two versions) from sharing an entry.
    fn dir(&self, game: &Game) -> PathBuf {
        let hash = Sha256::digest(game.path.as_os_str().as_encoded_bytes());
        let hex: String = hash.iter().take(3).map(|b| format!("{b:02x}")).collect();
        let id = &game.title_id;
        let safe = !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        let prefix = if safe { id.as_str() } else { "game" };
        self.root.join(format!("{prefix}-{hex}"))
    }

    fn meta(&self, game: &Game) -> Option<Meta> {
        let bytes = fs::read(self.dir(game).join(META)).ok()?;
        let meta: Meta = serde_json::from_slice(&bytes).ok()?;
        let fp = fingerprint(game)?;
        (meta.version == VERSION && meta.path == game.path && meta.fingerprint == fp)
            .then_some(meta)
    }

    /// The cached art and trophy list, if the entry is complete and current.
    pub fn load(&self, game: &Game) -> Option<Entry> {
        let meta = self.meta(game)?;
        let dir = self.dir(game);
        Some(Entry {
            art: Rendered {
                cover: read_png(&dir.join("cover.png")),
                backdrop: read_png(&dir.join("backdrop.png")),
            },
            trophies: meta.trophies,
        })
    }

    /// The cached set icon and trophy icons.
    pub fn load_icons(&self, game: &Game) -> Option<Icons> {
        let meta = self.meta(game)?;
        meta.trophies.as_ref()?;
        let dir = self.dir(game);
        let set = meta
            .has_set_icon
            .then(|| read_png(&dir.join("trophy-set.png")))
            .flatten();
        let icons = meta
            .icon_ids
            .iter()
            .filter_map(|id| Some((*id, read_png(&dir.join(format!("trophy-{id:04}.png")))?)))
            .collect();
        Some((set, icons))
    }

    /// Write a game's entry. The old `meta.json` goes first and the new one last,
    /// so a crash mid-write leaves an entry that's simply rebuilt next time.
    pub fn store(&self, game: &Game, art: &Rendered, pack: Option<&TrophyPack>) -> io::Result<()> {
        let Some(fp) = fingerprint(game) else {
            return Ok(());
        };
        let dir = self.dir(game);
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        if let Some(img) = &art.cover {
            write_png(&dir.join("cover.png"), img)?;
        }
        if let Some(img) = &art.backdrop {
            write_png(&dir.join("backdrop.png"), img)?;
        }
        let mut icon_ids = Vec::new();
        let mut has_set_icon = false;
        if let Some(pack) = pack {
            if let Some(img) = &pack.set_icon {
                write_png(&dir.join("trophy-set.png"), img)?;
                has_set_icon = true;
            }
            for (id, img) in &pack.icons {
                write_png(&dir.join(format!("trophy-{id:04}.png")), img)?;
                icon_ids.push(*id);
            }
        }
        let meta = Meta {
            version: VERSION,
            path: game.path.clone(),
            fingerprint: fp,
            trophies: pack.map(|p| p.set.clone()),
            has_set_icon,
            icon_ids,
        };
        let tmp = dir.join(format!("{META}.tmp"));
        fs::write(&tmp, serde_json::to_vec(&meta).map_err(io::Error::other)?)?;
        fs::rename(tmp, dir.join(META))
    }

    /// Remove entries for games that are no longer in the library.
    pub fn prune(&self, games: &[Game]) {
        let keep: Vec<PathBuf> = games.iter().map(|g| self.dir(g)).collect();
        let Ok(rd) = fs::read_dir(&self.root) else {
            return;
        };
        for e in rd.filter_map(Result::ok) {
            let p = e.path();
            if p.is_dir()
                && !keep.contains(&p)
                && let Err(err) = fs::remove_dir_all(&p)
            {
                tracing::warn!("pruning {}: {err}", p.display());
            }
        }
    }

    pub fn size_bytes(&self) -> u64 {
        fn walk(p: &Path) -> u64 {
            let Ok(rd) = fs::read_dir(p) else { return 0 };
            rd.filter_map(Result::ok)
                .map(|e| match e.file_type() {
                    Ok(t) if t.is_dir() => walk(&e.path()),
                    Ok(_) => e.metadata().map_or(0, |m| m.len()),
                    Err(_) => 0,
                })
                .sum()
        }
        walk(&self.root)
    }

    /// Delete the whole cache (Settings › About).
    pub fn clear(&self) -> io::Result<()> {
        match fs::remove_dir_all(&self.root) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(dir: &Path) -> Game {
        let sys = dir.join("sce_sys");
        fs::create_dir_all(&sys).unwrap();
        fs::write(sys.join("param.json"), b"{}").unwrap();
        Game {
            title: "T".into(),
            title_id: "PPSA00001".into(),
            version: String::new(),
            firmware: String::new(),
            size_bytes: 0,
            path: dir.to_path_buf(),
            is_archive: false,
            icon_png: None,
            backdrop_png: None,
        }
    }

    #[test]
    fn round_trip_and_invalidation() {
        let tmp = tempfile::tempdir().unwrap();
        let g = game(&tmp.path().join("game"));
        let cache = Cache::new(tmp.path());
        assert!(cache.load(&g).is_none());

        let img = RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 255]));
        let art = Rendered {
            cover: Some(img.clone()),
            backdrop: None,
        };
        let pack = TrophyPack {
            set: TrophySet {
                label: 0,
                trophies: Vec::new(),
            },
            set_icon: None,
            icons: vec![(7, img.clone())],
        };
        cache.store(&g, &art, Some(&pack)).unwrap();
        let hit = cache.load(&g).unwrap();
        assert_eq!(hit.art.cover.as_ref(), Some(&img));
        assert!(hit.art.backdrop.is_none());
        assert_eq!(hit.trophies.unwrap().label, 0);
        let (set, icons) = cache.load_icons(&g).unwrap();
        assert!(set.is_none());
        assert_eq!(icons, vec![(7, img)]);
        assert!(cache.size_bytes() > 0);

        // Changing a source file invalidates the entry.
        fs::write(g.path.join("sce_sys/param.json"), b"{\"changed\":1}").unwrap();
        assert!(cache.load(&g).is_none());

        cache.prune(&[]);
        assert_eq!(cache.size_bytes(), 0);
    }
}
