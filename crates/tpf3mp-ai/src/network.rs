//! Intercity bus surveys. Price pairs from the public destination lists,
//! then ask the driver for a bounded number of actual roads. A transfer
//! changes which route gets built first, never its fare or funding test.
use super::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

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
                if level != AiDifficulty::Easy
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

    pub(super) fn bus_stops(&self, c: &AiCompany) -> Vec<P> {
        self.stops(c)
            .into_iter()
            .filter(|s| s.component.is_some())
            .map(|s| s.at)
            .collect()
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

    fn access(&self, towns: &[AiTown]) -> Vec<Access> {
        let stops = self
            .company
            .as_ref()
            .map(|c| self.stops(c))
            .unwrap_or_default();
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
        let periods = if self.annual > 0.0 { 3.0 } else { 1.0 };
        estimate.profit() >= LINE_PROFIT_LEAST
            && earned >= vehicle.price * f64::from(estimate.vehicles)
            && earned * periods >= estimate.capital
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

#[derive(Clone, Copy, Debug)]
struct Market {
    people: u32,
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
    model: Option<usize>,
    estimate: econ::Estimate,
    round: f64,
}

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

fn bus_ends(c: &AiCompany, line: &AiLine) -> Option<[P; 2]> {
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
}

impl<'a> Budget<'a> {
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn new(brain: &'a Brain) -> Option<Self> {
        let company = brain.company.as_ref()?;
        let speed = f64::from(brain.speed.max(100)) / 100.0;
        let books = money::Books::of(company);
        let free = company.money.saturating_sub(brain.committed());
        Some(Self {
            company,
            books,
            spendable: brain.spendable() as f64,
            uncommitted: free as f64,
            build_seconds: 6.0
                * (brain.profile.action_gap.as_secs_f64() + SETTLE.as_secs_f64())
                * speed,
            max_gap: 300.0 * speed,
            // The first service establishes a business. After that
            // price each expansion against the remaining bank schedule.
            maturity: company
                .infrastructure
                .filter(|_| !company.lines.is_empty())
                .and_then(|_| books.maturity(company, free)),
        })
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
        self.funds_after(estimate, round, 0.0)
    }

    /// A loan debit can land between the station and depot orders.
    /// They are priced together but the second build must still pass
    /// after the company view advances by a month.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn funds_trucks(
        &self,
        mut estimate: econ::Estimate,
        round: f64,
        both: bool,
    ) -> bool {
        if both {
            estimate.capital += self
                .books
                .owing
                .saturating_sub(self.books.earning.min(0))
                .max(0) as f64;
        }
        self.funds(estimate, round)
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
            // There must still be a year to open and a normal payback
            // period left. Do not spend extra on a dear garage or
            // count any future fare as money in the bank.
            if months < 12.0 * (1.0 + PAYBACK_MOST)
                || a.capital.max(b.capital) > bus.price + spoke.capital
            {
                return None;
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

    fn funds_after(&self, estimate: econ::Estimate, round: f64, dispatch: f64) -> bool {
        let interval = round / f64::from(estimate.vehicles.max(1));
        let opening = money::Opening {
            build_seconds: self.build_seconds,
            first_seconds: dispatch + round * 0.5,
            round_seconds: interval,
            annual_fares: estimate.income,
            annual_running: estimate.running,
            vehicles: estimate.vehicles,
            departure_gap: interval.min(self.max_gap),
        };
        estimate.capital <= self.spendable
            && estimate.capital + opening.reserve_with(self.company, self.books) <= self.uncommitted
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Decline {
    Path,
    Cash,
}

impl Market {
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
        // Keep the 50% margin on demand too before financing a more
        // expensive bus against uncertain ridership. In a contested
        // opening two double-deckers could cost 1.6 million before
        // carrying anyone. Eight years allow one year to open and two
        // 3.5-year payback periods to recover if demand falls short.
        let short_term = on_credit
            && brain.competing
            && budget.company.infrastructure.is_some()
            && budget.company.owed.iter().any(|l| l.months_left <= 96);
        let mut decline = Decline::Path;
        for i in 0..brain.bus_models.len().max(1) {
            let model = brain.bus_models.get(i);
            let mut bus = model.map_or(brain.seen_bus.unwrap_or(BUS_RECKONED), road_runs);
            if self.district {
                bus.capacity = bus.capacity.min(f64::from(TOWN_RIDERS));
            }
            if self.dispatch_seconds(bus) > econ::YEAR * 0.4 {
                continue;
            }
            let limit = if self.trial_share.is_some() { 1 } else { limit };
            let mut view = self;
            if short_term
                && brain
                    .seen_bus
                    .is_some_and(|b| bus.price > CAPITAL_MARGIN * b.price)
            {
                view.people -= view.people / 3;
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
                    (service.estimate.capital * CAPITAL_MARGIN <= budget.spendable)
                        .then_some(service)
                } else {
                    budget
                        .funds(service.estimate, service.round)
                        .then_some(service)
                }
            } else {
                view.funded(bus, legs, service, budget)
            };
            let funded = funded.filter(|s| {
                let e = s.estimate;
                let wait = budget.build_seconds
                    + self.dispatch_seconds(bus)
                    + s.round * 0.5
                    + f64::from(budget.company.month) / 1_000.0;
                budget
                    .maturity
                    .as_ref()
                    .is_none_or(|m| m.permits(m.contribution(e.capital, e.running, e.income, wait)))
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
            // Easy takes the least expensive bus that can actually
            // pay for this service. A cheaper model may fail to
            // cover both the depot and the running costs.
            let mut score = if easy {
                -bus.price
            } else {
                checked.estimate.worth()
            };
            if on_credit {
                let first = self.dispatch_seconds(bus) + checked.round * 0.5;
                score /= 1.0 + first / (PAYBACK_MOST * econ::YEAR);
            }
            if score > best_score {
                checked.model = model.map(|_| i);
                best = Some(checked);
                best_score = score;
            }
        }
        best.ok_or(decline)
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
                && budget.funds_after(e, service.round, self.dispatch_seconds(bus))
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
                f64::from(self.people),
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
const OVERLAP: f64 = 400.0;
const MAX_APPROACH: f64 = 4_500.0;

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
    fn operating_pairs(&self, c: &AiCompany, towns: &[AiTown]) -> BTreeSet<u32> {
        if c.lines.is_empty() {
            return BTreeSet::new();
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
                at.insert(station.id.0, t.id);
            }
        }
        let mut pairs = BTreeSet::new();
        for line in c
            .lines
            .iter()
            .filter(|l| !l.vehicles.is_empty() && self.kind_of(l) == Kind::Bus)
        {
            for (i, s) in line.stops.iter().enumerate() {
                if let Some(&a) = at.get(&s.0) {
                    for &b in line.stops[..i].iter().filter_map(|s| at.get(&s.0)) {
                        if a != b {
                            pairs.insert(bus_pair_key(a, b));
                        }
                    }
                }
            }
        }
        pairs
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
            fleet.seats = fleet.seats.checked_add(seats)?;
            fleet.largest = fleet.largest.max(seats);
            fleet.known += 1;
        }
        Some(fleet)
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
        !self.bus_models.is_empty()
            && l.recent.is_some_and(|p| p > 0)
            && self.bus_queues.get(&l.id.0).is_some_and(|q| q.ready)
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
        // A relief bus starts at the garage. It cannot deliver
        // passengers until it has reached the first stop. Price
        // that drive for the speed of each model on offer.
        let approach =
            if self.profile.difficulty != AiDifficulty::Easy && c.infrastructure.is_some() {
                let depot = self.road_depot(c, line)?;
                P::of(depot.entrance.unwrap_or(depot.at)).flat_distance(a)
            } else {
                0.0
            };
        let load = in_service.smallest;
        let intercity = d >= INTERCITY_FROM;
        // A below-threshold fleet must justify the extra bus on
        // just one loaded leg. Allow for all the unused seats, and
        // never price the spike above the persistent queue.
        let peak = if line.vehicles.len() > 1 && !self.full(line) {
            if !intercity || !self.backlogged(line) {
                return None;
            }
            if in_service.known != line.vehicles.len() {
                return None;
            }
            let baseline = self.bus_queues.get(&line.id.0)?.waiting.min(line.waiting);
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
            let first = drive + 0.5 * f64::from(line.round);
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
            let wait = first + f64::from(c.month) / 1_000.0;
            let costs = model.running as f64;
            if budget.maturity.as_ref().is_some_and(|m| {
                !m.permits(m.contribution(model.price as f64, costs, net + costs, wait))
            }) {
                continue;
            }
            if net * PAYBACK_MOST < model.price as f64 {
                continue;
            }
            let score = net / (model.price as f64 + 500_000.0);
            if best.is_none_or(|(_, old)| score > old) {
                best = Some((model, score));
            }
        }
        best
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

    /// One working stop does not serve every district. If the local
    /// garage is already paid for, test one additional stop against the
    /// journeys still made without a line. No extra intercity revenue.
    pub(super) fn district_bus(&mut self, towns: &[AiTown]) -> bool {
        if self.profile.difficulty == AiDifficulty::Easy
            || !towns.iter().any(|t| t.local_travel.is_some())
        {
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
        let stops = self.stops(c);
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
            let Some(depot) = c.depots.iter().find(|d| {
                d.connected
                    && d.file.as_str() == place::ROAD_DEPOT
                    && P::of(d.at).flat_distance(home) <= DEPOT_REACH
            }) else {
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
                    people,
                    trial_share: Some(BUS_SHARE),
                    district: true,
                    distance,
                    works: Works::road(c, 1, false),
                    dispatch_metres: 0.0,
                    priority: 1.0,
                };
                if let Ok(service) = market.bid(self, [0; 2], 1, &budget, true) {
                    choices.push((
                        service.estimate.worth(),
                        town,
                        hub.at.pos(),
                        to,
                        market,
                        depot,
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
            .map(|(score, town, from, to, market, depot)| Candidate {
                link: Link::District(Box::new(town.clone()), [from, to]),
                market,
                score,
                dispatch: Some(depot.clone()),
                alternate: None,
                local: None,
            })
            .collect();
        self.buses = Search {
            pending,
            best: None,
            shared: false,
        };
        self.stage = Stage::BusRoad { outward: None };
        true
    }

    /// Two independent openings and a spare in case of a failed
    /// road or another company's arrival. A three-way hub is just
    /// one opportunity here. This only informs the choice of credit.
    /// Each actual route will still need a quote in both directions.
    pub(super) fn spare_markets(&self, towns: &[AiTown]) -> bool {
        let (Some(c), Some(light)) = (self.company.as_ref(), self.seen_bus) else {
            return false;
        };
        let works = Works::road(c, 2, true);
        let mut options = Vec::new();
        for (i, j) in journeys(towns.iter()) {
            let (a, b) = (&towns[i], &towns[j]);
            let people = self.bus_market(a, b);
            let distance = P::of(a.pos).flat_distance(P::of(b.pos));
            if people == 0
                || !(INTERCITY_FROM..=self.profile.cargo_most).contains(&distance)
                || a.centres.is_empty()
                || b.centres.is_empty()
            {
                continue;
            }
            let market = Market {
                people,
                trial_share: None,
                district: false,
                distance,
                works,
                dispatch_metres: 0.0,
                priority: 1.0,
            };
            // No double-decker premium on the strength of a straight
            // line. Include all the bills for a garage in every bid.
            if let Some(profit) = self
                .bus_models
                .iter()
                .map(road_runs)
                .filter(|m| m.price <= 2.0 * light.price)
                .filter_map(|m| market.service(m, [0; 2], 1, true))
                .map(|s| s.estimate.profit())
                .max_by(f64::total_cmp)
            {
                options.push((profit, i, j));
            }
        }
        // A greedy match may miss a third pair. In that case stay
        // with the smaller loan. Never borrow on a shared endpoint.
        options.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut served = Vec::with_capacity(6);
        for (_, a, b) in options {
            if !served.contains(&a) && !served.contains(&b) {
                served.extend([a, b]);
                if served.len() == 6 {
                    return true;
                }
            }
        }
        false
    }

    /// Easy runs from homes to just one other district. Check each
    /// against its own destinations and the cheap bus it will buy.
    /// A small profit in the line window may not pay for a separate
    /// garage and two street stops.
    pub(super) fn easy_district(&self, c: &AiCompany, t: &AiTown, home: bool) -> Option<Pos> {
        let mut bus = self.seen_bus?;
        bus.capacity = bus.capacity.min(f64::from(TOWN_RIDERS));
        let from = P::of(*t.centres.first()?);
        let works = Works::road(c, 2, !home);
        t.centres
            .iter()
            .skip(1)
            .zip(t.local_travel?)
            .filter_map(|(&to, people)| {
                let market = Market {
                    people,
                    trial_share: None,
                    district: true,
                    distance: from.flat_distance(P::of(to)),
                    works,
                    dispatch_metres: 0.0,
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
            people,
            trial_share: None,
            district: false,
            distance: (direct(1) * f64::from(shops) + direct(2) * f64::from(work))
                / (f64::from(shops) + f64::from(work)),
            works: Works::road(c, 2, !home),
            dispatch_metres: 0.0,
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
            people: u32::try_from(willing).unwrap_or_default(),
            trial_share: None,
            district: false,
            distance,
            works: Works::road(c, u32::try_from(stops).unwrap_or(3), true),
            dispatch_metres: 0.0,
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
    pub(super) fn survey_buses(&mut self, towns: &[AiTown], now: Instant) -> bool {
        let bus = self.seen_bus.unwrap_or(BUS_RECKONED);
        let Some(budget) = Budget::new(self) else {
            return false;
        };
        let easy = self.profile.difficulty == AiDifficulty::Easy;
        // Price the number of buses that can actually open the route.
        let limit = self.opening_bus_limit();
        let access = self.access(towns);
        let operating = self.operating_pairs(budget.company, towns);
        // Once two services are running, Easy can send a bus a
        // short way out of town to extend its network. Price the drive
        // from the actual garage door, as on other difficulties.
        let priced = budget
            .company
            .infrastructure
            .is_some_and(|i| i.construction_scale > 0 && i.maintenance_scale > 0);
        let exposed = self.competing
            && !budget.company.owed.is_empty()
            && !budget.books.covered()
            && !budget.company.lines.is_empty()
            && !priced;
        let opening = easy
            && (!priced
                || budget
                    .company
                    .lines
                    .iter()
                    .filter(|l| !l.vehicles.is_empty() && l.problems == 0)
                    .take(2)
                    .count()
                    < 2);
        let reach = if opening || exposed {
            DEPOT_REACH
        } else {
            3_500.0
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
        let reuse_only = self.competing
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
        let taken = |key| {
            self.memo.served.contains(&key)
                || self.memo.given_up.contains(&key)
                || self.given_up.iter().any(|(id, _)| *id == key)
        };
        let mut routes = Vec::new();
        let mut branches = vec![0.0; towns.len()];
        // Below the normal startup budget even Easy has to plan
        // where the second route can share the first garage.
        let find_hub = !easy
            || (self.competing
                && budget.company.lines.is_empty()
                && budget
                    .company
                    .owed
                    .iter()
                    .any(|o| o.terms.amount < money::START_NEED));
        let extension = Works::road(budget.company, 1, false);
        for (i, j) in journeys(towns.iter()) {
            let (a, b) = (&towns[i], &towns[j]);
            let people = self.bus_market(a, b);
            let d = P::of(a.pos).flat_distance(P::of(b.pos));
            if people == 0
                || !(INTERCITY_FROM..=self.profile.cargo_most).contains(&d)
                || a.centres.is_empty()
                || b.centres.is_empty()
                || taken(bus_pair_key(a.id, b.id))
                || operating.contains(&bus_pair_key(a.id, b.id))
                || self.memo.served.contains(&passenger_key(a.id, b.id))
            {
                continue;
            }
            // Which end should house a new depot? Give both towns the
            // same credit for this connection, so only *other* viable
            // branches can break the tie. The score selects the site,
            // never extra fares or collateral. Each later route must
            // still pass its own survey and two-way path check.
            if find_hub && !depots[i] && !depots[j] {
                let branch = Market {
                    people,
                    trial_share: None,
                    district: false,
                    distance: d,
                    works: extension,
                    dispatch_metres: 0.0,
                    priority: 1.0,
                };
                if let Some(s) = branch.service(bus, [0, 0], 1, true) {
                    branches[i] += s.estimate.profit();
                    branches[j] += s.estimate.profit();
                }
            }
            routes.push((i, j, people, d));
        }
        let mut lines = Vec::new();
        let mut trials = Vec::new();
        let mut short = false;
        for &(i, j, people, d) in &routes {
            let (a, b) = (&towns[i], &towns[j]);
            let needs = !depots[i] && !depots[j];
            // Easy spends on reaching a new town before closing
            // a triangle between two places it already serves.
            let remote = needs && !(easy && access[i].served && access[j].served);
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
                _ if needs && (branches[i] - branches[j]).abs() > 1.0 => branches[j] > branches[i],
                _ => b.buildings > a.buildings,
            };
            let (first, second, origin) = if flip { (b, a, j) } else { (a, b, i) };
            let depot = if needs && !remote {
                None
            } else {
                garages[origin]
            };
            let mut new_stops = if budget.company.infrastructure.is_some() {
                access[i].works + access[j].works
            } else {
                2
            };
            let mut market = Market {
                people,
                trial_share: None,
                district: false,
                distance: d,
                works: Works::road(budget.company, new_stops, needs && depot.is_none()),
                dispatch_metres: 0.0,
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
            let share = self.competing
                && !budget.company.lines.is_empty()
                && !budget.books.covered()
                && !budget.company.owed.is_empty()
                && rival_lines(a, b) > 0;
            if (reuse_only || share) && needs && depot.is_none() {
                continue;
            }
            let score = service.estimate.worth() * market.priority;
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
            && !easy
            && priced
            && !routes.is_empty()
            && !self.bus_models.is_empty()
            && !budget.company.depots.is_empty()
            && budget.established();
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
        if lines.is_empty() {
            if !short && self.shared_opening(towns, &routes) {
                return true;
            }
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
        lines.sort_by(|x, y| y.0.total_cmp(&x.0));
        // With the bank waiting, always lead with the best prospect.
        let borrowing = budget.company.loans > 0 && !budget.books.covered();
        let among = if borrowing {
            1
        } else {
            self.profile.pick_among.min(lines.len())
        };
        #[allow(clippy::cast_possible_truncation)]
        let pick = (self.random() % among as u64) as usize;
        if easy
            || (lines[pick].0 >= lines[0].0 * 0.9 && lines[pick].1.priority >= lines[0].1.priority)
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

    /// Look for one pair only if even the best single route could
    /// not pay back its own garage. Compare each branch with the
    /// leading one so far. Check both roads of the winning pair.
    fn shared_opening(&mut self, towns: &[AiTown], routes: &[(usize, usize, u32, f64)]) -> bool {
        let Some(budget) = Budget::new(self) else {
            return false;
        };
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
        if !(starting || expanding)
            || !c
                .infrastructure
                .is_some_and(|i| i.construction_scale > 0 && i.maintenance_scale > 0)
            || routes.len() < 2
        {
            return false;
        }
        if self.profile.difficulty == AiDifficulty::Easy {
            // The first loop kept losing money and closing while
            // the intercity buses dispatched from its garage paid.
            // Keep a viable local opening or an incomplete survey
            // on the ordinary path. Later expansion is independent.
            if !starting
                || !self.competing
                || self.seen_bus.is_none()
                || !towns.iter().any(|t| t.centres.len() >= 2)
                || towns.iter().filter(|t| t.centres.len() >= 2).any(|t| {
                    t.centres.len() != 3
                        || t.local_travel.is_none()
                        || self.easy_district(c, t, false).is_some()
                })
            {
                return false;
            }
        }
        let sites: Vec<_> = towns.iter().map(|t| !self.road_depot_by(t.pos)).collect();
        let works = Works::road(c, 1, false);
        let mut leading: Vec<Option<(usize, Market, Service)>> = vec![None; towns.len()];
        let mut best = None;
        let mut score = 0.0;
        for &(i, j, people, distance) in routes {
            if !sites[i] || !sites[j] || rival_lines(&towns[i], &towns[j]) != 0 {
                continue;
            }
            let market = Market {
                people,
                distance,
                works,
                trial_share: None,
                district: false,
                dispatch_metres: 0.0,
                priority: 1.0,
            };
            let Ok(service) = market.bid(self, [0; 2], 1, &budget, false) else {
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
        let Some((origin, ends)) = best else {
            return false;
        };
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
            shared: true,
        };
        self.stage = Stage::BusRoad { outward: None };
        true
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
        let narrow = marginal(first) || marginal(service);
        let (mut lead, mut start, other) = if service.estimate.profit() > first.estimate.profit() {
            (choice, service, other.link.ends()[1])
        } else {
            (other, first, choice.link.ends()[1])
        };
        let full = Works::road(budget.company, 2, true);
        start.estimate.capital += full.capital - lead.market.works.capital;
        start.estimate.running += full.annual - lead.market.works.annual;
        self.say("found two paying branches for one garage, opens the stronger first".into());
        lead.market.trial_share = Some(BUS_SHARE);
        self.start_bus(lead, start);
        if let Some(project) = &mut self.project {
            project.shared_garage = Some(SharedGarage {
                limit,
                other,
                narrow,
            });
        }
    }

    /// A fast model can reach a stop that only a cheaper bus
    /// could serve profitably. Before giving up the other garage
    /// check that a single model can do both jobs.
    fn quote_drive(&self, choice: &Candidate, depot: &AiDepot, route: &AiRoute) -> Option<f64> {
        let start = choice.link.ends()[0];
        let priced = self
            .company
            .as_ref()?
            .infrastructure
            .is_some_and(|i| i.construction_scale > 0 && i.maintenance_scale > 0);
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
                "plans {}: {} of their people travel between them, reckoned to bring {:.0} a year with {} bus(es) for {:.0}",
                serves.describe(),best.market.people,e.profit(),e.vehicles,e.capital
            ));
        }
        self.start(serves, centres);
        if let Some(p) = self.project.as_mut() {
            p.road_model = service.model.and_then(|i| self.bus_models.get(i).cloned());
            p.depot = best.dispatch;
            p.round = service.round;
            p.fleet = (e.vehicles as usize).clamp(1, FLEET_FIRST_MOST);
        }
    }
}
