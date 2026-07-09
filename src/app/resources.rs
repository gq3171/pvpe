use bevy::prelude::*;

use crate::core::{AiController, BattleConfig, BattleSnapshot, BattleState, Side};
use crate::net::{NetHandle, NetRole};

#[derive(Resource, Clone)]
pub struct GameFont(pub Handle<Font>);

impl FromWorld for GameFont {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource::<AssetServer>();
        Self(asset_server.load("fonts/GameFont.ttf"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayMode {
    #[default]
    SingleCampaign,
    MultiplayerHost,
    MultiplayerGuest,
}

#[derive(Resource, Debug, Clone)]
pub struct SelectedMode {
    pub play: PlayMode,
}

impl Default for SelectedMode {
    fn default() -> Self {
        Self {
            play: PlayMode::SingleCampaign,
        }
    }
}

#[derive(Resource, Debug, Clone)]
pub struct SessionConfig {
    pub battle: BattleConfig,
    pub pack_index: usize,
    /// Campaign stage index (single-player).
    pub stage_index: usize,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            battle: BattleConfig::default(),
            pack_index: 0,
            stage_index: 0,
        }
    }
}

#[derive(Resource, Debug, Clone)]
pub struct WordPackLibrary {
    pub packs: Vec<crate::core::WordPack>,
}

/// Active multiplayer session (host or guest thread handle).
#[derive(Resource)]
pub struct NetSession {
    pub handle: NetHandle,
    pub peer_name: String,
    pub status: String,
    /// Guest: waiting for first snapshot.
    pub battle_started: bool,
}

#[derive(Resource)]
pub struct ActiveBattle {
    pub state: BattleState,
    pub ai: Option<AiController>,
    pub typed: String,
    pub feedback: String,
    pub feedback_timer: f32,
    pub hit_flash: f32,
    pub last_attacker: Option<Side>,
    /// Who may type on this machine.
    pub local_side: Side,
    pub net_role: NetRole,
    /// Guest keeps a public snapshot; host uses full `state` as authority.
    pub guest_view: Option<BattleSnapshot>,
}

impl ActiveBattle {
    pub fn can_type(&self) -> bool {
        if self.is_finished() {
            return false;
        }
        match self.net_role {
            NetRole::Offline => {
                // AI occupies P2.
                self.state.turn == self.local_side
            }
            NetRole::Host | NetRole::Guest => self.current_turn() == self.local_side,
        }
    }

    pub fn current_turn(&self) -> Side {
        if let Some(ref v) = self.guest_view {
            v.turn
        } else {
            self.state.turn
        }
    }

    pub fn is_finished(&self) -> bool {
        if let Some(ref v) = self.guest_view {
            v.is_finished()
        } else {
            self.state.is_finished()
        }
    }

    pub fn winner(&self) -> Option<Side> {
        if let Some(ref v) = self.guest_view {
            v.finished
        } else {
            self.state.winner()
        }
    }
}

#[derive(Resource, Debug, Clone)]
pub struct MatchOutcome {
    pub winner_name: String,
    pub p1_name: String,
    pub p2_name: String,
    pub p1_hp: i32,
    pub p2_hp: i32,
    /// If single-player campaign and player won, suggest next stage.
    pub next_stage: Option<usize>,
    pub stage_cleared: Option<String>,
}
