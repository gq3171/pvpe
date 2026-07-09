use bevy::prelude::*;

use crate::app::resources::{ActiveBattle, GameFont, MatchOutcome, NetSession, SessionConfig};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_DARK, BUTTON, BUTTON_HOVER, TEXT, TEXT_DIM, menu_button_node, root_node,
};
use crate::core::stage_at;

pub struct ResultPlugin;

impl Plugin for ResultPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Result), spawn_result)
            .add_systems(OnExit(AppState::Result), cleanup_result)
            .add_systems(
                Update,
                (result_button_colors, handle_result_actions).run_if(in_state(AppState::Result)),
            );
    }
}

#[derive(Component)]
struct ResultRoot;

#[derive(Component, Clone, Copy)]
enum ResultAction {
    Again,
    NextStage,
    Menu,
}

fn spawn_result(mut commands: Commands, font: Res<GameFont>, outcome: Option<Res<MatchOutcome>>) {
    let font_h = font.0.clone();
    let (title, detail, stage_line, has_next) = if let Some(o) = outcome.as_deref() {
        let stage_line = if let Some(ref name) = o.stage_cleared {
            if o.next_stage.is_some() {
                format!("通关 {name}！可以挑战下一关")
            } else {
                format!("通关 {name}！你已完成全部关卡 🎉")
            }
        } else {
            "再来一局，继续背单词吧！".into()
        };
        (
            format!("{} 获胜！", o.winner_name),
            format!(
                "{} {} HP  vs  {} {} HP",
                o.p1_name, o.p1_hp, o.p2_name, o.p2_hp
            ),
            stage_line,
            o.next_stage.is_some(),
        )
    } else {
        (
            "对战结束".into(),
            String::new(),
            "再来一局，继续背单词吧！".into(),
            false,
        )
    };

    commands
        .spawn((ResultRoot, root_node(), BackgroundColor(BG_DARK)))
        .with_children(|parent| {
            parent.spawn((
                Text::new(title),
                TextFont {
                    font: font_h.clone(),
                    font_size: 48.0,
                    ..default()
                },
                TextColor(ACCENT),
            ));
            parent.spawn((
                Text::new(detail),
                TextFont {
                    font: font_h.clone(),
                    font_size: 22.0,
                    ..default()
                },
                TextColor(TEXT),
            ));
            parent.spawn((
                Text::new(stage_line),
                TextFont {
                    font: font_h.clone(),
                    font_size: 18.0,
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));

            if has_next {
                btn(parent, &font_h, "下一关", ResultAction::NextStage);
            }
            btn(parent, &font_h, "再选词库开打", ResultAction::Again);
            btn(parent, &font_h, "返回主菜单", ResultAction::Menu);
        });
}

fn btn(parent: &mut ChildBuilder, font: &Handle<Font>, label: &str, action: ResultAction) {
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

fn result_button_colors(
    mut query: Query<(&Interaction, &mut BackgroundColor), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, mut color) in &mut query {
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(BUTTON),
        };
    }
}

fn handle_result_actions(
    mut next: ResMut<NextState<AppState>>,
    mut session: ResMut<SessionConfig>,
    mut commands: Commands,
    outcome: Option<Res<MatchOutcome>>,
    query: Query<(&Interaction, &ResultAction), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        commands.remove_resource::<ActiveBattle>();
        match action {
            ResultAction::Again => {
                commands.remove_resource::<MatchOutcome>();
                next.set(AppState::WordPackSelect);
            }
            ResultAction::NextStage => {
                if let Some(o) = outcome.as_ref() {
                    if let Some(idx) = o.next_stage {
                        session.stage_index = idx;
                        if let Some(s) = stage_at(idx) {
                            session.battle = s.config;
                        }
                    }
                }
                commands.remove_resource::<MatchOutcome>();
                next.set(AppState::WordPackSelect);
            }
            ResultAction::Menu => {
                commands.remove_resource::<MatchOutcome>();
                commands.remove_resource::<NetSession>();
                next.set(AppState::MainMenu);
            }
        }
    }
}

fn cleanup_result(mut commands: Commands, q: Query<Entity, With<ResultRoot>>) {
    for e in &q {
        commands.entity(e).despawn_recursive();
    }
}
