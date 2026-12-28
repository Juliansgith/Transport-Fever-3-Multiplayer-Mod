//! The brain's care of its lines (docs/AI_PLAYERS.md, "Operations"): at
//! each look at its company, after its new lines have their first vehicles,
//! it replaces a road vehicle at the end of its life with the best model of
//! the year (the vehicle window's replace: the same vehicle, on its line),
//! adds one to a line running full with passengers or cargo waiting, and
//! sells one from a settled line that runs near empty or loses money, never
//! a line's last. A rail line with signalled passing loops whose trains
//! leave cargo waiting gets another train, up to one more than its loops.

use std::time::Instant;

use tpf3mp_bridge::ai::{AiCompany, AiDepot, AiLine, AiModel, AiQuestion, AiVehicle};
use tpf3mp_proto::{
    BoundedVec, Text,
    action::{
        Action, AssignLine, BuyVehicle, ConsistPart, ConstructionRef, EditLine, LineChange, LineId,
        ReplaceVehicle, ReplacedPart, ResName, VehicleId,
    },
};

use super::{BUS, Brain, CONFIRM_TRIES, Out, SETTLE, Stage, TRUCK, tint, train};
use crate::{place::P, rail};

/// The rejected price is only a reason to postpone a new lookup.
/// Refresh on a new catalogue, a better balance or after three minutes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Renewal {
    vehicle: VehicleId,
    price: i64,
    wait: WaitFor,
    retry: Instant,
}

#[derive(Clone, Copy, Debug)]
enum WaitFor {
    Cash,
    Fares,
    /// Age in months. Requoting the model cannot extend this wait.
    SoleBus(u16),
    /// Recheck the running cost before using the smaller reserve.
    SameTruck(i64),
}

/// Age is reported in whole game months. A new driver observes the
/// current service for itself before cutting a profitable fleet.
/// Even a completely empty running service can report 1% load. Give
/// a long journey a whole round with no receipts before acting on it.
#[derive(Clone, Copy, Debug)]
pub(super) struct QuietPeriod {
    first: VehicleId,
    count: usize,
    since: u16,
    trip: Option<Trip>,
    bus_paid: bool,
    renewal: bool,
    sustained: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trip {
    Long,
    UnpaidLoad,
    AfterSale,
    RecoveringBus,
}

impl QuietPeriod {
    fn delivery(self) -> bool {
        matches!(
            self.trip,
            Some(Trip::UnpaidLoad | Trip::AfterSale | Trip::RecoveringBus)
        )
    }
}

/// How far through their lives every vehicle of a line must be before its
/// load and money are judged, in percent: about a year of a bus of 20.
pub const SETTLED: u16 = 5;
/// How many looks a line waits, once upkeep has given it a vehicle or
/// taken one, before the next: what one more or one fewer does shows in
/// its load and money only over the next weeks. Two, the pace it kept
/// while each look took two (run 57).
pub const TUNE_LOOKS: u32 = 2;
/// How far through their lives a production chain's lines must all be
/// before any of them is judged: twice a line's, its cargo first made, then
/// carried on (about a year of a truck of 10).
pub const CHAIN_SETTLED: u16 = 2 * SETTLED;
/// The cargo waiting at a cargo line's stops that makes it a line running
/// full: a trainload, several truckloads. A cargo line runs full one way
/// and empty back, so its load, over both, says little of how busy it is.
pub const CARGO_BACKLOG: u32 = 60;
/// The share of what a line costs to run that it must lose, over its last
/// year, to be closed down to its last vehicle: one about breaking even is
/// kept, its first months, before any fare, weighing on its year. Run 47's
/// Normal AI closed a bus line that had lost 561 in eight months.
pub const CLOSE_LOSS: f64 = 0.25;

/// Whether a line loses enough to be closed ([`CLOSE_LOSS`]): any loss
/// where the game did not say what it earned. A line whose last months
/// made money is kept, whatever its year: its first months, before riders
/// found it, weigh on its year (run 48 closed three bus lines eight months
/// in for losses of 5,924 to 8,734, each 300,000 to 400,000 built).
#[allow(clippy::cast_precision_loss)]
fn losing_much(line: &AiLine) -> bool {
    if line.profit >= 0 || line.recent.is_some_and(|r| r > 0) {
        return false;
    }
    let Some(income) = line.income else {
        return true;
    };
    // Its costs: what it earned, less what it made.
    let costs = (income - line.profit).max(1);
    -line.profit as f64 > CLOSE_LOSS * costs as f64
}

/// How far through its life a line's oldest vehicle must be, in percent,
/// for a line that has earned nothing at all to be given up: about seven of
/// the game's months for a bus or a train's wagons of 15 years, five for a
/// truck of 10, time for a chain's later leg to bring what its first
/// carries on. The long run's passenger train, its stations at the towns'
/// edges reaching four and five people, earned nothing in eleven months and
/// cost a million; its meat train, from a farm no one supplied, the same
/// (2026-10-31).
pub const DEAD_AFTER: u16 = 4;
/// The money, to spend, with which a railway left without a train gets
/// one: an engine of the 1920s and six wagons.
pub const TRAIN_MONEY: i64 = 2_000_000;

/// Price a working train before committing to a siding, then ask for
/// current models again at purchase. The quote can never send a train.
#[derive(Debug, Clone)]
pub(super) enum TrainOrder {
    Quote(super::expansion::Check),
    Buy(AiDepot),
}

/// Where its care of a line stands.
#[derive(Debug, Clone)]
pub(super) enum Upkeep {
    /// Asking the models of a worn vehicle's kind, to replace it.
    Models {
        vehicle: VehicleId,
        line: String,
        cargo: Option<ResName>,
    },
    /// A replacement sent: reading until the vehicle is new.
    Replaced { vehicle: VehicleId, tries: u32 },
    /// A vehicle sold: reading until it is gone.
    Sold { vehicle: VehicleId, tries: u32 },
    /// A losing line's last vehicle sold: reading until it is gone, then
    /// the line deleted, and reading until it is gone too.
    Closing {
        line: LineId,
        vehicle: VehicleId,
        tries: u32,
    },
    Deleted {
        line: LineId,
        tries: u32,
        /// Only a cancelled opening may release new service claims.
        release: Vec<u32>,
    },
    /// A second train for a looped rail line: asking its cargo's wagons,
    /// then the engines, at its rail depot, its first train's engine.
    TrainWagons {
        line: LineId,
        cargo: ResName,
        order: TrainOrder,
        engine: ResName,
    },
    TrainEngines {
        line: LineId,
        order: TrainOrder,
        engine: ResName,
        wagons: Vec<AiModel>,
    },
    /// The train bought, and sent onto its line.
    TrainBought {
        line: LineId,
        before: Vec<VehicleId>,
        tries: u32,
    },
    TrainAssigned {
        line: LineId,
        vehicle: VehicleId,
        tries: u32,
    },
}

/// What it does for a line at a look.
enum Task {
    Replace {
        vehicle: VehicleId,
        cargo: Option<ResName>,
        line: String,
    },
    Add {
        line: AiLine,
    },
    Sell {
        vehicle: VehicleId,
        id: LineId,
        line: String,
        why: &'static str,
    },
    Close {
        vehicle: VehicleId,
        line: LineId,
        name: String,
        /// It earned nothing at all, rather than less than it cost.
        dead: bool,
    },
    Train {
        line: AiLine,
        cargo: ResName,
        depot: AiDepot,
        engine: ResName,
    },
}

pub(super) fn rail_depot(company: &AiCompany, line: &AiLine) -> Option<AiDepot> {
    let station = line
        .stops
        .first()
        .and_then(|s| company.stations.iter().find(|st| st.id == *s))?;
    company
        .depots
        .iter()
        .filter(|d| d.file.as_str() == rail::DEPOT && d.connected)
        .min_by(|a, b| {
            let d = |x: &AiDepot| P::of(x.at).flat_distance(P::of(station.pos));
            d(a).total_cmp(&d(b))
        })
        .cloned()
}

impl Brain {
    /// Its road lines: those not its rail lines.
    fn road_lines<'a>(&self, company: &'a AiCompany) -> Vec<&'a AiLine> {
        company
            .lines
            .iter()
            .filter(|l| !self.memo.rail_lines.contains(&l.id.0))
            .collect()
    }

    /// The cargo a line of its carries, if it carries one.
    pub(super) fn cargo_of(&self, line: &AiLine) -> Option<ResName> {
        self.memo
            .cargo_lines
            .iter()
            .find(|(id, _)| *id == line.id.0)
            .map(|(_, cargo)| Text::lossy(cargo))
    }

    /// A line running full: a bus line its buses this full with more
    /// waiting; a cargo line with [`CARGO_BACKLOG`] waiting.
    pub(super) fn full(&self, line: &AiLine) -> bool {
        if self.cargo_of(line).is_some() {
            line.waiting >= CARGO_BACKLOG
        } else {
            line.load >= self.profile.add_above && line.waiting > 0
        }
    }

    /// An average over both directions can hide a full outward bus.
    /// Only consider a second departure if we have the active model's
    /// size, a full load left behind and enough data to price the trip.
    fn needs_return(&self, c: &super::Report, l: &AiLine) -> bool {
        if l.vehicles.len() != 1
            || l.load < 50
            || l.waiting == 0
            || !self.price_relief(l, self.seen_bus)
            || self.kind_of(l) != super::Kind::Bus
        {
            return false;
        }
        let Some(v) = c.on(l).find(|v| v.id == l.vehicles[0]) else {
            return false;
        };
        self.bus_models
            .iter()
            .any(|m| m.model == v.model && m.capacity > 0 && l.waiting >= m.capacity)
    }

    /// A line running near empty: a bus line under its difficulty's load; a
    /// cargo line, empty half its way, under half that.
    fn empty(&self, line: &AiLine) -> bool {
        let under = if self.cargo_of(line).is_some() {
            self.profile.remove_below / 2
        } else {
            self.profile.remove_below
        };
        line.load > 0 && line.load < under
    }

    fn observe_quiet_lines(&mut self, company: &super::Report) {
        let mut last = std::mem::take(&mut self.quiet_lines);
        for line in company.lines.iter() {
            if line.round == 0 || line.problems != 0 || line.vehicles.is_empty() {
                continue;
            }
            let first = line.vehicles[0];
            let count = line.vehicles.len();
            let previous = last
                .remove(&line.id.0)
                .filter(|s| s.first == first && s.count == count);
            // At Snodland the truck was empty before its fare appeared.
            // At Swanscombe the first sale covered only half its costs,
            // but the last truck was already carrying a full second load.
            // Allow one further round from that load. Further small sales
            // and receipts falling out of the annual books cannot renew it.
            let prior = previous.and_then(|s| s.trip);
            let loaded = || line.load > 1 && self.kind_of(line) == super::Kind::Truck;
            // A rival's departure can leave a paying bus empty
            // until the timetable comes around again. On a measured
            // service all three levels watch that same last bus for
            // one round. Small fares do not reset the loss clock.
            let watch = count == 1
                && company.infrastructure.is_some()
                && self.kind_of(line) == super::Kind::Bus;
            let bus_paid = watch && line.profit > 0 && line.income.is_some_and(|x| x > 0);
            let trip = match line.income {
                Some(_)
                    if watch
                        && line.profit < 0
                        && previous
                            .is_some_and(|p| p.bus_paid || p.trip == Some(Trip::RecoveringBus)) =>
                {
                    Some(Trip::RecoveringBus)
                }
                Some(0) if prior == Some(Trip::AfterSale) => prior,
                Some(0) if prior == Some(Trip::UnpaidLoad) || loaded() => Some(Trip::UnpaidLoad),
                Some(0) if line.load > 0 && f64::from(line.round) > crate::econ::YEAR => {
                    Some(Trip::Long)
                }
                Some(i)
                    if i > 0
                        && count == 1
                        && line.profit < 0
                        && (prior == Some(Trip::AfterSale) || loaded()) =>
                {
                    Some(Trip::AfterSale)
                }
                _ => None,
            };
            let light = self.profile.difficulty != super::AiDifficulty::Easy
                && line.vehicles.len() >= 2
                && self.empty(line)
                && line.profit > 0
                && line.income.is_some_and(|i| i > 0);
            // Do not renew a loss maker just because its oldest bus
            // has reached the age limit. An isolated bad quarter on
            // a long journey can recover on its next trip.
            let renewal = line.income.is_some()
                && losing_much(line)
                && !self.memo.rail_lines.contains(&line.id.0)
                && company.on(line).any(|v| v.worn >= self.profile.replace_at);
            if trip.is_none() && !light && !renewal && !bus_paid {
                continue;
            }
            let Some(v) = company.on(line).find(|v| v.id == first) else {
                continue;
            };
            let since = previous
                .filter(|s| {
                    s.trip == trip && (s.delivery() || s.renewal == renewal) && s.since <= v.age
                })
                .map_or(v.age, |s| s.since);
            // The first sample could be at the very end of its month.
            let elapsed = f64::from((v.age - since).saturating_sub(1)) * crate::econ::YEAR / 12.0;
            // In overdraft, closing the only line can strand the
            // company with site bills and no way to buy another
            // bus. If those bills exceed the cost of this bus, give
            // a previously paying service one more round against
            // rivals, at most another year. Keep the same loss clock.
            let round = f64::from(line.round);
            let retry = trip == Some(Trip::RecoveringBus)
                && self.competing
                && company.lines.len() == 1
                && company.money < 0
                // A worn bus needs evidence of continued use.
                && (v.worn < 100 || line.load > 0 && line.income.is_some_and(|x| x > 0))
                && super::network::has_prices(company)
                && company.infrastructure.is_some_and(|i| {
                    line.income
                        .is_some_and(|fares| i.annual > fares.saturating_sub(line.profit))
                });
            let duration = if retry {
                round + round.min(crate::econ::YEAR)
            } else {
                round
            };
            self.quiet_lines.insert(
                line.id.0,
                QuietPeriod {
                    first,
                    count,
                    since,
                    trip,
                    bus_paid,
                    renewal,
                    sustained: elapsed >= duration,
                },
            );
        }
    }

    /// The line's annual costs still include the vehicle we just
    /// sold. If its fares can pay for the one bus left, let that
    /// same bus make a full round before closing the line too.
    fn after_bus_sale(&mut self, c: &super::Report, id: LineId, sold: VehicleId) {
        let Some(line) = c.lines.iter().find(|l| l.id == id) else {
            return;
        };
        let [a, b] = &line.vehicles[..] else {
            return;
        };
        let keep = if *a == sold { *b } else { *a };
        if c.infrastructure.is_none()
            || self.kind_of(line) != super::Kind::Bus
            || line.round == 0
            || line.problems != 0
            || line.profit >= 0
            || !line.vehicles.contains(&sold)
            || keep == sold
            || c.on(line).count() != 2
        {
            return;
        }
        let Some(v) = c.on(line).find(|v| v.id == keep && !v.idle) else {
            return;
        };
        let Some(fares) = line.income else {
            return;
        };
        if self
            .bus_models
            .iter()
            .any(|m| m.model == v.model && m.running > 0 && fares >= m.running)
        {
            // A rejected sale or a different survivor will not
            // match the vehicle and count at the next observation.
            self.quiet_lines.insert(
                id.0,
                QuietPeriod {
                    first: keep,
                    count: 1,
                    since: v.age,
                    trip: Some(Trip::RecoveringBus),
                    bus_paid: false,
                    renewal: false,
                    sustained: false,
                },
            );
        }
    }

    pub(super) fn recently_tuned(&self, line: &AiLine, now: Instant) -> bool {
        let wait = self.profile.think_after(self.speed) * TUNE_LOOKS;
        self.tuned
            .iter()
            .any(|(id, at)| *id == line.id && now.saturating_duration_since(*at) < wait)
    }

    fn tune_later(&mut self, line: LineId, now: Instant) {
        self.tuned.retain(|(l, _)| *l != line);
        self.tuned.push((line, now));
    }

    /// One paid leg can justify a return bus while competing for
    /// the first passengers. Require an entire busload left behind.
    /// The extra vehicle still needs its own price, garage approach
    /// and a return that covers the bank schedule. There must be
    /// time left for a full round before the last payment.
    fn early_return_bus(&self, c: &super::Report, line: &AiLine) -> bool {
        let [loan] = &c.owed[..] else {
            return false;
        };
        let until_due = u64::from(loan.months_left) * u64::from(c.month);
        self.profile.difficulty == super::AiDifficulty::Hard
            && self.competing
            && c.lines.len() <= 2
            && super::network::has_prices(c)
            && crate::money::Books::complete_terms(c)
            && until_due >= 1_000 * u64::from(line.round)
            && line.stops.len() == 2
            && line.income.is_some_and(|x| x > 0)
            && line.load == 100
            && self.needs_return(c, line)
            && Brain::seasoned(c, line, 0.5)
            && super::network::bus_ends(c, line)
                .is_some_and(|[a, b]| a.flat_distance(b) >= super::INTERCITY_FROM)
    }

    /// Before renewing a vehicle, check whether a service is ready
    /// to be cut. Otherwise keep the normal order of expansions and
    /// sales.
    fn task(&self, company: &super::Report, now: Instant, room: bool) -> Option<Task> {
        // Changed lately: left as it is a while.
        let tuned = |line: &AiLine| self.recently_tuned(line, now);
        let lines = self.road_lines(company);
        // A queue can persist across many looks, especially on Hard. Do
        // not count it again until the newest addition has had a full
        // round. Respect the opening fleet's scheduled departures.
        let can_expand = |line: &AiLine, vehicles: &[&AiVehicle]| {
            room && !vehicles.is_empty()
                && line.problems == 0
                && line.income.is_none_or(|_| line.profit > 0)
                && !self.owed.iter().any(|o| o.line == line.id)
                && (vehicles
                    .iter()
                    .all(|v| f64::from(v.age) * crate::econ::YEAR / 12.0 >= f64::from(line.round))
                    || matches!(vehicles, [v] if !v.idle) && self.early_return_bus(company, line))
        };
        // The most worn of its road vehicles past its life.
        let worn = lines
            .iter()
            .flat_map(|l| company.on(l).map(move |v| (*l, v)))
            .filter(|(l, v)| {
                v.worn >= self.profile.replace_at
                    && !self
                        .quiet_lines
                        .get(&l.id.0)
                        .is_some_and(|p| p.renewal && !p.sustained)
            })
            .max_by_key(|(_, v)| v.worn);
        if let Some((line, v)) = worn {
            // Do not renew a vehicle that should already be sold.
            // Replacing resets its age. Waiting to afford the replacement
            // also blocks the sale of a different line that's losing cash.
            if let Some(sale) = self.cut_service(company, now) {
                return Some(sale);
            }
            return Some(Task::Replace {
                vehicle: v.id,
                cargo: self.cargo_of(line),
                line: line.name.as_str().to_owned(),
            });
        }
        if company.money <= 0 {
            return self.cut_service(company, now);
        }
        // Compare the cost of serving the actual queues before giving
        // scarce cash to whichever passenger line happens to sort first.
        // Leave the normal turn order of truck and bus tasks intact.
        let mut full = None;
        let mut best = 0.0;
        let mut spare = None;
        for &l in &lines {
            if tuned(l) {
                continue;
            }
            let busy = self
                .freight
                .get(&l.id.0)
                .and_then(|s| s.more_trucks(l, self.profile.add_above))
                .unwrap_or_else(|| {
                    self.full(l) || self.needs_return(company, l) || self.backlogged(l)
                });
            if !busy || self.road_depot(company, l).is_none() {
                continue;
            }
            let fleet = company.on(l).collect::<Vec<_>>();
            if fleet.len() >= usize::from(self.profile.buses_most) || !can_expand(l, &fleet) {
                continue;
            }
            if self.kind_of(l) != super::Kind::Bus
                || !self.price_relief(l, self.seen_bus)
                || self.bus_models.is_empty()
            {
                full.get_or_insert(l);
                break;
            }
            let cash = spare.get_or_insert_with(|| super::network::Relief::new(self, company));
            if let Some((_, score)) = self.relief_bus(company, l, &self.bus_models, cash)
                && score > best
            {
                best = score;
                full = Some(l);
            }
        }
        if let Some(line) = full
            && (self.profile.difficulty == super::AiDifficulty::Easy || self.spendable() > 0)
        {
            return Some(Task::Add { line: line.clone() });
        }
        // A cargo railway of its own with no train: one, once its money
        // buys it. Run 73's Normal AI, its line dearer than reckoned, had
        // no money for its train, gave the line up and left it idle.
        if room && self.spendable() >= TRAIN_MONEY {
            for line in company.lines.iter().filter(|l| {
                self.memo.rail_lines.contains(&l.id.0)
                    && !self.fleet_stopped(l.id)
                    && company.on(l).next().is_none()
            }) {
                if let (Some(cargo), Some(depot)) = (self.cargo_of(line), rail_depot(company, line))
                {
                    return Some(Task::Train {
                        line: line.clone(),
                        cargo,
                        depot,
                        engine: Text::lossy(""),
                    });
                }
            }
        }
        // A looped rail line whose trains run full, cargo waiting: another,
        // at its rail depot by its first station, up to one more than its
        // signalled loops (n loops pass n + 1 trains on single track).
        for (line, loops) in company.lines.iter().filter_map(|l| {
            self.memo
                .looped
                .iter()
                .find(|(id, _)| *id == l.id.0)
                .map(|(_, n)| (l, usize::from(*n)))
        }) {
            let trains = company.on(line).collect::<Vec<_>>();
            let Some(first) = trains.first() else {
                continue;
            };
            // Waiting stock before the inaugural delivery is not evidence
            // that a second train can pay. Let every existing train make a
            // round and check the line's observed net, including upkeep.
            if self.fleet_stopped(line.id)
                || trains.len() > loops
                || !self.full(line)
                || self.clearing_queue(line)
                || tuned(line)
                || !can_expand(line, &trains)
            {
                continue;
            }
            let Some(cargo) = self.cargo_of(line) else {
                continue;
            };
            let Some(depot) = rail_depot(company, line) else {
                continue;
            };
            return Some(Task::Train {
                line: line.clone(),
                cargo,
                depot,
                engine: first.model.clone(),
            });
        }
        self.cut_service(company, now)
    }

    fn cut_service(&self, company: &super::Report, now: Instant) -> Option<Task> {
        let tuned = |line: &AiLine| self.recently_tuned(line, now);
        // Carrying no one: run for a while, earned nothing at all, and no
        // one aboard or waiting for it. Its vehicles sold, then the line
        // closed, without waiting for it to settle: nothing it might earn
        // later is worth what it costs. A train's first paying trip may take
        // months, its loads waited for at each end; one with riders aboard
        // or waiting is on its way (run 45 closed a passenger train, its
        // stations fed by buses, before its first trip had paid).
        for line in company.lines.iter() {
            let vehicles = company.on(line);
            let Some(oldest) = vehicles.clone().max_by_key(|v| v.worn) else {
                continue;
            };
            // A chain's line waits on its chain's young lines' cargo, unless
            // none of its chain carries anything.
            if self.chain_young(company, line) && !self.chain_dead(company, line) {
                continue;
            }
            // Zero load is unknown. A new bus can leave the depot
            // behind a rival and reach the next queue first on its
            // second return. Wait for the usual third round to price
            // those tickets before giving up the only vehicle.
            let rounds = if line.problems == 0
                && line.vehicles.len() == 1
                && self.competing
                && super::network::has_prices(company)
                && self.kind_of(line) == super::Kind::Bus
            {
                super::ROUNDS_JUDGED
            } else {
                super::ROUNDS_DEAD
            };
            if oldest.worn < DEAD_AFTER
                || line.income.is_none_or(|i| i > 0)
                || line.load > 0
                || line.waiting > 0
                || self
                    .quiet_lines
                    .get(&line.id.0)
                    .is_some_and(|s| s.delivery() && !s.sustained)
                || !Brain::seasoned(company, line, rounds)
            {
                continue;
            }
            let multiple = vehicles.take(2).count() >= 2;
            if multiple && !tuned(line) {
                return Some(Task::Sell {
                    vehicle: oldest.id,
                    id: line.id,
                    line: line.name.as_str().to_owned(),
                    why: "carrying no one",
                });
            }
            if multiple {
                continue;
            }
            return Some(Task::Close {
                vehicle: oldest.id,
                line: line.id,
                name: line.name.as_str().to_owned(),
                dead: true,
            });
        }
        // Settled, near empty or losing money: its most worn sold; a
        // line down to its last that lost money over its year closed, as a
        // player gives up a line that does not pay: its rail lines too, a
        // train running at a loss the dearest of all (the long run's lost
        // 0.6 to 1 million a year each).
        for line in company.lines.iter() {
            let vehicles = company.on(line).collect::<Vec<_>>();
            // Not before its vehicles have had time for the rounds its
            // money is judged by: a round between two towns takes most of
            // a year, a fare is paid where a rider gets off, and run 76's
            // Hard AI closed a line between towns that had lost 15,717 in
            // its first year, where the same line took 184,000 to 316,000
            // a year in runs 68 and 70.
            if vehicles.is_empty()
                || vehicles.iter().any(|v| v.worn < SETTLED)
                || self.chain_young(company, line)
                || !Brain::seasoned(company, line, super::ROUNDS_JUDGED)
                || self
                    .freight
                    .get(&line.id.0)
                    .is_some_and(|s| s.awaiting_delivery(line, &vehicles))
            {
                continue;
            }
            // A truck can be empty on the way home, a train can
            // run longer than the annual ledger, and a quiet bus can
            // fill on its next leg. A full round distinguishes these
            // from persistent overcapacity or lost traffic.
            if self
                .quiet_lines
                .get(&line.id.0)
                .is_some_and(|s| !s.sustained)
            {
                continue;
            }
            let losing = line.profit < 0;
            let why = if self.empty(line) {
                "running near empty"
            } else if losing {
                "losing money"
            } else {
                continue;
            };
            let v = vehicles.iter().max_by_key(|v| v.worn)?;
            if vehicles.len() >= 2 {
                if tuned(line) {
                    continue;
                }
                return Some(Task::Sell {
                    vehicle: v.id,
                    id: line.id,
                    line: line.name.as_str().to_owned(),
                    why,
                });
            }
            if losing_much(line) {
                return Some(Task::Close {
                    vehicle: v.id,
                    line: line.id,
                    name: line.name.as_str().to_owned(),
                    dead: false,
                });
            }
        }
        None
    }

    /// Care of its lines at a look, if any is due: Some if it took a task,
    /// with its first want.
    pub(super) fn upkeep(
        &mut self,
        company: &super::Report,
        now: Instant,
        room: bool,
    ) -> Option<Option<Out>> {
        self.observe_quiet_lines(company);
        self.observe_freight(company);
        self.observe_trains(company);
        self.observe_bus_queues(company);
        let task = self.task(company, now, room)?;
        // A line given a vehicle or losing one: when, for its next.
        let tuned = match &task {
            Task::Add { line } | Task::Train { line, .. } => Some(line.id),
            Task::Sell { id, .. } => Some(*id),
            Task::Replace { .. } | Task::Close { .. } => None,
        };
        if let Some(id) = tuned {
            self.tune_later(id, now);
        }
        match task {
            Task::Replace {
                vehicle,
                cargo,
                line,
            } => {
                // Every usable model costs at least one. With no
                // spare cash we need no catalogue to know that.
                let budget = self.renewal_budget();
                if budget <= 0 {
                    self.wait_to_replace(vehicle, 1, WaitFor::Cash, now);
                    return Some(None);
                }
                if self.renewal.is_some_and(|r| {
                    r.vehicle == vehicle
                        && now < r.retry
                        && budget < r.price
                        && match r.wait {
                            WaitFor::Cash => true,
                            WaitFor::Fares => self.can_wait_for_fares(),
                            WaitFor::SoleBus(end) => self
                                .earning_bus(vehicle)
                                .is_some_and(|(v, _, _)| v.age < end),
                            WaitFor::SameTruck(running) => !self.can_keep_truck(r.price, running),
                        }
                }) {
                    self.rest(now);
                    return Some(None);
                }
                self.stage = Stage::Upkeep(Upkeep::Models {
                    vehicle,
                    cargo,
                    line,
                });
                Some(None)
            }
            Task::Add { line } => {
                let depot = self.road_depot(company, &line)?.clone();
                // Reject a known unaffordable quote early. Prices can
                // still change before we actually buy and assign it.
                let cargo = self.memo.cargo_lines.iter().any(|(id, _)| *id == line.id.0);
                let price = if cargo {
                    self.freight
                        .get(&line.id.0)
                        .and_then(|s| s.model())
                        .map(super::road_runs)
                        .or(self.seen_truck)
                } else if self.price_relief(&line, self.seen_bus) {
                    // Already checked the route-specific bid. Do not
                    // substitute the generic bus price here.
                    None
                } else {
                    self.seen_bus
                };
                #[allow(clippy::cast_precision_loss)]
                if price.is_some_and(|p| p.price > self.available(Some((&line, p))) as f64) {
                    return None;
                }
                let reason = if self.backlogged(&line) && !self.full(&line) {
                    "passengers still waiting after a round"
                } else {
                    "running full"
                };
                self.topping = Some(super::Dispatch {
                    line: line.id,
                    depot,
                    reason: Some(reason),
                });
                self.stage = Stage::Models;
                Some(None)
            }
            Task::Train {
                line,
                cargo,
                depot,
                engine,
            } => {
                self.say(if engine.as_str().is_empty() {
                    format!("buys a train for {}, which has none", line.name.as_str())
                } else {
                    format!(
                        "buys another train for {}, running full",
                        line.name.as_str()
                    )
                });
                self.stage = Stage::Upkeep(Upkeep::TrainWagons {
                    line: line.id,
                    cargo,
                    order: TrainOrder::Buy(depot),
                    engine,
                });
                Some(None)
            }
            Task::Sell {
                vehicle,
                line,
                why,
                id,
            } => {
                self.say(format!("sells a vehicle from {line}, {why}"));
                let action = Action::SellVehicle {
                    vehicles: BoundedVec::new(vec![vehicle]).ok()?,
                };
                self.stage = Stage::Upkeep(Upkeep::Sold { vehicle, tries: 0 });
                let out = self.act(&action, now);
                if out.is_some() {
                    self.after_bus_sale(company, id, vehicle);
                } else {
                    self.rest(now);
                }
                Some(out)
            }
            Task::Close {
                vehicle,
                line,
                name,
                dead,
            } => {
                let closing = company.lines.iter().find(|l| l.id == line);
                let lost = closing.map_or(0, |l| -l.profit);
                if let Some(closing) = closing {
                    self.remember_closed(closing);
                }
                if dead {
                    self.say(format!(
                        "closes {name}, which earned nothing and cost {lost}"
                    ));
                } else {
                    self.say(format!("closes {name}, which lost {lost} over its year"));
                }
                let action = Action::SellVehicle {
                    vehicles: BoundedVec::new(vec![vehicle]).ok()?,
                };
                self.stage = Stage::Upkeep(Upkeep::Closing {
                    line,
                    vehicle,
                    tries: 0,
                });
                let out = self.act(&action, now);
                if out.is_none() {
                    self.rest(now);
                }
                Some(out)
            }
        }
    }

    pub(super) fn upkeep_poll(&mut self, stage: Upkeep, now: Instant) -> Option<Out> {
        match stage {
            Upkeep::Models { cargo, .. } => {
                let mode = if cargo.is_some() { TRUCK } else { BUS };
                self.ask(
                    AiQuestion::Models {
                        mode: Text::lossy(mode),
                        cargo,
                    },
                    now,
                )
            }
            Upkeep::TrainWagons { cargo, .. } => self.ask(
                AiQuestion::Models {
                    mode: Text::lossy(train::TRAIN),
                    cargo: Some(cargo),
                },
                now,
            ),
            Upkeep::TrainEngines { .. } => self.ask(
                AiQuestion::Models {
                    mode: Text::lossy(train::TRAIN),
                    cargo: None,
                },
                now,
            ),
            Upkeep::Replaced { .. }
            | Upkeep::Sold { .. }
            | Upkeep::Closing { .. }
            | Upkeep::Deleted { .. }
            | Upkeep::TrainBought { .. }
            | Upkeep::TrainAssigned { .. } => self.ask(AiQuestion::Company, now),
        }
    }

    fn renewal_budget(&self) -> i64 {
        let cash = self.spendable();
        let Some(c) = self.company.as_ref() else {
            return 0;
        };
        if cash <= 0 || c.infrastructure.is_none() || c.owed.is_empty() && c.loans == 0 {
            return cash;
        }
        let available = c.money.saturating_sub(self.committed());
        cash.min(crate::money::Books::of(c).renewal_limit(c, available))
    }

    /// Hard starts renewing at 90%. When one bus earns the whole
    /// company's living, a slower replacement can cost it the route.
    /// Wait for fares only while the bus has life left, its earnings
    /// cover all the buildings and there are no other commitments.
    fn can_wait_for_fares(&self) -> bool {
        self.competing
            && self.company.as_ref().is_some_and(|c| {
                c.loans == 0
                    && c.owed.is_empty()
                    && c.lines.len() == 1
                    && c.vehicles.len() == 1
                    && c.vehicles[0].worn < 100
                    && crate::money::Books::of(c).earning > 0
            })
    }

    /// Easy may save for its only bus. On a working network
    /// Hard may save for the last renewal if no other vehicle
    /// is due and the other routes already pay for every site.
    /// The bus itself must also cover those bills on its own.
    fn earning_bus(&self, vehicle: VehicleId) -> Option<(&AiVehicle, &AiLine, i64)> {
        let c = self.company.as_ref()?;
        if self.committed() != 0 || c.loans != 0 || !c.owed.is_empty() || c.month == 0 {
            return None;
        }
        let v = c.vehicles.iter().find(|v| v.id == vehicle)?;
        let id = v.line?;
        let line = c.lines.iter().find(|l| l.id == id)?;
        let bills = c.infrastructure?.annual;
        if v.idle
            || v.age == 0
            || !(100..200).contains(&v.worn)
            || line.load < 50
            || line.problems != 0
            || line.income? <= 0
            || line.profit <= bills
        {
            return None;
        }
        if c.vehicles.len() == 1 && c.lines.len() == 1 {
            return Some((v, line, line.profit.saturating_sub(bills)));
        }
        if self.profile.difficulty != super::AiDifficulty::Hard
            || !self.competing
            || c.lines.len() < 3
            || line.vehicles[..] != [vehicle]
            || c.vehicles
                .iter()
                .any(|u| u.id != vehicle && (u.idle || u.worn >= self.profile.replace_at))
        {
            return None;
        }
        let other = c
            .lines
            .iter()
            .filter(|l| l.id != id)
            .try_fold(0i64, |sum, l| {
                (l.problems == 0 && l.profit > 0 && !l.vehicles.is_empty())
                    .then(|| sum.saturating_add(l.profit))
            })?;
        (other > bills).then_some((v, line, line.profit))
    }

    /// The cheaper bus is affordable now. Wait only if the
    /// measured annual surplus could close the gap in one round
    /// after the usual reserve. Allow two rounds for fares to
    /// arrive in batches. Always check actual cash before buying.
    #[allow(clippy::cast_precision_loss)]
    fn wait_for_bus(&self, vehicle: VehicleId, price: i64, budget: i64) -> Option<WaitFor> {
        let c = self.company.as_ref()?;
        let (v, line, net) = self.earning_bus(vehicle)?;
        let end = if let Some(r) = self.renewal
            && r.vehicle == v.id
            && let WaitFor::SoleBus(end) = r.wait
        {
            end
        } else {
            let free = net as f64 * (100 - self.profile.reserve_percent) as f64 / 100.0;
            if free * f64::from(line.round) / crate::econ::YEAR < (price - budget) as f64 {
                return None;
            }
            let months = (2_000 * u64::from(line.round)).div_ceil(u64::from(c.month));
            v.age.checked_add(u16::try_from(months).ok()?)?
        };
        (v.age < end).then_some(WaitFor::SoleBus(end))
    }

    fn can_keep_truck(&self, price: i64, running: i64) -> bool {
        self.company.as_ref().is_some_and(|c| {
            self.committed() == 0
                && self.profile.action_gap.as_millis() * u128::from(self.speed.max(100))
                    <= u128::from(c.month) * 100
                && crate::money::Books::keep_truck(c, price, running)
        })
    }

    fn wait_to_replace(&mut self, vehicle: VehicleId, price: i64, wait: WaitFor, now: Instant) {
        if self.renewal.is_none_or(|r| r.vehicle != vehicle) {
            self.say("waits for money to replace a vehicle".into());
        }
        // A bill can temporarily put even the cheaper bus out of
        // reach. Keep the original deadline across that cash retry.
        let wait = match (wait, self.renewal) {
            (WaitFor::Cash, Some(r))
                if r.vehicle == vehicle && matches!(r.wait, WaitFor::SoleBus(_)) =>
            {
                r.wait
            }
            _ => wait,
        };
        self.renewal = Some(Renewal {
            vehicle,
            price,
            wait,
            retry: now + std::time::Duration::from_secs(180),
        });
        self.rest(now);
    }

    /// The models of a worn vehicle's kind: the best of the year in its
    /// place, its line and orders kept.
    pub(super) fn upkeep_models(
        &mut self,
        stage: Upkeep,
        models: Vec<AiModel>,
        now: Instant,
    ) -> Option<Out> {
        let (vehicle, line) = match stage {
            Upkeep::Models { vehicle, line, .. } => (vehicle, line),
            Upkeep::TrainWagons {
                line,
                order,
                engine,
                ..
            } => {
                // Keep all compatible wagons. The largest one may
                // cost too much or be too heavy for an available engine.
                let wagons: Vec<_> = models
                    .into_iter()
                    .filter(|m| m.capacity > 0 && m.power == 0)
                    .collect();
                if wagons.is_empty() {
                    self.tune_later(line, now);
                    self.rest(now);
                    return None;
                }
                self.stage = Stage::Upkeep(Upkeep::TrainEngines {
                    line,
                    order,
                    engine,
                    wagons,
                });
                return None;
            }
            Upkeep::TrainEngines {
                line,
                order,
                engine,
                wagons,
            } => {
                return match order {
                    TrainOrder::Buy(depot) => {
                        self.buy_second_train(line, &depot, &engine, &wagons, &models, now)
                    }
                    TrainOrder::Quote(mut check) => {
                        if let Some((loco, car, n)) =
                            self.additional_train(line, &models, &wagons, &engine)
                        {
                            let count = i64::try_from(n).unwrap_or(i64::MAX);
                            check.train_price =
                                loco.price.saturating_add(car.price.saturating_mul(count));
                            self.stage = Stage::Expand(check);
                        } else {
                            self.tune_later(line, now);
                            self.rest(now);
                        }
                        None
                    }
                };
            }
            _ => return None,
        };
        // For the riders its line has: a full line's seats, else a new
        // town line's few.
        let bus = self.company.as_ref().and_then(|c| {
            let id = c.vehicles.iter().find(|v| v.id == vehicle)?.line?;
            c.lines
                .iter()
                .find(|l| l.id == id && self.kind_of(l) == super::Kind::Bus)
        });
        let seats = bus.filter(|l| !self.full(l)).map(|_| super::TOWN_RIDERS);
        let Some(usual) = self.pick_model(&models, seats) else {
            self.say("found no vehicle to replace it with".into());
            self.rest(now);
            return None;
        };
        let budget = self.renewal_budget();
        let keep = bus.and_then(|l| self.keep_bus(l, vehicle, usual, &models));
        if let Some(bid) = &keep
            && bid.model.price > budget
            && usual.price <= budget
        {
            let wait = if self.can_wait_for_fares() {
                Some(WaitFor::Fares)
            } else if bid.may_wait {
                self.wait_for_bus(vehicle, bid.model.price, budget)
            } else {
                None
            };
            if let Some(wait) = wait {
                self.wait_to_replace(vehicle, bid.model.price, wait, now);
                return None;
            }
        }
        let usual = keep
            .map(|b| b.model)
            .filter(|m| m.price <= budget)
            .unwrap_or(usual);
        let model = bus
            .and_then(|l| self.larger_bus(l, usual, &models))
            .filter(|m| m.price <= budget)
            .unwrap_or(usual);
        if model.price > budget {
            let same = self.company.as_ref().is_some_and(|c| {
                let ([v], [line]) = (&c.vehicles[..], &c.lines[..]) else {
                    return false;
                };
                v.id == vehicle
                    && v.worn >= 100
                    && v.model == model.model
                    && self.kind_of(line) == super::Kind::Truck
            });
            if !same || !self.can_keep_truck(model.price, model.running) {
                let wait = if same {
                    WaitFor::SameTruck(model.running)
                } else {
                    WaitFor::Cash
                };
                self.wait_to_replace(vehicle, model.price, wait, now);
                return None;
            }
        }
        self.renewal = None;
        let action = Action::ReplaceVehicle(ReplaceVehicle {
            vehicle,
            consist: BoundedVec::new(vec![ReplacedPart {
                part: ConsistPart {
                    model: model.model.clone(),
                    reversed: false,
                    loads: BoundedVec::default(),
                    color: tint(&self.seat),
                },
                kept: None,
            }])
            .ok()?,
            groups: BoundedVec::new(vec![1]).ok()?,
            multiple_units: BoundedVec::new(vec![Text::lossy("")]).ok()?,
        });
        self.stage = Stage::Upkeep(Upkeep::Replaced { vehicle, tries: 0 });
        let out = self.act(&action, now);
        if out.is_some() {
            self.say(format!("replaces a worn-out vehicle on {line}"));
        } else {
            self.rest(now);
        }
        out
    }

    pub(super) fn upkeep_company(
        &mut self,
        stage: Upkeep,
        company: &AiCompany,
        now: Instant,
    ) -> Option<Out> {
        let (done, next) = match stage {
            Upkeep::Replaced { vehicle, tries } => (
                company
                    .vehicles
                    .iter()
                    .any(|v| v.id == vehicle && v.worn < SETTLED),
                Upkeep::Replaced {
                    vehicle,
                    tries: tries + 1,
                },
            ),
            Upkeep::Sold { vehicle, tries } => (
                company.vehicles.iter().all(|v| v.id != vehicle),
                Upkeep::Sold {
                    vehicle,
                    tries: tries + 1,
                },
            ),
            // Its last vehicle gone: the line deleted.
            Upkeep::Closing {
                line,
                vehicle,
                tries,
            } if company.vehicles.iter().all(|v| v.id != vehicle) => {
                let action = Action::EditLine(EditLine {
                    line,
                    change: LineChange::Delete,
                });
                self.stage = Stage::Upkeep(Upkeep::Deleted {
                    line,
                    tries: 0,
                    release: Vec::new(),
                });
                let out = self.act(&action, now);
                if out.is_none() {
                    self.stage = Stage::Upkeep(Upkeep::Closing {
                        line,
                        vehicle,
                        tries,
                    });
                    self.wake = Some(now + SETTLE);
                }
                return out;
            }
            Upkeep::Closing {
                line,
                vehicle,
                tries,
            } => (
                false,
                Upkeep::Closing {
                    line,
                    vehicle,
                    tries: tries + 1,
                },
            ),
            Upkeep::Deleted {
                line,
                tries,
                release,
            } => {
                let gone = company.lines.iter().all(|l| l.id != line);
                if gone && !release.is_empty() {
                    self.memo.served.retain(|key| !release.contains(key));
                }
                (
                    gone,
                    Upkeep::Deleted {
                        line,
                        tries: tries + 1,
                        release,
                    },
                )
            }
            Upkeep::TrainBought {
                line,
                before,
                tries,
            } => {
                let new = self.purchase(company, &before);
                if let Some(vehicle) = new {
                    let action = Action::AssignLine(AssignLine {
                        vehicles: BoundedVec::new(vec![vehicle]).ok()?,
                        line: Some(line),
                        first_stop: None,
                    });
                    self.stage = Stage::Upkeep(Upkeep::TrainAssigned {
                        line,
                        vehicle,
                        tries: 0,
                    });
                    let out = self.act(&action, now);
                    if out.is_none() {
                        self.stage = Stage::Upkeep(Upkeep::TrainBought {
                            line,
                            before,
                            tries,
                        });
                        self.wake = Some(now + SETTLE);
                    }
                    return out;
                }
                if tries >= CONFIRM_TRIES {
                    self.stop_fleet(line);
                }
                (
                    false,
                    Upkeep::TrainBought {
                        line,
                        before,
                        tries: tries + 1,
                    },
                )
            }
            Upkeep::TrainAssigned {
                line,
                vehicle,
                tries,
            } => {
                let runs = company
                    .vehicles
                    .iter()
                    .any(|v| v.id == vehicle && v.line == Some(line));
                if runs {
                    self.say("runs another train through its passing loops".into());
                } else if tries >= CONFIRM_TRIES {
                    if !self.may_act(now) {
                        self.retry(
                            Stage::Upkeep(Upkeep::TrainAssigned {
                                line,
                                vehicle,
                                tries,
                            }),
                            tries,
                            now,
                        );
                        return None;
                    }
                    self.stop_fleet(line);
                    self.rest(now);
                    return self.return_idle(company, line, vehicle, now);
                }
                (
                    runs,
                    Upkeep::TrainAssigned {
                        line,
                        vehicle,
                        tries: tries + 1,
                    },
                )
            }
            Upkeep::Models { .. } | Upkeep::TrainWagons { .. } | Upkeep::TrainEngines { .. } => {
                return None;
            }
        };
        let tries = match &next {
            Upkeep::Replaced { tries, .. }
            | Upkeep::Sold { tries, .. }
            | Upkeep::Closing { tries, .. }
            | Upkeep::Deleted { tries, .. }
            | Upkeep::TrainBought { tries, .. }
            | Upkeep::TrainAssigned { tries, .. } => *tries,
            Upkeep::Models { .. } | Upkeep::TrainWagons { .. } | Upkeep::TrainEngines { .. } => 0,
        };
        if done || tries > CONFIRM_TRIES {
            if !done {
                self.say("its vehicle's change did not come".into());
            }
            self.rest(now);
        } else {
            self.retry(Stage::Upkeep(next), tries, now);
        }
        None
    }
}

impl Brain {
    /// Reprice an addition or a replacement at this year's catalogue.
    fn buy_second_train(
        &mut self,
        line: LineId,
        depot: &AiDepot,
        engine: &ResName,
        cars: &[AiModel],
        models: &[AiModel],
        now: Instant,
    ) -> Option<Out> {
        let Some((engine, wagon, wagons)) = self.additional_train(line, models, cars, engine)
        else {
            self.say("no affordable train can earn its cost on this line".into());
            self.rest(now);
            return None;
        };
        let color = tint(&self.seat);
        let part = |m: &AiModel| ConsistPart {
            model: m.model.clone(),
            reversed: false,
            loads: BoundedVec::default(),
            color,
        };
        let mut consist = vec![part(engine)];
        consist.extend(std::iter::repeat_n(part(wagon), wagons));
        let n = consist.len();
        let action = Action::BuyVehicle(BuyVehicle {
            depot: ConstructionRef {
                file: depot.file.clone(),
                at: depot.at,
            },
            consist: BoundedVec::new(consist).ok()?,
            groups: BoundedVec::new(vec![1; n]).ok()?,
            multiple_units: BoundedVec::new(vec![Text::lossy(""); n]).ok()?,
            depot_index: 0,
        });
        let before = self
            .company
            .as_ref()
            .map(|c| c.vehicles.iter().map(|v| v.id).collect())
            .unwrap_or_default();
        self.model = Some(engine.clone());
        self.stage = Stage::Upkeep(Upkeep::TrainBought {
            line,
            before,
            tries: 0,
        });
        let out = self.act(&action, now);
        if out.is_none() {
            self.rest(now);
        }
        out
    }
}
