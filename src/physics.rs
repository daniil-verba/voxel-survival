use bevy::prelude::*;

use crate::{
    config::{GameConfig, VoxelType},
    voxel::{VoxelWorld, world_voxel_at},
};

/// Vertical motion state of the player character.
#[derive(Resource, Default)]
pub struct PlayerMotion {
    pub vertical_velocity: f32,
    pub grounded: bool,
}

/// Returns true when the player's axis-aligned body overlaps a solid voxel.
///
/// `bottom_inset` lifts the lower edge of the body slightly. Horizontal movement
/// uses a small inset so standing exactly on the ground does not block walking,
/// while vertical movement uses the full body.
pub fn body_collides(world: &VoxelWorld, cfg: &GameConfig, eye: Vec3, bottom_inset: f32) -> bool {
    let p = &cfg.player;
    let feet = eye.y - p.eye_height;
    let min = Vec3::new(
        eye.x - p.player_radius,
        feet + bottom_inset,
        eye.z - p.player_radius,
    );
    let max = Vec3::new(
        eye.x + p.player_radius,
        feet + p.player_height,
        eye.z + p.player_radius,
    );
    aabb_collides(cfg, min, max, |voxel| {
        if !world.is_voxel_loaded(cfg, voxel) {
            return true;
        }
        !matches!(world_voxel_at(world, cfg, voxel), VoxelType::Air)
    })
}

fn aabb_collides(cfg: &GameConfig, min: Vec3, max: Vec3, is_solid: impl Fn(IVec3) -> bool) -> bool {
    let vs = cfg.world.voxel_size;
    if vs <= 0.0 {
        return false;
    }

    let x0 = (min.x / vs).floor() as i32;
    let y0 = (min.y / vs).floor() as i32;
    let z0 = (min.z / vs).floor() as i32;
    let x1 = (max.x / vs).ceil() as i32 - 1;
    let y1 = (max.y / vs).ceil() as i32 - 1;
    let z1 = (max.z / vs).ceil() as i32 - 1;

    for y in y0..=y1 {
        for x in x0..=x1 {
            for z in z0..=z1 {
                if is_solid(IVec3::new(x, y, z)) {
                    return true;
                }
            }
        }
    }

    false
}

/// Moves the body horizontally in small steps and slides along obstacles.
///
/// Returns true when the body had to step up onto a low block.
pub fn move_horizontal(
    world: &VoxelWorld,
    cfg: &GameConfig,
    position: &mut Vec3,
    delta: Vec3,
    allow_step: bool,
) -> bool {
    let delta = Vec3::new(delta.x, 0.0, delta.z);
    if delta.length_squared() <= f32::EPSILON {
        return false;
    }

    let step_len = (cfg.world.voxel_size * 0.5).max(0.01);
    let steps = (delta.length() / step_len).ceil().max(1.0) as usize;
    let step = delta / steps as f32;
    let inset = (cfg.world.voxel_size * 0.1).max(0.001);
    let mut stepped = false;

    for _ in 0..steps {
        let candidate = *position + step;
        if !body_collides(world, cfg, candidate, inset) {
            *position = candidate;
            continue;
        }

        let mut lifted = false;
        if allow_step && cfg.player.step_height > 0.0 {
            let lift_steps = (cfg.player.step_height / step_len).ceil().max(1.0) as usize;
            let lift = Vec3::Y * (cfg.player.step_height / lift_steps as f32);
            let mut raised = *position;

            for _ in 0..lift_steps {
                let up = raised + lift;
                if body_collides(world, cfg, up, inset) {
                    break;
                }
                raised = up;

                let forward = raised + step;
                if !body_collides(world, cfg, forward, inset) {
                    *position = forward;
                    stepped = true;
                    lifted = true;
                    break;
                }
            }
        }

        if lifted {
            continue;
        }
        break;
    }

    stepped
}

/// Moves the body vertically in small steps. Returns true when blocked.
pub fn move_vertical(
    world: &VoxelWorld,
    cfg: &GameConfig,
    position: &mut Vec3,
    delta: f32,
) -> bool {
    if delta.abs() <= f32::EPSILON {
        return false;
    }

    let step_len = (cfg.world.voxel_size * 0.25).max(0.005);
    let steps = (delta.abs() / step_len).ceil().max(1.0) as usize;
    let step = delta / steps as f32;

    for _ in 0..steps {
        let mut candidate = *position;
        candidate.y += step;
        if body_collides(world, cfg, candidate, 0.0) {
            return true;
        }
        *position = candidate;
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel::test_world;

    fn cfg() -> std::sync::Arc<GameConfig> {
        GameConfig::load("assets/config.toml")
    }

    #[test]
    fn aabb_touching_the_floor_is_free() {
        let cfg = cfg();
        let min = Vec3::new(-0.3, 0.0, -0.3);
        let max = Vec3::new(0.3, 1.8, 0.3);

        assert!(!aabb_collides(&cfg, min, max, |voxel| voxel.y < 0));
    }

    #[test]
    fn aabb_penetrating_the_floor_collides() {
        let cfg = cfg();
        let min = Vec3::new(-0.3, -0.05, -0.3);
        let max = Vec3::new(0.3, 1.75, 0.3);

        assert!(aabb_collides(&cfg, min, max, |voxel| voxel.y < 0));
    }

    #[test]
    fn aabb_detects_walls() {
        let cfg = cfg();
        let min = Vec3::new(-0.3, 0.0, -0.3);
        let max = Vec3::new(0.3, 1.8, 0.3);

        assert!(aabb_collides(&cfg, min, max, |voxel| voxel.x == 2));
        assert!(!aabb_collides(&cfg, min, max, |voxel| voxel.x == 4));
    }

    #[test]
    fn falling_body_lands_on_the_floor() {
        let cfg = cfg();
        let world = test_world(&cfg, -1);
        let mut position = Vec3::new(0.5, 2.0, 0.5);
        let mut velocity = 0.0;
        let dt = 1.0 / 60.0;

        for _ in 0..300 {
            velocity = (velocity - cfg.player.gravity * dt).max(-cfg.player.max_fall_speed);
            if move_vertical(&world, &cfg, &mut position, velocity * dt) {
                velocity = 0.0;
            }
        }

        let feet = position.y - cfg.player.eye_height;
        assert!((0.0..=0.03).contains(&feet), "feet ended at {feet}");
    }

    #[test]
    fn horizontal_movement_stops_at_a_wall() {
        let cfg = cfg();
        let mut world = test_world(&cfg, -1);
        for y in 1..=20 {
            for z in 0..10 {
                world.set_voxel(&cfg, IVec3::new(10, y, z), VoxelType::Stone);
            }
        }
        let mut position = Vec3::new(0.5, cfg.player.eye_height, 0.5);

        let stepped = move_horizontal(&world, &cfg, &mut position, Vec3::new(1.0, 0.0, 0.0), false);

        assert!(!stepped);
        assert!(
            (position.x - 0.7).abs() < 1e-4,
            "body stopped at x={} instead of touching the wall",
            position.x
        );
    }

    #[test]
    fn low_blocks_are_stepped_over() {
        let cfg = cfg();
        let mut world = test_world(&cfg, -1);
        for z in 0..10 {
            world.set_voxel(&cfg, IVec3::new(8, 0, z), VoxelType::Stone);
        }
        let mut position = Vec3::new(0.4, cfg.player.eye_height, 0.5);

        let stepped = move_horizontal(&world, &cfg, &mut position, Vec3::new(1.0, 0.0, 0.0), true);

        let feet = position.y - cfg.player.eye_height;
        assert!(stepped);
        assert!(position.x > 0.9);
        assert!(
            (feet - cfg.world.voxel_size).abs() < 1e-4,
            "feet ended at {feet}, expected one voxel above the floor"
        );
    }
}
