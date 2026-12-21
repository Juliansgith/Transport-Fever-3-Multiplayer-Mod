# TPF3-MP v1.6.0 candidate

Use matching Windows launcher, hook and mod builds with the December
Steam release of Transport Fever 3 (40464, build ID 27439096).

## Players

- Teammates see roads, tracks, stops and buildings in 3D while you
  plan them. You can both plan at once. Cancelling clears the preview.
- Your company determines which routes the line manager highlights
  on the map. The manager lists your lines and depots.
- Parallel Tracks gets the result of the ordered build. A successful
  group of tracks no longer causes one duplicate retry per track.
  See [the four shared mods tested](MODS.md#shared-mods-on-windows-steam-40464).
- New holiday and Deluxe balloons are suppressed in multiplayer. Each
  player's local timer could create them at a different step during a
  late join, changing which IDs were available to traffic. Balloons
  already in a save are left alone.
- Founded companies pay the loan charge shown in the finance window
  over the full term. Each loan has its own payment date. Older saves
  keep the balance already booked and credit interest already paid
  against future charges. There is no retroactive refund.
- When you buy vehicles from the line manager, the depot search uses
  your company. In the Alford test a freight company could buy a truck
  directly from its line without first choosing a depot by hand.
- Choosing a room save refreshes the local file list. The launcher
  hides temporary room transfers in the picker, preserves spaces in names
  and handles mixed-case save extensions.
  If several files match, it asks you to choose a unique name. This
  addresses reproduced cases related to [#197](https://github.com/Juliansgith/Transport-Fever-3-Multiplayer-Mod/issues/197).
  The reported save was unavailable.
- The pause menu hides temporary transfers. Accepting the suggested
  name in Save Game now keeps a personal copy after you quit.
- The game bar explains why unsupported junction edits were blocked.
  You can still change a double-slip switch.

## Performance

- The traffic hook reads neighbouring fields together. The rolling
  sync check reuses work within a tile. On a 66-vehicle save, road
  insertion at 4x on the host took 0.26 microseconds per entry, down
  from 0.32. Both games kept up at 1x and 2x. They fell behind at 4x
  on the same PC. The [measurements](../investigation/FLEET_PERFORMANCE_40464_2026-12-20.md)
  include the slower guest, frame times, memory, saves and loads.

## Testing

- Three local players ran passenger buses, a train and freight trucks.
  After a guest restarted, all three agreed over 42,922 steps and
  859 checkpoints. This covered replacement, reassignment, a new stop,
  a double slip and a road crossing.
- Big Maps stays disabled on this build. A forced game termination
  and a comparison across different PCs remain untested.

## Tools

- The local test rig can restart a guest once with the same identity.
  Its comparison tool checks earlier play and replay against the matching
  shared save, including periods with fewer players.
- The update tool reports omitted native targets and changes in game
  script commands and event subscriptions for review.
- Saves and loads report elapsed milliseconds. Traffic recordings start
  afresh on a shared load. See the [40464 game results](../investigation/UPDATE_40464_2026-12-20.md).
