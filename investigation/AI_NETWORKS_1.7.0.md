# Building and financing a network in v1.7.0

This follows [the earlier single-company tests](AI_ECONOMY_1.7.0.md).
The question is whether Normal and Hard can build useful connections
and cover the bank payments along the way. A profitable final year can
hide an earlier overdraft. A company with several lines may have few
connections between them.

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
