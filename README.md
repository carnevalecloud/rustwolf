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

## Experimental LAN multiplayer (presence prototype)

Both players must use identical game data, map and mod configuration. Start the host:

```sh
WOLF_HOST=0.0.0.0:27015 cargo run --release -- /path/to/game/data 0
```

Join from another machine (replace the address with the host LAN IP):

```sh
WOLF_JOIN=192.168.1.10:27015 cargo run --release -- /path/to/game/data 0
```

Allow UDP port 27015 on the host's local firewall if necessary. For same-machine testing use 127.0.0.1. This experimental transport supports up to eight players, including the host. Remote avatars use existing guard artwork. Players initially share the normal map spawn. Player poses, host door states, existing enemy positions/animation/flags and pickup records (including dropped ammunition) are replicated. Joining clients can open doors using the normal Use control, fire a rate-limited pistol using Fire, and collect ammunition by walking onto its tile. Locked doors use the host's keys. The host resolves line of sight and damage; remote kills currently credit the host's score. Remote pistol ammo is tracked separately and displayed on the client. Clients do not yet animate their shots or receive individual enemy damage; host AI targets the host only. Existing actor collision occupancy is rebuilt on the client, but dynamic actor creation, pushwalls, other inventory items, level transitions and procedural seeds are not synchronized. World snapshot batches are best-effort and may arrive out of order. Both peers must run the same multiplayer branch revision. This is not yet playable co-op or deathmatch. No authentication, encryption or authoritative movement validation; use only on trusted LANs, not public internet. Menus and intermissions may temporarily interrupt presence updates. Android UI configuration is not implemented yet.

Run packet unit tests with `cargo test --lib multiplayer`.
