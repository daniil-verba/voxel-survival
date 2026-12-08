use std::collections::{HashMap, HashSet, VecDeque};

use bevy::{input::mouse::MouseWheel, prelude::*};
use rand::{Rng, RngExt};

use crate::{
    building::BuildingState,
    config::{GameConfig, ItemId, SharedConfig, ToolKind, ToolSpec, VoxelType},
    crafting::CraftingState,
    game_menu::PauseState,
    i18n::{Localization, item_name},
    mobs::MobAim,
    voxel::{VoxelWorld, voxel_raycast, world_voxel_at},
};

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct MiningSet;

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

// ============================================================
// РЕСУРСЫ ИНВЕНТАРЯ И ОСКОЛКОВ
// ============================================================

#[derive(Clone, Debug)]
pub struct ItemStack {
    pub id: ItemId,
    pub count: u32,
    /// Seconds this stack has been in the inventory. Food spoils with age.
    pub age: f32,
}

#[derive(Resource, Clone)]
pub struct Inventory {
    pub slots: Vec<Option<ItemStack>>,
    pub selected: usize,
    pub hotbar_slots: usize,
    pub page: usize,
}

impl Inventory {
    pub fn from_config(cfg: &GameConfig) -> Self {
        let slots = vec![None; cfg.inventory.slots];
        let mut inv = Self {
            slots,
            selected: 0,
            hotbar_slots: cfg.inventory.hotbar_slots,
            page: 0,
        };

        for starter in &cfg.inventory.starter_items {
            if cfg.items.contains_key(&starter.id) {
                inv.add(&starter.id, starter.count, cfg);
            }
        }

        inv
    }

    pub fn equipped_item(&self) -> Option<&str> {
        self.slots
            .get(self.selected)?
            .as_ref()
            .map(|stack| stack.id.as_str())
    }

    pub fn selected_stack(&self) -> Option<&ItemStack> {
        self.slots.get(self.selected)?.as_ref()
    }

    /// Number of one-row pages needed to show the whole inventory.
    pub fn page_count(&self) -> usize {
        let hotbar = self.hotbar_slots.max(1);
        self.slots.len().div_ceil(hotbar).max(1)
    }

    /// Inventory index shown in a hotbar slot of the current page.
    pub fn visible_slot(&self, visible: usize) -> usize {
        self.page * self.hotbar_slots.max(1) + visible
    }

    /// Select a slot by its position on the current page. `0` is the hand.
    pub fn select_visible(&mut self, visible: usize) {
        let index = self.visible_slot(visible);
        self.selected = if index < self.slots.len() {
            index
        } else {
            self.slots.len()
        };
    }

    pub fn clear_selection(&mut self) {
        self.selected = self.slots.len();
    }

    pub fn cycle_page(&mut self, delta: isize) {
        let pages = self.page_count();
        if pages <= 1 {
            return;
        }
        self.page = (self.page as isize + delta).rem_euclid(pages as isize) as usize;
    }

    pub fn add(&mut self, item_id: &str, mut count: u32, cfg: &GameConfig) -> u32 {
        if count == 0 {
            return 0;
        }

        let max_stack = cfg.item_max_stack(item_id);
        let is_food = cfg.food(item_id).is_some();

        // Food stacks keep their own age, so fresh and old food never merge.
        if !is_food {
            for stack in self.slots.iter_mut().flatten() {
                if stack.id == item_id && stack.count < max_stack {
                    let moved = (max_stack - stack.count).min(count);
                    stack.count += moved;
                    count -= moved;
                    if count == 0 {
                        return 0;
                    }
                }
            }
        }

        for slot in &mut self.slots {
            if slot.is_none() {
                let moved = max_stack.min(count);
                *slot = Some(ItemStack {
                    id: item_id.to_string(),
                    count: moved,
                    age: 0.0,
                });
                count -= moved;
                if count == 0 {
                    return 0;
                }
            }
        }

        count
    }

    pub fn count_item(&self, item_id: &str) -> u32 {
        self.slots
            .iter()
            .flatten()
            .filter(|stack| stack.id == item_id)
            .map(|stack| stack.count)
            .sum()
    }

    pub fn can_add_all(&self, items: &[(ItemId, u32)], cfg: &GameConfig) -> bool {
        let mut copy = self.clone();
        for (item_id, count) in items {
            if copy.add(item_id, *count, cfg) != 0 {
                return false;
            }
        }
        true
    }

    pub fn remove_item(&mut self, item_id: &str, mut count: u32) -> bool {
        if count == 0 {
            return true;
        }
        if self.count_item(item_id) < count {
            return false;
        }

        for slot in &mut self.slots {
            let Some(stack) = slot else {
                continue;
            };
            if stack.id != item_id {
                continue;
            }

            let removed = stack.count.min(count);
            stack.count -= removed;
            count -= removed;
            if stack.count == 0 {
                *slot = None;
            }
            if count == 0 {
                return true;
            }
        }

        false
    }

    /// Забирает предмет из выбранного слота (используется строительством).
    pub fn take_selected(&mut self, count: u32) -> Option<ItemId> {
        let slot = self.slots.get_mut(self.selected)?;
        let stack = slot.as_mut()?;
        if stack.count < count {
            return None;
        }

        stack.count -= count;
        let item_id = stack.id.clone();
        if stack.count == 0 {
            *slot = None;
        }
        Some(item_id)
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
    let hotbar_slots = cfg.0.inventory.hotbar_slots.max(1);
    // Wide enough for the longer Russian item names without breaking words
    // in the middle; English labels also gain some breathing room.
    let slot_size = 50.0;

    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            bottom: Val::Px(8.0),
            display: Display::Flex,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(3.0),
            ..default()
        })
        .with_children(|root| {
            root.spawn((
                Node {
                    display: Display::Grid,
                    grid_template_columns: RepeatedGridTrack::px(hotbar_slots as u16, slot_size),
                    grid_template_rows: RepeatedGridTrack::px(1, slot_size),
                    row_gap: Val::Px(3.0),
                    column_gap: Val::Px(3.0),
                    padding: UiRect::all(Val::Px(4.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.047, 0.04, 0.88)),
                BorderColor::all(Color::srgba(0.85, 0.72, 0.50, 0.42)),
                BoxShadow::new(
                    Color::srgba(0.0, 0.0, 0.0, 0.45),
                    Val::Px(0.0),
                    Val::Px(3.0),
                    Val::Px(0.0),
                    Val::Px(8.0),
                ),
            ))
            .with_children(|panel| {
                for index in 0..hotbar_slots {
                    panel
                        .spawn((
                            Node {
                                width: Val::Px(slot_size),
                                height: Val::Px(slot_size),
                                display: Display::Flex,
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                border: UiRect::all(Val::Px(1.0)),
                                border_radius: BorderRadius::all(Val::Px(1.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.08, 0.07, 0.06, 0.92)),
                            BorderColor::all(Color::srgba(0.32, 0.28, 0.22, 0.9)),
                            InventorySlot { index },
                        ))
                        .with_children(|slot| {
                            slot.spawn((
                                Text::new(""),
                                TextFont {
                                    font_size: FontSize::Px(8.0),
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                                TextLayout {
                                    justify: Justify::Center,
                                    linebreak: LineBreak::WordOrCharacter,
                                },
                                TextShadow {
                                    offset: Vec2::new(1.0, 1.0),
                                    color: Color::srgba(0.0, 0.0, 0.0, 0.8),
                                },
                                Node {
                                    width: Val::Percent(100.0),
                                    ..default()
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

fn select_hotbar(
    crafting: Res<crate::crafting::CraftingState>,
    pause: Res<PauseState>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut inventory: ResMut<Inventory>,
) {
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

    if crafting.is_menu_open() || pause.open {
        return;
    }

    for (index, key) in HOTBAR_KEYS.iter().enumerate() {
        if keyboard.just_pressed(*key) {
            if index == 9 {
                inventory.clear_selection();
            } else if index < inventory.hotbar_slots {
                inventory.select_visible(index);
            }
        }
    }
}

fn scroll_hotbar(
    crafting: Res<CraftingState>,
    pause: Res<PauseState>,
    mut wheel: MessageReader<MouseWheel>,
    mut inventory: ResMut<Inventory>,
) {
    let blocked = crafting.is_menu_open() || pause.open;
    let mut delta = 0isize;
    for event in wheel.read() {
        if blocked {
            continue;
        }
        if event.y > 0.0 {
            delta -= 1;
        } else if event.y < 0.0 {
            delta += 1;
        }
    }
    if delta != 0 {
        inventory.cycle_page(delta);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn mine_block(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    shared_cfg: Res<SharedConfig>,
    pause: Res<PauseState>,
    mob_aim: Res<MobAim>,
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
    mut building: ResMut<BuildingState>,
    crafting: Res<CraftingState>,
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

    if !mouse.pressed(MouseButton::Left) || pause.open {
        reset_target(&mut target, &mut visibility);
        return;
    }

    // Animals under the crosshair take priority over the block behind them.
    if mob_aim.blocks_mining {
        reset_target(&mut target, &mut visibility);
        return;
    }

    // После мирового крафта клик не должен в ту же секунду начинать добычу.
    if crafting.blocks_mining() {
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

    let dps = damage_per_second(cfg, block, equipped.as_deref());
    health.current -= dps * time.delta_secs();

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
            if building.has_structure_at(hit) {
                break_structure(
                    &mut world,
                    &mut inventory,
                    &debris_assets,
                    &mut commands,
                    cfg,
                    &mut building,
                    hit,
                );
            } else {
                break_cluster(
                    &mut world,
                    &mut inventory,
                    &building,
                    &mut tree_damage,
                    &debris_assets,
                    &mut commands,
                    cfg,
                    hit,
                    block,
                    equipped.as_deref(),
                );
            }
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

/// HP/сек для конкретного предмета.
/// База: `tool.damage_per_second` (если задан) иначе `mining.damage_per_second`.
/// Если предмет «эффективен» для блока — накладывается `tool.multiplier`.
fn damage_per_second(cfg: &GameConfig, block: VoxelType, equipped: Option<&str>) -> f32 {
    let base = cfg.mining.damage_per_second;
    let Some(tool) = equipped_tool(cfg, equipped) else {
        return base;
    };
    let item_base = tool.damage_per_second.unwrap_or(base);
    let Some(voxel_def) = cfg.voxel(block) else {
        return item_base;
    };
    if voxel_def.effective_tool == Some(tool.kind) {
        item_base * tool.multiplier
    } else {
        item_base
    }
}

/// Сколько вокселей предмет ломает за один удар.
/// Приоритет: `tool.cluster_size` → размер по типу инструмента → общий дефолт.
fn cluster_size_for(cfg: &GameConfig, block: VoxelType, equipped: Option<&str>) -> usize {
    let Some(tool) = equipped_tool(cfg, equipped) else {
        return cfg.mining.default_cluster_size;
    };
    if let Some(cs) = tool.cluster_size {
        return cs;
    }
    match (block, tool.kind) {
        (VoxelType::Wood | VoxelType::HewnWood | VoxelType::Workbench, ToolKind::Axe) => {
            cfg.mining.axe_cluster_size
        }
        (
            VoxelType::Grass | VoxelType::Dirt | VoxelType::Ash | VoxelType::BloodMoss,
            ToolKind::Shovel,
        ) => cfg.mining.shovel_cluster_size,
        _ => cfg.mining.default_cluster_size,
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
    building: &BuildingState,
    start: IVec3,
    block: VoxelType,
    max_blocks: usize,
) -> Vec<IVec3> {
    // ИСПРАВЛЕНО: добавлен дженерик Vec<IVec3>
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
            // Поставленные игроком постройки не должны попадать в обычный кластер:
            // у них своя логика снятия и возврата предмета.
            if visited.insert(neighbor)
                && !building.has_structure_at(neighbor)
                && world_voxel_at(world, cfg, neighbor) == block
            {
                queue.push_back(neighbor);
            }
        }
    }
    cluster
}

/// Снимает установленную постройку целиком и возвращает один предмет-основание.
/// Это не даёт превращать один поставленный блок в десятки блоков при добыче.
#[allow(clippy::too_many_arguments)]
fn break_structure(
    world: &mut VoxelWorld,
    inventory: &mut Inventory,
    debris_assets: &DebrisAssets,
    commands: &mut Commands,
    cfg: &GameConfig,
    building: &mut BuildingState,
    hit: IVec3,
) {
    let Some(structure) = building.take_structure_at(hit) else {
        return;
    };

    let mut rng = rand::rng();
    let mut broke_target = false;

    for y in 0..structure.size.y {
        for x in 0..structure.size.x {
            for z in 0..structure.size.z {
                let voxel = structure.base + IVec3::new(x, y, z);
                if world_voxel_at(world, cfg, voxel) != structure.voxel {
                    continue;
                }
                if !world.remove_voxel(cfg, voxel) {
                    continue;
                }
                if voxel == hit {
                    broke_target = true;
                }
                spawn_debris(
                    commands,
                    debris_assets,
                    cfg,
                    voxel,
                    structure.voxel,
                    &mut rng,
                );
            }
        }
    }

    if broke_target && structure.item_count > 0 {
        inventory.add(&structure.item_id, structure.item_count, cfg);
    }
}

#[allow(clippy::too_many_arguments)]
fn break_cluster(
    world: &mut VoxelWorld,
    inventory: &mut Inventory,
    building: &BuildingState,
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
    let max_blocks = cluster_size_for(cfg, block, equipped);

    let cluster = find_cluster(world, cfg, building, start, block, max_blocks);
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
    let has_effective_tool =
        equipped_tool(cfg, equipped).is_some_and(|t| voxel_def.effective_tool == Some(t.kind));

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
    rng: &mut impl Rng,
) {
    let mut budget = cfg.mining.tree_crumble_budget;
    for &(voxel, block) in removed {
        if budget == 0 {
            break;
        }
        let chance = match block {
            VoxelType::Wood => cfg.mining.tree_wood_debris_chance,
            VoxelType::Leaves | VoxelType::BloodLeaves => cfg.mining.tree_leaves_debris_chance,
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
    inventory: Res<Inventory>,
    shared_cfg: Res<SharedConfig>,
    localization: Res<Localization>,
    mut texts: Query<(&InventorySlotText, &mut Text, &mut TextColor)>,
    mut slot_borders: Query<(&InventorySlot, &mut BorderColor, &mut BackgroundColor)>,
) {
    let cfg = &shared_cfg.0;
    for (slot_text, mut text, mut color) in &mut texts {
        let index = inventory.visible_slot(slot_text.index);
        let (label, empty) = match inventory.slots.get(index).and_then(|s| s.as_ref()) {
            Some(stack) => {
                let authored = cfg
                    .item(&stack.id)
                    .map(|d| d.name.as_str())
                    .unwrap_or(stack.id.as_str());
                let display = item_name(localization.language, &stack.id, authored);
                let freshness = cfg
                    .spoil_seconds(&stack.id)
                    .map(|seconds| (1.0 - stack.age / seconds).clamp(0.0, 1.0) * 100.0);
                let label = match (stack.count > 1, freshness) {
                    (true, Some(percent)) => {
                        format!("{display}\n{} x {percent:.0}%", stack.count)
                    }
                    (false, Some(percent)) => format!("{display}\n{percent:.0}%"),
                    (true, None) => format!("{display}\n{}", stack.count),
                    (false, None) => display.to_string(),
                };
                (label, false)
            }
            None => {
                let label = if index < inventory.slots.len() {
                    (slot_text.index + 1).to_string()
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
    }

    for (slot, mut border, mut background) in &mut slot_borders {
        let index = inventory.visible_slot(slot.index);
        let selected = inventory.selected == index;
        *border = BorderColor::all(if selected {
            Color::srgb(1.0, 0.78, 0.28)
        } else {
            Color::srgba(0.32, 0.28, 0.22, 0.9)
        });
        let new_background = if selected {
            Color::srgba(0.16, 0.13, 0.08, 0.95)
        } else {
            Color::srgba(0.08, 0.07, 0.06, 0.92)
        };
        if background.0 != new_background {
            background.0 = new_background;
        }
    }
}

// ============================================================
// ЭТАП 4: ОСКОЛКИ
// ============================================================

pub fn spawn_debris(
    commands: &mut Commands,
    assets: &DebrisAssets,
    cfg: &GameConfig,
    voxel: IVec3,
    block: VoxelType,
    rng: &mut impl Rng,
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
    time: Res<Time>,
    shared_cfg: Res<SharedConfig>,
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
            .configure_sets(Update, MiningSet)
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
                (
                    scroll_hotbar,
                    select_hotbar,
                    mine_block.in_set(MiningSet),
                    update_debris,
                    update_inventory_ui,
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn food_stacks_keep_their_own_age() {
        let cfg = GameConfig::load("assets/config.toml");
        let mut inventory = Inventory {
            slots: vec![None; cfg.inventory.slots],
            selected: 0,
            hotbar_slots: cfg.inventory.hotbar_slots,
            page: 0,
        };

        inventory.add("raw_meat", 1, &cfg);
        inventory.add("raw_meat", 1, &cfg);
        let food_slots: Vec<_> = inventory.slots.iter().flatten().collect();
        assert_eq!(food_slots.len(), 2);
        assert_eq!(food_slots[0].age, 0.0);

        inventory.slots[0].as_mut().unwrap().age = 12.0;
        inventory.add("raw_meat", 1, &cfg);
        assert_eq!(inventory.slots[0].as_ref().unwrap().age, 12.0);
        assert_eq!(inventory.slots[1].as_ref().unwrap().age, 0.0);
    }

    #[test]
    fn hotbar_pages_cover_the_whole_inventory() {
        let cfg = GameConfig::load("assets/config.toml");
        let mut inventory = Inventory {
            slots: vec![None; cfg.inventory.slots],
            selected: 0,
            hotbar_slots: cfg.inventory.hotbar_slots,
            page: 0,
        };

        assert_eq!(
            inventory.page_count(),
            cfg.inventory.slots.div_ceil(cfg.inventory.hotbar_slots)
        );
        assert_eq!(inventory.visible_slot(0), 0);

        inventory.cycle_page(1);
        assert_eq!(inventory.page, 1);
        assert_eq!(inventory.visible_slot(0), cfg.inventory.hotbar_slots);

        inventory.select_visible(2);
        assert_eq!(
            inventory.selected,
            cfg.inventory.hotbar_slots + 2,
            "number keys select slots on the visible page"
        );

        inventory.clear_selection();
        assert_eq!(inventory.selected, inventory.slots.len());

        inventory.cycle_page(-2);
        assert_eq!(inventory.page, inventory.page_count() - 1);
    }
}
