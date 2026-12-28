//! What the agent asks the game that drives AI players, and what it answers
//! (docs/AI_PLAYERS.md, "What the driver's game does"). The mod reads the
//! world in the HUD's Lua state and judges builds there, a few a frame at
//! most; the agent's AI decides (`tpf3mp-ai`).
//!
//! The answers travel as Lua tables the hook converts
//! (`tpf3mp_proto::lua::from_lua`): positions in metres become [`Pos`]
//! millimetres, as an action's do; every other number is whole.

use serde::{Deserialize, Serialize};
use tpf3mp_proto::{
    BoundedVec, Payload, PlayerId, Text,
    action::{LineId, LoanTerms, NewSignal, Pos, ResName, StationId, TownId, VehicleId},
};

/// Most towns a [`AiAnswer::Towns`] lists: the largest.
pub const MAX_AI_TOWNS: usize = 160;
/// Most street edges a [`AiAnswer::Streets`] lists: the nearest.
pub const MAX_AI_STREETS: usize = 320;
/// Most vehicle models a [`AiAnswer::Models`] lists.
pub const MAX_AI_MODELS: usize = 48;
/// Most stations, depots or lines an [`AiCompany`] lists.
pub const MAX_AI_OWNED: usize = 160;
/// A company may run many vehicles per line. Include purchases in
/// depots as well as the vehicles on active lines.
pub const MAX_AI_VEHICLES: usize = 1024;
/// Most messages an [`AiVerdict`] carries.
pub const MAX_AI_MESSAGES: usize = 8;
/// Most industries a [`AiAnswer::Industries`] lists.
pub const MAX_AI_INDUSTRIES: usize = 160;
/// Most cargos an industry takes or makes, as an [`AiIndustry`] lists them.
pub const MAX_AI_CARGOS: usize = 8;
/// Most cargo needs an [`AiTown`] lists: the least supplied.
pub const MAX_AI_NEEDS: usize = 4;
/// Most cells an [`AiLand`] holds: a grid of 24 by 24.
pub const MAX_AI_LAND: usize = 576;
/// Most track ends an [`AiStation`] lists.
pub const MAX_AI_ENDS: usize = 8;
/// Individual cargo catchables retained for a station's live check.
pub const MAX_AI_CATCHABLES: usize = 32;
/// The game's months [`AiLine::recent`] reaches back.
pub const RECENT_MONTHS: u32 = 3;
/// Most towns a [`AiTown::linked`] lists.
pub const MAX_AI_LINKED: usize = 8;
/// Most towns a [`AiTown::travel`] lists: those most of its people go to.
pub const MAX_AI_TRAVEL: usize = 8;
/// How far from one of a town's districts' centres a stop is in that town,
/// in metres.
pub const TOWN_REACH: f64 = 600.0;
/// How far from an industry another company's station counts as at it, in
/// metres: a cargo station's catchment and its approach.
pub const INDUSTRY_REACH: f64 = 300.0;
/// Most loans an [`AiCompany`] lists: the room allows four at once
/// (`companies.MAX_LOANS`).
pub const MAX_AI_LOANS: usize = 8;

/// What stands on a cell of an [`AiLand`], a bit each.
pub mod land {
    /// Water.
    pub const WATER: u8 = 1;
    /// A construction: a town building, an industry, a station, a depot.
    pub const BUILT: u8 = 2;
    /// A street.
    pub const STREET: u8 = 4;
    /// A track.
    pub const TRACK: u8 = 8;
    /// Built on by town houses only, [`BUILT`] too: a construction may
    /// clear them, the game charging for them, as a road depot among houses
    /// did (207,000 on open ground, up to a million among houses). A town's
    /// people live and work in them: a station reaches those within its
    /// catchment.
    pub const HOUSE: u8 = 16;
}

/// One question about the world, for an AI seat the asking game drives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiAsk {
    /// The seat the question is for: its company is the one a verdict
    /// builds as, and the one [`AiQuestion::Company`] describes.
    pub seat: PlayerId,
    pub question: AiQuestion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiQuestion {
    /// The seat's company and what it owns ([`AiCompany`]).
    Company,
    /// The world's towns, largest first.
    Towns,
    /// The street edges within `radius` metres of `at`, nearest first.
    Streets { at: Pos, radius: u32 },
    /// The vehicle models the company may buy now for a transport mode,
    /// by the game's name (`BUS`, `TRUCK`, `TRAIN`, ...); with `cargo`,
    /// only those that carry it, each with its capacity for it.
    Models {
        mode: Text<16>,
        cargo: Option<ResName>,
    },
    /// The world's industries, what each takes and makes ([`AiIndustry`]).
    Industries,
    /// Whether a truck can drive from the street network by `from` to the
    /// street network by `to`, by the game's pathfinder ([`AiRoute`]).
    Route { from: Pos, to: Pos },
    /// The land on a grid of `cells` by `cells` cells of `step` metres, the
    /// first cell's centre at `at`, in rows of rising y, each of rising x
    /// ([`AiLand`]): where a track can go.
    Land { at: Pos, cells: u8, step: u16 },
    /// Whether this action (an intent's payload) would be built as the
    /// seat's company would build it, and what it would cost: the game's
    /// own verdict, nothing built ([`AiVerdict`]).
    Verdict(Payload),
    /// A directional road path for a passenger bus. A truck path need
    /// not be legal for buses, and one-way streets can break the return.
    BusRoute { from: Pos, to: Pos },
    /// One side of a possible passing loop, in travel order, and the
    /// expected signal at its exit. The world may be ahead of the memo.
    RailPath {
        nodes: BoundedVec<Pos, 5>,
        exit: (ResName, NewSignal),
    },
}

/// A local observation of the company's own ground track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiRailPath {
    /// Missing, changed, ambiguous or unreadable.
    Unknown,
    /// Bare track, no switches.
    Single,
    /// Bare track with a switch at each end.
    Joined,
    /// Both switches and exactly the requested one-way exit signal.
    Signalled,
}

/// What the game answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiAnswer {
    Company(AiCompany),
    Towns(BoundedVec<AiTown, MAX_AI_TOWNS>),
    Streets(BoundedVec<AiStreet, MAX_AI_STREETS>),
    Models(BoundedVec<AiModel, MAX_AI_MODELS>),
    Verdict(AiVerdict),
    Industries(BoundedVec<AiIndustry, MAX_AI_INDUSTRIES>),
    Route(AiRoute),
    Land(AiLand),
    RailPath(AiRailPath),
}

/// An AI seat's company as its game sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiCompany {
    /// The company the seat plays for, by the room's id for it; none
    /// while it plays for the room's first company, before it founds its
    /// own.
    pub company: Option<u32>,
    /// Its money, in whole units of the game's currency.
    pub money: i64,
    /// The game's year.
    pub year: i32,
    /// Annual facility costs and this year's road construction rates,
    /// when the game exposes them. They are outside the line journals.
    pub infrastructure: Option<AiInfrastructure>,
    /// Its station groups.
    pub stations: BoundedVec<AiStation, MAX_AI_OWNED>,
    /// Its depots.
    pub depots: BoundedVec<AiDepot, MAX_AI_OWNED>,
    pub lines: BoundedVec<AiLine, MAX_AI_OWNED>,
    pub vehicles: BoundedVec<AiVehicle, MAX_AI_VEHICLES>,
    /// The loans the game offers the company now, on their terms: a
    /// founded company starts with no money and borrows (tpf3mp/companies.lua,
    /// "loans").
    pub offers: BoundedVec<LoanTerms, 8>,
    /// The loans it owes.
    pub loans: u8,
    /// Each loan it owes, with what is still owed and paid each month
    /// (tpf3mp/companies.lua, "loans").
    pub owed: BoundedVec<AiLoan, MAX_AI_LOANS>,
    /// The game's month, in its milliseconds (`getDefaultMonthDuration`):
    /// what an offer's term is counted in; 0 unknown.
    pub month: u32,
}

/// Current costs of the company's stations and depots. The two
/// multipliers are thousandths of the base price at 1x cost settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiInfrastructure {
    pub annual: i64,
    pub construction_scale: u32,
    pub maintenance_scale: u32,
}

/// A company loan with a monthly share of the full-term interest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiLoan {
    /// Its terms as the room keeps them, by its id and amount: what paying
    /// it back names (`LoanOp::Repay`).
    pub terms: LoanTerms,
    /// What is still owed, and what each month's payment is.
    pub remaining: i64,
    pub payment: i64,
    /// The months still to pay.
    pub months_left: u32,
}

/// A station group of the company's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiStation {
    pub id: StationId,
    pub pos: Pos,
    /// Its terminals, all stations of the group together.
    pub terminals: u16,
    /// Passengers and cargo waiting there now.
    pub waiting: u32,
    /// A rail station's track ends: where its construction's tracks meet
    /// the world, and whether nothing meets them yet.
    pub ends: BoundedVec<AiEnd, MAX_AI_ENDS>,
    /// How many industries and other cargo takers stand in its catchment
    /// (`getStationCatchables` for cargo); none where the game did not
    /// say. A station 250 m from a quarry reached none, and its train
    /// loaded nothing for a year (run 74).
    pub reach: Option<u16>,
    /// Driver-local stock list identities in the cargo catchment. Used
    /// only to compare two observations of the current simulation.
    #[serde(default)]
    pub catchables: BoundedVec<u32, MAX_AI_CATCHABLES>,
}

/// A station track's end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiEnd {
    pub pos: Pos,
    pub open: bool,
}

/// A depot of the company's: a construction, named as a purchase names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiDepot {
    pub file: ResName,
    /// Its construction's origin.
    pub at: Pos,
    /// The street node its entrance ends in, where it has one.
    pub entrance: Option<Pos>,
    /// Whether that entrance reaches the street network: an edge other
    /// than its own meets it.
    pub connected: bool,
}

/// A line of the company's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiLine {
    pub id: LineId,
    pub name: Text<64>,
    pub stops: BoundedVec<StationId, 32>,
    pub vehicles: BoundedVec<VehicleId, 64>,
    /// How full its vehicles run, in percent of their capacity over its
    /// sections, as the game's line window reckons it
    /// (`getLineCapacityUsages`): 1 at least for a line that runs; 0
    /// unknown.
    pub load: u8,
    /// Passengers and cargo of the kinds its vehicles carry waiting at its
    /// stops for it.
    pub waiting: u32,
    /// What it earned over the last twelve of the game's months, less what
    /// it cost to run and keep (`calculateBalance`, as the game's line
    /// window reads it): negative where it lost money. A line younger than
    /// that, since it opened.
    pub profit: i64,
    /// What it earned over the same months, its costs not taken off (the
    /// journal's income, `calculateBalance` of kind 2: a line's profit is
    /// its vehicles' maintenance, kind 0, and this together, read
    /// 2026-10-31); none where the game did not say. A line that has run
    /// for months and earned nothing carries no one.
    pub income: Option<i64>,
    /// What it made over the last [`RECENT_MONTHS`] of the game's months, its
    /// costs taken off as in [`AiLine::profit`]: how it does now, its first
    /// months before riders found it left out. None where the game did not
    /// say.
    pub recent: Option<i64>,
    /// Problems the game sees on it (no path, no vehicle, ...).
    pub problems: u16,
    /// How long a vehicle takes round it, in the game's seconds, as the
    /// game reckons its frequency (`getMaxFrequency`, its vehicles a
    /// second); 0 unknown. A line between two towns takes most of a year:
    /// what it earns shows only after rounds of it.
    pub round: u32,
}

/// A vehicle of the company's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiVehicle {
    pub id: VehicleId,
    pub line: Option<LineId>,
    /// Its first part's model.
    pub model: ResName,
    /// How far through its life it is, in percent of its lifespan (over
    /// 100 once worn out), as the game's vehicle window reckons it: its
    /// oldest part's purchase against the game's time.
    pub worn: u16,
    /// On no line: in a depot, or waiting for one.
    pub idle: bool,
    /// How many of the game's months ago it was bought (its oldest part).
    pub age: u16,
}

/// A town.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiTown {
    pub id: TownId,
    pub name: Text<48>,
    pub pos: Pos,
    /// Its town buildings: how large it is.
    pub buildings: u32,
    /// Its districts' centres: residential, commercial, industrial.
    pub centres: BoundedVec<Pos, 3>,
    /// The cargo its buildings take, the least supplied first: where cargo
    /// trucks carry is wanted (an industry takes its inputs only while what
    /// it makes is carried on, as towns take what they need; 2026-10-30).
    pub needs: BoundedVec<AiNeed, MAX_AI_NEEDS>,
    /// Other companies' passenger stops in it, on their lines: within
    /// [`TOWN_REACH`] of one of its districts' centres. A town other
    /// companies already serve leaves a new line few passengers (the
    /// fixture's player's bus lines and stations took the riders of the AI's
    /// lines in the same towns, 2026-10-31).
    pub rivals: u16,
    /// The towns another company's line already joins it to, each once.
    pub linked: BoundedVec<TownId, MAX_AI_LINKED>,
    /// How many people its houses hold (its residential capacity): the
    /// town window's size of it.
    pub residents: u32,
    /// The share of its people who travel by a line, in percent (the town
    /// window's line usage).
    pub usage: u8,
    /// In-town shops and workplaces whose residents do not use a
    /// line yet, in that order. Both district counts must be known.
    #[serde(default)]
    pub local_travel: Option<[u32; 2]>,
    /// Where its people work and shop in other towns, the towns most go to
    /// first: the town window's destinations. What a line between two
    /// towns may carry, as a player reads it there.
    pub travel: BoundedVec<AiTravel, MAX_AI_TRAVEL>,
}

/// The people of a town who work or shop in another
/// (`getSourceToDestinationCount`): one for each person's workplace there
/// and one for each one's shop, and those of them who go by a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiTravel {
    pub to: TownId,
    pub people: u32,
    pub riding: u32,
    /// Other companies' working passenger lines between these towns.
    /// Count a line once, even if it serves several stops in a town.
    #[serde(default)]
    pub services: u8,
}

/// A cargo a town takes: how much it was supplied and may take, as the
/// town window's cargo demand reads them (`getCargoSupplyAndLimit`), and the
/// centre of the district that takes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiNeed {
    pub cargo: ResName,
    pub supply: u32,
    pub limit: u32,
    pub at: Pos,
}

/// An industry: where it stands, the cargo it takes, and what it makes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiIndustry {
    pub name: Text<48>,
    /// Its construction's origin.
    pub pos: Pos,
    /// Its own station, by the room's id for its group, and the station's
    /// terminals: a line loads its cargo there and unloads what it takes
    /// there (build 40425: players' cargo lines stop at an industry's own
    /// station; a street stop only unloads).
    pub station: Option<StationId>,
    pub terminals: u8,
    /// The cargo it takes in, by file (`::/cargos/grain/grain.cargo`).
    pub inputs: BoundedVec<ResName, MAX_AI_CARGOS>,
    /// Locally identifies the industry in the game's public station
    /// catchment. Never a room ID, order field or piece of a seat memo.
    #[serde(default)]
    pub stock_list: Option<u32>,
    /// Capacity still free for each input after the past year's
    /// consumption, in the same order. Empty on an incomplete reading.
    #[serde(default)]
    pub input_room: BoundedVec<u32, MAX_AI_CARGOS>,
    /// What it makes.
    pub outputs: BoundedVec<AiOutput, MAX_AI_CARGOS>,
    /// It stands on water, as fishing grounds do: no road or rail reaches
    /// it.
    pub water: bool,
    /// What other companies have at it: their stations within
    /// [`INDUSTRY_REACH`] of it, held by a construction (a truck or rail
    /// station, its line opened or not yet), and their cargo lines that load
    /// at its own station. A maker another company carries from leaves a new
    /// line little: run 47's two AIs each built a cement railway from one
    /// plant, and each lost 0.7 to 0.8 million in its first year.
    pub carried: u16,
    /// What was carried away from it over the last year, all it makes
    /// together, by anyone (`getCargoShippedPerYear`): what it makes less
    /// this is free for a new line. The fixture's largest farm makes 602
    /// grain a year, 483 of it carried by its player's train.
    pub shipped: u32,
}

/// One cargo an industry makes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiOutput {
    pub cargo: ResName,
    /// The game's number for the cargo type: a stop's load rules list one
    /// entry for each, by this number (build 40425).
    pub index: u16,
    /// How much it made over the last year, and could make at most.
    pub per_year: u32,
    pub most: u32,
    /// Last year's shipments of this cargo, across all carriers.
    #[serde(default)]
    pub shipped: Option<u32>,
    /// Items held in dedicated output stocks. This is separate from
    /// a terminal's queue, which can be empty for a busy cargo line.
    #[serde(default)]
    pub stock: Option<u32>,
    /// Current delivery target from the cargo lifetime window, in
    /// game seconds. This changes with the year and the cargo type.
    #[serde(default)]
    pub delivery_seconds: Option<u32>,
}

/// Whether two places are joined by street for trucks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiRoute {
    pub connected: bool,
    /// The edges of the path the game found; 0 for none.
    pub edges: u32,
    /// How long that path is, in metres, by its edges' own lengths; 0
    /// where the game did not say. A road between two places may run half
    /// as far again as the straight line a fare pays for.
    pub length: u32,
}

/// A street edge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiStreet {
    /// Its ends, as an action's `EdgeEnds` names them.
    pub a: Pos,
    pub b: Pos,
    /// Its curve's middle: where the AI stops buses on it, or splits it.
    pub mid: Pos,
    /// Its street template, as a road build names one.
    pub template: ResName,
    /// Its length, in metres.
    pub length: u32,
    /// Owned by a company (a player's road), not the town's.
    pub owned: bool,
    /// The stops and other objects on it.
    pub objects: u8,
    /// A bridge or tunnel.
    pub structure: bool,
    /// A junction at one of its ends has lane settings, and a company's
    /// edge meets it there: a split of it rebuilds those settings, which
    /// the room refuses for an edge not the acting company's (D21,
    /// `tpf3mp/junctions.lua`), though the game's verdict, a preview,
    /// leaves the settings out.
    pub company_junction: bool,
}

/// A vehicle model a company may buy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiModel {
    /// Its file, as a purchase's part names it.
    pub model: ResName,
    /// What it costs, and costs a year to run, in whole units.
    pub price: i64,
    pub running: i64,
    /// What it carries, and how fast it goes, in km/h.
    pub capacity: u32,
    pub speed: u32,
    /// Service life in game seconds, as in maintenance.lifespan.
    pub lifespan: u32,
    /// A land vehicle's engine: its power in kW and tractive effort in kN,
    /// 0 for a vehicle with none (a wagon); its weight empty in tonnes; its
    /// length in decimetres (`landVehicle`, `extent`).
    pub power: u32,
    pub tractive: u32,
    pub weight: u32,
    pub length: u32,
    /// Its engine is electric (the game's engine type 2): it runs only
    /// under catenary.
    pub electric: bool,
}

/// The land on a grid, cell by cell in the order of
/// [`AiQuestion::Land`]: each cell's height at its centre, in
/// centimetres, and what stands on it ([`land`] bits).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiLand {
    pub heights: BoundedVec<i32, MAX_AI_LAND>,
    pub flags: BoundedVec<u8, MAX_AI_LAND>,
}

/// The game's verdict on a build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiVerdict {
    /// The game would build it.
    pub ok: bool,
    /// What it would cost, in whole units.
    pub cost: i64,
    /// What the game says of it: why not, or what it warns of.
    pub messages: BoundedVec<Text<160>, MAX_AI_MESSAGES>,
    /// How many things that stand it would collide with: another street, a
    /// track, an industry; not what the build itself makes (a depot's own
    /// street, split for its entrance, which the game names among its
    /// collisions with "Collision" said of every depot it builds).
    pub collisions: u16,
}

/// A large survey is transferred in consecutive local messages. A
/// full industry list with eight 128-byte inputs and eight outputs per
/// manufacturer fits here. No game action uses this allowance.
pub const MAX_ANSWER_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswerPart {
    pub id: u32,
    pub total: u32,
    pub offset: u32,
    pub bytes: Payload,
}

/// A single in-flight answer. The hook sends every part before it can
/// send another message. Reject a gap, overlap or change of question.
#[derive(Default)]
pub struct AnswerBuffer {
    id: u32,
    total: usize,
    bytes: Vec<u8>,
}

impl AnswerBuffer {
    pub fn pending(&self) -> bool {
        !self.bytes.is_empty()
    }

    pub fn push(
        &mut self,
        part: AnswerPart,
    ) -> Result<Option<(u32, AiAnswer)>, crate::BridgeError> {
        use crate::{BridgeError, ToAgent};
        let total = part.total as usize;
        let offset = part.offset as usize;
        let invalid = BridgeError::AnswerParts;
        if total <= crate::MAX_MESSAGE
            || total > MAX_ANSWER_BYTES
            || offset != self.bytes.len()
            || offset >= total
            || part.bytes.len() != (total - offset).min(tpf3mp_proto::MAX_PAYLOAD)
            || (self.pending() && (self.id != part.id || self.total != total))
        {
            self.bytes.clear();
            return Err(invalid);
        }
        self.id = part.id;
        self.total = total;
        self.bytes.extend_from_slice(part.bytes.as_bytes());
        if self.bytes.len() < total {
            return Ok(None);
        }
        let decoded = postcard::take_from_bytes::<ToAgent>(&self.bytes)
            .map(|(message, rest)| (message, rest.is_empty()));
        self.bytes.clear();
        // This path carries answers only. A second message or a nested
        // part must never reach normal command processing.
        match decoded? {
            (
                ToAgent::AiAnswer {
                    id,
                    answer: Ok(answer),
                },
                true,
            ) if id == self.id => Ok(Some((id, answer))),
            _ => Err(invalid),
        }
    }
}
