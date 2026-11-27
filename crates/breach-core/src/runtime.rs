//! KytyPS5 runtime manager: download, verify, install, detect.
//!
//! Layout: `<root>/runtime/<tag>/…` per installed release, plus `<root>/runtime/current`
//! naming the active tag. `root` is normally `paths::data_dir()`.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

pub const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/KytyPS5/KytyPS5/releases/latest";

#[derive(Debug, thiserror::Error)]
pub enum RuntimeError {
    #[error("network error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("invalid GitHub API response: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("the release has no asset for this platform ({0})")]
    NoAssetForPlatform(&'static str),
    #[error(
        "GitHub published no SHA-256 digest for {0}; refusing to install an unverified download"
    )]
    MissingDigest(String),
    #[error("SHA-256 mismatch for {asset}: expected {expected}, got {actual}")]
    DigestMismatch {
        asset: String,
        expected: String,
        actual: String,
    },
    #[error("unpacking {0}: {1}")]
    Unpack(String, String),
    #[error("kyty_emulator not found in {0}")]
    EmulatorNotFound(PathBuf),
    #[error("unsafe release tag {0:?}")]
    InvalidTag(String),
    #[error("runtime {0} is not installed")]
    NotInstalled(String),
}

/// One downloadable asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Lowercase hex, from GitHub's `digest: "sha256:…"`.
    pub sha256: Option<String>,
}

/// The latest release, with the asset for this platform already picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// e.g. `KytyPS5-2026-11-25-3057d08`.
    pub tag: String,
    pub published_at: String,
    pub asset: Asset,
}

/// Parsed from `Release, clang-lld, ver = 0.3.0, git = 3057d08, date = …`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeVersion {
    pub ver: String,
    pub git: String,
    pub date: Option<String>,
    /// The whole line, for display/debug.
    pub raw: String,
}

/// The active installed runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub tag: String,
    /// `<root>/runtime/<tag>`.
    pub dir: PathBuf,
    /// `None` if running `kyty_emulator` failed or printed no version line.
    pub version: Option<RuntimeVersion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Downloading,
    Verifying,
    Unpacking,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub stage: Stage,
    pub done: u64,
    pub total: Option<u64>,
}

/// A desktop platform KytyPS5 publishes builds for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Windows,
    MacOs,
}

impl Platform {
    /// The platform Breach was built for, if KytyPS5 supports it.
    pub fn current() -> Option<Platform> {
        if cfg!(target_os = "linux") {
            Some(Platform::Linux)
        } else if cfg!(target_os = "windows") {
            Some(Platform::Windows)
        } else if cfg!(target_os = "macos") {
            Some(Platform::MacOs)
        } else {
            None
        }
    }

    /// Release asset name suffix, e.g. `-Linux-x86_64.tar.gz`.
    pub fn asset_suffix(self) -> &'static str {
        match self {
            Platform::Linux => "-Linux-x86_64.tar.gz",
            Platform::Windows => "-Windows-x64.zip",
            Platform::MacOs => "-macOS-x86_64.zip",
        }
    }

    /// File name of the emulator binary.
    pub fn emulator_file_name(self) -> &'static str {
        match self {
            Platform::Windows => "kyty_emulator.exe",
            Platform::Linux | Platform::MacOs => "kyty_emulator",
        }
    }
}

/// How deep below `<root>/runtime/<tag>/` [`emulator_path`] looks.
/// macOS: `KytyPS5.app/Contents/MacOS/kyty_emulator` is depth 4.
const SEARCH_DEPTH: usize = 5;
/// Report download progress at most this often (bytes).
const PROGRESS_STEP: u64 = 256 * 1024;

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

fn io_err(path: &Path) -> impl FnOnce(io::Error) -> RuntimeError + '_ {
    move |source| RuntimeError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// `sha256:<64 hex>` → lowercase hex; anything else → `None`.
fn parse_digest(digest: Option<&str>) -> Option<String> {
    let hex = digest?.trim().strip_prefix("sha256:")?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| hex.to_ascii_lowercase())
}

/// Parse a GitHub "latest release" JSON body and pick this platform's asset.
pub fn parse_release(json: &str) -> Result<Release, RuntimeError> {
    match Platform::current() {
        Some(platform) => parse_release_for(json, platform),
        None => Err(RuntimeError::NoAssetForPlatform(std::env::consts::OS)),
    }
}

/// [`parse_release`] for an explicit platform.
pub fn parse_release_for(json: &str, platform: Platform) -> Result<Release, RuntimeError> {
    let release: GhRelease = serde_json::from_str(json)?;
    let suffix = platform.asset_suffix();
    let asset = release
        .assets
        .into_iter()
        .find(|a| a.name.ends_with(suffix))
        .ok_or(RuntimeError::NoAssetForPlatform(suffix))?;
    Ok(Release {
        tag: release.tag_name,
        published_at: release.published_at.unwrap_or_default(),
        asset: Asset {
            sha256: parse_digest(asset.digest.as_deref()),
            name: asset.name,
            url: asset.browser_download_url,
            size: asset.size,
        },
    })
}

fn http_client() -> Result<reqwest::blocking::Client, RuntimeError> {
    Ok(reqwest::blocking::Client::builder()
        .user_agent(concat!("breach/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        // The blocking body reader applies this per read, so a stalled download
        // fails instead of hanging, while a slow but steady one keeps going.
        .timeout(Duration::from_secs(60))
        .build()?)
}

/// Ask GitHub for the latest release. Blocking.
pub fn latest_release() -> Result<Release, RuntimeError> {
    let body = http_client()?
        .get(LATEST_RELEASE_URL)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .timeout(Duration::from_secs(30))
        .send()?
        .error_for_status()?
        .text()?;
    parse_release(&body)
}

/// A release tag must be one plain path component.
fn check_tag(tag: &str) -> Result<(), RuntimeError> {
    let ok = !tag.is_empty()
        && tag.len() <= 128
        && !tag.starts_with('.')
        && !tag.ends_with(".partial")
        && tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'));
    if ok {
        Ok(())
    } else {
        Err(RuntimeError::InvalidTag(tag.to_owned()))
    }
}

fn runtime_dir(root: &Path) -> PathBuf {
    root.join("runtime")
}

/// Download, verify, unpack to `<root>/runtime/<tag>/` and switch `current`.
/// Keeps the previous version. Blocking; `progress` is called on this thread.
///
/// Fails with [`RuntimeError::MissingDigest`] before downloading anything if
/// GitHub published no SHA-256 for the asset.
pub fn install(
    root: &Path,
    release: &Release,
    progress: &mut dyn FnMut(Progress),
) -> Result<Installed, RuntimeError> {
    check_tag(&release.tag)?;
    if release.asset.sha256.is_none() {
        return Err(RuntimeError::MissingDigest(release.asset.name.clone()));
    }
    let response = http_client()?
        .get(&release.asset.url)
        .send()?
        .error_for_status()?;
    let total = response
        .content_length()
        .or((release.asset.size > 0).then_some(release.asset.size));
    install_from_reader(root, release, response, total, progress)
}

/// [`install`] with the download already open as `reader` (for tests and
/// offline installs). Same verification, unpacking and `current` switch.
pub fn install_from_reader(
    root: &Path,
    release: &Release,
    mut reader: impl Read,
    total: Option<u64>,
    progress: &mut dyn FnMut(Progress),
) -> Result<Installed, RuntimeError> {
    check_tag(&release.tag)?;
    let asset = &release.asset;
    let Some(expected) = asset.sha256.as_deref() else {
        return Err(RuntimeError::MissingDigest(asset.name.clone()));
    };
    let kind = ArchiveKind::from_name(&asset.name)
        .ok_or_else(|| RuntimeError::Unpack(asset.name.clone(), "unknown archive type".into()))?;

    let runtime = runtime_dir(root);
    let download_dir = runtime.join(".download");
    fs::create_dir_all(&download_dir).map_err(io_err(&download_dir))?;
    let file_name = Path::new(&asset.name)
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| "download".into());
    let mut part_name = file_name;
    part_name.push(".part");
    let part = download_dir.join(part_name);

    // Download + hash.
    let result = (|| {
        let actual = download_to(&mut reader, &part, total, progress)?;
        progress(Progress {
            stage: Stage::Verifying,
            done: 0,
            total: None,
        });
        if actual != expected {
            return Err(RuntimeError::DigestMismatch {
                asset: asset.name.clone(),
                expected: expected.to_owned(),
                actual,
            });
        }
        let partial = runtime.join(format!("{}.partial", release.tag));
        if partial.exists() {
            fs::remove_dir_all(&partial).map_err(io_err(&partial))?;
        }
        fs::create_dir_all(&partial).map_err(io_err(&partial))?;
        let unpacked = match kind {
            ArchiveKind::TarGz => unpack_tar_gz(&part, &partial, progress),
            ArchiveKind::Zip => unpack_zip(&part, &partial, progress),
        };
        if let Err(e) = unpacked {
            let _ = fs::remove_dir_all(&partial);
            return Err(e);
        }
        Ok(partial)
    })();
    let _ = fs::remove_file(&part);
    let partial = result?;

    let dir = runtime.join(&release.tag);
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(io_err(&dir))?;
    }
    fs::rename(&partial, &dir).map_err(io_err(&dir))?;
    let mut installed = Installed {
        tag: release.tag.clone(),
        dir,
        version: None,
    };
    if let Err(e) = emulator_path(&installed) {
        let _ = fs::remove_dir_all(&installed.dir);
        return Err(e);
    }
    write_current(root, &release.tag)?;
    installed.version = detect_version(&installed);
    progress(Progress {
        stage: Stage::Done,
        done: total.unwrap_or(0),
        total,
    });
    Ok(installed)
}

/// Stream `reader` into `path`, returning the lowercase hex SHA-256.
fn download_to(
    reader: &mut dyn Read,
    path: &Path,
    total: Option<u64>,
    progress: &mut dyn FnMut(Progress),
) -> Result<String, RuntimeError> {
    let mut file = File::create(path).map_err(io_err(path))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = 0u64;
    let mut last = 0u64;
    progress(Progress {
        stage: Stage::Downloading,
        done: 0,
        total,
    });
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(io_err(path)(e)),
        };
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(io_err(path))?;
        done += n as u64;
        if done - last >= PROGRESS_STEP {
            last = done;
            progress(Progress {
                stage: Stage::Downloading,
                done,
                total,
            });
        }
    }
    file.flush().map_err(io_err(path))?;
    progress(Progress {
        stage: Stage::Downloading,
        done,
        total,
    });
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

#[derive(Clone, Copy)]
enum ArchiveKind {
    TarGz,
    Zip,
}

impl ArchiveKind {
    fn from_name(name: &str) -> Option<ArchiveKind> {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
            Some(ArchiveKind::TarGz)
        } else if lower.ends_with(".zip") {
            Some(ArchiveKind::Zip)
        } else {
            None
        }
    }
}

/// A relative path with only normal components (`.` allowed). Rejects `..`,
/// absolute paths and drive prefixes.
fn safe_relative(path: &Path) -> bool {
    path.components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// A symlink target that can only point at or below the link's own directory:
/// relative, no `..`. Chains of such links can never leave the tree.
fn safe_link_target(target: &Path) -> bool {
    !target.as_os_str().is_empty() && safe_relative(target)
}

fn unpack_tar_gz(
    archive: &Path,
    dest: &Path,
    progress: &mut dyn FnMut(Progress),
) -> Result<(), RuntimeError> {
    let name = archive.display().to_string();
    let bad = |msg: String| RuntimeError::Unpack(name.clone(), msg);
    let file = File::open(archive).map_err(io_err(archive))?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(io::BufReader::new(file)));
    tar.set_preserve_permissions(false);
    tar.set_overwrite(true);
    let mut count = 0u64;
    for entry in tar.entries().map_err(|e| bad(e.to_string()))? {
        let mut entry = entry.map_err(|e| bad(e.to_string()))?;
        let path = entry.path().map_err(|e| bad(e.to_string()))?.into_owned();
        if !safe_relative(&path) {
            return Err(bad(format!("unsafe path {}", path.display())));
        }
        let kind = entry.header().entry_type();
        if kind.is_symlink() || kind.is_hard_link() {
            let target = entry
                .link_name()
                .map_err(|e| bad(e.to_string()))?
                .map(|t| t.into_owned())
                .unwrap_or_default();
            if !safe_link_target(&target) {
                return Err(bad(format!(
                    "unsafe link {} -> {}",
                    path.display(),
                    target.display()
                )));
            }
        } else if !(kind.is_file() || kind.is_dir() || kind.is_contiguous()) {
            // Devices, FIFOs, PAX/GNU metadata handled by `tar` itself: skip the rest.
            if !(kind.is_pax_global_extensions()
                || kind.is_pax_local_extensions()
                || kind.is_gnu_longname()
                || kind.is_gnu_longlink())
            {
                tracing::warn!("skipping special archive entry {}", path.display());
            }
            continue;
        }
        let unpacked = entry.unpack_in(dest).map_err(|e| bad(e.to_string()))?;
        if !unpacked {
            return Err(bad(format!(
                "entry escapes the install dir: {}",
                path.display()
            )));
        }
        count += 1;
        progress(Progress {
            stage: Stage::Unpacking,
            done: count,
            total: None,
        });
    }
    Ok(())
}

fn unpack_zip(
    archive: &Path,
    dest: &Path,
    progress: &mut dyn FnMut(Progress),
) -> Result<(), RuntimeError> {
    let name = archive.display().to_string();
    let bad = |msg: String| RuntimeError::Unpack(name.clone(), msg);
    let file = File::open(archive).map_err(io_err(archive))?;
    let mut zip = zip::ZipArchive::new(io::BufReader::new(file)).map_err(|e| bad(e.to_string()))?;
    let total = zip.len() as u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| bad(e.to_string()))?;
        let raw_name = entry.name().map(|n| n.into_owned()).unwrap_or_default();
        let rel = match entry.enclosed_name() {
            Some(rel) if safe_relative(&rel) => rel,
            _ => return Err(bad(format!("unsafe path {raw_name}"))),
        };
        let out = dest.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&out).map_err(io_err(&out))?;
        } else {
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent).map_err(io_err(parent))?;
            }
            if entry.is_symlink() {
                let mut target = String::new();
                entry
                    .read_to_string(&mut target)
                    .map_err(|e| bad(e.to_string()))?;
                let target = PathBuf::from(target);
                if !safe_link_target(&target) {
                    return Err(bad(format!(
                        "unsafe link {raw_name} -> {}",
                        target.display()
                    )));
                }
                make_symlink(&target, &out)?;
            } else {
                let mut f = File::create(&out).map_err(io_err(&out))?;
                io::copy(&mut entry, &mut f).map_err(io_err(&out))?;
                #[cfg(unix)]
                if let Some(mode) = entry.unix_mode() {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(&out, fs::Permissions::from_mode(mode & 0o777))
                        .map_err(io_err(&out))?;
                }
            }
        }
        progress(Progress {
            stage: Stage::Unpacking,
            done: i as u64 + 1,
            total: Some(total),
        });
    }
    Ok(())
}

#[cfg(unix)]
fn make_symlink(target: &Path, link: &Path) -> Result<(), RuntimeError> {
    if fs::symlink_metadata(link).is_ok() {
        fs::remove_file(link).map_err(io_err(link))?;
    }
    std::os::unix::fs::symlink(target, link).map_err(io_err(link))
}

#[cfg(not(unix))]
fn make_symlink(target: &Path, link: &Path) -> Result<(), RuntimeError> {
    // Only the macOS bundle's Qt frameworks use links; Breach never runs those.
    tracing::debug!(
        "skipping symlink {} -> {}",
        link.display(),
        target.display()
    );
    Ok(())
}

fn write_current(root: &Path, tag: &str) -> Result<(), RuntimeError> {
    let runtime = runtime_dir(root);
    fs::create_dir_all(&runtime).map_err(io_err(&runtime))?;
    let tmp = runtime.join("current.tmp");
    let current = runtime.join("current");
    let write = || -> io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(tag.as_bytes())?;
        f.write_all(b"\n")?;
        f.sync_all()
    };
    write().map_err(io_err(&tmp))?;
    fs::rename(&tmp, &current).map_err(io_err(&current))
}

/// Tags of every installed runtime under `<root>/runtime/`, sorted (oldest
/// first for KytyPS5's date-based tags).
pub fn installed_tags(root: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(runtime_dir(root)) else {
        return Vec::new();
    };
    let mut tags: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| check_tag(name).is_ok())
        .collect();
    tags.sort();
    tags
}

/// [`installed_tags`], newest install first: by folder creation time, or
/// modification time where the filesystem doesn't record creation. Ties (and
/// folders whose times can't be read) fall back to the tag, newest first.
pub fn installed_tags_newest_first(root: &Path) -> Vec<String> {
    let dir = runtime_dir(root);
    let mut tags: Vec<(Option<std::time::SystemTime>, String)> = installed_tags(root)
        .into_iter()
        .map(|tag| {
            let time = fs::metadata(dir.join(&tag))
                .ok()
                .and_then(|m| m.created().or_else(|_| m.modified()).ok());
            (time, tag)
        })
        .collect();
    tags.sort_by(|a, b| b.cmp(a));
    tags.into_iter().map(|(_, tag)| tag).collect()
}

/// Make `tag` (already installed) the active runtime, e.g. to roll back.
pub fn set_current(root: &Path, tag: &str) -> Result<(), RuntimeError> {
    check_tag(tag)?;
    if !runtime_dir(root).join(tag).is_dir() {
        return Err(RuntimeError::NotInstalled(tag.to_owned()));
    }
    write_current(root, tag)
}

/// The tag in `<root>/runtime/current`, if any (no other checks).
pub fn current_tag(root: &Path) -> Result<Option<String>, RuntimeError> {
    let path = runtime_dir(root).join("current");
    match fs::read_to_string(&path) {
        Ok(text) => {
            let tag = text.trim();
            if tag.is_empty() {
                Ok(None)
            } else {
                check_tag(tag)?;
                Ok(Some(tag.to_owned()))
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io_err(&path)(e)),
    }
}

/// The active runtime, or `None` if nothing is installed. Runs `kyty_emulator`
/// once to read its version (blocking, up to ~5 s: call it off the UI thread).
pub fn installed(root: &Path) -> Result<Option<Installed>, RuntimeError> {
    let Some(tag) = current_tag(root)? else {
        return Ok(None);
    };
    let dir = runtime_dir(root).join(&tag);
    if !dir.is_dir() {
        tracing::warn!("runtime/current names {tag}, which is not installed");
        return Ok(None);
    }
    let mut installed = Installed {
        tag,
        dir,
        version: None,
    };
    emulator_path(&installed)?;
    installed.version = detect_version(&installed);
    Ok(Some(installed))
}

/// Run the emulator with no arguments and parse its version line.
/// Any failure is logged and gives `None`.
pub fn detect_version(installed: &Installed) -> Option<RuntimeVersion> {
    let exe = emulator_path(installed).ok()?;
    let cmd = crate::launch::emulator_command(&exe);
    match crate::launch::run_with_timeout(cmd, crate::launch::PROBE_TIMEOUT) {
        Ok(output) => {
            let version = parse_version(&output);
            if version.is_none() {
                tracing::warn!("no version line in {} output: {output:?}", exe.display());
            }
            version
        }
        Err(e) => {
            tracing::warn!("running {}: {e}", exe.display());
            None
        }
    }
}

/// Path to `kyty_emulator` inside an installed runtime (per platform).
pub fn emulator_path(installed: &Installed) -> Result<PathBuf, RuntimeError> {
    let platform =
        Platform::current().ok_or_else(|| RuntimeError::EmulatorNotFound(installed.dir.clone()))?;
    find_emulator(&installed.dir, platform)
        .ok_or_else(|| RuntimeError::EmulatorNotFound(installed.dir.clone()))
}

/// Search `dir` (bounded depth) for the emulator binary of `platform`.
/// The shallowest match wins (ties: alphabetical). On macOS the release has
/// both `kyty_emulator` at the top level (with `libMoltenVK.dylib` beside it)
/// and one inside `KytyPS5.app/Contents/MacOS/`; the top-level one wins and
/// the bundle is the fallback. Archives are unpacked as-is (not flattened).
pub fn find_emulator(dir: &Path, platform: Platform) -> Option<PathBuf> {
    let want = platform.emulator_file_name();
    walkdir::WalkDir::new(dir)
        .min_depth(1)
        .max_depth(SEARCH_DEPTH)
        .sort_by_file_name()
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .filter(|e| {
            let name = e.file_name().to_string_lossy();
            if platform == Platform::Windows {
                name.eq_ignore_ascii_case(want)
            } else {
                name == want
            }
        })
        .min_by_key(|e| e.depth())
        .map(|e| e.into_path())
}

/// Parse the `ver = …, git = …` line out of `kyty_emulator`'s output.
///
/// Tolerant of field order, spacing, extra fields and surrounding output; the
/// first line with both `ver` and `git` wins.
pub fn parse_version(output: &str) -> Option<RuntimeVersion> {
    output.lines().find_map(parse_version_line)
}

fn parse_version_line(line: &str) -> Option<RuntimeVersion> {
    let (mut ver, mut git, mut date) = (None, None, None::<String>);
    let mut in_date = false;
    for part in line.split(',') {
        match part.split_once('=') {
            Some((key, value)) => {
                in_date = false;
                let key = key
                    .split_whitespace()
                    .last()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let value = value.trim();
                if value.is_empty() {
                    continue;
                }
                match key.as_str() {
                    "ver" | "version" => ver = Some(value.to_owned()),
                    "git" => git = Some(value.to_owned()),
                    "date" => {
                        date = Some(value.to_owned());
                        in_date = true;
                    }
                    _ => {}
                }
            }
            // `date = Nov 25, 2026`: a comma inside the date.
            None if in_date => {
                if let Some(d) = date.as_mut() {
                    d.push_str(", ");
                    d.push_str(part.trim());
                }
            }
            None => {}
        }
    }
    Some(RuntimeVersion {
        ver: ver?,
        git: git?,
        date,
        raw: line.trim().to_owned(),
    })
}

/// Per-runtime data folders KytyPS5 creates in its working directory.
pub const USER_DATA_DIRS: [&str; 5] = [
    "_SaveData",
    "_Trophies",
    "_PipelineCache",
    "_TempData",
    "_DownloadData",
];

/// The emulator's working directory under `root` (the data dir): saves, trophies
/// and caches live here so they survive runtime updates.
pub fn user_dir(root: &Path) -> PathBuf {
    root.join("emulator")
}

/// Move [`USER_DATA_DIRS`] that an older Breach left in `runtime_dir` into
/// `user_dir`, unless `user_dir` already has one of that name. Returns the names
/// moved. Only touches Breach's own data directory.
pub fn migrate_user_data(runtime_dir: &Path, user_dir: &Path) -> std::io::Result<Vec<String>> {
    let mut moved = Vec::new();
    for name in USER_DATA_DIRS {
        let from = runtime_dir.join(name);
        let to = user_dir.join(name);
        if !from.is_dir() || to.exists() {
            continue;
        }
        std::fs::create_dir_all(user_dir)?;
        std::fs::rename(&from, &to)?;
        moved.push(name.to_owned());
    }
    Ok(moved)
}
