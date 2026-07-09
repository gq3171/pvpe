mod app;
mod core;
mod net;

use bevy::prelude::*;
use bevy::window::{Window, WindowPlugin, WindowResolution};
use std::path::PathBuf;

use crate::app::GamePlugin;

fn main() {
    let asset_path = resolve_assets_dir();

    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "PVPE — 单词拳皇".into(),
                        resolution: WindowResolution::new(960.0, 640.0),
                        resizable: true,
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
        .run();
}

/// Always prefer the project `assets/` folder baked at compile time so both
/// `cargo run` and `./target/debug/pvpe` find fonts/wordpacks.
fn resolve_assets_dir() -> String {
    let manifest_assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    if manifest_assets.exists() {
        return manifest_assets.to_string_lossy().into_owned();
    }
    let cwd_assets = PathBuf::from("assets");
    if cwd_assets.exists() {
        return cwd_assets.to_string_lossy().into_owned();
    }
    "assets".into()
}
