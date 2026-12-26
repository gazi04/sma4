# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

A frame-accurate Rust reimplementation of Super Mario Advance 4 (GBA), hosted in Bevy. No game
data is in the repo: `sma4-extract` turns the user's own ROM (Europe AX4P rev 0 only) into
`assets/extracted/` (git-ignored, never commit or share it), and the game reads only that.

## Commands

```sh
# Extract assets (re-run whenever an asset/level file format or extractor changes; the level
# files carry a magic like "SMA4LV15" and fail to load when stale)
cargo run --release -p sma4-extract -- "/home/gazi/Downloads/Super Mario Advance 4 - Super Mario Bros. 3 (Europe) (En,Fr,De,Es,It).gba"

cargo build --release -p sma4-bevy           # binary: target/release/sma4
target/release/sma4 --level 82 --spawn-col 26 --form 1   # level by hex id, debug start
target/release/sma4 --level 82 --script "-120 RA20 R60" --screenshot target/shots/x.png

cargo test --workspace                       # all tests
cargo test -p sma4-core water                # tests matching a name in one crate
cargo clippy --workspace --all-targets
```

- Script tokens: button letters (`R L U D A B`, `-` = none) followed by a frame count. Scripts
  shorter than ~100 frames exit before the screenshot is written.
- Other debug flags (see `USAGE` in `crates/sma4-bevy/src/main.rs`): `--spawn-row`, `--form 0-6`,
  `--place <hex type>@<col>`, `--hit <col>,<row>`, `--no-enemies`, `--map`, `--lives`,
  `--cleared`, `--behind`, `--viewer`, `--spade`, `--streak <n>`, `--title`, `--ending`,
  `--world <1-9>` (start on that world's map), `--map-bro <col>,<row>` (the map's Hammer Bro on a cell), `--map-airship <col>,<row>`, `--map-at <col>,<row>` (Mario on
  a map cell), `--map-return <lock>` (back on the map from a clear, opening that fortress lock), `--items <hex,...>` (inventory; `Q` is L in scripts), `--progress <n>` (game
  beaten: the Advance Coin).
- Level ids: 1-1 0x22, 1-2 0x4B, 1-3 0x0C, 1-4 0xD2, 1-5 0x82, 1-6 0xD1, fortress 0x1CB,
  1-5's sky room 0x154, Hammer Bro arenas 0x4E / 0x4F. World 2: 2-1 0x189, 2-2 0x5B, 2-3 0x18D, 2-4 0x190, 2-5 0x18B, the sun's desert 0x59.
- Ghidra: `tools/ghidra/run_headless.sh --export` re-exports decompiled C to
  `tools/ghidra/export/functions/<addr>_<name>.c` (git-ignored). Functions reached only through
  pointer tables are missing until registered: `run_headless.sh --ptr-tables <table hex> <count>`.

## Architecture

- `sma4-rom`: ROM access, BIOS decompressors, GBA tile formats, level/enemy-list tables.
- `sma4-extract`: runs the ROM's own level loaders and draw routines in Unicorn (`emu.rs`,
  `Machine::call`) and writes assets. Per-level extras are hooked in `main.rs` by level id.
- `sma4-assets`: file formats shared by extractor and game (`LevelAsset` = metatiles, solidity,
  block rules, enemy list with extra bytes, junction/pipe exits, slopes, water ids, camera
  settings, atlas). Changing a format means bumping its magic and re-extracting.
- `sma4-core`: all game logic. Deterministic, integer only, no Bevy; `Game::step` = one GBA
  frame. Units follow the ROM: positions in 1/256 px, speed bytes in 1/16 px/frame (stored ×16).
- `sma4-bevy`: window, input, rendering from the extracted sheets; reads `Game` state each frame.

Conventions:
- Every ported behaviour cites its ROM routine/table address in comments, and findings go to
  `docs/re-notes.md`. README describes each feature as the player sees it; update both.
- The port's player moves *after* its speed update, the ROM *before*, so port positions lead the
  ROM by one frame while speeds line up. Water code compensates (`Player::seen`).
- The vertical camera is the ROM's (`camera_zones.rs`); Bevy centres the GBA view on it, and
  taller windows show more above.
  Background parallax is computed from the GBA camera (`Game::camera()`) and anchored at
  the GBA screen's corner, then continued over the rest of the window.

## Checking against the ROM

Behaviour is verified frame by frame by running the ROM's own routines next to the port: a
temporary `#[cfg(test)]` module in `crates/sma4-extract/src/main.rs`, with `sma4-core` added
as a dev-dependency. Load a level with `level::extract`, set the solidity thresholds and the
player/object pointers (0x03007818, 0x03007820, 0x03007848) in emulated RAM, then call the
mains each frame and diff against core. Remove the module afterwards and restore
`crates/sma4-extract/Cargo.toml` and `Cargo.lock`.

## Rules

- Never run `git commit`; the user commits.
- When asked to "stage and write a commit message", do only that.
