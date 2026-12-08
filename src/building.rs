use std::collections::{HashMap, HashSet};

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    config::{GameConfig, PlaceDef, SharedConfig, VoxelType, parse_key_code, parse_mouse_button},
    crafting::CraftingState,
    mining::Inventory,
    voxel::{VoxelRaycastHit, VoxelWorld, voxel_raycast_hit, world_voxel_at},
};

#[derive(Clone, Debug)]
pub struct PlacedStructure {
    pub base: IVec3,
    pub size: IVec3,
    pub item_id: String,
    pub item_count: u32,
    pub voxel: VoxelType,
}

/// Данные о снятой постройке: нужны системе добычи, чтобы вернуть предмет целиком,
/// а не по одному за каждый воксель.
pub struct RemovedStructure {
    pub base: IVec3,
    pub size: IVec3,
    pub item_id: String,
    pub item_count: u32,
    pub voxel: VoxelType,
}

fn footprints_overlap(a_base: IVec3, a_size: IVec3, b_base: IVec3, b_size: IVec3) -> bool {
    a_base.x < b_base.x + b_size.x
        && a_base.x + a_size.x > b_base.x
        && a_base.z < b_base.z + b_size.z
        && a_base.z + a_size.z > b_base.z
}

#[derive(Resource, Default)]
pub struct BuildingState {
    cooldown: f32,
    rotation_steps: u32,
    structures: HashMap<u32, PlacedStructure>,
    voxel_structures: HashMap<IVec3, u32>,
    next_structure_id: u32,
    /// Incremented whenever a structure is placed. Survival uses it as work.
    pub work_count: u32,
}

impl BuildingState {
    pub fn has_structure_at(&self, voxel: IVec3) -> bool {
        self.voxel_structures.contains_key(&voxel)
    }

    pub fn structure_at(&self, voxel: IVec3) -> Option<&PlacedStructure> {
        let id = self.voxel_structures.get(&voxel)?;
        self.structures.get(id)
    }

    pub fn structures(&self) -> impl Iterator<Item = &PlacedStructure> {
        self.structures.values()
    }

    /// Все постройки, которые лежат на верхней грани указанной постройки,
    /// включая предметы, поставленные друг на друга. Нужно верстаку:
    /// игрок ставит на него брёвна, палки и камни.
    pub fn structures_on_top_of(&self, base: IVec3, size: IVec3) -> Vec<PlacedStructure> {
        let mut found = Vec::new();
        let mut visited = HashSet::new();
        let mut surfaces = vec![(base, size)];

        while !surfaces.is_empty() {
            let mut next_surfaces = Vec::new();

            for (id, structure) in &self.structures {
                if visited.contains(id) {
                    continue;
                }

                let rests_on_surface = surfaces.iter().any(|(support_base, support_size)| {
                    structure.base.y == support_base.y + support_size.y
                        && footprints_overlap(
                            structure.base,
                            structure.size,
                            *support_base,
                            *support_size,
                        )
                });

                if rests_on_surface {
                    visited.insert(*id);
                    found.push(structure.clone());
                    next_surfaces.push((structure.base, structure.size));
                }
            }

            surfaces = next_surfaces;
        }

        found
    }

    /// Меняет предмет и воксель уже поставленной постройки, сохраняя её форму.
    /// Так обтёсанное бревно меняет только внешний вид, оставаясь бревном.
    pub fn transform_structure_at(
        &mut self,
        voxel: IVec3,
        item_id: String,
        item_count: u32,
        voxel_type: VoxelType,
    ) -> bool {
        let Some(id) = self.voxel_structures.get(&voxel).copied() else {
            return false;
        };
        let Some(structure) = self.structures.get_mut(&id) else {
            return false;
        };

        structure.item_id = item_id;
        structure.item_count = item_count;
        structure.voxel = voxel_type;
        true
    }

    /// Снимает постройку целиком и возвращает её описание.
    pub fn take_structure_at(&mut self, voxel: IVec3) -> Option<RemovedStructure> {
        let id = *self.voxel_structures.get(&voxel)?;
        let structure = self.structures.remove(&id)?;

        for_each_shape_voxel(structure.base, structure.size, |v| {
            self.voxel_structures.remove(&v);
        });

        Some(RemovedStructure {
            base: structure.base,
            size: structure.size,
            item_id: structure.item_id,
            item_count: structure.item_count,
            voxel: structure.voxel,
        })
    }
}

#[derive(Component)]
struct BuildPreview;

fn color(rgba: [f32; 4]) -> Color {
    Color::srgba(rgba[0], rgba[1], rgba[2], rgba[3])
}

fn setup_building_preview(
    mut commands: Commands,
    cfg: Res<SharedConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let material = materials.add(StandardMaterial {
        base_color: color(cfg.0.building.preview_valid_color),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    });

    commands.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::default(),
        Visibility::Hidden,
        BuildPreview,
        NotShadowCaster,
        Pickable::IGNORE,
    ));
}

fn hide_preview(visibility: &mut Visibility) {
    *visibility = Visibility::Hidden;
}

fn raw_size(place: &PlaceDef) -> IVec3 {
    IVec3::from_array(place.size).max(IVec3::ONE)
}

fn swapped(size: IVec3) -> IVec3 {
    IVec3::new(size.z, size.y, size.x)
}

fn rotated_size(
    cfg: &GameConfig,
    place: &PlaceDef,
    camera: &Transform,
    manual_steps: u32,
) -> IVec3 {
    let mut size = raw_size(place);
    let mut steps = if place.rotate { manual_steps } else { 0 };

    if cfg.building.auto_orient && place.auto_orient {
        let forward = camera.forward().as_vec3();
        if forward.x.abs() < forward.z.abs() {
            steps += 1;
        }
    }

    if steps % 2 == 1 {
        size = swapped(size);
    }
    size
}

pub(crate) fn for_each_shape_voxel(base: IVec3, size: IVec3, mut f: impl FnMut(IVec3)) {
    for y in 0..size.y {
        for x in 0..size.x {
            for z in 0..size.z {
                f(base + IVec3::new(x, y, z));
            }
        }
    }
}

fn base_from_face(hit: &VoxelRaycastHit, size: IVec3) -> IVec3 {
    let mut base = hit.voxel;
    let center_y = (size.y - 1) / 2;
    let center_x = (size.x - 1) / 2;
    let center_z = (size.z - 1) / 2;

    if hit.normal.x != 0 {
        base.x += if hit.normal.x > 0 { 1 } else { -size.x };
        base.y -= center_y;
        base.z -= center_z;
    } else if hit.normal.y != 0 {
        base.y += if hit.normal.y > 0 { 1 } else { -size.y };
        base.x -= center_x;
        base.z -= center_z;
    } else if hit.normal.z != 0 {
        base.z += if hit.normal.z > 0 { 1 } else { -size.z };
        base.x -= center_x;
        base.y -= center_y;
    } else {
        base.y += 1;
        base.x -= center_x;
        base.z -= center_z;
    }

    base
}

fn structure_intact(world: &VoxelWorld, cfg: &GameConfig, structure: &PlacedStructure) -> bool {
    let mut intact = true;
    for_each_shape_voxel(structure.base, structure.size, |voxel| {
        if world_voxel_at(world, cfg, voxel) != structure.voxel {
            intact = false;
        }
    });
    intact
}

fn placement_valid(
    world: &VoxelWorld,
    cfg: &GameConfig,
    camera_position: Vec3,
    base: IVec3,
    size: IVec3,
) -> bool {
    let volume = size.x as i64 * size.y as i64 * size.z as i64;
    if volume <= 0 || volume as usize > cfg.building.max_voxels_per_placement {
        return false;
    }

    let mut empty = true;
    for_each_shape_voxel(base, size, |voxel| {
        if !world.is_voxel_loaded(cfg, voxel) || world_voxel_at(world, cfg, voxel) != VoxelType::Air
        {
            empty = false;
        }
    });
    if !empty {
        return false;
    }

    let voxel_size = cfg.world.voxel_size;
    let min = base.as_vec3() * voxel_size;
    let max = (base + size).as_vec3() * voxel_size;

    if cfg.building.avoid_camera {
        let p = &cfg.player;
        let player_min = Vec3::new(
            camera_position.x - p.player_radius,
            camera_position.y - p.eye_height,
            camera_position.z - p.player_radius,
        );
        let player_max = player_min
            + Vec3::new(
                p.player_radius * 2.0,
                p.player_height,
                p.player_radius * 2.0,
            );
        let overlaps = player_min.x < max.x
            && min.x < player_max.x
            && player_min.y < max.y
            && min.y < player_max.y
            && player_min.z < max.z
            && min.z < player_max.z;

        if overlaps {
            return false;
        }
    }

    let center = (base.as_vec3() + size.as_vec3() * 0.5) * voxel_size;
    camera_position.distance(center) <= cfg.building.max_distance
}

pub(crate) fn place_structure(
    world: &mut VoxelWorld,
    cfg: &GameConfig,
    state: &mut BuildingState,
    item_id: String,
    item_count: u32,
    voxel: VoxelType,
    base: IVec3,
    size: IVec3,
) {
    for_each_shape_voxel(base, size, |voxel_pos| {
        world.set_voxel(cfg, voxel_pos, voxel);
    });

    let id = state.next_structure_id;
    state.next_structure_id = state.next_structure_id.wrapping_add(1);
    state.work_count = state.work_count.wrapping_add(1);

    for_each_shape_voxel(base, size, |voxel_pos| {
        state.voxel_structures.insert(voxel_pos, id);
    });

    state.structures.insert(
        id,
        PlacedStructure {
            base,
            size,
            item_id,
            item_count,
            voxel,
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn update_building(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    shared_cfg: Res<SharedConfig>,
    crafting: Res<CraftingState>,
    pause: Res<crate::game_menu::PauseState>,
    mut state: ResMut<BuildingState>,
    mut inventory: ResMut<Inventory>,
    mut world: ResMut<VoxelWorld>,
    camera_query: Query<&Transform, (With<Camera3d>, Without<BuildPreview>)>,
    mut preview_query: Query<
        (
            &mut Transform,
            &mut Visibility,
            &MeshMaterial3d<StandardMaterial>,
        ),
        (With<BuildPreview>, Without<Camera3d>),
    >,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let cfg = &shared_cfg.0;
    let Ok((mut preview_transform, mut preview_visibility, material_handle)) =
        preview_query.single_mut()
    else {
        return;
    };

    state.cooldown = (state.cooldown - time.delta_secs()).max(0.0);

    if crafting.is_menu_open() || pause.open || !cfg.building.enabled {
        hide_preview(&mut preview_visibility);
        return;
    }

    if let Some(key) = parse_key_code(&cfg.building.rotate_key)
        && keyboard.just_pressed(key)
    {
        let turns = (360.0 / cfg.building.rotate_step_degrees.max(1.0))
            .round()
            .max(1.0) as u32;
        state.rotation_steps = (state.rotation_steps + 1) % turns;
    }

    let Ok(camera) = camera_query.single() else {
        hide_preview(&mut preview_visibility);
        return;
    };

    let Some(item_id) = inventory.equipped_item().map(str::to_owned) else {
        hide_preview(&mut preview_visibility);
        return;
    };
    let Some(place) = cfg.item(&item_id).and_then(|def| def.place.as_ref()) else {
        hide_preview(&mut preview_visibility);
        return;
    };
    if place.voxel == VoxelType::Air {
        hide_preview(&mut preview_visibility);
        return;
    }

    let Some(hit) = voxel_raycast_hit(
        &world,
        cfg,
        camera.translation,
        camera.forward().as_vec3(),
        cfg.building.max_distance,
    ) else {
        hide_preview(&mut preview_visibility);
        return;
    };

    let snap_structure = if cfg.building.snap_stacking && hit.normal == IVec3::Y {
        state
            .voxel_structures
            .get(&hit.voxel)
            .and_then(|id| state.structures.get(id))
            .filter(|structure| {
                structure.item_id == item_id && structure_intact(&world, cfg, structure)
            })
            .cloned()
    } else {
        None
    };

    let raw = raw_size(place);
    let mut size = rotated_size(cfg, place, camera, state.rotation_steps);
    if let Some(structure) = &snap_structure
        && (raw == structure.size || swapped(raw) == structure.size)
    {
        size = structure.size;
    }

    let base = if let Some(structure) = &snap_structure {
        if size == structure.size {
            structure.base + IVec3::Y * structure.size.y
        } else {
            base_from_face(&hit, size)
        }
    } else {
        base_from_face(&hit, size)
    };

    let consume = cfg.building.consume_per_placement;
    let enough_items = !cfg.building.consume_items
        || consume == 0
        || inventory
            .slots
            .get(inventory.selected)
            .and_then(|slot| slot.as_ref())
            .is_some_and(|stack| stack.count >= consume);
    let valid = enough_items && placement_valid(&world, cfg, camera.translation, base, size);

    let center = (base.as_vec3() + size.as_vec3() * 0.5) * cfg.world.voxel_size;
    preview_transform.translation = center;
    preview_transform.scale = size.as_vec3() * cfg.world.voxel_size * cfg.building.preview_scale;
    *preview_visibility = Visibility::Visible;

    if let Some(mut material) = materials.get_mut(&material_handle.0) {
        material.base_color = color(if valid {
            cfg.building.preview_valid_color
        } else {
            cfg.building.preview_invalid_color
        });
    }

    let button = parse_mouse_button(&cfg.building.place_button).unwrap_or(MouseButton::Right);
    let triggered = if cfg.building.place_on_hold {
        mouse.pressed(button)
    } else {
        mouse.just_pressed(button)
    };

    if triggered && valid && state.cooldown <= 0.0 {
        let item_count = if cfg.building.consume_items {
            consume
        } else {
            0
        };
        let can_place = !cfg.building.consume_items
            || consume == 0
            || inventory.take_selected(consume).is_some();
        if can_place {
            place_structure(
                &mut world,
                cfg,
                &mut state,
                item_id,
                item_count,
                place.voxel,
                base,
                size,
            );
            state.cooldown = cfg.building.place_cooldown;
        }
    }
}

pub struct BuildingPlugin;

impl Plugin for BuildingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BuildingState>()
            .add_systems(Startup, setup_building_preview)
            .add_systems(Update, update_building);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add_structure(state: &mut BuildingState, id: u32, base: IVec3, size: IVec3, item_id: &str) {
        state.structures.insert(
            id,
            PlacedStructure {
                base,
                size,
                item_id: item_id.to_string(),
                item_count: 1,
                voxel: VoxelType::Air,
            },
        );
        for_each_shape_voxel(base, size, |voxel| {
            state.voxel_structures.insert(voxel, id);
        });
    }

    #[test]
    fn top_items_include_stacked_items_but_not_neighbours() {
        let mut state = BuildingState::default();
        let bench_base = IVec3::new(0, 0, 0);
        let bench_size = IVec3::new(4, 2, 4);

        add_structure(&mut state, 1, bench_base, bench_size, "workbench");
        add_structure(
            &mut state,
            2,
            IVec3::new(0, 2, 0),
            IVec3::new(2, 1, 2),
            "log",
        );
        add_structure(&mut state, 3, IVec3::new(0, 3, 0), IVec3::ONE, "stick");
        add_structure(&mut state, 4, IVec3::new(10, 2, 10), IVec3::ONE, "stick");

        let items = state.structures_on_top_of(bench_base, bench_size);

        assert_eq!(items.len(), 2);
        assert!(items.iter().any(|item| item.item_id == "log"));
        assert!(items.iter().any(|item| item.item_id == "stick"));
        assert!(!items.iter().any(|item| item.base == IVec3::new(10, 2, 10)));
    }

    #[test]
    fn blocks_cannot_be_placed_inside_the_player() {
        let cfg = GameConfig::load("assets/config.toml");
        let world = crate::voxel::test_world(&cfg, -1);
        let camera = Vec3::new(0.5, cfg.player.eye_height, 0.5);
        let size = IVec3::new(2, 4, 2);

        assert!(!placement_valid(
            &world,
            &cfg,
            camera,
            IVec3::new(4, 0, 4),
            size
        ));
        assert!(placement_valid(
            &world,
            &cfg,
            camera,
            IVec3::new(8, 0, 4),
            size
        ));
    }
}
