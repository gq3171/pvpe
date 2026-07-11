//! In-battle ESC pause menu — freezes combat while open.

use bevy::prelude::*;

use crate::app::audio::{SfxKind, SfxQueue};
use crate::app::resources::{ActiveBattle, GameFont, NetSession};
use crate::app::speech::{Speech, VoiceCatalog};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_PANEL, BUTTON, BUTTON_HOVER, BUTTON_OK, TEXT, TEXT_DIM, menu_button_node,
};

pub struct PausePlugin;

impl Plugin for PausePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BattlePause>()
            .add_systems(OnExit(AppState::InBattle), force_unpause_cleanup)
            .add_systems(
                Update,
                (
                    toggle_pause_esc,
                    pause_button_colors,
                    handle_pause_actions,
                    refresh_pause_voice_label,
                )
                    .run_if(in_state(AppState::InBattle)),
            );
    }
}

/// Shared pause flag — battle/stage systems skip work when `open`.
#[derive(Resource, Default)]
pub struct BattlePause {
    pub open: bool,
}

/// Condition for combat systems: in battle and not paused.
pub fn battle_running(pause: Res<BattlePause>) -> bool {
    !pause.open
}

#[derive(Component)]
struct PauseRoot;

#[derive(Component)]
struct PauseVoiceLabel;

#[derive(Component, Clone, Copy)]
enum PauseAction {
    Resume,
    VoicePrev,
    VoiceNext,
    VoicePreview,
    MainMenu,
    QuitApp,
}

fn toggle_pause_esc(
    keys: Res<ButtonInput<KeyCode>>,
    mut pause: ResMut<BattlePause>,
    mut commands: Commands,
    font: Res<GameFont>,
    catalog: Res<VoiceCatalog>,
    roots: Query<Entity, With<PauseRoot>>,
    mut sfx: ResMut<SfxQueue>,
) {
    if !keys.just_pressed(KeyCode::Escape) {
        return;
    }
    if pause.open {
        close_pause(&mut commands, &mut pause, &roots);
        sfx.play(SfxKind::Click);
    } else {
        pause.open = true;
        sfx.play(SfxKind::Select);
        spawn_pause_menu(&mut commands, &font, &catalog);
    }
}

fn spawn_pause_menu(commands: &mut Commands, font: &GameFont, catalog: &VoiceCatalog) {
    let font_h = font.0.clone();
    let voice = catalog.selected_label();

    commands
        .spawn((
            PauseRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(14.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.02, 0.06, 0.78)),
            ZIndex(200),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    padding: UiRect::all(Val::Px(28.0)),
                    row_gap: Val::Px(12.0),
                    border: UiRect::all(Val::Px(3.0)),
                    min_width: Val::Px(360.0),
                    ..default()
                },
                BackgroundColor(BG_PANEL),
                BorderColor::all(ACCENT),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new("游戏暂停"),
                    TextFont {
                        font: font_h.clone().into(),
                        font_size: FontSize::Px(36.0),
                        ..default()
                    },
                    TextColor(ACCENT),
                ));
                panel.spawn((
                    Text::new("Esc 继续"),
                    TextFont {
                        font: font_h.clone().into(),
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(TEXT_DIM),
                ));

                pause_btn(panel, &font_h, "继续游戏", PauseAction::Resume, true);

                panel.spawn((
                    PauseVoiceLabel,
                    Text::new(format!("语音：{voice}")),
                    TextFont {
                        font: font_h.clone().into(),
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(TEXT),
                ));
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(10.0),
                        ..default()
                    })
                    .with_children(|row| {
                        small_btn(row, &font_h, "上一音色", PauseAction::VoicePrev);
                        small_btn(row, &font_h, "试听", PauseAction::VoicePreview);
                        small_btn(row, &font_h, "下一音色", PauseAction::VoiceNext);
                    });

                pause_btn(panel, &font_h, "返回主菜单", PauseAction::MainMenu, false);
                pause_btn(panel, &font_h, "退出游戏", PauseAction::QuitApp, false);
            });
        });
}

fn pause_btn(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    action: PauseAction,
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
                    font_size: FontSize::Px(20.0),
                    ..default()
                },
                TextColor(TEXT),
            ));
        });
}

fn small_btn(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    action: PauseAction,
) {
    parent
        .spawn((
            Button,
            Node {
                padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(BUTTON),
            BorderColor::all(ACCENT),
            action,
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(label),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(TEXT),
            ));
        });
}

fn close_pause(
    commands: &mut Commands,
    pause: &mut BattlePause,
    roots: &Query<Entity, With<PauseRoot>>,
) {
    pause.open = false;
    for e in roots.iter() {
        commands.entity(e).despawn();
    }
}

fn force_unpause_cleanup(
    mut commands: Commands,
    mut pause: ResMut<BattlePause>,
    roots: Query<Entity, With<PauseRoot>>,
) {
    pause.open = false;
    for e in &roots {
        commands.entity(e).despawn();
    }
}

fn pause_button_colors(
    pause: Res<BattlePause>,
    mut query: Query<
        (&Interaction, &mut BackgroundColor, Option<&PauseAction>),
        (Changed<Interaction>, With<Button>),
    >,
) {
    if !pause.open {
        return;
    }
    for (interaction, mut color, action) in &mut query {
        let base = match action {
            Some(PauseAction::Resume) => BUTTON_OK,
            _ => BUTTON,
        };
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(base),
        };
    }
}

fn handle_pause_actions(
    mut next: ResMut<NextState<AppState>>,
    mut exit: MessageWriter<AppExit>,
    mut pause: ResMut<BattlePause>,
    mut commands: Commands,
    mut sfx: ResMut<SfxQueue>,
    mut speech: ResMut<Speech>,
    roots: Query<Entity, With<PauseRoot>>,
    net: Option<ResMut<NetSession>>,
    query: Query<(&Interaction, &PauseAction), (Changed<Interaction>, With<Button>)>,
) {
    if !pause.open {
        return;
    }
    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        sfx.play(SfxKind::Click);
        match *action {
            PauseAction::Resume => {
                close_pause(&mut commands, &mut pause, &roots);
            }
            PauseAction::VoicePrev => {
                speech.set_voice_prev();
            }
            PauseAction::VoiceNext => {
                speech.set_voice_next();
            }
            PauseAction::VoicePreview => {
                sfx.play(SfxKind::Listen);
                speech.preview_sample();
            }
            PauseAction::MainMenu => {
                close_pause(&mut commands, &mut pause, &roots);
                if let Some(ref session) = net {
                    session.handle.shutdown();
                }
                commands.remove_resource::<ActiveBattle>();
                commands.remove_resource::<NetSession>();
                next.set(AppState::MainMenu);
            }
            PauseAction::QuitApp => {
                exit.write(AppExit::Success);
            }
        }
    }
}

fn refresh_pause_voice_label(
    pause: Res<BattlePause>,
    catalog: Res<VoiceCatalog>,
    mut q: Query<&mut Text, With<PauseVoiceLabel>>,
) {
    if !pause.open {
        return;
    }
    if !catalog.is_changed() && !pause.is_changed() {
        return;
    }
    if let Ok(mut t) = q.single_mut() {
        **t = format!("语音：{}", catalog.selected_label());
    }
}
