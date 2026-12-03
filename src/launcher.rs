use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    process::Command,
};

use bevy::{
    app::AppExit,
    prelude::*,
    ui_widgets::{
        Activate, ActivateOnPress, Button as UiButton, Slider, SliderPrecision, SliderRange,
        SliderStep, SliderThumb, SliderValue, TrackClick, ValueChange, slider_self_update,
    },
    window::WindowResolution,
};
use toml_edit::DocumentMut;

use crate::config::{GameConfig, config_path};

const BG: Color = Color::srgb(0.07, 0.065, 0.06);
const PANEL: Color = Color::srgb(0.10, 0.09, 0.08);
const CARD: Color = Color::srgb(0.14, 0.12, 0.10);
const CARD_HOVER: Color = Color::srgb(0.20, 0.17, 0.13);
const ACCENT: Color = Color::srgb(0.93, 0.66, 0.25);
const ACCENT_DARK: Color = Color::srgb(0.42, 0.28, 0.10);
const TEXT: Color = Color::srgb(0.95, 0.93, 0.88);
const MUTED: Color = Color::srgb(0.64, 0.60, 0.53);
const BLUE: Color = Color::srgb(0.22, 0.40, 0.62);
const GREEN: Color = Color::srgb(0.24, 0.55, 0.30);
const QUIT: Color = Color::srgb(0.35, 0.18, 0.15);

// ---------- screens ----------

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Screen {
    #[default]
    Home,
    Settings,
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
}

const CATEGORIES: [(Category, &str, &str); 14] = [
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
    status: String,
}

impl LauncherData {
    fn new(path: PathBuf, cfg: &GameConfig) -> Self {
        let status = format!("Loaded {}", path.display());
        Self {
            path,
            values: values_from_config(cfg),
            edited: HashSet::new(),
            status,
        }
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
}

#[derive(Resource, Default)]
struct LauncherUi {
    screen: Screen,
    category: Category,
}

// ---------- components ----------

#[derive(Component)]
struct HomeScreen;
#[derive(Component)]
struct SettingsScreen;

#[derive(Component)]
struct CategoryTab(Category);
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
struct SaveButton;
#[derive(Component)]
struct ReloadButton;
#[derive(Component)]
struct OpenEditorButton;
#[derive(Component)]
struct PlayButton;
#[derive(Component)]
struct HomeSettingsButton;
#[derive(Component)]
struct HomeQuitButton;
#[derive(Component)]
struct BackButton;

#[derive(Component)]
struct StatusText;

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
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Voxel Survival".to_string(),
                resolution: WindowResolution::new(1280, 800),
                resizable: true,
                ..default()
            }),
            ..default()
        }))
        .add_systems(Startup, (setup_launcher_camera, spawn_launcher_ui))
        .add_systems(
            Update,
            (
                sync_field_labels,
                sync_sliders,
                sync_thumbs,
                sync_status,
                sync_category_ui,
                sync_screen_ui,
                update_home_hover,
            ),
        )
        .add_observer(slider_self_update)
        .add_observer(on_slider_change)
        .add_observer(on_stepper_activate)
        .add_observer(on_tab_activate)
        .add_observer(on_save_activate)
        .add_observer(on_reload_activate)
        .add_observer(on_open_editor_activate)
        .add_observer(on_play_activate)
        .add_observer(on_settings_activate)
        .add_observer(on_quit_activate)
        .add_observer(on_back_activate)
        .run();
}

fn setup_launcher_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

// ---------- spawn UI ----------

fn spawn_launcher_ui(mut commands: Commands, data: Res<LauncherData>, ui: Res<LauncherUi>) {
    spawn_home_screen(&mut commands, &ui);
    spawn_settings_screen(&mut commands, &data, &ui);
}

fn spawn_home_screen(commands: &mut Commands, ui: &LauncherUi) {
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                display: if ui.screen == Screen::Home {
                    Display::Flex
                } else {
                    Display::None
                },
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                flex_direction: FlexDirection::Column,
                ..default()
            },
            BackgroundColor(BG),
            HomeScreen,
        ))
        .with_children(|root| {
            // Логотип
            root.spawn(Node {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(2.0),
                ..default()
            })
            .with_children(|logo| {
                logo.spawn((
                    Text::new("VOXEL"),
                    TextFont {
                        font_size: FontSize::Px(108.0),
                        ..default()
                    },
                    TextColor(ACCENT),
                    Pickable::IGNORE,
                ));
                logo.spawn((
                    Text::new("SURVIVAL"),
                    TextFont {
                        font_size: FontSize::Px(64.0),
                        ..default()
                    },
                    TextColor(TEXT),
                    Pickable::IGNORE,
                ));
                logo.spawn((
                    Text::new("a voxel adventure"),
                    TextFont {
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(MUTED),
                    Node {
                        margin: UiRect::top(Val::Px(14.0)),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            });

            // Отступ
            root.spawn(Node {
                height: Val::Px(64.0),
                ..default()
            });

            // Кнопки
            root.spawn(Node {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(12.0),
                ..default()
            })
            .with_children(|buttons| {
                spawn_menu_button(buttons, "PLAY", GREEN, PlayButton);
                spawn_menu_button(buttons, "Settings", BLUE, HomeSettingsButton);
                spawn_menu_button(buttons, "Quit", QUIT, HomeQuitButton);
            });

            // Версия внизу
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(24.0),
                    left: Val::Px(0.0),
                    right: Val::Px(0.0),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_child((
                Text::new("v0.1.0"),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(MUTED),
                Pickable::IGNORE,
            ));
        });
}

fn spawn_menu_button(
    parent: &mut ChildSpawnerCommands<'_>,
    label: &str,
    color: Color,
    marker: impl Component,
) {
    parent
        .spawn((
            UiButton,
            ActivateOnPress,
            Node {
                width: Val::Px(280.0),
                padding: UiRect::axes(Val::Px(24.0), Val::Px(16.0)),
                border_radius: BorderRadius::all(Val::Px(10.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(color),
            HomeButtonBase(color),
            marker,
        ))
        .with_child((
            Text::new(label),
            TextFont {
                font_size: FontSize::Px(18.0),
                ..default()
            },
            TextColor(Color::WHITE),
            Pickable::IGNORE,
        ));
}

fn spawn_settings_screen(commands: &mut Commands, data: &LauncherData, ui: &LauncherUi) {
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                display: if ui.screen == Screen::Settings {
                    Display::Flex
                } else {
                    Display::None
                },
                flex_direction: FlexDirection::Row,
                ..default()
            },
            BackgroundColor(BG),
            SettingsScreen,
        ))
        .with_children(|root| {
            spawn_sidebar(root, ui);
            spawn_main_panel(root, data, ui);
        });
}

fn spawn_sidebar(parent: &mut ChildSpawnerCommands<'_>, ui: &LauncherUi) {
    parent
        .spawn((
            Node {
                width: Val::Px(250.0),
                height: Val::Percent(100.0),
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(20.0)),
                row_gap: Val::Px(8.0),
                ..default()
            },
            BackgroundColor(PANEL),
        ))
        .with_children(|side| {
            // Кнопка «назад»
            side.spawn((
                UiButton,
                ActivateOnPress,
                Node {
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                    border_radius: BorderRadius::all(Val::Px(4.0)),
                    align_self: AlignSelf::FlexStart,
                    margin: UiRect::bottom(Val::Px(20.0)),
                    ..default()
                },
                BackgroundColor(CARD),
                BackButton,
            ))
            .with_child((
                Text::new("← Back"),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(MUTED),
                Pickable::IGNORE,
            ));

            side.spawn((
                Text::new("SETTINGS"),
                TextFont {
                    font_size: FontSize::Px(22.0),
                    ..default()
                },
                TextColor(ACCENT),
                Pickable::IGNORE,
            ));
            side.spawn((
                Text::new("Tune your world"),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(MUTED),
                Node {
                    margin: UiRect::bottom(Val::Px(18.0)),
                    ..default()
                },
                Pickable::IGNORE,
            ));

            for (category, label, _) in CATEGORIES {
                let active = category == ui.category;
                side.spawn((
                    UiButton,
                    ActivateOnPress,
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
                        border_radius: BorderRadius::all(Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(if active { ACCENT_DARK } else { CARD }),
                    CategoryTab(category),
                ))
                .with_child((
                    Text::new(label),
                    TextFont {
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(if active { Color::WHITE } else { TEXT }),
                    Pickable::IGNORE,
                ));
            }

            side.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });
            side.spawn((
                Text::new("Tip: hold Shift for larger steps and Ctrl for fine steps."),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(MUTED),
                Pickable::IGNORE,
            ));
        });
}

fn spawn_main_panel(parent: &mut ChildSpawnerCommands<'_>, data: &LauncherData, ui: &LauncherUi) {
    parent
        .spawn(Node {
            flex_grow: 1.0,
            height: Val::Percent(100.0),
            display: Display::Flex,
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(Val::Px(28.0)),
            row_gap: Val::Px(16.0),
            ..default()
        })
        .with_children(|main| {
            // Заголовок: только путь к конфигу (без дублирования «Settings»)
            main.spawn((
                Text::new(format!(
                    "Changes are written to {} when you save or start the game.",
                    data.path.display()
                )),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(MUTED),
                Pickable::IGNORE,
            ));

            // Контент категорий
            main.spawn(Node {
                flex_grow: 1.0,
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(10.0),
                ..default()
            })
            .with_children(|panels| {
                for (category, _, description) in CATEGORIES {
                    panels
                        .spawn((
                            Node {
                                display: if category == ui.category {
                                    Display::Flex
                                } else {
                                    Display::None
                                },
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(10.0),
                                ..default()
                            },
                            CategoryPanel(category),
                        ))
                        .with_children(|panel| {
                            panel.spawn((
                                Text::new(description),
                                TextFont {
                                    font_size: FontSize::Px(14.0),
                                    ..default()
                                },
                                TextColor(MUTED),
                                Node {
                                    margin: UiRect::bottom(Val::Px(6.0)),
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ));
                            for def in FIELD_DEFS.iter().filter(|def| def.category == category) {
                                spawn_field_row(panel, def, data);
                            }
                        });
                }
            });

            // Статус
            main.spawn((
                Text::new(data.status.clone()),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(ACCENT),
                StatusText,
                Pickable::IGNORE,
            ));

            // Кнопки действий
            main.spawn(Node {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                ..default()
            })
            .with_children(|bar| {
                spawn_button(bar, "Reload file", CARD_HOVER, ReloadButton);
                spawn_button(bar, "Open in editor", CARD_HOVER, OpenEditorButton);
                spawn_button(bar, "Save", BLUE, SaveButton);
                bar.spawn(Node {
                    flex_grow: 1.0,
                    ..default()
                });
                spawn_button(bar, "Play", GREEN, PlayButton);
            });
        });
}

fn spawn_field_row(parent: &mut ChildSpawnerCommands<'_>, def: &FieldDef, data: &LauncherData) {
    let value = data.get(def.id);
    let norm = ((value - def.min) / (def.max - def.min)).clamp(0.0, 1.0);

    parent
        .spawn((
            Node {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                padding: UiRect::all(Val::Px(12.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(CARD),
        ))
        .with_children(|row| {
            row.spawn(Node {
                width: Val::Px(240.0),
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                ..default()
            })
            .with_children(|labels| {
                labels.spawn((
                    Text::new(def.label),
                    TextFont {
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(TEXT),
                    Pickable::IGNORE,
                ));
                labels.spawn((
                    Text::new(def.hint),
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(MUTED),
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
                    width: Val::Px(250.0),
                    height: Val::Px(18.0),
                    border_radius: BorderRadius::all(Val::Px(9.0)),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.20, 0.18, 0.15)),
                SliderField(def.id),
            ))
            .with_child((
                SliderThumb,
                FieldThumb(def.id),
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent((norm * 100.0) as f32),
                    top: Val::Px(-2.0),
                    width: Val::Px(14.0),
                    height: Val::Px(22.0),
                    border_radius: BorderRadius::all(Val::Px(7.0)),
                    ..default()
                },
                BackgroundColor(ACCENT),
            ));

            row.spawn((
                Text::new(def.format(value)),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(ACCENT),
                TextLayout {
                    justify: Justify::Center,
                    ..default()
                },
                Node {
                    width: Val::Px(80.0),
                    ..default()
                },
                FieldValueLabel(def.id),
                Pickable::IGNORE,
            ));

            spawn_step_button(row, "-", def.id, -def.step);
            spawn_step_button(row, "+", def.id, def.step);
        });
}

fn spawn_step_button(
    parent: &mut ChildSpawnerCommands<'_>,
    label: &str,
    field: FieldId,
    delta: f64,
) {
    parent
        .spawn((
            UiButton,
            ActivateOnPress,
            Node {
                width: Val::Px(34.0),
                height: Val::Px(30.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(Val::Px(5.0)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.22, 0.20, 0.17)),
            StepperButton { field, delta },
        ))
        .with_child((
            Text::new(label),
            TextFont {
                font_size: FontSize::Px(17.0),
                ..default()
            },
            TextColor(TEXT),
            Pickable::IGNORE,
        ));
}

fn spawn_button(
    parent: &mut ChildSpawnerCommands<'_>,
    label: &str,
    color: Color,
    marker: impl Component,
) {
    parent
        .spawn((
            UiButton,
            ActivateOnPress,
            Node {
                padding: UiRect::axes(Val::Px(18.0), Val::Px(10.0)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            },
            BackgroundColor(color),
            marker,
        ))
        .with_child((
            Text::new(label),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::WHITE),
            Pickable::IGNORE,
        ));
}

// ---------- hover на кнопках главного экрана ----------

#[derive(Component)]
struct HomeButtonBase(Color);

fn update_home_hover(
    mut buttons: Query<
        (&Interaction, &HomeButtonBase, &mut BackgroundColor),
        (Changed<Interaction>, With<UiButton>),
    >,
) {
    for (interaction, base, mut bg) in &mut buttons {
        let c = base.0.to_srgba();
        let (r, g, b) = match *interaction {
            Interaction::Hovered => (
                (c.red + 0.08).min(1.0),
                (c.green + 0.08).min(1.0),
                (c.blue + 0.08).min(1.0),
            ),
            Interaction::Pressed => (
                (c.red - 0.06).max(0.0),
                (c.green - 0.06).max(0.0),
                (c.blue - 0.06).max(0.0),
            ),
            Interaction::None => (c.red, c.green, c.blue),
        };
        *bg = BackgroundColor(Color::srgba(r, g, b, c.alpha));
    }
}

// ---------- UI sync ----------

fn sync_field_labels(data: Res<LauncherData>, mut labels: Query<(&FieldValueLabel, &mut Text)>) {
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

fn sync_status(data: Res<LauncherData>, mut status: Query<&mut Text, With<StatusText>>) {
    if let Ok(mut text) = status.single_mut()
        && text.0 != data.status
    {
        *text = Text::new(data.status.as_str());
    }
}

fn sync_category_ui(
    ui: Res<LauncherUi>,
    mut panels: Query<(&CategoryPanel, &mut Node)>,
    mut tabs: Query<(&CategoryTab, &mut BackgroundColor)>,
) {
    if !ui.is_changed() {
        return;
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
    for (tab, mut background) in &mut tabs {
        let color = if tab.0 == ui.category {
            ACCENT_DARK
        } else {
            CARD
        };
        if background.0 != color {
            *background = BackgroundColor(color);
        }
    }
}

fn sync_screen_ui(
    ui: Res<LauncherUi>,
    mut home: Query<&mut Node, (With<HomeScreen>, Without<SettingsScreen>)>,
    mut settings: Query<&mut Node, (With<SettingsScreen>, Without<HomeScreen>)>,
) {
    if !ui.is_changed() {
        return;
    }
    if let Ok(mut node) = home.single_mut() {
        let display = if ui.screen == Screen::Home {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    if let Ok(mut node) = settings.single_mut() {
        let display = if ui.screen == Screen::Settings {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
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

fn on_tab_activate(activate: On<Activate>, tabs: Query<&CategoryTab>, mut ui: ResMut<LauncherUi>) {
    let Ok(tab) = tabs.get(activate.entity) else {
        return;
    };
    ui.category = tab.0;
}

fn on_settings_activate(
    activate: On<Activate>,
    settings: Query<(), With<HomeSettingsButton>>,
    mut ui: ResMut<LauncherUi>,
) {
    if !settings.contains(activate.entity) {
        return;
    }
    ui.screen = Screen::Settings;
}

fn on_quit_activate(
    activate: On<Activate>,
    quit: Query<(), With<HomeQuitButton>>,
    mut exit: MessageWriter<AppExit>,
) {
    if !quit.contains(activate.entity) {
        return;
    }
    exit.write(AppExit::Success);
}

fn on_back_activate(
    activate: On<Activate>,
    back: Query<(), With<BackButton>>,
    mut ui: ResMut<LauncherUi>,
) {
    if !back.contains(activate.entity) {
        return;
    }
    ui.screen = Screen::Home;
}

fn on_save_activate(
    activate: On<Activate>,
    save: Query<(), With<SaveButton>>,
    mut data: ResMut<LauncherData>,
) {
    if !save.contains(activate.entity) {
        return;
    }
    match save_values(&data.path, &data.values, &data.edited) {
        Ok(()) => {
            data.edited.clear();
            data.status = format!("Saved to {}", data.path.display());
        }
        Err(error) => data.status = error,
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
    let path = data.path.to_string_lossy().to_string();
    match GameConfig::try_load(&path) {
        Ok(cfg) => {
            data.values = values_from_config(&cfg);
            data.edited.clear();
            data.status = format!("Reloaded {}", data.path.display());
        }
        Err(error) => data.status = error,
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
    match open_in_editor(&data.path) {
        Ok(()) => {
            data.status = format!(
                "Opened {}. Use Reload file after editing.",
                data.path.display()
            )
        }
        Err(error) => data.status = error,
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
    let result =
        save_values(&data.path, &data.values, &data.edited).and_then(|()| launch_game(&data.path));
    match result {
        Ok(()) => {
            exit.write(AppExit::Success);
        }
        Err(error) => {
            data.status = error;
        }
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
    for section in ["spoilage", "campfire"] {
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

fn launch_game(path: &Path) -> Result<(), String> {
    let exe = std::env::current_exe()
        .map_err(|error| format!("Could not find the game executable: {error}"))?;
    let config = std::fs::canonicalize(path)
        .map_err(|error| format!("Could not resolve {}: {error}", path.display()))?;
    let mut command = Command::new(exe);
    command.arg("--game").env("VOXEL_CONFIG", config);
    if let Ok(dir) = std::env::current_dir() {
        command.current_dir(dir);
    }
    command
        .spawn()
        .map_err(|error| format!("Could not start the game: {error}"))?;
    Ok(())
}

fn open_in_editor(path: &Path) -> Result<(), String> {
    if let Ok(editor) = std::env::var("EDITOR")
        && !editor.trim().is_empty()
    {
        Command::new("sh")
            .arg("-c")
            .arg(format!("exec {editor} \"$1\""))
            .arg("sh")
            .arg(path)
            .spawn()
            .map_err(|error| format!("Could not start the editor: {error}"))?;
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|error| format!("Could not open the config: {error}"))?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|error| format!("Could not open the config: {error}"))?;
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", &path.to_string_lossy()])
            .spawn()
            .map_err(|error| format!("Could not open the config: {error}"))?;
        return Ok(());
    }
    #[allow(unreachable_code)]
    Err("No editor launcher is available on this system.".to_string())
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
