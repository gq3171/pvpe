use bevy::prelude::*;

#[derive(States, Debug, Clone, Copy, Eq, PartialEq, Hash, Default)]
pub enum AppState {
    #[default]
    MainMenu,
    /// Single-player: pick campaign stage.
    StageSelect,
    WordPackSelect,
    /// Multiplayer: create or join room.
    Lobby,
    /// Guest waiting for host to start battle.
    GuestWait,
    InBattle,
    Result,
}
