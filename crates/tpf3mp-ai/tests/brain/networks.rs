//! Eight small towns either side of a river with one crossing. No extra
//! credit for transfers. Only direct passengers generate simulated fares.
//! Start with empty books and count connectivity independently of the AI.
use super::*;

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn road(a: Pos, b: Pos) -> Option<u32> {
    let (a, b) = (P::of(a), P::of(b));
    let bridge = P::of(pos(3_000.0, 2_500.0));
    let length = if (a.x < bridge.x) != (b.x < bridge.x) {
        a.flat_distance(bridge) + b.flat_distance(bridge)
    } else {
        a.flat_distance(b)
    };
    Some((length * 1.15).round() as u32)
}

pub(super) fn river(seed: u8) -> World {
    let mut w = scenario(Market::Passenger, seed);
    add_town(&mut w, -1_000, 2_500, "Elm");
    add_town(&mut w, 1_000, 4_700, "Birch");
    add_town(&mut w, 5_000, 5_000, "Pine");
    add_town(&mut w, 7_000, 2_000, "Yew");
    for town in &mut w.towns {
        town.travel = BoundedVec::default();
    }
    // A mix of trips across the river and on each bank. Both directions
    // vary independently. Keep the same markets for both difficulties.
    for (a, b) in [
        (0, 1),
        (0, 2),
        (0, 4),
        (0, 5),
        (1, 3),
        (1, 6),
        (1, 7),
        (2, 3),
        (2, 4),
        (2, 5),
        (2, 6),
        (3, 5),
        (3, 6),
        (3, 7),
        (4, 5),
        (5, 6),
        (6, 7),
    ] {
        for (i, j) in [(a, b), (b, a)] {
            let count = 42 + (u32::from(seed) * 47 + u32::try_from(i * 83 + j * 31).unwrap()) % 79;
            travel(&mut w, i, j, count);
        }
    }
    w.road_map = Some(road);
    w
}

#[derive(Default)]
pub(super) struct Reach {
    first_six: Option<u32>,
    first_eight: Option<u32>,
    at_three: usize,
    last: usize,
}

impl Reach {
    pub(super) fn measure(&mut self, w: &World, month: u32) {
        // Only a common station ID lets two working lines exchange riders.
        // Overlapping catchments in the same town are not a connection.
        let mut lines: Vec<_> = w
            .lines
            .iter()
            .filter(|l| {
                l.problems == 0 && !l.vehicles.is_empty() && w.line_modes.contains(&(l.id, 3))
            })
            .collect();
        let mut largest = 0;
        while let Some(first) = lines.pop() {
            let mut stops = vec![];
            let mut pending = vec![first];
            while let Some(line) = pending.pop() {
                stops.extend(line.stops.iter().copied());
                lines.retain(|other| {
                    let joined = other.stops.iter().any(|id| line.stops.contains(id));
                    if joined {
                        pending.push(*other);
                    }
                    !joined
                });
            }
            let mut towns: Vec<_> = w
                .stations
                .iter()
                .filter(|s| stops.contains(&s.id))
                .filter_map(|s| w.town_of(s.pos))
                .collect();
            towns.sort_unstable();
            towns.dedup();
            largest = largest.max(towns.len());
        }
        if largest >= 6 {
            self.first_six.get_or_insert(month);
        }
        if largest >= 8 {
            self.first_eight.get_or_insert(month);
        }
        if month == 36 {
            self.at_three = largest;
        }
        self.last = largest;
    }
}

fn play_river(seed: u8, difficulty: AiDifficulty, speed: u16) -> (Economy, World) {
    run_months(river(seed), seed, difficulty, speed, Upgrade::Ordinary, 120)
}

#[test]
#[ignore = "ten-year connected network comparison"]
fn ten_years_on_two_banks() {
    for speed in [1, 4] {
        for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
            for seed in 0..10 {
                let (e, w) = play_river(seed, difficulty, speed);
                let r = e.network;
                let debt: i64 = w.owed.iter().map(|o| o.remaining).sum();
                let moved: u32 = e.services.values().map(|s| s.moved).sum();
                println!(
                    "river {speed} {difficulty:?} {seed} {} {} {} {} {} {} {} {} {} {} {} {}",
                    r.first_six.unwrap_or(0),
                    r.first_eight.unwrap_or(0),
                    r.at_three,
                    r.last,
                    e.minimum,
                    w.money - debt,
                    moved,
                    w.lines.len(),
                    w.depots.len(),
                    w.stations.len(),
                    w.vehicles.len(),
                    e.intercity
                );
                assert!(e.minimum >= 0);
                assert!(w.money > debt);
                assert!(r.first_eight.is_some_and(|m| m <= 36));
                assert_eq!(
                    (r.at_three, r.last),
                    (8, 8),
                    "{speed}x {difficulty:?} {seed}"
                );
            }
        }
    }
}

#[test]
fn a_failed_return_path_still_leaves_time_to_open_the_next_route() {
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = scenario(Market::Passenger, 0);
        // The busiest market is one way only. Oak is still reachable.
        for t in &mut w.towns {
            t.travel = BoundedVec::default();
        }
        travel(&mut w, 0, 1, 200);
        travel(&mut w, 0, 2, 135);
        w.no_road_from = Some(w.towns[1].pos);
        let mut brain = Brain::new(seat(), "South", difficulty, None);
        let start = Instant::now();
        // Stop at the first assignment. Hard can also open a legitimate
        // local route in Ely before this minute expires.
        let mut now = start;
        while now < start + Duration::from_secs(60) && w.lines.iter().all(|l| l.vehicles.is_empty())
        {
            now = play(&mut brain, &mut w, now, Duration::from_secs(1));
        }
        let opened = w.lines.first().filter(|l| !l.vehicles.is_empty());
        assert_eq!(
            opened.map(|l| l.name.as_str()),
            Some("Didcot - Oak Bus"),
            "{difficulty:?}: {:?}",
            brain.take_said()
        );
        assert!(w.stations.iter().all(|s| w.town_of(s.pos) != Some(2)));
    }
}

#[test]
fn connect_at_working_stops_even_when_no_new_stop_fits() {
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = World::new();
        w.money = 4_000_000;
        let mut brain = Brain::new(seat(), "South", difficulty, None);
        let now = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(900));
        let local = w.lines.clone();
        assert_eq!(local.len(), 2);
        // Built-up blocks. The bus route is open, but no empty kerb
        // remains in the street survey. The existing stops still work.
        for street in &mut w.streets {
            street.objects = 1;
        }
        travel(&mut w, 0, 1, 140);
        play(&mut brain, &mut w, now, Duration::from_secs(900));
        assert!(
            w.lines.iter().any(|l| !l.vehicles.is_empty()
                && local
                    .iter()
                    .all(|old| old.stops.iter().any(|id| l.stops.contains(id)))),
            "{difficulty:?}: {:?}",
            brain.take_said()
        );
    }
}

/// Time the company answer only. Include processing a fresh observation.
/// Exclude traffic and mock construction.
#[test]
#[ignore = "timing, use the same optimized profile for both measurements"]
fn large_company_review() {
    for count in [6_u32, 20, 120] {
        let (mut w, _, _) = a_running_bus_line();
        let mut line = w.lines[0].clone();
        let mut bus = w.vehicles[0].clone();
        w.lines.clear();
        w.vehicles.clear();
        w.money = 10_000_000;
        line.load = 58;
        line.waiting = 0;
        line.profit = 600_000;
        line.income = Some(900_000);
        line.recent = Some(100_000);
        line.round = 600;
        bus.worn = 33;
        bus.age = 60;
        for i in 1..=count {
            line.id = LineId(i);
            let mut ids = Vec::new();
            for j in 0..8 {
                bus.id = VehicleId((i - 1) * 8 + j + 1);
                ids.push(bus.id);
                bus.line = Some(line.id);
                w.vehicles.push(bus.clone());
            }
            line.vehicles = BoundedVec::new(ids).unwrap();
            w.lines.push(line.clone());
        }
        let mut samples = Vec::new();
        for _ in 0..81 {
            let mut brain = Brain::new(seat(), "City", AiDifficulty::Hard, None);
            let now = Instant::now();
            let Some(Out::Ask(AiQuestion::Company)) = brain.poll(now, 100) else {
                panic!()
            };
            let reply = w.answer(&AiQuestion::Company);
            let at = Instant::now();
            assert!(brain.answered(Ok(reply), now).is_none());
            samples.push(at.elapsed().as_nanos());
        }
        samples.sort_unstable();
        println!(
            "review {} lines: median_ns={} min_ns={} max_ns={}",
            count, samples[40], samples[0], samples[80]
        );
    }
}

#[test]
fn keep_cash_instead_of_buying_beyond_the_visible_fleet() {
    let (mut w, mut brain, now) = a_running_bus_line();
    w.actions.clear();
    w.lines[0].load = 95;
    w.lines[0].waiting = 60;
    for v in &mut w.vehicles {
        v.worn = 10;
        v.age = 18;
    }
    w.vehicles.extend(
        (w.vehicles.len()..tpf3mp_bridge::ai::MAX_AI_VEHICLES).map(|i| AiVehicle {
            id: VehicleId(10_000 + u32::try_from(i).unwrap()),
            model: Text::lossy("vehicle/bus/local.mdl"),
            line: None,
            worn: 0,
            age: 1,
            idle: true,
        }),
    );
    w.money = 10_000_000;
    play(&mut brain, &mut w, now, Duration::from_secs(420));
    assert!(w.actions.is_empty(), "no space to observe another purchase");
}

fn two_garages() -> World {
    let mut w = World::new();
    w.industries = mills();
    ely_needs_planks(&mut w, 0, 60, pos(5320.0, -280.0));
    // The farm's station belongs to the industry, so it is absent
    // from the company station list. A different road network has
    // the first depot the company purchased.
    w.depots.push(AiDepot {
        file: Text::new(ROAD_DEPOT).unwrap(),
        at: pos(-9100.0, 1700.0),
        entrance: None,
        connected: true,
    });
    w
}
fn purchases(w: &World) -> Vec<Pos> {
    w.actions
        .iter()
        .filter_map(|(_, a)| match a {
            Action::BuyVehicle(b) if b.consist[0].model.as_str().contains("truck") => {
                Some(b.depot.at)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn send_every_truck_from_the_garage_that_reached_the_industry() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = two_garages();
        let mut brain = Brain::new(seat(), "South", level, None);
        let at = play(
            &mut brain,
            &mut w,
            Instant::now(),
            Duration::from_secs(1980),
        );
        let fleet = purchases(&w);
        assert_eq!(fleet.len(), 4, "{level:?}");
        assert_ne!(fleet[0], w.depots[0].at);
        assert_eq!(fleet, vec![fleet[0]; 4], "{level:?}");
        let line = outlets(&w)[0].id;
        assert!(w.stations.iter().all(|s| s.id != outlets(&w)[0].stops[0]));
        let l = w.lines.iter_mut().find(|l| l.id == line).unwrap();
        l.waiting = 90;
        l.profit = 400_000;
        l.load = 70;
        for v in &mut w.vehicles {
            v.age = 36;
            v.worn = 15;
        }
        let mut next = Brain::new(seat(), "South", level, Some(&brain.memo()));
        play(&mut next, &mut w, at, Duration::from_secs(340));
        let added = purchases(&w);
        assert!(
            added.len() > 4 && added.iter().all(|p| *p == fleet[0]),
            "{added:?}"
        );
    }
}
#[test]
fn one_refused_assignment_cannot_empty_the_bank_or_fill_the_depot() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for done in [0, 1] {
            let mut w = two_garages();
            w.refuse_after = Some((4, done));
            let mut brain = Brain::new(seat(), "South", level, None);
            let at = play(
                &mut brain,
                &mut w,
                Instant::now(),
                Duration::from_secs(2400),
            );
            let mut next = Brain::new(seat(), "South", level, Some(&brain.memo()));
            play(&mut next, &mut w, at, Duration::from_secs(900));
            assert_eq!(
                purchases(&w).len(),
                done + 1,
                "{level:?}, after {done} successes"
            );
            assert_eq!(
                w.vehicles
                    .iter()
                    .filter(|v| v.model.as_str().contains("truck"))
                    .count(),
                done
            );
            assert!(w.vehicles.iter().all(|v| v.line.is_some()));
            assert!(w.lines_with_buses(1) > 0);
        }
    }
}

#[test]
fn the_railway_does_not_repeat_a_failed_purchase_either() {
    for done in [0, 1] {
        let mut w = World::new();
        an_earning_line(&mut w);
        w.small_towns();
        w.industries = vec![industry(
            "Witney Sawmill",
            1800.0,
            900.0,
            &[],
            &[(PLANKS, 400)],
        )];
        ely_needs_planks(&mut w, 0, 300, pos(5320.0, -280.0));
        w.money = 30_000_000;
        w.refuse_after = Some((7, done));
        let mut brain = Brain::new(seat(), "South", AiDifficulty::Hard, None);
        let at = play(
            &mut brain,
            &mut w,
            Instant::now(),
            Duration::from_secs(1200),
        );
        let rail = w
            .lines
            .iter_mut()
            .find(|l| w.line_modes.contains(&(l.id, 7)))
            .unwrap();
        rail.load = 45;
        rail.waiting = 120;
        let line = rail.id;
        let at = play(&mut brain, &mut w, at, Duration::from_secs(900));
        let mut next = Brain::new(seat(), "South", AiDifficulty::Hard, Some(&brain.memo()));
        play(&mut next, &mut w, at, Duration::from_secs(900));
        let bought=w.actions.iter().filter(|(_,a)|matches!(a,Action::BuyVehicle(b) if b.depot.file.as_str().contains("/rail/"))).count();
        assert_eq!(bought, done + 1, "after {done} successes");
        assert_eq!(
            w.vehicles.iter().filter(|v| v.line == Some(line)).count(),
            done
        );
        assert!(
            w.vehicles
                .iter()
                .all(|v| !v.model.as_str().contains("train") || v.line.is_some())
        );
    }
}

fn daventry(money: i64, choices: Vec<AiModel>, scale: u32, quote: fn(Pos) -> i64) -> World {
    let mut w = World::new();
    w.money = money;
    w.industries = vec![industry("Farm", 1392.0, 0.0, &[], &[(PLANKS, 42)])];
    for t in &mut w.towns {
        t.centres = BoundedVec::default();
    }
    ely_needs_planks(&mut w, 0, 66, pos(5000.0, 0.0));
    for x in 12..17 {
        w.streets.push(street(
            pos(f64::from(x) * 100.0, 0.0),
            pos(f64::from(x + 1) * 100.0, 0.0),
        ));
    }
    w.road_map = Some(|a, b| Some(if a.x < b.x { 3935 } else { 3938 }));
    w.depot_cost = Some(|_| 582_450);
    w.station_cost = Some(quote);
    w.infrastructure = Some(AiInfrastructure {
        annual: 0,
        construction_scale: 3200,
        maintenance_scale: scale,
    });
    w.trucks = Some(choices);

    w
}

#[test]
fn the_other_crop_cannot_take_or_supply_the_vegetable_order() {
    // At Daventry grain and vegetables leave the very same station.
    // Combined shipment totals are not the split the player sees.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (grain, veg, expected) in [(0, 42, 0), (154, 0, 1)] {
            let truck = bus("vehicle/truck/large.mdl", 779_658, 129_943, 22, 70);
            let mut w = daventry(5_000_000, vec![truck], 3200, |_| 350_000);
            let mut crops = w.industries[0].outputs.to_vec();
            crops[0].shipped = Some(veg);
            let mut other = industry("Other", 0.0, 0.0, &[], &[(GRAIN, 154)]).outputs[0].clone();
            other.shipped = Some(grain);
            crops.push(other);
            w.industries[0].shipped = grain + veg;
            w.industries[0].outputs = BoundedVec::new(crops).unwrap();
            let mut brain = Brain::new(seat(), "South", d, None);
            play(&mut brain, &mut w, Instant::now(), Duration::from_secs(650));
            assert_eq!(
                w.truck_stations.len(),
                expected,
                "{d:?} {grain}/{veg}: {:?}",
                brain.take_said()
            );
        }
    }
}

#[test]
fn expand_from_real_shipments_when_the_terminal_queue_always_reads_zero() {
    // At 1080 seconds per round a 22-unit truck delivers at most 29.8
    // units a year. A second one can pay at 3.6 km for a 66-unit order.
    // The full brickworks yard alone would not meet this test.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let cases = [
            (98, 30, 184, 405_000, 0, 2),
            (98, 65, 184, 405_000, 0, 1),
            (35, 30, 184, 405_000, 0, 1),
            (98, 30, 8, 405_000, 0, 1),
            (98, 30, 184, 271_115, 0, 1),
            (98, 30, 184, 405_000, 1, 1),
        ];
        for (made, supplied, stored, income, rivals, expected) in cases {
            let truck = bus("vehicle/truck/large.mdl", 779_658, 129_943, 22, 70);
            let mut w = daventry(6_000_000, vec![truck.clone()], 3200, |_| 350_000);
            let mut brain = Brain::new(seat(), "South", d, None);
            let then = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(650));
            assert_eq!(w.vehicles.len(), 1);
            let mut crops = w.industries[0].outputs.to_vec();
            crops[0].per_year = made;
            crops[0].most = made;
            crops[0].shipped = Some(30);
            crops[0].stock = Some(stored);
            w.industries[0].outputs = BoundedVec::new(crops).unwrap();
            w.industries[0].carried = rivals;
            w.industries[0].shipped = 30;
            ely_needs_planks(&mut w, supplied, 66, pos(5000.0, 0.0));
            w.vehicles[0].age = 32;
            w.vehicles[0].worn = 20;
            w.lines[0].round = 1080;
            w.lines[0].waiting = 0;
            w.lines[0].load = 50;
            w.lines[0].income = Some(income);
            w.lines[0].profit = income - 129_943;
            w.trucks = Some(vec![
                bus("vehicle/truck/bulk.mdl", 2_400_000, 400_000, 80, 70),
                truck.clone(),
            ]);
            let again = play(&mut brain, &mut w, then, Duration::from_secs(480));
            assert_eq!(w.vehicles.len(), 1, "same month is not a new order");
            w.vehicles[0].age += 10;
            play(&mut brain, &mut w, again, Duration::from_secs(650));
            assert_eq!(
                w.vehicles.len(),
                expected,
                "{d:?} {made} {supplied} {stored} {income} {rivals}: {:?}",
                brain.take_said()
            );
            assert!(w.vehicles.iter().all(|v| v.model == truck.model));
        }
    }
}

#[test]
fn try_a_working_farm_or_buyer_when_one_supply_road_is_blocked() {
    // All roads carry trucks in both directions except the return
    // to the nearest grain farm, or the road to the first buyer.
    const FOOD: &str = "::/cargos/food/food.cargo";
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for failed_feeder in [true, false] {
            let mut w = World::new();
            w.small_towns();
            w.money = 3_900_000;
            w.industries = vec![
                industry("Mill", 300.0, 200.0, &[GRAIN], &[(FOOD, 0)]),
                industry("First", -400.0, -300.0, &[], &[(GRAIN, 120)]),
                industry("Second", -450.0, -450.0, &[], &[(GRAIN, 120)]),
            ];
            let need = |at, limit| {
                BoundedVec::new(vec![AiNeed {
                    cargo: Text::new(FOOD).unwrap(),
                    supply: 0,
                    limit,
                    at,
                }])
                .unwrap()
            };
            w.towns[1].needs = need(pos(5_320.0, -280.0), 110);
            if failed_feeder {
                w.road_map = Some(|_, to| (to != pos(-400.0, -300.0)).then_some(0));
            } else {
                w.road_map = Some(|_, to| (to != pos(5_320.0, -280.0)).then_some(0));
            }
            let mut brain = Brain::new(seat(), "South", d, None);
            let mut now = Instant::now();
            if !failed_feeder {
                // Both profiles must encounter the bad road first,
                // regardless of the order they choose among customers.
                now = play(&mut brain, &mut w, now, Duration::from_secs(450));
                assert!(outlets(&w).is_empty());
                assert!(
                    tpf3mp_ai::Memo::read(&brain.memo())
                        .unwrap()
                        .chains
                        .is_empty()
                );
                add_town(&mut w, 3_000, 0, "Other");
                w.towns[2].needs = need(pos(3_200.0, -280.0), 42);
            }
            play(&mut brain, &mut w, now, Duration::from_secs(1_850));
            let said = brain.take_said();
            let trucks = outlets(&w);
            assert!(
                said.iter()
                    .any(|s| s.contains("found no road for its chain")),
                "{d:?} {said:?}"
            );
            assert_eq!(trucks.len(), 2, "{d:?} {failed_feeder}: {said:?}");
            assert_eq!(trucks[0].stops[0], w.industries[0].station.unwrap());
            assert_eq!(
                trucks[1].stops[0],
                w.industries[if failed_feeder { 2 } else { 1 }]
                    .station
                    .unwrap()
            );
            assert_eq!(trucks[1].stops[1], w.industries[0].station.unwrap());
            assert_eq!(w.truck_stations.len(), 1);
            if !failed_feeder {
                assert!(trucks[0].name.as_str().contains("Mill"));
                assert!(said.iter().any(|s|s.contains("opened a truck line carrying food from Mill to Other")));
            }
        }
    }
}

#[test]
fn the_right_industry_must_be_in_each_stations_cargo_catchment() {
    // All four placements can see a cargo taker. Only one pair can
    // actually move goods between the two nominated works.
    for (a, b, ok) in [(1, 2, true), (3, 2, false), (1, 3, false), (2, 1, false)] {
        let mut w = World::new();
        an_earning_line(&mut w);
        w.small_towns();
        w.industries = vec![
            industry("Witney Quarry", 1_800.0, 900.0, &[], &[(GRAIN, 240)]),
            works("Ely Works", 5_320.0, -280.0, GRAIN, PLANKS, 20, 400),
        ];
        w.industries[0].stock_list = Some(1);
        w.industries[1].stock_list = Some(2);
        w.money = 30_000_000;
        w.rail_reach = Some(1);
        w.rail_catchables = [vec![a], vec![b]];
        let mut brain = Brain::new(seat(), "South", AiDifficulty::Hard, None);
        play(
            &mut brain,
            &mut w,
            Instant::now(),
            Duration::from_secs(1_200),
        );
        let said = brain.take_said();
        assert_eq!(w.track_laid > 0.0, ok, "{a} {b}: {said:?}");
        assert_eq!(
            said.iter()
                .any(|l| l.starts_with("runs a train on a rail line")),
            ok
        );
        assert_eq!(
            w.rail_stations.len(),
            if a == 1 { 2 } else { 1 },
            "{a} {b}: {said:?}"
        );
    }
}

#[test]
fn a_nearby_depot_for_another_carrier_cannot_dispatch_trucks() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let large = bus("vehicle/truck/large.mdl", 779_658, 129_943, 22, 70);
        let mut w = daventry(5_000_000, vec![large], 3200, |_| 550_000);
        let other = pos(1350.0, 0.0);
        w.depots.push(AiDepot {
            file: Text::lossy("mod::/depots/tram/suburban.con"),
            at: other,
            entrance: Some(other),
            connected: true,
        });
        let mut brain = Brain::new(seat(), "South", d, None);
        play(&mut brain, &mut w, Instant::now(), Duration::from_secs(540));
        let fleet = purchases(&w);
        assert_eq!(fleet.len(), 1, "{d:?}: {:?}", brain.take_said());
        assert_ne!(fleet[0], other, "must not mistake a tram shed for a garage");
        assert!(
            w.depots
                .iter()
                .any(|d| d.at == fleet[0] && d.file.as_str() == ROAD_DEPOT)
        );
        assert_eq!(w.money, 5_000_000 - 550_000 - 582_450 - 779_658);
    }
}

/// A farm only takes grain once its meat is carried on. Hard paid
/// for the outlet to New Romney and ran out of cash for the grain.
fn new_romney(money: i64) -> World {
    const MEAT: &str = "::/cargos/meat/meat.cargo";
    let truck = bus("vehicle/truck/large.mdl", 779_658, 129_943, 22, 70);
    let mut w = daventry(money, vec![truck], 3200, |_| 416_986);
    w.offers.clear();
    w.towns[1].needs = BoundedVec::new(vec![AiNeed {
        cargo: Text::new(MEAT).unwrap(),
        supply: 0,
        limit: 66,
        at: pos(5_000.0, 0.0),
    }])
    .unwrap();
    w.industries = vec![
        industry("Dronfield", 1392.0, 0.0, &[GRAIN], &[(MEAT, 0)]),
        industry("Daventry", -4508.0, 0.0, &[], &[(GRAIN, 33)]),
    ];
    let mut p = w.industries[0].outputs[0].clone();
    p.most = 112;
    w.industries[0].outputs = BoundedVec::new(vec![p]).unwrap();
    w.industries[0].input_room = BoundedVec::new(vec![112]).unwrap();
    for x in -47..-42 {
        w.streets.push(street(
            pos(f64::from(x) * 100.0, 0.0),
            pos(f64::from(x + 1) * 100.0, 0.0),
        ));
    }
    w.road_map = Some(|a, b| Some(if a.x < 0 || b.x < 0 { 5900 } else { 3935 }));
    w
}

fn set_delivery_time(source: &mut AiIndustry, seconds: Option<u32>) {
    let mut output = source.outputs[0].clone();
    output.delivery_seconds = seconds;
    source.outputs = BoundedVec::new(vec![output]).unwrap();
}

#[test]
fn the_same_road_can_deliver_planks_but_be_too_slow_for_vegetables() {
    // At 70 km/h the estimated round is 872 s. With time to pick
    // up the load that just missed it, one truck needs 1,308 s.
    // 42 units pay for one truck here, but cannot pay for two.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (limit, expected) in [(Some(3_356), 1), (Some(1_258), 0), (Some(0), 0), (None, 0)] {
            let truck = bus("vehicle/truck/large.mdl", 779_658, 129_943, 22, 70);
            let mut w = daventry(5_000_000, vec![truck], 3200, |_| 350_000);
            set_delivery_time(&mut w.industries[0], limit);
            let mut b = Brain::new(seat(), "South", d, None);
            play(&mut b, &mut w, Instant::now(), Duration::from_secs(650));
            assert_eq!(
                w.truck_stations.len(),
                expected,
                "{d:?} {limit:?}: {:?}",
                b.take_said()
            );
            assert_eq!(purchases(&w).len(), expected);
        }
    }
}

#[test]
fn both_legs_of_a_chain_must_meet_their_own_delivery_times_before_building() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (meat, grain, expected) in [
            (Some(1_006), Some(1_438), 2),
            (Some(100), Some(1_438), 0),
            (Some(1_006), Some(100), 0),
            (None, Some(1_438), 0),
            (Some(1_006), None, 0),
        ] {
            let mut w = new_romney(6_000_000);
            set_delivery_time(&mut w.industries[0], meat);
            set_delivery_time(&mut w.industries[1], grain);
            let mut b = Brain::new(seat(), "South", d, None);
            play(&mut b, &mut w, Instant::now(), Duration::from_secs(800));
            assert_eq!(
                w.lines.len(),
                expected,
                "{d:?} {meat:?}/{grain:?}: {:?}",
                b.take_said()
            );
            if expected == 0 {
                assert!(
                    w.truck_stations.is_empty() && w.depots.is_empty() && w.vehicles.is_empty()
                );
                assert_eq!(w.money, 6_000_000);
            } else {
                // Grain takes two trucks to fit its 1,438 s target.
                let input = w
                    .lines
                    .iter()
                    .find(|l| l.name.as_str().contains("grain"))
                    .unwrap();
                assert_eq!(input.vehicles.len(), 2);
            }
        }
    }
}

#[test]
fn no_chain_when_the_factory_cannot_accept_another_load() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = new_romney(6_000_000);
        w.industries[0].input_room = BoundedVec::new(vec![0]).unwrap();
        let mut b = Brain::new(seat(), "South", d, None);
        let at = play(&mut b, &mut w, Instant::now(), Duration::from_secs(650));
        assert!(
            w.lines.is_empty() && w.truck_stations.is_empty() && w.depots.is_empty(),
            "{d:?} {:?}",
            b.take_said()
        );
        // Capacity can open up on the next year's survey.
        w.industries[0].input_room = BoundedVec::new(vec![112]).unwrap();
        play(&mut b, &mut w, at, Duration::from_secs(800));
        assert_eq!(w.lines.len(), 2, "{d:?} {:?}", b.take_said());
    }
}

#[test]
fn a_long_detour_for_one_buyer_does_not_blacklist_the_mill() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = new_romney(6_000_000);
        set_delivery_time(&mut w.industries[0], Some(1_006));
        set_delivery_time(&mut w.industries[1], Some(1_438));
        // Two roads exist. It takes over half an hour to drive the
        // loaded leg to Ely even without any waiting at the origin.
        w.road_map = Some(|a, b| {
            Some(if a.x == 5_000_000 || b.x == 5_000_000 {
                45_000
            } else if a.x < 0 || b.x < 0 {
                5900
            } else {
                3200
            })
        });
        let mut brain = Brain::new(seat(), "South", d, None);
        let at = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(340));
        assert!(w.lines.is_empty() && w.truck_stations.is_empty() && w.depots.is_empty());
        assert!(w.freight_roads.len() >= 4, "both legs must be checked");
        let mut nearby = w.towns[1].needs[0].clone();
        nearby.at = pos(4_200.0, 0.0);
        add_town(&mut w, 4200, 0, "Other");
        w.towns[2].centres = BoundedVec::default();
        w.towns[2].needs = BoundedVec::new(vec![nearby]).unwrap();
        play(&mut brain, &mut w, at, Duration::from_secs(600));
        let said = brain.take_said();
        assert_eq!(outlets(&w).len(), 2, "{d:?} {said:?}");
        assert!(
            said.iter()
                .any(|s| s.contains("opened a truck line carrying meat from Dronfield to Other")),
            "{said:?}"
        );
    }
}

#[test]
fn reserve_the_minimum_on_time_fleet_for_the_farm() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        // The same road and budget work if the feeder can start
        // with a single truck. Two require another 779,658 up front.
        for (seconds, lines) in [(2_250, 2), (1_438, 0)] {
            let mut w = new_romney(4_150_000);
            set_delivery_time(&mut w.industries[0], Some(1_006));
            set_delivery_time(&mut w.industries[1], Some(seconds));
            let mut b = Brain::new(seat(), "South", d, None);
            play(&mut b, &mut w, Instant::now(), Duration::from_secs(800));
            assert_eq!(w.lines.len(), lines, "{d:?} {seconds} {:?}", b.take_said());
            if lines == 0 {
                assert!(w.truck_stations.is_empty() && w.depots.is_empty());
                assert_eq!(w.money, 4_150_000);
            } else {
                assert!(w.lines.iter().all(|l| !l.vehicles.is_empty()));
            }
        }
    }
}

#[test]
fn choose_a_faster_chain_truck_when_the_cheapest_misses_its_delivery_time() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = new_romney(6_000_000);
        w.trucks
            .as_mut()
            .unwrap()
            .push(bus("vehicle/truck/slow.mdl", 50_000, 8_000, 48, 20));
        set_delivery_time(&mut w.industries[0], Some(1_006));
        set_delivery_time(&mut w.industries[1], Some(1_438));
        let mut b = Brain::new(seat(), "South", d, None);
        play(&mut b, &mut w, Instant::now(), Duration::from_secs(800));
        assert_eq!(w.lines.len(), 2, "{d:?} {:?}", b.take_said());
        assert_eq!(w.vehicles.len(), 3);
        assert!(
            w.vehicles
                .iter()
                .all(|v| v.model.as_str() == "vehicle/truck/large.mdl")
        );
    }
}

#[test]
fn a_long_railway_must_be_able_to_deliver_its_cargo_before_buying_land() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = freight_start();
        set_delivery_time(&mut w.industries[0], Some(120));
        let mut b = Brain::new(seat(), "Mainline", d, None);
        play(&mut b, &mut w, Instant::now(), Duration::from_secs(900));
        assert!(
            w.rail_stations.is_empty() && w.ground_track.is_empty(),
            "{d:?} {:?}",
            b.take_said()
        );
        assert!(w.truck_stations.is_empty());
    }
}

#[test]
fn keep_the_mill_outlet_for_the_first_long_supply_run_then_review_it() {
    // RafterPine, 1962. The outlet lost 132,335 after three of its
    // own rounds. Its supplier had not yet had one round (2,503 s)
    // and had cargo aboard. Reuse an ordinary two-leg plan here.
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = new_romney(5_000_000);
        let mut b = Brain::new(seat(), "South", level, None);
        let mut now = play(&mut b, &mut w, Instant::now(), Duration::from_secs(800));
        assert_eq!(w.lines.len(), 2, "{:?}", b.take_said());
        let outlet = w
            .lines
            .iter()
            .find(|l| l.name.as_str().contains("meat"))
            .unwrap()
            .id;
        assert!(w.lines.iter().all(|l| !l.vehicles.is_empty()));
        for line in &mut w.lines {
            let first = line.id == outlet;
            line.round = if first { 831 } else { 2503 };
            line.load = if first { 1 } else { 50 };
            line.waiting = 0;
            line.income = Some(0);
            line.profit = if first { -132_335 } else { -231_390 };
            line.recent = Some(-34_500);
        }
        let count = w.vehicles.len();
        // Recreate the driver. Line ages and its saved group are enough.
        let mut b = Brain::new(seat(), "South", level, Some(&b.memo()));
        for month in [17, 22, 30, 31] {
            for v in &mut w.vehicles {
                v.age = month + if v.line == Some(outlet) { 4 } else { 0 };
                v.worn = v.age * 100 / 180 + 1;
            }
            if month >= 22 {
                let input = w.lines.iter_mut().find(|l| l.id != outlet).unwrap();
                input.income = Some(820_000);
                input.profit = 545_000;
                input.recent = Some(205_000);
            }
            now = play(&mut b, &mut w, now, Duration::from_secs(420));
            if month < 31 {
                assert_eq!(
                    w.vehicles.len(),
                    count,
                    "{level:?} month {month}: {:?}",
                    b.take_said()
                );
                assert!(w.lines.iter().any(|l| l.id == outlet));
            } else {
                // Even a paying supplier cannot keep an empty outlet
                // forever: 2503 + 1.5 * 831 = 3749.5 seconds, 31 months.
                assert!(
                    w.lines.iter().all(|l| l.id != outlet),
                    "{level:?} {:?}",
                    b.take_said()
                );
            }
        }
    }
}
#[test]
fn let_the_outlet_finish_its_first_delivery_even_if_the_supplier_is_settled() {
    // At Snodland the line showed 23% during unloading and no fare.
    // The following statement was the first one with the 215,963.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for case in ["paid", "stalled", "fault", "handover"] {
            let mut w = new_romney(5_000_000);
            let mut b = Brain::new(seat(), "South", d, None);
            let mut now = play(&mut b, &mut w, Instant::now(), Duration::from_secs(800));
            let out = w
                .lines
                .iter()
                .find(|l| l.name.as_str().contains("meat"))
                .unwrap()
                .id;
            for l in &mut w.lines {
                let outlet = l.id == out;
                l.round = if outlet { 890 } else { 2100 };
                l.waiting = 0;
                l.load = if outlet { 27 } else { 50 };
                l.income = Some(if outlet { 0 } else { 1_099_208 });
                l.profit = if outlet { -122_091 } else { 614_906 };
                l.recent = Some(if outlet { -31_803 } else { 426_192 });
            }
            for (age, load) in [(25, 27), (29, 23), (30, 0), (31, 1), (34, 0)] {
                for v in &mut w.vehicles {
                    v.age = age + if v.line == Some(out) { 2 } else { 0 };
                    v.worn = v.age * 100 / 180 + 1;
                }
                let line = w.lines.iter_mut().find(|l| l.id == out).unwrap();
                line.load = load;
                if age == 29 && case == "handover" {
                    b = Brain::new(seat(), "South", d, Some(&b.memo()));
                }
                if case == "fault" && age == 29 {
                    line.problems = 1;
                }
                if age >= 31 && matches!(case, "paid" | "handover") {
                    line.income = Some(215_963);
                    line.profit = 93_872;
                    line.recent = Some(189_922);
                }
                now = play(&mut b, &mut w, now, Duration::from_secs(420));
                let close = (case == "stalled" && age >= 34) || (case == "fault" && age >= 29);
                let alive = w
                    .lines
                    .iter()
                    .any(|l| l.id == out && !l.vehicles.is_empty());
                assert_eq!(
                    alive,
                    !close,
                    "{d:?} {case} month {age} {:?}",
                    b.take_said()
                );
                if close {
                    break;
                }
            }
        }
    }
}

#[test]
fn a_broken_or_stalled_supply_run_cannot_hide_a_losing_outlet() {
    for case in ["issue", "error", "empty", "no time", "limit"] {
        let mut w = new_romney(5_000_000);
        let mut b = Brain::new(seat(), "South", AiDifficulty::Hard, None);
        let now = play(&mut b, &mut w, Instant::now(), Duration::from_secs(800));
        assert_eq!(w.lines.len(), 2);
        let outlet = w
            .lines
            .iter()
            .find(|l| l.name.as_str().contains("meat"))
            .unwrap()
            .id;
        for l in &mut w.lines {
            let input = l.id != outlet;
            l.problems = u16::from((case == "issue" && input) || (case == "error" && !input));
            l.round = if !input {
                831
            } else {
                match case {
                    "no time" => 0,
                    "limit" => u32::MAX,
                    _ => 2503,
                }
            };
            l.load = if input && case != "empty" { 50 } else { 1 };
            l.profit = -132_335;
            l.income = Some(0);
            l.recent = Some(-35_000);
            l.waiting = 0;
        }
        for v in &mut w.vehicles {
            v.worn = 20;
            v.age = if case == "limit" {
                37
            } else if v.line == Some(outlet) {
                21
            } else {
                17
            };
        }
        play(&mut b, &mut w, now, Duration::from_secs(420));
        assert!(
            w.lines.iter().all(|l| l.id != outlet),
            "{case} {:?}",
            b.take_said()
        );
    }
}
#[test]
fn an_outlet_that_started_before_production_can_grow_from_deliveries_and_a_queue() {
    // At opening this factory made nothing, so the booked annual
    // volume was zero. Its later transfers can leave the yard empty
    // and still fill the terminal with a load for the next truck.
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (rivals, waiting, produced, supplied, case, expected) in [
            (0, 22, 98, 30, "stable", 2),
            (0, 21, 98, 30, "partial", 1),
            (1, 60, 98, 30, "shared", 1),
            (0, 60, 35, 30, "short", 1),
            (0, 60, 98, 65, "satisfied", 1),
            (0, 22, 98, 30, "gap", 1),
            (0, 22, 98, 30, "mixed", 1),
        ] {
            let mut w = new_romney(5_000_000);
            let mut b = Brain::new(seat(), "South", level, None);
            let mut now = play(&mut b, &mut w, Instant::now(), Duration::from_secs(800));
            let out = w
                .lines
                .iter()
                .find(|l| l.name.as_str().contains("meat"))
                .unwrap()
                .id;
            let size = |w: &World| w.lines.iter().find(|l| l.id == out).unwrap().vehicles.len();
            assert_eq!(size(&w), 1);
            let mut output = w.industries[0].outputs[0].clone();
            assert_eq!(output.per_year, 0);
            output.per_year = produced;
            output.stock = Some(0);
            output.shipped = Some(30);
            let mut products = vec![output];
            if case == "mixed" {
                products.push(w.industries[1].outputs[0].clone());
            }
            w.industries[0].outputs = BoundedVec::new(products).unwrap();
            w.industries[0].carried = rivals;
            w.industries[0].shipped = 30;
            let mut need = w.towns[1].needs[0].clone();
            need.supply = supplied;
            w.towns[1].needs = BoundedVec::new(vec![need]).unwrap();
            w.money = 3_000_000;
            for l in &mut w.lines {
                l.profit = 275_057;
                l.income = Some(405_000);
                l.recent = Some(90_000);
                l.round = 1080;
                l.load = 50;
                l.waiting = if l.id == out { waiting } else { 0 };
            }
            for age in [32, 36, 42] {
                for v in &mut w.vehicles {
                    v.age = age;
                    v.worn = 20;
                }
                w.lines.iter_mut().find(|l| l.id == out).unwrap().waiting =
                    if case == "gap" && age == 36 {
                        0
                    } else {
                        waiting
                    };
                now = play(&mut b, &mut w, now, Duration::from_secs(600));
                let count = if age < 42 { 1 } else { expected };
                assert_eq!(
                    size(&w),
                    count,
                    "{level:?} age {age}, {case}: {:?}",
                    b.take_said()
                );
            }
        }
    }
}
#[test]
fn keep_cash_for_the_farm_before_paying_for_the_factory_outlet() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = new_romney(2_500_000);
        let mut brain = Brain::new(seat(), "South", level, None);
        let at = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(390));
        assert!(
            w.freight_roads.len() >= 2,
            "{level:?} must check the grain route"
        );
        assert!(
            w.lines.is_empty()
                && w.truck_stations.is_empty()
                && w.depots.is_empty()
                && w.vehicles.is_empty(),
            "{level:?} paid for a chain it could not finish: {:?}",
            brain.take_said()
        );
        assert_eq!(w.money, 2_500_000);
        // Existing operations can fund it later. The first genuinely
        // affordable service needs a truck at both sources and a new
        // depot at each. A funding failure must not blacklist either.
        w.money = 5_000_000;
        play(&mut brain, &mut w, at, Duration::from_secs(800));
        assert_eq!(w.lines.len(), 2, "{level:?} {:?}", brain.take_said());
        assert_eq!(w.depots.len(), 2);
        assert!(w.lines.iter().all(|l| !l.vehicles.is_empty()));
        assert!(w.money >= 0);
    }
}

#[test]
fn the_input_needs_a_place_to_dispatch_before_the_outlet_is_built() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = new_romney(5_000_000);
        // The through route is clear. Only company-owned roads border
        // the farm, and the factory's garage would be 5.9 km away.
        for s in &mut w.streets {
            if s.a.x < -4_000_000 {
                s.owned = true;
            }
        }
        let mut brain = Brain::new(seat(), "South", level, None);
        play(&mut brain, &mut w, Instant::now(), Duration::from_secs(420));
        assert!(w.freight_roads.len() >= 2);
        assert!(
            w.truck_stations.is_empty() && w.depots.is_empty() && w.vehicles.is_empty(),
            "{level:?} {:?}",
            brain.take_said()
        );
        assert_eq!(w.money, 5_000_000);
    }
}

#[test]
fn a_good_month_can_refill_the_till_without_a_new_long_loan() {
    // At 23:06:49 in the Dronfield run Hard had 342,327 on hand,
    // a monthly surplus of 217,220 and operating bills of 181,736.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = World::new();
        w.money = 342_327;
        an_earning_line(&mut w);
        w.lines[0].income = Some(4_787_470);
        w.lines[0].profit = 2_606_638;
        w.lines[0].recent = Some(760_000);
        w.towns.clear();
        w.offers = vec![
            offer("Medium", 5_000_000, 60, 6),
            offer("Large", 39_000_000, 252, 10),
        ];
        let mut b = Brain::new(seat(), "Lakes", d, None);
        let at = play(&mut b, &mut w, Instant::now(), Duration::from_secs(145));
        assert_eq!(w.loans_taken, 0, "{d:?} {:?}", b.take_said());
        // Below the next month's expenses, keep the credit option.
        w.money = 85_489;
        play(&mut b, &mut w, at, Duration::from_secs(150));
        assert_eq!(w.loans_taken, 1, "{d:?} {:?}", b.take_said());
    }
}

#[test]
fn keep_room_for_the_supplies_in_the_fleet_report() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = new_romney(8_000_000);
        // Space to start one route, then fewer than four places left.
        // The next look cannot start the second service in that case.
        let ceiling = tpf3mp_bridge::ai::MAX_AI_VEHICLES;
        w.vehicles.extend((0..ceiling - 4).map(|i| AiVehicle {
            id: VehicleId(10_000 + u32::try_from(i).unwrap()),
            model: Text::lossy("vehicle/bus/local.mdl"),
            line: None,
            worn: 0,
            age: 1,
            idle: true,
        }));
        let mut brain = Brain::new(seat(), "South", level, None);
        let at = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(460));
        assert!(
            w.lines.is_empty() && w.depots.is_empty() && w.truck_stations.is_empty(),
            "{level:?} {:?}",
            brain.take_said()
        );
        w.vehicles.truncate(ceiling - 8);
        play(&mut brain, &mut w, at, Duration::from_secs(800));
        assert_eq!(w.lines.len(), 2, "{level:?} {:?}", brain.take_said());
        assert!(w.lines.iter().all(|l| !l.vehicles.is_empty()) && w.vehicles.len() <= ceiling);
    }
}

#[test]
fn try_the_next_street_when_the_first_input_depot_is_too_dear() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = new_romney(5_000_000);
        // Both sides of the nearest usable segment need earthworks.
        // On the east side of the farm the same depot is affordable.
        w.depot_cost = Some(|p| if p.x < -4_600_000 { 3_200_000 } else { 582_450 });
        let mut brain = Brain::new(seat(), "South", level, None);
        play(&mut brain, &mut w, Instant::now(), Duration::from_secs(800));
        assert!(w.depot_quotes.iter().any(|(_, cost)| *cost == 3_200_000));
        assert_eq!(w.lines.len(), 2, "{level:?} {:?}", brain.take_said());
        assert_eq!(w.depots.len(), 2);
        assert!(w.depots.iter().all(|d| d.at.x >= -4_600_000));
        assert!(w.lines.iter().all(|l| !l.vehicles.is_empty()) && w.money >= 0);
    }
}

#[test]
fn finish_the_farm_supply_before_adding_an_optional_bus() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = new_romney(8_000_000);
        an_earning_line(&mut w);
        w.line_modes.push((LineId(9000), 3));
        w.depots.push(AiDepot {
            at: pos(40_100.0, 40_000.0),
            entrance: Some(pos(40_050.0, 40_000.0)),
            file: Text::new(ROAD_DEPOT).unwrap(),
            connected: true,
        });
        w.vehicles[0].age = 30;
        let mut brain = Brain::new(seat(), "South", level, None);
        let mut at = Instant::now();
        let mut served = false;
        for _ in 0..8000 {
            at = play(&mut brain, &mut w, at, STEP);
            if w.lines.len() == 2 && !w.lines[1].vehicles.is_empty() {
                w.lines[0].load = 99;
                w.lines[0].waiting = 61;
            }
            if w.lines.len() >= 3 && !w.lines[2].vehicles.is_empty() {
                served = true;
                break;
            }
            assert_eq!(
                w.lines[0].vehicles.len(),
                1,
                "{level:?} bus before grain: {:?}",
                brain.take_said()
            );
        }
        assert!(served, "{level:?} {:?}", brain.take_said());
        play(&mut brain, &mut w, at, Duration::from_secs(500));
        assert!(
            w.lines[0].vehicles.len() > 1,
            "{level:?} must still serve the bus queue: {:?}",
            brain.take_said()
        );
    }
}

#[test]
fn the_input_depot_quote_counts_against_the_budget_for_the_outlet() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = new_romney(5_000_000);
        // Flat terrain at the outlet, costly works at the farm.
        w.depot_cost = Some(|p| if p.x < -4_000_000 { 3_200_000 } else { 582_450 });
        let mut brain = Brain::new(seat(), "South", level, None);
        play(&mut brain, &mut w, Instant::now(), Duration::from_secs(420));
        assert!(w.depot_quotes.iter().any(|(_, cost)| *cost == 3_200_000));
        assert!(
            w.truck_stations.is_empty() && w.depots.is_empty() && w.vehicles.is_empty(),
            "{level:?} {:?}",
            brain.take_said()
        );
        assert_eq!(w.money, 5_000_000);
    }
}

#[test]
fn no_outlet_for_a_factory_when_no_truck_can_bring_its_grain() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = new_romney(5_000_000);
        let mut brain = Brain::new(seat(), "South", level, None);
        let start = Instant::now();
        let mut now = start;
        let mut grain = 0;
        while now < start + Duration::from_secs(450) {
            while let Some(out) = brain.poll(now, 100) {
                let next = match out {
                    Out::Ask(q) => {
                        let answer = if matches!(&q,AiQuestion::Models{mode,cargo:Some(cargo)} if mode.as_str()=="TRUCK" && cargo.as_str()==GRAIN)
                        {
                            grain += 1;
                            AiAnswer::Models(BoundedVec::default())
                        } else {
                            w.answer(&q)
                        };
                        brain.answered(Ok(answer), now)
                    }
                    act => Some(act),
                };
                if let Some(Out::Act(p)) = next {
                    w.apply(now, Action::from_payload(&p).unwrap());
                }
            }
            now += STEP;
        }
        assert!(grain > 0, "{level:?} must check actual grain models");
        assert!(
            w.lines.is_empty() && w.truck_stations.is_empty() && w.depots.is_empty(),
            "{level:?} {:?}",
            brain.take_said()
        );
        assert_eq!(w.money, 5_000_000);
    }
}

#[test]
fn a_starved_farm_cannot_fill_a_train_beyond_the_towns_order_or_its_output() {
    // At Highworth even unlimited grain cannot sell a trainload to a
    // town short of only 54 units, 2,048 m away. Even an empty station
    // then costs the operator 130,080 a year.
    const MEAT: &str = "::/cargos/meat/meat.cargo";
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (maximum, limit, supply) in [(112, 80, 26), (50, 500, 0)] {
            let mut w = World::new();
            an_earning_line(&mut w);
            w.small_towns();
            w.money = 50_000_000;
            w.industries = vec![
                industry(
                    "Highworth Livestock Farm",
                    3_272.0,
                    -280.0,
                    &[GRAIN],
                    &[(MEAT, maximum)],
                ),
                industry("Crop Farm", 3_972.0, -280.0, &[], &[(GRAIN, 120)]),
            ];
            w.streets
                .push(street(pos(3_212.0, -180.0), pos(3_332.0, -180.0)));
            let mut output = w.industries[0].outputs[0].clone();
            output.per_year = 0;
            w.industries[0].outputs = BoundedVec::new(vec![output]).unwrap();
            w.towns[1].needs = BoundedVec::new(vec![AiNeed {
                cargo: Text::new(MEAT).unwrap(),
                supply,
                limit,
                at: pos(5_320.0, -280.0),
            }])
            .unwrap();
            let mut brain = Brain::new(seat(), "South", d, None);
            play(
                &mut brain,
                &mut w,
                Instant::now(),
                Duration::from_secs(2_400),
            );
            let said = brain.take_said();
            assert!(
                said.iter()
                    .any(|s| s.contains("plans a chain of 2 lines bringing meat")),
                "{said:?}"
            );
            assert!(
                !said
                    .iter()
                    .any(|s| s.contains("plans a rail line carrying meat")),
                "{said:?}"
            );
            assert_eq!(
                w.line_modes.iter().filter(|(_, mode)| *mode == 4).count(),
                2,
                "{said:?}"
            );
        }
    }
}

#[test]
fn a_shortfall_is_not_a_blocked_freight_terminal() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (money, station) in [
            (400_000, 550_000),
            (1_100_000, 550_000),
            (1_100_000, 1_150_000),
        ] {
            let large = bus("vehicle/truck/large.mdl", 779_658, 129_943, 22, 70);
            let mut w = daventry(
                money,
                vec![large],
                3200,
                if station == 550_000 {
                    |_| 550_000
                } else {
                    |_| 1_150_000
                },
            );
            let mut brain = Brain::new(seat(), "South", d, None);
            let start = Instant::now();
            let at = play(&mut brain, &mut w, start, Duration::from_secs(180));
            assert!(w.vehicles.is_empty() && w.truck_stations.is_empty() && w.depots.is_empty());
            assert!(
                !w.freight_roads.is_empty(),
                "{d:?} attempted the known road"
            );
            if money == 400_000 {
                assert!(
                    w.station_quotes.is_empty() && w.depot_quotes.is_empty(),
                    "{d:?} cannot even buy a vehicle, asked for {} terminal and {} depot prices",
                    w.station_quotes.len(),
                    w.depot_quotes.len()
                );
            } else {
                // In the 1960 game Hard asked the engine to price six
                // garages after the terminal and one truck already cost
                // more than it had in cash, even with a free garage.
                assert!(
                    !w.station_quotes.is_empty(),
                    "{d:?} needs the terminal price"
                );
                assert!(
                    w.depot_quotes.is_empty(),
                    "{d:?} priced {} unnecessary depots",
                    w.depot_quotes.len()
                );
            }
            // An existing line's receipts now finance the project. Come
            // back after a quarter, before the 900 s placement cooldown.
            w.money = 4_000_000;
            play(&mut brain, &mut w, at, Duration::from_secs(580));
            assert_eq!(
                w.vehicles.len(),
                1,
                "{d:?} at {money}: {:?}",
                brain.take_said()
            );
            assert!(w.vehicles[0].line.is_some());
            assert_eq!(w.money, 4_000_000 - station - 582_450 - 779_658);
        }
    }
}

#[test]
fn size_the_first_trucks_to_the_farms_output_and_the_cost_of_its_terminal() {
    // Daventry to Kendal on build 40464. The farm produces 42 units a
    // year. A second large truck would carry only about five of them.
    let large = bus("vehicle/truck/large.mdl", 779_658, 129_943, 22, 70);
    let medium = bus("vehicle/truck/medium.mdl", 479_022, 79_837, 15, 60);
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let trial = |money,
                     choices: Vec<AiModel>,
                     scale,
                     quote: fn(Pos) -> i64,
                     later: Option<Vec<AiModel>>| {
            let mut w = daventry(money, choices, scale, quote);
            let mut brain = Brain::new(seat(), "South", difficulty, None);
            let then = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(255));
            if let Some(new) = later {
                assert_eq!(w.vehicles.len(), 1, "before a scheduled second truck");
                w.trucks = Some(new);
            }
            play(&mut brain, &mut w, then, Duration::from_secs(845));
            (w, brain.take_said())
        };
        let run = |cash, models, scale, quote| trial(cash, models, scale, quote, None);
        let (one, why) = run(5_000_000, vec![large.clone()], 3200, |_| 350_000);
        assert_eq!(one.truck_stations.len(), 1, "{difficulty:?}: {why:?}");
        assert_eq!(one.vehicles.len(), 1, "{why:?}");
        assert_eq!(one.vehicles[0].model, large.model);
        assert!(one.vehicles[0].line.is_some());
        // Two medium trucks can deliver the whole crop at a better
        // return. Both purchases must honour the model priced before
        // construction, including the later scheduled departure.
        let (two, why) = run(5_000_000, vec![medium.clone(), large.clone()], 3200, |_| {
            350_000
        });
        assert_eq!(two.vehicles.len(), 2, "{difficulty:?}: {why:?}");
        assert!(
            two.vehicles
                .iter()
                .all(|v| v.model == medium.model && v.line.is_some())
        );
        // A modded high-capacity vehicle can win a general comparison
        // per tonne-kilometre and still be too costly for this small farm.
        let bulk = bus("vehicle/truck/bulk.mdl", 2_400_000, 400_000, 80, 70);
        let (small, why) = run(5_000_000, vec![medium.clone(), bulk], 3200, |_| 350_000);
        assert_eq!(small.vehicles.len(), 2, "{difficulty:?}: {why:?}");
        assert!(small.vehicles.iter().all(|v| v.model == medium.model));
        // A 550k terminal still makes either fleet a paying one, but
        // changes what fits the cash allowance after both quotations.
        // Leave about 2m to spend at either difficulty.
        let cash = if difficulty == AiDifficulty::Hard {
            2_100_000
        } else {
            2_350_000
        };
        let (one, why) = run(cash, vec![medium.clone(), large.clone()], 3200, |_| 550_000);
        assert_eq!(one.vehicles.len(), 1, "{difficulty:?}: {why:?}");
        assert_eq!(one.vehicles[0].model, large.model);
        assert!(one.vehicles[0].line.is_some());
        assert_eq!(one.money, cash - 550_000 - 582_450 - large.price);
        // A scheduled departure was priced as a medium truck. If
        // that model goes out of production, a large truck does not
        // fit the order. The first truck should remain in service.
        for next in [
            large.clone(),
            AiModel {
                price: medium.price * 3,
                ..medium.clone()
            },
            AiModel {
                running: medium.running * 6,
                ..medium.clone()
            },
        ] {
            let (w, why) = trial(
                5_000_000,
                vec![medium.clone(), large.clone()],
                3200,
                |_| 350_000,
                Some(vec![next]),
            );
            assert_eq!(w.vehicles.len(), 1, "{difficulty:?}: {why:?}");
            assert!(w.vehicles[0].line.is_some());
            assert_eq!(w.money, 5_000_000 - 350_000 - 582_450 - medium.price);
        }
        let replacement = bus("vehicle/truck/new.mdl", 440_000, 75_000, 16, 65);
        let (w, why) = trial(
            5_000_000,
            vec![medium.clone(), large.clone()],
            3200,
            |_| 350_000,
            Some(vec![large.clone(), replacement.clone()]),
        );
        assert_eq!(w.vehicles.len(), 2, "{difficulty:?}: {why:?}");
        assert_eq!(w.vehicles[1].model, replacement.model);
        assert_eq!(
            w.money,
            5_000_000 - 350_000 - 582_450 - medium.price - replacement.price
        );
        for (blocked, why) in [
            run(5_000_000, vec![large.clone()], 4500, |_| 350_000),
            run(5_000_000, vec![large.clone()], 3200, |_| 1_800_000),
        ] {
            assert!(
                blocked.truck_stations.is_empty() && blocked.depots.is_empty(),
                "{difficulty:?}: {why:?}"
            );
        }
    }
}

#[test]
fn a_blocked_buyer_does_not_strand_the_whole_sawmill() {
    for difficulty in [AiDifficulty::Hard, AiDifficulty::Normal] {
        #[derive(Debug)]
        enum Problem {
            Outbound,
            Return,
            Price,
            Detour,
        }
        for issue in [
            Problem::Outbound,
            Problem::Return,
            Problem::Price,
            Problem::Detour,
        ] {
            let mut w = World::new();
            w.money = 4_000_000;
            w.industries = vec![industry(
                "Witney Sawmill",
                2_000.0,
                -200.0,
                &[],
                &[(PLANKS, 120)],
            )];
            // There are depot sites by the mill too.
            for x in 18..22 {
                w.streets.push(street(
                    pos(f64::from(x) * 100.0, -200.0),
                    pos(f64::from(x + 1) * 100.0, -200.0),
                ));
            }
            for t in &mut w.towns {
                t.needs = BoundedVec::new(vec![AiNeed {
                    cargo: Text::new(PLANKS).unwrap(),
                    supply: 0,
                    limit: 60,
                    at: t.centres[0],
                }])
                .unwrap();
            }
            match issue {
                Problem::Return => w.road_map = Some(|from, _| (from.x < 4_000_000).then_some(0)),
                Problem::Outbound => w.road_map = Some(|_, to| (to.x < 4_000_000).then_some(0)),
                Problem::Price => {
                    w.station_cost = Some(|p| if p.x > 4_000_000 { 2_200_000 } else { 320_000 })
                }
                // The longer link remains viable but its detour eats
                // enough of the fare advantage to favour the other.
                Problem::Detour => {
                    w.road_map =
                        Some(|a, b| Some(if a.x.max(b.x) > 4_000_000 { 5800 } else { 2100 }))
                }
            }
            let mut brain = Brain::new(seat(), "South", difficulty, None);
            play(&mut brain, &mut w, Instant::now(), Duration::from_secs(850));
            let sites: Vec<_> = w
                .stations
                .iter()
                .filter(|s| w.truck_stations.contains(&s.id))
                .map(|s| w.town_of(s.pos))
                .collect();
            assert_eq!(
                sites,
                [Some(1)],
                "{difficulty:?} {issue:?}: {:?}",
                brain.take_said()
            );
            assert!(
                w.lines
                    .iter()
                    .any(|l| w.line_modes.contains(&(l.id, 4)) && !l.vehicles.is_empty())
            );
        }
    }
}

#[test]
fn prefer_a_paying_extension_only_when_the_interchange_can_take_it() {
    for busy in [false, true] {
        for difficulty in [AiDifficulty::Hard, AiDifficulty::Normal] {
            let mut w = scenario(Market::Passenger, 0);
            for t in &mut w.towns {
                t.travel = BoundedVec::default();
            }
            travel(&mut w, 0, 1, 160);
            let mut brain = Brain::new(seat(), "South", difficulty, None);
            let mut now = Instant::now();
            let start = now;
            while now < start + Duration::from_secs(90)
                && w.lines.iter().all(|l| l.vehicles.is_empty())
            {
                now = play(&mut brain, &mut w, now, Duration::from_secs(1));
            }
            assert_eq!(w.lines.len(), 1);
            // An independent Oak-Ash service has a slightly better direct
            // return. Didcot-Oak can extend the existing route to Ely.
            travel(&mut w, 0, 2, 120);
            travel(&mut w, 2, 3, 270);
            if busy {
                for s in &mut w.stations {
                    s.waiting = 40;
                }
            }
            play(&mut brain, &mut w, now, Duration::from_secs(500));
            let joined = w.lines[1]
                .stops
                .iter()
                .any(|id| w.lines[0].stops.contains(id));
            assert_eq!(
                w.lines[1].name.as_str(),
                if busy {
                    "Oak - Ash Bus"
                } else {
                    "Didcot - Oak Bus"
                },
                "{difficulty:?} busy={busy}: {:?}",
                brain.take_said()
            );
            assert_eq!(joined, !busy);
        }
    }
}

#[test]
fn revisit_profitable_roads_as_fares_arrive_during_the_loan() {
    // At 4x a 900 real second road closure costs nearly 30 months.
    // These surveys used to exhaust the shortlist when low on cash and
    // ignore viable connections even after collecting enough fares.
    for (difficulty, seed) in [
        (AiDifficulty::Hard, 3),
        (AiDifficulty::Normal, 6),
        (AiDifficulty::Normal, 8),
        (AiDifficulty::Normal, 9),
    ] {
        let (e, w) = run_months(river(seed), seed, difficulty, 4, Upgrade::Ordinary, 36);
        assert!(e.minimum >= 0 && w.owed.is_empty());
        assert_eq!(e.network.at_three, 8, "{difficulty:?}");
    }
}

#[test]
fn connect_a_later_railway_to_established_local_services_once() {
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = World::new();
        w.built_up();
        w.small_towns();
        w.money = 4_000_000;
        let mut brain = Brain::new(seat(), "South", difficulty, None);
        let now = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(900));
        let local = w.lines.clone();
        assert_eq!(local.len(), 2);
        // Both towns grow enough to support a railway. Local buses have
        // run for years already. Assess mechanics with capital in hand.
        for t in &mut w.towns {
            t.buildings = 300;
        }
        an_earning_line(&mut w);
        w.money = 40_000_000;
        let now = play(&mut brain, &mut w, now, Duration::from_secs(2400));
        let said = brain.take_said();
        assert_eq!(w.passenger_stations, 2, "{difficulty:?}: {said:?}");
        let at = |id: &StationId| P::of(w.stations.iter().find(|s| s.id == *id).unwrap().pos);
        let calls = |l: &AiLine, id: &StationId| {
            l.stops
                .iter()
                .any(|s| at(s).flat_distance(at(id)) <= tpf3mp_ai::rail::WALK)
        };
        assert!(
            w.rail_stations
                .iter()
                .any(|id| local.iter().all(|l| !calls(l, id)))
        );
        for station in &w.rail_stations {
            let links: Vec<_> = w
                .lines
                .iter()
                .filter(|l| {
                    w.line_modes.contains(&(l.id, 3))
                        && !l.vehicles.is_empty()
                        && calls(l, station)
                        && local
                            .iter()
                            .any(|old| old.stops.iter().any(|id| l.stops.contains(id)))
                })
                .collect();
            assert_eq!(links.len(), 1, "{difficulty:?}: {station:?} {said:?}");
        }
        let count = w.lines.len();
        let mut next = Brain::new(seat(), "South", difficulty, Some(&brain.memo()));
        play(&mut next, &mut w, now, Duration::from_secs(900));
        assert_eq!(w.lines.len(), count, "a new driver repeated a feeder");
    }
}

#[test]
fn look_beyond_the_first_twelve_towns_for_measured_rail_demand() {
    for (difficulty, large) in [(AiDifficulty::Normal, 14_u32), (AiDifficulty::Hard, 26)] {
        let mut w = World::new();
        w.built_up();
        // The game lists the largest towns first. They have no reported
        // travel and are remote from the two towns that do.
        for n in 0..large {
            let mut t = w.towns[0].clone();
            t.buildings = 350;
            t.id = TownId(3 + n);
            t.name = Text::new(format!("Hill {n}")).unwrap();
            t.pos = pos(0.0, 12_000.0 + f64::from(n) * 1_000.0);
            t.centres = BoundedVec::new(vec![t.pos]).unwrap();
            w.towns.push(t);
        }
        travel(&mut w, 0, 1, 210);
        travel(&mut w, 1, 0, 240);
        w.towns.rotate_left(2);
        w.money = 40_000_000;
        let mut brain = Brain::new(seat(), "South", difficulty, None);
        play(
            &mut brain,
            &mut w,
            Instant::now(),
            Duration::from_secs(1800),
        );
        assert_eq!(
            w.passenger_stations,
            2,
            "{difficulty:?}: {:?}",
            brain.take_said()
        );
        assert!(
            !w.lines
                .iter()
                .any(|l| w.line_modes.contains(&(l.id, 3)) && l.name.as_str().contains(" - ")),
            "no duplicate intercity bus before the train"
        );
        assert!(
            w.lines
                .iter()
                .any(|l| w.line_modes.contains(&(l.id, 7)) && !l.vehicles.is_empty())
        );
    }
}

/// Two buyers share one mill. A rolling twelve-month ledger caps
/// deliveries at both public production and each town's demand. The
/// planner only sees what has actually been delivered.
pub(super) struct Sales {
    capacity: u32,
    deliveries: VecDeque<(u32, TownId, u32)>,
    pub total: u32,
}

impl Sales {
    pub(super) fn for_map(w: &World) -> Option<Self> {
        let [mill] = w.industries.as_slice() else {
            return None;
        };
        (w.towns.iter().filter(|t| !t.needs.is_empty()).count() == 2).then(|| Self {
            capacity: mill.outputs[0].per_year,
            deliveries: VecDeque::new(),
            total: 0,
        })
    }

    pub(super) fn expire(&mut self, month: u32) {
        while self
            .deliveries
            .front()
            .is_some_and(|(m, _, _)| m + 12 <= month)
        {
            self.deliveries.pop_front();
        }
    }

    fn volume(&self, buyer: Option<TownId>) -> u32 {
        self.deliveries
            .iter()
            .filter(|(_, id, _)| buyer.is_none_or(|b| *id == b))
            .map(|(_, _, n)| *n)
            .sum()
    }

    pub(super) fn deliver(&mut self, month: u32, town: &AiTown, units: u32) -> u32 {
        let received = units
            .min(self.capacity - self.volume(None))
            .min(town.needs[0].limit - self.volume(Some(town.id)));
        if received > 0 {
            self.total += received;
            self.deliveries.push_back((month, town.id, received));
        }
        received
    }

    pub(super) fn publish(&self, w: &mut World) {
        w.industries[0].shipped = self.volume(None);
        for t in &mut w.towns {
            if let Some(need) = t.needs.first() {
                let mut n = need.clone();
                n.supply = self.volume(Some(t.id));
                t.needs = BoundedVec::new(vec![n]).unwrap();
            }
        }
    }
}

/// Independent departures instead of one lump sum per fleet. The
/// 120-unit mill can provide both 55-unit orders, accruing evenly once
/// service starts. Every truck has twelve places, picks up 60 seconds
/// after assignment and receives fares only at the destination. Discard
/// orders that would be more than 2250 seconds old on arrival.
#[derive(Default)]
pub(super) struct Dispatch {
    pickup: BTreeMap<u32, u32>,
    lines: BTreeMap<u32, Schedule>,
}

#[derive(Default)]
struct Schedule {
    start: u32,
    filled: u32,
    loads: VecDeque<(u32, VehicleId, u32)>,
    last: BTreeMap<u32, u32>,
}

impl Dispatch {
    pub(super) fn observe(&mut self, w: &World, second: u32, action: &Action) {
        if let Action::AssignLine(a) = action
            && let Some(id) = a.line
            && w.line_modes.contains(&(id, 4))
        {
            self.lines.entry(id.0).or_insert_with(|| Schedule {
                start: second,
                ..Schedule::default()
            });
            for v in a.vehicles.iter() {
                self.pickup.insert(v.0, second + 60);
            }
        }
    }

    pub(super) fn receive(
        &mut self,
        line: &mut AiLine,
        month: u32,
        round: u32,
        town: &AiTown,
        sales: &mut Sales,
    ) -> u32 {
        let now = month * YEAR / 12;
        let s = self.lines.get_mut(&line.id.0).unwrap();
        let wanted = |t: u32| t.saturating_sub(s.start) * town.needs[0].limit / YEAR;
        let mut trips = Vec::new();
        for v in line.vehicles.iter() {
            let at = self.pickup.get_mut(&v.0).unwrap();
            while *at <= now {
                trips.push((*at, *v));
                *at += round;
            }
        }
        trips.sort_by_key(|&(t, v)| (t, v.0));
        for (at, v) in trips {
            let arrival = at + round / 2;
            s.filled = s.filled.max(wanted(arrival.saturating_sub(2250)));
            let load = wanted(at).saturating_sub(s.filled).min(12);
            s.filled += load;
            s.last.insert(v.0, load);
            s.loads.push_back((arrival, v, load));
        }
        let mut received = 0;
        while s.loads.front().is_some_and(|(t, _, _)| *t <= now) {
            let (_, v, load) = s.loads.pop_front().unwrap();
            if line.vehicles.contains(&v) {
                received += sales.deliver(month, town, load);
            }
        }
        // The return is empty. Expose both legs in the capacity chart.
        let loaded = line
            .vehicles
            .iter()
            .filter_map(|v| s.last.get(&v.0))
            .sum::<u32>();
        line.load = u8::try_from(loaded * 100 / (24 * u32::try_from(line.vehicles.len()).unwrap()))
            .unwrap();
        let expired = wanted((now + round / 2).saturating_sub(2250));
        line.waiting = wanted(now).saturating_sub(s.filled.max(expired));
        received
    }
}

fn sawmill(seed: u8, capacity: u32) -> World {
    let mut w = scenario(Market::Passenger, seed);
    w.industries = vec![industry(
        "Witney Sawmill",
        -300.0,
        -200.0,
        &[],
        &[(PLANKS, capacity)],
    )];
    for t in &mut w.towns[1..3] {
        t.needs = BoundedVec::new(vec![AiNeed {
            cargo: Text::new(PLANKS).unwrap(),
            at: t.centres[1],
            supply: 0,
            limit: 55,
        }])
        .unwrap();
    }
    w
}

fn outlets(w: &World) -> Vec<&AiLine> {
    w.lines
        .iter()
        .filter(|l| w.line_modes.contains(&(l.id, 4)) && !l.vehicles.is_empty())
        .collect()
}

#[test]
#[ignore = "two buyers sharing one mill, twenty years with a real delivery limit"]
fn twenty_years_of_shared_output() {
    deliveries(Upgrade::Ordinary, "mill");
}

#[test]
#[ignore = "twenty years of individual truck departures, loads and expiries"]
fn twenty_years_of_staggered_trucks() {
    deliveries(Upgrade::IndividualTrucks, "trucks");
}

fn deliveries(timing: Upgrade, label: &str) {
    for speed in [1, 4] {
        for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
            for seed in 0..10 {
                let (e, w) = run_months(sawmill(seed, 120), seed, difficulty, speed, timing, 240);
                let lines = outlets(&w);
                let sold = e.mill.unwrap().total;
                println!(
                    "{label} {speed} {difficulty:?} {seed} {} {} {} {} {} {} {}",
                    lines.len(),
                    sold,
                    e.minimum,
                    w.money,
                    w.depots.len(),
                    lines.iter().map(|l| l.vehicles.len()).sum::<usize>(),
                    w.sold.len()
                );
                // A single buyer can take at most 55 units per year.
                assert_eq!(lines.len(), 2, "{label} {speed}x {difficulty:?} {seed}");
                assert!(sold > 55 * 20 && sold <= 110 * 20);
                assert!(e.minimum >= 0 && w.owed.is_empty() && w.money > 0);
            }
        }
    }
}

#[test]
fn help_the_second_buyer_before_a_mill_loses_years_of_sales() {
    // At 4x with payments still due, a passenger network also wants
    // service. The second market must move goods early enough to take
    // total deliveries above the single buyer's entire 20-year limit.
    let (e, w) = run_months(
        sawmill(9, 120),
        9,
        AiDifficulty::Normal,
        4,
        Upgrade::Ordinary,
        240,
    );
    assert!(e.minimum >= 0 && w.owed.is_empty());
    assert_eq!(outlets(&w).len(), 2);
    assert_eq!(w.truck_stations.len(), 2, "one terminal per buyer");
    let sold = e.mill.unwrap().total;
    assert!(sold > 55 * 20 && sold <= 110 * 20, "delivered {sold}");
}

#[test]
fn expand_from_a_paying_mill_without_promising_the_same_output_twice() {
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for capacity in [120, 60] {
            let (e, w) = run_months(
                sawmill(3, capacity),
                3,
                difficulty,
                4,
                Upgrade::Ordinary,
                240,
            );
            assert!(e.minimum >= 0 && w.owed.is_empty());
            let lines = outlets(&w);
            let expected = if capacity >= 110 { 2 } else { 1 };
            assert_eq!(lines.len(), expected, "{difficulty:?}: {capacity}");
            assert!(
                lines
                    .iter()
                    .all(|l| l.stops.first() == w.industries[0].station.as_ref())
            );
            if expected == 2 {
                assert_ne!(lines[0].stops[1], lines[1].stops[1]);
                assert_ne!(lines[0].name, lines[1].name);
                assert!(e.mill.unwrap().total > 55 * 20);
            }
        }
    }
}

/// A company, first outlet and a measured year of sales. Siting and
/// vehicle purchases still go through the public questions and orders.
fn first_outlet(level: AiDifficulty, old: Option<AiStation>) -> (World, Brain, Instant) {
    let mut w = sawmill(3, 120);
    w.money = 6_000_000;
    w.offers.clear();
    w.stations.extend(old);
    for t in &mut w.towns {
        t.travel = BoundedVec::default();
    }
    let mut brain = Brain::new(seat(), "Mill", level, None);
    let at = play(
        &mut brain,
        &mut w,
        Instant::now(),
        Duration::from_secs(1800),
    );
    assert_eq!(outlets(&w).len(), 1, "{level:?}: {:?}", brain.take_said());
    let first = outlets(&w)[0];
    let (station, id) = (first.stops[1], first.id);
    let terminal = w.stations.iter().find(|s| s.id == station).unwrap();
    let buyer = w.town_of(terminal.pos).unwrap();
    let t = w.towns.iter_mut().find(|t| t.id.0 == buyer).unwrap();
    let mut n = t.needs[0].clone();
    n.supply = 50;
    t.needs = BoundedVec::new(vec![n]).unwrap();
    w.industries[0].shipped = 50;
    for v in &mut w.vehicles {
        v.age = 52;
        v.worn = 20;
    }
    let l = w.lines.iter_mut().find(|l| l.id == id).unwrap();
    l.income = Some(480_000);
    l.profit = 400_000;
    l.recent = Some(100_000);
    l.load = 46;
    l.round = 1425;
    (w, brain, at)
}

#[test]
fn the_next_driver_reserves_deliveries_before_expanding_a_mill() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let (mut w, prior, mut at) = first_outlet(level, None);
        let id = outlets(&w)[0].id;
        let first = w.truck_stations[0];
        let buyer = w
            .towns
            .iter()
            .position(|t| t.needs.first().is_some_and(|n| n.supply > 0))
            .unwrap();
        let mut next = Brain::new(seat(), "Mill", level, Some(&prior.memo()));
        // Any one of these makes the previous order uncertain.
        for (rivals, problems, supply) in [(1, 0, 50), (0, 1, 50), (0, 0, 0), (0, 0, 26)] {
            w.industries[0].carried = rivals;
            w.lines.iter_mut().find(|l| l.id == id).unwrap().problems = problems;
            let mut n = w.towns[buyer].needs[0].clone();
            n.supply = supply;
            w.towns[buyer].needs = BoundedVec::new(vec![n]).unwrap();
            at = play(&mut next, &mut w, at, Duration::from_secs(1000));
            assert_eq!(
                w.truck_stations,
                vec![first],
                "{level:?} {rivals} {problems} {supply}"
            );
        }
        let mut n = w.towns[buyer].needs[0].clone();
        n.supply = 50;
        w.towns[buyer].needs = BoundedVec::new(vec![n]).unwrap();
        play(&mut next, &mut w, at, Duration::from_secs(1500));
        let lines = outlets(&w);
        assert_eq!(lines.len(), 2, "{level:?}: {:?}", next.take_said());
        assert_ne!(lines[0].stops[1], lines[1].stops[1]);
        assert_eq!(w.truck_stations.len(), 2);
    }
}

#[test]
fn an_existing_terminal_near_the_site_cannot_confirm_a_new_build() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let (probe, _, _) = first_outlet(level, None);
        let mut old = probe
            .stations
            .iter()
            .find(|s| s.id == probe.truck_stations[0])
            .unwrap()
            .clone();
        old.id = StationId(90_001);
        let (w, _, _) = first_outlet(level, Some(old));
        assert_eq!(w.truck_stations.len(), 1);
        assert_eq!(outlets(&w)[0].stops[1], w.truck_stations[0]);
    }
}

#[test]
fn keep_the_unloading_station_pending_while_waiting_for_the_action_gap() {
    // A freight-first seat. The depot quote arrives less than five
    // seconds after borrowing. Both builds still have to happen.
    let (e, w) = run_months(
        sawmill(7, 120),
        7,
        AiDifficulty::Normal,
        1,
        Upgrade::Ordinary,
        12,
    );
    assert_eq!(e.minimum, 0);
    assert_eq!(w.truck_stations.len(), 1);
    let lines = outlets(&w);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].stops[1], w.truck_stations[0]);
    assert!(
        w.actions
            .windows(2)
            .all(|a| a[1].0.duration_since(a[0].0) >= Duration::from_secs(5))
    );
}

#[test]
fn keep_a_working_truck_while_last_years_receipt_leaves_the_books() {
    // At Burton the prior 389,542 dropped out as the vehicle unloaded.
    // The following statement held the new 300,459, after a sale.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let truck = bus("vehicle/truck/large.mdl", 779_658, 129_943, 22, 70);
        let mut w = daventry(5_000_000, vec![truck], 3200, |_| 350_000);
        let mut brain = Brain::new(seat(), "South", d, None);
        let mut now = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(650));
        let line = w.lines.first().unwrap();
        assert_eq!(line.vehicles.len(), 1);
        let id = line.id;
        let first = line.vehicles[0];
        for (age, load, fares, profit, recent) in [
            (83, 95, 389_542, 270_868, -32_016),
            (84, 77, 389_542, 267_666, -35_218),
            (84, 45, 0, -119_741, -29_882),
            (85, 23, 0, -117_820, -26_681),
            (85, 1, 300_459, 182_639, 273_778),
        ] {
            for v in &mut w.vehicles {
                v.age = age;
                v.worn = 46;
            }
            let l = w.lines.iter_mut().find(|l| l.id == id).unwrap();
            l.round = 1_442;
            l.load = load;
            l.waiting = 0;
            l.income = Some(fares);
            l.profit = profit;
            l.recent = Some(recent);
            now = play(&mut brain, &mut w, now, Duration::from_secs(200));
            assert!(
                w.lines
                    .iter()
                    .any(|l| l.id == id && l.vehicles.contains(&first)),
                "{d:?} at {load}%: {:?}",
                brain.take_said()
            );
        }
    }
}

#[test]
fn freight_capacity_can_show_one_percent_on_a_fully_paid_return_trip() {
    // At Daventry 56 of 157 observations showed 1%, 60 showed 100%.
    // The station queue stayed at zero. Receipts for the year reached
    // 572,632. Test the same swings on a multiple-truck company.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = World::new();
        w.small_towns();
        w.industries = vec![mills()[0].clone()];
        ely_needs_planks(&mut w, 0, 55, pos(5320.0, -280.0));
        let mut brain = Brain::new(seat(), "South", d, None);
        let mut now = play(
            &mut brain,
            &mut w,
            Instant::now(),
            Duration::from_secs(2400),
        );
        let id = outlets(&w)[0].id;
        assert!(outlets(&w)[0].vehicles.len() > 1);
        for (age, load) in [(52, 1), (56, 100), (59, 1), (64, 1), (69, 1)] {
            for v in &mut w.vehicles {
                v.age = age;
                v.worn = 20;
            }
            let l = w.lines.iter_mut().find(|l| l.id == id).unwrap();
            l.round = 962;
            l.load = load;
            l.waiting = 0;
            l.income = Some(572_632);
            l.profit = 466_548;
            l.recent = Some(-27_321);
            now = play(&mut brain, &mut w, now, Duration::from_secs(410));
            if age < 69 {
                assert!(
                    w.sold.is_empty(),
                    "{d:?} month {age} {:?}",
                    brain.take_said()
                );
            } else {
                assert_eq!(w.sold.len(), 1, "{d:?} {:?}", brain.take_said());
            }
        }
    }
}

#[test]
fn one_percent_with_no_receipts_cannot_shelter_a_losing_line_forever() {
    // The game reports a minimum of 1% even when nothing rides.
    // Preserve a whole unpaid round across a journal-year boundary.
    // A real receipt resets it. A continuing loss eventually closes.
    let (mut w, mut brain, mut now) = a_running_bus_line();
    let id = w.lines[0].id;
    assert_eq!(w.lines[0].vehicles.len(), 1);
    for (age, paid) in [
        (58, false),
        (68, true),
        (73, false),
        (83, false),
        (90, false),
    ] {
        for v in &mut w.vehicles {
            v.age = age;
            v.worn = 25;
        }
        let line = w.lines.iter_mut().find(|l| l.id == id).unwrap();
        line.round = 1800;
        line.load = 1;
        line.waiting = 0;
        line.income = Some(if paid { 200_000 } else { 0 });
        line.profit = if paid { 160_000 } else { -40_000 };
        line.recent = Some(-10_000);
        now = play(&mut brain, &mut w, now, Duration::from_secs(600));
        assert_eq!(
            w.lines.iter().any(|l| l.id == id),
            age < 90,
            "month {age} {:?}",
            brain.take_said()
        );
    }
}

#[test]
fn keep_a_paying_truck_fleet_through_one_quiet_round_then_act_on_a_real_loss() {
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = World::new();
        w.small_towns();
        w.industries = vec![mills()[0].clone()];
        ely_needs_planks(&mut w, 0, 55, pos(5320.0, -280.0));
        let mut brain = Brain::new(seat(), "South", difficulty, None);
        let mut now = play(
            &mut brain,
            &mut w,
            Instant::now(),
            Duration::from_secs(2400),
        );
        assert_eq!(outlets(&w).len(), 1);
        let id = outlets(&w)[0].id;
        assert!(outlets(&w)[0].vehicles.len() >= 2);
        for v in &mut w.vehicles {
            v.age = 52;
            v.worn = 20;
        }
        let l = w.lines.iter_mut().find(|l| l.id == id).unwrap();
        l.round = 1425;
        l.load = 2;
        l.waiting = 50;
        l.income = Some(300_000);
        l.profit = 250_000;
        l.recent = Some(40_000);
        now = play(&mut brain, &mut w, now, Duration::from_secs(600));
        assert!(w.sold.is_empty(), "a profitable delivery with more waiting");
        let l = w.lines.iter_mut().find(|l| l.id == id).unwrap();
        l.income = Some(0);
        l.profit = -50_000;
        l.recent = Some(-12_500);
        l.load = 0;
        for v in &mut w.vehicles {
            v.age = 60;
        }
        now = play(&mut brain, &mut w, now, Duration::from_secs(600));
        assert!(w.sold.is_empty(), "a payment gap shorter than one trip");
        for v in &mut w.vehicles {
            v.age = 65;
        }
        play(&mut brain, &mut w, now, Duration::from_secs(600));
        assert!(
            !w.sold.is_empty(),
            "a stale queue cannot protect a loss indefinitely"
        );
    }
}

#[test]
fn expand_for_repeated_truck_loads_below_a_train_sized_queue() {
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let (e, w) = run_months(
            sawmill(3, 120),
            3,
            difficulty,
            4,
            Upgrade::IndividualTrucks,
            240,
        );
        let lines = outlets(&w);
        assert_eq!(lines.len(), 2);
        // 2400 s/round x 55 units per year / (1461 s x 12 places)
        // calls for eight trucks. The nearer buyer needs only five.
        let long = lines.iter().max_by_key(|l| l.round).unwrap();
        let short = lines.iter().min_by_key(|l| l.round).unwrap();
        assert!(
            (6..=8).contains(&long.vehicles.len()),
            "{difficulty:?} {}",
            long.vehicles.len()
        );
        assert!((4..=5).contains(&short.vehicles.len()));
        assert!(e.mill.unwrap().total > 1400);
        assert!(w.owed.is_empty() && e.minimum >= 0);
    }
}

/// Time only the answer handler, excluding fixture construction, the
/// simulated clock and cloning the driver's reply. Keep absolute time
/// out of CI assertions. Compare matching optimized builds on one PC.
#[test]
#[ignore = "large freight survey microbenchmark"]
fn dense_freight_survey() {
    let products = [
        (PLANKS, 100),
        (GRAIN, 100),
        ("::/cargos/food/food.cargo", 100),
        ("::/cargos/goods/goods.cargo", 100),
    ];
    let mut w = World::new();
    w.company = Some(1);
    w.money = 4_000_000;
    let template = w.towns[0].clone();
    w.towns = (0..160u32)
        .map(|i| {
            let mut town = template.clone();
            town.id = TownId(i + 1);
            town.buildings = 1;
            town.pos = pos(
                2000.0 + f64::from(i % 16) * 340.0,
                f64::from(i / 16) * 400.0,
            );
            town.centres = BoundedVec::new(vec![town.pos]).unwrap();
            town.needs = BoundedVec::new(
                products
                    .iter()
                    .map(|(cargo, _)| AiNeed {
                        cargo: Text::new(*cargo).unwrap(),
                        at: town.pos,
                        limit: 70 + i % 17,
                        supply: 0,
                    })
                    .collect(),
            )
            .unwrap();
            town
        })
        .collect();
    w.industries = (0..160u32)
        .map(|i| {
            let mut works = industry(
                "Mill",
                f64::from(i % 16) * 110.0,
                f64::from(i / 16) * 430.0,
                &[],
                &products,
            );
            works.station = Some(StationId(500 + i));
            works
        })
        .collect();
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut samples = Vec::new();
        for _ in 0..21 {
            let mut brain = Brain::new(seat(), "South", difficulty, None);
            let start = Instant::now();
            let mut elapsed = None;
            for step in 0..1000 {
                let now = start + Duration::from_secs(step);
                if let Some(Out::Ask(q)) = brain.poll(now, 100) {
                    if matches!(q, AiQuestion::Route { .. }) {
                        break;
                    }
                    let reply = w.answer(&q);
                    let at = Instant::now();
                    let out = brain.answered(Ok(reply), now);
                    if q == AiQuestion::Industries {
                        elapsed = Some(at.elapsed().as_micros());
                    }
                    assert!(out.is_none());
                }
            }
            samples.push(elapsed.expect("surveyed freight"));
            assert!(brain.take_said().iter().any(|m| m.contains("the best ")));
        }
        samples.sort_unstable();
        println!(
            "survey {difficulty:?} median_us={} min_us={} max_us={}",
            samples[10], samples[0], samples[20]
        );
    }
}

#[test]
fn growing_a_town_does_not_restart_the_same_rejected_freight_survey() {
    // The district moved a few metres as its buildings changed. The
    // same cargo and customer still lack a wagon or a connected road.
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = World::new();
        w.money = 30_000_000;
        w.small_towns();
        w.industries = vec![industry("Sawmill", -300.0, -200.0, &[], &[(PLANKS, 240)])];
        ely_needs_planks(&mut w, 0, 220, pos(5320.0, -280.0));
        w.no_wagons = true;
        w.roads_join = false;
        let mut b = Brain::new(seat(), "South", difficulty, None);
        let mut now = play(&mut b, &mut w, Instant::now(), Duration::from_secs(340));
        let surveys = |messages: &[String]| {
            messages
                .iter()
                .filter(|l| l.contains("plans a rail line carrying planks"))
                .count()
        };
        let initial = b.take_said();
        assert_eq!(surveys(&initial), 1, "{difficulty:?}: {initial:?}");
        assert_eq!(w.freight_roads.len(), 1, "{difficulty:?}: {initial:?}");
        for x in [5325.0, 5332.0, 5311.0] {
            ely_needs_planks(&mut w, 0, 220, pos(x, -284.0));
            now = play(&mut b, &mut w, now, Duration::from_secs(140));
        }
        let attempts = b.take_said();
        assert_eq!(surveys(&attempts), 0, "{difficulty:?}: {attempts:?}");
        assert_eq!(w.freight_roads.len(), 1, "{difficulty:?}: {attempts:?}");
        w.roads_join = true;
        play(&mut b, &mut w, now, Duration::from_secs(960));
        assert_eq!(outlets(&w).len(), 1, "{difficulty:?}: {:?}", b.take_said());
        let source = w.industries[0].pos;
        let buyer = pos(5311.0, -284.0);
        let depot = w.depots.iter().find(|d| d.at == purchases(&w)[0]).unwrap();
        let entrance = depot.entrance.unwrap_or(depot.at);
        // One failed search, a working round trip and exactly one
        // approach from the bus garage built while the road was out.
        assert_eq!(
            w.freight_roads,
            [
                (source, pos(5320.0, -280.0)),
                (source, buyer),
                (buyer, source),
                (entrance, source)
            ]
        );
    }
}

#[test]
fn try_trucks_after_a_rejected_train_before_paying_for_rail() {
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = World::new();
        w.money = 30_000_000;
        w.small_towns();
        w.industries = vec![industry("Sawmill", -300.0, -200.0, &[], &[(PLANKS, 240)])];
        ely_needs_planks(&mut w, 0, 220, pos(5320.0, -280.0));
        w.no_wagons = true;
        let mut brain = Brain::new(seat(), "South", difficulty, None);
        play(&mut brain, &mut w, Instant::now(), Duration::from_secs(480));
        let said = brain.take_said();
        assert!(said.iter().any(|m| m.contains("rail line")), "{said:?}");
        assert!(w.rail_stations.is_empty());
        assert_eq!(outlets(&w).len(), 1, "{difficulty:?} {said:?}");
    }
}

#[test]
fn check_the_far_bank_before_paying_for_stops_on_the_near_one() {
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = World::new();
        w.small_towns();
        travel(&mut w, 0, 1, 160);
        travel(&mut w, 1, 0, 160);
        w.money = 4_000_000;
        // A single district each rules out unrelated local loops.
        for t in &mut w.towns {
            t.centres = BoundedVec::new(vec![t.pos]).unwrap();
        }
        let open = w.streets.clone();
        w.streets.retain(|s| s.a.x < 1_000_000);
        let mut brain = Brain::new(seat(), "South", difficulty, None);
        let now = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(300));
        let said = brain.take_said();
        assert!(said.iter().any(|m| m.contains("between")), "{said:?}");
        assert!(w.lines.is_empty());
        assert!(
            w.stations.is_empty() && w.depots.is_empty(),
            "{difficulty:?} stranded construction"
        );
        // New streets make the far town accessible again. Leave it for
        // a while, then retry before the rest of the map is exhausted.
        w.streets = open;
        let now = play(&mut brain, &mut w, now, Duration::from_secs(300));
        assert!(w.stations.is_empty(), "{difficulty:?} retried immediately");
        play(&mut brain, &mut w, now, Duration::from_secs(900));
        assert_eq!(w.lines.len(), 1, "{difficulty:?}: {:?}", brain.take_said());
        assert!(!w.lines[0].vehicles.is_empty());
    }
}

#[test]
fn another_train_must_pay_its_own_running_costs_at_current_prices() {
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = World::new();
        w.money = 50_000_000;
        w.small_towns();
        w.industries = vec![industry("Sawmill", -1200.0, 900.0, &[], &[(PLANKS, 400)])];
        ely_needs_planks(&mut w, 0, 300, pos(5320.0, -280.0));
        let mut brain = Brain::new(seat(), "South", difficulty, None);
        let mut now = play(
            &mut brain,
            &mut w,
            Instant::now(),
            Duration::from_secs(1500),
        );
        let line = w
            .lines
            .iter_mut()
            .find(|l| w.line_modes.contains(&(l.id, 7)))
            .unwrap();
        assert_eq!(line.vehicles.len(), 1);
        line.load = 46;
        line.waiting = 180;
        line.round = 980;
        line.income = Some(1_700_000);
        line.profit = 1_100_000;
        let id = line.id;
        for v in &mut w.vehicles {
            v.age = 24;
            v.worn = 6;
        }
        let count = |w: &World| w.vehicles.iter().filter(|v| v.line == Some(id)).count();
        let normal = w.engine_running;
        w.engine_running = 50_000_000;
        now = play(&mut brain, &mut w, now, Duration::from_secs(1000));
        assert_eq!(count(&w), 1, "a queue cannot pay for that locomotive");
        w.engine_running = normal;
        play(&mut brain, &mut w, now, Duration::from_secs(1000));
        assert_eq!(count(&w), 2, "add a viable train when the price recovers");
    }
}

#[test]
fn keep_the_new_bus_running_as_well_as_the_ones_already_on_the_road() {
    // At 555 seconds a round we need three months to the next stop,
    // plus the debit at arrival. The annual running cost of each bus
    // is 59,065, plus 120,000 in shared station and depot bills.
    let price = 354_390;
    let bills = 4 * ((59_065 + 120_000 + 11) / 12);
    let extra = (4 * 59_065 + 11) / 12;
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let (mut mind, mut w, now) = local_opening(difficulty);
        w.money = price + bills + extra - 1;
        w.infrastructure.as_mut().unwrap().annual = 120_000;
        let l = &mut w.lines[0];
        l.round = 555;
        l.load = 100;
        l.waiting = 13;
        l.income = Some(294_065);
        l.profit = 235_000;
        l.recent = Some(51_000);
        let now = play(&mut mind, &mut w, now, Duration::from_secs(240));
        assert_eq!(
            w.vehicles.len(),
            1,
            "{difficulty:?} paid only for the existing fleet"
        );
        w.money += 1;
        play(&mut mind, &mut w, now, Duration::from_secs(240));
        assert_eq!(w.vehicles.len(), 2, "{difficulty:?} {:?}", mind.take_said());
    }
}

#[test]
fn one_full_direction_on_the_only_bus_can_justify_a_second_departure() {
    // At 58% average load a single bus can still leave more than a
    // busload at one end. The other direction has no such queue.
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = modern_buses();
        travel(&mut w, 0, 2, 160);
        let mut b = Brain::new(seat(), "South", difficulty, None);
        b.set_ai_competition(true);
        let mut now = play(&mut b, &mut w, Instant::now(), Duration::from_secs(170));
        assert_eq!(w.vehicles.len(), 1);
        w.vehicles[0].age = 15;
        let l = &mut w.lines[0];
        l.round = 555;
        l.load = 58;
        l.waiting = 9;
        l.profit = 235_000;
        l.recent = Some(51_000);
        l.income = Some(294_065);
        now = play(&mut b, &mut w, now, Duration::from_secs(180));
        assert_eq!(w.vehicles.len(), 1);
        w.lines[0].waiting = 13;
        play(&mut b, &mut w, now, Duration::from_secs(180));
        assert_eq!(w.vehicles.len(), 2, "{difficulty:?}: {:?}", b.take_said());
    }
}

#[test]
fn one_waiting_rider_cannot_pay_for_a_whole_intercity_bus() {
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = World::new();
        w.money = 4_000_000;
        w.buses = Some(vec![bus("vehicle/bus/1922.mdl", 202_667, 33_778, 12, 40)]);
        travel(&mut w, 0, 1, 128);
        let mut brain = Brain::new(seat(), "South", difficulty, None);
        let mut now = play(
            &mut brain,
            &mut w,
            Instant::now(),
            Duration::from_secs(1800),
        );
        assert_eq!(w.lines.len(), 1);
        let l = &mut w.lines[0];
        let before = l.vehicles.len();
        l.load = 100;
        l.waiting = 1;
        l.round = 2120;
        l.income = Some(500_000);
        l.profit = 400_000;
        for v in &mut w.vehicles {
            v.age = 24;
            v.worn = 10;
        }
        now = play(&mut brain, &mut w, now, Duration::from_secs(720));
        assert_eq!(
            w.lines[0].vehicles.len(),
            before,
            "{difficulty:?}: a single waiting rider"
        );
        assert!(before >= 2);
        // Five actual waiting riders cannot be counted again for each
        // bus already serving the line.
        w.lines[0].waiting = 5;
        now = play(&mut brain, &mut w, now, Duration::from_secs(720));
        assert_eq!(
            w.lines[0].vehicles.len(),
            before,
            "{difficulty:?}: counted the same queue twice"
        );
        w.lines[0].waiting = 18;
        play(&mut brain, &mut w, now, Duration::from_secs(720));
        assert_eq!(
            w.lines[0].vehicles.len(),
            before + 1,
            "{difficulty:?}: a full load left behind"
        );
    }
}

#[test]
fn start_with_one_bus_instead_of_waiting_for_a_full_fleet() {
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (cash, expected) in [(1_000_000, 1), (500_000, 0)] {
            let mut w = World::new();
            w.money = cash;
            w.offers.clear();
            w.buses = Some(vec![bus("vehicle/bus/1922.mdl", 202_667, 33_778, 12, 40)]);
            for t in &mut w.towns {
                t.centres = BoundedVec::new(vec![t.pos]).unwrap();
            }
            travel(&mut w, 0, 1, 160);
            let mut brain = Brain::new(seat(), "South", difficulty, None);
            play(&mut brain, &mut w, Instant::now(), Duration::from_secs(900));
            assert_eq!(w.vehicles.len(), expected, "{difficulty:?}: {cash}");
            if expected == 0 {
                assert!(w.stations.is_empty() && w.depots.is_empty());
            }
        }
    }
}

/// Two large towns 8.4 km apart and a smaller town on each side.
/// Cross-map travel needs a railway, the shorter links can run by bus.
/// The bank and all vehicle costs are the same for both difficulties.
fn coast(seed: u8) -> World {
    let mut w = scenario(Market::Passenger, seed);
    for (i, town) in w.towns.iter_mut().enumerate() {
        let shift = if i == 1 {
            3_400_000
        } else if i == 3 {
            2_300_000
        } else {
            0
        };
        town.pos.x += shift;
        if i < 2 {
            town.buildings = 300;
        }
        town.centres = BoundedVec::new(
            town.centres
                .iter()
                .map(|p| Pos {
                    x: p.x + shift,
                    ..*p
                })
                .collect(),
        )
        .unwrap();
        town.travel = BoundedVec::default();
    }
    for (a, b, base) in [(0, 1, 190), (0, 2, 100), (1, 3, 100), (2, 3, 105)] {
        let variation = (u32::from(seed) * 17) % 48;
        travel(&mut w, a, b, base + variation);
        travel(&mut w, b, a, base + 45 - variation.min(45));
    }
    w.built_up();
    w.early_rail = true;
    w.track_per_metre = Some(170.0);
    w.rail_station_quote = Some(558_000);
    w
}

fn fed_ends(w: &World) -> usize {
    let at = |id: &StationId| P::of(w.stations.iter().find(|s| s.id == *id).unwrap().pos);
    let links: Vec<_> = w
        .lines
        .iter()
        .filter(|l| l.problems == 0 && !l.vehicles.is_empty() && w.line_modes.contains(&(l.id, 3)))
        .collect();
    w.lines
        .iter()
        .filter(|l| l.problems == 0 && !l.vehicles.is_empty() && w.line_modes.contains(&(l.id, 7)))
        .flat_map(|l| l.stops.iter())
        .filter(|s| {
            links.iter().any(|bus| {
                bus.stops
                    .iter()
                    .any(|b| at(s).flat_distance(at(b)) <= tpf3mp_ai::rail::WALK)
                    && bus
                        .stops
                        .iter()
                        .any(|b| at(s).flat_distance(at(b)) > tpf3mp_ai::rail::WALK)
            })
        })
        .count()
}

#[test]
#[ignore = "twenty years of buses feeding a passenger railway"]
fn twenty_years_with_a_passenger_railway() {
    for speed in [1, 4] {
        for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
            for seed in 0..10 {
                let (e, w) =
                    run_months(coast(seed), seed, difficulty, speed, Upgrade::Ordinary, 240);
                let fed = fed_ends(&w);
                let trains = w
                    .lines
                    .iter()
                    .filter(|l| w.line_modes.contains(&(l.id, 7)))
                    .flat_map(|l| l.vehicles.iter())
                    .collect::<Vec<_>>();
                let coaches = trains.iter().map(|id| e.wagons[&id.0]).sum::<u32>();
                println!(
                    "coast {speed} {difficulty:?} {seed} {} {fed} {} {} {} {} {} {} {} {} {coaches} {}",
                    e.first_rail,
                    e.rail_riders,
                    e.rail_net,
                    e.minimum,
                    w.money,
                    w.lines.len(),
                    w.passenger_stations,
                    w.signal_pairs.len(),
                    trains.len(),
                    e.intercity
                );
                assert!(e.minimum >= 0 && w.owed.is_empty() && w.money > 0);
                assert_eq!(fed, 2, "{speed}x {difficulty:?} {seed}");
                assert!(e.rail_riders > 0 && e.rail_net > 0);
                assert_eq!(w.signal_pairs.len() + 1, trains.len());
            }
        }
    }
}

#[test]
fn connect_a_passenger_main_line_at_both_ends_from_a_standing_start() {
    for difficulty in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let (e, w) = run_months(coast(4), 4, difficulty, 4, Upgrade::Ordinary, 240);
        assert!(e.minimum >= 0 && w.money > 0 && w.owed.is_empty());
        assert_eq!(
            w.passenger_stations, 2,
            "{difficulty:?}: missing the passenger railway"
        );
        assert_eq!(fed_ends(&w), 2, "{difficulty:?}: missing feeders");
        assert!(e.rail_riders > 0 && e.rail_net > 0);
        // Keep the first train modest. On this busy main line the queue
        // justifies six coaches behind one engine before buying another.
        let train = w
            .lines
            .iter()
            .find(|l| w.line_modes.contains(&(l.id, 7)))
            .unwrap();
        let cars: Vec<_> = train.vehicles.iter().map(|id| e.wagons[&id.0]).collect();
        assert_eq!(cars.first(), Some(&3));
        assert_eq!(cars.get(1), Some(&6), "{difficulty:?} {cars:?}");
        assert_eq!(
            w.signal_pairs.len() + 1,
            cars.len(),
            "{difficulty:?} unused sidings"
        );
    }
}

#[test]
fn a_passenger_line_lets_its_queue_clear_before_another_locomotive() {
    let (e, w) = run_months(coast(9), 9, AiDifficulty::Hard, 1, Upgrade::Ordinary, 240);
    let train = w
        .lines
        .iter()
        .find(|l| w.line_modes.contains(&(l.id, 7)))
        .unwrap();
    // Fewer than 165 riders a year. After allowing for the slower
    // running, fifteen coaches at ten seats handle over 200 a year.
    assert!(e.rail_riders > 2300);
    assert!(train.vehicles.len() <= 3);
}

// Facilities and bus prices measured on build 40464. These are checks
// on the planner's choices. The long-run cash tests have their own
// explicit prices and timetables.
fn modern_buses() -> World {
    let mut w = scenario(Market::Passenger, 0);
    for t in &mut w.towns {
        t.travel = BoundedVec::default();
    }
    w.offers = vec![offer("ExtraLarge", 5_000_000, 48, 4)];
    w.infrastructure = Some(AiInfrastructure {
        annual: 0,
        construction_scale: 3_100,
        maintenance_scale: 3_100,
    });
    w.buses = Some(vec![bus("vehicle/bus/1960.mdl", 354_390, 59_065, 10, 70)]);
    w.depot_cost = Some(|_| 582_450);
    w
}

// Start from the same real prices as the 1960 trunk tests. Let the
// existing service pay off the bank, then show the next local markets.
fn local_opening(d: AiDifficulty) -> (Brain, World, Instant) {
    let mut w = modern_buses();
    w.towns.truncate(3);
    travel(&mut w, 0, 2, 157);
    let mut brain = Brain::new(seat(), "South", d, None);
    brain.set_ai_competition(true);
    let now = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(200));
    assert_eq!(w.lines.len(), 1);
    assert_eq!(w.stations.len(), 2);
    assert_eq!(w.depots.len(), 1);
    w.owed.clear();
    w.loans = 0;
    w.offers.clear();
    w.money = 4_000_000;
    w.lines[0].income = Some(700_000);
    w.lines[0].profit = 500_000;
    w.lines[0].load = 40;
    w.lines[0].waiting = 0;
    for v in &mut w.vehicles {
        v.worn = 12;
        v.age = 20;
    }
    for t in &mut w.towns {
        t.local_travel = Some([6, 4]);
        t.residents = 500;
    }
    w.actions.clear();
    (brain, w, now)
}

#[test]
fn connect_an_outlying_district_to_a_paying_intercity_stop() {
    // At 1960 prices a 1.8 km service with eight paying seats per
    // direction can recover one bus and one new street stop. A nearby
    // district or a long way back cannot. No through fare is credited.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for case in ["busy", "quiet", "return", "crowded", "missing", "no road"] {
            let (mut brain, mut w, now) = local_opening(d);
            let depot = w.depots[0].at;
            let near = |p: Pos| p.x.abs_diff(depot.x) + p.y.abs_diff(depot.y);
            let hub = w.stations.iter_mut().min_by_key(|s| near(s.pos)).unwrap();
            let id = hub.id;
            let town = w.towns.iter_mut().min_by_key(|t| near(t.pos)).unwrap();
            let first = town.centres[0];
            let destination = Pos {
                x: first.x - 1_800_000,
                ..first
            };
            let mut centres = town.centres.to_vec();
            centres[2] = destination;
            town.centres = BoundedVec::new(centres).unwrap();
            town.local_travel = Some([6, 250]);
            // A nearby depot still needs a real path out to the hub.
            w.road_map = Some(|a, b| {
                Some(if a.x.abs_diff(b.x) > 1_000_000 {
                    1900
                } else {
                    500
                })
            });
            w.streets.push(street(
                Pos {
                    x: destination.x - 50_000,
                    ..destination
                },
                Pos {
                    x: destination.x + 50_000,
                    ..destination
                },
            ));
            match case {
                "crowded" => hub.waiting = 32,
                "quiet" => town.local_travel = Some([250, 4]),
                "missing" => town.local_travel = None,
                "return" => {
                    w.road_map = Some(|a, b| {
                        Some(if a.x.abs_diff(b.x) < 1_000_000 {
                            500
                        } else if a.x < b.x {
                            19_000
                        } else {
                            1900
                        })
                    })
                }
                "no road" => w.road_map = Some(|_, _| None),
                _ => {}
            }
            play(&mut brain, &mut w, now, Duration::from_secs(420));
            let said = brain.take_said();
            let add = usize::from(case == "busy");
            assert_eq!(w.lines.len(), 1 + add, "{d:?} {case}: {said:?}");
            assert_eq!(w.stations.len(), 2 + add);
            assert_eq!(w.depots.len(), 1);
            if add > 0 {
                let district = &w.lines[1];
                assert_eq!(district.stops.len(), 2);
                assert_eq!(district.stops[0], id);
                assert_eq!(district.vehicles.len(), 1);
                assert!(w.stations.last().unwrap().pos.x.abs_diff(destination.x) < 100_000);
            }
        }
    }
}

#[test]
fn an_easy_two_stop_bus_must_go_to_the_district_that_can_pay_for_the_garage() {
    // At 1960 prices a busy-looking line can earn a small profit in
    // the line window but lose money after its own station and garage
    // bills. A two-stop service cannot count both shops and workplaces.
    for (demand, expected) in [([6, 4], None), ([0, 420], Some(2)), ([420, 0], Some(1))] {
        let (mut mind, mut w, now) = local_opening(AiDifficulty::Easy);
        add_town(&mut w, -1_000, 0, "Outer");
        let town = w.towns.last_mut().unwrap();
        town.travel = BoundedVec::default();
        town.local_travel = Some(demand);
        let mut centres = town.centres.to_vec();
        centres[1] = pos(-3_040.0, 30.0);
        centres[2] = pos(-1_000.0, 2_050.0);
        town.centres = BoundedVec::new(centres.clone()).unwrap();
        w.streets
            .push(street(pos(-3_090.0, 30.0), pos(-2_990.0, 30.0)));
        w.streets
            .push(street(pos(-1_050.0, 2_050.0), pos(-950.0, 2_050.0)));
        play(&mut mind, &mut w, now, Duration::from_secs(920));
        if let Some(i) = expected {
            assert_eq!(w.lines.len(), 2, "{demand:?} {:?}", mind.take_said());
            assert_eq!(w.lines[1].stops.len(), 2);
            let stop = w
                .stations
                .iter()
                .find(|s| s.id == w.lines[1].stops[1])
                .unwrap();
            assert!(
                P::of(stop.pos).flat_distance(P::of(centres[i])) < 100.0,
                "{demand:?}"
            );
        } else {
            assert_eq!(
                (w.lines.len(), w.depots.len(), w.stations.len()),
                (1, 1, 2),
                "{:?}",
                mind.take_said()
            );
        }
    }
}

#[test]
fn the_district_people_visit_matters_when_pricing_a_long_local_bus() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (local, lines) in [(Some([420, 0]), 2), (Some([0, 420]), 1), (None, 2)] {
            let (mut brain, mut w, now) = local_opening(d);
            add_town(&mut w, -1_000, 0, "Outer");
            let town = w.towns.last_mut().unwrap();
            town.travel = BoundedVec::default();
            town.local_travel = local;
            let mut centres = town.centres.to_vec();
            centres[1] = pos(-2_040.0, 30.0);
            town.centres = BoundedVec::new(centres).unwrap();
            w.streets
                .push(street(pos(-2_090.0, 30.0), pos(-1_990.0, 30.0)));
            play(&mut brain, &mut w, now, Duration::from_secs(480));
            assert_eq!(
                w.lines.len(),
                lines,
                "{d:?} {local:?}: {:?}",
                brain.take_said()
            );
        }
    }
}

#[test]
fn a_nearby_garage_does_not_make_ten_local_destinations_pay_for_a_bus() {
    // Daventry reported six shops and four workplaces in the same
    // town. Here even a larger town with those counts must pass.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let (mut brain, mut w, now) = local_opening(d);
        add_town(&mut w, -1_000, 0, "Tiny");
        w.towns.last_mut().unwrap().travel = BoundedVec::default();
        play(&mut brain, &mut w, now, Duration::from_secs(480));
        assert_eq!(w.stations.len(), 2, "{d:?}: {:?}", brain.take_said());
        assert_eq!(w.depots.len(), 1);
        assert_eq!(w.lines.len(), 1);
        assert_eq!(w.money, 4_000_000);
    }
}

#[test]
fn a_new_driver_recognises_the_same_corridor_before_opening_a_duplicate() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = modern_buses();
        travel(&mut w, 0, 2, 157);
        let mut first = Brain::new(seat(), "South", d, None);
        first.set_ai_competition(true);
        let at = play(&mut first, &mut w, Instant::now(), Duration::from_secs(340));
        assert_eq!(w.lines.len(), 1);
        assert_eq!(w.lines[0].stops.len(), 2);
        let id = w.lines[0].id;
        assert!(!w.lines[0].vehicles.is_empty());
        // The last action made it to the game before the memo arrived.
        // A healthy route may be tuned, but is already open.
        w.lines[0].profit = 550_000;
        w.lines[0].income = Some(700_000);
        w.lines[0].load = 55;
        w.lines[0].waiting = 0;
        w.actions.clear();
        let mut next = Brain::new(seat(), "South", d, None);
        next.set_ai_competition(true);
        play(&mut next, &mut w, at, Duration::from_secs(360));
        assert!(
            w.actions
                .iter()
                .all(|(_, a)| !matches!(a, Action::CreateLine(_))),
            "{d:?}: {:?}",
            next.take_said()
        );
        assert_eq!(w.lines.len(), 1);
        assert_eq!(w.lines[0].id, id);
    }
}

// The last branch has to reach the *same* stop as the first.
// A forecast of $275k and $274k before bills cannot recover a
// $354,390 bus in 3.5 years with a separate garage on each route.
pub(super) fn oak_opening() -> World {
    let mut w = modern_buses();
    w.towns.truncate(3);
    w.road_map = Some(road);
    w.offers = vec![offer("Long", 8_000_000, 144, 5)];
    for t in &mut w.towns {
        t.local_travel = Some([6, 4]);
    }
    travel(&mut w, 0, 2, 55);
    travel(&mut w, 2, 0, 54);
    travel(&mut w, 1, 2, 41);
    travel(&mut w, 2, 1, 40);
    w
}

#[test]
fn oak_opens_two_paid_branches_at_one_stop_before_trying_an_urban_loop() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = oak_opening();
        let mut mind = Brain::new(seat(), "South", d, None);
        mind.set_ai_competition(true);
        play(&mut mind, &mut w, Instant::now(), Duration::from_secs(360));
        assert_eq!(
            (
                w.lines.len(),
                w.depots.len(),
                w.stations.len(),
                w.vehicles.len()
            ),
            (2, 1, 3, 2),
            "{d:?}: {:?}",
            mind.take_said()
        );
        let hub = w.lines[0].stops[0];
        assert_eq!(w.lines[1].stops[0], hub);
        assert!(
            w.lines
                .iter()
                .all(|l| l.stops.len() == 2 && l.vehicles.len() == 1)
        );
        assert_ne!(w.lines[0].stops[1], w.lines[1].stops[1]);
        let at = P::of(w.towns[2].pos);
        let dispatch = |p| at.flat_distance(P::of(p));
        assert!(
            dispatch(w.depots[0].at) < 600.0,
            "{d:?} depot {:?}, quotes {:?}",
            w.depots[0].at,
            w.depot_quotes
        );
        let first = P::of(w.stations.iter().find(|s| s.id == hub).unwrap().pos);
        let to_first = |p| first.flat_distance(P::of(p));
        assert!(
            w.depot_quotes
                .iter()
                .all(|(p, _)| to_first(w.depots[0].at) <= to_first(*p))
        );
        assert!(
            at.flat_distance(P::of(w.stations.iter().find(|s| s.id == hub).unwrap().pos)) < 160.0
        );
    }
}

#[test]
fn oak_branches_walk_to_homes_and_a_second_active_district_where_possible() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for demand in [[0, 0], [90, 0], [0, 90], [6, 4]] {
            let mut w = oak_opening();
            for t in &mut w.towns[..2] {
                t.local_travel = Some(demand);
            }
            let mut mind = Brain::new(seat(), "South", d, None);
            mind.set_ai_competition(true);
            play(&mut mind, &mut w, Instant::now(), Duration::from_secs(360));
            assert_eq!(w.stations.len(), 3);
            let stops: Vec<P> = w.stations.iter().map(|s| P::of(s.pos)).collect();
            for t in &w.towns[..2] {
                let centre = P::of(t.centres[0]);
                let stop = *stops
                    .iter()
                    .find(|p| p.flat_distance(centre) <= 260.0)
                    .unwrap();
                if demand == [0, 0] {
                    assert!(stop.flat_distance(centre) < 35.0);
                } else {
                    assert!(t.centres.iter().skip(1).zip(demand).any(|(&at,count)|count>0 && stop.flat_distance(P::of(at))<=260.0),"{d:?} {demand:?} at {stop:?}");
                }
            }
        }
    }
}

#[test]
fn oak_prices_a_shared_garage_before_buying_either_stop() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = oak_opening();
        // Fits in cash, but the clearance bill would leave the
        // company short of its final payments, even with both lines.
        w.depot_cost = Some(|_| 2_750_000);
        let mut mind = Brain::new(seat(), "South", d, None);
        mind.set_ai_competition(true);
        play(&mut mind, &mut w, Instant::now(), Duration::from_secs(360));
        assert!(!w.depot_quotes.is_empty());
        assert!(
            w.stations.is_empty()
                && w.lines.is_empty()
                && w.depots.is_empty()
                && w.vehicles.is_empty(),
            "{d:?}: {:?}",
            mind.take_said()
        );
    }
}

#[test]
fn oak_does_not_spend_on_a_half_network_or_an_empty_urban_loop() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for case in [
            "one", "out", "return", "length", "detour", "term", "cash", "rival",
        ] {
            let mut w = oak_opening();
            match case {
                "one" => {
                    w.towns[1].travel = BoundedVec::default();
                    w.towns[2].travel = BoundedVec::default();
                    travel(&mut w, 2, 0, 54);
                }
                "out" => w.road_map = Some(|a, b| if b.x > 4_500_000 { None } else { road(a, b) }),
                "return" => {
                    w.road_map = Some(|a, b| if a.x > 4_500_000 { None } else { road(a, b) })
                }
                "length" => {
                    w.road_map = Some(|a, b| if a.x > 4_500_000 { Some(0) } else { road(a, b) })
                }
                "detour" => {
                    w.road_map = Some(|a, b| {
                        if a.x > 4_500_000 {
                            Some(18_000)
                        } else {
                            road(a, b)
                        }
                    })
                }
                "term" => w.offers = vec![offer("Short", 5_000_000, 48, 4)],
                "cash" => w.offers = vec![offer("Tight", 2_200_000, 144, 5)],
                "rival" => w.towns[1].linked = BoundedVec::new(vec![w.towns[2].id]).unwrap(),
                _ => unreachable!(),
            }
            let mut mind = Brain::new(seat(), "South", d, None);
            mind.set_ai_competition(true);
            play(&mut mind, &mut w, Instant::now(), Duration::from_secs(360));
            assert!(
                w.stations.is_empty()
                    && w.lines.is_empty()
                    && w.depots.is_empty()
                    && w.vehicles.is_empty(),
                "{d:?} {case}: {:?}",
                mind.take_said()
            );
        }
    }
}

#[test]
fn modern_buses_pay_for_a_trunk_before_more_stops_or_an_isolated_local_depot() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = modern_buses();
        travel(&mut w, 0, 2, 157);
        let mut brain = Brain::new(seat(), "South", level, None);
        brain.set_ai_competition(true);
        play(&mut brain, &mut w, Instant::now(), Duration::from_secs(400));
        assert_eq!(w.lines.len(), 1, "{level:?}: {:?}", brain.take_said());
        assert_eq!(w.lines[0].name.as_str(), "Didcot - Oak Bus");
        assert_eq!(w.lines[0].vehicles.len(), 1);
        assert_eq!(w.depots.len(), 1);
        assert_eq!(w.stations.len(), 2);
    }
}

#[test]
fn modern_stops_do_not_spend_the_depot_or_vehicle_budget() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = modern_buses();
        w.offers.clear();
        // Fits the old 250k depot estimate. Insufficient even for a
        // single bus, a real depot and two stops, before reserves.
        w.money = 1_035_000;
        travel(&mut w, 0, 2, 157);
        let mut brain = Brain::new(seat(), "South", level, None);
        play(&mut brain, &mut w, Instant::now(), Duration::from_secs(400));
        assert!(
            w.stations.is_empty() && w.depots.is_empty(),
            "{level:?}: {:?}",
            brain.take_said()
        );
    }
}

#[test]
fn modern_extensions_dispatch_from_an_existing_depot_only_over_a_checked_road() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for length in [Some(3_200), Some(0), Some(19_000), None] {
            let mut w = modern_buses();
            travel(&mut w, 0, 2, 157);
            let mut brain = Brain::new(seat(), "South", level, None);
            brain.set_ai_competition(true);
            let mut now = Instant::now();
            let start = now;
            while now < start + Duration::from_secs(100)
                && w.lines.iter().all(|l| l.vehicles.is_empty())
            {
                now = play(&mut brain, &mut w, now, Duration::from_secs(1));
            }
            assert_eq!(
                w.lines_with_buses(1),
                1,
                "{level:?}: {:?}",
                brain.take_said()
            );
            w.infrastructure.as_mut().unwrap().annual = 155_000;
            // Oak to Ash pays with the existing depot and a transfer
            // stop. A second depot would consume its entire margin.
            travel(&mut w, 2, 3, 118);
            w.road_length = Some(length.unwrap_or_default());
            if length.is_none() {
                w.no_road_from = Some(w.depots[0].entrance.unwrap_or(w.depots[0].at));
            }
            // An excessive dispatch detour, not a detour on the service.
            if length == Some(19_000) {
                w.road_map = Some(|a, _| Some(if a.x < 1_000_000 { 19_000 } else { 2_700 }));
            }
            play(&mut brain, &mut w, now, Duration::from_secs(400));
            let joined = length == Some(3_200);
            assert_eq!(
                w.lines_with_buses(1),
                1 + usize::from(joined),
                "{level:?} {length:?}: {:?}",
                brain.take_said()
            );
            assert_eq!(w.depots.len(), 1);
            assert_eq!(w.stations.len(), 2 + usize::from(joined));
            if joined {
                assert!(
                    w.lines[0]
                        .stops
                        .iter()
                        .any(|id| w.lines[1].stops.contains(id))
                );
            }
        }
    }
}

#[test]
fn similar_returns_favour_an_earlier_first_fare_on_credit() {
    // At 3.06 km with 100 travellers the larger, 35 km/h bus barely
    // leads on annual profit per dollar. Its first leg takes another
    // 189 seconds (over a loan month), for a saving of just 12,762.
    // The premium express does not cover its extra cost here.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (price, expected) in [(282_984, "standard"), (400_000, "old")] {
            let mut w = modern_buses();
            add_town(&mut w, 3060, 0, "Brook");
            w.depots.push(AiDepot {
                at: pos(0.0, 0.0),
                entrance: Some(pos(0.0, 100.0)),
                connected: true,
                file: Text::lossy(ROAD_DEPOT),
            });
            w.infrastructure.as_mut().unwrap().annual = 94_608;
            w.buses = Some(vec![
                bus("vehicle/bus/old.mdl", 270_222, 45_037, 12, 35),
                bus("vehicle/bus/standard.mdl", price, 47_164, 10, 50),
                bus("vehicle/bus/express.mdl", 354_390, 59_065, 10, 70),
            ]);
            travel(&mut w, 0, 4, 100);
            let mut brain = Brain::new(seat(), "South", d, None);
            brain.set_ai_competition(true);
            play(&mut brain, &mut w, Instant::now(), Duration::from_secs(200));
            assert_eq!(w.owed.len(), 1);
            let v = w.vehicles.first().expect("a bus");
            assert_eq!(
                v.model.as_str(),
                format!("vehicle/bus/{expected}.mdl"),
                "{d:?} {price}: {:?}",
                brain.take_said()
            );
        }
    }
}

#[test]
fn compare_the_opening_cost_before_taking_a_large_loan() {
    // At 1960 prices a 33m term only lowers the earnings requirement
    // for the dearer fleet. Both the actual bus price and one year of
    // station and depot bills matter. The extended loan ceiling also
    // requires an advantage with just one route.
    for (level, price, amount, months, fee, expected) in [
        (AiDifficulty::Normal, 354_390, 33, 84, 8, 33),
        (AiDifficulty::Normal, 202_667, 33, 84, 8, 5),
        (AiDifficulty::Hard, 354_390, 54, 144, 11, 5),
        (AiDifficulty::Hard, 354_390, 53, 264, 11, 53),
        (AiDifficulty::Easy, 354_390, 53, 264, 11, 5),
    ] {
        let mut w = modern_buses();
        w.offers
            .push(offer("Large", amount * 1_000_000, months, fee));
        w.buses.as_mut().unwrap()[0].price = price;
        let mut brain = Brain::new(seat(), "South", level, None);
        brain.set_ai_competition(true);
        play(&mut brain, &mut w, Instant::now(), Duration::from_secs(60));
        assert_eq!(w.loans_taken, 1, "{level:?}: {:?}", brain.take_said());
        assert_eq!(
            w.owed[0].terms.amount,
            expected * 1_000_000,
            "{level:?} price {price}: {:?}",
            brain.take_said()
        );
    }
}

#[test]
fn a_proven_bus_can_take_a_full_queue_while_the_game_runs_at_four_times_speed() {
    // At 4x in the actual game the 12-instalment construction reserve
    // blocked an extra bus for about two years. No construction is
    // needed for that bus. Its price, running costs and the time until
    // the next fares still count, including the debit before arrival.
    for case in ["busy", "one rider", "short", "slow", "quiet", "incomplete"] {
        let mut w = modern_buses();
        w.infrastructure.as_mut().unwrap().maintenance_scale = 1_800;
        w.buses = Some(vec![bus("vehicle/bus/light.mdl", 226_386, 37_731, 8, 50)]);
        travel(&mut w, 0, 2, 157);
        let mut brain = Brain::new(seat(), "South", AiDifficulty::Easy, None);
        brain.set_ai_competition(true);
        let now = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(300));
        assert_eq!(w.vehicles.len(), 1);
        w.year += 1;
        w.money = 931_894;
        w.owed[0].months_left = 19;
        w.owed[0].remaining = 1_979_157;
        w.infrastructure.as_mut().unwrap().annual = 224_000;
        w.vehicles[0].age = 15;
        let l = &mut w.lines[0];
        l.load = 100;
        l.waiting = 38;
        l.income = Some(381_821);
        l.profit = 345_427;
        l.recent = Some(78_014);
        l.round = 580;
        match case {
            "one rider" => l.waiting = 1,
            "short" => w.money = 810_000,
            "slow" => l.round = 1_300,
            "quiet" => l.recent = Some(-1000),
            "incomplete" => l.income = None,
            _ => {}
        }
        let stock = w.stations.len();
        let _ = brain.take_said();
        play_with_clock(&mut brain, &mut w, now, Duration::from_secs(380), 400);
        assert_eq!(w.stations.len(), stock);
        assert_eq!(w.lines.len(), 1);
        let log = brain.take_said();
        assert_eq!(
            w.lines[0].vehicles.len(),
            if case == "busy" { 2 } else { 1 },
            "{case}: {log:?}"
        );
        if case != "busy" {
            let attempts = log
                .iter()
                .filter(|s| s.starts_with("adds a vehicle"))
                .count();
            assert!(
                attempts <= 1,
                "{case} made {attempts} offers without new money or a new price: {log:?}"
            );
        }
    }
}

#[test]
fn easy_can_join_two_services_at_a_quiet_stop() {
    for waiting in [0, 16] {
        let mut w = modern_buses();
        travel(&mut w, 0, 2, 157);
        let mut brain = Brain::new(seat(), "South", AiDifficulty::Easy, None);
        brain.set_ai_competition(true);
        let mut now = Instant::now();
        for _ in 0..600 {
            now = play(&mut brain, &mut w, now, Duration::from_secs(1));
            if w.lines_with_buses(1) > 0 {
                break;
            }
        }
        assert_eq!(w.stations.len(), 2);
        // Favour a well-used road directly out of the depot town.
        // The garage and the first service stay on the original loan.
        let hub = w.stations.iter_mut().min_by_key(|s| s.pos.x.abs()).unwrap();
        let id = hub.id;
        hub.waiting = waiting;
        add_town(&mut w, 2_500, -2_400, "Elm");
        travel(&mut w, 0, 4, 184);
        play(&mut brain, &mut w, now, Duration::from_secs(500));
        assert_eq!(w.lines.len(), 2, "{waiting}: {:?}", brain.take_said());
        assert_eq!(w.lines[1].stops.contains(&id), waiting == 0);
        assert_eq!(w.stations.len(), if waiting == 0 { 3 } else { 4 });
    }
}

#[test]
fn the_cheapest_eight_seater_cannot_cover_a_new_depot_but_ten_seats_can() {
    // At 1960 prices on this 2.76 km route, the eight-seater's
    // throughput cannot recover its own costs and the infrastructure.
    // Easy can use the least expensive bus that meets the same test.
    for (maintenance, expected) in [
        (3200, "vehicle/bus/standard.mdl"),
        (1800, "vehicle/bus/local.mdl"),
    ] {
        let mut w = modern_buses();
        w.infrastructure.as_mut().unwrap().maintenance_scale = maintenance;
        w.buses = Some(vec![
            bus("vehicle/bus/fast.mdl", 354390, 59065, 10, 70),
            bus("vehicle/bus/local.mdl", 226386, 37731, 8, 50),
            bus("vehicle/bus/standard.mdl", 282984, 47164, 10, 50),
        ]);
        travel(&mut w, 0, 2, 157);
        let mut brain = Brain::new(seat(), "South", AiDifficulty::Easy, None);
        brain.set_ai_competition(true);
        play(&mut brain, &mut w, Instant::now(), Duration::from_secs(650));
        assert_eq!(w.lines.len(), 1, "{maintenance}: {:?}", brain.take_said());
        assert_eq!(w.lines[0].name.as_str(), "Didcot - Oak Bus");
        assert_eq!(w.vehicles.len(), 1);
        assert_eq!(w.vehicles[0].model.as_str(), expected);
    }
}

// A loan payment can land between the line order and the bus.
// Keep the original route, garage and fare calculation together.
fn unpaid_opening(level: AiDifficulty) -> (Brain, World, Instant) {
    let mut w = modern_buses();
    // Only the Didcot–Oak pair here. A second district would offer
    // an unrelated town loop once the test retires the loan.
    for town in &mut w.towns {
        town.centres = BoundedVec::new(town.centres.iter().copied().take(1).collect()).unwrap();
    }
    travel(&mut w, 0, 2, 157);
    let mut b = Brain::new(seat(), "South", level, None);
    b.set_ai_competition(true);
    let start = Instant::now();
    let mut now = start;
    while w.lines.is_empty() && now < start + Duration::from_secs(300) {
        now = play(&mut b, &mut w, now, STEP);
    }
    assert_eq!(w.lines.len(), 1);
    w.money = 5_000;
    now = play_with_clock(&mut b, &mut w, now, Duration::from_secs(7), 1600);
    let said = b.take_said();
    assert!(
        said.iter().any(|s| s.contains("waits for money")),
        "{said:?}"
    );
    assert!(w.vehicles.is_empty());
    w.actions.clear();
    (b, w, now)
}

#[test]
fn the_first_bus_keeps_its_quote_across_a_cash_shortfall() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let (mut b, mut w, now) = unpaid_opening(level);
        let cheap = bus("vehicle/bus/slow.mdl", 30_000, 6_000, 25, 30);
        w.buses.as_mut().unwrap().push(cheap);
        w.money = 4_000_000;
        play_with_clock(&mut b, &mut w, now, Duration::from_secs(21), 1600);
        let first = w
            .vehicles
            .first()
            .expect("the quoted bus could now be bought");
        assert_eq!(first.line, Some(w.lines[0].id));
        assert_eq!(first.model.as_str(), "vehicle/bus/1960.mdl", "{level:?}");
        assert!(b.take_said().iter().any(|s| s.contains("runs 1 bus")));
    }
}

#[test]
fn a_delayed_first_truck_remembers_its_customer_and_dispatch_garage() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let truck = bus("vehicle/truck/large.mdl", 779_658, 129_943, 22, 70);
        let mut w = daventry(5_000_000, vec![truck], 3200, |_| 350_000);
        w.offers.clear();
        let mut b = Brain::new(seat(), "South", level, None);
        let start = Instant::now();
        let mut now = start;
        while w.lines.is_empty() && now < start + Duration::from_secs(540) {
            now = play(&mut b, &mut w, now, STEP);
        }
        let line = w.lines.first().expect("opened the truck route").id.0;
        w.money = 5_000;
        now = play_with_clock(&mut b, &mut w, now, Duration::from_secs(7), 1600);
        let said = b.take_said();
        assert!(
            said.iter()
                .any(|s| s.contains("waits for money for a truck")),
            "{said:?}"
        );
        let hold = b.memo();
        let pending = tpf3mp_ai::Memo::read(&hold).unwrap();
        assert!(pending.dispatch.contains(&(line, None)));
        assert_eq!(pending.served.len(), 2);
        w.trucks
            .as_mut()
            .unwrap()
            .push(bus("vehicle/truck/slow.mdl", 50_000, 10_000, 22, 30));
        w.money = 4_000_000;
        // A replacement driver has lost the quote, and cannot buy an
        // arbitrary truck to fill the empty line even after repayment.
        let mut next = Brain::new(seat(), "South", level, Some(&hold));
        play_with_clock(&mut next, &mut w, now, Duration::from_secs(10), 1600);
        assert_eq!(w.lines.len(), 1, "{level:?} {:?}", next.take_said());
        assert_eq!(w.truck_stations.len(), 1);
        assert!(
            w.vehicles.is_empty(),
            "{level:?} {:?} {:?}",
            w.vehicles,
            next.take_said()
        );
        play_with_clock(&mut b, &mut w, now, Duration::from_secs(21), 1600);
        assert_eq!(w.vehicles[0].model.as_str(), "vehicle/truck/large.mdl");
        let done = tpf3mp_ai::Memo::read(&b.memo()).unwrap();
        assert!(done.dispatch.contains(&(line, Some(w.depots[0].at))));
        assert!(!done.dispatch.contains(&(line, None)));
        assert_eq!(done.served, pending.served);
    }
}

#[test]
fn a_cash_shortfall_cannot_lock_the_builder_or_authorize_a_changed_opening() {
    for case in ["withdrawn", "gone", "changed", "vehicle", "expired"] {
        let (mut b, mut w, now) = unpaid_opening(AiDifficulty::Normal);
        match case {
            "withdrawn" => w.buses = Some(vec![bus("vehicle/bus/slow.mdl", 30_000, 6_000, 25, 30)]),
            "gone" => w.depots[0].connected = false,
            "changed" => {
                w.lines[0].stops =
                    BoundedVec::new(w.lines[0].stops.iter().copied().rev().collect()).unwrap()
            }
            "vehicle" => w.vehicles.push(AiVehicle {
                id: VehicleId(992),
                line: Some(w.lines[0].id),
                model: Text::new("other.mdl").unwrap(),
                worn: 0,
                age: 0,
                idle: false,
            }),
            _ => {}
        }
        let expired = case == "expired";
        if !expired {
            w.money = 4_000_000;
        }
        play_with_clock(
            &mut b,
            &mut w,
            now,
            Duration::from_secs(if expired { 65 } else { 21 }),
            1600,
        );
        assert!(
            w.actions
                .iter()
                .all(|(_, a)| !matches!(a, Action::BuyVehicle(_))),
            "{case}"
        );
        let deleted = w
            .actions
            .iter()
            .filter(|(_, a)| matches!(a,Action::EditLine(e) if e.change == LineChange::Delete))
            .count();
        assert_eq!(
            deleted,
            usize::from(matches!(case, "withdrawn" | "gone" | "expired")),
            "{case} {:?}",
            b.take_said()
        );
    }
}

#[test]
fn retry_a_cash_shortfall_only_after_the_empty_line_really_disappears() {
    for confirmed in [true, false] {
        let (mut b, mut w, start) = unpaid_opening(AiDifficulty::Normal);
        let original = w.lines[0].clone();
        let initial = tpf3mp_ai::Memo::read(&b.memo()).unwrap().served;
        assert_eq!(initial.len(), 1);
        let mut now = start;
        while !w.lines.is_empty() && now < start + Duration::from_secs(60) {
            now = play_with_clock(&mut b, &mut w, now, STEP, 1600);
        }
        assert!(w.lines.is_empty(), "expected a delete order");
        if !confirmed {
            // The order was sent, but the next report still has that line.
            w.lines.push(original.clone());
        }
        let pending = tpf3mp_ai::Memo::read(&b.memo()).unwrap();
        assert_eq!(pending.served, initial, "the order is not a confirmation");
        w.money = 5_000_000;
        w.owed.clear();
        w.loans = 0;
        w.offers.clear();
        w.actions.clear();
        play_with_clock(&mut b, &mut w, now, Duration::from_secs(100), 1600);
        assert_eq!(w.lines.len(), 1, "{:?}", b.take_said());
        assert_eq!(w.lines[0].id != original.id, confirmed);
        assert_eq!(!w.vehicles.is_empty(), confirmed);
        assert_eq!(w.depots.len(), 1);
        assert_eq!(w.stations.len(), 2);
    }
}

#[test]
fn a_new_line_cannot_buy_an_unpriced_substitute_when_the_catalog_changes() {
    // Change the offer between placing the line and buying its first
    // bus. There is enough money for the more expensive model, but the
    // route was never shown to pay for it.
    for case in [
        "similar",
        "dearer",
        "withdrawn",
        "occupied",
        "reordered",
        "changed",
        "vehicle",
    ] {
        let mut w = modern_buses();
        travel(&mut w, 0, 2, 157);
        let mut b = Brain::new(seat(), "South", AiDifficulty::Normal, None);
        b.set_ai_competition(true);
        let start = Instant::now();
        let mut now = start;
        while w.lines.is_empty() && now < start + Duration::from_secs(300) {
            now = play(&mut b, &mut w, now, STEP);
        }
        let line = w.lines.first().expect("opened the line").id;
        assert!(w.vehicles.is_empty());
        let mark = w.actions.len();
        if case == "occupied" {
            // A newly reported occupant, even without a complete
            // vehicle record, rules out deleting the line.
            w.lines[0].vehicles = BoundedVec::new(vec![VehicleId(991)]).unwrap();
        }
        let substitute = bus(
            "vehicle/bus/other.mdl",
            if case == "similar" {
                349_000
            } else {
                1_000_000
            },
            58_000,
            10,
            70,
        );
        w.buses = Some(if case == "withdrawn" {
            Vec::new()
        } else {
            vec![substitute]
        });
        let mut rechecked = false;
        for _ in 0..250 {
            // After the new line was identified but before cancellation
            // the next company report might describe a different service.
            if let Some(out) = b.poll(now, 100) {
                let Out::Ask(q) = out else {
                    panic!("unexpected direct action")
                };
                if matches!(q, AiQuestion::Models { .. }) && !rechecked {
                    rechecked = true;
                    match case {
                        "reordered" => {
                            w.lines[0].stops =
                                BoundedVec::new(w.lines[0].stops.iter().copied().rev().collect())
                                    .unwrap()
                        }
                        "changed" => w.lines[0].id = LineId(993),
                        "vehicle" => w.vehicles.push(AiVehicle {
                            id: VehicleId(991),
                            line: Some(line),
                            model: Text::new("other.mdl").unwrap(),
                            worn: 0,
                            age: 0,
                            idle: false,
                        }),
                        _ => {}
                    }
                }
                let offer = w.answer(&q);
                if let Some(Out::Act(a)) = b.answered(Ok(offer), now) {
                    w.apply(now, Action::from_payload(&a).unwrap());
                }
            }
            now += STEP;
        }
        assert!(rechecked, "{case}");
        let sent = &w.actions[mark..];
        let purchases = sent
            .iter()
            .filter(|(_, a)| matches!(a, Action::BuyVehicle(_)))
            .count();
        let removed = sent
            .iter()
            .filter(|(_, a)| matches!(a,Action::EditLine(e) if e.change==LineChange::Delete))
            .count();
        assert_eq!(
            purchases,
            usize::from(case == "similar"),
            "{case} {:?}",
            b.take_said()
        );
        assert_eq!(
            removed,
            usize::from(matches!(case, "dearer" | "withdrawn")),
            "{case}"
        );
        if case == "similar" {
            assert_eq!(w.vehicles[0].line, Some(line));
            assert_eq!(w.vehicles[0].model.as_str(), "vehicle/bus/other.mdl");
        } else if case == "withdrawn" {
            // An empty catalogue must also cancel the cached price
            // used to budget future work in this same year.
            let mark = w.actions.len();
            travel(&mut w, 1, 3, 200);
            play(&mut b, &mut w, now, Duration::from_secs(300));
            assert_eq!(w.actions.len(), mark, "{:?}", b.take_said());
        }
    }
}

#[test]
fn modern_intercity_routes_buy_the_bus_that_made_the_route_pay() {
    // At 2.76 km the 70 km/h bus wins the generic seat-speed ratio.
    // 125 travellers cannot recover its capital after 160k in upkeep.
    // A ten-seater at 50 km/h can still carry virtually all of them.
    // With stronger demand on this road the 70 km/h bus earns more.
    for (people, model) in [
        (125, "vehicle/bus/standard.mdl"),
        (157, "vehicle/bus/fast.mdl"),
    ] {
        for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
            let mut w = modern_buses();
            w.infrastructure = Some(AiInfrastructure {
                annual: 0,
                construction_scale: 3200,
                maintenance_scale: 3200,
            });
            w.buses = Some(vec![
                bus("vehicle/bus/fast.mdl", 354390, 59065, 10, 70),
                bus("vehicle/bus/standard.mdl", 282984, 47164, 10, 50),
                bus("vehicle/bus/local.mdl", 226386, 37731, 8, 50),
            ]);
            travel(&mut w, 0, 2, people);
            let mut brain = Brain::new(seat(), "South", level, None);
            brain.set_ai_competition(true);
            play(&mut brain, &mut w, Instant::now(), Duration::from_secs(200));
            assert_eq!(
                w.lines.first().map(|l| l.name.as_str()),
                Some("Didcot - Oak Bus"),
                "{level:?} {people}: {:?}",
                brain.take_said()
            );
            assert_eq!(
                w.vehicles.first().map(|v| v.model.as_str()),
                Some(model),
                "{level:?} {people}"
            );
        }
    }
}

#[test]
fn an_occasional_queue_on_a_short_loop_cannot_fund_another_bus() {
    // Dronfield, a 133s round: full at one stop, just 13.5k profit
    // over a year. A second 354k bus then took nearly all the profit.
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = modern_buses();
        w.towns.truncate(1);
        w.money = 4_000_000;
        w.offers.clear();
        let mut brain = Brain::new(seat(), "South", level, None);
        let mut now = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(140));
        assert_eq!(w.vehicles.len(), 1);
        w.vehicles[0].age = 12;
        let l = &mut w.lines[0];
        l.load = 100;
        l.waiting = 5;
        l.round = 133;
        l.profit = 13_518;
        l.income = Some(56_346);
        l.recent = Some(6_394);
        now = play(&mut brain, &mut w, now, Duration::from_secs(250));
        assert_eq!(w.vehicles.len(), 1, "{level:?}: {:?}", brain.take_said());
        let l = &mut w.lines[0];
        l.profit = 250_000;
        l.income = Some(310_000);
        l.recent = Some(55_000);
        l.waiting = 16;
        play(&mut brain, &mut w, now, Duration::from_secs(250));
        assert_eq!(w.vehicles.len(), 2, "{level:?}: {:?}", brain.take_said());
    }
}

#[test]
fn put_the_first_depot_where_a_second_line_can_use_it() {
    // The branch from Oak cannot pay for a separate depot. Didcot
    // has more buildings but no reported demand to a third town.
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = modern_buses();
        w.towns[0].buildings = 300;
        travel(&mut w, 0, 2, 157);
        travel(&mut w, 2, 3, 118);
        let mut brain = Brain::new(seat(), "South", level, None);
        brain.set_ai_competition(true);
        play(&mut brain, &mut w, Instant::now(), Duration::from_secs(300));
        assert_eq!(w.depots.len(), 1);
        assert!(
            P::of(w.depots[0].at).flat_distance(P::of(w.towns[2].pos)) < 1000.0,
            "{level:?}: {:?}",
            brain.take_said()
        );
        assert_eq!(w.lines_with_buses(1), 2);
        assert_eq!(w.stations.len(), 3);
        assert!(
            w.lines[0]
                .stops
                .iter()
                .any(|id| w.lines[1].stops.contains(id))
        );
    }
}

#[test]
fn one_light_return_trip_does_not_break_up_a_paying_bus_line() {
    // At 8x a 23% snapshot between 45% and 53% on Dronfield-Aspatria
    // sold the oldest bus on a line earning a million per year.
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = modern_buses();
        w.money = 4_000_000;
        w.offers.clear();
        travel(&mut w, 0, 2, 157);
        let mut brain = Brain::new(seat(), "South", level, None);
        let mut now = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(320));
        let id = w.lines[0].id;
        let count = |w: &World| w.vehicles.iter().filter(|v| v.line == Some(id)).count();
        let other = w.id();
        let mut vehicle = w
            .vehicles
            .iter()
            .find(|v| v.line == Some(id))
            .unwrap()
            .clone();
        vehicle.id = VehicleId(other);
        w.lines[0].vehicles = BoundedVec::new(vec![w.lines[0].vehicles[0], vehicle.id]).unwrap();
        w.vehicles.push(vehicle);
        for v in &mut w.vehicles {
            v.worn = 20;
            v.age = 20;
        }
        let before = count(&w);
        let l = &mut w.lines[0];
        l.round = 381;
        l.load = 23;
        l.waiting = 2;
        l.income = Some(1_234_724);
        l.profit = 1_024_273;
        l.recent = Some(247_702);
        now = play(&mut brain, &mut w, now, Duration::from_secs(430));
        assert_eq!(count(&w), before, "{level:?}: {:?}", brain.take_said());
        // Recovery resets the observation. Wall time alone cannot
        // substitute for a complete low-load round in the game.
        w.lines[0].load = 53;
        now = play(&mut brain, &mut w, now, Duration::from_secs(300));
        for v in &mut w.vehicles {
            v.age += 6;
        }
        w.lines[0].load = 12;
        w.lines[0].waiting = 0;
        now = play(&mut brain, &mut w, now, Duration::from_secs(430));
        assert_eq!(count(&w), before);
        for v in &mut w.vehicles {
            v.age += 6;
        }
        play(&mut brain, &mut w, now, Duration::from_secs(300));
        assert_eq!(count(&w), before - 1, "{level:?}: {:?}", brain.take_said());
    }
}

#[test]
fn keep_watching_the_bank_but_skip_the_map_when_even_one_bus_is_out_of_reach() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = World::new();
        w.offers.clear();
        w.money = 50_000;
        w.buses = Some(vec![
            bus("vehicle/bus/fast.mdl", 354_390, 59_065, 10, 70),
            bus("vehicle/bus/small.mdl", 70_000, 18_000, 8, 40),
        ]);
        let mut brain = Brain::new(seat(), "Bank", level, None);
        let start = Instant::now();
        let recovered = start + Duration::from_secs(240);
        let mut now = start;
        let mut views = 0;
        let mut surveys = 0;
        let mut resumed = false;
        while now < recovered + Duration::from_secs(120) {
            if now >= recovered {
                // Still below the freight threshold. A cheap bus in the
                // catalogue must reopen the passenger search on its own.
                w.money = 120_000;
            }
            while let Some(out) = brain.poll(now, 400) {
                let next = match out {
                    Out::Ask(q) => {
                        match q {
                            AiQuestion::Company => views += 1,
                            AiQuestion::Models { .. } => {}
                            AiQuestion::Towns if now >= recovered => {
                                assert!(views > 2);
                                assert_eq!(
                                    surveys, 0,
                                    "{level:?} performed unaffordable map scans"
                                );
                                resumed = true;
                                break;
                            }
                            _ => surveys += 1,
                        }
                        brain.answered(Ok(w.answer(&q)), now)
                    }
                    act => Some(act),
                };
                if let Some(Out::Act(p)) = next {
                    w.apply(now, Action::from_payload(&p).unwrap());
                }
            }
            if resumed {
                break;
            }
            now += STEP;
        }
        assert!(resumed, "{level:?} never resumed the search");
    }
}

#[test]
fn a_freight_survey_without_buyers_uses_the_same_town_read_for_buses() {
    // At 12m the opening railway survey precedes the bus survey.
    let mut w = World::new();
    w.money = 12_000_000;
    w.small_towns();
    travel(&mut w, 0, 1, 145);
    let mut brain = Brain::new(seat(), "South", AiDifficulty::Hard, None);
    let start = Instant::now();
    let mut now = start;
    let (mut towns, mut industry) = (0, 0);
    while now < start + Duration::from_secs(60) {
        while let Some(out) = brain.poll(now, 100) {
            let next = match out {
                Out::Ask(q) => {
                    match q {
                        AiQuestion::Towns => towns += 1,
                        AiQuestion::Industries => industry += 1,
                        AiQuestion::BusRoute { .. } => {
                            assert_eq!((towns, industry), (1, 1));
                            return;
                        }
                        _ => {}
                    }
                    brain.answered(Ok(w.answer(&q)), now)
                }
                act => Some(act),
            };
            if let Some(Out::Act(payload)) = next {
                w.apply(now, Action::from_payload(&payload).unwrap());
            }
        }
        now += STEP;
    }
    panic!("no road check: {:?}", brain.take_said());
}

#[test]
fn use_two_earning_routes_to_try_an_extra_branch_before_the_bank_is_paid() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = river(3);
        w.offers = vec![offer("Large", 9_000_000, 60, 5)];
        let mut mind = Brain::new(seat(), "River", d, None);
        mind.set_ai_competition(true);
        let mut now = play(&mut mind, &mut w, Instant::now(), Duration::from_secs(900));
        assert_eq!(
            w.lines.len(),
            2,
            "before fares {d:?}: {:?}",
            mind.take_said()
        );
        for l in &mut w.lines[..2] {
            l.profit = 450_000;
            l.income = Some(475_000);
            l.recent = Some(110_000);
        }
        // Keep two unproven branches and make the second earner's
        // results stale. Enough cash on its own cannot unlock another.
        for v in &mut w.vehicles {
            v.worn = 12;
            v.age = 18;
        }
        w.lines[1].recent = None;
        now = play(&mut mind, &mut w, now, Duration::from_secs(650));
        assert_eq!(w.lines.len(), 4, "stale {d:?}: {:?}", mind.take_said());
        w.lines[1].recent = Some(100_000);
        play(&mut mind, &mut w, now, Duration::from_secs(650));
        assert_eq!(w.lines.len(), 5, "{d:?}: {:?}", mind.take_said());
        assert_eq!(w.loans, 1);
        assert!(w.lines.iter().all(|l| !l.vehicles.is_empty()));
    }
}

#[test]
fn leave_room_for_spare_seats_before_adding_a_third_bus() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let (mut mind, mut w, mut now) = local_opening(d);
        let l = &mut w.lines[0];
        let a = w.stations.iter().find(|s| s.id == l.stops[0]).unwrap().pos;
        let b = w.stations.iter().find(|s| s.id == l.stops[1]).unwrap().pos;
        let distance = P::of(a).flat_distance(P::of(b));
        // With this round, recovering the price and running costs
        // requires six riders per round. Two ten-seat buses already
        // leave two seats free on average on the next departure.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let round = (1461.0 * distance * 3.609 * 6.0 / (354390.0 / 3.5 + 59065.0)) as u32;
        l.round = round;
        l.load = 100;
        l.waiting = 15;
        now = play(&mut mind, &mut w, now, Duration::from_secs(170));
        assert_eq!(w.vehicles.len(), 2, "{d:?}: {:?}", mind.take_said());
        w.vehicles[1].age = 10;
        w.lines[0].load = 80;
        w.lines[0].waiting = 7;
        now = play(&mut mind, &mut w, now, Duration::from_secs(240));
        assert_eq!(w.vehicles.len(), 2, "{d:?}: {:?}", mind.take_said());
        w.lines[0].waiting = 9;
        play(&mut mind, &mut w, now, Duration::from_secs(240));
        assert_eq!(w.vehicles.len(), 3, "{d:?}: {:?}", mind.take_said());
    }
}

#[test]
fn reprice_a_full_route_and_protect_a_short_loan_from_a_part_load() {
    // At East Cowes a perfectly good ten-seater was superseded by a
    // faster one for 71k more. A third followed for just eight people
    // waiting. At that point even a full year of the monthly shortfall
    // was greater than the balance left after the purchase.
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = modern_buses();
        let standard = "vehicle/bus/standard.mdl";
        w.buses
            .as_mut()
            .unwrap()
            .push(bus(standard, 282_984, 47_164, 10, 50));
        w.infrastructure.as_mut().unwrap().maintenance_scale = 3200;
        travel(&mut w, 0, 2, 125);
        let mut brain = Brain::new(seat(), "South", level, None);
        brain.set_ai_competition(true);
        let mut now = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(200));
        assert_eq!(w.vehicles.len(), 1, "{level:?}: {:?}", brain.take_said());
        assert_eq!(w.vehicles[0].model.as_str(), standard);
        w.vehicles[0].age = 9;
        let l = &mut w.lines[0];
        l.load = 100;
        l.waiting = 14;
        l.round = 562;
        l.profit = 100_932;
        l.income = Some(121_000);
        w.money = 1_899_419;
        w.infrastructure.as_mut().unwrap().annual = 160_000;
        now = play(&mut brain, &mut w, now, Duration::from_secs(250));
        assert_eq!(w.vehicles.len(), 2, "{level:?}: {:?}", brain.take_said());
        assert_eq!(w.vehicles[1].model.as_str(), standard, "{level:?}");
        w.vehicles[1].age = 5;
        let l = &mut w.lines[0];
        l.load = 80;
        l.waiting = 8;
        l.profit = 369_699;
        l.income = Some(426_870);
        w.money = 1_148_185;
        w.owed[0].remaining = 2_812_493;
        w.owed[0].months_left = 27;
        now = play(&mut brain, &mut w, now, Duration::from_secs(360));
        assert_eq!(w.vehicles.len(), 2, "{level:?}: {:?}", brain.take_said());
        // A whole load and enough riders to recover the price.
        w.lines[0].waiting = 22;
        play(&mut brain, &mut w, now, Duration::from_secs(360));
        assert_eq!(w.vehicles.len(), 3, "{level:?}: {:?}", brain.take_said());
    }
}

#[test]
fn use_a_nearby_depot_for_a_new_pair_only_over_a_short_proven_dispatch() {
    // Oak and Ash have no stops yet. The road from the depot is
    // short enough to use it, even though neither is an interchange.
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for length in [Some(3_100), None, Some(0), Some(9_000)] {
            let mut w = modern_buses();
            w.depots.push(AiDepot {
                at: pos(0.0, 0.0),
                entrance: Some(pos(0.0, 100.0)),
                connected: true,
                file: Text::lossy(tpf3mp_ai::place::ROAD_DEPOT),
            });
            w.infrastructure.as_mut().unwrap().annual = 94_608;
            travel(&mut w, 2, 3, 118);
            w.road_length = Some(length.unwrap_or_default());
            if length.is_none() {
                w.no_road_from = w.depots[0].entrance;
            }
            if length == Some(9_000) {
                w.road_map = Some(|a, _| Some(if a.x < 1_000_000 { 9_000 } else { 2_700 }));
            }
            let mut brain = Brain::new(seat(), "South", level, None);
            brain.set_ai_competition(true);
            play(&mut brain, &mut w, Instant::now(), Duration::from_secs(240));
            let joined = length == Some(3_100);
            let operating = w
                .lines
                .iter()
                .any(|l| l.name.as_str() == "Oak - Ash Bus" && !l.vehicles.is_empty());
            assert_eq!(
                operating,
                joined,
                "{level:?} {length:?}: {:?}",
                brain.take_said()
            );
            if joined {
                assert_eq!(w.depots.len(), 1);
            }
        }
    }
}

#[test]
fn prove_a_new_district_with_one_direct_bus_before_building_local_loops() {
    // Measured on 40464. Two mature routes earning over twice the
    // opening forecast support a fresh depot with an intercity line
    // instead of an isolated town loop. Its other end has no depot.
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for case in [
            "proven",
            "one",
            "weak",
            "rival",
            "credit",
            "unreachable",
            "thin",
            "cash",
            "broken",
            "branch",
            "below_price",
            "unknown_dispatch",
            "crowded",
            "competing",
        ] {
            let mut w = modern_buses();
            w.towns.remove(3);
            // Didcot--Oak and Oak--Ely share the first depot.
            for (a, b, people) in [(0, 2, 83), (2, 0, 81), (2, 1, 73), (1, 2, 66)] {
                travel(&mut w, a, b, people);
            }
            let mut brain = Brain::new(seat(), "South", level, None);
            brain.set_ai_competition(true);
            let now = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(620));
            assert_eq!(w.lines.len(), 2, "{level:?}: {:?}", brain.take_said());
            assert!(
                w.lines
                    .iter()
                    .all(|l| l.stops.len() == 2 && !l.vehicles.is_empty())
            );
            if case != "credit" {
                w.owed.clear();
                w.loans = 0;
            }
            w.offers.clear();
            w.money = if case == "cash" { 1_300_000 } else { 4_000_000 };
            w.infrastructure.as_mut().unwrap().annual = 192_000;
            for i in 0..2 {
                // Three ten-seat buses on a 555 s round have room for
                // about 158 rides a year. At 2.76 km, 900k takes 91.
                let mut ids = w.lines[i].vehicles.to_vec();
                for _ in 0..2 {
                    let mut v = w.vehicles.iter().find(|v| v.id == ids[0]).unwrap().clone();
                    v.id = VehicleId(w.id());
                    ids.push(v.id);
                    w.vehicles.push(v);
                }
                let l = &mut w.lines[i];
                l.vehicles = BoundedVec::new(ids).unwrap();
                l.round = 555;
                l.load = 58;
                l.profit = 722_805;
                l.income = Some(900_000);
                l.recent = Some(180_000);
                if case == "weak" && i == 1 {
                    l.income = Some(260_000);
                    l.profit = 82_805;
                    l.recent = Some(19_000);
                }
                if case == "broken" && i == 1 {
                    l.problems = 1;
                }
            }
            for v in &mut w.vehicles {
                v.age = if case == "one" && v.line == Some(w.lines[1].id) {
                    5
                } else {
                    22
                };
            }
            if case == "rival" {
                w.towns[1].linked = BoundedVec::new(vec![w.towns[2].id]).unwrap();
            }
            if matches!(
                case,
                "branch" | "below_price" | "unknown_dispatch" | "crowded" | "competing"
            ) {
                // A short extension from an existing transfer point.
                // At the observed share (52.2%), 60 journeys give
                // about 96k after the bus and one new stop. The bus
                // needs 101k. With 64 the margin rises to 109k,
                // still too little for a second stop or another depot.
                add_town(&mut w, -2600, 0, "Dronfield");
                w.towns[3].travel = BoundedVec::default();
                let count = if case == "below_price" { 30 } else { 32 };
                travel(&mut w, 0, 3, count);
                travel(&mut w, 3, 0, count);
                w.road_length = Some(if case == "unknown_dispatch" { 0 } else { 2_900 });
                if case == "competing" {
                    w.towns[3].linked = BoundedVec::new(vec![w.towns[0].id]).unwrap();
                }
                if case == "crowded" {
                    for s in &mut w.stations {
                        s.waiting = 50;
                    }
                }
                let stops = w.stations.len();
                let _ = brain.take_said();
                play(&mut brain, &mut w, now, Duration::from_secs(240));
                let added = usize::from(case == "branch");
                assert_eq!(
                    w.lines.len(),
                    2 + added,
                    "{level:?} {case} {:?}",
                    brain.take_said()
                );
                assert_eq!(w.depots.len(), 1);
                assert_eq!(w.stations.len(), stops + added);
                if added > 0 {
                    let line = &w.lines[2];
                    assert_eq!((line.vehicles.len(), line.stops.len()), (1, 2));
                    let didcot = w.lines[..2]
                        .iter()
                        .find(|l| l.name.as_str().contains("Didcot"))
                        .unwrap();
                    let at = w
                        .stations
                        .iter()
                        .find(|s| {
                            didcot.stops.contains(&s.id)
                                && P::of(s.pos).flat_distance(P::of(w.towns[0].pos)) < 260.0
                        })
                        .unwrap();
                    assert!(line.stops.contains(&at.id));
                    assert!(line.name.as_str().contains("Dronfield"));
                }
                continue;
            }
            add_town(&mut w, 7500, 7000, "New Romney");
            add_town(&mut w, 9850, 7000, "Barnard Castle");
            for i in [3, 4] {
                w.towns[i].travel = BoundedVec::default();
                travel(&mut w, i, 7 - i, if case == "thin" { 30 } else { 62 });
            }
            if case == "unreachable" {
                w.no_road_from = Some(w.towns[4].pos);
            }
            let _ = brain.take_said();
            play(&mut brain, &mut w, now, Duration::from_secs(175));
            let intercity = w
                .lines
                .iter()
                .skip(2)
                .find(|l| l.name.as_str().contains(" - "));
            assert_eq!(
                intercity.is_some(),
                case == "proven",
                "{level:?} {case}: {:?}",
                brain.take_said()
            );
            if let Some(line) = intercity {
                assert_eq!(line.name.as_str(), "New Romney - Barnard Castle Bus");
                assert_eq!((line.vehicles.len(), line.stops.len()), (1, 2));
                assert_eq!(w.depots.len(), 2);
            } else {
                assert_eq!(w.depots.len(), 1, "{case} paid for an isolated loop");
                assert_eq!(w.lines.len(), 2);
            }
        }
    }
}

#[test]
fn a_local_loop_needs_two_reachable_stops_before_paying_for_one() {
    // Whitchurch. A single usable kerb is not a two-stop route.
    for difficulty in [AiDifficulty::Easy, AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = World::new();
        w.towns.truncate(1);
        w.streets = vec![street(pos(0.0, 0.0), pos(0.0, 100.0))];
        let mut b = Brain::new(seat(), "Local", difficulty, None);
        play(&mut b, &mut w, Instant::now(), Duration::from_secs(470));
        assert!(
            w.stations.is_empty() && w.depots.is_empty(),
            "{difficulty:?} {:?}",
            b.take_said()
        );
    }
}

// A garage on another island can be on a connected local street.
// Only its approach to the first stop is missing.
#[test]
fn the_nearest_road_garage_can_be_across_an_unbridged_river() {
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for case in [
            "near",
            "blocked",
            "second",
            "long",
            "far_side",
            "distant",
            "distant_long",
            "outside",
            "overlap",
            "overlap_blocked",
            "overlap_unknown",
            "unknown",
        ] {
            let mut w = modern_buses();
            for t in &mut w.towns {
                t.centres = BoundedVec::new(t.centres.iter().copied().take(1).collect()).unwrap();
            }
            let bad = if case.starts_with("overlap") {
                pos(1710.0, 2000.0)
            } else {
                pos(900.0, 2_000.0)
            };
            // One of the company's other garages can dispatch from
            // outside either town. Its actual road still has to work.
            let other = match case {
                "far_side" => pos(4_200.0, 1_400.0),
                "distant" | "distant_long" | "outside" => {
                    let mut at = w.towns[3].pos;
                    at.y += if case == "outside" {
                        3_501_000
                    } else {
                        2_500_000
                    };
                    at
                }
                _ => pos(1_900.0, 3_300.0),
            };
            let garage = |at| AiDepot {
                at,
                entrance: Some(at),
                connected: true,
                file: Text::lossy(ROAD_DEPOT),
            };
            w.depots.push(garage(bad));
            w.infrastructure.as_mut().unwrap().annual = 94_608;
            let spare = matches!(
                case,
                "second" | "far_side" | "distant" | "distant_long" | "outside"
            );
            if spare {
                w.depots.push(garage(other));
                w.infrastructure.as_mut().unwrap().annual *= 2;
            }
            travel(&mut w, 2, 3, 118);
            w.road_length = Some(2_700);
            if case.ends_with("unknown") {
                w.road_map = Some(|a, _| {
                    Some(if matches!(a.x, 900_000 | 1_710_000) {
                        0
                    } else {
                        2_700
                    })
                });
            } else if case == "long" {
                w.road_map = Some(|a, _| Some(if a.x == 900_000 { 9_000 } else { 2_700 }));
            } else if case == "distant_long" {
                w.road_map = Some(|a, _| match (a.x, a.y) {
                    (900_000, _) => None,
                    (_, y) if y > 4_000_000 => Some(9_000),
                    _ => Some(2_700),
                });
            } else if case == "overlap" {
                w.road_map = Some(|a, b| {
                    if a.x == 1_710_000 && b.x < 2_000_000 {
                        None
                    } else {
                        Some(2700)
                    }
                });
            } else if case != "near" {
                w.no_road_from = Some(bad);
            }
            let mut b = Brain::new(seat(), "South", level, None);
            b.set_ai_competition(true);
            play(&mut b, &mut w, Instant::now(), Duration::from_secs(240));
            let dispatch = w.actions.iter().find_map(|(_, a)| match a {
                Action::BuyVehicle(p) => Some(p.depot.at),
                _ => None,
            });
            let chosen = match case {
                "near" | "overlap" => Some(bad),
                "second" | "far_side" | "distant" => Some(other),
                _ => None,
            };
            assert_eq!(dispatch, chosen, "{level:?} {case} {:?}", b.take_said());
            assert_eq!(w.depots.len(), if spare { 2 } else { 1 }, "surplus garage");
            assert_eq!(!w.stations.is_empty(), chosen.is_some(), "{level:?} {case}");
        }
    }
}

#[test]
fn check_the_garage_approach_before_buying_a_truck_terminal() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for case in ["open", "alternate", "blocked", "long", "replace", "unknown"] {
            let truck = bus("vehicle/truck/large.mdl", 779_658, 129_943, 22, 70);
            let mut w = daventry(5_000_000, vec![truck], 3200, |_| 350_000);
            let near = pos(400.0, 0.0);
            let far = pos(1392.0, 1250.0);
            let garage = |at| AiDepot {
                at,
                entrance: Some(at),
                file: Text::lossy(ROAD_DEPOT),
                connected: true,
            };
            w.depots.push(garage(near));
            if case == "alternate" {
                w.depots.push(garage(far));
            }
            if case == "unknown" {
                w.road_map = Some(|a, _| Some(if a.x == 400_000 { 0 } else { 3_936 }));
            } else if case == "long" {
                w.road_map = Some(|a, _| Some(if a.x == 400_000 { 9_000 } else { 3_936 }));
            } else if case != "open" {
                w.no_road_from = Some(near);
            }
            if case != "replace" {
                // A new garage would not pay for itself.
                w.depot_cost = Some(|_| 3_000_000);
            }
            let mut brain = Brain::new(seat(), "South", d, None);
            play(&mut brain, &mut w, Instant::now(), Duration::from_secs(700));
            let dispatch = purchases(&w);
            let built = matches!(case, "open" | "alternate" | "replace");
            assert_eq!(
                dispatch.len(),
                usize::from(built),
                "{d:?} {case} {:?}",
                brain.take_said()
            );
            assert_eq!(w.truck_stations.len(), usize::from(built));
            assert_eq!(
                w.depots.len(),
                if matches!(case, "alternate" | "replace") {
                    2
                } else {
                    1
                }
            );
            if built {
                assert_eq!(dispatch[0], w.depots.last().unwrap().at);
            }
        }
    }
}

#[test]
fn the_grain_garage_must_reach_the_farmer_before_the_factory_can_open() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for case in ["connected", "island", "detour", "spare"] {
            let mut w = new_romney(5_000_000);
            for s in &mut w.streets {
                if s.a.x < -4_000_000 {
                    s.owned = true;
                }
            }
            let at = pos(-5_600.0, 0.0);
            let spare = pos(-4_508.0, 1_300.0);
            let garage = |at| AiDepot {
                at,
                entrance: Some(at),
                file: Text::lossy(ROAD_DEPOT),
                connected: true,
            };
            w.depots.push(garage(at));
            if case == "spare" {
                w.depots.push(garage(spare));
            }
            w.road_map = Some(|a, b| {
                Some(if a.x == -5_600_000 || a.y == 1_300_000 {
                    1_375
                } else if a.x < 0 || b.x < 0 {
                    5_900
                } else {
                    3_935
                })
            });
            if matches!(case, "island" | "spare") {
                w.no_road_from = Some(at);
            }
            if case == "detour" {
                w.road_map = Some(|a, b| Some(if a.x < 0 || b.x < 0 { 5_900 } else { 3_935 }));
            }
            let mut b = Brain::new(seat(), "South", d, None);
            play(&mut b, &mut w, Instant::now(), Duration::from_secs(680));
            if matches!(case, "connected" | "spare") {
                let origin = if case == "connected" { at } else { spare };
                assert!(
                    purchases(&w).contains(&origin),
                    "{d:?} {case} {:?}",
                    b.take_said()
                );
                assert_eq!(w.truck_stations.len(), 1);
                assert_eq!(w.lines.len(), 2);
                if case == "spare" {
                    assert!(!purchases(&w).contains(&at));
                }
            } else {
                assert!(
                    w.truck_stations.is_empty() && w.vehicles.is_empty(),
                    "{d:?} {case} {:?}",
                    b.take_said()
                );
                assert_eq!(w.depots.len(), 1);
                assert_eq!(w.money, 5_000_000);
            }
        }
    }
}

#[test]
fn start_a_second_network_when_two_branches_pay_for_the_same_garage() {
    // At 1960 prices each branch covers a bus, but a garage on its
    // own would consume too much of the first fares. The company
    // already earns in another region and cannot use its stops here.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for case in [
            "established",
            "one",
            "detour",
            "cash",
            "clearance",
            "losing",
            "rival",
            "busy",
            "unknown",
            "bills",
            "arrears",
        ] {
            let mut w = oak_opening();
            w.offers.clear();
            w.money = 8_000_000;
            an_earning_line(&mut w);
            w.lines[0].round = 680;
            w.vehicles[0].age = 48;
            w.vehicles[0].worn = 27;
            w.depots.push(AiDepot {
                at: pos(39_920.0, 40_000.0),
                entrance: None,
                connected: true,
                file: Text::lossy(ROAD_DEPOT),
            });
            w.infrastructure.as_mut().unwrap().annual = 160_000;
            match case {
                "one" => {
                    w.towns[1].travel = BoundedVec::default();
                    w.towns[2].travel = BoundedVec::default();
                    travel(&mut w, 2, 0, 54);
                }
                "detour" => {
                    w.road_map = Some(|a, b| {
                        if a.x > 4_500_000 {
                            Some(38_500)
                        } else {
                            road(a, b)
                        }
                    })
                }
                "busy" => {
                    for town in &mut w.towns {
                        town.local_travel = Some([160, 150]);
                    }
                }
                "unknown" => {
                    for town in &mut w.towns {
                        town.local_travel = None;
                    }
                }
                "cash" => w.money = 1_030_000,
                "bills" => {
                    w.money = 2_380_000;
                    w.lines[0].income = Some(3_200_000);
                }
                "arrears" => {
                    w.lines[0].recent = Some(-188_000);
                }
                "clearance" => w.depot_cost = Some(|_| 2_750_000),
                "losing" => {
                    w.lines[0].profit = 70_000;
                    w.lines[0].recent = Some(0);
                }
                "rival" => w.towns[1].linked = BoundedVec::new(vec![w.towns[2].id]).unwrap(),
                _ => {}
            }
            let mut b = Brain::new(seat(), "South", d, None);
            b.set_ai_competition(true);
            play(&mut b, &mut w, Instant::now(), Duration::from_secs(620));
            let size = (
                w.lines.len(),
                w.stations.len(),
                w.depots.len(),
                w.vehicles.len(),
            );
            if case == "established" {
                assert_eq!(size, (3, 4, 2, 3), "{d:?} {case} {:?}", b.take_said());
                assert_eq!(w.lines[1].stops[0], w.lines[2].stops[0]);
                assert_ne!(w.lines[1].stops[1], w.lines[2].stops[1]);
            } else if matches!(case, "busy" | "unknown") {
                assert!(w.lines.len() >= 3, "{d:?} {case} {:?}", b.take_said());
                assert_eq!(w.lines[1].stops.len(), 2);
                // Keep the paid outer calls with evidence of a large
                // local market or no evidence the trip would be wasted.
                assert_eq!(w.lines[2].stops.len(), 4);
                assert_eq!(w.lines[1].stops[0], w.lines[2].stops[0]);
            } else {
                assert_eq!(size, (1, 1, 1, 1), "{d:?} {case} {:?}", b.take_said());
            }
        }
    }
}

#[test]
fn a_freight_garage_can_open_a_first_passenger_corridor_on_ordinary_fares() {
    // At 1960 prices this traffic will not pay for four district
    // calls. A direct bus can earn its way without extrapolating
    // from another passenger market, even with no transfer stop.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for case in [
            "plain", "no_depot", "detour", "quiet", "reserve", "lost", "isolated", "rival",
        ] {
            let mut w = oak_opening();
            w.offers.clear();
            w.towns[1].travel = BoundedVec::default();
            w.towns[2].travel = BoundedVec::default();
            travel(&mut w, 2, 0, if case == "quiet" { 12 } else { 54 });
            w.money = 4_000_000;
            an_earning_line(&mut w);
            w.lines[0].name = Text::lossy("Coast Farm vegetables");
            w.lines[0].round = 760;
            w.vehicles[0].model = Text::lossy("vehicle/truck/large.mdl");
            w.vehicles[0].age = 48;
            w.vehicles[0].worn = 27;
            let at = pos(1450.0, 2300.0);
            if case != "no_depot" {
                w.depots.push(AiDepot {
                    at,
                    entrance: Some(at),
                    connected: true,
                    file: Text::lossy(ROAD_DEPOT),
                });
            }
            w.infrastructure.as_mut().unwrap().annual = 160_000;
            match case {
                "reserve" => w.money = 833_000,
                "lost" => w.lines[0].profit = 70_000,
                "rival" => w.towns[0].linked = BoundedVec::new(vec![w.towns[2].id]).unwrap(),
                "isolated" => w.no_road_from = Some(at),
                "detour" => {
                    w.road_map = Some(|a, b| {
                        if a.x == 1_450_000 {
                            road(a, b)
                        } else {
                            Some(10_000)
                        }
                    })
                }
                _ => {}
            }
            let mut b = Brain::new(seat(), "South", d, None);
            b.set_ai_competition(true);
            play(&mut b, &mut w, Instant::now(), Duration::from_secs(620));
            let more = usize::from(case == "plain");
            assert_eq!(w.lines.len(), 1 + more, "{d:?} {case} {:?}", b.take_said());
            assert_eq!(w.depots.len(), usize::from(case != "no_depot"));
            assert_eq!(w.stations.len(), 1 + 2 * more);
            assert_eq!(w.vehicles.len(), 1 + more);
            if more != 0 {
                assert_eq!(w.lines[1].stops.len(), 2);
                assert!(w.lines[1].name.as_str().contains("Oak"));
            }
        }
    }
}

#[test]
fn the_factory_and_its_suppliers_must_earn_before_the_bank_collects() {
    // WinterLynx opened a mill, a supply line and two garages against
    // five years of credit. Neither route had earned a fare by the
    // middle of the loan. The same catalogue here can support a much
    // longer investment. The ordinary cash test passes in both cases.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (months, built) in [(60, false), (216, true)] {
            let mut w = new_romney(0);
            w.offers = vec![offer("Medium", 16_000_000, months, 6)];
            let mut brain = Brain::new(seat(), "South", d, None);
            brain.set_ai_competition(true);
            play_with_clock(
                &mut brain,
                &mut w,
                Instant::now(),
                Duration::from_secs(540),
                400,
            );
            let log = brain.take_said();
            assert_eq!(w.loans_taken, 1, "{d:?} {months} {log:?}");
            assert!(w.freight_roads.len() >= 4, "{d:?} {months} {log:?}");
            if built {
                assert_eq!(w.lines.len(), 2, "{d:?} {months} {log:?}");
                assert!(w.lines.iter().all(|l| !l.vehicles.is_empty()));
            } else {
                assert!(
                    w.lines.is_empty()
                        && w.truck_stations.is_empty()
                        && w.depots.is_empty()
                        && w.vehicles.is_empty(),
                    "{d:?} {months} {log:?}"
                );
                assert_eq!(w.money, 16_000_000);
            }
        }
    }
}

#[test]
fn a_new_branch_cannot_use_fares_after_the_final_instalment() {
    // At 1960 prices a bus can afford the first two trips and its
    // service can pay back over 3.5 years. With two years left and
    // little in reserve it would still make a shortage worse.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (months, cash, expected) in [(24, 2_350_000, 1), (24, 3_450_000, 2), (48, 3_900_000, 2)]
        {
            let mut w = modern_buses();
            travel(&mut w, 0, 2, 157);
            let mut brain = Brain::new(seat(), "South", d, None);
            brain.set_ai_competition(true);
            let now = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(180));
            assert_eq!(w.lines_with_buses(1), 1, "{d:?} {:?}", brain.take_said());
            w.infrastructure.as_mut().unwrap().annual = 155_000;
            w.owed[0].months_left = months;
            w.owed[0].remaining = i64::from(months) * 5_000_000 / 48;
            w.money = cash;
            travel(&mut w, 2, 3, 118);
            w.road_length = Some(3_200);
            play(&mut brain, &mut w, now, Duration::from_secs(400));
            assert_eq!(
                w.lines_with_buses(1),
                expected,
                "{d:?} {months} {cash} {:?}",
                brain.take_said()
            );
            if expected == 1 {
                assert_eq!(w.money, cash);
                assert_eq!(w.stations.len(), 2);
            }
        }
    }
}

#[test]
fn stop_pricing_garages_after_two_ordinary_quotes() {
    // Every dry run reaches makeProposalData in the game. Compare at
    // least two usable sites, and keep looking on difficult terrain.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (case, expected) in [("plain", 2), ("dear", 6), ("unpriced", 6)] {
            let mut w = modern_buses();
            travel(&mut w, 0, 2, 210);
            if case == "dear" {
                w.depot_cost = Some(|_| 815_000);
            }
            if case == "unpriced" {
                w.infrastructure = None;
            }
            let mut brain = Brain::new(seat(), "South", d, None);
            brain.set_ai_competition(true);
            play(&mut brain, &mut w, Instant::now(), Duration::from_secs(165));
            let logs = brain.take_said();
            assert_eq!(w.depots.len(), 1, "{d:?} {case} {logs:?}");
            assert_eq!(w.depot_quotes.len(), expected, "{d:?} {case} {logs:?}");
            assert_eq!(w.lines_with_buses(1), 1, "{d:?} {case} {logs:?}");
        }
    }
}

#[test]
fn a_large_truck_needs_enough_work_on_each_leg_of_the_chain() {
    // At 70 km/h one 22-tonne truck can move 36.8 units a year on
    // the outlet. Two can bring in all 33 units from the farm. A truck
    // rated for 80 wins a generic throughput comparison, but at these
    // prices it earns nothing extra on either leg. Do the comparison
    // again when the large truck really is cheaper than two small ones.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (price, running, big, vehicles) in
            [(2_400_000, 400_000, 0, 3), (1_200_000, 200_000, 1, 2)]
        {
            let mut w = new_romney(8_000_000);
            let mut need = w.towns[1].needs[0].clone();
            need.limit = 32;
            w.towns[1].needs = BoundedVec::new(vec![need]).unwrap();
            w.trucks
                .as_mut()
                .unwrap()
                .push(bus("vehicle/truck/bulk.mdl", price, running, 80, 70));
            set_delivery_time(&mut w.industries[0], Some(1_006));
            set_delivery_time(&mut w.industries[1], Some(2_250));
            let mut brain = Brain::new(seat(), "South", d, None);
            play(
                &mut brain,
                &mut w,
                Instant::now(),
                Duration::from_secs(1_300),
            );
            let log = brain.take_said();
            let bulk = w
                .vehicles
                .iter()
                .filter(|v| v.model.as_str() == "vehicle/truck/bulk.mdl")
                .collect::<Vec<_>>();
            assert_eq!(w.lines.len(), 2, "{d:?} {price} {log:?}");
            assert_eq!(
                (bulk.len(), w.vehicles.len()),
                (big, vehicles),
                "{d:?} {price} {log:?}"
            );
            assert!(bulk.iter().all(|v| v.line == Some(w.lines[1].id)));
            assert!(w.lines.iter().all(|l| !l.vehicles.is_empty()));
        }
    }
}

#[test]
fn the_idle_factory_cannot_earn_on_more_than_its_suppliers_bring() {
    // At full capacity this plant needs either 112 or 224 units to
    // produce 112. With 33 grain the second factory can fill less than
    // half of its outlet truck. Same road, fleet, buyer, loan and fees.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (maximum, built) in [(112, true), (224, false)] {
            let mut w = new_romney(0);
            w.offers = vec![offer("Long", 16_000_000, 156, 6)];
            w.industries[0].input_room = BoundedVec::new(vec![maximum]).unwrap();
            let mut b = Brain::new(seat(), "South", d, None);
            b.set_ai_competition(true);
            play_with_clock(
                &mut b,
                &mut w,
                Instant::now(),
                Duration::from_secs(680),
                400,
            );
            let log = b.take_said();
            assert!(w.freight_roads.len() >= 4, "{d:?} {maximum}: {log:?}");
            if built {
                assert_eq!(w.lines.len(), 2, "{d:?} {maximum}: {log:?}");
                assert!(w.lines.iter().all(|l| !l.vehicles.is_empty()));
            } else {
                assert!(
                    w.lines.is_empty()
                        && w.truck_stations.is_empty()
                        && w.depots.is_empty()
                        && w.vehicles.is_empty(),
                    "{d:?} {maximum}: {log:?}"
                );
                assert_eq!(w.money, 16_000_000);
            }
        }
    }
}

pub(super) fn maltby() -> World {
    let mut w = oak_opening();
    w.offers = vec![offer("Medium", 16_000_000, 60, 6)];
    for t in &mut w.towns {
        t.travel = BoundedVec::default();
    }
    w.buses = Some(vec![bus("vehicle/bus/light.mdl", 226_386, 37_731, 8, 50)]);
    for (a, b, n) in [(0, 2, 48), (2, 0, 48), (1, 2, 30), (2, 1, 29)] {
        travel(&mut w, a, b, n);
    }
    w
}

#[test]
fn try_a_paying_intercity_bus_before_a_loss_making_local() {
    // A town loop and the intercity line both need a garage, two
    // kerbs and the same 8-seat bus. An intercity service can cover
    // all those bills and leaves a second affordable branch.
    for case in ["served", "unreachable", "thin", "cash", "clear", "dear"] {
        let mut w = maltby();
        match case {
            "served" => w.towns[1].linked = BoundedVec::new(vec![w.towns[2].id]).unwrap(),
            "unreachable" => {
                w.road_map = Some(|a, b| if a.x > 4_500_000 { None } else { road(a, b) })
            }
            "dear" => w.depot_cost = Some(|_| 2_700_000),
            "thin" => {
                w.towns[1].travel = BoundedVec::default();
                w.towns[2].travel = BoundedVec::default();
                travel(&mut w, 2, 0, 48);
            }
            "cash" => w.offers = vec![offer("Small", 1_000_000, 36, 4)],
            _ => {}
        }
        let mut mind = Brain::new(seat(), "South", AiDifficulty::Easy, None);
        mind.set_ai_competition(true);
        play(&mut mind, &mut w, Instant::now(), Duration::from_secs(680));
        let logs = mind.take_said();
        let routes = w.lines.iter().map(|l| l.name.as_str()).collect::<Vec<_>>();
        let intercity = logs.iter().any(|l| l.contains("plans a bus line between"));
        if case == "clear" {
            assert!(
                intercity && !logs.iter().any(|l| l.contains("plans a bus line in ")),
                "{routes:?} {logs:?}"
            );
            assert_eq!(routes[0], "Oak - Didcot Bus");
            assert_eq!(
                (w.depots.len(), w.stations.len(), w.lines.len()),
                (1, 3, 2),
                "{routes:?} {logs:?}"
            );
            assert_eq!(w.lines[0].stops[0], w.lines[1].stops[0]);
        } else {
            assert!(
                !logs.iter().any(|l| l.contains("found two paying branches"))
                    || matches!(case, "dear" | "unreachable"),
                "{case} {routes:?} {logs:?}"
            );
        }
    }
}

pub(super) fn uneven_branches(people: u32) -> World {
    let mut w = oak_opening();
    for t in &mut w.towns {
        t.travel = BoundedVec::default();
    }
    travel(&mut w, 0, 2, 58);
    travel(&mut w, 2, 0, 58);
    travel(&mut w, 1, 2, people);
    travel(&mut w, 2, 1, people);
    w
}

#[test]
fn a_busier_branch_can_pay_more_of_the_shared_depot() {
    // At nominal fares the stronger route makes about 79k after
    // all the common bills, enough to stay open but too little to
    // recover a 354k bus in 3.5 years. The second branch could
    // cover its bus and stop with some money to spare, but couldn't
    // pay for half a garage. Together they can cover all three stops,
    // a garage and both buses, including the operating bills.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for case in ["both", "thin", "cash", "rival", "detour", "dear"] {
            let mut w = uneven_branches(if case == "thin" { 29 } else { 35 });
            match case {
                "cash" => w.offers = vec![offer("Short", 5_000_000, 48, 4)],
                "rival" => w.towns[1].linked = BoundedVec::new(vec![w.towns[2].id]).unwrap(),
                "detour" => {
                    w.road_map = Some(|a, b| if a.x > 4_500_000 { None } else { road(a, b) })
                }
                "dear" => w.depot_cost = Some(|_| 2_750_000),
                _ => {}
            }
            let mut b = Brain::new(seat(), "South", d, None);
            b.set_ai_competition(true);
            play(&mut b, &mut w, Instant::now(), Duration::from_secs(440));
            let log = b.take_said();
            if case == "both" {
                assert_eq!(
                    (
                        w.depots.len(),
                        w.stations.len(),
                        w.lines.len(),
                        w.vehicles.len()
                    ),
                    (1, 3, 2, 2),
                    "{d:?}: {log:?}"
                );
                assert!(
                    w.lines
                        .iter()
                        .all(|l| l.stops.len() == 2 && l.vehicles.len() == 1)
                );
                assert_eq!(w.lines[0].stops[0], w.lines[1].stops[0]);
                assert_ne!(w.lines[0].stops[1], w.lines[1].stops[1]);
                assert!(
                    w.lines[0].name.as_str().contains("Didcot"),
                    "{d:?}: {log:?}"
                );
            } else {
                assert!(
                    w.depots.is_empty()
                        && w.stations.is_empty()
                        && w.lines.is_empty()
                        && w.vehicles.is_empty(),
                    "{case} {d:?}: {log:?}"
                );
            }
        }
    }
}

/// Two fully populated street replies. Time the planning call only.
/// Performance is measured separately from ordinary pass/fail checks.
#[test]
#[ignore = "dense street survey microbenchmark"]
fn dense_street_survey() {
    for n in [32, tpf3mp_bridge::ai::MAX_AI_STREETS] {
        let mut samples = Vec::new();
        for _ in 0..101 {
            let mut w = modern_buses();
            w.company = Some(1);
            w.money = 8_000_000;
            w.offers.clear();
            travel(&mut w, 0, 2, 188);
            let mut brain = Brain::new(seat(), "South", AiDifficulty::Hard, None);
            let start = Instant::now();
            let mut seen = 0;
            let mut elapsed = Duration::ZERO;
            'survey: for step in 0..1000 {
                let now = start + Duration::from_secs(step);
                if let Some(Out::Ask(q)) = brain.poll(now, 100) {
                    if let AiQuestion::Streets { at, .. } = q {
                        let centre = P::of(at);
                        let mut edges = Vec::new();
                        for i in 0..u32::try_from(n).unwrap() {
                            let x = centre.x + (f64::from(i % 4) - 1.5) * 100.0;
                            let y = centre.y + (f64::from(i / 4) - 39.5) * 4.0;
                            edges.push(street(pos(x - 50.0, y), pos(x + 50.0, y)));
                        }
                        edges.sort_by(|a, b| {
                            P::of(a.mid)
                                .flat_distance(centre)
                                .total_cmp(&P::of(b.mid).flat_distance(centre))
                        });
                        let reply = AiAnswer::Streets(BoundedVec::new(edges).unwrap());
                        let before = Instant::now();
                        let result = brain.answered(Ok(reply), now);
                        elapsed += before.elapsed();
                        assert!(result.is_none());
                        seen += 1;
                        if seen == 2 {
                            break 'survey;
                        }
                    } else {
                        let reply = w.answer(&q);
                        let _ = brain.answered(Ok(reply), now);
                    }
                }
            }
            assert_eq!(seen, 2, "{:?}", brain.take_said());
            samples.push(elapsed.as_nanos());
        }
        samples.sort_unstable();
        println!(
            "streets {n} two replies median {} ns p95 {} ns",
            samples[50], samples[95]
        );
    }
}

fn skewed_hub() -> World {
    let mut w = modern_buses();
    w.offers = vec![offer("Long", 8_000_000, 144, 5)];
    for t in &mut w.towns {
        t.local_travel = Some([6, 4]);
    }
    for (i, a, b) in [(0, 58, 58), (1, 41, 40), (3, 59, 60)] {
        travel(&mut w, i, 2, a);
        travel(&mut w, 2, i, b);
    }
    w.road_map = Some(|a, b| {
        if a.x > 4_500_000 || b.x > 4_500_000 {
            Some(11_000)
        } else {
            road(a, b)
        }
    });
    w
}

#[test]
fn try_another_branch_when_a_detour_consumes_the_common_garage_budget() {
    // All three branches can pay their own running bills. Didcot and
    // Ely look strongest, but an 11 km road leaves too little for the
    // common garage. Didcot and Ash can still pay for one together.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = skewed_hub();
        let mut b = Brain::new(seat(), "South", d, None);
        b.set_ai_competition(true);
        play(&mut b, &mut w, Instant::now(), Duration::from_secs(350));
        let said = b.take_said();
        let routes = w.lines.iter().map(|l| l.name.as_str()).collect::<Vec<_>>();
        assert_eq!(
            routes.get(..2),
            Some(["Oak - Didcot Bus", "Oak - Ash Bus"].as_slice()),
            "{d:?} {routes:?} {said:?}"
        );
        assert_eq!(w.lines[0].stops[0], w.lines[1].stops[0]);
        assert_eq!(w.depots.len(), 1);
        assert!(w.lines[..2].iter().all(|l| l.vehicles.len() == 1));
        assert!(
            w.bus_roads.len() < 25,
            "{d:?}: {} path lookups",
            w.bus_roads.len()
        );
    }
}

#[test]
fn a_new_road_can_reopen_a_rejected_branch_at_high_speed() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = skewed_hub();
        w.towns.truncate(3);
        w.towns[2].travel =
            BoundedVec::new(w.towns[2].travel.iter().copied().take(2).collect()).unwrap();
        let mut b = Brain::new(seat(), "South", d, None);
        b.set_ai_competition(true);
        let at = play_with_clock(
            &mut b,
            &mut w,
            Instant::now(),
            Duration::from_secs(70),
            1600,
        );
        assert!(
            w.lines.is_empty() && w.stations.is_empty() && w.depots.is_empty(),
            "{d:?}: {:?}",
            b.take_said()
        );
        assert_eq!(
            w.bus_roads.len(),
            4,
            "{d:?}: don't repeat a failed pair on every survey"
        );
        w.road_map = Some(road);
        play_with_clock(&mut b, &mut w, at, Duration::from_secs(310), 1600);
        assert_eq!(
            (w.lines.len(), w.depots.len(), w.stations.len()),
            (2, 1, 3),
            "{d:?}: {:?}",
            b.take_said()
        );
        assert!(w.bus_roads.len() >= 8);
    }
}

#[test]
fn easy_can_reach_a_new_town_beyond_its_second_line_from_one_depot() {
    for case in ["near", "blocked", "expensive", "rival"] {
        let mut w = modern_buses();
        w.offers = vec![offer("Medium", 16_000_000, 120, 6)];
        for t in &mut w.towns {
            t.local_travel = Some([6, 4]);
        }
        w.towns[2].buildings = 500;
        travel(&mut w, 0, 2, 157);
        travel(&mut w, 2, 3, 155);
        let mut b = Brain::new(seat(), "South", AiDifficulty::Easy, None);
        b.set_ai_competition(true);
        let now = play(&mut b, &mut w, Instant::now(), Duration::from_secs(680));
        assert_eq!(
            (w.depots.len(), w.lines.len()),
            (1, 2),
            "{case}: {:?}",
            b.take_said()
        );
        for v in &mut w.vehicles {
            v.age = 18;
            v.worn = 12;
        }
        for l in &mut w.lines {
            l.profit = 200_000;
            l.income = Some(259_065);
            l.recent = Some(45_000);
            l.load = 42;
            l.round = 610;
        }
        // The extra link pays from an existing garage. The higher
        // demand could pay for another garage too, but a failed drive
        // must not issue that larger order as a substitute on credit.
        travel(&mut w, 3, 1, if case == "expensive" { 220 } else { 118 });
        let garage = w.depots[0].at;
        let entrance = w.depots[0].entrance.unwrap_or(garage);
        if matches!(case, "blocked" | "expensive") {
            w.no_road_from = Some(entrance);
        }
        if case == "rival" {
            w.towns[1].linked = BoundedVec::new(vec![w.towns[3].id]).unwrap();
        }
        w.bus_roads.clear();
        play(&mut b, &mut w, now, Duration::from_secs(480));
        let routes = w.lines.iter().map(|l| l.name.as_str()).collect::<Vec<_>>();
        let says = b.take_said();
        assert_eq!(w.depots.len(), 1, "{case} {routes:?} {says:?}");
        if case == "near" {
            assert_eq!(
                routes.get(2),
                Some(&"Ash - Ely Bus"),
                "{case} {routes:?} {says:?}"
            );
            assert!(w.bus_roads.contains(&(entrance, w.towns[3].pos)));
            assert_eq!(w.lines[1].stops[1], w.lines[2].stops[0]);
            assert_eq!(w.stations.len(), 4);
            let orders = w
                .actions
                .iter()
                .filter_map(|(_, a)| match a {
                    Action::BuyVehicle(p) => Some(p.depot.at),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(orders, vec![garage; 3]);
        } else {
            assert_eq!(
                (w.lines.len(), w.stations.len()),
                (2, 3),
                "{case} {routes:?} {says:?}"
            );
        }
    }
}

#[test]
fn a_proven_garage_can_compete_for_unmet_demand_with_one_direct_bus() {
    // Measured on WinterLynx in 1985. Price the *unserved* portion
    // of each corridor at the usual regional and express discounts.
    // These are synthetic street grids and a paid-off freight company.
    for (d, metres, public) in [
        (AiDifficulty::Normal, 2618, [(169, 13), (121, 39)]),
        (AiDifficulty::Hard, 2921, [(94, 22), (93, 14)]),
    ] {
        for case in [
            "plain", "two", "fresh", "no_depot", "detour", "quiet", "reserve", "lost", "isolated",
            "fees", "cautious", "easy",
        ] {
            let mut w = modern_buses();
            w.year = 1985;
            w.towns.truncate(1);
            add_town(&mut w, metres, 0, "Terminus");
            w.offers.clear();
            w.buses = Some(vec![bus("vehicle/bus/light.mdl", 226_386, 37_731, 8, 50)]);
            w.infrastructure = Some(AiInfrastructure {
                annual: 96_000,
                construction_scale: 3200,
                maintenance_scale: if case == "fees" { 6400 } else { 3200 },
            });
            for (i, (people, riding)) in public.into_iter().enumerate() {
                let to = w.towns[1 - i].id;
                w.towns[i].local_travel = Some([6, 4]);
                w.towns[i].travel = BoundedVec::new(vec![AiTravel {
                    to,
                    people: if case == "quiet" { 60 } else { people },
                    riding: if case == "fresh" { 0 } else { riding },
                    services: if i == 1 && case == "two" { 2 } else { 1 },
                }])
                .unwrap();
            }
            w.money = 4_000_000;
            an_earning_line(&mut w);
            w.lines[0].name = Text::lossy("Coast Farm vegetables");
            w.lines[0].round = 760;
            w.vehicles[0].model = Text::lossy("vehicle/truck/large.mdl");
            w.vehicles[0].age = 48;
            w.vehicles[0].worn = 27;
            let at = pos(-200.0, 100.0);
            if case != "no_depot" {
                w.depots.push(AiDepot {
                    at,
                    entrance: Some(at),
                    connected: true,
                    file: Text::lossy(ROAD_DEPOT),
                });
            }
            w.road_map = Some(if metres == 2618 {
                |a: Pos, b: Pos| {
                    if a.x == -200_000 {
                        road(a, b)
                    } else {
                        Some(if a.x < b.x { 3238 } else { 3253 })
                    }
                }
            } else {
                |a: Pos, b: Pos| {
                    if a.x == -200_000 {
                        road(a, b)
                    } else {
                        Some(if a.x < b.x { 3494 } else { 3491 })
                    }
                }
            });
            let difficulty = match case {
                "reserve" => {
                    w.money = 650_000;
                    d
                }
                "lost" => {
                    w.lines[0].profit = 70_000;
                    d
                }
                "isolated" => {
                    w.no_road_from = Some(at);
                    d
                }
                "detour" => {
                    w.road_map = Some(|a, b| {
                        if a.x == -200_000 {
                            road(a, b)
                        } else {
                            Some(12_000)
                        }
                    });
                    d
                }
                "cautious" if d == AiDifficulty::Normal => continue,
                "cautious" => AiDifficulty::Normal,
                "easy" => AiDifficulty::Easy,
                _ => d,
            };
            let mut b = Brain::new(seat(), "South", difficulty, None);
            b.set_ai_competition(true);
            play(&mut b, &mut w, Instant::now(), Duration::from_secs(620));
            let more = usize::from(case == "plain");
            assert_eq!(
                (
                    w.lines.len(),
                    w.stations.len(),
                    w.vehicles.len(),
                    w.depots.len()
                ),
                (
                    1 + more,
                    1 + 2 * more,
                    1 + more,
                    usize::from(case != "no_depot")
                ),
                "{d:?} {case} {:?}",
                b.take_said()
            );
            if more != 0 {
                assert_eq!(w.lines[1].stops.len(), 2);
                assert!(w.lines[1].name.as_str().contains("Terminus"));
            }
        }
    }
}

#[test]
fn road_checks_follow_the_room_clock_but_actions_keep_their_wall_time_gap() {
    // At 1x a bad detour used to sit out the entire real 15 minutes
    // even after the room went to 16x (almost ten game years).
    // Slowing a fast survey down must not repeat all its calls early.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for starting_speed in [100, 1600] {
            let mut w = skewed_hub();
            w.towns.truncate(3);
            w.towns[2].travel =
                BoundedVec::new(w.towns[2].travel.iter().copied().take(2).collect()).unwrap();
            let mut b = Brain::new(seat(), "South", d, None);
            b.set_ai_competition(true);
            let start = Instant::now();
            let at = play_with_clock(
                &mut b,
                &mut w,
                start,
                Duration::from_secs(40),
                starting_speed,
            );
            assert_eq!(
                w.bus_roads.len(),
                4,
                "{d:?} {starting_speed}: {:?}",
                b.take_said()
            );
            w.road_map = Some(road);
            let slow = play_with_clock(&mut b, &mut w, at, Duration::from_secs(200), 100);
            assert_eq!(
                w.bus_roads.len(),
                4,
                "{d:?} {starting_speed}: no new survey after less than a year"
            );
            let pause = play_with_clock(&mut b, &mut w, slow, Duration::from_secs(15), 0);
            play_with_clock(&mut b, &mut w, pause, Duration::from_secs(235), 1600);
            assert_eq!(
                (w.lines.len(), w.depots.len(), w.stations.len()),
                (2, 1, 3),
                "{d:?} {starting_speed}: {:?}",
                b.take_said()
            );
            let gap = Duration::from_secs(if d == AiDifficulty::Normal { 5 } else { 1 });
            assert!(
                w.actions
                    .windows(2)
                    .all(|a| a[1].0.duration_since(a[0].0) >= gap)
            );
        }
    }
}

#[test]
fn sustained_one_way_queues_can_fund_one_more_departure() {
    // At HarborMoss a two-stop line had 40+ passengers waiting
    // but averaged 65% over both directions. Keep a single queued
    // busload in the forecast, with empty seats already on the way.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for case in [
            "busy", "clearing", "short", "poor", "small", "cool", "weak", "new", "swap", "missing",
            "changed", "unknown", "town", "new_year",
        ] {
            let (mut mind, mut w, mut now) = local_opening(d);
            let l = &mut w.lines[0];
            l.round = 610;
            l.waiting = 27;
            l.recent = Some(120_000);
            l.load = 100;
            now = play(&mut mind, &mut w, now, Duration::from_secs(180));
            assert_eq!(w.vehicles.len(), 2, "{d:?}: {:?}", mind.take_said());
            w.vehicles[1].age = 12;
            w.vehicles[1].worn = 8;
            let l = &mut w.lines[0];
            l.waiting = 31;
            l.load = 65;
            match case {
                "short" => l.round = 1_100,
                "poor" => w.money = 265_000,
                "small" => l.waiting = 12,
                "cool" => l.load = 42,
                "weak" => l.recent = Some(-5_000),
                "unknown" => l.income = None,
                "missing" => w.vehicles[1].model = Text::lossy("vehicle/bus/past.mdl"),
                "town" => {
                    w.stations[1].pos = Pos {
                        x: w.stations[0].pos.x + 100_000,
                        ..w.stations[0].pos
                    }
                }
                _ => {}
            }
            now = play(&mut mind, &mut w, now, Duration::from_secs(320));
            assert_eq!(w.vehicles.len(), 2, "one observation: {d:?} {case}");
            if case == "new_year" {
                w.year += 1;
            }
            // An age is in whole months. The previous look might
            // have been just before a month's end.
            for v in &mut w.vehicles {
                v.age += 6;
            }
            now = play(&mut mind, &mut w, now, Duration::from_secs(250));
            assert_eq!(w.vehicles.len(), 2, "under a round: {d:?} {case}");
            for v in &mut w.vehicles {
                v.age += 6;
            }
            match case {
                "clearing" => w.lines[0].waiting = 22,
                "new" => w.vehicles[1].age = 9,
                "swap" => {
                    let id = VehicleId(99991);
                    w.vehicles[1].id = id;
                    let first = w.lines[0].vehicles[0];
                    w.lines[0].vehicles = BoundedVec::new(vec![first, id]).unwrap();
                }
                "changed" => {
                    let l = &mut w.lines[0];
                    l.stops = BoundedVec::new(vec![l.stops[1], l.stops[0]]).unwrap();
                }
                _ => {}
            }
            play(&mut mind, &mut w, now, Duration::from_secs(420));
            let expected = if matches!(case, "busy" | "new_year") {
                3
            } else {
                2
            };
            assert_eq!(
                w.vehicles.len(),
                expected,
                "{d:?} {case}: {:?}",
                mind.take_said()
            );
            assert!(w.vehicles.iter().all(|v| v.line == Some(w.lines[0].id)));
        }
    }
}

#[test]
fn the_factory_forecast_only_counts_the_input_trucks_it_can_fund() {
    // At 70 km/h one truck brings 23.9 of the farm's 33 units a
    // year. The second fits the longer dispatch interval but costs
    // another 779,658. The nine-year loan only works with both.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (amount, months, trucks) in [
            (4_150_000, 108, 0),
            (5_800_000, 108, 3),
            (4_150_000, 216, 2),
        ] {
            let mut w = new_romney(0);
            w.offers = vec![offer("Medium", amount, months, 5)];
            set_delivery_time(&mut w.industries[0], Some(1_006));
            set_delivery_time(&mut w.industries[1], Some(2_250));
            let mut b = Brain::new(seat(), "South", d, None);
            b.set_ai_competition(true);
            play_with_clock(
                &mut b,
                &mut w,
                Instant::now(),
                Duration::from_secs(920),
                400,
            );
            let log = b.take_said();
            assert_eq!(w.loans_taken, 1);
            assert!(
                w.freight_roads.len() >= 4,
                "{d:?} {amount} {months} {log:?}"
            );
            let open = usize::from(trucks != 0);
            assert_eq!(
                (
                    w.vehicles.len(),
                    w.lines.len(),
                    w.truck_stations.len(),
                    w.depots.len()
                ),
                (trucks, 2 * open, open, 2 * open),
                "{d:?} {amount} {months}: {log:?}"
            );
            assert!(w.lines.iter().all(|l| !l.vehicles.is_empty()));
            if trucks == 0 {
                assert_eq!(w.money, amount);
            }
        }
    }
}

#[test]
fn let_a_loaded_truck_finish_even_when_the_previous_sale_was_too_small() {
    // At Swanscombe the truck reached 100% after its first sale of
    // 63,365. The year still showed a loss and the quarter went red
    // while it was carrying the next load. An outstanding sale must
    // settle, but a repeating small receipt cannot defer closure forever.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for paid in [true, false] {
            let truck = bus("vehicle/truck/large.mdl", 779_658, 129_943, 22, 70);
            let mut w = daventry(5_000_000, vec![truck], 3200, |_| 350_000);
            let mut b = Brain::new(seat(), "South", d, None);
            let mut t = play(&mut b, &mut w, Instant::now(), Duration::from_secs(650));
            let id = w.lines[0].id;
            let first = w.lines[0].vehicles[0];
            for (age, load, recent) in [
                (47, 1, 35_831),
                (49, 45, -30_949),
                (49, 91, -33_084),
                (49, 100, -27_748),
                (50, 100, -27_108),
                (51, 1, -29_882),
                (52, 1, -29_882),
                (60, 65, -32_016),
            ] {
                let v = w.vehicles.iter_mut().find(|x| x.id == first).unwrap();
                v.age = age;
                v.worn = 27;
                let l = w.lines.iter_mut().find(|l| l.id == id).unwrap();
                l.round = 945;
                l.load = load;
                l.waiting = 0;
                let arrived = paid && age >= 52;
                l.income = Some(if arrived { 212_890 } else { 63_365 });
                l.profit = if arrived { 91_867 } else { -57_658 };
                l.recent = Some(if arrived { 121_579 } else { recent });
                t = play(&mut b, &mut w, t, Duration::from_secs(260));
                assert_eq!(
                    w.lines
                        .iter()
                        .any(|l| l.id == id && l.vehicles.contains(&first)),
                    age < 60 || paid,
                    "{d:?} paid={paid} age={age} load={load} {:?}",
                    b.take_said()
                );
            }
        }
    }
}

#[test]
fn the_first_partial_sale_buys_one_round_even_if_the_books_turn_over_again() {
    // At Moretonhampstead the second load was already at 55% on
    // the first statement showing a sale. Do not lose that delivery
    // to the previous clock or start a new one for every receipt.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let truck = bus("vehicle/truck/large.mdl", 779_658, 129_943, 22, 70);
        let mut w = daventry(5_000_000, vec![truck], 3200, |_| 350_000);
        let mut brain = Brain::new(seat(), "South", d, None);
        let mut now = play(&mut brain, &mut w, Instant::now(), Duration::from_secs(650));
        let id = w.lines[0].id;
        let first = w.lines[0].vehicles[0];
        for (age, load, fares, recent) in [
            (40, 45, 0, -31_164),
            (46, 14, 0, -29_242),
            (47, 55, 34_747, 8_706),
            (50, 55, 34_747, -29_028),
            (52, 1, 48_570, -9_869),
            (54, 55, 0, -30_000),
            (55, 83, 21_490, -9_710),
            (56, 83, 22_060, -9_320),
        ] {
            let v = w.vehicles.iter_mut().find(|x| x.id == first).unwrap();
            v.age = age;
            v.worn = 27;
            let l = w.lines.iter_mut().find(|l| l.id == id).unwrap();
            l.round = 945;
            l.load = load;
            l.waiting = 0;
            l.income = Some(fares);
            l.profit = fares - 121_666;
            l.recent = Some(recent);
            now = play(&mut brain, &mut w, now, Duration::from_secs(200));
            assert_eq!(
                w.lines
                    .iter()
                    .any(|l| l.id == id && l.vehicles.contains(&first)),
                age < 56,
                "{d:?} month {age} {:?}",
                brain.take_said()
            );
        }
    }
}

#[test]
fn give_a_worn_out_bus_more_seats_only_for_a_persistent_paying_queue() {
    // At Maltby the three buses carried 30 passengers with 42 and
    // 44 more waiting. By renewal time the original bus was off sale.
    // The usual replacement wins on cost or speed per dollar, but
    // another ten occupied seats on just one leg pay for the upgrade.
    for d in [AiDifficulty::Easy, AiDifficulty::Normal, AiDifficulty::Hard] {
        let cap = tpf3mp_ai::Profile::of(d).buses_most;
        for case in [
            "busy",
            "retired",
            "short",
            "thin",
            "fading",
            "few",
            "unpriced",
            "low fares",
            "loss",
            "money",
            "slow",
            "local",
            "unknown",
            "costly",
            "idle",
            "new bus",
        ] {
            let (mut mind, mut w, mut now) = local_opening(d);
            let id = w.vehicles[0].id;
            let l = &mut w.lines[0];
            w.stations[0].pos = pos(0., 0.);
            w.stations[1].pos = pos(if case == "local" { 450. } else { 2725. }, 0.);
            l.round = 577;
            l.waiting = 84;
            l.load = 100;
            let n = i64::from(cap);
            l.income = Some(454_000 * n);
            l.profit = 390_000 * n;
            l.recent = Some(92_000 * n);
            w.vehicles[0].age = 165;
            w.vehicles[0].worn = 87;
            for i in 1..cap {
                let mut v = w.vehicles[0].clone();
                v.id = VehicleId(72_000 + u32::from(i));
                v.worn = 32;
                v.age = 58;
                w.vehicles.push(v);
            }
            l.vehicles = BoundedVec::new(w.vehicles.iter().map(|v| v.id).collect()).unwrap();
            let base = if case == "retired" {
                "vehicle/bus/express.mdl"
            } else {
                "vehicle/bus/1960.mdl"
            };
            let big = "vehicle/bus/large.mdl";
            let models = w.buses.as_mut().unwrap();
            if case == "retired" {
                models.clear();
                models.push(bus(base, 354_390, 59_065, 10, 70));
            }
            models.push(bus(
                big,
                if case == "costly" { 1_800_000 } else { 734_160 },
                122_360,
                20,
                if case == "slow" { 65 } else { 70 },
            ));
            w.money = 7_000_000;
            // Do not remember a small queue forever as demand grows.
            w.lines[0].waiting = 4;
            now = play(&mut mind, &mut w, now, Duration::from_secs(360));
            w.lines[0].waiting = 84;
            now = play(&mut mind, &mut w, now, Duration::from_secs(460));
            assert!(w.replaced.is_empty(), "{d:?} {case}");
            w.year += 1;
            for v in &mut w.vehicles {
                v.age += if case == "short" { 5 } else { 16 };
            }
            w.vehicles[0].worn = 100;
            let l = &mut w.lines[0];
            l.waiting = 86;
            match case {
                "thin" => l.load = 66,
                "fading" => l.waiting = 22,
                "few" => l.waiting = 8,
                "unpriced" => l.income = None,
                "low fares" => {
                    l.income = Some(135_000 * n);
                    l.profit = 75_000 * n;
                }
                "loss" => l.recent = Some(-1),
                "money" => w.money = 618_000,
                "unknown" => w.vehicles[1].model = Text::lossy("vehicle/bus/missing.mdl"),
                "idle" => w.vehicles[1].idle = true,
                "new bus" => w.vehicles[1].age = 1,
                _ => {}
            }
            play(&mut mind, &mut w, now, Duration::from_secs(560));
            let expected = if matches!(case, "busy" | "retired") {
                big
            } else {
                base
            };
            assert_eq!(w.replaced, [id], "{d:?} {case} {:?}", mind.take_said());
            assert_eq!(w.vehicles.len(), usize::from(cap));
            assert_eq!(
                w.vehicles[0].model.as_str(),
                expected,
                "{d:?} {case} {:?}",
                mind.take_said()
            );
        }
    }
}

#[test]
fn idle_factory_must_cover_both_garages_even_with_a_paid_off_bank() {
    // At Appleby the pit offered 32 clay 1,719 m away and the
    // brickworks was 1,704 m from the buyer. Even if all 32 were
    // carried both ways, 416,237 cannot cover two 129,943 trucks
    // plus two 96,000 garages and the 35,200 terminal. A winding
    // road can only make it worse. Longer paying hauls still open.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for case in ["short", "winding", "earns"] {
            let mut w = new_romney(8_000_000);
            if case != "earns" {
                w.industries[0].pos = pos(3296., 0.);
                w.industries[1] = industry("Pit", 1577., 0., &[], &[(GRAIN, 32)]);
                for x in 30..37 {
                    w.streets.push(street(
                        pos(f64::from(x) * 100., 0.),
                        pos(f64::from(x + 1) * 100., 0.),
                    ));
                }
                w.road_map = if case == "winding" {
                    Some(|a, b| {
                        Some(if a.x < 2_000_000 || b.x < 2_000_000 {
                            7200
                        } else {
                            2150
                        })
                    })
                } else {
                    Some(|_, _| Some(1722))
                };
            }
            let mut brain = Brain::new(seat(), "South", d, None);
            play(
                &mut brain,
                &mut w,
                Instant::now(),
                Duration::from_secs(1300),
            );
            let log = brain.take_said();
            assert!(w.freight_roads.len() >= 4, "{d:?} {case} {log:?}");
            if case == "earns" {
                assert_eq!(w.lines.len(), 2, "{d:?} {log:?}");
                assert!(w.lines.iter().all(|l| !l.vehicles.is_empty()));
            } else {
                assert!(
                    w.lines.is_empty()
                        && w.truck_stations.is_empty()
                        && w.depots.is_empty()
                        && w.vehicles.is_empty(),
                    "{d:?} {case} {log:?}"
                );
                assert_eq!(w.money, 8_000_000);
            }
        }
    }
}

#[test]
fn try_a_second_supplier_before_giving_up_a_customers_factory() {
    // At Appleby, offering the same buyer the same input again
    // costs time and cannot change the margin. A farther quarry
    // brings enough haulage income to pay for both sides.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let mut w = new_romney(8_000_000);
        w.industries[0].pos = pos(3296., 0.);
        w.industries[1] = industry("Near pit", 1577., 0., &[], &[(GRAIN, 32)]);
        w.industries
            .push(industry("Far pit", -2_604., 0., &[], &[(GRAIN, 33)]));
        for x in (30..37).chain(-29..-23) {
            w.streets.push(street(
                pos(f64::from(x) * 100., 0.),
                pos(f64::from(x + 1) * 100., 0.),
            ));
        }
        w.road_map = Some(|a, b| Some(if a.x < 0 || b.x < 0 { 5900 } else { 1722 }));
        let mut brain = Brain::new(seat(), "South", d, None);
        play(
            &mut brain,
            &mut w,
            Instant::now(),
            Duration::from_secs(1100),
        );
        let log = brain.take_said();
        assert_eq!(w.lines.len(), 2, "{d:?} {log:?}");
        assert!(
            w.lines.iter().any(|l| l.name.as_str().contains("Far pit")),
            "{d:?} {log:?}"
        );
        assert!(w.lines.iter().all(|l| !l.vehicles.is_empty()));
        assert_eq!(w.truck_stations.len(), 1);
        assert!(w.depots.iter().all(|g| g.at.x < 0 || g.at.x > 2_500_000));
    }
}

fn spring_credit() -> World {
    let mut w = modern_buses();
    // SpruceVale. On the short loan the payment was 300,000,
    // the longer loan 197,065 despite lending more than twice as much.
    w.offers = vec![
        offer("Small", 50_000_000, 192, 12),
        offer("Medium", 47_000_000, 192, 10),
        offer("Large", 49_000_000, 276, 11),
        offer("ExtraLarge", 20_000_000, 72, 8),
    ];
    w.year = 1960;
    w.infrastructure.as_mut().unwrap().maintenance_scale = 3200;
    w.infrastructure.as_mut().unwrap().construction_scale = 3200;
    add_town(&mut w, 1_000, 5_100, "North");
    add_town(&mut w, 3_800, 5_100, "South");
    for (a, b) in [(0, 2), (1, 3), (4, 5)] {
        travel(&mut w, a, b, 175);
    }
    w
}

#[test]
fn an_easy_start_needs_spare_markets_before_signing_for_twenty_three_years() {
    for case in [
        "independent",
        "ordinary",
        "missing",
        "shared",
        "rival",
        "sparse",
        "fees",
        "solo",
        "unknown",
        "early",
    ] {
        let mut w = spring_credit();
        let mut b = Brain::new(seat(), "South", AiDifficulty::Easy, None);
        b.set_ai_competition(case != "solo");
        match case {
            "missing" => w.towns[5].centres = BoundedVec::default(),
            "shared" => {
                w.towns[4].travel = BoundedVec::default();
                travel(&mut w, 2, 4, 175);
                travel(&mut w, 2, 5, 175);
            }
            "rival" => w.towns[4].linked = BoundedVec::new(vec![w.towns[5].id]).unwrap(),
            "sparse" => {
                w.towns[4].travel = BoundedVec::default();
                travel(&mut w, 4, 5, 8);
            }
            "fees" => w.infrastructure.as_mut().unwrap().maintenance_scale = 15_000,
            "unknown" => w.infrastructure = None,
            "early" => w.offers[2] = offer("Large", 49_000_000, 216, 12),
            _ => {}
        }
        let speed = if case == "ordinary" { 100 } else { 400 };
        let now = play_with_clock(
            &mut b,
            &mut w,
            Instant::now(),
            Duration::from_secs(30),
            speed,
        );
        let log = b.take_said();
        assert_eq!(w.loans_taken, 1, "{case} {log:?}");
        let amount = if matches!(case, "independent" | "ordinary") {
            49_000_000
        } else {
            20_000_000
        };
        assert_eq!(w.money, amount, "{case} {log:?}");
        if matches!(case, "independent" | "ordinary") {
            let after = play_with_clock(&mut b, &mut w, now, Duration::from_secs(430), speed);
            if speed == 100 {
                // At ordinary speed the interval between surveys is
                // 240 s instead of 60. The second depot is built.
                assert_eq!(w.depots.len(), 2, "{:?}", b.take_said());
                play(&mut b, &mut w, after, Duration::from_secs(180));
            }
            assert_eq!(w.lines_with_buses(1), 2, "{:?}", b.take_said());
            assert_eq!(w.depots.len(), 2);
            assert!(
                w.actions
                    .windows(2)
                    .all(|p| p[1].0.duration_since(p[0].0) >= Duration::from_secs(20))
            );
        }
    }
}

#[test]
fn an_overdrawn_operator_monitors_receipts_without_requesting_unspendable_quotes() {
    // At SpruceVale an uncovered company asked for new vehicle prices,
    // cargo, towns and routes for years when its balance was negative.
    // Sales and payment checks remain possible on every look.
    for d in [AiDifficulty::Easy, AiDifficulty::Normal, AiDifficulty::Hard] {
        for busy in [true, false] {
            let (mut mind, mut w, mut now) = local_opening(d);
            w.year += 1;
            w.money = -3_800_000;
            w.lines[0].load = if busy { 100 } else { 60 };
            w.lines[0].waiting = if busy { 38 } else { 0 };
            w.lines[0].round = 610;
            let bus = w.vehicles[0].id;
            if busy {
                w.vehicles[0].worn = 100;
                w.vehicles[0].age = 185;
            }
            let end = now + Duration::from_secs(620);
            let mut looks = 0;
            while now < end {
                while let Some(out) = mind.poll(now, 1600) {
                    let Out::Ask(q) = out else {
                        panic!("no money to spend");
                    };
                    assert!(
                        matches!(q, AiQuestion::Company),
                        "{d:?} {q:?} {:?}",
                        mind.take_said()
                    );
                    looks += 1;
                    assert!(mind.answered(Ok(w.answer(&q)), now).is_none());
                }
                now += STEP;
            }
            assert!(looks >= 3 && w.actions.is_empty());
            assert!(
                !mind
                    .take_said()
                    .iter()
                    .any(|m| m.starts_with("adds a vehicle"))
            );
            w.money = 4_000_000;
            play(&mut mind, &mut w, now, Duration::from_secs(320));
            if busy {
                assert_eq!(w.replaced, [bus], "{d:?} {:?}", mind.take_said());
            }
        }
    }
}

#[test]
fn reprice_spare_markets_if_the_bank_or_bills_change_during_the_survey() {
    for case in ["bills", "withdrawn", "unchanged"] {
        let mut w = spring_credit();
        let mut b = Brain::new(seat(), "South", AiDifficulty::Easy, None);
        b.set_ai_competition(true);
        let mut now = Instant::now();
        let end = now + Duration::from_secs(30);
        let mut seen = false;
        while now < end && w.loans_taken == 0 {
            while let Some(out) = b.poll(now, 400) {
                let reply = match out {
                    Out::Ask(q) => {
                        let a = w.answer(&q);
                        if matches!(q, AiQuestion::Towns) && w.loans_taken == 0 {
                            assert!(!seen);
                            seen = true;
                            match case {
                                "bills" => {
                                    w.infrastructure.as_mut().unwrap().maintenance_scale = 15_000
                                }
                                "withdrawn" => w.offers = vec![offer("Medium", 12_000_000, 96, 7)],
                                _ => {}
                            }
                        }
                        b.answered(Ok(a), now)
                    }
                    action => Some(action),
                };
                if let Some(Out::Act(order)) = reply {
                    w.apply(now, Action::from_payload(&order).unwrap());
                    if w.loans_taken > 0 {
                        break;
                    }
                }
            }
            now += STEP;
        }
        let expected = match case {
            "withdrawn" => 12_000_000,
            "unchanged" => 49_000_000,
            _ => 20_000_000,
        };
        assert!(seen);
        assert_eq!(w.loans_taken, 1);
        assert_eq!(w.money, expected, "{case} {:?}", b.take_said());
    }
}

#[test]
fn wait_for_a_replacement_budget_without_pricing_the_same_bus_at_every_look() {
    for d in [AiDifficulty::Easy, AiDifficulty::Normal, AiDifficulty::Hard] {
        for event in ["cash", "year", "offer"] {
            let (mut mind, mut w, mut now) = local_opening(d);
            w.money = 120_000;
            w.vehicles[0].worn = 104;
            w.vehicles[0].age = 201;
            w.lines[0].round = 502;
            let bus = w.vehicles[0].id;
            let mut looks = 0;
            let mut prices = 0;
            let end = now + Duration::from_secs(125);
            mind.take_said();
            while now < end {
                while let Some(out) = mind.poll(now, 1600) {
                    let Out::Ask(q) = out else {
                        panic!("no replacement money");
                    };
                    match q {
                        AiQuestion::Company => looks += 1,
                        AiQuestion::Models { .. } => prices += 1,
                        _ => panic!("{q:?}"),
                    }
                    assert!(mind.answered(Ok(w.answer(&q)), now).is_none());
                }
                now += STEP;
            }
            assert!(looks >= 2 && w.actions.is_empty(), "{d:?} {looks}");
            assert_eq!(prices, 1, "{d:?} {looks} looks");
            assert_eq!(
                mind.take_said()
                    .iter()
                    .filter(|s| s.starts_with("waits for money to replace"))
                    .count(),
                1
            );
            // Recover as soon as cash arrives or a new year makes a cheaper
            // model available. Mid-year price changes merit another look too.
            if event == "cash" {
                w.money = 970_000;
            } else {
                if event == "year" {
                    w.year += 1;
                }
                w.buses.as_mut().unwrap()[0].price = 45_000;
            }
            let wait = if event == "offer" { 230 } else { 55 };
            play_with_clock(&mut mind, &mut w, now, Duration::from_secs(wait), 1600);
            assert_eq!(w.replaced, [bus], "{d:?} {event} {:?}", mind.take_said());
        }
    }
}

#[test]
fn an_outlet_truck_needs_cargo_even_when_the_town_would_take_twice_as_much() {
    // At 70 km/h a single 22-tonne truck can move 36.8 units
    // each year. Demand is 66 and the plant is rated for 112, but
    // a one-to-one recipe can only supply what the farm produces.
    // The 80-tonne model costs less than two smaller trucks.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (grain, expected) in [(33, "large"), (66, "bulk")] {
            let mut w = new_romney(8_000_000);
            let mut supply = w.industries[1].outputs[0].clone();
            supply.per_year = grain;
            supply.most = grain;
            w.industries[1].outputs = BoundedVec::new(vec![supply]).unwrap();
            w.trucks.as_mut().unwrap().push(bus(
                "vehicle/truck/bulk.mdl",
                1_200_000,
                200_000,
                80,
                70,
            ));
            set_delivery_time(&mut w.industries[0], Some(1_006));
            set_delivery_time(&mut w.industries[1], Some(2_250));
            let mut brain = Brain::new(seat(), "South", d, None);
            play(
                &mut brain,
                &mut w,
                Instant::now(),
                Duration::from_secs(1300),
            );
            let log = brain.take_said();
            assert_eq!(w.lines.len(), 2, "{d:?} {grain} {log:?}");
            let assigned = |id| {
                w.vehicles
                    .iter()
                    .filter(|v| v.line == Some(id))
                    .map(|v| v.model.as_str())
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                assigned(w.lines[0].id),
                [format!("vehicle/truck/{expected}.mdl")],
                "{d:?} {grain} {log:?}"
            );
            assert_eq!(assigned(w.lines[1].id), ["vehicle/truck/bulk.mdl"]);
        }
    }
}

#[test]
fn the_last_bus_on_a_formerly_profitable_corridor_gets_one_trip_to_recover() {
    // When two services compete, a full bus can have a quiet year.
    // 577 s is just under five game months. Six whole reported
    // months guarantee that much time even with age rounding.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for case in [
            "recovered",
            "empty",
            "partial",
            "new route",
            "broken",
            "unknown",
            "skipped",
            "fleet changed",
        ] {
            let (mut mind, mut w, mut now) = local_opening(d);
            // Leave no budget for an unrelated new line between samples.
            w.money = 250_000;
            for t in &mut w.towns {
                t.travel = BoundedVec::default();
                t.local_travel = Some([0, 0]);
            }
            let id = w.vehicles[0].id;
            let l = &mut w.lines[0];
            l.round = 577;
            l.waiting = 0;
            l.load = 67;
            l.income = Some(364_800);
            l.profit = 305_735;
            l.recent = Some(41_000);
            w.vehicles[0].age = 36;
            w.vehicles[0].worn = 20;
            if case == "unknown" {
                w.infrastructure = None;
            }
            if case != "skipped" {
                now = play(&mut mind, &mut w, now, Duration::from_secs(180));
                assert_eq!(w.vehicles.len(), 1, "{d:?} {case} {:?}", mind.take_said());
                assert!(w.sold.is_empty());
            }
            if case == "fleet changed" {
                w.vehicles[0].id = VehicleId(71_000);
                w.lines[0].vehicles = BoundedVec::new(vec![w.vehicles[0].id]).unwrap();
            }
            let l = &mut w.lines[0];
            if case == "new route" {
                l.id = LineId(81);
                w.vehicles[0].line = Some(l.id);
            }
            if case == "broken" {
                l.problems = 1;
            }
            l.load = 0;
            l.income = Some(0);
            l.profit = -59_065;
            l.recent = Some(-14_766);
            w.vehicles[0].age = 37;
            now = play(&mut mind, &mut w, now, Duration::from_secs(180));
            let closed = matches!(
                case,
                "new route" | "broken" | "unknown" | "skipped" | "fleet changed"
            );
            assert_eq!(
                w.vehicles.is_empty(),
                closed,
                "{d:?} {case} {:?}",
                mind.take_said()
            );
            if closed {
                continue;
            }
            if case == "partial" {
                w.lines[0].income = Some(7_500);
                w.lines[0].profit += 7_500;
            }
            w.vehicles[0].age = 42;
            now = play(&mut mind, &mut w, now, Duration::from_secs(180));
            assert_eq!(w.vehicles.len(), 1, "{d:?} {case} {:?}", mind.take_said());
            if case == "recovered" {
                w.lines[0].income = Some(235_600);
                w.lines[0].profit = 176_535;
                w.lines[0].recent = Some(41_000);
                w.lines[0].load = 62;
            }
            w.vehicles[0].age = 43;
            play(&mut mind, &mut w, now, Duration::from_secs(180));
            let running = case == "recovered";
            assert_eq!(
                w.vehicles.iter().any(|v| v.id == id),
                running,
                "{d:?} {case} {:?}",
                mind.take_said()
            );
            assert_eq!(w.lines.len(), usize::from(running));
        }
    }
}

#[test]
fn quote_a_bus_for_the_road_from_its_actual_garage() {
    // Public travel counts and garage offsets in 1961 on RafterPine.
    // Road lengths measured again in 1963. The streets here
    // are synthetic and the existing freight services are represented
    // by one line. The first garage is nearer but has a longer drive.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for case in [
            "standard",
            "alternate",
            "model",
            "other_end",
            "slow",
            "long",
            "unknown",
            "due",
            "cheap",
            "thin",
            "expensive",
            "reverse",
            "roundtrip",
        ] {
            let mut w = modern_buses();
            w.year = 1961;
            w.towns.truncate(1);
            w.towns[0].name = Text::lossy("Prescot");
            add_town(&mut w, 2119, 255, "Market Rasen");
            for t in &mut w.towns {
                t.centres = BoundedVec::new(vec![t.pos]).unwrap();
            }
            travel(&mut w, 0, 1, if case == "thin" { 30 } else { 65 });
            travel(&mut w, 1, 0, 42);
            w.offers.clear();
            w.infrastructure = Some(AiInfrastructure {
                annual: 359_200,
                construction_scale: 3200,
                maintenance_scale: 3200,
            });
            let light = bus("vehicle/bus/light.mdl", 226_386, 37_731, 8, 50);
            w.buses = Some(match case {
                "slow" => vec![bus("vehicle/bus/slow.mdl", 226_386, 37_731, 8, 35)],
                "cheap" => vec![light],
                "expensive" => vec![bus("vehicle/bus/express.mdl", 354_390, 59_065, 10, 70)],
                _ => vec![
                    light,
                    bus("vehicle/bus/express.mdl", 354_390, 59_065, 10, 70),
                ],
            });
            w.money = 24_700_000;
            w.loans = 1;
            let mut terms = offer("Large", 36_000_000, 132, 10);
            terms.id = Some(27);
            let months = if case == "due" { 48 } else { 119 };
            w.owed.push(AiLoan {
                terms,
                payment: 300_000,
                remaining: i64::from(months) * 272_727,
                months_left: months,
            });
            if case == "due" {
                w.money = 12_000_000;
            }
            an_earning_line(&mut w);
            w.lines[0].name = Text::lossy("Clay Pit clay");
            w.lines[0].round = 2998;
            w.lines[0].profit = 100_000;
            w.lines[0].income = Some(800_000);
            w.vehicles[0].model = Text::lossy("vehicle/truck/large.mdl");
            w.vehicles[0].age = 48;
            let first = pos(2409.0, -2503.0);
            let other = pos(-1974.0, -2759.0);
            let single = matches!(case, "other_end" | "roundtrip");
            for at in [first, other].into_iter().take(if single { 1 } else { 2 }) {
                w.depots.push(AiDepot {
                    at,
                    entrance: Some(at),
                    connected: true,
                    file: Text::lossy(ROAD_DEPOT),
                });
            }
            // Distances from each of the two garages to its nearest
            // town and back out to the other end of the service.
            fn road_to_market(a: Pos, b: Pos, first: u32, other: u32) -> Option<u32> {
                Some(match (a.y, b.x) {
                    (-2_503_000, 0) => 5_288,
                    (-2_503_000, _) => first,
                    (-2_759_000, 0) => other,
                    (-2_759_000, _) => 6_557,
                    _ if a.x < b.x => 2_342,
                    _ => 2_325,
                })
            }
            w.road_map = Some(match case {
                "standard" => |a, b| road_to_market(a, b, 3_700, 4_741),
                // The express can make the first drive, but only
                // the light bus pays and it needs the other garage.
                "model" => |a, b| road_to_market(a, b, 5_600, 4_741),
                "roundtrip" => |a, b| {
                    if a.x == 2_119_000 && b.x == 0 {
                        None
                    } else if a.y == -2_503_000 && b.x == 0 {
                        Some(4_830)
                    } else {
                        road_to_market(a, b, 7_104, 4_741)
                    }
                },
                "other_end" => |a, b| {
                    if a.y == -2_503_000 && b.x == 0 {
                        Some(4_830)
                    } else {
                        road_to_market(a, b, 7_104, 4_741)
                    }
                },
                "unknown" => |a, b| road_to_market(a, b, 0, 0),
                "long" => |a, b| road_to_market(a, b, 5_770, 5_770),
                "reverse" => |a, b| {
                    if a.x == 2_119_000 && b.x == 0 {
                        None
                    } else {
                        road_to_market(a, b, 7_104, 4_741)
                    }
                },
                _ => |a, b| road_to_market(a, b, 7_104, 4_741),
            });
            let mut b = Brain::new(seat(), "South", d, None);
            b.set_ai_competition(true);
            play_with_clock(
                &mut b,
                &mut w,
                Instant::now(),
                Duration::from_secs(156),
                400,
            );
            let bought = w
                .actions
                .iter()
                .filter_map(|(_, a)| match a {
                    Action::BuyVehicle(p) => Some((p.depot.at, p.consist[0].model.as_str())),
                    _ => None,
                })
                .collect::<Vec<_>>();
            let outcome = match case {
                "standard" | "other_end" => Some(first),
                "alternate" | "cheap" | "model" => Some(other),
                _ => None,
            };
            assert_eq!(
                bought,
                outcome
                    .into_iter()
                    .map(|at| (at, "vehicle/bus/light.mdl"))
                    .collect::<Vec<_>>(),
                "{d:?} {case} {:?}",
                b.take_said()
            );
            assert_eq!(
                (w.depots.len(), w.stations.len(), w.lines.len()),
                (
                    if single { 1 } else { 2 },
                    1 + 2 * usize::from(outcome.is_some()),
                    1 + usize::from(outcome.is_some())
                ),
                "{d:?} {case}"
            );
        }
    }
}

#[test]
fn keep_cash_for_the_drive_to_a_full_bus_line() {
    // Six payments. The 70 km/h bus needs about 216 s to
    // cover 2,100 metres, then 277.5 s to deliver its first load.
    // The usual four payments cover only the paid leg.
    let price = 354_390;
    let bills = 6 * ((59_065 + 120_000 + 11) / 12);
    let extra = (6 * 59_065 + 11) / 12;
    for level in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let (_, mut w, now) = local_opening(level);
        let first = w.lines[0].stops[0];
        let mut at = w.stations.iter().find(|x| x.id == first).unwrap().pos;
        at.x -= 2_100_000;
        w.depots[0].at = at;
        w.depots[0].entrance = Some(at);
        w.money = price + bills + extra - 1;
        w.infrastructure.as_mut().unwrap().annual = 120_000;
        let l = &mut w.lines[0];
        l.round = 555;
        l.load = 100;
        l.waiting = 13;
        l.income = Some(294_065);
        l.profit = 235_000;
        l.recent = Some(51_000);
        let mut mind = Brain::new(seat(), "South", level, None);
        let now = play(&mut mind, &mut w, now, Duration::from_secs(240));
        assert_eq!(
            w.vehicles.len(),
            1,
            "{level:?} spent the money for the empty drive"
        );
        w.money += 1;
        play(&mut mind, &mut w, now, Duration::from_secs(240));
        assert_eq!(w.vehicles.len(), 2, "{level:?} {:?}", mind.take_said());
        assert_eq!(w.depots.len(), 1);
    }
}

#[test]
fn the_next_truck_cannot_spend_the_money_for_the_last_instalments() {
    // At 4.25 years remaining on RafterPine, Hard could pay for
    // the first truck. The next one needed money that would be
    // due before its last month's fares arrived. Model the seven
    // lines' receipts and bills on a single working route.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for (money, owed, months, income, profit, annual, replace) in [
            (
                7_042_884, 13_909_113, 51, 4_020_722, 2_881_339, 619_736, true,
            ),
            (
                6_476_228, 13_636_386, 50, 4_030_518, 2_890_527, 618_286, false,
            ),
            (
                5_382_045, 12_818_205, 47, 3_506_324, 2_406_849, 618_935, false,
            ),
            (
                2_511_135, 9_818_208, 36, 4_446_623, 3_307_833, 617_689, false,
            ),
        ] {
            let truck = bus("vehicle/truck/large.mdl", 779_658, 129_943, 22, 70);
            let mut w = daventry(5_000_000, vec![truck], 3200, |_| 350_000);
            let mut b = Brain::new(seat(), "South", d, None);
            let now = play(&mut b, &mut w, Instant::now(), Duration::from_secs(650));
            assert_eq!(w.lines.len(), 1);
            let first = w.lines[0].vehicles[0];
            let v = w.vehicles.iter_mut().find(|v| v.id == first).unwrap();
            v.age = 95;
            v.worn = if d == AiDifficulty::Hard { 90 } else { 100 };
            let l = &mut w.lines[0];
            l.income = Some(income);
            l.profit = profit;
            l.recent = Some(300_000);
            l.waiting = 0;
            l.load = 46;
            l.round = 915;
            w.money = money;
            w.infrastructure.as_mut().unwrap().annual = annual;
            w.offers.clear();
            w.loans = 1;
            let mut terms = offer("Large", 36_000_000, 132, 10);
            terms.id = Some(27);
            w.owed = vec![AiLoan {
                terms,
                payment: 300_000,
                remaining: owed,
                months_left: months,
            }];
            w.actions.clear();
            let now = play_with_clock(&mut b, &mut w, now, Duration::from_secs(120), 1600);
            let log = b.take_said();
            assert_eq!(
                w.replaced.contains(&first),
                replace,
                "{d:?} {months} {log:?}"
            );
            if !replace {
                assert!(w.actions.is_empty());
                assert!(
                    log.iter()
                        .any(|m| m.starts_with("waits for money to replace"))
                );
                w.loans = 0;
                w.owed.clear();
                play_with_clock(&mut b, &mut w, now, Duration::from_secs(110), 1600);
                assert_eq!(w.replaced, [first], "{d:?} {months} {:?}", b.take_said());
            }
        }
    }
}

#[test]
fn report_relief_only_after_an_extra_bus_is_running() {
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        let (mut mind, mut w, mut now) = local_opening(d);
        let routes = w.lines[0].vehicles.len();
        let l = &mut w.lines[0];
        l.load = 100;
        l.waiting = 13;
        l.profit = 235_000;
        l.income = Some(294_065);
        l.recent = Some(51_000);
        l.round = 555;
        // A new year invalidates the last catalogue. On RafterPine
        // Hard announced an extra bus here before even seeing a price.
        w.year += 1;
        w.money = 28_828;
        w.loans = 1;
        let mut terms = offer("Large", 36_000_000, 132, 10);
        terms.id = Some(27);
        w.owed = vec![AiLoan {
            terms,
            payment: 300_000,
            remaining: 5_454_576,
            months_left: 20,
        }];
        mind.take_said();
        let end = now + Duration::from_secs(120);
        let mut quotes = 0;
        while now < end {
            while let Some(out) = mind.poll(now, 1600) {
                let Out::Ask(q) = out else {
                    panic!("money due to the bank")
                };
                quotes += usize::from(matches!(q, AiQuestion::Models { .. }));
                assert!(mind.answered(Ok(w.answer(&q)), now).is_none());
            }
            now += STEP;
        }
        let additions = |b: &mut Brain| {
            b.take_said()
                .iter()
                .filter(|s| s.starts_with("adds a vehicle"))
                .count()
        };
        assert_eq!((quotes, additions(&mut mind)), (0, 0), "{d:?}");

        w.owed.clear();
        w.loans = 0;
        w.money = 4_000_000;
        w.year += 1;
        for m in w.buses.as_mut().unwrap() {
            m.price = 8_000_000;
        }
        now = play_with_clock(&mut mind, &mut w, now, Duration::from_secs(120), 1600);
        assert!(w.actions.is_empty());
        assert_eq!(additions(&mut mind), 0);
        w.year += 1;
        w.buses = modern_buses().buses;
        play_with_clock(&mut mind, &mut w, now, Duration::from_secs(120), 1600);
        assert_eq!(
            w.lines[0].vehicles.len(),
            routes + 1,
            "{d:?} {:?}",
            w.actions
        );
        assert_eq!(additions(&mut mind), 1);
    }
}

#[test]
fn keep_the_local_bus_price_through_the_last_construction_orders() {
    // At 4x, four gaps of 20 seconds cross at least two bank
    // debits. At a new depot there are still two more orders
    // between placing the depot and buying the first bus.
    for (d, months) in [
        (AiDifficulty::Easy, 12),
        (AiDifficulty::Normal, 4),
        (AiDifficulty::Hard, 4),
    ] {
        let mut w = World::new();
        w.company = Some(1);
        w.towns.truncate(1);
        w.offers.clear();
        w.buses = Some(vec![bus("vehicle/bus/1922.mdl", 202_667, 33_778, 12, 40)]);
        w.depot_cost = Some(|_| 207_000);
        w.loans = 1;
        let mut terms = offer("Small", 3_000_000, 60, 4);
        terms.id = Some(27);
        w.owed = vec![AiLoan {
            terms,
            payment: 52_000,
            remaining: 2_000_000,
            months_left: 40,
        }];
        w.money = months * 52_000 + 310_000 + 202_667 + 10_000;
        let mut brain = Brain::new(seat(), "South", d, None);
        let now = play_with_clock(
            &mut brain,
            &mut w,
            Instant::now(),
            Duration::from_secs(200),
            400,
        );
        assert!(
            w.stations.is_empty() && w.depots.is_empty() && w.lines.is_empty(),
            "{d:?} {:?}",
            brain.take_said()
        );
        w.money += 5 * 52_000;
        let mut now = now;
        for (loans, left, payment) in [(2, 40, 52_000), (1, 0, 52_000), (1, 40, 0)] {
            w.loans = loans;
            w.owed[0].months_left = left;
            w.owed[0].payment = payment;
            now = play_with_clock(&mut brain, &mut w, now, Duration::from_secs(200), 400);
            assert!(
                w.stations.is_empty() && w.depots.is_empty() && w.lines.is_empty(),
                "{d:?} incomplete debt {loans}/{left}/{payment}: {:?}",
                brain.take_said()
            );
        }
        w.owed[0].payment = 52_000;
        play_with_clock(&mut brain, &mut w, now, Duration::from_secs(300), 400);
        assert_eq!(w.lines_with_buses(1), 1, "{d:?} {:?}", brain.take_said());
    }
}

#[test]
fn recheck_the_bus_after_a_new_year_before_paying_for_the_next_stop() {
    // At Bexhill a stop was placed in 1974 prices but the next
    // company report was already 1975. Only the line was removed
    // when the cheap bus disappeared after that.
    for d in [AiDifficulty::Normal, AiDifficulty::Hard] {
        for mode in ["gone", "dearer", "comparable", "same"] {
            let mut w = modern_buses();
            travel(&mut w, 0, 2, 157);
            let mut b = Brain::new(seat(), "South", d, None);
            b.set_ai_competition(true);
            let start = Instant::now();
            let mut now = start;
            while w.stations.is_empty() && now < start + Duration::from_secs(300) {
                now = play(&mut b, &mut w, now, STEP);
            }
            assert_eq!(w.stations.len(), 1);
            let stop = w.stations[0].id;
            assert!(w.lines.is_empty() && w.depots.is_empty());
            let mark = w.actions.len();
            w.year += 1;
            match mode {
                "gone" => w.buses = Some(Vec::new()),
                "dearer" => w.buses.as_mut().unwrap()[0].price = 10_000_000,
                "comparable" => {
                    w.buses = Some(vec![bus("vehicle/bus/other.mdl", 349_000, 58_000, 10, 70)])
                }
                _ => {}
            }
            let now = play(&mut b, &mut w, now, Duration::from_secs(240));
            let log = b.take_said();
            assert_eq!(w.stations[0].id, stop);
            if matches!(mode, "gone" | "dearer") {
                assert_eq!(w.actions.len(), mark, "{d:?} {mode} {log:?}");
                assert!(w.depots.is_empty() && w.lines.is_empty() && w.vehicles.is_empty());
                w.buses = modern_buses().buses;
                w.year += 1;
                play(&mut b, &mut w, now, Duration::from_secs(300));
            }
            assert_eq!(
                w.stations.len(),
                2,
                "{d:?} {mode} {log:?} {:?}",
                b.take_said()
            );
            assert_eq!(
                w.lines_with_buses(1),
                1,
                "{d:?} {mode} {log:?} {:?}",
                b.take_said()
            );
            assert!(w.lines[0].stops.contains(&stop));
            assert_eq!(w.vehicles[0].model, w.buses.as_ref().unwrap()[0].model);
        }
    }
}

#[test]
fn an_established_company_can_reach_a_distant_pair_with_one_fast_bus() {
    // At year 21 on RafterPine, 38 of 288 residents reported
    // using a line between two towns 2,383 m apart. The nearest
    // garage was 4,465 m away. Road lengths and fares here are
    // synthetic. Normal needs more unmet demand at its lower share.
    for d in [AiDifficulty::Hard, AiDifficulty::Normal] {
        for case in [
            "fast",
            "detour",
            "cheap",
            "far",
            "loan",
            "quiet",
            "replace",
            "return",
            "second",
            "money",
            "old",
            "easy",
            "out unknown",
            "return unknown",
        ] {
            let mut w = modern_buses();
            w.year = 1981;
            w.towns.truncate(1);
            add_town(&mut w, 2383, 0, "Terminus");
            w.offers.clear();
            w.money = 4_000_000;
            w.infrastructure = Some(AiInfrastructure {
                annual: 96_000,
                construction_scale: 3200,
                maintenance_scale: 3200,
            });
            let light = bus("vehicle/bus/light.mdl", 226_386, 37_731, 8, 50);
            let express = bus("vehicle/bus/express.mdl", 354_390, 59_065, 10, 70);
            w.buses = Some(if case == "cheap" {
                vec![light]
            } else {
                vec![light, express]
            });
            for (i, (people, riding)) in [(179, 13), (109, 25)].into_iter().enumerate() {
                let to = w.towns[1 - i].id;
                let bonus = if d == AiDifficulty::Normal { 60 } else { 0 };
                w.towns[i].local_travel = Some([6, 4]);
                w.towns[i].travel = BoundedVec::new(vec![AiTravel {
                    to,
                    people: if case == "quiet" { 98 } else { people + bonus },
                    riding,
                    services: if case == "second" { 2 } else { 1 },
                }])
                .unwrap();
            }
            an_earning_line(&mut w);
            w.lines[0].round = 760;
            w.vehicles[0].age = 48;
            w.vehicles[0].worn = 27;
            if case == "loan" {
                let mut terms = offer("Small", 5_000_000, 48, 4);
                terms.id = Some(27);
                w.loans = 1;
                w.owed = vec![AiLoan {
                    terms,
                    payment: 108_334,
                    remaining: 2_000_000,
                    months_left: 20,
                }];
            }
            if case == "money" {
                w.money = 650_000;
            }
            if case == "old" {
                w.lines[0].recent = Some(-1000);
            }
            let at = pos(if case == "far" { -4501.0 } else { -4465.0 }, 0.0);
            w.depots.push(AiDepot {
                at,
                entrance: Some(at),
                connected: true,
                file: Text::lossy(ROAD_DEPOT),
            });
            w.road_map = Some(match case {
                "detour" => |a, _| Some(if a.x < 0 { 5850 } else { 2730 }),
                "out unknown" => |a, b| {
                    Some(if a.x < 0 {
                        5200
                    } else if a.x < b.x {
                        0
                    } else {
                        2730
                    })
                },
                "return unknown" => |a, b| {
                    Some(if a.x < 0 {
                        5200
                    } else if a.x > b.x {
                        0
                    } else {
                        2730
                    })
                },
                "return" => |a, b| {
                    if a.x > b.x {
                        None
                    } else {
                        Some(if a.x < 0 { 5200 } else { 2730 })
                    }
                },
                _ => |a, _| Some(if a.x < 0 { 5200 } else { 2730 }),
            });
            let mut b = Brain::new(
                seat(),
                "South",
                if case == "easy" {
                    AiDifficulty::Easy
                } else {
                    d
                },
                None,
            );
            b.set_ai_competition(true);
            let mut now = Instant::now();
            let start = now;
            while now < start + Duration::from_secs(290) {
                now = play_with_clock(&mut b, &mut w, now, STEP, 1600);
                if case == "replace" && w.stations.len() > 1 {
                    w.buses.as_mut().unwrap().truncate(1);
                }
            }
            let more = usize::from(case == "fast");
            let log = b.take_said();
            if case == "cheap" {
                assert!(
                    w.bus_roads.is_empty(),
                    "a slow fleet cannot get there even in a straight line: {:?}",
                    w.bus_roads
                );
            }
            if case == "return" {
                assert!(w.bus_roads.contains(&(w.towns[1].pos, w.towns[0].pos)));
            }
            assert_eq!(w.depots.len(), 1, "{d:?} {case} {log:?}");
            assert_eq!(w.vehicles.len(), 1 + more, "{d:?} {case} {log:?}");
            assert_eq!(w.lines.len(), 1 + more, "{d:?} {case} {log:?}");
            if more != 0 {
                assert_eq!(w.stations.len(), 3);
                let bought = w
                    .actions
                    .iter()
                    .filter_map(|(_, a)| match a {
                        Action::BuyVehicle(b) => Some(b.depot.at),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                assert_eq!(bought, [at]);
                assert_eq!(w.vehicles[1].model.as_str(), "vehicle/bus/express.mdl");
            } else if case != "replace" {
                assert_eq!(w.stations.len(), 1, "{d:?} {case} {log:?}");
            }
        }
    }
}
