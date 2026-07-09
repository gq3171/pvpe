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
}

impl Default for BattleConfig {
    fn default() -> Self {
        Self {
            max_hp: 100,
            damage: 20,
            word_count: 5,
            ai_delay_ms: 1200,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BattlePhase {
    AwaitingInput,
    Finished { winner: Side },
}

#[derive(Debug, Clone)]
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
    },
    Finished {
        winner: Side,
    },
}

#[derive(Debug, Clone)]
pub struct BattleState {
    pub p1_hp: i32,
    pub p2_hp: i32,
    pub max_hp: i32,
    pub damage: i32,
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
        let n = config.word_count.max(1).min(words.len());
        let mut pool: Vec<WordEntry> = words.to_vec();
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
            turn: Side::P1,
            deck,
            current: Some(current),
            phase: BattlePhase::AwaitingInput,
            p1_name: p1_name.into(),
            p2_name: p2_name.into(),
            words_in_deck,
        })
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
        self.current.as_ref().map(|w| w.en.chars().count()).unwrap_or(0)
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
            let new_hp = (self.hp(target) - self.damage).max(0);
            self.set_hp(target, new_hp);
            events.push(BattleEvent::Correct {
                attacker,
                damage: self.damage,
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
            events.push(BattleEvent::Wrong { failed });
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

    /// Public view for network sync (never includes the English answer).
    pub fn snapshot(&self, feedback: &str) -> BattleSnapshot {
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
        }
    }
}

/// Guest-visible battle state (no English answers).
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
        assert!(events.iter().any(|e| matches!(e, BattleEvent::Wrong { .. })));
        assert_eq!(battle.turn, Side::P2);
        assert_eq!(battle.p1_hp, 100);
        assert_eq!(battle.p2_hp, 100);
    }

    #[test]
    fn case_insensitive() {
        let cfg = BattleConfig {
            word_count: 3,
            damage: 50,
            max_hp: 100,
            ai_delay_ms: 0,
        };
        let mut battle = BattleState::new(&cfg, &sample_words(), "A", "B").unwrap();
        let answer = battle.current_answer().unwrap().to_uppercase();
        let events = battle.submit(&answer);
        assert!(events.iter().any(|e| matches!(e, BattleEvent::Correct { .. })));
    }

    #[test]
    fn ko_finishes_battle() {
        let cfg = BattleConfig {
            word_count: 5,
            damage: 100,
            max_hp: 100,
            ai_delay_ms: 0,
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
}
