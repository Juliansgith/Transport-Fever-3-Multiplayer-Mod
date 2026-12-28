# AI players

The room owner can add an Easy, Normal or Hard company on a server that
enables `--ai-players`. The default remains off. The opponents use the same
ordered actions, money, prices and visible information as human players
([D32](DECISIONS.md), [server setup](OPERATIONS.md#ai-players)).

**v1.7.0 in development, 2026-12-28.** Companies operate town and intercity
buses, trucks and trains. Each starts without cash. It can wait for a
paying service before taking a loan. In the [earlier game tests](../investigation/AI_NETWORKS_1.7.0.md#ordinary-starts-on-steam-build-40464)
Normal and Hard expanded bus networks and paid off their loans. The tests
also uncovered early cash shortages. The latest [small-map results](../investigation/AI_NETWORKS_1.7.0.md#small-map-results-after-the-changes)
are from offline simulations. Some companies still run at a loss or
never find a paying route. Broader playtests and the difficulty ladder
remain open. Water and air remain planned work. The original measurements
are in [the investigation](../investigation/AI_PLAYERS_2026-10-29.md).
See [Part 5](PLAN.md#part-5-ai-players) for the remaining milestones.

## What players see

- **Adding one.** In the room (the main menu's Multiplayer window before
  the game, the in-game Multiplayer window during it), the room's owner
  picks **Add AI player** and a difficulty. The AI gets a company name of
  its own and a colour, and shows in the players list with an AI mark and
  its difficulty. A room has at most eight companies (D21); every AI is
  one of them, and AI players do not take a player's seat.
- **Its company is its own.** Players cannot join an AI's company. What
  it owns, D21 protects like anyone's. Its stations follow D22's station
  access: open to other companies' lines, as a founded company's start.
- **It plays at a person's pace.** Its builds appear as a player's do, a
  few a minute at most, never faster than a quick player could click.
- **Removing one.** The owner removes an AI: it stops deciding. Its
  company keeps what it owns and its vehicles keep running (the
  simulation runs them in every game), as a player's company does when
  they leave. A new AI may take over a company left this way.
- **No cheats, at any difficulty.** An AI has the money, prices, rules
  and information a player has. Difficulty is how well and how fast it
  plays, never a bonus.

## How it works

```
 the server                  the driver's agent              the driver's game
 ───────────                 ──────────────────              ─────────────────
 AI seat (member,            tpf3mp-ai: world model,  ◄──── world reader (mod, HUD
 no connection)              planners, executor              state, sliced per frame)
 orders its actions  ◄────── AiIntent(seat, action)  ────► verdicts (apply.proposalOf
 keeps its memo      ◄─────► memo                            + makeProposalData)
       │                                             ◄──── outcomes (applied, refused)
       └──► every game applies the AI's actions as the AI company's
```

### Seats

The server keeps an AI as a member of the room without a connection: an
**AI seat** with a player id of its own (derived from the room and the
seat, so it is nobody's key and nobody can sign in as it), a name, a
difficulty and a memo. It is always ready, it never paces the room, it
has no game, so it reports no checkpoints or saves, and it is written in
the room's log, so a restarted server keeps it.

### The driver

An AI looks at the world through one member's game: its **driver**. The
server picks the room's owner, or else the member who joined earliest
whose game plays the room's world and keeps up with the room, and tells
that member's agent which seats it drives.

- The driver's agent sends the AI's actions as `AiIntent(seat, action)`.
  The server checks that the sender drives that seat, the seat's own rate
  limit and the room's rules (`GameActions`), and orders the action as the
  seat's intent. Every game applies it as that player's action, so the
  mod books it to the AI's company (`companies.lua`), as it would a
  player's.
- The driver spaces out the first surveys in seat order. The next
  company waits 170 seconds after Easy, 60 after Normal or 30 after
  Hard. Count from the first playable look, excluding initial map
  loading. A later arrival waits only for the remaining time. These
  are real seconds at any game speed. Companies can form
  while waiting. They borrow only when it is their turn. Each planner
  knows whether the public roster includes other AI seats. It gets no
  other planner's memo, accounts, bids or intended construction.
  Two opponents can still choose the same route before either opens.
- When the driver leaves, falls behind or loses its game, the server hands
  its seats to the next member with each seat's memo. With no member to
  drive it, the AI rests: its company runs on; it decides nothing new.
- **Not a host** (D2, D4). The driver's game is not the room's truth. It
  is where the AI looks, as a player's screen is where a player looks.
  The server orders every AI action like anyone's, and every game applies
  it. A modified client could make the AI it drives play badly, or well,
  as it could its own company; in `native` rooms games already run their
  own economies (D6); canonical rules will validate an AI's intents like
  a player's.

### The brain

A Rust crate, `tpf3mp-ai` (D1), in the driver's agent process, so its
thinking never takes a game frame. It is a library with no game in it,
tested on its own and with the regression model (below). The seats'
minds think on a thread of their own in the agent (`tpf3mp-agent`,
`ai.rs`): the agent's loop hands them the game's answers and the room's
refusals and takes what they want every 2 ms, never waiting on them, so
a long plan does not hold up the game's messages and the room's turns
the loop relays. Each seat's actions still go to the room one after
another, in the order its mind made them.

- **The world model**: towns and their districts, industries and their
  stocks, the cargo chain, stations and catchments, lines and their loads,
  vehicles, the street and track graph, a coarse terrain (32 m heights
  and water), companies and their money. Built once, then kept current by
  what changed.
- **The memo** identifies committed routes, customers, garages and
  chain members for a replacement driver. The room holds the latest
  copy in memory, as described in [PROTOCOL.md](PROTOCOL.md#ai-players).
  The driver checks idle seats once a second and sends changes at
  most once every five seconds per seat. All seven fit the room's
  burst of eight and sustained limit of two per second. A disconnect
  can still precede the next update. An in-flight project or quote
  cannot be reconstructed from a stale copy.
- **Planners and an executor** (below).

### What the driver's game does

The hook encodes each answer once. Modded resource paths and recipes
can take a full industry report past a single 60 KiB frame. The agent
checks and rejoins consecutive [local messages](HOOKS.md#the-bridge-what-travels-over-the-link)
before it passes the report to the planner.

The HUD's Lua state (`tpf3mp/ai.lua`) serves the driver's AI questions
in order with a 1.5 ms frame budget. A town survey reads the game's
building index once, works through the towns across frames, then
checks each rival line. It can pause between individual buildings if
that index is missing, between districts, and between queries for
shopping and work trips. A freight survey works through the industries,
nearby stations and lines in stages. If it finds no business it can use
the town data for buses. The reader can stop between platforms
in one station group, between calls on one timetable and while
counting links to rival stops. A later platform can supply the
position when the first has none. Shared buildings are charged once,
street stops once per side. The reader rechecks the calls and the
vehicles on its own lines after yielding. A failed queue count discards
the incomplete survey.

Company observations reuse one clock reading, index each kind of
registered object once and can yield while reading individual lines
and their stops. A room update and AI question in the same HUD step
can share the same company ledger. Only the acting seat's offers
enter its answer. The next step reads the ledger afresh. Checking
which depots reach the road runs separately from the roster read.
The reader reserves up to 0.65 ms for the last item and the answer.
Only IDs and plain Lua values carry over. The mod can spread a large
reply across up to 16 frames. The hook checks page order, company
details, typed list limits and a shared Lua read limit before releasing
one answer.
This is separate from framing on the local link.
Changing rooms discards unfinished work. Vehicle catalogs and terrain
grids also resume across frames. The catalog restarts if the year changes
during a read. Street surveys can pause after any edge. Fresh roster
reads and route searches begin in a fresh frame. A search checks
street membership once per entity while preserving all selected lane
indices. It copies numeric edge references, then reads each transport
network once, yielding between networks. An unreadable edge invalidates the
route. Company-independent queries skip the roster. A single engine
operation or build verdict can still overrun the frame budget.

Terrain surveys keep the same 40 m spacing and boundaries. A complete
48 by 48 block takes four 24 by 24 questions. Strips around it still
use 16 by 16 tiles. Every cell is read once. A missing height or flag
invalidates the survey before any build.

- **Reads the world** the AI asks about: its company (money, the year,
  its loan offers from the game script's roster, its stations, its
  depots and whether each reaches the street, its lines and vehicles),
  the towns and their districts' centres, the industries (each one's own
  station, what it takes and made over the last year), the streets near
  a place (each
  edge's ends and curve middle, template, owner, objects), whether trucks
  can drive between two places, the vehicle models of a transport mode
  (of a cargo: those that carry it).
- **Answers verdicts.** For an action the AI considers, it makes the
  proposal as the AI's company would build it (`apply.proposalOf`, as
  build previews do) and returns the game's verdict (`makeProposalData`:
  refused or not and why, the cost, how many things that stand it would
  hit, not counting what the build itself makes). A verdict can
  take tens of milliseconds for a long track, so the AI asks for short
  pieces, a few a second at most.
- **No outcomes of their own.** The AI confirms each action by asking
  about its company again until it sees what it built, never by trusting
  that it happened, and gives the step up after a few reads.

These are the bridge messages `ToHook::AiAsk` and `ToAgent::AiAnswer`
(bridge 31) and the protocol messages `AiDrive`, `AiIntent` and the memo
(protocol 24). Once a minute while it answers, the driver's hook.log says
what the answers cost its frames: by kind of question, how many, the mean
and the slowest, and its slowest frame of them (`ai: answers in 60 s:
...`).

## What a line earns

The AI reckons what a line would bring before it builds it, as a player
does from the town window and an industry's output
(`crates/tpf3mp-ai/src/econ.rs`; investigation, "What the game pays, and
for whom"):

- **The game pays by the metre carried.** What a vehicle unloads pays for
  the straight line from where it loaded: 3.8 a metre for a unit of any
  cargo, about 3.6 for a passenger, whatever the speed. A line earns its
  units a year times its length, so the nearest taker pays least. Through
  1.5.0 the AI carried each cargo to the nearest town and ran buses inside
  towns; none of its companies covered its loans.
- **A vehicle's year** is what it carries times the rounds it makes: a
  year is 24 minutes of play at 1x, and a road vehicle averages some
  seven tenths of its top speed over the straight line and stands two
  minutes a round at its stops (the fixture player's trucks,
  2026-11-11); a train 85 in 100 of its speed. It reads the year's bus
  and truck before its first survey and reckons with those: a bus of
  1922 goes 28 km/h, and takes eight minutes between two towns 1.9 km
  apart.
- **Who would ride** it reads where a player does: since bridge version
  41 the towns answer says how many people each town's houses hold, what
  share of them ride lines, and how many of them work and shop in each
  other town, and how many of those by a line already
  (`getSourceToDestinationCount`, the town window's destinations). Each
  such person not riding yet is worth some 2.3 a metre between the towns a
  year, as the fixture player's trains took.
- **What it costs**: its vehicles' prices and running, its stops, and a
  depot where it has none by.

It ranks routes by the estimated return on their cost
(`Estimate::worth`), with a preference for filling gaps in its passenger
network. It orders the vehicles the route needs, up to four at most to
start, each leaving its depot a share of a round after the last (three
bought at once ran one behind the other, run 63); the rest come as it
runs full. It waits for none of them: the line is open with its first,
the others are owed to it, their price laid by, and bought as their turns
come while it looks to its next line (run 68's Normal AI, waiting on a
truck line's four before anything else, planned nothing for a year of the
game with six million in hand, its loan taking 300,000 a month).

Changing speed rescales the **remaining** travel time before a
departure or a new road survey. A pause consumes no driving time.
The real-time limit still applies, as do the action intervals of
20, 5 and 1 seconds. A failed bus path can be tried again after two
game years, or one for a detour that failed its price check. The
ordinary real-time retry limit can bring either check forward.

A direct road service normally needs 50,000 annual profit and a
3½-year payback. For an intercity bus paying recurring facility costs,
the buses must recover their purchase price in 3½ years after all new
upkeep, and the complete project including reusable facilities within
10½ years. Normal and Hard compare the available buses on each route
and check the quote again before purchase. If the year changes during
construction, a company with a bus quote checks the new catalogue
before continuing. Another model must offer at least the same seats and
speed for no more purchase or running cost. Otherwise the company
can reuse the completed stops on a later survey.

When earnings fall short of loan payments, Normal and Hard also
weigh the time from the depot to the first fare. This can favour a
slightly dearer, faster bus when margins are similar. A new intercity
bus line requires a 50% margin over the forecast cost. In run 68,
Hard spent too much on stops to afford its first bus.

For a town bus the company sets aside the cost of the stops, any
new depot and the first bus. It also keeps the instalments due between
orders at the current game speed, both before placing the first stop
and again before committing to a depot. Missing repayment details
put the local project on hold.

**Cargo goes where it pays, to whoever takes it.** What a producer makes
that no one carries away yet goes to the town short of it, or the works
with room to make more of it, that the AI's trucks are reckoned to earn
most carrying it to; by train, to the one its fares come to most at
(units a year times metres times 3.8), 1.8 to 9 km off. A works counts
only while something it makes is carried on, by anyone, or by a line of
the AI's own loading at its station: a works takes what it is brought
only then, however little it sends on (the fixture player's cement plant
takes 434 stone a year and sends on 48 cement; run 67's oil railway to a
refinery no one carried from ran empty, nothing waiting at its well). A
line into such a works is judged with the line that carries on from it.
A truck line is reckoned over the road its trucks would drive: since
bridge version 42 the pathfinder's answer says how long the road it
found is, and a line that would not pay over that is left (run 70's
stone trucks, 2.8 km from quarry to cement plant by the map and 4.6 km
by road, took a year and a half over their first load).
A single paying line takes priority over a chain whose first leg needs
feeders. With 10 million available to spend, the AI investigates up to
three possible railways before buses. With a large opening loan and no
lines it also makes one survey when cash reaches 10 million and 6 million
is available after reserves. Only the survey starts earlier. All purchase,
debt and operating checks still apply. If the twelve-wagon train and long
stations cost too much, the planner can try shorter platforms and six
wagons. The first estimate allows a 50% construction margin. The planner
then asks for quotes on every track piece, the depot and connector and
both stations before placing the first station. It keeps the larger of
the facility quotes and the nominal facility cost, plus 10% on track.
A changed site, a refused split or a change in terrain can still invalidate
a quote. The game checks every actual build again.

On build 40464 the driver can check the intended industry's stock
list against the cargo station's catchment. A neighbouring factory
does not qualify. If the catchment takes time to settle, the driver
checks again before laying track. An empty catchment also vetoes the
build when only the count is available. If a built station is abandoned,
the next driver remembers the failure and avoids paying for another
railway at that source for the same product. Trucks can still use the
industrial terminal. The game charges upkeep for the abandoned platform.

**Choosing a train.** The planner compares affordable engines, car types
and consist lengths on the proposed elevation profile. It limits speed by
the engine and cars, models acceleration from tractive effort and power,
and estimates time on grades, curves and station approaches. Freight
returns empty. It assumes one tonne per cargo unit, 80 kg per passenger,
rolling resistance of 0.0025, at most 1 m/s² lateral acceleration and
10% extra time for stops and signals. These are forecasting assumptions.
The train must fit the platform. Even an idle chain must have enough
potential demand to justify the survey. The most it could earn is
limited by production capacity and the remaining order in town or
input capacity at the receiving works. The train's carrying capacity
can reduce that estimate further. The route must recover its capital
within three years after annual running costs. The estimate still
depends on the other legs delivering their share.

**Funding an opening.** A 13 million loan over 48 months with a 5%
full-term fee takes 284,375 in a regular month. A forecast covers the
construction actions at the room speed, the first receipt and the next
delivery. It counts only half of positive existing monthly earnings, 75%
of the expected first receipt and all scheduled debt up to maturity. It
keeps the minimum cash cushion and reserves the full purchase prices of
vehicles still to come. Road fleet upkeep starts with each departure.
Normal and Hard check a low-cost truck alongside the one with the
best throughput for its cost. On a shortlisted route they compare all
models in the game's cargo-specific offer after pricing the terminal
and any new garage. The investment includes the upkeep of both. All
three difficulties leave out the last truck if the extra freight
cannot repay it and the smaller fleet still meets the delivery
target. When buying the terminal and depot separately they also
allow for a monthly debit between orders.
A new truck garage can get two regular quotes and stop looking.
Include the nearest eligible street among those quotes, with the
driver's usual variation in the side of the road. Prefer the
shorter drive to the supplier on equal clearance and price.
When a truck leaves an existing garage, the opening reserve includes
a separate drive to the supplier at the quoted road length and the
proposed truck's speed. Where the entrance and supplier are within
400 metres, the street searches overlap. The road check there is to
the buyer, so only the normal stop allowance applies at pickup.
For the first load the planner allows the longer of the two delivery
legs. Later trips still use the full round. A cash shortage delays
this particular buyer for up to a quarter.

When there is only one intercity pair with reported demand,
a passenger-first operator can compare a direct delivery with its
bus before building a garage. It needs one active loan, no existing
works, no competition on the link, actual bus and truck models,
facility prices and an unmet order. It compares expected annual net
earnings divided by the investment plus 500,000, using the existing
first estimates for both. A missing supplier goes straight back
to the same town survey. The selected route still needs both
road directions, compatible vehicles and its ordinary construction
and financing checks.

With no other AI, a company can also compare the order of the
two investments. This needs one truck, a supplier within reach
of a bus town, full terms and room for both services at the usual
capital margin with one garage. Easy needs at least 3 million
free after the trucking investment so it can consider a second
line while the first is young. Keep a stronger passenger opening
if even the upper estimate of its fares could pay for the service
and the fee before maturity. Otherwise, try the truck first if
only the bus could cover its cost as a second line. Price just
the second line's share of construction and upkeep and its own
forecast fares. Allow time for both builds, the garage drive,
one paid leg and one more bank debit. No extra passengers or
cargo from this comparison can finance a purchase.

If the passenger survey finds no opening while the first loan runs,
a company without a depot can look for freight on the same survey.
It needs an outstanding order in the town window, a truck offer and
room in the budget. It asks for suppliers once. If neither business
is available, it waits until its next survey. This never changes the
time between construction or purchase orders.

**Loans and expansion.** When earnings fall short of repayments,
the AI projects cash at each loan's last instalment. A later surplus
cannot pay an earlier bill. It charges purchases and running costs
before crediting sales. On an existing network with known charges,
a standalone truck route, a bus expansion or a relief bus must keep
the forecast balance nonnegative or at least avoid increasing an
existing shortfall. The check covers construction, the first trip and
a billing month for the debit before receipts. It supplements
the opening reserve. It cannot guarantee the balance between payments
or predict the effect of a new competitor.

**Freight chains.** Before paying for a town terminal, the planner
checks both directions of the feeder roads, the drive from an existing
garage and how many compatible trucks the delivery target requires.
It reserves those trucks with one round of running costs. Normal and
Hard compare fleets by purchase price and five years of running costs
at the tonnage they can actually carry.

For a chain with truck quotes and known charges or uncovered debt,
the driver works back from the raw materials. An idle plant waits for
the last input. The forecast includes the trip from an existing garage
for each supplier and for the outlet. The least supplied share of its
free input capacity limits its estimated output. The town's open
order and each fleet's capacity can limit it further. This is an estimate
where the game does not report a recipe. The driver compares outlet
trucks by the return on the whole chain. It needs a positive annual
surplus. A new company also needs to cover its scheduled payments.
For a single feeder that falls short, Normal and Hard can try a
different supplier without ruling out the same factory or town.

The AI waits for its next action before fetching the vehicle offer and
confirming a purchase. It skips malformed model entries, including
resource names longer than 128 bytes and missing costs. A year
with no usable bus suspends new bus routes, including local loops.
With current facility prices, a new company cannot justify a loan
on bus fares during that gap, even if a town reports many riders.
It can still borrow for a suitable freight or rail project. If a
quoted bus disappears, the next route needs a fresh catalogue
even within the same year.
A substitute for a quoted road vehicle must match the capacity and speed without
raising the purchase or running cost. If the **first** offer expires,
the AI checks that it still owns the same newly created, unchanged
and empty line before removing it. An expired later order frees that
reservation. The working service stays in place.

A loan payment can land between the line order and purchase. While
receipts catch up, the driver keeps the priced project for six game
months at the current pace, at least one action interval. It checks
the balance, order of stops, absence of vehicles, garage connection,
fleet limit and latest offer before trying again. An expired wait
still needs proof of an unchanged empty line before cancellation.
A shortfall alone does not disqualify a route permanently. Only
after a new company statement confirms the deletion can the AI
survey that link again. Only claims made for that opening are
released. The first customer of a shared supplier keeps its claim.

A confirmed new line reserves the route and buyer in the memo
before the first purchase. A replacement driver that sees a pending
line has no quote and leaves it alone. This can leave an empty line
on handover. The original driver can finish the job once it has cash.
The first successful assignment records the road depot against the
line in the driver's memo. A farm's loading stop belongs to the farm
and can be missing from the operator's station list. A garage on
another road network can take the money and leave the truck stranded.
If the purchase or assignment stays unconfirmed, further purchases
for that road or rail line stop, including after a handover. The AI
sells the new vehicle only if a fresh company view still shows the
identified model idle in the depot and absent from every line.

**Opening under pressure.** When two orders cost a full loan month
and earnings fall short of repayments, the planner reserves up to a
year of payments, more for a longer freight round. It checks that one
bus can open a paying intercity service. With other AI seats and a loan
outstanding it also starts intercity routes with one bus and waits for
observed loads before adding more. While earnings fall short the
usual limit is two unproven routes. Normal and Hard can test a third
intercity bus route once two other working routes earn money both
over the year and in the latest quarter, earnings after facility bills
are positive, and free cash can cover two launches with separate
depots. This exception cannot start a railway or a supply chain.

If Easy is the only AI and a fast clock would limit it to
one bus, it can schedule a second departure on its only candidate
route. No other operator can already serve the pair. Both roads
must be measured, the prices known and the opening loan must have
more than a year left. At the expected ridership share, the quieter
town must supply at least two loads a year for the chosen model.
Easy prices both directions at this lower demand. The second bus
must recover its own price in 3.5 years and both have to fit
beside construction, the usual margin and a year of bills. The
first bus alone must still justify the loan and win the route.

Hard can also try one early branch before its two starter buses
report fares. Both must be working, with one vehicle and two stops
each. Hard needs full facility prices, one loan with over four years
left and spare cash for four independent starts after reserves.
The survey for the second line can prompt one more look. Usually
Hard needs three remaining routes with no towns in common. Each
must justify a garage and bus.

If rival services already cover three different links with unmet
demand, Hard can also consider three free routes with at least two
that have no towns in common. It needs at least five towns on the
map. Each route must have demand for a busload in both directions
and pay for a separate garage with a single bus. This exception
cannot justify a larger loan. In either case Hard can only open
a direct, unserved route from a working interchange to a new town.
It must reuse a garage with a verified approach.

Easy usually waits for its first line to settle. In competition it
can also try two on credit within one bus lifetime or on a larger
loan with known facility and vehicle prices. Both services and a
year of payments must fit. If there are already two or more rival
passenger stops across the two towns, Easy checks for a second
opportunity on its next turn after opening. One rival stop can
also prompt this check when two orders cost a full loan month.
The first survey must have found a second affordable route, the
loan terms must be known and both towns must show too few local
riders to support a shuttle even with a garage. Easy checks early
only if a normal wait plus one order would still come before or
at the expected first fare. It checks prices, demand, cash and
roads again. The minimum of 20 seconds between orders and the
priority for feeders and deliveries still apply.

In competition Normal and Hard check the next opportunity as soon
as their first direct intercity bus starts, if they have priced both
openings and can afford them alongside a year of repayments.
When an ordinary loan of up to 40 million outlasts the first bus,
they also check for cash to replace both starter buses. The
usual wait between orders still applies.

On an uncovered loan with at most eight years left, Normal and Hard
test a more expensive bus against lower demand. On longer loans with
known prices Normal also applies this check to the first service.
Hard keeps it until two working lines report a positive result,
as it can spend faster while its network is new. In competition with
known infrastructure charges, a model over 1.5 times the standard
choice must earn its keep with roughly two thirds of the expected
travellers. Eight years allow one year to open and two 3.5-year
recovery periods.

**Building railways.** In a fast room, straight sections can use two
edges up to 160 m in place of three roughly 100 m edges. Normal and
Hard can combine up to nine ordinary ground edges within a kilometre
in one order at any speed. The grouping preserves heights and curves.
Crossings, tunnels and bridges keep their short pieces. The planner
checks price and collisions and can retry a refused group in shorter
pieces before committing to the stations. A build forecast of a year
or more on credit allows 50% longer for deliveries at the same fares.

**Passing loops.** Normal and Hard can open a passenger line or a
railway built on credit with one train and add sidings as demand grows.
The planner records up to 32 surveyed sites. It checks the current
track and stations, allows a full round for each train and looks for
a paying line with no reported problems. It needs a trainload waiting
(at least 60 units), or 60 units with a high measured load. A falling
passenger queue can postpone another train. Easy waits for its loan
to end. Normal and Hard can expand while paying the bank if their
earnings cover the payments and they can reserve the next round.

The AI checks the cost of a suitable train before building a siding.
It verifies both paths through the switches, orders the two one-way
exit signals together and checks both directions again. Only verified
loops count towards the limit of one more train than loops. This also
applies to loops built before the railway opens. A replacement driver
checks the world before continuing. An unconfirmed order cannot
authorize an extra train.

**Growing fleets.** Let all scheduled vehicles leave. Usually the
newest vehicle must have time for a complete round before adding
another. With other AI companies, Hard can send a second bus on
either of its first two routes after half a measured round.
The two-stop intercity line must be earning a profit from fares
and show 100% capacity use with at least another whole busload
waiting. Hard needs facility prices and one known
loan with time left for a full round. The extra bus still has to
pay for itself, reach the stop from the garage and fit the bank
schedule. Each further addition waits for a complete round.

In addition to its load
threshold, a Normal or Hard intercity operator checks whether the
waiting riders can pay for the extra bus. It counts the queue just
once for the whole line. It compares eligible models against the actual
round time and can serve the better-paying queue first. With two or more
buses in service it checks the largest monthly cash gap over the year
ahead, including the end of each loan. When buying another bus would
leave that gap uncovered, it waits for a whole busload. A single
bus at half load on average may be full in one direction. Where
a full load of passengers is waiting and the vehicle is known, it
checks whether a second departure can pay.

Normal and Hard can also relieve a one-way peak on a line with
several buses. With no debt and known costs, they watch for at
least half load and a queue of two of the largest busloads over
a full round with the same stops and vehicles. They subtract spare
seats across the fleet and count at most one loaded leg. The line
must make money over the year and in its most recent quarter.

At the fleet limit, every difficulty can replace a worn bus with a
larger one on a busy two-stop intercity route. Only the extra seats
over the usual replacement count. Estimated fares per added seat
are capped at half the annual receipts per existing seat. The extra
cost has to pay back within 3½ years. The driver remembers capacity
and speed for discontinued buses it owns. Only models on sale now
can be bought.

A paying delivery fleet can grow on repeated queues smaller than
60 units when it has a known vehicle and order. The factory can also
hold a surplus while its platform queue reads zero. Normal and Hard
check actual shipments, receipts in town and room in both annual
totals. The factory needs a truckload in output stock. For a factory
making a single product, a truckload remaining in the line's queue
can also qualify. This lets a new chain grow after production has
started, even when its first survey saw zero output. A gap in that
queue resets the observation. This needs one known outlet,
no competing pickup at the source, two rounds of operation and
observations at least one round apart with the same fleet size. The
existing trucks must earn their keep. The next one must cover its
price in 3½ years on the extra demand alone, accounting for empty
returns and the observed round time. A recent delivery can protect
a profitable fleet through one quiet round. After a driver change
the large-queue rule still works without that local history.

For another train the planner checks current prices, running costs,
pulling power, platform length, observed round time and income per
train. The initial passenger train takes up to three coaches. A busy
line can justify a longer follow-up train. A loaded train on a journey
longer than a year can survive a gap between receipts.

**Public passenger networks.** The planner checks a bus path both ways.
Normal examines up to three routes per survey and Hard up to five. A
shortage of cash can reduce the opening fleet or delay a route without
marking the road impassable. Normal and Hard favour a link to a new
town or a bridge between their own separate networks. Only a shared
stop on working lines connects them. The price test credits direct
riders alone. A street stop can join up to three lines, provided it
has two terminals, no broken service and fewer than 32 waiting.
Easy shares a stop with just one other working service and only with
fewer than 16 waiting. It usually buys the cheapest bus that can pay
for the trip. When competition or a fast clock limits it to
one bus on credit, Easy compares the extra profit over 3.5 years
with the extra price of a better bus. It needs one loan and
known facility prices. Each town must have enough unmet demand for a load
of the light bus at the assumed ridership share. Easy limits the
comparison to models costing at most twice as much as that bus.
On its first line it allows for one leg's receipts to be
outstanding at the end of those 3.5 years, even in competition.
In competition on an opening loan below 5 million, Easy also considers
which end has more viable branches for its first depot.
As the only AI on a starter loan with at most two years left,
Easy does this when it sees two or three possible routes.
It counts connections the ordinary bus can serve, including
the one-year limit outside its usual radius. The first garage
can then serve both branches. Each service still has to pay
for itself on a checked road.

On credit with known upkeep, an intercity line opens with one
district in each town. When both ends need a depot, potential later
branches influence which town gets it. A subsequent service can use
a connected road depot up to 3.5 km away, even if both towns are new
to the network. When Hard enters an occupied corridor on credit,
its usual bus may fail the cost test while a cheaper model pays.
If the branch estimates tie on this first garage, Hard favours
the end within 3.5 km of more towns with outstanding journeys.
The count helps place the garage. It gives no extra fares and
cannot justify a loan.

Before building, the driver checks the road from the garage. The
bus must be able to reach the route within 40% of a game year. When
facility prices are known, Normal and Hard check each bus against
both that drive and the service it would run. As on the passenger
route, the time estimate uses the greater of the straight distance
and 78% of the road length, since the assumed pace already allows
for bends. Easy and estimates without facility prices use the full
road length. The limit on this distance is 4.5 km.

Within 400 m the game's street searches can overlap, so the driver
checks the path from the entrance to the next stop. A blocked garage
can give way to a second one at either end. With just one garage,
Normal and Hard can also try dispatching to the farther terminus.
That road can be shorter. Trucks check a second garage near the
source and keep the full approach length. With facility prices
and a working bus or truck line, a direct delivery can look up to
3.5 km from the supplier for a road garage. A production chain
still budgets for one within 1.5 km. The actual drive to the
first pickup must fit within 4.5 km. The build rechecks the
chosen depot.

When the usual routes do not pay, a profitable, debt-free Normal or
Hard company can try one direct bus from a garage between 3.5 and
4.5 km away. It needs known facility prices, positive annual and
recent results on a working line, enough cash for two openings and
a measured road in each direction. It cannot count extra passengers
from past success or build another depot if the drive fails.

With facility prices available, Easy can send a bus from a garage
up to 3.5 km away to extend its first line to a new town. To start
that far away with two new towns, it needs two working lines. It
allows for the empty drive before the first fare. If it cannot get
there on an uncovered loan, it leaves the route for later.

Competition can leave Easy with a single working bus route
that cannot cover its first loan. When ordinary bids fail, it
can try one bus from an existing garage beyond 3.5 km, up to
4.5 km. One end must have room for a transfer at the first
stop and the other must be a new town. This route needs no
existing operator on the pair and enough direct demand to fill
a light bus each way. Easy can check before receiving the
first fare. It still prices the full drive, requires the bus
to reach the first stop within 40% of a year and has no
fallback to a new depot on this bid.

Easy normally looks for a bus route within 4 km, even as the only AI.
When no such bid pays, it can look up to 6 km away. On a
fast clock with an opening loan, Easy can also lead with the
longer link if it ranks first and a second long link could use
the same garage. This exception is for a game with no other AI.
It counts each link separately and checks again before expanding.
In competition, Easy can take a longer first route when its score
is at least 50% better than the best closer offer and interest
on the opening loan costs at most as much as setting up two lines.
For any link beyond 4 km it needs current prices and enough
travellers to fill its light bus in each direction at the
usual share of trips. The chosen model
can cost at most twice as much. It has to complete a round in
one game year, including both stops and both measured roads.
If no local route covers its own garage, Easy can price one such
regional link when comparing a smaller loan. The longer links
cannot justify a loan above 40 million. When
two orders take at least one game month, Easy also checks the
opening cash reserve on the direct journey before selecting a
road to survey. An unaffordable favourite could otherwise cost
another two months of payments before it tries the next route.

**Branch lines.** With other AI companies and only two or three
candidate links, Easy and Hard can also compare an unserved pair
with a paying independent start. This is for a first garage with
one fully reported loan. Hard needs at most two rival stops across
the towns. Even with the whole garage bill charged to it, one
branch must match the independent line's net earnings. Easy
requires that combining the two lines increases annual profit
and covers any extra capital before the last payment, allowing a
year for construction and first fares. The usual checks on both
roads and on the first branch alone still apply.

When no single route can open on its own, Normal
and Hard can look for two unserved branches with a common garage.
A new operator with one loan or a profitable, debt-free company
can build this way. Both roads need usable lengths both ways. Each
branch must pay for its bus and outer stop. The combined surplus
pays for the garage and interchange. The stronger branch must cover
all their recurring charges on its own in case the other road closes.
The planner checks cash for both openings and a year of bills before
ticket sales, then the remaining repayments. A garage quote over
budget stops the project before either stop is ordered. The stronger
branch starts first. Its partner must still win a fresh survey and
have room at the interchange.

An existing operator whose receipts fall short of its loan
payments checks the price of a new intercity bus depot before
ordering stops for the branch. A premium over the estimated
cost must fit the normal payback period, available cash and the
reserve through the first fare. When the repayment schedule
is known, each deadline also limits the premium. The first
affordable site clear of existing buildings is enough for this
check. The operator reads the streets again after placing
the stops and checks the ceiling again before construction.
The preliminary check uses a copy of the operator's random
sequence for site order and construction, so asking the price
does not change which streets it will try.

Easy can also start this way as the only AI. It must first rule
out a viable local opening, using district demand or the upper
bound on fares, and know the facility prices. Usually it needs
54 months for a year to open and 3.5 years to recover the buses.
If no independent service qualifies, Easy can consider an offer
of at least three years. Even allowing a year to open, the two
branches must earn more than the interest by the last payment.
The fee cannot exceed the price of both buses.

After running and site costs, the pair must normally recover both
buses and the fee in 3.5 years. When the fee costs at most one
ordinary bus, Easy can count spare time in the opening year too. It first allows for the time since borrowing,
construction on both roads, a full round on each and another
bank debit. At higher speeds the build orders take longer in
game time. Easy keeps the vehicle and garage price limits and
reserves a year of bills and payments. The loan can still end
before the garage has paid for itself. If Easy would wait
for results from its first bus, it can instead recheck the
other branch on its next turn. It needs the same two towns, a
quiet interchange, an existing garage and no new rival on that
route. It checks the current money and roads again.

With another AI and rival stops at either end of the first
branch, Easy can compare a faster bus after both ordinary
branches have qualified. It needs complete loan terms, demand
in both directions and the measured road each way. The faster
bus must pass as an independent line paying for both stops and
the garage. The time saved must earn back the premium in 3.5
years, and the two branches together must now cover all the
remaining payments. The garage price limit cannot increase.

On two-stop intercity routes Normal and Hard keep the first stop near
the homes. At the outer end they prefer a stop within 260 m of homes
and the centre of another district with reported trips, where possible.
Easy also looks for that coverage when sharing or reusing a garage.
At a shared hub the planner considers the distance to both outer towns.
This adds no assumed fares. A short walk on the map need not have
a usable path. For a thin branch they can keep the transfer and
drop extra district calls if even the combined local demand cannot
cover their upkeep.

The driver keeps four candidate kerbs per stop. Each new garage
gets a fresh street survey. Two clear sites priced within two
construction units of each other and close to the ordinary price
can end the search early. Uncertain costs, difficult ground and
shared garage budgets retain the full search.

Before starting a town bus, even the first one, an operator with
known prices and local destinations checks whether the riders can
support the vehicle, its stops and any new garage. Even by an existing garage,
Normal and Hard check the town window's own shopping and work
destinations when both counts and all three district centres are
known. After subtracting people already riding, they price the two
direct distances by the remaining demand. A local loop needs a chance
to cover at least two stops and one bus. Easy only runs to one other
district. It checks each separately with its cheap bus and serves the
one with the larger viable surplus. When the local breakdown is
missing, the town's residential capacity can put an upper bound
on trips to a single district. With current prices and all three
centres, Easy checks its usual two-stop route before borrowing and
again before building. It rejects the shuttle if even the whole
population at the usual share of trips, limited by the bus's
capacity, could not cover the vehicle, stops and any new garage.
If the population is missing too, a full bus both ways can still
rule out expansion. Easy can try two intercity branches sharing a
garage instead. It never treats a full load as measured demand. Closing the last line does not reset
this check. Railway feeders have their own rules.
Before paying for a first stop the operator needs a site for a
second one.

If the usual intercity bids run out, two
profitable direct routes with a year of evidence can justify trying a
single bus on an unserved pair. This can extend an existing network
via a shared stop or test a separate district. The driver uses one third of the
observed improvement over its fare forecast, bounded by the weaker of
the two results and the network average. The assumed share of trips
cannot exceed 55% on Normal or 60% on Hard. A trial requires no debt
and enough free cash for twice the planned investment.

A single working stop near the residential centre need not rule out
the rest of the town. On every difficulty a profitable, debt-free
operator can connect that stop directly to distant shops or workplaces.
It needs an uncrowded transfer, known costs and enough reported
demand for that district. A garage up to 3.5 km from the transfer can
supply the bus, including one at the other end of the intercity line.
The operator checks the drive to the transfer and both directions
of the local route. If the nearest garage cannot reach the stop it
can check a second one. Only local trips can pay for the bus and
the additional stop. Cash must cover twice the initial investment.

Normal and Hard check a local loop's earnings per bus before adding
capacity. On an intercity line with two or more buses, they allow
for the next arrival's spare seats before pricing an extra departure.
They use the smallest known bus and the reported load. On a
company's only route, a round trip over half a year gives fewer
than two complete rounds per bus in a year's receipts. With
competitors and facility prices, all three levels can send a
second bus to serve the return trip. Additional buses need
known vehicle capacities and enough waiting riders to fill
the existing fleet. On Normal and Hard a persistent queue
of at least two loads can also qualify after a whole round.
A single bus can still need help on a busy outward leg. In competition,
with prices known, one loan and at most two lines, Hard allows
time for two rounds before adding a bus to an intercity line
below 70% load. A queue left from opening day might disappear
as soon as a rival arrives. At 70% or above, the usual wait of
one round applies.

They reserve costs for the existing fleet and the new bus through
the first fare, including a debit on arrival, up to 12 months. The wait for a
fare includes the time left before purchase and the next order
to assign the bus, at the room's current speed. With facility
costs available, all difficulties also include the straight drive
from the dispatch garage to the first stop at the new bus's
estimated pace. A queue of less than two loads may be entirely
at the other end. In competition with facility prices, an
intercity addition that relies on the rest of the company to
recover its price by a loan deadline needs cash for the return
trip too. The 12-month cap still applies. Two loads are measured
against the smallest known bus on that line. If no size is
known the longer wait applies. An addition is announced only
after assignment.

Clearing the last loan leaves
running expenses in place. At high speed Easy can shorten its usual
construction reserve to buy one bus for a profitable, full service.
It needs at least a busload waiting, current accounts and cash for
purchase and assignment, the empty drive to the first stop,
the first passenger trip, running costs and scheduled repayments.
It counts only the time still to wait before it can buy, starting
from the balance it just read. A slower bus can take an extra month
to collect its first fare. To shorten the reserve, Easy needs speeds
for all buses on the line. It scales the driving part of the observed
round by the speed of the fastest of them divided by the speed of
the new bus, with no discount for buying a faster one.

Before selling a vehicle from a profitable fleet for low
load, they require light loads over at least one full round trip.
A truck that reports 1% on the way home can be full on the way out.
Each difficulty also gives a loaded service whose round takes longer
than the annual ledger a full round to collect fares again. If it
still earns nothing, the usual loss checks apply. The clock uses
vehicle age in game months and restarts if the first vehicle or the
fleet size changes. Broken services get immediate consideration.

On a measured route with known facility costs, all three levels
give the last bus one more round if that same bus previously earned
a profit. A competing departure can take all the passengers at once.
The annual result also includes the cost of any bus just sold.
After cutting a losing two-bus line to one bus, the company gives
the remaining bus a round if last year's fares cover that model's
running cost. It needs a current price for that model. A different
vehicle cannot inherit this extra round. A few tickets while still
making a loss cannot restart the clock. A new driver has to observe
the service for itself.

Against other operators, selling the last bus in overdraft
can leave a company paying for unused stops and a garage with
no way to earn another fare. Give that bus at most one further
round, capped at one extra year, if the operator has just the
one line and its known facility bills exceed what the bus costs
to run. From 100% wear the extra wait also requires both a load
and receipts. The loss clock still starts at the same time.

On a profitable two-stop intercity line, Normal and Hard compare
their usual replacement with a new bus of the current model.
In competition, Easy does this too for a one-bus service.
Even as the only AI, Easy checks if a cheaper bus would turn a
round trip that fits in one year into one that takes longer.
If even the current bus takes over a year, Easy needs a full
bus and at least as many people waiting as the seats it would
lose per round at the slower pace.
It needs exactly one line, one vehicle, no debt, known prices
and enough profit to pay for the buildings.
A quiet stop can mean the bus picked everyone up. The usual
threshold is a half-full bus. They use the recorded round time,
keep stop time fixed when pricing a slower bus and count every
spare seat before estimating lost fares. A pair of identical
buses can come due close together.
If switching both would leave too few seats, they also count the
additional fares at risk from the second renewal onward. Only
seats saved by the current purchase count. The extra income,
capped by both actual receipts per occupied seat and the ordinary
fare, must cover the extra running cost and repay the premium in
3.5 years. The comparison needs a known fleet and the same model
still on sale.

On a one-bus service with other AI companies and one fully
reported loan, Hard also considers the risk of less frequent
departures. It checks down to 35% load, the threshold for a
quiet service. If a replacement cuts departures by a quarter,
it treats a quarter of paid trips as being at risk. This is
a way to price uncertainty about other operators. It does not
assume knowledge of their timetables. Use the higher of the
fare estimates for seats and frequency so that a rider at risk
for both reasons is counted only once. The same price limits
and cash reserve still apply.

Easy also considers missed departures when it faces other AI
companies, has one bus and owes nothing. The current bus must
finish a round within one year, and the cheaper replacement
would take longer than a year. After stop and depot charges,
the measured annual profit must cover the extra purchase cost
in 3.5 years. Easy must afford the faster bus immediately with
a year of running and site costs to spare. It uses the same
fare cap as Hard. It can still save up for a bus if the seats
alone justify the price.

After repayment, Hard still prices the risk of losing departures
when its only route has one bus and the cheaper model would need
more than a year for a round. This needs the usual half-full bus
and a profit sufficient to cover the company's facility charges.
Hard also checks a two-line network if a single bus on either
branch would fall below two rounds a year. Both lines must run
to a shared stop, earn money and together cover the facility
bills. Price only receipts on the route being renewed, without
crediting any additional fares for the connection.

A lightly loaded large bus can still carry more people than the
cheapest bus has seats. After repayment, Hard can also compare
intermediate models on a one-bus line at 35% load or above. This
needs competition and two other working routes earning a profit.
The ordinary replacement must lose both speed and paid seats.
A candidate has to match the old speed at a lower price. Hard
counts at most the seats it would save, at the old frequency.
The extra fares must pay for its running and purchase premium
over its usual choice, using only the available cash.

Hard starts checking replacements at 90% wear. In competition,
if its only bus earns enough to cover the company's bills and
there is no debt, it can wait for fares to afford the same model.
This applies only when downgrading would put enough fare income
at risk to justify the extra cost. Reconsider even before the
usual retry when the money arrives, the surplus disappears or
the vehicle reaches 100% wear. The cheaper bus is still an option.

At 100% wear, Hard may still save up for the last bus due on
a network of three or more lines. All lines must work and earn
a profit. The other services together and the bus
being replaced must each cover all facility costs. It needs one bus
on this line and no other idle or overdue vehicle. Hard uses
only this line's profit to predict the wait. A single operator
without other AI companies cannot use this option.

Easy starts checking at 100% wear. When its only bus risks losing
the yearly round it can wait for fares. With competition, even
a shorter round can qualify if the paying riders at the current
pace would fill the cheaper bus and it would run more slowly.
The cheaper vehicle must be affordable and the original model
must still earn the premium. Easy estimates how much it can save
in one measured round from the past year's surplus after facility
charges and the 30% reserve. This must cover the price gap.

Both levels allow up to two rounds, measured in whole months,
to collect the money. Rechecking prices or running short of cash
does not restart this wait.
There must be no other commitments. The wait ends if the line
stops paying the bills, load falls below half, or the vehicle
reaches twice its expected life. Check available cash again
before buying. A new driver observes the service for itself.

When loan payments exceed earnings and the company knows its
facility costs, a replacement bus or truck must fit the cash left
at every loan maturity. The estimate uses current operating results,
withholds the final month's average receipts and counts no resale or
higher fares. If the larger bus no longer fits, the driver can still
renew at the regular size.

A debt-free company with just one productive truck at 100% wear
or more can replace it between sales. It can use a year of bills
plus one more monthly debit in place of its percentage reserve.
It needs a complete statement, positive earnings after facility
costs for both the last year and quarter, known running costs and
a truck on the same line for the fleet check. The round must fit
in a year and the order in a month. There can be no outstanding
purchases. Recheck the price on receipt of the money. Only the
same model with no higher running cost qualifies.

A bus or truck near retirement can also be the last vehicle on
an unprofitable line. If the annual loss exceeds a quarter of its
costs, with no recent recovery, the AI defers renewal while it
watches a whole round. A returning profit lets it replace the
vehicle. A sustained loss lets it shrink or close the service
before buying a replacement, even if it cannot currently afford
one. The normal checks for a dead line with no income, load or
queue still apply. A purchase beyond the budget waits for enough
money, a new catalogue or three minutes before requesting another
quote. With no cash after checking credit, the driver continues to
check its books and can sell vehicles or close lines.

A factory's outlet may finish three short trips while its first load
of raw material is still on the road. If the supplier has cargo,
a queue or a recent delivery, the unpaid outlet may wait for one
supply round and another one and a half outlet rounds. This allows
for a missed pickup and the onward journey. The extra wait is capped
at 4,500 game seconds from the supplier's start. Known service
problems or a missing timetable rule out this extension.

A truck can be unloading when that allowance runs out. Once it
shows more than 1% load and zero fares, the driver gives it one
round to finish and collect the fare, even if it reads empty before
the accounts update. Changes in load do not restart that clock.
If the first payment covers only part of its costs, a loaded last
truck gets one further round. More small receipts cannot extend it.
A continuing loss or reported fault still prompts a review.

Passenger rail surveys consider up to 20 large towns on Normal and 160
on Hard, using reported destinations where available. A bus serving the
town does not preclude a later feeder to its railway. The feeder needs
a stop within 150 m of the station. Distance alone cannot establish
a walkable path through every street layout.

**Competition.** A rival's newly opened corridor gets time to attract
customers. With riders observed, at least 120 trips still unserved and
more than twice as many unserved as served, Normal prices a third and
Hard half of the unmet demand. Keep fractional shares in the
forecast through the price test. Hard can also price a smaller gap
if it has a quiet interchange and a garage within reach, with
current facility prices. Its share normally has to fill the usual
bus and cover the cost of one new stop. When there is one working
line and a single loan, Hard can also price a cheaper bus to reach
a new town. It still needs the ordinary busload of riders.

With two or more working services, Hard can connect two quiet
stops it already uses. This needs one loan with known terms that
current earnings fall short of covering. At one end of the proposed
link there must be a single public rival stop serving at least
three destinations. A town with several unrelated stops does not
give the same evidence. Hard can then price the actual works, with
no extra stop. If the demand estimate falls short of a full load
on its usual bus, the new bus must cost less and those passengers
must fill it. This also applies when choosing a vehicle after the
road check. The garage drive, both road legs and the remaining bank
payments still have to fit. Two existing passenger services rule
out a third. Empty lines and freight services do not count.

On a two-town map with another AI, Easy can start on the
only corridor even if a rival got there first. Both directions
must have paying passengers. Taking a third of the remaining
demand and then applying the ordinary bus share must leave a
full load for the cheapest bus in **each** direction. This
requires known facility and vehicle prices and a company
with no lines, vehicles, depots or stops. Before borrowing
for this service, check that a bus at up to twice the basic
price could earn its own cost and the entire loan fee after
running and site expenses. Allow a year to open and count
only until the loan ends or the bus needs replacing, whichever
comes first. A loan taken for another project still costs money
if the market changes after borrowing.

If Easy's only bus line has riders but cannot cover the outstanding loan,
it first looks for a paying link with no other operator. If it
finds none, it can connect a new town to a quiet stop on the
existing line, using a garage it already owns. It needs another
AI in the room, current prices, complete loan terms, unmet
demand in both directions and normally fares in both as well.
It uses Normal's minimum gap and normally prices a third of the unmet
demand. Easy can price half of the unmet demand on the new
branch if a rival serves both towns on its only two-stop line.
It can also do this if that line has had time for a measured
round and still earns no surplus after site costs. Both cases
require unambiguous stops on the original service. A rival on
a different link alone is insufficient. Easy still applies its
usual bus share, checks costs and roads and counts no transfer
fares.

For that second branch only, when it can price half the remaining
demand, Easy may see the first paying trip before anyone has
recorded a return fare. It can act then if a town on the new link
has active rival stops serving at least three other towns and
its share can fill its usual bus each way. A stop with no riders
on the proposed link is insufficient. Neither exception changes the
requirements for opening a business on a two-town map.

When opening on credit with known prices and other AI
companies, Easy also considers how busy the towns
already are. It divides the score by the larger number of rival
passenger stops at either end if that number exceeds one. A quiet
route can still lose its passengers to another service.

With two or three candidate links and no garage, Easy may
have to live on one route. If it has the full loan schedule,
it favours a single bus on an unserved route where the quieter
direction could fill the chosen bus on every return. Compare
one year's forecast trips on that leg at the usual bus share
with the seats offered over a year. This preference can bridge
a gap of up to 10% in the route scores. It adds no income to
the loan, construction or vehicle budget.

For a competing bus route with known prices, Hard compares how
long a rider might wait between departures. In its first two
lines it allows a full interval for someone who just missed a
bus. If the second route connects with the first while the
company is repaying a loan it allows for a missed connection in
each direction. Once two lines are open it uses an average wait
of half an interval. It discounts the return used to choose a model by
dividing by one plus this wait in game years. If repayments
exceed earnings and other AI companies are playing, Hard prices
the risk of losing a return trip to an operator already on the
route. For its first two lines it also divides by one plus the
departure interval in years. Each model still has to pass the
same checks for fares, costs and credit. The
calculation uses Hard's own proposed timetable, including the
road check, and only the riders visible in public reports.

Hard may also bid for unshipped freight where a rival takes some
output but less than a third. When the current lines still fall short of loan
payments, a new branch competing for passengers uses an existing
garage once the first line is open. An established operator without
debt can try one direct bus when a multi-stop service would fail.
It needs a checked garage, cash for two openings and a saving
on stops or on a new garage. Strong fares elsewhere do not increase
its assumed share of the remaining market. An operator can still
build a new garage for an unserved corridor if it can cover the cost.

**More than one buyer.** The planner indexes buyers by cargo and checks
the outward and return roads. A failed road or an expensive terminal can
leave a second customer viable. A stop order must produce a new
confirmed station before the AI can open the line.

**Delivery time.** Use the current target in the cargo lifetime
window for that cargo, including custom types. The target changes
with the year. Skip new routes for a cargo whose target is unknown.
These forecasts guide investment. Traffic, queues and uneven departures
can still delay a load. An existing service is judged on its results.

For a producing industry allow one departure interval at the source,
the longer of the two drives and half the stop allowance. Recheck
the fleet the company can afford after getting actual prices. An
idle mill has no queue to measure. Price the smallest opening fleet
that can meet the target with half an interval of waiting and count
no receipts from nonexistent production. On rail, compare the loaded
journey plus half a round of waiting for the first train with the
same target before buying either station.

Normal and Hard can take spare output from a single-product supplier
to another town by road. Earlier deliveries must be profitable and
accounted for, with at least half the earlier order supplied. The AI
reserves each buyer's full limit or total shipments, whichever is
higher, and requires at least 30 units a year left over. Uncertain
orders, shared producers, broken routes and supply chains are excluded.
The memo identifies earlier customers across a driver change.
A failed road or railway survey applies to one destination. Towns
keep their identity as their delivery district moves. An independent
rail project must be able to pay for a train, its stations and a depot
even assuming free track before it requests any terrain.

**What its lines then earn takes rounds to show.** A fare is paid where
a rider gets off, and a round between two towns takes most of a year.
Since bridge version 41 the company answer says how long a vehicle takes
round each line (the game's frequency for it) and how long ago each
vehicle was bought: a line is judged by its load and money only once its
oldest vehicle has had time for three rounds (nor sold from or closed
for losing money before: run 76's Hard AI closed a line between two
towns that had lost 15,717 in its first year, where the same line took
184,000 to 316,000 a year in runs 68 and 70), and one that earned
nothing usually gets two rounds. Zero reported load can mean
unknown. With other AI companies and known facility prices, a
single bus on a line without faults gets the full three rounds
to earn its first fares. In run 63 (one
game, a Hard and a Normal AI, the big fixture, 4x) the Hard AI closed
two lines between towns seven months in, a bus of each 792 and 669 s one
way from its first fare; the same two lines, opened by the Normal AI
after it, ran four fifths full a year on, and the room's lines between
Hunstanton and its neighbours took 315,000 to 414,000 a year each with
four or five buses, against 78,000 to 122,000 to run.

## How the AI plays

Four layers, each run on the game's calendar so a faster room makes a
faster AI. Once a project is done or given up it rests one look (the
difficulty's "thinks" below, sooner in a faster room), then goes straight
on to what that look leads to; until run 57 the look's wait was put on the
survey after it too, so each difficulty thought half as often as its table
says (Normal planned something new every 4 minutes). Its upkeep changes a
line's vehicles no more than once in two looks, as it did then: one more
or one fewer shows in a line's load and money only over the next weeks.

1. **Strategy** (each think). Its money: cash, loans, the reserve its
   difficulty keeps. Its opportunities, ranked by the return each would
   bring for its cost:
   - cargo, from producers to whoever needs it, along the game's cargo
     chain (`getEconomyCargoDependencies`; industries' production and
     capacity; towns' cargo needs per district), chains of several steps
     included (raw goods to a plant, its product to a town). *Built so
     far (2026-10-30):* chains of two levels of industries at Easy and
     Normal, three at Hard (`tpf3mp-ai` chain.rs). Where a town needs a
     cargo whose nearest maker in reach makes too little of it (under 30
     a year), it carries the maker's cargo to the town first, since a
     maker takes its inputs only while what it makes is carried on, then
     feeds the maker each of its inputs from the nearest industry in
     reach that makes enough of it, unloading at the maker's own station;
     where levels allow, a feeder that makes too little is fed in turn
     the same way (a forest's logs to a sawmill, its planks to a goods
     factory, its goods to a town), each leg after the one out of the
     industry it feeds, no industry twice, eight legs at most. Each leg by
     train where it runs 1.8 km or more and its money allows, else by
     truck. Before any of a chain is built it asks the pathfinder whether
     each later leg within its trucks' reach is joined by road (one long
     enough for a railway too: trucks carry it where its railway is not
     built, run 49's grain leg got neither), and builds
     none of it if one is not: runs 43 and 48 built a meat railway from a
     farm that makes meat only of grain, and it ran empty when the grain
     leg found no road after it. A leg that fails ends its chain; one no
     road joins rules out just that supplier and customer for two
     nominal game years at the selected speed, at most an hour. The
     next survey can choose a different supplier or town. A supplier
     missing a necessary input can give way to a more distant one.
     Skip a new chain when a required input is already at full
     capacity. Check the supplier's spare output after shipments,
     including when only an overall shipping figure is available.
     It checks both road directions and asks for a real truck model
     for each input. A remote supply without a shared garage also
     needs a workable construction proposal on a public street.
     Before placing the first terminal, it reserves enough trucks for
     each input to meet its delivery target, the garages it still needs
     and the expense of one round without receipts. The reservation follows the input
     until the planner starts that leg. The company checks the actual
     prices and vehicles again when it dispatches. A failed cash check
     delays another attempt for up to a quarter of a game year. A
     missing vehicle or road can send it to a different supplier.
     Its memo keeps the latest 16 chains that opened a line, and no line of a chain is sold
     from or closed until every line of its chain has run a tenth of its
     life (twice a line's twentieth), its cargo first made, then carried
     on; till then its lines count as settled nowhere, holding nothing
     back with their first months' losses. A chain none of whose lines
     carries anything (each past its first months, earning nothing, nothing
     aboard or waiting) is closed without waiting for its year (run 51's fuel
     railway and its crude oil trucks earned nothing for months, the railway
     losing 495,000): run 48 closed a fuel line six months in, eight minutes
     after the crude oil line feeding its refinery opened. It considers
     chains when no standalone cargo prospect qualifies and at least
     1.5 million is available to spend;
   - passengers, within a town (its districts) and between towns (their
     sizes, distance and how they are reached already). *Built so far
     (2026-10-31):* since bridge version 36 the towns answer says, for
     each town, how many stops other companies' passenger lines have
     within 600 m of one of its districts' centres, and the towns their
     lines join it to. It weighs a town by its buildings for each such
     stop and takes the best first, and never joins by train two towns
     another company's line joins already: in the long run of 2026-10-31
     the fixture's player's buses and trains took the riders of the AI's
     lines in the same towns, and the AI's train between two towns the
     player's line joined carried no one. *Since 2026-11-11:* a bus line
     between two towns comes before a town's own buses, the two whose
     people travel most between them for the money ("What a line
     earns"): 700 m to its difficulty's reach apart, its stops by one or
     two of each town's districts' centres, each town's together, its
     depot by the larger; a railway between two towns is begun only where
     their people's fares would come to 1.5 million a year. A town within 1.2 km of one of
     its own passenger stations comes before any other, its bus line's
     first stop by that station: riders off its trains walk to the bus,
     as the fixture's player runs buses to a station. Such a bus line,
     while one of its stations has none within 1.2 km, comes before any
     other new line or cargo, and its young lines' wait does not hold it
     back, as a chain's later legs; a station no town by it takes a line
     for is left for 15 minutes;
   - with a transport mode chosen by distance, volume, terrain and water:
     streets for short and small, track for long and heavy, water where
     both ends touch the same water, air for long distance between large
     towns;
   - and who already serves a flow, how well (line capacity used, cargo
     waiting, delivery time and quality) and at what price. *Built so far
     (2026-10-31):* since bridge version 37 the industries answer says
     what other companies have at each industry: their stations within
     300 m of it held by a construction (a truck or rail station, its line
     opened or not yet), and their cargo lines loading at its own station.
     It carries from no industry another company carries from, by a
     single line or a chain's leg: in run 47 the two AIs each built a
     cement railway from one plant, and each lost 0.7 to 0.8 million in
     its first year;
2. **Projects.** A chosen opportunity becomes a project: its actions in
   order, from stations and depots to the route, signals, the line and its
   vehicles. Each piece is tested with a verdict before it is sent, sent
   one at a time, and confirmed by its outcome. A refused piece is
   planned again around what refused it; a project that keeps failing is
   given up within its budget and what it built is reused or removed.
3. **Operations** (about once a game month, more often at Hard). For each
   of its lines: load, cargo and passengers waiting, frequency, the game's
   own problems for it, and its profit. It adds and removes vehicles;
   replaces old ones with the best model of the year; widens streets at
   its busy stops; doubles a busy single track or adds passing loops;
   extends lines that would earn more; and closes lines that lose money.
   *Built so far (2026-10-30), for its bus and truck lines:* at every look,
   after the opening fleet and any sales due before renewal, it
   replaces the most worn road vehicle past its life (Easy and Normal
   at 100 % of its lifespan, Hard at 90 %, as shown in the vehicle
   window and reported by the game since bridge version 34) with the
   best model of the year, the vehicle window's replace, so it keeps its
   line; adds one vehicle to a bus line running at least 90, 80 or 70 %
   full with passengers waiting, or to a cargo line with 60 of its cargo
   waiting (a cargo line runs full one way and empty back, so its load says
   little), up to its difficulty's most; and sells the most worn vehicle
   of a settled line (every vehicle a twentieth through its life) that runs
   under 25, 30 or 35 % full (a cargo line under half that) or loses money;
   a line down to its last vehicle that lost money over its year, rail
   lines included, is closed: its last vehicle sold and the line deleted,
   when it lost more than a quarter of what it costs to run (what it
   earned less what it made); one about breaking even is kept, its first
   months before any fare weighing on its year (run 47 closed a bus line
   that had lost 561 in eight months); and one whose last three months
   made money is kept, whatever its year (since bridge version 38 the
   company answer says what each line made over them; run 48 closed three
   bus lines eight months in for losses of 5,924 to 8,734, each 300,000 to
   400,000 built).
   A line whose oldest vehicle is a twenty-fifth through its life (about
   seven of the game's months for a bus or a train's wagons, five for a
   truck) and that has earned nothing at all, no one aboard or waiting for
   it, carries no one: its vehicles are sold and it is closed without
   waiting for it to settle (a train's first paying trip may take months;
   run 45 closed one whose stations buses fed before its first trip had
   paid) (since
   bridge version 36 the company answer says what each line earned,
   `calculateBalance` of the journal's income; investigation, "What its
   lines earn").
   A town's own line runs one vehicle; more come as it runs full: three of the
   AI's buses in one town took what one took, and lost money where the
   one earned. A town line's bus is the model worth most for the eight
   riders such a line carries at a time, seats beyond them counting for
   nothing; one added to a line running full, for its seats.
   A settled line is not topped up to its first count again. A rail line
   with a signalled passing loop gets a second train (\"Track and trains\").
   What it judges by, the company answer says since bridge version 35, as
   the game's line window reads it: each line's profit over the last twelve
   of the game's months (`calculateBalance`), how full it runs over its
   sections (`getLineCapacityUsages`) and what waits at its stops of the
   kinds its vehicles carry. Before, the mod sent all three as nothing, and
   none of these rules but replacing ever ran. A road line's stops wait as
   the game's line window sets them, at most 600 s and 30 s more for a load:
   bus stops that waited none were left before anyone boarded, and no AI
   bus line carried a passenger in the long run of 2026-10-30.
4. **Money** (`crates/tpf3mp-ai/src/money.rs`). The monthly payment
   matches the finance window. Divide principal by the term in months,
   multiply this unrounded share by the full-term interest rate, then
   round the two parts independently. The final instalment settles rounding
   differences. The company reports outstanding principal and scheduled
   payments for each loan. The game's line journals exclude station and
   depot maintenance. Where reported, the planner subtracts the current
   annual bill once when assessing loan cover, monthly earnings and
   reserves. It keeps four months of its
   loans' payments in hand beyond its difficulty's reserve before it spends,
   and four months of what its lines lose where they lose money together.
   A new company needs a known payment schedule of at least two years.
   It usually seeks 5 to 15 million with a low monthly payment per
   unit borrowed, falling back to cheaper eligible offers. With other
   AI seats it also compares how much two lines must earn to recover
   the capital spent and the **entire** interest charge after allowing a
   year for the first fares. Unspent principal can pay the bank. It
   earns nothing. A long loan can lower the required monthly earnings
   and still cost significantly more in total. The planner checks
   that the alternative would cover the opening and a full year of
   payments. The opening estimate includes two garages, four stops,
   two buses and a year of facility bills. With known prices it reads
   the current bus offer, then checks the bank again.
   The comparison allows offers from 2.5 to 40 million, up to 24 years
   and up to 12% over the term. Normal and Hard can consider up to
   60 million with known vehicle and facility prices if it also lowers
   the earnings required with only one opening.

   When the improvement depends on opening two lines, Normal and
   Hard require a longer term that still ends before the first bus
   needs replacing. They need three viable routes on six distinct
   towns, all free of competing lines. The forecast gives each
   additional pair of openings a further year to get going. Across
   the available routes, earnings before maturity must cover the
   full fee after pricing a bus, two stops and a separate garage per
   route. This survey only informs borrowing. Actual offers and both
   directions of the road still have to pass before construction.

   Any new company with current facility prices checks
   for customers before borrowing. It tests a direct road with
   the opening fleet limit, two stops and a garage, taking its
   usual share of unmet demand. For two unserved branches it prices
   both vehicles, three stops and one garage together. It checks
   the chosen loan against that joint budget and can take a smaller
   qualifying offer if needed. If even those estimates fail and the
   local reports rule out a paying loop, it can wait without interest.
   Actual roads and depot construction can still cost more than
   the public estimates available at the bank.
   With missing local counts, Easy can still rule out a shuttle
   using the town's population and district centres. Otherwise
   incomplete local reports keep the ordinary options open.
   An unmet town order triggers a supplier check. The normal freight
   survey rotation also checks for factories buying from one another.
   A new opportunity needs a fresh balance and bank offer.
   Closing the last line can also leave a company with idle
   facilities. Before taking a new opening loan it excludes routes
   it has already tried and still rules out. It can reuse a quiet
   kerb or a connected garage, but the next bus must also cover the
   existing facilities' upkeep. With a depot already built, a local
   loop on uncovered credit would need to start from a nearby garage.
   Easy cannot count on such a loop until it covers the payments.

   A rival can start a service while the AI checks the bank.
   With other AI companies present, if a service has yet to show
   riders, Easy checks the towns again after three seconds when
   at most one nearby corridor is free. Hard checks again with up to
   two free corridors. Normal checks with one or two free corridors
   if a rival interchange serves at least three destinations and
   only one route looks able to pay for its own bus and garage.
   This gives another purchase and assignment time to appear.
   No check can reserve a road or its passengers.

   When there are fewer than three independent markets, the only
   AI company can compare a longer term. It needs two unserved
   routes within its usual radius. There must be a busload of
   customers in each direction and each route must justify a
   bus and its own garage. After a year for opening, the two buses
   together must be able to earn the full interest before maturity,
   within the life of the quoted models. The offer cannot exceed
   40 million. The fee must be below the two-service budget and
   the required monthly earnings must fall. Instalments can still be
   higher. One busy route on its own keeps the ordinary terms.

   On a fast clock, two actions can take a month or longer.
   The bank can collect most of a short loan between opening
   the line and collecting fares. If intercity buses are the
   only known passenger business, check the normal payment
   reserve for one bus before borrowing. Include the build time,
   the first trip and another round. If the usual loan fails even
   with a direct road, compare the total fee on offers up to
   40 million that fit. Wait if none do. This check also applies
   to a single AI company in a room with human players.

   Where one producer's output is the only known work, check
   compatible trucks before borrowing for a town delivery. Compare
   customers separately. A second customer cannot buy the same
   shipment. Include the depot, terminal and delivery deadline.
   Counted passenger trips can justify a railway.
   If only the building counts point to a
   railway, check the delivery first. When rail is the only other
   option a loan must leave at least 6 million for the survey
   after the ordinary reserve and payment cushion.

   For these alternatives, compare total fees across offers
   up to 40 million and the usual loan. Require a 50% margin on
   the fleet and buildings, a year of running costs and twelve
   instalments. Also allow for the wait between deliveries and
   the payment that can fall between building the terminal and
   the depot. If no loan covers those costs, wait.

   With other AI companies, Easy includes a year of running costs
   for both buses. With fewer than three independent markets,
   it compares the gap at the last payment on smaller offers of
   5 to 40 million over at least three years. Normal and Hard also
   compare smaller loans when interest alone costs more than the
   opening budget. They usually require four years. When every
   nearby reported connection already has a competing service,
   they can also compare three years. For loans due within eight
   years, if only one of those routes can pay for its bus, stops
   and garage, they check the fee against one opening. Two routes
   must each pass that cost test to count as two in the forecast.

   When the survey leaves exactly one pair, Normal and Hard
   compare the fee against the cost of one opening. If the loan
   outlasts the first bus they also consider three-year terms
   and check earnings before renewal. Hard keeps the usual
   comparison on an unserved route where the quieter direction
   alone predicts at least 70% occupancy for two buses in
   each direction and the second bus earns its cost. These
   comparisons keep the cash requirement for two openings.
   They never order a second bus in advance.
   Compare the cost of the two openings and full interest against
   the best two annual bus returns for the remaining term after
   the first year. A single viable link contributes only once.
   When the term outlasts the first bus, check first whether a
   smaller offer would keep interest below the opening budget
   and improve the outlook by the first renewal. Easy counts
   only the best route for this check as it may have to wait for
   the second. Normal makes the same check if another company
   already serves a route, but counts both starters. If no
   alternative qualifies, keep the full-term comparison.
   Only two-way demand counts here. An existing service leaves
   at most the ordinary share of its unserved demand. A smaller
   loan must charge less interest and reduce the projected gap.
   Earlier maturity can still mean a deeper temporary deficit.

   Easy can also avoid borrowing over 15 million on a sparse map.
   Normal and Hard make this extra check when another company
   already runs a competing service, at most one link is free and
   interest exceeds the two-service budget. A loan of 5 to 15
   million over at least four years qualifies if it saves over a
   third of the fee and cuts the monthly payment. Both comparisons
   require enough cash for construction, bills and twelve payments.

   Above 40 million Easy also requires a lower monthly payment
   and a smaller fee per year than its usual choice, plus three
   promising routes with no town in common. These each have to
   pay for a separate garage on paper.
   It rechecks terms and costs before borrowing. Missing loan schedules
   block borrowing. Closing the last line in overdraft gives no new
   startup credit. It borrows again only when what its lines earn a
   month beyond what its loans take covers the new loan's
   payment 3, 2 or 1.25 times over (Easy, Normal, Hard). It never
   borrows to repay another loan. While its settled lines lose money together and its lines do not
   cover its loans it starts nothing new, its upkeep selling what loses;
   settled lines that earn, if less than its loans take, it builds on with
   what it has beyond its cushion (run 47's Hard AI, 17 million in hand,
   held back because no bus network of 1923 earns 322,672 a month). A kind of line (buses,
   trucks, cargo trains, passenger trains) whose settled lines lose money
   together is passed over while the other pays, and no railway is begun
   while its railways lose; the lines it closed count, as its memo keeps
   them (the latest 16, each one's loss over its last year), and one
   train of either kind that lost money is enough. A freight railway
   can start on its own forecast. Passenger trains need towns with
   enough houses in reach of both station sites.

   A cash dip below the borrowing threshold can resolve itself. The
   company keeps a month of known facility bills, line expenses and
   instalments in reserve. It can wait if it has this cash and both
   recent and annual earnings after bills and payments would bring
   it back above the threshold in a month.

   Normally one, four or six young lines (Easy, Normal, Hard) can be
   finding their first passengers or buyers at once. Evidence of profit,
   the company's preferences and money sitting idle can change those
   limits. Separate limits apply under competition as described above.
   With scheduled orders filled, it can repay the most expensive
   affordable loan while keeping the payment cushion and another
   3 million. Earnings must cover repayments unless the company is
   profitable and this clears its last debt. If that debt takes more
   than the fleet earns, it can repay sooner with a full year of known
   operating costs left in cash. This requires working lines, a fleet
   at least a year old, positive annual and recent returns after upkeep
   and an outstanding fee larger than the year's running costs. To use
   this smaller reserve, every vehicle must appear exactly once on its
   own line. An idle vehicle or an incomplete survey rules it out.
   After an early repayment the driver waits for the loan to disappear
   from the statement. A monthly debit can change its balance while
   the order is still in transit. An unconfirmed order goes back to a
   fresh survey after the usual retries. The log reports replacements
   only when the company actually orders a vehicle.
   In the long run of 2026-10-30 it had borrowed whenever it ran short: 98 million at
   Hard, 86 owed, 8 million in interest a month against under one earned.

### Building, mode by mode

- **Streets and road vehicles.** Bus stops on a town's own streets near
  its district centres, lines through them; bus and truck lines between
  towns and to industries: stops or truck stations within reach of an
  industry's stock, depots, and new street where none joins them, found
  on the street graph first (`findPath`) and over the terrain only for
  the missing part. A road depot faces a street, its entrance 2 m short
  of a junction its build splits into the street's curve, as the
  construction tool leaves one; every game's refresh of the depot then
  snaps the entrance onto it, in the same action (`tpf3mp/apply.lua`,
  `BuildConstruction`). A separate road onto a construction's entrance
  the game refuses ("Construction Not Possible", 2026-10-29). Where the
  depot goes: it reads the streets afresh once its stops stand (another
  company's depot may have split one since), around the town out to its
  districts, or within 300 m of the industry a truck line loads at; it
  prices up to six placements on the eight likeliest streets (a town's
  away from its middle, a cargo's nearest its industry), in an order of
  its own, and builds the one that touches nothing that stands (another
  street, a track, an industry), the cheapest of those. When opening
  two branches at a shared garage it also checks both sides of the
  nearest eligible street among the six placements. The shorter
  dispatch breaks ties between equally clear and affordable sites.
  A depot clears the
  town buildings in its way and pays for them: in the fixture's towns the
  same depot cost 207,000 on open ground and up to a million among houses.
  The game says "Collision" of every depot, its own street's new halves
  counted, and builds it; the verdict's count leaves those out. Refused
  because its street changed under it (no edge left to split), it reads
  the streets again, twice at most (investigation, "Depots"). A truck
  station is priced the same way among the district's nearest streets,
  the cheapest of up to six built. Before choosing the nearest four
  streets for a terminal, it excludes company streets and those
  whose split would rebuild a configured junction on a company edge.
  Depots use the same test. A native construction quote can succeed
  even when the room would refuse the junction change.
  No construction is built whose verdict
  touches something that stands (another company's station, a street, a
  track): the game says "Collision" of it but builds it over that, as an
  AI rail depot once stood across a player's station. *Built so
  far:* a town's bus line, and a cargo's truck line from an industry that
  made it over the last year to the nearest town that needs more of it
  (the town window's cargo demand: supplied at least 10 a year short of
  what it may take), within the difficulty's reach and joined by road
  already (`findPathNodeToNode` for trucks): of the towns that need it,
  the one its trucks are reckoned to earn most carrying to, not the
  nearest, with as many trucks as what the industry makes and the town
  may take needs, four at most to start. It loads at the industry's
  own station, as players' truck lines do (build 40425: every industry
  has one, its terminals alike, each for cargo and passengers), and
  unloads at a one-platform truck station of its own within 140 m of the
  centre of the district whose buildings take the cargo. Its stops are set
  as the game's line window sets a road stop's: passengers loaded too, a
  road stop's waits, and every cargo type in its lists (the mod fills
  out the types an action leaves off). Towns, not industries: an industry
  takes its inputs only while what it makes is carried on, and trucks to
  refineries, a cement plant and a livestock farm no one carried for, or
  little, loaded nothing (investigation, "Trucks").
  The two kinds of line take turns.
- **Track and trains.** The station: a through or terminus station near
  the town's centre or the industry, turned to the route, its platforms
  as long as its trains, tested with its verdict. The route: a search over
  the 32 m terrain with costs for gradient, tight curves, water (bridges),
  buildings (it keeps out of towns where it can), other companies' track
  and streets (crossed by bridge or level crossing, never built through,
  D21), then smoothed into arcs of at least its minimum radius
  (`findDubinsPath`) within BUILDING.md's tolerances, and sent as
  `BuildTrack` actions a few hundred metres each. Signals: blocks on
  double track, passing loops on single track. Depots, then trains chosen
  by what they carry for what they cost in that year. *Built so far
  (2026-10-30):* a cargo carried to a town that needs it by train where
  the two lie at least 1.8 km apart and the AI has 6 million to spend:
  trains come first then. It reads the land around both ends (the
  driver's game answers a grid at a time: heights, water, built land,
  streets and tracks), puts a one-track cargo station of three modules by
  each (six, for a train of up to twelve wagons, where the line has more
  to carry each round than six wagons hold, and both ends have room for
  one: run 68's stone train of six carried 126 a year of the 243 its
  quarry made, 1.4 million a load, on a line that had cost eight), its
  building towards the industry or the district within its
  catchment's 150 m, on free ground the land shows, its track's end
  towards the other station. It plans by what the game charges, as a
  player reads the build tool's price (`crates/tpf3mp-ai/src/costs.rs`,
  from the game's own verdicts on test pieces; investigation, "Track
  costs"): track 53 a metre on the ground, earth for embankments and
  cuttings by the cubic metre, stone bridges dearer the higher they
  stand, tunnels dearer the deeper, a level crossing about 9,600, a
  station's module 93,000, a rail depot about a million. Before it builds
  anything it prices the whole line between the cheapest of its first
  station placements, and a line it cannot pay for, or with no route, it
  never begins: it must have half as much again as the line is reckoned
  to cost in hand, and 2.5 million for its train (run 67's line, reckoned
  at 3.3 million, left 350,000 of 13 million with its train bought). A
  cargo train's engine is then the one its train is reckoned to make most
  a year with, its price over 20 years counted, of those that haul its
  wagons loaded up the line's steepest, not the strongest its money buys.
  A passenger train is the engine that runs three coaches at
  their own speed for the least a year (its running, and its price over 20
  years), strong enough to pull them up the line's 2.5 % with half again to
  spare: run 59's AI, taking the strongest it could afford, bought an
  80 km/h freight engine of 4.04 million and 674,000 a year for 90 km/h
  coaches, six of them, 5.8 million in all and over a million a year to run
  for stations reaching 24 and 10 buildings; in 1922 the br75 of 1.97
  million and 328,000 a year runs them at 90. Then it lays the whole line
  out, still before building
  anything. It routes the line over a 40 m grid in 16 headings, turning
  22.5° at most a step and never on two steps running, off built land and
  other tracks, for the least money: going round a hill or a pond where
  that is cheaper than the earth, bridge or tunnel the straight way
  needs, keeping to the level where it can, crossing streets and never
  following them. It smooths the route into edges of about 100 m whose
  headings run on through every node, asks the game for the streets it
  crosses, and chooses every node's height for the least cost of the
  whole line, within a 2.5 % grade where it can and never steeper than
  4 % (a plant on a hill above its town; 6 %, then 7.5 %, where a line
  must clear a street too soon for 4 %, as run 66's 8.9 km line found no
  heights at all): an embankment or a cutting, a
  bridge where the ground falls away (over water always; the game builds
  one half a metre up), a tunnel where it rises at least 9 m over it, as
  the prices say. Where it meets a street it may cross on the ground it
  lays a level crossing as the track tool does: its vertex splits the
  street's edge at the street's height, the track straight through it
  and level either side (within 1 %; the game refuses one on a grade,
  "Too Much Incline"), at 35° or more, on a street no steeper than 4 %,
  clear of the street's ends, of other crossings and of its stations,
  never on a street with stops, a company's street or one by a junction
  a company's edge names. Any other street it passes over, 7.5 m clear,
  or under, 10 m down, whichever costs less, and so another railway,
  which it never crosses on the ground; a node of its line within
  20 m of a street takes the crossing's place, so no edge is too short
  for its grade. Before 1970, for a train no faster than 65 km/h, its
  bridges are trestles, cheaper and as fast as its train. Then it puts
  every piece of the planned track (normally six edges) to the game's
  verdict, still before building anything, its joins as new nodes; a
  piece the game would refuse it routes round and lays the line out
  again, and a line it cannot lay out between one pair of placements it
  lays out between others, up to three pairs, each routed round refused
  pieces four times (six pairs and eight until run 75's Normal AI laid
  one line out for five minutes, a year of a 4x game), before giving up with
  nothing built. Only then does it build its stations and, if they stand
  where it planned them, lay the track as planned, a piece at a time,
  each put to the verdict again (one through something in its way,
  "Collision", is refused though the game would build it); it keeps its
  prices in line with the game's by the verdicts' own costs. Then a rail
  depot beyond the first station, joined to its outer end: straight out
  30, 90 or 150 m, else turned 30 degrees aside at 100 m or 45 degrees at
  150 m, either way, its track to the station one edge curving from the
  station's heading to the depot's; then beside the line's own run out,
  a siding off its first node turned 30 degrees at 100 m or 45 at 150 m
  either way; then the same at the other station. A passenger line tries
  beside its run out first, kept clear of streets, its stations' outer ends
  facing into their towns (run 59: all fourteen places beyond its two
  stations' outer ends touched what stood there, twice, and its line was
  laid only between its third pair of station places, Dinnington's
  station then reaching 10 buildings where run 57's had reached 24). Its
  depot's places are put to the verdict with its track's
  pieces, before anything is built, at the stations' planned sites: a
  line with no place for a depot at either is laid out between other
  sites or given up then (straight out met a player's railway at one
  station and streets at another, and a line was given up with its
  stations and track built, 2026-10-31). The depot's track to its
  station is put to the verdict with it: in run 44 a cement railway was
  laid and its depot built before its track was refused, the line given
  up with four million spent. A depot built whose track is refused all
  the same is tried at its next place, not given up with the line. No
  station or depot is built whose verdict touches something that stands,
  as one stood across a player's station. The first train uses up to six
  wagons, twelve at long stations or three passenger coaches. It can use
  fewer if the shorter train pays better or climbs the route more reliably.
  Unwired track rules out electric engines. A line's first station
  ending within 400 m of a rail depot of its own shares that depot, its
  free end joined to the depot's track (the verdict deciding), rather
  than building another for about a million. Unless the fast-room cash
  limits above apply, a line of 2 km or more gets a passing loop for
  every 2.5 km, spaced along it after the depot is connected. Each loop
  puts a second track 5 m beside about 300 m of
  straight line on the ground (400 m for a train of twelve),
  crossing no street, on whichever side the land is free, leaving and
  rejoining the line at two of its nodes as switches; then two one-way
  signals (the path signal of its year) in one order, one for each
  direction on separate tracks. The planner verifies both exits before
  increasing capacity and checks current train prices again before
  buying. Normal and Hard also join two large towns (150 buildings or more
  each, 3 to 10 km apart, ranked by forecast fares when available, a
  pair it has not joined or given up on, known by the two towns' ids; a
  pair given up for want of a route or a station's place stays given up,
  in the memo its next driver keeps, one given up for money is tried
  again) by
  passenger train, with its stations among the towns'
  houses: since bridge version 40 the land answer marks the cells built on
  by town houses alone, which a construction may clear for their price, as
  a player puts a station in town. Its station places run from 60 m out of
  a town's centre to 600 m, on rings 20 m apart at 64 bearings, those
  reaching the most houses on foot first, the best 24 kept; a line whose
  stations would reach fewer than 8 cells of houses at either end is not
  begun. On the land read round run 58's four large towns, 16 bearings on 8
  rings found 0 to 3 places reaching enough a town, and a place 20 m off
  reached 4 where it had reached 19 (run 58 gave up both its lines so);
  the dense search finds 3 to 37 at every one, however the grid falls. The
  game counts a station's catchment as the
  town buildings by the street lanes a walk from its entrance reaches
  (`getStationCatchables`, `getStation2edgesMap`, the lanes' values stopping
  at about 150), its own street to the town's taken out of that walk; so
  the AI walks 150 m from the front's nearer end, straight to a street cell
  on its building's side, then from street cell to street cell, counting
  the cells of houses on them or beside them, its own ground left out.
  Run 57's two stations, the land read round them: Dinnington's, 24
  buildings in the game's catchment, reaches 12 cells so; Wolverton's, 32
  houses within 300 m but its own street 159 m long to the town's, none in
  the game's, reaches 1 (within 250 m straight, as before, both passed).
  No street may lie within 200 m straight out of it towards
  the line, which would have to be crossed by bridge or tunnel sooner than
  its grade climbs (the first stations among houses, in run 53, found no
  heights for their track for the streets round them): it stands at the
  built-up area's edge facing the line, the houses behind it in reach,
  its building turned to the town. A station's catchment is counted along
  the streets from its entrance (`getStationCatchables`): once its train
  runs, the AI builds each station a street 60 m along its building's
  front, 30 m off its track as the fixture player's runs (34 or 38 where the
  game finds that touching the station), its ends on the ground, joined to
  the nearest place on that side to join a town street at: a town street's
  end, a node there, or a street's middle, which it splits (the next of the
  four nearest where refused; never at a company's junction, D21), each put
  to the verdict first. Run 56's station so joined reached 24 people, those
  without a street 0 to 5; run 57's second, joined to a street's middle
  159 m off where a town street's end lay 45 m off, none. Its track may
  cross houses at about 8,000 a metre beyond
  the ground, so it keeps out of towns where it can and still leaves a
  station in town. Before, its stations stood on free ground at the towns'
  edges, reaching 4 to 27 people, and every one of its passenger trains
  lost money (runs 46 to 52: until then a passenger train waited, as a
  cargo railway still does, for its settled lines to make 90,000 a month;
  run 50 began one when its settled lines made 2,500 a month: each AI's first passenger train lost
  0.65 to 0.86 million in its first eight months in runs 46 to 49, some
  seven million with what it cost to lay, its stations at the towns'
  edges): a one-track passenger station by
  each (passenger platforms in its first row, its track in its second,
  the era's station building; sites out to 600 m from the centre, at the
  town's edge), laid out, put to trial and built as a cargo line is, its
  line loading passengers both ways, its coaches the models that carry
  the game's passengers. Its planning runs on the minds' thread in the
  driver's agent ("The brain"), a route search 5 to 25 ms on the big
  fixture and at most about 0.2 s where there is no way through, several
  back to back while a line's station sites are priced; the agent's loop
  relays on meanwhile. Still to come: double track and electrified lines.
- **Water.** Harbours where both ends touch the same water (from the
  water grid), with their street links. Ships need no route built.
- **Air.** Airfields and airports near large towns on flat enough ground,
  their street links, planes at their hangars, only for long distances.
- **Transport Fever 3's own.** Cargo trams on tram lanes and helicopters
  come once the modes above work.

Gradients, curve radii and platform lengths come from the game's
templates and are checked by verdicts; the AI keeps no copy of rules a
game patch could change. It learns what a line earns from the lines'
own income in the game's finance tables, so its estimates follow the game.

## Business preferences

A stable part of the AI seat ID selects a style. Driver handover keeps
that preference without another protocol field. Freight and passenger
specialists favour that market on two out of three ordinary surveys.
Expansion companies can grow faster after proving their lines and
covering debt. A prudent company with debt keeps five extra percentage
points of cash and limits concurrent young lines. None changes action
limits, loan terms or access to information.

## The three difficulties

The table describes the design target. Current behaviour is described
above and in [the player guide](PLAYING.md#ai-players).

| | Easy | Normal | Hard |
|---|---|---|---|
| plays like | a careful newcomer | a sound regional operator | a tycoon |
| modes | streets (bus, truck); simple trains later in the game | streets, track, water | everything: streets, track, water, air, cargo trams |
| networks | point to point, one line a route | double track with signals, passing loops, through stations | networks: hubs, transfers between lines and modes, feeder lines, multi-stop lines |
| opportunities weighed | the 5 nearest | the 20 best | every one, chains of several steps |
| projects at once | 1 | 2 | 4 |
| picks | among its best three, often not the best | the best, with a little noise | the best |
| thinks | every 2 game months | every game month | every game week |
| tunes lines | every 3 game months: adds a vehicle above 90 % load, removes one below 25 % | monthly, by load and cargo waiting | weekly, by profit per vehicle, frequency and delivery time |
| vehicles | replaced when worn out | replaced at the end of their life | replaced when a better model earns more |
| upgrades | none | streets at its stops, double track where busy | electrification, faster track, bigger stations, terraforming for a good site |
| money | no loans; keeps a 30 % reserve | borrows up to half its credit when a project returns 1.5 times the interest | borrows whenever a project beats the interest, pays back at once when not |
| other companies | leaves alone what another company serves | serves what is served badly | competes for the best flows on price, speed and delivery time, within the rules |
| extras | none | subsidies | subsidies, perks, its headquarters, prospecting |
| most actions | one per 20 s | one per 5 s | one per second |

Every difficulty plays by the rules a player plays by and sees only what a
player could see; a level never gets money, prices or knowledge a player
lacks.

## The work, in milestones

Part 5 of [PLAN.md](PLAN.md) lists these with their checkboxes.

1. **Foundations.** AI seats in the server, its log and its protocol;
   adding and removing them in both Multiplayer windows; the driver, its
   hand-over and the memo; `AiIntent`; the world reader, verdicts and
   outcomes in the mod and the bridge; `tpf3mp-ai` with its world model,
   an executor that sends one action and waits for its outcome, and a
   do-nothing AI that founds its company. Measure the verdict costs
   (investigation, "Open"). *Done when* an AI seat founds its company in
   a two-game rig room, survives its driver leaving, and costs the driver
   under 1.5 ms a frame on the big fixture.
2. **Streets, Easy.** Bus lines in towns, trucks for two-step cargo
   chains, depots, line tuning, vehicle replacement, money. *Done when*
   an Easy AI alone on a fixture runs at least five profitable lines
   after ten game years at 4x, with under 2 % of its actions refused and
   no divergence.
3. **Track.** Station sites, the terrain route, smoothing, `BuildTrack`
   pieces, signals, depots, trains; single track with passing loops, then
   double track. *Done when* a Normal AI builds and runs three
   profitable rail lines, one of them over hills or water, on two
   fixtures.
4. **Water and air.** Harbours and ships; airfields, airports and planes.
5. **Normal and Hard.** The difficulty profiles; networks with transfers;
   upgrades; competition; subsidies and perks; the ladder below.
6. **Release.** Owner playtests, tuning, and the player guide
   ([PLAYING.md](PLAYING.md)).

The AI uses only actions whose channels are enabled in a room (Part 3,
fail closed): it builds what players may build, and its milestones wait
for Part 3's lines, vehicles and stations where they need them.

## Testing

Run `cargo test -p tpf3mp-ai` for the focused suite, including
50-year regression scenarios, missing signals and driver changes.
Use the following command for the longer offline tests, including
simultaneous opponents competing for the same passengers.

```sh
cargo test --release -p tpf3mp-ai --test brain seasons:: -- --ignored --nocapture --test-threads=1
```

The small-market tests use three layouts each for two through six
towns. Districts, Hills and Valley have different streets, bank terms
and intercity demand. The tests cover a single operator and all six
starting orders with three companies. With two to four towns they
also test every pair of difficulties in both orders. A further set of
focused cases varies street positions with each demand draw.
With two or three towns a late arrival can find no work. Count inactivity
separately, reject borrowing without any deliveries, and check that
enough companies still open. Growth requires a working service, cash
above zero, all loans paid off and a gain over the last five years.
The tests also total the last twelve months of actual fares less
vehicle and facility costs. This excludes financing and purchases.
Growth alone can mask a losing year.

Each fixed layout with four or more towns has a separate check
over 480 three-company starts with a drive from the depot.
At least 80% of Easy companies, 90% of Normal and 95% of Hard
must meet both measures. Hard must lead by positive cash in
at least 70% of starts and in half the starts where it acts last.
These are offline regression checks. The in-game ladder below
uses company value.

[The network trials](../investigation/AI_NETWORKS_1.7.0.md) record
the ordinary starts and timing measurements. The
[matched comparisons](../investigation/AI_NETWORKS_1.7.0.md#small-map-results-after-the-changes)
include earlier overdrafts, missed starts and results through year 40.
The [interchange follow-up](../investigation/AI_NETWORKS_1.7.0.md#competition-at-busy-interchanges)
also checks how a missing list of rival destinations affects Hard.
The [renewal comparison](../investigation/AI_NETWORKS_1.7.0.md#keeping-the-only-bus-on-an-annual-round)
follows Easy and Hard on two-town routes through year 40.
The [asset comparison](../investigation/AI_NETWORKS_1.7.0.md#how-much-can-asset-values-change-the-order)
checks the cash rankings against a range of possible vehicle values.
Varying street positions across draws also exposed layouts that
miss the targets above.
[The earlier economic tests](../investigation/AI_ECONOMY_1.7.0.md)
describe single-company inputs, cash accounting and limits.

- **`tpf3mp-ai` on its own.** Planners on made-up terrain (a route
  around a hill, over a lake, between two towns), routes within the
  geometry tolerances, the choice between opportunities, the memo kept and
  restored, an executor that replans after a refusal.
- **The regression model** ([REGRESSION.md](REGRESSION.md)). The model
  gains towns that want passengers and industries that make and want
  cargo; AI scenarios (`ai-bus-town`, `ai-truck-chain`, `ai-driver-leaves`)
  play there in CI on all three platforms.
- **The real game.** The rig plays rooms of AIs alone on the fixtures at
  4x for 20 game years per difficulty: actions refused, divergence (none
  allowed), the driver's frame time, company value.
- **The ladder.** Easy, Normal and Hard play each other on ten seeds of
  two maps; Hard must beat Normal and Normal Easy in company value after
  25 game years in at least eight of the ten. Then the owner plays them.

## Risks

- **Builds the game refuses.** Every piece is tested with its verdict
  first, routes are sent in short pieces, and a refused piece is planned
  again from what the game said.
- **The driver's frame time.** Reads are sliced, verdicts limited to
  short pieces, one a frame and four a second at most, sharing one read
  of the street network a while; the thinking runs in the agent. The
  driver is chosen among members keeping up with the room. A verdict
  still holds a frame for the game's own `makeProposalData`, mostly 4 to
  18 ms on the big fixture, once 60 ms.
- **Game patches.** The AI checks on start that the game offers every
  function it uses, and rests, saying why, when one is missing (fail
  closed); limits come from the game's templates, not from copies.
- **Strength takes playing to tune.** The ladder runs unattended in the
  rig.
- **Players may feel crowded out.** All three levels need visible
  unmet demand before sharing a corridor. Easy can enter a busy
  two-town market or add a branch from an existing stop if its
  first service cannot meet the loan payments. No difficulty
  budgets for a third service on the same pair.
