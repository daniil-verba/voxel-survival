use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    process::Command,
};

use bevy::{
    app::AppExit,
    asset::RenderAssetUsages,
    picking::hover::Hovered,
    prelude::*,
    render::{
        render_resource::{Extent3d, TextureDimension, TextureFormat},
        view::screenshot::{Screenshot, save_to_disk},
    },
    ui::Pressed,
    ui_widgets::{
        Activate, ActivateOnPress, Button as UiButton, ControlOrientation, ScrollArea, Scrollbar,
        ScrollbarDragState, ScrollbarThumb, Slider, SliderPrecision, SliderRange, SliderStep,
        SliderThumb, SliderValue, TrackClick, ValueChange, slider_self_update,
    },
    window::{FileDragAndDrop, WindowResolution},
};
use toml_edit::DocumentMut;

use crate::{
    config::{GameConfig, config_path},
    i18n::{self, Language, tr, tr_args},
    mods::{self, ModRegistry},
};

const BG_DEEP: Color = Color::srgb(0.035, 0.032, 0.029);
const PANEL: Color = Color::srgb(0.071, 0.063, 0.055);
const CARD: Color = Color::srgb(0.098, 0.087, 0.075);
const CARD_HOVER: Color = Color::srgb(0.135, 0.119, 0.101);
const TRACK: Color = Color::srgb(0.165, 0.145, 0.121);
const STROKE: Color = Color::srgb(0.177, 0.153, 0.129);
const STROKE_STRONG: Color = Color::srgb(0.271, 0.227, 0.176);
const ACCENT: Color = Color::srgb(0.910, 0.659, 0.341);
const ACCENT_BRIGHT: Color = Color::srgb(0.957, 0.745, 0.451);
const ACCENT_DARK: Color = Color::srgb(0.290, 0.200, 0.118);
const TEXT: Color = Color::srgb(0.937, 0.910, 0.871);
const MUTED: Color = Color::srgb(0.608, 0.565, 0.518);
const FAINT: Color = Color::srgb(0.424, 0.392, 0.357);
const DANGER: Color = Color::srgb(0.757, 0.353, 0.306);
const DANGER_DARK: Color = Color::srgb(0.239, 0.129, 0.114);
const SUCCESS: Color = Color::srgb(0.498, 0.690, 0.490);

const FONT_REGULAR: &str = "fonts/Manrope-Regular.ttf";
const FONT_MEDIUM: &str = "fonts/Manrope-Medium.ttf";
const FONT_SEMIBOLD: &str = "fonts/Manrope-SemiBold.ttf";

// ---------- screens ----------

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Screen {
    #[default]
    Home,
    Settings,
    Mods,
}

// ---------- categories and fields ----------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
enum Category {
    #[default]
    Window,
    Player,
    Physics,
    World,
    Sky,
    Biomes,
    Atmosphere,
    Needs,
    Spoilage,
    Campfire,
    Streaming,
    Mining,
    Building,
    Crafting,
    Mobs,
}

const CATEGORIES: [(Category, &str, &str); 15] = [
    (Category::Window, "Window", "Size of the game window."),
    (
        Category::Player,
        "Player",
        "Movement, mouse look and the spawn point.",
    ),
    (
        Category::Physics,
        "Physics",
        "Gravity, jumping, body size and block collision.",
    ),
    (
        Category::World,
        "World",
        "Terrain shape, caves and the world seed.",
    ),
    (
        Category::Sky,
        "Sky",
        "Atmosphere, sun, moon, stars and the day/night cycle.",
    ),
    (
        Category::Biomes,
        "Biomes",
        "Dark forest, blood fen and ashen waste generation.",
    ),
    (
        Category::Atmosphere,
        "Atmosphere",
        "Fog, ambient particles and sound.",
    ),
    (
        Category::Needs,
        "Needs",
        "Hunger, body temperature, fatigue and sprinting.",
    ),
    (
        Category::Spoilage,
        "Spoilage",
        "How long food stays fresh in the inventory.",
    ),
    (
        Category::Campfire,
        "Campfire",
        "Fire size, fuel, heat and light.",
    ),
    (
        Category::Streaming,
        "Streaming",
        "How many chunks are loaded around the player.",
    ),
    (
        Category::Mining,
        "Mining",
        "Mining speed, reach and tree felling.",
    ),
    (
        Category::Building,
        "Building",
        "Placement distance and item cost.",
    ),
    (
        Category::Crafting,
        "Crafting",
        "Workbench interaction range and cooldown.",
    ),
    (
        Category::Mobs,
        "Mobs",
        "Passive animals that wander the surface.",
    ),
];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum FieldId {
    WindowWidth,
    WindowHeight,
    MoveSpeed,
    Sensitivity,
    SpawnX,
    SpawnY,
    SpawnZ,
    SpawnClearRadius,
    Gravity,
    JumpSpeed,
    PlayerRadius,
    PlayerHeight,
    EyeHeight,
    StepHeight,
    MaxFallSpeed,
    Seed,
    TerrainHeight,
    GrassDepth,
    DirtDepth,
    CaveScale,
    CaveThreshold,
    TerrainVariation,
    TerrainDetail,
    BiomeScale,
    BiomeForestThreshold,
    BiomeFenThreshold,
    BiomeForestTrees,
    BiomeFenTrees,
    BiomeAshTrees,
    FogVisibility,
    AmbientVolume,
    FireVolume,
    AmbientMotes,
    FireParticles,
    SunIlluminance,
    DayLength,
    StartTime,
    MoonIlluminance,
    AmbientDay,
    AmbientNight,
    StarBrightness,
    NeedsHungerDrain,
    NeedsSprintMultiplier,
    NeedsSprintHunger,
    NeedsMoveFatigue,
    NeedsSprintFatigue,
    NeedsWorkFatigue,
    NeedsRecovery,
    NeedsSpeedPenalty,
    NeedsDayTemperature,
    NeedsNightTemperature,
    NeedsFireHeat,
    SpoilageRawMeat,
    SpoilageCookedMeat,
    SpoilageDriedMeat,
    CampfireMinBranches,
    CampfireBranchRadius,
    CampfireBranchBurn,
    CampfireMaxFuel,
    CampfireHeatRadius,
    CampfireLightIntensity,
    CampfireLightRange,
    CampfireCooldown,
    LoadRadius,
    UnloadRadius,
    VerticalLoadRadius,
    DamagePerSecond,
    MaxMiningDistance,
    TreeHitsWithoutAxe,
    BuildingMaxDistance,
    BuildingConsumePerPlacement,
    CraftingMaxDistance,
    CraftingCooldown,
    MobCount,
    MobSpawnInterval,
    MobSpawnNear,
    MobSpawnFar,
    MobDespawnDistance,
    MobWalkSpeed,
    MobFleeSpeed,
    MobAttackDamage,
}

#[derive(Clone, Copy)]
struct FieldDef {
    id: FieldId,
    category: Category,
    label: &'static str,
    hint: &'static str,
    path: &'static [&'static str],
    min: f64,
    max: f64,
    step: f64,
    precision: usize,
    integer: bool,
}

const FIELD_DEFS: &[FieldDef] = &[
    FieldDef {
        id: FieldId::WindowWidth,
        category: Category::Window,
        label: "Window width",
        hint: "Base width in pixels",
        path: &["window", "width"],
        min: 640.0,
        max: 3840.0,
        step: 10.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::WindowHeight,
        category: Category::Window,
        label: "Window height",
        hint: "Base height in pixels",
        path: &["window", "height"],
        min: 360.0,
        max: 2160.0,
        step: 10.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::MoveSpeed,
        category: Category::Player,
        label: "Movement speed",
        hint: "Units per second",
        path: &["player", "move_speed"],
        min: 1.0,
        max: 40.0,
        step: 0.5,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::Sensitivity,
        category: Category::Player,
        label: "Mouse sensitivity",
        hint: "Mouse look sensitivity",
        path: &["player", "sensitivity"],
        min: 0.001,
        max: 0.05,
        step: 0.001,
        precision: 3,
        integer: false,
    },
    FieldDef {
        id: FieldId::SpawnX,
        category: Category::Player,
        label: "Spawn X",
        hint: "Spawn position on the X axis",
        path: &["player", "spawn_x"],
        min: -200.0,
        max: 200.0,
        step: 0.5,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::SpawnY,
        category: Category::Player,
        label: "Spawn Y",
        hint: "Spawn height",
        path: &["player", "spawn_y"],
        min: 0.0,
        max: 300.0,
        step: 0.5,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::SpawnZ,
        category: Category::Player,
        label: "Spawn Z",
        hint: "Spawn position on the Z axis",
        path: &["player", "spawn_z"],
        min: -200.0,
        max: 200.0,
        step: 0.5,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::SpawnClearRadius,
        category: Category::Player,
        label: "Spawn clearing",
        hint: "Terrain cleared around the spawn point",
        path: &["player", "spawn_clear_radius"],
        min: 0.0,
        max: 30.0,
        step: 0.5,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::Gravity,
        category: Category::Physics,
        label: "Gravity",
        hint: "Downward acceleration",
        path: &["player", "gravity"],
        min: 1.0,
        max: 60.0,
        step: 0.5,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::JumpSpeed,
        category: Category::Physics,
        label: "Jump speed",
        hint: "Upward velocity when jumping",
        path: &["player", "jump_speed"],
        min: 0.0,
        max: 20.0,
        step: 0.5,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::PlayerRadius,
        category: Category::Physics,
        label: "Body half-width",
        hint: "Half-width of the collision box",
        path: &["player", "player_radius"],
        min: 0.05,
        max: 1.0,
        step: 0.05,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::PlayerHeight,
        category: Category::Physics,
        label: "Body height",
        hint: "Full height of the collision box",
        path: &["player", "player_height"],
        min: 0.5,
        max: 3.0,
        step: 0.1,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::EyeHeight,
        category: Category::Physics,
        label: "Eye height",
        hint: "Camera height above the feet",
        path: &["player", "eye_height"],
        min: 0.1,
        max: 3.0,
        step: 0.1,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::StepHeight,
        category: Category::Physics,
        label: "Step height",
        hint: "Automatic step-up height",
        path: &["player", "step_height"],
        min: 0.0,
        max: 0.5,
        step: 0.01,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::MaxFallSpeed,
        category: Category::Physics,
        label: "Max fall speed",
        hint: "Terminal falling velocity",
        path: &["player", "max_fall_speed"],
        min: 5.0,
        max: 100.0,
        step: 1.0,
        precision: 1,
        integer: false,
    },
    FieldDef {
        id: FieldId::Seed,
        category: Category::World,
        label: "World seed",
        hint: "Seed for deterministic generation",
        path: &["world", "seed"],
        min: 0.0,
        max: 1_000_000.0,
        step: 1.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::TerrainHeight,
        category: Category::World,
        label: "Terrain height",
        hint: "Maximum terrain height in voxels",
        path: &["world", "terrain_height"],
        min: 10.0,
        max: 200.0,
        step: 1.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::GrassDepth,
        category: Category::World,
        label: "Grass depth",
        hint: "Grass layer thickness in voxels",
        path: &["world", "grass_depth"],
        min: 0.0,
        max: 30.0,
        step: 1.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::DirtDepth,
        category: Category::World,
        label: "Dirt depth",
        hint: "Dirt layer thickness in voxels",
        path: &["world", "dirt_depth"],
        min: 0.0,
        max: 60.0,
        step: 1.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::CaveScale,
        category: Category::World,
        label: "Cave scale",
        hint: "Perlin noise scale for caves",
        path: &["world", "cave_scale"],
        min: 0.001,
        max: 0.2,
        step: 0.001,
        precision: 3,
        integer: false,
    },
    FieldDef {
        id: FieldId::CaveThreshold,
        category: Category::World,
        label: "Cave threshold",
        hint: "Noise threshold that carves caves",
        path: &["world", "cave_threshold"],
        min: 0.0,
        max: 1.0,
        step: 0.01,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::TerrainVariation,
        category: Category::World,
        label: "Terrain variation",
        hint: "Height range of hills and rough ground",
        path: &["world", "terrain_variation"],
        min: 0.0,
        max: 20.0,
        step: 1.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::TerrainDetail,
        category: Category::World,
        label: "Surface roughness",
        hint: "Small-scale bumps on top of the hills",
        path: &["world", "terrain_detail"],
        min: 0.0,
        max: 10.0,
        step: 0.5,
        precision: 1,
        integer: false,
    },
    FieldDef {
        id: FieldId::SunIlluminance,
        category: Category::Sky,
        label: "Sun intensity",
        hint: "Maximum directional sunlight",
        path: &["world", "light_illuminance"],
        min: 1000.0,
        max: 130000.0,
        step: 1000.0,
        precision: 0,
        integer: false,
    },
    FieldDef {
        id: FieldId::DayLength,
        category: Category::Sky,
        label: "Day length",
        hint: "Seconds for one full day/night cycle",
        path: &["sky", "day_length_seconds"],
        min: 30.0,
        max: 7200.0,
        step: 30.0,
        precision: 0,
        integer: false,
    },
    FieldDef {
        id: FieldId::StartTime,
        category: Category::Sky,
        label: "Start time",
        hint: "Hour of day at spawn (0-24)",
        path: &["sky", "start_time_hours"],
        min: 0.0,
        max: 24.0,
        step: 0.5,
        precision: 1,
        integer: false,
    },
    FieldDef {
        id: FieldId::MoonIlluminance,
        category: Category::Sky,
        label: "Moon intensity",
        hint: "Directional moonlight at night",
        path: &["sky", "moon_illuminance"],
        min: 0.0,
        max: 5000.0,
        step: 10.0,
        precision: 0,
        integer: false,
    },
    FieldDef {
        id: FieldId::AmbientDay,
        category: Category::Sky,
        label: "Day ambient",
        hint: "Ambient fill light during the day",
        path: &["sky", "ambient_day"],
        min: 0.0,
        max: 1000.0,
        step: 5.0,
        precision: 0,
        integer: false,
    },
    FieldDef {
        id: FieldId::AmbientNight,
        category: Category::Sky,
        label: "Night ambient",
        hint: "Ambient fill light at night",
        path: &["sky", "ambient_night"],
        min: 0.0,
        max: 1000.0,
        step: 5.0,
        precision: 0,
        integer: false,
    },
    FieldDef {
        id: FieldId::StarBrightness,
        category: Category::Sky,
        label: "Star brightness",
        hint: "Brightness of the procedural star field",
        path: &["sky", "star_brightness"],
        min: 0.0,
        max: 2000.0,
        step: 5.0,
        precision: 0,
        integer: false,
    },
    FieldDef {
        id: FieldId::BiomeScale,
        category: Category::Biomes,
        label: "Biome scale",
        hint: "Size of biome regions; smaller is larger",
        path: &["biomes", "scale"],
        min: 0.0005,
        max: 0.02,
        step: 0.0005,
        precision: 4,
        integer: false,
    },
    FieldDef {
        id: FieldId::BiomeForestThreshold,
        category: Category::Biomes,
        label: "Forest threshold",
        hint: "Noise below this value is dark forest",
        path: &["biomes", "forest_threshold"],
        min: -1.0,
        max: 1.0,
        step: 0.01,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::BiomeFenThreshold,
        category: Category::Biomes,
        label: "Fen threshold",
        hint: "Noise below this value is blood fen",
        path: &["biomes", "fen_threshold"],
        min: -1.0,
        max: 1.0,
        step: 0.01,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::BiomeForestTrees,
        category: Category::Biomes,
        label: "Forest tree density",
        hint: "Tree spawn multiplier in the dark forest",
        path: &["biomes", "forest_tree_factor"],
        min: 0.0,
        max: 3.0,
        step: 0.05,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::BiomeFenTrees,
        category: Category::Biomes,
        label: "Fen tree density",
        hint: "Tree spawn multiplier in the blood fen",
        path: &["biomes", "fen_tree_factor"],
        min: 0.0,
        max: 3.0,
        step: 0.05,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::BiomeAshTrees,
        category: Category::Biomes,
        label: "Waste tree density",
        hint: "Tree spawn multiplier in the ashen waste",
        path: &["biomes", "ash_tree_factor"],
        min: 0.0,
        max: 3.0,
        step: 0.05,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::FogVisibility,
        category: Category::Atmosphere,
        label: "Fog visibility",
        hint: "Distance before fog becomes thick",
        path: &["atmosphere", "fog_visibility"],
        min: 10.0,
        max: 200.0,
        step: 1.0,
        precision: 0,
        integer: false,
    },
    FieldDef {
        id: FieldId::AmbientVolume,
        category: Category::Atmosphere,
        label: "Ambient volume",
        hint: "Volume of wind and distant drone",
        path: &["atmosphere", "ambient_volume"],
        min: 0.0,
        max: 1.0,
        step: 0.01,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::FireVolume,
        category: Category::Atmosphere,
        label: "Fire volume",
        hint: "Volume of campfire crackle",
        path: &["atmosphere", "fire_volume"],
        min: 0.0,
        max: 1.0,
        step: 0.01,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::AmbientMotes,
        category: Category::Atmosphere,
        label: "Ambient motes",
        hint: "Number of drifting ash and ember particles",
        path: &["atmosphere", "motes"],
        min: 0.0,
        max: 512.0,
        step: 4.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::FireParticles,
        category: Category::Atmosphere,
        label: "Fire particles",
        hint: "Flames, embers and smoke per campfire",
        path: &["atmosphere", "fire_particles"],
        min: 0.0,
        max: 64.0,
        step: 1.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::NeedsHungerDrain,
        category: Category::Needs,
        label: "Hunger drain",
        hint: "Hunger lost per second while idle",
        path: &["needs", "hunger_per_second"],
        min: 0.0,
        max: 5.0,
        step: 0.01,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::NeedsSprintMultiplier,
        category: Category::Needs,
        label: "Sprint speed",
        hint: "Movement multiplier while sprinting",
        path: &["needs", "sprint_multiplier"],
        min: 1.0,
        max: 3.0,
        step: 0.05,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::NeedsSprintHunger,
        category: Category::Needs,
        label: "Sprint hunger",
        hint: "Hunger drain multiplier while sprinting",
        path: &["needs", "sprint_hunger_multiplier"],
        min: 1.0,
        max: 5.0,
        step: 0.1,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::NeedsMoveFatigue,
        category: Category::Needs,
        label: "Walk fatigue",
        hint: "Fatigue gained per second while walking",
        path: &["needs", "fatigue_per_second_moving"],
        min: 0.0,
        max: 10.0,
        step: 0.05,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::NeedsSprintFatigue,
        category: Category::Needs,
        label: "Sprint fatigue",
        hint: "Fatigue gained per second while sprinting",
        path: &["needs", "fatigue_per_second_sprinting"],
        min: 0.0,
        max: 10.0,
        step: 0.1,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::NeedsWorkFatigue,
        category: Category::Needs,
        label: "Work fatigue",
        hint: "Fatigue gained per second while mining",
        path: &["needs", "fatigue_per_second_working"],
        min: 0.0,
        max: 10.0,
        step: 0.1,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::NeedsRecovery,
        category: Category::Needs,
        label: "Fatigue recovery",
        hint: "Fatigue recovered per second while resting",
        path: &["needs", "fatigue_recovery_per_second"],
        min: 0.0,
        max: 10.0,
        step: 0.1,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::NeedsSpeedPenalty,
        category: Category::Needs,
        label: "Fatigue penalty",
        hint: "Move speed lost at maximum fatigue",
        path: &["needs", "fatigue_speed_penalty"],
        min: 0.0,
        max: 0.9,
        step: 0.05,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::NeedsDayTemperature,
        category: Category::Needs,
        label: "Day temperature",
        hint: "Body temperature target during the day",
        path: &["needs", "day_temperature"],
        min: -20.0,
        max: 50.0,
        step: 1.0,
        precision: 1,
        integer: false,
    },
    FieldDef {
        id: FieldId::NeedsNightTemperature,
        category: Category::Needs,
        label: "Night temperature",
        hint: "Body temperature target at night",
        path: &["needs", "night_temperature"],
        min: -20.0,
        max: 50.0,
        step: 1.0,
        precision: 1,
        integer: false,
    },
    FieldDef {
        id: FieldId::NeedsFireHeat,
        category: Category::Needs,
        label: "Campfire warmth",
        hint: "Temperature added next to a campfire",
        path: &["needs", "fire_heat"],
        min: 0.0,
        max: 50.0,
        step: 1.0,
        precision: 1,
        integer: false,
    },
    FieldDef {
        id: FieldId::SpoilageRawMeat,
        category: Category::Spoilage,
        label: "Raw meat",
        hint: "Seconds before raw meat spoils",
        path: &["spoilage", "seconds", "raw_meat"],
        min: 30.0,
        max: 7200.0,
        step: 30.0,
        precision: 0,
        integer: false,
    },
    FieldDef {
        id: FieldId::SpoilageCookedMeat,
        category: Category::Spoilage,
        label: "Cooked meat",
        hint: "Seconds before cooked meat spoils",
        path: &["spoilage", "seconds", "cooked_meat"],
        min: 30.0,
        max: 14400.0,
        step: 30.0,
        precision: 0,
        integer: false,
    },
    FieldDef {
        id: FieldId::SpoilageDriedMeat,
        category: Category::Spoilage,
        label: "Dried meat",
        hint: "Seconds before dried meat spoils",
        path: &["spoilage", "seconds", "dried_meat"],
        min: 60.0,
        max: 28800.0,
        step: 60.0,
        precision: 0,
        integer: false,
    },
    FieldDef {
        id: FieldId::CampfireMinBranches,
        category: Category::Campfire,
        label: "Branches needed",
        hint: "Minimum branches for a campfire",
        path: &["campfire", "min_branches"],
        min: 2.0,
        max: 10.0,
        step: 1.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::CampfireBranchRadius,
        category: Category::Campfire,
        label: "Branch radius",
        hint: "Voxel radius used to gather branches",
        path: &["campfire", "branch_radius"],
        min: 1.0,
        max: 20.0,
        step: 1.0,
        precision: 0,
        integer: false,
    },
    FieldDef {
        id: FieldId::CampfireBranchBurn,
        category: Category::Campfire,
        label: "Branch burn time",
        hint: "Seconds of fire from one branch",
        path: &["campfire", "branch_burn_seconds"],
        min: 5.0,
        max: 600.0,
        step: 5.0,
        precision: 0,
        integer: false,
    },
    FieldDef {
        id: FieldId::CampfireMaxFuel,
        category: Category::Campfire,
        label: "Maximum fuel",
        hint: "Longest burn time after refuelling",
        path: &["campfire", "max_fuel_seconds"],
        min: 30.0,
        max: 3600.0,
        step: 30.0,
        precision: 0,
        integer: false,
    },
    FieldDef {
        id: FieldId::CampfireHeatRadius,
        category: Category::Campfire,
        label: "Heat radius",
        hint: "How far campfire warmth reaches",
        path: &["campfire", "heat_radius"],
        min: 0.0,
        max: 20.0,
        step: 0.5,
        precision: 1,
        integer: false,
    },
    FieldDef {
        id: FieldId::CampfireLightIntensity,
        category: Category::Campfire,
        label: "Light intensity",
        hint: "Campfire light power in lumens",
        path: &["campfire", "light_intensity"],
        min: 0.0,
        max: 10000.0,
        step: 100.0,
        precision: 0,
        integer: false,
    },
    FieldDef {
        id: FieldId::CampfireLightRange,
        category: Category::Campfire,
        label: "Light range",
        hint: "Campfire light cut-off distance",
        path: &["campfire", "light_range"],
        min: 0.0,
        max: 50.0,
        step: 0.5,
        precision: 1,
        integer: false,
    },
    FieldDef {
        id: FieldId::CampfireCooldown,
        category: Category::Campfire,
        label: "Interaction cooldown",
        hint: "Delay between campfire interactions",
        path: &["campfire", "cooldown"],
        min: 0.0,
        max: 2.0,
        step: 0.05,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::LoadRadius,
        category: Category::Streaming,
        label: "Load radius",
        hint: "Chunks loaded around the player",
        path: &["streaming", "load_radius"],
        min: 1.0,
        max: 32.0,
        step: 1.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::UnloadRadius,
        category: Category::Streaming,
        label: "Unload radius",
        hint: "Chunks unloaded beyond this distance",
        path: &["streaming", "unload_radius"],
        min: 1.0,
        max: 40.0,
        step: 1.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::VerticalLoadRadius,
        category: Category::Streaming,
        label: "Vertical radius",
        hint: "Chunks loaded above and below",
        path: &["streaming", "vertical_load_radius"],
        min: 0.0,
        max: 16.0,
        step: 1.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::DamagePerSecond,
        category: Category::Mining,
        label: "Mining damage",
        hint: "Base damage per second",
        path: &["mining", "damage_per_second"],
        min: 0.1,
        max: 30.0,
        step: 0.5,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::MaxMiningDistance,
        category: Category::Mining,
        label: "Mining reach",
        hint: "Maximum mining distance",
        path: &["mining", "max_distance"],
        min: 1.0,
        max: 20.0,
        step: 0.5,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::TreeHitsWithoutAxe,
        category: Category::Mining,
        label: "Tree hits",
        hint: "Hits to fell a tree without an axe",
        path: &["mining", "tree_hits_without_axe"],
        min: 1.0,
        max: 20.0,
        step: 1.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::BuildingMaxDistance,
        category: Category::Building,
        label: "Placement reach",
        hint: "Maximum placement distance",
        path: &["building", "max_distance"],
        min: 1.0,
        max: 30.0,
        step: 0.5,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::BuildingConsumePerPlacement,
        category: Category::Building,
        label: "Items per placement",
        hint: "Items spent per placed object",
        path: &["building", "consume_per_placement"],
        min: 0.0,
        max: 10.0,
        step: 1.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::CraftingMaxDistance,
        category: Category::Crafting,
        label: "Crafting reach",
        hint: "Maximum workbench interaction distance",
        path: &["crafting", "max_distance"],
        min: 1.0,
        max: 20.0,
        step: 0.5,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::CraftingCooldown,
        category: Category::Crafting,
        label: "Crafting cooldown",
        hint: "Delay between crafting actions",
        path: &["crafting", "cooldown"],
        min: 0.0,
        max: 2.0,
        step: 0.05,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::MobCount,
        category: Category::Mobs,
        label: "Animal count",
        hint: "Maximum animals alive at once",
        path: &["mobs", "max_count"],
        min: 1.0,
        max: 32.0,
        step: 1.0,
        precision: 0,
        integer: true,
    },
    FieldDef {
        id: FieldId::MobSpawnInterval,
        category: Category::Mobs,
        label: "Spawn interval",
        hint: "Seconds between animal spawn attempts",
        path: &["mobs", "spawn_interval"],
        min: 0.2,
        max: 5.0,
        step: 0.1,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::MobSpawnNear,
        category: Category::Mobs,
        label: "Spawn near",
        hint: "Closest animal spawn distance",
        path: &["mobs", "spawn_min_distance"],
        min: 2.0,
        max: 40.0,
        step: 1.0,
        precision: 1,
        integer: false,
    },
    FieldDef {
        id: FieldId::MobSpawnFar,
        category: Category::Mobs,
        label: "Spawn far",
        hint: "Farthest animal spawn distance",
        path: &["mobs", "spawn_max_distance"],
        min: 5.0,
        max: 80.0,
        step: 1.0,
        precision: 1,
        integer: false,
    },
    FieldDef {
        id: FieldId::MobDespawnDistance,
        category: Category::Mobs,
        label: "Despawn distance",
        hint: "Animals farther away than this disappear",
        path: &["mobs", "despawn_distance"],
        min: 10.0,
        max: 120.0,
        step: 1.0,
        precision: 1,
        integer: false,
    },
    FieldDef {
        id: FieldId::MobWalkSpeed,
        category: Category::Mobs,
        label: "Walk speed",
        hint: "Animal wandering speed",
        path: &["mobs", "walk_speed"],
        min: 0.1,
        max: 6.0,
        step: 0.1,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::MobFleeSpeed,
        category: Category::Mobs,
        label: "Flee speed",
        hint: "Animal running speed",
        path: &["mobs", "flee_speed"],
        min: 0.5,
        max: 10.0,
        step: 0.1,
        precision: 2,
        integer: false,
    },
    FieldDef {
        id: FieldId::MobAttackDamage,
        category: Category::Mobs,
        label: "Strike damage",
        hint: "Damage dealt by one player strike",
        path: &["mobs", "attack_damage"],
        min: 0.5,
        max: 20.0,
        step: 0.5,
        precision: 1,
        integer: false,
    },
];

impl FieldDef {
    fn clamp(&self, value: f64) -> f64 {
        let value = value.clamp(self.min, self.max);
        let factor = 10f64.powi(self.precision as i32);
        (value * factor).round() / factor
    }
    fn format(&self, value: f64) -> String {
        format!("{:.*}", self.precision, value)
    }
}

fn field_def(id: FieldId) -> &'static FieldDef {
    FIELD_DEFS
        .iter()
        .find(|def| def.id == id)
        .expect("every field has a definition")
}

fn field_get(cfg: &GameConfig, id: FieldId) -> f64 {
    match id {
        FieldId::WindowWidth => cfg.window.width as f64,
        FieldId::WindowHeight => cfg.window.height as f64,
        FieldId::MoveSpeed => cfg.player.move_speed as f64,
        FieldId::Sensitivity => cfg.player.sensitivity as f64,
        FieldId::SpawnX => cfg.player.spawn_x as f64,
        FieldId::SpawnY => cfg.player.spawn_y as f64,
        FieldId::SpawnZ => cfg.player.spawn_z as f64,
        FieldId::SpawnClearRadius => cfg.player.spawn_clear_radius as f64,
        FieldId::Gravity => cfg.player.gravity as f64,
        FieldId::JumpSpeed => cfg.player.jump_speed as f64,
        FieldId::PlayerRadius => cfg.player.player_radius as f64,
        FieldId::PlayerHeight => cfg.player.player_height as f64,
        FieldId::EyeHeight => cfg.player.eye_height as f64,
        FieldId::StepHeight => cfg.player.step_height as f64,
        FieldId::MaxFallSpeed => cfg.player.max_fall_speed as f64,
        FieldId::Seed => cfg.world.seed as f64,
        FieldId::TerrainHeight => cfg.world.terrain_height as f64,
        FieldId::GrassDepth => cfg.world.grass_depth as f64,
        FieldId::DirtDepth => cfg.world.dirt_depth as f64,
        FieldId::CaveScale => cfg.world.cave_scale,
        FieldId::CaveThreshold => cfg.world.cave_threshold,
        FieldId::TerrainVariation => cfg.world.terrain_variation as f64,
        FieldId::TerrainDetail => cfg.world.terrain_detail as f64,
        FieldId::BiomeScale => cfg.biomes.scale,
        FieldId::BiomeForestThreshold => cfg.biomes.forest_threshold as f64,
        FieldId::BiomeFenThreshold => cfg.biomes.fen_threshold as f64,
        FieldId::BiomeForestTrees => cfg.biomes.forest_tree_factor as f64,
        FieldId::BiomeFenTrees => cfg.biomes.fen_tree_factor as f64,
        FieldId::BiomeAshTrees => cfg.biomes.ash_tree_factor as f64,
        FieldId::FogVisibility => cfg.atmosphere.fog_visibility as f64,
        FieldId::AmbientVolume => cfg.atmosphere.ambient_volume as f64,
        FieldId::FireVolume => cfg.atmosphere.fire_volume as f64,
        FieldId::AmbientMotes => cfg.atmosphere.motes as f64,
        FieldId::FireParticles => cfg.atmosphere.fire_particles as f64,
        FieldId::SunIlluminance => cfg.world.light_illuminance as f64,
        FieldId::DayLength => cfg.sky.day_length_seconds as f64,
        FieldId::StartTime => cfg.sky.start_time_hours as f64,
        FieldId::MoonIlluminance => cfg.sky.moon_illuminance as f64,
        FieldId::AmbientDay => cfg.sky.ambient_day as f64,
        FieldId::AmbientNight => cfg.sky.ambient_night as f64,
        FieldId::StarBrightness => cfg.sky.star_brightness as f64,
        FieldId::NeedsHungerDrain => cfg.needs.hunger_per_second as f64,
        FieldId::NeedsSprintMultiplier => cfg.needs.sprint_multiplier as f64,
        FieldId::NeedsSprintHunger => cfg.needs.sprint_hunger_multiplier as f64,
        FieldId::NeedsMoveFatigue => cfg.needs.fatigue_per_second_moving as f64,
        FieldId::NeedsSprintFatigue => cfg.needs.fatigue_per_second_sprinting as f64,
        FieldId::NeedsWorkFatigue => cfg.needs.fatigue_per_second_working as f64,
        FieldId::NeedsRecovery => cfg.needs.fatigue_recovery_per_second as f64,
        FieldId::NeedsSpeedPenalty => cfg.needs.fatigue_speed_penalty as f64,
        FieldId::NeedsDayTemperature => cfg.needs.day_temperature as f64,
        FieldId::NeedsNightTemperature => cfg.needs.night_temperature as f64,
        FieldId::NeedsFireHeat => cfg.needs.fire_heat as f64,
        FieldId::SpoilageRawMeat => cfg
            .spoilage
            .seconds
            .get("raw_meat")
            .copied()
            .unwrap_or(240.0) as f64,
        FieldId::SpoilageCookedMeat => cfg
            .spoilage
            .seconds
            .get("cooked_meat")
            .copied()
            .unwrap_or(900.0) as f64,
        FieldId::SpoilageDriedMeat => cfg
            .spoilage
            .seconds
            .get("dried_meat")
            .copied()
            .unwrap_or(1800.0) as f64,
        FieldId::CampfireMinBranches => cfg.campfire.min_branches as f64,
        FieldId::CampfireBranchRadius => cfg.campfire.branch_radius as f64,
        FieldId::CampfireBranchBurn => cfg.campfire.branch_burn_seconds as f64,
        FieldId::CampfireMaxFuel => cfg.campfire.max_fuel_seconds as f64,
        FieldId::CampfireHeatRadius => cfg.campfire.heat_radius as f64,
        FieldId::CampfireLightIntensity => cfg.campfire.light_intensity as f64,
        FieldId::CampfireLightRange => cfg.campfire.light_range as f64,
        FieldId::CampfireCooldown => cfg.campfire.cooldown as f64,
        FieldId::LoadRadius => cfg.streaming.load_radius as f64,
        FieldId::UnloadRadius => cfg.streaming.unload_radius as f64,
        FieldId::VerticalLoadRadius => cfg.streaming.vertical_load_radius as f64,
        FieldId::DamagePerSecond => cfg.mining.damage_per_second as f64,
        FieldId::MaxMiningDistance => cfg.mining.max_distance as f64,
        FieldId::TreeHitsWithoutAxe => cfg.mining.tree_hits_without_axe as f64,
        FieldId::BuildingMaxDistance => cfg.building.max_distance as f64,
        FieldId::BuildingConsumePerPlacement => cfg.building.consume_per_placement as f64,
        FieldId::CraftingMaxDistance => cfg.crafting.max_distance as f64,
        FieldId::CraftingCooldown => cfg.crafting.cooldown as f64,
        FieldId::MobCount => cfg.mobs.max_count as f64,
        FieldId::MobSpawnInterval => cfg.mobs.spawn_interval as f64,
        FieldId::MobSpawnNear => cfg.mobs.spawn_min_distance as f64,
        FieldId::MobSpawnFar => cfg.mobs.spawn_max_distance as f64,
        FieldId::MobDespawnDistance => cfg.mobs.despawn_distance as f64,
        FieldId::MobWalkSpeed => cfg.mobs.walk_speed as f64,
        FieldId::MobFleeSpeed => cfg.mobs.flee_speed as f64,
        FieldId::MobAttackDamage => cfg.mobs.attack_damage as f64,
    }
}

fn values_from_config(cfg: &GameConfig) -> HashMap<FieldId, f64> {
    FIELD_DEFS
        .iter()
        .map(|def| (def.id, def.clamp(field_get(cfg, def.id))))
        .collect()
}

// ---------- launcher state ----------

#[derive(Resource)]
struct LauncherData {
    path: PathBuf,
    values: HashMap<FieldId, f64>,
    edited: HashSet<FieldId>,
    base_raw: String,
    status: String,
    status_error: bool,
    registry: ModRegistry,
    selected_mod: Option<String>,
    confirm_remove: Option<String>,
    effective_error: Option<String>,
    mods_revision: u64,
    language: Language,
}

impl LauncherData {
    fn new(path: PathBuf, cfg: &GameConfig) -> Self {
        let base_raw = std::fs::read_to_string(&path).unwrap_or_default();
        let registry = ModRegistry::load(&mods::mods_dir());
        let effective_error = registry.apply(&base_raw).err();
        let selected_mod = registry
            .mods
            .iter()
            .find(|installed| installed.enabled)
            .or_else(|| registry.mods.first())
            .map(|installed| installed.id());
        let language = Language::from_config(&cfg.ui.language).unwrap_or_default();
        let status = if registry.mods.is_empty() {
            tr(language, "Ready. The base world is loaded.").to_string()
        } else {
            tr_args(
                language,
                "Ready. {count} mods installed, {active} active.",
                &[
                    ("count", registry.mods.len().to_string()),
                    ("active", registry.enabled_count().to_string()),
                ],
            )
        };

        Self {
            path,
            values: values_from_config(cfg),
            edited: HashSet::new(),
            base_raw,
            status,
            status_error: false,
            registry,
            selected_mod,
            confirm_remove: None,
            effective_error,
            mods_revision: 1,
            language,
        }
    }

    fn tr(&self, english: &'static str) -> &'static str {
        tr(self.language, english)
    }

    fn tr_args(&self, english: &'static str, args: &[(&str, String)]) -> String {
        tr_args(self.language, english, args)
    }

    /// Persists `[ui] language` immediately so the choice survives closing the
    /// launcher, even before any numeric settings are saved.
    fn set_language(&mut self, language: Language) -> Result<(), String> {
        if self.language == language {
            return Ok(());
        }
        i18n::save_language(&self.path, language)?;
        self.base_raw = std::fs::read_to_string(&self.path).unwrap_or_default();
        self.language = language;
        self.touch_mods();
        self.info(tr_args(
            language,
            "Language set to {language}.",
            &[("language", language.native_name().to_string())],
        ));
        Ok(())
    }

    fn get(&self, id: FieldId) -> f64 {
        self.values
            .get(&id)
            .copied()
            .unwrap_or_else(|| field_def(id).min)
    }

    fn set(&mut self, id: FieldId, value: f64) {
        let def = field_def(id);
        self.values.insert(id, def.clamp(value));
        self.edited.insert(id);
        self.normalize();
    }

    fn adjust(&mut self, id: FieldId, delta: f64) {
        let value = self.get(id) + delta;
        self.set(id, value);
    }

    fn normalize(&mut self) {
        let load = self.get(FieldId::LoadRadius);
        if self.get(FieldId::UnloadRadius) <= load {
            let def = field_def(FieldId::UnloadRadius);
            self.values
                .insert(FieldId::UnloadRadius, def.clamp(load + 1.0));
            self.edited.insert(FieldId::UnloadRadius);
        }

        let height = self.get(FieldId::PlayerHeight);
        if self.get(FieldId::EyeHeight) > height {
            let def = field_def(FieldId::EyeHeight);
            self.values.insert(FieldId::EyeHeight, def.clamp(height));
            self.edited.insert(FieldId::EyeHeight);
        }

        let forest = self.get(FieldId::BiomeForestThreshold);
        if self.get(FieldId::BiomeFenThreshold) < forest {
            let def = field_def(FieldId::BiomeFenThreshold);
            self.values
                .insert(FieldId::BiomeFenThreshold, def.clamp(forest));
            self.edited.insert(FieldId::BiomeFenThreshold);
        }
    }

    fn info(&mut self, status: impl Into<String>) {
        self.status = status.into();
        self.status_error = false;
    }

    fn fail(&mut self, status: impl Into<String>) {
        self.status = status.into();
        self.status_error = true;
    }

    fn display_status(&self) -> String {
        if self.status_error {
            self.status.clone()
        } else if let Some(error) = &self.effective_error {
            self.tr_args(
                "Mod configuration error: {error}",
                &[("error", error.clone())],
            )
        } else if self.edited.is_empty() {
            self.status.clone()
        } else {
            self.tr_args(
                "{status}  ·  {count} unsaved changes",
                &[
                    ("status", self.status.clone()),
                    ("count", self.edited.len().to_string()),
                ],
            )
        }
    }

    fn status_color(&self) -> Color {
        if self.status_error || self.effective_error.is_some() {
            DANGER
        } else if self.edited.is_empty() {
            SUCCESS
        } else {
            ACCENT
        }
    }

    fn touch_mods(&mut self) {
        self.mods_revision = self.mods_revision.wrapping_add(1);
    }

    fn refresh_effective(&mut self) {
        self.effective_error = self.registry.apply(&self.base_raw).err();
    }

    fn reload_from_disk(&mut self) -> Result<(), String> {
        let path_string = self.path.to_string_lossy().to_string();
        let cfg = GameConfig::try_load(&path_string)?;
        let raw = std::fs::read_to_string(&self.path)
            .map_err(|error| format!("Could not read {}: {error}", self.path.display()))?;
        self.values = values_from_config(&cfg);
        self.edited.clear();
        self.base_raw = raw;
        self.language = Language::from_config(&cfg.ui.language).unwrap_or_default();
        self.registry.refresh();
        if let Some(selected) = &self.selected_mod
            && self.registry.find(selected).is_none()
        {
            self.selected_mod = None;
        }
        if self.selected_mod.is_none() {
            self.selected_mod = self
                .registry
                .mods
                .iter()
                .find(|installed| installed.enabled)
                .or_else(|| self.registry.mods.first())
                .map(|installed| installed.id());
        }
        self.confirm_remove = None;
        self.refresh_effective();
        self.touch_mods();
        Ok(())
    }

    fn save(&mut self) -> Result<(), String> {
        save_values(&self.path, &self.values, &self.edited)?;
        self.base_raw = std::fs::read_to_string(&self.path)
            .map_err(|error| format!("Could not read {}: {error}", self.path.display()))?;
        self.edited.clear();
        self.refresh_effective();
        Ok(())
    }

    fn rescan_mods(&mut self) {
        self.registry.refresh();
        if let Some(selected) = &self.selected_mod
            && self.registry.find(selected).is_none()
        {
            self.selected_mod = None;
        }
        if self.selected_mod.is_none() {
            self.selected_mod = self
                .registry
                .mods
                .iter()
                .find(|installed| installed.enabled)
                .or_else(|| self.registry.mods.first())
                .map(|installed| installed.id());
        }
        self.confirm_remove = None;
        self.refresh_effective();
        self.touch_mods();
    }

    fn select_mod(&mut self, id: &str) {
        self.selected_mod = Some(id.to_string());
        self.confirm_remove = None;
        self.touch_mods();
    }

    fn toggle_mod(&mut self, id: &str) -> Result<String, String> {
        let installed = self
            .registry
            .find(id)
            .ok_or_else(|| self.tr_args("Unknown mod: {id}", &[("id", id.to_string())]))?;
        let enabled = installed.enabled;
        let name = installed.name();
        self.registry.set_enabled(id, !enabled)?;
        self.selected_mod = Some(id.to_string());
        self.confirm_remove = None;
        self.refresh_effective();
        self.touch_mods();
        Ok(self.tr_args(
            if enabled {
                "{name} disabled."
            } else {
                "{name} enabled."
            },
            &[("name", name)],
        ))
    }

    fn remove_mod(&mut self, id: &str) -> Result<String, String> {
        let name = self
            .registry
            .find(id)
            .map(|installed| installed.name())
            .unwrap_or_else(|| id.to_string());
        self.registry.remove(id)?;
        self.selected_mod = self
            .registry
            .mods
            .iter()
            .find(|installed| installed.enabled)
            .or_else(|| self.registry.mods.first())
            .map(|installed| installed.id());
        self.confirm_remove = None;
        self.refresh_effective();
        self.touch_mods();
        Ok(self.tr_args("Removed {name}.", &[("name", name)]))
    }

    fn create_example_mod(&mut self) -> Result<String, String> {
        let folder = mods::create_example_mod(&self.registry.dir)?;
        self.registry.refresh();
        let id = self
            .registry
            .mods
            .iter()
            .find(|installed| installed.folder == folder)
            .map(|installed| installed.id())
            .ok_or_else(|| {
                self.tr("The new example mod could not be read back")
                    .to_string()
            })?;
        self.selected_mod = Some(id);
        self.confirm_remove = None;
        self.refresh_effective();
        self.touch_mods();
        Ok(self
            .tr("Created an example mod. Edit its mod.toml, then press Rescan.")
            .to_string())
    }

    fn import_mod(&mut self, source: &Path) -> Result<String, String> {
        let id = mods::import_path(&self.registry.dir, source)?;
        self.registry.refresh();
        self.selected_mod = Some(id.clone());
        self.confirm_remove = None;
        self.refresh_effective();
        self.touch_mods();
        Ok(self.tr_args("Installed {id}.", &[("id", id)]))
    }

    fn active_mod_count(&self) -> usize {
        self.registry.enabled_count()
    }

    fn enabled_mod_names(&self) -> Vec<String> {
        let mut mods: Vec<_> = self
            .registry
            .mods
            .iter()
            .filter(|installed| installed.enabled && installed.is_ready())
            .collect();
        mods.sort_by_key(|installed| (installed.priority(), installed.id()));
        mods.into_iter().map(|installed| installed.name()).collect()
    }
}

impl Default for LauncherUi {
    fn default() -> Self {
        let screen = match std::env::var("VOXEL_LAUNCHER_SCREEN")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "settings" => Screen::Settings,
            "mods" | "mod" | "modcenter" => Screen::Mods,
            _ => Screen::Home,
        };
        Self {
            screen,
            category: Category::World,
        }
    }
}

#[derive(Resource)]
struct LauncherUi {
    screen: Screen,
    category: Category,
}

#[derive(Resource, Clone)]
struct LauncherFonts {
    regular: Handle<Font>,
    medium: Handle<Font>,
    semibold: Handle<Font>,
}

impl LauncherFonts {
    fn load(asset_server: &AssetServer) -> Self {
        Self {
            regular: asset_server.load(FONT_REGULAR),
            medium: asset_server.load(FONT_MEDIUM),
            semibold: asset_server.load(FONT_SEMIBOLD),
        }
    }
}

// ---------- components ----------

#[derive(Component)]
struct LauncherShell;

#[derive(Resource, Clone)]
struct LauncherImages {
    backdrop: Handle<Image>,
    campfire: Handle<Image>,
}

#[derive(Component)]
struct ScreenRoot(Screen);

#[derive(Component)]
struct NavButton(Screen);

#[derive(Component)]
struct LanguageButton(Language);

#[derive(Component)]
struct NavLabel(Screen);

#[derive(Component, Clone, Copy)]
struct ButtonPalette {
    normal: Color,
    hover: Color,
    pressed: Color,
    border_normal: Color,
    border_hover: Color,
}

#[derive(Clone, Copy)]
enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
    DangerGhost,
}

impl ButtonKind {
    fn palette(self) -> ButtonPalette {
        match self {
            ButtonKind::Primary => ButtonPalette {
                normal: ACCENT,
                hover: ACCENT_BRIGHT,
                pressed: ACCENT_DARK,
                border_normal: ACCENT,
                border_hover: ACCENT_BRIGHT,
            },
            ButtonKind::Secondary => ButtonPalette {
                normal: CARD_HOVER,
                hover: TRACK,
                pressed: CARD,
                border_normal: STROKE,
                border_hover: STROKE_STRONG,
            },
            ButtonKind::Ghost => ButtonPalette {
                normal: Color::NONE,
                hover: CARD,
                pressed: CARD_HOVER,
                border_normal: STROKE,
                border_hover: STROKE_STRONG,
            },
            ButtonKind::Danger => ButtonPalette {
                normal: DANGER_DARK,
                hover: DANGER,
                pressed: DANGER_DARK,
                border_normal: DANGER,
                border_hover: DANGER,
            },
            ButtonKind::DangerGhost => ButtonPalette {
                normal: Color::NONE,
                hover: DANGER_DARK,
                pressed: DANGER_DARK,
                border_normal: STROKE,
                border_hover: DANGER,
            },
        }
    }

    fn text_color(self) -> Color {
        match self {
            ButtonKind::Primary => BG_DEEP,
            ButtonKind::Danger => DANGER,
            ButtonKind::Ghost | ButtonKind::DangerGhost => MUTED,
            ButtonKind::Secondary => TEXT,
        }
    }
}

#[derive(Component)]
struct StatusText;

#[derive(Component)]
struct StatusDot;

#[derive(Component)]
struct HeaderModsText;

#[derive(Component)]
struct FooterPathText;

#[derive(Component, Clone, Copy)]
enum HomeStat {
    Seed,
    Fog,
    Mods,
    DayLength,
    Warmth,
    FireRange,
}

#[derive(Component)]
struct HomeModNames;

#[derive(Component, Clone, Copy)]
struct Ember {
    x: f32,
    y: f32,
    speed: f32,
    drift: f32,
    phase: f32,
    alpha: f32,
}

#[derive(Component)]
struct CategoryTab(Category);

#[derive(Component)]
struct CategoryLabel(Category);

#[derive(Component)]
struct CategoryCount(Category);

#[derive(Component)]
struct CategoryCountLabel(Category);

#[derive(Component)]
struct CategoryPanel(Category);

#[derive(Component)]
struct FieldValueLabel(FieldId);

#[derive(Component)]
struct StepperButton {
    field: FieldId,
    delta: f64,
}

#[derive(Component)]
struct SliderField(FieldId);

#[derive(Component)]
struct FieldThumb(FieldId);

#[derive(Component)]
struct SliderFill(FieldId);

#[derive(Component)]
struct FieldCard(FieldId);

#[derive(Component)]
struct FieldEditedDot(FieldId);

#[derive(Component)]
struct SettingsScroll;

#[derive(Component)]
struct SaveButton;

#[derive(Component)]
struct ReloadButton;

#[derive(Component)]
struct OpenEditorButton;

#[derive(Component)]
struct PlayButton;

#[derive(Component)]
struct OpenModsButton;

#[derive(Component)]
struct RescanModsButton;

#[derive(Component)]
struct NewModButton;

#[derive(Component)]
struct OpenModsFolderButton;

#[derive(Component)]
struct ModListRoot;

#[derive(Component)]
struct ModDetailsRoot;

#[derive(Component)]
struct LoadOrderRoot;

#[derive(Component)]
struct ModCountText;

#[derive(Component)]
struct ModEnabledText;

#[derive(Component)]
struct ModHealthBadge;

#[derive(Component)]
struct ModHealthText;

#[derive(Component)]
struct ModSelectButton(String);

#[derive(Component)]
struct ModToggleButton(String);

#[derive(Component)]
struct ModRemoveButton(String);

#[derive(Component)]
struct ModOpenFolderButton(String);

// ---------- run ----------

pub fn run() {
    let path = PathBuf::from(config_path());
    let path_string = path.to_string_lossy().to_string();
    let cfg = match GameConfig::try_load(&path_string) {
        Ok(cfg) => cfg,
        Err(error) => {
            eprintln!("{error}");
            eprintln!(
                "Open {} and fix the error, then start the launcher again.",
                path.display()
            );
            std::process::exit(1);
        }
    };

    let data = LauncherData::new(path, &cfg);

    App::new()
        .insert_resource(data)
        .init_resource::<LauncherUi>()
        .insert_resource(ClearColor(BG_DEEP))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Voxel Survival".to_string(),
                resolution: WindowResolution::new(1280, 720),
                resizable: true,
                ..default()
            }),
            ..default()
        }))
        .add_systems(Startup, setup_launcher)
        .add_systems(PreUpdate, rebuild_shell_on_language_change)
        .add_systems(
            Update,
            (
                sync_screen_ui,
                sync_nav_ui,
                sync_category_ui,
                sync_field_labels,
                sync_sliders,
                sync_thumbs,
                sync_slider_fills,
                sync_field_edits,
                sync_status,
                sync_header_mods,
                sync_home_stats,
                sync_mod_summary,
            ),
        )
        .add_systems(
            Update,
            (
                rebuild_mod_list,
                rebuild_mod_details,
                rebuild_load_order,
                update_button_hover,
                animate_embers,
                handle_file_drop,
                reset_settings_scroll,
                style_scrollbar_thumbs,
                launcher_hotkeys,
                capture_dev_screenshot,
            ),
        )
        .add_observer(slider_self_update)
        .add_observer(on_slider_change)
        .add_observer(on_stepper_activate)
        .add_observer(on_category_activate)
        .add_observer(on_nav_activate)
        .add_observer(on_language_activate)
        .add_observer(on_save_activate)
        .add_observer(on_reload_activate)
        .add_observer(on_open_editor_activate)
        .add_observer(on_play_activate)
        .add_observer(on_open_mods_activate)
        .add_observer(on_rescan_mods_activate)
        .add_observer(on_new_mod_activate)
        .add_observer(on_open_mods_folder_activate)
        .add_observer(on_mod_select_activate)
        .add_observer(on_mod_toggle_activate)
        .add_observer(on_mod_remove_activate)
        .add_observer(on_mod_open_folder_activate)
        .run();
}

// ---------- helpers ----------

fn text_bundle(
    text: impl Into<String>,
    font: &Handle<Font>,
    size: f32,
    color: Color,
) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font: font.clone().into(),
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        Pickable::IGNORE,
    )
}

fn spawn_button(
    parent: &mut ChildSpawnerCommands<'_>,
    label: &str,
    kind: ButtonKind,
    fonts: &LauncherFonts,
    height: f32,
    marker: impl Component,
) {
    let palette = kind.palette();
    parent
        .spawn((
            UiButton,
            Hovered::default(),
            ActivateOnPress,
            Node {
                height: Val::Px(height),
                padding: UiRect::axes(Val::Px(16.0), Val::Px(0.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(palette.normal),
            BorderColor::all(palette.border_normal),
            palette,
            marker,
        ))
        .with_child(text_bundle(
            label,
            &fonts.medium,
            if height >= 44.0 { 13.0 } else { 11.5 },
            kind.text_color(),
        ));
}

fn spawn_divider(parent: &mut ChildSpawnerCommands<'_>, color: Color) {
    parent.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(1.0),
            ..default()
        },
        BackgroundColor(color),
        Pickable::IGNORE,
    ));
}

fn spawn_scrollbar(parent: &mut ChildSpawnerCommands<'_>, target: Entity) {
    parent
        .spawn((
            Node {
                width: Val::Px(5.0),
                height: Val::Percent(100.0),
                flex_shrink: 0.0,
                ..default()
            },
            Scrollbar {
                target,
                orientation: ControlOrientation::Vertical,
                min_thumb_length: 28.0,
            },
            BackgroundColor(Color::NONE),
        ))
        .with_child((
            Hovered::default(),
            BackgroundColor(STROKE_STRONG),
            ScrollbarThumb {
                border_radius: BorderRadius::all(Val::Px(2.5)),
                ..default()
            },
        ));
}

fn shorten(text: &str, limit: usize) -> String {
    let mut chars = text.chars();
    let short: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        format!("{short}…")
    } else {
        short
    }
}

// ---------- generated art ----------

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    let t = ((value - edge0) / (edge1 - edge0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash_u32(mut value: u32) -> u32 {
    value ^= value >> 16;
    value = value.wrapping_mul(0x7feb_352d);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846c_a68b);
    value ^= value >> 16;
    value
}

fn hash01(x: u32, y: u32) -> f32 {
    let value = hash_u32(
        x.wrapping_mul(0x9e37_79b9)
            .wrapping_add(y.wrapping_mul(0x85eb_ca6b))
            .wrapping_add(0x1656_67b1),
    );
    value as f32 / u32::MAX as f32
}

fn value_noise(u: f32, v: f32, scale: f32) -> f32 {
    let x = u * scale;
    let y = v * scale;
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let fx = (x - x.floor()).powi(2) * (3.0 - 2.0 * (x - x.floor()));
    let fy = (y - y.floor()).powi(2) * (3.0 - 2.0 * (y - y.floor()));

    let a = hash01(x0, y0);
    let b = hash01(x0 + 1, y0);
    let c = hash01(x0, y0 + 1);
    let d = hash01(x0 + 1, y0 + 1);
    let top = a + (b - a) * fx;
    let bottom = c + (d - c) * fx;
    top + (bottom - top) * fy
}

fn make_backdrop_image() -> Image {
    const WIDTH: u32 = 1280;
    const HEIGHT: u32 = 800;
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);

    for y in 0..HEIGHT {
        let v = y as f32 / (HEIGHT - 1) as f32;
        for x in 0..WIDTH {
            let u = x as f32 / (WIDTH - 1) as f32;

            // A dark, cold sky fading into warm ash near the bottom.
            let horizon = smoothstep(0.18, 0.95, v);
            let mut r = 0.030 + 0.040 * horizon;
            let mut g = 0.032 + 0.023 * horizon;
            let mut b = 0.042 + 0.010 * horizon;

            // Firelight low and to the right.
            let dx = u - 0.76;
            let dy = (v - 0.82) * 1.35;
            let glow = (1.0 - (dx * dx + dy * dy).sqrt() / 0.62).max(0.0);
            let glow = glow * glow * (3.0 - 2.0 * glow);
            r += 0.255 * glow;
            g += 0.108 * glow;
            b += 0.026 * glow;

            // A second, weaker glow on the left so the composition breathes.
            let dx = u - 0.08;
            let dy = (v - 1.02) * 1.4;
            let glow = (1.0 - (dx * dx + dy * dy).sqrt() / 0.46).max(0.0);
            let glow = glow * glow * (3.0 - 2.0 * glow);
            r += 0.065 * glow;
            g += 0.034 * glow;
            b += 0.014 * glow;

            // Distant ridge line.
            let ridge = 0.78 + 0.035 * (u * 7.0 + 1.3).sin() + 0.016 * (u * 23.0 + 0.4).sin();
            if v > ridge {
                let depth = smoothstep(ridge, ridge + 0.12, v);
                r *= 1.0 - 0.55 * depth;
                g *= 1.0 - 0.58 * depth;
                b *= 1.0 - 0.55 * depth;
            }

            // Thin drifting haze around the horizon.
            let haze = (-((v - 0.65) / 0.085).powi(2)).exp()
                * (0.55 + 0.45 * (u * 11.0 + (v * 13.0).sin()).sin())
                * 0.020;
            r += haze;
            g += haze * 0.92;
            b += haze * 0.78;

            // Broad cloud noise, very subtle.
            let clouds = value_noise(u, v, 7.0) * 0.010 + value_noise(u, v, 21.0) * 0.004;
            r += clouds * 1.10;
            g += clouds;
            b += clouds * 0.85;

            // A light dusting of stars in the upper sky.
            if v < 0.58 {
                let star = hash01(x / 2, y / 2);
                if star > 0.9985 {
                    let brightness = (star - 0.9985) / 0.0015;
                    r += brightness * 0.28;
                    g += brightness * 0.31;
                    b += brightness * 0.36;
                }
            }

            // Film grain.
            let grain = (hash01(x, y) - 0.5) * 0.011;
            r += grain;
            g += grain;
            b += grain;

            // Vignette.
            let vx = (u - 0.5) * 1.24;
            let vy = (v - 0.48) * 1.08;
            let vignette = (1.0 - (vx * vx + vy * vy).sqrt() * 0.78).clamp(0.32, 1.0);
            r *= vignette;
            g *= vignette;
            b *= vignette;

            pixels.push((r.clamp(0.0, 1.0) * 255.0).round() as u8);
            pixels.push((g.clamp(0.0, 1.0) * 255.0).round() as u8);
            pixels.push((b.clamp(0.0, 1.0) * 255.0).round() as u8);
            pixels.push(255);
        }
    }

    Image::new(
        Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

fn make_campfire_image() -> Image {
    const WIDTH: u32 = 640;
    const HEIGHT: u32 = 360;
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);

    for y in 0..HEIGHT {
        let v = y as f32 / (HEIGHT - 1) as f32;
        for x in 0..WIDTH {
            let u = x as f32 / (WIDTH - 1) as f32;

            let mut r = 0.034 + 0.018 * v;
            let mut g = 0.032 + 0.012 * v;
            let mut b = 0.040 + 0.008 * v;

            // Warm aura around the fire.
            let dx = u - 0.5;
            let dy = (v - 0.72) * 1.6;
            let aura = (1.0 - (dx * dx + dy * dy).sqrt() / 0.52).max(0.0);
            let aura = aura * aura * (3.0 - 2.0 * aura);
            r += 0.38 * aura;
            g += 0.17 * aura;
            b += 0.04 * aura;

            // Soft ground shadow.
            let ground = smoothstep(0.70, 0.93, v);
            r *= 1.0 - 0.32 * ground;
            g *= 1.0 - 0.36 * ground;
            b *= 1.0 - 0.32 * ground;

            // Flame body, built from an irregular tapering shape.
            let t = (0.79 - v) / 0.30;
            if (0.0..=1.0).contains(&t) {
                let narrow = (1.0 - t).powf(0.72);
                let wobble =
                    1.0 + 0.17 * (u * 37.0 + t * 9.0).sin() + 0.09 * (u * 71.0 - t * 17.0).sin();
                let half_width = (0.045 + 0.085 * narrow) * wobble;
                let distance = (u - 0.5 - 0.018 * (t * 9.0).sin()).abs() / half_width.max(0.001);
                if distance < 1.0 {
                    let core = (1.0 - distance).powf(0.8);
                    let height_fade = (1.0 - t).sqrt();
                    let heat = (core * height_fade).clamp(0.0, 1.0);
                    r += 0.72 * heat + 0.18;
                    g += 0.46 * heat + 0.03;
                    b += 0.09 * heat;
                }
            }

            // Two charred logs crossing below the flame.
            let log = |ax: f32, ay: f32, bx: f32, by: f32| -> f32 {
                let abx = bx - ax;
                let aby = by - ay;
                let apx = u - ax;
                let apy = v - ay;
                let length = abx * abx + aby * aby;
                let t = ((apx * abx + apy * aby) / length).clamp(0.0, 1.0);
                let px = ax + abx * t;
                let py = ay + aby * t;
                ((u - px) * (u - px) + (v - py) * (v - py)).sqrt()
            };
            let log_distance = log(0.30, 0.79, 0.70, 0.86).min(log(0.70, 0.79, 0.31, 0.87));
            if log_distance < 0.026 {
                let edge = (1.0 - log_distance / 0.026).clamp(0.0, 1.0);
                let ember = ((u * 83.0 + v * 41.0).sin() * 0.5 + 0.5) * 0.18;
                r = 0.12 + 0.30 * edge + ember;
                g = 0.063 + 0.095 * edge + ember * 0.45;
                b = 0.035 + 0.030 * edge;
            }

            // Sparks above the flame.
            if (0.18..0.76).contains(&v) {
                let spark = hash01(x / 3, y / 3);
                let column = (-((u - 0.5) / 0.16).powi(2)).exp();
                if spark > 0.9965 && column > 0.12 {
                    let brightness = ((spark - 0.9965) / 0.0035).clamp(0.0, 1.0);
                    r += brightness * 0.85;
                    g += brightness * 0.42;
                    b += brightness * 0.10;
                }
            }

            // Vignette.
            let vx = u - 0.5;
            let vy = v - 0.48;
            let vignette = (1.0 - (vx * vx + vy * vy).sqrt() * 1.05).clamp(0.25, 1.0);
            r *= vignette;
            g *= vignette;
            b *= vignette;

            // Grain.
            let grain = (hash01(x, y) - 0.5) * 0.012;
            r += grain;
            g += grain;
            b += grain;

            pixels.push((r.clamp(0.0, 1.0) * 255.0).round() as u8);
            pixels.push((g.clamp(0.0, 1.0) * 255.0).round() as u8);
            pixels.push((b.clamp(0.0, 1.0) * 255.0).round() as u8);
            pixels.push(255);
        }
    }

    Image::new(
        Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

// ---------- spawn UI ----------

fn setup_launcher(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    data: Res<LauncherData>,
    ui: Res<LauncherUi>,
) {
    let fonts = LauncherFonts::load(&asset_server);
    let images = LauncherImages {
        backdrop: images.add(make_backdrop_image()),
        campfire: images.add(make_campfire_image()),
    };

    commands.insert_resource(fonts.clone());
    commands.insert_resource(images.clone());
    commands.spawn(Camera2d);
    spawn_launcher_shell(&mut commands, &data, &ui, &fonts, &images);
}

fn spawn_launcher_shell(
    commands: &mut Commands,
    data: &LauncherData,
    ui: &LauncherUi,
    fonts: &LauncherFonts,
    images: &LauncherImages,
) {
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                ..default()
            },
            BackgroundColor(BG_DEEP),
            LauncherShell,
        ))
        .with_children(|root| {
            root.spawn((
                ImageNode {
                    image: images.backdrop.clone(),
                    image_mode: NodeImageMode::Stretch,
                    ..default()
                },
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.020, 0.017, 0.015, 0.42)),
                Pickable::IGNORE,
            ));
            spawn_embers(root);

            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                display: Display::Grid,
                grid_template_rows: vec![
                    RepeatedGridTrack::px(1, 84.0),
                    RepeatedGridTrack::flex(1, 1.0),
                    RepeatedGridTrack::px(1, 76.0),
                ],
                grid_template_columns: vec![RepeatedGridTrack::flex(1, 1.0)],
                ..default()
            })
            .with_children(|shell| {
                spawn_header(shell, &ui, &data, &fonts);
                shell
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        min_height: Val::Px(0.0),
                        display: Display::Grid,
                        grid_template_rows: vec![RepeatedGridTrack::flex(1, 1.0)],
                        grid_template_columns: vec![RepeatedGridTrack::flex(1, 1.0)],
                        ..default()
                    })
                    .with_children(|content| {
                        spawn_home_screen(content, &ui, &data, &fonts, images.campfire.clone());
                        spawn_settings_screen(content, &ui, &data, &fonts);
                        spawn_mods_screen(content, &ui, &data, &fonts);
                    });
                spawn_footer(shell, &data, &fonts);
            });
        });
}

fn spawn_embers(parent: &mut ChildSpawnerCommands<'_>) {
    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                overflow: Overflow::clip(),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|layer| {
            for index in 0..30u32 {
                let x = hash01(index.wrapping_mul(3).wrapping_add(7), 19);
                let y = hash01(index.wrapping_mul(7).wrapping_add(11), 41);
                let speed = 0.010 + hash01(index, 5) * 0.024;
                let drift = 0.006 + hash01(index, 9) * 0.022;
                let phase = hash01(index, 13) * std::f32::consts::TAU;
                let alpha = 0.12 + hash01(index, 17) * 0.38;
                let size = 1.5 + hash01(index, 23) * 2.5;
                layer.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(x * 100.0),
                        bottom: Val::Percent(y * 100.0),
                        width: Val::Px(size),
                        height: Val::Px(size),
                        border_radius: BorderRadius::all(Val::Px(size)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(1.0, 0.62, 0.24, alpha)),
                    Ember {
                        x,
                        y,
                        speed,
                        drift,
                        phase,
                        alpha,
                    },
                    Pickable::IGNORE,
                ));
            }
        });
}

fn spawn_header(
    parent: &mut ChildSpawnerCommands<'_>,
    ui: &LauncherUi,
    data: &LauncherData,
    fonts: &LauncherFonts,
) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(84.0),
                min_height: Val::Px(84.0),
                padding: UiRect::axes(Val::Px(28.0), Val::Px(0.0)),
                border: UiRect::bottom(Val::Px(1.0)),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: Val::Px(24.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.027, 0.024, 0.022, 0.78)),
            BorderColor::all(STROKE),
        ))
        .with_children(|header| {
            header
                .spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(12.0),
                    ..default()
                })
                .with_children(|brand| {
                    brand
                        .spawn((
                            Node {
                                width: Val::Px(38.0),
                                height: Val::Px(38.0),
                                border_radius: BorderRadius::all(Val::Px(11.0)),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(ACCENT),
                        ))
                        .with_child(text_bundle("V", &fonts.semibold, 18.0, BG_DEEP));
                    brand
                        .spawn(Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(1.0),
                            ..default()
                        })
                        .with_children(|text| {
                            text.spawn(text_bundle("VOXEL SURVIVAL", &fonts.semibold, 17.0, TEXT));
                            text.spawn(text_bundle(
                                data.tr("KEEP THE FIRE BURNING"),
                                &fonts.medium,
                                9.0,
                                MUTED,
                            ));
                        });
                });

            header
                .spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|nav| {
                    for (screen, label) in [
                        (Screen::Home, "Home"),
                        (Screen::Settings, "Settings"),
                        (Screen::Mods, "Mod Center"),
                    ] {
                        let active = ui.screen == screen;
                        nav.spawn((
                            UiButton,
                            Hovered::default(),
                            ActivateOnPress,
                            NavButton(screen),
                            Node {
                                height: Val::Px(34.0),
                                padding: UiRect::axes(Val::Px(14.0), Val::Px(0.0)),
                                border_radius: BorderRadius::all(Val::Px(8.0)),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(if active { CARD } else { Color::NONE }),
                        ))
                        .with_child((
                            Text::new(data.tr(label)),
                            TextFont {
                                font: fonts.medium.clone().into(),
                                font_size: FontSize::Px(12.0),
                                ..default()
                            },
                            TextColor(if active { TEXT } else { MUTED }),
                            NavLabel(screen),
                            Pickable::IGNORE,
                        ));
                    }
                });

            header
                .spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(14.0),
                    ..default()
                })
                .with_children(|meta| {
                    spawn_language_toggle(meta, data.language, fonts);
                    meta.spawn((
                        Node {
                            width: Val::Px(1.0),
                            height: Val::Px(20.0),
                            ..default()
                        },
                        BackgroundColor(STROKE),
                        Pickable::IGNORE,
                    ));
                    meta.spawn((
                        Text::new(format!(
                            "{} {}",
                            data.active_mod_count(),
                            data.tr(if data.active_mod_count() == 1 {
                                "MOD ACTIVE"
                            } else {
                                "MODS ACTIVE"
                            })
                        )),
                        TextFont {
                            font: fonts.medium.clone().into(),
                            font_size: FontSize::Px(9.5),
                            ..default()
                        },
                        TextColor(ACCENT),
                        HeaderModsText,
                        Pickable::IGNORE,
                    ));
                    meta.spawn((
                        Node {
                            width: Val::Px(1.0),
                            height: Val::Px(20.0),
                            ..default()
                        },
                        BackgroundColor(STROKE),
                        Pickable::IGNORE,
                    ));
                    meta.spawn(text_bundle("v0.1.0", &fonts.regular, 10.5, FAINT));
                });
        });
}

fn spawn_language_toggle(
    parent: &mut ChildSpawnerCommands<'_>,
    current: Language,
    fonts: &LauncherFonts,
) {
    parent
        .spawn((
            Node {
                height: Val::Px(26.0),
                padding: UiRect::all(Val::Px(2.0)),
                align_items: AlignItems::Center,
                column_gap: Val::Px(2.0),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(7.0)),
                ..default()
            },
            BackgroundColor(TRACK),
            BorderColor::all(STROKE),
        ))
        .with_children(|group| {
            for language in Language::ALL {
                let active = current == language;
                let base = if active { ACCENT } else { Color::NONE };
                let hover = if active { ACCENT_BRIGHT } else { CARD_HOVER };
                group
                    .spawn((
                        UiButton,
                        Hovered::default(),
                        ActivateOnPress,
                        LanguageButton(language),
                        Node {
                            width: Val::Px(30.0),
                            height: Val::Px(20.0),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            border_radius: BorderRadius::all(Val::Px(5.0)),
                            ..default()
                        },
                        BackgroundColor(base),
                        ButtonPalette::new(base, hover, base, Color::NONE, Color::NONE),
                    ))
                    .with_child(text_bundle(
                        language.code().to_uppercase(),
                        &fonts.medium,
                        8.5,
                        if active { BG_DEEP } else { MUTED },
                    ));
            }
        });
}

fn spawn_footer(parent: &mut ChildSpawnerCommands<'_>, data: &LauncherData, fonts: &LauncherFonts) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(76.0),
                min_height: Val::Px(76.0),
                padding: UiRect::axes(Val::Px(28.0), Val::Px(0.0)),
                border: UiRect::top(Val::Px(1.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: Val::Px(24.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.027, 0.024, 0.022, 0.88)),
            BorderColor::all(STROKE),
        ))
        .with_children(|bar| {
            bar.spawn(Node {
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                flex_grow: 1.0,
                min_width: Val::Px(0.0),
                row_gap: Val::Px(5.0),
                ..default()
            })
            .with_children(|status| {
                status
                    .spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(8.0),
                        ..default()
                    })
                    .with_children(|line| {
                        line.spawn((
                            Node {
                                width: Val::Px(7.0),
                                height: Val::Px(7.0),
                                border_radius: BorderRadius::all(Val::Px(4.0)),
                                flex_shrink: 0.0,
                                ..default()
                            },
                            BackgroundColor(data.status_color()),
                            StatusDot,
                        ));
                        line.spawn((
                            Text::new(data.display_status()),
                            TextFont {
                                font: fonts.regular.clone().into(),
                                font_size: FontSize::Px(12.0),
                                ..default()
                            },
                            TextColor(data.status_color()),
                            StatusText,
                            Pickable::IGNORE,
                        ));
                    });
                status.spawn((
                    Text::new(format!(
                        "{}  {}     ·     {}  {}",
                        data.tr("Config"),
                        data.path.display(),
                        data.tr("Mods"),
                        data.registry.dir.display()
                    )),
                    TextFont {
                        font: fonts.regular.clone().into(),
                        font_size: FontSize::Px(9.5),
                        ..default()
                    },
                    TextColor(FAINT),
                    FooterPathText,
                    Pickable::IGNORE,
                ));
            });

            bar.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|actions| {
                spawn_button(
                    actions,
                    data.tr("OPEN CONFIG"),
                    ButtonKind::Ghost,
                    fonts,
                    38.0,
                    OpenEditorButton,
                );
                spawn_button(
                    actions,
                    data.tr("RELOAD"),
                    ButtonKind::Ghost,
                    fonts,
                    38.0,
                    ReloadButton,
                );
                spawn_button(
                    actions,
                    data.tr("SAVE"),
                    ButtonKind::Secondary,
                    fonts,
                    38.0,
                    SaveButton,
                );
                spawn_button(
                    actions,
                    data.tr("PLAY"),
                    ButtonKind::Primary,
                    fonts,
                    38.0,
                    PlayButton,
                );
            });
        });
}

fn spawn_home_screen(
    parent: &mut ChildSpawnerCommands<'_>,
    ui: &LauncherUi,
    data: &LauncherData,
    fonts: &LauncherFonts,
    campfire: Handle<Image>,
) {
    parent
        .spawn((
            Node {
                display: if ui.screen == Screen::Home {
                    Display::Flex
                } else {
                    Display::None
                },
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                min_height: Val::Px(0.0),
                padding: UiRect::axes(Val::Px(44.0), Val::Px(28.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: Val::Px(36.0),
                ..default()
            },
            ScreenRoot(Screen::Home),
        ))
        .with_children(|home| {
            home.spawn(Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                flex_shrink: 1.0,
                max_width: Val::Px(700.0),
                row_gap: Val::Px(18.0),
                ..default()
            })
            .with_children(|hero| {
                hero.spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(10.0),
                    ..default()
                })
                .with_children(|eyebrow| {
                    eyebrow.spawn((
                        Node {
                            width: Val::Px(26.0),
                            height: Val::Px(1.0),
                            ..default()
                        },
                        BackgroundColor(ACCENT),
                        Pickable::IGNORE,
                    ));
                    eyebrow.spawn(text_bundle(
                        data.tr("A DARK FANTASY SURVIVAL SANDBOX"),
                        &fonts.medium,
                        10.0,
                        MUTED,
                    ));
                });

                hero.spawn((
                    Text::new(data.tr("Keep the fire\n")),
                    TextFont {
                        font: fonts.semibold.clone().into(),
                        font_size: FontSize::Px(58.0),
                        ..default()
                    },
                    TextColor(TEXT),
                    Pickable::IGNORE,
                ))
                .with_child((
                    TextSpan::new(data.tr("burning.")),
                    TextFont {
                        font: fonts.semibold.clone().into(),
                        font_size: FontSize::Px(58.0),
                        ..default()
                    },
                    TextColor(ACCENT),
                ));

                hero.spawn((
                    Text::new(data.tr(
                        "The forest is ash. The fen breathes red. Gather what warmth you can, \
                         shape the ground beneath your feet, and do not let the dark find you unarmed.",
                    )),
                    TextFont {
                        font: fonts.regular.clone().into(),
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(MUTED),
                    Node {
                        max_width: Val::Px(540.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));

                hero.spawn(text_bundle(
                    data.tr("MINE   ·   BUILD   ·   SURVIVE"),
                    &fonts.medium,
                    10.0,
                    FAINT,
                ));

                hero.spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(10.0),
                    margin: UiRect::top(Val::Px(4.0)),
                    ..default()
                })
                .with_children(|buttons| {
                    spawn_button(
                        buttons,
                        data.tr("ENTER THE WORLD"),
                        ButtonKind::Primary,
                        fonts,
                        48.0,
                        PlayButton,
                    );
                    spawn_button(
                        buttons,
                        data.tr("MOD CENTER"),
                        ButtonKind::Secondary,
                        fonts,
                        48.0,
                        OpenModsButton,
                    );
                });

                hero.spawn(text_bundle(
                    data.tr("The config is saved when you enter the world. Mods are applied on top."),
                    &fonts.regular,
                    10.5,
                    FAINT,
                ));
            });

            spawn_home_panel(home, data, fonts, campfire);
        });
}

fn spawn_home_panel(
    parent: &mut ChildSpawnerCommands<'_>,
    data: &LauncherData,
    fonts: &LauncherFonts,
    campfire: Handle<Image>,
) {
    parent
        .spawn((
            Node {
                width: Val::Px(396.0),
                height: Val::Px(500.0),
                flex_shrink: 0.0,
                flex_direction: FlexDirection::Column,
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(18.0)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(STROKE_STRONG),
            BoxShadow::new(
                Color::srgba(0.0, 0.0, 0.0, 0.42),
                Val::Px(0.0),
                Val::Px(18.0),
                Val::Px(0.0),
                Val::Px(32.0),
            ),
        ))
        .with_children(|panel| {
            panel
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Px(224.0),
                        flex_shrink: 0.0,
                        position_type: PositionType::Relative,
                        ..default()
                    },
                    BackgroundColor(BG_DEEP),
                ))
                .with_children(|art| {
                    art.spawn((
                        ImageNode {
                            image: campfire,
                            image_mode: NodeImageMode::Stretch,
                            ..default()
                        },
                        Node {
                            position_type: PositionType::Absolute,
                            width: Val::Percent(100.0),
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                    art.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            top: Val::Px(16.0),
                            left: Val::Px(18.0),
                            right: Val::Px(18.0),
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|top| {
                        top.spawn(text_bundle(data.tr("THE FIRE"), &fonts.medium, 9.5, ACCENT));
                        top.spawn(text_bundle(data.tr("BURNING"), &fonts.medium, 9.0, MUTED));
                    });
                    art.spawn(Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(18.0),
                        right: Val::Px(18.0),
                        bottom: Val::Px(16.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(2.0),
                        ..default()
                    })
                    .with_children(|caption| {
                        caption.spawn((
                            Text::new(data.tr_args(
                                "{count}° warmth",
                                &[("count", format!("{:.0}", data.get(FieldId::NeedsFireHeat)))],
                            )),
                            TextFont {
                                font: fonts.semibold.clone().into(),
                                font_size: FontSize::Px(25.0),
                                ..default()
                            },
                            TextColor(TEXT),
                            HomeStat::Warmth,
                            Pickable::IGNORE,
                        ));
                        caption.spawn((
                            Text::new(data.tr_args(
                                "{count} m of firelight",
                                &[(
                                    "count",
                                    format!("{:.0}", data.get(FieldId::CampfireLightRange)),
                                )],
                            )),
                            TextFont {
                                font: fonts.regular.clone().into(),
                                font_size: FontSize::Px(10.5),
                                ..default()
                            },
                            TextColor(MUTED),
                            HomeStat::FireRange,
                            Pickable::IGNORE,
                        ));
                    });
                });

            panel
                .spawn(Node {
                    width: Val::Percent(100.0),
                    padding: UiRect::all(Val::Px(18.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
                    flex_grow: 1.0,
                    ..default()
                })
                .with_children(|body| {
                    body.spawn(text_bundle(
                        data.tr("WORLD PROFILE"),
                        &fonts.medium,
                        9.5,
                        ACCENT,
                    ));
                    spawn_profile_row(
                        body,
                        data.tr("Seed"),
                        HomeStat::Seed,
                        format!("{:.0}", data.get(FieldId::Seed)),
                        fonts,
                    );
                    spawn_profile_row(
                        body,
                        data.tr("Fog visibility"),
                        HomeStat::Fog,
                        data.tr_args(
                            "{count} m",
                            &[("count", format!("{:.0}", data.get(FieldId::FogVisibility)))],
                        ),
                        fonts,
                    );
                    spawn_profile_row(
                        body,
                        data.tr("Day cycle"),
                        HomeStat::DayLength,
                        data.tr_args(
                            "{count} min",
                            &[(
                                "count",
                                format!("{:.0}", data.get(FieldId::DayLength) / 60.0),
                            )],
                        ),
                        fonts,
                    );
                    spawn_profile_row(
                        body,
                        data.tr("Mods"),
                        HomeStat::Mods,
                        data.tr_args(
                            "{count} active",
                            &[("count", data.active_mod_count().to_string())],
                        ),
                        fonts,
                    );

                    spawn_divider(body, STROKE);

                    let names = data.enabled_mod_names();
                    let names = if names.is_empty() {
                        data.tr("The base world, untouched.").to_string()
                    } else {
                        names.join("  ·  ")
                    };
                    body.spawn((
                        Text::new(names),
                        TextFont {
                            font: fonts.regular.clone().into(),
                            font_size: FontSize::Px(10.5),
                            ..default()
                        },
                        TextColor(MUTED),
                        HomeModNames,
                        Pickable::IGNORE,
                    ));
                });
        });
}

fn spawn_profile_row(
    parent: &mut ChildSpawnerCommands<'_>,
    label: &str,
    stat: HomeStat,
    value: String,
    fonts: &LauncherFonts,
) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(12.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn(text_bundle(label, &fonts.regular, 10.5, MUTED));
            row.spawn((
                Text::new(value),
                TextFont {
                    font: fonts.medium.clone().into(),
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(TEXT),
                stat,
                Pickable::IGNORE,
            ));
        });
}

fn spawn_settings_screen(
    parent: &mut ChildSpawnerCommands<'_>,
    ui: &LauncherUi,
    data: &LauncherData,
    fonts: &LauncherFonts,
) {
    parent
        .spawn((
            Node {
                display: if ui.screen == Screen::Settings {
                    Display::Flex
                } else {
                    Display::None
                },
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                min_height: Val::Px(0.0),
                padding: UiRect::axes(Val::Px(28.0), Val::Px(22.0)),
                column_gap: Val::Px(22.0),
                ..default()
            },
            ScreenRoot(Screen::Settings),
        ))
        .with_children(|settings| {
            spawn_settings_sidebar(settings, ui, data, fonts);
            spawn_settings_content(settings, ui, data, fonts);
        });
}

const CATEGORY_GROUPS: [(&str, &[Category]); 3] = [
    (
        "WORLD",
        &[
            Category::World,
            Category::Biomes,
            Category::Sky,
            Category::Atmosphere,
        ],
    ),
    (
        "SURVIVAL",
        &[
            Category::Player,
            Category::Physics,
            Category::Needs,
            Category::Mobs,
            Category::Campfire,
            Category::Spoilage,
            Category::Mining,
            Category::Building,
            Category::Crafting,
        ],
    ),
    ("SYSTEM", &[Category::Window, Category::Streaming]),
];

fn spawn_settings_sidebar(
    parent: &mut ChildSpawnerCommands<'_>,
    ui: &LauncherUi,
    data: &LauncherData,
    fonts: &LauncherFonts,
) {
    parent
        .spawn((
            Node {
                width: Val::Px(252.0),
                height: Val::Percent(100.0),
                flex_shrink: 0.0,
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(16.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(14.0)),
                row_gap: Val::Px(12.0),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(STROKE),
        ))
        .with_children(|sidebar| {
            sidebar.spawn(text_bundle(
                data.tr("CONFIGURE"),
                &fonts.medium,
                9.5,
                ACCENT,
            ));
            sidebar.spawn(text_bundle(
                data.tr("World tuning"),
                &fonts.semibold,
                23.0,
                TEXT,
            ));
            sidebar.spawn((
                Text::new(
                    data.tr("Every value writes back into the file without touching comments."),
                ),
                TextFont {
                    font: fonts.regular.clone().into(),
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(MUTED),
                Node {
                    margin: UiRect::bottom(Val::Px(4.0)),
                    ..default()
                },
                Pickable::IGNORE,
            ));

            sidebar
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    min_height: Val::Px(0.0),
                    display: Display::Grid,
                    grid_template_columns: vec![
                        RepeatedGridTrack::flex(1, 1.0),
                        RepeatedGridTrack::px(1, 5.0),
                    ],
                    grid_template_rows: vec![RepeatedGridTrack::flex(1, 1.0)],
                    column_gap: Val::Px(5.0),
                    ..default()
                })
                .with_children(|frame| {
                    let area = frame
                        .spawn((
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Percent(100.0),
                                min_height: Val::Px(0.0),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(3.0),
                                overflow: Overflow::scroll_y(),
                                padding: UiRect::right(Val::Px(2.0)),
                                ..default()
                            },
                            ScrollArea,
                        ))
                        .with_children(|list| {
                            for (group, categories) in CATEGORY_GROUPS {
                                list.spawn((
                                    Text::new(data.tr(group)),
                                    TextFont {
                                        font: fonts.medium.clone().into(),
                                        font_size: FontSize::Px(8.5),
                                        ..default()
                                    },
                                    TextColor(FAINT),
                                    Node {
                                        margin: UiRect::new(
                                            Val::Px(8.0),
                                            Val::Px(0.0),
                                            Val::Px(12.0),
                                            Val::Px(5.0),
                                        ),
                                        ..default()
                                    },
                                    Pickable::IGNORE,
                                ));
                                for category in categories {
                                    let label = CATEGORIES
                                        .iter()
                                        .find(|(item, _, _)| item == category)
                                        .map(|(_, label, _)| *label)
                                        .unwrap_or("Settings");
                                    let count = FIELD_DEFS
                                        .iter()
                                        .filter(|def| def.category == *category)
                                        .count();
                                    let active = ui.category == *category;
                                    list.spawn((
                                        UiButton,
                                        Hovered::default(),
                                        ActivateOnPress,
                                        CategoryTab(*category),
                                        Node {
                                            width: Val::Percent(100.0),
                                            height: Val::Px(33.0),
                                            padding: UiRect::axes(Val::Px(10.0), Val::Px(0.0)),
                                            border_radius: BorderRadius::all(Val::Px(7.0)),
                                            align_items: AlignItems::Center,
                                            column_gap: Val::Px(8.0),
                                            ..default()
                                        },
                                        BackgroundColor(if active {
                                            ACCENT_DARK
                                        } else {
                                            Color::NONE
                                        }),
                                    ))
                                    .with_children(|tab| {
                                        tab.spawn((
                                            Text::new(data.tr(label)),
                                            TextFont {
                                                font: fonts.medium.clone().into(),
                                                font_size: FontSize::Px(11.5),
                                                ..default()
                                            },
                                            TextColor(if active { TEXT } else { MUTED }),
                                            CategoryLabel(*category),
                                            Pickable::IGNORE,
                                        ));
                                        tab.spawn(Node {
                                            flex_grow: 1.0,
                                            ..default()
                                        });
                                        tab.spawn((
                                            Node {
                                                min_width: Val::Px(20.0),
                                                height: Val::Px(18.0),
                                                padding: UiRect::axes(Val::Px(5.0), Val::Px(0.0)),
                                                border_radius: BorderRadius::all(Val::Px(5.0)),
                                                justify_content: JustifyContent::Center,
                                                align_items: AlignItems::Center,
                                                ..default()
                                            },
                                            BackgroundColor(if active { ACCENT } else { TRACK }),
                                            CategoryCount(*category),
                                        ))
                                        .with_child((
                                            Text::new(count.to_string()),
                                            TextFont {
                                                font: fonts.medium.clone().into(),
                                                font_size: FontSize::Px(8.5),
                                                ..default()
                                            },
                                            TextColor(if active { BG_DEEP } else { MUTED }),
                                            CategoryCountLabel(*category),
                                            Pickable::IGNORE,
                                        ));
                                    });
                                }
                            }
                        })
                        .id();
                    spawn_scrollbar(frame, area);
                });

            sidebar.spawn((
                Text::new(data.tr("Hold Shift for larger steps, Ctrl for fine steps.")),
                TextFont {
                    font: fonts.regular.clone().into(),
                    font_size: FontSize::Px(9.5),
                    ..default()
                },
                TextColor(FAINT),
                Pickable::IGNORE,
            ));
        });
}

fn spawn_settings_content(
    parent: &mut ChildSpawnerCommands<'_>,
    ui: &LauncherUi,
    data: &LauncherData,
    fonts: &LauncherFonts,
) {
    parent
        .spawn(Node {
            flex_grow: 1.0,
            height: Val::Percent(100.0),
            min_width: Val::Px(0.0),
            flex_direction: FlexDirection::Column,
            ..default()
        })
        .with_children(|content| {
            content
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    min_height: Val::Px(0.0),
                    display: Display::Grid,
                    grid_template_columns: vec![
                        RepeatedGridTrack::flex(1, 1.0),
                        RepeatedGridTrack::px(1, 6.0),
                    ],
                    grid_template_rows: vec![RepeatedGridTrack::flex(1, 1.0)],
                    column_gap: Val::Px(6.0),
                    ..default()
                })
                .with_children(|frame| {
                    let area = frame
                        .spawn((
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Percent(100.0),
                                min_height: Val::Px(0.0),
                                flex_direction: FlexDirection::Column,
                                overflow: Overflow::scroll_y(),
                                padding: UiRect::right(Val::Px(8.0)),
                                ..default()
                            },
                            ScrollArea,
                            SettingsScroll,
                        ))
                        .with_children(|scroll| {
                            for (category, label, description) in CATEGORIES {
                                let active = ui.category == category;
                                scroll
                                    .spawn((
                                        Node {
                                            display: if active {
                                                Display::Flex
                                            } else {
                                                Display::None
                                            },
                                            width: Val::Percent(100.0),
                                            flex_direction: FlexDirection::Column,
                                            row_gap: Val::Px(16.0),
                                            ..default()
                                        },
                                        CategoryPanel(category),
                                    ))
                                    .with_children(|panel| {
                                        panel
                                            .spawn(Node {
                                                width: Val::Percent(100.0),
                                                justify_content: JustifyContent::SpaceBetween,
                                                align_items: AlignItems::FlexEnd,
                                                column_gap: Val::Px(18.0),
                                                ..default()
                                            })
                                            .with_children(|head| {
                                                head.spawn(Node {
                                                    flex_direction: FlexDirection::Column,
                                                    row_gap: Val::Px(4.0),
                                                    flex_grow: 1.0,
                                                    ..default()
                                                })
                                                .with_children(|titles| {
                                                    titles.spawn(text_bundle(
                                                        data.tr(label),
                                                        &fonts.semibold,
                                                        28.0,
                                                        TEXT,
                                                    ));
                                                    titles.spawn((
                                                        Text::new(data.tr(description)),
                                                        TextFont {
                                                            font: fonts.regular.clone().into(),
                                                            font_size: FontSize::Px(11.5),
                                                            ..default()
                                                        },
                                                        TextColor(MUTED),
                                                        Pickable::IGNORE,
                                                    ));
                                                });
                                                let count = FIELD_DEFS
                                                    .iter()
                                                    .filter(|def| def.category == category)
                                                    .count();
                                                head.spawn((
                                                    Node {
                                                        height: Val::Px(25.0),
                                                        padding: UiRect::axes(
                                                            Val::Px(10.0),
                                                            Val::Px(0.0),
                                                        ),
                                                        border_radius: BorderRadius::all(Val::Px(
                                                            99.0,
                                                        )),
                                                        border: UiRect::all(Val::Px(1.0)),
                                                        align_items: AlignItems::Center,
                                                        ..default()
                                                    },
                                                    BackgroundColor(CARD),
                                                    BorderColor::all(STROKE),
                                                ))
                                                .with_child((
                                                    Text::new(data.tr_args(
                                                        "{count} PARAMETERS",
                                                        &[("count", count.to_string())],
                                                    )),
                                                    TextFont {
                                                        font: fonts.medium.clone().into(),
                                                        font_size: FontSize::Px(8.5),
                                                        ..default()
                                                    },
                                                    TextColor(MUTED),
                                                    Pickable::IGNORE,
                                                ));
                                            });

                                        panel
                                            .spawn(Node {
                                                width: Val::Percent(100.0),
                                                flex_direction: FlexDirection::Column,
                                                row_gap: Val::Px(8.0),
                                                ..default()
                                            })
                                            .with_children(|rows| {
                                                for def in FIELD_DEFS
                                                    .iter()
                                                    .filter(|def| def.category == category)
                                                {
                                                    spawn_field_row(rows, def, data, fonts);
                                                }
                                            });
                                    });
                            }
                        })
                        .id();
                    spawn_scrollbar(frame, area);
                });
        });
}

fn spawn_field_row(
    parent: &mut ChildSpawnerCommands<'_>,
    def: &FieldDef,
    data: &LauncherData,
    fonts: &LauncherFonts,
) {
    let value = data.get(def.id);
    let norm = ((value - def.min) / (def.max - def.min)).clamp(0.0, 1.0);
    let edited = data.edited.contains(&def.id);

    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                min_height: Val::Px(64.0),
                padding: UiRect::axes(Val::Px(16.0), Val::Px(11.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(10.0)),
                align_items: AlignItems::Center,
                column_gap: Val::Px(12.0),
                ..default()
            },
            BackgroundColor(CARD),
            BorderColor::all(if edited { STROKE_STRONG } else { STROKE }),
            FieldCard(def.id),
        ))
        .with_children(|row| {
            row.spawn(Node {
                width: Val::Px(240.0),
                flex_shrink: 0.0,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                ..default()
            })
            .with_children(|labels| {
                labels
                    .spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(7.0),
                        ..default()
                    })
                    .with_children(|title| {
                        title.spawn(text_bundle(data.tr(def.label), &fonts.medium, 12.5, TEXT));
                        title.spawn((
                            Node {
                                display: if edited { Display::Flex } else { Display::None },
                                width: Val::Px(5.0),
                                height: Val::Px(5.0),
                                border_radius: BorderRadius::all(Val::Px(3.0)),
                                ..default()
                            },
                            BackgroundColor(ACCENT),
                            FieldEditedDot(def.id),
                            Pickable::IGNORE,
                        ));
                    });
                labels.spawn((
                    Text::new(data.tr(def.hint)),
                    TextFont {
                        font: fonts.regular.clone().into(),
                        font_size: FontSize::Px(9.5),
                        ..default()
                    },
                    TextColor(FAINT),
                    Pickable::IGNORE,
                ));
            });

            row.spawn((
                Slider {
                    track_click: TrackClick::Snap,
                    ..default()
                },
                SliderValue(value as f32),
                SliderRange::new(def.min as f32, def.max as f32),
                SliderStep(def.step as f32),
                SliderPrecision(def.precision as i32),
                Node {
                    flex_grow: 1.0,
                    min_width: Val::Px(110.0),
                    height: Val::Px(18.0),
                    ..default()
                },
                SliderField(def.id),
            ))
            .with_children(|slider| {
                slider.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        top: Val::Px(6.0),
                        width: Val::Percent(100.0),
                        height: Val::Px(6.0),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                    BackgroundColor(TRACK),
                    Pickable::IGNORE,
                ));
                slider.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        top: Val::Px(6.0),
                        width: Val::Percent((norm * 100.0) as f32),
                        height: Val::Px(6.0),
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        ..default()
                    },
                    BackgroundColor(ACCENT),
                    SliderFill(def.id),
                    Pickable::IGNORE,
                ));
                slider.spawn((
                    SliderThumb,
                    FieldThumb(def.id),
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent((norm * 100.0) as f32),
                        top: Val::Px(1.0),
                        width: Val::Px(16.0),
                        height: Val::Px(16.0),
                        border_radius: BorderRadius::all(Val::Px(8.0)),
                        ..default()
                    },
                    BackgroundColor(ACCENT_BRIGHT),
                    BorderColor::all(BG_DEEP),
                ));
            });

            row.spawn((
                Text::new(def.format(value)),
                TextFont {
                    font: fonts.medium.clone().into(),
                    font_size: FontSize::Px(12.5),
                    ..default()
                },
                TextColor(ACCENT),
                TextLayout {
                    justify: Justify::Center,
                    ..default()
                },
                Node {
                    width: Val::Px(72.0),
                    flex_shrink: 0.0,
                    ..default()
                },
                FieldValueLabel(def.id),
                Pickable::IGNORE,
            ));

            spawn_step_button(row, "−", def.id, -def.step, fonts);
            spawn_step_button(row, "+", def.id, def.step, fonts);
        });
}

fn spawn_step_button(
    parent: &mut ChildSpawnerCommands<'_>,
    label: &str,
    field: FieldId,
    delta: f64,
    fonts: &LauncherFonts,
) {
    parent
        .spawn((
            UiButton,
            Hovered::default(),
            ActivateOnPress,
            Node {
                width: Val::Px(30.0),
                height: Val::Px(30.0),
                flex_shrink: 0.0,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(CARD_HOVER),
            BorderColor::all(STROKE),
            ButtonPalette::new(CARD_HOVER, TRACK, CARD, STROKE, STROKE_STRONG),
            StepperButton { field, delta },
        ))
        .with_child(text_bundle(label, &fonts.medium, 14.0, TEXT));
}

impl ButtonPalette {
    fn new(
        normal: Color,
        hover: Color,
        pressed: Color,
        border_normal: Color,
        border_hover: Color,
    ) -> Self {
        Self {
            normal,
            hover,
            pressed,
            border_normal,
            border_hover,
        }
    }
}

fn spawn_mods_screen(
    parent: &mut ChildSpawnerCommands<'_>,
    ui: &LauncherUi,
    data: &LauncherData,
    fonts: &LauncherFonts,
) {
    parent
        .spawn((
            Node {
                display: if ui.screen == Screen::Mods {
                    Display::Flex
                } else {
                    Display::None
                },
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                min_height: Val::Px(0.0),
                padding: UiRect::axes(Val::Px(28.0), Val::Px(20.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(14.0),
                ..default()
            },
            ScreenRoot(Screen::Mods),
        ))
        .with_children(|screen| {
            screen
                .spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(20.0),
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|head| {
                    head
                        .spawn(Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(2.0),
                            flex_grow: 1.0,
                            ..default()
                        })
                        .with_children(|titles| {
                            titles.spawn(text_bundle(data.tr("LIBRARY"), &fonts.medium, 9.5, ACCENT));
                            titles
                                .spawn(Node {
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(10.0),
                                    ..default()
                                })
                                .with_children(|line| {
                                    line.spawn(text_bundle(
                                        data.tr("Mod Center"),
                                        &fonts.semibold,
                                        28.0,
                                        TEXT,
                                    ));
                                    line.spawn((
                                        Node {
                                            height: Val::Px(22.0),
                                            padding: UiRect::axes(Val::Px(9.0), Val::Px(0.0)),
                                            border: UiRect::all(Val::Px(1.0)),
                                            border_radius: BorderRadius::all(Val::Px(99.0)),
                                            align_items: AlignItems::Center,
                                            ..default()
                                        },
                                        BackgroundColor(CARD),
                                        BorderColor::all(STROKE),
                                        ModHealthBadge,
                                    ))
                                    .with_child((
                                        Text::new(data.tr("CHECKING")),
                                        TextFont {
                                            font: fonts.medium.clone().into(),
                                            font_size: FontSize::Px(8.5),
                                            ..default()
                                        },
                                        TextColor(MUTED),
                                        ModHealthText,
                                        Pickable::IGNORE,
                                    ));
                                });
                            titles.spawn((
                                Text::new(data.tr(
                                    "Drop a mod folder or a .toml manifest anywhere in this window to install it.",
                                )),
                                TextFont {
                                    font: fonts.regular.clone().into(),
                                    font_size: FontSize::Px(10.5),
                                    ..default()
                                },
                                TextColor(MUTED),
                                Pickable::IGNORE,
                            ));
                        });
                    head.spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(8.0),
                        flex_shrink: 0.0,
                        ..default()
                    })
                    .with_children(|actions| {
                        spawn_button(
                            actions,
                            data.tr("OPEN FOLDER"),
                            ButtonKind::Ghost,
                            fonts,
                            36.0,
                            OpenModsFolderButton,
                        );
                        spawn_button(
                            actions,
                            data.tr("NEW MOD"),
                            ButtonKind::Secondary,
                            fonts,
                            36.0,
                            NewModButton,
                        );
                        spawn_button(
                            actions,
                            data.tr("RESCAN"),
                            ButtonKind::Primary,
                            fonts,
                            36.0,
                            RescanModsButton,
                        );
                    });
                });

            screen
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    min_height: Val::Px(0.0),
                    column_gap: Val::Px(16.0),
                    ..default()
                })
                .with_children(|body| {
                    body.spawn((
                        Node {
                            flex_grow: 1.0,
                            min_width: Val::Px(0.0),
                            height: Val::Percent(100.0),
                            flex_direction: FlexDirection::Column,
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(14.0)),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        BackgroundColor(PANEL),
                        BorderColor::all(STROKE),
                    ))
                    .with_children(|list| {
                        list.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::axes(Val::Px(16.0), Val::Px(12.0)),
                                border: UiRect::bottom(Val::Px(1.0)),
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BorderColor::all(STROKE),
                        ))
                        .with_children(|head| {
                            head.spawn(text_bundle(data.tr("INSTALLED"), &fonts.medium, 9.5, MUTED));
                            head
                                .spawn(Node {
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(12.0),
                                    ..default()
                                })
                                .with_children(|meta| {
                                    meta.spawn((
                                        Text::new(data.tr_args(
                                            "{count} installed",
                                            &[("count", data.registry.mods.len().to_string())],
                                        )),
                                        TextFont {
                                            font: fonts.regular.clone().into(),
                                            font_size: FontSize::Px(9.5),
                                            ..default()
                                        },
                                        TextColor(FAINT),
                                        ModCountText,
                                        Pickable::IGNORE,
                                    ));
                                    meta.spawn((
                                        Text::new(data.tr_args(
                                            "{count} enabled",
                                            &[("count", data.active_mod_count().to_string())],
                                        )),
                                        TextFont {
                                            font: fonts.medium.clone().into(),
                                            font_size: FontSize::Px(9.5),
                                            ..default()
                                        },
                                        TextColor(ACCENT),
                                        ModEnabledText,
                                        Pickable::IGNORE,
                                    ));
                                });
                        });

                        list
                            .spawn(Node {
                                width: Val::Percent(100.0),
                                flex_grow: 1.0,
                                min_height: Val::Px(0.0),
                                display: Display::Grid,
                                grid_template_columns: vec![
                                    RepeatedGridTrack::flex(1, 1.0),
                                    RepeatedGridTrack::px(1, 5.0),
                                ],
                                grid_template_rows: vec![RepeatedGridTrack::flex(1, 1.0)],
                                column_gap: Val::Px(4.0),
                                ..default()
                            })
                            .with_children(|frame| {
                                let area = frame
                                    .spawn((
                                        Node {
                                            width: Val::Percent(100.0),
                                            height: Val::Percent(100.0),
                                            min_height: Val::Px(0.0),
                                            flex_direction: FlexDirection::Column,
                                            row_gap: Val::Px(8.0),
                                            overflow: Overflow::scroll_y(),
                                            padding: UiRect::all(Val::Px(12.0)),
                                            ..default()
                                        },
                                        ScrollArea,
                                        ModListRoot,
                                    ))
                                    .id();
                                spawn_scrollbar(frame, area);
                            });
                    });

                    body.spawn(Node {
                        width: Val::Px(404.0),
                        height: Val::Percent(100.0),
                        flex_shrink: 0.0,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(14.0),
                        ..default()
                    })
                    .with_children(|side| {
                        side.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                flex_grow: 1.0,
                                min_height: Val::Px(0.0),
                                flex_direction: FlexDirection::Column,
                                border: UiRect::all(Val::Px(1.0)),
                                border_radius: BorderRadius::all(Val::Px(14.0)),
                                overflow: Overflow::scroll_y(),
                                scrollbar_width: 4.0,
                                padding: UiRect::all(Val::Px(18.0)),
                                ..default()
                            },
                            BackgroundColor(PANEL),
                            BorderColor::all(STROKE),
                            ScrollArea,
                            ModDetailsRoot,
                        ));

                        side.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Px(196.0),
                                min_height: Val::Px(196.0),
                                flex_direction: FlexDirection::Column,
                                border: UiRect::all(Val::Px(1.0)),
                                border_radius: BorderRadius::all(Val::Px(14.0)),
                                overflow: Overflow::scroll_y(),
                                scrollbar_width: 4.0,
                                padding: UiRect::all(Val::Px(16.0)),
                                ..default()
                            },
                            BackgroundColor(PANEL),
                            BorderColor::all(STROKE),
                            ScrollArea,
                            LoadOrderRoot,
                        ));
                    });
                });
        });
}
// ---------- UI sync ----------

fn rebuild_shell_on_language_change(
    mut commands: Commands,
    mut data: ResMut<LauncherData>,
    ui: Res<LauncherUi>,
    fonts: Res<LauncherFonts>,
    images: Res<LauncherImages>,
    shells: Query<Entity, With<LauncherShell>>,
    mut last: Local<Option<Language>>,
) {
    if *last == Some(data.language) {
        return;
    }
    let changed = last.is_some();
    *last = Some(data.language);
    if !changed {
        return;
    }
    for shell in &shells {
        commands.entity(shell).despawn();
    }
    spawn_launcher_shell(&mut commands, &data, &ui, &fonts, &images);
    // The mod list, detail, and load-order roots are rebuilt from scratch, so
    // their revision caches must be invalidated for the new entities.
    data.touch_mods();
}

fn sync_screen_ui(ui: Res<LauncherUi>, mut roots: Query<(&ScreenRoot, &mut Node)>) {
    for (root, mut node) in &mut roots {
        let display = if root.0 == ui.screen {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

fn sync_nav_ui(
    ui: Res<LauncherUi>,
    mut buttons: Query<(&NavButton, &mut BackgroundColor)>,
    mut labels: Query<(&NavLabel, &mut TextColor)>,
) {
    for (button, mut background) in &mut buttons {
        let color = if button.0 == ui.screen {
            CARD
        } else {
            Color::NONE
        };
        if background.0 != color {
            *background = BackgroundColor(color);
        }
    }
    for (label, mut color) in &mut labels {
        let target = if label.0 == ui.screen { TEXT } else { MUTED };
        if color.0 != target {
            *color = TextColor(target);
        }
    }
}

fn sync_category_ui(
    ui: Res<LauncherUi>,
    mut tabs: Query<(&CategoryTab, Has<Pressed>, &Hovered, &mut BackgroundColor)>,
    mut labels: Query<(&CategoryLabel, &mut TextColor), Without<CategoryCountLabel>>,
    mut counters: Query<(&CategoryCount, &mut BackgroundColor), Without<CategoryTab>>,
    mut counter_labels: Query<(&CategoryCountLabel, &mut TextColor), Without<CategoryLabel>>,
    mut panels: Query<(&CategoryPanel, &mut Node)>,
) {
    for (tab, pressed, hovered, mut background) in &mut tabs {
        let active = tab.0 == ui.category;
        let color = if active {
            ACCENT_DARK
        } else if pressed {
            CARD_HOVER
        } else if hovered.0 {
            CARD
        } else {
            Color::NONE
        };
        if background.0 != color {
            *background = BackgroundColor(color);
        }
    }
    for (label, mut color) in &mut labels {
        let target = if label.0 == ui.category { TEXT } else { MUTED };
        if color.0 != target {
            *color = TextColor(target);
        }
    }
    for (counter, mut background) in &mut counters {
        let color = if counter.0 == ui.category {
            ACCENT
        } else {
            TRACK
        };
        if background.0 != color {
            *background = BackgroundColor(color);
        }
    }
    for (label, mut color) in &mut counter_labels {
        let target = if label.0 == ui.category {
            BG_DEEP
        } else {
            MUTED
        };
        if color.0 != target {
            *color = TextColor(target);
        }
    }
    for (panel, mut node) in &mut panels {
        let display = if panel.0 == ui.category {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

fn sync_field_labels(data: Res<LauncherData>, mut labels: Query<(&FieldValueLabel, &mut Text)>) {
    if !data.is_changed() {
        return;
    }
    for (label, mut text) in &mut labels {
        let def = field_def(label.0);
        let new_text = def.format(data.get(label.0));
        if text.0 != new_text {
            *text = Text::new(new_text);
        }
    }
}

fn sync_sliders(
    data: Res<LauncherData>,
    mut commands: Commands,
    sliders: Query<(&SliderField, Entity, &SliderValue)>,
) {
    for (field, entity, value) in &sliders {
        let target = data.get(field.0) as f32;
        if (value.0 - target).abs() > 1e-4 {
            commands.entity(entity).insert(SliderValue(target));
        }
    }
}

fn sync_thumbs(data: Res<LauncherData>, mut thumbs: Query<(&FieldThumb, &mut Node)>) {
    for (thumb, mut node) in &mut thumbs {
        let def = field_def(thumb.0);
        let value = data.get(thumb.0);
        let norm = ((value - def.min) / (def.max - def.min)).clamp(0.0, 1.0);
        let left = Val::Percent((norm * 100.0) as f32);
        if node.left != left {
            node.left = left;
        }
    }
}

fn sync_slider_fills(data: Res<LauncherData>, mut fills: Query<(&SliderFill, &mut Node)>) {
    for (fill, mut node) in &mut fills {
        let def = field_def(fill.0);
        let value = data.get(fill.0);
        let norm = ((value - def.min) / (def.max - def.min)).clamp(0.0, 1.0);
        let width = Val::Percent((norm * 100.0) as f32);
        if node.width != width {
            node.width = width;
        }
    }
}

fn sync_field_edits(
    data: Res<LauncherData>,
    mut cards: Query<(&FieldCard, &mut BorderColor)>,
    mut dots: Query<(&FieldEditedDot, &mut Node)>,
) {
    if !data.is_changed() {
        return;
    }
    for (card, mut border) in &mut cards {
        let color = if data.edited.contains(&card.0) {
            STROKE_STRONG
        } else {
            STROKE
        };
        *border = BorderColor::all(color);
    }
    for (dot, mut node) in &mut dots {
        let display = if data.edited.contains(&dot.0) {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

fn sync_status(
    data: Res<LauncherData>,
    mut text: Query<&mut Text, With<StatusText>>,
    mut dot: Query<&mut BackgroundColor, With<StatusDot>>,
) {
    let status = data.display_status();
    if let Ok(mut text) = text.single_mut()
        && text.0 != status
    {
        *text = Text::new(status);
    }
    let color = data.status_color();
    if let Ok(mut background) = dot.single_mut()
        && background.0 != color
    {
        *background = BackgroundColor(color);
    }
}

fn sync_header_mods(data: Res<LauncherData>, mut text: Query<&mut Text, With<HeaderModsText>>) {
    if let Ok(mut text) = text.single_mut() {
        let count = data.active_mod_count();
        let new_text = format!(
            "{} {}",
            count,
            data.tr(if count == 1 {
                "MOD ACTIVE"
            } else {
                "MODS ACTIVE"
            })
        );
        if text.0 != new_text {
            *text = Text::new(new_text);
        }
    }
}

fn sync_home_stats(
    data: Res<LauncherData>,
    mut stats: Query<(&HomeStat, &mut Text), Without<HomeModNames>>,
    mut names: Query<&mut Text, With<HomeModNames>>,
) {
    if !data.is_changed() {
        return;
    }
    for (stat, mut text) in &mut stats {
        let new_text = match stat {
            HomeStat::Seed => format!("{:.0}", data.get(FieldId::Seed)),
            HomeStat::Fog => data.tr_args(
                "{count} m",
                &[("count", format!("{:.0}", data.get(FieldId::FogVisibility)))],
            ),
            HomeStat::Mods => data.tr_args(
                "{count} active",
                &[("count", data.active_mod_count().to_string())],
            ),
            HomeStat::DayLength => data.tr_args(
                "{count} min",
                &[(
                    "count",
                    format!("{:.0}", data.get(FieldId::DayLength) / 60.0),
                )],
            ),
            HomeStat::Warmth => data.tr_args(
                "{count}° warmth",
                &[("count", format!("{:.0}", data.get(FieldId::NeedsFireHeat)))],
            ),
            HomeStat::FireRange => data.tr_args(
                "{count} m of firelight",
                &[(
                    "count",
                    format!("{:.0}", data.get(FieldId::CampfireLightRange)),
                )],
            ),
        };
        if text.0 != new_text {
            *text = Text::new(new_text);
        }
    }
    if let Ok(mut text) = names.single_mut() {
        let names = data.enabled_mod_names();
        let new_text = if names.is_empty() {
            data.tr("The base world, untouched.").to_string()
        } else {
            names.join("  ·  ")
        };
        if text.0 != new_text {
            *text = Text::new(new_text);
        }
    }
}

fn sync_mod_summary(
    data: Res<LauncherData>,
    mut count: Query<
        &mut Text,
        (
            With<ModCountText>,
            Without<ModEnabledText>,
            Without<ModHealthText>,
        ),
    >,
    mut enabled: Query<
        &mut Text,
        (
            With<ModEnabledText>,
            Without<ModCountText>,
            Without<ModHealthText>,
        ),
    >,
    mut badge: Query<(&mut BackgroundColor, &mut BorderColor), With<ModHealthBadge>>,
    mut health: Query<
        (&mut Text, &mut TextColor),
        (
            With<ModHealthText>,
            Without<ModCountText>,
            Without<ModEnabledText>,
        ),
    >,
) {
    if let Ok(mut count) = count.single_mut() {
        let new_text = data.tr_args(
            "{count} installed",
            &[("count", data.registry.mods.len().to_string())],
        );
        if count.0 != new_text {
            *count = Text::new(new_text);
        }
    }
    if let Ok(mut enabled) = enabled.single_mut() {
        let new_text = data.tr_args(
            "{count} enabled",
            &[("count", data.active_mod_count().to_string())],
        );
        if enabled.0 != new_text {
            *enabled = Text::new(new_text);
        }
    }

    let has_error = data.effective_error.is_some();
    let (background, border) = if has_error {
        (DANGER_DARK, DANGER)
    } else {
        (CARD, STROKE)
    };
    if let Ok((mut color, mut border_color)) = badge.single_mut() {
        *color = BackgroundColor(background);
        *border_color = BorderColor::all(border);
    }
    if let Ok((mut text, mut color)) = health.single_mut() {
        let new_text = if has_error {
            data.tr("CONFIG ERROR")
        } else {
            data.tr("CONFIG VALID")
        };
        if text.0 != new_text {
            *text = Text::new(new_text);
        }
        *color = TextColor(if has_error { DANGER } else { SUCCESS });
    }
}

fn update_button_hover(
    mut buttons: Query<
        (
            Has<Pressed>,
            &Hovered,
            &ButtonPalette,
            &mut BackgroundColor,
            Option<&mut BorderColor>,
        ),
        With<UiButton>,
    >,
) {
    for (pressed, hovered, palette, mut background, border) in &mut buttons {
        let (color, border_color) = if pressed {
            (palette.pressed, palette.border_hover)
        } else if hovered.0 {
            (palette.hover, palette.border_hover)
        } else {
            (palette.normal, palette.border_normal)
        };
        *background = BackgroundColor(color);
        if let Some(mut border) = border {
            *border = BorderColor::all(border_color);
        }
    }
}

fn animate_embers(time: Res<Time>, mut embers: Query<(&Ember, &mut Node, &mut BackgroundColor)>) {
    let elapsed = time.elapsed_secs();
    for (ember, mut node, mut color) in &mut embers {
        let cycle = (ember.y - elapsed * ember.speed).rem_euclid(1.08);
        let y = cycle - 0.04;
        let x = (ember.x + (elapsed * 0.22 + ember.phase).sin() * ember.drift).clamp(0.0, 1.0);
        node.bottom = Val::Percent(y * 100.0);
        node.left = Val::Percent(x * 100.0);
        let flicker = 0.62 + 0.38 * (elapsed * 2.1 + ember.phase * 3.0).sin().abs();
        let alpha = (ember.alpha * flicker).clamp(0.0, 0.6);
        *color = BackgroundColor(Color::srgba(1.0, 0.62, 0.24, alpha));
    }
}

fn reset_settings_scroll(
    ui: Res<LauncherUi>,
    mut scroll: Query<&mut ScrollPosition, With<SettingsScroll>>,
    mut last: Local<Option<Category>>,
) {
    if *last == Some(ui.category) {
        return;
    }
    *last = Some(ui.category);
    if let Ok(mut position) = scroll.single_mut() {
        position.0 = Vec2::ZERO;
    }
}

fn style_scrollbar_thumbs(
    mut thumbs: Query<
        (&mut BackgroundColor, &Hovered, &ScrollbarDragState),
        Or<(Changed<Hovered>, Changed<ScrollbarDragState>)>,
    >,
) {
    for (mut background, hovered, drag) in &mut thumbs {
        let color = if hovered.0 || drag.dragging {
            ACCENT
        } else {
            STROKE_STRONG
        };
        if background.0 != color {
            *background = BackgroundColor(color);
        }
    }
}

fn launcher_hotkeys(keys: Res<ButtonInput<KeyCode>>, mut ui: ResMut<LauncherUi>) {
    if keys.just_pressed(KeyCode::Escape) && ui.screen != Screen::Home {
        ui.screen = Screen::Home;
    }
}

/// Development helper: set `VOXEL_LAUNCHER_SHOT` to a PNG path to capture the
/// launcher once it has settled. Used for visual checks on headless machines.
fn capture_dev_screenshot(
    mut commands: Commands,
    time: Res<Time>,
    mut elapsed: Local<f32>,
    mut captured: Local<bool>,
) {
    if *captured {
        return;
    }
    let Ok(path) = std::env::var("VOXEL_LAUNCHER_SHOT") else {
        return;
    };
    *elapsed += time.delta_secs();
    if *elapsed < 2.0 {
        return;
    }
    *captured = true;
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path));
}

// ---------- observers ----------

fn on_slider_change(
    change: On<ValueChange<f32>>,
    fields: Query<&SliderField>,
    mut data: ResMut<LauncherData>,
) {
    let Ok(field) = fields.get(change.source) else {
        return;
    };
    data.set(field.0, change.value as f64);
}

fn on_stepper_activate(
    activate: On<Activate>,
    steppers: Query<&StepperButton>,
    keys: Res<ButtonInput<KeyCode>>,
    mut data: ResMut<LauncherData>,
) {
    let Ok(button) = steppers.get(activate.entity) else {
        return;
    };
    let multiplier = if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
        if button.field == FieldId::Seed {
            100.0
        } else {
            10.0
        }
    } else if keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight) {
        0.1
    } else {
        1.0
    };
    data.adjust(button.field, button.delta * multiplier);
}

fn on_category_activate(
    activate: On<Activate>,
    tabs: Query<&CategoryTab>,
    mut ui: ResMut<LauncherUi>,
) {
    let Ok(tab) = tabs.get(activate.entity) else {
        return;
    };
    ui.category = tab.0;
}

fn on_nav_activate(activate: On<Activate>, nav: Query<&NavButton>, mut ui: ResMut<LauncherUi>) {
    let Ok(button) = nav.get(activate.entity) else {
        return;
    };
    ui.screen = button.0;
}

fn on_language_activate(
    activate: On<Activate>,
    buttons: Query<&LanguageButton>,
    mut data: ResMut<LauncherData>,
) {
    let Ok(button) = buttons.get(activate.entity) else {
        return;
    };
    if let Err(error) = data.set_language(button.0) {
        let message = data.tr_args("Could not save the language: {error}", &[("error", error)]);
        data.fail(message);
    }
}

fn on_save_activate(
    activate: On<Activate>,
    save: Query<(), With<SaveButton>>,
    mut data: ResMut<LauncherData>,
) {
    if !save.contains(activate.entity) {
        return;
    }
    match data.save() {
        Ok(()) => {
            if let Some(error) = data.effective_error.clone() {
                let message = data.tr_args(
                    "Saved, but the mod set is invalid: {error}",
                    &[("error", error)],
                );
                data.fail(message);
            } else {
                let path = data.path.display().to_string();
                let message = data.tr_args("Saved {path}.", &[("path", path)]);
                data.info(message);
            }
        }
        Err(error) => data.fail(error),
    }
}

fn on_reload_activate(
    activate: On<Activate>,
    reload: Query<(), With<ReloadButton>>,
    mut data: ResMut<LauncherData>,
) {
    if !reload.contains(activate.entity) {
        return;
    }
    match data.reload_from_disk() {
        Ok(()) => {
            let path = data.path.display().to_string();
            let message = data.tr_args("Reloaded {path}.", &[("path", path)]);
            data.info(message);
        }
        Err(error) => data.fail(error),
    }
}

fn on_open_editor_activate(
    activate: On<Activate>,
    open: Query<(), With<OpenEditorButton>>,
    mut data: ResMut<LauncherData>,
) {
    if !open.contains(activate.entity) {
        return;
    }
    match open_in_editor(&data.path, data.language) {
        Ok(()) => {
            let path = data.path.display().to_string();
            let message = data.tr_args(
                "Opened {path}. Use Reload after editing.",
                &[("path", path)],
            );
            data.info(message);
        }
        Err(error) => data.fail(error),
    }
}

fn on_play_activate(
    activate: On<Activate>,
    play: Query<(), With<PlayButton>>,
    mut data: ResMut<LauncherData>,
    mut exit: MessageWriter<AppExit>,
) {
    if !play.contains(activate.entity) {
        return;
    }
    if let Err(error) = data.save() {
        data.fail(error);
        return;
    }
    if let Some(error) = data.effective_error.clone() {
        let message = data.tr_args("The mod set is invalid: {error}", &[("error", error)]);
        data.fail(message);
        return;
    }
    match launch_game(&data.path, data.language) {
        Ok(()) => {
            exit.write(AppExit::Success);
        }
        Err(error) => data.fail(error),
    }
}

fn on_open_mods_activate(
    activate: On<Activate>,
    open: Query<(), With<OpenModsButton>>,
    mut ui: ResMut<LauncherUi>,
) {
    if open.contains(activate.entity) {
        ui.screen = Screen::Mods;
    }
}

fn finish_mod_action(data: &mut LauncherData, message: String) {
    if let Some(error) = data.effective_error.clone() {
        let message = data.tr_args("Mod problem: {error}", &[("error", error)]);
        data.fail(message);
    } else {
        data.info(message);
    }
}

fn on_rescan_mods_activate(
    activate: On<Activate>,
    rescan: Query<(), With<RescanModsButton>>,
    mut data: ResMut<LauncherData>,
) {
    if !rescan.contains(activate.entity) {
        return;
    }
    data.rescan_mods();
    let message = data.tr_args(
        "Found {count} mods, {active} active.",
        &[
            ("count", data.registry.mods.len().to_string()),
            ("active", data.active_mod_count().to_string()),
        ],
    );
    finish_mod_action(&mut data, message);
}

fn on_new_mod_activate(
    activate: On<Activate>,
    new: Query<(), With<NewModButton>>,
    mut data: ResMut<LauncherData>,
) {
    if !new.contains(activate.entity) {
        return;
    }
    match data.create_example_mod() {
        Ok(message) => finish_mod_action(&mut data, message),
        Err(error) => data.fail(error),
    }
}

fn on_open_mods_folder_activate(
    activate: On<Activate>,
    open: Query<(), With<OpenModsFolderButton>>,
    mut data: ResMut<LauncherData>,
) {
    if !open.contains(activate.entity) {
        return;
    }
    if let Err(error) = std::fs::create_dir_all(&data.registry.dir) {
        let dir = data.registry.dir.display().to_string();
        let message = data.tr_args(
            "Could not create {dir}: {error}",
            &[("dir", dir), ("error", error.to_string())],
        );
        data.fail(message);
        return;
    }
    let dir = data.registry.dir.clone();
    match open_in_file_manager(&dir, data.language) {
        Ok(()) => {
            let message = data.tr_args("Opened {path}.", &[("path", dir.display().to_string())]);
            data.info(message);
        }
        Err(error) => data.fail(error),
    }
}

fn on_mod_select_activate(
    activate: On<Activate>,
    buttons: Query<&ModSelectButton>,
    mut data: ResMut<LauncherData>,
) {
    let Ok(button) = buttons.get(activate.entity) else {
        return;
    };
    if data.selected_mod.as_deref() != Some(button.0.as_str()) {
        data.select_mod(&button.0);
    }
}

fn on_mod_toggle_activate(
    activate: On<Activate>,
    buttons: Query<&ModToggleButton>,
    mut data: ResMut<LauncherData>,
) {
    let Ok(button) = buttons.get(activate.entity) else {
        return;
    };
    match data.toggle_mod(&button.0) {
        Ok(message) => finish_mod_action(&mut data, message),
        Err(error) => data.fail(error),
    }
}

fn on_mod_remove_activate(
    activate: On<Activate>,
    buttons: Query<&ModRemoveButton>,
    mut data: ResMut<LauncherData>,
) {
    let Ok(button) = buttons.get(activate.entity) else {
        return;
    };
    if data.confirm_remove.as_deref() == Some(button.0.as_str()) {
        match data.remove_mod(&button.0) {
            Ok(message) => finish_mod_action(&mut data, message),
            Err(error) => data.fail(error),
        }
    } else {
        data.confirm_remove = Some(button.0.clone());
        data.touch_mods();
        let message = data
            .tr("Press remove once more to confirm. This deletes the mod folder.")
            .to_string();
        data.info(message);
    }
}

fn on_mod_open_folder_activate(
    activate: On<Activate>,
    buttons: Query<&ModOpenFolderButton>,
    mut data: ResMut<LauncherData>,
) {
    let Ok(button) = buttons.get(activate.entity) else {
        return;
    };
    let Some(installed) = data.registry.find(&button.0) else {
        let message = data.tr_args("Unknown mod: {id}", &[("id", button.0.clone())]);
        data.fail(message);
        return;
    };
    let folder = installed.folder.clone();
    match open_in_file_manager(&folder, data.language) {
        Ok(()) => {
            let message = data.tr_args("Opened {path}.", &[("path", folder.display().to_string())]);
            data.info(message);
        }
        Err(error) => data.fail(error),
    }
}

fn handle_file_drop(mut reader: MessageReader<FileDragAndDrop>, mut data: ResMut<LauncherData>) {
    for event in reader.read() {
        let FileDragAndDrop::DroppedFile { path_buf, .. } = event else {
            continue;
        };
        match data.import_mod(path_buf) {
            Ok(message) => finish_mod_action(&mut data, message),
            Err(error) => data.fail(error),
        }
    }
}

// ---------- mod UIs ----------

fn rebuild_mod_list(
    mut commands: Commands,
    data: Res<LauncherData>,
    fonts: Res<LauncherFonts>,
    roots: Query<Entity, With<ModListRoot>>,
    mut last: Local<Option<u64>>,
) {
    if *last == Some(data.mods_revision) {
        return;
    }
    *last = Some(data.mods_revision);
    let Ok(root) = roots.single() else {
        return;
    };
    commands.entity(root).despawn_children();
    commands.entity(root).with_children(|list| {
        fill_mod_list(list, &data, &fonts);
    });
}

fn fill_mod_list(list: &mut ChildSpawnerCommands<'_>, data: &LauncherData, fonts: &LauncherFonts) {
    for error in &data.registry.errors {
        list.spawn((
            Node {
                width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(DANGER_DARK),
            BorderColor::all(DANGER),
        ))
        .with_child((
            Text::new(error),
            TextFont {
                font: fonts.regular.clone().into(),
                font_size: FontSize::Px(10.0),
                ..default()
            },
            TextColor(DANGER),
            Pickable::IGNORE,
        ));
    }

    if data.registry.mods.is_empty() {
        list.spawn((
            Node {
                width: Val::Percent(100.0),
                flex_grow: 1.0,
                min_height: Val::Px(220.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|empty| {
            empty
                .spawn((
                    Node {
                        width: Val::Px(54.0),
                        height: Val::Px(54.0),
                        border_radius: BorderRadius::all(Val::Px(27.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(CARD),
                    BorderColor::all(STROKE_STRONG),
                ))
                .with_child(text_bundle("+", &fonts.regular, 24.0, ACCENT));
            empty.spawn(text_bundle(
                data.tr("No mods installed"),
                &fonts.medium,
                13.0,
                TEXT,
            ));
            empty.spawn((
                Text::new(data.tr(
                    "Press NEW MOD for a starter pack, or drop a mod folder or .toml manifest here.",
                )),
                TextFont {
                    font: fonts.regular.clone().into(),
                    font_size: FontSize::Px(10.0),
                    ..default()
                },
                TextColor(MUTED),
                TextLayout {
                    justify: Justify::Center,
                    ..default()
                },
                Node {
                    max_width: Val::Px(300.0),
                    ..default()
                },
                Pickable::IGNORE,
            ));
        });
        return;
    }

    for installed in &data.registry.mods {
        let id = installed.id();
        let ready = installed.is_ready();
        let selected = data.selected_mod.as_deref() == Some(id.as_str());
        let enabled = installed.enabled;
        let priority = installed.priority();
        let name = installed.name();
        let version = installed.version();
        let author = installed.author();
        let description = installed.description();
        let error = installed.error.clone();
        let sections = installed.patch_sections();
        let sections_text = if sections.is_empty() {
            data.tr("No config overrides").to_string()
        } else {
            data.tr_args(
                "Overrides  {sections}",
                &[("sections", shorten(&sections.join(" · "), 58))],
            )
        };

        let palette = if !ready {
            ButtonPalette::new(CARD, CARD, CARD, DANGER, DANGER)
        } else if selected {
            ButtonPalette::new(CARD_HOVER, TRACK, CARD, ACCENT, ACCENT)
        } else {
            ButtonPalette::new(CARD, CARD_HOVER, TRACK, STROKE, STROKE_STRONG)
        };

        list.spawn((
            UiButton,
            Hovered::default(),
            ActivateOnPress,
            ModSelectButton(id.clone()),
            Node {
                width: Val::Percent(100.0),
                min_height: Val::Px(94.0),
                padding: UiRect::all(Val::Px(12.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(10.0)),
                align_items: AlignItems::Center,
                column_gap: Val::Px(11.0),
                ..default()
            },
            BackgroundColor(palette.normal),
            BorderColor::all(palette.border_normal),
            palette,
        ))
        .with_children(|card| {
            if ready {
                spawn_mod_switch(card, &id, enabled);
            } else {
                card.spawn((
                    Node {
                        width: Val::Px(42.0),
                        height: Val::Px(24.0),
                        flex_shrink: 0.0,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border_radius: BorderRadius::all(Val::Px(12.0)),
                        ..default()
                    },
                    BackgroundColor(DANGER_DARK),
                ))
                .with_child(text_bundle("!", &fonts.medium, 10.0, DANGER));
            }

            card.spawn(Node {
                flex_grow: 1.0,
                min_width: Val::Px(0.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(3.0),
                ..default()
            })
            .with_children(|body| {
                body.spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(7.0),
                    ..default()
                })
                .with_children(|title| {
                    title.spawn((
                        Text::new(name.clone()),
                        TextFont {
                            font: fonts.medium.clone().into(),
                            font_size: FontSize::Px(13.5),
                            ..default()
                        },
                        TextColor(if ready { TEXT } else { DANGER }),
                        Pickable::IGNORE,
                    ));
                    title.spawn((
                        Text::new(data.tr_args("v{version}", &[("version", version.clone())])),
                        TextFont {
                            font: fonts.regular.clone().into(),
                            font_size: FontSize::Px(8.5),
                            ..default()
                        },
                        TextColor(FAINT),
                        Pickable::IGNORE,
                    ));
                });
                body.spawn((
                    Text::new(data.tr_args("by {author}", &[("author", author.clone())])),
                    TextFont {
                        font: fonts.regular.clone().into(),
                        font_size: FontSize::Px(9.0),
                        ..default()
                    },
                    TextColor(FAINT),
                    Pickable::IGNORE,
                ));
                let line = if let Some(error) = &error {
                    data.tr_args("Manifest error: {error}", &[("error", shorten(error, 80))])
                } else {
                    shorten(&description, 90)
                };
                body.spawn((
                    Text::new(line),
                    TextFont {
                        font: fonts.regular.clone().into(),
                        font_size: FontSize::Px(10.0),
                        ..default()
                    },
                    TextColor(if error.is_some() { DANGER } else { MUTED }),
                    TextLayout::no_wrap(),
                    Pickable::IGNORE,
                ));
                body.spawn((
                    Text::new(sections_text),
                    TextFont {
                        font: fonts.regular.clone().into(),
                        font_size: FontSize::Px(8.5),
                        ..default()
                    },
                    TextColor(FAINT),
                    TextLayout::no_wrap(),
                    Pickable::IGNORE,
                ));
            });

            card.spawn(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::End,
                row_gap: Val::Px(5.0),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|meta| {
                let status = if !ready {
                    (data.tr("ERROR"), DANGER)
                } else if enabled {
                    (data.tr("ON"), ACCENT)
                } else {
                    (data.tr("OFF"), FAINT)
                };
                meta.spawn((
                    Text::new(status.0),
                    TextFont {
                        font: fonts.medium.clone().into(),
                        font_size: FontSize::Px(8.5),
                        ..default()
                    },
                    TextColor(status.1),
                    Pickable::IGNORE,
                ));
                meta.spawn((
                    Text::new(data.tr_args("P{priority}", &[("priority", priority.to_string())])),
                    TextFont {
                        font: fonts.regular.clone().into(),
                        font_size: FontSize::Px(8.5),
                        ..default()
                    },
                    TextColor(FAINT),
                    Pickable::IGNORE,
                ));
            });
        });
    }
}

fn spawn_mod_switch(parent: &mut ChildSpawnerCommands<'_>, id: &str, enabled: bool) {
    let base = if enabled { ACCENT } else { TRACK };
    let hover = if enabled { ACCENT_BRIGHT } else { CARD_HOVER };
    parent
        .spawn((
            UiButton,
            Hovered::default(),
            ActivateOnPress,
            ModToggleButton(id.to_string()),
            Node {
                width: Val::Px(42.0),
                height: Val::Px(24.0),
                flex_shrink: 0.0,
                padding: UiRect::all(Val::Px(2.0)),
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(Val::Px(12.0)),
                ..default()
            },
            BackgroundColor(base),
            ButtonPalette::new(base, hover, base, Color::NONE, Color::NONE),
        ))
        .with_child((
            Node {
                width: Val::Px(20.0),
                height: Val::Px(20.0),
                margin: UiRect::left(Val::Px(if enabled { 18.0 } else { 0.0 })),
                border_radius: BorderRadius::all(Val::Px(10.0)),
                ..default()
            },
            BackgroundColor(if enabled { BG_DEEP } else { MUTED }),
            Pickable::IGNORE,
        ));
}

fn rebuild_mod_details(
    mut commands: Commands,
    data: Res<LauncherData>,
    fonts: Res<LauncherFonts>,
    roots: Query<Entity, With<ModDetailsRoot>>,
    mut last: Local<Option<u64>>,
) {
    if *last == Some(data.mods_revision) {
        return;
    }
    *last = Some(data.mods_revision);
    let Ok(root) = roots.single() else {
        return;
    };
    commands.entity(root).despawn_children();
    commands.entity(root).with_children(|details| {
        fill_mod_details(details, &data, &fonts);
    });
}

fn fill_mod_details(
    details: &mut ChildSpawnerCommands<'_>,
    data: &LauncherData,
    fonts: &LauncherFonts,
) {
    let selected = data
        .selected_mod
        .as_deref()
        .and_then(|id| data.registry.find(id));

    let Some(installed) = selected else {
        details
            .spawn(Node {
                width: Val::Percent(100.0),
                min_height: Val::Px(200.0),
                flex_grow: 1.0,
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(9.0),
                ..default()
            })
            .with_children(|empty| {
                empty
                    .spawn((
                        Node {
                            width: Val::Px(58.0),
                            height: Val::Px(58.0),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(16.0)),
                            ..default()
                        },
                        BackgroundColor(CARD),
                        BorderColor::all(STROKE_STRONG),
                    ))
                    .with_child(text_bundle("M", &fonts.semibold, 23.0, ACCENT));
                empty.spawn(text_bundle(
                    data.tr("No mod selected"),
                    &fonts.medium,
                    14.0,
                    TEXT,
                ));
                empty.spawn((
                    Text::new(data.tr(
                        "Pick a pack from the library to inspect its manifest and load order.",
                    )),
                    TextFont {
                        font: fonts.regular.clone().into(),
                        font_size: FontSize::Px(10.5),
                        ..default()
                    },
                    TextColor(MUTED),
                    TextLayout {
                        justify: Justify::Center,
                        ..default()
                    },
                    Node {
                        max_width: Val::Px(280.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            });
        return;
    };

    let id = installed.id();
    let name = installed.name();
    let version = installed.version();
    let author = installed.author();
    let description = installed.description();
    let priority = installed.priority();
    let folder = installed.folder.display().to_string();
    let manifest = installed.folder.join("mod.toml").display().to_string();
    let sections = installed.patch_sections();
    let ready = installed.is_ready();
    let enabled = installed.enabled;
    let error = installed.error.clone();

    details
        .spawn(Node {
            width: Val::Percent(100.0),
            align_items: AlignItems::Center,
            column_gap: Val::Px(8.0),
            flex_wrap: FlexWrap::Wrap,
            ..default()
        })
        .with_children(|title| {
            title.spawn(text_bundle(name.clone(), &fonts.semibold, 22.0, TEXT));
            title
                .spawn((
                    Node {
                        height: Val::Px(20.0),
                        padding: UiRect::axes(Val::Px(7.0), Val::Px(0.0)),
                        border_radius: BorderRadius::all(Val::Px(99.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(CARD),
                    BorderColor::all(STROKE),
                ))
                .with_child(text_bundle(
                    data.tr_args("v{version}", &[("version", version.clone())]),
                    &fonts.regular,
                    8.5,
                    MUTED,
                ));
        });

    details.spawn((
        Text::new(data.tr_args("by {author}", &[("author", author.clone())])),
        TextFont {
            font: fonts.regular.clone().into(),
            font_size: FontSize::Px(10.0),
            ..default()
        },
        TextColor(FAINT),
        Pickable::IGNORE,
    ));

    details
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            margin: UiRect::top(Val::Px(8.0)),
            flex_wrap: FlexWrap::Wrap,
            ..default()
        })
        .with_children(|badges| {
            let (label, color) = if !ready {
                (data.tr("ERROR"), DANGER)
            } else if enabled {
                (data.tr("ENABLED"), ACCENT)
            } else {
                (data.tr("DISABLED"), FAINT)
            };
            badges
                .spawn((
                    Node {
                        height: Val::Px(21.0),
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(0.0)),
                        border_radius: BorderRadius::all(Val::Px(99.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(if !ready {
                        DANGER_DARK
                    } else if enabled {
                        ACCENT_DARK
                    } else {
                        CARD
                    }),
                    BorderColor::all(color),
                ))
                .with_child(text_bundle(label, &fonts.medium, 8.0, color));
            badges
                .spawn((
                    Node {
                        height: Val::Px(21.0),
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(0.0)),
                        border_radius: BorderRadius::all(Val::Px(99.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(CARD),
                    BorderColor::all(STROKE),
                ))
                .with_child(text_bundle(
                    data.tr_args("PRIORITY {priority}", &[("priority", priority.to_string())]),
                    &fonts.medium,
                    8.0,
                    MUTED,
                ));
            badges
                .spawn((
                    Node {
                        height: Val::Px(21.0),
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(0.0)),
                        border_radius: BorderRadius::all(Val::Px(99.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(CARD),
                    BorderColor::all(STROKE),
                ))
                .with_child(text_bundle(
                    data.tr_args("{count} PATCHES", &[("count", sections.len().to_string())]),
                    &fonts.medium,
                    8.0,
                    MUTED,
                ));
        });

    if let Some(error) = &error {
        details
            .spawn((
                Node {
                    width: Val::Percent(100.0),
                    margin: UiRect::top(Val::Px(10.0)),
                    padding: UiRect::all(Val::Px(10.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(8.0)),
                    ..default()
                },
                BackgroundColor(DANGER_DARK),
                BorderColor::all(DANGER),
            ))
            .with_child((
                Text::new(error.clone()),
                TextFont {
                    font: fonts.regular.clone().into(),
                    font_size: FontSize::Px(10.0),
                    ..default()
                },
                TextColor(DANGER),
                Pickable::IGNORE,
            ));
    } else if !description.is_empty() {
        details.spawn((
            Text::new(description),
            TextFont {
                font: fonts.regular.clone().into(),
                font_size: FontSize::Px(11.5),
                ..default()
            },
            TextColor(MUTED),
            Node {
                width: Val::Percent(100.0),
                margin: UiRect::top(Val::Px(10.0)),
                ..default()
            },
            Pickable::IGNORE,
        ));
    }

    details
        .spawn((
            Node {
                width: Val::Percent(100.0),
                margin: UiRect::vertical(Val::Px(12.0)),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_child((
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(1.0),
                ..default()
            },
            BackgroundColor(STROKE),
            Pickable::IGNORE,
        ));

    spawn_detail_meta(details, data.tr("Folder"), &folder, fonts);
    spawn_detail_meta(details, data.tr("Manifest"), &manifest, fonts);

    details.spawn((
        Text::new(if sections.is_empty() {
            data.tr("No config overrides in this mod.").to_string()
        } else {
            data.tr_args(
                "Overrides: {sections}",
                &[("sections", sections.join(", "))],
            )
        }),
        TextFont {
            font: fonts.regular.clone().into(),
            font_size: FontSize::Px(10.0),
            ..default()
        },
        TextColor(MUTED),
        Node {
            width: Val::Percent(100.0),
            margin: UiRect::top(Val::Px(8.0)),
            ..default()
        },
        Pickable::IGNORE,
    ));

    details
        .spawn(Node {
            width: Val::Percent(100.0),
            margin: UiRect::top(Val::Px(14.0)),
            column_gap: Val::Px(7.0),
            flex_wrap: FlexWrap::Wrap,
            row_gap: Val::Px(7.0),
            ..default()
        })
        .with_children(|actions| {
            if ready {
                let label = if enabled {
                    data.tr("DISABLE")
                } else {
                    data.tr("ENABLE")
                };
                spawn_button(
                    actions,
                    label,
                    if enabled {
                        ButtonKind::Secondary
                    } else {
                        ButtonKind::Primary
                    },
                    fonts,
                    32.0,
                    ModToggleButton(id.clone()),
                );
            }
            spawn_button(
                actions,
                data.tr("FOLDER"),
                ButtonKind::Ghost,
                fonts,
                32.0,
                ModOpenFolderButton(id.clone()),
            );
            let confirming = data.confirm_remove.as_deref() == Some(id.as_str());
            spawn_button(
                actions,
                if confirming {
                    data.tr("CONFIRM REMOVE")
                } else {
                    data.tr("REMOVE")
                },
                if confirming {
                    ButtonKind::Danger
                } else {
                    ButtonKind::DangerGhost
                },
                fonts,
                32.0,
                ModRemoveButton(id.clone()),
            );
        });

    details.spawn((
        Text::new(data.tr(
            "Load order is ascending priority: higher numbers are applied last and win overrides.",
        )),
        TextFont {
            font: fonts.regular.clone().into(),
            font_size: FontSize::Px(9.0),
            ..default()
        },
        TextColor(FAINT),
        Node {
            width: Val::Percent(100.0),
            margin: UiRect::top(Val::Px(12.0)),
            ..default()
        },
        Pickable::IGNORE,
    ));
}

fn spawn_detail_meta(
    parent: &mut ChildSpawnerCommands<'_>,
    label: &str,
    value: &str,
    fonts: &LauncherFonts,
) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::FlexStart,
            column_gap: Val::Px(10.0),
            padding: UiRect::vertical(Val::Px(4.0)),
            ..default()
        })
        .with_children(|row| {
            row.spawn(text_bundle(label, &fonts.regular, 9.5, FAINT));
            row.spawn((
                Text::new(shorten(value, 54)),
                TextFont {
                    font: fonts.regular.clone().into(),
                    font_size: FontSize::Px(9.5),
                    ..default()
                },
                TextColor(MUTED),
                TextLayout {
                    justify: Justify::Right,
                    ..default()
                },
                Node {
                    max_width: Val::Px(260.0),
                    ..default()
                },
                Pickable::IGNORE,
            ));
        });
}

fn rebuild_load_order(
    mut commands: Commands,
    data: Res<LauncherData>,
    fonts: Res<LauncherFonts>,
    roots: Query<Entity, With<LoadOrderRoot>>,
    mut last: Local<Option<u64>>,
) {
    if *last == Some(data.mods_revision) {
        return;
    }
    *last = Some(data.mods_revision);
    let Ok(root) = roots.single() else {
        return;
    };
    commands.entity(root).despawn_children();
    commands.entity(root).with_children(|order| {
        fill_load_order(order, &data, &fonts);
    });
}

fn fill_load_order(
    order: &mut ChildSpawnerCommands<'_>,
    data: &LauncherData,
    fonts: &LauncherFonts,
) {
    let mut mods: Vec<_> = data
        .registry
        .mods
        .iter()
        .filter(|installed| installed.enabled)
        .collect();
    mods.sort_by_key(|installed| (installed.priority(), installed.id()));

    order
        .spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|head| {
            head.spawn(text_bundle(
                data.tr("LOAD ORDER"),
                &fonts.medium,
                9.0,
                ACCENT,
            ));
            head.spawn(text_bundle(
                data.tr_args("{count} ACTIVE", &[("count", mods.len().to_string())]),
                &fonts.medium,
                8.5,
                FAINT,
            ));
        });
    order.spawn((
        Text::new(data.tr("Lowest priority loads first.")),
        TextFont {
            font: fonts.regular.clone().into(),
            font_size: FontSize::Px(8.5),
            ..default()
        },
        TextColor(FAINT),
        Node {
            margin: UiRect::bottom(Val::Px(8.0)),
            ..default()
        },
        Pickable::IGNORE,
    ));

    if mods.is_empty() {
        order.spawn((
            Text::new(data.tr("No mods active. The base config is used exactly as written.")),
            TextFont {
                font: fonts.regular.clone().into(),
                font_size: FontSize::Px(10.0),
                ..default()
            },
            TextColor(MUTED),
            Pickable::IGNORE,
        ));
        return;
    }

    for (index, installed) in mods.iter().enumerate() {
        let ready = installed.is_ready();
        order
            .spawn(Node {
                width: Val::Percent(100.0),
                min_height: Val::Px(27.0),
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|row| {
                row.spawn((
                    Node {
                        width: Val::Px(18.0),
                        height: Val::Px(18.0),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border_radius: BorderRadius::all(Val::Px(5.0)),
                        ..default()
                    },
                    BackgroundColor(if ready { ACCENT_DARK } else { DANGER_DARK }),
                ))
                .with_child(text_bundle(
                    (index + 1).to_string(),
                    &fonts.medium,
                    8.0,
                    if ready { ACCENT } else { DANGER },
                ));
                row.spawn((
                    Text::new(shorten(&installed.name(), 26)),
                    TextFont {
                        font: fonts.regular.clone().into(),
                        font_size: FontSize::Px(10.0),
                        ..default()
                    },
                    TextColor(if ready { TEXT } else { DANGER }),
                    Node {
                        flex_grow: 1.0,
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                row.spawn((
                    Text::new(data.tr_args(
                        "P{priority}",
                        &[("priority", installed.priority().to_string())],
                    )),
                    TextFont {
                        font: fonts.regular.clone().into(),
                        font_size: FontSize::Px(8.0),
                        ..default()
                    },
                    TextColor(FAINT),
                    Pickable::IGNORE,
                ));
            });
    }
}

// ---------- file IO ----------

fn save_values(
    path: &Path,
    values: &HashMap<FieldId, f64>,
    edited: &HashSet<FieldId>,
) -> Result<(), String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    let mut doc: DocumentMut = raw
        .parse()
        .map_err(|error| format!("Config syntax error in {}: {error}", path.display()))?;
    let current: GameConfig = toml::from_str(&raw)
        .map_err(|error| format!("Config syntax error in {}: {error}", path.display()))?;

    // Old configs may predate these sections. Editing a value in them means
    // the player wants the feature on, so create the section enabled.
    let edited_sections: HashSet<&str> = FIELD_DEFS
        .iter()
        .filter(|def| edited.contains(&def.id))
        .filter_map(|def| def.path.first().copied())
        .collect();
    for section in ["spoilage", "campfire", "mobs"] {
        if edited_sections.contains(section) {
            ensure_section_enabled(&mut doc, section);
        }
    }

    for def in FIELD_DEFS {
        if !edited.contains(&def.id) {
            continue;
        }
        let target = values.get(&def.id).copied().unwrap_or(def.min);
        let current_value = field_get(&current, def.id);
        if (target - current_value).abs() > 1e-9 {
            set_doc_value(&mut doc, def, target)?;
        }
    }

    let text = doc.to_string();
    let updated: GameConfig = toml::from_str(&text)
        .map_err(|error| format!("Config syntax error after editing: {error}"))?;
    updated.validate()?;

    let temp = path.with_extension("toml.tmp");
    std::fs::write(&temp, text)
        .map_err(|error| format!("Could not write {}: {error}", temp.display()))?;
    std::fs::rename(&temp, path)
        .map_err(|error| format!("Could not replace {}: {error}", path.display()))?;
    Ok(())
}

fn ensure_section_enabled(doc: &mut DocumentMut, section: &str) {
    if doc.get(section).is_none() {
        doc.as_table_mut().insert(section, toml_edit::table());
    }
    if let Some(table) = doc.get_mut(section).and_then(|item| item.as_table_mut())
        && !table.contains_key("enabled")
    {
        table.insert("enabled", toml_edit::value(true));
    }
}

fn set_doc_value(doc: &mut DocumentMut, def: &FieldDef, value: f64) -> Result<(), String> {
    let mut item = doc.as_item_mut();
    for key in &def.path[..def.path.len().saturating_sub(1)] {
        if item.get(key).is_none() {
            item.as_table_mut()
                .ok_or_else(|| format!("Config section {key} is not a table"))?
                .insert(key, toml_edit::table());
        }
        item = item
            .get_mut(*key)
            .ok_or_else(|| format!("Missing config section: {key}"))?;
    }
    let key = def
        .path
        .last()
        .ok_or_else(|| "Empty config path".to_string())?;
    let value = def.clamp(value);
    if def.integer {
        item[*key] = toml_edit::value(value as i64);
    } else {
        item[*key] = toml_edit::value(value);
    }
    Ok(())
}

fn launch_game(path: &Path, language: Language) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| {
        tr_args(
            language,
            "Could not find the game executable: {error}",
            &[("error", error.to_string())],
        )
    })?;
    let config = std::fs::canonicalize(path).map_err(|error| {
        tr_args(
            language,
            "Could not resolve {path}: {error}",
            &[
                ("path", path.display().to_string()),
                ("error", error.to_string()),
            ],
        )
    })?;
    let mut command = Command::new(exe);
    command.arg("--game").env("VOXEL_CONFIG", config);
    if let Ok(dir) = std::env::current_dir() {
        command.current_dir(dir);
    }
    command.spawn().map_err(|error| {
        tr_args(
            language,
            "Could not start the game: {error}",
            &[("error", error.to_string())],
        )
    })?;
    Ok(())
}

fn open_in_editor(path: &Path, language: Language) -> Result<(), String> {
    if let Ok(editor) = std::env::var("EDITOR")
        && !editor.trim().is_empty()
    {
        Command::new("sh")
            .arg("-c")
            .arg(format!("exec {editor} \"$1\""))
            .arg("sh")
            .arg(path)
            .spawn()
            .map_err(|error| {
                tr_args(
                    language,
                    "Could not start the editor: {error}",
                    &[("error", error.to_string())],
                )
            })?;
        return Ok(());
    }
    open_in_file_manager(path, language)
}

fn open_in_file_manager(path: &Path, language: Language) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|error| {
                tr_args(
                    language,
                    "Could not open {path}: {error}",
                    &[
                        ("path", path.display().to_string()),
                        ("error", error.to_string()),
                    ],
                )
            })?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(path).spawn().map_err(|error| {
            tr_args(
                language,
                "Could not open {path}: {error}",
                &[
                    ("path", path.display().to_string()),
                    ("error", error.to_string()),
                ],
            )
        })?;
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", &path.to_string_lossy()])
            .spawn()
            .map_err(|error| {
                tr_args(
                    language,
                    "Could not open {path}: {error}",
                    &[
                        ("path", path.display().to_string()),
                        ("error", error.to_string()),
                    ],
                )
            })?;
        return Ok(());
    }
    #[allow(unreachable_code)]
    Err(tr(language, "No file manager is available on this system.").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_preserves_comments_and_other_fields() {
        let raw =
            "# top comment\n[player]\n# speed comment\nmove_speed = 10.0\nsensitivity = 0.01\n";
        let mut doc: DocumentMut = raw.parse().expect("valid toml");
        set_doc_value(&mut doc, field_def(FieldId::MoveSpeed), 12.5).expect("write value");
        let text = doc.to_string();
        assert!(text.contains("# top comment"));
        assert!(text.contains("# speed comment"));
        assert!(text.contains("move_speed = 12.5"));
        assert!(text.contains("sensitivity = 0.01"));
    }

    #[test]
    fn integer_fields_are_written_as_integers() {
        let raw = "[window]\nwidth = 1280\nheight = 720\n";
        let mut doc: DocumentMut = raw.parse().expect("valid toml");
        set_doc_value(&mut doc, field_def(FieldId::WindowWidth), 1600.0).expect("write value");
        assert!(doc.to_string().contains("width = 1600"));
    }

    #[test]
    fn missing_sky_section_is_created() {
        let raw = "[player]\nmove_speed = 10.0\n";
        let mut doc: DocumentMut = raw.parse().expect("valid toml");
        set_doc_value(&mut doc, field_def(FieldId::StarBrightness), 150.0).expect("write value");

        let text = doc.to_string();
        assert!(text.contains("[sky]"));
        assert!(text.contains("star_brightness = 150"));
        assert!(text.contains("move_speed = 10.0"));
    }

    #[test]
    fn editing_spoilage_enables_a_missing_section() {
        let source = std::fs::read_to_string("assets/config.toml").expect("read config");
        let mut doc: DocumentMut = source.parse().expect("valid toml");
        doc.remove("spoilage");
        doc.remove("campfire");
        let path = std::env::temp_dir().join(format!(
            "voxel-survival-spoilage-test-{}.toml",
            std::process::id()
        ));
        std::fs::write(&path, doc.to_string()).expect("write temp config");
        let path_string = path.to_string_lossy().to_string();
        let cfg = GameConfig::try_load(&path_string).expect("load temp config");
        let mut values = values_from_config(&cfg);
        let mut edited = HashSet::new();
        let raw_meat = field_def(FieldId::SpoilageRawMeat).clamp(300.0);
        values.insert(FieldId::SpoilageRawMeat, raw_meat);
        edited.insert(FieldId::SpoilageRawMeat);

        save_values(&path, &values, &edited).expect("save");
        let reloaded = GameConfig::try_load(&path_string).expect("reload");
        assert!(reloaded.spoilage.enabled);
        assert_eq!(reloaded.spoilage.seconds.get("raw_meat"), Some(&300.0));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sky_values_survive_a_save_and_reload() {
        let source = std::fs::read_to_string("assets/config.toml").expect("read config");
        let path = std::env::temp_dir().join(format!(
            "voxel-survival-sky-test-{}.toml",
            std::process::id()
        ));
        std::fs::write(&path, &source).expect("write temp config");
        let path_string = path.to_string_lossy().to_string();
        let cfg = GameConfig::try_load(&path_string).expect("load temp config");
        let mut values = values_from_config(&cfg);
        let mut edited = HashSet::new();

        let day_length = field_def(FieldId::DayLength).clamp(900.0);
        let star_brightness = field_def(FieldId::StarBrightness).clamp(450.0);
        values.insert(FieldId::DayLength, day_length);
        values.insert(FieldId::StarBrightness, star_brightness);
        edited.insert(FieldId::DayLength);
        edited.insert(FieldId::StarBrightness);

        save_values(&path, &values, &edited).expect("save");
        let reloaded = GameConfig::try_load(&path_string).expect("reload");
        assert!((reloaded.sky.day_length_seconds as f64 - day_length).abs() < 1e-6);
        assert!((reloaded.sky.star_brightness as f64 - star_brightness).abs() < 1e-6);
        let text = std::fs::read_to_string(&path).expect("read saved config");
        assert!(text.contains("# Sky"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn save_writes_only_edited_values_and_reloads() {
        let source = std::fs::read_to_string("assets/config.toml").expect("read config");
        let path = std::env::temp_dir().join(format!(
            "voxel-survival-launcher-test-{}.toml",
            std::process::id()
        ));
        std::fs::write(&path, &source).expect("write temp config");
        let path_string = path.to_string_lossy().to_string();
        let cfg = GameConfig::try_load(&path_string).expect("load temp config");
        let mut values = values_from_config(&cfg);
        let mut edited = HashSet::new();
        let speed_target = field_def(FieldId::MoveSpeed).clamp(12.5);
        let gravity_target = field_def(FieldId::Gravity).clamp(30.0);
        values.insert(FieldId::MoveSpeed, speed_target);
        values.insert(FieldId::Gravity, gravity_target);
        edited.insert(FieldId::MoveSpeed);
        edited.insert(FieldId::Gravity);
        save_values(&path, &values, &edited).expect("save");
        let reloaded = GameConfig::try_load(&path_string).expect("reload");
        assert!((reloaded.player.move_speed as f64 - speed_target).abs() < 1e-6);
        assert!((reloaded.player.gravity as f64 - gravity_target).abs() < 1e-6);
        let text = std::fs::read_to_string(&path).expect("read saved config");
        assert!(text.contains("# Player"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn eye_height_stays_inside_the_body() {
        let cfg = GameConfig::load("assets/config.toml");
        let mut data = LauncherData::new(PathBuf::from("assets/config.toml"), &cfg);

        data.set(FieldId::PlayerHeight, 1.0);

        assert!(data.get(FieldId::EyeHeight) <= data.get(FieldId::PlayerHeight));
    }
}
