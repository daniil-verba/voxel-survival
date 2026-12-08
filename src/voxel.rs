use bevy::{
    prelude::*,
    render::mesh::Indices,
    tasks::{AsyncComputeTaskPool, Task, TaskPoolBuilder, block_on, poll_once},
};
use noise::{NoiseFn, Perlin};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
};

use crate::config::{GameConfig, SharedConfig, VoxelType};

// Внутренние константы шума/вариативности цвета — не геймплейные,
// оставляем «зашитыми» (иначе пришлось бы плодить их в конфиге).
const COLOR_VARIATION_MIN: f32 = 0.85;
const COLOR_VARIATION_RANGE: f32 = 0.30;
const COLOR_HASH_MOD: u32 = 100;
const HOLE_HASH_SPACE: u64 = 10_000;
const TERRAIN_MARGIN: i32 = 4;
const TERRAIN_NOISE_SCALE: f32 = 0.0042;
const TERRAIN_DETAIL_SCALE: f32 = 0.024;
const BIOME_SPAWN_RADIUS: f32 = 240.0;

const NEIGHBOR_OFFSETS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

pub type ChunkKey = (i32, i32, i32);
pub type EditMap = HashMap<ChunkKey, HashMap<IVec3, VoxelType>>;

#[derive(Resource, Default)]
pub struct VoxelWorld {
    chunks: HashMap<ChunkKey, Box<Chunk>>,
    chunk_entities: HashMap<ChunkKey, Entity>,
    chunk_meshes: HashMap<ChunkKey, Handle<Mesh>>,
    tree_entities: HashMap<(i32, i32), Entity>,
    tree_bases: HashMap<(i32, i32), IVec3>,
    dirty_chunks: HashSet<ChunkKey>,
    chopped_trees: Arc<HashSet<(i32, i32)>>,
    edits: Arc<EditMap>,
    material: Option<Handle<StandardMaterial>>,
}

#[derive(Resource, Default)]
struct ChunkStreaming {
    last_view: Option<ViewKey>,
    pending: VecDeque<ChunkKey>,
    in_flight: HashMap<ChunkKey, u64>,
    next_job_id: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ViewKey {
    center_x: i32,
    center_y: i32,
    center_z: i32,
    bottom_y: i32,
    top_y: i32,
}

#[derive(Component)]
pub struct ChunkMarker;

#[derive(Component)]
struct ChunkJob(Task<ChunkJobResult>);

struct ChunkJobResult {
    key: ChunkKey,
    job_id: u64,
    chunk: Box<Chunk>,
    mesh: Option<Mesh>,
}

#[derive(Component, Clone, Copy)]
pub struct TreeMarker {
    pub cell: (i32, i32),
    pub base: IVec3,
}

#[derive(Clone, Copy)]
struct TreeParams {
    trunk_height: i32,
    trunk_thickness: i32,
    crown_radius_x: i32,
    crown_radius_y: i32,
    crown_radius_z: i32,
    crown_offset_x: i32,
    crown_offset_z: i32,
    hole_chance: f32,
    leaf: Option<VoxelType>,
    seed: u64,
}

#[derive(Clone, Copy)]
struct TreeData {
    cell: (i32, i32),
    base: IVec3,
    params: TreeParams,
}

pub struct Chunk {
    key: ChunkKey,
    chunk_size: usize,
    voxels: Vec<VoxelType>,
    trees: Vec<TreeData>,
    non_air: usize,
}

impl Chunk {
    fn new(key: ChunkKey, chunk_size: usize) -> Self {
        let voxel_count = chunk_size * chunk_size * chunk_size;
        Self {
            key,
            chunk_size,
            voxels: vec![VoxelType::Air; voxel_count],
            trees: Vec::new(),
            non_air: 0,
        }
    }

    fn is_empty(&self) -> bool {
        self.non_air == 0
    }

    fn index(&self, x: i32, y: i32, z: i32) -> usize {
        x as usize + y as usize * self.chunk_size + z as usize * self.chunk_size * self.chunk_size
    }

    fn get_local(&self, x: i32, y: i32, z: i32) -> VoxelType {
        self.voxels[self.index(x, y, z)]
    }

    fn set_local(&mut self, x: i32, y: i32, z: i32, voxel: VoxelType) {
        let cs = self.chunk_size as i32;
        if x < 0 || y < 0 || z < 0 || x >= cs || y >= cs || z >= cs {
            return;
        }

        let index = self.index(x, y, z);
        let old = self.voxels[index];
        if old == voxel {
            return;
        }

        if old == VoxelType::Air && voxel != VoxelType::Air {
            self.non_air += 1;
        } else if old != VoxelType::Air && voxel == VoxelType::Air {
            self.non_air -= 1;
        }

        self.voxels[index] = voxel;
    }
}

pub fn chunk_of_voxel(v: IVec3, chunk_size: i32) -> ChunkKey {
    (
        v.x.div_euclid(chunk_size),
        v.y.div_euclid(chunk_size),
        v.z.div_euclid(chunk_size),
    )
}

pub fn local_coords(key: ChunkKey, v: IVec3, chunk_size: i32) -> Option<(i32, i32, i32)> {
    let x = v.x - key.0 * chunk_size;
    let y = v.y - key.1 * chunk_size;
    let z = v.z - key.2 * chunk_size;

    if x < 0 || y < 0 || z < 0 || x >= chunk_size || y >= chunk_size || z >= chunk_size {
        None
    } else {
        Some((x, y, z))
    }
}

fn voxel_center(v: IVec3, voxel_size: f32) -> Vec3 {
    v.as_vec3() * voxel_size
}

fn world_to_chunk_coord(world: f32, chunk_world_size: f32) -> i32 {
    (world / chunk_world_size).floor() as i32
}

fn chunk_min(key: ChunkKey, chunk_size: i32) -> IVec3 {
    IVec3::new(key.0 * chunk_size, key.1 * chunk_size, key.2 * chunk_size)
}

fn chunk_origin(key: ChunkKey, chunk_size: i32, voxel_size: f32) -> Vec3 {
    chunk_min(key, chunk_size).as_vec3() * voxel_size
}

fn terrain_min_y(cfg: &GameConfig) -> i32 {
    cfg.world.terrain_height
        - cfg.world.terrain_variation
        - cfg.world.terrain_detail.ceil() as i32
        - TERRAIN_MARGIN
}

fn terrain_max_y(cfg: &GameConfig) -> i32 {
    cfg.world.terrain_height
        + cfg.world.terrain_variation
        + cfg.world.terrain_detail.ceil() as i32
        + TERRAIN_MARGIN
}

fn surface_chunk_y(cfg: &GameConfig) -> i32 {
    terrain_min_y(cfg).div_euclid(cfg.world.chunk_size as i32)
}

fn tree_base_y(cfg: &GameConfig, x: i32, z: i32) -> i32 {
    terrain_height_at(cfg, x, z) + 1
}

fn tree_max_top_y(cfg: &GameConfig) -> i32 {
    terrain_max_y(cfg) + cfg.trees.trunk_height[1] + cfg.trees.crown_radius_y[1] + 2
}

fn tree_top_chunk_y(cfg: &GameConfig) -> i32 {
    tree_max_top_y(cfg).div_euclid(cfg.world.chunk_size as i32)
}

fn tree_max_horizontal_extent(cfg: &GameConfig) -> i32 {
    let t = &cfg.trees;
    let max_radius = t.crown_radius_x[1].max(t.crown_radius_z[1]);
    let max_offset = (-t.crown_offset_x[0])
        .max(t.crown_offset_x[1])
        .max(-t.crown_offset_z[0])
        .max(t.crown_offset_z[1]);

    max_radius + max_offset + t.trunk_thickness[1]
}

fn tree_cell_seed(world_seed: u32, x: i32, z: i32) -> u64 {
    let mut seed = world_seed as u64;
    seed ^= (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    seed ^= (z as i64 as u64).wrapping_mul(0x1656_67B1_9E37_79F9);
    seed
}

fn voxel_hash(seed: u64, x: i32, y: i32, z: i32) -> u64 {
    let mut h = seed;
    h ^= (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= (y as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= (z as i64 as u64).wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    h
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Biome {
    DarkForest,
    BloodFen,
    AshenWaste,
}

impl Biome {
    fn surface(self) -> VoxelType {
        match self {
            Biome::DarkForest => VoxelType::Grass,
            Biome::BloodFen => VoxelType::BloodMoss,
            Biome::AshenWaste => VoxelType::Ash,
        }
    }

    fn leaves(self) -> Option<VoxelType> {
        match self {
            Biome::DarkForest => Some(VoxelType::Leaves),
            Biome::BloodFen => Some(VoxelType::BloodLeaves),
            // The ashen waste is full of blackened, leafless trunks.
            Biome::AshenWaste => None,
        }
    }
}

fn smooth01(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    value * value * (3.0 - 2.0 * value)
}

fn noise_unit(seed: u64, x: i32, z: i32) -> f32 {
    (voxel_hash(seed, x, 0, z) & 0xFF_FFFF) as f32 / 0xFF_FFFF as f32
}

/// Smooth value noise in `-1..=1`. The low cost makes it suitable for
/// per-column terrain sampling while still being deterministic per seed.
fn value_noise(seed: u64, x: f32, z: f32) -> f32 {
    let x0 = x.floor() as i32;
    let z0 = z.floor() as i32;
    let tx = smooth01(x - x0 as f32);
    let tz = smooth01(z - z0 as f32);

    let a = noise_unit(seed, x0, z0);
    let b = noise_unit(seed, x0 + 1, z0);
    let c = noise_unit(seed, x0, z0 + 1);
    let d = noise_unit(seed, x0 + 1, z0 + 1);
    let top = a + (b - a) * tx;
    let bottom = c + (d - c) * tx;
    (top + (bottom - top) * tz) * 2.0 - 1.0
}

fn fbm_noise(seed: u64, x: f32, z: f32) -> f32 {
    value_noise(seed, x, z) * 0.68
        + value_noise(seed ^ 0xA53C_9E71, x * 2.07 + 13.7, z * 2.07 - 8.3) * 0.32
}

fn biome_at(cfg: &GameConfig, x: i32, z: i32) -> Biome {
    if !cfg.biomes.enabled {
        return Biome::DarkForest;
    }

    let scale = cfg.biomes.scale as f32;
    let mut sample = smooth01(
        (fbm_noise(
            cfg.world.seed as u64 ^ 0xB10E_51A7,
            x as f32 * scale,
            z as f32 * scale,
        ) + 1.0)
            * 0.5,
    ) * 2.0
        - 1.0;

    // Keep the opening area in the dark forest, then let the other biomes take
    // over as the player travels. The bias fades over a long distance so the
    // transition does not look like a hard ring.
    let spawn_x = cfg.player.spawn_x / cfg.world.voxel_size;
    let spawn_z = cfg.player.spawn_z / cfg.world.voxel_size;
    let distance = ((x as f32 - spawn_x).powi(2) + (z as f32 - spawn_z).powi(2)).sqrt();
    let spawn_bias = 1.0 - smooth01((distance - 60.0) / (BIOME_SPAWN_RADIUS - 60.0));
    // Blend the sample toward a deep forest value near spawn instead of
    // merely nudging it, so the opening area is dark forest for any seed.
    sample = sample * (1.0 - spawn_bias) - 0.35 * spawn_bias;

    if sample <= cfg.biomes.forest_threshold {
        Biome::DarkForest
    } else if sample <= cfg.biomes.fen_threshold {
        Biome::BloodFen
    } else {
        Biome::AshenWaste
    }
}

fn terrain_height_at(cfg: &GameConfig, x: i32, z: i32) -> i32 {
    let biome = biome_at(cfg, x, z);
    let scale = TERRAIN_NOISE_SCALE;
    let broad = fbm_noise(
        cfg.world.seed as u64 ^ 0x7E44_1F39,
        x as f32 * scale,
        z as f32 * scale,
    );
    let detail = value_noise(
        cfg.world.seed as u64 ^ 0x2C1B_8D53,
        x as f32 * TERRAIN_DETAIL_SCALE,
        z as f32 * TERRAIN_DETAIL_SCALE,
    );
    let biome_amplitude = match biome {
        Biome::DarkForest => 0.85,
        Biome::BloodFen => 0.45,
        Biome::AshenWaste => 1.30,
    };

    let base = cfg.world.terrain_height as f32;
    let height = base
        + broad * cfg.world.terrain_variation as f32 * biome_amplitude
        + detail * cfg.world.terrain_detail;
    height
        .round()
        .clamp(terrain_min_y(cfg) as f32, terrain_max_y(cfg) as f32) as i32
}

struct HashRng {
    state: u64,
}

impl HashRng {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / ((1u64 << 24) as f32)
    }

    fn range_i32(&mut self, min: i32, max: i32) -> i32 {
        let span = (max - min + 1) as u64;
        min + (self.next_u64() % span) as i32
    }
}

impl TreeData {
    fn crown_center(&self) -> Vec3 {
        let p = &self.params;
        Vec3::new(
            self.base.x as f32 + (p.trunk_thickness as f32 - 1.0) * 0.5 + p.crown_offset_x as f32,
            (self.base.y + p.trunk_height) as f32,
            self.base.z as f32 + (p.trunk_thickness as f32 - 1.0) * 0.5 + p.crown_offset_z as f32,
        )
    }

    fn bounds(&self) -> (IVec3, IVec3) {
        let p = &self.params;
        let center = self.crown_center();

        let min_x = self
            .base
            .x
            .min((center.x - p.crown_radius_x as f32).floor() as i32);
        let max_x = (self.base.x + p.trunk_thickness - 1)
            .max((center.x + p.crown_radius_x as f32).ceil() as i32);
        let min_y = self.base.y;
        let max_y = (center.y + p.crown_radius_y as f32).ceil() as i32;
        let min_z = self
            .base
            .z
            .min((center.z - p.crown_radius_z as f32).floor() as i32);
        let max_z = (self.base.z + p.trunk_thickness - 1)
            .max((center.z + p.crown_radius_z as f32).ceil() as i32);

        (
            IVec3::new(min_x, min_y, min_z),
            IVec3::new(max_x, max_y, max_z),
        )
    }

    fn voxel_at(&self, x: i32, y: i32, z: i32) -> Option<VoxelType> {
        let p = &self.params;

        if x >= self.base.x
            && x < self.base.x + p.trunk_thickness
            && z >= self.base.z
            && z < self.base.z + p.trunk_thickness
            && y >= self.base.y
            && y < self.base.y + p.trunk_height
        {
            return Some(VoxelType::Wood);
        }

        let Some(leaf) = p.leaf else {
            return None;
        };

        if p.crown_radius_x <= 0 || p.crown_radius_y <= 0 || p.crown_radius_z <= 0 {
            return None;
        }

        let center = self.crown_center();
        let dx = (x as f32 - center.x) / p.crown_radius_x as f32;
        let dy = (y as f32 - center.y) / p.crown_radius_y as f32;
        let dz = (z as f32 - center.z) / p.crown_radius_z as f32;

        if dx * dx + dy * dy + dz * dz > 1.0 {
            return None;
        }

        let hole_limit = (p.hole_chance * HOLE_HASH_SPACE as f32) as u64;
        if voxel_hash(p.seed, x, y, z) % HOLE_HASH_SPACE < hole_limit {
            return None;
        }

        Some(leaf)
    }
}

fn tree_for_cell(cfg: &GameConfig, cell_x: i32, cell_z: i32) -> Option<TreeData> {
    let seed = tree_cell_seed(cfg.world.seed, cell_x, cell_z);
    let mut rng = HashRng::new(seed);
    let t = &cfg.trees;
    let spawn_roll = rng.next_f32();

    let half = t.grid / 2;
    let base_x = cell_x * t.grid + half + rng.range_i32(-t.cell_jitter, t.cell_jitter);
    let base_z = cell_z * t.grid + half + rng.range_i32(-t.cell_jitter, t.cell_jitter);

    let world_x = base_x as f32 * cfg.world.voxel_size;
    let world_z = base_z as f32 * cfg.world.voxel_size;
    let dx = world_x - cfg.player.spawn_x;
    let dz = world_z - cfg.player.spawn_z;
    let r = cfg.player.spawn_clear_radius;
    if dx * dx + dz * dz < r * r {
        return None;
    }

    let biome = biome_at(cfg, base_x, base_z);
    let factor = match biome {
        Biome::DarkForest => cfg.biomes.forest_tree_factor,
        Biome::BloodFen => cfg.biomes.fen_tree_factor,
        Biome::AshenWaste => cfg.biomes.ash_tree_factor,
    };
    let spawn_chance = (t.spawn_chance * factor).clamp(0.0, 1.0);
    if spawn_roll >= spawn_chance {
        return None;
    }

    let trunk_height = rng.range_i32(t.trunk_height[0], t.trunk_height[1]);
    let trunk_thickness = rng.range_i32(t.trunk_thickness[0], t.trunk_thickness[1]);
    let crown_radius_x = rng.range_i32(t.crown_radius_x[0], t.crown_radius_x[1]);
    let crown_radius_y = rng.range_i32(t.crown_radius_y[0], t.crown_radius_y[1]);
    let crown_radius_z = rng.range_i32(t.crown_radius_z[0], t.crown_radius_z[1]);
    let crown_offset_x = rng.range_i32(t.crown_offset_x[0], t.crown_offset_x[1]);
    let crown_offset_z = rng.range_i32(t.crown_offset_z[0], t.crown_offset_z[1]);
    let hole_chance = t.hole_chance[0] + rng.next_f32() * (t.hole_chance[1] - t.hole_chance[0]);

    Some(TreeData {
        cell: (cell_x, cell_z),
        base: IVec3::new(base_x, tree_base_y(cfg, base_x, base_z), base_z),
        params: TreeParams {
            trunk_height,
            trunk_thickness,
            crown_radius_x,
            crown_radius_y,
            crown_radius_z,
            crown_offset_x,
            crown_offset_z,
            hole_chance,
            leaf: biome.leaves(),
            seed,
        },
    })
}

fn terrain_voxel(x: i32, y: i32, z: i32, cfg: &GameConfig, perlin: &Perlin) -> VoxelType {
    let w = &cfg.world;
    let biome = biome_at(cfg, x, z);
    let grass_top = terrain_height_at(cfg, x, z);
    let grass_bottom = grass_top - w.grass_depth;
    let dirt_bottom = grass_bottom - w.dirt_depth;

    let base_type = if y > grass_top {
        VoxelType::Air
    } else if y > grass_bottom {
        biome.surface()
    } else if y > dirt_bottom {
        VoxelType::Dirt
    } else {
        VoxelType::Stone
    };

    if base_type != VoxelType::Air && y <= grass_bottom {
        let scale = w.voxel_size as f64 * w.cave_scale;
        let density = perlin.get([x as f64 * scale, y as f64 * scale, z as f64 * scale]);
        if density > w.cave_threshold {
            return VoxelType::Air;
        }
    }

    base_type
}

// ============================================================
// Генерация чанка + меша
// ============================================================

fn padded_index(chunk_size: usize, x: i32, y: i32, z: i32) -> usize {
    let pad = chunk_size + 2;
    (x + 1) as usize + (y + 1) as usize * pad + (z + 1) as usize * pad * pad
}

fn generate_chunk_with_mesh(
    key: ChunkKey,
    cfg: &GameConfig,
    chopped: &HashSet<(i32, i32)>,
    edits: &EditMap,
) -> (Chunk, Option<Mesh>) {
    let chunk_size = cfg.world.chunk_size;
    let cs_i32 = chunk_size as i32;
    let pad = chunk_size + 2;
    let pad_voxels = pad * pad * pad;

    let mut chunk = Chunk::new(key, chunk_size);

    if key.1 > tree_top_chunk_y(cfg) && edits.is_empty() {
        return (chunk, None);
    }

    let mut padded = vec![VoxelType::Air; pad_voxels];
    let perlin = Perlin::new(cfg.world.seed);
    let min = chunk_min(key, cs_i32);

    for z in -1..=cs_i32 {
        for y in -1..=cs_i32 {
            for x in -1..=cs_i32 {
                let wx = min.x + x;
                let wy = min.y + y;
                let wz = min.z + z;
                let voxel = terrain_voxel(wx, wy, wz, cfg, &perlin);
                padded[padded_index(chunk_size, x, y, z)] = voxel;
                if x >= 0 && y >= 0 && z >= 0 {
                    chunk.set_local(x, y, z, voxel);
                }
            }
        }
    }

    add_trees_to_padded(cfg, key, &mut chunk, &mut padded, chopped);
    apply_edits_to_padded(chunk_size, key, &mut chunk, &mut padded, edits);

    let mesh = if chunk.is_empty() {
        None
    } else {
        mesh_from_padded(key, chunk_size, &padded, cfg)
    };

    (chunk, mesh)
}

fn add_trees_to_padded(
    cfg: &GameConfig,
    key: ChunkKey,
    chunk: &mut Chunk,
    padded: &mut [VoxelType],
    chopped: &HashSet<(i32, i32)>,
) {
    let chunk_size = cfg.world.chunk_size;
    let cs_i32 = chunk_size as i32;
    let min = chunk_min(key, cs_i32);
    let padded_min = min - IVec3::ONE;
    let padded_max = min + IVec3::splat(cs_i32);
    let chunk_max = min + IVec3::splat(cs_i32 - 1);

    if padded_max.y < terrain_min_y(cfg) || padded_min.y > tree_max_top_y(cfg) {
        return;
    }

    let extent = tree_max_horizontal_extent(cfg);
    let grid = cfg.trees.grid;
    let min_cell_x = (padded_min.x - extent).div_euclid(grid);
    let max_cell_x = (padded_max.x + extent).div_euclid(grid);
    let min_cell_z = (padded_min.z - extent).div_euclid(grid);
    let max_cell_z = (padded_max.z + extent).div_euclid(grid);

    for cell_z in min_cell_z..=max_cell_z {
        for cell_x in min_cell_x..=max_cell_x {
            if chopped.contains(&(cell_x, cell_z)) {
                continue;
            }

            let Some(tree) = tree_for_cell(cfg, cell_x, cell_z) else {
                continue;
            };

            let (tree_min, tree_max) = tree.bounds();
            if tree_max.x < padded_min.x
                || tree_min.x > padded_max.x
                || tree_max.y < padded_min.y
                || tree_min.y > padded_max.y
                || tree_max.z < padded_min.z
                || tree_min.z > padded_max.z
            {
                continue;
            }

            let start = IVec3::new(
                tree_min.x.max(padded_min.x),
                tree_min.y.max(padded_min.y),
                tree_min.z.max(padded_min.z),
            );
            let end = IVec3::new(
                tree_max.x.min(padded_max.x),
                tree_max.y.min(padded_max.y),
                tree_max.z.min(padded_max.z),
            );

            for y in start.y..=end.y {
                for x in start.x..=end.x {
                    for z in start.z..=end.z {
                        let lx = x - min.x;
                        let ly = y - min.y;
                        let lz = z - min.z;
                        let p = padded_index(chunk_size, lx, ly, lz);
                        if padded[p] != VoxelType::Air {
                            continue;
                        }
                        if let Some(voxel) = tree.voxel_at(x, y, z) {
                            padded[p] = voxel;
                            if lx >= 0 && ly >= 0 && lz >= 0 {
                                chunk.set_local(lx, ly, lz, voxel);
                            }
                        }
                    }
                }
            }

            if tree_max.x >= min.x
                && tree_min.x <= chunk_max.x
                && tree_max.y >= min.y
                && tree_min.y <= chunk_max.y
                && tree_max.z >= min.z
                && tree_min.z <= chunk_max.z
            {
                chunk.trees.push(tree);
            }
        }
    }
}

fn apply_edits_to_padded(
    chunk_size: usize,
    key: ChunkKey,
    chunk: &mut Chunk,
    padded: &mut [VoxelType],
    edits: &EditMap,
) {
    let cs_i32 = chunk_size as i32;
    let min = chunk_min(key, cs_i32);
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let neighbor_key = (key.0 + dx, key.1 + dy, key.2 + dz);
                let Some(map) = edits.get(&neighbor_key) else {
                    continue;
                };

                for (&v, &voxel) in map {
                    let lx = v.x - min.x;
                    let ly = v.y - min.y;
                    let lz = v.z - min.z;
                    if lx < -1 || ly < -1 || lz < -1 || lx > cs_i32 || ly > cs_i32 || lz > cs_i32 {
                        continue;
                    }

                    padded[padded_index(chunk_size, lx, ly, lz)] = voxel;
                    if lx >= 0 && ly >= 0 && lz >= 0 {
                        chunk.set_local(lx, ly, lz, voxel);
                    }
                }
            }
        }
    }
}

fn voxel_linear_rgb(cfg: &GameConfig, voxel: VoxelType) -> [f32; 3] {
    let srgb = cfg.voxel(voxel).map(|v| v.color).unwrap_or([1.0, 1.0, 1.0]);
    let c = Color::srgb(srgb[0], srgb[1], srgb[2]).to_linear();
    [c.red, c.green, c.blue]
}

fn mesh_from_padded(
    key: ChunkKey,
    chunk_size: usize,
    padded: &[VoxelType],
    cfg: &GameConfig,
) -> Option<Mesh> {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    let voxel_size = cfg.world.voxel_size;
    let origin = chunk_origin(key, chunk_size as i32, voxel_size);
    let world_seed = cfg.world.seed as u64;

    for axis in 0..3usize {
        for direction in [-1i32, 1i32] {
            let normal = match axis {
                0 => [direction as f32, 0.0, 0.0],
                1 => [0.0, direction as f32, 0.0],
                2 => [0.0, 0.0, direction as f32],
                _ => unreachable!(),
            };

            let shade = match (axis, direction) {
                (0, 1) => 0.9,
                (0, -1) => 0.7,
                (1, 1) => 1.0,
                (1, -1) => 0.5,
                (2, 1) => 0.8,
                (2, -1) => 0.6,
                _ => unreachable!(),
            };

            let flip_winding = matches!((axis, direction), (0, -1) | (1, 1) | (2, -1));

            for w in 0..chunk_size {
                let mut mask = vec![VoxelType::Air; chunk_size * chunk_size];

                for v in 0..chunk_size {
                    for u in 0..chunk_size {
                        let (x, y, z) = match axis {
                            0 => (w as i32, u as i32, v as i32),
                            1 => (u as i32, w as i32, v as i32),
                            2 => (u as i32, v as i32, w as i32),
                            _ => unreachable!(),
                        };

                        let voxel = padded[padded_index(chunk_size, x, y, z)];
                        if voxel == VoxelType::Air {
                            continue;
                        }

                        let (nx, ny, nz) = match axis {
                            0 => (x + direction, y, z),
                            1 => (x, y + direction, z),
                            2 => (x, y, z + direction),
                            _ => unreachable!(),
                        };

                        if padded[padded_index(chunk_size, nx, ny, nz)] == VoxelType::Air {
                            mask[u + v * chunk_size] = voxel;
                        }
                    }
                }

                for v in 0..chunk_size {
                    for u in 0..chunk_size {
                        let voxel = mask[u + v * chunk_size];
                        if voxel == VoxelType::Air {
                            continue;
                        }

                        let mut width = 1;
                        while u + width < chunk_size && mask[u + width + v * chunk_size] == voxel {
                            width += 1;
                        }

                        let mut height = 1;
                        'height: while v + height < chunk_size {
                            for du in 0..width {
                                if mask[u + du + (v + height) * chunk_size] != voxel {
                                    break 'height;
                                }
                            }
                            height += 1;
                        }

                        let face_w = w as f32 + if direction > 0 { 1.0 } else { 0.0 };
                        let u0 = u as f32;
                        let v0 = v as f32;
                        let u1 = u0 + width as f32;
                        let v1 = v0 + height as f32;

                        let corners = match axis {
                            0 => [
                                [face_w, u0, v0],
                                [face_w, u1, v0],
                                [face_w, u1, v1],
                                [face_w, u0, v1],
                            ],
                            1 => [
                                [u0, face_w, v0],
                                [u1, face_w, v0],
                                [u1, face_w, v1],
                                [u0, face_w, v1],
                            ],
                            2 => [
                                [u0, v0, face_w],
                                [u1, v0, face_w],
                                [u1, v1, face_w],
                                [u0, v1, face_w],
                            ],
                            _ => unreachable!(),
                        };

                        let center_local = Vec3::new(
                            (corners[0][0] + corners[2][0]) * 0.5,
                            (corners[0][1] + corners[2][1]) * 0.5,
                            (corners[0][2] + corners[2][2]) * 0.5,
                        );
                        let world_center = origin + center_local * voxel_size;
                        let hx = (world_center.x / voxel_size).floor() as i32;
                        let hy = (world_center.y / voxel_size).floor() as i32;
                        let hz = (world_center.z / voxel_size).floor() as i32;
                        let hash = voxel_hash(world_seed, hx, hy, hz);
                        let variation = COLOR_VARIATION_MIN
                            + (hash % COLOR_HASH_MOD as u64) as f32 / COLOR_HASH_MOD as f32
                                * COLOR_VARIATION_RANGE;

                        let base = voxel_linear_rgb(cfg, voxel);
                        let color = [
                            base[0] * shade * variation,
                            base[1] * shade * variation,
                            base[2] * shade * variation,
                            1.0,
                        ];

                        let base_index = positions.len() as u32;
                        for corner in corners {
                            positions.push([
                                corner[0] * voxel_size,
                                corner[1] * voxel_size,
                                corner[2] * voxel_size,
                            ]);
                            normals.push(normal);
                            colors.push(color);
                        }

                        uvs.push([0.0, 0.0]);
                        uvs.push([1.0, 0.0]);
                        uvs.push([1.0, 1.0]);
                        uvs.push([0.0, 1.0]);

                        if flip_winding {
                            indices.extend_from_slice(&[
                                base_index,
                                base_index + 2,
                                base_index + 1,
                                base_index,
                                base_index + 3,
                                base_index + 2,
                            ]);
                        } else {
                            indices.extend_from_slice(&[
                                base_index,
                                base_index + 1,
                                base_index + 2,
                                base_index,
                                base_index + 2,
                                base_index + 3,
                            ]);
                        }

                        for dv in 0..height {
                            for du in 0..width {
                                mask[u + du + (v + dv) * chunk_size] = VoxelType::Air;
                            }
                        }
                    }
                }
            }
        }
    }

    if positions.is_empty() {
        return None;
    }

    let mut mesh = Mesh::new(
        bevy::render::mesh::PrimitiveTopology::TriangleList,
        default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    Some(mesh)
}

// ============================================================
// Стриминг
// ============================================================

fn neighbors(key: ChunkKey) -> impl Iterator<Item = ChunkKey> {
    NEIGHBOR_OFFSETS
        .into_iter()
        .map(move |(x, y, z)| (key.0 + x, key.1 + y, key.2 + z))
}

fn mark_dirty(world: &mut VoxelWorld, key: ChunkKey) {
    world.dirty_chunks.insert(key);
    for neighbor in neighbors(key) {
        if world.chunks.contains_key(&neighbor) {
            world.dirty_chunks.insert(neighbor);
        }
    }
}

fn compute_view(pos: Vec3, cfg: &GameConfig) -> ViewKey {
    let chunk_world_size = cfg.world.chunk_size as f32 * cfg.world.voxel_size;
    let center_x = world_to_chunk_coord(pos.x, chunk_world_size);
    let center_y = world_to_chunk_coord(pos.y, chunk_world_size);
    let center_z = world_to_chunk_coord(pos.z, chunk_world_size);

    let mut bottom_y = center_y - cfg.streaming.vertical_load_radius;
    let mut top_y = center_y + cfg.streaming.vertical_load_radius;

    let surface = surface_chunk_y(cfg);
    if bottom_y <= surface && top_y >= surface {
        bottom_y = bottom_y.min(surface - 1);
        top_y = top_y.max(tree_top_chunk_y(cfg));
    }

    ViewKey {
        center_x,
        center_y,
        center_z,
        bottom_y,
        top_y,
    }
}

fn key_in_load_bounds(key: ChunkKey, view: &ViewKey, cfg: &GameConfig) -> bool {
    let r = cfg.streaming.load_radius;
    let dx = key.0 - view.center_x;
    let dz = key.2 - view.center_z;
    dx * dx + dz * dz <= r * r && key.1 >= view.bottom_y && key.1 <= view.top_y
}

fn key_in_unload_bounds(key: ChunkKey, view: &ViewKey, cfg: &GameConfig) -> bool {
    let r = cfg.streaming.unload_radius;
    let dx = key.0 - view.center_x;
    let dz = key.2 - view.center_z;
    dx * dx + dz * dz <= r * r && key.1 >= view.bottom_y - 1 && key.1 <= view.top_y + 1
}

fn setup_voxel_world(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    let material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.9,
        ..default()
    });

    let mut world = VoxelWorld::default();
    world.material = Some(material);
    commands.insert_resource(world);
}

fn stream_chunks(
    mut commands: Commands,
    mut world: ResMut<VoxelWorld>,
    mut streaming: ResMut<ChunkStreaming>,
    shared_cfg: Res<SharedConfig>,
    camera_query: Query<&GlobalTransform, With<Camera3d>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let cfg = &shared_cfg.0;
    let Ok(camera) = camera_query.single() else {
        return;
    };
    let view = compute_view(camera.translation(), cfg);

    if streaming.last_view != Some(view) {
        streaming.last_view = Some(view);
        unload_far_chunks(
            &mut world,
            &mut streaming,
            &view,
            cfg,
            &mut commands,
            &mut meshes,
        );
        rebuild_pending(&world, &mut streaming, view, cfg);
    }

    // Перестройка грязных чанков
    let mut mesh_budget = cfg.streaming.meshes_per_frame;
    let mut dirty: Vec<ChunkKey> = world.dirty_chunks.iter().copied().collect();
    dirty.sort_by_key(|key| {
        let dx = key.0 - view.center_x;
        let dy = key.1 - view.center_y;
        let dz = key.2 - view.center_z;
        dx * dx + dy * dy + dz * dz
    });

    for key in dirty {
        if mesh_budget == 0 || streaming.in_flight.len() >= cfg.streaming.max_concurrent_jobs {
            break;
        }
        if streaming.in_flight.contains_key(&key) {
            continue;
        }
        if !world.chunks.contains_key(&key) {
            world.dirty_chunks.remove(&key);
            continue;
        }
        world.dirty_chunks.remove(&key);
        schedule_job(
            &mut commands,
            &world,
            &mut streaming,
            shared_cfg.0.clone(),
            key,
        );
        mesh_budget -= 1;
    }

    // Загрузка новых чанков
    let mut gen_budget = cfg.streaming.generations_per_frame;
    while gen_budget > 0 && streaming.in_flight.len() < cfg.streaming.max_concurrent_jobs {
        let Some(key) = streaming.pending.pop_front() else {
            break;
        };

        if world.chunks.contains_key(&key) || streaming.in_flight.contains_key(&key) {
            continue;
        }
        if !key_in_load_bounds(key, &view, cfg) {
            continue;
        }

        schedule_job(
            &mut commands,
            &world,
            &mut streaming,
            shared_cfg.0.clone(),
            key,
        );
        gen_budget -= 1;
    }
}

fn schedule_job(
    commands: &mut Commands,
    world: &VoxelWorld,
    streaming: &mut ChunkStreaming,
    cfg: Arc<GameConfig>,
    key: ChunkKey,
) {
    let job_id = streaming.next_job_id;
    streaming.next_job_id = streaming.next_job_id.wrapping_add(1);
    streaming.in_flight.insert(key, job_id);

    let chopped = world.chopped_trees.clone();
    let edits = world.edits.clone();

    let task = AsyncComputeTaskPool::get().spawn(async move {
        let (chunk, mesh) = generate_chunk_with_mesh(key, &cfg, &chopped, &edits);
        ChunkJobResult {
            key,
            job_id,
            chunk: Box::new(chunk),
            mesh,
        }
    });

    commands.spawn(ChunkJob(task));
}

fn rebuild_pending(
    world: &VoxelWorld,
    streaming: &mut ChunkStreaming,
    view: ViewKey,
    cfg: &GameConfig,
) {
    streaming.pending.clear();

    let radius = cfg.streaming.load_radius;
    let radius_sq = radius * radius;
    let mut keys = Vec::new();

    for dz in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dz * dz > radius_sq {
                continue;
            }

            let chunk_x = view.center_x + dx;
            let chunk_z = view.center_z + dz;

            for chunk_y in view.bottom_y..=view.top_y {
                let key = (chunk_x, chunk_y, chunk_z);
                if !world.chunks.contains_key(&key) && !streaming.in_flight.contains_key(&key) {
                    keys.push(key);
                }
            }
        }
    }

    keys.sort_by_key(|key| {
        let dx = key.0 - view.center_x;
        let dy = key.1 - view.center_y;
        let dz = key.2 - view.center_z;
        dx * dx + dy * dy + dz * dz
    });

    streaming.pending = keys.into();
}

fn unload_far_chunks(
    world: &mut VoxelWorld,
    streaming: &mut ChunkStreaming,
    view: &ViewKey,
    cfg: &GameConfig,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
) {
    let mut to_unload = Vec::new();
    for &key in world.chunks.keys() {
        if !key_in_unload_bounds(key, view, cfg) {
            to_unload.push(key);
        }
    }

    for key in to_unload {
        unload_chunk(world, key, commands, meshes);
    }

    let mut trees_to_remove = Vec::new();
    for (&cell, &base) in &world.tree_bases {
        let key = chunk_of_voxel(base, cfg.world.chunk_size as i32);
        if !key_in_unload_bounds(key, view, cfg) {
            trees_to_remove.push(cell);
        }
    }
    for cell in trees_to_remove {
        if let Some(entity) = world.tree_entities.remove(&cell) {
            commands.entity(entity).despawn();
        }
        world.tree_bases.remove(&cell);
    }

    streaming
        .pending
        .retain(|key| key_in_unload_bounds(*key, view, cfg));
}

fn unload_chunk(
    world: &mut VoxelWorld,
    key: ChunkKey,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
) {
    if let Some(entity) = world.chunk_entities.remove(&key) {
        commands.entity(entity).despawn();
    }
    if let Some(handle) = world.chunk_meshes.remove(&key) {
        meshes.remove(&handle);
    }
    world.dirty_chunks.remove(&key);
    world.chunks.remove(&key);
}

fn poll_chunk_jobs(
    mut commands: Commands,
    mut world: ResMut<VoxelWorld>,
    mut streaming: ResMut<ChunkStreaming>,
    shared_cfg: Res<SharedConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut jobs: Query<(Entity, &mut ChunkJob)>,
    mut chunk_query: Query<&mut Mesh3d, With<ChunkMarker>>,
) {
    let cfg = &shared_cfg.0;

    for (entity, mut job) in &mut jobs {
        let Some(result) = block_on(poll_once(&mut job.0)) else {
            continue;
        };
        commands.entity(entity).despawn();

        let key = result.key;
        if streaming.in_flight.get(&key) != Some(&result.job_id) {
            continue;
        }
        streaming.in_flight.remove(&key);

        if let Some(view) = streaming.last_view {
            if !key_in_unload_bounds(key, &view, cfg) {
                continue;
            }
        }

        let trees = result.chunk.trees.clone();
        let mesh = result.mesh;
        world.chunks.insert(key, result.chunk);

        if let Some(mesh) = mesh {
            spawn_or_update_chunk_mesh(
                &mut commands,
                &mut world,
                &mut meshes,
                &mut chunk_query,
                cfg,
                key,
                mesh,
            );
        } else {
            despawn_chunk_mesh(&mut world, key, &mut commands, &mut meshes);
        }

        spawn_tree_markers(&mut commands, &mut world, cfg, &trees);
    }
}

fn spawn_or_update_chunk_mesh(
    commands: &mut Commands,
    world: &mut VoxelWorld,
    meshes: &mut Assets<Mesh>,
    chunk_query: &mut Query<&mut Mesh3d, With<ChunkMarker>>,
    cfg: &GameConfig,
    key: ChunkKey,
    mesh: Mesh,
) {
    let Some(material) = world.material.clone() else {
        return;
    };
    let handle = meshes.add(mesh);

    if let Some(&entity) = world.chunk_entities.get(&key) {
        if let Ok(mut mesh3d) = chunk_query.get_mut(entity) {
            let old_handle = std::mem::replace(&mut mesh3d.0, handle.clone());
            world.chunk_meshes.insert(key, handle);
            meshes.remove(&old_handle);
            return;
        }
    }

    let origin = chunk_origin(key, cfg.world.chunk_size as i32, cfg.world.voxel_size);
    let entity = commands
        .spawn((
            Mesh3d(handle.clone()),
            MeshMaterial3d(material),
            Transform::from_translation(origin),
            Visibility::default(),
            ChunkMarker,
        ))
        .id();

    world.chunk_entities.insert(key, entity);
    world.chunk_meshes.insert(key, handle);
}

fn despawn_chunk_mesh(
    world: &mut VoxelWorld,
    key: ChunkKey,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
) {
    if let Some(entity) = world.chunk_entities.remove(&key) {
        commands.entity(entity).despawn();
    }
    if let Some(handle) = world.chunk_meshes.remove(&key) {
        meshes.remove(&handle);
    }
}

fn spawn_tree_markers(
    commands: &mut Commands,
    world: &mut VoxelWorld,
    cfg: &GameConfig,
    trees: &[TreeData],
) {
    for tree in trees {
        if world.chopped_trees.contains(&tree.cell) {
            continue;
        }
        if world.tree_entities.contains_key(&tree.cell) {
            continue;
        }

        let entity = commands
            .spawn((
                Transform::from_translation(voxel_center(tree.base, cfg.world.voxel_size)),
                TreeMarker {
                    cell: tree.cell,
                    base: tree.base,
                },
            ))
            .id();

        world.tree_entities.insert(tree.cell, entity);
        world.tree_bases.insert(tree.cell, tree.base);
    }
}

/// Builds a small flat world for physics tests: three chunks in every
/// direction around the origin and a solid stone floor at `floor_y`.
#[cfg(test)]
pub(crate) fn test_world(cfg: &GameConfig, floor_y: i32) -> VoxelWorld {
    let cs_i32 = cfg.world.chunk_size as i32;
    let mut world = VoxelWorld::default();

    for cx in -1..=1 {
        for cy in -1..=1 {
            for cz in -1..=1 {
                let key = (cx, cy, cz);
                world
                    .chunks
                    .insert(key, Box::new(Chunk::new(key, cfg.world.chunk_size)));
            }
        }
    }

    for x in -cs_i32..cs_i32 * 2 {
        for z in -cs_i32..cs_i32 * 2 {
            world.set_voxel(cfg, IVec3::new(x, floor_y, z), VoxelType::Stone);
        }
    }

    world
}

impl VoxelWorld {
    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    pub fn voxel_count(&self) -> usize {
        self.chunks.values().map(|chunk| chunk.non_air).sum()
    }

    pub fn is_voxel_loaded(&self, cfg: &GameConfig, v: IVec3) -> bool {
        let cs_i32 = cfg.world.chunk_size as i32;
        self.chunks.contains_key(&chunk_of_voxel(v, cs_i32))
    }

    pub fn set_voxel(&mut self, cfg: &GameConfig, v: IVec3, voxel: VoxelType) -> bool {
        let cs_i32 = cfg.world.chunk_size as i32;
        let key = chunk_of_voxel(v, cs_i32);
        let Some((lx, ly, lz)) = local_coords(key, v, cs_i32) else {
            return false;
        };

        {
            let edits = Arc::make_mut(&mut self.edits);
            edits.entry(key).or_default().insert(v, voxel);
        }

        let Some(chunk) = self.chunks.get_mut(&key) else {
            return false;
        };

        let old = chunk.get_local(lx, ly, lz);
        if old == voxel {
            return false;
        }

        chunk.set_local(lx, ly, lz, voxel);
        mark_dirty(self, key);
        true
    }

    pub fn remove_voxel(&mut self, cfg: &GameConfig, voxel: IVec3) -> bool {
        self.set_voxel(cfg, voxel, VoxelType::Air)
    }

    pub fn tree_cell_for_voxel(&self, cfg: &GameConfig, voxel: IVec3) -> Option<(i32, i32)> {
        for &cell in self.tree_bases.keys() {
            let Some(tree) = tree_for_cell(cfg, cell.0, cell.1) else {
                continue;
            };
            let (min, max) = tree.bounds();

            if voxel.x < min.x
                || voxel.y < min.y
                || voxel.z < min.z
                || voxel.x > max.x
                || voxel.y > max.y
                || voxel.z > max.z
            {
                continue;
            }

            if tree.voxel_at(voxel.x, voxel.y, voxel.z) == Some(VoxelType::Wood) {
                return Some(cell);
            }
        }

        None
    }

    pub fn fell_tree(
        &mut self,
        cfg: &GameConfig,
        cell: (i32, i32),
    ) -> (Vec<(IVec3, VoxelType)>, Option<Entity>) {
        let Some(tree) = tree_for_cell(cfg, cell.0, cell.1) else {
            return (Vec::new(), self.take_tree_marker(cell));
        };

        Arc::make_mut(&mut self.chopped_trees).insert(cell);

        let (min, max) = tree.bounds();
        let mut removed = Vec::new();

        for y in min.y..=max.y {
            for x in min.x..=max.x {
                for z in min.z..=max.z {
                    let Some(kind) = tree.voxel_at(x, y, z) else {
                        continue;
                    };

                    let voxel = IVec3::new(x, y, z);
                    if world_voxel_at(self, cfg, voxel) == kind && self.remove_voxel(cfg, voxel) {
                        removed.push((voxel, kind));
                    }
                }
            }
        }

        (removed, self.take_tree_marker(cell))
    }

    fn take_tree_marker(&mut self, cell: (i32, i32)) -> Option<Entity> {
        self.tree_bases.remove(&cell);
        self.tree_entities.remove(&cell)
    }
}

pub fn world_voxel_at(world: &VoxelWorld, cfg: &GameConfig, v: IVec3) -> VoxelType {
    let cs_i32 = cfg.world.chunk_size as i32;
    let key = chunk_of_voxel(v, cs_i32);
    let Some(chunk) = world.chunks.get(&key) else {
        return VoxelType::Air;
    };
    let Some((x, y, z)) = local_coords(key, v, cs_i32) else {
        return VoxelType::Air;
    };
    chunk.get_local(x, y, z)
}

pub fn generate_mesh(chunk: &Chunk, cfg: &GameConfig, world: &VoxelWorld) -> Mesh {
    let chunk_size = chunk.chunk_size;
    let cs_i32 = chunk_size as i32;
    let pad = chunk_size + 2;
    let pad_voxels = pad * pad * pad;
    let mut padded = vec![VoxelType::Air; pad_voxels];
    let min = chunk_min(chunk.key, cs_i32);

    for z in -1..=cs_i32 {
        for y in -1..=cs_i32 {
            for x in -1..=cs_i32 {
                let voxel = if x >= 0 && y >= 0 && z >= 0 && x < cs_i32 && y < cs_i32 && z < cs_i32
                {
                    chunk.get_local(x, y, z)
                } else {
                    world_voxel_at(world, cfg, min + IVec3::new(x, y, z))
                };
                padded[padded_index(chunk_size, x, y, z)] = voxel;
            }
        }
    }

    mesh_from_padded(chunk.key, chunk_size, &padded, cfg).unwrap_or_else(|| {
        Mesh::new(
            bevy::render::mesh::PrimitiveTopology::TriangleList,
            default(),
        )
    })
}

#[derive(Debug, Clone, Copy)]
pub struct VoxelRaycastHit {
    pub voxel: IVec3,
    /// Нормаль грани, через которую луч вошёл в воксель.
    /// У нулевого вокселя (камера внутри блока) нормаль равна нулю.
    pub normal: IVec3,
    /// Distance from the ray origin to the hit face.
    pub distance: f32,
}

pub fn voxel_raycast_hit(
    world: &VoxelWorld,
    cfg: &GameConfig,
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
) -> Option<VoxelRaycastHit> {
    let vs = cfg.world.voxel_size;
    let dir = direction.normalize_or_zero();
    if dir == Vec3::ZERO {
        return None;
    }

    let mut current = (origin / vs).floor().as_ivec3();
    let mut normal = IVec3::ZERO;

    let step_x = if dir.x > 0.0 {
        1
    } else if dir.x < 0.0 {
        -1
    } else {
        0
    };
    let step_y = if dir.y > 0.0 {
        1
    } else if dir.y < 0.0 {
        -1
    } else {
        0
    };
    let step_z = if dir.z > 0.0 {
        1
    } else if dir.z < 0.0 {
        -1
    } else {
        0
    };

    let t_delta_x = if dir.x != 0.0 {
        vs / dir.x.abs()
    } else {
        f32::INFINITY
    };
    let t_delta_y = if dir.y != 0.0 {
        vs / dir.y.abs()
    } else {
        f32::INFINITY
    };
    let t_delta_z = if dir.z != 0.0 {
        vs / dir.z.abs()
    } else {
        f32::INFINITY
    };

    let mut t_max_x = if dir.x > 0.0 {
        ((current.x + 1) as f32 * vs - origin.x) / dir.x
    } else if dir.x < 0.0 {
        (current.x as f32 * vs - origin.x) / dir.x
    } else {
        f32::INFINITY
    };

    let mut t_max_y = if dir.y > 0.0 {
        ((current.y + 1) as f32 * vs - origin.y) / dir.y
    } else if dir.y < 0.0 {
        (current.y as f32 * vs - origin.y) / dir.y
    } else {
        f32::INFINITY
    };

    let mut t_max_z = if dir.z > 0.0 {
        ((current.z + 1) as f32 * vs - origin.z) / dir.z
    } else if dir.z < 0.0 {
        (current.z as f32 * vs - origin.z) / dir.z
    } else {
        f32::INFINITY
    };

    let mut distance = 0.0;
    while distance <= max_distance {
        if world_voxel_at(world, cfg, current) != VoxelType::Air {
            return Some(VoxelRaycastHit {
                voxel: current,
                normal,
                distance,
            });
        }

        if t_max_x <= t_max_y && t_max_x <= t_max_z {
            if t_max_x > max_distance {
                return None;
            }
            current.x += step_x;
            normal = IVec3::new(-step_x, 0, 0);
            distance = t_max_x;
            t_max_x += t_delta_x;
        } else if t_max_y <= t_max_z {
            if t_max_y > max_distance {
                return None;
            }
            current.y += step_y;
            normal = IVec3::new(0, -step_y, 0);
            distance = t_max_y;
            t_max_y += t_delta_y;
        } else {
            if t_max_z > max_distance {
                return None;
            }
            current.z += step_z;
            normal = IVec3::new(0, 0, -step_z);
            distance = t_max_z;
            t_max_z += t_delta_z;
        }
    }

    None
}

pub fn voxel_raycast(
    world: &VoxelWorld,
    cfg: &GameConfig,
    origin: Vec3,
    direction: Vec3,
) -> Option<IVec3> {
    voxel_raycast_hit(world, cfg, origin, direction, cfg.mining.max_distance).map(|hit| hit.voxel)
}

pub struct VoxelPlugin;

impl Plugin for VoxelPlugin {
    fn build(&self, app: &mut App) {
        AsyncComputeTaskPool::get_or_init(|| TaskPoolBuilder::default().build());

        app.init_resource::<VoxelWorld>()
            .init_resource::<ChunkStreaming>()
            .add_systems(Startup, setup_voxel_world)
            .add_systems(Update, (poll_chunk_jobs, stream_chunks).chain());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terrain_is_deterministic_and_not_flat() {
        let cfg = GameConfig::load("assets/config.toml");
        let a = terrain_height_at(&cfg, 0, 0);
        let b = terrain_height_at(&cfg, 280, 360);

        assert_eq!(a, terrain_height_at(&cfg, 0, 0));
        assert_eq!(b, terrain_height_at(&cfg, 280, 360));

        let mut min = i32::MAX;
        let mut max = i32::MIN;
        for z in (0..800).step_by(40) {
            for x in (0..800).step_by(40) {
                let height = terrain_height_at(&cfg, x, z);
                min = min.min(height);
                max = max.max(height);
            }
        }
        assert!(max - min >= 4, "terrain is too flat: {min}..{max}");
    }

    #[test]
    fn spawn_is_in_the_dark_forest() {
        let cfg = GameConfig::load("assets/config.toml");
        let spawn = IVec3::new(
            (cfg.player.spawn_x / cfg.world.voxel_size) as i32,
            0,
            (cfg.player.spawn_z / cfg.world.voxel_size) as i32,
        );
        assert_eq!(biome_at(&cfg, spawn.x, spawn.z), Biome::DarkForest);
    }

    #[test]
    fn biome_surfaces_have_voxel_definitions() {
        let cfg = GameConfig::load("assets/config.toml");
        for biome in [Biome::DarkForest, Biome::BloodFen, Biome::AshenWaste] {
            assert!(
                cfg.voxels.contains_key(&biome.surface()),
                "missing surface voxel for {biome:?}"
            );
            if let Some(leaves) = biome.leaves() {
                assert!(
                    cfg.voxels.contains_key(&leaves),
                    "missing leaves voxel for {biome:?}"
                );
            }
        }
    }

    #[test]
    fn tree_bases_follow_the_terrain() {
        let cfg = GameConfig::load("assets/config.toml");
        let mut found = 0;
        for cell_z in 0..24 {
            for cell_x in 0..24 {
                let Some(tree) = tree_for_cell(&cfg, cell_x, cell_z) else {
                    continue;
                };
                assert_eq!(
                    tree.base.y,
                    terrain_height_at(&cfg, tree.base.x, tree.base.z) + 1
                );
                found += 1;
            }
        }
        assert!(found > 0, "no trees generated in the sampled area");
    }
}
