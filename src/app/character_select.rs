//! Arcade / KOF-style character select: big side previews + center face grid.

use bevy::prelude::*;

use crate::app::audio::{SfxKind, SfxQueue};
use crate::app::fighters::{FighterDef, GRID_COLS, fighter_at, fighter_count, grid_rows, roster};
use crate::app::resources::{GameFont, PlayMode, SelectedMode, SessionConfig};
use crate::app::speech::Speech;
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BUTTON, BUTTON_HOVER, BUTTON_OK, P1_COLOR, P2_COLOR, TEXT, TEXT_DIM,
};

pub struct CharacterSelectPlugin;

impl Plugin for CharacterSelectPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CharPreviewAssets>()
            .init_resource::<CharSelectUi>()
            // Load portraits when entering select (not at app boot) — keeps menu snappy.
            .add_systems(
                OnEnter(AppState::CharacterSelect),
                (load_char_previews, spawn_char_ui).chain(),
            )
            .add_systems(OnExit(AppState::CharacterSelect), cleanup_char_ui)
            .add_systems(
                Update,
                (
                    char_keyboard,
                    char_button_colors,
                    handle_char_actions,
                    refresh_char_panels,
                    pulse_cursors,
                )
                    .chain()
                    .run_if(in_state(AppState::CharacterSelect)),
            );
    }
}

#[derive(Resource, Default)]
struct CharPreviewAssets {
    previews: Vec<Handle<Image>>,
}

/// Arcade select state: which side is moving the cursor.
#[derive(Resource)]
struct CharSelectUi {
    /// true = 1P is picking, false = 2P (opponent) is picking.
    focus_p1: bool,
    /// Shared grid cursor (moves with arrows / hover intent).
    cursor: usize,
    p1_locked: bool,
    p2_locked: bool,
    flash: f32,
}

impl Default for CharSelectUi {
    fn default() -> Self {
        Self {
            focus_p1: true,
            cursor: 0,
            p1_locked: false,
            p2_locked: false,
            flash: 0.0,
        }
    }
}

fn load_char_previews(mut assets: ResMut<CharPreviewAssets>, server: Res<AssetServer>) {
    if !assets.previews.is_empty() {
        return; // already queued once this session
    }
    assets.previews = roster()
        .iter()
        .map(|f| server.load(format!("{}/idle_1.png", f.folder)))
        .collect();
}

#[derive(Component)]
struct CharRoot;

#[derive(Component)]
struct P1Portrait;
#[derive(Component)]
struct P2Portrait;
#[derive(Component)]
struct P1NameText;
#[derive(Component)]
struct P2NameText;
#[derive(Component)]
struct P1TitleText;
#[derive(Component)]
struct P2TitleText;
#[derive(Component)]
struct FocusHintText;
#[derive(Component)]
struct StatusText;

#[derive(Component)]
struct GridCellBorder {
    index: usize,
}

#[derive(Component)]
struct GridCellPortrait {
    index: usize,
}

#[derive(Component, Clone, Copy)]
enum CharAction {
    Confirm,
    Back,
    FocusP1,
    FocusP2,
    RandomFoe,
    RandomBoth,
    /// Click a grid face.
    Pick(usize),
    LockCurrent,
}

fn spawn_char_ui(
    mut commands: Commands,
    font: Res<GameFont>,
    session: Res<SessionConfig>,
    previews: Res<CharPreviewAssets>,
    mut ui: ResMut<CharSelectUi>,
) {
    *ui = CharSelectUi {
        focus_p1: true,
        cursor: session.p1_fighter % fighter_count().max(1),
        p1_locked: false,
        p2_locked: false,
        flash: 0.0,
    };

    let font_h = font.0.clone();
    let p1 = fighter_at(session.p1_fighter);
    let p2 = fighter_at(session.p2_fighter);
    let n = fighter_count();
    let cell = 78.0_f32;
    let gap = 6.0_f32;
    let grid_w = GRID_COLS as f32 * (cell + gap) - gap;
    let rows = grid_rows() as f32;
    let grid_h = rows * (cell + gap) - gap;

    commands
        .spawn((
            CharRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::FlexStart,
                padding: UiRect::new(Val::Px(12.0), Val::Px(12.0), Val::Px(10.0), Val::Px(10.0)),
                row_gap: Val::Px(6.0),
                ..default()
            },
            // Deep arcade blue-black.
            BackgroundColor(Color::srgb(0.05, 0.06, 0.14)),
        ))
        .with_children(|root| {
            // Title strip
            root.spawn((
                Text::new("选 角 · SELECT YOUR FIGHTER"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(34.0),
                    ..default()
                },
                TextColor(ACCENT),
            ));
            root.spawn((
                FocusHintText,
                Text::new("1P 选角中 · 方向键移动 · Enter 确定 · 或点头像"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(Color::srgb(0.55, 0.85, 1.0)),
            ));

            // Main row: P1 | GRID | P2
            root.spawn(Node {
                width: Val::Percent(100.0),
                max_width: Val::Px(980.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceEvenly,
                align_items: AlignItems::Center,
                column_gap: Val::Px(12.0),
                flex_grow: 1.0,
                ..default()
            })
            .with_children(|row| {
                // --- 1P side ---
                spawn_side_preview(row, &font_h, &previews, true, session.p1_fighter, p1);

                // --- Center grid ---
                row.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(8.0),
                        padding: UiRect::all(Val::Px(10.0)),
                        border: UiRect::all(Val::Px(3.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.08, 0.1, 0.18, 0.95)),
                    BorderColor::all(ACCENT),
                ))
                .with_children(|center| {
                    center.spawn((
                        Text::new("角色表"),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(16.0),
                            ..default()
                        },
                        TextColor(TEXT_DIM),
                    ));

                    center
                        .spawn(Node {
                            width: Val::Px(grid_w),
                            height: Val::Px(grid_h),
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(gap),
                            row_gap: Val::Px(gap),
                            align_content: AlignContent::FlexStart,
                            ..default()
                        })
                        .with_children(|grid| {
                            for i in 0..n {
                                spawn_grid_cell(grid, &font_h, &previews, i, cell);
                            }
                        });

                    center.spawn((
                        StatusText,
                        Text::new(status_line(&ui, &session)),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(TEXT),
                    ));
                });

                // --- 2P side ---
                spawn_side_preview(row, &font_h, &previews, false, session.p2_fighter, p2);
            });

            // Bottom controls
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(10.0),
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::Center,
                margin: UiRect::top(Val::Px(4.0)),
                ..default()
            })
            .with_children(|bar| {
                spawn_btn(bar, &font_h, "选 1P", CharAction::FocusP1, false);
                spawn_btn(bar, &font_h, "选 2P", CharAction::FocusP2, false);
                spawn_btn(bar, &font_h, "锁定当前", CharAction::LockCurrent, false);
                spawn_btn(bar, &font_h, "随机对手", CharAction::RandomFoe, false);
                spawn_btn(bar, &font_h, "全部随机", CharAction::RandomBoth, false);
                spawn_btn(bar, &font_h, "决定！开战准备", CharAction::Confirm, true);
                spawn_btn(bar, &font_h, "返回", CharAction::Back, false);
            });
        });
}

fn spawn_side_preview(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    previews: &CharPreviewAssets,
    is_p1: bool,
    index: usize,
    fighter: &FighterDef,
) {
    let accent = if is_p1 { P1_COLOR } else { P2_COLOR };
    let label = if is_p1 { "1P  我方" } else { "2P  对手" };
    let portrait = preview_handle(previews, index);

    parent
        .spawn((
            Node {
                width: Val::Px(200.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(10.0)),
                border: UiRect::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.06, 0.07, 0.12, 0.95)),
            BorderColor::all(accent),
        ))
        .with_children(|side| {
            side.spawn((
                Text::new(label),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(20.0),
                    ..default()
                },
                TextColor(accent),
            ));

            side.spawn((
                Node {
                    width: Val::Px(170.0),
                    height: Val::Px(210.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::FlexEnd,
                    border: UiRect::all(Val::Px(2.0)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.1, 0.12, 0.2)),
                BorderColor::all(fighter.card),
            ))
            .with_children(|frame| {
                if is_p1 {
                    frame.spawn((
                        P1Portrait,
                        ImageNode {
                            image: portrait,
                            color: fighter.tint,
                            ..default()
                        },
                        Node {
                            width: Val::Px(160.0),
                            height: Val::Px(200.0),
                            ..default()
                        },
                    ));
                } else {
                    frame.spawn((
                        P2Portrait,
                        ImageNode {
                            image: portrait,
                            color: fighter.tint,
                            flip_x: true,
                            ..default()
                        },
                        Node {
                            width: Val::Px(160.0),
                            height: Val::Px(200.0),
                            ..default()
                        },
                    ));
                }
            });

            if is_p1 {
                side.spawn((
                    P1NameText,
                    Text::new(fighter.name),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(22.0),
                        ..default()
                    },
                    TextColor(fighter.card),
                ));
                side.spawn((
                    P1TitleText,
                    Text::new(fighter.title),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(TEXT_DIM),
                ));
            } else {
                side.spawn((
                    P2NameText,
                    Text::new(fighter.name),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(22.0),
                        ..default()
                    },
                    TextColor(fighter.card),
                ));
                side.spawn((
                    P2TitleText,
                    Text::new(fighter.title),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(TEXT_DIM),
                ));
            }
        });
}

fn spawn_grid_cell(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    previews: &CharPreviewAssets,
    index: usize,
    cell: f32,
) {
    let f = fighter_at(index);
    let img = preview_handle(previews, index);

    parent
        .spawn((
            Button,
            CharAction::Pick(index),
            Node {
                width: Val::Px(cell),
                height: Val::Px(cell),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::FlexEnd,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(3.0)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::srgb(0.12, 0.14, 0.22)),
            BorderColor::all(Color::srgb(0.35, 0.38, 0.5)),
            GridCellBorder { index },
        ))
        .with_children(|cell_e| {
            // Face
            cell_e.spawn((
                GridCellPortrait { index },
                ImageNode {
                    image: img,
                    color: f.tint,
                    ..default()
                },
                Node {
                    width: Val::Px(cell - 8.0),
                    height: Val::Px(cell - 22.0),
                    position_type: PositionType::Absolute,
                    top: Val::Px(2.0),
                    ..default()
                },
            ));
            // Short name plate
            cell_e.spawn((
                Text::new(f.short),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(TEXT),
                Node {
                    margin: UiRect::bottom(Val::Px(2.0)),
                    ..default()
                },
            ));
        });
}

fn spawn_btn(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    action: CharAction,
    primary: bool,
) {
    parent
        .spawn((
            Button,
            Node {
                width: Val::Px(if primary { 200.0 } else { 120.0 }),
                height: Val::Px(44.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BackgroundColor(if primary { BUTTON_OK } else { BUTTON }),
            BorderColor::all(ACCENT),
            action,
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(label),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(TEXT),
            ));
        });
}

fn preview_handle(assets: &CharPreviewAssets, index: usize) -> Handle<Image> {
    assets
        .previews
        .get(index % assets.previews.len().max(1))
        .cloned()
        .unwrap_or_default()
}

fn status_line(ui: &CharSelectUi, session: &SessionConfig) -> String {
    let a = fighter_at(session.p1_fighter).short;
    let b = fighter_at(session.p2_fighter).short;
    let lock1 = if ui.p1_locked { "锁" } else { "选" };
    let lock2 = if ui.p2_locked { "锁" } else { "选" };
    format!("1P[{lock1}]{a}  VS  2P[{lock2}]{b}")
}

fn char_keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    mut ui: ResMut<CharSelectUi>,
    mut session: ResMut<SessionConfig>,
    mut sfx: ResMut<SfxQueue>,
    mut speech: ResMut<Speech>,
    mut next: ResMut<NextState<AppState>>,
) {
    let n = fighter_count().max(1);
    let cols = GRID_COLS as i32;
    let rows = grid_rows() as i32;

    let mut dx = 0_i32;
    let mut dy = 0_i32;
    if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::KeyA) {
        dx = -1;
    }
    if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD) {
        dx = 1;
    }
    if keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW) {
        dy = -1;
    }
    if keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS) {
        dy = 1;
    }
    if dx != 0 || dy != 0 {
        let cur = ui.cursor as i32;
        let mut x = cur % cols;
        let mut y = cur / cols;
        x = (x + dx).rem_euclid(cols);
        y = (y + dy).rem_euclid(rows);
        let mut next_i = (y * cols + x) as usize;
        if next_i >= n {
            next_i = n - 1;
        }
        ui.cursor = next_i;
        apply_cursor_to_focus(&ui, &mut session);
        sfx.play(SfxKind::Click);
    }

    if keys.just_pressed(KeyCode::Tab) {
        ui.focus_p1 = !ui.focus_p1;
        ui.cursor = if ui.focus_p1 {
            session.p1_fighter
        } else {
            session.p2_fighter
        } % n;
        sfx.play(SfxKind::Select);
    }

    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
        lock_current(&mut ui, &mut session, &mut sfx, &mut speech);
    }

    if keys.just_pressed(KeyCode::Escape) {
        next.set(AppState::StageSelect);
    }
}

fn apply_cursor_to_focus(ui: &CharSelectUi, session: &mut SessionConfig) {
    let n = fighter_count().max(1);
    let i = ui.cursor % n;
    if ui.focus_p1 {
        if !ui.p1_locked {
            session.p1_fighter = i;
        }
    } else if !ui.p2_locked {
        session.p2_fighter = i;
    }
}

fn lock_current(
    ui: &mut CharSelectUi,
    session: &mut SessionConfig,
    sfx: &mut SfxQueue,
    speech: &mut Speech,
) {
    apply_cursor_to_focus(ui, session);
    if ui.focus_p1 {
        ui.p1_locked = true;
        ui.focus_p1 = false;
        speech.say_info(fighter_at(session.p1_fighter).voice_select);
        ui.cursor = session.p2_fighter % fighter_count().max(1);
        sfx.play(SfxKind::Select);
    } else {
        ui.p2_locked = true;
        speech.say_info(fighter_at(session.p2_fighter).voice_select);
        sfx.play(SfxKind::Select);
        // Both locked → soft flash
        ui.flash = 0.8;
    }
}

fn char_button_colors(
    mut query: Query<
        (&Interaction, &mut BackgroundColor, Option<&CharAction>),
        (Changed<Interaction>, With<Button>),
    >,
) {
    for (interaction, mut color, action) in &mut query {
        // Grid cells keep their own border pulse; only style bottom bar buttons.
        if matches!(action, Some(CharAction::Pick(_))) {
            continue;
        }
        let primary = matches!(action, Some(CharAction::Confirm));
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(if primary { BUTTON_OK } else { BUTTON }),
        };
    }
}

fn handle_char_actions(
    mut next: ResMut<NextState<AppState>>,
    mut session: ResMut<SessionConfig>,
    mut ui: ResMut<CharSelectUi>,
    mode: Res<SelectedMode>,
    mut sfx: ResMut<SfxQueue>,
    mut speech: ResMut<Speech>,
    query: Query<(&Interaction, &CharAction), (Changed<Interaction>, With<Button>)>,
) {
    let n = fighter_count().max(1);
    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match *action {
            CharAction::Back => {
                sfx.play(SfxKind::Click);
                match mode.play {
                    PlayMode::SingleCampaign => next.set(AppState::StageSelect),
                    PlayMode::MultiplayerHost | PlayMode::MultiplayerGuest => {
                        next.set(AppState::Lobby)
                    }
                    PlayMode::WrongDrill => next.set(AppState::MainMenu),
                }
            }
            CharAction::Confirm => {
                sfx.play(SfxKind::Select);
                // Auto-lock whatever is currently shown.
                ui.p1_locked = true;
                ui.p2_locked = true;
                next.set(AppState::WordPackSelect);
            }
            CharAction::FocusP1 => {
                ui.focus_p1 = true;
                ui.p1_locked = false;
                ui.cursor = session.p1_fighter % n;
                sfx.play(SfxKind::Click);
            }
            CharAction::FocusP2 => {
                ui.focus_p1 = false;
                ui.p2_locked = false;
                ui.cursor = session.p2_fighter % n;
                sfx.play(SfxKind::Click);
            }
            CharAction::LockCurrent => {
                lock_current(&mut ui, &mut session, &mut sfx, &mut speech);
            }
            CharAction::Pick(i) => {
                let i = i % n;
                ui.cursor = i;
                if ui.focus_p1 {
                    session.p1_fighter = i;
                    ui.p1_locked = true;
                    ui.focus_p1 = false;
                    ui.cursor = session.p2_fighter % n;
                    speech.say_info(fighter_at(i).voice_select);
                } else {
                    session.p2_fighter = i;
                    ui.p2_locked = true;
                    ui.flash = 0.8;
                    speech.say_info(fighter_at(i).voice_select);
                }
                sfx.play(SfxKind::Select);
            }
            CharAction::RandomFoe => {
                session.p2_fighter = random_except(session.p1_fighter, n);
                ui.p2_locked = true;
                sfx.play(SfxKind::Switch);
            }
            CharAction::RandomBoth => {
                session.p1_fighter = random_index(n);
                session.p2_fighter = random_except(session.p1_fighter, n);
                ui.p1_locked = true;
                ui.p2_locked = true;
                ui.cursor = session.p1_fighter;
                sfx.play(SfxKind::Switch);
            }
        }
    }
}

fn random_index(n: usize) -> usize {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as usize)
        .unwrap_or(1)
        % n.max(1)
}

fn random_except(except: usize, n: usize) -> usize {
    if n <= 1 {
        return 0;
    }
    let mut i = random_index(n);
    if i == except {
        i = (i + 1) % n;
    }
    i
}

fn refresh_char_panels(
    session: Res<SessionConfig>,
    ui: Res<CharSelectUi>,
    previews: Res<CharPreviewAssets>,
    mut p1_name: Query<
        &mut Text,
        (
            With<P1NameText>,
            Without<P2NameText>,
            Without<P1TitleText>,
            Without<P2TitleText>,
            Without<FocusHintText>,
            Without<StatusText>,
        ),
    >,
    mut p2_name: Query<
        &mut Text,
        (
            With<P2NameText>,
            Without<P1NameText>,
            Without<P1TitleText>,
            Without<P2TitleText>,
            Without<FocusHintText>,
            Without<StatusText>,
        ),
    >,
    mut p1_title: Query<
        &mut Text,
        (
            With<P1TitleText>,
            Without<P2TitleText>,
            Without<P1NameText>,
            Without<P2NameText>,
            Without<FocusHintText>,
            Without<StatusText>,
        ),
    >,
    mut p2_title: Query<
        &mut Text,
        (
            With<P2TitleText>,
            Without<P1TitleText>,
            Without<P1NameText>,
            Without<P2NameText>,
            Without<FocusHintText>,
            Without<StatusText>,
        ),
    >,
    mut p1_img: Query<
        &mut ImageNode,
        (
            With<P1Portrait>,
            Without<P2Portrait>,
            Without<GridCellPortrait>,
        ),
    >,
    mut p2_img: Query<
        &mut ImageNode,
        (
            With<P2Portrait>,
            Without<P1Portrait>,
            Without<GridCellPortrait>,
        ),
    >,
    mut hint: Query<
        &mut Text,
        (
            With<FocusHintText>,
            Without<StatusText>,
            Without<P1NameText>,
            Without<P2NameText>,
        ),
    >,
    mut status: Query<
        &mut Text,
        (
            With<StatusText>,
            Without<FocusHintText>,
            Without<P1NameText>,
            Without<P2NameText>,
        ),
    >,
    mut grid_portraits: Query<
        (&GridCellPortrait, &mut ImageNode),
        (Without<P1Portrait>, Without<P2Portrait>),
    >,
) {
    let p1 = fighter_at(session.p1_fighter);
    let p2 = fighter_at(session.p2_fighter);

    if let Ok(mut t) = p1_name.single_mut() {
        **t = p1.name.into();
    }
    if let Ok(mut t) = p2_name.single_mut() {
        **t = p2.name.into();
    }
    if let Ok(mut t) = p1_title.single_mut() {
        **t = p1.title.into();
    }
    if let Ok(mut t) = p2_title.single_mut() {
        **t = p2.title.into();
    }
    if let Ok(mut img) = p1_img.single_mut() {
        img.image = preview_handle(&previews, session.p1_fighter);
        img.color = p1.tint;
    }
    if let Ok(mut img) = p2_img.single_mut() {
        img.image = preview_handle(&previews, session.p2_fighter);
        img.color = p2.tint;
        img.flip_x = true;
    }
    if let Ok(mut t) = hint.single_mut() {
        **t = if ui.focus_p1 {
            "1P 选角中 · ←→↑↓ 移动 · Enter 锁定后交给 2P · Tab 切换"
        } else {
            "2P 选角中 · ←→↑↓ 移动 · Enter 锁定 · 点「决定」开战准备"
        }
        .into();
    }
    if let Ok(mut t) = status.single_mut() {
        **t = status_line(&ui, &session);
    }

    // Keep grid face tints correct (static after load, but safe).
    for (cell, mut img) in &mut grid_portraits {
        let f = fighter_at(cell.index);
        img.image = preview_handle(&previews, cell.index);
        img.color = f.tint;
    }
}

fn pulse_cursors(
    time: Res<Time>,
    ui: Res<CharSelectUi>,
    session: Res<SessionConfig>,
    mut cells: Query<(&GridCellBorder, &mut BorderColor, &mut BackgroundColor)>,
) {
    let t = time.elapsed_secs();
    let pulse = 0.55 + 0.45 * (t * 8.0).sin().abs();
    let p1_i = session.p1_fighter;
    let p2_i = session.p2_fighter;
    let cur = ui.cursor;

    for (cell, mut border, mut bg) in &mut cells {
        let i = cell.index;
        let is_p1 = i == p1_i;
        let is_p2 = i == p2_i;
        let is_cur = i == cur;

        if is_p1 && is_p2 {
            // Same fighter both sides — gold.
            *border = BorderColor::all(Color::srgb(1.0, 0.85, 0.2));
            *bg = BackgroundColor(Color::srgba(0.35, 0.3, 0.1, 0.9));
        } else if is_p1 {
            let c = Color::srgba(0.25, 0.55, 1.0, if ui.p1_locked { 1.0 } else { pulse });
            *border = BorderColor::all(c);
            *bg = BackgroundColor(Color::srgba(0.1, 0.2, 0.45, 0.85));
        } else if is_p2 {
            let c = Color::srgba(1.0, 0.3, 0.3, if ui.p2_locked { 1.0 } else { pulse });
            *border = BorderColor::all(c);
            *bg = BackgroundColor(Color::srgba(0.4, 0.12, 0.12, 0.85));
        } else if is_cur {
            let accent = if ui.focus_p1 {
                Color::srgba(0.4, 0.75, 1.0, pulse)
            } else {
                Color::srgba(1.0, 0.5, 0.5, pulse)
            };
            *border = BorderColor::all(accent);
            *bg = BackgroundColor(Color::srgb(0.15, 0.16, 0.25));
        } else {
            *border = BorderColor::all(Color::srgb(0.35, 0.38, 0.5));
            *bg = BackgroundColor(Color::srgb(0.12, 0.14, 0.22));
        }
    }
}

fn cleanup_char_ui(mut commands: Commands, q: Query<Entity, With<CharRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}
