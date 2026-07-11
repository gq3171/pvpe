//! Stable window/fullscreen switching.
//!
//! Native maximize animates through a burst of intermediate sizes on Windows.
//! Each physical size makes wgpu rebuild the swapchain, which can stall Bevy's
//! render pipeline long enough for UI input to appear frozen. Borderless
//! fullscreen performs one explicit mode transition instead.

use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode, WindowPosition};

use crate::app::{DESIGN_HEIGHT, DESIGN_WIDTH};

pub struct DisplayModePlugin;

impl Plugin for DisplayModePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DisplayMode>()
            .add_systems(Update, keyboard_toggle_fullscreen);
    }
}

#[derive(Resource, Debug, Clone)]
pub struct DisplayMode {
    fullscreen: bool,
    windowed_size: Vec2,
    windowed_position: WindowPosition,
}

impl Default for DisplayMode {
    fn default() -> Self {
        Self {
            fullscreen: false,
            windowed_size: Vec2::new(DESIGN_WIDTH, DESIGN_HEIGHT),
            windowed_position: WindowPosition::Automatic,
        }
    }
}

impl DisplayMode {
    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen
    }
}

pub fn toggle_fullscreen(window: &mut Window, display: &mut DisplayMode) {
    if display.fullscreen {
        window.mode = WindowMode::Windowed;
        window
            .resolution
            .set(display.windowed_size.x, display.windowed_size.y);
        window.position = display.windowed_position;
        display.fullscreen = false;
        eprintln!(
            "[window] restored windowed {:.0}x{:.0}",
            display.windowed_size.x, display.windowed_size.y
        );
    } else {
        display.windowed_size = window.resolution.size();
        display.windowed_position = window.position;
        window.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Current);
        display.fullscreen = true;
        eprintln!("[window] entering borderless fullscreen");
    }
}

fn keyboard_toggle_fullscreen(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut display: ResMut<DisplayMode>,
) {
    let alt_enter = keyboard.just_pressed(KeyCode::Enter)
        && (keyboard.pressed(KeyCode::AltLeft) || keyboard.pressed(KeyCode::AltRight));
    if !keyboard.just_pressed(KeyCode::F11) && !alt_enter {
        return;
    }
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    toggle_fullscreen(&mut window, &mut display);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_roundtrip_restores_window_geometry() {
        let mut window = Window {
            resolution: bevy::window::WindowResolution::new(1_200, 800),
            position: WindowPosition::At(IVec2::new(30, 40)),
            ..default()
        };
        let mut display = DisplayMode::default();

        toggle_fullscreen(&mut window, &mut display);
        assert!(display.is_fullscreen());
        assert!(matches!(
            window.mode,
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        ));

        toggle_fullscreen(&mut window, &mut display);
        assert!(!display.is_fullscreen());
        assert_eq!(window.mode, WindowMode::Windowed);
        assert_eq!(window.resolution.physical_size(), UVec2::new(1_200, 800));
        assert_eq!(window.position, WindowPosition::At(IVec2::new(30, 40)));
    }
}
