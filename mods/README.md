# Voxel Survival mods

Every directory in this folder that contains a `mod.toml` is a mod. The launcher's
**Mod Center** lists them, toggles them on or off and validates the result before
the game starts.

## Manifest

```toml
[mod]
id          = "my_mod"          # unique, letters, digits, _ and -
name        = "My Mod"
version     = "1.0.0"
author      = "Your name"
description = "What this pack changes."
priority    = 10                # higher loads later and wins conflicts

# Any part of assets/config.toml can be overridden or extended here.
[config.world]
terrain_variation = 24

[config.voxels.Grass]
color = [0.18, 0.34, 0.12]

[config.items.ember_charm]
name = "Ember Charm"
max_stack = 1
```

`[config]` is deep-merged over the base config: tables are merged, while scalars
and arrays replace the base value. Mods can therefore tune existing settings,
add new items (`[config.items.*]`) and add recipes (`[[config.crafting.assemblies]]`).
The final result is validated with the same rules as `assets/config.toml`.

Mods are loaded in ascending `priority` order, so a mod with a higher priority
overrides one with a lower priority. The **Mod Center** writes the enabled list
to `enabled.toml`; do not edit it while the launcher is running.

## Installing and testing

- Drag a mod folder or a `.toml` manifest anywhere onto the launcher window.
- **New Mod** creates a starter pack with a valid manifest.
- **Rescan** picks up changes after editing a manifest.
- **Remove** deletes the mod folder after a second confirming click.
- Set `VOXEL_MODS` to point the game and launcher at another mods directory.

The bundled **Emberfall** and **Pale Moon** packs are disabled by default. Enable
one in the Mod Center to see its atmosphere changes immediately on **Play**.
