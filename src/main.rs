// Native Windows GUI application: never open a console window beside the game.
// Diagnostics remain available to debuggers or explicit stdout/stderr redirection.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
// Bevy ECS systems express dependencies in function signatures and filtered
// Query types. Splitting those signatures solely for generic Clippy thresholds
// would make scheduling and borrow constraints harder to audit.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

mod app;
mod core;
mod net;

use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::window::{EnabledButtons, PresentMode, Window, WindowPlugin, WindowResolution};
use bevy::winit::{UpdateMode, WinitSettings};
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::time::Duration;

use crate::app::theme::{APP_TITLE, BG_DARK};
use crate::app::{DESIGN_HEIGHT, DESIGN_WIDTH, GamePlugin};

fn main() {
    let asset_path = resolve_assets_dir();
    eprintln!("[pvpe] assets dir = {asset_path}");
    eprintln!("[pvpe] starting (lazy stage assets; BGM loads on demand)");

    App::new()
        // A reactive 120 Hz runner wakes immediately for every window/input event,
        // while also advancing game timers when the user is idle. Unlike Continuous
        // + blocking vsync, it never keeps the Win32 event queue behind a surface
        // presentation during maximize/restore. Use the same mode across focus
        // transitions so a temporary focus loss cannot change runner semantics.
        .insert_resource(WinitSettings {
            focused_mode: UpdateMode::reactive(Duration::from_secs_f64(1.0 / 120.0)),
            unfocused_mode: UpdateMode::reactive(Duration::from_secs_f64(1.0 / 120.0)),
        })
        .insert_resource(ClearColor(BG_DARK))
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: APP_TITLE.into(),
                        // Physical design size. Do **not** force scale_factor_override(1.0):
                        // on Windows 150% DPI that can fight the compositor and make every
                        // resize/drag hitch. Let the OS scale factor stand (Bevy official
                        // default); UI focus uses physical cursor ÷ scale correctly.
                        resolution: WindowResolution::new(
                            DESIGN_WIDTH as u32,
                            DESIGN_HEIGHT as u32,
                        ),
                        // Native maximize/live resize emits many intermediate physical
                        // sizes on Windows, forcing a swapchain rebuild for each one.
                        // The game exposes a single-step borderless fullscreen toggle
                        // (menu, F11, or Alt+Enter) instead.
                        resizable: false,
                        enabled_buttons: EnabledButtons {
                            maximize: false,
                            ..default()
                        },
                        // Do not block the Win32 event thread on the compositor's next
                        // vblank while the swapchain is being resized. Immediate is used
                        // when supported, then Mailbox, with FIFO as the safe fallback.
                        // The reactive runner above independently caps updates at 120 Hz.
                        present_mode: PresentMode::AutoNoVsync,
                        // Keep only one surface frame in flight. The default is two;
                        // on Windows/DX12/Vulkan a resize then has to wait for queued
                        // full-resolution frames before the swapchain can be rebuilt,
                        // which makes maximize/restore appear frozen on high-DPI 4K.
                        desired_maximum_frame_latency: NonZeroU32::new(1),
                        ..default()
                    }),
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: asset_path,
                    ..default()
                }),
        )
        .add_plugins(GamePlugin)
        .add_systems(Startup, log_render_adapter)
        .run();
}

fn log_render_adapter(info: Res<RenderAdapterInfo>) {
    eprintln!(
        "[render] adapter={} backend={:?} type={:?} driver={} {}",
        info.name, info.backend, info.device_type, info.driver, info.driver_info
    );
}

/// Resolve `assets/` for both `cargo run` and a shipped install folder.
///
/// Bevy resolves relative asset paths against its own base directory
/// (normally the executable directory), so every successful candidate returned
/// here must be absolute. A directory is accepted only when it contains core
/// runtime assets; merely existing is not sufficient.
fn resolve_assets_dir() -> String {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("assets"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("assets"));
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));

    for candidate in candidates {
        if assets_dir_is_complete(&candidate) {
            return candidate.to_string_lossy().into_owned();
        }
    }

    // Keep the fallback absolute as well so Bevy's base-path join cannot turn
    // it into `<exe>/assets` unexpectedly. AssetServer will report individual
    // missing files with actionable paths.
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")))
        .join("assets")
        .to_string_lossy()
        .into_owned()
}

fn assets_dir_is_complete(path: &std::path::Path) -> bool {
    [
        "fonts/GameFont.ttf",
        "sfx/click.ogg",
        "music/menu.mp3",
        "wordpacks/demo.json",
    ]
    .iter()
    .all(|required| path.join(required).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolved_assets_directory_is_absolute_and_complete() {
        let resolved = PathBuf::from(resolve_assets_dir());
        assert!(resolved.is_absolute(), "asset path must be absolute");
        assert!(
            assets_dir_is_complete(&resolved),
            "incomplete asset directory: {}",
            resolved.display()
        );
    }
}
