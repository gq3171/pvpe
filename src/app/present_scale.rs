//! Camera + window sizing — follows **Bevy 0.19 official patterns**.
//!
//! From Bevy's `examples/ui/button.rs`:
//! - One [`Camera2d`] for both 2D world and UI (multi-camera UI is fragile).
//! - The OS-provided scale factor is left intact. Bevy's UI focus system reads
//!   [`Window::physical_cursor_position`], so rendering and hit testing use the
//!   same physical coordinate space after a DPI or maximize transition.
//!
//! We do **not** put UI on a render-to-texture target: Bevy's `ui_focus_system`
//! only maps the cursor for cameras targeting a **Window**
//! (`NormalizedRenderTarget::Window`). That is why earlier RT/UI attempts
//! made maximized menus unclickable.
//!
//! Stage framing still uses FixedVertical + a small Y bias; Bevy UI layout is
//! viewport-based and is not driven by that orthographic scale.

use bevy::camera::ScalingMode;
use bevy::prelude::*;
use bevy::render::view::Msaa;
use bevy::window::{PrimaryWindow, WindowResized};

use crate::app::theme::BG_DARK;
use crate::app::{CAMERA_BASE_Y, DESIGN_HEIGHT};

/// Main game / UI camera (stage shake queries this).
#[derive(Component)]
pub struct GameCamera;

/// Window metrics for VFX budget only (not used to re-route cameras).
#[derive(Resource, Debug, Clone, Copy)]
pub struct WindowPerf {
    pub physical_w: u32,
    pub physical_h: u32,
    /// 1.0 near 720p; lower on large maximized windows.
    pub fx_budget: f32,
}

impl Default for WindowPerf {
    fn default() -> Self {
        Self {
            physical_w: 960,
            physical_h: 640,
            fx_budget: 1.0,
        }
    }
}

impl WindowPerf {
    pub fn from_physical(w: u32, h: u32) -> Self {
        let w = w.max(1);
        let h = h.max(1);
        let pixels = (w as u64).saturating_mul(h as u64) as f32;
        let ref_px = 1_280.0 * 720.0;
        let fx_budget = (ref_px / pixels).clamp(0.50, 1.0);
        Self {
            physical_w: w,
            physical_h: h,
            fx_budget,
        }
    }

    pub fn is_heavy(&self) -> bool {
        self.fx_budget < 0.85
    }
}

pub struct PresentScalePlugin;

impl Plugin for PresentScalePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WindowPerf>()
            .add_systems(Startup, setup_camera)
            .add_systems(Update, track_window_perf);

        #[cfg(debug_assertions)]
        app.add_systems(Update, log_ui_pointer_diagnostics);
    }
}

fn setup_camera(mut commands: Commands) {
    // Official UI/button pattern: a single Camera2d owns the window.
    // (See Bevy's examples/ui/button.rs — `commands.spawn(Camera2d)`.)
    commands.spawn((
        Camera2d,
        Camera {
            order: 0,
            clear_color: ClearColorConfig::Custom(BG_DARK),
            ..default()
        },
        // Explicit default UI camera (only one allowed).
        IsDefaultUiCamera,
        Msaa::Off,
        Projection::Orthographic(OrthographicProjection {
            // World/stage coordinate system only — UI uses the window viewport.
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: DESIGN_HEIGHT,
            },
            ..OrthographicProjection::default_2d()
        }),
        Transform::from_xyz(0.0, CAMERA_BASE_Y, 0.0),
        GameCamera,
    ));
    eprintln!("[present] Bevy-official path: single Camera2d + IsDefaultUiCamera (no UI RT)");
}

fn track_window_perf(
    mut resized: MessageReader<WindowResized>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut perf: ResMut<WindowPerf>,
    mut boot: Local<bool>,
) {
    let mut dirty = !*boot;
    *boot = true;
    for ev in resized.read() {
        if ev.width >= 32.0 && ev.height >= 32.0 {
            dirty = true;
        }
    }
    if !dirty {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let w = window.resolution.physical_width().max(1);
    let h = window.resolution.physical_height().max(1);
    let next = WindowPerf::from_physical(w, h);
    if next.physical_w != perf.physical_w || next.physical_h != perf.physical_h {
        *perf = next;
        if perf.is_heavy() {
            eprintln!(
                "[present] large client {}x{} (scale_factor={:.2}) — fx_budget={:.2}",
                perf.physical_w,
                perf.physical_h,
                window.scale_factor(),
                perf.fx_budget
            );
        }
    }
}

/// Debug-only evidence for intermittent Windows/DPI hit-test failures.
///
/// Bevy's `ui_focus_system` compares these same physical cursor and computed
/// node coordinates. Keeping this out of release builds avoids input logging in
/// shipped binaries while leaving a useful probe for future platform reports.
#[cfg(debug_assertions)]
fn log_ui_pointer_diagnostics(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    camera: Query<&Camera, With<GameCamera>>,
    buttons: Query<(Entity, &GlobalTransform, &ComputedNode, &Interaction), With<Button>>,
) {
    if !mouse.just_pressed(MouseButton::Left) && !mouse.just_released(MouseButton::Left) {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let cursor = window.physical_cursor_position();
    let viewport = camera
        .single()
        .ok()
        .and_then(Camera::physical_viewport_rect);
    let hits = cursor.map_or(0, |cursor| {
        buttons
            .iter()
            .filter(|(_, transform, node, _)| {
                Rect::from_center_size(transform.translation().truncate(), node.size())
                    .contains(cursor)
            })
            .count()
    });
    eprintln!(
        "[ui-input] pressed={} released={} cursor_px={cursor:?} viewport_px={viewport:?} scale={:.2} buttons={} rect_hits={hits}",
        mouse.just_pressed(MouseButton::Left),
        mouse.just_released(MouseButton::Left),
        window.scale_factor(),
        buttons.iter().count(),
    );
    if hits == 0 {
        for (entity, transform, node, interaction) in &buttons {
            let rect = Rect::from_center_size(transform.translation().truncate(), node.size());
            eprintln!("[ui-input] miss entity={entity:?} rect={rect:?} state={interaction:?}");
        }
    }
}
