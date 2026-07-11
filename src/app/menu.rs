use bevy::prelude::*;

use crate::app::audio::{SfxKind, SfxQueue};
use crate::app::resources::{
    GameFont, PlayMode, SelectedMode, SessionProfile, SessionStats, SessionWrongBook,
};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, APP_NAME_EN, APP_NAME_ZH, APP_TAGLINE, BUTTON, BUTTON_HOVER, BUTTON_OK, TEXT, TEXT_DIM,
    menu_button_node, root_node,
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
    WrongBook,
    WordPacks,
    Voice,
    Profile,
    Quit,
}

fn spawn_main_menu(
    mut commands: Commands,
    font: Res<GameFont>,
    book: Res<SessionWrongBook>,
    profile: Res<SessionProfile>,
    stats: Res<SessionStats>,
) {
    let font = font.0.clone();
    let wrong_line = book.0.summary_line();
    let has_wrong = !book.0.is_empty();
    let greet = format!("{} · {}", profile.0.greeting_line(), stats.0.summary_line());

    commands
        // No full-screen BackgroundColor — ClearColor paints the backdrop (cheaper at 2K/4K).
        .spawn((MenuRoot, root_node()))
        .with_children(|parent| {
            parent.spawn((
                Text::new(APP_NAME_ZH),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(64.0),
                    ..default()
                },
                TextColor(ACCENT),
            ));
            parent.spawn((
                Text::new(format!("{APP_NAME_EN} · {APP_TAGLINE}")),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(26.0),
                    ..default()
                },
                TextColor(TEXT),
            ));
            parent.spawn((
                Text::new(greet),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                TextColor(ACCENT),
            ));
            parent.spawn((
                Text::new("拼对单词发动招式，击败对手！错词会记入错词本（自动保存）"),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));
            parent.spawn((
                Text::new(wrong_line),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(if has_wrong {
                    Color::srgb(1.0, 0.55, 0.4)
                } else {
                    TEXT_DIM
                }),
            ));

            spawn_btn(parent, &font, "单机闯关", MenuAction::SinglePlayer, false);
            spawn_btn(
                parent,
                &font,
                "双人对决（局域网）",
                MenuAction::Multiplayer,
                false,
            );
            let wrong_btn = if has_wrong {
                format!("错词本（{} 词）", book.0.len())
            } else {
                "错词本（查看 / 强化）".into()
            };
            spawn_btn(parent, &font, &wrong_btn, MenuAction::WrongBook, has_wrong);
            spawn_btn(parent, &font, "词库管理", MenuAction::WordPacks, false);
            spawn_btn(parent, &font, "我的资料", MenuAction::Profile, false);
            spawn_btn(parent, &font, "语音音色", MenuAction::Voice, false);
            spawn_btn(parent, &font, "退出", MenuAction::Quit, false);
        });
}

fn spawn_btn(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    action: MenuAction,
    primary: bool,
) {
    parent
        .spawn((
            Button,
            menu_button_node(),
            BackgroundColor(if primary { BUTTON_OK } else { BUTTON }),
            BorderColor::all(ACCENT),
            action,
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(label),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(22.0),
                    ..default()
                },
                TextColor(TEXT),
            ));
        });
}

fn menu_button_interaction(
    mut query: Query<
        (&Interaction, &mut BackgroundColor, Option<&MenuAction>),
        (Changed<Interaction>, With<Button>),
    >,
    book: Res<SessionWrongBook>,
) {
    let has_wrong = !book.0.is_empty();
    for (interaction, mut color, action) in &mut query {
        let base = match action {
            Some(MenuAction::WrongBook) if has_wrong => BUTTON_OK,
            _ => BUTTON,
        };
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(base),
        };
    }
}

fn handle_menu_actions(
    mut next: ResMut<NextState<AppState>>,
    mut mode: ResMut<SelectedMode>,
    mut exit: MessageWriter<AppExit>,
    mut sfx: ResMut<SfxQueue>,
    query: Query<(&Interaction, &MenuAction), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        sfx.play(SfxKind::Select);
        match action {
            MenuAction::SinglePlayer => {
                mode.play = PlayMode::SingleCampaign;
                next.set(AppState::StageSelect);
            }
            MenuAction::Multiplayer => {
                next.set(AppState::Lobby);
            }
            MenuAction::WrongBook => {
                next.set(AppState::WrongBookView);
            }
            MenuAction::WordPacks => {
                next.set(AppState::WordPackManage);
            }
            MenuAction::Voice => {
                next.set(AppState::VoiceSettings);
            }
            MenuAction::Profile => {
                next.set(AppState::ProfileEdit);
            }
            MenuAction::Quit => {
                exit.write(AppExit::Success);
            }
        }
    }
}

fn cleanup_menu(mut commands: Commands, q: Query<Entity, With<MenuRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}
