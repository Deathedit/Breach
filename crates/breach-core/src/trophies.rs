//! `trophyNN.ucp` parser, and the emulator's earned-trophy state.
//!
//! Earned state (KytyPS5 at b3d8c04, `src/common/trophies.cpp`): one compact JSON
//! file per title, user and service label at
//! `<emulator cwd>/_Trophies/<TITLE_ID>/trophies_<userId>_<label>.json`, where
//! `<label>` is the `NN` of `trophyNN.ucp`. The emulator replaces it atomically
//! (write `.tmp`, rename) on every unlock, so reading it while a game runs is safe.
//! Fields: `unlockedTrophies: [int]`, `unlockedAt: {"<id>": tick}` (microseconds
//! since 0001-01-01 UTC), `maxStats: {"<statId>": u64}`, `progressValues: {"<id>": u64}`.
//!
//! Container layout (big-endian), confirmed against real PS5 dumps where it
//! lives at `sce_sys/trophy2/trophy00.ucp`:
//!
//! | Offset | Size | Field |
//! |---|---|---|
//! | 0x00 | 4 | magic `0xB228C60A` |
//! | 0x04 | 4 | version `1` |
//! | 0x08 | 8 | total file size |
//! | 0x10 | 4 | entry count |
//! | 0x14 | 4 | entry size (`0x40`) |
//! | 0x18 | 4 | zero |
//! | 0x1C | 16 | digest (not checked) |
//! | 0x2C | 52 | zero padding |
//! | 0x60 | count × 0x40 | entries: `name[32]` (NUL-padded), `offset: u64`, `length: u64`, 16 zero bytes |
//!
//! Entries seen: `icon0_<lang>.png`, `trop0000.png`…, `tropconf.json`
//! (`defaultLanguage`, `trophies: [{id: "0000", grade: "P"|"G"|"S"|"B", hidden, hasReward}]`)
//! and `tropmeta_<lang>.json`
//! (`metadata: {titleMetadata: {name}, trophyMetadata: [{id, name, detail}]}`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde_json::Value;

use crate::zarchive::{ZArchive, ZArchiveError};

pub const MAGIC: u32 = 0xB228_C60A;
const HEADER_SIZE: usize = 0x60;
const NAME_LEN: usize = 32;
/// Largest `.ucp` Breach will load (real ones are 10–30 MB).
pub const MAX_UCP_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum TrophyError {
    #[error("not a trophy package: {0}")]
    Format(String),
    #[error("trophy package has no {0}")]
    Missing(String),
    #[error("invalid {name}: {source}")]
    Json {
        name: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("reading {path}: {source}")]
    Io {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Archive(#[from] ZArchiveError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Grade {
    Platinum,
    Gold,
    Silver,
    Bronze,
    Unknown,
}

impl Grade {
    fn from_code(s: &str) -> Grade {
        match s.trim().to_ascii_uppercase().as_str() {
            "P" => Grade::Platinum,
            "G" => Grade::Gold,
            "S" => Grade::Silver,
            "B" => Grade::Bronze,
            _ => Grade::Unknown,
        }
    }

    /// Position in [`Summary`]'s per-grade arrays; `None` for [`Grade::Unknown`].
    pub fn index(self) -> Option<usize> {
        match self {
            Grade::Platinum => Some(0),
            Grade::Gold => Some(1),
            Grade::Silver => Some(2),
            Grade::Bronze => Some(3),
            Grade::Unknown => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Grade::Platinum => "Platinum",
            Grade::Gold => "Gold",
            Grade::Silver => "Silver",
            Grade::Bronze => "Bronze",
            Grade::Unknown => "Unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Trophy {
    /// Numeric id (`"0000"` → 0). Icons are `trop{id:04}.png`.
    pub id: u32,
    pub grade: Grade,
    pub hidden: bool,
    pub has_reward: bool,
    /// From `tropmeta_<lang>.json`; empty if that file has no entry for this id.
    pub name: String,
    pub description: String,
    /// Progressive trophies: `unlockCondition.targetValue`.
    pub target: Option<u64>,
    /// Progressive trophies: the UDS stat (`unlockCondition.udsStatId`) that drives progress.
    pub uds_stat_id: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct UcpEntry {
    name: String,
    offset: usize,
    len: usize,
}

/// A parsed trophy package. Keeps the bytes so icons can be fetched later.
#[derive(Debug, Clone)]
pub struct TrophyPackage {
    bytes: Vec<u8>,
    entries: Vec<UcpEntry>,
    /// Game title from `titleMetadata.name`.
    pub title: String,
    /// Language the names and descriptions came from, e.g. `en-US`.
    pub language: String,
    /// `tropconf.json` `defaultLanguage`.
    pub default_language: String,
    pub trophies: Vec<Trophy>,
}

fn be32(b: &[u8], at: usize) -> u32 {
    let mut a = [0u8; 4];
    a.copy_from_slice(&b[at..at + 4]);
    u32::from_be_bytes(a)
}

fn be64(b: &[u8], at: usize) -> u64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[at..at + 8]);
    u64::from_be_bytes(a)
}

fn parse_container(bytes: &[u8]) -> Result<Vec<UcpEntry>, TrophyError> {
    let fmt = |m: &str| TrophyError::Format(m.to_string());
    if bytes.len() < HEADER_SIZE {
        return Err(fmt("file is smaller than the header"));
    }
    if be32(bytes, 0) != MAGIC {
        return Err(fmt("bad magic"));
    }
    let version = be32(bytes, 4);
    if version != 1 {
        return Err(TrophyError::Format(format!(
            "unsupported version {version}"
        )));
    }
    let total = be64(bytes, 8);
    if total > bytes.len() as u64 {
        return Err(fmt("file is truncated"));
    }
    let count = be32(bytes, 0x10) as usize;
    let stride = be32(bytes, 0x14) as usize;
    if stride < NAME_LEN + 16 {
        return Err(fmt("bad entry size"));
    }
    let toc_end = count
        .checked_mul(stride)
        .and_then(|n| n.checked_add(HEADER_SIZE))
        .filter(|end| *end <= bytes.len())
        .ok_or_else(|| fmt("entry table is outside the file"))?;
    let mut entries = Vec::with_capacity(count);
    for at in (HEADER_SIZE..toc_end).step_by(stride) {
        let raw = &bytes[at..at + NAME_LEN];
        let end = raw.iter().position(|b| *b == 0).unwrap_or(NAME_LEN);
        let name = String::from_utf8_lossy(&raw[..end]).into_owned();
        let offset = be64(bytes, at + NAME_LEN);
        let len = be64(bytes, at + NAME_LEN + 8);
        if offset
            .checked_add(len)
            .is_none_or(|e| e > bytes.len() as u64)
        {
            return Err(TrophyError::Format(format!("{name} lies outside the file")));
        }
        entries.push(UcpEntry {
            name,
            offset: offset as usize,
            len: len as usize,
        });
    }
    Ok(entries)
}

impl TrophyPackage {
    /// Parse with names in the package's default language.
    pub fn parse(bytes: Vec<u8>) -> Result<Self, TrophyError> {
        Self::parse_with_language(bytes, "")
    }

    /// Parse with names in `language` (e.g. `de-DE`), falling back to the
    /// package's default language, then `en-US`, then any language present.
    pub fn parse_with_language(bytes: Vec<u8>, language: &str) -> Result<Self, TrophyError> {
        let entries = parse_container(&bytes)?;
        let mut pkg = TrophyPackage {
            bytes,
            entries,
            title: String::new(),
            language: String::new(),
            default_language: String::new(),
            trophies: Vec::new(),
        };
        let conf = pkg.json("tropconf.json")?;
        pkg.default_language = conf
            .get("defaultLanguage")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();

        let mut candidates = vec![language.to_string(), pkg.default_language.clone()];
        candidates.push("en-US".into());
        let meta_lang = candidates
            .into_iter()
            .filter(|l| !l.is_empty())
            .find(|l| pkg.file(&format!("tropmeta_{l}.json")).is_some())
            .or_else(|| {
                pkg.entries.iter().find_map(|e| {
                    e.name
                        .strip_prefix("tropmeta_")
                        .and_then(|n| n.strip_suffix(".json"))
                        .map(str::to_string)
                })
            });
        let mut names: HashMap<u32, (String, String)> = HashMap::new();
        if let Some(lang) = meta_lang {
            let file = format!("tropmeta_{lang}.json");
            match pkg.json(&file) {
                Ok(meta) => {
                    let m = meta.get("metadata");
                    pkg.title = m
                        .and_then(|m| m.get("titleMetadata"))
                        .and_then(|t| t.get("name"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    for t in m
                        .and_then(|m| m.get("trophyMetadata"))
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        if let Some(id) = id_of(t) {
                            let s = |k| t.get(k).and_then(Value::as_str).unwrap_or_default();
                            names.insert(id, (s("name").to_string(), s("detail").to_string()));
                        }
                    }
                }
                Err(e) => tracing::warn!("trophy package: {e}"),
            }
            pkg.language = lang;
        }

        for t in conf
            .get("trophies")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(id) = id_of(t) else {
                tracing::warn!("trophy without a usable id; skipped");
                continue;
            };
            let (name, description) = names.remove(&id).unwrap_or_default();
            pkg.trophies.push(Trophy {
                id,
                grade: Grade::from_code(t.get("grade").and_then(Value::as_str).unwrap_or("")),
                hidden: t.get("hidden").and_then(Value::as_bool).unwrap_or(false),
                has_reward: t.get("hasReward").and_then(Value::as_bool).unwrap_or(false),
                name,
                description,
                target: progressive(t)
                    .then(|| unsigned(t.get("unlockCondition")?.get("targetValue")?))
                    .flatten(),
                uds_stat_id: progressive(t)
                    .then(|| unsigned(t.get("unlockCondition")?.get("udsStatId")?))
                    .flatten(),
            });
        }
        Ok(pkg)
    }

    /// Names of every file in the package.
    pub fn entry_names(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.name.as_str())
    }

    /// Raw bytes of a file in the package, by exact name.
    pub fn file(&self, name: &str) -> Option<&[u8]> {
        let e = self.entries.iter().find(|e| e.name == name)?;
        self.bytes.get(e.offset..e.offset + e.len)
    }

    /// `tropNNNN.png` for trophy `id`.
    pub fn icon(&self, id: u32) -> Option<&[u8]> {
        self.file(&format!("trop{id:04}.png"))
    }

    /// The trophy set's own icon (`icon0_<lang>.png`), in the parsed
    /// language if present, else the first one.
    pub fn set_icon(&self) -> Option<&[u8]> {
        self.file(&format!("icon0_{}.png", self.language))
            .or_else(|| self.file(&format!("icon0_{}.png", self.default_language)))
            .or_else(|| {
                let e = self
                    .entries
                    .iter()
                    .find(|e| e.name.starts_with("icon0_") && e.name.ends_with(".png"))?;
                self.file(&e.name)
            })
    }

    fn json(&self, name: &str) -> Result<Value, TrophyError> {
        let bytes = self
            .file(name)
            .ok_or_else(|| TrophyError::Missing(name.to_string()))?;
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        serde_json::from_slice(bytes).map_err(|source| TrophyError::Json {
            name: name.to_string(),
            source,
        })
    }
}

fn progressive(t: &Value) -> bool {
    t.get("unlockCondition")
        .and_then(|c| c.get("progressive"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// A non-negative integer written as a JSON number or a decimal string.
fn unsigned(v: &Value) -> Option<u64> {
    match v {
        Value::String(s) => s.trim().parse().ok(),
        Value::Number(n) => n.as_u64(),
        _ => None,
    }
}

fn id_of(t: &Value) -> Option<u32> {
    match t.get("id")? {
        Value::String(s) => s.trim().parse().ok(),
        Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
        _ => None,
    }
}

/// Is `name` a `trophyNN.ucp` file name?
fn is_ucp_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower
        .strip_prefix("trophy")
        .and_then(|r| r.strip_suffix(".ucp"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

const UCP_DIRS: [&str; 2] = ["sce_sys/trophy2", "sce_sys/trophy"];

/// Read the first `trophyNN.ucp` of a game (directory or `.zar`), looking in
/// `sce_sys/trophy2/` then `sce_sys/trophy/`. `Ok(None)` if the game has none.
/// Read-only.
pub fn read_game_package(
    game_path: &Path,
    is_archive: bool,
) -> Result<Option<Vec<u8>>, TrophyError> {
    Ok(read_game_trophies(game_path, is_archive)?.map(|(_, bytes)| bytes))
}

/// The service label of a `trophyNN.ucp` name (`trophy00.ucp` → 0).
pub fn service_label(ucp_name: &str) -> Option<u32> {
    let lower = ucp_name.to_ascii_lowercase();
    lower
        .strip_prefix("trophy")?
        .strip_suffix(".ucp")?
        .parse()
        .ok()
}

/// Like [`read_game_package`], also returning the package's service label.
pub fn read_game_trophies(
    game_path: &Path,
    is_archive: bool,
) -> Result<Option<(u32, Vec<u8>)>, TrophyError> {
    if is_archive {
        let mut zar = ZArchive::open(game_path)?;
        for dir in UCP_DIRS {
            let names = match zar.read_dir(dir) {
                Ok(n) => n,
                Err(ZArchiveError::NotFound(_) | ZArchiveError::NotADirectory(_)) => continue,
                Err(e) => return Err(e.into()),
            };
            let mut ucps: Vec<String> = names
                .into_iter()
                .filter(|e| !e.is_dir && is_ucp_name(&e.name))
                .map(|e| e.name)
                .collect();
            ucps.sort();
            if let Some(name) = ucps.first() {
                let label = service_label(name).unwrap_or(0);
                return Ok(Some((
                    label,
                    zar.read_file_limited(&format!("{dir}/{name}"), MAX_UCP_BYTES)?,
                )));
            }
        }
        return Ok(None);
    }
    for dir in UCP_DIRS {
        let dir = game_path.join(dir);
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut ucps: Vec<_> = rd
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .filter(|e| is_ucp_name(&e.file_name().to_string_lossy()))
            .map(|e| e.path())
            .collect();
        ucps.sort();
        if let Some(path) = ucps.first() {
            let io = |source| TrophyError::Io {
                path: path.clone(),
                source,
            };
            let file = File::open(path).map_err(io)?;
            let len = file.metadata().map_err(io)?.len();
            if len > MAX_UCP_BYTES {
                return Err(TrophyError::Format(format!(
                    "{} is too large",
                    path.display()
                )));
            }
            let mut buf = Vec::with_capacity(len as usize);
            file.take(MAX_UCP_BYTES).read_to_end(&mut buf).map_err(io)?;
            let label = path
                .file_name()
                .and_then(|n| service_label(&n.to_string_lossy()))
                .unwrap_or(0);
            return Ok(Some((label, buf)));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ucp_names() {
        assert!(is_ucp_name("trophy00.ucp"));
        assert!(is_ucp_name("TROPHY12.UCP"));
        assert!(!is_ucp_name("trophy.ucp"));
        assert!(!is_ucp_name("uds00.ucp"));
        assert!(!is_ucp_name("trophyAB.ucp"));
    }
}

// Earned state ------------------------------------------------------------------

/// Ticks (µs since 0001-01-01 UTC) at the Unix epoch.
pub const UNIX_EPOCH_TICK: u64 = 62_135_596_800_000_000;
/// The emulator refuses unlock files larger than this; so do we.
pub const MAX_EARNED_BYTES: u64 = 1024 * 1024;

/// What the emulator has recorded for one title, user and service label.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Earned {
    pub unlocked: BTreeSet<u32>,
    /// Trophy id → unlock time in ticks (see [`UNIX_EPOCH_TICK`]).
    pub unlocked_at: BTreeMap<u32, u64>,
    /// UDS stat id → highest value seen.
    pub max_stats: BTreeMap<u64, u64>,
    /// Trophy id → progress the game reported.
    pub progress_values: BTreeMap<u32, u64>,
}

/// `<user_dir>/_Trophies/<TITLE_ID>/trophies_<userId>_<label>.json`. `None` if the
/// title id has characters the emulator rejects (anything but `[A-Za-z0-9_-]`).
pub fn earned_path(
    user_dir: &Path,
    title_id: &str,
    user_id: u32,
    label: u32,
) -> Option<std::path::PathBuf> {
    let ok = !title_id.is_empty()
        && title_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    ok.then(|| {
        user_dir
            .join("_Trophies")
            .join(title_id)
            .join(format!("trophies_{user_id}_{label}.json"))
    })
}

fn map_of<K: std::str::FromStr + Ord>(v: Option<&Value>) -> BTreeMap<K, u64> {
    v.and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.trim().parse().ok()?, unsigned(v)?)))
        .collect()
}

impl Earned {
    /// Parse an unlock file. A file without `unlockedTrophies` counts as empty,
    /// as it does for the emulator.
    pub fn parse(bytes: &[u8]) -> Result<Self, TrophyError> {
        let json: Value = serde_json::from_slice(bytes).map_err(|source| TrophyError::Json {
            name: "trophy unlock file".into(),
            source,
        })?;
        let Some(list) = json.get("unlockedTrophies").and_then(Value::as_array) else {
            return Ok(Self::default());
        };
        let unlocked: BTreeSet<u32> = list
            .iter()
            .filter_map(|v| v.as_u64().and_then(|n| u32::try_from(n).ok()))
            .collect();
        let mut unlocked_at: BTreeMap<u32, u64> = map_of(json.get("unlockedAt"));
        unlocked_at.retain(|id, _| unlocked.contains(id));
        Ok(Self {
            unlocked,
            unlocked_at,
            max_stats: map_of(json.get("maxStats")),
            progress_values: map_of(json.get("progressValues")),
        })
    }

    /// Read `path`; `Ok(None)` if it doesn't exist yet (nothing earned).
    pub fn load(path: &Path) -> Result<Option<Self>, TrophyError> {
        let io = |source| TrophyError::Io {
            path: path.to_path_buf(),
            source,
        };
        let file = match File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io(e)),
        };
        let mut buf = Vec::new();
        file.take(MAX_EARNED_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(io)?;
        if buf.len() as u64 > MAX_EARNED_BYTES {
            return Err(TrophyError::Format(format!(
                "{} is too large",
                path.display()
            )));
        }
        Self::parse(&buf).map(Some)
    }

    pub fn is_unlocked(&self, id: u32) -> bool {
        self.unlocked.contains(&id)
    }

    /// Unlock time as Unix seconds.
    pub fn unlocked_unix(&self, id: u32) -> Option<i64> {
        let tick = *self.unlocked_at.get(&id)?;
        i64::try_from(tick.checked_sub(UNIX_EPOCH_TICK)? / 1_000_000).ok()
    }

    /// Progress toward a progressive trophy, as the emulator computes it: the larger
    /// of its stat and reported progress, capped at the target; full when unlocked.
    pub fn progress(&self, trophy: &Trophy) -> Option<u64> {
        let target = trophy.target?;
        if self.is_unlocked(trophy.id) {
            return Some(target);
        }
        let stat = trophy
            .uds_stat_id
            .and_then(|s| self.max_stats.get(&s).copied());
        let reported = self.progress_values.get(&trophy.id).copied();
        let p = match (stat, reported) {
            (None, None) => return None,
            (a, b) => a.unwrap_or(0).max(b.unwrap_or(0)),
        };
        Some(p.min(target))
    }
}

/// Earned and total counts for a package, per grade and overall.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    pub earned: usize,
    pub total: usize,
    /// Indexed by [`Grade::index`]: platinum, gold, silver, bronze.
    pub earned_by_grade: [usize; 4],
    pub total_by_grade: [usize; 4],
}

impl Summary {
    pub fn of(pkg: &TrophyPackage, earned: Option<&Earned>) -> Self {
        Self::from_trophies(&pkg.trophies, earned)
    }

    pub fn from_trophies(trophies: &[Trophy], earned: Option<&Earned>) -> Self {
        let mut s = Self::default();
        for t in trophies {
            let got = earned.is_some_and(|e| e.is_unlocked(t.id));
            s.total += 1;
            s.earned += usize::from(got);
            if let Some(g) = t.grade.index() {
                s.total_by_grade[g] += 1;
                s.earned_by_grade[g] += usize::from(got);
            }
        }
        s
    }

    /// Completion the way the emulator shows it: points (gold 6, silver 2,
    /// bronze 1; platinum excluded), integer percent.
    pub fn percent(&self) -> u32 {
        let pts = |c: &[usize; 4]| c[1] * 6 + c[2] * 2 + c[3];
        (pts(&self.earned_by_grade) * 100)
            .checked_div(pts(&self.total_by_grade))
            .map_or(0, |p| p as u32)
    }
}
