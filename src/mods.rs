//! Mod discovery, metadata and config overlays.
//!
//! A mod is a directory inside the mods folder with a `mod.toml` manifest. The
//! manifest carries presentation metadata and a `[config]` table that is
//! deep-merged over the base config. Enabled mods are stored in
//! `<mods>/enabled.toml` so the original manifests stay read-only.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use toml::Value;

use crate::config::GameConfig;

pub const DEFAULT_MODS_DIR: &str = "mods";
const MANIFEST: &str = "mod.toml";
const STATE: &str = "enabled.toml";

/// The mods directory can be relocated for portable installs or tests.
pub fn mods_dir() -> PathBuf {
    std::env::var("VOXEL_MODS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(DEFAULT_MODS_DIR))
}

#[derive(Debug, Clone)]
pub struct ModManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub priority: i32,
    /// The contents of the manifest's `[config]` table.
    pub config: Value,
}

impl ModManifest {
    pub fn patch_sections(&self) -> Vec<String> {
        let Some(table) = self.config.as_table() else {
            return Vec::new();
        };
        let mut sections: Vec<String> = table.keys().cloned().collect();
        sections.sort();
        sections
    }
}

#[derive(Debug, Clone)]
pub struct InstalledMod {
    pub folder: PathBuf,
    pub manifest: Option<ModManifest>,
    pub enabled: bool,
    pub error: Option<String>,
}

impl InstalledMod {
    pub fn id(&self) -> String {
        self.manifest
            .as_ref()
            .map(|manifest| manifest.id.clone())
            .unwrap_or_else(|| folder_name(&self.folder))
    }

    pub fn name(&self) -> String {
        self.manifest
            .as_ref()
            .map(|manifest| manifest.name.clone())
            .unwrap_or_else(|| folder_name(&self.folder))
    }

    pub fn version(&self) -> String {
        self.manifest
            .as_ref()
            .map(|manifest| manifest.version.clone())
            .unwrap_or_else(|| "-".to_string())
    }

    pub fn author(&self) -> String {
        self.manifest
            .as_ref()
            .map(|manifest| manifest.author.clone())
            .unwrap_or_else(|| "Unknown author".to_string())
    }

    pub fn description(&self) -> String {
        self.manifest
            .as_ref()
            .map(|manifest| manifest.description.clone())
            .unwrap_or_default()
    }

    pub fn priority(&self) -> i32 {
        self.manifest
            .as_ref()
            .map(|manifest| manifest.priority)
            .unwrap_or_default()
    }

    pub fn patch_sections(&self) -> Vec<String> {
        self.manifest
            .as_ref()
            .map(ModManifest::patch_sections)
            .unwrap_or_default()
    }

    pub fn is_ready(&self) -> bool {
        self.error.is_none() && self.manifest.is_some()
    }
}

#[derive(Debug, Clone, Default)]
pub struct ModRegistry {
    pub dir: PathBuf,
    pub mods: Vec<InstalledMod>,
    /// Problems reading the mods folder or the enabled list itself.
    pub errors: Vec<String>,
}

impl ModRegistry {
    pub fn load(dir: &Path) -> Self {
        let mut registry = Self {
            dir: dir.to_path_buf(),
            ..Default::default()
        };
        registry.refresh();
        registry
    }

    pub fn refresh(&mut self) {
        self.mods.clear();
        self.errors.clear();

        let enabled = match read_state(&self.dir) {
            Ok(enabled) => enabled,
            Err(error) => {
                self.errors.push(error);
                Vec::new()
            }
        };

        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return;
            }
            Err(error) => {
                self.errors
                    .push(format!("Could not read {}: {error}", self.dir.display()));
                return;
            }
        };

        let mut folders: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        folders.sort();

        for folder in folders {
            let manifest_path = folder.join(MANIFEST);
            if !manifest_path.is_file() {
                continue;
            }

            let mut installed = InstalledMod {
                folder,
                manifest: None,
                enabled: false,
                error: None,
            };
            match parse_manifest(&manifest_path) {
                Ok(manifest) => {
                    installed.enabled = enabled.iter().any(|id| id == &manifest.id);
                    installed.manifest = Some(manifest);
                }
                Err(error) => {
                    let id = installed.id();
                    installed.enabled = enabled.iter().any(|enabled| enabled == &id);
                    installed.error = Some(error);
                }
            }
            self.mods.push(installed);
        }

        let mut seen = std::collections::HashSet::new();
        for installed in &mut self.mods {
            let id = installed.id();
            if !seen.insert(id.clone()) {
                installed.error = Some(format!("Duplicate mod id: {id}"));
            }
        }

        self.mods.sort_by(|a, b| {
            b.priority()
                .cmp(&a.priority())
                .then_with(|| a.name().to_lowercase().cmp(&b.name().to_lowercase()))
        });
    }

    pub fn enabled_count(&self) -> usize {
        self.mods
            .iter()
            .filter(|installed| installed.enabled && installed.is_ready())
            .count()
    }

    pub fn find(&self, id: &str) -> Option<&InstalledMod> {
        self.mods.iter().find(|installed| installed.id() == id)
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> Result<(), String> {
        let Some(installed) = self.mods.iter_mut().find(|installed| installed.id() == id) else {
            return Err(format!("Unknown mod: {id}"));
        };
        if enabled && !installed.is_ready() {
            return Err(format!(
                "{} has errors and cannot be enabled",
                installed.name()
            ));
        }
        installed.enabled = enabled;
        self.save_state()
    }

    pub fn save_state(&self) -> Result<(), String> {
        fs::create_dir_all(&self.dir)
            .map_err(|error| format!("Could not create {}: {error}", self.dir.display()))?;

        let enabled: Vec<String> = self
            .mods
            .iter()
            .filter(|installed| installed.enabled)
            .map(|installed| installed.id())
            .collect();

        #[derive(Serialize)]
        struct StateOut {
            enabled: Vec<String>,
        }

        let body = toml::to_string_pretty(&StateOut { enabled })
            .map_err(|error| format!("Could not encode mod state: {error}"))?;
        let text = format!("# Managed by the Voxel Survival Mod Center.\n{body}");

        let state_path = self.dir.join(STATE);
        let temp = self.dir.join("enabled.toml.tmp");
        fs::write(&temp, text)
            .map_err(|error| format!("Could not write {}: {error}", temp.display()))?;
        fs::rename(&temp, &state_path)
            .map_err(|error| format!("Could not replace {}: {error}", state_path.display()))?;
        Ok(())
    }

    /// Merge every enabled mod over the raw base config and validate the result.
    /// Errors are attributed to the first mod that makes the config invalid.
    pub fn apply(&self, base_raw: &str) -> Result<GameConfig, String> {
        if let Some(error) = self.errors.first() {
            return Err(format!("Mod library problem: {error}"));
        }
        for installed in &self.mods {
            if installed.enabled && !installed.is_ready() {
                let reason = installed
                    .error
                    .clone()
                    .unwrap_or_else(|| "missing mod.toml manifest".to_string());
                return Err(format!(
                    "Enabled mod '{}' cannot be loaded: {reason}",
                    installed.name()
                ));
            }
        }

        let mut root: Value = toml::from_str(base_raw)
            .map_err(|error| format!("Base config syntax error: {error}"))?;

        let mut enabled: Vec<&InstalledMod> = self
            .mods
            .iter()
            .filter(|installed| installed.enabled && installed.is_ready())
            .collect();
        enabled.sort_by(|a, b| {
            a.priority()
                .cmp(&b.priority())
                .then_with(|| a.id().cmp(&b.id()))
        });

        for installed in enabled {
            let Some(manifest) = &installed.manifest else {
                continue;
            };
            merge_value(&mut root, &manifest.config);
            let candidate: GameConfig = root.clone().try_into().map_err(|error| {
                format!(
                    "Mod '{}' produced an invalid config: {error}",
                    manifest.name
                )
            })?;
            candidate
                .validate()
                .map_err(|error| format!("Mod '{}': {error}", manifest.name))?;
        }

        let cfg: GameConfig = root
            .try_into()
            .map_err(|error| format!("Effective config is invalid: {error}"))?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        let Some(installed) = self.find(id) else {
            return Err(format!("Unknown mod: {id}"));
        };
        let folder = installed.folder.clone();
        let mods_root = self
            .dir
            .canonicalize()
            .map_err(|error| format!("Could not resolve {}: {error}", self.dir.display()))?;
        let target = folder
            .canonicalize()
            .map_err(|error| format!("Could not resolve {}: {error}", folder.display()))?;
        if target == mods_root || !target.starts_with(&mods_root) {
            return Err("Refusing to remove a folder outside the mods directory".to_string());
        }
        fs::remove_dir_all(&target)
            .map_err(|error| format!("Could not remove {}: {error}", target.display()))?;
        self.refresh();
        self.save_state()
    }
}

/// Read the base config from disk and apply the currently enabled mods.
/// Both the launcher and the game use this so they always see the same result.
pub fn load_effective_config(path: &str) -> Result<GameConfig, String> {
    let raw = fs::read_to_string(path)
        .map_err(|error| format!("Could not read config {path}: {error}"))?;
    let registry = ModRegistry::load(&mods_dir());
    registry.apply(&raw)
}

/// Copy a dropped mod folder or manifest into the mods directory.
pub fn import_path(mods_root: &Path, source: &Path) -> Result<String, String> {
    fs::create_dir_all(mods_root)
        .map_err(|error| format!("Could not create {}: {error}", mods_root.display()))?;

    let (manifest, folder_source) = if source.is_dir() {
        let manifest_path = source.join(MANIFEST);
        if !manifest_path.is_file() {
            return Err(format!(
                "{} does not contain a {MANIFEST} manifest",
                source.display()
            ));
        }
        (parse_manifest(&manifest_path)?, Some(source))
    } else if source.is_file() {
        let extension = source
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default();
        if extension.eq_ignore_ascii_case("toml") {
            (parse_manifest(source)?, None)
        } else {
            return Err("Drop a mod folder or a .toml manifest".to_string());
        }
    } else {
        return Err(format!("{} does not exist", source.display()));
    };

    let target = mods_root.join(&manifest.id);
    if target.exists() {
        return Err(format!(
            "A mod with id '{}' is already installed",
            manifest.id
        ));
    }

    let result = if let Some(folder) = folder_source {
        copy_dir_all(folder, &target)
    } else {
        fs::create_dir_all(&target)
            .map_err(|error| format!("Could not create {}: {error}", target.display()))?;
        fs::copy(source, target.join(MANIFEST))
            .map(|_| ())
            .map_err(|error| format!("Could not copy {}: {error}", source.display()))
    };

    if let Err(error) = result {
        let _ = fs::remove_dir_all(&target);
        return Err(error);
    }
    Ok(manifest.id)
}

/// Create a small, valid starter mod and return its folder.
pub fn create_example_mod(mods_root: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(mods_root)
        .map_err(|error| format!("Could not create {}: {error}", mods_root.display()))?;

    let mut id = "example_mod".to_string();
    let mut index = 2;
    while mods_root.join(&id).exists() {
        id = format!("example_mod_{index}");
        index += 1;
    }
    let folder = mods_root.join(&id);
    fs::create_dir_all(&folder)
        .map_err(|error| format!("Could not create {}: {error}", folder.display()))?;

    let manifest = format!(
        r#"# {id} — created by the Voxel Survival Mod Center.
# Edit this file, then press Rescan.

[mod]
id          = "{id}"
name        = "Example Mod"
version     = "1.0.0"
author      = "You"
description = "A starter pack. Change these values, add items or write new recipes."
priority    = 0

[config.atmosphere]
motes = 112

[config.world]
terrain_variation = 18

[config.voxels.Grass]
color = [0.24, 0.42, 0.16]
"#
    );
    fs::write(folder.join(MANIFEST), manifest)
        .map_err(|error| format!("Could not write mod manifest: {error}"))?;
    Ok(folder)
}

fn read_state(dir: &Path) -> Result<Vec<String>, String> {
    let path = dir.join(STATE);
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("Could not read {}: {error}", path.display())),
    };

    #[derive(Deserialize, Default)]
    struct StateIn {
        #[serde(default)]
        enabled: Vec<String>,
    }

    let state: StateIn = toml::from_str(&raw)
        .map_err(|error| format!("Syntax error in {}: {error}", path.display()))?;
    Ok(state.enabled)
}

fn parse_manifest(path: &Path) -> Result<ModManifest, String> {
    let raw = fs::read_to_string(path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;

    #[derive(Deserialize, Default)]
    struct RawMeta {
        id: Option<String>,
        name: Option<String>,
        version: Option<String>,
        author: Option<String>,
        description: Option<String>,
        priority: Option<i32>,
    }

    #[derive(Deserialize, Default)]
    struct RawManifest {
        #[serde(rename = "mod", default)]
        meta: RawMeta,
        #[serde(default)]
        config: Option<Value>,
    }

    let raw: RawManifest = toml::from_str(&raw)
        .map_err(|error| format!("Syntax error in {}: {error}", path.display()))?;

    let fallback_id = path
        .parent()
        .map(folder_name)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "unnamed_mod".to_string());
    let id = raw
        .meta
        .id
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
        .unwrap_or(fallback_id);
    if !is_valid_id(&id) {
        return Err(format!(
            "Invalid mod id '{id}': use letters, digits, '_' or '-'"
        ));
    }

    let config = raw
        .config
        .unwrap_or_else(|| Value::Table(Default::default()));
    if !config.is_table() {
        return Err("[config] must be a table".to_string());
    }

    Ok(ModManifest {
        id: id.clone(),
        name: raw.meta.name.unwrap_or_else(|| id.clone()),
        version: raw.meta.version.unwrap_or_else(|| "0.0.0".to_string()),
        author: raw
            .meta
            .author
            .unwrap_or_else(|| "Unknown author".to_string()),
        description: raw.meta.description.unwrap_or_default(),
        priority: raw.meta.priority.unwrap_or_default(),
        config,
    })
}

fn merge_value(base: &mut Value, overlay: &Value) {
    match (base, overlay) {
        (Value::Table(base), Value::Table(overlay)) => {
            for (key, value) in overlay {
                match base.get_mut(key) {
                    Some(existing) => merge_value(existing, value),
                    None => {
                        base.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        (base, overlay) => *base = overlay.clone(),
    }
}

fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '_' || character == '-'
        })
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("unnamed_mod")
        .to_string()
}

fn copy_dir_all(source: &Path, target: &Path) -> Result<(), String> {
    fs::create_dir_all(target)
        .map_err(|error| format!("Could not create {}: {error}", target.display()))?;
    let entries = fs::read_dir(source)
        .map_err(|error| format!("Could not read {}: {error}", source.display()))?;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("Could not read {}: {error}", source.display()))?;
        let path = entry.path();
        let name = entry.file_name();
        let file_type = entry
            .file_type()
            .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            copy_dir_all(&path, &target.join(&name))?;
        } else if file_type.is_file() {
            fs::copy(&path, target.join(&name)).map_err(|error| {
                format!(
                    "Could not copy {} to {}: {error}",
                    path.display(),
                    target.display()
                )
            })?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "voxel-survival-mods-{label}-{}-{id}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp mods dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn base_config() -> String {
        fs::read_to_string("assets/config.toml").expect("read base config")
    }

    fn write_mod(root: &Path, folder: &str, id: &str, extra: &str) {
        let dir = root.join(folder);
        fs::create_dir_all(&dir).expect("create mod dir");
        fs::write(
            dir.join(MANIFEST),
            format!("[mod]\nid = \"{id}\"\nname = \"{id}\"\nversion = \"1.0.0\"\n{extra}\n"),
        )
        .expect("write manifest");
    }

    #[test]
    fn enabled_mods_override_and_extend_the_config() {
        let temp = TempDir::new("apply");
        write_mod(
            temp.path(),
            "moon",
            "moon",
            "priority = 2\n[config.world]\nseed = 1234\n[config.items.moon_stone]\nname = \"Moon Stone\"\nmax_stack = 12\n",
        );
        write_mod(
            temp.path(),
            "extra",
            "extra",
            "priority = 1\n[config.world]\nterrain_variation = 21\n",
        );
        let mut registry = ModRegistry::load(temp.path());
        assert_eq!(registry.mods.len(), 2);
        let ids: Vec<String> = registry
            .mods
            .iter()
            .map(|installed| installed.id())
            .collect();
        for id in ids {
            registry.set_enabled(&id, true).expect("enable");
        }

        let cfg = registry.apply(&base_config()).expect("apply mods");
        assert_eq!(cfg.world.seed, 1234);
        assert_eq!(cfg.world.terrain_variation, 21);
        assert_eq!(
            cfg.items.get("moon_stone").map(|item| item.name.as_str()),
            Some("Moon Stone")
        );
    }

    #[test]
    fn higher_priority_wins_conflicts() {
        let temp = TempDir::new("priority");
        write_mod(
            temp.path(),
            "low",
            "low",
            "priority = 1\n[config.world]\nseed = 11\n",
        );
        write_mod(
            temp.path(),
            "high",
            "high",
            "priority = 9\n[config.world]\nseed = 99\n",
        );
        let mut registry = ModRegistry::load(temp.path());
        let ids: Vec<String> = registry
            .mods
            .iter()
            .map(|installed| installed.id())
            .collect();
        for id in ids {
            registry.set_enabled(&id, true).expect("enable");
        }

        let cfg = registry.apply(&base_config()).expect("apply mods");
        assert_eq!(cfg.world.seed, 99);
    }

    #[test]
    fn corrupt_state_is_reported_and_blocks_the_world() {
        let temp = TempDir::new("corrupt");
        write_mod(temp.path(), "quiet", "quiet", "[config.world]\nseed = 5\n");
        fs::write(temp.path().join(STATE), "enabled = [not toml").expect("write state");
        let registry = ModRegistry::load(temp.path());
        assert!(!registry.errors.is_empty());
        let error = registry.apply(&base_config()).expect_err("must fail");
        assert!(error.contains("Mod library problem"), "{error}");
    }

    #[test]
    fn import_copies_a_folder_and_remove_deletes_it() {
        let temp = TempDir::new("folder");
        let source_root = TempDir::new("folder-source");
        let source = source_root.path().join("pack");
        fs::create_dir_all(source.join("textures")).expect("create source");
        fs::write(
            source.join(MANIFEST),
            "[mod]\nid = \"folder_mod\"\nname = \"Folder Mod\"\n",
        )
        .expect("write manifest");
        fs::write(source.join("textures").join("note.txt"), "hello").expect("write asset");

        let id = import_path(temp.path(), &source).expect("import folder");
        assert_eq!(id, "folder_mod");
        assert!(
            temp.path()
                .join("folder_mod")
                .join("textures")
                .join("note.txt")
                .is_file()
        );

        let mut registry = ModRegistry::load(temp.path());
        registry.remove("folder_mod").expect("remove mod");
        assert!(!temp.path().join("folder_mod").exists());
        assert!(registry.find("folder_mod").is_none());
    }

    #[test]
    fn disabled_mods_leave_the_base_config_alone() {
        let temp = TempDir::new("disabled");
        write_mod(temp.path(), "quiet", "quiet", "[config.world]\nseed = 99\n");
        let registry = ModRegistry::load(temp.path());
        let cfg = registry.apply(&base_config()).expect("apply mods");
        assert_ne!(cfg.world.seed, 99);
    }

    #[test]
    fn invalid_mod_is_named_in_the_error() {
        let temp = TempDir::new("invalid");
        write_mod(
            temp.path(),
            "broken",
            "broken",
            "[config.player]\ngravity = 0.0\n",
        );
        let mut registry = ModRegistry::load(temp.path());
        let id = registry.mods[0].id();
        registry.set_enabled(&id, true).expect("enable");
        let error = registry.apply(&base_config()).expect_err("must fail");
        assert!(error.contains("broken"), "{error}");
    }

    #[test]
    fn state_round_trips_and_example_mods_are_valid() {
        let temp = TempDir::new("state");
        write_mod(temp.path(), "one", "one", "[config.world]\nseed = 321\n");
        let mut registry = ModRegistry::load(temp.path());
        registry.set_enabled("one", true).expect("enable");
        assert!(temp.path().join(STATE).is_file());

        let reloaded = ModRegistry::load(temp.path());
        assert!(
            reloaded
                .find("one")
                .is_some_and(|installed| installed.enabled)
        );
        reloaded.apply(&base_config()).expect("state applies");

        let example = create_example_mod(temp.path()).expect("create example");
        let registry = ModRegistry::load(temp.path());
        assert!(
            registry
                .mods
                .iter()
                .any(|installed| installed.folder == example)
        );
        registry.apply(&base_config()).expect("example is valid");
    }

    #[test]
    fn import_copies_a_manifest_and_rejects_duplicates() {
        let temp = TempDir::new("import");
        let source = temp.path().join("source.toml");
        fs::write(
            &source,
            "[mod]\nid = \"imported\"\nname = \"Imported\"\n[config.world]\nseed = 77\n",
        )
        .expect("write manifest");

        let id = import_path(temp.path(), &source).expect("import manifest");
        assert_eq!(id, "imported");
        assert!(temp.path().join("imported").join(MANIFEST).is_file());
        assert!(import_path(temp.path(), &source).is_err());
    }
}
