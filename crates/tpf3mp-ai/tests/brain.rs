//! The brain against a stand-in world: it answers the brain's questions as
//! the mod does and applies its actions as every game would, so the brain's
//! whole round, from founding its company to buses on a line, plays here.

#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use tpf3mp_ai::{Brain, Out, place::P};
use tpf3mp_bridge::ai::{
    AiAnswer, AiCompany, AiDepot, AiEnd, AiIndustry, AiInfrastructure, AiLand, AiLine, AiLoan,
    AiModel, AiNeed, AiOutput, AiQuestion, AiRailPath, AiRoute, AiStation, AiStreet, AiTown,
    AiTravel, AiVehicle, AiVerdict, land,
};
use tpf3mp_proto::{
    AiDifficulty, BoundedVec, FixedBytes, PlayerId, RoomId, Text,
    action::{
        Action, CompanyOp, EdgeEnds, EdgeObjectKind, LineChange, LineId, LoanOp, LoanTerms,
        Network, PlaceStop, Pos, Resolve, RoadBuild, StationId, Structure, TownId, VehicleId,
    },
};

#[path = "brain/seasons.rs"]
mod seasons;

const STEP: Duration = Duration::from_millis(100);
/// The game's month, in its milliseconds (build 40425's default).
const MONTH: u32 = 121_750;
/// The road depot TF3 builds road vehicles in, and the game's refusal of a
/// split whose street is gone (tpf3mp/apply.lua).
const ROAD_DEPOT: &str = tpf3mp_ai::place::ROAD_DEPOT;
const SPLIT_GONE: &str =
    "[string \"tpf3mp_1::/scripts/tpf3mp/apply.lua\"]:1744: no Street edge to split at vertex 1";

fn pos(x: f64, y: f64) -> Pos {
    #[allow(clippy::cast_possible_truncation)]
    Pos {
        x: (x * 1000.0) as i32,
        y: (y * 1000.0) as i32,
        z: 10_000,
    }
}

/// The world point at (`lx`, `ly`) metres on a construction's own axes.
#[allow(clippy::cast_possible_truncation)]
fn place(t: &tpf3mp_proto::action::Transform, lx: f64, ly: f64) -> Pos {
    let (cos, sin) = (f64::from(t.basis[0]) / 1e6, f64::from(t.basis[1]) / 1e6);
    Pos {
        x: t.origin.x + ((lx * cos - ly * sin) * 1000.0) as i32,
        y: t.origin.y + ((lx * sin + ly * cos) * 1000.0) as i32,
        z: t.origin.z,
    }
}

/// A world of two towns laid out as street grids, a company, and the
/// game's rules as far as the brain meets them.
struct World {
    company: Option<u32>,
    year: i32,
    money: i64,
    infrastructure: Option<AiInfrastructure>,
    offers: Vec<LoanTerms>,
    loans: u8,
    towns: Vec<AiTown>,
    streets: Vec<AiStreet>,
    stations: Vec<AiStation>,
    depots: Vec<AiDepot>,
    lines: Vec<AiLine>,
    vehicles: Vec<AiVehicle>,
    /// What the verdicts refuse.
    refuse_depot_side: Option<f64>,
    refuse_stops_in: Option<u32>,
    /// Whether a depot's refresh snaps its entrance onto the junction its
    /// connection splits into the street, as the game's does.
    snaps: bool,
    /// Depot builds the room orders but no game applies, as one whose
    /// junction is another company's (2026-10-29).
    drop_depots: u32,
    refuse_after: Option<(u16, usize)>,
    /// The world's industries (none unless a test puts some), whether
    /// trucks can drive between them, and each line's transport mode.
    industries: Vec<AiIndustry>,
    roads_join: bool,
    /// Default to a straight road. A test may report an unknown
    /// length explicitly (Some(0)), even on a connected route.
    road_length: Option<u32>,
    /// Optional road map. A missing path and an unknown length differ.
    road_map: Option<fn(Pos, Pos) -> Option<u32>>,
    line_modes: Vec<(LineId, u16)>,
    /// The truck stations built.
    truck_stations: Vec<StationId>,
    /// The rail stations built, the track nodes laid (stations' ends and
    /// depots' joins among them), and the track's length laid, in metres.
    rail_stations: Vec<StationId>,
    track_nodes: Vec<Pos>,
    ground_track: Vec<EdgeEnds>,
    signal_pairs: Vec<tpf3mp_proto::action::PlaceSignals>,
    track_laid: f64,
    /// Rail stations refused within 600 m of here; no wagon for any cargo.
    refuse_rail_near: Option<Pos>,
    no_wagons: bool,
    land_reads: usize,
    freight_roads: Vec<(Pos, Pos)>,
    bus_roads: Vec<(Pos, Pos)>,
    engine_running: i64,
    early_rail: bool,
    rail_station_quote: Option<i64>,
    /// The ground's height at a point, where it is not flat at 10 m.
    ground: Option<fn(f64, f64) -> f64>,
    /// Level crossings laid: the street edges a track's vertex split.
    crossings: Vec<EdgeEnds>,
    /// Track refused within 300 m of here.
    refuse_track_near: Option<Pos>,
    /// The structures of the track links laid.
    structures: Vec<Structure>,
    /// Vehicles replaced and sold.
    replaced: Vec<VehicleId>,
    sold: Vec<VehicleId>,
    /// Signals placed on its track; passenger stations built.
    signals: Vec<PlaceStop>,
    passenger_stations: u32,
    /// Road depot verdicts that find another company's depot just built on
    /// the street asked about, splitting it, as the other AI's was in one
    /// town (runs 29 to 37); and what a road depot costs by its origin,
    /// clearing houses (the fixture's towns, 2026-10-30).
    rival_depots: u32,
    depot_cost: Option<fn(Pos) -> i64>,
    /// The road depots the verdicts would build: where, and at what price.
    depot_quotes: Vec<(Pos, i64)>,
    /// What a truck station costs by its origin, and the verdicts' quotes
    /// for them; how many standing things a construction's verdict says it
    /// touches.
    station_cost: Option<fn(Pos) -> i64>,
    /// What the game charges for a piece of track (none: 10,000).
    track_cost: Option<i64>,
    track_per_metre: Option<f64>,
    track_limit: Option<usize>,
    /// How many industries a rail station it builds reaches (none: not
    /// said).
    rail_reach: Option<u16>,
    rail_catchables: [Vec<u32>; 2],
    station_quotes: Vec<(Pos, i64)>,
    touches: Option<fn(&tpf3mp_proto::action::ConstructionBuild) -> u16>,
    /// Rail depot verdicts, the first so many, that touch something.
    rail_depot_touches: u32,
    /// So many rail depots' tracks to their stations (one edge of 160 m at
    /// most) touch something that stands.
    rail_link_touches: u32,
    /// The loans its company owes, and the game's months: how often they
    /// fall due in play (none: never), what each line earns a year then,
    /// how far through their lives its vehicles go each month, and the
    /// least money the company had.
    owed: Vec<AiLoan>,
    month_every: Option<Duration>,
    month_at: Option<Instant>,
    line_profit: Option<fn(&AiLine) -> i64>,
    line_income: Option<fn(&AiLine) -> i64>,
    /// What each running line made over its last three months.
    line_recent: Option<fn(&AiLine) -> i64>,
    /// No road from within 100 m of here, whatever `roads_join` says.
    no_road_from: Option<Pos>,
    /// Its towns built up: every cell within 500 m of a town's middle that
    /// is no street a town house's.
    houses: bool,
    /// The streets of its own the AI built, as sent.
    roads: Vec<RoadBuild>,
    /// So many road verdicts refused, the first first.
    refuse_roads: u32,
    /// The buses the game offers, where not the stand-in's two.
    buses: Option<Vec<AiModel>>,
    trucks: Option<Vec<AiModel>>,
    wear_per_month: u16,
    lowest: i64,
    loans_taken: u32,
    actions: Vec<(Instant, Action)>,
    next_id: u32,
}

impl World {
    fn new() -> Self {
        let mut streets = Vec::new();
        let mut towns = Vec::new();
        for (n, (cx, cy)) in [(0.0, 0.0), (5_000.0, 0.0)].into_iter().enumerate() {
            // A 1 km grid of 100 m blocks.
            for i in -5..=5 {
                for j in -5..5 {
                    let (x, y) = (cx + f64::from(i) * 100.0, cy + f64::from(j) * 100.0);
                    streets.push(street(pos(x, y), pos(x, y + 100.0)));
                    streets.push(street(
                        pos(y - cy + cx, x - cx + cy),
                        pos(y - cy + cx + 100.0, x - cx + cy),
                    ));
                }
            }
            towns.push(AiTown {
                id: TownId(u32::try_from(n).unwrap() + 1),
                name: Text::new(["Didcot", "Ely"][n]).unwrap(),
                pos: pos(cx, cy),
                buildings: 300 - u32::try_from(n).unwrap() * 100,
                centres: BoundedVec::new(vec![
                    pos(cx + 20.0, cy + 30.0),
                    pos(cx + 320.0, cy - 280.0),
                    pos(cx - 330.0, cy + 290.0),
                ])
                .unwrap(),
                needs: BoundedVec::default(),
                rivals: 0,
                linked: BoundedVec::default(),
                residents: 0,
                usage: 0,
                local_travel: None,
                travel: BoundedVec::default(),
            });
        }
        Self {
            company: None,
            year: 1925,
            // A founded company starts with no money, and borrows.
            money: 0,
            infrastructure: None,
            offers: vec![loan("Small", 500_000), loan("Large", 2_000_000)],
            loans: 0,
            towns,
            streets,
            stations: Vec::new(),
            depots: Vec::new(),
            lines: Vec::new(),
            vehicles: Vec::new(),
            refuse_depot_side: None,
            refuse_stops_in: None,
            snaps: true,
            drop_depots: 0,
            refuse_after: None,
            industries: Vec::new(),
            roads_join: true,
            road_map: None,
            road_length: None,
            line_modes: Vec::new(),
            truck_stations: Vec::new(),
            rail_stations: Vec::new(),
            track_nodes: Vec::new(),
            ground_track: Vec::new(),
            signal_pairs: Vec::new(),
            track_laid: 0.0,
            refuse_rail_near: None,
            no_wagons: false,
            land_reads: 0,
            freight_roads: Vec::new(),
            bus_roads: Vec::new(),
            engine_running: 60_000,
            early_rail: false,
            rail_station_quote: None,
            ground: None,
            crossings: Vec::new(),
            refuse_track_near: None,
            structures: Vec::new(),
            replaced: Vec::new(),
            sold: Vec::new(),
            signals: Vec::new(),
            passenger_stations: 0,
            rival_depots: 0,
            depot_cost: None,
            depot_quotes: Vec::new(),
            station_cost: None,
            track_cost: None,
            track_per_metre: None,
            track_limit: None,
            rail_reach: None,
            rail_catchables: Default::default(),
            station_quotes: Vec::new(),
            touches: None,
            rail_depot_touches: 0,
            rail_link_touches: 0,
            owed: Vec::new(),
            month_every: None,
            month_at: None,
            line_profit: None,
            line_income: None,
            line_recent: None,
            no_road_from: None,
            houses: false,
            roads: Vec::new(),
            refuse_roads: 0,
            buses: None,
            trucks: None,
            wear_per_month: 0,
            lowest: 0,
            loans_taken: 0,
            actions: Vec::new(),
            next_id: 1,
        }
    }

    /// Its towns too small for a passenger train: a test of a cargo's
    /// railway alone.
    /// Its towns built up: town houses on every cell within 540 m of each
    /// town's middle, by its streets too and a row beyond the last, as the
    /// game's land read round run 57's stations; its streets 250 m apart,
    /// blocks a station fits in among the houses.
    fn built_up(&mut self) {
        self.houses = true;
        self.streets.clear();
        for town in self.towns.clone() {
            let (cx, cy) = (
                f64::from(town.pos.x) / 1000.0,
                f64::from(town.pos.y) / 1000.0,
            );
            for k in -2..=2 {
                let o = f64::from(k) * 250.0;
                for s in -5..5 {
                    let (a, b) = (f64::from(s) * 100.0, f64::from(s + 1) * 100.0);
                    self.streets
                        .push(street(pos(cx + o, cy + a), pos(cx + o, cy + b)));
                    self.streets
                        .push(street(pos(cx + a, cy + o), pos(cx + b, cy + o)));
                }
            }
        }
    }

    fn small_towns(&mut self) {
        for town in &mut self.towns {
            town.buildings = 120;
        }
    }

    fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    fn answer(&mut self, question: &AiQuestion) -> AiAnswer {
        if let AiQuestion::Route { from, to } = question {
            self.freight_roads.push((*from, *to));
        }
        self.land_reads += usize::from(matches!(question, AiQuestion::Land { .. }));
        match question {
            AiQuestion::Company => AiAnswer::Company(AiCompany {
                company: self.company,
                money: self.money,
                year: self.year,
                infrastructure: self.infrastructure,
                stations: BoundedVec::new(self.stations.clone()).unwrap(),
                depots: BoundedVec::new(self.depots.clone()).unwrap(),
                lines: BoundedVec::new(self.lines.clone()).unwrap(),
                vehicles: BoundedVec::new(self.vehicles.clone()).unwrap(),
                offers: BoundedVec::new(self.offers.clone()).unwrap(),
                loans: self.loans,
                owed: BoundedVec::new(self.owed.clone()).unwrap(),
                month: MONTH,
            }),
            AiQuestion::Towns => AiAnswer::Towns(BoundedVec::new(self.towns.clone()).unwrap()),
            AiQuestion::Streets { at, radius } => {
                let near: Vec<AiStreet> = self
                    .streets
                    .iter()
                    // As the game's octree: an edge passing within the
                    // radius, wherever its middle is.
                    .filter(|s| {
                        let (a, b, p) = (P::of(s.a), P::of(s.b), P::of(*at));
                        let (dx, dy) = (b.x - a.x, b.y - a.y);
                        let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / (dx * dx + dy * dy))
                            .clamp(0.0, 1.0);
                        (a.x + dx * t - p.x).hypot(a.y + dy * t - p.y) <= f64::from(*radius)
                    })
                    .cloned()
                    .collect();
                AiAnswer::Streets(BoundedVec::new(near).unwrap())
            }
            AiQuestion::Models { mode, cargo } if mode.as_str() == "TRUCK" => {
                if let Some(trucks) = &self.trucks {
                    return AiAnswer::Models(BoundedVec::new(trucks.clone()).unwrap());
                }
                // A truck for each cargo, named by it.
                let name = cargo.as_ref().map(|c| {
                    let file = c.as_str().rsplit('/').next().unwrap_or("");
                    format!("vehicle/truck/{}.mdl", file.split('.').next().unwrap_or(""))
                });
                AiAnswer::Models(
                    BoundedVec::new(if let Some(name) = name {
                        vec![AiModel {
                            model: Text::new(&name).unwrap(),
                            price: 25_000,
                            running: 6_000,
                            capacity: 12,
                            speed: 30,
                            lifespan: 20,
                            power: 0,
                            tractive: 0,
                            weight: 0,
                            length: 0,
                            electric: false,
                        }]
                    } else {
                        Vec::new()
                    })
                    .unwrap(),
                )
            }
            AiQuestion::Industries => {
                AiAnswer::Industries(BoundedVec::new(self.industries.clone()).unwrap())
            }
            // Open land, flat at 10 m unless the test shapes it; a street
            // of the world's marks the cells it passes near.
            AiQuestion::Land { at, cells, step } => {
                let (mut heights, mut flags) = (Vec::new(), Vec::new());
                for j in 0..*cells {
                    for i in 0..*cells {
                        let x = f64::from(at.x) / 1000.0 + f64::from(i) * f64::from(*step);
                        let y = f64::from(at.y) / 1000.0 + f64::from(j) * f64::from(*step);
                        let z = self.ground.map_or(10.0, |g| g(x, y));
                        #[allow(clippy::cast_possible_truncation)]
                        heights.push((z * 100.0).round() as i32);
                        let street = self.streets.iter().any(|s| {
                            let (a, b) = (P::of(s.a), P::of(s.b));
                            let (dx, dy) = (b.x - a.x, b.y - a.y);
                            let t = (((x - a.x) * dx + (y - a.y) * dy) / (dx * dx + dy * dy))
                                .clamp(0.0, 1.0);
                            (a.x + dx * t - x).hypot(a.y + dy * t - y) <= f64::from(*step) * 0.71
                        });
                        // A station of its stands on built ground.
                        let built = self.stations.iter().any(|s| {
                            let o = P::of(s.pos);
                            (o.x - x).hypot(o.y - y) <= 70.0 + f64::from(*step) * 0.71
                        });
                        let house = self.houses
                            && !built
                            && self.towns.iter().any(|t| {
                                let c = P::of(t.pos);
                                (c.x - x).abs() <= 540.0 && (c.y - y).abs() <= 540.0
                            });
                        flags.push(
                            if street { land::STREET } else { 0 }
                                | if built { land::BUILT } else { 0 }
                                | if house { land::BUILT | land::HOUSE } else { 0 },
                        );
                    }
                }
                AiAnswer::Land(AiLand {
                    heights: BoundedVec::new(heights).unwrap(),
                    flags: BoundedVec::new(flags).unwrap(),
                })
            }
            AiQuestion::Models { mode, cargo } if mode.as_str() == "TRAIN" => {
                // A wagon for each cargo, named by it.
                let carried = cargo.as_ref().map_or("planks".to_owned(), |c| {
                    let file = c.as_str().rsplit('/').next().unwrap_or("");
                    file.split('.').next().unwrap_or("").to_owned()
                });
                let wagon = AiModel {
                    model: Text::new(format!("vehicle/train/{carried}_wagon.mdl")).unwrap(),
                    price: 100_000,
                    running: 5_000,
                    capacity: 20,
                    speed: 60,
                    lifespan: 30,
                    power: 0,
                    tractive: 0,
                    weight: 12,
                    length: 120,
                    electric: false,
                };
                let engine = AiModel {
                    model: Text::new("vehicle/train/engine.mdl").unwrap(),
                    price: 1_500_000,
                    running: self.engine_running,
                    capacity: 0,
                    speed: 80,
                    lifespan: 30,
                    power: 600,
                    tractive: 120,
                    weight: 80,
                    length: 180,
                    electric: false,
                };
                // 1922 Mogul and bulk wagon from the train selection tests.
                let (engine, wagon) = if self.early_rail {
                    (
                        AiModel {
                            price: 1_434_299,
                            running: 239_050,
                            speed: 75,
                            power: 400,
                            tractive: 80,
                            weight: 122,
                            ..engine
                        },
                        AiModel {
                            price: 70_000,
                            running: 11_700,
                            capacity: 10,
                            speed: 80,
                            weight: 14,
                            ..wagon
                        },
                    )
                } else {
                    (engine, wagon)
                };
                // Stronger, but electric: no use on track without
                // catenary.
                let electric = AiModel {
                    model: Text::new("vehicle/train/electric.mdl").unwrap(),
                    power: 1_600,
                    electric: true,
                    ..engine.clone()
                };
                AiAnswer::Models(
                    BoundedVec::new(match cargo {
                        Some(_) if self.no_wagons => Vec::new(),
                        Some(_) => vec![wagon],
                        None => vec![electric, engine, wagon],
                    })
                    .unwrap(),
                )
            }
            AiQuestion::Route { from, to } | AiQuestion::BusRoute { from, to } => {
                if matches!(question, AiQuestion::BusRoute { .. }) {
                    self.bus_roads.push((*from, *to));
                }
                let length = self.road_map.map_or_else(
                    || {
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        let length = self.road_length.unwrap_or_else(|| {
                            P::of(*from).flat_distance(P::of(*to)).round() as u32
                        });
                        Some(length)
                    },
                    |f| f(*from, *to),
                );
                let joined = length.is_some()
                    && self.roads_join
                    && !self
                        .no_road_from
                        .is_some_and(|p| P::of(*from).flat_distance(P::of(p)) <= 100.0);
                AiAnswer::Route(AiRoute {
                    connected: joined,
                    edges: if joined { 40 } else { 0 },
                    length: if joined { length.unwrap() } else { 0 },
                })
            }
            AiQuestion::Models { cargo: None, .. } if self.buses.is_some() => {
                AiAnswer::Models(BoundedVec::new(self.buses.clone().unwrap()).unwrap())
            }
            AiQuestion::Models { .. } => AiAnswer::Models(
                BoundedVec::new(vec![
                    AiModel {
                        model: Text::new("vehicle/bus/cheap.mdl").unwrap(),
                        price: 20_000,
                        running: 9_000,
                        capacity: 18,
                        speed: 40,
                        lifespan: 20,
                        power: 0,
                        tractive: 0,
                        weight: 0,
                        length: 0,
                        electric: false,
                    },
                    AiModel {
                        model: Text::new("vehicle/bus/good.mdl").unwrap(),
                        price: 40_000,
                        running: 4_000,
                        capacity: 32,
                        speed: 55,
                        lifespan: 25,
                        power: 0,
                        tractive: 0,
                        weight: 0,
                        length: 0,
                        electric: false,
                    },
                ])
                .unwrap(),
            ),
            AiQuestion::RailPath { nodes, exit } => AiAnswer::RailPath(self.rail_path(nodes, exit)),
            AiQuestion::Verdict(payload) => {
                let action = Action::from_payload(payload).unwrap();
                if self.rival_depots > 0
                    && let Some((a, b)) = split_street(&action)
                {
                    // Another company's depot, just built there.
                    self.rival_depots -= 1;
                    self.split(a, b);
                }
                let mut verdict = self.verdict(&action);
                if let Action::BuildConstruction(b) = &action
                    && b.file.as_str() == "::/depots/rail/rail_depot.con"
                    && self.rail_depot_touches > 0
                {
                    self.rail_depot_touches -= 1;
                    verdict.collisions = verdict.collisions.max(1);
                }
                if matches!(action, Action::BuildRoad(_)) && self.refuse_roads > 0 {
                    self.refuse_roads -= 1;
                    verdict.ok = false;
                    verdict.messages =
                        BoundedVec::new(vec![Text::lossy("Construction Not Possible")]).unwrap();
                }
                if let Action::BuildTrack(track) = &action
                    && track.polyline.vertices.len() == 2
                    && P::of(track.polyline.vertices[0].pos)
                        .flat_distance(P::of(track.polyline.vertices[1].pos))
                        <= 160.0
                    && self.rail_link_touches > 0
                {
                    self.rail_link_touches -= 1;
                    verdict.ok = false;
                    verdict.messages = BoundedVec::new(vec![Text::lossy("Collision")]).unwrap();
                }
                if let Action::BuildConstruction(b) = &action
                    && b.file.as_str() == ROAD_DEPOT
                    && verdict.ok
                {
                    self.depot_quotes.push((b.transform.origin, verdict.cost));
                }
                if let Action::BuildConstruction(b) = &action
                    && b.file.as_str().contains("modular_terminal")
                    && verdict.ok
                {
                    self.station_quotes.push((b.transform.origin, verdict.cost));
                }
                AiAnswer::Verdict(verdict)
            }
        }
    }

    // Only the links actually laid and the signals actually seen count.
    fn rail_path(
        &self,
        nodes: &[Pos],
        exit: &(
            tpf3mp_proto::action::ResName,
            tpf3mp_proto::action::NewSignal,
        ),
    ) -> AiRailPath {
        let degree = |p| {
            self.ground_track
                .iter()
                .filter(|e| e.a == p || e.b == p)
                .count()
        };
        let ends = degree(nodes[0]);
        if !(2..=3).contains(&ends)
            || degree(*nodes.last().unwrap()) != ends
            || nodes[1..nodes.len() - 1].iter().any(|&p| degree(p) != 2)
        {
            return AiRailPath::Unknown;
        }
        let mut state = if ends == 2 {
            AiRailPath::Single
        } else {
            AiRailPath::Joined
        };
        for (i, w) in nodes.windows(2).enumerate() {
            let edge = EdgeEnds { a: w[0], b: w[1] };
            if !self.clear_ground(edge) {
                return AiRailPath::Unknown;
            }
            for pair in &self.signal_pairs {
                for e in pair
                    .edges
                    .iter()
                    .filter(|e| e.edge == edge || (e.edge.a == edge.b && e.edge.b == edge.a))
                {
                    if state != AiRailPath::Joined
                        || i + 2 != nodes.len()
                        || !pair.one_way
                        || pair.model != exit.0
                        || e.edge != edge
                        || e.add[..] != [exit.1]
                    {
                        return AiRailPath::Unknown;
                    }
                    state = AiRailPath::Signalled;
                }
            }
        }
        state
    }

    fn clear_ground(&self, edge: EdgeEnds) -> bool {
        let same = |e: &EdgeEnds| *e == edge || (e.a == edge.b && e.b == edge.a);
        self.ground_track.iter().filter(|e| same(e)).count() == 1
            && !self.signals.iter().any(|s| same(&s.edge.ends))
    }

    fn verdict(&self, action: &Action) -> AiVerdict {
        let ok = match action {
            Action::PlaceSignals(p) => {
                p.one_way
                    && p.edges.len() == 2
                    && p.edges.iter().all(|e| {
                        self.clear_ground(e.edge) && e.remove.is_empty() && e.add.len() == 1
                    })
            }
            // A signal on a track of the world's: both its ends nodes laid.
            Action::PlaceStop(stop) if stop.object == EdgeObjectKind::Signal => {
                self.track_node(stop.edge.ends.a).is_some()
                    && self.track_node(stop.edge.ends.b).is_some()
            }
            Action::PlaceStop(stop) => {
                let on = self
                    .streets
                    .iter()
                    .find(|s| s.a == stop.edge.ends.a && s.b == stop.edge.ends.b);
                let town = self.town_of(stop.at);
                on.is_some_and(|s| s.objects == 0) && town != self.refuse_stops_in
            }
            Action::BuildConstruction(build) if build.file.as_str().contains("/rail/") => {
                self.refuse_rail_near.is_none_or(|p| {
                    let o = build.transform.origin;
                    f64::from(o.x - p.x).hypot(f64::from(o.y - p.y)) > 600_000.0
                })
            }
            // As the game: a vertex on an existing node must find one, and
            // one splitting a street an empty street there.
            Action::BuildTrack(track)
                if self
                    .track_limit
                    .is_some_and(|n| track.polyline.links.len() > n) =>
            {
                false
            }
            Action::BuildTrack(track)
                if self.refuse_track_near.is_some_and(|p| {
                    track.polyline.vertices.iter().any(|v| {
                        f64::from(v.pos.x - p.x).hypot(f64::from(v.pos.y - p.y)) <= 300_000.0
                    })
                }) =>
            {
                false
            }
            Action::BuildTrack(track) => track.polyline.vertices.iter().all(|v| match &v.resolve {
                Resolve::Node(_) => self.track_node(v.pos).is_some(),
                Resolve::Split(e) => self
                    .streets
                    .iter()
                    .any(|s| s.a == e.ends.a && s.b == e.ends.b && s.objects == 0),
                Resolve::New => true,
            }),
            Action::BuildConstruction(build) => {
                // Its side of the street: the entrance's offset from origin.
                let [cos, sin, ..] = build.transform.basis;
                let side = (f64::from(sin), -f64::from(cos));
                let refused = self.refuse_depot_side.is_some_and(|s| {
                    // Side +1 of the grid's x streets puts the depot at
                    // +y: its -y axis then points down (0, -1).
                    (s > 0.0) == (side.1 < 0.0 || side.0 < 0.0)
                });
                // Its connection splits an empty street of the world's.
                let splits = build.connection.as_ref().is_some_and(|c| {
                    c.vertices.iter().any(|v| {
                        matches!(&v.resolve, Resolve::Split(e) if self.streets.iter().any(
                            |s| s.a == e.ends.a && s.b == e.ends.b && s.objects == 0))
                    })
                });
                !refused && splits
            }
            _ => true,
        };
        // A road depot as the game judges one: its street gone, refused as
        // apply.lua refuses the split; else "Collision" said of it, its own
        // street split for its entrance, and built, at its price there.
        let depot = matches!(action, Action::BuildConstruction(b) if b.file.as_str() == ROAD_DEPOT);
        let gone = depot
            && split_street(action)
                .is_some_and(|(a, b)| !self.streets.iter().any(|s| s.a == a && s.b == b));
        let cost = match action {
            Action::BuildConstruction(b) if b.file.as_str() == tpf3mp_ai::rail::STATION => {
                self.rail_station_quote.unwrap_or(10_000)
            }
            Action::BuildConstruction(b) if depot => {
                self.depot_cost.map_or(10_000, |f| f(b.transform.origin))
            }
            Action::BuildConstruction(b) if b.file.as_str().contains("modular_terminal") => {
                self.station_cost.map_or(10_000, |f| f(b.transform.origin))
            }
            Action::PlaceSignals(_) if self.track_per_metre.is_some() => 18_000,
            Action::BuildTrack(track) if self.track_per_metre.is_some() => {
                let v = &track.polyline.vertices;
                let length = track
                    .polyline
                    .links
                    .iter()
                    .map(|l| {
                        let at = |i| P::of(v[usize::from(i)].pos);
                        at(l.from).flat_distance(at(l.to))
                    })
                    .sum::<f64>();
                #[allow(clippy::cast_possible_truncation)]
                let quote = (length * self.track_per_metre.unwrap()).round() as i64;
                quote
            }
            Action::BuildTrack(_) => self.track_cost.unwrap_or(10_000),
            _ => 10_000,
        };
        let collisions = match action {
            Action::BuildConstruction(b) => self.touches.map_or(0, |f| f(b)),
            _ => 0,
        };
        let said = if gone {
            vec![SPLIT_GONE]
        } else if !ok || depot {
            vec!["Collision"]
        } else {
            Vec::new()
        };
        AiVerdict {
            ok,
            cost,
            messages: BoundedVec::new(said.into_iter().map(|m| Text::new(m).unwrap()).collect())
                .unwrap(),
            collisions,
        }
    }

    /// The street from `a` to `b` in two at its middle, as a depot's or a
    /// level crossing's split leaves it.
    fn split(&mut self, a: Pos, b: Pos) {
        let Some(k) = self.streets.iter().position(|s| s.a == a && s.b == b) else {
            return;
        };
        let old = self.streets.remove(k);
        for (from, to) in [(old.a, old.mid), (old.mid, old.b)] {
            let mut half = street(from, to);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                half.length = (P::of(from).flat_distance(P::of(to))) as u32;
            }
            half.template = old.template.clone();
            self.streets.push(half);
        }
    }

    fn track_node(&self, at: Pos) -> Option<usize> {
        self.track_nodes
            .iter()
            .position(|n| f64::from(n.x - at.x).hypot(f64::from(n.y - at.y)) <= 1_500.0)
    }

    fn town_of(&self, at: Pos) -> Option<u32> {
        self.towns
            .iter()
            .find(|t| f64::from(t.pos.x - at.x).hypot(f64::from(t.pos.y - at.y)) < 800_000.0)
            // An outlying district can have its own streets more than
            // 800 m from home. A stop on one still belongs to this town.
            .or_else(|| {
                self.towns.iter().find(|t| {
                    t.centres
                        .iter()
                        .any(|&p| P::of(p).flat_distance(P::of(at)) <= 260.0)
                })
            })
            .map(|t| t.id.0)
    }

    fn apply(&mut self, now: Instant, action: Action) {
        self.actions.push((now, action.clone()));
        match action {
            Action::CompanyOp(CompanyOp::Create { .. }) => self.company = Some(1),
            Action::Loan(op) => match *op {
                LoanOp::Take { offer, .. } => {
                    assert!(self.offers.contains(&offer), "an offer it was given");
                    self.offers.retain(|o| *o != offer);
                    self.money += offer.amount;
                    self.loans += 1;
                    self.loans_taken += 1;
                    let months = offer.duration / i64::from(MONTH);
                    self.owed.push(AiLoan {
                        terms: LoanTerms {
                            id: Some(i64::from(self.loans_taken)),
                            ..offer.clone()
                        },
                        remaining: offer.amount,
                        payment: tpf3mp_ai::money::payment(&offer, MONTH).unwrap(),
                        months_left: u32::try_from(months).unwrap(),
                    });
                }
                LoanOp::Repay { loan } => {
                    let k = self
                        .owed
                        .iter()
                        .position(|l| l.terms.id == loan.id && l.terms.amount == loan.amount)
                        .expect("a loan it owes");
                    let paid = self.owed.remove(k);
                    self.money -= paid.remaining;
                    self.loans -= 1;
                }
            },
            Action::PlaceSignals(pair) => {
                assert!(pair.one_way && pair.edges.len() == 2);
                self.signal_pairs.push(pair);
            }
            Action::PlaceStop(stop) if stop.object == EdgeObjectKind::Signal => {
                assert!(stop.one_way);
                self.signals.push(stop);
            }
            Action::PlaceStop(stop) => {
                let id = self.id();
                self.stations.push(AiStation {
                    id: StationId(id),
                    pos: stop.at,
                    terminals: 2,
                    waiting: 0,
                    ends: BoundedVec::default(),
                    reach: None,
                    catchables: BoundedVec::default(),
                });
                if let Some(s) = self
                    .streets
                    .iter_mut()
                    .find(|s| s.a == stop.edge.ends.a && s.b == stop.edge.ends.b)
                {
                    s.objects = 1;
                }
                self.money -= 10_000;
            }
            Action::BuildConstruction(build)
                if build.file.as_str().contains("modular_terminal") =>
            {
                let id = self.id();
                self.truck_stations.push(StationId(id));
                self.stations.push(AiStation {
                    id: StationId(id),
                    pos: build.transform.origin,
                    terminals: 1,
                    waiting: 0,
                    ends: BoundedVec::default(),
                    reach: None,
                    catchables: BoundedVec::default(),
                });
                self.money -= self
                    .station_cost
                    .filter(|_| self.trucks.is_some())
                    .map_or(60_000, |quote| quote(build.transform.origin));
            }
            Action::BuildConstruction(build)
                if build.file.as_str()
                    == "::/stations/rail/modular_station/modular_station.con" =>
            {
                // Its track modules' slots give its first and last module;
                // its ends lie at (10, 40 first - 20) and (10, 40 last + 20)
                // on its own axes.
                let slots: Vec<i64> = build
                    .params
                    .iter()
                    .filter_map(|p| {
                        let key = p.key.as_str();
                        let slot: i64 = key
                            .strip_prefix("modules[")?
                            .split(']')
                            .next()?
                            .parse()
                            .ok()?;
                        (key.ends_with(".name") && (8_400_500..8_402_500).contains(&slot))
                            .then_some(slot)
                    })
                    .collect();
                // Its track in its third row for cargo, 10 m across; in its
                // second for passengers, 5 m across.
                let passengers = slots.iter().all(|s| *s < 8_401_500);
                let (row, x) = if passengers {
                    (8_401_000, 5.0)
                } else {
                    (8_402_000, 10.0)
                };
                let js: Vec<i64> = slots.iter().map(|s| (s - row) / 10).collect();
                let (first, last) = (*js.iter().min().unwrap(), *js.iter().max().unwrap());
                let local = |lx: f64, ly: f64| place(&build.transform, lx, ly);
                #[allow(clippy::cast_precision_loss)]
                let ends = [
                    local(x, 40.0 * first as f64 - 20.0),
                    local(x, 40.0 * last as f64 + 20.0),
                ];
                if passengers {
                    self.passenger_stations += 1;
                }
                let id = self.id();
                self.rail_stations.push(StationId(id));
                self.track_nodes.extend(ends);
                self.stations.push(AiStation {
                    id: StationId(id),
                    pos: build.transform.origin,
                    terminals: 1,
                    waiting: 0,
                    ends: BoundedVec::new(
                        ends.iter()
                            .map(|e| AiEnd {
                                pos: *e,
                                open: true,
                            })
                            .collect(),
                    )
                    .unwrap(),
                    reach: self.rail_reach,
                    catchables: BoundedVec::new(
                        self.rail_catchables[(self.rail_stations.len() - 1) % 2].clone(),
                    )
                    .unwrap(),
                });
                self.money -= 230_000;
            }
            Action::BuildConstruction(build)
                if build.file.as_str() == "::/depots/rail/rail_depot.con" =>
            {
                let join = place(&build.transform, -2.2, -70.0);
                self.track_nodes.push(join);
                self.depots.push(AiDepot {
                    file: build.file,
                    at: build.transform.origin,
                    entrance: Some(join),
                    connected: false,
                });
                self.money -= 150_000;
            }
            Action::BuildTrack(track) => {
                let v = &track.polyline.vertices;
                for vertex in v.iter() {
                    match vertex.resolve {
                        Resolve::Node(_) => {
                            assert!(self.track_node(vertex.pos).is_some(), "a node there")
                        }
                        // A level crossing: the street in two at it.
                        Resolve::Split(e) => {
                            let k = self
                                .streets
                                .iter()
                                .position(|s| s.a == e.ends.a && s.b == e.ends.b)
                                .expect("the street it splits");
                            let old = self.streets.remove(k);
                            self.streets.push(street(old.a, vertex.pos));
                            self.streets.push(street(vertex.pos, old.b));
                            self.crossings.push(e.ends);
                            self.track_nodes.push(vertex.pos);
                        }
                        Resolve::New => self.track_nodes.push(vertex.pos),
                    }
                    let near = |p: Pos| {
                        f64::from(p.x - vertex.pos.x).hypot(f64::from(p.y - vertex.pos.y))
                            <= 1_500.0
                    };
                    for s in &mut self.stations {
                        let mut ends = s.ends.clone().into_inner();
                        for e in &mut ends {
                            if near(e.pos) {
                                e.open = false;
                            }
                        }
                        s.ends = BoundedVec::new(ends).unwrap();
                    }
                    for d in &mut self.depots {
                        if d.entrance.is_some_and(near) && d.file.as_str().contains("/rail/") {
                            d.connected = true;
                        }
                    }
                }
                for link in track.polyline.links.iter() {
                    self.structures.push(link.structure.clone());
                    let (a, b) = (v[usize::from(link.from)].pos, v[usize::from(link.to)].pos);
                    let len = f64::from(b.x - a.x).hypot(f64::from(b.y - a.y)) / 1000.0;
                    assert!(len <= 200.0, "an edge of {len} m");
                    if link.owned && link.structure == Structure::Ground {
                        self.ground_track.push(EdgeEnds { a, b });
                    }
                    self.track_laid += len;
                }
                #[allow(clippy::cast_possible_truncation)]
                let cost = (self.track_laid * 0.0) as i64 + 50_000;
                self.money -= cost;
            }
            Action::BuildConstruction(_) if self.drop_depots > 0 => self.drop_depots -= 1,
            Action::BuildConstruction(build) => {
                let [cos, sin, ..] = build.transform.basis;
                let o = build.transform.origin;
                #[allow(clippy::cast_possible_truncation)]
                let entrance = Pos {
                    x: o.x + (35.0 * f64::from(sin) / 1e6 * 1000.0) as i32,
                    y: o.y - (35.0 * f64::from(cos) / 1e6 * 1000.0) as i32,
                    z: o.z,
                };
                // The split's junction, which the refresh snaps the
                // entrance onto: 2 m from it. The street it splits is two.
                let connection = build.connection.unwrap();
                let junction = connection.vertices[0].pos;
                if let Resolve::Split(e) = &connection.vertices[0].resolve {
                    self.split(e.ends.a, e.ends.b);
                }
                let gap =
                    f64::from(junction.x - entrance.x).hypot(f64::from(junction.y - entrance.y));
                assert!((gap - 2_000.0).abs() < 2.0, "{gap}");
                self.depots.push(AiDepot {
                    file: build.file,
                    at: o,
                    entrance: Some(if self.snaps { junction } else { entrance }),
                    connected: self.snaps,
                });
                self.money -= self
                    .depot_cost
                    .filter(|_| self.trucks.is_some())
                    .map_or(120_000, |quote| quote(o));
            }
            Action::CreateLine(create) => {
                let id = self.id();
                self.line_modes.push((LineId(id), create.line.modes[0]));
                // As the game: a truck line loads its cargo (planks, type
                // 13) at its first stop, or its trucks are useless; a bus
                // line its passengers (type 0) everywhere.
                let rules: Vec<Vec<bool>> = create
                    .line
                    .stops
                    .iter()
                    .map(|s| s.rules.load.iter().copied().collect())
                    .collect();
                if create.line.modes[0] == 4 {
                    assert_eq!(
                        create.line.stops.len(),
                        2,
                        "a loading point without its buyer"
                    );
                    // It loads at the industry's own station, at its output
                    // terminal (the second of two) alone, and unloads at a
                    // truck station of its own, of one terminal, or at the
                    // own station of the industry it feeds.
                    let industry_station =
                        |id: StationId| self.industries.iter().any(|i| i.station == Some(id));
                    assert!(industry_station(create.line.stops[0].group));
                    assert_eq!(create.line.stops[0].terminal.terminal, 1);
                    assert!(create.line.stops[0].alternatives.is_empty());
                    assert!(
                        self.truck_stations.contains(&create.line.stops[1].group)
                            || industry_station(create.line.stops[1].group)
                    );
                    assert_eq!(create.line.stops[1].terminal.terminal, 0);
                    assert!(create.line.stops[1].alternatives.is_empty());
                    // Passengers everywhere, as the game's line window
                    // loads them; the cargo at its maker only. Its stops
                    // wait as a road stop's in the line window.
                    assert!(rules[0].iter().skip(1).any(|l| *l), "{rules:?}");
                    assert_eq!(rules[0].first(), Some(&true), "{rules:?}");
                    assert!(
                        rules[1].iter().enumerate().all(|(i, l)| *l == (i == 0)),
                        "{rules:?}"
                    );
                    assert!(!create.line.custom_filters);
                    for stop in create.line.stops.iter() {
                        assert_eq!(
                            (stop.max_wait, stop.max_extra_wait),
                            (600_000_000, 30_000_000)
                        );
                        assert!(
                            stop.rules.destroy_for_config_change && stop.rules.destroy_for_refresh
                        );
                    }
                } else if create.line.modes[0] == 7 {
                    // A train loads its cargo at the first rail station and
                    // passengers where it may; it unloads at the second.
                    assert!(
                        create
                            .line
                            .stops
                            .iter()
                            .all(|s| self.rail_stations.contains(&s.group))
                    );
                    // Or passengers alone, both ways.
                    let passengers = rules.iter().all(|r| r == &[true]);
                    assert!(
                        passengers || rules[0].iter().skip(1).any(|l| *l),
                        "{rules:?}"
                    );
                    assert!(
                        passengers || rules[1].iter().enumerate().all(|(i, l)| *l == (i == 0)),
                        "{rules:?}"
                    );
                } else {
                    assert!(rules.iter().all(|r| r == &[true]), "{rules:?}");
                    // A bus waits at its stops as the game's line window has
                    // it: one that waited none left before anyone boarded,
                    // and no AI bus line carried anyone (run 41).
                    for stop in create.line.stops.iter() {
                        assert_eq!(
                            (stop.max_wait, stop.max_extra_wait),
                            (600_000_000, 30_000_000),
                            "a bus stop's waits"
                        );
                    }
                }
                self.lines.push(AiLine {
                    id: LineId(id),
                    name: Text::lossy(create.name.as_str()),
                    stops: BoundedVec::new(create.line.stops.iter().map(|s| s.group).collect())
                        .unwrap(),
                    vehicles: BoundedVec::default(),
                    load: 0,
                    waiting: 0,
                    profit: 0,
                    income: None,
                    recent: None,
                    problems: 0,
                    round: 0,
                });
            }
            Action::BuyVehicle(buy) => {
                if buy.depot.file.as_str().contains("/rail/") {
                    // A steam engine first, then its wagons.
                    assert_eq!(buy.consist[0].model.as_str(), "vehicle/train/engine.mdl");
                    assert!(buy.consist.len() >= 2);
                    assert!(
                        buy.consist
                            .iter()
                            .skip(1)
                            .all(|p| p.model.as_str().contains("wagon"))
                    );
                    assert_eq!(buy.groups.len(), buy.consist.len());
                }
                let id = self.id();
                self.vehicles.push(AiVehicle {
                    id: VehicleId(id),
                    line: None,
                    model: buy.consist[0].model.clone(),
                    worn: 0,
                    idle: true,
                    age: 0,
                });
                self.money -= self
                    .trucks
                    .as_ref()
                    .and_then(|trucks| trucks.iter().find(|m| m.model == buy.consist[0].model))
                    .map_or(30_000, |m| m.price);
            }
            Action::AssignLine(assign) => {
                let line = assign.line.unwrap();
                // As the game: a vehicle runs only a line of its mode.
                let mode = self
                    .line_modes
                    .iter()
                    .find(|(id, _)| *id == line)
                    .map(|(_, m)| *m);
                if self.refuse_after.is_some_and(|(kind, count)| {
                    mode == Some(kind)
                        && self
                            .lines
                            .iter()
                            .any(|l| l.id == line && l.vehicles.len() >= count)
                }) {
                    return;
                }
                for v in assign.vehicles.iter() {
                    let vehicle = self.vehicles.iter().find(|x| x.id == *v).unwrap();
                    let want = if vehicle.model.as_str().contains("truck") {
                        4
                    } else if vehicle.model.as_str().contains("train") {
                        7
                    } else {
                        3
                    };
                    assert_eq!(mode, Some(want), "{vehicle:?} on {line:?}");
                }
                for v in assign.vehicles.iter() {
                    if let Some(vehicle) = self.vehicles.iter_mut().find(|x| x.id == *v) {
                        vehicle.line = Some(line);
                        vehicle.idle = false;
                    }
                    if let Some(l) = self.lines.iter_mut().find(|l| l.id == line) {
                        let mut list = l.vehicles.clone().into_inner();
                        list.push(*v);
                        l.vehicles = BoundedVec::new(list).unwrap();
                    }
                }
            }
            // The vehicle window's replace: the same vehicle, new.
            Action::ReplaceVehicle(replace) => {
                let v = self
                    .vehicles
                    .iter_mut()
                    .find(|v| v.id == replace.vehicle)
                    .expect("a vehicle of its own");
                assert!(replace.consist.iter().all(|p| p.kept.is_none()));
                v.model = replace.consist[0].part.model.clone();
                v.worn = 0;
                self.replaced.push(replace.vehicle);
                self.money -= 25_000;
            }
            Action::SellVehicle { vehicles } => {
                for id in vehicles.iter() {
                    assert!(self.vehicles.iter().any(|v| v.id == *id), "its own");
                    self.vehicles.retain(|v| v.id != *id);
                    for l in &mut self.lines {
                        let list: Vec<VehicleId> =
                            l.vehicles.iter().copied().filter(|v| v != id).collect();
                        l.vehicles = BoundedVec::new(list).unwrap();
                    }
                    self.sold.push(*id);
                }
                self.money += 10_000;
            }
            Action::EditLine(edit) if edit.change == LineChange::Delete => {
                assert!(
                    self.vehicles.iter().all(|v| v.line != Some(edit.line)),
                    "a line deleted with its vehicles on it"
                );
                self.lines.retain(|l| l.id != edit.line);
            }
            Action::BuildRoad(road) => {
                self.money -= 20_000;
                self.roads.push(road);
            }
            other => panic!("the brain sent {other:?}"),
        }
    }

    /// The game's months as they fall due in play: each loan's payment
    /// taken, what each line earns in a month paid in, its year's profit
    /// as it says, and its vehicles a month older.
    fn month(&mut self, now: Instant) {
        let Some(every) = self.month_every else {
            return;
        };
        let at = *self.month_at.get_or_insert(now);
        if now.saturating_duration_since(at) < every {
            return;
        }
        self.month_at = Some(now);
        for loan in &mut self.owed {
            self.money -= instalment(loan);
        }
        let before = self.owed.len();
        self.owed.retain(|l| l.remaining > 0);
        self.loans -= u8::try_from(before - self.owed.len()).unwrap();
        if let Some(profit) = self.line_profit {
            for line in &mut self.lines {
                let running = self.vehicles.iter().any(|v| v.line == Some(line.id));
                line.profit = if running { profit(line) } else { 0 };
                self.money += line.profit / 12;
            }
        }
        if let Some(income) = self.line_income {
            for line in &mut self.lines {
                line.income = Some(income(line));
            }
        }
        if let Some(recent) = self.line_recent {
            for line in &mut self.lines {
                line.recent = Some(recent(line));
            }
        }
        for v in &mut self.vehicles {
            v.worn += self.wear_per_month;
        }
        self.lowest = self.lowest.min(self.money);
    }

    fn lines_with_buses(&self, buses: usize) -> usize {
        self.lines
            .iter()
            .filter(|l| {
                self.vehicles
                    .iter()
                    .filter(|v| v.line == Some(l.id))
                    .count()
                    >= buses
            })
            .count()
    }
}

const GRAIN: &str = "::/cargos/grain/grain.cargo";
const PLANKS: &str = "::/cargos/planks/planks.cargo";

/// An industry at (x, y) metres, taking `inputs` and making `outputs`
/// (cargo, made over the last year).
fn industry(name: &str, x: f64, y: f64, inputs: &[&str], outputs: &[(&str, u32)]) -> AiIndustry {
    // Its own station's id, from its place.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let station = StationId(10_000 + (x.abs() + y.abs()) as u32);
    AiIndustry {
        name: Text::new(name).unwrap(),
        pos: pos(x, y),
        station: Some(station),
        terminals: 2,
        inputs: BoundedVec::new(inputs.iter().map(|c| Text::new(*c).unwrap()).collect()).unwrap(),
        stock_list: None,
        input_room: BoundedVec::default(),
        outputs: BoundedVec::new(
            outputs
                .iter()
                .map(|(c, n)| AiOutput {
                    cargo: Text::new(*c).unwrap(),
                    index: match *c {
                        GRAIN => 7,
                        PLANKS => 13,
                        _ => 9,
                    },
                    per_year: *n,
                    most: *n,
                    shipped: None,
                    delivery_seconds: Some(2_250),
                    stock: None,
                })
                .collect(),
        )
        .unwrap(),
        water: false,
        carried: 0,
        shipped: 0,
    }
}

/// A sawmill in Didcot's south-west, a grain farm in its north-west and a
/// livestock farm that takes grain in its north-east, and a quarry by Ely.
fn mills() -> Vec<AiIndustry> {
    vec![
        industry("Witney Sawmill", -300.0, -200.0, &[], &[(PLANKS, 120)]),
        industry("Witney Farm", -400.0, 300.0, &[], &[(GRAIN, 120)]),
        industry("Clun Livestock Farm", 450.0, 350.0, &[GRAIN], &[]),
        industry(
            "Ely Quarry",
            5_000.0,
            300.0,
            &[],
            &[("::/cargos/stone/stone.cargo", 90)],
        ),
    ]
}

/// Ely's commercial buildings take `limit` planks a year, `supply` of them
/// supplied, at `at`.
fn ely_needs_planks(world: &mut World, supply: u32, limit: u32, at: Pos) {
    world.towns[1].needs = BoundedVec::new(vec![AiNeed {
        cargo: Text::new(PLANKS).unwrap(),
        supply,
        limit,
        at,
    }])
    .unwrap();
}

/// Independent ledger. The last instalment settles rounding on both
/// principal and interest. Principal alone reduces the outstanding debt.
fn instalment(loan: &mut AiLoan) -> i64 {
    let months = loan.terms.duration / i64::from(MONTH);
    let principal = (loan.terms.amount + months / 2) / months;
    let last = loan.months_left == 1;
    let total =
        loan.terms.amount + (loan.terms.amount * loan.terms.percentage + 500_000) / 1_000_000;
    let charge = if last {
        total - loan.payment * (months - 1)
    } else {
        loan.payment
    };
    loan.remaining = if last { 0 } else { loan.remaining - principal };
    loan.months_left -= 1;
    charge
}

fn loan(kind: &str, amount: i64) -> LoanTerms {
    LoanTerms {
        kind: Text::new(kind).unwrap(),
        amount,
        duration: 48 * i64::from(MONTH),
        percentage: 50_000,
        birth_day: None,
        cooldown_until: None,
        last_pay_day: None,
        times_paid: None,
        id: None,
    }
}

fn street(a: Pos, b: Pos) -> AiStreet {
    AiStreet {
        a,
        b,
        mid: Pos {
            x: (a.x + b.x) / 2,
            y: (a.y + b.y) / 2,
            z: (a.z + b.z) / 2,
        },
        template: Text::new("::/street/town_small.street_template").unwrap(),
        length: 100,
        owned: false,
        objects: 0,
        structure: false,
        company_junction: false,
    }
}

fn seat() -> PlayerId {
    PlayerId::ai_seat(&RoomId(FixedBytes([4; 16])), 0)
}

/// Plays `brain` against `world` for `time` of simulated play: every
/// question answered at once, every action applied at once.
fn play(brain: &mut Brain, world: &mut World, start: Instant, time: Duration) -> Instant {
    play_with_clock(brain, world, start, time, 100)
}

/// Change the pace reported to the brain. Keep the fixture's manual
/// account and travel observations until the test changes them.
fn play_with_clock(
    brain: &mut Brain,
    world: &mut World,
    start: Instant,
    time: Duration,
    speed: u16,
) -> Instant {
    let mut now = start;
    let end = start + time;
    while now < end {
        world.month(now);
        while let Some(out) = brain.poll(now, speed) {
            match out {
                Out::Ask(question) => {
                    let answer = world.answer(&question);
                    if let Some(Out::Act(payload)) = brain.answered(Ok(answer), now) {
                        world.apply(now, Action::from_payload(&payload).unwrap());
                    }
                }
                Out::Act(payload) => world.apply(now, Action::from_payload(&payload).unwrap()),
            }
        }
        now += STEP;
    }
    now
}

#[test]
fn a_normal_ai_founds_its_company_and_runs_buses_in_a_town() {
    let mut world = World::new();
    let mut brain = Brain::new(seat(), "Rossi Transport", AiDifficulty::Normal, None);
    let start = Instant::now();
    play(&mut brain, &mut world, start, Duration::from_secs(600));
    assert_eq!(world.company, Some(1), "it founded its company first");
    assert!(matches!(
        world.actions[0].1,
        Action::CompanyOp(CompanyOp::Create { .. })
    ));
    // One bus to start: more only as the line runs full.
    assert!(
        world.lines_with_buses(1) >= 1 && world.lines_with_buses(2) == 0,
        "a line with its one bus: {:?}",
        world.lines
    );
    let stops = world.lines[0].stops.len();
    assert!((2..=3).contains(&stops), "{stops} stops");
    assert!(
        world.depots.iter().any(|d| d.connected),
        "its depot reaches the street"
    );
    // Normal weighs capacity and speed for the money.
    assert!(
        world
            .vehicles
            .iter()
            .all(|v| v.model.as_str() == "vehicle/bus/good.mdl")
    );
    // Never faster than its hands.
    for pair in world.actions.windows(2) {
        assert!(
            pair[1].0 - pair[0].0 >= Duration::from_secs(5),
            "{:?}",
            pair[1].0 - pair[0].0
        );
    }
    let said = brain.take_said();
    assert!(
        said.iter().any(|l| l.starts_with("opened a bus line in")),
        "{said:?}"
    );
}

#[test]
fn an_easy_ai_is_slower_buys_the_cheapest_bus_and_runs_one() {
    let mut world = World::new();
    let mut brain = Brain::new(seat(), "Novak Transit", AiDifficulty::Easy, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    assert!(world.lines_with_buses(1) >= 1);
    assert!(
        world
            .vehicles
            .iter()
            .all(|v| v.model.as_str() == "vehicle/bus/cheap.mdl")
    );
    assert_eq!(world.loans, 1, "Easy borrows once, the small loan");
    assert!(world.offers.iter().any(|o| o.kind.as_str() == "Large"));
    for pair in world.actions.windows(2) {
        assert!(pair[1].0 - pair[0].0 >= Duration::from_secs(20));
    }
    assert!(world.lines[0].stops.len() == 2, "Easy stops twice");
}

#[test]
fn an_ai_plans_its_next_line_one_look_after_the_last_not_two() {
    // Run 57: Normal's Lindqvist Lines planned something new every 4
    // minutes, twice its 2 between looks: its rest waited one look, then
    // its look's answer waited another before the survey it led to.
    let mut world = World::new();
    // Money for a second town's line as it reckons one: stops, a depot, a bus.
    world.money = 1_500_000;
    let mut brain = Brain::new(seat(), "Lindqvist Lines", AiDifficulty::Normal, None);
    let mut now = Instant::now();
    // From its first line's bus put on, the line done, to its next plan.
    let (mut opened, mut next) = (None, None);
    for _ in 0..900 {
        now = play(&mut brain, &mut world, now, Duration::from_secs(1));
        for line in brain.take_said() {
            if opened.is_none() && line.starts_with("runs ") {
                opened = Some(now);
            } else if opened.is_some() && next.is_none() && line.starts_with("plans ") {
                next = Some(now);
            }
        }
        if next.is_some() {
            break;
        }
    }
    let (opened, next) = (opened.expect("a line"), next.expect("a next plan"));
    let gap = next - opened;
    let look = tpf3mp_ai::profile::Profile::of(AiDifficulty::Normal).think_every;
    assert!(gap <= look + Duration::from_secs(10), "{gap:?}");
}

#[test]
fn a_towns_line_is_begun_only_with_its_stops_depot_and_bus_in_hand() {
    // Runs 72 and 73: a town's line opened with 150,000 to spend, its stops
    // and depot built, and no money left for a bus.
    let mut world = World::new();
    world.offers = Vec::new();
    world.money = 300_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(600),
    );
    let said = brain.take_said();
    assert!(said.iter().any(|l| l == "waits for money"), "{said:?}");
    assert!(
        world.lines.is_empty() && world.stations.is_empty(),
        "{said:?}"
    );
    // With what its stops, a depot and its bus are reckoned at: a line.
    let mut world = World::new();
    world.offers = Vec::new();
    world.money = 400_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(600),
    );
    assert_eq!(world.lines_with_buses(1), 1, "{:?}", brain.take_said());
}

#[test]
fn a_hard_ai_serves_town_after_town_while_its_money_lasts() {
    let mut world = World::new();
    // Loans that stretch to a second town's line as it reckons one: its
    // stops, a depot, a bus.
    world.offers = vec![loan("Small", 1_000_000), loan("Large", 2_000_000)];
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    assert_eq!(world.lines_with_buses(1), 2, "both towns, a bus each");
    // Right after founding, the loan at the least interest: of the
    // stand-in's two at 5 %, neither lending what its first lines need, the
    // smaller (`money::start_loan`).
    assert!(
        matches!(&world.actions[1].1, Action::Loan(op)
            if matches!(&**op, LoanOp::Take { offer, .. } if offer.kind.as_str() == "Small")),
        "Hard borrows the cheapest loan right after founding"
    );
    let memo = brain.memo();
    assert!(
        tpf3mp_ai::brain::serves(&memo, TownId(1)) && tpf3mp_ai::brain::serves(&memo, TownId(2))
    );
}

#[test]
fn a_refused_depot_tries_the_other_side_and_a_refused_town_is_left_for_another() {
    let mut world = World::new();
    world.refuse_depot_side = Some(1.0);
    world.refuse_stops_in = Some(1);
    let mut brain = Brain::new(seat(), "Moreau Rail", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(600),
    );
    // Didcot (town 1) refuses every stop: it serves Ely instead.
    assert_eq!(world.lines.len(), 1);
    assert!(world.lines[0].name.as_str().starts_with("Ely"));
    assert!(world.depots.iter().all(|d| d.connected));
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l.contains("gave up on a bus line in Didcot")),
        "{said:?}"
    );
}

#[test]
fn a_new_driver_carries_on_from_the_memo() {
    let mut world = World::new();
    // Money for a second town's line as it reckons one: stops, a depot, a bus.
    world.money = 1_500_000;
    let mut first = Brain::new(seat(), "Rossi Transport", AiDifficulty::Normal, None);
    // Long enough for one line, before its next look.
    play(
        &mut first,
        &mut world,
        Instant::now(),
        Duration::from_secs(100),
    );
    let memo = first.memo();
    let lines = world.lines.len();
    assert_eq!(lines, 1);
    // The next driver's brain knows the town it serves and does not start
    // there again.
    let mut second = Brain::new(seat(), "Rossi Transport", AiDifficulty::Normal, Some(&memo));
    play(
        &mut second,
        &mut world,
        Instant::now(),
        Duration::from_secs(600),
    );
    assert!(world.lines.len() > lines, "a new town");
    let names: Vec<&str> = world.lines.iter().map(|l| l.name.as_str()).collect();
    let mut unique = names.clone();
    unique.dedup();
    assert_eq!(names, unique, "no town twice: {names:?}");
}

#[test]
fn without_money_it_waits_and_asks_nothing_dear() {
    let mut world = World::new();
    world.money = 50_000;
    world.offers.clear();
    let mut brain = Brain::new(seat(), "Okafor Freight", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(300),
    );
    assert_eq!(
        world.actions.len(),
        1,
        "only its founding: {:?}",
        world.actions.len()
    );
    assert!(brain.take_said().iter().any(|l| l == "waits for money"));
}

#[test]
fn a_depot_that_does_not_reach_the_street_ends_the_line_before_it_opens() {
    let mut world = World::new();
    world.snaps = false;
    let mut brain = Brain::new(seat(), "Rossi Transport", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(120),
    );
    assert!(!world.depots.is_empty(), "it built a depot");
    assert!(
        world.lines.is_empty(),
        "no line without a depot on the street"
    );
    assert!(
        !world
            .actions
            .iter()
            .any(|(_, a)| matches!(a, Action::BuildRoad(_))),
        "and no road of its own onto the depot's entrance"
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l == "its depot did not reach the street"),
        "{said:?}"
    );
}

#[test]
fn stops_a_project_left_behind_do_not_make_their_town_served_and_are_taken_up() {
    let mut world = World::new();
    // Its company, with money, and a stop in Didcot (town 1) on no line.
    world.company = Some(1);
    world.money = 5_000_000;
    world.stations.push(AiStation {
        id: StationId(900),
        pos: pos(20.0, 30.0),
        terminals: 2,
        waiting: 0,
        ends: BoundedVec::default(),
        reach: None,
        catchables: BoundedVec::default(),
    });
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(60),
    );
    assert!(
        world
            .lines
            .first()
            .is_some_and(|l| l.name.as_str().starts_with("Didcot")),
        "Hard's best town is still Didcot: {:?}",
        world.lines
    );
    // And its line takes the stop up instead of building another there.
    assert!(
        world.lines[0].stops.contains(&StationId(900)),
        "{:?}",
        world.lines[0].stops
    );
    assert!(
        brain
            .take_said()
            .iter()
            .any(|l| l == "takes up a stop of its own for a bus line in Didcot")
    );
}

/// The street a depot build splits.
fn split_street(action: &Action) -> Option<(Pos, Pos)> {
    let Action::BuildConstruction(build) = action else {
        return None;
    };
    build
        .connection
        .as_ref()?
        .vertices
        .iter()
        .find_map(|v| match &v.resolve {
            Resolve::Split(e) => Some((e.ends.a, e.ends.b)),
            _ => None,
        })
}

#[test]
fn a_depot_no_game_built_is_not_tried_again_on_the_same_street() {
    let mut world = World::new();
    world.drop_depots = 1;
    let mut brain = Brain::new(seat(), "Rossi Transport", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(120),
    );
    let tried: Vec<(Pos, Pos)> = world
        .actions
        .iter()
        .filter_map(|(_, a)| split_street(a))
        .collect();
    assert!(tried.len() >= 2, "{tried:?}");
    assert_ne!(tried[0], tried[1], "the next street, not its other side");
    assert!(world.depots.iter().any(|d| d.connected));
    assert!(!world.lines.is_empty(), "and its line opened");
}

#[test]
fn a_depot_never_splits_a_companys_street_or_one_at_a_companys_junction() {
    for junction in [false, true] {
        let mut world = World::new();
        for street in &mut world.streets {
            if junction {
                street.company_junction = true;
            } else {
                street.owned = true;
            }
        }
        let mut brain = Brain::new(seat(), "Rossi Transport", AiDifficulty::Hard, None);
        play(
            &mut brain,
            &mut world,
            Instant::now(),
            Duration::from_secs(120),
        );
        assert!(
            !world
                .actions
                .iter()
                .any(|(_, a)| matches!(a, Action::BuildConstruction(_))),
            "no depot there (junction {junction})"
        );
        let said = brain.take_said();
        assert!(
            said.iter().any(|l| l == "found no place for a depot"),
            "{said:?}"
        );
    }
}

/// What it said of refused depot placements.
fn depot_refusals(said: &[String]) -> Vec<&String> {
    said.iter()
        .filter(|l| l.starts_with("a depot placement was refused"))
        .collect()
}

#[test]
fn a_depot_whose_street_another_company_split_reads_the_streets_again() {
    // As in one town in runs 29 to 37: the other AI's depot split the
    // street this one chose after it read the streets. Both sides of that
    // street were refused, the game finding no edge to split.
    let mut world = World::new();
    world.rival_depots = 1;
    let mut brain = Brain::new(seat(), "Lindqvist Lines", AiDifficulty::Normal, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(120),
    );
    let said = brain.take_said();
    let refused = depot_refusals(&said);
    assert_eq!(refused.len(), 1, "one refusal, then a fresh read: {said:?}");
    assert!(
        refused[0].contains("no Street edge to split"),
        "{refused:?}"
    );
    assert!(world.depots.iter().any(|d| d.connected), "{said:?}");
    assert!(
        world.lines_with_buses(1) >= 1,
        "and its line runs: {said:?}"
    );
}

#[test]
fn a_depot_goes_where_it_is_cheapest_of_several_priced() {
    // A depot clears the houses in its way: in the fixture's towns the
    // same depot cost 207,000 on open ground and over a million among
    // houses. Here its price varies from place to place.
    let mut world = World::new();
    world.depot_cost = Some(|o| {
        200_000 + i64::from((o.x / 1000).rem_euclid(97) + (o.y / 1000).rem_euclid(89)) * 3_000
    });
    let mut brain = Brain::new(seat(), "Lindqvist Lines", AiDifficulty::Normal, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(120),
    );
    let said = brain.take_said();
    let built = world.depots.first().expect("a depot").at;
    let quotes = &world.depot_quotes;
    assert!(quotes.len() >= 2, "several priced: {quotes:?}");
    let cheapest = quotes.iter().map(|(_, c)| *c).min().unwrap();
    let paid = quotes.iter().find(|(at, _)| *at == built).map(|(_, c)| *c);
    assert_eq!(paid, Some(cheapest), "the cheapest: {quotes:?}");
    assert!(
        said.iter()
            .any(|l| l.starts_with(&format!("builds its depot for {cheapest}"))),
        "{said:?}"
    );
}

#[test]
fn a_truck_lines_depot_stands_by_the_industry_it_loads_at() {
    // A sawmill between the towns, on a road of its own: its depot by it,
    // not in the district its planks go to, among houses (run 33).
    let mut world = World::new();
    world.industries = vec![industry(
        "Witney Sawmill",
        2_500.0,
        0.0,
        &[],
        &[(PLANKS, 120)],
    )];
    for k in 0..4 {
        let x = 2_300.0 + f64::from(k) * 100.0;
        world
            .streets
            .push(street(pos(x, 40.0), pos(x + 100.0, 40.0)));
    }
    ely_needs_planks(&mut world, 0, 60, pos(5_320.0, -280.0));
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    let said = brain.take_said();
    assert!(
        world.line_modes.iter().any(|(_, m)| *m == 4),
        "a truck line: {said:?}"
    );
    let near = |d: &&AiDepot| P::of(d.at).flat_distance(P::of(pos(2_500.0, 0.0))) <= 300.0;
    assert!(
        world.depots.iter().any(|d| near(&d)),
        "a depot by the sawmill: {:?}",
        world.depots.iter().map(|d| d.at).collect::<Vec<_>>()
    );
}

#[test]
fn it_carries_cargo_by_truck_to_a_town_that_needs_it() {
    let mut world = World::new();
    world.industries = mills();
    ely_needs_planks(&mut world, 0, 60, pos(5_320.0, -280.0));
    // Trucks by default. Long enough for its trucks to leave its depot a
    // share of a round apart.
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_800),
    );
    // Buses in a town first, then the planks by truck, in turn.
    let trucks: Vec<LineId> = world
        .line_modes
        .iter()
        .filter(|(_, m)| *m == 4)
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(trucks.len(), 1, "one truck line: {:?}", world.line_modes);
    assert!(
        world.line_modes.iter().any(|(_, m)| *m == 3),
        "and bus lines"
    );
    let line = world.lines.iter().find(|l| l.id == trucks[0]).unwrap();
    assert_eq!(line.stops.len(), 2, "the sawmill and the town");
    assert_eq!(
        Some(line.stops[0]),
        world.industries[0].station,
        "the sawmill's own station"
    );
    let unload = world
        .stations
        .iter()
        .find(|s| s.id == line.stops[1])
        .expect("a truck station of its own");
    let (dx, dy) = (
        f64::from(unload.pos.x) / 1000.0 - 5_320.0,
        f64::from(unload.pos.y) / 1000.0 + 280.0,
    );
    assert!(
        dx.hypot(dy) <= 180.0,
        "by the district that takes planks: {dx} {dy}"
    );
    assert_eq!(line.name.as_str(), "Witney Sawmill planks");
    let on_it: Vec<&AiVehicle> = world
        .vehicles
        .iter()
        .filter(|v| v.line == Some(trucks[0]))
        .collect();
    // 60 planks a year over 5.6 km: a truck makes about one round of it a
    // year, so it opens with as many as a line opens with at most.
    assert_eq!(on_it.len(), 4, "the trucks its cargo needs to start");
    assert!(
        on_it
            .iter()
            .all(|v| v.model.as_str() == "vehicle/truck/planks.mdl")
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l == "opened a truck line carrying planks from Witney Sawmill to Ely"),
        "{said:?}"
    );
    // Its trucks leave a share of a round apart, and it looks to its next
    // line meanwhile: run 68, a year of the game waiting on four trucks.
    let first = said
        .iter()
        .position(|l| l.contains("runs 1 truck(s)") && l.ends_with("3 more to follow"))
        .unwrap_or_else(|| panic!("{said:?}"));
    assert!(
        said[first..].iter().any(|l| l.starts_with("weighs")
            || l.starts_with("plans")
            || l.starts_with("found no")),
        "{said:?}"
    );
    // No town takes grain or stone: never planned, the livestock farm that
    // takes grain notwithstanding.
    assert!(
        !said
            .iter()
            .any(|l| l.contains("grain") || l.contains("stone")),
        "{said:?}"
    );
}

#[test]
fn it_carries_nothing_a_town_is_supplied_with_enough_of() {
    let mut world = World::new();
    world.industries = mills();
    ely_needs_planks(&mut world, 55, 60, pos(5_320.0, -280.0));
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    brain.carry_cargo(true);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(300),
    );
    assert!(world.line_modes.iter().all(|(_, m)| *m == 3), "buses only");
    assert!(
        brain
            .take_said()
            .iter()
            .any(|l| l == "found no cargo to carry")
    );
}

#[test]
fn a_cargo_no_road_joins_is_left_and_too_far_for_easy() {
    let mut world = World::new();
    world.industries = mills();
    ely_needs_planks(&mut world, 0, 60, pos(5_320.0, -280.0));
    world.roads_join = false;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    brain.carry_cargo(true);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(300),
    );
    assert!(world.line_modes.iter().all(|(_, m)| *m == 3), "buses only");
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l == "found no cargo it can carry by road"),
        "{said:?}"
    );

    // A town 4.4 km off: within Hard's reach, beyond Easy's 4 km.
    let mut world = World::new();
    world.industries = mills();
    ely_needs_planks(&mut world, 0, 60, pos(4_050.0, 350.0));
    // Its first line settles within a month: Easy opens one at a time.
    world.month_every = Some(Duration::from_secs(30));
    world.wear_per_month = 5;
    let mut easy = Brain::new(seat(), "Novak Transit", AiDifficulty::Easy, None);
    easy.carry_cargo(true);
    play(
        &mut easy,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    assert!(world.line_modes.iter().all(|(_, m)| *m == 3));
    assert!(
        easy.take_said()
            .iter()
            .any(|l| l == "found no cargo to carry")
    );
}

#[test]
fn it_plans_no_truck_lines_when_told_not_to() {
    let mut world = World::new();
    world.industries = mills();
    ely_needs_planks(&mut world, 0, 60, pos(5_320.0, -280.0));
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    brain.carry_cargo(false);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(600),
    );
    assert!(!world.lines.is_empty(), "bus lines");
    assert!(
        world.line_modes.iter().all(|(_, m)| *m == 3),
        "no truck line: {:?}",
        world.line_modes
    );
}

#[test]
fn a_cargo_too_far_for_trucks_goes_by_train() {
    let mut world = World::new();
    // A settled line of its own that earns: a railway waits on one.
    an_earning_line(&mut world);
    world.small_towns();
    // A sawmill in open country 3.7 km from the district of Ely that
    // takes planks, and money enough for a rail line.
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 400)],
    )];
    ely_needs_planks(&mut world, 0, 300, pos(5_320.0, -280.0));
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    let rail: Vec<&AiLine> = world
        .lines
        .iter()
        .filter(|l| world.line_modes.contains(&(l.id, 7)))
        .collect();
    assert_eq!(rail.len(), 1, "one rail line: {said:?}");
    let line = rail[0];
    assert_eq!(line.name.as_str(), "Witney Sawmill planks train");
    assert!(line.stops.iter().all(|s| world.rail_stations.contains(s)));
    // Its stations by the sawmill and by the district that takes planks.
    let at = |id: StationId| P::of(world.stations.iter().find(|s| s.id == id).unwrap().pos);
    assert!(at(line.stops[0]).flat_distance(P::of(pos(1_800.0, 900.0))) <= 260.0);
    assert!(at(line.stops[1]).flat_distance(P::of(pos(5_320.0, -280.0))) <= 350.0);
    // Track all the way, both stations' line ends joined, a depot joined.
    assert!(
        world.track_laid >= 3_000.0,
        "{} m of track",
        world.track_laid
    );
    assert!(
        world
            .stations
            .iter()
            .filter(|s| world.rail_stations.contains(&s.id))
            .all(|s| s.ends.iter().any(|e| !e.open))
    );
    assert!(
        world
            .depots
            .iter()
            .any(|d| d.file.as_str().contains("/rail/") && d.connected)
    );
    // A train on it, an engine and its wagons.
    assert!(
        world
            .vehicles
            .iter()
            .any(|v| v.line == Some(line.id) && v.model.as_str().contains("engine")),
        "{:?}",
        world.vehicles
    );
    assert!(
        said.iter()
            .any(|l| l == "runs a train on a rail line carrying planks from Witney Sawmill to Ely"),
        "{said:?}"
    );
    // Not trucks as well.
    assert!(!world.line_modes.iter().any(|(_, m)| *m == 4));
}

#[test]
fn money_for_a_railway_whole_looks_to_a_train_before_a_bus_line() {
    // Run 69: a bus line first left a stone railway reckoned at five
    // million a year in fares too dear by less than the bus line cost.
    let mut world = World::new();
    world.small_towns();
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 240)],
    )];
    ely_needs_planks(&mut world, 0, 200, pos(5_320.0, -280.0));
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    let first = said
        .iter()
        .find(|l| l.starts_with("plans "))
        .unwrap_or_else(|| panic!("{said:?}"));
    assert_eq!(
        first, "plans a rail line carrying planks from Witney Sawmill to Ely",
        "{said:?}"
    );
    // Then its buses, in turn.
    assert!(
        said.iter().any(|l| l.starts_with("plans a bus line")),
        "{said:?}"
    );
}

#[test]
fn a_long_train_too_dear_is_a_short_one_where_its_money_stretches_to_that() {
    let mut world = World::new();
    world.small_towns();
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 480)],
    )];
    ely_needs_planks(&mut world, 0, 400, pos(5_320.0, -280.0));
    // A valley between them, bridged: a line of some millions.
    world.ground = Some(|x, _| {
        if (x - 3_400.0).abs() < 500.0 {
            -8.0
        } else {
            10.0
        }
    });
    // Money for the line with short stations and a train of six (about
    // 3.0 million reckoned, and 2.5 for its train), not for long ones and
    // twelve (3.85).
    world.money = 6_500_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l == "plans a train of up to 12 wagons: 142 to carry a round"),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|l| l == "its money short of long stations, plans a train of 6 wagons"),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|l| l
                == "buys a train: vehicle/train/engine.mdl and 6 vehicle/train/planks_wagon.mdl"),
        "{said:?}"
    );
    // With money for it: long stations, and twelve.
    let mut world = World::new();
    world.small_towns();
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 480)],
    )];
    ely_needs_planks(&mut world, 0, 400, pos(5_320.0, -280.0));
    world.ground = Some(|x, _| {
        if (x - 3_400.0).abs() < 500.0 {
            -8.0
        } else {
            10.0
        }
    });
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l
                == "buys a train: vehicle/train/engine.mdl and 12 vehicle/train/planks_wagon.mdl"),
        "{said:?}"
    );
    // A company earns fares on other routes while it builds. Account
    // movement is not the price of this railway.
    assert!(
        said.iter()
            .any(|l| l.starts_with("track and facilities quoted at ")
                && l.contains(", initially estimated up to ")
                && l.contains(", company balance changed by ")
                && l.ends_with(" during construction")),
        "{said:?}"
    );
    let long = world
        .actions
        .iter()
        .filter(|(_, a)| match a {
            Action::BuildConstruction(b) => b.params.iter().any(|p| {
                p.key.as_str() == "length" && p.value == tpf3mp_proto::action::ParamValue::Int(4)
            }),
            _ => false,
        })
        .count();
    assert_eq!(long, 2, "two stations of six modules: {said:?}");
}

#[test]
fn a_starved_maker_is_carried_to_the_town_then_fed_its_inputs() {
    let mut world = World::new();
    // A mill in Didcot that makes no food for want of grain, a farm in
    // Didcot that makes grain, Ely's need of food; money for trucks, short
    // of a rail line.
    const FOOD: &str = "::/cargos/food/food.cargo";
    world.industries = vec![
        industry("Didcot Mill", 300.0, 200.0, &[GRAIN], &[(FOOD, 0)]),
        industry("Witney Farm", -400.0, -300.0, &[], &[(GRAIN, 120)]),
    ];
    world.towns[1].needs = BoundedVec::new(vec![AiNeed {
        cargo: Text::new(FOOD).unwrap(),
        supply: 0,
        limit: 80,
        at: pos(5_320.0, -280.0),
    }])
    .unwrap();
    world.money = 3_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_500),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l == "plans a chain of 2 lines bringing food to Ely"),
        "{said:?}"
    );
    let trucks: Vec<&AiLine> = world
        .lines
        .iter()
        .filter(|l| world.line_modes.contains(&(l.id, 4)))
        .collect();
    assert_eq!(trucks.len(), 2, "{said:?}");
    let station = |name: &str| {
        world
            .industries
            .iter()
            .find(|i| i.name.as_str() == name)
            .unwrap()
            .station
            .unwrap()
    };
    // The mill's food into Ely first, then the farm's grain into the mill.
    assert_eq!(trucks[0].stops[0], station("Didcot Mill"));
    assert!(world.truck_stations.contains(&trucks[0].stops[1]));
    assert_eq!(trucks[1].stops[0], station("Witney Farm"));
    assert_eq!(trucks[1].stops[1], station("Didcot Mill"));
    assert!(
        world
            .vehicles
            .iter()
            .any(|v| v.line == Some(trucks[1].id) && v.model.as_str() == "vehicle/truck/grain.mdl"),
        "{:?}",
        world.vehicles
    );
}

#[test]
fn a_chains_leg_refused_by_train_goes_by_truck() {
    let mut world = World::new();
    // A settled line of its own that earns: a railway waits on one.
    an_earning_line(&mut world);
    world.small_towns();
    // A mill north of Didcot's streets starved of grain, Ely's need of food,
    // and a farm in Ely 4.6 km from the mill, where no rail station may
    // stand; money for trains.
    const FOOD: &str = "::/cargos/food/food.cargo";
    world.industries = vec![
        industry("Didcot Mill", 300.0, 1_300.0, &[GRAIN], &[(FOOD, 0)]),
        industry("Ely Farm", 4_800.0, 300.0, &[], &[(GRAIN, 270)]),
    ];
    // Both potential markets support rail before the site is refused.
    // The idle mill has the capacity to supply Ely once fed.
    let mut food = world.industries[0].outputs[0].clone();
    food.most = 270;
    world.industries[0].outputs = BoundedVec::new(vec![food]).unwrap();
    world.towns[1].needs = BoundedVec::new(vec![AiNeed {
        cargo: Text::new(FOOD).unwrap(),
        supply: 0,
        limit: 270,
        at: pos(5_320.0, -280.0),
    }])
    .unwrap();
    world.refuse_rail_near = Some(pos(4_800.0, 300.0));
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(2_400),
    );
    let said = brain.take_said();
    assert!(
        said.iter().any(|l| l == "tries its chain's leg by truck"),
        "{said:?}"
    );
    let station = |name: &str| {
        world
            .industries
            .iter()
            .find(|i| i.name.as_str() == name)
            .unwrap()
            .station
            .unwrap()
    };
    // The mill's food by train into Ely, then the farm's grain by truck
    // into the mill.
    let by = |mode: u16| -> Vec<&AiLine> {
        world
            .lines
            .iter()
            .filter(|l| world.line_modes.contains(&(l.id, mode)))
            .collect()
    };
    assert_eq!(by(7).len(), 1, "{said:?}");
    let trucks = by(4);
    assert_eq!(trucks.len(), 1, "{said:?}");
    assert_eq!(trucks[0].stops[0], station("Ely Farm"));
    assert_eq!(trucks[0].stops[1], station("Didcot Mill"));
}

#[test]
fn no_rail_line_is_built_for_a_cargo_no_wagon_carries() {
    let mut world = World::new();
    // A settled line of its own that earns: a railway waits on one.
    an_earning_line(&mut world);
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 120)],
    )];
    ely_needs_planks(&mut world, 0, 60, pos(5_320.0, -280.0));
    world.money = 30_000_000;
    world.no_wagons = true;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(600),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l.starts_with("found no wagon for its cargo")),
        "{said:?}"
    );
    // Its train chosen before anything is built: nothing was.
    assert!(world.rail_stations.is_empty());
    assert_eq!(world.track_laid, 0.0);
}

#[test]
fn a_rail_line_crosses_a_country_road_on_the_level() {
    let mut world = World::new();
    // A settled line of its own that earns: a railway waits on one.
    an_earning_line(&mut world);
    world.small_towns();
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 400)],
    )];
    ely_needs_planks(&mut world, 0, 300, pos(5_320.0, -280.0));
    // A country road from north to south between the sawmill and Ely.
    let road = street(pos(3_500.0, -2_000.0), pos(3_500.0, 2_000.0));
    world.streets.push(road.clone());
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    // The road split where the track crosses it, by a vertex of a track
    // build, and the line runs.
    assert_eq!(
        world.crossings,
        vec![EdgeEnds {
            a: road.a,
            b: road.b
        }],
        "{said:?}"
    );
    assert!(
        said.iter().any(|l| l.contains("1 level crossings")),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|l| l == "runs a train on a rail line carrying planks from Witney Sawmill to Ely"),
        "{said:?}"
    );
}

#[test]
fn a_track_dearer_at_the_games_prices_than_its_money_is_never_begun() {
    // Run 73: a line reckoned at up to 5.5 million, laid out between other
    // station places through 2.6 km of tunnel, took 11.2 million and left
    // nothing for its train.
    let mut world = World::new();
    an_earning_line(&mut world);
    world.small_towns();
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 400)],
    )];
    ely_needs_planks(&mut world, 0, 300, pos(5_320.0, -280.0));
    world.money = 30_000_000;
    // The game asks five million for each piece of its track.
    world.track_cost = Some(5_000_000);
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    assert!(
        said.iter().any(|l| l.starts_with("found its track ")
            && l.ends_with("with its stations, depot and train: more than it has")),
        "{said:?}"
    );
    // Nothing of it built: no rail station, no track.
    assert!(world.rail_stations.is_empty(), "{said:?}");
    assert_eq!(world.track_laid, 0.0);
}

#[test]
fn a_station_that_reaches_no_industry_ends_its_line_before_its_track() {
    // Run 74: a station 250 m from its quarry reached nothing, its train
    // loaded nothing, and a railway of 7.3 million was closed in a year.
    let mut world = World::new();
    an_earning_line(&mut world);
    world.small_towns();
    world.industries = vec![
        industry("Witney Quarry", 1_800.0, 900.0, &[], &[(GRAIN, 240)]),
        works("Ely Works", 5_320.0, -280.0, GRAIN, PLANKS, 20, 400),
    ];
    world.money = 30_000_000;
    world.rail_reach = Some(0);
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l.starts_with("built a station that reaches no industry")),
        "{said:?}"
    );
    assert_eq!(world.track_laid, 0.0, "{said:?}");
    // One that reaches its industry: the line.
    let mut world = World::new();
    an_earning_line(&mut world);
    world.small_towns();
    world.industries = vec![
        industry("Witney Quarry", 1_800.0, 900.0, &[], &[(GRAIN, 240)]),
        works("Ely Works", 5_320.0, -280.0, GRAIN, PLANKS, 20, 400),
    ];
    world.money = 30_000_000;
    world.rail_reach = Some(1);
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l.starts_with("runs a train on a rail line")),
        "{said:?}"
    );
}

#[test]
fn a_railway_that_would_not_earn_its_price_back_is_not_built_whatever_its_money() {
    // Run 75: two layouts too dear, the Hard AI laid a stone railway
    // reckoned at 3.6 million a year through a hill for 9.7 million.
    let mut world = World::new();
    // A settled line of its own that earns: a railway waits on one.
    an_earning_line(&mut world);
    world.small_towns();
    // 60 planks a year over 3.7 km: 850,000 in fares, for a line and train
    // of some five million.
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 120)],
    )];
    ely_needs_planks(&mut world, 0, 60, pos(5_320.0, -280.0));
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l.starts_with("found its rail line, up to ")
                && l.contains(", not worth ")
                && l.contains(" a year in fares")),
        "{said:?}"
    );
    assert!(world.rail_stations.is_empty(), "{said:?}");
    assert_eq!(world.track_laid, 0.0);
    // Even free track could not bring back the reserved train cost.
    assert_eq!(world.land_reads, 0, "unnecessary terrain reads");
}

#[test]
fn a_railway_left_without_a_train_gets_one() {
    // Run 73: its line dearer than reckoned, the Normal AI had no money for
    // its train, gave the line up and left it idle.
    let mut world = World::new();
    an_earning_line(&mut world);
    world.small_towns();
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 400)],
    )];
    ely_needs_planks(&mut world, 0, 300, pos(5_320.0, -280.0));
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    let start = Instant::now();
    let now = play(&mut brain, &mut world, start, Duration::from_secs(1_200));
    let rail = world
        .lines
        .iter()
        .find(|l| world.line_modes.contains(&(l.id, 7)))
        .expect("a rail line")
        .id;
    assert!(world.vehicles.iter().any(|v| v.line == Some(rail)));
    brain.take_said();
    // Its train gone.
    world.vehicles.retain(|v| v.line != Some(rail));
    for line in &mut world.lines {
        if line.id == rail {
            line.vehicles = BoundedVec::default();
        }
    }
    play(&mut brain, &mut world, now, Duration::from_secs(1_200));
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l == "buys a train for Witney Sawmill planks train, which has none"),
        "{said:?}"
    );
    assert!(
        world
            .vehicles
            .iter()
            .any(|v| v.line == Some(rail) && v.model.as_str().contains("engine")),
        "{said:?}"
    );
}

#[test]
fn a_rail_line_it_cannot_pay_for_is_never_begun() {
    let mut world = World::new();
    // A settled line of its own that earns: a railway waits on one.
    an_earning_line(&mut world);
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 400)],
    )];
    ely_needs_planks(&mut world, 0, 300, pos(5_320.0, -280.0));
    // A gorge 70 m deep and 1.6 km wide between them: the line across it
    // and a train cost more than the AI has.
    world.ground = Some(|x, _| {
        if (x - 3_400.0).abs() < 800.0 {
            -60.0
        } else {
            10.0
        }
    });
    world.money = 8_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(600),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l.starts_with("found its rail line too dear")
                || l.starts_with("found no engine it can afford")),
        "{said:?}"
    );
    // Nothing of it built: no rail station, no track.
    assert!(world.rail_stations.is_empty(), "{said:?}");
    assert_eq!(world.track_laid, 0.0);
}

#[test]
fn a_line_goes_over_or_under_a_street_it_may_not_cross_on_the_level() {
    let mut world = World::new();
    // A settled line of its own that earns: a railway waits on one.
    an_earning_line(&mut world);
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 400)],
    )];
    ely_needs_planks(&mut world, 0, 300, pos(5_320.0, -280.0));
    // A road with stops on it from edge to edge between them: no level
    // crossing may be laid on it.
    let mut road = street(pos(3_500.0, -20_000.0), pos(3_500.0, 20_000.0));
    road.objects = 2;
    world.streets.push(road);
    world.money = 30_000_000;
    // Its first lines settle as the months go: Hard opens three at a time.
    world.month_every = Some(Duration::from_secs(60));
    world.wear_per_month = 1;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_800),
    );
    let said = brain.take_said();
    assert!(world.crossings.is_empty(), "{said:?}");
    assert!(
        world
            .structures
            .iter()
            .any(|s| matches!(s, Structure::Bridge(_) | Structure::Tunnel(_))),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|l| l == "runs a train on a rail line carrying planks from Witney Sawmill to Ely"),
        "{said:?}"
    );
}

#[test]
fn a_line_whose_track_would_be_refused_builds_no_station() {
    let mut world = World::new();
    // A settled line of its own that earns: a railway waits on one.
    an_earning_line(&mut world);
    world.small_towns();
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 400)],
    )];
    ely_needs_planks(&mut world, 0, 300, pos(5_320.0, -280.0));
    // The game refuses any track by the sawmill.
    world.refuse_track_near = Some(pos(1_800.0, 900.0));
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l.starts_with("a piece of its track would be refused")),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|l| l.starts_with("found its track would be refused")),
        "{said:?}"
    );
    // Its track put to the verdict before anything was built: nothing of
    // it built.
    assert!(world.rail_stations.is_empty(), "{said:?}");
    assert_eq!(world.track_laid, 0.0);
}

/// A Normal AI's bus line in Didcot, its buses running: the world after it.
fn a_running_bus_line() -> (World, Brain, Instant) {
    let mut world = World::new();
    world.money = 3_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Normal, None);
    let start = Instant::now();
    play(&mut brain, &mut world, start, Duration::from_secs(600));
    assert!(world.lines_with_buses(1) >= 1, "{:?}", brain.take_said());
    brain.take_said();
    (world, brain, start + Duration::from_secs(600))
}

#[test]
fn a_worn_out_bus_is_replaced_on_its_line() {
    let (mut world, mut brain, now) = a_running_bus_line();
    let line = world.lines[0].id;
    let worn = world
        .vehicles
        .iter_mut()
        .find(|v| v.line == Some(line))
        .unwrap();
    worn.worn = 104;
    let id = worn.id;
    for v in world.vehicles.iter_mut().filter(|v| v.id != id) {
        v.worn = 40;
    }
    play(&mut brain, &mut world, now, Duration::from_secs(600));
    let said = brain.take_said();
    assert_eq!(world.replaced, [id], "{said:?}");
    let v = world.vehicles.iter().find(|v| v.id == id).unwrap();
    assert_eq!(v.line, Some(line), "still on its line");
    assert_eq!(v.worn, 0);
    assert!(
        said.iter()
            .any(|l| l.starts_with("replaces a worn-out vehicle on")),
        "{said:?}"
    );
    assert!(world.sold.is_empty());
}

#[test]
fn retire_a_losing_route_before_ordering_a_replacement() {
    // At the last vehicle's renewal date this line has spent
    // 25,000 to collect 5,000. It has no recovering recent margin.
    for cash in [0, 3_000_000] {
        let (mut w, mut brain, now) = a_running_bus_line();
        w.money = cash;
        w.offers.clear();
        let line = w.lines[0].id;
        w.lines[0].income = Some(5_000);
        w.lines[0].profit = -20_000;
        w.lines[0].recent = Some(-6_000);
        w.lines[0].round = 350;
        w.lines[0].load = 14;
        for v in w.vehicles.iter_mut().filter(|v| v.line == Some(line)) {
            v.worn = 104;
            v.age = 200;
        }
        let old: Vec<_> = w
            .vehicles
            .iter()
            .filter(|v| v.line == Some(line))
            .map(|v| v.id)
            .collect();
        let next = play(&mut brain, &mut w, now, Duration::from_secs(300));
        assert!(
            w.replaced.is_empty() && w.sold.is_empty(),
            "{:?}",
            brain.take_said()
        );
        for v in w.vehicles.iter_mut().filter(|v| v.line == Some(line)) {
            v.age += 4;
        }
        play(&mut brain, &mut w, next, Duration::from_secs(600));
        let said = brain.take_said();
        assert!(old.iter().all(|id| w.sold.contains(id)), "{cash} {said:?}");
        assert!(!w.lines.iter().any(|l| l.id == line), "{cash} {said:?}");
        assert!(
            w.replaced.iter().all(|id| !old.contains(id)),
            "{cash} {said:?}"
        );
    }
}

#[test]
fn a_fare_before_renewal_keeps_a_recovering_route_in_business() {
    // The full annual result is still negative, but a recent arrival
    // has covered the last quarter. Don't discard that service.
    let (mut w, mut brain, now) = a_running_bus_line();
    w.offers.clear();
    let line = w.lines[0].id;
    let id = w.vehicles.iter().find(|v| v.line == Some(line)).unwrap().id;
    let v = w.vehicles.iter_mut().find(|v| v.id == id).unwrap();
    v.worn = 104;
    v.age = 200;
    w.lines[0].income = Some(5_000);
    w.lines[0].profit = -20_000;
    w.lines[0].recent = Some(-6_000);
    w.lines[0].round = 500;
    w.lines[0].load = 62;
    let next = play(&mut brain, &mut w, now, Duration::from_secs(300));
    assert!(
        w.replaced.is_empty() && w.sold.is_empty(),
        "{:?}",
        brain.take_said()
    );
    w.lines[0].income = Some(15_000);
    w.lines[0].profit = -10_000;
    w.lines[0].recent = Some(4_000);
    for v in w.vehicles.iter_mut().filter(|v| v.line == Some(line)) {
        v.age += 3;
    }
    play(&mut brain, &mut w, next, Duration::from_secs(360));
    assert_eq!(w.replaced, [id], "{:?}", brain.take_said());
    assert!(w.sold.is_empty());
    assert!(w.lines.iter().any(|l| l.id == line));
}

#[test]
fn one_queue_cannot_order_several_buses_before_the_first_one_returns() {
    let (mut w, mut brain, mut now) = a_running_bus_line();
    let line = w.lines[0].id;
    let count = |w: &World| w.vehicles.iter().filter(|v| v.line == Some(line)).count();
    let initial = count(&w);
    let l = &mut w.lines[0];
    l.load = 100;
    l.waiting = 40;
    l.round = 800;
    l.income = Some(0);
    l.profit = -1_000;
    now = play(&mut brain, &mut w, now, Duration::from_secs(600));
    assert_eq!(count(&w), initial, "bought before the inaugural fare");
    for v in &mut w.vehicles {
        v.age = 12;
    }
    w.lines[0].income = Some(300_000);
    w.lines[0].profit = 250_000;
    now = play(&mut brain, &mut w, now, Duration::from_secs(720));
    assert_eq!(
        count(&w),
        initial + 1,
        "bought twice against the same queue"
    );
    // All the buses have now made a round, but the line is broken.
    for v in &mut w.vehicles {
        v.age = 12;
    }
    w.lines[0].problems = 1;
    play(&mut brain, &mut w, now, Duration::from_secs(600));
    assert_eq!(count(&w), initial + 1, "bought for a broken line");
}

#[test]
fn a_full_line_gets_another_bus_and_an_empty_one_loses_one_never_its_last() {
    let (mut world, mut brain, now) = a_running_bus_line();
    let line = world.lines[0].id;
    let before = world
        .vehicles
        .iter()
        .filter(|v| v.line == Some(line))
        .count();
    // Full, with passengers waiting.
    world.lines[0].load = 95;
    world.lines[0].waiting = 60;
    for v in &mut world.vehicles {
        v.worn = 10;
    }
    play(&mut brain, &mut world, now, Duration::from_secs(300));
    let said = brain.take_said();
    let after = world
        .vehicles
        .iter()
        .filter(|v| v.line == Some(line))
        .count();
    assert_eq!(after, before + 1, "{said:?}");
    assert!(said.iter().any(|l| l.contains("running full")), "{said:?}");
    // Then near empty, settled: one sold a look, down to one.
    world.lines[0].load = 10;
    world.lines[0].waiting = 0;
    for v in &mut world.vehicles {
        v.worn = 10;
    }
    play(
        &mut brain,
        &mut world,
        now + Duration::from_secs(300),
        Duration::from_secs(2_400),
    );
    let said = brain.take_said();
    let left = world
        .vehicles
        .iter()
        .filter(|v| v.line == Some(line))
        .count();
    assert_eq!(left, 1, "{said:?}");
    assert_eq!(world.sold.len(), after - 1);
    assert!(
        said.iter().any(|l| l.contains("running near empty")),
        "{said:?}"
    );
}

#[test]
fn a_hard_ai_feeds_a_starved_feeder_in_turn_three_levels_deep() {
    let mut world = World::new();
    // Ely needs goods; a goods factory in Didcot makes none for want of
    // planks; the sawmill across the town makes none for want of logs; a
    // forest by Ely makes logs. Money for trucks, short of a rail line.
    const GOODS: &str = "::/cargos/goods/goods.cargo";
    const PLANKS_: &str = "::/cargos/planks/planks.cargo";
    const LOGS: &str = "::/cargos/logs/logs.cargo";
    world.industries = vec![
        industry("Didcot Factory", 300.0, 200.0, &[PLANKS_], &[(GOODS, 0)]),
        industry("Witney Sawmill", -300.0, -300.0, &[LOGS], &[(PLANKS_, 0)]),
        industry("Wychwood Forest", 4_800.0, 300.0, &[], &[(LOGS, 150)]),
    ];
    world.towns[1].needs = BoundedVec::new(vec![AiNeed {
        cargo: Text::new(GOODS).unwrap(),
        supply: 0,
        limit: 80,
        at: pos(5_320.0, -280.0),
    }])
    .unwrap();
    world.money = 3_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(2_400),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l == "plans a chain of 3 lines bringing goods to Ely"),
        "{said:?}"
    );
    let station = |name: &str| {
        world
            .industries
            .iter()
            .find(|i| i.name.as_str() == name)
            .unwrap()
            .station
            .unwrap()
    };
    let trucks: Vec<&AiLine> = world
        .lines
        .iter()
        .filter(|l| world.line_modes.contains(&(l.id, 4)))
        .collect();
    assert_eq!(trucks.len(), 3, "{said:?}");
    // The goods into Ely first, then the planks into the factory, then the
    // logs into the sawmill.
    assert_eq!(trucks[0].stops[0], station("Didcot Factory"));
    assert_eq!(trucks[1].stops[0], station("Witney Sawmill"));
    assert_eq!(trucks[1].stops[1], station("Didcot Factory"));
    assert_eq!(trucks[2].stops[0], station("Wychwood Forest"));
    assert_eq!(trucks[2].stops[1], station("Witney Sawmill"));
}

fn check_loop_exits(world: &World) {
    assert!(
        world.signals.is_empty(),
        "never order loose one-way signals"
    );
    for pair in &world.signal_pairs {
        assert!(pair.one_way);
        assert_eq!(pair.edges.len(), 2);
        let (first, back) = (&pair.edges[0], &pair.edges[1]);
        assert!(world.ground_track.contains(&first.edge));
        assert!(world.ground_track.contains(&EdgeEnds {
            a: back.edge.b,
            b: back.edge.a
        }));
        // Reversing the edge places equal side flags on opposite sides.
        assert_eq!(first.add[0].left, back.add[0].left);
        assert_eq!(first.add[0].at, back.add[0].at);
    }
}

#[test]
fn a_long_rail_line_gets_a_signalled_passing_loop_and_a_second_train_when_full() {
    let mut world = World::new();
    // A settled line of its own that earns: a railway waits on one.
    an_earning_line(&mut world);
    world.small_towns();
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 400)],
    )];
    ely_needs_planks(&mut world, 0, 300, pos(5_320.0, -280.0));
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    let start = Instant::now();
    play(&mut brain, &mut world, start, Duration::from_secs(1_200));
    let said = brain.take_said();
    assert!(
        said.iter().any(|l| l.contains("a passing loop")),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|l| l.starts_with("signals its passing loop by")),
        "{said:?}"
    );
    // One signal on the line's track, one on the loop's, passing opposite
    // ways.
    assert_eq!(world.signal_pairs.len(), 1, "{said:?}");
    check_loop_exits(&world);
    let line = world
        .lines
        .iter()
        .find(|l| world.line_modes.contains(&(l.id, 7)))
        .unwrap()
        .id;
    let trains = |w: &World| w.vehicles.iter().filter(|v| v.line == Some(line)).count();
    assert_eq!(trains(&world), 1);
    // Its train full one way and empty back, as a cargo line runs (its load
    // under half), two trainloads of planks waiting: a second.
    let l = world.lines.iter_mut().find(|l| l.id == line).unwrap();
    l.load = 45;
    l.waiting = 120;
    play(
        &mut brain,
        &mut world,
        start + Duration::from_secs(1_200),
        Duration::from_secs(900),
    );
    let said = brain.take_said();
    assert_eq!(trains(&world), 2, "{said:?}");
    assert!(
        said.iter()
            .any(|l| l == "runs another train through its passing loops"),
        "{said:?}"
    );
}

#[test]
fn a_normal_ai_joins_two_large_towns_by_passenger_train() {
    let mut world = World::new();
    // Its towns built up: its stations reach their houses.
    world.built_up();
    // A settled line of its own that earns: a passenger train waits on one.
    an_earning_line(&mut world);
    // Didcot and Ely, 300 and 200 buildings, 5 km apart; no cargo to carry;
    // money for a rail line.
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Normal, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(2_400),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l.starts_with("plans a rail line carrying passengers from")),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|l| l.starts_with("runs a train on a rail line carrying passengers")),
        "{said:?}"
    );
    // Two passenger stations, a line of passengers both ways, a train of
    // coaches on it.
    assert_eq!(world.passenger_stations, 2, "{said:?}");
    let line = world
        .lines
        .iter()
        .find(|l| world.line_modes.contains(&(l.id, 7)))
        .unwrap();
    assert!(line.name.as_str().ends_with(" train"));
    assert!(
        world
            .vehicles
            .iter()
            .any(|v| v.line == Some(line.id) && v.model.as_str().contains("engine"))
    );
    // Three coaches to start, not as many as its platforms take (run 59:
    // six for stations reaching 24 and 10 buildings).
    let bought = said
        .iter()
        .find(|l| l.starts_with("buys a train: "))
        .expect("a train bought");
    assert!(bought.contains(" and 3 "), "{bought}");
}

#[test]
fn two_towns_joined_by_train_are_not_joined_again_as_they_grow() {
    // As in run 40: the towns' district centres move as they grow, and
    // the pair, known by a centre's place, was planned and built again.
    let mut world = World::new();
    // Its towns built up: its stations reach their houses.
    world.built_up();
    // A settled line of its own that earns: a passenger train waits on one.
    an_earning_line(&mut world);
    world.money = 60_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Normal, None);
    let start = Instant::now();
    let now = play(&mut brain, &mut world, start, Duration::from_secs(2_400));
    let said = brain.take_said();
    assert_eq!(world.passenger_stations, 2, "{said:?}");
    for town in &mut world.towns {
        let moved: Vec<Pos> = town
            .centres
            .iter()
            .map(|c| Pos {
                x: c.x + 37_000,
                y: c.y - 21_000,
                z: c.z,
            })
            .collect();
        town.centres = BoundedVec::new(moved).unwrap();
    }
    play(&mut brain, &mut world, now, Duration::from_secs(2_400));
    let said = brain.take_said();
    assert!(
        !said
            .iter()
            .any(|l| l.starts_with("plans a rail line carrying passengers from")),
        "{said:?}"
    );
    assert_eq!(world.passenger_stations, 2, "one line: {said:?}");
}

#[test]
fn a_longer_line_gets_two_loops_and_runs_up_to_three_trains() {
    let mut world = World::new();
    // A settled line of its own that earns: a railway waits on one.
    an_earning_line(&mut world);
    world.small_towns();
    // A sawmill 6.6 km from the district of Ely that takes planks.
    world.industries = vec![industry(
        "Witney Sawmill",
        -1_200.0,
        900.0,
        &[],
        &[(PLANKS, 400)],
    )];
    ely_needs_planks(&mut world, 0, 300, pos(5_320.0, -280.0));
    world.money = 60_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    let start = Instant::now();
    play(&mut brain, &mut world, start, Duration::from_secs(1_500));
    let said = brain.take_said();
    assert!(
        said.iter().any(|l| l.contains("2 passing loops")),
        "{said:?}"
    );
    assert_eq!(world.signal_pairs.len(), 2, "{said:?}");
    check_loop_exits(&world);
    let line = world
        .lines
        .iter()
        .find(|l| world.line_modes.contains(&(l.id, 7)))
        .unwrap()
        .id;
    let trains = |w: &World| w.vehicles.iter().filter(|v| v.line == Some(line)).count();
    // Planks piling up: trains added up to three, never a fourth.
    let l = world.lines.iter_mut().find(|l| l.id == line).unwrap();
    l.load = 45;
    l.waiting = 200;
    play(
        &mut brain,
        &mut world,
        start + Duration::from_secs(1_500),
        Duration::from_secs(1_800),
    );
    let said = brain.take_said();
    assert_eq!(trains(&world), 3, "{said:?}");
}

#[test]
fn a_second_rail_line_from_one_place_shares_the_first_ones_depot() {
    let mut world = World::new();
    // A settled line of its own that earns: a railway waits on one.
    an_earning_line(&mut world);
    world.small_towns();
    // A sawmill making planks and goods, both wanted in Ely.
    const GOODS: &str = "::/cargos/goods/goods.cargo";
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 400), (GOODS, 400)],
    )];
    world.towns[1].needs = BoundedVec::new(vec![
        AiNeed {
            cargo: Text::new(PLANKS).unwrap(),
            supply: 0,
            limit: 300,
            at: pos(5_320.0, -280.0),
        },
        AiNeed {
            cargo: Text::new(GOODS).unwrap(),
            supply: 0,
            limit: 300,
            at: pos(5_320.0, -280.0),
        },
    ])
    .unwrap();
    world.money = 60_000_000;
    // Its lines settle as the months go: Hard opens three at a time.
    world.month_every = Some(Duration::from_secs(60));
    world.wear_per_month = 1;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(2_400),
    );
    let said = brain.take_said();
    let rail = world
        .lines
        .iter()
        .filter(|l| world.line_modes.contains(&(l.id, 7)))
        .count();
    assert_eq!(rail, 2, "{said:?}");
    assert!(
        said.iter()
            .any(|l| l == "shares a rail depot with another of its lines"),
        "{said:?}"
    );
    // One rail depot, both lines' trains bought there.
    let depots = world
        .depots
        .iter()
        .filter(|d| d.file.as_str().contains("/rail/"))
        .count();
    assert_eq!(depots, 1, "{said:?}");
}

/// A loan as the room offers one: `months` of the game's long, at
/// `percent` over the full term.
fn offer(kind: &str, amount: i64, months: i64, percent: i64) -> LoanTerms {
    LoanTerms {
        duration: months * i64::from(MONTH),
        percentage: percent * 10_000,
        ..loan(kind, amount)
    }
}

#[test]
fn an_ai_whose_lines_lose_money_borrows_no_more_and_keeps_out_of_debt() {
    // As in the long run of 2026-10-30: every line loses money, the loans
    // fall due each month, and the room offers a large loan again as soon
    // as one is taken. The old brain borrowed whenever it ran short and
    // owed 86 million, its balance far below zero.
    let mut world = World::new();
    world.offers = vec![
        offer("Small", 500_000, 6, 5),
        offer("Large", 27_000_000, 144, 10),
    ];
    world.month_every = Some(Duration::from_secs(30));
    world.line_profit = Some(|_| -3_600_000);
    world.wear_per_month = 1;
    let refill = world.offers.clone();
    let mut brain = Brain::new(seat(), "Rossi Transport", AiDifficulty::Hard, None);
    let mut now = Instant::now();
    let mut said = Vec::new();
    // Forty of the game's months, the offers drawn again each minute.
    for _ in 0..20 {
        now = play(&mut brain, &mut world, now, Duration::from_secs(60));
        world.offers.clone_from(&refill);
        said.extend(brain.take_said());
    }
    assert_eq!(world.loans_taken, 1, "only its first loan: {said:?}");
    assert!(world.lowest >= 0, "never below zero: {}", world.lowest);
    // Holding back said once a spell, not at every look.
    let held = said.iter().filter(|l| l.starts_with("holds back")).count();
    assert!(held <= 3, "{held}: {said:?}");
    // Its lines that lost money over their year closed, its railway too.
    assert!(
        said.iter()
            .any(|l| l.starts_with("closes ") && l.contains("Bus")),
        "{said:?}"
    );
    // No passenger train opened: its towns' edges reach no one.
    assert!(
        !said
            .iter()
            .any(|l| l.starts_with("opened a rail line carrying passengers")),
        "{said:?}"
    );
}

#[test]
fn an_instalment_during_early_repayment_does_not_order_the_same_payoff_twice() {
    // At 16x the bank took instalment 129 between the order and
    // confirmation. The principal changed but the loan did not.
    let (mut w, _, start) = a_running_bus_line();
    w.money = 5_365_392;
    w.loans = 1;
    let mut terms = offer("Long", 36_000_000, 132, 10);
    terms.id = Some(27);
    w.owed.push(AiLoan {
        terms,
        payment: 300_000,
        remaining: 1_090_944,
        months_left: 4,
    });
    for line in &mut w.lines {
        line.profit = 5_000_000;
        line.income = Some(6_000_000);
    }
    let mut brain = Brain::new(seat(), "Hold", AiDifficulty::Hard, None);
    let mut now = start;
    let mut payoff = None;
    let mut reads = 0;
    while now < start + Duration::from_secs(30) {
        while let Some(out) = brain.poll(now, 400) {
            let result = match out {
                Out::Ask(q) => {
                    if payoff.is_some() && matches!(q, AiQuestion::Company) {
                        reads += 1;
                        if reads == 1 {
                            w.money -= instalment(&mut w.owed[0]);
                            assert_eq!(w.owed[0].remaining, 818_217);
                        }
                        if reads == 3 {
                            w.apply(now, payoff.take().unwrap());
                        }
                    }
                    brain.answered(Ok(w.answer(&q)), now)
                }
                act => Some(act),
            };
            if let Some(Out::Act(payload)) = result {
                let a = Action::from_payload(&payload).unwrap();
                assert!(
                    payoff.is_none(),
                    "ordered {a:?} before the bank confirmed the previous repayment"
                );
                if let Action::Loan(op) = &a
                    && matches!(**op, LoanOp::Repay { .. })
                {
                    payoff = Some(a);
                } else {
                    w.apply(now, a);
                }
            }
        }
        now += STEP;
    }
    assert_eq!(reads, 3, "{:?}", brain.take_said());
    assert!(w.owed.is_empty() && payoff.is_none());
}

#[test]
fn waiting_for_replacement_money_is_not_a_replacement_order() {
    let (mut w, mut brain, now) = a_running_bus_line();
    w.money = 0;
    w.offers.clear();
    w.vehicles[0].worn = 104;
    play(&mut brain, &mut w, now, Duration::from_secs(480));
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|s| s.starts_with("waits for money to replace")),
        "{said:?}"
    );
    assert!(w.replaced.is_empty());
    assert!(
        !said
            .iter()
            .any(|s| s.starts_with("replaces a worn-out vehicle")),
        "{said:?}"
    );
}

#[test]
fn an_ai_whose_lines_pay_pays_its_loan_back_early() {
    let mut world = World::new();
    world.offers = vec![offer("Medium", 2_000_000, 48, 5)];
    world.month_every = Some(Duration::from_secs(30));
    world.line_profit = Some(|_| 24_000_000);
    world.wear_per_month = 1;
    let mut brain = Brain::new(seat(), "Rossi Transport", AiDifficulty::Normal, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    assert_eq!(world.loans_taken, 1, "{said:?}");
    assert!(
        said.iter().any(|l| l.starts_with("pays a loan back early")),
        "{said:?}"
    );
    assert!(world.owed.is_empty(), "nothing owed: {:?}", world.owed);
}

#[test]
fn a_truck_station_cannot_split_a_company_street_or_its_configured_junction() {
    // At Kendal the native proposal was valid, but the split would
    // also rebuild a junction naming a competing company's edge.
    for junction in [true, false] {
        let mut world = World::new();
        world.industries = mills();
        ely_needs_planks(&mut world, 0, 60, pos(5_320.0, -280.0));
        world.money = 3_000_000;
        world.station_cost = Some(|_| 300_000);
        for s in &mut world.streets {
            if s.mid.x > 4_500_000 {
                s.company_junction = junction;
                s.owned = !junction;
            }
        }
        let mut brain = Brain::new(seat(), "South", AiDifficulty::Hard, None);
        brain.carry_cargo(true);
        play(
            &mut brain,
            &mut world,
            Instant::now(),
            Duration::from_secs(900),
        );
        assert!(!world.freight_roads.is_empty());
        assert!(
            world.station_quotes.is_empty(),
            "priced a protected split (junction {junction})"
        );
        assert!(world.truck_stations.is_empty());
    }
}

#[test]
fn the_four_nearest_protected_streets_do_not_hide_a_working_terminal() {
    let mut world = World::new();
    world.industries = mills();
    let centre = pos(5_300.0, -300.0);
    ely_needs_planks(&mut world, 0, 60, centre);
    world.money = 3_000_000;
    world.station_cost = Some(|_| 300_000);
    // Four spokes of one intersection, with the next block still
    // inside the district. Ignore all four before pricing sites.
    for road in &mut world.streets {
        road.owned = road.a == centre;
        road.company_junction = road.b == centre;
    }
    let mut brain = Brain::new(seat(), "South", AiDifficulty::Hard, None);
    brain.carry_cargo(true);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    assert!(!world.truck_stations.is_empty(), "{:?}", brain.take_said());
    // A terminal on a spoke is sqrt(50²+35²) metres from the centre.
    assert!(!world.station_quotes.is_empty());
    assert!(
        world
            .station_quotes
            .iter()
            .all(|(at, _)| P::of(*at).flat_distance(P::of(centre)) > 62.0)
    );
    assert!(
        world
            .actions
            .iter()
            .filter_map(|(_, a)| split_street(a))
            .all(|(a, b)| a != centre && b != centre)
    );
}

#[test]
fn a_truck_station_goes_where_it_is_cheapest_of_several_priced() {
    // A truck station clears the houses in its way: in Hunstanton's middle
    // eight cost 580,000 to 2.6 million, every one too dear (2026-10-30).
    let mut world = World::new();
    world.industries = mills();
    ely_needs_planks(&mut world, 0, 60, pos(5_320.0, -280.0));
    world.station_cost = Some(|o| {
        300_000 + i64::from((o.x / 1000).rem_euclid(53) + (o.y / 1000).rem_euclid(47)) * 7_000
    });
    world.money = 3_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    brain.carry_cargo(true);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    let said = brain.take_said();
    let quotes = &world.station_quotes;
    assert!(quotes.len() >= 2, "several priced: {quotes:?} {said:?}");
    let built = world
        .stations
        .iter()
        .find(|s| world.truck_stations.contains(&s.id))
        .expect("a truck station")
        .pos;
    let cheapest = quotes.iter().map(|(_, c)| *c).min().unwrap();
    let paid = quotes.iter().find(|(at, _)| *at == built).map(|(_, c)| *c);
    assert_eq!(paid, Some(cheapest), "the cheapest: {quotes:?}");
    assert!(
        said.iter()
            .any(|l| l.starts_with("builds its truck station for")),
        "{said:?}"
    );
}

#[test]
fn a_construction_touching_what_stands_is_not_built() {
    // The game builds a construction over what stands in its way, "Collision"
    // said of it but not refused: an AI rail depot stood across a player's
    // station (2026-10-30). Here every depot placement west of Didcot's and
    // Ely's middles touches something.
    let mut world = World::new();
    world.touches = Some(|b| {
        let x = b.transform.origin.x;
        u16::from(x < 0 || (4_000_000..5_000_000).contains(&x))
    });
    let mut brain = Brain::new(seat(), "Lindqvist Lines", AiDifficulty::Normal, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(300),
    );
    let said = brain.take_said();
    assert!(!world.depots.is_empty(), "{said:?}");
    for d in &world.depots {
        let x = d.at.x;
        assert!(
            !(x < 0 || (4_000_000..5_000_000).contains(&x)),
            "a depot over what stands at {x}: {said:?}"
        );
    }
    assert!(
        said.iter()
            .any(|l| l.contains("touches 1 things that stand")),
        "{said:?}"
    );
}

#[test]
fn a_passenger_pair_with_no_way_through_is_not_planned_again() {
    // Given up for good, in the memo a next driver keeps: the Hard AI
    // planned three such pairs again every 15 minutes (2026-10-30).
    let mut world = World::new();
    world.money = 30_000_000;
    let memo = tpf3mp_ai::Memo {
        given_up: vec![tpf3mp_ai::brain::passenger_key(TownId(1), TownId(2))],
        ..tpf3mp_ai::Memo::default()
    };
    let bytes = postcard::to_allocvec(&memo).unwrap();
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Normal, Some(&bytes));
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(2_400),
    );
    let said = brain.take_said();
    assert!(
        !said
            .iter()
            .any(|l| l.starts_with("plans a rail line carrying passengers")),
        "{said:?}"
    );
}

#[test]
fn a_rail_depot_touching_what_stands_goes_further_out_or_to_the_other_end() {
    // An AI rail depot stood across a player's station (2026-10-30): the
    // game builds it over what stands, "Collision" said of it. Here every
    // rail depot placement by the sawmill's end touches something; the line
    // is not given up with its stations and track built, its depot goes to
    // the other end.
    let mut world = World::new();
    // A settled line of its own that earns: a railway waits on one.
    an_earning_line(&mut world);
    world.small_towns();
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 400)],
    )];
    ely_needs_planks(&mut world, 0, 300, pos(5_320.0, -280.0));
    world.money = 30_000_000;
    world.touches = Some(|b| {
        let near = P::of(b.transform.origin).flat_distance(P::of(pos(1_800.0, 900.0))) < 700.0;
        u16::from(b.file.as_str() == "::/depots/rail/rail_depot.con" && near)
    });
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    // Every place by the sawmill refused in its trial, before anything was
    // built; none once its stations stood.
    let trial = said
        .iter()
        .filter(|l| {
            l.starts_with("a rail depot placement would be refused: touches 1 things that stand")
        })
        .count();
    // Its seven beyond the station's outer end, then four beside its line.
    assert_eq!(
        trial,
        tpf3mp_ai::rail::DEPOT_TRIES,
        "each of its places by the sawmill: {said:?}"
    );
    assert!(
        !said
            .iter()
            .any(|l| l.starts_with("a rail depot placement was refused")),
        "{said:?}"
    );
    let depots: Vec<&AiDepot> = world
        .depots
        .iter()
        .filter(|d| d.file.as_str().contains("/rail/"))
        .collect();
    assert_eq!(depots.len(), 1, "{said:?}");
    assert!(depots[0].connected, "joined to the line");
    assert!(
        P::of(depots[0].at).flat_distance(P::of(pos(1_800.0, 900.0))) >= 700.0,
        "at the other end: {:?}",
        depots[0].at
    );
    assert!(
        said.iter()
            .any(|l| l.starts_with("runs a train on a rail line carrying planks")),
        "{said:?}"
    );
}
#[test]
fn a_rail_depot_touching_what_stands_at_first_goes_further_out_at_that_end() {
    let mut world = World::new();
    // A settled line of its own that earns: a railway waits on one.
    an_earning_line(&mut world);
    world.small_towns();
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 400)],
    )];
    ely_needs_planks(&mut world, 0, 300, pos(5_320.0, -280.0));
    world.money = 30_000_000;
    world.rail_depot_touches = 1;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    // Its first place refused in its trial, the next taken once its
    // stations stood.
    let trial = said
        .iter()
        .filter(|l| l.starts_with("a rail depot placement would be refused"))
        .count();
    assert_eq!(trial, 1, "{said:?}");
    assert!(
        !said
            .iter()
            .any(|l| l.starts_with("a rail depot placement was refused")),
        "{said:?}"
    );
    let depot = world
        .depots
        .iter()
        .find(|d| d.file.as_str().contains("/rail/"))
        .expect("a rail depot");
    assert!(depot.connected, "joined to the line by its longer track");
    assert!(
        P::of(depot.at).flat_distance(P::of(pos(1_800.0, 900.0))) < 700.0,
        "still by the sawmill: {:?}",
        depot.at
    );
    assert!(
        said.iter()
            .any(|l| l.starts_with("runs a train on a rail line carrying planks")),
        "{said:?}"
    );
}

#[test]
fn a_rail_depot_blocked_straight_out_turns_aside_on_a_curved_track() {
    // Straight out beyond a station met a player's railway at one station
    // and streets at another (2026-10-31): the depot turns 30 degrees
    // aside, its track one edge curving from the station's heading.
    let mut world = World::new();
    // A settled line of its own that earns: a railway waits on one.
    an_earning_line(&mut world);
    world.small_towns();
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 400)],
    )];
    ely_needs_planks(&mut world, 0, 300, pos(5_320.0, -280.0));
    world.money = 30_000_000;
    world.rail_depot_touches = 3;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    let trial = said
        .iter()
        .filter(|l| l.starts_with("a rail depot placement would be refused"))
        .count();
    assert_eq!(trial, 3, "its three straight places: {said:?}");
    let depot = world
        .depots
        .iter()
        .find(|d| d.file.as_str().contains("/rail/"))
        .expect("a rail depot");
    assert!(depot.connected, "joined by its curved track: {said:?}");
    assert!(
        P::of(depot.at).flat_distance(P::of(pos(1_800.0, 900.0))) < 700.0,
        "still by the sawmill"
    );
    assert!(
        said.iter()
            .any(|l| l.starts_with("runs a train on a rail line carrying planks")),
        "{said:?}"
    );
}

/// A bus the game offers.
fn bus(model: &str, price: i64, running: i64, capacity: u32, speed: u32) -> AiModel {
    AiModel {
        model: Text::new(model).unwrap(),
        price,
        running,
        capacity,
        speed,
        lifespan: 21_915,
        power: 0,
        tractive: 0,
        weight: 0,
        length: 0,
        electric: false,
    }
}

#[test]
fn wait_for_the_purchase_window_before_reading_prices_and_the_new_vehicle() {
    // At Easy the 20s between actions used to cause a fresh model
    // survey every 1.5s, followed by as many full company surveys.
    for level in [AiDifficulty::Easy, AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut world = World::new();
        world.money = 3_000_000;
        let mut brain = Brain::new(seat(), "Tanaka Express", level, None);
        let start = Instant::now();
        let mut now = start;
        let mut prices = 0;
        let mut company = 0;
        let mut sent = false;
        'ticks: while now < start + Duration::from_secs(400) {
            while let Some(out) = brain.poll(now, 100) {
                let out = match out {
                    Out::Ask(q) => {
                        if !world.lines.is_empty() && matches!(q, AiQuestion::Models { .. }) {
                            prices += 1;
                        }
                        if !world.vehicles.is_empty() && matches!(q, AiQuestion::Company) {
                            company += 1;
                        }
                        brain.answered(Ok(world.answer(&q)), now)
                    }
                    act => Some(act),
                };
                if let Some(Out::Act(payload)) = out {
                    let a = Action::from_payload(&payload).unwrap();
                    sent = matches!(a, Action::AssignLine(_));
                    world.apply(now, a);
                    if sent {
                        break 'ticks;
                    }
                }
            }
            now += STEP;
        }
        assert!(sent, "{level:?} {:?}", brain.take_said());
        assert_eq!((prices, company), (1, 1), "{level:?}");
        for pair in world.actions.windows(2) {
            assert!(
                pair[1].0.duration_since(pair[0].0) >= tpf3mp_ai::Profile::of(level).action_gap
            );
        }
    }
}

#[test]
fn no_bus_offer_means_no_passenger_construction_until_a_bus_is_available() {
    // A modded catalogue can have a gap between vehicles. A price
    // estimate cannot take the place of an offer in that year.
    for level in [AiDifficulty::Easy, AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut world = World::new();
        world.money = 3_000_000;
        world.company = Some(1);
        world.buses = Some(vec![bus("vehicle/bus/unpriced.mdl", 0, 0, 12, 35)]);
        let mut brain = Brain::new(seat(), "South", level, None);
        let now = play(
            &mut brain,
            &mut world,
            Instant::now(),
            Duration::from_secs(600),
        );
        assert!(
            world.actions.is_empty(),
            "{level:?} {:?}",
            brain.take_said()
        );
        world.year += 1;
        world.buses = Some(vec![bus("vehicle/bus/new.mdl", 122_864, 20_477, 8, 30)]);
        play(&mut brain, &mut world, now, Duration::from_secs(600));
        assert!(
            world.lines_with_buses(1) > 0,
            "{level:?} {:?}",
            brain.take_said()
        );
    }
}

#[test]
fn incomplete_road_offers_cannot_win_a_purchase_or_replacement() {
    for level in [AiDifficulty::Easy, AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut world = World::new();
        world.money = 3_000_000;
        world.buses = Some(vec![
            bus("vehicle/bus/no_price.mdl", 0, 0, 12, 35),
            bus("vehicle/bus/subsidy.mdl", 10_000, -100, 8, 30),
            bus("vehicle/bus/unknown_speed.mdl", 5_000, 1_000, 8, 0),
            bus("", 20_000, 1_000, 8, 40),
            bus("vehicle/bus/regular.mdl", 122_864, 20_477, 8, 30),
        ]);
        let mut brain = Brain::new(seat(), "Tanaka Express", level, None);
        let start = Instant::now();
        play(&mut brain, &mut world, start, Duration::from_secs(600));
        assert!(
            !world.vehicles.is_empty(),
            "{level:?} {:?}",
            brain.take_said()
        );
        for v in &world.vehicles {
            assert_eq!(v.model.as_str(), "vehicle/bus/regular.mdl", "{level:?}");
        }
        let old = world.vehicles[0].id;
        world.vehicles[0].worn = 105;
        let offers = world.buses.as_mut().unwrap();
        offers.last_mut().unwrap().model = Text::new("vehicle/bus/next.mdl").unwrap();
        play(
            &mut brain,
            &mut world,
            start + Duration::from_secs(600),
            Duration::from_secs(600),
        );
        assert!(
            world.replaced.contains(&old),
            "{level:?} {:?}",
            brain.take_said()
        );
        assert_eq!(
            world
                .vehicles
                .iter()
                .find(|v| v.id == old)
                .unwrap()
                .model
                .as_str(),
            "vehicle/bus/next.mdl"
        );
    }
}

#[test]
fn a_new_town_lines_bus_is_chosen_for_its_riders_and_a_full_ones_for_its_seats() {
    // The fixture's buses of 1923: the 12-seat one the AI bought at 203,000
    // ran its lines a sixth full; the player's 8-seat one at 123,000 earned.
    let mut world = World::new();
    world.buses = Some(vec![
        bus("vehicle/bus/aboag.mdl", 202_667, 33_778, 12, 35),
        bus("vehicle/bus/et13.mdl", 122_864, 20_477, 8, 30),
        bus("vehicle/bus/coach.mdl", 72_662, 12_110, 6, 20),
    ]);
    world.money = 3_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Normal, None);
    let start = Instant::now();
    let now = play(&mut brain, &mut world, start, Duration::from_secs(600));
    let said = brain.take_said();
    assert!(world.lines_with_buses(1) >= 1, "{said:?}");
    assert!(
        world
            .vehicles
            .iter()
            .all(|v| v.model.as_str() == "vehicle/bus/et13.mdl"),
        "{said:?}"
    );
    // Running full, passengers waiting: the seats count.
    let line = world.lines[0].id;
    world.lines[0].load = 95;
    world.lines[0].waiting = 60;
    play(&mut brain, &mut world, now, Duration::from_secs(300));
    let added: Vec<&str> = world
        .vehicles
        .iter()
        .filter(|v| v.line == Some(line))
        .map(|v| v.model.as_str())
        .collect();
    assert_eq!(added, ["vehicle/bus/et13.mdl", "vehicle/bus/aboag.mdl"]);
}

#[test]
fn an_ai_opens_no_more_lines_while_its_young_ones_have_not_shown_what_they_earn() {
    let mut world = World::new();
    world.money = 3_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Easy, None);
    let start = Instant::now();
    let now = play(&mut brain, &mut world, start, Duration::from_secs(2_400));
    let said = brain.take_said();
    // Easy waits on one: one line, the wait said once.
    assert_eq!(world.lines.len(), 1, "{said:?}");
    let waits = said
        .iter()
        .filter(|l| *l == "waits to see what its 1 new line(s) earn before another")
        .count();
    assert_eq!(waits, 1, "{said:?}");
    // Its line through its first months: the next town.
    for v in &mut world.vehicles {
        v.worn = 6;
    }
    play(&mut brain, &mut world, now, Duration::from_secs(2_400));
    let said = brain.take_said();
    assert_eq!(world.lines.len(), 2, "{said:?}");
}

#[test]
fn money_idle_on_a_loan_is_put_to_work_its_young_lines_notwithstanding() {
    // Run 70: six lines young, the Normal AI waited with four and a half
    // million in hand, and a year on its loan had taken all of it.
    let mut world = World::new();
    world.money = 8_000_000;
    let terms = loan("Large", 8_000_000);
    world.loans = 1;
    world.owed.push(AiLoan {
        payment: tpf3mp_ai::money::payment(&terms, MONTH).unwrap(),
        remaining: terms.amount,
        months_left: 48,
        terms,
    });
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Easy, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(2_400),
    );
    let said = brain.take_said();
    // Easy waits on one young line; not with this money on a loan.
    assert!(world.lines.len() >= 2, "{said:?}");
    assert!(
        !said.iter().any(|l| l.starts_with("waits to see what its")),
        "{said:?}"
    );
}

#[test]
fn a_line_that_earns_nothing_is_closed_after_its_first_months() {
    let (mut world, mut brain, now) = a_running_bus_line();
    let line = world.lines[0].id;
    world.month_every = Some(Duration::from_secs(60));
    // Earning a little, through its first months: kept.
    world.line_income = Some(|_| 4_000);
    for v in &mut world.vehicles {
        v.worn = 4;
    }
    let now = play(&mut brain, &mut world, now, Duration::from_secs(600));
    assert!(world.lines.iter().any(|l| l.id == line));
    // Earning nothing yet, riders waiting for it: on its way, kept.
    world.line_income = Some(|_| 0);
    world.lines[0].waiting = 12;
    let now = play(&mut brain, &mut world, now, Duration::from_secs(600));
    assert!(world.lines.iter().any(|l| l.id == line));
    // Earning nothing, no one aboard or waiting: closed, not waiting for it
    // to settle.
    world.lines[0].waiting = 0;
    play(&mut brain, &mut world, now, Duration::from_secs(600));
    let said = brain.take_said();
    assert!(!world.lines.iter().any(|l| l.id == line), "{said:?}");
    assert!(
        said.iter()
            .any(|l| l.starts_with("closes ") && l.contains("which earned nothing")),
        "{said:?}"
    );
}

#[test]
fn a_line_whose_round_takes_most_of_a_year_is_given_time_for_two_before_it_is_closed() {
    let (mut world, mut brain, now) = a_running_bus_line();
    let line = world.lines[0].id;
    world.month_every = Some(Duration::from_secs(60));
    // Earning nothing, no one aboard or waiting, its bus seven months old:
    // but a round of it takes 1,100 s, nine months, as between two towns.
    world.line_income = Some(|_| 0);
    world.lines[0].round = 1_100;
    for v in &mut world.vehicles {
        v.worn = 4;
        v.age = 7;
    }
    let now = play(&mut brain, &mut world, now, Duration::from_secs(600));
    let said = brain.take_said();
    assert!(
        world.lines.iter().any(|l| l.id == line),
        "its first riders are still aboard somewhere: {said:?}"
    );
    // Two rounds on, 19 months old, still nothing: closed.
    for v in &mut world.vehicles {
        v.age = 19;
    }
    play(&mut brain, &mut world, now, Duration::from_secs(600));
    let said = brain.take_said();
    assert!(!world.lines.iter().any(|l| l.id == line), "{said:?}");
}

#[test]
fn a_line_between_towns_losing_a_little_in_its_first_year_is_kept_for_its_rounds() {
    // Run 76: a bus line between two towns closed having lost 15,717 over
    // its first year, a round of it most of a year; the same line took
    // 184,000 to 316,000 a year in runs 68 and 70.
    let (mut world, mut brain, now) = a_running_bus_line();
    let line = world.lines[0].id;
    world.month_every = Some(Duration::from_secs(60));
    // Losing money, riders aboard, its bus a year old and a twentieth
    // through its life: but a round of it takes 1,000 s.
    world.line_profit = Some(|_| -40_000);
    world.line_income = Some(|_| 10_000);
    world.lines[0].round = 1_000;
    world.lines[0].load = 40;
    for v in &mut world.vehicles {
        v.worn = 6;
        v.age = 12;
    }
    let now = play(&mut brain, &mut world, now, Duration::from_secs(600));
    let said = brain.take_said();
    assert!(
        world.lines.iter().any(|l| l.id == line),
        "three rounds of it first: {said:?}"
    );
    // Three rounds on, 26 months old, and losing still: closed.
    for v in &mut world.vehicles {
        v.age = 26;
    }
    play(&mut brain, &mut world, now, Duration::from_secs(600));
    let said = brain.take_said();
    assert!(!world.lines.iter().any(|l| l.id == line), "{said:?}");
}

#[test]
fn a_town_other_companies_serve_is_passed_over_for_one_they_do_not() {
    // Didcot, the larger, has five stops of another company's: Ely first.
    let mut world = World::new();
    world.towns[0].rivals = 5;
    world.money = 3_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(300),
    );
    let said = brain.take_said();
    assert!(
        world
            .lines
            .first()
            .is_some_and(|l| l.name.as_str().starts_with("Ely")),
        "{said:?}"
    );
}

#[test]
fn a_town_pair_another_companys_line_joins_gets_no_train_of_its_own() {
    let mut world = World::new();
    // A settled line of its own that earns: a passenger train waits on one.
    an_earning_line(&mut world);
    world.money = 60_000_000;
    world.towns[0].linked = BoundedVec::new(vec![TownId(2)]).unwrap();
    world.towns[1].linked = BoundedVec::new(vec![TownId(1)]).unwrap();
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Normal, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(2_400),
    );
    let said = brain.take_said();
    assert_eq!(world.passenger_stations, 0, "{said:?}");
}

#[test]
fn a_town_by_its_passenger_station_gets_buses_to_that_station() {
    let mut world = World::new();
    // Its towns built up: its stations reach their houses.
    world.built_up();
    // A settled line of its own that earns: a passenger train waits on one.
    an_earning_line(&mut world);
    world.money = 60_000_000;
    world.month_every = Some(Duration::from_secs(60));
    world.wear_per_month = 1;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Normal, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(3_600),
    );
    let said = brain.take_said();
    assert_eq!(world.passenger_stations, 2, "{said:?}");
    assert!(
        said.iter()
            .any(|l| l.starts_with("plans buses to its station in")),
        "{said:?}"
    );
    // That town's bus line stops by the station, a walk from its trains.
    let stations: Vec<Pos> = world
        .stations
        .iter()
        .filter(|s| world.rail_stations.contains(&s.id))
        .map(|s| s.pos)
        .collect();
    let near = |p: Pos| {
        stations.iter().any(|s| {
            (f64::from(p.x - s.x) / 1000.0).hypot(f64::from(p.y - s.y) / 1000.0)
                <= tpf3mp_ai::rail::WALK
        })
    };
    let fed = world.lines.iter().any(|l| {
        !world.line_modes.contains(&(l.id, 7))
            && l.stops.iter().any(|s| {
                world
                    .stations
                    .iter()
                    .find(|st| st.id == *s)
                    .is_some_and(|st| near(st.pos))
            })
    });
    assert!(fed, "{said:?}");
}

#[test]
fn buses_to_its_station_come_before_its_young_lines_wait_and_cargo() {
    // Its lines never settle here: Normal waits on two young ones. A cargo
    // to carry waits too.
    let mut world = World::new();
    // Its towns built up: its stations reach their houses.
    world.built_up();
    // A settled line of its own that earns: a passenger train waits on one.
    an_earning_line(&mut world);
    world.money = 60_000_000;
    world.industries = mills();
    ely_needs_planks(&mut world, 0, 60, pos(5_320.0, -280.0));
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Normal, None);
    brain.carry_cargo(true);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(3_600),
    );
    let said = brain.take_said();
    let bought = said
        .iter()
        .filter(|l| l.starts_with("buys a train"))
        .count();
    assert_eq!(bought, 1, "one train, said once: {said:?}");
    let opened = said
        .iter()
        .position(|l| l.starts_with("opened a rail line carrying passengers"))
        .unwrap_or_else(|| panic!("{said:?}"));
    let next = said[opened + 1..]
        .iter()
        .find(|l| l.starts_with("plans "))
        .unwrap_or_else(|| panic!("{said:?}"));
    assert!(
        next.starts_with("plans buses to its station in"),
        "{said:?}"
    );
}

#[test]
fn a_rail_depot_whose_track_would_touch_what_stands_goes_elsewhere_before_anything_is_built() {
    // Run 44: a cement railway laid, its depot built, the depot's track
    // refused ("Collision") and the line given up, four million spent.
    let mut world = World::new();
    // A settled line of its own that earns: a railway waits on one.
    an_earning_line(&mut world);
    world.small_towns();
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 400)],
    )];
    ely_needs_planks(&mut world, 0, 300, pos(5_320.0, -280.0));
    world.money = 30_000_000;
    world.rail_link_touches = 1;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    let trial = said
        .iter()
        .filter(|l| l.starts_with("a rail depot's track would be refused"))
        .count();
    assert_eq!(trial, 1, "{said:?}");
    assert!(
        !said
            .iter()
            .any(|l| l.starts_with("its depot's track was refused")),
        "{said:?}"
    );
    let depot = world
        .depots
        .iter()
        .find(|d| d.file.as_str().contains("/rail/"))
        .expect("a rail depot");
    assert!(depot.connected, "{said:?}");
    assert!(
        said.iter()
            .any(|l| l.starts_with("runs a train on a rail line carrying planks")),
        "{said:?}"
    );
}

#[test]
fn an_ai_opens_its_first_line_only_after_the_rooms_ai_players_before_it() {
    let mut world = World::new();
    world.money = 3_000_000;
    let mut brain = Brain::new(seat(), "Lindqvist Lines", AiDifficulty::Hard, None);
    let start = Instant::now();
    brain.first_line_after(start + Duration::from_secs(300));
    let now = play(&mut brain, &mut world, start, Duration::from_secs(280));
    let said = brain.take_said();
    assert_eq!(world.company, Some(1), "founded meanwhile: {said:?}");
    assert!(world.lines.is_empty(), "{said:?}");
    let waits = said
        .iter()
        .filter(|l| *l == "lets the room's other AI players start first")
        .count();
    assert_eq!(waits, 1, "{said:?}");
    play(&mut brain, &mut world, now, Duration::from_secs(320));
    let said = brain.take_said();
    assert!(!world.lines.is_empty(), "{said:?}");
}

#[test]
fn a_passenger_train_that_lost_money_is_not_followed_by_another() {
    // Run 46: the Hard AI closed a passenger train that lost 695,803 in
    // its first eight months, and planned another at once.
    let mut world = World::new();
    // Its towns built up: its stations reach their houses.
    world.built_up();
    // A settled line of its own that earns: a passenger train waits on one.
    an_earning_line(&mut world);
    world.money = 60_000_000;
    // A third large town, 6 km from the others: another pair to join.
    let mut third = world.towns[0].clone();
    third.id = TownId(3);
    third.name = Text::new("Witney").unwrap();
    let shift = |p: Pos| Pos {
        x: p.x,
        y: p.y + 6_000_000,
        z: p.z,
    };
    third.pos = shift(third.pos);
    third.centres = BoundedVec::new(third.centres.iter().map(|c| shift(*c)).collect()).unwrap();
    world.towns.push(third);
    world.month_every = Some(Duration::from_secs(30));
    world.wear_per_month = 1;
    world.line_profit = Some(|l| {
        if l.name.as_str().ends_with("train") {
            -3_000_000
        } else {
            200_000
        }
    });
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(3_600),
    );
    let said = brain.take_said();
    let planned = said
        .iter()
        .filter(|l| l.starts_with("plans a rail line carrying passengers"))
        .count();
    let closed = said
        .iter()
        .position(|l| l.starts_with("closes ") && l.contains("train"))
        .unwrap_or_else(|| panic!("{said:?}"));
    assert!(
        !said[closed..]
            .iter()
            .any(|l| l.starts_with("plans a rail line carrying passengers")),
        "{said:?}"
    );
    assert!(planned >= 1, "{said:?}");
    // Its memo keeps the loss for a next driver, read as before by one.
    let memo = tpf3mp_ai::Memo::read(&brain.memo()).unwrap();
    assert!(
        memo.closed
            .iter()
            .any(|(_, kind, made)| *kind == 3 && *made < 0)
    );
}

#[test]
fn the_previous_memo_keeps_long_platforms_and_never_invents_a_loop() {
    let saved = tpf3mp_ai::Memo {
        rail_lines: vec![4, 8],
        long: vec![4, 8],
        looped: vec![(4, 1)],
        ..tpf3mp_ai::Memo::default()
    };
    let mut bytes = postcard::to_allocvec(&saved).unwrap();
    // The last two layouts lacked the launch garages, and
    // before that, the deferred sidings.
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(tpf3mp_ai::Memo::read(&bytes), Some(saved.clone()));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(tpf3mp_ai::Memo::read(&bytes), Some(saved));
}

#[test]
fn a_memo_from_before_closed_lines_were_kept_reads_on() {
    #[derive(serde::Serialize)]
    struct Before {
        served: Vec<u32>,
        given_up: Vec<u32>,
        cargo_lines: Vec<(u32, String)>,
        rail_lines: Vec<u32>,
        looped: Vec<(u32, u8)>,
    }
    let bytes = postcard::to_allocvec(&Before {
        served: vec![7],
        given_up: vec![9],
        cargo_lines: vec![(4, "::/cargos/planks/planks.cargo".into())],
        rail_lines: vec![4],
        looped: vec![(4, 1)],
    })
    .unwrap();
    let memo = tpf3mp_ai::Memo::read(&bytes).unwrap();
    assert_eq!((memo.served, memo.given_up), (vec![7], vec![9]));
    assert_eq!(memo.rail_lines, [4]);
    assert!(memo.closed.is_empty());
}

#[test]
fn a_settled_line_about_breaking_even_is_kept_one_losing_much_is_closed() {
    // Run 47: a bus line closed for losing 561 in eight months.
    let (mut world, mut brain, now) = a_running_bus_line();
    let line = world.lines[0].id;
    for v in world.vehicles.iter_mut().filter(|v| v.line == Some(line)) {
        v.worn = 10;
    }
    world.month_every = Some(Duration::from_secs(60));
    world.line_income = Some(|_| 20_000);
    world.line_profit = Some(|_| -561);
    let now = play(&mut brain, &mut world, now, Duration::from_secs(600));
    let said = brain.take_said();
    assert!(world.lines.iter().any(|l| l.id == line), "{said:?}");
    // Earning 5,000 of the 25,000 it costs: closed.
    world.line_income = Some(|_| 5_000);
    world.line_profit = Some(|_| -20_000);
    play(&mut brain, &mut world, now, Duration::from_secs(600));
    let said = brain.take_said();
    assert!(!world.lines.iter().any(|l| l.id == line), "{said:?}");
}

#[test]
fn an_ai_whose_settled_lines_earn_less_than_its_loans_take_builds_on_with_its_cash() {
    // Run 47: 17 million in hand, its settled lines earning, if far less
    // than its 322,672 a month, and it held back.
    let mut world = World::new();
    world.small_towns();
    world.industries = mills();
    ely_needs_planks(&mut world, 0, 60, pos(5_320.0, -280.0));
    world.offers = vec![offer("Large", 27_000_000, 144, 10)];
    world.month_every = Some(Duration::from_secs(30));
    world.line_profit = Some(|_| 120_000);
    world.wear_per_month = 1;
    let mut brain = Brain::new(seat(), "Rossi Transport", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(2_400),
    );
    let said = brain.take_said();
    assert!(
        !said.iter().any(|l| l.starts_with("holds back")),
        "{said:?}"
    );
    assert!(world.lines.len() >= 3, "{said:?}");
}

#[test]
fn a_maker_another_company_carries_from_gets_no_line_of_its_own() {
    // Run 47: two cement railways from one plant, each losing 0.7 to 0.8
    // million in its first year.
    let mut world = World::new();
    world.small_towns();
    world.industries = mills();
    ely_needs_planks(&mut world, 0, 60, pos(5_320.0, -280.0));
    world.industries[0].carried = 1;
    world.money = 30_000_000;
    world.month_every = Some(Duration::from_secs(30));
    world.wear_per_month = 1;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    brain.carry_cargo(true);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(2_400),
    );
    let said = brain.take_said();
    assert!(!said.iter().any(|l| l.contains("planks from")), "{said:?}");
    assert!(
        world.line_modes.iter().all(|(_, m)| *m == 3),
        "buses only: {said:?}"
    );
}

#[test]
fn a_chain_whose_later_leg_finds_no_road_is_built_none_of() {
    // Runs 43 and 48: a meat railway from a farm that makes meat only of
    // grain, built first; the grain leg found no road after it, and the
    // railway ran empty. Here the forest's logs have no road to the
    // sawmill: nothing of the goods chain is built.
    let mut world = World::new();
    const GOODS: &str = "::/cargos/goods/goods.cargo";
    const PLANKS_: &str = "::/cargos/planks/planks.cargo";
    const LOGS: &str = "::/cargos/logs/logs.cargo";
    world.industries = vec![
        industry("Didcot Factory", 300.0, 200.0, &[PLANKS_], &[(GOODS, 0)]),
        industry("Witney Sawmill", -300.0, -300.0, &[LOGS], &[(PLANKS_, 0)]),
        industry("Wychwood Forest", 4_800.0, 300.0, &[], &[(LOGS, 150)]),
    ];
    world.towns[1].needs = BoundedVec::new(vec![AiNeed {
        cargo: Text::new(GOODS).unwrap(),
        supply: 0,
        limit: 80,
        at: pos(5_320.0, -280.0),
    }])
    .unwrap();
    world.no_road_from = Some(pos(4_800.0, 300.0));
    world.money = 3_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l == "plans a chain of 3 lines bringing goods to Ely"),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|l| l.starts_with("found no road for its chain's logs from Wychwood Forest")),
        "{said:?}"
    );
    assert!(
        world.line_modes.iter().all(|(_, m)| *m == 3),
        "buses only: {said:?}"
    );
}

#[test]
fn a_chains_line_is_not_judged_while_another_of_its_chain_is_young() {
    // Run 48: a fuel line closed six months in, eight minutes after the
    // crude oil line feeding its refinery opened.
    let mut world = World::new();
    const GOODS: &str = "::/cargos/goods/goods.cargo";
    const PLANKS_: &str = "::/cargos/planks/planks.cargo";
    world.industries = vec![
        industry("Didcot Factory", 300.0, 200.0, &[PLANKS_], &[(GOODS, 0)]),
        industry("Witney Sawmill", -300.0, -900.0, &[], &[(PLANKS_, 150)]),
    ];
    world.towns[1].needs = BoundedVec::new(vec![AiNeed {
        cargo: Text::new(GOODS).unwrap(),
        supply: 0,
        limit: 80,
        at: pos(5_320.0, -280.0),
    }])
    .unwrap();
    world.money = 3_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    let now = play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    let line = |world: &World, name: &str| {
        world
            .lines
            .iter()
            .find(|l| l.name.as_str().contains(name))
            .map(|l| l.id)
    };
    let goods = line(&world, "goods").unwrap_or_else(|| panic!("{said:?}"));
    let planks = line(&world, "planks").unwrap_or_else(|| panic!("{said:?}"));
    // Both losing much; the goods line settled, the planks line feeding its
    // factory still young.
    world.month_every = Some(Duration::from_secs(60));
    world.line_income = Some(|_| 1_000);
    world.line_profit = Some(|_| -200_000);
    for v in &mut world.vehicles {
        v.worn = if v.line == Some(planks) { 1 } else { 10 };
    }
    let now = play(&mut brain, &mut world, now, Duration::from_secs(600));
    let said = brain.take_said();
    assert!(line(&world, "goods") == Some(goods), "kept: {said:?}");
    // Both settled as a line is, not yet as a chain is: still kept (run 49
    // closed a fuel line its crude oil line a minute younger).
    for v in &mut world.vehicles {
        v.worn = 6;
    }
    let now = play(&mut brain, &mut world, now, Duration::from_secs(600));
    let said = brain.take_said();
    assert!(
        line(&world, "goods") == Some(goods),
        "kept as a chain: {said:?}"
    );
    // The planks line settled too: the chain judged, and closed.
    for v in &mut world.vehicles {
        v.worn = 10;
    }
    play(&mut brain, &mut world, now, Duration::from_secs(1_200));
    let said = brain.take_said();
    assert!(line(&world, "goods").is_none(), "{said:?}");
}

#[test]
fn a_memo_from_before_chains_were_kept_reads_on() {
    #[derive(serde::Serialize)]
    struct Before {
        served: Vec<u32>,
        given_up: Vec<u32>,
        cargo_lines: Vec<(u32, String)>,
        rail_lines: Vec<u32>,
        looped: Vec<(u32, u8)>,
        closed: Vec<(u32, u8, i64)>,
    }
    let bytes = postcard::to_allocvec(&Before {
        served: vec![7],
        given_up: vec![],
        cargo_lines: vec![],
        rail_lines: vec![],
        looped: vec![],
        closed: vec![(3, 3, -695_803)],
    })
    .unwrap();
    let memo = tpf3mp_ai::Memo::read(&bytes).unwrap();
    assert_eq!(memo.served, [7]);
    assert_eq!(memo.closed, [(3, 3, -695_803)]);
    assert!(memo.chains.is_empty());
}

#[test]
fn a_line_whose_last_months_pay_is_kept_whatever_its_year() {
    // Run 48: three bus lines closed eight months in for small losses over
    // a year whose first months, before riders found them, earned nothing.
    let (mut world, mut brain, now) = a_running_bus_line();
    let line = world.lines[0].id;
    for v in world.vehicles.iter_mut().filter(|v| v.line == Some(line)) {
        v.worn = 10;
    }
    world.month_every = Some(Duration::from_secs(60));
    world.line_income = Some(|_| 5_000);
    world.line_profit = Some(|_| -20_000);
    world.line_recent = Some(|_| 3_000);
    let now = play(&mut brain, &mut world, now, Duration::from_secs(600));
    let said = brain.take_said();
    assert!(world.lines.iter().any(|l| l.id == line), "kept: {said:?}");
    // Its last months losing too: closed.
    world.line_recent = Some(|_| -4_000);
    play(&mut brain, &mut world, now, Duration::from_secs(600));
    let said = brain.take_said();
    assert!(!world.lines.iter().any(|l| l.id == line), "{said:?}");
}

#[test]
fn a_chains_later_leg_long_enough_for_a_railway_is_checked_for_a_road_too() {
    // Run 49: a meat railway begun with money for another railway; its
    // grain leg, long enough for one, got neither railway nor road.
    let mut world = World::new();
    const GOODS: &str = "::/cargos/goods/goods.cargo";
    const PLANKS_: &str = "::/cargos/planks/planks.cargo";
    world.industries = vec![
        industry("Didcot Factory", 300.0, 200.0, &[PLANKS_], &[(GOODS, 0)]),
        industry("Wychwood Sawmill", 300.0, 4_200.0, &[], &[(PLANKS_, 150)]),
    ];
    world.towns[1].needs = BoundedVec::new(vec![AiNeed {
        cargo: Text::new(GOODS).unwrap(),
        supply: 0,
        limit: 80,
        at: pos(5_320.0, -280.0),
    }])
    .unwrap();
    world.no_road_from = Some(pos(300.0, 4_200.0));
    world.money = 30_000_000;
    world.small_towns();
    world.month_every = Some(Duration::from_secs(30));
    world.wear_per_month = 1;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(2_400),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l.starts_with("found no road for its chain's planks from Wychwood Sawmill")),
        "{said:?}"
    );
    assert!(
        !said.iter().any(|l| l.contains("goods from Didcot Factory")),
        "{said:?}"
    );
}

/// A settled bus line of the AI's that earns, far from Didcot and Ely: what
/// a passenger train waits on.
fn an_earning_line(world: &mut World) {
    world.stations.push(AiStation {
        id: StationId(9001),
        pos: pos(40_000.0, 40_000.0),
        terminals: 2,
        waiting: 0,
        ends: BoundedVec::default(),
        reach: None,
        catchables: BoundedVec::default(),
    });
    world.lines.push(AiLine {
        id: LineId(9000),
        name: Text::new("Far Bus").unwrap(),
        stops: BoundedVec::new(vec![StationId(9001), StationId(9001)]).unwrap(),
        vehicles: BoundedVec::new(vec![VehicleId(9002)]).unwrap(),
        load: 50,
        waiting: 0,
        profit: 1_200_000,
        income: Some(2_000_000),
        recent: Some(300_000),
        problems: 0,
        round: 0,
    });
    world.vehicles.push(AiVehicle {
        id: VehicleId(9002),
        line: Some(LineId(9000)),
        model: Text::new("vehicle/bus/good.mdl").unwrap(),
        worn: 10,
        idle: false,
        age: 0,
    });
}

#[test]
fn a_passenger_train_waits_for_station_places_that_reach_people() {
    // Runs 46 to 52: every AI passenger train lost money, its stations at
    // the towns' edges reaching 4 to 27 people. Towns of streets alone, no
    // house to reach: no line opened, its line given up before anything is
    // built.
    let mut world = World::new();
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l.starts_with("found no station place reaching people enough")),
        "{said:?}"
    );
    assert_eq!(world.passenger_stations, 0, "{said:?}");
    // Its towns built up: a line between them, its stations by their houses.
    let mut world = World::new();
    world.built_up();
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    assert_eq!(world.passenger_stations, 2, "{said:?}");
}
#[test]
fn a_young_chains_losses_hold_nothing_back() {
    // Run 50: its oil chain's lines six months in, losing as a young chain
    // does, its bus lines earning: it held back.
    let mut world = World::new();
    const GOODS: &str = "::/cargos/goods/goods.cargo";
    const PLANKS_: &str = "::/cargos/planks/planks.cargo";
    world.industries = vec![
        industry("Didcot Factory", 300.0, 200.0, &[PLANKS_], &[(GOODS, 0)]),
        industry("Witney Sawmill", -300.0, -900.0, &[], &[(PLANKS_, 150)]),
    ];
    world.towns[1].needs = BoundedVec::new(vec![AiNeed {
        cargo: Text::new(GOODS).unwrap(),
        supply: 0,
        limit: 80,
        at: pos(5_320.0, -280.0),
    }])
    .unwrap();
    world.small_towns();
    world.offers = vec![offer("Large", 27_000_000, 144, 10)];
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    let now = play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    brain.take_said();
    world.month_every = Some(Duration::from_secs(60));
    world.line_profit = Some(|l| {
        let name = l.name.as_str();
        if name.contains("goods") || name.contains("planks") {
            -600_000
        } else {
            120_000
        }
    });
    for v in &mut world.vehicles {
        v.worn = 6;
    }
    // Its first month's books in: its lines' year as above.
    let now = play(&mut brain, &mut world, now, Duration::from_secs(90));
    brain.take_said();
    play(&mut brain, &mut world, now, Duration::from_secs(600));
    let said = brain.take_said();
    assert!(
        !said.iter().any(|l| l.starts_with("holds back")),
        "{said:?}"
    );
}

#[test]
fn a_chain_none_of_whose_lines_carries_anything_is_closed_before_its_year() {
    // Run 51: a fuel railway and the crude oil trucks feeding its refinery
    // earned nothing for months, the railway losing 495,000.
    let mut world = World::new();
    const GOODS: &str = "::/cargos/goods/goods.cargo";
    const PLANKS_: &str = "::/cargos/planks/planks.cargo";
    world.industries = vec![
        industry("Didcot Factory", 300.0, 200.0, &[PLANKS_], &[(GOODS, 0)]),
        industry("Witney Sawmill", -300.0, -900.0, &[], &[(PLANKS_, 150)]),
    ];
    world.towns[1].needs = BoundedVec::new(vec![AiNeed {
        cargo: Text::new(GOODS).unwrap(),
        supply: 0,
        limit: 80,
        at: pos(5_320.0, -280.0),
    }])
    .unwrap();
    world.money = 3_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    let now = play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    let line = |world: &World, name: &str| {
        world
            .lines
            .iter()
            .find(|l| l.name.as_str().contains(name))
            .map(|l| l.id)
    };
    assert!(line(&world, "goods").is_some(), "{said:?}");
    // Past its first months, short of a chain's year: one line earning, the
    // chain kept.
    world.month_every = Some(Duration::from_secs(60));
    world.line_profit = Some(|_| -20_000);
    world.line_income = Some(|l| {
        if l.name.as_str().contains("planks") {
            3_000
        } else {
            0
        }
    });
    for v in &mut world.vehicles {
        v.worn = 6;
    }
    let now = play(&mut brain, &mut world, now, Duration::from_secs(600));
    let said = brain.take_said();
    assert!(line(&world, "goods").is_some(), "kept: {said:?}");
    // Neither earning, nothing aboard or waiting: closed.
    world.line_income = Some(|_| 0);
    play(&mut brain, &mut world, now, Duration::from_secs(1_200));
    let said = brain.take_said();
    assert!(line(&world, "goods").is_none(), "{said:?}");
    assert!(line(&world, "planks").is_none(), "{said:?}");
}

#[test]
fn a_cargo_railway_waits_until_its_settled_lines_earn_what_a_train_costs() {
    // Run 51: a fuel railway, its refinery fed by one crude oil truck,
    // took 146,000 against 930,000 a year and its company below nothing.
    let mut world = World::new();
    world.small_towns();
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 400)],
    )];
    // 135 a year over 3.7 km: 1.9 million in fares, worth a railway of
    // its price and short of what begins one unproven.
    ely_needs_planks(&mut world, 0, 135, pos(5_320.0, -280.0));
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    let now = play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    assert!(
        !world.line_modes.iter().any(|(_, m)| *m == 7),
        "no railway yet: {said:?}"
    );
    // A line of its own earning what a train costs: then the railway.
    an_earning_line(&mut world);
    play(&mut brain, &mut world, now, Duration::from_secs(1_800));
    let said = brain.take_said();
    assert!(world.line_modes.iter().any(|(_, m)| *m == 7), "{said:?}");
}

#[test]
fn a_passenger_lines_depot_stands_beside_its_line_not_beyond_into_its_town() {
    // Run 59: every place beyond a passenger line's stations' outer ends,
    // facing into their towns, touched what stood there.
    let mut world = World::new();
    world.built_up();
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    assert_eq!(world.passenger_stations, 2, "{said:?}");
    let depot = world
        .depots
        .iter()
        .find(|d| d.file.as_str().contains("/rail/"))
        .expect("a rail depot");
    let at = P::of(depot.at);
    let mut stations: Vec<P> = world
        .stations
        .iter()
        .filter(|s| world.rail_stations.contains(&s.id))
        .map(|s| P::of(s.pos))
        .collect();
    stations.sort_by(|a, b| a.flat_distance(at).total_cmp(&b.flat_distance(at)));
    let (own, other) = (stations[0], stations[1]);
    // Towards the other station from its own: by the line's run out.
    assert!(
        at.flat_distance(other) < own.flat_distance(other),
        "{at:?} by {own:?}, the other {other:?}"
    );
}

#[test]
fn a_passenger_station_gets_a_street_along_its_front_joined_to_the_towns() {
    // Run 54: its stations among the houses, no street at their front,
    // reached 0 and 1 people in the game's catchment, counted along the
    // streets from a station's entrance; the fixture player's, a street
    // along its building, 13 to 48.
    let mut world = World::new();
    world.built_up();
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    assert_eq!(world.passenger_stations, 2, "{said:?}");
    assert_eq!(world.roads.len(), 2, "one for each station: {said:?}");
    for road in &world.roads {
        let v = &road.polyline.vertices;
        assert_eq!(v.len(), 3);
        // Along the front, 60 m, then on to a town street: at its end, a
        // node there, or its middle, which it splits, whichever is nearer
        // (run 57: joined to a street's middle 159 m off, a town street's
        // end 45 m off, its station reached no one).
        let (a, b) = (P::of(v[0].pos), P::of(v[1].pos));
        assert!((a.flat_distance(b) - 60.0).abs() < 1.0, "{a:?} {b:?}");
        let street = world
            .streets
            .iter()
            .find(|s| [s.a, s.b, s.mid].contains(&v[2].pos))
            .expect("at a street's end or middle");
        match &v[2].resolve {
            Resolve::Split(_) => assert_eq!(street.mid, v[2].pos),
            Resolve::Node(Network::Street) => assert_ne!(street.mid, v[2].pos),
            other => panic!("{other:?}"),
        }
        let to = P::of(v[2].pos);
        assert!(to.flat_distance(b) <= P::of(street.mid).flat_distance(b) + 1e-6);
        // 30 m off the station's track, on its building's side.
        let near = world
            .stations
            .iter()
            .filter(|s| world.rail_stations.contains(&s.id))
            .map(|s| P::of(s.pos))
            .any(|o| (o.flat_distance(a) - 30.0f64.hypot(30.0)).abs() < 15.0);
        assert!(near, "by a station: {a:?}");
    }
    assert!(
        said.iter()
            .any(|l| l.starts_with("joins its station to the town's streets")),
        "{said:?}"
    );
}

#[test]
fn a_station_whose_nearest_street_is_refused_joins_the_next() {
    // Run 56: the nearest street to one station refused at every place
    // along its front, the station left reaching no one.
    let mut world = World::new();
    world.built_up();
    world.money = 30_000_000;
    world.refuse_roads = 3;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    let refused = said
        .iter()
        .filter(|l| l.starts_with("its station's street would be refused"))
        .count();
    assert_eq!(refused, 3, "{said:?}");
    assert_eq!(world.roads.len(), 2, "both stations joined: {said:?}");
}

#[test]
fn an_ai_whose_settled_lines_earn_opens_twice_as_many_young_lines_at_once() {
    // Run 52: three young lines at a time, nine months each to settle; some
    // four lines a year, all paying, its loan idle. Hard waits on six.
    let mut world = World::new();
    world.small_towns();
    // Twelve more towns, 6 km apart: room for more lines than it waits on.
    for n in 0..12 {
        let mut town = world.towns[0].clone();
        town.id = TownId(10 + n);
        town.name = Text::lossy(&format!("Town {n}"));
        let shift = |p: Pos| Pos {
            x: p.x + 6_000_000 * i32::try_from(n % 3).unwrap(),
            y: p.y + 6_000_000 * (1 + i32::try_from(n / 3).unwrap()),
            z: p.z,
        };
        town.pos = shift(town.pos);
        town.centres = BoundedVec::new(town.centres.iter().map(|c| shift(*c)).collect()).unwrap();
        // Its streets: a 1 km grid of 100 m blocks, as Didcot's and Ely's.
        let (cx, cy) = (
            f64::from(town.pos.x) / 1000.0,
            f64::from(town.pos.y) / 1000.0,
        );
        for i in -5..=5 {
            for j in -5..5 {
                let (x, y) = (cx + f64::from(i) * 100.0, cy + f64::from(j) * 100.0);
                world.streets.push(street(pos(x, y), pos(x, y + 100.0)));
                world.streets.push(street(
                    pos(y - cy + cx, x - cx + cy),
                    pos(y - cy + cx + 100.0, x - cx + cy),
                ));
            }
        }
        world.towns.push(town);
    }
    world.money = 30_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    let now = play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(1_200),
    );
    let said = brain.take_said();
    // Nothing proven yet: Hard's six.
    assert_eq!(world.lines.len(), 6, "{said:?}");
    // Two settled lines of its own earning: up to twelve young ones.
    an_earning_line(&mut world);
    let mut second = world.lines.last().unwrap().clone();
    second.id = LineId(9010);
    second.vehicles = BoundedVec::new(vec![VehicleId(9012)]).unwrap();
    world.lines.push(second);
    let mut bus = world.vehicles.last().unwrap().clone();
    bus.id = VehicleId(9012);
    bus.line = Some(LineId(9010));
    world.vehicles.push(bus);
    play(&mut brain, &mut world, now, Duration::from_secs(2_400));
    let said = brain.take_said();
    let young = world.lines.iter().filter(|l| l.id.0 < 9000).count();
    assert_eq!(young, 12, "{said:?}");
}

/// `people` of town `from`'s (by index) work and shop in town `to`, none
/// of them riding a line yet.
fn travel(world: &mut World, from: usize, to: usize, people: u32) {
    let to = world.towns[to].id;
    let mut travel: Vec<AiTravel> = world.towns[from].travel.iter().copied().collect();
    travel.push(AiTravel {
        to,
        people,
        riding: 0,
        services: 0,
    });
    world.towns[from].travel = BoundedVec::new(travel).unwrap();
}

#[test]
fn only_a_published_connection_changes_a_rivals_bus_plan() {
    // Identical public worlds must allow the same opportunity. A plan
    // inside one driver's process must not pre-empt a rival. Once a line
    // appears in the town window, both players can react to it.
    let mut world = World::new();
    travel(&mut world, 0, 1, 80);
    travel(&mut world, 1, 0, 60);
    world.money = 3_000_000;
    world.towns[0].linked = BoundedVec::new(vec![TownId(2)]).unwrap();
    let mut second = Brain::new(seat(), "Lindqvist Lines", AiDifficulty::Normal, None);
    let start = Instant::now();
    let now = play(&mut second, &mut world, start, Duration::from_secs(600));
    let said = second.take_said();
    assert!(
        !said.iter().any(|l| l.contains("between Didcot and Ely")),
        "{said:?}"
    );
    assert!(said.iter().any(|l| l.starts_with("plans ")), "{said:?}");
    world.towns[0].linked = BoundedVec::default();
    play(&mut second, &mut world, now, Duration::from_secs(900));
    let said = second.take_said();
    assert!(
        said.iter().any(|l| l.contains("between Didcot and Ely")),
        "{said:?}"
    );
}

#[test]
fn no_instalments_while_waiting_for_the_opening_survey() {
    let mut world = World::new();
    let mut brain = Brain::new(seat(), "Waiting", AiDifficulty::Normal, None);
    let start = Instant::now();
    brain.first_line_after(start + Duration::from_secs(200));
    let now = play(&mut brain, &mut world, start, Duration::from_secs(190));
    assert_eq!(world.company, Some(1));
    assert_eq!(world.loans_taken, 0);
    play(&mut brain, &mut world, now, Duration::from_secs(100));
    assert_eq!(world.loans_taken, 1);
}

#[test]
fn two_towns_whose_people_travel_between_them_get_a_bus_line_through_both() {
    let mut world = World::new();
    // Didcot and Ely, 5 km apart: 140 of their people work and shop in
    // the other, by car.
    travel(&mut world, 0, 1, 80);
    travel(&mut world, 1, 0, 60);
    // Money for a line between towns as it reckons one: its buses, its
    // stops and a depot among houses.
    world.money = 3_000_000;
    let mut brain = Brain::new(seat(), "Rossi Transport", AiDifficulty::Normal, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    let said = brain.take_said();
    assert!(
        said.iter().any(|l| l.starts_with(
            "plans a bus line between Didcot and Ely: 140 of their people travel between them"
        )),
        "{said:?}"
    );
    // Its first line, before any town's own buses: a fare pays by the
    // metre, and these riders go 5 km.
    let line = &world.lines[0];
    assert_eq!(line.name.as_str(), "Didcot - Ely Bus", "{said:?}");
    let towns: Vec<Option<u32>> = line
        .stops
        .iter()
        .map(|id| {
            let station = world.stations.iter().find(|s| s.id == *id).unwrap();
            world.town_of(station.pos)
        })
        .collect();
    assert!(
        towns.contains(&Some(1)) && towns.contains(&Some(2)),
        "stops in both towns: {towns:?}"
    );
    // Each town's stops together, so a bus runs through each once a round.
    let changes = towns.windows(2).filter(|w| w[0] != w[1]).count();
    assert_eq!(changes, 1, "{towns:?}");
    // 140 people at three in five, some 53 fares a year over 5 km: the
    // buses that carries, of the model it buys.
    let buses = world
        .vehicles
        .iter()
        .filter(|v| v.line == Some(line.id))
        .count();
    assert!((1..=4).contains(&buses), "{buses} buses: {said:?}");
    // Its depot in the larger town, Didcot.
    assert!(
        world
            .depots
            .iter()
            .any(|d| d.connected && world.town_of(d.at) == Some(1)),
        "{:?}",
        world.depots
    );
    // The pair is served: no second line between them.
    let between = world
        .lines
        .iter()
        .filter(|l| l.name.as_str() == "Didcot - Ely Bus")
        .count();
    assert_eq!(between, 1);
}

#[test]
fn towns_whose_people_already_ride_between_them_get_no_bus_line() {
    let mut world = World::new();
    travel(&mut world, 0, 1, 80);
    travel(&mut world, 1, 0, 60);
    // Another company's line carries them all.
    for town in &mut world.towns {
        let riding: Vec<AiTravel> = town
            .travel
            .iter()
            .map(|t| AiTravel {
                riding: t.people,
                ..*t
            })
            .collect();
        town.travel = BoundedVec::new(riding).unwrap();
    }
    let mut brain = Brain::new(seat(), "Rossi Transport", AiDifficulty::Normal, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    let said = brain.take_said();
    assert!(
        !said.iter().any(|l| l.contains("between Didcot and Ely")),
        "{said:?}"
    );
    assert!(
        said.iter().any(|l| l.starts_with("opened a bus line in")),
        "a town's own buses, as before: {said:?}"
    );
}

#[test]
fn a_cargo_goes_to_the_town_that_pays_most_not_the_nearest() {
    let mut world = World::new();
    world.industries = vec![industry(
        "Witney Sawmill",
        2_000.0,
        -200.0,
        &[],
        &[(PLANKS, 120)],
    )];
    // Both towns take planks: Didcot 2 km from the sawmill, Ely 3 km.
    let need = |at: Pos| tpf3mp_bridge::ai::AiNeed {
        cargo: Text::new(PLANKS).unwrap(),
        supply: 0,
        limit: 60,
        at,
    };
    world.towns[0].needs = BoundedVec::new(vec![need(pos(20.0, 30.0))]).unwrap();
    world.towns[1].needs = BoundedVec::new(vec![need(pos(5_020.0, 30.0))]).unwrap();
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|l| l.starts_with("plans a truck line carrying planks from Witney Sawmill to Ely")),
        "the further town pays more a plank: {said:?}"
    );
}

/// A works at (x, y) that takes `input` and could make `most` of `output`
/// a year, making `made` of it, all of that carried on by someone.
fn works(
    name: &str,
    x: f64,
    y: f64,
    input: &str,
    output: &str,
    made: u32,
    most: u32,
) -> AiIndustry {
    let mut works = industry(name, x, y, &[input], &[(output, most)]);
    let mut outputs: Vec<AiOutput> = works.outputs.iter().cloned().collect();
    for o in &mut outputs {
        o.per_year = made;
    }
    works.outputs = BoundedVec::new(outputs).unwrap();
    works.shipped = made;
    works
}

#[test]
fn a_raw_material_goes_to_the_works_that_pays_most_for_carrying_it() {
    let mut world = World::new();
    // A farm by Didcot and two livestock farms that make a little, carried
    // on, of what they could: one 900 m off, one 4.7 km, by Ely. No town
    // needs grain.
    world.industries = vec![
        industry("Witney Farm", 300.0, 300.0, &[], &[(GRAIN, 120)]),
        works(
            "Near Livestock Farm",
            -400.0,
            -300.0,
            GRAIN,
            PLANKS,
            20,
            200,
        ),
        works("Far Livestock Farm", 5_000.0, 400.0, GRAIN, PLANKS, 20, 200),
    ];
    world.money = 5_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    let said = brain.take_said();
    assert!(
        said.iter().any(|l| l.starts_with(
            "plans a truck line carrying grain from Witney Farm to Far Livestock Farm: 120 a year"
        )),
        "the further works pays more a load: {said:?}"
    );
    // It unloads at the works' own station.
    let line = world
        .lines
        .iter()
        .find(|l| l.name.as_str() == "Witney Farm grain")
        .unwrap_or_else(|| panic!("{said:?}"));
    assert_eq!(Some(line.stops[1]), world.industries[2].station, "{said:?}");
}

#[test]
fn a_road_far_longer_than_the_straight_line_is_no_truck_line() {
    // Run 70: stone trucks over 4.6 km of road for a fare paid over 2.8 km
    // took a year and a half over their first load.
    let cargo_world = |road: u32| {
        let mut world = World::new();
        world.industries = mills();
        ely_needs_planks(&mut world, 0, 60, pos(5_320.0, -280.0));
        world.road_length = Some(road);
        world
    };
    let said_of = |mut world: World| {
        let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
        play(
            &mut brain,
            &mut world,
            Instant::now(),
            Duration::from_secs(1_800),
        );
        (brain.take_said(), world)
    };
    // 5.6 km between them: by a road of 6 km, a truck line.
    let (said, world) = said_of(cargo_world(6_000));
    assert!(world.line_modes.iter().any(|(_, m)| *m == 4), "{said:?}");
    // By a road of 30 km, none: its trucks would make a quarter of the
    // rounds.
    let (said, world) = said_of(cargo_world(30_000));
    assert!(!world.line_modes.iter().any(|(_, m)| *m == 4), "{said:?}");
    assert!(
        said.iter().any(|l| l
            == "found the road from Witney Sawmill to Ely 30000 m long, too far for what its trucks would earn"),
        "{said:?}"
    );
}

#[test]
fn a_works_no_one_carries_from_takes_nothing() {
    // Run 67: an oil railway to a refinery no one carried from ran empty,
    // nothing waiting at its well.
    let mut world = World::new();
    world.industries = vec![
        industry("Witney Farm", 300.0, 300.0, &[], &[(GRAIN, 120)]),
        works("Idle Livestock Farm", 5_000.0, 400.0, GRAIN, PLANKS, 0, 200),
    ];
    world.money = 5_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(600),
    );
    let said = brain.take_said();
    assert!(
        !said.iter().any(|l| l.contains("carrying grain")),
        "{said:?}"
    );
}

#[test]
fn a_works_already_turning_out_all_it_can_takes_no_more() {
    let mut world = World::new();
    world.industries = vec![
        industry("Witney Farm", 300.0, 300.0, &[], &[(GRAIN, 120)]),
        // Making all it can: another company feeds it and carries from it.
        works(
            "Busy Livestock Farm",
            5_000.0,
            400.0,
            GRAIN,
            PLANKS,
            200,
            200,
        ),
    ];
    world.money = 5_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(600),
    );
    let said = brain.take_said();
    assert!(
        !said.iter().any(|l| l.contains("carrying grain")),
        "{said:?}"
    );
}

fn freight_start() -> World {
    let mut world = World::new();
    world.small_towns();
    world.industries = vec![industry(
        "Witney Sawmill",
        1_800.0,
        900.0,
        &[],
        &[(PLANKS, 240)],
    )];
    ely_needs_planks(&mut world, 0, 200, pos(9_800.0, -280.0));
    world.money = 15_000_000;
    world
}

#[test]
fn try_longer_ground_sections_then_requote_short_ones_if_refused() {
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let run = |limit| {
            let mut w = freight_start();
            w.track_limit = limit;
            w.track_per_metre = Some(170.0);
            let mut brain = Brain::new(seat(), "Mainline", difficulty, None);
            play(&mut brain, &mut w, Instant::now(), Duration::from_secs(900));
            let said = brain.take_said();
            assert!(
                w.lines
                    .iter()
                    .any(|l| w.line_modes.contains(&(l.id, 7)) && !l.vehicles.is_empty()),
                "{said:?}"
            );
            let orders: Vec<_> = w
                .actions
                .iter()
                .filter_map(|(_, a)| match a {
                    Action::BuildTrack(b) => Some(b.polyline.links.len()),
                    _ => None,
                })
                .collect();
            (w, orders, said)
        };
        let (w, orders, _) = run(None);
        assert!(orders.iter().any(|&n| n > 6), "{difficulty:?} {orders:?}");
        let (fallback, short, said) = run(Some(6));
        assert!(short.iter().all(|&n| n <= 6));
        assert!(orders.len() < short.len());
        assert_eq!(w.ground_track, fallback.ground_track, "same railway");
        assert_eq!(w.rail_stations.len(), 2);
        assert_eq!(fallback.rail_stations.len(), 2);
        assert!(
            said.iter().any(|s| s.contains("shorter track orders")),
            "{said:?}"
        );
    }
}

#[test]
fn no_track_before_the_first_delivery_is_funded() {
    // At 60 km/h the train cannot even reach the far end in four months.
    // The company has the price of the track and train, but its bank
    // collects instalments throughout construction, loading and travel.
    let mut world = freight_start();
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    let loan = offer("Large", 15_000_000, 12, 4);
    world.loans = 1;
    world.owed.push(AiLoan {
        payment: tpf3mp_ai::money::payment(&loan, MONTH).unwrap(),
        terms: loan,
        remaining: 15_000_000,
        months_left: 12,
    });
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    let said = brain.take_said();
    assert!(said.iter().any(|s| s.contains("first fare")), "{said:?}");
    assert!(
        world.rail_stations.is_empty() && world.track_laid == 0.0,
        "{said:?}"
    );
}

#[test]
fn high_gross_fares_do_not_justify_a_loss_making_locomotive() {
    let mut world = freight_start();
    world.engine_running = 7_000_000;
    let mut brain = Brain::new(seat(), "Tanaka Express", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    let said = brain.take_said();
    assert!(
        world.rail_stations.is_empty() && world.track_laid == 0.0,
        "{said:?}"
    );
}

#[test]
fn an_intercity_line_needs_an_affordable_bus_path_back_before_building() {
    for detour in [false, true] {
        let mut world = World::new();
        travel(&mut world, 0, 1, 80);
        travel(&mut world, 1, 0, 60);
        world.money = 3_000_000;
        if detour {
            world.road_length = Some(35_000);
        } else {
            world.no_road_from = Some(world.towns[1].pos);
        }
        let mut brain = Brain::new(seat(), "Ely", AiDifficulty::Hard, None);
        play(
            &mut brain,
            &mut world,
            Instant::now(),
            Duration::from_secs(800),
        );
        let said = brain.take_said();
        assert!(said.iter().any(|s| s.contains("bus path")), "{said:?}");
        assert!(
            world.lines.iter().all(|l| !l.name.as_str().contains(" - ")),
            "{said:?}"
        );
        assert!(
            world.lines_with_buses(1) > 0,
            "must still try local alternatives: {said:?}"
        );
    }
}

#[test]
fn no_freight_terminal_when_quotes_leave_no_money_for_a_truck() {
    let mut world = World::new();
    world.industries = mills();
    ely_needs_planks(&mut world, 0, 60, pos(5_320.0, -280.0));
    world.money = 1_000_000;
    // After its local bus the AI can spend 779,000. The individual
    // station passes the game's quote, but it leaves only 9,000.
    world.station_cost = Some(|_| 770_000);
    let mut brain = Brain::new(seat(), "Ely", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    let said = brain.take_said();
    assert!(!world.station_quotes.is_empty(), "{said:?}");
    assert!(
        said.iter()
            .any(|s| s.contains("cannot fund the truck station")),
        "{said:?}"
    );
    assert!(world.truck_stations.is_empty(), "{said:?}");
}

#[test]
fn intercity_buses_connect_two_existing_local_loops_at_shared_stops() {
    let mut world = World::new();
    world.money = 4_000_000;
    let mut brain = Brain::new(seat(), "Ely", AiDifficulty::Hard, None);
    let now = play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    let local = world.lines.clone();
    assert_eq!(local.len(), 2);
    let stops = world.stations.len();
    travel(&mut world, 0, 1, 80);
    travel(&mut world, 1, 0, 60);
    play(&mut brain, &mut world, now, Duration::from_secs(900));
    let said = brain.take_said();
    let line = world
        .lines
        .iter()
        .find(|l| l.name.as_str().contains(" - "))
        .unwrap_or_else(|| panic!("{said:?}"));
    for town in local {
        assert!(
            town.stops.iter().any(|s| line.stops.contains(s)),
            "{said:?}"
        );
    }
    assert_eq!(world.stations.len(), stops, "no duplicate stops: {said:?}");
}

#[test]
fn compete_only_for_observed_unmet_demand() {
    for difficulty in [AiDifficulty::Easy, AiDifficulty::Normal, AiDifficulty::Hard] {
        for (riding, services, should_enter) in [
            (0, 1, false),
            (40, 1, true),
            (280, 1, false),
            (40, 2, false),
        ] {
            let mut world = World::new();
            world.money = 4_000_000;
            world.towns[0].linked = BoundedVec::new(vec![TownId(2)]).unwrap();
            world.towns[0].travel = BoundedVec::new(vec![AiTravel {
                to: TownId(2),
                people: 320,
                riding,
                services,
            }])
            .unwrap();
            let mut brain = Brain::new(seat(), "Ely", difficulty, None);
            play(
                &mut brain,
                &mut world,
                Instant::now(),
                Duration::from_secs(900),
            );
            let said = brain.take_said();
            assert_eq!(
                world.lines.iter().any(|l| l.name.as_str().contains(" - ")),
                should_enter && difficulty != AiDifficulty::Easy,
                "{difficulty:?} {riding} passengers, {services} lines: {said:?}"
            );
        }
    }
}

#[test]
fn strategy_is_per_seat_and_survives_driver_handover() {
    use tpf3mp_ai::profile::Strategy;
    let mut styles = Vec::new();
    for i in 0..64 {
        let seat = PlayerId::ai_seat(&RoomId(FixedBytes([9; 16])), i);
        let b = Brain::new(seat, "A", AiDifficulty::Hard, None);
        let restored = Brain::new(seat, "A", AiDifficulty::Hard, Some(&b.memo()));
        assert_eq!(b.strategy(), restored.strategy());
        if !styles.contains(&b.strategy()) {
            styles.push(b.strategy());
        }
    }
    assert_eq!(styles.len(), 4);
    let cargo = |s: Strategy| (0..6).filter(|i| s.survey_cargo(*i)).count();
    assert_eq!(cargo(Strategy::Freight), 4);
    assert_eq!(cargo(Strategy::Passenger), 2);
}

#[test]
fn the_second_station_and_the_train_must_fit_the_budget_before_the_first_station_goes_up() {
    let mut world = freight_start();
    world.rail_station_quote = Some(7_000_000);
    let mut brain = Brain::new(seat(), "Ely", AiDifficulty::Hard, None);
    play(
        &mut brain,
        &mut world,
        Instant::now(),
        Duration::from_secs(900),
    );
    let said = brain.take_said();
    assert!(
        said.iter()
            .any(|s| s.contains("with its stations, depot and train: more than it has")),
        "{said:?}"
    );
    assert!(
        world.rail_stations.is_empty() && world.track_laid == 0.0,
        "{said:?}"
    );
}

#[test]
fn the_truck_budget_counts_only_the_unshipped_share_of_a_competing_mill() {
    for (shipped, compete) in [(0, false), (30, true), (100, false)] {
        let mut world = World::new();
        world.industries = mills();
        world.industries[0].carried = 1;
        world.industries[0].shipped = shipped;
        ely_needs_planks(&mut world, 0, 120, pos(5_320.0, -280.0));
        world.money = 4_000_000;
        let mut brain = Brain::new(seat(), "Ely", AiDifficulty::Hard, None);
        play(
            &mut brain,
            &mut world,
            Instant::now(),
            Duration::from_secs(900),
        );
        let said = brain.take_said();
        assert_eq!(
            world.line_modes.iter().any(|(_, mode)| *mode == 4),
            compete,
            "{said:?}"
        );
        if compete {
            assert!(
                said.iter().any(|s| s.contains("to Ely: 90 a year")),
                "{said:?}"
            );
        }
    }
}
