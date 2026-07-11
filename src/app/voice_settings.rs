//! Voice picker — offline system TTS only (no network).

use bevy::prelude::*;

use crate::app::audio::{SfxKind, SfxQueue};
use crate::app::resources::GameFont;
use crate::app::speech::{Speech, VoiceCatalog};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_PANEL, BUTTON, BUTTON_HOVER, BUTTON_OK, TEXT, TEXT_DIM, menu_button_node, root_node,
};

pub struct VoiceSettingsPlugin;

impl Plugin for VoiceSettingsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::VoiceSettings), spawn_voice_ui)
            .add_systems(OnExit(AppState::VoiceSettings), cleanup_voice_ui)
            .add_systems(
                Update,
                (
                    voice_button_colors,
                    handle_voice_actions,
                    refresh_voice_labels,
                )
                    .chain()
                    .run_if(in_state(AppState::VoiceSettings)),
            );
    }
}

#[derive(Component)]
struct VoiceRoot;

#[derive(Component)]
struct VoiceCurrentLabel;

#[derive(Component)]
struct VoiceListLabel;

#[derive(Component, Clone, Copy)]
enum VoiceAction {
    Prev,
    Next,
    Pick(usize),
    Preview,
    Back,
}

fn spawn_voice_ui(mut commands: Commands, font: Res<GameFont>, catalog: Res<VoiceCatalog>) {
    let font_h = font.0.clone();
    let current = catalog.selected_label();
    let count = catalog.count();
    let status = catalog.status_line();
    let list_line = if catalog.is_ready() {
        format!("本机 {count} 种音色 · {status}")
    } else {
        "正在读取本机语音…".into()
    };

    commands
        .spawn((VoiceRoot, root_node()))
        .with_children(|root| {
            root.spawn((
                Text::new("语音音色"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(40.0),
                    ..default()
                },
                TextColor(ACCENT),
            ));
            root.spawn((
                Text::new("纯离线 · 不联网也能读单词（使用 Windows 系统语音）"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));

            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    padding: UiRect::all(Val::Px(20.0)),
                    row_gap: Val::Px(10.0),
                    border: UiRect::all(Val::Px(2.0)),
                    min_width: Val::Px(480.0),
                    ..default()
                },
                BackgroundColor(BG_PANEL),
                BorderColor::all(ACCENT),
            ))
            .with_children(|panel| {
                panel.spawn((
                    VoiceCurrentLabel,
                    Text::new(format!("当前：{current}")),
                    TextFont {
                        font: font_h.clone().into(),
                        font_size: FontSize::Px(22.0),
                        ..default()
                    },
                    TextColor(TEXT),
                ));
                panel.spawn((
                    VoiceListLabel,
                    Text::new(list_line),
                    TextFont {
                        font: font_h.clone().into(),
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(TEXT_DIM),
                ));
                panel.spawn((
                    Text::new(
                        "练单词请选英语声（如 Zira）。\n英文词自动用英语声，中文喊招自动用中文声。\n可在「设置 → 时间和语言 → 语音」安装更多英语语音包。",
                    ),
                    TextFont {
                        font: font_h.clone().into(),
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(TEXT_DIM),
                ));
            });

            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(12.0),
                ..default()
            })
            .with_children(|row| {
                btn(row, &font_h, "上一个", VoiceAction::Prev, false);
                btn(row, &font_h, "试听", VoiceAction::Preview, true);
                btn(row, &font_h, "下一个", VoiceAction::Next, false);
            });

            let voices = catalog.voices();
            if !voices.is_empty() {
                root.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    align_items: AlignItems::Center,
                    max_height: Val::Px(220.0),
                    overflow: Overflow::scroll_y(),
                    ..default()
                })
                .with_children(|list| {
                    for (i, v) in voices.iter().take(16).enumerate() {
                        btn(
                            list,
                            &font_h,
                            &v.label,
                            VoiceAction::Pick(i),
                            false,
                        );
                    }
                });
            }

            btn(root, &font_h, "返回主菜单", VoiceAction::Back, false);
        });
}

fn btn(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    action: VoiceAction,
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
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                TextColor(TEXT),
            ));
        });
}

fn voice_button_colors(
    mut query: Query<
        (&Interaction, &mut BackgroundColor, Option<&VoiceAction>),
        (Changed<Interaction>, With<Button>),
    >,
) {
    for (interaction, mut color, action) in &mut query {
        let base = match action {
            Some(VoiceAction::Preview) => BUTTON_OK,
            _ => BUTTON,
        };
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(base),
        };
    }
}

fn handle_voice_actions(
    mut next: ResMut<NextState<AppState>>,
    mut speech: ResMut<Speech>,
    mut sfx: ResMut<SfxQueue>,
    query: Query<(&Interaction, &VoiceAction), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        sfx.play(SfxKind::Click);
        match *action {
            VoiceAction::Back => next.set(AppState::MainMenu),
            VoiceAction::Prev => speech.set_voice_prev(),
            VoiceAction::Next => speech.set_voice_next(),
            VoiceAction::Pick(i) => speech.set_voice_index(i),
            VoiceAction::Preview => {
                sfx.play(SfxKind::Listen);
                speech.preview_sample();
            }
        }
    }
}

fn refresh_voice_labels(
    catalog: Res<VoiceCatalog>,
    mut current: Query<&mut Text, (With<VoiceCurrentLabel>, Without<VoiceListLabel>)>,
    mut list: Query<&mut Text, (With<VoiceListLabel>, Without<VoiceCurrentLabel>)>,
) {
    if !catalog.is_changed() {
        return;
    }
    if let Ok(mut t) = current.single_mut() {
        **t = format!("当前：{}", catalog.selected_label());
    }
    if let Ok(mut t) = list.single_mut() {
        **t = format!(
            "本机 {} 种音色 · {}",
            catalog.count(),
            catalog.status_line()
        );
    }
}

fn cleanup_voice_ui(mut commands: Commands, q: Query<Entity, With<VoiceRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}
