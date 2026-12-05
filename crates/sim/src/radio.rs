//! The radio channel (DESIGN.md "Funk"): one call at a time, every call takes
//! airtime, and calls wait their turn. Urgent reports go first, then Control,
//! then routine reports.

use std::collections::VecDeque;

use serde::Serialize;

use crate::command::Command;
use crate::geom::Tick;
use crate::report::{Gap, ReportKind, Tone};

/// How long Control's calls take, in seconds.
const ORDER_AIRTIME_S: u64 = 4;
const CODEWORD_AIRTIME_S: u64 = 2;

/// What one receiver makes of a call. Decided when the call goes on air.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reception {
    Clear,
    /// Heard, but these parts are lost.
    Garbled(Vec<Gap>),
    /// Nothing got through.
    Lost,
}

/// A report on its way from a unit, with the tick the unit saw what it reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnitCall {
    pub unit: usize,
    pub tick: Tick,
    pub kind: ReportKind,
    pub tone: Tone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Call {
    /// `call` numbers Control's calls from 0 (for `Command::Withdraw`).
    Control {
        call: u32,
        command: Command,
    },
    Unit(UnitCall),
}

impl Call {
    fn airtime(&self) -> Tick {
        let secs = match self {
            Call::Control {
                command: Command::Codeword { .. },
                ..
            } => CODEWORD_AIRTIME_S,
            Call::Control { .. } => ORDER_AIRTIME_S,
            Call::Unit(u) => u.kind.airtime_s(),
        };
        Tick::from_secs(secs)
    }

    /// 0: urgent report, 1: Control, 2: routine report.
    fn rank(&self) -> u8 {
        match self {
            Call::Unit(u) if u.kind.is_flash() => 0,
            Call::Control { .. } => 1,
            Call::Unit(_) => 2,
        }
    }
}

/// A call on air, with what each listener makes of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OnAir {
    pub call: Call,
    /// For a unit's call: what Control hears. For Control's call: one entry per
    /// unit index (what that unit hears).
    pub reception: Vec<Reception>,
    pub ends: Tick,
}

/// Who Control hears on the channel right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum Speaker {
    Control,
    Unit(String),
    /// Someone keys the radio, but nothing gets through.
    Static,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Channel {
    queue: VecDeque<Call>,
    on_air: Option<OnAir>,
}

impl Channel {
    /// Queues a call. A unit's newer position report replaces one still waiting.
    pub fn push(&mut self, call: Call) {
        if let Call::Unit(UnitCall {
            unit,
            kind: ReportKind::Position(_),
            ..
        }) = &call
        {
            let unit = *unit;
            self.queue.retain(|c| {
                !matches!(c, Call::Unit(u) if u.unit == unit && matches!(u.kind, ReportKind::Position(_)))
            });
        }
        self.queue.push_back(call);
    }

    /// Takes back one of Control's calls that is still waiting. `false`: it is
    /// already on air or done.
    pub fn withdraw(&mut self, call_id: u32) -> bool {
        let before = self.queue.len();
        self.queue
            .retain(|c| !matches!(c, Call::Control { call, .. } if *call == call_id));
        self.queue.len() < before
    }

    /// Ends the call on air if its time is up, then puts the next one on air.
    /// `listen` decides what the listeners make of a call as it starts.
    /// Returns the call that ended.
    pub fn tick(
        &mut self,
        now: Tick,
        mut listen: impl FnMut(&Call) -> Vec<Reception>,
    ) -> Option<OnAir> {
        let ended = match &self.on_air {
            Some(air) if air.ends <= now => self.on_air.take(),
            _ => None,
        };
        if self.on_air.is_none() {
            let next = self
                .queue
                .iter()
                .enumerate()
                .min_by_key(|(i, c)| (c.rank(), *i))
                .map(|(i, _)| i);
            if let Some(call) = next.and_then(|i| self.queue.remove(i)) {
                let reception = listen(&call);
                let ends = Tick(now.0 + call.airtime().0.max(1));
                self.on_air = Some(OnAir {
                    call,
                    reception,
                    ends,
                });
            }
        }
        ended
    }

    pub fn on_air(&self) -> Option<&OnAir> {
        self.on_air.as_ref()
    }

    /// Control's calls still waiting, in queue order.
    pub fn waiting_control_calls(&self) -> impl Iterator<Item = u32> + '_ {
        self.queue.iter().filter_map(|c| match c {
            Call::Control { call, .. } => Some(*call),
            Call::Unit(_) => None,
        })
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.queue.is_empty() && self.on_air.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Action, Codeword};
    use crate::geom::Pos;

    fn report(unit: usize, kind: ReportKind) -> Call {
        Call::Unit(UnitCall {
            unit,
            tick: Tick(0),
            kind,
            tone: Tone::Calm,
        })
    }

    fn position(unit: usize, x: i64) -> Call {
        report(unit, ReportKind::Position(Pos::new(x, 0)))
    }

    fn contact(unit: usize) -> Call {
        report(
            unit,
            ReportKind::Contact {
                contact: 1,
                pos: Pos::new(0, 0),
                strength: None,
                reliability: crate::intel::Reliability::Unclear,
            },
        )
    }

    fn order(call: u32) -> Call {
        Call::Control {
            call,
            command: Command::order("Eagle", Action::Halt),
        }
    }

    /// Runs the channel until it is idle; returns (ended call, tick it ended).
    fn drain(channel: &mut Channel) -> Vec<(Call, Tick)> {
        let mut out = Vec::new();
        let mut now = Tick(0);
        while !channel.is_idle() {
            if let Some(air) = channel.tick(now, |_| vec![Reception::Clear]) {
                out.push((air.call, now));
            }
            now = now.next();
            assert!(now.0 < 10_000, "channel never drains");
        }
        out
    }

    #[test]
    fn one_call_at_a_time_each_for_its_airtime() {
        let mut ch = Channel::default();
        ch.push(position(0, 1));
        ch.push(position(1, 2));
        let ended = drain(&mut ch);
        // Starts at tick 0, takes 2 s; the second starts when the first ends.
        assert_eq!(ended[0].1, Tick(20));
        assert_eq!(ended[1].1, Tick(40));
    }

    #[test]
    fn urgent_reports_go_first_then_control_then_routine() {
        let mut ch = Channel::default();
        ch.push(position(0, 1));
        ch.tick(Tick(0), |_| vec![Reception::Clear]); // on air now
        ch.push(position(1, 2));
        ch.push(order(0));
        ch.push(contact(1));
        let order: Vec<u8> = drain(&mut ch)
            .into_iter()
            .map(|(c, _)| match c {
                Call::Unit(u) if u.kind.is_flash() => b'F',
                Call::Unit(_) => b'R',
                Call::Control { .. } => b'C',
            })
            .collect();
        // The call on air is never cut off.
        assert_eq!(order, b"RFCR");
    }

    #[test]
    fn a_newer_position_replaces_a_waiting_one() {
        let mut ch = Channel::default();
        ch.push(contact(0));
        ch.push(position(1, 1));
        ch.push(position(1, 2));
        ch.push(position(0, 3));
        let positions: Vec<i64> = drain(&mut ch)
            .into_iter()
            .filter_map(|(c, _)| match c {
                Call::Unit(UnitCall {
                    kind: ReportKind::Position(p),
                    ..
                }) => Some(p.x),
                _ => None,
            })
            .collect();
        assert_eq!(positions, [2, 3]);
    }

    #[test]
    fn only_waiting_calls_can_be_withdrawn() {
        let mut ch = Channel::default();
        ch.push(order(0));
        ch.push(order(1));
        ch.tick(Tick(0), |_| vec![]);
        assert!(!ch.withdraw(0), "already on air");
        assert!(ch.withdraw(1));
        assert!(!ch.withdraw(1), "gone");
        assert_eq!(ch.waiting_control_calls().count(), 0);
    }

    #[test]
    fn airtimes_follow_the_plan() {
        let codeword = Call::Control {
            call: 0,
            command: Command::Codeword {
                word: Codeword::Anchor,
            },
        };
        assert_eq!(codeword.airtime(), Tick::from_secs(2));
        assert_eq!(order(0).airtime(), Tick::from_secs(4));
        assert_eq!(contact(0).airtime(), Tick::from_secs(4));
        let sitrep = report(
            0,
            ReportKind::Sitrep {
                pos: Pos::new(0, 0),
                moving: true,
                escorting: false,
            },
        );
        assert_eq!(sitrep.airtime(), Tick::from_secs(5));
        assert_eq!(
            report(0, ReportKind::SayAgain).airtime(),
            Tick::from_secs(1)
        );
    }
}
