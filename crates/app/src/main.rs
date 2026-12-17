//! Fog of Command, native: Bevy draws the map, egui the menus, radio log and
//! orders. The game itself lives in `crates/game` and `crates/sim`; this crate
//! only shows it (architecture rule 3).
// Release builds on Windows open no console window next to the game.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod map;
mod menu;
mod mission;
mod text;
mod theme;

use std::time::Duration;

use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};
use bevy_egui::{EguiContexts, EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass};
use game::Game;

/// Which screen is up.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Screen {
    #[default]
    Menu,
    Mission,
}

/// The game behind the window: open mission, campaign, save file.
#[derive(Resource, Deref, DerefMut)]
pub struct GameRes(pub Game);

fn main() -> AppExit {
    let dir = dirs::data_dir().map(|d| d.join(game::APP_ID));
    let game = match Game::load(dir.as_deref()) {
        Ok(game) => game,
        Err(e) => {
            eprintln!("fog-of-command: {e}");
            return AppExit::error();
        }
    };
    // `FOG_MISSION` opens a mission straight away.
    let screen = if game.session().is_some() {
        Screen::Mission
    } else {
        Screen::Menu
    };
    let mode = window_mode(game.settings().fullscreen);
    App::new()
        .insert_resource(ClearColor(theme::BG.bevy()))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: text::s("app.title"),
                name: Some(game::APP_ID.into()),
                mode,
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        // The egui camera is made by the map (see `map::setup`).
        .insert_resource(EguiGlobalSettings {
            auto_create_primary_context: false,
            ..default()
        })
        // One sim tick every 100 ms of real time (rule 2: the tick is fixed).
        .insert_resource(Time::<Fixed>::from_duration(Duration::from_millis(
            game::TICK_MS,
        )))
        .insert_resource(GameRes(game))
        .insert_state(screen)
        .add_plugins((map::plugin, mission::plugin, menu::plugin))
        .add_systems(
            EguiPrimaryContextPass,
            (
                style_once,
                menu::ui.run_if(in_state(Screen::Menu)),
                mission::ui.run_if(in_state(Screen::Mission)),
            )
                .chain(),
        )
        .run()
}

fn window_mode(fullscreen: bool) -> WindowMode {
    if fullscreen {
        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
    } else {
        WindowMode::Windowed
    }
}

/// Applies the window mode from the settings.
pub fn apply_fullscreen(window: &mut Window, fullscreen: bool) {
    window.mode = window_mode(fullscreen);
}

fn style_once(mut contexts: EguiContexts, mut done: Local<bool>) -> Result {
    if !*done {
        theme::apply(contexts.ctx_mut()?);
        *done = true;
    }
    Ok(())
}

/// The primary window, for settings that change it.
pub type MainWindow<'w, 's> = Single<'w, 's, &'static mut Window, With<PrimaryWindow>>;
