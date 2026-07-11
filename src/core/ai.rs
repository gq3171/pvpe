use crate::core::battle::{BattleEvent, BattleState, Side};
use rand::Rng;

/// Single-player AI tuned for kids:
/// - Not always correct (`accuracy`)
/// - At most `max_chain` consecutive hits, then **must** hand the turn back
///   so one mistake does not lead to a full AI combo KO.
#[derive(Debug, Clone)]
pub struct AiController {
    pub side: Side,
    pub delay_ms: u64,
    /// 0.0–1.0 chance to answer correctly.
    pub accuracy: f32,
    /// Consecutive correct answers allowed before forced yield (usually 1).
    pub max_chain: u32,
    elapsed_ms: u64,
    chain: u32,
    active: bool,
}

impl AiController {
    pub fn new(side: Side, delay_ms: u64, accuracy: f32, max_chain: u32) -> Self {
        Self {
            side,
            delay_ms,
            // Production profiles remain below 1.0, while exact 0/1 values are
            // useful for deterministic simulations and tests.
            accuracy: accuracy.clamp(0.0, 1.0),
            max_chain: max_chain.max(1),
            elapsed_ms: 0,
            chain: 0,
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
            self.chain = 0;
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

        let mut rng = rand::thread_rng();
        let hit = rng.gen_range(0.0f32..1.0) < self.accuracy;
        let input = if hit {
            answer
        } else {
            // Wrong enough to never match real words (still alphabetic for realism).
            "xx".into()
        };

        let events = battle.submit(&input);

        let got_correct = events
            .iter()
            .any(|e| matches!(e, BattleEvent::Correct { attacker, .. } if *attacker == self.side));

        if battle.is_finished() {
            return events;
        }

        if got_correct {
            self.chain = self.chain.saturating_add(1);
            // Kids rule: AI does not farm infinite combos.
            if self.chain >= self.max_chain {
                battle.yield_turn();
                self.chain = 0;
            }
        } else {
            self.chain = 0;
        }

        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::battle::BattleConfig;
    use crate::core::words::WordEntry;

    fn words() -> Vec<WordEntry> {
        vec![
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
    fn ai_submits_after_delay() {
        let cfg = BattleConfig {
            word_count: 4,
            damage: 20,
            ai_damage: 20,
            max_hp: 100,
            ai_delay_ms: 500,
            ai_accuracy: 1.0,
            ai_max_chain: 1,
            ..BattleConfig::default()
        };
        let mut battle = BattleState::new(&cfg, &words(), "You", "AI").unwrap();
        battle.submit("zzz");
        assert_eq!(battle.turn, Side::P2);

        let mut ai = AiController::new(Side::P2, 500, 1.0, 1);
        assert!(ai.tick(&mut battle, 100).is_empty());
        let events = ai.tick(&mut battle, 500);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, BattleEvent::Correct { .. })),
            "AI should land a correct hit: {events:?}"
        );
        // AI hit once for ai_damage 20
        assert_eq!(battle.p1_hp, 80, "p1 should take ai_damage");
        // With max_chain=1, turn must return to player
        assert_eq!(battle.turn, Side::P1);
    }

    #[test]
    fn ai_cannot_chain_forever() {
        let many: Vec<WordEntry> = (0..12)
            .map(|i| WordEntry {
                en: format!("w{i}"),
                zh: format!("词{i}"),
            })
            .collect();
        let cfg = BattleConfig {
            word_count: 12,
            damage: 10,
            ai_damage: 10,
            max_hp: 100,
            ai_delay_ms: 0,
            ai_accuracy: 1.0,
            ai_max_chain: 1,
            ..BattleConfig::default()
        };
        let mut battle = BattleState::new(&cfg, &many, "You", "AI").unwrap();
        battle.submit("zzz"); // AI turn
        let mut ai = AiController::new(Side::P2, 0, 1.0, 1);

        // First AI action
        let _ = ai.tick(&mut battle, 1);
        assert!(!battle.is_finished());
        assert_eq!(battle.turn, Side::P1, "AI must yield after one hit");
        assert!(battle.p1_hp < 100);

        // Player wrong again
        battle.submit("zzz");
        assert_eq!(battle.turn, Side::P2);
        let hp_before = battle.p1_hp;
        let _ = ai.tick(&mut battle, 1);
        // Only one more hit, then yield again — not a full KO chain
        assert!(!battle.is_finished());
        assert_eq!(battle.p1_hp, hp_before - 10);
        assert_eq!(battle.turn, Side::P1);
    }
}
