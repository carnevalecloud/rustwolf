# Fall of the Reich

An alternate-history Wolfenstein 3D campaign, using only the original game enemies, weapons, artwork and sounds.

## Episode 1: Escape from Eisenburg

1944. B.J. Blazkowicz is captured after a failed intelligence operation and imprisoned in Castle Eisenburg. The fortress contains records of a secret network of installations across occupied Europe. Escape, uncover the operation, and bring its evidence to the Allies.

- **E1M1 — Breakout:** Escape the cell block, find the keys and reach the elevator.
- **E1M2 — Lockdown:** The alarm has spread to the detention administration wing. Pass through the security offices and find a route deeper into the fortress.
- **E1M3 — The Barracks:** Explore interconnected sleeping quarters, storerooms and officers' offices; uncover a hidden cache and reach the elevator to the lower floors.
- Future maps: Beneath the Castle, The Armory, Interrogation, The Inner Keep, Classified, The Commandant, Forgotten Depths (secret).

## Build and run

From the repository root, with Python 3 and NumPy installed:

    python3 tools/fotr_build.py --validate
    python3 tools/fotr_build.py /path/to/your/Wolf3D/data
    cargo run -- --mod fotr /path/to/your/Wolf3D/data

The builder writes MAPHEAD and GAMEMAPS overlays from your own game data; it does not distribute or alter the original files. Remove any old generated VSWAP or GAMEPAL overlays from a prior FOTR prototype. Use FOTR without Infinite or Randomizer to experience the intended campaign.

This is a three-map development preview, not the finished six-episode campaign. Remaining maps in the original data are not replaced.
