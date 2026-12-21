# AI company finances for v1.7.0

Offline Windows run on 2026-12-21. The candidate kept cash nonnegative
in **90 of 90** starts. The comparison build did so in **84 of 90**.
We used the same synthetic economy on both builds. This tests the AI's
decisions. Profitability in an ordinary game on Steam 40464 remains open.

## What changed in play

- A company waits for its opening turn before taking a loan. Before committing
  to a route it budgets for construction, vehicles, upkeep and the gap
  between receipts. It can start with a smaller fleet.
- The planner prices both stations, track, depot and connection before
  laying a railway. It compares loaded journeys and platform lengths.
  One regression proposed twelve wagons even though annual locomotive
  costs alone exceeded the available fares. The candidate rejects it.
- Repeated looks at a single queue used to turn one bus into three before
  the first fare. The AI now waits for its planned departures and for
  evidence that extra vehicles can earn money. A long freight service
  can survive a year between receipts while carrying a load.
- During development Easy opened buses first on the ridge, then had too
  little left for a train. Its first freight income came in month 122,
  after its 48-month loan had ended. Surveying rail first while keeping
  its purchase reserve moved that receipt to month 8 on seed 2.

## Cash and service

Each row represents ten independent 50-year runs. Balances are medians
in millions of game currency. Solvency requires a fare and no negative
balance after purchases, loan debits or monthly settlements.

| Scenario | Level | Solvent before | Solvent now | Cash before at 25 | Cash now at 25 | Cash now at 50 |
|---|---|---:|---:|---:|---:|---:|
| Passenger | Easy | 9 | 10 | 29.2 | 29.6 | 63.0 |
| Passenger | Normal | 10 | 10 | 59.6 | 62.2 | 130.7 |
| Passenger | Hard | 10 | 10 | 57.1 | 63.5 | 131.7 |
| Long haul | Easy | 7 | 10 | 112.9 | 130.6 | 281.7 |
| Long haul | Normal | 10 | 10 | 143.8 | 166.9 | 355.3 |
| Long haul | Hard | 10 | 10 | 70.2 | 167.4 | 355.0 |
| Early rail on a ridge | Easy | 10 | 10 | 118.4 | 123.8 | 260.4 |
| Early rail on a ridge | Normal | 10 | 10 | 150.9 | 157.5 | 332.7 |
| Early rail on a ridge | Hard | 8 | 10 | 142.0 | 160.9 | 334.5 |

The largest comparison shortfall was 691,872. The model lets an
overdrawn company continue, so a good ending balance alone can hide a
failed start. Both builds paid off all debt by year 50. All candidate
runs grew cash between years 25 and 50 and again between years 45 and 50.
The smallest increase in that final five-year window was 5,957,493.

At year 50, 16 of 30 long-haul comparison companies and all 30 candidates
still had a railway with a vehicle assigned. All 30 ridge companies did on
each build. Every candidate freight company had positive rail operating
income after upkeep over the final five years. Capital outlays are counted
in company cash and excluded from that operating figure.

Hard ended year 25 with more cash than Normal, and Normal more than Easy,
on each of the 30 matched seeds. The margins can be small. By year 50,
median long-haul cash for Hard was slightly lower than Normal. The
[ladder](../docs/AI_PLAYERS.md#testing) measures company value in shared
games with real competition. Its result remains unknown.

## Reproducing the candidate

```sh
cargo test --locked -p tpf3mp-ai
cargo test --locked -p tpf3mp-ai --test brain fifty_years_from_empty_company -- --ignored --nocapture
```

The first command includes one long regression per scenario. The second
runs all 90 cases. A `sample` row records scenario, difficulty, seed,
first fare month, minimum cash, cash at years 25 and 50, lines, vehicles,
first rail fare month, final five-year rail operating income and final
five-year cash change. A first fare month of zero means none. Set
`TPF3MP_AI_TRACE=1` for opening decisions and balances.

The comparison used the AI sources at `50918d72`, after merging
`main` at `0b9caf79` into `feat/ai-economics`. It includes the corrected
loan payments. A separate local test crate linked that AI to the current
bridge and protocol types and the same [stand-in world](../crates/tpf3mp-ai/tests/brain.rs)
and [monthly simulation](../crates/tpf3mp-ai/tests/brain/seasons.rs).
A data collector called the same simulation for each input so it could
record all deficits. The new strategy-only unit test was excluded from
that scratch crate. The older AI never asks the new bus path question.
An earlier experiment treated every full bus as evidence of a queue.
The comparison above counts only riders or goods actually left behind
after a delivery, on both builds.

## Inputs and limits

- Each AI seat starts with zero cash, no company and no assets. It must
  found, borrow, build and run its own lines. The test drives the Rust
  brain at 1x for 600 months of a 1,461-second year. Loan instalments
  precede delivery receipts. The last instalment settles rounding.
- Four towns share a synthetic road network. Ten seeds change trip demand,
  traffic timing, market share and the seat's preference. Each difficulty
  sees the same inputs for a given seed. The passenger case offers loans
  of 5 million over 12 months, 6 million over 36 and 23 million over 168.
  The two mixed cases add a 13 million, 48-month offer with a 5% full-term
  charge, a mill producing 243 units and annual demand of 180 to 234.
- The simulation pays only on timed deliveries. It caps loads by available
  demand and vehicle capacity. Round times are independent of the planner.
  The long-haul case uses 20-unit wagons and 1,120 to 1,912 seconds per
  round. The ridge adds 22 m of elevation and uses a 1922 Mogul, 10-unit
  wagons and 700 to 1,006 seconds per round. An assumed 120,750 per year
  per ridge railway brings one six-wagon train to about 430,000 per year,
  informed by [run 68](AI_PLAYERS_2026-10-29.md). The cost split and
  timings are test inputs.
- The model aggregates vehicles by line, uses fixed prices and timetables
  and approximates wear. It has no congestion feedback, rival companies,
  economic growth, changing vehicle catalogue or actual construction
  engine. These are three scenarios on related geometry. No game was
  launched for this run.

## Game checks still needed

When game testing is authorized, follow the [local rig guide](../docs/GAME_TESTING.md).
Start from ordinary new games with no gifted money or infrastructure.
Record monthly cash, debt, delivered freight, actual round times and
running costs. Inspect both directions at bus stops, walking access,
cargo catchments, slopes, junctions and failed construction. Check
driver handover, replica agreement and the 1.5 ms world-read budget.
Run the multiplayer company-value ladder over ten seeds on each of two
maps and follow the services through fleet replacement. Keep AI servers
opt-in pending those results.
