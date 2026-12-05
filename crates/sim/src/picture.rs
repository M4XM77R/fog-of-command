//! What the player knows. Built from the briefing, the player's own orders and
//! the squad's reports, never from the truth.

use serde::Serialize;

use crate::command::{Command, CommandKind};
use crate::geom::{Pos, Tick, Waypoint};
use crate::mission::Mission;
use crate::report::{Report, ReportKind};

/// What the player was told before the mission started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Briefing {
    pub mission: String,
    pub callsign: String,
    pub start: Pos,
    pub route: Vec<Waypoint>,
    /// Expected time between two position reports. `Tick(0)`: none.
    pub position_report_interval: Tick,
}

impl Briefing {
    pub fn from_mission(mission: &Mission) -> Self {
        Self {
            mission: mission.name.clone(),
            callsign: mission.squad.callsign.clone(),
            start: mission.squad.start.to_pos(),
            route: mission.route(),
            position_report_interval: mission.position_report_interval(),
        }
    }
}

/// A position as reported by the squad, with the tick of the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PositionFix {
    pub tick: Tick,
    pub pos: Pos,
}

/// The squad's state as far as the player can tell from acknowledgements and reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportedStatus {
    Moving,
    Halted,
    RouteComplete,
}

/// One line of the radio log: an order sent by the player or a report received.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RadioEntry {
    Order { tick: Tick, command: Command },
    Report(Report),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlayerPicture {
    briefing: Briefing,
    /// The route the player ordered last. Starts as the briefed route.
    ordered_route: Vec<Waypoint>,
    /// Waypoints of `ordered_route` not yet reported as reached.
    remaining_route: Vec<Waypoint>,
    last_position: Option<PositionFix>,
    reached: Vec<String>,
    #[serde(skip)]
    halted: bool,
    #[serde(skip)]
    route_complete: bool,
    status: ReportedStatus,
    /// Sent separately to the UI, it grows during the whole mission.
    #[serde(skip)]
    radio_log: Vec<RadioEntry>,
}

impl PlayerPicture {
    pub fn new(briefing: Briefing) -> Self {
        Self {
            ordered_route: briefing.route.clone(),
            remaining_route: briefing.route.clone(),
            briefing,
            last_position: None,
            reached: Vec::new(),
            halted: false,
            route_complete: false,
            status: ReportedStatus::Moving,
            radio_log: Vec::new(),
        }
    }

    /// Records an order the player sent. The player knows their own orders.
    pub fn note_order(&mut self, tick: Tick, command: &Command) {
        if let Command::SetRoute(route) = command {
            self.ordered_route = route.clone();
            self.remaining_route = route.clone();
        }
        self.radio_log.push(RadioEntry::Order {
            tick,
            command: command.clone(),
        });
    }

    pub fn apply(&mut self, report: &Report) {
        match &report.kind {
            ReportKind::Position(pos) => self.fix(report.tick, *pos),
            ReportKind::WaypointReached { waypoint, pos } => {
                self.fix(report.tick, *pos);
                self.reached.push(waypoint.clone());
                // The squad reports waypoints in route order.
                if self
                    .remaining_route
                    .first()
                    .is_some_and(|w| &w.name == waypoint)
                {
                    self.remaining_route.remove(0);
                }
            }
            ReportKind::RouteComplete => self.route_complete = true,
            ReportKind::Acknowledged(CommandKind::SetRoute) => self.route_complete = false,
            ReportKind::Acknowledged(CommandKind::Halt) => self.halted = true,
            ReportKind::Acknowledged(CommandKind::Resume) => self.halted = false,
        }
        self.status = if self.halted {
            ReportedStatus::Halted
        } else if self.route_complete {
            ReportedStatus::RouteComplete
        } else {
            ReportedStatus::Moving
        };
        self.radio_log.push(RadioEntry::Report(report.clone()));
    }

    fn fix(&mut self, tick: Tick, pos: Pos) {
        self.last_position = Some(PositionFix { tick, pos });
    }

    pub fn briefing(&self) -> &Briefing {
        &self.briefing
    }

    pub fn ordered_route(&self) -> &[Waypoint] {
        &self.ordered_route
    }

    /// Waypoints of the ordered route not yet reported as reached, in order.
    pub fn remaining_route(&self) -> &[Waypoint] {
        &self.remaining_route
    }

    /// Last reported position and when it was reported.
    pub fn last_position(&self) -> Option<(Tick, Pos)> {
        self.last_position.map(|f| (f.tick, f.pos))
    }

    /// Names of reported waypoints, in order.
    pub fn reached(&self) -> &[String] {
        &self.reached
    }

    pub fn route_complete(&self) -> bool {
        self.route_complete
    }

    pub fn status(&self) -> ReportedStatus {
        self.status
    }

    /// Every order sent and report received so far, in order.
    pub fn radio_log(&self) -> &[RadioEntry] {
        &self.radio_log
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> PlayerPicture {
        PlayerPicture::new(Briefing {
            mission: "t".into(),
            callsign: "Eagle".into(),
            start: Pos::new(0, 0),
            route: vec![Waypoint {
                name: "Blue".into(),
                pos: Pos::new(5000, 0),
            }],
            position_report_interval: Tick(50),
        })
    }

    fn report(tick: u64, kind: ReportKind) -> Report {
        Report {
            tick: Tick(tick),
            kind,
        }
    }

    #[test]
    fn starts_with_briefing_and_no_position() {
        let p = picture();
        assert_eq!(p.ordered_route(), p.briefing().route.as_slice());
        assert_eq!(p.last_position(), None);
        assert_eq!(p.status(), ReportedStatus::Moving);
    }

    #[test]
    fn status_follows_acknowledgements_and_route_reports() {
        let mut p = picture();
        p.apply(&report(1, ReportKind::Acknowledged(CommandKind::Halt)));
        assert_eq!(p.status(), ReportedStatus::Halted);
        p.apply(&report(2, ReportKind::Acknowledged(CommandKind::SetRoute)));
        assert_eq!(p.status(), ReportedStatus::Halted, "new route keeps halt");
        p.apply(&report(3, ReportKind::Acknowledged(CommandKind::Resume)));
        assert_eq!(p.status(), ReportedStatus::Moving);
        p.apply(&report(4, ReportKind::RouteComplete));
        assert_eq!(p.status(), ReportedStatus::RouteComplete);
    }

    #[test]
    fn orders_update_the_ordered_route_and_the_radio_log() {
        let mut p = picture();
        let route = vec![Waypoint {
            name: "Point 1".into(),
            pos: Pos::new(1000, 2000),
        }];
        p.note_order(Tick(7), &Command::SetRoute(route.clone()));
        assert_eq!(p.ordered_route(), route.as_slice());
        assert_eq!(p.last_position(), None, "an order is not a report");
        assert_eq!(
            p.radio_log(),
            [RadioEntry::Order {
                tick: Tick(7),
                command: Command::SetRoute(route)
            }]
        );
    }

    #[test]
    fn reached_waypoints_leave_the_remaining_route() {
        let mut p = picture();
        assert_eq!(p.remaining_route().len(), 1);
        p.apply(&report(
            9,
            ReportKind::WaypointReached {
                waypoint: "Blue".into(),
                pos: Pos::new(5000, 0),
            },
        ));
        assert!(p.remaining_route().is_empty());
        let route = vec![Waypoint {
            name: "Blue".into(),
            pos: Pos::new(0, 0),
        }];
        p.note_order(Tick(10), &Command::SetRoute(route.clone()));
        assert_eq!(
            p.remaining_route(),
            route.as_slice(),
            "a new route starts over"
        );
    }

    /// Pins the JSON shape the UI relies on (`src/lib/types.ts`).
    #[test]
    fn json_shape_matches_the_ui_types() {
        let mut p = picture();
        p.apply(&report(
            50,
            ReportKind::WaypointReached {
                waypoint: "Blue".into(),
                pos: Pos::new(5000, 0),
            },
        ));
        assert_eq!(
            serde_json::to_string(&p).unwrap(),
            concat!(
                r#"{"briefing":{"mission":"t","callsign":"Eagle","start":{"x":0,"y":0},"#,
                r#""route":[{"name":"Blue","pos":{"x":5000,"y":0}}],"position_report_interval":50},"#,
                r#""ordered_route":[{"name":"Blue","pos":{"x":5000,"y":0}}],"remaining_route":[],"#,
                r#""last_position":{"tick":50,"pos":{"x":5000,"y":0}},"reached":["Blue"],"#,
                r#""status":"moving"}"#
            )
        );

        let entries = [
            RadioEntry::Order {
                tick: Tick(3),
                command: Command::Halt,
            },
            RadioEntry::Report(report(4, ReportKind::Acknowledged(CommandKind::Halt))),
            RadioEntry::Report(report(5, ReportKind::Position(Pos::new(1, -2)))),
            RadioEntry::Report(report(6, ReportKind::RouteComplete)),
        ];
        assert_eq!(
            serde_json::to_string(&entries).unwrap(),
            concat!(
                r#"[{"type":"order","tick":3,"command":{"type":"halt"}},"#,
                r#"{"type":"report","tick":4,"kind":{"type":"acknowledged","data":"halt"}},"#,
                r#"{"type":"report","tick":5,"kind":{"type":"position","data":{"x":1,"y":-2}}},"#,
                r#"{"type":"report","tick":6,"kind":{"type":"route_complete"}}]"#
            )
        );
    }

    #[test]
    fn commands_from_the_ui_parse() {
        let json = r#"{"type":"set_route","data":[{"name":"Point 1","pos":{"x":1000,"y":-500}}]}"#;
        assert_eq!(
            serde_json::from_str::<Command>(json).unwrap(),
            Command::SetRoute(vec![Waypoint {
                name: "Point 1".into(),
                pos: Pos::new(1000, -500)
            }])
        );
        assert_eq!(
            serde_json::from_str::<Command>(r#"{"type":"resume"}"#).unwrap(),
            Command::Resume
        );
    }
}
