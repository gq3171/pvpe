//! Error reinforce mode: practice only wrong-book words; brief answer reveal on miss.

use bevy::prelude::*;

use crate::app::audio::{SfxKind, SfxQueue};
use crate::app::resources::{GameFont, PlayMode, SelectedMode, SessionWrongBook};
use crate::app::speech::Speech;
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_PANEL, BUTTON, BUTTON_HOVER, BUTTON_OK, FEEDBACK_BAD, FEEDBACK_OK, TEXT, TEXT_DIM,
    menu_button_node, root_node,
};
use crate::core::{WordEntry, normalize_input};

pub struct ReinforcePlugin;

impl Plugin for ReinforcePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ReinforceSession>()
            .add_systems(OnEnter(AppState::Reinforce), spawn_reinforce)
            .add_systems(OnExit(AppState::Reinforce), cleanup_reinforce)
            .add_systems(
                Update,
                (
                    reinforce_input,
                    reinforce_speak_button,
                    reinforce_buttons,
                    reinforce_button_colors,
                    refresh_reinforce_ui,
                    reinforce_reveal_timer,
                )
                    .run_if(in_state(AppState::Reinforce)),
            );
    }
}

#[derive(Resource, Default)]
struct ReinforceSession {
    queue: Vec<WordEntry>,
    index: usize,
    typed: String,
    feedback: String,
    feedback_ok: bool,
    reveal: Option<String>,
    reveal_timer: f32,
    done: bool,
    cleared: u32,
    total_start: usize,
}

#[derive(Component)]
struct ReinforceRoot;

#[derive(Component)]
struct RfPrompt;

#[derive(Component)]
struct RfTyped;

#[derive(Component)]
struct RfFeedback;

#[derive(Component)]
struct RfProgress;

#[derive(Component)]
struct RfReveal;

#[derive(Component)]
struct RfSpeakBtn;

#[derive(Component, Clone, Copy)]
enum RfAction {
    Back,
}

fn current_en(session: &ReinforceSession) -> String {
    if session.done || session.queue.is_empty() {
        String::new()
    } else {
        let i = session.index % session.queue.len();
        session.queue[i].en.clone()
    }
}

fn current_zh(session: &ReinforceSession) -> String {
    if session.done || session.queue.is_empty() {
        "全部消化完啦！".into()
    } else {
        let i = session.index % session.queue.len();
        session.queue[i].zh.clone()
    }
}

fn progress_text(session: &ReinforceSession) -> String {
    if session.total_start == 0 {
        "没有需要强化的词".into()
    } else {
        format!(
            "剩余 {} 词 · 已移出 {} · 开始时 {}",
            session.queue.len(),
            session.cleared,
            session.total_start
        )
    }
}

fn spawn_reinforce(
    mut commands: Commands,
    font: Res<GameFont>,
    book: Res<SessionWrongBook>,
    mut session: ResMut<ReinforceSession>,
    mut speech: ResMut<Speech>,
) {
    let words = book.0.as_word_entries();
    let total = words.len();
    *session = ReinforceSession {
        queue: words,
        index: 0,
        typed: String::new(),
        feedback: if total == 0 {
            "错词本是空的".into()
        } else {
            "看中文，听读音，输入英文；连对 2 次可移出错词本".into()
        },
        feedback_ok: true,
        reveal: None,
        reveal_timer: 0.0,
        done: total == 0,
        cleared: 0,
        total_start: total,
    };

    let en0 = current_en(&session);
    if !en0.is_empty() {
        speech.say(&en0);
    }

    let font_h = font.0.clone();
    let prompt = current_zh(&session);

    commands
        .spawn((ReinforceRoot, root_node()))
        .with_children(|parent| {
            parent.spawn((
                Text::new("错误强化训练"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(40.0),
                    ..default()
                },
                TextColor(ACCENT),
            ));
            parent.spawn((
                Text::new("战斗里不公布答案 · 这里专门消化错过的词"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));

            parent
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(24.0)),
                        row_gap: Val::Px(12.0),
                        align_items: AlignItems::Center,
                        border: UiRect::all(Val::Px(3.0)),
                        min_width: Val::Px(480.0),
                        ..default()
                    },
                    BackgroundColor(BG_PANEL),
                    BorderColor::all(ACCENT),
                ))
                .with_children(|panel| {
                    panel.spawn((
                        RfProgress,
                        Text::new(progress_text(&session)),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(18.0),
                            ..default()
                        },
                        TextColor(TEXT_DIM),
                    ));
                    panel
                        .spawn(Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(16.0),
                            ..default()
                        })
                        .with_children(|row| {
                            row.spawn((
                                RfPrompt,
                                Text::new(prompt),
                                TextFont {
                                    font: font_h.clone().into(),
                                    font_size: FontSize::Px(56.0),
                                    ..default()
                                },
                                TextColor(TEXT),
                            ));
                            row.spawn((
                                Button,
                                RfSpeakBtn,
                                Node {
                                    width: Val::Px(88.0),
                                    height: Val::Px(72.0),
                                    flex_direction: FlexDirection::Column,
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    border: UiRect::all(Val::Px(3.0)),
                                    row_gap: Val::Px(2.0),
                                    padding: UiRect::all(Val::Px(4.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.95, 0.72, 0.15)),
                                BorderColor::all(Color::srgb(1.0, 0.95, 0.4)),
                            ))
                            .with_children(|b| {
                                b.spawn((
                                    Text::new("听"),
                                    TextFont {
                                        font: font_h.clone().into(),
                                        font_size: FontSize::Px(32.0),
                                        ..default()
                                    },
                                    TextColor(Color::srgb(0.15, 0.1, 0.05)),
                                ));
                                b.spawn((
                                    Text::new("读音"),
                                    TextFont {
                                        font: font_h.clone().into(),
                                        font_size: FontSize::Px(14.0),
                                        ..default()
                                    },
                                    TextColor(Color::srgb(0.25, 0.18, 0.08)),
                                ));
                            });
                        });
                    panel.spawn((
                        Text::new("点「听·读音」可反复听"),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(TEXT_DIM),
                    ));
                    panel.spawn((
                        RfTyped,
                        Text::new("_"),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(36.0),
                            ..default()
                        },
                        TextColor(ACCENT),
                    ));
                    panel.spawn((
                        RfReveal,
                        Text::new(""),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(22.0),
                            ..default()
                        },
                        TextColor(FEEDBACK_BAD),
                    ));
                    panel.spawn((
                        RfFeedback,
                        Text::new(session.feedback.clone()),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(20.0),
                            ..default()
                        },
                        TextColor(TEXT_DIM),
                    ));
                });

            parent
                .spawn((
                    Button,
                    menu_button_node(),
                    BackgroundColor(BUTTON),
                    BorderColor::all(ACCENT),
                    RfAction::Back,
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new("返回主菜单"),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(22.0),
                            ..default()
                        },
                        TextColor(TEXT),
                    ));
                });
        });
}

fn reinforce_input(
    mut events: MessageReader<bevy::input::keyboard::KeyboardInput>,
    mut session: ResMut<ReinforceSession>,
    mut book: ResMut<SessionWrongBook>,
    mut sfx: ResMut<SfxQueue>,
    mut speech: ResMut<Speech>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    use bevy::input::ButtonState;
    use bevy::input::keyboard::Key;

    if session.done {
        return;
    }
    if session.reveal.is_some() {
        if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
            session.reveal = None;
            session.reveal_timer = 0.0;
            advance_index(&mut session);
            let en = current_en(&session);
            if !en.is_empty() {
                speech.say(&en);
            }
        }
        return;
    }

    let mut submit_now = false;
    let need = current_en(&session).chars().count();
    let cap = if need > 0 { need } else { 32 };

    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        match &ev.logical_key {
            // Optional backup; primary is auto-submit when blanks are full.
            Key::Enter => {
                submit_now = true;
            }
            Key::Backspace => {
                session.typed.pop();
                while session
                    .typed
                    .chars()
                    .last()
                    .is_some_and(|c| !c.is_ascii_alphabetic())
                {
                    session.typed.pop();
                }
            }
            Key::Character(c) => {
                let answer = current_en(&session);
                for ch in c.chars() {
                    if session.typed.chars().count() >= cap {
                        break;
                    }
                    if ch.is_ascii_alphabetic() {
                        session.typed.push(ch.to_ascii_lowercase());
                        // Auto-fill spaces / hyphens in multi-word answers.
                        loop {
                            match answer.chars().nth(session.typed.chars().count()) {
                                Some(sep) if !sep.is_ascii_alphabetic() => {
                                    session.typed.push(sep);
                                }
                                _ => break,
                            }
                        }
                    } else if ch == ' ' || ch == '-' || ch == '\'' {
                        session.typed.push(ch);
                    }
                }
                if need > 0 && session.typed.chars().count() >= need {
                    submit_now = true;
                }
            }
            _ => {}
        }
    }

    if submit_now {
        try_submit(&mut session, &mut book, &mut sfx, &mut speech);
    }
}

fn reinforce_speak_button(
    session: Res<ReinforceSession>,
    mut speech: ResMut<Speech>,
    mut sfx: ResMut<SfxQueue>,
    mut query: Query<
        (&Interaction, &mut BackgroundColor),
        (Changed<Interaction>, With<RfSpeakBtn>),
    >,
) {
    for (interaction, mut bg) in &mut query {
        match *interaction {
            Interaction::Pressed => {
                *bg = BackgroundColor(Color::srgb(1.0, 0.85, 0.3));
                let en = current_en(&session);
                if !en.is_empty() {
                    sfx.play(SfxKind::Listen);
                    speech.say_again(&en);
                }
            }
            Interaction::Hovered => *bg = BackgroundColor(Color::srgb(1.0, 0.82, 0.28)),
            Interaction::None => *bg = BackgroundColor(Color::srgb(0.95, 0.72, 0.15)),
        }
    }
}

fn try_submit(
    session: &mut ReinforceSession,
    book: &mut SessionWrongBook,
    sfx: &mut SfxQueue,
    speech: &mut Speech,
) {
    if session.queue.is_empty() {
        session.done = true;
        return;
    }
    let i = session.index % session.queue.len();
    let word = session.queue[i].clone();
    let typed = normalize_input(&session.typed);
    session.typed.clear();

    if typed.is_empty() {
        session.feedback = "先输入英文（填满即提交）".into();
        session.feedback_ok = false;
        return;
    }

    if typed == word.en {
        sfx.play(SfxKind::Correct);
        speech.say(&word.en);
        let cleared = book.mark_correct(&word.en);
        if cleared {
            session.queue.remove(i);
            session.cleared += 1;
            session.feedback = format!("太棒了！「{}」已移出错词本", word.en);
            if session.queue.is_empty() {
                session.done = true;
                session.feedback = "错词全部消化完！去对战检验一下吧".into();
                sfx.play(SfxKind::Ko);
            }
            if !session.queue.is_empty() {
                session.index %= session.queue.len();
                let next = current_en(session);
                if !next.is_empty() {
                    speech.say(&next);
                }
            }
        } else {
            session.feedback = format!("正确！「{}」再对 1 次就移出", word.zh);
            advance_index(session);
            let next = current_en(session);
            if !next.is_empty() {
                speech.say(&next);
            }
        }
        session.feedback_ok = true;
    } else {
        sfx.play(SfxKind::Wrong);
        session.reveal = Some(word.en.clone());
        session.reveal_timer = 2.5;
        session.feedback = format!("再记一次 · 正确答案：{}（{}）", word.en, word.zh);
        session.feedback_ok = false;
        book.record(&word.en, &word.zh);
        speech.say_again(&word.en);
    }
}

fn advance_index(session: &mut ReinforceSession) {
    if session.queue.is_empty() {
        session.done = true;
        return;
    }
    session.index = (session.index + 1) % session.queue.len();
}

fn reinforce_reveal_timer(
    time: Res<Time>,
    mut session: ResMut<ReinforceSession>,
    mut speech: ResMut<Speech>,
) {
    if session.reveal.is_none() {
        return;
    }
    session.reveal_timer -= time.delta_secs();
    if session.reveal_timer <= 0.0 {
        session.reveal = None;
        advance_index(&mut session);
        let en = current_en(&session);
        if !en.is_empty() {
            speech.say(&en);
        }
    }
}

fn refresh_reinforce_ui(
    session: Res<ReinforceSession>,
    mut prompt: Query<
        &mut Text,
        (
            With<RfPrompt>,
            Without<RfTyped>,
            Without<RfFeedback>,
            Without<RfProgress>,
            Without<RfReveal>,
        ),
    >,
    mut typed: Query<
        &mut Text,
        (
            With<RfTyped>,
            Without<RfPrompt>,
            Without<RfFeedback>,
            Without<RfProgress>,
            Without<RfReveal>,
        ),
    >,
    mut feedback: Query<
        (&mut Text, &mut TextColor),
        (
            With<RfFeedback>,
            Without<RfPrompt>,
            Without<RfTyped>,
            Without<RfProgress>,
            Without<RfReveal>,
        ),
    >,
    mut progress: Query<
        &mut Text,
        (
            With<RfProgress>,
            Without<RfPrompt>,
            Without<RfTyped>,
            Without<RfFeedback>,
            Without<RfReveal>,
        ),
    >,
    mut reveal: Query<
        &mut Text,
        (
            With<RfReveal>,
            Without<RfPrompt>,
            Without<RfTyped>,
            Without<RfFeedback>,
            Without<RfProgress>,
        ),
    >,
) {
    if let Ok(mut t) = prompt.single_mut() {
        **t = current_zh(&session);
    }
    if let Ok(mut t) = typed.single_mut() {
        **t = if session.typed.is_empty() {
            if session.done {
                "完成".into()
            } else {
                "...".into()
            }
        } else {
            session.typed.clone()
        };
    }
    if let Ok((mut t, mut c)) = feedback.single_mut() {
        **t = session.feedback.clone();
        *c = TextColor(if session.feedback_ok {
            FEEDBACK_OK
        } else {
            FEEDBACK_BAD
        });
    }
    if let Ok(mut t) = progress.single_mut() {
        **t = progress_text(&session);
    }
    if let Ok(mut t) = reveal.single_mut() {
        **t = if let Some(ref en) = session.reveal {
            format!("正确答案：{en}  （Enter 继续）")
        } else {
            String::new()
        };
    }
}

fn reinforce_buttons(
    mut next: ResMut<NextState<AppState>>,
    mut mode: ResMut<SelectedMode>,
    mut sfx: ResMut<SfxQueue>,
    query: Query<(&Interaction, &RfAction), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        sfx.play(SfxKind::Click);
        match action {
            RfAction::Back => {
                mode.play = PlayMode::SingleCampaign;
                next.set(AppState::MainMenu);
            }
        }
    }
}

fn reinforce_button_colors(
    mut query: Query<(&Interaction, &mut BackgroundColor), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, mut color) in &mut query {
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(BUTTON_OK),
        };
    }
}

fn cleanup_reinforce(mut commands: Commands, q: Query<Entity, With<ReinforceRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}
