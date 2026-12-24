//! How much a window looks like the game, in a version that Vigil knows ([`SUPPORTED`]). Vigil looks twice, with different
//! weights: `Vigil.exe` over the windows of every process, and `Vigil.dll` over those of its own, where the
//! size tells the game's window from a helper's. Class and title as bytes.

/// LWJGL 2's window class, a GLFW one, or SDL's (26.3 and later). Many other programs have windows of the last two.
pub fn is_game_class(class: &[u8]) -> bool {
    class == b"LWJGL" || class.starts_with(b"GLFW") || class == b"SDL_app"
}

fn words(title: &[u8], lunar: i32, minecraft: i32, version: i32) -> i32 {
    let t = title.to_ascii_lowercase();
    let has = |needle: &[u8], score| if t.windows(needle.len()).any(|w| w == needle) { score } else { 0 };
    let known = version_in(title).is_some_and(|v| SUPPORTED.contains(&v.as_str()));
    has(b"lunar", lunar) + has(b"minecraft", minecraft) + if known { version } else { has(b"1.8.9", version) }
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

/// The versions of Minecraft that this Vigil works in.
pub const SUPPORTED: [&str; 7] = ["1.8.9", "1.21.11", "26.1.2", "26.2", "26.3", "26.4", "26.4.1"];

/// The same in a sentence.
pub const SUPPORTED_WORDS: &str = "1.8.9, 1.21.11 or 26.1.2 to 26.4.1";

/// The version of Minecraft a window's title names: the first word after "Minecraft" or "Lunar" that begins with a digit
/// ("1.21.11", "26.3", "25w45a"). None: the title names no game, or no version.
pub fn version_in(title: &[u8]) -> Option<String> {
    let title = String::from_utf8_lossy(title).to_lowercase();
    let at = [title.find("minecraft"), title.find("lunar")].into_iter().flatten().min()?;
    let word = title[at..].split_whitespace().find(|w| w.starts_with(|c: char| c.is_ascii_digit()))?;
    let end = word.find(|c: char| !(c.is_ascii_alphanumeric() || c == '.')).unwrap_or(word.len());
    Some(word[..end].trim_end_matches('.').to_string())
}

/// A version of Minecraft that is not among the supported ones. Vigil is not loaded into it.
pub fn other_version(class: &[u8], title: &[u8]) -> Option<String> {
    version_in(title).filter(|v| is_game_class(class) && !SUPPORTED.contains(&v.as_str()))
}

/// Whether Vigil may be loaded into it without anyone asking: the window must say that it is what Vigil was made for ("Lunar Client 1.8.9",
/// or "Minecraft 1.8.9", which Vanilla and Forge both say; "Minecraft* 1.21.11" is Fabric's).
pub fn is_supported(class: &[u8], title: &[u8]) -> bool {
    is_game_class(class) && version_in(title).is_some_and(|v| SUPPORTED.contains(&v.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_in_a_title() {
        for (title, version) in [
            ("Lunar Client 1.8.9 (v2.23.23-2648)", Some("1.8.9")),
            ("Lunar Client 1.8.9 (b8fae84/dev)", Some("1.8.9")),
            ("Minecraft 1.8.9", Some("1.8.9")),
            ("Minecraft* 1.21.11 - Multiplayer (3rd-party Server)", Some("1.21.11")),
            ("Minecraft NeoForge* 1.21.11", Some("1.21.11")),
            ("Minecraft 26.3", Some("26.3")),
            ("Minecraft 25w45a", Some("25w45a")),
            ("LUNAR CLIENT MINECRAFT 1.8.9", Some("1.8.9")),
            ("Lunar Client 1.7.10, 2 players", Some("1.7.10")),
            ("Lunar Client", None),
            ("Minecraft Launcher", None),
            ("1.8.9", None),
            ("How to install Forge 1.8.9 - Browser", None),
            ("L\u{fc}nar Client 1.8.9", None),
            ("", None),
        ] {
            assert_eq!(version_in(title.as_bytes()).as_deref(), version, "{title}");
        }
        assert_eq!(version_in(b"Minecraft \xff\xfe 1.8.9"), Some("1.8.9".into()), "bytes that are not text");
    }

    #[test]
    fn only_supported_versions_are_taken() {
        for (class, title, supported, other) in [
            ("LWJGL", "Lunar Client 1.8.9 (v2.23.23-2648)", true, None),
            ("GLFW30", "Lunar Client 1.8.9 (x)", true, None),
            ("LWJGL", "Minecraft 1.8.9", true, None),
            ("LWJGL", "Some other client 1.8.9", false, None),
            ("GLFW30", "Lunar Client 1.21.11 (v2.23.23-2648)", true, None),
            ("GLFW30", "Minecraft 1.21.11", true, None),
            ("GLFW30", "Minecraft* 1.21.11 - Multiplayer (3rd-party Server)", true, None),
            ("GLFW30", "Minecraft NeoForge* 1.21.11", true, None),
            ("GLFW30", "Minecraft 1.21.1", false, Some("1.21.1")),
            ("GLFW30", "Minecraft 1.21.110", false, Some("1.21.110")),
            ("GLFW30", "Minecraft 26.1.2", true, None),
            ("GLFW30", "Minecraft 26.1", false, Some("26.1")),
            ("SDL_app", "Minecraft 26.4.1", true, None),
            ("SDL_app", "Minecraft* 26.3 - Singleplayer", true, None),
            ("SDL_app", "Minecraft 26.5", false, Some("26.5")),
            ("SDL_app", "Another game 2.0", false, None),
            ("LWJGL", "Lunar Client", false, None),
            ("LWJGL", "", false, None),
            ("GLFW30", "Some editor", false, None),
            ("Chrome_WidgetWin_1", "Lunar Client 1.8.9 - Browser", false, None),
            ("Chrome_WidgetWin_1", "Minecraft 1.21.11 - Browser", false, None),
        ] {
            let (class, title) = (class.as_bytes(), title.as_bytes());
            assert_eq!(is_supported(class, title), supported, "{}", String::from_utf8_lossy(title));
            assert_eq!(other_version(class, title).as_deref(), other, "{}", String::from_utf8_lossy(title));
        }
    }

    #[test]
    fn the_sentence_names_every_supported_version() {
        let [first, second, from, .., to] = SUPPORTED;
        assert_eq!(SUPPORTED_WORDS, format!("{first}, {second} or {from} to {to}"));
        // "26.1.2 to 26.4.1" leaves none out that there is: Vigil knows the names of each.
        assert!(SUPPORTED[2..].iter().all(|v| v.starts_with("26.")));
    }

    #[test]
    fn the_launchers_score() {
        assert_eq!(for_launcher(b"LWJGL", b"Lunar Client 1.8.9 (abc)"), 121);
        assert_eq!(for_launcher(b"GLFW30", b"Minecraft 1.8.9"), 61);
        assert_eq!(for_launcher(b"GLFW30", b"Minecraft* 1.21.11 - Singleplayer"), 61);
        assert_eq!(for_launcher(b"GLFW30", b"Minecraft 1.21.1"), 41);
        assert_eq!(for_launcher(b"LWJGL", b""), 1);
        assert_eq!(for_launcher(b"LWJGL", b"LUNAR minecraft 1.8.9"), 161);
        assert_eq!(for_launcher(b"SDL_app", b"Another game"), 1, "no more than any window of GLFW's");
        assert_eq!(for_launcher(b"lwjgl", b"Lunar"), -1);
        assert_eq!(for_launcher(b"GLF", b"Lunar"), -1);
        assert_eq!(for_launcher(b"Chrome_WidgetWin_1", b"Lunar Client"), -1);
    }

    #[test]
    fn the_runtimes_score() {
        assert_eq!(for_runtime(b"LWJGL", b"Lunar Client 1.8.9 (abc)", 854, 480), 100 + 1000 + 200 + 10 + 4);
        assert_eq!(for_runtime(b"LWJGL", b"Minecraft 1.8.9", 1920, 1080), 100 + 500 + 200 + 10 + 20);
        assert_eq!(for_runtime(b"GLFW30", b"Minecraft NeoForge* 1.21.11", 1920, 1080), 100 + 500 + 200 + 10 + 20);
        assert_eq!(for_runtime(b"SDL_app", b"Minecraft 26.3", 1920, 1080), 100 + 500 + 200 + 10 + 20);
        assert_eq!(for_runtime(b"GLFW30", b"", 7680, 4320), 100 + 10 + 50, "the size counts up to 50");
        assert_eq!(for_runtime(b"LWJGL", b"", 0, 480), 100, "minimized");
        assert_eq!(for_runtime(b"LWJGL", b"", i32::MAX, i32::MAX), 160);
        assert_eq!(for_runtime(b"Chrome_WidgetWin_1", b"Lunar Client", 800, 600), -1);
    }
}
