//! Dark-fantasy presentation: distance fog is configured in [`crate::world`],
//! while this module owns drifting ambient motes, mist banks, campfire flames
//! and the procedural ambient/fire audio.

use std::{collections::HashMap, f32::consts::TAU, sync::Arc};

use bevy::{
    asset::RenderAssetUsages,
    audio::Volume,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::{
    config::{GameConfig, SharedConfig},
    survival::CampfireState,
};

const SOFT_TEXTURE_SIZE: u32 = 64;
const AMBIENT_SECONDS: f32 = 12.0;
const FIRE_SECONDS: f32 = 6.0;
const AUDIO_SAMPLE_RATE: u32 = 22_050;
const AMBIENT_BOX: Vec3 = Vec3::new(22.0, 9.0, 22.0);

#[derive(Clone, Copy, PartialEq, Eq)]
enum AmbientKind {
    Ash,
    Ember,
    Mist,
}

#[derive(Component)]
struct AmbientParticle {
    kind: AmbientKind,
    position: Vec3,
    drift: Vec3,
    phase: f32,
    size: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FireKind {
    Flame,
    Ember,
    Smoke,
}

#[derive(Component)]
struct FireParticle {
    kind: FireKind,
    phase: f32,
    speed: f32,
    radius: f32,
    size: f32,
}

#[derive(Resource)]
struct AtmosphereVisuals {
    mesh: Handle<Mesh>,
    flame: Handle<StandardMaterial>,
    fire_ember: Handle<StandardMaterial>,
    smoke: Handle<StandardMaterial>,
    fire_audio: Handle<AudioSource>,
}

#[derive(Resource, Default)]
struct FireEffects {
    particles: HashMap<IVec3, Vec<Entity>>,
    audio: HashMap<IVec3, Entity>,
}

fn setup_atmosphere(
    mut commands: Commands,
    cfg: Res<SharedConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut audio: ResMut<Assets<AudioSource>>,
) {
    let atmosphere = &cfg.0.atmosphere;
    if !atmosphere.enabled {
        return;
    }

    let texture = images.add(soft_circle_texture(SOFT_TEXTURE_SIZE));
    let mesh = meshes.add(Rectangle::new(1.0, 1.0));

    let ash = materials.add(StandardMaterial {
        base_color: Color::srgba(0.57, 0.59, 0.64, 0.55),
        base_color_texture: Some(texture.clone()),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let ember = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.42, 0.12),
        base_color_texture: Some(texture.clone()),
        emissive: LinearRgba::rgb(3.0, 0.7, 0.08),
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let mist = materials.add(StandardMaterial {
        base_color: Color::srgba(0.20, 0.22, 0.27, 0.16),
        base_color_texture: Some(texture.clone()),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let flame = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.52, 0.12, 0.92),
        base_color_texture: Some(texture.clone()),
        emissive: LinearRgba::rgb(9.0, 2.4, 0.35),
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let fire_ember = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.30, 0.05, 0.9),
        base_color_texture: Some(texture.clone()),
        emissive: LinearRgba::rgb(12.0, 2.2, 0.1),
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let smoke = materials.add(StandardMaterial {
        base_color: Color::srgba(0.09, 0.09, 0.11, 0.42),
        base_color_texture: Some(texture),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        double_sided: true,
        cull_mode: None,
        ..default()
    });

    let ambient_audio = audio.add(AudioSource {
        bytes: Arc::from(ambient_wav(cfg.0.world.seed)),
    });
    let fire_audio = audio.add(AudioSource {
        bytes: Arc::from(fire_wav(cfg.0.world.seed)),
    });

    commands.spawn((
        AudioPlayer(ambient_audio.clone()),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(atmosphere.ambient_volume)),
        Transform::IDENTITY,
    ));

    spawn_ambient_particles(&mut commands, &cfg.0, &mesh, &ash, &ember, &mist);

    commands.insert_resource(AtmosphereVisuals {
        mesh,
        flame,
        fire_ember,
        smoke,
        fire_audio,
    });
}

fn spawn_ambient_particles(
    commands: &mut Commands,
    cfg: &GameConfig,
    mesh: &Handle<Mesh>,
    ash: &Handle<StandardMaterial>,
    ember: &Handle<StandardMaterial>,
    mist: &Handle<StandardMaterial>,
) {
    let atmosphere = &cfg.atmosphere;
    let base = Vec3::new(cfg.player.spawn_x, 0.0, cfg.player.spawn_z);
    let mut rng = AudioRng::new(cfg.world.seed as u64 ^ 0x51ED_270B_77C1_9A31);

    for index in 0..atmosphere.motes {
        let kind = if index % 5 == 0 {
            AmbientKind::Ember
        } else {
            AmbientKind::Ash
        };
        let position = base
            + Vec3::new(
                rng.range(-AMBIENT_BOX.x, AMBIENT_BOX.x),
                rng.range(0.4, AMBIENT_BOX.y),
                rng.range(-AMBIENT_BOX.z, AMBIENT_BOX.z),
            );
        let drift = match kind {
            AmbientKind::Ash => Vec3::new(
                rng.range(-0.35, 0.35),
                rng.range(-0.22, -0.07),
                rng.range(-0.35, 0.35),
            ),
            AmbientKind::Ember => Vec3::new(
                rng.range(-0.18, 0.18),
                rng.range(0.16, 0.45),
                rng.range(-0.18, 0.18),
            ),
            AmbientKind::Mist => Vec3::ZERO,
        };
        let size = match kind {
            AmbientKind::Ash => rng.range(0.035, 0.075),
            AmbientKind::Ember => rng.range(0.045, 0.095),
            AmbientKind::Mist => rng.range(4.5, 9.5),
        };
        let phase = rng.range(0.0, TAU);
        let material = match kind {
            AmbientKind::Ash => ash,
            AmbientKind::Ember => ember,
            AmbientKind::Mist => mist,
        };

        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(position),
            AmbientParticle {
                kind,
                position,
                drift,
                phase,
                size,
            },
        ));
    }

    for _ in 0..atmosphere.fog_banks {
        let position = base
            + Vec3::new(
                rng.range(-30.0, 30.0),
                rng.range(0.3, 2.4),
                rng.range(-30.0, 30.0),
            );
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mist.clone()),
            Transform::from_translation(position),
            AmbientParticle {
                kind: AmbientKind::Mist,
                position,
                drift: Vec3::new(
                    rng.range(-0.18, 0.18),
                    rng.range(-0.01, 0.02),
                    rng.range(-0.18, 0.18),
                ),
                phase: rng.range(0.0, TAU),
                size: rng.range(4.5, 9.5),
            },
        ));
    }
}

fn attach_audio_listener(mut commands: Commands, cameras: Query<Entity, With<Camera3d>>) {
    for camera in &cameras {
        commands.entity(camera).insert(SpatialListener::default());
    }
}

fn update_ambient_particles(
    time: Res<Time>,
    cfg: Res<SharedConfig>,
    visuals: Option<Res<AtmosphereVisuals>>,
    camera: Query<&Transform, (With<Camera3d>, Without<AmbientParticle>)>,
    mut particles: Query<(&mut Transform, &mut AmbientParticle), Without<Camera3d>>,
) {
    let Some(_visuals) = visuals else {
        return;
    };
    let Ok(camera) = camera.single() else {
        return;
    };
    let dt = time.delta_secs().min(0.1);
    let t = time.elapsed_secs();
    let feet = camera.translation - Vec3::Y * cfg.0.player.eye_height;

    for (mut transform, mut particle) in &mut particles {
        let drift = particle.drift;
        particle.position += drift * dt;

        let (center, half) = match particle.kind {
            AmbientKind::Ash | AmbientKind::Ember => (feet + Vec3::Y * 4.0, AMBIENT_BOX),
            AmbientKind::Mist => (feet + Vec3::Y * 1.1, Vec3::new(30.0, 2.8, 30.0)),
        };

        let mut relative = particle.position - center;
        for axis in 0..3 {
            if relative[axis] > half[axis] {
                particle.position[axis] -= half[axis] * 2.0;
            } else if relative[axis] < -half[axis] {
                particle.position[axis] += half[axis] * 2.0;
            }
        }
        relative = particle.position - center;

        let sway = match particle.kind {
            AmbientKind::Mist => Vec3::new(
                (t * 0.05 + particle.phase).sin() * 0.6,
                (t * 0.03 + particle.phase).cos() * 0.15,
                (t * 0.04 + particle.phase).cos() * 0.6,
            ),
            _ => Vec3::new(
                (t * 0.6 + particle.phase).sin() * 0.12,
                (t * 0.45 + particle.phase * 1.7).cos() * 0.08,
                (t * 0.5 + particle.phase).cos() * 0.12,
            ),
        };

        transform.translation = particle.position + sway;
        transform.rotation = camera.rotation * Quat::from_rotation_z(particle.phase + t * 0.05);
        let pulse = 0.85 + 0.15 * (t * 1.2 + particle.phase).sin();
        let grow = if particle.kind == AmbientKind::Mist {
            1.0 + relative.y.abs() * 0.04
        } else {
            pulse
        };
        transform.scale = Vec3::splat(particle.size * grow);
    }
}

fn sync_fire_effects(
    mut commands: Commands,
    time: Res<Time>,
    cfg: Res<SharedConfig>,
    campfires: Res<CampfireState>,
    visuals: Option<Res<AtmosphereVisuals>>,
    mut effects: ResMut<FireEffects>,
    camera: Query<&Transform, (With<Camera3d>, Without<FireParticle>)>,
    mut particles: Query<(&mut Transform, &FireParticle), Without<Camera3d>>,
) {
    let Some(visuals) = visuals else {
        return;
    };
    let Some(camera) = camera.iter().next() else {
        return;
    };

    let active: std::collections::HashSet<IVec3> = campfires.fires.keys().copied().collect();
    let stale: Vec<IVec3> = effects
        .particles
        .keys()
        .filter(|base| !active.contains(base))
        .copied()
        .collect();
    for base in stale {
        if let Some(entities) = effects.particles.remove(&base) {
            for entity in entities {
                commands.entity(entity).despawn();
            }
        }
        if let Some(entity) = effects.audio.remove(&base) {
            commands.entity(entity).despawn();
        }
    }

    let t = time.elapsed_secs();
    for (&base, fire) in &campfires.fires {
        if !effects.particles.contains_key(&base) {
            let count = cfg.0.atmosphere.fire_particles;
            let flames = count.div_ceil(2);
            let embers = count / 4;
            let mut entities = Vec::with_capacity(count);
            let mut rng = AudioRng::new(fire_rng_seed(cfg.0.world.seed, base));

            for index in 0..count {
                let kind = if index < flames {
                    FireKind::Flame
                } else if index < flames + embers {
                    FireKind::Ember
                } else {
                    FireKind::Smoke
                };
                let phase = rng.range(0.0, 1.0);
                let speed = match kind {
                    FireKind::Flame => rng.range(1.4, 2.6),
                    FireKind::Ember => rng.range(0.45, 0.9),
                    FireKind::Smoke => rng.range(0.18, 0.36),
                };
                let radius = match kind {
                    FireKind::Flame => rng.range(0.05, 0.28),
                    FireKind::Ember => rng.range(0.12, 0.5),
                    FireKind::Smoke => rng.range(0.12, 0.42),
                };
                let size = match kind {
                    FireKind::Flame => rng.range(0.22, 0.48),
                    FireKind::Ember => rng.range(0.035, 0.075),
                    FireKind::Smoke => rng.range(0.4, 0.9),
                };
                let material = match kind {
                    FireKind::Flame => visuals.flame.clone(),
                    FireKind::Ember => visuals.fire_ember.clone(),
                    FireKind::Smoke => visuals.smoke.clone(),
                };
                let entity = commands
                    .spawn((
                        Mesh3d(visuals.mesh.clone()),
                        MeshMaterial3d(material),
                        Transform::from_translation(fire.center),
                        FireParticle {
                            kind,
                            phase,
                            speed,
                            radius,
                            size,
                        },
                    ))
                    .id();
                entities.push(entity);
            }
            effects.particles.insert(base, entities);

            let audio = commands
                .spawn((
                    AudioPlayer(visuals.fire_audio.clone()),
                    PlaybackSettings::LOOP
                        .with_spatial(true)
                        .with_volume(Volume::Linear(cfg.0.atmosphere.fire_volume)),
                    Transform::from_translation(fire.center + Vec3::Y * 0.25),
                ))
                .id();
            effects.audio.insert(base, audio);
        }

        if let Some(entities) = effects.particles.get(&base) {
            for &entity in entities {
                let Ok((mut transform, particle)) = particles.get_mut(entity) else {
                    continue;
                };
                let cycle = (t * particle.speed + particle.phase).fract();
                let angle = particle.phase * TAU + t * 1.6;
                let spread = particle.radius * (1.0 - cycle * 0.55);
                let flicker = 0.8 + 0.2 * (t * 11.0 + particle.phase * 9.0).sin();

                transform.translation = fire.center
                    + Vec3::new(
                        angle.cos() * spread,
                        match particle.kind {
                            FireKind::Flame => 0.06 + cycle * 1.15,
                            FireKind::Ember => 0.25 + cycle * 2.0,
                            FireKind::Smoke => 0.55 + cycle * 2.8,
                        },
                        angle.sin() * spread,
                    );
                transform.rotation = camera.rotation * Quat::from_rotation_z(particle.phase * TAU);
                let scale = match particle.kind {
                    FireKind::Flame => particle.size * (1.15 - cycle * 0.55) * flicker,
                    FireKind::Ember => particle.size * (0.75 + 0.35 * flicker),
                    FireKind::Smoke => particle.size * (0.7 + cycle * 1.6),
                };
                transform.scale = Vec3::splat(scale);
            }
        }
    }
}

fn fire_rng_seed(world_seed: u32, base: IVec3) -> u64 {
    let mut seed = world_seed as u64 ^ 0xF17E_5A6D_3C21_98B7;
    seed ^= (base.x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    seed ^= (base.y as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    seed ^= (base.z as i64 as u64).wrapping_mul(0x1656_67B1_9E37_79F9);
    seed
}

fn soft_circle_texture(size: u32) -> Image {
    let mut data = vec![0u8; (size * size * 4) as usize];
    let center = (size as f32 - 1.0) * 0.5;
    let radius = size as f32 * 0.5;
    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 - center) / radius;
            let dy = (y as f32 - center) / radius;
            let distance = (dx * dx + dy * dy).sqrt().clamp(0.0, 1.0);
            let alpha = (1.0 - distance).powf(1.7);
            let index = ((y * size + x) * 4) as usize;
            data[index] = 255;
            data[index + 1] = 255;
            data[index + 2] = 255;
            data[index + 3] = (alpha * 255.0).round() as u8;
        }
    }

    let mut image = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

struct AudioRng(u64);

impl AudioRng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) as u32
    }

    fn range(&mut self, min: f32, max: f32) -> f32 {
        min + (self.next() as f32 / u32::MAX as f32) * (max - min)
    }

    fn below(&mut self, bound: u32) -> u32 {
        self.next() % bound
    }
}

fn ambient_wav(seed: u32) -> Vec<u8> {
    wav_from_samples(&ambient_samples(seed as u64), AUDIO_SAMPLE_RATE)
}

fn fire_wav(seed: u32) -> Vec<u8> {
    wav_from_samples(&fire_samples(seed as u64), AUDIO_SAMPLE_RATE)
}

/// A slowly breathing wind bed and a low drone. Every partial completes an
/// integer number of cycles inside the loop, so it repeats without a click.
fn ambient_samples(seed: u64) -> Vec<f32> {
    let n = (AMBIENT_SECONDS * AUDIO_SAMPLE_RATE as f32) as usize;
    let mut rng = AudioRng::new(seed ^ 0xA12F_5D77_C091_4E63);
    let mut samples = vec![0.0f32; n];

    for (frequency, amplitude) in [
        (41.0f32, 0.16f32),
        (55.0, 0.12),
        (82.5, 0.075),
        (110.0, 0.045),
        (164.0, 0.024),
    ] {
        let cycles = (frequency * AMBIENT_SECONDS).round().max(1.0);
        let phase = rng.range(0.0, TAU);
        let lfo_cycles = rng.below(4) + 1;
        let lfo_phase = rng.range(0.0, TAU);
        for (index, sample) in samples.iter_mut().enumerate() {
            let angle = TAU * cycles * index as f32 / n as f32;
            let lfo =
                0.65 + 0.35 * (TAU * lfo_cycles as f32 * index as f32 / n as f32 + lfo_phase).sin();
            *sample += angle.sin().mul_add(amplitude * lfo, 0.0);
            *sample += (angle + phase).sin() * amplitude * lfo * 0.35;
        }
    }

    // Broad, filtered wind: a dense bank of periodic partials with random
    // phases. Higher partials are quieter, which gives a soft roaring hiss.
    for _ in 0..64 {
        let cycles = 180.0 + rng.below(5_400) as f32;
        let frequency = cycles / AMBIENT_SECONDS;
        let amplitude = 0.055 / (frequency.sqrt());
        let phase = rng.range(0.0, TAU);
        let lfo_cycles = 1 + rng.below(5);
        let lfo_phase = rng.range(0.0, TAU);
        for (index, sample) in samples.iter_mut().enumerate() {
            let time = index as f32 / n as f32;
            let lfo = 0.35
                + 0.65
                    * (TAU * lfo_cycles as f32 * time + lfo_phase)
                        .sin()
                        .mul_add(0.5, 0.5);
            *sample += (TAU * cycles * time + phase).sin() * amplitude * lfo;
        }
    }

    normalize(&mut samples, 0.72);
    samples
}

/// Low fire rumble plus sparse crackles. Crackle tails wrap around the loop.
fn fire_samples(seed: u64) -> Vec<f32> {
    let n = (FIRE_SECONDS * AUDIO_SAMPLE_RATE as f32) as usize;
    let mut rng = AudioRng::new(seed ^ 0x7C91_2B44_D6E8_3A17);
    let mut samples = vec![0.0f32; n];

    for (frequency, amplitude) in [(47.0f32, 0.11f32), (73.0, 0.07), (121.0, 0.035)] {
        let cycles = (frequency * FIRE_SECONDS).round().max(1.0);
        let phase = rng.range(0.0, TAU);
        let lfo_cycles = 2 + rng.below(6);
        for (index, sample) in samples.iter_mut().enumerate() {
            let time = index as f32 / n as f32;
            let lfo = 0.55
                + 0.45
                    * (TAU * lfo_cycles as f32 * time + phase * 0.3)
                        .sin()
                        .mul_add(0.5, 0.5);
            *sample += (TAU * cycles * time + phase).sin() * amplitude * lfo;
        }
    }

    for _ in 0..140 {
        let start = rng.below(n as u32) as usize;
        let length = (AUDIO_SAMPLE_RATE as f32 * rng.range(0.012, 0.09)) as usize;
        let gain = rng.range(0.05, 0.5) * rng.range(0.2, 1.0);
        let decay = rng.range(18.0, 55.0);
        for offset in 0..length {
            let envelope = (-(offset as f32) / (length as f32) * decay).exp();
            let noise = rng.range(-1.0, 1.0);
            let index = (start + offset) % n;
            samples[index] += noise * envelope * gain;
        }
    }

    normalize(&mut samples, 0.78);
    samples
}

fn normalize(samples: &mut [f32], target_peak: f32) {
    let peak = samples
        .iter()
        .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
    if peak > 0.0001 {
        let gain = target_peak / peak;
        for sample in samples {
            *sample *= gain;
        }
    }
}

fn wav_from_samples(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut bytes = Vec::with_capacity(44 + data_len as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

pub struct AtmospherePlugin;

impl Plugin for AtmospherePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FireEffects>()
            .add_systems(Startup, setup_atmosphere)
            .add_systems(PostStartup, attach_audio_listener)
            .add_systems(
                Update,
                (update_ambient_particles, sync_fire_effects).chain(),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_texture_fades_outward() {
        let image = soft_circle_texture(32);
        let data = image.data.as_ref().expect("texture data");
        let center = ((16 * 32) + 16) * 4;
        assert!(data[center + 3] > 220);
        assert_eq!(data[3], 0, "fully transparent at the top-left corner");
    }

    #[test]
    fn wav_header_is_valid() {
        let bytes = wav_from_samples(&[0.0, 0.5, -0.5], 22_050);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[36..40], b"data");
        assert_eq!(bytes.len(), 44 + 6);
        assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), 6);
    }

    #[test]
    fn generated_audio_is_finite_and_repeatable() {
        let first = ambient_samples(7);
        let second = ambient_samples(7);
        assert_eq!(first.len(), second.len());
        assert!(first.iter().all(|sample| sample.is_finite()));
        assert_eq!(first, second);

        let fire = fire_samples(7);
        assert!(fire.iter().all(|sample| sample.is_finite()));
        assert!(fire.iter().any(|sample| sample.abs() > 0.1));
    }
}
