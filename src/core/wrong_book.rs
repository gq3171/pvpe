//! Wrong-word book — session + disk persistence for reinforce / browse.

use crate::core::words::WordEntry;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WrongEntry {
    pub en: String,
    pub zh: String,
    /// How many times this word was missed in battles this session.
    pub times: u32,
    /// Remaining correct answers needed to clear in reinforce mode.
    pub clear_left: u32,
}

impl WrongEntry {
    pub fn new(en: impl Into<String>, zh: impl Into<String>) -> Self {
        Self {
            en: en.into(),
            zh: zh.into(),
            times: 1,
            clear_left: 2,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WrongBook {
    pub entries: Vec<WrongEntry>,
}

impl WrongBook {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn total_misses(&self) -> u32 {
        self.entries.iter().map(|e| e.times).sum()
    }

    /// Record a miss. Does not reveal the word in battle UI — storage only.
    pub fn record(&mut self, en: &str, zh: &str) {
        let key = en.trim().to_ascii_lowercase();
        if key.is_empty() {
            return;
        }
        if let Some(e) = self.entries.iter_mut().find(|e| e.en == key) {
            e.times = e.times.saturating_add(1);
            // Fresh miss → need two correct again in reinforce.
            e.clear_left = e.clear_left.max(2);
            if !zh.is_empty() {
                e.zh = zh.to_string();
            }
        } else {
            self.entries.push(WrongEntry::new(key, zh));
        }
    }

    /// Immediately remove a word (e.g. super-move success).
    pub fn purge(&mut self, en: &str) {
        let key = en.trim().to_ascii_lowercase();
        self.entries.retain(|e| e.en != key);
    }

    /// Remove by index (browse UI).
    pub fn remove_at(&mut self, index: usize) -> bool {
        if index < self.entries.len() {
            self.entries.remove(index);
            true
        } else {
            false
        }
    }

    /// Wipe the whole book.
    pub fn clear_all(&mut self) {
        self.entries.clear();
    }

    /// One correct answer in reinforce mode. Returns true if the word is fully cleared.
    pub fn mark_correct(&mut self, en: &str) -> bool {
        let key = en.trim().to_ascii_lowercase();
        let mut cleared = false;
        self.entries.retain_mut(|e| {
            if e.en != key {
                return true;
            }
            e.clear_left = e.clear_left.saturating_sub(1);
            if e.clear_left == 0 {
                cleared = true;
                false
            } else {
                true
            }
        });
        cleared
    }

    pub fn as_word_entries(&self) -> Vec<WordEntry> {
        self.entries
            .iter()
            .map(|e| WordEntry {
                en: e.en.clone(),
                zh: e.zh.clone(),
            })
            .collect()
    }

    pub fn summary_line(&self) -> String {
        if self.entries.is_empty() {
            "错词本是空的，先去对战吧".into()
        } else {
            format!(
                "错词本：{} 个词（累计错 {} 次）",
                self.entries.len(),
                self.total_misses()
            )
        }
    }

    /// Load from disk. Missing file → empty book. Corrupt file → empty + stderr.
    pub fn load_from_path(path: &Path) -> Self {
        if !path.exists() {
            return Self::default();
        }
        match fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<WrongBook>(&text) {
                Ok(mut book) => {
                    // Normalize keys and drop empties.
                    book.entries.retain(|e| !e.en.trim().is_empty());
                    for e in &mut book.entries {
                        e.en = e.en.trim().to_ascii_lowercase();
                        e.zh = e.zh.trim().to_string();
                        if e.clear_left == 0 {
                            e.clear_left = 2;
                        }
                        if e.times == 0 {
                            e.times = 1;
                        }
                    }
                    book
                }
                Err(err) => {
                    eprintln!("错词本解析失败 {}: {err}", path.display());
                    Self::default()
                }
            },
            Err(err) => {
                eprintln!("读取错词本失败 {}: {err}", path.display());
                Self::default()
            }
        }
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("创建目录失败 {}: {e}", parent.display()))?;
        }
        let json =
            serde_json::to_string_pretty(self).map_err(|e| format!("序列化错词本失败: {e}"))?;
        fs::write(path, json).map_err(|e| format!("写入错词本失败 {}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn record_and_clear() {
        let mut book = WrongBook::default();
        book.record("Apple", "苹果");
        book.record("apple", "苹果");
        assert_eq!(book.len(), 1);
        assert_eq!(book.entries[0].times, 2);
        assert!(!book.mark_correct("apple"));
        assert!(book.mark_correct("apple"));
        assert!(book.is_empty());
    }

    #[test]
    fn save_and_load_roundtrip() {
        let mut book = WrongBook::default();
        book.record("cat", "猫");
        book.record("dog", "狗");
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!("pvpe_wrong_book_test_{stamp}.json"));
        book.save_to_path(&path).unwrap();
        let loaded = WrongBook::load_from_path(&path);
        assert_eq!(loaded.len(), 2);
        assert!(loaded.entries.iter().any(|e| e.en == "cat" && e.zh == "猫"));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn remove_at_and_clear() {
        let mut book = WrongBook::default();
        book.record("a", "啊");
        book.record("b", "不");
        assert!(book.remove_at(0));
        assert_eq!(book.len(), 1);
        book.clear_all();
        assert!(book.is_empty());
    }
}
