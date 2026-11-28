use crate::{config::SharedConfig, voxel::VoxelWorld};
use bevy::{input::mouse::MouseMotion, prelude::*};

#[derive(Resource, Default)]
struct CameraAngles {
    yaw: f32,
    pitch: f32,
}

#[derive(Component)]
struct Player;

#[derive(Component)]
struct DebugText;

fn setup_camera(mut commands: Commands, cfg: Res<SharedConfig>) {
    let p = &cfg.0.player;
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(p.spawn_x, p.spawn_y, p.spawn_z),
        Player,
    ));
}

fn camera_look(
    mut mouse_motion: MessageReader<MouseMotion>,
    mut query: Query<&mut Transform, With<Player>>,
    cfg: Res<SharedConfig>,
    mut angles: ResMut<CameraAngles>,
) {
    let Ok(mut transform) = query.single_mut() else {
        return;
    };
    let sens = cfg.0.player.sensitivity;

    for event in mouse_motion.read() {
        angles.yaw -= event.delta.x * sens;
        angles.pitch = (angles.pitch - event.delta.y * sens).clamp(-1.5, 1.5);
        transform.rotation = Quat::from_euler(EulerRot::YXZ, angles.yaw, angles.pitch, 0.0);
    }
}

fn camera_movement(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut query: Query<&mut Transform, With<Player>>,
    cfg: Res<SharedConfig>,
    time: Res<Time>,
) {
    let Ok(mut transform) = query.single_mut() else {
        return;
    };
    let speed = cfg.0.player.move_speed * time.delta_secs();

    let mut forward = transform.forward().as_vec3();
    forward.y = 0.0;
    forward = forward.normalize_or_zero();

    let mut right = transform.right().as_vec3();
    right.y = 0.0;
    right = right.normalize_or_zero();

    let mut move_dir = Vec3::ZERO;
    if keyboard.pressed(KeyCode::KeyW) {
        move_dir += forward;
    }
    if keyboard.pressed(KeyCode::KeyA) {
        move_dir -= right;
    }
    if keyboard.pressed(KeyCode::KeyD) {
        move_dir += right;
    }
    if keyboard.pressed(KeyCode::KeyS) {
        move_dir -= forward;
    }

    if move_dir.length_squared() > 0.0 {
        transform.translation += move_dir.normalize() * speed;
    }
}

fn escape_to_exit(keyboard: Res<ButtonInput<KeyCode>>, mut exit: MessageWriter<AppExit>) {
    if keyboard.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
}

fn setup_debug_ui(mut commands: Commands) {
    commands.spawn((
        Text::new("Debug"),
        TextFont {
            font_size: FontSize::Px(16.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(10.0),
            left: Val::Px(10.0),
            ..default()
        },
        DebugText,
    ));
}

fn update_debug_ui(
    diagnostic: Res<bevy::diagnostic::DiagnosticsStore>,
    voxel_world: Res<VoxelWorld>,
    mut query: Query<&mut Text, With<DebugText>>,
) {
    let Ok(mut text) = query.single_mut() else {
        return;
    };
    let fps = diagnostic
        .get(&bevy::diagnostic::FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|f| f.smoothed())
        .unwrap_or(0.0);

    *text = Text::new(format!(
        "FPS: {:.0}\nChunks: {}\nVoxels: {}",
        fps,
        voxel_world.chunk_count(),
        voxel_world.voxel_count()
    ));
}

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CameraAngles>()
            .add_systems(Startup, (setup_camera, setup_debug_ui))
            .add_systems(
                Update,
                (
                    camera_look,
                    camera_movement,
                    escape_to_exit,
                    update_debug_ui,
                ),
            );
    }
}
