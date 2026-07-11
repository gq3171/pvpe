use bevy::prelude::*;

use crate::app::audio::{SfxKind, SfxQueue};
use crate::app::resources::{GameFont, SessionCampaign, SessionConfig};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_PANEL, BUTTON, BUTTON_HOVER, BUTTON_OK, TEXT, TEXT_DIM, menu_button_node, root_node,
};
use crate::core::{AgeProfile, stage_at, stage_count};

pub struct StageSelectPlugin;

impl Plugin for StageSelectPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::StageSelect), spawn_stage_ui)
            .add_systems(OnExit(AppState::StageSelect), cleanup_stage_ui)
            .add_systems(
                Update,
                (
                    stage_button_colors,
                    handle_stage_actions,
                    refresh_stage_labels,
                )
                    .run_if(in_state(AppState::StageSelect)),
            );
    }
}

#[derive(Component)]
struct StageRoot;

#[derive(Component)]
struct StageLabel;

#[derive(Component)]
struct ProfileLabel;

#[derive(Component)]
struct ProgressLabel;

#[derive(Component, Clone, Copy)]
enum StageAction {
    Prev,
    Next,
    CycleProfile,
    Confirm,
    Back,
}

fn spawn_stage_ui(
    mut commands: Commands,
    font: Res<GameFont>,
    mut session: ResMut<SessionConfig>,
    campaign: Res<SessionCampaign>,
) {
    let font_h = font.0.clone();
    session.stage_index = session.stage_index.min(campaign.0.unlocked);
    session.age_profile = campaign.0.profile;
    if let Some(s) = stage_at(session.stage_index, session.age_profile) {
        session.battle = s.config;
    }
    let stage_index = session.stage_index;

    commands
        // ClearColor paints backdrop — avoid full-screen UI fill (janky when maximized).
        .spawn((StageRoot, root_node()))
        .with_children(|parent| {
            parent.spawn((
                Text::new("单机闯关"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(40.0),
                    ..default()
                },
                TextColor(ACCENT),
            ));
            parent.spawn((
                Text::new("4 个世界 · 20 关 · 难度可选 · 通关解锁下一关"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));

            parent
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(20.0)),
                        row_gap: Val::Px(10.0),
                        align_items: AlignItems::Center,
                        border: UiRect::all(Val::Px(2.0)),
                        // Fixed panel size — don't stretch with 4K maximize.
                        width: Val::Px(560.0),
                        ..default()
                    },
                    BackgroundColor(BG_PANEL),
                    BorderColor::all(ACCENT),
                ))
                .with_children(|panel| {
                    panel.spawn((
                        ProfileLabel,
                        Text::new(profile_line(session.age_profile)),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(18.0),
                            ..default()
                        },
                        TextColor(TEXT),
                    ));
                    panel.spawn((
                        ProgressLabel,
                        Text::new(progress_line(&campaign, stage_index)),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(15.0),
                            ..default()
                        },
                        TextColor(TEXT_DIM),
                    ));
                    panel.spawn((
                        StageLabel,
                        Text::new(stage_label(stage_index, session.age_profile)),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(17.0),
                            ..default()
                        },
                        TextColor(TEXT),
                    ));
                });

            parent
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(12.0),
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|row| {
                    btn(row, &font_h, "上一关", StageAction::Prev, false);
                    btn(row, &font_h, "下一关", StageAction::Next, false);
                });

            btn(
                parent,
                &font_h,
                "切换难度档",
                StageAction::CycleProfile,
                false,
            );
            btn(parent, &font_h, "选角色开打", StageAction::Confirm, true);
            btn(parent, &font_h, "返回", StageAction::Back, false);
        });
}

fn profile_line(profile: AgeProfile) -> String {
    format!("难度：{}（可切换）", profile.label())
}

fn progress_line(campaign: &SessionCampaign, cursor: usize) -> String {
    let unlocked = campaign.0.unlocked + 1;
    let cleared = campaign
        .0
        .highest_cleared
        .map(|c| format!("已通关最高第 {} 关", c + 1))
        .unwrap_or_else(|| "尚未通关".into());
    format!(
        "进度：可玩 1–{} / 共 {} 关 · {} · 当前选第 {} 关",
        unlocked,
        stage_count(),
        cleared,
        cursor + 1
    )
}

fn stage_label(index: usize, profile: AgeProfile) -> String {
    if let Some(s) = stage_at(index, profile) {
        let boss = if s.is_boss { " ★Boss" } else { "" };
        format!(
            "{}{}\n目标词量 {} · 限时 {:.0}s · 伤{}/{} · AI命中{:.0}% · {:.1}s\n词带 {}–{} 字母{} · {}",
            s.title,
            boss,
            s.config.word_count,
            s.config.input_limit_secs,
            s.config.damage,
            s.config.ai_damage,
            s.config.ai_accuracy * 100.0,
            s.config.ai_delay_ms as f32 / 1000.0,
            s.word_band.min_letters,
            s.word_band.max_letters,
            if s.word_band.allow_phrases {
                " · 可短语"
            } else {
                ""
            },
            s.focus_hint,
        )
    } else {
        "未知关卡".into()
    }
}

fn btn(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    action: StageAction,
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

fn stage_button_colors(
    mut query: Query<
        (&Interaction, &mut BackgroundColor, Option<&StageAction>),
        (Changed<Interaction>, With<Button>),
    >,
) {
    for (interaction, mut color, action) in &mut query {
        let base = match action {
            Some(StageAction::Confirm) => BUTTON_OK,
            _ => BUTTON,
        };
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(base),
        };
    }
}

fn handle_stage_actions(
    mut next: ResMut<NextState<AppState>>,
    mut session: ResMut<SessionConfig>,
    mut campaign: ResMut<SessionCampaign>,
    mut sfx: ResMut<SfxQueue>,
    query: Query<(&Interaction, &StageAction), (Changed<Interaction>, With<Button>)>,
) {
    let max_playable = campaign.0.unlocked.min(stage_count().saturating_sub(1));

    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        sfx.play(SfxKind::Click);
        match *action {
            StageAction::Back => next.set(AppState::MainMenu),
            StageAction::Prev => {
                if session.stage_index > 0 {
                    session.stage_index -= 1;
                } else {
                    session.stage_index = max_playable;
                }
                apply_stage_config(&mut session);
            }
            StageAction::Next => {
                if session.stage_index < max_playable {
                    session.stage_index += 1;
                } else {
                    session.stage_index = 0;
                }
                apply_stage_config(&mut session);
            }
            StageAction::CycleProfile => {
                let p = session.age_profile.next();
                session.age_profile = p;
                campaign.set_profile(p);
                apply_stage_config(&mut session);
                sfx.play(SfxKind::Select);
            }
            StageAction::Confirm => {
                if !campaign.0.can_play(session.stage_index) {
                    session.stage_index = max_playable;
                }
                apply_stage_config(&mut session);
                next.set(AppState::CharacterSelect);
            }
        }
    }
}

fn apply_stage_config(session: &mut SessionConfig) {
    if let Some(s) = stage_at(session.stage_index, session.age_profile) {
        session.battle = s.config;
    }
}

fn refresh_stage_labels(
    session: Res<SessionConfig>,
    campaign: Res<SessionCampaign>,
    mut stage_q: Query<
        &mut Text,
        (
            With<StageLabel>,
            Without<ProfileLabel>,
            Without<ProgressLabel>,
        ),
    >,
    mut profile_q: Query<
        &mut Text,
        (
            With<ProfileLabel>,
            Without<StageLabel>,
            Without<ProgressLabel>,
        ),
    >,
    mut progress_q: Query<
        &mut Text,
        (
            With<ProgressLabel>,
            Without<StageLabel>,
            Without<ProfileLabel>,
        ),
    >,
) {
    if !(session.is_changed() || campaign.is_changed()) {
        return;
    }
    if let Ok(mut t) = stage_q.single_mut() {
        **t = stage_label(session.stage_index, session.age_profile);
    }
    if let Ok(mut t) = profile_q.single_mut() {
        **t = profile_line(session.age_profile);
    }
    if let Ok(mut t) = progress_q.single_mut() {
        **t = progress_line(&campaign, session.stage_index);
    }
}

fn cleanup_stage_ui(mut commands: Commands, q: Query<Entity, With<StageRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}
