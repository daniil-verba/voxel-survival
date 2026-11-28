use bevy::prelude::*;

fn setup_crosshair(mut commands: Commands) {
    commands
        .spawn((Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(50.0),
            top: Val::Percent(50.0),
            width: Val::Px(20.0),
            height: Val::Px(20.0),
            ..default()
        },))
        .with_children(|parent| {
            // Горизонтальная линия
            parent.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(9.0),
                    width: Val::Px(20.0),
                    height: Val::Px(2.0),
                    ..default()
                },
                BackgroundColor(Color::WHITE),
            ));

            // Вертикальная линия
            parent.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(9.0),
                    top: Val::Px(0.0),
                    width: Val::Px(2.0),
                    height: Val::Px(20.0),
                    ..default()
                },
                BackgroundColor(Color::WHITE),
            ));
        });
}

pub struct UsInPlugin;

impl Plugin for UsInPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_crosshair);
    }
}
