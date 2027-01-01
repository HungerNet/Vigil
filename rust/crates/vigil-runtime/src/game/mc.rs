//! Member resolution by MCP and obfuscated names, chat output, sounds and screens. In a 1.21.11 the calls that ask or
//! tell the game something go to [`modern`].

use super::bytecode::{
    VIGIL_INPUT_SCREEN, VIGIL_MENU_OVER_SCREEN, VIGIL_MENU_SCREEN, VIGIL_MODERN_SCREEN, VIGIL_OLD_INPUT_SCREEN,
};
use super::class_finder::find_class;
use super::jvm::{globals, jstring_to_utf8};
use super::modern::client::Client;
use super::modern::input;
use crate::{log, names};
use std::ffi::CStr;
use std::sync::Mutex;
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Native, Obj, jni_failed};
use vigil_ui::sound::{GameNote, GameSound};

fn rlog(m: &str) {
    log::write(b"runtime", m.as_bytes());
}

/// `%p` as MSVC prints it.
pub fn pointer_text(o: Obj) -> String {
    format!("{:016X}", o.0)
}

/// `JniResolveInstanceMethod`: the MCP name, then the obfuscated one (`None` or empty: skipped).
pub fn resolve_instance_method(env: &dyn Jni, cls: Obj, sig: &CStr, mcp: Option<&CStr>, obf: Option<&CStr>) -> Mid {
    if cls.is_null() {
        return Mid::default();
    }
    for n in [mcp, obf].into_iter().flatten().filter(|n| !n.is_empty()) {
        let mid = env.get_method_id(cls, n, sig);
        if !mid.is_null() && !env.exception_check() {
            return mid;
        }
        env.exception_clear();
    }
    Mid::default()
}

/// `JniResolveStaticMethod`.
pub fn resolve_static_method(env: &dyn Jni, cls: Obj, sig: &CStr, mcp: Option<&CStr>, obf: Option<&CStr>) -> Mid {
    if cls.is_null() {
        return Mid::default();
    }
    for n in [mcp, obf].into_iter().flatten().filter(|n| !n.is_empty()) {
        let mid = env.get_static_method_id(cls, n, sig);
        if !mid.is_null() && !env.exception_check() {
            return mid;
        }
        env.exception_clear();
    }
    Mid::default()
}

/// `JniResolveFieldID`.
pub fn resolve_field(env: &dyn Jni, cls: Obj, sig: &CStr, mcp: Option<&CStr>, obf: Option<&CStr>) -> Fid {
    if cls.is_null() {
        return Fid::default();
    }
    for n in [mcp, obf].into_iter().flatten().filter(|n| !n.is_empty()) {
        let fid = env.get_field_id(cls, n, sig);
        if !fid.is_null() && !env.exception_check() {
            return fid;
        }
        env.exception_clear();
    }
    Fid::default()
}

/// `JniResolveFieldIDFlex`: each signature with both names.
pub fn resolve_field_flex(env: &dyn Jni, cls: Obj, mcp: Option<&CStr>, obf: Option<&CStr>, sigs: &[&CStr]) -> Fid {
    if cls.is_null() {
        return Fid::default();
    }
    for sig in sigs {
        let f = resolve_field(env, cls, sig, mcp, obf);
        if !f.is_null() {
            return f;
        }
    }
    Fid::default()
}

/// `JniResolveInstanceMethodAny`: (name, signature) candidates in order.
pub fn resolve_instance_method_any(env: &dyn Jni, cls: Obj, candidates: &[(&CStr, &CStr)]) -> Mid {
    if cls.is_null() {
        return Mid::default();
    }
    for (name, sig) in candidates {
        let mid = env.get_method_id(cls, name, sig);
        if !mid.is_null() && !env.exception_check() {
            return mid;
        }
        env.exception_clear();
    }
    Mid::default()
}

static MODERN: Mutex<Option<Client>> = Mutex::new(None);

/// The game, if it is a 1.21.11; looked up the first time.
pub fn modern(env: &dyn Jni) -> Option<Client> {
    if !names::is_modern() {
        return None;
    }
    let kept = || MODERN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let known = *kept();
    known.or_else(|| {
        let client = Client::look_up(env, find_class);
        *kept() = Some(client);
        Some(client)
    })
}

/// Has the game's chat suggest `/vigil` (1.21.11 and later; before that the server alone does it).
pub fn offer_command(env: &dyn Jni, mc: Obj) {
    if let Some(game) = modern(env) {
        game.offer_command(env, mc);
    }
}

/// Tells the game that its player is there (1.21.11 and later; before that it always draws as often).
pub fn somebody_is_there(env: &dyn Jni, mc: Obj) {
    if let Some(game) = modern(env) {
        game.somebody_is_there(env, mc);
    }
}

/// The menu's screen: its class's name, and the class as Java has it. `over`: it opens over another screen.
fn menu_screen_class(over: bool) -> (&'static CStr, &'static str, &'static [u8]) {
    if input::from_the_game() && !names::is_modern() {
        (c"VigilOldInputScreen", "VigilOldInputScreen", VIGIL_OLD_INPUT_SCREEN)
    } else if input::from_the_game() {
        (c"VigilInputScreen", "VigilInputScreen", VIGIL_INPUT_SCREEN)
    } else if names::is_modern() {
        (c"VigilModernScreen", "VigilModernScreen", VIGIL_MODERN_SCREEN)
    } else if over {
        (c"VigilMenuOverScreen", "VigilMenuOverScreen", VIGIL_MENU_OVER_SCREEN)
    } else {
        (c"VigilMenuScreen", "VigilMenuScreen", VIGIL_MENU_SCREEN)
    }
}

/// The classes of `menu_screen_class` (global references) once defined: the plain one, and the one for over another screen. Only 1.8.9 with
/// Vigil's hooks has two.
static MENU_SCREEN_CLASSES: Mutex<[Obj; 2]> = Mutex::new([Obj(0); 2]);

fn menu_classes() -> [Obj; 2] {
    *MENU_SCREEN_CLASSES.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Which of the two it is.
fn menu_class_place(over: bool) -> usize {
    usize::from(over && !input::from_the_game() && !names::is_modern())
}

/// `logJavaException`: the pending exception's `toString()` logged with the stage, and cleared.
pub fn log_java_exception(env: &dyn Jni, stage: &str) {
    let exception = env.exception_occurred();
    env.exception_clear();
    let mut detail = Vec::new();
    if !exception.is_null() {
        let exception_class = env.get_object_class(exception);
        let to_string = if exception_class.is_null() {
            Mid::default()
        } else {
            env.get_method_id(exception_class, c"toString", c"()Ljava/lang/String;")
        };
        if !to_string.is_null() && !env.exception_check() {
            let text = env.call_object_method(exception, to_string, &[]);
            if !text.is_null() && !env.exception_check() {
                detail = jstring_to_utf8(env, text);
            }
            if !text.is_null() {
                env.delete_local_ref(text);
            }
        }
        if env.exception_check() {
            env.exception_clear();
        }
        if !exception_class.is_null() {
            env.delete_local_ref(exception_class);
        }
        env.delete_local_ref(exception);
    }
    let mut m = format!("{stage} failed").into_bytes();
    if !detail.is_empty() {
        m.extend_from_slice(b": ");
        m.extend_from_slice(detail.split(|&b| b == 0).next().unwrap_or_default());
    }
    log::write(b"runtime", &m);
}

fn load_vigil_menu_screen_class(env: &dyn Jni, over: bool) -> Obj {
    let loader = globals().inject_class_loader;
    if loader.is_null() {
        rlog("menu screen load failed: Minecraft class loader is unavailable");
        return Obj::NULL;
    }
    let (class, called, bytes) = menu_screen_class(over);
    rlog(&format!("defining {called} with loader={}", pointer_text(loader)));
    let mut cls = env.define_class(class, loader, bytes);
    if env.exception_check() || cls.is_null() {
        if env.exception_check() {
            log_java_exception(env, &format!("DefineClass({called})"));
        }
        rlog(&format!("trying ClassLoader.loadClass({called}) fallback"));
        let loader_class = env.get_object_class(loader);
        let mut load_class = if loader_class.is_null() {
            Mid::default()
        } else {
            env.get_method_id(loader_class, c"loadClass", c"(Ljava/lang/String;)Ljava/lang/Class;")
        };
        if env.exception_check() {
            log_java_exception(env, "ClassLoader.loadClass lookup");
            load_class = Mid::default();
        }
        let name = env.new_string_utf(called.as_bytes());
        if !load_class.is_null() && !name.is_null() {
            cls = env.call_object_method(loader, load_class, &[Arg::L(name)]);
            if env.exception_check() {
                log_java_exception(env, &format!("ClassLoader.loadClass({called})"));
                cls = Obj::NULL;
            }
        }
        if !name.is_null() {
            env.delete_local_ref(name);
        }
        if !loader_class.is_null() {
            env.delete_local_ref(loader_class);
        }
    }
    if cls.is_null() {
        rlog(&format!("menu screen load failed: {called} was not defined or found"));
        return Obj::NULL;
    }
    if input::from_the_game() {
        let native = Native { name: c"nativeInput", sig: c"(IIIDD)V", fn_ptr: input::native() };
        if env.register_natives(cls, &[native]) != 0 || jni_failed(env) {
            rlog(&format!("menu screen load failed: {called} takes no native method"));
            env.delete_local_ref(cls);
            return Obj::NULL;
        }
    }
    let g = env.new_global_ref(cls);
    MENU_SCREEN_CLASSES.lock().unwrap_or_else(std::sync::PoisonError::into_inner)[menu_class_place(over)] = g;
    env.delete_local_ref(cls);
    if g.is_null() || env.exception_check() {
        if env.exception_check() {
            log_java_exception(env, &format!("NewGlobalRef({called})"));
        } else {
            rlog("menu screen load failed: NewGlobalRef returned null");
        }
        return Obj::NULL;
    }
    rlog(&format!("{called} class loaded and retained"));
    g
}

fn chat_gui(env: &dyn Jni, mc: Obj) -> Obj {
    if mc.is_null() {
        return Obj::NULL;
    }
    let mc_class = env.get_object_class(mc);
    let fid_ingame = resolve_field_flex(
        env,
        mc_class,
        Some(c"ingameGUI"),
        Some(c"q"),
        &[c"Lnet/minecraft/client/gui/GuiIngame;", c"Lavo;"],
    );
    env.delete_local_ref(mc_class);
    if fid_ingame.is_null() {
        return Obj::NULL;
    }
    let ingame = env.get_object_field(mc, fid_ingame);
    if ingame.is_null() || jni_failed(env) {
        return Obj::NULL;
    }
    let ingame_class = env.get_object_class(ingame);
    let mid = resolve_instance_method_any(
        env,
        ingame_class,
        &[(c"getChatGUI", c"()Lnet/minecraft/client/gui/GuiNewChat;"), (c"d", c"()Lavt;")],
    );
    let mut chat = if mid.is_null() { Obj::NULL } else { env.call_object_method(ingame, mid, &[]) };
    if jni_failed(env) {
        chat = Obj::NULL;
    }
    env.delete_local_ref(ingame_class);
    env.delete_local_ref(ingame);
    chat
}

fn print_component(env: &dyn Jni, mc: Obj, component: Obj) -> bool {
    let chat = chat_gui(env, mc);
    if chat.is_null() {
        return false;
    }
    let chat_class = env.get_object_class(chat);
    let mid = resolve_instance_method_any(
        env,
        chat_class,
        &[(c"printChatMessage", c"(Lnet/minecraft/util/IChatComponent;)V"), (c"a", c"(Leu;)V")],
    );
    let mut ok = false;
    if !mid.is_null() {
        env.call_void_method(chat, mid, &[Arg::L(component)]);
        ok = !jni_failed(env);
    }
    env.delete_local_ref(chat_class);
    env.delete_local_ref(chat);
    ok
}

/// `chatGuiObject`.
pub fn chat_gui_object(env: &dyn Jni, mc: Obj) -> Obj {
    match modern(env) {
        Some(game) => game.chat(env, mc),
        None => chat_gui(env, mc),
    }
}

/// `menuHostReady`.
pub fn menu_host_ready() -> bool {
    menu_classes().iter().any(|c| !c.is_null())
}

/// Whether this screen is one of Vigil's for its menu.
pub fn is_menu_screen(env: &dyn Jni, screen: Obj) -> bool {
    !screen.is_null() && menu_classes().into_iter().any(|class| !class.is_null() && env.is_instance_of(screen, class))
}

/// `printChat`: a legacy-formatted line in the chat.
pub fn print_chat(env: &dyn Jni, mc: Obj, legacy: &[u8]) -> bool {
    if mc.is_null() || legacy.is_empty() {
        return false;
    }
    if let Some(game) = modern(env) {
        return game.print(env, mc, legacy);
    }
    let cct = find_class(env, c"net/minecraft/util/ChatComponentText");
    if cct.is_null() {
        return false;
    }
    let ctor = env.get_method_id(cct, c"<init>", c"(Ljava/lang/String;)V");
    let mut ok = false;
    if !ctor.is_null() && !jni_failed(env) {
        let js = env.new_string_utf(legacy);
        let comp = if js.is_null() { Obj::NULL } else { env.new_object(cct, ctor, &[Arg::L(js)]) };
        if !comp.is_null() && !jni_failed(env) {
            ok = print_component(env, mc, comp);
        }
        if !comp.is_null() {
            env.delete_local_ref(comp);
        }
        if !js.is_null() {
            env.delete_local_ref(js);
        }
    }
    env.delete_local_ref(cct);
    ok
}

/// `printJsonChat`: a JSON chat component in the chat.
pub fn print_json_chat(env: &dyn Jni, mc: Obj, json: &[u8]) -> bool {
    if mc.is_null() || json.is_empty() {
        return false;
    }
    if let Some(game) = modern(env) {
        return game.print_alert(env, mc, json);
    }
    let ser = find_class(env, c"net/minecraft/util/IChatComponent$Serializer");
    if ser.is_null() {
        return false;
    }
    let from_json = resolve_static_method(
        env,
        ser,
        c"(Ljava/lang/String;)Lnet/minecraft/util/IChatComponent;",
        Some(c"jsonToComponent"),
        None,
    );
    let mut ok = false;
    if !from_json.is_null() {
        let js = env.new_string_utf(json);
        let comp = if js.is_null() { Obj::NULL } else { env.call_static_object_method(ser, from_json, &[Arg::L(js)]) };
        if !comp.is_null() && !jni_failed(env) {
            ok = print_component(env, mc, comp);
        } else {
            jni_failed(env);
        }
        if !comp.is_null() {
            env.delete_local_ref(comp);
        }
        if !js.is_null() {
            env.delete_local_ref(js);
        }
    }
    env.delete_local_ref(ser);
    ok
}

/// `sendChatMessage`: the player sends `text` (a chat line or a command).
pub fn send_chat_message(env: &dyn Jni, mc: Obj, text: &[u8]) -> bool {
    if mc.is_null() || text.is_empty() {
        return false;
    }
    if let Some(game) = modern(env) {
        return game.send(env, mc, text);
    }
    let mc_class = env.get_object_class(mc);
    let fid_self = resolve_field_flex(
        env,
        mc_class,
        Some(c"thePlayer"),
        Some(c"h"),
        &[c"Lnet/minecraft/client/entity/EntityPlayerSP;"],
    );
    env.delete_local_ref(mc_class);
    if fid_self.is_null() {
        return false;
    }
    let me = env.get_object_field(mc, fid_self);
    if me.is_null() || jni_failed(env) {
        return false;
    }
    let self_class = env.get_object_class(me);
    let mid = resolve_instance_method(env, self_class, c"(Ljava/lang/String;)V", Some(c"sendChatMessage"), Some(c"e"));
    let mut ok = false;
    if !mid.is_null() {
        let js = env.new_string_utf(text);
        env.call_void_method(me, mid, &[Arg::L(js)]);
        ok = !jni_failed(env);
        env.delete_local_ref(js);
    }
    env.delete_local_ref(self_class);
    env.delete_local_ref(me);
    ok
}

/// `addToSentHistory`.
pub fn add_to_sent_history(env: &dyn Jni, mc: Obj, text: &[u8]) {
    if let Some(game) = modern(env) {
        return game.add_to_sent(env, mc, text);
    }
    let chat = chat_gui(env, mc);
    if chat.is_null() {
        return;
    }
    let chat_class = env.get_object_class(chat);
    let mid = env.get_method_id(chat_class, c"addToSentMessages", c"(Ljava/lang/String;)V");
    if !mid.is_null() && !jni_failed(env) {
        let js = env.new_string_utf(text);
        env.call_void_method(chat, mid, &[Arg::L(js)]);
        jni_failed(env);
        env.delete_local_ref(js);
    } else {
        jni_failed(env);
    }
    env.delete_local_ref(chat_class);
    env.delete_local_ref(chat);
}

/// What 1.8.9 calls it.
fn old_name(sound: GameSound) -> &'static str {
    match sound {
        GameSound::Button => "gui.button.press",
        GameSound::ChestOpen => "random.chestopen",
        GameSound::ChestClose => "random.chestclosed",
        GameSound::Orb => "random.orb",
        GameSound::LevelUp => "random.levelup",
        GameSound::Pop => "random.pop",
        GameSound::Harp => "note.harp",
        GameSound::Bass => "note.bass",
        GameSound::Hat => "note.hat",
        GameSound::Pling => "note.pling",
    }
}

/// How loud the game plays a sound of its menus that says nothing about it.
const USUAL_VOLUME: f32 = 0.25;

/// A sound of 1.8.9's that is as loud as it is told, or null. (`create` makes only the usual ones.)
fn new_old_sound(env: &dyn Jni, class: Obj, name: Obj, note: GameNote) -> Obj {
    let new = env.get_method_id(
        class,
        c"<init>",
        c"(Lnet/minecraft/util/ResourceLocation;FFZILnet/minecraft/client/audio/ISound$AttenuationType;FFF)V",
    );
    if new.is_null() || jni_failed(env) {
        jni_failed(env);
        return Obj::NULL;
    }
    let types = find_class(env, c"net/minecraft/client/audio/ISound$AttenuationType");
    if types.is_null() {
        return Obj::NULL;
    }
    let none = env.get_static_field_id(types, c"NONE", c"Lnet/minecraft/client/audio/ISound$AttenuationType;");
    let nowhere = if none.is_null() || jni_failed(env) { Obj::NULL } else { env.get_static_object_field(types, none) };
    let mut sound = Obj::NULL;
    if !jni_failed(env) && !nowhere.is_null() {
        let at = [Arg::F(0.0), Arg::F(0.0), Arg::F(0.0)];
        let what = [Arg::L(name), Arg::F(note.volume), Arg::F(note.pitch), Arg::Z(false), Arg::I(0), Arg::L(nowhere)];
        sound = env.new_object(class, new, &[&what[..], &at[..]].concat());
        if jni_failed(env) {
            sound = Obj::NULL;
        }
        env.delete_local_ref(nowhere);
    }
    env.delete_local_ref(types);
    sound
}

/// One of the game's own sounds, as its menus play them.
pub fn play_sound(env: &dyn Jni, mc: Obj, note: GameNote) {
    if mc.is_null() {
        return;
    }
    if let Some(game) = modern(env) {
        return game.play_sound(env, mc, note);
    }
    let mc_class = env.get_object_class(mc);
    let mid_sh = resolve_instance_method(
        env,
        mc_class,
        c"()Lnet/minecraft/client/audio/SoundHandler;",
        Some(c"getSoundHandler"),
        Some(c"W"),
    );
    env.delete_local_ref(mc_class);
    if mid_sh.is_null() {
        return;
    }
    let sh = env.call_object_method(mc, mid_sh, &[]);
    if sh.is_null() || jni_failed(env) {
        return;
    }
    let rl_class = find_class(env, c"net/minecraft/util/ResourceLocation");
    let psr_class = find_class(env, c"net/minecraft/client/audio/PositionedSoundRecord");
    if !rl_class.is_null() && !psr_class.is_null() {
        let rl_ctor = env.get_method_id(rl_class, c"<init>", c"(Ljava/lang/String;)V");
        let jname = env.new_string_utf(old_name(note.sound).as_bytes());
        let rl = if !rl_ctor.is_null() && !jni_failed(env) {
            env.new_object(rl_class, rl_ctor, &[Arg::L(jname)])
        } else {
            Obj::NULL
        };
        jni_failed(env);
        let mut sound = Obj::NULL;
        if !rl.is_null() && note.volume != USUAL_VOLUME {
            sound = new_old_sound(env, psr_class, rl, note);
        }
        if !rl.is_null() && sound.is_null() {
            let create = resolve_static_method(
                env,
                psr_class,
                c"(Lnet/minecraft/util/ResourceLocation;F)Lnet/minecraft/client/audio/PositionedSoundRecord;",
                Some(c"create"),
                None,
            );
            if !create.is_null() {
                sound = env.call_static_object_method(psr_class, create, &[Arg::L(rl), Arg::F(note.pitch)]);
            }
            if jni_failed(env) {
                sound = Obj::NULL;
            }
            if sound.is_null() {
                let create1 = resolve_static_method(
                    env,
                    psr_class,
                    c"(Lnet/minecraft/util/ResourceLocation;)Lnet/minecraft/client/audio/PositionedSoundRecord;",
                    Some(c"create"),
                    None,
                );
                if !create1.is_null() {
                    sound = env.call_static_object_method(psr_class, create1, &[Arg::L(rl)]);
                }
                if jni_failed(env) {
                    sound = Obj::NULL;
                }
            }
        }
        if !sound.is_null() {
            let sh_class = env.get_object_class(sh);
            let play = resolve_instance_method(
                env,
                sh_class,
                c"(Lnet/minecraft/client/audio/ISound;)V",
                Some(c"playSound"),
                Some(c"a"),
            );
            if !play.is_null() {
                env.call_void_method(sh, play, &[Arg::L(sound)]);
                jni_failed(env);
            }
            env.delete_local_ref(sh_class);
            env.delete_local_ref(sound);
        }
        if !rl.is_null() {
            env.delete_local_ref(rl);
        }
        if !jname.is_null() {
            env.delete_local_ref(jname);
        }
    }
    if !rl_class.is_null() {
        env.delete_local_ref(rl_class);
    }
    if !psr_class.is_null() {
        env.delete_local_ref(psr_class);
    }
    env.delete_local_ref(sh);
}

static CURRENT_SCREEN_FID: Mutex<Fid> = Mutex::new(Fid(0));
static DISPLAY_SCREEN_MID: Mutex<Mid> = Mutex::new(Mid(0));

/// The runtime's restart (D11): the screen member IDs are resolved again.
pub fn drop_bindings() {
    *MODERN.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    *CURRENT_SCREEN_FID.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Fid(0);
    *DISPLAY_SCREEN_MID.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Mid(0);
}

/// `currentScreen`: Minecraft's open screen (a local reference), or null.
pub fn current_screen(env: &dyn Jni, mc: Obj) -> Obj {
    if mc.is_null() {
        return Obj::NULL;
    }
    if let Some(game) = modern(env) {
        return game.screen(env, mc);
    }
    let mut fid = *CURRENT_SCREEN_FID.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if fid.is_null() {
        let mc_class = env.get_object_class(mc);
        fid = resolve_field_flex(
            env,
            mc_class,
            Some(c"currentScreen"),
            Some(c"m"),
            &[c"Lnet/minecraft/client/gui/GuiScreen;"],
        );
        env.delete_local_ref(mc_class);
        if fid.is_null() {
            return Obj::NULL;
        }
        *CURRENT_SCREEN_FID.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = fid;
    }
    let s = env.get_object_field(mc, fid);
    if jni_failed(env) {
        return Obj::NULL;
    }
    s
}

/// `displayScreen`: Minecraft shows `screen` (null closes the open one).
pub fn display_screen(env: &dyn Jni, mc: Obj, screen: Obj) -> bool {
    if mc.is_null() {
        rlog("displayGuiScreen failed: JNIEnv or Minecraft instance is null");
        return false;
    }
    let (of, mut mid) = match modern(env) {
        Some(game) => game.set_screen(env, mc),
        None => (mc, *DISPLAY_SCREEN_MID.lock().unwrap_or_else(std::sync::PoisonError::into_inner)),
    };
    if of.is_null() {
        rlog("displayGuiScreen failed: the game's interface was not found");
        return false;
    }
    if mid.is_null() {
        let mc_class = env.get_object_class(mc);
        mid = resolve_instance_method(
            env,
            mc_class,
            c"(Lnet/minecraft/client/gui/GuiScreen;)V",
            Some(c"displayGuiScreen"),
            Some(c"a"),
        );
        env.delete_local_ref(mc_class);
        if mid.is_null() {
            rlog("displayGuiScreen failed: method was not found");
            return false;
        }
        *DISPLAY_SCREEN_MID.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = mid;
    }
    env.call_void_method(of, mid, &[Arg::L(screen)]);
    if of != mc {
        env.delete_local_ref(of);
    }
    if env.exception_check() {
        log_java_exception(env, if screen.is_null() { "displayGuiScreen(close)" } else { "displayGuiScreen(open)" });
        return false;
    }
    rlog(&format!("displayGuiScreen({}) completed", if screen.is_null() { "null" } else { "host screen" }));
    true
}

/// `newBlankScreen`: a `VigilMenuScreen` (a local reference), defining its class the first time. `over`: it opens over another screen.
pub fn new_blank_screen(env: &dyn Jni, over: bool) -> Obj {
    let mut cls = menu_classes()[menu_class_place(over)];
    if cls.is_null() {
        cls = load_vigil_menu_screen_class(env, over);
    }
    if cls.is_null() {
        return Obj::NULL;
    }
    let called = menu_screen_class(over).1;
    let ctor = env.get_method_id(cls, c"<init>", c"()V");
    if ctor.is_null() || env.exception_check() {
        if env.exception_check() {
            log_java_exception(env, &format!("{called} constructor lookup"));
        } else {
            rlog(&format!("{called} constructor lookup returned null"));
        }
        return Obj::NULL;
    }
    rlog(&format!("{called} constructor resolved"));
    let screen = env.new_object(cls, ctor, &[]);
    if env.exception_check() {
        log_java_exception(env, &format!("{called} construction"));
        return Obj::NULL;
    }
    if screen.is_null() {
        rlog(&format!("{called} construction returned null"));
    }
    screen
}

/// `isChatScreen`.
pub fn is_chat_screen(env: &dyn Jni, screen: Obj) -> bool {
    if screen.is_null() {
        return false;
    }
    if let Some(game) = modern(env) {
        return game.is_chat(env, screen);
    }
    let chat = find_class(env, c"net/minecraft/client/gui/GuiChat");
    if chat.is_null() {
        return false;
    }
    let is = env.is_instance_of(screen, chat);
    env.delete_local_ref(chat);
    is
}

/// Whether Vigil's menu may open over this screen (null: none is open): the title screen, the pause menu, the settings and the server list. Not
/// where somebody types, as its key is Shift, and not over a chest or an inventory, which the server believes to be open.
pub fn lets_vigil_open(env: &dyn Jni, screen: Obj) -> bool {
    const SCREENS: [&std::ffi::CStr; 4] = [
        c"net/minecraft/client/gui/GuiMainMenu",
        c"net/minecraft/client/gui/GuiIngameMenu",
        c"net/minecraft/client/gui/GuiOptions",
        c"net/minecraft/client/gui/GuiMultiplayer",
    ];
    if screen.is_null() {
        return true;
    }
    if let Some(game) = modern(env) {
        return game.lets_vigil_open(env, screen);
    }
    SCREENS.iter().any(|name| {
        let class = find_class(env, name);
        if class.is_null() {
            return false;
        }
        let is = env.is_instance_of(screen, class);
        env.delete_local_ref(class);
        is
    })
}

/// `chatInputText`: what the chat screen's input field holds.
pub fn chat_input_text(env: &dyn Jni, chat_screen: Obj) -> Vec<u8> {
    if chat_screen.is_null() {
        return Vec::new();
    }
    if let Some(game) = modern(env) {
        return game.typed(env, chat_screen);
    }
    let chat = find_class(env, c"net/minecraft/client/gui/GuiChat");
    if chat.is_null() {
        return Vec::new();
    }
    let fid = resolve_field_flex(
        env,
        chat,
        Some(c"inputField"),
        Some(c"a"),
        &[c"Lnet/minecraft/client/gui/GuiTextField;", c"Lavw;"],
    );
    let mut out = Vec::new();
    if !fid.is_null() && !jni_failed(env) {
        let field = env.get_object_field(chat_screen, fid);
        if !field.is_null() && !jni_failed(env) {
            let tf = env.get_object_class(field);
            let get_text = resolve_instance_method_any(
                env,
                tf,
                &[(c"getText", c"()Ljava/lang/String;"), (c"b", c"()Ljava/lang/String;")],
            );
            if !get_text.is_null() && !jni_failed(env) {
                let js = env.call_object_method(field, get_text, &[]);
                if !js.is_null() && !jni_failed(env) {
                    out = jstring_to_utf8(env, js);
                }
                if !js.is_null() {
                    env.delete_local_ref(js);
                }
            }
            env.delete_local_ref(tf);
            env.delete_local_ref(field);
        }
    }
    env.delete_local_ref(chat);
    out
}
