<p align="center"><img src="assets/banner.png" alt="Breach"></p>

Breach is a desktop app for playing your PS5 games with the [KytyPS5](https://github.com/KytyPS5/KytyPS5) emulator. It keeps your games in one place, sets up the emulator for you, and starts games with one click.

Breach is only a frontend. The emulator itself is made by the KytyPS5 project; Breach downloads their official release and runs it.

## What it does

- **Library.** Shows your games with their covers, and how well each one runs according to KytyPS5's compatibility list.
- **One-click setup.** Downloads the KytyPS5 emulator from GitHub, checks it, and keeps it up to date.
- **Settings.** Change emulator options for all games, or just for one.
- **Controls.** Remap the keyboard, mouse and controller.
- **Trophies.** See which trophies you've earned in each game.
- **Controller friendly.** You can move around the library with a gamepad.

Breach never changes your game folders. It only reads them.

## Getting started

1. **Get Breach.** There are no ready-made downloads yet, so for now you build it yourself. See [docs/BUILDING.md](docs/BUILDING.md). On Nix it's one command: `nix run`.
2. **Install the emulator.** On first start, click **Install KytyPS5** in the library.
3. **Add your games.** Click **Add game folder** and pick the folder that holds your games. Breach finds game folders that contain `eboot.bin`, and `.zar` archives.
4. **Play.** Pick a game and press **Play**.

You need your own legally dumped games. Breach doesn't provide any.

## Where Breach keeps things

On Linux:

| What | Where |
|---|---|
| Settings | `~/.config/breach/config.toml` |
| Emulator, saves and trophies | `~/.local/share/breach/` |
| Covers and trophy icons (cache) | `~/.local/share/breach/cache/` |

The cache can be cleared any time from **Settings › About**.

## Platforms

Breach is built and tested on Linux. Windows and macOS are planned but untested.

## More

- [docs/BUILDING.md](docs/BUILDING.md): building, testing and packaging.
- [docs/STACK.md](docs/STACK.md): how Breach is put together.

## License

[GPL-2.0-or-later](LICENSE). Breach does not contain or link any KytyPS5 code.
