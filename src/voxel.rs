use bevy::{
    prelude::*,
    render::mesh::Indices,
    tasks::{AsyncComputeTaskPool, Task, TaskPoolBuilder, block_on, poll_once},
};
//use bevy::ecs::system::PollOnce;
use noise::{NoiseFn, Perlin};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
};

// ============================================================
// НАСТРОЙКИ
// ============================================================

// ---- Деревья ----
pub const TREE_TRUNK_HEIGHT_MIN: usize = 30;
pub const TREE_TRUNK_HEIGHT_MAX: usize = 50;
pub const TREE_TRUNK_THICKNESS_MIN: usize = 3;
pub const TREE_TRUNK_THICKNESS_MAX: usize = 5;

pub const TREE_CROWN_RADIUS_X_MIN: i32 = 8;
pub const TREE_CROWN_RADIUS_X_MAX: i32 = 16;
pub const TREE_CROWN_RADIUS_Y_MIN: i32 = 8;
pub const TREE_CROWN_RADIUS_Y_MAX: i32 = 16;
pub const TREE_CROWN_RADIUS_Z_MIN: i32 = 8;
pub const TREE_CROWN_RADIUS_Z_MAX: i32 = 16;

pub const TREE_CROWN_OFFSET_X_MIN: i32 = -2;
pub const TREE_CROWN_OFFSET_X_MAX: i32 = 2;
pub const TREE_CROWN_OFFSET_Z_MIN: i32 = -2;
pub const TREE_CROWN_OFFSET_Z_MAX: i32 = 2;

pub const TREE_HOLE_CHANCE_MIN: f32 = 0.05;
pub const TREE_HOLE_CHANCE_MAX: f32 = 0.20;

pub const TREE_GRID: i32 = 40;
pub const TREE_CELL_JITTER: i32 = 4;
pub const TREE_SPAWN_CHANCE: f32 = 0.35;

// ---- Воксельный мир ----
pub const VOXEL_SIZE: f32 = 0.1;
pub const CHUNK_SIZE: usize = 32;
const CHUNK_SIZE_I32: i32 = CHUNK_SIZE as i32;
const CHUNK_VOXELS: usize = CHUNK_SIZE * CHUNK_SIZE * CHUNK_SIZE;
pub const CHUNK_WORLD_SIZE: f32 = CHUNK_SIZE as f32 * VOXEL_SIZE;
pub const SEED: u32 = 67;

pub const TERRAIN_HEIGHT_IN_VOXELS: i32 = 50;
pub const GRASS_DEPTH_VOXELS: i32 = 5;
pub const DIRT_DEPTH_VOXELS: i32 = 15;
pub const CAVE_SCALE: f64 = 0.05;
pub const CAVE_THRESHOLD: f64 = 0.3;

pub const PLAYER_SPAWN_X: f32 = 2.5;
pub const PLAYER_SPAWN_Z: f32 = 12.5;
pub const SPAWN_CLEAR_RADIUS: f32 = 4.0;

// ---- Стриминг чанков ----
pub const CHUNK_LOAD_RADIUS: i32 = 12;
pub const CHUNK_UNLOAD_RADIUS: i32 = 14;
pub const VERTICAL_LOAD_RADIUS: i32 = 3;
pub const CHUNK_GENERATIONS_PER_FRAME: usize = 6;
pub const CHUNK_MESHES_PER_FRAME: usize = 6;
pub const MAX_CONCURRENT_JOBS: usize = 24;

// ---- Цвета блоков ----
const GRASS_COLOR: [f32; 3] = [0.30, 0.60, 0.20];
const DIRT_COLOR: [f32; 3] = [0.45, 0.30, 0.15];
const STONE_COLOR: [f32; 3] = [0.50, 0.50, 0.50];
const WOOD_COLOR: [f32; 3] = [0.40, 0.25, 0.10];
const LEAVES_COLOR: [f32; 3] = [0.10, 0.50, 0.10];
const COLOR_VARIATION_MIN: f32 = 0.85;
const COLOR_VARIATION_RANGE: f32 = 0.30;
const COLOR_HASH_MOD: u32 = 100;
const HOLE_HASH_SPACE: u64 = 10_000;

pub type ChunkKey = (i32, i32, i32);
pub type EditMap = HashMap<ChunkKey, HashMap<IVec3, VoxelType>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VoxelType {
    Air,
    Grass,
    Dirt,
    Stone,
    Wood,
    Leaves,
}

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

/// Маркер загруженного дерева. Стриминг создаёт его вместе с чанком,
/// а система добычи удаляет, когда дерево срублено полностью.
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
    voxels: Vec<VoxelType>,
    trees: Vec<TreeData>,
    non_air: usize,
}

impl Chunk {
    fn new(key: ChunkKey) -> Self {
        Self {
            key,
            voxels: vec![VoxelType::Air; CHUNK_VOXELS],
            trees: Vec::new(),
            non_air: 0,
        }
    }

    fn is_empty(&self) -> bool {
        self.non_air == 0
    }

    fn index(x: i32, y: i32, z: i32) -> usize {
        x as usize + y as usize * CHUNK_SIZE + z as usize * CHUNK_SIZE * CHUNK_SIZE
    }

    fn get_local(&self, x: i32, y: i32, z: i32) -> VoxelType {
        self.voxels[Self::index(x, y, z)]
    }

    fn set_local(&mut self, x: i32, y: i32, z: i32, voxel: VoxelType) {
        if x < 0
            || y < 0
            || z < 0
            || x >= CHUNK_SIZE_I32
            || y >= CHUNK_SIZE_I32
            || z >= CHUNK_SIZE_I32
        {
            return;
        }

        let index = Self::index(x, y, z);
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

pub fn chunk_of_voxel(v: IVec3) -> ChunkKey {
    (
        v.x.div_euclid(CHUNK_SIZE_I32),
        v.y.div_euclid(CHUNK_SIZE_I32),
        v.z.div_euclid(CHUNK_SIZE_I32),
    )
}

pub fn local_coords(key: ChunkKey, v: IVec3) -> Option<(i32, i32, i32)> {
    let x = v.x - key.0 * CHUNK_SIZE_I32;
    let y = v.y - key.1 * CHUNK_SIZE_I32;
    let z = v.z - key.2 * CHUNK_SIZE_I32;

    if x < 0 || y < 0 || z < 0 || x >= CHUNK_SIZE_I32 || y >= CHUNK_SIZE_I32 || z >= CHUNK_SIZE_I32
    {
        None
    } else {
        Some((x, y, z))
    }
}

fn voxel_center(v: IVec3) -> Vec3 {
    v.as_vec3() * VOXEL_SIZE
}

fn world_to_chunk_coord(world: f32) -> i32 {
    (world / CHUNK_WORLD_SIZE).floor() as i32
}

fn chunk_min(key: ChunkKey) -> IVec3 {
    IVec3::new(
        key.0 * CHUNK_SIZE_I32,
        key.1 * CHUNK_SIZE_I32,
        key.2 * CHUNK_SIZE_I32,
    )
}

fn chunk_origin(key: ChunkKey) -> Vec3 {
    chunk_min(key).as_vec3() * VOXEL_SIZE
}

fn surface_chunk_y() -> i32 {
    TERRAIN_HEIGHT_IN_VOXELS.div_euclid(CHUNK_SIZE_I32)
}

fn tree_base_y() -> i32 {
    TERRAIN_HEIGHT_IN_VOXELS + 1
}

fn tree_max_top_y() -> i32 {
    tree_base_y() + TREE_TRUNK_HEIGHT_MAX as i32 + TREE_CROWN_RADIUS_Y_MAX + 1
}

fn tree_top_chunk_y() -> i32 {
    tree_max_top_y().div_euclid(CHUNK_SIZE_I32)
}

fn tree_max_horizontal_extent() -> i32 {
    let max_radius = TREE_CROWN_RADIUS_X_MAX.max(TREE_CROWN_RADIUS_Z_MAX);
    let max_offset = (-TREE_CROWN_OFFSET_X_MIN)
        .max(TREE_CROWN_OFFSET_X_MAX)
        .max(-TREE_CROWN_OFFSET_Z_MIN)
        .max(TREE_CROWN_OFFSET_Z_MAX);

    max_radius + max_offset + TREE_TRUNK_THICKNESS_MAX as i32
}

fn tree_cell_seed(x: i32, z: i32) -> u64 {
    let mut seed = SEED as u64;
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

// Детерминированный RNG без зависимости от версии rand.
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

        Some(VoxelType::Leaves)
    }
}

fn tree_for_cell(cell_x: i32, cell_z: i32) -> Option<TreeData> {
    let seed = tree_cell_seed(cell_x, cell_z);
    let mut rng = HashRng::new(seed);

    if rng.next_f32() >= TREE_SPAWN_CHANCE {
        return None;
    }

    let half = TREE_GRID / 2;
    let base_x = cell_x * TREE_GRID + half + rng.range_i32(-TREE_CELL_JITTER, TREE_CELL_JITTER);
    let base_z = cell_z * TREE_GRID + half + rng.range_i32(-TREE_CELL_JITTER, TREE_CELL_JITTER);

    let world_x = base_x as f32 * VOXEL_SIZE;
    let world_z = base_z as f32 * VOXEL_SIZE;
    let dx = world_x - PLAYER_SPAWN_X;
    let dz = world_z - PLAYER_SPAWN_Z;
    if dx * dx + dz * dz < SPAWN_CLEAR_RADIUS * SPAWN_CLEAR_RADIUS {
        return None;
    }

    let trunk_height = rng.range_i32(TREE_TRUNK_HEIGHT_MIN as i32, TREE_TRUNK_HEIGHT_MAX as i32);
    let trunk_thickness = rng.range_i32(
        TREE_TRUNK_THICKNESS_MIN as i32,
        TREE_TRUNK_THICKNESS_MAX as i32,
    );
    let crown_radius_x = rng.range_i32(TREE_CROWN_RADIUS_X_MIN, TREE_CROWN_RADIUS_X_MAX);
    let crown_radius_y = rng.range_i32(TREE_CROWN_RADIUS_Y_MIN, TREE_CROWN_RADIUS_Y_MAX);
    let crown_radius_z = rng.range_i32(TREE_CROWN_RADIUS_Z_MIN, TREE_CROWN_RADIUS_Z_MAX);
    let crown_offset_x = rng.range_i32(TREE_CROWN_OFFSET_X_MIN, TREE_CROWN_OFFSET_X_MAX);
    let crown_offset_z = rng.range_i32(TREE_CROWN_OFFSET_Z_MIN, TREE_CROWN_OFFSET_Z_MAX);
    let hole_chance =
        TREE_HOLE_CHANCE_MIN + rng.next_f32() * (TREE_HOLE_CHANCE_MAX - TREE_HOLE_CHANCE_MIN);

    Some(TreeData {
        cell: (cell_x, cell_z),
        base: IVec3::new(base_x, tree_base_y(), base_z),
        params: TreeParams {
            trunk_height,
            trunk_thickness,
            crown_radius_x,
            crown_radius_y,
            crown_radius_z,
            crown_offset_x,
            crown_offset_z,
            hole_chance,
            seed,
        },
    })
}

fn terrain_voxel(x: i32, y: i32, z: i32, perlin: &Perlin) -> VoxelType {
    let grass_top = TERRAIN_HEIGHT_IN_VOXELS;
    let grass_bottom = grass_top - GRASS_DEPTH_VOXELS;
    let dirt_bottom = grass_bottom - DIRT_DEPTH_VOXELS;

    let base_type = if y > grass_top {
        VoxelType::Air
    } else if y > grass_bottom {
        VoxelType::Grass
    } else if y > dirt_bottom {
        VoxelType::Dirt
    } else {
        VoxelType::Stone
    };

    if base_type != VoxelType::Air && y <= grass_bottom {
        let scale = VOXEL_SIZE as f64 * CAVE_SCALE;
        let density = perlin.get([x as f64 * scale, y as f64 * scale, z as f64 * scale]);
        if density > CAVE_THRESHOLD {
            return VoxelType::Air;
        }
    }

    base_type
}

// ============================================================
// Генерация чанка + меша в фоновом потоке
// ============================================================

const PAD: usize = CHUNK_SIZE + 2;
const PAD_VOXELS: usize = PAD * PAD * PAD;

fn padded_index(x: i32, y: i32, z: i32) -> usize {
    (x + 1) as usize + (y + 1) as usize * PAD + (z + 1) as usize * PAD * PAD
}

fn generate_chunk_with_mesh(
    key: ChunkKey,
    chopped: &HashSet<(i32, i32)>,
    edits: &EditMap,
) -> (Chunk, Option<Mesh>) {
    let mut chunk = Chunk::new(key);

    if key.1 > tree_top_chunk_y() && edits.is_empty() {
        return (chunk, None);
    }

    let mut padded = vec![VoxelType::Air; PAD_VOXELS];
    let perlin = Perlin::new(SEED);
    let min = chunk_min(key);

    //Terrain + один воксель padding по всем сторонам.
    for z in -1..=CHUNK_SIZE_I32 {
        for y in -1..=CHUNK_SIZE_I32 {
            for x in -1..=CHUNK_SIZE_I32 {
                let wx = min.x + x;
                let wy = min.y + y;
                let wz = min.z + z;
                let voxel = terrain_voxel(wx, wy, wz, &perlin);
                padded[padded_index(x, y, z)] = voxel;
                if x >= 0 && y >= 0 && z >= 0 {
                    chunk.set_local(x, y, z, voxel);
                }
            }
        }
    }

    add_trees_to_padded(key, &mut chunk, &mut padded, chopped);
    apply_edits_to_padded(key, &mut chunk, &mut padded, edits);

    let mesh = if chunk.is_empty() {
        None
    } else {
        mesh_from_padded(key, &padded)
    };

    (chunk, mesh)
}

fn add_trees_to_padded(
    key: ChunkKey,
    chunk: &mut Chunk,
    padded: &mut [VoxelType],
    chopped: &HashSet<(i32, i32)>,
) {
    let min = chunk_min(key);
    let padded_min = min - IVec3::ONE;
    let padded_max = min + IVec3::splat(CHUNK_SIZE_I32);
    let chunk_max = min + IVec3::splat(CHUNK_SIZE_I32 - 1);

    if padded_max.y < tree_base_y() || padded_min.y > tree_max_top_y() {
        return;
    }

    let extent = tree_max_horizontal_extent();
    let min_cell_x = (padded_min.x - extent).div_euclid(TREE_GRID);
    let max_cell_x = (padded_max.x + extent).div_euclid(TREE_GRID);
    let min_cell_z = (padded_min.z - extent).div_euclid(TREE_GRID);
    let max_cell_z = (padded_max.z + extent).div_euclid(TREE_GRID);

    for cell_z in min_cell_z..=max_cell_z {
        for cell_x in min_cell_x..=max_cell_x {
            if chopped.contains(&(cell_x, cell_z)) {
                continue;
            }

            let Some(tree) = tree_for_cell(cell_x, cell_z) else {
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
                        let p = padded_index(lx, ly, lz);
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
    key: ChunkKey,
    chunk: &mut Chunk,
    padded: &mut [VoxelType],
    edits: &EditMap,
) {
    let min = chunk_min(key);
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
                    if lx < -1
                        || ly < -1
                        || lz < -1
                        || lx > CHUNK_SIZE_I32
                        || ly > CHUNK_SIZE_I32
                        || lz > CHUNK_SIZE_I32
                    {
                        continue;
                    }

                    padded[padded_index(lx, ly, lz)] = voxel;
                    if lx >= 0 && ly >= 0 && lz >= 0 {
                        chunk.set_local(lx, ly, lz, voxel);
                    }
                }
            }
        }
    }
}

// ============================================================
// Корректный greedy meshing
// ============================================================

fn mesh_from_padded(key: ChunkKey, padded: &[VoxelType]) -> Option<Mesh> {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    let origin = chunk_origin(key);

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

            // Для каких направлений нужно развернуть порядок индексов,
            // чтобы нормаль совпадала с порядком вершин (backface culling).
            let flip_winding = matches!((axis, direction), (0, -1) | (1, 1) | (2, -1));

            for w in 0..CHUNK_SIZE {
                let mut mask = [VoxelType::Air; CHUNK_SIZE * CHUNK_SIZE];

                for v in 0..CHUNK_SIZE {
                    for u in 0..CHUNK_SIZE {
                        let (x, y, z) = match axis {
                            0 => (w as i32, u as i32, v as i32),
                            1 => (u as i32, w as i32, v as i32),
                            2 => (u as i32, v as i32, w as i32),
                            _ => unreachable!(),
                        };

                        let voxel = padded[padded_index(x, y, z)];
                        if voxel == VoxelType::Air {
                            continue;
                        }

                        let (nx, ny, nz) = match axis {
                            0 => (x + direction, y, z),
                            1 => (x, y + direction, z),
                            2 => (x, y, z + direction),
                            _ => unreachable!(),
                        };

                        if padded[padded_index(nx, ny, nz)] == VoxelType::Air {
                            mask[u + v * CHUNK_SIZE] = voxel;
                        }
                    }
                }

                for v in 0..CHUNK_SIZE {
                    for u in 0..CHUNK_SIZE {
                        let voxel = mask[u + v * CHUNK_SIZE];
                        if voxel == VoxelType::Air {
                            continue;
                        }

                        let mut width = 1;
                        while u + width < CHUNK_SIZE && mask[u + width + v * CHUNK_SIZE] == voxel {
                            width += 1;
                        }

                        let mut height = 1;
                        'height: while v + height < CHUNK_SIZE {
                            for du in 0..width {
                                if mask[u + du + (v + height) * CHUNK_SIZE] != voxel {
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
                        let world_center = origin + center_local * VOXEL_SIZE;
                        let hx = (world_center.x / VOXEL_SIZE).floor() as i32;
                        let hy = (world_center.y / VOXEL_SIZE).floor() as i32;
                        let hz = (world_center.z / VOXEL_SIZE).floor() as i32;
                        let hash = voxel_hash(SEED as u64, hx, hy, hz);
                        let variation = COLOR_VARIATION_MIN
                            + (hash % COLOR_HASH_MOD as u64) as f32 / COLOR_HASH_MOD as f32
                                * COLOR_VARIATION_RANGE;

                        let base = voxel_linear_rgb(voxel);
                        let color = [
                            base[0] * shade * variation,
                            base[1] * shade * variation,
                            base[2] * shade * variation,
                            1.0,
                        ];

                        let base_index = positions.len() as u32;
                        for corner in corners {
                            positions.push([
                                corner[0] * VOXEL_SIZE,
                                corner[1] * VOXEL_SIZE,
                                corner[2] * VOXEL_SIZE,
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
                                mask[u + du + (v + dv) * CHUNK_SIZE] = VoxelType::Air;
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

pub fn voxel_rgb(voxel: VoxelType) -> [f32; 3] {
    match voxel {
        VoxelType::Grass => GRASS_COLOR,
        VoxelType::Dirt => DIRT_COLOR,
        VoxelType::Stone => STONE_COLOR,
        VoxelType::Wood => WOOD_COLOR,
        VoxelType::Leaves => LEAVES_COLOR,
        VoxelType::Air => [1.0, 1.0, 1.0],
    }
}

pub fn voxel_color(voxel: VoxelType) -> Color {
    let rgb = voxel_rgb(voxel);
    Color::srgb(rgb[0], rgb[1], rgb[2])
}

fn voxel_linear_rgb(voxel: VoxelType) -> [f32; 3] {
    let c = voxel_color(voxel).to_linear();
    [c.red, c.green, c.blue]
}

const NEIGHBOR_OFFSETS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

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

// ============================================================
// Стриминг
// ============================================================

fn compute_view(pos: Vec3) -> ViewKey {
    let center_x = world_to_chunk_coord(pos.x);
    let center_y = world_to_chunk_coord(pos.y);
    let center_z = world_to_chunk_coord(pos.z);

    let mut bottom_y = center_y - VERTICAL_LOAD_RADIUS;
    let mut top_y = center_y + VERTICAL_LOAD_RADIUS;

    // Если игрок рядом с поверхностью, гарантированно грузим землю и кроны деревьев.
    if bottom_y <= surface_chunk_y() && top_y >= surface_chunk_y() {
        bottom_y = bottom_y.min(surface_chunk_y() - 1);
        top_y = top_y.max(tree_top_chunk_y());
    }

    ViewKey {
        center_x,
        center_y,
        center_z,
        bottom_y,
        top_y,
    }
}

fn key_in_load_bounds(key: ChunkKey, view: &ViewKey) -> bool {
    let dx = key.0 - view.center_x;
    let dz = key.2 - view.center_z;
    dx * dx + dz * dz <= CHUNK_LOAD_RADIUS * CHUNK_LOAD_RADIUS
        && key.1 >= view.bottom_y
        && key.1 <= view.top_y
}

fn key_in_unload_bounds(key: ChunkKey, view: &ViewKey) -> bool {
    let dx = key.0 - view.center_x;
    let dz = key.2 - view.center_z;
    dx * dx + dz * dz <= CHUNK_UNLOAD_RADIUS * CHUNK_UNLOAD_RADIUS
        && key.1 >= view.bottom_y - 1
        && key.1 <= view.top_y + 1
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
    camera_query: Query<&GlobalTransform, With<Camera3d>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Ok(camera) = camera_query.single() else {
        return;
    };
    let view = compute_view(camera.translation());

    if streaming.last_view != Some(view) {
        streaming.last_view = Some(view);
        unload_far_chunks(
            &mut world,
            &mut streaming,
            &view,
            &mut commands,
            &mut meshes,
        );
        rebuild_pending(&world, &mut streaming, view);
    }

    // Сначала перестраиваем изменённые чанки.
    let mut mesh_budget = CHUNK_MESHES_PER_FRAME;
    let mut dirty: Vec<ChunkKey> = world.dirty_chunks.iter().copied().collect();
    dirty.sort_by_key(|key| {
        let dx = key.0 - view.center_x;
        let dy = key.1 - view.center_y;
        let dz = key.2 - view.center_z;
        dx * dx + dy * dy + dz * dz
    });

    for key in dirty {
        if mesh_budget == 0 || streaming.in_flight.len() >= MAX_CONCURRENT_JOBS {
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
        schedule_job(&mut commands, &world, &mut streaming, key);
        mesh_budget -= 1;
    }

    // Затем грузим новые чанки.
    let mut gen_budget = CHUNK_GENERATIONS_PER_FRAME;
    while gen_budget > 0 && streaming.in_flight.len() < MAX_CONCURRENT_JOBS {
        let Some(key) = streaming.pending.pop_front() else {
            break;
        };

        if world.chunks.contains_key(&key) || streaming.in_flight.contains_key(&key) {
            continue;
        }
        if !key_in_load_bounds(key, &view) {
            continue;
        }

        schedule_job(&mut commands, &world, &mut streaming, key);
        gen_budget -= 1;
    }
}

fn schedule_job(
    commands: &mut Commands,
    world: &VoxelWorld,
    streaming: &mut ChunkStreaming,
    key: ChunkKey,
) {
    let job_id = streaming.next_job_id;
    streaming.next_job_id = streaming.next_job_id.wrapping_add(1);
    streaming.in_flight.insert(key, job_id);

    let chopped = world.chopped_trees.clone();
    let edits = world.edits.clone();

    let task = AsyncComputeTaskPool::get().spawn(async move {
        let (chunk, mesh) = generate_chunk_with_mesh(key, &chopped, &edits);
        ChunkJobResult {
            key,
            job_id,
            chunk: Box::new(chunk),
            mesh,
        }
    });

    commands.spawn(ChunkJob(task));
}

fn rebuild_pending(world: &VoxelWorld, streaming: &mut ChunkStreaming, view: ViewKey) {
    streaming.pending.clear();

    let radius_sq = CHUNK_LOAD_RADIUS * CHUNK_LOAD_RADIUS;
    let mut keys = Vec::new();

    for dz in -CHUNK_LOAD_RADIUS..=CHUNK_LOAD_RADIUS {
        for dx in -CHUNK_LOAD_RADIUS..=CHUNK_LOAD_RADIUS {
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
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
) {
    let mut to_unload = Vec::new();
    for &key in world.chunks.keys() {
        if !key_in_unload_bounds(key, view) {
            to_unload.push(key);
        }
    }

    for key in to_unload {
        unload_chunk(world, key, commands, meshes);
    }

    // Маркеры деревьев удаляем, если их основание далеко.
    let mut trees_to_remove = Vec::new();
    for (&cell, &base) in &world.tree_bases {
        let key = chunk_of_voxel(base);
        if !key_in_unload_bounds(key, view) {
            trees_to_remove.push(cell);
        }
    }
    for cell in trees_to_remove {
        if let Some(entity) = world.tree_entities.remove(&cell) {
            commands.entity(entity).despawn();
        }
        world.tree_bases.remove(&cell);
    }

    // Чистим очередь от явно далеких ключей.
    streaming
        .pending
        .retain(|key| key_in_unload_bounds(*key, view));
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
    mut meshes: ResMut<Assets<Mesh>>,
    mut jobs: Query<(Entity, &mut ChunkJob)>,
    mut chunk_query: Query<&mut Mesh3d, With<ChunkMarker>>,
) {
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
            if !key_in_unload_bounds(key, &view) {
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
                key,
                mesh,
            );
        } else {
            despawn_chunk_mesh(&mut world, key, &mut commands, &mut meshes);
        }

        spawn_tree_markers(&mut commands, &mut world, &trees);
    }
}

fn spawn_or_update_chunk_mesh(
    commands: &mut Commands,
    world: &mut VoxelWorld,
    meshes: &mut Assets<Mesh>,
    chunk_query: &mut Query<&mut Mesh3d, With<ChunkMarker>>,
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

    let entity = commands
        .spawn((
            Mesh3d(handle.clone()),
            MeshMaterial3d(material),
            Transform::from_translation(chunk_origin(key)),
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

fn spawn_tree_markers(commands: &mut Commands, world: &mut VoxelWorld, trees: &[TreeData]) {
    for tree in trees {
        if world.chopped_trees.contains(&tree.cell) {
            continue;
        }
        if world.tree_entities.contains_key(&tree.cell) {
            continue;
        }

        let entity = commands
            .spawn((
                Transform::from_translation(voxel_center(tree.base)),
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

impl VoxelWorld {
    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    pub fn voxel_count(&self) -> usize {
        self.chunks.values().map(|chunk| chunk.non_air).sum()
    }

    pub fn set_voxel(&mut self, v: IVec3, voxel: VoxelType) -> bool {
        let key = chunk_of_voxel(v);
        let Some((lx, ly, lz)) = local_coords(key, v) else {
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

    pub fn remove_voxel(&mut self, voxel: IVec3) -> bool {
        self.set_voxel(voxel, VoxelType::Air)
    }

    /// Находит дерево, которому принадлежит стволовой воксель.
    /// Нужно, чтобы считать повреждения конкретного дерева.
    pub fn tree_cell_for_voxel(&self, voxel: IVec3) -> Option<(i32, i32)> {
        for &cell in self.tree_bases.keys() {
            let Some(tree) = tree_for_cell(cell.0, cell.1) else {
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

    /// Полностью удаляет дерево: ствол и крону. Возвращает список
    /// удалённых вокселей и entity маркера, чтобы вызывающий код мог
    /// выдать дроп, заспавнить осколки и убрать маркер из мира.
    pub fn fell_tree(
        &mut self,
        cell: (i32, i32),
    ) -> (Vec<(IVec3, VoxelType)>, Option<Entity>) {
        let Some(tree) = tree_for_cell(cell.0, cell.1) else {
            return (Vec::new(), self.take_tree_marker(cell));
        };

        // Помечаем дерево срубленным, чтобы стриминг не вернул его
        // при перегенерации чанков.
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
                    if world_voxel_at(self, voxel) == kind && self.remove_voxel(voxel) {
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

pub fn world_voxel_at(world: &VoxelWorld, v: IVec3) -> VoxelType {
    let key = chunk_of_voxel(v);
    let Some(chunk) = world.chunks.get(&key) else {
        return VoxelType::Air;
    };
    let Some((x, y, z)) = local_coords(key, v) else {
        return VoxelType::Air;
    };
    chunk.get_local(x, y, z)
}

// Совместимость со старым API: меш теперь локальный, но эта функция оставлена.
pub fn generate_mesh(chunk: &Chunk, world: &VoxelWorld) -> Mesh {
    let mut padded = vec![VoxelType::Air; PAD_VOXELS];
    let min = chunk_min(chunk.key);

    for z in -1..=CHUNK_SIZE_I32 {
        for y in -1..=CHUNK_SIZE_I32 {
            for x in -1..=CHUNK_SIZE_I32 {
                let voxel = if x >= 0
                    && y >= 0
                    && z >= 0
                    && x < CHUNK_SIZE_I32
                    && y < CHUNK_SIZE_I32
                    && z < CHUNK_SIZE_I32
                {
                    chunk.get_local(x, y, z)
                } else {
                    world_voxel_at(world, min + IVec3::new(x, y, z))
                };
                padded[padded_index(x, y, z)] = voxel;
            }
        }
    }

    mesh_from_padded(chunk.key, &padded).unwrap_or_else(|| {
        Mesh::new(
            bevy::render::mesh::PrimitiveTopology::TriangleList,
            default(),
        )
    })
}

pub fn voxel_raycast(
    world: &VoxelWorld,
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
) -> Option<IVec3> {
    let dir = direction.normalize_or_zero();
    if dir == Vec3::ZERO {
        return None;
    }

    let mut current = (origin / VOXEL_SIZE).floor().as_ivec3();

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
        VOXEL_SIZE / dir.x.abs()
    } else {
        f32::INFINITY
    };
    let t_delta_y = if dir.y != 0.0 {
        VOXEL_SIZE / dir.y.abs()
    } else {
        f32::INFINITY
    };
    let t_delta_z = if dir.z != 0.0 {
        VOXEL_SIZE / dir.z.abs()
    } else {
        f32::INFINITY
    };

    let mut t_max_x = if dir.x > 0.0 {
        ((current.x + 1) as f32 * VOXEL_SIZE - origin.x) / dir.x
    } else if dir.x < 0.0 {
        (current.x as f32 * VOXEL_SIZE - origin.x) / dir.x
    } else {
        f32::INFINITY
    };

    let mut t_max_y = if dir.y > 0.0 {
        ((current.y + 1) as f32 * VOXEL_SIZE - origin.y) / dir.y
    } else if dir.y < 0.0 {
        (current.y as f32 * VOXEL_SIZE - origin.y) / dir.y
    } else {
        f32::INFINITY
    };

    let mut t_max_z = if dir.z > 0.0 {
        ((current.z + 1) as f32 * VOXEL_SIZE - origin.z) / dir.z
    } else if dir.z < 0.0 {
        (current.z as f32 * VOXEL_SIZE - origin.z) / dir.z
    } else {
        f32::INFINITY
    };

    let mut distance = 0.0;
    while distance <= max_distance {
        if world_voxel_at(world, current) != VoxelType::Air {
            return Some(current);
        }

        if t_max_x <= t_max_y && t_max_x <= t_max_z {
            if t_max_x > max_distance {
                return None;
            }
            current.x += step_x;
            distance = t_max_x;
            t_max_x += t_delta_x;
        } else if t_max_y <= t_max_z {
            if t_max_y > max_distance {
                return None;
            }
            current.y += step_y;
            distance = t_max_y;
            t_max_y += t_delta_y;
        } else {
            if t_max_z > max_distance {
                return None;
            }
            current.z += step_z;
            distance = t_max_z;
            t_max_z += t_delta_z;
        }
    }

    None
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
