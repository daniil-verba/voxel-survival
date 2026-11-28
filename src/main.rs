use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::{prelude::*, window::WindowResolution};

mod config;
mod mining;
mod player;
mod ui;
mod voxel;
mod world;

use config::{GameConfig, SharedConfig};
use mining::MiningPlugin;
use player::PlayerPlugin;
use ui::UsInPlugin;
use voxel::VoxelPlugin;
use world::WorldPlugin;

fn main() {
    let cfg = GameConfig::load("assets/config.toml");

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
            MiningPlugin,
            UsInPlugin,
            FrameTimeDiagnosticsPlugin::default(),
        ))
        .run();
}
