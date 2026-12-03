# Voxel Survival

A small voxel sandbox built with Bevy.

## Running

```sh
cargo run
```

This opens the setup launcher. The launcher edits `assets/config.toml` and can
start the game directly:

- **Window / Player / Physics / World / Sky / Biomes / Atmosphere / Needs /
  Spoilage / Campfire / Streaming / Mining / Building / Crafting** — adjust the
  common gameplay settings with sliders and step buttons.
- **Save** — writes the changed values back to `assets/config.toml` while keeping
  comments and formatting.
- **Reload file** — re-reads the file after editing it by hand or in another app.
- **Open in editor** — opens the config in `$EDITOR` (or the desktop default).
- **Play** — saves and starts the game with the current file.

To skip the launcher and start the game immediately:

```sh
cargo run -- --game
```

The game reads `assets/config.toml` by default. Set `VOXEL_CONFIG` to use another
path.

## Controls

- **WASD** — move
- **Shift** — sprint (costs extra hunger and fatigue)
- **Mouse** — look
- **Space** — jump (only while standing on the ground)
- **LMB** — mine / interact with placed items
- **RMB** — place the selected item / hew a placed log with an axe
- **F** — eat the selected food
- **R** — rotate the placement preview
- **1–9, 0** — select a hotbar slot, or put the item away
- **Mouse wheel** — switch between hotbar pages
- **Esc** — close the tool menu, or quit

The player is affected by gravity and collides with terrain, placed blocks, and
other solid voxels. The Physics category in the launcher controls gravity, jump
strength, body size, and automatic step-up height.

## World, biomes and atmosphere

The surface rolls over wide hills with small-scale roughness; the **World**
category controls `terrain_variation` (hill height) and `terrain_detail`
(surface bumps). Three biomes blend across the map:

- **Dark forest** — the starting region, with tall trees and dense green crowns.
- **Blood fen** — low, marshy ground covered in crimson moss and dark red trees.
- **Ashen waste** — high, broken ground with blackened leafless trunks.

The spawn area is always dark forest; the other biomes take over as the player
travels. Biome size, thresholds, and tree density live in `[biomes]`.

Distance fog closes in at night and softens the loaded world edge. Drifting ash,
embers, and low mist banks surround the player, while each campfire gets animated
flames, rising embers, smoke, and a spatial crackle. A low wind bed and distant
drone play underneath. The **Atmosphere** category edits fog visibility, ambient
and fire volume, and particle counts.

The world has a full day/night cycle built on Bevy's atmospheric scattering, with
long twilight, a dim amber sun, a moon, and a procedurally generated star field.
Stars are seeded by the world seed, so the same world always has the same sky.
The current time is shown in the top-left debug overlay.

By default one full cycle takes 12 minutes and the game starts at 07:00. The
**Sky** category in the launcher (or the `[sky]` section of the config) controls:

- **day_length_seconds** — seconds for one full cycle.
- **start_time_hours** — hour of day at spawn; `0` is midnight, `12` is noon.
- **moon_illuminance** — strength of the bluish directional moonlight.
- **ambient_day / ambient_night** — fill light for day and night.
- **star_brightness** — brightness of the star field.

Sun intensity is stored as `light_illuminance` in `[world]`, next to the terrain
settings.

## Survival loop

The bottom-left HUD shows health, hunger, body temperature, and fatigue as four
compact icon bars. The hotbar at the bottom is a single row; use the mouse wheel
to flip through the rest of the pack.

- **Health** drops while starving or freezing and slowly regenerates when the
  player is fed and warm. At zero health the player respawns at the spawn point.
- **Hunger** falls over time and drains faster while sprinting, mining, or
  placing blocks. At zero hunger the player becomes starving, moves slower, and
  tires faster. Eat the selected food with **F**.
- **Warmth** follows the day/night cycle and rises next to a burning campfire.
  Being cold speeds up hunger and fatigue.
- **Fatigue** builds up from walking, sprinting, mining, and placing blocks. It
  slows movement and prevents sprinting near the maximum. Resting recovers it.

The `[needs]` section controls health, hunger drain, fatigue rates, sprint speed,
day/night temperatures, and campfire warmth. The **Needs** category in the
launcher edits the most useful values.

### Food spoilage

Food carries a freshness timer and the inventory shows the remaining percentage.
Raw meat spoils in 4 minutes, cooked meat in 15 minutes, and dried meat in 30
minutes by default. When a timer runs out, the stack turns into rotten meat,
which cannot be eaten. Timers live in `[spoilage.seconds]` and can be edited in
the **Spoilage** launcher category.

### Campfires

1. Place at least two sticks (branches) on the ground close together.
2. Click one of them with **LMB** to assemble and light a campfire. The branches
   are consumed and provide the first batch of burn time.
3. Click a burning campfire while holding a stick, log, or coal to refuel it.
   Sticks are the quickest way to keep it alive; logs and coal burn longer.
4. Click a burning campfire while holding raw meat to cook it. Cooked meat can
   be placed on the fire again to dry into dried meat, which keeps much longer.
5. When the fuel runs out, the campfire becomes a coal block. Mine it to get
   coal for the next fire.

A campfire provides flickering orange point light, animated flames and embers,
spatial crackle audio, and heats the area within `campfire.heat_radius`. Its
size, fuel values, cooking recipes, heat radius, and light are configured in
`[campfire]`. The **Campfire** launcher category edits the main gameplay values.

## Crafting

1. Break wood by hand to get sticks. Breaking wood with an axe gives logs.
2. Click a placed log with an axe (**LMB**) to turn it into a workbench item.
3. Place the workbench, place a stick on it, then click that stick while holding
   another stick. A menu lets you choose a wooden axe, pickaxe, or shovel.
4. Click a placed log with an axe (**RMB**) to hew it. Hewing only changes the
   look — it never creates an item.
5. For stone tools, place sticks and a sharpened stone on the workbench, then
   click the workbench to assemble the matching tool.
