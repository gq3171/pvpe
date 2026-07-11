//! Game SFX (Kenney CC0) + looping BGM.
//! Hits stay audible under word TTS (soft duck, not mute). GlobalVolume is applied
//! by Bevy — never multiply it again when adjusting sink volumes.

use bevy::audio::{AudioSink, AudioSinkPlayback, GlobalVolume, Volume};
use bevy::prelude::*;
use rand::Rng;

use crate::app::speech::TtsDuck;
use crate::app::states::AppState;

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        // Modest master bus so Windows TTS can still sit on top; hits use high base vols.
        app.insert_resource(GlobalVolume::new(Volume::Linear(0.85)))
            .init_resource::<GameSfx>()
            .init_resource::<BgmTracks>()
            .init_resource::<BgmControl>()
            // SFX only at boot. BGM handles are loaded on first use (large MP3s).
            .add_systems(Startup, load_sfx)
            .add_systems(
                Update,
                (
                    sync_bgm_for_state,
                    duck_playing_sfx_while_tts,
                    duck_bgm_while_tts,
                    drain_sfx_requests,
                )
                    .chain(),
            );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SfxKind {
    Click,
    Select,
    Correct,
    Wrong,
    Hit,
    HitHeavy,
    HitLight,
    HitPunch,
    HitBlock,
    HitCrit,
    Ko,
    Listen,
    Combo,
    Switch,
}

#[derive(Resource, Default)]
pub struct SfxQueue {
    pending: Vec<SfxKind>,
}

impl SfxQueue {
    pub fn play(&mut self, kind: SfxKind) {
        self.pending.push(kind);
    }
}

#[derive(Resource, Default)]
pub struct GameSfx {
    pub click: Handle<AudioSource>,
    pub click2: Handle<AudioSource>,
    pub select: Handle<AudioSource>,
    pub correct: Handle<AudioSource>,
    pub correct2: Handle<AudioSource>,
    pub correct3: Handle<AudioSource>,
    pub wrong: Handle<AudioSource>,
    pub wrong2: Handle<AudioSource>,
    pub wrong3: Handle<AudioSource>,
    pub hit: Handle<AudioSource>,
    pub hit_heavy: Handle<AudioSource>,
    pub hit_light: Handle<AudioSource>,
    pub hit_punch: Handle<AudioSource>,
    pub hit_punch2: Handle<AudioSource>,
    pub hit_soft: Handle<AudioSource>,
    pub hit_block: Handle<AudioSource>,
    pub hit_crit: Handle<AudioSource>,
    pub ko: Handle<AudioSource>,
    pub bong: Handle<AudioSource>,
    pub pluck: Handle<AudioSource>,
    pub switch: Handle<AudioSource>,
    pub ready: bool,
}

/// Looping music tracks (OpenGameArt CC-BY — see assets/CREDITS.md).
/// Handles stay default until first play (avoids decoding multi‑MB MP3s at boot).
#[derive(Resource, Default)]
pub struct BgmTracks {
    pub menu: Handle<AudioSource>,
    pub battle: Handle<AudioSource>,
    pub ready: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BgmKind {
    Menu,
    Battle,
}

#[derive(Resource, Default)]
struct BgmControl {
    playing: Option<BgmKind>,
}

/// Marker on the looping BGM entity.
#[derive(Component)]
struct BgmPlayer {
    base_vol: f32,
}

/// Marker on combat SFX entities so we can duck volume while a word is spoken.
#[derive(Component)]
struct CombatSfx {
    /// Playback volume before TTS duck (restored when duck ends).
    base_vol: f32,
}

/// While vocabulary TTS is active, combat SFX play at this fraction of normal.
/// Soft enough that words stay clear, loud enough that punches still read.
const WORD_TTS_DUCK: f32 = 0.52;
const BGM_TTS_DUCK: f32 = 0.35;
const BGM_MENU_VOL: f32 = 0.32;
const BGM_BATTLE_VOL: f32 = 0.26;

fn load_sfx(mut sfx: ResMut<GameSfx>, assets: Res<AssetServer>) {
    sfx.click = assets.load("sfx/click.ogg");
    sfx.click2 = assets.load("sfx/click2.ogg");
    sfx.select = assets.load("sfx/select.ogg");
    sfx.correct = assets.load("sfx/correct.ogg");
    sfx.correct2 = assets.load("sfx/correct2.ogg");
    sfx.correct3 = assets.load("sfx/correct3.ogg");
    sfx.wrong = assets.load("sfx/wrong.ogg");
    sfx.wrong2 = assets.load("sfx/wrong2.ogg");
    sfx.wrong3 = assets.load("sfx/wrong3.ogg");
    sfx.hit = assets.load("sfx/hit.ogg");
    sfx.hit_heavy = assets.load("sfx/hit_heavy.ogg");
    sfx.hit_light = assets.load("sfx/hit_light.ogg");
    sfx.hit_punch = assets.load("sfx/hit_punch.ogg");
    sfx.hit_punch2 = assets.load("sfx/hit_punch2.ogg");
    sfx.hit_soft = assets.load("sfx/hit_soft.ogg");
    sfx.hit_block = assets.load("sfx/hit_block.ogg");
    sfx.hit_crit = assets.load("sfx/hit_crit.ogg");
    sfx.ko = assets.load("sfx/ko.ogg");
    sfx.bong = assets.load("sfx/bong.ogg");
    sfx.pluck = assets.load("sfx/pluck.ogg");
    sfx.switch = assets.load("sfx/switch.ogg");
    sfx.ready = true;
}

fn desired_bgm(state: AppState) -> Option<BgmKind> {
    match state {
        AppState::InBattle => Some(BgmKind::Battle),
        AppState::Result => Some(BgmKind::Battle),
        AppState::MainMenu
        | AppState::StageSelect
        | AppState::CharacterSelect
        | AppState::WordPackSelect
        | AppState::WordPackManage
        | AppState::Lobby
        | AppState::GuestWait
        | AppState::WrongBookView
        | AppState::Reinforce
        | AppState::VoiceSettings
        | AppState::ProfileEdit => Some(BgmKind::Menu),
    }
}

fn ensure_bgm_handle(
    tracks: &mut BgmTracks,
    assets: &AssetServer,
    kind: BgmKind,
) -> Handle<AudioSource> {
    match kind {
        BgmKind::Menu => {
            if tracks.menu == Handle::default() {
                tracks.menu = assets.load("music/menu.mp3");
            }
            tracks.menu.clone()
        }
        BgmKind::Battle => {
            if tracks.battle == Handle::default() {
                tracks.battle = assets.load("music/battle.mp3");
            }
            tracks.battle.clone()
        }
    }
}

fn bgm_base_vol(kind: BgmKind) -> f32 {
    match kind {
        BgmKind::Menu => BGM_MENU_VOL,
        BgmKind::Battle => BGM_BATTLE_VOL,
    }
}

fn sync_bgm_for_state(
    mut commands: Commands,
    state: Res<State<AppState>>,
    mut tracks: ResMut<BgmTracks>,
    assets: Res<AssetServer>,
    mut ctrl: ResMut<BgmControl>,
    existing: Query<(Entity, &BgmPlayer)>,
) {
    let want = desired_bgm(*state.get());

    if ctrl.playing == want {
        return;
    }

    for (e, _) in &existing {
        commands.entity(e).despawn();
    }

    if let Some(kind) = want {
        let handle = ensure_bgm_handle(&mut tracks, &assets, kind);
        let vol = bgm_base_vol(kind);
        commands.spawn((
            BgmPlayer { base_vol: vol },
            AudioPlayer::new(handle),
            PlaybackSettings::LOOP.with_volume(Volume::Linear(vol)),
        ));
        tracks.ready = true;
    }
    ctrl.playing = want;
}

fn duck_bgm_while_tts(
    duck: Option<Res<TtsDuck>>,
    mut playing: Query<(&BgmPlayer, &mut AudioSink)>,
) {
    let ducking = duck.as_ref().map(|d| d.active()).unwrap_or(false);
    for (bgm, mut sink) in &mut playing {
        let target = if ducking {
            bgm.base_vol * BGM_TTS_DUCK
        } else {
            bgm.base_vol
        };
        sink.set_volume(Volume::Linear(target));
    }
}

fn pick<'a>(
    rng: &mut impl Rng,
    a: &'a Handle<AudioSource>,
    rest: &[&'a Handle<AudioSource>],
) -> Handle<AudioSource> {
    if rest.is_empty() {
        return a.clone();
    }
    let i = rng.gen_range(0..=rest.len());
    if i == 0 {
        a.clone()
    } else {
        rest[i - 1].clone()
    }
}

fn is_combat(kind: SfxKind) -> bool {
    matches!(
        kind,
        SfxKind::Hit
            | SfxKind::HitHeavy
            | SfxKind::HitLight
            | SfxKind::HitPunch
            | SfxKind::HitBlock
            | SfxKind::HitCrit
            | SfxKind::Combo
            | SfxKind::Correct
            | SfxKind::Wrong
            | SfxKind::Ko
            | SfxKind::Listen
    )
}

fn base_vol(kind: SfxKind) -> f32 {
    // Hits deliberately loud so punches cut through the mix (and soft TTS duck).
    match kind {
        SfxKind::Click | SfxKind::Select | SfxKind::Switch => 0.42,
        SfxKind::Listen => 0.22,
        SfxKind::Correct | SfxKind::Wrong => 0.45,
        SfxKind::HitLight => 0.72,
        SfxKind::Hit | SfxKind::HitPunch | SfxKind::HitBlock => 0.82,
        SfxKind::HitHeavy | SfxKind::HitCrit | SfxKind::Combo => 0.92,
        SfxKind::Ko => 0.95,
    }
}

/// Soften already-playing combat SFX while a word is spoken; restore after.
/// Do **not** multiply by GlobalVolume — Bevy applies it on the bus already.
fn duck_playing_sfx_while_tts(
    duck: Option<Res<TtsDuck>>,
    mut playing: Query<(&CombatSfx, &mut AudioSink)>,
) {
    let ducking = duck.as_ref().map(|d| d.active()).unwrap_or(false);
    for (combat, mut sink) in &mut playing {
        let target = if ducking {
            combat.base_vol * WORD_TTS_DUCK
        } else {
            combat.base_vol
        };
        sink.set_volume(Volume::Linear(target));
    }
}

fn drain_sfx_requests(
    mut commands: Commands,
    mut queue: ResMut<SfxQueue>,
    sfx: Res<GameSfx>,
    duck: Option<Res<TtsDuck>>,
) {
    if !sfx.ready {
        queue.pending.clear();
        return;
    }
    let ducking = duck.as_ref().map(|d| d.active()).unwrap_or(false);
    let mut rng = rand::thread_rng();
    for kind in queue.pending.drain(..) {
        let (handle, speed) = match kind {
            SfxKind::Click => (pick(&mut rng, &sfx.click, &[&sfx.click2]), 1.0),
            SfxKind::Select => (sfx.select.clone(), 1.0),
            SfxKind::Correct => (
                pick(
                    &mut rng,
                    &sfx.correct,
                    &[&sfx.correct2, &sfx.correct3, &sfx.pluck],
                ),
                rng.gen_range(0.95..1.08),
            ),
            SfxKind::Wrong => (
                pick(&mut rng, &sfx.wrong, &[&sfx.wrong2, &sfx.wrong3]),
                rng.gen_range(0.92..1.05),
            ),
            SfxKind::Hit => (
                pick(&mut rng, &sfx.hit, &[&sfx.hit_punch, &sfx.hit_soft]),
                rng.gen_range(0.95..1.12),
            ),
            SfxKind::HitHeavy => (
                pick(&mut rng, &sfx.hit_heavy, &[&sfx.hit_punch2, &sfx.hit_crit]),
                rng.gen_range(0.92..1.05),
            ),
            SfxKind::HitLight => (
                pick(&mut rng, &sfx.hit_light, &[&sfx.hit_soft]),
                rng.gen_range(1.0..1.15),
            ),
            SfxKind::HitPunch => (
                pick(&mut rng, &sfx.hit_punch, &[&sfx.hit_punch2, &sfx.hit]),
                1.0,
            ),
            SfxKind::HitBlock => (sfx.hit_block.clone(), 1.05),
            SfxKind::HitCrit => (pick(&mut rng, &sfx.hit_crit, &[&sfx.hit_heavy]), 0.95),
            SfxKind::Ko => (sfx.ko.clone(), 1.0),
            SfxKind::Listen => (sfx.switch.clone(), 1.15),
            SfxKind::Combo => (sfx.pluck.clone(), rng.gen_range(1.1..1.25)),
            SfxKind::Switch => (sfx.switch.clone(), 1.0),
        };

        let base = base_vol(kind);
        // Play quieter under word TTS — still clearly audible punches.
        let vol = if ducking && is_combat(kind) {
            base * WORD_TTS_DUCK
        } else {
            base
        };

        let mut spawn = commands.spawn((
            AudioPlayer::new(handle),
            PlaybackSettings::DESPAWN
                .with_volume(Volume::Linear(vol))
                .with_speed(speed),
        ));
        if is_combat(kind) {
            spawn.insert(CombatSfx { base_vol: base });
        }
    }
}
