use std::io::{Cursor, Write};
use std::path::Path;

use breach_core::runtime::{
    self, Asset, Platform, Progress, Release, RuntimeError, Stage, find_emulator,
    parse_release_for, parse_version,
};
use sha2::{Digest, Sha256};

const RELEASE_JSON: &str = include_str!("fixtures/runtime/github_release_latest.json");
const RELEASE_NO_DIGEST_JSON: &str = include_str!("fixtures/runtime/github_release_no_digest.json");
const NOARGS_OUTPUT: &str = include_str!("fixtures/runtime/kyty_emulator_noargs.txt");

const TAG: &str = "KytyPS5-2026-11-25-3057d08";

#[test]
fn parses_release_for_every_platform() {
    let linux = parse_release_for(RELEASE_JSON, Platform::Linux).unwrap();
    assert_eq!(linux.tag, TAG);
    assert_eq!(linux.published_at, "2026-11-25T02:00:50Z");
    assert_eq!(
        linux.asset,
        Asset {
            name: format!("{TAG}-Linux-x86_64.tar.gz"),
            url: format!(
                "https://github.com/KytyPS5/KytyPS5/releases/download/{TAG}/{TAG}-Linux-x86_64.tar.gz"
            ),
            size: 42995173,
            sha256: Some("09ac78f14013cc71d8b728f3b2393972100f9687c9b7149038cad6772d89aa40".into()),
        }
    );

    let windows = parse_release_for(RELEASE_JSON, Platform::Windows).unwrap();
    assert_eq!(windows.asset.name, format!("{TAG}-Windows-x64.zip"));
    assert_eq!(
        windows.asset.sha256.as_deref(),
        Some("886073cc088ff063872f70af2901c9cbaf6a2c2a5071e1d95a5a9e1f7c5d1fb1")
    );

    let mac = parse_release_for(RELEASE_JSON, Platform::MacOs).unwrap();
    assert_eq!(mac.asset.name, format!("{TAG}-macOS-x86_64.zip"));
    assert_eq!(mac.asset.size, 57239633);
    assert_eq!(
        mac.asset.sha256.as_deref(),
        Some("9c29f2cd4b4d1cf3df0d4542ae1af751229d03f2f6fe3d0394fabcc58d76a926")
    );
}

#[test]
fn parse_release_picks_current_platform() {
    if Platform::current().is_some() {
        let r = runtime::parse_release(RELEASE_JSON).unwrap();
        assert!(
            r.asset
                .name
                .ends_with(Platform::current().unwrap().asset_suffix())
        );
    }
}

#[test]
fn missing_digest_is_none() {
    for p in [Platform::Linux, Platform::Windows, Platform::MacOs] {
        let r = parse_release_for(RELEASE_NO_DIGEST_JSON, p).unwrap();
        assert_eq!(r.asset.sha256, None);
    }
}

#[test]
fn non_sha256_or_malformed_digest_is_none() {
    for digest in ["\"md5:abcdef\"", "\"sha256:xyz\"", "null", "\"\""] {
        let json = format!(
            r#"{{"tag_name":"t","assets":[{{"name":"a-Linux-x86_64.tar.gz","browser_download_url":"u","size":1,"digest":{digest}}}]}}"#
        );
        let r = parse_release_for(&json, Platform::Linux).unwrap();
        assert_eq!(r.asset.sha256, None, "{digest}");
    }
    // Upper case is normalized.
    let json = format!(
        r#"{{"tag_name":"t","assets":[{{"name":"a-Linux-x86_64.tar.gz","browser_download_url":"u","size":1,"digest":"sha256:{}"}}]}}"#,
        "AB".repeat(32)
    );
    let r = parse_release_for(&json, Platform::Linux).unwrap();
    assert_eq!(r.asset.sha256, Some("ab".repeat(32)));
}

#[test]
fn no_asset_and_bad_json() {
    let json = r#"{"tag_name":"t","assets":[{"name":"x-FreeBSD.tar.gz","browser_download_url":"u","size":1}]}"#;
    assert!(matches!(
        parse_release_for(json, Platform::Linux),
        Err(RuntimeError::NoAssetForPlatform(_))
    ));
    assert!(matches!(
        parse_release_for("{not json", Platform::Linux),
        Err(RuntimeError::Json(_))
    ));
}

#[test]
fn install_refuses_missing_digest_without_network() {
    let dir = tempfile::tempdir().unwrap();
    let release = parse_release_for(RELEASE_NO_DIGEST_JSON, Platform::Linux).unwrap();
    let err = runtime::install(dir.path(), &release, &mut |_| {}).unwrap_err();
    assert!(matches!(err, RuntimeError::MissingDigest(_)), "{err}");
    let err =
        runtime::install_from_reader(dir.path(), &release, Cursor::new(b"x"), None, &mut |_| {})
            .unwrap_err();
    assert!(matches!(err, RuntimeError::MissingDigest(_)), "{err}");
    assert!(!dir.path().join("runtime/current").exists());
}

#[test]
fn parse_version_real_output() {
    let v = parse_version(NOARGS_OUTPUT).unwrap();
    assert_eq!(v.ver, "0.3.0");
    assert_eq!(v.git, "3057d08");
    assert_eq!(v.date.as_deref(), Some("Nov 25 2026"));
    assert_eq!(
        v.raw,
        "Release, clang-lld, ver = 0.3.0, git = 3057d08, date = Nov 25 2026"
    );
}

#[test]
fn parse_version_tolerant() {
    let v = parse_version("noise\n[info]   Debug,gcc,git=abc1234,ver=0.4.1-rc1, extra = 5\nmore")
        .unwrap();
    assert_eq!(
        (v.ver.as_str(), v.git.as_str(), v.date),
        ("0.4.1-rc1", "abc1234", None)
    );

    let v = parse_version("Release, clang, ver = 1.0, git = deadbee, date = Nov 25, 2026").unwrap();
    assert_eq!(v.date.as_deref(), Some("Nov 25, 2026"));

    assert_eq!(parse_version(""), None);
    assert_eq!(parse_version("kyty_emulator --game <dir> [options]"), None);
    assert_eq!(parse_version("ver = 1.0 only"), None);
}

// ---- install from local archives (no network) ----

const FAKE_EMULATOR: &[u8] =
    b"#!/bin/sh\necho 'Release, clang-lld, ver = 9.9.9, git = feedbee, date = Nov 26 2026'\n";

fn release_for(name: &str, tag: &str, data: &[u8]) -> Release {
    let sha: String = Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Release {
        tag: tag.into(),
        published_at: String::new(),
        asset: Asset {
            name: name.into(),
            url: "file:///nowhere".into(),
            size: data.len() as u64,
            sha256: Some(sha),
        },
    }
}

fn tar_gz(entries: &[(&str, &[u8], u32)]) -> Vec<u8> {
    let enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut b = tar::Builder::new(enc);
    for (path, data, mode) in entries {
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(*mode);
        h.set_entry_type(tar::EntryType::Regular);
        b.append_data(&mut h, path, *data).unwrap();
    }
    b.into_inner().unwrap().finish().unwrap()
}

fn emulator_name() -> &'static str {
    Platform::current().unwrap().emulator_file_name()
}

#[test]
fn install_tar_gz_keeps_layout_and_switches_current() {
    let root = tempfile::tempdir().unwrap();
    // Same shape as the real Linux tarball: `./`-prefixed, no top-level folder.
    let exe_path = format!("./{}", emulator_name());
    let data = tar_gz(&[
        (&exe_path, FAKE_EMULATOR, 0o755),
        ("./lib/libQt6Core.so.6", b"lib", 0o644),
        ("./assets/sounds/trophy-unlock.wav", b"wav", 0o644),
    ]);
    let release = release_for("KytyPS5-a-Linux-x86_64.tar.gz", "KytyPS5-a", &data);
    let mut seen: Vec<Progress> = Vec::new();
    let installed = runtime::install_from_reader(
        root.path(),
        &release,
        Cursor::new(&data),
        Some(data.len() as u64),
        &mut |p| seen.push(p),
    )
    .unwrap();

    let dir = root.path().join("runtime/KytyPS5-a");
    assert_eq!(installed.dir, dir);
    assert_eq!(installed.tag, "KytyPS5-a");
    assert_eq!(
        runtime::emulator_path(&installed).unwrap(),
        dir.join(emulator_name())
    );
    assert!(dir.join("lib/libQt6Core.so.6").is_file());
    assert_eq!(
        std::fs::read_to_string(root.path().join("runtime/current"))
            .unwrap()
            .trim(),
        "KytyPS5-a"
    );
    assert!(!root.path().join("runtime/KytyPS5-a.partial").exists());
    // The temp download is gone.
    let leftovers: Vec<_> = std::fs::read_dir(root.path().join("runtime/.download"))
        .unwrap()
        .collect();
    assert!(leftovers.is_empty());

    assert_eq!(seen.first().map(|p| p.stage), Some(Stage::Downloading));
    assert!(seen.iter().any(|p| p.stage == Stage::Verifying));
    assert!(seen.iter().any(|p| p.stage == Stage::Unpacking));
    assert_eq!(seen.last().map(|p| p.stage), Some(Stage::Done));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.join(emulator_name()))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111, "exec bit kept: {mode:o}");
        // The fake emulator is a shell script, so version detection works.
        assert_eq!(
            installed.version.as_ref().map(|v| v.ver.as_str()),
            Some("9.9.9")
        );
        let again = runtime::installed(root.path()).unwrap().unwrap();
        assert_eq!(again.version.map(|v| v.git), Some("feedbee".into()));
    }
}

#[test]
fn install_zip_keeps_previous_version_and_rollback() {
    let root = tempfile::tempdir().unwrap();
    let tar = tar_gz(&[(&format!("./{}", emulator_name()), FAKE_EMULATOR, 0o755)]);
    let first = release_for(
        "KytyPS5-2026-01-01-aaaaaaa-Linux-x86_64.tar.gz",
        "KytyPS5-2026-01-01-aaaaaaa",
        &tar,
    );
    runtime::install_from_reader(root.path(), &first, Cursor::new(&tar), None, &mut |_| {})
        .unwrap();

    // A zip wrapped in a single top-level folder, with a symlink and modes.
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.add_directory("Kyty/", opts).unwrap();
    zip.start_file(
        format!("Kyty/{}", emulator_name()),
        opts.unix_permissions(0o755),
    )
    .unwrap();
    zip.write_all(FAKE_EMULATOR).unwrap();
    zip.start_file("Kyty/data/Versions/A/blob", opts.unix_permissions(0o644))
        .unwrap();
    zip.write_all(b"blob").unwrap();
    zip.add_symlink("Kyty/data/Current", "Versions/A", opts)
        .unwrap();
    let data = zip.finish().unwrap().into_inner();
    let second = release_for(
        "KytyPS5-2026-02-02-bbbbbbb-Windows-x64.zip",
        "KytyPS5-2026-02-02-bbbbbbb",
        &data,
    );
    let installed =
        runtime::install_from_reader(root.path(), &second, Cursor::new(&data), None, &mut |_| {})
            .unwrap();

    // Not flattened: the binary is found one level down.
    assert_eq!(
        runtime::emulator_path(&installed).unwrap(),
        installed.dir.join("Kyty").join(emulator_name())
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let exe = installed.dir.join("Kyty").join(emulator_name());
        assert_eq!(
            std::fs::metadata(&exe).unwrap().permissions().mode() & 0o777,
            0o755
        );
        let link = installed.dir.join("Kyty/data/Current");
        assert_eq!(std::fs::read_link(&link).unwrap(), Path::new("Versions/A"));
        assert_eq!(std::fs::read(link.join("blob")).unwrap(), b"blob");
    }

    assert_eq!(
        runtime::installed_tags(root.path()),
        vec!["KytyPS5-2026-01-01-aaaaaaa", "KytyPS5-2026-02-02-bbbbbbb"]
    );
    assert_eq!(
        runtime::current_tag(root.path()).unwrap().as_deref(),
        Some("KytyPS5-2026-02-02-bbbbbbb")
    );
    runtime::set_current(root.path(), "KytyPS5-2026-01-01-aaaaaaa").unwrap();
    assert_eq!(
        runtime::current_tag(root.path()).unwrap().as_deref(),
        Some("KytyPS5-2026-01-01-aaaaaaa")
    );
    assert!(matches!(
        runtime::set_current(root.path(), "KytyPS5-missing"),
        Err(RuntimeError::NotInstalled(_))
    ));
    assert!(matches!(
        runtime::set_current(root.path(), "../evil"),
        Err(RuntimeError::InvalidTag(_))
    ));
}

#[test]
fn digest_mismatch_installs_nothing() {
    let root = tempfile::tempdir().unwrap();
    let data = tar_gz(&[(&format!("./{}", emulator_name()), FAKE_EMULATOR, 0o755)]);
    let mut release = release_for("x-Linux-x86_64.tar.gz", "KytyPS5-x", &data);
    release.asset.sha256 = Some("00".repeat(32));
    let err =
        runtime::install_from_reader(root.path(), &release, Cursor::new(&data), None, &mut |_| {})
            .unwrap_err();
    assert!(matches!(err, RuntimeError::DigestMismatch { .. }), "{err}");
    assert!(!root.path().join("runtime/KytyPS5-x").exists());
    assert!(!root.path().join("runtime/current").exists());
    assert_eq!(runtime::installed(root.path()).unwrap(), None);
}

#[test]
fn tar_path_traversal_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    // tar::Builder refuses `..`, so write the name into the raw header.
    let enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut b = tar::Builder::new(enc);
    let mut h = tar::Header::new_old();
    let name = b"../escaped";
    h.as_old_mut().name[..name.len()].copy_from_slice(name);
    h.set_size(4);
    h.set_mode(0o644);
    h.set_entry_type(tar::EntryType::Regular);
    h.set_cksum();
    b.append(&h, &b"evil"[..]).unwrap();
    let data = b.into_inner().unwrap().finish().unwrap();
    let release = release_for("x-Linux-x86_64.tar.gz", "KytyPS5-t", &data);
    let err =
        runtime::install_from_reader(root.path(), &release, Cursor::new(&data), None, &mut |_| {})
            .unwrap_err();
    assert!(matches!(err, RuntimeError::Unpack(..)), "{err}");
    assert!(!root.path().join("runtime/escaped").exists());
    assert!(!root.path().join("escaped").exists());
    assert!(!root.path().join("runtime/KytyPS5-t").exists());
}

#[test]
fn tar_symlink_escape_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    let enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut b = tar::Builder::new(enc);
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(tar::EntryType::Symlink);
    h.set_size(0);
    h.set_mode(0o777);
    b.append_link(&mut h, "link", "../../outside").unwrap();
    let data = b.into_inner().unwrap().finish().unwrap();
    let release = release_for("x-Linux-x86_64.tar.gz", "KytyPS5-s", &data);
    let err =
        runtime::install_from_reader(root.path(), &release, Cursor::new(&data), None, &mut |_| {})
            .unwrap_err();
    assert!(matches!(err, RuntimeError::Unpack(..)), "{err}");
}

#[test]
fn zip_path_traversal_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("../escaped", opts).unwrap();
    zip.write_all(b"evil").unwrap();
    let data = zip.finish().unwrap().into_inner();
    let release = release_for("x-Windows-x64.zip", "KytyPS5-z", &data);
    let err =
        runtime::install_from_reader(root.path(), &release, Cursor::new(&data), None, &mut |_| {})
            .unwrap_err();
    assert!(matches!(err, RuntimeError::Unpack(..)), "{err}");
    assert!(!root.path().join("runtime/escaped").exists());
}

#[test]
fn archive_without_emulator_is_not_installed() {
    let root = tempfile::tempdir().unwrap();
    let data = tar_gz(&[("./readme.txt", b"hi", 0o644)]);
    let release = release_for("x-Linux-x86_64.tar.gz", "KytyPS5-e", &data);
    let err =
        runtime::install_from_reader(root.path(), &release, Cursor::new(&data), None, &mut |_| {})
            .unwrap_err();
    assert!(matches!(err, RuntimeError::EmulatorNotFound(_)), "{err}");
    assert!(!root.path().join("runtime/current").exists());
}

#[test]
fn bad_tag_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    let data = tar_gz(&[("./kyty_emulator", FAKE_EMULATOR, 0o755)]);
    for tag in ["../up", "a/b", "", ".hidden", "x.partial"] {
        let release = release_for("x-Linux-x86_64.tar.gz", tag, &data);
        let err = runtime::install_from_reader(
            root.path(),
            &release,
            Cursor::new(&data),
            None,
            &mut |_| {},
        )
        .unwrap_err();
        assert!(matches!(err, RuntimeError::InvalidTag(_)), "{tag}: {err}");
    }
}

#[test]
fn nothing_installed() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(runtime::installed(root.path()).unwrap(), None);
    assert!(runtime::installed_tags(root.path()).is_empty());
    // `current` naming a missing dir is "not installed", not an error.
    std::fs::create_dir_all(root.path().join("runtime")).unwrap();
    std::fs::write(root.path().join("runtime/current"), "KytyPS5-gone\n").unwrap();
    assert_eq!(runtime::installed(root.path()).unwrap(), None);
}

#[test]
fn find_emulator_per_platform_layouts() {
    let root = tempfile::tempdir().unwrap();
    let touch = |rel: &str| {
        let p = root.path().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"").unwrap();
    };
    // The real macOS zip has both; the top-level one wins.
    touch("mac/KytyPS5.app/Contents/MacOS/kyty_emulator");
    touch("mac/kyty_emulator");
    touch("mac/libMoltenVK.dylib");
    assert_eq!(
        find_emulator(&root.path().join("mac"), Platform::MacOs),
        Some(root.path().join("mac/kyty_emulator"))
    );
    // Bundle only.
    touch("mac2/KytyPS5.app/Contents/MacOS/kyty_emulator");
    assert_eq!(
        find_emulator(&root.path().join("mac2"), Platform::MacOs),
        Some(
            root.path()
                .join("mac2/KytyPS5.app/Contents/MacOS/kyty_emulator")
        )
    );
    // Windows: `.exe`, case-insensitive; the Linux name doesn't count.
    touch("win/kyty_emulator");
    touch("win/Kyty_Emulator.EXE");
    assert_eq!(
        find_emulator(&root.path().join("win"), Platform::Windows),
        Some(root.path().join("win/Kyty_Emulator.EXE"))
    );
    // Linux: `kyty_launcher` etc. are ignored; too deep is not found.
    touch("linux/kyty_launcher");
    touch("linux/a/b/c/d/e/f/kyty_emulator");
    assert_eq!(
        find_emulator(&root.path().join("linux"), Platform::Linux),
        None
    );
}

/// Manual only (network): downloads and installs the real latest release into
/// `$BREACH_MANUAL_RUNTIME_ROOT`. Skipped unless that variable is set.
/// `BREACH_MANUAL_RUNTIME_ROOT=/tmp/x cargo test -p breach-core --test runtime -- --ignored --nocapture`
#[test]
#[ignore = "network; set BREACH_MANUAL_RUNTIME_ROOT"]
fn manual_real_install() {
    let Some(root) = std::env::var_os("BREACH_MANUAL_RUNTIME_ROOT") else {
        return;
    };
    let root = std::path::PathBuf::from(root);
    let release = runtime::latest_release().unwrap();
    println!("latest: {release:?}");
    let mut last = 0u64;
    let installed = runtime::install(&root, &release, &mut |p| {
        if p.stage != Stage::Downloading || p.done >= last + 8 * 1024 * 1024 {
            last = p.done;
            println!("{p:?}");
        }
    })
    .unwrap();
    println!("installed: {installed:?}");
    println!("emulator: {:?}", runtime::emulator_path(&installed));
    println!("again: {:?}", runtime::installed(&root));
}

#[test]
fn migrates_user_data_out_of_a_runtime_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let rt = tmp.path().join("runtime/tag");
    let user = breach_core::runtime::user_dir(tmp.path());
    std::fs::create_dir_all(rt.join("_SaveData/PPSA01341")).unwrap();
    std::fs::create_dir_all(rt.join("_PipelineCache")).unwrap();
    std::fs::create_dir_all(user.join("_PipelineCache")).unwrap();
    std::fs::write(rt.join("_SaveData/PPSA01341/s.bin"), b"save").unwrap();

    let moved = breach_core::runtime::migrate_user_data(&rt, &user).unwrap();
    assert_eq!(moved, vec!["_SaveData".to_owned()]);
    assert_eq!(
        std::fs::read(user.join("_SaveData/PPSA01341/s.bin")).unwrap(),
        b"save"
    );
    // An existing folder in the user dir wins; the runtime's copy stays put.
    assert!(rt.join("_PipelineCache").is_dir());
    assert!(
        breach_core::runtime::migrate_user_data(&rt, &user)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn installed_tags_newest_first_orders_by_install_time() {
    let root = tempfile::tempdir().unwrap();
    let rt = root.path().join("runtime");
    // Installed out of tag order: the "newer" date tag goes in first.
    for tag in [
        "KytyPS5-2026-02-02-bbbbbbb",
        "KytyPS5-2026-01-01-aaaaaaa",
        "KytyPS5-2026-01-01-ccccccc",
    ] {
        std::fs::create_dir_all(rt.join(tag)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::fs::create_dir_all(rt.join(".download")).unwrap();
    assert_eq!(
        runtime::installed_tags_newest_first(root.path()),
        vec![
            "KytyPS5-2026-01-01-ccccccc",
            "KytyPS5-2026-01-01-aaaaaaa",
            "KytyPS5-2026-02-02-bbbbbbb",
        ]
    );
}
