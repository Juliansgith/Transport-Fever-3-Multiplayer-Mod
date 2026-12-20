# TPF3-MP v1.5.2 candidate

This Windows candidate targets the December Steam update, **build 40464**
(Steam build ID **27439096**). For game build 40444, keep using v1.5.1.
Use matching launcher, mod and hook packages across the room.

## Changes for players

- The updated main menu can create and join a room. Automatic save
  loading defers the update announcement so it stays off the map.
- The line manager keeps clicks made while a line is being created and
  incorporates the game's updated ownership checks.
- Tram upgrades on existing town streets preserve the exact road curve.
  This prevents the game from rebuilding neighbouring houses and adding
  their costs to the bill. See [issue #236](https://github.com/Juliansgith/Transport-Fever-3-Multiplayer-Mod/issues/236).
- The Windows hook skips occupied memory regions during startup. The
  signature scanner uses the longest fixed byte sequence to find matches.
- The simulation gate handles the new speed and paused-tick paths. The
  ordering fixes for traffic, stops, passengers and cargo use the new
  executable layout. The save writer uses level 1 compression and a
  4,064-byte buffer on this build. Saved files use the game's format.

## Checks before release

The [40464 test record](../investigation/UPDATE_40464_2026-12-20.md)
describes the local runs. Two players on the same PC applied the same
town street upgrades. A $14,376 quote previously cost $248,424. A $19,167
quote cost $631,441. Both charges matched the preview after the fix.

The private build verification, CI on each branch, acceptance suite and
manual release checks remain gates for promotion. Remote construction previews
and native company-specific viewer hooks are unavailable on 40464.
Use a shared company for testing. The optional Big Maps
plugin still targets the older game. Leave it disabled on 40464.
No network protocol, bridge or server log format changed.

The compression change follows the project's existing save-fast work
based on silver2127's TPF2 Big Maps. See [contribution provenance](CONTRIBUTION_PROVENANCE.md).
