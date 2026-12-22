//! The Java classes Vigil defines in the game: `java/classes/*.class`, compiled from `java/src` by
//! `tools/build_java.py` and committed, so that a build needs no JDK.

macro_rules! class_bytes {
    ($file:literal) => {
        include_bytes!(concat!("../../../../../java/classes/", $file))
    };
}

pub static VIGIL_MENU_SCREEN: &[u8] = class_bytes!("VigilMenuScreen.class");
pub static VIGIL_CLIENT_PUMP: &[u8] = class_bytes!("VigilClientPump.class");
pub static VIGIL_HITBOX_INSTALLER: &[u8] = class_bytes!("VigilHitboxInstaller.class");
pub static VIGIL_RENDER_GLOBAL: &[u8] = class_bytes!("VigilRenderGlobal.class");

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes the C++ runtime defines: every `0x..` of its generated header, as many as the header says.
    fn header_bytes(name: &str) -> Vec<u8> {
        let path = format!("{}/../../../src/game/bytecode/{name}.h", env!("CARGO_MANIFEST_DIR"));
        let src = std::fs::read_to_string(path).unwrap();
        let size = src.split("Size = ").nth(1).and_then(|s| s.split(';').next()).unwrap().trim();
        let bytes: Vec<u8> = src.split("0x").skip(1).map(|s| u8::from_str_radix(&s[..2], 16).unwrap()).collect();
        assert_eq!(bytes.len().to_string(), size, "{name}");
        bytes
    }

    /// While the C++ runtime exists (P9_COMPLETION_PLAN.md A2), both define the same classes.
    #[test]
    fn classes_are_the_cpp_runtimes() {
        for (bytes, name) in [
            (VIGIL_MENU_SCREEN, "VigilMenuScreen"),
            (VIGIL_CLIENT_PUMP, "VigilClientPump"),
            (VIGIL_HITBOX_INSTALLER, "VigilHitboxInstaller"),
            (VIGIL_RENDER_GLOBAL, "VigilRenderGlobal"),
        ] {
            assert_eq!(&bytes[..4], &[0xCA, 0xFE, 0xBA, 0xBE], "{name}");
            assert!(bytes == header_bytes(name), "{name}: java/classes and src/game/bytecode differ");
        }
    }
}
