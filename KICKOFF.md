# Kickoff: build Breach (phases 1–3)

We're building **Breach**, a Rust + egui desktop frontend for the KytyPS5 emulator. Read these first, in this order:

1. `STACK.md`: architecture, crates, how Breach talks to KytyPS5, and the settings → CLI flag map. This is the spec.
2. The [Breach canvas](https://claude.ai/artifact/24wdkpKREqmtdi9cqSSZXN): the approved design (Library, Trophies, Controls, Settings). Read it with the Artifact tool (`action: "read"`). Match its layout, colours and type. Don't copy the HTML; rebuild it in egui.

Breach is **frontend only**. It downloads the official KytyPS5 runtime from GitHub releases and starts `kyty_emulator` with CLI flags. Never vendor, link or copy KytyPS5 source code (GPL-2.0). Write parsers from the format notes in STACK.md.

## Goal for this session

Deliver **phases 1–3** from STACK.md:

1. **Skeleton:** app window, theme, fonts, four screens with top navigation.
2. **Runtime:** download, verify and install the latest release, show its version, launch a game.
3. **Library:** folder scan, metadata and art, backdrop blur, shelf and list views, Play.

End state: `cargo run` opens Breach, shows real games from the configured folders, and Play launches the selected game with the installed runtime. Trophies, Controls and Settings can be static placeholders that use the theme.

## Team: you plus 2 sub-agents, in parallel

You (the main agent) set up the shared foundation, then start both sub-agents **at the same time** and build the UI yourself while they work. All three work in the same tree. Ownership is strict: **only touch the files you own.** If you need something from another owner's file, send a message instead of editing it.

### Step 0: main agent, before starting the sub-agents

- Create the cargo workspace exactly as in STACK.md: `crates/breach-core` (lib) and `crates/breach` (bin).
- Add **all** dependencies from STACK.md to the crate `Cargo.toml`s now, so that sub-agents never edit them. If a sub-agent needs another crate, it asks you.
- In `breach-core/src/lib.rs`, declare the modules and write the **public types and function signatures** both sides will use, with `todo!()` bodies. At minimum:
  - `config::{Settings, GameOverrides, load, save}`
  - `library::{Game, scan(folders) -> Vec<Game>}`, where `Game` holds title, title_id, version, firmware, size_bytes, path, is_archive and icon PNG bytes
  - `compat::{Status, CompatDb, load_cached, refresh}`
  - `runtime::{Release, Installed, latest_release, install(release, progress_cb), installed, emulator_path}`
  - `launch::{build_args(&Settings, &Game) -> Vec<String>, spawn(...)}`
- Run `cargo check` so the workspace builds before anyone starts.

### Sub-agent A: runtime, launch, config

Owns `breach-core/src/{runtime.rs, launch.rs, config.rs}` and their tests.

- **Runtime:**
  - Use the GitHub Releases API for `KytyPS5/KytyPS5` and pick the asset by platform suffix.
  - Stream the download with a progress callback and verify SHA-256 against GitHub's asset digest. Make a missing digest a clear error, not a silent pass.
  - Unpack `.tar.gz` / `.zip` into `<data_dir>/runtime/<tag>/` and switch the `current` pointer. Keep the previous version.
  - Detect the installed version by running `kyty_emulator` with no args and parsing the `ver = …, git = …` line.
- **Launch:**
  - Implement the full settings → flag table from STACK.md as one data table.
  - Spawn the emulator with stdout and stderr captured through a channel the UI can read.
  - Add a helper that parses `kyty_emulator --help` and reports the flags Breach passes that the installed runtime doesn't list.
- **Config:** TOML in the OS config dir (`directories`), with `[global]` and per-`titleId` override tables. Defaults should match the design's Settings page.
- **Tests:**
  - Golden tests for `build_args`: default settings, Pro mode with PSSR, per-game override.
  - A config round-trip test.
  - Runtime parsing tests against a saved GitHub API JSON fixture. **No network in tests.**

### Sub-agent B: library, archives, compatibility

Owns `breach-core/src/{library.rs, param.rs, zarchive.rs, compat.rs}` plus `trophies.rs` as a stretch goal, and their tests.

- **Library scan:**
  - Search recursively for directories containing `eboot.bin` and for `.zar` files whose root contains `eboot.bin`.
  - Read `sce_sys/param.json` for: title from `localizedParameters.<defaultLanguage>.titleName`, `titleId`, `contentVersion` and `requiredSystemSoftwareVersion`.
  - Read `sce_sys/icon0.png`.
  - Compute size: directory total, or the archive file size.
  - Run it in parallel and be robust: skip unreadable entries and log them; never panic on bad data.
- **ZArchive:** a minimal **read-only** reader on top of `zstd`, enough to list the root and read small files by path. Check crates.io for an existing reader first and use it if it's maintained.
- **Compat:** fetch `https://kytyps5.github.io/data/compatibility.json`, cache it in the data dir, and look entries up by `titleId`.
- **Stretch (trophies.rs):** parse `trophyNN.ucp` from the format notes in STACK.md. Parsing only; earned state is still an open question.
- **Tests:**
  - Fixture game folders under `crates/breach-core/tests/fixtures/` (tiny fake `param.json` + PNG).
  - A small `.zar` fixture, if you can generate one legally (empty or dummy content only).
  - **No network in tests.**

### Main agent, while the sub-agents work: the egui app

Owns `crates/breach/**` and `assets/**`.

- **`theme.rs`:** turn the design tokens below into one module. Bundle Sora and Inter (OFL) in `assets/fonts/`.
- **Widgets:** pill button, icon button, cover tile with selection ring, on/off switch, status dot, PS5 PRO badge.
- **Screens:** top nav (Library, Trophies, Controls, Settings) plus the Library screen exactly as on the canvas:
  - backdrop and hero, with the action row level with the bottom of the cover;
  - shelf and list toggle (no size slider), a footer with the version only.
- **Background jobs:** library scan, runtime install and compat refresh run on worker threads, followed by `ctx.request_repaint()`. The UI thread never blocks.
- **First run:** if no runtime is installed, show an install card with a progress bar. If no game folders are set, show an "Add game folder" prompt using `rfd`.
- Use the `todo!()` stubs through their signatures until A and B finish, then wire in the real implementations.

## Design tokens (from the Breach canvas)

| Token | Value |
|---|---|
| Background | `#070B10` |
| Surface / raised | `#0E151D` / `#121B24` |
| Hairlines | white at 6–14% alpha |
| Text / secondary / muted / subtle | `#E8EEF3` / `#C9D3DC` / `#A9B4BF` / `#8693A0` |
| Accent | `#5CE1E6`, with `#04161A` text on it |
| Status: In game / Unknown | `#4ADE80` / `#8693A0` |
| Experimental tag | `#FFC56E` on 14% alpha |
| Trophy tiers (platinum, gold, silver, bronze) | `#7CC4FF`, `#F5C451`, `#C3CBD3`, `#D9925F` |
| Type | Sora 700–800 for headings (hero title 76 px), Inter 400–600 for UI |
| Radii | 999 for pills, 20–24 for cards, 16 for cover tiles |
| Spacing | 48 px side gutter, 24 px top bar padding, 58 px primary button height |

## Rules for everyone

- `cargo fmt`, `cargo clippy -- -D warnings` and `cargo test` must pass before you report done.
- No `unwrap()` on I/O or parse paths in `breach-core`. Use `thiserror` errors.
- **Never write to the user's game folders.** Treat them as read-only, including during manual testing.
- No network access in tests. Use real network only in manual runs.
- Don't commit or push. The user will review first.

## Integration and hand-off (main agent)

1. When A and B finish, replace the stubs, run the full check suite and fix integration issues.
2. Do a manual smoke test:
   - install the runtime;
   - scan these real game folders, read-only: `/home/deathedit/Downloads/test` and `/mnt/games/Other/PS5`;
   - check that titles, serials and covers appear;
   - launch one game.
3. Report back with:
   - what works (with screenshot paths if you can capture any);
   - what's stubbed;
   - test and clippy results;
   - answers to any STACK.md open questions you found along the way;
   - a suggested plan for phases 4–7.
