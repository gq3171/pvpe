//! Single-player campaign: 4 worlds × 5 stages, age profiles, word bands.
//!
//! See `docs/campaign_design.md` for educational rationale.

use crate::core::battle::BattleConfig;
use crate::core::words::WordEntry;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

/// Selectable difficulty / age anchor (default = ~10 years old).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AgeProfile {
    /// ≈8 years — more time, gentler AI.
    Easy,
    /// ≈10 years — design baseline.
    #[default]
    Standard,
    /// ≈12 years — tighter timing, sharper AI.
    Challenge,
}

impl AgeProfile {
    pub fn label(self) -> &'static str {
        match self {
            AgeProfile::Easy => "轻松 · 约8岁",
            AgeProfile::Standard => "标准 · 约10岁",
            AgeProfile::Challenge => "挑战 · 约12岁",
        }
    }

    pub fn next(self) -> Self {
        match self {
            AgeProfile::Easy => AgeProfile::Standard,
            AgeProfile::Standard => AgeProfile::Challenge,
            AgeProfile::Challenge => AgeProfile::Easy,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WordBand {
    /// Inclusive min English letter count (spaces ignored).
    pub min_letters: usize,
    /// Inclusive max English letter count.
    pub max_letters: usize,
    /// Allow entries whose English contains spaces (phrases).
    pub allow_phrases: bool,
}

impl WordBand {
    pub fn matches(&self, en: &str) -> bool {
        let has_space = en.chars().any(|c| c.is_whitespace());
        if has_space && !self.allow_phrases {
            return false;
        }
        let letters = en.chars().filter(|c| c.is_ascii_alphabetic()).count();
        letters >= self.min_letters && letters <= self.max_letters
    }
}

#[derive(Debug, Clone)]
pub struct StageDef {
    pub title: String,
    pub is_boss: bool,
    pub config: BattleConfig,
    pub word_band: WordBand,
    /// Hint for UI (not enforced beyond band).
    pub focus_hint: &'static str,
}

const WORLD_NAMES: [&str; 4] = ["启蒙岛", "练习谷", "进阶城", "挑战峰"];
const STAGE_NAMES: [&str; 5] = ["第1关", "第2关", "第3关", "第4关", "Boss关"];

pub const STAGE_COUNT: usize = 20;
pub const STAGES_PER_WORLD: usize = 5;

pub fn stage_count() -> usize {
    STAGE_COUNT
}

pub fn stage_at(index: usize, profile: AgeProfile) -> Option<StageDef> {
    if index >= STAGE_COUNT {
        return None;
    }
    let world = index / STAGES_PER_WORLD;
    let local = index % STAGES_PER_WORLD;
    let is_boss = local == STAGES_PER_WORLD - 1;
    let world_name = WORLD_NAMES[world];
    let stage_name = STAGE_NAMES[local];
    let title = format!("世界{}·{} · {}", world + 1, world_name, stage_name);

    let band = word_band_for(world);
    let focus_hint = match world {
        0 => "短词入门，多听多拼",
        1 => "稍长单词，巩固旧词",
        2 => "中长词与简单短语",
        _ => "长词、短语与挑战节奏",
    };

    let config = battle_config_for(index, is_boss, profile);

    Some(StageDef {
        title,
        is_boss,
        config,
        word_band: band,
        focus_hint,
    })
}

fn word_band_for(world: usize) -> WordBand {
    match world {
        0 => WordBand {
            min_letters: 2,
            max_letters: 4,
            allow_phrases: false,
        },
        1 => WordBand {
            min_letters: 2,
            max_letters: 6,
            allow_phrases: false,
        },
        2 => WordBand {
            min_letters: 3,
            max_letters: 8,
            allow_phrases: true,
        },
        _ => WordBand {
            min_letters: 3,
            max_letters: 12,
            allow_phrases: true,
        },
    }
}

fn battle_config_for(n: usize, is_boss: bool, profile: AgeProfile) -> BattleConfig {
    let n = n as i32;
    let mut word_count = (18 + n / 2).clamp(18, 28) as usize;
    let mut max_hp = 115 + 4 * n;
    let mut damage = 14;
    let mut ai_damage = 9 + n / 4;
    let mut ai_delay_ms = (1850 - 38 * n).max(900) as u64;
    let mut ai_accuracy = (0.40 + 0.014 * n as f32).min(0.72);
    let mut input_limit_secs = (15.0 - 0.22 * n as f32).max(10.0);

    if is_boss {
        max_hp += 25;
        ai_delay_ms = ai_delay_ms.saturating_sub(80).max(850);
        ai_accuracy = (ai_accuracy + 0.03).min(0.75);
        input_limit_secs = (input_limit_secs - 0.5).max(9.5);
        word_count = (word_count + 2).min(28);
    }

    match profile {
        AgeProfile::Easy => {
            ai_delay_ms = ((ai_delay_ms as f32) * 1.25) as u64;
            ai_accuracy = (ai_accuracy * 0.85).clamp(0.30, 0.65);
            input_limit_secs = (input_limit_secs * 1.2).min(20.0);
            ai_damage = (ai_damage - 1).max(6);
            damage = 15; // slightly more mercy for kids
        }
        AgeProfile::Standard => {}
        AgeProfile::Challenge => {
            ai_delay_ms = ((ai_delay_ms as f32) * 0.88).max(750.0) as u64;
            ai_accuracy = (ai_accuracy * 1.08).min(0.78);
            input_limit_secs = (input_limit_secs * 0.88).max(8.5);
            ai_damage += 1;
            max_hp += 8;
        }
    }

    BattleConfig {
        max_hp,
        damage,
        word_count,
        ai_delay_ms,
        ai_accuracy,
        ai_max_chain: 1,
        ai_damage,
        input_limit_secs,
    }
}

/// Filter words to the stage band; if too few, gradually relax constraints.
pub fn filter_words_for_stage(words: &[WordEntry], band: WordBand) -> Vec<WordEntry> {
    let strict: Vec<_> = words
        .iter()
        .filter(|w| band.matches(&w.en))
        .cloned()
        .collect();
    if strict.len() >= 6 {
        return strict;
    }

    // Relax max length step by step.
    for extra in 1..=6 {
        let relaxed = WordBand {
            min_letters: band.min_letters.saturating_sub(1).max(1),
            max_letters: band.max_letters + extra,
            allow_phrases: band.allow_phrases || extra >= 3,
        };
        let v: Vec<_> = words
            .iter()
            .filter(|w| relaxed.matches(&w.en))
            .cloned()
            .collect();
        if v.len() >= 6 {
            return v;
        }
    }

    // Last resort: whole pack.
    words.to_vec()
}

/// Build a battle deck with no repeated English spelling in one match.
///
/// When the filtered pack is smaller than `target_count`, the match becomes
/// shorter instead of cycling words. Repetition belongs in later matches or
/// wrong-book reinforcement, where it has meaningful spacing.
pub fn prepare_battle_words(
    words: &[WordEntry],
    band: WordBand,
    target_count: usize,
) -> Vec<WordEntry> {
    let mut pool = filter_words_for_stage(words, band);
    if pool.is_empty() {
        return Vec::new();
    }
    let mut seen = std::collections::HashSet::new();
    pool.retain(|word| seen.insert(word.en.trim().to_ascii_lowercase()));
    let mut rng = rand::thread_rng();
    pool.shuffle(&mut rng);
    pool.truncate(target_count.max(1).min(pool.len()));
    pool
}

/// Number of distinct stage-eligible spellings available before applying the
/// configured target. Used by setup UI to show the exact match length.
pub fn available_unique_word_count(words: &[WordEntry], band: WordBand) -> usize {
    let mut seen = std::collections::HashSet::new();
    filter_words_for_stage(words, band)
        .into_iter()
        .filter(|word| seen.insert(word.en.trim().to_ascii_lowercase()))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twenty_stages_standard() {
        let list: Vec<_> = (0..STAGE_COUNT)
            .filter_map(|i| stage_at(i, AgeProfile::Standard))
            .collect();
        assert_eq!(list.len(), 20);
        assert!(list[4].is_boss);
        assert!(list[0].title.contains("启蒙岛"));
        assert!(list[19].title.contains("挑战峰"));
        // Early fight should be longer than the old 8-word intro.
        assert!(list[0].config.word_count >= 18);
        assert_eq!(list[0].config.ai_max_chain, 1);
        // Difficulty rises loosely.
        assert!(list[19].config.ai_accuracy > list[0].config.ai_accuracy);
        assert!(list[19].config.ai_delay_ms < list[0].config.ai_delay_ms);
    }

    #[test]
    fn easy_is_gentler_than_challenge() {
        let e = stage_at(10, AgeProfile::Easy).unwrap();
        let c = stage_at(10, AgeProfile::Challenge).unwrap();
        assert!(e.config.input_limit_secs > c.config.input_limit_secs);
        assert!(e.config.ai_delay_ms > c.config.ai_delay_ms);
        assert!(e.config.ai_accuracy < c.config.ai_accuracy);
    }

    #[test]
    fn word_band_rejects_long_early() {
        let band = word_band_for(0);
        assert!(band.matches("cat"));
        assert!(!band.matches("elephant"));
        assert!(!band.matches("ice cream"));
    }

    #[test]
    fn prepare_caps_short_pack_at_unique_words() {
        let words = vec![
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
        ];
        let band = WordBand {
            min_letters: 2,
            max_letters: 4,
            allow_phrases: false,
        };
        let deck = prepare_battle_words(&words, band, 12);
        assert_eq!(deck.len(), 3);
        let unique: std::collections::HashSet<_> = deck.iter().map(|word| &word.en).collect();
        assert_eq!(unique.len(), deck.len());
    }
}
