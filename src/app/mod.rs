pub mod audio;
pub mod battle_view;
pub mod character_select;
pub mod display_mode;
pub mod fighters;
pub mod lobby;
pub mod menu;
pub mod pause;
pub mod perf;
pub mod present_scale;
pub mod profile_ui;
pub mod reinforce;
pub mod resources;
pub mod result;
pub mod speech;
pub mod stage;
pub mod stage_select;
pub mod states;
pub mod theme;
pub mod voice_settings;
pub mod window_icon;
pub mod wordpack_manage;
pub mod wordpack_ui;
pub mod wrong_book_ui;

use bevy::prelude::*;

use crate::app::audio::{AudioPlugin, SfxQueue};
use crate::app::battle_view::BattleViewPlugin;
use crate::app::character_select::CharacterSelectPlugin;
use crate::app::display_mode::DisplayModePlugin;
use crate::app::lobby::LobbyPlugin;
use crate::app::menu::MenuPlugin;
use crate::app::pause::PausePlugin;
use crate::app::perf::PerfPlugin;
use crate::app::present_scale::PresentScalePlugin;
use crate::app::profile_ui::ProfileUiPlugin;
use crate::app::reinforce::ReinforcePlugin;
use crate::app::resources::{
    GameFont, SelectedMode, SessionCampaign, SessionConfig, SessionProfile, SessionStats,
    SessionWrongBook,
};
use crate::app::result::ResultPlugin;
use crate::app::speech::SpeechPlugin;
use crate::app::stage::StagePlugin;
use crate::app::stage_select::StageSelectPlugin;
use crate::app::states::AppState;
use crate::app::voice_settings::VoiceSettingsPlugin;
use crate::app::window_icon::WindowIconPlugin;
use crate::app::wordpack_manage::WordPackManagePlugin;
use crate::app::wordpack_ui::WordPackPlugin;
use crate::app::wrong_book_ui::WrongBookUiPlugin;

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<AppState>()
            .init_resource::<SelectedMode>()
            .init_resource::<SessionConfig>()
            .init_resource::<SessionCampaign>()
            .init_resource::<SessionProfile>()
            .init_resource::<SessionStats>()
            .init_resource::<GameFont>()
            .init_resource::<SessionWrongBook>()
            .init_resource::<SfxQueue>()
            // Cameras first; window icon needs the primary window entity.
            .add_plugins((PresentScalePlugin, WindowIconPlugin, DisplayModePlugin))
            .add_plugins((
                AudioPlugin,
                SpeechPlugin,
                MenuPlugin,
                StageSelectPlugin,
                CharacterSelectPlugin,
                WordPackPlugin,
                WordPackManagePlugin,
                LobbyPlugin,
            ))
            .add_plugins((
                StagePlugin,
                BattleViewPlugin,
                PausePlugin,
                PerfPlugin,
                ResultPlugin,
                WrongBookUiPlugin,
                ReinforcePlugin,
                VoiceSettingsPlugin,
                ProfileUiPlugin,
            ));
    }
}

/// Design resolution used by the fight stage (matches default window).
pub const DESIGN_WIDTH: f32 = 960.0;
pub const DESIGN_HEIGHT: f32 = 640.0;
/// Camera Y bias: positive moves the view up so the ground sits lower on screen
/// (room for top HUD). Stage systems must treat this as the rest pose, not 0.
/// Slight upward look so the stage floor sits above the bottom input HUD.
pub const CAMERA_BASE_Y: f32 = 30.0;
