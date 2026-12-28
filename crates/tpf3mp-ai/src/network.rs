//! Intercity bus surveys. Price pairs from the public destination lists,
//! then ask the driver for a bounded number of actual roads. A transfer
//! changes which route gets built first, never its fare or funding test.
use super::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// A route must score at least this fraction of the best bid
/// to win on preference alone.
const CLOSE_BID: f64 = 0.9;

/// A year to open, then the usual time to earn back the buses.
const PAIR_MONTHS: f64 = 12.0 * (1.0 + PAYBACK_MOST);

fn full_both_ways(a: &AiTown, b: &AiTown, bus: econ::Runs) -> bool {
    f64::from(between(a, b).min(between(b, a))) * econ::LINK_RIDES * BUS_SHARE >= bus.capacity
}

pub(super) fn has_prices(c: &AiCompany) -> bool {
    c.infrastructure
        .is_some_and(|i| i.construction_scale > 0 && i.maintenance_scale > 0)
}

/// Only reported journeys can provide riders. Keep the town-list order
/// for ties and consider each pair once, including one-sided reports.
pub(super) fn journeys<'a>(towns: impl Iterator<Item = &'a AiTown> + Clone) -> Vec<(usize, usize)> {
    let ids: BTreeMap<_, _> = towns
        .clone()
        .enumerate()
        .map(|(i, t)| (t.id.0, i))
        .collect();
    let mut pairs = Vec::new();
    for (i, t) in towns.enumerate() {
        for trip in t.travel.iter() {
            if let Some(&j) = ids.get(&trip.to.0)
                && i != j
                && trip.people > trip.riding
            {
                pairs.push((i.min(j), i.max(j)));
            }
        }
    }
    pairs.sort_unstable();
    pairs.dedup();
    pairs
}

/// Is there a second opportunity independent of at least one of
/// these distinct town pairs? Three scans suffice. If the first three
/// all meet, they form a triangle or share one town. Any further
/// edge meeting all three must share that same town.
fn has_disjoint_pairs(pairs: impl Iterator<Item = (usize, usize)> + Clone) -> bool {
    let all = pairs.clone();
    pairs.take(3).any(|(i, j)| {
        all.clone()
            .any(|(x, y)| i != x && i != y && j != x && j != y)
    })
}

/// Line calls at one station group. Sharing the same group joins two
/// bus lines even when neither has room for a third service.
#[derive(Default)]
struct Calls {
    line: Option<usize>,
    count: usize,
    blocked: bool,
}

pub(super) struct Stop {
    pub(super) at: P,
    pub(super) id: StationId,
    component: Option<usize>,
    pub(super) transfer: bool,
    pub(super) unused: bool,
}

impl Stop {
    pub(super) fn served(&self) -> bool {
        self.component.is_some()
    }
}

impl Project {
    /// Keep the best four usable kerbs as the reply arrives. Order ties
    /// as the survey did. A depot gets its own fresh survey, so there
    /// is no need to accumulate or deduplicate all the district edges.
    pub(super) fn stop_sites(
        &self,
        streets: Vec<AiStreet>,
        centre: P,
        reach: Option<f64>,
        level: AiDifficulty,
    ) -> Vec<AiStreet> {
        let terminal = self.serves.cargo().is_some();
        let rank = |at: P, walk: f64| {
            let near = |p| at.flat_distance(P::of(p)) <= STOP_REUSE;
            if walk <= STOP_REUSE
                && let Serves::Towns(pair) = &self.serves
            {
                // Both services must reach the same homes. Among
                // walkable sites favour a stop serving both arms over
                // one that shortens them. Keep the centre within 150 m
                // unless a branch needs the other to carry more cost.
                if self.site_at.is_empty()
                    && let Some(hub) = self.shared_garage
                    && (hub.narrow || walk <= 150.0)
                {
                    let span =
                        at.flat_distance(P::of(pair.1.pos)) + at.flat_distance(P::of(hub.other));
                    return (0_u8, span, -walk);
                }
                // Outside the hub, prefer another active district
                // within the same walk, then the greater direct reach.
                if (level != AiDifficulty::Easy
                    || self.shared_garage.is_some()
                    || self.depot.is_some())
                    && self.site_at.len() == 1
                    && self.centres.len() == 1
                    && let [_, shops, work] = &pair.1.centres[..]
                    && let Some([shopping, jobs]) = pair.1.local_travel
                {
                    let covered =
                        u8::from(shopping > 0 && near(*shops)) + u8::from(jobs > 0 && near(*work));
                    if covered > 0 {
                        return (covered, at.flat_distance(P::of(pair.0.pos)), -walk);
                    }
                }
            }
            (0, 0.0, -walk)
        };
        let mut best = Vec::with_capacity(4);
        for edge in streets {
            let usable = if terminal {
                place::entrance_street(&edge)
            } else {
                place::usable(&edge)
            };
            if !usable {
                continue;
            }
            let at = place::middle(&edge);
            let walk = at.flat_distance(centre);
            if reach.is_some_and(|r| walk > r) {
                continue;
            }
            let key = rank(at, walk);
            let i = best.partition_point(|(k, _)| *k >= key);
            if i >= 4 {
                continue;
            }
            best.truncate(3);
            best.insert(i, (key, edge));
        }
        best.into_iter().map(|(_, edge)| edge).collect()
    }

    /// All street answers arrive before the first build. Check both
    /// halves of an intercity line, and the walking end of a feeder.
    /// A usable existing stop counts even on a fully occupied street.
    pub(super) fn can_connect(&self, options: &[Stop], per_town: usize) -> bool {
        let split = match &self.serves {
            Serves::Towns(pair) => Some(districts(&pair.0, per_town).len()),
            Serves::Town(_) => self.feeder.map(|_| 1),
            _ => return true,
        };
        let mut first: Vec<P> = Vec::new();
        for (i, (centre, streets)) in self.site_at.iter().zip(&self.sites).enumerate() {
            let reach = if self.feeder.is_some() && i == 0 {
                crate::rail::WALK
            } else {
                STOP_REUSE
            };
            let existing = options.iter().filter(|s| {
                (s.unused || s.transfer) && s.at.flat_distance(P::of(*centre)) <= reach
            });
            // An urban loop may skip a district with no usable kerb.
            // Two alternatives for the same district still give one stop.
            let earlier = first.len();
            for at in streets
                .iter()
                .map(place::middle)
                .chain(existing.map(|s| s.at))
            {
                if split.is_none_or(|n| i >= n)
                    && first[..earlier]
                        .iter()
                        .any(|a| a.flat_distance(at) >= STOP_SPACING)
                {
                    return true;
                }
                if split.is_none_or(|n| i < n) {
                    first.push(at);
                }
            }
        }
        false
    }
}

#[derive(Default, Clone, Copy)]
struct Access {
    served: bool,
    hub: Option<usize>,
    works: u32,
    first_works: u32,
    first_hub: Option<usize>,
}

impl Access {
    /// Prefer a connection over a comparable isolated project. Even a
    /// link between components must earn its keep on direct riders alone.
    fn priority(self, other: Self, first_only: bool) -> f64 {
        let hub = |a: Self| if first_only { a.first_hub } else { a.hub };
        match (hub(self), hub(other)) {
            (Some(a), Some(b)) if a != b => 1.5,
            (Some(_), None) if !other.served => 1.33,
            (None, Some(_)) if !self.served => 1.33,
            _ => 1.0,
        }
    }
}

impl Brain {
    /// One pass over line calls instead of a scan of all lines per stop.
    /// The public company survey has at most 160 lines. Merging their
    /// component labels needs at most one relabel per successful join.
    pub(super) fn stops(&self, c: &AiCompany) -> Vec<Stop> {
        let mut components: Vec<_> = (0..c.lines.len()).collect();
        let mut calls = BTreeMap::<u32, Calls>::new();
        for (i, line) in c.lines.iter().enumerate() {
            let working =
                self.kind_of(line) == Kind::Bus && line.problems == 0 && !line.vehicles.is_empty();
            for id in line.stops.iter() {
                let call = calls.entry(id.0).or_default();
                if !working {
                    call.blocked = true;
                    continue;
                }
                // Each service counts once, even if it calls again on
                // its way back. Calls of one line are contiguous here.
                if let Some(previous) = call.line.replace(i) {
                    if previous == i {
                        continue;
                    }
                    let (a, b) = (components[previous], components[i]);
                    if a != b {
                        for label in &mut components {
                            if *label == b {
                                *label = a;
                            }
                        }
                    }
                }
                call.count += 1;
            }
        }
        c.stations
            .iter()
            .filter(|s| s.ends.is_empty() && s.terminals >= 2)
            .map(|s| {
                let call = calls.get(&s.id.0);
                let component = call.and_then(|m| m.line).map(|i| components[i]);
                let transfer = call.is_some_and(|m| {
                    if m.blocked {
                        return false;
                    }
                    // A second service can share a quiet kerb. Easy
                    // leaves busier interchanges to the other levels.
                    if self.profile.difficulty == AiDifficulty::Easy {
                        m.count == 1 && s.waiting < 16
                    } else {
                        (1..3).contains(&m.count) && s.waiting < 32
                    }
                });
                Stop {
                    at: P::of(s.pos),
                    id: s.id,
                    component,
                    transfer,
                    unused: call.is_none(),
                }
            })
            .collect()
    }

    /// The company snapshot stays fixed while comparing intercity,
    /// district and local services in the same town survey.
    pub(super) fn survey_stops(&self) -> Vec<Stop> {
        self.company
            .as_ref()
            .map(|c| self.stops(c))
            .unwrap_or_default()
    }

    /// One district per town on credit. A second pair of stops in
    /// 1960 costs roughly as much per year as running another bus.
    pub(super) fn bus_districts(&self) -> usize {
        if self.company.as_ref().is_some_and(|c| {
            !c.owed.is_empty() && c.infrastructure.is_some_and(|i| i.maintenance_scale > 0)
        }) {
            1
        } else {
            self.profile.stops_most.div_ceil(2).max(1)
        }
    }

    fn access(&self, towns: &[AiTown], stops: &[Stop]) -> Vec<Access> {
        let per_town = self.bus_districts();
        towns
            .iter()
            .map(|t| {
                let mut access = Access::default();
                let mut used = Vec::new();
                for (i, centre) in districts(t, per_town).into_iter().enumerate() {
                    let at = P::of(centre);
                    // Match the transfer preference and spacing in next_stop.
                    let best = stops
                        .iter()
                        .filter(|s| {
                            (s.transfer || s.unused)
                                && s.at.flat_distance(at) <= STOP_REUSE
                                && used.iter().all(|p| s.at.flat_distance(*p) >= STOP_SPACING)
                        })
                        .min_by(|a, b| {
                            b.transfer.cmp(&a.transfer).then_with(|| {
                                a.at.flat_distance(at).total_cmp(&b.at.flat_distance(at))
                            })
                        });
                    if let Some(s) = best {
                        used.push(s.at);
                        if s.transfer && access.hub.is_none() {
                            access.hub = s.component;
                        }
                    } else {
                        access.works += 1;
                    }
                    if i == 0 {
                        access.first_works = access.works;
                        access.first_hub = access.hub;
                    }
                    access.served |= stops
                        .iter()
                        .any(|s| s.component.is_some() && s.at.flat_distance(at) <= STOP_REUSE);
                }
                access
            })
            .collect()
    }
}

/// A two-sided street stop and an open-ground depot, before exact
/// terrain quotes. The year and the room's settings scale construction
/// and upkeep separately. An older or incomplete survey gives only
/// the original capital estimate, never a fictitious upkeep credit.
#[derive(Clone, Copy, Debug)]
pub(super) struct Works {
    pub(super) capital: f64,
    pub(super) annual: f64,
}

impl Works {
    /// One universal truck terminal consists of two cargo platforms
    /// and one entrance. Keep the site allowance until a verdict gives
    /// the actual construction price, including clearance.
    pub(super) fn freight(c: Option<&super::Report>, terminal: bool, depot: bool) -> Self {
        let mut site = c.map_or(
            Self {
                capital: if depot { DEPOT_BUILT } else { 0.0 },
                annual: 0.0,
            },
            |c| Self::road(c, 0, depot),
        );
        if terminal {
            let info = c.and_then(|c| c.infrastructure);
            site.capital += info.map_or(TRUCK_STATION_BUILT, |i| {
                TRUCK_STATION_BUILT.max(66.0 * f64::from(i.construction_scale))
            });
            site.annual += info.map_or(0.0, |i| 11.0 * f64::from(i.maintenance_scale));
        }
        site
    }

    /// The vehicles have to earn their own cost back within 3.5
    /// years after new facility bills. Allow a longer life for shared
    /// works only where their running cost has also been counted.
    pub(super) fn pays(self, estimate: econ::Estimate, vehicle: econ::Runs) -> bool {
        let earned = estimate.profit() * PAYBACK_MOST;
        estimate.profit() >= LINE_PROFIT_LEAST
            && earned >= vehicle.price * f64::from(estimate.vehicles)
            && self.recoverable(estimate) >= estimate.capital
    }

    fn recoverable(self, estimate: econ::Estimate) -> f64 {
        let periods = if self.annual > 0.0 { 3.0 } else { 1.0 };
        estimate.profit() * PAYBACK_MOST * periods
    }

    /// The first service after closing the last line must carry
    /// the bills on the old sites. Their purchase is a sunk cost.
    #[allow(clippy::cast_precision_loss)]
    fn with_idle_sites(mut self, c: &AiCompany) -> Self {
        if c.lines.is_empty() {
            self.annual += c.infrastructure.map_or(0, |i| i.annual.max(0)) as f64;
        }
        self
    }

    pub(super) fn road(c: &AiCompany, stops: u32, depot: bool) -> Self {
        match c.infrastructure {
            Some(info) => {
                let n = f64::from(stops);
                let d = if depot { 1.0 } else { 0.0 };
                Self {
                    capital: (21.0 * n + 190.0 * d) * f64::from(info.construction_scale),
                    annual: (10.0 * n + 30.0 * d) * f64::from(info.maintenance_scale),
                }
            }
            None => Self {
                capital: if stops == 0 { 0.0 } else { STOPS_BUILT }
                    + if depot { DEPOT_BUILT } else { 0.0 },
                annual: 0.0,
            },
        }
    }
}

/// Rank only models that pass the pricing, demand and funding checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BusBid {
    Standard,
    /// Both towns independently supply a load for the cheapest bus.
    BusyReturn {
        /// Unserved travellers on the weaker leg when no other route competes for this cash.
        only_route: Option<u32>,
    },
    /// Another company already carries riders on this link.
    Shared {
        transfer: bool,
    },
}

#[derive(Clone, Copy, Debug)]
struct Market {
    people: f64,
    bid: BusBid,
    /// Only a new two-stop service, after standard bids have run out.
    /// A trial buys one bus and keeps another opening's cost in cash.
    trial_share: Option<f64>,
    district: bool,
    distance: f64,
    works: Works,
    dispatch_metres: f64,
    priority: f64,
}

#[derive(Clone, Copy, Debug)]
struct Service {
    /// Both road lengths, so a change of bus uses the same timed paths.
    legs: [u32; 2],
    model: Option<usize>,
    estimate: econ::Estimate,
    round: f64,
}

/// A replacement bought for proven riders. Any delay must
/// also pass the cash, service and age checks in upkeep.
pub(super) struct BusRenewal<'a> {
    pub(super) model: &'a AiModel,
    pub(super) may_wait: bool,
}

/// The sole passenger bid and its opening budget. Keep them only
/// through this survey of possible suppliers.
#[derive(Clone, Copy, Debug)]
pub(super) struct BusOpening {
    offer: Service,
    fares: f64,
    ends: [Pos; 2],
    spendable: f64,
    build_seconds: f64,
}

impl BusOpening {
    /// Usually the stronger return wins. On a short loan, also
    /// check the order in which the two services could open. A bus
    /// might recover its cost as a second line when a terminal and
    /// truck could not. This never approves either purchase.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn delivery_first(
        &self,
        brain: &Brain,
        source: Pos,
        q: TruckQuote,
        truck: econ::Estimate,
    ) -> bool {
        let bus = self.offer.estimate;
        if truck.worth() > bus.worth() {
            return true;
        }
        let Some(c) = brain.company.as_ref() else {
            return false;
        };
        let [loan] = &c.owed[..] else {
            return false;
        };
        let Some(model) = self.offer.model.and_then(|m| brain.bus_models.get(m)) else {
            return false;
        };
        if brain.competing || !money::Books::complete_terms(c) || truck.vehicles != 1 {
            return false;
        }
        let garage = Works::road(c, 0, true);
        // Keep enough for both starts. Easy would otherwise wait
        // for its only young line to earn before looking again.
        if self.spendable < (bus.capital + truck.capital - garage.capital) * CAPITAL_MARGIN
            || (brain.profile.difficulty == AiDifficulty::Easy
                && self.spendable - truck.capital < IDLE_MONEY as f64)
        {
            return false;
        }
        let drive = self
            .ends
            .iter()
            .map(|pos| P::of(*pos).flat_distance(P::of(source)))
            .fold(f64::INFINITY, f64::min);
        if drive > DEPOT_REACH {
            return false;
        }
        let month = f64::from(c.month) / 1000.;
        let years = f64::from(loan.months_left) * month / econ::YEAR;
        let earning = |wait: f64| (years - (wait + month) / econ::YEAR).max(0.);
        // Leave the bus first if the entire passenger market could
        // repay the opening and the fee. Only this upper bound may
        // use fares beyond the proposed fleet's capacity.
        let first = 0.5 * self.offer.round;
        let best = self.fares.max(bus.income) * earning(self.build_seconds + first);
        if best >= bus.capital + bus.running * years + money::term_fee(&loan.terms) {
            return false;
        }
        // Credit no extra customers or transfers. Allow time for
        // both sets of orders and the drive from the shared garage.
        let pays_second = |e: econ::Estimate, lag: f64| {
            e.income * earning(2.0 * self.build_seconds + lag)
                >= e.capital - garage.capital + (e.running - garage.annual) * years
        };
        pays_second(bus, first + road_runs(model).way(drive))
            && !pays_second(truck, q.first_delivery() + q.truck.way(drive))
    }
}

type Branch = (usize, Market, Service);

/// A single busy departure is not a pattern. Keep a baseline only
/// while the same vehicles serve the same stops without draining it.
#[derive(Clone, Debug)]
pub(super) struct BusQueue {
    stops: Vec<StationId>,
    fleet: Vec<VehicleId>,
    age: u16,
    waiting: u32,
    ready: bool,
}

pub(super) fn bus_ends(c: &AiCompany, line: &AiLine) -> Option<[P; 2]> {
    let at = |s: &StationId| {
        c.stations
            .iter()
            .find(|st| st.id == *s)
            .map(|st| P::of(st.pos))
    };
    Some([at(line.stops.first()?)?, at(line.stops.last()?)?])
}

/// Sizes and schedule limits of vehicles already working the line.
#[derive(Default)]
struct Fleet {
    seats: u32,
    largest: u32,
    smallest: Option<u32>,
    pace: Option<u32>,
    fastest: u32,
    known: usize,
}

impl Fleet {
    fn spare(&self, line: &AiLine) -> f64 {
        f64::from(self.seats) * f64::from(100_u8.saturating_sub(line.load)) / 100.0
    }
}

/// All queues in a survey compete for the same cash. Work out the
/// company's bills once, without counting tickets before arrival.
pub(super) struct Relief {
    maturity: Option<money::Schedule>,
    spendable: i64,
    free: i64,
    shortfall: i64,
    bills: [i64; 12],
}

impl Relief {
    pub(super) fn new(brain: &Brain, company: &AiCompany) -> Self {
        let books = money::Books::of(company);
        let free = company.money.saturating_sub(brain.committed());
        Self {
            maturity: books.maturity(company, free),
            spendable: brain.spendable(),
            free,
            shortfall: books.annual_shortfall(company),
            bills: money::Books::bills_before_fares(company),
        }
    }

    /// Keep the bills through the first fare, including the debit
    /// on arrival, up to a year. Buses can arrive together.
    fn allowance(&self, month: u32, first_seconds: f64, running: i64) -> i64 {
        if month == 0 || first_seconds <= 0.0 {
            return self.spendable;
        }
        let index = (0_u32..11)
            .position(|n| f64::from(n) * f64::from(month) >= first_seconds * 1_000.0)
            .unwrap_or(11);
        // Existing bills do not yet include this vehicle. Round up once
        // over the whole wait. Divide first to avoid overflowing on a
        // large annual rate even though the wait is at most 12 months.
        let months = i64::try_from(index + 1).unwrap_or(12);
        let extra = running / 12 * months + (running % 12 * months + 11) / 12;
        self.spendable.min(
            self.free
                .saturating_sub(self.bills[index])
                .saturating_sub(extra),
        )
    }
}

/// Money set aside for other services cannot finance this one.
pub(super) struct Budget<'a> {
    company: &'a super::Report,
    books: money::Books,
    spendable: f64,
    uncommitted: f64,
    pub(super) build_seconds: f64,
    max_gap: f64,
    maturity: Option<money::Schedule>,
    /// Stress-test the premium for a larger bus while the business
    /// that must pay for it is still unproven.
    discount_demand: bool,
}

pub(super) fn build_time(brain: &Brain, speed: f64) -> f64 {
    6.0 * (brain.profile.action_gap.as_secs_f64() + SETTLE.as_secs_f64()) * speed
}

impl<'a> Budget<'a> {
    pub(super) fn new(brain: &'a Brain) -> Option<Self> {
        Some(Self::on(brain, brain.company.as_ref()?))
    }

    #[allow(clippy::cast_precision_loss)]
    fn on(brain: &Brain, company: &'a Report) -> Self {
        let speed = f64::from(brain.speed.max(100)) / 100.0;
        let books = money::Books::of(company);
        let committed = brain.committed();
        let free = company.money.saturating_sub(committed);
        // Eight years allow one year to open and two 3.5-year
        // payback periods to recover if demand falls short. On a
        // longer loan Normal protects its first service. Hard
        // expands faster and keeps the margin until two lines pay.
        let unproven = || match brain.profile.difficulty {
            AiDifficulty::Easy => false,
            AiDifficulty::Normal => company.lines.is_empty(),
            AiDifficulty::Hard => {
                company
                    .lines
                    .iter()
                    .filter(|l| !l.vehicles.is_empty() && l.problems == 0 && l.profit > 0)
                    .take(2)
                    .count()
                    < 2
            }
        };
        let discount_demand = brain.profile.difficulty != AiDifficulty::Easy
            && brain.competing
            && !books.covered()
            && !company.owed.is_empty()
            && company.infrastructure.is_some()
            && (company.owed.iter().any(|l| l.months_left <= 96)
                || (has_prices(company) && unproven()));
        Self {
            discount_demand,
            company,
            books,
            spendable: brain
                .after_bills(company, books, None)
                .saturating_sub(committed) as f64,
            uncommitted: free as f64,
            build_seconds: build_time(brain, speed),
            max_gap: 300.0 * speed,
            // The first service establishes a business. After that
            // price each expansion against the remaining bank schedule.
            maturity: company
                .infrastructure
                .filter(|_| !company.lines.is_empty())
                .and_then(|_| books.maturity(company, free)),
        }
    }

    fn established(&self) -> bool {
        let c = self.company;
        c.loans == 0
            && c.owed.is_empty()
            && self.books.earning > 0
            && c.lines.iter().any(|l| {
                !l.vehicles.is_empty()
                    && l.problems == 0
                    && l.profit > 0
                    && l.recent.is_some_and(|p| p > 0)
            })
    }

    pub(super) fn funds(&self, estimate: econ::Estimate, round: f64) -> bool {
        self.funds_after(estimate, round, 0.5 * round)
    }

    /// A fare earned after the bank collects cannot pay that instalment.
    /// Include a full billing month in case the debit comes first.
    pub(super) fn pays_in_time(&self, e: econ::Estimate, first: f64) -> bool {
        self.maturity.as_ref().is_none_or(|m| {
            let wait = self.build_seconds + first + f64::from(self.company.month) / 1_000.0;
            m.permits(m.contribution(e.capital, e.running, e.income, wait))
        })
    }

    /// A loan debit can land between the station and depot orders.
    /// They are priced together but the second build must still pass
    /// after the company view advances by a month.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn funds_trucks(
        &self,
        mut estimate: econ::Estimate,
        quote: TruckQuote,
        both: bool,
    ) -> bool {
        if both {
            estimate.capital += self
                .books
                .owing
                .saturating_sub(self.books.earning.min(0))
                .max(0) as f64;
        }
        self.funds_after(
            estimate,
            quote.road.round(quote.truck),
            quote.first_delivery(),
        )
    }

    /// Before sharing opening costs, finance both buses, the works
    /// and one year of bills without a single ticket. For a new garage
    /// require the routes to cover the borrowing cost too. A substitute
    /// for the first town bus can use at most that bus's own budget.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    fn shared_depot_limit(
        &self,
        first: Service,
        second: Service,
        local: Option<econ::Runs>,
    ) -> Option<i64> {
        let (months, payment) = match &self.company.owed[..] {
            [loan] if loan.payment > 0 && loan.months_left > 12 => {
                (f64::from(loan.months_left), loan.payment as f64)
            }
            [] if self.company.loans == 0 => (12.0, 0.0),
            _ => return None,
        };
        let (a, b) = (first.estimate, second.estimate);
        // Each service already pays for its own bus and outside
        // stop. Pool only what is left over those commitments. One
        // common garage and one central stop need not be split 50:50.
        let spoke = Works::road(self.company, 1, false);
        let hub = Works::road(self.company, 1, true);
        let required =
            |e: econ::Estimate| LINE_PROFIT_LEAST.max((e.capital - spoke.capital) / PAYBACK_MOST);
        let profit = a.profit() + b.profit() - hub.annual;
        if profit < required(a) + required(b) {
            return None;
        }
        // Open the stronger branch first. It must pay all the common
        // bills even if the second road is lost before construction.
        let lead = if b.profit() > a.profit() {
            second
        } else {
            first
        };
        let mut alone = lead.estimate;
        alone.capital += hub.capital;
        alone.running += hub.annual;
        let margin = local.map_or(LINE_PROFIT_LEAST, |bus| {
            bus.running.max(bus.price / (3.0 * PAYBACK_MOST))
        });
        if alone.profit() < margin || !self.funds(alone, lead.round) {
            return None;
        }
        let capital = a.capital + b.capital + hub.capital;
        let reserve = self.uncommitted
            - capital
            - a.running
            - b.running
            - hub.annual
            - 12.0 * payment.max(self.books.month_of_bills(self.company) as f64);
        let room = if let Some(bus) = local {
            // Easy was going to buy one bus, two stops and a garage
            // anyway. Only substitute at the same or a lower price.
            // Never use expected fares for construction or for
            // a more expensive garage.
            if a.capital.max(b.capital) > bus.price + spoke.capital {
                return None;
            }
            if months < PAIR_MONTHS {
                // The two branches must earn the entire fee before
                // maturity even allowing a year to open. Both buses
                // and the fee must fit in the usual payback period
                // after that opening year.
                let [loan] = &self.company.owed[..] else {
                    return None;
                };
                let terms = &loan.terms;
                let fee = money::term_fee(terms);
                let buses = a.capital + b.capital - 2.0 * spoke.capital;
                if !money::Books::complete_terms(self.company)
                    || terms.duration < 36 * i64::from(self.company.month)
                    || money::payment(terms, self.company.month).is_none()
                    || fee > buses
                    || profit * (months - 12.0) / 12.0 <= fee
                {
                    return None;
                }
                // If interest costs at most one bus, allow for an
                // early start. Count only the part of the opening
                // year left after two builds, BOTH full rounds and
                // another bank debit. Never spend the expected fares.
                let extra = if fee <= bus.price {
                    let month = f64::from(self.company.month) / 1_000.0;
                    let elapsed = (terms.duration as f64 / 1_000.0 - months * month).max(0.0);
                    let back = 2.0 * self.build_seconds + first.round.max(second.round);
                    (1.0 - (elapsed + back + month) / econ::YEAR).max(0.0)
                } else {
                    0.0
                };
                if profit * (PAYBACK_MOST + extra) < buses + fee {
                    return None;
                }
            }
            0.0
        } else {
            reserve + (months - 12.0) * (profit / 12.0 - payment)
        };
        let extra = reserve
            .min(room)
            .min(self.spendable / CAPITAL_MARGIN - capital)
            .min(3.0 * PAYBACK_MOST * profit - capital);
        (extra >= 0.0).then(|| (Works::road(self.company, 0, true).capital + extra).floor() as i64)
    }

    fn funds_after(&self, estimate: econ::Estimate, round: f64, first_seconds: f64) -> bool {
        estimate.capital <= self.spendable
            && estimate.capital + self.reserve(estimate, round, first_seconds) <= self.uncommitted
    }

    fn reserve(&self, estimate: econ::Estimate, round: f64, first_seconds: f64) -> f64 {
        opening_reserve(
            estimate,
            round,
            first_seconds,
            self.build_seconds,
            self.max_gap,
        )
        .reserve_with(self.company, self.books)
    }

    /// A quote for building on a difficult site may exceed the
    /// open-ground estimate. Until receipts cover the bank, check
    /// the premium before paying for the stops. Each extra dollar
    /// comes out of every later balance, including the first fare.
    #[allow(clippy::cast_possible_truncation)]
    fn branch_depot_limit(&self, works: Works, service: Service) -> Option<i64> {
        if self.company.lines.is_empty() || self.company.owed.is_empty() || self.books.covered() {
            return None;
        }
        let e = service.estimate;
        let first = service.round * 0.5;
        let reserve = self.reserve(e, service.round, first);
        let mut extra = works
            .recoverable(e)
            .min(self.spendable / CAPITAL_MARGIN)
            .min(self.uncommitted - reserve)
            - e.capital;
        if let Some(m) = &self.maturity {
            let wait = self.build_seconds + first + f64::from(self.company.month) / 1_000.0;
            let receipts = m.contribution(e.capital, e.running, e.income, wait);
            extra = m.margins(receipts).fold(extra, f64::min);
        }
        let depot = Works::road(self.company, 0, true).capital;
        Some((depot + extra.max(0.0)).floor() as i64)
    }
}

pub(super) fn opening_reserve(
    estimate: econ::Estimate,
    round: f64,
    first_seconds: f64,
    build_seconds: f64,
    max_gap: f64,
) -> money::Opening {
    let interval = round / f64::from(estimate.vehicles.max(1));
    money::Opening {
        build_seconds,
        first_seconds,
        round_seconds: interval,
        annual_fares: estimate.income,
        annual_running: estimate.running,
        vehicles: estimate.vehicles,
        departure_gap: interval.min(max_gap),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Decline {
    Path,
    Cash,
}

impl Market {
    fn direct(people: f64, distance: f64, works: Works) -> Self {
        Self {
            people,
            distance,
            works,
            trial_share: None,
            district: false,
            dispatch_metres: 0.0,
            bid: BusBid::Standard,
            priority: 1.0,
        }
    }

    fn all_fares(self) -> f64 {
        econ::passenger_rides(self.people, self.trial_share.unwrap_or(BUS_SHARE))
            * self.distance
            * econ::PASSENGER_FARE
    }

    /// A paying service cannot earn more than all the fares,
    /// or cost less than one vehicle plus the new works.
    fn worth_ceiling(self, bus: econ::Runs) -> f64 {
        econ::worth(
            self.all_fares() - (bus.running + self.works.annual),
            bus.price + self.works.capital,
        )
    }

    fn dispatch_seconds(self, bus: econ::Runs) -> f64 {
        if self.dispatch_metres > 0.0 {
            bus.way(self.dispatch_metres)
        } else {
            0.0
        }
    }

    /// The best general bus is not always the cheapest way to serve
    /// these passengers. Compare the actual timetable and first receipts
    /// for each available model, both before and after the road check.
    #[allow(clippy::cast_precision_loss)]
    fn bid(
        self,
        brain: &Brain,
        legs: [u32; 2],
        limit: u32,
        budget: &Budget<'_>,
        preview: bool,
    ) -> Result<Service, Decline> {
        let easy = brain.profile.difficulty == AiDifficulty::Easy;
        let mut best = None;
        let mut best_score = f64::NEG_INFINITY;
        let on_credit = !easy && !budget.company.owed.is_empty() && !budget.books.covered();
        // A small gap at two existing stops can qualify on a
        // light bus alone. Keep the same ceiling when the actual
        // road or the drive from the garage changes the ranking.
        let light_only = match self.bid {
            BusBid::Shared { transfer: true } if self.people < f64::from(RIVAL_GAP) * 0.5 => {
                let riders = econ::passenger_rides(self.people, BUS_SHARE);
                brain
                    .seen_bus
                    .filter(|usual| riders < usual.capacity)
                    .map(|usual| (riders, usual.price))
            }
            _ => None,
        };
        let fast_start = easy
            && preview
            && budget.company.lines.is_empty()
            && budget.company.owed.len() == 1
            && has_prices(budget.company)
            && brain.two_orders_take_a_month(budget.company);
        let mut decline = Decline::Path;
        for i in 0..brain.bus_models.len().max(1) {
            let model = brain.bus_models.get(i);
            let mut bus = model.map_or(brain.seen_bus.unwrap_or(BUS_RECKONED), road_runs);
            if self.district {
                bus.capacity = bus.capacity.min(f64::from(TOWN_RIDERS));
            }
            if easy
                && !self.district
                && self.distance > brain.profile.cargo_most
                && ((!preview && legs.contains(&0))
                    || !brain.regional_bus(self.distance, bus, legs))
            {
                continue;
            }
            if light_only.is_some_and(|(seats, price)| bus.capacity > seats || bus.price >= price)
                || self.dispatch_seconds(bus) > econ::YEAR * 0.4
            {
                continue;
            }
            let limit = if self.trial_share.is_some() { 1 } else { limit };
            let mut view = self;
            // At a price over the 50% margin, require the bus to
            // earn its keep with two thirds of forecast riders.
            if budget.discount_demand
                && brain
                    .seen_bus
                    .is_some_and(|b| bus.price > CAPITAL_MARGIN * b.price)
            {
                view.people *= 2.0 / 3.0;
            }
            // Only prune against a funded offer. Waiting for fares
            // can only reduce a paying service's score. Easy uses
            // its own price test.
            if !easy && best.is_some() && view.worth_ceiling(bus) <= best_score {
                continue;
            }
            let Some(service) = view.service(bus, legs, limit, !easy) else {
                continue;
            };
            if self.trial_share.is_some() && budget.uncommitted < 2.0 * service.estimate.capital {
                decline = Decline::Cash;
                continue;
            }
            let funded = if easy {
                if preview {
                    // A long ride may pass the capital test but
                    // miss the bank's next payments. Waiting for
                    // another survey then costs two more months.
                    // Check the direct trip now. The road quote
                    // still has to cover the actual wait below.
                    (service.estimate.capital * CAPITAL_MARGIN <= budget.spendable
                        && (!fast_start || budget.funds(service.estimate, service.round)))
                    .then_some(service)
                } else {
                    budget
                        .funds_after(
                            service.estimate,
                            service.round,
                            self.dispatch_seconds(bus) + 0.5 * service.round,
                        )
                        .then_some(service)
                }
            } else {
                view.funded(bus, legs, service, budget)
            };
            let funded = funded.filter(|s| {
                budget.pays_in_time(s.estimate, self.dispatch_seconds(bus) + s.round * 0.5)
            });
            let Some(mut checked) = funded else {
                decline = Decline::Cash;
                continue;
            };
            // Compare models serving this pair over the usual payback
            // period. While the bank takes more than the lines earn,
            // include the wait for the first receipt. This can break
            // a near tie without crediting faster buses for new riders
            // or letting an unprofitable offer past the funding check.
            // Competition or a fast clock can limit Easy to one
            // bus on credit. That bus can recover a modest premium
            // from extra trips. Require demand at both ends
            // and keep to ordinary buses. A price twice as high is
            // already the cost of a second bus. For other services
            // keep the cheapest model that covers all the bills.
            let mut score = if !easy {
                checked.estimate.worth()
            } else if matches!(self.bid, BusBid::BusyReturn { .. })
                && limit == 1
                && budget.company.owed.len() == 1
                && brain
                    .seen_bus
                    .is_some_and(|light| bus.price <= 2.0 * light.price)
            {
                // Our first bus is the only source of receipts,
                // even if there are other companies on the map.
                // The last leg's fares may still be aboard at
                // the recovery deadline.
                let e = checked.estimate;
                let outstanding = if budget.company.lines.is_empty() {
                    e.income * 0.5 * checked.round / econ::YEAR
                } else {
                    0.0
                };
                e.profit() * PAYBACK_MOST - bus.price - outstanding
            } else {
                -bus.price
            };
            if on_credit {
                let first = self.dispatch_seconds(bus) + checked.round * 0.5;
                score /= 1.0 + first / (PAYBACK_MOST * econ::YEAR);
            }
            // Against an existing service, a long wait gives the
            // other operator time to pick up our passengers. Hard
            // prices a missed departure on a new network. For a
            // second line connecting to the first while the bank is
            // waiting, allow a missed connection in each direction.
            // Count only direct fares, even at a transfer stop.
            if let BusBid::Shared { transfer } = self.bid {
                let interval = checked.round / f64::from(checked.estimate.vehicles);
                let wait = match budget.company.lines.len() {
                    1 if transfer && !budget.company.owed.is_empty() => 2.0 * interval,
                    0 | 1 => interval,
                    _ => interval * 0.5,
                };
                score /= 1.0 + wait / econ::YEAR;
                // With a rival already on this link the return
                // journey can be lost separately. Until two lines
                // are running, price that interval too. Keep this
                // risk in the comparison between vehicles only.
                if on_credit && brain.competing && budget.company.lines.len() <= 1 {
                    score /= 1.0 + interval / econ::YEAR;
                }
            }
            if score > best_score {
                checked.model = model.map(|_| i);
                best = Some(checked);
                best_score = score;
            }
        }
        let first = best.ok_or(decline)?;
        // A second departure can neither justify a loan nor win the
        // bid. It gets a separate check on the actual road, after
        // the first bus has qualified on its own.
        if !preview
            && limit == 1
            && let BusBid::BusyReturn {
                only_route: Some(quieter),
            } = self.bid
            && let Some(bus) = first.model.and_then(|i| brain.bus_models.get(i))
            && brain.opening_limit() >= 2
            && let Some(both) = self.second_departure(road_runs(bus), quieter, legs, budget)
        {
            return Ok(Service {
                model: first.model,
                ..both
            });
        }
        Ok(first)
    }

    /// Two orders may cost Easy a loan month. Require two loads in
    /// each direction and keep a year of bills before any tickets.
    #[allow(clippy::cast_precision_loss)]
    fn second_departure(
        self,
        bus: econ::Runs,
        quieter: u32,
        legs: [u32; 2],
        budget: &Budget<'_>,
    ) -> Option<Service> {
        let c = budget.company;
        let [loan] = &c.owed[..] else {
            return None;
        };
        if self.trial_share.is_some()
            || legs.contains(&0)
            || !c.lines.is_empty()
            || !c.depots.is_empty()
            || !c.stations.is_empty()
            || !money::Books::complete_terms(c)
            || loan.months_left <= 12
            || econ::passenger_rides(f64::from(quieter), BUS_SHARE) < 2.0 * bus.capacity
        {
            return None;
        }
        // Apply the weaker demand to both directions for the
        // additional bus's payback and all funding checks.
        let market = Market {
            people: self.people.min(2.0 * f64::from(quieter)),
            ..self
        };
        let both = market.service(bus, legs, 2, true)?;
        let e = both.estimate;
        let bills = money::Books::bills_before_fares(c)[11] as f64;
        (e.vehicles == 2
            && e.capital * CAPITAL_MARGIN <= budget.spendable
            && e.capital + e.running + bills <= budget.uncommitted
            && budget.funds(e, both.round))
        .then_some(both)
    }

    /// A one-bus start earns less and has longer payment gaps. Reprice
    /// both before trying it. Never credit the unbought buses' fares.
    fn funded(
        self,
        bus: econ::Runs,
        legs: [u32; 2],
        mut service: Service,
        budget: &Budget<'_>,
    ) -> Option<Service> {
        loop {
            let e = service.estimate;
            if e.capital * CAPITAL_MARGIN <= budget.spendable
                && budget.funds_after(
                    e,
                    service.round,
                    self.dispatch_seconds(bus) + 0.5 * service.round,
                )
            {
                return Some(service);
            }
            if e.vehicles <= 1 {
                return None;
            }
            service = self.service(bus, legs, e.vehicles - 1, true)?;
        }
    }

    /// A detour consumes time on each side independently. An unknown
    /// return distance (zero) cannot cancel a known outward detour.
    fn service(self, bus: econ::Runs, legs: [u32; 2], limit: u32, trim: bool) -> Option<Service> {
        let road = econ::Road::new(self.distance, legs);
        if !road.bus_reaches(bus) {
            return None;
        }
        let round = road.round(bus);
        let price = |n| {
            let mut e = road.passengers(
                self.people,
                self.trial_share.unwrap_or(BUS_SHARE),
                bus,
                n,
                self.works.capital,
            );
            e.running += self.works.annual;
            e
        };
        let mut estimate = price(limit);
        // Rounding up a fraction of a load can turn a profitable line
        // into one that cannot pay for itself. Every full bus has the
        // same marginal revenue. Only the last one may be partly filled.
        if trim && estimate.vehicles > 1 {
            let lean = price(estimate.vehicles - 1);
            if (estimate.profit() - lean.profit()) * PAYBACK_MOST < bus.price {
                estimate = lean;
            }
        }
        self.works.pays(estimate, bus).then_some(Service {
            legs,
            estimate,
            round,
            model: None,
        })
    }
}

/// A road depot may meet a street without reaching this route.
/// Return the index in this survey and whether to start at the far
/// end. Only a passenger route can be reversed.
pub(super) fn garage(
    c: &AiCompany,
    at: Pos,
    other: Option<Pos>,
    reach: f64,
    skip: Option<usize>,
) -> Option<(usize, bool)> {
    c.depots
        .iter()
        .enumerate()
        .filter(|(i, d)| Some(*i) != skip && d.connected && d.file.as_str() == place::ROAD_DEPOT)
        .map(|(i, d)| {
            let origin = P::of(d.at);
            let near = origin.flat_distance(P::of(at));
            let far = other.map_or(f64::INFINITY, |b| origin.flat_distance(P::of(b)));
            (i, near.min(far), far < near)
        })
        .filter(|(_, metres, _)| *metres <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _, flip)| (i, flip))
}

// The game searches for street nodes within 200 m of each place.
// Where the circles overlap even a zero-edge result is possible.
// Ask whether the entrance can reach the next stop in that case.
// The ordinary service still has to work in both directions.
pub(super) const OVERLAP: f64 = 400.0;
const MAX_APPROACH: f64 = 4_500.0;
/// Search radius before measuring the actual drive out of town.
pub(super) const REGIONAL_DEPOT: f64 = 3_500.0;

pub(super) fn approach(depot: &AiDepot, [a, b]: [Pos; 2]) -> (Pos, Pos) {
    let from = depot.entrance.unwrap_or(depot.at);
    let to = if P::of(from).flat_distance(P::of(a)) <= OVERLAP {
        b
    } else {
        a
    };
    (from, to)
}

pub(super) fn approach_metres(
    depot: &AiDepot,
    at: Pos,
    route: &AiRoute,
    factor: f64,
) -> Option<f64> {
    if !route.connected || route.edges == 0 || route.length == 0 {
        return None;
    }
    let from = P::of(depot.entrance.unwrap_or(depot.at));
    let distance = from.flat_distance(P::of(at));
    if distance <= OVERLAP {
        // The measured distance includes the whole service in this case.
        return Some(distance.max(1.0));
    }
    let metres = distance.max(f64::from(route.length) * factor);
    (metres <= MAX_APPROACH).then_some(metres)
}

#[derive(Clone, Debug)]
enum Link {
    Towns(Box<(AiTown, AiTown)>),
    District(Box<AiTown>, [Pos; 2]),
}

impl Link {
    fn ends(&self) -> [Pos; 2] {
        match self {
            Self::Towns(pair) => [pair.0.pos, pair.1.pos],
            Self::District(_, ends) => *ends,
        }
    }

    fn key(&self) -> u32 {
        match self {
            Self::Towns(pair) => bus_pair_key(pair.0.id, pair.1.id),
            Self::District(town, _) => town.id.0,
        }
    }
}

#[derive(Clone, Debug)]
struct Candidate {
    link: Link,
    market: Market,
    score: f64,
    // If the road to an interchange fails, price a local depot again
    // with the same stops. None forbids the extra building on credit.
    dispatch: Option<AiDepot>,
    // At most one other drive to either end before quoting new works.
    alternate: Option<(AiDepot, bool)>,
    local: Option<Works>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Search {
    pending: VecDeque<Candidate>,
    best: Option<(Candidate, Service)>,
    shared: bool,
    /// Only the survey that chose a route can prompt an early
    /// look for the next one. Consume the hint once after dispatch.
    pub(super) extension: bool,
}

impl Search {
    pub(super) fn question(&self, returning: bool) -> Option<AiQuestion> {
        let next = self.pending.front()?;
        let [a, b] = next.link.ends();
        if let Some(depot) = &next.dispatch
            && next.market.dispatch_metres == 0.0
        {
            let (from, to) = approach(depot, [a, b]);
            return Some(AiQuestion::BusRoute { from, to });
        }
        let (from, to) = if returning { (b, a) } else { (a, b) };
        Some(AiQuestion::BusRoute { from, to })
    }
}

impl Brain {
    /// The new driver can start with an older memo than the last
    /// assignment. Recover working links from the company's public
    /// passenger stops. Only count a stop that belongs to a single
    /// catchment. A path via transfers is not a direct service.
    fn operating_pairs(&self, c: &AiCompany, towns: &[AiTown]) -> (BTreeSet<u32>, bool) {
        if c.lines.is_empty() {
            return (BTreeSet::new(), false);
        }
        let mut at = BTreeMap::new();
        for station in c
            .stations
            .iter()
            .filter(|s| s.ends.is_empty() && s.terminals >= 2)
        {
            let p = P::of(station.pos);
            let mut near = towns.iter().filter(|t| {
                t.centres
                    .iter()
                    .any(|&centre| p.flat_distance(P::of(centre)) <= tpf3mp_bridge::ai::TOWN_REACH)
            });
            if let Some(t) = near.next()
                && near.next().is_none()
            {
                at.insert(station.id.0, t);
            }
        }
        let mut pairs = BTreeSet::new();
        let mut contested = false;
        for line in c
            .lines
            .iter()
            .filter(|l| !l.vehicles.is_empty() && self.kind_of(l) == Kind::Bus)
        {
            for (i, s) in line.stops.iter().enumerate() {
                if let Some(&a) = at.get(&s.0) {
                    for &b in line.stops[..i].iter().filter_map(|s| at.get(&s.0)) {
                        if a.id != b.id {
                            pairs.insert(bus_pair_key(a.id, b.id));
                            if c.lines.len() == 1 && line.stops.len() == 2 {
                                contested = rival_lines(a, b) > 0;
                            }
                        }
                    }
                }
            }
        }
        (pairs, contested)
    }

    /// Keep a record only for our own vehicles, and never an old price.
    pub(super) fn close_catalogue(&mut self, c: &AiCompany) {
        let ours: BTreeSet<_> = c.vehicles.iter().map(|v| v.model.as_str()).collect();
        self.old_buses
            .retain(|name, _| ours.contains(name.as_str()));
        for m in self.bus_models.drain(..) {
            if usable_road(&m) && ours.contains(m.model.as_str()) {
                self.old_buses
                    .insert(m.model.as_str().to_owned(), (m.capacity, m.speed));
            }
        }
    }

    fn bus_fleet(&self, c: &Report, line: &AiLine, models: &[AiModel]) -> Option<Fleet> {
        let mut fleet = Fleet::default();
        for v in c.on(line) {
            if v.idle || !line.vehicles.contains(&v.id) {
                continue;
            }
            let Some((seats, speed)) = models
                .iter()
                .find(|m| m.model == v.model && usable_road(m))
                .map(|m| (m.capacity, m.speed))
                .or_else(|| self.old_buses.get(v.model.as_str()).copied())
            else {
                continue;
            };
            fleet.smallest = Some(seats.min(fleet.smallest.unwrap_or(seats)));
            fleet.pace = Some(speed.min(fleet.pace.unwrap_or(speed)));
            fleet.fastest = fleet.fastest.max(speed);
            fleet.seats = fleet.seats.checked_add(seats)?;
            fleet.largest = fleet.largest.max(seats);
            fleet.known += 1;
        }
        Some(fleet)
    }

    /// A second bus can meet demand on the return trip. Before
    /// sending more, take care if the whole business depends on
    /// this line. With fewer than two full rounds per bus in a
    /// year's receipts, one busy departure can be misleading.
    /// Require either enough people to fill the existing fleet or
    /// a queue that survived an entire round.
    fn wait_for_queue(&self, c: &AiCompany, line: &AiLine, fleet: &Fleet) -> bool {
        self.competing
            && c.lines.len() == 1
            && line.vehicles.len() >= 2
            && 2.0 * f64::from(line.round) > econ::YEAR
            && has_prices(c)
            && (fleet.known != line.vehicles.len()
                || line.waiting < fleet.seats
                    && self
                        .sustained_queue(line)
                        .is_none_or(|n| n < fleet.largest.saturating_mul(2)))
            && bus_ends(c, line).is_none_or(|[a, b]| a.flat_distance(b) >= INTERCITY_FROM)
    }

    /// The line reports the current fleet's timetable. A cheaper
    /// bus may take longer. For a mixed fleet use the fastest
    /// existing bus as the reference to avoid promising an early
    /// arrival. Never shorten the wait for a faster new bus.
    pub(super) fn relief_round(&self, c: &Report, line: &AiLine, bus: econ::Runs) -> Option<f64> {
        let fleet = self.bus_fleet(c, line, &self.bus_models)?;
        if fleet.known != line.vehicles.len() || self.wait_for_queue(c, line, &fleet) {
            return None;
        }
        let round = f64::from(line.round);
        let driving = (round - econ::ROAD_ROUND).max(0.0);
        Some(round + driving * (f64::from(fleet.fastest) / bus.speed - 1.0).max(0.0))
    }

    /// A directional peak can fill the outward bus even when the
    /// return pulls the line's average below the usual threshold.
    /// Keep a full round of evidence before trying another departure.
    pub(super) fn observe_bus_queues(&mut self, c: &super::Report) {
        if c.loans != 0 || !c.owed.is_empty() || c.infrastructure.is_none() {
            self.bus_queues.clear();
            return;
        }
        let mut last = std::mem::take(&mut self.bus_queues);
        for l in c.lines.iter() {
            let at_limit = l.vehicles.len() == usize::from(self.profile.buses_most);
            if l.waiting == 0
                || (at_limit && (!self.full(l) || l.stops.len() != 2))
                || (!at_limit && self.profile.difficulty == AiDifficulty::Easy)
                || l.load < 50
                || l.vehicles.len() < 2
                || l.vehicles.len() > usize::from(self.profile.buses_most)
                || l.problems != 0
                || l.round == 0
                || l.profit <= 0
                || l.income.is_none()
                || self.kind_of(l) != Kind::Bus
            {
                continue;
            }
            // Starting on a queue of one would remember that low
            // figure forever on a service whose demand keeps growing.
            if let Some(f) = self.bus_fleet(c, l, &self.bus_models)
                && l.waiting < f.largest.saturating_mul(2)
            {
                continue;
            }
            // Model offers expire on New Year's Day. Count the
            // queue in the meantime, price only a fresh catalogue.
            let Some(age) = c.on(l).map(|v| v.age).min() else {
                continue;
            };
            if f64::from(age) * econ::YEAR / 12.0 < f64::from(l.round) {
                continue;
            }
            let mut queue = last
                .remove(&l.id.0)
                .filter(|q| {
                    q.fleet[..] == l.vehicles[..]
                        && q.stops[..] == l.stops[..]
                        && age >= q.age
                        && l.waiting >= q.waiting
                })
                .unwrap_or_else(|| BusQueue {
                    stops: l.stops.to_vec(),
                    fleet: l.vehicles.to_vec(),
                    age,
                    waiting: l.waiting,
                    ready: false,
                });
            // A whole month can be rounding at the two observations.
            let elapsed = f64::from((age - queue.age).saturating_sub(1)) * econ::YEAR / 12.0;
            queue.ready = elapsed >= f64::from(l.round);
            self.bus_queues.insert(l.id.0, queue);
        }
    }

    pub(super) fn backlogged(&self, l: &AiLine) -> bool {
        self.sustained_queue(l).is_some()
    }

    fn sustained_queue(&self, line: &AiLine) -> Option<u32> {
        let q = self.bus_queues.get(&line.id.0)?;
        (q.ready && !self.bus_models.is_empty() && line.recent? > 0)
            .then_some(q.waiting.min(line.waiting))
    }

    /// A quiet stop after departure need not mean a smaller or
    /// slower replacement can still carry the paying passengers.
    /// Compare a fresh bus of the current type with the ordinary
    /// replacement, using receipts and the measured round.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn keep_bus<'a>(
        &self,
        line: &AiLine,
        vehicle: VehicleId,
        usual: &AiModel,
        models: &'a [AiModel],
    ) -> Option<BusRenewal<'a>> {
        let c = self.company.as_ref()?;
        let round = f64::from(line.round);
        let only_bus = self.profile.difficulty == AiDifficulty::Hard
            && self.competing
            && line.vehicles.len() == 1;
        let on_credit = only_bus && c.owed.len() == 1 && money::Books::complete_terms(c);
        // A lightly loaded double-decker may still be carrying
        // more passengers than the cheapest replacement can move.
        // On Hard look for an intermediate size when there are two
        // other working routes to support the service and no debt.
        let supported = only_bus && c.loans == 0 && c.owed.is_empty() && c.lines.len() >= 3;
        let minimum_load = if on_credit || supported {
            self.profile.remove_below
        } else {
            50
        };
        let easy = self.profile.difficulty == AiDifficulty::Easy;
        if (easy && line.vehicles.len() != 1)
            || !has_prices(c)
            || line.problems > 0
            || line.profit <= 0
            || line.load < minimum_load
            || round <= econ::ROAD_ROUND
            || line.stops.len() != 2
        {
            return None;
        }
        let [a, b] = bus_ends(c, line)?;
        let d = a.flat_distance(b);
        if d < INTERCITY_FROM {
            return None;
        }
        let current = c.on(line).find(|v| v.id == vehicle && !v.idle)?;
        let old = models
            .iter()
            .find(|m| m.model == current.model && usable_road(m))?;
        if old.price <= usual.price {
            return None;
        }
        let fleet = self.bus_fleet(c, line, models)?;
        if fleet.known != line.vehicles.len() || fleet.pace != Some(old.speed) {
            return None;
        }

        // Stop time stays fixed. Count every spare seat on the other
        // buses before crediting fares at risk on this one.
        let drive = (round - econ::ROAD_ROUND) * f64::from(old.speed) / f64::from(usual.speed);
        let capacity = f64::from(usual.capacity) * round / (drive + econ::ROAD_ROUND);
        let spare = fleet.spare(line);
        let drop = f64::from(old.capacity) - capacity;
        if drop <= 0.0 {
            return None;
        }
        let lost = (drop - spare).max(0.0);
        let mut seat_years = lost * PAYBACK_MOST;
        // Two buses bought together can both be due within the
        // payback period. Do not promise the same spare seats
        // twice. Count the second loss only from its renewal and
        // only up to the seats this purchase could protect.
        if fleet.known == 2
            && old.lifespan > 0
            && let Some(other) = c.on(line).find(|v| v.id != vehicle)
            && other.model == old.model
            && other.age > 0
            && other.worn > 0
        {
            let remaining = self.profile.replace_at.saturating_sub(other.worn);
            let years = f64::from(old.lifespan) / econ::YEAR;
            let wait = (years * f64::from(remaining) / 100.0).min(PAYBACK_MOST);
            let both = (2.0 * drop - spare).clamp(0.0, drop);
            seat_years += (both - lost) * (PAYBACK_MOST - wait);
        }
        let paying = f64::from(fleet.seats) - spare;
        // After repayment, protect a sole route at risk of losing
        // its annual round. With two paying branches the same delay
        // can also cost a connection. Check for two rounds a year,
        // but never add hypothetical transfer fares to the budget.
        let slower_round = drive + econ::ROAD_ROUND;
        // Easy may wait to keep its annual round. In competition
        // even a shorter round can be worth protecting if paying
        // riders already fill the cheaper model at the old pace.
        // If a round already takes more than a year, require a full
        // bus and a queue covering every seat at risk. Count lost
        // seats only when deciding whether to wait for fares.
        let may_wait = easy
            && (slower_round > econ::YEAR
                || self.competing && slower_round > round && paying >= f64::from(usual.capacity))
            && (round <= econ::YEAR || self.full(line) && f64::from(line.waiting) >= drop)
            && c.lines.len() == 1
            && c.vehicles.len() == 1
            && c.owed.is_empty()
            && c.loans == 0
            && c.infrastructure.is_some_and(|i| line.profit > i.annual);
        if easy && !self.competing && !may_wait {
            return None;
        }
        let long_gap = only_bus
            && c.loans == 0
            && c.owed.is_empty()
            && match c.lines.len() {
                1 => {
                    slower_round > econ::YEAR
                        && c.infrastructure.is_some_and(|i| line.profit > i.annual)
                }
                2 => {
                    2.0 * slower_round > econ::YEAR
                        && c.lines.iter().any(|other| {
                            other.id != line.id
                                && other.problems == 0
                                && other.profit > 0
                                && !other.vehicles.is_empty()
                                && self.kind_of(other) == Kind::Bus
                                && other.stops.len() == 2
                                && other.stops.iter().any(|s| line.stops.contains(s))
                        })
                        && money::Books::of(c).earning > 0
                }
                _ => false,
            };
        // With rivals, losing the annual round can cost Easy
        // passengers even when there are spare seats. Price that
        // risk only on its sole bus, when it can buy now, keep
        // a year of bills and cover the premium from current
        // earnings after paying for its stops and garage.
        let annual_gap = may_wait
            && self.competing
            && round <= econ::YEAR
            && slower_round > econ::YEAR
            && self.spendable() >= old.price
            && c.infrastructure.is_some_and(|i| {
                i.annual >= 0
                    && (line.profit - i.annual) as f64 * PAYBACK_MOST
                        >= (old.price - usual.price) as f64
                    && c.money
                        .saturating_sub(self.committed())
                        .saturating_sub(old.price)
                        .saturating_sub(i.annual)
                        >= old.running
            });
        if (on_credit || long_gap || annual_gap) && usual.speed < old.speed {
            // A slower bus can leave enough seats but fewer
            // chances to beat a rival to the stop. Price the share
            // of paid trips exposed by that drop. The same rider
            // can also lose a seat. Count that fare only once.
            let fewer = 1.0 - round / slower_round;
            seat_years = seat_years.max(paying * fewer * PAYBACK_MOST);
        }
        if seat_years <= 0.0 || paying <= 0.0 {
            return None;
        }
        let receipts =
            (line.income? as f64 / paying).min(2.0 * econ::YEAR / round * d * econ::PASSENGER_FARE);
        let extra = seat_years * receipts - (old.running - usual.running) as f64 * PAYBACK_MOST;
        if (on_credit || line.load >= 50) && extra > (old.price - usual.price) as f64 {
            return Some(BusRenewal {
                model: old,
                may_wait: may_wait || supported,
            });
        }
        // Compare an intermediate model only if the usual bus
        // loses seats and frequency. Cap its useful capacity at
        // the observed timetable, even if its top speed is higher.
        // No extra riders or transfer income in the forecast.
        if !supported
            || lost <= 0.0
            || usual.speed >= old.speed
            || c.lines
                .iter()
                .filter(|l| {
                    l.id != line.id && l.problems == 0 && l.profit > 0 && !l.vehicles.is_empty()
                })
                .take(2)
                .count()
                < 2
        {
            return None;
        }
        let mut best = None;
        let mut best_gain = 0.0;
        let cash = self.spendable();
        for m in models {
            if !usable_road(m)
                || m.speed < old.speed
                || m.price <= usual.price
                || m.price >= old.price
                || m.price > cash
                || m.capacity <= usual.capacity
                || m.capacity >= old.capacity
            {
                continue;
            }
            let saved = lost.min(f64::from(m.capacity) - capacity);
            let value = (saved * receipts - (m.running - usual.running) as f64) * PAYBACK_MOST
                - (m.price - usual.price) as f64;
            if value > best_gain {
                best_gain = value;
                best = Some(BusRenewal {
                    model: m,
                    may_wait: false,
                });
            }
        }
        best
    }

    /// At the fleet limit a worn bus is a chance to offer more seats
    /// without more traffic. Price only seats beyond the usual replacement.
    /// No increase in frequency and at most one extra loaded leg per round.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn larger_bus<'a>(
        &self,
        line: &AiLine,
        usual: &AiModel,
        models: &'a [AiModel],
    ) -> Option<&'a AiModel> {
        let c = self.company.as_ref()?;
        let q = self.bus_queues.get(&line.id.0)?;
        if !q.ready
            || line.vehicles.len() != usize::from(self.profile.buses_most)
            || line.recent? <= 0
            || line.stops.len() != 2
            || !self.full(line)
        {
            return None;
        }
        let [a, b] = bus_ends(c, line)?;
        let d = a.flat_distance(b);
        if d < INTERCITY_FROM {
            return None;
        }
        let fleet = self.bus_fleet(c, line, models)?;
        if fleet.known != line.vehicles.len() || q.waiting < fleet.largest.saturating_mul(2) {
            return None;
        }
        let waiting = (f64::from(q.waiting.min(line.waiting)) - fleet.spare(line)).max(0.0);
        // Cap the fare estimate at half the observed annual receipts
        // per seat. No optimistic revenue from a second busy direction.
        let per_seat = (econ::YEAR / f64::from(line.round) * d * econ::PASSENGER_FARE)
            .min(line.income? as f64 / (2.0 * f64::from(fleet.seats)));
        let budget = Relief::new(self, c);
        let mut best = None;
        let mut gain = 0.0;
        for m in models {
            if !usable_road(m)
                || m.capacity <= usual.capacity
                || m.speed < fleet.pace?
                || m.price > budget.allowance(c.month, f64::from(line.round) * 0.5, m.running)
                || budget.free.saturating_sub(m.price) < budget.shortfall
            {
                continue;
            }
            let seats = waiting.min(f64::from(m.capacity - usual.capacity));
            let extra = seats * per_seat - (m.running - usual.running) as f64;
            let value = extra * PAYBACK_MOST - (m.price - usual.price) as f64;
            if extra > 0.0 && value > gain {
                gain = value;
                best = Some(m);
            }
        }
        best
    }

    /// One more bus for an operating line. Use its measured round and
    /// queue. Faster specifications do not guarantee a shorter trip in
    /// traffic. A slower model might delay vehicles already on the line.
    /// The catalog is only a shortlist. Reprice against the live offer
    /// before ordering, including when a new year has changed the range.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn relief_bus<'a>(
        &self,
        c: &super::Report,
        line: &AiLine,
        models: &'a [AiModel],
        budget: &Relief,
    ) -> Option<(&'a AiModel, f64)> {
        let [a, b] = bus_ends(c, line)?;
        let d = a.flat_distance(b);
        let in_service = self.bus_fleet(c, line, models)?;
        if self.wait_for_queue(c, line, &in_service) {
            return None;
        }
        // A relief bus starts at the garage. It cannot deliver
        // passengers until it has reached the first stop. Price
        // that drive for the speed of each model on offer.
        let approach = if c.infrastructure.is_some() {
            self.bus_approach(c, line, a)?
        } else {
            0.0
        };
        let orders = self.relief_orders(c).as_secs_f64();
        let load = in_service.smallest;
        let intercity = d >= INTERCITY_FROM;
        // The first bus can find a queue left over from opening
        // day, then come back to an empty stop after a rival calls.
        // On its first two routes on credit, Hard needs time for
        // two rounds before treating that as a regular peak. A full
        // bus can still justify relief after the usual single round.
        if intercity
            && line.vehicles.len() == 1
            && self.profile.difficulty == AiDifficulty::Hard
            && self.competing
            && c.loans == 1
            && c.lines.len() <= 2
            && has_prices(c)
            && !self.full(line)
            && !Self::seasoned(c, line, 2.0)
        {
            return None;
        }
        // A below-threshold fleet must justify the extra bus on
        // just one loaded leg. Allow for all the unused seats, and
        // never price the spike above the persistent queue.
        let peak = if line.vehicles.len() > 1 && !self.full(line) {
            if !intercity || in_service.known != line.vehicles.len() {
                return None;
            }
            let baseline = self.sustained_queue(line)?;
            if baseline < in_service.largest.saturating_mul(2) {
                return None;
            }
            Some((f64::from(baseline) - in_service.spare(line)).max(0.0))
        } else {
            None
        };
        let fleet = line.vehicles.len().max(1) as f64;
        let local = line.profit.max(line.recent.unwrap_or(0).saturating_mul(4)) as f64 / fleet;
        let mut best = None;
        for model in models {
            if !usable_road(model) {
                continue;
            }
            let drive = if approach > 0.0 {
                road_runs(model).way(approach)
            } else {
                0.0
            };
            let first = orders + drive + 0.5 * f64::from(line.round);
            if model.price > budget.allowance(c.month, first, model.running) {
                continue;
            }
            // If two buses already run and the year's shortfall would
            // eat through the cash left over, wait for a whole busload.
            // A second bus can establish a service in both directions.
            let seats = load.unwrap_or_default().max(model.capacity);
            if line.vehicles.len() >= 2
                && budget.free.saturating_sub(model.price) < budget.shortfall
                && line.waiting < seats
            {
                continue;
            }
            let net = if intercity {
                if in_service.pace.is_some_and(|p| model.speed < p) {
                    continue;
                }
                // One snapshot for the whole line, at most two loads
                // per round. Never multiply by the existing fleet.
                // The queue is a snapshot. Allow for empty seats on
                // the next arrival, once the line has a bus in each
                // direction. Only count the smallest known bus once.
                let unused = if line.vehicles.len() > 1 {
                    f64::from(load.unwrap_or_default())
                        * f64::from(100_u8.saturating_sub(line.load))
                        / 100.0
                } else {
                    0.0
                };
                let seats = f64::from(model.capacity);
                let riders = peak.map_or_else(
                    || (f64::from(line.waiting) - unused).max(0.0).min(2.0 * seats),
                    |left| left.min(seats),
                );
                let fares =
                    riders * econ::YEAR / f64::from(line.round.max(1)) * d * econ::PASSENGER_FARE;
                fares - model.running as f64
            } else {
                // Town loops can fill up at one stop but bring in very
                // little per rider. Use the best of the year and the
                // latest quarter at its annual rate, per working bus.
                local
            };
            if net * PAYBACK_MOST < model.price as f64 {
                continue;
            }
            if let Some(schedule) = &budget.maturity {
                let wait = first + f64::from(c.month) / 1_000.0;
                let costs = model.running as f64;
                let margin = schedule.contribution(model.price as f64, costs, net + costs, wait);
                if !schedule.permits(margin) {
                    continue;
                }
                // A queue smaller than two loads may all be at
                // the far end. If the bus needs other lines to cover
                // its cost at a payment date, keep cash through its
                // return as well. A bus that pays for itself by each
                // deadline can still run on the usual reserve.
                if intercity
                    && self.competing
                    && has_prices(c)
                    && margin.iter().any(|&net| net < 0.0)
                    && load.is_none_or(|seats| line.waiting / 2 < seats)
                    && model.price
                        > budget.allowance(
                            c.month,
                            first + 0.5 * f64::from(line.round),
                            model.running,
                        )
                {
                    continue;
                }
            }
            let score = net / (model.price as f64 + 500_000.0);
            if best.is_none_or(|(_, old)| score > old) {
                best = Some((model, score));
            }
        }
        best
    }

    /// Use the garage for this service, not just the nearest
    /// garage to either stop. The timetable starts after this drive.
    pub(super) fn bus_approach(&self, c: &AiCompany, line: &AiLine, first: P) -> Option<f64> {
        let depot = self.road_depot(c, line)?;
        Some(P::of(depot.entrance.unwrap_or(depot.at)).flat_distance(first))
    }

    pub(super) fn price_relief(&self, line: &AiLine, quote: Option<econ::Runs>) -> bool {
        if line.round == 0 || line.income.is_none() || line.vehicles.is_empty() {
            return false;
        }
        if self.profile.difficulty != AiDifficulty::Easy {
            return true;
        }
        // A proven full load on Easy already gets a cost check that
        // covers the actual time to place the orders. Keep it even
        // where the normal reserve for construction would stop a bus.
        self.company.as_ref().is_some_and(|c| {
            (c.infrastructure.is_some() || c.lines.iter().any(|l| l.vehicles.len() > 1))
                && quote.is_none_or(|bus| self.queue_bills(c, line, bus).is_none())
        })
    }

    /// One working stop does not serve every district. An established
    /// route can send a bus from its garage at the other end. Price
    /// only the trips in this district and verify the drive separately.
    pub(super) fn district_bus(&mut self, towns: &[AiTown], stops: &[Stop]) -> bool {
        if !towns.iter().any(|t| t.local_travel.is_some()) {
            return false;
        }
        let Some(budget) = Budget::new(self) else {
            return false;
        };
        let c = budget.company;
        if !c.owed.is_empty()
            || budget.books.earning <= 0
            || c.infrastructure.is_none_or(|i| i.maintenance_scale == 0)
        {
            return false;
        }
        let mut choices = Vec::new();
        for town in towns {
            let Some(demand) = town.local_travel else {
                continue;
            };
            if town.centres.len() != 3
                || self.memo.served.contains(&town.id.0)
                || self.given_up.iter().any(|(key, _)| *key == town.id.0)
            {
                continue;
            }
            let home = P::of(town.centres[0]);
            let mut serving = stops.iter().filter(|s| {
                s.component.is_some() && s.at.flat_distance(home) <= tpf3mp_bridge::ai::TOWN_REACH
            });
            let Some(hub) = serving.next() else { continue };
            if !hub.transfer || serving.next().is_some() || hub.at.flat_distance(home) > STOP_REUSE
            {
                continue;
            }
            let Some((index, _)) = garage(c, hub.at.pos(), None, REGIONAL_DEPOT, None) else {
                continue;
            };
            for (&to, people) in town.centres.iter().skip(1).zip(demand) {
                let district = P::of(to);
                let distance = home
                    .flat_distance(district)
                    .min(hub.at.flat_distance(district));
                if people == 0
                    || distance < INTERCITY_FROM
                    || stops.iter().any(|s| {
                        s.component.is_some() && s.at.flat_distance(district) <= STOP_REUSE
                    })
                {
                    continue;
                }
                let market = Market {
                    people: f64::from(people),
                    trial_share: Some(BUS_SHARE),
                    district: true,
                    distance,
                    works: Works::road(c, 1, false),
                    dispatch_metres: 0.0,
                    bid: BusBid::Standard,
                    priority: 1.0,
                };
                if let Ok(service) = market.bid(self, [0; 2], 1, &budget, true) {
                    choices.push((
                        service.estimate.worth(),
                        town,
                        hub.at.pos(),
                        to,
                        market,
                        index,
                    ));
                }
            }
        }
        if choices.is_empty() {
            return false;
        }
        choices.sort_by(|x, y| y.0.total_cmp(&x.0));
        let pending = choices
            .into_iter()
            .take(self.road_choices())
            .map(|(score, town, from, to, market, index)| Candidate {
                link: Link::District(Box::new(town.clone()), [from, to]),
                market,
                score,
                dispatch: Some(c.depots[index].clone()),
                // The second garage must reach the same transfer.
                // Reversing the service would change which stop to reuse.
                alternate: garage(c, from, None, REGIONAL_DEPOT, Some(index))
                    .map(|(other, _)| (c.depots[other].clone(), false)),
                local: None,
            })
            .collect();
        self.buses = Search {
            pending,
            best: None,
            extension: false,
            shared: false,
        };
        self.stage = Stage::BusRoad { outward: None };
        true
    }

    /// Easy normally stays inside its trucking radius. A busy
    /// return market can justify a longer trip if no closer quote
    /// pays or the opening has a clear advantage. It cannot
    /// justify an upper-tier loan.
    fn bus_reach(&self, c: &AiCompany, a: &AiTown, b: &AiTown, d: f64) -> bool {
        (INTERCITY_FROM..=self.profile.cargo_most).contains(&d)
            || (self.profile.difficulty == AiDifficulty::Easy
                && has_prices(c)
                && d > self.profile.cargo_most
                && d <= 6_000.0
                && self.seen_bus.is_some_and(|bus| full_both_ways(a, b, bus)))
    }

    /// Outside the local radius, an ordinary bus must complete a
    /// full round within a year, including stops and road detours.
    fn regional_bus(&self, d: f64, bus: econ::Runs, legs: [u32; 2]) -> bool {
        d <= self.profile.cargo_most
            || (self
                .seen_bus
                .is_some_and(|light| bus.price <= 2.0 * light.price)
                && econ::Road::new(d, legs).round(bus) <= econ::YEAR)
    }

    /// Price one isolated passenger market before committing the
    /// garage money. A direct delivery may pay more on the same
    /// opening budget. Both bids still need a two-way road survey.
    pub(super) fn lone_bus_bid(&self, towns: &[AiTown]) -> Option<BusOpening> {
        let c = self.company.as_ref()?;
        if c.loans != 1
            || c.owed.len() != 1
            || !c.lines.is_empty()
            || !c.depots.is_empty()
            || !c.stations.is_empty()
            || !has_prices(c)
            || self.bus_models.is_empty()
            || self.seen_truck.is_none()
            || towns
                .iter()
                .filter(|t| !t.travel.is_empty())
                .nth(2)
                .is_some()
            || !towns
                .iter()
                .any(|t| t.needs.iter().any(|n| n.limit > n.supply))
        {
            return None;
        }
        let pairs = journeys(towns.iter());
        let &[(i, j)] = pairs.as_slice() else {
            return None;
        };
        let (a, b) = (&towns[i], &towns[j]);
        let d = P::of(a.pos).flat_distance(P::of(b.pos));
        if !self.bus_reach(c, a, b, d)
            || a.centres.is_empty()
            || b.centres.is_empty()
            || self.bus_taken(a.id, b.id)
            || (rival_lines(a, b) > 0 && self.profile.difficulty != AiDifficulty::Easy)
        {
            return None;
        }
        let people = self.bus_market(a, b, towns.len(), BusConnection::None);
        if people == 0.0 {
            return None;
        }
        let mut market = Market::direct(people, d, Works::road(c, 2, true));
        if self.profile.difficulty == AiDifficulty::Easy
            && self.seen_bus.is_some_and(|bus| full_both_ways(a, b, bus))
        {
            market.bid = BusBid::BusyReturn { only_route: None };
        }
        let budget = Budget::new(self)?;
        let offer = market
            .bid(self, [0; 2], self.opening_bus_limit(), &budget, true)
            .ok()?;
        Some(BusOpening {
            offer,
            ends: [a.pos, b.pos],
            fares: market.all_fares(),
            spendable: budget.spendable,
            build_seconds: budget.build_seconds,
        })
    }

    /// Can even a direct road pay for a first garage? Competition
    /// leaves us only the usual share of unserved riders. Preserve
    /// the chance to quote two unserved branches sharing a garage
    /// even if neither can afford it alone.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn opening_intercity(
        &self,
        c: &Report,
        report: &BusMarkets,
        loan: Option<(&LoanTerms, i64)>,
    ) -> bool {
        let shared = Works::road(c, 1, false);
        let towns = &report.towns;
        let access = (!c.stations.is_empty()).then(|| self.access(towns, &self.stops(c)));
        let reach = if self.profile.difficulty == AiDifficulty::Easy {
            DEPOT_REACH
        } else {
            REGIONAL_DEPOT
        };
        let garages = (!c.depots.is_empty()).then(|| {
            towns
                .iter()
                .map(|t| garage(c, t.pos, None, reach, None).is_some())
                .collect::<Vec<_>>()
        });
        let mut branches = Vec::new();
        let limit = if self.competing || self.two_orders_take_a_month(c) {
            1
        } else {
            self.opening_limit()
        };
        for &(i, j) in &report.pairs {
            let (a, b) = (&towns[i], &towns[j]);
            let people = self.bus_market(a, b, report.towns.len(), BusConnection::None);
            let d = P::of(a.pos).flat_distance(P::of(b.pos));
            if people == 0.0
                || a.centres.is_empty()
                || b.centres.is_empty()
                || !self.bus_reach(c, a, b, d)
            {
                continue;
            }
            let second_operator = towns.len() == 2
                && self.profile.difficulty == AiDifficulty::Easy
                && rival_lines(a, b) > 0;
            let pays = |works, limit| {
                let market = Market::direct(people, d, works);
                self.bus_models.iter().any(|model| {
                    let bus = road_runs(model);
                    if !self.regional_bus(d, bus, [0; 2]) {
                        return false;
                    }
                    let Some(service) = market.service(bus, [0; 2], limit, true) else {
                        return false;
                    };
                    let Some((terms, payment)) = loan else {
                        return true;
                    };
                    // Before borrowing to share the only link, the
                    // first bus must earn its price and the entire
                    // loan fee after running and facility bills.
                    // Give it a year to open. No second bus or local
                    // connection can contribute to this comparison.
                    if second_operator {
                        let term = terms.duration as f64 / f64::from(c.month.max(1)) / 12.0;
                        let years = term.min(f64::from(model.lifespan) / econ::YEAR);
                        if self
                            .seen_bus
                            .is_none_or(|light| bus.price > 2.0 * light.price)
                            || service.estimate.profit() * (years - 1.0)
                                < bus.price + money::term_fee(terms)
                        {
                            return false;
                        }
                    }
                    let speed = f64::from(self.speed.max(100)) / 100.0;
                    let opening = opening_reserve(
                        service.estimate,
                        service.round,
                        0.5 * service.round,
                        build_time(self, speed),
                        300.0 * speed,
                    );
                    let reserve = opening.starter_reserve(c.month, terms, payment);
                    c.money.saturating_add(terms.amount) as f64
                        >= service.estimate.capital + reserve
                })
            };
            let stops = access
                .as_ref()
                .map_or(2, |v| v[i].first_works + v[j].first_works);
            let reuse = garages.as_ref().is_some_and(|v| v[i] || v[j]);
            if pays(Works::road(c, stops, !reuse).with_idle_sites(c), limit) {
                return true;
            }
            if d <= self.profile.cargo_most && rival_lines(a, b) == 0 && pays(shared, 1) {
                branches.push((i, j, people, d));
            }
        }
        if branches.len() < 2 {
            return false;
        }
        let fits = |terms: &LoanTerms, payment: i64| {
            c.borrowing(terms, payment).is_some_and(|after| {
                self.shared_pair(&Budget::on(self, &after), towns, &branches)
                    .is_some()
            })
        };
        match loan {
            Some((terms, payment)) => fits(terms, payment),
            None => c
                .offers
                .iter()
                .any(|t| money::payment(t, c.month).is_some_and(|p| fits(t, p))),
        }
    }

    /// Count only visible connections within our reach. A stop
    /// elsewhere in town says nothing about who serves this pair.
    pub(super) fn few_markets(
        &self,
        towns: &[AiTown],
        pairs: &[(usize, usize)],
        free: std::ops::RangeInclusive<usize>,
    ) -> bool {
        let mut unserved = 0;
        let mut rival = false;
        for &(i, j) in pairs {
            let (a, b) = (&towns[i], &towns[j]);
            let d = P::of(a.pos).flat_distance(P::of(b.pos));
            if !(INTERCITY_FROM..=self.profile.cargo_most).contains(&d) {
                continue;
            }
            if rival_lines(a, b) > 0 {
                rival = true;
            } else {
                unserved += 1;
                if unserved > *free.end() {
                    return false;
                }
            }
        }
        rival && free.contains(&unserved)
    }

    /// With a single market, compare the fee against one opening.
    /// Hard can keep the usual longer outlook if both directions
    /// already have enough demand for two buses at its expansion
    /// threshold. Never bank on taking a rival's passengers here.
    pub(super) fn one_bus_outlook(&self, c: &AiCompany, report: &BusMarkets) -> bool {
        let &[(i, j)] = report.pairs.as_slice() else {
            return false;
        };
        let (a, b) = (&report.towns[i], &report.towns[j]);
        if self.profile.difficulty != AiDifficulty::Hard || rival_lines(a, b) > 0 {
            return true;
        }
        let Some(bus) = self.seen_bus else {
            return true;
        };
        let distance = P::of(a.pos).flat_distance(P::of(b.pos));
        let each_way = f64::from(between(a, b).min(between(b, a)));
        let market = Market::direct(2.0 * each_way, distance, Works::road(c, 2, true));
        let Some(service) = market.service(bus, [0; 2], 2, true) else {
            return true;
        };
        // The quote trims a second bus that cannot earn its cost.
        // Each bus can fill its seats twice on one round.
        let seats = 4.0 * bus.capacity * econ::YEAR / service.round;
        service.estimate.vehicles < 2
            || service.estimate.carried * 100.0 < f64::from(self.profile.add_above) * seats
    }

    /// An ordinary bus must be able to earn its own way,
    /// including the bills on a separate garage. If it is being
    /// used to justify a longer term, require it to last that long.
    fn starter_estimate(&self, market: Market, loan: Option<&LoanTerms>) -> Option<econ::Estimate> {
        let light = self.seen_bus?;
        let fares = market.all_fares();
        let mut best: Option<econ::Estimate> = None;
        for bus in self
            .bus_models
            .iter()
            .filter(|m| loan.is_none_or(|l| i64::from(m.lifespan) * 1000 > l.duration))
            .map(road_runs)
            .filter(|m| m.price <= 2.0 * light.price)
            .filter(|m| self.regional_bus(market.distance, *m, [0; 2]))
        {
            // Preserve the last offer on an exact tie. Its capital
            // cost also goes into the comparison of loan terms.
            if best.is_some_and(|e| fares - (bus.running + market.works.annual) < e.profit()) {
                continue;
            }
            if let Some(s) = market.service(bus, [0; 2], 1, true)
                && best.is_none_or(|e| s.estimate.profit() >= e.profit())
            {
                best = Some(s.estimate);
            }
        }
        best
    }

    /// Best two direct bus margins, pricing a separate garage for
    /// each pair. A longer term needs two unserved markets with
    /// demand at both ends. When testing a smaller loan, include
    /// only the usual fraction of a rival's remaining market.
    /// If there is no local opening, Easy may rely on one busy
    /// regional link. It cannot justify a bigger loan.
    pub(super) fn opening_margins(
        &self,
        c: &AiCompany,
        report: &BusMarkets,
        longer: Option<&LoanTerms>,
    ) -> [f64; 2] {
        let Some(bus) = self.seen_bus else {
            return [0.0; 2];
        };
        let works = Works::road(c, 2, true);
        let mut first = 0.0_f64;
        let mut second = 0.0_f64;
        let mut regional = 0.0_f64;
        for &(i, j) in &report.pairs {
            let (a, b) = (&report.towns[i], &report.towns[j]);
            let distance = P::of(a.pos).flat_distance(P::of(b.pos));
            let distant = distance > self.profile.cargo_most;
            if (distant && (longer.is_some() || first > 0.0))
                || !self.bus_reach(c, a, b, distance)
                || a.centres.is_empty()
                || b.centres.is_empty()
                || between(a, b).min(between(b, a)) == 0
                || (longer.is_some() && (rival_lines(a, b) > 0 || !full_both_ways(a, b, bus)))
            {
                continue;
            }
            let people = self.bus_market(a, b, report.towns.len(), BusConnection::None);
            if people == 0.0 {
                continue;
            }
            let market = Market::direct(people, distance, works);
            if let Some(e) = self.starter_estimate(market, longer) {
                if distant {
                    regional = regional.max(e.profit());
                    continue;
                }
                second = second.max(first.min(e.profit()));
                first = first.max(e.profit());
            }
        }
        if first > 0.0 {
            [first, second]
        } else {
            [regional, 0.0]
        }
    }

    /// The first two buses can share a town, but not a passenger.
    /// Never justify a larger loan with fallback roads.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn pair_pays_fee(
        &self,
        c: &AiCompany,
        report: &BusMarkets,
        loan: &LoanTerms,
    ) -> bool {
        let [first, second] = self.opening_margins(c, report, Some(loan));
        let years = loan.duration as f64 / f64::from(c.month) / 12.0;
        second > 0.0 && (years - 1.0) * (first + second) >= money::term_fee(loan)
    }

    /// Two independent openings and a spare in case of a failed
    /// road or another company's arrival. A three-way hub is just
    /// one opportunity here. Each actual route will still need
    /// a quote in both directions.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn spare_markets(
        &self,
        towns: &[AiTown],
        pairs: impl IntoIterator<Item = (usize, usize)>,
        loan: Option<&LoanTerms>,
    ) -> bool {
        if towns.len() < 6 {
            return false;
        }
        let Some(c) = self.company.as_ref() else {
            return false;
        };
        let works = Works::road(c, 2, true);
        let mut options = Vec::new();
        for (i, j) in pairs {
            let (a, b) = (&towns[i], &towns[j]);
            // Do not underwrite a new loan with another company's
            // customers, even when some unmet demand is visible.
            if rival_lines(a, b) > 0 {
                continue;
            }
            let people = between(a, b).saturating_add(between(b, a));
            let distance = P::of(a.pos).flat_distance(P::of(b.pos));
            if people == 0
                || !(INTERCITY_FROM..=self.profile.cargo_most).contains(&distance)
                || a.centres.is_empty()
                || b.centres.is_empty()
            {
                continue;
            }
            let market = Market::direct(f64::from(people), distance, works);
            if let Some(estimate) = self.starter_estimate(market, loan) {
                options.push((estimate.profit(), i, j, estimate.capital));
            }
        }
        // A greedy match may miss a third pair. In that case stay
        // with the smaller loan. Never borrow on a shared endpoint.
        options.sort_by(|a, b| b.0.total_cmp(&a.0));
        if let Some(loan) = loan {
            // Even three profitable markets might never earn the fee.
            // Allow one year for each pair of openings and price every
            // route with its own works. Stop crediting sales at maturity.
            if c.month == 0 {
                return false;
            }
            let years = loan.duration as f64 / f64::from(c.month) / 12.0;
            let fee = money::term_fee(loan);
            let room: f64 = options
                .iter()
                .enumerate()
                .map(|(i, (profit, _, _, capital))| {
                    let remaining = years - 1.0 - (i / 2) as f64;
                    (remaining * profit - capital).max(0.0)
                })
                .sum();
            if room < fee {
                return false;
            }
        }
        let mut served = Vec::with_capacity(6);
        for (_, a, b, _) in options {
            if !served.contains(&a) && !served.contains(&b) {
                served.extend([a, b]);
                if served.len() == 6 {
                    return true;
                }
            }
        }
        false
    }

    pub(super) fn can_price_district(&self, c: &AiCompany, t: &AiTown) -> bool {
        t.centres.len() == 3
            && (t.local_travel.is_some()
                || self.profile.difficulty == AiDifficulty::Easy
                    && t.residents > 0
                    && has_prices(c))
    }

    /// Easy runs from homes to just one other district. Check each
    /// against its own destinations and the cheap bus it will buy.
    /// A small profit in the line window may not pay for a separate
    /// garage and two street stops.
    pub(super) fn easy_district(&self, c: &AiCompany, t: &AiTown, home: bool) -> Option<Pos> {
        let mut bus = self.seen_bus?;
        bus.capacity = bus.capacity.min(f64::from(TOWN_RIDERS));
        let from = P::of(*t.centres.first()?);
        let works = Works::road(c, 2, !home).with_idle_sites(c);
        // Without a breakdown Easy serves only the first two
        // centres. Even if every resident chose the same district,
        // the trip still has to cover the vehicle and its stops.
        // Without population too, only physical capacity can veto
        // the investment. Neither upper bound is a count of riders.
        let best_case = if t.residents > 0 {
            t.residents
        } else {
            u32::MAX
        };
        let demand = t
            .local_travel
            .filter(|_| t.centres.len() == 3)
            .unwrap_or([best_case, 0]);
        t.centres
            .iter()
            .skip(1)
            .zip(demand)
            .filter_map(|(&to, people)| {
                let market = Market {
                    people: f64::from(people),
                    trial_share: None,
                    district: true,
                    distance: from.flat_distance(P::of(to)),
                    works,
                    dispatch_metres: 0.0,
                    bid: BusBid::Standard,
                    priority: 1.0,
                };
                market
                    .service(bus, [0; 2], 1, true)
                    .map(|service| (service.estimate.profit(), to))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, to)| to)
    }

    /// A garage paid for by a truck route does not make the stops
    /// or the bus free. For an established company use even the best
    /// case as a veto: direct journeys, just a pair of stops,
    /// no extra dwell time, and no competing lines taking more riders.
    /// Leave first openings, feeders and incomplete surveys alone.
    pub(super) fn local_possible(&self, c: &AiCompany, t: &AiTown, home: bool) -> bool {
        let Some([shops, work]) = t.local_travel else {
            return true;
        };
        if self.profile.difficulty == AiDifficulty::Easy || t.centres.len() != 3 {
            return true;
        }
        let direct = |i| P::of(t.centres[0]).flat_distance(P::of(t.centres[i]));
        let people = shops.saturating_add(work);
        if people == 0 {
            return false;
        }
        let market = Market {
            people: f64::from(people),
            trial_share: None,
            district: false,
            distance: (direct(1) * f64::from(shops) + direct(2) * f64::from(work))
                / (f64::from(shops) + f64::from(work)),
            works: Works::road(c, 2, !home).with_idle_sites(c),
            dispatch_metres: 0.0,
            bid: BusBid::Standard,
            priority: 1.0,
        };
        self.bus_models
            .iter()
            .map(road_runs)
            .chain(self.seen_bus)
            .any(|mut bus| {
                bus.capacity = bus.capacity.min(f64::from(TOWN_RIDERS));
                market.service(bus, [0; 2], 1, true).is_some()
            })
    }

    /// Even the longest direct trip from the residential district
    /// must cover a standalone urban depot. Limit local demand to the
    /// residents not already riding, shared with the existing stops.
    pub(super) fn local_depot_pays(&self, c: &AiCompany, t: &AiTown) -> bool {
        let stops = self.profile.stops_most.min(t.centres.len());
        let distance = t
            .centres
            .iter()
            .take(stops)
            .map(|&p| P::of(t.centres[0]).flat_distance(P::of(p)))
            .fold(0.0, f64::max);
        let Some(mut bus) = self.seen_bus else {
            return false;
        };
        bus.capacity = bus.capacity.min(f64::from(TOWN_RIDERS));
        let willing = u64::from(t.residents) * u64::from(100_u8.saturating_sub(t.usage))
            / (100 * (1 + u64::from(t.rivals)));
        let market = Market {
            people: f64::from(u32::try_from(willing).unwrap_or_default()),
            trial_share: None,
            district: false,
            distance,
            works: Works::road(c, u32::try_from(stops).unwrap_or(3), true),
            dispatch_metres: 0.0,
            bid: BusBid::Standard,
            priority: 1.0,
        };
        market.service(bus, [0; 2], 1, true).is_some()
    }

    /// Re-estimate fares using only our own direct services. Count all
    /// reported destinations, including existing riders. Using only the
    /// people left over after we opened would inflate the next forecast.
    /// Move a third of the way from the original rate. Require two
    /// independent examples and cap the result at the network average,
    /// including comparable routes with poor returns.
    #[allow(clippy::cast_precision_loss)]
    fn earned_share(&self, c: &super::Report, towns: &[AiTown]) -> Option<f64> {
        if money::Books::of(c).earning <= 0 {
            return None;
        }
        let end = |id| {
            let at = P::of(c.stations.iter().find(|s| s.id == id)?.pos);
            let mut nearby = towns.iter().filter(|t| {
                t.centres
                    .iter()
                    .any(|&p| at.flat_distance(P::of(p)) <= tpf3mp_bridge::ai::TOWN_REACH)
            });
            let town = nearby.next()?;
            nearby.next().is_none().then_some((town, at))
        };
        let people = |x: &AiTown, y: &AiTown| {
            x.travel
                .iter()
                .find(|t| t.to == y.id)
                .map(|t| f64::from(t.people))
        };
        let mut seen = std::collections::BTreeSet::new();
        let mut best = [1.0, 1.0];
        let (mut earned, mut forecast) = (0.0, 0.0);
        for line in c.lines.iter() {
            if line.round == 0
                || line.problems > 0
                || line.vehicles.is_empty()
                || line.stops.len() != 2
                || self.kind_of(line) != Kind::Bus
                || !c.on(line).any(|v| v.age >= 12)
                || !Self::seasoned(c, line, 1.0)
            {
                continue;
            }
            let (Some((a, x)), Some((b, y)), Some(income)) =
                (end(line.stops[0]), end(line.stops[1]), line.income)
            else {
                continue;
            };
            let key = bus_pair_key(a.id, b.id);
            if a.id == b.id || !self.memo.served.contains(&key) || rival_lines(a, b) > 0 {
                continue;
            }
            let (Some(out), Some(back)) = (people(a, b), people(b, a)) else {
                continue;
            };
            let d = x
                .flat_distance(y)
                .max(P::of(a.pos).flat_distance(P::of(b.pos)));
            if d < INTERCITY_FROM || !seen.insert(key) {
                continue;
            }
            let baseline = (out + back) * d * econ::LINK_FARE * BUS_SHARE;
            earned += income.max(0) as f64;
            forecast += baseline;
            if line.profit <= 0 || line.recent.is_some_and(|p| p <= 0) {
                continue;
            }
            let rate = f64::from(econ::Learned::moved(1.0, income as f64, baseline));
            if rate > best[1] {
                best[1] = rate;
                if best[1] > best[0] {
                    best.swap(0, 1);
                }
            }
        }
        let cap = if self.profile.difficulty == AiDifficulty::Hard {
            0.60
        } else {
            0.55
        };
        let rate = best[1].min(f64::from(econ::Learned::moved(1.0, earned, forecast)));
        (rate > 1.0).then_some((BUS_SHARE * rate).min(cap))
    }

    #[allow(clippy::cast_precision_loss)]
    pub(super) fn survey_buses(&mut self, towns: &[AiTown], stops: &[Stop], now: Instant) -> bool {
        let early = matches!(self.stage, Stage::Branch { early: true });
        let partner = match self.stage {
            Stage::Partner(other) => Some(other),
            _ => None,
        };
        if early && towns.len() < 5 {
            return false;
        }
        let bus = self.seen_bus.unwrap_or(BUS_RECKONED);
        let Some(budget) = Budget::new(self) else {
            return false;
        };
        let easy = self.profile.difficulty == AiDifficulty::Easy;
        // Price the number of buses that can actually open the route.
        let limit = self.opening_bus_limit();
        let access = self.access(towns, stops);
        let (operating, contested) = self.operating_pairs(budget.company, towns);
        // A second line can already use the first garage if the
        // new route extends the network. Save remote starts in two
        // unserved towns for an operator with two working services.
        let priced = has_prices(budget.company);
        let exposed = self.competing
            && !budget.company.owed.is_empty()
            && !budget.books.covered()
            && !budget.company.lines.is_empty()
            && !priced;
        let operating_lines = budget
            .company
            .lines
            .iter()
            .filter(|l| !l.vehicles.is_empty() && l.problems == 0)
            .take(2)
            .count();
        let reach = if easy && (!priced || operating_lines == 0) || exposed {
            DEPOT_REACH
        } else {
            REGIONAL_DEPOT
        };
        let garages: Vec<_> = towns
            .iter()
            .map(|t| garage(budget.company, t.pos, None, reach, None).map(|(i, _)| i))
            .collect();
        let depots: Vec<_> = towns
            .iter()
            .zip(&garages)
            .map(|(t, d)| {
                d.is_some_and(|i| {
                    P::of(budget.company.depots[i].at).flat_distance(P::of(t.pos)) <= DEPOT_REACH
                })
            })
            .collect();
        // A new intercity depot needs time to open and to earn back
        // its cost. On a contested network, allow six months to get
        // going and the usual 3.5 years to recover the investment.
        // Leave the opening two lines room to establish a business.
        // Short local services and links from existing depots can
        // still bring in fares sooner.
        let reuse_only = early
            || partner.is_some()
            || self.competing
                && budget.company.lines.len() >= 2
                && !budget.books.covered()
                && budget.company.owed.iter().any(|o| o.months_left <= 48)
                && budget.uncommitted
                    - budget
                        .company
                        .owed
                        .iter()
                        .map(|o| o.remaining as f64)
                        .sum::<f64>()
                    < bus.price + Works::road(budget.company, 2, true).capital;
        let mut routes = Vec::new();
        let mut branches = vec![0.0; towns.len()];
        // Even without another AI, the shortest loan may run
        // out before Easy can afford another depot. Count only
        // branches the usual bus could reach on its timetable.
        let local_hub = easy
            && priced
            && !self.competing
            && budget.company.lines.is_empty()
            && matches!(&budget.company.owed[..], [loan] if i64::from(loan.months_left) <= money::START_MONTHS)
            && money::Books::complete_terms(budget.company);
        let find_hub = !easy
            || local_hub
            || (self.competing
                && budget.company.lines.is_empty()
                && budget
                    .company
                    .owed
                    .iter()
                    .any(|o| o.terms.amount < money::START_NEED));
        // On a contested opening Hard may have to start with a
        // small bus. If there is no clear winner for the next
        // branch, prefer a garage that can reach more of the towns
        // with outstanding journeys. Count each pair just once,
        // before discarding links we cannot serve on our own yet.
        let mut nearby = (priced
            && self.competing
            && self.profile.difficulty == AiDifficulty::Hard
            && budget.company.lines.is_empty()
            && budget.company.depots.is_empty()
            && budget.company.owed.len() == 1)
            .then(|| vec![0_usize; towns.len()]);
        // A sparse map can leave Easy with a single service that
        // has customers but cannot carry the loan. Before adding
        // a competing route, require an actual connection at an
        // existing garage and enough income to pay for that branch.
        let first_branch = easy
            && priced
            && self.competing
            && matches!(&budget.company.lines[..], [l] if !l.vehicles.is_empty()
                && l.problems == 0 && self.kind_of(l) == Kind::Bus)
            && budget.company.owed.len() == 1
            && money::Books::complete_terms(budget.company)
            && !budget.books.covered();
        let second_bus_line = first_branch && budget.company.lines[0].income.is_some_and(|p| p > 0);
        // Fares can pay for the bus yet leave nothing after the
        // garage and stops. Give it a complete measured round to
        // earn before using that evidence to seek another market.
        let no_surplus = second_bus_line && operating.len() == 1 && {
            let line = &budget.company.lines[0];
            line.stops.len() == 2
                && line.round > 0
                && Self::seasoned(budget.company, line, 1.0)
                && budget
                    .company
                    .infrastructure
                    .is_some_and(|i| i.annual > 0 && line.profit <= i.annual)
        };
        let extension = Works::road(budget.company, 1, false);
        // A wide market already prompts a look after dispatch.
        // On five towns, look only if competitors have taken
        // three different links. Count the same public links again
        // on the fresh survey, once per pair in either direction.
        let mut rival_pairs = 0;
        let count_rivals = early
            || (self.competing
                && self.profile.difficulty == AiDifficulty::Hard
                && budget.company.lines.len() == 1
                && towns.len() == 5);
        for (i, j) in journeys(towns.iter()) {
            let (a, b) = (&towns[i], &towns[j]);
            if count_rivals && rival_pairs < 3 && rival_lines(a, b) > 0 {
                rival_pairs += 1;
            }
            let transfer = priced
                && self.competing
                && (self.profile.difficulty == AiDifficulty::Hard
                    || second_bus_line && access[i].served != access[j].served)
                && (access[i].first_hub.is_some() || access[j].first_hub.is_some())
                && (garages[i].is_some() || garages[j].is_some());
            let connection = if !transfer {
                BusConnection::None
            } else if second_bus_line && (contested || no_surplus) {
                BusConnection::ExposedOpening
            } else {
                BusConnection::Interchange
            };
            let people = self.bus_market(a, b, towns.len(), connection);
            let d = P::of(a.pos).flat_distance(P::of(b.pos));
            if let Some(count) = &mut nearby
                && d <= REGIONAL_DEPOT
                && !a.centres.is_empty()
                && !b.centres.is_empty()
            {
                count[i] += 1;
                count[j] += 1;
            }
            if people == 0.0
                || !self.bus_reach(budget.company, a, b, d)
                || a.centres.is_empty()
                || b.centres.is_empty()
                || self.bus_taken(a.id, b.id)
                || operating.contains(&bus_pair_key(a.id, b.id))
            {
                continue;
            }
            // Hard can serve a smaller gap from a working transfer
            // and an existing garage. Normally allow for the cost of
            // a new stop and require enough riders for the usual bus.
            if !easy && transfer && people < f64::from(RIVAL_GAP) * 0.5 && rival_lines(a, b) > 0 {
                // With two quiet stops of our own, a busy public
                // interchange is evidence of a wider network. A
                // count of links at several stops could instead
                // describe several isolated services. Never count
                // transfers or existing riders as fares.
                let busy = |t: &AiTown| t.rivals == 1 && well_connected(t);
                let shared = operating_lines >= 2
                    && access[i].first_hub.is_some()
                    && access[j].first_hub.is_some()
                    && budget.company.owed.len() == 1
                    && !budget.books.covered()
                    && money::Books::complete_terms(budget.company)
                    && (busy(a) || busy(b));
                let riders = econ::passenger_rides(people, BUS_SHARE);
                let light_only = riders < bus.capacity;
                if light_only && !shared {
                    continue;
                }
                let works = if shared {
                    Works::road(budget.company, 0, false)
                } else {
                    extension
                };
                let branch = Market::direct(people, d, works);
                if light_only || branch.service(bus, [0; 2], 1, true).is_none() {
                    // A lone line on credit can also try a cheaper
                    // bus to reach a new town. It still needs the
                    // full opening load and the extra stop.
                    let new_town = operating_lines == 1 && access[i].served != access[j].served;
                    let alternative = budget.company.owed.len() == 1
                        && (new_town || shared)
                        && self.bus_models.iter().map(road_runs).any(|m| {
                            m.price < bus.price
                                && m.capacity <= riders
                                && branch.service(m, [0; 2], 1, true).is_some()
                        });
                    if !alternative {
                        continue;
                    }
                }
            }
            // Which end should house a new depot? Give both towns the
            // same credit for this connection, so only *other* viable
            // branches can break the tie. The score selects the site,
            // never extra fares or collateral. Each later route must
            // still pass its own survey and two-way path check.
            if find_hub
                && !depots[i]
                && !depots[j]
                && (!local_hub || routes.len() < 3 && self.regional_bus(d, bus, [0; 2]))
                && let Some(s) = Market::direct(people, d, extension).service(bus, [0; 2], 1, true)
            {
                branches[i] += s.estimate.profit();
                branches[j] += s.estimate.profit();
            }
            routes.push((i, j, people, d));
        }
        if early && !self.spare_markets(towns, routes.iter().map(|&(i, j, _, _)| (i, j)), None) {
            // When three links already face competition, Hard can
            // use two independent openings plus a third at a common
            // stop. Require loads both ways and a standalone garage
            // budget for every candidate. This never justifies a loan.
            if rival_pairs < 3 || routes.len() < 3 {
                return false;
            }
            let works = Works::road(budget.company, 2, true);
            routes.retain(|&(i, j, people, d)| {
                let (a, b) = (&towns[i], &towns[j]);
                rival_lines(a, b) == 0
                    && full_both_ways(a, b, bus)
                    && Market::direct(people, d, works)
                        .service(bus, [0; 2], 1, true)
                        .is_some()
            });
            if routes.len() < 3 || !has_disjoint_pairs(routes.iter().map(|&(i, j, _, _)| (i, j))) {
                return false;
            }
        }
        let first_loan = self.competing
            && priced
            && budget.company.lines.is_empty()
            && budget.company.owed.len() == 1;
        let known_loan = first_loan && money::Books::complete_terms(budget.company);
        let few_routes = (2..=3).contains(&routes.len());
        let sparse = known_loan && few_routes;
        // A single likely connection is useful on a sparse map.
        // On a larger map let Easy keep its usual opening town.
        let use_branches = !local_hub || few_routes;
        let mut lines = Vec::new();
        let mut trials = Vec::new();
        let mut short = false;
        for &(i, j, people, d) in &routes {
            let (a, b) = (&towns[i], &towns[j]);
            let needs = !depots[i] && !depots[j];
            // Easy spends on reaching a new town before closing
            // a triangle between two places it already serves.
            let extension = access[i].served != access[j].served;
            let remote = needs
                && (!easy
                    || extension
                    || (operating_lines >= 2 && !access[i].served && !access[j].served));
            let flip = match (depots[i], depots[j]) {
                (true, false) => false,
                (false, true) => true,
                _ if remote && garages[i].is_some() != garages[j].is_some() => garages[j].is_some(),
                _ if remote && garages[i].is_some() && garages[j].is_some() => {
                    let distance = |n: usize| {
                        garages[n].map_or(f64::INFINITY, |k| {
                            let d = &budget.company.depots[k];
                            P::of(d.entrance.unwrap_or(d.at)).flat_distance(P::of(towns[n].pos))
                        })
                    };
                    distance(j) < distance(i)
                }
                _ if use_branches && needs && (branches[i] - branches[j]).abs() > 1.0 => {
                    branches[j] > branches[i]
                }
                _ => {
                    if let Some(count) = &nearby
                        && count[i] != count[j]
                        && rival_lines(a, b) > 0
                        && Market::direct(people, d, Works::road(budget.company, 2, true))
                            .service(bus, [0; 2], 1, true)
                            .is_none()
                    {
                        count[j] > count[i]
                    } else {
                        b.buildings > a.buildings
                    }
                }
            };
            let (first, second, origin) = if flip { (b, a, j) } else { (a, b, i) };
            let depot = if needs && !remote {
                None
            } else {
                garages[origin]
            };
            // Before the first two services have receipts, extend
            // an actual interchange to a new town. No dedicated
            // garage, busy stop or rival's service can qualify.
            if (early || partner.is_some())
                && (depot.is_none()
                    || partner.is_some_and(|ends| {
                        [first.pos, second.pos] != ends || access[origin].first_hub.is_none()
                    })
                    || !extension
                    || (access[i].hub.is_none() && access[j].hub.is_none())
                    || rival_lines(a, b) > 0)
            {
                continue;
            }
            let mut new_stops = if budget.company.infrastructure.is_some() {
                access[i].works + access[j].works
            } else {
                2
            };
            let mut market = Market {
                people,
                trial_share: partner.map(|_| BUS_SHARE),
                district: false,
                distance: d,
                works: Works::road(budget.company, new_stops, needs && depot.is_none()),
                dispatch_metres: 0.0,
                bid: if easy && priced && full_both_ways(a, b, bus) {
                    let only_route =
                        (!self.competing && routes.len() == 1 && rival_lines(a, b) == 0)
                            .then(|| between(a, b).min(between(b, a)));
                    BusBid::BusyReturn { only_route }
                } else if priced
                    && self.profile.difficulty == AiDifficulty::Hard
                    && rival_lines(a, b) > 0
                {
                    BusBid::Shared {
                        transfer: access[i].hub.is_some() || access[j].hub.is_some(),
                    }
                } else {
                    BusBid::Standard
                },
                priority: access[i].priority(access[j], false),
            };
            let mut service = match market.bid(self, [0; 2], limit, &budget, true) {
                Ok(s) => s,
                Err(reason) => {
                    short |= !easy && reason == Decline::Cash;
                    if !easy
                        && budget
                            .company
                            .infrastructure
                            .is_some_and(|info| info.maintenance_scale > 0)
                        && budget.company.owed.is_empty()
                    {
                        // A single call at each end may turn a failed
                        // multi-district bid into a viable branch. Only
                        // the first district can supply the transfer.
                        let stops = access[i].first_works + access[j].first_works;
                        // In a market shared with another operator,
                        // only a cheaper service from a garage we
                        // already own can change the verdict.
                        let shared = rival_lines(a, b) != 0;
                        if shared && (stops >= new_stops || depot.is_none()) {
                            continue;
                        }
                        let mut trial = market;
                        trial.works = Works::road(budget.company, stops, needs && depot.is_none());
                        trial.priority = access[i].priority(access[j], true);
                        let local = depot.map(|_| Works::road(budget.company, stops, true));
                        trials.push((trial, first, second, depot, local, shared));
                    }
                    continue;
                }
            };
            // On a thin branch a pair of extra calls costs as much as
            // another bus. Keep the transfer at the first stop. Where
            // the local destinations cannot support the extra upkeep,
            // run straight to the next town and leave the other kerbs free.
            let simpler = access[i].first_works + access[j].first_works;
            let nearby = |t: &AiTown| {
                let [shops, work] = t.local_travel?;
                let furthest = t
                    .centres
                    .iter()
                    .skip(1)
                    .map(|&p| P::of(t.pos).flat_distance(P::of(p)))
                    .fold(0.0_f64, f64::max);
                Some(furthest * f64::from(shops.saturating_add(work)) * econ::LINK_FARE)
            };
            if !easy
                && !needs
                && service.estimate.vehicles == 1
                && new_stops > simpler
                && simpler == 1
                && (access[i].first_hub.is_some() || access[j].first_hub.is_some())
                && access[i].hub == access[i].first_hub
                && access[j].hub == access[j].first_hub
                && let (Some(x), Some(y)) = (nearby(a), nearby(b))
                && x + y < Works::road(budget.company, new_stops - simpler, false).annual
            {
                let mut direct = market;
                direct.works = Works::road(budget.company, simpler, false);
                direct.trial_share = Some(BUS_SHARE);
                direct.priority = access[i].priority(access[j], true);
                if let Ok(shorter) = direct.bid(self, [0; 2], 1, &budget, true) {
                    service = shorter;
                    market = direct;
                    new_stops = simpler;
                }
            }
            // Keep the shortfall above visible even for a route needing
            // another depot. Otherwise the fallback town loop spends the
            // very money the intercity forecast set aside for the bank.
            // An unserved link can justify a new depot on credit.
            // To compete for a share of someone else's traffic, use
            // an existing garage until our own lines cover the bank.
            // The smaller gap never justifies a new garage,
            // even after the opening loan is paid off.
            let share = self.competing
                && !budget.company.lines.is_empty()
                && ((!budget.books.covered() && !budget.company.owed.is_empty())
                    || (self.profile.difficulty == AiDifficulty::Hard
                        && people < f64::from(RIVAL_GAP) * 0.5))
                && rival_lines(a, b) > 0;
            if (reuse_only || share) && needs && depot.is_none() {
                continue;
            }
            // Easy may have to live on one route. On close bids favour
            // an unserved link whose quieter direction could fill the
            // selected bus on every return. This only ranks the bids.
            if easy
                && sparse
                && budget.company.depots.is_empty()
                && service.estimate.vehicles == 1
                && rival_lines(a, b) == 0
                && let Some(bus) = service.model.and_then(|i| self.bus_models.get(i))
            {
                let weaker = between(a, b).min(between(b, a));
                let seats = econ::YEAR / service.round * f64::from(bus.capacity);
                if econ::passenger_rides(f64::from(weaker), BUS_SHARE) >= seats {
                    market.priority /= CLOSE_BID;
                }
            }
            let mut score = service.estimate.worth() * market.priority;
            if easy && first_loan {
                // A route may be vacant even as other services
                // open at both ends. With one road check per turn,
                // Easy favours the less crowded of two prospects.
                score /= f64::from(a.rivals.max(b.rivals).max(1));
            }
            // Do not turn a failed drive from an existing garage into
            // a new construction order on Easy's opening loan.
            let local = (!(easy && needs && !budget.books.covered())
                && !reuse_only
                && !share
                && depot.is_some())
            .then(|| Works::road(budget.company, new_stops, true));
            lines.push((score, market, first, second, depot, local));
        }
        // The alternative here used to be a speculative single-town
        // loop with a brand new depot. Test a direct service first, only
        // with evidence that our established routes earn enough.
        if lines.is_empty() && !short && !trials.is_empty() {
            let learned = self.earned_share(budget.company, towns);
            let established = budget.established();
            for (mut market, first, second, depot, local, shared) in trials {
                // Fares won on other routes are no evidence that
                // passengers will switch operators. Keep the discount
                // on public, unmet demand and never fund a new depot.
                let learned = learned.filter(|_| !shared);
                // A freight operator can open its first passenger
                // corridor at the ordinary forecast, but only from
                // a checked garage and with a second fare cycle in hand.
                if learned.is_none() && !(established && depot.is_some()) {
                    continue;
                }
                let local = if learned.is_some() { local } else { None };
                market.trial_share = Some(learned.unwrap_or(BUS_SHARE));
                if let Ok(s) = market.bid(self, [0; 2], 1, &budget, true) {
                    lines.push((
                        s.estimate.worth() * market.priority,
                        market,
                        first,
                        second,
                        depot,
                        local,
                    ));
                }
            }
        }
        // Only after the usual projects fail, try a single direct
        // bus from beyond the normal search radius. Use the actual
        // limit on getting to work. Even the shortest possible drive
        // can rule out a route before we ask the game for any roads.
        let farther = lines.is_empty()
            && !short
            && priced
            && !routes.is_empty()
            && !self.bus_models.is_empty()
            && !budget.company.depots.is_empty()
            && (first_branch && !early && partner.is_none() || !easy && budget.established());
        if farther {
            let outer: Vec<_> = towns
                .iter()
                .zip(&garages)
                .map(|(t, near)| {
                    if near.is_some() {
                        return None;
                    }
                    let (i, _) = garage(budget.company, t.pos, None, MAX_APPROACH, None)?;
                    let depot = &budget.company.depots[i];
                    let drive =
                        P::of(depot.entrance.unwrap_or(depot.at)).flat_distance(P::of(t.pos));
                    (drive <= MAX_APPROACH).then_some((i, drive))
                })
                .collect();
            for &(i, j, people, distance) in &routes {
                if garages[i].is_some() || garages[j].is_some() {
                    continue;
                }
                // Easy can send one bus to the far end of its first
                // line before the first receipt. Require a working
                // interchange, an unserved town and enough direct
                // demand to fill a bus in both directions. No rival
                // traffic, extra depot or transfer fares in the bid.
                if easy
                    && (access[i].served == access[j].served
                        || access[i].first_hub.is_none() && access[j].first_hub.is_none()
                        || rival_lines(&towns[i], &towns[j]) > 0
                        || !full_both_ways(&towns[i], &towns[j], bus))
                {
                    continue;
                }
                let Some((depot, drive, from, to)) = [(i, j), (j, i)]
                    .into_iter()
                    .filter_map(|(a, b)| {
                        let (k, d) = outer[a]?;
                        Some((k, d, &towns[a], &towns[b]))
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                else {
                    continue;
                };
                // Keep the ordinary share of unmet demand. Neither a
                // better share earned elsewhere nor a new depot can
                // bail out this branch.
                let market = Market {
                    people,
                    trial_share: Some(BUS_SHARE),
                    district: false,
                    distance,
                    works: Works::road(
                        budget.company,
                        access[i].first_works + access[j].first_works,
                        false,
                    ),
                    bid: BusBid::Standard,
                    priority: access[i].priority(access[j], true),
                    dispatch_metres: 0.0,
                };
                let estimate = Market {
                    dispatch_metres: drive,
                    ..market
                };
                if let Ok(s) = estimate.bid(self, [0; 2], 1, &budget, true) {
                    lines.push((
                        s.estimate.worth() * market.priority,
                        market,
                        from,
                        to,
                        Some(depot),
                        None,
                    ));
                }
            }
        }
        // On a sparse map, pricing the two branches together can
        // change which end of the first road should get the garage.
        // On larger networks leave room to try independent routes.
        let compare = sparse
            && match self.profile.difficulty {
                // A short loan can support a shared garage as a
                // last resort. Keep the independent service if the
                // other branch might be lost during construction.
                AiDifficulty::Easy => f64::from(budget.company.owed[0].months_left) >= PAIR_MONTHS,
                AiDifficulty::Hard => towns.iter().map(|t| u32::from(t.rivals)).sum::<u32>() <= 2,
                AiDifficulty::Normal => false,
            };
        let try_pair = if lines.is_empty() { !short } else { compare };
        if try_pair
            && let Some((origin, pair)) = self.shared_pair(&budget, towns, &routes)
            && lines
                .iter()
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .is_none_or(|(_, market, ..)| self.prefer_pair(&budget, pair, *market, limit))
        {
            self.quote_pair(towns, origin, pair);
            return true;
        }
        if lines.is_empty() {
            if short {
                // A shortfall is no reason to spend the depot money on
                // a speculative local loop. Give the first buses time to
                // return. This never delays the opening line or a feeder.
                if self.company.as_ref().is_some_and(|c| {
                    !c.owed.is_empty()
                        && c.lines.iter().any(|l| {
                            self.kind_of(l) == Kind::Bus
                                && !l.vehicles.is_empty()
                                && (l.profit > 0 || self.young(c, l))
                        })
                }) {
                    self.rest(now);
                    return true;
                }
            }
            return false;
        }
        // A competing branch is Easy's last resort. Leave the
        // rival's riders alone if a free connection can pay.
        if second_bus_line && lines.iter().any(|(_, _, a, b, ..)| rival_lines(a, b) == 0) {
            lines.retain(|(_, _, a, b, ..)| rival_lines(a, b) == 0);
        }
        // Easy favours nearby routes. On a fast clock a first
        // garage with two busy regional routes can be worth the
        // longer drive. In competition the second can be taken
        // before Easy finishes the first. Never count either
        // route's passengers in the other one's bid.
        if easy
            && let Some(local) = lines
                .iter()
                .filter(|(_, m, ..)| m.distance <= self.profile.cargo_most)
                .map(|(score, ..)| *score)
                .max_by(f64::total_cmp)
        {
            let paired = priced
                && !self.competing
                && budget.company.lines.is_empty()
                && limit == 1
                && lines.iter().min_by(|a, b| b.0.total_cmp(&a.0)).is_some_and(
                    |(_, m, home, other, ..)| {
                        m.distance > self.profile.cargo_most
                            && lines.iter().any(|(_, n, a, b, ..)| {
                                n.distance > self.profile.cargo_most
                                    && a.id == home.id
                                    && b.id != other.id
                            })
                    },
                );
            if !paired {
                // In a race for passengers the first bus may have
                // to carry the company. Take the longer drive only
                // for a 50% better bid and a modest fee. Both roads
                // still have to fit in the one-year timetable.
                let opening = known_loan
                    && money::term_fee(&budget.company.owed[0].terms)
                        <= self.startup_cost(budget.company);
                lines.retain(|(score, m, ..)| {
                    m.distance <= self.profile.cargo_most
                        || opening && *score >= CAPITAL_MARGIN * local
                });
            }
        }
        lines.sort_by(|x, y| y.0.total_cmp(&x.0));
        // With the bank waiting, always lead with the best prospect.
        let borrowing = budget.company.loans > 0 && !budget.books.covered();
        let second = borrowing && budget.company.lines.len() == 1;
        // A slow first service can leave Easy waiting for fares
        // as a rival takes the next affordable route. Hard needs
        // three other prospects before revisiting a third route.
        // Price every opportunity afresh after dispatch.
        self.buses.extension = match self.profile.difficulty {
            AiDifficulty::Easy => {
                known_loan && lines.len() > 1 && self.two_orders_take_a_month(budget.company)
            }
            AiDifficulty::Hard => {
                self.competing
                    && second
                    && (towns.len() >= 6 || rival_pairs >= 3)
                    && routes.len() >= 4
            }
            AiDifficulty::Normal => false,
        };
        let among = if borrowing {
            1
        } else {
            self.profile.pick_among.min(lines.len())
        };
        #[allow(clippy::cast_possible_truncation)]
        let pick = (self.random() % among as u64) as usize;
        if easy
            || (lines[pick].0 >= lines[0].0 * CLOSE_BID
                && lines[pick].1.priority >= lines[0].1.priority)
        {
            lines.swap(0, pick);
        }
        self.buses.shared = false;
        self.buses.best = None;
        self.buses.pending = lines
            .into_iter()
            .take(self.road_choices())
            .map(|(score, market, a, b, depot, local)| Candidate {
                dispatch: depot.and_then(|i| self.company.as_ref()?.depots.get(i).cloned()),
                alternate: depot.and_then(|i| {
                    let c = self.company.as_ref()?;
                    // The nearest garage may be on the wrong side of
                    // a river. Check one alternative at either end,
                    // subject to the same reach and road proof. Easy
                    // keeps its fallback search within the town.
                    let radius = if easy {
                        DEPOT_REACH
                    } else if farther {
                        MAX_APPROACH
                    } else {
                        reach
                    };
                    if let Some((other, flip)) = garage(c, a.pos, Some(b.pos), radius, Some(i)) {
                        return Some((c.depots[other].clone(), flip));
                    }
                    // With a single garage the farther town can have
                    // the shorter drive. Do not retry an overlap check
                    // that already asked for that same path.
                    let depot = &c.depots[i];
                    (!easy
                        && P::of(depot.at).flat_distance(P::of(b.pos)) <= radius
                        && approach(depot, [a.pos, b.pos]).1 != approach(depot, [b.pos, a.pos]).1)
                        .then(|| (depot.clone(), true))
                }),
                local,
                link: Link::Towns(Box::new((a.clone(), b.clone()))),
                market,
                score,
            })
            .collect();
        self.stage = Stage::BusRoad { outward: None };
        true
    }

    fn local_alternative(&self) -> Option<econ::Runs> {
        self.seen_bus
            .filter(|_| self.profile.difficulty == AiDifficulty::Easy)
    }

    /// Use the same joint forecast before borrowing and when
    /// selecting the two roads to measure with the actual balance.
    fn shared_pair(
        &self,
        budget: &Budget<'_>,
        towns: &[AiTown],
        routes: &[(usize, usize, f64, f64)],
    ) -> Option<(usize, [Branch; 2])> {
        let c = budget.company;
        let starting = c.lines.is_empty()
            && c.stations.is_empty()
            && c.depots.is_empty()
            && c.vehicles.is_empty()
            && c.loans == 1
            && c.owed.len() == 1;
        // A debt-free company can finance a new hub from its own
        // earnings. Do not spend money needed by the old network.
        let expanding = budget.established();
        if !(starting || expanding) || !has_prices(c) || routes.len() < 2 {
            return None;
        }
        if self.profile.difficulty == AiDifficulty::Easy {
            // The first loop kept losing money and closing while
            // the intercity buses dispatched from its garage paid.
            // Prefer a paying local opening. Even without trip
            // counts, the actual centres can rule it out when full
            // buses both ways would not pay for the garage. Use
            // that upper bound only to test the alternative.
            if !starting
                || self.seen_bus.is_none()
                || !towns.iter().any(|t| t.centres.len() >= 2)
                || towns
                    .iter()
                    .filter(|t| t.centres.len() >= 2)
                    .any(|t| t.centres.len() != 3 || self.easy_district(c, t, false).is_some())
            {
                return None;
            }
        }
        let sites: Vec<_> = towns.iter().map(|t| !self.road_depot_by(t.pos)).collect();
        let works = Works::road(c, 1, false);
        let mut leading: Vec<Option<Branch>> = vec![None; towns.len()];
        let mut best = None;
        let mut score = 0.0;
        for &(i, j, people, distance) in routes {
            if !sites[i] || !sites[j] || rival_lines(&towns[i], &towns[j]) != 0 {
                continue;
            }
            let market = Market::direct(people, distance, works);
            let Ok(service) = market.bid(self, [0; 2], 1, budget, false) else {
                continue;
            };
            for (origin, other) in [(i, j), (j, i)] {
                let current = (other, market, service);
                if let Some((end, previous, first)) = leading[origin] {
                    let combined = service.estimate.profit() + first.estimate.profit();
                    if combined > score
                        && budget
                            .shared_depot_limit(first, service, self.local_alternative())
                            .is_some()
                    {
                        score = combined;
                        best = Some((origin, [(end, previous, first), current]));
                    }
                    if first.estimate.profit() >= service.estimate.profit() {
                        continue;
                    }
                }
                leading[origin] = Some(current);
            }
        }
        best
    }

    /// The pair already passed its joint funding test. Charge
    /// the common stop and garage once, including their upkeep.
    fn prefer_pair(
        &self,
        budget: &Budget<'_>,
        pair: [Branch; 2],
        single: Market,
        limit: u32,
    ) -> bool {
        let Ok(line) = single.bid(self, [0; 2], limit, budget, true) else {
            return false;
        };
        let solo = line.estimate;
        let [(_, _, a), (_, _, b)] = pair;
        let hub = Works::road(budget.company, 1, true);
        let first = a.estimate.profit();
        let second = b.estimate.profit();
        if self.profile.difficulty == AiDifficulty::Hard {
            // Even if the other branch is taken before we can
            // open it, the lead must match the independent bid.
            return first.max(second) - hub.annual >= solo.profit();
        }
        let extra = first + second - hub.annual - solo.profit();
        let outlay = a.estimate.capital + b.estimate.capital + hub.capital - solo.capital;
        // Allow a year to open. Only extra earnings before the
        // last instalment can justify extra capital on Easy.
        let [loan] = &budget.company.owed[..] else {
            return false;
        };
        let years = (f64::from(loan.months_left) * f64::from(budget.company.month)
            / (1_000.0 * econ::YEAR)
            - 1.0)
            .max(0.0);
        extra > 0.0 && extra * years > outlay
    }

    /// Check both roads before building either branch.
    fn quote_pair(&mut self, towns: &[AiTown], origin: usize, ends: [Branch; 2]) {
        let pending = ends
            .into_iter()
            .map(|(i, market, initial)| Candidate {
                link: Link::Towns(Box::new((towns[origin].clone(), towns[i].clone()))),
                market,
                score: initial.estimate.profit(),
                dispatch: None,
                alternate: None,
                local: None,
            })
            .collect();
        self.buses = Search {
            pending,
            best: None,
            extension: false,
            shared: true,
        };
        self.stage = Stage::BusRoad { outward: None };
    }

    /// Check new roads after at most two game years. Revisit
    /// detours that miss their economic target within one year as
    /// demand grows and faster models arrive. At slower speeds keep
    /// the ordinary wall-time limit for a failed bus path.
    fn defer_bus(&mut self, link: &Link, connected: bool, now: Instant) {
        let years = if connected { 1.0 } else { 2.0 };
        self.given_up.push((
            link.key(),
            Due::travel(now, years * econ::YEAR, GIVE_UP_FOR),
        ));
    }

    /// The two ordinary buses have already qualified. A rival can
    /// take the other branch while Easy builds. Only pay for a
    /// faster lead bus if its own route with a dedicated garage
    /// would pass, and the pair can cover every remaining payment.
    fn faster_lead(
        &self,
        budget: &Budget<'_>,
        choice: &Candidate,
        first: Service,
        second: Service,
    ) -> Option<(Service, i64)> {
        let c = budget.company;
        if !self.competing
            || self.profile.difficulty != AiDifficulty::Easy
            || !money::Books::complete_terms(c)
        {
            return None;
        }
        let Link::Towns(ends) = &choice.link else {
            return None;
        };
        let (a, b) = (&ends.0, &ends.1);
        if a.rivals == 0 && b.rivals == 0 || !full_both_ways(a, b, self.seen_bus?) {
            return None;
        }
        let direct = Market {
            bid: BusBid::BusyReturn { only_route: None },
            works: Works::road(c, 2, true),
            ..choice.market
        };
        let mut next = direct.bid(self, first.legs, 1, budget, false).ok()?;
        if next.round >= first.round {
            return None;
        }
        // Restore the branch price. The joint check charges the
        // garage and its stop once. No part of the second route's
        // income can pay for the first bus's extra speed.
        let hub = Works::road(c, 1, true);
        next.estimate.running -= hub.annual;
        next.estimate.capital -= hub.capital;
        let premium = next.estimate.capital - first.estimate.capital;
        let extra = next.estimate.profit() - first.estimate.profit();
        if premium <= 0.0 || extra * PAYBACK_MOST < premium {
            return None;
        }
        let limit = budget.shared_depot_limit(next, second, None)?;
        Some((next, limit))
    }

    /// A shared forecast is not an order for the second bus. Its
    /// market must still exist once the first line is operating.
    fn shared_path(&mut self, choice: Candidate, legs: [u32; 2], now: Instant) {
        let earlier = self.buses.best.take();
        self.buses.shared = earlier.is_none();
        let Some(budget) = Budget::new(self) else {
            self.rest(now);
            return;
        };
        let service = (!legs.contains(&0))
            .then(|| choice.market.bid(self, legs, 1, &budget, false).ok())
            .flatten();
        let Some(service) = service else {
            self.defer_bus(&choice.link, !legs.contains(&0), now);
            self.buses = Search::default();
            self.rest(now);
            return;
        };
        let Some((other, first)) = earlier else {
            self.buses.best = Some((choice, service));
            self.stage = Stage::BusRoad { outward: None };
            return;
        };
        let Some(limit) = budget.shared_depot_limit(first, service, self.local_alternative())
        else {
            // Both roads can pay for a bus on their own but a long
            // detour can consume the margin for the common works.
            // Keep the other arm available to pair with a third town.
            let lost = choice.score - service.estimate.profit();
            let previous = other.score - first.estimate.profit();
            let detour = if lost >= previous {
                &choice.link
            } else {
                &other.link
            };
            self.defer_bus(detour, true, now);
            self.say("the roads no longer cover a shared garage, tries other branches".into());
            self.rest(now);
            return;
        };
        let hub = Works::road(budget.company, 1, true);
        let spoke = Works::road(budget.company, 1, false);
        let marginal = |s: Service| {
            let profit = s.estimate.profit() - hub.annual * 0.5;
            profit < LINE_PROFIT_LEAST || profit * PAYBACK_MOST < s.estimate.capital - spoke.capital
        };
        let (mut lead, best, partner, other) =
            if service.estimate.profit() > first.estimate.profit() {
                (choice, service, first, other.link.ends()[1])
            } else {
                (other, first, service, choice.link.ends()[1])
            };
        let (mut start, ceiling) = self
            .faster_lead(&budget, &lead, best, partner)
            .unwrap_or((best, limit));
        let limit = limit.min(ceiling);
        let narrow = marginal(start) || marginal(partner);
        let full = Works::road(budget.company, 2, true);
        start.estimate.capital += full.capital - lead.market.works.capital;
        start.estimate.running += full.annual - lead.market.works.annual;
        self.say("found two paying branches for one garage, opens the stronger first".into());
        lead.market.trial_share = Some(BUS_SHARE);
        self.start_bus(lead, start);
        if let Some(project) = &mut self.project {
            project.depot_limit = Some(limit);
            project.shared_garage = Some(SharedGarage { other, narrow });
        }
    }

    /// A fast model can reach a stop that only a cheaper bus
    /// could serve profitably. Before giving up the other garage
    /// check that a single model can do both jobs.
    fn quote_drive(&self, choice: &Candidate, depot: &AiDepot, route: &AiRoute) -> Option<f64> {
        let start = choice.link.ends()[0];
        let priced = has_prices(self.company.as_ref()?);
        // Keep the full road length on Easy and where the quote
        // lacks facility prices. Do not combine missing bills with
        // a shorter forecast for getting the first bus to work.
        if self.profile.difficulty == AiDifficulty::Easy || !priced || self.bus_models.is_empty() {
            let metres = approach_metres(depot, start, route, 1.0)?;
            return (self.seen_bus.unwrap_or(BUS_RECKONED).way(metres) <= econ::YEAR * 0.4)
                .then_some(metres);
        }
        // ROAD_PACE already allows for bends. Use the same
        // conversion as the paid journey, never less than direct.
        let distance = approach_metres(depot, start, route, econ::ROAD_DRIVEN)?;
        let market = Market {
            dispatch_metres: distance,
            ..choice.market
        };
        let budget = Budget::new(self)?;
        match market.bid(self, [0; 2], self.opening_bus_limit(), &budget, true) {
            Ok(_) => Some(distance),
            // Preserve a cash decline when the last approach is
            // open. It is not a two-year road closure.
            Err(Decline::Cash) if choice.alternate.is_none() => Some(distance),
            Err(_) => None,
        }
    }

    pub(super) fn bus_path(&mut self, route: &AiRoute, now: Instant) {
        let Stage::BusRoad { outward } = self.stage else {
            return;
        };
        // A trial has no second bus to absorb an unmeasured
        // detour. Require lengths on both legs before building.
        let measured = self
            .buses
            .pending
            .front()
            .is_some_and(|c| c.market.trial_share.is_some());
        let mut joined = route.connected && route.edges > 0 && (!measured || route.length > 0);
        if let Some(next) = self.buses.pending.front()
            && let Some(depot) = &next.dispatch
            && next.market.dispatch_metres == 0.0
        {
            let drive = self.quote_drive(next, depot, route);
            let Some(next) = self.buses.pending.front_mut() else {
                return;
            };
            if let Some(distance) = drive {
                next.market.dispatch_metres = distance;
                return;
            }
            if let Some((other, reverse)) = next.alternate.take() {
                next.dispatch = Some(other);
                if reverse && let Link::Towns(pair) = &mut next.link {
                    std::mem::swap(&mut pair.0, &mut pair.1);
                }
                return;
            }
            next.dispatch = None;
            if let Some(local) = next.local {
                next.market.works = local;
                return;
            }
            joined = false;
        }
        if joined && outward.is_none() {
            self.stage = Stage::BusRoad {
                outward: Some(route.length),
            };
            return;
        }
        let Some(mut choice) = self.buses.pending.pop_front() else {
            self.rest(now);
            return;
        };
        let easy = self.profile.difficulty == AiDifficulty::Easy;
        if self.buses.shared {
            self.shared_path(
                choice,
                [
                    outward.unwrap_or_default(),
                    if joined { route.length } else { 0 },
                ],
                now,
            );
            return;
        }
        let offer = match (outward, Budget::new(self)) {
            (Some(first), Some(budget)) if joined => choice.market.bid(
                self,
                [first, route.length],
                self.opening_bus_limit(),
                &budget,
                false,
            ),
            _ => Err(Decline::Path),
        };
        let mut detour = true;
        if let Ok(service) = offer {
            let score = service.estimate.worth() * choice.market.priority;
            detour = score < choice.score;
            choice.score = score;
            if self
                .buses
                .best
                .as_ref()
                .is_none_or(|(best, _)| score > best.score)
            {
                self.buses.best = Some((choice, service));
            }
        } else if matches!(offer, Err(Decline::Path)) || easy {
            self.defer_bus(&choice.link, joined && outward.is_some(), now);
            self.say("no affordable bus path both ways, leaves the route for later".into());
        }
        // Avoid more driver reads once the leading bid survives the road
        // check, or no remaining straight-line estimate can improve it.
        if detour
            && let Some(next) = self.buses.pending.front()
            && self
                .buses
                .best
                .as_ref()
                .is_none_or(|(best, _)| next.score > best.score)
        {
            self.stage = Stage::BusRoad { outward: None };
            return;
        }
        self.buses.pending.clear();
        let Some((best, service)) = self.buses.best.take() else {
            self.rest(now);
            return;
        };
        self.start_bus(best, service);
    }

    fn start_bus(&mut self, best: Candidate, service: Service) {
        let per_town = if best.market.trial_share.is_some() {
            1
        } else {
            self.bus_districts()
        };
        let (serves, centres) = match best.link {
            Link::Towns(pair) => {
                let centres = pair_centres(&pair.0, &pair.1, per_town);
                (Serves::Towns(pair), centres)
            }
            Link::District(town, ends) => (Serves::Town(*town), ends.to_vec()),
        };
        let e = service.estimate;
        if best.market.district {
            self.say(format!(
                "connects an outer district with {} unserved trips on {} for {:.0}",
                best.market.people,
                serves.describe(),
                e.capital
            ));
        } else {
            self.say(format!(
                "plans {}: {:.0} of their people travel between them, reckoned to bring {:.0} a year with {} bus(es) for {:.0}",
                serves.describe(),best.market.people,e.profit(),e.vehicles,e.capital
            ));
        }
        let depot_limit = if !best.market.district && best.dispatch.is_none() {
            Budget::new(self).and_then(|b| b.branch_depot_limit(best.market.works, service))
        } else {
            None
        };
        self.start(serves, centres);
        if let Some(p) = self.project.as_mut() {
            p.depot_limit = depot_limit;
            p.road_model = service.model.and_then(|i| self.bus_models.get(i).cloned());
            p.depot = best.dispatch;
            p.round = service.round;
            p.fleet = (e.vehicles as usize).clamp(1, FLEET_FIRST_MOST);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_independence_against_every_network_on_five_towns() {
        let pairs: Vec<_> = (0..5)
            .flat_map(|i| (i + 1..5).map(move |j| (i, j)))
            .collect();
        for mask in 0..(1 << pairs.len()) {
            let active = pairs
                .iter()
                .enumerate()
                .filter_map(|(n, &pair)| (mask & (1 << n) != 0).then_some(pair));
            let exact = active.clone().any(|(i, j)| {
                active
                    .clone()
                    .any(|(x, y)| ![i, j].contains(&x) && ![i, j].contains(&y))
            });
            assert_eq!(has_disjoint_pairs(active.clone()), exact, "{mask}");
            assert_eq!(has_disjoint_pairs(active.rev()), exact, "{mask}");
        }
    }

    #[test]
    fn fare_ceiling_keeps_every_paying_model_in_contention() {
        let bus = econ::Runs {
            capacity: 10.0,
            speed: 70.0,
            price: 101_254.0,
            running: 59_065.0,
            rail: false,
        };
        let works = Works {
            capital: 160_000.0,
            annual: 31_000.0,
        };
        let (mut tight, mut limited, mut fleet) = (false, false, false);
        for people in [24.0, 48.0, 68.0, 69.5, 124.0, 350.0, 904.0] {
            for distance in [2_500.0, 4_800.0] {
                for share in [None, Some(0.1)] {
                    let mut m = Market::direct(people, distance, works);
                    m.trial_share = share;
                    for legs in [[0, 0], [8_000, 0], [5_000, 7_000]] {
                        for limit in [1, 2, 4] {
                            let Some(service) = m.service(bus, legs, limit, true) else {
                                continue;
                            };
                            let e = service.estimate;
                            let ceiling = m.worth_ceiling(bus);
                            assert!(e.worth() <= ceiling);
                            assert!(e.profit() <= m.all_fares() - (bus.running + works.annual));
                            tight |= e.worth() == ceiling;
                            limited |= e.income < m.all_fares();
                            fleet |= e.vehicles > 1;
                        }
                    }
                }
            }
        }
        assert!(tight && limited && fleet);
    }
}
