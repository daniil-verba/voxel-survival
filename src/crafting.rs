use std::collections::{HashMap, HashSet};

use bevy::{
    prelude::*,
    ui_widgets::{Activate, ActivateOnPress, Button as UiButton},
};

use crate::{
    building::{BuildingState, PlacedStructure, for_each_shape_voxel},
    config::{AssemblyCfg, GameConfig, ItemStackCfg, SharedConfig, ToolKind, parse_mouse_button},
    game_menu::PauseState,
    i18n::{Language, Localization, item_name, tr, tr_args},
    mining::{DebrisAssets, Inventory, MiningSet, spawn_debris},
    voxel::{VoxelWorld, voxel_raycast_hit, world_voxel_at},
};

#[derive(Resource, Default)]
pub struct CraftingState {
    pub cooldown: f32,
    pub release_required: bool,
    pub hew_release_required: bool,
    /// Открытое меню инструментов (палка на верстаке + палка в руке).
    pub menu: Option<ToolMenu>,
}

pub struct ToolMenu {
    /// Палка, лежащая на верстаке (её и заберём при крафте).
    pub placed_stick: PlacedStructure,
}

impl CraftingState {
    pub fn blocks_mining(&self) -> bool {
        self.cooldown > 0.0
            || self.release_required
            || self.hew_release_required
            || self.menu.is_some()
    }
    pub fn is_menu_open(&self) -> bool {
        self.menu.is_some()
    }
}

#[derive(Component)]
struct CraftingMenuRoot;

#[derive(Component)]
struct CraftingMenuPanel;

#[derive(Component)]
struct ToolMenuButton(usize);

#[derive(Component)]
struct ToolMenuCancel;

// ---------- helpers ----------

fn held_tool_kind(cfg: &GameConfig, held: Option<&str>) -> Option<ToolKind> {
    held.and_then(|id| cfg.item(id))
        .and_then(|def| def.tool.as_ref())
        .map(|tool| tool.kind)
}

fn stacks_to_pairs(stacks: &[ItemStackCfg]) -> Vec<(String, u32)> {
    stacks.iter().map(|s| (s.id.clone(), s.count)).collect()
}

fn can_store(inventory: &Inventory, cfg: &GameConfig, stacks: &[ItemStackCfg]) -> bool {
    inventory.can_add_all(&stacks_to_pairs(stacks), cfg)
}

pub(crate) fn remove_structure_with_debris(
    world: &mut VoxelWorld,
    cfg: &GameConfig,
    building: &mut BuildingState,
    debris_assets: &DebrisAssets,
    commands: &mut Commands,
    structure: &PlacedStructure,
) {
    let Some(removed) = building.take_structure_at(structure.base) else {
        return;
    };
    let mut rng = rand::rng();
    for_each_shape_voxel(removed.base, removed.size, |voxel| {
        if world_voxel_at(world, cfg, voxel) == removed.voxel {
            world.remove_voxel(cfg, voxel);
            spawn_debris(commands, debris_assets, cfg, voxel, removed.voxel, &mut rng);
        }
    });
}

fn workbench_under(
    building: &BuildingState,
    structure: &PlacedStructure,
    workbench_item: &str,
) -> Option<PlacedStructure> {
    let mut pending = vec![structure.clone()];
    let mut visited = HashSet::new();
    while let Some(current) = pending.pop() {
        for x in 0..current.size.x {
            for z in 0..current.size.z {
                let below = current.base + IVec3::new(x, -1, z);
                let Some(support) = building.structure_at(below) else {
                    continue;
                };
                if support.item_id == workbench_item {
                    return Some(support.clone());
                }
                if visited.insert(support.base) {
                    pending.push(support.clone());
                }
            }
        }
    }
    None
}

fn structure_counts(structures: &[PlacedStructure]) -> HashMap<&str, u32> {
    let mut counts = HashMap::new();
    for s in structures {
        *counts.entry(s.item_id.as_str()).or_default() += s.item_count;
    }
    counts
}

fn find_assembly<'a>(
    cfg: &'a GameConfig,
    structures: &[PlacedStructure],
) -> Option<&'a AssemblyCfg> {
    if structures.is_empty() {
        return None;
    }
    let counts = structure_counts(structures);
    cfg.crafting.assemblies.iter().find(|recipe| {
        let mut wanted: HashMap<&str, u32> = HashMap::new();
        for input in &recipe.inputs {
            *wanted.entry(input.id.as_str()).or_default() += input.count;
        }
        counts == wanted
    })
}

fn try_assembly(
    world: &mut VoxelWorld,
    cfg: &GameConfig,
    building: &mut BuildingState,
    inventory: &mut Inventory,
    debris_assets: &DebrisAssets,
    commands: &mut Commands,
    workbench: &PlacedStructure,
) -> bool {
    let placed = building.structures_on_top_of(workbench.base, workbench.size);
    let Some(recipe) = find_assembly(cfg, &placed) else {
        return false;
    };

    let outputs = [recipe.output.clone()];
    if !can_store(inventory, cfg, &outputs) {
        return true;
    }

    for item in &placed {
        remove_structure_with_debris(world, cfg, building, debris_assets, commands, item);
    }
    for stack in &outputs {
        inventory.add(&stack.id, stack.count, cfg);
    }
    true
}

/// Hewing only changes the surface of a placed log. It never creates an item.
fn try_hewing(
    world: &mut VoxelWorld,
    cfg: &GameConfig,
    building: &mut BuildingState,
    hit: IVec3,
    held: Option<&str>,
) -> bool {
    let hewing = &cfg.crafting.hewing;
    if !hewing.enabled || held_tool_kind(cfg, held) != Some(hewing.tool) {
        return false;
    }

    let Some(structure) = building.structure_at(hit).cloned() else {
        return false;
    };
    if structure.item_id != hewing.input_item || structure.voxel == hewing.into_voxel {
        return false;
    }

    let mut changed = false;
    for_each_shape_voxel(structure.base, structure.size, |voxel| {
        if world_voxel_at(world, cfg, voxel) == structure.voxel {
            world.set_voxel(cfg, voxel, hewing.into_voxel);
            changed = true;
        }
    });

    if changed {
        building.transform_structure_at(
            hit,
            structure.item_id,
            structure.item_count,
            hewing.into_voxel,
        );
    }
    changed
}

fn try_world_craft(
    world: &mut VoxelWorld,
    cfg: &GameConfig,
    building: &mut BuildingState,
    inventory: &mut Inventory,
    state: &mut CraftingState,
    debris_assets: &DebrisAssets,
    commands: &mut Commands,
    hit: IVec3,
    held: Option<&str>,
) -> bool {
    if !cfg.crafting.enabled {
        return false;
    }
    let Some(structure) = building.structure_at(hit).cloned() else {
        return false;
    };

    let c = &cfg.crafting;
    let held_tool = held_tool_kind(cfg, held);

    // 1. log + axe → workbench item (с осколками)
    if structure.item_id == c.workbench_from_item && held_tool == Some(c.workbench_with_tool) {
        let output = ItemStackCfg {
            id: c.workbench_into_item.clone(),
            count: c.workbench_into_count,
        };
        if !can_store(inventory, cfg, &[output.clone()]) {
            return true;
        }
        remove_structure_with_debris(world, cfg, building, debris_assets, commands, &structure);
        inventory.add(&output.id, output.count, cfg);
        return true;
    }

    // 2. палка на верстаке + палка в руке → открыть меню
    if structure.item_id == c.stick_item
        && held == Some(c.stick_item.as_str())
        && !c.tool_menu.is_empty()
        && workbench_under(building, &structure, &c.workbench_into_item).is_some()
    {
        state.menu = Some(ToolMenu {
            placed_stick: structure,
        });
        return true;
    }

    // 3. заточка: камень + камень → sharpened_stone (без верстака)
    let sharp = &c.sharpening;
    if sharp.enabled
        && structure.item_id == sharp.input_item
        && held == Some(sharp.held_item.as_str())
    {
        let outputs = [sharp.output.clone()];
        if !can_store(inventory, cfg, &outputs) {
            return true;
        }
        if sharp.consume_held && !inventory.remove_item(&sharp.held_item, 1) {
            return true;
        }
        remove_structure_with_debris(world, cfg, building, debris_assets, commands, &structure);
        for stack in &outputs {
            inventory.add(&stack.id, stack.count, cfg);
        }
        return true;
    }

    // 4. сборка (точный набор на верстаке)
    if let Some(workbench) = workbench_under(building, &structure, &c.workbench_into_item)
        && try_assembly(
            world,
            cfg,
            building,
            inventory,
            debris_assets,
            commands,
            &workbench,
        )
    {
        return true;
    }
    if structure.item_id == c.workbench_into_item {
        let has_items = !building
            .structures_on_top_of(structure.base, structure.size)
            .is_empty();
        if has_items {
            try_assembly(
                world,
                cfg,
                building,
                inventory,
                debris_assets,
                commands,
                &structure,
            );
            return true;
        }
    }

    false
}

// ---------- interaction systems ----------

#[allow(clippy::too_many_arguments)]
fn world_craft_interaction(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    cfg: Res<SharedConfig>,
    pause: Res<PauseState>,
    mut world: ResMut<VoxelWorld>,
    mut building: ResMut<BuildingState>,
    mut inventory: ResMut<Inventory>,
    mut state: ResMut<CraftingState>,
    debris_assets: Res<DebrisAssets>,
    mut commands: Commands,
    camera_query: Query<&Transform, With<Camera3d>>,
) {
    state.cooldown = (state.cooldown - time.delta_secs()).max(0.0);

    if state.menu.is_some() || pause.open {
        return;
    }

    let c = &cfg.0.crafting;
    let button = parse_mouse_button(&c.interact_button).unwrap_or(MouseButton::Left);

    if state.release_required && !mouse.pressed(button) {
        state.release_required = false;
    }

    if !c.enabled || !mouse.just_pressed(button) || state.cooldown > 0.0 {
        return;
    }

    let Ok(camera) = camera_query.single() else {
        return;
    };
    let Some(hit) = voxel_raycast_hit(
        &world,
        &cfg.0,
        camera.translation,
        camera.forward().as_vec3(),
        c.max_distance,
    ) else {
        return;
    };

    let held = inventory.equipped_item().map(str::to_owned);
    if try_world_craft(
        &mut world,
        &cfg.0,
        &mut building,
        &mut inventory,
        &mut state,
        &debris_assets,
        &mut commands,
        hit.voxel,
        held.as_deref(),
    ) {
        state.cooldown = c.cooldown;
        state.release_required = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn hewing_interaction(
    mouse: Res<ButtonInput<MouseButton>>,
    cfg: Res<SharedConfig>,
    pause: Res<PauseState>,
    mut world: ResMut<VoxelWorld>,
    mut building: ResMut<BuildingState>,
    inventory: Res<Inventory>,
    mut state: ResMut<CraftingState>,
    camera_query: Query<&Transform, With<Camera3d>>,
) {
    let hewing = &cfg.0.crafting.hewing;
    if !hewing.enabled || pause.open {
        return;
    }

    let button = parse_mouse_button(&hewing.button).unwrap_or(MouseButton::Right);

    if state.hew_release_required && !mouse.pressed(button) {
        state.hew_release_required = false;
    }

    if state.menu.is_some() || !mouse.just_pressed(button) || state.cooldown > 0.0 {
        return;
    }

    let Ok(camera) = camera_query.single() else {
        return;
    };
    let Some(hit) = voxel_raycast_hit(
        &world,
        &cfg.0,
        camera.translation,
        camera.forward().as_vec3(),
        cfg.0.crafting.max_distance,
    ) else {
        return;
    };

    let held = inventory.equipped_item().map(str::to_owned);
    if try_hewing(
        &mut world,
        &cfg.0,
        &mut building,
        hit.voxel,
        held.as_deref(),
    ) {
        state.cooldown = cfg.0.crafting.cooldown;
        state.hew_release_required = true;
    }
}

// ---------- menu UI ----------

fn setup_menu_ui(mut commands: Commands, cfg: Res<SharedConfig>, localization: Res<Localization>) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                top: Val::Px(0.0),
                bottom: Val::Px(0.0),
                display: Display::None,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
            GlobalZIndex(50),
            CraftingMenuRoot,
            Pickable::default(),
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Node {
                        padding: UiRect::all(Val::Px(16.0)),
                        display: Display::Flex,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(7.0),
                        border: UiRect::all(Val::Px(2.0)),
                        border_radius: BorderRadius::all(Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.10, 0.08, 0.05, 0.97)),
                    BorderColor::all(Color::srgb(0.60, 0.45, 0.20)),
                    CraftingMenuPanel,
                    Pickable::default(),
                ))
                .with_children(|panel| {
                    fill_menu_panel(panel, &cfg.0, localization.language);
                });
        });
}

fn fill_menu_panel(panel: &mut ChildSpawnerCommands<'_>, cfg: &GameConfig, language: Language) {
    let menu = &cfg.crafting.tool_menu;

    panel.spawn((
        Text::new(tr(language, "Workbench")),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Pickable::IGNORE,
    ));
    panel.spawn((
        Text::new(tr(language, "Choose a tool to craft")),
        TextFont {
            font_size: FontSize::Px(11.0),
            ..default()
        },
        TextColor(Color::srgba(1.0, 1.0, 1.0, 0.6)),
        Pickable::IGNORE,
    ));

    for (i, opt) in menu.iter().enumerate() {
        panel
            .spawn((
                UiButton,
                ActivateOnPress,
                Node {
                    width: Val::Px(240.0),
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border_radius: BorderRadius::all(Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.24, 0.19, 0.12)),
                ToolMenuButton(i),
            ))
            .with_child((
                Text::new(format!(
                    "[{}] {}",
                    i + 1,
                    item_name(language, &opt.output.id, &opt.name)
                )),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.88, 0.72)),
                Pickable::IGNORE,
            ));
    }

    panel
        .spawn((
            UiButton,
            ActivateOnPress,
            Node {
                width: Val::Px(240.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.16, 0.15, 0.14)),
            ToolMenuCancel,
        ))
        .with_child((
            Text::new(tr(language, "Cancel")),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            TextColor(Color::srgba(1.0, 1.0, 1.0, 0.8)),
            Pickable::IGNORE,
        ));

    let max = menu.len().min(9);
    panel.spawn((
        Text::new(tr_args(
            language,
            "[{min}-{max}] or click  |  [Esc] Cancel",
            &[("min", "1".to_string()), ("max", max.to_string())],
        )),
        TextFont {
            font_size: FontSize::Px(10.0),
            ..default()
        },
        TextColor(Color::srgba(1.0, 1.0, 1.0, 0.5)),
        Pickable::IGNORE,
    ));
}

fn refresh_menu_language(
    mut commands: Commands,
    cfg: Res<SharedConfig>,
    localization: Res<Localization>,
    mut last: Local<Option<Language>>,
    panels: Query<Entity, With<CraftingMenuPanel>>,
) {
    if *last == Some(localization.language) {
        return;
    }
    if last.is_none() {
        *last = Some(localization.language);
        return;
    }
    *last = Some(localization.language);

    let Ok(panel) = panels.single() else {
        return;
    };
    commands.entity(panel).despawn_children();
    commands.entity(panel).with_children(|panel| {
        fill_menu_panel(panel, &cfg.0, localization.language);
    });
}

fn sync_menu_visibility(
    state: Res<CraftingState>,
    mut root: Query<&mut Node, With<CraftingMenuRoot>>,
) {
    let display = if state.menu.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut root {
        if node.display != display {
            node.display = display;
        }
    }
}

fn choose_tool(
    index: usize,
    cfg: &GameConfig,
    world: &mut VoxelWorld,
    building: &mut BuildingState,
    inventory: &mut Inventory,
    state: &mut CraftingState,
    debris_assets: &DebrisAssets,
    commands: &mut Commands,
) -> bool {
    if state.menu.is_none() || state.cooldown > 0.0 {
        return false;
    }
    let Some(option) = cfg.crafting.tool_menu.get(index).cloned() else {
        return false;
    };

    let stick_item = cfg.crafting.stick_item.clone();

    // Симулируем, чтобы не потерять палку зря.
    let mut simulated = inventory.clone();
    if !simulated.remove_item(&stick_item, 1) {
        return false;
    }
    if simulated.add(&option.output.id, option.output.count, cfg) != 0 {
        return false;
    }

    let menu = state.menu.take().unwrap();
    remove_structure_with_debris(
        world,
        cfg,
        building,
        debris_assets,
        commands,
        &menu.placed_stick,
    );
    inventory.remove_item(&stick_item, 1);
    inventory.add(&option.output.id, option.output.count, cfg);

    state.cooldown = cfg.crafting.cooldown;
    state.release_required = true;
    true
}

fn handle_menu_keys(
    keyboard: Res<ButtonInput<KeyCode>>,
    cfg: Res<SharedConfig>,
    pause: Res<PauseState>,
    mut world: ResMut<VoxelWorld>,
    mut building: ResMut<BuildingState>,
    mut inventory: ResMut<Inventory>,
    mut state: ResMut<CraftingState>,
    debris_assets: Res<DebrisAssets>,
    mut commands: Commands,
) {
    if state.menu.is_none() || state.cooldown > 0.0 || pause.open {
        return;
    }

    const KEYS: [KeyCode; 3] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3];
    let mut chosen: Option<usize> = None;
    for (i, key) in KEYS.iter().enumerate() {
        if keyboard.just_pressed(*key) {
            chosen = Some(i);
            break;
        }
    }
    let Some(index) = chosen else {
        return;
    };

    choose_tool(
        index,
        &cfg.0,
        &mut world,
        &mut building,
        &mut inventory,
        &mut state,
        &debris_assets,
        &mut commands,
    );
}

fn on_tool_menu_activate(
    activate: On<Activate>,
    buttons: Query<&ToolMenuButton>,
    cancel: Query<(), With<ToolMenuCancel>>,
    cfg: Res<SharedConfig>,
    mut world: ResMut<VoxelWorld>,
    mut building: ResMut<BuildingState>,
    mut inventory: ResMut<Inventory>,
    mut state: ResMut<CraftingState>,
    debris_assets: Res<DebrisAssets>,
    mut commands: Commands,
) {
    if cancel.contains(activate.entity) {
        state.menu = None;
        return;
    }

    let Ok(button) = buttons.get(activate.entity) else {
        return;
    };

    choose_tool(
        button.0,
        &cfg.0,
        &mut world,
        &mut building,
        &mut inventory,
        &mut state,
        &debris_assets,
        &mut commands,
    );
}

pub struct CraftingPlugin;

impl Plugin for CraftingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CraftingState>()
            .add_systems(Startup, setup_menu_ui)
            .add_systems(
                Update,
                (
                    (world_craft_interaction, hewing_interaction)
                        .chain()
                        .before(MiningSet),
                    handle_menu_keys.before(MiningSet),
                    sync_menu_visibility,
                    refresh_menu_language,
                ),
            )
            .add_observer(on_tool_menu_activate);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::VoxelType;

    fn placed(item_id: &str, count: u32) -> PlacedStructure {
        PlacedStructure {
            base: IVec3::ZERO,
            size: IVec3::ONE,
            item_id: item_id.to_string(),
            item_count: count,
            voxel: VoxelType::Air,
        }
    }

    #[test]
    fn stone_assemblies_use_sticks() {
        let cfg = GameConfig::load("assets/config.toml");

        let stone_axe = [placed("stick", 2), placed("sharpened_stone", 1)];
        assert_eq!(
            find_assembly(&cfg, &stone_axe).map(|r| r.output.id.as_str()),
            Some("stone_axe")
        );

        let unknown = [placed("stick", 2), placed("stone", 1)];
        assert!(find_assembly(&cfg, &unknown).is_none());
    }
}
