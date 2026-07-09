use bevy::prelude::*;

use crate::app::resources::{GameFont, PlayMode, SelectedMode};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_DARK, BUTTON, BUTTON_HOVER, TEXT, TEXT_DIM, menu_button_node, root_node,
};

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::MainMenu), spawn_main_menu)
            .add_systems(OnExit(AppState::MainMenu), cleanup_menu)
            .add_systems(
                Update,
                (menu_button_interaction, handle_menu_actions).run_if(in_state(AppState::MainMenu)),
            );
    }
}

#[derive(Component)]
struct MenuRoot;

#[derive(Component, Clone, Copy)]
enum MenuAction {
    SinglePlayer,
    Multiplayer,
    Quit,
}

fn spawn_main_menu(mut commands: Commands, font: Res<GameFont>) {
    let font = font.0.clone();

    commands
        .spawn((MenuRoot, root_node(), BackgroundColor(BG_DARK)))
        .with_children(|parent| {
            parent.spawn((
                Text::new("PVPE"),
                TextFont {
                    font: font.clone(),
                    font_size: 72.0,
                    ..default()
                },
                TextColor(ACCENT),
            ));
            parent.spawn((
                Text::new("单词拳皇 · 儿童英语对战"),
                TextFont {
                    font: font.clone(),
                    font_size: 28.0,
                    ..default()
                },
                TextColor(TEXT),
            ));
            parent.spawn((
                Text::new("拼对单词发动招式，击败对手！"),
                TextFont {
                    font: font.clone(),
                    font_size: 18.0,
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));

            spawn_btn(parent, &font, "单机闯关", MenuAction::SinglePlayer);
            spawn_btn(parent, &font, "双人对决（局域网）", MenuAction::Multiplayer);
            spawn_btn(parent, &font, "退出", MenuAction::Quit);
        });
}

fn spawn_btn(parent: &mut ChildBuilder, font: &Handle<Font>, label: &str, action: MenuAction) {
    parent
        .spawn((
            Button,
            menu_button_node(),
            BackgroundColor(BUTTON),
            BorderColor(ACCENT),
            action,
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(label),
                TextFont {
                    font: font.clone(),
                    font_size: 22.0,
                    ..default()
                },
                TextColor(TEXT),
            ));
        });
}

fn menu_button_interaction(
    mut query: Query<(&Interaction, &mut BackgroundColor), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, mut color) in &mut query {
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(BUTTON),
        };
    }
}

fn handle_menu_actions(
    mut next: ResMut<NextState<AppState>>,
    mut mode: ResMut<SelectedMode>,
    mut exit: EventWriter<AppExit>,
    query: Query<(&Interaction, &MenuAction), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match action {
            MenuAction::SinglePlayer => {
                mode.play = PlayMode::SingleCampaign;
                next.set(AppState::StageSelect);
            }
            MenuAction::Multiplayer => {
                next.set(AppState::Lobby);
            }
            MenuAction::Quit => {
                exit.send(AppExit::Success);
            }
        }
    }
}

fn cleanup_menu(mut commands: Commands, q: Query<Entity, With<MenuRoot>>) {
    for e in &q {
        commands.entity(e).despawn_recursive();
    }
}
