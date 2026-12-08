use crate::{
    config::{SharedConfig, parse_key_code},
    crafting::CraftingState,
    game_menu::PauseState,
    i18n::Localization,
    physics::{self, PlayerMotion},
    survival::{self, SurvivalState},
    voxel::VoxelWorld,
    world::DayCycle,
};
use bevy::{
    core_pipeline::tonemapping::Tonemapping, input::mouse::MouseMotion, post_process::bloom::Bloom,
    prelude::*,
};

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
        Tonemapping::AcesFitted,
        Bloom::NATURAL,
        Transform::from_xyz(p.spawn_x, p.spawn_y, p.spawn_z),
        Player,
    ));
}

fn camera_look(
    mut mouse_motion: MessageReader<MouseMotion>,
    mut query: Query<&mut Transform, With<Player>>,
    cfg: Res<SharedConfig>,
    crafting: Res<CraftingState>,
    pause: Res<PauseState>,
    mut angles: ResMut<CameraAngles>,
) {
    let Ok(mut transform) = query.single_mut() else {
        return;
    };
    let sens = cfg.0.player.sensitivity;
    let blocked = crafting.is_menu_open() || pause.open;
    // Keep draining motion while a menu is open so the camera does not jump
    // when the player resumes.
    for event in mouse_motion.read() {
        if blocked {
            continue;
        }
        angles.yaw -= event.delta.x * sens;
        angles.pitch = (angles.pitch - event.delta.y * sens).clamp(-1.5, 1.5);
        transform.rotation = Quat::from_euler(EulerRot::YXZ, angles.yaw, angles.pitch, 0.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn camera_movement(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut query: Query<&mut Transform, With<Player>>,
    cfg: Res<SharedConfig>,
    crafting: Res<CraftingState>,
    pause: Res<PauseState>,
    survival: Res<SurvivalState>,
    world: Res<VoxelWorld>,
    mut motion: ResMut<PlayerMotion>,
    time: Res<Time>,
) {
    if crafting.is_menu_open() || pause.open || survival.respawn_requested {
        return;
    }
    let Ok(mut transform) = query.single_mut() else {
        return;
    };
    let cfg = &cfg.0;
    let dt = time.delta_secs().min(0.1);
    if dt <= 0.0 {
        return;
    }

    if keyboard.just_pressed(KeyCode::Space) && motion.grounded {
        motion.vertical_velocity = cfg.player.jump_speed;
        motion.grounded = false;
    }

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
        let sprinting = parse_key_code(&cfg.needs.sprint_key)
            .is_some_and(|key| keyboard.pressed(key))
            && survival::can_sprint(cfg, &survival);
        let mut speed = cfg.player.move_speed * survival::speed_multiplier(cfg, &survival);
        if sprinting {
            speed *= cfg.needs.sprint_multiplier;
        }
        let horizontal = move_dir.normalize() * speed * dt;
        let can_step = motion.grounded;
        let stepped_x = physics::move_horizontal(
            &world,
            cfg,
            &mut transform.translation,
            Vec3::new(horizontal.x, 0.0, 0.0),
            can_step,
        );
        physics::move_horizontal(
            &world,
            cfg,
            &mut transform.translation,
            Vec3::new(0.0, 0.0, horizontal.z),
            can_step && !stepped_x,
        );
    }

    motion.vertical_velocity =
        (motion.vertical_velocity - cfg.player.gravity * dt).max(-cfg.player.max_fall_speed);
    let vertical_delta = motion.vertical_velocity * dt;
    motion.grounded = false;
    if physics::move_vertical(&world, cfg, &mut transform.translation, vertical_delta) {
        if vertical_delta < 0.0 {
            motion.grounded = true;
        }
        motion.vertical_velocity = 0.0;
    }

    // Standing on the ground can leave a tiny gap after the last movement
    // substep; probe a little below the feet so jumping stays responsive.
    if !motion.grounded && motion.vertical_velocity <= 0.0 {
        let probe = (cfg.world.voxel_size * 0.25).max(0.005);
        if physics::body_collides(&world, cfg, transform.translation - Vec3::Y * probe, 0.0) {
            motion.grounded = true;
        }
    }

    if transform.translation.y < -20.0 {
        transform.translation =
            Vec3::new(cfg.player.spawn_x, cfg.player.spawn_y, cfg.player.spawn_z);
        motion.vertical_velocity = 0.0;
        motion.grounded = false;
    }
}

fn respawn_player(
    cfg: Res<SharedConfig>,
    localization: Res<Localization>,
    mut survival: ResMut<SurvivalState>,
    mut motion: ResMut<PlayerMotion>,
    mut query: Query<&mut Transform, With<Player>>,
) {
    if !survival.respawn_requested {
        return;
    }

    let Ok(mut transform) = query.single_mut() else {
        return;
    };

    transform.translation = Vec3::new(
        cfg.0.player.spawn_x,
        cfg.0.player.spawn_y,
        cfg.0.player.spawn_z,
    );
    motion.vertical_velocity = 0.0;
    motion.grounded = false;

    survival.health = cfg.0.needs.max_health;
    survival.hunger = cfg.0.needs.max_hunger;
    survival.temperature = cfg.0.needs.day_temperature;
    survival.fatigue = 0.0;
    survival.starving = false;
    survival.respawn_requested = false;
    survival.notify(localization.tr("You wake up at the spawn."));
}

fn setup_debug_ui(mut commands: Commands, localization: Res<Localization>) {
    commands.spawn((
        Text::new(localization.tr("Debug")),
        TextFont {
            font_size: FontSize::Px(12.0),
            ..default()
        },
        TextColor(Color::srgb(0.92, 0.92, 0.92)),
        TextShadow {
            offset: Vec2::new(1.0, 1.0),
            color: Color::srgba(0.0, 0.0, 0.0, 0.8),
        },
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(8.0),
            left: Val::Px(8.0),
            ..default()
        },
        DebugText,
    ));
}

fn update_debug_ui(
    diagnostic: Res<bevy::diagnostic::DiagnosticsStore>,
    voxel_world: Res<VoxelWorld>,
    day: Res<DayCycle>,
    localization: Res<Localization>,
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
        "FPS: {:.0}\n{}: {}\n{}: {}\n{}: {}",
        fps,
        localization.tr("Chunks"),
        voxel_world.chunk_count(),
        localization.tr("Voxels"),
        voxel_world.voxel_count(),
        localization.tr("Time"),
        day.clock_label()
    ));
}

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CameraAngles>()
            .init_resource::<PlayerMotion>()
            .add_systems(Startup, (setup_camera, setup_debug_ui))
            .add_systems(
                Update,
                (
                    camera_look,
                    respawn_player,
                    camera_movement,
                    update_debug_ui,
                ),
            );
    }
}
