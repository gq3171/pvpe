//! Persisted child profile: name, nickname, age.

use crate::core::user_data::player_profile_path;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Kids profile shown in menus and used for friendly greetings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerProfile {
    /// Full / formal name (家长可填).
    #[serde(default)]
    pub name: String,
    /// Short nickname used in greetings (优先显示).
    #[serde(default)]
    pub nickname: String,
    /// Age in years (about 5–15).
    #[serde(default = "default_age")]
    pub age: u8,
}

fn default_age() -> u8 {
    10
}

impl Default for PlayerProfile {
    fn default() -> Self {
        Self {
            name: String::new(),
            nickname: String::new(),
            age: default_age(),
        }
    }
}

impl PlayerProfile {
    pub fn path() -> PathBuf {
        player_profile_path()
    }

    pub fn load() -> Self {
        let path = Self::path();
        if !path.exists() {
            return Self::default();
        }
        match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<PlayerProfile>(&text) {
                Ok(mut p) => {
                    p.sanitize();
                    p
                }
                Err(err) => {
                    eprintln!("玩家资料解析失败 {}: {err}", path.display());
                    Self::default()
                }
            },
            Err(err) => {
                eprintln!("读取玩家资料失败 {}: {err}", path.display());
                Self::default()
            }
        }
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut clean = self.clone();
        clean.sanitize();
        match serde_json::to_string_pretty(&clean) {
            Ok(json) => {
                if let Err(err) = fs::write(&path, json) {
                    eprintln!("写入玩家资料失败 {}: {err}", path.display());
                }
            }
            Err(err) => eprintln!("序列化玩家资料失败: {err}"),
        }
    }

    pub fn sanitize(&mut self) {
        self.name = trim_chars(&self.name, 12);
        self.nickname = trim_chars(&self.nickname, 10);
        self.age = self.age.clamp(5, 16);
    }

    /// Best short label for HUD / greetings.
    pub fn display_label(&self) -> String {
        let nick = self.nickname.trim();
        if !nick.is_empty() {
            return nick.to_string();
        }
        let name = self.name.trim();
        if !name.is_empty() {
            return name.to_string();
        }
        "小勇士".into()
    }

    pub fn greeting_line(&self) -> String {
        let who = self.display_label();
        format!("你好，{who}！今年 {} 岁", self.age)
    }
}

fn trim_chars(s: &str, max: usize) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_prefers_nickname() {
        let p = PlayerProfile {
            name: "张三".into(),
            nickname: "果果".into(),
            age: 10,
        };
        assert_eq!(p.display_label(), "果果");
    }

    #[test]
    fn sanitize_clamps_age() {
        let mut p = PlayerProfile {
            name: "a".repeat(20),
            nickname: String::new(),
            age: 99,
        };
        p.sanitize();
        assert_eq!(p.age, 16);
        assert!(p.name.chars().count() <= 12);
    }
}
