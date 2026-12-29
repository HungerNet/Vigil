//! winmm: the interface's sounds. A thread of its own plays them, as opening the sound card can take a while, and says how that went:
//! `PlaySound` in the background tells of no failure.

use super::Handle;
use crate::sound::report;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// `WAVEFORMATEX`.
#[repr(C, packed)]
struct Format {
    tag: u16,
    channels: u16,
    rate: u32,
    bytes_a_second: u32,
    block: u16,
    bits: u16,
    extra: u16,
}

/// `WAVEHDR`.
#[repr(C)]
struct Header {
    data: *const u8,
    length: u32,
    recorded: u32,
    user: usize,
    flags: u32,
    loops: u32,
    next: usize,
    reserved: usize,
}

/// `WAVEOUTCAPSW`.
#[repr(C)]
#[derive(Default)]
struct Caps {
    maker: u16,
    product: u16,
    version: u32,
    name: [u16; 32],
    formats: u32,
    channels: u16,
    reserved: u16,
    support: u32,
}

const MAPPER: u32 = u32::MAX;
const DONE: u32 = 1;
const PREFERRED_GET: u32 = 0x2015;
/// The sound card stays open this long for the next sound.
const OPEN_FOR: Duration = Duration::from_secs(3);

// SAFETY: these are the documented winmm.dll exports with their C signatures; the safe ones take only values.
#[link(name = "winmm")]
unsafe extern "system" {
    safe fn waveOutGetNumDevs() -> u32;
    safe fn waveOutReset(out: Handle) -> u32;
    safe fn waveOutClose(out: Handle) -> u32;
    fn waveOutOpen(
        out: *mut Handle,
        device: u32,
        format: *const Format,
        callback: usize,
        user: usize,
        flags: u32,
    ) -> u32;
    fn waveOutPrepareHeader(out: Handle, header: *mut Header, size: u32) -> u32;
    fn waveOutUnprepareHeader(out: Handle, header: *mut Header, size: u32) -> u32;
    fn waveOutWrite(out: Handle, header: *mut Header, size: u32) -> u32;
    fn waveOutGetVolume(out: Handle, volume: *mut u32) -> u32;
    fn waveOutGetDevCapsW(device: usize, caps: *mut Caps, size: u32) -> u32;
    fn waveOutGetErrorTextW(error: u32, text: *mut u16, length: u32) -> u32;
    fn waveOutMessage(out: Handle, message: u32, one: *mut u32, two: *mut u32) -> u32;
}

/// Plays a WAV image and returns at once. It takes the place of the one before.
pub fn play_wav(wav: Arc<[u8]>) {
    static WISHES: OnceLock<Option<Sender<Arc<[u8]>>>> = OnceLock::new();
    let wishes = WISHES.get_or_init(|| {
        let (send, wishes) = channel();
        let made = std::thread::Builder::new().name("vigil-sound".into()).spawn(move || serve(&wishes));
        made.map_err(|e| report(&format!("no thread for the sounds: {e}"))).ok().map(|_| send)
    });
    if let Some(wishes) = wishes {
        let _ = wishes.send(wav);
    }
}

fn serve(wishes: &Receiver<Arc<[u8]>>) {
    while let Ok(first) = wishes.recv() {
        let (out, device) = match open() {
            Ok(opened) => opened,
            Err(why) => {
                report(&format!("Windows opened no sound output: {why}; it has {}", waveOutGetNumDevs()));
                continue;
            }
        };
        let on = output(out, device);
        let mut next = Some(first);
        while let Some(wav) = next.take() {
            let (how, newer) = play(out, &wav, wishes);
            report(&format!("{how} on {on}"));
            next = newer.or_else(|| wishes.recv_timeout(OPEN_FOR).ok());
        }
        waveOutClose(out);
    }
}

fn checked(what: &str, error: u32) -> Result<(), String> {
    if error == 0 {
        return Ok(());
    }
    let mut text = [0u16; 256];
    // SAFETY: the buffer has the length that is given.
    let known = unsafe { waveOutGetErrorTextW(error, text.as_mut_ptr(), text.len() as u32) } == 0;
    Err(format!("{what} gave error {error} ({})", if known { words(&text) } else { String::new() }))
}

fn words(text: &[u16]) -> String {
    String::from_utf16_lossy(&text[..text.iter().position(|&c| c == 0).unwrap_or(text.len())])
}

/// An output for what `synthesize_sound` makes, and its number.
fn open() -> Result<(Handle, u32), String> {
    let rate = crate::sound::RATE as u32;
    let format = Format { tag: 1, channels: 1, rate, bytes_a_second: rate * 2, block: 2, bits: 16, extra: 0 };
    first_that_opens(waveOutGetNumDevs(), |device| {
        let mut out = 0;
        // SAFETY: both pointers are to locals that outlive the call; there is no callback.
        checked("waveOutOpen", unsafe { waveOutOpen(&mut out, device, &format, 0, 0, 0) })?;
        Ok(out)
    })
}

/// The mapper stands for the output that Windows uses by default. It is an entry of its own in the registry (`Drivers32`, `wavemapper`), and
/// where that is missing it opens nothing, though every output works: then the outputs themselves, of which Windows lists the default one first.
fn first_that_opens<T>(outputs: u32, open: impl Fn(u32) -> Result<T, String>) -> Result<(T, u32), String> {
    let why = match open(MAPPER) {
        Ok(out) => return Ok((out, MAPPER)),
        Err(why) => why,
    };
    (0..outputs).find_map(|device| open(device).ok().map(|out| (out, device))).ok_or(why)
}

/// For the log: which output it is, of how many, and how loud Windows lets this program be.
fn output(out: Handle, opened: u32) -> String {
    let (mut device, mut flags, mut volume, mut caps) = (opened, 0, 0, Caps::default());
    // SAFETY: each pointer is to a local of the type that the function writes, and outlives the call.
    unsafe {
        if opened == MAPPER {
            waveOutMessage(MAPPER as Handle, PREFERRED_GET, &mut device, &mut flags);
        }
        let id = if device == MAPPER { usize::MAX } else { device as usize };
        waveOutGetDevCapsW(id, &mut caps, size_of::<Caps>() as u32);
        waveOutGetVolume(out, &mut volume);
    }
    format!(
        "\"{}\" (of {} outputs{}), where Windows has this game at {} %",
        words(&caps.name),
        waveOutGetNumDevs(),
        if opened == MAPPER { "" } else { "; Windows' default entry does not work" },
        (volume & 0xFFFF) * 100 / 0xFFFF // the left side; for one channel the other may be 0
    )
}

/// Plays it to its end, or until another one is wanted, which it gives back. In words, how it went.
fn play(out: Handle, wav: &[u8], wishes: &Receiver<Arc<[u8]>>) -> (String, Option<Arc<[u8]>>) {
    let data = &wav[44.min(wav.len())..];
    let long = Duration::from_millis(data.len() as u64 * 1000 / (crate::sound::RATE as u64 * 2));
    let mut header = Header {
        data: data.as_ptr(),
        length: data.len() as u32,
        recorded: 0,
        user: 0,
        flags: 0,
        loops: 0,
        next: 0,
        reserved: 0,
    };
    // From here on Windows writes to it: only through this pointer is it looked at.
    let at = &raw mut header;
    let size = size_of::<Header>() as u32;
    // SAFETY: the header and the samples stay where they are until `waveOutReset` and `waveOutUnprepareHeader` below have taken them back.
    let begun = unsafe {
        checked("waveOutPrepareHeader", waveOutPrepareHeader(out, at, size))
            .and_then(|()| checked("waveOutWrite", waveOutWrite(out, at, size)))
    };
    let (start, mut newer) = (Instant::now(), None);
    // SAFETY: as above. Windows changes the flags on a thread of its own, therefore they are read anew each time.
    let done = || unsafe { (&raw const (*at).flags).read_volatile() } & DONE != 0;
    while begun.is_ok() && !done() && newer.is_none() && start.elapsed() < long + Duration::from_secs(2) {
        newer = wishes.recv_timeout(Duration::from_millis(5)).ok();
    }
    // (Of several that came meanwhile, the last.)
    while let Ok(wav) = wishes.try_recv() {
        newer = Some(wav);
    }
    let how = match begun {
        Err(why) => format!("not played: {why}"),
        Ok(()) if done() => format!("played {} ms in {} ms", long.as_millis(), start.elapsed().as_millis()),
        Ok(()) if newer.is_some() => format!("cut off after {} ms by the next one", start.elapsed().as_millis()),
        Ok(()) => format!("Windows took {} ms of sound and never finished it", long.as_millis()),
    };
    waveOutReset(out);
    // SAFETY: as above; after the reset Windows no longer plays from it.
    unsafe { waveOutUnprepareHeader(out, at, size) };
    (how, newer)
}

#[cfg(test)]
mod tests {
    use super::{MAPPER, first_that_opens};
    use crate::sound::{Pack, Sound, play_sound, set_report};
    use std::time::Duration;

    #[test]
    fn without_a_mapper_the_first_output_that_opens_plays() {
        let working = |works: &'static [u32]| {
            move |device: u32| if works.contains(&device) { Ok(()) } else { Err(format!("no {device}")) }
        };
        assert_eq!(first_that_opens(2, working(&[MAPPER, 0, 1])), Ok(((), MAPPER)));
        assert_eq!(first_that_opens(4, working(&[0, 1, 2, 3])), Ok(((), 0)));
        assert_eq!(first_that_opens(4, working(&[2, 3])), Ok(((), 2)));
        assert_eq!(first_that_opens(2, working(&[])), Err(format!("no {MAPPER}")));
        assert_eq!(first_that_opens(0, working(&[0])), Err(format!("no {MAPPER}")));
    }

    /// To be heard, and read: `cargo test -p vigil-ui -- --ignored --nocapture sounds_of_every_pack`.
    #[test]
    #[ignore = "needs a sound card, and somebody who listens"]
    fn sounds_of_every_pack() {
        set_report(|line| println!("{line}"));
        for pack in Pack::ALL {
            for sound in [Sound::Notify, Sound::Click, Sound::Confirm] {
                play_sound(sound, true, pack, 1.0);
                std::thread::sleep(Duration::from_millis(700));
            }
        }
        play_sound(Sound::Confirm, true, Pack::Soft, 1.0);
        std::thread::sleep(Duration::from_millis(60));
        play_sound(Sound::Error, true, Pack::Soft, 1.0);
        std::thread::sleep(Duration::from_secs(1));
    }
}
