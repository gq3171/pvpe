use bevy::prelude::*;

use crate::app::fighters::fighter_at;
use crate::app::resources::{
    ActiveBattle, GameFont, NetSession, PlayMode, SelectedMode, SessionConfig, SessionProfile,
    WordPackLibrary,
};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_PANEL, BUTTON, BUTTON_HOVER, TEXT, TEXT_DIM, menu_button_node, root_node,
};
use crate::app::wordpack_manage::collect_word_packs;
use crate::core::{
    AiController, BattleState, Side, available_unique_word_count, prepare_battle_words, stage_at,
};
use crate::net::{NetCommand, NetRole};

pub struct WordPackPlugin;

impl Plugin for WordPackPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, load_word_packs)
            .add_systems(OnEnter(AppState::WordPackSelect), spawn_wordpack_ui)
            .add_systems(OnExit(AppState::WordPackSelect), cleanup_wordpack_ui)
            .add_systems(
                Update,
                (
                    wordpack_button_colors,
                    handle_wordpack_actions,
                    refresh_wordpack_labels,
                )
                    .run_if(in_state(AppState::WordPackSelect)),
            );
    }
}

#[derive(Component)]
struct WordPackRoot;

#[derive(Component)]
struct PackNameLabel;

#[derive(Component)]
struct WordCountLabel;

#[derive(Component, Clone, Copy)]
enum WpAction {
    PrevPack,
    NextPack,
    DecCount,
    IncCount,
    Start,
    Back,
}

fn load_word_packs(mut commands: Commands) {
    let packs = collect_word_packs();
    commands.insert_resource(WordPackLibrary { packs });
}

fn spawn_wordpack_ui(
    mut commands: Commands,
    font: Res<GameFont>,
    library: Res<WordPackLibrary>,
    session: Res<SessionConfig>,
    mode: Res<SelectedMode>,
) {
    let font_h = font.0.clone();
    let pack_name = library
        .packs
        .get(session.pack_index)
        .map(|p| format!("词库：{}（{} 词）", p.name, p.words.len()))
        .unwrap_or_else(|| "无词库".into());
    let count_label = word_count_label(&session, &library, &mode);

    commands
        .spawn((WordPackRoot, root_node()))
        .with_children(|parent| {
            parent.spawn((
                Text::new("准备对战"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(40.0),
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
                        width: Val::Px(520.0),
                        ..default()
                    },
                    BackgroundColor(BG_PANEL),
                    BorderColor::all(ACCENT),
                ))
                .with_children(|panel| {
                    panel.spawn((
                        PackNameLabel,
                        Text::new(pack_name),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(22.0),
                            ..default()
                        },
                        TextColor(TEXT),
                    ));

                    panel
                        .spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(12.0),
                            ..default()
                        })
                        .with_children(|row| {
                            small_btn(row, &font_h, "上一个词库", WpAction::PrevPack);
                            small_btn(row, &font_h, "下一个词库", WpAction::NextPack);
                        });

                    panel.spawn((
                        WordCountLabel,
                        Text::new(count_label),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(22.0),
                            ..default()
                        },
                        TextColor(TEXT),
                    ));

                    panel
                        .spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(12.0),
                            ..default()
                        })
                        .with_children(|row| {
                            small_btn(row, &font_h, "减少", WpAction::DecCount);
                            small_btn(row, &font_h, "增加", WpAction::IncCount);
                        });

                    panel.spawn((
                        Text::new("提示：完整输入英文后按 Enter 发动攻击"),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(16.0),
                            ..default()
                        },
                        TextColor(TEXT_DIM),
                    ));
                    panel.spawn((
                        Text::new("单机闯关会按关卡过滤词长；同一局不会重复单词"),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(TEXT_DIM),
                    ));
                });

            spawn_main_btn(parent, &font_h, "开始对战", WpAction::Start);
            spawn_main_btn(parent, &font_h, "返回", WpAction::Back);
        });
}

fn small_btn(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    action: WpAction,
) {
    parent
        .spawn((
            Button,
            Node {
                padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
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
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                TextColor(TEXT),
            ));
        });
}

fn spawn_main_btn(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    action: WpAction,
) {
    parent
        .spawn((
            Button,
            menu_button_node(),
            BackgroundColor(BUTTON),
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

fn wordpack_button_colors(
    mut query: Query<(&Interaction, &mut BackgroundColor), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, mut color) in &mut query {
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(BUTTON),
        };
    }
}

fn handle_wordpack_actions(
    mut next: ResMut<NextState<AppState>>,
    mut session: ResMut<SessionConfig>,
    library: Res<WordPackLibrary>,
    mode: Res<SelectedMode>,
    profile: Res<SessionProfile>,
    mut commands: Commands,
    mut net: Option<ResMut<NetSession>>,
    query: Query<(&Interaction, &WpAction), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match *action {
            WpAction::Back => match mode.play {
                PlayMode::SingleCampaign | PlayMode::WrongDrill => {
                    next.set(AppState::CharacterSelect)
                }
                PlayMode::MultiplayerHost => next.set(AppState::CharacterSelect),
                PlayMode::MultiplayerGuest => next.set(AppState::GuestWait),
            },
            WpAction::PrevPack => {
                if !library.packs.is_empty() {
                    let n = library.packs.len();
                    session.pack_index = (session.pack_index + n - 1) % n;
                    clamp_word_count(&mut session);
                }
            }
            WpAction::NextPack => {
                if !library.packs.is_empty() {
                    let n = library.packs.len();
                    session.pack_index = (session.pack_index + 1) % n;
                    clamp_word_count(&mut session);
                }
            }
            WpAction::DecCount => {
                session.battle.word_count = session.battle.word_count.saturating_sub(1).max(1);
            }
            WpAction::IncCount => {
                session.battle.word_count = (session.battle.word_count + 1).min(40);
            }
            WpAction::Start => {
                if let Some(pack) = library.packs.get(session.pack_index) {
                    clamp_word_count(&mut session);
                    let f1 = fighter_at(session.p1_fighter);
                    let f2 = fighter_at(session.p2_fighter);
                    let (p1, p2, ai, net_role, local_side) = match mode.play {
                        PlayMode::SingleCampaign | PlayMode::WrongDrill => (
                            format!("{}·{}", profile.0.display_label(), f1.name),
                            format!("电脑·{}", f2.name),
                            Some(AiController::new(
                                Side::P2,
                                session.battle.ai_delay_ms,
                                session.battle.ai_accuracy,
                                session.battle.ai_max_chain,
                            )),
                            NetRole::Offline,
                            Side::P1,
                        ),
                        PlayMode::MultiplayerHost => {
                            let peer = net
                                .as_ref()
                                .map(|n| n.peer_name.clone())
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| "对手".into());
                            (
                                format!("{}·{}", profile.0.display_label(), f1.name),
                                format!("{peer}·{}", f2.name),
                                None,
                                NetRole::Host,
                                Side::P1,
                            )
                        }
                        PlayMode::MultiplayerGuest => {
                            eprintln!("客机不能选词开打");
                            continue;
                        }
                    };

                    let battle_words = match mode.play {
                        PlayMode::SingleCampaign => {
                            if let Some(stage) = stage_at(session.stage_index, session.age_profile)
                            {
                                prepare_battle_words(
                                    &pack.words,
                                    stage.word_band,
                                    session.battle.word_count,
                                )
                            } else {
                                pack.words.clone()
                            }
                        }
                        _ => pack.words.clone(),
                    };
                    if battle_words.is_empty() {
                        eprintln!("词库在当前关卡词带下没有可用单词");
                        continue;
                    }

                    match BattleState::new(&session.battle, &battle_words, p1, p2) {
                        Ok(state) => {
                            let speak_en = state.current_answer().unwrap_or("").to_string();
                            let word_pool = battle_words.clone();
                            let active = ActiveBattle {
                                state,
                                ai,
                                typed: String::new(),
                                feedback: "请输入英文单词，按 Enter 提交".into(),
                                feedback_timer: 0.0,
                                feedback_tone: crate::app::resources::FeedbackTone::Neutral,
                                hit_flash: 0.0,
                                last_attacker: None,
                                combo: 0,
                                max_combo: 0,
                                stats_correct: 0,
                                stats_wrong: 0,
                                local_side,
                                net_role,
                                guest_view: None,
                                p1_pose_timer: 0.0,
                                p2_pose_timer: 0.0,
                                p1_pose: crate::app::resources::FighterPose::Idle,
                                p2_pose: crate::app::resources::FighterPose::Idle,
                                turn_pulse: 1.2,
                                last_turn: None,
                                speak_en,
                                auto_spoken: String::new(),
                                finish_delay: None,
                                result_queued: false,
                                p1_energy: 0.0,
                                p2_energy: 0.0,
                                energy_max: 50.0,
                                super_mode: false,
                                super_owner: None,
                                super_word: None,
                                super_flash: 0.0,
                                screen_flash: 0.0,
                                word_pool,
                                input_limit: session.battle.input_limit_secs.max(3.0),
                                input_timer: session.battle.input_limit_secs.max(3.0),
                                base_input_limit: session.battle.input_limit_secs.max(3.0),
                                last_hit_zone: None,
                                guard_ready: false,
                                block_window: None,
                                hitstop: 0.0,
                                pending_hitstop: 0.0,
                                pending_hit_fx: None,
                                pending_super_fx: None,
                                p1_fighter: session.p1_fighter,
                                p2_fighter: session.p2_fighter,
                            };
                            if net_role == NetRole::Host
                                && let Some(ref mut session_net) = net
                            {
                                session_net.handle.send(NetCommand::SendSnapshot(Box::new(
                                    active.network_snapshot(&[]),
                                )));
                                session_net.battle_started = true;
                                session_net
                                    .handle
                                    .send(NetCommand::SendLobby("对战开始！".into()));
                            }
                            commands.insert_resource(active);
                            next.set(AppState::InBattle);
                        }
                        Err(err) => eprintln!("无法开始对战: {err}"),
                    }
                }
            }
        }
    }
}

fn clamp_word_count(session: &mut SessionConfig) {
    session.battle.word_count = session.battle.word_count.clamp(1, 40);
}

fn refresh_wordpack_labels(
    session: Res<SessionConfig>,
    library: Res<WordPackLibrary>,
    mode: Res<SelectedMode>,
    mut pack_q: Query<&mut Text, (With<PackNameLabel>, Without<WordCountLabel>)>,
    mut count_q: Query<&mut Text, (With<WordCountLabel>, Without<PackNameLabel>)>,
) {
    if let Ok(mut text) = pack_q.single_mut() {
        let label = library
            .packs
            .get(session.pack_index)
            .map(|p| format!("词库：{}（{} 词）", p.name, p.words.len()))
            .unwrap_or_else(|| "无词库".into());
        **text = label;
    }
    if let Ok(mut text) = count_q.single_mut() {
        **text = word_count_label(&session, &library, &mode);
    }
}

fn word_count_label(
    session: &SessionConfig,
    library: &WordPackLibrary,
    mode: &SelectedMode,
) -> String {
    let target = session.battle.word_count.max(1);
    let Some(pack) = library.packs.get(session.pack_index) else {
        return "本局不重复单词数：0".into();
    };
    let available = match mode.play {
        PlayMode::SingleCampaign => stage_at(session.stage_index, session.age_profile)
            .map(|stage| available_unique_word_count(&pack.words, stage.word_band))
            .unwrap_or(pack.words.len()),
        _ => pack.words.len(),
    };
    let actual = target.min(available);
    if actual < target {
        format!("本局不重复单词数：{actual}（目标 {target}，可用词不足）")
    } else {
        format!("本局不重复单词数：{actual}")
    }
}

fn cleanup_wordpack_ui(mut commands: Commands, q: Query<Entity, With<WordPackRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}
