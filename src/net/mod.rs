//! LAN multiplayer: host-authoritative TCP, no central server.

pub mod protocol;
pub mod session;
pub mod transport;

pub use protocol::{ClientMsg, HostMsg, DEFAULT_PORT, PROTOCOL_VERSION};
pub use session::{
    local_ipv4_addrs, start_guest, start_host, NetCommand, NetEvent, NetHandle, NetRole,
};
