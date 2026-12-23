//! How much a window looks like the game (Minecraft 1.8.9 in Lunar Client). Vigil looks twice, with different
//! weights: `Vigil.exe` over the windows of every process, and `Vigil.dll` over those of its own, where the
//! size tells the game's window from a helper's. Class and title as bytes.

/// LWJGL 2's window class, or a GLFW one.
pub fn is_game_class(class: &[u8]) -> bool {
    class == b"LWJGL" || class.starts_with(b"GLFW")
}

fn words(title: &[u8], lunar: i32, minecraft: i32, version: i32) -> i32 {
    let t = title.to_ascii_lowercase();
    let has = |needle: &[u8], score| if t.windows(needle.len()).any(|w| w == needle) { score } else { 0 };
    has(b"lunar", lunar) + has(b"minecraft", minecraft) + has(b"1.8.9", version)
}

/// `Vigil.exe`'s: negative for a class that is not a game window's.
pub fn for_launcher(class: &[u8], title: &[u8]) -> i32 {
    if is_game_class(class) { 1 + words(title, 100, 40, 20) } else { -1 }
}

/// `Vigil.dll`'s, over the visible windows of the game's process; `width` and `height` are the client area's. The
/// highest wins, the first of equals. Negative for a class that is not a game window's.
pub fn for_runtime(class: &[u8], title: &[u8], width: i32, height: i32) -> i32 {
    if !is_game_class(class) {
        return -1;
    }
    let area = i64::from(width) * i64::from(height);
    let size = if area > 0 { 10 + (area / 100_000).min(50) as i32 } else { 0 };
    100 + words(title, 1000, 500, 200) + size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_launchers_score() {
        assert_eq!(for_launcher(b"LWJGL", b"Lunar Client 1.8.9 (abc)"), 121);
        assert_eq!(for_launcher(b"GLFW30", b"Minecraft 1.8.9"), 61);
        assert_eq!(for_launcher(b"LWJGL", b""), 1);
        assert_eq!(for_launcher(b"LWJGL", b"LUNAR minecraft 1.8.9"), 161);
        assert_eq!(for_launcher(b"lwjgl", b"Lunar"), -1);
        assert_eq!(for_launcher(b"GLF", b"Lunar"), -1);
        assert_eq!(for_launcher(b"Chrome_WidgetWin_1", b"Lunar Client"), -1);
    }

    #[test]
    fn the_runtimes_score() {
        assert_eq!(for_runtime(b"LWJGL", b"Lunar Client 1.8.9 (abc)", 854, 480), 100 + 1000 + 200 + 10 + 4);
        assert_eq!(for_runtime(b"LWJGL", b"Minecraft 1.8.9", 1920, 1080), 100 + 500 + 200 + 10 + 20);
        assert_eq!(for_runtime(b"GLFW30", b"", 7680, 4320), 100 + 10 + 50, "the size counts up to 50");
        assert_eq!(for_runtime(b"LWJGL", b"", 0, 480), 100, "minimized");
        assert_eq!(for_runtime(b"LWJGL", b"", i32::MAX, i32::MAX), 160);
        assert_eq!(for_runtime(b"Chrome_WidgetWin_1", b"Lunar Client", 800, 600), -1);
    }
}
