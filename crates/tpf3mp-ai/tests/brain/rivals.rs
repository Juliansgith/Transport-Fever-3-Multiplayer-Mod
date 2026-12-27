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
}

type MarketBook = BTreeMap<Pair, Queue>;

#[derive(Debug, Clone, Copy)]
enum Map {
    Compact,
    River,
}
impl Map {
    fn world(self, seed: u8) -> World {
        match self {
            Self::Compact => scenario(Market::Passenger, seed),
            Self::River => networks::river(seed),
        }
    }
}

impl Company {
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
        mind.set_ai_competition(true);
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

    fn close_month(&mut self, book: &MarketBook, month: u32) {
        let w = &mut self.world;
        self.economy.debit(w);
        // Same price inputs for all three companies. These bills are
        // paid even if a station or a depot has stopped earning.
        if let Some(i) = &mut w.infrastructure {
            i.annual = (10 * i64::try_from(w.stations.len()).unwrap()
                + 30 * i64::try_from(w.depots.len()).unwrap())
                * i64::from(i.maintenance_scale);
            w.money -= (i.annual + 11) / 12;
            self.economy.minimum = self.economy.minimum.min(w.money);
        }
        for v in &mut w.vehicles {
            v.age += 1;
            v.worn = v.age * 100 / if w.year == 1960 { 180 } else { 240 };
        }
        for station in &mut w.stations {
            station.waiting = 0;
        }
        for l in &mut w.lines {
            let Some(v) = l.vehicles.first() else {
                continue;
            };
            let bus = &self.fleet[&v.0];
            let account = self.lines.get_mut(&l.id.0).unwrap();
            let fares = std::mem::take(&mut account.receipts);
            let running: i64 = l.vehicles.iter().map(|id| self.fleet[&id.0].running).sum();
            let net = fares - (running + 11) / 12;
            account.history.push_front((
                fares,
                net,
                std::mem::take(&mut account.rides),
                std::mem::take(&mut account.seats),
            ));
            account.history.truncate(12);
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
            l.income = Some(account.history.iter().map(|m| m.0).sum());
            l.profit = account.history.iter().map(|m| m.1).sum();
            l.recent = Some(account.history.iter().take(3).map(|m| m.1).sum());
            w.money += net;
            self.economy.receipts += fares;
        }
        self.economy.minimum = self.economy.minimum.min(w.money);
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
                Action::AssignLine(order) => {
                    for &id in order.vehicles.iter() {
                        self.assign(book, seed, second, order.line.unwrap(), id);
                    }
                    changes = true;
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
fn publish(players: &mut [Company; 3], changed: usize) {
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
}

/// A 1960 price sensitivity test. Keep the same limited journeys,
/// stagnant populations and flat fares for the whole 25 years. Prices,
/// seats and speeds from the 1960 catalogue in build 40464. Uniform
/// replacement age, highway delay and facility scale are test inputs.
fn later(w: &mut World, seed: u8) {
    w.year = 1960;
    w.offers = draws(seed, [(5, 10), (15, 24), (29, 49), (39, 59)]);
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

fn queues(w: &World, seed: u8) -> MarketBook {
    let mut book = MarketBook::new();
    for t in &w.towns {
        book.insert(
            (t.id.0, t.id.0),
            Queue {
                annual: 55 + u32::from(seed) * 3,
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
    let months = 300;
    let trace = std::env::var_os("TPF3MP_AI_TRACE").is_some();
    let start = Instant::now();
    let seats = [
        [0, 1, 2],
        [2, 0, 1],
        [1, 2, 0],
        [0, 2, 1],
        [1, 0, 2],
        [2, 1, 0],
    ][turn];
    let warmup = (trial != Trial::Fixed).then(|| start + Duration::from_secs(5));
    let mut players = std::array::from_fn(|i| {
        let n = seats.iter().position(|&s| s == i).unwrap();
        let mut first = start;
        for &earlier in &seats[..n] {
            first += tpf3mp_ai::Profile::of(LEVELS[earlier]).opening_lead();
        }
        Company::new(
            map,
            seed,
            LEVELS[i],
            u32::try_from(n).unwrap(),
            first,
            warmup,
        )
    });
    if trial == Trial::Bank {
        let terms = offers(bank);
        for p in &mut players {
            p.world.offers.clone_from(&terms);
        }
    }
    if matches!(trial, Trial::Later | Trial::Approach) {
        for p in &mut players {
            later(&mut p.world, bank);
            if trial == Trial::Approach {
                p.dispatch = Some(BTreeMap::new());
            }
        }
    }
    let mut book = queues(&players[0].world, seed);
    for second in 0..(months * YEAR).div_ceil(12) {
        let now = start + Duration::from_millis(u64::from(second) * 1000 / u64::from(speed));
        for &n in &seats {
            if players[n].advance(&mut book, now, second, seed, speed) {
                publish(&mut players, n);
            }
        }
        // Rotate the tie break for departures at exactly the same time.
        for n in 0..3 {
            players[(n + usize::try_from(second).unwrap() + turn) % 3].operate(&mut book, second);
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
        let mut overdrafts = [0; 3];
        let mut nonpositive = [0; 3];
        let mut growing = [0; 3];
        let mut count = 0;
        for &offset in offsets {
            println!("{map:?} bank offset {offset}");
            for speed in [1, 4] {
                for seed in 0..20 {
                    for turn in 0..6 {
                        let group = later_case(map, seed, speed, turn, trial, offset);
                        count += 1;
                        for (i, p) in group.iter().enumerate() {
                            overdrafts[i] += usize::from(p.economy.minimum < 0);
                            nonpositive[i] += usize::from(p.world.money <= 0);
                            growing[i] +=
                                usize::from(p.world.money > p.at_twenty && p.world.money > 0);
                        }
                    }
                }
            }
        }
        println!(
            "{map:?} of {count} each, overdrafts {overdrafts:?}, nonpositive {nonpositive:?}, growing {growing:?}"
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

fn play_oak(level: AiDifficulty, speed: u16, seed: u8, world: World) {
    let start = Instant::now();
    let mut p = Company::new(
        Map::Compact,
        seed,
        level,
        0,
        start,
        Some(start + Duration::from_secs(5)),
    );
    p.world = world;
    p.world.year = 1960;
    let mut book = queues(&p.world, seed);
    for second in 0..(13 * YEAR) {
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
