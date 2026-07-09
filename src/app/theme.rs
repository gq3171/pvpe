use bevy::prelude::*;

pub const BG_DARK: Color = Color::srgb(0.08, 0.08, 0.14);
pub const BG_PANEL: Color = Color::srgb(0.12, 0.12, 0.20);
pub const ACCENT: Color = Color::srgb(0.95, 0.75, 0.20);
pub const P1_COLOR: Color = Color::srgb(0.25, 0.55, 0.95);
pub const P2_COLOR: Color = Color::srgb(0.90, 0.30, 0.30);
pub const HP_GREEN: Color = Color::srgb(0.25, 0.85, 0.35);
pub const HP_BACK: Color = Color::srgb(0.25, 0.25, 0.30);
pub const TEXT: Color = Color::srgb(0.95, 0.95, 0.98);
pub const TEXT_DIM: Color = Color::srgb(0.70, 0.70, 0.78);
pub const BUTTON: Color = Color::srgb(0.22, 0.28, 0.45);
pub const BUTTON_HOVER: Color = Color::srgb(0.32, 0.40, 0.62);
pub const STAGE: Color = Color::srgb(0.16, 0.18, 0.28);

pub fn root_node() -> Node {
    Node {
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        row_gap: Val::Px(16.0),
        ..default()
    }
}

pub fn menu_button_node() -> Node {
    Node {
        width: Val::Px(280.0),
        height: Val::Px(52.0),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        border: UiRect::all(Val::Px(2.0)),
        ..default()
    }
}
