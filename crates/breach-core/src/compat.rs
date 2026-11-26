//! Compatibility database from `https://kytyps5.github.io/data/compatibility.json`.
//! Owner: sub-agent B.
//!
//! Shape (Nov 2026): an object keyed by titleId:
//! `{"PPSA01341":{"status":"InGame","reports":1,"comment":"…","platforms":{"windows":{…}}}}`.
//! Status values seen: `InGame`, `MainMenu`, `Logo`, `DoesntBoot`.
//! Each platform object holds `status`, `reports`, `comment` and `version`
//! (the KytyPS5 build it was tested on).

use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

pub const URL: &str = "https://kytyps5.github.io/data/compatibility.json";

/// Refuse downloads larger than this (the real file is ~130 KB).
const MAX_DOWNLOAD: u64 = 32 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum CompatError {
    #[error("reading or writing {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid compatibility JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid compatibility database: {0}")]
    Format(String),
    #[error("downloading compatibility database: {0}")]
    Http(#[from] reqwest::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    InGame,
    MainMenu,
    Logo,
    DoesntBoot,
    /// No entry, or a status this version of Breach doesn't know.
    Unknown,
}

impl Status {
    /// UI label, e.g. "In game".
    pub fn label(self) -> &'static str {
        match self {
            Status::InGame => "In game",
            Status::MainMenu => "Main menu",
            Status::Logo => "Logo",
            Status::DoesntBoot => "Doesn't boot",
            Status::Unknown => "Unknown",
        }
    }

    /// Parse the database's status string (`InGame`, `MainMenu`, `Logo`,
    /// `DoesntBoot`); anything else is `Unknown`.
    pub fn from_db(s: &str) -> Status {
        match s {
            "InGame" => Status::InGame,
            "MainMenu" => Status::MainMenu,
            "Logo" => Status::Logo,
            "DoesntBoot" => Status::DoesntBoot,
            _ => Status::Unknown,
        }
    }
}

/// One platform's report inside an entry (`platforms.windows`, `platforms.linux`, …).
#[derive(Debug, Clone, PartialEq)]
pub struct PlatformReport {
    pub status: Status,
    pub reports: u32,
    pub comment: String,
    /// KytyPS5 build it was tested on, e.g. `v20261026`.
    pub version: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub status: Status,
    pub reports: u32,
    /// e.g. "1 report · status: in-game · tested on v20261026".
    pub comment: String,
    /// Per-platform reports keyed by platform name (`windows`, `linux`, …).
    pub platforms: BTreeMap<String, PlatformReport>,
}

#[derive(Debug, Clone, Default)]
pub struct CompatDb {
    pub entries: HashMap<String, Entry>,
}

fn str_field(obj: &serde_json::Map<String, Value>, key: &str) -> String {
    obj.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn reports_field(obj: &serde_json::Map<String, Value>) -> u32 {
    obj.get("reports")
        .and_then(Value::as_u64)
        .map(|n| u32::try_from(n).unwrap_or(u32::MAX))
        .unwrap_or(0)
}

fn status_field(obj: &serde_json::Map<String, Value>) -> Status {
    obj.get("status")
        .and_then(Value::as_str)
        .map_or(Status::Unknown, Status::from_db)
}

impl CompatDb {
    /// Parse the JSON. The top level must be an object; entries that are not
    /// objects are skipped with a warning, unknown fields are ignored and
    /// unknown statuses become [`Status::Unknown`].
    pub fn parse(json: &[u8]) -> Result<Self, CompatError> {
        let root: Value = serde_json::from_slice(json)?;
        let Value::Object(map) = root else {
            return Err(CompatError::Format("top level is not an object".into()));
        };
        let mut entries = HashMap::with_capacity(map.len());
        for (title_id, value) in map {
            let Value::Object(obj) = value else {
                tracing::warn!(%title_id, "compatibility entry is not an object; skipped");
                continue;
            };
            let platforms = obj
                .get("platforms")
                .and_then(Value::as_object)
                .map(|p| {
                    p.iter()
                        .filter_map(|(name, v)| {
                            let o = v.as_object()?;
                            Some((
                                name.clone(),
                                PlatformReport {
                                    status: status_field(o),
                                    reports: reports_field(o),
                                    comment: str_field(o, "comment"),
                                    version: str_field(o, "version"),
                                },
                            ))
                        })
                        .collect()
                })
                .unwrap_or_default();
            entries.insert(
                title_id.trim().to_ascii_uppercase(),
                Entry {
                    status: status_field(&obj),
                    reports: reports_field(&obj),
                    comment: str_field(&obj, "comment"),
                    platforms,
                },
            );
        }
        Ok(CompatDb { entries })
    }

    pub fn get(&self, title_id: &str) -> Option<&Entry> {
        self.entries.get(title_id).or_else(|| {
            let norm = title_id.trim().to_ascii_uppercase();
            self.entries.get(&norm)
        })
    }

    /// `Status::Unknown` when the title has no entry.
    pub fn status(&self, title_id: &str) -> Status {
        self.get(title_id).map_or(Status::Unknown, |e| e.status)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// `<data_dir>/compatibility.json`.
pub fn cache_path(data_dir: &Path) -> PathBuf {
    data_dir.join("compatibility.json")
}

/// Load the cached copy. A missing cache gives an empty database.
pub fn load_cached(data_dir: &Path) -> Result<CompatDb, CompatError> {
    let path = cache_path(data_dir);
    match std::fs::read(&path) {
        Ok(bytes) => CompatDb::parse(&bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(CompatDb::default()),
        Err(source) => Err(CompatError::Io { path, source }),
    }
}

/// Download, validate, write the cache, and return the fresh database. Blocking.
pub fn refresh(data_dir: &Path) -> Result<CompatDb, CompatError> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("breach/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(30))
        .build()?;
    let resp = client.get(URL).send()?.error_for_status()?;
    if resp.content_length().is_some_and(|n| n > MAX_DOWNLOAD) {
        return Err(CompatError::Format("download is implausibly large".into()));
    }
    let bytes = resp.bytes()?;
    if bytes.len() as u64 > MAX_DOWNLOAD {
        return Err(CompatError::Format("download is implausibly large".into()));
    }
    store(data_dir, &bytes)
}

/// Validate `json` and, only if it parses, write it to the cache atomically
/// (temp file in the same directory, then rename). Creates `data_dir`.
pub fn store(data_dir: &Path, json: &[u8]) -> Result<CompatDb, CompatError> {
    let db = CompatDb::parse(json)?;
    let io = |path: &Path| {
        let path = path.to_path_buf();
        move |source| CompatError::Io { path, source }
    };
    std::fs::create_dir_all(data_dir).map_err(io(data_dir))?;
    let dest = cache_path(data_dir);
    let tmp = data_dir.join(format!(".compatibility.json.{}.tmp", std::process::id()));
    let write = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(json)?;
        f.sync_all()?;
        Ok(())
    };
    if let Err(e) = write() {
        let _ = std::fs::remove_file(&tmp);
        return Err(io(&tmp)(e));
    }
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(io(&dest)(e));
    }
    Ok(db)
}
