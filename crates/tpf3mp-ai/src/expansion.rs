//! Add one passing loop to a freight railway that opened on credit.
//! Save only the surveyed site. The track and both exits must still be
//! observable in the driving game before upkeep may send another train.

use std::time::Instant;

use serde::{Deserialize, Serialize};
use tpf3mp_bridge::ai::{AiAnswer, AiCompany, AiQuestion, AiRailPath};
use tpf3mp_proto::{
    BoundedVec, Text,
    action::{
        Action, EdgeEnds, Fraction, LineId, NewSignal, PlaceSignals, Pos, SignalEdge, StationId,
        TrackBuild,
    },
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
        if self.deferred.len() < 32 && !self.deferred.iter().any(|s| s.line == site.line) {
            self.deferred.push(site);
        }
    }
}

impl LoopSite {
    #[allow(clippy::cast_possible_truncation)]
    pub(super) fn planned(p: &RailProject, line: LineId, stops: [StationId; 2]) -> Option<Self> {
        let (k, side) = p.deferred?;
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

    fn siding(&self, year: i32) -> Option<TrackBuild> {
        let nodes: Vec<_> = self
            .span
            .iter()
            .map(|(pos, angle)| rail::Node::on(P::of(*pos), f64::from(*angle) / 1_000_000.0))
            .collect();
        let edges = nodes.len().checked_sub(1)?;
        if !(rail::LOOP_EDGES..=rail::LOOP_EDGES_LONG).contains(&edges)
            || !rail::suitable_span(&nodes)
        {
            return None;
        }
        rail::passing_loop(&nodes, 0, edges, if self.left { 1.0 } else { -1.0 }, year)
    }

    /// Check both paths in the trains' travel directions. An exit is
    /// on the final edge, clear of the switch, just as on new lines.
    fn path(&self, siding: bool, year: i32) -> Option<BoundedVec<Pos, 5>> {
        let points = if siding {
            self.siding(year)?
                .polyline
                .vertices
                .iter()
                .rev()
                .map(|v| v.pos)
                .collect()
        } else {
            self.span.iter().map(|(pos, _)| *pos).collect()
        };
        BoundedVec::new(points).ok()
    }

    fn order(&self, year: i32) -> Option<Action> {
        match self.progress {
            Progress::Single => Some(Action::BuildTrack(self.siding(year)?)),
            Progress::SidingSent => {
                let mut edges = Vec::new();
                for siding in [false, true] {
                    let path = self.path(siding, year)?;
                    let &[.., a, b] = path.as_ref() else {
                        return None;
                    };
                    edges.push(SignalEdge {
                        edge: EdgeEnds { a, b },
                        add: BoundedVec::new(vec![exit_signal()]).ok()?,
                        remove: BoundedVec::default(),
                    });
                }
                // A live railway must never get just one one-way signal.
                Some(Action::PlaceSignals(PlaceSignals {
                    model: Text::lossy(rail::signal_model(year)),
                    one_way: true,
                    params: BoundedVec::default(),
                    edges: BoundedVec::new(edges).ok()?,
                }))
            }
            Progress::SignalsSent(_) => None,
        }
    }
}

#[allow(clippy::cast_possible_truncation)]
fn exit_signal() -> NewSignal {
    NewSignal {
        at: Fraction(((1.0 - rail::SIGNAL_AT) * 1_000_000.0).round() as i32),
        left: rail::FORWARD_LEFT,
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Check {
    line: LineId,
    siding: bool,
    tries: u32,
}

impl Brain {
    pub(super) fn ready_loop(&self, company: &AiCompany, now: Instant) -> Option<Check> {
        if self.memo.deferred.is_empty()
            || company.loans > 0
            || !company.owed.is_empty()
            || !self.may_act(now)
            || !self.chain.is_empty()
        {
            return None;
        }
        let free = self.spendable();
        self.memo.deferred.iter().find_map(|s| {
            let line = company.lines.iter().find(|l| l.id == s.line)?;
            let [id] = &line.vehicles[..] else {
                return None;
            };
            let train = company
                .vehicles
                .iter()
                .find(|v| v.id == *id && v.line == Some(s.line))?;
            if !self.memo.rail_lines.contains(&s.line.0)
                || self.memo.looped.iter().any(|(l, _)| *l == s.line.0)
                || line.stops[..] != s.stops
                || line.problems > 0
            {
                return None;
            }
            // A whole trainload still waiting after a paying round.
            // Avoid mistaking the opening queue for durable demand.
            if s.progress == Progress::Single
                && (line.round == 0
                    || f64::from(train.age) * econ::YEAR / 12.0 < f64::from(line.round)
                    || line.waiting < s.capacity.max(upkeep::CARGO_BACKLOG)
                    || line.profit <= 0
                    || line.income.is_none_or(|n| n <= 0)
                    || free <= s.train_price.max(upkeep::TRAIN_MONEY))
            {
                return None;
            }
            Some(Check {
                line: s.line,
                siding: false,
                tries: 0,
            })
        })
    }

    pub(super) fn check_loop(&mut self, check: Check, now: Instant) -> Option<Out> {
        let site = self.memo.deferred.iter().find(|s| s.line == check.line)?;
        let Some(nodes) = site.path(check.siding, self.year()) else {
            return self.skip_loop(check, now);
        };
        let year = match site.progress {
            Progress::SignalsSent(year) => year,
            _ => self.year(),
        };
        let exit = (Text::lossy(rail::signal_model(year)), exit_signal());
        self.ask(AiQuestion::RailPath { nodes, exit }, now)
    }

    fn skip_loop(&mut self, check: Check, now: Instant) -> Option<Out> {
        self.memo.deferred.retain(|s| s.line != check.line);
        self.say(format!(
            "could not confirm a passing loop on {}, keeps one train",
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
                        self.memo.looped.push((check.line.0, 1));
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
                    && !v.messages.iter().any(|m| m.as_str() == COLLISION)
                    && v.cost
                        .max(0)
                        .saturating_add(site.train_price.max(upkeep::TRAIN_MONEY))
                        <= self.spendable() =>
            {
                let Ok(action) = Action::from_payload(&payload) else {
                    return self.skip_loop(check, now);
                };
                let next = match (&action, site.progress) {
                    (Action::BuildTrack(_), Progress::Single) => Progress::SidingSent,
                    (Action::PlaceSignals(_), Progress::SidingSent) => Progress::SignalsSent(year),
                    _ => return self.skip_loop(check, now),
                };
                let out = self.act(&action, now)?;
                self.memo.deferred[i].progress = next;
                self.stage = Stage::Look;
                self.wake = Some(now + self.profile.action_gap);
                Some(out)
            }
            _ => self.skip_loop(check, now),
        }
    }
}
