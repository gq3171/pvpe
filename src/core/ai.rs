use crate::core::battle::{BattleEvent, BattleState, Side};

/// Simple single-player AI: after `delay_ms`, auto-submit the correct answer on its turn.
#[derive(Debug, Clone)]
pub struct AiController {
    pub side: Side,
    pub delay_ms: u64,
    elapsed_ms: u64,
    active: bool,
}

impl AiController {
    pub fn new(side: Side, delay_ms: u64) -> Self {
        Self {
            side,
            delay_ms,
            elapsed_ms: 0,
            active: true,
        }
    }

    pub fn reset_timer(&mut self) {
        self.elapsed_ms = 0;
    }

    /// Call each frame with delta milliseconds. Returns events if the AI submitted.
    pub fn tick(&mut self, battle: &mut BattleState, dt_ms: u64) -> Vec<BattleEvent> {
        if !self.active || battle.is_finished() {
            return vec![];
        }
        if battle.turn != self.side {
            self.elapsed_ms = 0;
            return vec![];
        }

        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);
        if self.elapsed_ms < self.delay_ms {
            return vec![];
        }

        self.elapsed_ms = 0;
        let Some(answer) = battle.current_answer().map(|s| s.to_string()) else {
            return vec![];
        };
        battle.submit(&answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::battle::BattleConfig;
    use crate::core::words::WordEntry;

    #[test]
    fn ai_submits_after_delay() {
        let words = vec![
            WordEntry {
                en: "cat".into(),
                zh: "猫".into(),
            },
            WordEntry {
                en: "dog".into(),
                zh: "狗".into(),
            },
        ];
        let cfg = BattleConfig {
            word_count: 2,
            damage: 20,
            max_hp: 100,
            ai_delay_ms: 500,
        };
        let mut battle = BattleState::new(&cfg, &words, "You", "AI").unwrap();
        // Force AI turn with a wrong answer from P1.
        battle.submit("zzz");
        assert_eq!(battle.turn, Side::P2);

        let mut ai = AiController::new(Side::P2, 500);
        assert!(ai.tick(&mut battle, 100).is_empty());
        let events = ai.tick(&mut battle, 400);
        assert!(!events.is_empty());
        assert_eq!(battle.p1_hp, 80);
    }
}
