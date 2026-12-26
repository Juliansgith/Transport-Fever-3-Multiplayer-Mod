//! A train on its proposed alignment. Estimates only, using the same vehicle
//! figures, heights and prices available to the player. Run outside the game.

use tpf3mp_bridge::ai::AiModel;

use crate::{econ, rail::Node};

#[derive(Debug, Clone, Copy)]
pub struct Journey {
    pub outbound: f64,
    pub round: f64,
}

/// Tractive effort limits starting force, power limits force at speed.
/// Use tonnes, kN, kW and metres per second. Split long edges to carry
/// momentum over short inclines without letting a train coast up a mountain.
/// This is an estimate, not the game's physics. The resistance and bend
/// allowance should be checked against measured loaded rounds.
fn travel<'a>(
    edges: impl Iterator<Item = (&'a Node, &'a Node)>,
    engine: &AiModel,
    tonnes: f64,
    top: f64,
) -> Option<f64> {
    let mut time = econ::RAIL_ROUND / 2.0;
    let mut speed: f64 = 0.0;
    if tonnes <= 0.0 || top <= 0.0 || engine.power == 0 || engine.tractive == 0 {
        return None;
    }
    for (a, b) in edges {
        let metres = a.at.flat_distance(b.at);
        if metres < 0.01 {
            continue;
        }
        let grade = (b.at.z - a.at.z) / metres;
        let bend = (b.heading - a.heading).cos().clamp(-1.0, 1.0).acos();
        // Limit lateral acceleration to about 1 m/s².
        let limit = top.min((metres / bend.max(0.001)).sqrt());
        speed = speed.min(limit);
        let mut left = metres;
        while left > 0.0 {
            let step = left.min(25.0);
            let pull = f64::from(engine.tractive).min(f64::from(engine.power) / speed.max(1.0));
            let acceleration = pull / tonnes - 9.81 * (grade + 0.0025);
            let next_sq = speed * speed + 2.0 * acceleration * step;
            if next_sq <= 0.0 {
                return None;
            }
            let next = next_sq.sqrt().min(limit);
            time += 2.0 * step / (speed + next);
            left -= step;
            speed = next;
        }
    }
    Some(time)
}

/// Rails run from the source to the destination. Freight returns empty.
/// Allow one tonne per cargo unit as in the original haul check.
pub fn journey(
    nodes: &[Node],
    engine: &AiModel,
    car: &AiModel,
    count: u32,
    passengers: bool,
) -> Option<Journey> {
    if nodes.len() < 2 || count == 0 {
        return None;
    }
    let top = f64::from(engine.speed.min(car.speed)) * econ::RAIL_PACE / 3.6;
    let empty = f64::from(engine.weight) + f64::from(count) * f64::from(car.weight);
    let load = f64::from(count) * f64::from(car.capacity) * if passengers { 0.08 } else { 1.0 };
    let legs = nodes.windows(2);
    let outbound = travel(
        legs.clone().map(|w| (&w[0], &w[1])),
        engine,
        empty + load,
        top,
    )?;
    let back = travel(
        legs.rev().map(|w| (&w[1], &w[0])),
        engine,
        if passengers { empty + load } else { empty },
        top,
    )?;
    Some(Journey {
        outbound,
        round: outbound + back,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::P;
    use tpf3mp_proto::Text;

    fn train() -> (AiModel, AiModel) {
        let engine = AiModel {
            model: Text::lossy("mogul"),
            price: 1_434_299,
            running: 239_050,
            capacity: 0,
            speed: 75,
            lifespan: 30,
            power: 400,
            tractive: 80,
            weight: 122,
            length: 180,
            electric: false,
        };
        let car = AiModel {
            model: Text::lossy("tank"),
            weight: 12,
            capacity: 10,
            speed: 80,
            power: 0,
            tractive: 0,
            ..engine.clone()
        };
        (engine, car)
    }

    #[test]
    fn loaded_grade_and_direction_matter_even_at_the_same_speed_limit() {
        let (engine, car) = train();
        let incline = |z| {
            [
                Node::on(
                    P {
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    },
                    0.0,
                ),
                Node::on(
                    P {
                        x: 4000.0,
                        y: 0.0,
                        z,
                    },
                    0.0,
                ),
            ]
        };
        let Some(flat) = journey(&incline(0.0), &engine, &car, 12, false) else {
            panic!("flat route")
        };
        let Some(up) = journey(&incline(60.0), &engine, &car, 12, false) else {
            panic!("1.5% grade")
        };
        let Some(down) = journey(&incline(-60.0), &engine, &car, 12, false) else {
            panic!("1.5% descent")
        };
        assert!(up.outbound > flat.outbound * 1.6 && up.round > down.round);
        assert!(journey(&incline(100.0), &engine, &car, 12, false).is_none());
        assert!(journey(&incline(100.0), &engine, &car, 6, false).is_some());
    }
}
