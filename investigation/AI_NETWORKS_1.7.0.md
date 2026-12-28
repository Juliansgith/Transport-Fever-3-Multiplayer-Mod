# Building and financing a network in v1.7.0

This follows [the earlier single-company tests](AI_ECONOMY_1.7.0.md).
The question is whether Normal and Hard can build useful connections
and cover the bank payments along the way. A profitable final year can
hide an earlier overdraft. A company with several lines may have few
connections between them.

For the current offline comparison, see [Small-map results after the changes](#small-map-results-after-the-changes).
The game sessions below predate those changes.

## Ordinary starts on Steam build 40464

The host created competitive rooms through the game's menus on the
[local Windows rig](../docs/GAME_TESTING.md). The host left its own
company idle and added Normal, then Hard. The AI companies started
without cash, stations, depots or vehicles. No money or assets were
added for the test. The map used seed `DosDPmhvhl`, temperate Europe,
1960, medium 1:4, normal economy, 16 towns and 13 industries. Reruns
from the same seed test specific failures. They are not independent
samples of map difficulty. Seat identities, traffic and order timings
can vary between starts.

The first offer taken on this map was 5 million over 48 months.
The 4% fee covers the term. The bank takes 104,167 in principal and
4,167 in interest each month before the final adjustment. This leaves
about 1.3 million per year to cover from cash and operating income.

### What the first control exposed

Both operators found Fordingbridge to Kirkby-in-Ashfield. The startup
stagger had elapsed during loading, before either could play. The game
charged about 582,000 for the first depot against a 250,000 estimate.
At month 35 Hard had four positive line journals totalling 1,611,892
and a balance of **−114,922**. The journals excluded station and
depot upkeep. In the first full financial year the two depots and
eight stops cost Hard 441,504. A single two-sided roadside stop
incurred two charges. At this date two new stops and one depot cost
roughly 160,000 a year before any bus ran.

Normal had 614,877 at that same check. Both cleared the loan, and both
had four lines around year six. Additions since this control include
starting the stagger when the world is playable, pricing facilities at
the year's rates, counting their annual cost once in the company books
and checking a route from an existing depot before building another.

### Failures during accelerated testing

- At a measured 8×, Normal opened four routes with four stops and
  one depot. Hard ran a low-earning Dronfield loop, added a bus to it
  and sold a bus on the profitable Aspatria route during one light
  return. The lowest observed Hard balance was **−76,566**. Both
  eventually cleared the loan. The planner now compares the available
  buses on a route, checks a short loop's actual earnings and watches
  a profitable line through a full round before downsizing for low load.
- At a requested 16×, Hard opened East Cowes to Faversham and Kidsgrove
  using one depot. Eight payments had already fallen due by the first
  assignment. A later order put a third bus on the first route for
  eight waiting passengers when cash was only 1,148,185. The lowest
  observation was **−320,903**. Repeat orders now consider the observed
  timetable and the maximum cumulative payment gap over the next year.
  Normal spent 194 real seconds examining a prospective railway before
  rejecting its return. There were 72 terrain requests. A read could
  wait for a long queue of releases even without an intervening order.

The 4× control used read-only finance and service queries. Subsequent
runs also logged the company reports already delivered to each driver
(`RUST_LOG=info,tpf3mp_agent::ai::books=debug`). A minimum from those
observations can miss a shorter dip. Normal's long railway survey, for
example, included no intervening company observation. The operating
estimate subtracts current annual facility charges from the trailing
twelve months of line profits. Loan payments and capital purchases are
separate. All amounts are in game currency.

### Timing method

Use `tools/game/pace.ps1 -Run <run> -Target4xMinutes 120`. Within one
speed interval, 144,000 updates *after* the first complete checkpoint
equal 28,800 simulated seconds. Stops for saves count against the
measured rate. Checkpoint times resolve whole seconds. A game year
here is 7,305 updates. Game speed increases the number of 200 ms
updates completed per wall second. Action gaps stay at 20, 5 and 1
real seconds for Easy, Normal and Hard. An accelerated test puts more
pressure on the startup and can change the outcome.

The first 4× segment covered 8,810 simulated seconds in 2,202 seconds.
The first 8× segment covered 6,700 in 837. Some test and build jobs
shared this PC during the trials. Interpret these as end-to-end times
specific to this rig and world.


### Matched starts with a 16× request

Each row uses one actual game as the driver and two opponents. The
first interval starts at step 50 and reaches its target at step 144,050.
All completed world checks in the longer session are consecutive. With
only one game these runs cannot establish agreement with a second PC.

| Version tested | Time for 144,000 updates | Effective rate to target | Checks in whole run | Years at stop |
| --- | ---: | ---: | ---: | ---: |
| First attempt | 36m 05s | 13.30× | 3,370 | 23.07 |
| Even batches and earlier reads | 31m 53s | 15.05× | 3,132 | 21.44 |

The second version grouped a 50-update window into 13, 13, 12 and 12
where possible. It let questions read the current view during release
read-ahead and reduced the number of terrain requests. Over the first
240 seconds the share of still frames in the motion counters fell
from 11.0% to 1.2%. The average of the frame rate reports rose from
86.2 to 115.6. In the later game more work accumulated behind a pending
action, bringing back short batches. These runs also include changes
to AI planning and different amounts of traffic. They cannot isolate
the contribution of any one change.

| Run | Firm | Lowest sampled cash after borrowing | End cash | Lines | Buses | Annual operating estimate at stop |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| First | Normal | 228,378 | 64,444,189 | 7 | 29 | 6,332,965 |
| First | Hard | −320,903 | 39,364,801 | 8 | 40 | 6,552,057 |
| Even | Normal | 479,361 | 85,609,105 | 13 | 58 | 9,720,780 |
| Even | Hard | 365,927 | 99,446,411 | 18 | 98 | 12,786,421 |

These are snapshots at different stopping dates. The estimates use the
last reported facility cost, which can predate the final pause. All four companies
repaid their loans. The earlier run had 14 vehicle sales and 20
replacements. The second had no sales and 35 replacements. The longest
observed gap between company reports fell from 222 seconds to 35.

The second run still spent too much on local services. Normal's five
local routes each earned less than 33,000 before overhead. Hard's
Barnard Castle loop lost 5,960. In one town a single stop went up
before a second could be found. This led to a two-site check, a test
of whether local riders can support a new depot, and a way to try one
direct bus in a new area after a pair of existing routes beat their
forecasts.

### Direct services and limits to growth

On the same 1960 seed the next revision tried one bus in a fresh
district where two established lines had beaten their forecasts.
Normal started New Romney to Barnard Castle with one bus and later
connected Kendal and Dronfield. Hard grew separately around East Cowes
and Whitchurch. Both firms also competed for some of the same towns.

The 16× request completed the 144,000 updates in **30m 54s** (15.53×).
All 3,016 checks through step 150,800 were consecutive. The engine
clock at pause showed 20.65 years. Neither company owed anything.
One depot proposal touched two objects and was discarded before an
order. There were two vehicle sales and 37 replacements.

| Difficulty | Lowest cash sampled | Final cash | Lines | Buses | Annual operating estimate |
| --- | ---: | ---: | ---: | ---: | ---: |
| Normal | 501,550 | 47,594,077 | 7 | 31 | 5,400,090 |
| Hard | 412,503 | 84,582,926 | 11 | 61 | 9,020,183 |

All seven Normal lines and ten Hard lines had positive trailing
operating results before shared costs. Hard's Fordingbridge to Kidsgrove
line had one bus, no fares yet and 25,724 in costs. No line reported
a service problem. Cutting unpromising loops also left fewer active
services than in the previous run. A follow-up lets proven firms
price an extension from an existing stop as well as a fresh pair.

The AI opened no freight services. At the final pause the game's truck
pathfinder could not connect Fordingbridge Crop Farm to Dronfield
even when the street search increased from eight to forty nodes per
end. The railway came to about 4.07 million before rolling stock.
The AI made 63 rail plans between the two companies and asked for
1,940 terrain grids. Town growth moved a delivery district by a few
metres, enough to keep trying the same site. The next revision keys a
town buyer by town and checks the minimum cost of a train, two stations
and a depot before asking for terrain.

Daventry Crop Farm to Kendal did have a road (3,935 and 3,938 metres
for a direct distance of 3,608). The farm made 42 vegetables and the
town wanted 66. A 22-unit truck with a top speed of 70 km/h cost
779,658 and 129,943 a year. A second one to take the last few units
would cost more to run than the additional fares.

### Two clients with a working freight chain and a failed order

Two real clients loaded a copy of the empty starting map on the local
server. This checks repeated orders, saves and agreement in a shared
world. It is a fixture replay. The first 144,000 updates following step
350 took **60m 02s** at an 8× request. At the final pause in February
1981, all **3,090** rolling checks through step 154,500 matched. The
free-ID queue records and all 180 vehicle assignment outcomes also
matched. Seven room saves completed. The extra road-entry diagnostic
was off for this run.

Both firms repaid their loans. Normal reached 12 lines, 71 buses and
110,985,243 in cash. Hard had 12 lines and 109 vehicles, but only 38
of those vehicles were on lines. The first meat truck from Dronfield
to New Romney and the first grain truck from Daventry to Dronfield
joined their lines. The game refused **71** subsequent grain truck
assignments. Every refused vehicle ID matched one of the 71 vehicles
in Hard's original garage, far from the loading point. The farm owned
the loading stop, so looking it up among the company's stations failed.
The planner defaulted to its first garage, then mistook a failed
assignment for a missing purchase.

The real finance table shows how a profitable network can still run out
of cash. In 1980 Hard took 9,672,947 in fares, paid 3,909,683 to run and
maintain its services and spent 6,237,264 on vehicles. That year's loss
was 474,000. It ended the test with 2,006,592. The low cash samples
since borrowing were 716,565 for Normal and 200,546 for Hard.

The fix remembers which depot actually dispatched the first vehicle.
An unconfirmed assignment cancels the outstanding order for that line,
including after driver handover. Only a uniquely identified, newly
bought vehicle that is still idle and on no line can be sold back.
With a simulated refusal, the old planner tried seven road purchases or
66 rail purchases. The regression checks require one, with no repeat.

### Fresh 1960 start with a 24× request

With a base rate of 30 and the 4× button, steps 100 through 144,100
took **25m 13s**. That is 19.04× on average. The requested 24× held
over the first four minutes. Later, the simulation took about 10 ms
per update before other overhead. A request for 120 updates a second
can no longer fit at that cost. This was the regular 16-update cap,
one client, two automated room saves and no skipped world checks.
Some development builds and planner benchmarks ran alongside the game.
This measures elapsed test time, not an isolated comparison of CPU cost.

At the first account reading on 23 January 1980, 20.08 game years in,
Normal had 72,300,930, 8 lines and 39 vehicles. Hard had 48,454,331,
15 lines and 65 vehicles. Both were debt free. The low cash samples
since borrowing were 194,418 and 108,043. In the last complete year
the finance table showed gains of 8,011,526 and 7,871,092 after
purchases. Both served Daventry Crop Farm. Their vegetable lines
earned 459,488 and 449,290 after vehicle expenses over the trailing
year. No assignment was refused. Hard closed a local bus that lost
52,287. Orders remain possible while the clock is paused, so account
snapshots several seconds apart can differ even on the same date.

The native headquarters summary reported only the human seat and the
per-company total-value histories were absent. Even adding the observed
depreciated vehicle values (5,199,281 and 10,335,090) to the balances
would leave Normal ahead here. This is not a D32 company-value score.

Early on, both planners kept asking whether a freight terminal fit
even when the truck alone exceeded the budget. Once every affordable
site failed, the project could be excluded for 900 wall seconds, nearly
15 game years at 24×. The follow-up checks the vehicle price first and
revisits sites priced above budget after a quarter of game time. Only
genuine placement failures warrant the long exclusion.

### Two clients at a requested 16×, before the reload fix

`ai170-dual16` ran from the original empty save with Normal, Hard
and two clients. Both clients reached the same final checkpoint.
**This failed the sync test.** At 32,500, 56,850 and 122,200 steps
the native free-ID queues first differed. The traffic digests followed
at 32,850, 57,150 and 122,750. Rolling world checks first differed at
32,800, 58,050 and 123,550. The recorded tick sequences matched.
After the third shared load, all 1,132 comparisons including the
queues and road-entry digests agreed through 187,350. This last
segment cannot clear the earlier mismatches.

A slow shared load cost the second player its place setting the
clock. The second world replacement took over 20 s for that player.
In-flight progress from the previous world could put a loading player
back on the normal 20 s stall timer. The guest fell over 30 s behind,
past the checkpoint deadline. Pausing let it catch up, and the next
mismatch at 129,500 caused another shared reload. The fix waits for
the actual load acknowledgement from an existing pacing member,
then holds the clock for that member's replay. It keeps the normal
timeouts for loading and stalled replay. A late join still catches up
without holding the room. A separate fix keeps a requested pair of
diagnostic checkpoints even if one of them just passed.

On 22 August 1985 (25.655 years), the first account reading showed

| Company | Cash | Principal | Lines | Assigned vehicles | Last full year's cash change |
| --- | ---: | ---: | ---: | ---: | ---: |
| Normal | 105,125,138 | 0 | 14 | 57 | 6,818,845 |
| Hard | 138,264,720 | 0 | 20 | 104 | 14,225,613 |

Cash change includes vehicles, construction and upkeep as booked by
the game. The readings of assets included one more vehicle for Hard,
still at a depot. Cash less principal plus depreciated vehicle value
and the recorded construction costs of owned buildings gave 118,918,535
and 172,087,558. This is a reconstruction, not the native chart. The
agent continued ordering while paused. The earlier losses of sync,
no Easy seat and the late reading preclude a difficulty score.

Hard's first six-wagon clay train carried 120/120 from Epworth to the
brickworks. The first two deliveries brought in 3,718,560. A refused
passing loop kept the line at one train. In the last full year rail
fares totalled 3,966,464 against 1,636,293 of running costs, 81,185 of
vehicle maintenance and 832,080 for track and buildings. At the final
reading the works had made 196 bricks and shipped only 22 in a year.
The terminal queue read zero despite 400 finished bricks in the output
stock. The industry window's stock groups distinguish these quantities.

Normal built an unused station at Highworth Livestock Farm. Still
outside its catchment years later, it cost 130,080 in annual upkeep.
It sat 250 m from the origin. Hard's working clay platform was also
250 m from its source, so a blanket smaller radius would discard a
good site. The more basic mistake was pricing every wagon as full on
an idle mill's delivery route. The new ceiling checks the output and
the buyer's unmet order before surveying that railway.

### Finding the first split after the reload fix

Two more local clients on the empty 1960 save, with Normal and
Hard, used a diagnostic build. Both clients were on the same PC.
An initial setup mixed two development revisions of the local AI
report. I discarded that setup, rebuilt a matching pair and checked
the bridge version. These trials use an intermediate AI, before
the cargo and station corrections.

* On the first matched run the native allocation history first
  differed at 29,491. One game added a node in the spatial index.
  The next urban development then acquired a different ID. The
  first different queue, traffic and rolling comparisons were
  29,500, 30,350 and 30,500 respectively. At 30,750 the traces
  put vehicle 23 at 73.55 and 65.19 m on the same edge. An incomplete
  operation window prevented a firm conclusion about the cause.
  After a shared reload from 30,664, the next 399 comparisons agreed.
* I recorded all simulation entity additions and removals, the
  full modification window and each animal movement job's merged
  bounding boxes on a fresh pair. No state was written by those
  recorders. At 32,120 the two games put animal 60389 at the same
  crossing of the spatial grid. At 32,279 only the guest moved its
  bounding box to the next cell. The host crossed elsewhere at
  32,299. At 32,440 this same animal crossed on the guest again.
  The animal movement system freed the same two IDs in both
  clients but took one ID on the host and two on the guest. The
  following development therefore took 60063 on one and 61400
  on the other. The 64-checkpoint windows ending at 33,000 were
  complete in both games, with 5,959 and 5,955 modification
  records respectively, no omissions, unfit counts or unread
  records. The tick traces agreed. The ID queues first differed
  at 32,450, road entries at 32,950 and world checks at 33,000.
  This was a change in which cells needed nodes, not a permutation
  of the same operations. After the shared load at 33,163 the
  next 677 queue comparisons agreed through 67,000.

Both trials failed continuous sync. The clock kept both players
through the recoveries. A successful reload is a separate result.

### Tracing the decision before the spatial update

The next diagnostic trial started from the same empty world, at a
16x target. I recorded the entity, position, direction, target, speed,
turn rate, timers and mode of every animal after the movement jobs
joined. The first 114,823 updates agreed. On step 114,824 (native
tick 114,872) row 1,133, animal 58314, reached (2174.003, -6787.163)
in **both** games. The host reset both movement timers to zero.
The guest advanced them from 3.4 to 3.6 s and -3.6 to -4.8 s.
The game's position score must have been nonnegative on one and
negative on the other for these branches to run.

The first different box for this animal was at 114,830. Only the
host crossed the grid at 114,839. That client took 62754 and released
76161 in the spatial index. The resulting order of entity allocations
differed at 114,840. First differences in the queue, road entries and
world checks followed at 114,900, 115,200 and 115,500. Both operation
windows at 115,500 had 6,887 / 6,887 records with no omissions,
unfit counts or unread calls. The update counts matched throughout.
The host had passed the guest's lane dump request by the time it
arrived. There is no paired vehicle dump for this trial.

This failed the continuous two-hour equivalent. Both clients loaded
from step 115,671. All 259 subsequent queue, road and rolling checks
agreed through 128,600. In August 1977, Normal and Hard reported 12
and 20 lines, 56 and 95 vehicles, no debt and about 58 million cash
each. All their active lines had positive trailing results. After
infrastructure, the two annual operating results were 6.68 and 11.75
million. Including construction costs and depreciated vehicles gives
estimated values of 66.57 and 73.04 million. The active human company
had no assets for an independent check of that calculation. The
diagnostic hook and raw traces are local only.

### When a bird turned before a vehicle changed course

Another two-client run on the 1960 save used the same target, this
time recording each movement score's step, call site, coordinates,
integer subtotal and two emission bytes. Records were compared as
multisets within each checkpoint, so worker scheduling did not have
to match. All 23,424,922 evaluations through step 93,950 agreed.
At step 93,953 two candidates near (-2134, 4203) and (-2147, 4210)
scored 98 in the host game and -2 in the guest game, before the continuous
terms. The emission bytes agreed on both points. This 100-point
difference matches the fish weight for the gull in build 40464's
animal metadata. Its base weight is -2. Both points fall in the
same 64 m cell. The fish grid is at offset 0x40 on GridCollision,
with an unsigned byte per cell. A read at the same cell at 94,031
still differed.

The first movement differences appeared at 94,049. Gull 60144
chose different targets from the same position, followed by five
more animals in the same worker range. The 630,028 bounding box
updates through 94,050 were identical. The guest first emitted an
extra box for fish 52417 at 94,063 and took a spatial ID a step
earlier at 94,067. The first different free queue, traffic and
rolling checks were 94,150, 94,500 and 94,850. Both 64-checkpoint
operation windows were complete (8,760 and 8,759 records, zero
unread, unfit or omitted), with matched tick counts. Only the guest
was still in time for the requested vehicle dumps at 95,050 and
95,100. Both games loaded the room's save at 95,024. All 332
subsequent checkpoints agreed through 111,600. This was a recovery,
not an uninterrupted pass.

In April 1975 Normal had 13 lines, 63 vehicles, 56.94 million cash
and an estimated value of 67.96 million. Hard had 19 lines, 82
vehicles, 37.76 million cash and 50.49 million estimated value.
Both had repaid all debt. Over the previous three complete years
Normal's net cash gains were 7.50, 8.23 and 8.92 million. Hard's
were 5.94, 7.04 and 8.32 million. More lines alone did not make
Hard more successful.

Hard opened a meat service at Dronfield for New Romney on 1.93
million cash and spent down to 324,000. It then bought a bus before
it could supply grain. When it had 397,000 it could not even start
the planned three-truck feeder from Daventry. The factory produced
nothing. The outlet earned zero, lost about 127,000 per year and
eventually closed. This prompted the input model, garage and cash
checks. The diagnostic observer here predates those checks.

### A headquarters check with real assets

After the first empty-map timing trial I paused the game, took the
8 million four-year loan through the finance window, built a road depot
by Dronfield, then bought one Yellow Coach Model W for 244,962. The
local [read-only value check](../tools/game/company-value.lua) matched
the game's headquarters figures for the active company with assets of
820,962, cash of 6,795,751 and debt of 8 million. The asset value
included 576,000 for the construction, rather than its total cost with
site work. The resulting estimated company value was -383,287.

The street placement preview showed 592,193. The game's actual debit
for this player's build was 959,287, with a collision warning in the
room's proposal. Do not equate the HUD preview, construction asset
value and final build invoice. In the previous AI trial Normal's
first checked depot quote was 581,938, exactly the change from
4,872,080 to 4,290,142. The AI checks the verdict on the room proposal
and avoids occupied sites. Neither measurement proves a general rule
for all construction prices.

The headquarters call in 40464 reads the active player only. For the
other seats use balances, principal and the same two asset categories,
counting each owned construction and vehicle once. These are estimates
for comparison, not separate calls to headquarters for each opponent.

### How much the larger simulation batches bought

I replayed the same empty 1960 start with one client on build 40464,
no AI, with the console closed and the 4× button selected. Only the
rig's step rate and the experimental batch cap changed. Each pair
covers 48,000 fixed 200 ms updates, equal to 40 minutes at the normal
4× setting. I alternated the order of the caps and kept builds and
load tests out of these intervals.

| Requested | Cap | Steps | Wall seconds | Effective | Updates per call | Largest gap (ms) |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| 24× | 16 | 1,200–49,200 | 400 | 24.00× | 12.00 | 135.2 |
| 24× | 25 | 1,200–49,200 | 400 | 24.00× | 22.48 | 230.5 |
| 36× | 25 | 3,000–51,000 | 352 | 27.27× | 21.70 | 225.0 |
| 36× | 16 | 3,000–51,000 | 356 | 26.97× | 12.46 | 142.9 |

All 961 rolling signatures in each pair agreed. No saves, reloads or
changes of speed interrupted any interval. Elapsed time uses whole
seconds. Call statistics use the complete performance windows inside
each interval. Calls took about 6.2–6.4 ms per simulation update,
including about 0.13 ms in the hook. The two repeated 24× runs met the
target, and the 36× request ran into the cost of the simulation. These
are single runs on one PC with an empty map. A busy room may run much
slower. The extra four seconds gained in one comparison give little
reason to ship the longer gaps. I removed the experimental 25 cap and
kept the normal 16 and the rig's independent step rate.

### Two clients disagree on a single row of the wildlife map

On the next 16× request I recorded the two wildlife byte maps after
movement workers finished, before new bounding volumes were published.
I also recorded the incoming rectangles, sign and caller for both
grids. These diagnostics ran in a separate build on the local rig.

In the first 25,000 steps, both simulations received the same 131,510
rectangle events. Replaying all 1,176,176 in-bounds byte writes against
the next map left 4,503 mismatches on the host and 4,395 on the guest.
Every mismatch lay in six cells. Two rectangles accounted for those
six cells. Both grids have 64 m cells. The movement code only publishes
when the midpoint moves to a different cell. The collision handler adds
or subtracts 64 in single precision before it floors the endpoints.
Rounding can put an endpoint on the wrong side of a cell boundary.

- Step 6,732, fish 48286, centre y = −4,032.000244140625. The lower
  end rounded up to −4,096. Rows −64 and −63 were included. The next
  removal at 6,738 included row −65 too. The clients first disagreed
  on columns 3 to 5 of that row at 6,790. The move scores differed,
  though no movement had changed yet.
- Step 12,181, centre y = 4,095.999755859375. The upper end rounded to
  4,160 and included four rows. The next removal at 12,197 visited
  three. One row remained.
- At step 31,057 a removal by fish 60156 at the same positive edge
  erroneously reached row 65. At step 32,780 cell (−33, 65) contained
  0 on the host and 255 on the guest. The corresponding position
  (−2,105.0708, 4,174.0195) scored −2 and 98 with equal emissions.
  This was the first difference in the per-step movement state.
  Bounding volumes differed at 32,790. Spatial allocations split at
  32,808, the free-ID queue at 32,850, road entry at 33,250 and the
  rolling world check at 34,000.

Both local operation windows at 32,800 and 32,850 were complete. Each
64-checkpoint history also contained one unclassified change between
updates at 32,250. Only the guest had the requested vehicle dumps.
I did not infer a different sort order from this history or change any
sort. Both clients reloaded at 34,165. The next 181 overlapping checks
through 43,200 agreed. Both companies had cleared their loans, with six
lines each and 18 and 17 vehicles. This run failed uninterrupted sync.

The correction under test checks the native grid, radius, bounding
volume and both computed axes. It can move a temporary search endpoint
by a single representable float towards minus infinity, only if that
gives exactly the neighbour of the centre cell. It neither moves an
animal nor rewrites the map. Tests include both observed edges and
the float on each side of 4,097 boundaries, on both axes.

### Two clients after the cell correction

I repeated the previous test on the same empty 1960 world with Normal
and Hard. The diagnostic build kept both grid and movement recorders.
The room loaded from the save once at startup. There was no reload
during play. All 3,683 consecutive checks through step 184,150 agreed,
including the free-ID queues and road entry. The games paused on 21
March 1985. Six automatic room saves occurred during the run.

At a requested 16×, steps 700 through 144,700 took **38m 16s** on the
host and **38m 19s** on the guest. That advances the world by the same
amount as two hours at 4×. The slower client sustained 12.53× over the
interval. The two games ran together on one PC with extra diagnostics.
These figures do not predict how fast a different room can run.

- The movement digests and both byte maps agreed at all 184,150 steps.
  The two traces each contained 1,683,301 rectangles. Grouping by
  checkpoint and comparing every caller, sign, actor, grid and four
  coordinates gave the same multiset, with zero dropped events.
  All rectangles spanned three cells on each axis before clipping.
  Applying all 15,089,308 in-bounds writes per client between the
  first and last map observations accounted for the final counts
  exactly. There was no byte underflow.
- Both clients recorded 47,801,854 position scores. All caller sites,
  coordinates, scores and emissions matched within each checkpoint.
  In five windows, 7,360 records had a zero step label on one client
  and an in-window step number on the other. The label is local
  instrumentation. Zero denotes a call between marked updates. The
  rectangle trace also has between-update additions, including 52
  in both clients at checkpoint 36,500. Ignoring calls with no step
  label would leave 464 and 428 apparent cell differences.
- The correction ran 20 times on one client and 19 on the other.
  The final rounded endpoint is the one that matters to the raster.
  No vehicle assignment failed. Of 195 pairs, the final truck had
  different positions within the local action batches after pausing.
  Its vehicle, line and outcome matched. No refusals appeared in the
  driver log. The host's median 10-second motion window was 76.6 fps.
  Of 18,733 reported survey frames, 671 exceeded 1.5 ms, including
  eleven that ran over during delivery. Native verdicts are separate.

I read all 42 lines and the company values at the same paused game
time, 25.22 years. Orders can still finish while paused. Hard had 28
lines at the last moving survey. It added a bricks route with a truck
and no fares yet. All other lines had positive trailing profit. No
line reported an issue. Both operators had cleared their loans in 1964.

| Company | Lines | Vehicles | Cash | Vehicle value | Building value | Total value |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Normal | 13 | 55 | 99,693,235 | 9,415,555 | 2,150,400 | 111,259,190 |
| Hard | 29 | 139 | 143,106,921 | 23,093,473 | 4,286,400 | 170,486,794 |

The lowest cash **observed** after borrowing was 505,704 on Normal
and 290,313 on Hard. Survey intervals can hide lower balances.
The year of line journals totalled 9,428,055 and 16,040,517 before
facility upkeep. Each ended with operating grain and meat services.
This is one repeated map with two levels. It does not score a
three-company difficulty trial.

### Three opponents at a constant 4×

A separate run loaded the empty 1960 `DosDPmhvhl` start with one
idle human and Easy, Normal and Hard in that order. The room sent
20 steps per second and the HUD stayed at 1×. It reached 73,100
steps in 61 min 03 s. The clock read 14,630,000 and 5 January 1970,
just over ten years from creation. All 1,462 scheduled checks ran
in order. A single client cannot establish agreement between clients.

| Company | Cash | Vehicle value | Buildings | Company value | Profitable / active lines | Vehicles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Easy | 1,637,143 | 1,270,003 | 3,456,000 | 6,363,146 | 6 / 7 | 11 |
| Normal | 13,028,238 | 5,778,486 | 1,939,200 | 20,745,924 | 11 / 11 | 36 |
| Hard | 9,521,797 | 5,937,274 | 1,939,200 | 17,398,271 | 11 / 11 | 43 |

All three repaid their 5 million, 48-month, 4% opening loans.
Lowest sampled balances after borrowing were 328,422, 511,883 and
197,599 in seat order. Annual line profits were 1,923,245, 6,930,601
and 5,692,471 before separate facility charges. Easy had six
buildings for seven separate bus lines. Normal and Hard each ran
ten passenger lines and a freight line. Each shared six station
groups across passenger routes. Their largest connected passenger
networks contained seven and six lines respectively.

Hard lost one attempt to build a truck station at Kendal. Splitting
the road would have affected a junction owned by Normal. Hard found
another site and made money delivering vegetables from Daventry.
The candidate for the ten maps filters such sites before ranking
the nearest four. It also checks the cost of a new garage against
the specific local demand on Easy and changes when companies may
spend or retire debt. This control predates those fixes.

The driver reported a median 123.7 fps over 366 ten-second windows
on this PC. Of 6,611 reported survey frames, 51 exceeded 1.5 ms.
The largest survey was 5.56 ms and a separate build verdict reached
48.6 ms. Builds and offline tests also ran on the machine. These
are observed costs, with no matched frame-rate baseline.

## Matched offline starts

I compared the prior branch tip `ee27056` with the candidate after
the payment and fleet changes. These are Rust decisions in priced
test worlds. All companies start with zero funds. The tests debit
purchases and loan instalments and credit fares on delivery. They do
not reproduce the game's traffic, live growth or full financial model.
I repeated the comparisons after changing the local and shared bus
choices. The shared competition scenarios supply no district counts.
The separate Oak test exercises those choices.

### Connecting eight towns

In the two-bank test one crossing serves 17 possible pairs. A road
detour costs time but passengers pay for the direct distance. An
operating service must have a bus and no problem. The test joins
services at the same stop id. Ten seeds per row, ten years of service.
The figures are medians, with cash in millions.

| Level and speed | Month all eight connected before | After | Final cash before | After |
| --- | ---: | ---: | ---: | ---: |
| Normal 1× | 34 | 17 | 50.18 | 57.24 |
| Hard 1× | 16.5 | 9.5 | 58.11 | 61.26 |
| Normal 4× | 44.5 | 27 | 42.44 | 50.63 |
| Hard 4× | 34 | 12 | 52.34 | 59.29 |

All 40 reached the whole network within 36 months, up from 24.
Thirty-six got there sooner. All 40 ended with more cash. Hard carried
fewer riders at the median, including short local journeys. It used
four depots at the median instead of six.

### Rail and freight

- **Passenger rail.** Both ends of the 8.4 km link had feeders in
  every 20-year trial, before and after. The aggregate for 40 trials
  rose from 97,124 to 98,816 rail riders with 112 locomotives instead
  of 120. Final cash improved in 38 trials. The other two finished
  about 214,000 and 153,000 lower. The rail service earns no extra
  transfer bonus in this test.
- **Freight rail.** On the two distance-priced maps the median order
  count for track and exits before the first train fell from 18 to 9
  for both levels and speeds. This changes order grouping. The track
  still costs 170 per metre. The running model slows trains by 25%
  with more than one sharing the route. All 80 had more cash at
  year 25. Some late rail margins fell.
- **Road freight.** The mill supplies 120 units a year and each of
  two buyers can take 55. Orders and production have a shared limit.
  In 40 trials with individual dispatch and 40 with all trucks bunched
  together, the new company served both buyers and finished with more
  cash after 20 years. Even the smallest totals were 1,337 and 1,134
  delivered respectively, above the 1,100 ceiling with one buyer.
  The original branch tried a one-stop line on seed 7. The comparison
  uses the old code with that single station-order fix so that it
  could finish. It served one buyer in each trial.
- **Long games.** Among 120 paired Normal and Hard runs on passenger,
  long-haul and early-rail scenarios, cash was higher in 116 at year 25
  and 114 at year 50. The worst 50-year difference was −3.84 million
  on Normal 4×, long-haul seed 8.

### When two modest branches can share a garage

The single-company Oak test uses the same finite queues, payment on
arrival and monthly debts as the contests. The only loan is 8 million
over 144 months at 5% over the term. The forecast for each branch
is about 274,000 a year in tickets. A garage and two street stops
cost 155,000 per year. Each bus costs 354,390 to buy and 59,065 to
run per year. Each branch can cover a garage but falls short of
recovering the bus in 3½ years on its own. Together they need one
garage, three stops and two buses, about 304,000 per year to run.

On the first attempt Normal opened a local line in Didcot and bought
four stops. With a joint estimate it used three stops but still fell
63,320 below zero at 4× in the first low-demand test. The next
instalment was due before the next arrival. Keeping the common
stop central and choosing streets within reach of two districts at
the outer ends changed both timing and fare distance. The test
generates no additional passengers for serving a second district.

With those placements I ran Normal and Hard at 1× and 4× with 20
variations in timing and demand. All 80 remained solvent, repaid
the bank and served both branches after 13 years. The smallest final
balance was 235,568. This narrow surplus is sensitive to the street
layout. It does not show what players in a different town will pay.
Separate tests reject a short loan, a clearance quote of 2.75
million, a rival service and an unconfirmed road before buying stops.
See `oak_services_pay_the_bank_and_all_their_bills_through_maturity`
and the other `oak_` tests.

### Three operators sharing finite demand

Each of the three brains sees public stops, working links and reported
journeys. The companies compete for the same waiting riders without
access to another company's balance or orders. The test starts queues
when service starts, caps waiting at a year of demand and pays on
arrival. Each company pays its own vehicles and maintenance. The
compact map has four towns and six pairs, the river map eight towns
and 17 pairs. Each set covers both maps, 20 seeds, all six seat orders
and both 1× and 4×, or 480 games.

At 1925 prices the fixed timetable, varying timetable and varying
bank offers gave 1,440 games. All 4,320 companies stayed above or
at zero, carried passengers, paid the bank and grew over the last
five years. Cash alone ranked Hard above Normal above Easy in 171
of 720 compact and 470 of 720 river games. Those are below the
ladder target and cash excludes asset value.

I also tried the 1960 catalogue and facility bills with four variable
offers, keeping the small, stagnant passenger markets and a flat fare
for 25 years. No industries or other income were available. Each
cell gives the number with a negative balance at least once, then
the number that ended positive and grew in years 21–25, out of 240.
All paid off their original loans, including those that went negative.

| Market | Easy | Normal | Hard |
| --- | ---: | ---: | ---: |
| Compact | 232 / 116 | 102 / 208 | 63 / 226 |
| River | 168 / 202 | 0 / 240 | 0 / 240 |

This exposed three distinct losses. A short loan could fund a
double-decker with no margin if a rival took part of the market.
A small, profitable operator could afford to clear its last expensive
loan but kept paying the fee until its cash ran out. On clearing that
loan it could also immediately buy another bus without enough money
to keep the fleet running until the next arrivals. The regression
tests keep the failing starts and check the lowest balance, including
the instant of the debit. High-cost, saturated markets remain a risk.

Run the active tests with `cargo test -p tpf3mp-ai`. Run the longer
comparisons with `cargo test -p tpf3mp-ai --test brain seasons:: --
--ignored --nocapture --test-threads=1` on one line. The logged times
for the test process are unrelated to the game speeds.

## Cost of a planning pass

I timed two runs on this Windows rig with both games closed. The
first measured `ee27056` then the candidate for the freight survey
and reversed that order for the company check. The second reversed
both. The AI crate used test profile optimization level 2 with
debug information off, one test thread. The tests time the Rust
answer handler with a fresh report already prepared. These times
exclude world gathering, constructing the test answer, waiting on
the game and building on the map.

| Work in the answer handler | Previous median, runs 1 / 2 | Candidate median, runs 1 / 2 |
| --- | ---: | ---: |
| Dense industry survey, Normal | 40.474 / 39.941 ms | 4.604 / 4.610 ms |
| Dense industry survey, Hard | 40.293 / 40.235 ms | 5.277 / 5.283 ms |
| 6 lines, 48 vehicles | 8.0 / 7.9 μs | 3.0 / 2.7 μs |
| 20 lines, 160 vehicles | 37.4 / 36.6 μs | 10.1 / 8.7 μs |
| 120 lines, 960 vehicles | Beyond old report limit | 75.0 / 66.3 μs |

`dense_freight_survey` measures 21 surveys per level with 160
producers and 160 towns. `large_company_review` measures 81 company
reports per size. The temporary baseline used the same tests with
the 960-vehicle case omitted. The same test tree includes the
station-order repair described above. Neither timed call places a
station. The candidate shortlists customers before cloning routes
and indexes vehicles once per report. Neither result predicts
whole-game frame rates.

## Three-company trial design

Fixed before generating any of the ten maps on build 40464. Each game
starts in the ordinary **New Game** screen of a local competitive room.
Medium Temperate, Europe, Normal economy, 1960, dense towns, medium
industry and lakes, scattered rivers and sparse mountains. The driver
stays idle. No map rerolls, funded starts or orders on behalf of a
company. Seat order rotates to give each level three or four starts in
each position. The room applies the normal opening delays.

| Run | Seed | Map format | Seat order |
| --- | --- | --- | --- |
| 1 | `RafterPine` | 1:4 | E, N, H |
| 2 | `WinterLynx` | 1:1 | N, E, H |
| 3 | `HarborMoss` | 1:4 | H, N, E |
| 4 | `SpruceVale` | 1:1 | E, H, N |
| 5 | `QuartzHill` | 1:4 | N, H, E |
| 6 | `AcornFalls` | 1:1 | H, E, N |
| 7 | `CopperGlen` | 1:4 | E, H, N |
| 8 | `IslandDusk` | 1:1 | H, N, E |
| 9 | `SilverLake` | 1:4 | N, E, H |
| 10 | `DawnWillow` | 1:1 | N, H, E |

E is Easy, N is Normal and H is Hard. The first five years run at 20
updates per second. Then request 80 updates per second to 25 game
years. The hands still work in wall time, so building takes more
calendar time in the accelerated part. This is a timed comparison
under those conditions, separate from a constant 4× run. The two
targets are 36,525 and 182,625 steps after world creation. Measure
actual game time at the pause and report any overrun.

The target is Hard above Normal above Easy by company value in at
least eight games. Count all three companies on the same paused
clock. Compare cash plus depreciated vehicles and building value
less principal with the active player's headquarters as a control.
Also check the minimum cash seen after borrowing, repayments,
operating income and network size. For passenger links, join only
services that have a vehicle, report no issue and share an actual
station group. This measures the opportunity to transfer. It does
not measure how many passengers change there.

### RafterPine before the supply and repayment fixes

I first used the opening map and timetable above to check the measuring
tools and watch the three companies. This is a development run. The ten
trials below use fresh starts, including a repeat of RafterPine. All
three companies borrowed 36 million over 132 months with payments of
300,000 a month. The observer stayed idle.

- Normal and Hard both tried local buses that lost money. Both closed
  those services and reused stops and garages for longer journeys.
  They also started building the same vegetable route within twelve
  seconds of each other. Neither could see a working rival when it
  ordered the route. Neither gets access to the other's building plans.
- Normal closed the Margate planks service with a 132,335 loss. A
  round on it took 831 simulation seconds. The logs needed by the
  sawmill came from St Blaise, a 2,503 second round started later.
  When the outlet closed, the two log trucks reported 50% load and
  zero receipts. Neither line reported a problem. The next 426,382
  in log receipts arrived between 109 and 144 wall seconds later at
  4×. The outlet had already sold its truck. This does not establish
  what the mill would have earned. It shows why the new test gives
  a loaded supply line its own delivery window before judging the
  outlet. It also checks that a blocked supplier cannot keep an
  unproductive outlet alive indefinitely.
- Hard ordered early repayment when it owed 1,090,944. The next
  statement showed 818,217 outstanding after an ordinary instalment.
  It ordered repayment again. The game refused the duplicate at step
  83,450 because the loan no longer existed. The new test places the
  same instalment between order and confirmation and requires the
  controller to wait until the debt disappears.
- At about 2.4 years Hard's line statements together showed a profit
  of 446,020. The company ledger showed an operating loss of 133,997
  after facility costs of 539,772 and maintenance of 40,245. This is
  why the reports also read operating results for the whole company
  and check their four components against the total.

At the reporting pause, year 25.0694, every vehicle was assigned.
There were no reported line issues and no outstanding principal.
Income here covers the trailing year. Cash minima are the smallest
balances in 117, 325 and 896 statements respectively. Money can fall
further between observations.

| Level | Value | Cash | Lowest cash after borrowing | Operating result | Paying lines / all | Vehicles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Easy | 54,866,861 | 53,415,833 | 1,602,569 | 3,000,311 | 3 / 3 | 9 |
| Normal | 42,750,748 | 34,887,762 | 73,615 | 4,546,178 | 10 / 10 | 30 |
| Hard | 102,748,168 | 84,249,182 | 4,293,731 | 10,339,439 | 20 / 21 | 81 |

Normal's six passenger lines were all connected. Hard had two groups
of ten and five passenger lines. Market Rasen to Shanklin still had
zero receipts. **Easy beat Normal by value** despite Normal's higher
operating earnings. The largest connected group for Easy had two
lines. These counts do not guarantee a good timetable.

The first 36,500 timed updates took 1,825 seconds. After the speed
change, the first 144,000 timed updates took 2,063 seconds (34:23).
The complete fast window ran at 13.93×. The log had 3,662 consecutive
50-step checks. This single client could not check for disagreement
between two replicas. Of 9,688 recorded survey frames 94 exceeded
1.5 ms, one while sending. The peak was 6.82 ms. The longest separate
proposal verdict was 74.9 ms. These timings include other work on
the machine. The rig logged 423 actions excluding notification
acknowledgements, including the refused repayment. The console
reported all 34 lines and all four company journals and valuations
at the same instant.

### RafterPine after the first supply fix

This second development game used the same menu settings, seed and
seat order. The cash reserves, fleet decisions and loan checks had
changed since the first game. It still had the old freight target.
This is a check on the mechanisms, not a way to isolate the effect
of each change on company value.

- Normal kept its truck at Margate through a loss of 132,335.
  St Blaise showed the first 434,148 of log receipts at 03:51:40 UTC.
  The planks truck was at 77% by 03:53:40. The 03:56:51 statement
  showed 299,034 in fares and 180,573 profit from planks. The two
  log trucks showed 613,362 profit then. Hard subsequently opened
  a service from this mill to Great Dunmow.
- At Snodland the clay reached the factory. As the supplier's round
  estimate shortened, its allowance ran out. Hard ordered the last
  brick truck sold at 03:53:35 with 23% aboard, zero fares and a
  loss of 122,091. The next statement two seconds later had zero
  vehicles, 215,963 of fares and 93,872 profit. There were no
  reported line problems. Hence the added regression covers a real
  load above the 1% empty reading, a drop to zero while unloading,
  a driver change, a subsequent payment and the alternatives of a
  stalled delivery or a reported fault. A change in the load does
  not start a fresh waiting period.

- Hard planned Southend-on-Sea to Kingston-upon-Thames at 04:12:27
  for 360,786, on the evidence of 50 travellers. During construction
  cash fell from 2,018,316 to 982,358. Principal fell by 818,181,
  consistent with three monthly payments of 300,000 including interest.
  Hard could no longer spend the quoted amount above its reserve. The
  first additional bus appeared 18 seconds after the line opened and
  the first confirmed assignment after 24. By 04:17:30 the route had
  three buses and 388,665 of profit. The delay by itself was survivable.
- A controlled reproduction revealed that the driver forgot the quote
  during the wait. Normal bought a cheap 30 km/h bus for a 70 km/h
  service and would do so even if the original disappeared. On a
  truck opening, a replacement Hard driver built a second terminal and
  a duplicate route for the same customer. The candidate now reserves
  that customer when the game confirms the line. It can wait six game
  months before cancelling an unchanged opening. A new driver with
  the latest memo leaves the pending purchase alone. If the driver
  changes at this point an empty line can remain.
- The seven-seat handover test advances 100 idle polls per seat, then
  sends changed memos together and coalesces two more changes over
  five seconds. Before the fix each poll encoded the memo and the
  second batch was still blocked at five seconds. The candidate
  encodes each idle seat at most twice including setup and passes on
  the latest change at five seconds. This measures calls and simulated
  timestamps, without network delivery guarantees.

A first revision of the wait blocked a route permanently when the
six months expired. In the 4× LongHaul model, Easy opened Ely to
Ash at second 3,916. At second 4,647 it cancelled it for lack of
spendable cash, before the next railway receipts. It finished with
four services in seeds 4 and 5. I isolated the timing, the garage
reservation and the customer reservation independently. Both a
longer wait and a new survey after confirmed removal could reopen
the route. A new survey frees the builder earlier and prices the
journey again. With that change both starts have at least five
operating, profitable services at year ten, no overdraft, and five
lines at year 50. Their year 50 balances went from 270,813,022 and
274,173,904 under the first revision to 285,873,712 and 287,033,714.
A separate regression keeps the unconfirmed cancellation visible
for another 100 wall seconds at 16×. It allows neither a duplicate
route nor an unpriced purchase.

I saw the same unloading problem on an established line. At 04:35:58
Hard's vegetable truck from Burton upon Trent was full. Its trailing
profit was 274,069. At 04:36:11 the previous fare fell outside the
year. The load was down to 45% and the round was 1,442 seconds,
just under a year. Hard ordered the line closed on a loss of 119,741.
Five seconds later it had no vehicles, 300,459 in fares and 182,639
profit. No issue was reported. This second example also predates the
change to wait through unloading.

At 25.0798 years the game reported 32 lines and four company
accounts. Every vehicle was assigned, each line showed positive
trailing earnings and no issues, and all three companies had paid
off their loans. The journal includes facilities and maintenance.
I used 118, 413 and 906 readings respectively. The cash minima
exclude statements from before each company borrowed.

| Level | Value | Cash | Lowest cash after borrowing | Operating result | Paying lines / all | Vehicles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Easy | 54,596,266 | 53,174,659 | 1,099,691 | 3,161,911 | 3 / 3 | 9 |
| Normal | 115,920,983 | 102,897,636 | 4,681,620 | 10,373,016 | 14 / 14 | 56 |
| Hard | 74,265,725 | 60,388,744 | 919,659 | 9,099,388 | 15 / 15 | 71 |

**Normal beat Hard**. Normal linked all ten of its passenger lines
through eight stops. Hard linked nine through nine stops, with two
more lines in a separate group. Each ran four freight lines. Normal
earned 14,803,583 in fares on 56 vehicles against Hard's 14,716,939
on 71. Easy's largest network had two lines sharing one stop.
At the last reading before the speed change, Easy already owed
nothing. Normal still owed 21,272,742 and Hard owed 21,818,196.

There were 3,664 consecutive rolling checks and no failed application
among 462 logged actions excluding notification acknowledgements.
The first 36,600 timed steps took 1,830 seconds at 4×. The fast
window ran at 13.839× with 144,000 timed steps in 34:38. This
included source builds, console reads, and a brief passenger-flow
overlay check. Of 9,942 recorded survey frames 86 exceeded 1.5 ms,
one while sending. The peak was 7.09 ms. Once again this was one
game, so these checks cannot prove agreement between two clients.

### Delivery times and planning

The old survey used a fixed 2,250 game seconds for all standard
road freight. Chain trucks and train purchases could bypass the
check entirely. Build 40464's cargo lifetime screen instead uses
`api.engine.util.stock.getAdjustedDeliveryTime(id)`. The stock
cargo definition alone is insufficient. Here are the seconds from
two read-only checks in the second development game.

| Cargo | Base | 1961 | 1985 |
| --- | ---: | ---: | ---: |
| Meat | 900 | 1,006 | 871 |
| Vegetables | 1,125 | 1,258 | 1,089 |
| Grain | 1,286 | 1,438 | 1,245 |
| Cement | 2,250 | 2,517 | 2,179 |
| Logs | 3,000 | 3,356 | 2,906 |
| Stone | 4,500 | 5,034 | 4,359 |

On a 3,608 m road at the estimated effective speed of 35 km/h the
round with stops takes 872 seconds. One truck could deliver a load
that just missed a departure in about 1,308 seconds. Two evenly
spaced trucks cut that to 872. At 42 units a year a single 22-unit
truck can be profitable when two cannot repay their cost. The driver
can decline a perishable cargo on this road and still take a less
urgent one. This is a conservative on-time target for deciding what
to build. A late shipment need not be worthless.

The tests cover the same road with a different target, an unknown
target, a slower cheap truck, the budget for two grain trucks and a
single new freight train. When a 45 km detour makes one buyer too
far, both Normal and Hard can still serve another. A saturated input
blocks a speculative chain until the capacity opens up. A fully
committed source can give way to a different supplier.

### Street construction previews

In the second development game a 2.5 m search around the two ends of
each of 1,029 street edges failed to return an adjoining edge at 405
of the 2,058 endpoints. The search did return the junction itself in
every case. A separate read of the street node map gave the same
nearest node as the combined search. At year 25 the same check
examined 2,666 endpoints and found 665 misses from edges alone.
With the direct junctions there were zero misses and zero disagreements
with the complete reference.

These are endpoint counts. Adjacent edges can share the same node.
The code uses this lookup for AI street previews. Tests also cover
duplicate octree hits, steps in height, equal distances and an
unavailable lookup. Multiplayer orders still resolve against the
authoritative network. A missed junction in a dry run can still
fall back to the full map.

### First four maps with the supply and repayment fixes

The first set used the code in `d62251a7` on all four maps. The local
test runner was quarantined by Windows Defender in the fifth lobby,
before generating the map. This set is incomplete. Keep its three
wins and one loss separate from any later series. Do not combine
the counts across builds.

The company values below are in millions. The last column times
144,000 completed updates in the fast segment, including stalls.
Each game used a single client. The checks verify the length and
continuity of the run. Only the two-client trials above test agreement.

| Seed | Years | Easy | Normal | Hard | Rank | Checks | Fast window |
| --- | ---: | ---: | ---: | ---: | --- | ---: | ---: |
| RafterPine | 25.117 | 54.07 | 129.07 | 80.61 | NHE | 3,669 | 34:56 |
| WinterLynx | 25.059 | 31.70 | 75.49 | 174.46 | HNE | 3,661 | 34:47 |
| HarborMoss | 25.082 | 21.07 | 166.26 | 185.50 | HNE | 3,664 | 36:43 |
| SpruceVale | 25.121 | -0.36 | 121.56 | 220.92 | HNE | 3,670 | 35:38 |

In each cell below the order is Easy / Normal / Hard. Lowest balance is
the minimum **observed** after borrowing. The final year's operating
profit deducts station and depot charges. Both are in millions. A paying
line has positive trailing earnings before those charges.

| Seed | Lowest balance | Operating profit | Paying lines | All lines | Vehicles |
| --- | ---: | ---: | ---: | ---: | ---: |
| RafterPine | 1.43 / 4.29 / 1.73 | 2.73 / 10.96 / 7.19 | 3 / 16 / 13 | 3 / 16 / 13 | 9 / 66 / 61 |
| WinterLynx | -0.77 / -3.88 / -2.81 | 2.71 / 6.85 / 16.21 | 5 / 8 / 22 | 5 / 9 / 23 | 15 / 39 / 107 |
| HarborMoss | 0.72 / 5.14 / 4.30 | 1.64 / 10.04 / 15.30 | 2 / 13 / 23 | 2 / 13 / 23 | 6 / 63 / 114 |
| SpruceVale | -5.84 / 4.05 / 4.15 | 0.16 / 9.58 / 14.07 | 4 / 15 / 27 | 4 / 15 / 27 | 6 / 60 / 120 |

No refusals in 2,205 recorded orders. Each company had paid off
its loans and was earning an operating profit. Across the four
games Normal ran 39 passenger and 14 freight lines. Hard ran 66 and
20. Counting the largest connected passenger network in each game
gives 33 of Normal's passenger lines and 56 of Hard's. The service
reports recorded no issues. One of Normal's vehicles was unassigned.

There were still significant problems.

- Hard on RafterPine tried an unaffordable bus path in 1961 and
  spent 15 real minutes without opening a new line. It reported no
  town to serve 97 times. The bank was collecting 300,000 a month.
  Hard's largest connected passenger network eventually covered six
  routes to Normal's nine.
- On WinterLynx Normal started a meat chain with 16 million due over
  five years. Annual operating profit of 913,305 in one report was
  insufficient to avoid an overdraft. Hard and Easy also ran short.
  This is the loan and delivery scenario behind the input tests.
- On HarborMoss Easy had 30 seats and 86 waiting between Maltby and
  Salcombe. Three buses was already its limit. A larger model at
  replacement could be useful if one is on offer and pays its way.
- On SpruceVale Easy finished with -2,464,095 in cash despite four
  paying lines. It owed nothing, but all six vehicles were past
  their lifetimes. Its single intercity bus had eight seats, a full
  load and 74 waiting. The short loan was 20 million over six years
  with monthly payments of 300,000. The longer offer of 49 million
  would cost 197,065 per month over 23 years. Its higher total fee
  makes a larger loan risky in a small market.

#### Cost of the surveys

Of 42,710 reported survey frames, 438 exceeded the 1.5 ms budget,
75 before the speed change and 363 after. The peak was 7.24 ms.
The most expensive roster read took 6.36 ms. None crossed the
budget while sending the reply. A late frame is still late when
only part of the survey has been read. Build verdicts have separate
timings.

A release-mode run of `lua::tests::survey_delivery_cost` compared
the same generated company with and without splitting its reply.
Each case times 41 reports, takes the most expensive frame of each
report and checks that every answer was reassembled. These are
microseconds for the handoff alone. World reads, rendering, and the
agent's planning time are outside the measurement.

| Lines | Vehicles | Frames, whole / split | Median peak, whole / split | 95th percentile, whole / split |
| ---: | ---: | ---: | ---: | ---: |
| 16 | 80 | 1 / 1 | 134.3 / 132.0 | 188.0 / 151.9 |
| 48 | 288 | 1 / 3 | 530.1 / 160.5 | 578.2 / 186.2 |
| 120 | 960 | 1 / 10 | 1,517.5 / 163.3 | 1,598.1 / 236.5 |

The game held 4× from years one to four. During years six to ten
the four maps sustained 14.94–16.00×. By years 20 to 23 the range
was 11.68–12.65×. Local tests and builds also ran on this PC. Use the
five-minute rate in `tools/game/pace.ps1` for a current estimate and
the completed step count for the actual result.

### Financing both branches and the whole supply chain

The revised planner tests the lead branch on its own before it
commits to a shared depot. It can try a second garage across a river
and a second supplier for an idle plant. A losing combination leaves
the customer available. A town ordering 66 units cannot by itself
justify an 80-tonne truck if the only supplier can provide 33. At the
measured prices, the smaller truck in the regression can carry 36.8
units per year.

WinterLynx's 16 million over five years was a different failure.
The projected surplus from a chain arrived too late to make the bank
payments. In a model with a mill and supplier at those terms,
both Normal and Hard now decline before building a terminal. Extending the same offer to 18 years
lets both open the two deliveries. The test compares orders and
purchases. The real map also has rival operators, different railway
sites and a changing market.

#### Comparable starts away from the game

The same [finite markets](#three-operators-sharing-finite-demand)
at 1925 prices again covered 4,320 companies. A further 1,440 used
the same towns, demand and timings but a separate sequence of loan
offers, shifting the bank seed by 47. All 5,760 carried passengers,
stayed solvent, paid their debts and had more cash at year 25 than
year 20. The original 720 games per market ranked Hard above Normal
above Easy by final cash in 165 compact and 485 river games. With
the additional bank offers the counts were 72 and 154 out of 240.
These are simulated balances. The real ladder includes assets.

For the 1960 stress test the same companies again share a fixed pool
of passengers for 25 years. Each row covers 240 trials. Each cell
shows the count with **any overdraft / ending at or below zero /
ending positive and growing** in the last five years.

| Market and rules | Easy | Normal | Hard |
| --- | ---: | ---: | ---: |
| Compact, `d62251a7` | 232 / 114 / 116 | 102 / 32 / 208 | 63 / 14 / 226 |
| Compact, revised | 235 / 132 / 96 | 93 / 27 / 213 | 33 / 3 / 237 |
| River, `d62251a7` | 168 / 6 / 202 | 0 / 0 / 240 | 0 / 0 / 240 |
| River, revised | 99 / 5 / 211 | 0 / 0 / 240 | 0 / 0 / 240 |

On the four-town market the median number of lines rose from two
to three for Normal and three to four for Hard. Easy lost ground.
Its median fleet shrank from four to two and 18 more companies
finished without positive cash. On the eight-town market Easy grew
from seven to eight lines at the median. Normal and Hard kept their
medians of seven and eight. The changes do not solve the debt
problem in a tiny market under sustained competition.

One sensitivity check substituted only the four offers recorded
on SpruceVale. It compared the revised rules with and without
giving a previously profitable last bus another trip when its
receipts dropped. Under identical demand and seat order, the number
ending at or below zero out of 240 compact starts changed from 41
to 35 for Normal and from 13 to 5 for Hard. Easy went from 109 to
114. One more round can keep a previously paying route alive, but
it competes for the same passengers. This check helped choose the
rule. It is separate from the independent bank and game trials.

#### Checking the streets for a new stop

On the same idle PC I ran the AI library from `d62251a7` with the
new `dense_street_survey` test added, then the candidate twice,
then the earlier library again. Both used the test profile with
optimization level 2 for the AI crate. Each run times 101 pairs of
full street replies on Hard. The timer wraps the two calls to the
planner, excluding the world survey and construction verdicts.

| Streets per reply | Median before (µs) | Median after (µs) | 95th percentile before (µs) | 95th percentile after (µs) |
| ---: | ---: | ---: | ---: | ---: |
| 32 | 6.9 / 6.5 | 2.8 / 2.8 | 11.6 / 12.2 | 4.6 / 4.6 |
| 320 | 164.4 / 168.4 | 23.0 / 25.6 | 253.0 / 208.1 | 35.1 / 36.5 |

The planner retains the best four eligible kerbs as it goes. The
garage already needs a new street survey. The change removes the
work of merging the earlier district edges into that search. The
other two benchmarks were much closer. The 120-line company review
took 73.3 / 76.1 µs before and 71.8 / 70.8 µs after. Normal's dense
freight survey was 4.745 / 4.670 ms before and 4.670 / 4.693 ms
after. Hard took 5.401 / 4.772 ms before and 5.334 / 5.318 ms after.
Only the street results show a large, consistent difference.

### Repeating the opening on `ed5c08f0`

The first map, RafterPine, ran for 25.046 game years. This was a
fresh menu start with the same seed and seat order. The first 36,650
steps ran at 4×. The fast segment covered steps 36,700 through 180,700
in **35 minutes 8 seconds**, including stalls. That is the same world
time as two hours at 4×. The AI action limits stayed in wall seconds.

| Level | Company value | Lowest cash seen | Operating profit | Paying lines | Vehicles | Linked passenger lines |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Easy | 77,426,321 | 2,525,090 | 4,042,989 | 5 / 5 | 13 | 3 / 4 |
| Normal | 119,975,970 | 4,600,484 | 9,393,865 | 17 / 17 | 61 | 9 / 12 |
| Hard | 36,334,750 | -1,871,180 | 3,889,034 | 10 / 10 | 32 | 3 / 4 |

The final column counts lines in the largest passenger network with
shared stops, out of all passenger lines. Every company repaid its
loans. **The ranking failed.** Hard fell below both rivals. Its
account was overdrawn in 62 observations and it took a second loan
of 5 million over four years. A profitable final fleet can conceal a
difficult opening and a long gap in expansion.

One client recorded 3,659 consecutive world checks and no refusals
in 390 orders. Of 11,617 survey frames, 91 ran past 1.5 ms. The
slowest took 6.79 ms. Sending the reply peaked at 0.62 ms. A single
client cannot test agreement between computers.

The second map, WinterLynx, ended after 19,200 checked steps
(2.63 game years). The game logged a quit request and Windows
reported a hang on exit. Keep this partial run out of the ranking.
Normal again borrowed 16 million over five years. It opened the
same Halesowen to Nuneaton bus and declined the two-line plank
chain. At its last observation it had 6.67 million cash and 8 million
principal outstanding. The run ended before the last payment.
Neither build completed the ten maps.

### What the next offline tests cover

These changes have no subsequent in-game result yet.

- On RafterPine, the garage 2,773 m from Market Rasen had a 7,104 m
  road to it. A garage 3,392 m from Prescot had a 4,741 m road.
  The two service directions measured 2,342 and 2,325 m. The
  regression puts those lengths on synthetic streets. The operator
  must find a bus that can both get to work and pay for the service.
- A later survey found 38 of 288 residents using a line between
  two towns 2,383 m apart. The nearest garage for Hard was about
  4,465 m away. A separate test uses those counts with synthetic
  roads and two bus offers. Hard can try the faster bus. Normal
  needs more demand at its smaller share. Both decline a missing
  return path or a missing road length. The test does not establish
  what a live bus would have earned there.
- Normal placed a stop for Bexhill-on-Sea to Newark-on-Trent across
  the change from 1974 to 1975. The vehicle quote expired, leaving
  an empty line to cancel. In the regression, a withdrawn offer stops
  the next order and the first stop can serve a fresh bid later.
- The replacement test uses four sets of balances, fares and bills
  from Hard's first loan. The first truck fits. The other three
  purchases must wait for the bank. The test replays each decision
  separately. It cannot say whether Hard would have avoided the
  overdraft over the full loan term.

#### The bus trip before its first fare

The new `later_buses_drive_from_their_actual_depots` comparison
keeps the original 60-second preparation time, then adds a drive
from the depot in the purchase order to the line's first stop. The
test uses its own road lengths, speed and delay formula. Passengers
board only at departure. The AI sees the ordinary public surveys.

The markets use 1960 purchase and operating prices, fixed populations
and passenger traffic only. Each level made 480 starts on each
map with 25 simulated years per start. Both versions use 20 seeds,
two sets of loan offers per seed, 1× and 4× and all six orders.
The second draw shifts only the bank seed by 47. For the comparison
I ran the same simulator against the earlier AI source and collected
all outcomes, including the cases that fail the new regression.

Each cell gives **any overdraft / final cash at or below zero /
positive final cash and growth since year 20**. These overlap.
Every operator carried passengers and paid off its loans.

| Market and rules | Easy | Normal | Hard |
| --- | ---: | ---: | ---: |
| Four towns, `ed5c08f0` | 466 / 249 / 214 | 184 / 41 / 438 | 82 / 9 / 471 |
| Four towns, revised | 466 / 247 / 214 | 181 / 39 / 441 | 78 / 6 / 474 |
| Eight towns, `ed5c08f0` | 234 / 6 / 420 | 1 / 0 / 480 | 0 / 0 / 480 |
| Eight towns, revised | 234 / 6 / 421 | 0 / 0 / 480 | 0 / 0 / 480 |

The eight-town regression uses travel seed 8, bank seed 55, 4× and
the opening order Normal, Hard, Easy. Normal previously dipped to
−124,378 and finished with seven routes. It stayed solvent and
finished with nine in the revised run. Across all 480 starts the
median final cash for Normal rose from 34.34 to 34.58 million.
Hard's fell from 42.20 to 41.45 million. This is a mixed result.

Competition in the smaller market remains a serious problem.
Easy finished without positive cash in 35 of 160 starts when it
went first, 89 when second and 123 when last. A separate experiment
giving every operator a stronger preference for shorter loans
improved some final balances but increased overdrafts. The credit
rules for the opening loan remain unchanged. The simulations
cannot validate a 25-year company-value ranking in the game.

### Truck purchases during a loan

A new delivery route at the Daventry prices can earn roughly 244,000
a year after upkeep. Its terminal, depot and truck cost 1,712,108.
The regression gives a working company 3,250,000 in cash and 20,000
a month after upkeep from its existing service. With 24 instalments of
108,334 still due, only 1,129,984 is free by the last payment. Even
two full years of additional earnings leave a shortfall. The earlier
planner ordered both buildings. Normal and Hard now wait, and both
open the same route when cash rises to 4,200,000.

A second check keeps the farm, customer, truck and garage fixed.
Lengthening the road out of the garage from 1,050 to 4,400 metres
adds about 345 seconds without cargo at the planner's assumed speed.
That delays roughly 119,000 of the route's projected revenue.
Both operators accept the short approach and decline the long one
at two different stages, before the first route and when expanding.
The Witney regressions also exercise the short approach where
supplier and garage share the same street search area.
These are controlled decisions. They don't establish the outcome
of a full game with competing freight companies.

## Paying for the first vehicle in a small market

With costs for the 1960 vehicles, the 2.76 km Didcot–Oak test has
78 and 79 potential travellers in the two directions. At the assumed
ridership share a 70 km/h ten-seater earns about 70,100 more a year
than a 50 km/h ten-seater after running costs. The price difference
is 71,406. At 65 and 66 travellers the advantage falls to about 4,450
a year, too little to repay it in 3.5 years. Easy buys the faster
vehicle only in the first case. A one-way report of 157 people does
not justify the same assumption. These are estimates for choosing
a bus. The multiplayer tests allocate each actual trip to one company.

### Two towns and one supplier

Start a passenger-oriented company with no cash or buildings. Both
towns report six shopping and four work destinations. The sole lender
offers 5 million over 48 months with a 4% fee. A farm produces 42 units
a year and the town 3,608 m away wants 66. Easy initially built a bus
loop. Refusing that expense alone left it with no service because the
freight survey rounded the fleet up to two trucks for 42 units when
one truck could carry 36.85.
The extra 5.15 units bring in about 70,600 a year at the quoted distance.
Running another truck costs 129,943, even before buying it for 779,658.
A single truck meets the 2,250-second delivery target. Tighten the
target to 1,100 seconds and the AI refuses both options before building.

The short regression checks the first 400 seconds, including public
orders, prices, construction and assignment. A separate 25-year replay
starts from zero again. It charges the quoted 350,000 terminal, 582,450
depot, 131,200 annual upkeep on those facilities and both the original
truck and a full-price replacement. It drives the 3,935 and 3,938 m
roads at half top speed with 60 seconds per stop, first pickup 60 seconds
after assignment. The simulation caps sales at rolling annual supply
and demand, credits fares only on delivery and returns empty.

All three difficulties at 1× and 4× delivered 799 units, repaid
5.2 million and finished with 1.63 to 1.68 million, up from 0.65 to
0.70 million at year 20. The first receipt came in month 5 to 9.
The minimum balance was **negative** by 1.57 to 1.63 million. Even
four complete years at 42 units would leave at most 1.26 million
after running costs against 1.91 million of capital and interest.
This case tests recovery through renewal with overdrafts allowed.
It cannot demonstrate continuous solvency or reproduce the game's
routing, traffic, changing prices or company-value score.

### What the bank can change on the same road

The original single-company fixture above has just one loan.
For `the_only_delivery_must_cover_the_bank_after_renewal` start from
zero again, enable the competing-company policy and keep the truck
and its one customer. No second firm takes any of the freight. Give
all three levels the same four offers from the later bank draw for
seed 6. The four principals in millions are 39, 42, 56 and 8.

The first version of the price comparison favoured 13 years over
four for Easy. The fee on 39 million is 4.29 million. Easy delivered
799 units but finished 1.68 million below zero at 1×. Normal had an
even longer term and finished 3.55 million below zero at 1×. It had
priced a possible railway from the number of buildings, although
there was no intercity passenger count.

When one direct delivery is the only known business, the startup
survey now prices trucks that can carry the actual cargo. With this
offer list the 8 million loan covers the fleet, terminal and depot
with a 50% margin, one year of running costs and twelve instalments.
It takes 173,334 a month, against 277,500 on 39 million, and the term
fee is 320,000. The truck and its replacement still cost full price.

| Company | Speed | First receipt, month | Lowest cash | Cash after year 25 |
| --- | ---: | ---: | ---: | ---: |
| Easy | 1× | 6 | −1,710,859 | 1,508,746 |
| Easy | 4× | 9 | −1,724,727 | 1,560,167 |
| Normal | 1× | 6 | −1,689,096 | 1,530,509 |
| Normal | 4× | 7 | −1,710,859 | 1,530,509 |
| Hard | 1× | 5 | −1,689,096 | 1,508,746 |
| Hard | 4× | 5 | −1,689,096 | 1,508,746 |

All six delivered 799 units, repaid 8.32 million and renewed once.
This still depends on being allowed to operate through a cash deficit.
With the shorter delivery deadline and no other work, Easy waits
without signing the loan. A separate test checks that a possible
passenger railway retains a chance when the delivery can't be made
and the offer can fund a railway survey.

### Can one delivery pay the bank across different offers?

The previous example had a cheap loan available. The next comparison
uses 40 different sets of four offers, with the same farm, town and
truck at 1× and 4×. Run each difficulty both as the only AI and with
the flag for other AI seats. That flag affects the financing policy.
This experiment has one truck operator in both cases. No second firm
takes cargo. Each run starts from zero and lasts 25 years.

Before this change the company already knew how to price a single
truck, but it could still use a loan meant for a larger network.
For example, interest on 33 million over nine years cost 2.64 million.
Easy delivered 799 units at 1× and ended 31,596 below zero without
replacing the truck. Borrowing 20 million over six years instead
cost 1.2 million in interest. The company delivered the same cargo,
bought the replacement for 779,658 and finished with 628,746.

Compare the total fee for **one** known delivery. Leave cash for
the vehicles and works with a 50% margin, one year of running costs
and twelve payments. Also check the cash needed until the second
receipt, including a debit between station and depot construction.
A separate regression uses a slow truck on the same road. It meets
the 3,500-second delivery deadline. Its second delivery can come
after the last payment on a two-year loan. Easy now waits if
that is the only offer. With six-year funding available it opens
and delivers.

| Other AI seats | Level | End below zero before → after | Positive after renewal before → after | Mean final cash after |
| --- | --- | ---: | ---: | ---: |
| No | Easy | 3 → 3 | 74 → 74 | 1,195,680 |
| Yes | Easy | 12 → 3 | 61 → 74 | 1,195,680 |
| No | Normal | 4 → 4 | 76 → 76 | 1,152,655 |
| Yes | Normal | 32 → 4 | 48 → 76 | 1,152,655 |
| No | Hard | 4 → 4 | 76 → 76 | 1,150,478 |
| Yes | Hard | 32 → 4 | 48 → 76 | 1,150,478 |

Each row covers 80 starts. Both variants delivered 799 units in
every run and repaid the loan. The figures isolate this financing
change after the earlier truck fixes on this branch.

All 480 still went below zero. The mean minimum improved from
−2,145,184 to −1,934,407, although 31 individual troughs were
deeper. The worst ending balance improved from −4,111,596 to
−181,596. Two sets of offers still charged at least 2.61 million
in interest. The operator could keep the truck working but could
not fund its renewal within the test. Six more Easy runs ended
positive without a replacement. A bank balance alone misses this
expense.

### When departure times change the result

**Starting on a long route.** On a two-town map the terminals are
5 km apart. At 4× speed, after the 20-second action gaps and the
first two fare cycles, the 8 million loan over two years lacks
enough cash. In the failing test Easy took the loan, delivered
nothing and lost the 400,000 interest. Rechecking the same budget
before borrowing selects 24 million over three years. It delivers
799 passengers, repays 25.2 million and ends the 25th year with
5,508,857, including growth of 2,376,270 over the final five years.
The minimum is −1,994,435. At 1× the original offer still fits.

**Adding a bus.** A separate test holds the queue, vehicle and
920-second round trip fixed. The garage entrance is about 707 m
from one stop. A bus leaving for the opposite end travels about
400 seconds longer without earning. A 1.24 million balance can
cover the nearby departure. At 4× speed the far end must wait.
It gets its bus when the balance reaches 1.78 million. These
are cost checks on a working service with supplied accounts.

**A rival already serves the line.** The three-town test uses
travel draw 17, bank draw 64 and Normal, Hard, Easy in that order
at 1×. Before changing when Hard checks credit, compare runs with and without wait
time in Hard's choice of bus. Normal has already started serving
the three pairs before Hard's first bus reaches the timetable.
Hard opens the same two lines at the same times. The first is a
70 km/h ten-seater instead of a 50 km/h ten-seater. It costs
71,406 more up front and 11,901 more a year.

Hard delivers 944 passengers instead of 373 and ends with
1,908,090 instead of −3,177,195. Normal still earns, but its final
balance falls from 13,298,626 to 6,381,936. Easy finds no unserved
line in either run and stays debt-free. Hard still dips to
−1,377,691. This case checks recovery against a competitor. It
does not demonstrate a win over Normal.

### When it is worth borrowing for a second route

Three towns, Easy as the sole AI, travel and bank draw 7 at 1×.
The usual offer of 5 million costs 200,000 over five years.
The alternative of 18 million costs 1.44 million over eight years.
The monthly payment rises from 86,666 to 202,500. The extra time
helps only if there are routes to invest in.

The town reports show 148 unserved journeys between Didcot and Oak
and 110 between Ely and Oak. In both cases each direction has enough
travellers for a bus at the usual share. Each can pay for a bus and
its own works. The prospective longer term ends within the life of
the quoted buses. The 5 km road to Ely does not enter the calculation.

| Opening | Lowest balance | Passengers delivered | Balance after year 25 |
| --- | ---: | ---: | ---: |
| Five years | −922,858 | 1,924 | 12,046,395 |
| Eight years | 0 | 2,410 | 17,459,383 |

Both runs repay their loans and operate three services. The low
balance includes the zero at founding. On the longer loan the last
five years add 4,829,602, less than the 5,093,602 on the short one.
The benefit here came earlier. A second test removes a market, gives
it to a competitor, reduces traffic or offers only one-way demand.
Those cases retain the ordinary loan.

### When a rival opens during the bank check

These are ordinary zero-cash starts in the offline three-town
economy. Keep the 1960 catalogue, 1× speed, the same random draw
for travel and bank offers, and the order Normal, Hard, Easy.
No driver sees anyone else's intentions. A route appears in the
public town report once another company assigns a vehicle.

On draw 10, Easy used to sign for 40 million just before the
last route disappeared. It paid 4.4 million in interest without
carrying a passenger. On draw 14 it lost 250,000 the same way.
A second read after a purchase and an assignment can reveal the
new route before signing. Both times Easy now waits at zero. A
separate test keeps the route available and requires the AI to
take the current offer and open the service.

Normal had another problem. It took 126.5 seconds to place the
next order in the long-loan timing test. A 23-year loan outlasted
the bus and fell outside the earlier rule for loans above
40 million. With room for both openings, twelve payments and two
replacement buses, Normal and Hard can look for another route as
soon as their ordinary order spacing permits.

| Draw | When Normal checked | Normal after 25 years | Hard after 25 years |
| --- | --- | ---: | ---: |
| 10 | Next regular survey | −8,525,275 | 16,023,416 |
| 10 | Earlier, same loans | 8,545,442 | −554,665 |
| 10 | Earlier, Hard checked availability again | 7,322,582 | 1,817,635 |
| 14 | Next regular survey | −1,039,032 | 5,931,111 |
| 14 | Earlier, same loans | 4,814,519 | −476,715 |
| 14 | Earlier, Hard checked availability again | 5,246,142 | 2,752,534 |

On draw 10 Hard sees only one free pair after the second check.
With 92 travellers it estimates 108,730 a year after costs.
Fourteen more years of that would earn 1,522,220. The additional
interest on the longer loan is 1.6 million. Switching from 40
million over 23 years to 35 million over nine years saves that
fee, but the monthly payment rises from 160,870 to 350,000.
Hard dips to −2,301,847, deeper than the earlier −874,660.
With four additional travellers the comparison favours staying
on the longer loan. On draw 14 the shorter offer is 5 million
over five years and the low point is −949,162. Both companies
finish with service, no debt and positive growth in the final
five years on both draws. That still leaves Easy without customers.

Replaying draw 17 with bank draw 64 after these changes gives
Hard 1,232 deliveries and 4,703,577 at year 25. Normal finishes
at 3,775,488. This result includes the change to when the companies
check the market, unlike the earlier comparison of departure times.

### When Easy's first choice fails

With no local destination counts, the visible district centres still give
a useful upper bound on ticket revenue. On the compact map a 430 m shuttle
cannot even cover its bills with full buses in both directions. Buying
a garage for it left Easy 697,540 below zero after 25 years in the first
failing case. Pricing two branches together, then still adding the shuttle
from the shared garage, ended at +183,884 but lost 117,041 in the last
five years. Checking the cost of the stops even at a paid-for garage
left +559,278 with 258,353 earned in those five years. The two routes
reached Didcot and Ash from Oak. All six start orders, speeds and bank
combinations in the regression finished positive and growing. Each
went below zero at some point.

A separate problem appears when two operators build at the same time.
At 4× speed, seed 2, order 2, bank offset 47, Easy and Normal dispatched
on Oak–Ash at game seconds 932 and 938. Neither could see the other
service before buying. Easy sold its last bus after 54 delivered riders
and ended at −5,678,169. Letting a bus that previously paid wait one
round for its next fare, under the same conditions as Normal and Hard,
produced 951 deliveries, +139,025 at year 25 and +470,406 in the last
five years. The low point was still −2,253,328. With the more expensive
bank draw at offset 0 the same change improved −9,942,501 to −2,738,451.
The business was growing again but had paid 4,290,000 in interest.
The extra round does not make every loan sustainable.

### Hard as the third operator

On the three-town map, seed 7, order 0, the other companies were
already running on all three pairs. At 1× and bank offset 0, Hard's
one service between Didcot and Ely carried just 121 riders in total.
After the buses were gone the stops and garage still cost money.
The operator ended at −3,271,230. The second branch to Oak,
from the existing garage and a shared stop in Ely, took the company
to 727 deliveries, +2,930,516 and +1,843,662 in the last five years.
The minimum balance was −807,838. Normal earned less with a rival
on the second route and still finished ahead of Hard. At 4× both
runs lost money. Additional competition does not guarantee a
lasting share of the market.

A separate quotation test holds the demand and the depot fixed.
Half of 90 unserved trips over 3.69 km estimates 152,068 in annual
sales. After 68,731 in running and stop costs, the eight-seater
covers its 226,386 purchase price in under three years. The usual
express would need around 191,000 a year. The slower bus still
has to drive 3.43 km from its depot. Accounting for that delay,
one stop and the first bill, five years leave a shortfall at the
last payment and six are sufficient.

### Bills between purchase and assignment

The report used to price a relief bus can precede both commands.
The old comparison allowed for the drive to the first stop and
the first paid leg but missed the delay before assignment.
At 4× Easy bought a 354,390 bus with only 598,305 in the account.
The extra debit before its first receipt brings the budget
to 598,306. The same test for each level uses its own action
interval, a 2.1 km drive from the garage at a nominal 70 km/h
and a measured round of 700, 750 or 780 game seconds. All three
can afford the bus with six months of bills at 1×. At 4× they
need seven months and now wait even one unit below that amount.

### Two buyers for one supplier

A second town can need the farm's output without making a second
profitable route possible. Even selling the full 42 units over
1,392 m at 3.8 per metre pays only 222,163, below the 261,143
in annual costs. The other delivery over 3,608 m can support
the truck. Listing the nearer buyer first used to bypass the
check for a single source of income. At 1× Easy took 39 million,
paid back 43.29 million and finished at −1,681,596.

With the same four offers from bank draw 6, all three levels
now took 8 million at both 1× and 4×. Each delivered at least
550 units, paid 8.32 million, replaced the truck once and ended
year 25 with positive cash. These runs enable the competition
policy and use one fleet and one supply ledger. In a separate
test with the distant order capped at 12 units and too few
passengers to start a railway, all three waited without taking
a loan, then bought a truck when that order grew.

### When a freight loan would buy an empty shuttle

The missing-count test also runs before the first loan. With 50
residents per town and no supplier, Easy used to take 5 million
and dispatch a bus whose fares could never cover its bills.
Checking only the loan left a second failure. Once the farm opened
the same operator borrowed against a delivery but still bought
the bus. Repeating the same test at the construction decision
kept the company debt-free until the farm opened, then it took
8 million and sent the truck. This works with and without another
AI company configured. At lower facility prices a 500-person
town can support a shuttle and a 50-person town still cannot.
That comparison checks the opening decision only.

### When a short loan saves more than the extra years could earn

On the three-town map with bank draw 5, order 4, Normal opens
first. Easy finds one free pair. By the time Hard arrives every
pair has a service. A loan of 40 million over eleven years at
9% costs 3.6 million in interest. One of 8 million over three
years at 4% costs 320,000. The extra eight years would need
410,000 a year to offset the fee difference.

At 1× Easy improved from −1,909,556 to +319,504. Hard went from
−1,461,065 to +2,062,531. With the smaller loan, all three delivered over 600 passengers,
repaid their loans and ended year 25 with more cash than at
year 20 at both clock speeds. The short loan still involves
a temporary overdraft. In a separate quotation test two strong
starter services can support the longer term.

### Give the bus left on the line a chance to pay its own way

In the two-bus example each bus costs 59,065 a year to run.
With 66,177 in fares the annual result reads −51,953, even just
after selling the first bus. The same fares would pay for one
bus with 7,112 left over before fixed costs. With a 700-second
round the remaining bus gets one more trip. A continued loss
at seven months still closes the line. A broken service, another
vehicle or an unpriced model cannot use this grace period.

On the three-town map with demand 16, bank 63, order 3 and 4×,
Hard ended with 12,279,350 in place of 8,310,300. It carried
2,241 people in place of 1,920. Easy carried 966 in place of
1,233 and its closing cash fell from 6,693,189 to 3,922,416.
Across the 480 three-town starts Hard still led in 342.
Easy lost two positive finishes and Normal gained two. This
corrects a reason to close too soon. It does not rescue a line
that keeps losing its riders.

### Check demand for a second bus after opening day

At 4×, demand 17, bank 17 and order 2, Normal opened two
intercity routes. On Hard's first route a 60% average load,
14 waiting and a reported profit of 166,296 triggered another
bus in month 25. The queue disappeared. Hard cut back both
services and eventually closed both after just 126 paid trips,
ending at −6,960,730. Allowing time for two rounds on a partially
filled starter bus gave 982 paid trips and a balance of 3,274,269.
Normal earned 4,296,919. Easy waited without a loan. Hard still
dipped to −2,151,386. With bank 64 Hard also kept service and
finished above year 20 at both clock speeds.

In the 480 three-town starts this saved four negative finishes on
Hard, but also cost it three outright leads. Waiting on every new
line cost eight leads. The narrower check leaves full buses and
larger networks alone. A separate 555-second route tests the
threshold at nine and ten months, both sides of the load limit,
and the same company outside competition or without debt.

### When Easy can only put one bus to work

As the only AI with a fast clock, Easy could be restricted to a
single bus while pricing models as if it could send a second one.
With 198 prospective travellers between Ely and Oak the 50 km/h
bus cost 282,984 and forecast 124,081 a year. For another 71,406,
the 70 km/h bus forecast 223,594. On a two-year loan of 9 million
at 3% the bank takes 386,250 a month.

On the three-town map with demand 11, bank 58 and 4×, the slower
bus carried 505 people with 39 still waiting in year 25. Easy
ended with 25,894 on one line. The faster opening reached three
routes, 1,442 people and 7,070,892. Its low point improved from
−1,405,099 to −1,344,807. At normal speed the staggered pair of
cheaper buses is still available.

On four towns with demand and bank 10 at 4×, the first version
of that change left Easy with 33 waiting on Oak to Ash at renewal.
It replaced the only bus with a smaller, slower model. Its last
five years lost 27,456. Didcot also had two strong alternatives
between 4 and 6 km. Both could start from the same garage. Letting
the better offer compete for the opening, with no other AI in the
room, got six lines and 3,443 paid trips. Easy ended at 21,591,741
after dipping to −2,452,896. With only three towns there is only
one long link. Starting nearby still yields 1,711 trips.

A longer drive can also be unaffordable. For demand 7 and bank 54
at 4×, rejecting an unaffordable favourite only after asking for
the road took 732 game seconds from borrowing to dispatch. Checking
the direct journey against the repayment reserve first puts the
affordable bus on the road within five game months. The actual
road still has to pass both ways. Across 1,200 starts as the only
AI on two through six towns all companies had passengers, service
in operation, no debt, positive cash and growth from year 20 to 25.
A two-year loan can still run out long before the business recovers.

### Two routes must also pay for their shared works

In the three-town fixture with only one bus model, Oak, Didcot and
Ely each publish six shopping trips and four work trips within
town. Neither local services nor an independent intercity start
can cover the investment. Each branch considered separately could
justify a bus and an outer stop. With 80 potential travellers on
one arm and 60 on the other, that left too little for the central
stop and garage. All difficulties still borrowed eight million
and built nothing. In contrast, with 58 each way on one arm and
35 each way on the other, the branches can cover the common
costs. Easy used to take the loan even when it would skip that
opening as the sole AI. The first 25-year replay finished on
−400,000, exactly the loan fee, with no passenger carried.

The bank check and the building decision now use the same joint
quote. On a smaller offer the second branch used to wait for the
first one's accounts. The sole Easy operator can now check that
specific branch again on its next turn, under the usual cash,
road, competition and transfer checks. It can choose a four
million, 13-year loan at 3% when a five million, four-year loan
at 4% fails. With no suitable offer or too few riders it leaves
the loan alone. A road closure or an expensive construction quote
can still stop a project after borrowing.

On the first working pair Easy sometimes dipped at the final loan
payment. A stop within walking distance of another active district
as well as homes helped. Doing this on every Easy project hurt
other operators on three-town starts and increased Easy losses
on four-town starts. Easy uses this preference when sharing or
reusing a garage. No extra passengers are credited for coverage.
The offline ledger pays by the distance between stops, so changed
fares and departures can account for the difference without proving
any improvement in actual passenger catchment.

With the eight million, 12-year loan at 5%, both buses driving
from the actual garage, 20 trip timings and both 1× and 4×,
all 40 sole Easy runs stayed nonnegative and ended year 25 with
two active, profitable services, one garage and no debt. The
smallest final balance was 2,161,864. All grew after year 20
and delivered at least 1,000 passengers. This is a fixed example
of a workable pair. Its loan, vehicle and district data are
specific to the example.

### Fares still on board

The alternate small region moves the towns and their district
centres, streets and kerbs together. It also changes intercity
demand and the bank draw. Keep the service timing and the local
population on the original seed. Rebuilding each street's midpoint
matters since the stop gets built at the kerb. Earlier experimental
runs that moved just the endpoints were discarded.

In Hills with two towns, travel seed 6 and bank 145, the lowest
total fee on offer was three million. At 1× Easy grew to two
buses. At 4× its first bus made far fewer trips. With 86 potential
travellers and a direct distance near 4,578 m, ten seats at 50
and at 70 km/h both look profitable. The slower model has the
better return over 3.5 years if every ticket is paid by then. But
the time between payments is about 0.50 years for one and 0.37
for the other. When restricted to one bus as the sole AI, Easy
allows for the final leg's fares to be outstanding. Each quote
still has to pay for itself on the same demand.

The 4× service went from 477 deliveries and a deficit of 1,131,020
to 584 deliveries and 48,752 in cash at year 25. It still went
3.42 million overdrawn. The activity test requires passengers
delivered, a positive balance, no loan outstanding and growth over
years 20 to 25 at both speeds.

### Competition for the first departure

In Hills with four towns, trip seed 0, order Normal, Hard, Easy,
at 4×, Easy started a bus from Ely to Ash. Hard had also seen an
unserved pair. Hard left at second 1,018 and Easy at 1,043.
Easy finally picked up ten people at second 2,038 and sold the bus
before they got off. Vehicle age included the opening delay and
the trip from the depot. Zero reported load can mean unknown.
One extra round saved the trip, but neither bank 83 nor 139 gave
a positive closing balance from that route alone. Varying dispatch
time by a fixed offset did not resolve both. No such delay was
added.

Count the passenger stops visible at each town before choosing
between still-unserved pairs. Ely already had two rival calls.
Oak and Ash each had one. Easy then chose Oak to Ash and delivered
791 and 1,379 people with the two sets of bank offers. Cash reached
746,010 and 3,931,844 respectively. It was still below zero at some
point in both. The change affected the order of eligible bids. It gave the
company no extra customers or higher fares.

### A second chance to earn before the bank is paid

On Compact at 4×, travel and bank 0, Normal, Easy, Hard in that
order, Easy entered after two services had opened. It picked
Didcot to Oak at second 812. By its next expansion at 1,378,
Normal had already claimed Oak to Ash. A single garage with two
bus lines delivered just 582 people and lost 2,962,805 over the
25 years. On the next available turn after assignment, look for a
second service when the towns already have at least two rival
passenger stops between them. The same loan still has to cover
two services and a year of instalments. Easy assigned the second
bus at 1,132 and carried 1,208 passengers in total. The worst
balance rose from −3,111,046 to −1,735,962. Cash at year 25 was
930,548, up 585,879 since year 20. Both rivals also grew over
those five years. A faster survey still leaves 20 real seconds
between orders.

A longer ride can also be the better opening. Count only long
bids with both directions busy, ordinary fare and enough time for
the bus to return within one game year. When the total interest
is within the two-service budget, a lead of at least 50% over
the local bid lets Easy take that opening. In Districts with three
towns at 1×, seed and bank 18, Easy started first. It went from
898 passengers to 572 and from −636,335 to 748,001. Fares depend
on the distance travelled. Normal and Hard finished with 720,152
and 921,096. Hard previously ran out of business on the long
corridor at a cost of 3,839,696 overall.

An existing test caught a problem on the same layout with bank
and demand 7. The long route ended with 1,130,429, but lost
43,425 in the final five years. The first express ran full at
the end of year 15. Easy replaced it with a smaller, slower model.
Price the seats at risk on a competing one-bus service as well.
Keeping the express brought in enough to finish with 2,559,253,
up 752,145 over the last five years. Easy delivered 528 passengers
instead of 430. A separate price test verifies that Easy can still
wait for cash or switch down when the light bus will do.

### Keeping the second route in service

On Hills with three towns, seed 13 and bank 152 at 4×, Normal
already served both corridors. Hard entered last and competed
with a light bus on its second route. It kept only one service,
delivered 564 people and finished with 277,250. On a second route
connecting with its first while still repaying the bank, Hard
compares the wait for a missed departure in each direction.
This prices the proposed service from its own timetable. It cannot
read when the other operator plans to send a vehicle. Only direct
riders can justify the cost. The express kept both routes running.

That change alone left Normal with 3,929,504, down 4,163 over the
last five years. Two express buses on its Ely to Didcot route
were due for renewal less than two years apart. Each carried
ten people. At 77% load they needed 15.4 seats per old round.
The cheaper replacement supplied about 5.88 in the same time
including the stops. A first downgrade would still leave enough
seats. After both, about 3.63 paying seats per round would be at
risk. One express could protect those seats. Count the additional
risk only after the second bus comes due, up to 3.5 years from
today. Cap the value at receipts per occupied seat and the normal
fare. Require enough to cover the full premium and running costs.

With both changes, Normal renewed the first of those two buses as
an express and the second as a light bus. It ended with 6,351,770.
Hard carried 989 people and had 3,413,895. Easy had 5,479,372.
All three grew from year 20 to year 25. The order here is still
Normal, Easy, Hard by cash. Keeping a viable service is easier than
winning from the last seat.

### Where to put the first garage on a shared route

In Hills with three towns, seed 14, 4× and order Normal, Easy,
Hard, Hard could pay for a slower model between Ely and Oak.
The 70 km/h bus needed 101,254 a year to recover its price in
3.5 years. Half the unmet demand suggested just 95,775. With
no clear lead on the next branch, both garage sites looked
equally good. Only one could reach Didcot within 3.5 km.

Count the other towns within reach with outstanding journeys
before ruling out services that cannot yet start by themselves.
This breaks the tie on that first garage. The next bus needs
the same fare evidence and a checked road from the garage.
With bank 97, Hard went from 291 deliveries and −1,989,984
to 853 deliveries and 1,577,864. On bank 153 it went from
323 and −3,478,752 to 936 and 545,374. Normal still earned
money. Easy was growing but over a million below zero at year
25 on both bank draws. A better placement for one operator
can leave fewer riders for another.

### Enough seats but fewer departures

Two 53 million loans on Compact came due after all the opening
buses needed renewal. Both runs were at 4×. On seed 0, bank 47,
Normal, Easy, Hard in order, Hard's ten-seat bus between Ash
and Didcot ran at 47% load. Eight seats would have been plenty.
But the round would take about 1,281 seconds instead of 952,
cutting departures by 25.7%. The year's receipts were 331,702.
At the ordinary fare for 4.7 occupied seats the estimate is
capped at about 252,000. Losing 25.7% of that would cost about
64,650 per year. Keeping the express costs about 57,907 more
per year including recovery of the purchase premium in 3.5 years.
This is a risk estimate. Individual passengers do not have a
published probability of taking another service.

Keeping the frequency on this one-bus line took Hard from 1,436
deliveries and −264,288 to 1,558 and 2,432,987. With demand 16,
bank 63 and Hard second, the result went from 1,633 and −489,329
to 1,775 and 1,285,412. Both other companies finished positive
and growing in both starts. Hard still went 608,438 below zero
on the second. In the separate replacement test removing facility
bills makes early repayment attractive. With the debt already
paid, Hard takes the cheaper bus.

### When the loan outlasts the first bus

The small-market bank test offers nine million for four years
at 4% or 40 million for 23 years at 11%. Total interest goes
from 360,000 to 4.4 million. The tempting part of the second
offer is the time to earn it. The quoted bus lasts 15 years.
On three towns with two free corridors, Easy checks whether
the first route alone can close the gap by the first renewal.
Normal checks both if it already sees competition. Even with
a 53 million alternative in that case, it chose the short loan.
Change the lifespan to 25 years and both take the long offer.

Shortening every comparison was too aggressive. If both fees
exceed the budget for two starts, comparing through renewal
can favour a loan costing 2.8 million in fees that gives the
company much less time to earn it. Keep the full-term test for
that choice. Nor did a shorter forecast help Hard. In one
four-town comparison its temporary deficits went from 86 to
126 out of 480 with no reduction in closing losses. A smaller
fee and a better minimum balance are different objectives.

### The last working bus

In Districts with three towns, travel 7, bank 54 and start
order Easy, Normal, Hard at 1×, Hard began on a 24 million
three-year loan. When its only bus reached 90% wear there was
307,458 in the account. The same express cost 354,390.
With the slower model it later lost its traffic, closed the line
and took a new 49 million loan over 24 years at 11%. The idle
garage and stops still cost 155,000 per year. The balance of
45,074,140 at the end of the run included 45,597,220 still owed.

Applying the route exclusions at the bank removed that second
loan. The company still closed, with −148,780 at year 25.
A separate test keeps the garage and stops, makes a different
route available and checks that all three levels can borrow for
it. It has to pay for the old facilities too. The new bus reuses
the garage and one stop.

Hard had no other vehicle or debt and its annual earnings after
upkeep were positive. It could wait for fares before giving up
the express. With this change the company kept one bus running
and delivered 504 people. Its final balance of 1,519,298 was
583,843 above year 20. Easy lost some traffic and finished with
1,436,364. All three were growing, but only Normal avoided a
temporary overdraft. On the same start at 4×, Easy was only
10,710 ahead of year 20 at the finish. The separate replacement
test forces both an intervening payment and a bus reaching 100%
wear without another payment.

### When one line cannot pay the bank

On a three-town map a cautious operator can have a paying bus
and nowhere else to go. In the staged test, another company
carries 10 of 136 people in each direction on a 5 km route.
Easy could reuse its transfer stop and garage. One third of
the remainder gives 84 prospects, worth 384,720 a year at a
40% share before capacity limits. After 59,065 to run the bus
and 31,000 for the new stop, this covers the required annual
return of 101,254 on a 354,390 bus. With 71 instead of 136
people each way, the ceiling drops to 96,188 after those bills
when keeping the fractional share of 122 prospects.
The second case passes the gap test but cannot pay for the bus.
A separate control offers an unserved branch and checks which
town gets the service.

In the 25-year replay with district reports, draw 8 for both
demand and offers, Hard, Easy and Normal acted in that order.
Easy previously ended 1,151,617 below zero at 1×. With the new
branch it carried 929 riders and finished with 922,303, including
681,586 gained in its last five years. At 4× it carried 838 and
ended with 198,387 after dropping one route. Hard finished above
15 million at both speeds. Normal never borrowed or started.
The shifted layout with demand draw 7 and offer draw 146 also
ended in profit for both active companies at both speeds. Easy
still went overdrawn in all four starts.

### Planning cost on a dense map

The offline `dense_passenger_survey` measures Hard's time in
`Brain::answered` until the first borrowing decision, or with
15 million available, the first road request. It excludes
preparing replies and checking real streets. Each figure is
the median of five runs of 31 fresh decisions with the AI
crate optimized, on the same PC. Times are in microseconds.

| Towns | Bus models | Loan before | Loan after | Road before | Road after |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 20 | 8 | 35.2 | 33.6 | 81.7 | 80.4 |
| 160 | 48 | 1,149.3 | 423.7 | 2,374.6 | 1,208.3 |

For a given bus, carrying every expected passenger with one
vehicle bounds the return from above. After a funded quote,
a model that cannot beat it even on this basis needs no full
timetable. The loan forecast preserves ties because two models
with the same margin can have different capital costs. An
estimate limited to one vehicle also needs no fleet rounding.
The small survey results overlap across repetitions. These
measurements do not predict frame rates.

An experiment advancing the offline clock straight to the
next decision, departure or month end matched the orders,
times and accounts across 96 scenarios at 1× and 4×. Across
two batches the ordinary clock took 93.7 s against 92.8 s for
the shortcut, with the faster method differing by batch. The
committed replay keeps its usual clock.

### One corridor, three bank decisions

On the 5 km two-town start with demand and offer draws both
5, Easy originally paid 3.6 million in interest. Its short-loan
comparison had excluded the only route it was willing to build,
because it lay outside its usual 4 km range. The 8 million
three-year loan costs 320,000. Even eight extra years at the
full express margin of 241,043 cannot earn the difference of
3.28 million. The shorter loan still has to finance a year of
instalments and pass the wait for the first fares.

With Easy acting first at 4× it had ended 610,743 below zero.
Changing just the financing broke Hard's business when the two
shared the route. Two further checks matter here.

- With 139 unserved travellers Hard's forecast was half the
  remainder. Cutting 69.5 down to 69 before applying the 40%
  share loses 2,290 of yearly fares. That put the express
  3,062.50 short of recovering the 1,073,590 opening in 10.5
  years. At 69.5 the margin is 20,982.50 above the same test.
  The control with 138 travellers still buys the cheaper bus.
- Keeping the express at renewal also mattered. A separate
  measured-round test uses ten seats every 1,130 seconds and
  55% load. Eight seats every 1,530 seconds can still carry
  the riders, but now a passenger just missing a bus could
  wait over a year. On 250,000 in receipts, the income exposed
  by the frequency cut is about 65,400 a year, enough to
  cover the 57,907 annual premium. The controls include a
  quicker alternative and incomplete coverage of site costs.

With both changes Easy ended with 667,707 and Hard with 2,194,168,
both free of debt and ahead of year 20. Both had been overdrawn.
Normal found no viable route and stayed out without borrowing.
Moving Hard's first garage to the side without a recorded rider
also worked in this example. Across 480 starts it cost Hard 92
positive first places on the same layout. That change was discarded.

On the shifted two-town layout with demand draw 6 and offers 145,
neither rival ever opened. Even in a room with other companies
Easy still has to wait to collect the last leg's fares. Counting
those receipts as outstanding changed the bus it chose. At 4×,
477 passengers and a loss of 1,131,020 became 584 passengers and
a balance of 48,752. At 1× it finished with 183,045. Both results
are fragile. The low at 4× was −3,420,375.

For Hard and Normal, the single route in draw 3 with offers 50
cannot reasonably carry the usual 56 million loan at 10% over
23 years. At 1×, acting first, Hard delivered the same 590 people
after switching to 7 million at 3% over three years. Cash went
from −938,250 to 4,097,360. Even the smaller loan left it 973,425
overdrawn at its lowest. On draw 4 with offers 4, both directions
could already fill a second bus past Hard's expansion threshold.
Keeping the ordinary comparison there avoided an overdraft at
both speeds. No extra bus is ordered on the strength of the forecast.

### When a relief bus is slower than the one in service

A controlled 4× replay uses a full bus on a 920-second round
and a queue of 38. The 70 km/h model is no longer for sale.
An 86-second order and 102-second drive to the first stop are
followed by a 460-second passenger leg on the old timetable.
Allowing 130 seconds for stops per round, the 50 km/h model
needs (920 − 130) × 70 / 50 + 130 = 1,236 seconds per round.
Its first fare takes 618 seconds from the stop. With 121.75
seconds per month, the wait goes from six to seven months
rounded up. The balance has to cover the debit on arrival too.

Easy bought the slower bus with 1,210,000 in hand. The new
reserve prevents that purchase. It still buys with 1,375,000
or at the lower balance if both buses run at 50 km/h. This
tests the offer and the timing of the bills. It does not show
how much the vehicle will earn in the game.

### Return departures on a contested link

In a three-company market the seats offered on a longer round
can be cheap but the riders can leave before the next departure.
Compare the same bids with and without a separate allowance for
the return wait on Hard's first two lines while servicing a loan.
The allowance applies to its choice of bus on an already served
route. It changes no fares or passenger counts.

On the three-town layout, draw 11, offer draw 58, 4× and order
Normal, Easy, Hard, two buses dispatched at seconds 1,040 and
1,064 in both runs. The 70 km/h pair served 894 passengers against
546 at 50 km/h. Hard's balance at year 25 rose from −575,079 to
3,836,470. The lowest balance rose from −2,654,926 to −1,745,698.
Easy finished above 330,000 and Normal above 1.5 million.

The isolated comparison covers 480 rooms per layout. With
three towns Hard gained seven first places on the regular map
and thirteen on the hills. Eighteen of those twenty gains came
from the last seat. Hard ended negative in five fewer rooms.
Passengers can only pay one company for a trip. In these rooms
the count of negative finishes rose by six each for Normal and
Easy. The two-town and four-town trials without local counts
and both river trials were unchanged. Further comparisons below
include changes to the first routes themselves.

### When a bus and a truck could share the opening garage

The offline trial `deliver_goods_or_carry_people_as_their_markets_change`
starts one company with no cash, no works and no vehicles. Two towns
5 km apart report 0, 36, 48, 72 or 96 potential passengers each way.
At each level, six traffic and driver draws, four independent lists
of 1960 bank offers, two speeds and five markets give 240 accounts.
The two towns also have ten local trips apiece. A supplier makes
42 planks a year for an order of 66, with a 3,608 m paid leg.
The test charges actual purchase prices in the fixture, empty
returns, both kinds of facility and vehicle running costs. Both
services have to drive from their actual garage. One passenger can
pay once and the sales ledger pays only for accepted cargo.
There are no competing companies or growing towns in this test.

Use the same 25-year replay with the planner at `8aac27ac` and the
revised planner. A growing balance is positive, free of debt and
higher than the year 20 balance net of principal. The minimum
includes the monthly debit before receipts. A negative month
counts only when the month ends below zero.

| Level | Positive at 25 | Positive and growing | Dipped below zero | Negative months across all runs | Mean end cash, millions |
| --- | ---: | ---: | ---: | ---: | ---: |
| Easy | 0 → 240 | 0 → 240 | 240 → 220 | 62,940 → 17,279 | −9.12 → 6.03 |
| Normal | 240 → 240 | 238 → 240 | 216 → 215 | 16,835 → 14,930 | 6.60 → 7.62 |
| Hard | 240 → 240 | 240 → 240 | 216 → 216 | 16,791 → 14,471 | 6.69 → 7.79 |

Easy used to build local buses in both towns even at ten trips
a year. Now it can start with the paying delivery. At 48 people,
draw 0, offer draw 6 and 4× it delivered 800 units and carried
510 passengers, ending with 7,118,995 after a low of −1,585,665.
At the same demand and speed on offer draw 5, Hard dispatched
its truck at second 57 and its bus at 121. It finished with
7,631,398 against 4,346,753 in the control. Its months
below zero fell from 97 to 54.

There is a limit to what the first truck can cover. Even 42
units paid in full would bring 575,837 per year before 131,200 in
facility costs and 129,943 for the truck. Opening costs 1,712,108.
The best of these 16 loan offers for that idealised operation still
leaves a gap above 630,000 by the final payment, even before late
receipts or replacement. This test permits an overdraft as in the
earlier road trials. Positive cash at year 25 does not imply the
operator could survive a bank that stopped service on the first
negative balance.

On the 20 million loan over eight years at 8%, even the last
replacement can be close. At 4×, draw 19, with no intercity
passengers, two ordinary depot quotes used to end the search
on a street 258 m from the supplier. Pricing the closest eligible
street too gets the truck to the supplier from 142 m along the
road. The last delivery arrives a month earlier. Replacing the
truck after keeping a year's bills leaves 293,745 by year 25.

The last five Easy starts that lost ground after year 20 were
saving for a second garage despite having a usable road from
the first one. In the 48-passenger market with draw 9, loan
draw 83 at 4×, reusing the bus garage moved the first truck
from second 35,902 to 29,090. Cash at year 25 rose from 872,780
to 2,839,684. The final five years went from a loss of 795,234
to a gain of 2,334,718. At 1× the same change took the balance
from 720,212 to 2,769,097. The minimum cash in all 720 starts
was unchanged by this particular extension. All three levels
still reject a missing road, a drive beyond 4.5 km, or a garage
for another mode.

### When two routes fit the same garage

In the small competitive markets, a profitable single route
can leave a good second connection on the wrong side of town.
Compare one route with a two-branch opening before committing
to either. Keep the same interest bill, reserve and construction
checks as for the independent route. If a rival has served the
other branch in the meantime, the second purchase can still fail.

In the 1× three-town Hills trial with traffic draw 7, offer
draw 90 and order 0, Easy used to carry 548 riders and finish
3.16 million in the red. With the shared garage it carried
1,089 riders on two routes through three stops. All three
companies paid off the bank and ended positive. Easy finished
with 2.12 million, though the low point was still −1.06 million.
In the three-town Districts trial at 1×, draw 13, offer draw
13 and order 5, Hard carried 1,825 riders instead of 1,082
and ended with 13.09 million instead of 4.54 million. It
avoided the previous 0.51 million overdraft.

These two starts are regression examples. Across all 480
three-town Districts trials the change alone added four Hard
first places by positive cash, with five fewer Easy losses.
On Hills the same count moved by five and seventeen respectively.
Normal keeps its current opening. Giving it the same preference
for the hub took viable starts away from other operators on
the smallest maps.

### A bus that needs the other lines to pay the bank

In the River fixed-start trial, draw 15 at 4× and order 1,
Normal took 7 million over five years at a 4% fee. It opened
Birch to Elm in month 18. With ten waiting, a ten-seat bus
and a 77% average load, it added a second one in month 38.
There were 29 instalments to go. The queue could support
the usual payback over 3.5 years. It could not recover the
purchase price by the last instalment.

The reported queue does not say where the people are waiting.
Reserve cash until the return trip when the queue is small and
the bank forecast depends on the other lines. The monthly debit
in month 65 used to take the balance to −23,402 just before the
fares came in. Waiting until month 74 to add the second bus
kept the account above zero, with 180,071 after the last payment.
That cost 87 riders and about 0.91 million by year 25. The final
balance was 16,937,424.

Making every addition wait for that much cash also stopped
another bus from earning its own price before maturity. Test
the same draw with the full drive from the garage, both at 4×
in order 1 and at 1× in order 4. All three cases require Normal
and Hard to pay off the bank, keep a nonnegative minimum and
gain cash from year 20 to year 25.

### When a third bus would buy very few extra trips

Consider a competing company with one long route. At a round
over half a year, each bus can finish fewer than two full
rounds per year. A second departure can serve the return trip.
The next bus needs stronger evidence that those two are not
already clearing the queue. Prices, available cash and the
usual payback check still apply.

In Districts with two towns, draw 4, offer draw 51 at 1×,
Easy and Hard opened the only intercity link. Normal stayed
out without borrowing. Compare the same 25 years with and
without the extra check.

| Operator | Buses at 25 | Riders | Cash at 25 | Change in last five years |
| --- | ---: | ---: | ---: | ---: |
| Easy | 0 → 2 | 370 → 474 | −620,685 → 785,423 | −792,655 → 454,869 |
| Hard | 6 → 2 | 975 → 890 | 6,408,784 → 7,525,940 | 2,861,050 → 2,273,820 |

Hard took fewer fares but kept more of them. The two companies
carried 1,364 people instead of 1,345. Easy still dipped as low
as −1,016,604. At 4× on draw 13 with offer draw 13, Easy went
from −95,243 to 283,702 and Hard from 1,185,620 to 1,650,088.
Both went below zero before they paid off the bank.

### When the first garage is on the far side of the interchange

On the four-town Hills layout at 1×, trip draw 9 and bank draw 92,
Normal went first, followed by Hard, then Easy. Easy's only bus
was 93% full at the finish. Its route served Didcot and Oak. The garage was over
3.5 km from both towns on the next proposed route. The bus could
reach Oak on the measured road while the first one was already
working. With enough direct passengers in both directions, one
bus linked Oak to Ash from the same garage. No transfer passengers
were added to the forecast or the simulation.

The table compares the same starting conditions just before
and after extending that search. The 4× run uses loan draw 148
and order Hard, Easy, Normal. Both start with empty companies.

| Easy | Passengers | Lowest cash | Cash in year 25 | Change since year 20 |
| --- | ---: | ---: | ---: | ---: |
| 1× | 594 → 1,131 | −2,014,416 → −1,947,361 | −598,384 → 1,889,481 | 267,414 → 1,099,487 |
| 4× | 473 → 1,141 | −786,567 → −1,016,967 | −78,199 → 3,718,471 | −30,828 → 1,139,660 |

The 4× start had a deeper overdraft. Normal finished with
8,161,535 instead of 14,732,379 and spent 32 months below
zero instead of none at month end. All three still carried
passengers, paid the bank and grew from year 20 to 25.
A separate road test refuses one-way demand, a competing
service, a missing garage, insufficient cash, an isolated pair
and a dispatch detour over the 4.5 km limit.

A failed search also exposed a risk with building another
depot. In a separate staged quote test without facility prices,
122 prospective travellers could support about 201,823 per year
after vehicle costs. With 3.5 years to recover 664,390, the
250,000 estimate worked. A 500,000 quote took the cost to
914,390. The company used to build anyway. When the quote
was six million it could leave behind a stop it could not
serve with the available cash. The operator now checks a site
before buying the stop and rechecks on fresh streets. The test also
covers a price increase from 260,000 to 500,000 after the stop
was bought. That stop can remain, but the unaffordable depot
is refused.

### Can three companies live on one route?

Districts with two towns and demand draw 14 has 50 prospective
travellers in one direction and 38 in the other. The shared queues
supply 12 and 9 trips a year. There are no freight orders. The
centres are 5 km apart. Even allowing 800 m at each end for the
actual kerb, a single fare is below 23,820. Moving every passenger
would bring all the operators together less than 500,220 a year.

At the 1960 prices each garage and two stops cost 155,000 per
year and the cheapest bus costs 37,731 per year. Three companies
on the link would need at least 578,193 a year before buying
anything or paying the bank. This is a steady-state bound on
the intercity link alone. Other towns, urban journeys, freight
and future growth can change the calculation. An idle company
is counted separately even when waiting is cheaper than opening.

### When a slower bus can cost a connection

The two-branch check puts a single 70 km/h bus at 55% load
on a 559 s round. At 50 km/h the round would take 730.6 s,
just over half a year. The cheaper bus could carry the same
load but make 23.5% fewer trips. At 270,000 in receipts that
exposes about 63,400 a year against an annual premium of
57,907 over 3.5 years. Hard kept the faster service. At 558 s,
with lower fares or with a separate stop on the other route,
it still made the cheaper purchase.

On Hills with three towns, demand draw 4, offers 143,
4× and Hard acting last, Hard carried 1,188 passengers instead
of 1,128 over 25 years. It finished on 6,135,250 instead of
5,319,662. Normal went from 1,382 passengers to 1,322 and
finished on 5,364,579. Easy carried 864 and had 4,087,572.
All three were debt free and ahead of year 20. This was
competition for the same passengers. It did not raise their
total, or prevent earlier overdrafts of 858,986 on Hard and
1,077,922 on Easy.

### Can a second operator earn on a busy two-town link?

On Districts with two towns, draw 12 and a common bank draw
of 12 at 1×, double the intercity travel in the public report
and in the queues. Leave population, the local journeys and
the opening balance unchanged. Against Normal and against Hard,
Easy previously spent all 25 years idle. Entering only after
the incumbent carried passengers in both directions let Easy
serve 1,011 and 954 passengers respectively. It finished on
7,771,934 and 6,742,323. The incumbents finished on 20,890,944
and 19,945,871. All four companies stayed out of overdraft and
finished ahead of year 20.

A separate sensitivity check doubled and tripled demand on both
two-town layouts. The comparison here is with Easy immediately
before this entry change. Across 640 starts with Easy second
to Normal or Hard, 96 previously idle operators entered. All
96 and their competitors finished with a working line, no
debt, positive cash and growth since year 20. One newcomer
had a negative operating result in the final year. There were
earlier overdrafts in 49 of the 96 new companies and eight of
the incumbents. Those incumbents had stayed above zero when
Easy sat out. The traffic mostly changed hands. The two
operators together carried 309,494 passengers over the affected
runs, compared with 305,204 for the original operators alone.

Without the loan fee check Easy would have entered 240 times.
All 64 new entrants on three-year terms dipped below zero.
For an opening loan the single bus must recover the fee and
its purchase price from its own projected operating profit,
using at most its first lifetime. Buildings still have the
ordinary, longer payback test. This is a demand sensitivity
check. It is separate from the standard small-map comparison.

### When closing the last route costs more than operating it

On two towns with other AI companies, selling the last bus in
overdraft left Easy with fixed costs of 155,000 per year and
no fare income. Giving a previously paying bus up to one more
round to recover cost at most an extra year of running expenses.
At 100% wear a bus needs a load and receipts for the extra wait.
In the test with demand 6 a 15-year-old bus still carried riders
at 100% wear. A worn bus with no riders got no extension.

With Easy first, the following are balances after paying the
loan. All three kept an active service and had a positive
operating result in year 25. The 40-year check repeats the
same starts for 15 more years, with the same wear and bills.

| Demand, offers, speed | Sell after one round, year 25 | Extra round, year 25 | Sell after one round, year 40 | Extra round, year 40 |
|---|---:|---:|---:|---:|
| 13, 13, 1× | −5,046,001 | −1,215,962 | −7,371,061 | 260,479 |
| 6, 53, 4× | −3,863,315 | −1,629,363 | −6,188,375 | −1,393,968 |
| 10, 57, 4× | −6,854,627 | −883,893 | −9,179,687 | 425,527 |

Only the third had both a positive operating result in the
last year and positive cash at year 40. In that case Easy
moved 703 passengers instead of 57. Hard still earned money
and finished on 4,293,004. These were difficult recoveries.
The extra round did not prevent the original overdrafts.

### When the return bus would run empty

At 70 km/h the ten-seater on the 2.76 km Didcot–Oak
test road offers just under 21 seats each way in one year.
At the usual share of journeys, 83 travellers on the quieter
leg can fill those seats, 82 cannot. The first bid forecasts
203,018 a year after expenses, against 223,594 on Ely–Oak.
Easy now chooses the shorter route with 83 travellers and
competition for the other opportunities. With 82, or as the
only AI, it keeps the higher single-bus estimate.

On Hills with three towns, demand draw 5, offers 144,
1× and Easy first, both routes would start with an express.
On Ely–Oak it carried 188 passengers, lost the service and
finished on −3,489,224. Starting on Didcot–Oak it carried
1,337 passengers and finished on 5,406,707. Normal went
from 9,395,901 to 2,262,721 and Hard from 7,335,374 to
6,621,418. All three kept a service, paid off the bank
and finished above year 20, after earlier overdrafts.

Compared with the preceding version of the planner, on
the 960 starts across both three-town layouts Easy had
12 fewer negative final balances and 15 more active, debt-free
companies with positive cash and growth. Hard led nine more
times when acting last. Normal had one more negative finish.
Extending the same idea to busy markets was mixed. On the
six-town Districts layout, giving Normal and Hard a similar
preference cost Hard seven first places and no company
escaped a negative closing balance as a result. The change
here applies only to Easy with few choices.

### When a cheaper replacement misses a year of return trips

On Hills with two towns, draw 14, offers 97, 4× and only
Easy operating, a 70 km/h ten-seater took 1,274 seconds for
a round trip. The cheaper eight-seater took 1,722. A year
lasts 1,461 seconds. In year 25 the cheaper bus filled every
seat but made just one delivery. Fares of 132,160 fell short
of 37,740 in monthly running charges and 155,004 in site bills.

When the cheaper bus first fit the budget, the express was
112,498 out of reach. The last twelve months of line profit
less annual site charges came to 198,924. Allowing for the
30% reserve left about 121,400 per measured round at that rate.
The money arrived in batches. It took another 16 months of
vehicle age to reach enough cash. Easy had 522,662 on hand
and could spend 365,882. It renewed the express for 354,390.

| Result | Buy the cheaper bus | Wait for the express |
|---|---:|---:|
| Lowest cash | −1,248,895 | −1,248,895 |
| Cash at year 20 | 232,986 | 406,192 |
| Operating result in year 25 | −60,584 | 66,760 |
| Cash at year 25 | 326,546 | 921,712 |
| Riders by year 25 | 431 | 485 |
| Cash at year 40 | 645,160 | 2,510,362 |
| Riders by year 40 | 639 | 797 |

Both runs paid the same loan. The check repeats the start
for 40 years to include a second renewal. The model keeps
vehicle costs constant past retirement and the new judgement
still needs testing with actual wear in the game.

An uncapped delay also caught the recovering company on
Districts, draw 10, offers 57. At 212% wear the extra wait made
it renew the express. It finished year 40 on −244,998.
Requiring an affordable renewal by the second lifetime kept
the result of 425,527. A separate test checks that an interim
bill or a new price request cannot restart the two-round wait.

### When a second departure can pay before renewal

In the two-town Hills test with demand draw 18, offers 101
and Easy alone at 4×, the towns report 97 and 85 unserved
travellers. At the assumed share that is 24.62 and 21.57 rides
a year. The ten-seat express can expect two loads even on the
quieter leg. Leaving the second purchase until after the first
renewal cost years of service. Merely raising the fleet limit
before choosing a model made Easy start with two cheaper,
slower buses. The last column prices the extra departure only
after choosing the first bus and checking the road.

| Result | One express | Two light buses | Two express buses |
|---|---:|---:|---:|
| Lowest cash | −2,256,775 | −2,434,059 | −2,075,263 |
| Cash at year 20 | 135,342 | 363,908 | 5,076,684 |
| Cash at year 25 | 111,014 | 1,471,162 | 6,416,818 |
| Operating result in year 25 | 91,168 | 260,440 | 128,280 |
| Riders by year 25 | 502 | 627 | 1,023 |
| Cash at year 40 | 6,045,664 | 6,152,364 | 11,676,123 |
| Riders by year 40 | 1,160 | 1,195 | 1,648 |

All three starts went into overdraft. Later purchases and
replacement models were left to the company. The quieter market
in draw 14 keeps one express. With the same bus, 79 unserved
travellers yield just over two loads, 78 just under. The short
checks put that boundary at each end of the road and also test
rival seats and insufficient cash.

Doing this with other candidate links cost Easy time to open
them. On Districts with three towns, demand draw 0, bank 47
and a 4× clock, the third service opened at second 10,130
instead of 2,124. The lowest cash went from −118,030 to
−504,878 and year 25 cash from 20,907,343 to 17,433,857.
The survey now checks that there is only one candidate before
it limits the road checks to Easy's first choice. The regression
checks two lines by month 13 and three by month 20.

### When the first departure leaves a full busload behind

On Hills with three towns, seed 19 and bank draw 102 at 1×,
Easy and Normal both opened before Hard. Hard's first bus on
Ely to Oak carried ten and left 21 people waiting. By month 19
the new rule had a second bus serving that line. Changing only
when to check the queue took Hard from 1,053 paid journeys
and 1,161,875 in year 25 to 1,172 and 2,674,884. Its worst
balance rose from −1,462,524 to −1,024,073. Easy lost about
250,000 and Normal gained about 159,000. All three kept carrying
riders and finished with cash, growth and a profitable last year.

On Districts with three towns at 4×, demand and bank 12 and
order 4, Hard went from 1,225 deliveries and a low of −106,451
to 1,282 without going overdrawn. Normal also stayed out of
overdraft but earned less. Across 2,880 three-company starts on
two and three towns, isolating this rule added 35 Hard cash leads,
24 of them from last place. Hard had four fewer overdrafts and
the same number of negative finishes. Normal had 14 more overdrafts
and three more negative finishes. Easy had two more overdrafts
and one more negative finish. These are changes from the previous
planner in this investigation. The full comparison below uses
the earlier branch as its reference.

The offline line load comes from occupied seats on completed
legs. The game reports usage over a line's sections. In both
cases the AI needs a 100% reading, positive fares and net
line earnings, a measured round and at least one full busload
waiting. A half round by itself proves none of that. The frequency
of qualifying reports in the game still needs checking.

### A second fare stream when the first link is shared

Easy needs evidence that another company serves the same two
towns as its own opening bus. A different rival elsewhere in
either town is insufficient. The test checks both the public list
of linked towns and the per-destination line count, which can
still carry the evidence when the list is full.

In the quote test the other route has 122 trips left after current
use. At 5 km, a third of that demand and the usual 40% bus share
pay 186,253 a year. After 90,065 of bus and stop upkeep, 96,188
a year misses the 354,390 bus price over 3.5 years. Sharing the
remaining market equally with one operator gives 279,380 a year
before costs. Easy can try that estimate if its only line faces
competition and its earnings fall short of the loan. There must
be an interchange and an existing garage. Neither the rival's
passengers nor transfers are included in these figures.

Two Districts starts on three towns illustrate the risk. In order 0
at normal speed, demand and bank draw 12, Easy went from −198,045
after 548 journeys to 430,333 after 843. At 4× and draw 8 it went
from 558 journeys and a small closing deficit to 901 journeys and
1,290,168. Both needed a second service, one garage and a single
loan. All three companies finished with positive cash, five-year
growth and a profitable last year. Easy still dipped by more than
1.4 million in both. Hard kept the lead. Normal's cash fell in
both comparisons.

### Covering the price of a faster first bus

With two branches sharing a garage, taking the best independent
offer instead whenever competitors were nearby cost Easy 20 extra
negative finishes over 960 four-town starts on Districts and Hills.
Keep the pair. Once both roads and both standard buses have passed,
check whether the lead can also stand on its own with a faster bus.
The upgrade has to earn its own premium and meet the tighter joint
budget through the remaining bank payments.

On Hills with four towns, demand 0, order 5 at 1× and bank 139,
the first bus from Oak to Didcot took ten seats instead of eight.
With the original eight seats Easy finished at −2,182,338 after
502 trips. With ten it finished at 207,230 after 936. All three
operators were profitable but Hard took fewer passengers. Keep
the same towns, demand and 19 million principal. The eight-year
offer charges 950,000 and the seven-year one 1.14 million. On
the latter, bank draw 218, the original cheaper bus still opens
the same pair of branches. In Valley, four towns, demand 19,
bank 236, order 2 at 4×, the upgrade took Easy from 891 trips
and a deficit of about 682,000 to 1,285 and 2,834,857.

### When every nearby road already has a bus

Two possible lines can be a poor reason to take on a high fee
when both already have an operator. For a loan due within one
year to open and two 3.5-year bus payback periods, Normal and
Hard count the nearby services that could each afford a garage,
two stops and a bus. With just one paying service they compare
interest to the price of one opening. Applying that test to all
loan lengths or ignoring a second paying service could cost
the operator the longer repayment schedule a good network needs.

On Hills with three towns, demand 19, bank 158 and order 4
at 1×, Normal and Easy started before Hard. The two bids had
to support their own garages for the loan comparison. With
interest above the cost of one opening, Hard compared offers
of 23 million over eight years at 7% and eight million over
four years at 3%. The difference in interest was
1.37 million. Both runs delivered 691 passengers. With the
smaller loan Hard could afford a replacement and finished with
211,799 instead of −931,815. Its minimum improved by 1.37 million.
It spent 210 months in deficit compared with 207 before.

In Valley on three towns, demand 2, bank 175, order 1 at 4×,
Normal reduced its loan from 23 to 16 million and went from
−26,857 after 382 trips to 831,100 after 393. Hard still led.
Both examples had positive closing cash and operating profit
at all three companies after the change. Comparing still larger
offers above 40 million as an alternative could shave the fee
but caused substantially longer deficits in other comparisons.
The smaller-loan search retains its upper limit.

### When a second survey can beat the first fare

At 4× Easy still waits at least 20 real seconds between orders.
Two gaps take 160 game seconds, longer than a loan month. Waiting
for the usual survey and another order takes 320 game seconds.
If the first bus needs at least that long for one leg, Easy can
look for a second route on its next turn. It needs a rival stop,
a second affordable prospect in the opening survey and local
destination reports ruling out a paying shuttle at both ends.
It still checks the current market before building.

At 4×, on four towns, Easy built two working routes with three
stops, one garage and one loan by month ten. These comparisons
change the survey timing alone. Each run lasted 25 years.

| Layout, draw, bank, order | Journeys | Final cash | Months ending below zero |
|---|---:|---:|---:|
| Districts, 9, 56, 4 | 459 → 1,112 | −373,796 → 3,620,564 | 154 → 13 |
| Valley, 12, 185, 1 | 457 → 1,205 | −1,030,220 → 3,055,378 | 268 → 64 |
| Hills, 9, 148, 1 | 1,141 → 1,138 | 3,718,471 → 4,648,516 | 48 → 16 |

In Valley the low point got worse by about 186,000 and Hard
finished about 2.5 million lower. In Hills the quicker survey
allowed the operator to start its branch at the garage end of
the original line. Normal spent four months below zero instead
of 32 and all three finished with higher cash. This example used
to require the long drive from the other end of the line. The
test still covers that drive at 1× and on two other ordinary
Hills starts at 4×, one with Easy first and one with Easy last.

### When only two short routes are left

In three starts on Valley with four towns, trip draw 11 and
bank 184, Easy acted last. Two routes to Ash were still free.
The distance from Ely was 2,527 m and from Oak 2,125 m.
Their projected annual fares were about 245,338 and 241,611.
Either branch could run a bus from a shared garage. Neither
could recover the price of a separate garage with Easy's bus.

After both running bills and all site charges, the two routes
together offered about 225,487 a year. That leaves about 336,400
in 3.5 years after buying two buses at 226,386 each. The two
remaining loan years after allowing one to open also cover
the 240,000 fee on the eight million offer. The two branches
still need a common stop, a garage at the quoted price, both
roads and a year of bills in reserve. A separate test with only
those two links accepts a 320,000 fee and refuses 400,000.

The 54-month minimum previously ruled out the three-year offer.
All three starts ended with no loan and no passengers for Easy.
At 1× in orders 2 and 5, Easy now carried 1,642 passengers and
closed at 4,225,732. At 4× in order 5 it carried 1,069 and
closed at 1,201,085. The respective periods ending in overdraft
were 62 and 142 months. Even a viable pair could not recover the
garage cost by the last payment. All three operators had a
profitable last year and more cash than at year 20 in each run.

The short offer is a last resort. On Districts with four towns
at 4×, draw 3 and order 2, preferring the pair to an independent
route could lose the second branch during construction. The
first line alone then closed over two million below zero. Keep
the independent opening when it can be funded.

### When fares cover the bus but leave no money for its stops

A rival on the first link is one reason to look for another
source of income. After a measured round a two-stop operator
with fare receipts can also see whether the line has earned
more than the garage and stops cost. If the answer is no,
Easy can use the same half share of unmet demand to price
a second link. It needs one quiet interchange, an existing
garage and one other service on the new road. Unmet demand
must be high overall, with riders in both directions. The
original bus stays on duty.

On Hills with three towns, draw 17 and offer 156, Easy entered
after Hard. At 1× Easy went from 769 journeys
and −121,111 to 1,185 journeys and 2,171,045. Hard still led
but went from 9.50 to 6.46 million and had one month ending
below zero. At 4× Easy went from 761 journeys and −139,596
to 1,045 and 1,527,758. It spent 140 months below zero instead
of 247, with a deeper low point. Hard went from 12.47 to 9.04
million without going below zero. The two operators together
carried two more passengers at 4×. Most of the gain for Easy
came from a change in which company carried those riders.

### When Hard arrives after three links have opened

In the five-town Hills test Easy and Normal occupied three links
by the time Hard considered its second service. Hard still had
three unserved routes that could each justify a garage and a bus.
Two of them had no town in common. The survey checked both travel
directions, a connection to an existing stop, a garage and the
approach road. Hard started a third bus before the other two had
delivered their first passengers. No extra credit was available.

* At 1×, draw 7, bank 90 and order 0, the link from Ely to Oak
  opened at 290 game seconds instead of 1,250. Hard served
  2,918 passengers instead of 2,855. Hard finished on 24.10
  million and Normal on 23.77 million, compared with 23.31
  and 24.53 million. Easy kept its 9.29 million.
* At 4×, draw 3, bank 142 and order 0, the third route opened
  at 1,042 game seconds instead of 1,612. Hard carried 3,762
  passengers instead of 3,115 and closed at 36.65 million,
  up from 30.88 million. Normal carried 584 fewer and earned
  3.96 million less. Easy lost about 103,000. None of the three
  went below zero in either comparison.

Opening on two independent routes without checking how many
links other companies already covered crowded Easy out. In
960 four-town starts on Districts and Hills, that version
added 41 negative Easy finishes. The retained rule checks
different public links, counting a route once even if two
operators serve it. It keeps the original loan, reserve, depot
and stop checks. A network relying entirely on one hub fails
the independence check.

Compared with the same planner waiting for three independent
routes, this rule added 40 Hard cash leads on 1,440 five-town
starts across the three layouts. All the gains were from last
place. Hard went below zero seven fewer times. Easy had one
additional negative finish and four fewer starts meeting both
earnings tests. On six towns, Hard added 26 leads from last
place with the same number of overdrafts. Easy had one extra
negative finish. Varying journey times more widely over a
further 1,440 five-town starts gave Hard 50 more leads from
last place and seven fewer overdrafts. Easy had six more
negative finishes and four fewer starts meeting both earnings
tests. These comparisons isolate the rule, including how the
other two companies respond.

### When construction time changes what a cheap loan can buy

In the Scattered layout the draw moves each town and all its
streets by up to 300 metres on each axis. At draw 19 on four
towns, Easy entered last in orders 2 and 5. The two remaining
roads from Ash measured 1,958 and 2,425 metres between centres.
Allow for the number of paying seats and all running and site
bills. The two branches offer about 185,434 a year together.
Over 3.5 years that leaves 196,248 after buying both buses.
The cheapest three-year loan on draw 50 costs 210,000 in fees.

At 1× the estimate allows 258 seconds for two builds, 829 for
both buses to get back and another month for the bank. This
leaves up to 253 seconds of the opening year, less any time
since borrowing. The company must still reserve a year of bank payments
and running bills in cash. At 4× construction alone takes 1,032 game
seconds. There is no such margin. Only interest costing at
most one bus qualifies for this comparison.

Easy used to sit out both orders at both speeds. The new
estimates gave the following outcomes after 25 years.

* At 1× Easy connected both branches and carried 1,545 and
  1,552 passengers. It finished on 3,098,984 and 3,096,526.
  Both balances had dipped below −1.47 million. All three
  companies grew and earned a profit in the final year.
* At 4× Easy still sat out on draw 50. Letting it spend just
  because the fee was cheap left it with only one bus carrying
  568 passengers and a deficit of 1,254,420 in both orders.
  Hard opened the other link before Easy could finish.
* At 4× on draw 216 the same seven million principal and
  210,000 fee come with five years to repay. Easy opened both
  branches, carried over 1,200 in each order and ended on
  1,078,361 and 1,089,942. The longer loan qualified already.

### When the last bus to wear out earns enough to wait

On Hills with four towns, trip draw 17, bank 100, order 4
at 4×, Hard ran three routes through Ash. After renewing two
buses it could spend 306,983 on the third. The ten-seat
replacement cost 354,390. The line earned 247,548 over the
previous year. All the sites together cost 217,000. The other
two services could carry those bills without it.

Replacing the last bus immediately with a slower eight-seater
left it running empty. By month 324 Hard had closed the route.
A short wait changed its next departures. It still bought the
smaller bus after five months, this time when its recorded
load had fallen from 80% to 50%. The route kept its passengers.

| Hard on the same roads | Cash at year 25 | Journeys | Cash at year 40 | Journeys |
|---|---:|---:|---:|---:|
| Replace immediately | 279,827 | 1,096 | −11,223 | 1,543 |
| Allow time for fares | 730,873 | 1,120 | 5,344,003 | 1,961 |

Hard had still gone as low as −3,172,898 in both cases.
Allowing the same delay with just one other route had turned
one growing Hard company in the three-town trials into a loss.
Require two other profitable services, the other routes paying
all site costs, every other vehicle in use and none due for
renewal. Even with this support, the bus must pay the entire
site bill on its own. The change in departure timing helped in
this example. There is no way to predict an opponent's timetable.

### When a lightly loaded bus is still carrying nine people

In Valley with four towns, trip draw 7, bank 224 and order 3
at 1×, Hard replaced a 25-seat bus at 36% load on Didcot to
Ely. Its measured round took 1,508 seconds. At the cheaper
model's speed eight seats would give about 6.76 seats per
old round, losing more than two of the nine in use. The
ten-seater could keep up with the timetable. The estimated extra fares
covered the 128,004 price difference and the extra
21,334 a year to run it. The comparison uses the old pace
even for a faster bus.

In year 25 Hard rose from 1,200 journeys and 3,702,844 to
1,342 and 6,229,474. Normal lost about 2.15 million. At
year 40 Hard had 2,081 journeys and 11.37 million compared
with 1,814 and 6.74 million. It never went overdrawn. Hard
only compares intermediate models after repayment with two
other working routes earning a profit. Extending the same
survey to a network with just one other line caused two new
Normal deficits on three towns in Valley.

### When Easy's only bus has competition

Even with a round trip under a year, losing departure speed
can cost the whole business. These comparisons change only the
decision to wait for fares. The usual bus must already be
affordable. At the old frequency the paying riders must fill
the cheaper replacement, and the original model must earn
back its premium. The wait still has a deadline. An updated
quote can favour the cheaper bus.

| Layout, towns, draw, bank, speed, order | Cash at year 25 | Cash at year 40 |
|---|---:|---:|
| Hills, 4, 4, 87, 1×, 3 | −49,934 → 1,079,670 | −2,374,994 → 2,219,697 |
| Valley, 3, 4, 221, 4×, 3 | −1,101,830 → 971,620 | −3,426,890 → 2,429,876 |
| Scattered, 3, 3, 200, 1×, 0 | −83,081 → 2,123,949 | −853,485 → 3,284,631 |

In the first case Easy kept the ten-seat model. In the second
it waited six months and bought the eight-seater. Normal never
opened there and Hard lost about 1.64 million at year 25. In
all three cases Easy still had some time in overdraft. On the
same Hills map at 4× in order 1, cash at year 25 actually fell
from 668,745 to 371,251, with an operating loss that year.
At year 40 it had 642,298 against the earlier −281,199.

## Small-map results after the changes

This section compares `8aac27ac` with `e309f113`. The
[interchange follow-up](#competition-at-busy-interchanges)
measures the next changes against both versions.

These are offline runs of the Rust planner against shared passenger
queues, with the same public reports and action limits as before.
They measure how the AI spends and what its vehicles carry. Cash
here is the balance less outstanding principal. The game's company
valuation also includes assets. A cash lead is only a comparison
within this test.

Each company starts with no cash, no buildings and no vehicles in
1960. All operators see the same four bank offers. Only journeys
that actually arrive pay a fare. Running and site charges fall due
monthly, including facility bills after a service closes. Buses
drive from their actual garage. Travel time varies by route, draw
and departure. All three difficulties use the same vehicle catalogue,
roads, prices and queues. There is no human player building here,
no population growth and no simulation of gridlock. Demand does
not increase with a better connection.

### What counts as a success

A company counts as growing if it has delivered passengers, has
a working service, owes nothing and finishes year 25 with positive
cash above year 20. The stricter test also requires an operating
profit in the last twelve months. That result uses actual receipts
less running and site expenses, including costs on lines since
closed. Purchases, sales and loan payments affect cash separately.
I replayed both planners with the same twelve-month operating
ledger. The reference is `8aac27ac` on the AI development branch.
The replay reproduced the earlier balances, debt, growth, low
points, journeys and counts of lines and vehicles for every
company in these three-player starts.

Each town count combines the Districts, Hills and Valley layouts.
Each layout tests 20 demand and travel draws, two sets of bank
offers per draw, 1× and 4× and all six orders for the three players.
The two original comparison maps are separate. Compact has four
towns without local destination reports. River has eight and water
crossings. A company that never carried anyone counts as idle and
cannot pass. Counts include every start. Arrows run from the earlier
planner to the revised one.

### Growth with a profitable last year

Each company must pass both earnings checks. The four to six
town subtotal includes all three layouts, with each start
counted once.

| Towns | Starts per difficulty | Easy | Normal | Hard |
|---|---:|---:|---:|---:|
| 2 | 1,440 | 0 → 375 | 381 → 446 | 731 → 968 |
| 3 | 1,440 | 335 → 607 | 796 → 921 | 1,168 → 1,330 |
| 4 | 1,440 | 681 → 1,224 | 1,400 → 1,386 | 1,426 → 1,440 |
| 5 | 1,440 | 1,294 → 1,412 | 1,438 → 1,439 | 1,440 → 1,440 |
| 6 | 1,440 | 1,410 → 1,428 | 1,440 → 1,440 | 1,440 → 1,440 |
| 4 to 6 | 4,320 | 3,385 → 4,064 | 4,278 → 4,265 | 4,306 → 4,320 |
| Compact | 480 | 213 → 395 | 440 → 461 | 472 → 480 |
| River | 480 | 421 → 478 | 480 → 480 | 480 → 480 |

### Closing cash and growth

A company can be debt free and growing while losing money on
operations in the final year. Here the last three columns count
growth without the operating check.

| Towns | Easy below zero | Normal below zero | Hard below zero | Easy growing | Normal growing | Hard growing |
|---|---:|---:|---:|---:|---:|---:|
| 2 | 1,440 → 72 | 1,044 → 72 | 679 → 43 | 0 → 392 | 391 → 472 | 749 → 996 |
| 3 | 1,084 → 221 | 625 → 60 | 261 → 30 | 344 → 634 | 808 → 937 | 1,172 → 1,339 |
| 4 | 736 → 153 | 36 → 44 | 13 → 0 | 690 → 1,245 | 1,402 → 1,392 | 1,427 → 1,440 |
| 5 | 131 → 12 | 2 → 0 | 0 → 0 | 1,300 → 1,415 | 1,438 → 1,440 | 1,440 → 1,440 |
| 6 | 29 → 3 | 0 → 0 | 0 → 0 | 1,410 → 1,428 | 1,440 → 1,440 | 1,440 → 1,440 |
| 4 to 6 | 896 → 168 | 38 → 44 | 13 → 0 | 3,400 → 4,088 | 4,280 → 4,272 | 4,307 → 4,320 |
| Compact | 247 → 69 | 39 → 16 | 6 → 0 | 214 → 404 | 441 → 461 | 474 → 480 |
| River | 6 → 2 | 0 → 0 | 0 → 0 | 421 → 478 | 480 → 480 | 480 → 480 |

In two towns Easy carried riders in only 480 of 1,440 starts,
Normal in 556 and Hard in 1,056. In three towns the counts were
888, 1,000 and 1,376. No idle company borrowed money in these
new runs. All firms carried riders on the larger maps.

On four to six towns 2,097 of 2,160 Easy starts passed both
earnings tests at 1× and 1,967 at 4×. Negative finishes fell from
371 to 36 at 1× and from 525 to 132 at 4×. Of the 132 remaining
at 4×, 119 occurred on four towns, including 72 with Easy entering
last. A twenty-second gap between Easy orders takes four times as
much of the opening year at 4×.

### Hard against the same opponents

A lead requires positive cash strictly above both opponents.
The last-seat column counts only leads with Hard acting third,
one third of the starts. The quartile is year 25 cash in millions
at the 25th percentile, including companies that never opened.
The last column counts journeys delivered by all operators
together, averaged over starts.

| Towns | Hard leads | Leads from last seat | Lower quartile | Median | Journeys |
|---|---:|---:|---:|---:|---:|
| 2 | 698 → 842 | 90 → 183 | -1.99 → 0.00 | 0.16 → 2.05 | 2,973 → 917 |
| 3 | 920 → 1,000 | 217 → 225 | 0.87 → 4.35 | 5.98 → 8.10 | 3,460 → 2,879 |
| 4 | 957 → 1,094 | 286 → 318 | 9.98 → 11.86 | 14.40 → 15.44 | 5,725 → 5,721 |
| 5 | 1,041 → 1,160 | 283 → 352 | 25.80 → 28.05 | 31.67 → 34.29 | 9,150 → 9,198 |
| 6 | 1,264 → 1,410 | 375 → 464 | 45.15 → 52.00 | 54.82 → 62.02 | 13,270 → 13,387 |
| 4 to 6 | 3,262 → 3,664 | 944 → 1,134 | 17.95 → 18.90 | 31.43 → 34.24 | 9,382 → 9,435 |
| Compact | 323 → 370 | 101 → 105 | 9.08 → 11.17 | 13.20 → 14.38 | 6,272 → 5,750 |
| River | 345 → 396 | 77 → 100 | 36.36 → 38.33 | 41.45 → 43.88 | 20,341 → 16,529 |

With four to six towns, all three companies grew and earned
a profit together in 4,018 of 4,320 starts, up from 3,356.
Hard gained 706 cash leads and lost 304. On 682 of those 706
gains its own final balance increased. In the 3,281 starts in
which all three companies passed both earnings checks with
both planners, Hard led 2,845 times, up from 2,546.

The order Hard above Normal above Easy occurred in 3,283 of
4,320 starts on four to six towns, up from 3,130. On three
towns it fell from 553 to 519 and on two towns from 646 to 233,
partly because two idle companies tie. In only 12 two-town
starts did all three companies carry riders with both planners.
Hard led in nine of those, down from ten. In the 439 three-town
starts where all three carried riders with both planners,
Hard led 259 times, up from 234.

### Earlier cash shortages

The counts include any time the balance went below zero, including
a debit just before a receipt. The last column averages the number
of months ending below zero over all Easy starts, including those
that never opened.

| Towns | Easy overdrafts | Normal overdrafts | Hard overdrafts | Easy months below zero |
|---|---:|---:|---:|---:|
| 2 | 1,440 → 480 | 1,420 → 549 | 1,235 → 910 | 223.3 → 37.4 |
| 3 | 1,439 → 883 | 1,173 → 692 | 807 → 712 | 196.8 → 84.7 |
| 4 | 1,429 → 1,399 | 491 → 726 | 243 → 264 | 154.3 → 87.6 |
| 5 | 1,241 → 1,094 | 59 → 105 | 37 → 56 | 55.9 → 27.6 |
| 6 | 880 → 848 | 30 → 37 | 38 → 24 | 24.0 → 15.1 |
| 4 to 6 | 3,550 → 3,341 | 580 → 868 | 318 → 344 | 78.1 → 43.5 |
| Compact | 466 → 466 | 181 → 265 | 78 → 80 | 146.4 → 99.2 |
| River | 234 → 149 | 0 → 0 | 0 → 0 | 15.5 → 6.8 |

A smaller loan often saved interest at the cost of earlier
repayments. On four to six towns Normal spent 7.1 months
overdrawn on average, up from 4.1. On four towns in Valley,
negative finishes on Normal rose from eight to 19 out of 480.
The model allows an overdrawn company to keep running and
recover from later receipts. These figures would not hold
under compulsory liquidation.

### Limits on a sparse network

The gains in cash came with less coverage. A local service can carry
many short trips and still fail to pay for its garage. The final town
count includes every stop on a working service. A connection between
routes requires a shared stop, so the second count is the largest
set of towns reachable on one network. On Compact the averages
for Easy went from 2.69 towns served and 2.37 connected to 2.84 and
2.83. On River they went from 7.58 and 4.17 to 4.94 and 4.17.
Normal also lost some connections there, from 5.72 to 5.51.
Hard served 6.85 towns compared with 6.76 and its connected
network went from 6.39 towns to 6.34.

The unserved companies matter most on two and three towns.
Staying out avoids a loan but offers the human player no competition.
See [the two-town fare limit](#can-three-companies-live-on-one-route)
for a case where even all the intercity fares taken together cannot
pay for three companies. These tests do not establish that a company
will reliably find a route against a human, or that the difficulty
order holds in a live multiplayer game.

### One AI in the room

These are new starts from zero, each with a single AI seat.
The planner knows there is no second AI, as it would in the room.
For each difficulty there are 1,200 starts across two to six towns,
three layouts, 20 demand draws, two sets of bank offers and both
speeds. The operating result again covers year 25 only.

| Difficulty | Negative finishes | Growing with operating profit | Ever overdrawn | Lower quartile in millions |
|---|---:|---:|---:|---:|
| Easy | 272 → 0 | 911 → 1,200 | 1,073 → 691 | 0.27 → 12.86 |
| Normal | 0 → 0 | 1,200 → 1,200 | 540 → 447 | 15.84 → 16.27 |
| Hard | 0 → 0 | 1,200 → 1,200 | 517 → 431 | 16.34 → 16.34 |

The smallest final Easy balance with the new planner was 48,752.
Positive cash at year 25 can still follow years in overdraft.
One operator generally has more room to expand and more riders
per service than when all three companies compete.

### Two further checks on Easy

I tried a third layout with new positions and roads, intercity demand
from seed + 51 and bank draws from seed + 173 and + 217. Before tuning
on it, all 400 Easy starts ended above zero. Two missed the combined
test for growth and operating profit. I added both to the regression
suite. The layout now forms part of the development tests.

* With two towns at 4×, draw 17 and bank 234, a full ten-seat bus
  already took over a year to return. The eight-seat replacement
  would have lost just over four seats per round at its slower pace.
  Six people were still waiting. Saving for the original model raised
  trips by year 25 from 407 to 447 and cash from 156,794 to 710,546.
  It earned 178,360 after running and site bills in the last year
  instead of losing 35,768. Both businesses recovered by year 40.
  The revised one had about 202,000 more cash but nine fewer trips
  by then. Both dropped as low as −1,837,381.
* With three towns at 1×, draw 15 and bank 232, the operator picked
  a profitable road but built its garage at Ely. Putting it at Oak
  allowed the second route to share the building, cutting the quote
  from 924,322 to 335,322 and moving the order from month 279 to 171.
  Year 25 cash rose from 1,203,626 to 3,081,349 and journeys from
  884 to 1,048. At year 40 it had 14.93 million and 2,572 journeys,
  compared with 8.08 million and 2,094. The low point was unchanged
  at −1,508,124.

Giving the first garage the same priority in bigger networks could
add a garage later. Restricting the new check to two or three
candidate routes avoided that effect on the original layouts.
Over all 1,200 Easy starts this pair of changes altered ten balances.
Five were higher and five lower. All 1,200 passed both earnings
checks, including the two new cases.

### Two operators in the room

Each difficulty played the other two in both orders across two
through four towns. Across 4,320 starts, each difficulty played
2,880 times, entering second in half of them.

| Difficulty | Carried riders | Negative at year 25 | Growing with operating profit | Leads | Leads from second |
|---|---:|---:|---:|---:|---:|
| Easy | 2,880 → 2,328 | 1,663 → 176 | 1,196 → 2,067 | 4 → 431 | 0 → 19 |
| Normal | 2,660 → 2,440 | 546 → 55 | 2,318 → 2,364 | 1,814 → 1,608 | 920 → 562 |
| Hard | 2,784 → 2,684 | 364 → 25 | 2,497 → 2,628 | 2,207 → 2,275 | 1,089 → 948 |

Previously 220 Normal and 96 Hard companies took out loans yet
carried no passengers. None did so in the new runs. Easy entered
fewer markets, but more often made a living when it did enter.
Hard led more often overall and less often when entering second.

### Following the same companies through year 40

Each row follows 1,440 three-company starts on all three layouts.
Both columns of each comparison use the revised planner. At year 40
growth means a gain since year 35. The operating result covers
the last twelve months as before.

| Towns | Easy below zero, year 25 → 40 | Normal below zero | Hard below zero | Easy growing with profit | Normal growing with profit | Hard growing with profit | Hard leads |
|---|---:|---:|---:|---:|---:|---:|---:|
| 2 | 72 → 50 | 72 → 43 | 43 → 42 | 375 → 394 | 446 → 471 | 968 → 951 | 842 → 823 |
| 3 | 221 → 171 | 60 → 27 | 30 → 24 | 607 → 617 | 921 → 949 | 1,330 → 1,320 | 1,000 → 975 |
| 4 | 153 → 123 | 44 → 23 | 0 → 0 | 1,224 → 1,222 | 1,386 → 1,390 | 1,440 → 1,438 | 1,094 → 1,066 |

Compared at year 40 against the original planner, Easy cut
negative finishes from 1,440 to 50 on two towns, 946 to 171
on three and 606 to 123 on four. Hard's corresponding figures
were 489 to 42, 165 to 24 and six to zero. On two towns Normal
had 43 negative finishes instead of 861 but fewer companies
passing both earnings checks, 471 instead of 545. On four towns
its negative finishes rose from 16 to 23.

Easy served passengers in 480 two-town and 888 three-town starts.
On three towns, 160 of the 171 Easy deficits at year 40 were
companies that had opened only one route. Forty of the 171 were
companies that had avoided a negative balance at year 25.

On four towns Hard stayed above zero at both endpoints. In Hills
on draw 12, bank 95, order 3 at 4× it earned 390,214 over the last
five years but lost 32,844 on operations in year 40. On Valley
with draw 0, bank 173, order 4 at 4× its year 40 operating profit
was 83,839 but it ended 19,010 below year 35. A positive year
can still leave too little to replace vehicles.

### Sensitivity to different streets and travel times

Moving the same districts to new positions tests how much the
planner depends on a few particular road lengths. The first
Scattered series used draw numbers 0 to 19. For each town with
one-based number `t` and draw `s`, shift that town, its districts
and its street endpoints together in metres, then recompute all
street midpoints.

```text
dx = (137*s + 271*t + 31*t*s) % 601 - 300
dy = (311*s +  83*t + 71*t*s) % 601 - 300
```

With the intercity demand seed offset by 73 and bank draws by 31
and 197, Easy grew and earned a profit in 370 of 480 four-town
starts, up from 236. Two did not serve passengers. The corresponding
counts for growth and profit with Normal and Hard went from
462 to 461 and 477 to 478. Hard led 365 times, 96 from last,
up from 335 and 90. Two cases from this series are now regular
regression tests.

Five more groups of 480 four-town starts varied the position draw
by 20, 40, 60, 80 and 100. Intercity demand offsets were 95, 115,
135, 155 and 175. Bank offsets were (59, 226), (109, 16), (94, 160),
(143, 27) and (79, 122).

| Over 2,400 starts | Easy | Normal | Hard |
|---|---:|---:|---:|
| Growing with operating profit | 1,083 → 1,895 | 2,295 → 2,284 | 2,371 → 2,385 |
| Negative at year 25 | 1,269 → 391 | 99 → 86 | 25 → 14 |
| Ever overdrawn | 2,379 → 2,316 | 809 → 1,114 | 333 → 462 |

Easy grew with a profit in just under 80% of these starts. Hard
led in 1,752 of 2,400 instead of 1,641. From last place that fell
from 562 of 800 to 448. At 1× it fell from 305 to 276 and at 4×
from 257 to 172. The fourth group missed both targets for Hard
with 334 leads out of 480 and 79 from last out of 160. A cash lead
on the three fixed layouts does not predict every other map.

A separate timing check varied each leg from 90% to 110% of its
usual duration using departure time and endpoints, independently
of vehicle number. With three companies on Compact, Easy cut
negative finishes from 251 to 65 in 480 starts. Hard led in 367
instead of 326. On River Easy had seven negative finishes in
both versions, while Hard went from 329 to 412 leads. The results
still depend on which bus reaches a stop first.

### Earlier vehicles and an immediate first departure

The 1925 controls cover fixed journey times, varying journey
times and different bank offers on Compact and River. Across
1,440 three-company starts, all 4,320 companies stayed out of
overdraft and finished with positive cash and growth in both
versions.

With the 1960 catalogue, letting the first bus start directly at
the stop also changes the competition. For example, on Compact
with trip and bank draw 18, order 4 at 1×, Hard ended on −278,469
after 25 years and recovered to 1,696,787 by year 40. The earlier
planner had 11.13 million in year 25. Including the journey from
the garage, Hard ended on 19.03 million in year 25 with the new
planner. All three firms grew and had a positive operating
result in that run. Discarding the drive can change who gets
to the first passengers and who can afford to expand next.

### Repeating the checks

The extended tests in [rivals.rs](../crates/tpf3mp-ai/tests/brain/rivals.rs)
print each outcome, the bank offsets and the three-company totals.
Run from the root with a local test profile override to keep the AI
code optimized.

```sh
cargo --config "profile.test.package.tpf3mp-ai.opt-level=2" test --locked -p tpf3mp-ai --test brain seasons::rivals:: -- --ignored --nocapture --test-threads=1
```

The main runs step through every game second. The additional
sensitivity checks used a separate copy of the test harness that
can skip ahead to the next decision, vehicle event or monthly
statement. I checked the totals from this version against the ordinary
tests on all 17 three-company layouts and nine two-company layouts.
Every reported count matched. The forty-year comparison uses
480 monthly statements and moves the starting balance for the
growth check to month 420. The regular tests include selected
forty-year cases. Repeating every sensitivity check requires
varying the test inputs as described above.

## Competition at busy interchanges

### What changed after `e309f113`

A firm entering last can find three of the six possible pairs
in a four-town network occupied before it opens a single route.
Normal risks borrowing just as a rival starts serving its last
paying connection. Easy needs a second source of income before
its first bus loses traffic. Hard may already have a garage and
working stops at both ends of a profitable connection.

The planner uses public service counts, stop counts, destinations
and reported trips. It has no information about the difficulty,
finances, fleet or next departure of a competitor. Three public
destinations show that a link is part of a larger network. They
can be stops on one through service. A missing list of destinations
does not qualify and direct service counts still rule out an
extra entrant where two services already run.

* **Easy.** Only on a second branch where it already qualifies
  for half the remaining market, Easy can act on the first paid
  direction at a well-connected town. The weaker direction must
  still have enough unmet demand for a full load on the usual
  bus after both discounts. In the ten-seat control,
  `79 × 0.5 × 0.4 × 2.29 / 3.609` gives 10.03 rides. With 78
  it gets 9.90 and waits. The two-town opening rule is unchanged.
* **Normal.** A reported service with no riders in one direction
  can indicate a new launch. With one or two nearby pairs still
  free and a rival interchange serving at least three towns,
  Normal checks what each route could earn with its own garage.
  If only one looks profitable, it reads the towns once more
  after three seconds. It prices the new report before borrowing.
* **Hard.** Two working services, two quiet transfer stops and
  an existing garage can make a small gap affordable. Hard needs
  full terms on one outstanding loan and earnings below the
  instalment. To count the public connections as one interchange
  it requires a single rival stop at that end. It then uses the
  actual cost of reusing its stops. If the usual bus would be
  too large, a cheaper model must fit the estimated riders. A
  failed drive from the garage cannot substitute a more expensive
  ten-seater for the eight seats the market can fill.

None of these changes adds riders to the forecast. The usual
road, construction, reserve and payment checks still apply.

### Replays from an empty company

* In Valley with four towns, draw 15, bank 232 and speed 1×,
  Easy started second in both orders. With Hard first, Easy
  finished on −239,329 and carried 582 passengers. Its second
  line let it finish on 6,499,135 with 1,177 deliveries.
  With Normal first it went from −306,783 and 576 deliveries to
  5,435,668 and 1,117. In each replay all three firms finished
  with positive cash, growth and a positive operating result.
  Easy still spent 20 months overdrawn in both.
* On the fourth set of shifted street grids below, draw 0,
  bank 143 and speed 4×, Hard started after Normal and Easy.
  On the missing link the town reports listed four riders.
  Of the 78 remaining trips Hard priced half, or
  9.90 rides a year after the usual bus share. A light bus
  connecting two stops replaced a less useful expansion. Hard
  went from −675,766 to 3,177,271 after 25 years and spent 11
  months in overdraft instead of 114. Easy kept 3,761,103.
  Normal still led but fell from 12,872,183 to 7,738,720.
  Reversing the first two entrants, Hard went from 5,463,078
  to 7,606,575 and took the lead.
* On Hills, four towns, draw 17, bank 100, order 4 and speed
  4×, the former three-line renewal test gained a fourth line.
  At years 25 and 40 all of 1–4, 2–4, 3–4 and 1–3 were still
  operating and earning. Hard carried 2,564 passengers by year
  40 and held 7,864,589. A separate control kept all service
  counts but omitted the list of linked towns for every player.
  That reproduced the original three lines, 1,961 deliveries and
  5,344,003. Disabling the wait for renewal cash in this control
  reduced year 25 cash from 730,873 to 279,827 and lost growth.
* In group G below, draw 4, order 1, 4× and bank 136, Normal
  saw 116 unserved trips on 2–4 and 162 on 3–4. Only 3–4 could
  pay for a bus and garage. At second 820 Hard bought a bus
  and Normal took a 19 million loan. Hard assigned its bus
  to 3–4 at second 826. Normal spent 1,520,000 in fees without
  building anything. Bank 66 had the same outcome with a fee
  of 300,000. Rechecking left Normal idle with no debt or
  expenses in both cases. Switching the first two entrants
  kept Normal last but let it earn over four million with
  either bank. All three companies grew with an operating
  profit in both of those starts.

### Matched results with three operators

These are further [offline comparisons](#what-counts-as-a-success)
with the same prices, draws, seat orders, clocks and public reports.
The middle result column uses `e309f113`, before the interchange
and bank changes. The first uses `8aac27ac`. Each company must be
active, debt free, above zero and ahead of year 20, and must also
have earned an operating profit in year 25.

| Four to six towns, 4,320 starts | Earlier | Before this change | Revised |
|---|---:|---:|---:|
| Easy passed both earnings checks | 3,385 | 4,064 | 4,076 |
| Normal passed both | 4,278 | 4,265 | 4,266 |
| Hard passed both | 4,306 | 4,320 | 4,320 |
| All three passed in the same start | 3,356 | 4,018 | 4,031 |
| Negative finishes, Easy / Normal / Hard | 896 / 38 / 13 | 168 / 44 / 0 | 163 / 44 / 0 |
| Ever overdrawn, Easy / Normal / Hard | 3,550 / 580 / 318 | 3,341 / 868 / 344 | 3,341 / 879 / 342 |
| Months overdrawn per start, Easy | 78.1 | 43.5 | 43.1 |
| Hard led by cash | 3,262 | 3,664 | 3,678 |
| Hard led from last seat out of 1,440 | 944 | 1,134 | 1,136 |
| Hard led from last seat at 4× out of 720 | 407 | 525 | 529 |
| Hard lower quartile in millions | 17.95 | 18.90 | 19.00 |
| Hard median in millions | 31.43 | 34.24 | 34.28 |
| Hard above Normal above Easy by cash | 3,130 | 3,283 | 3,292 |
| Journeys by all three per start | 9,382 | 9,435 | 9,436 |

Against `8aac27ac`, Hard gained 713 leads and lost 297. In 688
of the gains, its own closing balance rose. In the 3,283 starts
where all three passed both earnings checks with both planners,
Hard led 2,855 times, up from 2,548. Normal's lower quartile
fell from 12.90 to 11.11 million. Its earlier overdrafts increased
and it served fewer riders. A gain in rank can come at another
operator's expense.

Most of the improvement relative to the branch was already in
`e309f113`. Against that version the new planner turned six
negative Easy finishes positive and one positive finish negative.
The two- and three-town layouts kept the same totals. On Compact,
Easy grew with a profit on 399 starts instead of 395, up from 213
originally. It ended below zero 66 times, compared with 69 and
247. It still went overdrawn at least once on 467 of 480 starts.
Hard led 373 times on Compact and 398 on River.

### Streets and demand outside the fixed layouts

A–E use the five sets of [street shifts](#sensitivity-to-different-streets-and-travel-times)
above in that order. F, G and H add 120, 140 or 160 to the position
draw and 195, 215 or 235 to the intercity demand draw. Bank offsets
were (37, 183), (132, 62) and (228, 112). These three groups first
checked the interchange changes on fresh starts. Group G then exposed
the loan failure and became a development case for Normal.

| Starts | Planner | Easy passed | Normal passed | Hard passed | Hard led | Led from last | From last at 4× |
|---|---|---:|---:|---:|---:|---:|---:|
| A–E, 2,400 | `8aac27ac` | 1,083 | 2,295 | 2,371 | 1,641 | 562 | 257 |
| | `e309f113` | 1,895 | 2,284 | 2,385 | 1,752 | 448 | 172 |
| | Revised | 1,923 | 2,281 | 2,386 | 1,778 | 458 | 179 |
| F–H, 1,440 | `8aac27ac` | 596 | 1,392 | 1,431 | 953 | 286 | 122 |
| | `e309f113` | 1,150 | 1,375 | 1,439 | 1,110 | 317 | 130 |
| | Revised | 1,164 | 1,375 | 1,439 | 1,127 | 319 | 132 |

Hard passed both cash lead targets on each group of 480, including
343 leads and 81 of 160 from last in D. From last place across
A–E it still led less often than with the earlier planner. At 4×
it led in only 179 of 400 such starts. Easy fell short of the
fixed layouts' 80% target in C and F, with 361 and 370 passes
out of 480. Taking the loan recheck on every contested launch
can disturb otherwise profitable starts. On Districts, draw and
bank 17, 1× and order 0, even waiting only when a single route
could pay for its garage took Easy from 333,208 to −1,451,781
and Hard from 297,933 to −259,760. Requiring evidence of a busy
interchange kept all three firms profitable.

The revised planner finished below zero on 360 Easy, 88 Normal
and 13 Hard starts in A–E, and on 213 Easy, 45 Normal and no Hard
starts in F–H. Across all eight groups 19 Easy and 12 Normal
companies never served anyone. None borrowed without carrying
passengers. These idle firms count as failures in the table.
All groups use the same test economy, with static demand,
no freight and no competing human.

To replay a draw in `tests/brain/rivals.rs`, the arguments for G
are shown here. Use draw 0 through 19, both speeds, turns 0
through 5 and each bank offset. The travel time draw is still
the original seed. Each call creates all three companies.

```rust
let map = Map::Scattered { count: 4, layout: 140, demand: 215 };
let players = play_market(map, seed, speed, turn, Trial::Approach, seed + offset);
```

### Following the same starts through year 40

The later check requires growth since year 35 and an operating
profit in year 40. On the fixed four-town layouts 1,229 of
1,440 Easy companies passed, up from 803 with `8aac27ac` and
1,222 with `e309f113`. Normal passed in 1,391 and Hard in
1,438 starts. None of those Hard companies finished below zero.

Year 25 alone can miss changes in service. Of the 148 Easy
companies below zero at year 25 on those layouts, 60 recovered
by year 40, but 29 others fell below zero. Only 1,159 passed
both earnings checks at both dates. A bus can cover its own
running costs and still leave a deficit after the bills for
stops and the garage.

On the eight further groups of four-town starts, 3,100 Easy,
3,688 Normal and 3,833 Hard companies passed at year 40 out of
3,840. Of the 13 Hard companies that finished year 25 below
zero, 11 recovered by year 40. Two were still below zero.
These results do not establish multiplayer performance, or
that Hard will lead on company value in the game.

### A cheaper loan can make the opening worse

A separate experiment tested whether Hard could cut a large fee
when the preferred term ran beyond the life of its first bus
and rivals already served at least half the nearby connections.
The alternative had to finance the opening and twelve payments,
last at least four years, and save over a third of the fee.
Its fee also had to be below the cost of opening two lines.
The usual service and reserve checks still applied.

The comparison used 1,840 starts on the four-town layouts. It
selected Hard acting second or last, with the bank offering a
term beyond the first renewal and another, smaller principal
of up to 40 million for at least three years. This included cases
where the alternative did not qualify. Changing the comparison
changed the principal in 398 starts. It cleared four negative
finishes, but Hard went overdrawn in 250 new cases and avoided
overdraft in only 13. It gained ten leads and lost 37. The
shorter terms left less time for fares to arrive before the last
payment. The experiment was discarded.

## Keeping the only bus on an annual round

This compares the renewal rule with `35f033d9`. When the company
has other AI opponents but no debt, keeping a single express
can pay even with spare seats. The cheaper model might arrive
after the next year's fares have gone to a competitor. Easy now
checks for this risk only if the measured round fits in a game
year and the slower one would take longer.

For a 70 km/h bus with 130 seconds of fixed stop time, a measured
1,080-second round would take 1,460 seconds at 50 km/h. A round
one second longer becomes 1,461.4 seconds, beyond the 1,461-second
year. At 55% load there are enough seats either way. The estimated
fall in frequency puts 26% of paid trips at risk. Count the higher
loss from seats or departures once, capped at the ordinary fare.

* The 354,390 express costs 128,004 more to buy and 21,334 more
  per year to run. The protected fares have to cover about
  57,907 per year over 3.5 years.
* A competing company cannot use that risk to justify extra credit
  or a wait for cash. After all facility bills the actual surplus
  must be at least 36,573 per year for the purchase premium alone.
  Easy must also afford the purchase after its usual reserve and
  still have enough money for a year of bills. With 155,000 of
  site costs and 59,065 to run the bus, the minimum starting cash
  in this check is 568,455. The tests include one unit below
  both the earnings and the cash limits.

On Valley with two towns, draw 7, bank 180, turn 0 and 1× speed,
the express returned in 1,268 seconds. The cheaper bus would
take 1,723.2 seconds. With 274,708 in receipts, the share of trips
at risk was worth about 72,567 a year. After site costs this
route already earned 60,632. Normal never opened.
All three entered with the usual zero balance and the same offers.

| Operator and year | Cash before | Cash after | Journeys before | Journeys after |
|---|---:|---:|---:|---:|
| Easy 25 | 958,969 | 4,181,455 | 393 | 618 |
| Hard 25 | 7,265,524 | 4,190,122 | 806 | 620 |
| Easy 40 | −196,377 | 8,693,829 | 493 | 1,060 |
| Hard 40 | 15,770,831 | 6,444,625 | 1,497 | 925 |

Easy went from an operating loss of 75,012 in year 25 to a
profit of 492,114. It still fell as low as −1,184,658. Hard
still led at year 25 and both companies earned a profit in year
40. They moved five fewer passengers between them by then. Most
of the gain for Easy came from competing for existing traffic.

Across 1,440 two-town starts at year 25 the change affected four
Easy companies, all of which ended with more cash. The number
growing with operating profit increased from 375 to 377. Easy
carried 365 more passengers and Hard carried 317 fewer. Hard led
840 times instead of 842. Its own earnings pass count stayed at
968. The number finishing below zero on each difficulty was
unchanged. Easy still carried no one in 960 of the starts.

At year 40 on the same starts, 396 Easy and 957 Hard companies
passed both earnings checks, up from 394 and 951. Normal stayed at
471. Hard led 820 times, down from 823. One fewer Easy company
and two fewer Hard companies finished below zero. This change
did not alter any of the 3,600 single-operator results or any
of the 4,320 three-operator starts on the fixed four- to six-town
layouts at year 25. On three towns, Easy passed both checks at
year 40 in 619 of 1,440 starts, up from 617. Hard led 975 times
with either renewal rule.

## How much can asset values change the order?

The [in-game check](../docs/GAME_TESTING.md) includes constructions
and the depreciated value of vehicles. The offline comparison
above uses cash after principal. To check how sensitive those
results are, I recorded the vehicles and buildings at the end of
each run, outside the planner. The planner cannot see another
company's balance sheet.

For the 1960 passenger scenarios each garage cost 582,450.
Each street stop cost `21 × 3,100 = 65,100`. The fleet total uses
the catalogue purchase price of every bus still owned, including
idle buses. Exclude buses that have been sold or replaced.
The companies in these starts own no other vehicles or buildings.
For each of the three players, sum the prices of the models in
`world.vehicles` using `world.buses`. Count `world.depots` and
`world.stations` at the same instant.

* **Low** is cash less principal plus garages at cost, with no
  value for buses or street stops.
* **High** adds the fleet at full price and all street stops at
  cost. Each company can be anywhere within its own range.
* A lead survives the whole range when Hard's low estimate is
  positive and strictly higher than both rivals' high estimates.
  The upper count gives Hard its high estimate and both rivals
  their low estimates. Both extremes deliberately favour one side.
  Neither one models the game's depreciation schedule.

| Four to six towns | Starts | Hard leads by cash | Leads throughout the range | Upper count |
|---|---:|---:|---:|---:|
| `8aac27ac` | 4,320 | 3,262 | 2,853 | 3,629 |
| Revised | 4,320 | 3,678 | 3,423 | 3,873 |
| Earlier, Hard last | 1,440 | 944 | 780 | 1,119 |
| Revised, Hard last | 1,440 | 1,136 | 1,029 | 1,221 |
| Earlier, Hard last at 4× | 720 | 407 | 320 | 499 |
| Revised, Hard last at 4× | 720 | 529 | 463 | 574 |

If everyone gets the full purchase value of vehicles and stops,
Hard still leads in 3,678 revised starts. The total hides 24
gains and 24 losses compared with the cash ranking. Requiring
the full order Hard above Normal above Easy to hold across the
range gives 2,910 starts, up from 2,672. This stricter check
requires Hard's low estimate above Normal's high estimate and
Normal's low estimate above Easy's high estimate.

That conclusion depends on the streets. When Hard was last in
[groups A–E](#streets-and-demand-outside-the-fixed-layouts),
its cash leads fell from 562 to 458 of 800. The count holding
across the whole range fell from 471 to 407. At 4× it fell
from 207 to 148 of 400, compared with 257 to 179 on cash.
From last in F–H, cash leads rose from 286 to 319 of 480 and
leads across the range rose from 239 to 296. Giving vehicles
a value does not explain away the regression in A–E.

The asset check repeated 12,000 starts per version across 17 fixed
layouts and eight groups with shifted streets. Recording the final
holdings reproduced the cash, journeys, debt, growth and operating
results for all 36,000 companies with each planner.

### What still needs a game run

The previous [RafterPine run](#repeating-the-opening-on-ed5c08f0)
ended with Hard third and 62 observations below zero. Earlier,
Easy finished SpruceVale with −2,464,095 in cash and all six
vehicles past their lifetimes. Those failures are still open.
Repeat both from the ordinary menu with the original seat orders
and record the first loan, worst balance, renewals and company
values. Complete the [ten-map trial](#three-company-trial-design)
on one build and check unfamiliar seeds separately. The offline
runs cannot establish the ranking in the game.
