//! The brain's rail lines (docs/AI_PLAYERS.md, "Track and trains"): a
//! cargo carried by train from the industry that makes it to a town that
//! needs it, where the two are too far apart for trucks to pay. It chooses
//! its train's wagons, reads the land around both ends and prices the line
//! as the game would ([`crate::costs`]) before it builds anything, then
//! chooses the train its money leaves room for. It puts a one-track cargo
//! station by each end, asks the game for the streets its route crosses,
//! lays out its track for the least cost (around, over or under, level
//! crossings where it meets a street on the ground), lays it a piece at a
//! time, each put to the game's verdict and routed round where the game
//! refuses one, puts a rail depot beyond the first station joined to its
//! track, opens the line and buys a train onto it. Every step is confirmed
//! by reading the world again.

use std::time::Instant;

use tpf3mp_bridge::ai::{
    AiCompany, AiDepot, AiIndustry, AiLand, AiModel, AiQuestion, AiRailPath, AiStreet, AiTown,
};
use tpf3mp_proto::{
    BoundedVec, Text,
    action::{
        Action, AssignLine, BuyVehicle, ConsistPart, ConstructionRef, CreateLine, Fraction,
        LineData, LineId, LineStop, LoadMode, Pos, ResName, Resolve, StationId, StopRules,
        Terminal, TownId, TrackBuild, VehicleId, Vertex,
    },
};

use super::{Brain, CONFIRM_TRIES, GIVE_UP_FOR, Out, SETTLE, Stage, cargo_name, route_key, tint};
use crate::{
    chain::{Leg, Taker},
    costs::{self, Prices},
    econ, haul, money, place,
    place::P,
    rail::{self, Land, Node, Piece, Station},
};

/// The least distance a cargo goes by train, in metres, and the least
/// money a rail line is begun with: two stations and a depot cost about
/// 1.6 million in the 1920s, a train about 1 to 3, flat track 53 a metre.
pub const RAIL_FROM: f64 = 1_800.0;
pub const RAIL_MONEY: i64 = 6_000_000;
/// The modules of each station it builds.
const STATION_MODULES: i32 = 3;
/// What a line may cost over what it was reckoned at before anything was
/// built, and what a train costs: both kept in hand before a line is begun.
const LINE_OVERRUN: f64 = 1.5;
const TRAIN_RESERVE: f64 = 2_500_000.0;
/// What a line is likely to cost over what it was reckoned at, for its
/// train's choosing: run 73's took 1.17 times its reckoning, its loan's
/// payments over the building counted in.
const TRAIN_OVERRUN: f64 = 1.25;
/// What a track is likely to cost over the game's own prices for its
/// pieces before anything is built: its joins, and what changes meanwhile.
const TRIAL_OVERRUN: f64 = 1.1;
/// The years within which a railway's fares must bring back what it and
/// its train cost, and the share of its fares it keeps over its train's
/// running (run 68's stone train: 2.82 million a year for 0.43).
const RAIL_PAYBACK: f64 = 3.0;
const FARES_KEPT: f64 = 0.85;

/// The most pairs of station placements a line is laid out between before
/// it builds anything: three, each routed round refused pieces
/// [`REPLANS`] times, some fifteen layouts of five seconds each. With six
/// pairs and eight rounds run 75's Normal AI laid a line out for five
/// minutes, a year of a 4x game and 3.6 million of its loan's payments.
const SITE_PAIRS: u32 = 3;
/// The most places kept for each of a passenger line's stations, those
/// reaching the most people on foot: a refused station tries the next, and
/// a town's dense search ([`rail::PASSENGER_BEARINGS`]) finds hundreds.
const PASSENGER_PLACES: usize = 24;
/// How far the game's prices may stand from the AI's before it doubts its
/// reading of them.
const SCALE_RANGE: (f64, f64) = (0.25, 8.0);
/// The rings around an industry, and a town's district centre, its
/// stations are tried on, in metres from the place: the station's cargo
/// catchment reaches 150 m from its building (`main_building_1_cargo`).
const MAKER_RINGS: [f64; 3] = [150.0, 200.0, 250.0];
const TOWN_RINGS: [f64; 4] = [120.0, 180.0, 260.0, 340.0];
/// The rings a passenger station is tried on around its town's centre, 60
/// to 600 m out, [`rail::PASSENGER_RING_STEP`] apart: in among its houses,
/// which it may clear, and out to its edge, those reaching the most houses
/// on foot first (`rail::sites`).
fn passenger_rings() -> Vec<f64> {
    (0..)
        .map(|k| 60.0 + rail::PASSENGER_RING_STEP * f64::from(k))
        .take_while(|r| *r <= 600.0)
        .collect()
}
/// How many times a line is routed round pieces the game refused.
pub const REPLANS: u32 = 4;
/// Around a refused piece's middle the land is taken as built on, in
/// metres.
pub const REFUSED_REACH: f64 = 70.0;
/// The game's numbers for trains (`TransportMode.TRAIN`), as lines list
/// modes, and the mode's name.
pub const TRAIN_MODE: u16 = 7;
pub const TRAIN: &str = "TRAIN";
/// Passengers as the game names them among its cargo (cargo 0, class
/// PASSENGERS): a train's coaches are the models that carry them.
pub const PASSENGERS: &str = "::/cargos/passengers/passengers.cargo";
/// The most wagons a train pulls.
pub const WAGONS_MOST: usize = 6;
/// The wagons of a long cargo train and the modules of its stations, where
/// its cargo is more than a train of [`WAGONS_MOST`] carries: run 68's
/// stone train of six carried 126 a year of the 243 its quarry makes, 1.4
/// million a load, on a line that had cost eight.
pub const WAGONS_LONG: usize = 12;
const STATION_MODULES_LONG: i32 = 6;
/// The coaches a passenger train starts with, rather than as many as its
/// platforms take: run 59's two stations reached 24 and 10 town buildings,
/// and its train of six cost 1.76 million in coaches and 0.37 a year to run
/// them. More riders than seats fill a line, which its upkeep sees.
pub const PASSENGER_COACHES: usize = 3;
/// The years a vehicle's price is spread over when weighing what it costs a
/// year, beside its running: a bus's 20.
pub const PRICE_YEARS: i64 = 20;

/// Whether `engine` pulls `coaches` of `coach` up [`rail::MAX_GRADE`] with
/// half again to spare: its tractive effort, in kN, against gravity's pull
/// along the grade on the train's weight, in tonnes.
#[allow(clippy::cast_precision_loss)]
fn pulls(engine: &AiModel, coach: &AiModel, coaches: usize) -> bool {
    let tonnes = f64::from(engine.weight) + coaches as f64 * f64::from(coach.weight);
    f64::from(engine.tractive) >= 1.5 * tonnes * 9.81 * rail::MAX_GRADE
}

/// The engine for a passenger train of `coaches` of `coach`, of `engines`,
/// within `money`: not electric (its track has no catenary), strong enough
/// to pull them ([`pulls`]); the fastest train it makes, no faster than its
/// coaches run, and of those the cheapest a year, its running and its price
/// over [`PRICE_YEARS`]. Run 59's AI, taking the strongest engine it could
/// afford, ran an 80 km/h freight engine of 4.04 million and 674,000 a year
/// before its 90 km/h coaches, where one of 1.97 million and 328,000 a year
/// ran them at their speed.
#[allow(clippy::cast_possible_wrap)]
pub fn passenger_engine<'a>(
    engines: &'a [AiModel],
    coach: &AiModel,
    coaches: usize,
    money: i64,
) -> Option<&'a AiModel> {
    let n = coaches as i64;
    engines
        .iter()
        .filter(|m| m.power > 0 && !m.electric)
        .filter(|m| m.price + n * coach.price <= money)
        .filter(|m| pulls(m, coach, coaches))
        .max_by_key(|m| {
            (
                m.speed.min(coach.speed),
                -(m.running + m.price / PRICE_YEARS),
            )
        })
}
/// How much a cargo line reckoned to take `fares` a year over `distance`
/// metres has to carry each round of a train of the 1920s (75 km/h; run
/// 68: 693 s round 5.9 km, 766 s by this).
fn a_round(fares: f64, distance: f64) -> f64 {
    let rounds = econ::Runs {
        capacity: 0.0,
        speed: 75.0,
        price: 0.0,
        running: 0.0,
        rail: true,
    }
    .rounds(distance);
    fares / (distance.max(1.0) * econ::CARGO_FARE) / rounds
}

/// Whether `a_round` to carry is more than a train of [`WAGONS_MOST`]
/// wagons holding `capacity` each takes: a long train then, and stations
/// for it.
#[allow(clippy::cast_precision_loss)]
fn long_train(a_round: f64, capacity: u32) -> bool {
    capacity > 0 && a_round > WAGONS_MOST as f64 * f64::from(capacity)
}

/// Whether `engine` hauls `wagons` of `wagon` loaded up
/// [`rail::MAX_GRADE`]: its tractive effort, in kN, against gravity's pull
/// along the grade on the train's weight, a tonne counted for each unit a
/// wagon carries. A weaker engine climbs slowly; it does not stall: a
/// train longer than [`WAGONS_MOST`] is let climb at half that grade's
/// pull, since twice the load is worth more than its slow hills. No
/// engine of 1922 within an AI's money hauled twelve loaded wagons up
/// 2.5 %, and runs 73 and 74 ran six behind stations built for twelve.
#[allow(clippy::cast_precision_loss)]
fn hauls(engine: &AiModel, wagon: &AiModel, wagons: usize) -> bool {
    let tonnes = f64::from(engine.weight)
        + wagons as f64 * (f64::from(wagon.weight) + f64::from(wagon.capacity));
    let grade = if wagons > WAGONS_MOST {
        rail::MAX_GRADE / 2.0
    } else {
        rail::MAX_GRADE
    };
    f64::from(engine.tractive) >= tonnes * 9.81 * grade
}

/// The engine for a cargo train of `wagons` of `wagon` over `distance`
/// metres, of `engines`, within `money`: not electric, strong enough to
/// haul them loaded ([`hauls`]), and of those the one
/// its train is reckoned to make most a year with, its price spread over
/// [`PRICE_YEARS`] ([`econ::cargo`]): a faster train makes more rounds, a
/// dearer one costs more to buy and run. `units` is what there is to carry
/// a year (0: as much as it carries). Run 67's AI, taking the strongest
/// engine the rest of its money bought, had 350,000 left of 13 million with
/// its first train on its line, four months of its loan's payments short.
#[allow(clippy::cast_precision_loss)]
pub fn freight_engine<'a>(
    engines: &'a [AiModel],
    wagon: &AiModel,
    wagons: usize,
    money: i64,
    units: f64,
    distance: f64,
) -> Option<&'a AiModel> {
    let n = wagons as f64;
    let made = |m: &AiModel| {
        let runs = econ::Runs {
            capacity: n * f64::from(wagon.capacity),
            speed: f64::from(m.speed.min(wagon.speed.max(1))),
            price: m.price as f64 + n * wagon.price as f64,
            running: m.running as f64 + n * wagon.running as f64,
            rail: true,
        };
        let carried = if units > 0.0 { units } else { f64::MAX / 1e6 };
        let line = econ::cargo(carried, distance, runs, 1, 0.0);
        line.profit() - runs.price / PRICE_YEARS as f64
    };
    engines
        .iter()
        .filter(|m| m.power > 0 && !m.electric)
        .filter(|m| m.price + wagons as i64 * wagon.price <= money)
        .filter(|m| hauls(m, wagon, wagons))
        .max_by(|a, b| made(a).total_cmp(&made(b)))
}

impl Brain {
    /// Choose the next train from the current public catalogue. An earlier
    /// engine may have disappeared or become expensive. A busy station alone
    /// cannot justify a train that loses money even on a full round.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn additional_train<'a>(
        &self,
        id: LineId,
        engines: &'a [AiModel],
        cars: &'a [AiModel],
        previous: &ResName,
    ) -> Option<(&'a AiModel, &'a AiModel, usize)> {
        let company = self.company.as_ref()?;
        let line = company.lines.iter().find(|l| l.id == id)?;
        let long = self.memo.long.contains(&id.0);
        let passengers = self.kind_of(line) == super::Kind::Passengers;
        let money = self.spendable();
        let station = |s: &StationId| {
            company
                .stations
                .iter()
                .find(|st| st.id == *s)
                .map(|st| P::of(st.pos))
        };
        let distance = station(line.stops.first()?)?.flat_distance(station(line.stops.last()?)?);
        let modules = if long {
            STATION_MODULES_LONG
        } else {
            STATION_MODULES
        };
        // Three coaches protect an unproven opening. A paid service with a
        // queue can fill a longer train without paying for another engine.
        let most = if passengers && line.vehicles.is_empty() {
            PASSENGER_COACHES
        } else if long {
            WAGONS_LONG
        } else {
            WAGONS_MOST
        };
        let platform = f64::from(modules) * rail::MODULE * 10.0;
        let fare = distance
            * if passengers {
                econ::PASSENGER_FARE
            } else {
                econ::CARGO_FARE
            };
        let loads = if passengers { 2.0 } else { 1.0 };
        let mut best = None;
        let mut top = f64::NEG_INFINITY;
        for engine in engines
            .iter()
            .filter(|m| m.power > 0 && !m.electric && m.price >= 0 && m.speed > 0)
        {
            for car in cars
                .iter()
                .filter(|m| m.capacity > 0 && m.power == 0 && m.price >= 0 && m.speed > 0)
            {
                for n in 1..=most {
                    let count = n as f64;
                    let price = engine.price as f64 + count * car.price as f64;
                    if price > money as f64
                        || f64::from(engine.length) + count * f64::from(car.length.max(1))
                            > platform
                    {
                        break;
                    }
                    if passengers
                        && !line.vehicles.is_empty()
                        && n > 1
                        && (count - 1.0) * f64::from(car.capacity) >= f64::from(line.waiting)
                    {
                        break;
                    }
                    if !(if passengers {
                        pulls(engine, car, n)
                    } else {
                        hauls(engine, car, n)
                    }) {
                        continue;
                    }
                    let runs = econ::Runs {
                        rail: true,
                        price,
                        capacity: count * f64::from(car.capacity),
                        speed: f64::from(engine.speed.min(car.speed)),
                        running: engine.running as f64 + count * car.running as f64,
                    };
                    // Include observed waiting and grades. Do not promise
                    // faster trips than the catalogue train could manage.
                    let round = f64::from(line.round).max(econ::YEAR / runs.rounds(distance));
                    let income = runs.capacity * loads * fare * econ::YEAR / round;
                    // Require the consist to repay its cost even when a
                    // working line earns less per train than a perfect run.
                    let supported = line
                        .income
                        .filter(|_| !line.vehicles.is_empty())
                        .map_or(income, |receipts| {
                            income.min(receipts as f64 / line.vehicles.len() as f64)
                        });
                    if supported <= runs.running
                        || price > RAIL_PAYBACK * (supported - runs.running)
                    {
                        continue;
                    }
                    let profit = income - runs.running;
                    let score = profit - price / PRICE_YEARS as f64;
                    if score > top || (score.total_cmp(&top).is_eq() && &engine.model == previous) {
                        best = Some((engine, car, n));
                        top = score;
                    }
                }
            }
        }
        best
    }
}

/// A rail stop's waits, in the game's seconds in millionths: as the game's
/// line window sets a rail stop's (`line_util.tl`, `makeNewStop`).
pub const RAIL_MAX_WAIT: i64 = 600_000_000;
pub const RAIL_EXTRA_WAIT: i64 = 60_000_000;

/// A station of a rail line once built: where it stands, the room's id
/// for it, and the end its line leaves from with the heading out of it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Built {
    pub station: Station,
    pub id: StationId,
    pub end: P,
    pub heading: f64,
}

/// A rail line it is building.
#[derive(Debug, Clone)]
pub(super) struct RailProject {
    pub cargo: ResName,
    pub from: AiIndustry,
    pub to: Taker,
    pub land: Land,
    /// Station placements still to try: by the industry, then the town.
    pub tries: [Vec<Station>; 2],
    pub built: [Option<Built>; 2],
    /// The prices it plans by.
    pub prices: Prices,
    /// What it reckoned the line costs before its train, from its first
    /// placements, before building anything.
    pub estimate: f64,
    /// What its fares were reckoned to come to a year when it was chosen
    /// (0: not reckoned).
    pub fares: f64,
    /// Its stations' track modules, and the most wagons its train has.
    pub modules: i32,
    pub wagons_most: usize,
    /// Company balance at the start of construction. Even in the same
    /// year, the change includes earnings and payments on unrelated lines.
    pub money_before: Option<i64>,
    /// What the game would charge for its track as laid out, its pieces'
    /// verdicts together, before anything is built.
    pub trialled: i64,
    /// Quoted station pair, depot, and its connector for this layout.
    pub facilities: [i64; 4],
    /// The route being laid out: its nodes on the ground, the street runs
    /// it crosses still to ask the game about, and the streets named.
    pub aligned: Vec<Node>,
    pub runs: Vec<(P, u32)>,
    pub streets: Vec<AiStreet>,
    pub nodes: Vec<Node>,
    pub pieces: Vec<Piece>,
    pub piece: usize,
    /// Revert to short sections for this layout after a failed long trial.
    pub short_orders: bool,
    pub replans: u32,
    /// Pairs of station placements it laid the line out between.
    pub pairs_tried: u32,
    /// The station placements its track was laid out for, before they
    /// were built.
    pub planned: Option<[P; 2]>,
    /// The depot and where its track joins, once sent and seen.
    pub depot: Option<(Pos, P)>,
    pub line: Option<LineId>,
    pub wagons: Vec<AiModel>,
    pub engines: Vec<AiModel>,
    /// The train it chose before it built anything: engine and wagon.
    pub train: Option<(AiModel, AiModel)>,
    /// A rail depot of its own another line built, by its first station,
    /// that this line shares.
    pub share: Option<AiDepot>,
    /// Its passing loops: each one's first node of the line it runs beside,
    /// and its side.
    pub looped: Vec<(usize, f64)>,
    /// One site kept for later when opening under debt pressure.
    pub deferred: Vec<(usize, f64)>,
    /// How many of them have both their signals.
    pub signalled: u8,
    /// It carries passengers between two towns, not a cargo: `from` stands
    /// for the first town, `cargo` is [`PASSENGERS`].
    pub passengers: bool,
    /// What its memo knows it by, served or given up on: a cargo's route
    /// key, or the two towns' pair ([`passenger_key`]).
    pub key: u32,
    /// Where its depot is tried at the station it tries now, as an index
    /// into [`rail::DEPOT_TRIES`] ([`rail::depot_spot`]); and the heading its track runs into
    /// the depot it built at, for the track that joins it.
    pub depot_far: usize,
    pub depot_into: f64,
    /// The station and place its depot's trial passed at, where its depot
    /// is tried first once its stations stand.
    pub depot_plan: Option<(usize, usize)>,
    /// The places a passenger station's own street may join the town's
    /// streets at, the nearest first ([`rail::FRONT_JOINS`] of them).
    pub front_joins: Vec<place::Join>,
}

/// Whether a rail line was given up for something the land decides: no
/// route, no place for a station or depot, track refused over and over.
pub fn lasting(why: &str) -> bool {
    why.starts_with("found no route")
        || why.starts_with("found no place")
        || why.contains("refused too often")
}

/// The key a passenger line between two towns goes by: the pair of their
/// ids, either way round, with the top bit set as a cargo route's. Not a
/// district centre's place, which moves as a town grows: the Hard AI chose
/// the towns of its first passenger line again three minutes after it
/// opened (2026-10-30, run 40).
pub fn passenger_key(a: TownId, b: TownId) -> u32 {
    let (low, high) = if a.0 <= b.0 { (a.0, b.0) } else { (b.0, a.0) };
    // FNV-1a: the same in every driver's agent.
    let mut h: u32 = 0x811c_9dc5;
    for byte in low
        .to_le_bytes()
        .into_iter()
        .chain(high.to_le_bytes())
        .chain(PASSENGERS.bytes())
    {
        h ^= u32::from(byte);
        h = h.wrapping_mul(0x0100_0193);
    }
    h | 0x8000_0000
}

struct Choice {
    engine: AiModel,
    car: AiModel,
    count: usize,
    profit: f64,
    score: f64,
    reserve: f64,
    round: f64,
}

impl RailProject {
    /// Compare complete consists on the priced alignment, before committing
    /// either station. Nominal speed and market size alone cannot tell us
    /// how much this particular locomotive can deliver.
    #[allow(clippy::cast_precision_loss)]
    fn choose_train(
        &self,
        company: &AiCompany,
        budget: i64,
        uncommitted: i64,
        build_seconds: f64,
    ) -> Result<Choice, &'static str> {
        let infrastructure = self.trialled as f64 * TRIAL_OVERRUN
            + self
                .prices
                .stations_and_depot(self.modules)
                .max(self.facilities.iter().map(|&v| v as f64).sum());
        let direct = P::of(self.from.pos).flat_distance(P::of(self.to.pos()));
        let distance = self
            .planned
            .map_or(direct, |[a, b]| direct.min(a.flat_distance(b)));
        let price_per_unit = if self.passengers {
            econ::PASSENGER_FARE
        } else {
            econ::CARGO_FARE
        };
        let most = if self.passengers {
            PASSENGER_COACHES
        } else {
            self.wagons_most
        };
        let delivery = if self.passengers {
            None
        } else {
            let seconds = self
                .from
                .outputs
                .iter()
                .find(|o| o.cargo == self.cargo)
                .and_then(|o| o.delivery_seconds)
                .filter(|&s| s > 0)
                .ok_or("could not see the cargo's delivery time")?;
            Some(f64::from(seconds))
        };
        let mut best: Option<Choice> = None;
        let mut reason = "found no train for the grades and platforms";
        let mut affordable = false;
        let mut viable = false;
        for engine in self.engines.iter().filter(|e| e.power > 0 && !e.electric) {
            for car in &self.wagons {
                let room = f64::from(self.modules) * rail::MODULE * 10.0 - f64::from(engine.length);
                for count in (1..=most).rev() {
                    let n = count as f64;
                    if f64::from(car.length.max(1)) * n > room {
                        continue;
                    }
                    let price = engine.price as f64 + n * car.price as f64;
                    let capital = infrastructure + price;
                    if capital > budget as f64 {
                        if !affordable {
                            reason = "found its track too dear";
                        }
                        continue;
                    }
                    affordable = true;
                    let Some(trip) = haul::journey(
                        &self.nodes,
                        engine,
                        car,
                        u32::try_from(count).unwrap_or_default(),
                        self.passengers,
                    ) else {
                        continue;
                    };
                    // The priced nodes end at the platform throats. Include
                    // both approaches at half speed and some headroom for
                    // signals and loading. Run 76 took longer still.
                    let approaches = f64::from(self.modules) * rail::MODULE * 2.0 * 3.6
                        / f64::from(engine.speed.min(car.speed).max(1));
                    let round = (trip.round + 2.0 * approaches) * 1.10;
                    // A single train opens the route. Allow the mean
                    // wait for its next call as well as the loaded run.
                    let first_seconds = (trip.outbound + approaches) * 1.10;
                    if delivery.is_some_and(|seconds| first_seconds + round * 0.5 > seconds) {
                        if !viable {
                            reason = "cannot deliver this cargo in time by train";
                        }
                        continue;
                    }
                    let running = engine.running as f64 + n * car.running as f64;
                    let loads = if self.passengers { 2.0 } else { 1.0 };
                    let limit = n * f64::from(car.capacity) * loads * econ::YEAR / round
                        * distance
                        * price_per_unit;
                    // Legacy passenger surveys may lack destination counts.
                    // Freight always has a bound from the public cargo market.
                    let fares = if self.fares > 0.0 {
                        limit.min(self.fares)
                    } else {
                        limit
                    };
                    let profit = fares - running;
                    if profit <= 0.0 || (self.fares > 0.0 && capital > profit * RAIL_PAYBACK) {
                        if !viable {
                            reason = "found its line not worth its price after running costs";
                        }
                        continue;
                    }
                    viable = true;
                    let opening = money::Opening {
                        build_seconds,
                        first_seconds,
                        round_seconds: round / loads,
                        annual_fares: fares,
                        annual_running: running,
                        vehicles: 1,
                        departure_gap: 0.0,
                    };
                    // A loaded route can take longer than the timetable.
                    // If construction itself occupies a year, allow half a
                    // round more for each delivery without crediting extra
                    // fares for a longer trip.
                    let reserve = if build_seconds >= econ::YEAR && !company.owed.is_empty() {
                        money::Opening {
                            first_seconds: opening.first_seconds * 1.5,
                            round_seconds: opening.round_seconds * 1.5,
                            annual_fares: opening.annual_fares / 1.5,
                            ..opening
                        }
                        .reserve(company)
                    } else {
                        opening.reserve(company)
                    };
                    if capital + reserve > uncommitted as f64 {
                        reason =
                            "cannot cover payments before its first fare and the next delivery";
                        continue;
                    }
                    let score = profit - price / PRICE_YEARS as f64;
                    if best.as_ref().is_none_or(|b| score > b.score) {
                        best = Some(Choice {
                            engine: engine.clone(),
                            car: car.clone(),
                            count,
                            profit,
                            score,
                            reserve,
                            round,
                        });
                    }
                }
            }
        }
        best.ok_or(reason)
    }

    /// The edges of line each of its passing loops runs beside: room for
    /// its train.
    pub fn loop_edges(&self) -> usize {
        if self.modules == STATION_MODULES_LONG {
            rail::LOOP_EDGES_LONG
        } else {
            rail::LOOP_EDGES
        }
    }

    /// Each station's line end and the heading out of it, towards the
    /// place the other serves: as built, or as planned at its first
    /// placement.
    fn end(&self, end: usize) -> Option<(P, f64)> {
        if let Some(b) = self.built[end] {
            return Some((b.end, b.heading));
        }
        let other = P::of(if end == 0 {
            self.to.pos()
        } else {
            self.from.pos
        });
        Some(self.tries[end].first()?.ends_toward(other).0)
    }

    fn loop_paths(&self, lp: usize, year: i32) -> Option<rail::LoopPaths> {
        let (k, side) = *self.looped.get(lp)?;
        rail::LoopPaths::new(&self.nodes, k, self.loop_edges(), side, year)
    }

    fn describe(&self) -> String {
        format!(
            "a rail line carrying {} from {} to {}",
            cargo_name(self.cargo.as_str()),
            self.from.name.as_str(),
            self.to.name()
        )
    }
}

/// Where a rail line stands.
#[derive(Debug, Clone)]
pub(super) enum RailStage {
    /// Reading the land around both ends, a tile at a time.
    Land,
    /// Asking the game for the streets its route crosses, a run at a time.
    Streets,
    /// Price both station buildings before the first can be placed.
    StationTrial {
        end: usize,
    },
    /// Asking the verdict on the next placement of station `end` (0 by the
    /// industry, 1 in the town).
    StationVerdict {
        end: usize,
    },
    /// A station sent: reading until it stands.
    StationBuilt {
        end: usize,
        tries: u32,
    },
    /// Asking the verdict on a piece of its track before anything is
    /// built: the pieces' joins to its stations and to each other as new
    /// nodes.
    Trial {
        piece: usize,
    },
    /// Then the verdict on its depot at place place ([`rail::depot_spot`])
    /// beyond station end's planned site, before anything is built: a line
    /// with no place for a depot at either station is laid out elsewhere or
    /// given up then, not once its stations and track stand.
    DepotTrial {
        end: usize,
        place: usize,
    },
    /// Then the verdict on that depot's track to the station's planned end,
    /// before anything is built: the long run's cement railway was laid,
    /// its depot built, and the depot's track refused, the line given up
    /// with four million spent (run 44, 2026-10-31).
    LinkTrial {
        end: usize,
        place: usize,
    },
    /// Asking the verdict on the next piece of track.
    PieceVerdict,
    /// A piece sent: reading before the next.
    PieceBuilt {
        tries: u32,
    },
    /// Asking the verdict on the track from the first station's free end
    /// to the join of a rail depot of its own it shares, then reading until
    /// that end is taken.
    ShareVerdict,
    ShareBuilt {
        tries: u32,
    },
    /// Asking the verdict on a depot beyond station `end`'s other end.
    DepotVerdict {
        end: usize,
    },
    DepotBuilt {
        end: usize,
        tries: u32,
    },
    /// Asking the verdict on the depot's track to the station.
    LinkVerdict {
        end: usize,
    },
    LinkBuilt {
        tries: u32,
    },
    /// Asking the verdict on its passing loop number `lp`'s track, then
    /// reading before its signals.
    LoopVerdict {
        lp: usize,
    },
    /// Re-read the company after a build, then verify both paths. The
    /// signal model is pinned to the year of the order across New Year.
    LoopBuilt {
        lp: usize,
        signal_year: Option<i32>,
    },
    LoopCheck {
        lp: usize,
        signal_year: Option<i32>,
        siding: bool,
        tries: u32,
    },
    SignalVerdict {
        lp: usize,
        tries: u32,
    },
    /// Opening the line once its hands are free.
    Opening,
    LineMade {
        tries: u32,
    },
    /// Asking for the wagons that carry its cargo, then the engines, before
    /// it builds anything.
    Wagons,
    Engines,
    /// Buying the train it chose once its line is open.
    Buying,
    Bought {
        before: Vec<VehicleId>,
        tries: u32,
    },
    Assigned {
        vehicle: VehicleId,
        tries: u32,
    },
    /// A passenger line running: reading the streets by station `end`'s
    /// front, for a street of its own along it to join to them.
    FrontStreets {
        end: usize,
    },
    /// Asking the verdict on that street, along the front at
    /// [`rail::FRONT_X`]`[at]`, joined to the town's at the `join`th
    /// nearest place.
    FrontVerdict {
        end: usize,
        at: usize,
        join: usize,
    },
}

impl Brain {
    /// A lower bound in the same units as the terrain estimate. Even
    /// free track needs the two shortest stations, a depot and the
    /// train reserve. Re-evaluate on every survey as town demand grows.
    pub(super) fn minimum_rail_fares(&self) -> f64 {
        let prices = Prices {
            scale: self.rail_scale,
            trestle: false,
        };
        (prices.stations_and_depot(STATION_MODULES) * TRAIN_OVERRUN + TRAIN_RESERVE)
            / (FARES_KEPT * RAIL_PAYBACK)
    }

    /// Begins a rail line carrying a cargo from the industry that makes it
    /// to its taker, if it can afford one: true if it did.
    pub(super) fn start_rail(&mut self, leg: Leg, fares: f64) -> bool {
        if fares < self.minimum_rail_fares() {
            return false;
        }
        let key = route_key(leg.from.pos, leg.cargo.as_str());
        // A chain can arrive at an outlet previously tried on its own.
        if self.memo.given_up.contains(&key)
            || self
                .memo
                .given_up
                .contains(&super::destination_key(key, &leg.to))
        {
            return false;
        }
        self.start_rail_of(leg, false, key, fares)
    }

    /// Begins a passenger rail line between two towns, if it can afford one:
    /// true if it did. Its first end stands for the first town (no station
    /// of its own, nothing made).
    pub(super) fn start_passenger_rail(&mut self, a: &AiTown, b: &AiTown) -> bool {
        let (Some(&at_a), Some(&at_b)) = (a.centres.first(), b.centres.first()) else {
            return false;
        };
        let from = AiIndustry {
            name: a.name.clone(),
            pos: at_a,
            station: None,
            terminals: 0,
            inputs: BoundedVec::default(),
            stock_list: None,
            input_room: BoundedVec::default(),
            outputs: BoundedVec::default(),
            water: false,
            carried: 0,
            shipped: 0,
        };
        let to = Taker::Town {
            town: b.clone(),
            at: at_b,
        };
        let leg = Leg {
            cargo: Text::lossy(PASSENGERS),
            from,
            to,
        };
        let distance = P::of(at_a).flat_distance(P::of(at_b));
        let fares = super::passenger_fares(a, b, distance);
        self.start_rail_of(leg, true, passenger_key(a.id, b.id), fares)
    }

    fn start_rail_of(&mut self, leg: Leg, passengers: bool, key: u32, fares: f64) -> bool {
        // A cargo railway waits on its lines' earnings; a passenger one on
        // stations that reach people enough (the Land stage).
        // One whose fares are reckoned to carry a train
        // ([`super::CARGO_TRAIN_FARES_LEAST`]) waits on neither.
        let carried = self.trains_carried() || fares >= super::CARGO_TRAIN_FARES_LEAST;
        if self.spendable() < RAIL_MONEY || (!passengers && !carried) {
            return false;
        }
        // No new railway while its settled ones lose money together: the
        // long run's three each lost 0.6 to 1 million a year (2026-10-30).
        // A passenger train after one that lost money, none.
        let kind = if passengers {
            super::Kind::Passengers
        } else {
            super::Kind::Rail
        };
        if self
            .company
            .as_ref()
            .is_some_and(|c| !self.kind_pays(c, kind))
        {
            return false;
        }
        // Only group a viable railway with the outlet it feeds.
        // A rejected bid can still be followed by an unrelated road.
        if !passengers && self.leg_now.is_none() {
            self.join_outlets_chain(&leg.to);
        }
        let Leg { cargo, from, to } = leg;
        let land = Land::around(P::of(from.pos), P::of(to.pos()));
        let project = RailProject {
            cargo,
            from,
            to,
            land,
            tries: [Vec::new(), Vec::new()],
            built: [None, None],
            prices: Prices {
                scale: self.rail_scale,
                trestle: false,
            },
            estimate: 0.0,
            fares,
            modules: STATION_MODULES,
            wagons_most: WAGONS_MOST,
            money_before: None,
            trialled: 0,
            facilities: [0; 4],
            aligned: Vec::new(),
            runs: Vec::new(),
            streets: Vec::new(),
            nodes: Vec::new(),
            pieces: Vec::new(),
            piece: 0,
            short_orders: false,
            replans: 0,
            pairs_tried: 1,
            planned: None,
            depot: None,
            line: None,
            wagons: Vec::new(),
            engines: Vec::new(),
            train: None,
            looped: Vec::new(),
            deferred: Vec::new(),
            signalled: 0,
            share: None,
            passengers,
            key,
            depot_far: 0,
            depot_into: 0.0,
            depot_plan: None,
            front_joins: Vec::new(),
        };
        self.say(format!("plans {}", project.describe()));
        self.rail = Some(project);
        // Its train first: no line is built for a cargo no wagon carries,
        // or with no engine it can afford.
        self.stage = Stage::Rail(RailStage::Wagons);
        true
    }

    fn give_up_rail(&mut self, why: &str, now: Instant) {
        if let Some(project) = self.rail.take() {
            let key = project.key;
            // Do not pay for another station beside an abandoned one
            // when the usual delay expires or a new driver takes over.
            // A truck can still use the industry's own terminal.
            if project.built.iter().any(Option::is_some) && !self.memo.given_up.contains(&key) {
                self.memo.given_up.push(key);
            }
            self.say(format!("{why}; gave up on {}", project.describe()));
            // A chain's leg is tried by truck where trucks reach, before
            // the chain goes no further.
            let leg = self.leg_now.take().filter(|leg| {
                leg.distance() <= self.profile.cargo_most && !self.no_rail.contains(&key)
            });
            if let Some(leg) = leg {
                self.say("tries its chain's leg by truck".into());
                self.no_rail.push(key);
                self.chain.push_front(leg);
            } else {
                // A failed survey has spent nothing. Keep other
                // destinations and the truck alternative available.
                // After any build, leave the whole project to settle.
                let key = if !project.passengers
                    && project.built.iter().all(Option::is_none)
                    && self.chain_group.is_none()
                {
                    super::destination_key(key, &project.to)
                } else {
                    key
                };
                self.given_up.push((key, super::Due::At(now + GIVE_UP_FOR)));
                // The land decides a route or a station's place, and the
                // land stays: such a line is given up for good, in the memo
                // its next driver keeps. Money comes back; a line too dear
                // is tried again. The Hard AI planned three passenger pairs
                // with no way through again every 15 minutes (2026-10-30).
                if lasting(why) && !self.memo.given_up.contains(&key) {
                    self.memo.given_up.push(key);
                }
            }
        }
        self.rest(now);
    }

    /// What its rail line wants now: one question or one action.
    fn skip_new_loop(&mut self, lp: usize) {
        self.say(
            "could not confirm both paths and their signals, keeps the previous train limit".into(),
        );
        self.stage = Stage::Rail(
            self.rail
                .as_ref()
                .map_or(RailStage::Opening, |p| next_loop(p, lp)),
        );
    }

    /// The room accepting an order does not prove a switch or signal
    /// appeared. Check both paths after each order without resending it.
    pub(super) fn new_loop_answer(&mut self, state: AiRailPath, now: Instant) {
        let Stage::Rail(RailStage::LoopCheck {
            lp,
            signal_year,
            siding,
            tries,
        }) = self.stage
        else {
            return;
        };
        let expected = if signal_year.is_some() {
            AiRailPath::Signalled
        } else {
            AiRailPath::Joined
        };
        if state != expected {
            if tries < CONFIRM_TRIES {
                self.retry(
                    Stage::Rail(RailStage::LoopCheck {
                        lp,
                        signal_year,
                        siding: false,
                        tries: tries + 1,
                    }),
                    tries,
                    now,
                );
            } else {
                self.skip_new_loop(lp);
            }
        } else if !siding {
            self.stage = Stage::Rail(RailStage::LoopCheck {
                lp,
                signal_year,
                siding: true,
                tries,
            });
        } else if signal_year.is_none() {
            self.stage = Stage::Rail(RailStage::SignalVerdict { lp, tries: 0 });
        } else if let Some(project) = self.rail.as_mut() {
            let k = project.looped[lp].0;
            let m = k + project.loop_edges();
            let at = |i: usize| {
                project
                    .nodes
                    .get(i)
                    .map_or(String::new(), |n| format!(" {:.0},{:.0}", n.at.x, n.at.y))
            };
            let said = format!(
                "signals its passing loop by{}{}{}",
                at(m - 1),
                at(m),
                at(m + 1)
            );
            project.signalled += 1;
            self.stage = Stage::Rail(next_loop(project, lp));
            self.say(said);
        }
    }

    pub(super) fn rail_poll(&mut self, stage: RailStage, now: Instant) -> Option<Out> {
        match stage {
            RailStage::Land => {
                let next = self.rail.as_ref()?.land.next_tile();
                match next {
                    Some((_, at, cells)) => self.ask(
                        AiQuestion::Land {
                            at,
                            cells,
                            step: rail::STEP as u16,
                        },
                        now,
                    ),
                    None => {
                        #[allow(clippy::cast_precision_loss)]
                        let money = self.spendable() as f64;
                        let project = self.rail.as_mut()?;
                        let (from, at) = (P::of(project.from.pos), P::of(project.to.pos()));
                        // By a town's district, or by the industry it feeds.
                        // A passenger line's ends are both towns'.
                        let passengers = project.passengers;
                        let town_rings = passenger_rings();
                        let rings: &[f64] = match (&project.to, passengers) {
                            (_, true) => &town_rings,
                            (Taker::Town { .. }, false) => &TOWN_RINGS,
                            (Taker::Industry(_), false) => &MAKER_RINGS,
                        };
                        let near: &[f64] = if passengers {
                            &town_rings
                        } else {
                            &MAKER_RINGS
                        };
                        let places = |modules| {
                            [
                                rail::sites_of(&project.land, from, at, near, passengers, modules),
                                rail::sites_of(&project.land, at, from, rings, passengers, modules),
                            ]
                        };
                        let mut tries = places(project.modules);
                        // No room for long stations at both ends: short
                        // ones, and a train of their length.
                        let cramped =
                            project.modules > STATION_MODULES && tries.iter().any(Vec::is_empty);
                        if cramped {
                            tries = places(STATION_MODULES);
                            project.modules = STATION_MODULES;
                            project.wagons_most = WAGONS_MOST;
                        }
                        project.tries = tries;
                        if cramped {
                            self.said.push(format!(
                                "found no room for long stations at both ends, plans a train of {WAGONS_MOST} wagons"
                            ));
                        }
                        // A passenger station reaching too few houses on
                        // foot is no place for one: a line with none such
                        // at either end is not begun.
                        if passengers {
                            let land = &project.land;
                            for tries in &mut project.tries {
                                tries.retain(|s| land.people(s) >= rail::PEOPLE_LEAST);
                                tries.truncate(PASSENGER_PLACES);
                            }
                            if project.tries.iter().any(Vec::is_empty) {
                                self.give_up_rail(
                                    "found no station place reaching people enough",
                                    now,
                                );
                                return None;
                            }
                        }
                        // What the line costs, from its first placements,
                        // before it builds anything: a line it cannot pay
                        // for, or with no route, is never begun.
                        // Half as much again laid by for what its reckoning
                        // misses, and a train's price: run 67's line, reckoned
                        // at 3.3 million, left 350,000 of 13 million with its
                        // train bought.
                        // Its train's reserve covers twelve wagons behind
                        // one of its year's cheaper engines (1922: a mogul
                        // and twelve, about two million).
                        let mut reckoned = estimate(project).map(|cost| cost * LINE_OVERRUN);
                        // Too dear with long stations and a train of twelve:
                        // with short ones, where its money stretches to
                        // those. Run 70's Hard AI gave up an oil railway
                        // reckoned at seven million a year in fares for
                        // 130,000 of its 13 million.
                        if project.wagons_most > WAGONS_MOST
                            && reckoned.is_ok_and(|cost| cost + TRAIN_RESERVE >= money)
                        {
                            let short = [
                                rail::sites(&project.land, from, at, near, passengers),
                                rail::sites(&project.land, at, from, rings, passengers),
                            ];
                            if short.iter().all(|s| !s.is_empty()) {
                                let long = std::mem::replace(&mut project.tries, short);
                                let was = (project.modules, project.wagons_most);
                                project.modules = STATION_MODULES;
                                project.wagons_most = WAGONS_MOST;
                                let cost = estimate(project).map(|cost| cost * LINE_OVERRUN);
                                if cost.is_ok_and(|cost| cost + TRAIN_RESERVE < money) {
                                    reckoned = cost;
                                    self.said.push(format!(
                                        "its money short of long stations, plans a train of {WAGONS_MOST} wagons"
                                    ));
                                } else {
                                    project.tries = long;
                                    (project.modules, project.wagons_most) = was;
                                }
                            }
                        }
                        // What it is likely to cost with its train must come
                        // back in fares within [`RAIL_PAYBACK`] years.
                        let fares = project.fares;
                        let unworthy = |cost: f64| {
                            fares > 0.0
                                && cost / LINE_OVERRUN * TRAIN_OVERRUN + TRAIN_RESERVE
                                    > fares * FARES_KEPT * RAIL_PAYBACK
                        };
                        match reckoned {
                            Ok(cost) if unworthy(cost) => {
                                self.give_up_rail(
                                    &format!(
                                        "found its rail line, up to {cost:.0}, not worth {fares:.0} a year in fares"
                                    ),
                                    now,
                                );
                                None
                            }
                            Ok(cost) if cost + TRAIN_RESERVE < money => {
                                project.estimate = cost;
                                project.money_before = self.company.as_ref().map(|c| c.money);
                                self.say(format!(
                                    "reckons its rail line costs up to {cost:.0} before its train"
                                ));
                                self.stage = Stage::Rail(RailStage::Engines);
                                self.rail_poll(RailStage::Engines, now)
                            }
                            Ok(cost) => {
                                self.give_up_rail(
                                    &format!("found its rail line too dear at {cost:.0}"),
                                    now,
                                );
                                None
                            }
                            Err(why) => {
                                self.give_up_rail(why, now);
                                None
                            }
                        }
                    }
                }
            }
            RailStage::Streets => {
                let (at, radius) = *self.rail.as_ref()?.runs.first()?;
                self.ask(
                    AiQuestion::Streets {
                        at: at.pos(),
                        radius,
                    },
                    now,
                )
            }
            RailStage::StationVerdict { end } | RailStage::StationTrial { end } => {
                let year = self.year();
                #[allow(clippy::cast_possible_wrap)]
                let seed = (self.random() >> 33) as i64;
                let project = self.rail.as_ref()?;
                let name = match (project.passengers, end) {
                    (true, 0) => format!("{} Station", project.from.name.as_str()),
                    (true, _) => format!("{} Station", project.to.name()),
                    (false, 0) => format!("{} Rail", project.from.name.as_str()),
                    (false, _) => format!("{} Goods", project.to.name()),
                };
                let Some(station) = project.tries[end].first() else {
                    self.give_up_rail("found no place for a rail station", now);
                    return None;
                };
                match station.build(year, seed, &name) {
                    Some(build) => self.verdict(&Action::BuildConstruction(build), now),
                    None => {
                        self.give_up_rail("could not lay out a rail station", now);
                        None
                    }
                }
            }
            RailStage::Trial { piece } => {
                let project = self.rail.as_ref()?;
                let build = trial(&project.pieces.get(piece)?.build)?;
                self.verdict(&Action::BuildTrack(build), now)
            }
            RailStage::DepotTrial { end, place } => {
                let year = self.year();
                let project = self.rail.as_ref()?;
                let station = project.tries[end].first()?;
                let other = P::of(if end == 0 {
                    project.to.pos()
                } else {
                    project.from.pos
                });
                let (_, (_, _, build)) = depot_by(station, other, place, year, 0, "Rail Depot")?;
                self.verdict(&Action::BuildConstruction(build), now)
            }
            RailStage::LinkTrial { end, place } => {
                let year = self.year();
                let project = self.rail.as_ref()?;
                let station = project.tries[end].first()?;
                let other = P::of(if end == 0 {
                    project.to.pos()
                } else {
                    project.from.pos
                });
                let ((depot_end, out), (join, into, _)) =
                    depot_by(station, other, place, year, 0, "")?;
                let link = trial(&rail::depot_link(depot_end, out, join, into, year)?)?;
                self.verdict(&Action::BuildTrack(link), now)
            }
            RailStage::PieceVerdict => {
                let project = self.rail.as_ref()?;
                let piece = project.pieces.get(project.piece)?.build.clone();
                self.verdict(&Action::BuildTrack(piece), now)
            }
            RailStage::ShareVerdict => {
                let year = self.year();
                let project = self.rail.as_ref()?;
                let link = share_link(project, year)?;
                self.verdict(&Action::BuildTrack(link), now)
            }
            RailStage::DepotVerdict { end } => {
                let year = self.year();
                #[allow(clippy::cast_possible_wrap)]
                let seed = (self.random() >> 33) as i64;
                let project = self.rail.as_ref()?;
                let built = project.built[end]?;
                let other = P::of(if end == 0 {
                    project.to.pos()
                } else {
                    project.from.pos
                });
                let name = format!("{} Rail Depot", project.from.name.as_str());
                match depot_by(&built.station, other, project.depot_far, year, seed, &name) {
                    Some((_, (_, _, build))) => {
                        self.verdict(&Action::BuildConstruction(build), now)
                    }
                    None => {
                        self.give_up_rail("could not lay out a rail depot", now);
                        None
                    }
                }
            }
            RailStage::LinkVerdict { end } => {
                let year = self.year();
                let project = self.rail.as_ref()?;
                let built = project.built[end]?;
                let other = P::of(if end == 0 {
                    project.to.pos()
                } else {
                    project.from.pos
                });
                let ((depot_end, out), _) =
                    rail::depot_spot(&built.station, other, project.depot_far)?;
                let (_, join) = project.depot?;
                // Curving from the station's heading to the depot's.
                match rail::depot_link(depot_end, out, join, project.depot_into, year) {
                    Some(link) => self.verdict(&Action::BuildTrack(link), now),
                    None => {
                        self.give_up_rail("could not lay out a depot's track", now);
                        None
                    }
                }
            }
            RailStage::FrontStreets { end } => {
                let project = self.rail.as_ref()?;
                let (a, b) = project.built[end]?
                    .station
                    .front(rail::FRONT_X[0], &project.land);
                let at = P {
                    x: (a.x + b.x) / 2.0,
                    y: (a.y + b.y) / 2.0,
                    z: a.z,
                };
                self.ask(
                    AiQuestion::Streets {
                        at: at.pos(),
                        radius: rail::FRONT_REACH,
                    },
                    now,
                )
            }
            RailStage::FrontVerdict { end, at, join } => {
                let project = self.rail.as_ref()?;
                let station = project.built[end]?.station;
                let join = project.front_joins.get(join)?;
                match place::front_street(station.front(rail::FRONT_X[at], &project.land), join) {
                    Some(road) => self.verdict(&Action::BuildRoad(road), now),
                    None => {
                        self.next_front(end, now);
                        None
                    }
                }
            }
            RailStage::LoopVerdict { lp } => {
                let year = self.year();
                let project = self.rail.as_ref()?;
                let (k, side) = *project.looped.get(lp)?;
                let build =
                    rail::passing_loop(&project.nodes, k, project.loop_edges(), side, year)?;
                self.verdict(&Action::BuildTrack(build), now)
            }
            RailStage::LoopCheck {
                lp,
                signal_year,
                siding,
                ..
            } => {
                let year = signal_year.unwrap_or_else(|| self.year());
                if let Some(paths) = self.rail.as_ref()?.loop_paths(lp, year) {
                    self.ask(paths.question(siding, year), now)
                } else {
                    self.skip_new_loop(lp);
                    None
                }
            }
            RailStage::SignalVerdict { lp, .. } => {
                let year = self.year();
                let Some(signals) = self
                    .rail
                    .as_ref()?
                    .loop_paths(lp, year)
                    .and_then(|p| p.signals(year))
                else {
                    self.skip_new_loop(lp);
                    return None;
                };
                self.verdict(&Action::PlaceSignals(signals), now)
            }
            RailStage::Opening => self.open_rail(now),
            RailStage::Buying => self.buy_train(now),
            RailStage::Wagons => {
                let cargo = self.rail.as_ref()?.cargo.clone();
                self.ask(
                    AiQuestion::Models {
                        mode: Text::lossy(TRAIN),
                        cargo: Some(cargo),
                    },
                    now,
                )
            }
            RailStage::Engines => self.ask(
                AiQuestion::Models {
                    mode: Text::lossy(TRAIN),
                    cargo: None,
                },
                now,
            ),
            RailStage::StationBuilt { .. }
            | RailStage::PieceBuilt { .. }
            | RailStage::DepotBuilt { .. }
            | RailStage::LinkBuilt { .. }
            | RailStage::ShareBuilt { .. }
            | RailStage::LoopBuilt { .. }
            | RailStage::LineMade { .. }
            | RailStage::Bought { .. }
            | RailStage::Assigned { .. } => self.ask(AiQuestion::Company, now),
        }
    }

    /// A tile of the land read.
    pub(super) fn rail_land(&mut self, answer: &AiLand, now: Instant) {
        if let Some(project) = self.rail.as_mut()
            && let Some((n, _, _)) = project.land.next_tile()
            && !project.land.put(n, answer)
        {
            self.give_up_rail("incomplete land survey", now);
        }
    }

    /// Routes its line from `start` (a node laid, or the first station's
    /// end) to the second station's end for the least cost, then asks the
    /// game for the streets it crosses ([`RailStage::Streets`]) before it
    /// lays out its crossings and heights ([`Self::lay_out`]): false if no
    /// route was found. Before its stations are built, it lays out the line
    /// between their first placements, and builds them only once it has.
    fn plan_rail(&mut self, start: Node) -> bool {
        let Some(project) = self.rail.as_mut() else {
            return false;
        };
        let Some((goal, out)) = project.end(1) else {
            return false;
        };
        // Into the second station, against the heading out of its end.
        let arrive = out + std::f64::consts::PI;
        let Some(cells) = rail::route(
            &project.land,
            &project.prices,
            start.at,
            start.heading,
            goal,
            arrive,
        ) else {
            return false;
        };
        project.aligned = rail::align(&project.land, start.at, start.heading, goal, arrive, &cells);
        project.runs = rail::street_runs(&project.land, &cells);
        project.streets.clear();
        if project.runs.is_empty() {
            return self.lay_out();
        }
        self.stage = Stage::Rail(RailStage::Streets);
        true
    }

    /// Lays out its route's level crossings and heights for the least cost
    /// and cuts the track into pieces, then asks the verdict on the first:
    /// false if there is no way. A street it cannot cross where the route
    /// meets it is gone round, routing again.
    fn lay_out(&mut self) -> bool {
        let year = self.year();
        let opening_on_credit = self.debt_pressure();
        let expand_later = self.profile.difficulty != tpf3mp_proto::AiDifficulty::Easy;
        let borrowing = self.company.as_ref().is_some_and(|c| !c.owed.is_empty());
        let Some(project) = self.rail.as_mut() else {
            return false;
        };
        let (nodes, mut holds) = rail::cross(&project.aligned, &project.streets);
        // From a node laid on the way, not the station's end: its edge may
        // go on as a bridge or a tunnel.
        let station = project.end(0).map(|(end, _)| end);
        if let (Some(first), Some(hold)) = (nodes.first(), holds.first_mut())
            && station.is_none_or(|end| end.flat_distance(first.at) > 1.0)
        {
            *hold = rail::Hold::Laid(first.at.z);
        }
        let Some(nodes) = rail::profile(&project.land, &project.prices, &nodes, &holds) else {
            self.say("found no heights for its track within its grade".into());
            return false;
        };
        let nodes = if opening_on_credit {
            rail::compact_straights(&nodes)
        } else {
            nodes
        };
        let group = !project.short_orders
            && (opening_on_credit || self.profile.difficulty != tpf3mp_proto::AiDifficulty::Easy);
        project.pieces = rail::split_pieces(&nodes, year, &project.prices, group);
        project.piece = 0;
        let crossings = nodes.iter().filter(|n| n.crossing.is_some()).count();
        let (bridges, tunnels) = (
            nodes
                .iter()
                .filter(|n| n.kind == rail::Kind::Bridge)
                .count(),
            nodes
                .iter()
                .filter(|n| n.kind == rail::Kind::Tunnel)
                .count(),
        );
        // On credit, and on passenger lines where catchment is uncertain,
        // let the first train earn before investing in sidings. Keep the
        // actual surveyed spans for later upgrades.
        project.deferred.clear();
        project.looped = if opening_on_credit {
            if !project.passengers || expand_later {
                project.deferred.extend(rail::middle_loop(
                    &project.land,
                    &nodes,
                    project.loop_edges(),
                ));
            }
            Vec::new()
        } else {
            let sites = rail::loop_sites(&project.land, &nodes, project.loop_edges());
            if expand_later && (project.passengers || borrowing) {
                project.deferred = sites;
                Vec::new()
            } else {
                sites
            }
        };
        let said = format!(
            "lays its track in {} pieces for about {:.0}: {crossings} level crossings, {bridges} bridge and {tunnels} tunnel edges{}",
            project.pieces.len(),
            rail::cost(&nodes),
            match project.looped.len() {
                0 => String::new(),
                1 => ", a passing loop".to_owned(),
                n => format!(", {n} passing loops"),
            }
        );
        project.nodes = nodes;
        if project.pieces.is_empty() {
            return false;
        }
        // Laid out before its stations: every piece is put to the game's
        // verdict first, then the stations are built, for the placements
        // it was laid out for.
        let next = if project.built[1].is_some() {
            RailStage::PieceVerdict
        } else {
            project.planned = project
                .tries
                .iter()
                .map(|t| t.first().map(|s| s.origin))
                .collect::<Option<Vec<P>>>()
                .and_then(|v| v.try_into().ok());
            RailStage::Trial { piece: 0 }
        };
        self.say(said);
        self.stage = Stage::Rail(next);
        true
    }

    /// The streets the game named around one of its route's street runs.
    pub(super) fn rail_streets(&mut self, streets: Vec<AiStreet>, now: Instant) {
        let Some(project) = self.rail.as_mut() else {
            return;
        };
        if !matches!(self.stage, Stage::Rail(RailStage::Streets)) {
            return;
        }
        project.streets.extend(streets);
        if !project.runs.is_empty() {
            project.runs.remove(0);
        }
        if project.runs.is_empty() {
            let laid = self.lay_out();
            self.or_other_sites(laid, "found no way to lay its track", now);
        }
    }

    /// Before its stations are built, a line it could not lay out between
    /// its first placements is laid out between others, the town's end and
    /// the industry's in turn, up to [`SITE_PAIRS`]; then given up, `why`.
    fn or_other_sites(&mut self, laid: bool, why: &str, now: Instant) {
        self.other_sites(laid, why, now, None);
    }

    fn other_sites(&mut self, mut laid: bool, why: &str, now: Instant, mut refused: Option<usize>) {
        while !laid {
            let Some(project) = self.rail.as_mut() else {
                return;
            };
            let end = refused
                .take()
                .unwrap_or_else(|| usize::from(project.pairs_tried % 2 == 1));
            if project.built[0].is_some()
                || project.pairs_tried >= SITE_PAIRS
                || project.tries[end].len() < 2
            {
                self.give_up_rail(why, now);
                return;
            }
            project.pairs_tried += 1;
            project.tries[end].remove(0);
            project.replans = 0;
            let Some((at, heading)) = project.end(0) else {
                return;
            };
            self.say("lays its line out between other station places".into());
            laid = self.plan_rail(Node::on(at, heading));
        }
    }

    pub(super) fn rail_good_verdict(
        &mut self,
        stage: RailStage,
        action: &Action,
        cost: i64,
        now: Instant,
    ) -> Option<Out> {
        let next = match (stage, action) {
            (RailStage::StationVerdict { end }, Action::BuildConstruction(_)) => {
                RailStage::StationBuilt { end, tries: 0 }
            }
            (RailStage::PieceVerdict, Action::BuildTrack(_)) => {
                self.read_prices(cost);
                RailStage::PieceBuilt { tries: 0 }
            }
            (RailStage::DepotVerdict { end }, Action::BuildConstruction(build)) => {
                let project = self.rail.as_mut()?;
                let built = project.built[end]?;
                let other = P::of(if end == 0 {
                    project.to.pos()
                } else {
                    project.from.pos
                });
                // Where it was tried: its join and the heading into it.
                let (_, (join, into, _)) =
                    depot_by(&built.station, other, project.depot_far, 0, 0, "")?;
                project.depot = Some((build.transform.origin, join));
                project.depot_into = into;
                RailStage::DepotBuilt { end, tries: 0 }
            }
            (RailStage::ShareVerdict, Action::BuildTrack(_)) => RailStage::ShareBuilt { tries: 0 },
            (RailStage::LinkVerdict { .. }, Action::BuildTrack(_)) => {
                RailStage::LinkBuilt { tries: 0 }
            }
            // Its station's street sent: the other station's, or done.
            (RailStage::FrontVerdict { end, .. }, Action::BuildRoad(_)) => {
                let out = self.act(action, now);
                if out.is_some() {
                    let described = self
                        .rail
                        .as_ref()
                        .map(RailProject::describe)
                        .unwrap_or_default();
                    self.say(format!(
                        "joins its station to the town's streets for {described}"
                    ));
                    self.next_front(end, now);
                } else {
                    self.wake = Some(now + SETTLE);
                }
                return out;
            }
            (RailStage::LoopVerdict { lp }, Action::BuildTrack(_)) => RailStage::LoopBuilt {
                lp,
                signal_year: None,
            },
            (RailStage::SignalVerdict { lp, .. }, Action::PlaceSignals(_)) => {
                RailStage::LoopBuilt {
                    lp,
                    signal_year: Some(self.year()),
                }
            }
            // A trial: nothing sent; the next piece, then its depot, then
            // the stations.
            (RailStage::Trial { piece }, Action::BuildTrack(_)) => {
                let project = self.rail.as_mut()?;
                if piece == 0 {
                    project.facilities = [0; 4];
                    project.trialled = 0;
                }
                project.trialled = project.trialled.saturating_add(cost.max(0));
                if piece + 1 < project.pieces.len() {
                    self.stage = Stage::Rail(RailStage::Trial { piece: piece + 1 });
                    return None;
                }
                self.stage = Stage::Rail(RailStage::DepotTrial { end: 0, place: 0 });
                return None;
            }
            (RailStage::StationTrial { end }, Action::BuildConstruction(_)) => {
                let money = self.spendable();
                let uncommitted = self.money().saturating_sub(self.committed());
                let project = self.rail.as_mut()?;
                project.facilities[end] = cost.max(0);
                if end == 0 {
                    self.stage = Stage::Rail(RailStage::StationTrial { end: 1 });
                    return None;
                }
                // Track, station pair, depot, depot link, line, purchase,
                // assignment and signalling each take room time. The
                // driver cannot click faster when the game runs at 4x.
                let actions = project.pieces.len() + 7 + 2 * project.looped.len();
                #[allow(clippy::cast_precision_loss)]
                let build_seconds = actions as f64
                    * (self.profile.action_gap.as_secs_f64() + SETTLE.as_secs_f64())
                    * f64::from(self.speed.max(100))
                    / 100.0;
                let company = self.company.as_ref()?;
                let choice = project.choose_train(company, money, uncommitted, build_seconds);
                let choice = match choice {
                    Ok(choice) => choice,
                    Err(why) => {
                        let track = project.trialled;
                        if why == "found its track too dear" {
                            self.say(format!("found its track {track} at the game's prices with its stations, depot and train: more than it has"));
                        } else {
                            self.say(format!("priced its track at {track}: {why}"));
                        }
                        self.or_other_sites(false, why, now);
                        return None;
                    }
                };
                project.wagons_most = choice.count;
                project.train = Some((choice.engine, choice.car));
                self.say(format!("expects {:.0} a year after running costs, {:.0} s a round, keeps {:.0} for payments", choice.profit, choice.round, choice.reserve));
                self.stage = Stage::Rail(RailStage::StationVerdict { end: 0 });
                return None;
            }
            (RailStage::DepotTrial { end, place }, Action::BuildConstruction(_)) => {
                self.rail.as_mut()?.facilities[2] = cost.max(0);
                self.stage = Stage::Rail(RailStage::LinkTrial { end, place });
                return None;
            }
            (RailStage::LinkTrial { end, place }, Action::BuildTrack(_)) => {
                let project = self.rail.as_mut()?;
                project.depot_plan = Some((end, place));
                project.facilities[3] = cost.max(0);
                self.stage = Stage::Rail(RailStage::StationTrial { end: 0 });
                return None;
            }
            _ => {
                self.say("the game judged another action".into());
                self.wake = Some(now + SETTLE);
                return None;
            }
        };
        let out = self.act(action, now);
        if out.is_some() {
            self.stage = Stage::Rail(next);
        } else {
            self.wake = Some(now + SETTLE);
        }
        out
    }

    /// The game's price for the piece it planned: its prices drawn halfway
    /// to the game's, for its next plans and lines.
    fn read_prices(&mut self, cost: i64) {
        let Some(project) = self.rail.as_mut() else {
            return;
        };
        let Some(piece) = project.pieces.get(project.piece) else {
            return;
        };
        let planned = piece.cost / project.prices.scale;
        if planned < 1_000.0 {
            return;
        }
        #[allow(clippy::cast_precision_loss)]
        let seen = cost as f64 / planned;
        let scale = (0.5 * project.prices.scale + 0.5 * seen).clamp(SCALE_RANGE.0, SCALE_RANGE.1);
        project.prices.scale = scale;
        self.rail_scale = scale;
    }

    pub(super) fn rail_bad_verdict(&mut self, stage: RailStage, why: &str, now: Instant) {
        match stage {
            RailStage::StationTrial { end } => {
                self.say(format!("a rail station placement was refused: {why}"));
                self.other_sites(false, "found no usable station pair", now, Some(end));
            }
            RailStage::StationVerdict { end } => {
                self.say(format!("a rail station placement was refused: {why}"));
                if let Some(project) = self.rail.as_mut()
                    && !project.tries[end].is_empty()
                {
                    project.tries[end].remove(0);
                }
            }
            RailStage::LoopVerdict { lp } => {
                self.say(format!("its passing loop was refused: {why}"));
                let next = self
                    .rail
                    .as_ref()
                    .map_or(RailStage::Opening, |p| next_loop(p, lp));
                self.stage = Stage::Rail(next);
            }
            // Its loop's track not yet in every game, or refused.
            RailStage::SignalVerdict { lp, tries } if tries < CONFIRM_TRIES => {
                self.stage = Stage::Rail(RailStage::SignalVerdict {
                    lp,
                    tries: tries + 1,
                });
                self.wake = Some(now + SETTLE);
            }
            RailStage::SignalVerdict { lp, .. } => {
                self.say(format!("its passing loop's signals were refused: {why}"));
                let next = self
                    .rail
                    .as_ref()
                    .map_or(RailStage::Opening, |p| next_loop(p, lp));
                self.stage = Stage::Rail(next);
            }
            // The next place, then the other station, then other sites.
            RailStage::DepotTrial { end, place } | RailStage::LinkTrial { end, place } => {
                if matches!(stage, RailStage::LinkTrial { .. }) {
                    self.say(format!("a rail depot's track would be refused: {why}"));
                } else {
                    self.say(format!("a rail depot placement would be refused: {why}"));
                }
                if place + 1 < rail::DEPOT_TRIES {
                    self.stage = Stage::Rail(RailStage::DepotTrial {
                        end,
                        place: place + 1,
                    });
                } else if end == 0 {
                    self.stage = Stage::Rail(RailStage::DepotTrial { end: 1, place: 0 });
                } else {
                    self.or_other_sites(false, "found no place for a rail depot", now);
                }
            }
            RailStage::Trial { piece } => {
                // A long ground order can be refused as a whole even
                // though its alignment fits. Reprice the same railway
                // once in shorter pieces before blocking any terrain.
                let year = self.year();
                if let Some(p) = self.rail.as_mut()
                    && !p.short_orders
                    && p.pieces
                        .get(piece)
                        .is_some_and(|part| part.last - part.first > rail::PIECE_EDGES)
                {
                    p.short_orders = true;
                    p.pieces = rail::pieces(&p.nodes, year, &p.prices);
                    self.say("rechecks the same alignment with shorter track orders".into());
                    self.stage = Stage::Rail(RailStage::Trial { piece: 0 });
                    return;
                }
                let laid = self.rail.as_ref().and_then(|p| {
                    let piece = p.pieces.get(piece)?;
                    Some(rail::describe(p.nodes.get(piece.first..=piece.last)?))
                });
                self.say(format!(
                    "a piece of its track would be refused: {why} ({})",
                    laid.unwrap_or_default()
                ));
                let Some(project) = self.rail.as_mut() else {
                    return;
                };
                // Round it, before anything is built; then other places.
                project.replans += 1;
                if let Some(p) = project.pieces.get(piece)
                    && let Some(mid) = project.nodes.get(usize::midpoint(p.first, p.last))
                {
                    project.land.block(mid.at.x, mid.at.y, REFUSED_REACH);
                }
                let start = project.end(0);
                let replanned = project.replans <= REPLANS
                    && start.is_some_and(|(at, heading)| self.plan_rail(Node::on(at, heading)));
                self.or_other_sites(replanned, "found its track would be refused", now);
            }
            RailStage::PieceVerdict => {
                let laid = self.rail.as_ref().and_then(|p| {
                    let piece = p.pieces.get(p.piece)?;
                    Some(rail::describe(p.nodes.get(piece.first..=piece.last)?))
                });
                self.say(format!(
                    "a piece of track was refused: {why} ({})",
                    laid.unwrap_or_default()
                ));
                // A piece whose start the last one should have laid: that
                // one did not go; lay it again.
                if why.contains("no Track node at vertex 1")
                    && let Some(project) = self.rail.as_mut()
                    && project.piece > 0
                {
                    project.piece -= 1;
                    project.replans += 1;
                    if project.replans > REPLANS {
                        self.give_up_rail("its track would not join", now);
                    }
                    return;
                }
                let Some(project) = self.rail.as_mut() else {
                    return;
                };
                project.replans += 1;
                if project.replans > REPLANS {
                    self.give_up_rail("its track was refused too often", now);
                    return;
                }
                // Round the refused piece's middle, from where it began.
                let Some(piece) = project.pieces.get(project.piece) else {
                    return;
                };
                let (first, last) = (piece.first, piece.last);
                let start = project.nodes.get(first).copied();
                let mid = project.nodes.get(usize::midpoint(first, last)).copied();
                if let (Some(start), Some(mid)) = (start, mid) {
                    project.land.block(mid.at.x, mid.at.y, REFUSED_REACH);
                    // From a node laid, on the ground: what is built of
                    // the line before it stays.
                    if !self.plan_rail(Node::on(start.at, start.heading)) {
                        self.give_up_rail("found no route round a refused piece", now);
                    }
                }
            }
            // Further out at this end, then at the other: a line given up
            // here has its stations and track built already.
            RailStage::DepotVerdict { end } => {
                self.say(format!("a rail depot placement was refused: {why}"));
                let further = self.rail.as_mut().is_some_and(|p| {
                    p.depot_far += 1;
                    if p.depot_far < rail::DEPOT_TRIES {
                        return true;
                    }
                    p.depot_far = 0;
                    false
                });
                if further {
                    self.stage = Stage::Rail(RailStage::DepotVerdict { end });
                } else if end == 0 {
                    self.stage = Stage::Rail(RailStage::DepotVerdict { end: 1 });
                } else {
                    self.give_up_rail("found no place for a rail depot", now);
                }
            }
            RailStage::ShareVerdict => {
                self.say(format!("could not share a rail depot: {why}"));
                let next = self
                    .rail
                    .as_mut()
                    .map_or(RailStage::DepotVerdict { end: 0 }, |p| {
                        p.share = None;
                        first_depot(p)
                    });
                self.stage = Stage::Rail(next);
            }
            // Its depot stands but cannot be joined: another place, as a
            // depot refused, rather than the line, built already.
            // The next place along its front, then the next place to join,
            // else this station goes without.
            RailStage::FrontVerdict { end, at, join } => {
                self.say(format!("its station's street would be refused: {why}"));
                let joins = self.rail.as_ref().map_or(0, |p| p.front_joins.len());
                if at + 1 < rail::FRONT_X.len() {
                    self.stage = Stage::Rail(RailStage::FrontVerdict {
                        end,
                        at: at + 1,
                        join,
                    });
                } else if join + 1 < joins {
                    self.stage = Stage::Rail(RailStage::FrontVerdict {
                        end,
                        at: 0,
                        join: join + 1,
                    });
                } else {
                    self.say("found no street to join its station to".into());
                    self.next_front(end, now);
                }
            }
            RailStage::LinkVerdict { end } => {
                self.say(format!("its depot's track was refused: {why}"));
                let further = self.rail.as_mut().is_some_and(|p| {
                    p.depot = None;
                    p.depot_far += 1;
                    if p.depot_far < rail::DEPOT_TRIES {
                        return true;
                    }
                    p.depot_far = 0;
                    false
                });
                if further {
                    self.stage = Stage::Rail(RailStage::DepotVerdict { end });
                } else if end == 0 {
                    self.stage = Stage::Rail(RailStage::DepotVerdict { end: 1 });
                } else {
                    self.give_up_rail("found no place for a joined rail depot", now);
                }
            }
            _ => {}
        }
    }

    pub(super) fn rail_company(
        &mut self,
        stage: RailStage,
        company: &AiCompany,
        now: Instant,
    ) -> Option<Out> {
        match stage {
            RailStage::StationBuilt { end, tries } => {
                let project = self.rail.as_mut()?;
                let station = *project.tries[end].first()?;
                let found = company
                    .stations
                    .iter()
                    .find(|s| P::of(s.pos).flat_distance(station.origin) <= 5.0);
                // Remember an observed station even if its catchment
                // has not settled. A subsequent missed read must never
                // send another build for this end.
                if let Some(s) = found {
                    let other = P::of(if end == 0 {
                        project.to.pos()
                    } else {
                        project.from.pos
                    });
                    let ((end_at, heading), _) = station.ends_toward(other);
                    // The game's own end, where it reads within 3 m.
                    let end_at = s
                        .ends
                        .iter()
                        .map(|e| P::of(e.pos))
                        .find(|e| e.flat_distance(end_at) <= 3.0)
                        .unwrap_or(end_at);
                    project.built[end] = Some(Built {
                        station,
                        id: s.id,
                        end: end_at,
                        heading,
                    });
                }
                // By an industry, it must reach it: the game lists what
                // stands in a station's catchment. Before any track.
                let industry = match (&project.to, project.passengers, end) {
                    (_, false, 0) => Some(&project.from),
                    (Taker::Industry(i), false, _) => Some(i),
                    _ => None,
                };
                if let (Some(i), Some(s)) = (industry, found)
                    && (s.reach == Some(0)
                        || i.stock_list.is_some_and(|id| !s.catchables.contains(&id)))
                {
                    // A neighboring works or a house is not the selected
                    // cargo. Let a newly built station's catchment settle.
                    // Never re-send its build in response to a missed read.
                    if tries < CONFIRM_TRIES {
                        self.retry(
                            Stage::Rail(RailStage::StationBuilt {
                                end,
                                tries: tries + 1,
                            }),
                            tries,
                            now,
                        );
                    } else if s.reach == Some(0) {
                        self.give_up_rail("built a station that reaches no industry", now);
                    } else {
                        self.give_up_rail(
                            "could not confirm the intended industry in its station catchment",
                            now,
                        );
                    }
                    return None;
                }
                match found {
                    Some(_) => {
                        if end == 0 {
                            self.stage = Stage::Rail(RailStage::StationVerdict { end: 1 });
                        } else {
                            let (a, b) = (project.built[0]?, project.built[1]?);
                            // Built where its track was laid out for, their
                            // ends where the track meets them: laid as
                            // planned; else laid out again.
                            let meets = |n: Option<&Node>, end: P| {
                                n.is_some_and(|n| {
                                    n.at.flat_distance(end) <= 1.0 && (n.at.z - end.z).abs() <= 0.25
                                })
                            };
                            let as_planned = project.planned
                                == Some([a.station.origin, b.station.origin])
                                && meets(project.nodes.first(), a.end)
                                && meets(project.nodes.last(), b.end);
                            if as_planned {
                                self.stage = Stage::Rail(RailStage::PieceVerdict);
                            } else if !self.plan_rail(Node::on(a.end, a.heading)) {
                                self.give_up_rail("found no route for its track", now);
                            }
                        }
                    }
                    None if tries >= CONFIRM_TRIES && project.built[end].is_some() => {
                        self.give_up_rail("lost sight of its rail station", now);
                    }
                    None if tries >= CONFIRM_TRIES => {
                        if !project.tries[end].is_empty() {
                            project.tries[end].remove(0);
                        }
                        self.stage = Stage::Rail(RailStage::StationVerdict { end });
                    }
                    None => self.retry(
                        Stage::Rail(RailStage::StationBuilt {
                            end,
                            tries: tries + 1,
                        }),
                        tries,
                        now,
                    ),
                }
                None
            }
            RailStage::PieceBuilt { tries } => {
                let project = self.rail.as_mut()?;
                let last = project.piece + 1 == project.pieces.len();
                // The last piece meets the second station's end: seen when
                // that end is open no more. Another is seen by the next
                // piece's verdict, which starts on its last node.
                let joined = |built: Option<Built>| {
                    built.is_some_and(|b| {
                        company.stations.iter().any(|s| {
                            s.id == b.id
                                && s.ends
                                    .iter()
                                    .any(|e| P::of(e.pos).flat_distance(b.end) <= 3.0 && !e.open)
                        })
                    })
                };
                if !last || joined(project.built[1]) {
                    project.piece += 1;
                    if project.piece >= project.pieces.len() {
                        self.say("laid its track".into());
                        let next = self.depot_or_share(company);
                        self.stage = Stage::Rail(next);
                    } else {
                        self.stage = Stage::Rail(RailStage::PieceVerdict);
                    }
                } else if tries >= CONFIRM_TRIES {
                    self.stage = Stage::Rail(RailStage::PieceVerdict);
                } else {
                    self.retry(
                        Stage::Rail(RailStage::PieceBuilt { tries: tries + 1 }),
                        tries,
                        now,
                    );
                }
                None
            }
            RailStage::DepotBuilt { end, tries } => {
                let project = self.rail.as_mut()?;
                let (origin, _) = project.depot?;
                let found = company
                    .depots
                    .iter()
                    .find(|d| P::of(d.at).flat_distance(P::of(origin)) <= 2.0)
                    .cloned();
                match found {
                    Some(depot) if depot.connected => {
                        self.stage = Stage::Rail(after_depot(project))
                    }
                    Some(_) => self.stage = Stage::Rail(RailStage::LinkVerdict { end }),
                    None if tries >= CONFIRM_TRIES => {
                        project.depot = None;
                        if end == 0 {
                            self.stage = Stage::Rail(RailStage::DepotVerdict { end: 1 });
                        } else {
                            self.give_up_rail("its rail depot did not come", now);
                        }
                    }
                    None => self.retry(
                        Stage::Rail(RailStage::DepotBuilt {
                            end,
                            tries: tries + 1,
                        }),
                        tries,
                        now,
                    ),
                }
                None
            }
            RailStage::LoopBuilt { lp, signal_year } => {
                self.stage = Stage::Rail(RailStage::LoopCheck {
                    lp,
                    signal_year,
                    siding: false,
                    tries: 0,
                });
                None
            }
            // Its link to a depot it shares laid: seen when its first
            // station's free end is taken.
            RailStage::ShareBuilt { tries } => {
                let project = self.rail.as_mut()?;
                let built = project.built[0]?;
                let (_, (end, _)) = built.station.ends_toward(P::of(project.to.pos()));
                let taken = company.stations.iter().any(|s| {
                    s.id == built.id
                        && s.ends
                            .iter()
                            .any(|e| P::of(e.pos).flat_distance(end) <= 3.0 && !e.open)
                });
                let share = project.share.clone()?;
                if taken {
                    project.depot = Some((share.at, P::of(share.entrance?)));
                    let next = after_depot(project);
                    self.say("shares a rail depot with another of its lines".into());
                    self.stage = Stage::Rail(next);
                } else if tries >= CONFIRM_TRIES {
                    project.share = None;
                    self.stage = Stage::Rail(first_depot(project));
                } else {
                    self.retry(
                        Stage::Rail(RailStage::ShareBuilt { tries: tries + 1 }),
                        tries,
                        now,
                    );
                }
                None
            }
            RailStage::LinkBuilt { tries } => {
                let (origin, _) = self.rail.as_ref()?.depot?;
                let connected = company
                    .depots
                    .iter()
                    .any(|d| P::of(d.at).flat_distance(P::of(origin)) <= 2.0 && d.connected);
                if connected {
                    let next = after_depot(self.rail.as_ref()?);
                    self.stage = Stage::Rail(next);
                } else if tries >= CONFIRM_TRIES {
                    self.give_up_rail("its depot's track did not join", now);
                } else {
                    self.retry(
                        Stage::Rail(RailStage::LinkBuilt { tries: tries + 1 }),
                        tries,
                        now,
                    );
                }
                None
            }
            RailStage::LineMade { tries } => {
                let project = self.rail.as_mut()?;
                let stops = [project.built[0]?.id, project.built[1]?.id];
                // The line it opened: of those through its stations, one it
                // does not know yet.
                let known = |id: LineId| self.memo.rail_lines.contains(&id.0);
                if let Some(line) = company
                    .lines
                    .iter()
                    .find(|l| !known(l.id) && l.stops.iter().copied().eq(stops.iter().copied()))
                {
                    project.line = Some(line.id);
                    let key = project.key;
                    let entry = (line.id.0, project.cargo.as_str().to_owned());
                    let described = project.describe();
                    if !self.memo.served.contains(&key) {
                        self.memo.served.push(key);
                    }
                    if !self.memo.cargo_lines.contains(&entry) {
                        self.memo.cargo_lines.push(entry);
                    }
                    if project.signalled > 0
                        && !self.memo.looped.iter().any(|(l, _)| *l == line.id.0)
                    {
                        self.memo.looped.push((line.id.0, project.signalled));
                    }
                    for &span in &project.deferred {
                        if let Some(site) = super::LoopSite::planned(project, line.id, stops, span)
                        {
                            self.memo.keep_loop(site);
                        }
                    }
                    if project.modules == STATION_MODULES_LONG
                        && !self.memo.long.contains(&line.id.0)
                    {
                        self.memo.long.push(line.id.0);
                    }
                    if !self.memo.rail_lines.contains(&line.id.0) {
                        self.memo.rail_lines.push(line.id.0);
                    }
                    let before = project.money_before;
                    let reckoned = project.estimate;
                    let quoted = project
                        .facilities
                        .iter()
                        .fold(project.trialled, |v, &cost| v.saturating_add(cost));
                    self.chain_line(line.id.0);
                    self.say(format!("opened {described}"));
                    if let Some(before) = before {
                        let change = company.money.saturating_sub(before);
                        self.say(format!(
                            "track and facilities quoted at {quoted}, initially estimated up to {reckoned:.0}, company balance changed by {change:+} during construction"
                        ));
                    }
                    self.stage = Stage::Rail(RailStage::Buying);
                } else if tries >= CONFIRM_TRIES {
                    self.give_up_rail("its line did not open", now);
                } else {
                    self.retry(
                        Stage::Rail(RailStage::LineMade { tries: tries + 1 }),
                        tries,
                        now,
                    );
                }
                None
            }
            RailStage::Bought { before, tries } => {
                let new = self.purchase(company, &before);
                match new {
                    Some(vehicle) => {
                        let line = self.rail.as_ref()?.line?;
                        let action = Action::AssignLine(AssignLine {
                            vehicles: BoundedVec::new(vec![vehicle]).ok()?,
                            line: Some(line),
                            first_stop: None,
                        });
                        self.stage = Stage::Rail(RailStage::Assigned { vehicle, tries: 0 });
                        let out = self.act(&action, now);
                        if out.is_none() {
                            self.stage = Stage::Rail(RailStage::Bought { before, tries });
                            self.wake = Some(now + SETTLE);
                        }
                        out
                    }
                    None if tries >= CONFIRM_TRIES => {
                        if let Some(line) = self.rail.as_ref().and_then(|p| p.line) {
                            self.stop_fleet(line);
                        }
                        self.give_up_rail("its train did not come", now);
                        None
                    }
                    None => {
                        self.retry(
                            Stage::Rail(RailStage::Bought {
                                before,
                                tries: tries + 1,
                            }),
                            tries,
                            now,
                        );
                        None
                    }
                }
            }
            RailStage::Assigned { vehicle, tries } => {
                let line = self.rail.as_ref()?.line?;
                if company
                    .vehicles
                    .iter()
                    .any(|v| v.id == vehicle && v.line == Some(line))
                {
                    let described = self
                        .rail
                        .as_ref()
                        .map(RailProject::describe)
                        .unwrap_or_default();
                    self.say(format!("runs a train on {described}"));
                    // A passenger line's stations joined to the towns'
                    // streets, that people walk to them.
                    if self.rail.as_ref().is_some_and(|p| p.passengers) {
                        self.stage = Stage::Rail(RailStage::FrontStreets { end: 0 });
                        return None;
                    }
                    self.rail = None;
                    self.leg_now = None;
                    self.rest(now);
                } else if tries >= CONFIRM_TRIES {
                    if !self.may_act(now) {
                        self.retry(
                            Stage::Rail(RailStage::Assigned { vehicle, tries }),
                            tries,
                            now,
                        );
                        return None;
                    }
                    self.stop_fleet(line);
                    self.give_up_rail("its train did not take the line", now);
                    return self.return_idle(company, line, vehicle, now);
                } else {
                    self.retry(
                        Stage::Rail(RailStage::Assigned {
                            vehicle,
                            tries: tries + 1,
                        }),
                        tries,
                        now,
                    );
                }
                None
            }
            _ => None,
        }
    }

    /// The streets read by station `end`'s front: the nearest places to join
    /// them at, a street's end or its middle, those its own street reaches
    /// first along its front, then the verdict on its own street to the
    /// nearest; none such, the next station. The game counts its catchment
    /// along the streets from its entrance, its own street's length taken
    /// from what the walk reaches ([`rail::WALK`]).
    pub(super) fn rail_front_streets(&mut self, streets: Vec<AiStreet>, end: usize, now: Instant) {
        let Some(project) = self.rail.as_mut() else {
            return;
        };
        let Some(built) = project.built[end] else {
            self.next_front(end, now);
            return;
        };
        let station = built.station;
        let (a, b) = station.front(rail::FRONT_X[0], &project.land);
        let off = |j: &place::Join| {
            let p = P::of(j.at);
            a.flat_distance(p).min(b.flat_distance(p))
        };
        // On its building's side, beyond its front: its street need cross
        // neither the station nor its track to reach it.
        let mut near: Vec<place::Join> = streets
            .iter()
            .flat_map(place::joins)
            .filter(|j| station.across(P::of(j.at)).0 < rail::FRONT_X[0])
            .collect();
        near.sort_by(|x, y| off(x).total_cmp(&off(y)));
        // A node two streets meet at, once.
        near.dedup_by(|x, y| x.at == y.at);
        near.truncate(rail::FRONT_JOINS);
        match near.is_empty() {
            false => {
                project.front_joins = near;
                self.stage = Stage::Rail(RailStage::FrontVerdict {
                    end,
                    at: 0,
                    join: 0,
                });
            }
            true => {
                self.say("found no street to join its station to".into());
                self.next_front(end, now);
            }
        }
    }

    /// On from station `end`'s street: the other's, or the line is done.
    fn next_front(&mut self, end: usize, now: Instant) {
        if end == 0 {
            self.stage = Stage::Rail(RailStage::FrontStreets { end: 1 });
        } else {
            self.rail = None;
            self.leg_now = None;
            self.rest(now);
        }
    }

    /// Buys the train it chose: its engine and as many of its wagons as the
    /// stations' platforms take, at most [`WAGONS_MOST`].
    fn buy_train(&mut self, now: Instant) -> Option<Out> {
        let project = self.rail.as_ref()?;
        let (engine, wagon) = project.train.clone()?;
        let built = project.built[0]?;
        let platform =
            f64::from(built.station.last - built.station.first + 1) * rail::MODULE * 10.0;
        let room = (platform - f64::from(engine.length)).max(0.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let fit = (room / f64::from(wagon.length.max(1))).floor() as usize;
        let most = project.wagons_most;
        // And as many as its money buys behind its engine: its line may
        // have cost more than its train was chosen by.
        let afford = usize::try_from((self.money() - engine.price).max(0) / wagon.price.max(1))
            .unwrap_or(usize::MAX);
        let wagons = fit.min(afford).min(most);
        if wagons == 0 {
            self.give_up_rail("cannot fit or pay for even one carriage", now);
            return None;
        }
        let (origin, _) = project.depot?;
        let color = tint(&self.seat);
        let part = |m: &AiModel| ConsistPart {
            model: m.model.clone(),
            reversed: false,
            loads: BoundedVec::default(),
            color,
        };
        let mut consist = vec![part(&engine)];
        consist.extend(std::iter::repeat_n(part(&wagon), wagons));
        let n = consist.len();
        let action = Action::BuyVehicle(BuyVehicle {
            depot: ConstructionRef {
                file: Text::lossy(rail::DEPOT),
                at: origin,
            },
            consist: BoundedVec::new(consist).ok()?,
            groups: BoundedVec::new(vec![1; n]).ok()?,
            multiple_units: BoundedVec::new(vec![Text::lossy(""); n]).ok()?,
            depot_index: 0,
        });
        let before = self
            .company
            .as_ref()
            .map(|c| c.vehicles.iter().map(|v| v.id).collect())
            .unwrap_or_default();
        let bought = format!(
            "buys a train: {} and {wagons} {}",
            engine.model.as_str(),
            wagon.model.as_str()
        );
        self.model = Some(engine);
        self.stage = Stage::Rail(RailStage::Bought { before, tries: 0 });
        let out = self.act(&action, now);
        // Said once it is sent: until its hands may act again, it is not.
        if out.is_some() {
            self.say(bought);
        } else {
            self.stage = Stage::Rail(RailStage::Buying);
            self.wake = Some(now + SETTLE);
        }
        out
    }

    /// Opens the line: the first station loads the cargo, the second takes
    /// it off; passengers loaded where they may be, as the game's line
    /// window loads them; a rail stop's waits.
    fn open_rail(&mut self, now: Instant) -> Option<Out> {
        let project = self.rail.as_ref()?;
        // Passengers, the game's cargo 0, both ways; a cargo at its maker.
        let passengers = project.passengers;
        let index = if passengers {
            0
        } else {
            usize::from(
                project
                    .from
                    .outputs
                    .iter()
                    .find(|o| o.cargo == project.cargo)?
                    .index,
            )
        };
        let full = Fraction(1_000_000);
        let stop = |group: StationId, loads: bool| -> Option<LineStop> {
            let mut load = vec![false; index + 1];
            load[0] = true;
            load[index] = loads || passengers;
            Some(LineStop {
                group,
                terminal: Terminal {
                    station: 0,
                    terminal: 0,
                },
                alternatives: BoundedVec::default(),
                load_mode: LoadMode::LoadIfAvailable,
                min_wait: 0,
                max_wait: RAIL_MAX_WAIT,
                max_extra_wait: RAIL_EXTRA_WAIT,
                rules: StopRules {
                    load: BoundedVec::new(load).ok()?,
                    max_load: BoundedVec::new(vec![full; index + 1]).ok()?,
                    force_unload: false,
                    destroy_for_config_change: true,
                    destroy_for_refresh: true,
                },
                waypoints: BoundedVec::default(),
            })
        };
        let stops = vec![
            stop(project.built[0]?.id, true)?,
            stop(project.built[1]?.id, false)?,
        ];
        let name = if passengers {
            format!("{} {} train", project.from.name.as_str(), project.to.name())
        } else {
            format!(
                "{} {} train",
                project.from.name.as_str(),
                cargo_name(project.cargo.as_str())
            )
        };
        let action = Action::CreateLine(CreateLine {
            name: Text::lossy(&name),
            color: tint(&self.seat),
            line: LineData {
                stops: BoundedVec::new(stops).ok()?,
                modes: BoundedVec::new(vec![TRAIN_MODE]).ok()?,
                custom_filters: false,
                reservation_priority: 0,
            },
        });
        self.stage = Stage::Rail(RailStage::LineMade { tries: 0 });
        let out = self.act(&action, now);
        if out.is_none() {
            self.stage = Stage::Rail(RailStage::Opening);
            self.wake = Some(now + SETTLE);
        }
        out
    }

    /// The models the game offers: first its cargo's wagons, then engines.
    /// A train is the strongest engine it can afford with as many of the
    /// roomiest wagons as its stations' platforms take, at most
    /// [`WAGONS_MOST`].
    pub(super) fn rail_models(
        &mut self,
        stage: RailStage,
        models: Vec<AiModel>,
        now: Instant,
    ) -> Option<Out> {
        match stage {
            RailStage::Wagons => {
                let wagons: Vec<AiModel> = models
                    .into_iter()
                    .filter(|m| m.capacity > 0 && m.power == 0)
                    .collect();
                if wagons.is_empty() {
                    self.give_up_rail("found no wagon for its cargo", now);
                    return None;
                }
                // A long train where what there is to carry a round is more
                // than a short one holds: its fares over its length a year,
                // by the rounds a train of the 1920s makes.
                let project = self.rail.as_mut()?;
                let distance = P::of(project.from.pos).flat_distance(P::of(project.to.pos()));
                let roomiest = wagons.iter().map(|w| w.capacity).max().unwrap_or(0);
                let a_round = a_round(project.fares, distance);
                let long = !project.passengers && long_train(a_round, roomiest);
                if long {
                    project.modules = STATION_MODULES_LONG;
                    project.wagons_most = WAGONS_LONG;
                }
                project.wagons = wagons;
                if long {
                    self.say(format!(
                        "plans a train of up to {WAGONS_LONG} wagons: {a_round:.0} to carry a round"
                    ));
                }
                self.stage = Stage::Rail(RailStage::Land);
                None
            }
            RailStage::Engines => {
                let project = self.rail.as_ref()?;
                let wagon = project
                    .wagons
                    .iter()
                    .max_by(|a, b| {
                        let per = |m: &AiModel| f64::from(m.capacity) / f64::from(m.length.max(1));
                        per(a).total_cmp(&per(b))
                    })?
                    .clone();
                // What the line will cost before its train: its money must
                // leave the train.
                // By what its line is likely to cost, not the most it may
                // ([`TRAIN_OVERRUN`]): run 73's oil railway, reckoned at up
                // to 8.9 million, took 7.4, and its train, chosen by the
                // 8.9, was a mogul and six tank wagons before stations
                // built for twelve.
                #[allow(clippy::cast_possible_truncation)]
                let money = self.spendable()
                    - (project.estimate / LINE_OVERRUN * TRAIN_OVERRUN).ceil() as i64;
                // Not electric: its track has no catenary (a C 6/8 bought
                // for one, the game refused it the line; 2026-10-30). A
                // passenger train's engine for its coaches' speed at the
                // least a year; a cargo train's the strongest it can afford.
                let passenger = project
                    .passengers
                    .then(|| passenger_engine(&models, &wagon, PASSENGER_COACHES, money))
                    .flatten()
                    .cloned();
                let distance = P::of(project.from.pos).flat_distance(P::of(project.to.pos()));
                let units = project.fares / (distance.max(1.0) * econ::CARGO_FARE);
                let mut wagons_most = project.wagons_most;
                let freight = |wagons| {
                    freight_engine(&models, &wagon, wagons, money, units, distance).cloned()
                };
                // No engine its money buys hauls twelve: one that hauls six.
                let engine = passenger.or_else(|| freight(wagons_most)).or_else(|| {
                    (wagons_most > WAGONS_MOST && !project.passengers)
                        .then(|| {
                            wagons_most = WAGONS_MOST;
                            freight(WAGONS_MOST)
                        })
                        .flatten()
                });
                let Some(engine) = engine else {
                    self.give_up_rail("found no engine it can afford", now);
                    return None;
                };
                // Trestles for a slow train while they are offered: cheaper
                // than stone, and their 60 km/h costs it nothing.
                let trestle =
                    self.year() < costs::TRESTLE_UNTIL && engine.speed <= costs::TRESTLE_SPEED;
                let project = self.rail.as_mut()?;
                project.prices.trestle = trestle;
                project.engines = models;
                project.wagons_most = wagons_most;
                project.train = Some((engine, wagon));
                // Its whole line laid out before it builds anything.
                let (at, heading) = project.end(0)?;
                let laid = self.plan_rail(Node::on(at, heading));
                self.or_other_sites(laid, "found no route for its track", now);
                None
            }
            _ => None,
        }
    }
}

/// The most placements of each station a line is priced between before it
/// builds anything.
const PRICED_SITES: usize = 3;

/// What a line costs before its train: its two stations and depot, and the
/// cheapest track between their ends with a level crossing for every run
/// of streets it crosses, for the cheapest pair among the first
/// placements of each station ([`PRICED_SITES`]), which it then tries
/// first; or why there is no line.
fn estimate(project: &mut RailProject) -> Result<f64, &'static str> {
    let mut why = "found no place for a rail station";
    let mut best: Option<(f64, usize, usize)> = None;
    // Its searches run in the driver's agent: two lines priced, or three
    // routes not found, are enough.
    let (mut priced, mut failed) = (0, 0);
    for (i, a) in project.tries[0].iter().take(PRICED_SITES).enumerate() {
        for (j, b) in project.tries[1].iter().take(PRICED_SITES).enumerate() {
            if priced >= 2 || failed >= 3 {
                break;
            }
            // Each end towards the place the other station serves, as the
            // stations' ends are read once built.
            let ((from, leaving), _) = a.ends_toward(P::of(project.to.pos()));
            let ((to, out), _) = b.ends_toward(P::of(project.from.pos));
            let arrive = out + std::f64::consts::PI;
            let prices = &project.prices;
            let Some(cells) = rail::route(&project.land, prices, from, leaving, to, arrive) else {
                why = "found no route for its track";
                failed += 1;
                continue;
            };
            let Some(nodes) = rail::track(&project.land, prices, from, leaving, to, arrive, &cells)
            else {
                why = "found no heights for its track within its grade";
                continue;
            };
            #[allow(clippy::cast_precision_loss)]
            let crossings = rail::street_runs(&project.land, &cells).len() as f64;
            let cost = rail::cost(&nodes)
                + crossings * prices.crossing()
                + prices.stations_and_depot(project.modules);
            priced += 1;
            if best.is_none_or(|(c, _, _)| cost < c) {
                best = Some((cost, i, j));
            }
        }
    }
    let (cost, i, j) = best.ok_or(why)?;
    let a = project.tries[0].remove(i);
    project.tries[0].insert(0, a);
    let b = project.tries[1].remove(j);
    project.tries[1].insert(0, b);
    Ok(cost)
}

/// A piece as its verdict is asked before anything of the line is built:
/// its joins to the stations and to the pieces before it as new nodes.
fn trial(build: &TrackBuild) -> Option<TrackBuild> {
    let vertices: Vec<Vertex> = build
        .polyline
        .vertices
        .iter()
        .map(|v| Vertex {
            pos: v.pos,
            resolve: match &v.resolve {
                Resolve::Node(_) => Resolve::New,
                r => r.clone(),
            },
        })
        .collect();
    let mut out = build.clone();
    out.polyline.vertices = BoundedVec::new(vertices).ok()?;
    Some(out)
}

/// What follows its depot's joining: its passing loop, if it has one, else
/// its line.
fn after_depot(project: &RailProject) -> RailStage {
    if project.looped.is_empty() {
        RailStage::Opening
    } else {
        RailStage::LoopVerdict { lp: 0 }
    }
}

/// Where its depot is tried first once its stations stand: where its
/// trial passed, else straight out beyond its first station.
/// A depot by a station: the station's end its track joins and the heading
/// out of it; where its track joins, the heading into it, and the build.
type DepotBy = ((P, f64), (P, f64, tpf3mp_proto::action::ConstructionBuild));

/// Station `station`'s depot at place `place` ([`rail::depot_spot`]), its
/// line leaving towards `other`.
fn depot_by(
    station: &rail::Station,
    other: P,
    place: usize,
    year: i32,
    seed: i64,
    name: &str,
) -> Option<DepotBy> {
    let ((end, out), spot) = rail::depot_spot(station, other, place)?;
    Some((
        (end, out),
        rail::depot_turned(end, out, spot, year, seed, name)?,
    ))
}

fn first_depot(project: &mut RailProject) -> RailStage {
    let (end, place) = project.depot_plan.unwrap_or((0, 0));
    project.depot_far = place;
    RailStage::DepotVerdict { end }
}

/// What follows its passing loop number `lp`: its next loop, else its line.
fn next_loop(project: &RailProject, lp: usize) -> RailStage {
    if lp + 1 < project.looped.len() {
        RailStage::LoopVerdict { lp: lp + 1 }
    } else {
        RailStage::Opening
    }
}

impl Brain {
    /// Where its line's trains come from once its track is laid: a rail
    /// depot of its own whose join is within [`rail::DEPOT_SHARE`] of its
    /// first station's free end, shared; else one of its own to build.
    fn depot_or_share(&mut self, company: &AiCompany) -> RailStage {
        let Some(project) = self.rail.as_mut() else {
            return RailStage::DepotVerdict { end: 0 };
        };
        let Some(built) = project.built[0] else {
            return RailStage::DepotVerdict { end: 0 };
        };
        let (_, (end, _)) = built.station.ends_toward(P::of(project.to.pos()));
        project.share = company
            .depots
            .iter()
            .filter(|d| d.file.as_str() == rail::DEPOT && d.connected)
            .filter_map(|d| d.entrance.map(|j| (P::of(j).flat_distance(end), d)))
            .filter(|(far, _)| (30.0..=rail::DEPOT_SHARE).contains(far))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, d)| d.clone());
        if project.share.is_some() {
            RailStage::ShareVerdict
        } else {
            first_depot(project)
        }
    }
}

/// The track from a line's first station's free end to the join of the
/// depot it shares, arriving the way the depot's own track runs into it.
fn share_link(project: &RailProject, year: i32) -> Option<TrackBuild> {
    let built = project.built[0]?;
    let share = project.share.as_ref()?;
    let (_, (end, out)) = built.station.ends_toward(P::of(project.to.pos()));
    let join = P::of(share.entrance?);
    let origin = P::of(share.at);
    let into = (origin.y - join.y).atan2(origin.x - join.x);
    rail::depot_link(end, out, P { z: join.z, ..join }, into, year)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model as the game's models answer gives it.
    #[allow(clippy::too_many_arguments)]
    fn model(
        name: &str,
        price: i64,
        running: i64,
        capacity: u32,
        speed: u32,
        power: u32,
        tractive: u32,
        weight: u32,
        electric: bool,
    ) -> AiModel {
        AiModel {
            model: Text::lossy(name),
            price,
            running,
            capacity,
            speed,
            lifespan: 29_220,
            power,
            tractive,
            weight,
            length: 200,
            electric,
        }
    }

    /// The game's passenger trains of 1922 (run 59, build 40425).
    fn trains_1922() -> (Vec<AiModel>, AiModel) {
        let engines = vec![
            model(
                "atlantic_4_4_2",
                2_307_267,
                384_545,
                0,
                100,
                700,
                100,
                130,
                false,
            ),
            model("br75_4", 1_969_601, 328_267, 0, 90, 580, 85, 76, false),
            model("c6_8", 5_603_166, 933_861, 0, 90, 1_650, 150, 128, true),
            model(
                "china_jf1",
                4_043_232,
                673_872,
                0,
                80,
                1_150,
                250,
                100,
                false,
            ),
            model(
                "mogul_2_6_0",
                1_434_299,
                239_050,
                0,
                75,
                400,
                80,
                122,
                false,
            ),
            model(
                "russian_class_ob",
                1_699_182,
                283_197,
                0,
                60,
                441,
                95,
                52,
                false,
            ),
            model("handcar", 40_199, 6_700, 3, 40, 1, 1, 1, false),
        ];
        let coach = model("donnerbuechse", 293_404, 61_126, 15, 90, 0, 0, 20, false);
        (engines, coach)
    }

    #[test]
    fn a_passenger_train_runs_its_coaches_at_their_speed_for_the_least_a_year() {
        let (engines, coach) = trains_1922();
        // Run 59: about 9.9 million to spend after its line, the strongest
        // it could afford a 4 million freight engine slower than its coaches.
        let pick = |money| passenger_engine(&engines, &coach, PASSENGER_COACHES, money);
        let best = pick(9_900_000).unwrap();
        assert_eq!(best.model.as_str(), "br75_4");
        // Short of it with its coaches: the fastest it can afford.
        let short = 1_969_601 + 3 * 293_404 - 1;
        assert_eq!(pick(short).unwrap().model.as_str(), "mogul_2_6_0");
        assert!(pick(1_000_000).is_none());
        // A handcar never pulls a train; an electric engine never runs
        // without catenary.
        let weak: Vec<AiModel> = engines
            .iter()
            .filter(|m| m.model.as_str() == "handcar" || m.electric)
            .cloned()
            .collect();
        assert!(passenger_engine(&weak, &coach, PASSENGER_COACHES, i64::MAX).is_none());
    }

    #[test]
    fn a_line_with_more_to_carry_a_round_than_six_wagons_hold_gets_a_long_train() {
        // Run 68: 243 stone a year over 5.9 km, wagons of ten. About 127 a
        // round: twice what six hold.
        let fares = 243.0 * 5_900.0 * econ::CARGO_FARE;
        let each = a_round(fares, 5_900.0);
        assert!((110.0..140.0).contains(&each), "{each}");
        assert!(long_train(each, 10));
        // Wagons of 25 hold it in six; so does a line a third as long, its
        // rounds three times as many.
        assert!(!long_train(each, 25));
        assert!(!long_train(
            a_round(243.0 * 1_900.0 * econ::CARGO_FARE, 1_900.0),
            10
        ));
        // Nothing reckoned: a short train.
        assert!(!long_train(a_round(0.0, 5_900.0), 10));
        assert!(!long_train(each, 0));
    }

    #[test]
    fn an_engine_of_1922_pulls_twelve_wagons_slowly_up_its_hills() {
        let (engines, _) = trains_1922();
        let wagon = model("bulk_2_ok", 70_000, 11_700, 10, 80, 0, 0, 14, false);
        let br75 = engines
            .iter()
            .find(|m| m.model.as_str() == "br75_4")
            .unwrap();
        // Six loaded up 2.5 %: 220 t, 54 kN of its 85.
        assert!(hauls(br75, &wagon, WAGONS_MOST));
        // Twelve: 364 t, 89 kN up 2.5 %, more than it has; let climb at
        // half that, it hauls them.
        assert!(hauls(br75, &wagon, WAGONS_LONG));
        // And is the engine a long train of them is given.
        let pick = freight_engine(&engines, &wagon, WAGONS_LONG, 4_000_000, 300.0, 8_000.0);
        assert!(pick.is_some());
        // Not an engine with no pull to speak of.
        let weak = model("shunter", 300_000, 50_000, 0, 60, 200, 20, 30, false);
        assert!(!hauls(&weak, &wagon, WAGONS_LONG));
    }

    #[test]
    fn a_cargo_train_takes_the_engine_its_train_makes_most_with_not_the_strongest() {
        let (engines, _) = trains_1922();
        // Six tank wagons of ten, 80 km/h, over run 67's 8.9 km with 327
        // crude oil a year to carry: about 8.5 million to spend after its
        // line, the strongest it could afford the 4 million china_jf1.
        let wagon = model("liquid_2_zh", 70_000, 11_700, 10, 80, 0, 0, 12, false);
        let pick = |money| freight_engine(&engines, &wagon, WAGONS_MOST, money, 327.0, 8_893.0);
        let best = pick(8_500_000).unwrap();
        assert_eq!(
            best.model.as_str(),
            "br75_4",
            "as fast as its wagons, half the price and running"
        );
        // Short of it: the next that hauls them.
        assert_eq!(pick(1_900_000).unwrap().model.as_str(), "mogul_2_6_0");
        assert!(pick(1_000_000).is_none());
        // Nothing reckoned of what there is to carry: the same choice.
        let unknown = freight_engine(&engines, &wagon, WAGONS_MOST, 8_500_000, 0.0, 8_893.0);
        assert_eq!(unknown.unwrap().model.as_str(), "br75_4");
    }
}
