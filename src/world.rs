use crate::config::SharedConfig;
use bevy::prelude::*;

fn setup_light(mut commands: Commands, cfg: Res<SharedConfig>) {
    let w = &cfg.0.world;
    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: true,
            illuminance: w.light_illuminance,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(
            EulerRot::XYZ,
            w.light_pitch,
            w.light_yaw,
            0.0,
        )),
    ));
}

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_light);
    }
}
