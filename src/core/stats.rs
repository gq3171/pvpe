//! Persisted aggregate learning statistics for the local player.

use crate::core::user_data::data_dir;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerStats {
    #[serde(default)]
    pub matches: u32,
    #[serde(default)]
    pub wins: u32,
    #[serde(default)]
    pub correct: u32,
    #[serde(default)]
    pub wrong: u32,
    #[serde(default)]
    pub max_combo: u32,
}

impl PlayerStats {
    pub fn path() -> PathBuf {
        data_dir().join("player_stats.json")
    }

    pub fn load() -> Self {
        Self::load_from_path(&Self::path())
    }

    pub fn load_from_path(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|err| {
            eprintln!("学习统计解析失败 {}: {err}", path.display());
            Self::default()
        })
    }

    pub fn record_match(&mut self, won: bool, correct: u32, wrong: u32, max_combo: u32) {
        self.matches = self.matches.saturating_add(1);
        self.wins = self.wins.saturating_add(u32::from(won));
        self.correct = self.correct.saturating_add(correct);
        self.wrong = self.wrong.saturating_add(wrong);
        self.max_combo = self.max_combo.max(max_combo);
    }

    pub fn accuracy_percent(&self) -> u32 {
        let attempts = self.correct.saturating_add(self.wrong);
        if attempts == 0 {
            0
        } else {
            ((u64::from(self.correct) * 100 + u64::from(attempts) / 2) / u64::from(attempts)) as u32
        }
    }

    pub fn summary_line(&self) -> String {
        format!(
            "累计 {} 局 · 胜 {} 局 · 正确率 {}% · 最高连击 {}",
            self.matches,
            self.wins,
            self.accuracy_percent(),
            self.max_combo
        )
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to_path(&Self::path())
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("创建统计目录失败 {}: {e}", parent.display()))?;
        }
        let json =
            serde_json::to_string_pretty(self).map_err(|e| format!("序列化学习统计失败: {e}"))?;
        fs::write(path, json).map_err(|e| format!("写入学习统计失败 {}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_matches_and_rounds_accuracy() {
        let mut stats = PlayerStats::default();
        stats.record_match(true, 2, 1, 3);
        stats.record_match(false, 1, 0, 2);
        assert_eq!(stats.matches, 2);
        assert_eq!(stats.wins, 1);
        assert_eq!(stats.accuracy_percent(), 75);
        assert_eq!(stats.max_combo, 3);
    }
}
