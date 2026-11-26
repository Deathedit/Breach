//! Library scan tests against the fake game folders in `tests/fixtures/games/`.

use std::path::{Path, PathBuf};

use breach_core::library::{self, Game};

fn games_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/games")
}

fn dir_total(dir: &Path) -> u64 {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| e.metadata().unwrap().len())
        .sum()
}

fn find<'a>(games: &'a [Game], id: &str) -> &'a Game {
    games
        .iter()
        .find(|g| g.title_id == id)
        .unwrap_or_else(|| panic!("{id} not found in {games:#?}"))
}

#[test]
fn scans_fixture_folders() {
    let root = games_dir();
    let games = library::scan(std::slice::from_ref(&root));
    let titles: Vec<&str> = games.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Alpha Test Game",
            "beta test game",
            "PPSA99993 Broken",
            "Zeta Archive Test"
        ],
        "sorted case-insensitively; not-a-game, hidden, nested-in-game and bad archives skipped"
    );

    let alpha = find(&games, "PPSA99991");
    assert_eq!(alpha.path, root.join("alpha"));
    assert!(!alpha.is_archive);
    assert_eq!(alpha.version, "01.000.000");
    assert_eq!(alpha.firmware, "12.02");
    assert_eq!(alpha.size_bytes, dir_total(&root.join("alpha")));
    let icon = alpha.icon_png.as_deref().unwrap();
    assert_eq!(
        icon,
        std::fs::read(root.join("alpha/sce_sys/icon0.png")).unwrap()
    );
    assert!(image::load_from_memory(icon).is_ok());
    assert!(alpha.backdrop_png.is_none());

    let beta = find(&games, "PPSA99992");
    assert_eq!(
        beta.title, "beta test game",
        "defaultLanguage (en-GB) wins over en-US"
    );
    assert_eq!(beta.version, "01.002.003");
    assert_eq!(beta.firmware, "9.50");
    assert!(beta.icon_png.is_some());
    assert!(beta.backdrop_png.is_some());

    // Broken param.json: still listed, with fallbacks; a non-PNG icon is dropped.
    let broken = find(&games, "PPSA99993");
    assert_eq!(broken.title, "PPSA99993 Broken");
    assert_eq!(broken.version, "");
    assert_eq!(broken.firmware, "");
    assert!(broken.icon_png.is_none());

    let zeta = find(&games, "PPSA99999");
    let zar = root.join("zar/PPSA99999.zar");
    assert_eq!(zeta.path, zar);
    assert!(zeta.is_archive);
    assert_eq!(zeta.version, "01.004.000");
    assert_eq!(zeta.firmware, "10.00");
    assert_eq!(zeta.size_bytes, std::fs::metadata(&zar).unwrap().len());
    assert!(image::load_from_memory(zeta.icon_png.as_deref().unwrap()).is_ok());
    assert!(zeta.backdrop_png.is_none());
}

#[test]
fn dedupes_overlapping_folders() {
    let root = games_dir();
    let games = library::scan(&[root.clone(), root.join("nested"), root.clone()]);
    assert_eq!(games.len(), 4);
}

#[test]
fn missing_and_empty_folders_give_nothing() {
    let empty = tempfile::tempdir().unwrap();
    let games = library::scan(&[
        PathBuf::from("/nonexistent/breach/games"),
        empty.path().to_path_buf(),
    ]);
    assert!(games.is_empty());
    assert!(library::scan(&[]).is_empty());
}

#[test]
fn load_game_single() {
    let root = games_dir();
    assert_eq!(
        library::load_game(&root.join("alpha")).unwrap().title,
        "Alpha Test Game"
    );
    assert!(library::load_game(&root.join("not-a-game")).is_err());
    assert!(library::load_game(&root.join("zar/not-a-game.zar")).is_err());
    assert!(library::load_game(&root.join("zar/garbage.zar")).is_err());
}

/// Manual check on real folders (read-only):
/// `BREACH_SCAN_DIRS=/games/a:/games/b cargo test -p breach-core --test library real_scan -- --ignored --nocapture`
#[test]
#[ignore]
fn real_scan() {
    let Some(dirs) = std::env::var_os("BREACH_SCAN_DIRS") else {
        eprintln!("set BREACH_SCAN_DIRS");
        return;
    };
    let dirs: Vec<PathBuf> = std::env::split_paths(&dirs).collect();
    let t = std::time::Instant::now();
    let games = library::scan(&dirs);
    let elapsed = t.elapsed();
    for g in &games {
        println!(
            "{:<28} {:<10} v{:<11} fw {:<6} {:>8.2} GB  icon {:>7} B  backdrop {:>8} B  {}",
            g.title,
            g.title_id,
            g.version,
            g.firmware,
            g.size_bytes as f64 / 1e9,
            g.icon_png.as_ref().map_or(0, Vec::len),
            g.backdrop_png.as_ref().map_or(0, Vec::len),
            g.path.display()
        );
    }
    println!("{} games in {elapsed:?}", games.len());
}
