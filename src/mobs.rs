//! Passive surface animals: cows, pigs and chickens.
//!
//! Each animal is a small blocky model assembled from cubes. Animals wander
//! around the player, step over the voxel terrain, flee when hurt and drop raw
//! meat when killed. Spawning and despawning follow the player, so the world
//! stays lively without keeping a global population.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use rand::RngExt;

use crate::{
    config::{GameConfig, SharedConfig, VoxelType},
    crafting::CraftingState,
    game_menu::PauseState,
    i18n::{Localization, tr_args},
    mining::{Inventory, MiningSet},
    survival::SurvivalState,
    voxel::{VoxelWorld, voxel_raycast_hit, world_voxel_at},
};

const ANIMAL_LIFETIME_PUFFS: usize = 12;
const HIT_PUFFS: usize = 6;

/// Set by the animal aiming system before mining runs. When true, the player
/// is looking at a living animal that is closer than the terrain, so the
/// mining system must not dig the block behind it.
#[derive(Resource, Default)]
pub struct MobAim {
    pub blocks_mining: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MobKind {
    Cow,
    Pig,
    Chicken,
}

impl MobKind {
    fn health(self) -> f32 {
        match self {
            Self::Cow => 12.0,
            Self::Pig => 8.0,
            Self::Chicken => 4.0,
        }
    }

    fn collision_radius(self) -> f32 {
        match self {
            Self::Cow => 0.48,
            Self::Pig => 0.40,
            Self::Chicken => 0.24,
        }
    }

    fn collision_height(self) -> f32 {
        match self {
            Self::Cow => 1.34,
            Self::Pig => 0.86,
            Self::Chicken => 0.84,
        }
    }

    fn walk_speed_scale(self) -> f32 {
        match self {
            Self::Cow => 1.0,
            Self::Pig => 0.9,
            Self::Chicken => 1.2,
        }
    }

    fn flee_speed_scale(self) -> f32 {
        match self {
            Self::Cow => 0.9,
            Self::Pig => 1.0,
            Self::Chicken => 1.35,
        }
    }

    fn stride(self) -> f32 {
        match self {
            Self::Cow => 7.0,
            Self::Pig => 10.0,
            Self::Chicken => 13.0,
        }
    }

    fn leg_swing(self) -> f32 {
        match self {
            Self::Cow => 0.55,
            Self::Pig => 0.65,
            Self::Chicken => 0.85,
        }
    }

    fn body_bob(self) -> f32 {
        match self {
            Self::Cow => 0.018,
            Self::Pig => 0.014,
            Self::Chicken => 0.010,
        }
    }

    fn loot(self) -> u32 {
        match self {
            Self::Cow => 3,
            Self::Pig => 2,
            Self::Chicken => 1,
        }
    }

    fn name_key(self) -> &'static str {
        match self {
            Self::Cow => "Cow",
            Self::Pig => "Pig",
            Self::Chicken => "Chicken",
        }
    }

    /// Locally oriented hit spheres: `(center from the feet, radius)`.
    fn hit_spheres(self) -> [(Vec3, f32); 2] {
        match self {
            Self::Cow => [
                (Vec3::new(-0.05, 0.92, 0.0), 0.58),
                (Vec3::new(0.82, 1.06, 0.0), 0.32),
            ],
            Self::Pig => [
                (Vec3::new(0.0, 0.56, 0.0), 0.46),
                (Vec3::new(0.60, 0.62, 0.0), 0.27),
            ],
            Self::Chicken => [
                (Vec3::new(0.0, 0.40, 0.0), 0.28),
                (Vec3::new(0.26, 0.68, 0.0), 0.17),
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MobActivity {
    Idle,
    Wander,
    Flee,
}

#[derive(Component)]
struct Mob {
    kind: MobKind,
    health: f32,
    activity: MobActivity,
    timer: f32,
    target_heading: f32,
    yaw: f32,
    walk_phase: f32,
    vertical_velocity: f32,
    grounded: bool,
}

impl Mob {
    fn new(kind: MobKind, heading: f32) -> Self {
        Self {
            kind,
            health: kind.health(),
            activity: MobActivity::Idle,
            timer: 1.0,
            target_heading: heading,
            yaw: heading,
            walk_phase: 0.0,
            vertical_velocity: 0.0,
            grounded: true,
        }
    }

    fn moving(&self) -> bool {
        self.activity != MobActivity::Idle && self.health > 0.0
    }
}

#[derive(Component)]
struct MobBody;

#[derive(Component)]
struct MobLeg {
    phase: f32,
}

#[derive(Component)]
struct MobPuff {
    velocity: Vec3,
    lifetime: f32,
    max_lifetime: f32,
    size: f32,
}

#[derive(Resource)]
struct MobAssets {
    cube: Handle<Mesh>,
    cow_body: Handle<StandardMaterial>,
    cow_patch: Handle<StandardMaterial>,
    cow_snout: Handle<StandardMaterial>,
    horn: Handle<StandardMaterial>,
    hoof: Handle<StandardMaterial>,
    pig_body: Handle<StandardMaterial>,
    pig_snout: Handle<StandardMaterial>,
    pig_patch: Handle<StandardMaterial>,
    chicken_body: Handle<StandardMaterial>,
    chicken_wing: Handle<StandardMaterial>,
    chicken_beak: Handle<StandardMaterial>,
    chicken_comb: Handle<StandardMaterial>,
    eye: Handle<StandardMaterial>,
    puff: Handle<StandardMaterial>,
}

#[derive(Resource)]
struct MobSpawner {
    timer: f32,
}

impl Default for MobSpawner {
    fn default() -> Self {
        Self { timer: 0.8 }
    }
}

#[derive(Resource, Default)]
struct MobCombat {
    cooldown: f32,
}

fn material(materials: &mut Assets<StandardMaterial>, color: [f32; 3]) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: Color::srgb(color[0], color[1], color[2]),
        perceptual_roughness: 0.88,
        ..default()
    })
}

fn setup_mob_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(MobAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        cow_body: material(&mut materials, [0.72, 0.69, 0.61]),
        cow_patch: material(&mut materials, [0.16, 0.14, 0.12]),
        cow_snout: material(&mut materials, [0.52, 0.35, 0.32]),
        horn: material(&mut materials, [0.70, 0.64, 0.50]),
        hoof: material(&mut materials, [0.11, 0.095, 0.085]),
        pig_body: material(&mut materials, [0.59, 0.37, 0.34]),
        pig_snout: material(&mut materials, [0.73, 0.48, 0.44]),
        pig_patch: material(&mut materials, [0.25, 0.18, 0.14]),
        chicken_body: material(&mut materials, [0.83, 0.79, 0.69]),
        chicken_wing: material(&mut materials, [0.66, 0.63, 0.55]),
        chicken_beak: material(&mut materials, [0.76, 0.50, 0.17]),
        chicken_comb: material(&mut materials, [0.52, 0.11, 0.09]),
        eye: material(&mut materials, [0.035, 0.03, 0.027]),
        puff: material(&mut materials, [0.33, 0.12, 0.09]),
    });
}

fn part(
    parent: &mut ChildSpawnerCommands<'_>,
    assets: &MobAssets,
    material: &Handle<StandardMaterial>,
    translation: Vec3,
    scale: Vec3,
    rotation: Quat,
) {
    parent.spawn((
        Mesh3d(assets.cube.clone()),
        MeshMaterial3d(material.clone()),
        Transform {
            translation,
            rotation,
            scale,
        },
        Visibility::default(),
    ));
}

fn spawn_leg(
    parent: &mut ChildSpawnerCommands<'_>,
    assets: &MobAssets,
    leg_material: &Handle<StandardMaterial>,
    hoof_material: &Handle<StandardMaterial>,
    hip: Vec3,
    width: f32,
    hoof_scale: Vec3,
    phase: f32,
) {
    let length = (hip.y - 0.015).max(0.05);
    parent
        .spawn((
            Transform::from_translation(hip),
            Visibility::default(),
            MobLeg { phase },
        ))
        .with_children(|leg| {
            part(
                leg,
                assets,
                leg_material,
                Vec3::new(0.0, -length * 0.5, 0.0),
                Vec3::new(width, length, width),
                Quat::IDENTITY,
            );
            part(
                leg,
                assets,
                hoof_material,
                Vec3::new(0.0, -length + hoof_scale.y * 0.5, 0.0),
                hoof_scale,
                Quat::IDENTITY,
            );
        });
}

fn spawn_cow_body(body: &mut ChildSpawnerCommands<'_>, assets: &MobAssets) {
    let body_mat = &assets.cow_body;
    let patch = &assets.cow_patch;

    part(
        body,
        assets,
        body_mat,
        Vec3::new(0.0, 0.95, 0.0),
        Vec3::new(1.28, 0.62, 0.58),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        body_mat,
        Vec3::new(0.54, 1.08, 0.0),
        Vec3::new(0.30, 0.48, 0.48),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        body_mat,
        Vec3::new(0.82, 1.06, 0.0),
        Vec3::new(0.38, 0.38, 0.36),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        &assets.cow_snout,
        Vec3::new(1.03, 0.96, 0.0),
        Vec3::new(0.18, 0.20, 0.26),
        Quat::IDENTITY,
    );
    for z in [-0.065, 0.065] {
        part(
            body,
            assets,
            &assets.eye,
            Vec3::new(1.121, 0.96, z),
            Vec3::new(0.016, 0.045, 0.045),
            Quat::IDENTITY,
        );
        part(
            body,
            assets,
            &assets.eye,
            Vec3::new(0.93, 1.10, z.signum() * 0.188),
            Vec3::new(0.075, 0.075, 0.018),
            Quat::IDENTITY,
        );
    }

    for side in [-1.0, 1.0] {
        part(
            body,
            assets,
            body_mat,
            Vec3::new(0.78, 1.26, side * 0.23),
            Vec3::new(0.14, 0.07, 0.16),
            Quat::from_rotation_x(side * 0.22),
        );
        part(
            body,
            assets,
            &assets.horn,
            Vec3::new(0.82, 1.30, side * 0.14),
            Vec3::new(0.075, 0.18, 0.075),
            Quat::from_rotation_x(side * 0.35),
        );
    }

    // Dark patches break up the pale hide.
    part(
        body,
        assets,
        patch,
        Vec3::new(0.10, 1.263, 0.0),
        Vec3::new(0.48, 0.018, 0.38),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        patch,
        Vec3::new(-0.44, 1.262, 0.05),
        Vec3::new(0.28, 0.018, 0.30),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        patch,
        Vec3::new(0.24, 0.97, 0.294),
        Vec3::new(0.38, 0.34, 0.018),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        patch,
        Vec3::new(-0.30, 0.89, -0.294),
        Vec3::new(0.34, 0.30, 0.018),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        &assets.cow_snout,
        Vec3::new(-0.27, 0.61, 0.0),
        Vec3::new(0.26, 0.10, 0.21),
        Quat::IDENTITY,
    );

    part(
        body,
        assets,
        patch,
        Vec3::new(-0.67, 1.02, 0.0),
        Vec3::new(0.07, 0.28, 0.07),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        patch,
        Vec3::new(-0.69, 0.83, 0.0),
        Vec3::new(0.11, 0.15, 0.11),
        Quat::IDENTITY,
    );
}

fn spawn_pig_body(body: &mut ChildSpawnerCommands<'_>, assets: &MobAssets) {
    let body_mat = &assets.pig_body;
    let patch = &assets.pig_patch;

    part(
        body,
        assets,
        body_mat,
        Vec3::new(0.0, 0.56, 0.0),
        Vec3::new(0.90, 0.46, 0.50),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        body_mat,
        Vec3::new(0.31, 0.59, 0.0),
        Vec3::new(0.32, 0.42, 0.44),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        body_mat,
        Vec3::new(0.57, 0.60, 0.0),
        Vec3::new(0.34, 0.34, 0.34),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        &assets.pig_snout,
        Vec3::new(0.77, 0.54, 0.0),
        Vec3::new(0.14, 0.17, 0.22),
        Quat::IDENTITY,
    );
    for z in [-0.055, 0.055] {
        part(
            body,
            assets,
            &assets.eye,
            Vec3::new(0.848, 0.54, z),
            Vec3::new(0.016, 0.04, 0.04),
            Quat::IDENTITY,
        );
        part(
            body,
            assets,
            &assets.eye,
            Vec3::new(0.744, 0.66, z * 1.7),
            Vec3::new(0.016, 0.05, 0.05),
            Quat::IDENTITY,
        );
        part(
            body,
            assets,
            body_mat,
            Vec3::new(0.55, 0.79, z.signum() * 0.17),
            Vec3::new(0.12, 0.16, 0.07),
            Quat::from_rotation_x(z.signum() * 0.32),
        );
    }

    part(
        body,
        assets,
        patch,
        Vec3::new(-0.02, 0.49, 0.254),
        Vec3::new(0.32, 0.22, 0.018),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        patch,
        Vec3::new(-0.27, 0.61, -0.254),
        Vec3::new(0.22, 0.18, 0.018),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        patch,
        Vec3::new(-0.47, 0.61, 0.0),
        Vec3::new(0.05, 0.18, 0.05),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        patch,
        Vec3::new(-0.50, 0.70, 0.03),
        Vec3::new(0.06, 0.06, 0.13),
        Quat::from_rotation_y(0.4),
    );
}

fn spawn_chicken_body(body: &mut ChildSpawnerCommands<'_>, assets: &MobAssets) {
    let body_mat = &assets.chicken_body;
    let comb = &assets.chicken_comb;

    part(
        body,
        assets,
        body_mat,
        Vec3::new(0.0, 0.40, 0.0),
        Vec3::new(0.46, 0.36, 0.36),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        body_mat,
        Vec3::new(0.12, 0.35, 0.0),
        Vec3::new(0.24, 0.30, 0.30),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        body_mat,
        Vec3::new(0.22, 0.54, 0.0),
        Vec3::new(0.14, 0.18, 0.16),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        body_mat,
        Vec3::new(0.25, 0.68, 0.0),
        Vec3::new(0.22, 0.22, 0.22),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        &assets.chicken_beak,
        Vec3::new(0.40, 0.65, 0.0),
        Vec3::new(0.12, 0.08, 0.09),
        Quat::IDENTITY,
    );
    part(
        body,
        assets,
        comb,
        Vec3::new(0.38, 0.55, 0.0),
        Vec3::new(0.05, 0.10, 0.06),
        Quat::IDENTITY,
    );

    for (x, y, z, w, h, d) in [
        (0.17, 0.82, 0.0, 0.06, 0.09, 0.13),
        (0.25, 0.84, 0.0, 0.07, 0.10, 0.15),
        (0.33, 0.81, 0.0, 0.06, 0.08, 0.12),
    ] {
        part(
            body,
            assets,
            comb,
            Vec3::new(x, y, z),
            Vec3::new(w, h, d),
            Quat::IDENTITY,
        );
    }

    for side in [-1.0, 1.0] {
        part(
            body,
            assets,
            &assets.eye,
            Vec3::new(0.35, 0.71, side * 0.095),
            Vec3::new(0.016, 0.04, 0.03),
            Quat::IDENTITY,
        );
        part(
            body,
            assets,
            &assets.chicken_wing,
            Vec3::new(-0.01, 0.41, side * 0.195),
            Vec3::new(0.30, 0.24, 0.05),
            Quat::from_rotation_x(side * 0.08),
        );
    }

    part(
        body,
        assets,
        &assets.chicken_wing,
        Vec3::new(-0.26, 0.52, 0.0),
        Vec3::new(0.18, 0.28, 0.10),
        Quat::from_rotation_z(0.5),
    );
}

fn spawn_mob(commands: &mut Commands, assets: &MobAssets, kind: MobKind, feet: Vec3, heading: f32) {
    commands
        .spawn((
            Mob::new(kind, heading),
            Transform::from_translation(feet).with_rotation(Quat::from_rotation_y(heading)),
            Visibility::default(),
        ))
        .with_children(|root| {
            root.spawn((Transform::default(), Visibility::default(), MobBody))
                .with_children(|body| match kind {
                    MobKind::Cow => spawn_cow_body(body, assets),
                    MobKind::Pig => spawn_pig_body(body, assets),
                    MobKind::Chicken => spawn_chicken_body(body, assets),
                });

            match kind {
                MobKind::Cow => {
                    for (x, z, phase) in [
                        (-0.40, -0.18, 0.0),
                        (-0.40, 0.18, PI),
                        (0.42, -0.18, PI),
                        (0.42, 0.18, 0.0),
                    ] {
                        spawn_leg(
                            root,
                            assets,
                            &assets.cow_body,
                            &assets.hoof,
                            Vec3::new(x, 0.64, z),
                            0.16,
                            Vec3::new(0.18, 0.11, 0.18),
                            phase,
                        );
                    }
                }
                MobKind::Pig => {
                    for (x, z, phase) in [
                        (-0.30, -0.17, 0.0),
                        (-0.30, 0.17, PI),
                        (0.32, -0.17, PI),
                        (0.32, 0.17, 0.0),
                    ] {
                        spawn_leg(
                            root,
                            assets,
                            &assets.pig_body,
                            &assets.hoof,
                            Vec3::new(x, 0.34, z),
                            0.14,
                            Vec3::new(0.16, 0.08, 0.16),
                            phase,
                        );
                    }
                }
                MobKind::Chicken => {
                    for (z, phase) in [(-0.075, 0.0), (0.075, PI)] {
                        spawn_leg(
                            root,
                            assets,
                            &assets.chicken_beak,
                            &assets.chicken_beak,
                            Vec3::new(0.02, 0.19, z),
                            0.052,
                            Vec3::new(0.15, 0.035, 0.10),
                            phase,
                        );
                    }
                }
            }
        });
}

fn spawn_puff(commands: &mut Commands, assets: &MobAssets, center: Vec3, count: usize) {
    let mut rng = rand::rng();
    for _ in 0..count {
        let size = rng.random_range(0.035..0.085);
        commands.spawn((
            Mesh3d(assets.cube.clone()),
            MeshMaterial3d(assets.puff.clone()),
            Transform::from_translation(center + Vec3::new(0.0, size, 0.0))
                .with_scale(Vec3::splat(size)),
            Visibility::default(),
            MobPuff {
                velocity: Vec3::new(
                    rng.random_range(-0.9..0.9),
                    rng.random_range(0.4..1.4),
                    rng.random_range(-0.9..0.9),
                ),
                lifetime: rng.random_range(0.35..0.7),
                max_lifetime: 0.7,
                size,
            },
        ));
    }
}

fn update_mob_puffs(
    time: Res<Time>,
    mut commands: Commands,
    mut puffs: Query<(Entity, &mut Transform, &mut MobPuff)>,
) {
    let dt = time.delta_secs().min(0.1);
    for (entity, mut transform, mut puff) in &mut puffs {
        puff.lifetime -= dt;
        if puff.lifetime <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        puff.velocity.y -= 9.0 * dt;
        transform.translation += puff.velocity * dt;
        let fade = (puff.lifetime / puff.max_lifetime).clamp(0.0, 1.0);
        transform.scale = Vec3::splat(puff.size * (0.35 + 0.65 * fade));
    }
}

fn start_flee(mob: &mut Mob, feet: Vec3, player: Vec3) {
    let away = Vec3::new(feet.x - player.x, 0.0, feet.z - player.z).normalize_or_zero();
    let heading = if away.length_squared() > 0.0 {
        heading_towards(away)
    } else {
        mob.target_heading + PI
    };
    mob.activity = MobActivity::Flee;
    mob.timer = 4.5;
    mob.target_heading = heading;
    mob.yaw = heading;
}

fn choose_new_activity(mob: &mut Mob) {
    let mut rng = rand::rng();
    match mob.activity {
        MobActivity::Idle => {
            if rng.random_range(0.0..1.0) < 0.65 {
                mob.activity = MobActivity::Wander;
                mob.target_heading = rng.random_range(0.0..TAU);
                mob.timer = rng.random_range(1.8..4.2);
            } else {
                mob.timer = rng.random_range(1.2..3.2);
            }
        }
        MobActivity::Wander => {
            mob.activity = MobActivity::Idle;
            mob.timer = rng.random_range(1.0..3.0);
        }
        MobActivity::Flee => {
            mob.activity = MobActivity::Idle;
            mob.timer = rng.random_range(1.0..2.2);
        }
    }
}

fn heading_towards(direction: Vec3) -> f32 {
    (-direction.z).atan2(direction.x)
}

fn angle_delta(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}

fn mob_collides(
    world: &VoxelWorld,
    cfg: &GameConfig,
    feet: Vec3,
    radius: f32,
    height: f32,
    bottom_inset: f32,
) -> bool {
    let vs = cfg.world.voxel_size;
    if vs <= 0.0 {
        return false;
    }

    let min = Vec3::new(feet.x - radius, feet.y + bottom_inset, feet.z - radius);
    let max = Vec3::new(feet.x + radius, feet.y + height, feet.z + radius);
    let x0 = (min.x / vs).floor() as i32;
    let y0 = (min.y / vs).floor() as i32;
    let z0 = (min.z / vs).floor() as i32;
    let x1 = (max.x / vs).ceil() as i32 - 1;
    let y1 = (max.y / vs).ceil() as i32 - 1;
    let z1 = (max.z / vs).ceil() as i32 - 1;

    for y in y0..=y1 {
        for x in x0..=x1 {
            for z in z0..=z1 {
                let voxel = IVec3::new(x, y, z);
                if !world.is_voxel_loaded(cfg, voxel) {
                    return true;
                }
                if world_voxel_at(world, cfg, voxel) != VoxelType::Air {
                    return true;
                }
            }
        }
    }
    false
}

fn move_mob_horizontal(
    world: &VoxelWorld,
    cfg: &GameConfig,
    mob: &mut Mob,
    feet: &mut Vec3,
    delta: Vec3,
) -> bool {
    let delta = Vec3::new(delta.x, 0.0, delta.z);
    if delta.length_squared() <= f32::EPSILON {
        return false;
    }

    let vs = cfg.world.voxel_size;
    let radius = mob.kind.collision_radius();
    let height = mob.kind.collision_height();
    let step_len = (vs * 0.5).max(0.01);
    let steps = (delta.length() / step_len).ceil().max(1.0) as usize;
    let step = delta / steps as f32;
    let inset = (vs * 0.2).max(0.01);
    let max_step = (cfg.player.step_height + vs * 0.1).max(vs);

    for _ in 0..steps {
        let candidate = *feet + step;
        if !mob_collides(world, cfg, candidate, radius, height, inset) {
            *feet = candidate;
            continue;
        }

        let mut stepped = false;
        if mob.grounded {
            let lifts = (max_step / vs).floor().max(1.0) as usize;
            for lift in 1..=lifts {
                let raised = *feet + Vec3::Y * (lift as f32 * vs);
                if mob_collides(world, cfg, raised, radius, height, inset) {
                    break;
                }
                let forward = raised + step;
                if !mob_collides(world, cfg, forward, radius, height, inset) {
                    *feet = forward;
                    mob.vertical_velocity = 0.0;
                    stepped = true;
                    break;
                }
            }
        }
        if !stepped {
            return true;
        }
    }
    false
}

fn move_mob_vertical(
    world: &VoxelWorld,
    cfg: &GameConfig,
    mob: &Mob,
    feet: &mut Vec3,
    delta: f32,
) -> bool {
    if delta.abs() <= f32::EPSILON {
        return false;
    }

    let vs = cfg.world.voxel_size;
    let step_len = (vs * 0.25).max(0.005);
    let steps = (delta.abs() / step_len).ceil().max(1.0) as usize;
    let step = delta / steps as f32;
    let radius = mob.kind.collision_radius();
    let height = mob.kind.collision_height();

    for _ in 0..steps {
        let mut candidate = *feet;
        candidate.y += step;
        if mob_collides(world, cfg, candidate, radius, height, 0.0) {
            return true;
        }
        *feet = candidate;
    }
    false
}

/// Height of the first solid top below `feet`, or `None` if the column is
/// unloaded or the drop is deeper than `max_drop`.
fn ground_below(world: &VoxelWorld, cfg: &GameConfig, feet: Vec3, max_drop: f32) -> Option<f32> {
    let vs = cfg.world.voxel_size;
    let xi = (feet.x / vs).floor() as i32;
    let zi = (feet.z / vs).floor() as i32;
    let start = ((feet.y - 0.06) / vs).floor() as i32;
    let min_y = ((feet.y - max_drop) / vs).floor() as i32;

    for y in (min_y..=start).rev() {
        let voxel = IVec3::new(xi, y, zi);
        if !world.is_voxel_loaded(cfg, voxel) {
            return None;
        }
        if world_voxel_at(world, cfg, voxel) != VoxelType::Air {
            return Some((y + 1) as f32 * vs);
        }
    }
    None
}

fn find_spawn_ground(
    world: &VoxelWorld,
    cfg: &GameConfig,
    x: f32,
    z: f32,
    start_y: f32,
    min_y: f32,
    kind: MobKind,
) -> Option<Vec3> {
    let vs = cfg.world.voxel_size;
    let xi = (x / vs).floor() as i32;
    let zi = (z / vs).floor() as i32;
    let start = (start_y / vs).floor() as i32;
    let bottom = (min_y / vs).floor() as i32;

    for y in (bottom..=start).rev() {
        let voxel = IVec3::new(xi, y, zi);
        if !world.is_voxel_loaded(cfg, voxel) {
            return None;
        }
        let block = world_voxel_at(world, cfg, voxel);
        if block == VoxelType::Air {
            continue;
        }
        if !matches!(
            block,
            VoxelType::Grass | VoxelType::BloodMoss | VoxelType::Ash
        ) {
            return None;
        }

        let feet = Vec3::new(x, (y + 1) as f32 * vs + 0.002, z);
        if mob_collides(
            world,
            cfg,
            feet,
            kind.collision_radius(),
            kind.collision_height(),
            0.01,
        ) {
            return None;
        }
        return Some(feet);
    }
    None
}

fn spawn_mobs(
    time: Res<Time>,
    cfg: Res<SharedConfig>,
    pause: Res<PauseState>,
    mut commands: Commands,
    mut spawner: ResMut<MobSpawner>,
    assets: Res<MobAssets>,
    world: Res<VoxelWorld>,
    mobs: Query<&Mob>,
    camera: Query<&Transform, With<Camera3d>>,
) {
    let dt = time.delta_secs().min(0.1);
    if dt <= 0.0 || pause.open {
        return;
    }
    let mob_cfg = &cfg.0.mobs;
    if !mob_cfg.enabled {
        return;
    }

    spawner.timer -= dt;
    if spawner.timer > 0.0 {
        return;
    }

    let current = mobs.iter().filter(|mob| mob.health > 0.0).count();
    if current >= mob_cfg.max_count {
        spawner.timer = 0.6;
        return;
    }

    let Ok(camera) = camera.single() else {
        return;
    };
    let player = camera.translation;
    let forward = camera.forward().as_vec3();
    let mut rng = rand::rng();

    for _ in 0..10 {
        let roll = rng.random_range(0.0..1.0);
        let kind = if roll < 0.4 {
            MobKind::Cow
        } else if roll < 0.72 {
            MobKind::Pig
        } else {
            MobKind::Chicken
        };

        let angle = rng.random_range(0.0..TAU);
        let direction = Vec3::new(angle.cos(), 0.0, angle.sin());
        let horizontal_forward = Vec3::new(forward.x, 0.0, forward.z).normalize_or_zero();
        // Prefer spawning to the side or behind the player so animals do not
        // pop into existence in the middle of the view.
        if horizontal_forward.dot(direction) > 0.35 {
            continue;
        }

        let distance = rng.random_range(mob_cfg.spawn_min_distance..mob_cfg.spawn_max_distance);
        let x = player.x + direction.x * distance;
        let z = player.z + direction.z * distance;
        let start_y = player.y + 7.0;
        let min_y = player.y - 12.0;

        if let Some(feet) = find_spawn_ground(&world, &cfg.0, x, z, start_y, min_y, kind) {
            spawn_mob(
                &mut commands,
                &assets,
                kind,
                feet,
                rng.random_range(0.0..TAU),
            );
            spawner.timer = mob_cfg.spawn_interval * rng.random_range(0.85..1.15);
            return;
        }
    }

    spawner.timer = 0.35;
}

fn despawn_mobs(
    cfg: Res<SharedConfig>,
    mut commands: Commands,
    world: Res<VoxelWorld>,
    camera: Query<&Transform, With<Camera3d>>,
    mobs: Query<(Entity, &Mob, &Transform)>,
) {
    let Ok(camera) = camera.single() else {
        return;
    };
    let limit = cfg.0.mobs.despawn_distance.max(1.0);
    let limit_sq = limit * limit;

    for (entity, mob, transform) in &mobs {
        if mob.health <= 0.0 {
            continue;
        }
        let feet = transform.translation;
        let dx = feet.x - camera.translation.x;
        let dz = feet.z - camera.translation.z;
        if dx * dx + dz * dz > limit_sq {
            commands.entity(entity).despawn();
            continue;
        }

        let ground = IVec3::new(
            (feet.x / cfg.0.world.voxel_size).floor() as i32,
            ((feet.y - 0.05) / cfg.0.world.voxel_size).floor() as i32,
            (feet.z / cfg.0.world.voxel_size).floor() as i32,
        );
        if !world.is_voxel_loaded(&cfg.0, ground) {
            commands.entity(entity).despawn();
        }
    }
}

fn move_mobs(
    time: Res<Time>,
    cfg: Res<SharedConfig>,
    pause: Res<PauseState>,
    world: Res<VoxelWorld>,
    camera: Query<&Transform, With<Camera3d>>,
    mut mobs: Query<(&mut Mob, &mut Transform), Without<Camera3d>>,
) {
    let dt = time.delta_secs().min(0.1);
    if dt <= 0.0 || pause.open {
        return;
    }
    let Ok(camera) = camera.single() else {
        return;
    };
    let player = camera.translation;
    let mut rng = rand::rng();

    for (mut mob, mut transform) in &mut mobs {
        if mob.health <= 0.0 {
            continue;
        }

        let feet = &mut transform.translation;
        let to_player = Vec3::new(feet.x - player.x, 0.0, feet.z - player.z);
        let player_distance = to_player.length();

        if mob.activity != MobActivity::Flee && player_distance < 2.2 {
            start_flee(&mut mob, *feet, player);
        }

        mob.timer -= dt;
        if mob.timer <= 0.0 {
            if mob.activity == MobActivity::Flee {
                mob.activity = MobActivity::Idle;
                mob.timer = rng.random_range(0.8..1.8);
            } else {
                choose_new_activity(&mut mob);
            }
        }

        let speed = match mob.activity {
            MobActivity::Idle => 0.0,
            MobActivity::Wander => cfg.0.mobs.walk_speed * mob.kind.walk_speed_scale(),
            MobActivity::Flee => cfg.0.mobs.flee_speed * mob.kind.flee_speed_scale(),
        };

        if mob.activity == MobActivity::Flee {
            let away = to_player.normalize_or_zero();
            if away.length_squared() > 0.0 {
                mob.target_heading = heading_towards(away);
            }
        }

        let turn_speed = if mob.activity == MobActivity::Flee {
            12.0
        } else {
            4.5
        };
        let turn =
            angle_delta(mob.yaw, mob.target_heading).clamp(-turn_speed * dt, turn_speed * dt);
        mob.yaw = (mob.yaw + turn).rem_euclid(TAU);

        if speed > 0.0 {
            let direction = Vec3::new(mob.yaw.cos(), 0.0, -mob.yaw.sin());
            let probe_distance = mob.kind.collision_radius() + 0.28;
            let probe = Vec3::new(
                feet.x + direction.x * probe_distance,
                feet.y,
                feet.z + direction.z * probe_distance,
            );
            if mob.grounded && ground_below(&world, &cfg.0, probe, 0.95).is_none() {
                mob.activity = MobActivity::Idle;
                mob.timer = 0.4;
            } else {
                let before = *feet;
                let blocked =
                    move_mob_horizontal(&world, &cfg.0, &mut mob, feet, direction * speed * dt);
                let moved = (*feet - before).length();
                mob.walk_phase = (mob.walk_phase + moved * mob.kind.stride()).rem_euclid(TAU);
                if blocked {
                    mob.target_heading = rng.random_range(0.0..TAU);
                    mob.timer = rng.random_range(0.6..1.5);
                }
            }
        }

        // Gravity keeps animals planted on slopes and lets them step down.
        mob.vertical_velocity =
            (mob.vertical_velocity - cfg.0.player.gravity * dt).max(-cfg.0.player.max_fall_speed);
        if mob.vertical_velocity < 0.0
            && move_mob_vertical(&world, &cfg.0, &mob, feet, mob.vertical_velocity * dt)
        {
            mob.vertical_velocity = 0.0;
        }
        mob.grounded = mob.vertical_velocity <= 0.0
            && mob_collides(
                &world,
                &cfg.0,
                *feet - Vec3::Y * 0.02,
                mob.kind.collision_radius(),
                mob.kind.collision_height(),
                0.0,
            );
        if mob.grounded {
            mob.vertical_velocity = 0.0;
        }

        transform.rotation = Quat::from_rotation_y(mob.yaw);
    }
}

fn animate_mob_bodies(
    mobs: Query<&Mob>,
    mut bodies: Query<(&ChildOf, &mut Transform), With<MobBody>>,
) {
    for (child_of, mut transform) in &mut bodies {
        let Ok(mob) = mobs.get(child_of.parent()) else {
            continue;
        };
        let bob = if mob.moving() {
            (mob.walk_phase * 2.0).sin() * mob.kind.body_bob()
        } else {
            0.0
        };
        transform.translation.y = bob;
    }
}

fn animate_mob_legs(mobs: Query<&Mob>, mut legs: Query<(&ChildOf, &MobLeg, &mut Transform)>) {
    for (child_of, leg, mut transform) in &mut legs {
        let Ok(mob) = mobs.get(child_of.parent()) else {
            continue;
        };
        let swing = if mob.moving() {
            (mob.walk_phase + leg.phase).sin() * mob.kind.leg_swing()
        } else {
            0.0
        };
        transform.rotation = Quat::from_rotation_z(swing);
    }
}

fn ray_sphere(origin: Vec3, direction: Vec3, center: Vec3, radius: f32) -> Option<f32> {
    let offset = origin - center;
    let b = offset.dot(direction);
    let c = offset.length_squared() - radius * radius;
    let discriminant = b * b - c;
    if discriminant < 0.0 {
        return None;
    }
    let root = discriminant.sqrt();
    let mut distance = -b - root;
    if distance < 0.0 {
        distance = -b + root;
    }
    (distance >= 0.0).then_some(distance)
}

fn mob_hit_distance(
    mob: &Mob,
    transform: &Transform,
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
) -> Option<f32> {
    let mut closest: Option<f32> = None;
    for (local, radius) in mob.kind.hit_spheres() {
        let center = transform.translation + transform.rotation * local;
        if let Some(distance) = ray_sphere(origin, direction, center, radius)
            && distance <= max_distance
        {
            closest = Some(closest.map_or(distance, |best: f32| best.min(distance)));
        }
    }
    closest
}

#[allow(clippy::too_many_arguments)]
fn aim_and_attack(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    cfg: Res<SharedConfig>,
    pause: Res<PauseState>,
    crafting: Res<CraftingState>,
    localization: Res<Localization>,
    camera: Query<&Transform, With<Camera3d>>,
    mut mobs: Query<(Entity, &mut Mob, &Transform), Without<Camera3d>>,
    mut aim: ResMut<MobAim>,
    mut combat: ResMut<MobCombat>,
    mut inventory: ResMut<Inventory>,
    mut survival: ResMut<SurvivalState>,
    world: Res<VoxelWorld>,
    assets: Res<MobAssets>,
    mut commands: Commands,
) {
    aim.blocks_mining = false;
    let dt = time.delta_secs().min(0.1);
    combat.cooldown = (combat.cooldown - dt).max(0.0);

    if pause.open || crafting.is_menu_open() {
        return;
    }
    let Ok(camera) = camera.single() else {
        return;
    };

    let origin = camera.translation;
    let direction = camera.forward().as_vec3();
    let reach = cfg.0.mining.max_distance;
    let block_distance = voxel_raycast_hit(&world, &cfg.0, origin, direction, reach)
        .map(|hit| hit.distance)
        .unwrap_or(f32::INFINITY);

    let mut target: Option<(Entity, f32, Vec3)> = None;
    for (entity, mob, transform) in &mut mobs {
        if mob.health <= 0.0 {
            continue;
        }
        let Some(distance) = mob_hit_distance(&mob, transform, origin, direction, reach) else {
            continue;
        };
        if distance > block_distance {
            continue;
        }
        let replace = target.is_none_or(|(_, best, _)| distance < best);
        if replace {
            target = Some((entity, distance, transform.translation));
        }
    }

    let Some((entity, distance, feet)) = target else {
        return;
    };
    // A living animal under the crosshair always takes priority over the
    // block behind it, even while the attack is on cooldown.
    aim.blocks_mining = true;

    if !mouse.pressed(MouseButton::Left) || combat.cooldown > 0.0 {
        return;
    }
    let Ok((_, mut mob, transform)) = mobs.get_mut(entity) else {
        return;
    };
    combat.cooldown = 0.32;

    let hit_point = origin + direction * distance;
    spawn_puff(&mut commands, &assets, hit_point, HIT_PUFFS);
    mob.health -= cfg.0.mobs.attack_damage;
    start_flee(&mut mob, transform.translation, camera.translation);

    if mob.health > 0.0 {
        return;
    }

    spawn_puff(
        &mut commands,
        &assets,
        feet + Vec3::Y * mob.kind.collision_height() * 0.55,
        ANIMAL_LIFETIME_PUFFS,
    );
    commands.entity(entity).despawn();

    let loot = mob.kind.loot();
    let left = inventory.add("raw_meat", loot, &cfg.0);
    let gained = loot - left;
    if left == 0 {
        let animal = localization.tr(mob.kind.name_key());
        survival.notify(tr_args(
            localization.language,
            "{animal}: raw meat +{count}",
            &[
                ("animal", animal.to_string()),
                ("count", gained.to_string()),
            ],
        ));
    } else {
        survival.notify(localization.tr("The pack is full. The meat was lost."));
    }
}

pub struct MobPlugin;

impl Plugin for MobPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MobAim>()
            .init_resource::<MobSpawner>()
            .init_resource::<MobCombat>()
            .add_systems(Startup, setup_mob_assets)
            .add_systems(
                Update,
                (
                    spawn_mobs,
                    despawn_mobs,
                    move_mobs,
                    animate_mob_bodies,
                    animate_mob_legs,
                    update_mob_puffs,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                aim_and_attack.before(MiningSet).after(animate_mob_legs),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel::test_world;

    fn cfg() -> std::sync::Arc<GameConfig> {
        GameConfig::load("assets/config.toml")
    }

    #[test]
    fn ray_sphere_reports_the_entry_distance() {
        let hit = ray_sphere(Vec3::ZERO, Vec3::X, Vec3::new(5.0, 0.0, 0.0), 1.0);
        assert!((hit.unwrap() - 4.0).abs() < 1e-5);

        assert!(ray_sphere(Vec3::ZERO, Vec3::NEG_X, Vec3::new(5.0, 0.0, 0.0), 1.0).is_none());
    }

    #[test]
    fn animals_find_grass_and_reject_stone() {
        let cfg = cfg();
        let mut world = test_world(&cfg, -1);
        assert!(find_spawn_ground(&world, &cfg, 0.5, 0.5, 2.0, -2.0, MobKind::Cow).is_none());

        world.set_voxel(&cfg, IVec3::new(0, -1, 0), VoxelType::Grass);
        let feet = find_spawn_ground(&world, &cfg, 0.05, 0.05, 2.0, -2.0, MobKind::Cow)
            .expect("grass should support a cow");
        // Spawned feet sit just above the ground block, within the first voxel.
        assert!(
            (0.0..cfg.world.voxel_size).contains(&feet.y),
            "feet ended at {}",
            feet.y
        );
    }

    #[test]
    fn animal_bodies_rest_on_the_floor() {
        let cfg = cfg();
        let world = test_world(&cfg, -1);
        let radius = MobKind::Cow.collision_radius();
        let height = MobKind::Cow.collision_height();

        assert!(!mob_collides(
            &world,
            &cfg,
            Vec3::ZERO,
            radius,
            height,
            0.01
        ));
        assert!(mob_collides(
            &world,
            &cfg,
            Vec3::new(0.0, -0.03, 0.0),
            radius,
            height,
            0.0
        ));
    }
}
