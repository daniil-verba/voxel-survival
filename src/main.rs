use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::{prelude::*, window::WindowResolution};

mod atmosphere;
mod building;
mod config;
mod crafting;
mod launcher;
mod mining;
mod physics;
mod player;
mod survival;
mod ui;
mod voxel;
mod world;

use atmosphere::AtmospherePlugin;
use building::BuildingPlugin;
use config::{GameConfig, SharedConfig};
use crafting::CraftingPlugin;
use mining::MiningPlugin;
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
    let cfg = GameConfig::load(&config::config_path());

    App::new()
        .insert_resource(SharedConfig(cfg.clone()))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Voxel Survival".into(),
                resolution: WindowResolution::new(cfg.window.width, cfg.window.height),
                ..default()
            }),
            ..default()
        }))
        .add_plugins((
            PlayerPlugin,
            WorldPlugin,
            VoxelPlugin,
            CraftingPlugin,
            MiningPlugin,
            BuildingPlugin,
            SurvivalPlugin,
            AtmospherePlugin,
            UsInPlugin,
            FrameTimeDiagnosticsPlugin::default(),
        ))
        .run();
}
