//! Where a loaded module holds the address of `SwapBuffers`: the slots of its import table. Every read is checked
//! against the module's size, and nothing is followed that is not there.

/// The bytes of a loaded module, by offset from its start; None outside of it.
pub trait Image {
    fn read<const N: usize>(&self, at: usize) -> Option<[u8; N]>;
}

impl Image for [u8] {
    fn read<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        self.get(at..at.checked_add(N)?)?.try_into().ok()
    }
}

fn u16_at(m: &(impl Image + ?Sized), at: usize) -> Option<u16> {
    m.read(at).map(u16::from_le_bytes)
}
fn u32_at(m: &(impl Image + ?Sized), at: usize) -> Option<usize> {
    m.read(at).map(|b| u32::from_le_bytes(b) as usize)
}
fn u64_at(m: &(impl Image + ?Sized), at: usize) -> Option<u64> {
    m.read(at).map(u64::from_le_bytes)
}

/// Whether the text at `at` is exactly `want` and ends there.
fn text_is(m: &(impl Image + ?Sized), at: usize, want: &[u8], ignore_case: bool) -> bool {
    want.iter()
        .chain(&[0])
        .enumerate()
        .all(|(i, &w)| m.read::<1>(at + i).is_some_and(|[c]| c == w || (ignore_case && c.eq_ignore_ascii_case(&w))))
}

const DESCRIPTOR: usize = 20; // IMAGE_IMPORT_DESCRIPTOR
const BY_ORDINAL: u64 = 1 << 63;

/// The offset of a 64-bit image's import directory.
fn import_directory(m: &(impl Image + ?Sized)) -> Option<usize> {
    if u16_at(m, 0)? != 0x5A4D {
        return None; // "MZ"
    }
    let nt = u32_at(m, 0x3C)?;
    if u32_at(m, nt)? != 0x4550 {
        return None; // "PE\0\0"
    }
    let optional = nt + 24;
    if u16_at(m, optional)? != 0x20B {
        return None; // PE32+
    }
    // NumberOfRvaAndSizes, then the directories: exports, imports, …
    if u32_at(m, optional + 108)? < 2 {
        return None;
    }
    let (at, size) = (u32_at(m, optional + 120)?, u32_at(m, optional + 124)?);
    (at != 0 && size != 0).then_some(at)
}

/// The offsets in `m` of every slot that holds an imported `gdi32.dll!SwapBuffers`. A slot is known by its name. A
/// module whose names are gone (no `OriginalFirstThunk`: some packers do that) is known by the address in the
/// slot, `swap_buffers`.
pub fn swap_buffers_slots(m: &(impl Image + ?Sized), swap_buffers: u64) -> Vec<usize> {
    let mut slots = Vec::new();
    let Some(mut descriptor) = import_directory(m) else { return slots };
    // Every read past the module's end is None, so both loops end.
    while let (Some(names), Some(dll), Some(first)) =
        (u32_at(m, descriptor), u32_at(m, descriptor + 12), u32_at(m, descriptor + 16))
    {
        if dll == 0 {
            break;
        }
        descriptor += DESCRIPTOR;
        if first == 0 || !text_is(m, dll, b"gdi32.dll", true) {
            continue;
        }
        let list = if names != 0 { names } else { first };
        for i in 0.. {
            let (at, slot) = (list + 8 * i, first + 8 * i);
            let Some(entry) = u64_at(m, at).filter(|&e| e != 0) else { break };
            let ours = if names == 0 {
                swap_buffers != 0 && entry == swap_buffers
            } else {
                // Two bytes of a hint, then the name.
                entry & BY_ORDINAL == 0 && entry < 1 << 31 && text_is(m, entry as usize + 2, b"SwapBuffers", false)
            };
            if ours && u64_at(m, slot).is_some() {
                slots.push(slot);
            }
        }
    }
    slots
}

/// Modules of other overlays and recorders. Their own `SwapBuffers` imports are left alone: Vigil only needs the
/// game's presenter, and drawing inside another overlay's present call would interfere with it.
pub fn is_foreign_overlay(module: &str) -> bool {
    const OVERLAYS: [&str; 13] = [
        "graphics-hook",
        "obs",
        "discord",
        "overlay",
        "rtss",
        "nvspcap",
        "gameoverlay",
        "steam",
        "medal",
        "fraps",
        "bdcam",
        "action_x64",
        "reshade",
    ];
    let name = module.to_ascii_lowercase();
    OVERLAYS.iter().any(|o| name.contains(o))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SWAP: u64 = 0x7FFB_1234_5678;
    const SIZE: usize = 0x1000;
    const OPTIONAL: usize = 0x80 + 24;

    /// One imported DLL: its name, whether its names are kept, and its functions ("#n": by ordinal).
    type Dll<'a> = (&'a str, bool, &'a [&'a str]);

    /// A crafted module, and where its slots are: by DLL, by function.
    fn module(dlls: &[Dll]) -> (Vec<u8>, Vec<Vec<usize>>) {
        let mut m = vec![0u8; SIZE];
        let put = |m: &mut Vec<u8>, at: usize, b: &[u8]| m[at..at + b.len()].copy_from_slice(b);
        put(&mut m, 0, b"MZ");
        put(&mut m, 0x3C, &0x80u32.to_le_bytes());
        put(&mut m, 0x80, b"PE\0\0");
        put(&mut m, OPTIONAL, &0x20Bu16.to_le_bytes());
        put(&mut m, OPTIONAL + 108, &16u32.to_le_bytes());
        put(&mut m, OPTIONAL + 120, &0x200u32.to_le_bytes());
        put(&mut m, OPTIONAL + 124, &((dlls.len() as u32 + 1) * 20).to_le_bytes());
        let (mut at, mut slots) = (0x400, Vec::new());
        for (d, (name, named, functions)) in dlls.iter().enumerate() {
            let (names, first) = (at, at + 8 * (functions.len() + 1));
            let mut text = first + 8 * (functions.len() + 1);
            slots.push((0..functions.len()).map(|i| first + 8 * i).collect());
            for (i, f) in functions.iter().enumerate() {
                let entry = match f.strip_prefix('#') {
                    Some(n) => BY_ORDINAL | n.parse::<u64>().unwrap(),
                    None => {
                        put(&mut m, text + 2, f.as_bytes());
                        text += f.len() + 4;
                        (text - f.len() - 4) as u64
                    }
                };
                put(&mut m, names + 8 * i, &entry.to_le_bytes());
                let bound = if *f == "SwapBuffers" { SWAP } else { 0x7FFB_0000_0000 + i as u64 };
                put(&mut m, first + 8 * i, &bound.to_le_bytes());
            }
            put(&mut m, text, name.as_bytes());
            let descriptor = 0x200 + 20 * d;
            put(&mut m, descriptor, &(if *named { names as u32 } else { 0 }).to_le_bytes());
            put(&mut m, descriptor + 12, &(text as u32).to_le_bytes());
            put(&mut m, descriptor + 16, &(first as u32).to_le_bytes());
            at = (text + name.len() + 16) & !15;
        }
        (m, slots)
    }

    #[test]
    fn slots_are_found_by_name() {
        let (m, at) = module(&[
            ("KERNEL32.dll", true, &["Sleep", "SwapBuffers"]),
            ("gdi32.DLL", true, &["ChoosePixelFormat", "#12", "SwapBuffers", "SwapBuffersMsc"]),
            ("USER32.dll", true, &["GetDC"]),
            ("GDI32.dll", true, &["SwapBuffers"]),
        ]);
        assert_eq!(swap_buffers_slots(&m[..], SWAP), [at[1][2], at[3][0]]);
        assert_eq!(swap_buffers_slots(&m[..], 0), [at[1][2], at[3][0]], "the address is not needed");
    }

    #[test]
    fn without_names_the_address_tells() {
        let (m, at) = module(&[("GDI32.dll", false, &["ChoosePixelFormat", "SwapBuffers"])]);
        assert_eq!(swap_buffers_slots(&m[..], SWAP), [at[0][1]]);
        assert!(swap_buffers_slots(&m[..], 0).is_empty() && swap_buffers_slots(&m[..], SWAP + 1).is_empty());
    }

    #[test]
    fn what_is_no_64_bit_module_has_none() {
        let (m, _) = module(&[("GDI32.dll", true, &["SwapBuffers"])]);
        for (at, value) in [(0, 0), (0x3C, 0xFF), (0x3F, 0xFF), (0x80, 0), (OPTIONAL + 1, 1), (OPTIONAL + 108, 1)] {
            let mut bad = m.clone();
            bad[at] = value;
            assert!(swap_buffers_slots(&bad[..], SWAP).is_empty(), "{at:#x}");
        }
        assert!(swap_buffers_slots(&[][..], SWAP).is_empty());
    }

    /// Cut short anywhere, or with any 32-bit field of the headers and tables broken: no panic and no endless loop.
    #[test]
    fn a_broken_module_is_survived() {
        let (m, _) = module(&[("GDI32.dll", true, &["SwapBuffers", "#1"]), ("gdi32.dll", false, &["SwapBuffers"])]);
        for n in 0..SIZE {
            swap_buffers_slots(&m[..n], SWAP);
        }
        for at in (0..0x600).step_by(2) {
            for value in [0, 1, SIZE as u32 - 1, SIZE as u32, u32::MAX, 1 << 31, 0x200, 0x400] {
                let mut bad = m.clone();
                bad[at..at + 4].copy_from_slice(&value.to_le_bytes());
                assert!(swap_buffers_slots(&bad[..], SWAP).len() < SIZE);
            }
        }
    }

    #[test]
    fn overlays_are_left_alone() {
        for yes in
            ["graphics-hook64.dll", "DiscordHook64.dll", "GameOverlayRenderer64.dll", "RTSSHooks64.dll", "obs-x.dll"]
        {
            assert!(is_foreign_overlay(yes), "{yes}");
        }
        for no in ["lwjgl64.dll", "opengl32.dll", "Vigil-1.0-dev.36.dll", "nvoglv64.dll", "javaw.exe"] {
            assert!(!is_foreign_overlay(no), "{no}");
        }
    }
}
