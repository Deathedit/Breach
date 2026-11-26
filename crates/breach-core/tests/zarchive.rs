//! ZArchive reader tests, using a small test-only writer.
//!
//! The committed fixtures under `tests/fixtures/games/zar/` were produced by
//! [`write_zar`] with dummy content only. Regenerate them with
//! `BREACH_REGEN_FIXTURES=1 cargo test -p breach-core --test zarchive`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use breach_core::zarchive::{BLOCK_SIZE, MAGIC, VERSION, ZArchive, ZArchiveError};

// ---- test-only writer --------------------------------------------------------

enum Item {
    File(Vec<u8>),
    Dir(BTreeMap<String, Item>),
}

fn insert(root: &mut BTreeMap<String, Item>, path: &str, data: Option<&[u8]>) {
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let mut dir = root;
    for (i, part) in parts.iter().enumerate() {
        let last = i + 1 == parts.len();
        if last && let Some(d) = data {
            dir.insert(part.to_string(), Item::File(d.to_vec()));
            return;
        }
        let entry = dir
            .entry(part.to_string())
            .or_insert_with(|| Item::Dir(BTreeMap::new()));
        dir = match entry {
            Item::Dir(d) => d,
            Item::File(_) => panic!("{path}: parent is a file"),
        };
    }
}

/// Build a ZArchive in memory. `files` are `(path, contents)`; `dirs` are
/// extra (possibly empty) directories.
fn write_zar(files: &[(&str, &[u8])], dirs: &[&str]) -> Vec<u8> {
    let mut root = BTreeMap::new();
    for d in dirs {
        insert(&mut root, d, None);
    }
    for (p, data) in files {
        insert(&mut root, p, Some(data));
    }

    // Breadth-first so every directory's children are contiguous.
    let mut nodes: Vec<[u32; 4]> = vec![[0x7FFF_FFFF, 0, 0, 0]];
    let mut names: Vec<u8> = Vec::new();
    let mut data: Vec<u8> = Vec::new();
    let mut queue: Vec<(usize, &BTreeMap<String, Item>)> = vec![(0, &root)];
    let mut qi = 0;
    while qi < queue.len() {
        let (idx, dir) = queue[qi];
        qi += 1;
        let first = nodes.len() as u32;
        nodes[idx][1] = first;
        nodes[idx][2] = dir.len() as u32;
        for (name, item) in dir {
            let name_off = names.len() as u32;
            let nb = name.as_bytes();
            if nb.len() < 0x80 {
                names.push(nb.len() as u8);
            } else {
                names.push((nb.len() as u8 & 0x7F) | 0x80);
                names.push((nb.len() >> 7) as u8);
            }
            names.extend_from_slice(nb);
            match item {
                Item::File(content) => {
                    let off = data.len() as u64;
                    let size = content.len() as u64;
                    data.extend_from_slice(content);
                    let hi = ((off >> 32) as u32 & 0xFFFF) | (((size >> 32) as u32) << 16);
                    nodes.push([name_off | 0x8000_0000, off as u32, size as u32, hi]);
                }
                Item::Dir(children) => {
                    nodes.push([name_off, 0, 0, 0]);
                    queue.push((nodes.len() - 1, children));
                }
            }
        }
    }

    // Blocks: pad to whole 64 KiB blocks, compress each, store raw if no gain.
    let block_count = data.len().div_ceil(BLOCK_SIZE).max(1);
    data.resize(block_count * BLOCK_SIZE, 0);
    let mut out = Vec::new();
    let mut sizes = Vec::new();
    let mut starts = Vec::new();
    for block in data.chunks(BLOCK_SIZE) {
        starts.push(out.len() as u64);
        let c = zstd::bulk::compress(block, 6).unwrap();
        let stored: &[u8] = if c.len() < BLOCK_SIZE { &c } else { block };
        sizes.push((stored.len() - 1) as u16);
        out.extend_from_slice(stored);
    }
    let data_section = (0u64, out.len() as u64);

    let offsets_at = out.len() as u64;
    for (r, chunk) in sizes.chunks(16).enumerate() {
        out.extend_from_slice(&starts[r * 16].to_be_bytes());
        for i in 0..16 {
            out.extend_from_slice(&chunk.get(i).copied().unwrap_or(0).to_be_bytes());
        }
    }
    let offsets_section = (offsets_at, out.len() as u64 - offsets_at);
    let names_section = (out.len() as u64, names.len() as u64);
    out.extend_from_slice(&names);
    let tree_at = out.len() as u64;
    for n in &nodes {
        for w in n {
            out.extend_from_slice(&w.to_be_bytes());
        }
    }
    let tree_section = (tree_at, out.len() as u64 - tree_at);
    let meta = (out.len() as u64, 0u64);
    for (o, s) in [
        data_section,
        offsets_section,
        names_section,
        tree_section,
        meta,
        meta,
    ] {
        out.extend_from_slice(&o.to_be_bytes());
        out.extend_from_slice(&s.to_be_bytes());
    }
    out.extend_from_slice(&[0u8; 32]); // integrity hash: not checked by the reader
    let total = out.len() as u64 + 8 + 4 + 4;
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(&VERSION.to_be_bytes());
    out.extend_from_slice(&MAGIC.to_be_bytes());
    out
}

// ---- fixtures -----------------------------------------------------------------

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// 2×2 PNG (dummy art).
const TINY_PNG: &[u8] = include_bytes!("fixtures/games/alpha/sce_sys/icon0.png");

const FIXTURE_PARAM: &str = r#"{
  "titleId": "PPSA99999",
  "contentVersion": "01.004.000",
  "requiredSystemSoftwareVersion": "0x1000000000000000",
  "localizedParameters": {
    "defaultLanguage": "en-US",
    "en-US": { "titleName": "Zeta Archive Test" }
  }
}
"#;

fn fixture_game_zar() -> Vec<u8> {
    write_zar(
        &[
            ("eboot.bin", b"FAKE EBOOT (test fixture)\n"),
            ("sce_sys/param.json", FIXTURE_PARAM.as_bytes()),
            ("sce_sys/icon0.png", TINY_PNG),
            ("data/readme.txt", b"dummy\n"),
        ],
        &["sce_sys/trophy2"],
    )
}

fn fixture_nogame_zar() -> Vec<u8> {
    write_zar(&[("readme.txt", b"an archive without eboot.bin\n")], &[])
}

#[test]
fn regenerate_fixtures_when_asked() {
    if std::env::var_os("BREACH_REGEN_FIXTURES").is_none() {
        return;
    }
    let dir = fixtures().join("games/zar");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("PPSA99999.zar"), fixture_game_zar()).unwrap();
    std::fs::write(dir.join("not-a-game.zar"), fixture_nogame_zar()).unwrap();
}

#[test]
fn committed_fixture_reads() {
    let path = fixtures().join("games/zar/PPSA99999.zar");
    let mut z = ZArchive::open(&path).unwrap();
    let root = z.list_dir("").unwrap();
    assert_eq!(root, ["data", "eboot.bin", "sce_sys"]);
    assert!(z.is_file("eboot.bin"));
    assert!(z.is_file("EBOOT.BIN"), "lookups are case-insensitive");
    assert!(!z.is_file("sce_sys"));
    assert_eq!(
        z.list_dir("sce_sys").unwrap(),
        ["icon0.png", "param.json", "trophy2"]
    );
    assert!(z.list_dir("sce_sys/trophy2").unwrap().is_empty());
    assert_eq!(
        z.read_file("sce_sys/param.json").unwrap(),
        FIXTURE_PARAM.as_bytes()
    );
    assert_eq!(z.read_file("/sce_sys\\icon0.png").unwrap(), TINY_PNG);
    assert!(matches!(
        z.read_file("sce_sys/pic0.png"),
        Err(ZArchiveError::NotFound(_))
    ));
    assert!(matches!(
        z.read_file("sce_sys"),
        Err(ZArchiveError::IsDirectory(_))
    ));
    assert!(matches!(
        z.list_dir("eboot.bin"),
        Err(ZArchiveError::NotADirectory(_))
    ));
}

fn tmp_zar(bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.zar");
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

/// Deterministic pseudo-random (incompressible) bytes.
fn noise(len: usize, mut seed: u64) -> Vec<u8> {
    (0..len)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as u8
        })
        .collect()
}

#[test]
fn multi_block_raw_and_compressed() {
    let random = noise(5 * BLOCK_SIZE + 123, 0x9E37_79B9_7F4A_7C15);
    let zeros = vec![7u8; 3 * BLOCK_SIZE + 5];
    // Enough files to need more than one offset record (16 blocks each).
    let many: Vec<(String, Vec<u8>)> = (0..20)
        .map(|i| (format!("bulk/f{i:02}.bin"), noise(BLOCK_SIZE, i + 1)))
        .collect();
    let mut files: Vec<(&str, &[u8])> = vec![
        ("a/random.bin", &random),
        ("a/zeros.bin", &zeros),
        ("small.txt", b"hi"),
        ("empty.txt", b""),
    ];
    files.extend(many.iter().map(|(p, d)| (p.as_str(), d.as_slice())));
    let long_name = "n".repeat(300);
    let long_path = format!("dir/{long_name}");
    files.push((&long_path, b"long name"));
    let (_d, path) = tmp_zar(&write_zar(&files, &[]));

    let mut z = ZArchive::open(&path).unwrap();
    assert_eq!(z.read_file("a/random.bin").unwrap(), random);
    assert_eq!(z.read_file("a/zeros.bin").unwrap(), zeros);
    assert_eq!(z.read_file("small.txt").unwrap(), b"hi");
    assert_eq!(z.read_file("empty.txt").unwrap(), b"");
    for (p, d) in &many {
        assert_eq!(&z.read_file(p).unwrap(), d, "{p}");
    }
    assert_eq!(z.read_file(&long_path).unwrap(), b"long name");
    assert_eq!(z.list_dir("dir").unwrap(), [long_name]);
    let entries = z.read_dir("a").unwrap();
    assert_eq!(entries[0].size, random.len() as u64);
    assert!(!entries[0].is_dir);
    assert_eq!(z.file_size("a/zeros.bin").unwrap(), zeros.len() as u64);

    // Size cap.
    assert!(matches!(
        z.read_file_limited("a/random.bin", 1000),
        Err(ZArchiveError::TooLarge { .. })
    ));
}

#[test]
fn rejects_garbage_without_panicking() {
    // Too small, wrong magic, the committed garbage fixture.
    for bytes in [&b""[..], &b"short"[..], &[0u8; 200][..]] {
        let (_d, path) = tmp_zar(bytes);
        assert!(matches!(
            ZArchive::open(&path),
            Err(ZArchiveError::Format(_))
        ));
    }
    assert!(ZArchive::open(&fixtures().join("games/zar/garbage.zar")).is_err());
    assert!(matches!(
        ZArchive::open(Path::new("/nonexistent/breach/x.zar")),
        Err(ZArchiveError::Io { .. })
    ));

    let good = fixture_game_zar();
    let footer = good.len() - 144;

    // Truncated file: total_size no longer matches.
    let (_d, path) = tmp_zar(&good[1..]);
    assert!(ZArchive::open(&path).is_err());

    // Every single-byte corruption of the footer and tables must give an
    // error or a valid read, never a panic or a huge allocation.
    let tables_start = {
        let mut b = [0u8; 8];
        b.copy_from_slice(&good[footer + 16..footer + 24]);
        u64::from_be_bytes(b) as usize
    };
    for pos in tables_start..good.len() {
        for flip in [0xFFu8, 0x80, 0x01] {
            let mut bad = good.clone();
            bad[pos] ^= flip;
            let (_d, path) = tmp_zar(&bad);
            if let Ok(mut z) = ZArchive::open(&path) {
                let _ = z.list_dir("");
                let _ = z.list_dir("sce_sys");
                let _ = z.read_file("sce_sys/param.json");
                let _ = z.read_file("sce_sys/icon0.png");
                let _ = z.is_file("eboot.bin");
            }
        }
    }

    // Huge section sizes are refused before allocating.
    let mut bad = good.clone();
    bad[footer + 3 * 16 + 8..footer + 3 * 16 + 16].copy_from_slice(&u64::MAX.to_be_bytes());
    let (_d, path) = tmp_zar(&bad);
    assert!(matches!(
        ZArchive::open(&path),
        Err(ZArchiveError::Format(_))
    ));

    // Corrupt compressed data: an error, not a panic.
    let mut bad = good.clone();
    for b in bad.iter_mut().take(64) {
        *b = 0xAA;
    }
    let (_d, path) = tmp_zar(&bad);
    let mut z = ZArchive::open(&path).unwrap();
    assert!(z.read_file("sce_sys/param.json").is_err());
}

/// Manual check against a real archive: `BREACH_ZAR=/path/x.zar cargo test -p
/// breach-core --test zarchive real_archive -- --ignored --nocapture`.
#[test]
#[ignore]
fn real_archive() {
    let Some(path) = std::env::var_os("BREACH_ZAR") else {
        return;
    };
    let t = std::time::Instant::now();
    let mut z = ZArchive::open(Path::new(&path)).unwrap();
    println!("root: {:?}", z.list_dir("").unwrap());
    println!("sce_sys: {:?}", z.read_dir("sce_sys").unwrap());
    let p = z.read_file("sce_sys/param.json").unwrap();
    println!(
        "param.json: {} bytes, icon0: {} bytes, {:?}",
        p.len(),
        z.read_file("sce_sys/icon0.png").unwrap().len(),
        t.elapsed()
    );
}
