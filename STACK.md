# Breach — Tech Stack

> Working name. A third-party desktop launcher for [KytyPS5](https://github.com/KytyPS5/KytyPS5).
> Design reference: the [**Breach** canvas](https://claude.ai/artifact/24wdkpKREqmtdi9cqSSZXN) (Library, Trophies, Controls, Settings).

## What Breach is (and isn't)

Breach is a **frontend only**. It does not contain or link any emulator code.

It does four jobs:

1. **Runtime manager.** Download the official KytyPS5 release for the user's platform, verify it, unpack it, and keep it up to date.
2. **Library.** Scan game folders, read game metadata and art, show compatibility status.
3. **Settings and controls.** Edit the options the user cares about, globally or per game.
4. **Launcher.** Turn those settings into `kyty_emulator` command-line flags and start the process.

Everything the emulator does at runtime is configured through its **CLI**, the same way the official Qt launcher does it (`CreateEmulatorArgs` in `src/launcher/src/mainDialog.cpp`).

---

## Decision: Rust + egui (eframe)

**Yes, the Breach design is buildable in egui.** Nothing in it needs a retained-mode or web UI. The parts that need care are listed below with how to handle them.

| Design element | egui approach | Effort |
|---|---|---|
| Full-bleed backdrop from game art | Downscale `icon0.png` (or `pic0.png` if present) to ~64 px, blur it on a background thread, upload once as a texture, stretch it with `painter.image`. Draw the dark fade on top as an `epaint::Mesh` with per-vertex colours. | Low |
| Pill buttons, outlines, rounded cards | `egui::Frame` with `corner_radius`, `Stroke`, `epaint::Shadow`. Make a small `breach::ui` widget set so the styles live in one place. | Low |
| Sora / Inter typography, 76 px title | Bundle the TTFs (both are OFL) and register them with `FontDefinitions`. | Low |
| Horizontal cover shelf with selection ring | `ScrollArea::horizontal()` with custom-painted tiles. Draw the ring as two rounded-rect strokes. | Low |
| List view (table) | `egui_extras::TableBuilder`. | Low |
| On/off switches | Custom widget, using the `toggle_switch` example from the egui demo as a starting point. | Low |
| Hover and press animation | `ctx.animate_bool_with_time` / `animate_value_with_time`. | Low |
| Paged settings with left menu | Plain state enum plus `SidePanel` and `CentralPanel`. | Low |
| Controller illustration | Ship an SVG and render it with `egui_extras` (resvg), or draw paths with the painter. | Low |
| Key and button rebinding capture | Keyboard and mouse from `ctx.input()`, gamepad from `gilrs` events, then "press a button…" modal state. | Medium |
| Flex-style wrapping at small window sizes | egui layout is simpler than CSS flexbox. Set a minimum window size (~1100×700) and use `egui_flex` or manual `ui.horizontal_wrapped` where needed. | Medium |
| Gamepad navigation of the UI (couch use) | Not built in. Map `gilrs` D-pad and stick input to egui focus movement and activation. Optional; do it last. | Medium–High |
| Accessibility | AccessKit is built into eframe. Label icon-only buttons. | Low |

**Why egui over the alternatives**

- **egui (chosen):** One language, small binary, fast iteration. Custom-painted look is natural, and the immediate-mode code maps directly onto the mock-ups.
- **Slint:** A good declarative fit for this design, but it adds a markup language and has licensing terms to read.
- **iced:** Elm-style architecture; custom styling is heavier and the API churns.
- **Tauri:** Could reuse the HTML mock-ups almost verbatim, but adds a webview, JavaScript tooling and a much bigger footprint for a frontend.

**Renderer:** use the eframe **wgpu** backend by default and keep the **glow** (OpenGL) backend as a build feature for old drivers or VMs.

---

## Crates

Pick the latest stable versions when the project starts and pin them in `Cargo.lock`.

| Area | Crate | Used for |
|---|---|---|
| UI | `eframe`, `egui`, `egui_extras` | Window, widgets, tables, image and SVG loaders |
| Gamepad | `gilrs` | Controller detection, rebinding, optional UI navigation |
| Images | `image` | Decoding `icon0.png` and trophy PNGs, downscaling and blurring backdrops |
| Data | `serde`, `serde_json` | `param.json`, trophy JSON, compatibility database, GitHub API |
| Config | `toml`, `directories` | Breach's own settings file in the OS config dir |
| Files | `walkdir`, `rfd` | Recursive game-folder scan; native "Add folder" dialog |
| Archives | `zstd` | Reading `.zar` (ZArchive) game dumps, see below |
| Network | `reqwest` (rustls) | GitHub Releases API, runtime download, compatibility JSON |
| Integrity | `sha2` | Verify runtime downloads |
| Unpacking | `flate2` + `tar`, `zip` | Linux `.tar.gz`, Windows and macOS `.zip` release packages |
| Background work | `std::thread` + `crossbeam-channel` (or `poll-promise`) | Scan, download and parse off the UI thread, then `ctx.request_repaint()` |
| Logging | `tracing`, `tracing-subscriber` | Breach logs and captured emulator output |
| Errors | `thiserror` | Typed errors in `breach-core` |
| Misc | `open` | Open folders and URLs |

---

## Project layout

```
breach/
├─ Cargo.toml                 # workspace
├─ crates/
│  ├─ breach-core/            # no UI, unit-testable
│  │  ├─ config.rs            # global + per-game settings (TOML)
│  │  ├─ library.rs           # folder scan, game entries
│  │  ├─ param.rs             # sce_sys/param.json
│  │  ├─ zarchive.rs          # read-only .zar reader
│  │  ├─ trophies.rs          # trophyNN.ucp parser
│  │  ├─ compat.rs            # compatibility database
│  │  ├─ runtime.rs           # download / verify / install / version
│  │  └─ launch.rs            # settings → CLI args, spawn, capture output
│  └─ breach/                 # eframe app
│     ├─ app.rs               # screen router, background job polling
│     ├─ theme.rs             # colours, fonts, spacing (from the canvas)
│     ├─ widgets/             # pill button, switch, cover tile, keycap…
│     └─ screens/             # library, trophies, controls, settings
└─ assets/                    # fonts, controller.svg, icons
```

Keep **all KytyPS5 knowledge in `breach-core`**. The UI crate only sees plain Rust structs.

---

## How each part talks to KytyPS5

### 1. Runtime manager

- **Source:** `GET https://api.github.com/repos/KytyPS5/KytyPS5/releases/latest`.
- **Assets:** one per platform. The current release has:
  - `KytyPS5-<date>-<hash>-Linux-x86_64.tar.gz`
  - `KytyPS5-<date>-<hash>-Windows-x64.zip`
  - `KytyPS5-<date>-<hash>-macOS-x86_64.zip`

  Match on the platform suffix, not the whole name.
- **Verify:** compute SHA-256 and compare it to the checksum GitHub publishes for the asset. The official updater checks SHA-256 too, so mirror its source for the checksum.
- **Install:** unpack to `<data_dir>/runtime/<tag>/`, then switch a `current` pointer (a small file or symlink). Keep the previous version so the user can roll back.
- **Detect the installed version:** run `kyty_emulator` with no arguments. It prints a line like `Release, clang-lld, ver = 0.3.0, git = 3057d08, date = …`, which is what the official launcher shows.
- **Platform notes:**
  - The release package also contains the official launcher. Breach only runs `kyty_emulator` and the libraries next to it.
  - On macOS the emulator may sit inside an `.app` bundle with `libMoltenVK.dylib` beside it. Resolve the binary path per platform.

### 2. Library scan

The official launcher looks in each game folder, recursively, for:

- **Directories** that contain `eboot.bin`.
- **`.zar` files** (ZArchive dumps) whose archive root contains `eboot.bin`. These are mounted read-only, so they never need extracting.

For each game it reads:

| UI field | Source |
|---|---|
| Title | `sce_sys/param.json` → `localizedParameters.<defaultLanguage>.titleName` |
| Serial (`PPSA01341`) | `param.json` → `titleId` |
| Game version | `param.json` → `contentVersion` |
| Firmware | `param.json` → `requiredSystemSoftwareVersion` |
| Cover / backdrop | `sce_sys/icon0.png` |
| Size | Directory size, or the `.zar` file size |
| Status (In game / Unknown) and notes | Compatibility DB (below), keyed by `titleId` |

**ZArchive:** KytyPS5 uses Exzap's `zarchive` library, which stores zstd-compressed blocks with a file tree. Breach only needs to list the root and read a few small files, so write a minimal read-only reader on top of the `zstd` crate. Check crates.io for an existing ZArchive reader first.

### 3. Compatibility database

`GET https://kytyps5.github.io/data/compatibility.json`. Cache it in the data dir and refresh it in the background.

### 4. Trophies

- Trophy packages are `trophyNN.ucp` files.
- **Container format:** big-endian, magic `0xB228C60A`, version `1`. The header has the total size, the entry count and the table-of-contents offset. Each entry holds a name, an offset and a length.
- **Inside:**
  - A trophy config JSON with an id, a grade (`P`/`G`/`S`/`B`) and a hidden flag for each trophy.
  - `tropmeta_<lang>.json`, which has the title and each trophy's name and description.
  - `tropNNNN.png` icons.

**Still to find out:** where the emulator stores **earned** state per user. Find this before building progress bars.

### 5. Launching

Build the argument list from settings and spawn `kyty_emulator`. The full list is in `kyty_emulator --help`, which comes from `PrintUsage()` in `src/main.cpp`.

Capture stdout and stderr into an in-app log view. The official launcher opens a terminal on Linux instead. The **"Close terminal automatically"** setting becomes "close the log when the game exits cleanly".

#### Settings → CLI flag map

| Breach setting | Flag | Notes |
|---|---|---|
| *(game)* | `--game <dir\|elf\|zar>` | Required |
| Screen resolution | `--screen-width <n> --screen-height <n>` | |
| User name / User ID | `--user-name <s>` / `--user-id <n>` | |
| Console language | `--console-language <0-29>` | |
| Microphone | `--mic <name>` | Omit for None |
| Audio output | `--audio-output TV\|AVReceiver\|SoundBar\|Headphones` | |
| 3D audio | `--audio-3d` | |
| DualSense lightbar | `--controller-color #RRGGBB` | Omit for Default |
| Vibration intensity | `--controller-vibration <0-100>` | |
| Speaker volume | `--controller-volume <0-100>` | |
| Keyboard player | `--keyboard-player <0-4>` | |
| Key / button bindings | `--keymap <Control=Input>` | Repeat once per binding |
| Present mode | `--present-mode Fifo\|Mailbox\|Immediate` | The emulator defaults to Mailbox, so always pass it |
| GPU | `--gpu <index>` | Omit for Auto |
| Vblank frequency | `--vblank-frequency <n>` | |
| Run in fullscreen | `--fullscreen` | |
| HDR display support | `--hdr` | |
| Auto-hide cursor | `--hide-cursor` | |
| Stretch to window | `--stretch` | |
| Readback (linear / tiled / storage) | `--readback-linear-images` / `--readback-tiled-images` / `--readback-storage-images` | |
| Accurate texture sync | `--sync-raw-image-buffers` | |
| Tessellation | `--tessellation` | |
| Occlusion queries | `--occlusion-queries` | |
| Relaxed shader float math | `--relaxed-shader-float` | |
| Native ray tracing | `--native-rt` | |
| Cache shaders | `--shader-cache` | |
| PS5 Pro mode | `--trinity` | |
| PSSR upscaler | `--pssr-upscaler Linear\|DLSS\|FSR` | DLSS needs `--dlss-folder`; FSR needs `--fsr-folder` (Windows) |
| Intel CPU compatibility | `--amd-cpu` | Despite the UI label, the flag is "AMD CPU instruction patches"; check the meaning before naming it in Breach |
| PS5 TSC rate | `--guest-tsc` | |
| Trophy notifications | `--no-trophy-notifications` | Pass when the setting is off |
| Notification duration | `--trophy-duration <5-10>` | |
| Show performance panel | `--perf-overlay` | |
| Skip boot logos | `--skip-notice-screen` | |
| Enable network | `--network-connected` | |
| Emulate PSN | `--emulate-psn` | |
| Vulkan / shader validation | `--vulkan-validation` / `--shader-validation` | |
| Shader logging + folder | `--shader-log-direction Silent\|Console\|File` `--shader-log-folder <p>` | |
| Printf output + file | `--printf-direction …` `--printf-output-file <p>` | |
| Command buffer dump + folder | `--command-buffer-dump` `--command-buffer-dump-folder <p>` | |
| Tracy profiler | `--profile` | |
| RenderDoc capture | `--rd` | |
| Submit GPU work every N draws | `--flush-draws <n>` | |
| DLC | `--addcont-dir <dir>`, `--addcont <label>[=<dir>]` | Later |
| Patches / cheats | `--game-patch <json>` | Later; the Patches button in the design |

Not surfaced in the design yet: `--no-splash`, `--vr`, `--dlss-preset`, `--playgo-hack`, `--launch-activity`, `--redzone` (Windows only), `--gpu-assisted-validation`, `--graphics-debug-dump`, `--spirv-debug-printf`, `--lod-stats`.

**Keep the flag map in one table in `launch.rs` and test it.** When KytyPS5 adds or renames a flag, it's then a one-line change. On startup, also parse `--help` from the installed runtime and warn when a flag Breach passes is missing.

---

## Breach's own settings

- Store them in TOML in the OS config dir: `~/.config/breach/` on Linux, plus the Windows and macOS equivalents from `directories`.
- One `[global]` table, plus one table per game keyed by `titleId` for "Per game" overrides.
- Do **not** write the official launcher's `Kyty.ini` (QSettings). An optional one-time import from it is a nice touch.

---

## Licensing

- KytyPS5 is **GPL-2.0**.
- Starting it as a separate process through its CLI does not make Breach a derivative work, so Breach can pick its own licence.
- Porting code from the KytyPS5 source (for example the trophy or ZArchive readers) would make that code GPL-2.0. Either write the parsers from the format descriptions above, or license Breach GPL-2.0-or-later to keep things simple.
- Don't ship KytyPS5 binaries inside Breach. Download them from the official releases at runtime.

---

## Build phases

1. **Skeleton:** eframe window, theme, fonts, four empty screens with top navigation.
2. **Runtime:** download, verify and install the latest release, show its version, launch a hard-coded game.
3. **Library:** folder scan, `param.json`, `icon0.png`, backdrop blur, shelf and list views, Play.
4. **Settings:** paged settings, the TOML file, the flag map, Global and Per-game.
5. **Controls:** keyboard and gamepad rebinding, generating `--keymap`.
6. **Trophies:** `.ucp` parsing and earned state.
7. **Polish:** compatibility DB, launcher self-update, gamepad UI navigation, packaging (AppImage / tarball, Windows zip, macOS `.app`).

## Open questions

- Where does the emulator store earned trophies per user?
- What exactly is the `--keymap` value format, i.e. the names for `Control` and `Input`? Check `configuration.cpp` and `inputMappingDialog.cpp` in the KytyPS5 launcher.
- Where does the official updater get its SHA-256: the GitHub asset digest, or a checksum file?
- Where is the emulator binary inside the macOS package?
- Final name: Breach, or another candidate (Pod, Tidal, Baleen, Krill, Abyss).
