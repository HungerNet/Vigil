//! Interface sounds, synthesized once (sine partials, a gentle attack, exponential decay, no clipping) and played from memory.
//! The settings (`ui.sounds`, `ui.clickSounds`, `ui.soundPack`, `ui.alertSoundPack`, `ui.soundVolume`,
//! `ui.alertSoundVolume`) are the registry's: playback takes their values.

use crate::cpp::{clampf, maxf, minf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Notify,
    Briefing,
    Confirm,
    Saved,
    Error,
    // What the user's own hand does.
    Click,
    On,
    Off,
    /// A slider's step.
    Tick,
    Open,
    Close,
}

impl Sound {
    pub const ALL: [Sound; 11] = [
        Sound::Notify,
        Sound::Briefing,
        Sound::Confirm,
        Sound::Saved,
        Sound::Error,
        Sound::Click,
        Sound::On,
        Sound::Off,
        Sound::Tick,
        Sound::Open,
        Sound::Close,
    ];

    /// Whether it only answers the user's hand. Such a sound never cuts off one that tells them something.
    pub fn is_touch(self) -> bool {
        self as usize >= Sound::Click as usize
    }

    /// How loud it is at the most: what is heard often is quieter. It is heard beside a game, and half of it is the default: up to 1.0-alpha.8
    /// a click was at 0.15.
    fn level(self) -> f32 {
        match self {
            Sound::Click | Sound::On | Sound::Off => 0.5,
            Sound::Tick => 0.25,
            Sound::Open | Sound::Close => 0.55,
            _ => 0.8,
        }
    }
}

/// What the sounds are made of. The settings keep the place in this list: a new one goes to its end. (Up to 1.0-alpha.10 the second was
/// Glass, the fourth Retro and the fifth Mechanical; whoever had chosen one of those gets what is there now.)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pack {
    #[default]
    Soft,
    Velvet,
    Wood,
    Felt,
    Marimba,
    Dusk,
    Tap,
    Hush,
    Ember,
    Feather,
    Pebble,
    /// The game's own sounds, played by the game ([`GameNote`]).
    Minecraft,
    NoteBlock,
}

impl Pack {
    pub const ALL: [Pack; 13] = [
        Pack::Soft,
        Pack::Velvet,
        Pack::Wood,
        Pack::Felt,
        Pack::Marimba,
        Pack::Dusk,
        Pack::Tap,
        Pack::Hush,
        Pack::Ember,
        Pack::Feather,
        Pack::Pebble,
        Pack::Minecraft,
        Pack::NoteBlock,
    ];
    /// As the settings list them.
    pub const NAMES: [&'static str; 13] = [
        "Soft",
        "Velvet",
        "Wood",
        "Felt",
        "Marimba",
        "Dusk",
        "Tap",
        "Hush",
        "Ember",
        "Feather",
        "Pebble",
        "Minecraft",
        "Note Block",
    ];

    /// What the game plays for this sound: nothing for a pack that Vigil makes itself.
    pub fn of_the_game(self, s: Sound) -> &'static [(GameSound, f32, f32)] {
        use GameSound::{Bass, Button, ChestClose, ChestOpen, Harp, Hat, LevelUp, Orb, Pling, Pop};
        match (self, s) {
            (Pack::Minecraft, Sound::Notify) => &[(Orb, 1.0, 0.6)],
            (Pack::Minecraft, Sound::Briefing) => &[(Pop, 0.8, 0.8)],
            (Pack::Minecraft, Sound::Confirm) => &[(LevelUp, 1.3, 0.5)],
            (Pack::Minecraft, Sound::Saved) => &[(Orb, 1.6, 0.4)],
            (Pack::Minecraft, Sound::Error) => &[(Bass, 0.7, 0.8)],
            (Pack::Minecraft, Sound::Click) => &[(Button, 1.0, 0.5)],
            (Pack::Minecraft, Sound::On) => &[(Button, 1.2, 0.5)],
            (Pack::Minecraft, Sound::Off) => &[(Button, 0.85, 0.5)],
            (Pack::Minecraft, Sound::Tick) => &[(Button, 1.9, 0.15)],
            (Pack::Minecraft, Sound::Open) => &[(ChestOpen, 1.0, 0.4)],
            (Pack::Minecraft, Sound::Close) => &[(ChestClose, 1.0, 0.4)],
            (Pack::NoteBlock, Sound::Notify) => &[(Pling, 1.6, 0.5)],
            (Pack::NoteBlock, Sound::Briefing) => &[(Pling, 0.8, 0.4), (Pling, 1.2, 0.4)],
            (Pack::NoteBlock, Sound::Confirm) => &[(Harp, 1.0, 0.5), (Harp, 1.26, 0.5), (Harp, 1.5, 0.5)],
            (Pack::NoteBlock, Sound::Saved) => &[(Harp, 2.0, 0.5)],
            (Pack::NoteBlock, Sound::Error) => &[(Bass, 0.7, 0.8)],
            (Pack::NoteBlock, Sound::Click) => &[(Harp, 1.2, 0.35)],
            (Pack::NoteBlock, Sound::On) => &[(Harp, 1.5, 0.35)],
            (Pack::NoteBlock, Sound::Off) => &[(Harp, 1.0, 0.35)],
            (Pack::NoteBlock, Sound::Tick) => &[(Hat, 1.6, 0.2)],
            (Pack::NoteBlock, Sound::Open) => &[(Harp, 0.75, 0.35), (Harp, 1.12, 0.35)],
            (Pack::NoteBlock, Sound::Close) => &[(Harp, 0.56, 0.35), (Harp, 0.84, 0.35)],
            _ => &[],
        }
    }

    pub fn of(choice: i32) -> Pack {
        Pack::ALL[choice.clamp(0, Pack::ALL.len() as i32 - 1) as usize]
    }

    fn timbre(self) -> Timbre {
        let even = |partials| Timbre {
            partials,
            attack: 0.006,
            pitch: 1.0,
            decay: 1.0,
            noise: 0.0,
            noise_decay: 1.0,
            round: None,
        };
        let round = |cut, room, level| Some(Round { cut, room, level });
        match self {
            Pack::Soft => even(&[[1.0, 1.0, 1.0], [2.0, 0.18, 1.0], [3.0, 0.06, 1.0]]),
            // (Where no game plays them.)
            Pack::Minecraft => Pack::Wood.timbre(),
            Pack::NoteBlock => Pack::Marimba.timbre(),
            Pack::Wood => Timbre {
                attack: 0.001,
                pitch: 0.62,
                decay: 2.6,
                noise: 0.22,
                noise_decay: 320.0,
                ..even(&[[1.0, 1.0, 1.0], [2.57, 0.35, 3.0], [4.9, 0.14, 5.0]])
            },
            // Wood, struck rounder and lower.
            Pack::Velvet => Timbre {
                attack: 0.0022,
                pitch: 0.55,
                decay: 1.9,
                noise: 0.10,
                noise_decay: 260.0,
                round: round(2600.0, 0.05, 0.8),
                ..even(&[[1.0, 1.0, 1.0], [2.57, 0.20, 3.0], [4.9, 0.05, 5.0]])
            },
            Pack::Felt => Timbre {
                attack: 0.0045,
                pitch: 0.50,
                decay: 1.7,
                noise: 0.06,
                noise_decay: 180.0,
                round: round(1300.0, 0.04, 0.75),
                ..even(&[[1.0, 1.0, 1.0], [2.0, 0.10, 2.0], [2.6, 0.08, 4.0]])
            },
            Pack::Marimba => Timbre {
                attack: 0.0025,
                pitch: 0.75,
                decay: 0.8,
                noise: 0.05,
                noise_decay: 300.0,
                round: round(3600.0, 0.10, 0.8),
                ..even(&[[1.0, 1.0, 1.0], [3.93, 0.16, 3.4], [9.2, 0.03, 7.0]])
            },
            // Deep, like a drawer that closes well.
            Pack::Dusk => Timbre {
                attack: 0.003,
                pitch: 0.40,
                decay: 2.0,
                noise: 0.14,
                noise_decay: 150.0,
                round: round(1800.0, 0.07, 0.85),
                ..even(&[[1.0, 1.0, 1.0], [1.98, 0.28, 2.0], [3.1, 0.12, 4.0]])
            },
            // Short and dense.
            Pack::Tap => Timbre {
                attack: 0.0018,
                pitch: 0.68,
                decay: 3.0,
                noise: 0.13,
                noise_decay: 480.0,
                round: round(3000.0, 0.0, 0.75),
                ..even(&[[1.0, 1.0, 1.0], [2.4, 0.22, 3.0], [4.2, 0.07, 5.0]])
            },
            // The quietest: one soft tone and nothing else.
            Pack::Hush => Timbre {
                attack: 0.008,
                pitch: 0.5,
                decay: 1.5,
                noise: 0.0,
                noise_decay: 1.0,
                round: round(900.0, 0.03, 0.5),
                ..even(&[[1.0, 1.0, 1.0]])
            },
            // Low and warm.
            Pack::Ember => Timbre {
                attack: 0.006,
                pitch: 0.42,
                decay: 1.1,
                noise: 0.03,
                noise_decay: 120.0,
                round: round(1500.0, 0.12, 0.5),
                ..even(&[[1.0, 1.0, 1.0], [2.0, 0.14, 1.6], [3.0, 0.03, 3.0]])
            },
            // High and light.
            Pack::Feather => Timbre {
                attack: 0.007,
                pitch: 0.9,
                decay: 1.9,
                noise: 0.05,
                noise_decay: 200.0,
                round: round(1700.0, 0.06, 0.36),
                ..even(&[[1.0, 1.0, 1.0], [2.0, 0.06, 2.0]])
            },
            // Small and round.
            Pack::Pebble => Timbre {
                attack: 0.0015,
                pitch: 0.95,
                decay: 4.2,
                noise: 0.08,
                noise_decay: 500.0,
                round: round(2400.0, 0.03, 0.42),
                ..even(&[[1.0, 1.0, 1.0], [1.8, 0.15, 2.5]])
            },
        }
    }
}

/// A sound that Minecraft has, in every version that Vigil knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameSound {
    Button,
    ChestOpen,
    ChestClose,
    Orb,
    LevelUp,
    Pop,
    Harp,
    Bass,
    Hat,
    Pling,
}

impl GameSound {
    pub const ALL: [GameSound; 10] = [
        GameSound::Button,
        GameSound::ChestOpen,
        GameSound::ChestClose,
        GameSound::Orb,
        GameSound::LevelUp,
        GameSound::Pop,
        GameSound::Harp,
        GameSound::Bass,
        GameSound::Hat,
        GameSound::Pling,
    ];
}

/// One sound for the game to play. Its own volume settings count, too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameNote {
    pub sound: GameSound,
    pub pitch: f32,
    pub volume: f32,
}

/// Whether a game takes them, and what waits for it: the game plays on its own thread, 15 ms later at the most.
static GAME_PLAYS: AtomicBool = AtomicBool::new(false);
static FOR_THE_GAME: Mutex<Vec<GameNote>> = Mutex::new(Vec::new());

/// What the game is to play now. Whoever asks plays them.
pub fn take_game_notes() -> Vec<GameNote> {
    GAME_PLAYS.store(true, Ordering::Relaxed);
    std::mem::take(&mut *FOR_THE_GAME.lock().unwrap_or_else(|e| e.into_inner()))
}

struct Timbre {
    /// Each partial's frequency as a multiple of the note's, its gain, and how much faster it fades.
    partials: &'static [[f32; 3]],
    /// Seconds until a note is there.
    attack: f32,
    pitch: f32,
    decay: f32,
    /// A noise at the start of each note.
    noise: f32,
    noise_decay: f32,
    /// The gentler ones: with it come notes of their own and a softer strike.
    round: Option<Round>,
}

struct Round {
    /// What lies above this frequency is taken away.
    cut: f32,
    /// How much a small room answers.
    room: f32,
    /// How loud, of what the sound has in the other packs.
    level: f32,
}

pub(crate) const RATE: i32 = 44100;

struct Note {
    freq: f32,
    start: f32,
    length: f32,
    gain: f32,
}

fn voice_of(s: Sound) -> (Vec<Note>, f32) {
    let n = |freq, start, length, gain| Note { freq, start, length, gain };
    match s {
        Sound::Notify => (vec![n(659.25, 0.0, 0.22, 0.8), n(987.77, 0.085, 0.26, 0.65)], 11.0),
        Sound::Briefing => (vec![n(392.0, 0.0, 0.28, 0.7)], 9.0),
        Sound::Confirm => (vec![n(523.25, 0.0, 0.2, 0.7), n(392.0, 0.09, 0.28, 0.7)], 9.5),
        Sound::Saved => (vec![n(880.0, 0.0, 0.12, 0.6)], 22.0),
        Sound::Error => (vec![n(293.66, 0.0, 0.14, 0.7), n(220.0, 0.07, 0.2, 0.7)], 14.0),
        Sound::Click => (vec![n(1046.5, 0.0, 0.045, 0.8)], 85.0),
        Sound::On => (vec![n(783.99, 0.0, 0.05, 0.7), n(1174.66, 0.04, 0.07, 0.8)], 55.0),
        Sound::Off => (vec![n(1046.5, 0.0, 0.05, 0.7), n(698.46, 0.04, 0.07, 0.8)], 55.0),
        Sound::Tick => (vec![n(1567.98, 0.0, 0.022, 0.8)], 170.0),
        Sound::Open => (vec![n(392.0, 0.0, 0.12, 0.6), n(587.33, 0.05, 0.18, 0.7)], 20.0),
        Sound::Close => (vec![n(587.33, 0.0, 0.1, 0.6), n(392.0, 0.045, 0.16, 0.7)], 24.0),
    }
}

/// The notes of the gentler packs: lower, closer together and longer, so that a click is a touch and no beep.
fn gentle_voice_of(s: Sound) -> (Vec<Note>, f32) {
    let n = |freq, start, length, gain| Note { freq, start, length, gain };
    match s {
        Sound::Notify => (vec![n(659.25, 0.0, 0.3, 0.7), n(880.0, 0.11, 0.42, 0.75)], 8.0),
        Sound::Briefing => (vec![n(440.0, 0.0, 0.36, 0.7), n(659.25, 0.02, 0.3, 0.2)], 8.0),
        Sound::Confirm => (vec![n(523.25, 0.0, 0.24, 0.6), n(659.25, 0.08, 0.26, 0.6), n(783.99, 0.16, 0.4, 0.7)], 8.5),
        Sound::Saved => (vec![n(698.46, 0.0, 0.2, 0.6), n(1046.5, 0.05, 0.24, 0.35)], 14.0),
        Sound::Error => (vec![n(392.0, 0.0, 0.18, 0.7), n(311.13, 0.1, 0.3, 0.75)], 11.0),
        Sound::Click => (vec![n(720.0, 0.0, 0.09, 0.8)], 38.0),
        Sound::On => (vec![n(620.0, 0.0, 0.08, 0.55), n(830.0, 0.055, 0.12, 0.8)], 32.0),
        Sound::Off => (vec![n(780.0, 0.0, 0.08, 0.6), n(580.0, 0.055, 0.12, 0.75)], 32.0),
        Sound::Tick => (vec![n(980.0, 0.0, 0.04, 0.8)], 85.0),
        Sound::Open => (vec![n(440.0, 0.0, 0.14, 0.55), n(587.33, 0.06, 0.22, 0.75)], 17.0),
        Sound::Close => (vec![n(587.33, 0.0, 0.12, 0.55), n(440.0, 0.055, 0.2, 0.7)], 19.0),
    }
}

/// Takes the edge off a mix: two low-passes one after the other, a few early echoes, and an end that fades.
fn round_off(mix: &mut [f32], round: &Round) {
    let k = 1.0 - (-2.0 * std::f32::consts::PI * round.cut / RATE as f32).exp();
    for _ in 0..2 {
        let mut y = 0.0;
        for x in mix.iter_mut() {
            y += k * (*x - y);
            *x = y;
        }
    }
    if round.room > 0.0 {
        let dry = mix.to_vec();
        for (ms, gain) in [(11.0f32, 1.0), (19.0, 0.7), (31.0, 0.45), (47.0, 0.25)] {
            let late = (ms * RATE as f32 / 1000.0).round() as usize;
            for (x, d) in mix.iter_mut().skip(late).zip(&dry) {
                *x += d * gain * round.room * 2.0;
            }
        }
    }
    let end = (0.008 * RATE as f32).round();
    for (i, x) in mix.iter_mut().rev().enumerate().take(end as usize) {
        *x *= i as f32 / end;
    }
}

/// The same noise each time: from -1 to 1.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / 8_388_608.0 - 1.0
    }
}

/// A complete in-memory WAV (16-bit mono PCM, 44.1 kHz) for `s` of `pack` at `volume` 0..1.
pub fn synthesize_sound(s: Sound, pack: Pack, volume: f32) -> Vec<u8> {
    let timbre = pack.timbre();
    let (notes, decay) = if timbre.round.is_some() { gentle_voice_of(s) } else { voice_of(s) };
    let decay = decay * timbre.decay;
    let mut duration = 0f32;
    for n in &notes {
        duration = maxf(duration, n.start + n.length);
    }
    duration += if timbre.round.as_ref().is_some_and(|r| r.room > 0.0) { 0.1 } else { 0.01 };
    let frames = (duration * RATE as f32) as i32;
    let mut mix = vec![0f32; frames as usize];
    let mut noise = Noise(0x9E37_79B9);
    for n in &notes {
        let a = (n.start * RATE as f32) as i32;
        let len = (n.length * RATE as f32) as i32;
        let mut i = 0;
        while i < len && a + i < frames {
            let t = i as f32 / RATE as f32;
            let attack = minf(1.0, t / timbre.attack);
            let attack = if timbre.round.is_some() { attack * attack * (3.0 - 2.0 * attack) } else { attack };
            let release = minf(1.0, (n.length - t) / 0.010);
            let env = attack * (-decay * t).exp() * maxf(0.0, release);
            let w = 2.0 * 3.141_592_65 * (n.freq * timbre.pitch) * t;
            let mut tone = 0f32;
            for &[ratio, gain, faster] in timbre.partials {
                let fades = if faster > 1.0 { (-decay * (faster - 1.0) * t).exp() } else { 1.0 };
                tone += gain * fades * (ratio * w).sin();
            }
            let mut sample = n.gain * env * tone;
            if timbre.noise > 0.0 {
                sample += n.gain
                    * timbre.noise
                    * attack
                    * (-timbre.noise_decay * t).exp()
                    * maxf(0.0, release)
                    * noise.next();
            }
            mix[(a + i) as usize] += sample;
            i += 1;
        }
    }
    if let Some(round) = &timbre.round {
        round_off(&mut mix, round);
    }
    let mut peak = 1e-6f32;
    for &x in &mix {
        peak = maxf(peak, x.abs());
    }
    let scale = s.level() * timbre.round.map_or(1.0, |r| r.level) * clampf(volume, 0.0, 1.0) / peak;
    let data = frames as usize * 2;
    let mut wav = vec![0u8; 44 + data];
    wav[0..4].copy_from_slice(b"RIFF");
    wav[4..8].copy_from_slice(&((36 + data) as u32).to_le_bytes());
    wav[8..16].copy_from_slice(b"WAVEfmt ");
    wav[16..20].copy_from_slice(&16u32.to_le_bytes());
    wav[20..22].copy_from_slice(&1u16.to_le_bytes());
    wav[22..24].copy_from_slice(&1u16.to_le_bytes());
    wav[24..28].copy_from_slice(&(RATE as u32).to_le_bytes());
    wav[28..32].copy_from_slice(&((RATE * 2) as u32).to_le_bytes());
    wav[32..34].copy_from_slice(&2u16.to_le_bytes());
    wav[34..36].copy_from_slice(&16u16.to_le_bytes());
    wav[36..40].copy_from_slice(b"data");
    wav[40..44].copy_from_slice(&(data as u32).to_le_bytes());
    for i in 0..frames as usize {
        let sample = crate::cpp::lround(clampf(mix[i] * scale, -1.0, 1.0) * 32767.0) as i32;
        wav[44 + i * 2..46 + i * 2].copy_from_slice(&(sample as i16 as u16).to_le_bytes());
    }
    wav
}

static REPORT: OnceLock<fn(&str)> = OnceLock::new();

/// Who writes down what became of the sounds; called from any thread.
pub fn set_report(to: fn(&str)) {
    let _ = REPORT.set(to);
}

/// One line about a sound. After the first ones no more: a slider ticks twenty times a second.
pub(crate) fn report(line: &str) {
    static SAID: AtomicU32 = AtomicU32::new(0);
    if let Some(to) = REPORT.get()
        && SAID.fetch_add(1, Ordering::Relaxed) < 60
    {
        to(line);
    }
}

/// What the settings are, when they are others than the last time. (Whoever hears nothing may have the sounds off.)
pub fn report_settings(line: String) {
    static LAST: Mutex<String> = Mutex::new(String::new());
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last != line {
        if let Some(to) = REPORT.get() {
            to(&line);
        }
        *last = line;
    }
}

static OUTPUT: AtomicBool = AtomicBool::new(true);

/// Disables playback entirely (the preview harness and tests).
pub fn set_sound_output_enabled(on: bool) {
    OUTPUT.store(on, Ordering::Relaxed);
}

/// The sounds of one pack for the user's hand and one for what Vigil tells, each at one volume, made when they are first needed. Another
/// pack or volume takes their place: nothing piles up.
#[derive(Debug, Default)]
struct Cache {
    of: [Option<(Pack, u32)>; 2],
    wavs: [Option<Arc<[u8]>>; Sound::ALL.len()],
    /// Until then a sound plays that tells the user something.
    telling_until: Option<Instant>,
    ticked: Option<Instant>,
}

impl Cache {
    /// Whether it may be heard now.
    fn due(&mut self, s: Sound, now: Instant) -> bool {
        if s.is_touch() && self.telling_until.is_some_and(|end| now < end) {
            return false;
        }
        if s == Sound::Tick {
            // A slider that is dragged: a ripple, no buzzing.
            if self.ticked.is_some_and(|at| now.saturating_duration_since(at) < Duration::from_millis(45)) {
                return false;
            }
            self.ticked = Some(now);
        }
        true
    }

    /// What is to be played now, if anything.
    fn next(&mut self, s: Sound, pack: Pack, volume: f32, now: Instant) -> Option<Arc<[u8]>> {
        if !self.due(s, now) {
            return None;
        }
        let of = &mut self.of[usize::from(s.is_touch())];
        if *of != Some((pack, volume.to_bits())) {
            *of = Some((pack, volume.to_bits()));
            for other in Sound::ALL.into_iter().filter(|o| o.is_touch() == s.is_touch()) {
                self.wavs[other as usize] = None;
            }
        }
        let wav = self.wavs[s as usize].get_or_insert_with(|| synthesize_sound(s, pack, volume).into()).clone();
        if !s.is_touch() {
            self.telling_until = Some(now + Duration::from_secs_f32((wav.len() - 44) as f32 / (RATE * 2) as f32));
        }
        Some(wav)
    }
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// Plays `s` if it is `enabled`. Never waits for the sound.
pub fn play_sound(s: Sound, enabled: bool, pack: Pack, volume: f32) {
    if !OUTPUT.load(Ordering::Relaxed) || !enabled {
        return;
    }
    let next = {
        let (mut cache, now) = (CACHE.lock().unwrap_or_else(|e| e.into_inner()), Instant::now());
        let cache = cache.get_or_insert_with(Cache::default);
        let notes = pack.of_the_game(s);
        if !notes.is_empty() && GAME_PLAYS.load(Ordering::Relaxed) {
            if cache.due(s, now) {
                if !s.is_touch() {
                    cache.telling_until = Some(now + Duration::from_millis(400));
                }
                let mut waiting = FOR_THE_GAME.lock().unwrap_or_else(|e| e.into_inner());
                // (A game that stands still does not play everything at once afterwards.)
                if waiting.len() < 8 {
                    waiting.extend(notes.iter().map(|&(sound, pitch, loud)| GameNote {
                        sound,
                        pitch,
                        volume: loud * clampf(volume, 0.0, 1.0),
                    }));
                }
            }
            return;
        }
        cache.next(s, pack, volume, now)
    };
    if let Some(wav) = next {
        report(&format!("{s:?} of {pack:?} at volume {volume:.2}, {} bytes", wav.len()));
        crate::sys::play_wav(wav);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_touch_does_not_cut_off_what_tells_something() {
        let (mut c, now) = (Cache::default(), Instant::now());
        let after = |ms| now + Duration::from_millis(ms);
        assert!(c.next(Sound::Click, Pack::Soft, 0.5, now).is_some());
        assert!(c.next(Sound::Notify, Pack::Soft, 0.5, now).is_some());
        assert!(c.next(Sound::Click, Pack::Soft, 0.5, after(100)).is_none());
        assert!(c.next(Sound::Error, Pack::Soft, 0.5, after(100)).is_some(), "something else to tell is heard");
        assert!(c.next(Sound::Click, Pack::Soft, 0.5, after(900)).is_some());
    }

    #[test]
    fn a_slider_ticks_and_does_not_buzz() {
        let (mut c, now) = (Cache::default(), Instant::now());
        let heard = (0..100u64)
            .filter(|i| c.next(Sound::Tick, Pack::Wood, 0.5, now + Duration::from_millis(i * 5)).is_some())
            .count();
        assert!((8..=12).contains(&heard), "{heard} in half a second");
    }

    #[test]
    fn only_one_pack_and_volume_is_kept() {
        let (mut c, now) = (Cache::default(), Instant::now());
        let first = c.next(Sound::Click, Pack::Soft, 0.5, now).unwrap();
        assert!(Arc::ptr_eq(&first, &c.next(Sound::Click, Pack::Soft, 0.5, now).unwrap()));
        let kept = Arc::downgrade(&first);
        drop(first);
        for i in 0..50 {
            c.next(Sound::Click, Pack::of(i % 11), i as f32 / 50.0, now);
        }
        assert!(kept.upgrade().is_none(), "the old ones are gone");
        assert_eq!(c.wavs.iter().flatten().count(), 1);
        // An alert of another pack does not throw the clicks away.
        let click = c.next(Sound::Click, Pack::Wood, 0.5, now).unwrap();
        c.next(Sound::Notify, Pack::Felt, 0.5, now);
        let later = now + Duration::from_secs(2);
        assert!(Arc::ptr_eq(&click, &c.next(Sound::Click, Pack::Wood, 0.5, later).unwrap()));
    }

    #[test]
    fn the_games_packs_have_every_sound() {
        for pack in [Pack::Minecraft, Pack::NoteBlock] {
            for s in Sound::ALL {
                let notes = pack.of_the_game(s);
                assert!(!notes.is_empty(), "{s:?} of {pack:?}");
                // (The game plays no other pitch.)
                assert!(notes.iter().all(|n| (0.5..=2.0).contains(&n.1) && n.2 > 0.0 && n.2 <= 1.0), "{s:?}");
            }
        }
        assert_eq!((Pack::of(11), Pack::of(12)), (Pack::Minecraft, Pack::NoteBlock));
    }

    #[test]
    fn every_pack_is_heard_and_has_its_own_sounds() {
        let samples = |wav: &[u8]| -> Vec<i32> {
            wav[44..].chunks_exact(2).map(|b| i32::from(i16::from_le_bytes([b[0], b[1]]))).collect()
        };
        let own = Pack::ALL.iter().filter(|p| p.of_the_game(Sound::Click).is_empty());
        for s in Sound::ALL {
            let all: Vec<Vec<i32>> = own.clone().map(|p| samples(&synthesize_sound(s, *p, 1.0))).collect();
            for (i, one) in all.iter().enumerate() {
                let peak = one.iter().map(|x| x.abs()).max().unwrap() as f32 / 32767.0;
                let level = s.level() * Pack::ALL[i].timbre().round.map_or(1.0, |r| r.level);
                assert!((peak - level).abs() < 0.001, "{s:?} of {:?}: {peak}", Pack::ALL[i]);
                // It begins and ends in silence: no crack.
                assert!(one[0].abs() < 40 && one[one.len() - 1].abs() < 40, "{s:?} of {:?}", Pack::ALL[i]);
                assert!(!all[..i].contains(one));
            }
        }
    }
}
