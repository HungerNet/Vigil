//! The Java classes Vigil defines in the game: `java/classes/*.class`, compiled from `java/src` by
//! `tools/build_java.py` and committed, so that a build needs no JDK.

macro_rules! class_bytes {
    ($file:literal) => {
        include_bytes!(concat!("../../../../../java/classes/", $file))
    };
}

pub static VIGIL_MENU_SCREEN: &[u8] = class_bytes!("VigilMenuScreen.class");
/// The same over another screen, which it draws again without a world.
pub static VIGIL_MENU_OVER_SCREEN: &[u8] = class_bytes!("VigilMenuOverScreen.class");
/// The menu's screen in 1.21.11.
pub static VIGIL_MODERN_SCREEN: &[u8] = class_bytes!("VigilModernScreen.class");
/// The same where the game gives Vigil its input (`modern/input.rs`).
pub static VIGIL_INPUT_SCREEN: &[u8] = class_bytes!("VigilInputScreen.class");
/// The chat there, which leaves `/vigil` to Vigil.
pub static VIGIL_CHAT_SCREEN: &[u8] = class_bytes!("VigilChatScreen.class");
/// The shop's chest there, which hears clicks for Fast Buy (`modern/shop.rs`).
pub static VIGIL_SHOP_SCREEN: &[u8] = class_bytes!("VigilShopScreen.class");
/// Minecraft 1.21.11 and later, where the game draws Vigil's picture (`modern/picture.rs`).
pub static VIGIL_PICTURE: &[u8] = class_bytes!("VigilPicture.class");
pub static VIGIL_TOASTS: &[u8] = class_bytes!("VigilToasts.class");
/// The same three and the notes in 1.8.9 (`hookless.rs`).
pub static VIGIL_NOTES: &[u8] = class_bytes!("VigilNotes.class");
pub static VIGIL_OLD_INPUT_SCREEN: &[u8] = class_bytes!("VigilOldInputScreen.class");
pub static VIGIL_OLD_CHAT_SCREEN: &[u8] = class_bytes!("VigilOldChatScreen.class");
pub static VIGIL_OLD_SHOP_SCREEN: &[u8] = class_bytes!("VigilOldShopScreen.class");
pub static VIGIL_CLIENT_PUMP: &[u8] = class_bytes!("VigilClientPump.class");
pub static VIGIL_HITBOX_INSTALLER: &[u8] = class_bytes!("VigilHitboxInstaller.class");
pub static VIGIL_SHUTDOWN: &[u8] = class_bytes!("VigilShutdown.class");
pub static VIGIL_RENDER_GLOBAL: &[u8] = class_bytes!("VigilRenderGlobal.class");

#[cfg(test)]
mod tests {
    use super::*;

    /// Java 8 class files (version 52), the version Lunar's 1.8.9 loads.
    #[test]
    fn classes_are_java_8() {
        for bytes in [
            VIGIL_MENU_SCREEN,
            VIGIL_MENU_OVER_SCREEN,
            VIGIL_MODERN_SCREEN,
            VIGIL_INPUT_SCREEN,
            VIGIL_CHAT_SCREEN,
            VIGIL_SHOP_SCREEN,
            VIGIL_PICTURE,
            VIGIL_TOASTS,
            VIGIL_CLIENT_PUMP,
            VIGIL_HITBOX_INSTALLER,
            VIGIL_RENDER_GLOBAL,
            VIGIL_SHUTDOWN,
        ] {
            assert_eq!(&bytes[..8], &[0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 52]);
        }
    }
}
