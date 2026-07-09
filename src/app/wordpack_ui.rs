use bevy::prelude::*;
use std::path::PathBuf;

use crate::app::resources::{
    ActiveBattle, GameFont, NetSession, PlayMode, SelectedMode, SessionConfig, WordPackLibrary,
};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_DARK, BG_PANEL, BUTTON, BUTTON_HOVER, TEXT, TEXT_DIM, menu_button_node, root_node,
};
use crate::core::{load_word_packs_from_dir, AiController, BattleState, Side};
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
    let mut dirs = Vec::new();
    dirs.push(PathBuf::from("assets/wordpacks"));
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        dirs.push(PathBuf::from(manifest).join("assets/wordpacks"));
    }

    let mut packs = Vec::new();
    for d in dirs {
        let found = load_word_packs_from_dir(&d);
        if !found.is_empty() {
            packs = found;
            break;
        }
    }

    if packs.is_empty() {
        let fallback = crate::core::load_word_pack_from_str(
            r#"{
              "name": "内置 Demo",
              "words": [
                {"en":"apple","zh":"苹果"},
                {"en":"school","zh":"学校"},
                {"en":"book","zh":"书"},
                {"en":"water","zh":"水"},
                {"en":"friend","zh":"朋友"},
                {"en":"cat","zh":"猫"},
                {"en":"dog","zh":"狗"},
                {"en":"sun","zh":"太阳"},
                {"en":"moon","zh":"月亮"},
                {"en":"star","zh":"星星"}
              ]
            }"#,
        )
        .expect("embedded pack");
        packs.push(fallback);
    }

    commands.insert_resource(WordPackLibrary { packs });
}

fn spawn_wordpack_ui(
    mut commands: Commands,
    font: Res<GameFont>,
    library: Res<WordPackLibrary>,
    session: Res<SessionConfig>,
) {
    let font_h = font.0.clone();
    let pack_name = library
        .packs
        .get(session.pack_index)
        .map(|p| format!("词库：{}（{} 词）", p.name, p.words.len()))
        .unwrap_or_else(|| "无词库".into());
    let count_label = format!("本局单词数：{}", session.battle.word_count);

    commands
        .spawn((WordPackRoot, root_node(), BackgroundColor(BG_DARK)))
        .with_children(|parent| {
            parent.spawn((
                Text::new("准备对战"),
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
                        PackNameLabel,
                        Text::new(pack_name),
                        TextFont {
                            font: font_h.clone(),
                            font_size: 22.0,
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
                            font: font_h.clone(),
                            font_size: 22.0,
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
                            small_btn(row, &font_h, "− 减少", WpAction::DecCount);
                            small_btn(row, &font_h, "+ 增加", WpAction::IncCount);
                        });

                    panel.spawn((
                        Text::new("提示：完整输入英文后按 Enter 发动攻击"),
                        TextFont {
                            font: font_h.clone(),
                            font_size: 16.0,
                            ..default()
                        },
                        TextColor(TEXT_DIM),
                    ));
                });

            spawn_main_btn(parent, &font_h, "开始对战", WpAction::Start);
            spawn_main_btn(parent, &font_h, "返回", WpAction::Back);
        });
}

fn small_btn(parent: &mut ChildBuilder, font: &Handle<Font>, label: &str, action: WpAction) {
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
            BorderColor(ACCENT),
            action,
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(label),
                TextFont {
                    font: font.clone(),
                    font_size: 18.0,
                    ..default()
                },
                TextColor(TEXT),
            ));
        });
}

fn spawn_main_btn(parent: &mut ChildBuilder, font: &Handle<Font>, label: &str, action: WpAction) {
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
    mut commands: Commands,
    mut net: Option<ResMut<NetSession>>,
    query: Query<(&Interaction, &WpAction), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match *action {
            WpAction::Back => {
                match mode.play {
                    PlayMode::SingleCampaign => next.set(AppState::StageSelect),
                    PlayMode::MultiplayerHost => next.set(AppState::Lobby),
                    PlayMode::MultiplayerGuest => next.set(AppState::GuestWait),
                }
            }
            WpAction::PrevPack => {
                if !library.packs.is_empty() {
                    let n = library.packs.len();
                    session.pack_index = (session.pack_index + n - 1) % n;
                    clamp_word_count(&mut session, &library);
                }
            }
            WpAction::NextPack => {
                if !library.packs.is_empty() {
                    let n = library.packs.len();
                    session.pack_index = (session.pack_index + 1) % n;
                    clamp_word_count(&mut session, &library);
                }
            }
            WpAction::DecCount => {
                session.battle.word_count = session.battle.word_count.saturating_sub(1).max(1);
            }
            WpAction::IncCount => {
                let max = library
                    .packs
                    .get(session.pack_index)
                    .map(|p| p.words.len())
                    .unwrap_or(1)
                    .max(1);
                session.battle.word_count = (session.battle.word_count + 1).min(max);
            }
            WpAction::Start => {
                if let Some(pack) = library.packs.get(session.pack_index) {
                    clamp_word_count(&mut session, &library);
                    let (p1, p2, ai, net_role, local_side) = match mode.play {
                        PlayMode::SingleCampaign => (
                            "小朋友".to_string(),
                            "电脑".to_string(),
                            Some(AiController::new(Side::P2, session.battle.ai_delay_ms)),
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
                                "主机".to_string(),
                                peer,
                                None,
                                NetRole::Host,
                                Side::P1,
                            )
                        }
                        PlayMode::MultiplayerGuest => {
                            // Guest should not start from this screen.
                            eprintln!("客机不能选词开打");
                            continue;
                        }
                    };

                    match BattleState::new(&session.battle, &pack.words, p1, p2) {
                        Ok(state) => {
                            // Push initial snapshot to guest if host.
                            if net_role == NetRole::Host {
                                if let Some(ref mut session_net) = net {
                                    let snap = state.snapshot("对战开始！");
                                    session_net.handle.send(NetCommand::SendSnapshot(snap));
                                    session_net.battle_started = true;
                                    session_net
                                        .handle
                                        .send(NetCommand::SendLobby("对战开始！".into()));
                                }
                            }

                            commands.insert_resource(ActiveBattle {
                                state,
                                ai,
                                typed: String::new(),
                                feedback: "请输入英文单词，按 Enter 提交".into(),
                                feedback_timer: 0.0,
                                hit_flash: 0.0,
                                last_attacker: None,
                                local_side,
                                net_role,
                                guest_view: None,
                            });
                            next.set(AppState::InBattle);
                        }
                        Err(err) => eprintln!("无法开始对战: {err}"),
                    }
                }
            }
        }
    }
}

fn clamp_word_count(session: &mut SessionConfig, library: &WordPackLibrary) {
    let max = library
        .packs
        .get(session.pack_index)
        .map(|p| p.words.len())
        .unwrap_or(1)
        .max(1);
    session.battle.word_count = session.battle.word_count.clamp(1, max);
}

fn refresh_wordpack_labels(
    session: Res<SessionConfig>,
    library: Res<WordPackLibrary>,
    mut pack_q: Query<&mut Text, (With<PackNameLabel>, Without<WordCountLabel>)>,
    mut count_q: Query<&mut Text, (With<WordCountLabel>, Without<PackNameLabel>)>,
) {
    if let Ok(mut text) = pack_q.get_single_mut() {
        let label = library
            .packs
            .get(session.pack_index)
            .map(|p| format!("词库：{}（{} 词）", p.name, p.words.len()))
            .unwrap_or_else(|| "无词库".into());
        **text = label;
    }
    if let Ok(mut text) = count_q.get_single_mut() {
        **text = format!("本局单词数：{}", session.battle.word_count);
    }
}

fn cleanup_wordpack_ui(mut commands: Commands, q: Query<Entity, With<WordPackRoot>>) {
    for e in &q {
        commands.entity(e).despawn_recursive();
    }
}
