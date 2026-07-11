//! LAN multiplayer: host-authoritative TCP, no central server.

pub mod protocol;
pub mod session;
pub mod transport;

pub use protocol::DEFAULT_PORT;
pub use session::{
    NetCommand, NetEvent, NetHandle, NetRole, local_ipv4_addrs, start_guest, start_host,
};
