//! The tactical map. What to show is worked out once per frame into a
//! `MapScene` (plain shapes in metres). Bevy draws the shapes (lines and
//! symbols as gizmos, filled areas as meshes), egui adds the labels and takes
//! the clicks. Only what the player knows goes in (rule 1).

use bevy::camera::Viewport;
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{PrimaryEguiContext, egui};
use sim::{
    Briefing, ContactEntry, Plan, PlayerPicture, Pos, Reliability, ReportedStatus, Source, UnitKind,
};

use crate::text::{age, building_text, fade, t, tm};
use crate::theme::{self, Rgb};

pub fn plugin(app: &mut App) {
    app.init_resource::<MapState>()
        .init_resource::<MapScene>()
        .init_gizmo_group::<Dashed>()
        .add_systems(Startup, setup)
        .add_systems(Update, (sync_camera, draw_shapes, sync_discs).chain());
}

/// Gizmos drawn as dashes: planned routes, fallback routes, phase lines.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct Dashed;

/// Nothing is drawn on this layer: cameras that must not show the map use it.
const EMPTY_LAYER: usize = 31;

fn setup(mut commands: Commands, mut store: ResMut<GizmoConfigStore>) {
    // Three cameras: one clears the window, one draws the map into its part
    // of the window, one draws egui on top of everything.
    commands.spawn((
        Camera2d,
        Camera {
            order: -1,
            ..default()
        },
        RenderLayers::layer(EMPTY_LAYER),
    ));
    commands.spawn((
        Camera2d,
        Camera {
            order: 0,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        MapCamera,
    ));
    commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        RenderLayers::layer(EMPTY_LAYER),
        PrimaryEguiContext,
    ));
    let (config, _) = store.config_mut::<DefaultGizmoConfigGroup>();
    config.line.width = 1.5;
    let (config, _) = store.config_mut::<Dashed>();
    config.line.width = 1.5;
    config.line.style = GizmoLineStyle::Dashed {
        gap_scale: 3.0,
        line_scale: 4.0,
    };
}

#[derive(Component)]
struct MapCamera;

// --- Scene ----------------------------------------------------------------

/// A point on the map in metres, north up.
pub fn metres(p: Pos) -> Vec2 {
    Vec2::new(p.x as f32 / 1000.0, p.y as f32 / 1000.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    /// Own squad: a box.
    Squad,
    /// Drone or enemy contact: a diamond.
    Diamond,
    /// Observation post: a triangle.
    Triangle,
    /// Building: a wide box.
    Building,
    /// Point marked for an order: a cross.
    Cross,
    /// Waypoint: a small ring.
    Dot,
    /// Unclear contact: a ring.
    Ring,
}

pub struct Symbol {
    pub at: Vec2,
    pub glyph: Glyph,
    /// Half size in screen pixels: symbols keep their size when zooming.
    pub size: f32,
    pub color: Color,
}

pub struct Line {
    pub points: Vec<Vec2>,
    pub color: Color,
    pub dashed: bool,
}

/// A circle in map metres: outline (`fill: None`) or outline plus fill.
pub struct MapCircle {
    pub centre: Vec2,
    pub radius: f32,
    pub color: Color,
    pub fill: Option<Color>,
    pub dashed: bool,
}

pub struct Label {
    pub at: Vec2,
    /// Offset in screen pixels, right and down.
    pub offset: egui::Vec2,
    pub text: String,
    pub color: egui::Color32,
    pub size: f32,
    pub align: egui::Align2,
}

/// Something on the map the player can click for details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Contact(String),
    Building(String),
}

#[derive(Resource, Default)]
pub struct MapScene {
    pub circles: Vec<MapCircle>,
    pub lines: Vec<Line>,
    pub symbols: Vec<Symbol>,
    pub labels: Vec<Label>,
    pub targets: Vec<(Vec2, Target)>,
    /// The part of the map to show when it opens, in metres.
    pub extent: Option<Rect>,
}

impl MapScene {
    pub fn clear(&mut self) {
        *self = MapScene::default();
    }

    fn label(&mut self, at: Vec2, dx: f32, dy: f32, text: String, color: Rgb, size: f32) {
        self.labels.push(Label {
            at,
            offset: egui::vec2(dx, dy),
            text,
            color: color.egui(),
            size,
            align: egui::Align2::LEFT_CENTER,
        });
    }
}

/// What the map needs to know about the mission screen.
pub struct SceneInput<'a> {
    pub briefing: &'a Briefing,
    /// Before the start: the plan draft. Its routes are drawn.
    pub plan: Option<&'a Plan>,
    pub picture: Option<&'a PlayerPicture>,
    pub time: i64,
    pub selected: Option<&'a str>,
    pub map_points: &'a [Pos],
    /// A takedown being ordered: squad and (once picked) contact.
    pub aim: Option<(&'a str, Option<String>)>,
    pub mission_key: Option<&'a str>,
    /// Where units are drawn, smoothed (see `mission::glide`). Missing: at the estimate.
    pub shown: Option<&'a std::collections::HashMap<String, Vec2>>,
}

impl MapScene {
    /// Works out everything the map shows. Display only (rule 3).
    pub fn build(&mut self, input: &SceneInput<'_>) {
        self.clear();
        let b = input.briefing;
        let key = input.mission_key;
        let mut extent = Rect::EMPTY;
        let mut grow = |p: Vec2, r: f32| {
            extent = extent.union(Rect::from_center_half_size(p, Vec2::splat(r.max(1.0))));
        };

        for z in &b.no_go_zones {
            let c = metres(z.centre);
            let r = z.radius as f32 / 1000.0;
            grow(c, r);
            self.circles.push(MapCircle {
                centre: c,
                radius: r,
                color: theme::ENEMY.bevy_alpha(0.6),
                fill: Some(theme::ENEMY.bevy_alpha(0.08)),
                dashed: true,
            });
            self.labels.push(Label {
                at: c,
                offset: egui::Vec2::ZERO,
                text: z.name.clone(),
                color: theme::ENEMY.egui_alpha(0.8),
                size: 12.0,
                align: egui::Align2::CENTER_CENTER,
            });
        }
        for z in &b.dead_zones {
            let c = metres(z.centre);
            let r = z.radius as f32 / 1000.0;
            grow(c, r);
            self.circles.push(MapCircle {
                centre: c,
                radius: r,
                color: theme::TEXT_DIM.bevy_alpha(0.5),
                fill: Some(theme::TEXT_DIM.bevy_alpha(0.06)),
                dashed: true,
            });
            self.labels.push(Label {
                at: c,
                offset: egui::Vec2::ZERO,
                text: t("map.dead_zone", &[("name", z.name.clone())]),
                color: theme::TEXT_DIM.egui(),
                size: 11.0,
                align: egui::Align2::CENTER_CENTER,
            });
        }
        for l in &b.phase_lines {
            let (from, to) = (metres(l.from), metres(l.to));
            grow(from, 0.0);
            grow(to, 0.0);
            self.lines.push(Line {
                points: vec![from, to],
                color: theme::UNKNOWN.bevy_alpha(0.7),
                dashed: true,
            });
            self.label(
                from,
                8.0,
                -10.0,
                t("map.phase_line", &[("name", l.name.clone())]),
                theme::UNKNOWN,
                12.0,
            );
        }
        if let Some(battle) = &b.battle {
            let s = &battle.sector;
            let c = metres(s.centre);
            let r = s.radius as f32 / 1000.0;
            grow(c, r + battle.fire_range as f32 / 1000.0);
            let color = match battle.goal {
                sim::BattleGoal::Take => theme::ENEMY,
                sim::BattleGoal::Hold => theme::OWN,
            };
            self.circles.push(MapCircle {
                centre: c,
                radius: r,
                color: color.bevy_alpha(0.8),
                fill: Some(color.bevy_alpha(0.07)),
                dashed: false,
            });
            self.labels.push(Label {
                at: c + Vec2::new(0.0, r),
                offset: egui::vec2(0.0, -10.0),
                text: t("map.sector", &[("name", s.name.clone())]),
                color: color.egui(),
                size: 13.0,
                align: egui::Align2::CENTER_BOTTOM,
            });
        }
        if let Some(e) = &b.exfil {
            let c = metres(e.centre);
            let r = e.radius as f32 / 1000.0;
            grow(c, r);
            self.circles.push(MapCircle {
                centre: c,
                radius: r,
                color: theme::CIVILIAN.bevy_alpha(0.8),
                fill: Some(theme::CIVILIAN.bevy_alpha(0.08)),
                dashed: false,
            });
            self.labels.push(Label {
                at: c + Vec2::new(r, 0.0),
                offset: egui::vec2(6.0, 0.0),
                text: e.name.clone(),
                color: theme::CIVILIAN.egui(),
                size: 12.0,
                align: egui::Align2::LEFT_CENTER,
            });
        }

        // Buildings with what was reported about them.
        let labelled: Vec<&str> = b
            .buildings
            .iter()
            .map(|w| w.name.as_str())
            .chain(b.exfil.as_ref().map(|e| e.name.as_str()))
            .collect();
        let buildings: Vec<(String, Pos, Option<String>)> = match input.picture {
            Some(p) => p
                .buildings()
                .iter()
                .map(|e| {
                    let info = e.report.as_ref().map(|r| building_text(r.persons, r.armed));
                    (e.name.clone(), e.pos, info)
                })
                .collect(),
            None => b
                .buildings
                .iter()
                .map(|w| (w.name.clone(), w.pos, None))
                .collect(),
        };
        for (name, pos, info) in buildings {
            let at = metres(pos);
            grow(at, 0.0);
            self.symbols.push(Symbol {
                at,
                glyph: Glyph::Building,
                size: 9.0,
                color: theme::TEXT.bevy_alpha(0.8),
            });
            self.label(at, 16.0, -6.0, name.clone(), theme::TEXT, 13.0);
            if let Some(info) = info {
                self.label(at, 16.0, 9.0, info, theme::TEXT_DIM, 11.0);
            }
            for (k, tip) in b
                .objective_tips
                .iter()
                .filter(|t| t.building == name)
                .enumerate()
            {
                self.labels.push(Label {
                    at,
                    offset: egui::vec2(-14.0, -14.0 - 13.0 * k as f32),
                    text: tm(key, "map.tip", &[("id", tip.id.clone())]),
                    color: theme::UNKNOWN.egui(),
                    size: 11.0,
                    align: egui::Align2::LEFT_BOTTOM,
                });
            }
            self.targets.push((at, Target::Building(name)));
        }

        // Routes: planned (before the start) or ordered (during the mission).
        let squads: Vec<_> = b
            .units
            .iter()
            .filter(|u| u.kind == UnitKind::Squad)
            .collect();
        if let (Some(plan), None) = (input.plan, input.picture) {
            for (unit, squad) in squads.iter().zip(&plan.squads) {
                let on = input.selected == Some(unit.callsign.as_str());
                let color = theme::OWN.bevy_alpha(if on { 1.0 } else { 0.6 });
                let mut route = vec![metres(unit.start)];
                route.extend(squad.route.iter().map(|w| metres(w.pos)));
                for w in &squad.route {
                    grow(metres(w.pos), 0.0);
                    self.waypoint(metres(w.pos), &w.name, &labelled, false);
                }
                let end = *route.last().unwrap_or(&metres(unit.start));
                self.lines.push(Line {
                    points: route,
                    color,
                    dashed: false,
                });
                let mut fallback = vec![end];
                if squad.fallback.is_empty() {
                    fallback.extend(b.exfil.as_ref().map(|e| metres(e.centre)));
                } else {
                    fallback.extend(squad.fallback.iter().map(|w| metres(w.pos)));
                }
                self.lines.push(Line {
                    points: fallback,
                    color: theme::CIVILIAN.bevy_alpha(0.5),
                    dashed: true,
                });
            }
        }

        // Units where Control believes they are.
        for (i, unit) in b.units.iter().enumerate() {
            grow(metres(unit.start), 0.0);
            let seen = input.picture.and_then(|p| p.unit(&unit.callsign));
            let (pos, radius) = match seen {
                Some(u) => (
                    input
                        .shown
                        .and_then(|m| m.get(&unit.callsign))
                        .copied()
                        .unwrap_or_else(|| metres(u.estimate.pos)),
                    u.estimate.radius as f32 / 1000.0,
                ),
                None => (metres(unit.start), 0.0),
            };
            let on = input.selected == Some(unit.callsign.as_str());
            if let Some(u) = seen.filter(|u| u.kind != UnitKind::Post) {
                let mut route = vec![pos];
                route.extend(u.remaining_route.iter().map(|w| metres(w.pos)));
                self.lines.push(Line {
                    points: route,
                    color: theme::OWN.bevy_alpha(if on { 1.0 } else { 0.55 }),
                    dashed: false,
                });
                for w in &u.ordered_route {
                    grow(metres(w.pos), 0.0);
                    let reached = u.reached.contains(&w.name);
                    self.waypoint(metres(w.pos), &w.name, &labelled, reached);
                }
            }
            if radius > 0.0 {
                self.circles.push(MapCircle {
                    centre: pos,
                    radius,
                    color: theme::OWN.bevy_alpha(0.35),
                    fill: Some(theme::OWN.bevy_alpha(0.06)),
                    dashed: true,
                });
            }
            let grounded = seen.is_some_and(|u| u.status == ReportedStatus::Grounded);
            let fixed = seen.is_some_and(|u| u.last_position.is_some());
            let color = if input.picture.is_some() && !fixed && unit.kind != UnitKind::Post {
                theme::OWN.bevy_alpha(0.5)
            } else if seen.is_some_and(|u| u.compromised) {
                theme::UNKNOWN.bevy()
            } else {
                theme::OWN.bevy_alpha(if grounded { 0.5 } else { 1.0 })
            };
            self.symbols.push(Symbol {
                at: pos,
                glyph: match unit.kind {
                    UnitKind::Squad => Glyph::Squad,
                    UnitKind::Drone => Glyph::Diamond,
                    UnitKind::Post => Glyph::Triangle,
                },
                size: if on { 9.0 } else { 7.0 },
                color,
            });
            let text = match seen {
                None => unit.callsign.clone(),
                Some(u) if u.kind == UnitKind::Post => unit.callsign.clone(),
                Some(u) => match u.last_position {
                    Some(fix) => t(
                        "map.fix_age",
                        &[
                            ("callsign", unit.callsign.clone()),
                            ("age", age(input.time - fix.tick.0 as i64)),
                        ],
                    ),
                    None => t("map.unknown", &[("callsign", unit.callsign.clone())]),
                },
            };
            let text = if input.picture.is_some() {
                format!("{} {text}", i + 1)
            } else {
                text
            };
            self.label(
                pos,
                14.0,
                0.0,
                text,
                if on { theme::TEXT } else { theme::OWN },
                13.0,
            );
        }

        // Enemy contacts: intel and sightings, never merged.
        let contacts: &[ContactEntry] = match input.picture {
            Some(p) => p.contacts(),
            None => &b.intel,
        };
        for c in contacts {
            let at = metres(c.pos);
            if c.source == Source::Informant {
                grow(at, 0.0);
            }
            let alpha = fade(input.time - c.observed);
            let out = c.detained.is_some() || c.broken.is_some() || c.destroyed.is_some();
            let base = if out { theme::TEXT_DIM } else { theme::ENEMY };
            let color = if c.lost.is_some() {
                base.bevy_alpha(alpha * 0.6)
            } else {
                base.bevy_alpha(alpha)
            };
            if c.uncertainty > 0 {
                self.circles.push(MapCircle {
                    centre: at,
                    radius: c.uncertainty as f32 / 1000.0,
                    color: base.bevy_alpha(alpha * 0.4),
                    fill: Some(base.bevy_alpha(alpha * 0.06)),
                    dashed: c.reliability == Reliability::Unclear,
                });
            }
            self.symbols.push(Symbol {
                at,
                glyph: if c.reliability == Reliability::Unclear {
                    Glyph::Ring
                } else {
                    Glyph::Diamond
                },
                size: 8.0,
                color,
            });
            let id = c.id.clone();
            let text = if c.destroyed.is_some() {
                t("map.destroyed", &[("id", id)])
            } else if c.broken.is_some() {
                t("map.broken", &[("id", id)])
            } else if c.detained.is_some() {
                t("map.detained", &[("id", id)])
            } else {
                t(
                    "map.contact_label",
                    &[("id", id), ("age", age(input.time - c.observed))],
                )
            };
            self.labels.push(Label {
                at,
                offset: egui::vec2(13.0, 0.0),
                text,
                color: base.egui_alpha(alpha),
                size: 12.0,
                align: egui::Align2::LEFT_CENTER,
            });
            self.targets.push((at, Target::Contact(c.id.clone())));
        }

        // Points marked for an order.
        for p in input.map_points {
            self.symbols.push(Symbol {
                at: metres(*p),
                glyph: Glyph::Cross,
                size: 7.0,
                color: theme::TEXT.bevy(),
            });
        }

        // Takedown range ring around the squad (M7).
        if let (Some((unit, contact)), Some(range)) = (&input.aim, b.subdue.map(|s| s.range)) {
            let from = input
                .picture
                .and_then(|p| p.unit(unit))
                .map(|u| metres(u.estimate.pos));
            if let Some(from) = from {
                let r = range as f32 / 1000.0;
                let target = contact
                    .as_ref()
                    .and_then(|id| contacts.iter().find(|c| &c.id == id))
                    .map(|c| metres(c.pos));
                let inside = target.is_some_and(|to| to.distance(from) <= r);
                let color = if inside {
                    theme::CIVILIAN
                } else {
                    theme::UNKNOWN
                };
                self.circles.push(MapCircle {
                    centre: from,
                    radius: r,
                    color: color.bevy_alpha(0.8),
                    fill: None,
                    dashed: true,
                });
                if let Some(to) = target {
                    self.lines.push(Line {
                        points: vec![from, to],
                        color: color.bevy(),
                        dashed: false,
                    });
                    self.labels.push(Label {
                        at: (from + to) / 2.0,
                        offset: egui::vec2(0.0, -10.0),
                        text: t(
                            "map.subdue_distance",
                            &[("d", format!("{:.0}", to.distance(from)))],
                        ),
                        color: color.egui(),
                        size: 12.0,
                        align: egui::Align2::CENTER_BOTTOM,
                    });
                }
            }
        }

        if extent.is_empty() {
            extent = Rect::from_center_half_size(Vec2::ZERO, Vec2::splat(50.0));
        }
        self.extent = Some(extent.inflate(30.0));
    }

    fn waypoint(&mut self, at: Vec2, name: &str, labelled: &[&str], reached: bool) {
        self.symbols.push(Symbol {
            at,
            glyph: Glyph::Dot,
            size: 4.0,
            color: theme::OWN.bevy_alpha(if reached { 0.35 } else { 0.9 }),
        });
        if !labelled.contains(&name) {
            self.label(at, 7.0, -9.0, name.to_owned(), theme::OWN, 12.0);
        }
    }
}

// --- View state -------------------------------------------------------------

/// Where the map looks, and the part of the window it has.
#[derive(Resource)]
pub struct MapState {
    /// Map point in the middle of the view, in metres.
    pub centre: Vec2,
    /// Metres per screen point (egui's logical pixel).
    pub scale: f32,
    /// The map's part of the window, in egui points. `None`: no map shown.
    pub rect: Option<egui::Rect>,
    /// Set when a new map opens: fit it to the view once the rect is known.
    pub fit: bool,
}

impl Default for MapState {
    fn default() -> Self {
        Self {
            centre: Vec2::ZERO,
            scale: 1.0,
            rect: None,
            fit: true,
        }
    }
}

impl MapState {
    pub fn to_screen(&self, rect: egui::Rect, p: Vec2) -> egui::Pos2 {
        let d = (p - self.centre) / self.scale;
        rect.center() + egui::vec2(d.x, -d.y)
    }

    pub fn to_map(&self, rect: egui::Rect, p: egui::Pos2) -> Vec2 {
        let d = p - rect.center();
        self.centre + Vec2::new(d.x, -d.y) * self.scale
    }

    fn fit_to(&mut self, rect: egui::Rect, extent: Rect) {
        self.centre = extent.center();
        let size = extent.size();
        self.scale = (size.x / rect.width())
            .max(size.y / rect.height())
            .max(0.01);
    }
}

/// What the player did on the map this frame.
pub enum MapInput {
    None,
    /// Clicked a contact or building.
    Picked(Target),
    /// Clicked an empty spot (with Shift: add to the route), in mm.
    Point(Pos, bool),
}

/// The map area inside an egui panel: takes the rest of the space, handles
/// pan (drag), zoom (wheel) and clicks, and draws the labels on top of what
/// Bevy draws below.
pub fn show(ui: &mut egui::Ui, state: &mut MapState, scene: &MapScene) -> MapInput {
    let rect = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
    state.rect = Some(rect);
    if state.fit
        && let Some(extent) = scene.extent
    {
        state.fit_to(rect, extent);
        state.fit = false;
    }
    if response.dragged() {
        let d = response.drag_delta();
        state.centre -= Vec2::new(d.x, -d.y) * state.scale;
    }
    if let Some(pointer) = response.hover_pos() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            let before = state.to_map(rect, pointer);
            state.scale = (state.scale * (-scroll * 0.002).exp()).clamp(0.02, 20.0);
            let after = state.to_map(rect, pointer);
            state.centre += before - after;
        }
    }
    if ui.input(|i| i.key_pressed(egui::Key::Home)) {
        state.fit = true;
    }

    let painter = ui.painter_at(rect);
    for label in &scene.labels {
        let at = state.to_screen(rect, label.at) + label.offset;
        if !rect.expand(200.0).contains(at) {
            continue;
        }
        painter.text(
            at,
            label.align,
            &label.text,
            theme::mono(label.size),
            label.color,
        );
    }

    if response.clicked()
        && let Some(p) = response.interact_pointer_pos()
    {
        let shift = ui.input(|i| i.modifiers.shift);
        let hit = scene
            .targets
            .iter()
            .map(|(at, target)| (state.to_screen(rect, *at).distance(p), target))
            .filter(|(d, _)| *d <= 12.0)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        return match hit {
            Some((_, target)) if !shift => MapInput::Picked(target.clone()),
            _ => {
                let m = state.to_map(rect, p);
                MapInput::Point(
                    Pos::from_metres(m.x.round() as i64, m.y.round() as i64),
                    shift,
                )
            }
        };
    }
    MapInput::None
}

// --- Bevy side --------------------------------------------------------------

/// Points the Bevy camera at the map's part of the window.
fn sync_camera(
    state: Res<MapState>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&mut Camera, &mut Transform, &mut Projection), With<MapCamera>>,
) {
    let (mut camera, mut transform, mut projection) = camera.into_inner();
    let Some(rect) = state.rect else {
        camera.is_active = false;
        return;
    };
    camera.is_active = true;
    let scale = window.scale_factor();
    let pos = UVec2::new((rect.min.x * scale) as u32, (rect.min.y * scale) as u32);
    let max = UVec2::new(window.physical_width(), window.physical_height());
    let size = UVec2::new(
        (rect.width() * scale) as u32,
        (rect.height() * scale) as u32,
    )
    .min(max.saturating_sub(pos))
    .max(UVec2::ONE);
    camera.viewport = Some(Viewport {
        physical_position: pos,
        physical_size: size,
        ..default()
    });
    transform.translation = state.centre.extend(0.0);
    if let Projection::Orthographic(ortho) = projection.as_mut() {
        ortho.scale = state.scale;
    }
}

/// Grid steps in metres, from fine to coarse.
const GRID_STEPS: [f32; 8] = [5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 500.0, 1000.0];

fn draw_shapes(
    state: Res<MapState>,
    scene: Res<MapScene>,
    mut gizmos: Gizmos,
    mut dashed: Gizmos<Dashed>,
) {
    let Some(rect) = state.rect else {
        return;
    };
    let s = state.scale;
    // Grid, about every 60 screen points.
    let step = GRID_STEPS
        .into_iter()
        .find(|g| g / s >= 60.0)
        .unwrap_or(1000.0);
    let half = Vec2::new(rect.width(), rect.height()) * s / 2.0;
    let (min, max) = (state.centre - half, state.centre + half);
    let grid = theme::LINE.bevy();
    let mut x = (min.x / step).floor() * step;
    while x <= max.x {
        gizmos.line_2d(Vec2::new(x, min.y), Vec2::new(x, max.y), grid);
        x += step;
    }
    let mut y = (min.y / step).floor() * step;
    while y <= max.y {
        gizmos.line_2d(Vec2::new(min.x, y), Vec2::new(max.x, y), grid);
        y += step;
    }

    for c in &scene.circles {
        if c.dashed {
            dashed.circle_2d(c.centre, c.radius, c.color).resolution(64);
        } else {
            gizmos.circle_2d(c.centre, c.radius, c.color).resolution(64);
        }
    }
    for l in &scene.lines {
        if l.dashed {
            dashed.linestrip_2d(l.points.iter().copied(), l.color);
        } else {
            gizmos.linestrip_2d(l.points.iter().copied(), l.color);
        }
    }
    for sym in &scene.symbols {
        let r = sym.size * s;
        let p = sym.at;
        match sym.glyph {
            Glyph::Squad => {
                gizmos.rect_2d(p, Vec2::new(r * 2.8, r * 2.0), sym.color);
            }
            Glyph::Building => {
                gizmos.rect_2d(p, Vec2::new(r * 2.4, r * 1.8), sym.color);
            }
            Glyph::Diamond => {
                let pts = [
                    p + Vec2::new(0.0, r * 1.3),
                    p + Vec2::new(r * 1.3, 0.0),
                    p + Vec2::new(0.0, -r * 1.3),
                    p + Vec2::new(-r * 1.3, 0.0),
                    p + Vec2::new(0.0, r * 1.3),
                ];
                gizmos.linestrip_2d(pts, sym.color);
            }
            Glyph::Triangle => {
                let pts = [
                    p + Vec2::new(0.0, r * 1.3),
                    p + Vec2::new(r * 1.3, -r),
                    p + Vec2::new(-r * 1.3, -r),
                    p + Vec2::new(0.0, r * 1.3),
                ];
                gizmos.linestrip_2d(pts, sym.color);
            }
            Glyph::Cross => {
                gizmos.line_2d(p - Vec2::X * r, p + Vec2::X * r, sym.color);
                gizmos.line_2d(p - Vec2::Y * r, p + Vec2::Y * r, sym.color);
            }
            Glyph::Dot | Glyph::Ring => {
                gizmos.circle_2d(p, r, sym.color).resolution(24);
            }
        }
    }
}

/// Filled areas (zones, uncertainty) as flat meshes, one per circle, reused
/// from frame to frame.
#[derive(Default)]
struct Discs {
    mesh: Option<Handle<Mesh>>,
    entities: Vec<(Entity, Handle<ColorMaterial>)>,
}

fn sync_discs(
    mut commands: Commands,
    mut discs: Local<Discs>,
    scene: Res<MapScene>,
    state: Res<MapState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut transforms: Query<(&mut Transform, &mut Visibility)>,
) {
    let mesh = discs
        .mesh
        .get_or_insert_with(|| meshes.add(Circle::new(1.0).mesh().resolution(64)))
        .clone();
    let fills: Vec<(Vec2, f32, Color)> = if state.rect.is_some() {
        scene
            .circles
            .iter()
            .filter_map(|c| c.fill.map(|f| (c.centre, c.radius, f)))
            .collect()
    } else {
        Vec::new()
    };
    while discs.entities.len() < fills.len() {
        let material = materials.add(ColorMaterial::from(Color::NONE));
        let entity = commands
            .spawn((
                Mesh2d(mesh.clone()),
                MeshMaterial2d(material.clone()),
                Transform::default(),
                Visibility::Hidden,
            ))
            .id();
        discs.entities.push((entity, material));
    }
    for (i, (entity, material)) in discs.entities.iter().enumerate() {
        let Ok((mut transform, mut visibility)) = transforms.get_mut(*entity) else {
            continue;
        };
        match fills.get(i) {
            Some((centre, radius, color)) => {
                // Later circles above earlier ones, all below the gizmos.
                *transform = Transform::from_translation(centre.extend(-10.0 + i as f32 * 0.001))
                    .with_scale(Vec3::new(*radius, *radius, 1.0));
                *visibility = Visibility::Visible;
                if let Some(mut m) = materials.get_mut(material)
                    && m.color != *color
                {
                    m.color = *color;
                }
            }
            None => *visibility = Visibility::Hidden,
        }
    }
}

/// Forgets the map (back in the menu).
pub fn close(state: &mut MapState, scene: &mut MapScene) {
    state.rect = None;
    state.fit = true;
    scene.clear();
}
