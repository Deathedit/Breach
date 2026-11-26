# Building Breach

## With Nix (recommended on NixOS)

```sh
nix run              # build and start Breach
nix build            # build into ./result
nix develop          # shell with cargo, clippy and the runtime libraries
```

The flake is `x86_64-linux` only. The package wraps the binary with the Vulkan, OpenGL, Wayland and X11 libraries it loads at runtime, and installs `assets/breach.desktop`.

Flakes in a git repository only see tracked files. If you add a source file, `git add` it (or `git add -N`) before `nix build`, or the build fails with "file not found for module".

## With cargo

You need a recent stable Rust toolchain (edition 2024) and:

- `pkg-config`
- `libudev` development files (for gamepad support through `gilrs`)
- a Vulkan loader and driver (the default renderer is wgpu)
- on Linux, Wayland and/or X11 client libraries

Debian/Ubuntu example:

```sh
sudo apt install build-essential pkg-config libudev-dev libvulkan1 libxkbcommon-dev libwayland-dev
```

Then:

```sh
cargo build --release -p breach
./target/release/breach
```

### OpenGL instead of Vulkan

For old drivers or VMs without Vulkan, build with the glow backend:

```sh
cargo build --release -p breach --features glow
```

## Running the emulator on NixOS

The official `kyty_emulator` binary is a generic Linux build and can't run on NixOS directly. Breach's `launcher.wrapper` setting picks `steam-run` automatically when it is on NixOS and `steam-run` is installed. Set the wrapper yourself in `config.toml` to use something else, or `[]` for none.

## Checks

All three must pass before a commit:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Or all of them at once, the same way CI does (`.github/workflows/nix.yml`):

```sh
nix flake check -L
```

That builds the package with the whole test suite, runs clippy with `-D warnings`, and checks formatting.

Tests never touch the network. Some tests need real game files or a GPU and are `#[ignore]`d; run them with `cargo test -- --ignored`.

## Environment variables

| Variable | Effect |
|---|---|
| `BREACH_CONFIG` | Use this `config.toml` instead of `~/.config/breach/config.toml`. |
| `BREACH_DATA_DIR` | Use this data folder instead of `~/.local/share/breach`. Use a scratch folder when testing with fake trophy or unlock data. |
| `RUST_LOG` | Log filter, e.g. `RUST_LOG=breach=debug`. |

### Screenshot mode (development)

Breach can start on a given screen, take a screenshot and exit. This is how UI changes are checked.

| Variable | Effect |
|---|---|
| `BREACH_SCREENSHOT=out.png` | Save a screenshot here and exit. |
| `BREACH_SCREEN` | `library`, `list`, `settings`, `trophies`, `controls` or `controls-pad`. |
| `BREACH_SCREENSHOT_AFTER` | Seconds to wait first (lets art and trophies load). |
| `BREACH_SETTINGS_PAGE` | Settings page index. |
| `BREACH_SETTINGS_GAME` | Open Settings for this title ID (e.g. `PPSA01341`). |
| `BREACH_AUTOPLAY=1` | Launch the selected game. |

## Packaging

- **Nix:** `packages.default` and `apps.default` in `flake.nix`.
- **Desktop entry:** `assets/breach.desktop`.
- AppImage, Windows and macOS packages are not done yet.
