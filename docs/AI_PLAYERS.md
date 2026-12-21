# AI players

Companies a computer plays. The room's owner adds one in the lobby, Easy,
Normal or Hard, and it plays the room's game as a player would: it founds
its company, builds streets, track, stations, harbours and airports, buys
buses, trucks, trains, ships and planes, runs lines and keeps tuning them,
borrows and pays back. It does all of it through the actions a player's
tools send, ordered by the server and applied by every game.

Decided in D32 ([DECISIONS.md](DECISIONS.md)). What the game offers and
what was measured is in
[investigation/AI_PLAYERS_2026-10-29.md](../investigation/AI_PLAYERS_2026-10-29.md);
the work is Part 5 of [PLAN.md](PLAN.md).

**Released off (1.4.0, 2026-10-31; 1.5.0).** Releases 1.4.0 and 1.5.0
carry all of this (1.5.0 adds the passenger stations among houses and the
trains sized for their lines), but a server seats no AI players unless its
operator turns them on (`--ai-players`, [OPERATIONS.md](OPERATIONS.md), "AI
players"; protocol 25 on): they are not yet good enough to play against (none of their
passenger trains has earned yet, and their bus lines do not repay their
loans). The Multiplayer windows offer them only where a server does.

**Status (2026-10-29): seats, drivers and town bus lines built.** The
first milestone is in: AI seats in the server and its log (protocol 24,
log format 11), the driver and its hand-over with the memo, the mod's
world reads and verdicts (bridge 31, `tpf3mp/ai.lua`), the AI rules every
game applies, adding and removing AI players in both Multiplayer windows,
and the `tpf3mp-ai` mind. Of the second milestone, the AI borrows to
start, and builds and runs bus lines in towns at all three difficulties: in a
two-game rig room on the big fixture (2026-10-29), a Hard, a Normal and an
Easy AI opened seven bus lines in seven minutes, each founded, borrowed
for, stopped, given a depot joined to the street and bought buses for,
with no action refused and no divergence between the games. Its trucks
carry an industry's cargo to a town that needs it: fuel and meat, in the
same rig room (2026-10-30), alike in both games. Still open in the first
milestone: a verdict holds the driver's game a frame of 15 to 20 ms on
average, the game's own verdict most of it, over its 1.5 ms budget
(investigation, "What a verdict spends"). Track, water and air are still
to come; see "The work, in milestones".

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
- The seats it is handed open their first lines twenty seconds apart,
  in the order the room lists them; each founds its company and borrows
  at once. AIs that start together weigh the same world: in runs 44 and
  45 two picked the same pair of towns at once and both built toward it,
  the second giving up with part of its line laid. Its minds tell each
  other what they are building, and none plans the same ("What a line
  earns"); until they did the seats started three minutes apart, half a
  year of a 4x game and 1.8 million of a loan's payments for the second
  (run 72).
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
- **The memo**: the AI's projects in progress, cooldowns and random seed.
  The server keeps it per seat (at most 256 KiB, written with the room's
  log), so a new driver carries on where the last one stopped.
- **Planners and an executor** (below).

### What the driver's game does

The mod, in the HUD's Lua state (`tpf3mp/ai.lua`), answers the questions
of the AIs its game drives, one after another while 1.5 ms of the frame
lasts, and at least one a frame:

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

It opens the line reckoned to bring most for its money
(`Estimate::worth`), with the vehicles its load needs, four at most to
start, each leaving its depot a share of a round after the last (three
bought at once ran one behind the other, run 63); the rest come as it
runs full. It waits for none of them: the line is open with its first,
the others are owed to it, their price laid by, and bought as their turns
come while it looks to its next line (run 68's Normal AI, waiting on a
truck line's four before anything else, planned nothing for a year of the
game with six million in hand, its loan taking 300,000 a month). A line
must be reckoned to make 50,000 a year and earn itself back in three and
a half years, and a road line is begun only with half as much again as
its reckoned cost in hand (run 68's Hard AI opened a line its stops left
it no bus for); a town's own line, with what its stops, a depot where it
has none by and its first bus are reckoned at (it began one with
150,000 until runs 72 and 73 each left a town's line without a bus).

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
A single line reckoned to pay comes before a chain, whose first leg
carries nothing until its feeders run. With money for a railway whole in
hand (10 million to spend) it looks at what a train could carry before
a bus line, every other turn: in run 69 both AIs opened a bus line first
and then found a stone railway reckoned at five million a year in fares
too dear by less than that bus line had cost. It looks at up to three
railways running, one given up after another, before its buses' turn
(run 70's first was too dear by 130,000 of its 13 million), and where a
train of twelve and its long stations alone are too dear it builds for
six. Its train is chosen by what its line is likely to cost (1.25 times
its reckoning; the line is begun only with 1.5 times in hand), and
bought with as many wagons as its money then buys. Once its track is
laid out, every piece put to the game's verdict, it adds up what the
game itself would charge: with its stations, depot and train more than
it has, the line is laid out between other station places or not built
(run 73's Normal AI reckoned a line at up to 5.5 million between its
first station places, laid it out between others through 2.6 km of
tunnel, paid 11.2 million and had nothing left for its train). Money
enough is no reason either: what the line and its train cost, as first
reckoned and again at the game's prices, must come back in its fares
within three years, 85 in 100 of them kept over its train's running
(run 75's Hard AI, two layouts too dear, laid a stone railway reckoned
at 3.6 million a year through a hill for 9.7 million, with money left
for a train of five wagons). A cargo
railway of its own left without a train gets one once it has two
million to spend. It says what each railway took of its money against
its reckoning. A station it builds by an industry must reach it, as the
game lists what stands in a station's catchment (bridge version 43),
before any track is laid: run 74's Normal AI built a quarry's station
250 m off, its train loaded nothing, and a railway of 7.3 million was
closed after a year. A train of more than six wagons may take an engine
that pulls it up half the line's grade, slowly: no engine of 1922
within its money hauled twelve loaded wagons up 2.5 %, and runs 73 and
74 ran six before stations built for twelve.

**Money on a loan is put to work.** A loan is paid back each month
whatever its lines earn (13 million over four years takes 300,000 a
month), so what it does not build on goes back to the lender: with
three million to spend it does not wait on its young lines before
another. Run 70's Normal AI, six lines young, waited with four and a
half million in hand; a year on its loan had taken all of it.

**The AI players one game drives tell each other what they are
building** (a town, a pair of towns, a cargo from its industry), and
none plans what another builds: the game shows a line only once it
stands, and in run 70 two AIs looking in the same seconds each opened a
bus line between the same two towns.

**What its lines then earn takes rounds to show.** A fare is paid where
a rider gets off, and a round between two towns takes most of a year.
Since bridge version 41 the company answer says how long a vehicle takes
round each line (the game's frequency for it) and how long ago each
vehicle was bought: a line is judged by its load and money only once its
oldest vehicle has had time for three rounds (nor sold from or closed
for losing money before: run 76's Hard AI closed a line between two
towns that had lost 15,717 in its first year, where the same line took
184,000 to 316,000 a year in runs 68 and 70), and one that earned
nothing is closed as carrying no one only after two. In run 63 (one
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
     road joins is left out of its chains for an hour. Its memo keeps each
     chain's lines (the latest 16 chains), and no line of a chain is sold
     from or closed until every line of its chain has run a tenth of its
     life (twice a line's twentieth), its cargo first made, then carried
     on; till then its lines count as settled nowhere, holding nothing
     back with their first months' losses. A chain none of whose lines
     carries anything (each past its first months, earning nothing, nothing
     aboard or waiting) is closed without waiting for its year (run 51's fuel
     railway and its crude oil trucks earned nothing for months, the railway
     losing 495,000): run 48 closed a fuel line six months in, eight minutes
     after the crude oil line feeding its refinery opened. It takes chains in turn with single lines,
     with at least 1.5 million to spend;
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
   once its new lines have their first vehicles, it replaces the most worn
   road vehicle past its life (Easy and Normal at 100 % of its lifespan,
   Hard at 90 %, as the game's vehicle window reckons it: since bridge
   version 34 the company answer says how worn each vehicle is) with the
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
   payments for each loan. It keeps four months of its
   loans' payments in hand beyond its difficulty's reserve before it spends,
   and four months of what its lines lose where they lose money together.
   It borrows to start out (a founded company has no money) what its first
   lines need: of the offers paid back over two years or more that lend 5
   to 15 million, the one that takes least a month for what it lends (a
   line between two towns takes a year to show what it earns, and a loan
   paid back over many years leaves it room); else the one at the lowest
   rate that lends 5 million or more, the smallest of equals, else the
   lowest rate of any; never a loan paid back
   within the year, whose payment no new line carries (5 million over 12
   months took 425,750 a month in the long run of 2026-10-31). A loan can
   only be paid back whole, and what it does not build on it pays interest
   on: run 52's AIs started on 27 and 23 million at 10 %, built bus lines for
   about five, all of them paying, and by 1930 stood at 13.7 and 7.1 million
   below nothing with 13.6 and 14.3 million still owed. After, only when what its
   lines earn a month beyond what its loans take covers the new loan's
   payment 3, 2 or 1.25 times over (Easy, Normal, Hard); never to pay its
   loans. While its settled lines lose money together and its lines do not
   cover its loans it starts nothing new, its upkeep selling what loses;
   settled lines that earn, if less than its loans take, it builds on with
   what it has beyond its cushion (run 47's Hard AI, 17 million in hand,
   held back because no bus network of 1923 earns 322,672 a month). A kind of line (buses,
   trucks, cargo trains, passenger trains) whose settled lines lose money
   together is passed over while the other pays, and no railway is begun
   while its railways lose; the lines it closed count, as its memo keeps
   them (the latest 16, each one's loss over its last year), and one
   train of either kind that lost money is enough. No railway of either
   kind is begun before its settled lines make 90,000 a month, what a train
   costs to run: every AI train of the long runs lost money in its first
   year, run 51's fuel train taking 146,000 against 930,000, its refinery
   fed by one crude oil truck, and its company below nothing. One passenger
   train that lost money was enough before: run 46's Hard AI closed one
   that lost 695,803 in its first eight months and planned another at once.
   It opens no new line while one, two or three of its lines (Easy,
   Normal, Hard) are too young for their money to say anything (no
   vehicle a twentieth through its life), twice as many once two or more
   of its settled lines earn together (run 52's Hard AI, opening three at a
   time, built some four lines a year, all paying), a production chain's later legs
   and buses to its own stations excepted: the long run's Hard AI opened
   nine lines in its first sixteen minutes, before any had earned, all of
   them losing, and both AIs ran below nothing.
   Flush, its lines covering its loans, it pays back the dearest loan whose
   remainder its cash covers beyond its cushion by 3 million. In the long
   run of 2026-10-30 it had borrowed whenever it ran short: 98 million at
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
  street, a track, an industry), the cheapest of those. A depot clears the
  town buildings in its way and pays for them: in the fixture's towns the
  same depot cost 207,000 on open ground and up to a million among houses.
  The game says "Collision" of every depot, its own street's new halves
  counted, and builds it; the verdict's count leaves those out. Refused
  because its street changed under it (no edge left to split), it reads
  the streets again, twice at most (investigation, "Depots"). A truck
  station is priced the same way among the district's nearest streets,
  the cheapest of up to six built. No construction is built whose verdict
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
  every piece of the planned track (about six edges each) to the game's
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
  as one stood across a player's station. Then the line, and
  its train with as many wagons as the platforms take (six at most,
  twelve at long stations; a passenger train three coaches): no electric engine, as its track has no
  catenary. A line's first station
  ending within 400 m of a rail depot of its own shares that depot, its
  free end joined to the depot's track (the verdict deciding), rather
  than building another for about a million. A line of 2 km or more
  gets a passing loop for every 2.5 km of it, spaced along it, once its
  depot is joined: each a second track 5 m beside about 300 m of
  straight line on the ground (400 m for a train of twelve),
  crossing no street, on whichever side the land is free, leaving and
  rejoining the line at two of its nodes as switches; then two one-way
  signals (the path signal of its year), each put to the verdict: one on
  the line's own track by the loop's far end passing trains on, one on
  the loop's track by its near end passing them back, so each direction
  keeps to its own track and waits at its exit for the single track
  ahead. A refused loop or signal is skipped. A line whose trains leave a
  trainload (60) of cargo or passengers waiting gets another train at its
  rail depot, up to one more than its signalled loops (n loops pass n + 1
  trains on single track): its first train's engine where the year still
  offers it, with as many of its cargo's roomiest wagons as the platforms
  take. Normal and Hard also join two large towns (150 buildings or more
  each, 3 to 10 km apart, the most people for the fewest kilometres, a
  pair it has not joined or given up on, known by the two towns' ids; a
  pair given up for want of a route or a station's place stays given up,
  in the memo its next driver keeps, one given up for money is tried
  again) by
  passenger train, in turn with buses, its stations among the towns'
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

## The three difficulties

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
- **Players may feel crowded out.** Easy and Normal leave what others
  serve well alone; only Hard competes for it, and only by the rules.
