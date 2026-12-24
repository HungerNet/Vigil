//! `src/game/minecraft_util.{h,cpp}`: the text helpers, an entity's team colour and the Hypixel check. Only
//! what the runtime reaches is ported (the C++ file also holds hitbox and Bed Wars helpers nothing calls).

use super::class_finder::find_class;
use super::jvm::jstring_to_utf8;
use crate::clock::tick_count64;
use crate::replay;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Obj};

/// `Trim`: spaces, tabs, CR and LF at both ends.
pub fn trim(s: &[u8]) -> &[u8] {
    let ws = |c: &u8| matches!(c, b' ' | b'\t' | b'\n' | b'\r');
    let b = s.iter().position(|c| !ws(c)).unwrap_or(s.len());
    let e = s.iter().rposition(|c| !ws(c)).map_or(b, |e| e + 1);
    &s[b..e.max(b)]
}

/// `IsValidIgn`: 3–16 of `[A-Za-z0-9_]`.
pub fn is_valid_ign(s: &[u8]) -> bool {
    (3..=16).contains(&s.len()) && s.iter().all(|&c| c.is_ascii_alphanumeric() || c == b'_')
}

/// `LowerAscii`.
pub fn lower_ascii(s: &[u8]) -> Vec<u8> {
    s.to_ascii_lowercase()
}

/// `StripMinecraftFormatting`: `§x` codes removed (as UTF-8 `C2 A7 x`, or a lone `A7 x`).
pub fn strip_minecraft_formatting(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let b = text[i];
        if b == 0xC2 && i + 1 < text.len() && text[i + 1] == 0xA7 {
            i += if i + 2 < text.len() { 3 } else { 2 };
        } else if b == 0xA7 {
            i += if i + 1 < text.len() { 2 } else { 1 };
        } else {
            out.push(b);
            i += 1;
        }
    }
    out
}

fn color_name_from_section_code(code: u8) -> Option<&'static str> {
    Some(match code {
        b'0' => "black",
        b'1' => "dark_blue",
        b'2' => "dark_green",
        b'3' => "dark_aqua",
        b'4' => "dark_red",
        b'5' => "dark_purple",
        b'6' => "gold",
        b'7' => "gray",
        b'8' => "dark_gray",
        b'9' => "blue",
        b'a' => "green",
        b'b' => "aqua",
        b'c' => "red",
        b'd' => "light_purple",
        b'e' => "yellow",
        b'f' => "white",
        _ => return None,
    })
}

/// The section codes of `text` (`C2 A7 x` with `x` present), in order.
fn section_codes(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        if text[i] == 0xC2 && i + 1 < text.len() && text[i + 1] == 0xA7 && i + 2 < text.len() {
            out.push(text[i + 2]);
            i += 3;
        } else {
            i += 1;
        }
    }
    out
}

fn parse_last_section_color_name(text: &[u8]) -> &'static str {
    section_codes(text).into_iter().filter_map(color_name_from_section_code).next_back().unwrap_or("")
}

fn parse_first_meaningful_color_name(text: &[u8]) -> &'static str {
    let mut first_any = "";
    for color in section_codes(text).into_iter().filter_map(color_name_from_section_code) {
        if first_any.is_empty() {
            first_any = color;
        }
        if color != "white" && color != "gray" {
            return color;
        }
    }
    first_any
}

fn is_default_team_formatting_rgb(rgb: i32) -> bool {
    rgb == 0xFFFFFF || rgb == 0xAAAAAA || rgb == 0x000000
}

fn is_formatting_only_section_code(code: u8) -> bool {
    matches!(code, b'k' | b'l' | b'm' | b'n' | b'o' | b'r')
}

fn prefix_declares_white_team(text: &[u8]) -> bool {
    for code in section_codes(text) {
        if code == b'f' {
            return true;
        }
        if !is_formatting_only_section_code(code) {
            return false;
        }
    }
    false
}

/// `TeamColorNameToRgb`.
pub fn team_color_name_to_rgb(name: &str) -> i32 {
    match name.to_ascii_lowercase().as_str() {
        "black" => 0x000000,
        "dark_blue" => 0x0000AA,
        "dark_green" => 0x00AA00,
        "dark_aqua" => 0x00AAAA,
        "dark_red" => 0xAA0000,
        "dark_purple" => 0xAA00AA,
        "gold" => 0xFFAA00,
        "gray" => 0xAAAAAA,
        "dark_gray" => 0x555555,
        "blue" => 0x5555FF,
        "green" => 0x55FF55,
        "aqua" => 0x55FFFF,
        "red" => 0xFF5555,
        "light_purple" => 0xFF55FF,
        "yellow" => 0xFFFF55,
        _ => 0xFFFFFF,
    }
}

/// `TeamRgbToColorName`.
pub fn team_rgb_to_color_name(rgb: i32) -> &'static str {
    match rgb {
        0xFF5555 => "red",
        0x5555FF => "blue",
        0x55FF55 => "green",
        0xFFFF55 => "yellow",
        0xFF55FF => "light_purple",
        0x55FFFF => "aqua",
        0xFFFFFF => "white",
        0xFFAA00 => "gold",
        0xAAAAAA => "gray",
        0x00AAAA => "dark_aqua",
        0x00AA00 => "dark_green",
        0x0000AA => "dark_blue",
        0xAA0000 => "dark_red",
        0x000000 => "black",
        0xAA00AA => "dark_purple",
        0x555555 => "dark_gray",
        _ => "",
    }
}

/// `getColorIndex()` of an `EnumChatFormatting` (released here), the C++ way: -1 when it cannot be read.
fn chat_format_color_index(env: &dyn Jni, formatting: Obj) -> i32 {
    let fmt_class = find_class(env, c"net/minecraft/util/EnumChatFormatting");
    let mid_idx =
        if fmt_class.is_null() { Mid::default() } else { env.get_method_id(fmt_class, c"getColorIndex", c"()I") };
    let mut color_index = -1;
    if !mid_idx.is_null() && !env.exception_check() {
        color_index = env.call_int_method(formatting, mid_idx, &[]);
        if env.exception_check() {
            env.exception_clear();
            color_index = -1;
        }
    } else {
        env.exception_clear();
    }
    if !fmt_class.is_null() {
        env.delete_local_ref(fmt_class);
    }
    env.delete_local_ref(formatting);
    color_index
}

fn is_explicit_white_team(env: &dyn Jni, team: Obj, prefix: &[u8], suffix: &[u8]) -> bool {
    if prefix_declares_white_team(prefix) || prefix_declares_white_team(suffix) {
        return true;
    }
    if team.is_null() {
        return false;
    }
    let team_class = env.get_object_class(team);
    let mid_get_color = if team_class.is_null() {
        Mid::default()
    } else {
        env.get_method_id(team_class, c"getChatFormat", c"()Lnet/minecraft/util/EnumChatFormatting;")
    };
    if !team_class.is_null() {
        env.delete_local_ref(team_class);
    }
    if mid_get_color.is_null() || env.exception_check() {
        env.exception_clear();
        return false;
    }
    let formatting = env.call_object_method(team, mid_get_color, &[]);
    if formatting.is_null() || env.exception_check() {
        env.exception_clear();
        return false;
    }
    chat_format_color_index(env, formatting) == 15
}

fn team_formatting_color_to_rgb(env: &dyn Jni, team: Obj) -> i32 {
    if team.is_null() {
        return 0;
    }
    let team_class = env.get_object_class(team);
    if team_class.is_null() || env.exception_check() {
        env.exception_clear();
        return 0;
    }
    let mid_get_color = env.get_method_id(team_class, c"getChatFormat", c"()Lnet/minecraft/util/EnumChatFormatting;");
    if mid_get_color.is_null() || env.exception_check() {
        env.exception_clear();
        env.delete_local_ref(team_class);
        return 0;
    }
    let formatting = env.call_object_method(team, mid_get_color, &[]);
    env.delete_local_ref(team_class);
    if formatting.is_null() || env.exception_check() {
        env.exception_clear();
        return 0;
    }
    const IDX_TO_RGB: [i32; 16] = [
        0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xFFAA00, 0xAAAAAA, 0x555555, 0x5555FF, 0x55FF55,
        0x55FFFF, 0xFF5555, 0xFF55FF, 0xFFFF55, 0xFFFFFF,
    ];
    match chat_format_color_index(env, formatting) {
        i @ 0..=15 => IDX_TO_RGB[i as usize],
        _ => 0,
    }
}

fn team_prefix_or_suffix(env: &dyn Jni, team: Obj, suffix: bool) -> Vec<u8> {
    if team.is_null() {
        return Vec::new();
    }
    let team_class = env.get_object_class(team);
    if team_class.is_null() || env.exception_check() {
        env.exception_clear();
        return Vec::new();
    }
    let names: [&std::ffi::CStr; 3] =
        if suffix { [c"getSuffix", c"f", c"getColorSuffix"] } else { [c"getPrefix", c"e", c"getColorPrefix"] };
    let mut mid = Mid::default();
    for name in names {
        mid = env.get_method_id(team_class, name, c"()Ljava/lang/String;");
        if !mid.is_null() && !env.exception_check() {
            break;
        }
        env.exception_clear();
        mid = Mid::default();
    }
    if mid.is_null() && !suffix {
        mid = env.get_method_id(team_class, c"getRegisteredName", c"()Ljava/lang/String;");
        if env.exception_check() {
            env.exception_clear();
            mid = Mid::default();
        }
    }
    env.delete_local_ref(team_class);
    if mid.is_null() {
        return Vec::new();
    }
    let js = env.call_object_method(team, mid, &[]);
    if js.is_null() || env.exception_check() {
        env.exception_clear();
        return Vec::new();
    }
    let out = jstring_to_utf8(env, js);
    env.delete_local_ref(js);
    out
}

/// `RgbFromTeamObject`: (rgb, prefix).
fn rgb_from_team_object(env: &dyn Jni, team: Obj) -> (i32, Vec<u8>) {
    if team.is_null() {
        return (0, Vec::new());
    }
    let prefix = team_prefix_or_suffix(env, team, false);
    let suffix = team_prefix_or_suffix(env, team, true);
    let mut name = parse_first_meaningful_color_name(&prefix);
    if name.is_empty() {
        name = parse_first_meaningful_color_name(&suffix);
    }
    if name.is_empty() {
        name = parse_last_section_color_name(&prefix);
    }
    if name.is_empty() {
        name = parse_last_section_color_name(&suffix);
    }
    if !name.is_empty() {
        return (team_color_name_to_rgb(name), prefix);
    }
    let fmt_rgb = team_formatting_color_to_rgb(env, team);
    if fmt_rgb > 0 && !is_default_team_formatting_rgb(fmt_rgb) {
        return (fmt_rgb, prefix);
    }
    (0, prefix)
}

fn team_from_network_info(env: &dyn Jni, info: Obj) -> Obj {
    if info.is_null() {
        return Obj::NULL;
    }
    let info_class = env.get_object_class(info);
    let get = |name: &std::ffi::CStr, sig: &std::ffi::CStr| {
        if info_class.is_null() { Mid::default() } else { env.get_method_id(info_class, name, sig) }
    };
    let mut mid = get(c"getPlayerTeam", c"()Lnet/minecraft/scoreboard/ScorePlayerTeam;");
    if mid.is_null() || env.exception_check() {
        env.exception_clear();
        mid = get(c"i", c"()Lnet/minecraft/scoreboard/Team;");
    }
    let mut team = Obj::NULL;
    if !mid.is_null() && !env.exception_check() {
        team = env.call_object_method(info, mid, &[]);
        if env.exception_check() {
            env.exception_clear();
            team = Obj::NULL;
        }
    } else {
        env.exception_clear();
    }
    if !info_class.is_null() {
        env.delete_local_ref(info_class);
    }
    team
}

fn network_player_info_for_entity(env: &dyn Jni, mc: Obj, mc_class: Obj, entity: Obj, entity_class: Obj) -> Obj {
    if mc.is_null() || mc_class.is_null() || entity.is_null() || entity_class.is_null() {
        return Obj::NULL;
    }
    let mid_profile = env.get_method_id(entity_class, c"getGameProfile", c"()Lcom/mojang/authlib/GameProfile;");
    if mid_profile.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    let profile = env.call_object_method(entity, mid_profile, &[]);
    if profile.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    let profile_class = env.get_object_class(profile);
    let mid_get_id = if profile_class.is_null() {
        Mid::default()
    } else {
        env.get_method_id(profile_class, c"getId", c"()Ljava/util/UUID;")
    };
    if mid_get_id.is_null() || env.exception_check() {
        env.exception_clear();
        if !profile_class.is_null() {
            env.delete_local_ref(profile_class);
        }
        env.delete_local_ref(profile);
        return Obj::NULL;
    }
    let uuid = env.call_object_method(profile, mid_get_id, &[]);
    if !profile_class.is_null() {
        env.delete_local_ref(profile_class);
    }
    env.delete_local_ref(profile);
    if uuid.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    let mid_net =
        env.get_method_id(mc_class, c"getNetHandler", c"()Lnet/minecraft/client/network/NetHandlerPlayClient;");
    if mid_net.is_null() || env.exception_check() {
        env.exception_clear();
        env.delete_local_ref(uuid);
        return Obj::NULL;
    }
    let net = env.call_object_method(mc, mid_net, &[]);
    if net.is_null() || env.exception_check() {
        env.exception_clear();
        env.delete_local_ref(uuid);
        return Obj::NULL;
    }
    let nh_class = env.get_object_class(net);
    let mid_info = if nh_class.is_null() {
        Mid::default()
    } else {
        env.get_method_id(
            nh_class,
            c"getPlayerInfo",
            c"(Ljava/util/UUID;)Lnet/minecraft/client/network/NetworkPlayerInfo;",
        )
    };
    if mid_info.is_null() || env.exception_check() {
        env.exception_clear();
        if !nh_class.is_null() {
            env.delete_local_ref(nh_class);
        }
        env.delete_local_ref(net);
        env.delete_local_ref(uuid);
        return Obj::NULL;
    }
    let info = env.call_object_method(net, mid_info, &[Arg::L(uuid)]);
    if !nh_class.is_null() {
        env.delete_local_ref(nh_class);
    }
    env.delete_local_ref(net);
    env.delete_local_ref(uuid);
    if info.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    info
}

fn team_from_entity(env: &dyn Jni, entity: Obj, entity_class: Obj) -> Obj {
    if entity.is_null() {
        return Obj::NULL;
    }
    let mut mid = if entity_class.is_null() {
        Mid::default()
    } else {
        env.get_method_id(entity_class, c"getTeam", c"()Lnet/minecraft/scoreboard/Team;")
    };
    if mid.is_null() || env.exception_check() {
        env.exception_clear();
        let living = find_class(env, c"net/minecraft/entity/EntityLivingBase");
        if !living.is_null() {
            mid = env.get_method_id(living, c"getTeam", c"()Lnet/minecraft/scoreboard/Team;");
            env.delete_local_ref(living);
        }
        if mid.is_null() || env.exception_check() {
            env.exception_clear();
            return Obj::NULL;
        }
    }
    let team = env.call_object_method(entity, mid, &[]);
    if team.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    team
}

fn team_from_client_player_info(env: &dyn Jni, entity: Obj, entity_class: Obj) -> Obj {
    if entity.is_null() || entity_class.is_null() {
        return Obj::NULL;
    }
    let cp = find_class(env, c"net/minecraft/client/entity/AbstractClientPlayer");
    if cp.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    let is_client_player = env.is_instance_of(entity, cp);
    env.delete_local_ref(cp);
    if !is_client_player {
        return Obj::NULL;
    }
    let mid = env.get_method_id(entity_class, c"getPlayerInfo", c"()Lnet/minecraft/client/network/NetworkPlayerInfo;");
    if mid.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    let info = env.call_object_method(entity, mid, &[]);
    if info.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    let team = team_from_network_info(env, info);
    env.delete_local_ref(info);
    team
}

fn team_from_scoreboard_name(env: &dyn Jni, world: Obj, player_name: &[u8]) -> Obj {
    if world.is_null() || player_name.is_empty() {
        return Obj::NULL;
    }
    let world_class = env.get_object_class(world);
    let mid_sb = if world_class.is_null() {
        Mid::default()
    } else {
        env.get_method_id(world_class, c"getScoreboard", c"()Lnet/minecraft/scoreboard/Scoreboard;")
    };
    if !world_class.is_null() {
        env.delete_local_ref(world_class);
    }
    if mid_sb.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    let scoreboard = env.call_object_method(world, mid_sb, &[]);
    if scoreboard.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    let sb_class = env.get_object_class(scoreboard);
    let mid_team = if sb_class.is_null() {
        Mid::default()
    } else {
        env.get_method_id(
            sb_class,
            c"getPlayersTeam",
            c"(Ljava/lang/String;)Lnet/minecraft/scoreboard/ScorePlayerTeam;",
        )
    };
    if !sb_class.is_null() {
        env.delete_local_ref(sb_class);
    }
    if mid_team.is_null() || env.exception_check() {
        env.exception_clear();
        env.delete_local_ref(scoreboard);
        return Obj::NULL;
    }
    let jname = env.new_string_utf(player_name);
    let team = env.call_object_method(scoreboard, mid_team, &[Arg::L(jname)]);
    env.delete_local_ref(jname);
    env.delete_local_ref(scoreboard);
    if team.is_null() || env.exception_check() {
        env.exception_clear();
        return Obj::NULL;
    }
    team
}

fn entity_plain_name(env: &dyn Jni, entity: Obj, entity_class: Obj) -> Vec<u8> {
    if entity.is_null() {
        return Vec::new();
    }
    let mid = if entity_class.is_null() {
        Mid::default()
    } else {
        env.get_method_id(entity_class, c"getName", c"()Ljava/lang/String;")
    };
    if mid.is_null() || env.exception_check() {
        env.exception_clear();
        return Vec::new();
    }
    let js = env.call_object_method(entity, mid, &[]);
    if js.is_null() || env.exception_check() {
        env.exception_clear();
        return Vec::new();
    }
    let out = jstring_to_utf8(env, js);
    env.delete_local_ref(js);
    out
}

fn rgb_from_entity_display_name(env: &dyn Jni, entity: Obj, entity_class: Obj) -> i32 {
    if entity.is_null() {
        return 0;
    }
    let mid = if entity_class.is_null() {
        Mid::default()
    } else {
        env.get_method_id(entity_class, c"getDisplayName", c"()Lnet/minecraft/util/IChatComponent;")
    };
    if mid.is_null() || env.exception_check() {
        env.exception_clear();
        return 0;
    }
    let comp = env.call_object_method(entity, mid, &[]);
    if comp.is_null() || env.exception_check() {
        env.exception_clear();
        return 0;
    }
    let comp_class = env.get_object_class(comp);
    let mid_fmt = if comp_class.is_null() {
        Mid::default()
    } else {
        env.get_method_id(comp_class, c"getFormattedText", c"()Ljava/lang/String;")
    };
    if !comp_class.is_null() {
        env.delete_local_ref(comp_class);
    }
    if mid_fmt.is_null() || env.exception_check() {
        env.exception_clear();
        env.delete_local_ref(comp);
        return 0;
    }
    let js = env.call_object_method(comp, mid_fmt, &[]);
    env.delete_local_ref(comp);
    if js.is_null() || env.exception_check() {
        env.exception_clear();
        return 0;
    }
    let formatted = jstring_to_utf8(env, js);
    env.delete_local_ref(js);
    let mut name = parse_first_meaningful_color_name(&formatted);
    if name.is_empty() {
        name = parse_last_section_color_name(&formatted);
    }
    if name.is_empty() { 0 } else { team_color_name_to_rgb(name) }
}

/// `HitboxTeamColorInfo` / `TeamRgbResolveResult`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamColor {
    pub rgb: i32,
    pub source: &'static str,
    pub prefix: Vec<u8>,
    pub player_name: Vec<u8>,
}

/// `ResolveEntityTeamColor`: the entity's team colour and where it came from.
pub fn resolve_entity_team_color(env: &dyn Jni, mc: Obj, mc_class: Obj, entity: Obj, entity_class: Obj) -> TeamColor {
    let mut result = TeamColor { rgb: 0xFFFFFF, source: "fallback", prefix: Vec::new(), player_name: Vec::new() };
    result.player_name = entity_plain_name(env, entity, entity_class);
    let try_team = |team: Obj, source: &'static str, result: &mut TeamColor| -> bool {
        if team.is_null() {
            return false;
        }
        let suffix = team_prefix_or_suffix(env, team, true);
        let (rgb, prefix) = rgb_from_team_object(env, team);
        if rgb > 0 && !is_default_team_formatting_rgb(rgb) {
            (result.rgb, result.source, result.prefix) = (rgb, source, prefix);
            env.delete_local_ref(team);
            return true;
        }
        if rgb == 0xFFFFFF && is_explicit_white_team(env, team, &prefix, &suffix) {
            (result.rgb, result.source, result.prefix) = (0xFFFFFF, source, prefix);
            env.delete_local_ref(team);
            return true;
        }
        env.delete_local_ref(team);
        false
    };
    let team_entity = team_from_entity(env, entity, entity_class);
    if try_team(team_entity, "entity.bO", &mut result) {
        return result;
    }
    let fid_world: Fid = env.get_field_id(mc_class, c"theWorld", c"Lnet/minecraft/client/multiplayer/WorldClient;");
    if !fid_world.is_null() && !env.exception_check() {
        let world = env.get_object_field(mc, fid_world);
        if !world.is_null() && !env.exception_check() && !result.player_name.is_empty() {
            let name = result.player_name.clone();
            let team_sb = team_from_scoreboard_name(env, world, &name);
            if try_team(team_sb, "scoreboard.name", &mut result) {
                env.delete_local_ref(world);
                return result;
            }
        } else {
            env.exception_clear();
        }
        if !world.is_null() {
            env.delete_local_ref(world);
        }
    } else {
        env.exception_clear();
    }
    let team_client = team_from_client_player_info(env, entity, entity_class);
    if try_team(team_client, "clientPlayer.info", &mut result) {
        return result;
    }
    let info = network_player_info_for_entity(env, mc, mc_class, entity, entity_class);
    let team_tab = if info.is_null() {
        Obj::NULL
    } else {
        let t = team_from_network_info(env, info);
        env.delete_local_ref(info);
        t
    };
    if try_team(team_tab, "tab.uuid", &mut result) {
        return result;
    }
    let display_rgb = rgb_from_entity_display_name(env, entity, entity_class);
    if display_rgb > 0 && !is_default_team_formatting_rgb(display_rgb) {
        result.rgb = display_rgb;
        result.source = "displayName";
        return result;
    }
    result.rgb = 0;
    result.source = "fallback";
    result
}

/// `GetEntityTeamColorName`.
pub fn entity_team_color_name(env: &dyn Jni, mc: Obj, mc_class: Obj, entity: Obj, entity_class: Obj) -> &'static str {
    let info = resolve_entity_team_color(env, mc, mc_class, entity, entity_class);
    team_color_name(info.rgb, &info.prefix)
}

/// The name of a team's colour, or nothing for who has none. To C++ no colour was "black", which made everyone without a team a teammate of
/// everyone else without one. A team that is black says so in its prefix.
fn team_color_name(rgb: i32, prefix: &[u8]) -> &'static str {
    let from_rgb = if rgb == 0 && replay::knows_no_team() { "" } else { team_rgb_to_color_name(rgb) };
    if !from_rgb.is_empty() && from_rgb != "white" {
        return from_rgb;
    }
    let from_prefix = parse_first_meaningful_color_name(prefix);
    if !from_prefix.is_empty() {
        return from_prefix;
    }
    from_rgb
}

/// `HostEndsWithHypixelNet`.
pub fn host_ends_with_hypixel_net(host_or_ip: &[u8]) -> bool {
    let mut host = lower_ascii(trim(host_or_ip));
    if host.is_empty() {
        return false;
    }
    if let Some(colon) = host.iter().position(|&c| c == b':') {
        host.truncate(colon);
    }
    while matches!(host.last(), Some(b'.' | b' ')) {
        host.pop();
    }
    host == b"hypixel.net" || (host.len() > 12 && host.ends_with(b".hypixel.net"))
}

fn read_server_ip_from_server_data(env: &dyn Jni, server_data: Obj) -> Option<Vec<u8>> {
    let sd_class = env.get_object_class(server_data);
    if sd_class.is_null() || env.exception_check() {
        env.exception_clear();
        return None;
    }
    let mut fid = env.get_field_id(sd_class, c"serverIP", c"Ljava/lang/String;");
    if fid.is_null() || env.exception_check() {
        env.exception_clear();
        fid = env.get_field_id(sd_class, c"b", c"Ljava/lang/String;");
        if fid.is_null() || env.exception_check() {
            env.exception_clear();
            env.delete_local_ref(sd_class);
            return None;
        }
    }
    let j_ip = env.get_object_field(server_data, fid);
    env.delete_local_ref(sd_class);
    if j_ip.is_null() || env.exception_check() {
        env.exception_clear();
        return None;
    }
    let host = jstring_to_utf8(env, j_ip);
    env.delete_local_ref(j_ip);
    (!host.is_empty()).then_some(host)
}

/// `ReadMinecraftServerHost`: the address of the server the game is connected to.
pub fn read_minecraft_server_host(env: &dyn Jni, mc: Obj, mc_class: Obj) -> Option<Vec<u8>> {
    if mc.is_null() || mc_class.is_null() {
        return None;
    }
    if let Some(game) = super::mc::modern(env) {
        return game.server_host(env, mc);
    }
    let mut server_data = Obj::NULL;
    let mut mid =
        env.get_method_id(mc_class, c"getCurrentServerData", c"()Lnet/minecraft/client/multiplayer/ServerData;");
    if mid.is_null() || env.exception_check() {
        env.exception_clear();
        mid = env.get_method_id(mc_class, c"D", c"()Lbde;");
        if mid.is_null() || env.exception_check() {
            env.exception_clear();
            mid = Mid::default();
        }
    }
    if !mid.is_null() {
        server_data = env.call_object_method(mc, mid, &[]);
        if env.exception_check() {
            env.exception_clear();
            server_data = Obj::NULL;
        }
    }
    if server_data.is_null() {
        let mut fid =
            env.get_field_id(mc_class, c"currentServerData", c"Lnet/minecraft/client/multiplayer/ServerData;");
        if fid.is_null() || env.exception_check() {
            env.exception_clear();
            fid = env.get_field_id(mc_class, c"Q", c"Lbde;");
            if fid.is_null() || env.exception_check() {
                env.exception_clear();
                fid = Fid::default();
            }
        }
        if !fid.is_null() {
            server_data = env.get_object_field(mc, fid);
            if env.exception_check() {
                env.exception_clear();
                server_data = Obj::NULL;
            }
        }
    }
    if server_data.is_null() {
        return None;
    }
    let host = read_server_ip_from_server_data(env, server_data);
    env.delete_local_ref(server_data);
    host
}

static HYPIXEL_ACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_HYPIXEL_HOST_OK_AT: Mutex<u64> = Mutex::new(0);

/// `VigilIsHypixelServerActive`.
pub fn is_hypixel_server_active() -> bool {
    HYPIXEL_ACTIVE.load(Ordering::Relaxed)
}

/// `VigilUpdateHypixelServerWhitelist`: on Hypixel, with 2.5 s of grace when the address cannot be read.
pub fn update_hypixel_server_whitelist(env: &dyn Jni, mc: Obj, mc_class: Obj) {
    let host = read_minecraft_server_host(env, mc, mc_class);
    let mut last = LAST_HYPIXEL_HOST_OK_AT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let on_hypixel = match host {
        Some(h) if host_ends_with_hypixel_net(&h) => {
            *last = tick_count64();
            true
        }
        Some(_) => {
            *last = 0;
            false
        }
        None => {
            const GRACE_MS: u64 = 2500;
            let now = tick_count64();
            if *last != 0 && now.wrapping_sub(*last) < GRACE_MS {
                true
            } else {
                *last = 0;
                false
            }
        }
    };
    HYPIXEL_ACTIVE.store(on_hypixel, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_helpers() {
        assert_eq!(trim(b" \t a b \r\n"), b"a b");
        assert_eq!(trim(b"   "), b"");
        assert_eq!(strip_minecraft_formatting("§cRed §lbold§".as_bytes()), b"Red bold");
        assert_eq!(strip_minecraft_formatting(b"\xA7cx\xA7"), b"x");
        assert!(is_valid_ign(b"Abc_12") && !is_valid_ign(b"ab") && !is_valid_ign(b"a-bc"));
        assert!(host_ends_with_hypixel_net(b" MC.Hypixel.NET:25565 "));
        assert!(host_ends_with_hypixel_net(b"hypixel.net."));
        assert!(!host_ends_with_hypixel_net(b"nothypixel.net") && !host_ends_with_hypixel_net(b".hypixel.net"));
        assert_eq!(parse_first_meaningful_color_name("§f§7§cX".as_bytes()), "red");
        assert_eq!(parse_first_meaningful_color_name("§f§7".as_bytes()), "white");
        assert_eq!(parse_last_section_color_name("§a§lX§9".as_bytes()), "blue");
        assert!(prefix_declares_white_team("§l§f".as_bytes()) && !prefix_declares_white_team("§c§f".as_bytes()));
    }

    #[test]
    fn who_has_no_team_colour_is_in_no_team() {
        assert_eq!(team_color_name(0, b""), "");
        assert_eq!(team_color_name(0, "§0".as_bytes()), "black");
        assert_eq!(team_color_name(0, "§c".as_bytes()), "red");
        assert_eq!(team_color_name(0xFF5555, b""), "red");
        assert_eq!(team_color_name(0xFFFFFF, b""), "white");
    }
}
