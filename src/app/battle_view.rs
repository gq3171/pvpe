use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;

use rand::Rng;

use crate::app::audio::{SfxKind, SfxQueue};
use crate::app::fighters::{FighterDef, fighter_for_side};
use crate::app::pause::battle_running;
use crate::app::resources::{
    ActiveBattle, FeedbackTone, FighterPose, GameFont, HitFxKind, HitFxRequest, HitFxStyle,
    HitZone, MatchOutcome, NetSession, SessionCampaign, SessionConfig, SessionStats,
    SessionWrongBook, SuperFxRequest,
};
use crate::app::speech::Speech;
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, FEEDBACK_BAD, FEEDBACK_INFO, FEEDBACK_OK, HP_BACK, HP_GREEN, P1_COLOR, P2_COLOR, TEXT,
    TEXT_DIM,
};
use crate::core::{BattleEvent, Side, blanks_display, stage_at, stage_count};
use crate::net::{NetCommand, NetEvent, NetRole};

pub struct BattleViewPlugin;

impl Plugin for BattleViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(AppState::InBattle),
            (spawn_battle_ui, speak_on_battle_enter),
        )
        .add_systems(OnExit(AppState::InBattle), cleanup_battle_ui)
        .add_systems(
            Update,
            (
                tick_hitstop,
                poll_battle_net,
                battle_text_input,
                battle_ai_tick,
                battle_feedback_timers,
                battle_input_countdown,
                battle_turn_pulse,
                battle_auto_speak,
                speak_button_interaction,
                animate_hp_bars,
                sync_battle_ui,
                sync_energy_and_flash,
                check_battle_finished,
            )
                .chain()
                .run_if(in_state(AppState::InBattle).and_then(battle_running)),
        );
    }
}

/// Arcade hitstop: freeze most combat while the impact "lands".
fn tick_hitstop(time: Res<Time>, mut battle: ResMut<ActiveBattle>) {
    if battle.hitstop > 0.0 {
        battle.hitstop = (battle.hitstop - time.delta_secs()).max(0.0);
    }
}

fn world_x_for_side(side: Side) -> f32 {
    match side {
        Side::P1 => -260.0,
        Side::P2 => 260.0,
    }
}

fn battle_fighter(battle: &ActiveBattle, side: Side) -> &'static FighterDef {
    fighter_for_side(battle.p1_fighter, battle.p2_fighter, side)
}

fn queue_hit_fx(battle: &mut ActiveBattle, kind: HitFxKind, struck: Side, attacker: Option<Side>) {
    // Attacks wait for the dash→strike contact frame; guard has no approach so play now.
    let wait_for_contact = !matches!(kind, HitFxKind::Guard);
    let (style, palette) = if let Some(att) = attacker {
        let f = battle_fighter(battle, att);
        let style = match kind {
            HitFxKind::Guard => HitFxStyle::GuardRipple,
            HitFxKind::Super => match f.hit_style {
                HitFxStyle::GuardRipple => HitFxStyle::Star,
                s => s,
            },
            HitFxKind::Heavy => match f.hit_style {
                HitFxStyle::Scatter => HitFxStyle::Star,
                HitFxStyle::CrossBurst => HitFxStyle::Slash,
                s => s,
            },
            HitFxKind::Light => f.hit_style,
        };
        (style, f.palette)
    } else {
        (
            pick_hit_fx_style(kind, battle.last_hit_zone, battle.combo),
            pick_hit_fx_palette(kind, battle.last_hit_zone),
        )
    };
    battle.pending_hit_fx = Some(HitFxRequest {
        kind,
        world_x: world_x_for_side(struck),
        wait_for_contact,
        style,
        palette,
    });
}

fn pick_hit_fx_style(kind: HitFxKind, zone: Option<HitZone>, combo: u32) -> HitFxStyle {
    if matches!(kind, HitFxKind::Guard) {
        return HitFxStyle::GuardRipple;
    }
    if matches!(kind, HitFxKind::Super) {
        return match (combo + palette_seed()) % 3 {
            0 => HitFxStyle::Star,
            1 => HitFxStyle::ShockRing,
            _ => HitFxStyle::Pillar,
        };
    }
    let roll = (palette_seed() + combo.wrapping_mul(3) + zone.map(|z| z as u32).unwrap_or(0)) % 6;
    match (kind, zone, roll) {
        (HitFxKind::Heavy, Some(HitZone::WeakPoint), _) => {
            if roll.is_multiple_of(2) {
                HitFxStyle::Star
            } else {
                HitFxStyle::Slash
            }
        }
        (HitFxKind::Heavy, _, 0 | 1) => HitFxStyle::Slash,
        (HitFxKind::Heavy, _, 2 | 3) => HitFxStyle::Pillar,
        (HitFxKind::Heavy, _, _) => HitFxStyle::ShockRing,
        (_, Some(HitZone::Low), 0 | 1) => HitFxStyle::Scatter,
        (_, Some(HitZone::Low), _) => HitFxStyle::CrossBurst,
        (_, Some(HitZone::High), 0) => HitFxStyle::Pillar,
        (_, Some(HitZone::High), _) => HitFxStyle::Slash,
        (_, _, 0) => HitFxStyle::ShockRing,
        (_, _, 1) => HitFxStyle::Scatter,
        (_, _, 2) => HitFxStyle::CrossBurst,
        (_, _, 3) => HitFxStyle::Slash,
        (_, _, 4) => HitFxStyle::Star,
        _ => HitFxStyle::CrossBurst,
    }
}

fn pick_hit_fx_palette(kind: HitFxKind, zone: Option<HitZone>) -> u8 {
    match kind {
        HitFxKind::Guard => 0,
        HitFxKind::Super => 1 + (palette_seed() % 3) as u8,
        HitFxKind::Heavy => match zone {
            Some(HitZone::WeakPoint) => 4,
            Some(HitZone::High) => 3,
            _ => 2 + (palette_seed() % 2) as u8,
        },
        HitFxKind::Light => match zone {
            Some(HitZone::Low) => 5,
            Some(HitZone::Mid) => 6 + (palette_seed() % 2) as u8,
            _ => (palette_seed() % 4) as u8,
        },
    }
}

fn palette_seed() -> u32 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_nanos() as u32).wrapping_mul(2654435761))
        .unwrap_or(1)
}

fn apply_hitstop(battle: &mut ActiveBattle, secs: f32) {
    // Floor so hitstop is always perceptible on 60fps (~7+ frames minimum).
    // Deferred to the stage impact frame so dash → strike is visible first.
    battle.pending_hitstop = battle.pending_hitstop.max(secs.max(0.12));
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
struct ComboText;

#[derive(Component)]
struct WordsLeftText;

#[derive(Component)]
struct TurnText;

#[derive(Component)]
struct TurnBanner;

#[derive(Component)]
struct InputPanel;

#[derive(Component)]
struct SpeakButton;

#[derive(Component)]
struct EnergyFill {
    side: Side,
}

#[derive(Component)]
struct EnergyLabel {
    side: Side,
}

fn spawn_energy_meter(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    title: &str,
    energy: f32,
    max: f32,
    is_p1: bool,
) {
    let side = if is_p1 { Side::P1 } else { Side::P2 };
    let pct = (energy / max.max(1.0) * 100.0).clamp(0.0, 100.0);
    let border = if is_p1 {
        Color::srgb(0.95, 0.7, 0.2)
    } else {
        Color::srgb(0.9, 0.35, 0.35)
    };
    parent
        .spawn(Node {
            width: Val::Percent(50.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(3.0),
            ..default()
        })
        .with_children(|col| {
            col.spawn((
                EnergyLabel { side },
                Text::new(format!("{title}  {pct:.0}%")),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(border),
            ));
            col.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(14.0),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.12, 0.1, 0.1)),
                BorderColor::all(border),
            ))
            .with_children(|bar| {
                bar.spawn((
                    EnergyFill { side },
                    Node {
                        width: Val::Percent(pct),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(if is_p1 {
                        Color::srgb(1.0, 0.75, 0.15)
                    } else {
                        Color::srgb(0.95, 0.35, 0.35)
                    }),
                ));
            });
        });
}

#[derive(Component)]
struct ScreenFlash;

#[derive(Component)]
struct SuperBanner;

#[derive(Component)]
struct HitCallout;

#[derive(Component)]
struct InputTimerText;

#[derive(Component)]
struct InputTimerFill;

#[derive(Component)]
struct HpFillAnim {
    side: Side,
    display_pct: f32,
}

fn speak_on_battle_enter(mut battle: ResMut<ActiveBattle>, mut speech: ResMut<Speech>) {
    // Character intro first; English word is spoken next frames by battle_auto_speak.
    let me = battle_fighter(&battle, battle.local_side);
    speech.say_info(me.voice_select);
    battle.sync_speak_word();
    battle.auto_spoken.clear();
}

/// When the prompt word changes, read it once for kids.
fn battle_auto_speak(mut battle: ResMut<ActiveBattle>, mut speech: ResMut<Speech>) {
    if battle.is_finished() {
        return;
    }
    battle.sync_speak_word();
    if battle.speak_en.is_empty() {
        return;
    }
    if battle.speak_en.eq_ignore_ascii_case(&battle.auto_spoken) {
        return;
    }
    speech.say(&battle.speak_en);
    battle.auto_spoken = battle.speak_en.clone();
}

fn spawn_battle_ui(mut commands: Commands, font: Res<GameFont>, battle: Res<ActiveBattle>) {
    let font_h = font.0.clone();
    let (p1_name, p2_name, p1_hp, p2_hp, max_hp, words, turn_s, prompt, blank) =
        view_fields(&battle);

    // Full-screen flash layer (super / hit) — sits under HUD children order-wise;
    // we spawn it first so later HUD draws on top.
    commands
        .spawn((
            BattleRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(Val::Px(10.0)),
                row_gap: Val::Px(4.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.0)),
        ))
        .with_children(|root| {
            root.spawn((
                ScreenFlash,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    left: Val::Px(0.0),
                    top: Val::Px(0.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.0)),
                ZIndex(10),
            ));
            // Super chant line — below HP/energy HUD, moderate size (was too high/large).
            root.spawn((
                SuperBanner,
                Text::new(""),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(20.0),
                    ..default()
                },
                TextColor(Color::srgb(1.0, 0.85, 0.2)),
                Node {
                    position_type: PositionType::Absolute,
                    // Sit under the dual energy bars, not overlapping the top HUD.
                    top: Val::Px(168.0),
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                ZIndex(11),
            ));
            // Big center HIT callout — kids must see every impact.
            root.spawn((
                HitCallout,
                Text::new(""),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(64.0),
                    ..default()
                },
                TextColor(Color::srgb(1.0, 0.9, 0.2)),
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Percent(38.0),
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                ZIndex(20),
            ));
            // Top HUD: HP rows only (energy is a separate full-width meter below,
            // so it never looks like the computer's HP bar).
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    padding: UiRect::all(Val::Px(8.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.05, 0.1, 0.88)),
                BorderColor::all(ACCENT),
            ))
            .with_children(|hud| {
                hud.spawn(Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(56.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(12.0),
                    ..default()
                })
                .with_children(|top| {
                    hp_block(top, &font_h, Side::P1, &p1_name, p1_hp, max_hp);
                    top.spawn((
                        WordsLeftText,
                        Text::new(format!("剩余 {words} 词")),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(18.0),
                            ..default()
                        },
                        TextColor(ACCENT),
                    ));
                    hp_block(top, &font_h, Side::P2, &p2_name, p2_hp, max_hp);
                });

                // Dual super meters — both fighters.
                hud.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(16.0),
                    ..default()
                })
                .with_children(|row| {
                    spawn_energy_meter(
                        row,
                        &font_h,
                        "小朋友 超必杀",
                        battle.p1_energy,
                        battle.energy_max,
                        true,
                    );
                    spawn_energy_meter(
                        row,
                        &font_h,
                        "电脑 超必杀",
                        battle.p2_energy,
                        battle.energy_max,
                        false,
                    );
                });
            });

            // Transparent spacer — fighters stay fully visible in the middle.
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    justify_content: JustifyContent::FlexStart,
                    align_items: AlignItems::Center,
                    padding: UiRect::top(Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.0)),
            ))
            .with_children(|mid| {
                // Small turn hint near top of stage, not covering feet.
                mid.spawn((
                    TurnBanner,
                    Text::new(if battle.can_type() {
                        "【 轮到你了！快拼写 】"
                    } else {
                        "…… 等待对方 ……"
                    }),
                    TextFont {
                        font: font_h.clone().into(),
                        font_size: FontSize::Px(22.0),
                        ..default()
                    },
                    TextColor(ACCENT),
                ));
            });

            // Bottom input HUD — pinned low so it does not cover fighters.
            root.spawn((
                InputPanel,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(6.0),
                    right: Val::Px(6.0),
                    bottom: Val::Px(4.0),
                    width: Val::Auto,
                    max_height: Val::Percent(36.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(2.0),
                    padding: UiRect::new(Val::Px(10.0), Val::Px(10.0), Val::Px(6.0), Val::Px(8.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.06, 0.1, 0.92)),
                BorderColor::all(ACCENT),
                ZIndex(15),
            ))
            .with_children(|prompt_area| {
                // Compact status row: turn/skill + timer on one band.
                prompt_area
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(12.0),
                        ..default()
                    })
                    .with_children(|band| {
                        band.spawn((
                            TurnText,
                            Text::new(turn_s),
                            TextFont {
                                font: font_h.clone().into(),
                                font_size: FontSize::Px(15.0),
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.82, 0.35)),
                        ));
                        band.spawn((
                            InputTimerText,
                            Text::new(format!("剩余 {:.0} 秒", battle.input_timer.ceil())),
                            TextFont {
                                font: font_h.clone().into(),
                                font_size: FontSize::Px(18.0),
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.85, 0.3)),
                        ));
                    });

                prompt_area
                    .spawn((
                        Node {
                            width: Val::Percent(90.0),
                            max_width: Val::Px(420.0),
                            height: Val::Px(8.0),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.15, 0.12, 0.1)),
                        BorderColor::all(Color::srgb(0.9, 0.5, 0.2)),
                    ))
                    .with_children(|bar| {
                        let pct = if battle.input_limit > 0.0 {
                            (battle.input_timer / battle.input_limit * 100.0).clamp(0.0, 100.0)
                        } else {
                            100.0
                        };
                        bar.spawn((
                            InputTimerFill,
                            Node {
                                width: Val::Percent(pct),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(1.0, 0.55, 0.15)),
                        ));
                    });

                // Chinese word (ONLY meaning) + listen button.
                prompt_area
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(12.0),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            PromptZhText,
                            Text::new(prompt),
                            TextFont {
                                font: font_h.clone().into(),
                                font_size: FontSize::Px(36.0),
                                ..default()
                            },
                            TextColor(TEXT),
                        ));
                        row.spawn((
                            Button,
                            SpeakButton,
                            Node {
                                width: Val::Px(72.0),
                                height: Val::Px(56.0),
                                flex_direction: FlexDirection::Column,
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border: UiRect::all(Val::Px(2.0)),
                                row_gap: Val::Px(1.0),
                                padding: UiRect::all(Val::Px(2.0)),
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
                                    font_size: FontSize::Px(26.0),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.15, 0.1, 0.05)),
                            ));
                            b.spawn((
                                Text::new("读音"),
                                TextFont {
                                    font: font_h.clone().into(),
                                    font_size: FontSize::Px(12.0),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.25, 0.18, 0.08)),
                            ));
                        });
                    });

                prompt_area.spawn((
                    BlanksText,
                    Text::new(blanks_display(blank, "")),
                    TextFont {
                        font: font_h.clone().into(),
                        font_size: FontSize::Px(30.0),
                        ..default()
                    },
                    TextColor(ACCENT),
                ));
                prompt_area.spawn((
                    TypedText,
                    Text::new(" "),
                    TextFont {
                        font: font_h.clone().into(),
                        font_size: FontSize::Px(26.0),
                        ..default()
                    },
                    TextColor(TEXT),
                ));
                // Compact combo + feedback on one visual band.
                prompt_area.spawn((
                    ComboText,
                    Text::new(""),
                    TextFont {
                        font: font_h.clone().into(),
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(ACCENT),
                ));
                prompt_area.spawn((
                    FeedbackText,
                    Text::new(battle.feedback.clone()),
                    TextFont {
                        font: font_h.clone().into(),
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(TEXT_DIM),
                ));
            });
        });
}

fn speak_button_interaction(
    mut battle: ResMut<ActiveBattle>,
    mut speech: ResMut<Speech>,
    mut sfx: ResMut<SfxQueue>,
    mut query: Query<
        (&Interaction, &mut BackgroundColor),
        (Changed<Interaction>, With<SpeakButton>),
    >,
) {
    for (interaction, mut bg) in &mut query {
        match *interaction {
            Interaction::Pressed => {
                *bg = BackgroundColor(Color::srgb(1.0, 0.85, 0.3));
                battle.sync_speak_word();
                if !battle.speak_en.is_empty() {
                    sfx.play(SfxKind::Listen);
                    speech.say_again(&battle.speak_en);
                }
            }
            Interaction::Hovered => *bg = BackgroundColor(Color::srgb(1.0, 0.82, 0.28)),
            Interaction::None => *bg = BackgroundColor(Color::srgb(0.95, 0.72, 0.15)),
        }
    }
}

fn view_fields(
    battle: &ActiveBattle,
) -> (String, String, i32, i32, i32, usize, String, String, usize) {
    if battle.super_mode
        && let Some(ref w) = battle.super_word
    {
        let b = &battle.state;
        let owner = battle.super_owner.unwrap_or(Side::P1);
        let f = battle_fighter(battle, owner);
        return (
            b.p1_name.clone(),
            b.p2_name.clone(),
            b.p1_hp,
            b.p2_hp,
            b.max_hp,
            b.words_remaining(),
            // Skill name alone (not glued to the Chinese word).
            format!("超必杀 · {} · 咏唱中", f.super_name),
            // Prompt is ONLY the Chinese meaning — kids focus on the word.
            w.zh.clone(),
            w.en.chars().count(),
        );
    }
    if let Some(ref bw) = battle.block_window {
        let b = &battle.state;
        return (
            b.p1_name.clone(),
            b.p2_name.clone(),
            b.p1_hp,
            b.p2_hp,
            b.max_hp,
            b.words_remaining(),
            "格挡！快拼短词".into(),
            bw.word.zh.clone(),
            bw.word.en.chars().count(),
        );
    }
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
    parent: &mut ChildSpawnerCommands<'_>,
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
                    font: font.clone().into(),
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                TextColor(color),
            ));
            col.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(24.0),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(HP_BACK),
                BorderColor::all(TEXT_DIM),
            ))
            .with_children(|bar| {
                let node = Node {
                    width: Val::Percent(pct),
                    height: Val::Percent(100.0),
                    ..default()
                };
                match side {
                    Side::P1 => {
                        bar.spawn((
                            P1HpFill,
                            HpFillAnim {
                                side: Side::P1,
                                display_pct: pct,
                            },
                            node,
                            BackgroundColor(HP_GREEN),
                        ));
                    }
                    Side::P2 => {
                        bar.spawn((
                            P2HpFill,
                            HpFillAnim {
                                side: Side::P2,
                                display_pct: pct,
                            },
                            node,
                            BackgroundColor(HP_GREEN),
                        ));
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
                            font: font.clone().into(),
                            font_size: FontSize::Px(16.0),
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
                            font: font.clone().into(),
                            font_size: FontSize::Px(16.0),
                            ..default()
                        },
                        TextColor(TEXT_DIM),
                    ));
                }
            }
        });
}

fn turn_label(b: &crate::core::BattleState) -> String {
    let name = match b.turn {
        Side::P1 => b.p1_name.as_str(),
        Side::P2 => b.p2_name.as_str(),
    };
    format!("当前回合：{name}")
}

struct AttackStyle {
    tag: &'static str,
    hit_flash: f32,
    screen_flash: f32,
    pose_secs: f32,
    hurt_secs: f32,
}

/// Combo tiers keep repeated correct answers from feeling identical.
/// Screen flash is mild on answer; the big pop is applied at strike contact in stage.
fn attack_style(combo: u32) -> AttackStyle {
    match combo {
        0 | 1 => AttackStyle {
            tag: "轻击",
            hit_flash: 0.25,
            screen_flash: 0.12,
            pose_secs: 0.42,
            hurt_secs: 0.35,
        },
        2 | 3 => AttackStyle {
            tag: "重击",
            hit_flash: 0.3,
            screen_flash: 0.16,
            pose_secs: 0.55,
            hurt_secs: 0.48,
        },
        4 | 5 => AttackStyle {
            tag: "烈焰连段",
            hit_flash: 0.35,
            screen_flash: 0.2,
            pose_secs: 0.62,
            hurt_secs: 0.55,
        },
        _ => AttackStyle {
            tag: "狂暴终结",
            hit_flash: 0.4,
            screen_flash: 0.24,
            pose_secs: 0.75,
            hurt_secs: 0.65,
        },
    }
}

fn random_praise() -> &'static str {
    const LINES: &[&str] = &[
        "漂亮！",
        "太棒了！",
        "记牢了！",
        "真厉害！",
        "完美拼写！",
        "就是这样！",
        "超帅！",
    ];
    let i = (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
        % LINES.len() as u128) as usize;
    LINES[i]
}

fn random_encourage() -> &'static str {
    const LINES: &[&str] = &["拼错了", "差一点点", "再听一次", "别着急", "还能翻盘"];
    let i = (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
        % LINES.len() as u128) as usize;
    LINES[i]
}

/// Current target English for typing (normal / block / super). Guest may lack it.
fn typing_target_en(battle: &ActiveBattle) -> Option<&str> {
    if battle.in_block_window() {
        return battle.block_window.as_ref().map(|w| w.word.en.as_str());
    }
    if battle.super_mode {
        return battle.super_word.as_ref().map(|w| w.en.as_str());
    }
    if battle.guest_view.is_some() {
        // Guest never sees the English answer; only blank length.
        return None;
    }
    battle.state.current_answer()
}

/// How many character slots the blank bar shows.
fn typing_slot_count(battle: &ActiveBattle) -> usize {
    if let Some(en) = typing_target_en(battle) {
        return en.chars().count();
    }
    if let Some(ref v) = battle.guest_view {
        return v.blank_len;
    }
    battle.state.blank_len()
}

/// Insert expected spaces / hyphens so kids only type letters.
fn auto_fill_separators(typed: &mut String, answer: &str) {
    loop {
        match answer.chars().nth(typed.chars().count()) {
            Some(c) if !c.is_ascii_alphabetic() => typed.push(c),
            _ => break,
        }
    }
}

/// One Backspace removes a letter and any auto-filled separators after it.
fn backspace_typed(typed: &mut String) {
    typed.pop();
    while typed
        .chars()
        .last()
        .is_some_and(|c| !c.is_ascii_alphabetic())
    {
        typed.pop();
    }
}

fn battle_text_input(
    mut events: MessageReader<KeyboardInput>,
    mut battle: ResMut<ActiveBattle>,
    net: Option<Res<NetSession>>,
    mut book: ResMut<SessionWrongBook>,
    mut sfx: ResMut<SfxQueue>,
    mut speech: ResMut<Speech>,
) {
    if !battle.can_type() || battle.hitstop > 0.0 {
        // Still drain events during hitstop so keys don't buffer oddly.
        if battle.hitstop > 0.0 {
            events.clear();
        }
        return;
    }

    let mut submit_now = false;
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        match &ev.logical_key {
            // Enter kept as optional backup (e.g. short / incomplete tries).
            Key::Enter => {
                submit_now = true;
            }
            Key::Backspace => {
                backspace_typed(&mut battle.typed);
            }
            Key::Character(c) => {
                let need = typing_slot_count(&battle);
                let cap = if need > 0 { need } else { 48 };
                let answer = typing_target_en(&battle).map(|s| s.to_string());
                for ch in c.chars() {
                    if battle.typed.chars().count() >= cap {
                        break;
                    }
                    if ch.is_ascii_alphabetic() {
                        battle.typed.push(ch.to_ascii_lowercase());
                        if let Some(ref en) = answer {
                            auto_fill_separators(&mut battle.typed, en);
                        }
                    } else if ch == ' ' || ch == '-' || ch == '\'' {
                        // Allow explicit separators for multi-word answers.
                        battle.typed.push(ch);
                    }
                }
                if need > 0 && battle.typed.chars().count() >= need {
                    submit_now = true;
                }
            }
            _ => {}
        }
    }

    if submit_now {
        let need = typing_slot_count(&battle);
        let typed = if need > 0 {
            battle.typed.chars().take(need).collect::<String>()
        } else {
            std::mem::take(&mut battle.typed)
        };
        battle.typed.clear();
        apply_submit(
            &mut battle,
            &typed,
            net.as_deref(),
            &mut book,
            &mut sfx,
            &mut speech,
        );
    }
}

fn apply_submit(
    battle: &mut ActiveBattle,
    typed: &str,
    net: Option<&NetSession>,
    book: &mut SessionWrongBook,
    sfx: &mut SfxQueue,
    speech: &mut Speech,
) {
    if typed.is_empty() {
        battle.feedback = "请先输入单词".into();
        battle.feedback_timer = 1.5;
        battle.feedback_tone = FeedbackTone::Info;
        return;
    }

    // The guest never mutates battle rules locally. The host interprets this
    // input as a normal answer or an active super challenge and returns one
    // authoritative structured snapshot.
    if battle.net_role == NetRole::Guest {
        if let Some(session) = net {
            session
                .handle
                .send(NetCommand::SubmitWord(typed.to_string()));
            battle.feedback = "已提交，等待主机判定…".into();
            battle.feedback_timer = 1.0;
            battle.feedback_tone = FeedbackTone::Info;
            battle.typed.clear();
        }
        return;
    }

    // --- 格挡窗口：对方出招前的短词防御 ---
    if battle.in_block_window() {
        resolve_block_submit(battle, typed, sfx);
        return;
    }

    // --- 超必杀挑战（能量满后的长词 / 错词）---
    if battle.super_mode {
        if let Some(event) = resolve_super_submit(battle, typed, book, sfx, speech) {
            send_host_snapshot(battle, net, std::slice::from_ref(&event));
        }
        return;
    }

    match battle.net_role {
        NetRole::Guest => unreachable!("guest returned before local resolution"),
        NetRole::Host | NetRole::Offline => {
            let mut events = battle.state.submit(typed);
            handle_events(battle, &events, book, sfx, speech);
            // After a successful hit, maybe arm super for that attacker.
            if events.iter().any(
                |e| matches!(e, BattleEvent::Correct { attacker, .. } if *attacker == Side::P1),
            ) {
                try_arm_super_after_hit(battle, Side::P1, book, speech);
            }
            if !battle.state.is_finished() {
                events.retain(|event| !matches!(event, BattleEvent::Finished { .. }));
            }
            send_host_snapshot(battle, net, &events);
        }
    }
}

fn send_host_snapshot(battle: &ActiveBattle, net: Option<&NetSession>, events: &[BattleEvent]) {
    if battle.net_role != NetRole::Host {
        return;
    }
    if let Some(session) = net {
        session.handle.send(NetCommand::SendSnapshot(Box::new(
            battle.network_snapshot(events),
        )));
    }
}

fn resolve_block_submit(battle: &mut ActiveBattle, typed: &str, sfx: &mut SfxQueue) {
    let Some(win) = battle.block_window.clone() else {
        return;
    };
    let ok = crate::core::normalize_input(typed) == win.word.en;
    battle.typed.clear();
    battle.clear_block_window();
    if ok {
        battle.guard_ready = true;
        battle.add_energy(battle.local_side, 16.0);
        battle.set_pose(battle.local_side, FighterPose::Guard, 0.55);
        battle.feedback = format!("格挡成功！下次受伤大幅减轻 · 能量+16 · ({})", win.word.en);
        battle.feedback_tone = FeedbackTone::Correct;
        battle.feedback_timer = 1.8;
        battle.screen_flash = 0.15;
        apply_hitstop(battle, 0.06);
        queue_hit_fx(battle, HitFxKind::Guard, battle.local_side, None);
        sfx.play(SfxKind::Correct);
        sfx.play(SfxKind::HitBlock);
    } else {
        battle.guard_ready = false;
        battle.feedback = format!(
            "格挡失败！正确答案：{}（{}）· 准备挨打或反击！",
            win.word.en, win.word.zh
        );
        battle.feedback_tone = FeedbackTone::Wrong;
        battle.feedback_timer = 2.4;
        sfx.play(SfxKind::Wrong);
    }
    // Restore normal speak word for the ongoing fight.
    battle.sync_speak_word();
    battle.auto_spoken.clear();
}

fn resolve_super_submit(
    battle: &mut ActiveBattle,
    typed: &str,
    book: &mut SessionWrongBook,
    sfx: &mut SfxQueue,
    speech: &mut Speech,
) -> Option<BattleEvent> {
    let Some(owner) = battle.super_owner else {
        battle.clear_super();
        return None;
    };
    let Some(word) = battle.super_word.clone() else {
        battle.clear_super();
        return None;
    };
    let ok = crate::core::normalize_input(typed) == word.en;
    battle.typed.clear();
    Some(apply_super_result(
        battle, owner, &word, ok, book, sfx, speech,
    ))
}

/// Shared super resolution for player input and AI cast.
fn apply_super_result(
    battle: &mut ActiveBattle,
    owner: Side,
    word: &crate::core::WordEntry,
    ok: bool,
    book: &mut SessionWrongBook,
    sfx: &mut SfxQueue,
    speech: &mut Speech,
) -> BattleEvent {
    let target = owner.opponent();
    let fighter = battle_fighter(battle, owner);
    let who = fighter.short;

    let (damage, target_hp, finished) = if ok {
        let super_dmg = fighter.super_dmg;
        let new_hp = (battle.state.hp(target) - super_dmg).max(0);
        match target {
            Side::P1 => battle.state.p1_hp = new_hp,
            Side::P2 => battle.state.p2_hp = new_hp,
        }
        if owner == battle.local_side {
            battle.stats_correct = battle.stats_correct.saturating_add(1);
            battle.combo = battle.combo.saturating_add(1);
            battle.max_combo = battle.max_combo.max(battle.combo);
            book.purge(&word.en);
        }
        battle.set_energy(owner, 0.0);
        battle.clear_super();
        battle.super_flash = 1.6;
        battle.screen_flash = 0.7;
        battle.hit_flash = 0.85;
        battle.last_attacker = Some(owner);
        battle.set_pose(owner, FighterPose::Super, 1.4);
        battle.set_pose(target, FighterPose::Hurt, 1.0);
        battle.feedback = format!(
            "{who}【{}】！！{} -{super_dmg} HP！",
            fighter.super_name, fighter.super_desc
        );
        battle.feedback_tone = FeedbackTone::Correct;
        battle.feedback_timer = 2.8;
        apply_hitstop(battle, 0.36);
        queue_hit_fx(battle, HitFxKind::Super, target, Some(owner));
        battle.pending_super_fx = Some(SuperFxRequest {
            kind: fighter.super_kind,
            owner,
        });
        speech.shout(fighter.voice_super);
        sfx.play(SfxKind::Ko);
        sfx.play(SfxKind::HitHeavy);
        sfx.play(SfxKind::HitCrit);
        sfx.play(SfxKind::Combo);
        sfx.play(SfxKind::Correct);
        if new_hp == 0 {
            battle.state.phase = crate::core::battle::BattlePhase::Finished { winner: owner };
            battle.state.current = None;
            battle.set_pose(owner, FighterPose::Win, 3.0);
            battle.set_pose(target, FighterPose::Lose, 3.0);
            battle.feedback = format!("【{}】KO！！{} 获胜！", fighter.super_name, who);
            speech.shout(fighter.voice_win);
        }
        battle.sync_speak_word();
        (super_dmg, new_hp, new_hp == 0)
    } else {
        battle.set_energy(owner, 40.0);
        battle.clear_super();
        if owner == battle.local_side {
            book.record(&word.en, &word.zh);
            battle.stats_wrong = battle.stats_wrong.saturating_add(1);
            battle.combo = 0;
        }
        battle.feedback = format!("{who} 咏唱失败！正确答案：{}（{}）", word.en, word.zh);
        battle.feedback_tone = FeedbackTone::Wrong;
        battle.feedback_timer = 2.8;
        battle.set_pose(owner, FighterPose::Hurt, 0.4);
        sfx.play(SfxKind::Wrong);
        if owner == battle.local_side {
            speech.say_again(&word.en);
        }
        battle.sync_speak_word();
        battle.auto_spoken.clear();
        (0, battle.state.hp(target), false)
    };

    BattleEvent::Super {
        attacker: owner,
        correct: ok,
        damage,
        target_hp,
        en: word.en.clone(),
        zh: word.zh.clone(),
        finished,
    }
}

fn try_arm_super_after_hit(
    battle: &mut ActiveBattle,
    attacker: Side,
    book: &SessionWrongBook,
    speech: &mut Speech,
) {
    if battle.super_mode {
        return;
    }
    if battle.energy_full(attacker) {
        if battle.is_finished() {
            return;
        }
        battle.arm_super(attacker, &book.0);
        let f = battle_fighter(battle, attacker);
        battle.feedback = format!(
            "{} 能量满！超必杀【{}】— {} 拼长词咏唱！",
            f.short, f.super_name, f.super_desc
        );
        speech.shout(&format!("{}，准备！", f.super_name));
    }
}

/// When the super meter fills on a hit that would end the fight, leave the foe at 1 HP
/// and cancel Finished so the kid always gets a 超必杀 climax.
fn ensure_super_window(battle: &mut ActiveBattle, attacker: Side, struck: Side) {
    let hp = match struck {
        Side::P1 => battle.state.p1_hp,
        Side::P2 => battle.state.p2_hp,
    };
    if hp > 0 && !battle.is_finished() {
        return;
    }
    match struck {
        Side::P1 => battle.state.p1_hp = 1,
        Side::P2 => battle.state.p2_hp = 1,
    }
    battle.state.phase = crate::core::battle::BattlePhase::AwaitingInput;
    battle.state.turn = attacker;
    battle.finish_delay = None;
    battle.result_queued = false;
    // Super provides its own word; clear deck prompt so UI shows super challenge.
    // Keep whatever current is — arm_super overwrites speak_en / prompt path.
}

fn handle_events(
    battle: &mut ActiveBattle,
    events: &[BattleEvent],
    book: &mut SessionWrongBook,
    sfx: &mut SfxQueue,
    speech: &mut Speech,
) {
    for e in events {
        match e {
            BattleEvent::Correct {
                attacker, damage, ..
            } => {
                battle.combo = battle.combo.saturating_add(1);
                battle.max_combo = battle.max_combo.max(battle.combo);
                if *attacker == battle.local_side {
                    battle.stats_correct = battle.stats_correct.saturating_add(1);
                }
                let zone = HitZone::from_combo(battle.combo);
                battle.last_hit_zone = Some(zone);
                let style = attack_style(battle.combo);
                let fighter = battle_fighter(battle, *attacker);
                let move_name = match zone {
                    HitZone::High | HitZone::WeakPoint => fighter.move_heavy,
                    _ => fighter.move_light,
                };
                let zone_bit = format!(" [{}]", zone.label());
                let combo_bit = if battle.combo >= 2 {
                    format!("  连击×{}！{}{}", battle.combo, style.tag, zone_bit)
                } else {
                    format!("  {}{}", style.tag, zone_bit)
                };
                let praise = if *attacker == battle.local_side {
                    random_praise()
                } else if battle.net_role == NetRole::Offline {
                    "电脑打中了！"
                } else {
                    "对手打中了！"
                };

                // Guard: reduce damage taken by local player.
                let mut final_dmg = *damage;
                if *attacker != battle.local_side && battle.guard_ready {
                    let mitigated = ((*damage as f32) * 0.25).round().max(1.0) as i32;
                    let refund = (*damage - mitigated).max(0);
                    // HP was already reduced by full damage in core — refund the blocked portion.
                    match battle.local_side {
                        Side::P1 => {
                            battle.state.p1_hp =
                                (battle.state.p1_hp + refund).min(battle.state.max_hp);
                        }
                        Side::P2 => {
                            battle.state.p2_hp =
                                (battle.state.p2_hp + refund).min(battle.state.max_hp);
                        }
                    }
                    final_dmg = mitigated;
                    battle.guard_ready = false;
                    battle.set_pose(battle.local_side, FighterPose::Guard, 0.45);
                    battle.feedback =
                        format!("格挡！只受到 {final_dmg} 点伤害（原本 {damage}）{combo_bit}");
                } else {
                    battle.feedback = format!(
                        "{praise} {who}【{move}】{zone} -{final_dmg} HP{combo_bit}",
                        who = fighter.short,
                        move = move_name,
                        zone = zone.label()
                    );
                    // Do NOT speech.shout on normal hits — Chinese cries were
                    // interrupting English word TTS. Super only keeps shouts.
                }

                battle.feedback_timer = 1.6;
                battle.feedback_tone = FeedbackTone::Correct;
                battle.hit_flash = style.hit_flash;
                battle.screen_flash = style.screen_flash;
                battle.last_attacker = Some(*attacker);
                battle.typed.clear();
                battle.clear_block_window();
                battle.set_pose(*attacker, FighterPose::Attack, style.pose_secs);
                let struck = attacker.opponent();
                if battle.feedback.contains("格挡") {
                    battle.set_pose(struck, FighterPose::Guard, 0.45);
                    apply_hitstop(battle, 0.1);
                    queue_hit_fx(battle, HitFxKind::Guard, struck, None);
                    sfx.play(SfxKind::HitBlock);
                } else {
                    battle.set_pose(struck, FighterPose::Hurt, style.hurt_secs);
                    let (stop, fx_kind) = match zone {
                        HitZone::Low => (0.12, HitFxKind::Light),
                        HitZone::Mid => (0.16, HitFxKind::Light),
                        HitZone::High => (0.2, HitFxKind::Heavy),
                        HitZone::WeakPoint => (0.26, HitFxKind::Heavy),
                    };
                    apply_hitstop(battle, stop);
                    queue_hit_fx(battle, fx_kind, struck, Some(*attacker));
                }
                sfx.play(SfxKind::Correct);
                match zone {
                    HitZone::Low => sfx.play(SfxKind::HitLight),
                    HitZone::Mid => sfx.play(SfxKind::HitPunch),
                    HitZone::High => {
                        sfx.play(SfxKind::Hit);
                        sfx.play(SfxKind::HitHeavy);
                    }
                    HitZone::WeakPoint => {
                        sfx.play(SfxKind::HitPunch);
                        sfx.play(SfxKind::HitCrit);
                    }
                }
                if battle.combo >= 2 {
                    sfx.play(SfxKind::Combo);
                }

                // Dynamic energy: base × zone — meter max is 50, so ~2 solid hits fill it.
                let base = if *attacker == battle.local_side {
                    20.0 + (battle.combo.saturating_sub(1) as f32) * 8.0
                } else {
                    18.0
                };
                let gain = base * zone.energy_mult();
                // Successful attack builds attacker energy; blocked hit still gives a little.
                battle.add_energy(*attacker, gain);
                if battle.feedback.contains("格挡") {
                    battle.add_energy(battle.local_side, 10.0);
                }

                // If this hit filled the meter, guarantee a super moment even on "KO" damage.
                if battle.energy_full(*attacker) {
                    ensure_super_window(battle, *attacker, struck);
                    // try_arm_super will rewrite feedback with skill name; keep combo note.
                    let f = battle_fighter(battle, *attacker);
                    battle.feedback =
                        format!("{} 能量满！即将【{}】！{combo_bit}", f.short, f.super_name);
                } else if *attacker != battle.local_side && !battle.feedback.contains("格挡") {
                    let f = battle_fighter(battle, *attacker);
                    battle.feedback = format!(
                        "{}【{}】-{final_dmg}！轮到你！",
                        f.short,
                        match zone {
                            HitZone::High | HitZone::WeakPoint => f.move_heavy,
                            _ => f.move_light,
                        }
                    );
                }
                if let Some(ai) = battle.ai.as_mut() {
                    ai.reset_timer();
                }
            }
            BattleEvent::Wrong { failed, en, zh } => {
                battle.combo = 0;
                battle.last_hit_zone = None;
                battle.clear_block_window();
                if *failed == battle.local_side {
                    battle.stats_wrong = battle.stats_wrong.saturating_add(1);
                    book.record(en, zh);
                    let e = battle.energy_of(Side::P1);
                    battle.set_energy(Side::P1, (e - 8.0).max(0.0));
                    // Opponent gains a bit of energy off your whiff (破绽).
                    battle.add_energy(failed.opponent(), 10.0);
                    // Always show the answer so kids learn the word, not just "wrong".
                    battle.feedback = format!("正确答案：{en}（{zh}）  ·  {}", random_encourage());
                    // Speak the correct English so they hear it after a miss.
                    speech.say_again(en);
                } else {
                    let e = battle.energy_of(Side::P2);
                    battle.set_energy(Side::P2, (e - 5.0).max(0.0));
                    battle.add_energy(Side::P1, 6.0);
                    let who = if battle.net_role == NetRole::Offline {
                        "电脑"
                    } else {
                        "对手"
                    };
                    battle.feedback = format!("{who}打空了！刚才的词是 {en}（{zh}）· 快反击！");
                }
                // Longer so the spelling can be read.
                battle.feedback_timer = 2.8;
                battle.feedback_tone = FeedbackTone::Wrong;
                battle.typed.clear();
                battle.set_pose(*failed, FighterPose::Hurt, 0.4);
                sfx.play(SfxKind::Wrong);
                if let Some(ai) = battle.ai.as_mut() {
                    ai.reset_timer();
                }
            }
            BattleEvent::NewPrompt { .. } => {
                battle.typed.clear();
                battle.sync_speak_word();
                if battle.can_type() {
                    battle.reset_input_timer();
                }
            }
            BattleEvent::Finished { winner } => {
                // If this same hit filled the super meter, ensure_super_window already
                // cancelled the KO so the kid can cast 超必杀 — skip win poses.
                if !matches!(
                    battle.state.phase,
                    crate::core::battle::BattlePhase::Finished { .. }
                ) {
                    continue;
                }
                battle.feedback = format!("{} 获胜！", winner.label());
                battle.feedback_timer = 3.0;
                battle.feedback_tone = FeedbackTone::Correct;
                battle.set_pose(*winner, FighterPose::Win, 3.0);
                battle.set_pose(winner.opponent(), FighterPose::Lose, 3.0);
                battle.screen_flash = 0.4;
                sfx.play(SfxKind::Ko);
                sfx.play(SfxKind::HitHeavy);
            }
            BattleEvent::Super { .. } => {
                // Super events are emitted after local resolution and consumed
                // only by the remote guest; the host presentation is already set.
            }
        }
    }
}

fn poll_battle_net(
    mut commands: Commands,
    mut battle: ResMut<ActiveBattle>,
    mut net: Option<ResMut<NetSession>>,
    mut book: ResMut<SessionWrongBook>,
    mut sfx: ResMut<SfxQueue>,
    mut speech: ResMut<Speech>,
    mut next: ResMut<NextState<AppState>>,
) {
    let Some(ref mut session) = net else {
        return;
    };

    while let Some(ev) = session.handle.try_recv() {
        match ev {
            NetEvent::GuestSubmit(text) => {
                if battle.net_role == NetRole::Host && battle.state.turn == Side::P2 {
                    let events = if battle.super_mode && battle.super_owner == Some(Side::P2) {
                        resolve_super_submit(&mut battle, &text, &mut book, &mut sfx, &mut speech)
                            .into_iter()
                            .collect::<Vec<_>>()
                    } else {
                        let mut events = battle.state.submit(&text);
                        handle_events(&mut battle, &events, &mut book, &mut sfx, &mut speech);
                        if events.iter().any(
                            |e| matches!(e, BattleEvent::Correct { attacker, .. } if *attacker == Side::P2),
                        ) {
                            try_arm_super_after_hit(
                                &mut battle,
                                Side::P2,
                                &book,
                                &mut speech,
                            );
                        }
                        if !battle.state.is_finished() {
                            events.retain(|event| !matches!(event, BattleEvent::Finished { .. }));
                        }
                        events
                    };
                    send_host_snapshot(&battle, Some(session), &events);
                }
            }
            NetEvent::Snapshot(snap) => {
                if battle.net_role == NetRole::Guest {
                    let snap = *snap;
                    let local_super_started = !battle.super_mode
                        && snap.super_mode
                        && snap.super_owner == Some(battle.local_side);
                    let new_local_prompt = snap.events.iter().any(
                        |event| matches!(event, BattleEvent::NewPrompt { side, .. } if *side == battle.local_side),
                    );
                    apply_guest_events(&mut battle, &snap.events, &mut book, &mut sfx, &mut speech);
                    battle.p1_fighter = snap.p1_fighter;
                    battle.p2_fighter = snap.p2_fighter;
                    battle.p1_energy = snap.p1_energy;
                    battle.p2_energy = snap.p2_energy;
                    battle.energy_max = snap.energy_max.max(1.0);
                    battle.super_mode = snap.super_mode;
                    battle.super_owner = snap.super_owner;
                    battle.super_word = snap.super_word.clone();
                    battle.input_limit = snap.input_limit.max(3.0);
                    if !snap.super_mode {
                        battle.base_input_limit = battle.input_limit;
                    }
                    if local_super_started || new_local_prompt {
                        battle.input_timer = battle.input_limit;
                        battle.auto_spoken.clear();
                        battle.turn_pulse = 1.2;
                    }
                    battle.feedback = snap.feedback.clone();
                    battle.feedback_timer = 1.4;
                    battle.typed.clear();
                    battle.speak_en = snap.speak_en.clone();
                    battle.guest_view = Some(snap);
                }
            }
            NetEvent::Disconnected => {
                battle.feedback = "对手已断开连接".into();
                battle.feedback_timer = 3.0;
                battle.feedback_tone = FeedbackTone::Wrong;
                session.status = "连接已断开，可返回或重新连接".into();
                session.peer_name.clear();
                commands.remove_resource::<ActiveBattle>();
                if session.handle.role == NetRole::Guest {
                    commands.remove_resource::<NetSession>();
                    next.set(AppState::MainMenu);
                } else {
                    next.set(AppState::Lobby);
                }
                return;
            }
            NetEvent::Error(e) => {
                battle.feedback = e;
                battle.feedback_timer = 2.0;
                battle.feedback_tone = FeedbackTone::Wrong;
            }
            _ => {}
        }
    }
}

fn apply_guest_events(
    battle: &mut ActiveBattle,
    events: &[BattleEvent],
    book: &mut SessionWrongBook,
    sfx: &mut SfxQueue,
    speech: &mut Speech,
) {
    for event in events {
        match event {
            BattleEvent::Correct { attacker, .. } => {
                battle.combo = battle.combo.saturating_add(1);
                battle.max_combo = battle.max_combo.max(battle.combo);
                if *attacker == battle.local_side {
                    battle.stats_correct = battle.stats_correct.saturating_add(1);
                }
                battle.last_attacker = Some(*attacker);
                battle.set_pose(*attacker, FighterPose::Attack, 0.45);
                battle.set_pose(attacker.opponent(), FighterPose::Hurt, 0.40);
                battle.hit_flash = 0.40;
                battle.feedback_tone = FeedbackTone::Correct;
                sfx.play(SfxKind::Correct);
                sfx.play(SfxKind::Hit);
            }
            BattleEvent::Wrong { failed, en, zh } => {
                battle.combo = 0;
                if *failed == battle.local_side {
                    battle.stats_wrong = battle.stats_wrong.saturating_add(1);
                    book.record(en, zh);
                    speech.say_again(en);
                }
                battle.set_pose(*failed, FighterPose::Hurt, 0.4);
                battle.feedback_tone = FeedbackTone::Wrong;
                sfx.play(SfxKind::Wrong);
            }
            BattleEvent::Finished { winner } => {
                battle.set_pose(*winner, FighterPose::Win, 3.0);
                battle.set_pose(winner.opponent(), FighterPose::Lose, 3.0);
                battle.feedback_tone = FeedbackTone::Correct;
                sfx.play(SfxKind::Ko);
            }
            BattleEvent::Super {
                attacker,
                correct,
                en,
                zh,
                finished,
                ..
            } => {
                battle.combo = if *correct {
                    battle.combo.saturating_add(1)
                } else {
                    0
                };
                battle.max_combo = battle.max_combo.max(battle.combo);
                if *attacker == battle.local_side {
                    if *correct {
                        battle.stats_correct = battle.stats_correct.saturating_add(1);
                        book.purge(en);
                    } else {
                        battle.stats_wrong = battle.stats_wrong.saturating_add(1);
                        book.record(en, zh);
                        speech.say_again(en);
                    }
                }
                battle.last_attacker = (*correct).then_some(*attacker);
                battle.set_pose(
                    *attacker,
                    if *correct {
                        FighterPose::Super
                    } else {
                        FighterPose::Hurt
                    },
                    1.4,
                );
                if *correct {
                    battle.set_pose(attacker.opponent(), FighterPose::Hurt, 1.0);
                    battle.super_flash = 1.6;
                    battle.screen_flash = 0.7;
                    sfx.play(SfxKind::HitHeavy);
                    if *finished {
                        sfx.play(SfxKind::Ko);
                    }
                } else {
                    sfx.play(SfxKind::Wrong);
                }
                battle.feedback_tone = if *correct {
                    FeedbackTone::Correct
                } else {
                    FeedbackTone::Wrong
                };
            }
            BattleEvent::NewPrompt { .. } => {}
        }
    }
}

fn battle_ai_tick(
    time: Res<Time>,
    mut battle: ResMut<ActiveBattle>,
    mut book: ResMut<SessionWrongBook>,
    mut sfx: ResMut<SfxQueue>,
    mut speech: ResMut<Speech>,
) {
    if battle.net_role != NetRole::Offline || battle.is_finished() || battle.hitstop > 0.0 {
        return;
    }

    // AI super cast: auto-resolve after a short chant.
    if battle.super_mode && battle.super_owner == Some(Side::P2) {
        battle.feedback_timer = (battle.feedback_timer - time.delta_secs()).max(0.0);
        // Reuse feedback_timer as cast delay if still high; else cast.
        // Arm sets feedback_timer=4.0 — cast when it drops below 2.2s.
        if battle.feedback_timer > 2.2 {
            return;
        }
        let word = battle.super_word.clone();
        let acc = battle.ai.as_ref().map(|a| a.accuracy).unwrap_or(0.6);
        let mut rng = rand::thread_rng();
        let ok = rng.gen_range(0.0f32..1.0) < (acc + 0.15).min(0.92);
        if let Some(w) = word {
            if ok {
                speech.say(&w.en);
            }
            apply_super_result(
                &mut battle,
                Side::P2,
                &w,
                ok,
                &mut book,
                &mut sfx,
                &mut speech,
            );
        } else {
            battle.clear_super();
        }
        return;
    }

    if battle.super_mode {
        // Player is casting — AI waits.
        return;
    }

    let dt_ms = (time.delta_secs() * 1000.0) as u64;
    let mut ai = battle.ai.take();
    if let Some(ref mut controller) = ai {
        let events = controller.tick(&mut battle.state, dt_ms);
        if !events.is_empty() {
            handle_events(&mut battle, &events, &mut book, &mut sfx, &mut speech);
            if events.iter().any(
                |e| matches!(e, BattleEvent::Correct { attacker, .. } if *attacker == Side::P2),
            ) {
                try_arm_super_after_hit(&mut battle, Side::P2, &book, &mut speech);
                if battle.super_mode {
                    battle.sync_speak_word();
                    speech.say(&battle.speak_en);
                }
            }
        }
    }
    battle.ai = ai;
}

fn battle_input_countdown(
    time: Res<Time>,
    mut battle: ResMut<ActiveBattle>,
    mut book: ResMut<SessionWrongBook>,
    mut sfx: ResMut<SfxQueue>,
    mut speech: ResMut<Speech>,
    net: Option<Res<NetSession>>,
    mut timer_text: Query<&mut Text, (With<InputTimerText>, Without<TurnBanner>)>,
    mut timer_fill: Query<(&mut Node, &mut BackgroundColor), With<InputTimerFill>>,
) {
    // Freeze countdown during arcade hitstop.
    if battle.hitstop > 0.0 {
        return;
    }
    // Keep UI updated even when not ticking (opponent turn).
    let show = battle.can_type() && !battle.is_finished() && battle.finish_delay.is_none();
    let limit = battle.input_limit.max(0.001);
    let secs = battle.input_timer.max(0.0);
    let pct = (secs / limit * 100.0).clamp(0.0, 100.0);
    let urgent = secs <= 3.0;

    if let Ok(mut t) = timer_text.single_mut() {
        if battle.is_finished() {
            **t = String::new();
        } else if show {
            **t = if urgent {
                format!("抓紧！还剩 {:.0} 秒！！", secs.ceil().max(0.0))
            } else {
                format!("输入倒计时  {:.0} 秒", secs.ceil().max(0.0))
            };
        } else {
            **t = "等待中…".into();
        }
    }
    if let Ok((mut node, mut bg)) = timer_fill.single_mut() {
        node.width = Val::Percent(if show { pct } else { 0.0 });
        *bg = BackgroundColor(if !show {
            Color::srgb(0.3, 0.3, 0.35)
        } else if secs <= 3.0 {
            Color::srgb(1.0, 0.2, 0.15)
        } else if secs <= 6.0 {
            Color::srgb(1.0, 0.65, 0.15)
        } else {
            Color::srgb(0.35, 0.9, 0.4)
        });
    }

    if !show {
        return;
    }

    battle.input_timer = (battle.input_timer - time.delta_secs()).max(0.0);
    if battle.input_timer > 0.0 {
        return;
    }

    // Time's up
    battle.input_timer = 0.0;
    sfx.play(SfxKind::Wrong);

    // Block window expired — no guard.
    if battle.in_block_window() {
        battle.clear_block_window();
        battle.guard_ready = false;
        battle.feedback = "格挡超时！对方出招了！".into();
        battle.feedback_tone = FeedbackTone::Wrong;
        battle.feedback_timer = 1.2;
        battle.typed.clear();
        battle.sync_speak_word();
        return;
    }

    if battle.super_mode {
        let owner = battle.super_owner.unwrap_or(battle.local_side);
        if let Some(word) = battle.super_word.clone() {
            let event = apply_super_result(
                &mut battle,
                owner,
                &word,
                false,
                &mut book,
                &mut sfx,
                &mut speech,
            );
            battle.reset_input_timer();
            send_host_snapshot(&battle, net.as_deref(), std::slice::from_ref(&event));
        } else {
            battle.clear_super();
            battle.reset_input_timer();
        }
        return;
    }

    match battle.net_role {
        NetRole::Guest => {
            // Still notify host with empty/timeout token if possible.
            if let Some(session) = net.as_ref() {
                session
                    .handle
                    .send(NetCommand::SubmitWord("__timeout__".into()));
            }
            battle.feedback = "时间到！本回合超时…".into();
            battle.feedback_timer = 1.5;
            battle.feedback_tone = FeedbackTone::Wrong;
            battle.typed.clear();
            battle.reset_input_timer();
        }
        NetRole::Host | NetRole::Offline => {
            let events = battle.state.submit("__timeout__");
            handle_events(&mut battle, &events, &mut book, &mut sfx, &mut speech);
            battle.feedback = "时间到！来不及了，换手！".into();
            battle.feedback_tone = FeedbackTone::Wrong;
            battle.feedback_timer = 1.6;
            battle.reset_input_timer();
            send_host_snapshot(&battle, net.as_deref(), &events);
        }
    }
}

fn battle_feedback_timers(time: Res<Time>, mut battle: ResMut<ActiveBattle>) {
    let dt = time.delta_secs();
    if battle.feedback_timer > 0.0 {
        battle.feedback_timer = (battle.feedback_timer - dt).max(0.0);
        if battle.feedback_timer <= 0.0 {
            battle.feedback_tone = FeedbackTone::Neutral;
        }
    }
    if battle.hit_flash > 0.0 {
        battle.hit_flash = (battle.hit_flash - dt).max(0.0);
    }
    if battle.super_flash > 0.0 {
        battle.super_flash = (battle.super_flash - dt).max(0.0);
    }
    if battle.screen_flash > 0.0 {
        battle.screen_flash = (battle.screen_flash - dt).max(0.0);
    }
    if battle.p1_pose_timer > 0.0 {
        battle.p1_pose_timer = (battle.p1_pose_timer - dt).max(0.0);
        if battle.p1_pose_timer <= 0.0
            && !matches!(
                battle.p1_pose,
                FighterPose::Win | FighterPose::Lose | FighterPose::Super
            )
        {
            battle.p1_pose = FighterPose::Idle;
        }
        if battle.p1_pose_timer <= 0.0
            && matches!(battle.p1_pose, FighterPose::Super | FighterPose::Guard)
        {
            battle.p1_pose = FighterPose::Idle;
        }
    }
    if battle.p2_pose_timer > 0.0 {
        battle.p2_pose_timer = (battle.p2_pose_timer - dt).max(0.0);
        if battle.p2_pose_timer <= 0.0
            && !matches!(
                battle.p2_pose,
                FighterPose::Win | FighterPose::Lose | FighterPose::Super
            )
        {
            battle.p2_pose = FighterPose::Idle;
        }
        if battle.p2_pose_timer <= 0.0
            && matches!(battle.p2_pose, FighterPose::Super | FighterPose::Guard)
        {
            battle.p2_pose = FighterPose::Idle;
        }
    }
    if battle.turn_pulse > 0.0 {
        battle.turn_pulse = (battle.turn_pulse - dt).max(0.0);
    }
}

fn battle_turn_pulse(mut battle: ResMut<ActiveBattle>, mut speech: ResMut<Speech>) {
    if battle.is_finished() {
        return;
    }
    let turn = battle.current_turn();
    if battle.last_turn != Some(turn) {
        let prev = battle.last_turn;
        battle.last_turn = Some(turn);
        if turn == battle.local_side || battle.super_mode {
            battle.turn_pulse = 1.2;
            // Soft cue only — do NOT play loud YourTurn under the word TTS.
            // battle_auto_speak will pronounce the English word next frames.
            battle.clear_block_window();
            battle.reset_input_timer();
        } else if battle.net_role == NetRole::Offline
            && prev == Some(battle.local_side)
            && turn != battle.local_side
        {
            // Opponent's turn — open a block window during their wind-up.
            let windup = battle
                .ai
                .as_ref()
                .map(|a| (a.delay_ms as f32 / 1000.0) * 0.85)
                .unwrap_or(2.8);
            battle.open_block_window(windup);
            // Word first (with SFX duck); no competing turn bong.
            speech.say(&battle.speak_en);
        }
    }
}

fn animate_hp_bars(
    time: Res<Time>,
    battle: Res<ActiveBattle>,
    mut bars: Query<(&mut HpFillAnim, &mut Node, &mut BackgroundColor)>,
) {
    let (p1_hp, p2_hp, max_hp) = if let Some(ref v) = battle.guest_view {
        (v.p1_hp, v.p2_hp, v.max_hp)
    } else {
        (battle.state.p1_hp, battle.state.p2_hp, battle.state.max_hp)
    };
    let max = max_hp.max(1) as f32;
    let speed = 180.0;
    let dt = time.delta_secs();

    for (mut anim, mut node, mut bg) in &mut bars {
        let target = match anim.side {
            Side::P1 => (p1_hp as f32 / max * 100.0).clamp(0.0, 100.0),
            Side::P2 => (p2_hp as f32 / max * 100.0).clamp(0.0, 100.0),
        };
        let diff = target - anim.display_pct;
        if diff.abs() < 0.15 {
            anim.display_pct = target;
        } else {
            anim.display_pct += diff.signum() * (speed * dt).min(diff.abs());
        }
        node.width = Val::Percent(anim.display_pct);

        if diff < -0.5 {
            *bg = BackgroundColor(Color::srgb(0.95, 0.55, 0.25));
        } else if anim.display_pct < 30.0 {
            *bg = BackgroundColor(Color::srgb(0.90, 0.30, 0.25));
        } else if anim.display_pct < 55.0 {
            *bg = BackgroundColor(Color::srgb(0.90, 0.80, 0.25));
        } else {
            *bg = BackgroundColor(HP_GREEN);
        }
    }
}

fn sync_battle_ui(
    time: Res<Time>,
    battle: Res<ActiveBattle>,
    mut p1_hp_text: Query<
        &mut Text,
        (
            With<P1HpText>,
            Without<P2HpText>,
            Without<PromptZhText>,
            Without<BlanksText>,
            Without<TypedText>,
            Without<FeedbackText>,
            Without<ComboText>,
            Without<WordsLeftText>,
            Without<TurnText>,
            Without<TurnBanner>,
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
            Without<ComboText>,
            Without<WordsLeftText>,
            Without<TurnText>,
            Without<TurnBanner>,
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
            Without<ComboText>,
            Without<WordsLeftText>,
            Without<TurnText>,
            Without<TurnBanner>,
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
            Without<ComboText>,
            Without<WordsLeftText>,
            Without<TurnText>,
            Without<TurnBanner>,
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
            Without<ComboText>,
            Without<WordsLeftText>,
            Without<TurnText>,
            Without<TurnBanner>,
        ),
    >,
    mut feedback: Query<
        (&mut Text, &mut TextColor),
        (
            With<FeedbackText>,
            Without<P1HpText>,
            Without<P2HpText>,
            Without<PromptZhText>,
            Without<BlanksText>,
            Without<TypedText>,
            Without<ComboText>,
            Without<WordsLeftText>,
            Without<TurnText>,
            Without<TurnBanner>,
        ),
    >,
    mut combo_q: Query<
        &mut Text,
        (
            With<ComboText>,
            Without<P1HpText>,
            Without<P2HpText>,
            Without<PromptZhText>,
            Without<BlanksText>,
            Without<TypedText>,
            Without<FeedbackText>,
            Without<WordsLeftText>,
            Without<TurnText>,
            Without<TurnBanner>,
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
            Without<ComboText>,
            Without<TurnText>,
            Without<TurnBanner>,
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
            Without<ComboText>,
            Without<WordsLeftText>,
            Without<TurnBanner>,
        ),
    >,
    mut banner: Query<
        (&mut Text, &mut TextColor),
        (
            With<TurnBanner>,
            Without<P1HpText>,
            Without<P2HpText>,
            Without<PromptZhText>,
            Without<BlanksText>,
            Without<TypedText>,
            Without<FeedbackText>,
            Without<ComboText>,
            Without<WordsLeftText>,
            Without<TurnText>,
        ),
    >,
    mut input_panel: Query<(&mut BorderColor, &mut BackgroundColor), With<InputPanel>>,
) {
    let (p1_name, p2_name, p1_hp, p2_hp, max_hp, words, turn_s, prompt, blank) =
        view_fields(&battle);
    let _ = (p1_name, p2_name);

    if let Ok(mut t) = p1_hp_text.single_mut() {
        set_text(&mut t, format!("HP {p1_hp}/{max_hp}"));
    }
    if let Ok(mut t) = p2_hp_text.single_mut() {
        set_text(&mut t, format!("HP {p2_hp}/{max_hp}"));
    }
    if let Ok(mut t) = prompt_zh.single_mut() {
        let next = if prompt.is_empty() {
            "—".into()
        } else {
            prompt
        };
        set_text(&mut t, next);
    }
    if let Ok(mut t) = blanks.single_mut() {
        set_text(&mut t, blanks_display(blank, &battle.typed));
    }
    if let Ok(mut t) = typed.single_mut() {
        let next = if !battle.can_type() && !battle.is_finished() {
            if battle.net_role == NetRole::Offline && battle.current_turn() == Side::P2 {
                "电脑思考中…".into()
            } else {
                "对方回合…".into()
            }
        } else if battle.typed.is_empty() {
            " ".into()
        } else {
            battle.typed.clone()
        };
        set_text(&mut t, next);
    }
    if let Ok((mut t, mut color)) = feedback.single_mut() {
        let next = if battle.feedback.is_empty() {
            "输入英文，格子填满即提交".into()
        } else {
            battle.feedback.clone()
        };
        set_text(&mut t, next);
        color.set_if_neq(TextColor(match battle.feedback_tone {
            FeedbackTone::Correct => FEEDBACK_OK,
            FeedbackTone::Wrong => FEEDBACK_BAD,
            FeedbackTone::Info => FEEDBACK_INFO,
            FeedbackTone::Neutral => TEXT_DIM,
        }));
    }
    if let Ok(mut t) = combo_q.single_mut() {
        let next = if battle.combo >= 2 {
            format!("连击 ×{}", battle.combo)
        } else {
            String::new()
        };
        set_text(&mut t, next);
    }
    if let Ok(mut t) = words_left.single_mut() {
        set_text(&mut t, format!("剩余 {words} 词"));
    }
    if let Ok(mut t) = turn.single_mut() {
        set_text(&mut t, turn_s);
    }

    let mine = battle.can_type();
    let pulse = battle.turn_pulse;
    let flash = ((time.elapsed_secs() * 6.0).sin() * 0.5 + 0.5).clamp(0.0, 1.0);

    if let Ok((mut t, mut c)) = banner.single_mut() {
        let (next_text, next_color): (String, TextColor) = if battle.is_finished() {
            ("对战结束".into(), TextColor(ACCENT))
        } else if mine {
            let text = if pulse > 0.0 {
                "【 轮到你了！！输入单词！ 】"
            } else {
                "【 轮到你了 · 拼写出招 】"
            };
            (
                text.into(),
                TextColor(Color::srgb(1.0, 0.85 + 0.15 * flash, 0.2)),
            )
        } else {
            ("…… 对方回合，看仔细 ……".into(), TextColor(TEXT_DIM))
        };
        set_text(&mut t, next_text);
        c.set_if_neq(next_color);
    }

    if let Ok((mut border, mut bg)) = input_panel.single_mut() {
        if battle.super_mode {
            let g = 0.55 + 0.45 * flash;
            *border = BorderColor::all(Color::srgb(1.0, 0.55 * g, 0.1));
            *bg = BackgroundColor(Color::srgba(0.25, 0.12, 0.05, 0.92));
        } else if mine && !battle.is_finished() {
            let glow = 0.55 + 0.45 * flash;
            *border = BorderColor::all(Color::srgb(1.0, 0.8 * glow, 0.15));
            *bg = BackgroundColor(Color::srgba(0.14, 0.16, 0.28, 0.92));
        } else {
            *border = BorderColor::all(TEXT_DIM);
            *bg = BackgroundColor(Color::srgba(0.06, 0.07, 0.12, 0.9));
        }
    }
}

fn sync_energy_and_flash(
    battle: Res<ActiveBattle>,
    mut energy_fill: Query<(&EnergyFill, &mut Node, &mut BackgroundColor)>,
    mut energy_label: Query<(&EnergyLabel, &mut Text), (Without<SuperBanner>, Without<HitCallout>)>,
    mut flash_q: Query<&mut BackgroundColor, (With<ScreenFlash>, Without<EnergyFill>)>,
    mut super_banner: Query<
        &mut Text,
        (With<SuperBanner>, Without<EnergyLabel>, Without<HitCallout>),
    >,
    mut hit_callout: Query<
        (&mut Text, &mut TextColor),
        (With<HitCallout>, Without<SuperBanner>, Without<EnergyLabel>),
    >,
) {
    for (fill, mut node, mut fill_bg) in &mut energy_fill {
        let e = battle.energy_of(fill.side);
        let pct = (e / battle.energy_max.max(1.0) * 100.0).clamp(0.0, 100.0);
        node.width = Val::Percent(pct);
        let casting = battle.super_mode && battle.super_owner == Some(fill.side);
        *fill_bg = BackgroundColor(if casting || pct >= 99.0 {
            Color::srgb(1.0, 0.45, 0.1)
        } else if fill.side == Side::P1 {
            if pct >= 60.0 {
                Color::srgb(1.0, 0.8, 0.2)
            } else {
                Color::srgb(1.0, 0.75, 0.15)
            }
        } else if pct >= 60.0 {
            Color::srgb(1.0, 0.4, 0.35)
        } else {
            Color::srgb(0.95, 0.35, 0.35)
        });
    }
    for (lab, mut t) in &mut energy_label {
        let e = battle.energy_of(lab.side);
        let pct = (e / battle.energy_max.max(1.0) * 100.0).clamp(0.0, 100.0);
        // Prefer live battle names (include selected fighter).
        let name = match lab.side {
            Side::P1 => battle.state.p1_name.as_str(),
            Side::P2 => battle.state.p2_name.as_str(),
        };
        let casting = battle.super_mode && battle.super_owner == Some(lab.side);
        let next = if casting {
            format!("{name} 超必杀  咏唱中！")
        } else if pct >= 99.0 {
            format!("{name} 超必杀  已满！")
        } else {
            format!("{name} 超必杀  {pct:.0}%")
        };
        set_text(&mut t, next);
    }
    // Danger / hit / super screen flash (red when player low HP).
    let danger = {
        let (hp, max) = if let Some(ref v) = battle.guest_view {
            (v.p1_hp, v.max_hp)
        } else {
            (battle.state.p1_hp, battle.state.max_hp)
        };
        max > 0 && (hp as f32 / max as f32) < 0.3 && battle.local_side == Side::P1
    };
    if let Ok(mut bg) = flash_q.single_mut() {
        let a = if battle.super_flash > 0.0 {
            (battle.super_flash * 0.7).clamp(0.0, 0.85)
        } else if battle.screen_flash > 0.0 {
            // Strong white pop so every hit is obvious.
            (battle.screen_flash * 0.85).clamp(0.0, 0.75)
        } else if danger {
            0.08
        } else {
            0.0
        };
        let color = if battle.super_flash > 0.0 {
            Color::srgba(1.0, 0.75, 0.15, a)
        } else if danger && battle.screen_flash <= 0.0 {
            Color::srgba(0.9, 0.1, 0.1, a)
        } else if battle.hitstop > 0.0 {
            Color::srgba(1.0, 0.92, 0.55, a.max(0.25))
        } else {
            Color::srgba(1.0, 1.0, 1.0, a)
        };
        *bg = BackgroundColor(color);
    }
    if let Ok(mut t) = super_banner.single_mut() {
        let next = if battle.super_mode {
            let owner = battle.super_owner.unwrap_or(Side::P1);
            let f = battle_fighter(&battle, owner);
            let who = if owner == battle.local_side {
                "你"
            } else {
                "对手"
            };
            format!("【{skill}】{who} 正在咏唱", skill = f.super_name)
        } else if battle.in_block_window() {
            "格挡！快拼短词防住！".into()
        } else if battle.super_flash > 0.6 {
            if let Some(owner) = battle.last_attacker {
                let f = battle_fighter(&battle, owner);
                format!("【{}】命中！！", f.super_name)
            } else {
                "超必杀命中！！".into()
            }
        } else if danger && !battle.is_finished() {
            "危险！血量不多了".into()
        } else {
            String::new()
        };
        set_text(&mut t, next);
    }
    if let Ok((mut t, mut c)) = hit_callout.single_mut() {
        // Only on true impact freeze (or guard which freezes immediately) — not while dashing.
        if battle.hitstop > 0.0 {
            if battle.feedback.contains("格挡") {
                set_text(&mut t, "格挡！");
                c.set_if_neq(TextColor(Color::srgb(0.4, 0.95, 1.0)));
            } else if battle.super_flash > 0.0 {
                if let Some(owner) = battle.last_attacker {
                    let f = battle_fighter(&battle, owner);
                    set_text(&mut t, format!("{}！", f.super_name));
                } else {
                    set_text(&mut t, "超必杀命中！！");
                }
                c.set_if_neq(TextColor(Color::srgb(1.0, 0.35, 0.9)));
            } else if let Some(z) = battle.last_hit_zone {
                set_text(&mut t, format!("{} 命中！", z.label()));
                c.set_if_neq(TextColor(match z {
                    HitZone::Low => Color::srgb(0.95, 0.95, 0.4),
                    HitZone::Mid => Color::srgb(1.0, 0.75, 0.2),
                    HitZone::High => Color::srgb(1.0, 0.45, 0.15),
                    HitZone::WeakPoint => Color::srgb(1.0, 0.2, 0.35),
                }));
            } else {
                set_text(&mut t, "命中！");
                c.set_if_neq(TextColor(Color::srgb(1.0, 0.9, 0.2)));
            }
        } else {
            set_text(&mut t, String::new());
        }
    }
}

/// Avoid marking Bevy 0.19 text as changed when its contents are identical.
/// Changed text triggers shaping and layout work in the UI text pipeline.
fn set_text(text: &mut Mut<'_, Text>, value: impl Into<String>) {
    text.set_if_neq(Text::new(value));
}

fn check_battle_finished(
    mut commands: Commands,
    mut battle: ResMut<ActiveBattle>,
    session: Res<SessionConfig>,
    mut campaign: ResMut<SessionCampaign>,
    mut stats: ResMut<SessionStats>,
    book: Res<SessionWrongBook>,
    time: Res<Time>,
    mut next: ResMut<NextState<AppState>>,
    mode: Res<crate::app::resources::SelectedMode>,
) {
    if battle.result_queued {
        return;
    }
    let Some(winner) = battle.winner() else {
        return;
    };

    // Start a short victory/defeat beat so the result screen is not instant.
    if battle.finish_delay.is_none() {
        battle.finish_delay = Some(1.6);
        return;
    }

    if let Some(t) = battle.finish_delay.as_mut() {
        *t -= time.delta_secs();
        if *t > 0.0 {
            return;
        }
    }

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

    let is_campaign = battle.net_role == NetRole::Offline
        && matches!(mode.play, crate::app::resources::PlayMode::SingleCampaign);

    let (next_stage, stage_cleared) = if is_campaign && winner == Side::P1 {
        campaign.on_stage_cleared(session.stage_index);
        let cleared = stage_at(session.stage_index, session.age_profile).map(|s| s.title.clone());
        let next_idx = session.stage_index + 1;
        let n = if next_idx < stage_count() {
            Some(next_idx)
        } else {
            None
        };
        (n, cleared)
    } else {
        (None, None)
    };

    stats.record_match(
        winner == battle.local_side,
        battle.stats_correct,
        battle.stats_wrong,
        battle.max_combo,
    );

    commands.insert_resource(MatchOutcome {
        winner_name,
        p1_name,
        p2_name,
        p1_hp,
        p2_hp,
        next_stage,
        stage_cleared,
        correct_count: battle.stats_correct,
        wrong_count: battle.stats_wrong,
        max_combo: battle.max_combo,
        wrong_book_count: book.0.len(),
    });
    battle.result_queued = true;
    next.set(AppState::Result);
}

fn cleanup_battle_ui(mut commands: Commands, q: Query<Entity, With<BattleRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}
