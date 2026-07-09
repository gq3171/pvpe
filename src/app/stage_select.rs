use bevy::prelude::*;

use crate::app::resources::{GameFont, SessionConfig};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_DARK, BG_PANEL, BUTTON, BUTTON_HOVER, TEXT, TEXT_DIM, menu_button_node, root_node,
};
use crate::core::{stage_at, stage_count, stages};

pub struct StageSelectPlugin;

impl Plugin for StageSelectPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::StageSelect), spawn_stage_ui)
            .add_systems(OnExit(AppState::StageSelect), cleanup_stage_ui)
            .add_systems(
                Update,
                (stage_button_colors, handle_stage_actions, refresh_stage_label)
                    .run_if(in_state(AppState::StageSelect)),
            );
    }
}

#[derive(Component)]
struct StageRoot;

#[derive(Component)]
struct StageLabel;

#[derive(Component, Clone, Copy)]
enum StageAction {
    Prev,
    Next,
    Confirm,
    Back,
}

fn spawn_stage_ui(mut commands: Commands, font: Res<GameFont>, session: Res<SessionConfig>) {
    let font_h = font.0.clone();
    let label = stage_label(session.stage_index);

    commands
        .spawn((StageRoot, root_node(), BackgroundColor(BG_DARK)))
        .with_children(|parent| {
            parent.spawn((
                Text::new("单机闯关"),
                TextFont {
                    font: font_h.clone(),
                    font_size: 40.0,
                    ..default()
                },
                TextColor(ACCENT),
            ));
            parent
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(24.0)),
                        row_gap: Val::Px(12.0),
                        align_items: AlignItems::Center,
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(BG_PANEL),
                    BorderColor(ACCENT),
                ))
                .with_children(|panel| {
                    panel.spawn((
                        StageLabel,
                        Text::new(label),
                        TextFont {
                            font: font_h.clone(),
                            font_size: 22.0,
                            ..default()
                        },
                        TextColor(TEXT),
                    ));
                    panel.spawn((
                        Text::new(format!("共 {} 关 · 越往后电脑越快、词越多", stage_count())),
                        TextFont {
                            font: font_h.clone(),
                            font_size: 16.0,
                            ..default()
                        },
                        TextColor(TEXT_DIM),
                    ));
                });

            btn(parent, &font_h, "上一关", StageAction::Prev);
            btn(parent, &font_h, "下一关", StageAction::Next);
            btn(parent, &font_h, "选词库并开打", StageAction::Confirm);
            btn(parent, &font_h, "返回", StageAction::Back);
        });
}

fn stage_label(index: usize) -> String {
    if let Some(s) = stage_at(index) {
        format!(
            "{} · 词量 {} · 伤害 {} · AI 反应 {}ms",
            s.name, s.config.word_count, s.config.damage, s.config.ai_delay_ms
        )
    } else {
        "未知关卡".into()
    }
}

fn btn(parent: &mut ChildBuilder, font: &Handle<Font>, label: &str, action: StageAction) {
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

fn stage_button_colors(
    mut query: Query<(&Interaction, &mut BackgroundColor), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, mut color) in &mut query {
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(BUTTON),
        };
    }
}

fn handle_stage_actions(
    mut next: ResMut<NextState<AppState>>,
    mut session: ResMut<SessionConfig>,
    query: Query<(&Interaction, &StageAction), (Changed<Interaction>, With<Button>)>,
) {
    let n = stage_count().max(1);
    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match *action {
            StageAction::Back => next.set(AppState::MainMenu),
            StageAction::Prev => {
                session.stage_index = (session.stage_index + n - 1) % n;
                if let Some(s) = stage_at(session.stage_index) {
                    session.battle = s.config;
                }
            }
            StageAction::Next => {
                session.stage_index = (session.stage_index + 1) % n;
                if let Some(s) = stage_at(session.stage_index) {
                    session.battle = s.config;
                }
            }
            StageAction::Confirm => {
                if let Some(s) = stage_at(session.stage_index) {
                    session.battle = s.config;
                }
                next.set(AppState::WordPackSelect);
            }
        }
    }
    let _ = stages();
}

fn refresh_stage_label(
    session: Res<SessionConfig>,
    mut q: Query<&mut Text, With<StageLabel>>,
) {
    if let Ok(mut t) = q.get_single_mut() {
        **t = stage_label(session.stage_index);
    }
}

fn cleanup_stage_ui(mut commands: Commands, q: Query<Entity, With<StageRoot>>) {
    for e in &q {
        commands.entity(e).despawn_recursive();
    }
}
