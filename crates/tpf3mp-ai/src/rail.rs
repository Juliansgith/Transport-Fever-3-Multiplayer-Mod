//! Rail lines as plain geometry over what the game told the AI
//! (docs/AI_PLAYERS.md, "Track and trains"): a one-track cargo station and
//! where its track ends, a rail depot beyond a station's end, the land on a
//! grid, the cheapest route over it from one station's end to the other's
//! that a train can run, as the game prices track, earthworks, bridges and
//! tunnels ([`crate::costs`]), smoothed into track, its heights chosen for
//! the least cost within the line's grade, level crossings where it meets a
//! street, and that track cut into builds the game is asked about one at a
//! time. Every action made here is put to the game's verdict before it is
//! sent.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use tpf3mp_bridge::ai::{AiLand, AiQuestion, AiStreet, land};
use tpf3mp_proto::{
    BoundedVec, Text,
    action::{
        ConstructionBuild, EdgeEnds, EdgeRef, Fraction, Link, Network, NewSignal, Param,
        ParamValue, PlaceSignals, Polyline, Pos, ResName, Resolve, SignalEdge, Structure, Tangent,
        TrackBuild, Transform, Vertex,
    },
};

use crate::costs::{self, Prices};
use crate::place::P;

/// The game's modular rail station.
pub const STATION: &str = "::/stations/rail/modular_station/modular_station.con";
/// The game's rail depot.
pub const DEPOT: &str = "::/depots/rail/rail_depot.con";
/// A station module's length along its track, in metres
/// (`modular_station.script.lua`, `platformLength`).
pub const MODULE: f64 = 40.0;
/// Where a one-track cargo station's track runs, from its origin across
/// its own x axis: its track modules are its third row, 5 m each
/// (`modular_station.script.lua`: `AddTrack(2, ...)`; the fixture's cargo
/// station's ends read at local (10, -140) and (10, 180)).
pub const STATION_TRACK_X: f64 = 10.0;
/// The same for a passenger station: its 5 m platform in the first row,
/// its track in the second (`AddPassenger(0)`, `AddTrack(1)`).
pub const PASSENGER_TRACK_X: f64 = 5.0;
/// Where a rail depot's track meets the world's, on its own axes (the
/// fixture's depot: its boundary node at local (-2.2, -70)).
pub const DEPOT_JOIN: (f64, f64) = (-2.2, -70.0);
/// How far beyond a station's outer end a depot's track joins, in metres.
pub const DEPOT_GAP: f64 = 30.0;
/// Where a depot is tried beyond each of a line's stations, in order: how
/// far from the station's outer end its track joins, in metres, and how
/// far it turns from the station's line, in radians. Straight out first,
/// then turned 30 and 45 degrees either way, its track to the station one
/// edge curving from the station's heading to the depot's (about 195 m of
/// radius, over the line's least). Straight out met a player's railway at
/// one station, streets at another, and a line was given up with its
/// stations and track built (2026-10-31).
pub const DEPOT_PLACES: [(f64, f64); 7] = [
    (DEPOT_GAP, 0.0),
    (90.0, 0.0),
    (150.0, 0.0),
    (100.0, std::f64::consts::FRAC_PI_6),
    (100.0, -std::f64::consts::FRAC_PI_6),
    (150.0, std::f64::consts::FRAC_PI_4),
    (150.0, -std::f64::consts::FRAC_PI_4),
];
/// Where a depot is tried off a line's own end, the station's end its line
/// leaves by, as [`DEPOT_PLACES`] but turned off the line only: a siding
/// beside its run out, its track a switch off the line's first node. A
/// passenger station's outer end may face into its town's streets, its run
/// out kept clear of them ([`EXIT_CLEAR`]): run 59's line had all fourteen
/// places beyond its two stations' outer ends refused, touching 4 to 24
/// things that stand, twice, and was built only between its third pair of
/// station places.
pub const DEPOT_LINE_PLACES: [(f64, f64); 4] = [
    (100.0, std::f64::consts::FRAC_PI_6),
    (100.0, -std::f64::consts::FRAC_PI_6),
    (150.0, std::f64::consts::FRAC_PI_4),
    (150.0, -std::f64::consts::FRAC_PI_4),
];
/// How many places a depot is tried at by each of a line's stations.
pub const DEPOT_TRIES: usize = DEPOT_PLACES.len() + DEPOT_LINE_PLACES.len();
/// The grade a line keeps to where it can, the steepest it climbs at all
/// (a plant on a hill above its town, 89 m over 3.6 km, 2026-10-30), and
/// its tightest curve, in metres: well inside the simple track's limits
/// (8.5 % and 55 m to build), for early locomotives and a line's speed.
pub const MAX_GRADE: f64 = 0.025;
pub const STEEPEST: f64 = 0.04;
/// The grades a line may climb at where none within [`STEEPEST`] meets
/// what it must cross, tried in turn: a street cleared by a bridge 7.5 m
/// up and a level crossing 150 m on leave no heights at 4 %, and a line of
/// 8.9 km found none between any of its station places (run 66). Each
/// metre beyond [`MAX_GRADE`] still costs [`STEEP`], so the line is steep
/// only where it must be; the simple track builds to 8.5 %.
pub const STEEPER: [f64; 2] = [0.06, 0.075];
pub const MIN_RADIUS: f64 = 180.0;
/// What a metre climbed or fallen beyond [`MAX_GRADE`] costs: dear enough
/// that a line keeps to its grade unless it cannot, for a steep line slows
/// its trains, which no build price shows.
pub const STEEP: f64 = 100_000.0;
/// The land grid's cell, in metres. The driver reads a tile a few cells at a time.
pub const STEP: f64 = 40.0;
/// How far a passenger station reaches people on foot, in metres walked
/// from its front: along its own street to the nearest of the town's, then
/// along the town's. The game counts a station's catchment so, town
/// buildings by the street lanes its walk reaches from the station's
/// entrance (`getStation2edgesMap`, its lane values stopping at about 150).
/// Run 57's two stations, the land read round them: Dinnington's, 24
/// buildings in the game's catchment, reaches 12 cells of houses so;
/// Wolverton's, 32 houses within 300 m but its own street 159 m long to the
/// town's, none in the game's, reaches 1. Within 250 m in a straight line,
/// as before, both passed.
pub const WALK: f64 = 150.0;
/// The fewest town houses a passenger station must reach on foot, cells of
/// [`STEP`] built on by houses within its [`WALK`]: run 57's Dinnington
/// station reaches 12, Wolverton's 1. The AI's stations at the towns' edges
/// reached 4 and 5 people, the fixture player's 16 to 53, and every AI
/// passenger train lost money (runs 43 to 52).
pub const PEOPLE_LEAST: usize = 8;
/// How many bearings round its town a passenger station is tried at on each
/// ring, and how far apart the rings are, in metres: what its walk reaches
/// turns on where the cells of street fall about it. On the land read round
/// run 58's four large towns, 16 bearings on 8 rings found 2 to 25 places
/// a town, 0 to 3 of them reaching enough, and a place shifted 20 m reached
/// 4 where it had reached 19; 64 on rings 20 m apart find 42 to 359, 3 to 37
/// reaching enough, however shifted.
pub const PASSENGER_BEARINGS: u32 = 64;
pub const PASSENGER_RING_STEP: f64 = 20.0;
/// How far straight out of a passenger station no street may lie, in
/// metres: a street met sooner, unless it takes a level crossing, the line
/// must clear by [`OVER`] or [`UNDER`], more than its grade climbs in that
/// space; the first stations among houses found no heights for their track
/// for the streets round them (run 53, 2026-10-31). It stands at the
/// built-up area's edge facing the line, as a player's first station, the
/// houses behind it in reach.
pub const EXIT_CLEAR: f64 = 200.0;
/// Where a passenger station's street runs along its building's front,
/// across its own x axis, in metres, and the places tried after where the
/// game finds that one touching the station: the fixture player's station's
/// street runs 30 m from its track's axis along its building (run 54).
pub const FRONT_X: [f64; 3] = [-30.0, -34.0, -38.0];
/// How far along its front that street runs either way of its middle, in
/// metres.
pub const FRONT_HALF: f64 = 30.0;
/// How far from its front it looks for a street to join, in metres, and
/// how many of the nearest places to join it tries, a street's end or its
/// middle: run 56 joined one station, its street reaching 24 people (0 to 5
/// before), and found the nearest street to the other refused at every
/// place along its front; run 57's second, joined to the next street's
/// middle 159 m off, where a town street's end lay 45 m off, reached none.
pub const FRONT_REACH: u32 = 300;
pub const FRONT_JOINS: usize = 4;
/// What a metre of track through town houses costs beyond the ground, the
/// houses it clears: about what a road depot among houses cost beyond one
/// on open ground (up to 800,000 for its 40 by 20 metres), over a track's
/// width of some 8 m.
pub const HOUSE_PER_M: f64 = 8_000.0;
/// The grid still rounds to the same 16-cell boundaries. In any
/// complete 48 x 48 block four 24-cell questions replace nine.
pub const TILE: u8 = 16;
const LARGE_TILE: u8 = 24;
/// How far beyond the line's two ends the land is read, in metres.
pub const MARGIN: f64 = 480.0;
/// How far the line runs straight out of a station before the route
/// turns, in metres: two cells.
pub const LEAD: f64 = 2.0 * STEP;
/// How long a track edge is, about, and how many edges one build lays.
pub const EDGE: f64 = 100.0;
pub const PIECE_EDGES: usize = 6;
/// The heights a line's nodes are chosen among, apart, in metres.
pub const LEVEL: f64 = 0.5;
/// How far a line's heights may go above or below the ground it crosses,
/// in metres.
pub const REACH: f64 = 60.0;
/// What a metre climbed or fallen costs over its earth: trains are slower
/// up a grade and the line pays for it, so a level line is worth a little.
pub const CLIMB: f64 = 300.0;
/// A track over a street clears it by this, under one passes this deep, in
/// metres.
pub const OVER: f64 = 7.5;
pub const UNDER: f64 = 10.0;
/// The narrowest angle a level crossing takes (the game refuses one under
/// about 12°, docs/BUILDING.md), how near a street's ends one may be, and
/// how near another crossing or the line's ends, in metres.
pub const CROSSING_ANGLE: f64 = 35.0 * std::f64::consts::PI / 180.0;
pub const CROSSING_CLEAR: f64 = 8.0;
pub const CROSSING_APART: f64 = 30.0;
/// The steepest the track runs either side of a level crossing, and the
/// steepest street one is laid on: a crossing lies level.
pub const CROSSING_GRADE: f64 = 0.01;
pub const CROSSING_STREET_GRADE: f64 = 0.04;

fn text<const N: usize>(s: &str) -> Text<N> {
    Text::lossy(s)
}

fn res(s: &str) -> ResName {
    text(s)
}

/// The track TF3 lays in `year`: simple until standard comes in 1930
/// (`track/standard/standard.street_template.lua`).
pub fn track_template(year: i32) -> &'static str {
    if year >= 1930 {
        "::/infrastructure/track/standard/standard.street_template"
    } else {
        "::/infrastructure/track/simple/simple.street_template"
    }
}

/// The same track as a station's track module names it.
fn track_module(year: i32) -> &'static str {
    if year >= 1930 {
        "::/trainstation___/infrastructure/track/standard/standard.street_template"
    } else {
        "::/trainstation___/infrastructure/track/simple/simple.street_template"
    }
}

/// The station modules' era for `year` (`getEra`).
fn era(year: i32) -> &'static str {
    if year >= 1990 {
        "c"
    } else if year >= 1950 {
        "b"
    } else {
        "a"
    }
}

/// A universal cargo platform of `year`'s era.
fn platform_module(year: i32) -> String {
    format!(
        "::/stations/rail/modular_station/platform_cargo_era_{}.module",
        era(year)
    )
}

/// A unit vector at `heading` radians.
fn unit(heading: f64) -> (f64, f64) {
    (heading.cos(), heading.sin())
}

/// A one-track station, for cargo or for passengers: its origin, the
/// heading of its track (its own +y axis), and its track modules from
/// `first` to `last` (0 its middle, each [`MODULE`] long).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Station {
    pub origin: P,
    pub heading: f64,
    pub first: i32,
    pub last: i32,
    pub passengers: bool,
}

impl Station {
    /// A station of three modules, its inner end (`last`) towards
    /// `heading`.
    pub fn new(origin: P, heading: f64) -> Self {
        Self {
            origin,
            heading,
            first: -1,
            last: 1,
            passengers: false,
        }
    }

    /// The same for passengers.
    pub fn for_passengers(origin: P, heading: f64) -> Self {
        Self {
            passengers: true,
            ..Self::new(origin, heading)
        }
    }

    /// How far across its own axes its track runs.
    fn track_x(&self) -> f64 {
        if self.passengers {
            PASSENGER_TRACK_X
        } else {
            STATION_TRACK_X
        }
    }

    /// A point on its own axes: x across, y along its track.
    pub fn local(&self, lx: f64, ly: f64) -> P {
        let (ux, uy) = unit(self.heading);
        // Its x axis is its y axis turned a quarter clockwise.
        let (xx, xy) = (uy, -ux);
        P {
            x: self.origin.x + lx * xx + ly * ux,
            y: self.origin.y + lx * xy + ly * uy,
            z: self.origin.z,
        }
    }

    /// The ends of a street along its building's front, `x` across its own
    /// axes ([`FRONT_X`]), [`FRONT_HALF`] either way of its middle, at the
    /// ground's height there: a street on the ground at the platforms'
    /// height, metres off the ground beside a station on a slope, the game
    /// refused ("Construction Not Possible", run 55).
    pub fn front(&self, x: f64, land: &Land) -> (P, P) {
        let mid = f64::from(self.first + self.last) * MODULE / 2.0;
        let ground = |p: P| P {
            z: land.height(p.x, p.y),
            ..p
        };
        (
            ground(self.local(x, mid - FRONT_HALF)),
            ground(self.local(x, mid + FRONT_HALF)),
        )
    }

    /// Where `p` lies across its own axes: x across, y along its track.
    pub fn across(&self, p: P) -> (f64, f64) {
        let (ux, uy) = unit(self.heading);
        let (dx, dy) = (p.x - self.origin.x, p.y - self.origin.y);
        (dx * uy - dy * ux, dx * ux + dy * uy)
    }

    /// Its track's end towards `heading`, where the line leaves.
    pub fn inner(&self) -> P {
        self.local(self.track_x(), f64::from(self.last) * MODULE + MODULE / 2.0)
    }

    /// Its track's other end, where a depot joins.
    pub fn outer(&self) -> P {
        self.local(
            self.track_x(),
            f64::from(self.first) * MODULE - MODULE / 2.0,
        )
    }

    /// Its line's end and the heading out of it, whichever end is nearer
    /// `other`; then its other end and the heading out of that.
    pub fn ends_toward(&self, other: P) -> ((P, f64), (P, f64)) {
        let inner = (self.inner(), self.heading);
        let outer = (self.outer(), self.heading + std::f64::consts::PI);
        if inner.0.flat_distance(other) <= outer.0.flat_distance(other) {
            (inner, outer)
        } else {
            (outer, inner)
        }
    }

    /// Points over its ground every 20 m: its building's side, its
    /// platforms and its track, end to end.
    pub fn footprint(&self) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        let first = f64::from(self.first) * MODULE - MODULE / 2.0;
        let last = f64::from(self.last) * MODULE + MODULE / 2.0;
        let mut y = first;
        while y <= last + 1e-9 {
            for x in [-15.0, 0.0, self.track_x()] {
                let p = self.local(x, y);
                out.push((p.x, p.y));
            }
            y += 20.0;
        }
        out
    }

    /// The station as the game's station tool lays it for a cargo station
    /// of one track: universal platforms along its first row, the track on
    /// its third, the small cargo building (`createTemplateFn`; the fixture's
    /// stations carry their modules' names alone).
    pub fn build(&self, year: i32, seed: i64, name: &str) -> Option<ConstructionBuild> {
        let int = |key: &str, v: i64| Param {
            key: text(key),
            value: ParamValue::Int(v),
        };
        let module = |slot: i64, file: &str| {
            [
                Param {
                    key: text(&format!("modules[{slot}].name")),
                    value: ParamValue::Text(text(file)),
                },
                Param {
                    key: text(&format!("modules[{slot}].variant")),
                    value: ParamValue::Int(0),
                },
            ]
        };
        let modules = self.last - self.first;
        // The station tool's length parameter: the index of its module
        // count less one in { 0, 1, 2, 3, 5, 7, 9 }.
        let length = [0, 1, 2, 3, 5, 7, 9].iter().position(|n| *n == modules)?;
        let mut params = vec![
            int("seed", seed),
            int("year", i64::from(year)),
            int("tracks", 1),
            int("length", i64::try_from(length).ok()?),
        ];
        // Cargo: universal platforms (specialization 1) in its first row,
        // the track in its third. Passengers: passenger platforms in its
        // first row (7400000), the track in its second.
        let (platform, platforms, tracks, building) = if self.passengers {
            (
                format!(
                    "::/stations/rail/modular_station/platform_passenger_era_{}.module",
                    era(year)
                ),
                7_400_000,
                8_401_000,
                format!(
                    "::/stations/rail/modular_station/main_building_1_era_{}.module",
                    era(year)
                ),
            )
        } else {
            params.push(int("specialization", 1));
            (
                platform_module(year),
                6_400_000,
                8_402_000,
                "::/stations/rail/modular_station/main_building_1_cargo.module".to_owned(),
            )
        };
        for j in self.first..=self.last {
            params.extend(module(platforms + 10 * i64::from(j), &platform));
            params.extend(module(tracks + 10 * i64::from(j), track_module(year)));
        }
        // A through station's building: its slot by whether its module
        // count is even.
        let k = if modules % 2 == 0 { 0 } else { 2 };
        params.extend(module(3_400_000 + 10 * k, &building));
        Some(ConstructionBuild {
            file: res(STATION),
            transform: transform(self.origin, self.heading),
            params: BoundedVec::new(params).ok()?,
            name: text(name),
            replaces: None,
            connection: None,
        })
    }
}

/// A construction's transform at `origin`, its own +y axis at `heading`.
#[allow(clippy::cast_possible_truncation)]
fn transform(origin: P, heading: f64) -> Transform {
    let micro = |v: f64| (v * 1_000_000.0).round() as i32;
    let (ux, uy) = unit(heading);
    // Its x axis, (cos, sin) of the basis, is its y axis turned a quarter
    // clockwise.
    let (cos, sin) = (uy, -ux);
    Transform {
        basis: [
            micro(cos),
            micro(sin),
            0,
            micro(-sin),
            micro(cos),
            0,
            0,
            0,
            1_000_000,
        ],
        origin: origin.pos(),
    }
}

/// A rail depot beyond a station's `end`, its track joining [`DEPOT_GAP`]
/// beyond it in line with the station's, out at `out_heading`: the depot
/// and where its track joins.
pub fn depot(
    end: P,
    out_heading: f64,
    year: i32,
    seed: i64,
    name: &str,
) -> Option<(P, ConstructionBuild)> {
    depot_at(end, out_heading, DEPOT_GAP, year, seed, name)
}

/// Depot place `place` (of [`DEPOT_TRIES`]) by `station`, its line leaving
/// towards `other`: the end its track joins and the heading out of it, how
/// far beyond that end it joins and how far it turns. A passenger
/// station's beside its line's run out first ([`DEPOT_LINE_PLACES`]), then
/// beyond its outer end ([`DEPOT_PLACES`]); a cargo station's the other way
/// round, its outer end by its industry or town.
pub fn depot_spot(station: &Station, other: P, place: usize) -> Option<((P, f64), (f64, f64))> {
    let (line, outer) = station.ends_toward(other);
    let (a, at_a, b, at_b) = if station.passengers {
        (&DEPOT_LINE_PLACES[..], line, &DEPOT_PLACES[..], outer)
    } else {
        (&DEPOT_PLACES[..], outer, &DEPOT_LINE_PLACES[..], line)
    };
    match place.checked_sub(a.len()) {
        None => Some((at_a, a[place])),
        Some(k) => Some((at_b, *b.get(k)?)),
    }
}

/// A rail depot at place place ([`DEPOT_PLACES`]) beyond a station's
/// end leaving at out: where its track joins, the heading its track
/// runs into the depot at (what [`depot_link`] arrives at), and the build.
pub fn depot_place(
    end: P,
    out: f64,
    place: usize,
    year: i32,
    seed: i64,
    name: &str,
) -> Option<(P, f64, ConstructionBuild)> {
    let &spot = DEPOT_PLACES.get(place)?;
    depot_turned(end, out, spot, year, seed, name)
}

/// A rail depot `spot.0` metres beyond a station's end leaving at `out`,
/// turned `spot.1` off its line: as [`depot_place`]. The join lies at the
/// end of an arc from the station's heading to the depot's: along the
/// chord, half the turn off the station's line.
pub fn depot_turned(
    end: P,
    out: f64,
    (gap, turn): (f64, f64),
    year: i32,
    seed: i64,
    name: &str,
) -> Option<(P, f64, ConstructionBuild)> {
    let (cx, cy) = unit(out + turn / 2.0);
    let join = P {
        x: end.x + cx * gap,
        y: end.y + cy * gap,
        z: end.z,
    };
    let heading = out + turn;
    let (_, build) = depot_joined(join, heading, year, seed, name)?;
    Some((join, heading, build))
}

/// [`depot`], its track joining gap metres beyond the station's end.
pub fn depot_at(
    end: P,
    out_heading: f64,
    gap: f64,
    year: i32,
    seed: i64,
    name: &str,
) -> Option<(P, ConstructionBuild)> {
    let (ox, oy) = unit(out_heading);
    let join = P {
        x: end.x + ox * gap,
        y: end.y + oy * gap,
        z: end.z,
    };
    depot_joined(join, out_heading, year, seed, name)
}

/// A rail depot whose track joins at join, running into it at
/// out_heading: where it joins, and the build.
fn depot_joined(
    join: P,
    out_heading: f64,
    year: i32,
    seed: i64,
    name: &str,
) -> Option<(P, ConstructionBuild)> {
    let (ox, oy) = unit(out_heading);
    // The depot's +y axis points away from the station; its join is at
    // DEPOT_JOIN on its own axes.
    let (xx, xy) = (oy, -ox);
    let origin = P {
        x: join.x - DEPOT_JOIN.0 * xx - DEPOT_JOIN.1 * ox,
        y: join.y - DEPOT_JOIN.0 * xy - DEPOT_JOIN.1 * oy,
        z: join.z,
    };
    let params = vec![
        Param {
            key: text("seed"),
            value: ParamValue::Int(seed),
        },
        Param {
            key: text("year"),
            value: ParamValue::Int(i64::from(year)),
        },
    ];
    Some((
        join,
        ConstructionBuild {
            file: res(DEPOT),
            transform: transform(origin, out_heading),
            params: BoundedVec::new(params).ok()?,
            name: text(name),
            replaces: None,
            connection: None,
        },
    ))
}

/// Station placements around `target` for a line towards `other`, for
/// cargo or for `passengers`: on
/// rings of `radii` metres, 16 bearings round, each turned so its building
/// (on its own -x side) faces `target`, at the ground's height; those whose
/// ground the land shows built on, a street, a track or water left out.
/// The nearest ring first, and on each the bearings nearest `other` first.
/// A passenger station may stand on town houses, the game clearing them
/// for their price, as a player puts a station in town: those reaching
/// the most houses on foot ([`Land::people`]) first.
#[allow(clippy::cast_precision_loss)]
pub fn sites(land: &Land, target: P, other: P, radii: &[f64], passengers: bool) -> Vec<Station> {
    sites_of(land, target, other, radii, passengers, 3)
}

/// [`sites`] for stations of `modules` track modules (3, 4, 6, 8 or 10, as
/// the station tool's lengths go): a longer train needs longer platforms.
#[allow(clippy::cast_precision_loss)]
pub fn sites_of(
    land: &Land,
    target: P,
    other: P,
    radii: &[f64],
    passengers: bool,
    modules: i32,
) -> Vec<Station> {
    // As the station tool lays them out (`modular_station.script.lua`,
    // `createTemplateFn`): the odd module of an even count at its inner end.
    let first = -((modules - 1) / 2);
    let last = first + modules - 1;
    let towards = (other.y - target.y).atan2(other.x - target.x);
    let mut out = Vec::new();
    for r in radii {
        let bearings = if passengers { PASSENGER_BEARINGS } else { 16 };
        let mut ring: Vec<(f64, Station)> = (0..bearings)
            .map(|k| {
                let a = std::f64::consts::TAU * f64::from(k) / f64::from(bearings);
                let (x, y) = (target.x + r * a.cos(), target.y + r * a.sin());
                let origin = P {
                    x,
                    y,
                    z: land.height(x, y),
                };
                // A cargo station turned round its target, its building
                // facing it; a town's passenger station at its edge turned
                // to the other town, so its line runs straight out, and end
                // for end where that faces its building (its own -x side)
                // to the town: its street runs along that side to the
                // town's (run 55 found none behind a station facing away).
                let heading = if passengers {
                    let h = (other.y - y).atan2(other.x - x);
                    let (ux, uy) = unit(h);
                    // Its -x axis is its +y turned a quarter anticlockwise.
                    let facing = -uy * (target.x - x) + ux * (target.y - y);
                    if facing >= 0.0 {
                        h
                    } else {
                        h + std::f64::consts::PI
                    }
                } else {
                    a + std::f64::consts::FRAC_PI_2
                };
                (
                    angle_between(a, towards),
                    Station {
                        passengers,
                        first,
                        last,
                        ..Station::new(origin, heading)
                    },
                )
            })
            .filter(|(_, s)| {
                let clear = |x: f64, y: f64, also: u8| {
                    land.flags_at(x, y).is_some_and(|f| {
                        let houses = passengers && f & land::HOUSE != 0;
                        (f & land::BUILT == 0 || houses)
                            && f & (land::TRACK | land::WATER | also) == 0
                    })
                };
                // Its ground free, and room for its line to leave it: the
                // route starts straight out, two cells beyond its lead; a
                // passenger station's, no street within [`EXIT_CLEAR`].
                let ((end, out), _) = s.ends_toward(other);
                let (ux, uy) = unit(out);
                let lead: Vec<(f64, u8)> = if passengers {
                    let cells = (EXIT_CLEAR / STEP).ceil() as u32;
                    (1..=cells)
                        .map(|k| (f64::from(k) * STEP, land::STREET))
                        .collect()
                } else {
                    vec![(LEAD, 0), (LEAD + STEP, 0), (LEAD + 2.0 * STEP, 0)]
                };
                s.footprint()
                    .iter()
                    .all(|(x, y)| clear(*x, *y, land::STREET))
                    && lead
                        .iter()
                        .all(|(d, also)| clear(end.x + ux * d, end.y + uy * d, *also))
            })
            .collect();
        ring.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.extend(ring.into_iter().map(|(_, s)| s));
    }
    if passengers {
        // Stable: the nearer ring first among those reaching as many.
        out.sort_by_cached_key(|s| std::cmp::Reverse(land.people(s)));
    }
    out
}

/// The land read for a line: heights in metres and what stands on each
/// cell ([`land`] bits), on a grid of [`STEP`] whose first cell's centre is
/// `(x0, y0)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Land {
    pub x0: f64,
    pub y0: f64,
    pub w: usize,
    pub h: usize,
    pub z: Vec<f64>,
    pub flags: Vec<u8>,
    /// Which tiles have been read.
    pub read: Vec<bool>,
}

/// A rectangle of large tiles and two disjoint strips of small ones.
/// The order and coordinates depend only on the survey bounds.
fn tiles(w: usize, h: usize) -> impl Iterator<Item = (usize, usize, u8)> {
    let block = 3 * usize::from(TILE);
    let (x, y) = (w / block * block, h / block * block);
    [
        (0, 0, x, y, LARGE_TILE),
        (x, 0, w, y, TILE),
        (0, y, w, h, TILE),
    ]
    .into_iter()
    .flat_map(|(left, bottom, right, top, size)| {
        let step = usize::from(size);
        (bottom..top)
            .step_by(step)
            .flat_map(move |j| (left..right).step_by(step).map(move |i| (i, j, size)))
    })
}

impl Land {
    /// The grid around a line from `a` to `b`, [`MARGIN`] beyond both,
    /// whole tiles, nothing read yet.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn around(a: P, b: P) -> Self {
        let tile = f64::from(TILE) * STEP;
        let (minx, maxx) = (a.x.min(b.x) - MARGIN, a.x.max(b.x) + MARGIN);
        let (miny, maxy) = (a.y.min(b.y) - MARGIN, a.y.max(b.y) + MARGIN);
        let tw = ((maxx - minx) / tile).ceil().max(1.0) as usize;
        let th = ((maxy - miny) / tile).ceil().max(1.0) as usize;
        let (w, h) = (tw * usize::from(TILE), th * usize::from(TILE));
        Self {
            x0: minx + STEP / 2.0,
            y0: miny + STEP / 2.0,
            w,
            h,
            z: vec![0.0; w * h],
            flags: vec![0; w * h],
            read: vec![false; tiles(w, h).count()],
        }
    }

    /// Index, first cell's centre and side of the next unread tile.
    #[allow(clippy::cast_precision_loss)]
    pub fn next_tile(&self) -> Option<(usize, Pos, u8)> {
        let n = self.read.iter().position(|r| !r)?;
        let (x, y, size) = tiles(self.w, self.h).nth(n)?;
        let at = P {
            x: self.x0 + x as f64 * STEP,
            y: self.y0 + y as f64 * STEP,
            z: 0.0,
        };
        Some((n, at.pos(), size))
    }

    /// Missing cells cannot count as clear, level ground. Reject the
    /// entire answer before writing either array.
    pub fn put(&mut self, n: usize, answer: &AiLand) -> bool {
        let Some((x, y, size)) = tiles(self.w, self.h).nth(n) else {
            return false;
        };
        let t = usize::from(size);
        if answer.heights.len() != t * t
            || answer.flags.len() != t * t
            || self.read.get(n) != Some(&false)
            || self.z.len() != self.w * self.h
            || self.flags.len() != self.z.len()
            || x + t > self.w
            || y + t > self.h
        {
            return false;
        }
        for j in 0..t {
            for i in 0..t {
                let k = j * t + i;
                let cell = (y + j) * self.w + x + i;
                self.z[cell] = f64::from(answer.heights[k]) / 100.0;
                self.flags[cell] = answer.flags[k];
            }
        }
        self.read[n] = true;
        true
    }

    /// The cell a point falls in, if on the grid.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn cell(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        let i = ((x - self.x0) / STEP + 0.5).floor();
        let j = ((y - self.y0) / STEP + 0.5).floor();
        if i < 0.0 || j < 0.0 {
            return None;
        }
        let (i, j) = (i as usize, j as usize);
        (i < self.w && j < self.h).then_some((i, j))
    }

    #[allow(clippy::cast_precision_loss)]
    pub fn centre(&self, i: usize, j: usize) -> (f64, f64) {
        (self.x0 + i as f64 * STEP, self.y0 + j as f64 * STEP)
    }

    fn flags_at(&self, x: f64, y: f64) -> Option<u8> {
        self.cell(x, y).map(|(i, j)| self.flags[j * self.w + i])
    }

    /// The town houses a passenger station at `station` reaches on foot,
    /// cells built on by houses ([`land::HOUSE`]) its [`WALK`] reaches: from
    /// its front's nearer end along its own street, straight, to a street
    /// cell on its building's side, then from cell to cell of street, a
    /// house counted where it is a street's cell or beside one, half a cell
    /// on. Those its own ground clears not counted. The walk keeps within
    /// [`WALK`] of its front's middle, so only the cells about it are read:
    /// a town's places are thousands (`sites`).
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn people(&self, station: &Station) -> usize {
        use std::cmp::Reverse;
        use std::collections::BinaryHeap;
        let (a, b) = station.front(FRONT_X[0], self);
        let mid = P {
            x: (a.x + b.x) / 2.0,
            y: (a.y + b.y) / 2.0,
            z: 0.0,
        };
        let Some((ci, cj)) = self.cell(mid.x, mid.y) else {
            return 0;
        };
        // The cells within the walk of its front's middle, a cell beside.
        let span = ((WALK + STEP) / STEP).ceil() as i64;
        let reach = span + 1;
        let side = (2 * reach + 1) as usize;
        let (i0, j0) = (ci as i64 - reach, cj as i64 - reach);
        let (w, h) = (self.w as i64, self.h as i64);
        // A cell of the window: its place in the window and on the grid.
        let at = |i: i64, j: i64| {
            let (li, lj) = (i - i0, j - j0);
            let window = 0..side as i64;
            (window.contains(&li)
                && window.contains(&lj)
                && (0..w).contains(&i)
                && (0..h).contains(&j))
            .then(|| {
                (
                    lj as usize * side + li as usize,
                    j as usize * self.w + i as usize,
                )
            })
        };
        let under: Vec<usize> = station
            .footprint()
            .iter()
            .filter_map(|(x, y)| self.cell(*x, *y))
            .map(|(i, j)| j * self.w + i)
            .collect();
        let street = |k: usize| self.flags[k] & land::STREET != 0 && !under.contains(&k);
        let house = |k: usize| self.flags[k] & land::HOUSE != 0 && !under.contains(&k);
        let mut cost = vec![f64::INFINITY; side * side];
        // Centimetres walked, for the heap's order.
        let key = |c: f64| (c * 100.0).round() as u64;
        let mut heap = BinaryHeap::new();
        for j in cj as i64 - span..=cj as i64 + span {
            for i in ci as i64 - span..=ci as i64 + span {
                let Some((l, k)) = at(i, j) else {
                    continue;
                };
                let (x, y) = self.centre(k % self.w, k / self.w);
                let p = P { x, y, z: 0.0 };
                if !street(k) || station.across(p).0 >= FRONT_X[0] {
                    continue;
                }
                let c = FRONT_HALF + a.flat_distance(p).min(b.flat_distance(p));
                if c <= WALK && c < cost[l] {
                    cost[l] = c;
                    heap.push(Reverse((key(c), i, j)));
                }
            }
        }
        let neighbours = |i: i64, j: i64| {
            (-1..=1).flat_map(move |dj| {
                (-1..=1).filter_map(move |di| {
                    ((di, dj) != (0, 0)).then_some((i + di, j + dj, di != 0 && dj != 0))
                })
            })
        };
        while let Some(Reverse((c, i, j))) = heap.pop() {
            let Some((l, _)) = at(i, j) else {
                continue;
            };
            if c > key(cost[l]) {
                continue;
            }
            for (ni, nj, diagonal) in neighbours(i, j) {
                let Some((nl, nk)) = at(ni, nj) else {
                    continue;
                };
                let step = if diagonal {
                    STEP * std::f64::consts::SQRT_2
                } else {
                    STEP
                };
                let next = cost[l] + step;
                if street(nk) && next <= WALK && next < cost[nl] {
                    cost[nl] = next;
                    heap.push(Reverse((key(next), ni, nj)));
                }
            }
        }
        let mut reached = vec![false; side * side];
        for lj in 0..side as i64 {
            for li in 0..side as i64 {
                let (i, j) = (i0 + li, j0 + lj);
                let Some((l, k)) = at(i, j) else {
                    continue;
                };
                if cost[l] > WALK {
                    continue;
                }
                reached[l] |= house(k);
                if cost[l] + STEP / 2.0 <= WALK {
                    for (ni, nj, _) in neighbours(i, j) {
                        if let Some((nl, nk)) = at(ni, nj) {
                            reached[nl] |= house(nk);
                        }
                    }
                }
            }
        }
        reached.iter().filter(|r| **r).count()
    }

    /// The ground's height at a point, between the cells' centres.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn height(&self, x: f64, y: f64) -> f64 {
        let fx = ((x - self.x0) / STEP).clamp(0.0, (self.w - 1) as f64);
        let fy = ((y - self.y0) / STEP).clamp(0.0, (self.h - 1) as f64);
        let (i, j) = (fx.floor() as usize, fy.floor() as usize);
        let (i1, j1) = ((i + 1).min(self.w - 1), (j + 1).min(self.h - 1));
        let (tx, ty) = (fx - i as f64, fy - j as f64);
        let z = |i: usize, j: usize| self.z[j * self.w + i];
        let a = z(i, j) * (1.0 - tx) + z(i1, j) * tx;
        let b = z(i, j1) * (1.0 - tx) + z(i1, j1) * tx;
        a * (1.0 - ty) + b * ty
    }

    /// Marks the cells within `r` metres of a point as built on: where the
    /// game refused a piece, the route goes round.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn block(&mut self, x: f64, y: f64, r: f64) {
        let cells = (r / STEP).ceil() as i64;
        let Some((ci, cj)) = self.cell(x, y) else {
            return;
        };
        for dj in -cells..=cells {
            for di in -cells..=cells {
                let (i, j) = (ci as i64 + di, cj as i64 + dj);
                if i < 0 || j < 0 || i >= self.w as i64 || j >= self.h as i64 {
                    continue;
                }
                let (cx, cy) = self.centre(i as usize, j as usize);
                if (cx - x).hypot(cy - y) <= r + STEP / 2.0 {
                    self.flags[j as usize * self.w + i as usize] |= land::BUILT;
                }
            }
        }
    }
}

/// The 16 headings a route moves in, as grid steps: east first, turning
/// left.
const MOVES: [(i64, i64); 16] = [
    (1, 0),
    (2, 1),
    (1, 1),
    (1, 2),
    (0, 1),
    (-1, 2),
    (-1, 1),
    (-2, 1),
    (-1, 0),
    (-2, -1),
    (-1, -1),
    (-1, -2),
    (0, -1),
    (1, -2),
    (1, -1),
    (2, -1),
];

#[allow(clippy::cast_precision_loss)]
fn move_heading(d: usize) -> f64 {
    let (x, y) = MOVES[d];
    (y as f64).atan2(x as f64)
}

/// The move heading nearest `heading`.
fn nearest_move(heading: f64) -> usize {
    (0..16)
        .min_by(|a, b| {
            angle_between(move_heading(*a), heading)
                .total_cmp(&angle_between(move_heading(*b), heading))
        })
        .unwrap_or(0)
}

fn angle_between(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(std::f64::consts::TAU);
    d.min(std::f64::consts::TAU - d)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct State {
    i: usize,
    j: usize,
    d: usize,
    /// It turned on the move that brought it here: it may not turn again.
    turned: bool,
}

struct Open {
    f: f64,
    g: f64,
    state: State,
}

impl PartialEq for Open {
    fn eq(&self, other: &Self) -> bool {
        self.f == other.f
    }
}
impl Eq for Open {}
impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Open {
    fn cmp(&self, other: &Self) -> Ordering {
        other.f.total_cmp(&self.f)
    }
}

/// What a step of route costs in money, or none where it may not go: over
/// built land but town houses, which it crosses at [`HOUSE_PER_M`]. Its track; a bridge over the water it crosses, and over
/// another railway, at the height that clears it; the cheapest of earth, bridge or tunnel for the height its
/// slope asks beyond the line's grade (half that rise, on average, over
/// the step); a level crossing where it meets a street, which it crosses
/// and never follows; and [`CLIMB`] for every metre the ground rises or
/// falls, so it keeps to the level where it can.
fn step_cost(land: &Land, prices: &Prices, a: (f64, f64), b: (f64, f64)) -> Option<f64> {
    let len = (b.0 - a.0).hypot(b.1 - a.1);
    let (mut wet, mut rail, mut street, mut houses) = (0u8, 0u8, false, 0u8);
    for k in 1..=4 {
        let t = f64::from(k) / 4.0;
        let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        let f = land.flags_at(x, y)?;
        // Through town houses at what clearing them costs; never through
        // anything else built.
        if f & land::BUILT != 0 {
            if f & land::HOUSE == 0 {
                return None;
            }
            houses += 1;
        }
        street |= f & land::STREET != 0;
        wet += u8::from(f & land::WATER != 0);
        rail += u8::from(f & land::TRACK != 0);
    }
    let flat = prices.ground(0.0);
    let over_water = prices.bridge(8.0).unwrap_or(flat);
    let over_rail = prices.bridge(OVER + 2.0).unwrap_or(flat);
    let (wet, rail) = (f64::from(wet) / 4.0, f64::from(rail) / 4.0);
    let dry = (1.0 - wet - rail).max(0.0);
    let mut cost = len * (dry * flat + wet * over_water + rail * over_rail);
    cost += len * f64::from(houses) / 4.0 * HOUSE_PER_M;
    // The ramps up to clear a railway, as dear again as the bridge.
    if rail > 0.0 {
        cost += len * rail * over_rail;
    }
    let rise = (land.height(b.0, b.1) - land.height(a.0, a.1)).abs();
    let h = (rise - MAX_GRADE * len).max(0.0) / 2.0;
    if h > 0.0 {
        let fill = prices.ground(h).min(prices.ground(-h));
        let made = [prices.bridge(h), prices.tunnel(h)]
            .into_iter()
            .flatten()
            .fold(fill, f64::min);
        cost += len * (made - flat);
    }
    if street {
        cost += prices.crossing();
    }
    Some(cost + CLIMB * prices.scale * rise)
}

/// The most states a route search opens before it gives up: about 0.2 s
/// of the driver's agent (2026-10-30, a 3.6 km line routes in 5 to 25 ms;
/// one with no way through searches to this).
pub const SEARCH_MOST: usize = 200_000;

/// The cheapest route over `land` from `from`, leaving at `from_heading`,
/// to `to`, arriving at `to_heading`, at `prices` ([`step_cost`]): the
/// cells' centres it passes, from the first clear cell [`LEAD`] out of
/// `from` to the one [`LEAD`] short of `to`. It turns 22.5° at most a
/// step, never on two steps running, each turn costing a little, and keeps
/// off built land and other tracks.
///
/// A long line over rough land opens more states than [`SEARCH_MOST`]
/// before it arrives: its estimate, flat track all the way, is far under
/// what earth and bridges cost, and the search spreads wide. It is then
/// searched again [`GREEDY`] times as keen on getting nearer, three times
/// as long: a dearer line than the cheapest, where there was none. Every
/// AI of runs 67 to 72 found "no route" for an 8.4 km oil railway reckoned
/// at seven million a year in fares.
pub fn route(
    land: &Land,
    prices: &Prices,
    from: P,
    from_heading: f64,
    to: P,
    to_heading: f64,
) -> Option<Vec<(f64, f64)>> {
    let search = |keen: f64, most: usize| {
        route_keen(land, prices, from, from_heading, to, to_heading, keen, most)
    };
    search(1.0, SEARCH_MOST).or_else(|| search(GREEDY, 3 * SEARCH_MOST))
}

/// How much more than flat track a metre still to go counts in a route's
/// second search.
pub const GREEDY: f64 = 3.0;

/// [`route`]'s search, a metre still to go counted `keen` times flat
/// track's price, opening `most` states at most.
#[allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::too_many_arguments
)]
fn route_keen(
    land: &Land,
    prices: &Prices,
    from: P,
    from_heading: f64,
    to: P,
    to_heading: f64,
    keen: f64,
    most: usize,
) -> Option<Vec<(f64, f64)>> {
    let flat = prices.ground(0.0);
    let (fx, fy) = unit(from_heading);
    let (tx, ty) = unit(to_heading);
    let start = land.cell(from.x + fx * LEAD, from.y + fy * LEAD)?;
    let goal = land.cell(to.x - tx * LEAD, to.y - ty * LEAD)?;
    let (goal_x, goal_y) = land.centre(goal.0, goal.1);
    let goal_d = nearest_move(to_heading);
    let start = State {
        i: start.0,
        j: start.1,
        d: nearest_move(from_heading),
        turned: true,
    };
    // No metre costs less than flat track: at `keen` 1 the estimate never
    // overshoots.
    let h = |i: usize, j: usize| {
        let (x, y) = land.centre(i, j);
        keen * flat * (x - goal_x).hypot(y - goal_y)
    };
    let mut open = BinaryHeap::new();
    let mut best: HashMap<State, f64> = HashMap::new();
    let mut came: HashMap<State, State> = HashMap::new();
    best.insert(start, 0.0);
    open.push(Open {
        f: h(start.i, start.j),
        g: 0.0,
        state: start,
    });
    let mut opened = 0usize;
    while let Some(Open { g, state, .. }) = open.pop() {
        if best.get(&state).is_some_and(|b| *b < g) {
            continue;
        }
        if (state.i, state.j) == goal && (state.d + 16 - goal_d) % 16 <= 1
            || (goal_d + 16 - state.d) % 16 <= 1 && (state.i, state.j) == goal
        {
            let mut cells = vec![land.centre(state.i, state.j)];
            let mut at = state;
            while let Some(prev) = came.get(&at) {
                cells.push(land.centre(prev.i, prev.j));
                at = *prev;
            }
            cells.reverse();
            return Some(cells);
        }
        opened += 1;
        if opened > most {
            return None;
        }
        let here = land.centre(state.i, state.j);
        for turn in [-1i64, 0, 1] {
            if turn != 0 && state.turned {
                continue;
            }
            let d = (state.d as i64 + 16 + turn) as usize % 16;
            let (mx, my) = MOVES[d];
            let (ni, nj) = (state.i as i64 + mx, state.j as i64 + my);
            if ni < 0 || nj < 0 || ni >= land.w as i64 || nj >= land.h as i64 {
                continue;
            }
            let (ni, nj) = (ni as usize, nj as usize);
            let there = land.centre(ni, nj);
            let Some(step) = step_cost(land, prices, here, there) else {
                continue;
            };
            let len = (there.0 - here.0).hypot(there.1 - here.1);
            let turn_cost = if turn == 0 { 0.0 } else { 0.25 * len * flat };
            let ng = g + step + turn_cost;
            let next = State {
                i: ni,
                j: nj,
                d,
                turned: turn != 0,
            };
            if best.get(&next).is_none_or(|b| ng < *b) {
                best.insert(next, ng);
                came.insert(next, state);
                open.push(Open {
                    f: ng + h(ni, nj),
                    g: ng,
                    state: next,
                });
            }
        }
    }
    None
}

/// What a track edge is built as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ground,
    Bridge,
    Tunnel,
}

/// A track node of a line: where it is, the heading of the track through
/// it, what the edge from it to the next is built as and what that edge
/// costs, and, at a level crossing, the street edge it splits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Node {
    pub at: P,
    pub heading: f64,
    pub kind: Kind,
    pub cost: f64,
    pub crossing: Option<EdgeEnds>,
}

impl Node {
    /// A node on the ground, nothing yet built from it.
    pub fn on(at: P, heading: f64) -> Self {
        Self {
            at,
            heading,
            kind: Kind::Ground,
            cost: 0.0,
            crossing: None,
        }
    }
}

/// The line's track from `from` (leaving at `from_heading`) to `to`
/// (arriving at `to_heading`) through the route's cells, its heights the
/// cheapest within its grade at `prices` ([`profile`]); none if no heights
/// meet the grade. Both ends keep their stations' heights.
pub fn track(
    land: &Land,
    prices: &Prices,
    from: P,
    from_heading: f64,
    to: P,
    to_heading: f64,
    cells: &[(f64, f64)],
) -> Option<Vec<Node>> {
    let nodes = align(land, from, from_heading, to, to_heading, cells);
    let holds = ends_held(&nodes);
    profile(land, prices, &nodes, &holds)
}

/// The holds of a line with no crossing: its two ends at their heights.
pub fn ends_held(nodes: &[Node]) -> Vec<Hold> {
    let n = nodes.len();
    (0..n)
        .map(|k| {
            if k == 0 || k + 1 == n {
                Hold::At(nodes[k].at.z)
            } else {
                Hold::Free
            }
        })
        .collect()
}

/// The line's nodes from `from` (leaving at `from_heading`) to `to`
/// (arriving at `to_heading`) through the route's cells, on the ground:
/// about [`EDGE`] apart, smoothed so no curve is tighter than
/// [`MIN_RADIUS`] where the route allows. Both ends keep their stations'
/// heights.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub fn align(
    land: &Land,
    from: P,
    from_heading: f64,
    to: P,
    to_heading: f64,
    cells: &[(f64, f64)],
) -> Vec<Node> {
    let (fx, fy) = unit(from_heading);
    let (tx, ty) = unit(to_heading);
    // Straight out of each station along its track, then the route.
    let mut path: Vec<(f64, f64)> =
        vec![(from.x, from.y), (from.x + fx * LEAD, from.y + fy * LEAD)];
    path.extend(cells.iter().copied().skip(1));
    if path.len() > 2 {
        path.pop();
    }
    path.push((to.x - tx * LEAD, to.y - ty * LEAD));
    path.push((to.x, to.y));
    // Points about EDGE apart along it, its ends kept.
    let mut lengths = vec![0.0];
    for w in path.windows(2) {
        let l = lengths.last().copied().unwrap_or(0.0) + (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
        lengths.push(l);
    }
    let total = lengths.last().copied().unwrap_or(0.0);
    let edges = (total / EDGE).round().max(1.0) as usize;
    let at = |s: f64| {
        let k = lengths.partition_point(|l| *l < s).clamp(1, path.len() - 1);
        let (l0, l1) = (lengths[k - 1], lengths[k]);
        let t = if l1 > l0 { (s - l0) / (l1 - l0) } else { 0.0 };
        (
            path[k - 1].0 + (path[k].0 - path[k - 1].0) * t,
            path[k - 1].1 + (path[k].1 - path[k - 1].1) * t,
        )
    };
    let mut points: Vec<(f64, f64)> = (0..=edges)
        .map(|k| at(total * k as f64 / edges as f64))
        .collect();
    // Smoothed: each inner point drawn towards its neighbours' middle, the
    // two next to either end held on their station's axis.
    let n = points.len();
    for _ in 0..12 {
        let before = points.clone();
        for k in 2..n.saturating_sub(2) {
            let mid = (
                (before[k - 1].0 + before[k + 1].0) / 2.0,
                (before[k - 1].1 + before[k + 1].1) / 2.0,
            );
            points[k] = (
                before[k].0 * 0.5 + mid.0 * 0.5,
                before[k].1 * 0.5 + mid.1 * 0.5,
            );
        }
    }
    if n >= 3 {
        let d1 = (points[1].0 - points[0].0).hypot(points[1].1 - points[0].1);
        points[1] = (from.x + fx * d1, from.y + fy * d1);
        let dn = (points[n - 1].0 - points[n - 2].0).hypot(points[n - 1].1 - points[n - 2].1);
        points[n - 2] = (to.x - tx * dn, to.y - ty * dn);
    }
    // Headings: each end its station's; between, along its neighbours.
    let headings: Vec<f64> = (0..n)
        .map(|k| {
            if k == 0 {
                from_heading
            } else if k == n - 1 {
                to_heading
            } else {
                (points[k + 1].1 - points[k - 1].1).atan2(points[k + 1].0 - points[k - 1].0)
            }
        })
        .collect();
    // On the ground, the ends at their stations' heights.
    (0..n)
        .map(|k| {
            let z = if k == 0 {
                from.z
            } else if k == n - 1 {
                to.z
            } else {
                land.height(points[k].0, points[k].1)
            };
            Node::on(
                P {
                    x: points[k].0,
                    y: points[k].1,
                    z,
                },
                headings[k],
            )
        })
        .collect()
}

/// How a node's height is held while a line's heights are chosen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hold {
    /// Wherever is cheapest.
    Free,
    /// At this height: a station's end. Its edges are on the ground or a
    /// bridge, never a tunnel.
    At(f64),
    /// At this height, a node already laid: its edge may be anything.
    Laid(f64),
    /// Where a street at this height crosses: at its height, a level
    /// crossing whose edges are on the ground; [`OVER`] above it on a
    /// bridge; or [`UNDER`] below it in a tunnel.
    Street(f64),
    /// Where a street at this height is met that no level crossing may be
    /// laid on: over it or under it, as for [`Hold::Street`].
    Clear(f64),
}

/// One of the points an edge is priced at: how far along it, the ground's
/// height there, and whether water or another railway lies there.
#[derive(Debug, Clone, Copy, Default)]
struct Sample {
    t: f64,
    ground: f64,
    wet: bool,
    rail: bool,
}

/// An edge's samples, at its eighths.
fn samples(land: &Land, a: P, b: P) -> [Sample; 4] {
    let mut out = [Sample::default(); 4];
    for (k, s) in out.iter_mut().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let t = (2 * k + 1) as f64 / 8.0;
        let (x, y) = (a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        let f = land.flags_at(x, y).unwrap_or(0);
        *s = Sample {
            t,
            ground: land.height(x, y),
            wet: f & land::WATER != 0,
            rail: f & land::TRACK != 0,
        };
    }
    out
}

/// What an edge `len` long costs from height `z0` to `z1` over `ground`,
/// built as `kind`, if it can be: on the ground nowhere over water; a
/// bridge only [`costs::BRIDGE_LEAST`] above the ground, or over water; a
/// tunnel only [`costs::TUNNEL_LEAST`] under it, nowhere under water. Over
/// another railway only a bridge [`OVER`] above it or a tunnel [`UNDER`]
/// below it, the railway taken at the ground's height. What it
/// is weighed at, its climb and any grade beyond [`MAX_GRADE`] counted, and
/// what the game charges for it.
fn edge_cost(
    prices: &Prices,
    ground: &[Sample; 4],
    len: f64,
    z0: f64,
    z1: f64,
    kind: Kind,
) -> Option<(f64, f64)> {
    let mut sum = 0.0;
    for &Sample {
        t,
        ground: g,
        wet,
        rail,
    } in ground
    {
        let h = z0 + (z1 - z0) * t - g;
        let metre = match kind {
            Kind::Ground if wet || rail => None,
            Kind::Bridge if rail && h < OVER => None,
            Kind::Tunnel if rail && -h < UNDER => None,
            Kind::Ground => Some(prices.ground(h)),
            // Over water the ground is the bed: the bridge's height there
            // is priced as a middling one.
            Kind::Bridge if wet => (h >= 2.0)
                .then(|| prices.bridge(h.clamp(costs::BRIDGE_LEAST, 12.0)))
                .flatten(),
            Kind::Bridge => prices.bridge(h),
            Kind::Tunnel if wet => None,
            Kind::Tunnel => prices.tunnel(-h),
        }?;
        sum += metre * len / 4.0;
    }
    let rise = (z1 - z0).abs();
    let steep = (rise - MAX_GRADE * len).max(0.0);
    Some((sum + prices.scale * (CLIMB * rise + STEEP * steep), sum))
}

/// The kinds an edge from a node at `z` may be built as, by its hold.
fn kinds(hold: Hold, z: f64) -> &'static [Kind] {
    match hold {
        Hold::Free | Hold::Laid(_) => &[Kind::Ground, Kind::Bridge, Kind::Tunnel],
        // Out of a station on the ground, or over water by a bridge.
        Hold::At(_) => &[Kind::Ground, Kind::Bridge],
        Hold::Street(s) if (z - s).abs() < LEVEL => &[Kind::Ground],
        Hold::Street(s) | Hold::Clear(s) if z > s => &[Kind::Bridge],
        Hold::Street(_) | Hold::Clear(_) => &[Kind::Tunnel],
    }
}

/// The line's heights and what each edge is built as, for the least cost
/// at `prices`, keeping to [`MAX_GRADE`] where it can ([`STEEP`] a metre
/// beyond it) and never steeper than [`STEEPEST`]: every node's
/// height chosen among levels [`LEVEL`] apart, as deep or high as
/// [`REACH`] off the ground, by a search over the whole line, so a valley
/// is bridged and a hill tunnelled where that is cheaper than the earth
/// moved for an embankment or a cutting. Held nodes keep their heights
/// ([`Hold`]); a crossing taken over or under its street is a crossing no
/// more. None if no heights meet the grade.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub fn profile(land: &Land, prices: &Prices, nodes: &[Node], holds: &[Hold]) -> Option<Vec<Node>> {
    std::iter::once(STEEPEST)
        .chain(STEEPER)
        .find_map(|steepest| profile_within(land, prices, nodes, holds, steepest))
}

/// [`profile`] with no grade steeper than `steepest`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn profile_within(
    land: &Land,
    prices: &Prices,
    nodes: &[Node],
    holds: &[Hold],
    steepest: f64,
) -> Option<Vec<Node>> {
    let n = nodes.len();
    if n < 2 || holds.len() != n {
        return None;
    }
    let grounds: Vec<[Sample; 4]> = nodes
        .windows(2)
        .map(|w| samples(land, w[0].at, w[1].at))
        .collect();
    let lengths: Vec<f64> = nodes
        .windows(2)
        .map(|w| w[0].at.flat_distance(w[1].at))
        .collect();
    // The levels: from the lowest ground (or hold) less REACH to the
    // highest more.
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for (k, node) in nodes.iter().enumerate() {
        let g = land.height(node.at.x, node.at.y);
        let held = match holds[k] {
            Hold::Free => g,
            Hold::At(z) | Hold::Laid(z) | Hold::Street(z) | Hold::Clear(z) => z,
        };
        lo = lo.min(g.min(held));
        hi = hi.max(g.max(held));
    }
    let base = lo - REACH;
    let count = (((hi + REACH) - base) / LEVEL).ceil() as usize + 1;
    let level = |i: usize| base + i as f64 * LEVEL;
    let nearest = |z: f64| ((z - base) / LEVEL).round().max(0.0) as usize;
    let allowed = |k: usize, i: usize| match holds[k] {
        Hold::Free => true,
        Hold::At(z) | Hold::Laid(z) => i == nearest(z),
        Hold::Street(s) => i == nearest(s) || level(i) >= s + OVER || level(i) <= s - UNDER,
        Hold::Clear(s) => level(i) >= s + OVER || level(i) <= s - UNDER,
    };
    // Held heights exactly, not their nearest level.
    let height = |k: usize, i: usize| match holds[k] {
        Hold::At(z) | Hold::Laid(z) => z,
        Hold::Street(s) if i == nearest(s) => s,
        _ => level(i),
    };
    let at_crossing =
        |k: usize, z: f64| matches!(holds[k], Hold::Street(s) if (z - s).abs() < LEVEL);
    let mut cost = vec![vec![f64::INFINITY; count]; n];
    let mut back = vec![vec![(usize::MAX, Kind::Ground, 0.0); count]; n];
    // Each back step: the node before, the edge's kind and its price.
    for (i, c) in cost[0].iter_mut().enumerate() {
        if allowed(0, i) {
            *c = 0.0;
        }
    }
    for k in 1..n {
        let len = lengths[k - 1];
        let reach = (steepest * len / LEVEL).ceil() as usize;
        for i in 0..count {
            if !allowed(k, i) {
                continue;
            }
            let z1 = height(k, i);
            let into = kinds(holds[k], z1);
            for j in i.saturating_sub(reach)..=(i + reach).min(count - 1) {
                let before = cost[k - 1][j];
                if !before.is_finite() {
                    continue;
                }
                let z0 = height(k - 1, j);
                // Held heights lie off the levels by up to half of one.
                if (z1 - z0).abs() > steepest * len + LEVEL / 2.0 {
                    continue;
                }
                // A level crossing lies level: the game refuses one on a
                // grade ("Too Much Incline", 2026-10-30).
                if (at_crossing(k - 1, z0) || at_crossing(k, z1))
                    && (z1 - z0).abs() > CROSSING_GRADE * len + LEVEL / 2.0
                {
                    continue;
                }
                for &kind in kinds(holds[k - 1], z0) {
                    if !into.contains(&kind) {
                        continue;
                    }
                    let Some((e, price)) = edge_cost(prices, &grounds[k - 1], len, z0, z1, kind)
                    else {
                        continue;
                    };
                    if before + e < cost[k][i] {
                        cost[k][i] = before + e;
                        back[k][i] = (j, kind, price);
                    }
                }
            }
        }
    }
    let (mut i, _) = cost[n - 1]
        .iter()
        .enumerate()
        .filter(|(_, c)| c.is_finite())
        .min_by(|a, b| a.1.total_cmp(b.1))?;
    let mut out = nodes.to_vec();
    out[n - 1].at.z = height(n - 1, i);
    out[n - 1].kind = Kind::Ground;
    out[n - 1].cost = 0.0;
    for k in (1..n).rev() {
        let (j, kind, price) = back[k][i];
        out[k - 1].at.z = height(k - 1, j);
        out[k - 1].kind = kind;
        out[k - 1].cost = price;
        i = j;
    }
    // A crossing not taken at its street's height is no crossing; one
    // taken is priced with its edge.
    for k in 0..n {
        if let Hold::Street(s) = holds[k] {
            if (out[k].at.z - s).abs() >= LEVEL {
                out[k].crossing = None;
            } else if out[k].crossing.is_some() {
                out[k].cost += prices.crossing();
            }
        }
    }
    Some(out)
}

/// What a line's track costs, as planned.
pub fn cost(nodes: &[Node]) -> f64 {
    nodes.iter().map(|n| n.cost).sum()
}

/// Track in words, for the AI's log: each edge's kind, length and grade,
/// and where it crosses a street.
pub fn describe(nodes: &[Node]) -> String {
    nodes
        .windows(2)
        .map(|w| {
            let d = w[0].at.flat_distance(w[1].at).max(1e-6);
            let grade = 100.0 * (w[1].at.z - w[0].at.z) / d;
            let kind = match w[0].kind {
                Kind::Ground => "ground",
                Kind::Bridge => "bridge",
                Kind::Tunnel => "tunnel",
            };
            let crossing = if w[0].crossing.is_some() {
                "crossing, "
            } else {
                ""
            };
            format!("{crossing}{kind} {d:.0} m at {grade:+.1}%")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// A point on a street edge's curve, `u` from its end `a` (0) to `b` (1):
/// the quadratic through its ends and its middle, which the game's own
/// curve keeps within a metre or two of.
fn street_at(a: P, mid: P, b: P, u: f64) -> P {
    let c = P {
        x: 2.0 * mid.x - (a.x + b.x) / 2.0,
        y: 2.0 * mid.y - (a.y + b.y) / 2.0,
        z: 2.0 * mid.z - (a.z + b.z) / 2.0,
    };
    let (p, q, r) = ((1.0 - u) * (1.0 - u), 2.0 * u * (1.0 - u), u * u);
    P {
        x: p * a.x + q * c.x + r * b.x,
        y: p * a.y + q * c.y + r * b.y,
        z: p * a.z + q * c.z + r * b.z,
    }
}

/// Where two segments in plan cross: how far along each, if they do.
fn segments_cross(a0: P, a1: P, b0: P, b1: P) -> Option<(f64, f64)> {
    let (rx, ry) = (a1.x - a0.x, a1.y - a0.y);
    let (sx, sy) = (b1.x - b0.x, b1.y - b0.y);
    let d = rx * sy - ry * sx;
    if d.abs() < 1e-9 {
        return None;
    }
    let (qx, qy) = (b0.x - a0.x, b0.y - a0.y);
    let t = (qx * sy - qy * sx) / d;
    let u = (qx * ry - qy * rx) / d;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some((t, u))
}

/// A line's nodes with its crossings, and how each node's height is held.
pub type Crossed = (Vec<Node>, Vec<Hold>);

/// The pieces a street's curve is cut into when crossings are sought.
const STREET_PIECES: u32 = 16;

/// How near a node of the line a street may be met before the meeting
/// takes that node's place, in metres: a shorter edge would climb steeply
/// for its length (a 1 m edge at 15 %, refused "Too Much Incline",
/// 2026-10-30).
pub const MERGE: f64 = 20.0;

/// The line's nodes with a node where it meets each street, and how each
/// node's height is held ([`Hold`]): its ends at their heights; a level
/// crossing at its street's height, splitting the street's edge as the
/// track tool lays one (the track straight through it), where one may be
/// laid; else over or under the street. No level crossing at too narrow an
/// angle ([`CROSSING_ANGLE`]), on a steep street, by its edge's ends,
/// another crossing or a station, on a street with stops on it, a
/// company's, or by a junction whose settings a company's edge names (the
/// room refuses a split of those, D21). A street on a bridge or in a tunnel
/// is not met. A meeting within [`MERGE`] of a node takes its place.
pub fn cross(nodes: &[Node], streets: &[AiStreet]) -> Crossed {
    // Every meeting: its edge, how far along it, where, and the street's
    // edge where a level crossing may be laid.
    let mut found: Vec<(usize, f64, P, Option<EdgeEnds>)> = Vec::new();
    let mut seen: Vec<(EdgeEnds, P)> = Vec::new();
    for (k, w) in nodes.windows(2).enumerate() {
        let (a0, a1) = (w[0].at, w[1].at);
        let heading = (a1.y - a0.y).atan2(a1.x - a0.x);
        for street in streets {
            if street.structure {
                continue;
            }
            let (sa, sm, sb) = (P::of(street.a), P::of(street.mid), P::of(street.b));
            for piece in 0..STREET_PIECES {
                let (u0, u1) = (
                    f64::from(piece) / f64::from(STREET_PIECES),
                    f64::from(piece + 1) / f64::from(STREET_PIECES),
                );
                let (b0, b1) = (street_at(sa, sm, sb, u0), street_at(sa, sm, sb, u1));
                let Some((t, s)) = segments_cross(a0, a1, b0, b1) else {
                    continue;
                };
                let at = street_at(sa, sm, sb, u0 + (u1 - u0) * s);
                // Where two of its pieces meet, or a street the game named
                // twice: one meeting.
                let ends = EdgeEnds {
                    a: street.a,
                    b: street.b,
                };
                if seen
                    .iter()
                    .any(|(e, p)| *e == ends && p.flat_distance(at) < 2.0)
                {
                    continue;
                }
                seen.push((ends, at));
                let along = (b1.y - b0.y).atan2(b1.x - b0.x);
                let angle = angle_between(heading, along)
                    .min(angle_between(heading, along + std::f64::consts::PI));
                let near_end =
                    at.flat_distance(sa) < CROSSING_CLEAR || at.flat_distance(sb) < CROSSING_CLEAR;
                let steep = (b1.z - b0.z).abs() > CROSSING_STREET_GRADE * b0.flat_distance(b1);
                let level = angle >= CROSSING_ANGLE
                    && !steep
                    && !near_end
                    && street.objects == 0
                    && !street.owned
                    && !street.company_junction;
                found.push((k, t, at, level.then_some(ends)));
            }
        }
    }
    found.sort_by(|x, y| x.0.cmp(&y.0).then(x.1.total_cmp(&y.1)));
    // Level crossings apart, and away from the stations.
    let (first, last) = (nodes[0].at, nodes[nodes.len() - 1].at);
    for i in 0..found.len() {
        let at = found[i].2;
        let crowded = found
            .iter()
            .enumerate()
            .any(|(j, g)| j != i && g.2.flat_distance(at) < CROSSING_APART);
        if crowded
            || at.flat_distance(first) < CROSSING_APART
            || at.flat_distance(last) < CROSSING_APART
        {
            found[i].3 = None;
        }
    }
    let mut out = nodes.to_vec();
    let mut holds = ends_held(nodes);
    // From the last back, so the nodes before each stay where they are.
    for (k, _, at, ends) in found.into_iter().rev() {
        let (a, b) = (out[k].at, out[k + 1].at);
        let node = Node {
            crossing: ends,
            ..Node::on(at, (b.y - a.y).atan2(b.x - a.x))
        };
        let hold = match ends {
            Some(_) => Hold::Street(at.z),
            None => Hold::Clear(at.z),
        };
        let last = out.len() - 1;
        if a.flat_distance(at) < MERGE && k > 0 && holds[k] == Hold::Free {
            out[k] = node;
            holds[k] = hold;
        } else if b.flat_distance(at) < MERGE && k + 1 < last && holds[k + 1] == Hold::Free {
            out[k + 1] = node;
            holds[k + 1] = hold;
        } else {
            out.insert(k + 1, node);
            holds.insert(k + 1, hold);
        }
    }
    (out, holds)
}
/// Where the route crosses streets, bunched: a point and a radius around
/// each run of street cells it passes, for the game to name the streets
/// there.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn street_runs(land: &Land, cells: &[(f64, f64)]) -> Vec<(P, u32)> {
    let mut runs: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut last: Option<(f64, f64)> = None;
    for w in cells.windows(2) {
        let (a, b) = (w[0], w[1]);
        for k in 0..=4 {
            let t = f64::from(k) / 4.0;
            let p = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            if land
                .flags_at(p.0, p.1)
                .is_some_and(|f| f & land::STREET != 0)
            {
                let joined = last.is_some_and(|q| (q.0 - p.0).hypot(q.1 - p.1) <= 3.0 * STEP);
                match runs.last_mut() {
                    Some(run) if joined => run.push(p),
                    _ => runs.push(vec![p]),
                }
                last = Some(p);
            }
        }
    }
    runs.into_iter()
        .map(|run| {
            let (mut x, mut y) = (0.0, 0.0);
            #[allow(clippy::cast_precision_loss)]
            let n = run.len() as f64;
            for p in &run {
                x += p.0 / n;
                y += p.1 / n;
            }
            let r = run
                .iter()
                .map(|p| (p.0 - x).hypot(p.1 - y))
                .fold(0.0, f64::max);
            (P { x, y, z: 0.0 }, (r + 2.0 * STEP).ceil() as u32)
        })
        .collect()
}

/// The tightest curve along `nodes`, in metres: each inner node's turn
/// over its neighbours' spacing.
pub fn tightest(nodes: &[Node]) -> f64 {
    nodes
        .windows(3)
        .map(|w| {
            let (a, b, c) = (w[0].at, w[1].at, w[2].at);
            let h0 = (b.y - a.y).atan2(b.x - a.x);
            let h1 = (c.y - b.y).atan2(c.x - b.x);
            let turn = angle_between(h0, h1);
            let span = (a.flat_distance(b) + b.flat_distance(c)) / 2.0;
            if turn < 1e-6 {
                f64::INFINITY
            } else {
                span / turn
            }
        })
        .fold(f64::INFINITY, f64::min)
}

/// On straight, level ground three 100 m edges can be laid as two
/// 150 m edges with the same alignment. Keep crossings, structures,
/// grades and bends exactly as planned. The normal verdict and piece
/// limits still apply to the result.
pub(crate) fn compact_straights(nodes: &[Node]) -> Vec<Node> {
    let mut out = Vec::with_capacity(nodes.len());
    let mut i = 0;
    while i < nodes.len() {
        let a = nodes[i];
        if let Some(span) = nodes.get(i..i + 4) {
            let b = span[3];
            let dx = b.at.x - a.at.x;
            let dy = b.at.y - a.at.y;
            let length = dx.hypot(dy);
            let heading = dy.atan2(dx);
            let flat = (260.0..=320.0).contains(&length)
                && span.iter().all(|n| {
                    n.kind == Kind::Ground
                        && n.crossing.is_none()
                        && (n.at.z - a.at.z).abs() < 0.0005
                        && angle_between(n.heading, heading) < 1e-5
                        && ((n.at.x - a.at.x) * dy - (n.at.y - a.at.y) * dx).abs() < 0.001 * length
                })
                && span.windows(2).all(|pair| {
                    let p = pair[0].at;
                    let q = pair[1].at;
                    (q.x - p.x) * dx + (q.y - p.y) * dy > 0.0
                });
            if flat {
                let half = cost(&span[..3]) * 0.5;
                out.push(Node { cost: half, ..a });
                out.push(Node {
                    at: P {
                        x: a.at.x + dx / 2.0,
                        y: a.at.y + dy / 2.0,
                        z: a.at.z,
                    },
                    heading,
                    cost: half,
                    ..a
                });
                i += 3;
                continue;
            }
        }
        out.push(a);
        i += 1;
    }
    out
}

/// One build of a line's track: the nodes it lays, from `first` to `last`,
/// and what it should cost.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub build: TrackBuild,
    pub first: usize,
    pub last: usize,
    pub cost: f64,
}

/// The track builds for `nodes`, about [`PIECE_EDGES`] edges each: every
/// piece starts on the track node the one before it laid (the first on the
/// station's end), the last ends on the other station's, and none ends on
/// a level crossing, which splits its street (a crossing's vertex
/// [`Resolve::Split`]s the street edge). Each edge's tangents follow the
/// track's heading, their length the edge's; a bridge is `prices`'s bridge.
pub fn pieces(nodes: &[Node], year: i32, prices: &Prices) -> Vec<Piece> {
    split_pieces(nodes, year, prices, false)
}

/// Group up to nine plain ground links or one kilometre per order.
/// The alignment, price estimate and all vertices are unchanged. Keep
/// short trials over structures and crossings so refusals stay local.
pub(crate) fn split_pieces(
    nodes: &[Node],
    year: i32,
    prices: &Prices,
    group_ground: bool,
) -> Vec<Piece> {
    let mut out = Vec::new();
    let last = nodes.len().saturating_sub(1);
    let mut k = 0;
    while k < last {
        let mut end = (k + PIECE_EDGES).min(last);
        if group_ground {
            let mut metres = 0.0;
            for (i, pair) in nodes[k..].windows(2).take(9).enumerate() {
                let (a, b) = (pair[0], pair[1]);
                metres += a.at.flat_distance(b.at);
                if a.kind != Kind::Ground
                    || a.crossing.is_some()
                    || b.crossing.is_some()
                    || metres > 1_000.0
                {
                    break;
                }
                end = end.max(k + i + 1);
            }
        }
        while end < last && nodes[end].crossing.is_some() {
            end += 1;
        }
        let vertices: Vec<Vertex> = (k..=end)
            .map(|i| Vertex {
                pos: nodes[i].at.pos(),
                resolve: match nodes[i].crossing {
                    _ if i == k || i == last => Resolve::Node(Network::Track),
                    Some(ends) => Resolve::Split(EdgeRef {
                        network: Network::Street,
                        ends,
                    }),
                    None => Resolve::New,
                },
            })
            .collect();
        let links: Vec<Link> = (k..end)
            .map(|i| {
                let (a, b) = (nodes[i], nodes[i + 1]);
                let len = a.at.flat_distance(b.at);
                let dz = b.at.z - a.at.z;
                let tangent = |heading: f64| {
                    let (ux, uy) = unit(heading);
                    mm_tangent(ux * len, uy * len, dz)
                };
                Link {
                    from: u16::try_from(i - k).unwrap_or(0),
                    to: u16::try_from(i + 1 - k).unwrap_or(0),
                    tangent0: tangent(a.heading),
                    tangent1: tangent(b.heading),
                    structure: match a.kind {
                        Kind::Ground => Structure::Ground,
                        Kind::Bridge => Structure::Bridge(res(prices.bridge_type())),
                        Kind::Tunnel => Structure::Tunnel(res(costs::TUNNEL)),
                    },
                    kind: None,
                    decorations: BoundedVec::default(),
                    locked: false,
                    owned: true,
                    lanes: BoundedVec::default(),
                    precedence: None,
                    position0: None,
                    position1: None,
                    kept: BoundedVec::default(),
                }
            })
            .collect();
        if let (Ok(vertices), Ok(links)) = (BoundedVec::new(vertices), BoundedVec::new(links))
            && let Ok(polyline) = Polyline::new(vertices, links, BoundedVec::default())
        {
            out.push(Piece {
                build: TrackBuild {
                    track: res(track_template(year)),
                    style: None,
                    catenary: false,
                    polyline,
                    crossing_type: None,
                },
                first: k,
                last: end,
                cost: nodes[k..end].iter().map(|n| n.cost).sum(),
            });
        }
        k = end;
    }
    out
}

#[allow(clippy::cast_possible_truncation)]
fn mm_tangent(x: f64, y: f64, z: f64) -> Tangent {
    Tangent {
        x: (x * 1000.0).round() as i32,
        y: (y * 1000.0).round() as i32,
        z: (z * 1000.0).round() as i32,
    }
}

/// How far a passing loop's track runs beside the line's, centre to
/// centre, in metres: the standard track's spacing (`trackDistance`).
pub const LOOP_OFFSET: f64 = 5.0;
/// The edges of line a passing loop runs beside: about 300 m, room for a
/// train of six wagons to wait clear of the other's.
pub const LOOP_EDGES: usize = 3;
/// The same for a train of twelve: about 400 m.
pub const LOOP_EDGES_LONG: usize = 4;
/// The most a passing loop's stretch of line turns, node to node.
pub const LOOP_TURN: f64 = 3.0 * std::f64::consts::PI / 180.0;
/// The shortest line given a passing loop, in metres.
pub const LOOP_FROM: f64 = 2_000.0;
/// How far along its edge from a passing loop's switch each of its
/// signals stands: where the loop's track has drawn clear of the line's.
/// Nearer, the game refuses one ("Construction Not Possible" within 30 %
/// of the switch, 2026-10-30, run 35); so a train waits 75 m short of the
/// switch, inside the loop.
pub const SIGNAL_AT: f64 = 0.75;

/// The signal a line's year offers (`signal_path_a.con.lua` until 1950,
/// then `signal_path_c`).
pub fn signal_model(year: i32) -> &'static str {
    if year >= 1950 {
        "infrastructure/signal/signal_path_c.con"
    } else {
        "infrastructure/signal/signal_path_a.con"
    }
}

/// A node's place `side` of the line (+1 left of its heading, -1 right),
/// [`LOOP_OFFSET`] off it.
fn beside(node: &Node, side: f64) -> P {
    let (ux, uy) = unit(node.heading);
    P {
        x: node.at.x - uy * side * LOOP_OFFSET,
        y: node.at.y + ux * side * LOOP_OFFSET,
        z: node.at.z,
    }
}

/// How long a stretch of line each passing loop serves, in metres: a line
/// twice as long gets two, and room for three trains.
pub const LOOP_SPACING: f64 = 2_500.0;

/// Keep a loop straight, on ordinary lengths of track. Check this
/// again when recovering the site from a previous driver.
pub(crate) fn suitable_span(span: &[Node]) -> bool {
    span.windows(2).all(|w| {
        let (a, b) = (w[0], w[1]);
        let length = a.at.flat_distance(b.at);
        let direction = (b.at.y - a.at.y).atan2(b.at.x - a.at.x);
        (80.0..=165.0).contains(&length)
            && (b.at.z - a.at.z).abs() <= length * MAX_GRADE + 0.002
            && angle_between(a.heading, b.heading) <= LOOP_TURN
            && angle_between(a.heading, direction) <= LOOP_TURN
            && angle_between(b.heading, direction) <= LOOP_TURN
    })
}

/// The side a passing loop beside the line's nodes from `k` may take, if
/// it fits there: [`LOOP_EDGES`] edges on the ground, straight (each node
/// turned [`LOOP_TURN`] at most), crossing no street, clear of the
/// stations, with free land on that side of them.
fn loop_fits(land: &Land, nodes: &[Node], k: usize, edges: usize) -> Option<f64> {
    if k == 0 || k + edges + 1 >= nodes.len() {
        return None;
    }
    let span = &nodes[k..=k + edges];
    let ground = span[..edges].iter().all(|n| n.kind == Kind::Ground)
        && span.iter().all(|n| n.crossing.is_none());
    if !ground || !suitable_span(span) {
        return None;
    }
    [1.0, -1.0].into_iter().find(|side| {
        span.iter().all(|n| {
            let p = beside(n, *side);
            land.flags_at(p.x, p.y)
                .is_some_and(|f| f & (land::BUILT | land::STREET | land::TRACK | land::WATER) == 0)
        })
    })
}

/// Where a line's passing loops go: none on a line shorter than
/// [`LOOP_FROM`], else one for each [`LOOP_SPACING`] of it (one at least),
/// each as near its even share of the line as one fits ([`loop_fits`]), no
/// two touching. Each loop's first node and side, along the line.
pub fn loop_sites(land: &Land, nodes: &[Node], edges: usize) -> Vec<(usize, f64)> {
    select_loops(land, nodes, edges, false)
}

/// A single loop serves two trains best near the middle, even on a
/// line long enough for more than one loop.
pub(crate) fn middle_loop(land: &Land, nodes: &[Node], edges: usize) -> Option<(usize, f64)> {
    select_loops(land, nodes, edges, true).into_iter().next()
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn select_loops(land: &Land, nodes: &[Node], edges: usize, single: bool) -> Vec<(usize, f64)> {
    let mut along = vec![0.0];
    for w in nodes.windows(2) {
        along.push(along.last().copied().unwrap_or(0.0) + w[0].at.flat_distance(w[1].at));
    }
    let length = along.last().copied().unwrap_or(0.0);
    if nodes.len() < edges + 3 || length < LOOP_FROM {
        return Vec::new();
    }
    let count = if single {
        1
    } else {
        ((length / LOOP_SPACING).floor() as usize).max(1)
    };
    let mut out: Vec<(usize, f64)> = Vec::new();
    for i in 1..=count {
        let target = length * i as f64 / (count + 1) as f64;
        let middle = |k: usize| (along[k] + along[k + edges]) / 2.0;
        let mut firsts: Vec<usize> = (1..nodes.len().saturating_sub(edges + 1)).collect();
        firsts.sort_by(|a, b| {
            (middle(*a) - target)
                .abs()
                .total_cmp(&(middle(*b) - target).abs())
        });
        let site = firsts.into_iter().find_map(|k| {
            // Apart from the loops chosen: a node of single track between.
            let apart = out
                .iter()
                .all(|(o, _)| k > o + edges + 1 || k + edges + 1 < *o);
            if !apart {
                return None;
            }
            loop_fits(land, nodes, k, edges).map(|side| (k, side))
        });
        out.extend(site);
    }
    out.sort_by_key(|(k, _)| *k);
    out
}
/// The passing loop's track beside the line's nodes from `k`: from node
/// `k`, where it leaves the line as a switch, `side` of it, back onto it at
/// node `k` + [`LOOP_EDGES`]; each edge's tangents along the line's heading,
/// its inner nodes at the line's heights.
pub fn passing_loop(
    nodes: &[Node],
    k: usize,
    edges: usize,
    side: f64,
    year: i32,
) -> Option<TrackBuild> {
    let m = k + edges;
    let at = |i: usize| {
        if i == k || i == m {
            nodes[i].at
        } else {
            beside(&nodes[i], side)
        }
    };
    let vertices: Vec<Vertex> = (k..=m)
        .map(|i| Vertex {
            pos: at(i).pos(),
            resolve: if i == k || i == m {
                Resolve::Node(Network::Track)
            } else {
                Resolve::New
            },
        })
        .collect();
    let links: Vec<Link> = (k..m)
        .map(|i| {
            let (a, b) = (at(i), at(i + 1));
            let len = a.flat_distance(b);
            let tangent = |heading: f64| {
                let (ux, uy) = unit(heading);
                mm_tangent(ux * len, uy * len, b.z - a.z)
            };
            Link {
                from: u16::try_from(i - k).unwrap_or(0),
                to: u16::try_from(i + 1 - k).unwrap_or(0),
                tangent0: tangent(nodes[i].heading),
                tangent1: tangent(nodes[i + 1].heading),
                structure: Structure::Ground,
                kind: None,
                decorations: BoundedVec::default(),
                locked: false,
                owned: true,
                lanes: BoundedVec::default(),
                precedence: None,
                position0: None,
                position1: None,
                kept: BoundedVec::default(),
            }
        })
        .collect();
    Some(TrackBuild {
        track: res(track_template(year)),
        style: None,
        catenary: false,
        polyline: Polyline::new(
            BoundedVec::new(vertices).ok()?,
            BoundedVec::new(links).ok()?,
            BoundedVec::default(),
        )
        .ok()?,
        crossing_type: None,
    })
}

/// The engine's side flag that makes a one-way signal pass trains running
/// the way its `direction` points: the right-hand side, as a signal stands
/// beside the trains it controls on a right-hand railway (as on TPF2).
pub const FORWARD_LEFT: bool = false;

/// The two paths, each in its train's direction. Use exactly the same
/// exit edge, side and position for construction and confirmation. A
/// reverse path already reverses the side relative to the original edge.
pub(crate) struct LoopPaths([BoundedVec<Pos, 5>; 2]);

impl LoopPaths {
    pub(crate) fn new(
        nodes: &[Node],
        k: usize,
        edges: usize,
        side: f64,
        year: i32,
    ) -> Option<Self> {
        let span = nodes.get(k..=k.checked_add(edges)?)?;
        if !(LOOP_EDGES..=LOOP_EDGES_LONG).contains(&edges) || !suitable_span(span) {
            return None;
        }
        let main = span.iter().map(|n| n.at.pos()).collect();
        let back = passing_loop(nodes, k, edges, side, year)?
            .polyline
            .vertices
            .iter()
            .rev()
            .map(|v| v.pos)
            .collect();
        Some(Self([
            BoundedVec::new(main).ok()?,
            BoundedVec::new(back).ok()?,
        ]))
    }

    #[allow(clippy::cast_possible_truncation)]
    fn exit() -> NewSignal {
        NewSignal {
            at: Fraction(((1.0 - SIGNAL_AT) * 1_000_000.0).round() as i32),
            left: FORWARD_LEFT,
        }
    }

    pub(crate) fn question(&self, siding: bool, year: i32) -> AiQuestion {
        AiQuestion::RailPath {
            nodes: self.0[usize::from(siding)].clone(),
            exit: (Text::lossy(signal_model(year)), Self::exit()),
        }
    }

    /// The two one-way exits belong in a single signal-tool proposal.
    pub(crate) fn signals(&self, year: i32) -> Option<PlaceSignals> {
        let mut edges = Vec::with_capacity(2);
        for path in &self.0 {
            let &[.., a, b] = path.as_ref() else {
                return None;
            };
            edges.push(SignalEdge {
                edge: EdgeEnds { a, b },
                add: BoundedVec::new(vec![Self::exit()]).ok()?,
                remove: BoundedVec::default(),
            });
        }
        Some(PlaceSignals {
            model: Text::lossy(signal_model(year)),
            one_way: true,
            params: BoundedVec::default(),
            edges: BoundedVec::new(edges).ok()?,
        })
    }
}

/// How near a new station's free end a rail depot of its own must join
/// the track for the new line to share it, in metres.
pub const DEPOT_SHARE: f64 = 400.0;

/// The track from a station's free `end`, leaving at `out`, to the join
/// of a depot another of its lines built, arriving at `into` (towards the
/// depot): one edge whose tangents follow both, so a new line shares the
/// depot. Both its ends are nodes laid already.
pub fn depot_link(end: P, out: f64, join: P, into: f64, year: i32) -> Option<TrackBuild> {
    let len = end.flat_distance(join);
    let tangent = |h: f64| {
        let (ux, uy) = unit(h);
        mm_tangent(ux * len, uy * len, join.z - end.z)
    };
    let vertices = vec![
        Vertex {
            pos: end.pos(),
            resolve: Resolve::Node(Network::Track),
        },
        Vertex {
            pos: join.pos(),
            resolve: Resolve::Node(Network::Track),
        },
    ];
    let links = vec![Link {
        from: 0,
        to: 1,
        tangent0: tangent(out),
        tangent1: tangent(into),
        structure: Structure::Ground,
        kind: None,
        decorations: BoundedVec::default(),
        locked: false,
        owned: true,
        lanes: BoundedVec::default(),
        precedence: None,
        position0: None,
        position1: None,
        kept: BoundedVec::default(),
    }];
    Some(TrackBuild {
        track: res(track_template(year)),
        style: None,
        catenary: false,
        polyline: Polyline::new(
            BoundedVec::new(vertices).ok()?,
            BoundedVec::new(links).ok()?,
            BoundedVec::default(),
        )
        .ok()?,
        crossing_type: None,
    })
}
/// A short track from one existing node to another, straight: a depot's
/// track to the station's end.
pub fn link(from: P, to: P, year: i32) -> Option<TrackBuild> {
    let t = mm_tangent(to.x - from.x, to.y - from.y, to.z - from.z);
    let vertices = vec![
        Vertex {
            pos: from.pos(),
            resolve: Resolve::Node(tpf3mp_proto::action::Network::Track),
        },
        Vertex {
            pos: to.pos(),
            resolve: Resolve::Node(tpf3mp_proto::action::Network::Track),
        },
    ];
    let links = vec![Link {
        from: 0,
        to: 1,
        tangent0: t,
        tangent1: t,
        structure: Structure::Ground,
        kind: None,
        decorations: BoundedVec::default(),
        locked: false,
        owned: true,
        lanes: BoundedVec::default(),
        precedence: None,
        position0: None,
        position1: None,
        kept: BoundedVec::default(),
    }];
    Some(TrackBuild {
        track: res(track_template(year)),
        style: None,
        catenary: false,
        polyline: Polyline::new(
            BoundedVec::new(vertices).ok()?,
            BoundedVec::new(links).ok()?,
            BoundedVec::default(),
        )
        .ok()?,
        crossing_type: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passenger_stations_depot_is_tried_beside_its_line_first_a_cargo_stations_beyond_its_end() {
        // Run 59: all fourteen places beyond a passenger line's two
        // stations' outer ends, which faced into their towns, were refused.
        let other = p(5_000.0, 0.0);
        let passengers = Station::for_passengers(p(0.0, 0.0), 0.0);
        let (line, outer) = passengers.ends_toward(other);
        for (k, spot) in DEPOT_LINE_PLACES.iter().enumerate() {
            assert_eq!(depot_spot(&passengers, other, k), Some((line, *spot)));
            // Off the line, never along it.
            assert!(spot.1.abs() >= std::f64::consts::FRAC_PI_6 - 1e-9);
        }
        let n = DEPOT_LINE_PLACES.len();
        for (k, spot) in DEPOT_PLACES.iter().enumerate() {
            assert_eq!(depot_spot(&passengers, other, n + k), Some((outer, *spot)));
        }
        assert_eq!(depot_spot(&passengers, other, DEPOT_TRIES), None);
        // A cargo station's beyond its outer end first, by its industry.
        let cargo = Station::new(p(0.0, 0.0), 0.0);
        let (line, outer) = cargo.ends_toward(other);
        assert_eq!(depot_spot(&cargo, other, 0), Some((outer, DEPOT_PLACES[0])));
        assert_eq!(
            depot_spot(&cargo, other, DEPOT_PLACES.len()),
            Some((line, DEPOT_LINE_PLACES[0]))
        );
        // Beside the line: its join off the run out, towards the other town.
        let ((end, out), spot) = depot_spot(&passengers, other, 0).unwrap();
        let (join, _, _) = depot_turned(end, out, spot, 1925, 1, "D").unwrap();
        assert!(join.flat_distance(other) < passengers.origin.flat_distance(other));
        assert!(join.y.abs() > 20.0, "{join:?}");
    }

    #[test]
    fn a_depot_turned_aside_joins_on_the_arc_and_runs_in_at_its_turn() {
        let end = P {
            x: 100.0,
            y: 0.0,
            z: 10.0,
        };
        // Straight out first: its join 30 m beyond the end, in line.
        let (join, into, _) = depot_place(end, 0.0, 0, 1925, 1, "D").unwrap();
        assert!((join.x - 130.0).abs() < 1e-9 && join.y.abs() < 1e-9);
        assert!(into.abs() < 1e-12);
        // Turned 30 degrees: its join 100 m along the chord, 15 degrees off
        // the line; its track runs in at 30.
        let (join, into, build) = depot_place(end, 0.0, 3, 1925, 1, "D").unwrap();
        let half = std::f64::consts::FRAC_PI_6 / 2.0;
        assert!((join.x - (100.0 + 100.0 * half.cos())).abs() < 1e-6);
        assert!((join.y - 100.0 * half.sin()).abs() < 1e-6);
        assert!((into - std::f64::consts::FRAC_PI_6).abs() < 1e-12);
        // The arc's radius over the line's least.
        assert!(100.0 / (2.0 * half.sin()) > MIN_RADIUS);
        // The depot faces along its turn: its own +y axis (-sin, cos) of
        // its basis is the heading it runs in at.
        let [cos, sin, ..] = build.transform.basis;
        let (ux, uy) = (-f64::from(sin) / 1e6, f64::from(cos) / 1e6);
        assert!((ux - into.cos()).abs() < 1e-5 && (uy - into.sin()).abs() < 1e-5);
        assert!(depot_place(end, 0.0, DEPOT_PLACES.len(), 1925, 1, "D").is_none());
        // Its track to the station: one edge from the end's heading to the
        // depot's.
        let link = depot_link(end, 0.0, join, into, 1925).unwrap();
        assert_eq!(link.polyline.links.len(), 1);
    }
    fn p(x: f64, y: f64) -> P {
        P { x, y, z: 10.0 }
    }

    #[test]
    fn missing_tile_data_cannot_leave_flat_buildable_ground() {
        let mut map = Land::around(p(0.0, 0.0), p(2300.0, 6800.0));
        let answer = AiLand {
            heights: Default::default(),
            flags: Default::default(),
        };
        map.put(0, &answer);
        assert_eq!(map.next_tile().unwrap().0, 0);
    }

    #[test]
    fn fewer_land_questions_cover_the_same_corridor() {
        let map = Land::around(p(0.0, 0.0), p(2300.0, 6800.0));
        // Retain every 40 m sample and the existing search bounds.
        assert_eq!((map.w, map.h), (96, 208));
        assert_eq!(map.read.len(), 38);
        // Each mixed-size layout covers every cell exactly once,
        // including maps too narrow for one large block.
        for wide in 1..=7 {
            for high in 1..=7 {
                let (w, h) = (wide * 16, high * 16);
                let mut hits = vec![0; w * h];
                for (x, y, size) in tiles(w, h) {
                    let t = usize::from(size);
                    assert!(t * t <= tpf3mp_bridge::ai::MAX_AI_LAND);
                    assert!(x + t <= w && y + t <= h);
                    for row in y..y + t {
                        for i in x..x + t {
                            hits[row * w + i] += 1;
                        }
                    }
                }
                assert!(hits.iter().all(|n| *n == 1));
            }
        }
        let mut map = map;
        while let Some((n, at, size)) = map.next_tile() {
            let t = usize::from(size);
            let p = P::of(at);
            let (x, y) = map.cell(p.x, p.y).unwrap();
            let heights = (0..t * t)
                .map(|k| i32::try_from((y + k / t) * map.w + x + k % t).unwrap())
                .collect();
            let answer = AiLand {
                heights: tpf3mp_proto::BoundedVec::new(heights).unwrap(),
                flags: tpf3mp_proto::BoundedVec::new(vec![land::WATER; t * t]).unwrap(),
            };
            assert!(map.put(n, &answer));
        }
        for (i, z) in map.z.iter().enumerate() {
            assert_eq!(*z, f64::from(u32::try_from(i).unwrap()) / 100.0);
            assert_eq!(map.flags[i], land::WATER);
        }
    }

    /// Flat land at 10 m with town houses wherever `houses` says, and
    /// another construction wherever `other` says.
    fn town(
        a: P,
        b: P,
        houses: impl Fn(f64, f64) -> bool,
        other: impl Fn(f64, f64) -> bool,
    ) -> Land {
        let mut land = flat(a, b, |_, _| false);
        for j in 0..land.h {
            for i in 0..land.w {
                let (x, y) = land.centre(i, j);
                if other(x, y) {
                    land.flags[j * land.w + i] = land::BUILT;
                } else if houses(x, y) {
                    land.flags[j * land.w + i] = land::BUILT | land::HOUSE;
                }
            }
        }
        land
    }

    /// Streets through `land` on a grid of every third cell where `on`
    /// says, over what stands there.
    fn streets(land: &mut Land, on: impl Fn(f64, f64) -> bool) {
        for j in 0..land.h {
            for i in 0..land.w {
                let (x, y) = land.centre(i, j);
                if on(x, y) && (i % 3 == 0 || j % 3 == 0) {
                    land.flags[j * land.w + i] |= land::STREET;
                }
            }
        }
    }

    #[test]
    fn a_passenger_station_stands_among_a_towns_houses_reaching_the_most() {
        // A town of houses 400 m round its middle at the origin, its
        // streets 120 m apart, the other town 5 km east: the AI's stations
        // stood at its edge on free ground, reaching 4 and 5 people
        // (2026-10-31).
        let (centre, other) = (p(0.0, 0.0), p(5_000.0, 0.0));
        let in_town = |x: f64, y: f64| x.hypot(y) <= 400.0;
        let mut land = town(centre, other, in_town, |_, _| false);
        streets(&mut land, in_town);
        let rings = [60.0, 120.0, 180.0, 260.0, 340.0, 420.0, 500.0, 600.0];
        let sites = sites(&land, centre, other, &rings, true);
        let best = sites.first().expect("a place");
        let reached = land.people(best);
        assert!(reached >= PEOPLE_LEAST, "{reached}");
        // Those reaching the most first; a place out of town reaches fewer.
        let edge = sites
            .iter()
            .find(|s| s.origin.flat_distance(centre) >= 600.0)
            .expect("a place out of town");
        assert!(land.people(edge) < reached);
        for w in sites.windows(2) {
            assert!(land.people(&w[0]) >= land.people(&w[1]));
        }
        // A cargo station keeps off the houses.
        assert!(sites_free_of_houses(&land, centre, other));
    }

    fn sites_free_of_houses(land: &Land, centre: P, other: P) -> bool {
        sites(land, centre, other, &[60.0, 120.0, 180.0], false).is_empty()
    }

    #[test]
    fn a_passenger_station_never_stands_on_anything_built_but_houses() {
        // Houses all round, an industry's ground through the middle 200 m
        // east and west: no place over it.
        let (centre, other) = (p(0.0, 0.0), p(5_000.0, 0.0));
        let land = town(
            centre,
            other,
            |x, y| x.hypot(y) <= 600.0,
            |_, y| y.abs() <= 120.0,
        );
        for s in sites(&land, centre, other, &[60.0, 120.0, 180.0, 260.0], true) {
            for (x, y) in s.footprint() {
                assert!(y.abs() > 100.0, "over the industry at {x},{y}");
            }
        }
    }

    #[test]
    fn a_stations_people_are_walked_to_along_the_streets_from_its_front() {
        // Run 57: Wolverton's station, 32 houses within 300 m but its own
        // street 159 m long to the town's, reached none in the game's
        // catchment, counted along the streets from its entrance.
        let (centre, other) = (p(0.0, 0.0), p(5_000.0, 0.0));
        // Heading east: its building, on its own -x side, to the north.
        let station = Station::for_passengers(centre, 0.0);
        assert!(station.across(p(0.0, 50.0)).0 < FRONT_X[0]);
        let houses = town(centre, other, |_, _| true, |_, _| false);
        let street_at = |y: f64| {
            let mut land = houses.clone();
            for i in 0..land.w {
                let (x, _) = land.centre(i, 0);
                let (i, j) = land.cell(x, y).unwrap();
                land.flags[j * land.w + i] |= land::STREET;
            }
            land
        };
        // Houses all round and no street: no one.
        assert_eq!(houses.people(&station), 0);
        // A street along its front 60 m off: the houses by it its walk
        // reaches, some cells either way, three rows wide at most.
        let near = street_at(60.0);
        let n = near.people(&station);
        assert!(n >= PEOPLE_LEAST, "{n}");
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let most = 3 * (2.0 * WALK / STEP) as usize;
        assert!(n <= most, "{n} of at most {most}");
        // The same street beyond its walk, or behind its track, which its
        // own street does not cross: no one.
        assert_eq!(street_at(200.0).people(&station), 0);
        assert_eq!(street_at(-60.0).people(&station), 0);
        // Further off, less of the walk left for the town's street: fewer.
        assert!(street_at(140.0).people(&station) < n);
        // Its own ground not counted: on a street beside it, a station on
        // bare land reaches no one.
        let mut bare = flat(centre, other, |_, _| false);
        for i in 0..bare.w {
            let (x, _) = bare.centre(i, 0);
            let (i, j) = bare.cell(x, 60.0).unwrap();
            bare.flags[j * bare.w + i] = land::STREET;
        }
        assert_eq!(bare.people(&station), 0);
    }

    /// Run 57's two stations and the land read round them
    /// (`testdata/run57_stations.txt`).
    fn run57() -> Vec<(Station, Land)> {
        const DIGITS: &str = "0123456789abcdefghijklmnopqrstuv";
        include_str!("testdata/run57_stations.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .map(|l| {
                let f: Vec<&str> = l.split_whitespace().collect();
                let n = |k: usize| f[k].parse::<f64>().unwrap();
                let flags: Vec<u8> = f[7]
                    .chars()
                    .map(|c| u8::try_from(DIGITS.find(c).unwrap()).unwrap())
                    .collect();
                let land = Land {
                    x0: n(5),
                    y0: n(6),
                    w: 24,
                    h: 24,
                    z: vec![0.0; flags.len()],
                    flags,
                    read: vec![true],
                };
                // Its own x axis is its heading turned a quarter clockwise.
                let (xx, xy) = (n(3), n(4));
                let origin = P {
                    x: n(1),
                    y: n(2),
                    z: 0.0,
                };
                (Station::for_passengers(origin, xx.atan2(-xy)), land)
            })
            .collect()
    }

    #[test]
    fn run_57s_stations_reach_people_as_the_game_counted_them() {
        let stations = run57();
        assert_eq!(stations.len(), 2);
        // Dinnington's front 30 m from its track, as the AI built it.
        let (dinnington, land) = &stations[0];
        let (a, _) = dinnington.front(FRONT_X[0], land);
        assert!((dinnington.across(a).0 - FRONT_X[0]).abs() < 1e-6);
        // The game counted 24 buildings in Dinnington's catchment, none in
        // Wolverton's.
        let reached: Vec<usize> = stations.iter().map(|(s, l)| l.people(s)).collect();
        assert!(reached[0] >= PEOPLE_LEAST, "{reached:?}");
        assert!(reached[1] < PEOPLE_LEAST, "{reached:?}");
    }

    /// Run 58's four large towns, each with the land read round it
    /// (`testdata/run58_towns.txt`): name, centre and land.
    fn run58() -> Vec<(String, P, Land)> {
        const DIGITS: &str = "0123456789abcdefghijklmnopqrstuv";
        include_str!("testdata/run58_towns.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && l.contains('|'))
            .map(|l| {
                let f: Vec<&str> = l.split('|').collect();
                let n = |k: usize| f[k].parse::<f64>().unwrap();
                let flags: Vec<u8> = f[6]
                    .chars()
                    .map(|c| u8::try_from(DIGITS.find(c).unwrap()).unwrap())
                    .collect();
                assert_eq!(flags.len(), 48 * 48);
                let land = Land {
                    x0: n(4),
                    y0: n(5),
                    w: 48,
                    h: 48,
                    z: vec![0.0; flags.len()],
                    flags,
                    read: vec![true; 9],
                };
                let centre = P {
                    x: n(2),
                    y: n(3),
                    z: 0.0,
                };
                (f[0].to_owned(), centre, land)
            })
            .collect()
    }

    #[test]
    fn run_58s_large_towns_each_find_station_places_reaching_people_however_the_grid_falls() {
        // Run 58 gave up on its two lines, finding no station place
        // reaching people enough: 16 bearings on 8 rings found 0 to 3 such a
        // town, and none at Basingstoke towards Dinnington.
        let towns = run58();
        assert_eq!(towns.len(), 4);
        let rings: Vec<f64> = (0..)
            .map(|k| 60.0 + PASSENGER_RING_STEP * f64::from(k))
            .take_while(|r| *r <= 600.0)
            .collect();
        let mut pairs = 0;
        for (name, centre, land) in &towns {
            for (other, to, _) in &towns {
                if !(3_000.0..=10_000.0).contains(&centre.flat_distance(*to)) {
                    continue;
                }
                pairs += 1;
                // The town's centre half a cell off, as a line's own grid
                // falls on it.
                for (dx, dy) in [(0.0, 0.0), (20.0, 0.0), (0.0, 20.0), (20.0, 20.0)] {
                    let at = P {
                        x: centre.x + dx,
                        y: centre.y + dy,
                        z: 0.0,
                    };
                    let found = sites(land, at, *to, &rings, true);
                    let best = found.first().map_or(0, |s| land.people(s));
                    assert!(
                        best >= PEOPLE_LEAST,
                        "{name} towards {other}, {dx},{dy} off: {best}"
                    );
                }
            }
        }
        // Dinnington and Wolverton, Hunstanton and Wolverton, Hunstanton
        // and Basingstoke, Dinnington and Basingstoke, each way.
        assert_eq!(pairs, 8);
    }

    #[test]
    fn a_passenger_station_has_no_street_within_its_first_run_out() {
        // A town of houses 400 m round, streets every 100 m through it: run
        // 53's stations among them found no heights for their track. Its
        // place leaves a clear run out towards the other town.
        let (centre, other) = (p(0.0, 0.0), p(5_000.0, 0.0));
        let street = |x: f64, y: f64| {
            (x.hypot(y) <= 400.0) && ((x.rem_euclid(100.0) < 20.0) || (y.rem_euclid(100.0) < 20.0))
        };
        let mut land = town(centre, other, |x, y| x.hypot(y) <= 400.0, |_, _| false);
        for j in 0..land.h {
            for i in 0..land.w {
                let (x, y) = land.centre(i, j);
                if street(x, y) {
                    land.flags[j * land.w + i] = land::STREET;
                }
            }
        }
        let rings = [60.0, 120.0, 180.0, 260.0, 340.0, 420.0, 500.0, 600.0];
        let found = sites(&land, centre, other, &rings, true);
        let best = found.first().expect("a place");
        let ((end, out), _) = best.ends_toward(other);
        let (ux, uy) = unit(out);
        let mut d = STEP;
        while d <= EXIT_CLEAR {
            assert!(
                !street(end.x + ux * d, end.y + uy * d),
                "a street {d} m out"
            );
            d += STEP;
        }
        assert!(land.people(best) >= PEOPLE_LEAST, "{}", land.people(best));
    }
    #[test]
    fn track_crosses_town_houses_at_their_price_and_nothing_else_built() {
        let (a, b) = (p(0.0, 0.0), p(4_000.0, 0.0));
        let prices = Prices::default();
        let open = flat(a, b, |_, _| false);
        let houses = town(a, b, |_, _| true, |_, _| false);
        let built = flat(a, b, |_, _| true);
        let step = ((100.0, 0.0), (140.0, 0.0));
        let free = step_cost(&open, &prices, step.0, step.1).unwrap();
        let through = step_cost(&houses, &prices, step.0, step.1).unwrap();
        assert!(
            (through - free - 40.0 * HOUSE_PER_M).abs() < 1.0,
            "{free} {through}"
        );
        assert!(step_cost(&built, &prices, step.0, step.1).is_none());
    }
    /// Flat land at 10 m, read whole, with `blocked` cells built on.
    fn flat(a: P, b: P, blocked: impl Fn(f64, f64) -> bool) -> Land {
        let mut land = Land::around(a, b);
        for j in 0..land.h {
            for i in 0..land.w {
                let (x, y) = land.centre(i, j);
                land.z[j * land.w + i] = 10.0;
                if blocked(x, y) {
                    land.flags[j * land.w + i] = land::BUILT;
                }
            }
        }
        land.read.iter_mut().for_each(|r| *r = true);
        land
    }

    #[test]
    fn a_long_line_over_rough_land_is_found_by_a_keener_search() {
        // Hills and hollows 40 m high and deep every few hundred metres,
        // 11 km across: the cheapest way opens more states than a search
        // may.
        let (a, b) = (p(0.0, 0.0), p(11_000.0, 2_000.0));
        let mut land = Land::around(a, b);
        for j in 0..land.h {
            for i in 0..land.w {
                let (x, y) = land.centre(i, j);
                land.z[j * land.w + i] = 40.0 * (x / 260.0).sin() * (y / 310.0).cos();
            }
        }
        land.read.iter_mut().for_each(|r| *r = true);
        let prices = Prices::default();
        let exact = route_keen(&land, &prices, a, 0.0, b, 0.0, 1.0, SEARCH_MOST);
        assert!(
            exact.is_none(),
            "the cheapest way, within the search's most"
        );
        let found = route(&land, &prices, a, 0.0, b, 0.0).expect("a way all the same");
        let (first, last) = (found[0], found[found.len() - 1]);
        assert!((first.0 - a.x).hypot(first.1 - a.y) <= 2.0 * LEAD);
        assert!((last.0 - b.x).hypot(last.1 - b.y) <= 2.0 * LEAD);
        // A short line is searched once, as before: the cheapest.
        let near = p(2_000.0, 500.0);
        assert_eq!(
            route(&land, &prices, a, 0.0, near, 0.0),
            route_keen(&land, &prices, a, 0.0, near, 0.0, 1.0, SEARCH_MOST)
        );
    }

    #[test]
    fn a_long_station_lies_as_the_station_tool_lays_one() {
        // Six modules: -2..3, the tool's fourth length (240 m).
        let (target, other) = (p(0.0, 0.0), p(2_000.0, 0.0));
        let land = flat(target, other, |_, _| false);
        let long = sites_of(&land, target, other, &[200.0], false, 6);
        assert!(!long.is_empty());
        for s in &long {
            assert_eq!((s.first, s.last), (-2, 3));
            let build = s.build(1923, 7, "Freight").unwrap();
            assert!(
                build
                    .params
                    .iter()
                    .any(|p| p.key.as_str() == "length" && p.value == ParamValue::Int(4))
            );
            let tracks = build
                .params
                .iter()
                .filter(|p| {
                    p.key.as_str().starts_with("modules[84") && p.key.as_str().ends_with(".name")
                })
                .count();
            assert_eq!(tracks, 6);
        }
        // The short one, as before.
        for s in sites(&land, target, other, &[200.0], false) {
            assert_eq!((s.first, s.last), (-1, 1));
        }
    }

    #[test]
    fn a_stations_track_ends_where_the_fixtures_do() {
        // The fixture's cargo station: modules -3..4, its ends at local
        // (10, -140) and (10, 180).
        let s = Station {
            origin: p(0.0, 0.0),
            heading: std::f64::consts::FRAC_PI_2,
            first: -3,
            last: 4,
            passengers: false,
        };
        let (inner, outer) = (s.inner(), s.outer());
        assert!(
            (inner.x - 10.0).abs() < 1e-9 && (inner.y - 180.0).abs() < 1e-9,
            "{inner:?}"
        );
        assert!(
            (outer.x - 10.0).abs() < 1e-9 && (outer.y + 140.0).abs() < 1e-9,
            "{outer:?}"
        );
        // Heading east: +y local is +x world, +x local is -y world.
        let e = Station { heading: 0.0, ..s };
        let inner = e.inner();
        assert!(
            (inner.x - 180.0).abs() < 1e-9 && (inner.y + 10.0).abs() < 1e-9,
            "{inner:?}"
        );
        let build = e.build(1923, 7, "Freight").unwrap();
        assert_eq!(build.transform.basis[..2], [0, -1_000_000]);
        let names: Vec<&str> = build.params.iter().map(|p| p.key.as_str()).collect();
        assert!(
            names.contains(&"modules[8401970].name") && names.contains(&"modules[8402040].name")
        );
        assert!(names.contains(&"modules[6399970].name"));
        assert!(
            build
                .params
                .iter()
                .any(|p| p.key.as_str() == "length" && p.value == ParamValue::Int(5))
        );
    }

    #[test]
    fn a_depot_joins_in_line_beyond_the_outer_end() {
        let s = Station::new(p(0.0, 0.0), 0.0);
        let (_, (end, out)) = s.ends_toward(p(1_000.0, 0.0));
        assert!(
            (end.x - s.outer().x).abs() < 1e-9,
            "the outer end is the depot's"
        );
        let (join, build) = depot(end, out, 1923, 3, "Depot").unwrap();
        let outer = s.outer();
        assert!((join.x - (outer.x - DEPOT_GAP)).abs() < 1e-9 && (join.y - outer.y).abs() < 1e-9);
        // Its own join, at DEPOT_JOIN on its axes, lands on `join`.
        let o = P::of(build.transform.origin);
        let (cos, sin) = (
            f64::from(build.transform.basis[0]) / 1e6,
            f64::from(build.transform.basis[1]) / 1e6,
        );
        let (jx, jy) = DEPOT_JOIN;
        let x = o.x + jx * cos - jy * sin;
        let y = o.y + jx * sin + jy * cos;
        assert!(
            (x - join.x).abs() < 0.01 && (y - join.y).abs() < 0.01,
            "{x} {y} {join:?}"
        );
    }

    const PRICES: Prices = Prices {
        scale: 1.0,
        trestle: false,
    };

    /// Sets the ground under every cell `f` names to the height it gives.
    fn shape(land: &mut Land, f: impl Fn(f64, f64) -> Option<f64>) {
        for j in 0..land.h {
            for i in 0..land.w {
                let (x, y) = land.centre(i, j);
                if let Some(z) = f(x, y) {
                    land.z[j * land.w + i] = z;
                }
            }
        }
    }

    /// Marks every cell `f` names with `flag`.
    fn mark(land: &mut Land, flag: u8, f: impl Fn(f64, f64) -> bool) {
        for j in 0..land.h {
            for i in 0..land.w {
                let (x, y) = land.centre(i, j);
                if f(x, y) {
                    land.flags[j * land.w + i] |= flag;
                }
            }
        }
    }

    fn grades_hold(nodes: &[Node]) {
        for w in nodes.windows(2) {
            let d = w[0].at.flat_distance(w[1].at);
            let grade = (w[1].at.z - w[0].at.z).abs() / d;
            assert!(
                grade <= MAX_GRADE + LEVEL / d + 1e-6,
                "grade {grade} over {d} m"
            );
        }
    }

    #[test]
    fn a_route_goes_round_built_land_and_keeps_its_curves_wide() {
        let (a, b) = (p(0.0, 0.0), p(3_000.0, 0.0));
        // A town in the way, 600 m across, astride the straight line.
        let land = flat(a, b, |x, y| (x - 1_500.0).hypot(y) < 300.0);
        let cells = route(&land, &PRICES, a, 0.0, b, 0.0).expect("a route");
        assert!(
            cells.iter().all(|(x, y)| (x - 1_500.0).hypot(*y) >= 300.0),
            "{cells:?}"
        );
        let nodes = track(&land, &PRICES, a, 0.0, b, 0.0, &cells).expect("heights");
        assert_eq!(nodes.first().unwrap().at, a);
        assert_eq!(nodes.last().unwrap().at, b);
        assert!(tightest(&nodes) >= 150.0, "{}", tightest(&nodes));
        for w in nodes.windows(2) {
            let d = w[0].at.flat_distance(w[1].at);
            assert!((50.0..=160.0).contains(&d), "edge {d}");
        }
        // On flat land it keeps to the ground, priced as plain track.
        assert!(nodes.iter().all(|n| n.kind == Kind::Ground));
        assert!(nodes.iter().all(|n| (n.at.z - 10.0).abs() < 1e-6));
        let length: f64 = nodes
            .windows(2)
            .map(|w| w[0].at.flat_distance(w[1].at))
            .sum();
        assert!((cost(&nodes) - costs::TRACK * length).abs() < 1.0);
    }

    #[test]
    fn a_line_climbs_within_its_grade_and_bridges_a_valley() {
        let (a, b) = (
            p(0.0, 0.0),
            P {
                x: 2_000.0,
                y: 0.0,
                z: 10.0,
            },
        );
        let mut land = flat(a, b, |_, _| false);
        // A valley 30 m deep, 400 m wide, across the line.
        shape(&mut land, |x, _| {
            ((x - 1_000.0).abs() < 200.0).then_some(-20.0)
        });
        let cells = route(&land, &PRICES, a, 0.0, b, 0.0).expect("a route");
        let nodes = track(&land, &PRICES, a, 0.0, b, 0.0, &cells).expect("heights");
        grades_hold(&nodes);
        assert!(
            nodes.iter().any(|n| n.kind == Kind::Bridge),
            "a bridge over the valley"
        );
        // Cheaper than an embankment across it, and every bridge high.
        let fill = 400.0 * PRICES.ground(30.0);
        assert!(cost(&nodes) < fill, "{} >= {fill}", cost(&nodes));
        for w in nodes.windows(2) {
            if w[0].kind == Kind::Bridge {
                let mid = (w[0].at.z + w[1].at.z) / 2.0;
                let x = (w[0].at.x + w[1].at.x) / 2.0;
                assert!(mid - land.height(x, 0.0) >= 2.0, "a bridge at {x}");
            }
        }
    }

    #[test]
    fn a_ridge_is_tunnelled_where_a_cutting_would_cost_more() {
        let (a, b) = (p(0.0, 0.0), p(3_000.0, 0.0));
        let mut land = flat(a, b, |_, _| false);
        // A ridge 60 m high and 600 m wide, from edge to edge of the land.
        shape(&mut land, |x, _| {
            let d = (x - 1_500.0).abs();
            (d < 300.0).then(|| 10.0 + 60.0 * (1.0 - d / 300.0))
        });
        let cells = route(&land, &PRICES, a, 0.0, b, 0.0).expect("a route");
        let nodes = track(&land, &PRICES, a, 0.0, b, 0.0, &cells).expect("heights");
        grades_hold(&nodes);
        assert!(
            nodes.iter().any(|n| n.kind == Kind::Tunnel),
            "a tunnel through the ridge"
        );
        for w in nodes.windows(2) {
            if w[0].kind == Kind::Tunnel {
                let x = (w[0].at.x + w[1].at.x) / 2.0;
                let mid = (w[0].at.z + w[1].at.z) / 2.0;
                assert!(land.height(x, 0.0) - mid >= costs::TUNNEL_LEAST - LEVEL);
            }
        }
    }

    #[test]
    fn a_pond_is_gone_round_but_a_river_bridged() {
        let (a, b) = (p(0.0, 0.0), p(3_000.0, 0.0));
        // A pond 200 m across on the straight line: round it is cheaper.
        let mut pond = flat(a, b, |_, _| false);
        mark(&mut pond, land::WATER, |x, y| {
            (x - 1_500.0).hypot(y) < 100.0
        });
        let cells = route(&pond, &PRICES, a, 0.0, b, 0.0).expect("a route");
        assert!(
            cells
                .iter()
                .all(|(x, y)| pond.flags_at(*x, *y).unwrap() & land::WATER == 0),
            "{cells:?}"
        );
        // A river from edge to edge, its bed 4 m down: bridged, as short a
        // bridge as it can be.
        let mut river = flat(a, b, |_, _| false);
        mark(&mut river, land::WATER, |x, _| (x - 1_500.0).abs() < 60.0);
        shape(&mut river, |x, _| {
            ((x - 1_500.0).abs() < 60.0).then_some(6.0)
        });
        let cells = route(&river, &PRICES, a, 0.0, b, 0.0).expect("a route");
        let nodes = track(&river, &PRICES, a, 0.0, b, 0.0, &cells).expect("heights");
        grades_hold(&nodes);
        for w in nodes.windows(2) {
            let wet = samples(&river, w[0].at, w[1].at).iter().any(|s| s.wet);
            if wet {
                assert_eq!(w[0].kind, Kind::Bridge, "over the river at {:?}", w[0].at);
            }
        }
        let bridged = nodes.iter().filter(|n| n.kind == Kind::Bridge).count();
        assert!((1..=3).contains(&bridged), "{bridged} bridge edges");
    }

    /// A street from (x, -400) to (x, 400) at height `z`, turned `turn`
    /// radians about its middle.
    fn street(x: f64, z: f64, turn: f64) -> AiStreet {
        let (s, c) = turn.sin_cos();
        let at = |d: f64| {
            P {
                x: x - d * s,
                y: d * c,
                z,
            }
            .pos()
        };
        AiStreet {
            a: at(-400.0),
            b: at(400.0),
            mid: at(0.0),
            template: Text::lossy("street/country_old_small.lua"),
            length: 800,
            owned: false,
            objects: 0,
            structure: false,
            company_junction: false,
        }
    }

    #[test]
    fn a_level_crossing_splits_the_street_at_its_height() {
        let (a, b) = (p(0.0, 0.0), p(2_000.0, 0.0));
        let mut land = flat(a, b, |_, _| false);
        mark(&mut land, land::STREET, |x, _| (x - 1_000.0).abs() < 30.0);
        let cells = route(&land, &PRICES, a, 0.0, b, 0.0).expect("a route");
        // The route's street cells, bunched, for the game to name.
        let runs = street_runs(&land, &cells);
        assert_eq!(runs.len(), 1, "{runs:?}");
        assert!((runs[0].0.x - 1_000.0).abs() < 60.0);
        let crossing_street = street(1_000.0, 11.0, 0.0);
        let nodes = align(&land, a, 0.0, b, 0.0, &cells);
        let (crossed, holds) = cross(&nodes, std::slice::from_ref(&crossing_street));
        // A node added, or one near the street moved onto it.
        assert!((nodes.len()..=nodes.len() + 1).contains(&crossed.len()));
        let k = crossed.iter().position(|n| n.crossing.is_some()).unwrap();
        assert!((crossed[k].at.x - 1_000.0).abs() < 0.5 && crossed[k].at.y.abs() < 40.0);
        assert_eq!(holds[k], Hold::Street(11.0));
        let planned = profile(&land, &PRICES, &crossed, &holds).expect("heights");
        grades_hold(&planned);
        // At the street's height, on the ground either side, priced with
        // its crossing.
        assert!((planned[k].at.z - 11.0).abs() < 1e-9);
        assert!(planned[k].crossing.is_some());
        assert_eq!(planned[k - 1].kind, Kind::Ground);
        assert_eq!(planned[k].kind, Kind::Ground);
        assert!(
            cost(&planned) > cost(&profile(&land, &PRICES, &nodes, &ends_held(&nodes)).unwrap())
        );
        // Its vertex splits the street, inside a piece, never at its ends.
        let built = pieces(&planned, 1923, &PRICES);
        let split = built
            .iter()
            .flat_map(|p| {
                p.build
                    .polyline
                    .vertices
                    .iter()
                    .enumerate()
                    .map(move |(i, v)| (p, i, v))
            })
            .find(|(_, _, v)| matches!(v.resolve, Resolve::Split(_)))
            .expect("a split vertex");
        let (piece, i, vertex) = split;
        assert!(i > 0 && i + 1 < piece.build.polyline.vertices.len());
        assert_eq!(
            vertex.resolve,
            Resolve::Split(EdgeRef {
                network: Network::Street,
                ends: EdgeEnds {
                    a: crossing_street.a,
                    b: crossing_street.b,
                },
            })
        );
        // The pieces still chain.
        for w in built.windows(2) {
            assert_eq!(w[0].last, w[1].first);
        }
    }

    #[test]
    fn where_no_level_crossing_may_be_laid_the_line_goes_over_or_under() {
        let (a, b) = (p(0.0, 0.0), p(2_000.0, 0.0));
        let land = flat(a, b, |_, _| false);
        let cells = route(&land, &PRICES, a, 0.0, b, 0.0).expect("a route");
        let nodes = align(&land, a, 0.0, b, 0.0, &cells);
        let narrow = street(1_000.0, 10.0, 70f64.to_radians());
        let mut stops = street(1_000.0, 10.0, 0.0);
        stops.objects = 1;
        let mut owned = street(1_000.0, 10.0, 0.0);
        owned.owned = true;
        let mut junction = street(1_000.0, 10.0, 0.0);
        junction.company_junction = true;
        // Ending by the line.
        let mut short = street(1_000.0, 10.0, 0.0);
        short.a = P {
            x: 1_000.0,
            y: 15.0,
            z: 10.0,
        }
        .pos();
        short.mid = P {
            x: 1_000.0,
            y: 207.5,
            z: 10.0,
        }
        .pos();
        // Up a steep hill.
        let mut hill = street(1_000.0, 10.0, 0.0);
        hill.a.z = -30_000;
        hill.b.z = 50_000;
        hill.mid.z = 10_000;
        for (what, s) in [
            ("20° off the line", narrow),
            ("stops on it", stops),
            ("a company's", owned),
            ("by a company's junction", junction),
            ("ending by the line", short),
            ("steep", hill),
        ] {
            let (crossed, holds) = cross(&nodes, &[s]);
            assert!(crossed.iter().all(|n| n.crossing.is_none()), "{what}");
            let k = holds
                .iter()
                .position(|h| matches!(h, Hold::Clear(_)))
                .unwrap_or_else(|| panic!("{what}: met"));
            let Hold::Clear(z) = holds[k] else {
                unreachable!()
            };
            let planned = profile(&land, &PRICES, &crossed, &holds).expect(what);
            let over = planned[k].at.z >= z + OVER - 1e-9;
            let under = planned[k].at.z <= z - UNDER + 1e-9;
            assert!(over || under, "{what}: {} by {z}", planned[k].at.z);
            let kind = if over { Kind::Bridge } else { Kind::Tunnel };
            assert_eq!(planned[k - 1].kind, kind, "{what}");
            assert_eq!(planned[k].kind, kind, "{what}");
        }
        // A street on a bridge is not met; one named twice, once.
        let mut high = street(1_000.0, 10.0, 0.0);
        high.structure = true;
        let (crossed, holds) = cross(&nodes, &[high]);
        assert_eq!(crossed.len(), nodes.len());
        assert!(holds.iter().all(|h| matches!(h, Hold::Free | Hold::At(_))));
        let twice = street(1_000.0, 10.0, 0.0);
        let (_, holds) = cross(&nodes, &[twice.clone(), twice]);
        assert_eq!(
            holds
                .iter()
                .filter(|h| matches!(h, Hold::Street(_)))
                .count(),
            1
        );
    }

    #[test]
    fn a_street_met_by_a_node_takes_its_place() {
        let (a, b) = (p(0.0, 0.0), p(2_000.0, 0.0));
        let land = flat(a, b, |_, _| false);
        let cells = route(&land, &PRICES, a, 0.0, b, 0.0).expect("a route");
        let nodes = align(&land, a, 0.0, b, 0.0, &cells);
        // A street 5 m past an inner node.
        let k = nodes.len() / 2;
        let x = nodes[k].at.x + 5.0;
        let (crossed, holds) = cross(&nodes, &[street(x, 10.0, 0.0)]);
        assert_eq!(crossed.len(), nodes.len(), "moved, not added");
        assert!(crossed[k].crossing.is_some());
        assert!((crossed[k].at.x - x).abs() < 1.0);
        assert!(matches!(holds[k], Hold::Street(_)));
        // No edge shorter than the merge distance.
        for w in crossed.windows(2) {
            assert!(w[0].at.flat_distance(w[1].at) >= MERGE - 5.0);
        }
    }
    #[test]
    fn a_street_far_below_the_line_is_bridged_not_crossed() {
        let (a, b) = (p(0.0, 0.0), p(2_000.0, 0.0));
        let mut land = flat(a, b, |_, _| false);
        // A cutting 12 m deep for a street, 60 m wide, across the line.
        shape(&mut land, |x, _| {
            ((x - 1_000.0).abs() < 30.0).then_some(-2.0)
        });
        let cells = route(&land, &PRICES, a, 0.0, b, 0.0).expect("a route");
        let nodes = align(&land, a, 0.0, b, 0.0, &cells);
        let (crossed, holds) = cross(&nodes, &[street(1_000.0, -2.0, 0.0)]);
        let planned = profile(&land, &PRICES, &crossed, &holds).expect("heights");
        grades_hold(&planned);
        let k = holds
            .iter()
            .position(|h| matches!(h, Hold::Street(_)))
            .unwrap();
        assert!(planned[k].at.z >= -2.0 + OVER, "{}", planned[k].at.z);
        assert!(planned[k].crossing.is_none(), "no crossing over it");
        assert_eq!(planned[k - 1].kind, Kind::Bridge);
        assert_eq!(planned[k].kind, Kind::Bridge);
    }

    #[test]
    fn only_compact_straight_level_track_without_structures_or_crossings() {
        let nodes: Vec<_> = (0..=18)
            .map(|k| Node {
                cost: 5_000.0,
                ..Node::on(p(f64::from(k) * 100.0, 0.0), 0.0)
            })
            .collect();
        let short = compact_straights(&nodes);
        assert_eq!(short.len(), 13);
        assert_eq!(cost(&short), cost(&nodes));
        assert_eq!(short.first().unwrap().at, nodes[0].at);
        assert_eq!(short.last().unwrap().at, nodes[18].at);
        assert_eq!(pieces(&short, 1923, &PRICES).len(), 2);
        assert_eq!(pieces(&nodes, 1923, &PRICES).len(), 3);
        let a = nodes[1];
        for change in [
            Node {
                at: P { z: 10.1, ..a.at },
                ..a
            },
            Node {
                at: P { y: 1.0, ..a.at },
                ..a
            },
            Node { heading: 0.02, ..a },
            Node {
                kind: Kind::Tunnel,
                ..a
            },
            Node {
                kind: Kind::Bridge,
                ..a
            },
            Node {
                crossing: Some(EdgeEnds {
                    a: p(100.0, -50.0).pos(),
                    b: p(100.0, 50.0).pos(),
                }),
                ..a
            },
        ] {
            let span = [nodes[0], change, nodes[2], nodes[3]];
            assert_eq!(compact_straights(&span), span);
        }
    }

    #[test]
    fn fast_orders_keep_the_profile_and_limit_complex_pieces() {
        let mut nodes: Vec<_> = (0..=27)
            .map(|k| Node {
                cost: 5_000.0,
                ..Node::on(
                    P {
                        x: f64::from(k) * 100.0,
                        y: 0.0,
                        z: 10.0 + f64::from(k),
                    },
                    0.0,
                )
            })
            .collect();
        // The last node has no outgoing edge.
        nodes.last_mut().unwrap().cost = 0.0;
        let grouped = split_pieces(&nodes, 1923, &PRICES, true);
        assert_eq!(grouped.len(), 3);
        assert_eq!(grouped.iter().map(|p| p.cost).sum::<f64>(), cost(&nodes));
        for p in &grouped {
            assert_eq!(p.last - p.first, 9);
            assert!(
                p.build
                    .polyline
                    .vertices
                    .iter()
                    .map(|v| v.pos)
                    .eq(nodes[p.first..=p.last].iter().map(|n| n.at.pos()))
            );
        }
        nodes[2].kind = Kind::Bridge;
        nodes[12].crossing = Some(EdgeEnds {
            a: p(1200.0, -50.0).pos(),
            b: p(1200.0, 50.0).pos(),
        });
        let mixed = split_pieces(&nodes, 1923, &PRICES, true);
        assert_eq!(mixed[0].last, PIECE_EDGES);
        assert_eq!(mixed[1].last, 13);
        assert!(mixed.iter().all(|p| nodes[p.last].crossing.is_none()));
    }

    #[test]
    fn pieces_chain_from_station_to_station() {
        let (a, b) = (p(0.0, 0.0), p(2_000.0, 0.0));
        let land = flat(a, b, |_, _| false);
        let cells = route(&land, &PRICES, a, 0.0, b, 0.0).unwrap();
        let nodes = track(&land, &PRICES, a, 0.0, b, 0.0, &cells).unwrap();
        let built = pieces(&nodes, 1923, &PRICES);
        assert!(built.len() >= 3);
        for (k, piece) in built.iter().enumerate() {
            let v = &piece.build.polyline.vertices;
            assert!(
                matches!(v[0].resolve, Resolve::Node(_)),
                "piece {k} starts on a node"
            );
            assert!(piece.build.polyline.links.len() <= PIECE_EDGES);
            assert_eq!(v.len(), piece.last - piece.first + 1);
            if k + 1 < built.len() {
                assert_eq!(v[v.len() - 1].resolve, Resolve::New);
                assert_eq!(
                    v[v.len() - 1].pos,
                    built[k + 1].build.polyline.vertices[0].pos
                );
            } else {
                assert!(matches!(v[v.len() - 1].resolve, Resolve::Node(_)));
                assert_eq!(v[v.len() - 1].pos, b.pos());
            }
        }
        assert_eq!(built[0].build.track.as_str(), track_template(1923));
        let priced: f64 = built.iter().map(|p| p.cost).sum();
        assert!((priced - cost(&nodes)).abs() < 1e-6);
    }

    #[test]
    fn sites_keep_off_built_land_and_face_the_target() {
        let (target, other) = (p(0.0, 0.0), p(2_000.0, 0.0));
        // Built land east of the target, towards the other end.
        let land = flat(target, other, |x, _| x > 100.0 && x < 600.0);
        let all = sites(&land, target, other, &[200.0], false);
        assert!(!all.is_empty());
        for s in &all {
            assert!(
                s.footprint()
                    .iter()
                    .all(|(x, _)| *x <= 100.0 || *x >= 600.0)
            );
            // Its building's side, its own -x, faces the target.
            let building = s.local(-10.0, 0.0);
            assert!(building.flat_distance(target) < s.origin.flat_distance(target));
        }
        // The line leaves from the end nearer the other place.
        let ((end, _), (depot_end, _)) = all[0].ends_toward(other);
        assert!(end.flat_distance(other) <= depot_end.flat_distance(other));
    }

    #[test]
    fn no_route_where_the_land_is_closed() {
        let (a, b) = (p(0.0, 0.0), p(2_000.0, 0.0));
        // A wall from edge to edge across the line.
        let land = flat(a, b, |x, _| (x - 1_000.0).abs() < 60.0);
        assert!(route(&land, &PRICES, a, 0.0, b, 0.0).is_none());
    }

    #[test]
    fn a_level_crossing_lies_level_on_a_slope() {
        // The land climbs 3 % east; a street across the line at x = 1 000.
        let (a, b) = (
            p(0.0, 0.0),
            P {
                x: 2_000.0,
                y: 0.0,
                z: 70.0,
            },
        );
        let mut land = flat(a, b, |_, _| false);
        shape(&mut land, |x, _| Some(10.0 + 0.03 * x));
        let cells = route(&land, &PRICES, a, 0.0, b, 0.0).expect("a route");
        let nodes = align(&land, a, 0.0, b, 0.0, &cells);
        let (crossed, holds) = cross(&nodes, &[street(1_000.0, 40.0, 0.0)]);
        let planned = profile(&land, &PRICES, &crossed, &holds).expect("heights");
        let k = planned
            .iter()
            .position(|n| n.crossing.is_some())
            .expect("a crossing");
        for w in [&planned[k - 1..=k], &planned[k..=k + 1]] {
            let d = w[0].at.flat_distance(w[1].at);
            let grade = (w[1].at.z - w[0].at.z).abs() / d;
            assert!(
                grade <= CROSSING_GRADE + LEVEL / 2.0 / d + 1e-9,
                "{grade} over {d} m"
            );
        }
        assert!(planned.windows(2).all(|w| {
            let d = w[0].at.flat_distance(w[1].at);
            (w[1].at.z - w[0].at.z).abs() <= STEEPEST * d + LEVEL
        }));
    }

    #[test]
    fn a_line_that_must_clear_a_street_too_soon_for_its_grade_climbs_steeper() {
        // Flat land; a street it may not cross on the level 120 m out of
        // one station and 120 m short of the other: a bridge 7.5 m up needs
        // 6.25 %, where the line keeps to 4 % wherever it can.
        let (a, b) = (p(0.0, 0.0), p(240.0, 0.0));
        let land = flat(a, b, |_, _| false);
        let nodes = [
            Node::on(a, 0.0),
            Node::on(p(60.0, 0.0), 0.0),
            Node::on(p(120.0, 0.0), 0.0),
            Node::on(p(180.0, 0.0), 0.0),
            Node::on(b, 0.0),
        ];
        let holds = [
            Hold::At(10.0),
            Hold::Free,
            Hold::Clear(10.0),
            Hold::Free,
            Hold::At(10.0),
        ];
        assert!(
            profile_within(&land, &PRICES, &nodes, &holds, STEEPEST).is_none(),
            "no heights within 4 %"
        );
        let planned = profile(&land, &PRICES, &nodes, &holds).expect("heights at a steeper grade");
        assert!(planned[2].at.z >= 10.0 + OVER - 1e-9, "{}", planned[2].at.z);
        let steepest = planned
            .windows(2)
            .map(|w| (w[1].at.z - w[0].at.z).abs() / w[0].at.flat_distance(w[1].at))
            .fold(0.0, f64::max);
        // Held heights lie off the levels by up to half of one.
        assert!(
            steepest <= STEEPER[1] + LEVEL / 2.0 / 60.0 + 1e-9,
            "{steepest}"
        );
        // A line with room keeps to its grade as before.
        let easy = [
            Hold::At(10.0),
            Hold::Free,
            Hold::Free,
            Hold::Free,
            Hold::At(10.0),
        ];
        let level = profile(&land, &PRICES, &nodes, &easy).unwrap();
        assert!((level[2].at.z - 10.0).abs() < LEVEL);
    }

    #[test]
    fn a_long_line_gets_a_passing_loop_with_a_signal_at_each_exit() {
        let (a, b) = (p(0.0, 0.0), p(3_000.0, 0.0));
        let land = flat(a, b, |_, _| false);
        let cells = route(&land, &PRICES, a, 0.0, b, 0.0).unwrap();
        let nodes = track(&land, &PRICES, a, 0.0, b, 0.0, &cells).unwrap();
        let sites = loop_sites(&land, &nodes, LOOP_EDGES);
        assert_eq!(sites.len(), 1, "one loop on 3 km");
        let (k, side) = sites[0];
        // Near the middle, clear of the stations.
        let m = k + LOOP_EDGES;
        assert!(k > 0 && m < nodes.len() - 1);
        assert!(nodes[k].at.x > 800.0 && nodes[m].at.x < 2_200.0, "{k}");
        let build = passing_loop(&nodes, k, LOOP_EDGES, side, 1923).unwrap();
        let v = &build.polyline.vertices;
        assert_eq!(v.len(), LOOP_EDGES + 1);
        // Off the line's nodes at its ends, as switches; beside it between.
        assert_eq!(v[0].pos, nodes[k].at.pos());
        assert_eq!(v[LOOP_EDGES].pos, nodes[m].at.pos());
        assert!(matches!(v[0].resolve, Resolve::Node(Network::Track)));
        assert!(matches!(
            v[LOOP_EDGES].resolve,
            Resolve::Node(Network::Track)
        ));
        for (i, vertex) in v.iter().enumerate().skip(1).take(LOOP_EDGES - 1) {
            let d = P::of(vertex.pos).flat_distance(nodes[k + i].at);
            assert!((d - LOOP_OFFSET).abs() < 0.01, "{d}");
            assert_eq!(vertex.resolve, Resolve::New);
        }
        let paths = LoopPaths::new(&nodes, k, LOOP_EDGES, side, 1923).unwrap();
        let pair = paths.signals(1923).unwrap();
        assert_eq!(pair.edges.len(), 2);
        assert!(pair.one_way);
        assert_eq!(
            pair.model.as_str(),
            "infrastructure/signal/signal_path_a.con"
        );
        let (main, back) = (&pair.edges[0], &pair.edges[1]);
        // The line's own track passes trains on. The opposite exit on
        // the siding names the actual laid edge in reverse.
        assert_eq!(main.edge.a, nodes[m - 1].at.pos());
        assert_eq!(main.edge.b, nodes[m].at.pos());
        assert!(main.edge.b.x > main.edge.a.x);
        assert_eq!(back.edge.a, v[1].pos);
        assert_eq!(back.edge.b, nodes[k].at.pos());
        assert!(back.edge.b.x < back.edge.a.x);
        for exit in [main, back] {
            assert!(exit.remove.is_empty());
            assert_eq!(exit.add.len(), 1);
            assert_eq!(exit.add[0].left, FORWARD_LEFT);
            assert_eq!(exit.add[0].at, Fraction(250_000));
            let length = P::of(exit.edge.a).flat_distance(P::of(exit.edge.b));
            assert!(length * 0.75 > 60.0, "clear of the switch");
        }
        // A short line has none, nor one whose middle is all built about.
        let (c, d) = (p(0.0, 0.0), p(1_500.0, 0.0));
        let short = flat(c, d, |_, _| false);
        let cells = route(&short, &PRICES, c, 0.0, d, 0.0).unwrap();
        let nodes = track(&short, &PRICES, c, 0.0, d, 0.0, &cells).unwrap();
        assert!(loop_sites(&short, &nodes, LOOP_EDGES).is_empty());
        let crowded = flat(a, b, |_, y| y.abs() > 0.0 && y.abs() < 60.0);
        let cells: Vec<(f64, f64)> = (0..=75).map(|i| (f64::from(i) * 40.0, 0.0)).collect();
        let nodes = align(&crowded, a, 0.0, b, 0.0, &cells);
        assert!(loop_sites(&crowded, &nodes, LOOP_EDGES).is_empty());
    }

    #[test]
    fn a_longer_line_gets_a_loop_for_each_stretch_set_apart() {
        let (a, b) = (p(0.0, 0.0), p(6_000.0, 0.0));
        let land = flat(a, b, |_, _| false);
        let cells = route(&land, &PRICES, a, 0.0, b, 0.0).unwrap();
        let nodes = track(&land, &PRICES, a, 0.0, b, 0.0, &cells).unwrap();
        let sites = loop_sites(&land, &nodes, LOOP_EDGES);
        assert_eq!(sites.len(), 2, "{sites:?}");
        // Near a third and two thirds of the line, single track between.
        let (k0, k1) = (sites[0].0, sites[1].0);
        assert!(k0 + LOOP_EDGES + 1 < k1);
        assert!(
            (nodes[k0].at.x - 2_000.0).abs() < 400.0,
            "{}",
            nodes[k0].at.x
        );
        assert!(
            (nodes[k1].at.x - 4_000.0).abs() < 400.0,
            "{}",
            nodes[k1].at.x
        );
    }

    #[test]
    fn another_railway_is_bridged_over_never_crossed_on_the_ground() {
        let (a, b) = (p(0.0, 0.0), p(3_000.0, 0.0));
        // A railway from edge to edge across the line.
        let mut land = flat(a, b, |_, _| false);
        mark(&mut land, land::TRACK, |x, _| (x - 1_500.0).abs() < 30.0);
        let cells = route(&land, &PRICES, a, 0.0, b, 0.0).expect("a route over it");
        let nodes = track(&land, &PRICES, a, 0.0, b, 0.0, &cells).expect("heights");
        grades_hold(&nodes);
        for w in nodes.windows(2) {
            for s in samples(&land, w[0].at, w[1].at) {
                if s.rail {
                    let h = w[0].at.z + (w[1].at.z - w[0].at.z) * s.t - s.ground;
                    assert!(
                        (w[0].kind == Kind::Bridge && h >= OVER - 1e-9)
                            || (w[0].kind == Kind::Tunnel && -h >= UNDER - 1e-9),
                        "{:?} at {h} over the railway",
                        w[0].kind
                    );
                }
            }
        }
    }
}
