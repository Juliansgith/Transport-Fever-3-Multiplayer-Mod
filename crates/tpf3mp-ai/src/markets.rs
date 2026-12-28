//! Rank the public cargo markets without copying every buyer for every
//! producer. A survey can include 160 towns and 160 industries. Only
//! the shortlists sent to the driver need owned routes.
use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
enum Buyer<'a> {
    Town(&'a AiTown, Pos),
    Works(&'a AiIndustry),
}

impl Buyer<'_> {
    fn at(self) -> Pos {
        match self {
            Self::Town(_, at) => at,
            Self::Works(i) => i.pos,
        }
    }

    fn site(self, source: u32) -> u32 {
        match self {
            Self::Town(town, ..) => town_site_key(source, town.id),
            Self::Works(i) => rail_site_key(source, i.pos),
        }
    }

    fn destination(self) -> Taker {
        match self {
            Self::Town(town, at) => Taker::Town {
                town: town.clone(),
                at,
            },
            Self::Works(i) => Taker::Industry(i.clone()),
        }
    }
}

#[derive(Clone, Copy)]
struct Bid<'a> {
    from: &'a AiIndustry,
    cargo: &'a ResName,
    to: Buyer<'a>,
    available: u32,
}

impl Bid<'_> {
    fn route(self) -> CargoRoute {
        CargoRoute {
            from: self.from.clone(),
            cargo: self.cargo.clone(),
            to: self.to.destination(),
        }
    }
}

type Buyers<'a> = BTreeMap<&'a str, Vec<(Buyer<'a>, u32)>>;

/// Keep stable survey order on ties. The limit is at most ROUTE_TRIES.
fn rank<'a>(list: &mut Vec<(f64, Bid<'a>)>, score: f64, bid: Bid<'a>, limit: usize) {
    if list.len() == limit && list.last().is_some_and(|(last, _)| score <= *last) {
        return;
    }
    let i = list.partition_point(|(s, _)| *s >= score);
    list.insert(i, (score, bid));
    list.truncate(limit);
}

#[derive(Default)]
pub(super) struct Markets {
    pub(super) roads: Vec<TruckRoute>,
    pub(super) rail: Vec<(f64, CargoRoute)>,
    pub(super) trains: usize,
    pub(super) below_minimum: f64,
}

impl Brain {
    /// A single producer's output may be the whole business. Read
    /// compatible models before borrowing against it. Chains and
    /// railways still need a separate survey of the entire project.
    pub(super) fn opening_freight(
        &self,
        towns: &[AiTown],
        industries: &[AiIndustry],
        railway: bool,
    ) -> Option<Stage> {
        if industries.is_empty() {
            return None;
        }
        let buyers = self.buyers(towns, industries);
        let mut delivery = None;
        for from in industries.iter().filter(|i| self.supplier(i)) {
            for output in from.outputs.iter() {
                let Some(takers) = buyers.get(output.cargo.as_str()) else {
                    continue;
                };
                if !from.inputs.is_empty() {
                    return Some(Stage::StartingTerms(Opening::Other));
                }
                let available = unshipped(from, output);
                let Some(seconds) = output.delivery_seconds.filter(|&s| s > 0) else {
                    continue;
                };
                if available < CARGO_LEAST {
                    continue;
                }
                let mut orders = Vec::new();
                for &(to, room) in takers {
                    if matches!(to, Buyer::Works(_)) {
                        return Some(Stage::StartingTerms(Opening::Other));
                    }
                    let d = P::of(from.pos).flat_distance(P::of(to.at()));
                    let units = f64::from(available.min(room));
                    if (train::RAIL_FROM..=CARGO_TRAIN_MOST).contains(&d)
                        && units * d * econ::CARGO_FARE
                            >= CARGO_TRAIN_FARES_LEAST.max(self.minimum_rail_fares())
                    {
                        return Some(Stage::StartingTerms(Opening::Other));
                    }
                    if !(CARGO_NEAREST..=self.profile.cargo_most).contains(&d) {
                        continue;
                    }
                    if delivery.is_some() {
                        return Some(Stage::StartingTerms(Opening::Other));
                    }
                    orders.push(DirectOrder {
                        units,
                        road: econ::Road::new(d, [0; 2]),
                        delivery_seconds: seconds,
                    });
                }
                if !orders.is_empty() {
                    delivery = Some(Stage::StartingTruck {
                        cargo: output.cargo.clone(),
                        orders: orders.into(),
                        railway,
                    });
                }
            }
        }
        delivery
    }

    fn supplier(&self, from: &AiIndustry) -> bool {
        if from.station.is_none() || from.water {
            return false;
        }
        if from.carried == 0 {
            return true;
        }
        // A rival's new service does not establish a surplus.
        let made = from
            .outputs
            .iter()
            .map(|o| u64::from(o.per_year))
            .sum::<u64>();
        self.profile.difficulty == AiDifficulty::Hard
            && from.shipped > 0
            && 3 * u64::from(from.shipped) < made
    }

    fn buyers<'a>(&self, towns: &'a [AiTown], industries: &'a [AiIndustry]) -> Buyers<'a> {
        let mut buyers = Buyers::new();
        for town in towns {
            for need in town.needs.iter() {
                let short = need.limit.saturating_sub(need.supply);
                if short >= NEED_LEAST {
                    buyers
                        .entry(need.cargo.as_str())
                        .or_default()
                        .push((Buyer::Town(town, need.at), short));
                }
            }
        }
        // A works only takes inputs while its output goes somewhere.
        // Run 67's oil train to a refinery without an outlet ran empty.
        for works in industries {
            if works.inputs.is_empty()
                || works.water
                || works.station.is_none()
                || (works.shipped == 0 && self.outlet_of(works).is_none())
            {
                continue;
            }
            for input in works.inputs.iter() {
                let room = chain::input_room(works, input);
                if room >= NEED_LEAST {
                    buyers
                        .entry(input.as_str())
                        .or_default()
                        .push((Buyer::Works(works), room));
                }
            }
        }
        buyers
    }

    pub(super) fn markets(&self, towns: &[AiTown], industries: &[AiIndustry]) -> Markets {
        let buyers = self.buyers(towns, industries);
        let mut rail = Vec::new();
        let mut roads = Vec::new();
        let mut local = Vec::new();
        let mut trains = 0;
        let minimum = self.minimum_rail_fares();
        let mut below_minimum = 0.0_f64;
        let truck = self.seen_truck.unwrap_or(TRUCK_RECKONED);
        let limit = self.opening_limit();
        let reach = self.pickup_reach();
        for from in industries.iter().filter(|i| self.supplier(i)) {
            let depot = !self.road_depot_within(from.pos, reach);
            let street = network::Works::freight(self.company.as_deref(), true, depot);
            let existing = network::Works::freight(self.company.as_deref(), false, depot);
            let origin = P::of(from.pos);
            for output in from.outputs.iter() {
                let Some(delivery_seconds) = output.delivery_seconds.filter(|&s| s > 0) else {
                    continue;
                };
                let Some(takers) = buyers.get(output.cargo.as_str()) else {
                    continue;
                };
                let key = route_key(from.pos, output.cargo.as_str());
                if self.given_up.iter().any(|(id, _)| *id == key) {
                    continue;
                }
                let expansion = self.memo.served.contains(&key);
                let available = if expansion {
                    let Some(spare) = self.spare_output(from, key, towns) else {
                        continue;
                    };
                    spare
                } else {
                    unshipped(from, output)
                };
                if available < CARGO_LEAST {
                    continue;
                }
                let mut best = None;
                local.clear();
                let railway = !expansion && !self.memo.given_up.contains(&key);
                let check_failures = !self.memo.given_up.is_empty() || !self.given_up.is_empty();
                for &(to, room) in takers {
                    let built = match to {
                        Buyer::Town(town, _) => {
                            if expansion && self.memo.served.contains(&buyer_key(key, town.id)) {
                                continue;
                            }
                            street
                        }
                        Buyer::Works(i) => {
                            if expansion || i.pos == from.pos {
                                continue;
                            }
                            existing
                        }
                    };
                    let at = to.at();
                    let d = origin.flat_distance(P::of(at));
                    let units = f64::from(available.min(room));
                    let bid = Bid {
                        from,
                        cargo: &output.cargo,
                        to,
                        available,
                    };
                    // A long train route can be valuable even with no road.
                    if railway
                        && (train::RAIL_FROM..=CARGO_TRAIN_MOST).contains(&d)
                        && (!check_failures || {
                            let site = to.site(key);
                            !self.memo.given_up.contains(&site)
                                && !self.given_up.iter().any(|(id, _)| *id == site)
                        })
                    {
                        let fares = units * d * econ::CARGO_FARE;
                        if fares < minimum {
                            below_minimum = below_minimum.max(fares);
                        } else if best.is_none_or(|(s, _)| fares >= s) {
                            best = Some((fares, bid));
                        }
                    }
                    if !(CARGO_NEAREST..=self.profile.cargo_most).contains(&d)
                        || (!self.blocked_roads.is_empty() && {
                            let site = to.site(key);
                            self.blocked_roads.iter().any(|(id, _)| *id == site)
                        })
                    {
                        continue;
                    }
                    let road = econ::Road::new(d, [0; 2]);
                    let q = DirectOrder {
                        units,
                        road,
                        delivery_seconds,
                    }
                    .quote(truck);
                    if let Some((q, e)) = q.survey(built, limit, self.light_truck) {
                        if let Stage::CompareOpening(bus) = &self.stage
                            && !bus.delivery_first(self, from.pos, q, e)
                        {
                            continue;
                        }
                        rank(&mut local, e.worth(), bid, self.road_choices());
                    }
                }
                if let Some((fares, bid)) = best {
                    trains += 1;
                    rank(&mut rail, fares, bid, self.profile.pick_among.max(1));
                }
                for &(score, bid) in &local {
                    rank(&mut roads, score, bid, ROUTE_TRIES);
                }
            }
        }
        Markets {
            roads: roads
                .into_iter()
                .map(|(worth, b)| TruckRoute {
                    leg: b.route(),
                    available: b.available,
                    worth,
                })
                .collect(),
            rail: rail
                .into_iter()
                .map(|(fares, b)| (fares, b.route()))
                .collect(),
            trains,
            below_minimum,
        }
    }
}
