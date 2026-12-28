//! Lane dumps: the full text of chosen lanes, entry by entry, in `hook.log`
//! at chosen checkpoints (docs/HOOKS.md, "Lane dumps"), for two or three
//! games' logs to be diffed (`tools/lane_diff.py`) where the lanes' digests
//! only say *that* a part of the world differs.
//!
//! The room tells only the games whose world differed from its verdict
//! (`Notice::Diverged`), and the others are needed to diff against. So a
//! game told it diverged says so in the room's chat, in a line
//! [`announce`] writes and [`parse`] reads, naming the lanes and the two
//! checkpoint steps to dump them at; every game that hears it, that one
//! included (the room passes chat to its sender too), dumps those lanes at
//! those steps. The steps lie far enough ahead ([`MARGIN_STEPS`]) for the
//! line to reach every game first.
//!
//! Bounded: one dump asked for a minute at most ([`GAP`]), two checkpoints
//! each, a few lanes, steps no further ahead than [`MAX_AHEAD`] checkpoints,
//! and the lines a checkpoint writes are capped by the hook's Lua side
//! (`crate::lua`). A line naming the same steps as one taken already only
//! adds its lanes: both diverged games of a room of three say one.
//!
//! [`ENV`] in the game's environment adds lanes to every checkpoint, for
//! chasing a desync on purpose, or turns dumps off. [`BOX_ENV`] (with
//! [`BOX_STEPS_ENV`]) dumps the network lane at every checkpoint of a step
//! range, cut to the edges with an end inside a box.
//!
//! Pure: the driver (`crate::step`) hands it the steps, the room's lines
//! and the time.

use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

/// The game's environment: `all`, or lanes by number (`3`, `0,3`), dumped
/// at every checkpoint besides any a divergence asks for; `off` dumps
/// nothing, not even after a divergence. Unset: only after a divergence.
pub const ENV: &str = "TPF3MP_HOOK_LANE_DUMP";

/// `x0,y0,x1,y1`: the network lane (0) is dumped at every checkpoint in
/// [`BOX_STEPS_ENV`]'s range, only its edges with an end inside this box
/// (metres, the world's x and y). Off unless set; works with [`ENV`] off.
pub const BOX_ENV: &str = "TPF3MP_HOOK_LANE_DUMP_BOX";
/// `from-to` (steps, both included): where [`BOX_ENV`] dumps; unset, at
/// every checkpoint.
pub const BOX_STEPS_ENV: &str = "TPF3MP_HOOK_LANE_DUMP_BOX_STEPS";
/// The network lane.
pub const NETWORK: u16 = 0;

/// The lanes the mod reads (tpf3mp/lanes.lua): `all` means these.
pub const LANES: u16 = 7;
/// The towns lane, whose dump carries each town's size factors, experience
/// and level (tpf3mp/lanes.lua).
pub const TOWNS: u16 = 5;
/// Most lanes one dump names.
pub const MAX_LANES: usize = 16;
/// Checkpoints dumped after a divergence.
pub const CHECKPOINTS: usize = 2;
/// Least time between two dumps asked for.
pub const GAP: Duration = Duration::from_secs(60);
/// Steps between asking and the first step dumped, at least: time for the
/// room's chat to reach every game.
pub const MARGIN_STEPS: u64 = 20;
/// Furthest ahead a dump heard may lie, in checkpoints.
pub const MAX_AHEAD: u64 = 20;

/// What the chat line begins with.
pub const PREFIX: &str = "[tpf3mp] lane dump ";

/// A dump the room's chat carries: the lanes, the steps to dump them at, and
/// the checkpoint that differed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub lanes: Vec<u16>,
    pub steps: Vec<u64>,
    pub diverged: u64,
}

/// An expired lane sample cannot be reconstructed. A peer can still
/// compare its allocator history for a valid, recent checkpoint.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    Invalid(String),
    Past { next: u64, history: Option<u64> },
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(reason) => f.write_str(reason),
            Self::Past { next, history } => {
                write!(f, "this game is past its steps (it runs step {next} next)")?;
                if let Some(step) = history {
                    write!(f, ", checking retained operations for step {step}")?;
                }
                Ok(())
            }
        }
    }
}

/// The chat line for `ask`.
pub fn announce(ask: &Ask) -> String {
    let join = |items: &mut dyn Iterator<Item = String>| items.collect::<Vec<_>>().join(",");
    format!(
        "{PREFIX}lanes={} steps={} diverged={}: this game's world differed from the room's; every game writes these lanes to its hook.log",
        join(&mut ask.lanes.iter().map(u16::to_string)),
        join(&mut ask.steps.iter().map(u64::to_string)),
        ask.diverged,
    )
}

/// The dump a chat line asks for, if it is one; the numbers only, checked
/// by [`LaneDumps::heard`].
pub fn parse(text: &str) -> Option<Ask> {
    let rest = text.strip_prefix(PREFIX)?;
    let fields = rest.split(':').next()?;
    let (mut lanes, mut steps, mut diverged) = (None, None, None);
    for field in fields.split_whitespace() {
        let (key, value) = field.split_once('=')?;
        match key {
            "lanes" => lanes = Some(numbers::<u16>(value)?),
            "steps" => steps = Some(numbers::<u64>(value)?),
            "diverged" => diverged = Some(value.parse().ok()?),
            _ => {}
        }
    }
    Some(Ask {
        lanes: lanes?,
        steps: steps?,
        diverged: diverged?,
    })
}

fn numbers<T: std::str::FromStr>(list: &str) -> Option<Vec<T>> {
    list.split(',').map(|n| n.trim().parse().ok()).collect()
}

/// A range of steps, `from-to` with both included (`12750-12800`), or one
/// step (`12800`); `None` for anything else, or `from` past `to`.
pub fn parse_step_range(value: &str) -> Option<(u64, u64)> {
    let value = value.trim();
    let (from, to) = value.split_once('-').unwrap_or((value, value));
    let (from, to) = (from.trim().parse().ok()?, to.trim().parse().ok()?);
    (from <= to).then_some((from, to))
}

/// The network lane's dump cut to a box ([`BOX_ENV`]): the box, `[x0, y0,
/// x1, y1]` with `x0 <= x1` and `y0 <= y1`, and the steps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxDump {
    pub rect: [f64; 4],
    pub steps: Option<(u64, u64)>,
}

impl BoxDump {
    /// From [`BOX_ENV`]'s and [`BOX_STEPS_ENV`]'s values: `Ok(None)` when
    /// the box is unset, `Err(why)` for a value that does not read (no box
    /// dump then).
    pub fn from_env(rect: Option<&str>, steps: Option<&str>) -> Result<Option<Self>, String> {
        let Some(rect) = rect.map(str::trim).filter(|v| !v.is_empty()) else {
            return Ok(None);
        };
        let corners = numbers::<f64>(rect)
            .filter(|n| n.len() == 4 && n.iter().all(|v| v.is_finite()))
            .ok_or_else(|| {
                format!("{BOX_ENV}={rect} is not four numbers x0,y0,x1,y1; no box dump")
            })?;
        let steps = match steps.map(str::trim).filter(|v| !v.is_empty()) {
            None => None,
            Some(value) => Some(parse_step_range(value).ok_or_else(|| {
                format!(
                    "{BOX_STEPS_ENV}={value} is not a step range such as 12750-12800; no box dump"
                )
            })?),
        };
        Ok(Some(Self {
            rect: [
                corners[0].min(corners[2]),
                corners[1].min(corners[3]),
                corners[0].max(corners[2]),
                corners[1].max(corners[3]),
            ],
            steps,
        }))
    }

    /// Whether the checkpoint at `step` is dumped.
    pub fn covers(&self, step: u64) -> bool {
        self.steps
            .is_none_or(|(from, to)| (from..=to).contains(&step))
    }

    /// For the log.
    pub fn describe(&self) -> String {
        let [x0, y0, x1, y1] = self.rect;
        let steps = match self.steps {
            Some((from, to)) => format!("checkpoints {from} to {to}"),
            None => "every checkpoint".to_owned(),
        };
        format!(
            "dumping lane {NETWORK} at {steps}, only edges with an end in x {x0}..{x1}, y {y0}..{y1} ({BOX_ENV})"
        )
    }
}

/// Which lanes the environment dumps at every checkpoint, and whether dumps
/// are off.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Setting {
    pub always: BTreeSet<u16>,
    pub off: bool,
    /// The network lane cut to a box ([`BOX_ENV`]).
    pub boxed: Option<BoxDump>,
}

impl Setting {
    /// From [`ENV`]'s value; a value it cannot read is refused with why, and
    /// the default (after a divergence only) kept.
    pub fn from_env(value: Option<&str>) -> (Self, Option<String>) {
        let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) else {
            return (Self::default(), None);
        };
        match value.to_ascii_lowercase().as_str() {
            "off" | "none" | "false" => {
                return (
                    Self {
                        always: BTreeSet::new(),
                        off: true,
                        boxed: None,
                    },
                    None,
                );
            }
            "all" => {
                return (
                    Self {
                        always: (0..LANES).collect(),
                        off: false,
                        boxed: None,
                    },
                    None,
                );
            }
            _ => {}
        }
        match numbers::<u16>(&value.replace(' ', "")) {
            Some(lanes) if !lanes.is_empty() && lanes.len() <= MAX_LANES => (
                Self {
                    always: lanes.into_iter().collect(),
                    off: false,
                    boxed: None,
                },
                None,
            ),
            _ => (
                Self::default(),
                Some(format!(
                    "{ENV}={value} is not `all`, `off` or lane numbers such as `3` or `0,3`; lanes are dumped after a divergence only"
                )),
            ),
        }
    }
}

impl Setting {
    /// With the town trace on (`crate::towntrace::ENV`), the towns lane is
    /// dumped at every checkpoint too, even with dumps after a divergence
    /// off: one line a town with its size factors, experience and level.
    #[must_use]
    pub fn with_town_trace(mut self, on: bool) -> Self {
        if on {
            self.always.insert(TOWNS);
        }
        self
    }

    /// With the network lane's box dump ([`BOX_ENV`]).
    #[must_use]
    pub fn with_box(mut self, boxed: Option<BoxDump>) -> Self {
        self.boxed = boxed;
        self
    }
}

/// One checkpoint's dump: its step, the lanes, and why, for the log.
#[derive(Debug, Clone, PartialEq)]
pub struct DumpOrder {
    pub step: u64,
    pub lanes: Vec<u16>,
    pub why: String,
    /// The network lane cut to this box, `[x0, y0, x1, y1]` ([`BOX_ENV`]);
    /// `None` dumps it whole.
    pub network_box: Option<[f64; 4]>,
}

/// The dumps to come.
#[derive(Debug, Default)]
pub struct LaneDumps {
    setting: Setting,
    /// Lanes to dump, by checkpoint step, and why.
    planned: BTreeMap<u64, (BTreeSet<u16>, String)>,
    /// When the last dump was asked for (here or heard).
    last: Option<Instant>,
}

impl LaneDumps {
    pub fn new(setting: Setting) -> Self {
        Self {
            setting,
            ..Self::default()
        }
    }

    pub fn setting(&self) -> &Setting {
        &self.setting
    }

    /// The room said this game's world differed at `diverged` in `lanes`;
    /// the game runs `next_step` next. Returns the dump to announce in the
    /// room's chat, planned here already; or `None`: dumps are off, or one
    /// was asked for within [`GAP`].
    pub fn diverged(
        &mut self,
        diverged: u64,
        lanes: &[u16],
        next_step: u64,
        interval: u64,
        now: Instant,
    ) -> Option<Ask> {
        if self.setting.off || interval == 0 || !self.rested(now) {
            return None;
        }
        let mut lanes: Vec<u16> = lanes
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        lanes.truncate(MAX_LANES);
        if lanes.is_empty() {
            return None;
        }
        let from = next_step.saturating_add(MARGIN_STEPS);
        let first = from.div_ceil(interval).saturating_mul(interval);
        let steps = (0..CHECKPOINTS as u64)
            .map(|k| first.saturating_add(k.saturating_mul(interval)))
            .collect();
        let ask = Ask {
            lanes,
            steps,
            diverged,
        };
        self.plan(&ask, now);
        Some(ask)
    }

    /// A chat line of the room's; the game runs `next_step` next. Returns
    /// the dump it planned, or why a dump line was not taken; `None` for a
    /// line that is no dump.
    pub fn heard(
        &mut self,
        text: &str,
        next_step: u64,
        interval: u64,
        now: Instant,
    ) -> Option<Result<Ask, Refused>> {
        let ask = parse(text)?;
        Some(self.take_heard(ask, next_step, interval, now))
    }

    fn take_heard(
        &mut self,
        ask: Ask,
        next_step: u64,
        interval: u64,
        now: Instant,
    ) -> Result<Ask, Refused> {
        if self.setting.off {
            return Err(Refused::Invalid(format!("lane dumps are off ({ENV})")));
        }
        if interval == 0
            || ask.lanes.is_empty()
            || ask.lanes.len() > MAX_LANES
            || ask.steps.is_empty()
            || ask.steps.len() > CHECKPOINTS
        {
            return Err(Refused::Invalid(
                "it names no lanes or steps, or too many".into(),
            ));
        }
        if ask
            .steps
            .iter()
            .any(|s| *s == 0 || !s.is_multiple_of(interval))
        {
            return Err(Refused::Invalid(format!(
                "a step it names is not a checkpoint (every {interval})"
            )));
        }
        let furthest = next_step.saturating_add(MAX_AHEAD.saturating_mul(interval));
        if ask.steps.iter().any(|s| *s > furthest) {
            return Err(Refused::Invalid(format!(
                "a step it names lies more than {MAX_AHEAD} checkpoints ahead"
            )));
        }
        if ask.steps.iter().all(|s| *s < next_step) {
            let recent = next_step.saturating_sub(ask.diverged)
                <= interval
                    .saturating_mul(crate::persons::freed_ids::trace::KEPT_CHECKPOINTS as u64);
            let comparable = recent
                && self.rested(now)
                && ask.diverged != 0
                && ask.diverged.is_multiple_of(interval)
                && ask.steps.iter().all(|&s| s > ask.diverged)
                && ask.lanes.iter().all(|&lane| lane < LANES);
            return Err(Refused::Past {
                next: next_step,
                history: comparable.then_some(ask.diverged),
            });
        }
        // The same steps as a dump taken: its lanes join; else one a minute.
        let joins = ask.steps.iter().all(|s| self.planned.contains_key(s));
        if !joins && !self.rested(now) {
            return Err(Refused::Invalid(
                "a lane dump was asked for less than a minute ago".into(),
            ));
        }
        self.plan(&ask, now);
        Ok(ask)
    }

    fn rested(&self, now: Instant) -> bool {
        self.last
            .is_none_or(|last| now.saturating_duration_since(last) >= GAP)
    }

    fn plan(&mut self, ask: &Ask, now: Instant) {
        let joins = ask.steps.iter().all(|s| self.planned.contains_key(s));
        if !joins {
            self.last = Some(now);
        }
        for step in &ask.steps {
            let (lanes, _) = self
                .planned
                .entry(*step)
                .or_insert_with(|| (BTreeSet::new(), format!("step {} diverged", ask.diverged)));
            lanes.extend(ask.lanes.iter().copied());
        }
    }

    /// The dump for the checkpoint at `step`, which the game is about to
    /// read: the environment's lanes and those planned for it. Forgets the
    /// plans for steps up to it.
    pub fn take(&mut self, step: u64) -> Option<DumpOrder> {
        let mut lanes = self.setting.always.clone();
        let mut why = Vec::new();
        if !lanes.is_empty() {
            why.push(ENV.to_owned());
        }
        let later = self.planned.split_off(&step.saturating_add(1));
        let due = std::mem::replace(&mut self.planned, later);
        if let Some((planned, reason)) = due.get(&step) {
            lanes.extend(planned.iter().copied());
            why.push(reason.clone());
        }
        // The box cuts the network lane only where nothing else asks for it
        // whole.
        let mut network_box = None;
        if let Some(boxed) = self.setting.boxed.filter(|b| b.covers(step))
            && !lanes.contains(&NETWORK)
        {
            lanes.insert(NETWORK);
            network_box = Some(boxed.rect);
            why.push(BOX_ENV.to_owned());
        }
        if lanes.is_empty() {
            return None;
        }
        Some(DumpOrder {
            step,
            lanes: lanes.into_iter().collect(),
            why: why.join(", "),
            network_box,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY: u64 = 50;

    #[test]
    fn the_chat_line_reads_back_as_it_was_written() {
        let ask = Ask {
            lanes: vec![1, 3],
            steps: vec![300, 350],
            diverged: 250,
        };
        let line = announce(&ask);
        assert!(line.starts_with("[tpf3mp] lane dump lanes=1,3 steps=300,350 diverged=250: "));
        assert!(
            tpf3mp_proto::ChatText::new(&line).is_ok(),
            "fits a chat line"
        );
        assert_eq!(parse(&line), Some(ask));
        assert_eq!(parse("lanes=3 steps=300 diverged=250"), None, "no prefix");
        assert_eq!(
            parse("[tpf3mp] lane dump lanes=x steps=300 diverged=250"),
            None
        );
        assert_eq!(parse("[tpf3mp] lane dump steps=300 diverged=250: hi"), None);
    }

    #[test]
    fn the_environment_names_lanes_all_or_none() {
        assert_eq!(Setting::from_env(None), (Setting::default(), None));
        assert_eq!(Setting::from_env(Some(" ")), (Setting::default(), None));
        let (all, _) = Setting::from_env(Some("all"));
        assert_eq!(all.always.len(), usize::from(LANES));
        let (some, _) = Setting::from_env(Some("3, 0"));
        assert_eq!(some.always.into_iter().collect::<Vec<_>>(), [0, 3]);
        assert!(Setting::from_env(Some("OFF")).0.off);
        let (kept, why) = Setting::from_env(Some("vehicles"));
        assert_eq!(kept, Setting::default());
        assert!(why.unwrap().contains("after a divergence only"));
    }

    #[test]
    fn a_divergence_plans_the_next_two_checkpoints_past_the_margin() {
        let now = Instant::now();
        let mut dumps = LaneDumps::default();
        // Told at step 262 that step 250 differed in lane 3.
        let ask = dumps.diverged(250, &[3, 3], 262, EVERY, now).unwrap();
        assert_eq!(ask.steps, [300, 350]);
        assert_eq!(ask.lanes, [3]);
        // Told at step 285: 300 is too close for the room's chat.
        let mut late = LaneDumps::default();
        assert_eq!(
            late.diverged(250, &[3], 285, EVERY, now).unwrap().steps,
            [350, 400]
        );

        assert_eq!(dumps.take(250), None, "nothing planned there");
        let first = dumps.take(300).unwrap();
        assert_eq!((first.step, first.lanes.as_slice()), (300, &[3][..]));
        assert!(first.why.contains("step 250 diverged"), "{}", first.why);
        assert_eq!(dumps.take(350).unwrap().lanes, [3]);
        assert_eq!(dumps.take(400), None, "two checkpoints only");
    }

    #[test]
    fn one_dump_a_minute_and_the_same_steps_join() {
        let t0 = Instant::now();
        let mut dumps = LaneDumps::default();
        let ask = dumps.diverged(250, &[3], 262, EVERY, t0).unwrap();
        // Diverged again at 300 and 350: nothing more within the minute.
        assert_eq!(
            dumps.diverged(300, &[3], 312, EVERY, t0 + Duration::from_secs(10)),
            None
        );
        // Its own line comes back, and the other diverged game's, with
        // another lane: they join.
        let echo = announce(&ask);
        assert_eq!(dumps.heard(&echo, 263, EVERY, t0).unwrap(), Ok(ask.clone()));
        let other = announce(&Ask {
            lanes: vec![1],
            ..ask.clone()
        });
        assert!(dumps.heard(&other, 263, EVERY, t0).unwrap().is_ok());
        assert_eq!(dumps.take(300).unwrap().lanes, [1, 3]);
        // A new dump at other steps waits for the minute.
        let later = announce(&Ask {
            lanes: vec![3],
            steps: vec![450, 500],
            diverged: 400,
        });
        let refused = dumps.heard(&later, 410, EVERY, t0 + Duration::from_secs(30));
        assert!(matches!(refused, Some(Err(why)) if why.to_string().contains("minute")));
        assert!(dumps.heard(&later, 410, EVERY, t0 + GAP).unwrap().is_ok());
        assert_eq!(
            dumps.heard("hello", 410, EVERY, t0 + GAP),
            None,
            "not a dump"
        );
    }

    #[test]
    fn a_dump_heard_is_checked_before_it_is_taken() {
        let now = Instant::now();
        let heard = |ask: Ask, next: u64| {
            LaneDumps::default()
                .heard(&announce(&ask), next, EVERY, now)
                .unwrap()
        };
        let ask = Ask {
            lanes: vec![3],
            steps: vec![300, 350],
            diverged: 250,
        };
        assert!(heard(ask.clone(), 262).is_ok());
        assert!(
            heard(
                Ask {
                    steps: vec![310],
                    ..ask.clone()
                },
                262
            )
            .is_err(),
            "not a checkpoint"
        );
        assert!(
            heard(
                Ask {
                    steps: vec![300, 350, 400],
                    ..ask.clone()
                },
                262
            )
            .is_err()
        );
        assert!(
            heard(
                Ask {
                    steps: vec![5000],
                    ..ask.clone()
                },
                262
            )
            .is_err(),
            "too far"
        );
        assert!(heard(ask.clone(), 400).is_err(), "past both");
        assert!(
            heard(
                Ask {
                    lanes: (0..17).collect(),
                    ..ask.clone()
                },
                262
            )
            .is_err()
        );
        let mut off = LaneDumps::new(Setting::from_env(Some("off")).0);
        assert!(
            off.heard(&announce(&ask), 262, EVERY, now)
                .unwrap()
                .is_err()
        );
        assert_eq!(off.diverged(250, &[3], 262, EVERY, now), None);
    }

    #[test]
    fn a_late_peer_can_still_compare_retained_allocator_history() {
        let now = Instant::now();
        let ask = Ask {
            lanes: vec![3],
            steps: vec![58_100, 58_150],
            diverged: 58_050,
        };
        let late = |setting, ask: &Ask, next| {
            let mut d = LaneDumps::new(setting);
            let result = d
                .heard(&announce(ask), next, EVERY, now)
                .unwrap()
                .unwrap_err();
            assert!(d.take(58_100).is_none());
            result
        };
        let malformed = Ask {
            steps: vec![],
            ..ask.clone()
        };
        assert!(
            LaneDumps::new(Setting::default())
                .heard(&announce(&malformed), 59_447, EVERY, now)
                .is_none()
        );
        let why = late(Setting::default(), &ask, 59_447);
        assert_eq!(
            why,
            Refused::Past {
                next: 59_447,
                history: Some(58_050)
            }
        );
        for invalid in [
            Ask {
                diverged: 0,
                ..ask.clone()
            },
            Ask {
                lanes: vec![LANES],
                ..ask.clone()
            },
            Ask {
                diverged: 58_051,
                ..ask.clone()
            },
            Ask {
                diverged: 58_200,
                ..ask.clone()
            },
            Ask {
                steps: vec![58_101],
                ..ask.clone()
            },
            Ask {
                steps: vec![0],
                ..ask.clone()
            },
        ] {
            assert!(
                !late(Setting::default(), &invalid, 59_447)
                    .to_string()
                    .contains("retained")
            );
        }
        assert!(
            !late(Setting::default(), &ask, 100_000)
                .to_string()
                .contains("retained")
        );
        assert!(
            !late(Setting::from_env(Some("off")).0, &ask, 59_447)
                .to_string()
                .contains("retained")
        );
    }

    #[test]
    fn the_town_trace_dumps_the_towns_lane_at_every_checkpoint() {
        let (setting, _) = Setting::from_env(Some("3"));
        assert_eq!(setting.clone().with_town_trace(false), setting);
        let mut dumps = LaneDumps::new(setting.with_town_trace(true));
        assert_eq!(dumps.take(50).unwrap().lanes, [3, TOWNS]);
        let (off, _) = Setting::from_env(Some("off"));
        let mut dumps = LaneDumps::new(off.with_town_trace(true));
        assert_eq!(dumps.take(100).unwrap().lanes, [TOWNS]);
        assert_eq!(dumps.diverged(50, &[0], 62, EVERY, Instant::now()), None);
        assert!(
            LaneDumps::new(Setting::default().with_town_trace(false))
                .take(50)
                .is_none()
        );
    }

    #[test]
    fn the_environments_lanes_are_dumped_at_every_checkpoint_with_those_planned() {
        let now = Instant::now();
        let mut dumps = LaneDumps::new(Setting::from_env(Some("3")).0);
        let every = dumps.take(50).unwrap();
        assert_eq!(
            (every.lanes.as_slice(), every.why.as_str()),
            (&[3][..], ENV)
        );
        dumps.diverged(50, &[0], 62, EVERY, now).unwrap();
        let both = dumps.take(100).unwrap();
        assert_eq!(both.lanes, [0, 3]);
        assert!(both.why.contains(ENV) && both.why.contains("step 50 diverged"));
    }

    #[test]
    fn a_box_dumps_the_network_lane_cut_at_the_checkpoints_of_its_range() {
        assert_eq!(parse_step_range("12750-12800"), Some((12_750, 12_800)));
        assert_eq!(parse_step_range(" 12800 "), Some((12_800, 12_800)));
        assert_eq!(parse_step_range("12800-12750"), None);
        assert_eq!(parse_step_range("a-b"), None);
        assert_eq!(BoxDump::from_env(None, Some("1-2")), Ok(None));
        assert!(BoxDump::from_env(Some("1,2,3"), None).is_err());
        assert!(BoxDump::from_env(Some("1,2,3,4"), Some("9-1")).is_err());
        let boxed = BoxDump::from_env(Some("-2300, -20650,-2400,-20720"), Some("12750-12850"))
            .unwrap()
            .unwrap();
        assert_eq!(boxed.rect, [-2400.0, -20720.0, -2300.0, -20650.0]);
        assert!(boxed.describe().contains("checkpoints 12750 to 12850"));
        let mut dumps = LaneDumps::new(Setting::default().with_box(Some(boxed)));
        assert_eq!(dumps.take(12_700), None, "before the range");
        let order = dumps.take(12_750).unwrap();
        assert_eq!(order.lanes, [NETWORK]);
        assert_eq!(order.network_box, Some(boxed.rect));
        assert_eq!(order.why, BOX_ENV);
        assert_eq!(dumps.take(12_900), None, "past it");
        // The network lane asked for whole: whole it is.
        let (all, _) = Setting::from_env(Some("0,5"));
        let mut dumps = LaneDumps::new(all.with_box(Some(boxed)));
        let order = dumps.take(12_800).unwrap();
        assert_eq!(order.lanes, [0, 5]);
        assert_eq!(order.network_box, None);
        // Another lane at the box's checkpoints joins it.
        let (towns, _) = Setting::from_env(Some("5"));
        let mut dumps = LaneDumps::new(towns.with_box(Some(boxed)));
        let order = dumps.take(12_800).unwrap();
        assert_eq!(order.lanes, [0, 5]);
        assert_eq!(order.network_box, Some(boxed.rect));
    }
}
