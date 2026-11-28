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
    Leaves,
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
}

#[derive(Debug, Clone, Deserialize)]
pub struct ItemDef {
    pub name: String,
    pub max_stack: Option<u32>,
    pub tool: Option<ToolSpec>,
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

#[derive(Debug, Clone, Deserialize)]
pub struct PlayerCfg {
    pub move_speed: f32,
    pub sensitivity: f32,
    pub spawn_x: f32,
    pub spawn_y: f32,
    pub spawn_z: f32,
    pub spawn_clear_radius: f32,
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
    pub light_pitch: f32,
    pub light_yaw: f32,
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

#[derive(Resource, Debug, Clone, Deserialize)]
pub struct GameConfig {
    pub window: WindowCfg,
    pub player: PlayerCfg,
    pub world: WorldCfg,
    pub streaming: StreamingCfg,
    pub trees: TreesCfg,
    pub mining: MiningCfg,
    pub inventory: InventoryCfg,
    pub voxels: HashMap<VoxelType, VoxelDef>,
    pub items: HashMap<ItemId, ItemDef>,
}

impl GameConfig {
    pub fn load(path: &str) -> Arc<Self> {
        let raw = fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("Не удалось прочитать конфиг {path}: {e}"));
        let cfg: Self =
            toml::from_str(&raw).unwrap_or_else(|e| panic!("Ошибка синтаксиса в {path}: {e}"));
        Arc::new(cfg)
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
