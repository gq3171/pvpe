use bevy::prelude::*;

use crate::core::{
    AgeProfile, AiController, BattleConfig, BattleEvent, BattleSnapshot, BattleState,
    CampaignProgress, PlayerProfile, PlayerStats, Side, WordEntry, WrongBook,
};
use crate::net::{NetHandle, NetRole};

#[derive(Resource, Clone)]
pub struct GameFont(pub Handle<Font>);

impl FromWorld for GameFont {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource::<AssetServer>();
        Self(asset_server.load("fonts/GameFont.ttf"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayMode {
    #[default]
    SingleCampaign,
    MultiplayerHost,
    MultiplayerGuest,
    /// Drill only words from the session wrong-book.
    WrongDrill,
}

#[derive(Resource, Debug, Clone)]
pub struct SelectedMode {
    pub play: PlayMode,
}

impl Default for SelectedMode {
    fn default() -> Self {
        Self {
            play: PlayMode::SingleCampaign,
        }
    }
}

#[derive(Resource, Debug, Clone)]
pub struct SessionConfig {
    pub battle: BattleConfig,
    pub pack_index: usize,
    /// Campaign stage index (single-player).
    pub stage_index: usize,
    /// Age / difficulty profile for campaign curve.
    pub age_profile: AgeProfile,
    /// Index into `fighters::roster()` for the local / P1 fighter.
    pub p1_fighter: usize,
    /// Index into `fighters::roster()` for the opponent / P2 fighter.
    pub p2_fighter: usize,
}

impl Default for SessionConfig {
    fn default() -> Self {
        let progress = CampaignProgress::load();
        let profile = progress.profile;
        let stage_index = progress
            .unlocked
            .min(crate::core::STAGE_COUNT.saturating_sub(1));
        let battle = crate::core::stage_at(stage_index, profile)
            .map(|s| s.config)
            .unwrap_or_default();
        Self {
            battle,
            pack_index: 0,
            stage_index,
            age_profile: profile,
            p1_fighter: 0, // 银甲骑士
            p2_fighter: 1, // 黑甲骑士
        }
    }
}

/// Persisted child profile (name / nickname / age).
#[derive(Resource, Clone)]
pub struct SessionProfile(pub PlayerProfile);

impl Default for SessionProfile {
    fn default() -> Self {
        Self(PlayerProfile::load())
    }
}

/// Persisted aggregate learning statistics.
#[derive(Resource, Clone)]
pub struct SessionStats(pub PlayerStats);

impl Default for SessionStats {
    fn default() -> Self {
        Self(PlayerStats::load())
    }
}

impl SessionStats {
    pub fn record_match(&mut self, won: bool, correct: u32, wrong: u32, max_combo: u32) {
        self.0.record_match(won, correct, wrong, max_combo);
        if let Err(err) = self.0.save() {
            eprintln!("{err}");
        }
    }
}

impl SessionProfile {
    pub fn persist(&mut self) {
        self.0.sanitize();
        self.0.save();
    }
}

/// Persisted campaign unlock + difficulty (Bevy resource wrapper).
#[derive(Resource, Clone)]
pub struct SessionCampaign(pub CampaignProgress);

impl Default for SessionCampaign {
    fn default() -> Self {
        Self(CampaignProgress::load())
    }
}

impl SessionCampaign {
    pub fn on_stage_cleared(&mut self, index: usize) {
        self.0.on_stage_cleared(index);
    }

    pub fn set_profile(&mut self, profile: AgeProfile) {
        self.0.set_profile(profile);
    }
}

#[derive(Resource, Debug, Clone)]
pub struct WordPackLibrary {
    pub packs: Vec<crate::core::WordPack>,
}

/// Active multiplayer session (host or guest thread handle).
#[derive(Resource)]
pub struct NetSession {
    pub handle: NetHandle,
    pub peer_name: String,
    pub status: String,
    /// Guest: waiting for first snapshot.
    pub battle_started: bool,
}

/// Visual tone for battle feedback line (correct / wrong / info).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FeedbackTone {
    #[default]
    Neutral,
    Correct,
    Wrong,
    Info,
}

#[derive(Resource)]
pub struct ActiveBattle {
    pub state: BattleState,
    pub ai: Option<AiController>,
    pub typed: String,
    pub feedback: String,
    pub feedback_timer: f32,
    pub feedback_tone: FeedbackTone,
    pub hit_flash: f32,
    pub last_attacker: Option<Side>,
    /// Consecutive correct answers by the current attacker (resets on wrong).
    pub combo: u32,
    pub max_combo: u32,
    pub stats_correct: u32,
    pub stats_wrong: u32,
    /// Who may type on this machine.
    pub local_side: Side,
    pub net_role: NetRole,
    /// Guest keeps a public snapshot; host uses full `state` as authority.
    pub guest_view: Option<BattleSnapshot>,
    /// Pose flash timers (seconds remaining).
    pub p1_pose_timer: f32,
    pub p2_pose_timer: f32,
    pub p1_pose: FighterPose,
    pub p2_pose: FighterPose,
    /// Pulse when local player's turn starts.
    pub turn_pulse: f32,
    pub last_turn: Option<Side>,
    /// English word for the current prompt (TTS; not shown as text answer).
    pub speak_en: String,
    /// Last auto-spoken word (avoid repeat on same prompt).
    pub auto_spoken: String,
    /// When `Some`, battle is over and we wait before opening the result screen
    /// (lets win pose / KO sfx play; avoids instant skip).
    pub finish_delay: Option<f32>,
    /// Set once when the result transition is queued (prevent re-entry spam).
    pub result_queued: bool,
    /// Super meters 0..energy_max — both fighters build energy.
    pub p1_energy: f32,
    pub p2_energy: f32,
    pub energy_max: f32,
    /// Super challenge active: type a long / sticky wrong word for 超必杀.
    pub super_mode: bool,
    /// Who is casting the super (must match input / AI).
    pub super_owner: Option<Side>,
    pub super_word: Option<WordEntry>,
    /// Full-screen “燃” flash / super intensity (seconds).
    pub super_flash: f32,
    pub screen_flash: f32,
    /// Pool for picking long super words (from current pack).
    pub word_pool: Vec<WordEntry>,
    /// Countdown while the local player may type (seconds remaining).
    pub input_timer: f32,
    /// Full duration for the *current* urgency bar (may be short during block).
    pub input_limit: f32,
    /// Stage/default limit — never permanently shortened by block windows.
    pub base_input_limit: f32,
    /// Last hit zone used (drives energy gain + VFX flavor).
    pub last_hit_zone: Option<HitZone>,
    /// Successful guard: next damage taken is greatly reduced.
    pub guard_ready: bool,
    /// Interactive block window while the opponent winds up.
    pub block_window: Option<BlockWindow>,
    /// Arcade hitstop: freeze combat systems while > 0 (seconds).
    pub hitstop: f32,
    /// Applied when the stage strike actually connects (not on keypress).
    pub pending_hitstop: f32,
    /// Queued hit VFX for the stage (consumed by stage systems).
    pub pending_hit_fx: Option<HitFxRequest>,
    /// Character super full-screen FX (unique per fighter).
    pub pending_super_fx: Option<SuperFxRequest>,
    /// Selected roster indices (copied from SessionConfig at battle start).
    pub p1_fighter: usize,
    pub p2_fighter: usize,
}

/// Full-screen / multi-particle super presentation.
#[derive(Debug, Clone, Copy)]
pub struct SuperFxRequest {
    pub kind: crate::app::fighters::SuperKind,
    pub owner: crate::core::Side,
}

/// Visual impact burst requested by combat logic.
#[derive(Debug, Clone, Copy)]
pub struct HitFxRequest {
    pub kind: HitFxKind,
    /// Fallback world X (struck home). Overridden by contact X when waiting for strike.
    pub world_x: f32,
    /// If true, stage holds the FX until the fighter's strike actually connects.
    pub wait_for_contact: bool,
    /// Visual recipe (varies per hit so impacts don't look identical).
    pub style: HitFxStyle,
    /// Color recipe index (0..n).
    pub palette: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitFxKind {
    Light,
    Heavy,
    Super,
    Guard,
}

/// Distinct geometric layouts for impact sparks (procedural, no extra assets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitFxStyle {
    /// Center discs + cross.
    CrossBurst,
    /// Expanding concentric rings.
    ShockRing,
    /// Diagonal slash bars.
    Slash,
    /// Many small dots flying outward.
    Scatter,
    /// Tall vertical pillar + core.
    Pillar,
    /// Multi-ray star.
    Star,
    /// Soft cyan ripples (guard).
    GuardRipple,
}

/// Logical strike zones — art is still whole-body sprites; zones are gameplay + VFX labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitZone {
    /// 下段 — safer, less energy
    Low,
    /// 中段 — standard
    Mid,
    /// 上段 — more energy
    High,
    /// 要害 — max energy / super feel
    WeakPoint,
}

impl HitZone {
    pub fn label(self) -> &'static str {
        match self {
            HitZone::Low => "下段",
            HitZone::Mid => "中段",
            HitZone::High => "上段",
            HitZone::WeakPoint => "要害",
        }
    }

    pub fn energy_mult(self) -> f32 {
        match self {
            HitZone::Low => 0.65,
            HitZone::Mid => 1.0,
            HitZone::High => 1.4,
            HitZone::WeakPoint => 1.85,
        }
    }

    /// Map combo depth → zone (no extra sprites needed).
    pub fn from_combo(combo: u32) -> Self {
        match combo {
            0 | 1 => HitZone::Low,
            2 | 3 => HitZone::Mid,
            4 | 5 => HitZone::High,
            _ => HitZone::WeakPoint,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BlockWindow {
    pub word: WordEntry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FighterPose {
    #[default]
    Idle,
    Attack,
    Hurt,
    Win,
    Lose,
    /// Ultra special / 超必杀.
    Super,
    /// Successful guard pose (reuse hurt frames tinted).
    Guard,
}

impl ActiveBattle {
    /// Build the complete host-authoritative LAN view. Keep protocol assembly
    /// here so every send site includes the same presentation state.
    pub fn network_snapshot(&self, events: &[BattleEvent]) -> BattleSnapshot {
        let mut snapshot = self.state.snapshot_with_events(&self.feedback, events);
        snapshot.p1_fighter = self.p1_fighter;
        snapshot.p2_fighter = self.p2_fighter;
        snapshot.p1_energy = self.p1_energy;
        snapshot.p2_energy = self.p2_energy;
        snapshot.energy_max = self.energy_max;
        snapshot.super_mode = self.super_mode;
        snapshot.super_owner = self.super_owner;
        snapshot.super_word = self.super_word.clone();
        snapshot.input_limit = self.input_limit;
        if self.super_mode
            && let Some(word) = self.super_word.as_ref()
        {
            snapshot.prompt_zh = word.zh.clone();
            snapshot.blank_len = word.en.chars().count();
            snapshot.speak_en = word.en.clone();
        }
        snapshot
    }

    /// Refresh `speak_en` from authoritative state / guest snapshot / super word.
    pub fn sync_speak_word(&mut self) {
        if self.super_mode
            && let Some(ref w) = self.super_word
        {
            self.speak_en = w.en.clone();
            return;
        }
        if let Some(ref v) = self.guest_view {
            self.speak_en = v.speak_en.clone();
        } else {
            self.speak_en = self.state.current_answer().unwrap_or("").to_string();
        }
    }

    pub fn can_type(&self) -> bool {
        if self.is_finished() {
            return false;
        }
        if self.super_mode {
            // Only the super caster types (player); AI supers resolve automatically.
            return self.super_owner == Some(self.local_side);
        }
        // Block mini-game: type while opponent is winding up.
        if self.block_window.is_some() {
            return true;
        }
        match self.net_role {
            NetRole::Offline => self.state.turn == self.local_side,
            NetRole::Host | NetRole::Guest => self.current_turn() == self.local_side,
        }
    }

    pub fn in_block_window(&self) -> bool {
        self.block_window.is_some() && !self.super_mode
    }

    pub fn energy_of(&self, side: Side) -> f32 {
        match side {
            Side::P1 => self.p1_energy,
            Side::P2 => self.p2_energy,
        }
    }

    pub fn add_energy(&mut self, side: Side, amount: f32) {
        if self.super_mode {
            return;
        }
        match side {
            Side::P1 => self.p1_energy = (self.p1_energy + amount).clamp(0.0, self.energy_max),
            Side::P2 => self.p2_energy = (self.p2_energy + amount).clamp(0.0, self.energy_max),
        }
    }

    pub fn set_energy(&mut self, side: Side, value: f32) {
        let v = value.clamp(0.0, self.energy_max);
        match side {
            Side::P1 => self.p1_energy = v,
            Side::P2 => self.p2_energy = v,
        }
    }

    pub fn energy_full(&self, side: Side) -> bool {
        self.energy_of(side) >= self.energy_max - 0.01
    }

    pub fn current_turn(&self) -> Side {
        if let Some(ref v) = self.guest_view {
            v.turn
        } else {
            self.state.turn
        }
    }

    pub fn is_finished(&self) -> bool {
        if let Some(ref v) = self.guest_view {
            v.is_finished()
        } else {
            self.state.is_finished()
        }
    }

    pub fn winner(&self) -> Option<Side> {
        if let Some(ref v) = self.guest_view {
            v.finished
        } else {
            self.state.winner()
        }
    }

    pub fn set_pose(&mut self, side: Side, pose: FighterPose, secs: f32) {
        match side {
            Side::P1 => {
                self.p1_pose = pose;
                self.p1_pose_timer = secs;
            }
            Side::P2 => {
                self.p2_pose = pose;
                self.p2_pose_timer = secs;
            }
        }
    }

    /// Pick a long / frequently-missed word for the super challenge.
    pub fn arm_super(&mut self, owner: Side, wrong_book: &crate::core::WrongBook) {
        let word = pick_super_word(wrong_book, &self.word_pool);
        self.super_mode = true;
        self.super_owner = Some(owner);
        self.super_word = Some(word.clone());
        self.speak_en = word.en.clone();
        self.auto_spoken.clear();
        self.typed.clear();
        self.set_energy(owner, self.energy_max);
        let who = match owner {
            Side::P1 => "小朋友",
            Side::P2 => "电脑",
        };
        self.feedback = format!("超必杀！{who}咏唱「{}」！", word.zh);
        self.feedback_tone = FeedbackTone::Info;
        self.feedback_timer = 4.0;
        // Super words are longer — extra time without permanently changing the stage limit.
        let super_limit = (self.base_input_limit.max(3.0) + 5.0).min(22.0);
        self.input_limit = super_limit;
        self.input_timer = super_limit;
    }

    pub fn clear_super(&mut self) {
        self.super_mode = false;
        self.super_owner = None;
        self.super_word = None;
        // Restore normal stage countdown after super ends.
        self.input_limit = self.base_input_limit.max(3.0);
    }

    /// Restart the input urgency countdown (call on new turn / new prompt / super arm).
    pub fn reset_input_timer(&mut self) {
        // Always restore base limit so a prior grapple/block window cannot speed up later turns.
        self.input_limit = self.base_input_limit.max(3.0);
        self.input_timer = self.input_limit;
    }

    /// Open a short block challenge while the foe prepares an attack.
    pub fn open_block_window(&mut self, windup_secs: f32) {
        if self.super_mode || self.is_finished() {
            return;
        }
        let word = pick_block_word(&self.word_pool);
        let limit = windup_secs.clamp(2.0, 4.5);
        self.block_window = Some(BlockWindow { word: word.clone() });
        self.typed.clear();
        self.speak_en = word.en.clone();
        self.auto_spoken.clear();
        self.feedback = format!("格挡！在对方出招前拼出「{}」({})！", word.zh, word.en);
        self.feedback_tone = FeedbackTone::Info;
        self.feedback_timer = limit;
        // Temporary short bar only — base_input_limit is left intact.
        self.input_limit = limit;
        self.input_timer = limit;
    }

    pub fn clear_block_window(&mut self) {
        self.block_window = None;
        // Restore stage limit immediately so the next normal turn is not stuck on 2–4s.
        self.input_limit = self.base_input_limit.max(3.0);
    }
}

fn pick_block_word(pool: &[WordEntry]) -> WordEntry {
    // Prefer short words (easy guard for kids under pressure).
    let mut short: Vec<_> = pool
        .iter()
        .filter(|w| {
            let n = w.en.chars().count();
            (2..=4).contains(&n)
        })
        .cloned()
        .collect();
    if short.is_empty() {
        return WordEntry {
            en: "go".into(),
            zh: "走".into(),
        };
    }
    let i = (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0) as usize)
        % short.len();
    short.swap_remove(i)
}

fn pick_super_word(book: &crate::core::WrongBook, pool: &[WordEntry]) -> WordEntry {
    // 1) Sticky wrong words (longest first, then most misses).
    if !book.entries.is_empty() {
        let mut entries = book.entries.clone();
        entries.sort_by(|a, b| {
            b.en.chars()
                .count()
                .cmp(&a.en.chars().count())
                .then(b.times.cmp(&a.times))
        });
        if let Some(e) = entries.into_iter().next() {
            return WordEntry { en: e.en, zh: e.zh };
        }
    }
    // 2) Longest from pack pool.
    let mut pool = pool.to_vec();
    pool.sort_by_key(|word| std::cmp::Reverse(word.en.chars().count()));
    if let Some(w) = pool.into_iter().find(|w| w.en.chars().count() >= 5) {
        return w;
    }
    // 3) Fallback challenge words.
    WordEntry {
        en: "butterfly".into(),
        zh: "蝴蝶".into(),
    }
}

#[derive(Resource, Debug, Clone)]
pub struct MatchOutcome {
    pub winner_name: String,
    pub p1_name: String,
    pub p2_name: String,
    pub p1_hp: i32,
    pub p2_hp: i32,
    /// If single-player campaign and player won, suggest next stage.
    pub next_stage: Option<usize>,
    pub stage_cleared: Option<String>,
    pub correct_count: u32,
    pub wrong_count: u32,
    pub max_combo: u32,
    pub wrong_book_count: usize,
}

/// Bevy wrapper for session wrong-book (persisted to disk).
#[derive(Resource, Clone)]
pub struct SessionWrongBook(pub WrongBook);

impl Default for SessionWrongBook {
    fn default() -> Self {
        Self::load_from_disk()
    }
}

impl SessionWrongBook {
    pub fn load_from_disk() -> Self {
        let path = crate::core::wrong_book_path();
        Self(WrongBook::load_from_path(&path))
    }

    /// Write current book to the user data path.
    pub fn persist(&self) {
        let path = crate::core::wrong_book_path();
        if let Err(err) = self.0.save_to_path(&path) {
            eprintln!("{err}");
        }
    }

    pub fn record(&mut self, en: &str, zh: &str) {
        self.0.record(en, zh);
        self.persist();
    }

    pub fn purge(&mut self, en: &str) {
        self.0.purge(en);
        self.persist();
    }

    pub fn mark_correct(&mut self, en: &str) -> bool {
        let cleared = self.0.mark_correct(en);
        self.persist();
        cleared
    }

    pub fn remove_at(&mut self, index: usize) -> bool {
        let ok = self.0.remove_at(index);
        if ok {
            self.persist();
        }
        ok
    }

    pub fn clear_all(&mut self) {
        self.0.clear_all();
        self.persist();
    }
}
