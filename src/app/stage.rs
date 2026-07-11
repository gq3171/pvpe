//! Arcade-style 2D fight stage: world-space fighters that dash, strike, and knock back.
//! Input / rules stay in UI + core; this module is pure presentation.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::sprite::Anchor;

use crate::app::CAMERA_BASE_Y;
use crate::app::fighters::{
    SuperKind, SuperMotionStyle, anim_slot, fighter_at, fighter_for_side, unique_folders,
};
use crate::app::pause::battle_running;
use crate::app::perf::{MAX_AFTERIMAGES, MAX_HIT_BURSTS, MAX_SUPER_PARTICLES, PerfStats};
use crate::app::present_scale::WindowPerf;
use crate::app::resources::{ActiveBattle, FighterPose, HitFxKind, HitFxStyle, SessionConfig};
use crate::app::states::AppState;
use crate::core::Side;

pub struct StagePlugin;

impl Plugin for StagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StageAssets>()
            .init_resource::<StageFx>()
            .add_systems(Startup, load_stage_assets)
            .add_systems(OnEnter(AppState::InBattle), spawn_stage)
            .add_systems(OnExit(AppState::InBattle), cleanup_stage)
            .add_systems(
                Update,
                (
                    drive_stage_from_battle,
                    consume_hit_fx,
                    consume_super_fx,
                    tick_super_volleys,
                    tick_fighters,
                    spawn_afterimages,
                    tick_afterimages,
                    tick_hit_bursts,
                    tick_super_particles,
                    sync_fighter_sprites,
                    report_fx_counts,
                )
                    .chain()
                    .run_if(in_state(AppState::InBattle).and_then(battle_running)),
            );
    }
}

// --- layout in world units (FixedVertical viewport height = 640) ---
/// Standing line: **visual** feet and platform top share this Y.
const GROUND_Y: f32 = -120.0;
const P1_HOME_X: f32 = -260.0;
const P2_HOME_X: f32 = 260.0;
const FIGHTER_W: f32 = 150.0;
const FIGHTER_H: f32 = 170.0;
const STRIKE_GAP: f32 = 95.0;
const RUN_SPEED: f32 = 900.0;
const TILE_W: f32 = 96.0;
const TILE_H: f32 = 56.0;

/// Transparent padding under the drawn feet, as a fraction of the source PNG height.
/// Measured from idle frames (CraftPix sheets leave empty space under boots).
fn foot_pad_frac(folder: &str) -> f32 {
    match folder {
        "silver" | "p1" => 0.175,
        "black" | "p2" | "bronze" => 0.102,
        "santa" => 0.100,
        "free_knight" => 0.071,
        "hero" => 0.0,
        _ => 0.12,
    }
}

/// World Y for `Anchor::BottomCenter` so the **visible** soles sit on `GROUND_Y`.
#[inline]
fn planted_y(foot_pad: f32) -> f32 {
    GROUND_Y - FIGHTER_H * foot_pad
}

/// Visual skin for the fight arena (one per campaign world + legacy Kenney packs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageSkin {
    pub world: usize,
}

impl StageSkin {
    pub fn from_stage_index(stage_index: usize) -> Self {
        Self {
            world: stage_index / crate::core::campaign::STAGES_PER_WORLD,
        }
    }

    fn bg_path(self) -> &'static str {
        match self.world % 6 {
            0 => "stage/bg_w0.png",
            1 => "stage/bg_w1.png",
            2 => "stage/bg_w2.png",
            3 => "stage/bg_w3.png",
            4 => "stage/bg.png",
            _ => "stage/bg_alt.png",
        }
    }

    /// Platform dirt body under the grass tiles.
    fn body_color(self) -> Color {
        match self.world % 4 {
            0 => Color::srgb(0.22, 0.16, 0.12), // warm earth — 启蒙岛
            1 => Color::srgb(0.28, 0.16, 0.10), // autumn clay — 练习谷
            2 => Color::srgb(0.16, 0.12, 0.22), // dusk stone — 进阶城
            _ => Color::srgb(0.10, 0.12, 0.18), // cool rock — 挑战峰
        }
    }

    fn lip_color(self) -> Color {
        match self.world % 4 {
            0 => Color::srgb(0.35, 0.26, 0.18),
            1 => Color::srgb(0.42, 0.28, 0.14),
            2 => Color::srgb(0.28, 0.20, 0.36),
            _ => Color::srgb(0.20, 0.26, 0.34),
        }
    }

    /// Soft multiply tint on the painted backdrop.
    fn bg_tint(self) -> Color {
        match self.world % 4 {
            0 => Color::srgb(1.0, 1.0, 1.0),
            1 => Color::srgb(1.0, 0.96, 0.90),
            2 => Color::srgb(0.92, 0.90, 1.0),
            _ => Color::srgb(0.88, 0.94, 1.0),
        }
    }

    fn ground_tint(self) -> Color {
        match self.world % 4 {
            0 => Color::srgb(1.0, 1.0, 1.0),
            1 => Color::srgb(1.0, 0.92, 0.72),
            2 => Color::srgb(0.78, 0.82, 1.0),
            _ => Color::srgb(0.70, 0.88, 0.95),
        }
    }
}

#[derive(Resource, Default)]
struct StageAssets {
    /// Lazy-loaded backgrounds keyed by path index 0..5.
    bgs: [Option<Handle<Image>>; 6],
    ground: Handle<Image>,
    spark: Handle<Image>,
    /// Solid white quad for guaranteed-visible impact discs (no alpha padding).
    white: Handle<Image>,
    /// Anim sets aligned with `fighters::unique_folders()` order (lazy per folder).
    sets: Vec<Option<AnimSet>>,
    hit_light: Vec<Handle<Image>>,
    hit_heavy: Vec<Handle<Image>>,
    hit_super: Vec<Handle<Image>>,
    hit_guard: Vec<Handle<Image>>,
    /// Kenney CC0 particle pack — themed super VFX.
    super_vfx: SuperVfxPack,
    /// Ground / spark queued.
    core_loaded: bool,
    /// Hit + super VFX handles queued.
    vfx_loaded: bool,
}

/// Themed particle images for supers (Kenney Particle Pack, CC0).
#[derive(Default, Clone)]
struct SuperVfxPack {
    flame: Vec<Handle<Image>>,
    spark: Vec<Handle<Image>>,
    star: Vec<Handle<Image>>,
    magic: Vec<Handle<Image>>,
    slash: Vec<Handle<Image>>,
    twirl: Vec<Handle<Image>>,
    circle: Vec<Handle<Image>>,
    light: Vec<Handle<Image>>,
    smoke: Vec<Handle<Image>>,
    dirt: Vec<Handle<Image>>,
    /// Window tiles read as little gift/box shapes when tinted.
    gift: Vec<Handle<Image>>,
    muzzle: Vec<Handle<Image>>,
    flare: Handle<Image>,
}

impl SuperVfxPack {
    fn pick(list: &[Handle<Image>], i: u32, fallback: &Handle<Image>) -> Handle<Image> {
        if list.is_empty() {
            fallback.clone()
        } else {
            list[(i as usize) % list.len()].clone()
        }
    }
}

#[derive(Default, Clone)]
struct AnimSet {
    idle: Vec<Handle<Image>>,
    walk: Vec<Handle<Image>>,
    attack: Vec<Handle<Image>>,
    hurt: Vec<Handle<Image>>,
    win: Vec<Handle<Image>>,
    lose: Vec<Handle<Image>>,
}

/// Startup: only a tiny white texture. Do **not** queue hundreds of large fighter
/// PNGs here — assets total ~460MB and used to freeze the main menu for a long time.
fn load_stage_assets(mut assets: ResMut<StageAssets>, mut images: ResMut<Assets<Image>>) {
    assets.white = images.add(Image::new_fill(
        Extent3d {
            width: 8,
            height: 8,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[255, 255, 255, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    ));
    assets.sets = unique_folders().into_iter().map(|_| None).collect();
    assets.core_loaded = false;
    assets.vfx_loaded = false;
}

/// Queue only what this battle needs (stage + VFX + the two fighters on screen).
fn ensure_battle_assets(
    assets: &mut StageAssets,
    server: &AssetServer,
    p1_folder: &str,
    p2_folder: &str,
    skin: StageSkin,
) {
    if !assets.core_loaded {
        assets.ground = server.load("stage/ground.png");
        assets.spark = server.load("stage/spark.png");
        assets.core_loaded = true;
    }
    ensure_stage_bg(assets, server, skin);
    if !assets.vfx_loaded {
        assets.hit_light = load_vfx_seq(server, "vfx/hit_light", 6);
        assets.hit_heavy = load_vfx_seq(server, "vfx/hit_heavy", 6);
        assets.hit_super = load_vfx_seq(server, "vfx/hit_super", 8);
        assets.hit_guard = load_vfx_seq(server, "vfx/hit_guard", 4);
        assets.super_vfx = load_super_vfx(server);
        assets.vfx_loaded = true;
    }
    ensure_fighter_anim(assets, server, p1_folder);
    ensure_fighter_anim(assets, server, p2_folder);
}

fn bg_slot(skin: StageSkin) -> usize {
    skin.world % 6
}

fn ensure_stage_bg(assets: &mut StageAssets, server: &AssetServer, skin: StageSkin) {
    let i = bg_slot(skin);
    if assets.bgs[i].is_none() {
        assets.bgs[i] = Some(server.load(skin.bg_path()));
        eprintln!("[assets] stage background: {}", skin.bg_path());
    }
}

fn stage_bg_handle(assets: &StageAssets, skin: StageSkin) -> Handle<Image> {
    let i = bg_slot(skin);
    assets.bgs[i]
        .clone()
        .unwrap_or_else(|| assets.bgs[0].clone().unwrap_or_default())
}

fn ensure_fighter_anim(assets: &mut StageAssets, server: &AssetServer, folder: &str) {
    let idx = anim_slot(folder);
    if assets.sets.len() <= idx {
        assets.sets.resize_with(idx + 1, || None);
    }
    if assets.sets[idx].is_none() {
        assets.sets[idx] = Some(load_anim(server, folder));
        eprintln!("[assets] loaded fighter sheet: {folder}");
    }
}

fn load_super_vfx(server: &AssetServer) -> SuperVfxPack {
    let load = |names: &[&str]| -> Vec<Handle<Image>> {
        names
            .iter()
            .map(|n| server.load(format!("vfx/super/{n}")))
            .collect()
    };
    SuperVfxPack {
        flame: load(&[
            "flame_01.png",
            "flame_02.png",
            "flame_03.png",
            "flame_04.png",
            "fire_01.png",
            "fire_02.png",
        ]),
        spark: load(&[
            "spark_01.png",
            "spark_02.png",
            "spark_03.png",
            "spark_04.png",
            "spark_05.png",
        ]),
        star: load(&[
            "star_01.png",
            "star_02.png",
            "star_03.png",
            "star_04.png",
            "star_05.png",
        ]),
        magic: load(&[
            "magic_01.png",
            "magic_02.png",
            "magic_03.png",
            "magic_04.png",
            "magic_05.png",
        ]),
        slash: load(&[
            "slash_01.png",
            "slash_02.png",
            "slash_03.png",
            "slash_04.png",
        ]),
        twirl: load(&["twirl_01.png", "twirl_02.png", "twirl_03.png"]),
        circle: load(&[
            "circle_01.png",
            "circle_02.png",
            "circle_03.png",
            "circle_05.png",
        ]),
        light: load(&["light_01.png", "light_02.png", "light_03.png"]),
        smoke: load(&["smoke_01.png", "smoke_02.png", "smoke_05.png"]),
        dirt: load(&["dirt_01.png", "dirt_02.png", "dirt_03.png"]),
        gift: load(&[
            "window_01.png",
            "window_02.png",
            "window_03.png",
            "window_04.png",
        ]),
        muzzle: load(&["muzzle_01.png", "muzzle_02.png", "muzzle_03.png"]),
        flare: server.load("vfx/super/flare_01.png"),
    }
}

fn load_vfx_seq(server: &AssetServer, dir: &str, n: u32) -> Vec<Handle<Image>> {
    (1..=n)
        .map(|i| server.load(format!("{dir}/frame_{i}.png")))
        .collect()
}

fn load_anim(server: &AssetServer, dir: &str) -> AnimSet {
    AnimSet {
        idle: load_seq(server, dir, "idle", 4),
        walk: load_seq(server, dir, "walk", 4),
        attack: load_seq(server, dir, "attack", 4),
        hurt: load_seq(server, dir, "hurt", 4),
        win: load_seq(server, dir, "jump", 3),
        lose: load_seq(server, dir, "dead", 6),
    }
}

fn load_seq(server: &AssetServer, dir: &str, prefix: &str, n: u32) -> Vec<Handle<Image>> {
    (1..=n)
        .map(|i| server.load(format!("{dir}/{prefix}_{i}.png")))
        .collect()
}

#[derive(Resource, Default)]
pub struct StageFx {
    /// Last applied pose signature so we only start a move once.
    last_sig: u64,
    shake: f32,
    spark_t: f32,
    multi_spark: f32,
    zoom_punch: f32,
    /// Multi-wave projectile supers (ice storm, gifts…) fire over time.
    super_volley: Option<SuperVolley>,
}

/// Timed waves of super projectiles while the caster poses.
#[derive(Clone, Copy, Debug)]
struct SuperVolley {
    kind: SuperKind,
    owner: Side,
    t: f32,
    next_wave: f32,
    end: f32,
    waves_fired: u32,
}

#[derive(Component)]
struct StageRoot;

#[derive(Component)]
struct HitSpark;

#[derive(Component)]
struct AfterImage {
    life: f32,
}

#[derive(Component)]
struct HitBurst {
    /// Optional animated sheet (kept short — prefer single-frame sprites for cost).
    frames: Vec<Handle<Image>>,
    idx: usize,
    t: f32,
    frame_dt: f32,
    base_scale: f32,
    life: f32,
    /// Solid color disc fallback (no texture dependency).
    is_disc: bool,
    /// Outward / rise motion for scatter styles.
    vel: Vec2,
    spin: f32,
    /// Extra grow rate multiplier.
    grow: f32,
}

/// Full-screen super particles (gifts, leaves, lightning…).
#[derive(Component)]
struct SuperParticle {
    vel: Vec2,
    life: f32,
    max_life: f32,
    spin: f32,
    gravity: f32,
}

#[derive(Component)]
struct FighterActor {
    side: Side,
    home_x: f32,
    motion: Motion,
    frame: usize,
    frame_t: f32,
    bob_t: f32,
    trail_cd: f32,
    /// Index into `StageAssets.sets`.
    anim_slot: usize,
    /// Bottom transparent pad of this fighter's sheet (see `foot_pad_frac`).
    foot_pad: f32,
    /// Base recolor from fighter select.
    base_tint: Color,
}

#[derive(Clone, Debug)]
enum Motion {
    Idle,
    /// Dash toward strike position.
    DashIn {
        target_x: f32,
    },
    /// Attack frames at close range.
    Strike {
        t: f32,
    },
    /// Return home.
    DashBack,
    /// Hit reaction.
    Knockback {
        vel: f32,
        t: f32,
    },
    /// Miss / wrong answer stumble.
    Stumble {
        t: f32,
    },
    /// 超必杀: leap, multi-hit rush, big impact (melee supers).
    SuperLeap {
        t: f32,
    },
    SuperRush {
        t: f32,
        target_x: f32,
    },
    SuperImpact {
        t: f32,
    },
    /// Stay home and cast — projectiles do the work.
    SuperCast {
        t: f32,
        kind: SuperKind,
    },
    /// Jump-stomp in place (earth smash).
    SuperSlam {
        t: f32,
    },
    /// Blink / shadow step (phase 0 vanish, 1 appear near foe, 2 return).
    SuperBlink {
        t: f32,
        phase: u8,
    },
    Victory {
        t: f32,
    },
    Defeat {
        t: f32,
    },
}

fn spawn_stage(
    mut commands: Commands,
    mut assets: ResMut<StageAssets>,
    session: Res<SessionConfig>,
    server: Res<AssetServer>,
    mut fx: ResMut<StageFx>,
) {
    *fx = StageFx::default();

    let skin = StageSkin::from_stage_index(session.stage_index);
    let f1 = fighter_at(session.p1_fighter);
    let f2 = fighter_at(session.p2_fighter);
    // Only queue stage + VFX + the two on-screen fighters (not all 9 sheets).
    ensure_battle_assets(&mut assets, &server, f1.folder, f2.folder, skin);

    // Backdrop: far scenery only. Sink so painted ridges sit under the tile platform.
    let bg_h = 900.0;
    let bg_w = 1800.0;
    let bg_center_y = GROUND_Y - bg_h * 0.18;
    commands.spawn((
        StageRoot,
        Sprite {
            image: stage_bg_handle(&assets, skin),
            custom_size: Some(Vec2::new(bg_w, bg_h)),
            color: skin.bg_tint(),
            ..default()
        },
        Transform::from_xyz(0.0, bg_center_y, -20.0),
    ));

    // Solid stage body under the foot line (covers leftover green under feet).
    commands.spawn((
        StageRoot,
        Sprite {
            color: skin.body_color(),
            custom_size: Some(Vec2::new(2000.0, 220.0)),
            ..default()
        },
        Anchor::TOP_CENTER,
        Transform::from_xyz(0.0, GROUND_Y, -8.0),
    ));
    // Slightly lighter lip just under grass tiles
    commands.spawn((
        StageRoot,
        Sprite {
            color: skin.lip_color(),
            custom_size: Some(Vec2::new(2000.0, 14.0)),
            ..default()
        },
        Anchor::TOP_CENTER,
        Transform::from_xyz(0.0, GROUND_Y, -7.0),
    ));

    // Grass / dirt tiles: TOP edge = GROUND_Y (same as visual feet).
    let ground_tint = skin.ground_tint();
    for i in -12..=12 {
        commands.spawn((
            StageRoot,
            Sprite {
                image: assets.ground.clone(),
                custom_size: Some(Vec2::new(TILE_W, TILE_H)),
                color: ground_tint,
                ..default()
            },
            Anchor::TOP_CENTER,
            Transform::from_xyz(i as f32 * (TILE_W - 8.0), GROUND_Y, -5.0),
        ));
    }

    // Soft contact shadow under each fighter home (helps "planted" feel).
    for x in [P1_HOME_X, P2_HOME_X] {
        commands.spawn((
            StageRoot,
            Sprite {
                color: Color::srgba(0.0, 0.0, 0.0, 0.40),
                custom_size: Some(Vec2::new(110.0, 16.0)),
                ..default()
            },
            Anchor::CENTER,
            Transform::from_xyz(x, GROUND_Y - 2.0, -3.0),
        ));
    }

    spawn_fighter(
        &mut commands,
        Side::P1,
        P1_HOME_X,
        anim_for(&assets, f1.folder),
        anim_slot(f1.folder),
        foot_pad_frac(f1.folder),
        f1.tint,
    );
    spawn_fighter(
        &mut commands,
        Side::P2,
        P2_HOME_X,
        anim_for(&assets, f2.folder),
        anim_slot(f2.folder),
        foot_pad_frac(f2.folder),
        f2.tint,
    );

    commands.spawn((
        StageRoot,
        HitSpark,
        Sprite {
            image: assets.spark.clone(),
            custom_size: Some(Vec2::new(48.0, 48.0)),
            color: Color::srgba(1.0, 1.0, 1.0, 0.0),
            ..default()
        },
        Anchor::CENTER,
        Transform::from_xyz(0.0, GROUND_Y + 70.0, 5.0),
        Visibility::Hidden,
    ));
}

fn anim_for<'a>(assets: &'a StageAssets, folder: &str) -> &'a AnimSet {
    let idx = anim_slot(folder);
    assets
        .sets
        .get(idx)
        .and_then(|o| o.as_ref())
        .or_else(|| assets.sets.iter().find_map(|o| o.as_ref()))
        .expect("fighter anim set must be loaded via ensure_battle_assets")
}

fn spawn_fighter(
    commands: &mut Commands,
    side: Side,
    home_x: f32,
    anim: &AnimSet,
    anim_slot: usize,
    foot_pad: f32,
    tint: Color,
) {
    let flip = side == Side::P2;
    let img = anim.idle.first().cloned().unwrap_or_default();
    let y = planted_y(foot_pad);
    commands.spawn((
        StageRoot,
        FighterActor {
            side,
            home_x,
            motion: Motion::Idle,
            frame: 0,
            frame_t: 0.0,
            bob_t: 0.0,
            trail_cd: 0.0,
            anim_slot,
            foot_pad,
            base_tint: tint,
        },
        Sprite {
            image: img,
            custom_size: Some(Vec2::new(FIGHTER_W, FIGHTER_H)),
            flip_x: flip,
            color: tint,
            ..default()
        },
        // Bottom of the PNG is not the boot — `planted_y` sinks by foot_pad.
        Anchor::BOTTOM_CENTER,
        Transform::from_xyz(home_x, y, 1.0),
    ));
}

fn cleanup_stage(mut commands: Commands, q: Query<Entity, With<StageRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

/// Convert ActiveBattle pose / finish into stage choreography.
fn drive_stage_from_battle(
    battle: Res<ActiveBattle>,
    mut fx: ResMut<StageFx>,
    mut fighters: Query<&mut FighterActor>,
) {
    let sig = pose_sig(&battle);
    if sig == fx.last_sig {
        return;
    }
    fx.last_sig = sig;

    let p1_pose = battle.p1_pose;
    let p2_pose = battle.p2_pose;

    // 超必杀 — motion depends on the fighter's skill (not always a dash).
    if p1_pose == FighterPose::Super || p2_pose == FighterPose::Super {
        let att = if p1_pose == FighterPose::Super {
            Side::P1
        } else {
            Side::P2
        };
        let kind = fighter_for_side(battle.p1_fighter, battle.p2_fighter, att).super_kind;
        for mut f in &mut fighters {
            if f.side == att {
                f.motion = match kind.motion_style() {
                    SuperMotionStyle::Rush => Motion::SuperLeap { t: 0.0 },
                    SuperMotionStyle::Cast => Motion::SuperCast { t: 0.0, kind },
                    SuperMotionStyle::Slam => Motion::SuperSlam { t: 0.0 },
                    SuperMotionStyle::Blink => Motion::SuperBlink { t: 0.0, phase: 0 },
                };
                f.frame = 0;
            }
        }
        fx.shake = 0.55;
        fx.multi_spark = 1.2;
        fx.zoom_punch = 0.5;
        // Start multi-wave volleys for projectile supers (also filled by consume_super_fx).
        if !matches!(kind.motion_style(), SuperMotionStyle::Rush) {
            fx.super_volley = Some(SuperVolley {
                kind,
                owner: att,
                t: 0.0,
                next_wave: 0.0,
                end: 1.05,
                waves_fired: 0,
            });
        }
        return;
    }

    // Finish poses win
    if matches!(p1_pose, FighterPose::Win) || matches!(p2_pose, FighterPose::Win) {
        for mut f in &mut fighters {
            if (f.side == Side::P1 && p1_pose == FighterPose::Win)
                || (f.side == Side::P2 && p2_pose == FighterPose::Win)
            {
                f.motion = Motion::Victory { t: 0.0 };
                f.frame = 0;
            } else if (f.side == Side::P1 && p1_pose == FighterPose::Lose)
                || (f.side == Side::P2 && p2_pose == FighterPose::Lose)
            {
                f.motion = Motion::Defeat { t: 0.0 };
                f.frame = 0;
            }
        }
        fx.shake = 0.4;
        fx.multi_spark = 0.6;
        return;
    }

    // Attack: one side Attack, other Hurt
    let attacker = if p1_pose == FighterPose::Attack {
        Some(Side::P1)
    } else if p2_pose == FighterPose::Attack {
        Some(Side::P2)
    } else {
        None
    };

    if let Some(att) = attacker {
        let strike_x = match att {
            Side::P1 => P2_HOME_X - STRIKE_GAP,
            Side::P2 => P1_HOME_X + STRIKE_GAP,
        };
        for mut f in &mut fighters {
            if f.side == att {
                f.motion = Motion::DashIn { target_x: strike_x };
                f.frame = 0;
            }
        }
        fx.shake = 0.12;
        return;
    }

    // Guard (block) — hold ground, cyan flash via tint in sync
    if p1_pose == FighterPose::Guard {
        for mut f in &mut fighters {
            if f.side == Side::P1 {
                f.motion = Motion::Stumble { t: 0.0 }; // brief brace using existing frames
                f.frame = 0;
            }
        }
    }
    if p2_pose == FighterPose::Guard {
        for mut f in &mut fighters {
            if f.side == Side::P2 {
                f.motion = Motion::Stumble { t: 0.0 };
                f.frame = 0;
            }
        }
    }

    // Wrong: hurt only (no attack) → stumble
    if p1_pose == FighterPose::Hurt
        && p2_pose != FighterPose::Attack
        && p2_pose != FighterPose::Super
        && p2_pose != FighterPose::Guard
    {
        for mut f in &mut fighters {
            if f.side == Side::P1 {
                f.motion = Motion::Stumble { t: 0.0 };
                f.frame = 0;
            }
        }
    }
    if p2_pose == FighterPose::Hurt
        && p1_pose != FighterPose::Attack
        && p1_pose != FighterPose::Super
        && p1_pose != FighterPose::Guard
    {
        for mut f in &mut fighters {
            if f.side == Side::P2 {
                f.motion = Motion::Stumble { t: 0.0 };
                f.frame = 0;
            }
        }
    }
}

fn pose_sig(b: &ActiveBattle) -> u64 {
    let mut s = 0u64;
    s |= pose_bits(b.p1_pose) as u64;
    s |= (pose_bits(b.p2_pose) as u64) << 8;
    s |= (b.stats_correct as u64) << 16;
    s |= (b.stats_wrong as u64) << 32;
    s |= ((b.super_flash > 0.5) as u64) << 48;
    s |= ((b.hit_flash > 0.2) as u64) << 49;
    s
}

fn pose_bits(p: FighterPose) -> u8 {
    match p {
        FighterPose::Idle => 0,
        FighterPose::Attack => 1,
        FighterPose::Hurt => 2,
        FighterPose::Win => 3,
        FighterPose::Lose => 4,
        FighterPose::Super => 5,
        FighterPose::Guard => 6,
    }
}

fn spawn_impact_disc(
    commands: &mut Commands,
    white: &Handle<Image>,
    x: f32,
    y: f32,
    z: f32,
    size: f32,
    color: Color,
    life: f32,
) {
    spawn_impact_piece(
        commands,
        white,
        x,
        y,
        z,
        Vec2::splat(size),
        color,
        life,
        Vec2::ZERO,
        0.0,
        2.4,
    );
}

fn spawn_impact_piece(
    commands: &mut Commands,
    white: &Handle<Image>,
    x: f32,
    y: f32,
    z: f32,
    size: Vec2,
    color: Color,
    life: f32,
    vel: Vec2,
    spin: f32,
    grow: f32,
) {
    commands.spawn((
        StageRoot,
        HitBurst {
            frames: Vec::new(),
            idx: 0,
            t: 0.0,
            frame_dt: 0.05,
            base_scale: size.x.max(size.y),
            life,
            is_disc: true,
            vel,
            spin,
            grow,
        },
        Sprite {
            image: white.clone(),
            color,
            custom_size: Some(size),
            ..default()
        },
        Anchor::CENTER,
        Transform::from_xyz(x, y, z),
    ));
}

fn spawn_impact_cross(
    commands: &mut Commands,
    white: &Handle<Image>,
    x: f32,
    y: f32,
    size: f32,
    color: Color,
) {
    spawn_impact_piece(
        commands,
        white,
        x,
        y,
        16.0,
        Vec2::new(size * 1.6, size * 0.18),
        color,
        0.22,
        Vec2::ZERO,
        0.0,
        1.6,
    );
    spawn_impact_piece(
        commands,
        white,
        x,
        y,
        16.0,
        Vec2::new(size * 0.18, size * 1.6),
        color,
        0.22,
        Vec2::ZERO,
        0.0,
        1.6,
    );
}

fn spawn_impact_slash(
    commands: &mut Commands,
    white: &Handle<Image>,
    x: f32,
    y: f32,
    size: f32,
    color: Color,
) {
    for (ang, thick) in [(0.55_f32, 0.14), (-0.55, 0.14), (0.0, 0.1)] {
        spawn_impact_piece(
            commands,
            white,
            x,
            y,
            16.0,
            Vec2::new(size * 1.8, size * thick),
            color,
            0.26,
            Vec2::ZERO,
            ang,
            1.4,
        );
    }
}

fn spawn_impact_rings(
    commands: &mut Commands,
    white: &Handle<Image>,
    x: f32,
    y: f32,
    size: f32,
    core: Color,
    mid: Color,
    rim: Color,
) {
    // Hollow-ish look: large rim then mid then core (all expand at different rates).
    spawn_impact_piece(
        commands,
        white,
        x,
        y,
        11.0,
        Vec2::splat(size * 0.35),
        rim,
        0.34,
        Vec2::ZERO,
        0.0,
        3.2,
    );
    spawn_impact_piece(
        commands,
        white,
        x,
        y,
        11.5,
        Vec2::splat(size * 0.22),
        mid,
        0.3,
        Vec2::ZERO,
        0.0,
        2.6,
    );
    spawn_impact_piece(
        commands,
        white,
        x,
        y,
        12.0,
        Vec2::splat(size * 0.12),
        core,
        0.26,
        Vec2::ZERO,
        0.0,
        1.8,
    );
}

fn spawn_impact_scatter(
    commands: &mut Commands,
    white: &Handle<Image>,
    x: f32,
    y: f32,
    size: f32,
    colors: [Color; 3],
) {
    spawn_impact_disc(commands, white, x, y, 12.0, size * 0.18, colors[0], 0.28);
    for i in 0..6 {
        let a = i as f32 * 0.628 + 0.2;
        let speed = 180.0 + (i % 3) as f32 * 70.0;
        let c = colors[i % 3];
        let s = size * (0.08 + (i % 4) as f32 * 0.02);
        spawn_impact_piece(
            commands,
            white,
            x,
            y,
            15.0,
            Vec2::splat(s),
            c,
            0.32 + (i % 3) as f32 * 0.04,
            Vec2::new(a.cos() * speed, a.sin() * speed * 0.7 + 40.0),
            a * 0.5,
            0.6,
        );
    }
}

fn spawn_impact_pillar(
    commands: &mut Commands,
    white: &Handle<Image>,
    x: f32,
    y: f32,
    size: f32,
    core: Color,
    mid: Color,
) {
    spawn_impact_piece(
        commands,
        white,
        x,
        y + size * 0.15,
        12.0,
        Vec2::new(size * 0.28, size * 1.3),
        mid,
        0.32,
        Vec2::new(0.0, 80.0),
        0.0,
        1.2,
    );
    spawn_impact_piece(
        commands,
        white,
        x,
        y,
        13.0,
        Vec2::splat(size * 0.22),
        core,
        0.28,
        Vec2::ZERO,
        0.0,
        2.0,
    );
    spawn_impact_cross(commands, white, x, y, size * 0.35, core);
}

fn spawn_impact_star(
    commands: &mut Commands,
    white: &Handle<Image>,
    x: f32,
    y: f32,
    size: f32,
    core: Color,
    mid: Color,
) {
    spawn_impact_disc(commands, white, x, y, 12.0, size * 0.2, core, 0.3);
    for i in 0..8 {
        let a = i as f32 * (std::f32::consts::TAU / 8.0);
        spawn_impact_piece(
            commands,
            white,
            x,
            y,
            14.0,
            Vec2::new(size * 0.9, size * 0.1),
            if i % 2 == 0 { core } else { mid },
            0.28,
            Vec2::new(a.cos() * 40.0, a.sin() * 40.0),
            a,
            1.5,
        );
    }
}

fn palette_colors(kind: HitFxKind, palette: u8) -> (Color, Color, Color) {
    match kind {
        HitFxKind::Guard => (
            Color::srgba(0.95, 1.0, 1.0, 1.0),
            Color::srgba(0.35, 0.9, 1.0, 0.95),
            Color::srgba(0.15, 0.55, 1.0, 0.75),
        ),
        HitFxKind::Super => match palette % 3 {
            0 => (
                Color::srgba(1.0, 0.95, 1.0, 1.0),
                Color::srgba(1.0, 0.25, 0.9, 0.98),
                Color::srgba(0.7, 0.1, 1.0, 0.85),
            ),
            1 => (
                Color::srgba(1.0, 1.0, 0.85, 1.0),
                Color::srgba(1.0, 0.85, 0.15, 0.98),
                Color::srgba(1.0, 0.4, 0.05, 0.85),
            ),
            _ => (
                Color::srgba(0.9, 1.0, 1.0, 1.0),
                Color::srgba(0.3, 1.0, 0.85, 0.98),
                Color::srgba(0.1, 0.5, 1.0, 0.85),
            ),
        },
        HitFxKind::Heavy => match palette % 5 {
            0 | 2 => (
                Color::srgba(1.0, 1.0, 0.9, 1.0),
                Color::srgba(1.0, 0.55, 0.12, 0.98),
                Color::srgba(1.0, 0.2, 0.05, 0.8),
            ),
            3 => (
                Color::srgba(1.0, 0.95, 0.85, 1.0),
                Color::srgba(1.0, 0.35, 0.1, 0.98),
                Color::srgba(0.85, 0.05, 0.05, 0.85),
            ),
            4 => (
                Color::srgba(1.0, 0.9, 1.0, 1.0),
                Color::srgba(1.0, 0.3, 0.55, 0.98),
                Color::srgba(0.9, 0.1, 0.25, 0.85),
            ),
            _ => (
                Color::srgba(1.0, 0.95, 0.7, 1.0),
                Color::srgba(1.0, 0.7, 0.15, 0.98),
                Color::srgba(0.95, 0.35, 0.05, 0.8),
            ),
        },
        HitFxKind::Light => match palette % 8 {
            0 | 6 => (
                Color::srgba(1.0, 1.0, 0.95, 1.0),
                Color::srgba(1.0, 0.92, 0.25, 0.95),
                Color::srgba(1.0, 0.55, 0.1, 0.75),
            ),
            1 => (
                Color::srgba(1.0, 0.95, 1.0, 1.0),
                Color::srgba(0.95, 0.55, 1.0, 0.95),
                Color::srgba(0.65, 0.2, 1.0, 0.75),
            ),
            2 => (
                Color::srgba(0.95, 1.0, 1.0, 1.0),
                Color::srgba(0.45, 0.95, 1.0, 0.95),
                Color::srgba(0.2, 0.55, 1.0, 0.75),
            ),
            3 => (
                Color::srgba(1.0, 0.95, 0.9, 1.0),
                Color::srgba(1.0, 0.45, 0.25, 0.95),
                Color::srgba(0.95, 0.2, 0.1, 0.75),
            ),
            4 => (
                Color::srgba(1.0, 0.9, 0.95, 1.0),
                Color::srgba(1.0, 0.35, 0.55, 0.95),
                Color::srgba(0.9, 0.1, 0.35, 0.75),
            ),
            5 => (
                Color::srgba(0.95, 1.0, 0.9, 1.0),
                Color::srgba(0.55, 1.0, 0.35, 0.95),
                Color::srgba(0.2, 0.75, 0.15, 0.75),
            ),
            _ => (
                Color::srgba(1.0, 0.98, 0.85, 1.0),
                Color::srgba(1.0, 0.8, 0.2, 0.95),
                Color::srgba(0.95, 0.5, 0.1, 0.75),
            ),
        },
    }
}

/// Play queued FX only when it should not wait (guard), or when force-fired at contact.
fn consume_hit_fx(
    mut commands: Commands,
    mut battle: ResMut<ActiveBattle>,
    assets: Res<StageAssets>,
    mut fx: ResMut<StageFx>,
) {
    let Some(req) = battle.pending_hit_fx else {
        return;
    };
    // Attacks stay queued until dash/super actually connects.
    if req.wait_for_contact {
        return;
    }
    let req = battle.pending_hit_fx.take().unwrap();
    // Guard has no dash→strike; freeze immediately so feedback still lands.
    if matches!(req.kind, HitFxKind::Guard) {
        if battle.pending_hitstop > 0.0 {
            battle.hitstop = battle.hitstop.max(battle.pending_hitstop);
            battle.pending_hitstop = 0.0;
        } else {
            battle.hitstop = battle.hitstop.max(0.12);
        }
    }
    spawn_hit_fx_at(
        &mut commands,
        &assets,
        &mut fx,
        req.kind,
        req.world_x,
        req.style,
        req.palette,
    );
}

fn consume_super_fx(
    mut commands: Commands,
    mut battle: ResMut<ActiveBattle>,
    assets: Res<StageAssets>,
    mut fx: ResMut<StageFx>,
    win_perf: Res<WindowPerf>,
    particles: Query<(), With<SuperParticle>>,
) {
    let Some(req) = battle.pending_super_fx.take() else {
        return;
    };
    fx.shake = fx.shake.max(0.55);
    fx.zoom_punch = fx.zoom_punch.max(0.55);
    // Ensure volley state exists for multi-wave cast supers.
    if fx.super_volley.is_none() && !matches!(req.kind.motion_style(), SuperMotionStyle::Rush) {
        fx.super_volley = Some(SuperVolley {
            kind: req.kind,
            owner: req.owner,
            t: 0.0,
            next_wave: 0.0,
            end: 1.05,
            waves_fired: 0,
        });
    }
    let mut live = particles.iter().count() as u32;
    // Immediate first wave so impact is instant.
    spawn_super_wave(
        &mut commands,
        &assets,
        req.kind,
        req.owner,
        0,
        &mut live,
        super_particle_cap(&win_perf),
    );
}

fn tick_super_volleys(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<StageAssets>,
    mut fx: ResMut<StageFx>,
    battle: Res<ActiveBattle>,
    win_perf: Res<WindowPerf>,
    particles: Query<(), With<SuperParticle>>,
) {
    // Pause wave spawn during hitstop so it freezes with the impact beat.
    if battle.hitstop > 0.0 {
        return;
    }
    let Some(mut volley) = fx.super_volley.take() else {
        return;
    };
    volley.t += time.delta_secs();
    let mut live = particles.iter().count() as u32;
    let cap = super_particle_cap(&win_perf);
    // Cap waves (was 8) — multi-wave supers were the main particle flood.
    // Large windows (4K maximize): fewer waves to protect frame time.
    let max_waves = if win_perf.is_heavy() { 3 } else { 4 };
    while volley.t >= volley.next_wave && volley.waves_fired < max_waves {
        spawn_super_wave(
            &mut commands,
            &assets,
            volley.kind,
            volley.owner,
            volley.waves_fired,
            &mut live,
            cap,
        );
        volley.waves_fired += 1;
        volley.next_wave += 0.14;
    }
    if volley.t < volley.end {
        fx.super_volley = Some(volley);
    }
}

/// One "wave" of a super — projectiles fly from caster toward the foe when appropriate.
fn spawn_super_wave(
    commands: &mut Commands,
    assets: &StageAssets,
    kind: SuperKind,
    owner: Side,
    wave: u32,
    live: &mut u32,
    cap: u32,
) {
    let white = &assets.white;
    let vfx = &assets.super_vfx;
    let dir = match owner {
        Side::P1 => 1.0,
        Side::P2 => -1.0,
    };
    let owner_x = match owner {
        Side::P1 => P1_HOME_X,
        Side::P2 => P2_HOME_X,
    };
    let target_x = match owner {
        Side::P1 => P2_HOME_X,
        Side::P2 => P1_HOME_X,
    };
    let y0 = GROUND_Y + 95.0;
    let w = wave as f32;

    match kind {
        SuperKind::FrostLance => {
            // Ice crystals / sparks fly from caster → foe (image + ice tint).
            for i in 0..5 {
                let y = GROUND_Y + 50.0 + i as f32 * 28.0 + w * 8.0;
                let spread = (i as f32 - 2.0) * 42.0;
                let speed = 500.0 + (i % 3) as f32 * 55.0 + w * 25.0;
                let img = SuperVfxPack::pick(&vfx.spark, i + wave, white);
                spawn_super_particle_capped(
                    commands,
                    live,
                    cap,
                    img,
                    owner_x + dir * 30.0,
                    y,
                    Vec2::splat(55.0 + (i % 3) as f32 * 12.0),
                    Color::srgba(0.55, 0.9, 1.0, 0.98),
                    Vec2::new(dir * speed, spread * 0.35),
                    0.9,
                    0.2 * (i as f32 - 2.0),
                    0.0,
                );
            }
            if wave.is_multiple_of(2) {
                spawn_super_particle_capped(
                    commands,
                    live,
                    cap,
                    SuperVfxPack::pick(&vfx.magic, wave, white),
                    target_x,
                    y0,
                    Vec2::splat(70.0 + w * 10.0),
                    Color::srgba(0.7, 0.95, 1.0, 0.9),
                    Vec2::ZERO,
                    0.32,
                    0.0,
                    0.0,
                );
            }
        }
        SuperKind::GiftRain => {
            for i in 0..4 {
                let x = target_x - 70.0 + i as f32 * 40.0 + w * 12.0 - 20.0;
                let colors = [
                    Color::srgb(1.0, 0.25, 0.25),
                    Color::srgb(0.25, 0.85, 0.35),
                    Color::srgb(1.0, 0.9, 0.2),
                    Color::srgb(0.35, 0.55, 1.0),
                ];
                spawn_super_particle_capped(
                    commands,
                    live,
                    cap,
                    SuperVfxPack::pick(&vfx.gift, i + wave, white),
                    x,
                    260.0 + (i % 3) as f32 * 20.0,
                    Vec2::splat(36.0 + (i % 2) as f32 * 8.0),
                    colors[((i as usize) + (wave as usize)) % 4],
                    Vec2::new((i as f32 - 1.5) * 20.0, -320.0 - i as f32 * 15.0),
                    1.05,
                    1.5,
                    450.0,
                );
            }
        }
        SuperKind::SnowBomb => {
            for i in 0..4 {
                let x = target_x - 70.0 + i as f32 * 40.0 + (w - 2.0) * 10.0;
                spawn_super_particle_capped(
                    commands,
                    live,
                    cap,
                    SuperVfxPack::pick(&vfx.circle, i + wave, white),
                    x,
                    280.0,
                    Vec2::splat(40.0 + (i % 3) as f32 * 12.0),
                    Color::srgba(0.9, 0.97, 1.0, 0.95),
                    Vec2::new(0.0, -360.0 - i as f32 * 20.0),
                    0.95,
                    0.0,
                    500.0,
                );
            }
        }
        SuperKind::Inferno => {
            for i in 0..4 {
                let x = target_x - 50.0 + i as f32 * 30.0;
                spawn_super_particle_capped(
                    commands,
                    live,
                    cap,
                    SuperVfxPack::pick(&vfx.flame, i + wave, white),
                    x,
                    GROUND_Y + 20.0,
                    Vec2::splat(48.0 + w * 8.0 + i as f32 * 6.0),
                    Color::srgba(1.0, 0.75, 0.35, 0.98),
                    Vec2::new(0.0, 180.0 + w * 25.0),
                    0.6,
                    0.0,
                    -15.0,
                );
            }
        }
        SuperKind::ThunderGrid => {
            let x = target_x - 100.0 + (wave as f32 * 55.0) % 200.0;
            spawn_super_particle_capped(
                commands,
                live,
                cap,
                SuperVfxPack::pick(&vfx.light, wave, white),
                x,
                GROUND_Y + 150.0,
                Vec2::new(40.0, 220.0),
                Color::srgba(0.85, 0.95, 1.0, 0.95),
                Vec2::ZERO,
                0.35,
                0.0,
                0.0,
            );
            spawn_super_particle_capped(
                commands,
                live,
                cap,
                SuperVfxPack::pick(&vfx.muzzle, wave, white),
                x,
                GROUND_Y + 200.0,
                Vec2::splat(70.0),
                Color::srgba(1.0, 1.0, 0.55, 0.95),
                Vec2::new(0.0, -20.0),
                0.3,
                0.0,
                0.0,
            );
        }
        SuperKind::CherryStorm | SuperKind::LeafDance => {
            let is_leaf = matches!(kind, SuperKind::LeafDance);
            for i in 0..6 {
                let y = GROUND_Y + 60.0 + i as f32 * 26.0;
                let c = if is_leaf {
                    Color::srgba(0.45, 1.0, 0.4, 0.95)
                } else {
                    Color::srgba(1.0, 0.55 + (i % 3) as f32 * 0.12, 0.78, 0.95)
                };
                spawn_super_particle_capped(
                    commands,
                    live,
                    cap,
                    SuperVfxPack::pick(&vfx.twirl, i + wave, white),
                    owner_x + dir * 20.0,
                    y,
                    Vec2::splat(42.0 + (i % 3) as f32 * 8.0),
                    c,
                    Vec2::new(dir * (300.0 + i as f32 * 25.0), (i as f32 - 2.5) * 30.0),
                    0.95,
                    4.0 + i as f32 * 0.4,
                    30.0,
                );
            }
        }
        SuperKind::ArcaneOrb => {
            for i in 0..3 {
                let y = y0 - 30.0 + i as f32 * 28.0;
                spawn_super_particle_capped(
                    commands,
                    live,
                    cap,
                    SuperVfxPack::pick(&vfx.magic, i + wave, white),
                    owner_x + dir * 40.0,
                    y,
                    Vec2::splat(48.0),
                    Color::srgba(0.85, 0.55, 1.0, 0.98),
                    Vec2::new(dir * (420.0 + w * 30.0), (i as f32 - 1.0) * 40.0),
                    0.8,
                    2.0,
                    0.0,
                );
            }
            if wave >= 2 {
                for i in 0..5 {
                    let a = i as f32 * 1.256 + w;
                    spawn_super_particle_capped(
                        commands,
                        live,
                        cap,
                        SuperVfxPack::pick(&vfx.star, i, white),
                        target_x,
                        y0,
                        Vec2::splat(36.0),
                        Color::srgba(0.95, 0.6, 1.0, 0.95),
                        Vec2::new(a.cos() * 180.0, a.sin() * 140.0),
                        0.55,
                        a,
                        0.0,
                    );
                }
            }
        }
        SuperKind::GoldBurst => {
            for i in 0..5 {
                let a = i as f32 * 1.256 + w * 0.3;
                spawn_super_particle_capped(
                    commands,
                    live,
                    cap,
                    SuperVfxPack::pick(&vfx.star, i + wave, white),
                    target_x,
                    y0,
                    Vec2::splat(32.0 + (i % 3) as f32 * 8.0),
                    Color::srgba(1.0, 0.9, 0.25, 0.98),
                    Vec2::new(a.cos() * (240.0 + w * 20.0), a.sin() * (240.0 + w * 20.0)),
                    0.75,
                    2.5,
                    90.0,
                );
            }
        }
        SuperKind::DarkWave => {
            for i in 0..3 {
                let x = owner_x + dir * (40.0 + wave as f32 * 50.0 + i as f32 * 30.0);
                spawn_super_particle_capped(
                    commands,
                    live,
                    cap,
                    SuperVfxPack::pick(&vfx.smoke, i + wave, white),
                    x,
                    y0,
                    Vec2::splat(80.0),
                    Color::srgba(0.45, 0.3, 0.75, 0.9),
                    Vec2::new(dir * 300.0, 0.0),
                    0.6,
                    0.0,
                    0.0,
                );
            }
        }
        SuperKind::BladeStorm => {
            for i in 0..4 {
                let y = GROUND_Y + 45.0 + i as f32 * 32.0;
                spawn_super_particle_capped(
                    commands,
                    live,
                    cap,
                    SuperVfxPack::pick(&vfx.slash, i + wave, white),
                    owner_x + dir * 25.0,
                    y,
                    Vec2::new(100.0, 48.0),
                    Color::srgba(0.9, 0.95, 1.0, 0.95),
                    Vec2::new(dir * (540.0 + w * 40.0), (i as f32 - 1.5) * 15.0),
                    0.7,
                    0.0,
                    0.0,
                );
            }
        }
        SuperKind::EarthSmash => {
            for i in 0..4 {
                let x = target_x - 60.0 + i as f32 * 30.0;
                spawn_super_particle_capped(
                    commands,
                    live,
                    cap,
                    SuperVfxPack::pick(&vfx.dirt, i + wave, white),
                    x,
                    GROUND_Y + 20.0,
                    Vec2::splat(40.0 + i as f32 * 6.0),
                    Color::srgba(0.9, 0.7, 0.35, 0.95),
                    Vec2::new((i as f32 - 1.5) * 40.0, 170.0 + w * 20.0),
                    0.7,
                    0.4,
                    450.0,
                );
            }
        }
        SuperKind::ShadowStep => {
            for i in 0..3 {
                spawn_super_particle_capped(
                    commands,
                    live,
                    cap,
                    SuperVfxPack::pick(&vfx.smoke, i + wave, white),
                    target_x - dir * 40.0 + i as f32 * 20.0,
                    y0,
                    Vec2::splat(70.0),
                    Color::srgba(0.4, 0.3, 0.65, 0.85),
                    Vec2::new(dir * 80.0, 0.0),
                    0.45,
                    0.0,
                    0.0,
                );
            }
        }
        SuperKind::FreedomRush | SuperKind::StarKick | SuperKind::PowerLeap => {
            if wave == 0 {
                for i in 0..8 {
                    let a = i as f32 * (std::f32::consts::TAU / 8.0);
                    spawn_super_particle_capped(
                        commands,
                        live,
                        cap,
                        SuperVfxPack::pick(&vfx.star, i as u32, white),
                        target_x,
                        y0,
                        Vec2::splat(50.0),
                        Color::srgba(1.0, 0.95, 0.45, 0.98),
                        Vec2::new(a.cos() * 260.0, a.sin() * 260.0),
                        0.6,
                        a,
                        0.0,
                    );
                }
                spawn_super_particle_capped(
                    commands,
                    live,
                    cap,
                    vfx.flare.clone(),
                    target_x,
                    y0,
                    Vec2::splat(100.0),
                    Color::srgba(1.0, 1.0, 0.8, 0.9),
                    Vec2::ZERO,
                    0.35,
                    0.0,
                    0.0,
                );
            }
        }
    }
}

fn spawn_super_particle(
    commands: &mut Commands,
    image: Handle<Image>,
    x: f32,
    y: f32,
    size: Vec2,
    color: Color,
    vel: Vec2,
    life: f32,
    spin: f32,
    gravity: f32,
) {
    // Soft cap: skip spawn if the scene is already dense (avoids frame spikes).
    // Callers that care about exact counts should check beforehand; this is a last guard.
    commands.spawn((
        StageRoot,
        SuperParticle {
            vel,
            life,
            max_life: life.max(0.05),
            spin,
            gravity,
        },
        Sprite {
            image,
            color,
            custom_size: Some(size),
            ..default()
        },
        Anchor::CENTER,
        Transform::from_xyz(x, y, 20.0),
    ));
}

#[inline]
fn super_particle_cap(perf: &WindowPerf) -> u32 {
    ((MAX_SUPER_PARTICLES as f32) * perf.fx_budget).round() as u32
}

#[inline]
fn afterimage_cap(perf: &WindowPerf) -> u32 {
    ((MAX_AFTERIMAGES as f32) * perf.fx_budget).round().max(2.0) as u32
}

/// Spawn super particles only while under the global cap.
fn spawn_super_particle_capped(
    commands: &mut Commands,
    live: &mut u32,
    cap: u32,
    image: Handle<Image>,
    x: f32,
    y: f32,
    size: Vec2,
    color: Color,
    vel: Vec2,
    life: f32,
    spin: f32,
    gravity: f32,
) {
    if *live >= cap {
        return;
    }
    *live += 1;
    spawn_super_particle(commands, image, x, y, size, color, vel, life, spin, gravity);
}

fn tick_super_particles(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut SuperParticle, &mut Sprite, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (e, mut p, mut sprite, mut tf) in &mut q {
        p.life -= dt;
        p.vel.y -= p.gravity * dt;
        tf.translation.x += p.vel.x * dt;
        tf.translation.y += p.vel.y * dt;
        if p.spin.abs() > 0.01 {
            tf.rotate_z(p.spin * dt);
        }
        let a = (p.life / p.max_life).clamp(0.0, 1.0);
        let mut c = sprite.color;
        c.set_alpha(a * 0.95);
        sprite.color = c;
        if p.life <= 0.0 {
            commands.entity(e).despawn();
        }
    }
}

fn spawn_hit_fx_at(
    commands: &mut Commands,
    assets: &StageAssets,
    fx: &mut StageFx,
    kind: HitFxKind,
    world_x: f32,
    style: HitFxStyle,
    palette: u8,
) {
    // Sizes are intentionally huge: source PNGs have ~70% transparent padding.
    // Borrow sheets by ref — avoid cloning entire frame vectors on every hit.
    let (sheet, size, shake): (&[Handle<Image>], f32, f32) = match kind {
        HitFxKind::Light => (&assets.hit_light, 360.0, 0.26),
        HitFxKind::Heavy => (&assets.hit_heavy, 500.0, 0.38),
        HitFxKind::Super => (&assets.hit_super, 660.0, 0.55),
        HitFxKind::Guard => (&assets.hit_guard, 400.0, 0.2),
    };
    let frames = sheet;
    fx.shake = fx.shake.max(shake);
    if matches!(kind, HitFxKind::Super | HitFxKind::Heavy | HitFxKind::Light) {
        fx.zoom_punch = fx.zoom_punch.max(0.4);
    }

    let y = GROUND_Y + 95.0;
    let (core, mid, rim) = palette_colors(kind, palette);

    match style {
        HitFxStyle::CrossBurst => {
            spawn_impact_disc(
                commands,
                &assets.white,
                world_x,
                y,
                12.0,
                size * 0.2,
                core,
                0.32,
            );
            spawn_impact_disc(
                commands,
                &assets.white,
                world_x,
                y,
                11.5,
                size * 0.4,
                mid,
                0.3,
            );
            spawn_impact_disc(
                commands,
                &assets.white,
                world_x,
                y,
                11.0,
                size * 0.7,
                rim,
                0.26,
            );
            spawn_impact_cross(commands, &assets.white, world_x, y, size * 0.5, core);
        }
        HitFxStyle::ShockRing | HitFxStyle::GuardRipple => {
            spawn_impact_rings(commands, &assets.white, world_x, y, size, core, mid, rim);
        }
        HitFxStyle::Slash => {
            spawn_impact_disc(
                commands,
                &assets.white,
                world_x,
                y,
                12.0,
                size * 0.18,
                core,
                0.28,
            );
            spawn_impact_slash(commands, &assets.white, world_x, y, size * 0.55, mid);
        }
        HitFxStyle::Scatter => {
            spawn_impact_scatter(commands, &assets.white, world_x, y, size, [core, mid, rim]);
        }
        HitFxStyle::Pillar => {
            spawn_impact_pillar(commands, &assets.white, world_x, y, size, core, mid);
        }
        HitFxStyle::Star => {
            spawn_impact_star(commands, &assets.white, world_x, y, size * 0.75, core, mid);
            spawn_impact_disc(
                commands,
                &assets.white,
                world_x,
                y,
                11.0,
                size * 0.55,
                rim,
                0.24,
            );
        }
    }

    if frames.is_empty() {
        return;
    }
    // Pick a sheet by ref, then store only a short window of frames (or one) to avoid
    // cloning dozens of image handles into every HitBurst entity.
    let sheet: &[Handle<Image>] = match (kind, palette % 3) {
        (HitFxKind::Super, _) => &assets.hit_super,
        (HitFxKind::Guard, _) => &assets.hit_guard,
        (HitFxKind::Heavy, 1) if !assets.hit_super.is_empty() => &assets.hit_super,
        (HitFxKind::Heavy, _) => &assets.hit_heavy,
        (_, 1) if !assets.hit_heavy.is_empty() => &assets.hit_heavy,
        (_, 2) if !assets.hit_super.is_empty() => &assets.hit_super,
        _ => frames,
    };
    if sheet.is_empty() {
        return;
    }
    let start = ((palette as usize + sheet.len() / 2) % sheet.len()).min(sheet.len() - 1);
    let window: Vec<Handle<Image>> = sheet.iter().skip(start).take(4).cloned().collect();
    let tint = Color::srgba(
        (core.to_srgba().red * 0.35 + 0.65).min(1.0),
        (core.to_srgba().green * 0.35 + 0.65).min(1.0),
        (core.to_srgba().blue * 0.35 + 0.65).min(1.0),
        1.0,
    );
    let img = window[0].clone();
    let offset_x = if palette.is_multiple_of(2) {
        0.0
    } else {
        -24.0
    };
    commands.spawn((
        StageRoot,
        HitBurst {
            frames: window,
            idx: 0,
            t: 0.0,
            frame_dt: 0.048 + (palette % 3) as f32 * 0.006,
            base_scale: size * (0.9 + (palette % 3) as f32 * 0.08),
            life: 0.5,
            is_disc: false,
            vel: Vec2::new(0.0, 20.0 + (palette % 4) as f32 * 10.0),
            spin: if palette.is_multiple_of(2) { 0.0 } else { 0.8 },
            grow: 1.0,
        },
        Sprite {
            image: img,
            custom_size: Some(Vec2::splat(size)),
            color: tint,
            ..default()
        },
        Anchor::CENTER,
        Transform::from_xyz(world_x + offset_x, y, 13.0),
    ));
    // Second burst only on heavier hits (keeps light hits cheap).
    if matches!(kind, HitFxKind::Heavy | HitFxKind::Super) {
        let alt = if !assets.hit_light.is_empty() {
            &assets.hit_light
        } else {
            sheet
        };
        if !alt.is_empty() {
            let s2 = (start + 1) % alt.len();
            let one = alt[s2].clone();
            commands.spawn((
                StageRoot,
                HitBurst {
                    frames: vec![one.clone()],
                    idx: 0,
                    t: 0.0,
                    frame_dt: 0.045,
                    base_scale: size * 0.7,
                    life: 0.4,
                    is_disc: false,
                    vel: Vec2::new(30.0, -10.0),
                    spin: -0.5,
                    grow: 1.0,
                },
                Sprite {
                    image: one,
                    custom_size: Some(Vec2::splat(size * 0.7)),
                    color: Color::srgba(1.0, 1.0, 1.0, 0.9),
                    ..default()
                },
                Anchor::CENTER,
                Transform::from_xyz(world_x + 35.0, y - 15.0, 14.0),
            ));
        }
    }
}

/// Fire deferred attack FX + hitstop exactly when bodies meet.
fn fire_contact_impact(
    commands: &mut Commands,
    battle: &mut ActiveBattle,
    assets: &StageAssets,
    fx: &mut StageFx,
    contact_x: f32,
) {
    if battle.pending_hitstop > 0.0 {
        battle.hitstop = battle.hitstop.max(battle.pending_hitstop);
        battle.pending_hitstop = 0.0;
    } else {
        battle.hitstop = battle.hitstop.max(0.14);
    }
    // Strong flash timed with contact (not with the keypress).
    battle.screen_flash = battle.screen_flash.max(0.55);
    battle.hit_flash = battle.hit_flash.max(0.45);

    if let Some(req) = battle.pending_hit_fx.take() {
        spawn_hit_fx_at(
            commands,
            assets,
            fx,
            req.kind,
            contact_x,
            req.style,
            req.palette,
        );
    } else {
        spawn_hit_fx_at(
            commands,
            assets,
            fx,
            HitFxKind::Light,
            contact_x,
            HitFxStyle::CrossBurst,
            0,
        );
    }
}

fn tick_hit_bursts(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut HitBurst, &mut Sprite, &mut Transform)>,
) {
    // Keep sparks animating during hitstop so the impact is readable.
    let dt = time.delta_secs();
    for (e, mut burst, mut sprite, mut tf) in &mut q {
        burst.t += dt;
        burst.life -= dt;
        // Shared motion: scatter / rise / spin.
        if burst.vel != Vec2::ZERO {
            tf.translation.x += burst.vel.x * dt;
            tf.translation.y += burst.vel.y * dt;
            burst.vel *= 1.0 - 2.5 * dt;
        }
        if burst.spin.abs() > 0.001 {
            tf.rotate_z(burst.spin * dt);
        }
        if burst.is_disc {
            let max_life = 0.36_f32;
            let a = (burst.life / max_life).clamp(0.0, 1.0);
            let grow = 1.0 + (1.0 - a) * burst.grow.max(0.5);
            if let Some(sz) = sprite.custom_size {
                if (sz.x - sz.y).abs() > 1.0 {
                    // Bars / rays: lengthen slightly while fading.
                    sprite.custom_size = Some(sz * (1.0 + dt * 3.0 * burst.grow.max(0.5)));
                } else {
                    sprite.custom_size = Some(Vec2::splat(burst.base_scale * grow));
                }
            } else {
                sprite.custom_size = Some(Vec2::splat(burst.base_scale * grow));
            }
            let mut c = sprite.color;
            c.set_alpha(a * 0.95);
            sprite.color = c;
            if burst.life <= 0.0 {
                commands.entity(e).despawn();
            }
            continue;
        }
        if burst.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        if burst.t >= burst.frame_dt {
            burst.t = 0.0;
            burst.idx += 1;
            if burst.idx >= burst.frames.len() {
                commands.entity(e).despawn();
                continue;
            }
            sprite.image = burst.frames[burst.idx].clone();
            let grow = 1.0 + burst.idx as f32 * 0.1;
            sprite.custom_size = Some(Vec2::splat(burst.base_scale * grow));
        }
    }
}

fn tick_fighters(
    mut commands: Commands,
    time: Res<Time>,
    mut battle: ResMut<ActiveBattle>,
    assets: Res<StageAssets>,
    mut fx: ResMut<StageFx>,
    mut fighters: Query<(&mut FighterActor, &mut Transform)>,
    mut spark: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (With<HitSpark>, Without<FighterActor>),
    >,
    mut cam: Query<
        &mut Transform,
        (
            With<crate::app::present_scale::GameCamera>,
            Without<FighterActor>,
            Without<HitSpark>,
        ),
    >,
) {
    // Arcade hitstop: freeze fighter motion (camera shake still runs a bit).
    if battle.hitstop > 0.0 {
        let dt = time.delta_secs();
        if fx.shake > 0.0 {
            fx.shake = (fx.shake - dt * 0.35).max(0.0);
            let mag = fx.shake * 22.0;
            let t = time.elapsed_secs() * 55.0;
            if let Ok(mut c) = cam.single_mut() {
                c.translation.x = t.sin() * mag;
                c.translation.y = CAMERA_BASE_Y + t.cos() * mag * 0.55;
            }
        }
        return;
    }

    let dt = time.delta_secs();

    // Camera shake + super zoom punch.
    if fx.zoom_punch > 0.0 {
        fx.zoom_punch = (fx.zoom_punch - dt).max(0.0);
    }
    if fx.multi_spark > 0.0 {
        fx.multi_spark = (fx.multi_spark - dt).max(0.0);
    }
    if fx.shake > 0.0 {
        fx.shake = (fx.shake - dt).max(0.0);
        let mag = fx.shake * 14.0 + fx.zoom_punch * 8.0;
        let t = time.elapsed_secs() * 48.0;
        if let Ok(mut c) = cam.single_mut() {
            c.translation.x = t.sin() * mag;
            c.translation.y = CAMERA_BASE_Y + t.cos() * mag * 0.65;
            let z = 1.0 + fx.zoom_punch * 0.08;
            c.scale = Vec3::splat(z);
        }
    } else if let Ok(mut c) = cam.single_mut() {
        c.translation.x = 0.0;
        c.translation.y = CAMERA_BASE_Y;
        c.scale = Vec3::ONE;
    }

    // Snapshot positions for interaction
    let mut p1_x = P1_HOME_X;
    let mut p2_x = P2_HOME_X;
    let mut p1_striking = false;
    let mut p2_striking = false;

    // First pass: update motions (collect strike events)
    let mut start_kb: Option<(Side, f32)> = None;
    let mut spark_at: Option<f32> = None;

    for (mut actor, mut tf) in &mut fighters {
        actor.bob_t += dt;
        actor.frame_t += dt;

        // BottomCenter + foot_pad: visual soles stay on GROUND_Y.
        let floor = planted_y(actor.foot_pad);
        match actor.motion.clone() {
            Motion::Idle => {
                tf.translation.x += (actor.home_x - tf.translation.x) * (6.0 * dt).min(1.0);
                // Occasional tiny hop so the stage never feels frozen.
                let hop = {
                    let cycle = (actor.bob_t * 0.35).fract();
                    if cycle > 0.92 {
                        ((cycle - 0.92) / 0.08 * std::f32::consts::PI)
                            .sin()
                            .max(0.0)
                            * 6.0
                    } else {
                        0.0
                    }
                };
                tf.translation.y = floor + hop;
                let pulse = 1.0 + (actor.bob_t * 3.0).sin() * 0.02;
                let sway = (actor.bob_t * 1.7).sin() * 0.03;
                tf.scale = Vec3::new(1.0 + sway, pulse, 1.0);
                if actor.frame_t > 0.14 {
                    actor.frame_t = 0.0;
                    actor.frame = actor.frame.wrapping_add(1);
                }
            }
            Motion::DashIn { target_x } => {
                tf.scale = Vec3::ONE;
                let dir = (target_x - tf.translation.x).signum();
                tf.translation.x += dir * RUN_SPEED * dt;
                // Tiny hop while running (still near floor).
                tf.translation.y = floor + (actor.bob_t * 22.0).sin().abs() * 6.0;
                if actor.frame_t > 0.08 {
                    actor.frame_t = 0.0;
                    actor.frame = actor.frame.wrapping_add(1);
                }
                if (tf.translation.x - target_x).abs() < 12.0 {
                    tf.translation.x = target_x;
                    tf.translation.y = floor;
                    actor.motion = Motion::Strike { t: 0.0 };
                    actor.frame = 0;
                    actor.frame_t = 0.0;
                    let def = actor.side.opponent();
                    let kb_dir = match actor.side {
                        Side::P1 => 1.0,
                        Side::P2 => -1.0,
                    };
                    start_kb = Some((def, kb_dir * 380.0));
                    let cx = tf.translation.x + kb_dir * 40.0;
                    spark_at = Some(cx);
                    fx.spark_t = 0.4;
                    // VFX + hitstop only when fists meet — not while still dashing.
                    fire_contact_impact(&mut commands, &mut battle, &assets, &mut fx, cx);
                    if actor.side == Side::P1 {
                        p1_striking = true;
                    } else {
                        p2_striking = true;
                    }
                }
            }
            Motion::Strike { t } => {
                tf.scale = Vec3::ONE;
                let t = t + dt;
                tf.translation.y = floor;
                if actor.frame_t > 0.07 {
                    actor.frame_t = 0.0;
                    actor.frame = (actor.frame + 1).min(3);
                }
                if t > 0.28 {
                    actor.motion = Motion::DashBack;
                    actor.frame = 0;
                } else {
                    actor.motion = Motion::Strike { t };
                }
            }
            Motion::DashBack => {
                tf.scale = Vec3::ONE;
                let dir = (actor.home_x - tf.translation.x).signum();
                tf.translation.x += dir * RUN_SPEED * 0.9 * dt;
                tf.translation.y = floor + (actor.bob_t * 22.0).sin().abs() * 6.0;
                if actor.frame_t > 0.08 {
                    actor.frame_t = 0.0;
                    actor.frame = actor.frame.wrapping_add(1);
                }
                if (tf.translation.x - actor.home_x).abs() < 10.0 {
                    tf.translation.x = actor.home_x;
                    tf.translation.y = floor;
                    actor.motion = Motion::Idle;
                    actor.frame = 0;
                }
            }
            Motion::Knockback { vel, t } => {
                tf.scale = Vec3::ONE;
                let t = t + dt;
                let damp = (1.0 - t * 2.5).max(0.0);
                tf.translation.x += vel * damp * dt;
                // Short airborne arc then land.
                let arc = (t * std::f32::consts::PI / 0.45).sin().max(0.0) * 28.0;
                tf.translation.y = floor + arc;
                if actor.frame_t > 0.1 {
                    actor.frame_t = 0.0;
                    actor.frame = actor.frame.wrapping_add(1);
                }
                if t > 0.45 {
                    tf.translation.y = floor;
                    actor.motion = Motion::DashBack;
                    actor.frame = 0;
                } else {
                    actor.motion = Motion::Knockback { vel, t };
                }
            }
            Motion::Stumble { t } => {
                tf.scale = Vec3::ONE;
                let t = t + dt;
                let shake = (t * 40.0).sin() * 10.0 * (1.0 - t).max(0.0);
                tf.translation.x = actor.home_x + shake;
                tf.translation.y = floor;
                if actor.frame_t > 0.1 {
                    actor.frame_t = 0.0;
                    actor.frame = actor.frame.wrapping_add(1);
                }
                if t > 0.4 {
                    actor.motion = Motion::Idle;
                    actor.frame = 0;
                    tf.translation.x = actor.home_x;
                } else {
                    actor.motion = Motion::Stumble { t };
                }
            }
            Motion::SuperLeap { t } => {
                tf.scale = Vec3::new(1.15, 1.15, 1.0);
                let t = t + dt;
                // Jump arc in place, then rush.
                let h = (t * std::f32::consts::PI / 0.28).sin().max(0.0) * 90.0;
                tf.translation.y = floor + h;
                if actor.frame_t > 0.06 {
                    actor.frame_t = 0.0;
                    actor.frame = actor.frame.wrapping_add(1);
                }
                if t > 0.28 {
                    let target_x = match actor.side {
                        Side::P1 => P2_HOME_X - 40.0,
                        Side::P2 => P1_HOME_X + 40.0,
                    };
                    actor.motion = Motion::SuperRush { t: 0.0, target_x };
                    actor.frame = 0;
                } else {
                    actor.motion = Motion::SuperLeap { t };
                }
            }
            Motion::SuperRush { t, target_x } => {
                tf.scale = Vec3::new(1.25, 1.1, 1.0);
                let t = t + dt;
                let dir = (target_x - tf.translation.x).signum();
                tf.translation.x += dir * 980.0 * dt;
                tf.translation.y = floor + 12.0;
                actor.trail_cd = 0.0; // force trails
                if actor.frame_t > 0.05 {
                    actor.frame_t = 0.0;
                    actor.frame = actor.frame.wrapping_add(1);
                }
                if (tf.translation.x - target_x).abs() < 18.0 || t > 0.45 {
                    tf.translation.x = target_x;
                    actor.motion = Motion::SuperImpact { t: 0.0 };
                    actor.frame = 0;
                    let def = actor.side.opponent();
                    let kb_dir = match actor.side {
                        Side::P1 => 1.0,
                        Side::P2 => -1.0,
                    };
                    start_kb = Some((def, kb_dir * 520.0));
                    let cx = tf.translation.x;
                    spark_at = Some(cx);
                    fx.multi_spark = 0.9;
                    fx.spark_t = 0.55;
                    fire_contact_impact(&mut commands, &mut battle, &assets, &mut fx, cx);
                } else {
                    actor.motion = Motion::SuperRush { t, target_x };
                }
            }
            Motion::SuperImpact { t } => {
                let t = t + dt;
                tf.scale = Vec3::new(1.35 - t * 0.3, 1.35 - t * 0.3, 1.0);
                tf.translation.y = floor;
                if actor.frame_t > 0.07 {
                    actor.frame_t = 0.0;
                    actor.frame = (actor.frame + 1).min(3);
                }
                if t > 0.55 {
                    actor.motion = Motion::DashBack;
                    actor.frame = 0;
                    tf.scale = Vec3::ONE;
                } else {
                    actor.motion = Motion::SuperImpact { t };
                }
            }
            // Stay home — projectiles / area VFX do the attack.
            Motion::SuperCast { t, kind } => {
                let t = t + dt;
                tf.translation.x = actor.home_x;
                // Power pose: slight lift + pulse.
                let pulse = 1.0 + (t * 14.0).sin().abs() * 0.12;
                tf.scale = Vec3::new(pulse * 1.1, pulse * 1.15, 1.0);
                tf.translation.y = floor + (t * 10.0).sin().abs() * 12.0;
                if actor.frame_t > 0.07 {
                    actor.frame_t = 0.0;
                    actor.frame = actor.frame.wrapping_add(1);
                }
                // Hit reaction on foe mid-cast (when volleys land).
                if t > 0.35 && t - dt <= 0.35 {
                    let def = actor.side.opponent();
                    let kb_dir = match actor.side {
                        Side::P1 => 1.0,
                        Side::P2 => -1.0,
                    };
                    start_kb = Some((def, kb_dir * 280.0));
                    spark_at = Some(match actor.side {
                        Side::P1 => P2_HOME_X,
                        Side::P2 => P1_HOME_X,
                    });
                    fx.shake = fx.shake.max(0.4);
                    fx.spark_t = 0.4;
                }
                if t > 1.15 {
                    actor.motion = Motion::Idle;
                    actor.frame = 0;
                    tf.scale = Vec3::ONE;
                    tf.translation.y = floor;
                    let _ = kind;
                } else {
                    actor.motion = Motion::SuperCast { t, kind };
                }
            }
            Motion::SuperSlam { t } => {
                let t = t + dt;
                tf.translation.x = actor.home_x;
                // Jump then stomp.
                let h = if t < 0.35 {
                    (t / 0.35 * std::f32::consts::PI).sin() * 110.0
                } else {
                    0.0
                };
                tf.translation.y = floor + h;
                tf.scale = if (0.35..0.7).contains(&t) {
                    Vec3::new(1.35, 0.85, 1.0) // squash on impact
                } else {
                    Vec3::new(1.15, 1.2, 1.0)
                };
                if actor.frame_t > 0.07 {
                    actor.frame_t = 0.0;
                    actor.frame = actor.frame.wrapping_add(1);
                }
                if (t - dt..t).contains(&0.36) {
                    let def = actor.side.opponent();
                    let kb_dir = match actor.side {
                        Side::P1 => 1.0,
                        Side::P2 => -1.0,
                    };
                    start_kb = Some((def, kb_dir * 400.0));
                    spark_at = Some(match actor.side {
                        Side::P1 => P2_HOME_X,
                        Side::P2 => P1_HOME_X,
                    });
                    fx.shake = fx.shake.max(0.55);
                }
                if t > 0.95 {
                    actor.motion = Motion::Idle;
                    actor.frame = 0;
                    tf.scale = Vec3::ONE;
                    tf.translation.y = floor;
                } else {
                    actor.motion = Motion::SuperSlam { t };
                }
            }
            Motion::SuperBlink { t, phase } => {
                let t = t + dt;
                match phase {
                    0 => {
                        // Vanish
                        tf.scale = Vec3::new(1.0 - t * 2.0, 1.0 + t, 1.0).max(Vec3::splat(0.05));
                        if t > 0.2 {
                            let near = match actor.side {
                                Side::P1 => P2_HOME_X - 70.0,
                                Side::P2 => P1_HOME_X + 70.0,
                            };
                            tf.translation.x = near;
                            actor.motion = Motion::SuperBlink { t: 0.0, phase: 1 };
                            actor.frame = 0;
                        } else {
                            actor.motion = Motion::SuperBlink { t, phase: 0 };
                        }
                    }
                    1 => {
                        // Appear + slash
                        tf.scale = Vec3::new(1.2, 1.15, 1.0);
                        tf.translation.y = floor;
                        if actor.frame_t > 0.06 {
                            actor.frame_t = 0.0;
                            actor.frame = actor.frame.wrapping_add(1);
                        }
                        if t > 0.15 && t - dt <= 0.15 {
                            let def = actor.side.opponent();
                            let kb_dir = match actor.side {
                                Side::P1 => 1.0,
                                Side::P2 => -1.0,
                            };
                            start_kb = Some((def, kb_dir * 360.0));
                            spark_at = Some(tf.translation.x);
                            fx.shake = fx.shake.max(0.4);
                        }
                        if t > 0.45 {
                            actor.motion = Motion::SuperBlink { t: 0.0, phase: 2 };
                            actor.frame = 0;
                        } else {
                            actor.motion = Motion::SuperBlink { t, phase: 1 };
                        }
                    }
                    _ => {
                        // Return home
                        tf.translation.x +=
                            (actor.home_x - tf.translation.x) * (10.0 * dt).min(1.0);
                        tf.scale = Vec3::ONE;
                        if (tf.translation.x - actor.home_x).abs() < 8.0 || t > 0.35 {
                            tf.translation.x = actor.home_x;
                            actor.motion = Motion::Idle;
                            actor.frame = 0;
                        } else {
                            actor.motion = Motion::SuperBlink { t, phase: 2 };
                        }
                    }
                }
            }
            Motion::Victory { t } => {
                tf.scale = Vec3::ONE;
                let t = t + dt;
                tf.translation.x = actor.home_x;
                tf.translation.y = floor + (t * 6.0).sin().abs() * 28.0;
                if actor.frame_t > 0.1 {
                    actor.frame_t = 0.0;
                    actor.frame = actor.frame.wrapping_add(1);
                }
                actor.motion = Motion::Victory { t };
            }
            Motion::Defeat { t } => {
                tf.scale = Vec3::ONE;
                let t = t + dt;
                tf.translation.x = actor.home_x;
                tf.translation.y = floor;
                if actor.frame_t > 0.1 {
                    actor.frame_t = 0.0;
                    actor.frame = (actor.frame + 1).min(5);
                }
                actor.motion = Motion::Defeat { t };
            }
        }
        // Trail cadence while dashing / super.
        if matches!(
            actor.motion,
            Motion::DashIn { .. }
                | Motion::DashBack
                | Motion::SuperRush { .. }
                | Motion::SuperLeap { .. }
                | Motion::SuperBlink { .. }
                | Motion::SuperCast { .. }
        ) {
            actor.trail_cd = (actor.trail_cd - dt).max(0.0);
        }

        match actor.side {
            Side::P1 => p1_x = tf.translation.x,
            Side::P2 => p2_x = tf.translation.x,
        }
        let _ = (p1_striking, p2_striking, p1_x, p2_x);
    }

    if let Some((def, vel)) = start_kb {
        for (mut actor, _) in &mut fighters {
            if actor.side == def {
                actor.motion = Motion::Knockback { vel, t: 0.0 };
                actor.frame = 0;
            }
        }
    }

    // Small spark sprite at contact (main burst already spawned by fire_contact_impact).
    if let Ok((mut stf, mut sp, mut vis)) = spark.single_mut() {
        if let Some(x) = spark_at {
            stf.translation.x = x;
            stf.translation.y = GROUND_Y + 90.0;
            *vis = Visibility::Visible;
            sp.color = Color::srgba(1.0, 0.95, 0.5, 1.0);
            sp.custom_size = Some(Vec2::splat(160.0));
        }
        if fx.spark_t > 0.0 {
            fx.spark_t = (fx.spark_t - dt).max(0.0);
            let a = (fx.spark_t / 0.4).clamp(0.0, 1.0);
            sp.color.set_alpha(a);
            sp.custom_size = Some(Vec2::splat(120.0 + (1.0 - a) * 100.0));
            if fx.spark_t <= 0.0 {
                *vis = Visibility::Hidden;
            }
        }
    }
}

fn sync_fighter_sprites(
    assets: Res<StageAssets>,
    mut fighters: Query<(&FighterActor, &mut Sprite)>,
) {
    for (actor, mut sprite) in &mut fighters {
        let Some(set) = assets
            .sets
            .get(actor.anim_slot)
            .and_then(|o| o.as_ref())
            .or_else(|| assets.sets.iter().find_map(|o| o.as_ref()))
        else {
            continue;
        };
        let frames: &Vec<Handle<Image>> = match actor.motion {
            Motion::Idle => &set.idle,
            Motion::DashIn { .. } | Motion::DashBack | Motion::SuperRush { .. } => &set.walk,
            Motion::Strike { .. }
            | Motion::SuperImpact { .. }
            | Motion::SuperCast { .. }
            | Motion::SuperSlam { .. }
            | Motion::SuperBlink { phase: 1, .. } => &set.attack,
            Motion::SuperLeap { .. }
            | Motion::Victory { .. }
            | Motion::SuperBlink { phase: 0, .. } => &set.win,
            Motion::Knockback { .. } | Motion::Stumble { .. } => &set.hurt,
            Motion::Defeat { .. } | Motion::SuperBlink { .. } => &set.lose,
        };
        if frames.is_empty() {
            continue;
        }
        let idx = actor.frame % frames.len();
        sprite.image = frames[idx].clone();
        sprite.flip_x = actor.side == Side::P2;
        // Keep fighter select tint; pulse on super / guard / strike.
        sprite.color = match actor.motion {
            Motion::SuperLeap { .. }
            | Motion::SuperRush { .. }
            | Motion::SuperImpact { .. }
            | Motion::SuperSlam { .. }
            | Motion::SuperBlink { .. } => Color::srgb(1.0, 0.92, 0.55),
            Motion::SuperCast { kind, .. } => match kind {
                SuperKind::FrostLance | SuperKind::SnowBomb => Color::srgb(0.7, 0.95, 1.0),
                SuperKind::Inferno => Color::srgb(1.0, 0.55, 0.25),
                SuperKind::ThunderGrid => Color::srgb(0.85, 0.95, 1.0),
                SuperKind::CherryStorm => Color::srgb(1.0, 0.7, 0.9),
                SuperKind::LeafDance => Color::srgb(0.55, 1.0, 0.55),
                SuperKind::ArcaneOrb | SuperKind::DarkWave => Color::srgb(0.75, 0.5, 1.0),
                SuperKind::GoldBurst => Color::srgb(1.0, 0.9, 0.35),
                SuperKind::GiftRain => Color::srgb(1.0, 0.45, 0.45),
                _ => Color::srgb(1.0, 0.92, 0.55),
            },
            Motion::Strike { .. } => mix_tint(actor.base_tint, Color::srgb(1.0, 0.95, 0.9), 0.35),
            Motion::Stumble { .. } => mix_tint(actor.base_tint, Color::srgb(0.75, 0.95, 1.0), 0.45),
            _ => actor.base_tint,
        };
    }
}

fn mix_tint(base: Color, flash: Color, flash_w: f32) -> Color {
    let b = base.to_srgba();
    let f = flash.to_srgba();
    let w = flash_w.clamp(0.0, 1.0);
    Color::srgba(
        b.red * (1.0 - w) + f.red * w,
        b.green * (1.0 - w) + f.green * w,
        b.blue * (1.0 - w) + f.blue * w,
        1.0,
    )
}

fn spawn_afterimages(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<ActiveBattle>,
    win_perf: Res<WindowPerf>,
    mut fighters: Query<(&mut FighterActor, &Transform, &Sprite)>,
    existing: Query<(), With<AfterImage>>,
) {
    if battle.hitstop > 0.0 {
        return;
    }
    let _ = time;
    let mut live = existing.iter().count() as u32;
    let cap = afterimage_cap(&win_perf);
    let trail_cd = if win_perf.is_heavy() { 0.10 } else { 0.06 };
    for (mut actor, tf, sprite) in &mut fighters {
        let want = matches!(
            actor.motion,
            Motion::DashIn { .. }
                | Motion::DashBack
                | Motion::SuperRush { .. }
                | Motion::SuperLeap { .. }
                | Motion::SuperCast { .. }
                | Motion::SuperBlink { .. }
                | Motion::SuperSlam { .. }
        );
        if !want {
            continue;
        }
        if actor.trail_cd > 0.0 {
            continue;
        }
        if live >= cap {
            continue;
        }
        actor.trail_cd = trail_cd;
        let mut trail = sprite.clone();
        trail.color = Color::srgba(0.6, 0.85, 1.0, 0.45);
        commands.spawn((
            StageRoot,
            AfterImage { life: 0.18 },
            trail,
            Transform {
                translation: tf.translation + Vec3::new(0.0, 0.0, -0.1),
                scale: tf.scale * 0.95,
                rotation: tf.rotation,
            },
        ));
        live += 1;
    }
}

fn report_fx_counts(
    mut stats: ResMut<PerfStats>,
    super_q: Query<(), With<SuperParticle>>,
    hit_q: Query<(), With<HitBurst>>,
    trail_q: Query<(), With<AfterImage>>,
) {
    stats.super_particles = super_q.iter().count() as u32;
    stats.hit_bursts = hit_q.iter().count() as u32;
    stats.afterimages = trail_q.iter().count() as u32;
    let _ = MAX_HIT_BURSTS; // reserved for future hard-cap on hit spawn
}

fn tick_afterimages(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut AfterImage, &mut Sprite, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (e, mut img, mut sprite, mut tf) in &mut q {
        img.life -= dt;
        let a = (img.life / 0.18).clamp(0.0, 1.0) * 0.45;
        sprite.color.set_alpha(a);
        tf.scale *= 1.0 + dt * 0.4;
        if img.life <= 0.0 {
            commands.entity(e).despawn();
        }
    }
}
