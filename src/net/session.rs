use crate::core::{BattleSnapshot, Side};
use crate::net::protocol::{ClientMsg, HostMsg, PROTOCOL_VERSION};
use crate::net::transport::{FrameReader, ReadStatus, write_msg};
use std::io::{ErrorKind, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetRole {
    /// Offline / single-player.
    Offline,
    Host,
    Guest,
}

/// Events delivered to the Bevy main thread.
#[derive(Debug, Clone)]
pub enum NetEvent {
    /// Peer connected (host side) or connection established (guest side).
    Connected {
        peer_name: String,
    },
    Welcome {
        you_are: Side,
        host_name: String,
    },
    LobbyStatus(String),
    Snapshot(Box<BattleSnapshot>),
    /// Host only: guest submitted a word.
    GuestSubmit(String),
    Error(String),
    Disconnected,
}

/// Commands from Bevy main thread to network thread.
#[derive(Debug, Clone)]
pub enum NetCommand {
    /// Host: send lobby status string to guest.
    SendLobby(String),
    /// Host: push a battle snapshot.
    SendSnapshot(Box<BattleSnapshot>),
    /// Guest: submit a word.
    SubmitWord(String),
    Shutdown,
}

pub struct NetHandle {
    pub role: NetRole,
    /// Wrapped so `NetHandle` is `Sync` and can live in a Bevy `Resource`.
    events: Mutex<Receiver<NetEvent>>,
    commands: Sender<NetCommand>,
    shutdown: Arc<AtomicBool>,
    disconnect_reported: AtomicBool,
}

impl NetHandle {
    pub fn try_recv(&self) -> Option<NetEvent> {
        let Ok(rx) = self.events.lock() else {
            return self.disconnected_once();
        };
        match rx.try_recv() {
            Ok(NetEvent::Disconnected) => {
                self.disconnect_reported.store(true, Ordering::SeqCst);
                Some(NetEvent::Disconnected)
            }
            Ok(e) => Some(e),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => self.disconnected_once(),
        }
    }

    fn disconnected_once(&self) -> Option<NetEvent> {
        (!self.disconnect_reported.swap(true, Ordering::SeqCst)).then_some(NetEvent::Disconnected)
    }

    pub fn send(&self, cmd: NetCommand) {
        let _ = self.commands.send(cmd);
    }

    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = self.commands.send(NetCommand::Shutdown);
    }
}

impl Drop for NetHandle {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = self.commands.send(NetCommand::Shutdown);
    }
}

/// List likely LAN IPv4 addresses for the host UI.
pub fn local_ipv4_addrs() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0")
        && socket.connect("8.8.8.8:80").is_ok()
        && let Ok(addr) = socket.local_addr()
    {
        let ip = addr.ip();
        if !ip.is_loopback() {
            out.push(ip.to_string());
        }
    }
    out.push("127.0.0.1".into());
    out.sort();
    out.dedup();
    out
}

pub fn start_host(host_name: String, port: u16) -> Result<NetHandle, String> {
    let listener =
        TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("无法监听端口 {port}: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("set_nonblocking: {e}"))?;

    let (ev_tx, ev_rx) = mpsc::channel();
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let shutdown = Arc::new(AtomicBool::new(false));
    let flag = shutdown.clone();

    thread::Builder::new()
        .name("pvpe-host".into())
        .spawn(move || host_thread(listener, host_name, ev_tx, cmd_rx, flag))
        .map_err(|e| format!("无法启动主机线程: {e}"))?;

    Ok(NetHandle {
        role: NetRole::Host,
        events: Mutex::new(ev_rx),
        commands: cmd_tx,
        shutdown,
        disconnect_reported: AtomicBool::new(false),
    })
}

pub fn start_guest(addr: String, guest_name: String) -> Result<NetHandle, String> {
    let (ev_tx, ev_rx) = mpsc::channel();
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let shutdown = Arc::new(AtomicBool::new(false));
    let flag = shutdown.clone();

    thread::Builder::new()
        .name("pvpe-guest".into())
        .spawn(move || guest_thread(addr, guest_name, ev_tx, cmd_rx, flag))
        .map_err(|e| format!("无法启动客机线程: {e}"))?;

    Ok(NetHandle {
        role: NetRole::Guest,
        events: Mutex::new(ev_rx),
        commands: cmd_tx,
        shutdown,
        disconnect_reported: AtomicBool::new(false),
    })
}

fn host_thread(
    listener: TcpListener,
    host_name: String,
    ev_tx: Sender<NetEvent>,
    cmd_rx: Receiver<NetCommand>,
    shutdown: Arc<AtomicBool>,
) {
    let mut stream: Option<TcpStream> = None;
    let mut reader = FrameReader::default();

    while !shutdown.load(Ordering::SeqCst) {
        if stream.is_none() {
            match listener.accept() {
                Ok((mut s, _addr)) => {
                    if let Err(e) = s.set_nonblocking(false) {
                        let _ = ev_tx.send(NetEvent::Error(format!("socket error: {e}")));
                        continue;
                    }
                    let _ = s.set_read_timeout(Some(Duration::from_millis(100)));
                    let _ = s.set_write_timeout(Some(Duration::from_secs(5)));

                    let deadline = Instant::now() + Duration::from_secs(3);
                    let mut hello_reader = FrameReader::default();
                    let hello = loop {
                        match hello_reader.poll::<ClientMsg, _>(&mut s) {
                            Ok(ReadStatus::Message(msg)) => break Ok(msg),
                            Ok(ReadStatus::Pending) if Instant::now() < deadline => continue,
                            Ok(ReadStatus::Pending) => break Err("等待 Hello 超时".to_string()),
                            Ok(ReadStatus::Closed) => break Err("连接在 Hello 前关闭".to_string()),
                            Err(e) => break Err(format!("读取 Hello 失败: {e}")),
                        }
                    };

                    match hello {
                        Ok(ClientMsg::Hello { name, version }) => {
                            if version != PROTOCOL_VERSION {
                                let _ = write_msg(
                                    &mut s,
                                    &HostMsg::Error {
                                        message: format!(
                                            "协议版本不匹配 (对方 {version}, 需要 {PROTOCOL_VERSION})"
                                        ),
                                    },
                                );
                                continue;
                            }
                            let _ = write_msg(
                                &mut s,
                                &HostMsg::Welcome {
                                    you_are: Side::P2,
                                    host_name: host_name.clone(),
                                },
                            );
                            let _ = write_msg(
                                &mut s,
                                &HostMsg::Lobby {
                                    status: "已连接，等待主机选词开始…".into(),
                                },
                            );
                            let _ = ev_tx.send(NetEvent::Connected { peer_name: name });
                            reader = hello_reader;
                            stream = Some(s);
                        }
                        Ok(_) => {
                            let _ = write_msg(
                                &mut s,
                                &HostMsg::Error {
                                    message: "请先发送 Hello".into(),
                                },
                            );
                        }
                        Err(e) => {
                            let _ = ev_tx.send(NetEvent::Error(e));
                        }
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(50));
                }
                Err(e) => {
                    let _ = ev_tx.send(NetEvent::Error(format!("accept 失败: {e}")));
                    thread::sleep(Duration::from_millis(200));
                }
            }
        }

        loop {
            match cmd_rx.try_recv() {
                Ok(NetCommand::Shutdown) => {
                    shutdown.store(true, Ordering::SeqCst);
                    break;
                }
                Ok(NetCommand::SendLobby(status)) => {
                    if let Some(ref mut s) = stream
                        && write_msg(s, &HostMsg::Lobby { status }).is_err()
                    {
                        let _ = ev_tx.send(NetEvent::Disconnected);
                        stream = None;
                        reader = FrameReader::default();
                    }
                }
                Ok(NetCommand::SendSnapshot(snap)) => {
                    if let Some(ref mut s) = stream
                        && write_msg(s, &HostMsg::Snapshot(snap)).is_err()
                    {
                        let _ = ev_tx.send(NetEvent::Disconnected);
                        stream = None;
                        reader = FrameReader::default();
                    }
                }
                Ok(NetCommand::SubmitWord(_)) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    shutdown.store(true, Ordering::SeqCst);
                    break;
                }
            }
        }

        if let Some(ref mut s) = stream {
            match reader.poll::<ClientMsg, _>(s) {
                Ok(ReadStatus::Message(ClientMsg::SubmitWord { text })) => {
                    let _ = ev_tx.send(NetEvent::GuestSubmit(text));
                }
                Ok(ReadStatus::Message(ClientMsg::Hello { .. })) => {}
                Ok(ReadStatus::Closed) => {
                    let _ = ev_tx.send(NetEvent::Disconnected);
                    stream = None;
                    reader = FrameReader::default();
                }
                Ok(ReadStatus::Pending) => {}
                Err(_) => {
                    let _ = ev_tx.send(NetEvent::Disconnected);
                    stream = None;
                    reader = FrameReader::default();
                }
            }
        } else {
            thread::sleep(Duration::from_millis(30));
        }
    }

    if let Some(mut s) = stream {
        let _ = write_msg(&mut s, &HostMsg::Disconnected);
        let _ = s.flush();
    }
}

fn guest_thread(
    addr: String,
    guest_name: String,
    ev_tx: Sender<NetEvent>,
    cmd_rx: Receiver<NetCommand>,
    shutdown: Arc<AtomicBool>,
) {
    let mut stream = match TcpStream::connect(&addr) {
        Ok(s) => s,
        Err(e) => {
            let _ = ev_tx.send(NetEvent::Error(format!("连接失败 {addr}: {e}")));
            return;
        }
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let mut reader = FrameReader::default();

    if let Err(e) = write_msg(
        &mut stream,
        &ClientMsg::Hello {
            name: guest_name,
            version: PROTOCOL_VERSION,
        },
    ) {
        let _ = ev_tx.send(NetEvent::Error(format!("发送 Hello 失败: {e}")));
        return;
    }

    while !shutdown.load(Ordering::SeqCst) {
        loop {
            match cmd_rx.try_recv() {
                Ok(NetCommand::Shutdown) => {
                    shutdown.store(true, Ordering::SeqCst);
                    break;
                }
                Ok(NetCommand::SubmitWord(text)) => {
                    if write_msg(&mut stream, &ClientMsg::SubmitWord { text }).is_err() {
                        let _ = ev_tx.send(NetEvent::Disconnected);
                        return;
                    }
                }
                Ok(NetCommand::SendLobby(_)) | Ok(NetCommand::SendSnapshot(_)) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    shutdown.store(true, Ordering::SeqCst);
                    break;
                }
            }
        }

        match reader.poll::<HostMsg, _>(&mut stream) {
            Ok(ReadStatus::Message(HostMsg::Welcome { you_are, host_name })) => {
                let _ = ev_tx.send(NetEvent::Connected {
                    peer_name: host_name.clone(),
                });
                let _ = ev_tx.send(NetEvent::Welcome { you_are, host_name });
            }
            Ok(ReadStatus::Message(HostMsg::Lobby { status })) => {
                let _ = ev_tx.send(NetEvent::LobbyStatus(status));
            }
            Ok(ReadStatus::Message(HostMsg::Snapshot(snap))) => {
                let _ = ev_tx.send(NetEvent::Snapshot(snap));
            }
            Ok(ReadStatus::Message(HostMsg::Error { message })) => {
                let _ = ev_tx.send(NetEvent::Error(message));
            }
            Ok(ReadStatus::Message(HostMsg::Disconnected)) | Ok(ReadStatus::Closed) => {
                let _ = ev_tx.send(NetEvent::Disconnected);
                return;
            }
            Ok(ReadStatus::Pending) => {}
            Err(e) => {
                let _ = ev_tx.send(NetEvent::Error(format!("读取失败: {e}")));
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handle_with_events(events: Receiver<NetEvent>) -> NetHandle {
        let (commands, _command_rx) = mpsc::channel();
        NetHandle {
            role: NetRole::Guest,
            events: Mutex::new(events),
            commands,
            shutdown: Arc::new(AtomicBool::new(false)),
            disconnect_reported: AtomicBool::new(false),
        }
    }

    #[test]
    fn closed_event_channel_reports_disconnect_only_once() {
        let (tx, rx) = mpsc::channel();
        drop(tx);
        let handle = handle_with_events(rx);

        assert!(matches!(handle.try_recv(), Some(NetEvent::Disconnected)));
        assert!(handle.try_recv().is_none());
    }

    #[test]
    fn explicit_disconnect_is_not_repeated_when_channel_closes() {
        let (tx, rx) = mpsc::channel();
        tx.send(NetEvent::Disconnected).unwrap();
        drop(tx);
        let handle = handle_with_events(rx);

        assert!(matches!(handle.try_recv(), Some(NetEvent::Disconnected)));
        assert!(handle.try_recv().is_none());
    }

    fn wait_for(handle: &NetHandle, predicate: impl Fn(&NetEvent) -> bool) -> NetEvent {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Some(event) = handle.try_recv()
                && predicate(&event)
            {
                return event;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for network event"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn host_and_guest_exchange_commands_over_fragment_safe_transport() {
        let probe = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);

        let host = start_host("Host".into(), port).unwrap();
        let guest = start_guest(format!("127.0.0.1:{port}"), "Guest".into()).unwrap();

        wait_for(&host, |event| matches!(event, NetEvent::Connected { .. }));
        wait_for(&guest, |event| matches!(event, NetEvent::Connected { .. }));
        wait_for(&guest, |event| matches!(event, NetEvent::Welcome { .. }));

        host.send(NetCommand::SendLobby("ready".into()));
        let lobby = wait_for(
            &guest,
            |event| matches!(event, NetEvent::LobbyStatus(status) if status == "ready"),
        );
        assert!(matches!(lobby, NetEvent::LobbyStatus(status) if status == "ready"));

        guest.send(NetCommand::SubmitWord("apple".into()));
        let submit = wait_for(&host, |event| matches!(event, NetEvent::GuestSubmit(_)));
        assert!(matches!(submit, NetEvent::GuestSubmit(word) if word == "apple"));

        guest.shutdown();
        host.shutdown();
    }
}
