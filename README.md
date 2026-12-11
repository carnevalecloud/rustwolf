# Wolfenstein 3D in Rust

A port of the original DOS Wolfenstein 3D to Rust and SDL2, with desktop and Android builds.
It plays like the original by default; modern features are optional settings.

> **License / legal:** educational, non-commercial use only, under id Software's Limited Use Software
> License (see [`LICENSE`](LICENSE)). No game data is included: you need your own copy of the
> data files (e.g. the shareware `VSWAP.WL1`, `MAPHEAD.WL1`, `GAMEMAPS.WL1`, `VGAGRAPH.WL1`, ...).
> Not affiliated with id Software or ZeniMax.

## Run (desktop)

```
cargo run --release -- /path/to/game/data
```

The data folder can also be given with `WOLF3D_DATA`, or placed in `./data`.

## Features

- Faithful game logic: original fixed-point maths, actor state machine, AI, doors, push walls, secrets, all
  shareware levels, level tally, high scores, save/load, original menus and text screens.
- Digitized sounds, AdLib effects and IMF music through a built-in OPL2 emulation.
- Original look by default (4:3, classic 320x200 pixels, view size 15, original keys).
- Optional: modern resolutions and widescreen, chunky pixel sizes, fullscreen, key rebinding and a WASD
  preset, distance fog / lamp / muzzle-flash lighting.
- Android: touch controls, portrait and landscape, resizable picture, safe-area aware.

See [`PORTING.md`](PORTING.md) for status, settings, test hooks and the Android build
(`tools/build_apk.sh`).

## Status

Episode one of the shareware game is playable end to end. Not yet ported: the bosses of the later
episodes, attract-mode demos, gamepad support.
