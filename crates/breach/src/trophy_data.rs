//! Trophy data for the UI: each game's trophy list and icons (read from the
//! game's `trophyNN.ucp`, or the cache), and the emulator's earned state
//! (re-read when its file changes).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use breach_core::config::Config;
use breach_core::library::Game;
use breach_core::trophies::{self, Earned, Summary, Trophy, TrophyError, TrophyPackage};
use egui::{ColorImage, TextureHandle};
use image::RgbaImage;
use image::imageops::FilterType;

/// One game's trophy list, without the package bytes (10–30 MB each).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct TrophySet {
    /// Service label (`NN` of `trophyNN.ucp`); part of the unlock file name.
    pub label: u32,
    pub trophies: Vec<Trophy>,
}

impl TrophySet {
    pub fn summary(&self, earned: Option<&Earned>) -> Summary {
        Summary::from_trophies(&self.trophies, earned)
    }
}

/// Icons decoded off the UI thread.
pub struct DecodedIcons {
    pub key: PathBuf,
    pub set: Option<ColorImage>,
    pub trophies: Vec<(u32, ColorImage)>,
}

/// Uploaded icons for one game.
#[derive(Default)]
pub struct TrophyIcons {
    pub set: Option<TextureHandle>,
    pub by_id: HashMap<u32, TextureHandle>,
}

const ICON_PX: u32 = 128;

fn icon_image(bytes: &[u8]) -> Option<RgbaImage> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    Some(if img.width() > ICON_PX || img.height() > ICON_PX {
        image::imageops::resize(&img, ICON_PX, ICON_PX, FilterType::Lanczos3)
    } else {
        img
    })
}

/// Everything Breach takes from a game's trophy package, read in one pass.
pub struct TrophyPack {
    pub set: TrophySet,
    pub set_icon: Option<RgbaImage>,
    pub icons: Vec<(u32, RgbaImage)>,
}

impl TrophyPack {
    /// Read and parse a game's `trophyNN.ucp` and decode its icons. `Ok(None)` if
    /// the game has no trophies. Read-only.
    pub fn read(game: &Game) -> Result<Option<Self>, TrophyError> {
        let Some((label, bytes)) = trophies::read_game_trophies(&game.path, game.is_archive)?
        else {
            return Ok(None);
        };
        let pkg = TrophyPackage::parse(bytes)?;
        let set_icon = pkg.set_icon().and_then(icon_image);
        let icons = pkg
            .trophies
            .iter()
            .filter_map(|t| Some((t.id, icon_image(pkg.icon(t.id)?)?)))
            .collect();
        Ok(Some(Self {
            set: TrophySet {
                label,
                trophies: pkg.trophies,
            },
            set_icon,
            icons,
        }))
    }
}

impl DecodedIcons {
    pub fn new(key: PathBuf, set: Option<&RgbaImage>, icons: &[(u32, RgbaImage)]) -> Self {
        Self {
            key,
            set: set.map(crate::art::to_color_image),
            trophies: icons
                .iter()
                .map(|(id, img)| (*id, crate::art::to_color_image(img)))
                .collect(),
        }
    }
}

struct Entry {
    file: PathBuf,
    mtime: Option<SystemTime>,
    data: Option<Earned>,
}

/// Earned state per game, refreshed at most every [`EarnedCache::INTERVAL`] and
/// only re-parsed when the unlock file's path or modification time changes.
#[derive(Default)]
pub struct EarnedCache {
    entries: HashMap<PathBuf, Entry>,
    checked: Option<Instant>,
}

impl EarnedCache {
    pub const INTERVAL: Duration = Duration::from_secs(2);

    pub fn get(&self, key: &Path) -> Option<&Earned> {
        self.entries.get(key)?.data.as_ref()
    }

    /// The unlock file for a game, whether or not it exists yet.
    pub fn file(&self, key: &Path) -> Option<&Path> {
        self.entries.get(key).map(|e| e.file.as_path())
    }

    pub fn invalidate(&mut self) {
        self.checked = None;
    }

    /// Re-check unlock files if the interval has passed. Returns true if anything changed.
    pub fn refresh(
        &mut self,
        games: &[Game],
        sets: &HashMap<PathBuf, TrophySet>,
        config: &Config,
        user_dir: Option<&Path>,
    ) -> bool {
        if self.checked.is_some_and(|t| t.elapsed() < Self::INTERVAL) {
            return false;
        }
        self.checked = Some(Instant::now());
        let Some(user_dir) = user_dir else {
            return false;
        };
        let mut changed = false;
        self.entries.retain(|k, _| sets.contains_key(k));
        for g in games {
            let Some(set) = sets.get(&g.path) else {
                continue;
            };
            let user_id = config.effective(&g.title_id).user_id;
            let Some(file) = trophies::earned_path(user_dir, &g.title_id, user_id, set.label)
            else {
                continue;
            };
            let mtime = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
            if let Some(e) = self.entries.get(&g.path)
                && e.file == file
                && e.mtime == mtime
            {
                continue;
            }
            let data = match Earned::load(&file) {
                Ok(d) => d,
                Err(e) => {
                    tracing::warn!("{e}");
                    None
                }
            };
            self.entries
                .insert(g.path.clone(), Entry { file, mtime, data });
            changed = true;
        }
        changed
    }
}

/// `Nov 26, 2026` (UTC) for Unix seconds.
pub fn format_date(unix: i64) -> String {
    // Days-to-civil, Howard Hinnant's algorithm.
    let z = unix.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!("{} {d}, {y}", MONTHS[(m - 1) as usize])
}

#[cfg(test)]
mod tests {
    use super::format_date;

    #[test]
    fn dates() {
        assert_eq!(format_date(0), "Jan 1, 1970");
        assert_eq!(format_date(1_700_000_000), "Nov 14, 2023");
        assert_eq!(format_date(951_782_400), "Feb 29, 2000");
    }
}
