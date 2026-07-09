//! Pure game logic — no Bevy dependency.

pub mod ai;
pub mod battle;
pub mod campaign;
pub mod words;

pub use ai::AiController;
pub use battle::{
    blanks_display, BattleConfig, BattleEvent, BattleSnapshot, BattleState, Side,
};
pub use campaign::{stage_at, stage_count, stages, StageDef};
pub use words::{
    load_word_pack_from_str, load_word_packs_from_dir, WordEntry, WordPack,
};
