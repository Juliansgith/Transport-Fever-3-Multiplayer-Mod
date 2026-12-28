//! One AI player's mind (docs/AI_PLAYERS.md, "How the AI plays").
//!
//! The brain is a state machine its driver polls: it asks the driving game
//! one question at a time ([`Out::Ask`]), and sends one action at a time
//! ([`Out::Act`]) once the game's verdict on it is good, at no more than its
//! difficulty's pace. It confirms every action by reading the world again,
//! never by trusting that it happened. What it keeps for its next driver
//! travels as its memo ([`Brain::memo`]).
//!
//! Its first plays are road lines: it founds its company, then takes turns
//! between a town's buses and a cargo's trucks. For a town it stops buses
//! on the town's own streets by its districts' centres; for a cargo it
//! stops trucks on the streets by an industry that makes it and one that
//! takes it, joined by road. It puts a road depot beside a street, joined
//! to it as the construction tool joins one, opens the line and buys
//! vehicles onto it; then it keeps each line's vehicles at its difficulty's
//! count and moves on while its money lasts.

use std::{
    collections::BTreeMap,
    sync::Arc,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use tpf3mp_bridge::ai::{
    AiAnswer, AiCompany, AiDepot, AiIndustry, AiLine, AiModel, AiQuestion, AiRoute, AiStreet,
    AiTown,
};
use tpf3mp_proto::{
    AiDifficulty, BoundedVec, IntentRejection, Payload, PlayerId, Text,
    action::{
        Action, AssignLine, BuyVehicle, CompanyOp, ConsistPart, ConstructionRef, CreateLine,
        LineData, LineId, LineStop, LoadMode, LoanOp, LoanTerms, Pos, ResName, StationId,
        StopRules, Terminal, Tint, TownId, VehicleId,
    },
};

use crate::{
    chain::{self, Leg, Taker, unshipped},
    econ, money,
    place::{self, P},
    profile::{Profile, Strategy},
};

#[path = "expansion.rs"]
mod expansion;
pub use expansion::LoopSite;
#[path = "freight.rs"]
mod freight;
#[path = "markets.rs"]
mod markets;
#[path = "network.rs"]
mod network;
#[path = "train.rs"]
mod train;
pub use train::passenger_key;
#[path = "upkeep.rs"]
mod upkeep;

/// How long the brain waits for an answer before it asks again.
pub const ANSWER_WAIT: Duration = Duration::from_secs(15);
/// How long it gives the room to order and apply an action before it reads
/// the world to see it, and how often it reads again until it does.
pub const SETTLE: Duration = Duration::from_millis(1_500);
/// Reads after an action before the brain gives that step up.
pub const CONFIRM_TRIES: u32 = 8;
/// How far around a district's centre it looks for a street to stop on, in
/// metres.
pub const STOP_SEARCH: u32 = 260;
/// How close to the place it stopped at a station must stand to be the one
/// it built, in metres.
pub const MATCH_DISTANCE: f64 = 30.0;
/// The least distance between two of a line's stops, in metres.
pub const STOP_SPACING: f64 = 220.0;
/// How near a district's centre a stop of its own on no line must stand
/// for a project there to take it up, in metres: a project its last driver
/// left (a world reloaded, say) leaves its stops behind.
pub const STOP_REUSE: f64 = 260.0;
/// How near a town a depot of its own on the street must stand to serve a
/// line there, in metres.
pub const DEPOT_REACH: f64 = 1_500.0;
/// How many streets around a town it tries a depot by, each side of each.
pub const DEPOT_STREETS: usize = 8;
/// How many depot placements the game would build it prices before it
/// builds the best: one clear of what stands, the cheapest. A depot clears
/// the town buildings in its way, and in the fixture's towns the same depot
/// cost from 207,000 on open ground to over a million among houses
/// (2026-10-30, investigation/AI_PLAYERS_2026-10-29.md, "Depots").
pub const DEPOT_PRICED: usize = 6;
/// How many truck station placements it prices before it builds the
/// cheapest, as its depot's.
pub const STATION_PRICED: usize = 6;
/// How far around a town it reads the streets for its depot, at most, in
/// metres, and around the industry a truck line loads at.
pub const DEPOT_SEARCH: u32 = 700;
pub const DEPOT_SEARCH_CARGO: u32 = 300;
/// How many times it reads the streets again for its depot after the game
/// found the street it chose changed under it (split by another's build).
pub const DEPOT_READS: u32 = 2;
/// Towns it gives up on stay given up on for this long.
pub const GIVE_UP_FOR: Duration = Duration::from_secs(900);
/// How long a chain's leg no road joins is left out of its chains.
pub const DEAD_LEG_FOR: Duration = Duration::from_secs(3_600);
/// Bus models' transport mode, by the game's name.
pub const BUS: &str = "BUS";
/// The game's number for buses (`TransportMode.BUS`), as lines list modes.
pub const BUS_MODE: u16 = 3;
/// Trucks' transport mode, by the game's name, and its number (build
/// 40425).
pub const TRUCK: &str = "TRUCK";
pub const TRUCK_MODE: u16 = 4;
/// How far around a cargo's industry and the district that takes it it
/// looks for streets, and how near the district's centre its truck station
/// must stand, in metres: the station's catchment reaches 175 m from its
/// entrance (`entrance_exit.module`).
pub const CARGO_SEARCH: u32 = 200;
pub const CARGO_REACH: f64 = 140.0;
/// The least an industry must have made of a cargo over the last year for
/// trucks to carry it, and the least distance worth a truck line, in metres.
pub const CARGO_LEAST: u32 = 30;
pub const CARGO_NEAREST: f64 = 800.0;
/// The least a town must want of a cargo over what it is supplied for
/// trucks to carry it there (the town window's cargo demand).
pub const NEED_LEAST: u32 = 10;
/// The least money a production chain is begun with.
pub const CHAIN_MONEY: i64 = 1_500_000;

/// The minimum free cash for a standalone truck line. Chains and
/// railways have their own, higher, requirements.
const TRUCK_LINE_MONEY: i64 = 150_000;
/// The riders a new town line's bus is chosen for: about what the AI's
/// three-stop town lines carried at a time (6 of 36 seats, 5 of 12; the
/// long run of 2026-10-31).
pub const TOWN_RIDERS: u32 = 8;
/// How many of its settled lines must earn together for it to open twice
/// as many young lines at once.
pub const PROVEN_LINES: usize = 2;
/// What its settled lines must make a month before it begins a passenger
/// train: about what one costs to run, its engine and coaches (the long
/// runs' China JF1, 673,872 a year, and six coaches at 61,126).
pub const TRAIN_EARNING: i64 = 90_000;
/// How near a town's centre a passenger station of its own must stand for
/// a bus line in that town to run to it, in metres.
pub const FEEDER_REACH: f64 = 1_200.0;
/// The towns a passenger train joins: each of at least this many buildings,
/// this far apart, in metres.
pub const PASSENGER_TOWN: u32 = 150;
pub const PASSENGER_FROM: f64 = 3_000.0;
pub const PASSENGER_MOST: f64 = 10_000.0;
/// The share of two towns' people who travel between them that a new bus
/// line is reckoned to win: the fixture player's trains carry four in five
/// of those between the towns they join; a bus of 1922 is no faster than
/// their cars. Run 63's four buses between Hunstanton and Dinnington St
/// John's (297 such people) ran half full to four fifths, some 75 fares a
/// year where all of them would ride 188.
pub const BUS_SHARE: f64 = 0.4;
/// The least a line must be reckoned to make a year to be opened for what
/// it earns, and the most years it may take to earn itself back.
pub const LINE_PROFIT_LEAST: f64 = 50_000.0;
pub const PAYBACK_MOST: f64 = 3.5;
/// The share of two towns' people who travel between them that a railway
/// between them is reckoned to win, and the least their fares must come to
/// a year for one to be begun: a passenger train costs some six million
/// laid and bought and a third of a million a year to run before its
/// coaches, and every one of the AI's lost money while its towns' people
/// were not counted (runs 43 to 59).
pub const TRAIN_SHARE: f64 = 0.8;
pub const TRAIN_FARES_LEAST: f64 = 1_500_000.0;
/// The least a cargo's fares by train must be reckoned to come to a year
/// for its railway to be begun before the AI's settled lines earn what a
/// train costs ([`TRAIN_EARNING`]): what it makes and a town may take,
/// times how far, at the game's fare. A train costs some 0.9 million a
/// year to run and five to lay and buy; the fixture player's cargo trains
/// take 5 to 7 million a year.
pub const CARGO_TRAIN_FARES_LEAST: f64 = 2_000_000.0;
/// The furthest a cargo railway's ends may lie apart.
pub const CARGO_TRAIN_MOST: f64 = 9_000.0;
/// The rounds of its line a vehicle must have had time for before the line
/// is judged by its load and money, and before one that earned nothing is
/// closed as carrying no one: a fare is paid where a rider gets off, and a
/// round between two towns takes most of a year (run 63: 792 s one way
/// between Hunstanton and Penzance, where a line's first seven months
/// without a fare had closed it; its buses then ran four fifths full).
pub const ROUNDS_JUDGED: f64 = 3.0;
pub const ROUNDS_DEAD: f64 = 2.0;
/// The nearest two towns a bus line joins may lie: nearer, their people
/// walk, and a fare pays by the metre.
pub const INTERCITY_FROM: f64 = 700.0;
/// What a bus line's stops, and a road depot, are reckoned to cost before
/// the game prices them: a depot stood 207,000 on open ground and up to a
/// million among houses in the fixture.
pub const STOPS_BUILT: f64 = 60_000.0;
pub const DEPOT_BUILT: f64 = 250_000.0;
/// A truck station's reckoned cost, as a depot's.
pub const TRUCK_STATION_BUILT: f64 = 350_000.0;
/// The vehicles a line opens with at most, whatever it is reckoned to
/// need: the rest come as it runs full ([`upkeep`]), what it reckoned
/// being a reckoning.
pub const FLEET_FIRST_MOST: usize = 4;
/// A bus and a truck as it reckons with them where it has read no year's
/// models (it reads them before its first survey): 1922's.
pub const BUS_RECKONED: econ::Runs = econ::Runs {
    capacity: 12.0,
    speed: 28.0,
    price: 202_667.0,
    running: 33_778.0,
    rail: false,
};
pub const TRUCK_RECKONED: econ::Runs = econ::Runs {
    capacity: 10.0,
    speed: 40.0,
    price: 100_000.0,
    running: 17_000.0,
    rail: false,
};
/// What the game's verdict says of a build through something in its way.
pub const COLLISION: &str = "Collision";
/// How long a road vehicle waits at a stop at most, and for more to load,
/// in the game's seconds in millionths: the game's line window's for a road
/// stop (`line_util.tl`, `makeNewStop`). A bus that waited none left every
/// stop before anyone boarded: no AI bus line carried a passenger in the
/// long run of 2026-10-30, all losing their running costs.
pub const ROAD_MAX_WAIT: i64 = 600_000_000;
pub const ROAD_EXTRA_WAIT: i64 = 30_000_000;
/// Cargo routes it puts to the game's pathfinder, at most, per choice.
pub const ROUTE_TRIES: usize = 5;
/// Whether an AI plans truck lines for cargo: on since its trucks carried
/// fuel and meat from industries to towns that need them in the real game,
/// alike in both games of a room (2026-10-30, run 22;
/// investigation/AI_PLAYERS_2026-10-29.md, "Trucks").
pub const CARRIES_CARGO: bool = true;
/// Below this much money a mind borrows, while its difficulty lets it: a
/// bus line costs about this much in the 1920s.
pub const BORROW_BELOW: i64 = 400_000;

/// What the brain wants of its driver now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    /// Ask the driving game this.
    Ask(AiQuestion),
    /// Send this action for the seat.
    Act(Payload),
}

/// What it keeps for its next driver: the towns and cargo routes it
/// serves ([`Serves::key`]), those it gave up on, and the cargo each of its
/// truck lines carries, by the room's line id.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memo {
    pub served: Vec<u32>,
    pub given_up: Vec<u32>,
    pub cargo_lines: Vec<(u32, String)>,
    /// Its rail lines, by the room's line id: kept out of its buses'.
    pub rail_lines: Vec<u32>,
    /// Its rail lines with signalled passing loops, and how many: room for
    /// a train more than its loops.
    pub looped: Vec<(u32, u8)>,
    /// The lines it closed, the latest [`CLOSED_KEPT`]: each one's room id,
    /// kind ([`Kind::code`]) and what it made over its last year, a loss. A
    /// kind is judged by these as well as by its lines still running.
    pub closed: Vec<(u32, u8, i64)>,
    /// Its production chains' lines, each chain's by the room's line ids,
    /// the latest [`CHAINS_KEPT`]: no line of a chain is judged while
    /// another of it is young, its cargo not yet come. Run 48's Normal AI
    /// closed a fuel line six months in, eight minutes after the crude oil
    /// line feeding its refinery opened.
    pub chains: Vec<Vec<u32>>,
    /// Its rail lines with long stations, for trains of
    /// [`crate::train::WAGONS_LONG`] wagons: a train more on one is as long.
    pub long: Vec<u32>,
    /// Freight loops postponed until their single-track start pays for itself.
    pub deferred: Vec<LoopSite>,
    /// A road line's proven depot. None for a road or rail line
    /// where the last purchase or assignment was never confirmed.
    pub dispatch: Vec<(u32, Option<Pos>)>,
}

/// A memo as drivers before the long stations kept it.
#[derive(Deserialize)]
struct MemoChains {
    served: Vec<u32>,
    given_up: Vec<u32>,
    cargo_lines: Vec<(u32, String)>,
    rail_lines: Vec<u32>,
    looped: Vec<(u32, u8)>,
    closed: Vec<(u32, u8, i64)>,
    chains: Vec<Vec<u32>>,
}

/// A memo as drivers before the chains kept it.
#[derive(Deserialize)]
struct MemoClosed {
    served: Vec<u32>,
    given_up: Vec<u32>,
    cargo_lines: Vec<(u32, String)>,
    rail_lines: Vec<u32>,
    looped: Vec<(u32, u8)>,
    closed: Vec<(u32, u8, i64)>,
}

/// A memo as drivers before the closed lines kept it.
#[derive(Deserialize)]
struct MemoBefore {
    served: Vec<u32>,
    given_up: Vec<u32>,
    cargo_lines: Vec<(u32, String)>,
    rail_lines: Vec<u32>,
    looped: Vec<(u32, u8)>,
}

impl Memo {
    /// The memo its last driver left, of this version or one before: what
    /// an older one lacks, none.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        if let Ok(memo) = postcard::from_bytes::<Self>(bytes) {
            return Some(memo);
        }
        // Older layouts ended with chains, long or deferred. Read
        // each whole suffix, keeping any previously deferred loops.
        if let Ok((m, tail)) = postcard::take_from_bytes::<MemoChains>(bytes) {
            let (long, tail) = if tail.is_empty() {
                (Vec::new(), tail)
            } else {
                postcard::take_from_bytes(tail).ok()?
            };
            let deferred = if tail.is_empty() {
                Vec::new()
            } else {
                let (d, rest) = postcard::take_from_bytes(tail).ok()?;
                if !rest.is_empty() {
                    return None;
                }
                d
            };
            return Some(Self {
                served: m.served,
                given_up: m.given_up,
                cargo_lines: m.cargo_lines,
                rail_lines: m.rail_lines,
                looped: m.looped,
                closed: m.closed,
                chains: m.chains,
                long,
                deferred,
                dispatch: Vec::new(),
            });
        }
        if let Ok(m) = postcard::from_bytes::<MemoClosed>(bytes) {
            return Some(Self {
                served: m.served,
                given_up: m.given_up,
                cargo_lines: m.cargo_lines,
                rail_lines: m.rail_lines,
                looped: m.looped,
                closed: m.closed,
                chains: Vec::new(),
                long: Vec::new(),
                deferred: Vec::new(),
                dispatch: Vec::new(),
            });
        }
        let m = postcard::from_bytes::<MemoBefore>(bytes).ok()?;
        Some(Self {
            served: m.served,
            given_up: m.given_up,
            cargo_lines: m.cargo_lines,
            rail_lines: m.rail_lines,
            looped: m.looped,
            closed: Vec::new(),
            chains: Vec::new(),
            long: Vec::new(),
            deferred: Vec::new(),
            dispatch: Vec::new(),
        })
    }
}

/// A survey or departure can wait for simulated travel, with a
/// real-time ceiling. A human action gap, quote timeout or cash
/// retry runs in real time alone. Keep the two clocks separate.
#[derive(Clone, Copy, Debug)]
enum Due {
    At(Instant),
    Travel {
        since: Instant,
        seconds: f64,
        latest: Instant,
    },
}

impl Due {
    fn travel(now: Instant, seconds: f64, cap: Duration) -> Self {
        Self::Travel {
            since: now,
            seconds,
            latest: now + cap,
        }
    }

    fn at(self, speed: u16) -> Instant {
        match self {
            Self::At(at) => at,
            Self::Travel {
                since,
                seconds,
                latest,
            } => {
                if speed == 0 {
                    return latest;
                }
                let left = latest.saturating_duration_since(since);
                since
                    + Duration::from_secs_f64(
                        (seconds * 100.0 / f64::from(speed)).min(left.as_secs_f64()),
                    )
            }
        }
    }

    /// Settle the time at the old rate exactly once per speed change.
    /// No time advances on a paused road. Never postpone a due order.
    fn change_speed(&mut self, now: Instant, previous: u16) {
        if let Self::Travel {
            since,
            seconds,
            latest,
        } = *self
        {
            let at = self.at(previous);
            if now >= at {
                *self = Self::At(at);
            } else if now > since {
                let elapsed = now.duration_since(since).as_secs_f64() * f64::from(previous) / 100.0;
                *self = Self::Travel {
                    since: now,
                    seconds: (seconds - elapsed).max(0.0),
                    latest,
                };
            }
        }
    }
}

/// Dispatch outside construction. Only a response to actual demand
/// gets a service announcement, once its assignment is confirmed.
#[derive(Debug, Clone)]
struct Dispatch {
    line: LineId,
    depot: AiDepot,
    reason: Option<&'static str>,
}

/// A new line's vehicles still to come: each leaves its share of a round
/// after the one before, so they run spread along it, while the AI looks to
/// its next line. Run 68's Normal AI, waiting on each of a truck line's four
/// before anything else, planned nothing for a year of the game, six
/// million in hand and its loan taking 300,000 a month.
#[derive(Debug, Clone)]
struct Owed {
    line: LineId,
    /// The vehicles the line is to have.
    fleet: usize,
    /// The purchase price on this line. A new service elsewhere
    /// may have picked a different vehicle in the meantime.
    model: AiModel,
    /// The game's seconds between two of them.
    apart: f64,
    /// When its next one is due.
    due: Due,
}

/// How long after money ran short an owed vehicle is tried again.
const OWED_RETRY: Duration = Duration::from_secs(60);

/// The money, to spend, with which a look at its cargo's railways comes
/// before a bus line: what a line of some six kilometres, long stations and
/// a train of twelve came to in runs 68 and 69, its reserves counted.
const RAIL_FIRST_MONEY: i64 = 10_000_000;
/// Money to spend beyond which, on a loan, it does not wait on its young
/// lines before another: ten months of a 13 million loan's payments.
const IDLE_MONEY: i64 = 3_000_000;

/// How many such looks it takes, one railway given up after another,
/// before its buses get their turn.
const RAIL_LOOKS: u8 = 3;

/// How much of a road line's reckoned cost it must have in hand to begin
/// it: its stops and depot cost what the game says, not what it reckoned.
const CAPITAL_MARGIN: f64 = 1.5;

/// How many production chains its memo keeps.
pub const CHAINS_KEPT: usize = 16;

/// How many settled or closed lines of a kind its money judges that kind
/// by; a passenger train, dearer than any, by one.
pub const KIND_JUDGED: usize = 2;
/// How many closed lines its memo keeps.
pub const CLOSED_KEPT: usize = 16;

/// The kinds of line it weighs by what they earn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bus,
    Truck,
    /// A cargo train.
    Rail,
    /// A passenger train: some six million laid and bought, a million a
    /// year to run. Run 46's lost 695,803 in its first eight months, its
    /// stations fed by buses, and the Hard AI planned another at once.
    Passengers,
}

impl Kind {
    fn code(self) -> u8 {
        match self {
            Kind::Bus => 0,
            Kind::Truck => 1,
            Kind::Rail => 2,
            Kind::Passengers => 3,
        }
    }

    /// A train of either kind, dearer than any bus or truck, judged by one.
    fn judged_by(self) -> usize {
        if matches!(self, Kind::Passengers | Kind::Rail) {
            1
        } else {
            KIND_JUDGED
        }
    }
}

/// What a line serves.
#[derive(Debug, Clone)]
enum Serves {
    /// A town's districts, by bus.
    Town(AiTown),
    /// Two towns, by bus: the people of each who work and shop in the other
    /// ([`AiTown::travel`]), its stops by the districts' centres of both.
    Towns(Box<(AiTown, AiTown)>),
    /// A cargo from the industry that makes it to its taker, by truck: a
    /// town that needs it (unloading by the centre of the district that
    /// takes it, its project's second centre), or an industry that makes
    /// something of it (unloading at its own station).
    Cargo {
        cargo: ResName,
        from: AiIndustry,
        to: Taker,
    },
}

/// A cargo route it may carry: what [`Serves::Cargo`] holds.
type CargoRoute = Leg;

#[derive(Clone, Debug)]
struct TruckRoute {
    leg: CargoRoute,
    /// Available for this leg after allowing for earlier buyers. Keep
    /// that limit through route pricing and the actual model quote.
    available: u32,
    /// Straight-line value before asking for the route each way.
    worth: f64,
}

fn truck_path(route: &CargoRoute, returning: bool) -> AiQuestion {
    let (a, b) = (route.from.pos, route.to.pos());
    let (from, to) = if returning { (b, a) } else { (a, b) };
    AiQuestion::Route { from, to }
}

/// Minimum unserved travellers before budgeting for a rival
/// route without a working connection of our own.
const RIVAL_GAP: u32 = 120;

/// One public line can call at many stops. Its presence in both town
/// windows is the same evidence, never two separate services. Either
/// destination list may be truncated.
fn rival_lines(a: &AiTown, b: &AiTown) -> u8 {
    let count = |x: &AiTown, y: &AiTown| {
        let linked = u8::from(x.linked.contains(&y.id));
        x.travel
            .iter()
            .find(|t| t.to == y.id)
            .map_or(linked, |t| t.services.max(linked))
    };
    count(a, b).max(count(b, a))
}

/// The proposed connection and at least two other destinations.
/// Public stops show the extent of the network, never who owns it.
fn well_connected(town: &AiTown) -> bool {
    town.rivals > 0 && town.linked.len() >= 3
}

fn between(from: &AiTown, to: &AiTown) -> u32 {
    from.travel
        .iter()
        .find(|t| t.to == to.id)
        .map_or(0, |t| t.people.saturating_sub(t.riding))
}

fn passenger_fares(a: &AiTown, b: &AiTown, d: f64) -> f64 {
    f64::from(between(a, b).saturating_add(between(b, a))) * TRAIN_SHARE * econ::LINK_FARE * d
}

/// Stable project keys share the existing memo. The top bit keeps them
/// apart from ordinary town ids. Preserve the byte order of older drivers.
fn project_key(bytes: impl IntoIterator<Item = u8>) -> u32 {
    // FNV-1a, as for passenger railways.
    let mut h: u32 = 0x811c_9dc5;
    for byte in bytes {
        h ^= u32::from(byte);
        h = h.wrapping_mul(0x0100_0193);
    }
    h | 0x8000_0000
}

fn route_key(from: Pos, cargo: &str) -> u32 {
    project_key(
        from.x
            .to_le_bytes()
            .into_iter()
            .chain(from.y.to_le_bytes())
            .chain(cargo.bytes()),
    )
}

/// Failure to fit a railway into a particular pair of sites says
/// nothing about another customer or the road between these two.
fn rail_site_key(source: u32, to: Pos) -> u32 {
    project_key(
        source
            .to_le_bytes()
            .into_iter()
            .chain(to.x.to_le_bytes())
            .chain(to.y.to_le_bytes())
            .chain(*b"rail"),
    )
}

/// The centre of a town district moves with new buildings. Keep
/// failed surveys tied to the customer, independently for each cargo
/// and mode. An industry stays at its construction's position.
fn destination_key(source: u32, to: &Taker) -> u32 {
    match to {
        Taker::Town { town, .. } => town_site_key(source, town.id),
        Taker::Industry(i) => rail_site_key(source, i.pos),
    }
}

/// A losing combination leaves both the customer and producer
/// available to other routes.
fn supply_key(outlet: u32, source: Pos) -> u32 {
    project_key(
        outlet
            .to_le_bytes()
            .into_iter()
            .chain(source.x.to_le_bytes())
            .chain(source.y.to_le_bytes())
            .chain(*b"input"),
    )
}

fn town_site_key(source: u32, town: TownId) -> u32 {
    project_key(
        source
            .to_le_bytes()
            .into_iter()
            .chain(town.0.to_le_bytes())
            .chain(*b"site"),
    )
}

fn buyer_key(source: u32, town: TownId) -> u32 {
    project_key(
        source
            .to_le_bytes()
            .into_iter()
            .chain(town.0.to_le_bytes())
            .chain(*b"buyer"),
    )
}

/// A feeder serves a particular station. A town can acquire a second
/// station years after the first or have its own buses long before either.
fn feeder_key(station: StationId) -> u32 {
    project_key(station.0.to_le_bytes().into_iter().chain(*b"feeder"))
}

fn bus_pair_key(a: TownId, b: TownId) -> u32 {
    let (low, high) = if a.0 <= b.0 { (a.0, b.0) } else { (b.0, a.0) };
    project_key(
        low.to_le_bytes()
            .into_iter()
            .chain(high.to_le_bytes())
            .chain(*b"buses"),
    )
}

/// A cargo's short name: its file's stem (`::/cargos/grain/grain.cargo`
/// is `grain`).
fn cargo_name(cargo: &str) -> &str {
    cargo
        .rsplit('/')
        .next()
        .and_then(|file| file.split('.').next())
        .unwrap_or(cargo)
}

impl Serves {
    fn key(&self) -> u32 {
        match self {
            Self::Town(town) => town.id.0,
            Self::Towns(pair) => bus_pair_key(pair.0.id, pair.1.id),
            Self::Cargo { cargo, from, .. } => route_key(from.pos, cargo.as_str()),
        }
    }

    /// What it says of the line: "a bus line in Didcot", "a truck line
    /// carrying grain from ... to ...".
    fn describe(&self) -> String {
        match self {
            Self::Town(town) => format!("a bus line in {}", town.name.as_str()),
            Self::Towns(pair) => format!(
                "a bus line between {} and {}",
                pair.0.name.as_str(),
                pair.1.name.as_str()
            ),
            Self::Cargo {
                cargo, from, to, ..
            } => format!(
                "a truck line carrying {} from {} to {}",
                cargo_name(cargo.as_str()),
                from.name.as_str(),
                to.name()
            ),
        }
    }

    /// Where its depot goes: the town, or the industry that makes the cargo.
    fn pos(&self) -> Pos {
        match self {
            Self::Town(town) => town.pos,
            Self::Towns(pair) => pair.0.pos,
            Self::Cargo { from, .. } => from.pos,
        }
    }

    fn cargo(&self) -> Option<&ResName> {
        match self {
            Self::Town(_) | Self::Towns(_) => None,
            Self::Cargo { cargo, .. } => Some(cargo),
        }
    }

    /// How far around a site it asks for streets, and how near its centre
    /// a stop must stand (none: anywhere it asked).
    fn search(&self) -> (u32, Option<f64>) {
        match self {
            Self::Town(_) | Self::Towns(_) => (STOP_SEARCH, None),
            Self::Cargo { .. } => (CARGO_SEARCH, Some(CARGO_REACH)),
        }
    }
}

fn usable_road(m: &AiModel) -> bool {
    !m.model.as_str().is_empty() && m.capacity > 0 && m.speed > 0 && m.price > 0 && m.running >= 0
}

/// Never pay more or lose speed or capacity on a live recheck.
/// Callers first discard incomplete road offers.
fn matching_offer<'a>(models: &'a [AiModel], quote: &AiModel) -> Option<&'a AiModel> {
    models
        .iter()
        .filter(|m| {
            m.capacity >= quote.capacity
                && m.speed >= quote.speed
                && m.price <= quote.price
                && m.running <= quote.running
        })
        .min_by_key(|m| (m.model != quote.model, m.price, m.running))
}

#[allow(clippy::cast_precision_loss)]
fn road_runs(model: &AiModel) -> econ::Runs {
    econ::Runs {
        capacity: f64::from(model.capacity),
        speed: f64::from(model.speed),
        price: model.price as f64,
        running: model.running as f64,
        rail: false,
    }
}

#[derive(Debug, Clone, Copy)]
struct TruckQuote {
    units: f64,
    dispatch_metres: f64,
    delivery_seconds: u32,
    road: econ::Road,
    truck: econ::Runs,
}

/// Only commit to a fleet once the game has priced every building.
/// Earlier checks include just the costs already known.
#[derive(Clone, Copy)]
enum TruckWorks {
    AtLeast(i64),
    Quoted(i64),
}

#[derive(Clone, Copy, Debug)]
struct SharedGarage {
    other: Pos,
    narrow: bool,
}

/// A line it is building.
#[derive(Debug, Clone)]
struct Project {
    feeder: Option<StationId>,
    truck: Option<TruckQuote>,
    /// The bus or cargo-compatible truck used to price this service.
    road_model: Option<AiModel>,
    /// Retain the compatible catalogue until the actual depot and
    /// terminal prices are known. Only commit to a fleet at that point.
    trucks: Vec<AiModel>,
    /// A truck station whose construction must wait for the other
    /// end's depot quote. Both prices must leave money for the trucks.
    station_pending: Option<usize>,
    /// A shared garage or a branch on credit has a firm cost
    /// ceiling. Quote it before buying stops and check it again
    /// on the new street survey after those orders.
    depot_limit: Option<i64>,
    /// Preliminary site and construction seeds. Pricing a
    /// garage must not change the order of the real proposals.
    quote_rng: Option<u64>,
    shared_garage: Option<SharedGarage>,
    /// A valid placement was rejected only for its price. Do not
    /// blacklist a reachable customer while the bank is being repaid.
    site_too_dear: bool,
    serves: Serves,
    /// Districts' centres still to find a street by, nearest first.
    centres: Vec<Pos>,
    /// The streets found by each centre, best first, and the centre.
    sites: Vec<Vec<AiStreet>>,
    site_at: Vec<Pos>,
    /// Only the fresh street reply at the depot site indexes its proposals.
    streets: Vec<AiStreet>,
    /// A different, pre-existing station beside a requested build
    /// cannot confirm that the game actually applied the order.
    previous_stations: Vec<StationId>,
    /// Two routes can have the same endpoints. Only a new id can
    /// confirm our order, even after a handover with an old memo.
    previous_lines: Vec<LineId>,
    /// Where it stopped buses, and the station there once seen.
    stops: Vec<(P, Option<StationId>)>,
    depot: Option<AiDepot>,
    /// Depot placements still to try: street index and side.
    depot_tries: Vec<(usize, f64)>,
    /// Depot placements the game would build, priced: what it would cost,
    /// how many things that stand it would touch, its street's index, and
    /// the build itself.
    depot_priced: Vec<Priced>,
    /// How many times it read the streets for its depot.
    depot_reads: u32,
    /// A cargo's truck station placements still to try, in the district
    /// that takes it: index into its site's streets, and side.
    station_tries: Vec<(usize, f64)>,
    /// Truck station placements the game would build, priced, as its
    /// depot's ([`Priced`]).
    station_priced: Vec<Priced>,
    line: Option<LineId>,
    /// Service keys claimed only by this opening. Releasing a second
    /// buyer must not release the first buyer's existing supply route.
    new_claims: Vec<u32>,
    /// The vehicles it opens with: what it is reckoned to need, within
    /// [`FLEET_FIRST_MOST`], its difficulty's first count at least.
    fleet: usize,
    /// How long a vehicle is reckoned to take round the line, in the
    /// game's seconds (0: not reckoned): its vehicles leave the depot that
    /// long apart, shared out, as a player sends them. Three buses bought
    /// at once ran one behind the other and carried what one would (run
    /// 63).
    round: f64,
}

impl Project {
    /// This first quote only tests whether a branch is affordable.
    /// Recheck the streets and choose a site after building the stops.
    fn pricing_branch(&self) -> bool {
        self.depot_limit.is_some() && self.shared_garage.is_none() && self.stops.is_empty()
    }

    /// Another driver can inherit the line before its first vehicle.
    /// Reserve these destinations as soon as the line is confirmed,
    /// so a second terminal and line cannot be built for the same job.
    fn reserve(&mut self, memo: &mut Memo) {
        let key = self.serves.key();
        let buyer = match &self.serves {
            Serves::Cargo {
                to: Taker::Town { town, .. },
                ..
            } => Some(buyer_key(key, town.id)),
            _ => None,
        };
        for id in std::iter::once(key)
            .chain(self.feeder.map(feeder_key))
            .chain(buyer)
        {
            if !memo.served.contains(&id) {
                memo.served.push(id);
                self.new_claims.push(id);
            }
        }
    }
}

/// A depot placement the game would build: its cost, what it touches that
/// stands, its street's index, and the build.
#[derive(Debug, Clone)]
struct Priced {
    cost: i64,
    touches: u16,
    street: usize,
    build: tpf3mp_proto::action::ConstructionBuild,
}

/// An actual interchange, with a special case for a company's
/// only route when it faces a rival or cannot cover its sites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BusConnection {
    None,
    Interchange,
    ExposedOpening,
}

/// Price and recheck loans against the same public journeys. Never
/// rebuild the town index for every offer or reuse it on a later survey.
#[derive(Debug)]
struct BusMarkets {
    towns: Vec<AiTown>,
    pairs: Vec<(usize, usize)>,
}

/// A possible buyer for one producer's output. Compare orders
/// individually so the bank never counts a shipment twice.
#[derive(Clone, Copy, Debug)]
struct DirectOrder {
    units: f64,
    road: econ::Road,
    delivery_seconds: u32,
}

impl DirectOrder {
    fn quote(self, truck: econ::Runs) -> TruckQuote {
        TruckQuote {
            units: self.units,
            road: self.road,
            truck,
            delivery_seconds: self.delivery_seconds,
            dispatch_metres: 0.0,
        }
    }
}

/// Evidence held only until the bank confirms the current offers.
#[derive(Clone, Debug)]
enum Opening {
    Passengers(Arc<BusMarkets>),
    Railway,
    Other,
    Delivery {
        trucks: Arc<[econ::Runs]>,
        orders: Arc<[DirectOrder]>,
        railway: bool,
    },
}

/// Where the brain is.
#[derive(Debug, Clone)]
enum Stage {
    /// Building a rail line ([`train::RailStage`]).
    Rail(train::RailStage),
    /// An existing railway, still running, adding one passing loop.
    Expand(expansion::Check),
    /// Caring for its lines ([`upkeep::Upkeep`]).
    Upkeep(upkeep::Upkeep),
    /// Reading its company.
    Look,
    /// Its company's founding sent: reading until it plays for it.
    Founding {
        tries: u32,
    },
    /// Read the current vehicle catalogue before comparing startup loans.
    StartingPrice,
    /// Compare the risk of a higher principal with visible demand.
    StartingMarkets,
    /// One final read while rivals are still assigning their first buses.
    ConfirmMarket,
    /// All passenger opportunities are taken. A factory with
    /// paying customers can still justify borrowing to start.
    StartingFreight {
        towns: Arc<[AiTown]>,
        railway: bool,
    },
    /// One product with one or more possible town destinations.
    StartingTruck {
        cargo: ResName,
        orders: Arc<[DirectOrder]>,
        railway: bool,
    },
    StartingTerms(Opening),
    /// A loan taken: reading until it owes one more.
    Borrowing {
        before: u8,
        tries: u32,
    },
    /// The order can reach the game after the next statement.
    /// A regular instalment also changes the remaining balance.
    Repaying {
        id: Option<i64>,
        before: u8,
        tries: u32,
    },
    /// Choosing a town.
    Survey,
    /// The unbuilt partner of a shared opening. Refresh the
    /// balance and the public journeys before considering it.
    CheckPartner([Pos; 2]),
    Partner([Pos; 2]),
    /// A single intercity bus opportunity beside two unproven lines.
    Branch {
        early: bool,
    },
    /// Reading what towns need, for a cargo to carry.
    SurveyNeeds,
    /// A single bus opening can lose out to a better direct delivery.
    CompareOpening(network::BusOpening),
    /// Choosing a cargo to carry.
    SurveyIndustries {
        checked_passengers: bool,
    },
    TruckModels,
    /// A directional bus path, then the return. No stops placed yet.
    BusRoad {
        outward: Option<u32>,
    },
    /// Check a cargo route loaded, then the empty return.
    Route {
        outward: Option<u32>,
    },
    /// Asking whether its planned chain's later leg `leg`, one trucks must
    /// carry, is joined by road, before any of the chain is built: run 43's
    /// and run 48's meat railways, from a farm that makes meat only of
    /// grain, ran empty when the grain leg found no road after them.
    ChainRoads {
        leg: usize,
        outward: Option<u32>,
    },
    /// The road works both ways. Can our garage get a truck onto it?
    TruckAccess(Box<freight::Access>),
    /// The first truck of an input is part of the outlet's budget.
    ChainModels {
        leg: usize,
        road: econ::Road,
        depot: Option<(Pos, f64)>,
    },
    /// One real quote for a remote supplier before the first order.
    ChainStreets {
        leg: usize,
    },
    ChainDepot {
        leg: usize,
        streets: Arc<[AiStreet]>,
        attempt: usize,
    },
    /// Reading the streets by a centre of the project's town.
    Streets,
    /// Asking the verdict on the next stop.
    StopVerdict {
        site: usize,
        choice: usize,
    },
    /// A stop sent: reading until its station stands.
    StopBuilt {
        site: usize,
        choice: usize,
        tries: u32,
    },
    /// Asking the verdict on the next truck station placement, by the
    /// streets of a cargo's site of that number (1: the district that
    /// takes it).
    StationVerdict {
        site: usize,
    },
    /// A truck station sent, by the street of that index: reading until
    /// its station stands.
    StationBuilt {
        site: usize,
        at: Pos,
        street: usize,
        tries: u32,
    },
    /// Reading the streets afresh where its depot goes: another company's
    /// build may have split one since its project read them.
    DepotStreets,
    /// Asking the verdict on the next depot placement, and once enough are
    /// priced, building the best.
    DepotVerdict,
    /// A depot sent, by the street of that index: reading until it stands,
    /// its entrance on the street.
    DepotBuilt {
        at: Pos,
        street: usize,
        tries: u32,
    },
    /// Its depot on the street: opening the line once its hands are free.
    Opening,
    /// The line sent: reading until it exists.
    LineMade {
        tries: u32,
    },
    /// The bank collected between opening the line and buying its first
    /// vehicle. Retain the priced project while receipts catch up.
    OpeningFunds {
        until: Instant,
    },
    /// A calendar change during a priced bus project. Confirm
    /// that the bus is still on sale before continuing construction.
    CheckBus(Box<Stage>),
    /// Reading the bus models of the year.
    Models,
    /// The offer used for a new line expired before its first purchase.
    /// Confirm it is still our own, unchanged and empty before withdrawing it.
    CheckEmpty,
    /// A bus bought: reading until it stands in the depot.
    Bought {
        before: Vec<VehicleId>,
        tries: u32,
    },
    /// A bus sent onto the line: reading until it runs it.
    Assigned {
        vehicle: VehicleId,
        tries: u32,
    },
    /// Nothing to do until its next look.
    Rest,
}

/// The company report is immutable until the next observation. Keep
/// its vehicle order for tie breaks, even if a line's vehicles arrive
/// interleaved with other lines or idle purchases.
#[derive(Debug)]
struct Report {
    observed: Instant,
    data: AiCompany,
    fleets: BTreeMap<u32, Vec<usize>>,
}

impl Report {
    fn new(company: AiCompany, observed: Instant) -> Self {
        let mut fleets = BTreeMap::<_, Vec<_>>::new();
        for (i, v) in company.vehicles.iter().enumerate() {
            if let Some(line) = v.line {
                fleets.entry(line.0).or_default().push(i);
            }
        }
        Self {
            observed,
            data: company,
            fleets,
        }
    }

    /// A temporary balance to price a shared garage. The actual
    /// order still needs a fresh company report after borrowing.
    fn borrowing(&self, terms: &LoanTerms, payment: i64) -> Option<Self> {
        if self.loans != 0 || !self.owed.is_empty() || payment <= 0 {
            return None;
        }
        let mut data = self.data.clone();
        data.money = data.money.checked_add(terms.amount)?;
        data.loans = 1;
        data.owed = BoundedVec::new(vec![tpf3mp_bridge::ai::AiLoan {
            terms: terms.clone(),
            remaining: terms.amount,
            payment,
            months_left: u32::try_from(terms.duration.checked_div(i64::from(data.month))?).ok()?,
        }])
        .ok()?;
        Some(Self::new(data, self.observed))
    }

    fn on(&self, line: &AiLine) -> impl Iterator<Item = &tpf3mp_bridge::ai::AiVehicle> + Clone {
        self.fleets
            .get(&line.id.0)
            .into_iter()
            .flatten()
            .map(|&i| &self.vehicles[i])
    }
}

impl std::ops::Deref for Report {
    type Target = AiCompany;
    fn deref(&self) -> &AiCompany {
        &self.data
    }
}

/// One AI player's mind.
#[derive(Debug, Clone)]
pub struct Brain {
    seat: PlayerId,
    name: String,
    profile: Profile,
    memo: Memo,
    rng: u64,
    stage: Stage,
    /// The question asked and not answered, and when.
    asked: Option<(AiQuestion, Instant)>,
    /// When it last sent an action, and when it may look again.
    acted: Option<Instant>,
    wake: Option<Instant>,
    /// The room's speed it was last polled at, in percent: how soon it
    /// looks again after a rest ([`Profile::think_after`]).
    speed: u16,
    company: Option<Arc<Report>>,
    project: Option<Project>,
    /// The model of this purchase (the engine for a train).
    model: Option<AiModel>,
    /// The bus and the truck it last chose of a year's models: what it
    /// reckons a line's earnings with ([`econ`]).
    seen_bus: Option<econ::Runs>,
    bus_models: Vec<AiModel>,
    /// Seats and speed last seen for buses still on our lines. A
    /// discontinued model can carry riders but cannot be bought.
    old_buses: BTreeMap<String, (u32, u32)>,
    /// A catalogue can have no working truck. Do not compare
    /// a bus on sale with an estimated price in that case.
    checked_trucks: bool,
    seen_truck: Option<econ::Runs>,
    light_truck: Option<econ::Runs>,
    bus_life: u32,
    /// The line it adds a vehicle to outside a project.
    topping: Option<Dispatch>,
    /// Its new lines' vehicles still to come ([`Owed`]).
    owed: Vec<Owed>,
    /// The line it last said it waits for a vehicle's money for.
    bus_wait_said: Option<LineId>,
    /// An unaffordable renewal. Always reprice before a purchase.
    renewal: Option<upkeep::Renewal>,
    /// When its upkeep last gave each line a vehicle or took one
    /// ([`upkeep::TUNE_LOOKS`]).
    tuned: Vec<(LineId, Instant)>,
    /// An upgrade quote higher than the money currently free. Keep
    /// checking the balance without repeating a construction query.
    loop_budget: std::collections::BTreeMap<u32, i64>,
    /// Passenger rail queues across working rounds, local to the driver.
    queues: std::collections::BTreeMap<u32, expansion::Queue>,
    /// Crowded road services on the current driver's watch.
    bus_queues: BTreeMap<u32, network::BusQueue>,
    /// Light returns and long gaps between receipts, in game months.
    quiet_lines: std::collections::BTreeMap<u32, upkeep::QuietPeriod>,
    /// Observations of the driver's truck services, by line id.
    freight: std::collections::BTreeMap<u32, freight::Service>,
    /// A bounded list of bus routes to price before placing any stops.
    buses: network::Search,
    /// Cargo routes still to put to the pathfinder, its pick first.
    routes: Vec<TruckRoute>,
    best_truck: Option<Box<freight::Plan>>,
    /// A closed road rules out this particular pair of terminals for a
    /// while. It need not rule out a different buyer or a railway.
    blocked_roads: Vec<(u32, Due)>,
    /// The towns read for a cargo to carry, with what they need.
    needing: Vec<AiTown>,
    /// The rail line it is building.
    rail: Option<train::RailProject>,
    /// The game's track prices over the AI's own ([`crate::costs`]), read
    /// off the verdicts on its track.
    rail_scale: f64,
    /// The legs of a production chain still to build, in order; the leg
    /// it is building by train now; legs it tries by truck alone, by their
    /// route keys, their train refused.
    chain: std::collections::VecDeque<Leg>,
    /// First truck, garage and operating float for each planned input.
    supplies: Vec<freight::Supply>,
    leg_now: Option<Leg>,
    no_rail: Vec<u32>,
    /// Whether its next project carries cargo (it takes turns), and
    /// whether it carries cargo at all ([`Brain::carry_cargo`]).
    survey_turn: u32,
    /// How many railways it runs, and the looks at another, its money
    /// whole, it has taken since that changed ([`RAIL_LOOKS`]).
    rail_looks: (usize, u8),
    /// How many young lines it last said it waits on: said once, not at
    /// every look.
    young_said: usize,
    /// What it last said it weighed of cargo: said once while the same.
    weighed_said: String,
    /// The chain of its memo's [`Memo::chains`] the lines it opens now
    /// belong to, while it builds one.
    chain_group: Option<usize>,
    /// It said it holds back, and has not built since: said once.
    held_said: bool,
    /// Its look found a passenger station of its own with no bus line by
    /// it: the towns' answer is for buses to it.
    feeding: bool,
    /// Its stations no town by them would take a bus line, and until when
    /// they are left.
    unfed_left: Vec<(P, Instant)>,
    /// Before this, a company of no lines opens none: the room's AI players
    /// start their first lines apart ([`Brain::first_line_after`]).
    first_line_at: Option<Instant>,
    first_line_said: bool,
    /// Public lobby information. No access to other companies' plans.
    competing: bool,
    carries_cargo: bool,
    /// Towns given up on, until when.
    given_up: Vec<(u32, Due)>,
    /// What happened last, for the driver's log.
    said: Vec<String>,
}

fn tint(seat: &PlayerId) -> Tint {
    let b = seat.as_bytes();
    let channel = |v: u8| 200_000 + i32::from(v) * 3_000;
    Tint {
        r: channel(b[16]),
        g: channel(b[17]),
        b: channel(b[18]),
    }
}

impl Brain {
    /// A mind for `seat`, carrying on from `memo` when its last driver left
    /// one.
    pub fn new(seat: PlayerId, name: &str, difficulty: AiDifficulty, memo: Option<&[u8]>) -> Self {
        let memo = memo.and_then(Memo::read).unwrap_or_default();
        let b = seat.as_bytes();
        let rng = u64::from_le_bytes([b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23]]) | 1;
        Self {
            seat,
            name: name.to_owned(),
            profile: Profile::of(difficulty),
            memo,
            rng,
            stage: Stage::Look,
            asked: None,
            acted: None,
            wake: None,
            speed: 100,
            company: None,
            project: None,
            model: None,
            seen_bus: None,
            bus_models: Vec::new(),
            old_buses: BTreeMap::new(),
            checked_trucks: false,
            seen_truck: None,
            light_truck: None,
            bus_life: 0,
            weighed_said: String::new(),
            topping: None,
            owed: Vec::new(),
            bus_wait_said: None,
            renewal: None,
            tuned: Vec::new(),
            freight: Default::default(),
            loop_budget: Default::default(),
            queues: Default::default(),
            quiet_lines: Default::default(),
            bus_queues: Default::default(),
            buses: network::Search::default(),
            routes: Vec::new(),
            best_truck: None,
            blocked_roads: Vec::new(),
            needing: Vec::new(),
            rail: None,
            rail_scale: 1.0,
            chain: std::collections::VecDeque::new(),
            supplies: Vec::new(),
            leg_now: None,
            no_rail: Vec::new(),
            survey_turn: 0,
            rail_looks: (0, 0),
            young_said: 0,
            chain_group: None,
            held_said: false,
            feeding: false,
            unfed_left: Vec::new(),
            first_line_at: None,
            first_line_said: false,
            competing: false,
            carries_cargo: CARRIES_CARGO,
            given_up: Vec::new(),
            said: Vec::new(),
        }
    }

    pub fn seat(&self) -> PlayerId {
        self.seat
    }

    pub fn strategy(&self) -> Strategy {
        Strategy::of(&self.seat)
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    /// Asks nothing until `until`: its game has just been handed the seat,
    /// perhaps right after loading a world it is still catching up in.
    pub fn hold(&mut self, until: Instant) {
        self.wake = Some(until);
    }

    /// Opens its first line no sooner than `until`, founding in the meantime.
    /// Delay borrowing too, so no instalments fall due in the queue. The room's AI players start together and weigh the same
    /// world: two picked the same pair of towns at once and both built
    /// toward it, the second giving up with part of its line laid (runs 44
    /// and 45, 2026-10-31). Started apart, the later sees the earlier's line.
    pub fn first_line_after(&mut self, until: Instant) {
        self.first_line_at = Some(until);
    }

    /// The public roster includes other AI companies. Refresh on handover.
    pub fn set_ai_competition(&mut self, competing: bool) {
        self.competing = competing;
    }

    /// Whether it plans truck lines for cargo as well as town buses (on by
    /// default: [`CARRIES_CARGO`]).
    pub fn carry_cargo(&mut self, on: bool) {
        self.carries_cargo = on;
    }

    /// What it keeps for its next driver.
    pub fn memo(&self) -> Vec<u8> {
        postcard::to_allocvec(&self.memo).unwrap_or_default()
    }

    /// What it did since the last call, for the driver's log.
    pub fn take_said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    fn say(&mut self, line: String) {
        self.said.push(line);
    }

    fn draw(state: &mut u64) -> u64 {
        // xorshift64: a stream of its own, the same for the same seat.
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }

    fn random(&mut self) -> u64 {
        Self::draw(&mut self.rng)
    }

    fn depot_random(&mut self) -> u64 {
        let state = match self.project.as_mut() {
            Some(p) if p.pricing_branch() => p.quote_rng.get_or_insert(self.rng),
            _ => &mut self.rng,
        };
        Self::draw(state)
    }

    fn ask(&mut self, question: AiQuestion, now: Instant) -> Option<Out> {
        self.asked = Some((question.clone(), now));
        Some(Out::Ask(question))
    }

    fn may_act(&self, now: Instant) -> bool {
        self.acted
            .is_none_or(|at| now.saturating_duration_since(at) >= self.profile.action_gap)
    }

    /// Sends `action` if its hands are free; else waits.
    fn act(&mut self, action: &Action, now: Instant) -> Option<Out> {
        if !self.may_act(now) {
            return None;
        }
        match action.to_payload() {
            Ok(payload) => {
                self.acted = Some(now);
                self.wake = Some(now + SETTLE);
                Some(Out::Act(payload))
            }
            Err(error) => {
                self.say(format!("could not put an action: {error}"));
                self.give_up_project(now);
                None
            }
        }
    }

    fn verdict(&mut self, action: &Action, now: Instant) -> Option<Out> {
        match action.to_payload() {
            Ok(payload) => self.ask(AiQuestion::Verdict(payload), now),
            Err(error) => {
                self.say(format!("could not put an action: {error}"));
                self.give_up_project(now);
                None
            }
        }
    }

    fn give_up_project(&mut self, now: Instant) {
        self.leave_project(now, false);
    }

    fn leave_project(&mut self, now: Instant, short_of_cash: bool) {
        if matches!(self.stage, Stage::Bought { .. } | Stage::Assigned { .. })
            && let Some(line) = self.line_now()
        {
            self.stop_fleet(line);
        }
        if !self.chain.is_empty() {
            self.say("gave up on the rest of its chain".into());
            self.chain.clear();
        }
        if let Some(project) = self.project.take() {
            let id = project
                .feeder
                .map_or_else(|| project.serves.key(), feeder_key);
            self.say(format!("gave up on {}", project.serves.describe()));
            // Before building, a truck that cannot make one buyer's
            // delivery time can still serve another from the same mill.
            if short_of_cash {
                // A late debit says nothing about the route. Keep its
                // reservation until the room confirms cancellation,
                // then allow a new survey with the existing stops.
                self.given_up
                    .push((id, Due::At(now + self.profile.think_after(self.speed))));
            } else if let Serves::Cargo { to, .. } = &project.serves
                && project.line.is_none()
                && (self.chain_group.is_none() || matches!(self.stage, Stage::TruckModels))
            {
                self.blocked_roads
                    .push((destination_key(id, to), Due::At(now + GIVE_UP_FOR)));
            } else {
                self.given_up.push((id, Due::At(now + GIVE_UP_FOR)));
                // A missing kerb or a closed street can change. If no
                // part of this link was built, it is safe to survey it
                // again after the usual pause.
                let untouched = project.line.is_none()
                    && project.stops.is_empty()
                    && (matches!(project.serves, Serves::Towns(_)) || project.feeder.is_some());
                if !untouched && !self.memo.given_up.contains(&id) {
                    self.memo.given_up.push(id);
                }
            }
        }
        self.topping = None;
        self.rest(now);
    }

    /// Rests one look ([`Profile::think_after`], at the room's speed); the
    /// look then goes on to whatever it leads to at once.
    fn rest(&mut self, now: Instant) {
        self.stage = Stage::Rest;
        let next = now + self.profile.think_after(self.speed);
        // Keep the advertised headway of a fleet already paid for.
        // Do not wait a full survey interval past a scheduled order,
        // or retry a stalled order on every poll.
        let due = self
            .owed
            .iter()
            .map(|o| o.due.at(self.speed))
            .filter(|&at| at > now)
            .min();
        self.wake = Some(if self.profile.difficulty == AiDifficulty::Easy {
            next
        } else {
            due.map_or(next, |at| at.max(now + self.profile.action_gap).min(next))
        });
    }

    /// What it wants now, if anything: one question or one action at a time.
    /// `speed` is the room's, in percent, for how soon it thinks again.
    pub fn poll(&mut self, now: Instant, speed: u16) -> Option<Out> {
        if speed != self.speed {
            for (_, due) in self.given_up.iter_mut().chain(&mut self.blocked_roads) {
                due.change_speed(now, self.speed);
            }
            for order in &mut self.owed {
                order.due.change_speed(now, self.speed);
            }
            self.speed = speed;
            // Do not wait out a slow survey interval at the faster
            // pace. Leave order slots and pending verdicts alone.
            if matches!(self.stage, Stage::Rest)
                && let Some(scheduled) = self.wake
            {
                self.rest(now);
                self.wake = Some(self.wake.map_or(scheduled, |next| scheduled.min(next)));
            }
        }
        if let Some((question, at)) = &self.asked {
            if now.saturating_duration_since(*at) < ANSWER_WAIT {
                return None;
            }
            // No answer: ask again.
            let question = question.clone();
            return self.ask(question, now);
        }
        if self.wake.is_some_and(|wake| now < wake) {
            return None;
        }
        self.wake = None;
        // A new driver cannot know when its predecessor last sent a
        // loop order. Leave a full gap for the order to reach the world.
        if self.company.is_none() && self.acted.is_none() && !self.memo.deferred.is_empty() {
            self.acted = Some(now);
            self.wake = Some(now + self.profile.action_gap);
            return None;
        }
        // The next successful read leads straight to an action. Wait
        // for its slot before looking up the current balance, model or
        // purchase. Polling while still unable to spend only returned
        // stale prices and required another full survey.
        if matches!(
            self.stage,
            Stage::Opening
                | Stage::LineMade { .. }
                | Stage::OpeningFunds { .. }
                | Stage::Models
                | Stage::Bought { .. }
                | Stage::Upkeep(
                    upkeep::Upkeep::Closing { .. }
                        | upkeep::Upkeep::TrainBought { .. }
                        | upkeep::Upkeep::Models { .. }
                )
        ) && !self.may_act(now)
        {
            self.wake = self.acted.map(|at| at + self.profile.action_gap);
            return None;
        }
        match self.stage.clone() {
            Stage::Rail(stage) => self.rail_poll(stage, now),
            Stage::Expand(check) => self.check_loop(check, now),
            Stage::Upkeep(stage) => self.upkeep_poll(stage, now),
            // Its rest over, a look: what the look leads to waits no more
            // than its hands do. Run 57's Normal AI, a look's wait also put
            // on the survey it led to, planned something new every 4
            // minutes, twice its 2 between looks.
            Stage::Rest => {
                self.stage = Stage::Look;
                self.wake = Some(now + self.profile.action_gap);
                self.ask(AiQuestion::Company, now)
            }
            Stage::Look
            | Stage::StartingTerms(_)
            | Stage::CheckPartner(_)
            | Stage::Founding { .. }
            | Stage::Borrowing { .. }
            | Stage::Repaying { .. }
            | Stage::StopBuilt { .. }
            | Stage::DepotBuilt { .. }
            | Stage::StationBuilt { .. }
            | Stage::Opening
            | Stage::CheckEmpty
            | Stage::OpeningFunds { .. }
            | Stage::LineMade { .. }
            | Stage::Bought { .. }
            | Stage::Assigned { .. } => self.ask(AiQuestion::Company, now),
            // Its first survey reads the year's bus and truck first: what a
            // line would earn is reckoned with them ([`econ`]).
            Stage::StartingMarkets | Stage::ConfirmMarket => self.ask(AiQuestion::Towns, now),
            Stage::StartingFreight { .. } => self.ask(AiQuestion::Industries, now),
            Stage::StartingTruck { cargo, .. } => self.ask(
                AiQuestion::Models {
                    mode: Text::lossy(TRUCK),
                    cargo: Some(cargo),
                },
                now,
            ),
            Stage::StartingPrice => self.ask(
                AiQuestion::Models {
                    mode: Text::lossy(BUS),
                    cargo: None,
                },
                now,
            ),
            Stage::Survey | Stage::SurveyNeeds if self.seen_bus.is_none() => self.ask(
                AiQuestion::Models {
                    mode: Text::lossy(BUS),
                    cargo: None,
                },
                now,
            ),
            Stage::Survey | Stage::SurveyNeeds if !self.checked_trucks && self.carries_cargo => {
                self.ask(
                    AiQuestion::Models {
                        mode: Text::lossy(TRUCK),
                        cargo: None,
                    },
                    now,
                )
            }
            Stage::Survey | Stage::SurveyNeeds => {
                // In the 1960 game Hard asked for a fresh map every
                // six seconds while the bank took all its free cash.
                // Keep watching the account and tuning the fleet. Only
                // the expansion survey can wait. A spare kerb and a
                // cheap bus must still be able to reopen the search.
                let free = self.spendable();
                // Keep the ongoing survey between staggered dispatches.
                // Its current commitment changes with every departure.
                if self.profile.difficulty != AiDifficulty::Easy
                    && self.owed.is_empty()
                    && free < TRUCK_LINE_MONEY
                {
                    #[allow(clippy::cast_precision_loss)]
                    let affordable = self.bus_models.iter().any(|m| m.price <= free)
                        || self.seen_bus.is_some_and(|b| b.price <= free as f64);
                    if !affordable {
                        self.say("waits for money".into());
                        self.rest(now);
                        return None;
                    }
                    self.stage = Stage::Survey;
                }
                self.ask(AiQuestion::Towns, now)
            }
            Stage::Branch { .. } | Stage::Partner(_) => self.ask(AiQuestion::Towns, now),
            Stage::CompareOpening(_) | Stage::SurveyIndustries { .. } => {
                self.ask(AiQuestion::Industries, now)
            }
            Stage::TruckModels => self.ask(
                AiQuestion::Models {
                    mode: Text::lossy(TRUCK),
                    cargo: self.project.as_ref()?.serves.cargo().cloned(),
                },
                now,
            ),
            Stage::BusRoad { outward } => self.ask(self.buses.question(outward.is_some())?, now),
            Stage::Route { outward } => {
                let route = self.routes.first()?;
                self.ask(truck_path(&route.leg, outward.is_some()), now)
            }
            Stage::ChainStreets { leg } => self.ask(
                AiQuestion::Streets {
                    at: self.chain.get(leg)?.from.pos,
                    radius: DEPOT_SEARCH_CARGO,
                },
                now,
            ),
            Stage::ChainDepot {
                leg,
                streets,
                attempt,
            } => self.input_site(leg, &streets, attempt, now),
            Stage::ChainRoads { leg, outward } => {
                self.ask(truck_path(self.chain.get(leg)?, outward.is_some()), now)
            }
            Stage::TruckAccess(check) => self.ask(check.question(), now),
            Stage::ChainModels { leg, .. } => self.ask(
                AiQuestion::Models {
                    mode: Text::lossy(TRUCK),
                    cargo: Some(self.chain.get(leg)?.cargo.clone()),
                },
                now,
            ),
            Stage::Streets => {
                let project = self.project.as_ref()?;
                let at = project.centres.first().copied()?;
                let (radius, _) = project.serves.search();
                self.ask(AiQuestion::Streets { at, radius }, now)
            }
            Stage::StopVerdict { site, choice } => {
                let year = self.year();
                let street = self.project.as_ref()?.sites.get(site)?.get(choice)?.clone();
                self.verdict(&Action::PlaceStop(place::stop(&street, year)), now)
            }
            // Priced as its depot is: the best of several goes up.
            Stage::StationVerdict { site } => {
                let priced = self.project.as_ref().map_or(0, |p| p.station_priced.len());
                if priced >= STATION_PRICED {
                    return self.build_station(site, now);
                }
                match self.next_station(site) {
                    Some(build) => self.verdict(&Action::BuildConstruction(build), now),
                    None if priced > 0 => self.build_station(site, now),
                    None if self
                        .project
                        .as_ref()
                        .is_some_and(|p| p.truck.is_some() && p.site_too_dear) =>
                    {
                        self.defer_trucks(true, now);
                        None
                    }
                    None => {
                        self.say("found no place for a truck station".into());
                        self.give_up_project(now);
                        None
                    }
                }
            }
            Stage::DepotStreets => {
                let (at, radius) = self.depot_search()?;
                self.ask(AiQuestion::Streets { at, radius }, now)
            }
            Stage::DepotVerdict => {
                let priced = self.project.as_ref().map_or(0, |p| p.depot_priced.len());
                if priced >= DEPOT_PRICED || (priced >= 2 && self.standard_depot()) {
                    return self.build_depot(now);
                }
                match self.next_depot() {
                    Some(build) => self.verdict(&Action::BuildConstruction(build), now),
                    None if priced > 0 => self.build_depot(now),
                    None if self
                        .project
                        .as_ref()
                        .is_some_and(|p| p.truck.is_some() && p.site_too_dear) =>
                    {
                        self.defer_trucks(true, now);
                        None
                    }
                    None => {
                        self.say("found no place for a depot".into());
                        self.give_up_project(now);
                        None
                    }
                }
            }
            Stage::Models | Stage::CheckBus(_) => {
                let cargo = self.cargo_now();
                let mode = if cargo.is_some() { TRUCK } else { BUS };
                self.ask(
                    AiQuestion::Models {
                        mode: Text::lossy(mode),
                        cargo,
                    },
                    now,
                )
            }
        }
    }

    fn year(&self) -> i32 {
        self.company.as_ref().map_or(1900, |c| c.year)
    }

    fn money(&self) -> i64 {
        self.company.as_ref().map_or(0, |c| c.money)
    }

    /// If even two orders take a full loan month, avoid optional work
    /// before the first receipts. The room clock speeds up, hands do not.
    fn debt_pressure(&self) -> bool {
        self.company.as_ref().is_some_and(|c| {
            !c.owed.is_empty() && self.two_orders_take_a_month(c) && !money::Books::of(c).covered()
        })
    }

    fn two_orders_take_a_month(&self, c: &AiCompany) -> bool {
        c.month > 0
            && 2 * self.profile.action_gap.as_millis() * u128::from(self.speed.max(100))
                >= u128::from(c.month) * 100
    }

    /// Price only the vehicles this project will actually send.
    fn opening_limit(&self) -> u32 {
        u32::from(self.profile.buses_most).min(u32::try_from(FLEET_FIRST_MOST).unwrap_or(1))
    }

    /// A fast clock or competing startups can invalidate the initial
    /// forecast before the buses arrive. Prove the first one earns and
    /// let the regular load checks add more.
    fn opening_bus_limit(&self) -> u32 {
        if self.debt_pressure()
            || (self.competing && self.company.as_ref().is_some_and(|c| !c.owed.is_empty()))
        {
            1
        } else {
            self.opening_limit()
        }
    }

    /// Money it may spend now: what it has over its reserve, and over its
    /// loans' next payments ([`money::Books::cushion`]).
    fn spendable(&self) -> i64 {
        self.available(None)
    }

    /// The last construction order and the bus purchase can be
    /// months apart. Set aside the instalments due during that gap
    /// in addition to the cash we will need to place the last order.
    fn local_budget(&self, orders: usize) -> i64 {
        let cash = self.spendable();
        let Some(c) = self.company.as_ref() else {
            return 0;
        };
        if !money::Books::complete_terms(c) {
            return 0;
        }
        if c.owed.is_empty() || cash <= 0 {
            return cash;
        }
        let gap = (self.profile.action_gap + SETTLE).as_millis() * u128::from(self.speed.max(100));
        let months = (orders as u128 * gap).div_ceil(u128::from(c.month) * 100);
        c.owed.iter().fold(cash, |left, loan| {
            let count = months.min(u128::from(loan.months_left));
            let amount = loan
                .payment
                .max(0)
                .saturating_mul(i64::try_from(count).unwrap_or(i64::MAX));
            left.saturating_sub(amount)
        })
    }

    /// Time on the room clock between the observed balance and
    /// dispatch. Buying may already be possible, but assigning
    /// the bus still takes another order.
    fn relief_orders(&self, c: &Report) -> Duration {
        let gap = self.profile.action_gap;
        let until_buy = self.acted.map_or(Duration::ZERO, |last| {
            (last + gap).saturating_duration_since(c.observed)
        });
        (until_buy + gap + SETTLE).mul_f64(f64::from(self.speed) / 100.0)
    }

    /// A bus on a working service only needs a purchase and an
    /// assignment. On a fast clock construction would take much
    /// longer. Allow the shorter wait only for a proven full busload.
    #[allow(clippy::cast_precision_loss)]
    fn queue_bills(&self, c: &Report, line: &AiLine, bus: econ::Runs) -> Option<i64> {
        if self.kind_of(line) != Kind::Bus
            || self.profile.difficulty != AiDifficulty::Easy
            || line.vehicles.is_empty()
            || self.owed.iter().any(|o| o.line == line.id)
            || line.problems != 0
            || !self.full(line)
            || bus.price <= 0.0
            || bus.running < 0.0
            || bus.capacity <= 0.0
            || bus.speed <= 0.0
            || f64::from(line.waiting) < bus.capacity
            || line.round == 0
            || line.profit as f64 * PAYBACK_MOST < line.vehicles.len() as f64 * bus.price
            || line.recent? <= 0
            || c.infrastructure.is_none()
            || c.month == 0
            || !money::Books::complete_terms(c)
            || c.lines.iter().any(|l| l.income.is_none())
        {
            return None;
        }
        let orders = self.relief_orders(c).as_nanos().div_ceil(1_000_000);
        // The extra bus has to reach the first stop empty, even
        // when the garage is near the other end of the line.
        let first = line.stops.first()?;
        let stop = c.stations.iter().find(|s| s.id == *first)?;
        let approach = self.bus_approach(c, line, P::of(stop.pos))?;
        let drive = if approach > 0.0 {
            Duration::try_from_secs_f64(bus.way(approach))
                .ok()?
                .as_nanos()
                .div_ceil(1_000_000)
        } else {
            0
        };
        let leg = Duration::try_from_secs_f64(self.relief_round(c, line, bus)? * 0.5)
            .ok()?
            .as_nanos()
            .div_ceil(1_000_000);
        let wait = (orders + drive + leg).div_ceil(u128::from(c.month));
        let month = usize::try_from(wait).ok()?;
        let known = *money::Books::bills_before_fares(c).get(month)?;
        // Include the debit in the month the bus reaches the stop.
        #[allow(clippy::cast_possible_truncation)]
        let extra = (bus.running * (month + 1) as f64 / 12.0).ceil() as i64;
        Some(known.saturating_add(extra))
    }

    /// Other lines may already be waiting for their first vehicles.
    /// Do not spend money committed to those orders.
    pub(super) fn available(&self, queue: Option<(&AiLine, econ::Runs)>) -> i64 {
        self.company
            .as_ref()
            .map_or(0, |c| self.after_bills(c, money::Books::of(c), queue))
            .saturating_sub(self.committed())
    }

    /// Hold the same reserves when pricing a loan as when spending it.
    fn after_bills(
        &self,
        c: &Report,
        books: money::Books,
        queue: Option<(&AiLine, econ::Runs)>,
    ) -> i64 {
        let money = c.money;
        // Keep covering the gap between receipts after construction.
        // A new route or fleet expansion cannot spend that cash.
        let longest = c
            .lines
            .iter()
            .filter(|l| !l.vehicles.is_empty() && self.kind_of(l) == Kind::Rail)
            .map(|l| l.round)
            .max()
            .unwrap_or(0);
        let mut months = (u64::from(longest) * 1000).div_ceil(u64::from(c.month.max(1))) + 1;
        // Leave up to a year of instalments where a handful of
        // construction orders can consume most of that year.
        let mut bills = books.month_of_bills(c);
        if !c.owed.is_empty() && self.two_orders_take_a_month(c) && !books.covered() {
            if let Some(reserve) = queue.and_then(|(line, bus)| self.queue_bills(c, line, bus)) {
                bills = bills.max(reserve);
            } else {
                months = months.max(12);
            }
        }
        let debt = c
            .owed
            .iter()
            .map(|l| {
                let due = if l.months_left == 0 {
                    months
                } else {
                    months.min(u64::from(l.months_left))
                };
                l.payment
                    .max(0)
                    .saturating_mul(i64::try_from(due).unwrap_or(i64::MAX))
            })
            .fold(0_i64, i64::saturating_add);

        let cushion = books.cushion().max(debt).max(bills);
        let prudent = self.strategy() == Strategy::Prudent && c.loans > 0 && !c.lines.is_empty();
        let reserve = self.profile.reserve_percent + if prudent { 5 } else { 0 };
        money.saturating_sub((money.max(0) / 100 * reserve).max(cushion))
    }

    /// The next company observation must still identify the new
    /// purchase. Count scheduled departures against the fleet limit.
    fn fleet_space(&self, c: &AiCompany) -> usize {
        let left = tpf3mp_bridge::ai::MAX_AI_VEHICLES.saturating_sub(c.vehicles.len());
        self.owed.iter().fold(left, |room, o| {
            let running = c
                .lines
                .iter()
                .find(|line| line.id == o.line)
                .map_or(o.fleet, |l| l.vehicles.len());
            room.saturating_sub(o.fleet.saturating_sub(running))
        })
    }

    /// Outstanding departures and the supplies a new chain needs.
    fn committed(&self) -> i64 {
        self.committed_departures()
            .saturating_add(self.supply_cost())
    }

    #[allow(clippy::cast_possible_truncation)]
    fn committed_departures(&self) -> i64 {
        let Some(company) = &self.company else {
            return 0;
        };
        self.owed
            .iter()
            .map(|o| {
                let has = company
                    .lines
                    .iter()
                    .find(|l| l.id == o.line)
                    .map_or(o.fleet, |l| l.vehicles.len());
                let buying = usize::from(self.topping.as_ref().is_some_and(|d| d.line == o.line));
                (o.fleet.saturating_sub(has + buying) as i64).saturating_mul(o.model.price)
            })
            .fold(0_i64, i64::saturating_add)
    }

    /// Whether its settled lines make what a train costs to run
    /// ([`TRAIN_EARNING`]): no railway of either kind before. Every AI
    /// train of the long runs lost money in its first year, cargo trains
    /// too: run 51's fuel train took 146,000 against the 930,000 a year it
    /// cost, its refinery fed by one crude oil truck, and took its company
    /// below nothing.
    fn trains_carried(&self) -> bool {
        self.company
            .as_ref()
            .is_some_and(|c| self.settled_earning(c) >= TRAIN_EARNING)
    }

    /// What its settled lines make a month together, their year's profit
    /// over twelve.
    fn settled_earning(&self, company: &Report) -> i64 {
        company
            .lines
            .iter()
            .filter(|l| self.settled(company, l))
            .map(|l| l.profit)
            .fold(0_i64, i64::saturating_add)
            / 12
    }

    /// Its lines settled long enough for their money to say something:
    /// every vehicle on them through [`upkeep::SETTLED`] of its life.
    fn settled_lines(&self, company: &Report) -> usize {
        company
            .lines
            .iter()
            .filter(|l| self.settled(company, l))
            .count()
    }

    /// A chain's line settles with its chain ([`Brain::chain_young`]): its
    /// first months' losses, its cargo not yet flowing, say nothing yet, and
    /// run 50's Hard AI held back for its young oil chain's.
    fn settled(&self, company: &Report, line: &AiLine) -> bool {
        let mut on = company.on(line).peekable();
        on.peek().is_some()
            && on.all(|v| v.worn >= upkeep::SETTLED)
            && !self.chain_young(company, line)
            && Self::seasoned(company, line, ROUNDS_JUDGED)
    }

    /// Whether a line has run long enough for `rounds` of it: its oldest
    /// vehicle's age against the round the game reckons for it
    /// ([`AiLine::round`]); a line of no known round has.
    fn seasoned(company: &Report, line: &AiLine, rounds: f64) -> bool {
        let age = company.on(line).map(|v| v.age).max().unwrap_or(0);
        line.round == 0 || f64::from(age) * econ::YEAR / 12.0 >= rounds * f64::from(line.round)
    }

    /// Keeps a line it opened among the lines of the chain it builds, if it
    /// builds one.
    pub(super) fn chain_line(&mut self, line: u32) {
        if self.chain_group == Some(self.memo.chains.len()) {
            self.memo.chains.push(Vec::new());
            let over = self.memo.chains.len().saturating_sub(CHAINS_KEPT);
            self.memo.chains.drain(..over);
            self.chain_group = Some(self.memo.chains.len() - 1);
        }
        if let Some(group) = self.chain_group.and_then(|g| self.memo.chains.get_mut(g))
            && !group.contains(&line)
        {
            group.push(line);
        }
    }

    /// Whether a line of `line`'s chain, itself included, has not run
    /// [`upkeep::CHAIN_SETTLED`] of its life, its chain's cargo perhaps not
    /// yet flowing: none of the chain is judged meanwhile. A maker makes
    /// only once its inputs come, and what it makes is carried on after
    /// that: run 49 closed a fuel line six months in, its crude oil line a
    /// minute younger, its refinery not yet making fuel enough.
    fn chain_young(&self, company: &Report, line: &AiLine) -> bool {
        self.memo
            .chains
            .iter()
            .filter(|g| g.contains(&line.id.0))
            .any(|group| {
                group
                    .iter()
                    .filter_map(|id| company.lines.iter().find(|l| l.id.0 == *id))
                    .any(|l| {
                        !company.on(l).any(|v| v.worn >= upkeep::CHAIN_SETTLED)
                            || (group.first() == Some(&line.id.0)
                                && Self::first_supply(company, line, l))
                    })
            })
    }

    /// The outlet opens first. On RafterPine its trucks made three
    /// rounds before the logs reached the sawmill even once. A loaded
    /// supplier needs time to deliver, then the outlet can miss one
    /// departure and still earn a fare on the next outward leg.
    fn first_supply(c: &Report, outlet: &AiLine, supply: &AiLine) -> bool {
        if supply.id == outlet.id
            || outlet.income != Some(0)
            || outlet.problems > 0
            || supply.problems > 0
            || outlet.round == 0
            || supply.round == 0
            || (supply.load <= 1 && supply.waiting == 0 && !supply.income.is_some_and(|n| n > 0))
        {
            return false;
        }
        // Bound startup patience independently of cargo handling
        // times. This is a review of two lines, not one shipment.
        let window = (f64::from(supply.round) + 1.5 * f64::from(outlet.round)).min(4_500.0);
        c.on(supply)
            .map(|v| v.age)
            .max()
            .is_some_and(|age| age > 0 && f64::from(age) * econ::YEAR / 12.0 < window)
    }

    /// Whether every line of `line`'s chain, itself included, carries no
    /// one: each through [`upkeep::DEAD_AFTER`] of its life, earning
    /// nothing, nothing aboard or waiting for it. Such a chain waits for
    /// nothing: run 51's fuel railway and the crude oil trucks feeding its
    /// refinery earned nothing for months, the railway losing 495,000, the
    /// chain's year not yet up.
    fn chain_dead(&self, company: &Report, line: &AiLine) -> bool {
        let lines: Vec<&AiLine> = self
            .memo
            .chains
            .iter()
            .filter(|group| group.contains(&line.id.0))
            .flat_map(|group| group.iter())
            .filter_map(|id| company.lines.iter().find(|l| l.id.0 == *id))
            .collect();
        !lines.is_empty()
            && lines.iter().all(|l| {
                let oldest = company.on(l).map(|v| v.worn).max();
                oldest.is_some_and(|w| w >= upkeep::DEAD_AFTER)
                    && l.income.is_some_and(|i| i <= 0)
                    && l.load == 0
                    && l.waiting == 0
            })
    }

    /// Stations on a working passenger railway. A feeder of its own
    /// already served this station, or another bus is within walking
    /// distance, so neither needs a duplicate. The wider FEEDER_REACH
    /// is for choosing a town, not making a transfer.
    fn unfed_stations(
        &self,
        company: &AiCompany,
        known: Option<&[network::Stop]>,
    ) -> Vec<(StationId, P)> {
        let mut stations: Vec<_> = company
            .lines
            .iter()
            .filter(|l| {
                self.kind_of(l) == Kind::Passengers && !l.vehicles.is_empty() && l.problems == 0
            })
            .flat_map(|l| l.stops.iter())
            .filter(|&&id| {
                !self.memo.served.contains(&feeder_key(id))
                    && !self.given_up.iter().any(|(key, _)| *key == feeder_key(id))
            })
            .filter_map(|s| company.stations.iter().find(|st| st.id == *s))
            .map(|s| (s.id, P::of(s.pos)))
            .filter(|(_, at)| {
                !self
                    .unfed_left
                    .iter()
                    .any(|(p, _)| p.flat_distance(*at) < 1.0)
            })
            .collect();
        if !stations.is_empty() {
            let fresh;
            let stops = if let Some(stops) = known {
                stops
            } else {
                fresh = self.stops(company);
                &fresh
            };
            stations.retain(|(_, s)| {
                !stops
                    .iter()
                    .any(|b| b.served() && b.at.flat_distance(*s) <= crate::rail::WALK)
            });
        }
        stations
    }

    /// A line too young for its money to say anything yet: it runs, none
    /// of its vehicles is through [`upkeep::SETTLED`] of its life, and its
    /// last months have made nothing yet. One whose last months paid has
    /// said what it earns: a player who sees a new line pay opens the next,
    /// and a line's year is 24 minutes of play.
    fn young(&self, company: &Report, line: &AiLine) -> bool {
        let mut on = company.on(line).peekable();
        on.peek().is_some()
            && on.all(|v| v.worn < upkeep::SETTLED)
            && line.recent.is_none_or(|made| made <= 0)
    }

    /// What kind of line it is to the brain: its rail lines and cargo lines
    /// by its memo, the rest its buses.
    fn kind_of(&self, line: &AiLine) -> Kind {
        if self.memo.rail_lines.contains(&line.id.0) {
            if self
                .memo
                .cargo_lines
                .iter()
                .any(|(id, cargo)| *id == line.id.0 && cargo == train::PASSENGERS)
            {
                Kind::Passengers
            } else {
                Kind::Rail
            }
        } else if self.memo.cargo_lines.iter().any(|(id, _)| *id == line.id.0) {
            Kind::Truck
        } else {
            Kind::Bus
        }
    }

    /// Whether lines of `kind` pay: unless enough of them ([`Kind::judged_by`])
    /// have settled or been closed and lost money together over their last
    /// year, the closed ones as its memo keeps them.
    fn kind_pays(&self, company: &Report, kind: Kind) -> bool {
        let made: Vec<i64> = company
            .lines
            .iter()
            .filter(|l| self.kind_of(l) == kind && self.settled(company, l))
            .map(|l| l.profit)
            .chain(
                self.memo
                    .closed
                    .iter()
                    .filter(|(_, k, _)| *k == kind.code())
                    .map(|(_, _, made)| *made),
            )
            .collect();
        made.len() < kind.judged_by() || made.iter().copied().fold(0_i64, i64::saturating_add) >= 0
    }

    /// Keeps what a line it closes made, for judging its kind: once, its
    /// closing tried again or not.
    fn remember_closed(&mut self, line: &AiLine) {
        let kind = self.kind_of(line).code();
        self.memo.closed.retain(|(id, ..)| *id != line.id.0);
        self.memo.closed.push((line.id.0, kind, line.profit));
        let over = self.memo.closed.len().saturating_sub(CLOSED_KEPT);
        self.memo.closed.drain(..over);
    }

    /// The driving game's answer to its question, or why it has none.
    pub fn answered(&mut self, answer: Result<AiAnswer, String>, now: Instant) -> Option<Out> {
        let (question, _) = self.asked.take()?;
        if let Stage::Expand(check) = self.stage {
            return self.loop_answer(check, question, answer, now);
        }
        if matches!(self.stage, Stage::Rail(train::RailStage::LoopCheck { .. })) {
            let state = match (question, answer) {
                (AiQuestion::RailPath { .. }, Ok(AiAnswer::RailPath(state))) => state,
                _ => tpf3mp_bridge::ai::AiRailPath::Unknown,
            };
            self.new_loop_answer(state, now);
            return None;
        }
        let answer = match answer {
            Ok(answer) => answer,
            Err(why) => {
                self.say(format!("the game did not answer: {why}"));
                // Ask again after a while: a world on its way, say.
                self.asked = None;
                self.wake = Some(now + SETTLE);
                return None;
            }
        };
        match (question, answer) {
            (AiQuestion::Company, AiAnswer::Company(company)) => {
                if self
                    .company
                    .as_ref()
                    .is_some_and(|c| c.year != company.year)
                {
                    self.close_catalogue(&company);
                    self.renewal = None;
                    self.seen_bus = None;
                    self.checked_trucks = false;
                    self.seen_truck = None;
                    self.light_truck = None;
                    self.bus_life = 0;
                    if matches!(
                        self.stage,
                        Stage::StopBuilt { .. } | Stage::DepotBuilt { .. } | Stage::Opening
                    ) && self
                        .project
                        .as_ref()
                        .is_some_and(|p| p.road_model.is_some() && p.serves.cargo().is_none())
                    {
                        let resume = std::mem::replace(&mut self.stage, Stage::Look);
                        self.stage = Stage::CheckBus(Box::new(resume));
                    }
                }
                self.company = Some(Arc::new(Report::new(company, now)));
                if matches!(self.stage, Stage::CheckBus(_)) {
                    return None;
                }
                self.on_company(now)
            }
            (AiQuestion::Towns, AiAnswer::Towns(towns))
                if matches!(self.stage, Stage::StartingMarkets | Stage::ConfirmMarket) =>
            {
                self.given_up
                    .retain(|(_, until)| until.at(self.speed) > now);
                let mut pairs = if self.bus_models.is_empty() {
                    Vec::new()
                } else {
                    network::journeys(towns.iter())
                };
                pairs.retain(|&(i, j)| !self.bus_taken(towns[i].id, towns[j].id));
                let report = BusMarkets {
                    pairs,
                    towns: towns.into_inner(),
                };
                if self.opening_by_bus(&report, None) {
                    if matches!(self.stage, Stage::StartingMarkets) && self.recheck_opening(&report)
                    {
                        // Allow time for a purchase and an assignment.
                        // Confirm only once, then read the bank's terms.
                        self.stage = Stage::ConfirmMarket;
                        self.wake = Some(now + SETTLE * 2);
                    } else {
                        self.stage = Stage::StartingTerms(Opening::Passengers(Arc::new(report)));
                    }
                } else {
                    let towns = report.towns;
                    // A pair of large towns alone can justify looking
                    // for a railway. Before borrowing for one with no
                    // passenger counts, price a known delivery instead.
                    let railway =
                        self.profile.passenger_trains && !self.passenger_choices(&towns).is_empty();
                    let freight = self.carries_cargo
                        && (self.strategy().survey_cargo(self.survey_turn)
                            || towns
                                .iter()
                                .any(|t| t.needs.iter().any(|n| n.limit > n.supply)));
                    if freight && (!railway || towns.iter().all(|t| t.travel.is_empty())) {
                        self.stage = Stage::StartingFreight {
                            towns: towns.into(),
                            railway,
                        };
                    } else {
                        self.rail_or_wait(railway, now);
                    }
                }
                None
            }
            (AiQuestion::Towns, AiAnswer::Towns(towns))
                if matches!(self.stage, Stage::SurveyNeeds) =>
            {
                self.needing = towns.into_inner();
                self.stage = Stage::SurveyIndustries {
                    checked_passengers: false,
                };
                None
            }
            (AiQuestion::Towns, AiAnswer::Towns(towns))
                if matches!(self.stage, Stage::Branch { .. } | Stage::Partner(_)) =>
            {
                if !self.survey_buses(&towns, &self.survey_stops(), now) {
                    self.rest(now);
                }
                None
            }
            (AiQuestion::Towns, AiAnswer::Towns(towns)) => {
                self.on_towns(towns.into_inner(), now);
                None
            }
            (AiQuestion::Streets { .. }, AiAnswer::Streets(streets))
                if matches!(
                    self.stage,
                    Stage::Rail(train::RailStage::FrontStreets { .. })
                ) =>
            {
                if let Stage::Rail(train::RailStage::FrontStreets { end }) = self.stage {
                    self.rail_front_streets(streets.into_inner(), end, now);
                }
                None
            }
            (AiQuestion::Streets { .. }, AiAnswer::Streets(streets))
                if matches!(self.stage, Stage::Rail(_)) =>
            {
                self.rail_streets(streets.into_inner(), now);
                None
            }
            (AiQuestion::Streets { .. }, AiAnswer::Streets(streets))
                if matches!(self.stage, Stage::DepotStreets) =>
            {
                self.depot_streets(streets.into_inner());
                None
            }
            (AiQuestion::Streets { .. }, AiAnswer::Streets(streets)) => {
                if let Stage::ChainStreets { leg } = self.stage {
                    self.input_streets(leg, streets.into_inner());
                } else {
                    self.on_streets(streets.into_inner(), now);
                }
                None
            }
            (AiQuestion::Models { .. }, AiAnswer::Models(models)) => {
                self.on_models(models.into_inner(), now)
            }
            (AiQuestion::Industries, AiAnswer::Industries(industries)) => {
                if let Stage::StartingFreight { towns, railway } = &self.stage {
                    if let Some(next) = self.opening_freight(towns, &industries, *railway) {
                        self.stage = next;
                    } else {
                        self.rail_or_wait(*railway, now);
                    }
                } else {
                    self.on_industries(industries.into_inner(), now);
                }
                None
            }
            (AiQuestion::BusRoute { .. }, AiAnswer::Route(route)) => {
                self.bus_path(&route, now);
                None
            }
            (AiQuestion::Route { .. }, AiAnswer::Route(route)) => {
                if let Stage::ChainRoads { leg, outward } = self.stage {
                    self.on_chain_road(&route, leg, outward, now);
                    return None;
                }
                if matches!(self.stage, Stage::TruckAccess(_)) {
                    self.truck_access(&route, now);
                } else {
                    self.on_route(&route, now);
                }
                None
            }
            (AiQuestion::Land { .. }, AiAnswer::Land(land)) => {
                self.rail_land(&land, now);
                None
            }
            (AiQuestion::Verdict(payload), AiAnswer::Verdict(verdict)) => {
                let action = Action::from_payload(&payload).ok()?;
                // A track the game would lay through what stands in its way
                // (a street it does not cross, say) reads "Collision" without
                // being refused (2026-10-30): the AI lays none such.
                let collides = matches!(action, Action::BuildTrack(_) | Action::PlaceSignals(_))
                    && verdict.messages.iter().any(|m| m.as_str() == COLLISION);
                // A construction touching what stands (another's station, a
                // street, a track) the game builds all the same, over it:
                // an AI rail depot stood across a player's station
                // (2026-10-30). The count leaves out the build's own parts.
                let touches = matches!(
                    action,
                    Action::BuildConstruction(_) | Action::PlaceSignals(_)
                ) && verdict.collisions > 0;
                if let Stage::ChainDepot { leg, .. } = self.stage {
                    // This is a feasibility check, never an order. The
                    // full budget includes the price returned here.
                    if verdict.ok && !collides && !touches {
                        self.input_quoted(leg, verdict.cost, now);
                    }
                    return None;
                }
                let spendable = self.spendable().max(0);
                if verdict.ok && !collides && !touches && verdict.cost <= spendable {
                    if let Stage::Rail(stage) = self.stage.clone() {
                        return self.rail_good_verdict(stage, &action, verdict.cost, now);
                    }
                    self.on_good_verdict(&action, &verdict, now)
                } else {
                    // Why: the game's word where it refuses; where it would
                    // build, the price. A depot among houses the game builds
                    // with "Collision" said of it, and one too dear was logged
                    // as that (2026-10-30, run 33).
                    let why = if !verdict.ok {
                        verdict
                            .messages
                            .first()
                            .map_or("refused", |m| m.as_str())
                            .to_owned()
                    } else if collides {
                        COLLISION.to_owned()
                    } else if touches {
                        format!("touches {} things that stand", verdict.collisions)
                    } else {
                        if matches!(
                            self.stage,
                            Stage::StationVerdict { .. } | Stage::DepotVerdict
                        ) && let Some(p) = self.project.as_mut()
                        {
                            p.site_too_dear = true;
                        }
                        format!(
                            "too dear: {} over the {spendable} it may spend",
                            verdict.cost
                        )
                    };
                    if let Stage::Rail(stage) = self.stage.clone() {
                        self.rail_bad_verdict(stage, &why, now);
                        return None;
                    }
                    self.on_bad_verdict(&why, now);
                    None
                }
            }
            _ => {
                self.say("the game answered another question".into());
                self.wake = Some(now + SETTLE);
                None
            }
        }
    }

    /// The room refused an action it sent.
    pub fn rejected(&mut self, reason: IntentRejection, now: Instant) {
        self.say(format!("the room refused its action: {reason:?}"));
        if matches!(reason, IntentRejection::RateLimited) {
            // Its next look sees what happened; send nothing sooner.
            self.acted = Some(now);
            return;
        }
        self.give_up_project(now);
    }

    fn on_company(&mut self, now: Instant) -> Option<Out> {
        let company = self.company.clone()?;
        match self.stage.clone() {
            Stage::Rail(stage) => self.rail_company(stage, &company, now),
            Stage::Upkeep(stage) => self.upkeep_company(stage, &company, now),
            Stage::Look | Stage::CheckPartner(_) | Stage::StartingTerms(_) => {
                if company.company.is_none() {
                    // Its first act: found its own company.
                    let action = Action::CompanyOp(CompanyOp::Create {
                        name: Text::lossy(&self.name),
                    });
                    self.stage = Stage::Founding { tries: 0 };
                    let out = self.act(&action, now);
                    if out.is_none() {
                        self.stage = Stage::Look;
                        self.wake = Some(now + SETTLE);
                    } else {
                        self.say(format!("founds {}", self.name));
                    }
                    return out;
                }
                self.think(&company, now)
            }
            Stage::Founding { tries } => {
                if company.company.is_some() {
                    self.say(format!("plays for {}", self.name));
                    self.stage = Stage::Look;
                    return self.think(&company, now);
                }
                self.retry(Stage::Founding { tries: tries + 1 }, tries, now);
                None
            }
            Stage::Repaying { id, before, tries } => {
                if company.loans < before
                    && usize::from(company.loans) == company.owed.len()
                    && (id.is_none() || company.owed.iter().all(|l| l.terms.id != id))
                {
                    self.stage = Stage::Look;
                    return self.think(&company, now);
                }
                if tries >= CONFIRM_TRIES {
                    self.say("the bank has not confirmed repayment".into());
                    self.rest(now);
                } else {
                    self.retry(
                        Stage::Repaying {
                            id,
                            before,
                            tries: tries + 1,
                        },
                        tries,
                        now,
                    );
                }
                None
            }
            Stage::Borrowing { before, tries } => {
                if company.loans > before {
                    self.say(format!("borrowed; it has {}", company.money));
                    self.stage = Stage::Look;
                    return self.think(&company, now);
                }
                if tries >= CONFIRM_TRIES {
                    self.say("its loan did not come".into());
                    self.rest(now);
                } else {
                    self.retry(
                        Stage::Borrowing {
                            before,
                            tries: tries + 1,
                        },
                        tries,
                        now,
                    );
                }
                None
            }
            Stage::StopBuilt {
                site,
                choice,
                tries,
            } => {
                let project = self.project.as_mut()?;
                let (at, _) = *project.stops.last()?;
                if let Some(station) = company
                    .stations
                    .iter()
                    .filter(|s| {
                        s.ends.is_empty()
                            && s.terminals >= 2
                            && !project.previous_stations.contains(&s.id)
                            && !project.stops.iter().any(|(_, id)| *id == Some(s.id))
                    })
                    .filter_map(|s| {
                        let d = P::of(s.pos).flat_distance(at);
                        (d <= MATCH_DISTANCE).then_some((s, d))
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(s, _)| s)
                {
                    if let Some(last) = project.stops.last_mut() {
                        *last = (P::of(station.pos), Some(station.id));
                    }
                    self.next_stop(site + 1, now);
                } else if tries >= CONFIRM_TRIES {
                    // Try the next street by that centre.
                    project.stops.pop();
                    self.stage = Stage::StopVerdict {
                        site,
                        choice: choice + 1,
                    };
                } else {
                    self.retry(
                        Stage::StopBuilt {
                            site,
                            choice,
                            tries: tries + 1,
                        },
                        tries,
                        now,
                    );
                }
                None
            }
            Stage::DepotBuilt { at, street, tries } => {
                let found = company
                    .depots
                    .iter()
                    .find(|d| {
                        d.file.as_str() == place::ROAD_DEPOT
                            && P::of(d.at).flat_distance(P::of(at)) <= 2.0
                    })
                    .cloned();
                match found {
                    // Built and snapped onto the street in one action.
                    Some(depot) if depot.connected => {
                        self.project.as_mut()?.depot = Some(depot);
                        return self.make_line(now);
                    }
                    Some(_) if tries >= CONFIRM_TRIES => {
                        self.say("its depot did not reach the street".into());
                        self.give_up_project(now);
                    }
                    None if tries >= CONFIRM_TRIES => {
                        // Not built: what refused it there (whose the
                        // street's junctions are, say) refuses its other
                        // side too.
                        if let Some(project) = self.project.as_mut() {
                            project.depot_tries.retain(|(i, _)| *i != street);
                            project.depot_priced.retain(|p| p.street != street);
                        }
                        self.stage = Stage::DepotVerdict;
                    }
                    _ => self.retry(
                        Stage::DepotBuilt {
                            at,
                            street,
                            tries: tries + 1,
                        },
                        tries,
                        now,
                    ),
                }
                None
            }
            Stage::StationBuilt {
                site,
                at,
                street,
                tries,
            } => {
                let found = company
                    .stations
                    .iter()
                    .find(|s| {
                        s.ends.is_empty()
                            && s.terminals > 0
                            && !self
                                .project
                                .as_ref()
                                .is_some_and(|p| p.previous_stations.contains(&s.id))
                            && P::of(s.pos).flat_distance(P::of(at)) <= 5.0
                    })
                    .map(|s| s.id);
                match found {
                    Some(id) => {
                        self.project.as_mut()?.stops.push((P::of(at), Some(id)));
                        self.next_stop(site + 1, now);
                    }
                    None if tries >= CONFIRM_TRIES => {
                        // Not built: the next street, not this one's other side.
                        if let Some(project) = self.project.as_mut() {
                            project.station_tries.retain(|(i, _)| *i != street);
                            project.station_priced.retain(|p| p.street != street);
                        }
                        self.stage = Stage::StationVerdict { site };
                    }
                    None => self.retry(
                        Stage::StationBuilt {
                            site,
                            at,
                            street,
                            tries: tries + 1,
                        },
                        tries,
                        now,
                    ),
                }
                None
            }
            Stage::Opening => self.make_line(now),
            Stage::CheckEmpty => self.cancel_empty(&company, now, false),
            Stage::OpeningFunds { until } => {
                if self.empty_opening(&company).is_none() {
                    self.give_up_project(now);
                    return None;
                }
                let p = self.project.as_ref()?;
                let connected = p.depot.as_ref().is_some_and(|garage| {
                    company.depots.iter().any(|d| {
                        d.connected
                            && d.at == garage.at
                            && d.file == garage.file
                            && d.file.as_str() == place::ROAD_DEPOT
                    })
                });
                if !connected || self.fleet_space(&company) < p.fleet.max(1) {
                    return self.cancel_empty(&company, now, false);
                }
                if p.road_model.as_ref()?.price <= self.available(None) {
                    // A change of year or a withdrawn model must still
                    // pass exactly the same quote check as a new order.
                    self.stage = Stage::Models;
                } else if now >= until {
                    return self.cancel_empty(&company, now, true);
                } else {
                    self.wait_for_receipts(now, until);
                }
                None
            }
            Stage::LineMade { tries } => {
                let project = self.project.as_mut()?;
                let stops: Vec<StationId> = project.stops.iter().filter_map(|(_, s)| *s).collect();
                if let Some(line) = company.lines.iter().find(|l| {
                    !project.previous_lines.contains(&l.id)
                        && l.stops.iter().copied().eq(stops.iter().copied())
                }) {
                    project.line = Some(line.id);
                    project.reserve(&mut self.memo);
                    let described = project.serves.describe();
                    if let Some(cargo) = project.serves.cargo() {
                        let entry = (line.id.0, cargo.as_str().to_owned());
                        let id = line.id.0;
                        self.chain_line(id);
                        if !self.memo.cargo_lines.contains(&entry) {
                            self.memo.cargo_lines.push(entry);
                        }
                    }
                    // A replacement driver without the original quote
                    // cannot buy an arbitrary vehicle for this opening.
                    self.note_depot(line.id, None);
                    self.say(format!("opened {described}"));
                    self.stage = Stage::Models;
                } else if tries >= CONFIRM_TRIES {
                    self.give_up_project(now);
                } else {
                    self.retry(Stage::LineMade { tries: tries + 1 }, tries, now);
                }
                None
            }
            Stage::Bought { before, tries } => {
                let new = self.purchase(&company, &before);
                match new {
                    Some(vehicle) => {
                        let line = self.line_now()?;
                        let action = Action::AssignLine(AssignLine {
                            vehicles: BoundedVec::new(vec![vehicle]).ok()?,
                            line: Some(line),
                            first_stop: None,
                        });
                        self.stage = Stage::Assigned { vehicle, tries: 0 };
                        let out = self.act(&action, now);
                        if out.is_none() {
                            // Its hands are busy: try again soon.
                            self.stage = Stage::Bought { before, tries };
                            self.wake = Some(now + SETTLE);
                        }
                        out
                    }
                    None if tries >= CONFIRM_TRIES => {
                        self.say("its bus did not come".into());
                        self.give_up_project(now);
                        None
                    }
                    None => {
                        self.retry(
                            Stage::Bought {
                                before,
                                tries: tries + 1,
                            },
                            tries,
                            now,
                        );
                        None
                    }
                }
            }
            Stage::Assigned { vehicle, tries } => {
                let line = self.line_now()?;
                let runs = company
                    .vehicles
                    .iter()
                    .any(|v| v.id == vehicle && v.line == Some(line));
                if runs {
                    self.after_bus(&company, now)
                } else if tries >= CONFIRM_TRIES {
                    if !self.may_act(now) {
                        self.retry(Stage::Assigned { vehicle, tries }, tries, now);
                        return None;
                    }
                    self.give_up_project(now);
                    self.return_idle(&company, line, vehicle, now)
                } else {
                    self.retry(
                        Stage::Assigned {
                            vehicle,
                            tries: tries + 1,
                        },
                        tries,
                        now,
                    );
                    None
                }
            }
            _ => None,
        }
    }

    fn retry(&mut self, stage: Stage, _tries: u32, now: Instant) {
        self.stage = stage;
        self.wake = Some(now + SETTLE);
    }

    /// The line it is filling with buses.
    fn line_now(&self) -> Option<LineId> {
        self.project
            .as_ref()
            .and_then(|p| p.line)
            .or_else(|| self.topping.as_ref().map(|d| d.line))
    }

    fn dispatch_line(&self) -> Option<&AiLine> {
        let line = self.topping.as_ref()?.line;
        self.company.as_ref()?.lines.iter().find(|l| l.id == line)
    }

    /// The cargo of the line it is filling, if it carries one.
    fn cargo_now(&self) -> Option<ResName> {
        if let Some(project) = &self.project {
            return project.serves.cargo().cloned();
        }
        let line = self.topping.as_ref()?.line;
        self.memo
            .cargo_lines
            .iter()
            .find(|(id, _)| *id == line.0)
            .map(|(_, cargo)| Text::lossy(cargo))
    }

    /// Only act on a single new, idle vehicle of the ordered model.
    /// An older purchase or another line's return is not our order.
    fn purchase(&self, c: &AiCompany, before: &[VehicleId]) -> Option<VehicleId> {
        let model = &self.model.as_ref()?.model;
        let mut added = c
            .vehicles
            .iter()
            .filter(|v| v.idle && v.line.is_none() && v.model == *model && !before.contains(&v.id));
        let one = added.next()?;
        added.next().is_none().then_some(one.id)
    }

    fn fleet_stopped(&self, line: LineId) -> bool {
        self.memo.dispatch.contains(&(line.0, None))
    }

    fn stop_fleet(&mut self, line: LineId) {
        self.owed.retain(|o| o.line != line);
        self.note_depot(line, None);
        self.say(format!(
            "stops ordering vehicles for line {} after a missing purchase or assignment",
            line.0
        ));
    }

    /// The purchase must still be idle at the depot and absent
    /// from every line in a fresh observation. A late assignment
    /// wins while waiting for our turn.
    fn return_idle(
        &mut self,
        c: &AiCompany,
        line: LineId,
        vehicle: VehicleId,
        now: Instant,
    ) -> Option<Out> {
        if !c.vehicles.iter().any(|v| {
            v.id == vehicle
                && v.idle
                && v.line.is_none()
                && self.model.as_ref().is_some_and(|m| m.model == v.model)
        }) || c.lines.iter().any(|l| l.vehicles.contains(&vehicle))
        {
            return None;
        }
        let action = Action::SellVehicle {
            vehicles: BoundedVec::new(vec![vehicle]).ok()?,
        };
        self.say(format!("sells its unassigned purchase for line {}", line.0));
        self.stage = Stage::Upkeep(upkeep::Upkeep::Sold { vehicle, tries: 0 });
        self.act(&action, now)
    }

    fn note_depot(&mut self, line: LineId, at: Option<Pos>) {
        self.memo.dispatch.retain(|(n, _)| {
            *n != line.0
                && self
                    .company
                    .as_ref()
                    .is_some_and(|c| c.lines.iter().any(|l| l.id.0 == *n))
        });
        self.memo.dispatch.push((line.0, at));
    }

    /// The industry's loading stop need not appear in the company's
    /// station list. Reuse the garage that sent the first truck. A
    /// garage connected to some road may be on another island.
    fn road_depot<'a>(&self, company: &'a AiCompany, line: &AiLine) -> Option<&'a AiDepot> {
        let mut available = company
            .depots
            .iter()
            .filter(|d| d.connected && d.file.as_str() == place::ROAD_DEPOT);
        if let Some((_, origin)) = self.memo.dispatch.iter().find(|(n, _)| *n == line.id.0) {
            let at = (*origin)?;
            return available.find(|d| d.at == at);
        }
        // Old drivers did not remember dispatch locations. When
        // there is more than one choice, require a known stop.
        let at = line.stops.iter().find_map(|s| {
            company
                .stations
                .iter()
                .find(|st| st.id == *s)
                .map(|s| P::of(s.pos))
        });
        if let Some(at) = at {
            let d = |garage: &AiDepot| P::of(garage.at).flat_distance(at);
            return available.min_by(|a, b| d(a).total_cmp(&d(b)));
        }
        let one = available.next()?;
        available.next().is_none().then_some(one)
    }

    fn depot_now(&self) -> Option<AiDepot> {
        self.project
            .as_ref()
            .and_then(|p| p.depot.clone())
            .or_else(|| self.topping.as_ref().map(|d| d.depot.clone()))
    }

    /// Keep the usual survey rotation even without a loan. An
    /// industry-to-industry opportunity need not show up in town needs.
    fn wait_for_market(&mut self, now: Instant) {
        if self.survey_turn == 0 {
            self.say("waits for a market before taking a loan".into());
        }
        self.survey_turn = self.survey_turn.wrapping_add(1);
        self.rest(now);
    }

    fn rail_or_wait(&mut self, railway: bool, now: Instant) {
        if railway {
            self.stage = Stage::StartingTerms(Opening::Railway);
        } else {
            self.wait_for_market(now);
        }
    }

    /// Borrowing and building must agree on which routes we can try.
    /// A closed service still has a claim in the company's memory.
    fn bus_taken(&self, a: TownId, b: TownId) -> bool {
        let key = bus_pair_key(a, b);
        self.memo.served.contains(&key)
            || self.memo.given_up.contains(&key)
            || self.given_up.iter().any(|(id, _)| *id == key)
            || self.memo.served.contains(&train::passenger_key(a, b))
    }

    /// A rival can claim a route while we are at the bank.
    /// Check once more if another service is still waiting for
    /// its first riders and few unserved connections remain.
    fn recheck_opening(&self, report: &BusMarkets) -> bool {
        if !self.competing
            || !report
                .towns
                .iter()
                .any(|t| t.travel.iter().any(|r| r.services > 0 && r.riding == 0))
        {
            return false;
        }
        let free = match self.profile.difficulty {
            AiDifficulty::Easy => 0..=1,
            AiDifficulty::Normal => 1..=2,
            AiDifficulty::Hard => 0..=2,
        };
        if !self.few_markets(&report.towns, &report.pairs, free) {
            return false;
        }
        // Several branches can open in quick succession at a busy
        // interchange. Normal waits there only if a single route
        // looks able to pay for a bus and its own garage.
        self.profile.difficulty != AiDifficulty::Normal
            || report.towns.iter().any(well_connected)
                && self.company.as_ref().is_some_and(|c| {
                    let [first, second] = self.opening_margins(c, report, None);
                    first > 0.0 && second <= 0.0
                })
    }

    /// A late arrival can find every corridor already served.
    /// Incomplete local data still needs a full survey.
    fn opening_by_bus(&self, report: &BusMarkets, loan: Option<(&LoanTerms, i64)>) -> bool {
        let towns = &report.towns;
        let Some(c) = self.company.as_ref() else {
            return false;
        };
        // A placeholder for a missing model is only useful for
        // estimates. Even a busy route cannot sell a ticket without
        // a bus. Other modes can still justify borrowing this year.
        if self.bus_models.is_empty() {
            return false;
        }
        if self.opening_intercity(c, report, loan) {
            return true;
        }
        let easy = self.profile.difficulty == AiDifficulty::Easy;
        towns.iter().any(|t| {
            // Once a garage exists, on_towns will not build
            // another local depot on uncovered credit. Easy
            // will not start a local loop at all on that loan.
            let home = self.road_depot_by(t.pos);
            if (!c.depots.is_empty() && (easy || !home))
                || self.memo.served.contains(&t.id.0)
                || self.given_up.iter().any(|(key, _)| *key == t.id.0)
            {
                return false;
            }
            if !self.can_price_district(c, t) {
                return true;
            }
            if easy {
                self.easy_district(c, t, home).is_some()
            } else {
                self.local_possible(c, t, home)
            }
        })
    }

    /// An expensive loan justified by two services needs evidence
    /// that several independent routes are actually available. Easy
    /// keeps its stricter limit on both the payment and annual fee.
    fn opening_credit(
        &mut self,
        c: &AiCompany,
        offer: LoanTerms,
        now: Instant,
    ) -> Option<LoanTerms> {
        if self.seen_bus.is_none() && c.infrastructure.is_some() {
            self.stage = Stage::StartingPrice;
            return None;
        }
        // Read a fresh balance and bank offers after checking for
        // customers. Never retain one survey for a later loan.
        let priced = network::has_prices(c);
        if priced && !matches!(self.stage, Stage::StartingTerms(_)) {
            self.stage = Stage::StartingMarkets;
            return None;
        }
        // Two services and a year of bills before the first receipts.
        // Easy's hands take twenty seconds per order so also reserve
        // a full year of vehicle running costs for both openings.
        let easy = self.profile.difficulty == AiDifficulty::Easy;
        let running = if easy {
            self.seen_bus.unwrap_or(BUS_RECKONED).running
        } else {
            0.0
        };
        let opening =
            self.startup_cost(c) + 2.0 * (network::Works::road(c, 2, true).annual + running);
        use money::LargeLoan;
        let ceiling = if priced && !easy && !self.bus_models.is_empty() {
            LargeLoan::OneLine
        } else {
            LargeLoan::Exclude
        };
        let usual =
            if self.competing || matches!(self.stage, Stage::StartingTerms(Opening::Railway)) {
                money::contested_start(c, offer.clone(), opening, ceiling)
            } else {
                offer.clone()
            };
        if !priced {
            return Some(usual);
        }
        let report = match &self.stage {
            Stage::StartingTerms(Opening::Passengers(report)) => report,
            Stage::StartingTerms(Opening::Railway) => {
                let ready =
                    money::for_minimum(c, usual, train::RAIL_MONEY, self.profile.reserve_percent);
                if ready.is_none() {
                    self.wait_for_market(now);
                }
                return ready;
            }
            Stage::StartingTerms(Opening::Delivery {
                trucks,
                orders,
                railway,
            }) => {
                let works = network::Works::freight(self.company.as_deref(), true, true);
                let speed = f64::from(self.speed.max(100)) / 100.0;
                // Stream the combinations. A town with no affordable
                // truck is neither a second business nor evidence
                // against a paying service to another town.
                let mut choices = orders
                    .iter()
                    .flat_map(|order| trucks.iter().map(move |&truck| order.quote(truck)))
                    .filter_map(|q| {
                        let e = q.service(works, self.opening_limit())?;
                        let terms = network::opening_reserve(
                            e,
                            q.road.round(q.truck),
                            q.first_delivery(),
                            network::build_time(self, speed),
                            300.0 * speed,
                        );
                        Some((e.capital, terms))
                    })
                    .peekable();
                if choices.peek().is_none() {
                    self.rail_or_wait(*railway, now);
                    return None;
                }
                let ready = money::for_delivery(c, usual, choices, CAPITAL_MARGIN);
                if ready.is_none() {
                    self.wait_for_market(now);
                }
                return ready;
            }
            _ => return Some(usual),
        };
        let chosen = if self.competing {
            self.passenger_loan(c, report, usual, offer, opening)
        } else if let Some(longer) = money::for_pair(c, &usual, opening)
            && self.pair_pays_fee(c, report, &longer)
            // A company with several independent prospects can
            // earn from other lines before the ordinary loan expires.
            && !self.spare_markets(&report.towns, report.pairs.iter().copied(), None)
        {
            longer
        } else {
            usual
        };
        // A short loan may run out before the second fare. Two
        // marginal branches may need longer still to pay for their
        // common garage. Price the actual terms before signing.
        let ready = money::for_opening(c, chosen, |terms, p| {
            self.opening_by_bus(report, Some((terms, p)))
        });
        if ready.is_none() {
            self.wait_for_market(now);
        }
        ready
    }

    fn passenger_loan(
        &self,
        c: &AiCompany,
        report: &BusMarkets,
        usual: LoanTerms,
        offer: LoanTerms,
        opening: f64,
    ) -> LoanTerms {
        use money::LargeLoan;
        let easy = self.profile.difficulty == AiDifficulty::Easy;
        let ceiling = if easy {
            LargeLoan::OneLine
        } else {
            LargeLoan::TwoLines
        };
        let longer = money::contested_start(c, offer, opening, ceiling);
        let survey = if easy {
            money::lighter(&longer, &usual, c.month)
        } else {
            // Recover the higher fee before the first bus needs
            // replacing. Do not extend an existing long-term bet.
            longer.amount > money::LARGE_START
                && longer.duration > usual.duration
                && longer.duration < i64::from(self.bus_life) * 1000
                && usual.amount <= money::LARGE_START
        };
        // A wider network can recover a higher fee from later
        // services. On a limited map compare what the two starters
        // could earn in the extra years the bank offers.
        let limited = !easy && self.one_bus_outlook(c, report);
        let outlasts_bus = self.bus_life > 0 && usual.duration > i64::from(self.bus_life) * 1000;
        let fee = money::term_fee(&usual);
        let shared =
            !easy && fee > opening * 0.5 && self.few_markets(&report.towns, &report.pairs, 0..=0);
        // Several visible links may support only one independent
        // opening. On a contested loan due within one opening year
        // and two bus payback periods, check what the second line
        // could actually earn before charging it half the fee.
        let margins =
            (shared && !limited && fee <= opening && usual.duration <= 96 * i64::from(c.month))
                .then(|| self.opening_margins(c, report, None));
        let one = limited || margins.is_some_and(|[first, second]| first > 0.0 && second <= 0.0);
        let fee_limit = if one { opening * 0.5 } else { opening };
        if (easy || fee > fee_limit)
            && let Some(smaller) = money::for_small_market(
                c,
                &usual,
                opening,
                // Easy has fewer expansion options. Normal and
                // Hard keep four years unless every nearby pair
                // has an operator or the only service must pay for
                // a replacement before the longer loan matures.
                // Keep the full cash reserve for two openings.
                easy || limited && outlasts_bus || shared,
                || {
                    let [first, second] =
                        margins.unwrap_or_else(|| self.opening_margins(c, report, None));
                    let annual = first + second;
                    // Easy may have to wait on one unproven line on a
                    // loan longer than its bus lasts. Normal can open
                    // two, but checks whether it needs a replacement
                    // fleet to cover the fee in a contested market.
                    let renew = outlasts_bus
                        && (easy
                            || limited
                            || self.profile.difficulty == AiDifficulty::Normal
                                && report.pairs.iter().any(|&(i, j)| {
                                    rival_lines(&report.towns[i], &report.towns[j]) > 0
                                }));
                    money::OpeningIncome {
                        annual,
                        before_renewal: renew
                            .then_some((self.bus_life, if easy { first } else { annual })),
                    }
                },
            )
            && !self.spare_markets(&report.towns, report.pairs.iter().copied(), None)
        {
            return smaller;
        }
        let modest = if easy || money::term_fee(&usual) > opening {
            money::modest_start(c, &usual, opening)
        } else {
            None
        };
        if !survey && modest.is_none() {
            return usual;
        }
        let BusMarkets { towns, pairs } = report;
        // When other operators have left at most one free route
        // even Normal and Hard should avoid paying more for the
        // loan than for the two openings it was meant to fund.
        if !easy
            && let Some(small) = &modest
            && self.few_markets(towns, pairs, 0..=1)
        {
            return small.clone();
        }
        if (survey || easy && modest.is_some())
            && self.spare_markets(towns, pairs.iter().copied(), (!easy).then_some(&longer))
        {
            return if survey { longer } else { usual };
        }
        if easy { modest.unwrap_or(usual) } else { usual }
    }

    /// A pair of starter services with separate garages. A shared
    /// garage leaves more cash in hand, never needed in advance.
    fn startup_cost(&self, company: &AiCompany) -> f64 {
        2.0 * (network::Works::road(company, 2, true).capital
            + self.seen_bus.unwrap_or(BUS_RECKONED).price)
    }

    /// Waiting for one route to mature can leave a late entrant
    /// without any other intercity market to serve. On a loan due
    /// within one bus lifetime or a fully priced upper-tier opening,
    /// try two markets if both fit beside a year of payments.
    /// On other long loans, Normal and Hard also check that
    /// they could replace both buses. Each purchase needs its own quote.
    #[allow(clippy::cast_precision_loss)]
    fn can_start_two(&self, c: &AiCompany, books: money::Books) -> bool {
        if c.month == 0 || self.bus_life == 0 || c.owed.is_empty() {
            return false;
        }
        let free = c.money.saturating_sub(books.owing.saturating_mul(12)) as f64;
        let starts = self.startup_cost(c);
        if free < starts {
            return false;
        }
        let renewals = self.profile.difficulty != AiDifficulty::Easy
            && c.owed.len() == 1
            && network::has_prices(c)
            && money::Books::complete_terms(c)
            && self
                .seen_bus
                .is_some_and(|bus| free >= starts + 2.0 * bus.price);
        c.owed.iter().all(|l| {
            l.months_left > 0
                && (u64::from(l.months_left) * u64::from(c.month)
                    <= u64::from(self.bus_life) * 1000
                    || (!self.bus_models.is_empty()
                        && c.infrastructure.is_some()
                        && (l.terms.amount > money::LARGE_START || renewals)))
        })
    }

    /// Hard may put a third bus to work before either starter has a
    /// fare history. Leave cash for four independent starts and the
    /// usual reserves. The next survey must still show multiple
    /// independent openings and a route from a garage we already own.
    #[allow(clippy::cast_precision_loss)]
    fn can_start_three(&self, c: &AiCompany) -> bool {
        self.profile.difficulty == AiDifficulty::Hard
            && c.loans == 1
            && money::Books::complete_terms(c)
            && c.owed.first().is_some_and(|l| l.months_left > 48)
            && network::has_prices(c)
            && !self.bus_models.is_empty()
            && c.lines.len() == 2
            && c.lines.iter().all(|l| {
                self.kind_of(l) == Kind::Bus
                    && l.problems == 0
                    && l.stops.len() == 2
                    && l.vehicles.len() == 1
            })
            && self.spendable() as f64 >= 2.0 * self.startup_cost(c)
    }

    /// While other companies are also opening, a third unproven
    /// branch needs evidence of demand. Require two active routes
    /// earning in both periods, a positive company result after fees,
    /// and enough free cash for two independent starts. The actual
    /// service still needs a return path and a funded quote.
    #[allow(clippy::cast_precision_loss)]
    fn can_try_branch(&self, c: &AiCompany, books: money::Books) -> bool {
        self.profile.difficulty != AiDifficulty::Easy
            && !self.bus_models.is_empty()
            && self.seen_bus.is_some()
            && books.earning > 0
            && c.lines
                .iter()
                .filter(|l| {
                    !l.vehicles.is_empty()
                        && l.profit > 0
                        && l.recent.is_some_and(|p| p > 0)
                        && l.problems == 0
                })
                .take(2)
                .count()
                == 2
            && (self.spendable() as f64) >= self.startup_cost(c)
    }

    /// A look at its company: borrow when short, tune its lines, else start
    /// a new one.
    fn think(&mut self, company: &Report, now: Instant) -> Option<Out> {
        let books = money::Books::of(company);
        // Its first line not yet: the room's other AI players' first.
        if company.lines.is_empty() && self.first_line_at.is_some_and(|at| at > now) {
            if !std::mem::replace(&mut self.first_line_said, true) {
                self.say("lets the room's other AI players start first".into());
            }
            self.rest(now);
            if let Some(at) = self.first_line_at {
                self.wake = Some(at.min(now + self.profile.think_after(self.speed)));
            }
            return None;
        }
        // Borrowing as a player would: to start out, and after only what
        // its lines carry (`money::offer_to_take`).
        if company.money < BORROW_BELOW
            && company.loans < self.profile.loans_most
            && !books.recovers(company, BORROW_BELOW)
            && let Some(offer) = money::offer_to_take(
                company,
                &books,
                self.profile.big_loans,
                self.profile.borrow_cover,
            )
        {
            if !self.may_act(now) {
                self.stage = Stage::Look;
                self.wake = self.acted.map(|when| when + self.profile.action_gap);
                return None;
            }
            let offer = if (self.competing || network::has_prices(company))
                && company.lines.is_empty()
                && company.owed.is_empty()
            {
                self.opening_credit(company, offer, now)?
            } else {
                offer
            };
            self.say(format!(
                "takes a loan of {} over {} months at {:.1} % over the term, {} a month",
                offer.amount,
                if company.month == 0 {
                    0
                } else {
                    offer.duration / i64::from(company.month)
                },
                offer.percentage as f64 / 10_000.0,
                money::payment(&offer, company.month).unwrap_or(0)
            ));
            let action = Action::Loan(Box::new(LoanOp::Take {
                next: offer.clone(),
                offer,
            }));
            self.stage = Stage::Borrowing {
                before: company.loans,
                tries: 0,
            };
            let out = self.act(&action, now);
            if out.is_none() {
                self.stage = Stage::Look;
                self.wake = Some(now + SETTLE);
            }
            return out;
        }
        // A garage can disappear after the first departure. Remove
        // stale reservations before checking how much the bank can take.
        let garages = &self.memo.dispatch;
        self.owed.retain(|o| {
            company
                .lines
                .iter()
                .any(|l| l.id == o.line && l.vehicles.len() < o.fleet)
                && garages.iter().any(|(n, at)| {
                    *n == o.line.0
                        && at.is_some_and(|at| {
                            company.depots.iter().any(|d| {
                                d.connected && d.at == at && d.file.as_str() == place::ROAD_DEPOT
                            })
                        })
                })
        });
        // Settle outstanding orders before using spare money to
        // repay the bank. This includes scheduled departures.
        if self.owed.is_empty()
            && self.chain.is_empty()
            && let Some(loan) = money::loan_to_repay(company, &books)
        {
            let id = loan.id;
            let action = Action::Loan(Box::new(LoanOp::Repay { loan }));
            let out = self.act(&action, now);
            if out.is_some() {
                self.say(format!("pays a loan back early; it has {}", company.money));
                self.stage = Stage::Repaying {
                    id,
                    before: company.loans,
                    tries: 0,
                };
                return out;
            }
        }
        // A failed credit check and no cash leave only sales or
        // closures. Keep watching the fleet, but don't query vehicles,
        // routes and construction prices until the next receipts.
        if company.money <= 0 {
            if let Some(out) = self.upkeep(company, now, false) {
                return out;
            }
            self.rest(now);
            return None;
        }
        // Its new lines first: one short of its count gets a bus. A settled
        // line keeps the vehicles its load gives it (`upkeep`).
        let new = |line: &AiLine| company.on(line).all(|v| v.worn < upkeep::SETTLED);
        // A vehicle a new line still waits for, its time come.
        let due = self
            .owed
            .iter()
            .filter(|o| {
                o.due.at(self.speed) <= now
                    && company.vehicles.len() < tpf3mp_bridge::ai::MAX_AI_VEHICLES
            })
            .find_map(|o| {
                let line = company.lines.iter().find(|l| l.id == o.line)?;
                Some((line, self.road_depot(company, line)?))
            });
        if let Some((line, depot)) = due {
            self.topping = Some(Dispatch {
                line: line.id,
                depot: depot.clone(),
                reason: None,
            });
            self.stage = Stage::Models;
            return None;
        }
        let short = company
            .lines
            .iter()
            .filter(|l| !self.memo.rail_lines.contains(&l.id.0))
            .filter(|l| !self.owed.iter().any(|o| o.line == l.id))
            .filter(|l| l.vehicles.len() < usize::from(self.profile.buses_first) && new(l))
            .find_map(|l| Some((l, self.road_depot(company, l)?)));
        let space = self.fleet_space(company);
        // The outlet earns nothing until its suppliers run. Honour
        // existing dispatches and keep replacing worn stock, but wait
        // to expand an unrelated line until the inputs have started.
        let expand = space > 0 && self.chain.is_empty();
        if let Some((line, depot)) = short
            && expand
        {
            self.topping = Some(Dispatch {
                line: line.id,
                depot: depot.clone(),
                reason: None,
            });
            self.stage = Stage::Models;
            return None;
        }
        // Care of its lines: worn vehicles replaced, full lines given one
        // more, empty ones one fewer.
        if let Some(out) = self.upkeep(company, now, expand) {
            return out;
        }
        // A small positive bank balance can already be committed
        // in full. Wait for the next fare before surveying new work.
        if self.chain.is_empty() && self.spendable() <= 0 {
            self.rest(now);
            return None;
        }
        if expand && let Some(stage) = self.ready_loop(company, now) {
            self.stage = stage;
            return None;
        }
        // Keep enough room for both districts at both ends, a
        // depot and the opening fleet. Continue maintaining existing
        // services, including replacements and sales, at the limit.
        let max = tpf3mp_bridge::ai::MAX_AI_OWNED;
        if space < FLEET_FIRST_MOST
            || company.lines.len() >= max
            || company.stations.len() + 4 > max
            || company.depots.len() >= max
        {
            self.rest(now);
            return None;
        }
        // Nothing new while its settled lines lose money together and its
        // lines do not cover its loans: it waits, its upkeep selling what
        // loses. Settled lines that earn, if less than its loans take, it
        // builds on with what it has beyond its cushion: run 47's Hard AI,
        // 17 million in hand, held back because no bus network of 1923 earns
        // 322,672 a month, and would have paid its loan down idle. Its young
        // lines' first months, before any fare, count for nothing here.
        let settled_earning = self.settled_earning(company);
        if !books.covered() && self.settled_lines(company) >= 2 && settled_earning <= 0 {
            if !std::mem::replace(&mut self.held_said, true) {
                self.say(format!(
                    "holds back: its settled lines make {settled_earning} a month, its loans take {}",
                    books.owing
                ));
            }
            self.chain.clear();
            self.rest(now);
            return None;
        }
        self.held_said = false;
        // Its chain's next leg, before anything new.
        if !self.chain.is_empty() {
            self.next_leg(now);
            return None;
        }
        // Buses to a passenger station of its own come before anything new,
        // its young lines' wait included: they bring its trains' riders, as
        // a chain's later legs bring its first one's cargo.
        self.unfed_left.retain(|(_, until)| *until > now);
        self.given_up
            .retain(|(_, until)| until.at(self.speed) > now);
        let feeding = !self.unfed_stations(company, None).is_empty();
        // Nothing new while as many of its lines as its difficulty waits on
        // are too young for their money to say what pays: twice as many once
        // [`PROVEN_LINES`] of its settled lines earn together, its money
        // put to work on what it has seen pay. Opening three at a time, nine
        // months each to settle, run 52's Hard AI built some four lines a
        // year, all paying, and its 27 million sat idle.
        let young = company
            .lines
            .iter()
            .filter(|l| self.young(company, l))
            .count();
        let proven = self.settled_lines(company) >= PROVEN_LINES && settled_earning > 0;
        let growth = match self.strategy() {
            Strategy::Expansion if books.covered() => 3,
            Strategy::Prudent if books.owing > 0 => 1,
            _ => 2,
        };
        let young_most = self.profile.young_most * if proven { growth } else { 1 };
        // Sharing a market with other startups invalidates the assumption
        // that all routes can find their forecast riders. While repayments
        // exceed earnings keep two unproven lines at most, except
        // for one funded branch off a paying network or Hard's
        // strictly limited opening from an existing garage.
        let uncertain = self.competing && !books.covered();
        let young_most = if uncertain {
            if young_most >= 2 || self.can_start_two(company, books) {
                2
            } else {
                young_most
            }
        } else {
            young_most
        };
        // Not with money idle on a loan: its payments take what it does
        // not put to work. Run 70's Normal AI, six lines young, waited with
        // four and a half million in hand, and a year on its loan had
        // taken all of it.
        let idle = !uncertain && books.owing > 0 && self.spendable() >= IDLE_MONEY;
        if young >= young_most && !feeding && !idle {
            // The first bus alone cannot recover the price of
            // the garage. Even below IDLE_MONEY let Easy reprice
            // just the other branch of the same opening.
            if let Stage::CheckPartner(other) = self.stage
                && company.lines.len() == 1
                && company.owed.len() == 1
                && network::has_prices(company)
            {
                self.stage = Stage::Partner(other);
                return None;
            }
            if uncertain && young == 2 {
                let early =
                    std::mem::take(&mut self.buses.extension) && self.can_start_three(company);
                if early || self.can_try_branch(company, books) {
                    self.feeding = false;
                    self.stage = Stage::Branch { early };
                    return None;
                }
            }
            if young != self.young_said {
                self.young_said = young;
                self.say(format!(
                    "waits to see what its {young} new line(s) earn before another"
                ));
            }
            self.rest(now);
            return None;
        }
        self.young_said = 0;
        // Then a new line: a town's buses and a cargo's trucks in turn, a
        // kind whose settled lines lose money passed over while the other
        // pays, as a player builds more of what earns.
        self.feeding = feeding;
        if feeding {
            self.stage = Stage::Survey;
            return None;
        }
        let mut cargo = self.strategy().survey_cargo(self.survey_turn) && self.carries_cargo;
        self.survey_turn = self.survey_turn.wrapping_add(1);
        // Money for a railway whole in hand: looks at what a train could
        // carry before a bus line takes a tenth of it, [`RAIL_LOOKS`] of
        // them since its last railway opened. Run 69: both AIs opened a bus
        // line first and then found a stone railway reckoned at five
        // million a year in fares too dear by less than that line had cost;
        // in run 70, looking once, the Hard AI found the first too dear
        // and the second, a bus line later, as well.
        let railways = company
            .lines
            .iter()
            .filter(|l| self.memo.rail_lines.contains(&l.id.0))
            .count();
        if railways != self.rail_looks.0 {
            self.rail_looks = (railways, 0);
        }
        // Survey once before spending a large opening loan on buses,
        // even if the cash reserve takes the discretionary budget below
        // the usual survey threshold. Keep the full reserve when pricing
        // the actual railway. Easy otherwise missed a paying railway
        // until ten years after taking out a four-year loan.
        let opening = company.lines.is_empty()
            && self.rail_looks.1 == 0
            && books.owing > 0
            && company.money >= RAIL_FIRST_MONEY;
        let survey_at = if opening {
            train::RAIL_MONEY
        } else {
            RAIL_FIRST_MONEY
        };
        if self.carries_cargo && self.rail_looks.1 < RAIL_LOOKS && self.spendable() >= survey_at {
            // After a railway survey let buses have the next look.
            self.survey_turn = if self.strategy() == Strategy::Freight {
                2
            } else {
                0
            };
            cargo = true;
            self.rail_looks.1 += 1;
        }
        let (buses, trucks) = (
            self.kind_pays(company, Kind::Bus),
            self.kind_pays(company, Kind::Truck),
        );
        if cargo && !trucks && buses {
            cargo = false;
        } else if !cargo && self.carries_cargo && !buses && trucks {
            cargo = true;
        }
        self.stage = if cargo {
            Stage::SurveyNeeds
        } else {
            Stage::Survey
        };
        None
    }

    /// Its own line that carries on what `works` makes, loading at the
    /// works' own station: with it the works takes what it is brought.
    fn outlet_of(&self, works: &AiIndustry) -> Option<LineId> {
        let station = works.station?;
        self.company
            .as_ref()?
            .lines
            .iter()
            .find(|l| l.stops.first() == Some(&station))
            .map(|l| l.id)
    }

    /// A line into `to` belongs with the chain of the outlet it carries
    /// for, if that is one of its own: judged with it, not before the
    /// works' cargo flows.
    fn join_outlets_chain(&mut self, to: &Taker) {
        let Taker::Industry(works) = to else {
            return;
        };
        if let Some(outlet) = self.outlet_of(works) {
            let group = self
                .memo
                .chains
                .iter()
                .position(|g| g.contains(&outlet.0))
                .unwrap_or_else(|| {
                    self.memo.chains.push(vec![outlet.0]);
                    let over = self.memo.chains.len().saturating_sub(CHAINS_KEPT);
                    self.memo.chains.drain(..over);
                    self.memo.chains.len() - 1
                });
            self.chain_group = Some(group);
        }
    }

    /// Compare standalone road and rail lines first. A production
    /// chain can require several buildings before the first payment.
    fn on_industries(&mut self, industries: Vec<AiIndustry>, now: Instant) {
        self.given_up
            .retain(|(_, until)| until.at(self.speed) > now);
        self.chain_group = None;
        self.blocked_roads
            .retain(|(_, until)| until.at(self.speed) > now);
        let towns = std::mem::take(&mut self.needing);
        self.freight_markets(&towns, &industries);
        let markets::Markets {
            roads: mut picks,
            rail: mut by_train,
            trains,
            below_minimum,
        } = self.markets(&towns, &industries);
        // Only road bids preferred to the bus made the shortlist.
        // Reuse this town survey if the bus stayed ahead.
        if matches!(self.stage, Stage::CompareOpening(_)) {
            if picks.is_empty() {
                self.on_towns(towns, now);
                return;
            }
            by_train.clear();
        }
        // What it weighed, for its driver's log: the best of each.
        let named = |route: &CargoRoute| {
            format!(
                "{} from {} to {} ({:.0} m)",
                cargo_name(route.cargo.as_str()),
                route.from.name.as_str(),
                route.to.name(),
                route.distance()
            )
        };
        let weighed = format!(
            "weighs {} cargo line(s) by truck{} and {} by train{}",
            picks.len(),
            picks
                .first()
                .map_or(String::new(), |r| format!(", the best {}", named(&r.leg))),
            trains,
            by_train.first().map_or(String::new(), |(fares, r)| format!(
                ", the best {} for {fares:.0} a year in fares",
                named(r)
            )),
        );
        if weighed != self.weighed_said {
            self.say(weighed.clone());
            self.weighed_said = weighed;
            if by_train.is_empty() && below_minimum > 0.0 {
                let minimum = self.minimum_rail_fares();
                self.say(format!("found its rail line, up to {below_minimum:.0} a year in fares, not worth surveying below {minimum:.0} even with free track"));
            }
        }
        // A production chain where a town's need has a maker that makes too
        // little of it. Check the legs when no single prospect qualifies.
        let skip = |from: &AiIndustry, cargo: &ResName, to: chain::Recipient| {
            let key = route_key(from.pos, cargo.as_str());
            let road = match to {
                chain::Recipient::Works(at) => rail_site_key(key, at),
                chain::Recipient::Town(t) => town_site_key(key, t),
            };
            from.carried > 0
                || self.memo.served.contains(&key)
                || self.given_up.iter().any(|(id, _)| *id == key)
                || self.blocked_roads.iter().any(|(id, _)| *id == road)
        };
        // A chain can only be chosen in the absence of a paying
        // standalone prospect. Skip the recursive search otherwise.
        let money = self.spendable();
        let single = !picks.is_empty()
            || (money >= train::RAIL_MONEY
                && by_train
                    .first()
                    .is_some_and(|(fares, _)| *fares >= CARGO_TRAIN_FARES_LEAST));
        let mut found = if single || money < CHAIN_MONEY {
            Vec::new()
        } else {
            chain::for_routes(
                &industries,
                &towns,
                &chain::Limits {
                    reach: self.profile.cargo_most,
                    least_made: CARGO_LEAST,
                    least_short: NEED_LEAST,
                    nearest: CARGO_NEAREST,
                    depth: self.profile.chain_depth,
                },
                skip,
                |maker, cargo, town, source| {
                    let outlet = town_site_key(route_key(maker.pos, cargo.as_str()), town);
                    let deal = supply_key(outlet, source);
                    self.blocked_roads.iter().any(|(id, _)| *id == deal)
                },
            )
        };
        if let Some(c) = self.company.as_deref() {
            // Each following leg must still pass the ordinary new
            // line checks after all previous departures. Avoid a
            // partial chain at the end of the visible fleet.
            let space = self.fleet_space(c);
            let max = tpf3mp_bridge::ai::MAX_AI_OWNED;
            found.retain(|(_, legs)| {
                let n = legs.len();
                space >= n * FLEET_FIRST_MOST
                    && c.lines.len() + n <= max
                    && c.stations.len() + 4 + 2 * n.saturating_sub(1) <= max
                    && c.depots.len() + n <= max
            });
        }
        if !found.is_empty() {
            let among = self.profile.pick_among.min(found.len()).max(1);
            #[allow(clippy::cast_possible_truncation)]
            let pick = (self.random() % among as u64) as usize;
            let legs = found[pick].1.clone();
            let first = &legs[0];
            self.say(format!(
                "plans a chain of {} lines bringing {} to {}",
                legs.len(),
                cargo_name(first.cargo.as_str()),
                first.to.name()
            ));
            self.supplies.clear();
            self.chain = legs.into_iter().collect();
            // Reserve the next index. A failed road survey must not
            // evict a working chain from the next driver's memo.
            self.chain_group = Some(self.memo.chains.len());
            self.check_chain_roads(1, now);
            return;
        }
        // Trains first: with money enough for a rail line, the cargo
        // whose fares by train are reckoned to come to most, among its
        // difficulty's picks; one whose fares would carry a train needs no
        // settled lines' earnings to begin ([`CARGO_TRAIN_FARES_LEAST`]).
        if money >= train::RAIL_MONEY && !by_train.is_empty() {
            #[allow(clippy::cast_possible_truncation)]
            let pick = (self.random() % by_train.len() as u64) as usize;
            let (fares, route) = by_train.swap_remove(pick);
            self.leg_now = None;
            if self.start_rail(route, fares) {
                self.say(format!("reckons its fares at {fares:.0} a year"));
                return;
            }
        }
        picks.truncate(self.profile.towns_weighed.max(1));
        if picks.is_empty() {
            self.say("found no cargo to carry".into());
            // The first survey can check both markets, in either
            // order. Do not bounce an empty report between the two.
            if matches!(
                self.stage,
                Stage::SurveyIndustries {
                    checked_passengers: true
                }
            ) {
                self.rest(now);
                return;
            }
            // This survey just read the town destinations for the
            // industries. No action intervened. Inspect the same report
            // for passengers without asking the game for it twice.
            self.on_towns(towns, now);
            return;
        }
        if self.spendable() < TRUCK_LINE_MONEY {
            self.say("waits for money".into());
            self.rest(now);
            return;
        }
        let among = self.profile.pick_among.min(picks.len()).max(1);
        #[allow(clippy::cast_possible_truncation)]
        let pick = (self.random() % among as u64) as usize;
        let first = picks.remove(
            if self.profile.difficulty == AiDifficulty::Easy
                || picks[pick].worth >= 0.9 * picks[0].worth
            {
                pick
            } else {
                0
            },
        );
        self.best_truck = None;
        self.routes = std::iter::once(first)
            .chain(picks)
            .take(if self.profile.difficulty == AiDifficulty::Easy {
                ROUTE_TRIES
            } else {
                self.road_choices()
            })
            .collect();
        self.stage = Stage::Route { outward: None };
    }

    /// Bound the pathfinder work of one survey, both directions per road.
    fn road_choices(&self) -> usize {
        match self.profile.difficulty {
            AiDifficulty::Easy => 1,
            AiDifficulty::Normal => 3,
            AiDifficulty::Hard => ROUTE_TRIES,
        }
    }

    /// Roads change as the towns grow. A missed connection should
    /// be checked again after two game years at the current speed.
    fn road_retry(now: Instant) -> Due {
        Due::travel(now, econ::YEAR * 2.0, DEAD_LEG_FOR)
    }

    /// Its chain's later legs within its trucks' reach asked of the
    /// pathfinder in turn from leg `from`, before any is built; then its
    /// first leg. A leg long enough for a railway is asked too: trucks carry
    /// it where its railway is not built, and run 49 began a meat railway
    /// whose grain leg, long enough for a railway, got neither.
    fn check_chain_roads(&mut self, from: usize, now: Instant) {
        let next =
            (from..self.chain.len()).find(|&i| self.chain[i].distance() <= self.profile.cargo_most);
        match next {
            Some(leg) => self.stage = Stage::ChainRoads { leg, outward: None },
            None => self.next_leg(now),
        }
    }

    /// The pathfinder's answer for a chain's later leg: on to the next, or
    /// the chain given up before any of it is built, that leg left out of
    /// its chains a long while (so is every chain that needs it).
    fn on_chain_road(&mut self, route: &AiRoute, leg: usize, outward: Option<u32>, now: Instant) {
        if route.connected && route.edges > 0 {
            if let Some(first) = outward {
                self.check_truck_access(Some(leg), [first, route.length], now);
            } else {
                self.stage = Stage::ChainRoads {
                    leg,
                    outward: Some(route.length),
                };
            }
            return;
        }
        if let Some(l) = self.chain.get(leg) {
            let route = destination_key(route_key(l.from.pos, l.cargo.as_str()), &l.to);
            self.blocked_roads.push((route, Self::road_retry(now)));
            self.say(format!(
                "found no road for its chain's {} from {}; built none of it",
                cargo_name(l.cargo.as_str()),
                l.from.name.as_str()
            ));
        }
        self.chain.clear();
        self.stage = Stage::Survey;
    }

    /// Starts its chain's next leg: by train where it is far enough and its
    /// money allows, else by truck within its reach, else the chain goes no
    /// further.
    fn next_leg(&mut self, now: Instant) {
        let Some(leg) = self.chain.pop_front() else {
            self.rest(now);
            return;
        };
        let distance = leg.distance();
        let key = route_key(leg.from.pos, leg.cargo.as_str());
        if distance >= train::RAIL_FROM
            && !self.no_rail.contains(&key)
            && self.start_rail(leg.clone(), leg.rail_ceiling())
        {
            self.leg_now = Some(leg);
            return;
        }
        if distance <= self.profile.cargo_most {
            let available = leg
                .from
                .outputs
                .iter()
                .find(|o| o.cargo == leg.cargo)
                .map_or(0, |o| unshipped(&leg.from, o));
            self.best_truck = None;
            self.routes = vec![TruckRoute {
                leg,
                available,
                worth: 0.0,
            }];
            self.stage = Stage::Route { outward: None };
            return;
        }
        self.say("its chain's next leg is too far for trucks; gave up on the rest".into());
        self.chain.clear();
        self.rest(now);
    }

    fn start(&mut self, serves: Serves, centres: Vec<Pos>) {
        let fleet = usize::from(self.profile.buses_first);
        self.project = Some(Project {
            feeder: None,
            truck: None,
            road_model: None,
            new_claims: Vec::new(),
            trucks: Vec::new(),
            station_pending: None,
            depot_limit: None,
            quote_rng: None,
            shared_garage: None,
            site_too_dear: false,
            fleet,
            round: 0.0,
            serves,
            centres,
            previous_lines: self
                .company
                .as_ref()
                .map(|c| c.lines.iter().map(|l| l.id).collect())
                .unwrap_or_default(),
            previous_stations: self
                .company
                .as_ref()
                .map(|c| c.stations.iter().map(|s| s.id).collect())
                .unwrap_or_default(),
            sites: Vec::new(),
            site_at: Vec::new(),
            streets: Vec::new(),
            stops: Vec::new(),
            depot: None,
            depot_tries: Vec::new(),
            depot_priced: Vec::new(),
            depot_reads: 0,
            station_tries: Vec::new(),
            station_priced: Vec::new(),
            line: None,
        });
        self.stage = Stage::Streets;
    }

    /// Two large towns a passenger train may join: each of at least
    /// [`PASSENGER_TOWN`] buildings, [`PASSENGER_FROM`] to [`PASSENGER_MOST`]
    /// apart, the pair joined by none of its trains yet nor given up on
    /// ([`train::passenger_key`]); the most people for the fewest kilometres
    /// first, among its difficulty's picks.
    fn passenger_choices<'a>(&self, towns: &'a [AiTown]) -> Vec<(f64, &'a AiTown, &'a AiTown)> {
        let taken = |a: &AiTown, b: &AiTown| {
            let k = train::passenger_key(a.id, b.id);
            self.memo.served.contains(&k)
                || self.memo.given_up.contains(&k)
                || self.given_up.iter().any(|(id, _)| *id == k)
        };
        let big: Vec<&AiTown> = towns
            .iter()
            .filter(|t| t.buildings >= PASSENGER_TOWN && !t.centres.is_empty())
            .take(self.profile.towns_weighed)
            .collect();
        // Where the game says who travels where, a railway is for two
        // towns whose people's fares would carry one.
        let counted = towns.iter().any(|t| !t.travel.is_empty());
        // Keep only the best few indices. A large map can have thousands
        // of eligible pairs, each town carrying its own destination lists.
        let mut pairs: Vec<(f64, &AiTown, &AiTown)> = Vec::new();
        let routes = if counted {
            network::journeys(big.iter().copied())
        } else {
            (0..big.len())
                .flat_map(|i| (i + 1..big.len()).map(move |j| (i, j)))
                .collect()
        };
        for (i, j) in routes {
            let (a, b) = (big[i], big[j]);
            let d = P::of(a.centres[0]).flat_distance(P::of(b.centres[0]));
            if !(PASSENGER_FROM..=PASSENGER_MOST).contains(&d) || taken(a, b) {
                continue;
            }
            let fares = passenger_fares(a, b, d);
            if counted && fares < TRAIN_FARES_LEAST {
                continue;
            }
            // Leave an opening bus time to find its customers. A
            // parallel railway must be supported by measured unmet
            // demand after passengers have started riding.
            if self.memo.served.contains(&bus_pair_key(a.id, b.id))
                && !a.travel.iter().any(|t| t.to == b.id && t.riding > 0)
                && !b.travel.iter().any(|t| t.to == a.id && t.riding > 0)
            {
                continue;
            }
            // Another company's line joins them already: its riders
            // are taken (the AI's train beside the fixture player's
            // between the same towns carried no one, 2026-10-31).
            if rival_lines(a, b) > 0 {
                continue;
            }
            let people = f64::from(a.buildings.min(b.buildings));
            let score = if counted {
                fares
            } else {
                people / (1.0 + d / 1_000.0)
            };
            let at = pairs.partition_point(|(value, ..)| *value >= score);
            if at < self.profile.pick_among {
                pairs.insert(at, (score, a, b));
                pairs.truncate(self.profile.pick_among);
            }
        }
        pairs
    }

    fn passenger_pair(&mut self, towns: &[AiTown]) -> Option<(AiTown, AiTown)> {
        let pairs = self.passenger_choices(towns);
        let among = pairs.len();
        if among == 0 {
            return None;
        }
        #[allow(clippy::cast_possible_truncation)]
        let pick = (self.random() % among as u64) as usize;
        let (_, a, b) = pairs[pick];
        Some((a.clone(), b.clone()))
    }

    /// Compete only for observed excess demand on an operating corridor.
    /// A new rival with no recorded traffic gets time to fill its service.
    fn bus_market(&self, a: &AiTown, b: &AiTown, towns: usize, connection: BusConnection) -> f64 {
        let (out, back) = (between(a, b), between(b, a));
        let unmet = out.saturating_add(back);
        match rival_lines(a, b) {
            0 => return f64::from(unmet),
            1 => {}
            // An apparent gap with two operators already sharing a
            // corridor is a poor bet for the third one's capital.
            _ => return 0.0,
        }
        let riding = |x: &AiTown, y: &AiTown| {
            x.travel
                .iter()
                .find(|t| t.to == y.id)
                .map_or(0, |t| t.riding)
        };
        let (there, home) = (riding(a, b), riding(b, a));
        let served = there.saturating_add(home);
        let smaller_gap =
            connection != BusConnection::None && self.profile.difficulty == AiDifficulty::Hard;
        if served == 0 || unmet <= served.saturating_mul(2) || (unmet < RIVAL_GAP && !smaller_gap) {
            return 0.0;
        }
        // A visible, busy corridor with substantial unmet demand.
        // These shares are forecasts. Keep the fraction until
        // after pricing. Rounding down one half here can make a
        // faster bus appear unable to pay for the garage.
        let unmet = f64::from(unmet);
        match self.profile.difficulty {
            // Easy normally joins a competitor only at its own
            // interchange. On a two-town start, require enough of
            // the remaining market to fill a bus in each direction.
            AiDifficulty::Easy => {
                let weaker = out.min(back);
                if weaker == 0 {
                    return 0.0;
                }
                // The first return fare may arrive too late to
                // keep a second branch affordable. An exposed
                // opening can act on one paid direction at a
                // well-connected town, but only if half the
                // remaining demand fills a bus each way.
                if there.min(home) == 0 {
                    let rides = econ::passenger_rides(f64::from(weaker) * 0.5, BUS_SHARE);
                    if connection != BusConnection::ExposedOpening
                        || !(well_connected(a) || well_connected(b))
                        || self.seen_bus.is_none_or(|bus| rides < bus.capacity)
                    {
                        return 0.0;
                    }
                }
                // If the opening service is exposed, Easy can split
                // the remaining market with one operator on a
                // different link from the same stop.
                // Keep the full gap and the usual bus share. Never
                // credit through fares or the rival's passengers.
                if connection == BusConnection::ExposedOpening {
                    return unmet * 0.5;
                }
                if connection == BusConnection::None {
                    let room = econ::passenger_rides(f64::from(out.min(back)) / 3.0, BUS_SHARE);
                    if towns != 2
                        || !self.competing
                        || self.bus_models.is_empty()
                        || self.seen_bus.is_none_or(|bus| room < bus.capacity)
                        || !self.company.as_ref().is_some_and(|c| {
                            network::has_prices(c)
                                && c.lines.is_empty()
                                && c.vehicles.is_empty()
                                && c.depots.is_empty()
                                && c.stations.is_empty()
                        })
                    {
                        return 0.0;
                    }
                }
                unmet / 3.0
            }
            AiDifficulty::Normal => unmet / 3.0,
            AiDifficulty::Hard => unmet * 0.5,
        }
    }

    /// Whether it has a road depot by `at`, joined to the street: a line
    /// there needs none built.
    fn road_depot_by(&self, at: Pos) -> bool {
        self.road_depot_within(at, DEPOT_REACH)
    }

    fn road_depot_within(&self, at: Pos, reach: f64) -> bool {
        self.company.as_ref().is_some_and(|c| {
            c.depots.iter().any(|d| {
                d.connected
                    && d.file.as_str() == place::ROAD_DEPOT
                    && P::of(d.at).flat_distance(P::of(at)) <= reach
            })
        })
    }

    /// The bank starts collecting before the first receipt. If there
    /// was no viable passenger opening, use this same report of unmet
    /// orders to look for a supplier before waiting another quarter.
    fn try_opening_freight(&mut self, towns: Vec<AiTown>, now: Instant) {
        if matches!(self.stage, Stage::Survey)
            && self.carries_cargo
            && !self.feeding
            && self.seen_truck.is_some()
            && self.spendable() >= TRUCK_LINE_MONEY
            && self
                .company
                .as_ref()
                .is_some_and(|c| c.lines.is_empty() && c.depots.is_empty() && !c.owed.is_empty())
            && towns
                .iter()
                .any(|t| t.needs.iter().any(|n| n.limit > n.supply))
        {
            self.needing = towns;
            self.stage = Stage::SurveyIndustries {
                checked_passengers: true,
            };
        } else {
            self.rest(now);
        }
    }

    fn on_towns(&mut self, mut towns: Vec<AiTown>, now: Instant) {
        self.given_up
            .retain(|(_, until)| until.at(self.speed) > now);
        // A new project from a look at the world: no chain's.
        self.chain_group = None;
        // A passenger train between two large towns, its money and
        // difficulty allowing, in turn with buses, where both its stations
        // find places reaching people enough on foot ([`rail::WALK`],
        // [`rail::PEOPLE_LEAST`]), not once its settled lines earn as a
        // cargo railway waits: each AI's first passenger train lost 0.65 to
        // 0.86 million in its first eight months in every long run (runs 46
        // to 50), its stations at the towns' edges reaching 4 to 27 people,
        // and run 57's, one station reaching none, lost 0.82 million.
        if self.profile.passenger_trains
            && !matches!(self.stage, Stage::CompareOpening(_))
            && !self.feeding
            && self.spendable() >= train::RAIL_MONEY
            && (towns.iter().any(|t| !t.travel.is_empty()) || self.random().is_multiple_of(2))
            && let Some((a, b)) = self.passenger_pair(&towns)
            && self.start_passenger_rail(&a, &b)
        {
            return;
        }
        // A missing model year still allows freight and passenger
        // rail. Never build bus stops or a garage against a placeholder
        // price. The next year's catalogue can reopen this search.
        if self.bus_models.is_empty() {
            self.try_opening_freight(towns, now);
            return;
        }
        // A passenger-first company can tie up its only loan
        // in a thin service. Compare the public delivery orders
        // before selecting that road, once per opening survey.
        if matches!(self.stage, Stage::Survey)
            && !self.feeding
            && self.carries_cargo
            && self.spendable() >= TRUCK_LINE_MONEY
            && let Some(opening) = self.lone_bus_bid(&towns)
        {
            self.needing = towns;
            self.stage = Stage::CompareOpening(opening);
            return;
        }
        let stops = self.survey_stops();
        if !self.feeding && self.survey_buses(&towns, &stops, now) {
            return;
        }
        // Its bus lines' stops, and its passenger train stations: a town by
        // one wants buses to it, as a player runs buses to a station (the
        // fixture's player's station halts); a station at a town's edge
        // reaches few people on foot.
        let stations = self
            .company
            .as_ref()
            .map_or_else(Vec::new, |c| self.unfed_stations(c, Some(&stops)));
        if !self.feeding && stations.is_empty() && self.district_bus(&towns, &stops) {
            return;
        }
        // Even the opening line has to cover its local bills when
        // both the destinations and facility prices are known.
        let costs = self
            .company
            .as_ref()
            .filter(|c| c.infrastructure.is_some_and(|i| i.maintenance_scale > 0));
        // Closing the last line does not make the buildings free
        // or turn the next depot into a first opening.
        let priced = costs.filter(|c| !c.lines.is_empty() || !c.depots.is_empty());
        // Even when the survey lacks prices, a new garage and loop
        // need time to pay themselves back. Keep the same four-year
        // floor as for an intercity depot on an uncovered loan.
        let local_depot = !self.company.as_ref().is_some_and(|c| {
            self.competing
                && !c.lines.is_empty()
                && c.owed.iter().any(|l| l.months_left <= 48)
                && !money::Books::of(c).covered()
        });
        let on_credit = self.company.as_ref().is_some_and(|c| {
            // Closing a weak line can leave one service to cover
            // the rest of the loan. Retrying the next town with
            // another depot is still a new capital commitment.
            let competing = self.competing
                && self.profile.difficulty != AiDifficulty::Easy
                && !c.lines.is_empty();
            (priced.is_some() || competing) && !c.owed.is_empty() && !money::Books::of(c).covered()
        });
        let urban = priced.filter(|c| {
            self.profile.difficulty != AiDifficulty::Easy
                && c.lines.len() >= PROVEN_LINES
                && towns.iter().any(|t| !t.travel.is_empty())
        });
        let mut candidates: Vec<_> = towns
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                let at = P::of(t.pos);
                let station = stations
                    .iter()
                    .copied()
                    .filter(|(_, p)| p.flat_distance(at) <= FEEDER_REACH)
                    .min_by(|(_, a), (_, b)| a.flat_distance(at).total_cmp(&b.flat_distance(at)));
                if station.is_some() {
                    return (!t.centres.is_empty()).then_some((i, station, None));
                }
                // A sole intercity stop by the garage leaves the other
                // districts untouched. Easy can still put a local bus
                // to work here when other companies took the best links.
                let home = self.road_depot_by(t.pos);
                let mut nearby = stops.iter().filter(|s| s.served() && s.at.flat_distance(at) < 600.0);
                let open = nearby.next().is_none()
                    || (home
                        && self.competing
                        && self.profile.difficulty == AiDifficulty::Easy
                        && nearby.next().is_none());
                // Use the same test as before the loan. A garage
                // bought for freight cannot pay the bills on an
                // impossible shuttle, even with full buses both ways.
                let district = if self.profile.difficulty == AiDifficulty::Easy
                    && let Some(c) = costs
                    && (priced.is_some() || self.can_price_district(c, t))
                {
                    Some(self.easy_district(c, t, home)?)
                } else {
                    None
                };
                (open
                    && t.centres.len() >= 2
                    // A garage beside the first intercity stop is not
                    // a reason to run an extra local loop on credit.
                    && !(on_credit && self.profile.difficulty == AiDifficulty::Easy)
                    && costs.is_none_or(|c| self.local_possible(c, t, home))
                    && (home || (local_depot && !on_credit && urban.is_none_or(|c| self.local_depot_pays(c, t))))
                    && !self.memo.served.contains(&t.id.0)
                    && !self.given_up.iter().any(|(id, _)| *id == t.id.0))
                .then_some((i, None, district))
            })
            .collect();
        // A town by its own station first; then the most people for each
        // stop other companies already run there: a town they serve leaves
        // a new line few riders (the fixture's player's lines took the AI's
        // in the same towns, 2026-10-31).
        let share = |t: &AiTown| f64::from(t.buildings) / (1.0 + f64::from(t.rivals));
        candidates.sort_by(|(a, x, _), (b, y, _)| {
            y.is_some()
                .cmp(&x.is_some())
                .then_with(|| share(&towns[*b]).total_cmp(&share(&towns[*a])))
        });
        candidates.truncate(self.profile.towns_weighed);
        // Looking for buses to its station: none of the towns by its
        // stations takes a line now, and those stations are left a while.
        if std::mem::take(&mut self.feeding)
            && candidates.first().is_none_or(|(_, s, _)| s.is_none())
        {
            let until = now + GIVE_UP_FOR;
            self.unfed_left
                .extend(stations.iter().map(|(_, s)| (*s, until)));
            self.say("found no town by its stations to run buses to them".into());
            self.rest(now);
            return;
        }
        if candidates.is_empty() {
            self.say("found no town to serve".into());
            self.try_opening_freight(towns, now);
            return;
        }
        // A town by its own station is taken first, whatever its luck.
        let among = if candidates[0].1.is_some() {
            1
        } else {
            self.profile.pick_among.min(candidates.len()).max(1)
        };
        #[allow(clippy::cast_possible_truncation)]
        let pick = (self.random() % among as u64) as usize;
        let (i, station, district) = candidates.swap_remove(pick);
        let town = towns.swap_remove(i);
        // Its money must stretch to the line: its stops, a depot where it
        // has none by, and its first bus. Runs 72 and 73 each opened a
        // town's line its stops and depot left no bus for.
        let bus = self.seen_bus.unwrap_or(BUS_RECKONED).price;
        let stops =
            (town.centres.len() + usize::from(station.is_some())).min(self.profile.stops_most);
        let Some(company) = self.company.as_ref() else {
            return;
        };
        let garage = !self.road_depot_by(town.pos);
        let works = network::Works::road(company, u32::try_from(stops).unwrap_or(3), garage);
        let orders = stops + 1 + usize::from(garage);
        let cash = self.local_budget(orders);
        #[allow(clippy::cast_precision_loss)]
        if (cash as f64) < bus + works.capital {
            self.say("waits for money".into());
            self.rest(now);
            return;
        }
        // By its station, the station's street first: riders off its trains
        // walk to the bus there.
        let centres = if let Some(to) = district {
            vec![town.centres[0], to]
        } else {
            station
                .map(|(_, s)| s.pos())
                .into_iter()
                .chain(town.centres.iter().copied())
                .take(self.profile.stops_most)
                .collect()
        };
        if station.is_some() {
            self.say(format!(
                "plans buses to its station in {}",
                town.name.as_str()
            ));
        }
        let serves = Serves::Town(town);
        self.say(format!("plans {}", serves.describe()));
        self.start(serves, centres);
        if let Some(project) = self.project.as_mut() {
            project.feeder = station.map(|(id, _)| id);
        }
    }

    fn on_streets(&mut self, streets: Vec<AiStreet>, now: Instant) {
        let Some(project) = self.project.as_mut() else {
            return;
        };
        let Some(centre) = project.centres.first().copied() else {
            return;
        };
        let centre = P::of(centre);
        let (_, reach) = project.serves.search();
        let reach = if project.feeder.is_some() && project.sites.is_empty() {
            Some(crate::rail::WALK)
        } else {
            reach
        };
        let candidates = project.stop_sites(streets, centre, reach, self.profile.difficulty);
        project.sites.push(candidates);
        project.site_at.push(centre.pos());
        project.centres.remove(0);
        if project.centres.is_empty() {
            // On to its first stop not had yet: a cargo's first is its
            // industry's own station.
            let next = project.stops.len();
            self.next_stop(next, now);
        } else {
            self.stage = Stage::Streets;
        }
    }

    /// On to stop number `site`, or to the depot once every centre has one
    /// (or has none to have).
    fn next_stop(&mut self, mut site: usize, now: Instant) {
        let per_town = self.bus_districts();
        let options = if self
            .project
            .as_ref()
            .is_some_and(|p| p.serves.cargo().is_none())
        {
            self.survey_stops()
        } else {
            Vec::new()
        };
        let Some(project) = self.project.as_mut() else {
            return;
        };
        let reuse = project.serves.search().1.unwrap_or(STOP_REUSE);
        // An exploratory intercity line has one stop at each end.
        let per_town = if project.site_at.len() == 2 {
            1
        } else {
            per_town
        };
        if site == 0 && !project.can_connect(&options, per_town) {
            self.say("no pair of reachable stops for the planned bus line".into());
            self.give_up_project(now);
            return;
        }
        if site == 0 && project.depot_limit.is_some() && project.depot_reads == 0 {
            self.stage = Stage::DepotStreets;
            return;
        }
        // A cargo's stop in the town is a truck station of its own: cargo
        // stations unload cargo, as players' do.
        if site < project.sites.len() && project.serves.cargo().is_some() {
            let streets = project.sites.get(site).map_or(0, Vec::len);
            project.station_tries = (0..streets).flat_map(|i| [(i, 1.0), (i, -1.0)]).collect();
            project.station_priced.clear();
            self.stage = Stage::StationVerdict { site };
            return;
        }
        while site < project.sites.len() {
            // An occupied kerb may already have the exact stop we want.
            // Look for a transfer before asking for empty building sites.
            let centre = project.site_at.get(site).map(|c| P::of(*c));
            let reach = if project.feeder.is_some() && site == 0 {
                crate::rail::WALK
            } else {
                reuse
            };
            let taken = centre.and_then(|centre| {
                options
                    .iter()
                    .filter(|s| {
                        (s.transfer || s.unused)
                            && s.at.flat_distance(centre) <= reach
                            && project.stops.iter().all(|(p, id)| {
                                *id != Some(s.id) && p.flat_distance(s.at) >= STOP_SPACING
                            })
                    })
                    .min_by(|a, b| {
                        b.transfer.cmp(&a.transfer).then_with(|| {
                            a.at.flat_distance(centre)
                                .total_cmp(&b.at.flat_distance(centre))
                        })
                    })
            });
            let Some(stop) = taken else {
                if project.sites[site].is_empty() {
                    site += 1;
                    continue;
                }
                self.stage = Stage::StopVerdict { site, choice: 0 };
                return;
            };
            project.stops.push((stop.at, Some(stop.id)));
            let described = project.serves.describe();
            if stop.transfer {
                self.said.push(format!(
                    "connects {described} to its existing bus stop for transfers"
                ));
            } else {
                self.said
                    .push(format!("takes up a stop of its own for {described}"));
            }
            site += 1;
        }
        let Some(project) = self.project.as_ref() else {
            return;
        };
        if project.feeder.is_some()
            && project.site_at.first().is_none_or(|s| {
                !project.stops.iter().any(|(at, id)| {
                    id.is_some() && at.flat_distance(P::of(*s)) <= crate::rail::WALK
                })
            })
        {
            self.say("no bus stop within walking distance of its passenger station".into());
            self.give_up_project(now);
            return;
        }
        // Two stops in one town do not make an intercity line.
        if let Serves::Towns(pair) = &project.serves {
            let reaches = |t: &AiTown| {
                project.stops.iter().any(|(at, id)| {
                    id.is_some()
                        && t.centres.iter().any(|c| {
                            at.flat_distance(P::of(*c)) <= f64::from(STOP_SEARCH) + STOP_REUSE
                        })
                })
            };
            if !reaches(&pair.0) || !reaches(&pair.1) {
                self.say("missing a stop in one of the towns".into());
                self.give_up_project(now);
                return;
            }
        }
        let stops = project.stops.iter().filter(|(_, s)| s.is_some()).count();
        if stops < 2 {
            self.say("found no two places to stop buses".into());
            self.give_up_project(now);
            return;
        }
        self.plan_depot(now);
    }

    fn plan_depot(&mut self, now: Instant) {
        let Some(project) = self.project.as_mut() else {
            return;
        };
        // Through services and trucks have already checked a specific
        // garage or priced a new one. Do not select an untested garage
        // after a failed approach or if that building disappeared.
        let joined = self.company.as_ref().and_then(|c| {
            if let Some(depot) = &project.depot {
                return c
                    .depots
                    .iter()
                    .find(|d| *d == depot && d.connected && d.file.as_str() == place::ROAD_DEPOT);
            }
            if !matches!(project.serves, Serves::Town(_)) {
                return None;
            }
            let (i, _) = network::garage(c, project.serves.pos(), None, DEPOT_REACH, None)?;
            c.depots.get(i)
        });
        if let Some(depot) = joined {
            project.depot = Some(depot.clone());
            if !self.fund_trucks(TruckWorks::Quoted(0), now) {
                return;
            }
            self.stage = Stage::Opening;
            return;
        }
        if project.depot.is_some() {
            self.say("the checked dispatch depot is no longer available".into());
            self.give_up_project(now);
            return;
        }
        project.site_too_dear = false;
        project.depot_tries.clear();
        project.depot_priced.clear();
        project.depot_reads = 0;
        self.stage = Stage::DepotStreets;
    }

    /// Where it reads the streets for its depot: around a town, out to its
    /// districts' streets; around the industry a truck line loads at, which
    /// its trucks leave the depot for. A depot by the district a cargo goes
    /// to stood among its houses, dear (run 33).
    fn depot_search(&self) -> Option<(Pos, u32)> {
        let project = self.project.as_ref()?;
        let at = project.serves.pos();
        if project.serves.cargo().is_some() {
            return Some((at, DEPOT_SEARCH_CARGO));
        }
        let far = project
            .site_at
            .iter()
            .map(|c| P::of(*c).flat_distance(P::of(at)))
            .fold(0.0, f64::max);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let radius = (far as u32 + STOP_SEARCH).clamp(STOP_SEARCH, DEPOT_SEARCH);
        Some((at, radius))
    }

    /// The streets read afresh: the placements to price, by streets the
    /// town's (D21: a split of a company's the room refuses), empty and long
    /// enough, away from the line's stops; a town's away from its middle,
    /// where there is room, a cargo's nearest its industry.
    fn depot_streets(&mut self, streets: Vec<AiStreet>) {
        // Its own order to price them in: two AIs in one town read the
        // same streets at once, and one's depot split the street the other
        // chose (runs 29 to 37).
        let mut rng = self.depot_random() | 1;
        let Some(project) = self.project.as_mut() else {
            return;
        };
        project.depot_reads += 1;
        project.streets = streets;
        let mut stops: Vec<P> = project.stops.iter().map(|(p, _)| *p).collect();
        if project.depot_limit.is_some() && stops.is_empty() {
            stops.extend(
                project
                    .sites
                    .iter()
                    .filter_map(|s| s.first().map(place::middle)),
            );
        }
        let mut order: Vec<usize> = (0..project.streets.len())
            .filter(|&i| freight::depot_street(&project.streets[i]))
            .filter(|&i| {
                let m = place::middle(&project.streets[i]);
                stops.iter().all(|s| s.flat_distance(m) > 60.0)
            })
            .collect();
        let centre = P::of(project.serves.pos());
        let from = |i: usize| place::middle(&project.streets[i]).flat_distance(centre);
        if project.serves.cargo().is_some() {
            order.sort_by(|&a, &b| from(a).total_cmp(&from(b)));
        } else {
            order.sort_by(|&a, &b| from(b).total_cmp(&from(a)));
        }
        let short_dispatch = stops
            .first()
            .filter(|_| project.shared_garage.is_some())
            .and_then(|&first| {
                let from_stop = |i: usize| place::middle(&project.streets[i]).flat_distance(first);
                order
                    .iter()
                    .copied()
                    .min_by(|&a, &b| from_stop(a).total_cmp(&from_stop(b)))
            });
        let mut tries: Vec<(usize, f64)> = order
            .into_iter()
            .filter(|&i| Some(i) != short_dispatch)
            .take(DEPOT_STREETS - usize::from(short_dispatch.is_some()))
            .flat_map(|i| [(i, 1.0), (i, -1.0)])
            .collect();
        for k in (1..tries.len()).rev() {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            #[allow(clippy::cast_possible_truncation)]
            tries.swap(k, (rng % (k as u64 + 1)) as usize);
        }
        // The cheapest road is often on the edge of town. Also price
        // a short dispatch if possible, with the same verdict budget.
        // Leave the order of the other sites different for each seat.
        if let Some(index) = short_dispatch {
            tries.splice(0..0, [(index, 1.0), (index, -1.0)]);
        }
        // A standard quote can end the search after two sites.
        // Include one street near the supplier without spending
        // another verdict. Keep the choice of side and the rest of
        // the search in the driver's own order.
        if project.truck.is_some()
            && let Some((best, _)) = tries
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| from(a.0).total_cmp(&from(b.0)))
        {
            tries.swap(0, best);
        }
        project.depot_tries = tries;
        project.depot_priced.clear();
        self.stage = Stage::DepotVerdict;
    }

    /// Price a smaller usable opening fleet too. Production-chain
    /// feeders share the outlet's income, but still have to be affordable.
    #[allow(clippy::cast_precision_loss)]
    fn fund_trucks(&mut self, construction: TruckWorks, now: Instant) -> bool {
        let Some(project) = &self.project else {
            return false;
        };
        let Some(q) = project.truck else { return true };
        let chain = self.chain_group.is_some() || !self.chain.is_empty();
        let Some(budget) = network::Budget::new(self) else {
            return false;
        };
        let terminal = matches!(
            &project.serves,
            Serves::Cargo {
                to: Taker::Town { .. },
                ..
            }
        ) && (project.station_pending.is_some() || project.stops.len() < 2);
        let mut works =
            network::Works::freight(self.company.as_deref(), terminal, project.depot.is_none());
        works.capital = match construction {
            TruckWorks::AtLeast(cost) | TruckWorks::Quoted(cost) => cost as f64,
        };
        let check = if chain && terminal && matches!(construction, TruckWorks::Quoted(_)) {
            self.chain_check(project)
        } else {
            None
        };
        let mut viable = false;
        let mut lost_margin = false;
        // Price the entire job together. A fleet with a better
        // return on paper can be out of reach once we know the
        // price of both buildings. After buying the station only
        // reduce the order, never spend the savings a second time.
        let mut best = None;
        let mut worth = f64::NEG_INFINITY;
        let booked = project.road_model.as_ref();
        let limit = booked.map_or_else(
            || self.opening_limit(),
            |_| u32::try_from(project.fleet).unwrap_or(1),
        );
        for model in booked.map_or(&project.trucks[..], std::slice::from_ref) {
            let quote = TruckQuote {
                truck: road_runs(model),
                ..q
            };
            let round = quote.road.round(quote.truck);
            let mut last_fleet = None;
            for n in (1..=limit).rev() {
                let estimate = if chain {
                    quote.chain_service(n, works.capital)
                } else {
                    quote.service(works, n)
                };
                let Some(estimate) = estimate else { continue };
                // Available tonnage can limit the fleet well below
                // the cap. Only price each distinct order once.
                if last_fleet == Some(estimate.vehicles) {
                    continue;
                }
                last_fleet = Some(estimate.vehicles);
                viable = true;
                // The outlet and all of its suppliers face a joint
                // forecast. A standalone route must carry its own
                // buildings and fleet through every remaining payment.
                if !chain && !budget.pays_in_time(estimate, quote.first_delivery()) {
                    continue;
                }
                if budget.funds_trucks(estimate, quote, project.station_pending.is_some()) {
                    let score = if let Some(plan) = &check {
                        let Some(value) = plan.worth(quote, estimate, works, &budget) else {
                            lost_margin = true;
                            continue;
                        };
                        value
                    } else {
                        estimate.worth()
                    };
                    if score > worth {
                        worth = score;
                        best = Some((model, quote, round, estimate.vehicles));
                    }
                    break;
                }
            }
        }
        if let Some((model, quote, round, vehicles)) = best {
            if matches!(construction, TruckWorks::AtLeast(_)) {
                return true;
            }
            let model = model.clone();
            if let Some(p) = self.project.as_mut() {
                p.truck = Some(quote);
                p.round = round;
                p.fleet = vehicles as usize;
                p.road_model = Some(model);
                p.trucks.clear();
            }
            return true;
        }
        if lost_margin
            && self.profile.difficulty != AiDifficulty::Easy
            && self.chain.len() == 1
            && let Serves::Cargo { to, .. } = &project.serves
        {
            // The delivery can work with another supplier. Exclude
            // just this combination for a quarter and resurvey before
            // buying anything. A different town can still pay for it.
            let outlet = destination_key(project.serves.key(), to);
            let deal = supply_key(outlet, self.chain[0].from.pos);
            self.blocked_roads
                .push((deal, Due::travel(now, econ::YEAR * 0.25, GIVE_UP_FOR)));
            self.say("the factory and its supplier do not cover their costs in time".into());
            self.chain.clear();
            self.project = None;
            self.rest(now);
        } else {
            self.defer_trucks(viable, now);
        }
        false
    }

    fn defer_trucks(&mut self, viable: bool, now: Instant) {
        let chain = self.chain_group.is_some() || !self.chain.is_empty();
        self.say("cannot fund the truck station, depot and a paying fleet together".into());
        if let Some(p) = self.project.take() {
            if let Serves::Cargo { to, .. } = &p.serves
                && (!chain || viable)
            {
                // An expensive terminal need not rule out a cheaper
                // customer for the same producer. When only the cash
                // was short, check the funding again after a quarter.
                let retry = if viable {
                    Due::travel(now, econ::YEAR * 0.25, GIVE_UP_FOR)
                } else {
                    Due::At(now + GIVE_UP_FOR)
                };
                self.blocked_roads
                    .push((destination_key(p.serves.key(), to), retry));
            } else {
                self.given_up
                    .push((p.serves.key(), Due::At(now + GIVE_UP_FOR)));
            }
        }
        self.chain.clear();
        self.rest(now);
    }

    /// Builds the best truck station placement priced for this site, the
    /// cheapest: a station clears the houses in its way, and eight in
    /// Hunstanton's middle cost 580,000 to 2.6 million (2026-10-30).
    fn build_station(&mut self, site: usize, now: Instant) -> Option<Out> {
        let project = self.project.as_ref()?;
        let (best, priced) = project
            .station_priced
            .iter()
            .enumerate()
            .min_by_key(|(_, p)| (p.touches, p.cost))
            .map(|(i, p)| (i, p.clone()))?;
        let count = project.station_priced.len();
        let depot = if project.depot.is_some() {
            0
        } else if let Some(cost) = project
            .depot_priced
            .iter()
            .min_by_key(|p| (p.touches, p.cost))
            .map(|p| p.cost)
        {
            cost
        } else {
            self.project.as_mut()?.station_pending = Some(site);
            // A terminal and one paying truck may already be beyond
            // the budget. Avoid issuing a round of depot verdicts then.
            if self.fund_trucks(TruckWorks::AtLeast(priced.cost), now) {
                self.plan_depot(now);
            }
            return None;
        };
        if !self.fund_trucks(TruckWorks::Quoted(priced.cost.saturating_add(depot)), now) {
            return None;
        }
        let out = self.act(&Action::BuildConstruction(priced.build.clone()), now);
        if out.is_some() {
            if let Some(project) = self.project.as_mut() {
                // A depot quote can arrive before the next order is
                // allowed. Until the station order leaves, it stays first.
                project.station_pending = None;
                project.station_priced.remove(best);
            }
            self.say(format!(
                "builds its truck station for {}, the best of {count} placements priced",
                priced.cost
            ));
            self.stage = Stage::StationBuilt {
                site,
                at: priced.build.transform.origin,
                street: priced.street,
                tries: 0,
            };
        } else {
            self.wake = Some(now + SETTLE);
        }
        out
    }

    /// Each site costs a separate native proposal. Stop at two
    /// unobstructed sites near the open-ground price if the gap is
    /// within two construction units. Keep the full search for
    /// expensive terrain, unknown prices and shared garage budgets.
    fn standard_depot(&self) -> bool {
        let Some(project) = &self.project else {
            return false;
        };
        let Some(info) = self.company.as_ref().and_then(|c| c.infrastructure) else {
            return false;
        };
        let scale = i64::from(info.construction_scale);
        if scale == 0 || project.shared_garage.is_some() {
            return false;
        }
        let mut cheap = i64::MAX;
        let mut next = i64::MAX;
        for quote in &project.depot_priced {
            let cost = quote.cost;
            if quote.touches > 0 || cost <= 0 || cost > 190 * scale {
                continue;
            }
            if cost < cheap {
                next = cheap;
                cheap = cost;
            } else if cost < next {
                next = cost;
            }
        }
        next != i64::MAX && next - cheap <= 2 * scale
    }

    /// Builds the best depot placement priced: clear of what stands, then
    /// the cheapest.
    fn build_depot(&mut self, now: Instant) -> Option<Out> {
        let project = self.project.as_ref()?;
        let (best, priced) = project
            .depot_priced
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                (a.touches, a.cost).cmp(&(b.touches, b.cost)).then_with(|| {
                    if project.shared_garage.is_none() && project.truck.is_none() {
                        return std::cmp::Ordering::Equal;
                    }
                    let target = if project.truck.is_some() {
                        P::of(project.serves.pos())
                    } else {
                        project
                            .stops
                            .first()
                            .map_or_else(|| P::of(project.serves.pos()), |&(p, _)| p)
                    };
                    let distance =
                        |q: &Priced| P::of(q.build.transform.origin).flat_distance(target);
                    distance(a).total_cmp(&distance(b))
                })
            })
            .map(|(i, p)| (i, p.clone()))?;
        if let Some(limit) = project.depot_limit {
            if priced.cost > limit {
                self.say("the garage would cost more than the routes can recover".into());
                self.give_up_project(now);
                return None;
            }
            if project.stops.is_empty() {
                self.next_stop(0, now);
                return None;
            }
        }
        if let Some(site) = project.station_pending {
            return self.build_station(site, now);
        }
        let count = project.depot_priced.len();
        if project.truck.is_none() {
            #[allow(clippy::cast_possible_truncation)]
            let bus = project.road_model.as_ref().map_or_else(
                || self.seen_bus.unwrap_or(BUS_RECKONED).price.ceil() as i64,
                |m| m.price,
            );
            let cash = if matches!(&project.serves, Serves::Town(_)) {
                self.local_budget(2)
            } else {
                self.spendable()
            };
            let available = cash.saturating_sub(priced.cost);
            if available < bus {
                self.say("leaves an expensive depot until it can also afford a bus".into());
                if let Some(p) = self.project.take() {
                    self.given_up
                        .push((p.serves.key(), Due::At(now + GIVE_UP_FOR)));
                }
                self.rest(now);
                return None;
            }
            if let Some(p) = self.project.as_mut() {
                p.fleet = p
                    .fleet
                    .min(usize::try_from(available / bus.max(1)).unwrap_or(1));
            }
        }
        if !self.fund_trucks(TruckWorks::Quoted(priced.cost), now) {
            return None;
        }
        let out = self.act(&Action::BuildConstruction(priced.build.clone()), now);
        if out.is_some() {
            if let Some(project) = self.project.as_mut() {
                project.depot_priced.remove(best);
            }
            self.say(format!(
                "builds its depot for {}, the best of {count} placements priced",
                priced.cost
            ));
            self.stage = Stage::DepotBuilt {
                at: priced.build.transform.origin,
                street: priced.street,
                tries: 0,
            };
        } else {
            self.wake = Some(now + SETTLE);
        }
        out
    }

    fn next_station(&mut self, site: usize) -> Option<tpf3mp_proto::action::ConstructionBuild> {
        let year = self.year();
        #[allow(clippy::cast_possible_wrap)]
        let seed = (self.random() >> 33) as i64;
        let project = self.project.as_mut()?;
        let name = match &project.serves {
            Serves::Cargo { to, .. } => format!("{} Freight", to.name()),
            Serves::Town(town) => format!("{} Freight", town.name.as_str()),
            Serves::Towns(pair) => format!("{} Freight", pair.0.name.as_str()),
        };
        while let Some((index, side)) = project.station_tries.first().copied() {
            if let Some((_, build)) = project
                .sites
                .get(site)
                .and_then(|streets| streets.get(index))
                .and_then(|street| place::truck_station(street, side, year, seed, &name))
            {
                return Some(build);
            }
            project.station_tries.remove(0);
        }
        None
    }

    fn next_depot(&mut self) -> Option<tpf3mp_proto::action::ConstructionBuild> {
        let year = self.year();
        #[allow(clippy::cast_possible_wrap)]
        let seed = (self.depot_random() >> 33) as i64;
        let name = format!("{} Depot", self.name);
        let project = self.project.as_mut()?;
        while let Some((index, side)) = project.depot_tries.first().copied() {
            if let Some((_, build)) = project
                .streets
                .get(index)
                .and_then(|street| place::depot(street, side, year, seed, &name))
            {
                return Some(build);
            }
            project.depot_tries.remove(0);
        }
        None
    }

    fn on_good_verdict(
        &mut self,
        action: &Action,
        verdict: &tpf3mp_bridge::ai::AiVerdict,
        now: Instant,
    ) -> Option<Out> {
        match (self.stage.clone(), action) {
            (Stage::StopVerdict { site, choice }, Action::PlaceStop(stop)) => {
                let at = P::of(stop.at);
                // Not too near a stop of this line it has already.
                let near = self.project.as_ref().is_some_and(|p| {
                    p.stops
                        .iter()
                        .any(|(s, _)| s.flat_distance(at) < STOP_SPACING)
                });
                if near {
                    self.stage = Stage::StopVerdict {
                        site,
                        choice: choice + 1,
                    };
                    self.skip_exhausted_site(site, now);
                    return None;
                }
                let out = self.act(action, now);
                if out.is_some() {
                    if let Some(project) = self.project.as_mut() {
                        project.stops.push((at, None));
                    }
                    self.stage = Stage::StopBuilt {
                        site,
                        choice,
                        tries: 0,
                    };
                } else {
                    self.wake = Some(now + SETTLE);
                }
                out
            }
            // Priced, not yet built ([`Brain::build_station`]).
            (Stage::StationVerdict { .. }, Action::BuildConstruction(build)) => {
                let project = self.project.as_mut()?;
                if !project.station_tries.is_empty() {
                    let (street, _) = project.station_tries.remove(0);
                    project.station_priced.push(Priced {
                        cost: verdict.cost,
                        touches: verdict.collisions,
                        street,
                        build: build.clone(),
                    });
                }
                None
            }
            // Priced, not yet built: the best of several goes up
            // ([`Brain::build_depot`]).
            (Stage::DepotVerdict, Action::BuildConstruction(build)) => {
                let project = self.project.as_mut()?;
                if !project.depot_tries.is_empty() {
                    // There is no construction order at this point.
                    // Continue surveying as soon as one clear site
                    // fits. Discard its quote before the real build.
                    if project.pricing_branch()
                        && verdict.collisions == 0
                        && project
                            .depot_limit
                            .is_some_and(|limit| verdict.cost <= limit)
                    {
                        self.next_stop(0, now);
                        return None;
                    }
                    let (street, _) = project.depot_tries.remove(0);
                    project.depot_priced.push(Priced {
                        cost: verdict.cost,
                        touches: verdict.collisions,
                        street,
                        build: build.clone(),
                    });
                }
                None
            }
            _ => None,
        }
    }

    fn on_bad_verdict(&mut self, why: &str, now: Instant) {
        match self.stage.clone() {
            Stage::StopVerdict { site, choice } => {
                self.stage = Stage::StopVerdict {
                    site,
                    choice: choice + 1,
                };
                self.skip_exhausted_site(site, now);
            }
            Stage::StationVerdict { .. } => {
                self.say(format!("a truck station placement was refused: {why}"));
                if let Some(project) = self.project.as_mut()
                    && !project.station_tries.is_empty()
                {
                    project.station_tries.remove(0);
                }
            }
            Stage::DepotVerdict => {
                self.say(format!("a depot placement was refused: {why}"));
                let Some(project) = self.project.as_mut() else {
                    return;
                };
                // Its street is not as it read it: another's build split it
                // since (both AIs chose the same street in one town, runs 29
                // to 37). Read them again, the placements priced with them.
                if street_changed(why) && project.depot_reads < DEPOT_READS {
                    project.depot_tries.clear();
                    project.depot_priced.clear();
                    self.stage = Stage::DepotStreets;
                } else if !project.depot_tries.is_empty() {
                    project.depot_tries.remove(0);
                }
            }
            _ => {}
        }
    }

    /// Past the last street by a centre: on to the next centre.
    fn skip_exhausted_site(&mut self, site: usize, now: Instant) {
        if let Stage::StopVerdict { choice, .. } = self.stage {
            let exhausted = self
                .project
                .as_ref()
                .is_none_or(|p| p.sites.get(site).is_none_or(|s| choice >= s.len()));
            if exhausted {
                self.next_stop(site + 1, now);
            }
        }
    }

    fn make_line(&mut self, now: Instant) -> Option<Out> {
        let project = self.project.as_ref()?;
        if project.station_pending.is_some()
            || project.stops.len() < 2
            || project.stops.iter().any(|(_, id)| id.is_none())
            || project
                .stops
                .iter()
                .all(|(_, id)| *id == project.stops[0].1)
        {
            self.say("no two distinct confirmed stops to open a line".into());
            self.give_up_project(now);
            return None;
        }
        // What each stop loads, cargo type by cargo type, as a player's
        // line keeps it (one entry for each type, build 40425; the mod fills
        // out the types after the last listed): passengers (type 0) at every
        // stop, as the game's line window loads them at every station that
        // takes them; a cargo's type at its maker's stop only.
        let full = tpf3mp_proto::action::Fraction(1_000_000);
        let rules_at = |stop: usize| -> Option<(Vec<bool>, Vec<tpf3mp_proto::action::Fraction>)> {
            match &project.serves {
                Serves::Town(_) | Serves::Towns(_) => Some((vec![true], vec![full])),
                Serves::Cargo { cargo, from, .. } => {
                    let index = usize::from(from.outputs.iter().find(|o| &o.cargo == cargo)?.index);
                    let mut load = vec![false; index + 1];
                    load[0] = true;
                    load[index] = stop == 0;
                    Some((load, vec![full; index + 1]))
                }
            }
        };
        // A town's stops are two-sided street stops: a group of two
        // stations, one each side, of one terminal each (build 40425); a
        // cargo's are its industry's own station, at its output terminal
        // alone ([`output_terminal`]), and its truck station in the town, of
        // one terminal.
        let terminal_at = |stop: usize| -> Terminal {
            match &project.serves {
                Serves::Cargo { from, .. } if stop == 0 => Terminal {
                    station: 0,
                    terminal: output_terminal(from.terminals),
                },
                _ => Terminal {
                    station: 0,
                    terminal: 0,
                },
            }
        };
        let alternatives = match &project.serves {
            Serves::Town(_) | Serves::Towns(_) => vec![Terminal {
                station: 1,
                terminal: 0,
            }],
            Serves::Cargo { .. } => Vec::new(),
        };
        // A cargo line's stops wait as the game's line window has a road
        // stop's (line_util.tl, makeNewStop; a player's truck line at the
        // fixture's livestock farm keeps these), and give up cargo a change
        // of their rules leaves aboard.
        let cargo = project.serves.cargo().is_some();
        let mut stops: Vec<LineStop> = Vec::new();
        for (i, group) in project.stops.iter().filter_map(|(_, s)| *s).enumerate() {
            let (load, max_load) = rules_at(i)?;
            stops.push(LineStop {
                group,
                terminal: terminal_at(i),
                alternatives: BoundedVec::new(alternatives.clone()).unwrap_or_default(),
                load_mode: LoadMode::LoadIfAvailable,
                min_wait: 0,
                max_wait: ROAD_MAX_WAIT,
                max_extra_wait: ROAD_EXTRA_WAIT,
                rules: StopRules {
                    load: BoundedVec::new(load).ok()?,
                    max_load: BoundedVec::new(max_load).ok()?,
                    force_unload: false,
                    destroy_for_config_change: cargo,
                    destroy_for_refresh: cargo,
                },
                waypoints: BoundedVec::default(),
            });
        }
        let (name, mode) = match &project.serves {
            Serves::Town(town) if project.feeder.is_some() => {
                (format!("{} Station Bus", town.name.as_str()), BUS_MODE)
            }
            Serves::Town(town) => (format!("{} Bus", town.name.as_str()), BUS_MODE),
            Serves::Towns(pair) => (
                format!("{} - {} Bus", pair.0.name.as_str(), pair.1.name.as_str()),
                BUS_MODE,
            ),
            Serves::Cargo { cargo, from, to } => {
                let mut name = format!("{} {}", from.name.as_str(), cargo_name(cargo.as_str()));
                if self.memo.served.contains(&project.serves.key()) {
                    name = format!("{} - {name}", to.name());
                }
                (name, TRUCK_MODE)
            }
        };
        let action = Action::CreateLine(CreateLine {
            name: Text::lossy(&name),
            color: tint(&self.seat),
            line: LineData {
                stops: BoundedVec::new(stops).ok()?,
                modes: BoundedVec::new(vec![mode]).ok()?,
                // Not filtered by hand, as players' truck line at the
                // fixture's livestock farm: the game's line window may set a
                // stop's cargo afresh when a player edits the line.
                custom_filters: false,
                reservation_priority: 0,
            },
        });
        self.stage = Stage::LineMade { tries: 0 };
        let out = self.act(&action, now);
        if out.is_none() {
            // Its hands are busy: the line waits for the next poll.
            self.stage = Stage::Opening;
            self.wake = Some(now + SETTLE);
        }
        out
    }

    fn on_models(&mut self, mut models: Vec<AiModel>, now: Instant) -> Option<Out> {
        if let Stage::Rail(stage) = self.stage.clone() {
            return self.rail_models(stage, models, now);
        }
        if let Stage::Upkeep(stage) = self.stage.clone() {
            return self.upkeep_models(stage, models, now);
        }
        // Zero-capacity engines have already gone to the rail planner.
        // Never let an incomplete road offer set a budget or win a bid.
        models.retain(usable_road);
        if let Stage::StartingTruck {
            orders, railway, ..
        } = &self.stage
        {
            // Price each order with the current bank report,
            // including any change in game speed.
            let trucks = models.iter().map(road_runs).collect();
            self.stage = Stage::StartingTerms(Opening::Delivery {
                trucks,
                orders: Arc::clone(orders),
                railway: *railway,
            });
            return None;
        }
        if matches!(self.stage, Stage::CheckBus(_)) {
            let quote = self.project.as_ref().and_then(|p| p.road_model.as_ref());
            if quote.and_then(|m| matching_offer(&models, m)).is_none() {
                self.say("rechecks the route after its bus offer changed".into());
                // The price changed, not the road. Allow a fresh
                // survey to reuse any finished stops on the next look.
                self.leave_project(now, true);
                return None;
            }
            if let Stage::CheckBus(resume) = std::mem::replace(&mut self.stage, Stage::Look) {
                self.stage = *resume;
            }
            return self.on_company(now);
        }
        if let Stage::ChainModels { leg, road, depot } = self.stage {
            self.price_input(leg, road, depot, models, now);
            return None;
        }
        if matches!(self.stage, Stage::TruckModels) {
            let mut trucks = models;
            if self.chain_group.is_some() || !self.chain.is_empty() {
                let project = self.project.as_ref()?;
                // Keep all compatible outlet bids until the feeds and
                // the town terminal are priced. A town's whole order
                // can be far larger than the inputs can support.
                let quote = project.truck?;
                if self.profile.best_models && self.chain_check(project).is_some() {
                    // A missed delivery target is specific to this
                    // buyer. Reject it before the cash check below.
                    let limit = self.opening_limit();
                    trucks.retain(|m| quote.for_model(m, limit).is_some());
                } else {
                    let ceiling = match &project.serves {
                        Serves::Cargo { from, to, cargo } => chain::ceiling(from, to, cargo),
                        _ => 0,
                    };
                    trucks = self
                        .chain_truck(trucks, quote, ceiling)
                        .map(|(model, _)| model)
                        .into_iter()
                        .collect();
                }
            } else if self.profile.difficulty == AiDifficulty::Easy {
                trucks = self
                    .pick_model(&trucks, None)
                    .cloned()
                    .into_iter()
                    .collect();
            }
            if trucks.is_empty() {
                self.say("no truck available for this cargo".into());
                self.give_up_project(now);
                return None;
            }
            self.project.as_mut()?.trucks = trucks;
            if !self.fund_trucks(TruckWorks::AtLeast(0), now) {
                return None;
            }
            self.stage = Stage::Streets;
            return None;
        }
        // A survey's read of the year's models: what it reckons with.
        if matches!(
            self.stage,
            Stage::StartingPrice | Stage::Survey | Stage::SurveyNeeds
        ) {
            if matches!(self.stage, Stage::StartingPrice) {
                // Offers and the year can change during the lookup.
                self.stage = Stage::Look;
            }
            let trucks = self.seen_bus.is_some();
            if !trucks {
                self.bus_models.clone_from(&models);
            }
            // One low fixed-cost alternative keeps a high-capacity
            // model from screening out small producers. The full
            // compatible catalogue is priced for shortlisted roads.
            let light = (trucks && self.profile.best_models)
                .then(|| {
                    models
                        .iter()
                        .min_by_key(|m| m.price.saturating_add(5_i64.saturating_mul(m.running)))
                        .map(road_runs)
                })
                .flatten();
            let picked = self.pick_model(&models, None);
            let runs = picked.map(road_runs);
            if let Some(runs) = runs {
                self.say(format!(
                    "reckons with a {} of {:.0}, {:.0} km/h, {:.0} to buy and {:.0} a year",
                    if trucks { "truck" } else { "bus" },
                    runs.capacity,
                    runs.speed,
                    runs.price,
                    runs.running
                ));
            } else if trucks {
                self.say("no usable truck for this year's deliveries".into());
            } else {
                self.say("no usable bus for this year's passenger routes".into());
            }
            if trucks {
                self.checked_trucks = true;
                self.seen_truck = runs;
                self.light_truck = light.filter(|m| Some(*m) != runs);
            } else {
                self.seen_bus = Some(runs.unwrap_or(BUS_RECKONED));
                self.bus_life = picked.map_or(0, |m| m.lifespan);
            }
            return None;
        }
        // A new town line's bus is chosen for the riders it is likely to
        // have; one for a line running full, for its seats.
        let topped = self.dispatch_line();
        let cargo = topped
            .is_some_and(|l| self.memo.cargo_lines.iter().any(|(id, _)| *id == l.id.0))
            || self
                .project
                .as_ref()
                .is_some_and(|p| p.serves.cargo().is_some());
        // A line between two towns fills a bus over its length: its seats
        // count, as a full line's.
        let between_towns = self
            .project
            .as_ref()
            .is_some_and(|p| matches!(p.serves, Serves::Towns(_)));
        let seats = (!cargo && !between_towns && !topped.is_some_and(|l| self.full(l)))
            .then_some(TOWN_RIDERS);
        // A generic model can turn a paying route into a loss. Check the
        // latest availability, including for the rest of the quoted fleet.
        let booking = topped.and_then(|l| self.owed.iter().find(|o| o.line == l.id));
        let booked = self
            .project
            .as_ref()
            .and_then(|p| p.road_model.as_ref())
            .or_else(|| booking.map(|o| &o.model))
            .or_else(|| topped.and_then(|l| self.freight.get(&l.id.0)?.model()));
        let honoured = booked
            .and_then(|quote| matching_offer(&models, quote))
            .cloned();
        if booked.is_some() && honoured.is_none() {
            if !cargo {
                // Invalidate the survey too. A withdrawn price must not
                // fund a second project in this same catalogue year.
                self.bus_models.clear();
                self.seen_bus = None;
                self.bus_life = 0;
            }
            if self.topping.is_none() {
                self.say("the opening vehicle offer changed before purchase".into());
                self.stage = Stage::CheckEmpty;
                return None;
            }
            // We cannot buy the quoted capacity at that cost now.
            // Keep the first vehicle in service, release the remaining
            // reservation and let actual queues guide future purchases.
            if let Some(order) = booking {
                let line = order.line;
                self.owed.retain(|o| o.line != line);
                self.say("releases the remaining vehicle order after the offer changed".into());
            }
            self.topping = None;
            self.rest(now);
            return None;
        }
        // Easy can use the shorter reserve for a full bus on a
        // working route. Use today's cheapest bus for that check,
        // even before the first map survey of the year.
        let relief = !cargo && booked.is_none() && topped.is_some();
        let easy = relief && self.profile.difficulty == AiDifficulty::Easy;
        let cheapest = easy.then(|| self.pick_model(&models, seats)).flatten();
        let quote = cheapest.map(road_runs);
        let price = relief && topped.is_some_and(|line| self.price_relief(line, quote));
        let chosen = if price && let (Some(line), Some(c)) = (topped, self.company.as_ref()) {
            self.relief_bus(c, line, &models, &network::Relief::new(self, c))
                .map(|(model, _)| model.clone())
        } else {
            honoured.or_else(|| {
                cheapest
                    .or_else(|| self.pick_model(&models, seats))
                    .cloned()
            })
        };
        if easy {
            self.seen_bus = quote;
            self.bus_life = cheapest.map_or(0, |bus| bus.lifespan);
        }
        if price || easy {
            // Remember prices even when we cannot yet put a bus
            // on the road. No other line needs the same catalogue.
            self.bus_models = models;
            if price && chosen.is_none() {
                self.topping = None;
                self.rest(now);
                return None;
            }
        }
        match chosen {
            Some(model) => {
                self.model = Some(model);
                self.buy(now)
            }
            None => {
                self.say("found no road vehicle to buy this year".into());
                if self.project.is_some() && self.topping.is_none() {
                    self.stage = Stage::CheckEmpty;
                } else {
                    self.give_up_project(now);
                }
                None
            }
        }
    }

    /// Never exchange the first bus or truck for an arbitrary model.
    /// A vehicle could have appeared since the last survey. Require
    /// both directions of the vehicle-to-line relationship to be empty.
    fn empty_opening(&self, company: &Report) -> Option<LineId> {
        let p = self.project.as_ref()?;
        let id = p.line?;
        let line = company.lines.iter().find(|line| line.id == id)?;
        let untouched = !p.previous_lines.contains(&id)
            && line.stops.len() >= 2
            && line
                .stops
                .iter()
                .copied()
                .map(Some)
                .eq(p.stops.iter().map(|(_, s)| *s))
            && line.vehicles.is_empty()
            && company.on(line).next().is_none();
        untouched.then_some(id)
    }

    fn wait_for_receipts(&mut self, now: Instant, until: Instant) {
        self.stage = Stage::OpeningFunds { until };
        self.wake = Some((now + self.profile.think_after(self.speed)).min(until));
    }

    fn cancel_empty(&mut self, company: &Report, now: Instant, short_of_cash: bool) -> Option<Out> {
        use tpf3mp_proto::action::{EditLine, LineChange};
        let candidate = self.empty_opening(company);
        let release = self
            .project
            .as_mut()
            .map(|p| std::mem::take(&mut p.new_claims))
            .unwrap_or_default();
        self.leave_project(now, short_of_cash && candidate.is_some());
        let line = candidate?;
        // A refused deletion must not lead to an unpriced purchase
        // through the next survey's empty-line recovery.
        self.note_depot(line, None);
        self.stage = Stage::Upkeep(upkeep::Upkeep::Deleted {
            line,
            tries: 0,
            release,
        });
        self.act(
            &Action::EditLine(EditLine {
                line,
                change: LineChange::Delete,
            }),
            now,
        )
    }

    /// The road vehicle it buys of `models`: seats and speed for the money,
    /// its running cost counted, at Normal and Hard; the cheapest at Easy.
    /// Seats beyond `seats`, the riders it is likely to carry, count for
    /// nothing: a bus is worth the seats it fills. The AI's largest bus,
    /// three times the price of the fixture player's, ran its town lines a
    /// sixth full and lost money where the player's smaller ones earned
    /// (2026-10-31).
    pub(super) fn pick_model<'a>(
        &self,
        models: &'a [AiModel],
        seats: Option<u32>,
    ) -> Option<&'a AiModel> {
        let usable = models.iter().filter(|m| usable_road(m));
        if self.profile.best_models {
            usable.max_by(|a, b| {
                let worth = |m: &AiModel| {
                    let filled = seats.map_or(m.capacity, |s| m.capacity.min(s));
                    f64::from(filled) * f64::from(m.speed)
                        / (m.price as f64 + 5.0 * m.running as f64)
                };
                worth(a).total_cmp(&worth(b))
            })
        } else {
            usable.min_by_key(|m| m.price)
        }
    }

    /// Buys a bus for the line it fills, when its money allows.
    fn buy(&mut self, now: Instant) -> Option<Out> {
        let model = self.model.clone()?;
        let depot = self.depot_now()?;
        let queue = self.dispatch_line();
        if model.price > self.available(queue.map(|l| (l, road_runs(&model)))) {
            let line = self.line_now();
            if line != self.bus_wait_said {
                self.bus_wait_said = line;
                let kind = if self.cargo_now().is_some() {
                    "truck"
                } else {
                    "bus"
                };
                self.say(format!("waits for money for a {kind}"));
            }
            if self.topping.is_none()
                && self
                    .company
                    .as_ref()
                    .and_then(|c| self.empty_opening(c))
                    .is_some()
            {
                // A late debit is not permission to buy a generic bus
                // next survey or spend a mill's input budget elsewhere.
                // Give it up to six game months at this pace. A new
                // driver without the quote cannot spend against it.
                self.project.as_mut()?.road_model = Some(model);
                let grace =
                    Duration::from_secs_f64(econ::YEAR * 50.0 / f64::from(self.speed.max(100)));
                self.wait_for_receipts(now, now + grace.max(self.profile.action_gap));
                return None;
            }
            for owed in &mut self.owed {
                if Some(owed.line) == line {
                    owed.due = Due::At(now + OWED_RETRY);
                }
            }
            self.project = None;
            self.topping = None;
            self.rest(now);
            return None;
        }
        self.bus_wait_said = None;
        let before: Vec<VehicleId> = self
            .company
            .as_ref()
            .map(|c| c.vehicles.iter().map(|v| v.id).collect())
            .unwrap_or_default();
        let action = Action::BuyVehicle(BuyVehicle {
            depot: ConstructionRef {
                file: depot.file.clone(),
                at: depot.at,
            },
            consist: BoundedVec::new(vec![ConsistPart {
                model: model.model.clone(),
                reversed: false,
                loads: BoundedVec::default(),
                color: tint(&self.seat),
            }])
            .ok()?,
            groups: BoundedVec::new(vec![1]).ok()?,
            multiple_units: BoundedVec::new(vec![Text::lossy("")]).ok()?,
            depot_index: 0,
        });
        self.stage = Stage::Bought { before, tries: 0 };
        let out = self.act(&action, now);
        if out.is_none() {
            self.stage = Stage::Models;
            self.wake = Some(now + SETTLE);
        }
        out
    }

    /// If Easy waits for its usual survey and another order, would
    /// the first passengers still be on the bus? A rival stop at
    /// either end can justify rechecking the other market then, but
    /// only when both towns rule out a local shuttle even with a
    /// garage already paid for.
    fn look_before_fares(&self, c: &AiCompany, a: &AiTown, b: &AiTown, round: f64) -> bool {
        let delay = self.profile.think_after(self.speed) + self.profile.action_gap;
        let elapsed = delay.as_secs_f64() * f64::from(self.speed.max(100)) / 100.0;
        (a.rivals > 0 || b.rivals > 0)
            && round * 0.5 >= elapsed
            && self.seen_bus.is_some()
            && [a, b].into_iter().all(|t| {
                t.local_travel.is_some()
                    && self.can_price_district(c, t)
                    && self.easy_district(c, t, true).is_none()
            })
    }

    /// A bus runs its line: another, or the line is done.
    fn after_bus(&mut self, company: &AiCompany, now: Instant) -> Option<Out> {
        let line = self.line_now()?;
        if let Some(depot) = self.depot_now() {
            self.note_depot(line, Some(depot.at));
        }
        let running = company
            .vehicles
            .iter()
            .filter(|v| v.line == Some(line))
            .count();
        if let Some(p) = &self.project
            && let Some(q) = p.truck
            && let Serves::Cargo {
                cargo,
                to: Taker::Town { town, .. },
                ..
            } = &p.serves
            && let Some(model) = &self.model
            && self.profile.difficulty != AiDifficulty::Easy
        {
            self.freight
                .entry(line.0)
                .or_default()
                .order(town, cargo, model, q);
        }
        let owed = self.owed.iter().position(|o| o.line == line);
        #[allow(clippy::cast_precision_loss)]
        let (fleet, apart) = match (&self.project, owed) {
            (Some(p), _) => (p.fleet, p.round / p.fleet.max(1) as f64),
            (None, Some(i)) => (self.owed[i].fleet, self.owed[i].apart),
            (None, None) => (usize::from(self.profile.buses_first), 0.0),
        };
        if let Some(i) = owed {
            self.owed.remove(i);
        }
        if running < fleet {
            if apart < 1.0 {
                return self.buy(now);
            }
            // The next leaves its share of a round after this one: owed,
            // while it looks to its next line.
            self.owed.push(Owed {
                line,
                fleet,
                apart,
                model: self.model.clone()?,
                due: Due::travel(now, apart, Duration::from_secs(300)),
            });
        }
        let shared = self
            .project
            .as_ref()
            .and_then(|p| p.shared_garage.map(|g| [p.serves.pos(), g.other]));
        let opening = self.profile.difficulty == AiDifficulty::Easy
            && std::mem::take(&mut self.buses.extension);
        let paired = shared.is_some()
            || self.project.as_ref().is_some_and(|p| {
                // A vacant link can disappear during the wait for
                // the first fares. Even Easy looks on its next turn
                // when rival stops already surround the opening.
                matches!(&p.serves, Serves::Towns(pair)
                    if self.profile.difficulty != AiDifficulty::Easy
                        || pair.0.rivals.saturating_add(pair.1.rivals) > 1
                        || opening && self.look_before_fares(company, &pair.0, &pair.1, p.round))
                    && self.competing
                    && company.lines.len() == 1
                    && company.lines[0].stops.len() == 2
                    && company.owed.len() == 1
                    && network::has_prices(company)
                    && self.can_start_two(company, money::Books::of(company))
            });
        if let Some(project) = self.project.take() {
            let vehicles = if project.serves.cargo().is_some() {
                "truck(s)"
            } else {
                "bus(es)"
            };
            self.say(format!(
                "runs {running} {vehicles} on {}{}",
                project.serves.describe(),
                if running < fleet {
                    format!(", {} more to follow", fleet - running)
                } else {
                    String::new()
                }
            ));
        }
        if let Some(reason) = self.topping.take().and_then(|d| d.reason)
            && let Some(l) = company.lines.iter().find(|l| l.id == line)
        {
            self.say(format!("adds a vehicle to {}, {reason}", l.name.as_str()));
        }
        self.rest(now);
        // Recheck the second market on the next turn. Assignment
        // confirmation is not another order and costs no extra turn.
        if paired {
            self.stage = match shared {
                Some(branch) if self.profile.difficulty == AiDifficulty::Easy => {
                    Stage::CheckPartner(branch)
                }
                _ => Stage::Look,
            };
            self.wake = self.acted.map(|t| t + self.profile.action_gap);
        }
        None
    }
}

/// The districts a proposed service would actually visit.
fn districts(town: &AiTown, per_town: usize) -> Vec<Pos> {
    let mut chosen: Vec<Pos> = Vec::new();
    for centre in town.centres.iter() {
        if chosen.len() < per_town
            && chosen
                .iter()
                .all(|c| P::of(*c).flat_distance(P::of(*centre)) >= STOP_SPACING)
        {
            chosen.push(*centre);
        }
    }
    chosen
}

/// Where a bus line between two towns stops: by `per_town` of each one's
/// districts' centres (its houses' first, as [`AiTown::centres`] lists
/// them), no two within [`STOP_SPACING`]; the first town's from its far
/// side towards the second, the second's from its near side on, so a bus
/// runs through each town once a round.
fn pair_centres(a: &AiTown, b: &AiTown, per_town: usize) -> Vec<Pos> {
    let pick = |town: &AiTown, other: &AiTown, towards: bool| {
        let mut chosen = districts(town, per_town);
        let far = |c: &Pos| P::of(*c).flat_distance(P::of(other.pos));
        chosen.sort_by(|x, y| {
            if towards {
                far(y).total_cmp(&far(x))
            } else {
                far(x).total_cmp(&far(y))
            }
        });
        chosen
    };
    let mut centres = pick(a, b, true);
    centres.extend(pick(b, a, false));
    centres
}

/// The terminal of an industry's own station its output is loaded at. Its
/// terminals are alike, each taking cargo and passengers by truck and bus
/// (`industryutil.lua`, `addTerminals`): of two, the second, as players'
/// lines at the fixture's farm and quarry stop; else the first, as theirs
/// at its livestock farm.
fn output_terminal(terminals: u8) -> u16 {
    if terminals == 2 { 1 } else { 0 }
}

/// Whether the game refused a split because the street is not as the AI
/// read it: no edge between its ends any more, or the split's place off it
/// (tpf3mp/apply.lua, the polyline's `Split` vertices).
fn street_changed(why: &str) -> bool {
    why.contains("edge to split at vertex")
        || why.contains("is not on the edge it splits")
        || why.contains("splits the edge at its end")
}

/// Whether a town by its id is one the brain serves, as its memo says.
pub fn serves(memo: &[u8], town: TownId) -> bool {
    Memo::read(memo).is_some_and(|m| m.served.contains(&town.0))
}

#[cfg(test)]
mod timing {
    use super::{Due, Duration, Instant};

    #[test]
    fn only_remaining_travel_changes_pace_and_the_original_cap_still_applies() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut due = Due::travel(start, 600.0, Duration::from_secs(300));
        assert_eq!(due.at(100), at(300));
        due.change_speed(at(20), 100);
        assert_eq!(due.at(400), at(165));
        due.change_speed(at(45), 400);
        assert_eq!(due.at(0), at(300));
        due.change_speed(at(100), 0);
        // 20 seconds at 1x, 25 at 4x and 55 on pause left 480.
        assert_eq!(due.at(1600), at(130));
        due.change_speed(at(120), 1600);
        assert_eq!(due.at(100), at(280));
        due.change_speed(at(150), 100);
        assert_eq!(due.at(0), at(300));
        due.change_speed(at(305), 0);
        assert_eq!(due.at(1600), at(300));

        let mut sent = Due::travel(start, 600.0, Duration::from_secs(300));
        sent.change_speed(at(151), 400);
        assert_eq!(sent.at(0), at(150));
        let mut cash = Due::At(at(60));
        cash.change_speed(at(10), 100);
        assert_eq!(cash.at(1600), at(60));
    }
}
