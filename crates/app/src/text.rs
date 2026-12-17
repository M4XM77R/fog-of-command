//! All player-facing text, from the language file (CLAUDE.md: game texts in
//! English, in language files). Display only, no game rules (rule 3).

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Serialize;
use sim::{
    Action, Codeword, Command, ContactEntry, Gap, Pos, Reliability, Report, ReportKind, Source,
    Tick, Tone,
};

const EN: &str = include_str!("../../../src/lib/i18n/en.json");

/// Stands in for a part of a report lost to interference.
pub const BLANK: &str = "▒▒▒";

fn texts() -> &'static HashMap<String, String> {
    static TEXTS: OnceLock<HashMap<String, String>> = OnceLock::new();
    TEXTS.get_or_init(|| serde_json::from_str(EN).expect("en.json is a flat map of strings"))
}

/// Placeholder values for a text: `{name}` is replaced by the value.
pub type Params<'a> = &'a [(&'a str, String)];

/// Whether a key built at run time (e.g. from a mission's text key) exists.
pub fn has(key: &str) -> bool {
    texts().contains_key(key)
}

/// Looks up `key` and fills in `{name}` placeholders. `{name:one|other}` picks
/// a word by number: `one` if the value is 1, else `other`. A missing key
/// shows itself, so it stands out in the game.
pub fn t(key: &str, params: Params<'_>) -> String {
    let Some(raw) = texts().get(key) else {
        return key.to_owned();
    };
    fill(raw, params)
}

/// Shorthand for a text without placeholders.
pub fn s(key: &str) -> String {
    t(key, &[])
}

fn fill(raw: &str, params: Params<'_>) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let inner = &after[..close];
        let (name, plural) = match inner.split_once(':') {
            Some((n, p)) => (n, p.split_once('|')),
            None => (inner, None),
        };
        match params.iter().find(|(k, _)| *k == name) {
            Some((_, value)) => match plural {
                Some((one, other)) => out.push_str(if value == "1" { one } else { other }),
                None => out.push_str(value),
            },
            None => {
                out.push('{');
                out.push_str(inner);
                out.push('}');
            }
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

/// Like `t`, but the open mission may word it its own way:
/// `mission.<text key>.<key>` if the language file has it.
pub fn tm(mission_key: Option<&str>, key: &str, params: Params<'_>) -> String {
    match mission_key.map(|m| format!("mission.{m}.{key}")) {
        Some(own) if has(&own) => t(&own, params),
        _ => t(key, params),
    }
}

/// The snake_case name serde gives a plain enum value (`ActionKind::SetRoute`
/// is `set_route`): the same names the language file uses.
pub fn name<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(s)) => s,
        _ => String::new(),
    }
}

// --- Formatting --------------------------------------------------------

const TICKS_PER_SECOND: i64 = Tick::PER_SECOND as i64;

/// Game time as `MM:SS`. Times before mission start get a minus sign.
pub fn clock(tick: i64) -> String {
    let sign = if tick < 0 { "-" } else { "" };
    let total = tick.abs() / TICKS_PER_SECOND;
    format!("{sign}{:02}:{:02}", total / 60, total % 60)
}

/// Game time as `MM:SS.t`, for the radio log.
pub fn clock_tenths(tick: Tick) -> String {
    format!("{}.{}", clock(tick.0 as i64), tick.0 % Tick::PER_SECOND)
}

/// A duration, e.g. `7 s`, `4 min`.
pub fn age(ticks: i64) -> String {
    let secs = ticks.max(0) / TICKS_PER_SECOND;
    if secs < 120 {
        format!("{secs} s")
    } else {
        format!("{} min", secs / 60)
    }
}

/// A duration as `MM:SS`, never negative.
pub fn duration(ticks: i64) -> String {
    clock(ticks.max(0))
}

/// Display only: old contacts fade from full opacity after 30 s to 30 % at 3 min.
pub fn fade(age_ticks: i64) -> f32 {
    let secs = age_ticks as f32 / TICKS_PER_SECOND as f32;
    const START: f32 = 30.0;
    const END: f32 = 180.0;
    const MIN: f32 = 0.3;
    if secs <= START {
        1.0
    } else if secs >= END {
        MIN
    } else {
        1.0 - (secs - START) / (END - START) * (1.0 - MIN)
    }
}

/// A grid reference in metres, e.g. `(40.0, 12.5)`.
pub fn grid_ref(pos: Pos) -> String {
    format!(
        "({:.1}, {:.1})",
        pos.x as f64 / 1000.0,
        pos.y as f64 / 1000.0
    )
}

// --- Intel ---------------------------------------------------------------

pub fn strength_text(strength: Option<u32>) -> String {
    match strength {
        None => s("strength.unknown"),
        Some(1) => s("strength.one"),
        Some(n) => t("strength.known", &[("n", n.to_string())]),
    }
}

pub fn reliability_text(reliability: Reliability) -> String {
    s(&format!("reliability.{}", name(&reliability)))
}

pub fn source_text(contact: &ContactEntry) -> String {
    match &contact.source {
        Source::Informant => s("source.informant"),
        Source::Unit { callsign } => t("source.unit", &[("callsign", callsign.clone())]),
    }
}

/// An informant's contact as a line of the radio log.
pub fn intel_text(c: &ContactEntry) -> String {
    t(
        "report.contact",
        &[
            ("id", c.id.clone()),
            ("strength", strength_text(c.strength)),
            ("pos", grid_ref(c.pos)),
            ("reliability", reliability_text(c.reliability)),
        ],
    )
}

// --- Orders --------------------------------------------------------------

pub fn word_text(word: Codeword) -> String {
    s(&format!("word.{}", name(&word)))
}

pub fn action_text(action: &Action) -> String {
    match action {
        Action::Halt => s("action.halt"),
        Action::Resume => s("action.resume"),
        Action::SetRoute(points) => {
            let names: Vec<&str> = points.iter().map(|w| w.name.as_str()).collect();
            t("action.set_route", &[("points", names.join(", "))])
        }
        Action::Secure(building) => t("action.secure", &[("building", building.clone())]),
        Action::Subdue(n) => t("action.subdue", &[("id", format!("C{n}"))]),
        Action::Report => s("action.report"),
    }
}

pub fn order_text(command: &Command) -> String {
    match command {
        Command::Codeword { word } => t("order.codeword", &[("word", word_text(*word))]),
        Command::Withdraw { .. } => s("order.withdraw"),
        Command::Order { to, action, on } => {
            let action = action_text(action);
            match on {
                Some(word) => t(
                    "order.on",
                    &[
                        ("to", to.clone()),
                        ("word", word_text(*word)),
                        ("action", action),
                    ],
                ),
                None => t("order.plain", &[("to", to.clone()), ("action", action)]),
            }
        }
    }
}

// --- Buildings -----------------------------------------------------------

fn persons_text(persons: Option<u32>) -> String {
    match persons {
        None => s("building.persons_unknown"),
        Some(1) => s("building.person"),
        Some(n) => t("building.persons", &[("n", n.to_string())]),
    }
}

fn armed_text(armed: Option<bool>) -> String {
    match armed {
        None => s("building.armed_unknown"),
        Some(true) => s("building.armed"),
        Some(false) => s("building.unarmed"),
    }
}

pub fn building_text(persons: Option<u32>, armed: Option<bool>) -> String {
    format!("{}, {}", persons_text(persons), armed_text(armed))
}

// --- Reports -------------------------------------------------------------

/// A report as Control heard it: in the sender's tone, with lost parts blanked.
pub fn heard_text(report: &Report, mission_key: Option<&str>) -> String {
    report_text(&report.kind, &report.gaps, report.tone, mission_key)
}

/// The text for `key`, or its tense/shaken variant if the language file has one.
fn toned(key: &str, tone: Tone, params: Params<'_>) -> String {
    let variant = format!("{key}.{}", name(&tone));
    if tone != Tone::Calm && has(&variant) {
        t(&variant, params)
    } else {
        t(key, params)
    }
}

pub fn report_text(
    kind: &ReportKind,
    gaps: &[Gap],
    tone: Tone,
    mission_key: Option<&str>,
) -> String {
    let lost = |g: Gap| gaps.contains(&g) || gaps.contains(&Gap::All);
    let blank = |g: Gap, text: String| if lost(g) { BLANK.to_owned() } else { text };
    let named = |n: &str| blank(Gap::Name, n.to_owned());
    let pos = |p: Pos| blank(Gap::Position, grid_ref(p));
    let id = |n: u32| format!("C{n}");
    match kind {
        ReportKind::Acknowledged { action, on } => match on {
            Some(word) => toned("ack.on", tone, &[("word", word_text(*word))]),
            None => toned(&format!("ack.{}", name(action)), tone, &[]),
        },
        ReportKind::CodewordReceived(word) => {
            toned("report.codeword", tone, &[("word", word_text(*word))])
        }
        ReportKind::WaypointReached { waypoint, pos: p } => toned(
            "report.waypoint_reached",
            tone,
            &[("waypoint", named(waypoint)), ("pos", pos(*p))],
        ),
        ReportKind::Position(p) => toned("report.position", tone, &[("pos", pos(*p))]),
        ReportKind::RouteComplete => toned("report.route_complete", tone, &[]),
        ReportKind::Contact {
            contact,
            pos: p,
            strength,
            reliability,
        } => toned(
            "report.contact",
            tone,
            &[
                ("id", id(*contact)),
                ("strength", blank(Gap::Strength, strength_text(*strength))),
                ("pos", pos(*p)),
                ("reliability", reliability_text(*reliability)),
            ],
        ),
        ReportKind::ContactLost { contact } => t("report.contact_lost", &[("id", id(*contact))]),
        ReportKind::OnContact {
            rule,
            contact,
            retreat_to,
        } => t(
            &format!("report.on_contact.{}", name(rule)),
            &[
                ("id", id(*contact)),
                (
                    "waypoint",
                    retreat_to
                        .as_ref()
                        .map(|w| w.name.clone())
                        .unwrap_or_default(),
                ),
            ],
        ),
        ReportKind::PhaseLine { line } => t("report.phase_line", &[("line", named(line))]),
        ReportKind::Building {
            building,
            persons,
            armed,
            reliability,
        } => toned(
            "report.building",
            tone,
            &[
                ("building", building.clone()),
                ("persons", blank(Gap::Persons, persons_text(*persons))),
                ("armed", blank(Gap::Armed, armed_text(*armed))),
                ("reliability", reliability_text(*reliability)),
            ],
        ),
        ReportKind::Compromised => toned("report.compromised", tone, &[]),
        ReportKind::ObjectiveSecured { building } => tm(
            mission_key,
            "report.objective_secured",
            &[("building", named(building))],
        ),
        ReportKind::ObjectiveNotFound { building } => t(
            "report.objective_not_found",
            &[("building", named(building))],
        ),
        ReportKind::SecureFailed { building, reason } => t(
            &format!("report.secure_failed.{}", name(reason)),
            &[("building", named(building))],
        ),
        ReportKind::Subdued { contact, detained } => toned(
            "report.subdued",
            tone,
            &[("id", id(*contact)), ("n", detained.to_string())],
        ),
        ReportKind::SubdueFailed { contact, reason } => toned(
            &format!("report.subdue_failed.{}", name(reason)),
            tone,
            &[("id", id(*contact))],
        ),
        ReportKind::DetaineesSecured { contact } => {
            toned("report.detainees_secured", tone, &[("id", id(*contact))])
        }
        ReportKind::DroneLaunched => s("report.drone_launched"),
        ReportKind::DroneReturning => s("report.drone_returning"),
        ReportKind::DroneLanded => s("report.drone_landed"),
        ReportKind::DroneUnavailable => s("report.drone_unavailable"),
        ReportKind::SayAgain => toned("report.say_again", tone, &[]),
        ReportKind::ConfirmOrder { action } => {
            let cmd = match name(action).as_str() {
                "set_route" => "advance".to_owned(),
                other => other.to_owned(),
            };
            toned(
                "report.confirm_order",
                tone,
                &[("action", s(&format!("cmd.{cmd}")))],
            )
        }
        ReportKind::Sitrep {
            pos: p,
            moving,
            escorting,
        } => {
            let key = if *moving {
                "report.sitrep.moving"
            } else {
                "report.sitrep.static"
            };
            let mut text = toned(key, tone, &[("pos", pos(*p))]);
            if *escorting {
                text.push(' ');
                text.push_str(&tm(mission_key, "report.sitrep.escorting", &[]));
            }
            text
        }
        ReportKind::TakingCover { contact } => {
            toned("report.taking_cover", tone, &[("id", id(*contact))])
        }
        ReportKind::MovingOn => s("report.moving_on"),
        ReportKind::Unreadable => s("report.unreadable"),
        ReportKind::UnderFire { contact } => match contact {
            None => toned("report.under_fire", tone, &[]),
            Some(c) => toned("report.under_fire_from", tone, &[("id", id(*c))]),
        },
        ReportKind::Casualties { strength } => {
            toned("report.casualties", tone, &[("n", strength.to_string())])
        }
        ReportKind::FallingBack { strength } => {
            toned("report.falling_back", tone, &[("n", strength.to_string())])
        }
        ReportKind::OutOfAction => toned("report.out_of_action", tone, &[]),
        ReportKind::EnemyBroken { contact } => {
            toned("report.enemy_broken", tone, &[("id", id(*contact))])
        }
        ReportKind::EnemyDestroyed { contact } => {
            toned("report.enemy_destroyed", tone, &[("id", id(*contact))])
        }
        ReportKind::SectorClear => toned("report.sector_clear", tone, &[]),
    }
}

/// Reports that need the player's attention, shown in a warning colour.
pub fn is_alert(kind: &ReportKind) -> bool {
    matches!(
        kind,
        ReportKind::Compromised
            | ReportKind::ObjectiveNotFound { .. }
            | ReportKind::SecureFailed { .. }
            | ReportKind::SubdueFailed { .. }
            | ReportKind::DroneReturning
            | ReportKind::SayAgain
            | ReportKind::ConfirmOrder { .. }
            | ReportKind::TakingCover { .. }
            | ReportKind::UnderFire { .. }
            | ReportKind::Casualties { .. }
            | ReportKind::FallingBack { .. }
            | ReportKind::OutOfAction
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{ActionKind, Waypoint};

    #[test]
    fn placeholders_and_plurals_are_filled() {
        assert_eq!(
            fill(
                "{to}, {action}.",
                &[("to", "Eagle".into()), ("action", "halt".into())]
            ),
            "Eagle, halt."
        );
        assert_eq!(
            fill("{n} {n:hostile|hostiles}", &[("n", "1".into())]),
            "1 hostile"
        );
        assert_eq!(
            fill("{n} {n:hostile|hostiles}", &[("n", "3".into())]),
            "3 hostiles"
        );
        assert_eq!(fill("{missing} stays", &[]), "{missing} stays");
        assert_eq!(t("no.such.key", &[]), "no.such.key");
    }

    #[test]
    fn enum_names_match_the_language_file() {
        assert_eq!(name(&ActionKind::SetRoute), "set_route");
        for word in [
            Codeword::Anchor,
            Codeword::Lantern,
            Codeword::Granite,
            Codeword::Heron,
            Codeword::Abort,
        ] {
            assert!(has(&format!("word.{}", name(&word))));
        }
        assert!(has(&format!(
            "reliability.{}",
            name(&Reliability::Probable)
        )));
    }

    #[test]
    fn orders_and_reports_read_like_the_old_ui() {
        let route = Command::order(
            "Eagle",
            Action::SetRoute(vec![Waypoint {
                name: "P1".into(),
                pos: Pos::from_metres(1, 2),
            }]),
        );
        assert_eq!(order_text(&route), "Eagle, advance to P1.");
        let ack = ReportKind::Acknowledged {
            action: ActionKind::Halt,
            on: None,
        };
        assert_eq!(report_text(&ack, &[], Tone::Calm, None), "Halting, out.");
        assert_eq!(report_text(&ack, &[], Tone::Shaken, None), "Halt— copy.");
        let pos = ReportKind::Position(Pos::from_metres(40, 12));
        assert!(report_text(&pos, &[Gap::Position], Tone::Calm, None).contains(BLANK));
    }

    #[test]
    fn every_report_has_its_text() {
        let kinds = [
            ReportKind::RouteComplete,
            ReportKind::Compromised,
            ReportKind::DroneLaunched,
            ReportKind::SayAgain,
            ReportKind::MovingOn,
            ReportKind::Unreadable,
            ReportKind::OutOfAction,
            ReportKind::SectorClear,
            ReportKind::UnderFire { contact: None },
            ReportKind::Casualties { strength: 80 },
        ];
        for kind in kinds {
            let text = report_text(&kind, &[], Tone::Calm, None);
            assert!(!text.starts_with("report."), "{kind:?}: {text}");
        }
    }

    #[test]
    fn times_format_like_the_clock() {
        assert_eq!(clock(-18000), "-30:00");
        assert_eq!(clock_tenths(Tick(605)), "01:00.5");
        assert_eq!(age(70), "7 s");
        assert_eq!(age(3000), "5 min");
        assert_eq!(fade(0), 1.0);
        assert_eq!(fade(10_000), 0.3);
    }
}
