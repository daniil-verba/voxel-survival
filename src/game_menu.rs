//! In-game pause overlay with resume, language switching and quit.
//!
//! Opening the menu pauses Bevy's virtual clock, so movement, survival,
//! crafting and atmosphere systems freeze together while the UI stays live.

use std::path::Path;

use bevy::{
    app::AppExit,
    picking::hover::Hovered,
    prelude::*,
    ui::Pressed,
    ui_widgets::{Activate, ActivateOnPress, Button as UiButton},
};

use crate::{
    config::config_path,
    crafting::CraftingState,
    i18n::{self, Language, Localization},
};

const BG_DEEP: Color = Color::srgb(0.035, 0.032, 0.029);
const PANEL: Color = Color::srgb(0.078, 0.068, 0.058);
const CARD: Color = Color::srgb(0.115, 0.100, 0.084);
const CARD_HOVER: Color = Color::srgb(0.157, 0.137, 0.112);
const STROKE: Color = Color::srgb(0.235, 0.200, 0.157);
const ACCENT: Color = Color::srgb(0.910, 0.659, 0.341);
const ACCENT_BRIGHT: Color = Color::srgb(0.957, 0.745, 0.451);
const ACCENT_DARK: Color = Color::srgb(0.290, 0.200, 0.118);
const TEXT: Color = Color::srgb(0.937, 0.910, 0.871);
const MUTED: Color = Color::srgb(0.608, 0.565, 0.518);
const FAINT: Color = Color::srgb(0.424, 0.392, 0.357);
const DANGER: Color = Color::srgb(0.757, 0.353, 0.306);
const SUCCESS: Color = Color::srgb(0.490, 0.749, 0.459);

#[derive(Resource, Default)]
pub struct PauseState {
    pub open: bool,
}

#[derive(Resource, Default)]
struct PauseNotice {
    text: Option<String>,
    error: bool,
}

impl PauseNotice {
    fn clear(&mut self) {
        self.text = None;
        self.error = false;
    }

    fn saved(&mut self, text: String) {
        self.text = Some(text);
        self.error = false;
    }

    fn failed(&mut self, text: String) {
        self.text = Some(text);
        self.error = true;
    }
}

#[derive(Component)]
struct PauseRoot;

#[derive(Component)]
struct PausePanel;

#[derive(Component, Clone, Copy)]
struct MenuPalette {
    normal: Color,
    hover: Color,
    pressed: Color,
    border_normal: Color,
    border_hover: Color,
}

impl MenuPalette {
    fn new(
        normal: Color,
        hover: Color,
        pressed: Color,
        border_normal: Color,
        border_hover: Color,
    ) -> Self {
        Self {
            normal,
            hover,
            pressed,
            border_normal,
            border_hover,
        }
    }
}

#[derive(Clone, Copy)]
enum PauseAction {
    Resume,
    Quit,
}

#[derive(Component)]
struct PauseButton(PauseAction);

#[derive(Component)]
struct PauseLanguageButton(Language);

fn text_bundle(text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        Pickable::IGNORE,
    )
}

fn setup_pause_menu(mut commands: Commands, localization: Res<Localization>) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                display: Display::None,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.012, 0.010, 0.009, 0.72)),
            GlobalZIndex(200),
            PauseRoot,
            Pickable::default(),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(444.0),
                    padding: UiRect::all(Val::Px(24.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(12.0),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(16.0)),
                    ..default()
                },
                BackgroundColor(PANEL),
                BorderColor::all(STROKE),
                BoxShadow::new(
                    Color::srgba(0.0, 0.0, 0.0, 0.55),
                    Val::Px(0.0),
                    Val::Px(22.0),
                    Val::Px(0.0),
                    Val::Px(36.0),
                ),
                PausePanel,
                Pickable::default(),
            ))
            .with_children(|panel| {
                fill_pause_panel(panel, localization.language, None);
            });
        });
}

fn fill_pause_panel(
    panel: &mut ChildSpawnerCommands<'_>,
    language: Language,
    notice: Option<(&str, Color)>,
) {
    panel.spawn(text_bundle(language_tr(language, "PAUSED"), 10.0, ACCENT));
    panel.spawn(text_bundle(
        language_tr(language, "The fire waits."),
        30.0,
        TEXT,
    ));
    panel.spawn(text_bundle(
        language_tr(language, "The world is frozen while this menu is open."),
        11.0,
        MUTED,
    ));

    spawn_divider(panel);

    panel.spawn(text_bundle(language_tr(language, "LANGUAGE"), 9.0, FAINT));
    panel
        .spawn(Node {
            width: Val::Percent(100.0),
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|row| {
            for option in Language::ALL {
                spawn_language_button(row, language, option);
            }
        });

    spawn_divider(panel);

    spawn_action_button(
        panel,
        language_tr(language, "Resume"),
        PauseAction::Resume,
        MenuPalette::new(ACCENT, ACCENT_BRIGHT, ACCENT_DARK, ACCENT, ACCENT_BRIGHT),
        BG_DEEP,
        44.0,
    );
    spawn_action_button(
        panel,
        language_tr(language, "Quit to desktop"),
        PauseAction::Quit,
        MenuPalette::new(CARD, CARD_HOVER, CARD, STROKE, DANGER),
        TEXT,
        42.0,
    );

    if let Some((notice, color)) = notice {
        panel.spawn(text_bundle(notice, 9.5, color));
    }

    panel
        .spawn(Node {
            width: Val::Percent(100.0),
            margin: UiRect::top(Val::Px(4.0)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(3.0),
            ..default()
        })
        .with_children(|controls| {
            controls.spawn(text_bundle(language_tr(language, "Controls"), 9.0, FAINT));
            controls.spawn(text_bundle(
                language_tr(language, "WASD — move · Shift — sprint · Space — jump"),
                9.0,
                MUTED,
            ));
            controls.spawn(text_bundle(
                language_tr(language, "LMB — mine / use · RMB — build / hew · F — eat"),
                9.0,
                MUTED,
            ));
            controls.spawn(text_bundle(
                language_tr(language, "Wheel — hotbar pages · 1–0 — slots · Esc — pause"),
                9.0,
                MUTED,
            ));
        });

    panel.spawn(text_bundle(
        language_tr(language, "Esc — resume"),
        9.0,
        FAINT,
    ));
}

fn language_tr(language: Language, english: &'static str) -> &'static str {
    i18n::tr(language, english)
}

fn spawn_divider(parent: &mut ChildSpawnerCommands<'_>) {
    parent.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(1.0),
            margin: UiRect::vertical(Val::Px(2.0)),
            ..default()
        },
        BackgroundColor(STROKE),
        Pickable::IGNORE,
    ));
}

fn spawn_language_button(
    parent: &mut ChildSpawnerCommands<'_>,
    current: Language,
    option: Language,
) {
    let active = current == option;
    let (normal, hover, border, border_hover, text_color) = if active {
        (ACCENT_DARK, CARD_HOVER, ACCENT, ACCENT_BRIGHT, TEXT)
    } else {
        (CARD, CARD_HOVER, STROKE, ACCENT, MUTED)
    };
    parent
        .spawn((
            UiButton,
            Hovered::default(),
            ActivateOnPress,
            PauseLanguageButton(option),
            Node {
                flex_grow: 1.0,
                height: Val::Px(36.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(normal),
            BorderColor::all(border),
            MenuPalette::new(normal, hover, normal, border, border_hover),
        ))
        .with_child(text_bundle(option.native_name(), 11.0, text_color));
}

fn spawn_action_button(
    parent: &mut ChildSpawnerCommands<'_>,
    label: &str,
    action: PauseAction,
    palette: MenuPalette,
    text_color: Color,
    height: f32,
) {
    parent
        .spawn((
            UiButton,
            Hovered::default(),
            ActivateOnPress,
            PauseButton(action),
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(height),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(palette.normal),
            BorderColor::all(palette.border_normal),
            palette,
        ))
        .with_child(text_bundle(label, 12.5, text_color));
}

fn toggle_pause(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut pause: ResMut<PauseState>,
    mut crafting: ResMut<CraftingState>,
    mut notice: ResMut<PauseNotice>,
) {
    if !keyboard.just_pressed(KeyCode::Escape) {
        return;
    }
    if pause.open {
        pause.open = false;
        notice.clear();
        return;
    }
    if crafting.menu.is_some() {
        crafting.menu = None;
        return;
    }
    pause.open = true;
    notice.clear();
}

fn sync_pause_time(pause: Res<PauseState>, mut time: ResMut<Time<Virtual>>) {
    if pause.open {
        time.pause();
    } else {
        time.unpause();
    }
}

fn sync_pause_visibility(pause: Res<PauseState>, mut roots: Query<&mut Node, With<PauseRoot>>) {
    let display = if pause.open {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut roots {
        if node.display != display {
            node.display = display;
        }
    }
}

fn refresh_pause_panel(
    mut commands: Commands,
    localization: Res<Localization>,
    notice: Res<PauseNotice>,
    mut last: Local<Option<(Language, Option<String>, bool)>>,
    panels: Query<Entity, With<PausePanel>>,
) {
    let state = (localization.language, notice.text.clone(), notice.error);
    if last.as_ref() == Some(&state) {
        return;
    }
    if last.is_none() {
        *last = Some(state);
        return;
    }
    *last = Some(state);

    let Ok(panel) = panels.single() else {
        return;
    };
    commands.entity(panel).despawn_children();
    let message = notice
        .text
        .as_deref()
        .map(|text| (text, if notice.error { DANGER } else { SUCCESS }));
    commands.entity(panel).with_children(|panel| {
        fill_pause_panel(panel, localization.language, message);
    });
}

fn update_menu_button_styles(
    mut buttons: Query<
        (
            Has<Pressed>,
            &Hovered,
            &MenuPalette,
            &mut BackgroundColor,
            Option<&mut BorderColor>,
        ),
        With<UiButton>,
    >,
) {
    for (pressed, hovered, palette, mut background, border) in &mut buttons {
        let (color, border_color) = if pressed {
            (palette.pressed, palette.border_hover)
        } else if hovered.0 {
            (palette.hover, palette.border_hover)
        } else {
            (palette.normal, palette.border_normal)
        };
        *background = BackgroundColor(color);
        if let Some(mut border) = border {
            *border = BorderColor::all(border_color);
        }
    }
}

fn on_pause_action(
    activate: On<Activate>,
    buttons: Query<&PauseButton>,
    mut pause: ResMut<PauseState>,
    mut notice: ResMut<PauseNotice>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(button) = buttons.get(activate.entity) else {
        return;
    };
    match button.0 {
        PauseAction::Resume => {
            pause.open = false;
            notice.clear();
        }
        PauseAction::Quit => {
            exit.write(AppExit::Success);
        }
    }
}

fn on_language_click(
    activate: On<Activate>,
    buttons: Query<&PauseLanguageButton>,
    mut localization: ResMut<Localization>,
    mut notice: ResMut<PauseNotice>,
) {
    let Ok(button) = buttons.get(activate.entity) else {
        return;
    };
    if localization.language == button.0 {
        return;
    }
    localization.language = button.0;
    let path = config_path();
    match i18n::save_language(Path::new(&path), button.0) {
        Ok(()) => {
            notice.saved(i18n::tr(button.0, "Language saved.").to_string());
        }
        Err(error) => {
            notice.failed(i18n::tr_args(
                button.0,
                "Could not save the language: {error}",
                &[("error", error)],
            ));
        }
    }
}

fn start_paused_if_requested(mut pause: ResMut<PauseState>) {
    if std::env::var_os("VOXEL_GAME_PAUSED").is_some() {
        pause.open = true;
    }
}

pub struct GameMenuPlugin;

impl Plugin for GameMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PauseState>()
            .init_resource::<PauseNotice>()
            .add_systems(
                Startup,
                (setup_pause_menu, start_paused_if_requested).chain(),
            )
            .add_systems(
                Update,
                (
                    toggle_pause,
                    sync_pause_time,
                    sync_pause_visibility,
                    refresh_pause_panel,
                    update_menu_button_styles,
                ),
            )
            .add_observer(on_pause_action)
            .add_observer(on_language_click);
    }
}
