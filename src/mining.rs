use std::collections::{HashMap, HashSet, VecDeque};

use bevy::prelude::*;
use rand::{Rng, RngExt};

use crate::{
    config::{GameConfig, ItemId, SharedConfig, ToolKind, ToolSpec, VoxelType},
    voxel::{VoxelWorld, voxel_raycast, world_voxel_at},
};

const NEIGHBORS: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];

// ============================================================
// КОМПОНЕНТЫ
// ============================================================

#[derive(Component, Clone, Copy, Default)]
pub struct MiningTarget {
    pub voxel: IVec3,
    pub block: Option<VoxelType>,
    pub active: bool,
}

#[derive(Component, Clone, Copy)]
pub struct BlockHealth {
    pub current: f32,
    pub max: f32,
}

impl Default for BlockHealth {
    fn default() -> Self {
        Self {
            current: 0.0,
            max: 1.0,
        }
    }
}

#[derive(Component)]
pub struct MiningOverlay;

#[derive(Component)]
pub struct Debris {
    pub velocity: Vec3,
    pub lifetime: f32,
    pub size: f32,
}

#[derive(Component)]
struct InventorySlot {
    index: usize,
}

#[derive(Component)]
struct InventorySlotText {
    index: usize,
}

#[derive(Component)]
struct EquippedText;

// ============================================================
// РЕСУРСЫ ИНВЕНТАРЯ И ОСКОЛКОВ
// ============================================================

#[derive(Resource)]
pub struct Inventory {
    pub slots: Vec<Option<(ItemId, u32)>>,
    pub selected: usize,
    pub hotbar_slots: usize,
}

impl Inventory {
    pub fn from_config(cfg: &GameConfig) -> Self {
        let slots = vec![None; cfg.inventory.slots];
        let mut inv = Self {
            slots,
            selected: 0,
            hotbar_slots: cfg.inventory.hotbar_slots,
        };

        for starter in &cfg.inventory.starter_items {
            if cfg.items.contains_key(&starter.id) {
                inv.add(&starter.id, starter.count, cfg);
            }
        }

        inv
    }

    pub fn equipped_item(&self) -> Option<&str> {
        if self.selected >= self.hotbar_slots {
            return None;
        }
        self.slots
            .get(self.selected)?
            .as_ref()
            .map(|(id, _)| id.as_str())
    }

    pub fn add(&mut self, item_id: &str, mut count: u32, cfg: &GameConfig) -> u32 {
        if count == 0 {
            return 0;
        }

        let max_stack = cfg.item_max_stack(item_id);

        for slot in self.slots.iter_mut().flatten() {
            if slot.0 == item_id && slot.1 < max_stack {
                let moved = (max_stack - slot.1).min(count);
                slot.1 += moved;
                count -= moved;
                if count == 0 {
                    return 0;
                }
            }
        }

        for slot in &mut self.slots {
            if slot.is_none() {
                let moved = max_stack.min(count);
                *slot = Some((item_id.to_string(), moved));
                count -= moved;
                if count == 0 {
                    return 0;
                }
            }
        }

        count
    }
}

#[derive(Resource, Default)]
struct TreeDamage {
    broken: HashMap<(i32, i32), u32>,
}

#[derive(Resource)]
pub struct DebrisAssets {
    mesh: Handle<Mesh>,
    materials: HashMap<VoxelType, Handle<StandardMaterial>>,
}

// ============================================================
// НАСТРОЙКА (STARTUP)
// ============================================================

fn setup_inventory(mut commands: Commands, cfg: Res<SharedConfig>) {
    commands.insert_resource(Inventory::from_config(&cfg.0));
}

fn setup_mining_overlay(
    mut commands: Commands,
    cfg: Res<SharedConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let size = cfg.0.world.voxel_size * cfg.0.mining.overlay_scale;
    let mesh = meshes.add(Cuboid::new(size, size, size));
    let material = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.9, 0.1, 0.35),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });

    commands.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::default(),
        Visibility::Hidden,
        MiningOverlay,
        MiningTarget::default(),
        BlockHealth::default(),
    ));
}

fn setup_debris_assets(
    mut commands: Commands,
    cfg: Res<SharedConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let mut mats = HashMap::new();

    for &block in cfg.0.voxels.keys() {
        if block == VoxelType::Air {
            continue;
        }
        mats.insert(
            block,
            materials.add(StandardMaterial {
                base_color: cfg.0.voxel_color(block),
                perceptual_roughness: 0.9,
                ..default()
            }),
        );
    }

    commands.insert_resource(DebrisAssets {
        mesh,
        materials: mats,
    });
}

fn setup_inventory_ui(mut commands: Commands, cfg: Res<SharedConfig>) {
    let total_slots = cfg.0.inventory.slots;
    let hotbar_slots = cfg.0.inventory.hotbar_slots.max(1);
    let rows = total_slots.div_ceil(hotbar_slots);

    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            bottom: Val::Px(12.0),
            display: Display::Flex,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|root| {
            root.spawn((
                Text::new("В руке: ..."),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::WHITE),
                // ИСПРАВЛЕНО: инициализация структуры вместо несуществующего new()
                TextLayout { 
                    justify: Justify::Center, 
                    linebreak: LineBreak::WordBoundary 
                },
                EquippedText,
            ));

            root.spawn((
                Node {
                    display: Display::Grid,
                    grid_template_columns: RepeatedGridTrack::px(hotbar_slots as u16, 58.0),
                    grid_template_rows: RepeatedGridTrack::px(rows as u16, 58.0),
                    row_gap: Val::Px(4.0),
                    column_gap: Val::Px(4.0),
                    padding: UiRect::all(Val::Px(6.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.03, 0.03, 0.03, 0.8)),
                BorderColor::all(Color::srgba(0.6, 0.6, 0.6, 0.9)),
            ))
            .with_children(|panel| {
                for index in 0..total_slots {
                    panel
                        .spawn((
                            Node {
                                width: Val::Px(58.0),
                                height: Val::Px(58.0),
                                display: Display::Flex,
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                border: UiRect::all(Val::Px(2.0)),
                                border_radius: BorderRadius::all(Val::Px(4.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.08, 0.08, 0.08, 0.9)),
                            BorderColor::all(Color::srgba(0.35, 0.35, 0.35, 0.9)),
                            InventorySlot { index },
                        ))
                        .with_children(|slot| {
                            slot.spawn((
                                Text::new(""),
                                TextFont {
                                    font_size: FontSize::Px(11.0),
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                                TextLayout { 
                                    justify: Justify::Center, 
                                    linebreak: LineBreak::WordBoundary 
                                },
                                InventorySlotText { index },
                            ));
                        });
                }
            });
        });
}

// ============================================================
// ЭТАП 1: ДОБЫЧА
// ============================================================

fn select_hotbar(keyboard: Res<ButtonInput<KeyCode>>, mut inventory: ResMut<Inventory>) {
    const HOTBAR_KEYS: [KeyCode; 10] = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
        KeyCode::Digit0,
    ];

    for (index, key) in HOTBAR_KEYS.iter().enumerate() {
        if keyboard.just_pressed(*key) {
            inventory.selected = if index >= inventory.hotbar_slots {
                inventory.hotbar_slots
            } else {
                index
            };
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn mine_block(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    shared_cfg: Res<SharedConfig>,
    camera_query: Query<&Transform, (With<Camera3d>, Without<MiningOverlay>)>,
    mut overlay_query: Query<
        (
            &mut MiningTarget,
            &mut BlockHealth,
            &mut Transform,
            &mut Visibility,
            &MeshMaterial3d<StandardMaterial>,
        ),
        (With<MiningOverlay>, Without<Camera3d>),
    >,
    mut world: ResMut<VoxelWorld>,
    mut inventory: ResMut<Inventory>,
    mut tree_damage: ResMut<TreeDamage>,
    debris_assets: Res<DebrisAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>, // ИСПРАВЛЕНО: добавлен дженерик
    mut commands: Commands,
) {
    let cfg = &shared_cfg.0;
    let Ok((mut target, mut health, mut overlay_transform, mut visibility, material_handle)) =
        overlay_query.single_mut()
    else {
        return;
    };
    
    if !mouse.pressed(MouseButton::Left) {
        reset_target(&mut target, &mut visibility);
        return;
    }
    
    let Ok(camera) = camera_query.single() else {
        return;
    };
    
    let origin = camera.translation;
    let direction = camera.forward().as_vec3();
    let Some(hit) = voxel_raycast(&world, cfg, origin, direction) else {
        reset_target(&mut target, &mut visibility);
        return;
    };
    
    let block = world_voxel_at(&world, cfg, hit);
    if block == VoxelType::Air {
        reset_target(&mut target, &mut visibility);
        return;
    }
    
    let equipped = inventory.equipped_item().map(str::to_owned);
    let target_changed = !target.active || target.voxel != hit || target.block != Some(block);
    
    if target_changed {
        target.voxel = hit;
        target.block = Some(block);
        target.active = true;
        health.max = block_max_health(cfg, block);
        health.current = health.max;
        overlay_transform.translation = voxel_center(hit, cfg.world.voxel_size);
        *visibility = Visibility::Visible;
    }
    
    let mult = tool_damage_multiplier(cfg, block, equipped.as_deref());
    health.current -= cfg.mining.damage_per_second * mult * time.delta_secs();
    
    let fraction = if health.max > 0.0 {
        (health.current / health.max).clamp(0.0, 1.0)
    } else {
        0.0
    };
    
    if let Some(mut material) = materials.get_mut(&material_handle.0) {
        material.base_color = Color::srgba(
            1.0,
            0.15 + 0.75 * fraction,
            0.08,
            0.25 + 0.25 * (1.0 - fraction),
        );
    }
    
    if health.current <= 0.0 {
        if let Some(block) = target.block {
            break_cluster(
                &mut world,
                &mut inventory,
                &mut tree_damage,
                &debris_assets,
                &mut commands,
                cfg,
                hit,
                block,
                equipped.as_deref(),
            );
        }
        reset_target(&mut target, &mut visibility);
        health.current = 0.0;
    }
}

fn reset_target(target: &mut MiningTarget, visibility: &mut Visibility) {
    target.active = false;
    target.block = None;
    *visibility = Visibility::Hidden;
}

fn block_max_health(cfg: &GameConfig, block: VoxelType) -> f32 {
    cfg.voxel(block).map(|v| v.hp).unwrap_or(1.0)
}

fn equipped_tool<'a>(cfg: &'a GameConfig, equipped: Option<&str>) -> Option<&'a ToolSpec> {
    equipped
        .and_then(|id| cfg.item(id))
        .and_then(|def| def.tool.as_ref())
}

fn tool_damage_multiplier(cfg: &GameConfig, block: VoxelType, equipped: Option<&str>) -> f32 {
    let Some(voxel_def) = cfg.voxel(block) else {
        return 1.0;
    };
    let Some(tool) = equipped_tool(cfg, equipped) else {
        return 1.0;
    };
    if voxel_def.effective_tool == Some(tool.kind) {
        tool.multiplier
    } else {
        1.0
    }
}

fn voxel_center(voxel: IVec3, voxel_size: f32) -> Vec3 {
    (voxel.as_vec3() + Vec3::splat(0.5)) * voxel_size
}

// ============================================================
// ЭТАП 2: ПОИСК КЛАСТЕРА (BFS)
// ============================================================

pub fn find_cluster(
    world: &VoxelWorld,
    cfg: &GameConfig,
    start: IVec3,
    block: VoxelType,
    max_blocks: usize,
) -> Vec<IVec3> { // ИСПРАВЛЕНО: добавлен дженерик Vec<IVec3>
    if block == VoxelType::Air || max_blocks == 0 {
        return Vec::new();
    }
    if world_voxel_at(world, cfg, start) != block {
        return Vec::new();
    }
    
    let mut visited = HashSet::with_capacity(max_blocks * 2);
    let mut queue = VecDeque::with_capacity(max_blocks * 2);
    let mut cluster = Vec::with_capacity(max_blocks);
    
    visited.insert(start);
    queue.push_back(start);
    
    while let Some(voxel) = queue.pop_front() {
        cluster.push(voxel);
        if cluster.len() >= max_blocks {
            break;
        }
        for offset in NEIGHBORS {
            let neighbor = voxel + offset;
            if visited.insert(neighbor) && world_voxel_at(world, cfg, neighbor) == block {
                queue.push_back(neighbor);
            }
        }
    }
    cluster
}

#[allow(clippy::too_many_arguments)]
fn break_cluster(
    world: &mut VoxelWorld,
    inventory: &mut Inventory,
    tree_damage: &mut TreeDamage,
    debris_assets: &DebrisAssets,
    commands: &mut Commands,
    cfg: &GameConfig,
    start: IVec3,
    block: VoxelType,
    equipped: Option<&str>,
) {
    let tool_kind = equipped_tool(cfg, equipped).map(|t| t.kind);
    let use_axe = tool_kind == Some(ToolKind::Axe);
    
    let max_blocks = match (block, tool_kind) {
        (VoxelType::Wood, Some(ToolKind::Axe)) => cfg.mining.axe_cluster_size,
        (VoxelType::Grass | VoxelType::Dirt, Some(ToolKind::Shovel)) => {
            cfg.mining.shovel_cluster_size
        }
        _ => cfg.mining.default_cluster_size,
    };
    
    let cluster = find_cluster(world, cfg, start, block, max_blocks);
    let mut rng = rand::rng();
    let mut broke_target = false;
    let mut damaged_trees = HashSet::new();
    
    for voxel in cluster {
        if world_voxel_at(world, cfg, voxel) != block {
            continue;
        }
        let tree_cell = if block == VoxelType::Wood {
            world.tree_cell_for_voxel(cfg, voxel)
        } else {
            None
        };
        
        if !world.remove_voxel(cfg, voxel) {
            continue;
        }
        if voxel == start {
            broke_target = true;
        }
        spawn_debris(commands, debris_assets, cfg, voxel, block, &mut rng);
        
        if let Some(cell) = tree_cell {
            damaged_trees.insert(cell);
        }
    }
    
    if broke_target {
        if let Some(item_id) = block_drop(cfg, block, equipped) {
            inventory.add(item_id, 1, cfg);
        }
    }
    
    for cell in damaged_trees {
        let should_fell = if use_axe {
            true
        } else {
            let broken = tree_damage.broken.entry(cell).or_insert(0);
            *broken += 1;
            *broken >= cfg.mining.tree_hits_without_axe
        };
        
        if should_fell {
            fell_tree(
                world,
                tree_damage,
                debris_assets,
                commands,
                cfg,
                cell,
                &mut rng,
            );
        }
    }
}

fn fell_tree(
    world: &mut VoxelWorld,
    tree_damage: &mut TreeDamage,
    debris_assets: &DebrisAssets,
    commands: &mut Commands,
    cfg: &GameConfig,
    cell: (i32, i32),
    rng: &mut impl Rng, // ИСПРАВЛЕНО: Rng вместо RngExt
) {
    let (removed, marker) = world.fell_tree(cfg, cell);
    if let Some(entity) = marker {
        commands.entity(entity).despawn();
    }
    tree_damage.broken.remove(&cell);
    if removed.is_empty() {
        return;
    }
    spawn_tree_crumble_debris(commands, debris_assets, cfg, &removed, rng);
}

fn block_drop<'a>(
    cfg: &'a GameConfig,
    block: VoxelType,
    equipped: Option<&str>,
) -> Option<&'a str> {
    let voxel_def = cfg.voxel(block)?;
    let has_effective_tool = equipped_tool(cfg, equipped)
        .is_some_and(|t| voxel_def.effective_tool == Some(t.kind));
    
    if has_effective_tool {
        voxel_def
            .drop_with_tool
            .as_deref()
            .or(voxel_def.drop_default.as_deref())
    } else {
        voxel_def.drop_default.as_deref()
    }
}

fn spawn_tree_crumble_debris(
    commands: &mut Commands,
    assets: &DebrisAssets,
    cfg: &GameConfig,
    removed: &[(IVec3, VoxelType)],
    rng: &mut impl Rng, // ИСПРАВЛЕНО: Rng вместо RngExt
) {
    let mut budget = cfg.mining.tree_crumble_budget;
    for &(voxel, block) in removed {
        if budget == 0 {
            break;
        }
        let chance = match block {
            VoxelType::Wood => cfg.mining.tree_wood_debris_chance,
            VoxelType::Leaves => cfg.mining.tree_leaves_debris_chance,
            _ => 0.1,
        };
        if !rng.random_bool(chance) {
            continue;
        }
        let pieces = if block == VoxelType::Wood { 2 } else { 1 };
        spawn_debris_pieces(commands, assets, cfg, voxel, block, pieces, rng);
        budget -= 1;
    }
}

// ============================================================
// ЭТАП 3: ИНВЕНТАРЬ (UI)
// ============================================================

fn update_inventory_ui(
    inventory: Res<Inventory>, // ИСПРАВЛЕНО: добавлен дженерик
    shared_cfg: Res<SharedConfig>, // ИСПРАВЛЕНО: добавлен дженерик
    mut texts: Query<
        (
            &mut Text,
            &mut TextColor,
            Option<&InventorySlotText>,
            Option<&EquippedText>,
        ),
        Or<(With<InventorySlotText>, With<EquippedText>)>, // ИСПРАВЛЕНО: добавлены дженерики
    >,
    mut slot_borders: Query<(&InventorySlot, &mut BorderColor)>,
) {
    let cfg = &shared_cfg.0;
    for (mut text, mut color, slot_text, equipped) in &mut texts {
        if let Some(slot_text) = slot_text {
            let index = slot_text.index;
            let (label, empty) = match inventory.slots.get(index).and_then(|s| s.as_ref()) {
                Some((item_id, count)) => {
                    let display = cfg
                        .item(item_id)
                        .map(|d| d.name.as_str())
                        .unwrap_or(item_id.as_str());
                    let label = if *count > 1 {
                        format!("{display}\n{count}")
                    } else {
                        display.to_string()
                    };
                    (label, false)
                }
                None => {
                    let label = if index < inventory.hotbar_slots {
                        (index + 1).to_string()
                    } else {
                        String::new()
                    };
                    (label, true)
                }
            };
            *text = Text::new(label);
            *color = if empty {
                TextColor(Color::srgba(1.0, 1.0, 1.0, 0.35))
            } else {
                TextColor(Color::WHITE)
            };
        } else if equipped.is_some() {
            let hand = match inventory.equipped_item() {
                Some(id) => cfg.item(id).map(|d| d.name.as_str()).unwrap_or(id),
                None => "рука",
            };
            *text = Text::new(format!("В руке: {hand}    [1-9] слот · [0] рука"));
            *color = TextColor(Color::WHITE);
        }
    }
    
    for (slot, mut border) in &mut slot_borders {
        let selected = inventory.selected == slot.index;
        *border = BorderColor::all(if selected {
            Color::srgb(1.0, 0.8, 0.2)
        } else {
            Color::srgba(0.35, 0.35, 0.35, 0.9)
        });
    }
}

// ============================================================
// ЭТАП 4: ОСКОЛКИ
// ============================================================

fn spawn_debris(
    commands: &mut Commands,
    assets: &DebrisAssets,
    cfg: &GameConfig,
    voxel: IVec3,
    block: VoxelType,
    rng: &mut impl Rng, // ИСПРАВЛЕНО: Rng вместо RngExt
) {
    let Some(voxel_def) = cfg.voxel(block) else {
        return;
    };
    let [c_min, c_max] = voxel_def.debris.count;
    if c_max == 0 {
        return;
    }
    let count = rng.random_range(c_min..=c_max);
    spawn_debris_pieces(commands, assets, cfg, voxel, block, count, rng);
}

fn spawn_debris_pieces(
    commands: &mut Commands,
    assets: &DebrisAssets,
    cfg: &GameConfig,
    voxel: IVec3,
    block: VoxelType,
    count: usize,
    rng: &mut impl Rng, // ИСПРАВЛЕНО: Rng вместо RngExt
) {
    let Some(material) = assets.materials.get(&block).cloned() else {
        return;
    };
    let Some(voxel_def) = cfg.voxel(block) else {
        return;
    };
    let [s_min, s_max] = voxel_def.debris.size;
    let [l_min, l_max] = voxel_def.debris.lifetime;
    let center = voxel_center(voxel, cfg.world.voxel_size);
    
    for _ in 0..count {
        let size: f32 = rng.random_range(s_min..=s_max);
        let lifetime: f32 = rng.random_range(l_min..=l_max);
        let offset = Vec3::new(
            rng.random_range(-0.35..0.35),
            rng.random_range(-0.35..0.35),
            rng.random_range(-0.35..0.35),
        ) * cfg.world.voxel_size;
        let velocity = Vec3::new(
            rng.random_range(-0.6..0.6),
            rng.random_range(0.5..1.2),
            rng.random_range(-0.6..0.6),
        );
        let rotation = Quat::from_euler(
            EulerRot::XYZ,
            rng.random_range(0.0..std::f32::consts::TAU),
            rng.random_range(0.0..std::f32::consts::TAU),
            rng.random_range(0.0..std::f32::consts::TAU),
        );
        commands.spawn((
            Mesh3d(assets.mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(center + offset)
                .with_rotation(rotation)
                .with_scale(Vec3::splat(size)),
            Visibility::default(),
            Debris {
                velocity,
                lifetime,
                size,
            },
        ));
    }
}

fn update_debris(
    time: Res<Time>, // ИСПРАВЛЕНО: добавлен дженерик
    shared_cfg: Res<SharedConfig>, // ИСПРАВЛЕНО: добавлен дженерик
    mut commands: Commands,
    mut query: Query<(Entity, &mut Transform, &mut Debris)>,
) {
    let dt = time.delta_secs();
    let gravity = shared_cfg.0.mining.debris_gravity;
    let fade_time = shared_cfg.0.mining.debris_fade_time;
    
    for (entity, mut transform, mut debris) in &mut query {
        debris.lifetime -= dt;
        if debris.lifetime <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        debris.velocity.y -= gravity * dt;
        transform.translation += debris.velocity * dt;
        transform.rotate_local_x(4.0 * dt);
        transform.rotate_local_y(3.0 * dt);
        
        let fade = (debris.lifetime / fade_time).clamp(0.0, 1.0);
        transform.scale = Vec3::splat(debris.size * fade);
    }
}

// ============================================================
// ПЛАГИН
// ============================================================

pub struct MiningPlugin;

impl Plugin for MiningPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TreeDamage>() // ИСПРАВЛЕНО: синтаксис инициализации ресурса
            .add_systems(PreStartup, setup_inventory)
            .add_systems(
                Startup,
                (
                    setup_mining_overlay,
                    setup_debris_assets,
                    setup_inventory_ui,
                ),
            )
            .add_systems(
                Update,
                (select_hotbar, mine_block, update_debris, update_inventory_ui),
            );
    }
}