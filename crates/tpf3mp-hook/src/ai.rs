//! The AI players' questions this game answers for its agent, and the
//! answers on their way back (docs/AI_PLAYERS.md, "What the driver's game
//! does"). The room hands an AI seat to one member's game; its agent's AI
//! asks that game about the world through the link ([`tpf3mp_bridge::ai`]),
//! and the mod's GUI answers a few a frame (`tpf3mp/ai.lua`, through
//! `aiAsk` and `aiAnswer`).

use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
};

use tpf3mp_bridge::ai::{AiAnswer, AiAsk};
use tpf3mp_proto::{BoundedVec, Text, lua::MAX_NODES};

/// Questions kept unanswered at most: the agent asks a few at a time and
/// asks again after a timeout, so more only means a stale one.
pub const MAX_ASKS: usize = 32;
/// Answers kept until the link takes them.
pub const MAX_ANSWERS: usize = 64;

#[derive(Default)]
struct Queues {
    partial: Option<Survey>,
    asks: VecDeque<(u32, AiAsk)>,
    answers: VecDeque<(u32, Result<AiAnswer, Text<256>>)>,
}

static QUEUES: Mutex<Queues> = Mutex::new(Queues {
    partial: None,
    asks: VecDeque::new(),
    answers: VecDeque::new(),
});

fn queues() -> std::sync::MutexGuard<'static, Queues> {
    QUEUES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The agent asked question `id`. The oldest is dropped when too many wait:
/// the agent will have given up on it.
pub fn asked(id: u32, ask: AiAsk) {
    let mut queues = queues();
    if queues.asks.len() >= MAX_ASKS {
        queues.asks.pop_front();
    }
    queues.asks.push_back((id, ask));
}

/// The next question to answer, oldest first.
pub fn next() -> Option<(u32, AiAsk)> {
    let mut queues = queues();
    let ask = queues.asks.pop_front()?;
    // The GUI finishes one reply before taking another question.
    queues.partial = None;
    Some(ask)
}

/// The one survey in flight on the GUI thread. Lua values never outlive
/// their call. The typed lists and the total read both stay bounded.
struct Survey {
    id: u32,
    next: u32,
    count: u32,
    nodes: usize,
    answer: AiAnswer,
}

fn join<T, const N: usize>(
    a: BoundedVec<T, N>,
    b: BoundedVec<T, N>,
) -> Result<BoundedVec<T, N>, String> {
    if a.len() + b.len() > N {
        return Err(format!("the survey lists more than {N} items"));
    }
    let mut rows = a.into_inner();
    rows.extend(b.into_inner());
    BoundedVec::new(rows).map_err(|why| why.to_string())
}

fn append(a: AiAnswer, b: AiAnswer) -> Result<AiAnswer, String> {
    use std::mem::take;
    Ok(match (a, b) {
        (AiAnswer::Company(mut a), AiAnswer::Company(mut b)) => {
            let stations = join(take(&mut a.stations), take(&mut b.stations))?;
            let lines = join(take(&mut a.lines), take(&mut b.lines))?;
            let vehicles = join(take(&mut a.vehicles), take(&mut b.vehicles))?;
            let depots = join(take(&mut a.depots), take(&mut b.depots))?;
            if a != b {
                return Err("the company changed between survey pages".into());
            }
            a.stations = stations;
            a.lines = lines;
            a.vehicles = vehicles;
            a.depots = depots;
            AiAnswer::Company(a)
        }
        (AiAnswer::Towns(a), AiAnswer::Towns(b)) => AiAnswer::Towns(join(a, b)?),
        (AiAnswer::Industries(a), AiAnswer::Industries(b)) => AiAnswer::Industries(join(a, b)?),
        (AiAnswer::Streets(a), AiAnswer::Streets(b)) => AiAnswer::Streets(join(a, b)?),
        _ => return Err("incompatible survey pages".into()),
    })
}

/// Accept a page from the mod. Only the last one may reach the agent.
/// A missing or malformed part discards the whole in-progress survey.
pub fn page(
    id: u32,
    index: u32,
    count: u32,
    nodes: usize,
    part: AiAnswer,
) -> Result<Option<AiAnswer>, String> {
    let mut queues = queues();
    let prior = queues.partial.take();
    if !(2..=16).contains(&count) || !(1..=count).contains(&index) {
        return Err("invalid survey page number".into());
    }
    let (answer, total) = match prior {
        None if index == 1 => (part, nodes),
        Some(s) if (s.id, s.next, s.count) == (id, index, count) => {
            (append(s.answer, part)?, s.nodes.saturating_add(nodes))
        }
        _ => return Err("out of order survey page".into()),
    };
    if total > MAX_NODES {
        return Err("survey exceeds the Lua read limit".into());
    }
    if index == count {
        return Ok(Some(answer));
    }
    queues.partial = Some(Survey {
        id,
        next: index + 1,
        count,
        nodes: total,
        answer,
    });
    Ok(None)
}

/// The mod's answer to question `id`.
pub fn answer(id: u32, answer: Result<AiAnswer, Text<256>>) {
    let mut queues = queues();
    if queues.partial.as_ref().is_some_and(|s| s.id == id) {
        queues.partial = None;
    }
    if queues.answers.len() >= MAX_ANSWERS {
        queues.answers.pop_front();
    }
    queues.answers.push_back((id, answer));
}

/// The answers for the link, oldest first.
pub fn take_answers() -> Vec<(u32, Result<AiAnswer, Text<256>>)> {
    queues().answers.drain(..).collect()
}

/// Forgets every question and answer: the room's game ended.
pub fn clear() {
    let mut queues = queues();
    queues.partial = None;
    queues.asks.clear();
    queues.answers.clear();
}

#[cfg(test)]
mod tests {
    use tpf3mp_bridge::ai::{AiQuestion, AiVerdict};
    use tpf3mp_proto::{FixedBytes, PlayerId};

    use super::*;

    #[test]
    fn a_survey_has_one_lua_budget_even_when_split_across_frames() {
        let _serial = crate::lua::tests::SERIAL
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        clear();
        let towns = || AiAnswer::Towns(BoundedVec::default());
        let start = |id| assert_eq!(page(id, 1, 2, MAX_NODES - 10, towns()), Ok(None));
        start(1);
        assert!(page(1, 2, 2, 11, towns()).is_err());
        assert!(
            page(1, 2, 2, 10, towns()).is_err(),
            "overflow dropped the first page"
        );
        start(2);
        assert_eq!(page(2, 2, 2, 10, towns()), Ok(Some(towns())));
        start(3);
        assert!(page(3, 1, 2, 3, towns()).is_err());
        assert!(page(3, 2, 2, 3, towns()).is_err());
        start(4);
        assert!(page(4, 2, 2, usize::MAX, towns()).is_err());
        assert!(take_answers().is_empty());
        clear();
    }

    #[test]
    fn questions_wait_in_order_and_the_oldest_goes_first_when_too_many_wait() {
        let _serial = crate::lua::tests::SERIAL
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        clear();
        let ask = |n: u8| AiAsk {
            seat: PlayerId(FixedBytes([n; 32])),
            question: AiQuestion::Towns,
        };
        for id in 0..(MAX_ASKS as u32 + 2) {
            asked(id, ask(1));
        }
        assert_eq!(next().map(|(id, _)| id), Some(2), "the two oldest dropped");
        answer(
            9,
            Ok(AiAnswer::Verdict(AiVerdict {
                ok: true,
                cost: 1,
                messages: BoundedVec::default(),
                collisions: 0,
            })),
        );
        answer(10, Err(Text::new("no").unwrap()));
        let ids: Vec<u32> = take_answers().into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, [9, 10]);
        assert!(take_answers().is_empty());
        clear();
        assert!(next().is_none());
    }
}
