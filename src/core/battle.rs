use crate::core::words::WordEntry;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    P1,
    P2,
}

impl Side {
    pub fn opponent(self) -> Self {
        match self {
            Side::P1 => Side::P2,
            Side::P2 => Side::P1,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Side::P1 => "P1",
            Side::P2 => "P2",
        }
    }
}

#[derive(Debug, Clone)]
pub struct BattleConfig {
    pub max_hp: i32,
    pub damage: i32,
    pub word_count: usize,
    /// AI think time in milliseconds (single-player).
    pub ai_delay_ms: u64,
    /// Chance the AI answers correctly (0.0–1.0). Kids-friendly default is not 100%.
    pub ai_accuracy: f32,
    /// Max consecutive correct answers the AI may keep before forced hand-off.
    /// `1` = AI hits once then always returns the turn (recommended for children).
    pub ai_max_chain: u32,
    /// Damage the AI deals (can be lower than player damage for mercy).
    pub ai_damage: i32,
    /// Seconds the player has to type each word (urgency countdown).
    pub input_limit_secs: f32,
}

impl Default for BattleConfig {
    fn default() -> Self {
        Self {
            max_hp: 120,
            damage: 16,
            word_count: 8,
            ai_delay_ms: 1200,
            ai_accuracy: 0.55,
            ai_max_chain: 1,
            ai_damage: 12,
            input_limit_secs: 12.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BattlePhase {
    AwaitingInput,
    Finished { winner: Side },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(dead_code)] // fields reserved for UI / net sync consumers
pub enum BattleEvent {
    /// A new prompt is active for `side`.
    NewPrompt {
        side: Side,
        zh: String,
        blank_len: usize,
    },
    Correct {
        attacker: Side,
        damage: i32,
        target_hp: i32,
    },
    Wrong {
        failed: Side,
        /// Failed prompt (for offline wrong-book; never put into guest-facing text).
        en: String,
        zh: String,
    },
    Finished {
        winner: Side,
    },
    /// Presentation-layer super result, synchronized to a LAN guest.
    Super {
        attacker: Side,
        correct: bool,
        damage: i32,
        target_hp: i32,
        en: String,
        zh: String,
        finished: bool,
    },
}

#[derive(Debug, Clone)]
pub struct BattleState {
    pub p1_hp: i32,
    pub p2_hp: i32,
    pub max_hp: i32,
    pub damage: i32,
    /// Damage applied when the attacker is P2 (AI / guest). Defaults to `damage`.
    pub p2_damage: i32,
    pub turn: Side,
    pub deck: VecDeque<WordEntry>,
    pub current: Option<WordEntry>,
    pub phase: BattlePhase,
    pub p1_name: String,
    pub p2_name: String,
    /// Words remaining in deck (not counting current).
    pub words_in_deck: usize,
}

impl BattleState {
    /// Build a battle from a full word list. Shuffles and takes up to `config.word_count`.
    pub fn new(
        config: &BattleConfig,
        words: &[WordEntry],
        p1_name: impl Into<String>,
        p2_name: impl Into<String>,
    ) -> Result<Self, String> {
        if words.is_empty() {
            return Err("词表为空".into());
        }
        let mut pool: Vec<WordEntry> = words.to_vec();
        let mut seen = std::collections::HashSet::new();
        pool.retain(|word| seen.insert(normalize_input(&word.en)));
        let n = config.word_count.max(1).min(pool.len());
        let mut rng = rand::thread_rng();
        pool.shuffle(&mut rng);
        pool.truncate(n);

        let mut deck: VecDeque<WordEntry> = pool.into();
        let current = deck.pop_front();
        let words_in_deck = deck.len();

        let Some(current) = current else {
            return Err("无法抽取单词".into());
        };

        Ok(Self {
            p1_hp: config.max_hp,
            p2_hp: config.max_hp,
            max_hp: config.max_hp,
            damage: config.damage.max(1),
            p2_damage: config.ai_damage.max(1),
            turn: Side::P1,
            deck,
            current: Some(current),
            phase: BattlePhase::AwaitingInput,
            p1_name: p1_name.into(),
            p2_name: p2_name.into(),
            words_in_deck,
        })
    }

    fn attack_damage(&self, attacker: Side) -> i32 {
        match attacker {
            Side::P1 => self.damage,
            Side::P2 => self.p2_damage,
        }
    }

    /// Hand the turn to the opponent without resolving a word (AI one-shot rule).
    pub fn yield_turn(&mut self) {
        if self.is_finished() {
            return;
        }
        self.turn = self.turn.opponent();
    }

    pub fn is_finished(&self) -> bool {
        matches!(self.phase, BattlePhase::Finished { .. })
    }

    pub fn winner(&self) -> Option<Side> {
        match self.phase {
            BattlePhase::Finished { winner } => Some(winner),
            _ => None,
        }
    }

    pub fn hp(&self, side: Side) -> i32 {
        match side {
            Side::P1 => self.p1_hp,
            Side::P2 => self.p2_hp,
        }
    }

    fn set_hp(&mut self, side: Side, value: i32) {
        match side {
            Side::P1 => self.p1_hp = value,
            Side::P2 => self.p2_hp = value,
        }
    }

    pub fn prompt_zh(&self) -> Option<&str> {
        self.current.as_ref().map(|w| w.zh.as_str())
    }

    pub fn blank_len(&self) -> usize {
        self.current
            .as_ref()
            .map(|w| w.en.chars().count())
            .unwrap_or(0)
    }

    pub fn current_answer(&self) -> Option<&str> {
        self.current.as_ref().map(|w| w.en.as_str())
    }

    /// Total remaining prompts including the active one.
    pub fn words_remaining(&self) -> usize {
        self.words_in_deck + usize::from(self.current.is_some())
    }

    /// Submit a whole word for the current turn. Case-insensitive.
    pub fn submit(&mut self, input: &str) -> Vec<BattleEvent> {
        if self.is_finished() {
            return vec![];
        }
        let Some(answer) = self.current_answer().map(|s| s.to_string()) else {
            return self.finish_by_hp();
        };

        let normalized = normalize_input(input);
        let mut events = Vec::new();

        if normalized == answer {
            let attacker = self.turn;
            let target = attacker.opponent();
            let dmg = self.attack_damage(attacker);
            let new_hp = (self.hp(target) - dmg).max(0);
            self.set_hp(target, new_hp);
            events.push(BattleEvent::Correct {
                attacker,
                damage: dmg,
                target_hp: new_hp,
            });

            if new_hp == 0 {
                events.extend(self.finish(attacker));
                return events;
            }

            // Same side keeps turn — draw next word.
            if !self.advance_prompt() {
                events.extend(self.finish_by_hp());
                return events;
            }
            events.push(self.prompt_event());
        } else {
            let failed = self.turn;
            let en = answer.clone();
            let zh = self
                .current
                .as_ref()
                .map(|w| w.zh.clone())
                .unwrap_or_default();
            events.push(BattleEvent::Wrong { failed, en, zh });
            self.turn = failed.opponent();

            if !self.advance_prompt() {
                events.extend(self.finish_by_hp());
                return events;
            }
            events.push(self.prompt_event());
        }

        events
    }

    fn advance_prompt(&mut self) -> bool {
        self.current = self.deck.pop_front();
        self.words_in_deck = self.deck.len();
        self.current.is_some()
    }

    fn prompt_event(&self) -> BattleEvent {
        let w = self.current.as_ref().expect("prompt exists");
        BattleEvent::NewPrompt {
            side: self.turn,
            zh: w.zh.clone(),
            blank_len: w.en.chars().count(),
        }
    }

    fn finish(&mut self, winner: Side) -> Vec<BattleEvent> {
        self.phase = BattlePhase::Finished { winner };
        self.current = None;
        vec![BattleEvent::Finished { winner }]
    }

    fn finish_by_hp(&mut self) -> Vec<BattleEvent> {
        let winner = if self.p1_hp > self.p2_hp {
            Side::P1
        } else if self.p2_hp > self.p1_hp {
            Side::P2
        } else {
            // Tie → current turn's opponent wins (last failed / exhausted).
            // Prefer P1 on pure open if equal start (shouldn't happen often).
            Side::P1
        };
        self.finish(winner)
    }

    /// Public view for network sync.
    /// English is included only for offline TTS on guest (not drawn on screen).
    pub fn snapshot_with_events(&self, feedback: &str, events: &[BattleEvent]) -> BattleSnapshot {
        BattleSnapshot {
            p1_hp: self.p1_hp,
            p2_hp: self.p2_hp,
            max_hp: self.max_hp,
            turn: self.turn,
            prompt_zh: self.prompt_zh().unwrap_or("").to_string(),
            blank_len: self.blank_len(),
            words_remaining: self.words_remaining(),
            p1_name: self.p1_name.clone(),
            p2_name: self.p2_name.clone(),
            finished: self.winner(),
            feedback: feedback.to_string(),
            speak_en: self.current_answer().unwrap_or("").to_string(),
            events: events.to_vec(),
            p1_fighter: 0,
            p2_fighter: 1,
            p1_energy: 0.0,
            p2_energy: 0.0,
            energy_max: 50.0,
            super_mode: false,
            super_owner: None,
            super_word: None,
            input_limit: 12.0,
        }
    }
}

/// Guest-visible battle state.
/// `speak_en` is for TTS only — battle UI must not display it as a spoiler label.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BattleSnapshot {
    pub p1_hp: i32,
    pub p2_hp: i32,
    pub max_hp: i32,
    pub turn: Side,
    pub prompt_zh: String,
    pub blank_len: usize,
    pub words_remaining: usize,
    pub p1_name: String,
    pub p2_name: String,
    pub finished: Option<Side>,
    pub feedback: String,
    /// English word for reading aloud (kids learning aid).
    #[serde(default)]
    pub speak_en: String,
    /// Structured outcomes for this snapshot. Guests must not infer gameplay
    /// state from localized feedback strings.
    #[serde(default)]
    pub events: Vec<BattleEvent>,
    #[serde(default)]
    pub p1_fighter: usize,
    #[serde(default = "default_p2_fighter")]
    pub p2_fighter: usize,
    #[serde(default)]
    pub p1_energy: f32,
    #[serde(default)]
    pub p2_energy: f32,
    #[serde(default = "default_energy_max")]
    pub energy_max: f32,
    #[serde(default)]
    pub super_mode: bool,
    #[serde(default)]
    pub super_owner: Option<Side>,
    #[serde(default)]
    pub super_word: Option<WordEntry>,
    #[serde(default = "default_input_limit")]
    pub input_limit: f32,
}

fn default_p2_fighter() -> usize {
    1
}

fn default_energy_max() -> f32 {
    50.0
}

fn default_input_limit() -> f32 {
    12.0
}

impl BattleSnapshot {
    pub fn is_finished(&self) -> bool {
        self.finished.is_some()
    }
}

pub fn normalize_input(input: &str) -> String {
    input.trim().to_ascii_lowercase()
}

/// Build underline display for a word length and current typed buffer.
pub fn blanks_display(blank_len: usize, typed: &str) -> String {
    let mut chars: Vec<char> = typed.chars().take(blank_len).collect();
    while chars.len() < blank_len {
        chars.push('_');
    }
    chars
        .into_iter()
        .map(|c| c.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_words() -> Vec<WordEntry> {
        vec![
            WordEntry {
                en: "apple".into(),
                zh: "苹果".into(),
            },
            WordEntry {
                en: "cat".into(),
                zh: "猫".into(),
            },
            WordEntry {
                en: "dog".into(),
                zh: "狗".into(),
            },
            WordEntry {
                en: "sun".into(),
                zh: "太阳".into(),
            },
            WordEntry {
                en: "moon".into(),
                zh: "月亮".into(),
            },
        ]
    }

    #[test]
    fn correct_damages_opponent_and_keeps_turn() {
        let cfg = BattleConfig {
            word_count: 5,
            damage: 20,
            max_hp: 100,
            ai_delay_ms: 0,
            ..BattleConfig::default()
        };
        let mut battle = BattleState::new(&cfg, &sample_words(), "You", "AI").unwrap();
        let answer = battle.current_answer().unwrap().to_string();
        let turn_before = battle.turn;
        let events = battle.submit(&answer);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, BattleEvent::Correct { damage: 20, .. }))
        );
        assert_eq!(battle.hp(turn_before.opponent()), 80);
        assert_eq!(battle.turn, turn_before);
        assert!(!battle.is_finished());
    }

    #[test]
    fn wrong_switches_turn() {
        let cfg = BattleConfig {
            word_count: 5,
            ..BattleConfig::default()
        };
        let mut battle = BattleState::new(&cfg, &sample_words(), "You", "AI").unwrap();
        assert_eq!(battle.turn, Side::P1);
        let events = battle.submit("notaword");
        assert!(
            events
                .iter()
                .any(|e| matches!(e, BattleEvent::Wrong { en, .. } if !en.is_empty()))
        );
        assert_eq!(battle.turn, Side::P2);
        assert_eq!(battle.p1_hp, battle.max_hp);
        assert_eq!(battle.p2_hp, battle.max_hp);
    }

    #[test]
    fn case_insensitive() {
        let cfg = BattleConfig {
            word_count: 3,
            damage: 50,
            max_hp: 100,
            ai_delay_ms: 0,
            ..BattleConfig::default()
        };
        let mut battle = BattleState::new(&cfg, &sample_words(), "A", "B").unwrap();
        let answer = battle.current_answer().unwrap().to_uppercase();
        let events = battle.submit(&answer);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, BattleEvent::Correct { .. }))
        );
    }

    #[test]
    fn ko_finishes_battle() {
        let cfg = BattleConfig {
            word_count: 5,
            damage: 100,
            max_hp: 100,
            ai_delay_ms: 0,
            ..BattleConfig::default()
        };
        let mut battle = BattleState::new(&cfg, &sample_words(), "A", "B").unwrap();
        let answer = battle.current_answer().unwrap().to_string();
        let events = battle.submit(&answer);
        assert!(battle.is_finished());
        assert_eq!(battle.winner(), Some(Side::P1));
        assert!(
            events
                .iter()
                .any(|e| matches!(e, BattleEvent::Finished { winner: Side::P1 }))
        );
    }

    #[test]
    fn blanks_display_works() {
        assert_eq!(blanks_display(3, ""), "_ _ _");
        assert_eq!(blanks_display(3, "ap"), "a p _");
        assert_eq!(blanks_display(3, "apple"), "a p p");
    }

    #[test]
    fn snapshot_roundtrip_preserves_structured_events() {
        let cfg = BattleConfig::default();
        let battle = BattleState::new(&cfg, &sample_words(), "A", "B").unwrap();
        let event = BattleEvent::Wrong {
            failed: Side::P2,
            en: "apple".into(),
            zh: "苹果".into(),
        };
        let mut snapshot = battle.snapshot_with_events("答错了", std::slice::from_ref(&event));
        snapshot.p1_fighter = 3;
        snapshot.p2_fighter = 9;
        snapshot.p2_energy = 42.0;

        let json = serde_json::to_string(&snapshot).unwrap();
        let decoded: BattleSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.events, [event]);
        assert_eq!((decoded.p1_fighter, decoded.p2_fighter), (3, 9));
        assert_eq!(decoded.p2_energy, 42.0);
    }

    #[test]
    fn battle_deck_defensively_removes_duplicate_spellings() {
        let cfg = BattleConfig {
            word_count: 10,
            ..BattleConfig::default()
        };
        let words = vec![
            WordEntry {
                en: "cat".into(),
                zh: "猫".into(),
            },
            WordEntry {
                en: "CAT".into(),
                zh: "小猫".into(),
            },
            WordEntry {
                en: "dog".into(),
                zh: "狗".into(),
            },
        ];
        let battle = BattleState::new(&cfg, &words, "A", "B").unwrap();
        assert_eq!(battle.words_remaining(), 2);
    }
}
