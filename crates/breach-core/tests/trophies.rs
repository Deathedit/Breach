//! Trophy package tests with a synthetic `.ucp` built here (dummy content only).

use breach_core::trophies::{self, Grade, TrophyPackage};

/// Build a `.ucp` container from `(name, bytes)` entries.
fn build_ucp(files: &[(&str, &[u8])]) -> Vec<u8> {
    let header = 0x60usize;
    let stride = 0x40usize;
    let mut data_at = header + files.len() * stride;
    let mut toc = Vec::new();
    let mut data = Vec::new();
    for (name, bytes) in files {
        let mut e = [0u8; 0x40];
        e[..name.len()].copy_from_slice(name.as_bytes());
        e[32..40].copy_from_slice(&(data_at as u64).to_be_bytes());
        e[40..48].copy_from_slice(&(bytes.len() as u64).to_be_bytes());
        toc.extend_from_slice(&e);
        data.extend_from_slice(bytes);
        // Align like the real files do.
        let pad = (16 - bytes.len() % 16) % 16;
        data.extend(std::iter::repeat_n(0u8, pad));
        data_at += bytes.len() + pad;
    }
    let total = (header + toc.len() + data.len()) as u64;
    let mut out = Vec::new();
    out.extend_from_slice(&trophies::MAGIC.to_be_bytes());
    out.extend_from_slice(&1u32.to_be_bytes());
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(&(files.len() as u32).to_be_bytes());
    out.extend_from_slice(&(stride as u32).to_be_bytes());
    out.resize(header, 0);
    out.extend_from_slice(&toc);
    out.extend_from_slice(&data);
    out
}

const CONF: &str = r#"{"schemaVersion":"1.00","defaultLanguage":"en-US","languages":["en-US","de-DE"],
"trophies":[{"id":"0000","hidden":false,"grade":"P","hasReward":false},
{"id":"0001","hidden":true,"grade":"G","hasReward":true},
{"id":"0002","hidden":false,"grade":"s"},
{"id":"0003","grade":"B"},
{"id":"oops","grade":"B"},
{"id":"0005","grade":"X"}]}"#;

const META_EN: &str = r#"{"metadata":{"titleMetadata":{"name":"Test Game"},"trophyMetadata":[
{"id":"0000","name":"All of them","detail":"Get every trophy"},
{"id":"0001","name":"Secret","detail":"Hidden one"},
{"id":"0002","name":"Silver","detail":"S"},
{"id":"0003","name":"Bronze","detail":"B"}]}}"#;

const META_DE: &str = r#"{"metadata":{"titleMetadata":{"name":"Testspiel"},"trophyMetadata":[
{"id":"0000","name":"Alle","detail":"Alle Trophäen"}]}}"#;

fn sample() -> Vec<u8> {
    build_ucp(&[
        ("icon0_en-US.png", b"\x89PNG set icon"),
        ("trop0000.png", b"\x89PNG zero"),
        ("trop0001.png", b"\x89PNG one"),
        ("tropconf.json", CONF.as_bytes()),
        ("tropmeta_de-DE.json", META_DE.as_bytes()),
        ("tropmeta_en-US.json", META_EN.as_bytes()),
    ])
}

#[test]
fn parses_default_language() {
    let pkg = TrophyPackage::parse(sample()).unwrap();
    assert_eq!(pkg.title, "Test Game");
    assert_eq!(pkg.language, "en-US");
    assert_eq!(pkg.default_language, "en-US");
    assert_eq!(
        pkg.trophies.len(),
        5,
        "the trophy with a non-numeric id is skipped"
    );
    let t = &pkg.trophies;
    assert_eq!(
        (t[0].id, t[0].grade, t[0].hidden),
        (0, Grade::Platinum, false)
    );
    assert_eq!(t[0].name, "All of them");
    assert_eq!(t[0].description, "Get every trophy");
    assert_eq!(
        (t[1].grade, t[1].hidden, t[1].has_reward),
        (Grade::Gold, true, true)
    );
    assert_eq!(t[2].grade, Grade::Silver);
    assert_eq!(t[3].grade, Grade::Bronze);
    assert_eq!(
        (t[4].id, t[4].grade, t[4].name.as_str()),
        (5, Grade::Unknown, "")
    );
    assert_eq!(pkg.icon(0), Some(&b"\x89PNG zero"[..]));
    assert_eq!(pkg.icon(1), Some(&b"\x89PNG one"[..]));
    assert_eq!(pkg.icon(2), None);
    assert_eq!(pkg.set_icon(), Some(&b"\x89PNG set icon"[..]));
    assert_eq!(pkg.entry_names().count(), 6);
}

#[test]
fn language_selection_and_fallback() {
    let pkg = TrophyPackage::parse_with_language(sample(), "de-DE").unwrap();
    assert_eq!(pkg.language, "de-DE");
    assert_eq!(pkg.title, "Testspiel");
    assert_eq!(pkg.trophies[0].name, "Alle");
    assert_eq!(pkg.trophies[1].name, "", "missing in this language");
    // Unknown language → default language; set icon falls back too.
    let pkg = TrophyPackage::parse_with_language(sample(), "ja-JP").unwrap();
    assert_eq!(pkg.language, "en-US");
    assert!(pkg.set_icon().is_some());
}

#[test]
fn rejects_bad_containers_without_panicking() {
    assert!(TrophyPackage::parse(Vec::new()).is_err());
    assert!(TrophyPackage::parse(vec![0u8; 0x60]).is_err());
    let good = sample();
    // Missing tropconf.json.
    assert!(TrophyPackage::parse(build_ucp(&[("tropmeta_en-US.json", b"{}")])).is_err());
    // Truncated.
    assert!(TrophyPackage::parse(good[..good.len() - 1].to_vec()).is_err());
    // Huge entry count.
    let mut bad = good.clone();
    bad[0x10..0x14].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(TrophyPackage::parse(bad).is_err());
    // Wrong version.
    let mut bad = good.clone();
    bad[7] = 2;
    assert!(TrophyPackage::parse(bad).is_err());
    // Every single-byte corruption of header + TOC: error or Ok, never a panic.
    for pos in 0..0x60 + 6 * 0x40 {
        for flip in [0xFF, 0x80, 0x01] {
            let mut bad = good.clone();
            bad[pos] ^= flip;
            if let Ok(p) = TrophyPackage::parse(bad) {
                let _ = p.icon(0);
                let _ = p.set_icon();
            }
        }
    }
}

#[test]
fn finds_package_in_game_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let game = tmp.path().join("game");
    assert!(trophies::read_game_package(&game, false).unwrap().is_none());
    std::fs::create_dir_all(game.join("sce_sys/trophy2")).unwrap();
    std::fs::write(game.join("sce_sys/trophy2/npbind.dat"), b"x").unwrap();
    std::fs::write(game.join("sce_sys/trophy2/trophy01.ucp"), b"later").unwrap();
    std::fs::write(game.join("sce_sys/trophy2/trophy00.ucp"), sample()).unwrap();
    let bytes = trophies::read_game_package(&game, false).unwrap().unwrap();
    assert_eq!(TrophyPackage::parse(bytes).unwrap().title, "Test Game");
}

/// Manual: `BREACH_ZAR=/path/x.zar cargo test -p breach-core --test trophies real_ucp -- --ignored --nocapture`
#[test]
#[ignore]
fn real_ucp() {
    let Some(path) = std::env::var_os("BREACH_ZAR") else {
        return;
    };
    let bytes = trophies::read_game_package(std::path::Path::new(&path), true)
        .unwrap()
        .expect("no trophy package");
    let pkg = TrophyPackage::parse(bytes).unwrap();
    let count = |g| pkg.trophies.iter().filter(|t| t.grade == g).count();
    println!(
        "lang {} entries {} trophies {} (P{} G{} S{} B{}) hidden {} icons {}",
        pkg.language,
        pkg.entry_names().count(),
        pkg.trophies.len(),
        count(Grade::Platinum),
        count(Grade::Gold),
        count(Grade::Silver),
        count(Grade::Bronze),
        pkg.trophies.iter().filter(|t| t.hidden).count(),
        pkg.trophies
            .iter()
            .filter(|t| pkg.icon(t.id).is_some())
            .count(),
    );
}

// Earned state ------------------------------------------------------------------

use std::path::Path;

use breach_core::trophies::{Earned, Summary, UNIX_EPOCH_TICK};

fn progressive_ucp() -> Vec<u8> {
    let conf = br#"{"defaultLanguage":"en-US","trophies":[
        {"id":"0000","grade":"P"},
        {"id":"0001","grade":"G"},
        {"id":"0002","grade":"S","unlockCondition":{"progressive":true,"udsStatId":"7","targetValue":"10"}},
        {"id":"0003","grade":"B","unlockCondition":{"progressive":true,"targetValue":5}},
        {"id":"0004","grade":"B"}]}"#;
    build_ucp(&[("tropconf.json", conf)])
}

#[test]
fn earned_path_matches_the_emulator() {
    let p = trophies::earned_path(Path::new("/d/emulator"), "PPSA01341", 1000, 0).unwrap();
    assert_eq!(
        p,
        Path::new("/d/emulator/_Trophies/PPSA01341/trophies_1000_0.json")
    );
    assert!(trophies::earned_path(Path::new("/d"), "../x", 1000, 0).is_none());
    assert!(trophies::earned_path(Path::new("/d"), "", 1000, 0).is_none());
}

#[test]
fn service_label_from_ucp_name() {
    assert_eq!(trophies::service_label("trophy00.ucp"), Some(0));
    assert_eq!(trophies::service_label("TROPHY02.UCP"), Some(2));
    assert_eq!(trophies::service_label("icon0.png"), None);
}

#[test]
fn parses_unlock_file() {
    let tick = UNIX_EPOCH_TICK + 1_700_000_000 * 1_000_000;
    let json = format!(
        r#"{{"unlockedTrophies":[0,1,4],"unlockedAt":{{"1":{tick},"9":5}},"maxStats":{{"7":3}},"progressValues":{{"3":9}}}}"#
    );
    let e = Earned::parse(json.as_bytes()).unwrap();
    assert!(e.is_unlocked(1) && !e.is_unlocked(2));
    assert_eq!(e.unlocked_unix(1), Some(1_700_000_000));
    // Times for ids that aren't unlocked are dropped, as the emulator does.
    assert_eq!(e.unlocked_unix(9), None);
    assert_eq!(e.max_stats.get(&7), Some(&3));

    let pkg = TrophyPackage::parse(progressive_ucp()).unwrap();
    let t = |id| pkg.trophies.iter().find(|t| t.id == id).unwrap();
    assert_eq!(t(2).target, Some(10));
    assert_eq!(t(2).uds_stat_id, Some(7));
    assert_eq!(e.progress(t(2)), Some(3));
    // Reported progress is capped at the target.
    assert_eq!(e.progress(t(3)), Some(5));
    assert_eq!(e.progress(t(1)), None);

    let s = Summary::of(&pkg, Some(&e));
    assert_eq!((s.earned, s.total), (3, 5));
    assert_eq!(s.earned_by_grade, [1, 1, 0, 1]);
    // Points: gold 6 + bronze 1 of gold 6 + silver 2 + bronze 2 = 7 / 10.
    assert_eq!(s.percent(), 70);
    assert_eq!(Summary::of(&pkg, None).percent(), 0);
}

#[test]
fn unlock_file_without_list_is_empty_and_garbage_is_an_error() {
    assert_eq!(Earned::parse(b"{}").unwrap(), Earned::default());
    assert!(Earned::parse(b"not json").is_err());
}

#[test]
fn missing_unlock_file_means_nothing_earned() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(Earned::load(&tmp.path().join("none.json")).unwrap(), None);
    let f = tmp.path().join("t.json");
    std::fs::write(&f, br#"{"unlockedTrophies":[2]}"#).unwrap();
    assert!(Earned::load(&f).unwrap().unwrap().is_unlocked(2));
}
