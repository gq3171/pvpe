//! Set the OS window icon (title bar / taskbar while running).
//!
//! Bevy's window icon bridge still lives at the winit layer. Bevy 0.19 stores
//! native windows in thread-local `WINIT_WINDOWS`; `NonSendMarker` keeps this
//! system on the main thread. The .exe icon is embedded separately by build.rs.

use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy::winit::WINIT_WINDOWS;
use winit::window::Icon;

pub struct WindowIconPlugin;

impl Plugin for WindowIconPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, set_window_icon);
    }
}

fn set_window_icon(
    // Native winit access must stay on the main thread.
    _main_thread: NonSendMarker,
    primary: Query<Entity, With<PrimaryWindow>>,
) {
    let Ok(entity) = primary.single() else {
        return;
    };
    let path = resolve_icon_path();
    let Ok(img) = image::open(&path) else {
        eprintln!("[icon] failed to open {}", path.display());
        return;
    };
    let rgba = img.into_rgba8();
    let (w, h) = rgba.dimensions();
    let raw = rgba.into_raw();
    match Icon::from_rgba(raw, w, h) {
        Ok(icon) => {
            WINIT_WINDOWS.with_borrow(|windows| {
                if let Some(window) = windows.get_window(entity) {
                    window.set_window_icon(Some(icon));
                    eprintln!("[icon] window icon set from {}", path.display());
                }
            });
        }
        Err(err) => eprintln!("[icon] invalid icon data: {err}"),
    }
}

fn resolve_icon_path() -> std::path::PathBuf {
    // Prefer beside the executable (release package).
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let p = dir.join("assets").join("icon.png");
        if p.exists() {
            return p;
        }
        let p = dir.join("icon.png");
        if p.exists() {
            return p;
        }
    }
    let cwd = std::path::PathBuf::from("assets/icon.png");
    if cwd.exists() {
        return cwd;
    }
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/icon.png")
}
