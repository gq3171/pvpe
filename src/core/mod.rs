//! Pure game logic — no Bevy dependency.

pub mod ai;
pub mod battle;
pub mod campaign;
pub mod profile;
pub mod progress;
pub mod stats;
pub mod user_data;
pub mod words;
pub mod wrong_book;

pub use ai::AiController;
pub use battle::{
    BattleConfig, BattleEvent, BattleSnapshot, BattleState, Side, blanks_display, normalize_input,
};
pub use campaign::{
    AgeProfile, STAGE_COUNT, available_unique_word_count, prepare_battle_words, stage_at,
    stage_count,
};
pub use profile::PlayerProfile;
pub use progress::CampaignProgress;
pub use stats::PlayerStats;
pub use user_data::{
    ensure_imported_wordpacks_dir, imported_wordpacks_dir, wordpack_search_dirs, wrong_book_path,
};
pub use words::{
    WordEntry, WordPack, import_word_pack_file, load_word_pack_from_str, load_word_packs_from_dirs,
};
pub use wrong_book::WrongBook;
