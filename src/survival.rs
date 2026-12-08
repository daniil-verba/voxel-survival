use std::collections::{HashMap, HashSet};

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::{
    building::{BuildingState, PlacedStructure, for_each_shape_voxel, place_structure},
    config::{GameConfig, SharedConfig, VoxelType, parse_key_code, parse_mouse_button},
    crafting::{CraftingState, remove_structure_with_debris},
    game_menu::PauseState,
    i18n::{Language, Localization, item_name, tr, tr_args},
    mining::{DebrisAssets, Inventory, MiningOverlay, MiningSet, MiningTarget},
    voxel::{VoxelWorld, voxel_raycast_hit, world_voxel_at},
    world::{DayCycle, sun_direction},
};

/// Hunger, body temperature and fatigue. One global resource keeps the HUD,
/// the player controller and the campfire heat query in sync.
#[derive(Resource)]
pub struct SurvivalState {
    pub health: f32,
    pub hunger: f32,
    pub temperature: f32,
    pub fatigue: f32,
    pub near_fire: bool,
    pub starving: bool,
    pub status: String,
    pub status_timer: f32,
    pub respawn_requested: bool,
    last_position: Vec3,
    last_work_count: u32,
}

impl Default for SurvivalState {
    fn default() -> Self {
        Self {
            health: 100.0,
            hunger: 100.0,
            temperature: 20.0,
            fatigue: 0.0,
            near_fire: false,
            starving: false,
            status: String::new(),
            status_timer: 0.0,
            respawn_requested: false,
            last_position: Vec3::ZERO,
            last_work_count: 0,
        }
    }
}

impl SurvivalState {
    pub fn notify(&mut self, message: impl Into<String>) {
        self.status = message.into();
        self.status_timer = 3.0;
    }
}

/// Returns the movement multiplier caused by fatigue and starvation.
pub fn speed_multiplier(cfg: &GameConfig, state: &SurvivalState) -> f32 {
    if !cfg.needs.enabled {
        return 1.0;
    }

    let fatigue_fraction = (state.fatigue / cfg.needs.max_fatigue.max(1.0)).clamp(0.0, 1.0);
    let mut multiplier = 1.0 - cfg.needs.fatigue_speed_penalty * fatigue_fraction;
    if state.hunger <= 0.0 {
        multiplier *= 1.0 - cfg.needs.starving_speed_penalty;
    }
    multiplier.max(0.15)
}

pub fn can_sprint(cfg: &GameConfig, state: &SurvivalState) -> bool {
    cfg.needs.enabled && state.hunger > 0.0 && state.fatigue < cfg.needs.max_fatigue * 0.9
}

/// One burning campfire. The light entity is despawned when the fire dies or
/// when the player mines the campfire blocks.
pub struct Campfire {
    pub base: IVec3,
    pub size: IVec3,
    pub center: Vec3,
    pub fuel: f32,
    pub max_fuel: f32,
    pub light: Entity,
}

#[derive(Resource, Default)]
pub struct CampfireState {
    pub fires: HashMap<IVec3, Campfire>,
    pub cooldown: f32,
    pub release_required: bool,
}

impl CampfireState {
    /// Heat strength in `0..=1` at a world position.
    pub fn heat_at(&self, cfg: &GameConfig, position: Vec3) -> f32 {
        let radius = cfg.campfire.heat_radius;
        if radius <= 0.0 {
            return 0.0;
        }

        let mut heat = 0.0f32;
        for fire in self.fires.values() {
            let distance = position.distance(fire.center);
            if distance < radius {
                heat = heat.max(1.0 - distance / radius);
            }
        }
        heat
    }
}

const HUD_WIDTH: f32 = 188.0;

const HUD_AMBER: Color = Color::srgb(0.98, 0.72, 0.34);
const HUD_GREEN: Color = Color::srgb(0.55, 0.86, 0.52);
const HUD_YELLOW: Color = Color::srgb(1.0, 0.82, 0.34);
const HUD_RED: Color = Color::srgb(0.98, 0.38, 0.30);

#[derive(Component)]
struct SurvivalHudRoot;

#[derive(Component)]
struct SurvivalStatusText;

#[derive(Component)]
struct NeedBarFill {
    kind: NeedKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NeedKind {
    Health,
    Hunger,
    Warmth,
    Fatigue,
}

const ICON_HEART: &[&str] = &[
    "............",
    "..kk....kk..",
    ".kRRk..kRRk.",
    "kRhRRkkRRRRk",
    "kRhRRRRRRRRk",
    "kRRRRRRRRRRk",
    ".kRRRRRRRRk.",
    "..kRRRRRRk..",
    "...kRRRRk...",
    "....kRRk....",
    ".....kk.....",
    "............",
];

const ICON_DRUMSTICK: &[&str] = &[
    "............",
    "....kkkk....",
    "...kBBBBk...",
    "..kBhBBBBk..",
    "..kBhBBBBk..",
    "..kBBBBBBk..",
    "...kBBBBk...",
    "....kBBk....",
    "....kwWk....",
    "...kwWk.....",
    "..kwWk......",
    "..kkk.......",
];

const ICON_THERMOMETER: &[&str] = &[
    "....kk......",
    "...kRRk.....",
    "...kRRk.....",
    "...kRRk.....",
    "...kRRk.....",
    "...kRRk.....",
    "...kRRk.....",
    "..kkRRkk....",
    ".kRRRRRRk...",
    ".kRRRRRRk...",
    "..kRRRRk....",
    "...kkkk.....",
];

const ICON_LIGHTNING: &[&str] = &[
    ".....kkk....",
    "....kYYk....",
    "...kYYk.....",
    "..kYYk......",
    ".kYYYYkk....",
    ".kYYYYYYk...",
    "....kYYk....",
    "...kYYk.....",
    "..kYYk......",
    ".kYYk.......",
    ".kYk........",
    "..k.........",
];

/// Builds a crisp nearest-neighbour icon from a small character grid.
fn pixel_icon(images: &mut Assets<Image>, rows: &[&str]) -> Handle<Image> {
    let width = rows.first().map_or(0, |row| row.chars().count()) as u32;
    let height = rows.len() as u32;
    let mut data = Vec::with_capacity((width * height * 4) as usize);

    for row in rows {
        debug_assert_eq!(row.chars().count() as u32, width);
        for ch in row.chars() {
            let [r, g, b, a] = match ch {
                '.' => [0, 0, 0, 0],
                'k' => [24, 20, 18, 255],
                'B' => [196, 128, 64, 255],
                'b' => [150, 92, 45, 255],
                'h' => [236, 178, 100, 255],
                'W' => [255, 249, 230, 255],
                'w' => [210, 200, 172, 255],
                'R' => [242, 84, 66, 255],
                'r' => [176, 48, 42, 255],
                'Y' => [255, 226, 84, 255],
                'y' => [212, 164, 40, 255],
                _ => [255, 0, 255, 255],
            };
            data.extend_from_slice(&[r, g, b, a]);
        }
    }

    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    images.add(image)
}

fn hud_text(text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        TextShadow {
            offset: Vec2::new(1.0, 1.0),
            color: Color::srgba(0.0, 0.0, 0.0, 0.85),
        },
    )
}

fn spawn_hud_bar(parent: &mut ChildSpawnerCommands, kind: NeedKind) {
    parent
        .spawn((
            Node {
                flex_grow: 1.0,
                flex_basis: Val::Px(0.0),
                min_width: Val::Px(0.0),
                height: Val::Px(9.0),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.018, 0.015, 0.95)),
            BorderColor::all(Color::srgba(0.0, 0.0, 0.0, 0.85)),
        ))
        .with_children(|bar| {
            bar.spawn((
                Node {
                    width: Val::Percent(0.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.0)),
                NeedBarFill { kind },
            ))
            .with_child((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(1.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.22)),
            ));
        });
}

fn spawn_need_row(parent: &mut ChildSpawnerCommands, kind: NeedKind, icon: Handle<Image>) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            display: Display::Flex,
            align_items: AlignItems::Center,
            column_gap: Val::Px(5.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                ImageNode::new(icon),
                Node {
                    width: Val::Px(16.0),
                    height: Val::Px(16.0),
                    flex_shrink: 0.0,
                    ..default()
                },
            ));
            spawn_hud_bar(row, kind);
        });
}

fn setup_survival(
    cfg: Res<SharedConfig>,
    mut state: ResMut<SurvivalState>,
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
) {
    state.health = cfg.0.needs.max_health;
    state.hunger = cfg.0.needs.max_hunger;
    state.temperature = cfg.0.needs.day_temperature;
    state.fatigue = 0.0;
    state.respawn_requested = false;
    state.last_position = Vec3::new(
        cfg.0.player.spawn_x,
        cfg.0.player.spawn_y,
        cfg.0.player.spawn_z,
    );
    state.last_work_count = 0;

    let health_icon = pixel_icon(&mut images, ICON_HEART);
    let hunger_icon = pixel_icon(&mut images, ICON_DRUMSTICK);
    let warmth_icon = pixel_icon(&mut images, ICON_THERMOMETER);
    let fatigue_icon = pixel_icon(&mut images, ICON_LIGHTNING);

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(10.0),
                bottom: Val::Px(8.0),
                width: Val::Px(HUD_WIDTH),
                padding: UiRect::all(Val::Px(6.0)),
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(3.0),
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::all(Val::Px(2.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.047, 0.04, 0.88)),
            BorderColor::all(Color::srgba(0.85, 0.72, 0.50, 0.42)),
            BoxShadow::new(
                Color::srgba(0.0, 0.0, 0.0, 0.5),
                Val::Px(0.0),
                Val::Px(4.0),
                Val::Px(0.0),
                Val::Px(8.0),
            ),
            SurvivalHudRoot,
            Pickable::IGNORE,
        ))
        .with_children(|panel| {
            panel.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(2.0),
                    flex_shrink: 0.0,
                    ..default()
                },
                BackgroundColor(HUD_AMBER.with_alpha(0.55)),
            ));

            spawn_need_row(panel, NeedKind::Health, health_icon);
            spawn_need_row(panel, NeedKind::Hunger, hunger_icon);
            spawn_need_row(panel, NeedKind::Warmth, warmth_icon);
            spawn_need_row(panel, NeedKind::Fatigue, fatigue_icon);

            panel.spawn((
                Node {
                    display: Display::None,
                    width: Val::Percent(100.0),
                    ..default()
                },
                hud_text("", 9.0, HUD_AMBER),
                SurvivalStatusText,
            ));
        });
}

#[allow(clippy::too_many_arguments)]
fn update_needs(
    time: Res<Time>,
    cfg: Res<SharedConfig>,
    pause: Res<PauseState>,
    day: Res<DayCycle>,
    campfires: Res<CampfireState>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    building: Res<BuildingState>,
    mining: Query<&MiningTarget, With<MiningOverlay>>,
    camera: Query<&Transform, With<Camera3d>>,
    mut state: ResMut<SurvivalState>,
) {
    let cfg = &cfg.0;

    if !cfg.needs.enabled || pause.open {
        return;
    }

    let Ok(camera) = camera.single() else {
        return;
    };
    let dt = time.delta_secs().min(0.25);
    if dt <= 0.0 {
        return;
    }

    let position = camera.translation;
    let travelled = position.distance(state.last_position);
    let moving = travelled > 0.01 && travelled < 2.0;
    let sprint_key = parse_key_code(&cfg.needs.sprint_key);
    let sprinting =
        moving && sprint_key.is_some_and(|key| keyboard.pressed(key)) && can_sprint(cfg, &state);
    state.last_position = position;

    let working = mouse.pressed(MouseButton::Left)
        && mining.single().map(|target| target.active).unwrap_or(false);

    let placements = building.work_count.wrapping_sub(state.last_work_count);
    state.last_work_count = building.work_count;

    let mut fatigue_delta = 0.0;
    if working {
        fatigue_delta += cfg.needs.fatigue_per_second_working * dt;
    }
    if moving {
        let rate = if sprinting {
            cfg.needs.fatigue_per_second_sprinting
        } else {
            cfg.needs.fatigue_per_second_moving
        };
        fatigue_delta += rate * dt;
    }
    if placements > 0 {
        fatigue_delta += placements as f32 * cfg.needs.fatigue_per_placement;
    }

    let fire_heat = campfires.heat_at(cfg, position);
    state.near_fire = fire_heat > 0.01;

    let sun_height = sun_direction(day.time_of_day).y;
    let day_factor = ((sun_height + 0.08) / 0.36).clamp(0.0, 1.0);
    let mut target_temperature = cfg.needs.night_temperature
        + (cfg.needs.day_temperature - cfg.needs.night_temperature) * day_factor;
    target_temperature += cfg.needs.fire_heat * fire_heat;
    let response = (cfg.needs.temperature_response * dt).clamp(0.0, 1.0);
    state.temperature += (target_temperature - state.temperature) * response;

    let cold = state.temperature < cfg.needs.cold_temperature;
    if cold {
        fatigue_delta *= 1.35;
    }
    if state.hunger <= 0.0 {
        fatigue_delta *= 1.5;
    }
    if fatigue_delta > 0.0 {
        state.fatigue = (state.fatigue + fatigue_delta).min(cfg.needs.max_fatigue);
    } else {
        state.fatigue = (state.fatigue - cfg.needs.fatigue_recovery_per_second * dt).max(0.0);
    }

    let mut hunger_drain = cfg.needs.hunger_per_second;
    if sprinting {
        hunger_drain *= cfg.needs.sprint_hunger_multiplier;
    }
    if working {
        hunger_drain *= cfg.needs.work_hunger_multiplier;
    }
    if cold {
        hunger_drain *= 1.35;
    }
    state.hunger = (state.hunger - hunger_drain * dt).clamp(0.0, cfg.needs.max_hunger);
    state.starving = state.hunger <= 0.0;

    update_health(cfg, &mut state, cold, dt);

    state.status_timer = (state.status_timer - dt).max(0.0);
    if state.status_timer <= 0.0 {
        state.status.clear();
    }
}

fn update_health(cfg: &GameConfig, state: &mut SurvivalState, cold: bool, dt: f32) {
    let mut health_delta = 0.0;
    if state.starving {
        health_delta -= cfg.needs.starving_damage_per_second * dt;
    }
    if cold {
        health_delta -= cfg.needs.cold_damage_per_second * dt;
    }

    if health_delta < 0.0 {
        state.health = (state.health + health_delta).max(0.0);
        if state.health <= 0.0 {
            state.respawn_requested = true;
        }
    } else {
        let heal_floor = cfg.needs.max_hunger * cfg.needs.health_regen_hunger_fraction;
        if state.hunger > heal_floor && !cold {
            state.health =
                (state.health + cfg.needs.health_regen_per_second * dt).min(cfg.needs.max_health);
        }
    }
}

fn health_color(fraction: f32) -> Color {
    if fraction <= 0.25 {
        HUD_RED
    } else {
        Color::srgb(0.90, 0.24, 0.26)
    }
}

fn hunger_color(fraction: f32, starving: bool) -> Color {
    if starving {
        HUD_RED
    } else if fraction < 0.25 {
        Color::srgb(0.92, 0.48, 0.20)
    } else {
        Color::srgb(0.91, 0.62, 0.23)
    }
}

fn fatigue_color(fraction: f32) -> Color {
    if fraction >= 0.8 {
        HUD_RED
    } else if fraction >= 0.55 {
        HUD_YELLOW
    } else {
        HUD_GREEN
    }
}

fn warmth_color(cfg: &GameConfig, temperature: f32) -> Color {
    if temperature < cfg.needs.cold_temperature {
        Color::srgb(0.35, 0.72, 1.0)
    } else if temperature < cfg.needs.day_temperature {
        Color::srgb(0.42, 0.92, 0.66)
    } else if temperature < cfg.needs.day_temperature + cfg.needs.fire_heat * 0.5 {
        Color::srgb(1.0, 0.78, 0.32)
    } else {
        Color::srgb(1.0, 0.45, 0.24)
    }
}

fn update_survival_hud(
    cfg: Res<SharedConfig>,
    state: Res<SurvivalState>,
    crafting: Res<CraftingState>,
    pause: Res<PauseState>,
    mut nodes: ParamSet<(
        Query<&mut Node, (With<SurvivalHudRoot>, Without<SurvivalStatusText>)>,
        Query<(&NeedBarFill, &mut Node, &mut BackgroundColor), Without<SurvivalStatusText>>,
    )>,
    mut status: Query<
        (&mut Text, &mut TextColor, &mut Node),
        (
            With<SurvivalStatusText>,
            Without<SurvivalHudRoot>,
            Without<NeedBarFill>,
        ),
    >,
) {
    let visible = cfg.0.needs.enabled && !crafting.is_menu_open() && !pause.open;
    if let Ok(mut root) = nodes.p0().single_mut() {
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if root.display != display {
            root.display = display;
        }
    }
    if !visible {
        return;
    }

    let cfg = &cfg.0;
    let health = (state.health / cfg.needs.max_health.max(1.0)).clamp(0.0, 1.0);
    let hunger = (state.hunger / cfg.needs.max_hunger.max(1.0)).clamp(0.0, 1.0);
    let fatigue = (state.fatigue / cfg.needs.max_fatigue.max(1.0)).clamp(0.0, 1.0);
    // The warmth bar is empty when freezing and full at a comfortable day
    // temperature. Hotter values stay full and turn orange/red.
    let min_temperature = cfg.needs.cold_temperature.min(cfg.needs.day_temperature);
    let max_temperature = cfg.needs.cold_temperature.max(cfg.needs.day_temperature);
    let temperature_span = (max_temperature - min_temperature).max(1.0);
    let warmth = ((state.temperature - min_temperature) / temperature_span).clamp(0.0, 1.0);

    for (fill, mut node, mut color) in nodes.p1().iter_mut() {
        let fraction = match fill.kind {
            NeedKind::Health => health,
            NeedKind::Hunger => hunger,
            NeedKind::Warmth => warmth,
            NeedKind::Fatigue => fatigue,
        };
        let width = Val::Percent((fraction * 100.0).clamp(0.0, 100.0));
        if node.width != width {
            node.width = width;
        }

        let fill_color = match fill.kind {
            NeedKind::Health => health_color(health),
            NeedKind::Hunger => hunger_color(hunger, state.starving),
            NeedKind::Warmth => warmth_color(cfg, state.temperature),
            NeedKind::Fatigue => fatigue_color(fatigue),
        };
        if color.0 != fill_color {
            color.0 = fill_color;
        }
    }

    if let Ok((mut text, mut color, mut node)) = status.single_mut() {
        let show = state.status_timer > 0.0 && !state.status.is_empty();
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        if show {
            if text.0 != state.status {
                text.0 = state.status.clone();
            }
            if color.0 != HUD_AMBER {
                color.0 = HUD_AMBER;
            }
        }
    }
}

fn spoil_food(
    time: Res<Time>,
    cfg: Res<SharedConfig>,
    localization: Res<Localization>,
    mut inventory: ResMut<Inventory>,
    mut state: ResMut<SurvivalState>,
) {
    if !cfg.0.spoilage.enabled {
        return;
    }
    let dt = time.delta_secs().min(0.25);
    let mut spoiled = false;

    for stack in inventory.slots.iter_mut().flatten() {
        if cfg.0.food(&stack.id).is_none() {
            continue;
        }
        let Some(seconds) = cfg.0.spoil_seconds(&stack.id) else {
            continue;
        };
        stack.age += dt;
        if stack.age >= seconds {
            stack.id = cfg.0.spoilage.spoil_into.clone();
            stack.age = 0.0;
            spoiled = true;
        }
    }

    if spoiled {
        state.notify(localization.tr("Food spoiled in your pack."));
    }
}

fn eat_food(
    keyboard: Res<ButtonInput<KeyCode>>,
    cfg: Res<SharedConfig>,
    crafting: Res<CraftingState>,
    pause: Res<PauseState>,
    localization: Res<Localization>,
    mut inventory: ResMut<Inventory>,
    mut state: ResMut<SurvivalState>,
) {
    if !cfg.0.needs.enabled || crafting.is_menu_open() || pause.open {
        return;
    }
    let Some(key) = parse_key_code(&cfg.0.needs.eat_key) else {
        return;
    };
    if !keyboard.just_pressed(key) {
        return;
    }

    let Some(stack) = inventory.selected_stack().cloned() else {
        state.notify(localization.tr("Nothing to eat in hand."));
        return;
    };
    let Some(food) = cfg.0.food(&stack.id) else {
        if stack.id == cfg.0.spoilage.spoil_into {
            state.notify(localization.tr("Spoiled food cannot be eaten."));
        } else {
            state.notify(localization.tr("That is not food."));
        }
        return;
    };
    if !food.edible {
        state.notify(localization.tr("That food cannot be eaten."));
        return;
    }
    if let Some(seconds) = cfg.0.spoil_seconds(&stack.id)
        && stack.age >= seconds
    {
        state.notify(localization.tr("Spoiled food cannot be eaten."));
        return;
    }

    if inventory.take_selected(1).is_none() {
        return;
    }
    state.hunger = (state.hunger + food.hunger).min(cfg.0.needs.max_hunger);
    let authored = cfg
        .0
        .item(&stack.id)
        .map(|def| def.name.as_str())
        .unwrap_or(stack.id.as_str());
    let name = item_name(localization.language, &stack.id, authored);
    state.notify(tr_args(
        localization.language,
        "Ate {name} (+{hunger} hunger).",
        &[("name", name), ("hunger", format!("{:.0}", food.hunger))],
    ));
}

fn structure_center(structure: &PlacedStructure) -> Vec3 {
    structure.base.as_vec3() + structure.size.as_vec3() * 0.5
}

fn branch_is_on_ground(building: &BuildingState, structure: &PlacedStructure) -> bool {
    building.structure_at(structure.base - IVec3::Y).is_none()
}

/// Rejects a campfire that would grow through the player's body.
fn overlaps_player(cfg: &GameConfig, camera: Vec3, base: IVec3, size: IVec3) -> bool {
    let vs = cfg.world.voxel_size;
    let min = base.as_vec3() * vs;
    let max = (base + size).as_vec3() * vs;
    let p = &cfg.player;
    let feet = camera.y - p.eye_height;
    let player_min = Vec3::new(camera.x - p.player_radius, feet, camera.z - p.player_radius);
    let player_max = player_min
        + Vec3::new(
            p.player_radius * 2.0,
            p.player_height,
            p.player_radius * 2.0,
        );

    player_min.x < max.x
        && min.x < player_max.x
        && player_min.y < max.y
        && min.y < player_max.y
        && player_min.z < max.z
        && min.z < player_max.z
}

fn nearby_branches(
    building: &BuildingState,
    cfg: &GameConfig,
    hit: &PlacedStructure,
) -> Vec<PlacedStructure> {
    let center = structure_center(hit);
    let radius = cfg.campfire.branch_radius;
    building
        .structures()
        .filter(|structure| structure.item_id == cfg.campfire.branch_item)
        .filter(|structure| structure.base.y == hit.base.y)
        .filter(|structure| branch_is_on_ground(building, structure))
        .filter(|structure| {
            let offset = structure_center(structure) - center;
            offset.x * offset.x + offset.z * offset.z <= radius * radius
        })
        .cloned()
        .collect()
}

fn spawn_campfire_light(commands: &mut Commands, cfg: &GameConfig, center: Vec3) -> Entity {
    let color = cfg.campfire.light_color;
    commands
        .spawn((
            PointLight {
                color: Color::srgb(color[0], color[1], color[2]),
                intensity: cfg.campfire.light_intensity * 0.7,
                range: cfg.campfire.light_range,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(center + Vec3::Y * cfg.world.voxel_size),
        ))
        .id()
}

enum CampfireIgnite {
    Ignited,
    NotBranch,
    NotOnGround,
    NotEnoughBranches,
    Blocked,
}

#[allow(clippy::too_many_arguments)]
fn ignite_campfire(
    world: &mut VoxelWorld,
    cfg: &GameConfig,
    building: &mut BuildingState,
    campfires: &mut CampfireState,
    debris_assets: &DebrisAssets,
    commands: &mut Commands,
    camera_position: Vec3,
    hit: IVec3,
    state: &mut SurvivalState,
    language: Language,
) -> CampfireIgnite {
    let Some(structure) = building.structure_at(hit).cloned() else {
        return CampfireIgnite::NotBranch;
    };
    if structure.item_id != cfg.campfire.branch_item {
        return CampfireIgnite::NotBranch;
    }
    if !branch_is_on_ground(building, &structure) {
        return CampfireIgnite::NotOnGround;
    }

    let branches = nearby_branches(building, cfg, &structure);
    let branch_count: u32 = branches.iter().map(|branch| branch.item_count.max(1)).sum();
    if branch_count < cfg.campfire.min_branches {
        return CampfireIgnite::NotEnoughBranches;
    }

    let size = IVec3::from_array(cfg.campfire.size).max(IVec3::ONE);
    let mut base = structure.base - IVec3::new((size.x - 1) / 2, 0, (size.z - 1) / 2);
    base.y = structure.base.y;

    if overlaps_player(cfg, camera_position, base, size) {
        return CampfireIgnite::Blocked;
    }

    let branch_voxels: HashSet<IVec3> = branches
        .iter()
        .flat_map(|branch| {
            let mut voxels = Vec::new();
            for_each_shape_voxel(branch.base, branch.size, |voxel| voxels.push(voxel));
            voxels
        })
        .collect();

    let mut valid = true;
    for_each_shape_voxel(base, size, |voxel| {
        if !world.is_voxel_loaded(cfg, voxel) {
            valid = false;
            return;
        }
        let block = world_voxel_at(world, cfg, voxel);
        if block != VoxelType::Air && !branch_voxels.contains(&voxel) {
            valid = false;
        }
    });
    if !valid {
        return CampfireIgnite::Blocked;
    }

    for branch in &branches {
        remove_structure_with_debris(world, cfg, building, debris_assets, commands, branch);
    }

    place_structure(
        world,
        cfg,
        building,
        cfg.campfire.branch_item.clone(),
        1,
        VoxelType::Campfire,
        base,
        size,
    );

    let center = (base.as_vec3() + size.as_vec3() * 0.5) * cfg.world.voxel_size;
    let light = spawn_campfire_light(commands, cfg, center);
    let max_fuel = cfg.campfire.max_fuel_seconds;
    let fuel = (branch_count as f32 * cfg.campfire.branch_burn_seconds).min(max_fuel);
    if let Some(old) = campfires.fires.remove(&base) {
        commands.entity(old.light).despawn();
    }
    campfires.fires.insert(
        base,
        Campfire {
            base,
            size,
            center,
            fuel,
            max_fuel,
            light,
        },
    );

    state.notify(tr_args(
        language,
        "Campfire lit. {count} branch(es) burn down into coal.",
        &[("count", branch_count.to_string())],
    ));
    CampfireIgnite::Ignited
}

#[allow(clippy::too_many_arguments)]
fn use_campfire(
    cfg: &GameConfig,
    building: &BuildingState,
    campfires: &mut CampfireState,
    inventory: &mut Inventory,
    state: &mut SurvivalState,
    hit: IVec3,
    language: Language,
) -> bool {
    let Some(structure) = building.structure_at(hit) else {
        return false;
    };
    if structure.voxel != VoxelType::Campfire {
        return false;
    }
    let Some(fire) = campfires.fires.get_mut(&structure.base) else {
        return false;
    };
    let Some(held) = inventory.equipped_item().map(str::to_owned) else {
        return false;
    };

    if let Some(recipe) = cfg
        .campfire
        .cooking
        .iter()
        .find(|recipe| recipe.input == held)
        .cloned()
    {
        // Simulate consuming the held food first: a single-item stack frees a
        // slot, so a full inventory can still hold the cooked result. Taking
        // from the selected slot keeps each stack's freshness independent.
        let mut preview = inventory.clone();
        if preview.take_selected(1).is_none() {
            return false;
        }
        if !preview.can_add_all(&[(recipe.output.id.clone(), recipe.output.count)], cfg) {
            state.notify(tr(language, "No room for cooked food."));
            return true;
        }
        if inventory.take_selected(1).is_none() {
            return false;
        }
        inventory.add(&recipe.output.id, recipe.output.count, cfg);
        let authored = cfg
            .item(&recipe.output.id)
            .map(|def| def.name.as_str())
            .unwrap_or(recipe.output.id.as_str());
        let name = item_name(language, &recipe.output.id, authored);
        state.notify(tr_args(
            language,
            "The campfire made {name}.",
            &[("name", name)],
        ));
        return true;
    }

    if let Some(fuel) = cfg
        .campfire
        .fuels
        .iter()
        .find(|fuel| fuel.item == held)
        .cloned()
    {
        if fire.fuel >= fire.max_fuel {
            state.notify(tr(language, "The campfire is already fully fueled."));
            return true;
        }
        if inventory.take_selected(1).is_none() {
            return false;
        }
        fire.fuel = (fire.fuel + fuel.seconds).min(fire.max_fuel);
        let authored = cfg
            .item(&held)
            .map(|def| def.name.as_str())
            .unwrap_or(held.as_str());
        let name = item_name(language, &held, authored);
        state.notify(tr_args(
            language,
            "Added {name} to the campfire.",
            &[("name", name)],
        ));
        return true;
    }

    false
}

#[allow(clippy::too_many_arguments)]
fn campfire_interaction(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    cfg: Res<SharedConfig>,
    pause: Res<PauseState>,
    localization: Res<Localization>,
    mut world: ResMut<VoxelWorld>,
    mut building: ResMut<BuildingState>,
    mut inventory: ResMut<Inventory>,
    mut campfires: ResMut<CampfireState>,
    mut crafting: ResMut<CraftingState>,
    mut survival: ResMut<SurvivalState>,
    debris_assets: Res<DebrisAssets>,
    mut commands: Commands,
    camera: Query<&Transform, With<Camera3d>>,
) {
    let cfg = &cfg.0;
    campfires.cooldown = (campfires.cooldown - time.delta_secs()).max(0.0);

    if !cfg.campfire.enabled || crafting.is_menu_open() || pause.open {
        return;
    }

    let button = parse_mouse_button(&cfg.campfire.interact_button).unwrap_or(MouseButton::Left);
    if campfires.release_required && !mouse.pressed(button) {
        campfires.release_required = false;
    }
    // A successful world craft sets the shared cooldown. Do not let the same
    // click fall through to a branch behind the block that was just changed.
    if !mouse.just_pressed(button) || campfires.cooldown > 0.0 || crafting.cooldown > 0.0 {
        return;
    }

    let Ok(camera) = camera.single() else {
        return;
    };
    let Some(hit) = voxel_raycast_hit(
        &world,
        cfg,
        camera.translation,
        camera.forward().as_vec3(),
        cfg.campfire.max_distance,
    ) else {
        return;
    };

    let used = if building
        .structure_at(hit.voxel)
        .is_some_and(|structure| structure.voxel == VoxelType::Campfire)
    {
        use_campfire(
            cfg,
            &building,
            &mut campfires,
            &mut inventory,
            &mut survival,
            hit.voxel,
            localization.language,
        )
    } else {
        match ignite_campfire(
            &mut world,
            cfg,
            &mut building,
            &mut campfires,
            &debris_assets,
            &mut commands,
            camera.translation,
            hit.voxel,
            &mut survival,
            localization.language,
        ) {
            CampfireIgnite::Ignited => true,
            CampfireIgnite::Blocked => {
                survival.notify(localization.tr("Move away or clear some space for a campfire."));
                // Let the click fall through so the player can pick the
                // branches back up and try somewhere else.
                false
            }
            CampfireIgnite::NotEnoughBranches
            | CampfireIgnite::NotOnGround
            | CampfireIgnite::NotBranch => false,
        }
    };

    if used {
        campfires.cooldown = cfg.campfire.cooldown;
        campfires.release_required = true;
        // Share the click lock with mining so the same click cannot damage
        // the campfire or start a new mining target.
        crafting.cooldown = cfg.campfire.cooldown;
        crafting.release_required = true;
    }
}

fn update_campfires(
    time: Res<Time>,
    cfg: Res<SharedConfig>,
    localization: Res<Localization>,
    mut world: ResMut<VoxelWorld>,
    mut building: ResMut<BuildingState>,
    mut campfires: ResMut<CampfireState>,
    mut survival: ResMut<SurvivalState>,
    mut lights: Query<&mut PointLight>,
    mut commands: Commands,
) {
    let cfg = &cfg.0;
    let dt = time.delta_secs().min(0.25);
    if dt <= 0.0 {
        return;
    }

    let mut remaining = HashMap::new();
    let mut burned_out = 0;

    for (base, mut fire) in std::mem::take(&mut campfires.fires) {
        if !world.is_voxel_loaded(cfg, base) {
            remaining.insert(base, fire);
            continue;
        }
        if world_voxel_at(&world, cfg, base) != VoxelType::Campfire {
            commands.entity(fire.light).despawn();
            continue;
        }

        fire.fuel -= dt;
        if fire.fuel <= 0.0 {
            let burnt = cfg.campfire.burnt_voxel;
            for_each_shape_voxel(fire.base, fire.size, |voxel| {
                if world_voxel_at(&world, cfg, voxel) == VoxelType::Campfire {
                    world.set_voxel(cfg, voxel, burnt);
                }
            });
            building.transform_structure_at(
                fire.base,
                "coal".to_string(),
                1,
                cfg.campfire.burnt_voxel,
            );
            commands.entity(fire.light).despawn();
            burned_out += 1;
            continue;
        }

        if let Ok(mut light) = lights.get_mut(fire.light) {
            let fraction = (fire.fuel / fire.max_fuel.max(1.0)).clamp(0.0, 1.0);
            let flicker = 0.92
                + 0.08
                    * ((time.elapsed_secs() * 7.5
                        + fire.base.x as f32 * 0.7
                        + fire.base.z as f32 * 0.3)
                        .sin()
                        * 0.5
                        + 0.5);
            light.color = Color::srgb(
                cfg.campfire.light_color[0],
                cfg.campfire.light_color[1],
                cfg.campfire.light_color[2],
            );
            light.intensity = cfg.campfire.light_intensity * (0.45 + 0.55 * fraction) * flicker;
            light.range = cfg.campfire.light_range;
        }

        remaining.insert(base, fire);
    }

    campfires.fires = remaining;
    if burned_out > 0 {
        survival.notify(localization.tr("A campfire burned out and left coal."));
    }
}

pub struct SurvivalPlugin;

impl Plugin for SurvivalPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SurvivalState>()
            .init_resource::<CampfireState>()
            .add_systems(Startup, setup_survival)
            .add_systems(
                Update,
                (
                    (spoil_food, eat_food).chain(),
                    (update_needs, update_survival_hud, update_campfires),
                    campfire_interaction.before(MiningSet),
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{building::place_structure, voxel::test_world};

    #[test]
    fn branch_piles_include_only_nearby_grounded_branches() {
        let cfg = GameConfig::load("assets/config.toml");
        let mut world = test_world(&cfg, 0);
        let mut building = BuildingState::default();

        for x in [0, 6, 40] {
            place_structure(
                &mut world,
                &cfg,
                &mut building,
                "stick".to_string(),
                1,
                VoxelType::Wood,
                IVec3::new(x, 1, 0),
                IVec3::new(5, 1, 1),
            );
        }

        let hit = building
            .structure_at(IVec3::new(0, 1, 0))
            .cloned()
            .expect("first branch exists");
        let branches = nearby_branches(&building, &cfg, &hit);

        assert_eq!(branches.len(), 2);
        assert!(
            branches
                .iter()
                .all(|branch| branch.base.x == 0 || branch.base.x == 6)
        );
    }

    #[test]
    fn campfire_heat_falls_off_with_distance() {
        let cfg = GameConfig::load("assets/config.toml");
        let mut fires = CampfireState::default();
        fires.fires.insert(
            IVec3::ZERO,
            Campfire {
                base: IVec3::ZERO,
                size: IVec3::ONE,
                center: Vec3::ZERO,
                fuel: 100.0,
                max_fuel: 100.0,
                light: Entity::PLACEHOLDER,
            },
        );

        assert!((fires.heat_at(&cfg, Vec3::ZERO) - 1.0).abs() < 1e-5);
        let halfway = Vec3::X * (cfg.campfire.heat_radius * 0.5);
        assert!((fires.heat_at(&cfg, halfway) - 0.5).abs() < 1e-5);
        assert_eq!(
            fires.heat_at(&cfg, Vec3::X * (cfg.campfire.heat_radius + 1.0)),
            0.0
        );
    }

    #[test]
    fn cooking_uses_the_selected_food_stack() {
        let cfg = GameConfig::load("assets/config.toml");
        let mut world = test_world(&cfg, -1);
        let mut building = BuildingState::default();
        let size = IVec3::new(5, 2, 5);
        place_structure(
            &mut world,
            &cfg,
            &mut building,
            "stick".to_string(),
            1,
            VoxelType::Campfire,
            IVec3::ZERO,
            size,
        );
        let mut campfires = CampfireState::default();
        campfires.fires.insert(
            IVec3::ZERO,
            Campfire {
                base: IVec3::ZERO,
                size,
                center: Vec3::ZERO,
                fuel: 100.0,
                max_fuel: 100.0,
                light: Entity::PLACEHOLDER,
            },
        );

        let mut inventory = Inventory {
            slots: vec![None; cfg.inventory.slots],
            selected: 0,
            hotbar_slots: cfg.inventory.hotbar_slots,
            page: 0,
        };
        inventory.add("raw_meat", 1, &cfg);
        inventory.add("raw_meat", 1, &cfg);
        inventory.slots[0].as_mut().unwrap().age = 0.0;
        inventory.slots[1].as_mut().unwrap().age = 100.0;

        let mut state = SurvivalState::default();
        assert!(use_campfire(
            &cfg,
            &building,
            &mut campfires,
            &mut inventory,
            &mut state,
            IVec3::ZERO,
            Language::English,
        ));

        assert_eq!(
            inventory.slots[0].as_ref().map(|stack| stack.id.as_str()),
            Some("cooked_meat")
        );
        let untouched = inventory.slots[1].as_ref().expect("second raw meat stack");
        assert_eq!(untouched.id, "raw_meat");
        assert_eq!(untouched.age, 100.0);
    }

    #[test]
    fn campfire_cannot_grow_through_the_player() {
        let cfg = GameConfig::load("assets/config.toml");
        let size = IVec3::new(5, 2, 5);
        let camera = Vec3::new(0.5, cfg.player.eye_height, 0.5);
        assert!(overlaps_player(&cfg, camera, IVec3::ZERO, size));

        let far_camera = Vec3::new(10.0, cfg.player.eye_height, 10.0);
        assert!(!overlaps_player(&cfg, far_camera, IVec3::ZERO, size));
    }

    #[test]
    fn hud_icon_grids_are_rectangular() {
        for icon in [ICON_HEART, ICON_DRUMSTICK, ICON_THERMOMETER, ICON_LIGHTNING] {
            let width = icon[0].chars().count();
            assert!(width > 0);
            assert!(icon.iter().all(|row| row.chars().count() == width));
        }
    }

    #[test]
    fn starvation_and_cold_damage_health() {
        let cfg = GameConfig::load("assets/config.toml");
        let mut state = SurvivalState::default();
        state.health = cfg.needs.max_health;

        state.starving = true;
        update_health(&cfg, &mut state, false, 1.0);
        let after_starving = state.health;
        assert!(after_starving < cfg.needs.max_health);

        state.starving = false;
        update_health(&cfg, &mut state, true, 1.0);
        assert!(state.health < after_starving);
    }

    #[test]
    fn health_regenerates_when_fed_and_warm() {
        let cfg = GameConfig::load("assets/config.toml");
        let mut state = SurvivalState::default();
        state.health = cfg.needs.max_health * 0.5;
        state.hunger = cfg.needs.max_hunger;

        update_health(&cfg, &mut state, false, 1.0);
        assert!(state.health > cfg.needs.max_health * 0.5);
    }

    #[test]
    fn zero_health_requests_respawn() {
        let cfg = GameConfig::load("assets/config.toml");
        let mut state = SurvivalState::default();
        state.health = 1.0;
        state.starving = true;

        update_health(&cfg, &mut state, false, 10.0);
        assert_eq!(state.health, 0.0);
        assert!(state.respawn_requested);
    }

    #[test]
    fn fatigue_slows_the_player_and_blocks_sprinting() {
        let cfg = GameConfig::load("assets/config.toml");
        let mut state = SurvivalState::default();

        assert_eq!(speed_multiplier(&cfg, &state), 1.0);
        assert!(can_sprint(&cfg, &state));

        state.fatigue = cfg.needs.max_fatigue;
        assert!(speed_multiplier(&cfg, &state) < 1.0);
        assert!(!can_sprint(&cfg, &state));

        state.hunger = 0.0;
        assert!(speed_multiplier(&cfg, &state) < 1.0 - cfg.needs.fatigue_speed_penalty);
    }
}
