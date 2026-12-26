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

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tpf3mp_bridge::ai::{
    AiAnswer, AiCompany, AiDepot, AiIndustry, AiLine, AiModel, AiQuestion, AiRoute, AiStreet,
    AiTown,
};
use tpf3mp_proto::{
    AiDifficulty, BoundedVec, IntentRejection, Payload, PlayerId, Text,
    action::{
        Action, AssignLine, BuyVehicle, CompanyOp, ConsistPart, ConstructionRef, CreateLine,
        LineData, LineId, LineStop, LoadMode, LoanOp, Pos, ResName, StationId, StopRules, Terminal,
        Tint, TownId, VehicleId,
    },
};

use crate::{
    chain::{self, Leg, Taker},
    econ, money,
    place::{self, P},
    profile::{Profile, Strategy},
};

#[path = "expansion.rs"]
mod expansion;
pub use expansion::LoopSite;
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
        // The last layout ended with `long`. Postcard encodes struct
        // fields consecutively, so read that suffix when present.
        if let Ok((m, tail)) = postcard::take_from_bytes::<MemoChains>(bytes) {
            let long = if tail.is_empty() {
                Vec::new()
            } else {
                postcard::from_bytes(tail).ok()?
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
                deferred: Vec::new(),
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
        })
    }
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
    /// The game's seconds between two of them.
    apart: f64,
    /// When its next one is due.
    at: Instant,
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

fn between(from: &AiTown, to: &AiTown) -> u32 {
    from.travel
        .iter()
        .find(|t| t.to == to.id)
        .map_or(0, |t| t.people.saturating_sub(t.riding))
}

/// Estimate the unshipped share of this output from the industry's
/// public annual totals. Reuse this for the actual road quote as well.
fn unshipped(from: &AiIndustry, volume: u32) -> u32 {
    let made = from
        .outputs
        .iter()
        .map(|o| u64::from(o.per_year))
        .sum::<u64>();
    let taken = u64::from(from.shipped) * u64::from(volume) / made.max(1);
    volume.saturating_sub(u32::try_from(taken).unwrap_or(u32::MAX))
}

fn passenger_fares(a: &AiTown, b: &AiTown, d: f64) -> f64 {
    f64::from(between(a, b).saturating_add(between(b, a))) * TRAIN_SHARE * econ::LINK_FARE * d
}

/// The key a cargo route goes by: its maker's place and the cargo (one
/// destination for each), with the top bit set, apart from towns' ids.
fn route_key(from: Pos, cargo: &str) -> u32 {
    // FNV-1a: the same in every driver's agent.
    let mut h: u32 = 0x811c_9dc5;
    for byte in from
        .x
        .to_le_bytes()
        .into_iter()
        .chain(from.y.to_le_bytes())
        .chain(cargo.bytes())
    {
        h ^= u32::from(byte);
        h = h.wrapping_mul(0x0100_0193);
    }
    h | 0x8000_0000
}

/// The key a bus line between two towns goes by: the pair of their ids,
/// either way round, with the top bit set, apart from a passenger
/// railway's between them ([`passenger_key`]), which may follow it.
fn bus_pair_key(a: TownId, b: TownId) -> u32 {
    let (low, high) = if a.0 <= b.0 { (a.0, b.0) } else { (b.0, a.0) };
    // FNV-1a: the same in every driver's agent.
    let mut h: u32 = 0x811c_9dc5;
    for byte in low
        .to_le_bytes()
        .into_iter()
        .chain(high.to_le_bytes())
        .chain(*b"buses")
    {
        h ^= u32::from(byte);
        h = h.wrapping_mul(0x0100_0193);
    }
    h | 0x8000_0000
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

#[derive(Debug, Clone, Copy)]
struct TruckQuote {
    units: f64,
    direct: f64,
    road: f64,
    truck: econ::Runs,
}

/// A line it is building.
#[derive(Debug, Clone)]
struct Project {
    feeder: bool,
    truck: Option<TruckQuote>,
    /// A truck station whose construction must wait for the other
    /// end's depot quote. Both prices must leave money for the trucks.
    station_pending: Option<usize>,
    serves: Serves,
    /// Districts' centres still to find a street by, nearest first.
    centres: Vec<Pos>,
    /// The streets found by each centre, best first, and the centre.
    sites: Vec<Vec<AiStreet>>,
    site_at: Vec<Pos>,
    /// Every street seen around the town, for a depot.
    streets: Vec<AiStreet>,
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

/// A depot placement the game would build: its cost, what it touches that
/// stands, its street's index, and the build.
#[derive(Debug, Clone)]
struct Priced {
    cost: i64,
    touches: u16,
    street: usize,
    build: tpf3mp_proto::action::ConstructionBuild,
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
    /// A loan taken: reading until it owes one more.
    Borrowing {
        before: u8,
        tries: u32,
    },
    /// Choosing a town.
    Survey,
    /// Reading what towns need, for a cargo to carry.
    SurveyNeeds,
    /// Choosing a cargo to carry.
    SurveyIndustries,
    TruckModels,
    /// A directional bus path, then the return. No stops placed yet.
    BusRoad {
        outward: Option<u32>,
    },
    /// Asking whether its next pick of cargo route is joined by road.
    Route,
    /// Asking whether its planned chain's later leg `leg`, one trucks must
    /// carry, is joined by road, before any of the chain is built: run 43's
    /// and run 48's meat railways, from a farm that makes meat only of
    /// grain, ran empty when the grain leg found no road after them.
    ChainRoads {
        leg: usize,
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
    /// Reading the bus models of the year.
    Models,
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
    company: Option<AiCompany>,
    project: Option<Project>,
    /// The bus it buys this year, once read.
    model: Option<AiModel>,
    /// The bus and the truck it last chose of a year's models: what it
    /// reckons a line's earnings with ([`econ`]).
    seen_bus: Option<econ::Runs>,
    seen_truck: Option<econ::Runs>,
    /// The line it adds a vehicle to outside a project.
    topping: Option<(LineId, AiDepot)>,
    /// Its new lines' vehicles still to come ([`Owed`]).
    owed: Vec<Owed>,
    /// The line it last said it waits for a vehicle's money for.
    bus_wait_said: Option<LineId>,
    /// When its upkeep last gave each line a vehicle or took one
    /// ([`upkeep::TUNE_LOOKS`]).
    tuned: Vec<(LineId, Instant)>,
    /// Cargo routes still to put to the pathfinder, its pick first.
    routes: Vec<CargoRoute>,
    /// The towns read for a cargo to carry, with what they need.
    needing: Vec<AiTown>,
    /// The rail line it is building.
    rail: Option<train::RailProject>,
    /// The game's track prices over the AI's own ([`crate::costs`]), read
    /// off the verdicts on its track.
    rail_scale: f64,
    /// What the cargo railway it begins now is reckoned to take a year in
    /// fares (0: not reckoned), for [`train`]'s gate.
    rail_fares: f64,
    /// The legs of a production chain still to build, in order; the leg
    /// it is building by train now; legs it tries by truck alone, by their
    /// route keys, their train refused.
    chain: std::collections::VecDeque<Leg>,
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
    carries_cargo: bool,
    /// Towns given up on, until when.
    given_up: Vec<(u32, Instant)>,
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
            seen_truck: None,
            rail_fares: 0.0,
            weighed_said: String::new(),
            topping: None,
            owed: Vec::new(),
            bus_wait_said: None,
            tuned: Vec::new(),
            routes: Vec::new(),
            needing: Vec::new(),
            rail: None,
            rail_scale: 1.0,
            chain: std::collections::VecDeque::new(),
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

    fn random(&mut self) -> u64 {
        // xorshift64: a stream of its own, the same for the same seat.
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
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
        if !self.chain.is_empty() {
            self.say("gave up on the rest of its chain".into());
            self.chain.clear();
        }
        if let Some(project) = self.project.take() {
            let id = project.serves.key();
            self.say(format!("gave up on {}", project.serves.describe()));
            self.given_up.push((id, now + GIVE_UP_FOR));
            if !self.memo.given_up.contains(&id) {
                self.memo.given_up.push(id);
            }
        }
        self.topping = None;
        self.rest(now);
    }

    /// Rests one look ([`Profile::think_after`], at the room's speed); the
    /// look then goes on to whatever it leads to at once.
    fn rest(&mut self, now: Instant) {
        self.stage = Stage::Rest;
        self.wake = Some(now + self.profile.think_after(self.speed));
    }

    /// What it wants now, if anything: one question or one action at a time.
    /// `speed` is the room's, in percent, for how soon it thinks again.
    pub fn poll(&mut self, now: Instant, speed: u16) -> Option<Out> {
        self.speed = speed;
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
            | Stage::Founding { .. }
            | Stage::Borrowing { .. }
            | Stage::StopBuilt { .. }
            | Stage::DepotBuilt { .. }
            | Stage::StationBuilt { .. }
            | Stage::Opening
            | Stage::LineMade { .. }
            | Stage::Bought { .. }
            | Stage::Assigned { .. } => self.ask(AiQuestion::Company, now),
            // Its first survey reads the year's bus and truck first: what a
            // line would earn is reckoned with them ([`econ`]).
            Stage::Survey | Stage::SurveyNeeds if self.seen_bus.is_none() => self.ask(
                AiQuestion::Models {
                    mode: Text::lossy(BUS),
                    cargo: None,
                },
                now,
            ),
            Stage::Survey | Stage::SurveyNeeds
                if self.seen_truck.is_none() && self.carries_cargo =>
            {
                self.ask(
                    AiQuestion::Models {
                        mode: Text::lossy(TRUCK),
                        cargo: None,
                    },
                    now,
                )
            }
            Stage::Survey => self.ask(AiQuestion::Towns, now),
            Stage::SurveyNeeds => self.ask(AiQuestion::Towns, now),
            Stage::SurveyIndustries => self.ask(AiQuestion::Industries, now),
            Stage::TruckModels => self.ask(
                AiQuestion::Models {
                    mode: Text::lossy(TRUCK),
                    cargo: self.project.as_ref()?.serves.cargo().cloned(),
                },
                now,
            ),
            Stage::BusRoad { outward } => {
                let Serves::Towns(pair) = &self.project.as_ref()?.serves else {
                    return None;
                };
                let (from, to) = if outward.is_some() {
                    (pair.1.pos, pair.0.pos)
                } else {
                    (pair.0.pos, pair.1.pos)
                };
                self.ask(AiQuestion::BusRoute { from, to }, now)
            }
            Stage::Route => {
                let route = self.routes.first()?;
                let question = AiQuestion::Route {
                    from: route.from.pos,
                    to: route.to.pos(),
                };
                self.ask(question, now)
            }
            Stage::ChainRoads { leg } => {
                let leg = self.chain.get(leg)?;
                let question = AiQuestion::Route {
                    from: leg.from.pos,
                    to: leg.to.pos(),
                };
                self.ask(question, now)
            }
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
                if priced >= DEPOT_PRICED {
                    return self.build_depot(now);
                }
                match self.next_depot() {
                    Some(build) => self.verdict(&Action::BuildConstruction(build), now),
                    None if priced > 0 => self.build_depot(now),
                    None => {
                        self.say("found no place for a depot".into());
                        self.give_up_project(now);
                        None
                    }
                }
            }
            Stage::Models => {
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
            c.month > 0
                && !c.owed.is_empty()
                && 2 * self.profile.action_gap.as_millis() * u128::from(self.speed.max(100))
                    >= u128::from(c.month) * 100
                && !money::Books::of(c).covered()
        })
    }

    /// In a fast room, prove the first bus earns before committing
    /// further purchases. The normal load checks can still add buses.
    fn opening_bus_limit(&self) -> u32 {
        if self.debt_pressure() {
            1
        } else {
            u32::from(self.profile.buses_most)
        }
    }

    /// Money it may spend now: what it has over its reserve, and over its
    /// loans' next payments ([`money::Books::cushion`]).
    fn spendable(&self) -> i64 {
        let money = self.money();
        let cushion = self.company.as_ref().map_or(0, |c| {
            let books = money::Books::of(c);
            // Keep covering the gap between receipts after construction.
            // A new route or fleet expansion cannot spend that cash.
            let longest = c
                .lines
                .iter()
                .filter(|l| !l.vehicles.is_empty() && self.kind_of(l) == Kind::Rail)
                .map(|l| l.round)
                .max()
                .unwrap_or(0);
            let months = (u64::from(longest) * 1000).div_ceil(u64::from(c.month.max(1))) + 1;
            // Leave up to a year of instalments where a handful of
            // construction orders can consume most of that year.
            let months = if self.debt_pressure() {
                months.max(12)
            } else {
                months
            };
            let debt = c
                .owed
                .iter()
                .map(|l| {
                    let due = months.min(u64::from(l.months_left));
                    l.payment
                        .saturating_mul(i64::try_from(due).unwrap_or(i64::MAX))
                })
                .sum::<i64>();
            books.cushion().max(debt)
        });
        let prudent = self.strategy() == Strategy::Prudent
            && self
                .company
                .as_ref()
                .is_some_and(|c| c.loans > 0 && !c.lines.is_empty());
        let reserve = self.profile.reserve_percent + if prudent { 5 } else { 0 };
        let free = money - (money.max(0) / 100 * reserve).max(cushion);
        // Buying a vehicle for a line, the money laid by for those its new
        // lines still wait for is its to spend; for anything else it is not.
        free - self.committed()
    }

    /// What the vehicles its new lines still wait for cost ([`Owed`]).
    #[allow(clippy::cast_possible_truncation)]
    fn committed(&self) -> i64 {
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
                let cargo = self.memo.cargo_lines.iter().any(|(id, _)| *id == o.line.0);
                let runs = if cargo {
                    self.seen_truck.unwrap_or(TRUCK_RECKONED)
                } else {
                    self.seen_bus.unwrap_or(BUS_RECKONED)
                };
                let buying = usize::from(
                    self.topping
                        .as_ref()
                        .is_some_and(|(line, _)| *line == o.line),
                );
                o.fleet.saturating_sub(has + buying) as i64 * runs.price as i64
            })
            .sum()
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
    fn settled_earning(&self, company: &AiCompany) -> i64 {
        company
            .lines
            .iter()
            .filter(|l| self.settled(company, l))
            .map(|l| l.profit)
            .sum::<i64>()
            / 12
    }

    /// Its lines settled long enough for their money to say something:
    /// every vehicle on them through [`upkeep::SETTLED`] of its life.
    fn settled_lines(&self, company: &AiCompany) -> usize {
        company
            .lines
            .iter()
            .filter(|l| self.settled(company, l))
            .count()
    }

    /// A chain's line settles with its chain ([`Brain::chain_young`]): its
    /// first months' losses, its cargo not yet flowing, say nothing yet, and
    /// run 50's Hard AI held back for its young oil chain's.
    fn settled(&self, company: &AiCompany, line: &AiLine) -> bool {
        let mut on = company
            .vehicles
            .iter()
            .filter(|v| v.line == Some(line.id))
            .peekable();
        on.peek().is_some()
            && on.all(|v| v.worn >= upkeep::SETTLED)
            && !self.chain_young(company, line)
            && Self::seasoned(company, line, ROUNDS_JUDGED)
    }

    /// Whether a line has run long enough for `rounds` of it: its oldest
    /// vehicle's age against the round the game reckons for it
    /// ([`AiLine::round`]); a line of no known round has.
    pub(super) fn seasoned(company: &AiCompany, line: &AiLine, rounds: f64) -> bool {
        let age = company
            .vehicles
            .iter()
            .filter(|v| v.line == Some(line.id))
            .map(|v| v.age)
            .max()
            .unwrap_or(0);
        line.round == 0 || f64::from(age) * econ::YEAR / 12.0 >= rounds * f64::from(line.round)
    }

    /// Keeps a line it opened among the lines of the chain it builds, if it
    /// builds one.
    pub(super) fn chain_line(&mut self, line: u32) {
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
    pub(super) fn chain_young(&self, company: &AiCompany, line: &AiLine) -> bool {
        self.memo
            .chains
            .iter()
            .filter(|group| group.contains(&line.id.0))
            .flat_map(|group| group.iter())
            .filter_map(|id| company.lines.iter().find(|l| l.id.0 == *id))
            .any(|l| {
                !company
                    .vehicles
                    .iter()
                    .any(|v| v.line == Some(l.id) && v.worn >= upkeep::CHAIN_SETTLED)
            })
    }

    /// Whether every line of `line`'s chain, itself included, carries no
    /// one: each through [`upkeep::DEAD_AFTER`] of its life, earning
    /// nothing, nothing aboard or waiting for it. Such a chain waits for
    /// nothing: run 51's fuel railway and the crude oil trucks feeding its
    /// refinery earned nothing for months, the railway losing 495,000, the
    /// chain's year not yet up.
    pub(super) fn chain_dead(&self, company: &AiCompany, line: &AiLine) -> bool {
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
                let oldest = company
                    .vehicles
                    .iter()
                    .filter(|v| v.line == Some(l.id))
                    .map(|v| v.worn)
                    .max();
                oldest.is_some_and(|w| w >= upkeep::DEAD_AFTER)
                    && l.income.is_some_and(|i| i <= 0)
                    && l.load == 0
                    && l.waiting == 0
            })
    }

    /// Where its passenger train stations stand.
    fn passenger_stations(&self, company: &AiCompany) -> Vec<P> {
        company
            .lines
            .iter()
            .filter(|l| {
                self.memo.rail_lines.contains(&l.id.0)
                    && self
                        .memo
                        .cargo_lines
                        .iter()
                        .any(|(id, cargo)| *id == l.id.0 && cargo == train::PASSENGERS)
            })
            .flat_map(|l| l.stops.iter())
            .filter_map(|s| company.stations.iter().find(|st| st.id == *s))
            .map(|s| P::of(s.pos))
            .collect()
    }

    /// Where its bus lines stop: its stations a line of its stops at that
    /// carries no cargo of its memo (a stop a project left behind serves no
    /// one).
    fn bus_stops(&self, company: &AiCompany) -> Vec<P> {
        company
            .stations
            .iter()
            .filter(|s| {
                company
                    .lines
                    .iter()
                    .filter(|l| !self.memo.cargo_lines.iter().any(|(id, _)| *id == l.id.0))
                    .any(|l| l.stops.contains(&s.id))
            })
            .map(|s| P::of(s.pos))
            .collect()
    }

    /// A feeder has to be within walking distance. The much wider
    /// FEEDER_REACH is for choosing a town, not making a transfer.
    fn unfed(&self, company: &AiCompany) -> bool {
        let stops = self.bus_stops(company);
        self.passenger_stations(company).iter().any(|s| {
            !stops
                .iter()
                .any(|b| b.flat_distance(*s) <= crate::rail::WALK)
                && !self
                    .unfed_left
                    .iter()
                    .any(|(p, _)| p.flat_distance(*s) < 1.0)
        })
    }

    /// A line too young for its money to say anything yet: it runs, none
    /// of its vehicles is through [`upkeep::SETTLED`] of its life, and its
    /// last months have made nothing yet. One whose last months paid has
    /// said what it earns: a player who sees a new line pay opens the next,
    /// and a line's year is 24 minutes of play.
    fn young(&self, company: &AiCompany, line: &AiLine) -> bool {
        let mut on = company
            .vehicles
            .iter()
            .filter(|v| v.line == Some(line.id))
            .peekable();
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
    fn kind_pays(&self, company: &AiCompany, kind: Kind) -> bool {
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
        made.len() < kind.judged_by() || made.iter().sum::<i64>() >= 0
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
                self.company = Some(company);
                self.on_company(now)
            }
            (AiQuestion::Towns, AiAnswer::Towns(towns))
                if matches!(self.stage, Stage::SurveyNeeds) =>
            {
                self.needing = towns.into_inner();
                self.stage = Stage::SurveyIndustries;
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
                self.on_streets(streets.into_inner(), now);
                None
            }
            (AiQuestion::Models { .. }, AiAnswer::Models(models)) => {
                self.on_models(models.into_inner(), now)
            }
            (AiQuestion::Industries, AiAnswer::Industries(industries)) => {
                self.on_industries(industries.into_inner(), now);
                None
            }
            (AiQuestion::BusRoute { .. }, AiAnswer::Route(route)) => {
                self.bus_path(&route, now);
                None
            }
            (AiQuestion::Route { .. }, AiAnswer::Route(route)) => {
                if let Stage::ChainRoads { leg } = self.stage {
                    self.on_chain_road(&route, leg, now);
                    return None;
                }
                self.on_route(&route, now);
                None
            }
            (AiQuestion::Land { .. }, AiAnswer::Land(land)) => {
                self.rail_land(&land);
                None
            }
            (AiQuestion::Verdict(payload), AiAnswer::Verdict(verdict)) => {
                let action = Action::from_payload(&payload).ok()?;
                // A track the game would lay through what stands in its way
                // (a street it does not cross, say) reads "Collision" without
                // being refused (2026-10-30): the AI lays none such.
                let collides = matches!(action, Action::BuildTrack(_))
                    && verdict.messages.iter().any(|m| m.as_str() == COLLISION);
                // A construction touching what stands (another's station, a
                // street, a track) the game builds all the same, over it:
                // an AI rail depot stood across a player's station
                // (2026-10-30). The count leaves out the build's own parts.
                let touches =
                    matches!(action, Action::BuildConstruction(_)) && verdict.collisions > 0;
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
            Stage::Look => {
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
                    .find(|s| P::of(s.pos).flat_distance(at) <= MATCH_DISTANCE)
                {
                    if let Some(last) = project.stops.last_mut() {
                        last.1 = Some(station.id);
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
                    .find(|d| P::of(d.at).flat_distance(P::of(at)) <= 2.0)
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
                    .find(|s| P::of(s.pos).flat_distance(P::of(at)) <= 5.0)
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
            Stage::LineMade { tries } => {
                let project = self.project.as_mut()?;
                let stops: Vec<StationId> = project.stops.iter().filter_map(|(_, s)| *s).collect();
                if let Some(line) = company
                    .lines
                    .iter()
                    .find(|l| l.stops.iter().copied().eq(stops.iter().copied()))
                {
                    project.line = Some(line.id);
                    let described = project.serves.describe();
                    if let Some(cargo) = project.serves.cargo() {
                        let entry = (line.id.0, cargo.as_str().to_owned());
                        let id = line.id.0;
                        self.chain_line(id);
                        if !self.memo.cargo_lines.contains(&entry) {
                            self.memo.cargo_lines.push(entry);
                        }
                    }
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
                let new = company
                    .vehicles
                    .iter()
                    .find(|v| v.line.is_none() && !before.contains(&v.id))
                    .map(|v| v.id);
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
                    self.give_up_project(now);
                    None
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
            .or_else(|| self.topping.as_ref().map(|(line, _)| *line))
    }

    /// The cargo of the line it is filling, if it carries one.
    fn cargo_now(&self) -> Option<ResName> {
        if let Some(project) = &self.project {
            return project.serves.cargo().cloned();
        }
        let (line, _) = self.topping.as_ref()?;
        self.memo
            .cargo_lines
            .iter()
            .find(|(id, _)| *id == line.0)
            .map(|(_, cargo)| Text::lossy(cargo))
    }

    fn depot_now(&self) -> Option<AiDepot> {
        self.project
            .as_ref()
            .and_then(|p| p.depot.clone())
            .or_else(|| self.topping.as_ref().map(|(_, depot)| depot.clone()))
    }

    /// A look at its company: borrow when short, tune its lines, else start
    /// a new one.
    fn think(&mut self, company: &AiCompany, now: Instant) -> Option<Out> {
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
        // Flush, its lines covering its loans: the dearest paid back.
        if let Some(loan) = money::loan_to_repay(company, &books) {
            let action = Action::Loan(Box::new(LoanOp::Repay { loan }));
            let out = self.act(&action, now);
            if out.is_some() {
                self.say(format!("pays a loan back early; it has {}", company.money));
                self.stage = Stage::Look;
                self.wake = Some(now + SETTLE);
                return out;
            }
        }
        // Its new lines first: one short of its count gets a bus. A settled
        // line keeps the vehicles its load gives it (`upkeep`).
        let new = |line: &AiLine| {
            company
                .vehicles
                .iter()
                .filter(|v| v.line == Some(line.id))
                .all(|v| v.worn < upkeep::SETTLED)
        };
        // A vehicle a new line still waits for, its time come.
        self.owed.retain(|o| {
            company
                .lines
                .iter()
                .any(|l| l.id == o.line && l.vehicles.len() < o.fleet)
        });
        let due = self
            .owed
            .iter()
            .find(|o| o.at <= now)
            .and_then(|o| company.lines.iter().find(|l| l.id == o.line));
        if let Some(line) = due
            && let Some(depot) = road_depot(company, line)
        {
            self.topping = Some((line.id, depot));
            self.stage = Stage::Models;
            return None;
        }
        let short = company
            .lines
            .iter()
            .filter(|l| !self.memo.rail_lines.contains(&l.id.0))
            .filter(|l| !self.owed.iter().any(|o| o.line == l.id))
            .find(|l| l.vehicles.len() < usize::from(self.profile.buses_first) && new(l));
        if let Some(line) = short
            && let Some(depot) = road_depot(company, line)
        {
            self.topping = Some((line.id, depot));
            self.stage = Stage::Models;
            return None;
        }
        // Care of its lines: worn vehicles replaced, full lines given one
        // more, empty ones one fewer.
        if let Some(out) = self.upkeep(company, now) {
            return out;
        }
        if let Some(check) = self.ready_loop(company, now) {
            self.stage = Stage::Expand(check);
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
        let feeding = self.unfed(company);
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
        // Not with money idle on a loan: its payments take what it does
        // not put to work. Run 70's Normal AI, six lines young, waited with
        // four and a half million in hand, and a year on its loan had
        // taken all of it.
        let idle = books.owing > 0 && self.spendable() >= IDLE_MONEY;
        if young >= young_most && !feeding && !idle {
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

    /// What a truck line carrying `units` a year `distance` metres is
    /// reckoned to bring ([`econ::cargo`]), with the truck it last chose, a
    /// truck station and a depot built for it.
    fn truck_line(&self, units: f64, distance: f64) -> econ::Estimate {
        econ::cargo(
            units,
            distance,
            self.seen_truck.unwrap_or(TRUCK_RECKONED),
            u32::from(self.profile.buses_most),
            TRUCK_STATION_BUILT + DEPOT_BUILT,
        )
    }

    /// The industries: a cargo to carry, from an industry that made it over
    /// the last year to the nearest town that needs more of it, within its
    /// difficulty's reach, not carried yet; the best few put to the
    /// pathfinder in turn. Towns, not industries: an industry takes its
    /// inputs only while what it makes is carried on, and the AI's trucks to
    /// refineries, a cement plant and a livestock farm whose output no one
    /// carried, or carried little, loaded nothing (2026-10-30, runs 8 to
    /// 19); towns take what they need.
    fn on_industries(&mut self, industries: Vec<AiIndustry>, now: Instant) {
        self.given_up.retain(|(_, until)| *until > now);
        self.chain_group = None;
        let towns = std::mem::take(&mut self.needing);
        let mut picks: Vec<(f64, CargoRoute)> = Vec::new();
        // The same cargos by train: each to the town its fares would come
        // to most at, which may lie beyond its trucks' reach.
        let mut by_train: Vec<(f64, CargoRoute)> = Vec::new();
        for from in &industries {
            // Wait for a rival to start carrying. Only Hard competes
            // for a large, measured surplus, and only for the unshipped
            // volume. A new line is never evidence of spare production.
            if from.station.is_none() || from.water {
                continue;
            }
            if from.carried > 0 {
                let made = from
                    .outputs
                    .iter()
                    .map(|o| u64::from(o.per_year))
                    .sum::<u64>();
                if self.profile.difficulty != AiDifficulty::Hard
                    || from.shipped == 0
                    || 3 * u64::from(from.shipped) >= made
                {
                    continue;
                }
            }
            let free = |volume| unshipped(from, volume);
            for output in from
                .outputs
                .iter()
                .filter(|o| free(o.per_year) >= CARGO_LEAST)
            {
                let output = &tpf3mp_bridge::ai::AiOutput {
                    per_year: free(output.per_year),
                    ..output.clone()
                };
                let key = route_key(from.pos, output.cargo.as_str());
                if self.memo.served.contains(&key) || self.given_up.iter().any(|(id, _)| *id == key)
                {
                    continue;
                }
                // Who would take it, and how much a year: the towns that
                // need it, each what it is short of; and the industries
                // that make something of it and have an outlet, each what
                // its works can turn over that it does not make yet. The
                // fixture player's
                // largest cargo lines carry stone to a cement plant and
                // grain to a livestock farm, 434 and 483 a year, of whose
                // cement and meat a fifth is carried on (2026-11-11).
                let takers: Vec<(Taker, u32)> = towns
                    .iter()
                    .filter_map(|town| {
                        let need = town.needs.iter().find(|n| n.cargo == output.cargo)?;
                        let short = need.limit.saturating_sub(need.supply);
                        (short >= NEED_LEAST).then(|| {
                            (
                                Taker::Town {
                                    town: town.clone(),
                                    at: need.at,
                                },
                                short,
                            )
                        })
                    })
                    .chain(industries.iter().filter_map(|works| {
                        // A works takes what it is brought only while
                        // something it makes is carried on, however little:
                        // run 67's oil train to a refinery no one carried
                        // from ran empty, nothing waiting at its well.
                        let takes = works.inputs.contains(&output.cargo)
                            && works.station.is_some()
                            && !works.water
                            && works.pos != from.pos
                            && (works.shipped > 0 || self.outlet_of(works).is_some());
                        let room: u32 = works
                            .outputs
                            .iter()
                            .map(|o| o.most.saturating_sub(o.per_year))
                            .sum();
                        (takes && room >= NEED_LEAST)
                            .then(|| (Taker::Industry(works.clone()), room))
                    }))
                    .collect();
                // By truck, the one its trucks would earn most carrying to,
                // for the money ([`econ::cargo`]): the nearest pays least, a
                // unit paying by the metre carried. By train, the one its
                // fares would come to most at.
                let reach = |taker: &Taker| P::of(from.pos).flat_distance(P::of(taker.pos()));
                let truck = self.seen_truck.unwrap_or(TRUCK_RECKONED);
                let best = takers
                    .iter()
                    .map(|(taker, room)| (reach(taker), taker, *room))
                    .filter(|(d, ..)| *d >= CARGO_NEAREST && *d <= self.profile.cargo_most)
                    // Not so far its cargo is lost on the way.
                    .filter(|(d, ..)| truck.way(*d) <= econ::WAY_MOST)
                    .map(|(d, taker, room)| {
                        let estimate = self.truck_line(f64::from(output.per_year.min(room)), d);
                        (estimate, taker)
                    })
                    .filter(|(e, _)| {
                        e.profit() >= LINE_PROFIT_LEAST
                            && e.payback().is_some_and(|years| years <= PAYBACK_MOST)
                    })
                    .map(|(e, taker)| (e.worth(), taker))
                    .max_by(|a, b| a.0.total_cmp(&b.0));
                let furthest = takers
                    .iter()
                    .map(|(taker, room)| {
                        let d = reach(taker);
                        let fares = f64::from(output.per_year.min(*room)) * d * econ::CARGO_FARE;
                        (fares, d, taker)
                    })
                    .filter(|(_, d, _)| (train::RAIL_FROM..=CARGO_TRAIN_MOST).contains(d))
                    .max_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((fares, _, to)) = furthest {
                    by_train.push((
                        fares,
                        CargoRoute {
                            cargo: output.cargo.clone(),
                            from: from.clone(),
                            to: to.clone(),
                        },
                    ));
                }
                if let Some((score, to)) = best {
                    picks.push((
                        score,
                        CargoRoute {
                            cargo: output.cargo.clone(),
                            from: from.clone(),
                            to: to.clone(),
                        },
                    ));
                }
            }
        }
        picks.sort_by(|a, b| b.0.total_cmp(&a.0));
        by_train.sort_by(|a, b| b.0.total_cmp(&a.0));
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
                .map_or(String::new(), |(_, r)| format!(", the best {}", named(r))),
            by_train.len(),
            by_train.first().map_or(String::new(), |(fares, r)| format!(
                ", the best {} for {fares:.0} a year in fares",
                named(r)
            )),
        );
        if weighed != self.weighed_said {
            self.say(weighed.clone());
            self.weighed_said = weighed;
        }
        // A production chain where a town's need has a maker that makes too
        // little of it, in turn with single lines while its money allows
        // one: the chain's legs in order, the first now.
        let skip = |from: &AiIndustry, cargo: &ResName| {
            let key = route_key(from.pos, cargo.as_str());
            from.carried > 0
                || self.memo.served.contains(&key)
                || self.given_up.iter().any(|(id, _)| *id == key)
        };
        let found = chain::chains(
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
        );
        // A chain where no single line is worth opening: a line it has
        // reckoned to pay comes before one whose first leg carries nothing
        // until its feeders run (run 65: both AIs spent their cargo turns
        // on a meat chain no road joined, with idle works by quarries and
        // oil wells all over the map).
        let single = !picks.is_empty()
            || (self.spendable() >= train::RAIL_MONEY
                && by_train
                    .iter()
                    .any(|(fares, _)| *fares >= CARGO_TRAIN_FARES_LEAST));
        if !found.is_empty() && self.spendable() >= CHAIN_MONEY && !single {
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
            self.chain = legs.into_iter().collect();
            self.memo.chains.push(Vec::new());
            let over = self.memo.chains.len().saturating_sub(CHAINS_KEPT);
            self.memo.chains.drain(..over);
            self.chain_group = Some(self.memo.chains.len() - 1);
            self.check_chain_roads(1, now);
            return;
        }
        // Trains first: with money enough for a rail line, the cargo
        // whose fares by train are reckoned to come to most, among its
        // difficulty's picks; one whose fares would carry a train needs no
        // settled lines' earnings to begin ([`CARGO_TRAIN_FARES_LEAST`]).
        if self.spendable() >= train::RAIL_MONEY {
            by_train.truncate(self.profile.pick_among.max(1));
            if !by_train.is_empty() {
                #[allow(clippy::cast_possible_truncation)]
                let pick = (self.random() % by_train.len() as u64) as usize;
                let (fares, route) = by_train.swap_remove(pick);
                self.leg_now = None;
                self.join_outlets_chain(&route.to);
                self.rail_fares = fares;
                let begun = self.start_rail(route);
                self.rail_fares = 0.0;
                if begun {
                    self.say(format!("reckons its fares at {fares:.0} a year"));
                    return;
                }
            }
        }
        picks.truncate(self.profile.towns_weighed.max(1));
        if picks.is_empty() {
            self.say("found no cargo to carry".into());
            self.stage = Stage::Survey;
            return;
        }
        if self.spendable() < 150_000 {
            self.say("waits for money".into());
            self.rest(now);
            return;
        }
        let among = self.profile.pick_among.min(picks.len()).max(1);
        #[allow(clippy::cast_possible_truncation)]
        let pick = (self.random() % among as u64) as usize;
        let first = picks.remove(pick);
        self.routes = std::iter::once(first.1)
            .chain(picks.into_iter().map(|(_, p)| p))
            .take(ROUTE_TRIES)
            .collect();
        self.stage = Stage::Route;
    }

    /// The pathfinder's answer for its first pick: a project if trucks can
    /// drive it, else the next pick, a while apart from this one.
    fn on_route(&mut self, route: &AiRoute, now: Instant) {
        if self.routes.is_empty() {
            self.stage = Stage::Survey;
            return;
        }
        let CargoRoute { cargo, from, to } = self.routes.remove(0);
        if !route.connected {
            self.given_up
                .push((route_key(from.pos, cargo.as_str()), now + GIVE_UP_FOR));
            // A chain's leg no road joins: the chain goes no further, nor
            // is it planned again for a while longer.
            if !self.chain.is_empty() {
                if let Some(last) = self.given_up.last_mut() {
                    last.1 = now + DEAD_LEG_FOR;
                }
                self.say("found no road for its chain's leg; gave up on the rest".into());
                self.chain.clear();
                self.routes.clear();
                self.stage = Stage::Survey;
                return;
            }
            if self.routes.is_empty() {
                self.say("found no cargo it can carry by road".into());
                self.stage = Stage::Survey;
            } else {
                self.stage = Stage::Route;
            }
            return;
        }
        self.routes.clear();
        // It loads at the output terminal of the industry's own station, as
        // players' cargo lines at the fixture's farm, quarry and livestock
        // farm do (build 40425), and unloads at a truck station of its own in
        // the district that takes the cargo. A truck station of its own by the
        // industry loaded nothing (2026-10-30, runs 10, 11, 18 to 20). It
        // reads the streets by both: for its depot, and for that station.
        // Into an industry, it unloads at the industry's own station: it
        // reads the streets by the maker alone, for its depot.
        let first = (P::of(from.pos), from.station);
        let (centres, stops) = match &to {
            Taker::Town { at, .. } => (vec![from.pos, *at], vec![first]),
            Taker::Industry(industry) => (
                vec![from.pos],
                vec![first, (P::of(industry.pos), industry.station)],
            ),
        };
        // What it is reckoned to carry and bring: what its maker makes, and
        // a town may take, over its length.
        let made = from
            .outputs
            .iter()
            .find(|o| o.cargo == cargo)
            .map_or(0, |o| unshipped(&from, o.per_year));
        let (units, distance) = match &to {
            Taker::Town { town, at } => {
                let short = town
                    .needs
                    .iter()
                    .find(|n| n.cargo == cargo)
                    .map_or(made, |n| n.limit.saturating_sub(n.supply));
                (made.min(short), P::of(from.pos).flat_distance(P::of(*at)))
            }
            Taker::Industry(industry) => {
                let room: u32 = industry
                    .outputs
                    .iter()
                    .map(|o| o.most.saturating_sub(o.per_year))
                    .sum();
                (
                    made.min(room.max(NEED_LEAST)),
                    P::of(from.pos).flat_distance(P::of(industry.pos)),
                )
            }
        };
        // By the road its trucks would drive, where the pathfinder says
        // how long it is: a line reckoned to pay over the straight line may
        // not over a road half as long again. Run 70's stone trucks, 2.8 km
        // from quarry to cement plant by the map and 4.6 km by road, took a
        // year and a half over their first load.
        let road = f64::from(route.length);
        let estimate = econ::cargo_by_road(
            f64::from(units),
            distance,
            road,
            self.seen_truck.unwrap_or(TRUCK_RECKONED),
            u32::from(self.profile.buses_most),
            (if matches!(to, Taker::Town { .. }) {
                TRUCK_STATION_BUILT
            } else {
                0.0
            }) + if self.road_depot_by(from.pos) {
                0.0
            } else {
                DEPOT_BUILT
            },
        );
        let truck = self.seen_truck.unwrap_or(TRUCK_RECKONED);
        let timed = distance.max(road * econ::ROAD_DRIVEN);
        let round = econ::YEAR / truck.rounds(timed);
        if self.chain.is_empty()
            && self.chain_group.is_none()
            && (truck.way(timed) > econ::WAY_MOST
                || estimate.profit() < LINE_PROFIT_LEAST
                || estimate.payback().is_none_or(|years| years > PAYBACK_MOST))
        {
            self.given_up
                .push((route_key(from.pos, cargo.as_str()), now + GIVE_UP_FOR));
            self.say(format!(
                "found the road from {} to {} {road:.0} m long, too far for what its trucks would earn",
                from.name.as_str(),
                to.name()
            ));
            self.stage = Stage::Survey;
            self.rest(now);
            return;
        }
        let fleet = (estimate.vehicles as usize)
            .clamp(usize::from(self.profile.buses_first), FLEET_FIRST_MOST);
        if self.chain.is_empty() && self.chain_group.is_none() {
            self.join_outlets_chain(&to);
        }
        let serves = Serves::Cargo { cargo, from, to };
        self.say(format!(
            "plans {}: {units} a year over {distance:.0} m, reckoned to bring {:.0} a year with {} truck(s)",
            serves.describe(),
            estimate.profit(),
            estimate.vehicles
        ));
        self.start(serves, centres);
        if let Some(project) = self.project.as_mut() {
            project.stops = stops;
            project.truck = Some(TruckQuote {
                units: f64::from(units),
                direct: distance,
                road,
                truck,
            });
            self.stage = Stage::TruckModels;
            project.fleet = fleet;
            project.round = round;
        }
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
            Some(leg) => self.stage = Stage::ChainRoads { leg },
            None => self.next_leg(now),
        }
    }

    /// The pathfinder's answer for a chain's later leg: on to the next, or
    /// the chain given up before any of it is built, that leg left out of
    /// its chains a long while (so is every chain that needs it).
    fn on_chain_road(&mut self, route: &AiRoute, leg: usize, now: Instant) {
        if route.connected {
            self.check_chain_roads(leg + 1, now);
            return;
        }
        if let Some(l) = self.chain.get(leg) {
            self.given_up
                .push((route_key(l.from.pos, l.cargo.as_str()), now + DEAD_LEG_FOR));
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
            && self.start_rail(leg.clone())
        {
            self.leg_now = Some(leg);
            return;
        }
        if distance <= self.profile.cargo_most {
            self.routes = vec![leg];
            self.stage = Stage::Route;
            return;
        }
        self.say("its chain's next leg is too far for trucks; gave up on the rest".into());
        self.chain.clear();
        self.rest(now);
    }

    fn start(&mut self, serves: Serves, centres: Vec<Pos>) {
        let fleet = usize::from(self.profile.buses_first);
        self.project = Some(Project {
            feeder: false,
            truck: None,
            station_pending: None,
            fleet,
            round: 0.0,
            serves,
            centres,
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
    fn passenger_pair(&mut self, towns: &[AiTown]) -> Option<(AiTown, AiTown)> {
        let taken = |a: &AiTown, b: &AiTown| {
            let k = train::passenger_key(a.id, b.id);
            self.memo.served.contains(&k)
                || self.memo.given_up.contains(&k)
                || self.given_up.iter().any(|(id, _)| *id == k)
        };
        let big: Vec<&AiTown> = towns
            .iter()
            .filter(|t| t.buildings >= PASSENGER_TOWN && !t.centres.is_empty())
            .take(12)
            .collect();
        // Where the game says who travels where, a railway is for two
        // towns whose people's fares would carry one.
        let counted = towns.iter().any(|t| !t.travel.is_empty());
        let fares = passenger_fares;
        let mut pairs: Vec<(f64, AiTown, AiTown)> = Vec::new();
        for (i, a) in big.iter().enumerate() {
            for b in &big[i + 1..] {
                let d = P::of(a.centres[0]).flat_distance(P::of(b.centres[0]));
                if !(PASSENGER_FROM..=PASSENGER_MOST).contains(&d) || taken(a, b) {
                    continue;
                }
                if counted && fares(a, b, d) < TRAIN_FARES_LEAST {
                    continue;
                }
                // Another company's line joins them already: its riders
                // are taken (the AI's train beside the fixture player's
                // between the same towns carried no one, 2026-10-31).
                if a.linked.contains(&b.id) || b.linked.contains(&a.id) {
                    continue;
                }
                let people = f64::from(a.buildings.min(b.buildings));
                let score = if counted {
                    fares(a, b, d)
                } else {
                    people / (1.0 + d / 1_000.0)
                };
                pairs.push((score, (*a).clone(), (*b).clone()));
            }
        }
        pairs.sort_by(|x, y| y.0.total_cmp(&x.0));
        let among = self.profile.pick_among.min(pairs.len());
        if among == 0 {
            return None;
        }
        #[allow(clippy::cast_possible_truncation)]
        let pick = (self.random() % among as u64) as usize;
        let (_, a, b) = pairs.swap_remove(pick);
        Some((a, b))
    }

    /// Only the time changes with a road detour. The fare still depends
    /// on the end points. Retry temporary closures after the cooldown.
    fn bus_path(&mut self, route: &AiRoute, now: Instant) {
        let Stage::BusRoad { outward } = self.stage else {
            return;
        };
        if route.connected && route.edges > 0 {
            let Some(first) = outward else {
                self.stage = Stage::BusRoad {
                    outward: Some(route.length),
                };
                return;
            };
            let Some(project) = self.project.as_ref() else {
                return;
            };
            let Serves::Towns(pair) = &project.serves else {
                return;
            };
            let (a, b) = (&pair.0, &pair.1);
            let d = P::of(a.pos).flat_distance(P::of(b.pos));
            let road = (f64::from(first) + f64::from(route.length)) * 0.5;
            let bus = self.seen_bus.unwrap_or(BUS_RECKONED);
            let timed = d.max(road * econ::ROAD_DRIVEN);
            let round = econ::YEAR / bus.rounds(timed);
            let built = STOPS_BUILT
                + if self.road_depot_by(a.pos) {
                    0.0
                } else {
                    DEPOT_BUILT
                };
            let people = self.bus_market(a, b);
            let estimate = econ::passengers(
                f64::from(people),
                BUS_SHARE,
                d,
                econ::Runs {
                    speed: bus.speed * d / timed,
                    ..bus
                },
                self.opening_bus_limit(),
                built,
            );
            let longest = d.max(f64::from(first.max(route.length)) * econ::ROAD_DRIVEN);
            if bus.way(longest) <= econ::WAY_MOST
                && estimate.profit() >= LINE_PROFIT_LEAST
                && estimate
                    .payback()
                    .is_some_and(|years| years <= PAYBACK_MOST)
                && self.road_funded(estimate, round)
            {
                if let Some(project) = self.project.as_mut() {
                    project.round = round;
                    project.fleet = (estimate.vehicles as usize).clamp(1, FLEET_FIRST_MOST);
                }
                self.stage = Stage::Streets;
                return;
            }
        }
        if let Some(project) = self.project.take() {
            self.given_up
                .push((project.serves.key(), now + GIVE_UP_FOR));
        }
        self.say("no affordable bus path both ways, leaves the route for later".into());
        self.rest(now);
    }

    /// Compete only for observed excess demand on an operating corridor.
    /// A new rival with no recorded traffic gets time to fill its service.
    fn bus_market(&self, a: &AiTown, b: &AiTown) -> u32 {
        let unmet = between(a, b).saturating_add(between(b, a));
        if !a.linked.contains(&b.id) && !b.linked.contains(&a.id) {
            return unmet;
        }
        let riding = |x: &AiTown, y: &AiTown| {
            x.travel
                .iter()
                .find(|t| t.to == y.id)
                .map_or(0, |t| t.riding)
        };
        let served = riding(a, b).saturating_add(riding(b, a));
        if self.profile.difficulty == AiDifficulty::Hard
            && served > 0
            && unmet >= 120
            && unmet > served.saturating_mul(2)
        {
            unmet / 2
        } else {
            0
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn road_funded(&self, estimate: econ::Estimate, round: f64) -> bool {
        let Some(company) = self.company.as_ref() else {
            return false;
        };
        let build_seconds = 6.0
            * (self.profile.action_gap.as_secs_f64() + SETTLE.as_secs_f64())
            * f64::from(self.speed.max(100))
            / 100.0;
        let opening = money::Opening {
            build_seconds,
            first_seconds: round * 0.5,
            round_seconds: round / f64::from(estimate.vehicles.max(1)),
            annual_fares: estimate.income,
            annual_running: estimate.running,
            vehicles: estimate.vehicles,
            departure_gap: (round / f64::from(estimate.vehicles.max(1)))
                .min(300.0 * f64::from(self.speed.max(100)) / 100.0),
        };
        estimate.capital <= self.spendable() as f64
            && estimate.capital + opening.reserve(company)
                <= (company.money - self.committed()) as f64
    }

    /// Whether it has a road depot by `at`, joined to the street: a line
    /// there needs none built.
    fn road_depot_by(&self, at: Pos) -> bool {
        self.company.as_ref().is_some_and(|c| {
            c.depots.iter().any(|d| {
                d.connected
                    && d.file.as_str() != crate::rail::DEPOT
                    && P::of(d.at).flat_distance(P::of(at)) <= DEPOT_REACH
            })
        })
    }

    /// The bus lines between two towns it could open, each with what it is
    /// reckoned to bring and the people it would carry, the most for its
    /// money first ([`econ::passengers`]): two towns [`INTERCITY_FROM`] to
    /// its difficulty's reach apart, whose people who work and shop in the
    /// other ride no line yet ([`AiTown::travel`]), not joined by a line of
    /// its own, reckoned to make [`LINE_PROFIT_LEAST`] a year and earn
    /// itself back within [`PAYBACK_MOST`] years. The first town of each is
    /// where its depot goes: one it has a depot by, else the larger.
    fn intercity<'a>(
        &self,
        towns: &'a [AiTown],
    ) -> Vec<(econ::Estimate, u32, &'a AiTown, &'a AiTown)> {
        let runs = self.seen_bus.unwrap_or(BUS_RECKONED);
        // Rank the viable service over its life. A small opening fleet
        // changes what is bought today, not the market it can grow into.
        let limit = u32::from(self.profile.buses_most);
        let mut lines = Vec::new();
        for (i, a) in towns.iter().enumerate() {
            for b in &towns[i + 1..] {
                let people = self.bus_market(a, b);
                let d = P::of(a.pos).flat_distance(P::of(b.pos));
                if people == 0
                    || !(INTERCITY_FROM..=self.profile.cargo_most).contains(&d)
                    || runs.way(d) > econ::WAY_MOST
                {
                    continue;
                }
                let taken = |key: u32| {
                    self.memo.served.contains(&key)
                        || self.memo.given_up.contains(&key)
                        || self.given_up.iter().any(|(id, _)| *id == key)
                };
                if taken(bus_pair_key(a.id, b.id))
                    || self.memo.served.contains(&passenger_key(a.id, b.id))
                {
                    continue;
                }
                let (depot_a, depot_b) = (self.road_depot_by(a.pos), self.road_depot_by(b.pos));
                let built = STOPS_BUILT + if depot_a || depot_b { 0.0 } else { DEPOT_BUILT };
                let estimate =
                    econ::passengers(f64::from(people), BUS_SHARE, d, runs, limit, built);
                if estimate.profit() < LINE_PROFIT_LEAST
                    || estimate.payback().is_none_or(|years| years > PAYBACK_MOST)
                {
                    continue;
                }
                let first_b = if depot_a == depot_b {
                    b.buildings > a.buildings
                } else {
                    depot_b
                };
                let (first, second) = if first_b { (b, a) } else { (a, b) };
                lines.push((estimate, people, first, second));
            }
        }
        lines.sort_by(|x, y| y.0.worth().total_cmp(&x.0.worth()));
        lines
    }

    fn on_towns(&mut self, towns: Vec<AiTown>, now: Instant) {
        self.given_up.retain(|(_, until)| *until > now);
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
            && !self.feeding
            && self.spendable() >= train::RAIL_MONEY
            && self.random().is_multiple_of(2)
            && let Some((a, b)) = self.passenger_pair(&towns)
            && self.start_passenger_rail(&a, &b)
        {
            return;
        }
        // A bus line between two towns whose people work and shop in each
        // other, the one reckoned to bring most for its money, among its
        // difficulty's picks: a fare pays by the metre carried, and a town's
        // own buses carry their riders a few hundred (the fixture player's
        // town lines took 120,000 to 370,000 a year, a line between towns
        // by the same reckoning as much with a bus or two).
        if !self.feeding {
            let spendable = self.spendable();
            #[allow(clippy::cast_precision_loss)]
            // While opening on credit, avoid gambling the first year's
            // payments on the third-best route. Once lines cover the bank,
            // the difficulty's ordinary selection noise returns.
            let borrowing = self
                .company
                .as_ref()
                .is_some_and(|c| c.loans > 0 && !money::Books::of(c).covered());
            let choices = if borrowing {
                1
            } else {
                self.profile.pick_among.max(1)
            };
            let lines: Vec<_> = self
                .intercity(&towns)
                .into_iter()
                // Half as much again in hand: run 68 opened a line its
                // stops left it no bus for.
                .filter(|(e, ..)| e.capital * CAPITAL_MARGIN <= spendable as f64)
                .take(choices)
                .collect();
            if !lines.is_empty() {
                #[allow(clippy::cast_possible_truncation)]
                let pick = (self.random() % lines.len() as u64) as usize;
                let (estimate, people, a, b) = lines[pick];
                let per_town = self.profile.stops_most.div_ceil(2).max(1);
                let centres = pair_centres(a, b, per_town);
                let serves = Serves::Towns(Box::new((a.clone(), b.clone())));
                self.say(format!(
                    "plans {}: {people} of their people travel between them, reckoned to bring {:.0} a year with {} bus(es) for {:.0}",
                    serves.describe(),
                    estimate.profit(),
                    estimate.vehicles,
                    estimate.capital
                ));
                self.start(serves, centres);
                self.stage = Stage::BusRoad { outward: None };
                return;
            }
        }
        // Its bus lines' stops, and its passenger train stations: a town by
        // one wants buses to it, as a player runs buses to a station (the
        // fixture's player's station halts); a station at a town's edge
        // reaches few people on foot.
        let (served, stations) = self.company.as_ref().map_or_else(Default::default, |c| {
            (self.bus_stops(c), self.passenger_stations(c))
        });
        let left = self.unfed_left.clone();
        let station_by = |t: &AiTown| {
            stations
                .iter()
                .copied()
                .filter(|s| {
                    s.flat_distance(P::of(t.pos)) <= FEEDER_REACH
                        && !served
                            .iter()
                            .any(|b| b.flat_distance(*s) <= crate::rail::WALK)
                        && !left.iter().any(|(p, _)| p.flat_distance(*s) < 1.0)
                })
                .min_by(|a, b| {
                    a.flat_distance(P::of(t.pos))
                        .total_cmp(&b.flat_distance(P::of(t.pos)))
                })
        };
        let mut candidates: Vec<AiTown> = towns
            .into_iter()
            .filter(|t| !self.memo.served.contains(&t.id.0))
            .filter(|t| !self.given_up.iter().any(|(id, _)| *id == t.id.0))
            // A town another of its lines already stops in is served.
            .filter(|t| {
                station_by(t).is_some()
                    || !served.iter().any(|s| s.flat_distance(P::of(t.pos)) < 600.0)
            })
            .filter(|t| t.centres.len() >= 2)
            .collect();
        // A town by its own station first; then the most people for each
        // stop other companies already run there: a town they serve leaves
        // a new line few riders (the fixture's player's lines took the AI's
        // in the same towns, 2026-10-31).
        let share = |t: &AiTown| f64::from(t.buildings) / (1.0 + f64::from(t.rivals));
        candidates.sort_by(|a, b| {
            station_by(b)
                .is_some()
                .cmp(&station_by(a).is_some())
                .then(share(b).total_cmp(&share(a)))
        });
        candidates.truncate(self.profile.towns_weighed);
        // Looking for buses to its station: none of the towns by its
        // stations takes a line now, and those stations are left a while.
        if std::mem::take(&mut self.feeding)
            && candidates.first().is_none_or(|t| station_by(t).is_none())
        {
            let until = now + GIVE_UP_FOR;
            self.unfed_left.extend(stations.iter().map(|s| (*s, until)));
            self.say("found no town by its stations to run buses to them".into());
            self.rest(now);
            return;
        }
        if candidates.is_empty() {
            self.say("found no town to serve".into());
            self.rest(now);
            return;
        }
        // A town by its own station is taken first, whatever its luck.
        let among = if station_by(&candidates[0]).is_some() {
            1
        } else {
            self.profile.pick_among.min(candidates.len()).max(1)
        };
        #[allow(clippy::cast_possible_truncation)]
        let pick = (self.random() % among as u64) as usize;
        let town = candidates[pick].clone();
        // Its money must stretch to the line: its stops, a depot where it
        // has none by, and its first bus. Runs 72 and 73 each opened a
        // town's line its stops and depot left no bus for.
        let bus = self.seen_bus.unwrap_or(BUS_RECKONED).price;
        let depot = if self.road_depot_by(town.pos) {
            0.0
        } else {
            DEPOT_BUILT
        };
        #[allow(clippy::cast_precision_loss)]
        if (self.spendable() as f64) < bus + STOPS_BUILT + depot {
            self.say("waits for money".into());
            self.rest(now);
            return;
        }
        // By its station, the station's street first: riders off its trains
        // walk to the bus there.
        let station = station_by(&town);
        let centres: Vec<Pos> = station
            .map(P::pos)
            .into_iter()
            .chain(town.centres.iter().copied())
            .take(self.profile.stops_most)
            .collect();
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
            project.feeder = station.is_some();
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
        let reach = if project.feeder && project.sites.is_empty() {
            Some(crate::rail::WALK)
        } else {
            reach
        };
        let mut usable: Vec<AiStreet> = streets
            .iter()
            .filter(|s| place::usable(s))
            .filter(|s| reach.is_none_or(|r| place::middle(s).flat_distance(centre) <= r))
            .cloned()
            .collect();
        usable.sort_by(|a, b| {
            place::middle(a)
                .flat_distance(centre)
                .total_cmp(&place::middle(b).flat_distance(centre))
        });
        usable.truncate(4);
        project.sites.push(usable);
        project.site_at.push(centre.pos());
        for street in streets {
            if !project
                .streets
                .iter()
                .any(|s| s.a == street.a && s.b == street.b)
            {
                project.streets.push(street);
            }
        }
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
        let transfers = self.transfer_stops();
        let orphans = self.orphan_stops();
        let Some(project) = self.project.as_mut() else {
            return;
        };
        let reuse = project.serves.search().1.unwrap_or(STOP_REUSE);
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
            // A centre with no street to stop at has no stop.
            if project.sites[site].is_empty() {
                site += 1;
                continue;
            }
            // A stop of its own by this centre that no line stops at, not
            // too near the line's others: taken up, not built again.
            let centre = project.site_at.get(site).map(|c| P::of(*c));
            let reach = if project.feeder && site == 0 {
                crate::rail::WALK
            } else {
                reuse
            };
            let taken = centre.and_then(|centre| {
                transfers
                    .iter()
                    .chain(&orphans)
                    .copied()
                    .filter(|(at, id)| {
                        at.flat_distance(centre) <= reach
                            && project.stops.iter().all(|(p, s)| {
                                *s != Some(*id) && p.flat_distance(*at) >= STOP_SPACING
                            })
                    })
                    .min_by(|(a, _), (b, _)| {
                        a.flat_distance(centre).total_cmp(&b.flat_distance(centre))
                    })
            });
            let Some((at, id)) = taken else {
                self.stage = Stage::StopVerdict { site, choice: 0 };
                return;
            };
            project.stops.push((at, Some(id)));
            let described = project.serves.describe();
            if transfers.iter().any(|(_, station)| *station == id) {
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
        if project.feeder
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

    /// A shared stop is a transfer only if a working passenger bus
    /// actually calls there. Leave busy stops, truck terminals and rail
    /// platforms alone. A later feeder may also pick up an unused stop.
    fn transfer_stops(&self) -> Vec<(P, StationId)> {
        let Some(c) = &self.company else {
            return Vec::new();
        };
        if self.profile.difficulty == AiDifficulty::Easy {
            return Vec::new();
        }
        c.stations
            .iter()
            .filter(|s| s.ends.is_empty() && s.waiting < 32)
            .filter(|s| {
                let mut uses = 0;
                for line in c.lines.iter().filter(|l| l.stops.contains(&s.id)) {
                    if self.kind_of(line) != Kind::Bus
                        || line.problems > 0
                        || line.vehicles.is_empty()
                    {
                        return false;
                    }
                    uses += 1;
                }
                (1..3).contains(&uses)
            })
            .map(|s| (P::of(s.pos), s.id))
            .collect()
    }

    /// Its stations no line of its stops at, where they stand.
    fn orphan_stops(&self) -> Vec<(P, StationId)> {
        self.company.as_ref().map_or_else(Vec::new, |c| {
            c.stations
                .iter()
                .filter(|s| {
                    s.ends.is_empty()
                        && s.terminals >= 2
                        && !c.lines.iter().any(|l| l.stops.contains(&s.id))
                })
                .map(|s| (P::of(s.pos), s.id))
                .collect()
        })
    }

    fn plan_depot(&mut self, now: Instant) {
        let town = self.project.as_ref().map(|p| P::of(p.serves.pos()));
        // A depot it has by the town, joined, serves this line too.
        let joined = self.company.as_ref().and_then(|c| {
            c.depots
                .iter()
                .find(|d| {
                    // A road depot: a rail depot buys no bus.
                    d.connected
                        && d.file.as_str() != crate::rail::DEPOT
                        && town.is_some_and(|t| P::of(d.at).flat_distance(t) <= DEPOT_REACH)
                })
                .cloned()
        });
        let Some(project) = self.project.as_mut() else {
            return;
        };
        if let Some(depot) = joined {
            project.depot = Some(depot);
            if !self.fund_trucks(0, now) {
                return;
            }
            self.stage = Stage::Opening;
            return;
        }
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
        let mut rng = self.random() | 1;
        let Some(project) = self.project.as_mut() else {
            return;
        };
        project.depot_reads += 1;
        project.streets = streets;
        let stops: Vec<P> = project.stops.iter().map(|(p, _)| *p).collect();
        let mut order: Vec<usize> = (0..project.streets.len())
            .filter(|&i| {
                let s = &project.streets[i];
                place::usable(s) && !s.owned && !s.company_junction && s.length >= 40
            })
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
        let mut tries: Vec<(usize, f64)> = order
            .into_iter()
            .take(DEPOT_STREETS)
            .flat_map(|i| [(i, 1.0), (i, -1.0)])
            .collect();
        for k in (1..tries.len()).rev() {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            #[allow(clippy::cast_possible_truncation)]
            tries.swap(k, (rng % (k as u64 + 1)) as usize);
        }
        project.depot_tries = tries;
        project.depot_priced.clear();
        self.stage = Stage::DepotVerdict;
    }

    /// Price a smaller usable opening fleet too. Production-chain
    /// feeders share the outlet's income, but still have to be affordable.
    #[allow(clippy::cast_precision_loss)]
    fn fund_trucks(&mut self, construction: i64, now: Instant) -> bool {
        let Some(project) = &self.project else {
            return false;
        };
        let Some(q) = project.truck else { return true };
        let chain = self.chain_group.is_some() || !self.chain.is_empty();
        let limit = self
            .profile
            .buses_most
            .min(u8::try_from(FLEET_FIRST_MOST).unwrap_or(1));
        for n in (1..=limit).rev() {
            let estimate = econ::cargo_by_road(
                q.units,
                q.direct,
                q.road,
                q.truck,
                u32::from(n),
                construction as f64,
            );
            // Goods expire after 2,250 game seconds. Allow a full
            // headway waiting at the origin before the loaded journey.
            let wait = project.round / f64::from(estimate.vehicles);
            if !chain
                && (project.round * 0.5 + wait > 2_250.0
                    || estimate.profit() < LINE_PROFIT_LEAST
                    || estimate.payback().is_none_or(|years| years > PAYBACK_MOST))
            {
                continue;
            }
            if self.road_funded(estimate, project.round) {
                if let Some(p) = self.project.as_mut() {
                    p.fleet = estimate.vehicles as usize;
                }
                return true;
            }
        }
        self.say("cannot fund the truck station, depot and a paying fleet together".into());
        if let Some(p) = self.project.take() {
            self.given_up.push((p.serves.key(), now + GIVE_UP_FOR));
        }
        self.chain.clear();
        self.rest(now);
        false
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
        let depot = if self.road_depot_by(project.serves.pos()) {
            0
        } else if let Some(cost) = project.depot_priced.iter().map(|p| p.cost).min() {
            cost
        } else {
            self.project.as_mut()?.station_pending = Some(site);
            self.plan_depot(now);
            return None;
        };
        if !self.fund_trucks(priced.cost.saturating_add(depot), now) {
            return None;
        }
        self.project.as_mut()?.station_pending = None;
        let out = self.act(&Action::BuildConstruction(priced.build.clone()), now);
        if out.is_some() {
            if let Some(project) = self.project.as_mut() {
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

    /// Builds the best depot placement priced: clear of what stands, then
    /// the cheapest.
    fn build_depot(&mut self, now: Instant) -> Option<Out> {
        let project = self.project.as_ref()?;
        let (best, priced) = project
            .depot_priced
            .iter()
            .enumerate()
            .min_by_key(|(_, p)| (p.touches, p.cost))
            .map(|(i, p)| (i, p.clone()))?;
        if let Some(site) = project.station_pending {
            return self.build_station(site, now);
        }
        let count = project.depot_priced.len();
        if project.truck.is_none() {
            #[allow(clippy::cast_possible_truncation)]
            let bus = self.seen_bus.unwrap_or(BUS_RECKONED).price.ceil() as i64;
            let available = self.spendable() - priced.cost;
            if available < bus {
                self.say("leaves an expensive depot until it can also afford a bus".into());
                if let Some(p) = self.project.take() {
                    self.given_up.push((p.serves.key(), now + GIVE_UP_FOR));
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
        if !self.fund_trucks(priced.cost, now) {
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
        let seed = (self.random() >> 33) as i64;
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
            Serves::Town(town) => (format!("{} Bus", town.name.as_str()), BUS_MODE),
            Serves::Towns(pair) => (
                format!("{} - {} Bus", pair.0.name.as_str(), pair.1.name.as_str()),
                BUS_MODE,
            ),
            Serves::Cargo { cargo, from, .. } => (
                format!("{} {}", from.name.as_str(), cargo_name(cargo.as_str())),
                TRUCK_MODE,
            ),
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

    fn on_models(&mut self, models: Vec<AiModel>, now: Instant) -> Option<Out> {
        if let Stage::Rail(stage) = self.stage.clone() {
            return self.rail_models(stage, models, now);
        }
        if let Stage::Upkeep(stage) = self.stage.clone() {
            return self.upkeep_models(stage, models, now);
        }
        if matches!(self.stage, Stage::TruckModels) {
            let Some(model) = self.pick_model(models, None) else {
                self.say("no truck available for this cargo".into());
                self.give_up_project(now);
                return None;
            };
            let project = self.project.as_mut()?;
            let quote = project.truck.as_mut()?;
            #[allow(clippy::cast_precision_loss)]
            {
                quote.truck = econ::Runs {
                    capacity: f64::from(model.capacity),
                    speed: f64::from(model.speed),
                    price: model.price as f64,
                    running: model.running as f64,
                    rail: false,
                };
            }
            project.round = econ::YEAR
                / quote
                    .truck
                    .rounds(quote.direct.max(quote.road * econ::ROAD_DRIVEN));
            self.stage = Stage::Streets;
            return None;
        }
        // A survey's read of the year's models: what it reckons with.
        if matches!(self.stage, Stage::Survey | Stage::SurveyNeeds) {
            let trucks = self.seen_bus.is_some();
            #[allow(clippy::cast_precision_loss)]
            let runs = self.pick_model(models, None).map_or(
                if trucks { TRUCK_RECKONED } else { BUS_RECKONED },
                |model| econ::Runs {
                    capacity: f64::from(model.capacity),
                    speed: f64::from(model.speed),
                    price: model.price as f64,
                    running: model.running as f64,
                    rail: false,
                },
            );
            self.say(format!(
                "reckons with a {} of {:.0}, {:.0} km/h, {:.0} to buy and {:.0} a year",
                if trucks { "truck" } else { "bus" },
                runs.capacity,
                runs.speed,
                runs.price,
                runs.running
            ));
            if trucks {
                self.seen_truck = Some(runs);
            } else {
                self.seen_bus = Some(runs);
            }
            return None;
        }
        // A new town line's bus is chosen for the riders it is likely to
        // have; one for a line running full, for its seats.
        let topped = self.topping.as_ref().and_then(|(id, _)| {
            self.company
                .as_ref()
                .and_then(|c| c.lines.iter().find(|l| l.id == *id))
        });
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
        match self.pick_model(models, seats) {
            Some(model) => {
                #[allow(clippy::cast_precision_loss)]
                let runs = econ::Runs {
                    capacity: f64::from(model.capacity),
                    speed: f64::from(model.speed),
                    price: model.price as f64,
                    running: model.running as f64,
                    rail: false,
                };
                if cargo {
                    self.seen_truck = Some(runs);
                } else {
                    self.seen_bus = Some(runs);
                }
                self.model = Some(model);
                self.buy(now)
            }
            None => {
                self.say("found no bus to buy this year".into());
                self.give_up_project(now);
                None
            }
        }
    }

    /// The road vehicle it buys of `models`: seats and speed for the money,
    /// its running cost counted, at Normal and Hard; the cheapest at Easy.
    /// Seats beyond `seats`, the riders it is likely to carry, count for
    /// nothing: a bus is worth the seats it fills. The AI's largest bus,
    /// three times the price of the fixture player's, ran its town lines a
    /// sixth full and lost money where the player's smaller ones earned
    /// (2026-10-31).
    pub(super) fn pick_model(&self, models: Vec<AiModel>, seats: Option<u32>) -> Option<AiModel> {
        let usable: Vec<AiModel> = models.into_iter().filter(|m| m.capacity > 0).collect();
        if self.profile.best_models {
            usable.into_iter().max_by(|a, b| {
                let worth = |m: &AiModel| {
                    let filled = seats.map_or(m.capacity, |s| m.capacity.min(s));
                    f64::from(filled) * f64::from(m.speed.max(1))
                        / (m.price.max(1) as f64 + 5.0 * m.running.max(0) as f64)
                };
                worth(a).total_cmp(&worth(b))
            })
        } else {
            usable.into_iter().min_by_key(|m| m.price)
        }
    }

    /// Buys a bus for the line it fills, when its money allows.
    fn buy(&mut self, now: Instant) -> Option<Out> {
        let model = self.model.clone()?;
        let depot = self.depot_now()?;
        if model.price > self.spendable() {
            let line = self.line_now();
            if line != self.bus_wait_said {
                self.bus_wait_said = line;
                self.say("waits for money for a bus".into());
            }
            for owed in &mut self.owed {
                if Some(owed.line) == line {
                    owed.at = now + OWED_RETRY;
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

    /// A bus runs its line: another, or the line is done.
    fn after_bus(&mut self, company: &AiCompany, now: Instant) -> Option<Out> {
        let line = self.line_now()?;
        let running = company
            .vehicles
            .iter()
            .filter(|v| v.line == Some(line))
            .count();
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
            let faster = f64::from(self.speed.max(100)) / 100.0;
            let wait = Duration::from_secs_f64((apart / faster).min(300.0));
            self.owed.push(Owed {
                line,
                fleet,
                apart,
                at: now + wait,
            });
        }
        if let Some(project) = self.project.take() {
            let id = project.serves.key();
            if !self.memo.served.contains(&id) {
                self.memo.served.push(id);
            }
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
        self.topping = None;
        self.rest(now);
        None
    }
}

/// Where a bus line between two towns stops: by `per_town` of each one's
/// districts' centres (its houses' first, as [`AiTown::centres`] lists
/// them), no two within [`STOP_SPACING`]; the first town's from its far
/// side towards the second, the second's from its near side on, so a bus
/// runs through each town once a round.
fn pair_centres(a: &AiTown, b: &AiTown, per_town: usize) -> Vec<Pos> {
    let pick = |town: &AiTown, other: &AiTown, towards: bool| {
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

/// The road depot of its own a line's road vehicles come from: one joined
/// to the streets, nearest the line's first stop; never a rail depot.
fn road_depot(company: &AiCompany, line: &AiLine) -> Option<AiDepot> {
    let at = line
        .stops
        .first()
        .and_then(|s| company.stations.iter().find(|st| st.id == *s))
        .map(|s| P::of(s.pos));
    company
        .depots
        .iter()
        .filter(|d| d.connected && d.file.as_str() != crate::rail::DEPOT)
        .min_by(|a, b| {
            let d = |x: &AiDepot| at.map_or(0.0, |p| P::of(x.at).flat_distance(p));
            d(a).total_cmp(&d(b))
        })
        .cloned()
}
