// ============================================================
// ПРОДВИНУТОЕ РАЗРУШЕНИЕ БЛОКОВ
// ============================================================
//
// Этап 1: удержание ЛКМ -> MiningTarget + BlockHealth -> прогресс.
// Этап 2: HP <= 0 -> BFS по вокселям того же типа -> кластер до 10 блоков.
// Этап 3: удалённые блоки -> Inventory + дроп Sapling с Leaves.
// Этап 4: удалённые блоки -> Debris (микро-кубы с гравитацией и lifetime).
//
// Важно: в этой игре блок — не ECS-сущность, а ячейка в Chunk. Поэтому
// MiningTarget/BlockHealth живут на одном служебном entity (overlay),
// а не на каждом блоке мира.

use std::collections::{HashMap, HashSet, VecDeque};

use bevy::prelude::*;
use rand::RngExt;

use crate::voxel::{VOXEL_SIZE, VoxelType, VoxelWorld, voxel_color, voxel_raycast, world_voxel_at};

// ============================================================
// НАСТРОЙКИ
// ============================================================

// Мир отмасштабирован: 1 воксель = 0.1 юнита, поэтому «земная» гравитация
// 9.8 юнита/с² выглядела бы как падение на десятки блоков за секунду.
const DEBRIS_GRAVITY: f32 = 2.5;
const DEBRIS_FADE_TIME: f32 = 0.25;
const OVERLAY_SCALE: f32 = 1.04;

pub const INVENTORY_SLOTS: usize = 27;
const HOTBAR_SLOTS: usize = 9;
const HAND_SLOT: usize = HOTBAR_SLOTS;
const MAX_STACK: u32 = 64;

const NEIGHBORS: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];

#[derive(Resource)]
pub struct MiningConfig {
    /// Урон в секунду, пока ЛКМ зажата и курсор на блоке.
    pub damage_per_second: f32,
    /// Максимальная дистанция добычи.
    pub max_distance: f32,
    /// Максимум блоков, которые вырываются за один «удар».
    pub max_cluster_size: usize,
}

impl Default for MiningConfig {
    fn default() -> Self {
        Self {
            damage_per_second: 2.0,
            max_distance: 5.0,
            max_cluster_size: 10,
        }
    }
}

// ============================================================
// КОМПОНЕНТЫ
// ============================================================

/// Текущая цель добычи. Компонент висит на overlay-сущности,
/// потому что сами блоки не являются ECS-сущностями.
#[derive(Component, Clone, Copy, Default)]
pub struct MiningTarget {
    pub voxel: IVec3,
    pub block: Option<VoxelType>,
    pub active: bool,
}

/// Здоровье текущего блока. Живёт на той же overlay-сущности.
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

/// Маркер служебного куба, который подсвечивает текущий блок.
#[derive(Component)]
pub struct MiningOverlay;

/// Осколок, вылетающий из разрушенного блока.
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
// ПРЕДМЕТЫ И ИНВЕНТАРЬ
// ============================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Item {
    // Ресурсы
    Log,
    Dirt,
    Stone,
    Sand,
    Copper,

    // Инструменты
    WoodenAxe,
    StoneAxe,
    WoodenPickaxe,
    StonePickaxe,
    WoodenShovel,
    StoneShovel,

    // Еда
    RawMeat,
    CookedMeat,
    RottenMeat,
    Berry,

    // Строительство
    Plank,
    Stick,
}

impl Item {
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Log => "Log",
            Self::Dirt => "Dirt",
            Self::Stone => "Stone",
            Self::Sand => "Sand",
            Self::Copper => "Copper",
            Self::WoodenAxe => "Wood Axe",
            Self::StoneAxe => "Stone Axe",
            Self::WoodenPickaxe => "Wood Pickaxe",
            Self::StonePickaxe => "Stone Pickaxe",
            Self::WoodenShovel => "Wood Shovel",
            Self::StoneShovel => "Stone Shovel",
            Self::RawMeat => "Raw meat",
            Self::CookedMeat => "Cook meat",
            Self::RottenMeat => "Rotten meat",
            Self::Berry => "Berry",
            Self::Plank => "Plank",
            Self::Stick => "Stick",
        }
    }

    pub const fn is_axe(self) -> bool {
        matches!(self, Self::WoodenAxe | Self::StoneAxe)
    }

    pub const fn is_pickaxe(self) -> bool {
        matches!(self, Self::WoodenPickaxe | Self::StonePickaxe)
    }

    pub const fn is_shovel(self) -> bool {
        matches!(self, Self::WoodenShovel | Self::StoneShovel)
    }

    pub const fn max_stack(self) -> u32 {
        if self.is_axe() || self.is_pickaxe() || self.is_shovel() {
            1
        } else {
            MAX_STACK
        }
    }
}

#[derive(Resource)]
pub struct Inventory {
    pub slots: [Option<(Item, u32)>; INVENTORY_SLOTS],
    /// 0..8 — слот хотбара, 9 — пустая рука.
    pub selected: usize,
}

impl Default for Inventory {
    fn default() -> Self {
        let mut slots: [Option<(Item, u32)>; INVENTORY_SLOTS] = std::array::from_fn(|_| None);

        // Временный стартовый набор, пока нет крафта: иначе топорный
        // путь разрушения дерева невозможно проверить в игре.
        slots[0] = Some((Item::WoodenAxe, 1));
        slots[1] = Some((Item::WoodenPickaxe, 1));
        slots[2] = Some((Item::WoodenShovel, 1));

        Self { slots, selected: 0 }
    }
}

impl Inventory {
    pub fn equipped_item(&self) -> Option<Item> {
        if self.selected >= HAND_SLOT {
            return None;
        }

        self.slots[self.selected].map(|(item, _)| item)
    }

    /// Добавляет предметы, сначала дозаполняя существующие стопки.
    /// Возвращает остаток, если инвентарь переполнен.
    pub fn add(&mut self, item: Item, mut count: u32) -> u32 {
        if count == 0 {
            return 0;
        }

        let max_stack = item.max_stack();

        for slot in self.slots.iter_mut().flatten() {
            if slot.0 == item && slot.1 < max_stack {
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
                *slot = Some((item, moved));
                count -= moved;

                if count == 0 {
                    return 0;
                }
            }
        }

        count
    }
}

/// Сколько стволовых блоков каждого дерева уже сломано.
/// После второго куска дерево рассыпается целиком.
#[derive(Resource, Default)]
struct TreeDamage {
    broken: HashMap<(i32, i32), u32>,
}

/// Общие ассеты для осколков: один unit-cube mesh и по материалу на тип.
#[derive(Resource)]
pub struct DebrisAssets {
    mesh: Handle<Mesh>,
    materials: HashMap<VoxelType, Handle<StandardMaterial>>,
}

// ============================================================
// НАСТРОЙКА
// ============================================================

fn setup_mining_overlay(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(Cuboid::new(
        VOXEL_SIZE * OVERLAY_SCALE,
        VOXEL_SIZE * OVERLAY_SCALE,
        VOXEL_SIZE * OVERLAY_SCALE,
    ));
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
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let mut mats = HashMap::new();

    for block in [
        VoxelType::Grass,
        VoxelType::Dirt,
        VoxelType::Stone,
        VoxelType::Wood,
        VoxelType::Leaves,
    ] {
        mats.insert(
            block,
            materials.add(StandardMaterial {
                base_color: voxel_color(block),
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

fn setup_inventory_ui(mut commands: Commands) {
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
                TextLayout::new(Justify::Center, LineBreak::WordBoundary),
                EquippedText,
            ));

            root.spawn((
                Node {
                    display: Display::Grid,
                    grid_template_columns: RepeatedGridTrack::px(HOTBAR_SLOTS, 58.0),
                    grid_template_rows: RepeatedGridTrack::px(3usize, 58.0),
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
                for index in 0..INVENTORY_SLOTS {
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
                                TextLayout::new(Justify::Center, LineBreak::WordBoundary),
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
            inventory.selected = if index == HOTBAR_SLOTS {
                HAND_SLOT
            } else {
                index
            };
        }
    }
}

// Bevy-системы естественно принимают много параметров, а сложный тип
// overlay-запроса здесь читается хуже, чем type alias.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn mine_block(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    config: Res<MiningConfig>,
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
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    let Ok((mut target, mut health, mut overlay_transform, mut visibility, material_handle)) =
        overlay_query.single_mut()
    else {
        return;
    };

    // ЛКМ отпущена — прогресс сбрасывается, подсветка скрывается.
    if !mouse.pressed(MouseButton::Left) {
        reset_target(&mut target, &mut visibility);
        return;
    }

    let Ok(camera) = camera_query.single() else {
        return;
    };

    let origin = camera.translation;
    let direction = camera.forward().as_vec3();
    let Some(hit) = voxel_raycast(&world, origin, direction, config.max_distance) else {
        reset_target(&mut target, &mut visibility);
        return;
    };

    let block = world_voxel_at(&world, hit);
    if block == VoxelType::Air {
        reset_target(&mut target, &mut visibility);
        return;
    }

    let equipped = inventory.equipped_item();

    // Курсор ушёл на другой блок (или блок сменил тип) — прогресс с нуля.
    let target_changed = !target.active || target.voxel != hit || target.block != Some(block);
    if target_changed {
        target.voxel = hit;
        target.block = Some(block);
        target.active = true;

        health.max = block_max_health(block);
        health.current = health.max;

        overlay_transform.translation = voxel_center(hit);
        *visibility = Visibility::Visible;
    }

    // Накапливаем урон с учётом delta time: 2 HP/сек.
    // Подходящий инструмент бьёт быстрее.
    health.current -=
        config.damage_per_second * tool_damage_multiplier(block, equipped) * time.delta_secs();

    let fraction = (health.current / health.max).clamp(0.0, 1.0);

    // Визуал: overlay плавно меняет цвет от жёлтого к красному.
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
                hit,
                block,
                config.max_cluster_size,
                equipped,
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

fn block_max_health(block: VoxelType) -> f32 {
    match block {
        VoxelType::Grass => 2.5,
        VoxelType::Dirt => 3.0,
        VoxelType::Stone => 8.0,
        VoxelType::Wood => 6.0,
        VoxelType::Leaves => 1.5,
        VoxelType::Air => 0.0,
    }
}

fn tool_damage_multiplier(block: VoxelType, equipped: Option<Item>) -> f32 {
    let Some(item) = equipped else {
        return 1.0;
    };

    match block {
        VoxelType::Wood if item.is_axe() => 4.0,
        VoxelType::Stone if item.is_pickaxe() => 2.5,
        VoxelType::Grass | VoxelType::Dirt if item.is_shovel() => 2.5,
        _ => 1.0,
    }
}

fn voxel_center(voxel: IVec3) -> Vec3 {
    (voxel.as_vec3() + Vec3::splat(0.5)) * VOXEL_SIZE
}

// ============================================================
// ЭТАП 2: ПОИСК КЛАСТЕРА (BFS)
// ============================================================

/// BFS от точки попадания. Идём только по 6-соседям того же типа.
/// max_blocks — жёсткий лимит, чтобы один удар не сносил пол-пещеры.
pub fn find_cluster(
    world: &VoxelWorld,
    start: IVec3,
    block: VoxelType,
    max_blocks: usize,
) -> Vec<IVec3> {
    if block == VoxelType::Air || max_blocks == 0 {
        return Vec::new();
    }
    if world_voxel_at(world, start) != block {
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
            if visited.insert(neighbor) && world_voxel_at(world, neighbor) == block {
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
    start: IVec3,
    block: VoxelType,
    max_blocks: usize,
    equipped: Option<Item>,
) {
    let use_axe = equipped.is_some_and(Item::is_axe);
    let use_shovel = equipped.is_some_and(Item::is_shovel);

    let max_blocks = match block {
        // Топор рубит один кусок, после чего сразу валит всё дерево.
        VoxelType::Wood if use_axe => 1,
        // Лопата захватывает широкий участок земли/травы (25 вокселей).
        VoxelType::Grass | VoxelType::Dirt if use_shovel => 40,
        // Рука и остальные инструменты берут стандартный кластер (5–10 вокселей).
        _ => max_blocks,
    };

    let cluster = find_cluster(world, start, block, max_blocks);
    let mut rng = rand::rng();
    let mut broke_target = false;
    let mut damaged_trees = HashSet::new();

    for voxel in cluster {
        if world_voxel_at(world, voxel) != block {
            continue;
        }

        let tree_cell = if block == VoxelType::Wood {
            world.tree_cell_for_voxel(voxel)
        } else {
            None
        };

        if !world.remove_voxel(voxel) {
            continue;
        }

        if voxel == start {
            broke_target = true;
        }

        spawn_debris(commands, debris_assets, voxel, block, &mut rng);

        if let Some(cell) = tree_cell {
            damaged_trees.insert(cell);
        }
    }

    // Выдаём 1 предмет только за тот воксель, который сломал игрок.
    if broke_target {
        if let Some(item) = block_drop(block, equipped) {
            inventory.add(item, 1);
        }
    }

    // Учитываем урон по задетым деревьям (1 удар = +1 к счётчику дерева).
    for cell in damaged_trees {
        let should_fell = if use_axe {
            true
        } else {
            let broken = tree_damage.broken.entry(cell).or_insert(0);
            *broken += 1;
            *broken >= 2
        };

        if should_fell {
            fell_tree(
                world,
                tree_damage,
                debris_assets,
                commands,
                cell,
                &mut rng,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fell_tree(
    world: &mut VoxelWorld,
    tree_damage: &mut TreeDamage,
    debris_assets: &DebrisAssets,
    commands: &mut Commands,
    cell: (i32, i32),
    rng: &mut impl RngExt,
) {
    let (removed, marker) = world.fell_tree(cell);

    if let Some(entity) = marker {
        commands.entity(entity).despawn();
    }
    tree_damage.broken.remove(&cell);

    if removed.is_empty() {
        return;
    }

    // Обрушившиеся блоки превращаются только в осколки, без добавления в инвентарь.
    spawn_tree_crumble_debris(commands, debris_assets, &removed, rng);
}


fn block_drop(block: VoxelType, equipped: Option<Item>) -> Option<Item> {
    match block {
        VoxelType::Grass | VoxelType::Dirt => Some(Item::Dirt),
        VoxelType::Stone => Some(Item::Stone),
        VoxelType::Wood => Some(if equipped.is_some_and(Item::is_axe) {
            Item::Log
        } else {
            Item::Stick
        }),
        VoxelType::Leaves | VoxelType::Air => None,
    }
}

fn spawn_tree_crumble_debris(
    commands: &mut Commands,
    assets: &DebrisAssets,
    removed: &[(IVec3, VoxelType)],
    rng: &mut impl RngExt,
) {
    // У большого дерева могут быть десятки тысяч листьев. Спавнить
    // осколки на каждый блок нельзя, поэтому берём выборку с лимитом.
    let mut budget = 120;

    for &(voxel, block) in removed {
        if budget == 0 {
            break;
        }

        let chance = match block {
            VoxelType::Wood => 0.5,
            VoxelType::Leaves => 0.015,
            _ => 0.1,
        };
        if !rng.random_bool(chance) {
            continue;
        }

        let pieces = if block == VoxelType::Wood { 2 } else { 1 };
        spawn_debris_pieces(commands, assets, voxel, block, pieces, rng);
        budget -= 1;
    }
}

// ============================================================
// ЭТАП 3: ИНВЕНТАРЬ (UI)
// ============================================================

fn update_inventory_ui(
    inventory: Res<Inventory>,
    mut texts: Query<
        (
            &mut Text,
            &mut TextColor,
            Option<&InventorySlotText>,
            Option<&EquippedText>,
        ),
        Or<(With<InventorySlotText>, With<EquippedText>)>,
    >,
    mut slot_borders: Query<(&InventorySlot, &mut BorderColor)>,
) {
    for (mut text, mut color, slot_text, equipped) in &mut texts {
        if let Some(slot_text) = slot_text {
            let index = slot_text.index;
            let (label, empty) = match inventory.slots.get(index).copied().flatten() {
                Some((item, count)) => {
                    let label = if count > 1 {
                        format!("{}\n{}", item.display_name(), count)
                    } else {
                        item.display_name().to_string()
                    };
                    (label, false)
                }
                None => {
                    let label = if index < HOTBAR_SLOTS {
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
                Some(item) => item.display_name(),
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

struct DebrisProfile {
    count_min: usize,
    count_max: usize,
    size_min: f32,
    size_max: f32,
    lifetime_min: f32,
    lifetime_max: f32,
}

fn debris_profile(block: VoxelType) -> DebrisProfile {
    match block {
        // Камень: меньше осколков, но они крупнее и живут дольше.
        VoxelType::Stone => DebrisProfile {
            count_min: 4,
            count_max: 5,
            size_min: 0.07,
            size_max: 0.10,
            lifetime_min: 0.8,
            lifetime_max: 1.2,
        },
        // Листва: много мелких и лёгких осколков.
        VoxelType::Leaves => DebrisProfile {
            count_min: 8,
            count_max: 10,
            size_min: 0.04,
            size_max: 0.07,
            lifetime_min: 0.6,
            lifetime_max: 1.0,
        },
        // Земля/трава/дерево — средний вариант.
        VoxelType::Grass | VoxelType::Dirt | VoxelType::Wood => DebrisProfile {
            count_min: 5,
            count_max: 7,
            size_min: 0.05,
            size_max: 0.08,
            lifetime_min: 0.7,
            lifetime_max: 1.1,
        },
        VoxelType::Air => DebrisProfile {
            count_min: 0,
            count_max: 0,
            size_min: 0.0,
            size_max: 0.0,
            lifetime_min: 0.0,
            lifetime_max: 0.0,
        },
    }
}

fn spawn_debris(
    commands: &mut Commands,
    assets: &DebrisAssets,
    voxel: IVec3,
    block: VoxelType,
    rng: &mut impl RngExt,
) {
    let profile = debris_profile(block);
    if profile.count_max == 0 {
        return;
    }
    let count = rng.random_range(profile.count_min..=profile.count_max);
    spawn_debris_pieces(commands, assets, voxel, block, count, rng);
}

fn spawn_debris_pieces(
    commands: &mut Commands,
    assets: &DebrisAssets,
    voxel: IVec3,
    block: VoxelType,
    count: usize,
    rng: &mut impl RngExt,
) {
    let Some(material) = assets.materials.get(&block).cloned() else {
        return;
    };

    let profile = debris_profile(block);
    let center = voxel_center(voxel);

    for _ in 0..count {
        let size: f32 = rng.random_range(profile.size_min..=profile.size_max);
        let lifetime: f32 = rng.random_range(profile.lifetime_min..=profile.lifetime_max);

        let offset = Vec3::new(
            rng.random_range(-0.35..0.35),
            rng.random_range(-0.35..0.35),
            rng.random_range(-0.35..0.35),
        ) * VOXEL_SIZE;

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
    mut commands: Commands,
    mut query: Query<(Entity, &mut Transform, &mut Debris)>,
) {
    let dt = time.delta_secs();

    for (entity, mut transform, mut debris) in &mut query {
        debris.lifetime -= dt;
        if debris.lifetime <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }

        debris.velocity.y -= DEBRIS_GRAVITY * dt;
        transform.translation += debris.velocity * dt;
        transform.rotate_local_x(4.0 * dt);
        transform.rotate_local_y(3.0 * dt);

        // Плавно уменьшаем осколок перед исчезновением.
        let fade = (debris.lifetime / DEBRIS_FADE_TIME).clamp(0.0, 1.0);
        transform.scale = Vec3::splat(debris.size * fade);
    }
}

// ============================================================
// ПЛАГИН
// ============================================================

pub struct MiningPlugin;

impl Plugin for MiningPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MiningConfig>()
            .init_resource::<Inventory>()
            .init_resource::<TreeDamage>()
            .add_systems(
                Startup,
                (
                    setup_mining_overlay,
                    setup_debris_assets,
                    setup_inventory_ui,
                ),
            )
            .add_systems(Update, (select_hotbar, mine_block, update_debris, update_inventory_ui));
    }
}