//! `src/ui/sound.*` (removed in P7C-1): interface sounds, synthesized once (sine partials, gentle attack, exponential
//! decay, no clipping) and played from memory. The settings (`ui.sounds`, `ui.soundVolume`) stay in the
//! C++ registry until the pages move (P7C): playback takes their values.

use crate::cpp::{clampf, maxf, minf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Notify,
    Briefing,
    Confirm,
    Saved,
    Error,
}

impl Sound {
    pub const ALL: [Sound; 5] = [Sound::Notify, Sound::Briefing, Sound::Confirm, Sound::Saved, Sound::Error];
}

const RATE: i32 = 44100;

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
    }
}

/// A complete in-memory WAV (16-bit mono PCM, 44.1 kHz) for `s` at `volume` 0..1.
pub fn synthesize_sound(s: Sound, volume: f32) -> Vec<u8> {
    let (notes, decay) = voice_of(s);
    let mut duration = 0f32;
    for n in &notes {
        duration = maxf(duration, n.start + n.length);
    }
    duration += 0.01;
    let frames = (duration * RATE as f32) as i32;
    let mut mix = vec![0f32; frames as usize];
    for n in &notes {
        let a = (n.start * RATE as f32) as i32;
        let len = (n.length * RATE as f32) as i32;
        let mut i = 0;
        while i < len && a + i < frames {
            let t = i as f32 / RATE as f32;
            let attack = minf(1.0, t / 0.006);
            let release = minf(1.0, (n.length - t) / 0.010);
            let env = attack * (-decay * t).exp() * maxf(0.0, release);
            let w = 2.0 * 3.141_592_65 * n.freq * t;
            let tone = w.sin() + 0.18 * (2.0 * w).sin() + 0.06 * (3.0 * w).sin();
            mix[(a + i) as usize] += n.gain * env * tone;
            i += 1;
        }
    }
    let mut peak = 1e-6f32;
    for &x in &mix {
        peak = maxf(peak, x.abs());
    }
    let scale = 0.35 * clampf(volume, 0.0, 1.0) / peak;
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

static OUTPUT: AtomicBool = AtomicBool::new(true);

/// Disables playback entirely (the preview harness and tests).
pub fn set_sound_output_enabled(on: bool) {
    OUTPUT.store(on, Ordering::Relaxed);
}

/// One sound's buffer and the volume it was synthesized at.
type Cached = (f32, Option<&'static [u8]>);

static CACHE: Mutex<[Cached; 5]> = Mutex::new([(-1.0, None); 5]);

/// Plays `s` if interface sounds are on (`enabled`, `volume`: the registry's values). Never blocks.
pub fn play_sound(s: Sound, enabled: bool, volume: f32) {
    if !OUTPUT.load(Ordering::Relaxed) || !enabled {
        return;
    }
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let i = s as usize;
    if cache[i].0.to_bits() != volume.to_bits() || cache[i].1.is_none() {
        crate::sys::stop_sound();
        // PlaySound with SND_MEMORY reads the buffer while it plays: each buffer lives until the end
        // of the process (a new one only when the volume changes).
        cache[i] = (volume, Some(Box::leak(synthesize_sound(s, volume).into_boxed_slice())));
    }
    if let Some(w) = cache[i].1 {
        crate::sys::play_wav(w);
    }
}
