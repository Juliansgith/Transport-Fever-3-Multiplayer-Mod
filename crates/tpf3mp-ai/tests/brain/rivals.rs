//! Offline competition for a shared, finite bus market. One queue per
//! direction, one payment on arrival. No player receives rivals' accounts,
//! fleets or future schedules. All see the public stops and travel totals.
use super::*;
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

const LEVELS: [AiDifficulty; 3] = [AiDifficulty::Easy, AiDifficulty::Normal, AiDifficulty::Hard];
type Pair = (u32, u32);

/// Tickets accrue continuously. Up to one year's unserved demand may
/// wait, only after service starts. A sale in transit earns no fare.
#[derive(Default)]
struct Queue {
    annual: u32,
    processed: u32,
    boarded: u32,
    last: Option<(u32, u32)>,
    first: Option<u32>,
    left: u32,
    deliveries: VecDeque<(u32, u32)>,
}
impl Queue {
    fn board(&mut self, second: u32, seat: u32, line: u32, capacity: u32) -> u32 {
        let start = *self.first.get_or_insert(second);
        let generated = (second - start) * self.annual / YEAR;
        self.processed = self.processed.max(generated.saturating_sub(self.annual));
        let take = (generated - self.processed).min(capacity);
        self.processed += take;
        self.boarded += take;
        self.last = Some((seat, line));
        self.left = generated - self.processed;
        assert!(self.processed <= generated);
        take
    }

    fn waiting(&self, seat: u32, line: u32) -> u32 {
        // A queue left by a departure belongs to that service once.
        if self.last == Some((seat, line)) {
            self.left
        } else {
            0
        }
    }

    fn share(&self, people: u32) -> u32 {
        // A public count of residents using a line, estimated from the
        // share of this market carried in the trailing year.
        let moved: u32 = self.deliveries.iter().map(|(_, n)| *n).sum();
        people.saturating_mul(moved.min(self.annual)) / self.annual.max(1)
    }
}

struct Bus {
    line: u32,
    fare: i64,
    leg: u32,
    seats: u32,
    running: i64,
    pair: Pair,
    aboard: Option<u32>,
}

#[derive(Default)]
struct Ledger {
    receipts: i64,
    rides: u32,
    seats: u32,
    history: VecDeque<(i64, i64, u32, u32)>,
}

impl Ledger {
    /// Cash is paid on arrival. The line's income, profit and
    /// last quarter must use the same bills as the bank balance.
    fn post(&mut self, line: &mut AiLine, running: i64) -> i64 {
        let fares = std::mem::take(&mut self.receipts);
        let net = fares - (running + 11) / 12;
        self.history.push_front((
            fares,
            net,
            std::mem::take(&mut self.rides),
            std::mem::take(&mut self.seats),
        ));
        self.history.truncate(12);
        line.income = Some(self.history.iter().map(|m| m.0).sum());
        line.profit = self.history.iter().map(|m| m.1).sum();
        line.recent = Some(self.history.iter().take(3).map(|m| m.1).sum());
        net
    }
}

struct Company {
    level: AiDifficulty,
    seat: u32,
    timed: bool,
    cancelled: u32,
    dispatch: Option<BTreeMap<u32, Pos>>,
    world: World,
    mind: Brain,
    economy: Economy,
    fleet: BTreeMap<u32, Bus>,
    departures: BinaryHeap<Reverse<(u32, u32)>>,
    lines: BTreeMap<u32, Ledger>,
    moved: u32,
    at_twenty: i64,
    // Preserve each month's actual trading result, even if a line
    // closes or the depot bill changes before the year is over.
    operating: [i64; 12],
}

type MarketBook = BTreeMap<Pair, Queue>;

#[derive(Debug, Clone, Copy)]
enum Map {
    Compact,
    Districts(usize),
    Hills(usize),
    Valley(usize),
    Scattered {
        count: usize,
        layout: u8,
        demand: u8,
    },
    BusyPair,
    /// A single operator has to choose between two markets.
    Supplier(u32),
    River,
}
impl Map {
    fn scattered(count: usize) -> Self {
        Self::Scattered {
            count,
            layout: 0,
            demand: 73,
        }
    }

    fn world(self, seed: u8) -> World {
        match self {
            Self::Compact => scenario(Market::Passenger, seed),
            Self::Districts(count)
            | Self::Hills(count)
            | Self::Valley(count)
            | Self::Scattered { count, .. } => {
                // Shift the towns, roads and intercity demand together.
                // Keep timing, local queues and start order independent.
                let (demand, shifts): (u8, &[(i32, i32)]) = match self {
                    Self::Hills(_) => (
                        seed + 27,
                        &[
                            (140, -200),
                            (-300, 200),
                            (-300, 400),
                            (-100, 800),
                            (-100, 800),
                            (-100, 800),
                        ],
                    ),
                    Self::Valley(_) => (
                        seed + 51,
                        &[
                            (-200, 250),
                            (220, -180),
                            (450, -350),
                            (200, -190),
                            (-300, 420),
                            (-150, 200),
                        ],
                    ),
                    Self::Scattered { demand, .. } => (seed + demand, &[]),
                    _ => (seed, &[]),
                };
                let mut w = region(Market::Passenger, demand, count);
                if !shifts.is_empty() || matches!(self, Self::Scattered { .. }) {
                    assert_eq!(w.streets.len(), 220 * count);
                    for (t, grid) in w.towns.iter_mut().zip(w.streets.chunks_mut(220)) {
                        let (x, y) = if let Self::Scattered { layout, .. } = self {
                            // Vary every centre within 300 m per axis.
                            // Move the entire street grid with it.
                            let s = i32::from(seed) + i32::from(layout);
                            let n = i32::try_from(t.id.0).unwrap();
                            (
                                (137 * s + 271 * n + 31 * n * s) % 601 - 300,
                                (311 * s + 83 * n + 71 * n * s) % 601 - 300,
                            )
                        } else {
                            shifts[usize::try_from(t.id.0).unwrap() - 1]
                        };
                        let shift = |p: Pos| Pos {
                            x: p.x + x * 1000,
                            y: p.y + y * 1000,
                            ..p
                        };
                        t.pos = shift(t.pos);
                        t.centres = BoundedVec::new(t.centres.iter().copied().map(shift).collect())
                            .unwrap();
                        for edge in grid {
                            // Include the actual kerb used by the stop.
                            *edge = street(shift(edge.a), shift(edge.b));
                            assert!(P::of(edge.mid).flat_distance(P::of(t.pos)) < 750.0);
                        }
                    }
                }
                // Public local destinations. Keep the same finite
                // queues, fares and unchanging population for every seat.
                let local = local_trips(seed);
                for t in &mut w.towns {
                    t.local_travel = Some([local / 3, local - local / 3]);
                    t.residents = 500;
                }
                w
            }
            Self::BusyPair => {
                // Twice the intercity demand with the same residents,
                // local queues, garages, starting balance and bank.
                let mut w = Self::Districts(2).world(seed);
                for t in &mut w.towns {
                    let mut trips = t.travel.to_vec();
                    for trip in &mut trips {
                        trip.people *= 2;
                    }
                    t.travel = BoundedVec::new(trips).unwrap();
                }
                w
            }
            Self::Supplier(people) => {
                let mut w = networks::quiet_towns();
                if people > 0 {
                    travel(&mut w, 0, 1, people);
                    travel(&mut w, 1, 0, people);
                }
                for t in &mut w.towns {
                    t.residents = 500;
                }
                w.road_map = Some(|a, b| {
                    let d = P::of(a).flat_distance(P::of(b));
                    // The farm is 3,608 m from its customer. Keep
                    // the measured lengths of its two road legs.
                    if (3100.0..4300.0).contains(&d) {
                        Some(if a.x < b.x { 3935 } else { 3938 })
                    } else {
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        Some((d * 1.14).round().max(60.) as u32)
                    }
                });
                w
            }
            Self::River => networks::river(seed),
        }
    }
}

impl Company {
    /// Compare cash at the same two dates. A business must also
    /// be debt free and have a working, used passenger service.
    fn growing(&self) -> bool {
        self.world.owed.is_empty()
            && self.world.money > self.at_twenty
            && self.world.money > 0
            && self.moved > 0
            && self
                .world
                .lines
                .iter()
                .any(|l| !l.vehicles.is_empty() && l.problems == 0)
    }

    fn new(
        map: Map,
        seed: u8,
        level: AiDifficulty,
        n: u32,
        first: Instant,
        warmup: Option<Instant>,
    ) -> Self {
        let id = PlayerId::ai_seat(&RoomId(FixedBytes([seed; 16])), n);
        let mut mind = Brain::new(id, "Bus", level, None);
        // Same initial spacing as the room's driver.
        mind.first_line_after(first);
        if let Some(at) = warmup {
            mind.hold(at);
        }
        Self {
            level,
            seat: n,
            timed: warmup.is_some(),
            cancelled: 0,
            dispatch: None,
            world: map.world(seed),
            mind,
            economy: Economy::default(),
            fleet: BTreeMap::new(),
            departures: BinaryHeap::new(),
            lines: BTreeMap::new(),
            moved: 0,
            at_twenty: 0,
            operating: [0; 12],
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn assign(
        &mut self,
        book: &mut MarketBook,
        seed: u8,
        second: u32,
        line: LineId,
        vehicle: VehicleId,
    ) {
        let w = &self.world;
        let l = w.lines.iter().find(|l| l.id == line).unwrap();
        assert!(w.line_modes.contains(&(l.id, 3)));
        let place = |id: StationId| w.stations.iter().find(|s| s.id == id).unwrap().pos;
        let (a, b) = (place(l.stops[0]), place(*l.stops.last().unwrap()));
        let pair = (w.town_of(a).unwrap(), w.town_of(b).unwrap());
        let town = |id| w.towns.iter().find(|t| t.id.0 == id).unwrap();
        let d = P::of(a).flat_distance(P::of(b));
        let driven = if let Some(path) = w.road_map.filter(|_| pair.0 != pair.1) {
            d.max(f64::from(path(town(pair.0).pos, town(pair.1).pos).unwrap()) * 0.85)
        } else {
            d
        };
        let v = w.vehicles.iter().find(|v| v.id == vehicle).unwrap();
        let m = w
            .buses
            .as_ref()
            .unwrap()
            .iter()
            .find(|m| m.model == v.model)
            .unwrap();
        let driving = driven * (0.145 + 0.005 * f64::from(seed)) * (40.0 / f64::from(m.speed));
        let leg = (75.0 + driving).round() as u32;
        for key in [pair, (pair.1, pair.0)] {
            book.get_mut(&key).unwrap().first.get_or_insert(second);
        }
        self.fleet.insert(
            vehicle.0,
            Bus {
                line: line.0,
                fare: (d * 3.609).round() as i64,
                leg,
                seats: m.capacity,
                running: m.running,
                pair,
                aboard: None,
            },
        );
        // The reference market starts every bus a minute after
        // assignment. In the approach trial it also has to drive
        // from the depot where it was bought to its actual stop.
        // Use the simulator's road and delay model, independent of
        // the planner's cost and travel time forecast.
        let mut first = second + 60;
        if let Some(starts) = &mut self.dispatch {
            let at = starts
                .remove(&vehicle.0)
                .expect("dispatch without a garage");
            let direct = P::of(at).flat_distance(P::of(a));
            let drive = w.road_map.map_or(direct, |path| {
                let road = path(at, a).expect("garage cannot reach the first stop");
                direct.max(f64::from(road) * 0.85)
            });
            first += (drive * (0.145 + 0.005 * f64::from(seed)) * (40.0 / f64::from(m.speed)))
                .round() as u32;
        }
        self.departures.push(Reverse((first, vehicle.0)));
        self.lines.entry(line.0).or_default();
    }

    fn operate(&mut self, book: &mut MarketBook, second: u32) {
        while let Some(&Reverse((at, id))) = self.departures.peek() {
            if at > second {
                break;
            }
            self.departures.pop();
            let Some(bus) = self.fleet.get_mut(&id) else {
                continue;
            };
            let account = self.lines.get_mut(&bus.line).unwrap();
            let from = (bus.pair.1, bus.pair.0);
            if let Some(aboard) = bus.aboard {
                book.get_mut(&from)
                    .unwrap()
                    .deliveries
                    .push_back((second, aboard));
                account.receipts += i64::from(aboard) * bus.fare;
                self.moved += aboard;
                account.rides += aboard;
                account.seats += bus.seats;
            }
            bus.aboard = Some(
                book.get_mut(&bus.pair)
                    .unwrap()
                    .board(second, self.seat, bus.line, bus.seats),
            );
            bus.pair = from;
            // Perturb successive legs symmetrically in a separate run.
            // No dependence on difficulty or initial seat order.
            let seconds = if self.timed {
                bus.leg * (96 + (second + id + bus.pair.0) % 9) / 100
            } else {
                bus.leg
            };
            self.departures.push(Reverse((at + seconds, id)));
        }
    }

    fn operating_profit(&self) -> i64 {
        self.operating.iter().sum()
    }

    fn close_month(&mut self, book: &MarketBook, month: u32) {
        let w = &mut self.world;
        self.economy.debit(w);
        // Bank payments and capital purchases affect cash. Only
        // fares, running costs and facility bills belong here.
        let opening = w.money;
        // Same price inputs for all three companies. These bills are
        // paid even if a station or a depot has stopped earning.
        if let Some(i) = &mut w.infrastructure {
            i.annual = (i64::try_from(w.truck_stations.len()).unwrap()
                + 10 * i64::try_from(w.stations.len()).unwrap()
                + 30 * i64::try_from(w.depots.len()).unwrap())
                * i64::from(i.maintenance_scale);
            w.money -= (i.annual + 11) / 12;
            self.economy.minimum = self.economy.minimum.min(w.money);
        }
        for v in &mut w.vehicles {
            if v.idle && self.economy.trucks.is_some() {
                let model = w
                    .trucks
                    .iter()
                    .flatten()
                    .chain(w.buses.iter().flatten())
                    .find(|m| m.model == v.model)
                    .unwrap();
                w.money -= (model.running + 11) / 12;
            }
            v.age += 1;
            v.worn = v.age * 100 / if w.year == 1960 { 180 } else { 240 };
        }
        if let Some(s) = self.economy.mill.as_mut() {
            s.expire(month);
        }
        for station in &mut w.stations {
            station.waiting = 0;
        }
        for l in &mut w.lines {
            let Some(v) = l.vehicles.first() else {
                continue;
            };
            let account = self.lines.entry(l.id.0).or_default();
            if w.line_modes.contains(&(l.id, 4)) {
                let sales = self.economy.mill.as_mut().unwrap();
                let truck = &w.trucks.as_ref().unwrap()[0];
                let dispatch = self.economy.trucks.as_mut().unwrap();
                let town = w.towns.iter().find(|t| !t.needs.is_empty()).unwrap();
                let path = w.road_map.unwrap();
                let [a, b] = [l.stops[0], *l.stops.last().unwrap()].map(|id| {
                    w.stations
                        .iter()
                        .find(|s| s.id == id)
                        .map(|s| s.pos)
                        .or_else(|| {
                            w.industries
                                .iter()
                                .find(|t| t.station == Some(id))
                                .map(|t| t.pos)
                        })
                        .unwrap()
                });
                let d = P::of(a).flat_distance(P::of(b));
                assert!((3100.0..4300.0).contains(&d));
                let metres = path(a, b).unwrap() + path(b, a).unwrap();
                l.round = (metres * 72).div_ceil(10 * truck.speed) + 120;
                let units = dispatch.receive(l, month, l.round, town, sales, truck.capacity);
                #[allow(clippy::cast_possible_truncation)]
                let fares = (f64::from(units) * d * 3.8).round() as i64;
                account.receipts += fares;
                let running = truck.running * i64::try_from(l.vehicles.len()).unwrap();
                w.money += account.post(l, running);
                self.economy.receipts += fares;
                continue;
            }
            let bus = &self.fleet[&v.0];
            let running: i64 = l.vehicles.iter().map(|id| self.fleet[&id.0].running).sum();
            self.economy.receipts += account.receipts;
            w.money += account.post(l, running);
            let rides: u32 = account.history.iter().map(|m| m.2).sum();
            let seats: u32 = account.history.iter().map(|m| m.3).sum();
            l.load = u8::try_from((rides * 100 / seats.max(1)).min(100)).unwrap();
            l.round = 2 * bus.leg;
            let (a, b) = bus.pair;
            l.waiting = 0;
            for key in [(a, b), (b, a)] {
                let left = book[&key].waiting(self.seat, l.id.0);
                l.waiting += left;
                if left > 0
                    && let Some(stop) = w.stations.iter_mut().find(|s| {
                        l.stops.contains(&s.id)
                            && w.towns.iter().any(|t| {
                                t.id.0 == key.0 && P::of(s.pos).flat_distance(P::of(t.pos)) < 800.0
                            })
                    })
                {
                    stop.waiting += left;
                }
                if a == b {
                    break;
                }
            }
        }
        if let Some(sales) = &self.economy.mill {
            sales.publish(w);
        }
        self.economy.minimum = self.economy.minimum.min(w.money);
        self.operating[usize::try_from(month % 12).unwrap()] = w.money - opening;
        // The bank can offer a 24-year loan. Paying back principal
        // changes cash but should not count as an operating loss.
        if month == 240 {
            self.at_twenty = w.money - w.owed.iter().map(|o| o.remaining).sum::<i64>();
        }
    }

    fn advance(
        &mut self,
        book: &mut MarketBook,
        now: Instant,
        second: u32,
        seed: u8,
        speed: u16,
    ) -> bool {
        let mut changes = false;
        while let Some(out) = self.mind.poll(now, 100 * speed) {
            let reply = match out {
                Out::Ask(q) => self.mind.answered(Ok(self.world.answer(&q)), now),
                a @ Out::Act(_) => Some(a),
            };
            let Some(Out::Act(payload)) = reply else {
                continue;
            };
            let a = Action::from_payload(&payload).unwrap();
            match &a {
                Action::AssignLine(order)
                    if self.world.line_modes.contains(&(order.line.unwrap(), 4)) =>
                {
                    // Use the independent truck timetable and charge
                    // only for cargo accepted by the customer.
                    let w = &self.world;
                    let dispatch = self.economy.trucks.as_mut().unwrap();
                    dispatch.observe(w, second, &a);
                    let line = w.lines.iter().find(|l| Some(l.id) == order.line).unwrap();
                    let from = w
                        .industries
                        .iter()
                        .find(|i| i.station == Some(line.stops[0]))
                        .unwrap();
                    let truck = &w.trucks.as_ref().unwrap()[0];
                    for &id in order.vehicles.iter() {
                        let garage = self.dispatch.as_mut().unwrap().remove(&id.0).unwrap();
                        let metres = w.road_map.unwrap()(garage, from.pos).unwrap();
                        dispatch.approach(id, metres, truck.speed);
                    }
                }
                Action::AssignLine(order) => {
                    for &id in order.vehicles.iter() {
                        self.assign(book, seed, second, order.line.unwrap(), id);
                    }
                    changes = true;
                }
                Action::ReplaceVehicle(order)
                    if order.consist[0].part.model.as_str().contains("/truck/") =>
                {
                    // There is just one truck model throughout.
                    assert_eq!(
                        self.world.trucks.as_ref().unwrap()[0].model,
                        order.consist[0].part.model
                    );
                }
                Action::ReplaceVehicle(order) => {
                    let v = self.fleet.get_mut(&order.vehicle.0).unwrap();
                    let old = self
                        .world
                        .vehicles
                        .iter()
                        .find(|a| a.id == order.vehicle)
                        .unwrap();
                    let models = self.world.buses.as_ref().unwrap();
                    let old = models.iter().find(|m| m.model == old.model).unwrap();
                    let new = models
                        .iter()
                        .find(|m| m.model == order.consist[0].part.model)
                        .unwrap();
                    // A bus already on the road keeps its current
                    // arrival time. The next leg uses the new model.
                    v.leg = 75 + (v.leg - 75) * old.speed / new.speed;
                    v.seats = new.capacity;
                    v.running = new.running;
                }
                Action::SellVehicle { vehicles } => {
                    for id in vehicles.iter() {
                        if let Some(bus) = self.fleet.remove(&id.0) {
                            self.cancelled += bus.aboard.unwrap_or_default();
                        }
                    }
                    changes = true;
                }
                Action::PlaceStop(_) | Action::BuildConstruction(_) => changes = true,
                _ => {}
            }
            let garage = match &a {
                Action::BuyVehicle(p) => Some(p.depot.at),
                _ => None,
            };
            self.economy.apply(&mut self.world, now, a);
            if let (Some(at), Some(starts)) = (garage, &mut self.dispatch) {
                let v = self.world.vehicles.last().unwrap();
                assert!(v.idle && v.line.is_none());
                assert!(starts.insert(v.id.0, at).is_none());
            }
        }
        changes
    }
}

/// Share the visible network, including occupied kerbs. Nothing here
/// makes a rival's stop or line available for our own orders.
fn publish(players: &mut [Company], changed: usize) {
    if players.len() == 1 {
        return;
    }
    let mut groups = BTreeSet::new();
    let mut lines = BTreeSet::new();
    let streets = players[changed].world.streets.clone();
    for (n, p) in players.iter().enumerate() {
        for l in p.world.lines.iter().filter(|l| !l.vehicles.is_empty()) {
            let places: Vec<_> = l
                .stops
                .iter()
                .map(|&id| {
                    let s = p.world.stations.iter().find(|s| s.id == id).unwrap();
                    (id.0, p.world.town_of(s.pos).unwrap())
                })
                .collect();
            for &(id, from) in &places {
                for &(_, to) in &places {
                    groups.insert((n, id, from, to));
                    lines.insert((n, l.id.0, from, to));
                }
            }
        }
    }
    for (n, p) in players.iter_mut().enumerate() {
        if n != changed {
            p.world.streets.clone_from(&streets);
        }
        for t in &mut p.world.towns {
            let mut ids = BTreeSet::new();
            let mut linked = BTreeSet::new();
            for &(owner, id, from, to) in &groups {
                if n != owner && t.id.0 == from {
                    ids.insert((owner, id));
                    if from != to {
                        linked.insert(to);
                    }
                }
            }
            let mut travel = t.travel.to_vec();
            for dest in &mut travel {
                dest.services = u8::try_from(
                    lines
                        .iter()
                        .filter(|&&(owner, _, from, to)| {
                            n != owner && t.id.0 == from && to == dest.to.0
                        })
                        .count(),
                )
                .unwrap();
            }
            t.travel = BoundedVec::new(travel).unwrap();
            t.rivals = u16::try_from(ids.len()).unwrap();
            t.linked = BoundedVec::new(linked.into_iter().map(TownId).collect()).unwrap();
        }
    }
}

/// Four 1925 offers. The slot label and the actual terms can differ.
/// Ranges checked against build 40464's loan_util.tl. Use our own repeatable
/// draws, never game RNG or a company-specific price advantage.
pub(super) fn offers(seed: u8) -> Vec<LoanTerms> {
    draws(seed, [(3, 6), (9, 15), (17, 29), (23, 35)])
}

fn draws(seed: u8, amounts: [(i64, i64); 4]) -> Vec<LoanTerms> {
    let mut state = u64::from(seed) + 1;
    let mut draw = |low: i64, high: i64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        low + i64::try_from(state % u64::try_from(high - low + 1).unwrap()).unwrap()
    };
    ["Small", "Medium", "Large", "ExtraLarge"]
        .into_iter()
        .map(|slot| {
            let (principal, years, fee) = match draw(0, 3) {
                0 => (draw(amounts[0].0, amounts[0].1), draw(1, 5), draw(3, 5)),
                1 => (draw(amounts[1].0, amounts[1].1), draw(3, 8), draw(5, 8)),
                2 => (draw(amounts[2].0, amounts[2].1), draw(5, 12), draw(8, 10)),
                _ => (draw(amounts[3].0, amounts[3].1), draw(10, 24), draw(10, 12)),
            };
            offer(slot, principal * 1_000_000, years * 12, fee)
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Trial {
    Fixed,
    Variable,
    Bank,
    Later,
    Approach,
    // Same firms and direct service counts, without the town's
    // separate list of destinations served by other companies.
    CountsOnly,
}

pub(super) fn later_offers(seed: u8) -> Vec<LoanTerms> {
    draws(seed, [(5, 10), (15, 24), (29, 49), (39, 59)])
}

/// A 1960 price sensitivity test. Keep the same limited journeys,
/// stagnant populations and flat fares for the whole 25 years. Prices,
/// seats and speeds from the 1960 catalogue in build 40464. Uniform
/// replacement age, highway delay and facility scale are test inputs.
fn later(w: &mut World, seed: u8) {
    w.year = 1960;
    w.offers = later_offers(seed);
    w.infrastructure = Some(AiInfrastructure {
        annual: 0,
        construction_scale: 3_100,
        maintenance_scale: 3_100,
    });
    w.buses = Some(vec![
        bus("vehicle/bus/35.mdl", 270_222, 45_037, 12, 35),
        bus("vehicle/bus/city.mdl", 848_940, 70_745, 15, 50),
        bus("vehicle/bus/light.mdl", 226_386, 37_731, 8, 50),
        bus("vehicle/bus/express.mdl", 354_390, 59_065, 10, 70),
        bus("vehicle/bus/standard.mdl", 282_984, 47_164, 10, 50),
        bus("vehicle/bus/large.mdl", 367_878, 61_313, 13, 50),
        bus("vehicle/bus/economy.mdl", 244_962, 40_827, 10, 40),
        bus("vehicle/bus/deck.mdl", 798_372, 133_062, 25, 60),
    ]);
    w.depot_cost = Some(|_| 582_450);
}

fn local_trips(seed: u8) -> u32 {
    55 + u32::from(seed) * 3
}

fn queues(w: &World, seed: u8) -> MarketBook {
    let mut book = MarketBook::new();
    for t in &w.towns {
        book.insert(
            (t.id.0, t.id.0),
            Queue {
                annual: local_trips(seed),
                ..Queue::default()
            },
        );
        for r in t.travel.iter() {
            book.insert(
                (t.id.0, r.to.0),
                Queue {
                    annual: r.people * (24 + u32::from(seed) % 7) / 100,
                    ..Queue::default()
                },
            );
        }
    }
    book
}

fn refresh_riders(w: &mut World, book: &MarketBook) {
    for t in &mut w.towns {
        let mut trips = t.travel.to_vec();
        for trip in &mut trips {
            trip.riding = book[&(t.id.0, trip.to.0)].share(trip.people);
        }
        t.travel = BoundedVec::new(trips).unwrap();
    }
}

fn compete(map: Map, seed: u8, speed: u16, turn: usize, trial: Trial) -> [Company; 3] {
    play_market(map, seed, speed, turn, trial, seed)
}

// Keep towns, vehicles, demand and timings fixed while varying what
// the bank offers. Every seat sees the same four offers.
fn play_market(
    map: Map,
    seed: u8,
    speed: u16,
    turn: usize,
    trial: Trial,
    bank: u8,
) -> [Company; 3] {
    let seats = [
        [0, 1, 2],
        [2, 0, 1],
        [1, 2, 0],
        [0, 2, 1],
        [1, 0, 2],
        [2, 1, 0],
    ][turn];
    play_roster(
        map,
        seed,
        speed,
        turn,
        trial,
        bank,
        seats.map(|i| (i, LEVELS[i])),
    )
}

/// The order lists the result slot and level of each entrant.
/// Use the same fares, cash flow, cadence and dispatch in a room
/// with one AI opponent and in the three-way comparison.
fn play_roster<const N: usize>(
    map: Map,
    seed: u8,
    speed: u16,
    turn: usize,
    trial: Trial,
    bank: u8,
    order: [(usize, AiDifficulty); N],
) -> [Company; N] {
    play_months::<300, N>(map, seed, speed, turn, trial, bank, order)
}

fn play_months<const MONTHS: u32, const N: usize>(
    map: Map,
    seed: u8,
    speed: u16,
    turn: usize,
    trial: Trial,
    bank: u8,
    order: [(usize, AiDifficulty); N],
) -> [Company; N] {
    let months = MONTHS;
    let trace = std::env::var_os("TPF3MP_AI_TRACE").is_some();
    let start = Instant::now();
    let seats = order.map(|(i, _)| i);
    let warmup = (trial != Trial::Fixed).then(|| start + Duration::from_secs(5));
    let mut players = std::array::from_fn(|i| {
        let n = seats.iter().position(|&s| s == i).unwrap();
        let mut first = start;
        for &(_, earlier) in &order[..n] {
            first += tpf3mp_ai::Profile::of(earlier).opening_lead();
        }
        let mut player = Company::new(
            map,
            seed,
            order[n].1,
            u32::try_from(n).unwrap(),
            first,
            warmup,
        );
        player.mind.set_ai_competition(N > 1);
        player
    });
    if trial == Trial::Bank {
        let terms = offers(bank);
        for p in &mut players {
            p.world.offers.clone_from(&terms);
        }
    }
    if matches!(trial, Trial::Later | Trial::Approach | Trial::CountsOnly) {
        for p in &mut players {
            if matches!(map, Map::Supplier(_)) {
                assert_eq!(N, 1);
                assert!(trial == Trial::Approach);
                p.world.offers = later_offers(bank);
                p.economy.mill = networks::Sales::for_map(&p.world);
                p.economy.trucks = Some(networks::Dispatch::default());
            } else {
                later(&mut p.world, bank);
            }
            if matches!(trial, Trial::Approach | Trial::CountsOnly) {
                p.dispatch = Some(BTreeMap::new());
            }
        }
    }
    let mut book = queues(&players[0].world, seed);
    if matches!(map, Map::Supplier(_)) {
        for t in &players[0].world.towns {
            let [a, b] = t.local_travel.unwrap();
            book.get_mut(&(t.id.0, t.id.0)).unwrap().annual = a + b;
        }
    }
    for second in 0..(months * YEAR).div_ceil(12) {
        let now = start + Duration::from_millis(u64::from(second) * 1000 / u64::from(speed));
        for &n in &seats {
            if players[n].advance(&mut book, now, second, seed, speed) {
                publish(&mut players, n);
                if trial == Trial::CountsOnly {
                    for p in &mut players {
                        for town in &mut p.world.towns {
                            town.linked = BoundedVec::default();
                        }
                    }
                }
            }
        }
        // Rotate the tie break for departures at exactly the same time.
        for n in 0..N {
            players[(n + usize::try_from(second).unwrap() + turn) % N].operate(&mut book, second);
        }
        let month = (second + 1) * 12 / YEAR;
        if month == second * 12 / YEAR {
            continue;
        }
        for q in book.values_mut() {
            q.deliveries.retain(|(s, _)| *s + YEAR > second);
        }
        for p in &mut players {
            p.close_month(&book, month);
            if trace && (month <= 48 || month.is_multiple_of(12)) {
                let w = &p.world;
                let debt: i64 = w.owed.iter().map(|o| o.remaining).sum();
                println!(
                    "balance {month} {:?} {} {} {} {} {:?}",
                    p.level,
                    w.money,
                    debt,
                    p.moved,
                    p.economy.receipts,
                    w.lines
                        .iter()
                        .map(|l| (
                            l.name.as_str(),
                            l.vehicles.len(),
                            l.waiting,
                            l.load,
                            l.profit
                        ))
                        .collect::<Vec<_>>()
                );
                for m in p
                    .mind
                    .take_said()
                    .iter()
                    .filter(|m| !m.starts_with("found no"))
                {
                    println!("decision {month} {:?} {m}", p.level);
                }
            }
            refresh_riders(&mut p.world, &book);
        }
    }
    let boarded: u32 = book.values().map(|q| q.boarded).sum();
    let accounted: u32 = players
        .iter()
        .map(|p| {
            let aboard: u32 = p.fleet.values().filter_map(|bus| bus.aboard).sum();
            p.moved + p.cancelled + aboard
        })
        .sum();
    assert_eq!(boarded, accounted);
    assert!(
        book.values()
            .all(|q| q.boarded <= (months * q.annual).div_ceil(12))
    );
    for p in &players {
        let w = &p.world;
        let debt: i64 = w.owed.iter().map(|o| o.remaining).sum();
        let label = match trial {
            Trial::Fixed => "rivals",
            Trial::Variable => "variable",
            Trial::Bank => "bank",
            Trial::Later => "later",
            Trial::Approach => "approach",
            Trial::CountsOnly => "counts",
        };
        println!(
            "{label} {map:?} {speed} {seed} {turn} {:?} {} {} {} {} {} {} {} {}",
            p.level,
            p.economy.minimum,
            w.money - debt,
            debt,
            p.moved,
            w.lines.len(),
            w.vehicles.len(),
            w.sold.len(),
            w.money - debt - p.at_twenty
        );
        let gap = match p.level {
            AiDifficulty::Easy => 20,
            AiDifficulty::Normal => 5,
            AiDifficulty::Hard => 1,
        };
        assert!(
            w.actions
                .windows(2)
                .all(|a| a[1].0.duration_since(a[0].0) >= Duration::from_secs(gap))
        );
    }
    players
}

#[test]
#[ignore = "three companies compete for the same passengers"]
fn shared_fares() {
    matrix(Trial::Fixed);
}

#[test]
#[ignore = "same competition with a five-second warmup and variable journey times"]
fn shared_fares_variable() {
    matrix(Trial::Variable);
}

#[test]
#[ignore = "variable travel times with four independently priced loan offers"]
fn bank_terms() {
    matrix(Trial::Bank);
}

/// A stress measurement, including markets too small to keep three
/// operators in business. Never hide a temporary overdraft behind the
/// final-year profit.
#[test]
#[ignore = "1960 costs, competing for the original limited travel on both maps"]
fn later_prices() {
    later_draws(Trial::Later, &[0]);
}

#[test]
fn keep_the_last_bank_payment_while_buses_drive_from_the_garage() {
    later_case(Map::River, 8, 4, 2, Trial::Approach, 47);
}

#[test]
#[ignore = "1960 markets with depot journeys and both sets of loan offers"]
fn later_buses_drive_from_their_actual_depots() {
    later_draws(Trial::Approach, &[0, 47]);
}

fn later_case(
    map: Map,
    seed: u8,
    speed: u16,
    turn: usize,
    trial: Trial,
    offset: u8,
) -> [Company; 3] {
    let players = play_market(map, seed, speed, turn, trial, seed + offset);
    for p in &players {
        assert!(p.moved > 0 && p.world.owed.is_empty());
        if matches!(map, Map::River) && p.level != AiDifficulty::Easy {
            assert!(
                p.economy.minimum >= 0 && p.world.money > p.at_twenty && p.world.money > 0,
                "{map:?} {seed} {speed}x order {turn} bank offset {offset} {:?}, minimum {}, final {}, growth {}",
                p.level,
                p.economy.minimum,
                p.world.money,
                p.world.money - p.at_twenty
            );
        }
    }
    players
}

fn later_draws(trial: Trial, offsets: &[u8]) {
    for map in [Map::Compact, Map::River] {
        let results = measure(map, trial, offsets);
        if trial == Trial::Approach {
            results.check_four_or_more(map);
        }
    }
}

#[derive(Default, Debug)]
struct Outcomes {
    count: usize,
    overdrafts: [usize; 3],
    nonpositive: [usize; 3],
    growing: [usize; 3],
    profitable: [usize; 3],
    growing_and_profitable: [usize; 3],
    idle: [usize; 3],
    borrowed_idle: [usize; 3],
    hard_first: [usize; 3],
}

impl Outcomes {
    // Require both growth since year 20 and operating profit
    // in the last twelve months. A first place cannot excuse
    // another company's loss. Check the last seat separately.
    fn check_four_or_more(&self, map: Map) {
        let n = self.count;
        let [easy, normal, hard] = self.growing_and_profitable;
        assert_eq!(n, 480);
        assert!(
            5 * easy >= 4 * n && 10 * normal >= 9 * n && 20 * hard >= 19 * n,
            "{map:?} {self:?}"
        );
        assert!(
            10 * self.hard_first.iter().sum::<usize>() >= 7 * n && 2 * self.hard_first[2] >= n / 3,
            "{map:?} {self:?}"
        );
    }
}

fn measure(map: Map, trial: Trial, offsets: &[u8]) -> Outcomes {
    let mut stats = Outcomes::default();
    for &offset in offsets {
        println!("{map:?} bank offset {offset}");
        for speed in [1, 4] {
            for seed in 0..20 {
                for turn in 0..6 {
                    // With at most three pairs, the first two operators
                    // can exhaust all the visible business. Count an
                    // idle company even if it avoided taking a loan.
                    let group = if matches!(
                        map,
                        Map::Districts(2 | 3) | Map::Hills(2 | 3) | Map::Valley(2 | 3)
                    ) {
                        let group = play_market(map, seed, speed, turn, trial, seed + offset);
                        assert!(
                            group.iter().all(|p| p.world.owed.is_empty()),
                            "{map:?} {seed} speed {speed} order {turn} offset {offset}"
                        );
                        group
                    } else {
                        later_case(map, seed, speed, turn, trial, offset)
                    };
                    stats.count += 1;
                    let balance = |p: &Company| {
                        p.world.money - p.world.owed.iter().map(|o| o.remaining).sum::<i64>()
                    };
                    for (i, p) in group.iter().enumerate() {
                        let cash = balance(p);
                        stats.overdrafts[i] += usize::from(p.economy.minimum < 0);
                        stats.nonpositive[i] += usize::from(cash <= 0);
                        let growing = p.growing();
                        let profitable = p.operating_profit() > 0;
                        stats.growing[i] += usize::from(growing);
                        stats.profitable[i] += usize::from(profitable);
                        stats.growing_and_profitable[i] += usize::from(growing && profitable);
                        stats.idle[i] += usize::from(p.moved == 0);
                        stats.borrowed_idle[i] +=
                            usize::from(p.moved == 0 && p.world.loans_taken > 0);
                    }
                    let hard = &group[2];
                    if balance(hard) > 0 && group[..2].iter().all(|p| balance(hard) > balance(p)) {
                        stats.hard_first[usize::try_from(hard.seat).unwrap()] += 1;
                    }
                }
            }
        }
    }
    println!("{map:?} {stats:?}");
    stats
}

#[test]
fn keep_the_four_town_network_earning_after_renewal() {
    // At 1960 prices Easy used to take the cheaper, slower bus
    // and finish below zero with one corridor. All three operators
    // can earn here, including when Hard starts last.
    let players = later_case(Map::Districts(4), 2, 1, 0, Trial::Approach, 47);
    for p in &players {
        assert!(
            p.economy.minimum >= 0,
            "{:?} {}",
            p.level,
            p.economy.minimum
        );
        assert!(p.world.money > 0 && p.world.money > p.at_twenty);
    }
    let easy = &players[0];
    assert!(easy.world.lines.len() >= 2);
    assert_eq!(easy.world.depots.len(), 1);
    assert!(!easy.world.replaced.is_empty());
}

#[test]
fn the_cash_needed_between_fares_depends_on_game_speed() {
    for speed in [1, 4] {
        for backup in [None, Some(24), Some(46)] {
            let mut w = Map::Districts(2).world(7);
            later(&mut w, 54);
            w.offers = vec![offer("Small", 8_000_000, 24, 5)];
            if let Some(size) = backup {
                w.offers.push(offer("Medium", size * 1_000_000, 36, 6));
            }
            let (_, w) = run_months(w, 7, AiDifficulty::Easy, speed, Upgrade::Ordinary, 3);
            // Keep the cheaper offer if its payments fit. Never
            // take a huge loan just to get a single bus running.
            let expected = if speed == 1 {
                Some(8_000_000)
            } else if backup == Some(24) {
                Some(24_000_000)
            } else {
                None
            };
            assert_eq!(
                w.owed.first().map(|l| l.terms.amount),
                expected,
                "{speed}x, {backup:?}"
            );
            assert_eq!(
                w.loans_taken,
                if expected.is_some() { 1 } else { 0 },
                "{speed}x, {backup:?}"
            );
        }
    }
}

#[test]
fn the_only_ai_serves_the_next_town_before_its_short_loan_runs_out() {
    // At 4x, Easy spends most of its first year getting the bus
    // out of the depot. The bank wants its first payments earlier.
    let [p] = play_roster(
        Map::Districts(2),
        7,
        4,
        0,
        Trial::Approach,
        54,
        [(0, AiDifficulty::Easy)],
    );
    assert!(
        p.moved > 0 && p.world.owed.is_empty() && p.world.money > 0 && p.world.money > p.at_twenty,
        "delivered {}, balance {}, year 20 {}",
        p.moved,
        p.world.money,
        p.at_twenty
    );
}

// The shifted layout also has different offers, streets and
// intercity demand. Never pool its results with the first layout.

fn small_layouts(towns: usize) -> [(Map, [u8; 2]); 3] {
    [
        (Map::Districts(towns), [0, 47]),
        (Map::Hills(towns), [83, 139]),
        (Map::Valley(towns), [173, 217]),
    ]
}

#[test]
#[ignore = "25-year starts with each pair of opponents in both orders"]
fn share_small_markets_with_one_other_company() {
    // All three difficulty pairings. Each difficulty plays 320
    // starts per layout, half of those as the later entrant.
    let pairs = [[0, 1], [1, 0], [0, 2], [2, 0], [1, 2], [2, 1]];
    for (map, offers) in (2..=4).flat_map(small_layouts) {
        let mut played = [0; 3];
        let mut active = [0; 3];
        let mut negative = [0; 3];
        let mut growing = [0; 3];
        let mut hard_first = [0; 2];
        let mut hard_late = 0;
        for offset in offers {
            for speed in [1, 4] {
                for seed in 0..20 {
                    for (turn, [a, b]) in pairs.into_iter().enumerate() {
                        let group = play_roster(
                            map,
                            seed,
                            speed,
                            turn,
                            Trial::Approach,
                            seed + offset,
                            [(0, LEVELS[a]), (1, LEVELS[b])],
                        );
                        for (slot, i) in [a, b].into_iter().enumerate() {
                            let p = &group[slot];
                            assert!(
                                p.world.owed.is_empty()
                                    && (p.moved > 0 || p.world.loans_taken == 0),
                                "{map:?} {seed} speed {speed} order {turn} offset {offset}, {:?}",
                                p.level
                            );
                            played[i] += 1;
                            active[i] += usize::from(p.moved > 0);
                            negative[i] += usize::from(p.world.money < 0);
                            growing[i] += usize::from(p.growing() && p.operating_profit() > 0);
                            if p.level == AiDifficulty::Hard && slot == 1 && p.moved > 0 {
                                hard_late += 1;
                            }
                            if p.level == AiDifficulty::Hard
                                && p.world.money > group[1 - slot].world.money.max(0)
                            {
                                hard_first[slot] += 1;
                            }
                        }
                    }
                }
            }
        }
        println!(
            "Pairs {map:?} active {active:?} negative {negative:?} growing and profitable {growing:?} Hard leads {hard_first:?}"
        );
        assert_eq!(played, [320; 3]);
        // A two-town map may have only one viable service.
        // Count missed openings. At least the first seat's share
        // must serve and Hard must also win from second place.
        let [e, n, h] = active;
        let minimum = if matches!(map, Map::Districts(2) | Map::Hills(2) | Map::Valley(2)) {
            160
        } else {
            240
        };
        assert!(
            e >= minimum && n >= minimum && h >= 240,
            "{map:?} {active:?}"
        );
        let [x, y, z] = growing;
        assert!(
            3 * x >= 2 * e && 5 * y >= 4 * n && 10 * z >= 9 * h,
            "{map:?} {active:?} {growing:?}"
        );
        assert!(
            3 * (hard_first[0] + hard_first[1]) >= 2 * h && 2 * hard_first[1] >= hard_late,
            "{map:?} {h} {hard_first:?}"
        );
    }
}

#[test]
#[ignore = "25-year solo starts against the same bank and passenger draws"]
fn keep_a_paying_service_as_the_only_ai_in_small_markets() {
    for (map, offers) in (2..=6).flat_map(small_layouts) {
        for level in LEVELS {
            let mut count = 0;
            for offset in offers {
                for speed in [1, 4] {
                    for seed in 0..20 {
                        let [p] = play_roster(
                            map,
                            seed,
                            speed,
                            0,
                            Trial::Approach,
                            seed + offset,
                            [(0, level)],
                        );
                        assert!(
                            p.growing() && p.operating_profit() > 0,
                            "{map:?} {level:?} seed {seed} speed {speed} offset {offset}, delivered {}, balance {}, year 20 {}, operating {}",
                            p.moved,
                            p.world.money,
                            p.at_twenty,
                            p.operating_profit()
                        );
                        count += 1;
                    }
                }
            }
            assert_eq!(count, 80);
        }
    }
}

#[test]
#[ignore = "25-year competition with public local destinations on three to six towns"]
fn compete_on_small_maps_with_district_reports() {
    for (map, offers) in (3..=6).flat_map(small_layouts) {
        let r = measure(map, Trial::Approach, &offers);
        assert_eq!(r.count, 480);
        assert!(
            5 * r.hard_first.iter().sum::<usize>() >= 3 * r.count
                && 10 * r.growing[2] >= 9 * r.count
                && 5 * r.hard_first[2] >= r.count / 3,
            "{map:?} {r:?}"
        );
        if matches!(map, Map::Districts(3) | Map::Hills(3) | Map::Valley(3)) {
            // Count cash recovery across all starts, including those
            // where the first two entrants took the last corridor.
            assert!(
                3 * r.growing[0] >= r.count && 2 * r.growing[1] >= r.count,
                "{map:?} {r:?}"
            );
            // Borrowing without a fare used to be the normal outcome
            // for a late arrival. Report every missed start separately.
            assert_eq!(r.borrowed_idle, [0; 3], "{map:?} {r:?}");
        } else {
            r.check_four_or_more(map);
        }
    }
}

#[test]
#[ignore = "25 years competing for the only intercity link, all six orders"]
fn borrowing_and_staying_in_business_on_two_town_maps() {
    for (map, offers) in small_layouts(2) {
        let r = measure(map, Trial::Approach, &offers);
        assert_eq!(r.count, 480);
        assert_eq!(r.borrowed_idle, [0; 3], "{map:?} {r:?}");
        // No empty-company success. Everyone has to put buses to
        // work at least as often as they get the first move. Hard
        // must find a way in from a later position as well.
        let [easy, normal, hard] = r.idle.map(|idle| r.count - idle);
        assert!(
            3 * easy >= r.count && 3 * normal >= r.count && 3 * hard >= 2 * r.count,
            "{map:?} {r:?}"
        );
        assert!(
            3 * r.growing[0] >= 2 * easy
                && 4 * r.growing[1] >= 3 * normal
                && 5 * r.growing[2] >= 4 * hard,
            "{map:?} {r:?}"
        );
        let [e, n, h] = r.growing_and_profitable;
        assert!(
            2 * e >= easy && 3 * n >= 2 * normal && 5 * h >= 4 * hard,
            "{map:?} {r:?}"
        );
        assert!(
            3 * r.hard_first.iter().sum::<usize>() >= 2 * hard && r.hard_first[2] > 0,
            "{map:?} {r:?}"
        );
    }
}

#[test]
fn the_largest_bus_needs_headroom_on_a_short_loan() {
    // At 1960 prices both entrants could spend 1.6 million on
    // double-deckers before testing the first route with a passenger.
    // After five years the bank wants the last of its 7 million.
    for (speed, turn) in [(1, 3), (4, 0)] {
        let players = compete(Map::River, 15, speed, turn, Trial::Later);
        for p in &players[1..] {
            assert!(
                p.economy.minimum >= 0,
                "{:?} minimum {}",
                p.level,
                p.economy.minimum
            );
            assert!(p.moved > 0 && p.world.owed.is_empty() && p.world.money > p.at_twenty);
        }
    }
}

#[test]
fn keep_a_fast_river_route_solvent_at_later_prices() {
    let players = compete(Map::River, 19, 1, 3, Trial::Later);
    let hard = &players[2];
    assert!(
        hard.economy.minimum >= 0,
        "Hard minimum {}",
        hard.economy.minimum
    );
    assert!(hard.moved > 0 && hard.world.owed.is_empty());
    assert!(hard.world.money > hard.at_twenty && hard.world.money > 0);
}

fn matrix(trial: Trial) {
    for map in [Map::Compact, Map::River] {
        for speed in [1, 4] {
            for seed in 0..20 {
                for turn in 0..6 {
                    for p in compete(map, seed, speed, turn, trial) {
                        assert!(
                            p.economy.minimum >= 0
                                && p.world.owed.is_empty()
                                && p.world.money > 0
                                && p.world.money > p.at_twenty
                                && p.moved > 0,
                            "{map:?} {seed} {speed}x order {turn} {:?}, minimum {}, year 25 {}, debt count {}",
                            p.level,
                            p.economy.minimum,
                            p.world.money,
                            p.world.owed.len()
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn three_companies_share_a_limited_supply_of_riders() {
    for map in [Map::Compact, Map::River] {
        // Follow every monthly payment all the way through the longest
        // offered term and five final years of trading.
        for p in compete(map, 3, 4, 0, Trial::Fixed) {
            assert!(p.economy.minimum >= 0 && p.world.owed.is_empty() && p.world.money > 0);
            assert!(p.moved > 0 && p.world.money > p.at_twenty);
            assert!(p.economy.repayments >= 6_180_000);
        }
    }
}

#[test]
fn keep_running_costs_in_hand_until_the_next_bus_can_bring_in_cash() {
    // At month 47 the Pine network is profitable and has a queue. Buying
    // another bus right now would leave too little for the five monthly
    // debits before its next wave of fares.
    for p in compete(Map::River, 15, 1, 2, Trial::Bank) {
        assert!(
            p.economy.minimum >= 0,
            "{:?} overdrawn by {}",
            p.level,
            -p.economy.minimum
        );
        assert!(p.world.owed.is_empty() && p.world.money > p.at_twenty && p.moved > 0);
    }
}

#[test]
fn retire_the_last_expensive_loan_while_the_routes_can_carry_themselves() {
    // At month 122 these routes have more than a year's costs in
    // hand after retiring the debt. Keeping the loan until maturity
    // used to leave Easy 21,974 short before the last month's fares.
    let players = compete(Map::Compact, 0, 4, 5, Trial::Bank);
    let easy = &players[0];
    assert!(
        easy.economy.minimum >= 0,
        "Easy minimum {}",
        easy.economy.minimum
    );
    assert!(
        easy.world
            .actions
            .iter()
            .any(|(_, a)| matches!(a,Action::Loan(op) if matches!(**op,LoanOp::Repay{..})))
    );
    assert!(easy.world.owed.is_empty() && easy.moved > 0 && easy.world.money > easy.at_twenty);
}

#[test]
fn the_first_bus_after_an_early_repayment_must_still_leave_running_money() {
    // At month 51, paying off the bank left 249,778. A 202,667 bus
    // left 47,111, but just three months of bills before the next
    // fares cost 59,115 and took the company below zero.
    let players = compete(Map::Compact, 16, 4, 1, Trial::Variable);
    let hard = &players[2];
    assert!(
        hard.economy.minimum >= 0,
        "Hard minimum {}",
        hard.economy.minimum
    );
    assert!(
        hard.world
            .actions
            .iter()
            .any(|(_, a)| matches!(a,Action::Loan(op) if matches!(**op,LoanOp::Repay{..})))
    );
    assert!(hard.world.owed.is_empty() && hard.moved > 0 && hard.world.money > hard.at_twenty);
}

#[test]
fn an_eight_year_loan_still_needs_a_margin_on_expensive_buses() {
    // The opening bus earned a loss after another company joined
    // that market. Buying the largest model put Normal below zero
    // on the final instalments even with seven other lines working.
    let players = compete(Map::River, 17, 4, 0, Trial::Later);
    let n = &players[1];
    assert!(
        n.economy.minimum >= 0,
        "Normal minimum {}",
        n.economy.minimum
    );
    assert!(n.world.owed.is_empty() && n.moved > 0 && n.world.money > n.at_twenty);
}

#[test]
fn keep_the_last_loan_payments_when_easy_links_two_neighbouring_towns() {
    // At 4x on a small loan the second line once opened at the other
    // town, with another garage. The final debits took Easy below zero.
    let players = compete(Map::Compact, 15, 4, 5, Trial::Bank);
    let easy = &players[0];
    assert!(
        easy.economy.minimum >= 0,
        "Easy minimum {}",
        easy.economy.minimum
    );
    assert!(easy.world.owed.is_empty() && easy.world.money > easy.at_twenty);
    assert!(easy.moved > 0 && easy.world.lines.len() >= 2);
    let mut served = 0;
    let mut garages = 0;
    for (_, action) in &easy.world.actions {
        match action {
            Action::BuildConstruction(b) if b.file.as_str() == ROAD_DEPOT => garages += 1,
            Action::AssignLine(a) if a.line.is_some() => served += 1,
            _ => {}
        }
        if served == 2 {
            break;
        }
    }
    assert_eq!(
        (served, garages),
        (2, 1),
        "share one garage for both openings"
    );
}

#[test]
fn a_small_opening_loan_cannot_fund_a_depot_on_every_corridor() {
    // All three companies see the same opportunity. The cheap five-year
    // loan covers two routes from one depot. A third route with another
    // depot used to leave Normal short on the bank's last instalments.
    for speed in [1, 4] {
        let players = compete(Map::Compact, 9, speed, 0, Trial::Bank);
        for p in &players[1..] {
            assert_eq!(p.world.loans_taken, 1);
            assert!(
                p.economy.minimum >= 0,
                "{:?} at {speed}x: {}",
                p.level,
                p.economy.minimum
            );
            assert!(p.world.owed.is_empty() && p.world.money > p.at_twenty);
            assert!(p.moved > 0 && p.world.lines.len() >= 2);
        }
    }
}

#[test]
fn keep_the_depot_budget_when_the_affordable_routes_run_out() {
    // When the remaining intercity links need a new depot a local
    // loop can still consume the cash set aside for the final debits.
    let players = compete(Map::River, 15, 4, 2, Trial::Bank);
    let hard = &players[2];
    assert!(hard.economy.minimum >= 0, "{}", hard.economy.minimum);
    assert!(hard.world.owed.is_empty() && hard.world.money > hard.at_twenty);
    assert!(hard.world.lines.len() >= 4);
}

#[test]
fn survive_a_slow_start_with_a_short_loan_or_a_late_seat() {
    // All players pay for their own network, even when the last
    // operator to open has little choice of long routes.
    let mut problems = Vec::new();
    for (seed, speed, turn, trial) in [
        (2, 1, 2, Trial::Fixed),
        (0, 4, 1, Trial::Fixed),
        (11, 4, 3, Trial::Variable),
        (1, 1, 2, Trial::Bank),
        (4, 4, 1, Trial::Bank),
        (16, 1, 4, Trial::Bank),
        (1, 1, 5, Trial::Bank),
        (0, 4, 1, Trial::Bank),
        (1, 4, 2, Trial::Bank),
        (1, 4, 5, Trial::Bank),
        (3, 4, 4, Trial::Bank),
        (15, 4, 4, Trial::Bank),
        (17, 4, 4, Trial::Bank),
        (17, 4, 5, Trial::Bank),
    ] {
        for p in compete(Map::Compact, seed, speed, turn, trial) {
            assert!(p.moved > 0 && p.world.owed.is_empty());
            if p.economy.minimum < 0 || p.world.money <= p.at_twenty || p.world.money <= 0 {
                problems.push((
                    seed,
                    speed,
                    turn,
                    p.level,
                    p.economy.minimum,
                    p.world.money - p.at_twenty,
                ));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn keep_the_next_debits_available_when_a_full_direction_would_fill_another_bus() {
    for (seed, turn, trial) in [
        (17, 3, Trial::Fixed),
        (17, 3, Trial::Variable),
        (3, 1, Trial::Bank),
    ] {
        for p in compete(Map::Compact, seed, 4, turn, trial) {
            assert!(
                p.moved > 0 && p.world.owed.is_empty() && p.economy.minimum >= 0,
                "{seed} {:?} min {}",
                p.level,
                p.economy.minimum
            );
            assert!(
                p.world.money > p.at_twenty && p.world.money > 0,
                "{seed} {:?} year 20 {} year 25 {}",
                p.level,
                p.at_twenty,
                p.world.money
            );
        }
    }
}

#[test]
fn keep_growing_after_the_last_bank_payment_in_a_crowded_market() {
    for p in compete(Map::Compact, 9, 4, 2, Trial::Variable) {
        assert!(p.moved > 0 && p.world.owed.is_empty() && p.economy.minimum >= 0);
        assert!(
            p.world.money > p.at_twenty && p.world.money > 0,
            "{:?} year 20 {} year 25 {}",
            p.level,
            p.at_twenty,
            p.world.money
        );
    }
}

#[test]
fn keep_a_slow_opening_in_business_when_the_best_corridors_are_taken() {
    // At 1x, all six pairs in a compact market can already have
    // service when the last company finishes its second trip.
    for (seed, speed, turn, trial) in [
        (0, 1, 0, Trial::Fixed),
        (0, 1, 2, Trial::Bank),
        (1, 4, 5, Trial::Variable),
    ] {
        let players = compete(Map::Compact, seed, speed, turn, trial);
        for p in &players {
            assert!(p.moved > 0 && p.world.owed.is_empty());
            assert!(
                p.economy.minimum >= 0,
                "{:?} at {speed}x: {}",
                p.level,
                p.economy.minimum
            );
            assert!(p.world.money > p.at_twenty && p.world.money > 0);
        }
    }
}

#[test]
fn oak_services_pay_the_bank_and_all_their_bills_through_maturity() {
    // No fares until arrival. Use the same variable timetable, finite
    // queues, infrastructure bills and loan debits as the competitions.
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for speed in [1_u16, 4] {
            for seed in 0..20 {
                play_oak(level, speed, seed, networks::oak_opening());
            }
        }
    }
}

#[test]
fn the_two_unequal_branches_stay_solvent_through_the_last_payment() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for speed in [1_u16, 4] {
            for seed in 0..20 {
                play_oak(level, speed, seed, networks::uneven_branches(35));
            }
        }
    }
}

#[test]
fn easy_can_support_a_shared_garage_as_the_only_ai() {
    // Let both buses drive to their stops before carrying anyone.
    // Count the bank debit before any tickets received that month.
    for speed in [1_u16, 4] {
        for seed in 0..20 {
            let p = run_oak(
                AiDifficulty::Easy,
                speed,
                seed,
                networks::uneven_branches(35),
                false,
                25,
            );
            assert!(
                p.world.money > p.at_twenty,
                "easy speed {speed} seed {seed} cash {} at twenty {}",
                p.world.money,
                p.at_twenty
            );
        }
    }
}

fn play_oak(level: AiDifficulty, speed: u16, seed: u8, world: World) {
    run_oak(level, speed, seed, world, true, 13);
}

fn run_oak(
    level: AiDifficulty,
    speed: u16,
    seed: u8,
    world: World,
    competing: bool,
    years: u32,
) -> Company {
    let start = Instant::now();
    let mut p = Company::new(
        Map::Compact,
        seed,
        level,
        0,
        start,
        Some(start + Duration::from_secs(5)),
    );
    p.mind.set_ai_competition(competing);
    p.world = world;
    if !competing {
        p.dispatch = Some(BTreeMap::new());
    }
    p.world.year = 1960;
    let mut book = queues(&p.world, seed);
    for second in 0..(years * YEAR) {
        let now = start + Duration::from_millis(u64::from(second) * 1000 / u64::from(speed));
        p.advance(&mut book, now, second, seed, speed);
        p.operate(&mut book, second);
        let month = (second + 1) * 12 / YEAR;
        if month != second * 12 / YEAR {
            for q in book.values_mut() {
                q.deliveries.retain(|(s, _)| *s + YEAR > second);
            }
            p.close_month(&book, month);
            refresh_riders(&mut p.world, &book);
        }
    }
    let w = &p.world;
    if std::env::var_os("TPF3MP_AI_TRACE").is_some() {
        println!(
            "maturity {level:?} {speed} {seed} cash {} low {} debt {}, moved {}",
            w.money, p.economy.minimum, w.loans, p.moved
        );
    }
    assert!(
        p.economy.minimum >= 0 && w.money > 0 && w.owed.is_empty() && w.loans_taken == 1,
        "{level:?} speed {speed} seed {seed} cash {} low {} debt {}, moved {}: {:?}",
        w.money,
        p.economy.minimum,
        w.loans,
        p.moved,
        p.mind
            .take_said()
            .iter()
            .filter(|l| !l.starts_with("found no"))
            .take(32)
            .collect::<Vec<_>>()
    );
    assert_eq!((w.lines.len(), w.stations.len(), w.depots.len()), (2, 3, 1));
    assert!(
        p.moved > 400
            && w.lines
                .iter()
                .all(|l| l.profit > 0 && !l.vehicles.is_empty())
    );
    p
}

#[test]
#[ignore = "5,120 complete openings on the same road grid"]
fn unequal_branches_at_every_district_orientation() {
    // Rotate housing, shops and workplaces in each town independently.
    for pattern in 0..64 {
        for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
            for speed in [1_u16, 4] {
                for seed in 0..20 {
                    let mut w = networks::uneven_branches(35);
                    for (i, t) in w.towns.iter_mut().enumerate() {
                        let shift = (pattern >> (2 * i)) % 4;
                        let mut cs = t.centres.to_vec();
                        for c in &mut cs {
                            let mut x = c.x - t.pos.x;
                            let mut y = c.y - t.pos.y;
                            for _ in 0..shift {
                                (x, y) = (-y, x);
                            }
                            c.x = t.pos.x + x;
                            c.y = t.pos.y + y;
                        }
                        t.centres = BoundedVec::new(cs).unwrap();
                    }
                    play_oak(level, speed, seed, w);
                }
            }
        }
    }
}

#[test]
fn keep_the_last_instalments_when_the_same_towns_draw_different_offers() {
    // At 4x one company went under when a second operator appeared
    // mid-build. On the other draw the last few payments overtook
    // the receipts from two local loops.
    for (seed, turn) in [(8, 1), (18, 5)] {
        check_market(Map::Compact, seed, 4, turn);
    }
}

fn check_market(map: Map, seed: u8, speed: u16, turn: usize) {
    for p in play_market(map, seed, speed, turn, Trial::Bank, seed + 47) {
        let w = &p.world;
        assert!(
            p.economy.minimum >= 0
                && p.moved > 0
                && w.owed.is_empty()
                && w.money > 0
                && w.money > p.at_twenty,
            "{map:?} {seed} {speed}x order {turn} {:?}, minimum {}, final {}, growth {}, riders {}, debts {}",
            p.level,
            p.economy.minimum,
            w.money,
            w.money - p.at_twenty,
            p.moved,
            w.owed.len()
        );
    }
}

#[test]
#[ignore = "alternate bank offers for the same travel markets"]
fn replay_the_markets_with_independent_bank_draws() {
    for map in [Map::Compact, Map::River] {
        for speed in [1, 4] {
            for seed in 0..20 {
                for turn in 0..6 {
                    check_market(map, seed, speed, turn);
                }
            }
        }
    }
}

#[test]
fn keep_the_local_bus_money_past_the_last_debit() {
    // A depot in Ash was built a month before the bus became
    // unaffordable. The final payment put Easy 26,818 below zero.
    let players = compete(Map::Compact, 15, 4, 1, Trial::Bank);
    let easy = &players[0];
    assert!(
        easy.moved > 0 && easy.economy.minimum >= 0,
        "{}",
        easy.economy.minimum
    );
    assert!(easy.world.owed.is_empty() && easy.world.money > easy.at_twenty);
}

#[test]
fn a_newcomer_can_earn_on_a_busy_line_after_the_first_operator_has_expanded() {
    // There are only three town pairs. Normal opens two, then
    // the third while Hard waits for evidence of unmet traffic.
    // With one slow departure every 1,570 s Hard used to carry
    // only 373 people in 25 years and lose over three million.
    // At 4× a queue after the first trip could also trigger
    // a purchase before a competing departure cleared it. Hard
    // sold the whole fleet after delivering only 126 passengers.
    for (speed, bank) in [(1, 64), (1, 17), (4, 17), (4, 64)] {
        let players = play_market(Map::Districts(3), 17, speed, 2, Trial::Approach, bank);
        let [easy, normal, hard] = &players;
        assert!(normal.moved > 0 && normal.world.money > 0 && normal.world.owed.is_empty());
        assert!(hard.moved > 0 && hard.world.owed.is_empty());
        assert!(
            hard.world.money > 0 && hard.world.money > hard.at_twenty,
            "moved {}, balance {}, year 20 {}",
            hard.moved,
            hard.world.money,
            hard.at_twenty
        );
        assert!(easy.moved > 0 || easy.world.loans_taken == 0);
        assert!(
            hard.moved > 800 && !hard.fleet.is_empty(),
            "{speed} {bank} {}",
            hard.moved
        );
    }
}

#[test]
fn check_the_last_market_before_borrowing_during_a_rival_launch() {
    // All three companies start with nothing. While Easy is at
    // the bank Hard dispatches a bus on the last uncovered road.
    for seed in [10, 14] {
        let players = play_market(Map::Districts(3), seed, 1, 2, Trial::Approach, seed);
        let [easy, normal, hard] = &players;
        for p in [normal, hard] {
            assert!(p.moved > 0 && p.world.owed.is_empty() && !p.world.lines.is_empty());
            assert!(
                p.world.money > 0 && p.world.money > p.at_twenty,
                "draw {seed} {:?} moved {}, end {}, year 20 {}",
                p.level,
                p.moved,
                p.world.money,
                p.at_twenty
            );
        }
        assert!(
            easy.moved > 0 || easy.world.loans_taken == 0,
            "draw {seed} paid for a loan but never carried anyone, ended at {}",
            easy.world.money
        );
    }
}

#[test]
fn let_a_single_ai_fund_two_busy_roads_without_dipping_below_zero() {
    // The usual five million due in five years left Easy
    // 922,858 in the red at its worst on this three-town start.
    let [p] = play_roster(
        Map::Districts(3),
        7,
        1,
        0,
        Trial::Approach,
        7,
        [(0, AiDifficulty::Easy)],
    );
    assert!(
        p.economy.minimum >= 0,
        "low {}, {} carried, end {}",
        p.economy.minimum,
        p.moved,
        p.world.money
    );
    assert!(p.moved > 0 && p.world.lines.len() >= 2 && p.world.owed.is_empty());
    assert!(p.world.money > 0 && p.world.money > p.at_twenty);
}

#[test]
fn two_branches_can_pay_when_even_a_full_town_bus_cannot() {
    // The local destinations are missing, but the districts are
    // only 430 m apart. Even a full bus both ways cannot pay for
    // the stops and garage. Oak can serve two towns from one yard.
    for offset in [0, 47] {
        for (speed, turn) in [(1, 2), (1, 5), (4, 5)] {
            let group = later_case(Map::Compact, 17, speed, turn, Trial::Approach, offset);
            let easy = &group[0];
            assert_eq!(easy.world.depots.len(), 1);
            assert!(
                easy.world.money > 0 && easy.world.money > easy.at_twenty,
                "{speed}x order {turn} offset {offset}, balance {}, last five years {}",
                easy.world.money,
                easy.world.money - easy.at_twenty
            );
            assert!(
                easy.fleet
                    .values()
                    .any(|b| b.pair == (3, 1) || b.pair == (1, 3))
            );
            assert!(
                easy.fleet
                    .values()
                    .any(|b| b.pair == (3, 4) || b.pair == (4, 3))
            );
            assert!(group[1..].iter().all(|p| p.world.money > 0));
        }
    }
}

#[test]
fn keep_an_easy_service_when_two_companies_open_the_same_corridor() {
    // At 4× both companies order their buses before either
    // service is visible. The first bad spell used to end Easy's
    // business after 54 passengers. Count only delivered riders.
    let players = later_case(Map::Compact, 2, 4, 2, Trial::Approach, 47);
    let easy = &players[0];
    assert!(easy.moved > 900, "delivered {}", easy.moved);
    assert!(!easy.fleet.is_empty());
    assert!(easy.world.money > 0 && easy.world.money > easy.at_twenty);
    assert!(
        players
            .iter()
            .all(|p| p.world.money > 0 && p.world.owed.is_empty())
    );
}

#[test]
fn a_late_entrant_can_recover_on_a_second_shared_corridor() {
    // The other operators have all three pairs covered before
    // Hard enters. The first service alone lost its passengers as
    // Normal expanded, stranding the garage after just 121 trips.
    let players = later_case(Map::Districts(3), 7, 1, 0, Trial::Approach, 0);
    let hard = &players[2];
    assert!(hard.moved > 600, "delivered {}", hard.moved);
    assert!(!hard.fleet.is_empty());
    assert!(
        players
            .iter()
            .all(|p| p.world.money > 0 && p.world.money > p.at_twenty && p.world.owed.is_empty())
    );
}

#[test]
fn a_smaller_fee_keeps_two_late_starters_earning_in_three_towns() {
    // Normal has a head start. Easy finds one free pair.
    // By the time Hard enters every corridor has an operator.
    for speed in [1, 4] {
        let players = later_case(Map::Districts(3), 5, speed, 4, Trial::Approach, 0);
        for p in &players {
            assert!(
                p.world.money > 0 && p.world.money > p.at_twenty,
                "{speed}x {:?} {} {}",
                p.level,
                p.world.money,
                p.at_twenty
            );
            assert!(p.world.owed.is_empty() && !p.fleet.is_empty() && p.moved > 600);
        }
        for i in [0, 2] {
            assert_eq!(players[i].economy.repayments, 8_320_000);
        }
    }
}

#[test]
fn the_only_ai_can_expand_after_a_fast_start_on_a_two_year_loan() {
    // At 4× the clock allows Easy one bus on credit. The slower
    // bus could not fund the next route and a replacement. It
    // delivered just 505 passengers in 25 years with 39 still waiting.
    for n in [3, 4] {
        let [p] = play_roster(
            Map::Districts(n),
            11,
            4,
            0,
            Trial::Approach,
            58,
            [(0, AiDifficulty::Easy)],
        );
        assert!(
            p.world.owed.is_empty() && p.world.money > 0 && p.world.money > p.at_twenty,
            "{n} towns, delivered {}, balance {}, year 20 {}",
            p.moved,
            p.world.money,
            p.at_twenty
        );
        assert!(p.moved > 1_000);
        assert!(
            p.world
                .lines
                .iter()
                .filter(|l| !l.vehicles.is_empty() && l.problems == 0)
                .count()
                >= 2
        );
    }
}

#[test]
fn compare_longer_routes_only_when_a_second_one_can_use_the_garage() {
    // At 4× one fast bus on the short Oak to Ash route can
    // fill every seat yet struggle to replace itself. Didcot
    // can reach both Ely and Ash from the same garage. Take Ash
    // away and the last long link is again a fallback.
    for (n, first) in [(4, "Didcot - Ely Bus"), (3, "Didcot - Oak Bus")] {
        let [p] = play_roster(
            Map::Districts(n),
            10,
            4,
            0,
            Trial::Approach,
            10,
            [(0, AiDifficulty::Easy)],
        );
        assert_eq!(p.world.lines[0].name.as_str(), first);
        assert!(
            p.moved > 1_500
                && p.world.lines.len() >= 3
                && p.world.money > 0
                && p.world.money > p.at_twenty
                && p.world.owed.is_empty(),
            "{} {} {}",
            p.moved,
            p.world.money,
            p.at_twenty
        );
    }
}

#[test]
fn keep_a_nearby_opening_when_the_longer_ride_would_miss_a_payment() {
    // Loan 54 includes 8 million at 5% over two years. On the
    // faster clock a long ride from the garage cannot bring in
    // the second fare before too much of that loan is gone.
    let [p] = play_roster(
        Map::Districts(4),
        7,
        4,
        0,
        Trial::Approach,
        54,
        [(0, AiDifficulty::Easy)],
    );
    let actions = &p.world.actions;
    let borrowed = actions
        .iter()
        .find(|(_, a)| matches!(a, Action::Loan(_)))
        .unwrap()
        .0;
    let dispatched = actions
        .iter()
        .find(|(_, a)| matches!(a, Action::AssignLine(_)))
        .unwrap()
        .0;
    // Leave for the first stop within five months of borrowing,
    // before waiting for a second survey uses two more payments.
    let wait = dispatched.duration_since(borrowed).as_secs() * 4;
    assert!(
        wait * 12 <= 5 * u64::from(YEAR),
        "waited {wait} game seconds"
    );
    assert!(
        p.moved > 1_000
            && p.world.money > p.at_twenty
            && p.world.money > 0
            && p.world.owed.is_empty()
            && p.world.lines.len() >= 2,
        "delivered {}, balance {}, year 20 {}",
        p.moved,
        p.world.money,
        p.at_twenty
    );
}

#[test]
fn the_only_easy_bus_must_recover_the_opening_costs() {
    // One busy pair and a fee of three million. At 4x the driver
    // has time for only one bus before the first receipts.
    for v in [1, 4] {
        let [p] = play_roster(
            Map::Hills(2),
            6,
            v,
            0,
            Trial::Approach,
            145,
            [(0, AiDifficulty::Easy)],
        );
        assert!(
            p.world.money > 0
                && p.world.money > p.at_twenty
                && p.world.owed.is_empty()
                && p.moved > 500,
            "{v}x cash {} growth {} moved {}",
            p.world.money,
            p.world.money - p.at_twenty,
            p.moved
        );
    }
}

#[test]
fn easy_can_start_away_from_a_rival_interchange() {
    // Easy and Hard both saw Ely to Ash as unserved. Hard's bus
    // got there first. There are also paying riders from Oak.
    for bank in [83, 139] {
        let [easy, normal, hard] = play_market(Map::Hills(4), 0, 4, 2, Trial::Approach, bank);
        assert!(normal.world.money > 0 && hard.world.money > 0);
        assert!(
            easy.moved > 0
                && !easy.world.vehicles.is_empty()
                && easy.world.owed.is_empty()
                && easy.world.money > 0
                && easy.world.money > easy.at_twenty,
            "{bank} cash {} growth {} moved {}",
            easy.world.money,
            easy.world.money - easy.at_twenty,
            easy.moved
        );
        assert!(
            easy.fleet
                .values()
                .any(|b| matches!(b.pair, (3, 4) | (4, 3)))
        );
    }
}

#[test]
fn a_second_bus_route_can_compete_for_both_commutes() {
    // Normal is already running on the second corridor. The
    // faster bus still has to pay for itself from the unserved
    // passengers alone. The first example starts Hard last.
    for (seed, turn, bank) in [(13, 4, 152), (16, 2, 99)] {
        let [easy, normal, hard] = play_market(Map::Hills(3), seed, 4, turn, Trial::Approach, bank);
        let w = &hard.world;
        let bus = w
            .actions
            .iter()
            .filter_map(|(_, a)| match a {
                Action::BuyVehicle(b) => Some(b.consist[0].model.as_str()),
                _ => None,
            })
            .nth(1);
        assert!(normal.world.money > normal.at_twenty && normal.world.money > 0);
        assert!(easy.world.money > 0 || easy.world.loans_taken == 0);
        assert!(
            bus == Some("vehicle/bus/express.mdl")
                && w.money > 0
                && w.money > hard.at_twenty
                && w.owed.is_empty()
                && w.lines.iter().filter(|l| !l.vehicles.is_empty()).count() >= 2,
            "{seed} {bus:?} cash {} growth {} moved {} active {}",
            w.money,
            w.money - hard.at_twenty,
            hard.moved,
            w.lines.iter().filter(|l| !l.vehicles.is_empty()).count()
        );
    }
}

#[test]
fn easy_can_follow_a_busy_opening_with_a_second_route() {
    // Normal's services already reach both towns. Another
    // operator can open the last branch before Easy checks back.
    // The survey can be earlier. The orders still take 20 s each.
    for (seed, speed) in [(0, 4), (8, 1)] {
        let players = compete(Map::Compact, seed, speed, 4, Trial::Approach);
        let easy = &players[0];
        let w = &easy.world;
        assert!(
            w.money > 0 && w.money > easy.at_twenty && easy.moved > 1_000,
            "{speed}x cash {} growth {} moved {}",
            w.money,
            w.money - easy.at_twenty,
            easy.moved
        );
        let mut starts = w
            .actions
            .iter()
            .filter_map(|(at, a)| matches!(a, Action::AssignLine(_)).then_some(*at));
        let first = starts.next().unwrap();
        assert!(starts.next().unwrap().duration_since(first) <= Duration::from_secs(100));
        assert_eq!(w.loans_taken, 1);
        assert_eq!(w.depots.len(), 1);
        assert!(w.lines.len() >= 2);
        for p in &players {
            assert!(p.world.money > 0 && p.world.money > p.at_twenty && p.world.owed.is_empty());
        }
    }
}

#[test]
fn easy_can_choose_a_busy_regional_link_when_competing() {
    // Easy can use the same express to reach Ely as to reach
    // Oak. It will earn from fewer people but at a higher fare.
    // The other two operators can still pay off their loans.
    let players = compete(Map::Districts(3), 18, 1, 0, Trial::Approach);
    let easy = &players[0];
    assert!(
        easy.fleet
            .values()
            .any(|b| matches!(b.pair, (1, 2) | (2, 1)))
    );
    for p in &players {
        let w = &p.world;
        assert!(
            p.moved > 0
                && !w.vehicles.is_empty()
                && w.owed.is_empty()
                && w.money > 0
                && w.money > p.at_twenty,
            "{:?} moved {} cash {} growth {}",
            p.level,
            p.moved,
            w.money,
            w.money - p.at_twenty
        );
    }
}

#[test]
fn hard_can_reach_a_third_town_from_a_shared_opening() {
    // Both ends offer the same immediate return. The garage
    // by Oak also reaches the third town. The first corridor
    // can pay for a slower bus but not the usual express.
    for bank in [97, 153] {
        let [_, normal, hard] = play_market(Map::Hills(3), 14, 4, 4, Trial::Approach, bank);
        let w = &hard.world;
        assert!(normal.world.money > 0 && normal.world.money > normal.at_twenty);
        assert_eq!(w.depots.len(), 1);
        assert!(
            w.money > 0 && w.money > hard.at_twenty && w.owed.is_empty() && hard.moved > 800,
            "{bank} cash {} growth {} moved {}",
            w.money,
            w.money - hard.at_twenty,
            hard.moved
        );
        for town in [1, 2] {
            assert!(
                hard.fleet
                    .values()
                    .any(|b| b.pair == (town, 3) || b.pair == (3, town))
            );
        }
    }
}

#[test]
fn hard_keeps_a_competitive_timetable_through_the_last_payments() {
    // Two 53 million loans both outlast every opening bus.
    // Switching to slower buses at the first renewals cost Hard
    // the fares to get through the final instalments.
    for (seed, turn) in [(0, 4), (16, 2)] {
        let players = later_case(Map::Compact, seed, 4, turn, Trial::Approach, 47);
        for p in &players {
            assert!(
                p.world.money > 0 && p.world.money > p.at_twenty && !p.fleet.is_empty(),
                "{seed} {:?} moved {} cash {} growth {}",
                p.level,
                p.moved,
                p.world.money,
                p.world.money - p.at_twenty
            );
        }
        let hard = &players[2];
        assert!(hard.moved > 1500);
        assert!(
            hard.world
                .lines
                .iter()
                .filter(|l| !l.vehicles.is_empty())
                .count()
                >= 3
        );
    }
}

#[test]
fn keep_the_only_bus_earning_in_a_contested_market_through_renewal() {
    // When the slow replacement lost its riders, the last operator
    // in the first case sold it and borrowed another 49 million.
    // The short loan and the working bus must be enough.
    for (seed, speed) in [(7, 1), (7, 4), (3, 4)] {
        let players = later_case(Map::Districts(3), seed, speed, 0, Trial::Approach, 47);
        assert_eq!(players[2].world.loans_taken, 1);
        for p in &players {
            assert!(
                !p.fleet.is_empty() && p.world.money > 0 && p.world.money > p.at_twenty,
                "{seed} {speed}x {:?} {} {}",
                p.level,
                p.world.money,
                p.at_twenty
            );
        }
    }
}

#[test]
fn easy_can_recover_from_one_route_while_the_second_operator_stays_profitable() {
    for (map, seed, bank) in [(Map::Districts(3), 8, 8), (Map::Hills(3), 7, 146)] {
        for speed in [1, 4] {
            let [easy, normal, hard] = play_market(map, seed, speed, 1, Trial::Approach, bank);
            for p in [&easy, &hard] {
                assert!(
                    p.moved > 0
                        && !p.fleet.is_empty()
                        && p.world.owed.is_empty()
                        && p.world.money > 0
                        && p.world.money > p.at_twenty,
                    "{map:?} {speed}x {:?} {} {}",
                    p.level,
                    p.world.money,
                    p.at_twenty
                );
            }
            assert!(hard.world.money > easy.world.money);
            assert!(normal.moved > 0 || normal.world.loans_taken == 0);
        }
    }
}

#[test]
fn keep_the_first_easy_bus_earning_when_two_other_companies_are_waiting() {
    for v in [1, 4] {
        let [e, n, h] = play_market(Map::Hills(2), 6, v, 0, Trial::Approach, 145);
        for waiting in [n, h] {
            assert!(waiting.moved > 0 || waiting.world.loans_taken == 0);
        }
        assert!(
            e.world.money > 0
                && e.world.money > e.at_twenty
                && e.world.owed.is_empty()
                && e.moved > 500,
            "{v}x cash {} growth {} moved {}",
            e.world.money,
            e.world.money - e.at_twenty,
            e.moved
        );
    }
}

#[test]
fn the_only_regional_opening_has_to_earn_the_loan_fee_too() {
    for speed in [1, 4] {
        for turn in [0, 3] {
            let [easy, normal, hard] =
                play_market(Map::Districts(2), 5, speed, turn, Trial::Approach, 5);
            assert!(normal.moved > 0 || normal.world.loans_taken == 0);
            for p in [easy, hard] {
                assert!(
                    p.moved > 0
                        && !p.fleet.is_empty()
                        && p.world.owed.is_empty()
                        && p.world.money > 0
                        && p.world.money > p.at_twenty,
                    "speed {speed} order {turn} {:?} {} {}",
                    p.level,
                    p.world.money,
                    p.at_twenty
                );
            }
        }
    }
}

#[test]
fn a_single_route_can_carry_a_modest_loan_at_both_speeds() {
    for speed in [1, 4] {
        for (map, seed, bank) in [(Map::Districts(2), 3, 50), (Map::Hills(2), 0, 83)] {
            for (turn, i) in [(1, 2), (2, 1)] {
                let players = play_market(map, seed, speed, turn, Trial::Approach, bank);
                let p = &players[i];
                assert!(
                    p.moved > 0
                        && !p.fleet.is_empty()
                        && p.world.owed.is_empty()
                        && p.world.money > 0
                        && p.world.money > p.at_twenty,
                    "{map:?} {speed}x {:?} {} {}",
                    p.level,
                    p.world.money,
                    p.at_twenty
                );
            }
        }
        // With the fuller loads and a garage to itself, Hard
        // can use the extra time without going overdrawn.
        let [_, _, p] = play_market(Map::Districts(2), 4, speed, 1, Trial::Approach, 4);
        assert!(
            p.moved > 0
                && !p.fleet.is_empty()
                && p.world.owed.is_empty()
                && p.world.money > p.at_twenty
                && p.world.money > 0
                && p.economy.minimum >= 0,
            "{speed}x {} {} {}",
            p.economy.minimum,
            p.world.money,
            p.at_twenty
        );
    }
}

fn try_both_markets(level: AiDifficulty, people: u32, seed: u8, bank: u8, speed: u16) -> Company {
    let [p] = play_roster(
        Map::Supplier(people),
        seed,
        speed,
        0,
        Trial::Approach,
        bank,
        [(0, level)],
    );
    let w = &p.world;
    let sales = p.economy.mill.as_ref().unwrap();
    assert!(
        w.owed.is_empty()
            && w.loans_taken > 0
            && w.lines
                .iter()
                .any(|l| l.problems == 0 && !l.vehicles.is_empty()),
        "{level:?} people {people} speed {speed} draw {seed} offers {bank}"
    );
    assert!(sales.total <= 25 * 42);
    if people <= 36 {
        assert!(
            sales.total >= 25 * 22
                && w.money > 0
                && w.money > p.at_twenty
                && !w.replaced.is_empty(),
            "{level:?} people {people} speed {speed} draw {seed} offers {bank}, units {}, cash {}, year 20 {}",
            sales.total,
            w.money,
            p.at_twenty
        );
    }
    p
}

#[test]
fn start_with_the_delivery_when_the_only_bus_would_just_break_even() {
    // At 4x Hard added its first truck in year 25 with too
    // little cash to pay the bills until the first full delivery.
    let p = try_both_markets(AiDifficulty::Hard, 36, 5, 83, 4);
    assert!(p.moved > 0);
    for speed in [1, 4] {
        try_both_markets(AiDifficulty::Easy, 36, 17, 5, speed);
    }
}

#[test]
fn the_only_truck_is_renewed_as_soon_as_a_year_of_bills_fits() {
    for speed in [1, 4] {
        for seed in [0, 9, 19] {
            let easy = try_both_markets(AiDifficulty::Easy, 0, seed, 17, speed);
            assert_eq!(easy.world.replaced.len(), 1);
            assert!(easy.world.money >= 200_000);
            let w = &easy.world;
            assert_eq!(w.depots[0].at.x, 1_250_000);
            assert_eq!(w.depots[0].at.y.abs(), 37_000);
        }
    }
}

#[test]
#[ignore = "25-year company accounts for two towns, a supplier and one delivery order"]
fn deliver_goods_or_carry_people_as_their_markets_change() {
    for level in LEVELS {
        for people in [0, 36, 48, 72, 96] {
            let mut positive = 0;
            let mut growing = 0;
            let mut both = 0;
            let mut dips = 0;
            for seed in [0, 5, 9, 13, 17, 19] {
                for bank in [5, 6, 17, 83] {
                    for speed in [1, 4] {
                        let p = try_both_markets(level, people, seed, bank, speed);
                        let units = p.economy.mill.as_ref().unwrap().total;
                        positive += usize::from(p.world.money > 0);
                        growing += usize::from(p.world.money > 0 && p.world.money > p.at_twenty);
                        both += usize::from(p.moved > 0 && units > 0);
                        dips += usize::from(p.economy.minimum < 0);
                        if people >= 48 {
                            assert!(p.moved > 0);
                        }
                    }
                }
            }
            println!(
                "{level:?} {people} each way, {positive} positive {growing} growing {both} serving both {dips} overdrafts"
            );
            assert_eq!(positive, 48);
            assert!(5 * growing >= 4 * 48);
            if people >= 72 {
                assert!(5 * both >= 4 * 48);
            }
        }
    }
}
#[test]
fn a_new_entrant_needs_a_bus_in_time_for_the_return_as_well() {
    // At 4x, with Normal and Easy already in these towns, Hard's
    // slower bus lost the return passengers to an existing service.
    // Every company gets the same offers and sees the same towns.
    for seed in [11, 13] {
        let [easy, normal, hard] =
            play_market(Map::Districts(3), seed, 4, 4, Trial::Approach, seed + 47);
        for p in [&easy, &normal, &hard] {
            assert!(
                p.world.money > 0 && p.world.owed.is_empty() && p.moved > 0,
                "{seed} {:?} cash {} riders {}",
                p.level,
                p.world.money,
                p.moved
            );
        }
        assert!(
            hard.moved >= 800
                && hard.world.money > hard.at_twenty
                && hard
                    .world
                    .lines
                    .iter()
                    .filter(|l| l.problems == 0 && !l.vehicles.is_empty())
                    .count()
                    >= 2,
            "{seed} cash {} growth {} riders {}",
            hard.world.money,
            hard.world.money - hard.at_twenty,
            hard.moved
        );
    }
}
#[test]
fn start_the_service_that_would_take_longer_to_add_on_credit() {
    // All four companies can share a garage and still cover the
    // bus before the final payment. A bus first leaves no time for
    // a truck and terminal to recover their additional cost.
    for (level, bank) in [
        (AiDifficulty::Hard, 5),
        (AiDifficulty::Normal, 6),
        (AiDifficulty::Hard, 83),
        (AiDifficulty::Easy, 6),
    ] {
        let p = try_both_markets(level, 48, 0, bank, 4);
        let w = &p.world;
        assert!(
            w.money > 0
                && w.money > p.at_twenty
                && p.moved >= 400
                && p.economy.mill.as_ref().unwrap().total >= 25 * 22,
            "{level:?}, offers {bank}, receipts {}, riders {}, cargo {}",
            w.money,
            p.moved,
            p.economy.mill.as_ref().unwrap().total
        );
        assert_eq!(w.depots.len(), 1);
        assert_eq!(w.line_modes[0].1, 4);
        assert_eq!(w.line_modes[1].1, 3);
        assert_eq!(w.loans_taken, 1);
    }
    // With only 5 million for three years the same pairing
    // would leave Easy's single starter alone too long.
    let p = try_both_markets(AiDifficulty::Easy, 48, 0, 83, 4);
    assert_eq!(p.world.line_modes[0].1, 3);
    assert!(p.moved >= 400 && p.world.money > 0);
}
#[test]
fn compare_two_spokes_with_one_independent_start_before_buying_a_garage() {
    // At 1x, Easy used to take one bus to the third town then
    // left the other route to Normal. It can earn fares on both
    // with three stops and only one garage.
    let [easy, normal, hard] = play_market(Map::Hills(3), 7, 1, 0, Trial::Approach, 90);
    for p in [&easy, &normal, &hard] {
        assert!(
            p.world.money > 0 && p.world.owed.is_empty() && p.moved > 0,
            "{:?} balance {} and {} riders",
            p.level,
            p.world.money,
            p.moved
        );
    }
    assert!(easy.world.money > easy.at_twenty && easy.moved >= 900);
    assert_eq!(easy.world.depots.len(), 1);
    assert_eq!(easy.world.stations.len(), 3);
    assert_eq!(
        easy.world
            .lines
            .iter()
            .filter(|l| l.problems == 0 && !l.vehicles.is_empty())
            .count(),
        2
    );
    // Hard can run the stronger branch without its partner. Seeing
    // both roads at the outset changes which end gets the garage.
    let [_, normal, hard] = play_market(Map::Districts(3), 13, 1, 5, Trial::Approach, 13);
    assert!(
        hard.economy.minimum >= 0
            && hard.world.owed.is_empty()
            && hard.moved >= 1500
            && hard.world.money > hard.at_twenty,
        "min {}, riders {}, cash {}",
        hard.economy.minimum,
        hard.moved,
        hard.world.money
    );
    assert_eq!(hard.world.depots.len(), 1);
    assert!(normal.moved > 0 && normal.world.money > 0);
}
#[test]
fn share_a_bus_garage_in_time_for_the_first_delivery_to_cover_the_truck() {
    // The operator starts with a 5 million loan for three
    // years. A second depot delayed the first truck until
    // year 25 even though the road from the first was open.
    for speed in [1, 4] {
        let easy = try_both_markets(AiDifficulty::Easy, 48, 9, 83, speed);
        assert!(
            easy.world.money > easy.at_twenty && easy.moved >= 400,
            "riders {}, cash {}, year 20 {}",
            easy.moved,
            easy.world.money,
            easy.at_twenty
        );
        assert_eq!(easy.world.depots.len(), 1);
        assert!(easy.economy.mill.as_ref().unwrap().total >= 4 * 22);
        let w = &easy.world;
        assert!(P::of(w.depots[0].at).flat_distance(P::of(w.industries[0].pos)) > 1_500.);
    }
}

#[test]
fn keep_the_bank_payment_during_a_contested_river_expansion() {
    // At the fixed start the relief bus used to take the balance
    // below zero in month 65. When driving from the garage another
    // route needs its second departure early enough to pay for itself.
    later_case(Map::River, 15, 4, 1, Trial::Later, 0);
    later_case(Map::River, 15, 4, 1, Trial::Approach, 0);
    later_case(Map::River, 15, 1, 4, Trial::Approach, 0);
}

#[test]
fn two_towns_can_keep_both_operators_earning_without_a_six_bus_fleet() {
    // At 1x Hard used to take six buses to serve this one route.
    // By year 25 Easy had sold its last one. At 4x on the other
    // draw both kept running but Easy never cleared the deficit.
    for (seed, bank, speed) in [(4, 51, 1), (13, 13, 4)] {
        let [easy, normal, hard] =
            play_market(Map::Districts(2), seed, speed, 0, Trial::Approach, bank);
        for p in [&easy, &hard] {
            let w = &p.world;
            assert!(
                w.owed.is_empty() && w.money > 0 && w.money > p.at_twenty && p.moved > 400,
                "{seed} {:?} cash {} from {}, riders {}",
                p.level,
                w.money,
                p.at_twenty,
                p.moved
            );
            assert!(
                w.lines
                    .iter()
                    .any(|l| l.problems == 0 && !l.vehicles.is_empty())
            );
        }
        // There is no third independent corridor. If Normal sits
        // this one out it should not owe the bank for doing so.
        if normal.moved == 0 {
            assert_eq!(normal.world.loans_taken, 0);
        }
        assert!(hard.world.money > easy.world.money);
        if speed == 1 {
            assert!(easy.moved + hard.moved >= 1_345);
            assert!(hard.economy.minimum >= 0 && hard.world.money > 6_408_784);
            assert!(hard.moved >= 800 && hard.world.vehicles.len() <= 3);
        }
    }
}

#[test]
fn reach_a_third_town_from_the_far_end_of_the_first_route_on_easy() {
    // At 1x the first service leaves Easy short at year 25 even
    // running nearly full. Its garage is over 3.5 km from the
    // interchange. A second bus can reach it before the first
    // line has a full year's accounts. No new depot is needed.
    // At 4x, draw 9 with offer 148 now finds a closer connection
    // earlier (see survey_the_next_link_before_easy_spends_the_opening_loan).
    // Keep exercising a real 4x dispatch over 3.5 km here as well.
    for (seed, speed, turn, bank) in [(9, 1, 2, 92), (2, 4, 0, 85), (17, 4, 5, 100)] {
        let [easy, normal, hard] =
            play_market(Map::Hills(4), seed, speed, turn, Trial::Approach, bank);
        for p in [&easy, &normal, &hard] {
            assert!(
                p.world.owed.is_empty()
                    && p.world.money > 0
                    && p.world.money > p.at_twenty
                    && p.moved > 0,
                "{speed}x {:?}, cash {}, year 20 {}, riders {}",
                p.level,
                p.world.money,
                p.at_twenty,
                p.moved
            );
        }
        assert_eq!(easy.world.depots.len(), 1);
        assert_eq!(easy.world.stations.len(), 3);
        assert_eq!(
            easy.world
                .lines
                .iter()
                .filter(|l| l.problems == 0 && !l.vehicles.is_empty())
                .count(),
            2
        );
        let w = &easy.world;
        let depot = P::of(w.depots[0].at);
        let stops = &w.lines[1].stops;
        assert!(stops.iter().any(|id| w.lines[0].stops.contains(id)));
        let nearest = stops
            .iter()
            .map(|id| {
                let at = w.stations.iter().find(|s| s.id == *id).unwrap().pos;
                let town = w.town_of(at).unwrap();
                let centre = w.towns.iter().find(|t| t.id.0 == town).unwrap().pos;
                depot.flat_distance(P::of(centre))
            })
            .fold(f64::INFINITY, f64::min);
        assert!(
            nearest > 3_500.0 && nearest <= 4_500.0,
            "{seed} {speed}x offer {bank}, {nearest}"
        );
        assert!(easy.moved >= 1000 && hard.world.money > normal.world.money);
    }
}

#[test]
fn the_last_operator_can_hold_both_branches_through_renewal() {
    // All three companies open and pay their loans. The cheaper bus
    // left the last operator with 1,128 passengers and behind Normal,
    // even though the two routes together could pay for faster trips.
    let [easy, normal, hard] = later_case(Map::Hills(3), 4, 4, 0, Trial::Approach, 139);
    for p in [&easy, &normal, &hard] {
        assert!(
            !p.fleet.is_empty() && p.world.money > 0 && p.world.money > p.at_twenty,
            "{:?} {} {}",
            p.level,
            p.world.money,
            p.at_twenty
        );
    }
    assert_eq!(hard.world.lines.len(), 2);
    assert!(hard.moved > 1_128, "{}", hard.moved);
    assert!(hard.world.money > normal.world.money.max(easy.world.money));
}

#[test]
fn easy_can_join_a_busy_two_town_market_after_the_first_operator_has_passengers() {
    // At ordinary 1960 prices and 1x, Easy used to sit out all
    // 25 years even with enough riders for two profitable fleets.
    for (turn, earlier) in [(1, AiDifficulty::Normal), (3, AiDifficulty::Hard)] {
        let [first, easy] = play_roster(
            Map::BusyPair,
            12,
            1,
            turn,
            Trial::Approach,
            12,
            [(0, earlier), (1, AiDifficulty::Easy)],
        );
        for p in [&first, &easy] {
            assert!(
                p.moved >= 900
                    && !p.fleet.is_empty()
                    && p.world.owed.is_empty()
                    && p.economy.minimum >= 0
                    && p.world.money > 0
                    && p.world.money > p.at_twenty,
                "{earlier:?} {:?} moved {} cash {} from {} low {}",
                p.level,
                p.moved,
                p.world.money,
                p.at_twenty,
                p.economy.minimum
            );
        }
        assert!(first.world.money > easy.world.money);
    }
}

#[test]
fn keep_a_fare_stream_to_pay_the_garage_after_a_rivals_departure() {
    // The first operator used to sell its only bus, then pay the
    // garage with no fares. It is still in the red at year 25.
    // Test actual receipts and recovery, not just fewer sales.
    for (seed, speed, bank) in [(13, 1, 13), (6, 4, 53), (10, 4, 57)] {
        let [easy, normal, hard] =
            play_market(Map::Districts(2), seed, speed, 0, Trial::Approach, bank);
        let w = &easy.world;
        assert!(
            easy.moved > 275
                && !easy.fleet.is_empty()
                && w.owed.is_empty()
                && w.money > easy.at_twenty
                && w.money > -2_000_000,
            "{seed} moved {} cash {} from {}",
            easy.moved,
            w.money,
            easy.at_twenty
        );
        assert!(w.lines[0].profit > w.infrastructure.unwrap().annual);
        assert!(hard.world.money > 0 && hard.world.money > hard.at_twenty);
        if normal.moved == 0 {
            assert_eq!(normal.world.loans_taken, 0);
        }
    }
}

#[test]
fn fares_from_the_last_working_bus_can_clear_the_overdraft() {
    // Same starting order and offers as the third case above.
    // Keep the entire forty years of payments, wear and dispatch.
    let [easy, normal, hard] = play_months::<480, 3>(
        Map::Districts(2),
        10,
        4,
        0,
        Trial::Approach,
        57,
        [
            (0, AiDifficulty::Easy),
            (1, AiDifficulty::Normal),
            (2, AiDifficulty::Hard),
        ],
    );
    for p in [&easy, &hard] {
        assert!(
            p.world.money > 0
                && p.world.money > p.at_twenty
                && p.world.owed.is_empty()
                && !p.fleet.is_empty()
                && p.moved > 600,
            "{:?} {} {} from {}",
            p.level,
            p.moved,
            p.world.money,
            p.at_twenty
        );
    }
    assert_eq!(easy.world.loans_taken, 1);
    assert!(easy.world.lines[0].profit > easy.world.infrastructure.unwrap().annual);
    if normal.moved == 0 {
        assert_eq!(normal.world.loans_taken, 0);
    }
}

#[test]
fn the_quieter_direction_can_keep_the_opening_service_earning() {
    // All three companies opened here. Easy used to close its
    // service and lose 3.49 million after carrying just 188 riders.
    let players = play_market(Map::Hills(3), 5, 1, 0, Trial::Approach, 144);
    for p in &players {
        assert!(
            !p.fleet.is_empty()
                && p.world.owed.is_empty()
                && p.world.money > 0
                && p.world.money > p.at_twenty,
            "{:?} {} from {}",
            p.level,
            p.world.money,
            p.at_twenty
        );
    }
    let [easy, normal, hard] = players;
    assert!(easy.moved >= 1_000);
    assert!(hard.world.money > easy.world.money.max(normal.world.money));
}

#[test]
fn operating_profit_keeps_twelve_months_of_bills_even_without_a_line() {
    let mut p = Company::new(Map::Compact, 0, AiDifficulty::Easy, 0, Instant::now(), None);
    later(&mut p.world, 0);
    let book = queues(&p.world, 0);
    p.world.money = 6_000_000;
    p.world.owed.push(AiLoan {
        terms: offer("Small", 6_000_000, 48, 4),
        remaining: 6_000_000,
        payment: 130_000,
        months_left: 48,
    });
    p.close_month(&book, 1);
    assert_eq!(p.world.money, 5_870_000);
    assert_eq!(p.operating_profit(), 0);
    p.world.depots.push(AiDepot {
        file: Text::new(ROAD_DEPOT).unwrap(),
        at: pos(0.0, 0.0),
        entrance: None,
        connected: true,
    });
    for month in 2..=13 {
        p.close_month(&book, month);
    }
    assert_eq!(p.operating_profit(), -93_000);
    assert_eq!(p.world.money, 6_000_000 - 13 * 130_000 - 93_000);
    p.close_month(&book, 14);
    assert_eq!(p.operating_profit(), -93_000);
}

#[test]
fn keep_the_only_easy_service_earning_through_two_renewals() {
    // With no rival to take any of these passengers the slower
    // replacement still lost 60,584 in year 25. Check a second
    // renewal as well as the first one.
    for months in [300, 480] {
        let order = [(0, AiDifficulty::Easy)];
        let [p] = if months == 300 {
            play_roster(Map::Hills(2), 14, 4, 0, Trial::Approach, 97, order)
        } else {
            play_months::<480, 1>(Map::Hills(2), 14, 4, 0, Trial::Approach, 97, order)
        };
        assert!(
            p.operating_profit() > 0
                && p.world.money > p.at_twenty
                && p.world.money > 0
                && p.world.owed.is_empty()
                && p.world.loans_taken == 1,
            "{months} months, cash {}, year 20 {}, operating {}",
            p.world.money,
            p.at_twenty,
            p.operating_profit()
        );
        assert_eq!(p.world.replaced.len(), if months == 300 { 1 } else { 2 });
        assert_eq!(p.fleet.len(), 1);
        assert!(2 * p.fleet.values().next().unwrap().leg <= YEAR);
        assert!(p.moved >= if months == 300 { 460 } else { 740 });
    }
}

#[test]
fn serve_the_second_load_before_the_first_bus_needs_replacing() {
    // Waiting for a spare at the first retirement used to leave
    // only 111,014 after 25 years, down from 135,342 at year 20.
    let [p] = play_roster(
        Map::Hills(2),
        18,
        4,
        0,
        Trial::Approach,
        101,
        [(0, AiDifficulty::Easy)],
    );
    assert!(
        p.world.money > p.at_twenty && p.world.money > 0 && p.operating_profit() > 0,
        "cash {}, year 20 {}, operating {}",
        p.world.money,
        p.at_twenty,
        p.operating_profit()
    );
    assert_eq!(p.world.loans_taken, 1);
    assert!(p.world.owed.is_empty());
    assert!(p.moved >= 900, "carried {}", p.moved);
    assert!(p.fleet.len() >= 2);
}

#[test]
fn keep_the_second_departure_available_for_another_town() {
    // Committing a second bus to Ely–Oak delayed the third
    // service from second 2,124 to 10,130 on the same loan.
    let order = [(0, AiDifficulty::Easy)];
    let [p] = play_months::<13, 1>(Map::Districts(3), 0, 4, 0, Trial::Approach, 47, order);
    assert_eq!(p.world.loans_taken, 1);
    assert_eq!(p.world.lines.len(), 2);
    assert!(p.world.lines.iter().all(|l| l.vehicles.len() == 1));
    let [p] = play_months::<20, 1>(Map::Districts(3), 0, 4, 0, Trial::Approach, 47, order);
    assert_eq!(p.world.loans_taken, 1);
    assert_eq!(p.world.lines.len(), 3);
    assert!(p.world.lines.iter().all(|l| !l.vehicles.is_empty()));
    let [p] = play_roster(Map::Districts(3), 0, 4, 0, Trial::Approach, 47, order);
    assert!(p.economy.minimum > -200_000);
    assert!(p.world.money > 20_000_000 && p.world.money > p.at_twenty && p.operating_profit() > 0);
    assert!(p.world.owed.is_empty() && p.moved > 2600);
}

#[test]
fn keep_a_paying_departure_when_both_rounds_exceed_a_year() {
    // At 100% load with six more waiting, downgrading the
    // bus cost 40 trips by year 25 and left a loss of 35,768
    // in the last year. It must still manage another renewal.
    let order = [(0, AiDifficulty::Easy)];
    let [p] = play_roster(Map::Valley(2), 17, 4, 0, Trial::Approach, 234, order);
    assert_eq!(p.world.replaced.len(), 1);
    assert_eq!(p.fleet.len(), 1);
    let b = p.fleet.values().next().unwrap();
    assert!(2 * b.leg > YEAR && b.seats >= 10);
    assert!(p.moved >= 440 && p.world.money > p.at_twenty && p.operating_profit() > 0);
    assert!(p.world.owed.is_empty() && p.world.money > 0 && p.world.loans_taken == 1);
    let [p] = play_months::<480, 1>(Map::Valley(2), 17, 4, 0, Trial::Approach, 234, order);
    assert!(p.world.replaced.len() >= 2 && p.moved >= 700);
    assert!(p.world.money > 0 && p.world.money > p.at_twenty && p.operating_profit() > 0);
    assert!(p.world.owed.is_empty() && p.world.loans_taken == 1);
}

#[test]
fn put_the_first_garage_at_the_junction_on_a_short_loan() {
    // An opening at the other end of the road needed two
    // garages to reach the third town. The second branch first
    // opened in year 24 and consumed five years of cash growth.
    let order = [(0, AiDifficulty::Easy)];
    for speed in [1, 4] {
        let [p] = play_roster(Map::Valley(3), 15, speed, 0, Trial::Approach, 232, order);
        assert!(p.world.money > 0 && p.world.money > p.at_twenty && p.operating_profit() > 0);
        assert_eq!(p.world.loans_taken, 1);
        assert!(p.world.owed.is_empty());
        assert_eq!(p.world.depots.len(), 1);
        assert!(
            p.world.lines.len() >= 2
                && p.world.lines.iter().all(|l| !l.vehicles.is_empty())
                && p.moved > 800
        );
    }
}

#[test]
fn send_help_on_the_first_paid_trip_when_hard_enters_last() {
    // At 1x the first Ely-Oak bus loaded ten and left at
    // least another ten waiting. With no return departure
    // yet the last entrant had 1.16 million after 25 years.
    let map = Map::Hills(3);
    let order = [
        (0, AiDifficulty::Easy),
        (1, AiDifficulty::Normal),
        (2, AiDifficulty::Hard),
    ];
    let [_, _, p] = play_months::<19, 3>(map, 19, 1, 0, Trial::Approach, 102, order);
    let branch = p
        .fleet
        .values()
        .filter(|b| matches!(b.pair, (2, 3) | (3, 2)));
    assert_eq!(branch.count(), 2);
    assert_eq!(p.world.loans_taken, 1);
    let players = play_market(map, 19, 1, 0, Trial::Approach, 102);
    for p in &players {
        assert!(
            p.world.money > 0
                && p.world.money > p.at_twenty
                && p.world.owed.is_empty()
                && p.operating_profit() > 0
                && p.moved > 1_000,
            "{:?} cash {}, operating {}, delivered {}",
            p.level,
            p.world.money,
            p.operating_profit(),
            p.moved
        );
    }
    let [easy, normal, hard] = players;
    assert!(hard.world.money > easy.world.money.max(normal.world.money));
    assert!(hard.moved >= 1_100 && hard.economy.minimum > -1_200_000);
}

#[test]
fn keep_a_second_fare_stream_when_the_only_easy_bus_has_a_rival() {
    // All three companies have to keep operating. Easy must
    // expand from its existing garage, with no second loan.
    for (seed, speed, rides) in [(12, 1, 800), (8, 4, 850)] {
        let [easy, normal, hard] =
            play_market(Map::Districts(3), seed, speed, 0, Trial::Approach, seed);
        for p in [&easy, &normal, &hard] {
            assert!(
                p.growing() && p.operating_profit() > 0,
                "{seed} {:?} cash {} profit {} riders {}",
                p.level,
                p.world.money,
                p.operating_profit(),
                p.moved
            );
        }
        assert!(hard.world.money > normal.world.money.max(easy.world.money));
        assert_eq!(easy.world.loans_taken, 1);
        assert_eq!((easy.world.depots.len(), easy.world.stations.len()), (1, 3));
        assert_eq!(
            easy.world
                .lines
                .iter()
                .filter(|l| !l.vehicles.is_empty())
                .count(),
            2
        );
        assert!(easy.moved >= rides, "{seed} {}", easy.moved);
    }
}

#[test]
fn keep_a_stronger_first_bus_when_the_shared_garage_can_cover_both_services() {
    // At 1960 prices the first eight seats can leave riders
    // to the next entrant. Both routes must still fit beside all
    // the bank payments, with no second loan or extra garage.
    for (map, seed, bank, speed, turn, rides) in [
        (Map::Hills(4), 0, 139, 1, 5, 900),
        (Map::Valley(4), 19, 236, 4, 2, 1_200),
    ] {
        let players = play_market(map, seed, speed, turn, Trial::Approach, bank);
        let easy = &players[0];
        assert!(
            easy.moved >= rides,
            "{map:?} {} {}",
            easy.moved,
            easy.world.money
        );
        for p in &players {
            assert!(
                p.growing() && p.operating_profit() > 0,
                "{map:?} {:?} cash {} profit {} riders {}",
                p.level,
                p.world.money,
                p.operating_profit(),
                p.moved
            );
        }
        assert_eq!(easy.world.loans_taken, 1);
        assert_eq!(easy.world.depots.len(), 1);
        assert_eq!(
            easy.world
                .lines
                .iter()
                .filter(|l| !l.vehicles.is_empty())
                .count(),
            2
        );
    }
}

#[test]
fn the_same_opening_pair_can_require_a_lighter_bus_on_a_shorter_loan() {
    // Same 19 million and same roads. The eight-year loan costs
    // 950,000 in interest. The seven-year one costs 1.14 million.
    // The full schedule for the express only fits on the former.
    let order = [
        (2, AiDifficulty::Hard),
        (1, AiDifficulty::Normal),
        (0, AiDifficulty::Easy),
    ];
    for (bank, months, seats) in [(139, 96, 10), (218, 84, 8)] {
        let [easy, ..] = play_months::<8, 3>(Map::Hills(4), 0, 1, 5, Trial::Approach, bank, order);
        let [loan] = &easy.world.owed[..] else {
            panic!("expected one loan for {bank}")
        };
        assert_eq!(loan.terms.amount, 19_000_000);
        assert_eq!(loan.months_left, months - 8);
        assert_eq!(easy.world.depots.len(), 1);
        assert_eq!(easy.fleet.len(), 2);
        let lead = easy.fleet.values().find(|b| b.pair == (3, 1)).unwrap();
        assert_eq!(lead.seats, seats);
        let partner = easy.fleet.values().find(|b| b.pair == (3, 4)).unwrap();
        assert_eq!(partner.seats, 10);
    }
}

#[test]
fn compare_the_opening_fee_when_every_road_has_a_competitor() {
    // Same 691 trips on Hills. Charging 1.61 million for
    // the opening loan left Hard 931,815 below zero. The smaller
    // fee of 240,000 also leaves room for a replacement.
    for (map, seed, speed, turn, bank, late, amount, rides) in [
        (Map::Hills(3), 19, 1, 4, 158, 2, 8_000_000, 690),
        (Map::Valley(3), 2, 4, 1, 175, 1, 16_000_000, 390),
    ] {
        let order = if late == 2 { [1, 0, 2] } else { [2, 0, 1] };
        let entered = play_months::<36, 3>(
            map,
            seed,
            speed,
            turn,
            Trial::Approach,
            bank,
            order.map(|n| (n, LEVELS[n])),
        );
        let [loan] = &entered[late].world.owed[..] else {
            panic!("one loan at {bank}")
        };
        assert_eq!(loan.terms.amount, amount, "{bank}");
        let players = play_market(map, seed, speed, turn, Trial::Approach, bank);
        for p in &players {
            assert!(
                p.growing() && p.operating_profit() > 0,
                "{map:?} {:?} cash {} profit {} riders {}",
                p.level,
                p.world.money,
                p.operating_profit(),
                p.moved
            );
        }
        let p = &players[late];
        assert!(p.world.loans_taken == 1 && p.moved >= rides && p.economy.minimum > -2_000_000);
    }
}

#[test]
fn survey_the_next_link_before_easy_spends_the_opening_loan() {
    // At 4x, two Easy orders take more than a month of payments.
    // On Districts and Valley the next survey came too late.
    // On Hills it had to use the far end of the line, putting
    // Easy over a million below zero before it could recover.
    for (map, seed, turn, bank, order) in [
        (Map::Districts(4), 9, 4, 56, [1, 0, 2]),
        (Map::Valley(4), 12, 1, 185, [2, 0, 1]),
        (Map::Hills(4), 9, 1, 148, [2, 0, 1]),
    ] {
        let [e, _, _] = play_months::<10, 3>(
            map,
            seed,
            4,
            turn,
            Trial::Approach,
            bank,
            order.map(|n| (n, LEVELS[n])),
        );
        for dest in [3, 4] {
            assert!(
                e.fleet
                    .values()
                    .any(|b| b.pair == (2, dest) || b.pair == (dest, 2)),
                "{map:?} no service from town 2 to {dest}"
            );
        }
        let [e, n, h] = play_market(map, seed, 4, turn, Trial::Approach, bank);
        for p in [&e, &n, &h] {
            assert!(
                p.growing() && p.operating_profit() > 0,
                "{map:?} {:?} cash {} profit {} riders {}",
                p.level,
                p.world.money,
                p.operating_profit(),
                p.moved
            );
        }
        assert_eq!(
            (
                e.world.loans_taken,
                e.world.depots.len(),
                e.world.stations.len()
            ),
            (1, 1, 3)
        );
        assert!(e.moved >= 1_100 && e.world.money >= 3_000_000);
        if matches!(map, Map::Hills(4)) {
            let w = &e.world;
            assert_eq!(w.lines.len(), 2);
            assert!(
                w.lines
                    .iter()
                    .all(|l| l.problems == 0 && !l.vehicles.is_empty())
            );
            assert!(
                w.lines[1]
                    .stops
                    .iter()
                    .any(|id| w.lines[0].stops.contains(id))
            );
            assert!(w.money > 4_500_000 && e.economy.minimum > -400_000);
            assert!(n.world.money > 9_500_000 && n.economy.minimum > -400_000);
        }
        assert!(h.world.money > e.world.money.max(n.world.money));
    }
}

#[test]
fn let_a_late_company_compare_the_fee_with_its_two_remaining_routes() {
    // All four longer corridors have been taken. On their own
    // neither of the roads to town 4 can pay for a garage.
    for (speed, turn) in [(1, 2), (1, 5), (4, 5)] {
        let players = play_market(Map::Valley(4), 11, speed, turn, Trial::Approach, 184);
        for p in &players {
            assert!(
                p.growing() && p.operating_profit() > 0,
                "{speed}x order {turn} {:?} cash {} profit {} riders {}",
                p.level,
                p.world.money,
                p.operating_profit(),
                p.moved
            );
        }
        let [e, _, _] = players;
        assert!(e.moved >= 1_000 && e.world.money >= 1_000_000);
        assert_eq!(e.world.lines.len(), 2);
        assert!(
            e.world.lines[0]
                .stops
                .iter()
                .any(|id| e.world.lines[1].stops.contains(id))
        );
        assert_eq!(
            (
                e.world.loans_taken,
                e.world.depots.len(),
                e.world.stations.len()
            ),
            (1, 1, 3)
        );
    }
}

#[test]
fn a_short_shared_opening_must_earn_both_buses_and_the_fee() {
    // Limit the public market to the two roads left in the
    // competition above. At about 225,500 a year after all
    // running costs, 3.5 years can cover both 226,386 buses
    // and 320,000 of interest, but not 400,000.
    for (months, percent, opens) in [(36, 4, true), (36, 5, false), (24, 3, false)] {
        let mut w = Map::Valley(4).world(11);
        later(&mut w, 184);
        w.offers = vec![offer("Small", 8_000_000, months, percent)];
        for t in &mut w.towns {
            let links = t
                .travel
                .iter()
                .filter(|d| matches!((t.id.0, d.to.0), (2 | 3, 4) | (4, 2 | 3)))
                .copied()
                .collect();
            t.travel = BoundedVec::new(links).unwrap();
        }
        let mut b = Brain::new(seat(), "Buses", AiDifficulty::Easy, None);
        b.set_ai_competition(true);
        b.carry_cargo(false);
        play(&mut b, &mut w, Instant::now(), Duration::from_secs(600));
        assert_eq!(
            w.loans_taken,
            if opens { 1 } else { 0 },
            "{months} months at {percent}% {:?}",
            b.take_said()
        );
        if opens {
            assert_eq!((w.lines.len(), w.depots.len(), w.stations.len()), (2, 1, 3));
        } else {
            assert!(w.lines.is_empty() && w.stations.is_empty() && w.depots.is_empty());
        }
    }
}

#[test]
fn connect_a_second_town_pair_when_one_bus_cannot_pay_the_garage() {
    // At 1x and 4x an isolated trip to Oak used to earn enough
    // for the vehicle but not enough to clear the opening costs.
    for speed in [1, 4] {
        let [e, h] = play_roster(
            Map::Hills(3),
            17,
            speed,
            3,
            Trial::Approach,
            156,
            [(1, AiDifficulty::Hard), (0, AiDifficulty::Easy)],
        );
        for p in [&e, &h] {
            assert!(
                p.growing() && p.operating_profit() > 0,
                "{speed}x {:?}, cash {}, operating {}, delivered {}",
                p.level,
                p.world.money,
                p.operating_profit(),
                p.moved
            );
        }
        assert_eq!(
            (
                e.world.loans_taken,
                e.world.depots.len(),
                e.world.stations.len()
            ),
            (1, 1, 3)
        );
        assert!(e.moved >= 1_000 && e.world.money >= 1_500_000);
        assert!(h.world.money > e.world.money && h.moved >= 1_600);
    }
}

#[test]
fn keep_room_for_a_new_town_when_hard_enters_an_active_network_last() {
    // All three companies start with nothing. Easy and Normal
    // have already opened three connections between them when
    // Hard surveys. Waiting for the first two buses to return
    // cost Hard most of a year on the link to Oak at 1x.
    for (seed, speed, bank) in [(7, 1, 90), (3, 4, 142)] {
        let map = Map::Hills(5);
        let order = [(0, LEVELS[0]), (1, LEVELS[1]), (2, LEVELS[2])];
        let [_, _, h] = if speed == 1 {
            play_months::<3, 3>(map, seed, speed, 0, Trial::Approach, bank, order)
        } else {
            play_months::<9, 3>(map, seed, speed, 0, Trial::Approach, bank, order)
        };
        assert_eq!(h.world.loans_taken, 1);
        assert_eq!(h.world.lines.len(), 3, "{speed}x");
        assert!(
            h.world
                .lines
                .iter()
                .all(|l| l.vehicles.len() == 1 && l.problems == 0)
        );
        assert_eq!(h.world.depots.len(), 1);
        assert!(
            h.fleet
                .values()
                .any(|bus| bus.pair.0 == 3 || bus.pair.1 == 3)
        );
        let result = play_market(map, seed, speed, 0, Trial::Approach, bank);
        for p in &result {
            assert!(
                p.growing() && p.operating_profit() > 0,
                "{speed}x {:?}, cash {}, operating {}, delivered {}",
                p.level,
                p.world.money,
                p.operating_profit(),
                p.moved
            );
        }
        let [e, n, h] = result;
        assert!(h.economy.minimum >= 0 && h.world.money > e.world.money.max(n.world.money));
        assert!(h.moved >= if speed == 1 { 2_900 } else { 3_700 });
    }
}

#[test]
fn count_public_connections_once_before_trying_an_early_branch() {
    // All destinations report both directions. Two competitors
    // on one road still occupy only one route.
    for (links, services, level, n) in [
        (2, 1, AiDifficulty::Hard, 2),
        (2, 2, AiDifficulty::Hard, 2),
        (3, 1, AiDifficulty::Normal, 2),
        (3, 1, AiDifficulty::Hard, 3),
    ] {
        let mut w = Map::Hills(5).world(7);
        later(&mut w, 90);
        let occupied = &[(3, 5), (1, 5), (1, 2)][..links];
        for t in &mut w.towns {
            let mut travel = t.travel.to_vec();
            for dest in &mut travel {
                let (a, b) = (t.id.0, dest.to.0);
                if occupied.contains(&(a.min(b), a.max(b))) {
                    dest.services = services;
                }
            }
            t.rivals = travel.iter().map(|d| u16::from(d.services)).sum();
            t.travel = BoundedVec::new(travel).unwrap();
        }
        let mut brain = Brain::new(seat(), "Buses", level, None);
        brain.set_ai_competition(true);
        brain.carry_cargo(false);
        play(&mut brain, &mut w, Instant::now(), Duration::from_secs(100));
        assert_eq!(
            w.lines.len(),
            n,
            "{links} links, {services} services, {level:?} {:?}",
            brain.take_said()
        );
        assert_eq!(w.loans_taken, 1);
        if n == 3 {
            assert_eq!(w.depots.len(), 1);
        }
    }
}

#[test]
fn allow_for_the_first_round_on_both_branches_before_borrowing() {
    // Same four towns. The short loan is viable at 1x. At 4x
    // another operator can take the second branch before Easy
    // finishes both orders, leaving the first one below cost.
    for turn in [2, 5] {
        for (speed, bank) in [(1, 50), (4, 50), (4, 216)] {
            let [e, n, h] = play_market(Map::scattered(4), 19, speed, turn, Trial::Approach, bank);
            let w = &e.world;
            if speed == 4 && bank == 50 {
                assert_eq!(w.loans_taken, 0);
                assert!(w.lines.is_empty() && w.stations.is_empty() && w.depots.is_empty());
                continue;
            }
            assert!(
                e.growing() && e.operating_profit() > 0,
                "{turn} {speed}x bank {bank} cash {} journeys {}",
                w.money,
                e.moved
            );
            assert!(e.moved >= 1_200 && w.money > 1_000_000 && e.economy.minimum > -1_500_000);
            assert_eq!(
                (
                    w.loans_taken,
                    w.lines.len(),
                    w.stations.len(),
                    w.depots.len()
                ),
                (1, 2, 3, 1)
            );
            assert!(
                w.lines[0]
                    .stops
                    .iter()
                    .any(|id| w.lines[1].stops.contains(id))
            );
            if speed == 1 {
                assert!(e.moved >= 1_500 && w.money > 3_000_000);
                for p in [&n, &h] {
                    assert!(p.growing() && p.operating_profit() > 0);
                }
            }
        }
    }
}

#[test]
fn keep_a_paying_connection_when_the_last_bus_comes_due() {
    // Hard used to lose 1-4 at renewal. It now also serves 1-3.
    // Check that the added route does not hide any lost branch.
    let network = |p: &Company| {
        assert_eq!(p.world.lines.len(), 4);
        for (a, b) in [(1, 4), (2, 4), (3, 4), (1, 3)] {
            let bus = p
                .fleet
                .values()
                .find(|v| v.pair == (a, b) || v.pair == (b, a))
                .expect("lost a branch");
            assert!(
                p.world.lines.iter().any(|l| l.id.0 == bus.line
                    && l.profit > 0
                    && l.problems == 0
                    && !l.vehicles.is_empty()),
                "{a}-{b}"
            );
        }
    };
    let map = Map::Hills(4);
    let order = [1, 0, 2].map(|n| (n, LEVELS[n]));
    let [_, _, p] = play_months::<300, 3>(map, 17, 4, 4, Trial::Approach, 100, order);
    assert!(
        p.growing() && p.operating_profit() > 0,
        "cash {} after {} in year 20",
        p.world.money,
        p.at_twenty
    );
    network(&p);
    assert!(p.world.money > 3_000_000 && p.moved >= 1_500);
    let [_, _, p] = play_months::<480, 3>(map, 17, 4, 4, Trial::Approach, 100, order);
    network(&p);
    assert!(p.growing() && p.operating_profit() > 0 && p.world.money > 7_000_000);
    assert!(p.moved > 2_500);
}

#[test]
fn downsize_a_large_bus_without_losing_its_paying_passengers() {
    // The old bus has 25 seats but at 36% it still carries nine.
    // The cheapest bus only has eight, and takes longer to return.
    let map = Map::Valley(4);
    let order = [0, 2, 1].map(|n| (n, LEVELS[n]));
    let seats = |p: &Company| {
        p.fleet
            .values()
            .find(|b| matches!(b.pair, (1, 2) | (2, 1)))
            .unwrap()
            .seats
    };
    let [_, _, p] = play_months::<156, 3>(map, 7, 1, 3, Trial::Approach, 224, order);
    assert_eq!(seats(&p), 25);
    let [_, _, p] = play_months::<180, 3>(map, 7, 1, 3, Trial::Approach, 224, order);
    assert_eq!(seats(&p), 10);
    let [_, _, p] = play_months::<300, 3>(map, 7, 1, 3, Trial::Approach, 224, order);
    assert!(
        p.growing() && p.operating_profit() > 0 && p.world.money > 6_000_000 && p.moved > 1_300
    );
    let [_, _, p] = play_months::<480, 3>(map, 7, 1, 3, Trial::Approach, 224, order);
    assert!(
        p.growing() && p.operating_profit() > 0 && p.world.money > 10_000_000 && p.moved > 2_000
    );
}

#[test]
fn hold_the_only_busy_bus_against_a_competitor_while_it_can_pay_for_speed() {
    // The usual replacement stretches the round but still makes
    // it back inside a year. On the earlier timetable today's
    // paying passengers would fill that entire smaller bus.
    for (map, seed, speed, turn, bank) in [
        (Map::Hills(4), 4, 1, 3, 87),
        (Map::Valley(3), 4, 4, 3, 221),
        (Map::scattered(3), 3, 1, 0, 200),
    ] {
        let order = if turn == 3 { [0, 2, 1] } else { [0, 1, 2] };
        let [e, _, h] = play_market(map, seed, speed, turn, Trial::Approach, bank);
        assert!(
            e.growing() && e.operating_profit() > 0 && e.world.money > 900_000,
            "{map:?} cash {} journeys {} profit {}",
            e.world.money,
            e.moved,
            e.operating_profit()
        );
        assert!(h.growing() && h.operating_profit() > 0 && h.world.money > e.world.money);
        let [later, _, _] = play_months::<480, 3>(
            map,
            seed,
            speed,
            turn,
            Trial::Approach,
            bank,
            order.map(|n| (n, LEVELS[n])),
        );
        assert!(
            later.world.owed.is_empty()
                && later.world.money > 2_000_000
                && later.moved > e.moved + 300
                && later.operating_profit() > 0
        );
        assert_eq!((later.world.lines.len(), later.world.loans_taken), (1, 1));
    }
}

#[test]
fn use_a_light_bus_to_connect_two_stops_when_hard_enters_last() {
    // All four towns already have our stops. A small public
    // gap can pay for an eight-seat bus on the missing link.
    // The opening forecast falls short of a full express.
    let map = Map::Scattered {
        count: 4,
        layout: 80,
        demand: 155,
    };
    for turn in [4, 0] {
        let [e, n, h] = play_market(map, 0, 4, turn, Trial::Approach, 143);
        for p in [&h, &n, &e] {
            assert!(
                p.growing() && p.operating_profit() > 0,
                "{turn} {:?} cash {} from {} operating {} moved {}, low {}",
                p.level,
                p.world.money,
                p.at_twenty,
                p.operating_profit(),
                p.moved,
                p.economy.minimum
            );
        }
        assert!(h.fleet.values().any(|b| matches!(b.pair, (1, 2) | (2, 1))));
        assert_eq!(h.world.lines.len(), 4);
        assert!(h.moved >= 1_300 && h.world.money > 3_000_000);
        if turn == 4 {
            assert!(h.economy.minimum > -500_000);
        } else {
            assert!(h.world.money > n.world.money && h.world.money > e.world.money);
        }
    }
}

#[test]
fn keep_a_second_source_of_fares_when_the_first_bus_faces_competition() {
    // When Easy starts second, its first line has competition.
    // By the time the first return journey is reported on the
    // other operator's line, too few passengers are left.
    for turn in [1, 4] {
        let [e, n, h] = play_market(Map::Valley(4), 15, 1, turn, Trial::Approach, 232);
        for p in [&e, &n, &h] {
            assert!(
                p.growing() && p.operating_profit() > 0,
                "{turn} {:?} cash {} from {} operating {} moved {}, low {}",
                p.level,
                p.world.money,
                p.at_twenty,
                p.operating_profit(),
                p.moved,
                p.economy.minimum
            );
        }
        let w = &e.world;
        assert!(e.moved >= 1_100 && w.money > 5_000_000 && e.economy.minimum > -900_000);
        assert_eq!(
            (
                w.loans_taken,
                w.depots.len(),
                w.stations.len(),
                w.lines.len()
            ),
            (1, 1, 3, 2)
        );
        assert!(
            w.lines[0]
                .stops
                .iter()
                .any(|id| w.lines[1].stops.contains(id))
        );
    }
}

#[test]
fn keep_the_three_original_lines_when_interchange_details_are_missing() {
    // All operators still see the number of public services on
    // every route. Hard cannot justify the fourth service from
    // counts alone. When the third bus wears out it has to wait
    // for receipts before deciding whether to downsize.
    let map = Map::Hills(4);
    let order = [1, 0, 2].map(|n| (n, LEVELS[n]));
    let [_, _, early] = play_months::<300, 3>(map, 17, 4, 4, Trial::CountsOnly, 100, order);
    let [_, _, p] = play_months::<480, 3>(map, 17, 4, 4, Trial::CountsOnly, 100, order);
    assert!(early.growing() && early.operating_profit() > 0);
    assert!(early.world.money > 600_000 && early.moved >= 1_100);
    assert!(p.growing() && p.operating_profit() > 0 && p.world.money > 4_000_000);
    assert_eq!(p.world.lines.len(), 3);
    for (a, b) in [(1, 4), (2, 4), (3, 4)] {
        assert!(
            p.fleet
                .values()
                .any(|v| v.pair == (a, b) || v.pair == (b, a))
        );
    }
    assert!(p.moved > 1_800);
}

#[test]
fn recheck_the_last_unserved_connection_before_borrowing() {
    // Normal starts last at 4x. While it is at the bank Hard
    // starts serving 3-4. The other unserved road, 2-4, cannot
    // pay for its own garage. These loans cost 1,520,000 and
    // 300,000 in fees even if no passenger ever boards.
    let map = Map::Scattered {
        count: 4,
        layout: 140,
        demand: 215,
    };
    for bank in [136, 66] {
        let [easy, normal, hard] = play_market(map, 4, 4, 1, Trial::Approach, bank);
        for p in [easy, hard] {
            assert!(p.growing() && p.operating_profit() > 0);
        }
        let w = &normal.world;
        assert_eq!(
            (w.loans_taken, w.money, normal.economy.minimum),
            (0, 0, 0),
            "bank {bank}"
        );
        assert!(
            w.owed.is_empty() && w.stations.is_empty() && w.depots.is_empty() && w.lines.is_empty()
        );

        // Reverse the other two players. Normal is still last,
        // but now the remaining market can support a loan.
        let players = play_market(map, 4, 4, 3, Trial::Approach, bank);
        let normal = &players[1];
        assert!(normal.world.loans_taken > 0 && normal.moved > 1_000);
        for p in &players {
            assert!(
                p.growing() && p.operating_profit() > 0,
                "bank {bank} {:?} moved {} cash {} from {} operating {}",
                p.level,
                p.moved,
                p.world.money,
                p.at_twenty,
                p.operating_profit()
            );
        }
    }
}

#[test]
fn keep_the_first_opening_when_a_second_survey_is_unnecessary() {
    // At most two destinations at any one stop, or enough
    // revenue for a second independent opening. An extra wait
    // changes who catches the first bus and who can afford the
    // next one. All three firms can still earn on these starts.
    let shifted = Map::Scattered {
        count: 4,
        layout: 140,
        demand: 215,
    };
    for (map, seed, speed, turn, bank) in [
        (Map::Districts(3), 17, 1, 0, 17),
        (Map::Districts(3), 17, 1, 0, 64),
        (shifted, 1, 4, 1, 63),
    ] {
        for p in play_market(map, seed, speed, turn, Trial::Approach, bank) {
            assert!(
                p.growing() && p.operating_profit() > 0,
                "bank {bank} {:?} moved {} cash {} from {} operating {}",
                p.level,
                p.moved,
                p.world.money,
                p.at_twenty,
                p.operating_profit()
            );
        }
    }
}

#[test]
fn keep_the_yearly_round_when_it_is_the_only_source_of_fares() {
    // All three companies start from zero. Normal never finds
    // an opening. A cheaper bus on the only Easy route leaves
    // Hard most of the passengers after the first renewal.
    let map = Map::Valley(2);
    let [easy, normal, hard] = play_market(map, 7, 1, 0, Trial::Approach, 180);
    assert_eq!(normal.world.loans_taken, 0);
    for p in [&easy, &hard] {
        assert!(
            p.growing() && p.operating_profit() > 0,
            "{:?} moved {} cash {} from {} operating {}",
            p.level,
            p.moved,
            p.world.money,
            p.at_twenty,
            p.operating_profit()
        );
        assert!(p.moved >= 600 && p.world.money > 4_000_000);
    }
    assert!(hard.world.money > easy.world.money);
    assert!(easy.economy.minimum > -1_200_000);

    let [later, _, rival] = play_months::<480, 3>(
        map,
        7,
        1,
        0,
        Trial::Approach,
        180,
        [(0, LEVELS[0]), (1, LEVELS[1]), (2, LEVELS[2])],
    );
    for p in [&later, &rival] {
        assert!(
            p.world.owed.is_empty()
                && p.operating_profit() > 0
                && p.world.money > 6_000_000
                && p.moved > 900
        );
    }
    assert!(later.world.money > easy.world.money && later.moved > 1_000);
}
