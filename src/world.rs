use std::f32::consts::TAU;

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    light::{
        Atmosphere, AtmosphereEnvironmentMapLight, Skybox, SunDisk, atmosphere::ScatteringMedium,
    },
    pbr::AtmosphereSettings,
    prelude::*,
    render::render_resource::{
        Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
    },
};

use crate::config::SharedConfig;

/// Tilt of the sun's orbit, in radians.
const ORBIT_TILT: f32 = 0.35;
const STAR_FACE_SIZE: u32 = 512;
const STAR_COUNT: usize = 6_000;

const DAY_SUN: [f32; 3] = [1.0, 0.88, 0.74];
const SUNSET_SUN: [f32; 3] = [1.0, 0.36, 0.14];
const DAY_AMBIENT: [f32; 3] = [0.58, 0.64, 0.78];
const NIGHT_AMBIENT: [f32; 3] = [0.12, 0.16, 0.30];

/// Time of day as a fraction of a full cycle, in `0.0..1.0`.
///
/// `0.0` is midnight, `0.25` sunrise, `0.5` noon and `0.75` sunset.
#[derive(Resource)]
pub struct DayCycle {
    pub time_of_day: f32,
}

impl DayCycle {
    pub fn clock_label(&self) -> String {
        let hours = self.time_of_day.rem_euclid(1.0) * 24.0;
        let h = hours.floor() as u32;
        let m = ((hours - h as f32) * 60.0).floor() as u32;
        format!("{h:02}:{m:02}")
    }
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Celestial {
    Sun,
    Moon,
}

fn setup_sky(
    mut commands: Commands,
    cfg: Res<SharedConfig>,
    mut mediums: ResMut<Assets<ScatteringMedium>>,
) {
    let medium = mediums.add(ScatteringMedium::earth(256, 256));
    commands.spawn(Atmosphere::earth(medium));
    commands.insert_resource(DayCycle {
        time_of_day: (cfg.0.sky.start_time_hours / 24.0).rem_euclid(1.0),
    });

    commands.spawn((
        Celestial::Sun,
        DirectionalLight {
            shadow_maps_enabled: true,
            illuminance: cfg.0.world.light_illuminance,
            ..default()
        },
        SunDisk {
            angular_size: 0.018,
            intensity: 1.4,
        },
        Transform::IDENTITY,
    ));

    commands.spawn((
        Celestial::Moon,
        DirectionalLight {
            shadow_maps_enabled: false,
            illuminance: 0.0,
            color: Color::srgb(0.62, 0.72, 1.0),
            ..default()
        },
        SunDisk {
            angular_size: 0.024,
            intensity: 0.9,
        },
        Transform::IDENTITY,
    ));
}

/// Attaches the atmospheric sky, the procedural stars and the ambient sky
/// light to the player camera. Runs after all startup systems so the camera
/// and the `Atmosphere` entity both exist.
fn attach_sky(
    mut commands: Commands,
    cfg: Res<SharedConfig>,
    mut images: ResMut<Assets<Image>>,
    cameras: Query<Entity, With<Camera3d>>,
) {
    let stars = images.add(make_star_cubemap(
        STAR_FACE_SIZE,
        STAR_COUNT,
        cfg.0.world.seed as u64,
    ));

    for camera in &cameras {
        commands.entity(camera).insert((
            AtmosphereSettings::default(),
            AtmosphereEnvironmentMapLight::default(),
            Skybox {
                image: Some(stars.clone()),
                brightness: cfg.0.sky.star_brightness,
                rotation: Quat::IDENTITY,
            },
        ));

        if cfg.0.atmosphere.enabled {
            let fog = &cfg.0.atmosphere;
            commands.entity(camera).insert(DistanceFog {
                color: Color::srgb(
                    fog.fog_night_color[0],
                    fog.fog_night_color[1],
                    fog.fog_night_color[2],
                ),
                falloff: FogFalloff::from_visibility_squared(fog.fog_visibility),
                ..default()
            });
        }
    }
}

fn advance_day_cycle(time: Res<Time>, cfg: Res<SharedConfig>, mut cycle: ResMut<DayCycle>) {
    let length = cfg.0.sky.day_length_seconds;
    if length > 0.0 {
        cycle.time_of_day = (cycle.time_of_day + time.delta_secs() / length).rem_euclid(1.0);
    }
}

fn update_sky(
    cfg: Res<SharedConfig>,
    cycle: Res<DayCycle>,
    mut celestial: Query<(&Celestial, &mut DirectionalLight, &mut Transform)>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut skyboxes: Query<&mut Skybox>,
    mut fogs: Query<&mut DistanceFog>,
) {
    let sun_dir = sun_direction(cycle.time_of_day);
    let elevation = sun_dir.y.clamp(-1.0, 1.0);
    let day = smoothstep(-0.02, 0.10, elevation);
    let twilight = (1.0 - (elevation / 0.25).abs()).clamp(0.0, 1.0);

    let sun_rotation = Quat::from_rotation_arc(Vec3::NEG_Z, -sun_dir);
    let moon_rotation = Quat::from_rotation_arc(Vec3::NEG_Z, sun_dir);
    let sun_color = mix_color(DAY_SUN, SUNSET_SUN, twilight);
    let moon_up = smoothstep(-0.02, 0.10, -elevation);

    for (kind, mut light, mut transform) in &mut celestial {
        match kind {
            Celestial::Sun => {
                light.color = sun_color;
                light.illuminance = cfg.0.world.light_illuminance * day;
                light.shadow_maps_enabled = day > 0.02;
                transform.rotation = sun_rotation;
            }
            Celestial::Moon => {
                light.illuminance = cfg.0.sky.moon_illuminance * moon_up;
                light.shadow_maps_enabled = false;
                transform.rotation = moon_rotation;
            }
        }
    }

    ambient.color = mix_color(NIGHT_AMBIENT, DAY_AMBIENT, day);
    ambient.brightness =
        cfg.0.sky.ambient_night + (cfg.0.sky.ambient_day - cfg.0.sky.ambient_night) * day;

    let rotation = star_rotation(cycle.time_of_day);
    for mut skybox in &mut skyboxes {
        skybox.rotation = rotation;
    }

    if cfg.0.atmosphere.enabled {
        let atmosphere = &cfg.0.atmosphere;
        let fog_color = mix_color(atmosphere.fog_night_color, atmosphere.fog_day_color, day);
        // Night fog closes in around the player; daylight opens the view.
        let visibility = atmosphere.fog_visibility * (0.72 + 0.28 * day);
        for mut fog in &mut fogs {
            fog.color = fog_color;
            fog.falloff = FogFalloff::from_visibility_squared(visibility);
        }
    }
}

/// Direction from the world towards the sun. Time `0.25` is sunrise, `0.5` is
/// noon, `0.75` is sunset and `0.0` is midnight.
pub fn sun_direction(time_of_day: f32) -> Vec3 {
    let angle = (time_of_day.rem_euclid(1.0) - 0.25) * TAU;
    (Quat::from_rotation_x(ORBIT_TILT) * Vec3::new(angle.cos(), angle.sin(), 0.0)).normalize()
}

/// Orientation of the star field. Stars turn around the same axis as the sun.
fn star_rotation(time_of_day: f32) -> Quat {
    let angle = (time_of_day.rem_euclid(1.0) - 0.25) * TAU;
    let axis = Quat::from_rotation_x(ORBIT_TILT) * Vec3::Z;
    Quat::from_axis_angle(axis, angle)
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < f32::EPSILON {
        return if x < edge0 { 0.0 } else { 1.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix_color(a: [f32; 3], b: [f32; 3], t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::srgb(
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    )
}

/// Deterministic star field generator. The same world seed always produces
/// the same sky.
struct StarRng(u64);

impl StarRng {
    fn new(seed: u64) -> Self {
        Self(seed ^ 0x6A09_E667_F3BC_C909)
    }

    fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) as u32
    }

    fn below(&mut self, bound: u32) -> u32 {
        self.next_u32() % bound
    }

    fn unit(&mut self) -> f32 {
        self.next_u32() as f32 / u32::MAX as f32
    }
}

fn make_star_cubemap(size: u32, star_count: usize, seed: u64) -> Image {
    let mut data = vec![0u8; (size * size * 4 * 6) as usize];
    for pixel in data.chunks_exact_mut(4) {
        pixel[3] = 255;
    }

    if size >= 3 {
        let mut rng = StarRng::new(seed);
        for _ in 0..star_count {
            let face = rng.below(6);
            let x = 1 + rng.below(size - 2);
            let y = 1 + rng.below(size - 2);
            let brightness = 0.18 + rng.unit().powf(2.2) * 0.82;
            let warmth = rng.unit();
            let color = if warmth < 0.18 {
                [1.0, 0.84, 0.62]
            } else if warmth < 0.34 {
                [0.72, 0.84, 1.0]
            } else {
                [1.0, 1.0, 1.0]
            };

            set_star_pixel(&mut data, size, face, x, y, color, brightness);
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let nx = (x as i32 + dx) as u32;
                let ny = (y as i32 + dy) as u32;
                set_star_pixel(&mut data, size, face, nx, ny, color, brightness * 0.22);
            }
        }
    }

    let mut image = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    image
}

fn set_star_pixel(
    data: &mut [u8],
    size: u32,
    face: u32,
    x: u32,
    y: u32,
    color: [f32; 3],
    brightness: f32,
) {
    if x >= size || y >= size {
        return;
    }
    let index = (((face * size + y) * size + x) * 4) as usize;
    for (channel, value) in color.iter().enumerate() {
        let byte = (value * brightness * 255.0).clamp(0.0, 255.0) as u8;
        data[index + channel] = data[index + channel].max(byte);
    }
}

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_sky)
            .add_systems(PostStartup, attach_sky)
            .add_systems(Update, (advance_day_cycle, update_sky).chain());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sun_rises_at_six_and_sets_at_eighteen() {
        let sunrise = sun_direction(0.25);
        let noon = sun_direction(0.5);
        let sunset = sun_direction(0.75);
        let midnight = sun_direction(0.0);

        assert!(sunrise.y.abs() < 1e-5);
        assert!(sunrise.x > 0.99);
        assert!(noon.y > 0.9);
        assert!(sunset.y.abs() < 1e-5);
        assert!(sunset.x < -0.99);
        assert!(midnight.y < -0.9);
    }

    #[test]
    fn clock_label_wraps_midnight() {
        let cycle = DayCycle { time_of_day: 0.0 };
        assert_eq!(cycle.clock_label(), "00:00");

        let cycle = DayCycle {
            time_of_day: 18.5 / 24.0,
        };
        assert_eq!(cycle.clock_label(), "18:30");
    }

    #[test]
    fn star_cubemap_has_six_faces() {
        let image = make_star_cubemap(32, 64, 67);

        assert_eq!(image.texture_descriptor.size.depth_or_array_layers, 6);
        assert_eq!(
            image.texture_view_descriptor.as_ref().unwrap().dimension,
            Some(TextureViewDimension::Cube)
        );
        assert_eq!(image.data.as_ref().unwrap().len(), 32 * 32 * 4 * 6);
        assert!(
            image
                .data
                .as_ref()
                .unwrap()
                .chunks_exact(4)
                .any(|p| p[0] > 0)
        );
    }

    #[test]
    fn star_field_is_deterministic() {
        let first = make_star_cubemap(16, 32, 42);
        let second = make_star_cubemap(16, 32, 42);
        let other = make_star_cubemap(16, 32, 43);

        assert_eq!(first.data, second.data);
        assert_ne!(first.data, other.data);
    }

    #[test]
    fn smoothstep_stays_in_range() {
        assert_eq!(smoothstep(0.0, 1.0, -1.0), 0.0);
        assert_eq!(smoothstep(0.0, 1.0, 2.0), 1.0);
        assert!((smoothstep(0.0, 1.0, 0.5) - 0.5).abs() < 1e-6);
    }
}
