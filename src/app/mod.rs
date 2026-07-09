pub mod battle_view;
pub mod lobby;
pub mod menu;
pub mod resources;
pub mod result;
pub mod stage_select;
pub mod states;
pub mod theme;
pub mod wordpack_ui;

use bevy::prelude::*;

use crate::app::battle_view::BattleViewPlugin;
use crate::app::lobby::LobbyPlugin;
use crate::app::menu::MenuPlugin;
use crate::app::resources::{GameFont, SelectedMode, SessionConfig};
use crate::app::result::ResultPlugin;
use crate::app::stage_select::StageSelectPlugin;
use crate::app::states::AppState;
use crate::app::wordpack_ui::WordPackPlugin;

pub struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<AppState>()
            .init_resource::<SelectedMode>()
            .init_resource::<SessionConfig>()
            .init_resource::<GameFont>()
            .add_systems(Startup, setup_camera)
            .add_plugins((
                MenuPlugin,
                StageSelectPlugin,
                WordPackPlugin,
                LobbyPlugin,
                BattleViewPlugin,
                ResultPlugin,
            ));
    }
}

fn setup_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}
