# How Breach is put together

Breach is a Rust desktop app built with [egui](https://github.com/emilk/egui) (through eframe). It is a frontend only: it downloads the official KytyPS5 release and starts `kyty_emulator` with command-line flags. It never contains, links or copies emulator code.

## Workspace

| Crate | What it holds |
|---|---|
| `crates/breach-core` | Everything that isn't UI: config, library scan, runtime downloads, launching, trophies, keymap, GPU list. No egui. |
| `crates/breach` | The egui app: screens, widgets, theme, background jobs, the cache. |

### breach-core modules

| Module | Job |
|---|---|
| `config` | `config.toml`: global settings plus per-game overrides, keyed by title ID. |
| `library` | Scans game folders. A game is a folder with `eboot.bin` or a `.zar` archive. Reads `sce_sys/param.json`, `icon0.png` and `pic0.png`. Read-only. |
| `runtime` | Finds the latest KytyPS5 GitHub release, downloads it, checks its SHA-256 and unpacks it into `<data>/runtime/<tag>/`. Keeps older versions for rollback. |
| `launch` | Turns settings into `kyty_emulator` flags and starts the process, optionally through a wrapper such as `steam-run`. |
| `compat` | KytyPS5's compatibility list (`kytyps5.github.io/data/compatibility.json`), cached in the data folder. |
| `trophies` | Reads a game's `trophyNN.ucp` and the emulator's unlock files (`_Trophies/<titleId>/trophies_<user>_<label>.json`). |
| `keymap` | The emulator's keyboard and pad binding format, with validation (the emulator aborts on a bad entry). |
| `gpu` | Lists Vulkan GPUs in the order `--gpu N` counts them, through the system Vulkan loader (`ash`). |

### breach modules

| Module | Job |
|---|---|
| `app` | App state and the message loop. |
| `jobs` | Background threads; results come back as `Msg` over a channel, so the UI thread never blocks on disk or network. |
| `screens/` | Library, Trophies, Controls, Settings. |
| `widgets/`, `theme` | Pills, switches, icons, colours and fonts. |
| `art`, `trophy_data` | Turn covers, backdrops and trophy icons into textures. |
| `cache` | Disk cache of processed art and trophy data (below). |
| `devshot` | Screenshot mode for development. |

## Folders

| Folder (Linux) | Contents |
|---|---|
| `~/.config/breach/config.toml` | Settings. |
| `~/.local/share/breach/runtime/<tag>/` | Installed KytyPS5 versions. |
| `~/.local/share/breach/emulator/` | The emulator's working folder: `_SaveData`, `_Trophies`, `_PipelineCache` and so on. It stays the same across runtime updates, so saves survive them. |
| `~/.local/share/breach/cache/` | The cache. |
| `~/.local/share/breach/compatibility.json` | Cached compatibility list. |

Game folders are only ever read.

## The cache

After each library scan a background job extracts, from each game's `sce_sys`:

- the cover (`icon0.png`, at most 512 px) and a small blurred backdrop (`pic0.png`),
- the trophy list, set icon and trophy icons (from `trophyNN.ucp`, 128 px).

They go into `cache/<titleId>-<hash>/`. The hash comes from the game's path, so two copies of one game don't clash. `meta.json` is written last and holds the sizes and modification times of the source files; an entry is used only when those still match. Entries for games that are gone are removed after each scan.

## Main dependencies

| Area | Crates |
|---|---|
| UI | `eframe` (wgpu, optional glow), `egui`, `egui_extras` |
| Gamepad | `gilrs` |
| Images | `image` (PNG) |
| Network | `reqwest` (blocking, rustls) |
| Archives | `zip`, `tar`, `flate2`, `zstd` |
| Data | `serde`, `serde_json`, `toml`, `sha2` |
| Files | `directories`, `walkdir`, `rfd` (folder picker), `open` |
| Vulkan | `ash` |
| Errors and logs | `thiserror`, `tracing` |

Fonts are Inter (UI) and Sora (headings), both under the SIL Open Font License, bundled in `assets/fonts/`.

## Rules the code follows

- Game folders are read-only, always.
- Tests don't use the network.
- No `unwrap()` on I/O or parsing in `breach-core`; errors use `thiserror`.
- No KytyPS5 source is vendored or copied (it is GPL-2.0). Facts about its formats and flags are documented where they're used, with the KytyPS5 commit they were checked against.
