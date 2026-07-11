use crate::core::{BattleSnapshot, Side};
use serde::{Deserialize, Serialize};

/// Version 2 adds structured battle events and presentation state to snapshots.
pub const PROTOCOL_VERSION: u32 = 2;
pub const DEFAULT_PORT: u16 = 7600;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClientMsg {
    Hello {
        name: String,
        version: u32,
    },
    /// Guest submits a word on their turn.
    SubmitWord {
        text: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum HostMsg {
    Welcome {
        you_are: Side,
        host_name: String,
    },
    /// Host is still picking word pack / waiting to start.
    Lobby {
        status: String,
    },
    /// Full host-authoritative battle snapshot. The English spelling is carried
    /// for the offline learning/TTS experience; this is a friendly LAN protocol,
    /// not an anti-cheat boundary.
    Snapshot(Box<BattleSnapshot>),
    Error {
        message: String,
    },
    Disconnected,
}
