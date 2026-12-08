//! Shared English/Russian localization for the launcher and the game.
//!
//! The English text doubles as the lookup key. That keeps call sites readable
//! and lets untranslated dynamic strings fall back to English instead of
//! showing a raw key.

use bevy::prelude::*;
use std::path::Path;

/// Supported interface languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Resource)]
pub enum Language {
    #[default]
    English,
    Russian,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::Russian];

    /// Value stored in `[ui] language`.
    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Russian => "ru",
        }
    }

    /// Name shown in the language picker.
    pub fn native_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Russian => "Русский",
        }
    }

    /// Accepts the short codes and the English names.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "en" | "eng" | "english" => Some(Self::English),
            "ru" | "rus" | "russian" | "русский" => Some(Self::Russian),
            _ => None,
        }
    }

    pub fn from_config(value: &str) -> Result<Self, String> {
        Self::parse(value).ok_or_else(|| {
            format!("Unsupported language '{value}'. Use \"en\" or \"ru\" in [ui] language.")
        })
    }
}

/// Runtime localization state for the game.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct Localization {
    pub language: Language,
}

impl Localization {
    pub fn new(language: Language) -> Self {
        Self { language }
    }

    pub fn tr(self, english: &'static str) -> &'static str {
        tr(self.language, english)
    }
}

/// Translate a static English string.
pub fn tr(language: Language, english: &'static str) -> &'static str {
    if language == Language::English {
        return english;
    }
    RUSSIAN
        .iter()
        .find(|(key, _)| *key == english)
        .map(|(_, value)| *value)
        .unwrap_or(english)
}

/// Translate a template and replace `{name}` placeholders with values.
pub fn tr_args(language: Language, english: &'static str, args: &[(&str, String)]) -> String {
    let mut text = tr(language, english).to_string();
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

/// Display name for a known base-game item. Modded ids keep their authored
/// name, while base items switch with the interface language.
pub fn item_name(language: Language, id: &str, authored: &str) -> String {
    if language == Language::English {
        return authored.to_string();
    }
    let translated = match id {
        "log" => "Бревно",
        "dirt" => "Земля",
        "stone" => "Камень",
        "sand" => "Песок",
        "copper" => "Медь",
        "coal" => "Уголь",
        "stick" => "Палка",
        "sharpened_stone" => "Заточенный камень",
        "workbench" => "Верстак",
        "wooden_axe" => "Деревянный топор",
        "stone_axe" => "Каменный топор",
        "wooden_pickaxe" => "Деревянная кирка",
        "stone_pickaxe" => "Каменная кирка",
        "wooden_shovel" => "Деревянная лопата",
        "stone_shovel" => "Каменная лопата",
        "diamond_shovel" => "Алмазная лопата",
        "raw_meat" => "Сырое мясо",
        "cooked_meat" => "Жареное мясо",
        "dried_meat" => "Вяленое мясо",
        "rotten_meat" => "Гнилое мясо",
        "berry" => "Ягода",
        _ => return authored.to_string(),
    };
    translated.to_string()
}

/// Writes `[ui] language` into a config file while preserving comments and
/// formatting. Uses the same temp-file-and-rename pattern as the launcher.
pub fn save_language(path: &Path, language: Language) -> Result<(), String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    let mut doc: toml_edit::DocumentMut = raw
        .parse()
        .map_err(|error| format!("Config syntax error in {}: {error}", path.display()))?;

    if doc.get("ui").is_none() {
        doc.as_table_mut().insert("ui", toml_edit::table());
    }
    let ui = doc
        .get_mut("ui")
        .and_then(|item| item.as_table_mut())
        .ok_or_else(|| "Config section [ui] is not a table".to_string())?;
    // Edit the existing value in place so the key's leading comment and
    // formatting survive. `Table::insert` would replace the decorated key.
    if let Some(existing) = ui.get_mut("language") {
        match existing.as_value_mut() {
            Some(value) => *value = toml_edit::Value::from(language.code()),
            None => *existing = toml_edit::value(language.code()),
        }
    } else {
        ui.insert("language", toml_edit::value(language.code()));
    }

    let text = doc.to_string();
    // Reject a broken document before replacing the real file.
    if text.parse::<toml_edit::DocumentMut>().is_err() {
        return Err("Edited config is not valid TOML".to_string());
    }

    let temp = path.with_extension("toml.lang.tmp");
    std::fs::write(&temp, text)
        .map_err(|error| format!("Could not write {}: {error}", temp.display()))?;
    std::fs::rename(&temp, path)
        .map_err(|error| format!("Could not replace {}: {error}", path.display()))?;
    Ok(())
}

/// Installs the bundled font and keeps a single source of truth for the
/// runtime language resource.
pub struct I18nPlugin;

impl Plugin for I18nPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, install_default_font);
    }
}

/// Bevy's built-in default font has no Cyrillic glyphs. Replacing the default
/// font slot makes every existing `Text` and `TextFont` inherit Manrope.
fn install_default_font(mut fonts: ResMut<Assets<Font>>) {
    let font = Font::from_bytes(include_bytes!("../assets/fonts/Manrope-Regular.ttf").to_vec());
    fonts
        .insert(bevy::asset::AssetId::default(), font)
        .expect("default font slot must accept the bundled font");
}

/// Includes launcher chrome, config field labels, game UI and notification
/// templates. Keys are the English source strings.
const RUSSIAN: &[(&str, &str)] = &[
    // ---------- launcher chrome ----------
    ("KEEP THE FIRE BURNING", "ПОДДЕРЖИВАЙ ОГОНЬ"),
    ("Home", "Главная"),
    ("Settings", "Настройки"),
    ("Mod Center", "Центр модов"),
    ("MOD ACTIVE", "АКТИВНЫЙ МОД"),
    ("MODS ACTIVE", "АКТИВНЫХ МОДОВ"),
    (
        "A DARK FANTASY SURVIVAL SANDBOX",
        "МРАЧНАЯ ФЭНТЕЗИ-ПЕСОЧНИЦА НА ВЫЖИВАНИЕ",
    ),
    ("Keep the fire\n", "Не дай огню\n"),
    ("burning.", "погаснуть."),
    (
        "The forest is ash. The fen breathes red. Gather what warmth you can, shape the ground beneath your feet, and do not let the dark find you unarmed.",
        "Лес обратился в пепел. Топь дышит красным. Соберите всё тепло, что сможете, измените землю под ногами и не позвольте тьме застать вас безоружными.",
    ),
    ("MOD CENTER", "ЦЕНТР МОДОВ"),
    (
        "MINE   ·   BUILD   ·   SURVIVE",
        "ДОБЫВАЙ   ·   СТРОЙ   ·   ВЫЖИВАЙ",
    ),
    ("ENTER THE WORLD", "ВОЙТИ В МИР"),
    (
        "The config is saved when you enter the world. Mods are applied on top.",
        "Конфиг сохраняется при входе в мир. Моды применяются поверх него.",
    ),
    ("THE FIRE", "ОГОНЬ"),
    ("BURNING", "ГОРИТ"),
    ("WORLD PROFILE", "ПРОФИЛЬ МИРА"),
    ("Seed", "Сид"),
    ("Fog visibility", "Видимость тумана"),
    ("Day cycle", "Цикл дня"),
    ("Mods", "Моды"),
    ("The base world, untouched.", "Базовый мир, без изменений."),
    ("CONFIGURE", "НАСТРОЙКА"),
    ("World tuning", "Настройка мира"),
    (
        "Every value writes back into the file without touching comments.",
        "Каждое значение записывается в файл без изменения комментариев.",
    ),
    (
        "Hold Shift for larger steps, Ctrl for fine steps.",
        "Shift — крупный шаг, Ctrl — точный.",
    ),
    ("WORLD", "МИР"),
    ("SURVIVAL", "ВЫЖИВАНИЕ"),
    ("SYSTEM", "СИСТЕМА"),
    ("OPEN CONFIG", "ОТКРЫТЬ КОНФИГ"),
    ("RELOAD", "ПЕРЕЗАГРУЗИТЬ"),
    ("SAVE", "СОХРАНИТЬ"),
    ("PLAY", "ИГРАТЬ"),
    ("LIBRARY", "БИБЛИОТЕКА"),
    ("CHECKING", "ПРОВЕРКА"),
    (
        "Drop a mod folder or a .toml manifest anywhere in this window to install it.",
        "Перетащите папку мода или файл .toml в любое место окна, чтобы установить его.",
    ),
    ("OPEN FOLDER", "ОТКРЫТЬ ПАПКУ"),
    ("NEW MOD", "НОВЫЙ МОД"),
    ("RESCAN", "ПЕРЕСКАНИРОВАТЬ"),
    ("INSTALLED", "УСТАНОВЛЕНО"),
    ("0 installed", "Установлено: 0"),
    ("0 enabled", "Включено: 0"),
    ("CONFIG ERROR", "ОШИБКА КОНФИГА"),
    ("CONFIG VALID", "КОНФИГ КОРРЕКТЕН"),
    ("No mods installed", "Моды не установлены"),
    (
        "Press NEW MOD for a starter pack, or drop a mod folder or .toml manifest here.",
        "Нажмите «Новый мод» для примера или перетащите сюда папку мода или .toml.",
    ),
    ("No config overrides", "Нет переопределений конфига"),
    ("No mod selected", "Мод не выбран"),
    (
        "Pick a pack from the library to inspect its manifest and load order.",
        "Выберите мод в библиотеке, чтобы посмотреть манифест и порядок загрузки.",
    ),
    ("Folder", "Папка"),
    ("Manifest", "Манифест"),
    (
        "No config overrides in this mod.",
        "Этот мод не переопределяет конфиг.",
    ),
    ("DISABLE", "ВЫКЛЮЧИТЬ"),
    ("ENABLE", "ВКЛЮЧИТЬ"),
    ("FOLDER", "ПАПКА"),
    ("CONFIRM REMOVE", "ПОДТВЕРДИТЬ УДАЛЕНИЕ"),
    ("REMOVE", "УДАЛИТЬ"),
    (
        "Load order is ascending priority: higher numbers are applied last and win overrides.",
        "Порядок загрузки — по возрастанию приоритета: большие числа применяются позже и побеждают.",
    ),
    ("LOAD ORDER", "ПОРЯДОК ЗАГРУЗКИ"),
    (
        "Lowest priority loads first.",
        "Первыми загружаются моды с меньшим приоритетом.",
    ),
    (
        "No mods active. The base config is used exactly as written.",
        "Нет активных модов. Базовый конфиг используется как есть.",
    ),
    // ---------- launcher status and messages ----------
    (
        "Ready. The base world is loaded.",
        "Готово. Базовый мир загружен.",
    ),
    (
        "Ready. {count} mods installed, {active} active.",
        "Готово. Установлено модов: {count}, активно: {active}.",
    ),
    (
        "Mod configuration error: {error}",
        "Ошибка конфигурации модов: {error}",
    ),
    (
        "{status}  ·  {count} unsaved changes",
        "{status}  ·  Несохранённых изменений: {count}",
    ),
    (
        "Saved, but the mod set is invalid: {error}",
        "Сохранено, но набор модов некорректен: {error}",
    ),
    ("Saved {path}.", "Сохранено: {path}."),
    ("Reloaded {path}.", "Перезагружено: {path}."),
    ("Config", "Конфиг"),
    (
        "Could not resolve {path}: {error}",
        "Не удалось определить путь {path}: {error}",
    ),
    (
        "Opened {path}. Use Reload after editing.",
        "Открыто: {path}. После правок нажмите «Перезагрузить».",
    ),
    (
        "The mod set is invalid: {error}",
        "Набор модов некорректен: {error}",
    ),
    ("Mod problem: {error}", "Проблема с модами: {error}"),
    (
        "Found {count} mods, {active} active.",
        "Найдено модов: {count}, активно: {active}.",
    ),
    (
        "Created an example mod. Edit its mod.toml, then press Rescan.",
        "Создан пример мода. Отредактируйте его mod.toml и нажмите «Пересканировать».",
    ),
    ("Installed {id}.", "Установлен мод: {id}."),
    (
        "Could not create {dir}: {error}",
        "Не удалось создать {dir}: {error}",
    ),
    ("Opened {path}.", "Открыто: {path}."),
    (
        "Press remove once more to confirm. This deletes the mod folder.",
        "Нажмите «Удалить» ещё раз. Папка мода будет удалена.",
    ),
    ("Unknown mod: {id}", "Неизвестный мод: {id}"),
    ("{name} disabled.", "{name}: выключен."),
    ("{name} enabled.", "{name}: включён."),
    ("Removed {name}.", "{name}: удалён."),
    (
        "The new example mod could not be read back",
        "Не удалось прочитать созданный пример мода",
    ),
    (
        "Language set to {language}.",
        "Язык переключён: {language}.",
    ),
    (
        "Could not save the language: {error}",
        "Не удалось сохранить язык: {error}",
    ),
    (
        "Could not read {path}: {error}",
        "Не удалось прочитать {path}: {error}",
    ),
    (
        "Could not find the game executable: {error}",
        "Не удалось найти исполняемый файл игры: {error}",
    ),
    (
        "Could not start the game: {error}",
        "Не удалось запустить игру: {error}",
    ),
    (
        "Could not start the editor: {error}",
        "Не удалось запустить редактор: {error}",
    ),
    (
        "Could not open {path}: {error}",
        "Не удалось открыть {path}: {error}",
    ),
    (
        "No file manager is available on this system.",
        "В этой системе нет файлового менеджера.",
    ),
    // ---------- categories ----------
    ("Window", "Окно"),
    ("Size of the game window.", "Размер игрового окна."),
    ("Player", "Игрок"),
    (
        "Movement, mouse look and the spawn point.",
        "Движение, обзор мышью и точка появления.",
    ),
    ("Physics", "Физика"),
    (
        "Gravity, jumping, body size and block collision.",
        "Гравитация, прыжок, размер тела и столкновения с блоками.",
    ),
    ("World", "Мир"),
    (
        "Terrain shape, caves and the world seed.",
        "Рельеф, пещеры и сид мира.",
    ),
    ("Sky", "Небо"),
    (
        "Atmosphere, sun, moon, stars and the day/night cycle.",
        "Атмосфера, солнце, луна, звёзды и цикл дня и ночи.",
    ),
    ("Biomes", "Биомы"),
    (
        "Dark forest, blood fen and ashen waste generation.",
        "Генерация тёмного леса, кровавой топи и пепельных пустошей.",
    ),
    ("Atmosphere", "Атмосфера"),
    (
        "Fog, ambient particles and sound.",
        "Туман, частицы и звук.",
    ),
    ("Needs", "Потребности"),
    (
        "Hunger, body temperature, fatigue and sprinting.",
        "Голод, температура тела, усталость и бег.",
    ),
    ("Spoilage", "Порча"),
    (
        "How long food stays fresh in the inventory.",
        "Как долго еда остаётся свежей в инвентаре.",
    ),
    ("Campfire", "Костёр"),
    (
        "Fire size, fuel, heat and light.",
        "Размер огня, топливо, тепло и свет.",
    ),
    ("Streaming", "Загрузка чанков"),
    (
        "How many chunks are loaded around the player.",
        "Сколько чанков загружается вокруг игрока.",
    ),
    ("Mining", "Добыча"),
    (
        "Mining speed, reach and tree felling.",
        "Скорость добычи, радиус и валка деревьев.",
    ),
    ("Building", "Строительство"),
    (
        "Placement distance and item cost.",
        "Дальность установки и расход предметов.",
    ),
    ("Crafting", "Крафт"),
    (
        "Workbench interaction range and cooldown.",
        "Дальность работы с верстаком и задержка.",
    ),
    ("Mobs", "Мобы"),
    (
        "Passive animals that wander the surface.",
        "Пассивные животные, бродящие по поверхности.",
    ),
    // ---------- field labels ----------
    ("Window width", "Ширина окна"),
    ("Base width in pixels", "Базовая ширина в пикселях"),
    ("Window height", "Высота окна"),
    ("Base height in pixels", "Базовая высота в пикселях"),
    ("Movement speed", "Скорость движения"),
    ("Units per second", "Единиц в секунду"),
    ("Mouse sensitivity", "Чувствительность мыши"),
    ("Mouse look sensitivity", "Чувствительность обзора мышью"),
    ("Spawn X", "Появление X"),
    ("Spawn position on the X axis", "Позиция появления по оси X"),
    ("Spawn Y", "Высота появления"),
    ("Spawn height", "Высота точки появления"),
    ("Spawn Z", "Появление Z"),
    ("Spawn position on the Z axis", "Позиция появления по оси Z"),
    ("Spawn clearing", "Расчистка спавна"),
    (
        "Terrain cleared around the spawn point",
        "Территория, расчищенная вокруг точки появления",
    ),
    ("Gravity", "Гравитация"),
    ("Downward acceleration", "Ускорение вниз"),
    ("Jump speed", "Скорость прыжка"),
    (
        "Upward velocity when jumping",
        "Начальная скорость прыжка вверх",
    ),
    ("Body half-width", "Полуширина тела"),
    (
        "Half-width of the collision box",
        "Половина ширины хитбокса",
    ),
    ("Body height", "Высота тела"),
    ("Full height of the collision box", "Полная высота хитбокса"),
    ("Eye height", "Высота глаз"),
    ("Camera height above the feet", "Высота камеры над ногами"),
    ("Step height", "Высота шага"),
    (
        "Automatic step-up height",
        "Автоматический подъём на ступень",
    ),
    ("Max fall speed", "Макс. скорость падения"),
    ("Terminal falling velocity", "Предельная скорость падения"),
    ("World seed", "Сид мира"),
    (
        "Seed for deterministic generation",
        "Сид детерминированной генерации",
    ),
    ("Terrain height", "Высота рельефа"),
    (
        "Maximum terrain height in voxels",
        "Максимальная высота рельефа в вокселях",
    ),
    ("Grass depth", "Глубина травы"),
    (
        "Grass layer thickness in voxels",
        "Толщина слоя травы в вокселях",
    ),
    ("Dirt depth", "Глубина земли"),
    (
        "Dirt layer thickness in voxels",
        "Толщина слоя земли в вокселях",
    ),
    ("Cave scale", "Масштаб пещер"),
    (
        "Perlin noise scale for caves",
        "Масштаб шума Перлина для пещер",
    ),
    ("Cave threshold", "Порог пещер"),
    (
        "Noise threshold that carves caves",
        "Порог шума, вырезающий пещеры",
    ),
    ("Terrain variation", "Перепад рельефа"),
    (
        "Height range of hills and rough ground",
        "Диапазон высот холмов и неровностей",
    ),
    ("Surface roughness", "Неровность поверхности"),
    (
        "Small-scale bumps on top of the hills",
        "Мелкие неровности поверх холмов",
    ),
    ("Sun intensity", "Интенсивность солнца"),
    (
        "Maximum directional sunlight",
        "Максимальный направленный свет",
    ),
    ("Day length", "Длина дня"),
    (
        "Seconds for one full day/night cycle",
        "Секунд на полный цикл дня и ночи",
    ),
    ("Start time", "Время старта"),
    (
        "Hour of day at spawn (0-24)",
        "Час суток при появлении (0–24)",
    ),
    ("Moon intensity", "Интенсивность луны"),
    (
        "Directional moonlight at night",
        "Направленный лунный свет ночью",
    ),
    ("Day ambient", "Дневная заливка"),
    ("Ambient fill light during the day", "Рассеянный свет днём"),
    ("Night ambient", "Ночная заливка"),
    ("Ambient fill light at night", "Рассеянный свет ночью"),
    ("Star brightness", "Яркость звёзд"),
    (
        "Brightness of the procedural star field",
        "Яркость процедурного звёздного неба",
    ),
    ("Biome scale", "Масштаб биомов"),
    (
        "Size of biome regions; smaller is larger",
        "Размер областей; меньше — крупнее",
    ),
    ("Forest threshold", "Порог леса"),
    (
        "Noise below this value is dark forest",
        "Шум ниже этого значения — тёмный лес",
    ),
    ("Fen threshold", "Порог топи"),
    (
        "Noise below this value is blood fen",
        "Шум ниже этого значения — кровавая топь",
    ),
    ("Forest tree density", "Плотность леса"),
    (
        "Tree spawn multiplier in the dark forest",
        "Множитель деревьев в тёмном лесу",
    ),
    ("Fen tree density", "Плотность топи"),
    (
        "Tree spawn multiplier in the blood fen",
        "Множитель деревьев в кровавой топи",
    ),
    ("Waste tree density", "Плотность пустоши"),
    (
        "Tree spawn multiplier in the ashen waste",
        "Множитель деревьев в пепельной пустоши",
    ),
    (
        "Distance before fog becomes thick",
        "Дистанция, после которой туман густеет",
    ),
    ("Ambient volume", "Громкость фона"),
    (
        "Volume of wind and distant drone",
        "Громкость ветра и далёкого гула",
    ),
    ("Fire volume", "Громкость огня"),
    ("Volume of campfire crackle", "Громкость треска костра"),
    ("Ambient motes", "Частицы фона"),
    (
        "Number of drifting ash and ember particles",
        "Количество пепла и угольков в воздухе",
    ),
    ("Fire particles", "Частицы огня"),
    (
        "Flames, embers and smoke per campfire",
        "Пламя, угольки и дым на костёр",
    ),
    ("Hunger drain", "Расход голода"),
    (
        "Hunger lost per second while idle",
        "Голод, теряемый в секунду без действий",
    ),
    ("Sprint speed", "Скорость бега"),
    (
        "Movement multiplier while sprinting",
        "Множитель движения во время бега",
    ),
    ("Sprint hunger", "Голод при беге"),
    (
        "Hunger drain multiplier while sprinting",
        "Множитель расхода голода при беге",
    ),
    ("Walk fatigue", "Усталость ходьбы"),
    (
        "Fatigue gained per second while walking",
        "Усталость в секунду при ходьбе",
    ),
    ("Sprint fatigue", "Усталость бега"),
    (
        "Fatigue gained per second while sprinting",
        "Усталость в секунду при беге",
    ),
    ("Work fatigue", "Усталость работы"),
    (
        "Fatigue gained per second while mining",
        "Усталость в секунду при добыче",
    ),
    ("Fatigue recovery", "Восстановление сил"),
    (
        "Fatigue recovered per second while resting",
        "Усталость, восстанавливаемая в секунду",
    ),
    ("Fatigue penalty", "Штраф усталости"),
    (
        "Move speed lost at maximum fatigue",
        "Потеря скорости при максимальной усталости",
    ),
    ("Day temperature", "Дневная температура"),
    (
        "Body temperature target during the day",
        "Температура тела днём",
    ),
    ("Night temperature", "Ночная температура"),
    ("Body temperature target at night", "Температура тела ночью"),
    ("Campfire warmth", "Тепло костра"),
    (
        "Temperature added next to a campfire",
        "Температура рядом с костром",
    ),
    ("Raw meat", "Сырое мясо"),
    (
        "Seconds before raw meat spoils",
        "Секунд до порчи сырого мяса",
    ),
    ("Cooked meat", "Жареное мясо"),
    (
        "Seconds before cooked meat spoils",
        "Секунд до порчи жареного мяса",
    ),
    ("Dried meat", "Вяленое мясо"),
    (
        "Seconds before dried meat spoils",
        "Секунд до порчи вяленого мяса",
    ),
    ("Branches needed", "Нужно веток"),
    (
        "Minimum branches for a campfire",
        "Минимум веток для костра",
    ),
    ("Branch radius", "Радиус сбора"),
    (
        "Voxel radius used to gather branches",
        "Радиус в вокселях для сбора веток",
    ),
    ("Branch burn time", "Время горения ветки"),
    (
        "Seconds of fire from one branch",
        "Секунд огня с одной ветки",
    ),
    ("Maximum fuel", "Максимум топлива"),
    (
        "Longest burn time after refuelling",
        "Максимальное время горения после заправки",
    ),
    ("Heat radius", "Радиус тепла"),
    (
        "How far campfire warmth reaches",
        "Как далеко распространяется тепло костра",
    ),
    ("Light intensity", "Сила света"),
    (
        "Campfire light power in lumens",
        "Мощность света костра в люменах",
    ),
    ("Light range", "Дальность света"),
    (
        "Campfire light cut-off distance",
        "Дистанция, на которой свет костра гаснет",
    ),
    ("Interaction cooldown", "Задержка действия"),
    (
        "Delay between campfire interactions",
        "Пауза между действиями с костром",
    ),
    ("Load radius", "Радиус загрузки"),
    (
        "Chunks loaded around the player",
        "Чанки, загружаемые вокруг игрока",
    ),
    ("Unload radius", "Радиус выгрузки"),
    (
        "Chunks unloaded beyond this distance",
        "Чанки, выгружаемые за этой дистанцией",
    ),
    ("Vertical radius", "Вертикальный радиус"),
    (
        "Chunks loaded above and below",
        "Чанки, загружаемые сверху и снизу",
    ),
    ("Mining damage", "Урон добычи"),
    ("Base damage per second", "Базовый урон в секунду"),
    ("Mining reach", "Дальность добычи"),
    ("Maximum mining distance", "Максимальная дистанция добычи"),
    ("Tree hits", "Удары по дереву"),
    (
        "Hits to fell a tree without an axe",
        "Удары, чтобы свалить дерево без топора",
    ),
    ("Placement reach", "Дальность установки"),
    (
        "Maximum placement distance",
        "Максимальная дистанция установки",
    ),
    ("Items per placement", "Предметов на установку"),
    (
        "Items spent per placed object",
        "Предметы, расходуемые за одну установку",
    ),
    ("Crafting reach", "Дальность крафта"),
    (
        "Maximum workbench interaction distance",
        "Максимальная дистанция до верстака",
    ),
    ("Crafting cooldown", "Задержка крафта"),
    (
        "Delay between crafting actions",
        "Пауза между действиями крафта",
    ),
    ("Animal count", "Количество животных"),
    (
        "Maximum animals alive at once",
        "Максимум животных одновременно",
    ),
    ("Spawn interval", "Интервал появления"),
    (
        "Seconds between animal spawn attempts",
        "Секунд между попытками появления животных",
    ),
    ("Spawn near", "Появление рядом"),
    (
        "Closest animal spawn distance",
        "Ближайшая дистанция появления животных",
    ),
    ("Spawn far", "Появление далеко"),
    (
        "Farthest animal spawn distance",
        "Дальняя дистанция появления животных",
    ),
    ("Despawn distance", "Дистанция удаления"),
    (
        "Animals farther away than this disappear",
        "Животные дальше этой дистанции исчезают",
    ),
    ("Walk speed", "Скорость брождения"),
    ("Animal wandering speed", "Скорость брождения животных"),
    ("Flee speed", "Скорость бегства"),
    ("Animal running speed", "Скорость бега животных"),
    ("Strike damage", "Урон удара"),
    (
        "Damage dealt by one player strike",
        "Урон от одного удара игрока",
    ),
    // ---------- game UI ----------
    ("Debug", "Отладка"),
    ("Chunks", "Чанки"),
    ("Voxels", "Воксели"),
    ("Time", "Время"),
    (
        "You wake up at the spawn.",
        "Вы просыпаетесь на точке появления.",
    ),
    ("Workbench", "Верстак"),
    ("Choose a tool to craft", "Выберите инструмент для крафта"),
    ("Cancel", "Отмена"),
    (
        "[{min}-{max}] or click  |  [Esc] Cancel",
        "[{min}–{max}] или клик  |  [Esc] Отмена",
    ),
    ("Food spoiled in your pack.", "Еда в сумке испортилась."),
    ("Cow", "Корова"),
    ("Pig", "Свинья"),
    ("Chicken", "Курица"),
    (
        "{animal}: raw meat +{count}",
        "{animal}: сырое мясо +{count}",
    ),
    (
        "The pack is full. The meat was lost.",
        "Рюкзак полон. Мясо потеряно.",
    ),
    ("Nothing to eat in hand.", "В руке нечего есть."),
    (
        "Spoiled food cannot be eaten.",
        "Испорченную еду есть нельзя.",
    ),
    ("That is not food.", "Это не еда."),
    ("That food cannot be eaten.", "Эту еду нельзя есть."),
    (
        "Ate {name} (+{hunger} hunger).",
        "Съедено: {name} (+{hunger} к сытости).",
    ),
    (
        "Campfire lit. {count} branch(es) burn down into coal.",
        "Костёр зажжён. Веток сгорит в угли: {count}.",
    ),
    (
        "No room for cooked food.",
        "Нет места для приготовленной еды.",
    ),
    ("The campfire made {name}.", "Костёр приготовил: {name}."),
    (
        "The campfire is already fully fueled.",
        "Костёр уже полностью заправлен.",
    ),
    (
        "Added {name} to the campfire.",
        "В костёр добавлено: {name}.",
    ),
    (
        "Move away or clear some space for a campfire.",
        "Отойдите или освободите место для костра.",
    ),
    (
        "A campfire burned out and left coal.",
        "Костёр прогорел и оставил уголь.",
    ),
    ("{count} installed", "Установлено: {count}"),
    ("{count} enabled", "Включено: {count}"),
    ("{count} active", "Активно: {count}"),
    ("{count} PARAMETERS", "ПАРАМЕТРОВ: {count}"),
    ("{count} m", "{count} м"),
    ("{count} min", "{count} мин"),
    ("{count}° warmth", "{count}° тепла"),
    ("{count} m of firelight", "{count} м света"),
    ("P{priority}", "П{priority}"),
    ("v{version}", "вер. {version}"),
    ("by {author}", "автор: {author}"),
    ("Manifest error: {error}", "Ошибка манифеста: {error}"),
    ("Overrides  {sections}", "Переопределения  {sections}"),
    ("Overrides: {sections}", "Переопределения: {sections}"),
    ("ERROR", "ОШИБКА"),
    ("ON", "ВКЛ"),
    ("OFF", "ВЫКЛ"),
    ("ENABLED", "ВКЛЮЧЁН"),
    ("DISABLED", "ВЫКЛЮЧЕН"),
    ("PRIORITY {priority}", "ПРИОРИТЕТ {priority}"),
    ("{count} PATCHES", "ПАТЧЕЙ: {count}"),
    ("{count} ACTIVE", "АКТИВНО: {count}"),
    // ---------- pause menu ----------
    ("PAUSED", "ПАУЗА"),
    ("The fire waits.", "Костёр ждёт."),
    (
        "The world is frozen while this menu is open.",
        "Мир замер, пока открыто это меню.",
    ),
    ("LANGUAGE", "ЯЗЫК"),
    ("Resume", "Продолжить"),
    ("Quit to desktop", "Выйти в рабочий стол"),
    ("Esc — resume", "Esc — продолжить"),
    ("Controls", "Управление"),
    (
        "WASD — move · Shift — sprint · Space — jump",
        "WASD — движение · Shift — бег · Space — прыжок",
    ),
    (
        "LMB — mine / use · RMB — build / hew · F — eat",
        "ЛКМ — добыча / использовать · ПКМ — строить / рубить · F — есть",
    ),
    (
        "Wheel — hotbar pages · 1–0 — slots · Esc — pause",
        "Колесо — страницы панели · 1–0 — слоты · Esc — пауза",
    ),
    ("Language saved.", "Язык сохранён."),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_codes_round_trip() {
        for language in Language::ALL {
            assert_eq!(Language::parse(language.code()), Some(language));
        }
        assert_eq!(Language::parse("RU"), Some(Language::Russian));
        assert!(Language::parse("de").is_none());
    }

    #[test]
    fn russian_table_is_complete_and_not_a_stub() {
        for (english, russian) in RUSSIAN {
            assert!(!english.is_empty());
            assert!(!russian.is_empty(), "empty translation for {english}");
            assert_ne!(english, russian, "untranslated entry: {english}");
        }
    }

    #[test]
    fn placeholders_match_between_languages() {
        fn names(text: &str) -> Vec<&str> {
            text.split('{')
                .skip(1)
                .filter_map(|part| part.split('}').next())
                .collect()
        }
        for (english, russian) in RUSSIAN {
            assert_eq!(
                names(english),
                names(russian),
                "placeholder mismatch for {english}"
            );
        }
    }

    #[test]
    fn item_names_translate_known_ids_and_keep_mods() {
        assert_eq!(item_name(Language::Russian, "stick", "Stick"), "Палка");
        assert_eq!(
            item_name(Language::Russian, "moon_stone", "Moon Stone"),
            "Moon Stone"
        );
        assert_eq!(item_name(Language::English, "stick", "Stick"), "Stick");
    }
}
