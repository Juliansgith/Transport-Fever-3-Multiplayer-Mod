//! Production chains (docs/AI_PLAYERS.md, "What it carries"): where a
//! town needs a cargo whose maker makes too little of it, the AI carries
//! the maker's cargo to the town and feeds the maker its inputs from the
//! industries nearest it that make them. An industry takes its inputs only
//! while what it makes is carried on (investigation, "Trucks"), so a
//! chain's first leg is the one into the town, then its feeders.

use tpf3mp_bridge::ai::{AiIndustry, AiTown};
use tpf3mp_proto::action::{Pos, ResName, StationId, TownId};

use crate::place::P;

/// Who takes a cargo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taker {
    /// A town that needs it, at the centre of the district that takes it.
    Town { town: AiTown, at: Pos },
    /// An industry that makes something of it.
    Industry(AiIndustry),
}

impl Taker {
    pub fn name(&self) -> &str {
        match self {
            Self::Town { town, .. } => town.name.as_str(),
            Self::Industry(industry) => industry.name.as_str(),
        }
    }

    /// Where the cargo goes: the district's centre, or the industry.
    pub fn pos(&self) -> Pos {
        match self {
            Self::Town { at, .. } => *at,
            Self::Industry(industry) => industry.pos,
        }
    }

    /// An industry's own station, where trucks unload its inputs.
    pub fn station(&self) -> Option<StationId> {
        match self {
            Self::Town { .. } => None,
            Self::Industry(industry) => industry.station,
        }
    }
}

/// A cargo from the industry that makes it to its taker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leg {
    pub cargo: ResName,
    pub from: AiIndustry,
    pub to: Taker,
}

impl Leg {
    /// An idle mill may start up once its inputs arrive. Even then
    /// it cannot make more than its rated output, nor can a town pay
    /// for more than its unmet order. Do not price an empty train as
    /// though every wagon had a customer.
    pub(crate) fn rail_ceiling(&self) -> f64 {
        f64::from(ceiling(&self.from, &self.to, &self.cargo))
            * self.distance()
            * crate::econ::CARGO_FARE
    }

    pub fn distance(&self) -> f64 {
        P::of(self.from.pos).flat_distance(P::of(self.to.pos()))
    }
}

/// The most either end of this leg could currently use. A ceiling
/// for sizing the fleet, not a promise of production or of revenue.
pub(crate) fn ceiling(from: &AiIndustry, to: &Taker, cargo: &ResName) -> u32 {
    let Some(output) = from.outputs.iter().find(|o| o.cargo == *cargo) else {
        return 0;
    };
    let supply = output.most.max(output.per_year);
    let room = match to {
        Taker::Town { town, .. } => town
            .needs
            .iter()
            .find(|n| n.cargo == *cargo)
            .map_or(0, |n| n.limit.saturating_sub(n.supply)),
        Taker::Industry(i) => input_room(i, cargo),
    };
    supply.min(room)
}

/// Use the actual cargo split when available. Only an older or
/// incomplete industry view requires a proportional estimate.
pub(crate) fn unshipped(from: &AiIndustry, output: &tpf3mp_bridge::ai::AiOutput) -> u32 {
    let volume = output.per_year;
    if let Some(sent) = output.shipped {
        return volume.saturating_sub(sent);
    }
    let made = from
        .outputs
        .iter()
        .map(|o| u64::from(o.per_year))
        .sum::<u64>();
    let taken = u64::from(from.shipped) * u64::from(volume) / made.max(1);
    volume.saturating_sub(u32::try_from(taken).unwrap_or(u32::MAX))
}

/// Use the input's own unused capacity. For a legacy works that
/// reports no consumption, fall back to the remaining output room.
/// In particular, a by-product does not double a mill's real intake.
pub(crate) fn input_room(works: &AiIndustry, cargo: &ResName) -> u32 {
    if works.input_room.len() == works.inputs.len()
        && let Some(i) = works.inputs.iter().position(|c| c == cargo)
    {
        return works.input_room[i];
    }
    works.outputs.iter().fold(0u32, |n, o| {
        n.saturating_add(o.most.saturating_sub(o.per_year))
    })
}

/// The least distance between a feeder and the industry it feeds worth a
/// line, in metres.
pub const FEED_NEAREST: f64 = 400.0;

/// What a chain search weighs.
pub struct Limits {
    /// The farthest a leg goes, in metres.
    pub reach: f64,
    /// The least a maker makes a year for its cargo to count as made.
    pub least_made: u32,
    /// The least a town must want over what it is supplied.
    pub least_short: u32,
    /// The least distance worth a leg into a town, in metres.
    pub nearest: f64,
    /// How many levels of industries a chain feeds: 2, the town's maker
    /// and its feeders; 3, their feeders too.
    pub depth: usize,
}

/// The most legs a chain has.
pub const MOST_LEGS: usize = 8;

/// A failed road eliminates one customer of a source, not every
/// other place that could buy that cargo.
#[derive(Clone, Copy)]
pub(crate) enum Recipient {
    Town(TownId),
    Works(Pos),
}

/// Try usable suppliers nearest first. Every recursive attempt can
/// reserve sites and append its own feeders. Roll those changes back
/// when any input is missing before trying another supplier.
fn feed(
    industries: &[AiIndustry],
    maker: &AiIndustry,
    depth: usize,
    limits: &Limits,
    skip: &impl Fn(&AiIndustry, &ResName, Recipient) -> bool,
    used: &mut Vec<Pos>,
    legs: &mut Vec<Leg>,
) -> bool {
    // A mill with a fully used input cannot accept another supply
    // of that cargo. A missing breakdown is not a recorded zero.
    if maker.input_room.len() == maker.inputs.len() && maker.input_room.contains(&0) {
        return false;
    }
    maker.inputs.iter().all(|input| {
        // Leave one place for the factory's outlet into town.
        if legs.len() + 1 >= MOST_LEGS {
            return false;
        }
        let here = P::of(maker.pos);
        let mut choices = Vec::new();
        for i in industries {
            if i.station.is_none() || i.water || used.contains(&i.pos) {
                continue;
            }
            let Some(o) = i.outputs.iter().find(|o| o.cargo == *input) else {
                continue;
            };
            if !o.delivery_seconds.is_some_and(|s| s > 0) {
                continue;
            }
            let ready = unshipped(i, o) >= limits.least_made;
            if !ready && (depth < 2 || i.inputs.is_empty() || o.per_year >= limits.least_made) {
                continue;
            }
            let distance = P::of(i.pos).flat_distance(here);
            if (FEED_NEAREST..=limits.reach).contains(&distance)
                && !skip(i, input, Recipient::Works(maker.pos))
            {
                choices.push((distance, i, ready));
            }
        }
        choices.sort_by(|a, b| a.0.total_cmp(&b.0));
        choices.into_iter().any(|(_, feeder, ready)| {
            let mark = legs.len();
            let places = used.len();
            used.push(feeder.pos);
            legs.push(Leg {
                cargo: input.clone(),
                from: feeder.clone(),
                to: Taker::Industry(maker.clone()),
            });
            if ready
                || feed(
                    industries,
                    feeder,
                    depth.saturating_sub(1),
                    limits,
                    skip,
                    used,
                    legs,
                )
            {
                return true;
            }
            used.truncate(places);
            legs.truncate(mark);
            false
        })
    })
}

/// The nearest maker in reach that can get all its inputs. Keep its
/// town delivery first and rank by need per kilometre of the whole
/// chain. A producer already making enough is a standalone prospect.
pub fn chains(
    industries: &[AiIndustry],
    towns: &[AiTown],
    limits: &Limits,
    skip: impl Fn(&AiIndustry, &ResName) -> bool,
) -> Vec<(f64, Vec<Leg>)> {
    for_routes(
        industries,
        towns,
        limits,
        |from, cargo, _| skip(from, cargo),
        |_, _, _, _| false,
    )
}

pub(crate) fn for_routes(
    industries: &[AiIndustry],
    towns: &[AiTown],
    limits: &Limits,
    skip: impl Fn(&AiIndustry, &ResName, Recipient) -> bool,
    deferred: impl Fn(&AiIndustry, &ResName, TownId, Pos) -> bool,
) -> Vec<(f64, Vec<Leg>)> {
    let mut out = Vec::new();
    // Different towns can ask for the same product. The search for
    // inputs is the same for every customer of a particular factory.
    let mut inputs = std::collections::BTreeMap::new();
    let mut choices = Vec::new();
    for town in towns {
        for need in town.needs.iter() {
            let short = need.limit.saturating_sub(need.supply);
            if short < limits.least_short {
                continue;
            }
            let at = P::of(need.at);
            choices.clear();
            for (index, i) in industries.iter().enumerate() {
                if i.station.is_none()
                    || i.water
                    || i.inputs.is_empty()
                    || !i.outputs.iter().any(|o| {
                        o.cargo == need.cargo
                            && o.per_year < limits.least_made
                            && o.delivery_seconds.is_some_and(|s| s > 0)
                    })
                {
                    continue;
                }
                let distance = P::of(i.pos).flat_distance(at);
                if (limits.nearest..=limits.reach).contains(&distance)
                    && !skip(i, &need.cargo, Recipient::Town(town.id))
                {
                    choices.push((distance, index));
                }
            }
            choices.sort_by(|a, b| a.0.total_cmp(&b.0));
            for &(distance, index) in &choices {
                let maker = &industries[index];
                // The normal case reuses the same search for every
                // customer. Recheck a specific customer only when the
                // nearest supplier's complete quotation lost money.
                let passed = |source| deferred(maker, &need.cargo, town.id, source);
                let suppliers = |retry: bool| {
                    let mut legs = Vec::new();
                    let mut used = vec![maker.pos];
                    feed(
                        industries,
                        maker,
                        limits.depth.saturating_sub(1),
                        limits,
                        &|from, cargo, to| {
                            skip(from, cargo, to)
                                || (retry
                                    && matches!(to,Recipient::Works(at) if at==maker.pos)
                                    && passed(from.pos))
                        },
                        &mut used,
                        &mut legs,
                    )
                    .then_some(legs)
                };
                let Some(first) = inputs.entry(index).or_insert_with(|| suppliers(false)) else {
                    continue;
                };
                let alternative;
                let tail = if first.len() == 1 && passed(first[0].from.pos) {
                    let Some(other) = suppliers(true) else {
                        continue;
                    };
                    alternative = other;
                    &alternative
                } else {
                    first
                };
                let km = (distance + tail.iter().map(Leg::distance).sum::<f64>()) / 1000.0;
                let mut legs = Vec::with_capacity(tail.len() + 1);
                legs.push(Leg {
                    cargo: need.cargo.clone(),
                    from: maker.clone(),
                    to: Taker::Town {
                        town: town.clone(),
                        at: need.at,
                    },
                });
                legs.extend_from_slice(tail);
                out.push((f64::from(short) / (1.0 + km), legs));
                break;
            }
        }
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpf3mp_bridge::ai::{AiNeed, AiOutput};
    use tpf3mp_proto::{BoundedVec, Text, action::TownId};

    fn pos(x: f64, y: f64) -> Pos {
        P { x, y, z: 0.0 }.pos()
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn industry(
        name: &str,
        x: f64,
        y: f64,
        inputs: &[&str],
        outputs: &[(&str, u32)],
    ) -> AiIndustry {
        AiIndustry {
            name: Text::new(name).unwrap(),
            pos: pos(x, y),
            station: Some(StationId(1 + (x.abs() + y.abs()) as u32)),
            terminals: 2,
            inputs: BoundedVec::new(inputs.iter().map(|c| Text::new(*c).unwrap()).collect())
                .unwrap(),
            stock_list: None,
            input_room: BoundedVec::default(),
            outputs: BoundedVec::new(
                outputs
                    .iter()
                    .map(|(c, n)| AiOutput {
                        cargo: Text::new(*c).unwrap(),
                        index: 3,
                        per_year: *n,
                        most: 200,
                        shipped: None,
                        delivery_seconds: Some(2_250),
                        stock: None,
                    })
                    .collect(),
            )
            .unwrap(),
            water: false,
            carried: 0,
            shipped: 0,
        }
    }

    fn town(needs: &[(&str, u32, u32)]) -> AiTown {
        AiTown {
            id: TownId(1),
            name: Text::new("Ely").unwrap(),
            pos: pos(5_000.0, 0.0),
            buildings: 200,
            centres: BoundedVec::new(vec![pos(5_000.0, 0.0)]).unwrap(),
            rivals: 0,
            linked: BoundedVec::default(),
            residents: 0,
            usage: 0,
            local_travel: None,
            travel: BoundedVec::default(),
            needs: BoundedVec::new(
                needs
                    .iter()
                    .map(|(c, supply, limit)| AiNeed {
                        cargo: Text::new(*c).unwrap(),
                        supply: *supply,
                        limit: *limit,
                        at: pos(5_000.0, 0.0),
                    })
                    .collect(),
            )
            .unwrap(),
        }
    }

    const LIMITS: Limits = Limits {
        reach: 8_000.0,
        least_made: 30,
        least_short: 10,
        nearest: 800.0,
        depth: 2,
    };

    #[test]
    fn price_only_the_unused_capacity_of_the_input_we_carry() {
        let mut works = industry(
            "Food",
            3_000.0,
            0.0,
            &["grain", "salt"],
            &[("food", 1), ("meal", 1)],
        );
        works.input_room = BoundedVec::new(vec![125, 10]).unwrap();
        let mut leg = Leg {
            cargo: Text::new("salt").unwrap(),
            from: industry("Saltern", 0.0, 0.0, &[], &[("salt", 180)]),
            to: Taker::Industry(works.clone()),
        };
        assert_eq!(leg.rail_ceiling(), 10.0 * 3_000.0 * crate::econ::CARGO_FARE);
        assert_eq!(input_room(&works, &Text::new("grain").unwrap()), 125);
        works.input_room = BoundedVec::new(vec![125, 0]).unwrap();
        leg.to = Taker::Industry(works);
        assert_eq!(leg.rail_ceiling(), 0.0);
    }

    #[test]
    fn use_a_free_supplier_and_leave_a_full_receiving_works_alone() {
        let mut industries = vec![
            industry("Mill", 2_000.0, 0.0, &["grain"], &[("food", 0)]),
            industry("Committed", 1_000.0, 500.0, &[], &[("grain", 120)]),
            industry("Free", -3_000.0, 0.0, &[], &[("grain", 300)]),
        ];
        // Only a total shipping figure is available for this farm.
        industries[1].shipped = 120;
        let market = [town(&[("food", 0, 80)])];
        let found = chains(&industries, &market, &LIMITS, |_, _| false);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1[1].from.name.as_str(), "Free");
        industries[0].input_room = BoundedVec::new(vec![0]).unwrap();
        assert!(chains(&industries, &market, &LIMITS, |_, _| false).is_empty());
    }

    #[test]
    fn a_starved_maker_is_carried_to_the_town_then_fed() {
        // A food plant that makes nothing for want of grain, the town that
        // needs food, a farm that makes grain, a second farm farther off.
        let industries = vec![
            industry("Mill", 2_000.0, 0.0, &["grain"], &[("food", 0)]),
            industry("Farm", 1_000.0, 500.0, &[], &[("grain", 120)]),
            industry("Far Farm", -3_000.0, 0.0, &[], &[("grain", 300)]),
        ];
        let found = chains(&industries, &[town(&[("food", 0, 80)])], &LIMITS, |_, _| {
            false
        });
        assert_eq!(found.len(), 1);
        let legs = &found[0].1;
        assert_eq!(legs.len(), 2);
        // Into the town first, then the nearer farm into the mill.
        assert_eq!(legs[0].from.name.as_str(), "Mill");
        assert!(matches!(legs[0].to, Taker::Town { .. }));
        assert_eq!(legs[1].from.name.as_str(), "Farm");
        assert_eq!(legs[1].cargo.as_str(), "grain");
        assert_eq!(legs[1].to, Taker::Industry(industries[0].clone()));
    }

    #[test]
    fn no_chain_where_the_maker_makes_enough_or_a_feeder_is_missing() {
        let town = town(&[("food", 0, 80)]);
        // Making enough: a single line's business.
        let busy = vec![
            industry("Mill", 2_000.0, 0.0, &["grain"], &[("food", 90)]),
            industry("Farm", 1_000.0, 500.0, &[], &[("grain", 120)]),
        ];
        assert!(chains(&busy, std::slice::from_ref(&town), &LIMITS, |_, _| false).is_empty());
        // Two inputs, one with no maker in reach.
        let half = vec![
            industry("Mill", 2_000.0, 0.0, &["grain", "salt"], &[("food", 0)]),
            industry("Farm", 1_000.0, 500.0, &[], &[("grain", 120)]),
        ];
        assert!(chains(&half, std::slice::from_ref(&town), &LIMITS, |_, _| false).is_empty());
        // A leg carried already leaves its chain out.
        let starved = vec![
            industry("Mill", 2_000.0, 0.0, &["grain"], &[("food", 0)]),
            industry("Farm", 1_000.0, 500.0, &[], &[("grain", 120)]),
        ];
        let skip = |i: &AiIndustry, c: &ResName| i.name.as_str() == "Farm" && c.as_str() == "grain";
        assert!(chains(&starved, &[town], &LIMITS, skip).is_empty());
    }

    #[test]
    fn backtrack_from_an_unfed_mill_without_reserving_its_earlier_input() {
        let industries = vec![
            industry("Factory", 2_000.0, 0.0, &["planks"], &[("goods", 0)]),
            industry(
                "Dry mill",
                1_000.0,
                0.0,
                &["logs", "chemicals"],
                &[("planks", 0)],
            ),
            industry("Good mill", 500.0, 1_000.0, &["logs"], &[("planks", 0)]),
            industry("Forest", -1_500.0, 1_000.0, &[], &[("logs", 150)]),
        ];
        let t = town(&[("goods", 0, 80)]);
        let deeper = Limits { depth: 3, ..LIMITS };
        let found = chains(&industries, &[t], &deeper, |_, _| false);
        assert_eq!(found.len(), 1);
        let makers = found[0]
            .1
            .iter()
            .map(|l| l.from.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(makers, ["Factory", "Good mill", "Forest"]);
    }

    #[test]
    fn a_starved_feeder_is_fed_in_turn_where_the_chain_may_go_deeper() {
        // Ely needs goods; its goods factory makes none for want of planks;
        // the sawmill that makes planks makes none for want of logs; a
        // forest makes logs.
        let industries = vec![
            industry("Factory", 2_000.0, 0.0, &["planks"], &[("goods", 0)]),
            industry("Sawmill", 500.0, 1_000.0, &["logs"], &[("planks", 0)]),
            industry("Forest", -1_500.0, 1_000.0, &[], &[("logs", 150)]),
        ];
        let town = town(&[("goods", 0, 80)]);
        // Two levels: the sawmill cannot feed the factory.
        assert!(
            chains(&industries, std::slice::from_ref(&town), &LIMITS, |_, _| {
                false
            })
            .is_empty()
        );
        // Three: the factory into Ely, the sawmill into the factory, the
        // forest into the sawmill, in that order.
        let deeper = Limits { depth: 3, ..LIMITS };
        let found = chains(&industries, &[town], &deeper, |_, _| false);
        assert_eq!(found.len(), 1);
        let legs: Vec<(&str, &str)> = found[0]
            .1
            .iter()
            .map(|l| (l.from.name.as_str(), l.to.name()))
            .collect();
        assert_eq!(
            legs,
            [
                ("Factory", "Ely"),
                ("Sawmill", "Factory"),
                ("Forest", "Sawmill")
            ]
        );
    }
}
