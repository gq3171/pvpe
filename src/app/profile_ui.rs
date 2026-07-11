//! Edit & save the child's name / nickname / age.

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;

use crate::app::audio::{SfxKind, SfxQueue};
use crate::app::resources::{GameFont, SessionProfile};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_PANEL, BUTTON, BUTTON_HOVER, BUTTON_OK, TEXT, TEXT_DIM, menu_button_node, root_node,
};

pub struct ProfileUiPlugin;

impl Plugin for ProfileUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::ProfileEdit), spawn_profile_ui)
            .add_systems(OnExit(AppState::ProfileEdit), cleanup_profile_ui)
            .add_systems(
                Update,
                (
                    profile_button_colors,
                    profile_text_input,
                    handle_profile_actions,
                    refresh_profile_labels,
                )
                    .chain()
                    .run_if(in_state(AppState::ProfileEdit)),
            );
    }
}

#[derive(Component)]
struct ProfileRoot;

#[derive(Component)]
struct NameLabel;

#[derive(Component)]
struct NickLabel;

#[derive(Component)]
struct AgeLabel;

#[derive(Component)]
struct HintLabel;

/// Which text field receives keyboard input.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
enum ProfileField {
    #[default]
    Name,
    Nickname,
}

#[derive(Component, Clone, Copy)]
enum ProfileAction {
    FocusName,
    FocusNick,
    AgeMinus,
    AgePlus,
    Save,
    Back,
}

fn spawn_profile_ui(mut commands: Commands, font: Res<GameFont>, profile: Res<SessionProfile>) {
    commands.insert_resource(ProfileField::Name);
    let font_h = font.0.clone();
    let p = &profile.0;

    commands
        .spawn((ProfileRoot, root_node()))
        .with_children(|root| {
            root.spawn((
                Text::new("我的资料"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(40.0),
                    ..default()
                },
                TextColor(ACCENT),
            ));
            root.spawn((
                Text::new("写上名字和年龄，游戏会记住你（自动保存在本机）"),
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
                    row_gap: Val::Px(12.0),
                    border: UiRect::all(Val::Px(2.0)),
                    min_width: Val::Px(480.0),
                    ..default()
                },
                BackgroundColor(BG_PANEL),
                BorderColor::all(ACCENT),
            ))
            .with_children(|panel| {
                panel.spawn((
                    NameLabel,
                    Text::new(format!("姓名：{}", field_display(&p.name))),
                    TextFont {
                        font: font_h.clone().into(),
                        font_size: FontSize::Px(22.0),
                        ..default()
                    },
                    TextColor(TEXT),
                ));
                spawn_btn(panel, &font_h, "编辑姓名", ProfileAction::FocusName, false);

                panel.spawn((
                    NickLabel,
                    Text::new(format!("昵称：{}", field_display(&p.nickname))),
                    TextFont {
                        font: font_h.clone().into(),
                        font_size: FontSize::Px(22.0),
                        ..default()
                    },
                    TextColor(TEXT),
                ));
                spawn_btn(panel, &font_h, "编辑昵称", ProfileAction::FocusNick, false);

                panel.spawn((
                    AgeLabel,
                    Text::new(format!("年龄：{} 岁", p.age)),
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
                        // Use ASCII +/- only — GameFont has no U+2212 minus glyph (shows as □).
                        spawn_btn(row, &font_h, "年龄 -", ProfileAction::AgeMinus, false);
                        spawn_btn(row, &font_h, "年龄 +", ProfileAction::AgePlus, false);
                    });

                panel.spawn((
                    HintLabel,
                    Text::new("当前编辑：姓名 · 键盘输入 · Backspace 删除 · Enter 切到昵称"),
                    TextFont {
                        font: font_h.clone().into(),
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(TEXT_DIM),
                ));
            });

            spawn_btn(root, &font_h, "保存", ProfileAction::Save, true);
            spawn_btn(root, &font_h, "返回", ProfileAction::Back, false);
        });
}

fn field_display(s: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        "（还没填，点下面按钮后打字）".into()
    } else {
        t.to_string()
    }
}

fn spawn_btn(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    action: ProfileAction,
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

fn profile_button_colors(
    mut query: Query<
        (&Interaction, &mut BackgroundColor, Option<&ProfileAction>),
        (Changed<Interaction>, With<Button>),
    >,
) {
    for (interaction, mut color, action) in &mut query {
        let base = match action {
            Some(ProfileAction::Save) => BUTTON_OK,
            _ => BUTTON,
        };
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(base),
        };
    }
}

fn handle_profile_actions(
    mut next: ResMut<NextState<AppState>>,
    mut profile: ResMut<SessionProfile>,
    mut field: ResMut<ProfileField>,
    mut sfx: ResMut<SfxQueue>,
    query: Query<(&Interaction, &ProfileAction), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        sfx.play(SfxKind::Click);
        match action {
            ProfileAction::FocusName => {
                *field = ProfileField::Name;
                sfx.play(SfxKind::Select);
            }
            ProfileAction::FocusNick => {
                *field = ProfileField::Nickname;
                sfx.play(SfxKind::Select);
            }
            ProfileAction::AgeMinus => {
                profile.0.age = profile.0.age.saturating_sub(1).max(5);
            }
            ProfileAction::AgePlus => {
                profile.0.age = (profile.0.age + 1).min(16);
            }
            ProfileAction::Save => {
                profile.persist();
                sfx.play(SfxKind::Correct);
                next.set(AppState::MainMenu);
            }
            ProfileAction::Back => {
                // Discard in-memory edits? Reload from disk so cancel is real.
                profile.0 = crate::core::PlayerProfile::load();
                next.set(AppState::MainMenu);
            }
        }
    }
}

fn profile_text_input(
    mut events: MessageReader<KeyboardInput>,
    mut profile: ResMut<SessionProfile>,
    mut field: ResMut<ProfileField>,
    mut sfx: ResMut<SfxQueue>,
) {
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        match &ev.logical_key {
            Key::Backspace => {
                let target = match *field {
                    ProfileField::Name => &mut profile.0.name,
                    ProfileField::Nickname => &mut profile.0.nickname,
                };
                target.pop();
            }
            Key::Enter => {
                *field = match *field {
                    ProfileField::Name => ProfileField::Nickname,
                    ProfileField::Nickname => ProfileField::Name,
                };
                sfx.play(SfxKind::Switch);
            }
            Key::Character(c) => {
                let max = match *field {
                    ProfileField::Name => 12,
                    ProfileField::Nickname => 10,
                };
                let target = match *field {
                    ProfileField::Name => &mut profile.0.name,
                    ProfileField::Nickname => &mut profile.0.nickname,
                };
                for ch in c.chars() {
                    if ch.is_control() {
                        continue;
                    }
                    // Letters, digits, CJK, common separators.
                    let ok = ch.is_alphanumeric()
                        || ch == ' '
                        || ch == '-'
                        || ch == '_'
                        || ch == '·'
                        || !ch.is_ascii();
                    if ok && target.chars().count() < max {
                        target.push(ch);
                    }
                }
            }
            _ => {}
        }
    }
}

fn refresh_profile_labels(
    profile: Res<SessionProfile>,
    field: Res<ProfileField>,
    mut name_q: Query<
        &mut Text,
        (
            With<NameLabel>,
            Without<NickLabel>,
            Without<AgeLabel>,
            Without<HintLabel>,
        ),
    >,
    mut nick_q: Query<
        &mut Text,
        (
            With<NickLabel>,
            Without<NameLabel>,
            Without<AgeLabel>,
            Without<HintLabel>,
        ),
    >,
    mut age_q: Query<
        &mut Text,
        (
            With<AgeLabel>,
            Without<NameLabel>,
            Without<NickLabel>,
            Without<HintLabel>,
        ),
    >,
    mut hint_q: Query<
        &mut Text,
        (
            With<HintLabel>,
            Without<NameLabel>,
            Without<NickLabel>,
            Without<AgeLabel>,
        ),
    >,
) {
    if let Ok(mut t) = name_q.single_mut() {
        let mark = if *field == ProfileField::Name {
            "◀ "
        } else {
            ""
        };
        **t = format!("{mark}姓名：{}", field_display(&profile.0.name));
    }
    if let Ok(mut t) = nick_q.single_mut() {
        let mark = if *field == ProfileField::Nickname {
            "◀ "
        } else {
            ""
        };
        **t = format!("{mark}昵称：{}", field_display(&profile.0.nickname));
    }
    if let Ok(mut t) = age_q.single_mut() {
        **t = format!("年龄：{} 岁", profile.0.age);
    }
    if let Ok(mut t) = hint_q.single_mut() {
        **t = match *field {
            ProfileField::Name => {
                "当前编辑：姓名 · 键盘输入 · Backspace 删除 · 点「编辑昵称」切换".into()
            }
            ProfileField::Nickname => {
                "当前编辑：昵称 · 键盘输入 · Backspace 删除 · 点「保存」写入本机".into()
            }
        };
    }
}

fn cleanup_profile_ui(mut commands: Commands, q: Query<Entity, With<ProfileRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}
