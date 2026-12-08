use bevy::prelude::*;
use serde::Deserialize;
use std::{collections::HashMap, fs, sync::Arc};

pub type ItemId = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
pub enum VoxelType {
    Air,
    Grass,
    Dirt,
    Stone,
    Wood,
    HewnWood,
    Leaves,
    Ash,
    BloodMoss,
    BloodLeaves,
    Workbench,
    SharpStone,
    Campfire,
    Coal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolKind {
    Axe,
    Pickaxe,
    Shovel,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ToolSpec {
    pub kind: ToolKind,
    pub multiplier: f32,
    #[serde(default)]
    pub damage_per_second: Option<f32>,
    #[serde(default)]
    pub cluster_size: Option<usize>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlaceDef {
    pub voxel: VoxelType,
    /// Размер постройки в вокселях: [длина, высота, ширина].
    pub size: [i32; 3],
    #[serde(default)]
    pub auto_orient: bool,
    #[serde(default)]
    pub rotate: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FoodDef {
    /// How much hunger this food restores.
    pub hunger: f32,
    #[serde(default = "default_true")]
    pub edible: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
pub struct ItemDef {
    pub name: String,
    pub max_stack: Option<u32>,
    pub tool: Option<ToolSpec>,
    #[serde(default)]
    pub place: Option<PlaceDef>,
    #[serde(default)]
    pub food: Option<FoodDef>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DebrisDef {
    pub count: [usize; 2],
    pub size: [f32; 2],
    pub lifetime: [f32; 2],
}

#[derive(Debug, Clone, Deserialize)]
pub struct VoxelDef {
    pub hp: f32,
    pub color: [f32; 3],
    pub effective_tool: Option<ToolKind>,
    pub drop_default: Option<ItemId>,
    pub drop_with_tool: Option<ItemId>,
    pub debris: DebrisDef,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StarterItem {
    pub id: ItemId,
    pub count: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WindowCfg {
    pub width: u32,
    pub height: u32,
}

/// Launcher and in-game interface preferences.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct UiCfg {
    /// `"en"` or `"ru"`.
    pub language: String,
}

impl Default for UiCfg {
    fn default() -> Self {
        Self {
            language: "en".to_string(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlayerCfg {
    pub move_speed: f32,
    pub sensitivity: f32,
    pub spawn_x: f32,
    pub spawn_y: f32,
    pub spawn_z: f32,
    pub spawn_clear_radius: f32,
    #[serde(default = "default_gravity")]
    pub gravity: f32,
    #[serde(default = "default_jump_speed")]
    pub jump_speed: f32,
    #[serde(default = "default_player_radius")]
    pub player_radius: f32,
    #[serde(default = "default_player_height")]
    pub player_height: f32,
    #[serde(default = "default_eye_height")]
    pub eye_height: f32,
    #[serde(default = "default_step_height")]
    pub step_height: f32,
    #[serde(default = "default_max_fall_speed")]
    pub max_fall_speed: f32,
}

fn default_gravity() -> f32 {
    24.0
}
fn default_jump_speed() -> f32 {
    7.5
}
fn default_player_radius() -> f32 {
    0.3
}
fn default_player_height() -> f32 {
    1.8
}
fn default_eye_height() -> f32 {
    1.6
}
fn default_step_height() -> f32 {
    0.2
}
fn default_max_fall_speed() -> f32 {
    50.0
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorldCfg {
    pub seed: u32,
    pub voxel_size: f32,
    pub chunk_size: usize,
    pub terrain_height: i32,
    pub grass_depth: i32,
    pub dirt_depth: i32,
    pub cave_scale: f64,
    pub cave_threshold: f64,
    pub light_illuminance: f32,
    /// Maximum height variation of the surface, in voxels.
    #[serde(default = "default_terrain_variation")]
    pub terrain_variation: i32,
    /// Small-scale surface roughness added on top of the rolling hills.
    #[serde(default = "default_terrain_detail")]
    pub terrain_detail: f32,
}

fn default_terrain_variation() -> i32 {
    10
}

fn default_terrain_detail() -> f32 {
    2.0
}

/// Selects the three surface biomes. The values are intentionally simple:
/// low-frequency noise picks a biome, and the spawn point is softly biased
/// towards the dark forest.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct BiomesCfg {
    pub enabled: bool,
    pub scale: f64,
    /// Noise values below this are dark forest.
    pub forest_threshold: f32,
    /// Noise values below this (but above the forest threshold) are blood fen.
    pub fen_threshold: f32,
    pub forest_tree_factor: f32,
    pub fen_tree_factor: f32,
    pub ash_tree_factor: f32,
}

impl Default for BiomesCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            scale: 0.0034,
            forest_threshold: 0.08,
            fen_threshold: 0.36,
            forest_tree_factor: 1.2,
            fen_tree_factor: 0.9,
            ash_tree_factor: 0.18,
        }
    }
}

/// Passive animals that wander the surface.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct MobsCfg {
    pub enabled: bool,
    /// Maximum number of animals alive at once.
    pub max_count: usize,
    /// Seconds between spawn attempts.
    pub spawn_interval: f32,
    /// Closest spawn distance from the player, in world units.
    pub spawn_min_distance: f32,
    /// Farthest spawn distance from the player, in world units.
    pub spawn_max_distance: f32,
    /// Animals farther away than this are removed.
    pub despawn_distance: f32,
    /// Base wandering speed, in units per second.
    pub walk_speed: f32,
    /// Speed while running from the player.
    pub flee_speed: f32,
    /// Damage dealt by one player strike.
    pub attack_damage: f32,
}

impl Default for MobsCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            max_count: 8,
            spawn_interval: 0.9,
            spawn_min_distance: 10.0,
            spawn_max_distance: 28.0,
            despawn_distance: 52.0,
            walk_speed: 1.15,
            flee_speed: 3.4,
            attack_damage: 4.0,
        }
    }
}

/// Fog, ambient particles and procedural audio.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct AtmosphereCfg {
    pub enabled: bool,
    /// Distance at which fog becomes strong, in world units.
    pub fog_visibility: f32,
    pub fog_day_color: [f32; 3],
    pub fog_night_color: [f32; 3],
    pub ambient_volume: f32,
    pub fire_volume: f32,
    pub motes: usize,
    pub fog_banks: usize,
    pub fire_particles: usize,
}

impl Default for AtmosphereCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            fog_visibility: 58.0,
            fog_day_color: [0.31, 0.33, 0.39],
            fog_night_color: [0.075, 0.085, 0.14],
            ambient_volume: 0.32,
            fire_volume: 0.72,
            motes: 72,
            fog_banks: 10,
            fire_particles: 16,
        }
    }
}

/// Atmosphere, celestial bodies and the day/night cycle.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct SkyCfg {
    /// Length of one full day/night cycle in seconds.
    pub day_length_seconds: f32,
    /// Time of day when the game starts. 0 is midnight, 12 is noon.
    pub start_time_hours: f32,
    /// Directional moonlight illuminance at night.
    pub moon_illuminance: f32,
    /// Ambient fill light during the day.
    pub ambient_day: f32,
    /// Ambient fill light at night.
    pub ambient_night: f32,
    /// Brightness of the procedural star field.
    pub star_brightness: f32,
}

impl Default for SkyCfg {
    fn default() -> Self {
        Self {
            day_length_seconds: 600.0,
            start_time_hours: 8.0,
            moon_illuminance: 500.0,
            ambient_day: 120.0,
            ambient_night: 45.0,
            star_brightness: 300.0,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct StreamingCfg {
    pub load_radius: i32,
    pub unload_radius: i32,
    pub vertical_load_radius: i32,
    pub generations_per_frame: usize,
    pub meshes_per_frame: usize,
    pub max_concurrent_jobs: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TreesCfg {
    pub grid: i32,
    pub cell_jitter: i32,
    pub spawn_chance: f32,
    pub trunk_height: [i32; 2],
    pub trunk_thickness: [i32; 2],
    pub crown_radius_x: [i32; 2],
    pub crown_radius_y: [i32; 2],
    pub crown_radius_z: [i32; 2],
    pub crown_offset_x: [i32; 2],
    pub crown_offset_z: [i32; 2],
    pub hole_chance: [f32; 2],
}

#[derive(Debug, Clone, Deserialize)]
pub struct MiningCfg {
    pub damage_per_second: f32,
    pub max_distance: f32,
    pub default_cluster_size: usize,
    pub shovel_cluster_size: usize,
    pub axe_cluster_size: usize,
    pub tree_hits_without_axe: u32,
    pub debris_gravity: f32,
    pub debris_fade_time: f32,
    pub overlay_scale: f32,
    pub tree_crumble_budget: usize,
    pub tree_wood_debris_chance: f64,
    pub tree_leaves_debris_chance: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InventoryCfg {
    pub slots: usize,
    pub hotbar_slots: usize,
    pub default_max_stack: u32,
    pub starter_items: Vec<StarterItem>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BuildingCfg {
    pub enabled: bool,
    pub max_distance: f32,
    pub place_button: String,
    pub place_cooldown: f32,
    pub place_on_hold: bool,
    pub rotate_key: String,
    pub rotate_step_degrees: f32,
    pub auto_orient: bool,
    pub consume_items: bool,
    /// Сколько предметов списывается за одну установку.
    pub consume_per_placement: u32,
    pub max_voxels_per_placement: usize,
    pub snap_stacking: bool,
    pub avoid_camera: bool,
    pub preview_scale: f32,
    pub preview_valid_color: [f32; 4],
    pub preview_invalid_color: [f32; 4],
}

#[derive(Debug, Clone, Deserialize)]
pub struct ItemStackCfg {
    pub id: ItemId,
    pub count: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HewingCfg {
    pub enabled: bool,
    pub input_item: ItemId,
    pub tool: ToolKind,
    pub into_voxel: VoxelType,
    #[serde(default = "default_hew_button")]
    pub button: String,
}

fn default_hew_button() -> String {
    "right".to_string()
}

#[derive(Debug, Clone, Deserialize)]
pub struct ToolMenuCfg {
    pub name: String,
    pub output: ItemStackCfg,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SharpeningCfg {
    pub enabled: bool,
    pub input_item: ItemId,
    pub held_item: ItemId,
    pub output: ItemStackCfg,
    pub consume_held: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssemblyCfg {
    pub name: String,
    pub inputs: Vec<ItemStackCfg>,
    pub output: ItemStackCfg,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CraftingCfg {
    pub enabled: bool,
    pub interact_button: String,
    pub max_distance: f32,
    pub cooldown: f32,

    /// Placed log + axe → workbench item in the inventory.
    pub workbench_from_item: ItemId,
    pub workbench_with_tool: ToolKind,
    pub workbench_into_item: ItemId,
    pub workbench_into_count: u32,

    /// Trigger for the tool menu: a stick on the workbench + a stick in hand.
    pub stick_item: ItemId,
    pub tool_menu: Vec<ToolMenuCfg>,

    pub hewing: HewingCfg,
    pub sharpening: SharpeningCfg,
    #[serde(default)]
    pub assemblies: Vec<AssemblyCfg>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FuelCfg {
    pub item: ItemId,
    pub seconds: f32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CookingCfg {
    pub input: ItemId,
    pub output: ItemStackCfg,
}

/// Hunger, body temperature and fatigue.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct NeedsCfg {
    pub enabled: bool,
    pub max_hunger: f32,
    /// Hunger lost per second while idle.
    pub hunger_per_second: f32,
    pub sprint_hunger_multiplier: f32,
    pub work_hunger_multiplier: f32,

    pub max_health: f32,
    pub health_regen_per_second: f32,
    /// Hunger fraction required before health regenerates.
    pub health_regen_hunger_fraction: f32,
    pub starving_damage_per_second: f32,
    pub cold_damage_per_second: f32,

    pub max_fatigue: f32,
    pub fatigue_per_second_moving: f32,
    pub fatigue_per_second_sprinting: f32,
    pub fatigue_per_second_working: f32,
    /// Extra fatigue for one placed block.
    pub fatigue_per_placement: f32,
    pub fatigue_recovery_per_second: f32,
    /// Fraction of movement speed lost at maximum fatigue.
    pub fatigue_speed_penalty: f32,
    pub sprint_multiplier: f32,
    pub sprint_key: String,
    pub eat_key: String,

    pub day_temperature: f32,
    pub night_temperature: f32,
    /// Temperature added by standing next to a campfire.
    pub fire_heat: f32,
    /// Below this temperature the player gets cold.
    pub cold_temperature: f32,
    /// How quickly body temperature follows the target, per second.
    pub temperature_response: f32,
    /// Fraction of movement speed lost while starving.
    pub starving_speed_penalty: f32,
}

impl Default for NeedsCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            max_hunger: 100.0,
            hunger_per_second: 0.12,
            sprint_hunger_multiplier: 1.8,
            work_hunger_multiplier: 1.25,
            max_health: 100.0,
            health_regen_per_second: 0.4,
            health_regen_hunger_fraction: 0.35,
            starving_damage_per_second: 1.2,
            cold_damage_per_second: 0.8,
            max_fatigue: 100.0,
            fatigue_per_second_moving: 0.25,
            fatigue_per_second_sprinting: 1.4,
            fatigue_per_second_working: 2.0,
            fatigue_per_placement: 1.5,
            fatigue_recovery_per_second: 0.9,
            fatigue_speed_penalty: 0.45,
            sprint_multiplier: 1.6,
            sprint_key: "Shift".to_string(),
            eat_key: "F".to_string(),
            day_temperature: 20.0,
            night_temperature: 5.0,
            fire_heat: 22.0,
            cold_temperature: 10.0,
            temperature_response: 0.15,
            starving_speed_penalty: 0.35,
        }
    }
}

/// Per-item spoilage. Item ids map to the number of seconds they stay fresh.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct SpoilageCfg {
    pub enabled: bool,
    pub spoil_into: ItemId,
    pub seconds: HashMap<ItemId, f32>,
}

impl Default for SpoilageCfg {
    fn default() -> Self {
        let mut seconds = HashMap::new();
        seconds.insert("raw_meat".to_string(), 240.0);
        seconds.insert("cooked_meat".to_string(), 900.0);
        seconds.insert("dried_meat".to_string(), 1800.0);
        seconds.insert("berry".to_string(), 1200.0);
        Self {
            enabled: false,
            spoil_into: "rotten_meat".to_string(),
            seconds,
        }
    }
}

/// Campfire crafting, burning, light, heat and cooking.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct CampfireCfg {
    pub enabled: bool,
    pub interact_button: String,
    pub max_distance: f32,
    pub cooldown: f32,

    /// Placed branches of this item are used to assemble a campfire.
    pub branch_item: ItemId,
    pub min_branches: u32,
    /// Maximum horizontal distance in voxels between branches in one pile.
    pub branch_radius: f32,
    /// Seconds of burn time contributed by one branch.
    pub branch_burn_seconds: f32,
    pub max_fuel_seconds: f32,

    /// Footprint of the campfire structure in voxels.
    pub size: [i32; 3],
    pub heat_radius: f32,
    pub light_color: [f32; 3],
    pub light_intensity: f32,
    pub light_range: f32,
    /// Voxel the campfire turns into after burning out.
    pub burnt_voxel: VoxelType,

    pub fuels: Vec<FuelCfg>,
    pub cooking: Vec<CookingCfg>,
}

impl Default for CampfireCfg {
    fn default() -> Self {
        Self {
            enabled: false,
            interact_button: "left".to_string(),
            max_distance: 5.0,
            cooldown: 0.35,
            branch_item: "stick".to_string(),
            min_branches: 2,
            branch_radius: 6.0,
            branch_burn_seconds: 40.0,
            max_fuel_seconds: 600.0,
            size: [5, 2, 5],
            heat_radius: 4.0,
            light_color: [1.0, 0.55, 0.20],
            light_intensity: 1800.0,
            light_range: 10.0,
            burnt_voxel: VoxelType::Coal,
            fuels: vec![
                FuelCfg {
                    item: "stick".to_string(),
                    seconds: 35.0,
                },
                FuelCfg {
                    item: "log".to_string(),
                    seconds: 150.0,
                },
                FuelCfg {
                    item: "coal".to_string(),
                    seconds: 300.0,
                },
            ],
            cooking: vec![
                CookingCfg {
                    input: "raw_meat".to_string(),
                    output: ItemStackCfg {
                        id: "cooked_meat".to_string(),
                        count: 1,
                    },
                },
                CookingCfg {
                    input: "cooked_meat".to_string(),
                    output: ItemStackCfg {
                        id: "dried_meat".to_string(),
                        count: 1,
                    },
                },
            ],
        }
    }
}

#[derive(Resource, Debug, Clone, Deserialize)]
pub struct GameConfig {
    #[serde(default)]
    pub ui: UiCfg,
    pub window: WindowCfg,
    pub player: PlayerCfg,
    pub world: WorldCfg,
    #[serde(default)]
    pub sky: SkyCfg,
    #[serde(default)]
    pub biomes: BiomesCfg,
    #[serde(default)]
    pub atmosphere: AtmosphereCfg,
    #[serde(default)]
    pub mobs: MobsCfg,
    #[serde(default)]
    pub needs: NeedsCfg,
    #[serde(default)]
    pub spoilage: SpoilageCfg,
    #[serde(default)]
    pub campfire: CampfireCfg,
    pub streaming: StreamingCfg,
    pub trees: TreesCfg,
    pub mining: MiningCfg,
    pub building: BuildingCfg,
    pub crafting: CraftingCfg,
    pub inventory: InventoryCfg,
    pub voxels: HashMap<VoxelType, VoxelDef>,
    pub items: HashMap<ItemId, ItemDef>,
}

pub const DEFAULT_CONFIG_PATH: &str = "assets/config.toml";

/// Path to the config file. The launcher passes an absolute path through this
/// environment variable so the game always reads the file the player just saved.
pub fn config_path() -> String {
    std::env::var("VOXEL_CONFIG").unwrap_or_else(|_| DEFAULT_CONFIG_PATH.to_string())
}

impl GameConfig {
    pub fn try_load(path: &str) -> Result<Arc<Self>, String> {
        let raw =
            fs::read_to_string(path).map_err(|e| format!("Could not read config {path}: {e}"))?;
        let cfg: Self =
            toml::from_str(&raw).map_err(|e| format!("Config syntax error in {path}: {e}"))?;
        cfg.validate()?;
        Ok(Arc::new(cfg))
    }

    pub fn load(path: &str) -> Arc<Self> {
        Self::try_load(path).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Checks references that would otherwise fail silently at runtime.
    pub fn validate(&self) -> Result<(), String> {
        crate::i18n::Language::from_config(&self.ui.language)?;

        let p = &self.player;
        if p.gravity <= 0.0 {
            return Err("Player gravity must be positive".to_string());
        }
        if p.jump_speed < 0.0 {
            return Err("Player jump speed cannot be negative".to_string());
        }
        if p.player_radius <= 0.0 {
            return Err("Player radius must be positive".to_string());
        }
        if p.player_height <= 0.0 {
            return Err("Player height must be positive".to_string());
        }
        if p.eye_height <= 0.0 || p.eye_height > p.player_height {
            return Err("Player eye height must be between 0 and player height".to_string());
        }
        if p.step_height < 0.0 {
            return Err("Player step height cannot be negative".to_string());
        }
        if p.max_fall_speed <= 0.0 {
            return Err("Player max fall speed must be positive".to_string());
        }

        let sky = &self.sky;
        if sky.day_length_seconds <= 0.0 {
            return Err("Sky day length must be positive".to_string());
        }
        if !(0.0..=24.0).contains(&sky.start_time_hours) {
            return Err("Sky start time must be between 0 and 24 hours".to_string());
        }
        if sky.moon_illuminance < 0.0 {
            return Err("Moon illuminance cannot be negative".to_string());
        }
        if sky.ambient_day < 0.0 || sky.ambient_night < 0.0 {
            return Err("Sky ambient light cannot be negative".to_string());
        }
        if sky.star_brightness < 0.0 {
            return Err("Star brightness cannot be negative".to_string());
        }
        if self.world.light_illuminance <= 0.0 {
            return Err("Sun illuminance must be positive".to_string());
        }
        if self.world.terrain_variation < 0 || self.world.terrain_detail < 0.0 {
            return Err("Terrain variation cannot be negative".to_string());
        }
        if self.world.terrain_variation as f32 >= self.world.terrain_height as f32 * 0.5 {
            return Err("Terrain variation is too large for the terrain height".to_string());
        }

        let biomes = &self.biomes;
        if biomes.enabled {
            if biomes.scale <= 0.0 {
                return Err("Biome scale must be positive".to_string());
            }
            if biomes.forest_threshold > biomes.fen_threshold {
                return Err("Forest biome threshold must not exceed the fen threshold".to_string());
            }
            if biomes.forest_tree_factor < 0.0
                || biomes.fen_tree_factor < 0.0
                || biomes.ash_tree_factor < 0.0
            {
                return Err("Biome tree factors cannot be negative".to_string());
            }
        }

        let atmosphere = &self.atmosphere;
        if atmosphere.enabled {
            if atmosphere.fog_visibility <= 0.0 {
                return Err("Fog visibility must be positive".to_string());
            }
            for color in [atmosphere.fog_day_color, atmosphere.fog_night_color] {
                if color.iter().any(|channel| !(0.0..=1.0).contains(channel)) {
                    return Err("Fog colors must use channels between 0 and 1".to_string());
                }
            }
            if !(0.0..=1.0).contains(&atmosphere.ambient_volume)
                || !(0.0..=1.0).contains(&atmosphere.fire_volume)
            {
                return Err("Atmosphere volumes must be between 0 and 1".to_string());
            }
            if atmosphere.motes > 512 || atmosphere.fog_banks > 64 || atmosphere.fire_particles > 64
            {
                return Err("Too many atmosphere particles".to_string());
            }
        }

        let mobs = &self.mobs;
        if mobs.enabled {
            if mobs.max_count == 0 || mobs.max_count > 64 {
                return Err("Mob count must be between 1 and 64".to_string());
            }
            if mobs.spawn_interval <= 0.0 {
                return Err("Mob spawn interval must be positive".to_string());
            }
            if mobs.spawn_min_distance < 0.0 || mobs.spawn_max_distance <= mobs.spawn_min_distance {
                return Err("Mob spawn distances are out of order".to_string());
            }
            if mobs.despawn_distance <= mobs.spawn_max_distance {
                return Err("Mob despawn distance must exceed the spawn distance".to_string());
            }
            if mobs.walk_speed <= 0.0 || mobs.flee_speed <= 0.0 {
                return Err("Mob speeds must be positive".to_string());
            }
            if mobs.attack_damage <= 0.0 {
                return Err("Mob attack damage must be positive".to_string());
            }
        }

        let needs = &self.needs;
        if needs.enabled {
            if needs.max_hunger <= 0.0 {
                return Err("Maximum hunger must be positive".to_string());
            }
            if needs.max_fatigue <= 0.0 {
                return Err("Maximum fatigue must be positive".to_string());
            }
            if needs.hunger_per_second < 0.0 {
                return Err("Hunger drain cannot be negative".to_string());
            }
            if needs.fatigue_per_second_moving < 0.0
                || needs.fatigue_per_second_sprinting < 0.0
                || needs.fatigue_per_second_working < 0.0
                || needs.fatigue_per_placement < 0.0
                || needs.fatigue_recovery_per_second < 0.0
            {
                return Err("Fatigue rates cannot be negative".to_string());
            }
            if needs.sprint_multiplier < 1.0 {
                return Err("Sprint multiplier must be at least 1".to_string());
            }
            if !(0.0..1.0).contains(&needs.fatigue_speed_penalty)
                || !(0.0..1.0).contains(&needs.starving_speed_penalty)
            {
                return Err("Speed penalties must be between 0 and 1".to_string());
            }
            if needs.temperature_response <= 0.0 {
                return Err("Temperature response must be positive".to_string());
            }
        }

        let spoilage = &self.spoilage;
        if spoilage.enabled {
            if !self.items.contains_key(&spoilage.spoil_into) {
                return Err(format!(
                    "Unknown spoiled food item: {}",
                    spoilage.spoil_into
                ));
            }
            for (item_id, seconds) in &spoilage.seconds {
                if !self.items.contains_key(item_id) {
                    return Err(format!("Unknown food item in spoilage config: {item_id}"));
                }
                if *seconds <= 0.0 {
                    return Err(format!("Spoilage time must be positive for {item_id}"));
                }
            }
        }

        let fire = &self.campfire;
        if fire.enabled {
            if fire.min_branches < 2 {
                return Err("A campfire needs at least two branches".to_string());
            }
            if fire.branch_radius < 0.0 {
                return Err("Campfire branch radius cannot be negative".to_string());
            }
            if fire.branch_burn_seconds <= 0.0 || fire.max_fuel_seconds <= 0.0 {
                return Err("Campfire burn times must be positive".to_string());
            }
            if fire.max_fuel_seconds < fire.branch_burn_seconds {
                return Err("Campfire maximum fuel is below one branch".to_string());
            }
            if fire.size.iter().any(|value| *value <= 0) {
                return Err("Campfire size must be positive".to_string());
            }
            if fire.heat_radius < 0.0 || fire.light_range < 0.0 {
                return Err("Campfire radii cannot be negative".to_string());
            }
            if fire.light_intensity < 0.0 {
                return Err("Campfire light intensity cannot be negative".to_string());
            }
            if !self.items.contains_key(&fire.branch_item) {
                return Err(format!(
                    "Unknown campfire branch item: {}",
                    fire.branch_item
                ));
            }
            if !self.voxels.contains_key(&VoxelType::Campfire) {
                return Err("Campfire voxel is not configured".to_string());
            }
            if !self.voxels.contains_key(&fire.burnt_voxel) {
                return Err(format!(
                    "Unknown burnt campfire voxel: {:?}",
                    fire.burnt_voxel
                ));
            }
            for fuel in &fire.fuels {
                if !self.items.contains_key(&fuel.item) {
                    return Err(format!("Unknown campfire fuel item: {}", fuel.item));
                }
                if fuel.seconds <= 0.0 {
                    return Err(format!(
                        "Campfire fuel time must be positive: {}",
                        fuel.item
                    ));
                }
            }
            for recipe in &fire.cooking {
                if !self.items.contains_key(&recipe.input) {
                    return Err(format!("Unknown cooking input: {}", recipe.input));
                }
                if !self.items.contains_key(&recipe.output.id) {
                    return Err(format!("Unknown cooking output: {}", recipe.output.id));
                }
            }
        }

        for (id, def) in &self.items {
            if let Some(food) = &def.food
                && food.hunger < 0.0
            {
                return Err(format!("Food hunger cannot be negative: {id}"));
            }
        }

        let c = &self.crafting;

        let mut item_refs = vec![
            c.workbench_from_item.as_str(),
            c.workbench_into_item.as_str(),
            c.stick_item.as_str(),
            c.hewing.input_item.as_str(),
            c.sharpening.input_item.as_str(),
            c.sharpening.held_item.as_str(),
            c.sharpening.output.id.as_str(),
        ];
        for option in &c.tool_menu {
            item_refs.push(option.output.id.as_str());
        }
        for recipe in &c.assemblies {
            item_refs.extend(recipe.inputs.iter().map(|stack| stack.id.as_str()));
            item_refs.push(recipe.output.id.as_str());
        }

        for id in item_refs {
            if !self.items.contains_key(id) {
                return Err(format!("Unknown item in crafting config: {id}"));
            }
        }

        if !self.voxels.contains_key(&c.hewing.into_voxel) {
            return Err(format!(
                "Unknown hewing voxel in crafting config: {:?}",
                c.hewing.into_voxel
            ));
        }

        for (id, def) in &self.items {
            if let Some(place) = &def.place
                && !self.voxels.contains_key(&place.voxel)
            {
                return Err(format!(
                    "Item {id} places an unknown voxel: {:?}",
                    place.voxel
                ));
            }
        }

        for id in [
            c.workbench_from_item.as_str(),
            c.stick_item.as_str(),
            c.sharpening.input_item.as_str(),
        ] {
            if self
                .items
                .get(id)
                .and_then(|def| def.place.as_ref())
                .is_none()
            {
                return Err(format!("Crafting input must be placeable: {id}"));
            }
        }

        Ok(())
    }

    pub fn item(&self, id: &str) -> Option<&ItemDef> {
        self.items.get(id)
    }

    pub fn item_max_stack(&self, id: &str) -> u32 {
        self.items
            .get(id)
            .and_then(|d| d.max_stack)
            .unwrap_or(self.inventory.default_max_stack)
    }

    pub fn food(&self, id: &str) -> Option<&FoodDef> {
        self.items.get(id).and_then(|def| def.food.as_ref())
    }

    pub fn spoil_seconds(&self, id: &str) -> Option<f32> {
        if !self.spoilage.enabled {
            return None;
        }
        self.spoilage.seconds.get(id).copied()
    }

    pub fn voxel(&self, kind: VoxelType) -> Option<&VoxelDef> {
        self.voxels.get(&kind)
    }

    pub fn voxel_color(&self, kind: VoxelType) -> Color {
        let rgb = self.voxel(kind).map(|v| v.color).unwrap_or([1.0, 1.0, 1.0]);
        Color::srgb(rgb[0], rgb[1], rgb[2])
    }
}

#[derive(Resource, Clone)]
pub struct SharedConfig(pub Arc<GameConfig>);

fn letter_key(c: char) -> Option<KeyCode> {
    Some(match c {
        'A' => KeyCode::KeyA,
        'B' => KeyCode::KeyB,
        'C' => KeyCode::KeyC,
        'D' => KeyCode::KeyD,
        'E' => KeyCode::KeyE,
        'F' => KeyCode::KeyF,
        'G' => KeyCode::KeyG,
        'H' => KeyCode::KeyH,
        'I' => KeyCode::KeyI,
        'J' => KeyCode::KeyJ,
        'K' => KeyCode::KeyK,
        'L' => KeyCode::KeyL,
        'M' => KeyCode::KeyM,
        'N' => KeyCode::KeyN,
        'O' => KeyCode::KeyO,
        'P' => KeyCode::KeyP,
        'Q' => KeyCode::KeyQ,
        'R' => KeyCode::KeyR,
        'S' => KeyCode::KeyS,
        'T' => KeyCode::KeyT,
        'U' => KeyCode::KeyU,
        'V' => KeyCode::KeyV,
        'W' => KeyCode::KeyW,
        'X' => KeyCode::KeyX,
        'Y' => KeyCode::KeyY,
        'Z' => KeyCode::KeyZ,
        _ => return None,
    })
}

fn digit_key(c: char) -> Option<KeyCode> {
    Some(match c {
        '0' => KeyCode::Digit0,
        '1' => KeyCode::Digit1,
        '2' => KeyCode::Digit2,
        '3' => KeyCode::Digit3,
        '4' => KeyCode::Digit4,
        '5' => KeyCode::Digit5,
        '6' => KeyCode::Digit6,
        '7' => KeyCode::Digit7,
        '8' => KeyCode::Digit8,
        '9' => KeyCode::Digit9,
        _ => return None,
    })
}

/// Разбирает клавишу из конфига: "C", "KeyC", "Space", "Escape", "Digit1" и т.п.
pub fn parse_key_code(name: &str) -> Option<KeyCode> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }

    let lower = name.to_ascii_lowercase();
    let named = match lower.as_str() {
        "escape" | "esc" => Some(KeyCode::Escape),
        "space" => Some(KeyCode::Space),
        "tab" => Some(KeyCode::Tab),
        "enter" | "return" => Some(KeyCode::Enter),
        "backspace" => Some(KeyCode::Backspace),
        "delete" => Some(KeyCode::Delete),
        "shift" | "shiftleft" => Some(KeyCode::ShiftLeft),
        "shiftright" => Some(KeyCode::ShiftRight),
        "control" | "ctrl" | "controlleft" => Some(KeyCode::ControlLeft),
        "controlright" => Some(KeyCode::ControlRight),
        "alt" | "altleft" => Some(KeyCode::AltLeft),
        "altright" => Some(KeyCode::AltRight),
        "up" | "arrowup" => Some(KeyCode::ArrowUp),
        "down" | "arrowdown" => Some(KeyCode::ArrowDown),
        "left" | "arrowleft" => Some(KeyCode::ArrowLeft),
        "right" | "arrowright" => Some(KeyCode::ArrowRight),
        "home" => Some(KeyCode::Home),
        "end" => Some(KeyCode::End),
        "pageup" => Some(KeyCode::PageUp),
        "pagedown" => Some(KeyCode::PageDown),
        _ => None,
    };
    if named.is_some() {
        return named;
    }

    if let Some(rest) = lower.strip_prefix("key")
        && rest.chars().count() == 1
    {
        return letter_key(rest.chars().next()?.to_ascii_uppercase());
    }
    if let Some(rest) = lower.strip_prefix("digit")
        && rest.chars().count() == 1
    {
        return digit_key(rest.chars().next()?);
    }

    let mut chars = name.chars();
    let first = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    letter_key(first.to_ascii_uppercase()).or_else(|| digit_key(first))
}

/// Разбирает кнопку мыши из конфига: "right", "MouseRight", "lmb" и т.п.
pub fn parse_mouse_button(name: &str) -> Option<MouseButton> {
    match name.trim().to_ascii_lowercase().as_str() {
        "left" | "mouseleft" | "lmb" | "primary" => Some(MouseButton::Left),
        "right" | "mouseright" | "rmb" | "secondary" => Some(MouseButton::Right),
        "middle" | "mousemiddle" | "mmb" => Some(MouseButton::Middle),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_file_parses_world_crafting() {
        let cfg = GameConfig::load("assets/config.toml");

        assert!(cfg.crafting.enabled);
        assert!(!cfg.crafting.assemblies.is_empty());
        assert!(cfg.items.contains_key(&cfg.crafting.workbench_into_item));
        assert!(cfg.voxels.contains_key(&cfg.crafting.hewing.into_voxel));
        assert!(cfg.items.contains_key("sharpened_stone"));
        assert!(cfg.voxels.contains_key(&VoxelType::SharpStone));
    }

    #[test]
    fn config_file_parses_mobs() {
        let cfg = GameConfig::load("assets/config.toml");

        assert!(cfg.mobs.enabled);
        assert!(cfg.mobs.max_count > 0);
        assert!(cfg.items.contains_key("raw_meat"));
        assert!(cfg.mobs.spawn_max_distance > cfg.mobs.spawn_min_distance);
        assert!(cfg.mobs.despawn_distance > cfg.mobs.spawn_max_distance);
    }

    #[test]
    fn crafting_references_known_and_placeable_items() {
        let cfg = GameConfig::load("assets/config.toml");
        let crafting = &cfg.crafting;

        let mut item_refs = vec![
            crafting.workbench_from_item.as_str(),
            crafting.workbench_into_item.as_str(),
            crafting.stick_item.as_str(),
            crafting.hewing.input_item.as_str(),
            crafting.sharpening.input_item.as_str(),
            crafting.sharpening.held_item.as_str(),
            crafting.sharpening.output.id.as_str(),
        ];
        for option in &crafting.tool_menu {
            item_refs.push(option.output.id.as_str());
        }
        for recipe in &crafting.assemblies {
            item_refs.extend(recipe.inputs.iter().map(|stack| stack.id.as_str()));
            item_refs.push(recipe.output.id.as_str());
        }

        for id in item_refs {
            assert!(cfg.items.contains_key(id), "unknown crafting item: {id}");
        }

        for (id, def) in &cfg.items {
            if let Some(place) = &def.place {
                assert!(
                    cfg.voxels.contains_key(&place.voxel),
                    "item {id} places unknown voxel {:?}",
                    place.voxel
                );
            }
        }

        let mut placeable = vec![
            crafting.workbench_from_item.as_str(),
            crafting.stick_item.as_str(),
            crafting.sharpening.input_item.as_str(),
        ];
        for recipe in &crafting.assemblies {
            placeable.extend(recipe.inputs.iter().map(|stack| stack.id.as_str()));
        }
        for id in placeable {
            assert!(
                cfg.items
                    .get(id)
                    .and_then(|def| def.place.as_ref())
                    .is_some(),
                "crafting input must be placeable: {id}"
            );
        }
    }

    #[test]
    fn workbench_is_a_half_log() {
        let cfg = GameConfig::load("assets/config.toml");
        let workbench = cfg
            .item(&cfg.crafting.workbench_into_item)
            .and_then(|def| def.place.as_ref())
            .expect("workbench item must be placeable");

        assert_eq!(workbench.size, [10, 4, 10]);
        assert_eq!(workbench.voxel, VoxelType::Workbench);
    }

    #[test]
    fn wood_drops_sticks_by_hand_and_logs_with_an_axe() {
        let cfg = GameConfig::load("assets/config.toml");
        let wood = cfg.voxel(VoxelType::Wood).expect("wood voxel missing");

        assert_eq!(wood.drop_default.as_deref(), Some("stick"));
        assert_eq!(wood.drop_with_tool.as_deref(), Some("log"));
        assert_eq!(cfg.crafting.hewing.input_item, "log");
        assert_eq!(cfg.crafting.hewing.into_voxel, VoxelType::HewnWood);
        assert_eq!(cfg.crafting.hewing.tool, ToolKind::Axe);

        let hewn = cfg
            .voxel(VoxelType::HewnWood)
            .expect("hewn wood voxel missing");
        assert_eq!(hewn.drop_default.as_deref(), Some("log"));
    }

    #[test]
    fn player_physics_settings_are_valid() {
        let cfg = GameConfig::load("assets/config.toml");
        let p = &cfg.player;

        assert!(p.gravity > 0.0);
        assert!(p.jump_speed >= 0.0);
        assert!(p.player_radius > 0.0);
        assert!(p.player_height > 0.0);
        assert!(p.eye_height > 0.0 && p.eye_height <= p.player_height);
        assert!(p.step_height >= 0.0);
        assert!(p.max_fall_speed > 0.0);
    }

    #[test]
    fn sky_settings_are_valid() {
        let cfg = GameConfig::load("assets/config.toml");
        let sky = &cfg.sky;

        assert!(sky.day_length_seconds > 0.0);
        assert!((0.0..=24.0).contains(&sky.start_time_hours));
        assert!(sky.moon_illuminance >= 0.0);
        assert!(sky.ambient_day >= 0.0);
        assert!(sky.ambient_night >= 0.0);
        assert!(sky.star_brightness >= 0.0);
    }

    #[test]
    fn partial_sky_section_uses_defaults() {
        let sky: SkyCfg = toml::from_str("day_length_seconds = 42.0").expect("parse sky");
        let defaults = SkyCfg::default();

        assert_eq!(sky.day_length_seconds, 42.0);
        assert_eq!(sky.start_time_hours, defaults.start_time_hours);
        assert_eq!(sky.moon_illuminance, defaults.moon_illuminance);
    }

    #[test]
    fn interface_language_defaults_to_english_and_validates_codes() {
        let cfg = GameConfig::load("assets/config.toml");
        assert_eq!(cfg.ui.language, "en");
        assert_eq!(
            crate::i18n::Language::from_config(&cfg.ui.language),
            Ok(crate::i18n::Language::English)
        );

        let ui: UiCfg = toml::from_str("").expect("empty [ui] uses defaults");
        assert_eq!(ui.language, "en");

        let mut broken = (*cfg).clone();
        broken.ui.language = "de".to_string();
        assert!(broken.validate().is_err());
    }

    #[test]
    fn language_save_preserves_comments_and_round_trips() {
        let path = std::env::temp_dir().join(format!(
            "voxel-survival-language-test-{}.toml",
            std::process::id()
        ));
        std::fs::write(
            &path,
            "# top comment\n[ui]\n# language comment\nlanguage = \"en\"\n[player]\nmove_speed = 10.0\n",
        )
        .expect("write temp config");

        crate::i18n::save_language(&path, crate::i18n::Language::Russian).expect("save language");
        let text = std::fs::read_to_string(&path).expect("read config");
        assert!(text.contains("# top comment"));
        assert!(text.contains("# language comment"));
        assert!(text.contains("language = \"ru\""));
        assert!(text.contains("move_speed = 10.0"));

        let cfg: toml::Value = toml::from_str(&text).expect("parse saved config");
        let language = cfg
            .get("ui")
            .and_then(|ui| ui.get("language"))
            .and_then(|value| value.as_str())
            .expect("language field exists");
        assert_eq!(
            crate::i18n::Language::from_config(language),
            Ok(crate::i18n::Language::Russian)
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn survival_config_has_food_and_campfire_content() {
        let cfg = GameConfig::load("assets/config.toml");

        assert!(cfg.needs.enabled);
        assert!(cfg.spoilage.enabled);
        assert!(cfg.campfire.enabled);
        assert!(cfg.voxels.contains_key(&VoxelType::Ash));
        assert!(cfg.voxels.contains_key(&VoxelType::BloodMoss));
        assert!(cfg.voxels.contains_key(&VoxelType::BloodLeaves));
        assert!(cfg.voxels.contains_key(&VoxelType::Campfire));

        assert!(cfg.spoil_seconds("raw_meat").unwrap() < cfg.spoil_seconds("dried_meat").unwrap());
        assert!(cfg.food("raw_meat").is_some());
        assert!(cfg.food("dried_meat").is_some());
        assert!(cfg.food("rotten_meat").is_none());
        assert_eq!(cfg.spoilage.spoil_into, "rotten_meat");

        assert!(cfg.campfire.fuels.iter().any(|fuel| fuel.item == "log"));
        assert!(cfg.campfire.fuels.iter().any(|fuel| fuel.item == "coal"));
        assert!(
            cfg.campfire
                .cooking
                .iter()
                .any(|recipe| recipe.input == "raw_meat" && recipe.output.id == "cooked_meat")
        );
    }
}
