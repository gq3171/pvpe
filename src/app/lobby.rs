use bevy::prelude::*;

use crate::app::resources::{
    ActiveBattle, FeedbackTone, GameFont, NetSession, PlayMode, SelectedMode, SessionConfig,
    SessionProfile,
};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_PANEL, BUTTON, BUTTON_HOVER, BUTTON_OK, TEXT, TEXT_DIM, menu_button_node, root_node,
};
use crate::core::{BattleConfig, BattleState, Side, WordEntry};
use crate::net::{DEFAULT_PORT, NetEvent, NetRole, local_ipv4_addrs, start_guest, start_host};

pub struct LobbyPlugin;

impl Plugin for LobbyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LobbyUiState>()
            .add_systems(OnEnter(AppState::Lobby), spawn_lobby)
            .add_systems(OnExit(AppState::Lobby), cleanup_lobby)
            .add_systems(
                Update,
                (
                    lobby_button_colors,
                    handle_lobby_actions,
                    poll_lobby_net,
                    refresh_lobby_labels,
                    sync_lobby_visibility,
                )
                    .run_if(in_state(AppState::Lobby)),
            )
            .add_systems(OnEnter(AppState::GuestWait), spawn_guest_wait)
            .add_systems(OnExit(AppState::GuestWait), cleanup_guest_wait)
            .add_systems(
                Update,
                (poll_guest_wait_net, guest_wait_back).run_if(in_state(AppState::GuestWait)),
            );
    }
}

#[derive(Resource, Debug, Clone)]
pub struct LobbyUiState {
    pub mode: LobbyMode,
    pub join_addr: String,
    pub status: String,
    pub host_ips: Vec<String>,
    pub host_ready: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LobbyMode {
    #[default]
    Choose,
    Hosting,
    Joining,
}

impl Default for LobbyUiState {
    fn default() -> Self {
        Self {
            mode: LobbyMode::Choose,
            join_addr: format!("127.0.0.1:{DEFAULT_PORT}"),
            status: String::new(),
            host_ips: local_ipv4_addrs(),
            host_ready: false,
        }
    }
}

/// Which lobby sub-views a widget belongs to.
#[derive(Component, Clone, Copy)]
enum LobbyShow {
    Choose,
    Hosting,
    Joining,
    /// Visible only while host has a connected peer (fallback if auto-jump fails).
    HostReady,
}

#[derive(Component)]
struct LobbyRoot;

#[derive(Component)]
struct LobbyStatusLabel;

#[derive(Component)]
struct JoinAddrLabel;

#[derive(Component)]
struct HostIpLabel;

#[derive(Component, Clone, Copy)]
enum LobbyAction {
    /// Create room and start listening immediately.
    Host,
    /// Enter join-address editing mode.
    Join,
    /// Connect to host at join_addr.
    Connect,
    Back,
    /// Host: after peer connected, pick words (also auto-jumps on connect).
    HostPickWords,
}

#[derive(Component)]
struct GuestWaitRoot;

fn spawn_lobby(
    mut commands: Commands,
    font: Res<GameFont>,
    mut lobby: ResMut<LobbyUiState>,
    net: Option<Res<NetSession>>,
) {
    let previous_status = lobby.status.clone();
    *lobby = LobbyUiState::default();
    if let Some(session) = net {
        lobby.status = session.status.clone();
        lobby.mode = match session.handle.role {
            NetRole::Host => LobbyMode::Hosting,
            NetRole::Guest => LobbyMode::Joining,
            NetRole::Offline => LobbyMode::Choose,
        };
    } else if !previous_status.is_empty() {
        lobby.status = previous_status;
    }
    let font_h = font.0.clone();

    commands
        .spawn((LobbyRoot, root_node()))
        .with_children(|parent| {
            parent.spawn((
                Text::new("双人对决 · 局域网"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(36.0),
                    ..default()
                },
                TextColor(ACCENT),
            ));
            parent.spawn((
                Text::new("一方创建房间，另一方输入 IP 加入 · 无需服务器"),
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
                        padding: UiRect::all(Val::Px(20.0)),
                        row_gap: Val::Px(10.0),
                        align_items: AlignItems::Center,
                        border: UiRect::all(Val::Px(2.0)),
                        min_width: Val::Px(440.0),
                        ..default()
                    },
                    BackgroundColor(BG_PANEL),
                    BorderColor::all(ACCENT),
                ))
                .with_children(|panel| {
                    panel.spawn((
                        LobbyStatusLabel,
                        Text::new("请选择：创建房间 或 加入房间"),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(18.0),
                            ..default()
                        },
                        TextColor(TEXT),
                    ));
                    panel.spawn((
                        HostIpLabel,
                        LobbyShow::Hosting,
                        Text::new(""),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(16.0),
                            ..default()
                        },
                        TextColor(TEXT_DIM),
                    ));
                    panel.spawn((
                        JoinAddrLabel,
                        LobbyShow::Joining,
                        Text::new(format!("加入地址：{}", lobby.join_addr)),
                        TextFont {
                            font: font_h.clone().into(),
                            font_size: FontSize::Px(18.0),
                            ..default()
                        },
                        TextColor(TEXT),
                    ));
                });

            // Choose
            btn(
                parent,
                &font_h,
                "创建房间（自动监听）",
                LobbyAction::Host,
                LobbyShow::Choose,
                false,
            );
            btn(
                parent,
                &font_h,
                "加入房间",
                LobbyAction::Join,
                LobbyShow::Choose,
                false,
            );

            // Hosting
            parent.spawn((
                LobbyShow::Hosting,
                Text::new("等待对手连接…连上后将自动进入选词"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));
            btn(
                parent,
                &font_h,
                "对手已到 · 选词开打",
                LobbyAction::HostPickWords,
                LobbyShow::HostReady,
                true,
            );

            // Joining
            parent.spawn((
                LobbyShow::Joining,
                Text::new("用键盘输入 IP:端口（数字 / . / :，Backspace 删除）"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));
            btn(
                parent,
                &font_h,
                "连接主机",
                LobbyAction::Connect,
                LobbyShow::Joining,
                true,
            );

            // Always
            btn_plain(parent, &font_h, "返回", LobbyAction::Back);
        });
}

fn btn(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    action: LobbyAction,
    show: LobbyShow,
    primary: bool,
) {
    let bg = if primary { BUTTON_OK } else { BUTTON };
    parent
        .spawn((
            Button,
            menu_button_node(),
            BackgroundColor(bg),
            BorderColor::all(ACCENT),
            action,
            show,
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

fn btn_plain(
    parent: &mut ChildSpawnerCommands<'_>,
    font: &Handle<Font>,
    label: &str,
    action: LobbyAction,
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
                    font_size: FontSize::Px(20.0),
                    ..default()
                },
                TextColor(TEXT),
            ));
        });
}

fn lobby_button_colors(
    mut query: Query<
        (&Interaction, &mut BackgroundColor, Option<&LobbyAction>),
        (Changed<Interaction>, With<Button>),
    >,
) {
    for (interaction, mut color, action) in &mut query {
        let primary = matches!(
            action,
            Some(LobbyAction::HostPickWords | LobbyAction::Connect)
        );
        let base = if primary { BUTTON_OK } else { BUTTON };
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(base),
        };
    }
}

fn sync_lobby_visibility(
    lobby: Res<LobbyUiState>,
    mut q: Query<(&LobbyShow, &mut Visibility, &mut Node)>,
) {
    for (show, mut vis, mut node) in &mut q {
        let visible = match (lobby.mode, *show) {
            (LobbyMode::Choose, LobbyShow::Choose) => true,
            (LobbyMode::Hosting, LobbyShow::Hosting) => true,
            (LobbyMode::Hosting, LobbyShow::HostReady) => lobby.host_ready,
            (LobbyMode::Joining, LobbyShow::Joining) => true,
            _ => false,
        };
        if visible {
            *vis = Visibility::Visible;
            // Re-join layout when relevant (avoids empty gaps while hidden).
            node.display = Display::Flex;
        } else {
            *vis = Visibility::Hidden;
            node.display = Display::None;
        }
    }
}

fn handle_lobby_actions(
    mut next: ResMut<NextState<AppState>>,
    mut mode: ResMut<SelectedMode>,
    mut lobby: ResMut<LobbyUiState>,
    mut commands: Commands,
    net: Option<ResMut<NetSession>>,
    profile: Res<SessionProfile>,
    keys: Res<ButtonInput<KeyCode>>,
    query: Query<(&Interaction, &LobbyAction), (Changed<Interaction>, With<Button>)>,
) {
    // Keyboard for join address when choosing or joining
    if lobby.mode == LobbyMode::Joining {
        for key in keys.get_just_pressed() {
            match key {
                KeyCode::Backspace => {
                    lobby.join_addr.pop();
                }
                KeyCode::Period | KeyCode::NumpadDecimal => lobby.join_addr.push('.'),
                KeyCode::Semicolon => lobby.join_addr.push(':'),
                KeyCode::Digit0 | KeyCode::Numpad0 => lobby.join_addr.push('0'),
                KeyCode::Digit1 | KeyCode::Numpad1 => lobby.join_addr.push('1'),
                KeyCode::Digit2 | KeyCode::Numpad2 => lobby.join_addr.push('2'),
                KeyCode::Digit3 | KeyCode::Numpad3 => lobby.join_addr.push('3'),
                KeyCode::Digit4 | KeyCode::Numpad4 => lobby.join_addr.push('4'),
                KeyCode::Digit5 | KeyCode::Numpad5 => lobby.join_addr.push('5'),
                KeyCode::Digit6 | KeyCode::Numpad6 => lobby.join_addr.push('6'),
                KeyCode::Digit7 | KeyCode::Numpad7 => lobby.join_addr.push('7'),
                KeyCode::Digit8 | KeyCode::Numpad8 => lobby.join_addr.push('8'),
                KeyCode::Digit9 | KeyCode::Numpad9 => lobby.join_addr.push('9'),
                KeyCode::Enter => {
                    // Enter = connect when joining
                    try_connect_guest(
                        &mut lobby,
                        &mut mode,
                        &mut commands,
                        net.as_deref(),
                        &profile.0.display_label(),
                    );
                }
                _ => {}
            }
        }
    }

    for (interaction, action) in &query {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match *action {
            LobbyAction::Back => {
                if let Some(ref session) = net {
                    session.handle.shutdown();
                }
                commands.remove_resource::<NetSession>();
                next.set(AppState::MainMenu);
            }
            LobbyAction::Host => {
                // Create + listen in one step.
                if net.is_some() {
                    lobby.status = "已经在监听中".into();
                    continue;
                }
                lobby.host_ips = local_ipv4_addrs();
                match start_host(profile.0.display_label(), DEFAULT_PORT) {
                    Ok(handle) => {
                        mode.play = PlayMode::MultiplayerHost;
                        commands.insert_resource(NetSession {
                            handle,
                            peer_name: String::new(),
                            status: format!("等待对手连接… 端口 {DEFAULT_PORT}"),
                            battle_started: false,
                        });
                        lobby.mode = LobbyMode::Hosting;
                        lobby.host_ready = false;
                        let share = lobby
                            .host_ips
                            .first()
                            .cloned()
                            .unwrap_or_else(|| "127.0.0.1".into());
                        lobby.status = format!("已开始监听。请对手输入：{share}:{DEFAULT_PORT}");
                    }
                    Err(e) => {
                        lobby.status = e;
                        lobby.mode = LobbyMode::Choose;
                    }
                }
            }
            LobbyAction::Join => {
                lobby.mode = LobbyMode::Joining;
                lobby.status = "输入主机 IP:端口，然后点「连接主机」或按 Enter".into();
            }
            LobbyAction::Connect => {
                try_connect_guest(
                    &mut lobby,
                    &mut mode,
                    &mut commands,
                    net.as_deref(),
                    &profile.0.display_label(),
                );
            }
            LobbyAction::HostPickWords => {
                let ready = net
                    .as_ref()
                    .map(|n| !n.peer_name.is_empty())
                    .unwrap_or(false);
                if ready {
                    mode.play = PlayMode::MultiplayerHost;
                    next.set(AppState::WordPackSelect);
                } else {
                    lobby.status = "需要先有对手连入，才能选词开打".into();
                }
            }
        }
    }
}

fn try_connect_guest(
    lobby: &mut LobbyUiState,
    mode: &mut SelectedMode,
    commands: &mut Commands,
    net: Option<&NetSession>,
    player_name: &str,
) {
    if net.is_some() {
        lobby.status = "已在连接中".into();
        return;
    }
    let addr = lobby.join_addr.trim().to_string();
    if addr.is_empty() {
        lobby.status = "请先输入主机地址".into();
        return;
    }
    match start_guest(addr.clone(), player_name.to_string()) {
        Ok(handle) => {
            mode.play = PlayMode::MultiplayerGuest;
            commands.insert_resource(NetSession {
                handle,
                peer_name: String::new(),
                status: format!("正在连接 {addr}…"),
                battle_started: false,
            });
            lobby.status = format!("正在连接 {addr}…");
        }
        Err(e) => lobby.status = e,
    }
}

fn poll_lobby_net(
    mut commands: Commands,
    mut lobby: ResMut<LobbyUiState>,
    mut next: ResMut<NextState<AppState>>,
    mut mode: ResMut<SelectedMode>,
    mut net: Option<ResMut<NetSession>>,
) {
    let Some(ref mut session) = net else {
        return;
    };
    while let Some(ev) = session.handle.try_recv() {
        match ev {
            NetEvent::Connected { peer_name } => {
                session.peer_name = peer_name.clone();
                session.status = format!("已连接：{peer_name}");
                lobby.status = session.status.clone();
                lobby.host_ready = true;
                if session.handle.role == NetRole::Guest {
                    next.set(AppState::GuestWait);
                } else {
                    // Host: peer joined → go pick words immediately.
                    mode.play = PlayMode::MultiplayerHost;
                    next.set(AppState::WordPackSelect);
                }
            }
            NetEvent::Welcome { you_are, host_name } => {
                if you_are != Side::P2 {
                    session.status = "主机分配了无效的玩家位置".into();
                    lobby.status = session.status.clone();
                    continue;
                }
                session.peer_name = host_name.clone();
                session.status = format!("已加入 {host_name} 的房间");
                lobby.status = session.status.clone();
                next.set(AppState::GuestWait);
            }
            NetEvent::LobbyStatus(s) => {
                session.status = s.clone();
                lobby.status = s;
            }
            NetEvent::Error(e) => {
                session.status = e.clone();
                lobby.status = e;
            }
            NetEvent::Disconnected => {
                session.status = "连接已断开".into();
                session.peer_name.clear();
                lobby.status = "连接已断开".into();
                lobby.host_ready = false;
                if session.handle.role == NetRole::Guest {
                    lobby.mode = LobbyMode::Joining;
                    commands.remove_resource::<NetSession>();
                }
            }
            NetEvent::Snapshot(_) | NetEvent::GuestSubmit(_) => {
                // Handled in battle / guest wait
            }
        }
    }
}

fn refresh_lobby_labels(
    lobby: Res<LobbyUiState>,
    net: Option<Res<NetSession>>,
    mut status_q: Query<
        &mut Text,
        (
            With<LobbyStatusLabel>,
            Without<JoinAddrLabel>,
            Without<HostIpLabel>,
        ),
    >,
    mut addr_q: Query<
        &mut Text,
        (
            With<JoinAddrLabel>,
            Without<LobbyStatusLabel>,
            Without<HostIpLabel>,
        ),
    >,
    mut ip_q: Query<
        &mut Text,
        (
            With<HostIpLabel>,
            Without<LobbyStatusLabel>,
            Without<JoinAddrLabel>,
        ),
    >,
) {
    let status = net
        .as_ref()
        .map(|n| n.status.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| lobby.status.clone());

    if let Ok(mut t) = status_q.single_mut() {
        **t = if status.is_empty() {
            "请选择：创建房间 或 加入房间".into()
        } else {
            status
        };
    }
    if let Ok(mut t) = addr_q.single_mut() {
        **t = format!("加入地址：{}", lobby.join_addr);
    }
    if let Ok(mut t) = ip_q.single_mut() {
        **t = format!(
            "分享给对手：{}",
            lobby
                .host_ips
                .iter()
                .map(|ip| format!("{ip}:{DEFAULT_PORT}"))
                .collect::<Vec<_>>()
                .join("  |  ")
        );
    }
}

fn cleanup_lobby(mut commands: Commands, q: Query<Entity, With<LobbyRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

fn spawn_guest_wait(mut commands: Commands, font: Res<GameFont>, net: Option<Res<NetSession>>) {
    let font_h = font.0.clone();
    let status = net
        .map(|n| n.status.clone())
        .unwrap_or_else(|| "等待主机开始对战…".into());

    commands
        .spawn((GuestWaitRoot, root_node()))
        .with_children(|parent| {
            parent.spawn((
                Text::new("已加入房间"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(36.0),
                    ..default()
                },
                TextColor(ACCENT),
            ));
            parent.spawn((
                LobbyStatusLabel,
                Text::new(status),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(20.0),
                    ..default()
                },
                TextColor(TEXT),
            ));
            parent.spawn((
                Text::new("请等待主机选择词库并开始"),
                TextFont {
                    font: font_h.clone().into(),
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));
            btn_plain(parent, &font_h, "断开返回", LobbyAction::Back);
        });
}

fn poll_guest_wait_net(
    mut commands: Commands,
    mut next: ResMut<NextState<AppState>>,
    mut net: Option<ResMut<NetSession>>,
    mut config: ResMut<SessionConfig>,
    mut lobby: ResMut<LobbyUiState>,
    mut status_q: Query<&mut Text, With<LobbyStatusLabel>>,
) {
    let Some(ref mut session) = net else {
        return;
    };
    while let Some(ev) = session.handle.try_recv() {
        match ev {
            NetEvent::LobbyStatus(s) => {
                session.status = s.clone();
                if let Ok(mut t) = status_q.single_mut() {
                    **t = s;
                }
            }
            NetEvent::Snapshot(snap) => {
                let snap = *snap;
                config.p1_fighter = snap.p1_fighter;
                config.p2_fighter = snap.p2_fighter;
                config.battle.max_hp = snap.max_hp;
                config.battle.input_limit_secs = snap.input_limit.max(3.0);
                // Placeholder core state; authoritative values come from guest_view.
                let placeholder = BattleState::new(
                    &BattleConfig {
                        word_count: 1,
                        ..BattleConfig::default()
                    },
                    &[WordEntry {
                        en: "x".into(),
                        zh: snap.prompt_zh.clone(),
                    }],
                    snap.p1_name.clone(),
                    snap.p2_name.clone(),
                )
                .expect("placeholder");

                session.battle_started = true;
                let speak_en = snap.speak_en.clone();
                commands.insert_resource(ActiveBattle {
                    state: placeholder,
                    ai: None,
                    typed: String::new(),
                    feedback: snap.feedback.clone(),
                    feedback_timer: 0.0,
                    feedback_tone: FeedbackTone::Info,
                    hit_flash: 0.0,
                    last_attacker: None,
                    combo: 0,
                    max_combo: 0,
                    stats_correct: 0,
                    stats_wrong: 0,
                    local_side: Side::P2,
                    net_role: NetRole::Guest,
                    guest_view: Some(snap.clone()),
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
                    p1_energy: snap.p1_energy,
                    p2_energy: snap.p2_energy,
                    energy_max: snap.energy_max.max(1.0),
                    super_mode: snap.super_mode,
                    super_owner: snap.super_owner,
                    super_word: snap.super_word.clone(),
                    super_flash: 0.0,
                    screen_flash: 0.0,
                    word_pool: Vec::new(),
                    input_limit: snap.input_limit.max(3.0),
                    input_timer: snap.input_limit.max(3.0),
                    base_input_limit: snap.input_limit.max(3.0),
                    last_hit_zone: None,
                    guard_ready: false,
                    block_window: None,
                    hitstop: 0.0,
                    pending_hitstop: 0.0,
                    pending_hit_fx: None,
                    pending_super_fx: None,
                    p1_fighter: snap.p1_fighter,
                    p2_fighter: snap.p2_fighter,
                });
                next.set(AppState::InBattle);
            }
            NetEvent::Error(e) => {
                session.status = e.clone();
                if let Ok(mut t) = status_q.single_mut() {
                    **t = e;
                }
            }
            NetEvent::Disconnected => {
                session.status = "主机已断开".into();
                lobby.status = "主机已断开，请重新连接".into();
                lobby.mode = LobbyMode::Joining;
                if let Ok(mut t) = status_q.single_mut() {
                    **t = "主机已断开".into();
                }
                commands.remove_resource::<NetSession>();
                next.set(AppState::Lobby);
                return;
            }
            _ => {}
        }
    }
}

fn guest_wait_back(
    mut next: ResMut<NextState<AppState>>,
    mut commands: Commands,
    net: Option<ResMut<NetSession>>,
    query: Query<(&Interaction, &LobbyAction), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, action) in &query {
        if *interaction == Interaction::Pressed && matches!(action, LobbyAction::Back) {
            if let Some(ref session) = net {
                session.handle.shutdown();
            }
            commands.remove_resource::<NetSession>();
            next.set(AppState::MainMenu);
            return;
        }
    }
}

fn cleanup_guest_wait(mut commands: Commands, q: Query<Entity, With<GuestWaitRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}
