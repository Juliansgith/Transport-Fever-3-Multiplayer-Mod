//! Offline sensitivity check, deliberately separate from the planner. Starts
//! the actual Brain at zero with no assets. It must found, borrow, build and
//! operate. The timetable below pays on deliveries, never on a forecast.
//! No growth, congestion simulation, rival AI or claim of game acceptance.

use super::*;
use std::collections::{BTreeMap, VecDeque};

const YEAR: u32 = 1_461;
const MONTHS: u32 = 600;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Market {
    Passenger,
    LongHaul,
    EarlyRail,
}

fn scenario(market: Market, seed: u8) -> World {
    let mut w = World::new();
    w.small_towns();
    // Two more towns, each with a street grid, on the same road network.
    for (x, y, name) in [(1_900, 2_000, "Oak"), (4_200, 2_400, "Ash")] {
        let shift = |p: Pos| Pos {
            x: p.x + x * 1000,
            y: p.y + y * 1000,
            ..p
        };
        let mut t = w.towns[0].clone();
        t.name = Text::new(name).unwrap();
        t.id = TownId(u32::try_from(w.towns.len() + 1).unwrap());
        t.pos = shift(t.pos);
        t.centres = BoundedVec::new(t.centres.iter().copied().map(shift).collect()).unwrap();
        w.towns.push(t);
        let copy: Vec<_> = w.streets[..220]
            .iter()
            .map(|s| street(shift(s.a), shift(s.b)))
            .collect();
        w.streets.extend(copy);
    }
    for a in 0..4 {
        for b in 0..4 {
            if a != b {
                let demand =
                    35 + ((u32::from(seed) * 53 + u32::try_from(17 * a + 29 * b).unwrap()) % 84);
                travel(&mut w, a, b, demand);
            }
        }
    }
    // Offers and prices are explicit inputs, identical across difficulties.
    w.offers = vec![
        offer("Small", 5_000_000, 12, 4),
        offer("Large", 6_000_000, 36, 3),
        offer("Extra", 23_000_000, 168, 10),
    ];
    if market != Market::Passenger {
        w.offers.push(offer("Medium", 13_000_000, 48, 5));
        w.industries = vec![industry(
            "Witney Sawmill",
            -1_000.0,
            -1_000.0,
            &[],
            &[(PLANKS, 243)],
        )];
        ely_needs_planks(&mut w, 0, 180 + u32::from(seed) * 6, pos(5_320.0, -280.0));
        w.track_cost = Some(100_000);
        w.rail_station_quote = Some(558_000);
        if market == Market::EarlyRail {
            w.early_rail = true;
            // A low ridge across the route. Both endpoints stay at 10 m.
            w.ground = Some(|x, _| 10.0 + (22.0 - (x - 2_500.0).abs() * 0.015).max(0.0));
        }
    }
    w.depot_cost = Some(|_| 207_000);
    w.station_cost = Some(|_| 350_000);
    w.buses = Some(vec![bus("vehicle/bus/1922.mdl", 202_667, 33_778, 12, 40)]);
    w.road_length = 0;
    w
}

#[derive(Default)]
struct Service {
    accounts: VecDeque<(i64, i64)>,
    elapsed: u32,
    next: u32,
    moved: u32,
}

#[derive(Default)]
struct Economy {
    services: BTreeMap<u32, Service>,
    wagons: BTreeMap<u32, u32>,
    minimum: i64,
    receipts: i64,
    repayments: i64,
    at_25: i64,
    at_45: i64,
    late_rail_net: i64,
    first_rail: u32,
    first: u32,
}

impl Economy {
    fn apply(&mut self, w: &mut World, now: Instant, action: Action) {
        let before = w.money;
        let price = match &action {
            Action::BuyVehicle(b) if b.consist.len() > 1 => {
                let cars = u32::try_from(b.consist.len() - 1).unwrap();
                self.wagons.insert(w.next_id + 1, cars);
                Some(if w.early_rail {
                    1_434_299 + 70_000 * i64::from(cars)
                } else {
                    1_500_000 + 100_000 * i64::from(cars)
                })
            }
            Action::BuyVehicle(b) => Some(if b.consist[0].model.as_str().contains("/truck/") {
                25_000
            } else {
                202_667
            }),
            Action::BuildConstruction(c) if c.file.as_str() == tpf3mp_ai::rail::STATION => {
                Some(558_000)
            }
            Action::BuildConstruction(c) if c.file.as_str() == tpf3mp_ai::rail::DEPOT => {
                Some(1_030_000)
            }
            Action::BuildConstruction(_) | Action::BuildTrack(_) | Action::PlaceSignals(_) => {
                Some(w.verdict(&action).cost)
            }
            Action::ReplaceVehicle(replace) => {
                if let Some(v) = w.vehicles.iter_mut().find(|v| v.id == replace.vehicle) {
                    v.age = 0;
                }
                Some(
                    if replace.consist[0].part.model.as_str().contains("/truck/") {
                        25_000
                    } else {
                        202_667
                    },
                )
            }
            Action::Loan(op) if matches!(**op, LoanOp::Repay { .. }) => {
                if let LoanOp::Repay { loan } = &**op {
                    self.repayments += w
                        .owed
                        .iter()
                        .find(|o| o.terms.id == loan.id)
                        .unwrap()
                        .remaining;
                }
                None
            }
            _ => None,
        };
        w.apply(now, action);
        if let Some(price) = price {
            w.money = before - price;
        }
        self.minimum = self.minimum.min(w.money);
    }

    fn debit(&mut self, w: &mut World) {
        for l in &mut w.owed {
            let charge = instalment(l);
            w.money -= charge;
            self.repayments += charge;
        }
        w.owed.retain(|l| l.months_left > 0);
        w.loans = u8::try_from(w.owed.len()).unwrap();
        self.minimum = self.minimum.min(w.money);
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn month(&mut self, w: &mut World, month: u32, seed: u8) {
        self.debit(w);
        for vehicle in &mut w.vehicles {
            vehicle.age += 1;
            vehicle.worn = vehicle.age * 100
                / if vehicle.model.as_str().contains("/train/") {
                    360
                } else {
                    240
                };
        }
        let towns = &w.towns;
        let place = |id: &StationId| {
            w.stations
                .iter()
                .find(|s| s.id == *id)
                .map(|s| P::of(s.pos))
                .or_else(|| {
                    w.industries
                        .iter()
                        .find(|i| i.station == Some(*id))
                        .map(|i| P::of(i.pos))
                })
                .unwrap()
        };
        let town = |p: P| {
            towns
                .iter()
                .min_by(|a, b| {
                    P::of(a.pos)
                        .flat_distance(p)
                        .total_cmp(&P::of(b.pos).flat_distance(p))
                })
                .unwrap()
        };
        for line in &mut w.lines {
            let mode = w
                .line_modes
                .iter()
                .find(|(id, _)| *id == line.id)
                .unwrap()
                .1;
            let s = self.services.entry(line.id.0).or_default();
            if line.vehicles.is_empty() {
                continue;
            }
            let n = u32::try_from(line.vehicles.len()).unwrap();
            let a = place(&line.stops[0]);
            let b = place(line.stops.last().unwrap());
            let distance = a.flat_distance(b);
            let ta = town(a);
            let tb = town(b);
            let travel = |from: &AiTown, to: &AiTown| {
                from.travel
                    .iter()
                    .find(|d| d.to == to.id)
                    .map_or(0, |t| t.people)
            };
            // Timetables and market shares vary independently of the AI's forecasts.
            // The long-haul stress case has gaps of more than a year.
            // Early rail instead approximates run 68's 693 s round and
            // 430,000 per year for a train of six. Include a separate
            // 120,750 overhead per line beyond the vehicles' catalogue costs.
            let (round, demand, seats, maintenance, unit, ways) = match mode {
                7 => {
                    let cars = line
                        .vehicles
                        .iter()
                        .map(|id| self.wagons[&id.0])
                        .sum::<u32>();
                    let (round, capacity, upkeep) = if w.early_rail {
                        (
                            700 + u32::from(seed) * 34,
                            10 * cars,
                            239_050 * n + 11_700 * cars + 120_750,
                        )
                    } else {
                        (
                            1_120 + u32::from(seed) * 88,
                            20 * cars,
                            60_000 * n + 5_000 * cars,
                        )
                    };
                    // Separate sensitivity run: pay for the two path signals
                    // and lose a quarter of a round waiting at the loop.
                    let (round, upkeep) = if w.track_per_metre.is_some() && n > 1 {
                        (round * 5 / 4, upkeep + 3_000)
                    } else {
                        (round, upkeep)
                    };
                    (round, 180 + u32::from(seed) * 6, capacity, upkeep, 3.8, 1)
                }
                4 => (
                    200 + (distance * 0.39) as u32,
                    180 + u32::from(seed) * 6,
                    12 * n,
                    6_000 * n,
                    3.8,
                    1,
                ),
                _ => {
                    let demand = if ta.id == tb.id {
                        55 + u32::from(seed) * 3
                    } else {
                        (travel(ta, tb) + travel(tb, ta)) * (24 + u32::from(seed) % 7) / 100
                    };
                    let seconds = 150 + (distance * (0.29 + 0.01 * f64::from(seed))) as u32;
                    (seconds, demand, 12 * n, 33_778 * n, 3.609, 2)
                }
            };
            let interval = (round / ways).max(1);
            if s.next == 0 {
                s.next = round / 2 + 60;
            }
            s.elapsed += month * YEAR / 12 - (month - 1) * YEAR / 12;
            let mut fares = 0;
            while s.elapsed >= s.next {
                let available = (demand * s.next / YEAR).saturating_sub(s.moved);
                let moved = available.min(seats);
                s.moved += moved;
                // Only count customers left behind after actual service.
                // A full bus alone does not mean there was a queue.
                line.waiting = available - moved;
                line.load = u8::try_from(moved * 100 / seats).unwrap();
                fares += (f64::from(moved) * distance * unit).round() as i64;
                s.next += interval;
            }
            line.round = round;
            let net = fares - i64::from(maintenance.div_ceil(12));
            s.accounts.push_front((fares, net));
            s.accounts.truncate(12);
            line.income = Some(s.accounts.iter().map(|m| m.0).sum());
            line.profit = s.accounts.iter().map(|m| m.1).sum();
            line.recent = Some(s.accounts.iter().take(3).map(|m| m.1).sum());
            w.money += net;
            self.receipts += fares;
            if mode == 7 && fares > 0 && self.first_rail == 0 {
                self.first_rail = month;
            }
            if month > 540 && mode == 7 {
                self.late_rail_net += net;
            }
            if fares > 0 && self.first == 0 {
                self.first = month;
            }
        }
        self.minimum = self.minimum.min(w.money);
        if month == 300 {
            self.at_25 = w.money;
        } else if month == 540 {
            self.at_45 = w.money;
        }
    }
}

fn simulate(market: Market, seed: u8, difficulty: AiDifficulty) -> (Economy, World) {
    play_at_speed(market, seed, difficulty, 1)
}

fn play_at_speed(
    market: Market,
    seed: u8,
    difficulty: AiDifficulty,
    speed: u16,
) -> (Economy, World) {
    run(
        scenario(market, seed),
        seed,
        difficulty,
        speed,
        Upgrade::Ordinary,
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Upgrade {
    Ordinary,
    Handover,
    StaleHandover,
    DropSignals,
}

fn run(
    mut w: World,
    seed: u8,
    difficulty: AiDifficulty,
    speed: u16,
    upgrade: Upgrade,
) -> (Economy, World) {
    let trace = std::env::var_os("TPF3MP_AI_TRACE").is_some();
    let id = PlayerId::ai_seat(&RoomId(FixedBytes([seed; 16])), 0);
    let mut brain = Brain::new(id, "Operator", difficulty, None);
    let mut economy = Economy::default();
    let start = Instant::now();
    let mut previous = brain.memo();
    for second in 0..MONTHS * YEAR / 12 {
        // The bank and timetable run in game time. The AI's hands
        // still have to wait real seconds between two actions.
        let now = start + Duration::from_millis(u64::from(second) * 1000 / u64::from(speed));
        while let Some(out) = brain.poll(now, speed * 100) {
            let next = match out {
                Out::Ask(q) => brain.answered(Ok(w.answer(&q)), now),
                a @ Out::Act(_) => Some(a),
            };
            if let Some(Out::Act(payload)) = next {
                let action = Action::from_payload(&payload).unwrap();
                let pair = matches!(action, Action::PlaceSignals(_));
                let siding = matches!(&action, Action::BuildTrack(t)
                    if !w.lines.is_empty() && t.polyline.links.len() >= 3);
                if pair {
                    assert!(w.owed.is_empty(), "upgraded while in debt");
                    assert!(
                        w.lines
                            .iter()
                            .any(|l| w.line_modes.contains(&(l.id, 7)) && l.vehicles.len() == 1),
                        "expected a working single-track line"
                    );
                }
                if pair && upgrade == Upgrade::DropSignals {
                    w.actions.push((now, action));
                    continue;
                }
                let change_driver = (siding || pair)
                    && matches!(upgrade, Upgrade::Handover | Upgrade::StaleHandover);
                economy.apply(&mut w, now, action);
                if change_driver {
                    let memo = if upgrade == Upgrade::StaleHandover {
                        // The last memo the room received, before this order.
                        previous.clone()
                    } else {
                        brain.memo()
                    };
                    brain = Brain::new(id, "Operator", difficulty, Some(&memo));
                    brain.hold(now + Duration::from_secs(5));
                }
                if upgrade == Upgrade::StaleHandover {
                    previous = brain.memo();
                }
            }
        }
        let month = (second + 1) * 12 / YEAR;
        if month > second * 12 / YEAR {
            economy.month(&mut w, month, seed);
            if trace && (month < 65 || month.is_multiple_of(60)) {
                println!(
                    "m{month} cash={} lines={} vehicles={} debt={} paid={} receipts={} min={}",
                    w.money,
                    w.lines.len(),
                    w.vehicles.len(),
                    w.owed.iter().map(|l| l.remaining).sum::<i64>(),
                    economy.repayments,
                    economy.receipts,
                    economy.minimum
                );
                for line in brain
                    .take_said()
                    .iter()
                    .filter(|l| {
                        [
                            "plans ",
                            "runs ",
                            "annual",
                            "buys ",
                            "closed ",
                            "expects",
                            "sells ",
                            "loan of",
                            "waiting",
                            "holds back",
                            "lays its track",
                            "priced its track",
                            "passing loop",
                        ]
                        .iter()
                        .any(|key| l.contains(key))
                    })
                    .take(24)
                {
                    println!("    {line}");
                }
            }
        }
    }
    (economy, w)
}

#[test]
#[ignore = "50-year offline cash-flow matrix, see docs/AI_PLAYERS.md"]
fn fifty_years_from_empty_company() {
    check_matrix(1);
}

#[test]
#[ignore = "50-year offline cash-flow matrix in faster rooms"]
fn fifty_years_at_four_times_speed() {
    check_matrix(4);
}

#[test]
#[ignore = "Distance pricing, signal costs and slower running with two trains"]
fn fast_freight_with_distance_pricing() {
    for market in [Market::LongHaul, Market::EarlyRail] {
        for seed in 0..10 {
            let mut w = scenario(market, seed);
            w.track_per_metre = Some(170.0);
            let (e, w) = run(w, seed, AiDifficulty::Easy, 4, Upgrade::Ordinary);
            assert!(
                w.actions
                    .windows(2)
                    .all(|a| a[1].0.duration_since(a[0].0) >= Duration::from_secs(20))
            );
            println!(
                "metres {market:?} {seed} first={} min={} y25={} y50={}",
                e.first_rail, e.minimum, e.at_25, w.money
            );
            assert!(
                w.owed.is_empty() && e.minimum == 0 && e.late_rail_net > 0 && w.money > e.at_45
            );
            assert!((1..=48).contains(&e.first_rail));
        }
    }
}

fn check_matrix(speed: u16) {
    for market in [Market::Passenger, Market::LongHaul, Market::EarlyRail] {
        for difficulty in [AiDifficulty::Easy, AiDifficulty::Normal, AiDifficulty::Hard] {
            let mut solvent = 0;
            let mut positive = 0;
            let mut rail = 0;
            for seed in 0..10 {
                let (e, w) = play_at_speed(market, seed, difficulty, speed);
                assert!(w.company.is_some() && w.loans_taken > 0 && e.repayments > 0);
                assert!(
                    w.owed.is_empty(),
                    "unpaid loan {market:?} {seed} {difficulty:?}"
                );
                if w.lines
                    .iter()
                    .any(|l| !l.vehicles.is_empty() && w.line_modes.contains(&(l.id, 7)))
                {
                    rail += 1;
                }
                assert!(
                    w.money > e.at_45 && (market == Market::Passenger || e.late_rail_net > 0),
                    "no profit in final five years on {market:?} {seed} {difficulty:?}"
                );
                if e.minimum >= 0 && e.receipts > 0 {
                    solvent += 1;
                }
                if e.at_25 > 0 && w.money > e.at_25 {
                    positive += 1;
                }
                if market != Market::Passenger && difficulty == AiDifficulty::Easy && speed == 4 {
                    assert!(
                        (1..=48).contains(&e.first_rail),
                        "{market:?} {seed}: month {}",
                        e.first_rail
                    );
                    println!("expansion {market:?} {seed} pairs={}", w.signal_pairs.len());
                }
                println!(
                    "sample {market:?} {difficulty:?} {seed} {} {} {} {} {} {} {} {} {}",
                    e.first,
                    e.minimum,
                    e.at_25,
                    w.money,
                    w.lines.len(),
                    w.vehicles.len(),
                    e.first_rail,
                    e.late_rail_net,
                    w.money - e.at_45
                );
            }
            if market != Market::Passenger {
                assert_eq!(rail, 10, "no working railway on {market:?} {difficulty:?}");
            }
            assert_eq!(solvent, 10, "cash deficit on {market:?} {difficulty:?}");
            assert_eq!(positive, 10, "failed to grow on {market:?} {difficulty:?}");
            println!(
                "summary {market:?} {difficulty:?} solvent={solvent}/10 growing={positive}/10 rail={rail}/10"
            );
        }
    }
}

#[test]
fn long_delivery_gaps_do_not_bankrupt_the_first_railway() {
    let (e, w) = simulate(Market::LongHaul, 6, AiDifficulty::Hard);
    assert_eq!(
        e.minimum, 0,
        "overdraft despite payments between deliveries"
    );
    assert!(e.receipts > 0 && e.at_25 > 0 && w.money > e.at_25);
    assert!(
        w.lines.iter().any(|l| w.line_modes.contains(&(l.id, 7))),
        "sold a loaded train between fares"
    );
}

#[test]
fn an_easy_passenger_company_can_make_its_last_instalment() {
    let (e, w) = simulate(Market::Passenger, 0, AiDifficulty::Easy);
    assert_eq!(e.minimum, 0);
    assert!(e.receipts > 0 && w.owed.is_empty() && w.money > e.at_25 && e.at_25 > 0);
}

#[test]
fn an_early_railway_covers_its_costs_on_the_ridge() {
    let (e, w) = simulate(Market::EarlyRail, 2, AiDifficulty::Easy);
    assert_eq!(e.minimum, 0);
    assert!(e.late_rail_net > 0 && w.owed.is_empty() && w.money > e.at_45);
    assert!(
        (1..=48).contains(&e.first_rail),
        "first freight fare in month {}, after the opening loan matured",
        e.first_rail
    );
}

#[test]
fn at_four_times_speed_open_the_railway_before_its_debt_falls_due() {
    let (e, w) = play_at_speed(Market::LongHaul, 9, AiDifficulty::Easy, 4);
    assert_eq!(e.minimum, 0, "bank charged before delivery");
    assert!(
        w.lines
            .iter()
            .any(|l| w.line_modes.contains(&(l.id, 7)) && l.vehicles.len() > 1),
        "busy single track never expanded"
    );
    assert_eq!(w.signal_pairs.len(), 1);
    assert!((1..=48).contains(&e.first_rail));
    assert!(e.late_rail_net > 0 && w.owed.is_empty() && w.money > e.at_45);
}

#[test]
fn at_four_times_speed_fund_the_last_bus_instalment() {
    let (e, w) = play_at_speed(Market::Passenger, 7, AiDifficulty::Easy, 4);
    assert_eq!(e.minimum, 0);
    assert!(e.receipts > 0 && w.owed.is_empty() && w.money > e.at_45);
}

#[test]
fn at_four_times_speed_earn_on_the_ridge_before_the_loan_matures() {
    let (e, w) = play_at_speed(Market::EarlyRail, 7, AiDifficulty::Easy, 4);
    assert!(
        (1..=48).contains(&e.first_rail),
        "first rail fare in month {}",
        e.first_rail
    );
    assert_eq!(e.minimum, 0);
    assert!(e.late_rail_net > 0 && w.owed.is_empty() && w.money > e.at_45);
}

#[test]
fn a_new_driver_confirms_the_siding_and_both_signals_without_repeating_either() {
    let (e, w) = run(
        scenario(Market::LongHaul, 9),
        9,
        AiDifficulty::Easy,
        4,
        Upgrade::Handover,
    );
    assert_eq!(e.minimum, 0);
    assert_eq!(w.signal_pairs.len(), 1);
    assert!(
        w.lines
            .iter()
            .any(|l| w.line_modes.contains(&(l.id, 7)) && l.vehicles.len() == 2)
    );
}

#[test]
fn a_driver_with_an_older_memo_does_not_repeat_a_build() {
    let (e, w) = run(
        scenario(Market::LongHaul, 9),
        9,
        AiDifficulty::Easy,
        4,
        Upgrade::StaleHandover,
    );
    assert_eq!(e.minimum, 0);
    assert_eq!(w.signal_pairs.len(), 1);
    assert!(
        w.lines
            .iter()
            .any(|l| w.line_modes.contains(&(l.id, 7)) && l.vehicles.len() == 2)
    );
    assert!(
        w.actions
            .windows(2)
            .all(|a| a[1].0.duration_since(a[0].0) >= Duration::from_secs(20))
    );
}

#[test]
fn a_missing_signal_order_never_releases_another_train() {
    let (e, w) = run(
        scenario(Market::LongHaul, 9),
        9,
        AiDifficulty::Easy,
        4,
        Upgrade::DropSignals,
    );
    assert_eq!(e.minimum, 0);
    assert_eq!(
        w.actions
            .iter()
            .filter(|(_, a)| matches!(a, Action::PlaceSignals(_)))
            .count(),
        1
    );
    assert!(
        w.lines
            .iter()
            .any(|l| w.line_modes.contains(&(l.id, 7)) && l.vehicles.len() == 1)
    );
    assert_eq!(
        w.actions
            .iter()
            .filter(|(_, a)| matches!(a, Action::BuyVehicle(b) if b.consist.len() > 1))
            .count(),
        1
    );
}
