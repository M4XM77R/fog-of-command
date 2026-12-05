//! What the player knows. Built from the briefing, the player's own orders and
//! the squad's reports, never from the truth.

use serde::Serialize;

use crate::command::{Command, CommandKind};
use crate::geom::{Pos, Tick, Waypoint};
use crate::intel::{Reliability, Source};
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
    /// What the informant said about the enemy. May be wrong.
    pub intel: Vec<ContactEntry>,
}

impl Briefing {
    pub fn from_mission(mission: &Mission) -> Self {
        Self {
            mission: mission.name.clone(),
            callsign: mission.squad.callsign.clone(),
            start: mission.squad.start.to_pos(),
            route: mission.route(),
            position_report_interval: mission.position_report_interval(),
            intel: mission
                .intel
                .iter()
                .enumerate()
                .map(|(i, spec)| ContactEntry {
                    id: format!("INF{}", i + 1),
                    source: Source::Informant,
                    pos: spec.pos.to_pos(),
                    strength: spec.strength,
                    reliability: spec.reliability,
                    uncertainty: spec.reliability.max_position_error(),
                    observed: spec.observed_s * Tick::PER_SECOND as i64,
                    received: Tick(0),
                    lost: None,
                })
                .collect(),
        }
    }
}

/// One enemy contact on the player's map, with where it came from and how old it is.
///
/// Entries are never merged: whether the informant's `INF1` and the squad's `C1`
/// are the same group is for the player to decide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContactEntry {
    /// Label on the map: `INF1`, `INF2`, ... for intel, `C1`, `C2`, ... for sightings.
    pub id: String,
    pub source: Source,
    pub pos: Pos,
    /// `None`: strength unknown.
    pub strength: Option<u32>,
    pub reliability: Reliability,
    /// How far off `pos` may be, in mm (follows from `reliability`).
    pub uncertainty: i64,
    /// When it was seen, in ticks from mission start. Negative: before the mission.
    pub observed: i64,
    /// When Control learned about it. `Tick(0)` for briefing intel.
    pub received: Tick,
    /// Set when the squad reported the group out of sight: the tick it was lost.
    pub lost: Option<Tick>,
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
    /// Briefing intel first, then the squad's contacts in the order first reported.
    contacts: Vec<ContactEntry>,
    /// Sent separately to the UI, it grows during the whole mission.
    #[serde(skip)]
    radio_log: Vec<RadioEntry>,
}

impl PlayerPicture {
    pub fn new(briefing: Briefing) -> Self {
        let contacts = briefing.intel.clone();
        Self {
            ordered_route: briefing.route.clone(),
            remaining_route: briefing.route.clone(),
            briefing,
            last_position: None,
            reached: Vec::new(),
            halted: false,
            route_complete: false,
            status: ReportedStatus::Moving,
            contacts,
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
            ReportKind::Contact {
                contact,
                pos,
                strength,
                reliability,
            } => {
                let entry = ContactEntry {
                    id: format!("C{contact}"),
                    source: Source::Squad {
                        callsign: self.briefing.callsign.clone(),
                    },
                    pos: *pos,
                    strength: *strength,
                    reliability: *reliability,
                    uncertainty: reliability.max_position_error(),
                    observed: report.tick.0 as i64,
                    received: report.received,
                    lost: None,
                };
                match self.contacts.iter_mut().find(|c| c.id == entry.id) {
                    Some(existing) => *existing = entry,
                    None => self.contacts.push(entry),
                }
            }
            ReportKind::ContactLost { contact } => {
                let id = format!("C{contact}");
                if let Some(entry) = self.contacts.iter_mut().find(|c| c.id == id) {
                    entry.lost = Some(report.tick);
                }
            }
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

    /// Every enemy contact the player knows of: briefing intel, then sightings.
    pub fn contacts(&self) -> &[ContactEntry] {
        &self.contacts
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
            intel: vec![ContactEntry {
                id: "INF1".into(),
                source: Source::Informant,
                pos: Pos::new(9000, 9000),
                strength: Some(3),
                reliability: Reliability::Probable,
                uncertainty: 10_000,
                observed: -600,
                received: Tick(0),
                lost: None,
            }],
        })
    }

    fn report(tick: u64, kind: ReportKind) -> Report {
        Report {
            tick: Tick(tick),
            received: Tick(tick),
            kind,
        }
    }

    fn contact(n: u32, x: i64, reliability: Reliability) -> ReportKind {
        ReportKind::Contact {
            contact: n,
            pos: Pos::new(x, 0),
            strength: None,
            reliability,
        }
    }

    #[test]
    fn briefing_intel_is_known_from_the_start() {
        let p = picture();
        assert_eq!(p.contacts(), p.briefing().intel.as_slice());
    }

    #[test]
    fn contact_reports_add_and_update_entries_without_touching_intel() {
        let mut p = picture();
        let mut late = report(40, contact(1, 7000, Reliability::Unclear));
        late.received = Tick(95);
        p.apply(&late);
        assert_eq!(p.contacts().len(), 2);
        let c1 = &p.contacts()[1];
        assert_eq!(c1.id, "C1");
        assert_eq!(
            c1.source,
            Source::Squad {
                callsign: "Eagle".into()
            }
        );
        assert_eq!((c1.observed, c1.received), (40, Tick(95)));

        p.apply(&report(100, contact(1, 6000, Reliability::Confirmed)));
        p.apply(&report(101, contact(2, 1000, Reliability::Probable)));
        let ids: Vec<&str> = p.contacts().iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["INF1", "C1", "C2"]);
        assert_eq!(p.contacts()[1].pos, Pos::new(6000, 0));
        assert_eq!(p.contacts()[1].reliability, Reliability::Confirmed);
        assert_eq!(
            p.contacts()[0],
            p.briefing().intel[0],
            "intel stays as told"
        );
    }

    #[test]
    fn lost_contacts_keep_their_last_known_position() {
        let mut p = picture();
        p.apply(&report(10, contact(1, 7000, Reliability::Probable)));
        p.apply(&report(30, ReportKind::ContactLost { contact: 1 }));
        let c1 = &p.contacts()[1];
        assert_eq!((c1.pos, c1.lost), (Pos::new(7000, 0), Some(Tick(30))));
        p.apply(&report(50, contact(1, 8000, Reliability::Probable)));
        assert_eq!(p.contacts()[1].lost, None, "seen again");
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
        p.apply(&report(60, contact(1, 7000, Reliability::Unclear)));
        p.apply(&report(70, ReportKind::ContactLost { contact: 1 }));
        assert_eq!(
            serde_json::to_string(&p).unwrap(),
            concat!(
                r#"{"briefing":{"mission":"t","callsign":"Eagle","start":{"x":0,"y":0},"#,
                r#""route":[{"name":"Blue","pos":{"x":5000,"y":0}}],"position_report_interval":50,"#,
                r#""intel":[{"id":"INF1","source":{"type":"informant"},"pos":{"x":9000,"y":9000},"#,
                r#""strength":3,"reliability":"probable","uncertainty":10000,"observed":-600,"received":0,"lost":null}]},"#,
                r#""ordered_route":[{"name":"Blue","pos":{"x":5000,"y":0}}],"remaining_route":[],"#,
                r#""last_position":{"tick":50,"pos":{"x":5000,"y":0}},"reached":["Blue"],"#,
                r#""status":"moving","contacts":[{"id":"INF1","source":{"type":"informant"},"#,
                r#""pos":{"x":9000,"y":9000},"strength":3,"reliability":"probable","uncertainty":10000,"observed":-600,"#,
                r#""received":0,"lost":null},{"id":"C1","source":{"type":"squad","callsign":"Eagle"},"#,
                r#""pos":{"x":7000,"y":0},"strength":null,"reliability":"unclear","uncertainty":25000,"observed":60,"#,
                r#""received":60,"lost":70}]}"#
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
            RadioEntry::Report(Report {
                tick: Tick(7),
                received: Tick(40),
                kind: ReportKind::Contact {
                    contact: 2,
                    pos: Pos::new(3, 4),
                    strength: Some(2),
                    reliability: Reliability::Confirmed,
                },
            }),
            RadioEntry::Report(report(8, ReportKind::ContactLost { contact: 2 })),
        ];
        assert_eq!(
            serde_json::to_string(&entries).unwrap(),
            concat!(
                r#"[{"type":"order","tick":3,"command":{"type":"halt"}},"#,
                r#"{"type":"report","tick":4,"received":4,"kind":{"type":"acknowledged","data":"halt"}},"#,
                r#"{"type":"report","tick":5,"received":5,"kind":{"type":"position","data":{"x":1,"y":-2}}},"#,
                r#"{"type":"report","tick":6,"received":6,"kind":{"type":"route_complete"}},"#,
                r#"{"type":"report","tick":7,"received":40,"kind":{"type":"contact","data":{"contact":2,"#,
                r#""pos":{"x":3,"y":4},"strength":2,"reliability":"confirmed"}}},"#,
                r#"{"type":"report","tick":8,"received":8,"kind":{"type":"contact_lost","data":{"contact":2}}}]"#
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
