use bevy::prelude::*;

use crate::app::audio::{SfxKind, SfxQueue};
use crate::app::resources::{
    ActiveBattle, GameFont, MatchOutcome, NetSession, PlayMode, SelectedMode, SessionConfig,
    SessionWrongBook,
};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_DARK, BG_PANEL, BUTTON, BUTTON_HOVER, BUTTON_OK, FEEDBACK_OK, TEXT, TEXT_DIM,
    menu_button_node, root_node,
};
use crate::core::stage_at;

/// Ignore result-button presses briefly (avoid battle Enter skipping the celebration).
const RESULT_INPUT_LOCK_SECS: f32 = 1.1;

pub struct ResultPlugin;

impl Plugin for ResultPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ResultInputLock>()
            .init_resource::<ResultFx>()
            .add_systems(
                OnEnter(AppState::Result),
                (arm_result_lock, spawn_result).chain(),
            )
            .add_systems(OnExit(AppState::Result), cleanup_result)
            .add_systems(
                Update,
                (
                    tick_result_lock,
                    animate_result,
                    result_button_colors,
                    handle_result_actions,
                    refresh_result_hint,
                )
                    .run_if(in_state(AppState::Result)),
            );
    }
}

#[derive(Resource)]
struct ResultInputLock {
    secs: f32,
}

impl Default for ResultInputLock {
    fn default() -> Self {
        Self {
            secs: RESULT_INPUT_LOCK_SECS,
        }
    }
}

#[derive(Resource, Default)]
struct ResultFx {
    t: f32,
    player_won: bool,
}

fn arm_result_lock(mut lock: ResMut<ResultInputLock>, mut fx: ResMut<ResultFx>) {
    lock.secs = RESULT_INPUT_LOCK_SECS;
    fx.t = 0.0;
}

fn tick_result_lock(time: Res<Time>, mut lock: ResMut<ResultInputLock>, mut fx: ResMut<ResultFx>) {
    if lock.secs > 0.0 {
        lock.secs = (lock.secs - time.delta_secs()).max(0.0);
    }
    fx.t += time.delta_secs();
}

#[derive(Component)]
struct ResultRoot;

#[derive(Component)]
struct ResultHint;

#[derive(Component)]
struct ResultTitle;

#[derive(Component)]
struct ResultStar {
    phase: f32,
    base_y: f32,
}

#[derive(Component)]
struct ResultPanel;

#[derive(Component)]
struct ResultButtonsHost;

#[derive(Component, Clone, Copy)]
enum ResultAction {
    Again,
    NextStage,
    Reinforce,
    Menu,
}

fn spawn_result(
    mut commands: Commands,
    font: Res<GameFont>,
    outcome: Option<Res<MatchOutcome>>,
    book: Res<SessionWrongBook>,
    mut sfx: ResMut<SfxQueue>,
    mut fx: ResMut<ResultFx>,
) {
    let font_h = font.0.clone();
    sfx.play(SfxKind::Ko);
    sfx.play(SfxKind::Combo);

    let (title, detail, stage_line, stats, has_next, has_wrong, player_won) =
        if let Some(o) = outcome.as_deref() {
            let player_won = o.stage_cleared.is_some()
                || o.winner_name.contains("小朋友")
                || o.winner_name == o.p1_name;
            let stage_line = if let Some(ref name) = o.stage_cleared {
                if o.next_stage.is_some() {
                    format!("通关 {name}！太棒了，冲下一关！")
                } else {
                    format!("通关 {name}！你是单词王者冠军！")
                }
            } else if player_won {
                "漂亮的胜利！继续加油背单词！".into()
            } else {
                "没关系，去「错误强化」练练再战！".into()
            };
            let stats = format!(
                "正确 {}  ·  错误 {}  ·  最高连击 {}  ·  错词本 {} 词",
                o.correct_count, o.wrong_count, o.max_combo, o.wrong_book_count
            );
            (
                format!("{} 获胜！", o.winner_name),
                format!(
                    "{}  {} HP      vs      {}  {} HP",
                    o.p1_name, o.p1_hp, o.p2_name, o.p2_hp
                ),
                stage_line,
                stats,
                o.next_stage.is_some(),
                o.wrong_book_count > 0 || !book.0.is_empty(),
                player_won,
            )
        } else {
            (
                "对战结束".into(),
                String::new(),
                "再来一局！".into(),
                String::new(),
                false,
                !book.0.is_empty(),
                false,
            )
        };

    fx.player_won = player_won;

    commands
        .spawn((
            ResultRoot,
            root_node(),
            BackgroundColor(if player_won {
                Color::srgb(0.08, 0.1, 0.06)
            } else {
                BG_DARK
            }),
        ))
        .with_children(|parent| {
            // Floating stars / sparkles (text that animates).
            // Only use glyphs present in GameFont (simhei). Avoid ☆/✦ (tofu boxes).
            for i in 0..6 {
                let x = -220.0 + i as f32 * 90.0;
                parent.spawn((
                    ResultStar {
                        phase: i as f32 * 0.7,
                        base_y: 40.0,
                    },
                    Text::new("★"),
                    TextFont {
                        font: font_h.clone().into(),
                        font_size: FontSize::Px(28.0),
                        ..default()
                    },
                    TextColor(if player_won {
                        Color::srgb(1.0, 0.85, 0.25)
                    } else {
                        TEXT_DIM
                    }),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(50.0 + x / 10.0),
                        top: Val::Px(36.0),
                        ..default()
                    },
                ));
            }

            parent.spawn((
                Text::new(if player_won {
                    "【 完 美 胜 利 】"
                } else {
                    "【 本 局 结 束 】"
                }),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(26.0),
                    ..default()
                },
                TextColor(if player_won { FEEDBACK_OK } else { TEXT_DIM }),
            ));

            parent.spawn((
                ResultTitle,
                Text::new(title),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(56.0),
                    ..default()
                },
                TextColor(ACCENT),
            ));

            parent
                .spawn((
                    ResultPanel,
                    Node {
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(22.0)),
                        row_gap: Val::Px(12.0),
                        align_items: AlignItems::Center,
                        border: UiRect::all(Val::Px(3.0)),
                        min_width: Val::Px(500.0),
                        ..default()
                    },
                    BackgroundColor(BG_PANEL),
                    BorderColor::all(ACCENT),
                ))
                .with_children(|panel| {
                    panel.spawn((
                        Text::new(detail),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(22.0),
                            ..default()
                        },
                        TextColor(TEXT),
                    ));
                    panel.spawn((
                        Text::new(stats),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(18.0),
                            ..default()
                        },
                        TextColor(TEXT),
                    ));
                    panel.spawn((
                        Text::new(stage_line),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(20.0),
                            ..default()
                        },
                        TextColor(if player_won { FEEDBACK_OK } else { TEXT_DIM }),
                    ));
                });

            parent.spawn((
                ResultHint,
                Text::new("庆祝中…"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));

            // Buttons appear after a short celebration (still spawned, faded in via visibility).
            parent
                .spawn((
                    ResultButtonsHost,
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(10.0),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    Visibility::Hidden,
                ))
                .with_children(|btns| {
                    if has_next {
                        btn(
                            btns,
                            &font_h,
                            "下一关 · 继续挑战！",
                            ResultAction::NextStage,
                            true,
                        );
                    }
                    if has_wrong {
                        btn(
                            btns,
                            &font_h,
                            &format!("错误强化（{} 词）", book.0.len()),
                            ResultAction::Reinforce,
                            !has_next,
                        );
                    }
                    btn(btns, &font_h, "再选词库开打", ResultAction::Again, false);
                    btn(btns, &font_h, "返回主菜单", ResultAction::Menu, false);
                });
        });
}

fn animate_result(
    fx: Res<ResultFx>,
    mut title: Query<&mut TextFont, With<ResultTitle>>,
    mut stars: Query<(&ResultStar, &mut Node, &mut TextColor)>,
    mut panel: Query<&mut BorderColor, With<ResultPanel>>,
    mut buttons: Query<&mut Visibility, With<ResultButtonsHost>>,
    lock: Res<ResultInputLock>,
) {
    // Title pulse
    if let Ok(mut font) = title.single_mut() {
        let pulse = 1.0 + (fx.t * 4.0).sin().abs() * 0.08;
        font.font_size = FontSize::Px(56.0 * pulse);
    }
    // Stars float
    for (star, mut node, mut color) in &mut stars {
        let bob = (fx.t * 3.0 + star.phase).sin() * 12.0;
        node.top = Val::Px(star.base_y + bob);
        let twinkle = 0.55 + 0.45 * (fx.t * 5.0 + star.phase).sin().abs();
        if fx.player_won {
            *color = TextColor(Color::srgb(1.0, 0.75 + 0.2 * twinkle, 0.15));
        }
    }
    // Panel border glow
    if let Ok(mut border) = panel.single_mut() {
        let g = 0.55 + 0.45 * (fx.t * 3.5).sin().abs();
        *border = BorderColor::all(Color::srgb(1.0 * g, 0.8 * g, 0.2));
    }
    // Reveal buttons when lock almost done
    if let Ok(mut vis) = buttons.single_mut() {
        *vis = if lock.secs <= 0.15 {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

fn refresh_result_hint(lock: Res<ResultInputLock>, mut q: Query<&mut Text, With<ResultHint>>) {
    let Ok(mut t) = q.single_mut() else {
        return;
    };
    **t = if lock.secs > 0.0 {
        format!("庆祝中… {:.1}s 后可点按钮", lock.secs)
    } else {
        "选择下一步，继续变强！".into()
    };
}

fn btn(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    action: ResultAction,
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

fn result_button_colors(
    lock: Res<ResultInputLock>,
    mut query: Query<
        (&Interaction, &mut BackgroundColor, &ResultAction),
        (Changed<Interaction>, With<Button>),
    >,
) {
    for (interaction, mut color, action) in &mut query {
        let primary = matches!(action, ResultAction::NextStage | ResultAction::Reinforce);
        let base = if primary { BUTTON_OK } else { BUTTON };
        if lock.secs > 0.0 {
            *color = BackgroundColor(base.with_alpha(0.55));
            continue;
        }
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(base),
        };
    }
}

fn handle_result_actions(
    mut next: ResMut<NextState<AppState>>,
    mut session: ResMut<SessionConfig>,
    mut mode: ResMut<SelectedMode>,
    mut commands: Commands,
    mut sfx: ResMut<SfxQueue>,
    lock: Res<ResultInputLock>,
    outcome: Option<Res<MatchOutcome>>,
    book: Res<SessionWrongBook>,
    query: Query<(&Interaction, &ResultAction), (Changed<Interaction>, With<Button>)>,
) {
    if lock.secs > 0.0 {
        return;
    }

    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        sfx.play(SfxKind::Select);
        commands.remove_resource::<ActiveBattle>();
        match action {
            ResultAction::Again => {
                commands.remove_resource::<MatchOutcome>();
                next.set(AppState::WordPackSelect);
            }
            ResultAction::NextStage => {
                if let Some(o) = outcome.as_ref()
                    && let Some(idx) = o.next_stage
                {
                    session.stage_index = idx;
                    if let Some(s) = stage_at(idx, session.age_profile) {
                        session.battle = s.config;
                    }
                }
                commands.remove_resource::<MatchOutcome>();
                next.set(AppState::WordPackSelect);
            }
            ResultAction::Reinforce => {
                if book.0.is_empty() {
                    continue;
                }
                commands.remove_resource::<MatchOutcome>();
                mode.play = PlayMode::WrongDrill;
                next.set(AppState::Reinforce);
            }
            ResultAction::Menu => {
                commands.remove_resource::<MatchOutcome>();
                commands.remove_resource::<NetSession>();
                next.set(AppState::MainMenu);
            }
        }
        return;
    }
}

fn cleanup_result(mut commands: Commands, q: Query<Entity, With<ResultRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}
