use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::{prelude::*, window::WindowResolution};

mod atmosphere;
mod building;
mod config;
mod crafting;
mod game_menu;
mod i18n;
mod launcher;
mod mining;
mod mobs;
mod mods;
mod physics;
mod player;
mod survival;
mod ui;
mod voxel;
mod world;

use atmosphere::AtmospherePlugin;
use building::BuildingPlugin;
use config::SharedConfig;
use crafting::CraftingPlugin;
use game_menu::GameMenuPlugin;
use i18n::{I18nPlugin, Language, Localization};
use mining::MiningPlugin;
use mobs::MobPlugin;
use player::PlayerPlugin;
use survival::SurvivalPlugin;
use ui::UsInPlugin;
use voxel::VoxelPlugin;
use world::WorldPlugin;

fn main() {
    if std::env::args().any(|arg| arg == "--game") {
        run_game();
    } else {
        launcher::run();
    }
}

fn run_game() {
    let path = config::config_path();
    let cfg = match mods::load_effective_config(&path) {
        Ok(cfg) => std::sync::Arc::new(cfg),
        Err(error) => {
            eprintln!("{error}");
            eprintln!("Disable the failing mod in the Mod Center or fix its mod.toml.");
            std::process::exit(1);
        }
    };

    let language = Language::from_config(&cfg.ui.language).unwrap_or_default();

    App::new()
        .insert_resource(SharedConfig(cfg.clone()))
        .insert_resource(Localization::new(language))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Voxel Survival".into(),
                resolution: WindowResolution::new(cfg.window.width, cfg.window.height),
                ..default()
            }),
            ..default()
        }))
        .add_plugins((
            I18nPlugin,
            GameMenuPlugin,
            PlayerPlugin,
            WorldPlugin,
            VoxelPlugin,
            CraftingPlugin,
            MiningPlugin,
            BuildingPlugin,
            SurvivalPlugin,
            MobPlugin,
            AtmospherePlugin,
            UsInPlugin,
            FrameTimeDiagnosticsPlugin::default(),
        ))
        .run();
}
