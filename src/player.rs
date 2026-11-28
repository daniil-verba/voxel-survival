// Импортируем всё из prelude Bevy (основные типы: App, Commands, Query, Vec3 и т.д.)
// + специфичные типы для мыши и настроек окна
use bevy::{input::mouse::MouseMotion, prelude::*};
//use bevy::math::;
use crate::voxel::*;

// ============================================================
// КОНСТАНТЫ — настраиваемые параметры игры
// ============================================================
// Почему константы, а не хардкод в коде? Чтобы менять настройки
// в одном месте, не лазя по всему файлу.

const DEFAULT_MOVE_SPEED: f32 = 10.0; // Скорость движения (юнитов/сек)
const DEFAULT_SENSITIVITY: f32 = 0.02; // Чувствительность мыши

const CAMERA_POS_X: f32 = PLAYER_SPAWN_X; // Согласовано с зоной без деревьев
const CAMERA_POS_Y: f32 = 6.6; // Над воксельной поверхностью: верх ~4.875 + рост 1.75
const CAMERA_POS_Z: f32 = PLAYER_SPAWN_Z; // У края мира, чтобы сразу видеть воксельный ландшафт

// ============================================================
// РЕСУРСЫ — глобальные данные, существующие в единственном экземпляре
// ============================================================

#[derive(Resource)]
struct CameraSettings {
    sensitivity: f32,
    move_speed: f32,
}

#[derive(Resource)]
struct CameraAngles {
    yaw: f32,   // Поворот влево-вправо (вокруг оси Y)
    pitch: f32, // Наклон вверх-вниз (вокруг оси X)
}

// Реализация Default нужна, чтобы Bevy мог создать ресурс через .init_resource()
// Без этого компилятор не знает, какие значения подставить по умолчанию.
impl Default for CameraSettings {
    fn default() -> Self {
        Self {
            sensitivity: DEFAULT_SENSITIVITY,
            move_speed: DEFAULT_MOVE_SPEED,
        }
    }
}

impl Default for CameraAngles {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
        }
    }
}

// ============================================================
// КОМПОНЕНТЫ — данные, прикреплённые к конкретным сущностям
// ============================================================
// Component в Bevy = поле в GameObject из Unity.
// Маркер Player — это "бирка", чтобы Query мог найти именно камеру игрока,
// а не другие камеры (если они появятся).

#[derive(Component)]
struct Player;

// ============================================================
// SETUP — создание начальной сцены
// ============================================================
fn setup_camera(mut commands: Commands) {
    // commands.spawn() создаёт новую сущность (Entity) и возвращает её ID.
    // В скобках — кортеж компонентов, которые мы "навешиваем" на сущность.
    // Camera3d — говорит рендеру "это 3D-камера"
    // Transform — хранит позицию и поворот
    // Player — маркер, чтобы потом найти эту камеру через Query
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(CAMERA_POS_X, CAMERA_POS_Y, CAMERA_POS_Z),
        Player,
    ));
}

// ============================================================
// КАМЕРА — вращение мышью
// ============================================================
fn camera_look(
    mut mouse_motion: MessageReader<MouseMotion>, // Поток событий мыши
    mut query: Query<&mut Transform, With<Player>>, // Находим камеру по маркеру
    setting: Res<CameraSettings>,                 // Глобальные настройки
    mut angles: ResMut<CameraAngles>,             // Глобальные углы (mutable, т.к. меняем)
) {
    // Получаем Transform камеры. single_mut() — "я уверен, что такая сущность одна".
    let mut transform = query.single_mut().unwrap();

    // Читаем все события движения мыши за этот кадр
    for event in mouse_motion.read() {
        // delta.x — горизонтальное движение мыши (пиксели)
        // delta.y — вертикальное движение мыши
        // Умножаем на sensitivity, чтобы контролировать скорость поворота
        angles.yaw -= event.delta.x * setting.sensitivity;
        angles.pitch -= event.delta.y * setting.sensitivity;

        // Ограничиваем pitch, чтобы камера не перевернулась вверх ногами
        // -1.5 и 1.5 радиан ≈ ±85 градусов
        angles.pitch = angles.pitch.clamp(-1.5, 1.5);

        // Собираем кватернион поворота из углов Эйлера
        // YXZ — порядок вращения: сначала yaw (Y), потом pitch (X), roll = 0
        transform.rotation = Quat::from_euler(EulerRot::YXZ, angles.yaw, angles.pitch, 0.0);
    }
}

// ============================================================
// ДВИЖЕНИЕ — WASD относительно направления камеры
// ============================================================
fn camera_movement(
    keyboard: Res<ButtonInput<KeyCode>>, // Состояние клавиатуры
    mut query: Query<&mut Transform, With<Player>>,
    setting: Res<CameraSettings>,
    time: Res<Time>, // Нужно для delta_secs, чтобы скорость не зависела от FPS
) {
    // Скорость умножаем на delta_secs — это время между кадрами в секундах.
    // Если FPS = 60, delta_secs ≈ 0.016. Если FPS = 120, delta_secs ≈ 0.008.
    // Так камера пройдёт одинаковое расстояние за секунду при любом FPS.
    let speed = setting.move_speed * time.delta_secs();
    let mut transform = query.single_mut().unwrap();

    // Получаем вектор "вперёд" относительно камеры
    // forward() возвращает Dir3 (направленный вектор), конвертируем в Vec3
    let mut forward = transform.forward().as_vec3();
    forward.y = 0.0; // Обнуляем Y, чтобы не двигаться вверх/вниз при взгляде в пол
    forward = forward.normalize_or_zero(); // Нормализуем (длина = 1)

    // Получаем вектор "вправо" относительно камеры
    let mut right = transform.right().as_vec3();
    right.y = 0.0;
    right = right.normalize_or_zero();

    // Начинаем с нулевого вектора — это нейтральный элемент для сложения
    let mut move_dir = Vec3::ZERO;

    // Накапливаем направления от нажатых клавиш
    if keyboard.pressed(KeyCode::KeyW) {
        move_dir += forward;
    } // Вперёд
    if keyboard.pressed(KeyCode::KeyA) {
        move_dir -= right;
    } // Влево
    if keyboard.pressed(KeyCode::KeyD) {
        move_dir += right;
    } // Вправо
    if keyboard.pressed(KeyCode::KeyS) {
        move_dir -= forward;
    } // Назад

    // Если что-то нажато (длина вектора > 0), нормализуем и двигаем
    // Нормализация нужна, чтобы диагональ (W+D) не была быстрее прямой в √2 раз
    if move_dir.length_squared() > 0.0 {
        move_dir = move_dir.normalize();
        transform.translation += move_dir * speed;
    }

    // Вывод позиции только в debug-сборке (cargo run), в release код убирается
    #[cfg(debug_assertions)]
    println!("CameraPosition: {}", transform.translation);
}

// ============================================================
// ВЫХОД — закрытие игры по Escape
// ============================================================
fn escape_to_exit(keyboard: Res<ButtonInput<KeyCode>>, mut exit: MessageWriter<AppExit>) {
    // just_pressed срабатывает один раз при нажатии (не каждый кадр, пока зажата)
    if keyboard.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success); // Отправляем сообщение о выходе
    }
}

// Подключение плагинов для инициализации ресурсов
pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        // Регистрируем ресурсы — Bevy создаст их один раз при старте
        app.init_resource::<CameraSettings>()
            .init_resource::<CameraAngles>()
            // Startup — системы, которые выполняются один раз при запуске
            .add_systems(Startup, setup_camera)
            .add_systems(Startup, setup_debug_ui)
            // Update — системы, которые выполняются каждый кадр
            .add_systems(
                Update,
                (
                    camera_look,
                    camera_movement,
                    escape_to_exit,
                    update_debug_ui,
                ),
            );
    }
}

#[derive(Component)]
struct DebugText;

fn setup_debug_ui(mut commands: Commands) {
    commands.spawn((
        Text::new("Debug"),
        TextFont {
            font_size: bevy::text::FontSize::Px(16.0),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(10.0),
            left: Val::Px(10.0),
            ..default()
        },
        DebugText,
    ));
}

fn update_debug_ui(
    diagnostic: Res<bevy::diagnostic::DiagnosticsStore>,
    voxel_world: Res<VoxelWorld>,
    mut query: Query<&mut Text, With<DebugText>>,
) {
    let Ok(mut text) = query.single_mut() else {
        return;
    };

    let fps = diagnostic
        .get(&bevy::diagnostic::FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|fps| fps.smoothed())
        .unwrap_or(0.0);
    let chunk_count = voxel_world.chunk_count();
    let voxel_count = voxel_world.voxel_count();

    // В Bevy 0.20 Text хранит строку напрямую
    *text = Text::new(format!(
        "FPS: {:.0}\nChunks: {}\nVoxels: {}",
        fps, chunk_count, voxel_count
    ));
}
