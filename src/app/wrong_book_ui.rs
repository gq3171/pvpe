//! Browse / manage the persisted wrong-word book.

use bevy::prelude::*;

use crate::app::audio::{SfxKind, SfxQueue};
use crate::app::resources::{GameFont, PlayMode, SelectedMode, SessionWrongBook};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_PANEL, BUTTON, BUTTON_HOVER, BUTTON_OK, FEEDBACK_BAD, TEXT, TEXT_DIM,
    menu_button_node, root_node,
};
use crate::core::wrong_book_path;

pub struct WrongBookUiPlugin;

impl Plugin for WrongBookUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::WrongBookView), spawn_wrong_book_ui)
            .add_systems(OnExit(AppState::WrongBookView), cleanup_wrong_book_ui)
            .add_systems(
                Update,
                (wb_button_colors, handle_wb_actions, refresh_wb_summary)
                    .run_if(in_state(AppState::WrongBookView)),
            );
    }
}

#[derive(Component)]
struct WbRoot;

#[derive(Component)]
struct WbSummary;

#[derive(Component)]
struct WbListBody;

#[derive(Component, Clone, Copy)]
enum WbAction {
    Reinforce,
    ClearAll,
    Remove(usize),
    Back,
}

fn spawn_wrong_book_ui(mut commands: Commands, font: Res<GameFont>, book: Res<SessionWrongBook>) {
    let font_h = font.0.clone();
    let path_hint = format!("保存位置：{}", wrong_book_path().display());
    let summary = book.0.summary_line();
    let has = !book.0.is_empty();

    commands
        .spawn((WbRoot, root_node()))
        .with_children(|parent| {
            parent.spawn((
                Text::new("错词本"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(40.0),
                    ..default()
                },
                TextColor(ACCENT),
            ));
            parent.spawn((
                Text::new("对战答错会自动记入 · 关闭游戏后仍保留"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));
            parent.spawn((
                WbSummary,
                Text::new(summary),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                TextColor(if has {
                    Color::srgb(1.0, 0.55, 0.4)
                } else {
                    TEXT_DIM
                }),
            ));
            parent.spawn((
                Text::new(path_hint),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));

            parent
                .spawn((
                    WbListBody,
                    Node {
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(16.0)),
                        row_gap: Val::Px(8.0),
                        align_items: AlignItems::Stretch,
                        border: UiRect::all(Val::Px(2.0)),
                        min_width: Val::Px(520.0),
                        max_width: Val::Px(720.0),
                        max_height: Val::Px(280.0),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                    BackgroundColor(BG_PANEL),
                    BorderColor::all(ACCENT),
                ))
                .with_children(|list| {
                    if book.0.is_empty() {
                        list.spawn((
                            Text::new("还没有错词。去对战打几局，答错的词会出现在这里。"),
                            TextFont {
                                font: font_h.clone().into(),
                                font_size: FontSize::Px(18.0),
                                ..default()
                            },
                            TextColor(TEXT_DIM),
                        ));
                    } else {
                        for (i, e) in book.0.entries.iter().enumerate() {
                            spawn_entry_row(list, &font_h, i, &e.en, &e.zh, e.times, e.clear_left);
                        }
                    }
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
                    if has {
                        action_btn(row, &font_h, "开始强化训练", WbAction::Reinforce, true);
                        action_btn(row, &font_h, "清空全部", WbAction::ClearAll, false);
                    }
                    action_btn(row, &font_h, "返回主菜单", WbAction::Back, false);
                });
        });
}

fn spawn_entry_row(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    index: usize,
    en: &str,
    zh: &str,
    times: u32,
    clear_left: u32,
) {
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(12.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.1, 0.1, 0.16)),
            BorderColor::all(Color::srgb(0.3, 0.3, 0.4)),
        ))
        .with_children(|row| {
            row.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                flex_grow: 1.0,
                ..default()
            })
            .with_children(|col| {
                col.spawn((
                    Text::new(format!("{zh}  →  {en}")),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(20.0),
                        ..default()
                    },
                    TextColor(TEXT),
                ));
                col.spawn((
                    Text::new(format!("错过 {times} 次 · 再对 {clear_left} 次可移出")),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(TEXT_DIM),
                ));
            });

            row.spawn((
                Button,
                Node {
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.45, 0.2, 0.2)),
                BorderColor::all(FEEDBACK_BAD),
                WbAction::Remove(index),
            ))
            .with_children(|b| {
                b.spawn((
                    Text::new("删除"),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(TEXT),
                ));
            });
        });
}

fn action_btn(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    action: WbAction,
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

fn wb_button_colors(
    mut query: Query<
        (&Interaction, &mut BackgroundColor, Option<&WbAction>),
        (Changed<Interaction>, With<Button>),
    >,
) {
    for (interaction, mut color, action) in &mut query {
        let base = match action {
            Some(WbAction::Reinforce) => BUTTON_OK,
            Some(WbAction::Remove(_)) => Color::srgb(0.45, 0.2, 0.2),
            _ => BUTTON,
        };
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(base),
        };
    }
}

fn handle_wb_actions(
    mut next: ResMut<NextState<AppState>>,
    mut mode: ResMut<SelectedMode>,
    mut book: ResMut<SessionWrongBook>,
    mut sfx: ResMut<SfxQueue>,
    mut commands: Commands,
    font: Res<GameFont>,
    list_q: Query<Entity, With<WbListBody>>,
    query: Query<(&Interaction, &WbAction), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        sfx.play(SfxKind::Click);
        match *action {
            WbAction::Back => {
                mode.play = PlayMode::SingleCampaign;
                next.set(AppState::MainMenu);
            }
            WbAction::Reinforce => {
                if book.0.is_empty() {
                    continue;
                }
                mode.play = PlayMode::WrongDrill;
                next.set(AppState::Reinforce);
            }
            WbAction::ClearAll => {
                book.clear_all();
                rebuild_list(&mut commands, &font, &book, &list_q);
            }
            WbAction::Remove(index) => {
                book.remove_at(index);
                rebuild_list(&mut commands, &font, &book, &list_q);
            }
        }
    }
}

fn rebuild_list(
    commands: &mut Commands,
    font: &GameFont,
    book: &SessionWrongBook,
    list_q: &Query<Entity, With<WbListBody>>,
) {
    let Ok(list) = list_q.single() else {
        return;
    };
    let font_h = font.0.clone();
    commands.entity(list).despawn_children();
    commands.entity(list).with_children(|list| {
        if book.0.is_empty() {
            list.spawn((
                Text::new("错词本已清空。"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));
        } else {
            for (i, e) in book.0.entries.iter().enumerate() {
                spawn_entry_row(list, &font_h, i, &e.en, &e.zh, e.times, e.clear_left);
            }
        }
    });
}

fn refresh_wb_summary(book: Res<SessionWrongBook>, mut q: Query<&mut Text, With<WbSummary>>) {
    if !book.is_changed() {
        return;
    }
    if let Ok(mut t) = q.single_mut() {
        **t = book.0.summary_line();
    }
}

fn cleanup_wrong_book_ui(mut commands: Commands, q: Query<Entity, With<WbRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}
