use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::{prelude::*, window::WindowResolution};

mod mining;
mod player; // Подключает файл src/*.rs
mod ui;
mod voxel;
mod world;
use mining::MiningPlugin;
use player::PlayerPlugin;
use ui::UsInPlugin;
use voxel::VoxelPlugin;
use world::WorldPlugin;

// ============================================================
// КОНСТАНТЫ — настраиваемые параметры игры
// ============================================================
const WINDOW_WIDTH: u32 = 1280;
const WINDOW_HEIGHT: u32 = 720;

// ============================================================
// ТОЧКА ВХОДА — настройка приложения
// ============================================================
fn main() {
    App::new()
        // DefaultPlugins включает всё базовое: рендер, ввод, ассеты, окно
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Voxel Survival".into(),
                resolution: WindowResolution::new(WINDOW_WIDTH, WINDOW_HEIGHT),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(PlayerPlugin)
        .add_plugins(WorldPlugin)
        .add_plugins(VoxelPlugin)
        .add_plugins(MiningPlugin)
        .add_plugins(UsInPlugin)
        .add_plugins(FrameTimeDiagnosticsPlugin::default())
        .run();
}
