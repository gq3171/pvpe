use crate::core::{BattleSnapshot, Side};
use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;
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
    /// Full public battle snapshot (no English answers).
    Snapshot(BattleSnapshot),
    Error {
        message: String,
    },
    Disconnected,
}
