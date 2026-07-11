//! Word-pack manager: list installed packs, reload, import TXT / JSON.

use bevy::prelude::*;

use crate::app::audio::{SfxKind, SfxQueue};
use crate::app::resources::{GameFont, WordPackLibrary};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_PANEL, BUTTON, BUTTON_HOVER, BUTTON_OK, FEEDBACK_BAD, FEEDBACK_OK, TEXT, TEXT_DIM,
    menu_button_node, root_node,
};
use crate::core::{
    WordPack, ensure_imported_wordpacks_dir, import_word_pack_file, load_word_pack_from_str,
    load_word_packs_from_dirs, wordpack_search_dirs,
};

pub struct WordPackManagePlugin;

impl Plugin for WordPackManagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ManageStatus>()
            .add_systems(OnEnter(AppState::WordPackManage), spawn_manage_ui)
            .add_systems(OnExit(AppState::WordPackManage), cleanup_manage_ui)
            .add_systems(
                Update,
                (
                    manage_button_colors,
                    handle_manage_actions,
                    refresh_manage_labels,
                )
                    .run_if(in_state(AppState::WordPackManage)),
            );
    }
}

#[derive(Resource, Default)]
struct ManageStatus {
    message: String,
    ok: bool,
}

#[derive(Component)]
struct ManageRoot;

#[derive(Component)]
struct ManageStatusLabel;

#[derive(Component)]
struct ManageListBody;

#[derive(Component)]
struct ManageCountLabel;

#[derive(Component, Clone, Copy)]
enum MgAction {
    Reload,
    Import,
    Back,
}

/// Shared helper: scan all word-pack directories (+ optional demo fallback).
pub fn collect_word_packs() -> Vec<WordPack> {
    let dirs = wordpack_search_dirs();
    let mut packs = load_word_packs_from_dirs(&dirs);
    if packs.is_empty()
        && let Ok(fallback) = load_word_pack_from_str(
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
    {
        packs.push(fallback);
    }
    packs
}

fn spawn_manage_ui(
    mut commands: Commands,
    font: Res<GameFont>,
    library: Res<WordPackLibrary>,
    mut status: ResMut<ManageStatus>,
) {
    status.message = format!("共 {} 个词库 · 导入会复制到用户目录", library.packs.len());
    status.ok = true;

    let font_h = font.0.clone();
    let import_dir = crate::core::imported_wordpacks_dir();

    commands
        .spawn((ManageRoot, root_node()))
        .with_children(|parent| {
            parent.spawn((
                Text::new("词库管理"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(40.0),
                    ..default()
                },
                TextColor(ACCENT),
            ));
            parent.spawn((
                Text::new("推荐用 TXT：一行一组「apple 苹果」· 也支持 JSON"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));
            parent.spawn((
                ManageCountLabel,
                Text::new(format!("已加载：{} 个词库", library.packs.len())),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                TextColor(TEXT),
            ));
            parent.spawn((
                Text::new(format!("导入目录：{}", import_dir.display())),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));

            parent
                .spawn((
                    ManageListBody,
                    Node {
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(16.0)),
                        row_gap: Val::Px(6.0),
                        align_items: AlignItems::Stretch,
                        border: UiRect::all(Val::Px(2.0)),
                        min_width: Val::Px(520.0),
                        max_width: Val::Px(720.0),
                        max_height: Val::Px(260.0),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                    BackgroundColor(BG_PANEL),
                    BorderColor::all(ACCENT),
                ))
                .with_children(|list| {
                    fill_pack_list(list, &font_h, &library.packs);
                });

            parent.spawn((
                ManageStatusLabel,
                Text::new(status.message.clone()),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(FEEDBACK_OK),
            ));

            parent
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(12.0),
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|row| {
                    mg_btn(row, &font_h, "重新扫描", MgAction::Reload, false);
                    mg_btn(row, &font_h, "导入 TXT / JSON…", MgAction::Import, true);
                    mg_btn(row, &font_h, "返回主菜单", MgAction::Back, false);
                });

            parent.spawn((
                Text::new("TXT 例：apple 苹果    多词：ice cream | 冰淇淋    标题：# 名称: 食物"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));
        });
}

fn fill_pack_list(parent: &mut ChildSpawnerCommands<'_>, font: &Handle<Font>, packs: &[WordPack]) {
    if packs.is_empty() {
        parent.spawn((
            Text::new("没有找到词库。"),
            TextFont {
                font: font.clone().into(),
                font_size: FontSize::Px(18.0),
                ..default()
            },
            TextColor(TEXT_DIM),
        ));
        return;
    }
    for (i, pack) in packs.iter().enumerate() {
        let src = pack
            .source
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "内置".into());
        let line = format!("{}. {}（{} 词）", i + 1, pack.name, pack.words.len());
        parent
            .spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(2.0),
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.1, 0.1, 0.16)),
                BorderColor::all(Color::srgb(0.3, 0.3, 0.4)),
            ))
            .with_children(|col| {
                col.spawn((
                    Text::new(line),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(18.0),
                        ..default()
                    },
                    TextColor(TEXT),
                ));
                col.spawn((
                    Text::new(src),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(TEXT_DIM),
                ));
            });
    }
}

fn mg_btn(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    action: MgAction,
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

fn manage_button_colors(
    mut query: Query<
        (&Interaction, &mut BackgroundColor, Option<&MgAction>),
        (Changed<Interaction>, With<Button>),
    >,
) {
    for (interaction, mut color, action) in &mut query {
        let base = match action {
            Some(MgAction::Import) => BUTTON_OK,
            _ => BUTTON,
        };
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(base),
        };
    }
}

fn handle_manage_actions(
    mut next: ResMut<NextState<AppState>>,
    mut library: ResMut<WordPackLibrary>,
    mut status: ResMut<ManageStatus>,
    mut sfx: ResMut<SfxQueue>,
    mut commands: Commands,
    font: Res<GameFont>,
    list_q: Query<Entity, With<ManageListBody>>,
    query: Query<(&Interaction, &MgAction), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        sfx.play(SfxKind::Click);
        match *action {
            MgAction::Back => {
                next.set(AppState::MainMenu);
            }
            MgAction::Reload => {
                library.packs = collect_word_packs();
                status.message = format!("已重新扫描，共 {} 个词库", library.packs.len());
                status.ok = true;
                rebuild_list(&mut commands, &font, &library, &list_q);
            }
            MgAction::Import => match pick_and_import() {
                Ok(pack) => {
                    let name = pack.name.clone();
                    let n = pack.words.len();
                    library.packs = collect_word_packs();
                    if !library.packs.iter().any(|p| p.name == name) {
                        library.packs.push(pack);
                        library.packs.sort_by(|a, b| a.name.cmp(&b.name));
                    }
                    status.message = format!("已导入「{name}」（{n} 词）");
                    status.ok = true;
                    sfx.play(SfxKind::Correct);
                    rebuild_list(&mut commands, &font, &library, &list_q);
                }
                Err(msg) if msg == "cancelled" => {
                    status.message = "已取消导入".into();
                    status.ok = true;
                }
                Err(msg) => {
                    status.message = msg;
                    status.ok = false;
                    sfx.play(SfxKind::Wrong);
                }
            },
        }
    }
}

fn pick_and_import() -> Result<WordPack, String> {
    let picked = rfd::FileDialog::new()
        .set_title("选择词库文件（推荐 TXT：一行 apple 苹果）")
        .add_filter("文本词库 TXT", &["txt", "text", "csv"])
        .add_filter("JSON 词库", &["json"])
        .add_filter("所有支持的格式", &["txt", "text", "csv", "json"])
        .pick_file();
    let Some(src) = picked else {
        return Err("cancelled".into());
    };
    let dest_dir = ensure_imported_wordpacks_dir()?;
    import_word_pack_file(&src, &dest_dir)
}

fn rebuild_list(
    commands: &mut Commands,
    font: &GameFont,
    library: &WordPackLibrary,
    list_q: &Query<Entity, With<ManageListBody>>,
) {
    let Ok(list) = list_q.single() else {
        return;
    };
    let font_h = font.0.clone();
    commands.entity(list).despawn_children();
    commands.entity(list).with_children(|list| {
        fill_pack_list(list, &font_h, &library.packs);
    });
}

fn refresh_manage_labels(
    status: Res<ManageStatus>,
    library: Res<WordPackLibrary>,
    mut status_q: Query<&mut Text, (With<ManageStatusLabel>, Without<ManageCountLabel>)>,
    mut count_q: Query<&mut Text, (With<ManageCountLabel>, Without<ManageStatusLabel>)>,
    mut status_color: Query<&mut TextColor, With<ManageStatusLabel>>,
) {
    if status.is_changed() {
        if let Ok(mut t) = status_q.single_mut() {
            **t = status.message.clone();
        }
        if let Ok(mut c) = status_color.single_mut() {
            *c = TextColor(if status.ok { FEEDBACK_OK } else { FEEDBACK_BAD });
        }
    }
    if library.is_changed()
        && let Ok(mut t) = count_q.single_mut()
    {
        **t = format!("已加载：{} 个词库", library.packs.len());
    }
}

fn cleanup_manage_ui(mut commands: Commands, q: Query<Entity, With<ManageRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}
