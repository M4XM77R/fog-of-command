//! Main menu: title, operations list, settings.

use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use game::SPEEDS;
use sim::Tick;

use crate::map::{self, MapScene, MapState};
use crate::text::{has, name, s, t};
use crate::theme::{self, heading};
use crate::{GameRes, MainWindow, Screen};

pub fn plugin(app: &mut App) {
    app.init_resource::<MenuState>()
        .add_systems(OnEnter(Screen::Menu), reset);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    #[default]
    Title,
    Operations,
    Settings,
}

#[derive(Resource, Default)]
pub struct MenuState {
    page: Page,
    cursor: usize,
    selected: Option<String>,
    error: Option<String>,
}

fn reset(mut menu: ResMut<MenuState>, mut map: ResMut<MapState>, mut scene: ResMut<MapScene>) {
    menu.page = Page::Title;
    menu.error = None;
    map::close(&mut map, &mut scene);
}

#[derive(Clone, Copy)]
enum Item {
    Training,
    Campaign,
    Operations,
    Settings,
    Quit,
}

pub fn ui(
    mut contexts: EguiContexts,
    mut game: ResMut<GameRes>,
    mut menu: ResMut<MenuState>,
    mut next: ResMut<NextState<Screen>>,
    mut window: MainWindow,
    mut exit: MessageWriter<AppExit>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    let mut root = egui::Ui::new(
        ctx.clone(),
        "menu".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.content_rect()),
    );
    let frame = egui::Frame::NONE
        .fill(theme::BG.egui())
        .inner_margin(egui::Margin::same(48));
    egui::CentralPanel::default()
        .frame(frame)
        .show(&mut root, |ui| match menu.page {
            Page::Title => title(ui, &mut game, &mut menu, &mut next, &mut exit),
            Page::Operations => operations(ui, &mut game, &mut menu, &mut next),
            Page::Settings => settings(ui, &mut game, &mut menu, &mut window),
        });
    Ok(())
}

fn open(game: &mut GameRes, menu: &mut MenuState, next: &mut NextState<Screen>, id: &str) {
    match game.open_mission(id) {
        Ok(_) => next.set(Screen::Mission),
        Err(e) => menu.error = Some(format!("{e:?}")),
    }
}

fn title(
    ui: &mut egui::Ui,
    game: &mut GameRes,
    menu: &mut MenuState,
    next: &mut NextState<Screen>,
    exit: &mut MessageWriter<AppExit>,
) {
    let training_done = game.progress().training_done;
    let items = [
        (
            Item::Training,
            "menu.training",
            (!training_done).then_some("menu.training_hint"),
        ),
        (Item::Campaign, "menu.campaign", Some("menu.native_later")),
        (Item::Operations, "menu.operations", None),
        (Item::Settings, "menu.settings", None),
        (Item::Quit, "menu.quit", None),
    ];
    let (up, down, enter) = ui.input(|i| {
        (
            i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::W),
            i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::S),
            i.key_pressed(egui::Key::Enter),
        )
    });
    if up {
        menu.cursor = (menu.cursor + items.len() - 1) % items.len();
    }
    if down {
        menu.cursor = (menu.cursor + 1) % items.len();
    }
    let mut chosen = enter.then_some(items[menu.cursor].0);

    ui.add_space(ui.available_height() * 0.18);
    ui.label(
        egui::RichText::new(s("menu.eyebrow"))
            .font(theme::mono(13.0))
            .color(theme::TEXT_DIM.egui()),
    );
    ui.label(
        egui::RichText::new(s("app.title"))
            .font(theme::mono(44.0))
            .color(theme::TEXT.egui()),
    );
    ui.label(egui::RichText::new(s("menu.tagline")).color(theme::TEXT_DIM.egui()));
    ui.add_space(28.0);
    for (i, (item, key, hint)) in items.iter().enumerate() {
        let current = menu.cursor == i;
        let mut text = format!("{} {}", if current { "▸" } else { " " }, s(key));
        if let Some(hint) = hint {
            text.push_str(&format!("   {}", s(hint)));
        }
        let color = if current {
            theme::TEXT
        } else {
            theme::TEXT_DIM
        };
        let enabled = !matches!(item, Item::Campaign);
        let r = ui.add_enabled(
            enabled,
            egui::Label::new(
                egui::RichText::new(text)
                    .font(theme::mono(18.0))
                    .color(color.egui()),
            )
            .sense(egui::Sense::click()),
        );
        if r.hovered() {
            menu.cursor = i;
        }
        if r.clicked() {
            chosen = Some(*item);
        }
    }
    if let Some(e) = &menu.error {
        ui.colored_label(theme::ENEMY.egui(), e);
    }
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        ui.label(
            egui::RichText::new(s("menu.foot"))
                .font(theme::mono(12.0))
                .color(theme::TEXT_DIM.egui()),
        );
    });
    match chosen {
        Some(Item::Training) => open(game, menu, next, "training"),
        Some(Item::Campaign) | None => {}
        Some(Item::Operations) => menu.page = Page::Operations,
        Some(Item::Settings) => menu.page = Page::Settings,
        Some(Item::Quit) => {
            exit.write(AppExit::Success);
        }
    }
}

/// Mission texts from the language file, by the mission's text key.
fn mission_text(text_key: Option<&str>, part: &str) -> Option<String> {
    let key = format!("mission.{}.{part}", text_key?);
    has(&key).then(|| s(&key))
}

fn minutes(limit: Tick) -> String {
    if limit.0 > 0 {
        t(
            "mission.time_value",
            &[("min", (limit.0 / 600).to_string())],
        )
    } else {
        s("mission.no_limit")
    }
}

fn operations(
    ui: &mut egui::Ui,
    game: &mut GameRes,
    menu: &mut MenuState,
    next: &mut NextState<Screen>,
) {
    if ui.button(s("nav.menu_back")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        menu.page = Page::Title;
        return;
    }
    ui.label(egui::RichText::new(s("ops.title")).font(theme::mono(28.0)));
    ui.add_space(12.0);
    let missions = game.missions();
    if menu.selected.is_none() {
        menu.selected = missions.first().map(|m| m.id.clone());
    }
    let mut begin = None;
    ui.columns(2, |cols| {
        for m in &missions {
            let record = game.progress().missions.get(&m.id);
            let status = match record {
                Some(r) if r.best.is_some() => s(&format!("verdict.{}", name(&r.best))),
                Some(r) if r.attempts > 0 => t("ops.tried", &[("n", r.attempts.to_string())]),
                _ => s("ops.new"),
            };
            let kind = if m.training {
                s("ops.training")
            } else {
                s("ops.operation")
            };
            let title =
                mission_text(m.text_key.as_deref(), "title").unwrap_or_else(|| m.name.clone());
            let on = menu.selected.as_deref() == Some(m.id.as_str());
            let r = theme::toggle(&mut cols[0], on, format!("{kind}  ·  {title}  ·  {status}"));
            if r.clicked() {
                menu.selected = Some(m.id.clone());
            }
        }
        let ui = &mut cols[1];
        if let Some(m) = missions
            .iter()
            .find(|m| Some(&m.id) == menu.selected.as_ref())
        {
            let key = m.text_key.as_deref();
            ui.label(
                egui::RichText::new(mission_text(key, "title").unwrap_or_else(|| m.name.clone()))
                    .heading(),
            );
            if let Some(dossier) = key.map(|k| format!("story.{k}.dossier")).filter(|k| has(k)) {
                ui.label(egui::RichText::new(s(&dossier)).color(theme::TEXT_DIM.egui()));
            }
            ui.label(mission_text(key, "summary").unwrap_or_else(|| s("mission.generic.summary")));
            heading(ui, &s("ops.window"));
            ui.label(minutes(m.time_limit));
            heading(ui, &s("ops.squads"));
            ui.label(m.squads.to_string());
            ui.add_space(12.0);
            if ui.button(s("ops.begin")).clicked() {
                begin = Some(m.id.clone());
            }
            if let Some(e) = &menu.error {
                ui.colored_label(theme::ENEMY.egui(), e);
            }
        }
    });
    if let Some(id) = begin {
        open(game, menu, next, &id);
    }
}

fn settings(ui: &mut egui::Ui, game: &mut GameRes, menu: &mut MenuState, window: &mut MainWindow) {
    if ui.button(s("nav.menu_back")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        menu.page = Page::Title;
        return;
    }
    ui.label(egui::RichText::new(s("settings.title")).font(theme::mono(28.0)));
    ui.add_space(12.0);
    let mut settings = game.settings().clone();
    let before = settings.clone();
    ui.checkbox(&mut settings.fullscreen, s("settings.fullscreen"));
    ui.checkbox(&mut settings.hints, s("settings.hints"));
    ui.label(
        egui::RichText::new(s("settings.hints_note"))
            .small()
            .color(theme::TEXT_DIM.egui()),
    );
    ui.checkbox(&mut settings.sound, s("settings.sound"));
    ui.add(egui::Slider::new(&mut settings.volume, 0..=100).text(s("settings.volume")));
    ui.horizontal(|ui| {
        ui.label(s("settings.start_speed"));
        for speed in SPEEDS {
            if theme::toggle(
                ui,
                settings.start_speed == speed,
                t("top.speed", &[("n", speed.to_string())]),
            )
            .clicked()
            {
                settings.start_speed = speed;
            }
        }
    });
    if settings != before {
        let kept = game.save_settings(settings);
        if kept.fullscreen != before.fullscreen {
            crate::apply_fullscreen(window, kept.fullscreen);
        }
    }
}
