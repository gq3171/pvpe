use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;

use crate::app::resources::{ActiveBattle, GameFont, MatchOutcome, NetSession, SessionConfig};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_DARK, HP_BACK, HP_GREEN, P1_COLOR, P2_COLOR, STAGE, TEXT, TEXT_DIM,
};
use crate::core::{blanks_display, stage_at, stage_count, BattleEvent, Side};
use crate::net::{NetCommand, NetEvent, NetRole};

pub struct BattleViewPlugin;

impl Plugin for BattleViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::InBattle), spawn_battle_ui)
            .add_systems(OnExit(AppState::InBattle), cleanup_battle_ui)
            .add_systems(
                Update,
                (
                    poll_battle_net,
                    battle_text_input,
                    battle_ai_tick,
                    battle_feedback_timers,
                    sync_battle_ui,
                    check_battle_finished,
                )
                    .chain()
                    .run_if(in_state(AppState::InBattle)),
            );
    }
}

#[derive(Component)]
struct BattleRoot;

#[derive(Component)]
struct P1HpFill;

#[derive(Component)]
struct P2HpFill;

#[derive(Component)]
struct P1HpText;

#[derive(Component)]
struct P2HpText;

#[derive(Component)]
struct PromptZhText;

#[derive(Component)]
struct BlanksText;

#[derive(Component)]
struct TypedText;

#[derive(Component)]
struct FeedbackText;

#[derive(Component)]
struct WordsLeftText;

#[derive(Component)]
struct TurnText;

#[derive(Component)]
struct Fighter {
    side: Side,
}

fn spawn_battle_ui(mut commands: Commands, font: Res<GameFont>, battle: Res<ActiveBattle>) {
    let font_h = font.0.clone();
    let (p1_name, p2_name, p1_hp, p2_hp, max_hp, words, turn_s, prompt, blank) =
        view_fields(&battle);

    commands
        .spawn((
            BattleRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(16.0)),
                row_gap: Val::Px(8.0),
                ..default()
            },
            BackgroundColor(BG_DARK),
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Px(64.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: Val::Px(16.0),
                ..default()
            })
            .with_children(|top| {
                hp_block(top, &font_h, Side::P1, &p1_name, p1_hp, max_hp);
                top.spawn((
                    WordsLeftText,
                    Text::new(format!("剩余 {words} 词")),
                    TextFont {
                        font: font_h.clone(),
                        font_size: 20.0,
                        ..default()
                    },
                    TextColor(ACCENT),
                ));
                hp_block(top, &font_h, Side::P2, &p2_name, p2_hp, max_hp);
            });

            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceAround,
                    align_items: AlignItems::FlexEnd,
                    padding: UiRect::all(Val::Px(24.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(STAGE),
                BorderColor(ACCENT),
            ))
            .with_children(|stage| {
                fighter_box(stage, &font_h, Side::P1, &p1_name);
                fighter_box(stage, &font_h, Side::P2, &p2_name);
            });

            root.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(8.0),
                padding: UiRect::all(Val::Px(12.0)),
                ..default()
            })
            .with_children(|prompt_area| {
                prompt_area.spawn((
                    TurnText,
                    Text::new(turn_s),
                    TextFont {
                        font: font_h.clone(),
                        font_size: 20.0,
                        ..default()
                    },
                    TextColor(TEXT_DIM),
                ));
                prompt_area.spawn((
                    PromptZhText,
                    Text::new(prompt),
                    TextFont {
                        font: font_h.clone(),
                        font_size: 40.0,
                        ..default()
                    },
                    TextColor(TEXT),
                ));
                prompt_area.spawn((
                    BlanksText,
                    Text::new(blanks_display(blank, "")),
                    TextFont {
                        font: font_h.clone(),
                        font_size: 36.0,
                        ..default()
                    },
                    TextColor(ACCENT),
                ));
                prompt_area.spawn((
                    TypedText,
                    Text::new(" "),
                    TextFont {
                        font: font_h.clone(),
                        font_size: 28.0,
                        ..default()
                    },
                    TextColor(TEXT),
                ));
                prompt_area.spawn((
                    FeedbackText,
                    Text::new(battle.feedback.clone()),
                    TextFont {
                        font: font_h.clone(),
                        font_size: 18.0,
                        ..default()
                    },
                    TextColor(TEXT_DIM),
                ));
            });
        });
}

fn view_fields(
    battle: &ActiveBattle,
) -> (String, String, i32, i32, i32, usize, String, String, usize) {
    if let Some(ref v) = battle.guest_view {
        let turn_s = format!(
            "当前回合：{}",
            match v.turn {
                Side::P1 => v.p1_name.as_str(),
                Side::P2 => v.p2_name.as_str(),
            }
        );
        (
            v.p1_name.clone(),
            v.p2_name.clone(),
            v.p1_hp,
            v.p2_hp,
            v.max_hp,
            v.words_remaining,
            turn_s,
            v.prompt_zh.clone(),
            v.blank_len,
        )
    } else {
        let b = &battle.state;
        (
            b.p1_name.clone(),
            b.p2_name.clone(),
            b.p1_hp,
            b.p2_hp,
            b.max_hp,
            b.words_remaining(),
            turn_label(b),
            b.prompt_zh().unwrap_or("").to_string(),
            b.blank_len(),
        )
    }
}

fn hp_block(
    parent: &mut ChildBuilder,
    font: &Handle<Font>,
    side: Side,
    name: &str,
    hp: i32,
    max_hp: i32,
) {
    let color = match side {
        Side::P1 => P1_COLOR,
        Side::P2 => P2_COLOR,
    };
    let pct = (hp as f32 / max_hp.max(1) as f32).clamp(0.0, 1.0) * 100.0;

    parent
        .spawn(Node {
            width: Val::Percent(40.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|col| {
            col.spawn((
                Text::new(name.to_string()),
                TextFont {
                    font: font.clone(),
                    font_size: 18.0,
                    ..default()
                },
                TextColor(color),
            ));
            col.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(18.0),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(HP_BACK),
                BorderColor(TEXT_DIM),
            ))
            .with_children(|bar| {
                let node = Node {
                    width: Val::Percent(pct),
                    height: Val::Percent(100.0),
                    ..default()
                };
                match side {
                    Side::P1 => {
                        bar.spawn((P1HpFill, node, BackgroundColor(HP_GREEN)));
                    }
                    Side::P2 => {
                        bar.spawn((P2HpFill, node, BackgroundColor(HP_GREEN)));
                    }
                }
            });
            let hp_label = format!("HP {hp}/{max_hp}");
            match side {
                Side::P1 => {
                    col.spawn((
                        P1HpText,
                        Text::new(hp_label),
                        TextFont {
                            font: font.clone(),
                            font_size: 14.0,
                            ..default()
                        },
                        TextColor(TEXT_DIM),
                    ));
                }
                Side::P2 => {
                    col.spawn((
                        P2HpText,
                        Text::new(hp_label),
                        TextFont {
                            font: font.clone(),
                            font_size: 14.0,
                            ..default()
                        },
                        TextColor(TEXT_DIM),
                    ));
                }
            }
        });
}

fn fighter_box(parent: &mut ChildBuilder, font: &Handle<Font>, side: Side, name: &str) {
    let color = match side {
        Side::P1 => P1_COLOR,
        Side::P2 => P2_COLOR,
    };
    parent
        .spawn((
            Fighter { side },
            Node {
                width: Val::Px(120.0),
                height: Val::Px(180.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(3.0)),
                ..default()
            },
            BackgroundColor(color),
            BorderColor(TEXT),
        ))
        .with_children(|f| {
            f.spawn((
                Text::new(name.to_string()),
                TextFont {
                    font: font.clone(),
                    font_size: 20.0,
                    ..default()
                },
                TextColor(TEXT),
            ));
        });
}

fn turn_label(b: &crate::core::BattleState) -> String {
    let name = match b.turn {
        Side::P1 => b.p1_name.as_str(),
        Side::P2 => b.p2_name.as_str(),
    };
    format!("当前回合：{name}")
}

fn battle_text_input(
    mut events: EventReader<KeyboardInput>,
    mut battle: ResMut<ActiveBattle>,
    net: Option<Res<NetSession>>,
) {
    if !battle.can_type() {
        return;
    }

    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        match &ev.logical_key {
            Key::Enter => {
                let typed = std::mem::take(&mut battle.typed);
                apply_submit(&mut battle, &typed, net.as_deref());
            }
            Key::Backspace => {
                battle.typed.pop();
            }
            Key::Character(c) => {
                for ch in c.chars() {
                    if ch.is_ascii_alphabetic() && battle.typed.len() < 32 {
                        battle.typed.push(ch.to_ascii_lowercase());
                    }
                }
            }
            _ => {}
        }
    }
}

fn apply_submit(battle: &mut ActiveBattle, typed: &str, net: Option<&NetSession>) {
    if typed.is_empty() {
        battle.feedback = "请先输入单词".into();
        battle.feedback_timer = 1.5;
        return;
    }

    match battle.net_role {
        NetRole::Guest => {
            if let Some(session) = net {
                session.handle.send(NetCommand::SubmitWord(typed.to_string()));
                battle.feedback = "已提交，等待主机判定…".into();
                battle.feedback_timer = 1.0;
                battle.typed.clear();
            }
        }
        NetRole::Host | NetRole::Offline => {
            let events = battle.state.submit(typed);
            handle_events(battle, &events);
            if battle.net_role == NetRole::Host {
                if let Some(session) = net {
                    let snap = battle.state.snapshot(&battle.feedback);
                    session.handle.send(NetCommand::SendSnapshot(snap));
                }
            }
        }
    }
}

fn handle_events(battle: &mut ActiveBattle, events: &[BattleEvent]) {
    for e in events {
        match e {
            BattleEvent::Correct {
                attacker, damage, ..
            } => {
                battle.feedback = format!("{} 拼写正确！攻击 -{damage} HP", attacker.label());
                battle.feedback_timer = 1.2;
                battle.hit_flash = 0.35;
                battle.last_attacker = Some(*attacker);
                battle.typed.clear();
                if let Some(ai) = battle.ai.as_mut() {
                    ai.reset_timer();
                }
            }
            BattleEvent::Wrong { failed } => {
                battle.feedback = format!("{} 拼写错误，换手！", failed.label());
                battle.feedback_timer = 1.2;
                battle.typed.clear();
                if let Some(ai) = battle.ai.as_mut() {
                    ai.reset_timer();
                }
            }
            BattleEvent::NewPrompt { .. } => {
                battle.typed.clear();
            }
            BattleEvent::Finished { winner } => {
                battle.feedback = format!("{} 获胜！", winner.label());
                battle.feedback_timer = 3.0;
            }
        }
    }
}

fn poll_battle_net(mut battle: ResMut<ActiveBattle>, net: Option<ResMut<NetSession>>) {
    let Some(mut session) = net else {
        return;
    };

    while let Some(ev) = session.handle.try_recv() {
        match ev {
            NetEvent::GuestSubmit(text) => {
                // Host applies guest word only on guest's turn.
                if battle.net_role == NetRole::Host && battle.state.turn == Side::P2 {
                    let events = battle.state.submit(&text);
                    handle_events(&mut battle, &events);
                    let snap = battle.state.snapshot(&battle.feedback);
                    session.handle.send(NetCommand::SendSnapshot(snap));
                }
            }
            NetEvent::Snapshot(snap) => {
                if battle.net_role == NetRole::Guest {
                    if snap.feedback.contains("攻击") {
                        battle.hit_flash = 0.35;
                        // Infer attacker from turn change roughly: if feedback has P1/P2
                        if snap.feedback.contains("P1") {
                            battle.last_attacker = Some(Side::P1);
                        } else if snap.feedback.contains("P2") {
                            battle.last_attacker = Some(Side::P2);
                        }
                    }
                    battle.feedback = snap.feedback.clone();
                    battle.feedback_timer = 1.2;
                    battle.typed.clear();
                    battle.guest_view = Some(snap);
                }
            }
            NetEvent::Disconnected => {
                battle.feedback = "对手已断开连接".into();
                battle.feedback_timer = 3.0;
            }
            NetEvent::Error(e) => {
                battle.feedback = e;
                battle.feedback_timer = 2.0;
            }
            _ => {}
        }
    }
}

fn battle_ai_tick(time: Res<Time>, mut battle: ResMut<ActiveBattle>) {
    if battle.net_role != NetRole::Offline || battle.is_finished() {
        return;
    }
    let dt_ms = (time.delta_secs() * 1000.0) as u64;
    let mut ai = battle.ai.take();
    if let Some(ref mut controller) = ai {
        let events = controller.tick(&mut battle.state, dt_ms);
        if !events.is_empty() {
            handle_events(&mut battle, &events);
        }
    }
    battle.ai = ai;
}

fn battle_feedback_timers(time: Res<Time>, mut battle: ResMut<ActiveBattle>) {
    let dt = time.delta_secs();
    if battle.feedback_timer > 0.0 {
        battle.feedback_timer = (battle.feedback_timer - dt).max(0.0);
    }
    if battle.hit_flash > 0.0 {
        battle.hit_flash = (battle.hit_flash - dt).max(0.0);
    }
}

fn sync_battle_ui(
    battle: Res<ActiveBattle>,
    mut p1_fill: Query<&mut Node, (With<P1HpFill>, Without<P2HpFill>)>,
    mut p2_fill: Query<&mut Node, (With<P2HpFill>, Without<P1HpFill>)>,
    mut p1_hp_text: Query<
        &mut Text,
        (
            With<P1HpText>,
            Without<P2HpText>,
            Without<PromptZhText>,
            Without<BlanksText>,
            Without<TypedText>,
            Without<FeedbackText>,
            Without<WordsLeftText>,
            Without<TurnText>,
        ),
    >,
    mut p2_hp_text: Query<
        &mut Text,
        (
            With<P2HpText>,
            Without<P1HpText>,
            Without<PromptZhText>,
            Without<BlanksText>,
            Without<TypedText>,
            Without<FeedbackText>,
            Without<WordsLeftText>,
            Without<TurnText>,
        ),
    >,
    mut prompt_zh: Query<
        &mut Text,
        (
            With<PromptZhText>,
            Without<P1HpText>,
            Without<P2HpText>,
            Without<BlanksText>,
            Without<TypedText>,
            Without<FeedbackText>,
            Without<WordsLeftText>,
            Without<TurnText>,
        ),
    >,
    mut blanks: Query<
        &mut Text,
        (
            With<BlanksText>,
            Without<P1HpText>,
            Without<P2HpText>,
            Without<PromptZhText>,
            Without<TypedText>,
            Without<FeedbackText>,
            Without<WordsLeftText>,
            Without<TurnText>,
        ),
    >,
    mut typed: Query<
        &mut Text,
        (
            With<TypedText>,
            Without<P1HpText>,
            Without<P2HpText>,
            Without<PromptZhText>,
            Without<BlanksText>,
            Without<FeedbackText>,
            Without<WordsLeftText>,
            Without<TurnText>,
        ),
    >,
    mut feedback: Query<
        &mut Text,
        (
            With<FeedbackText>,
            Without<P1HpText>,
            Without<P2HpText>,
            Without<PromptZhText>,
            Without<BlanksText>,
            Without<TypedText>,
            Without<WordsLeftText>,
            Without<TurnText>,
        ),
    >,
    mut words_left: Query<
        &mut Text,
        (
            With<WordsLeftText>,
            Without<P1HpText>,
            Without<P2HpText>,
            Without<PromptZhText>,
            Without<BlanksText>,
            Without<TypedText>,
            Without<FeedbackText>,
            Without<TurnText>,
        ),
    >,
    mut turn: Query<
        &mut Text,
        (
            With<TurnText>,
            Without<P1HpText>,
            Without<P2HpText>,
            Without<PromptZhText>,
            Without<BlanksText>,
            Without<TypedText>,
            Without<FeedbackText>,
            Without<WordsLeftText>,
        ),
    >,
    mut fighters: Query<(&Fighter, &mut BackgroundColor, &mut BorderColor)>,
) {
    let (p1_name, p2_name, p1_hp, p2_hp, max_hp, words, turn_s, prompt, blank) =
        view_fields(&battle);
    let max = max_hp.max(1) as f32;
    let _ = (p1_name, p2_name);

    if let Ok(mut node) = p1_fill.get_single_mut() {
        node.width = Val::Percent((p1_hp as f32 / max * 100.0).clamp(0.0, 100.0));
    }
    if let Ok(mut node) = p2_fill.get_single_mut() {
        node.width = Val::Percent((p2_hp as f32 / max * 100.0).clamp(0.0, 100.0));
    }
    if let Ok(mut t) = p1_hp_text.get_single_mut() {
        **t = format!("HP {p1_hp}/{max_hp}");
    }
    if let Ok(mut t) = p2_hp_text.get_single_mut() {
        **t = format!("HP {p2_hp}/{max_hp}");
    }
    if let Ok(mut t) = prompt_zh.get_single_mut() {
        **t = if prompt.is_empty() {
            "—".into()
        } else {
            prompt
        };
    }
    if let Ok(mut t) = blanks.get_single_mut() {
        **t = blanks_display(blank, &battle.typed);
    }
    if let Ok(mut t) = typed.get_single_mut() {
        if !battle.can_type() && !battle.is_finished() {
            **t = if battle.net_role == NetRole::Offline && battle.current_turn() == Side::P2 {
                "电脑思考中…".into()
            } else {
                "对方回合…".into()
            };
        } else if battle.typed.is_empty() {
            **t = " ".into();
        } else {
            **t = battle.typed.clone();
        }
    }
    if let Ok(mut t) = feedback.get_single_mut() {
        **t = if battle.feedback.is_empty() {
            "请输入英文单词，按 Enter 提交".into()
        } else {
            battle.feedback.clone()
        };
    }
    if let Ok(mut t) = words_left.get_single_mut() {
        **t = format!("剩余 {words} 词");
    }
    if let Ok(mut t) = turn.get_single_mut() {
        **t = turn_s;
    }

    let cur_turn = battle.current_turn();
    for (fighter, mut bg, mut border) in &mut fighters {
        let base = match fighter.side {
            Side::P1 => P1_COLOR,
            Side::P2 => P2_COLOR,
        };
        let is_turn = cur_turn == fighter.side && !battle.is_finished();
        let is_hit = battle.hit_flash > 0.0
            && battle
                .last_attacker
                .map(|a| a.opponent() == fighter.side)
                .unwrap_or(false);

        if is_hit {
            *bg = BackgroundColor(Color::srgb(1.0, 0.4, 0.4));
            *border = BorderColor(Color::srgb(1.0, 1.0, 1.0));
        } else if is_turn {
            *bg = BackgroundColor(base);
            *border = BorderColor(ACCENT);
        } else {
            *bg = BackgroundColor(base.with_alpha(0.75));
            *border = BorderColor(TEXT_DIM);
        }
    }
}

fn check_battle_finished(
    mut commands: Commands,
    battle: Res<ActiveBattle>,
    session: Res<SessionConfig>,
    mut next: ResMut<NextState<AppState>>,
) {
    if let Some(winner) = battle.winner() {
        let (p1_name, p2_name, p1_hp, p2_hp) = if let Some(ref v) = battle.guest_view {
            (v.p1_name.clone(), v.p2_name.clone(), v.p1_hp, v.p2_hp)
        } else {
            (
                battle.state.p1_name.clone(),
                battle.state.p2_name.clone(),
                battle.state.p1_hp,
                battle.state.p2_hp,
            )
        };
        let winner_name = match winner {
            Side::P1 => p1_name.clone(),
            Side::P2 => p2_name.clone(),
        };

        let (next_stage, stage_cleared) = if battle.net_role == NetRole::Offline && winner == Side::P1
        {
            let cleared = stage_at(session.stage_index).map(|s| s.name.to_string());
            let next_idx = session.stage_index + 1;
            let next = if next_idx < stage_count() {
                Some(next_idx)
            } else {
                None
            };
            (next, cleared)
        } else {
            (None, None)
        };

        commands.insert_resource(MatchOutcome {
            winner_name,
            p1_name,
            p2_name,
            p1_hp,
            p2_hp,
            next_stage,
            stage_cleared,
        });
        next.set(AppState::Result);
    }
}

fn cleanup_battle_ui(mut commands: Commands, q: Query<Entity, With<BattleRoot>>) {
    for e in &q {
        commands.entity(e).despawn_recursive();
    }
}
