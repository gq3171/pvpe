//! Offline OS text-to-speech (Windows SAPI / WinRT via `tts` crate).
//!
//! No network required. English vocabulary prefers an English system voice;
//! Chinese banter prefers a Chinese voice (avoids "中文声读英文").

use bevy::prelude::*;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub struct SpeechPlugin;

impl Plugin for SpeechPlugin {
    fn build(&self, app: &mut App) {
        let speech = Speech::spawn();
        app.insert_resource(speech.catalog.clone())
            .insert_resource(speech.duck.clone())
            .insert_resource(speech)
            .add_systems(Last, (flush_pending, sync_catalog_to_pref));
    }
}

/// While a vocabulary word is being spoken, combat SFX should duck so kids can hear TTS.
#[derive(Resource, Clone, Default)]
pub struct TtsDuck {
    until: Arc<Mutex<Option<Instant>>>,
}

impl TtsDuck {
    /// Mute/suppress combat SFX while a vocabulary word is spoken.
    pub fn mark_word_speech(&self, secs: f32) {
        if let Ok(mut g) = self.until.lock() {
            let until = Instant::now() + Duration::from_secs_f32(secs.clamp(0.8, 5.0));
            match *g {
                Some(prev) if prev > until => {}
                _ => *g = Some(until),
            }
        }
    }

    pub fn active(&self) -> bool {
        self.until
            .lock()
            .ok()
            .and_then(|g| *g)
            .map(|t| Instant::now() < t)
            .unwrap_or(false)
    }

    /// Seconds remaining in duck window (0 if idle).
    pub fn remaining_secs(&self) -> f32 {
        self.until
            .lock()
            .ok()
            .and_then(|g| *g)
            .map(|t| t.saturating_duration_since(Instant::now()).as_secs_f32())
            .unwrap_or(0.0)
    }
}

/// How to deliver a line — drives rate / pitch and text polish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeakStyle {
    /// English vocabulary: clear, slightly slow.
    Word,
    /// Soft banter / info.
    Info,
    /// Skill names & battle cries.
    Shout,
}

/// One selectable system voice.
#[derive(Debug, Clone)]
pub struct VoiceOption {
    pub id: String,
    pub name: String,
    pub label: String,
    pub language: String,
    pub gender: String,
}

/// Shared list + current selection (filled by TTS worker thread).
#[derive(Resource, Clone, Default)]
pub struct VoiceCatalog {
    inner: Arc<Mutex<VoiceCatalogInner>>,
}

#[derive(Default)]
struct VoiceCatalogInner {
    voices: Vec<VoiceOption>,
    selected: Option<usize>,
    ready: bool,
    rev: u64,
    status: String,
}

impl VoiceCatalog {
    pub fn is_ready(&self) -> bool {
        self.inner.lock().map(|g| g.ready).unwrap_or(false)
    }

    pub fn revision(&self) -> u64 {
        self.inner.lock().map(|g| g.rev).unwrap_or(0)
    }

    pub fn voices(&self) -> Vec<VoiceOption> {
        self.inner
            .lock()
            .map(|g| g.voices.clone())
            .unwrap_or_default()
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.inner.lock().ok().and_then(|g| g.selected)
    }

    pub fn selected_label(&self) -> String {
        let Ok(g) = self.inner.lock() else {
            return "默认音色".into();
        };
        g.selected
            .and_then(|i| g.voices.get(i))
            .map(|v| v.label.clone())
            .unwrap_or_else(|| "默认音色".into())
    }

    pub fn status_line(&self) -> String {
        self.inner
            .lock()
            .map(|g| g.status.clone())
            .unwrap_or_default()
    }

    pub fn count(&self) -> usize {
        self.inner.lock().map(|g| g.voices.len()).unwrap_or(0)
    }

    fn set_list(&self, voices: Vec<VoiceOption>, preferred_id: Option<&str>, status: &str) {
        if let Ok(mut g) = self.inner.lock() {
            g.voices = voices;
            g.selected = preferred_id
                .and_then(|id| g.voices.iter().position(|v| v.id == id))
                .or_else(|| {
                    // Prefer English female for vocabulary (Zira / Aria / Jenny-like names).
                    g.voices.iter().position(|v| {
                        let l = v.language.to_ascii_lowercase();
                        let n = v.name.to_ascii_lowercase();
                        l.starts_with("en")
                            && (n.contains("zira")
                                || n.contains("aria")
                                || n.contains("jenny")
                                || n.contains("hazel")
                                || v.gender.contains('女'))
                    })
                })
                .or_else(|| {
                    g.voices
                        .iter()
                        .position(|v| v.language.to_ascii_lowercase().starts_with("en"))
                })
                .or(if g.voices.is_empty() { None } else { Some(0) });
            g.ready = true;
            g.status = status.to_string();
            g.rev = g.rev.wrapping_add(1);
        }
    }

    pub fn select_index(&self, index: usize) -> Option<String> {
        let Ok(mut g) = self.inner.lock() else {
            return None;
        };
        if g.voices.is_empty() {
            return None;
        }
        let i = index.min(g.voices.len() - 1);
        g.selected = Some(i);
        g.rev = g.rev.wrapping_add(1);
        g.voices.get(i).map(|v| v.id.clone())
    }

    pub fn select_next(&self) -> Option<String> {
        let Ok(mut g) = self.inner.lock() else {
            return None;
        };
        if g.voices.is_empty() {
            return None;
        }
        let n = g.voices.len();
        let i = g.selected.map(|s| (s + 1) % n).unwrap_or(0);
        g.selected = Some(i);
        g.rev = g.rev.wrapping_add(1);
        g.voices.get(i).map(|v| v.id.clone())
    }

    pub fn select_prev(&self) -> Option<String> {
        let Ok(mut g) = self.inner.lock() else {
            return None;
        };
        if g.voices.is_empty() {
            return None;
        }
        let n = g.voices.len();
        let i = g.selected.map(|s| (s + n - 1) % n).unwrap_or(0);
        g.selected = Some(i);
        g.rev = g.rev.wrapping_add(1);
        g.voices.get(i).map(|v| v.id.clone())
    }
}

enum SpeechCmd {
    Speak { text: String, style: SpeakStyle },
    SetVoice(String),
    Shutdown,
}

/// Non-blocking offline speech. OS TTS runs on a background thread.
#[derive(Resource)]
pub struct Speech {
    tx: Option<Sender<SpeechCmd>>,
    pub catalog: VoiceCatalog,
    pub duck: TtsDuck,
    pending: Option<(String, SpeakStyle)>,
    last_sent: String,
}

impl Speech {
    fn spawn() -> Self {
        let catalog = VoiceCatalog::default();
        let catalog_worker = catalog.clone();
        let duck = TtsDuck::default();
        let duck_worker = duck.clone();
        let preferred = load_voice_pref();

        let (tx, rx) = mpsc::channel::<SpeechCmd>();
        thread::Builder::new()
            .name("pvpe-tts".into())
            .spawn(move || speech_worker(rx, catalog_worker, duck_worker, preferred))
            .ok();

        Self {
            tx: Some(tx),
            catalog,
            duck,
            pending: None,
            last_sent: String::new(),
        }
    }

    pub fn say(&mut self, word: &str) {
        // Long enough for slow English TTS on Windows.
        let secs = 1.8 + word.trim().chars().count() as f32 * 0.18;
        self.duck.mark_word_speech(secs);
        self.queue(word, SpeakStyle::Word, true);
    }

    pub fn say_again(&mut self, word: &str) {
        let secs = 1.8 + word.trim().chars().count() as f32 * 0.18;
        self.duck.mark_word_speech(secs);
        self.queue(word, SpeakStyle::Word, true);
    }

    pub fn say_info(&mut self, line: &str) {
        // Don't steal the word channel during active vocabulary speech.
        if self.duck.active() && self.duck.remaining_secs() > 0.4 {
            return;
        }
        self.queue(line, SpeakStyle::Info, true);
    }

    pub fn shout(&mut self, line: &str) {
        // Never cut off an English word with a Chinese battle cry.
        if self.duck.active() {
            return;
        }
        // Pending word also wins.
        if matches!(self.pending.as_ref().map(|p| p.1), Some(SpeakStyle::Word)) {
            return;
        }
        self.queue(line, SpeakStyle::Shout, true);
    }

    pub fn preview_sample(&mut self) {
        self.say("Hello");
    }

    pub fn set_voice_index(&mut self, index: usize) {
        if let Some(id) = self.catalog.select_index(index) {
            if let Some(tx) = self.tx.as_ref() {
                let _ = tx.send(SpeechCmd::SetVoice(id.clone()));
            }
            save_voice_pref(&id);
        }
    }

    pub fn set_voice_next(&mut self) {
        if let Some(id) = self.catalog.select_next() {
            if let Some(tx) = self.tx.as_ref() {
                let _ = tx.send(SpeechCmd::SetVoice(id.clone()));
            }
            save_voice_pref(&id);
        }
    }

    pub fn set_voice_prev(&mut self) {
        if let Some(id) = self.catalog.select_prev() {
            if let Some(tx) = self.tx.as_ref() {
                let _ = tx.send(SpeechCmd::SetVoice(id.clone()));
            }
            save_voice_pref(&id);
        }
    }

    fn queue(&mut self, text: &str, style: SpeakStyle, force: bool) {
        let w = text.trim().to_string();
        if w.is_empty() {
            return;
        }
        if force {
            self.last_sent.clear();
        }
        // Priority: Word > Info > Shout. Never drop a Word for a Shout.
        if let Some((_, prev)) = self.pending {
            match (prev, style) {
                (SpeakStyle::Word, SpeakStyle::Shout | SpeakStyle::Info) => return,
                (SpeakStyle::Info, SpeakStyle::Shout) => return,
                _ => {}
            }
        }
        self.pending = Some((w, style));
    }
}

impl Drop for Speech {
    fn drop(&mut self) {
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(SpeechCmd::Shutdown);
        }
    }
}

fn flush_pending(mut speech: ResMut<Speech>) {
    let Some((word, style)) = speech.pending.take() else {
        return;
    };
    if word.eq_ignore_ascii_case(&speech.last_sent) {
        return;
    }
    speech.last_sent = word.clone();
    if let Some(tx) = speech.tx.as_ref() {
        let _ = tx.send(SpeechCmd::Speak { text: word, style });
    }
}

fn sync_catalog_to_pref(catalog: Res<VoiceCatalog>, mut last: Local<u64>) {
    let rev = catalog.revision();
    if rev == *last {
        return;
    }
    *last = rev;
    if let Some(i) = catalog.selected_index()
        && let Some(v) = catalog.voices().get(i)
    {
        save_voice_pref(&v.id);
    }
}

// ── Worker (offline only) ───────────────────────────────────────────────

fn speech_worker(
    rx: mpsc::Receiver<SpeechCmd>,
    catalog: VoiceCatalog,
    duck: TtsDuck,
    preferred: Option<String>,
) {
    let mut engine = match tts::Tts::default() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("[tts] init failed: {e}");
            catalog.set_list(Vec::new(), None, "语音不可用（本机无 TTS）");
            while let Ok(cmd) = rx.recv() {
                if matches!(cmd, SpeechCmd::Shutdown) {
                    break;
                }
            }
            return;
        }
    };

    let voices = collect_system_voices(&engine);
    eprintln!("[tts] offline system voices: {}", voices.len());
    for (i, v) in voices.iter().enumerate() {
        eprintln!("[tts]   {i}: {} ({}) [{}]", v.label, v.language, v.gender);
    }

    catalog.set_list(voices, preferred.as_deref(), "本机离线语音 · 无需联网");

    // Best English / Chinese voices for auto language routing.
    let en_id = find_voice_id(&catalog, true);
    let zh_id = find_voice_id(&catalog, false);

    let mut selected_id = catalog
        .selected_index()
        .and_then(|i| catalog.voices().get(i).map(|v| v.id.clone()))
        .or_else(|| en_id.clone())
        .unwrap_or_default();

    if !selected_id.is_empty() {
        apply_system_voice(&mut engine, &selected_id);
    }
    configure_system_levels(&mut engine);

    if let Some(ref en) = en_id {
        eprintln!("[tts] auto English voice = {en}");
    }
    if let Some(ref zh) = zh_id {
        eprintln!("[tts] auto Chinese voice = {zh}");
    }

    while let Ok(cmd) = rx.recv() {
        match cmd {
            SpeechCmd::Shutdown => break,
            SpeechCmd::SetVoice(id) => {
                selected_id = id.clone();
                apply_system_voice(&mut engine, &id);
                configure_system_levels(&mut engine);
                eprintln!("[tts] voice = {id}");
            }
            SpeechCmd::Speak { text, style } => {
                let spoken = polish_text(&text, style);
                if matches!(style, SpeakStyle::Word) {
                    let secs = 1.8 + spoken.chars().count() as f32 * 0.18;
                    duck.mark_word_speech(secs);
                } else if duck.active() && matches!(style, SpeakStyle::Shout | SpeakStyle::Info) {
                    // Word still playing — drop non-word lines.
                    continue;
                }
                // Route English words to English voice; Chinese lines to Chinese voice.
                let want_en = text_is_mostly_english(&spoken);
                let route_id = if want_en {
                    en_id.as_ref().unwrap_or(&selected_id)
                } else {
                    zh_id.as_ref().or(en_id.as_ref()).unwrap_or(&selected_id)
                };
                if route_id != &selected_id && !route_id.is_empty() {
                    apply_system_voice(&mut engine, route_id);
                } else if !selected_id.is_empty() {
                    apply_system_voice(&mut engine, &selected_id);
                }
                speak_system(&mut engine, &spoken, style);
                if route_id != &selected_id && !selected_id.is_empty() {
                    apply_system_voice(&mut engine, &selected_id);
                }
            }
        }
    }
}

fn find_voice_id(catalog: &VoiceCatalog, english: bool) -> Option<String> {
    let voices = catalog.voices();
    let mut scored: Vec<(i32, &VoiceOption)> = voices
        .iter()
        .map(|v| {
            let l = v.language.to_ascii_lowercase();
            let n = v.name.to_ascii_lowercase();
            let mut s = 0i32;
            if english {
                if l.starts_with("en") {
                    s += 100;
                }
                if n.contains("zira") {
                    s += 30;
                }
                if n.contains("aria") || n.contains("jenny") {
                    s += 25;
                }
                if n.contains("david") || n.contains("mark") || n.contains("guy") {
                    s += 15;
                }
                if n.contains("hazel") || n.contains("susan") {
                    s += 20;
                }
                if v.gender.contains('女') {
                    s += 5;
                }
                if l.contains("zh") {
                    s -= 50;
                }
            } else {
                if l.contains("zh")
                    || n.contains("chinese")
                    || n.contains("huihui")
                    || n.contains("yaoyao")
                    || n.contains("kangkang")
                {
                    s += 100;
                }
                if n.contains("huihui") || n.contains("yaoyao") || n.contains("xiaoxiao") {
                    s += 20;
                }
                if v.gender.contains('女') {
                    s += 5;
                }
                if l.starts_with("en") {
                    s -= 30;
                }
            }
            (s, v)
        })
        .collect();
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    scored
        .first()
        .filter(|(s, _)| *s > 0)
        .map(|(_, v)| v.id.clone())
}

fn text_is_mostly_english(text: &str) -> bool {
    let non_space: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    if non_space.is_empty() {
        return true;
    }
    let ascii_alpha = non_space.iter().filter(|c| c.is_ascii_alphabetic()).count();
    let cjk = non_space
        .iter()
        .filter(|c| ('\u{4e00}'..='\u{9fff}').contains(*c))
        .count();
    if cjk > 0 && cjk * 2 >= non_space.len() {
        return false;
    }
    ascii_alpha * 2 >= non_space.len()
}

fn collect_system_voices(engine: &tts::Tts) -> Vec<VoiceOption> {
    let Ok(voices) = engine.voices() else {
        return Vec::new();
    };
    let mut out: Vec<VoiceOption> = voices
        .into_iter()
        .map(|v| {
            let name = v.name();
            let id = v.id();
            let language = format!("{}", v.language());
            let gender = match v.gender() {
                Some(tts::Gender::Female) => "女",
                Some(tts::Gender::Male) => "男",
                None => "未知",
            }
            .to_string();
            let label = friendly_system_label(&name, &language, &gender);
            VoiceOption {
                id,
                name,
                label,
                language,
                gender,
            }
        })
        .collect();
    // English first, then Chinese, then others.
    out.sort_by(|a, b| {
        let rank = |v: &VoiceOption| {
            let l = v.language.to_ascii_lowercase();
            if l.starts_with("en") {
                0
            } else if l.contains("zh") {
                1
            } else {
                2
            }
        };
        rank(a).cmp(&rank(b)).then_with(|| a.label.cmp(&b.label))
    });
    out
}

fn friendly_system_label(name: &str, language: &str, gender: &str) -> String {
    let n = name.to_ascii_lowercase();
    if n.contains("zira") {
        return "Zira · 英语女声（推荐练单词）".into();
    }
    if n.contains("david") {
        return "David · 英语男声".into();
    }
    if n.contains("mark") {
        return "Mark · 英语男声".into();
    }
    if n.contains("hazel") {
        return "Hazel · 英语女声".into();
    }
    if n.contains("susan") {
        return "Susan · 英语女声".into();
    }
    if n.contains("huihui") {
        return "慧慧 · 中文女声".into();
    }
    if n.contains("yaoyao") {
        return "瑶瑶 · 中文女声".into();
    }
    if n.contains("kangkang") {
        return "康康 · 中文男声".into();
    }
    let short = name.trim().trim_start_matches("Microsoft ");
    let lang_tag = if language.to_ascii_lowercase().contains("zh") {
        "中文"
    } else if language.to_ascii_lowercase().starts_with("en") {
        "英语"
    } else {
        "系统"
    };
    format!("{short} · {lang_tag}{gender}声")
}

fn apply_system_voice(engine: &mut tts::Tts, id: &str) {
    let raw = id.strip_prefix("sys:").unwrap_or(id);
    if let Ok(voices) = engine.voices()
        && let Some(v) = voices
            .into_iter()
            .find(|v| v.id() == raw || v.id() == id || v.name() == raw)
        && let Err(e) = engine.set_voice(&v)
    {
        eprintln!("[tts] set_voice failed: {e}");
    }
}

fn force_max_volume(engine: &mut tts::Tts) {
    let feat = engine.supported_features();
    if !feat.volume {
        return;
    }
    let max_v = engine.max_volume();
    // WinRT: 0.0–1.0. Pin to max so only the system volume slider remains.
    if let Err(e) = engine.set_volume(max_v) {
        eprintln!("[tts] set_volume({max_v}) failed: {e}");
    }
}

fn configure_system_levels(engine: &mut tts::Tts) {
    force_max_volume(engine);
    let feat = engine.supported_features();
    if feat.pitch {
        let n = engine.normal_pitch();
        let _ = engine.set_pitch(n);
    }
    if feat.rate {
        let n = engine.normal_rate();
        let _ = engine.set_rate(n * 0.92);
    }
}

fn speak_system(engine: &mut tts::Tts, text: &str, style: SpeakStyle) {
    // Stop previous line, then max volume for this utterance.
    let _ = engine.stop();
    force_max_volume(engine);
    let feat = engine.supported_features();
    if feat.rate {
        let min_r = engine.min_rate();
        let max_r = engine.max_rate();
        let norm = engine.normal_rate();
        let rate = match style {
            SpeakStyle::Word => norm * 0.88,
            SpeakStyle::Info => norm * 0.95,
            SpeakStyle::Shout => norm * 1.02,
        };
        let _ = engine.set_rate(rate.clamp(min_r, max_r));
    }
    if feat.pitch {
        let norm = engine.normal_pitch();
        let pitch = match style {
            SpeakStyle::Word => norm,
            SpeakStyle::Info => norm * 1.02,
            SpeakStyle::Shout => norm * 1.06,
        };
        let _ = engine.set_pitch(pitch);
    }
    force_max_volume(engine);
    if let Err(e) = engine.speak(text, true) {
        eprintln!("[tts] speak failed: {e}");
    }
}

fn polish_text(text: &str, style: SpeakStyle) -> String {
    let t = text.trim();
    match style {
        SpeakStyle::Word => {
            if t.chars()
                .all(|c| c.is_ascii_alphabetic() || c == '-' || c == ' ' || c == '\'')
            {
                format!("{t}.")
            } else {
                t.to_string()
            }
        }
        SpeakStyle::Info => {
            let base = t.trim_end_matches(['。', '！', '!', '～', '~']);
            if base.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)) {
                format!("{base}。")
            } else {
                format!("{base}.")
            }
        }
        SpeakStyle::Shout => {
            let base = t.trim_end_matches(['。', '！', '!', '～', '~', '…']).trim();
            if base.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)) {
                format!("{base}！")
            } else {
                format!("{base}!")
            }
        }
    }
}

fn pref_path() -> PathBuf {
    crate::core::user_data::data_dir().join("voice_pref.txt")
}

/// Read the saved voice pref. Falls back to a legacy CWD-relative file once
/// and migrates the value into the user-data dir on first read.
fn load_voice_pref() -> Option<String> {
    let target = pref_path();
    if let Some(text) = read_pref_file(&target) {
        return Some(text);
    }
    // Legacy location: some dev installs wrote this to the repo / install root.
    let legacy = PathBuf::from("pvpe_voice_pref.txt");
    if legacy != target
        && let Some(text) = read_pref_file(&legacy)
    {
        let _ = std::fs::write(&target, &text);
        return Some(text);
    }
    None
}

fn read_pref_file(path: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.contains("Neural")) // drop old online-voice prefs
}

fn save_voice_pref(id: &str) {
    let path = pref_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = std::fs::write(&path, id) {
        eprintln!("[tts] save pref failed: {e}");
    }
}
