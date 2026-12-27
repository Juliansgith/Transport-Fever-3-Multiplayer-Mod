# Testing in the real game

How a coding agent (or a person) drives real Transport Fever 3 games on
the development PC to test a change: two or more games in one room,
clicks and keys, Lua in the game's console, and the logs that say whether
it worked. The scripts are in [`tools/game/`](../tools/game/), for Windows
PowerShell 5.1. An agent with computer use can click the game itself
instead of through `gamewin.ps1`; everything else here still applies.

Read [AGENTS.md](../AGENTS.md) first. The real game is the last check, not
the first one.

## When to use the real game

Test with the cheapest layer that can catch the problem:

1. **`cargo test --workspace`.** This covers the protocol, the server,
   the hook's logic, and the mod's Lua against stand-ins of the game's
   API: `crates/tpf3mp-proto/tests/lua_mod.rs`, `lua_capture.rs`, and the
   fakes in `tests/lua/`. A behaviour change needs a test here anyway.
2. **The fake game.** `tpf3mp-rig --players 2 --server local` (the
   default `--game fake`) runs whole rooms without the game, and
   `tpf3mp-regress` runs the regression scenarios
   ([REGRESSION.md](REGRESSION.md)).
3. **The real game.** Use it for what only the game can show: whether a
   tool's proposal is captured and replayed in every game, whether the
   GUI looks right, and whether the worlds stay equal. It is slow (about
   five minutes to a room) and it can crash. Use it when the owner asks
   for a real-game test, or to prove a fix to something that failed in
   the game.

**The owner can test faster by hand.** Asking them to try something in the
game ("place a bus stop as P2, does P1 see it?") is often quicker than
scripting it. Say exactly what to do and what to look for.

For company or asset incidents, record each player's active company and
which company owns every edited asset. A shared-company test does not clear
an incident reported with players in separate companies; reproduce that
company and ownership arrangement.

## Rules

- **Only the games you started.** Other agents may be testing on the same
  PC. `room.ps1` refuses while any game, rig or server runs. Quit your
  own sessions first by PID; the script never stops existing processes.
- **Never the game install.** The mod goes into the game's per-user
  staging area. The game's own folder and Steam are never changed.
- **Never the production server.** Rooms here use the rig's throwaway
  local server (`--server local`).
- **Capture the game window, not the screen.** `gamewin.ps1 shot` copies
  only the game's own window. Computer-use screenshots show the whole
  desktop. Use them for clicking, and keep what they show out of logs,
  commits and reports.
- **Quit cleanly.** Use `quit.ps1`. A killed game uploads an "abnormal
  termination" report at its next start. If quitting times out, the script
  reports failure and leaves the process alive for diagnosis. A game whose
  room save is under way when its pause menu opens shows "Saving..." with
  Quit greyed until it runs on: the script resumes it and asks again
  (docs/HOOKS.md, "The game's pause menu").
- **Lua in the console can crash the game.** A Lua error inside an engine
  callback is fatal. One example is `api.engine.forEachEntityWithComponent`'s
  function. Wrap queries in `pcall`, read only, and never send commands
  from the console in a room's game. An invalid proposal can corrupt the
  engine without an error, and the crash comes later.

## Setup

Once per machine:

- Steam running, Transport Fever 3 installed, and the game started once
  by hand, so its per-user folder exists.
- Scripts run with `powershell -NoProfile -ExecutionPolicy Bypass -File
  tools\game\<script>.ps1 ...`, because this PC's execution policy blocks
  unsigned scripts.
- The paths are found automatically (`tools/game/env.ps1`). Override them
  with `TPF3MP_GAME_EXE`, `TPF3MP_GAME_LOCAL` (Steam's
  `userdata\<account>\3493540\local`), `TPF3MP_GAME_WORK` (default
  `target\game-runs`) or `TPF3MP_BIN` (default `target\release`, or
  `$CARGO_TARGET_DIR\release`).

Before each test:

```powershell
cargo build --release -p tpf3mp-testkit --bin tpf3mp-rig
cargo build --release -p tpf3mp-hook --lib
```

Build these as two commands: Cargo's `--bin` filter otherwise skips the hook's library and can silently leave an old DLL beside a new rig.
The rig loads `tpf3mp_hook.dll` from next to itself. A running game locks
that DLL, so quit the games before rebuilding it. **Rebuild the hook after
any change to `tpf3mp-proto`'s actions.** The hook checks the mod's
actions against its own copy of the schema, and an old hook refuses new
fields (for example "Link has no field owned"). The mod's Lua is
reinstalled by every `room.ps1` (without `-NoInstall`).

### Fixture saves

For pacing comparisons, pass `-NoZoom` to `room.ps1` to retain the save's
camera, and verify the host's console-close coordinates for the current
window. `-BatchPeriods '200,100' -BatchLimits '16,4'` selects experimental
native scheduling separately for P1 and P2; each list needs one entry per
player. These flags affect only the child games, not the rig's environment.
Swap the settings in a second run to distinguish scheduling effects from
host/guest and foreground/background differences. Keep periodic saves and
slow calls in the reported results. Shorter simulation calls alone do not
prove smoother rendering or lower CPU usage.

`-ReadyBudgets '0,1'` compares the optional measured presentation floor on the
second player with it disabled on the first. It also requires one value per
player and affects only those child games. Use equal batch periods/caps for
this comparison so the floor is the only policy difference.

On build 40464, `room.ps1` uses the 40464 native bundle by default.
If a modal window prevents the normal quit buttons from working, close
the developer console first. For an owned test process only,
`quit.ps1 -DesktopFromConsole -GamePids <pid>` invokes the desktop exit
callback used by the game. It discards unsaved work. Check for a save in
progress before using it.

For an ordinary main-menu start, use `room.ps1 -ManualRoom -Run <name>`.
It installs the mod and starts the local server, agents and games with the
same isolation checks, then prints their PIDs. It does **not** connect players,
create/join/start a room, load a fixture or type into the console. Do those
steps through the games' Multiplayer/Join a friend pages, then select a save
or generate a world normally. Quit the owned games with `quit.ps1` afterward.
The corresponding rig option is `--manual-room`.

For a real restart add `-RelaunchGuest 2` to `-ManualRoom`. After the guest
has played, quit just P2 with `quit.ps1`. Leave the host running. The rig
restarts P2 once, with the same identity and worlds, a new launcher and
a fresh game link. Read the new game PID from the second `p2 plays`
line of `rig.out`. Rejoin using the menu and the same invite. Confirm the
rejoined company, continue playing, then quit the replacement game and
the host. The rig refuses fake games, external servers and a host or
out-of-range player for this option. An abnormal exit fails the trial.

Success lines in `hook.log` include `save_ms` from the native save request
through moving the file, and `load_ms` from requesting the local load
until the game reports it is up. Network transfer and replay are separate.
Keep save intervals in frame statistics. For a rough comparison with
older hooks, the bracketed timestamps only resolve whole seconds.

Rooms start from a save in the game's `save` folder:

- `tpf3mp_fixture`: a plain map, 16 by 16 tiles, seed `tpf3mp`, the
  tutorial off, with the mod in its mod list. `tools\game\fixture.ps1`
  makes it: it installs the mod as `room.ps1` does, starts one game
  without the hook, has the console start that world with the mod and
  save it, and quits the game. It needs the console (`debugMode = true`),
  refuses while a game runs, and never overwrites a save; `-Name` saves
  under another name.

A fixture has to list the mod: the hook saves the room's world through
the mod's GUI, so a world whose save does not list the mod leaves the
host's save for the room unanswered (`hook.log`: "the game did not save
within 120 s"), and the guests never join. A save made without it is
mended by loading it with the mod added to its mods and saving it again
(`app.loadGame` with the save's details and `mods` extended, as
`tpf3mp/worldload.lua` does for the room).
- `tpf3mp_fixture3`: a loan, a road depot, two bus stations, Line 1, and
  no bus yet (the default).

For tutorial recovery, `fixture.ps1 -Tutorial -Name <fresh-name>` loads
the built-in tutorial with TPF3-MP in single player and saves it before
quitting. Start that save with `room.ps1 -Fixture <fresh-name>`. Verify
the native tutorial cleanup and unlocked construction/finance in both
games, then place a build and take a loan through the ordinary UI.

To make one by hand: set the world up, then run this in its console:

```lua
app.saveGame("tpf3mp_fixture4", function() print("@@saved") end, false, true)
```

### Accelerating a local simulation

`room.ps1 -Players 1 -ManualRoom -StepRate 10 -Run ai-speed` doubles
the rig's base rate from five to ten steps per wall second. The host can
still pause or select 1x, 2x and 4x. At the 4x button the target is now
40 updates a second, or 8x. The helper accepts the room protocol's
range of 1 through 240 steps/s. A high setting is a request. The
slowest active client, simulation cost and pending orders can limit it.
This passes the existing `--step-rate` setting to the rig's local room.
It leaves the native 200 ms update, action checks and checkpoints intact.
It changes no install, production server or launcher setting.

Measure what ran with `tools\game\pace.ps1 -Run ai-speed` (or add
`-Player 2` for the guest). `RequestedX` combines the base rate recorded
in the run directory with the HUD setting. It stays empty for older
logs with no base rate. `EffectiveX` uses only completed updates.
Each row spans the first and last complete
rolling checks after a load or speed change. It omits queued checks
that drain after a pause. The difference in completed
steps divided by five gives simulated seconds. Divide by the elapsed wall
seconds for the effective speed. Saves and stalls inside that span count.
Timestamps resolve only whole seconds. Use a long interval and compare
the same world and camera. Check agreement separately with `probes.ps1`
in a room with multiple games.

For the simulated duration of **two hours at 4x**, run
`tools\game\pace.ps1 -Run ai-speed -Target4xMinutes 120`. This is
144,000 completed updates or 28,800 simulated seconds after the first
check. Stop only when `RemainingSteps` is zero for one continuous
segment. `TargetAtStep` and `TargetWallSeconds` report the first
check that reached the target, even when reading the log later.
`EstimatedMinutesLeft` uses the full segment's average.
On a growing map, compare `RecentX` and `RecentMinutesLeft`.
They use the last five minutes or the whole segment if shorter.
`RecentSeconds` gives the actual span. It starts at the last complete
check at or before that five-minute boundary so a long stall counts.
Both estimates can round down. At a sustained 8x this takes about an hour. At 16x
(`-StepRate 20`, 4x in the HUD) it takes about half an hour. The helper
only reads the selected log. It never stops a game.

For a 24x target set `-StepRate 30` and select 4x. Leave the normal
16-update batch cap in place. On build 40464 a trial of 25-update
batches increased the longest gaps for at most four seconds gained over nearly six minutes.

A higher request can exceed the PC's capacity. It also gives an AI fewer
actions per game year, since its minimum action gap is in real seconds.
Loan timing and departures use the combined pace, but a fast stress test
does not establish the outcome of an ordinary 4x game. Keep a default-rate
control for that comparison.

## Starting a room

The helper waits for every game's main menu before typing the host's load
command, so a guest opening its window cannot interrupt that input. Console
typing stops without pressing Enter if focus changes or Windows rejects an
input event. Clear any partial console input before retrying; a returned
typing error is not evidence that the command ran.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\game\room.ps1 -Players 2
```

It:

1. installs the mod;
2. starts `tpf3mp-rig` with a local server and one game per player, 25 s
   apart (two games starting together can fail to set up their graphics);
3. waits until every game's hook has attached and the room's game starts;
4. waits until the host's `hook.log` says its main menu is up (the
   mod's `main_page.tl` served and the room begun on a menu frame), then
   loads the fixture in its console. A game that quits first, comes up
   without the mod's page, or is not at its menu after `-MenuWait`
   seconds (180) fails the setup; nothing is typed into it;
5. waits until the room has saved that world and the guests have loaded it
   from their main menus (with `-Players 1`, a game alone in its room, for
   measuring without a second game on the PC: until the host plays the
   room's world from step 1);
6. closes the host's console and zooms in. On a tall window the console's
   close button is elsewhere: `-CloseConsoleAt x,y` names it, in the
   coordinates of a half-size capture (`gamewin.ps1 shot`).

It ends by printing:

```
run: C:\...\target\game-runs\run-1001-1042
games: p1=47320 p2=43256
```

Keep both lines. Every other script takes the run's name (`-Run
run-1001-1042`) and a game's PID (`-GamePid 43256`). p1 hosts the room.
The others joined with its invite, and each plays for its own company once
it founds or joins one.

What is where:

| path | what |
|---|---|
| `<run>\rig.out` | the rig: invite, `(game pid N)`, room started, what each agent heard |
| `<run>\pN\hook.log` | player N's hook and mod: actions handed and applied, refusals, saves, probes |
| `<game local>\crash_dump\stdout.txt` | the game's own log, **shared by every game on the PC**: console output, Lua errors, crashes |
| `<game local>\save\tpf3mp_room_*.sav` | internal snapshots; stale files are cleaned up after their owner process exits |

## Driving a game

`tools/game/gamewin.ps1 <command> ... -GamePid <pid>` brings that game to
the front (it refuses and sends nothing when it cannot), then:

| command | does |
|---|---|
| `shot <name>` | saves the window at half size to `<work>\<name>.png` |
| `click x y`, `rclick x y` | clicks |
| `move x y` | moves the cursor: a tool's preview, a tooltip |
| `drag x1,y1 x2,y2` | press, move, release: a road, a track, an area |
| `scroll x y -Clicks n` | the wheel; n > 0 zooms in |
| `key {ESC}` | keys in SendKeys syntax: not for text fields |
| `vk 0D 1C` | one key as a keyboard sends it (here Enter) |
| `hold 44 20 -Clicks 600` | a key held down (here D, panning right) |
| `text Rival` | typing into a focused text field |
| `console '<lua>' [-Open]` | one line in the developer console |

**Coordinates are a capture's.** A capture is half the window's size,
frame and title bar included. Take a `shot`, read the point off the image,
and click it. The coordinates in the scripts and below were read from a
window of 2582×1496 (captures of 1291×748). With another size, read them
again from a shot. With computer use, click what you see and skip the
conversion.

Things learned the hard way:

- **A loaded world takes the keyboard from the console.** The console
  stays open through a load, but what is typed afterwards no longer
  reaches its input line. Close it and open it again (its key) first;
  `fixture.ps1` does.
- **Hover before clicking a build tool.** The game places at the last
  position it saw the cursor move to, so `move`, wait about a second, then
  `click`. `tools/game/tool.ps1` does this.
- **Enter in a text field needs `vk 0D 1C`.** SendKeys `{ENTER}` does not
  reach the game's text fields.
- **A remote desktop session steals the foreground.** While someone
  watches over Chrome Remote Desktop, its sharing bar keeps the front and
  no click reaches the game. Wait until they leave.
- **Menus differ per company and year.** A fixture from 1900 offers 1900's
  vehicles and tools.

Some places in `tpf3mp_fixture3`, after `room.ps1`'s zoom, in a 1291×748
capture (check with a shot first):

| what | where |
|---|---|
| the road menu's tools tab | road menu `645,708`, then tab `626,578` |
| its tools: tram, bus lane, crosswalk, barrier, trees, lock, lane arrows, traffic lights | `343,652`, `430`, `515`, `600`, `690`, `775`, `860`, `945` (same row) |
| a point on the east road; the main crossing | `850,409`; `606,380` |
| the depot, north and south stations (scenario build spots) | `885,432`; `662,195`; `590,562` |
| the 40420 pause menu's Quit; then Return to Desktop | `314,726`; `1177,726` |

## The console

`tools/game/console.ps1` runs one line of Lua in the GUI's Lua state and
prints the game's output for it. Every game writes to the same
`stdout.txt`, so print a marker: lines with `@@`, and Lua errors, are what
it shows.

```powershell
tools\game\console.ps1 -GamePid 43256 -Open -Lua 'print("@@player", api.engine.util.getPlayer())'
tools\game\console.ps1 -GamePid 43256 -File query.lua   # quotes survive in a file
```

- Use `-Open` only when the console is closed. It toggles the console.
- A query shows the last 60 matching rows. Use `-AllRows` to capture
  a longer survey. Give the query a distinct `-Tag` when two games
  share the log. `-CompanyReport` always checks the full report.
- Multi-line files are joined into one line, and `--` comment lines are
  dropped. Avoid `--` comments at the end of a line.
- Useful reads: `api.engine.util.getPlayer()` (the GUI follows the
  player's company), `api.engine.getComponent(id,
  api.type.ComponentType.X)`, `game.interface.getEntity(id)`, and the
  systems under `api.engine.system`. [HOOKS.md](HOOKS.md) says which Lua
  state sees what.
- The hook's own Lua functions are in `tpf3mp_native` (HOOKS.md). Read
  them; do not drive the room through them.

For a local AI trial on build 40464, pause after the intended number
of game months and let orders settle. Use the actual rig PID. Capture
the line journals and headquarters on the same game clock with

```powershell
tools\game\console.ps1 -GamePid 43256 -Open -CompanyReport |
  Set-Content -Encoding UTF8 .\accounts.txt
tools\game\companies.ps1 -Report .\accounts.txt -AfterYears 25 |
  Format-Table Company, Value, Debt, Operating, Active, Paying, ConnectedLines
```

The first command runs both read-only queries in one console call.
Keep the console in focus until it returns. Both commands check for
consistent clocks, distinct services, complete journals, matching
accounts and a valid reference. Save the original tab-separated rows.
The second command needs only the file. The optional `-AfterYears`
requires that many elapsed game years on a fresh start. Omit it on
older saves. `Active` counts lines with a vehicle and no reported issue.
`Paying` counts those with a positive trailing result. `ConnectedLines`
and `ConnectedStops` describe the largest connected passenger network
by number of services, then stops. `SharedStops` counts distinct transfer
points across all such networks within the company. For a separate
headquarters check, substitute `-File tools\game\company-value.lua`.

The headquarters call always describes the active company. The script
checks that company's assets against the sum of its constructions'
build costs and its vehicles' depreciated values and checks the balance
and loan against the accounts. Each `@@assets` row gives the seat,
balance, debt, vehicle count and value, construction count and value,
then estimated company value (balance plus assets less debt). Keep the
`@@reference`, `@@time` and `@@complete` rows with the results. Discard
partial output or any sample with `@@issue`. This is a read for the
tester. Opponents never get this access to one another's books.

Use `tools/game/company-lines.lua` the same way for service details.
`@@clock` must match `@@time` and the accounts must agree. Check
`@@lines` against the number of `@@line` and `@@calls` records. The
ordinary `-File` command displays only the last 60 lines. For a
large network use `-CompanyReport` or read the complete marked block
in stdout. Each line gives its
company, line id, name, vehicle count, 12-month profit and income,
used and available capacity, round time and issue count. Line profit
excludes separate facility bills. For a company's operating result,
use `@@operations`. The 12-month net must equal the sum of vehicle
running costs, infrastructure, income and vehicle maintenance, in
that order with costs negative. This includes vehicles outside the
current lines. Purchases, loan payments and construction are separate.
Calls identify passenger, cargo and
empty services with their actual station groups. Only join passenger
services with assigned vehicles, no issues and a common group. This
counts possible connections without assuming anyone transferred.
Orders can finish while paused. Recheck if the snapshots disagree.

## Did it work in every game?

Look at the hook logs, not only the screen. For one action, the acting
player's `hook.log` says `handed the player's action N to the room` (or a
refusal, with why), and **every** player's says `the game applied the
room's actions between simulation updates`. Things worth grepping for:

| line | means |
|---|---|
| `handed ... to the room` | captured and sent |
| `refused`, `... in multiplayer yet: ...` | the mod refused it in a room, and says why |
| `not applied: ...` | a game could not replay an ordered action: a bug, as the worlds now differ |
| `Diverged`, `diverged` | the room's checkpoint found the worlds differ |
| `saved the world for the room` | the room took a save; guests and late joiners load it |
| `Lua error`, `attempt to` (in stdout.txt) | a script failed |

`tools/game/tool.ps1 -Run <run> -GamePid <pid> -Item <menu item> -At
<point> [-To <point>] -Shot <name>` uses one tool and prints every
player's new log lines. Then shoot every game (`gamewin.ps1 shot` with
each PID) and compare.

### Do the games agree?

On 40464 the mod logs a rolling world check at each checkpoint. The
signature covers the network, constructions, lines, vehicles, economy,
towns and people over the stated range of simulation steps. Timing and
work remaining in a frame can differ locally.

```powershell
tools\game\probes.ps1 -Run v160fleet01 -Participants '1,2'
tools\game\probes.ps1 -Run v160fleet01
```

Use the first command while a third game is still in the menu. Use the
second once everyone has joined. It checks every shared window, including
the two original players' windows before a late join. It needs at least
one window in common across all selected players in the latest world.
A save load starts a separate comparison keyed by its step and save hash.
The game can renumber entities after a load (see PROTOCOL.md, Snapshots).
The tool reports changes from the previous live run separately. It checks
the entire replay against peers loading the same file. Gaps, conflicting
duplicates, inconsistent save loads, malformed checks and mismatches
fail. For older logs it also understands the per-lane determinism probe.
Use a single world per run.

For active vehicle trials with the v1.6.0 hook, enable the free-ID trace
(default on) and set TPF3MP_HOOK_ROAD_ENTRY_DIGEST=1 on every game before
launch. A road recorder also enables the digest. Add -Native to the
commands above to check each free-ID queue and road-entry set and order
alongside its rolling window. Missing native samples fail this check.
For example, the Newlyn late join had a different queue 3,950 steps
before the first rolling alarm. To record the allocator operations leading
up to a particular checkpoint see HOOKS.md, The free-id trace.
Check the game date, actual vehicle activity and each ordered action in
addition to the checksum results.

For a company or vehicle incident, keep the event-boundary lines from each
`hook.log`: `company-event`, `assign-vehicle`, `buy-vehicle`,
`bulldoze-construction` and `action-event`. They identify the sender's
company transition, each vehicle/line assignment and its outcome, purchase
model order and resulting IDs, and the construction actually resolved by a
bulldoze. Compare canonical vehicle/line IDs across games; native entity IDs
are local to each game. `owner=none` means no owner component/value was
present, while `owner=unavailable` means the optional read could not be
completed. These records contain no player key, invite, password or seal.

### Next desync trial

Use a fresh local two-player room with the candidate hook and mod, starting
through the ordinary launcher flow. Keep both `hook.log` files from the
beginning of the room; compare the same checkpoint steps, not just the final
world. Each player builds roads and tracks, buys and assigns a vehicle, then
replaces a vehicle and uses it in another ordered action. Keep vehicles and
traffic active at both 1x and 4x rather than waiting in an empty world. A
first 30–45 minute session can expose a failure but is only a bounded first
stage. For the longer acceptance run, cover more than 42,600 room steps
after the shared load (twice the earlier 21,300-step lane symptom), at least
60 in-game days, and a rejoin from the room's save followed by another
vehicle action. Read the actual step numbers in both logs; elapsed wall time
and game days alone do not establish this coverage. The pass condition is
that every ordered action applies in both games, every overlapping checkpoint
digest agrees, and no canonical vehicle or line id changes merely because
its entity was replaced or briefly omitted from a game list. This is the
ordinary-start evidence for PLAN.md's Test A; the offline Lua tests establish
the injected read-error behavior only. Do not inject component-read failures
in the real game to test that failure path.

If a checkpoint differs, preserve both complete logs and run
`tools/lane_diff.py` on the resulting lane dumps. Compare the `free ids: step`
lines at the earliest differing checkpoint and the `free operations:` burst
in both logs. A `complete=false` burst, missing peer interval or omitted log
lines leaves the native operation order unproved; rerun with capture intact
before changing an engine sort. Do not infer the first cause from a later
vehicle position difference alone. A game already past the requested
samples can still log allocator history for a recent divergence. Look
for the matching incident header in both logs. No new lane dump can
be made for those past steps. On a shared reload check for a slow
player being demoted during loading, then compare both replay logs.
Reports more than 30 seconds apart can miss the server's voting
deadline even when both games log a rolling signature.

## Investigating without the room

To see what a change would send without letting the games apply it,
patch **only the installed copy** of the mod in the staging area. For
example, log the proposal and `error("dry run")` before it is sent.
Reinstall the repository's mod afterwards (`room.ps1` does). Never commit
such a patch.

## Quitting

```powershell
tools\game\quit.ps1 -GamePids 47320,43256
```

This closes the window, then clicks Quit and Return to Desktop. A game
still running a minute later is reported as a failure and left alive. The rig stops on its own
once its games have exited. If it does not, stop it by the PID in
`<run>\rig.pid`.

## Reporting

Say what you ran (the run's name, the fixture, which players acted) and
what each player's log said. Give the probe result, and attach the shots
that show it. Say plainly what you did not test in the game.

## Checking the helpers without launching a game

Run `powershell -NoProfile -ExecutionPolicy Bypass -File tools/game/test-tools.ps1`.
It parses every helper and exercises probe comparison on synthetic logs. A
missing sample inside the overlap, unreadable lane or conflicting duplicate
fails the comparison. A shorter overlap is reported explicitly; it is not
proof about steps outside that overlap. Room setup succeeds only when every
game reports loading the shared snapshot, and never loads the fixture into a
guest as a fallback. These checks do not replace a fresh end-to-end game run.
