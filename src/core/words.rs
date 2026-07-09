use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WordEntry {
    pub en: String,
    pub zh: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WordPack {
    pub name: String,
    pub words: Vec<WordEntry>,
    /// Path the pack was loaded from (not in JSON).
    #[serde(skip)]
    pub source: Option<PathBuf>,
}

impl WordPack {
    pub fn normalize(mut self) -> Self {
        self.words.retain(|w| !w.en.trim().is_empty() && !w.zh.trim().is_empty());
        for w in &mut self.words {
            w.en = w.en.trim().to_ascii_lowercase();
            w.zh = w.zh.trim().to_string();
        }
        // Dedup by English spelling, keep first.
        let mut seen = std::collections::HashSet::new();
        self.words.retain(|w| seen.insert(w.en.clone()));
        self
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
}

pub fn load_word_pack_from_str(json: &str) -> Result<WordPack, String> {
    let pack: WordPack =
        serde_json::from_str(json).map_err(|e| format!("词包 JSON 解析失败: {e}"))?;
    let pack = pack.normalize();
    if pack.is_empty() {
        return Err("词包没有有效单词".into());
    }
    Ok(pack)
}

pub fn load_word_pack_from_path(path: &Path) -> Result<WordPack, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("读取词包失败 {}: {e}", path.display()))?;
    let mut pack = load_word_pack_from_str(&text)?;
    pack.source = Some(path.to_path_buf());
    Ok(pack)
}

/// Load all `*.json` word packs from a directory (non-recursive).
pub fn load_word_packs_from_dir(dir: &Path) -> Vec<WordPack> {
    let mut packs = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return packs;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        match load_word_pack_from_path(&path) {
            Ok(pack) => packs.push(pack),
            Err(err) => eprintln!("跳过词包 {}: {err}", path.display()),
        }
    }
    packs.sort_by(|a, b| a.name.cmp(&b.name));
    packs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_normalize() {
        let json = r#"{
            "name": "t",
            "words": [
                { "en": " Apple ", "zh": " 苹果 " },
                { "en": "apple", "zh": "重复" },
                { "en": "", "zh": "空" }
            ]
        }"#;
        let pack = load_word_pack_from_str(json).unwrap();
        assert_eq!(pack.words.len(), 1);
        assert_eq!(pack.words[0].en, "apple");
        assert_eq!(pack.words[0].zh, "苹果");
    }

    #[test]
    fn reject_empty_pack() {
        let json = r#"{ "name": "t", "words": [] }"#;
        assert!(load_word_pack_from_str(json).is_err());
    }
}
