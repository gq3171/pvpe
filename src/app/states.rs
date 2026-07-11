use bevy::prelude::*;

#[derive(States, Debug, Clone, Copy, Eq, PartialEq, Hash, Default)]
pub enum AppState {
    #[default]
    MainMenu,
    /// Single-player: pick campaign stage.
    StageSelect,
    /// Pick your fighter and the opponent's fighter.
    CharacterSelect,
    WordPackSelect,
    /// List / reload / import word packs.
    WordPackManage,
    /// Multiplayer: create or join room.
    Lobby,
    /// Guest waiting for host to start battle.
    GuestWait,
    InBattle,
    Result,
    /// Browse persisted wrong-book (list / delete / clear).
    WrongBookView,
    /// Drill words from the session wrong-book (learning mode).
    Reinforce,
    /// Pick system TTS voice / timbre.
    VoiceSettings,
    /// Child name / nickname / age (persisted).
    ProfileEdit,
}
