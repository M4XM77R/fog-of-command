//! The mission screen: steps before the start, the running mission (top bar,
//! units, radio log, order bar, map), a short debrief, the pause menu and the
//! instructor's card. Display only: every decision goes to `Game` (rule 3).

use std::collections::HashMap;

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use game::{Phase, SPEEDS, Session, View};
use sim::{
    Action, Briefing, Codeword, Command, ContactEntry, OrderState, Outcome, PlayerPicture, Pos,
    RadioEntry, ReportedStatus, Source, Speaker, UnitKind, Waypoint,
};

use crate::map::{self, MapInput, MapScene, MapState, SceneInput, Target};
use crate::text::{
    age, building_text, clock, clock_tenths, duration, grid_ref, heard_text, intel_text, is_alert,
    name, order_text, reliability_text, s, source_text, strength_text, t, tm, word_text,
};
use crate::theme::{self, heading, toggle};
use crate::{GameRes, Screen};

pub fn plugin(app: &mut App) {
    app.init_resource::<MissionUi>()
        .add_systems(OnEnter(Screen::Mission), enter)
        .add_systems(FixedUpdate, tick.run_if(in_state(Screen::Mission)));
}

/// One real-time tick of the open mission.
fn tick(mut game: ResMut<GameRes>) {
    game.tick();
}

fn enter(mut ui: ResMut<MissionUi>, game: Res<GameRes>, mut map: ResMut<MapState>) {
    *ui = MissionUi {
        view: game.view(),
        ..default()
    };
    map.fit = true;
}

/// What the order bar is building.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum OrderKind {
    Halt,
    Resume,
    #[default]
    Advance,
    Secure,
    Subdue,
    Report,
}

impl OrderKind {
    fn key(self) -> &'static str {
        match self {
            OrderKind::Halt => "cmd.halt",
            OrderKind::Resume => "cmd.resume",
            OrderKind::Advance => "cmd.advance",
            OrderKind::Secure => "cmd.secure",
            OrderKind::Subdue => "cmd.subdue",
            OrderKind::Report => "cmd.report",
        }
    }
}

/// Where an advance goes.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    Known(String),
    /// The points marked on the map.
    Map,
}

/// The screen's own state. Nothing in here is game state.
#[derive(Resource, Default)]
pub struct MissionUi {
    /// The view before the start and after the end (briefing, plan, debrief).
    view: Option<View>,
    selected: Option<String>,
    map_points: Vec<Pos>,
    /// Number of the next map point name ("P1", "P2", ...).
    point_number: u32,
    kind: OrderKind,
    place: Option<Place>,
    building: Option<String>,
    target: Option<u32>,
    when: Option<Codeword>,
    /// Abort needs a second press within 3 s.
    abort_armed: Option<f64>,
    picked: Option<Target>,
    menu_open: bool,
    confirm_leave: bool,
    confirm_skip: bool,
    error: Option<String>,
    /// Where each unit is drawn: glides towards the estimate instead of jumping.
    shown: HashMap<String, Vec2>,
    /// Real time of the last frame, for the glide.
    last_frame: f64,
}

/// Something the player asked for. Collected while drawing, done afterwards.
enum Act {
    Phase(Phase),
    Start,
    Issue(Command),
    Pause(bool),
    Speed(u8),
    TutorialContinue,
    TutorialSkip,
    Restart(bool),
    Leave,
}

pub fn ui(
    mut contexts: EguiContexts,
    mut game: ResMut<GameRes>,
    mut state: ResMut<MissionUi>,
    mut map_state: ResMut<MapState>,
    mut scene: ResMut<MapScene>,
    mut next: ResMut<NextState<Screen>>,
    time: Res<Time<Real>>,
) -> Result {
    let ctx = contexts.ctx_mut()?.clone();
    let Some(session) = game.session() else {
        next.set(Screen::Menu);
        return Ok(());
    };
    let mut acts = Vec::new();
    let ui_state = &mut *state;
    if ui_state
        .abort_armed
        .is_some_and(|at| time.elapsed_secs_f64() - at > 3.0)
    {
        ui_state.abort_armed = None;
    }
    if ui_state
        .view
        .as_ref()
        .is_none_or(|v| v.phase != session.phase())
    {
        ui_state.view = Some(session.view());
    }
    keys(&ctx, session, ui_state, &mut acts);

    let mut root = egui::Ui::new(
        ctx.clone(),
        "mission".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.content_rect()),
    );
    match session.phase() {
        Phase::Running => {
            if let Some(picture) = session.picture() {
                running(
                    &mut root,
                    session,
                    picture,
                    ui_state,
                    &mut map_state,
                    &mut scene,
                    &mut acts,
                    time.elapsed_secs_f64(),
                );
            }
        }
        Phase::Debrief => debrief(
            &mut root,
            session,
            ui_state,
            &mut map_state,
            &mut scene,
            &mut acts,
        ),
        _ => before_start(
            &mut root,
            session,
            ui_state,
            &mut map_state,
            &mut scene,
            &mut acts,
        ),
    }
    tutorial_card(&ctx, session, ui_state, &mut acts);
    if ui_state.menu_open {
        pause_menu(&ctx, session, ui_state, &mut acts);
    }
    if let Some(Target::Contact(id)) = &ui_state.picked {
        let contact = session
            .picture()
            .map(|p| p.contacts())
            .unwrap_or_else(|| {
                ui_state
                    .view
                    .as_ref()
                    .map_or(&[], |v| &v.briefing.intel[..])
            })
            .iter()
            .find(|c| &c.id == id)
            .cloned();
        if let (Some(c), Some(rect)) = (contact, map_state.rect)
            && !contact_info(&ctx, rect, &c, session.time().0 as i64)
        {
            ui_state.picked = None;
        }
    } else if let Some(Target::Building(name)) = &ui_state.picked
        && let Some(rect) = map_state.rect
        && !building_info(&ctx, rect, session, ui_state.view.as_ref(), name)
    {
        ui_state.picked = None;
    }

    for act in acts {
        let result = match act {
            Act::Phase(phase) => {
                let plan = session_plan(&game);
                game.set_plan(phase, plan).map(|_| ())
            }
            Act::Start => {
                let plan = session_plan(&game);
                game.start_mission(plan).map(|_| ())
            }
            Act::Issue(command) => {
                if let (
                    Command::Order {
                        action: Action::SetRoute(_),
                        ..
                    },
                    Some(Place::Map),
                ) = (&command, &state.place)
                {
                    state.point_number += state.map_points.len() as u32;
                    state.map_points.clear();
                    state.place = None;
                }
                game.issue(command)
            }
            Act::Pause(paused) => game.set_paused(paused),
            Act::Speed(speed) => game.set_speed(speed),
            Act::TutorialContinue => game.tutorial_continue().map(|_| ()),
            Act::TutorialSkip => game.tutorial_skip().map(|_| ()),
            Act::Restart(same) => {
                state.menu_open = false;
                map_state.fit = true;
                game.restart(same).map(|_| ())
            }
            Act::Leave => {
                game.close_mission();
                next.set(Screen::Menu);
                Ok(())
            }
        };
        state.error = result.err().map(|e| format!("{e:?}"));
        state.view = game.view();
    }
    Ok(())
}

fn session_plan(game: &GameRes) -> sim::Plan {
    game.session()
        .map(|s| s.current_plan().clone())
        .unwrap_or_else(|| unreachable!("acts only come from an open mission"))
}

/// Space: pause · 1–n: unit · +/−: speed · Esc: menu.
fn keys(ctx: &egui::Context, session: &Session, ui: &mut MissionUi, acts: &mut Vec<Act>) {
    if ctx.egui_wants_keyboard_input() {
        return;
    }
    ctx.input(|i| {
        if i.key_pressed(egui::Key::Escape) {
            if ui.picked.is_some() {
                ui.picked = None;
            } else {
                ui.menu_open = !ui.menu_open;
                ui.confirm_leave = false;
                if session.phase() == Phase::Running {
                    acts.push(Act::Pause(ui.menu_open));
                }
            }
        }
        if session.phase() != Phase::Running || ui.menu_open {
            return;
        }
        if i.key_pressed(egui::Key::Space) {
            acts.push(Act::Pause(!session.paused()));
        }
        let speed = session.speed();
        let at = SPEEDS.iter().position(|&s| s == speed).unwrap_or(0);
        if i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals) {
            acts.push(Act::Speed(SPEEDS[(at + 1).min(SPEEDS.len() - 1)]));
        }
        if i.key_pressed(egui::Key::Minus) {
            acts.push(Act::Speed(SPEEDS[at.saturating_sub(1)]));
        }
        let numbers = [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
            egui::Key::Num8,
            egui::Key::Num9,
        ];
        if let Some(picture) = session.picture() {
            for (key, unit) in numbers.iter().zip(picture.units()) {
                if i.key_pressed(*key) && unit.kind != UnitKind::Post {
                    ui.selected = Some(unit.callsign.clone());
                }
            }
        }
    });
}

fn mission_key(briefing: &Briefing) -> Option<&str> {
    briefing.text_key.as_deref()
}

/// Mission texts from the language file, with the mission's own parameters.
fn mission_text(briefing: &Briefing, part: &str) -> Option<String> {
    let key = format!("mission.{}.{part}", briefing.text_key.as_deref()?);
    crate::text::has(&key).then(|| {
        let params: Vec<(&str, String)> = briefing
            .text_params
            .iter()
            .map(|(k, v)| (k.as_str(), v.clone()))
            .collect();
        t(&key, &params)
    })
}

fn map_area(
    ui: &mut egui::Ui,
    map_state: &mut MapState,
    scene: &MapScene,
    state: &mut MissionUi,
    pick_points: bool,
) {
    match map::show(ui, map_state, scene) {
        MapInput::None => {}
        MapInput::Picked(target) => state.picked = Some(target),
        MapInput::Point(pos, shift) if pick_points => {
            if !shift {
                state.map_points.clear();
            }
            state.map_points.push(pos);
            state.place = Some(Place::Map);
            if state.kind != OrderKind::Advance {
                state.kind = OrderKind::Advance;
            }
        }
        MapInput::Point(..) => state.picked = None,
    }
}

// --- Before the start ---------------------------------------------------------

const BEFORE: [Phase; 4] = [
    Phase::Mission,
    Phase::Recon,
    Phase::Planning,
    Phase::Briefing,
];

fn before_start(
    root: &mut egui::Ui,
    session: &Session,
    state: &mut MissionUi,
    map_state: &mut MapState,
    scene: &mut MapScene,
    acts: &mut Vec<Act>,
) {
    let Some(view) = state.view.clone() else {
        return;
    };
    let b = &view.briefing;
    let phase = session.phase();
    egui::Panel::top("phases").show(root, |ui| {
        ui.horizontal(|ui| {
            if ui.button("☰").on_hover_text(s("nav.menu_key")).clicked() {
                state.menu_open = true;
            }
            for p in BEFORE.iter().chain([Phase::Running].iter()) {
                let label = s(&format!("phase.{}", name(p)));
                let current = *p == phase;
                ui.label(
                    egui::RichText::new(label).font(theme::mono(13.0)).color(
                        if current {
                            theme::TEXT
                        } else {
                            theme::TEXT_DIM
                        }
                        .egui(),
                    ),
                );
                ui.label(egui::RichText::new("›").color(theme::LINE.egui()));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let at = BEFORE.iter().position(|p| *p == phase).unwrap_or(0);
                if phase == Phase::Briefing {
                    if ui
                        .button(egui::RichText::new(s("nav.start")).strong())
                        .clicked()
                    {
                        acts.push(Act::Start);
                    }
                } else if ui.button(format!("{} ▸", s("nav.next"))).clicked() {
                    acts.push(Act::Phase(BEFORE[at + 1]));
                }
                ui.label(
                    egui::RichText::new(s("menu.native_plan_later"))
                        .small()
                        .color(theme::TEXT_DIM.egui()),
                );
            });
        });
        if let Some(e) = &state.error {
            ui.colored_label(theme::ENEMY.egui(), e);
        }
    });
    egui::Panel::left("brief")
        .default_size(380.0)
        .resizable(true)
        .show(root, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| briefing_text(ui, b));
        });
    scene.build(&SceneInput {
        briefing: b,
        plan: Some(&view.plan),
        picture: None,
        time: 0,
        selected: state.selected.as_deref(),
        map_points: &[],
        aim: None,
        mission_key: mission_key(b),
        shown: None,
    });
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(root, |ui| map_area(ui, map_state, scene, state, false));
}

fn briefing_text(ui: &mut egui::Ui, b: &Briefing) {
    ui.add_space(8.0);
    ui.label(
        egui::RichText::new(mission_text(b, "title").unwrap_or_else(|| b.mission.clone()))
            .heading(),
    );
    let story = b
        .text_key
        .as_deref()
        .map(|k| format!("story.{k}.dossier"))
        .filter(|k| crate::text::has(k));
    if let Some(story) = story {
        ui.label(egui::RichText::new(s(&story)).color(theme::TEXT_DIM.egui()));
    }
    ui.label(mission_text(b, "summary").unwrap_or_else(|| s("mission.generic.summary")));
    if let Some(objective) = mission_text(b, "objective") {
        heading(ui, &s("mission.objective"));
        ui.label(objective);
    }
    heading(ui, &s("mission.time"));
    ui.label(
        egui::RichText::new(if b.time_limit.0 > 0 {
            t(
                "mission.time_value",
                &[("min", (b.time_limit.0 / 600).to_string())],
            )
        } else {
            s("mission.no_limit")
        })
        .font(theme::mono(13.0)),
    );
    heading(ui, &s("mission.units"));
    for u in &b.units {
        let mut line = format!(
            "{} · {}",
            u.callsign,
            match u.class {
                Some(class) => s(&format!("class.{}", name(&class))),
                None => s(&format!("kind.{}", name(&u.kind))),
            }
        );
        if let Some(e) = u.experience {
            line.push_str(&format!(" · {}", s(&format!("experience.{}", name(&e)))));
        }
        ui.label(egui::RichText::new(line).color(theme::OWN.egui()));
        if let Some(leader) = mission_text(b, &format!("leader.{}", u.callsign)) {
            ui.label(
                egui::RichText::new(leader)
                    .small()
                    .color(theme::TEXT_DIM.egui()),
            );
        }
    }
    let rules: Vec<String> = (1..=5)
        .filter_map(|n| mission_text(b, &format!("roe{n}")))
        .collect();
    if !rules.is_empty() {
        heading(ui, &s("mission.roe"));
        for (i, r) in rules.iter().enumerate() {
            ui.label(format!("{}. {r}", i + 1));
        }
    }
    if !b.objective_tips.is_empty() {
        heading(ui, &s("mission.intel"));
        for tip in &b.objective_tips {
            ui.label(
                egui::RichText::new(format!(
                    "{} ({}, {})",
                    tm(
                        mission_key(b),
                        "mission.tip",
                        &[("id", tip.id.clone()), ("building", tip.building.clone())]
                    ),
                    reliability_text(tip.reliability),
                    t("report.seen_at", &[("time", clock(tip.observed))])
                ))
                .font(theme::mono(12.0))
                .color(theme::UNKNOWN.egui()),
            );
        }
    }
}

// --- Running ---------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn running(
    root: &mut egui::Ui,
    session: &Session,
    picture: &PlayerPicture,
    state: &mut MissionUi,
    map_state: &mut MapState,
    scene: &mut MapScene,
    acts: &mut Vec<Act>,
    now: f64,
) {
    let b = picture.briefing();
    let time = session.time().0 as i64;
    if state.selected.is_none() {
        state.selected = picture
            .units()
            .iter()
            .find(|u| u.kind != UnitKind::Post)
            .map(|u| u.callsign.clone());
    }
    glide(picture, state, now);
    egui::Panel::top("top").show(root, |ui| top_bar(ui, session, picture, state, acts));
    egui::Panel::left("units")
        .default_size(300.0)
        .resizable(true)
        .show(root, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| unit_list(ui, picture, time, state, acts));
        });
    egui::Panel::right("radio")
        .default_size(440.0)
        .resizable(true)
        .show(root, |ui| radio_log(ui, b, picture.radio_log()));
    egui::Panel::bottom("orders").show(root, |ui| order_bar(ui, picture, state, acts, now));

    let aim = (state.kind == OrderKind::Subdue)
        .then_some(state.selected.as_deref())
        .flatten()
        .map(|unit| (unit, state.target.map(|n| format!("C{n}"))));
    scene.build(&SceneInput {
        briefing: b,
        plan: None,
        picture: Some(picture),
        time,
        selected: state.selected.as_deref(),
        map_points: &state.map_points,
        aim,
        mission_key: mission_key(b),
        shown: Some(&state.shown),
    });
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(root, |ui| {
            map_area(ui, map_state, scene, state, true);
            let hint = egui::RichText::new(s("map.click_hint"))
                .small()
                .color(theme::TEXT_DIM.egui());
            ui.put(
                egui::Rect::from_min_size(
                    ui.max_rect().left_bottom() + egui::vec2(8.0, -22.0),
                    egui::vec2(400.0, 18.0),
                ),
                egui::Label::new(hint),
            );
        });
}

/// How fast a drawn unit closes the gap to its estimate, per second. The sim
/// moves the estimate in 100 ms steps (more at x4) and puts it back to each new
/// fix; drawn as is, the unit jumps. Display only (rule 3).
const GLIDE_RATE: f32 = 6.0;

fn glide(picture: &PlayerPicture, state: &mut MissionUi, now: f64) {
    let dt = (now - state.last_frame).clamp(0.0, 0.25) as f32;
    state.last_frame = now;
    let step = 1.0 - (-GLIDE_RATE * dt).exp();
    for unit in picture.units() {
        let target = map::metres(unit.estimate.pos);
        let shown = state.shown.entry(unit.callsign.clone()).or_insert(target);
        *shown += (target - *shown) * step;
    }
}

fn top_bar(
    ui: &mut egui::Ui,
    session: &Session,
    picture: &PlayerPicture,
    state: &mut MissionUi,
    acts: &mut Vec<Act>,
) {
    let b = picture.briefing();
    let time = session.time().0 as i64;
    ui.horizontal(|ui| {
        if ui.button("☰").on_hover_text(s("nav.menu_key")).clicked() {
            state.menu_open = true;
            acts.push(Act::Pause(true));
        }
        ui.label(t(
            "top.mission",
            &[(
                "name",
                mission_text(b, "title").unwrap_or_else(|| b.mission.clone()),
            )],
        ));
        ui.label(egui::RichText::new(clock(time)).font(theme::mono(16.0)));
        if b.time_limit.0 > 0 {
            let left = b.time_limit.0 as i64 - time;
            let color = if left < 6000 {
                theme::UNKNOWN
            } else {
                theme::TEXT_DIM
            };
            ui.label(
                egui::RichText::new(t("top.dawn", &[("time", duration(left))]))
                    .font(theme::mono(13.0))
                    .color(color.egui()),
            );
        }
        let paused = session.paused();
        let label = if paused {
            format!("❚❚ {}", s("top.paused"))
        } else {
            format!("▶ {}", s("top.running"))
        };
        if toggle(
            ui,
            paused,
            egui::RichText::new(label).font(theme::mono(13.0)),
        )
        .clicked()
        {
            acts.push(Act::Pause(!paused));
        }
        for speed in SPEEDS {
            if toggle(
                ui,
                session.speed() == speed,
                t("top.speed", &[("n", speed.to_string())]),
            )
            .clicked()
            {
                acts.push(Act::Speed(speed));
            }
        }
        if b.radio_net {
            let channel = picture.channel();
            let mut text = format!("{}  ", s("top.channel"));
            match &channel.on_air {
                Some((who, ends)) => {
                    let left = ((ends.0 as i64 - time) as f64 / 10.0).ceil().max(1.0) as i64;
                    text.push_str(&match who {
                        Speaker::Control => s("top.channel_control"),
                        Speaker::Unit(callsign) => {
                            t("top.channel_unit", &[("callsign", callsign.clone())])
                        }
                        Speaker::Static => s("top.channel_static"),
                    });
                    text.push_str(&format!(
                        " {}",
                        t("top.channel_left", &[("s", left.to_string())])
                    ));
                }
                None => text.push_str(&s("top.channel_free")),
            }
            if !channel.outbox.is_empty() {
                text.push_str(&format!(
                    " · {}",
                    t("top.waiting", &[("n", channel.outbox.len().to_string())])
                ));
            }
            let color = if channel.on_air.is_some() {
                theme::UNKNOWN
            } else {
                theme::TEXT_DIM
            };
            ui.label(
                egui::RichText::new(text)
                    .font(theme::mono(13.0))
                    .color(color.egui()),
            );
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(t("top.seed", &[("seed", session.seed().to_string())]))
                    .font(theme::mono(12.0))
                    .color(theme::TEXT_DIM.egui()),
            );
            ui.label(
                egui::RichText::new(t("top.hint", &[("n", b.units.len().to_string())]))
                    .small()
                    .color(theme::TEXT_DIM.egui()),
            );
        });
    });
}

fn status_symbol(status: ReportedStatus) -> &'static str {
    match status {
        ReportedStatus::Moving => "▶",
        ReportedStatus::Halted => "■",
        ReportedStatus::RouteComplete => "✓",
        ReportedStatus::Securing => "⊕",
        ReportedStatus::Subduing => "⊗",
        ReportedStatus::Returning => "↩",
        ReportedStatus::Grounded => "▽",
        ReportedStatus::Observing => "◉",
    }
}

fn unit_list(
    ui: &mut egui::Ui,
    picture: &PlayerPicture,
    time: i64,
    state: &mut MissionUi,
    acts: &mut Vec<Act>,
) {
    let b = picture.briefing();
    heading(ui, &s("units.title"));
    for (i, unit) in picture.units().iter().enumerate() {
        let selected = state.selected.as_deref() == Some(unit.callsign.as_str());
        let stroke = if selected { theme::OWN } else { theme::LINE };
        let frame = egui::Frame::NONE
            .fill(theme::BG.egui())
            .stroke(egui::Stroke::new(1.0, stroke.egui()))
            .corner_radius(3)
            .inner_margin(8);
        let response = frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{}", i + 1))
                            .font(theme::mono(12.0))
                            .color(theme::TEXT_DIM.egui()),
                    );
                    ui.label(
                        egui::RichText::new(&unit.callsign)
                            .strong()
                            .color(theme::OWN.egui()),
                    );
                    ui.label(
                        egui::RichText::new(s(&format!("kind.{}", name(&unit.kind))))
                            .small()
                            .color(theme::TEXT_DIM.egui()),
                    );
                });
                ui.label(format!(
                    "{} {}",
                    status_symbol(unit.status),
                    s(&format!("status.{}", name(&unit.status)))
                ));
                let line = |ui: &mut egui::Ui, text: String, color: theme::Rgb| {
                    ui.label(egui::RichText::new(text).small().color(color.egui()));
                };
                if b.battle.is_some() && unit.kind == UnitKind::Squad {
                    let strength = unit.strength as f32 / 100.0;
                    ui.add(
                        egui::ProgressBar::new(strength).desired_height(6.0).fill(
                            if unit.strength < 50 {
                                theme::ENEMY
                            } else {
                                theme::OWN
                            }
                            .egui(),
                        ),
                    );
                    let text = if unit.strength == 0 {
                        s("units.out_of_action")
                    } else {
                        t("units.strength", &[("n", unit.strength.to_string())])
                    };
                    line(
                        ui,
                        text,
                        if unit.strength < 50 {
                            theme::ENEMY
                        } else {
                            theme::TEXT_DIM
                        },
                    );
                } else if unit.compromised {
                    line(ui, format!("⚠ {}", s("units.compromised")), theme::UNKNOWN);
                }
                if unit.escorting {
                    line(
                        ui,
                        format!("★ {}", tm(mission_key(b), "units.escorting", &[])),
                        theme::CIVILIAN,
                    );
                }
                if unit.kind == UnitKind::Drone {
                    let left = match unit.launched {
                        None => b.drone_time.0 as i64,
                        Some(_) if unit.status == ReportedStatus::Grounded => 0,
                        Some(at) => b.drone_time.0 as i64 - (time - at.0 as i64),
                    };
                    line(
                        ui,
                        t("units.flight", &[("time", duration(left))]),
                        theme::TEXT_DIM,
                    );
                }
                if unit.kind != UnitKind::Post {
                    line(
                        ui,
                        match unit.last_position {
                            Some(fix) => {
                                t("units.last_fix", &[("age", age(time - fix.tick.0 as i64))])
                            }
                            None => s("units.no_fix"),
                        },
                        theme::TEXT_DIM,
                    );
                    line(
                        ui,
                        if unit.reached.is_empty() {
                            s("units.reached_none")
                        } else {
                            t("units.reached", &[("list", unit.reached.join(", "))])
                        },
                        theme::TEXT_DIM,
                    );
                }
                if !unit.waiting.is_empty() {
                    let words: Vec<String> =
                        unit.waiting.iter().map(|o| word_text(o.codeword)).collect();
                    line(
                        ui,
                        t("units.waiting", &[("list", words.join(", "))]),
                        theme::UNKNOWN,
                    );
                }
                if let Some(order) = unit
                    .last_order
                    .as_ref()
                    .filter(|o| o.state != OrderState::Withdrawn)
                {
                    let color = match order.state {
                        OrderState::Acknowledged => theme::CIVILIAN,
                        OrderState::SayAgain | OrderState::Confirm | OrderState::NoAck => {
                            theme::UNKNOWN
                        }
                        _ => theme::TEXT_DIM,
                    };
                    line(ui, s(&format!("order.state.{}", name(&order.state))), color);
                    line(
                        ui,
                        t("units.last_order", &[("order", order_text(&order.command))]),
                        theme::TEXT_DIM,
                    );
                }
            })
            .response
            .interact(egui::Sense::click());
        if response.clicked() && unit.kind != UnitKind::Post {
            state.selected = Some(unit.callsign.clone());
        }
        if let Some(order) = &unit.last_order
            && matches!(
                order.state,
                OrderState::SayAgain | OrderState::NoAck | OrderState::Confirm
            )
            && ui.button(format!("↻ {}", s("units.resend"))).clicked()
        {
            acts.push(Act::Issue(order.command.clone()));
        }
        ui.add_space(4.0);
    }
}

fn radio_log(ui: &mut egui::Ui, b: &Briefing, entries: &[RadioEntry]) {
    heading(ui, &s("radio.title"));
    let key = mission_key(b);
    egui::ScrollArea::vertical()
        .stick_to_bottom(true)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let row = |ui: &mut egui::Ui,
                       time: String,
                       from: String,
                       from_color: theme::Rgb,
                       text: String,
                       color: theme::Rgb| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(time)
                            .font(theme::mono(12.0))
                            .color(theme::TEXT_DIM.egui()),
                    );
                    ui.label(
                        egui::RichText::new(from)
                            .font(theme::mono(12.0))
                            .strong()
                            .color(from_color.egui()),
                    );
                    ui.label(
                        egui::RichText::new(text)
                            .font(theme::mono(12.0))
                            .color(color.egui()),
                    );
                });
            };
            for tip in &b.objective_tips {
                row(
                    ui,
                    s("radio.briefing"),
                    s("radio.informant"),
                    theme::UNKNOWN,
                    format!(
                        "{} ({}) {}",
                        tm(
                            key,
                            "mission.tip",
                            &[("id", tip.id.clone()), ("building", tip.building.clone())]
                        ),
                        reliability_text(tip.reliability),
                        t("report.seen_at", &[("time", clock(tip.observed))])
                    ),
                    theme::UNKNOWN,
                );
            }
            for c in &b.intel {
                row(
                    ui,
                    s("radio.briefing"),
                    s("radio.informant"),
                    theme::UNKNOWN,
                    format!(
                        "{} {}",
                        intel_text(c),
                        t("report.seen_at", &[("time", clock(c.observed))])
                    ),
                    theme::UNKNOWN,
                );
            }
            for entry in entries {
                match entry {
                    RadioEntry::Order { tick, command, .. } => row(
                        ui,
                        clock_tenths(*tick),
                        s("radio.control"),
                        theme::TEXT,
                        order_text(command),
                        theme::TEXT,
                    ),
                    RadioEntry::Withdrawn { tick, call } => {
                        let was = entries.iter().find_map(|e| match e {
                            RadioEntry::Order {
                                call: c, command, ..
                            } if c == call => Some(order_text(command)),
                            _ => None,
                        });
                        row(
                            ui,
                            clock_tenths(*tick),
                            s("radio.control"),
                            theme::TEXT_DIM,
                            format!("✕ {} {}", was.unwrap_or_default(), s("order.withdraw")),
                            theme::TEXT_DIM,
                        );
                    }
                    RadioEntry::Report(report) => {
                        let mut text = heard_text(report, key);
                        if report.received != report.tick {
                            text.push_str(&format!(
                                " ({})",
                                t("report.seen_at", &[("time", clock_tenths(report.tick))])
                            ));
                        }
                        let color = if is_alert(&report.kind) {
                            theme::UNKNOWN
                        } else if !report.gaps.is_empty() {
                            theme::TEXT_DIM
                        } else {
                            theme::TEXT
                        };
                        row(
                            ui,
                            clock_tenths(report.received),
                            report.from.clone(),
                            theme::OWN,
                            text,
                            color,
                        );
                    }
                }
            }
            if entries.is_empty() {
                ui.label(egui::RichText::new(s("radio.empty")).color(theme::TEXT_DIM.egui()));
            }
        });
}

/// Places the player knows: their own waypoints, buildings and the pickup point.
fn places(picture: &PlayerPicture) -> Vec<Waypoint> {
    let mut out: Vec<Waypoint> = Vec::new();
    let mut add = |w: &Waypoint| {
        if !out.iter().any(|o| o.name == w.name) {
            out.push(w.clone());
        }
    };
    for u in picture.units() {
        for w in u.ordered_route.iter().chain(&u.fallback) {
            add(w);
        }
    }
    let b = picture.briefing();
    for w in &b.buildings {
        add(w);
    }
    if let Some(e) = &b.exfil {
        add(&Waypoint {
            name: e.name.clone(),
            pos: e.centre,
        });
    }
    out
}

fn order_bar(
    ui: &mut egui::Ui,
    picture: &PlayerPicture,
    state: &mut MissionUi,
    acts: &mut Vec<Act>,
    now: f64,
) {
    let b = picture.briefing();
    let unit = state
        .selected
        .as_deref()
        .and_then(|c| picture.unit(c))
        .filter(|u| u.kind != UnitKind::Post);
    let kinds: Vec<OrderKind> = match unit.map(|u| u.kind) {
        Some(UnitKind::Squad) if b.subdue.is_some() => vec![
            OrderKind::Halt,
            OrderKind::Resume,
            OrderKind::Advance,
            OrderKind::Secure,
            OrderKind::Subdue,
            OrderKind::Report,
        ],
        Some(UnitKind::Squad) => vec![
            OrderKind::Halt,
            OrderKind::Resume,
            OrderKind::Advance,
            OrderKind::Secure,
            OrderKind::Report,
        ],
        _ => vec![
            OrderKind::Halt,
            OrderKind::Resume,
            OrderKind::Advance,
            OrderKind::Report,
        ],
    };
    if !kinds.contains(&state.kind) {
        state.kind = OrderKind::Advance;
    }
    let targets: Vec<&ContactEntry> = picture
        .contacts()
        .iter()
        .filter(|c| matches!(c.source, Source::Unit { .. }) && c.detained.is_none())
        .collect();
    if let Some(n) = state.target
        && !targets.iter().any(|c| c.id == format!("C{n}"))
    {
        state.target = None;
    }
    let places = places(picture);
    let route: Option<Vec<Waypoint>> = match &state.place {
        Some(Place::Map) if !state.map_points.is_empty() => Some(
            state
                .map_points
                .iter()
                .enumerate()
                .map(|(i, pos)| Waypoint {
                    name: t(
                        "cmd.point",
                        &[("n", (state.point_number as usize + 1 + i).to_string())],
                    ),
                    pos: *pos,
                })
                .collect(),
        ),
        Some(Place::Known(name)) => places
            .iter()
            .find(|p| &p.name == name)
            .map(|w| vec![w.clone()]),
        _ => None,
    };
    let action = match state.kind {
        OrderKind::Halt => Some(Action::Halt),
        OrderKind::Resume => Some(Action::Resume),
        OrderKind::Advance => route.clone().map(Action::SetRoute),
        OrderKind::Secure => state.building.clone().map(Action::Secure),
        OrderKind::Subdue => state.target.map(Action::Subdue),
        OrderKind::Report => Some(Action::Report),
    };
    let command = unit.zip(action).map(|(u, action)| Command::Order {
        to: u.callsign.clone(),
        action,
        on: state.when,
    });

    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        heading(ui, &s("cmd.title"));
        ui.label(egui::RichText::new(s("cmd.recipient")).color(theme::TEXT_DIM.egui()));
        ui.label(
            egui::RichText::new(unit.map_or("–".to_owned(), |u| u.callsign.clone()))
                .strong()
                .color(theme::OWN.egui()),
        );
        ui.separator();
        ui.label(egui::RichText::new(s("cmd.action")).color(theme::TEXT_DIM.egui()));
        for k in &kinds {
            if toggle(ui, state.kind == *k, s(k.key())).clicked() {
                state.kind = *k;
            }
        }
        ui.separator();
        match state.kind {
            OrderKind::Advance => {
                ui.label(egui::RichText::new(s("cmd.place")).color(theme::TEXT_DIM.egui()));
                let selected = match (&state.place, &route) {
                    (Some(Place::Map), Some(r)) => {
                        let names: Vec<&str> = r.iter().map(|w| w.name.as_str()).collect();
                        t("cmd.map_route", &[("points", names.join(", "))])
                    }
                    (Some(Place::Known(n)), _) => n.clone(),
                    _ => s("cmd.pick_place"),
                };
                egui::ComboBox::from_id_salt("place")
                    .width(240.0)
                    .truncate()
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        for p in &places {
                            let on = state.place == Some(Place::Known(p.name.clone()));
                            if ui.selectable_label(on, &p.name).clicked() {
                                state.place = Some(Place::Known(p.name.clone()));
                                state.map_points.clear();
                            }
                        }
                    });
            }
            OrderKind::Secure => {
                egui::ComboBox::from_id_salt("building")
                    .selected_text(state.building.clone().unwrap_or_else(|| "–".into()))
                    .show_ui(ui, |ui| {
                        for w in &b.buildings {
                            if ui
                                .selectable_label(state.building.as_ref() == Some(&w.name), &w.name)
                                .clicked()
                            {
                                state.building = Some(w.name.clone());
                            }
                        }
                    });
            }
            OrderKind::Subdue => {
                ui.label(egui::RichText::new(s("cmd.contact")).color(theme::TEXT_DIM.egui()));
                if targets.is_empty() {
                    ui.label(
                        egui::RichText::new(s("cmd.no_contacts")).color(theme::TEXT_DIM.egui()),
                    );
                } else {
                    egui::ComboBox::from_id_salt("target")
                        .selected_text(
                            state
                                .target
                                .map_or(s("cmd.pick_contact"), |n| format!("C{n}")),
                        )
                        .show_ui(ui, |ui| {
                            for c in &targets {
                                let n: u32 = c.id.trim_start_matches('C').parse().unwrap_or(0);
                                if ui
                                    .selectable_label(state.target == Some(n), &c.id)
                                    .clicked()
                                {
                                    state.target = Some(n);
                                }
                            }
                        });
                }
                if let Some(sub) = b.subdue {
                    let range = (sub.range / 1000).to_string();
                    let text = match (
                        unit,
                        state.target.and_then(|n| {
                            picture.contacts().iter().find(|c| c.id == format!("C{n}"))
                        }),
                    ) {
                        (Some(u), Some(c)) => {
                            let d = map::metres(c.pos).distance(map::metres(u.estimate.pos));
                            t(
                                "cmd.subdue_distance",
                                &[
                                    ("id", c.id.clone()),
                                    ("d", format!("{d:.0}")),
                                    ("range", range),
                                ],
                            )
                        }
                        _ => t("cmd.subdue_range", &[("range", range)]),
                    };
                    ui.label(
                        egui::RichText::new(text)
                            .small()
                            .color(theme::TEXT_DIM.egui()),
                    );
                }
            }
            _ => {}
        }
        ui.separator();
        ui.label(egui::RichText::new(s("cmd.when")).color(theme::TEXT_DIM.egui()));
        egui::ComboBox::from_id_salt("when")
            .selected_text(state.when.map_or(s("cmd.now"), word_text))
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(state.when.is_none(), s("cmd.now"))
                    .clicked()
                {
                    state.when = None;
                }
                for word in [
                    Codeword::Anchor,
                    Codeword::Lantern,
                    Codeword::Granite,
                    Codeword::Heron,
                ] {
                    if ui
                        .selectable_label(state.when == Some(word), word_text(word))
                        .clicked()
                    {
                        state.when = Some(word);
                    }
                }
            });
        let send = ui.add_enabled(
            command.is_some(),
            egui::Button::new(egui::RichText::new(s("cmd.send")).strong()),
        );
        if send.clicked()
            && let Some(command) = command
        {
            acts.push(Act::Issue(command));
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(s("cmd.words")).color(theme::TEXT_DIM.egui()));
        for word in [
            Codeword::Anchor,
            Codeword::Lantern,
            Codeword::Granite,
            Codeword::Heron,
        ] {
            if ui.button(word_text(word)).clicked() {
                acts.push(Act::Issue(Command::Codeword { word }));
            }
        }
        let armed = state.abort_armed.is_some();
        let label = if armed {
            s("cmd.abort_confirm")
        } else {
            word_text(Codeword::Abort)
        };
        let abort = egui::Button::new(egui::RichText::new(label).color(theme::ENEMY.egui()));
        if ui.add(abort).clicked() {
            if armed {
                state.abort_armed = None;
                acts.push(Act::Issue(Command::Codeword {
                    word: Codeword::Abort,
                }));
            } else {
                state.abort_armed = Some(now);
            }
        }
        let outbox = &picture.channel().outbox;
        if !outbox.is_empty() {
            ui.separator();
            ui.label(egui::RichText::new(s("cmd.outbox")).color(theme::TEXT_DIM.egui()));
            for call in outbox {
                let text = picture.radio_log().iter().find_map(|e| match e {
                    RadioEntry::Order {
                        call: c, command, ..
                    } if c == call => Some(order_text(command)),
                    _ => None,
                });
                ui.label(egui::RichText::new(text.unwrap_or_else(|| format!("#{call}"))).small());
                if ui.small_button(s("cmd.withdraw")).clicked() {
                    acts.push(Act::Issue(Command::Withdraw { call: *call }));
                }
            }
        }
    });
    ui.add_space(4.0);
}

// --- Debrief (short; the full one comes with N2) ------------------------------

fn debrief(
    root: &mut egui::Ui,
    session: &Session,
    state: &mut MissionUi,
    map_state: &mut MapState,
    scene: &mut MapScene,
    acts: &mut Vec<Act>,
) {
    let Some(d) = session.debrief() else {
        return;
    };
    let picture = session.picture();
    let b = match picture {
        Some(p) => p.briefing(),
        None => return,
    };
    let key = mission_key(b);
    egui::Panel::left("debrief")
        .default_size(420.0)
        .show(root, |ui| {
            ui.add_space(12.0);
            heading(ui, &s("debrief.title"));
            let outcome = match d.outcome {
                Outcome::Failed { reason } => {
                    tm(key, &format!("outcome.failed.{}", name(&reason)), &[])
                }
                other => tm(key, &format!("outcome.{}", name(&other)), &[]),
            };
            let color = match d.outcome {
                Outcome::Success => theme::CIVILIAN,
                Outcome::Aborted => theme::UNKNOWN,
                Outcome::Failed { .. } => theme::ENEMY,
            };
            ui.label(egui::RichText::new(outcome).heading().color(color.egui()));
            ui.label(
                egui::RichText::new(s(&format!("verdict.{}", name(&d.verdict))))
                    .font(theme::mono(18.0)),
            );
            ui.add_space(16.0);
            let training_like = session.id() != game::OPERATION;
            if training_like {
                if ui.button(s("nav.restart_same")).clicked() {
                    acts.push(Act::Restart(true));
                }
                if ui.button(s("nav.restart_new")).clicked() {
                    acts.push(Act::Restart(false));
                }
            }
            if ui.button(s("nav.main_menu")).clicked() {
                acts.push(Act::Leave);
            }
            ui.add_space(12.0);
            ui.label(
                egui::RichText::new(s("menu.native_debrief_later"))
                    .small()
                    .color(theme::TEXT_DIM.egui()),
            );
            ui.separator();
            radio_log(ui, b, picture.map_or(&[], |p| p.radio_log()));
        });
    if let Some(p) = picture {
        scene.build(&SceneInput {
            briefing: b,
            plan: None,
            picture: Some(p),
            time: session.time().0 as i64,
            selected: state.selected.as_deref(),
            map_points: &[],
            aim: None,
            mission_key: key,
            shown: Some(&state.shown),
        });
    }
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(root, |ui| map_area(ui, map_state, scene, state, false));
}

// --- Overlays ---------------------------------------------------------------

fn tutorial_card(
    ctx: &egui::Context,
    session: &Session,
    state: &mut MissionUi,
    acts: &mut Vec<Act>,
) {
    let Some(tutorial) = session.tutorial() else {
        return;
    };
    let Some(step) = &tutorial.step else {
        return;
    };
    let talking = step.until == sim::Trigger::Continue;
    egui::Window::new("tutorial")
        .title_bar(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -150.0))
        .default_width(520.0)
        .frame(
            egui::Frame::window(&ctx.global_style())
                .fill(theme::SURFACE.egui())
                .stroke(egui::Stroke::new(1.0, theme::UNKNOWN.egui())),
        )
        .show(ctx, |ui| {
            ui.set_width(520.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(s("tutorial.speaker"))
                        .font(theme::mono(12.0))
                        .color(theme::UNKNOWN.egui()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(t(
                            "tutorial.progress",
                            &[
                                ("chapter", step.chapter.to_string()),
                                ("chapters", tutorial.chapters.to_string()),
                                ("n", (tutorial.index + 1).to_string()),
                                ("total", tutorial.total.to_string()),
                            ],
                        ))
                        .font(theme::mono(12.0))
                        .color(theme::TEXT_DIM.egui()),
                    );
                });
            });
            ui.label(s(&format!("tutorial.{}.{}", tutorial.key, step.text)));
            if tutorial.holds {
                ui.label(
                    egui::RichText::new(s("tutorial.holds"))
                        .small()
                        .color(theme::TEXT_DIM.egui()),
                );
            }
            ui.horizontal(|ui| {
                if talking {
                    if ui.button(s("tutorial.continue")).clicked() {
                        acts.push(Act::TutorialContinue);
                    }
                } else {
                    ui.label(
                        egui::RichText::new(s("tutorial.your_move"))
                            .font(theme::mono(12.0))
                            .color(theme::UNKNOWN.egui()),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if state.confirm_skip {
                        if ui.button(s("tutorial.skip_cancel")).clicked() {
                            state.confirm_skip = false;
                        }
                        if ui.button(s("tutorial.skip_confirm")).clicked() {
                            state.confirm_skip = false;
                            acts.push(Act::TutorialSkip);
                        }
                    } else if ui.button(s("tutorial.skip")).clicked() {
                        state.confirm_skip = true;
                    }
                });
            });
        });
}

fn pause_menu(ctx: &egui::Context, session: &Session, state: &mut MissionUi, acts: &mut Vec<Act>) {
    let running = session.phase() == Phase::Running;
    egui::Modal::new("pause".into()).show(ctx, |ui| {
        ui.set_width(360.0);
        ui.label(egui::RichText::new(s("pause.title")).heading());
        ui.add_space(8.0);
        if ui.button(s("pause.resume")).clicked() {
            state.menu_open = false;
            if running {
                acts.push(Act::Pause(false));
            }
        }
        if running {
            if ui
                .button(egui::RichText::new(s("pause.abort")).color(theme::ENEMY.egui()))
                .clicked()
            {
                state.menu_open = false;
                acts.push(Act::Issue(Command::Codeword {
                    word: Codeword::Abort,
                }));
                acts.push(Act::Pause(false));
            }
            ui.label(
                egui::RichText::new(s("pause.abort_note"))
                    .small()
                    .color(theme::TEXT_DIM.egui()),
            );
        }
        if session.id() != game::OPERATION && ui.button(s("pause.restart")).clicked() {
            acts.push(Act::Restart(true));
        }
        if state.confirm_leave {
            let question = if session.id() == game::OPERATION {
                s("pause.leave_operation")
            } else {
                s("pause.leave_question")
            };
            ui.label(question);
            ui.horizontal(|ui| {
                if ui.button(s("pause.leave_yes")).clicked() {
                    state.menu_open = false;
                    acts.push(Act::Leave);
                }
                if ui.button(s("pause.leave_no")).clicked() {
                    state.confirm_leave = false;
                }
            });
        } else if ui.button(s("pause.leave")).clicked() {
            state.confirm_leave = true;
        }
    });
}

/// Details of a contact, at the map's top left. Returns `false` when closed.
fn contact_info(ctx: &egui::Context, rect: egui::Rect, c: &ContactEntry, time: i64) -> bool {
    let mut open = true;
    egui::Area::new("contact_info".into())
        .fixed_pos(rect.left_top() + egui::vec2(12.0, 12.0))
        .show(ctx, |ui| {
            egui::Frame::window(&ctx.global_style()).show(ui, |ui| {
                ui.set_width(280.0);
                heading(ui, &t("contact.title", &[("id", c.id.clone())]));
                egui::Grid::new("contact_grid")
                    .num_columns(2)
                    .show(ui, |ui| {
                        let row = |ui: &mut egui::Ui, k: &str, v: String| {
                            ui.label(egui::RichText::new(s(k)).color(theme::TEXT_DIM.egui()));
                            ui.label(egui::RichText::new(v).font(theme::mono(12.0)));
                            ui.end_row();
                        };
                        row(ui, "contact.source", source_text(c));
                        row(ui, "contact.strength", strength_text(c.strength));
                        row(ui, "contact.reliability", reliability_text(c.reliability));
                        row(ui, "contact.position", grid_ref(c.pos));
                        row(
                            ui,
                            "contact.seen",
                            t(
                                "contact.seen_value",
                                &[("time", clock(c.observed)), ("age", age(time - c.observed))],
                            ),
                        );
                        row(ui, "contact.received", clock(c.received.0 as i64));
                    });
                for (key, at) in [
                    ("contact.lost", c.lost),
                    ("contact.detained", c.detained),
                    ("contact.broken", c.broken),
                    ("contact.destroyed", c.destroyed),
                ] {
                    if let Some(at) = at {
                        ui.label(
                            egui::RichText::new(t(key, &[("time", clock(at.0 as i64))]))
                                .small()
                                .color(theme::UNKNOWN.egui()),
                        );
                    }
                }
                if ui.button(s("contact.close")).clicked() {
                    open = false;
                }
            });
        });
    open
}

fn building_info(
    ctx: &egui::Context,
    rect: egui::Rect,
    session: &Session,
    view: Option<&View>,
    name: &str,
) -> bool {
    let report = session
        .picture()
        .and_then(|p| p.buildings().iter().find(|b| b.name == name))
        .and_then(|b| b.report.clone());
    let briefing = session
        .picture()
        .map(|p| p.briefing())
        .or(view.map(|v| &v.briefing));
    let mut open = true;
    egui::Area::new("building_info".into())
        .fixed_pos(rect.left_top() + egui::vec2(12.0, 12.0))
        .show(ctx, |ui| {
            egui::Frame::window(&ctx.global_style()).show(ui, |ui| {
                ui.set_width(280.0);
                heading(ui, &t("building.title", &[("name", name.to_owned())]));
                match &report {
                    Some(r) => {
                        ui.label(building_text(r.persons, r.armed));
                        ui.label(
                            egui::RichText::new(format!(
                                "{} · {}",
                                reliability_text(r.reliability),
                                t("report.seen_at", &[("time", clock(r.observed.0 as i64))])
                            ))
                            .small()
                            .color(theme::TEXT_DIM.egui()),
                        );
                    }
                    None => {
                        ui.label(
                            egui::RichText::new(s("building.no_report"))
                                .color(theme::TEXT_DIM.egui()),
                        );
                    }
                }
                if let Some(b) = briefing {
                    for tip in b.objective_tips.iter().filter(|t| t.building == name) {
                        ui.label(
                            egui::RichText::new(tm(
                                mission_key(b),
                                "mission.tip",
                                &[("id", tip.id.clone()), ("building", tip.building.clone())],
                            ))
                            .small()
                            .color(theme::UNKNOWN.egui()),
                        );
                    }
                }
                if ui.button(s("contact.close")).clicked() {
                    open = false;
                }
            });
        });
    open
}
