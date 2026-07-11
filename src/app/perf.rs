//! Lightweight in-battle performance overlay (FPS / frame ms / FX counts).

use bevy::prelude::*;

use crate::app::resources::GameFont;
use crate::app::states::AppState;
use crate::app::theme::{ACCENT, TEXT_DIM};

pub struct PerfPlugin;

impl Plugin for PerfPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PerfStats>()
            .add_systems(OnEnter(AppState::InBattle), spawn_perf_overlay)
            .add_systems(OnExit(AppState::InBattle), cleanup_perf_overlay)
            // Sample every screen, so menu/window-mode stalls leave evidence.
            .add_systems(Update, sample_perf)
            .add_systems(
                Update,
                refresh_perf_overlay.run_if(in_state(AppState::InBattle)),
            );
    }
}

#[derive(Resource)]
pub struct PerfStats {
    /// Smoothed frames per second.
    pub fps: f32,
    /// Last frame time in milliseconds.
    pub frame_ms: f32,
    /// How many SuperParticle entities currently live (filled by stage).
    pub super_particles: u32,
    pub hit_bursts: u32,
    pub afterimages: u32,
}

impl Default for PerfStats {
    fn default() -> Self {
        Self {
            fps: 60.0,
            frame_ms: 16.0,
            super_particles: 0,
            hit_bursts: 0,
            afterimages: 0,
        }
    }
}

#[derive(Default)]
struct FrameSampler {
    elapsed: f32,
    frames: u32,
    worst_ms: f32,
    log_cooldown: f32,
}

#[derive(Component)]
struct PerfOverlayRoot;

#[derive(Component)]
struct PerfOverlayText;

fn spawn_perf_overlay(mut commands: Commands, font: Res<GameFont>) {
    let font_h = font.0.clone();
    commands
        .spawn((
            PerfOverlayRoot,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(8.0),
                right: Val::Px(10.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
            BorderColor::all(ACCENT),
            ZIndex(100),
        ))
        .with_children(|p| {
            p.spawn((
                PerfOverlayText,
                Text::new("FPS --"),
                TextFont {
                    font: font_h.into(),
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(TEXT_DIM),
            ));
        });
}

fn cleanup_perf_overlay(mut commands: Commands, q: Query<Entity, With<PerfOverlayRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

fn sample_perf(
    time: Res<Time>,
    state: Res<State<AppState>>,
    mut stats: ResMut<PerfStats>,
    mut sample: Local<FrameSampler>,
) {
    let dt = time.delta_secs().max(1e-6);
    sample.elapsed += dt;
    sample.frames += 1;
    sample.worst_ms = sample.worst_ms.max(dt * 1000.0);
    sample.log_cooldown -= dt;

    // Publishing at 2 Hz avoids invalidating Bevy 0.19 text layout every frame.
    if sample.elapsed >= 0.5 {
        let fps = sample.frames as f32 / sample.elapsed;
        let average_ms = sample.elapsed * 1000.0 / sample.frames as f32;
        stats.fps = fps;
        stats.frame_ms = average_ms;

        if sample.log_cooldown <= 0.0 && (fps < 55.0 || sample.worst_ms > 40.0) {
            sample.log_cooldown = 2.5;
            eprintln!(
                "[perf] state={:?} fps={fps:.0} avg={average_ms:.1}ms worst={:.1}ms fx: super={} hit={} trail={}",
                state.get(),
                sample.worst_ms,
                stats.super_particles,
                stats.hit_bursts,
                stats.afterimages
            );
        }

        sample.elapsed = 0.0;
        sample.frames = 0;
        sample.worst_ms = 0.0;
    }
}

fn refresh_perf_overlay(
    stats: Res<PerfStats>,
    mut q: Query<(&mut Text, &mut TextColor), With<PerfOverlayText>>,
) {
    let Ok((mut text, mut color)) = q.single_mut() else {
        return;
    };
    let line = format!(
        "FPS {:.0}  {:.1}ms\n特效 S{} H{} T{}",
        stats.fps, stats.frame_ms, stats.super_particles, stats.hit_bursts, stats.afterimages
    );
    if **text != line {
        **text = line;
    }
    let next_color = TextColor(if stats.fps < 45.0 {
        Color::srgb(1.0, 0.45, 0.35)
    } else if stats.fps < 55.0 {
        Color::srgb(1.0, 0.85, 0.3)
    } else {
        Color::srgb(0.45, 0.95, 0.55)
    });
    if *color != next_color {
        *color = next_color;
    }
}

/// Caps used by the stage so supers/hits cannot flood the ECS.
pub const MAX_SUPER_PARTICLES: u32 = 48;
pub const MAX_HIT_BURSTS: u32 = 36;
pub const MAX_AFTERIMAGES: u32 = 10;
