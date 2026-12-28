//! Plan road supplies and allow an extra truck for a recurring
//! bottleneck on a paying route, without counting one queue twice.
use super::*;
use tpf3mp_bridge::ai::AiVehicle;

/// Minimum for a road supplier, including the first round without
/// any fare. A nearby garage can appear while building the outlet.
#[derive(Clone, Copy, Debug)]
pub(super) struct Supply {
    source: Pos,
    quote: TruckQuote,
    depot: Option<Pos>,
    /// One vehicle and one round of running. Reserve at least the
    /// fleet needed for the promised delivery interval.
    vehicle: i64,
    minimum: u32,
    garage: i64,
    priced: usize,
    upkeep: i64,
}

/// The first possible arrival and the share of the receiving plant's
/// free input capacity this service can supply. A chain is a small tree
/// (at most eight legs, no repeated producer).
#[derive(Clone, Copy)]
struct Input {
    plant: Pos,
    arrives: f64,
    share: f64,
}

/// Forecast a fully quoted road chain from the farms back to the
/// outlet. Keep annual operating profit separate from the cash the
/// company will have when the bank takes its last payment.
struct Projection<'a> {
    bank: Option<&'a money::Schedule>,
    annual: f64,
    capital: f64,
    cash: money::Proceeds,
    inputs: [Option<Input>; chain::MOST_LEGS],
}

impl Projection<'_> {
    fn record(&mut self, fleet: econ::Estimate, works: network::Works, income: f64, first: f64) {
        let running = fleet.running + works.annual;
        self.annual += income - running;
        self.capital += fleet.capital;
        if let Some(bank) = self.bank {
            let net = bank.contribution(fleet.capital, running, income, first);
            for (cash, amount) in self.cash.iter_mut().zip(net) {
                *cash += amount;
            }
        }
    }

    fn pays(&self, opening: bool) -> bool {
        self.annual > 0.0
            && self.bank.is_none_or(|bank| {
                if opening {
                    bank.clears(self.cash)
                } else {
                    bank.permits(self.cash)
                }
            })
    }

    /// An idle factory waits for its last input. Use the least
    /// supplied input's share of spare capacity, since a production
    /// recipe is not reported. Never exceed a buyer's current order.
    fn capacity(&self, from: &AiIndustry, to: &Taker, cargo: &ResName, starts: f64) -> (f64, f64) {
        let mut first = starts;
        let mut share = 1.0_f64;
        for input in self.inputs.iter().flatten().filter(|i| i.plant == from.pos) {
            first = first.max(input.arrives);
            share = share.min(input.share);
        }
        let rated = from
            .outputs
            .iter()
            .find(|o| o.cargo == *cargo)
            .map_or(0, |o| o.most);
        let units = (share * f64::from(rated)).min(f64::from(chain::ceiling(from, to, cargo)));
        (units, first)
    }
}

/// All compatible outlet models face the same loan schedule and
/// quoted suppliers. Compute those once per construction decision.
pub(super) struct ChainCheck<'a> {
    outlet: (&'a AiIndustry, &'a Taker, &'a ResName),
    inputs: Vec<(&'a chain::Leg, &'a Supply, network::Works)>,
    bank: Option<money::Schedule>,
    limit: u32,
    opening: bool,
    both: bool,
}

impl ChainCheck<'_> {
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn worth(
        &self,
        quote: TruckQuote,
        e: econ::Estimate,
        costs: network::Works,
        budget: &network::Budget<'_>,
    ) -> Option<f64> {
        if self.inputs.is_empty() || self.inputs.len() >= chain::MOST_LEGS {
            return None;
        }
        let mut sales = Projection {
            bank: self.bank.as_ref(),
            annual: 0.0,
            capital: 0.0,
            cash: money::Proceeds::default(),
            inputs: [None; chain::MOST_LEGS],
        };
        let mut reserved = e;
        for (i, &(leg, bill, work)) in self.inputs.iter().enumerate().rev() {
            let Taker::Industry(plant) = &leg.to else {
                return None;
            };
            let room = chain::input_room(plant, &leg.cargo);
            if room == 0 {
                return None;
            }
            let fleet = bill.funded(self.limit, &mut reserved, |next| {
                budget.funds_trucks(next, quote, self.both)
            })?;
            let q = bill.quote;
            let starts = (i + 2) as f64 * budget.build_seconds;
            let (units, ready) = if q.units == 0.0 {
                sales.capacity(&leg.from, &leg.to, &leg.cargo, starts)
            } else {
                (q.units, starts)
            };
            let volume = q.road.cargo(units, q.truck, fleet.vehicles, 0.0);
            let arrives = ready + q.first_delivery();
            sales.inputs[i] = Some(Input {
                plant: plant.pos,
                arrives,
                share: volume.carried / f64::from(room),
            });
            sales.record(fleet, work, volume.income, arrives);
        }
        let (from, to, cargo) = self.outlet;
        let (units, ready) = sales.capacity(from, to, cargo, budget.build_seconds);
        let volume = quote.road.cargo(units, quote.truck, e.vehicles, 0.0);
        sales.record(e, costs, volume.income, ready + quote.first_delivery());
        sales
            .pays(self.opening)
            .then(|| econ::worth(sales.annual, sales.capital))
    }
}

impl Supply {
    /// Each minimum fleet is already reserved. A larger fleet must
    /// also fit before counting sales, with a round of running costs.
    #[allow(clippy::cast_precision_loss)]
    fn funded(
        &self,
        limit: u32,
        reserved: &mut econ::Estimate,
        fits: impl Fn(econ::Estimate) -> bool,
    ) -> Option<econ::Estimate> {
        for n in (self.minimum..=limit).rev() {
            let fleet = self.quote.chain_service(n, self.garage_cost())?;
            let more = fleet.vehicles.checked_sub(self.minimum)?;
            let mut next = *reserved;
            next.capital += f64::from(more) * self.vehicle as f64;
            if more == 0 || fits(next) {
                *reserved = next;
                return Some(fleet);
            }
        }
        None
    }

    #[allow(clippy::cast_precision_loss)]
    fn garage_cost(&self) -> f64 {
        if self.depot.is_none() {
            self.garage as f64
        } else {
            0.0
        }
    }
}

impl Brain {
    /// Hold only the inputs still waiting. Removing a leg releases
    /// exactly its own allowance for the real quotations. No old
    /// reservation follows a failed chain into a new one.
    pub(super) fn supply_cost(&self) -> i64 {
        self.chain.iter().fold(0_i64, |total, leg| {
            let Some(bill) = self.supplies.iter().find(|q| q.source == leg.from.pos) else {
                return total;
            };
            let garage = if bill.depot.is_some_and(|at| {
                self.company.as_ref().is_some_and(|c| {
                    c.depots
                        .iter()
                        .any(|d| d.at == at && d.connected && d.file.as_str() == place::ROAD_DEPOT)
                })
            }) {
                0
            } else {
                bill.garage.saturating_add(bill.upkeep)
            };
            total
                .saturating_add(bill.vehicle.saturating_mul(i64::from(bill.minimum)))
                .saturating_add(garage)
        })
    }

    /// Before placing a town terminal for an idle plant, establish
    /// whether its suppliers can support it. An input may instead be
    /// a rail project with its own quotation. Give no credit for
    /// unpriced suppliers against a loan.
    pub(super) fn chain_check<'a>(&'a self, project: &'a Project) -> Option<ChainCheck<'a>> {
        let c = self.company.as_deref()?;
        let Serves::Cargo {
            from,
            to: buyer @ Taker::Town { .. },
            cargo,
        } = &project.serves
        else {
            return None;
        };
        if self.chain.is_empty() {
            return None;
        }
        // Price the entire chain instead of counting reservations twice.
        let free = c.money.saturating_sub(self.committed_departures());
        let bank = money::Books::of(c).maturity(c, free);
        // Where the game reported no infrastructure account, the
        // normal cash and delivery checks still apply to every leg.
        if bank.is_none() && c.infrastructure.is_none() {
            return None;
        }
        let mut inputs = Vec::with_capacity(self.chain.len());
        for leg in &self.chain {
            let Some(bill) = self.supplies.iter().find(|q| q.source == leg.from.pos) else {
                bank.as_ref()?;
                inputs.clear();
                break;
            };
            let work = network::Works::freight(Some(c), false, bill.depot.is_none());
            inputs.push((leg, bill, work));
        }
        Some(ChainCheck {
            outlet: (from, buyer, cargo),
            inputs,
            bank,
            limit: self.opening_limit(),
            opening: c.lines.is_empty(),
            both: project.station_pending.is_some(),
        })
    }

    /// One slow or oversized model need not rule out a useful input.
    /// Reserve the least number of the chosen trucks that can deliver
    /// in time, subject to the capacity the producer can actually fill.
    pub(super) fn chain_truck(
        &self,
        mut models: Vec<AiModel>,
        quote: TruckQuote,
        ceiling: u32,
    ) -> Option<(AiModel, u32)> {
        let limit = self.opening_limit();
        // The general catalogue is ranked per tonne-kilometre.
        // On this road extra capacity may never be used. Keep the
        // volume the general choice could carry, then compare the
        // price and five years of running the usable fleets. For an
        // idle mill this only ranks trucks. It cannot fund a purchase.
        models.retain(|m| quote.for_model(m, limit).is_some());
        let model = if self.profile.best_models && (quote.units > 0.0 || ceiling > 0) {
            let demand = if quote.units > 0.0 {
                quote.units
            } else {
                f64::from(ceiling)
            };
            let option = |m: &AiModel| {
                let e = quote.for_model(m, limit)?;
                let carried = quote
                    .road
                    .cargo(demand, road_runs(m), e.vehicles, 0.0)
                    .carried;
                Some((carried, e.capital + 5.0 * e.running))
            };
            let floor = option(self.pick_model(&models, None)?)?.0;
            models
                .into_iter()
                .filter_map(|m| {
                    let (carried, cost) = option(&m)?;
                    (carried >= floor).then_some((m, carried, cost))
                })
                .min_by(|a, b| {
                    a.2.total_cmp(&b.2)
                        .then_with(|| b.1.total_cmp(&a.1))
                        .then_with(|| b.0.speed.cmp(&a.0.speed))
                })?
                .0
        } else {
            self.pick_model(&models, None)?.clone()
        };
        let minimum = (1..=limit).find(|&n| quote.for_model(&model, n).is_some())?;
        Some((model, minimum))
    }

    /// The general truck catalogue need not contain a vehicle suited
    /// to this input. Use the same selection as at dispatch, then
    /// check again before ordering. Both industry stations exist.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    pub(super) fn price_input(
        &mut self,
        leg: usize,
        road: econ::Road,
        depot: Option<(Pos, f64)>,
        models: Vec<AiModel>,
        now: Instant,
    ) {
        let Some(input) = self.chain.get(leg) else {
            self.chain.clear();
            self.rest(now);
            return;
        };
        let source = input.from.pos;
        let output = input.from.outputs.iter().find(|o| o.cargo == input.cargo);
        let room = match &input.to {
            Taker::Industry(works) => chain::input_room(works, &input.cargo),
            Taker::Town { .. } => 0,
        };
        let quote = TruckQuote {
            units: f64::from(output.map_or(0, |o| room.min(unshipped(&input.from, o)))),
            delivery_seconds: output.and_then(|o| o.delivery_seconds).unwrap_or_default(),
            truck: TRUCK_RECKONED,
            dispatch_metres: depot.map_or(0.0, |(_, metres)| metres),
            road,
        };
        let Some((model, minimum)) = self.chain_truck(
            models,
            quote,
            chain::ceiling(&input.from, &input.to, &input.cargo),
        ) else {
            let key = destination_key(route_key(source, input.cargo.as_str()), &input.to);
            self.blocked_roads.push((key, Due::At(now + GIVE_UP_FOR)));
            self.say(format!(
                "no truck for its chain's {} from {} to {}; built none of it",
                cargo_name(input.cargo.as_str()),
                input.from.name.as_str(),
                input.to.name()
            ));
            self.chain.clear();
            self.stage = Stage::Survey;
            return;
        };
        let works = network::Works::freight(self.company.as_deref(), false, true);
        let years = road.round(road_runs(&model)) / econ::YEAR;
        self.supplies.push(Supply {
            source,
            quote: TruckQuote {
                truck: road_runs(&model),
                ..quote
            },
            depot: depot.map(|(at, _)| at),
            vehicle: model
                .price
                .saturating_add((model.running as f64 * years).ceil() as i64),
            minimum,
            garage: works.capital.ceil() as i64,
            priced: 0,
            upkeep: (works.annual * years).ceil() as i64,
        });
        // A garage for an earlier source can cover a nearby farm.
        // Farther out, check a real site before paying for the outlet.
        let reach = DEPOT_REACH + f64::from(DEPOT_SEARCH_CARGO);
        if depot.is_some()
            || self
                .chain
                .iter()
                .take(leg)
                .any(|l| P::of(source).flat_distance(P::of(l.from.pos)) <= reach)
        {
            self.check_chain_roads(leg + 1, now);
        } else {
            self.stage = Stage::ChainStreets { leg };
        }
    }

    pub(super) fn input_streets(&mut self, leg: usize, mut streets: Vec<AiStreet>) {
        let centre = P::of(self.chain[leg].from.pos);
        let to = P::of(self.chain[leg].to.pos());
        streets.retain(|street| {
            let at = place::middle(street);
            depot_street(street) && centre.flat_distance(at) > 60.0 && to.flat_distance(at) > 60.0
        });
        let distance = |s: &AiStreet| place::middle(s).flat_distance(centre);
        streets.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
        streets.truncate(DEPOT_STREETS);
        self.stage = Stage::ChainDepot {
            leg,
            streets: streets.into(),
            attempt: 0,
        };
    }

    /// Stop at an ordinary quote, or compare the usual number of
    /// prices on difficult terrain. Survey again at build time.
    pub(super) fn input_site(
        &mut self,
        leg: usize,
        streets: &[AiStreet],
        attempt: usize,
        now: Instant,
    ) -> Option<Out> {
        for i in attempt..streets.len() * 2 {
            let street = &streets[i / 2];
            let side = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
            #[allow(clippy::cast_possible_wrap)]
            let seed = (self.random() >> 33) as i64;
            if let Some((_, build)) = place::depot(
                street,
                side,
                self.year(),
                seed,
                &format!("{} Depot", self.name),
            ) {
                if let Stage::ChainDepot { attempt, .. } = &mut self.stage {
                    *attempt = i + 1;
                }
                return self.verdict(&Action::BuildConstruction(build), now);
            }
        }
        let input = &self.chain[leg];
        if self
            .supplies
            .last()
            .is_some_and(|q| q.source == input.from.pos && q.priced > 0)
        {
            self.check_chain_roads(leg + 1, now);
            return None;
        }
        let key = destination_key(route_key(input.from.pos, input.cargo.as_str()), &input.to);
        self.blocked_roads.push((key, Self::road_retry(now)));
        self.say(format!(
            "no garage site by {} for its chain; built none of it",
            input.from.name.as_str()
        ));
        self.chain.clear();
        self.stage = Stage::Survey;
        None
    }

    pub(super) fn input_quoted(&mut self, leg: usize, cost: i64, now: Instant) {
        if let Some(bill) = self
            .supplies
            .last_mut()
            .filter(|q| q.source == self.chain[leg].from.pos)
        {
            let cost = cost.max(0);
            let ordinary = network::Works::freight(self.company.as_deref(), false, true);
            bill.garage = if bill.priced == 0 {
                cost
            } else {
                bill.garage.min(cost)
            };
            bill.priced += 1;
            #[allow(clippy::cast_precision_loss)]
            if bill.priced >= DEPOT_PRICED || bill.garage as f64 <= ordinary.capital {
                self.check_chain_roads(leg + 1, now);
            }
        } else {
            self.chain.clear();
            self.rest(now);
        }
    }
}

pub(super) fn depot_street(s: &AiStreet) -> bool {
    place::entrance_street(s) && s.length >= 40
}

impl TruckQuote {
    /// The empty trip to the source earns nothing. Allow the longer
    /// direction of the measured road for the first loaded delivery.
    pub(super) fn first_delivery(self) -> f64 {
        // When the two street searches overlap, the pathfinder
        // checked the road to the buyer. That is the paid leg, not
        // a measured trip to the source. Keep the usual stop allowance.
        let drive = if self.dispatch_metres > network::OVERLAP {
            self.truck.way(self.dispatch_metres)
        } else {
            0.0
        };
        self.road.arrival(self.truck, drive)
    }

    pub(super) fn for_model(self, model: &AiModel, limit: u32) -> Option<econ::Estimate> {
        Self {
            truck: road_runs(model),
            ..self
        }
        .chain_service(limit, 0.0)
    }

    pub(super) fn survey(
        self,
        works: network::Works,
        limit: u32,
        light: Option<econ::Runs>,
    ) -> Option<(Self, econ::Estimate)> {
        let mut best = self.service(works, limit).map(|e| (self, e));
        if let Some(truck) = light {
            let alternative = Self { truck, ..self };
            if let Some(e) = alternative.service(works, limit)
                && best.is_none_or(|(_, heavy)| e.worth() > heavy.worth())
            {
                best = Some((alternative, e));
            }
        }
        best
    }

    /// The outlet pays for all legs. For known production use
    /// the same test as a standalone road. An idle mill has no
    /// queue to measure. Price the smallest fleet that can meet
    /// the target with an average wait, without crediting a fare.
    pub(super) fn chain_service(self, limit: u32, capital: f64) -> Option<econ::Estimate> {
        let mut e = self.road.cargo(self.units, self.truck, limit, capital);
        if self.units == 0.0 {
            let half_round = self.road.round(self.truck) * 0.5;
            e.vehicles = (1..=limit).find(|&n| {
                self.road.arrival(self.truck, half_round / f64::from(n))
                    <= f64::from(self.delivery_seconds)
            })?;
            e.capital = capital + self.truck.price * f64::from(e.vehicles);
            e.running = self.truck.running * f64::from(e.vehicles);
            return Some(e);
        }
        self.road
            .delivers(self.truck, e.vehicles, self.delivery_seconds)
            .then_some(e)
    }

    /// Round up the fleet only if the last load can pay for the truck.
    /// A smaller fleet still has to get its cargo there within its delivery target.
    pub(super) fn service(self, works: network::Works, limit: u32) -> Option<econ::Estimate> {
        let price = |n| {
            let mut e = self.road.cargo(self.units, self.truck, n, works.capital);
            e.running += works.annual;
            e
        };
        let mut e = price(limit);
        if e.vehicles > 1 {
            let lean = price(e.vehicles - 1);
            if (e.profit() - lean.profit()) * PAYBACK_MOST < self.truck.price
                && self
                    .road
                    .delivers(self.truck, lean.vehicles, self.delivery_seconds)
            {
                e = lean;
            }
        }
        (self
            .road
            .delivers(self.truck, e.vehicles, self.delivery_seconds)
            && works.pays(e, self.truck))
        .then_some(e)
    }
}

#[derive(Clone, Debug)]
struct Order {
    town: TownId,
    cargo: ResName,
    model: AiModel,
    annual: f64,
    ceiling: u32,
    quote: TruckQuote,
}

/// Observe in game months, regardless of the driver's poll rate.
#[derive(Clone, Copy, Debug)]
struct Reading {
    id: VehicleId,
    age: u16,
}

impl Reading {
    fn elapsed(self, vehicle: &AiVehicle) -> Option<f64> {
        if self.id != vehicle.id {
            return None;
        }
        Some(f64::from(vehicle.age.checked_sub(self.age)?) * econ::YEAR / 12.0)
    }
}

/// A paid delivery, room to sell another load and goods to send.
/// Use two surveys at least a round apart, never the number of polls.
#[derive(Clone, Copy, Debug)]
struct Surplus {
    since: Reading,
    seen: Reading,
    fleet: usize,
    annual: u32,
    // If the load was already at the terminal, the queue must
    // persist between the two independent market readings.
    queued: bool,
}

impl Order {
    fn available(&self, source: &AiIndustry, town: &AiTown, waiting: u32) -> Option<(u32, bool)> {
        let need = town.needs.iter().find(|n| n.cargo == self.cargo)?;
        let crop = source.outputs.iter().find(|o| o.cargo == self.cargo)?;
        let sent = crop.shipped?;
        if source.carried > 0 || need.supply == 0 || sent == 0 {
            return None;
        }
        // A first shipment may clear an entire factory yard. The
        // line's terminal is a second place to see a load. Unlike
        // dedicated stocks it cannot distinguish two outputs.
        let queued = crop.stock? < self.model.capacity;
        if queued && (source.outputs.len() != 1 || waiting < self.model.capacity) {
            return None;
        }
        let spare = crop
            .per_year
            .saturating_sub(sent)
            .min(need.limit.saturating_sub(need.supply));
        // Reserve every other customer's orders. Do not treat stored
        // units as another year's production or as a queue of orders.
        (spare > 0).then(|| (spare.saturating_add(sent.min(need.supply)), queued))
    }
}

/// Driver-local only. If the driver changes or the trucks are of an
/// unknown model, the ordinary large-backlog rule is still available.
#[derive(Clone, Debug, Default)]
pub(super) struct Service {
    order: Option<Order>,
    paid: Option<Reading>,
    queue: Option<Reading>,
    surplus: Option<Surplus>,
    growing: bool,
}

impl Service {
    pub(super) fn order(
        &mut self,
        town: &AiTown,
        cargo: &ResName,
        model: &AiModel,
        quote: TruckQuote,
    ) {
        if let Some(need) = town.needs.iter().find(|n| n.cargo == *cargo) {
            self.order = Some(Order {
                town: town.id,
                cargo: cargo.clone(),
                model: model.clone(),
                annual: quote.units,
                ceiling: need.limit,
                quote,
            });
        }
    }

    /// Keep a bound on the annual volume proposed for the line. Public
    /// growth in the town's order may add room. Its own deliveries do
    /// not count against the estimate a second time.
    pub(super) fn refresh(&mut self, towns: &[AiTown]) {
        if let Some(order) = &mut self.order
            && let Some(need) = towns
                .iter()
                .find(|t| t.id == order.town)
                .and_then(|t| t.needs.iter().find(|n| n.cargo == order.cargo))
        {
            order.annual = (order.annual + f64::from(need.limit) - f64::from(order.ceiling))
                .clamp(0.0, f64::from(need.limit));
            order.ceiling = need.limit;
        }
    }

    pub(super) fn model(&self) -> Option<&AiModel> {
        self.order.as_ref().map(|o| &o.model)
    }

    fn survey_surplus(
        &self,
        company: &super::Report,
        line: &AiLine,
        towns: &[AiTown],
        industries: &[AiIndustry],
    ) -> Option<Surplus> {
        let order = self.order.as_ref()?;
        let source = *line.stops.first()?;
        let fleet = line.vehicles.len();
        if line.round == 0
            || fleet == 0
            || line.problems > 0
            || !Brain::seasoned(company, line, 2.0)
            || line.income.is_none_or(|v| v <= 0)
            || line.profit <= 0
        {
            return None;
        }
        // Public shipments are across all operators. Without an exclusive
        // origin they cannot be attributed to this outlet.
        if company
            .lines
            .iter()
            .any(|other| other.id != line.id && other.stops.first() == Some(&source))
        {
            return None;
        }
        let origin = industries.iter().find(|i| i.station == Some(source))?;
        let buyer = towns.iter().find(|t| t.id == order.town)?;
        let (annual, queued) = order.available(origin, buyer, line.waiting)?;
        let oldest = company.on(line).max_by_key(|v| v.age)?;
        let seen = Reading {
            id: oldest.id,
            age: oldest.age,
        };
        let since = self
            .surplus
            .filter(|s| s.fleet == fleet && s.since.elapsed(oldest).is_some())
            .map_or(seen, |s| s.since);
        Some(Surplus {
            since,
            seen,
            fleet,
            annual,
            queued,
        })
    }

    fn observe(&mut self, line: &AiLine, oldest: &AiVehicle) {
        self.growing = false;
        let reading = Reading {
            id: oldest.id,
            age: oldest.age,
        };
        let paying = line.round > 0
            && line.problems == 0
            && line.profit > 0
            && line.income.is_some_and(|n| n > 0);
        if paying {
            self.paid = Some(reading);
        }
        self.surplus = self.surplus.filter(|s| {
            paying
                && (!s.queued
                    || self
                        .order
                        .as_ref()
                        .is_some_and(|o| line.waiting >= o.model.capacity))
                && line.vehicles.len() == s.fleet
                && s.seen
                    .elapsed(oldest)
                    .is_some_and(|age| age <= econ::YEAR.max(f64::from(line.round)))
        });
        if let Some(offer) = &self.order
            && paying
            && offer.model.capacity > 0
            && line.waiting >= offer.model.capacity
        {
            let since = self.queue.and_then(|m| m.elapsed(oldest));
            if let Some(seconds) = since {
                // A truckload has persisted for at least one departure
                // interval. Age is in whole months, so wait at least one.
                let fleet = u32::try_from(line.vehicles.len()).unwrap_or(0);
                self.growing = seconds * f64::from(fleet) >= f64::from(line.round);
            } else {
                self.queue = Some(reading);
            }
        } else {
            self.queue = None;
        }
    }

    /// A truck may arrive at a buyer that has just filled its annual
    /// order. A light load with a queue is not evidence that trucks are
    /// redundant. Give a previously earning line one more round if its
    /// receipts briefly drop to zero. A fault or a continuing loss must
    /// still be dealt with.
    pub(super) fn awaiting_delivery(&self, line: &AiLine, vehicles: &[&AiVehicle]) -> bool {
        if line.problems > 0 || line.waiting == 0 {
            return false;
        }
        if line.profit > 0 && line.income.is_some_and(|n| n > 0) {
            return true;
        }
        line.income == Some(0)
            && self.paid.is_some_and(|paid| {
                vehicles
                    .iter()
                    .filter_map(|v| paid.elapsed(v))
                    .any(|time| time < f64::from(line.round))
            })
    }

    /// A full outward run and empty return show at most 50% in the
    /// capacity chart. Size a queue in truckloads, not trainloads.
    pub(super) fn more_trucks(&self, line: &AiLine, threshold: u8) -> Option<bool> {
        let offer = self.order.as_ref()?;
        if line.round == 0 || offer.model.capacity == 0 {
            return None;
        }
        let n = u32::try_from(line.vehicles.len()).ok()?;
        let truck = offer.quote.truck;
        let measured = truck.capacity * econ::YEAR / f64::from(line.round);
        let stocked = self.surplus.filter(|s| {
            let months = s.seen.age.saturating_sub(s.since.age);
            #[allow(clippy::cast_precision_loss)]
            let earnings = line.profit as f64;
            f64::from(months) * econ::YEAR / 12.0 >= f64::from(line.round)
                && earnings * PAYBACK_MOST >= truck.price * f64::from(n)
        });
        let busy = line.waiting >= upkeep::CARGO_BACKLOG
            || ((self.growing || stocked.is_some()) && line.load.saturating_mul(2) >= threshold);
        let annual = stocked.map_or(offer.annual, |s| f64::from(s.annual));
        let next = (annual - f64::from(n) * measured).min(measured);
        let marginal = offer.quote.road.cargo(next, truck, 1, 0.0);
        Some(
            busy && marginal
                .payback()
                .is_some_and(|years| years <= PAYBACK_MOST),
        )
    }
}

impl Brain {
    pub(super) fn freight_markets(&mut self, towns: &[AiTown], industries: &[AiIndustry]) {
        let Some(company) = self.company.as_ref() else {
            return;
        };
        for line in company.lines.iter() {
            if let Some(service) = self.freight.get_mut(&line.id.0) {
                service.refresh(towns);
                service.surplus = service.survey_surplus(company, line, towns, industries);
            }
        }
    }

    pub(super) fn observe_freight(&mut self, company: &super::Report) {
        self.freight
            .retain(|id, _| company.lines.iter().any(|l| l.id.0 == *id));
        for line in company.lines.iter() {
            if self.kind_of(line) != Kind::Truck {
                continue;
            }
            let service = self.freight.entry(line.id.0).or_default();
            let fleet = company.on(line);
            if let Some(offer) = &service.order
                && fleet.clone().any(|v| v.model != offer.model.model)
            {
                service.order = None;
            }
            if let Some(oldest) = fleet.max_by_key(|v| v.age) {
                service.observe(line, oldest);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct Access {
    // An input is checked before paying for the outlet. Check again
    // when building its line, since the depot list can change.
    input: Option<usize>,
    lengths: [u32; 2],
    ends: [Pos; 2],
    depot: AiDepot,
    alternate: Option<AiDepot>,
}

impl Access {
    pub(super) fn question(&self) -> AiQuestion {
        let (from, to) = network::approach(&self.depot, self.ends);
        AiQuestion::Route { from, to }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Plan {
    depot: Option<AiDepot>,
    leg: CargoRoute,
    quote: TruckQuote,
    estimate: econ::Estimate,
}

impl Brain {
    /// Reuse a working supplier only when its output is unambiguous and
    /// each earlier customer can be accounted for. A new line, a closed
    /// outlet, a shared producer or incomplete observations are no basis
    /// for selling the same goods again.
    pub(super) fn spare_output(
        &self,
        from: &AiIndustry,
        key: u32,
        towns: &[AiTown],
    ) -> Option<u32> {
        let [output] = &from.outputs[..] else {
            return None;
        };
        if self.profile.difficulty == AiDifficulty::Easy || from.carried > 0 || from.shipped == 0 {
            return None;
        }
        let station = from.station?;
        let company = self.company.as_ref()?;
        let mut outlets = 0;
        for l in company
            .lines
            .iter()
            .filter(|l| l.stops.first() == Some(&station))
        {
            // The first trucks have had two turns to deliver and are
            // earning. A recently added truck need not itself be old.
            if self.kind_of(l) != Kind::Truck
                || l.problems > 0
                || l.profit <= 0
                || l.round == 0
                || l.income.is_none_or(|n| n <= 0)
                || !Self::seasoned(company, l, 2.0)
                || self.owed.iter().any(|o| o.line == l.id)
                || !self
                    .memo
                    .cargo_lines
                    .iter()
                    .any(|(id, cargo)| *id == l.id.0 && cargo == output.cargo.as_str())
                || self.memo.chains.iter().any(|chain| chain.contains(&l.id.0))
            {
                return None;
            }
            outlets += 1;
        }
        let mut booked = 0u32;
        let mut buyers = 0;
        for town in towns
            .iter()
            .filter(|t| self.memo.served.contains(&buyer_key(key, t.id)))
        {
            let need = town.needs.iter().find(|n| n.cargo == output.cargo)?;
            // Require deliveries to the first buyer. Reserve its full
            // annual order, even during a gap between truck arrivals.
            if need.supply == 0 || need.supply.saturating_mul(2) < need.limit {
                return None;
            }
            booked = booked.saturating_add(need.limit);
            buyers += 1;
        }
        (outlets > 0 && outlets == buyers)
            .then(|| output.per_year.saturating_sub(booked.max(from.shipped)))
    }

    fn skip_road(&mut self, from: &AiIndustry, to: &Taker, cargo: &ResName, now: Instant) {
        if self.chain_group.is_some() || !self.chain.is_empty() {
            let route = destination_key(route_key(from.pos, cargo.as_str()), to);
            self.blocked_roads.push((route, Self::road_retry(now)));
            self.say("found no road for its chain's leg; gave up on the rest".into());
            self.chain.clear();
            self.routes.clear();
            self.stage = Stage::Survey;
            return;
        }
        self.blocked_roads.push((
            destination_key(route_key(from.pos, cargo.as_str()), to),
            Due::At(now + GIVE_UP_FOR),
        ));
        self.next_buyer();
    }

    /// Check both ways before buying the first terminal. The load pays
    /// over the direct distance, but the return also ties up the truck.
    pub(super) fn on_route(&mut self, route: &AiRoute, now: Instant) {
        let Stage::Route { outward } = self.stage else {
            return;
        };
        if self.routes.is_empty() {
            self.stage = Stage::Survey;
            return;
        }
        let joined = route.connected && route.edges > 0;
        if joined && outward.is_none() {
            self.stage = Stage::Route {
                outward: Some(route.length),
            };
            return;
        }
        if let Some(first) = outward.filter(|_| joined) {
            self.check_truck_access(None, [first, route.length], now);
        } else {
            let leg = self.routes.remove(0).leg;
            self.skip_road(&leg.from, &leg.to, &leg.cargo, now);
        }
    }

    /// An operating road business can try its existing garage
    /// further out for a direct delivery. Production chains have
    /// already budgeted for a local garage at each new source.
    pub(super) fn pickup_reach(&self) -> f64 {
        if self.chain_group.is_none()
            && self.chain.is_empty()
            && self.company.as_ref().is_some_and(|c| {
                network::has_prices(c)
                    && c.lines.iter().any(|l| {
                        !l.vehicles.is_empty()
                            && l.problems == 0
                            && matches!(self.kind_of(l), Kind::Bus | Kind::Truck)
                    })
            })
        {
            network::REGIONAL_DEPOT
        } else {
            DEPOT_REACH
        }
    }

    pub(super) fn check_truck_access(
        &mut self,
        input: Option<usize>,
        lengths: [u32; 2],
        now: Instant,
    ) {
        let leg = match input {
            Some(i) => &self.chain[i],
            None => &self.routes[0].leg,
        };
        let at = leg.from.pos;
        let reach = if input.is_none() {
            self.pickup_reach()
        } else {
            DEPOT_REACH
        };
        if let Some(c) = self.company.as_ref()
            && let Some((i, _)) = network::garage(c, at, None, reach, None)
        {
            let alternate =
                network::garage(c, at, None, reach, Some(i)).map(|(j, _)| c.depots[j].clone());
            self.stage = Stage::TruckAccess(Box::new(Access {
                input,
                lengths,
                ends: [at, leg.to.pos()],
                depot: c.depots[i].clone(),
                alternate,
            }));
        } else {
            self.price_road(input, lengths, None, now);
        }
    }

    pub(super) fn truck_access(&mut self, route: &AiRoute, now: Instant) {
        let Stage::TruckAccess(check) = &mut self.stage else {
            return;
        };
        let drive = network::approach_metres(&check.depot, check.ends[0], route, 1.0);
        if drive.is_none()
            && let Some(other) = check.alternate.take()
        {
            check.depot = other;
            return;
        }
        let depot = drive.map(|metres| (check.depot.clone(), metres));
        let (input, lengths) = (check.input, check.lengths);
        self.price_road(input, lengths, depot, now);
    }

    fn price_road(
        &mut self,
        input: Option<usize>,
        lengths: [u32; 2],
        depot: Option<(AiDepot, f64)>,
        now: Instant,
    ) {
        if let Some(leg) = input {
            self.stage = Stage::ChainModels {
                leg,
                road: econ::Road::new(self.chain[leg].distance(), lengths),
                depot: depot.map(|(d, metres)| (d.at, metres)),
            };
            return;
        }
        let (depot, dispatch_metres) = depot.map_or((None, 0.0), |(d, metres)| (Some(d), metres));
        let TruckRoute {
            leg: CargoRoute { cargo, from, to },
            available: made,
            ..
        } = self.routes.remove(0);
        // What it is reckoned to carry and bring: what its maker makes, and
        // a town may take, over its length.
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
                let room = chain::input_room(industry, &cargo);
                (
                    made.min(room),
                    P::of(from.pos).flat_distance(P::of(industry.pos)),
                )
            }
        };
        // By the road its trucks would drive, where the pathfinder says
        // how long it is: a line reckoned to pay over the straight line may
        // not over a road half as long again. Run 70's stone trucks, 2.8 km
        // from quarry to cement plant by the map and 4.6 km by road, took a
        // year and a half over their first load.
        let road = econ::Road::new(distance, lengths);
        let truck = self.seen_truck.unwrap_or(TRUCK_RECKONED);
        let works = network::Works::freight(
            self.company.as_deref(),
            matches!(to, Taker::Town { .. }),
            depot.is_none(),
        );
        let quote = TruckQuote {
            units: f64::from(units),
            dispatch_metres,
            delivery_seconds: from
                .outputs
                .iter()
                .find(|o| o.cargo == cargo)
                .and_then(|o| o.delivery_seconds)
                .unwrap_or_default(),
            road,
            truck,
        };
        let estimate = if self.chain.is_empty() && self.chain_group.is_none() {
            quote.survey(works, self.opening_limit(), self.light_truck)
        } else {
            // The final buyer covers the chain. The first leg alone
            // cannot be required to carry the cost of the depot.
            Some((
                quote,
                road.cargo(quote.units, truck, self.opening_limit(), works.capital),
            ))
        };
        let Some((quote, estimate)) = estimate else {
            let road = (f64::from(lengths[0]) + f64::from(lengths[1])) * 0.5;
            self.say(format!(
                "found the road from {} to {} {road:.0} m long, too far for what its trucks would earn",
                from.name.as_str(),
                to.name()
            ));
            self.skip_road(&from, &to, &cargo, now);
            return;
        };
        if self
            .best_truck
            .as_ref()
            .is_none_or(|best| estimate.worth() > best.estimate.worth())
        {
            self.best_truck = Some(Box::new(Plan {
                depot,
                leg: CargoRoute { from, cargo, to },
                quote,
                estimate,
            }));
        }
        self.next_buyer();
    }

    /// Detours can reverse the order of two paying offers. Stop looking
    /// once the next direct estimate cannot beat a confirmed road.
    fn next_buyer(&mut self) {
        if let Some(next) = self.routes.first()
            && self.best_truck.as_ref().is_none_or(|best| {
                self.profile.difficulty != AiDifficulty::Easy && next.worth > best.estimate.worth()
            })
        {
            self.stage = Stage::Route { outward: None };
            return;
        }
        self.routes.clear();
        let Some(plan) = self.best_truck.take() else {
            self.say("found no cargo it can carry by road".into());
            self.stage = Stage::Survey;
            return;
        };
        let Plan {
            depot,
            leg,
            quote,
            estimate,
        } = *plan;
        let distance = leg.distance();
        let units = quote.units;
        let CargoRoute { from, cargo, to } = leg;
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
            project.depot = depot;
            project.stops = stops;
            project.truck = Some(quote);
            self.stage = Stage::TruckModels;
            project.fleet = fleet;
            project.round = quote.road.round(quote.truck);
        }
    }
}
