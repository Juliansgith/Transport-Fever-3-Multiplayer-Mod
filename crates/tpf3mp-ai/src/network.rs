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

/// All queues in a survey compete for the same cash. Work out the
/// company's bills once, without counting tickets before arrival.
pub(super) struct Relief {
    spendable: i64,
    free: i64,
    shortfall: i64,
    bills: [i64; 12],
}

impl Relief {
    pub(super) fn new(brain: &Brain, company: &AiCompany) -> Self {
        let books = money::Books::of(company);
        Self {
            spendable: brain.spendable(),
            free: company.money.saturating_sub(brain.committed()),
            shortfall: books.annual_shortfall(company),
            bills: money::Books::bills_before_fares(company),
        }
    }

    /// Keep a leg's worth of bills and the debit on arrival, up to
    /// a year. Buses can arrive together on a profitable service.
    fn allowance(&self, month: u32, round: u32, running: i64) -> i64 {
        if month == 0 || round == 0 {
            return self.spendable;
        }
        let leg = (u64::from(round) * 500).div_ceil(u64::from(month));
        let index = usize::try_from(leg).unwrap_or(usize::MAX).min(11);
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
    build_seconds: f64,
    max_gap: f64,
}

impl<'a> Budget<'a> {
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn new(brain: &'a Brain) -> Option<Self> {
        let company = brain.company.as_ref()?;
        let speed = f64::from(brain.speed.max(100)) / 100.0;
        Some(Self {
            company,
            books: money::Books::of(company),
            spendable: brain.spendable() as f64,
            uncommitted: company.money.saturating_sub(brain.committed()) as f64,
            build_seconds: 6.0
                * (brain.profile.action_gap.as_secs_f64() + SETTLE.as_secs_f64())
                * speed,
            max_gap: 300.0 * speed,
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
    /// and one year of bills without a single ticket. Also require
    /// enough net revenue to clear every remaining debit by maturity.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    fn shared_depot_limit(&self, first: Service, second: Service) -> Option<i64> {
        let [loan] = &self.company.owed[..] else {
            return None;
        };
        let months = f64::from(loan.months_left);
        let payment = loan.payment as f64;
        if payment <= 0.0 || months <= 12.0 {
            return None;
        }
        let (a, b) = (first.estimate, second.estimate);
        let capital = a.capital + b.capital;
        let reserve = self.uncommitted - capital - a.running - b.running - 12.0 * payment;
        let profit = a.profit() + b.profit();
        let maturity = reserve + (months - 12.0) * (profit / 12.0 - payment);
        // Keep the 50% cash margin, the payback on both lines and
        // the ability to service the loan even after clearing buildings.
        let extra = reserve
            .min(maturity)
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
            return Some(AiQuestion::BusRoute {
                from: depot.entrance.unwrap_or(depot.at),
                to: a,
            });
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

    /// One off-line trip to an interchange can be cheaper than a
    /// second depot. Only shortlist one nearby depot. Its entrance
    /// and the bus route still need checking before buying any stop.
    fn dispatch_from(c: &AiCompany, at: Pos) -> Option<usize> {
        let distance = |d: &AiDepot| P::of(d.at).flat_distance(P::of(at));
        c.depots
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                d.connected && d.file.as_str() == place::ROAD_DEPOT && distance(d) <= 3_500.0
            })
            .min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)))
            .map(|(i, _)| i)
    }

    /// One more bus for an operating line. Use its measured round and
    /// queue. Faster specifications do not guarantee a shorter trip in
    /// traffic. A slower model might delay vehicles already on the line.
    /// The catalog is only a shortlist. Reprice against the live offer
    /// before ordering, including when a new year has changed the range.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn relief_bus<'a>(
        c: &AiCompany,
        line: &AiLine,
        models: &'a [AiModel],
        budget: &Relief,
    ) -> Option<(&'a AiModel, f64)> {
        let at = |s: &StationId| {
            c.stations
                .iter()
                .find(|st| st.id == *s)
                .map(|st| P::of(st.pos))
        };
        let d = line
            .stops
            .first()
            .and_then(at)?
            .flat_distance(line.stops.last().and_then(at)?);
        let mut pace = u32::MAX;
        let mut load = u32::MAX;
        for v in c.vehicles.iter().filter(|v| v.line == Some(line.id)) {
            if let Some(model) = models.iter().find(|m| m.model == v.model) {
                pace = pace.min(model.speed);
                load = load.min(model.capacity);
            }
        }
        let intercity = d >= INTERCITY_FROM;
        let fleet = line.vehicles.len().max(1) as f64;
        let local = line.profit.max(line.recent.unwrap_or(0).saturating_mul(4)) as f64 / fleet;
        let mut best = None;
        for model in models {
            if !usable_road(model)
                || model.price > budget.allowance(c.month, line.round, model.running)
            {
                continue;
            }
            // If two buses already run and the year's shortfall would
            // eat through the cash left over, wait for a whole busload.
            // A second bus can establish a service in both directions.
            let seats = if load == u32::MAX {
                model.capacity
            } else {
                load.max(model.capacity)
            };
            if line.vehicles.len() >= 2
                && budget.free.saturating_sub(model.price) < budget.shortfall
                && line.waiting < seats
            {
                continue;
            }
            let net = if intercity {
                if pace != u32::MAX && model.speed < pace {
                    continue;
                }
                // One snapshot for the whole line, at most two loads
                // per round. Never multiply by the existing fleet.
                // The queue is a snapshot. Allow for empty seats on
                // the next arrival, once the line has a bus in each
                // direction. Only count the smallest known bus once.
                let unused = if line.vehicles.len() > 1 && load != u32::MAX {
                    f64::from(load) * f64::from(100_u8.saturating_sub(line.load)) / 100.0
                } else {
                    0.0
                };
                let riders = (f64::from(line.waiting) - unused)
                    .max(0.0)
                    .min(2.0 * f64::from(model.capacity));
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
            let score = net / (model.price as f64 + 500_000.0);
            if best.is_none_or(|(_, old)| score > old) {
                best = Some((model, score));
            }
        }
        best
    }

    pub(super) fn price_relief(&self, line: &AiLine) -> bool {
        self.profile.difficulty != AiDifficulty::Easy
            && line.round > 0
            && line.income.is_some()
            && !line.vehicles.is_empty()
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
        let depots: Vec<_> = towns.iter().map(|t| self.road_depot_by(t.pos)).collect();
        let access = self.access(towns);
        let operating = self.operating_pairs(budget.company, towns);
        let remote: Vec<_> = towns
            .iter()
            .enumerate()
            .map(|(i, t)| {
                // A short, checked run from the garage can also serve
                // two new towns. No transfer or speculative fare required.
                if easy || depots[i] {
                    None
                } else {
                    Self::dispatch_from(budget.company, t.pos)
                }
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
            let flip = match (depots[i], depots[j]) {
                (true, false) => false,
                (false, true) => true,
                _ if needs && remote[i].is_some() != remote[j].is_some() => remote[j].is_some(),
                _ if needs && remote[i].is_some() && remote[j].is_some() => {
                    let distance = |n: usize| {
                        remote[n].map_or(f64::INFINITY, |k| {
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
            let depot = if needs { remote[origin] } else { None };
            let new_stops = if budget.company.infrastructure.is_some() {
                access[i].works + access[j].works
            } else {
                2
            };
            let market = Market {
                people,
                trial_share: None,
                district: false,
                distance: d,
                works: Works::road(budget.company, new_stops, needs && depot.is_none()),
                dispatch_metres: 0.0,
                priority: access[i].priority(access[j], false),
            };
            let service = match market.bid(self, [0; 2], limit, &budget, true) {
                Ok(s) => s,
                Err(reason) => {
                    short |= !easy && reason == Decline::Cash;
                    if !easy
                        && budget
                            .company
                            .infrastructure
                            .is_some_and(|info| info.maintenance_scale > 0)
                        && budget.company.owed.is_empty()
                        && rival_lines(a, b) == 0
                    {
                        // A single call at each end may turn a failed
                        // multi-district bid into a viable branch. Only
                        // the first district can supply the transfer.
                        let stops = access[i].first_works + access[j].first_works;
                        let mut trial = market;
                        trial.works = Works::road(budget.company, stops, needs && depot.is_none());
                        trial.priority = access[i].priority(access[j], true);
                        let local = depot.map(|_| Works::road(budget.company, stops, true));
                        trials.push((trial, first, second, depot, local));
                    }
                    continue;
                }
            };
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
            let local = (!reuse_only && !share && depot.is_some())
                .then(|| Works::road(budget.company, new_stops, true));
            lines.push((score, market, first, second, depot, local));
        }
        // The alternative here used to be a speculative single-town
        // loop with a brand new depot. Test a direct service first, only
        // with evidence that our established routes earn enough.
        if lines.is_empty()
            && !short
            && !trials.is_empty()
            && let Some(share) = self.earned_share(budget.company, towns)
        {
            for (mut market, first, second, depot, local) in trials {
                market.trial_share = Some(share);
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
                local,
                link: Link::Towns(Box::new((a.clone(), b.clone()))),
                market,
                score,
            })
            .collect();
        self.stage = Stage::BusRoad { outward: None };
        true
    }

    /// One depot and three stops for two lines. Each has to recover
    /// its own bus and half the common works. The stronger one opens
    /// first and must cover *all* the bills if the other never opens.
    fn share(&self, market: Market, legs: [u32; 2], budget: &Budget<'_>) -> Option<Service> {
        let s = market.bid(self, legs, 1, budget, false).ok()?;
        let whole = Works::road(budget.company, 2, true);
        let mut alone = s.estimate;
        alone.capital += whole.capital - market.works.capital;
        alone.running += whole.annual - market.works.annual;
        (alone.profit() >= LINE_PROFIT_LEAST && budget.funds(alone, s.round)).then_some(s)
    }

    /// Look for one pair only if even the best single route could
    /// not pay back its own garage. Compare each branch with the
    /// leading one so far. Check both roads of the winning pair.
    fn shared_opening(&mut self, towns: &[AiTown], routes: &[(usize, usize, u32, f64)]) -> bool {
        let Some(budget) = Budget::new(self) else {
            return false;
        };
        let c = budget.company;
        if self.profile.difficulty == AiDifficulty::Easy
            || !c.lines.is_empty()
            || !c.stations.is_empty()
            || !c.depots.is_empty()
            || !c.vehicles.is_empty()
            || c.loans != 1
            || c.owed.len() != 1
            || !c
                .infrastructure
                .is_some_and(|i| i.construction_scale > 0 && i.maintenance_scale > 0)
            || routes.len() < 2
        {
            return false;
        }
        let site = Works::road(c, 3, true);
        let works = Works {
            capital: site.capital * 0.5,
            annual: site.annual * 0.5,
        };
        let mut leading: Vec<Option<(usize, Market, Service)>> = vec![None; towns.len()];
        let mut best = None;
        let mut score = 0.0;
        for &(i, j, people, distance) in routes {
            if rival_lines(&towns[i], &towns[j]) != 0 {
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
            let Some(service) = self.share(market, [0; 2], &budget) else {
                continue;
            };
            for (origin, other) in [(i, j), (j, i)] {
                let current = (other, market, service);
                if let Some((end, previous, first)) = leading[origin] {
                    let combined = service.estimate.profit() + first.estimate.profit();
                    if combined > score && budget.shared_depot_limit(first, service).is_some() {
                        score = combined;
                        best = Some((origin, [(end, previous), (other, market)]));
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
            .map(|(i, market)| Candidate {
                link: Link::Towns(Box::new((towns[origin].clone(), towns[i].clone()))),
                market,
                score,
                dispatch: None,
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
            .then(|| self.share(choice.market, legs, &budget))
            .flatten();
        let Some(service) = service else {
            self.given_up.push((choice.link.key(), now + GIVE_UP_FOR));
            self.buses = Search::default();
            self.rest(now);
            return;
        };
        let Some((other, first)) = earlier else {
            self.buses.best = Some((choice, service));
            self.stage = Stage::BusRoad { outward: None };
            return;
        };
        let Some(limit) = budget.shared_depot_limit(first, service) else {
            self.rest(now);
            return;
        };
        let (lead, mut start) = if service.estimate.profit() > first.estimate.profit() {
            (choice, service)
        } else {
            (other, first)
        };
        let full = Works::road(budget.company, 2, true);
        start.estimate.capital += full.capital - lead.market.works.capital;
        start.estimate.running += full.annual - lead.market.works.annual;
        self.say("found two paying branches for one garage, opens the stronger first".into());
        self.start_bus(lead, start);
        if let Some(project) = &mut self.project {
            project.shared_depot_limit = Some(limit);
        }
    }

    pub(super) fn bus_path(&mut self, route: &AiRoute, now: Instant) {
        let Stage::BusRoad { outward } = self.stage else {
            return;
        };
        let mut joined = route.connected && route.edges > 0;
        if let Some(next) = self.buses.pending.front_mut()
            && let Some(depot) = &next.dispatch
            && next.market.dispatch_metres == 0.0
        {
            let from = P::of(depot.entrance.unwrap_or(depot.at));
            let distance = from
                .flat_distance(P::of(next.link.ends()[0]))
                .max(f64::from(route.length));
            let delay = self.seen_bus.unwrap_or(BUS_RECKONED).way(distance);
            if joined && route.length > 0 && distance <= 4_500.0 && delay <= econ::YEAR * 0.4 {
                next.market.dispatch_metres = distance;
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
            let key = choice.link.key();
            self.given_up.push((key, now + GIVE_UP_FOR));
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
