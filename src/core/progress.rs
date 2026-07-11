//! Persisted single-player campaign progress.

use crate::core::campaign::AgeProfile;
use crate::core::user_data::campaign_progress_path;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignProgress {
    /// Highest stage index the player may enter (0-based, inclusive).
    pub unlocked: usize,
    /// Last chosen age / difficulty profile.
    pub profile: AgeProfile,
    /// Highest stage index ever cleared (for display); `None` if never won.
    #[serde(default)]
    pub highest_cleared: Option<usize>,
}

impl Default for CampaignProgress {
    fn default() -> Self {
        Self {
            unlocked: 0,
            profile: AgeProfile::Standard,
            highest_cleared: None,
        }
    }
}

impl CampaignProgress {
    pub fn path() -> PathBuf {
        campaign_progress_path()
    }

    pub fn load() -> Self {
        let path = Self::path();
        if !path.exists() {
            return Self::default();
        }
        match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<CampaignProgress>(&text) {
                Ok(mut p) => {
                    p.unlocked = p
                        .unlocked
                        .min(crate::core::campaign::STAGE_COUNT.saturating_sub(1));
                    p
                }
                Err(err) => {
                    eprintln!("闯关进度解析失败 {}: {err}", path.display());
                    Self::default()
                }
            },
            Err(err) => {
                eprintln!("读取闯关进度失败 {}: {err}", path.display());
                Self::default()
            }
        }
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Err(err) = fs::write(&path, json) {
                    eprintln!("写入闯关进度失败 {}: {err}", path.display());
                }
            }
            Err(err) => eprintln!("序列化闯关进度失败: {err}"),
        }
    }

    /// Call when the player wins stage `cleared_index`.
    pub fn on_stage_cleared(&mut self, cleared_index: usize) {
        self.highest_cleared = Some(
            self.highest_cleared
                .map(|h| h.max(cleared_index))
                .unwrap_or(cleared_index),
        );
        let next = cleared_index + 1;
        if next < crate::core::campaign::STAGE_COUNT && next > self.unlocked {
            self.unlocked = next;
        } else if next >= crate::core::campaign::STAGE_COUNT {
            // All clear — keep unlocked at last stage.
            self.unlocked = crate::core::campaign::STAGE_COUNT.saturating_sub(1);
        }
        self.save();
    }

    pub fn can_play(&self, stage_index: usize) -> bool {
        stage_index <= self.unlocked && stage_index < crate::core::campaign::STAGE_COUNT
    }

    pub fn set_profile(&mut self, profile: AgeProfile) {
        self.profile = profile;
        self.save();
    }
}
