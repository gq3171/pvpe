//! Single-player stage (闯关) definitions.

use crate::core::battle::BattleConfig;

#[derive(Debug, Clone)]
pub struct StageDef {
    pub index: usize,
    pub name: &'static str,
    pub config: BattleConfig,
}

/// Fixed campaign ladder — functional, not yet polished.
pub fn stages() -> Vec<StageDef> {
    vec![
        StageDef {
            index: 0,
            name: "第 1 关 · 入门",
            config: BattleConfig {
                max_hp: 100,
                damage: 20,
                word_count: 5,
                ai_delay_ms: 1600,
            },
        },
        StageDef {
            index: 1,
            name: "第 2 关 · 进阶",
            config: BattleConfig {
                max_hp: 100,
                damage: 25,
                word_count: 8,
                ai_delay_ms: 1100,
            },
        },
        StageDef {
            index: 2,
            name: "第 3 关 · 高手",
            config: BattleConfig {
                max_hp: 120,
                damage: 25,
                word_count: 10,
                ai_delay_ms: 800,
            },
        },
        StageDef {
            index: 3,
            name: "第 4 关 · 挑战",
            config: BattleConfig {
                max_hp: 120,
                damage: 30,
                word_count: 12,
                ai_delay_ms: 600,
            },
        },
        StageDef {
            index: 4,
            name: "最终关 · Boss",
            config: BattleConfig {
                max_hp: 140,
                damage: 30,
                word_count: 15,
                ai_delay_ms: 450,
            },
        },
    ]
}

pub fn stage_count() -> usize {
    stages().len()
}

pub fn stage_at(index: usize) -> Option<StageDef> {
    stages().into_iter().find(|s| s.index == index)
}
