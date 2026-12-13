//! What the player sends over the radio: orders to one unit and code words to all.

use serde::{Deserialize, Serialize};

use crate::geom::{Tick, Waypoint};

/// A code word agreed in the plan. One radio call sets off every order tied to it.
/// `Abort` is the fixed fallback: every squad takes its retreat route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Codeword {
    Anchor,
    Lantern,
    Granite,
    Heron,
    Abort,
}

impl Codeword {
    /// The code words a player can tie orders to (all but `Abort`).
    pub const PLANNABLE: [Codeword; 4] = [
        Codeword::Anchor,
        Codeword::Lantern,
        Codeword::Granite,
        Codeword::Heron,
    ];
}

/// What a unit is told to do.
///
/// JSON form: `{"type": "halt"}`, `{"type": "set_route", "data": [waypoints]}`,
/// `{"type": "secure", "data": "Barn"}`, `{"type": "subdue", "data": 3}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum Action {
    /// Stop moving and hold position.
    Halt,
    /// Continue the current route after a `Halt`.
    Resume,
    /// Replace the route. Does not lift a `Halt`.
    SetRoute(Vec<Waypoint>),
    /// Go into the named building and look for the objective. Squads only,
    /// and only when they stand at the building.
    Secure(String),
    /// Overpower and detain the enemy group with this contact number (`C3` is 3).
    /// Squads only, the group must be close (M7).
    Subdue(u32),
    /// Report position and state (a sitrep). Costs airtime both ways.
    Report,
}

/// The type of an action without its payload, used in acknowledgements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    Halt,
    Resume,
    SetRoute,
    Secure,
    Subdue,
    Report,
}

impl Action {
    pub fn kind(&self) -> ActionKind {
        match self {
            Action::Halt => ActionKind::Halt,
            Action::Resume => ActionKind::Resume,
            Action::SetRoute(_) => ActionKind::SetRoute,
            Action::Secure(_) => ActionKind::Secure,
            Action::Subdue(_) => ActionKind::Subdue,
            Action::Report => ActionKind::Report,
        }
    }
}

/// One radio call from Control (DESIGN.md: recipient + action + place + condition).
///
/// JSON form: `{"type": "order", "to": "Eagle", "action": {..}, "on": null}` or
/// `{"type": "codeword", "word": "anchor"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    /// An order for one unit. With `on`, the unit waits for that code word.
    Order {
        to: String,
        action: Action,
        #[serde(default)]
        on: Option<Codeword>,
    },
    /// A code word for all units.
    Codeword { word: Codeword },
    /// Takes back a call that still waits for the channel. `call` counts Control's
    /// calls from 0 in the order they were given (see `PlayerPicture::outbox`).
    Withdraw { call: u32 },
}

impl Command {
    /// An order to carry out at once.
    pub fn order(to: &str, action: Action) -> Self {
        Command::Order {
            to: to.to_owned(),
            action,
            on: None,
        }
    }
}

/// A code word and the action a unit takes when it hears it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodewordOrder {
    pub codeword: Codeword,
    pub action: Action,
}

/// A command that is executed at a fixed tick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledCommand {
    pub at: Tick,
    pub command: Command,
}

impl ScheduledCommand {
    pub fn new(at: Tick, command: Command) -> Self {
        Self { at, command }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Pos;

    #[test]
    fn commands_from_the_ui_parse() {
        let json = r#"{"type":"order","to":"Eagle","action":{"type":"set_route","data":[{"name":"P1","pos":{"x":1000,"y":-500}}]}}"#;
        assert_eq!(
            serde_json::from_str::<Command>(json).unwrap(),
            Command::order(
                "Eagle",
                Action::SetRoute(vec![Waypoint {
                    name: "P1".into(),
                    pos: Pos::new(1000, -500)
                }])
            )
        );
        let json = r#"{"type":"order","to":"Viper","action":{"type":"secure","data":"Barn"},"on":"anchor"}"#;
        assert_eq!(
            serde_json::from_str::<Command>(json).unwrap(),
            Command::Order {
                to: "Viper".into(),
                action: Action::Secure("Barn".into()),
                on: Some(Codeword::Anchor)
            }
        );
        assert_eq!(
            serde_json::from_str::<Command>(r#"{"type":"codeword","word":"abort"}"#).unwrap(),
            Command::Codeword {
                word: Codeword::Abort
            }
        );
    }

    #[test]
    fn abort_is_not_plannable() {
        assert!(!Codeword::PLANNABLE.contains(&Codeword::Abort));
    }
}
