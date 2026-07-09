use bevy::prelude::*;

use crate::app::resources::{GameFont, NetSession, PlayMode, SelectedMode};
use crate::app::states::AppState;
use crate::app::theme::{
    ACCENT, BG_DARK, BG_PANEL, BUTTON, BUTTON_HOVER, TEXT, TEXT_DIM, menu_button_node, root_node,
};
use crate::net::{local_ipv4_addrs, start_guest, start_host, NetEvent, DEFAULT_PORT};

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
    Host,
    Join,
    StartHost,
    Connect,
    AddrLeft,
    AddrRight,
    CharDel,
    // digit/dot helpers via special buttons is clunky — use keyboard for join addr
    Back,
    /// Host: after peer connected, go pick words.
    HostPickWords,
}

#[derive(Component)]
struct GuestWaitRoot;

fn spawn_lobby(mut commands: Commands, font: Res<GameFont>, mut lobby: ResMut<LobbyUiState>) {
    *lobby = LobbyUiState::default();
    let font_h = font.0.clone();

    commands
        .spawn((LobbyRoot, root_node(), BackgroundColor(BG_DARK)))
        .with_children(|parent| {
            parent.spawn((
                Text::new("双人对决 · 局域网"),
                TextFont {
                    font: font_h.clone(),
                    font_size: 36.0,
                    ..default()
                },
                TextColor(ACCENT),
            ));
            parent.spawn((
                Text::new("无需服务器，一方创建房间，另一方输入 IP 加入"),
                TextFont {
                    font: font_h.clone(),
                    font_size: 16.0,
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
                        min_width: Val::Px(420.0),
                        ..default()
                    },
                    BackgroundColor(BG_PANEL),
                    BorderColor(ACCENT),
                ))
                .with_children(|panel| {
                    panel.spawn((
                        LobbyStatusLabel,
                        Text::new("请选择：创建房间 或 加入房间"),
                        TextFont {
                            font: font_h.clone(),
                            font_size: 18.0,
                            ..default()
                        },
                        TextColor(TEXT),
                    ));
                    panel.spawn((
                        HostIpLabel,
                        Text::new(""),
                        TextFont {
                            font: font_h.clone(),
                            font_size: 16.0,
                            ..default()
                        },
                        TextColor(TEXT_DIM),
                    ));
                    panel.spawn((
                        JoinAddrLabel,
                        Text::new(format!("加入地址：{}", lobby.join_addr)),
                        TextFont {
                            font: font_h.clone(),
                            font_size: 18.0,
                            ..default()
                        },
                        TextColor(TEXT),
                    ));
                });

            btn(parent, &font_h, "创建房间（主机）", LobbyAction::Host);
            btn(parent, &font_h, "开始监听", LobbyAction::StartHost);
            btn(parent, &font_h, "加入房间（客机）", LobbyAction::Join);
            btn(parent, &font_h, "连接主机", LobbyAction::Connect);
            btn(parent, &font_h, "主机：选词开打", LobbyAction::HostPickWords);
            btn(parent, &font_h, "返回", LobbyAction::Back);

            parent.spawn((
                Text::new("加入时用键盘输入 IP:端口（Backspace 删除）"),
                TextFont {
                    font: font_h.clone(),
                    font_size: 14.0,
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));
        });
}

fn btn(parent: &mut ChildBuilder, font: &Handle<Font>, label: &str, action: LobbyAction) {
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
                    font_size: 20.0,
                    ..default()
                },
                TextColor(TEXT),
            ));
        });
}

fn lobby_button_colors(
    mut query: Query<(&Interaction, &mut BackgroundColor), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, mut color) in &mut query {
        *color = match *interaction {
            Interaction::Hovered | Interaction::Pressed => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(BUTTON),
        };
    }
}

fn handle_lobby_actions(
    mut next: ResMut<NextState<AppState>>,
    mut mode: ResMut<SelectedMode>,
    mut lobby: ResMut<LobbyUiState>,
    mut commands: Commands,
    net: Option<ResMut<NetSession>>,
    keys: Res<ButtonInput<KeyCode>>,
    query: Query<(&Interaction, &LobbyAction), (Changed<Interaction>, With<Button>)>,
) {
    // Keyboard for join address editing when joining
    if lobby.mode == LobbyMode::Joining || lobby.mode == LobbyMode::Choose {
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
                lobby.mode = LobbyMode::Hosting;
                lobby.host_ips = local_ipv4_addrs();
                lobby.status = format!(
                    "将监听端口 {DEFAULT_PORT}。本机 IP：{}",
                    lobby.host_ips.join(", ")
                );
            }
            LobbyAction::StartHost => {
                if net.is_some() {
                    lobby.status = "已经在监听中".into();
                    continue;
                }
                match start_host("主机".into(), DEFAULT_PORT) {
                    Ok(handle) => {
                        mode.play = PlayMode::MultiplayerHost;
                        commands.insert_resource(NetSession {
                            handle,
                            peer_name: String::new(),
                            status: format!("等待对手连接… 端口 {DEFAULT_PORT}"),
                            battle_started: false,
                        });
                        lobby.mode = LobbyMode::Hosting;
                        lobby.status = format!(
                            "监听中。请对手输入：{}:{DEFAULT_PORT}",
                            lobby.host_ips.first().cloned().unwrap_or_else(|| "127.0.0.1".into())
                        );
                    }
                    Err(e) => lobby.status = e,
                }
            }
            LobbyAction::Join => {
                lobby.mode = LobbyMode::Joining;
                lobby.status = "输入主机 IP:端口，然后点「连接主机」".into();
            }
            LobbyAction::Connect => {
                if net.is_some() {
                    lobby.status = "已在连接中".into();
                    continue;
                }
                let addr = lobby.join_addr.trim().to_string();
                match start_guest(addr.clone(), "客机".into()) {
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
            LobbyAction::HostPickWords => {
                let ready = net.as_ref().map(|n| !n.peer_name.is_empty()).unwrap_or(false);
                if ready {
                    mode.play = PlayMode::MultiplayerHost;
                    next.set(AppState::WordPackSelect);
                } else {
                    lobby.status = "需要先有对手连入，才能选词开打".into();
                }
            }
            LobbyAction::AddrLeft | LobbyAction::AddrRight | LobbyAction::CharDel => {}
        }
    }
}

fn poll_lobby_net(
    mut lobby: ResMut<LobbyUiState>,
    mut next: ResMut<NextState<AppState>>,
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
                if session.handle.role == crate::net::NetRole::Guest {
                    next.set(AppState::GuestWait);
                }
            }
            NetEvent::Welcome { host_name, .. } => {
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
                lobby.status = "连接已断开".into();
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
    mut status_q: Query<&mut Text, (With<LobbyStatusLabel>, Without<JoinAddrLabel>, Without<HostIpLabel>)>,
    mut addr_q: Query<&mut Text, (With<JoinAddrLabel>, Without<LobbyStatusLabel>, Without<HostIpLabel>)>,
    mut ip_q: Query<&mut Text, (With<HostIpLabel>, Without<LobbyStatusLabel>, Without<JoinAddrLabel>)>,
) {
    let status = net
        .as_ref()
        .map(|n| n.status.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| lobby.status.clone());

    if let Ok(mut t) = status_q.get_single_mut() {
        **t = if status.is_empty() {
            "请选择：创建房间 或 加入房间".into()
        } else {
            status
        };
    }
    if let Ok(mut t) = addr_q.get_single_mut() {
        **t = format!("加入地址：{}", lobby.join_addr);
    }
    if let Ok(mut t) = ip_q.get_single_mut() {
        **t = format!(
            "本机可分享：{}",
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
        commands.entity(e).despawn_recursive();
    }
}

fn spawn_guest_wait(mut commands: Commands, font: Res<GameFont>, net: Option<Res<NetSession>>) {
    let font_h = font.0.clone();
    let status = net
        .map(|n| n.status.clone())
        .unwrap_or_else(|| "等待主机开始对战…".into());

    commands
        .spawn((GuestWaitRoot, root_node(), BackgroundColor(BG_DARK)))
        .with_children(|parent| {
            parent.spawn((
                Text::new("已加入房间"),
                TextFont {
                    font: font_h.clone(),
                    font_size: 36.0,
                    ..default()
                },
                TextColor(ACCENT),
            ));
            parent.spawn((
                LobbyStatusLabel,
                Text::new(status),
                TextFont {
                    font: font_h.clone(),
                    font_size: 20.0,
                    ..default()
                },
                TextColor(TEXT),
            ));
            parent.spawn((
                Text::new("请等待主机选择词库并开始"),
                TextFont {
                    font: font_h.clone(),
                    font_size: 16.0,
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));
            btn(parent, &font_h, "断开返回", LobbyAction::Back);
        });
}

fn poll_guest_wait_net(
    mut commands: Commands,
    mut next: ResMut<NextState<AppState>>,
    mut net: Option<ResMut<NetSession>>,
    mut status_q: Query<&mut Text, With<LobbyStatusLabel>>,
) {
    let Some(ref mut session) = net else {
        return;
    };
    while let Some(ev) = session.handle.try_recv() {
        match ev {
            NetEvent::LobbyStatus(s) => {
                session.status = s.clone();
                if let Ok(mut t) = status_q.get_single_mut() {
                    **t = s;
                }
            }
            NetEvent::Snapshot(snap) => {
                // First snapshot starts the battle for guest.
                use crate::app::resources::ActiveBattle;
                use crate::core::{BattleConfig, BattleState, WordEntry};
                use crate::net::NetRole;

                // Placeholder state; UI reads guest_view.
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
                commands.insert_resource(ActiveBattle {
                    state: placeholder,
                    ai: None,
                    typed: String::new(),
                    feedback: snap.feedback.clone(),
                    feedback_timer: 0.0,
                    hit_flash: 0.0,
                    last_attacker: None,
                    local_side: crate::core::Side::P2,
                    net_role: NetRole::Guest,
                    guest_view: Some(snap),
                });
                next.set(AppState::InBattle);
            }
            NetEvent::Error(e) => {
                session.status = e.clone();
                if let Ok(mut t) = status_q.get_single_mut() {
                    **t = e;
                }
            }
            NetEvent::Disconnected => {
                session.status = "主机已断开".into();
                if let Ok(mut t) = status_q.get_single_mut() {
                    **t = "主机已断开".into();
                }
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
        commands.entity(e).despawn_recursive();
    }
}
