//! Compatibility database tests (no network).

use std::path::Path;

use breach_core::compat::{self, CompatDb, Status};

fn fixture() -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/compat/compatibility.json"),
    )
    .unwrap()
}

#[test]
fn labels() {
    assert_eq!(Status::InGame.label(), "In game");
    assert_eq!(Status::MainMenu.label(), "Main menu");
    assert_eq!(Status::Logo.label(), "Logo");
    assert_eq!(Status::DoesntBoot.label(), "Doesn't boot");
    assert_eq!(Status::Unknown.label(), "Unknown");
}

#[test]
fn parses_fixture() {
    let db = CompatDb::parse(&fixture()).unwrap();
    // 8 keys, one of which is not an object and is skipped.
    assert_eq!(db.len(), 7);

    let ds = db.get("PPSA01341").unwrap();
    assert_eq!(ds.status, Status::InGame);
    assert_eq!(ds.reports, 1);
    assert!(ds.comment.contains("tested on v20261026"));
    let win = &ds.platforms["windows"];
    assert_eq!(win.status, Status::InGame);
    assert_eq!(win.version, "v20261026");

    assert_eq!(db.status("PPSA01285"), Status::MainMenu);
    assert_eq!(db.status("PPSA01288"), Status::Logo);
    assert_eq!(db.status("PPSA01649"), Status::DoesntBoot);
    assert_eq!(db.status("PPSA01289"), Status::InGame);
    assert!(db.get("PPSA01289").unwrap().platforms.contains_key("linux"));
    // Unknown status string, odd field types, skipped entry, no entry.
    assert_eq!(db.status("PPSA99998"), Status::Unknown);
    assert!(db.get("PPSA99998").is_some());
    let odd = db.get("PPSA99997").unwrap();
    assert_eq!(
        (odd.status, odd.reports, odd.comment.as_str()),
        (Status::InGame, 0, "")
    );
    assert!(db.get("PPSA99996").is_none());
    assert_eq!(db.status("PPSA00000"), Status::Unknown);
    // Lookups tolerate case and whitespace.
    assert_eq!(db.status(" ppsa01341 "), Status::InGame);
}

#[test]
fn rejects_non_object() {
    assert!(CompatDb::parse(b"[]").is_err());
    assert!(CompatDb::parse(b"{").is_err());
    assert!(CompatDb::parse(b"{}").unwrap().is_empty());
}

#[test]
fn cache_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let data_dir = tmp.path().join("nested/data");
    // Missing cache → empty, no error.
    assert!(compat::load_cached(&data_dir).unwrap().is_empty());

    // Invalid JSON is refused and nothing is written.
    assert!(compat::store(&data_dir, b"not json").is_err());
    assert!(!compat::cache_path(&data_dir).exists());

    let db = compat::store(&data_dir, &fixture()).unwrap();
    assert_eq!(db.len(), 7);
    assert_eq!(
        std::fs::read(compat::cache_path(&data_dir)).unwrap(),
        fixture()
    );
    assert_eq!(
        compat::load_cached(&data_dir).unwrap().status("PPSA01341"),
        Status::InGame
    );
    // Only the cache file is left behind (no temp files).
    let names: Vec<_> = std::fs::read_dir(&data_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["compatibility.json"]);

    // A bad refresh does not clobber a good cache.
    assert!(compat::store(&data_dir, b"[1,2]").is_err());
    assert_eq!(compat::load_cached(&data_dir).unwrap().len(), 7);

    // A corrupt cache is an error, not a panic.
    std::fs::write(compat::cache_path(&data_dir), b"{oops").unwrap();
    assert!(compat::load_cached(&data_dir).is_err());
}

/// Manual: `cargo test -p breach-core --test compat live_refresh -- --ignored --nocapture`
#[test]
#[ignore]
fn live_refresh() {
    let tmp = tempfile::tempdir().unwrap();
    let db = compat::refresh(tmp.path()).unwrap();
    println!(
        "{} entries; PPSA01341 = {:?}",
        db.len(),
        db.get("PPSA01341")
    );
}
