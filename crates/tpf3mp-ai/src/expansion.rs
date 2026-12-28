//! Add passing loops one at a time to a working single-track line.
//! Save only the surveyed site. The track and both exits must still be
//! observable in the driving game before upkeep may send another train.

use std::time::Instant;

use serde::{Deserialize, Serialize};
use tpf3mp_bridge::ai::{AiAnswer, AiCompany, AiLine, AiQuestion, AiRailPath};
use tpf3mp_proto::{
    BoundedVec,
    action::{Action, LineId, Pos, StationId, VehicleId},
};

use super::{Brain, COLLISION, CONFIRM_TRIES, Memo, Out, Stage, train::RailProject, upkeep};
use crate::{econ, place::P, rail};

/// A line keeps its place across driver changes, including while it waits
/// for an order to reach the world. Never repeat an unconfirmed build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Progress {
    Single,
    SidingSent,
    SignalsSent(i32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopSite {
    line: LineId,
    stops: [StationId; 2],
    /// Main track nodes and headings in millionths of a radian.
    span: BoundedVec<(Pos, i32), 5>,
    left: bool,
    capacity: u32,
    train_price: i64,
    progress: Progress,
}

impl Memo {
    pub(super) fn keep_loop(&mut self, site: LoopSite) {
        // A bounded amount of planning data, even in a very old company.
        if self.deferred.len() < 32
            && !self
                .deferred
                .iter()
                .any(|s| s.line == site.line && s.span == site.span)
        {
            self.deferred.push(site);
        }
    }
}

impl LoopSite {
    #[allow(clippy::cast_possible_truncation)]
    pub(super) fn planned(
        p: &RailProject,
        line: LineId,
        stops: [StationId; 2],
        (k, side): (usize, f64),
    ) -> Option<Self> {
        let (engine, car) = p.train.as_ref()?;
        let cars = u32::try_from(p.wagons_most).ok()?;
        let span = p
            .nodes
            .get(k..=k + p.loop_edges())?
            .iter()
            .map(|n| (n.at.pos(), (n.heading * 1_000_000.0).round() as i32))
            .collect();
        Some(Self {
            line,
            stops,
            span: BoundedVec::new(span).ok()?,
            left: side > 0.0,
            capacity: cars.saturating_mul(car.capacity),
            train_price: engine
                .price
                .saturating_add(car.price.saturating_mul(cars.into())),
            progress: Progress::Single,
        })
    }

    fn nodes(&self) -> Option<Vec<rail::Node>> {
        let nodes: Vec<_> = self
            .span
            .iter()
            .map(|(pos, angle)| rail::Node::on(P::of(*pos), f64::from(*angle) / 1_000_000.0))
            .collect();
        let edges = nodes.len().checked_sub(1)?;
        ((rail::LOOP_EDGES..=rail::LOOP_EDGES_LONG).contains(&edges) && rail::suitable_span(&nodes))
            .then_some(nodes)
    }

    fn side(&self) -> f64 {
        if self.left { 1.0 } else { -1.0 }
    }

    fn paths(&self, year: i32) -> Option<rail::LoopPaths> {
        let nodes = self.nodes()?;
        rail::LoopPaths::new(&nodes, 0, nodes.len() - 1, self.side(), year)
    }

    fn order(&self, year: i32) -> Option<Action> {
        match self.progress {
            Progress::Single => {
                let nodes = self.nodes()?;
                Some(Action::BuildTrack(rail::passing_loop(
                    &nodes,
                    0,
                    nodes.len() - 1,
                    self.side(),
                    year,
                )?))
            }
            Progress::SidingSent => Some(Action::PlaceSignals(self.paths(year)?.signals(year)?)),
            Progress::SignalsSent(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Check {
    pub(super) train_price: i64,
    line: LineId,
    siding: bool,
    tries: u32,
}

/// One sample per round of a passenger train. A queue can take more
/// than one round to clear after adding seats. A second departure can
/// still be full even when the new timetable already handles demand.
#[derive(Debug, Clone, Copy)]
pub(super) struct Queue {
    latest: VehicleId,
    age: u16,
    waiting: u32,
    clearing: bool,
}

impl Brain {
    pub(super) fn observe_trains(&mut self, company: &super::Report) {
        self.queues.retain(|id, _| {
            company
                .lines
                .iter()
                .any(|l| l.id.0 == *id && l.vehicles.len() > 1 && l.problems == 0)
        });
        for line in company
            .lines
            .iter()
            .filter(|l| l.vehicles.len() > 1 && l.problems == 0 && l.round > 0)
        {
            if self.kind_of(line) != super::Kind::Passengers {
                continue;
            }
            let Some(newest) = company.on(line).min_by_key(|v| (v.age, v.id.0)) else {
                continue;
            };
            let current = Queue {
                latest: newest.id,
                age: newest.age,
                waiting: line.waiting,
                clearing: false,
            };
            let Some(last) = self.queues.get_mut(&line.id.0) else {
                self.queues.insert(line.id.0, current);
                continue;
            };
            if last.latest != newest.id || newest.age < last.age {
                *last = current;
            } else if f64::from(newest.age - last.age) * econ::YEAR / 12.0 >= f64::from(line.round)
            {
                *last = Queue {
                    clearing: line.waiting < last.waiting,
                    ..current
                };
            }
        }
    }

    pub(super) fn clearing_queue(&self, line: &AiLine) -> bool {
        self.queues
            .get(&line.id.0)
            .is_some_and(|q| q.clearing || line.waiting < q.waiting)
    }

    pub(super) fn ready_loop(&self, company: &AiCompany, now: Instant) -> Option<Stage> {
        if self.memo.deferred.is_empty() || !self.may_act(now) || !self.chain.is_empty() {
            return None;
        }
        let free = self.spendable();
        // Keep the entire next round of instalments in reserve
        // (spendable). A proven Normal or Hard service can grow while
        // repaying the bank, once earnings cover the payments.
        let borrowing = company.loans > 0 || !company.owed.is_empty();
        let covered = !borrowing
            || (self.profile.difficulty != tpf3mp_proto::AiDifficulty::Easy
                && !company.owed.is_empty()
                && crate::money::Books::of(company).covered());
        self.memo.deferred.iter().enumerate().find_map(|(i, s)| {
            // Complete or abandon each earlier site before the next.
            if self.memo.deferred[..i].iter().any(|p| p.line == s.line) {
                return None;
            }
            if self
                .loop_budget
                .get(&s.line.0)
                .is_some_and(|cost| *cost > free)
            {
                return None;
            }
            let line = company.lines.iter().find(|l| l.id == s.line)?;
            let loops = self
                .memo
                .looped
                .iter()
                .find(|(id, _)| *id == s.line.0)
                .map_or(0, |(_, n)| usize::from(*n));
            if self.fleet_stopped(s.line)
                || !self.memo.rail_lines.contains(&s.line.0)
                || line.vehicles.len() != loops + 1
                || line.stops[..] != s.stops
                || line.problems > 0
            {
                return None;
            }
            // The same bottleneck that would merit another train:
            // a paying full round and a trainload waiting. A long
            // consist can show it is full on the loaded leg well
            // before a second platform's worth of stock has piled up.
            let backlog = if self.profile.difficulty != tpf3mp_proto::AiDifficulty::Easy
                && line.load.saturating_mul(2) >= self.profile.add_above
            {
                upkeep::CARGO_BACKLOG
            } else {
                s.capacity.max(upkeep::CARGO_BACKLOG)
            };
            if s.progress == Progress::Single
                && (!covered
                    || line.round == 0
                    || self.clearing_queue(line)
                    || self.recently_tuned(line, now)
                    || !line.vehicles.iter().all(|id| {
                        company
                            .vehicles
                            .iter()
                            .find(|v| v.id == *id && v.line == Some(line.id))
                            .is_some_and(|v| {
                                f64::from(v.age) * econ::YEAR / 12.0 >= f64::from(line.round)
                            })
                    })
                    || line.waiting < backlog
                    || line.profit <= 0
                    || line.income.is_none_or(|n| n <= 0)
                    || free <= s.train_price.max(upkeep::TRAIN_MONEY))
            {
                return None;
            }
            let check = Check {
                train_price: s.train_price,
                line: s.line,
                siding: false,
                tries: 0,
            };
            // Always finish confirming sent orders. Before *starting*
            // another siding, check that its actual train still sells
            // and earns enough to justify buying it.
            if s.progress != Progress::Single {
                return Some(Stage::Expand(check));
            }
            upkeep::rail_depot(company, line)?;
            let first = company.vehicles.iter().find(|v| v.line == Some(line.id))?;
            Some(Stage::Upkeep(upkeep::Upkeep::TrainWagons {
                line: line.id,
                cargo: self.cargo_of(line)?,
                engine: first.model.clone(),
                order: upkeep::TrainOrder::Quote(check),
            }))
        })
    }

    pub(super) fn check_loop(&mut self, check: Check, now: Instant) -> Option<Out> {
        let site = self.memo.deferred.iter().find(|s| s.line == check.line)?;
        let Some(paths) = site.paths(self.year()) else {
            return self.skip_loop(check, now);
        };
        let year = match site.progress {
            Progress::SignalsSent(year) => year,
            _ => self.year(),
        };
        self.ask(paths.question(check.siding, year), now)
    }

    fn skip_loop(&mut self, check: Check, now: Instant) -> Option<Out> {
        self.memo.deferred.retain(|s| s.line != check.line);
        self.loop_budget.remove(&check.line.0);
        self.say(format!(
            "could not confirm a passing loop on {}, keeps the previous train limit",
            check.line
        ));
        self.rest(now);
        None
    }

    pub(super) fn loop_answer(
        &mut self,
        check: Check,
        question: AiQuestion,
        answer: Result<AiAnswer, String>,
        now: Instant,
    ) -> Option<Out> {
        let i = self
            .memo
            .deferred
            .iter()
            .position(|s| s.line == check.line)?;
        let site = &self.memo.deferred[i];
        let year = self.year();
        match (question, answer) {
            (AiQuestion::RailPath { .. }, result) => {
                let state = match result {
                    Ok(AiAnswer::RailPath(state)) => state,
                    _ => AiRailPath::Unknown,
                };
                // The driver publishes its memo at intervals. If the last
                // order is already visible, carry on from the world. Never
                // move back and repeat an order on a late observation.
                match (state, check.siding, site.progress) {
                    (AiRailPath::Single, false, Progress::Single)
                    | (AiRailPath::Joined, true, Progress::SidingSent) => {
                        let Some(action) = site.order(year) else {
                            return self.skip_loop(check, now);
                        };
                        self.verdict(&action, now)
                    }
                    (AiRailPath::Joined, false, Progress::Single | Progress::SidingSent)
                    | (AiRailPath::Signalled, false, _) => {
                        self.memo.deferred[i].progress = match (state, site.progress) {
                            (AiRailPath::Joined, _) => Progress::SidingSent,
                            (_, Progress::SignalsSent(y)) => Progress::SignalsSent(y),
                            _ => Progress::SignalsSent(year),
                        };
                        self.stage = Stage::Expand(Check {
                            siding: true,
                            ..check
                        });
                        None
                    }
                    (AiRailPath::Signalled, true, Progress::SignalsSent(_)) => {
                        self.memo.deferred.remove(i);
                        if let Some((_, n)) = self
                            .memo
                            .looped
                            .iter_mut()
                            .find(|(id, _)| *id == check.line.0)
                        {
                            *n = n.saturating_add(1);
                        } else {
                            self.memo.looped.push((check.line.0, 1));
                        }
                        self.say(format!(
                            "confirmed both exits of a passing loop on {}",
                            check.line
                        ));
                        self.stage = Stage::Look;
                        None
                    }
                    _ if check.tries < CONFIRM_TRIES => {
                        self.retry(
                            Stage::Expand(Check {
                                siding: false,
                                tries: check.tries + 1,
                                ..check
                            }),
                            check.tries,
                            now,
                        );
                        None
                    }
                    _ => self.skip_loop(check, now),
                }
            }
            (AiQuestion::Verdict(payload), Ok(AiAnswer::Verdict(v)))
                if v.ok
                    && v.collisions == 0
                    && !v.messages.iter().any(|m| m.as_str() == COLLISION) =>
            {
                // A shortfall is temporary. Keep the surveyed site or a
                // built siding. When the money is available, check the
                // track and current price again before sending anything.
                let needed = v
                    .cost
                    .max(0)
                    .saturating_add(check.train_price.max(upkeep::TRAIN_MONEY));
                if needed > self.spendable() {
                    self.loop_budget.insert(check.line.0, needed);
                    self.say(format!(
                        "waits for {needed} for a passing loop and its next train"
                    ));
                    self.rest(now);
                    return None;
                }
                self.loop_budget.remove(&check.line.0);
                let Ok(action) = Action::from_payload(&payload) else {
                    return self.skip_loop(check, now);
                };
                let next = match (&action, site.progress) {
                    (Action::BuildTrack(_), Progress::Single) => Progress::SidingSent,
                    (Action::PlaceSignals(_), Progress::SidingSent) => Progress::SignalsSent(year),
                    _ => return self.skip_loop(check, now),
                };
                let out = self.act(&action, now)?;
                self.memo.deferred[i].train_price = check.train_price;
                self.memo.deferred[i].progress = next;
                self.stage = Stage::Look;
                self.wake = Some(now + self.profile.action_gap);
                Some(out)
            }
            _ => self.skip_loop(check, now),
        }
    }
}
