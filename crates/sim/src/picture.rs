//! What the player knows. Built from reports only, never from the truth.

use crate::command::CommandKind;
use crate::geom::{Pos, Tick};
use crate::report::{Report, ReportKind};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayerPicture {
    last_position: Option<(Tick, Pos)>,
    reached: Vec<String>,
    route_complete: bool,
    log: Vec<Report>,
}

impl PlayerPicture {
    pub fn apply(&mut self, report: &Report) {
        match &report.kind {
            ReportKind::Position(pos) | ReportKind::WaypointReached { pos, .. } => {
                self.last_position = Some((report.tick, *pos));
            }
            ReportKind::RouteComplete => self.route_complete = true,
            ReportKind::Acknowledged(CommandKind::SetRoute) => self.route_complete = false,
            ReportKind::Acknowledged(_) => {}
        }
        if let ReportKind::WaypointReached { waypoint, .. } = &report.kind {
            self.reached.push(waypoint.clone());
        }
        self.log.push(report.clone());
    }

    /// Last reported position and when it was reported.
    pub fn last_position(&self) -> Option<(Tick, Pos)> {
        self.last_position
    }

    /// Names of reported waypoints, in order.
    pub fn reached(&self) -> &[String] {
        &self.reached
    }

    pub fn route_complete(&self) -> bool {
        self.route_complete
    }

    /// Every report received so far, in order.
    pub fn log(&self) -> &[Report] {
        &self.log
    }
}
