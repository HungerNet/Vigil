//! `src/game/sampler.{h,cpp}`: one `WorldFrame` per game tick — every loaded player's state, read through
//! JNI in the C++ order.

use super::class_finder::find_class;
use super::jvm::jstring_to_utf8;
use super::mc::{resolve_field, resolve_field_flex, resolve_instance_method, resolve_static_method};
use super::minecraft_util::{entity_team_color_name, strip_minecraft_formatting};
use crate::log;
use std::collections::{BTreeMap, HashMap};
use std::ffi::CStr;
use vigil_detection::body::{self, Body, Mining};
use vigil_detection::hashorder::HashOrder;
use vigil_detection::types::mc as dmc;
use vigil_formats::trace::{PlayerFrame, WorldFrame};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Obj, jni_failed};

/// What the sampler could resolve (`SignalStatus`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SignalStatus {
    pub server_positions: bool,
    pub head_rotation: bool,
    pub move_attribute: bool,
    pub potions: bool,
    pub potion_particles: bool,
    pub blocks: bool,
    pub held_item: bool,
    pub swing: bool,
    pub hurt: bool,
    pub profiles: bool,
    pub skins: bool,
    pub tab_list: bool,
    pub latency: bool,
    pub burning: bool,
}

/// `BindingReport`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BindingReport {
    pub total: i32,
    pub missing: i32,
    /// Resolved through a confirmed obfuscated fallback name.
    pub obfuscated: i32,
    /// "missing: isBurning", "posX → s".
    pub notes: Vec<String>,
}

/// An identity seen in the game: `identity::Service::observe` (key, name, uuid, textures).
pub type Observe<'a> = dyn Fn(&[u8], &[u8], &[u8], &[u8]) + 'a;

#[derive(Debug)]
struct Identity {
    uuid: Vec<u8>,
    name: Vec<u8>,
    teammate: bool,
    textures_read: bool,
    skin_texture: u32,
    /// A global reference to the profile's java.util.UUID (tab-list queries).
    uuid_ref: Obj,
    listed: bool,
    ping_ms: i32,
    refreshed_at: i64,
    team_at: i64,
    skin_at: i64,
    tab_at: i64,
}

impl Default for Identity {
    fn default() -> Self {
        Identity {
            uuid: Vec::new(),
            name: Vec::new(),
            teammate: false,
            textures_read: false,
            skin_texture: 0,
            uuid_ref: Obj::NULL,
            listed: false,
            ping_ms: -1,
            refreshed_at: -100000,
            team_at: -100000,
            skin_at: -100000,
            tab_at: -100000,
        }
    }
}

/// The JNI ids and classes the sampler resolves once.
#[derive(Debug, Default)]
struct Ids {
    cls_entity: Obj,
    cls_living: Obj,
    cls_player: Obj,
    cls_other: Obj,
    cls_item: Obj,
    cls_block_pos: Obj,
    cls_block: Obj,
    cls_list: Obj,
    f_world: Fid,
    f_self: Fid,
    f_player_entities: Fid,
    f_entity_id: Fid,
    f_ticks_existed: Fid,
    f_pos_x: Fid,
    f_pos_y: Fid,
    f_pos_z: Fid,
    f_server_x: Fid,
    f_server_y: Fid,
    f_server_z: Fid,
    f_yaw: Fid,
    f_pitch: Fid,
    f_on_ground: Fid,
    f_is_dead: Fid,
    f_in_web: Fid,
    m_sprinting: Mid,
    m_sneaking: Mid,
    m_invisible: Mid,
    m_riding: Mid,
    m_in_water: Mid,
    m_in_lava: Mid,
    f_head_yaw: Fid,
    f_hurt_time: Fid,
    f_swinging: Fid,
    f_swing_progress: Fid,
    m_health: Mid,
    m_on_ladder: Mid,
    m_potions: Mid,
    m_using: Mid,
    m_blocking: Mid,
    m_held: Mid,
    m_profile: Mid,
    f_other_pitch: Fid,
    m_stack_item: Mid,
    m_item_id: Mid,
    m_potion_id: Mid,
    m_potion_amp: Mid,
    m_to_array: Mid,
    m_list_size: Mid,
    m_list_get: Mid,
    m_block_pos_ctor: Mid,
    m_get_block_state: Mid,
    m_state_block: Mid,
    m_block_id: Mid,
    m_profile_id: Mid,
    m_profile_name: Mid,
    m_uuid_to_string: Mid,
    m_profile_props: Mid,
    m_prop_map_get: Mid,
    m_prop_value: Mid,
    /// A global "textures" string.
    textures_key: Obj,
    /// SharedMonsterAttributes.movementSpeed (a global reference).
    move_speed_attr: Obj,
    /// The vanilla sprint modifier's UUID (a global reference).
    sprint_uuid: Obj,
    m_get_attribute: Mid,
    m_attr_value: Mid,
    m_attr_modifier: Mid,
    m_data_watcher: Mid,
    m_watch_int: Mid,
    cls_abstract_client: Obj,
    m_location_skin: Mid,
    m_texture_manager: Mid,
    m_get_texture: Mid,
    m_gl_texture_id: Mid,
    m_net_handler: Mid,
    m_get_player_info: Mid,
    m_response_time: Mid,
    m_burning: Mid,
    /// Who breaks which block: RenderGlobal's list, and what stands in it.
    f_render_global: Fid,
    f_damaged: Fid,
    m_map_empty: Mid,
    m_map_values: Mid,
    f_miner: Fid,
    f_mined_at: Fid,
    f_mined_to: Fid,
    m_pos_x: Mid,
    m_pos_y: Mid,
    m_pos_z: Mid,
    m_opaque: Mid,
}

#[derive(Clone, Copy, Debug)]
struct CachedBlock {
    id: i32,
    at: i64,
}

/// `Sampler`.
#[derive(Debug, Default)]
pub struct Sampler {
    report: BindingReport,
    resolved: bool,
    signals: SignalStatus,
    tick: i64,
    last_ticks_existed: i32,
    last_world: Obj,
    last_self: Obj,
    local_team: &'static str,
    local_team_at: i64,
    /// In C++'s order: `reset` and the clean-up release the entries' references in it.
    identities: HashOrder<i32, Identity>,
    faces: HashMap<Vec<u8>, u32>,
    seen_ids: HashMap<i32, bool>,
    spawns: Vec<i32>,
    /// What each player breaks, and the bodies of those who do.
    mining: BTreeMap<i32, Mining>,
    bodies: Vec<(i32, Body)>,
    block_cache: HashMap<i64, CachedBlock>,
    ids: Ids,
}

pub(super) fn global_class(env: &dyn Jni, name: &CStr) -> Obj {
    let local = find_class(env, name);
    if local.is_null() {
        return Obj::NULL;
    }
    let g = env.new_global_ref(local);
    env.delete_local_ref(local);
    g
}

fn s(c: &CStr) -> String {
    String::from_utf8_lossy(c.to_bytes()).into_owned()
}

fn call_bool(env: &dyn Jni, o: Obj, m: Mid) -> bool {
    if m.is_null() {
        return false;
    }
    let v = env.call_boolean_method(o, m, &[]);
    if jni_failed(env) { false } else { v }
}

impl Sampler {
    pub fn new() -> Self {
        Sampler { last_ticks_existed: -1, local_team_at: -100000, ..Sampler::default() }
    }
    pub fn bindings(&self) -> &BindingReport {
        &self.report
    }
    pub fn signals(&self) -> &SignalStatus {
        &self.signals
    }
    pub fn resolved(&self) -> bool {
        self.resolved
    }
    /// `faceTexture`: the GL texture of the player's skin, if read.
    pub fn face_texture(&self, player_key: &[u8]) -> Option<u32> {
        self.faces.get(player_key).copied().filter(|&t| t != 0)
    }
    /// The spawns not yet taken.
    pub fn spawns(&self) -> &[i32] {
        &self.spawns
    }
    /// The bodies of those who break a block, as of the last frame.
    pub fn take_bodies(&mut self) -> Vec<(i32, Body)> {
        std::mem::take(&mut self.bodies)
    }
    /// `takeSpawns`: the entity ids first seen since the last call.
    pub fn take_spawns(&mut self) -> Vec<i32> {
        std::mem::take(&mut self.spawns)
    }

    fn note(&mut self, resolved: bool, by_name: bool, name: &CStr, obf: Option<&CStr>) {
        self.report.total += 1;
        if !resolved {
            self.report.missing += 1;
            self.report.notes.push(format!("missing: {}", s(name)));
        } else if !by_name {
            self.report.obfuscated += 1;
            self.report.notes.push(format!("{} \u{2192} {}", s(name), obf.map_or("?".into(), s)));
        }
    }

    fn field(&mut self, env: &dyn Jni, cls: Obj, name: &CStr, sig: &CStr, obf: Option<&CStr>) -> Fid {
        if cls.is_null() {
            self.note(false, false, name, obf);
            return Fid::default();
        }
        let mut by_name = env.get_field_id(cls, name, sig);
        if env.exception_check() {
            env.exception_clear();
            by_name = Fid::default();
        }
        let id = if by_name.is_null() { resolve_field(env, cls, sig, Some(name), obf) } else { by_name };
        self.note(!id.is_null(), !by_name.is_null(), name, obf);
        id
    }

    fn method(&mut self, env: &dyn Jni, cls: Obj, name: &CStr, sig: &CStr, obf: Option<&CStr>) -> Mid {
        if cls.is_null() {
            self.note(false, false, name, obf);
            return Mid::default();
        }
        let mut by_name = env.get_method_id(cls, name, sig);
        if env.exception_check() {
            env.exception_clear();
            by_name = Mid::default();
        }
        let id = if by_name.is_null() { resolve_instance_method(env, cls, sig, Some(name), obf) } else { by_name };
        self.note(!id.is_null(), !by_name.is_null(), name, obf);
        id
    }

    fn resolve(&mut self, env: &dyn Jni, mc: Obj) -> bool {
        if self.resolved {
            return true;
        }
        self.report = BindingReport::default();
        let mut d = std::mem::take(&mut self.ids);
        d.cls_entity = global_class(env, c"net/minecraft/entity/Entity");
        d.cls_living = global_class(env, c"net/minecraft/entity/EntityLivingBase");
        d.cls_player = global_class(env, c"net/minecraft/entity/player/EntityPlayer");
        d.cls_other = global_class(env, c"net/minecraft/client/entity/EntityOtherPlayerMP");
        d.cls_item = global_class(env, c"net/minecraft/item/Item");
        d.cls_block_pos = global_class(env, c"net/minecraft/util/BlockPos");
        d.cls_block = global_class(env, c"net/minecraft/block/Block");
        d.cls_list = global_class(env, c"java/util/List");
        if d.cls_entity.is_null() || d.cls_living.is_null() || d.cls_player.is_null() || d.cls_list.is_null() {
            self.ids = d;
            return false;
        }
        let mc_class = env.get_object_class(mc);
        d.f_world = resolve_field_flex(
            env,
            mc_class,
            Some(c"theWorld"),
            Some(c"f"),
            &[c"Lnet/minecraft/client/multiplayer/WorldClient;"],
        );
        d.f_self = resolve_field_flex(
            env,
            mc_class,
            Some(c"thePlayer"),
            Some(c"h"),
            &[c"Lnet/minecraft/client/entity/EntityPlayerSP;"],
        );
        env.delete_local_ref(mc_class);
        let world_base = find_class(env, c"net/minecraft/world/World");
        if !world_base.is_null() {
            d.f_player_entities = self.field(env, world_base, c"playerEntities", c"Ljava/util/List;", Some(c"j"));
            d.m_get_block_state = self.method(
                env,
                world_base,
                c"getBlockState",
                c"(Lnet/minecraft/util/BlockPos;)Lnet/minecraft/block/state/IBlockState;",
                None,
            );
            env.delete_local_ref(world_base);
        }
        let e = d.cls_entity;
        d.f_entity_id = self.field(env, e, c"entityId", c"I", Some(c"c"));
        d.f_ticks_existed = self.field(env, e, c"ticksExisted", c"I", None);
        d.f_pos_x = self.field(env, e, c"posX", c"D", Some(c"s"));
        d.f_pos_y = self.field(env, e, c"posY", c"D", Some(c"t"));
        d.f_pos_z = self.field(env, e, c"posZ", c"D", Some(c"u"));
        d.f_server_x = self.field(env, e, c"serverPosX", c"I", None);
        d.f_server_y = self.field(env, e, c"serverPosY", c"I", None);
        d.f_server_z = self.field(env, e, c"serverPosZ", c"I", None);
        d.f_yaw = self.field(env, e, c"rotationYaw", c"F", Some(c"y"));
        d.f_pitch = self.field(env, e, c"rotationPitch", c"F", Some(c"z"));
        d.f_on_ground = self.field(env, e, c"onGround", c"Z", None);
        d.f_is_dead = self.field(env, e, c"isDead", c"Z", None);
        d.f_in_web = self.field(env, e, c"isInWeb", c"Z", None);
        d.m_sprinting = self.method(env, e, c"isSprinting", c"()Z", Some(c"aw"));
        d.m_sneaking = self.method(env, e, c"isSneaking", c"()Z", Some(c"av"));
        d.m_invisible = self.method(env, e, c"isInvisible", c"()Z", Some(c"ax"));
        d.m_riding = self.method(env, e, c"isRiding", c"()Z", None);
        d.m_in_water = self.method(env, e, c"isInWater", c"()Z", None);
        d.m_in_lava = self.method(env, e, c"isInLava", c"()Z", None);
        let l = d.cls_living;
        d.f_head_yaw = self.field(env, l, c"rotationYawHead", c"F", None);
        d.f_hurt_time = self.field(env, l, c"hurtTime", c"I", Some(c"au"));
        d.f_swinging = self.field(env, l, c"isSwingInProgress", c"Z", Some(c"ar"));
        d.f_swing_progress = self.field(env, l, c"swingProgressInt", c"I", Some(c"as"));
        d.m_health = self.method(env, l, c"getHealth", c"()F", Some(c"bn"));
        d.m_on_ladder = self.method(env, l, c"isOnLadder", c"()Z", None);
        d.m_potions = self.method(env, l, c"getActivePotionEffects", c"()Ljava/util/Collection;", None);
        let p = d.cls_player;
        d.m_using = self.method(env, p, c"isUsingItem", c"()Z", Some(c"bS"));
        d.m_blocking = self.method(env, p, c"isBlocking", c"()Z", Some(c"bW"));
        d.m_held = self.method(env, p, c"getHeldItem", c"()Lnet/minecraft/item/ItemStack;", Some(c"bA"));
        d.m_profile = self.method(env, p, c"getGameProfile", c"()Lcom/mojang/authlib/GameProfile;", Some(c"cd"));
        if !d.cls_other.is_null() {
            d.f_other_pitch = self.field(env, d.cls_other, c"otherPlayerMPPitch", c"D", None);
        }
        let stack = find_class(env, c"net/minecraft/item/ItemStack");
        if !stack.is_null() {
            d.m_stack_item = self.method(env, stack, c"getItem", c"()Lnet/minecraft/item/Item;", Some(c"b"));
            env.delete_local_ref(stack);
        }
        if !d.cls_item.is_null() {
            d.m_item_id = resolve_static_method(
                env,
                d.cls_item,
                c"(Lnet/minecraft/item/Item;)I",
                Some(c"getIdFromItem"),
                Some(c"b"),
            );
        }
        let pe = find_class(env, c"net/minecraft/potion/PotionEffect");
        if !pe.is_null() {
            d.m_potion_id = self.method(env, pe, c"getPotionID", c"()I", None);
            d.m_potion_amp = self.method(env, pe, c"getAmplifier", c"()I", None);
            env.delete_local_ref(pe);
        }
        let coll = env.find_class(c"java/util/Collection");
        if !coll.is_null() {
            d.m_to_array = env.get_method_id(coll, c"toArray", c"()[Ljava/lang/Object;");
            jni_failed(env);
            env.delete_local_ref(coll);
        }
        d.m_list_size = env.get_method_id(d.cls_list, c"size", c"()I");
        d.m_list_get = env.get_method_id(d.cls_list, c"get", c"(I)Ljava/lang/Object;");
        jni_failed(env);
        if !d.cls_block_pos.is_null() {
            d.m_block_pos_ctor = env.get_method_id(d.cls_block_pos, c"<init>", c"(III)V");
        }
        jni_failed(env);
        let st = find_class(env, c"net/minecraft/block/state/IBlockState");
        if !st.is_null() {
            d.m_state_block = self.method(env, st, c"getBlock", c"()Lnet/minecraft/block/Block;", None);
            env.delete_local_ref(st);
        }
        if !d.cls_block.is_null() {
            d.m_block_id = resolve_static_method(
                env,
                d.cls_block,
                c"(Lnet/minecraft/block/Block;)I",
                Some(c"getIdFromBlock"),
                None,
            );
        }
        if crate::replay::newer_checks() {
            self.resolve_mining(env, mc, &mut d);
        }
        let gp = env.find_class(c"com/mojang/authlib/GameProfile");
        if !gp.is_null() {
            d.m_profile_id = env.get_method_id(gp, c"getId", c"()Ljava/util/UUID;");
            d.m_profile_name = env.get_method_id(gp, c"getName", c"()Ljava/lang/String;");
            jni_failed(env);
            env.delete_local_ref(gp);
        } else {
            jni_failed(env);
        }
        let uuid = env.find_class(c"java/util/UUID");
        if !uuid.is_null() {
            d.m_uuid_to_string = env.get_method_id(uuid, c"toString", c"()Ljava/lang/String;");
            jni_failed(env);
            env.delete_local_ref(uuid);
        }
        let attrs = find_class(env, c"net/minecraft/entity/SharedMonsterAttributes");
        if !attrs.is_null() {
            let sf =
                env.get_static_field_id(attrs, c"movementSpeed", c"Lnet/minecraft/entity/ai/attributes/IAttribute;");
            if !sf.is_null() && !jni_failed(env) {
                let a = env.get_static_object_field(attrs, sf);
                if !a.is_null() && !jni_failed(env) {
                    d.move_speed_attr = env.new_global_ref(a);
                }
                if !a.is_null() {
                    env.delete_local_ref(a);
                }
            }
            env.delete_local_ref(attrs);
        }
        d.m_get_attribute = self.method(
            env,
            d.cls_living,
            c"getEntityAttribute",
            c"(Lnet/minecraft/entity/ai/attributes/IAttribute;)Lnet/minecraft/entity/ai/attributes/IAttributeInstance;",
            None,
        );
        let inst = find_class(env, c"net/minecraft/entity/ai/attributes/IAttributeInstance");
        if !inst.is_null() {
            d.m_attr_value = self.method(env, inst, c"getAttributeValue", c"()D", None);
            d.m_attr_modifier = self.method(
                env,
                inst,
                c"getModifier",
                c"(Ljava/util/UUID;)Lnet/minecraft/entity/ai/attributes/AttributeModifier;",
                None,
            );
            env.delete_local_ref(inst);
        }
        let uuid = env.find_class(c"java/util/UUID");
        if !uuid.is_null() {
            let from = env.get_static_method_id(uuid, c"fromString", c"(Ljava/lang/String;)Ljava/util/UUID;");
            let text = env.new_string_utf(b"662A6B8D-DA3E-4C1C-8813-96EA6097278D");
            let u = if !from.is_null() && !text.is_null() {
                env.call_static_object_method(uuid, from, &[Arg::L(text)])
            } else {
                Obj::NULL
            };
            if !u.is_null() && !jni_failed(env) {
                d.sprint_uuid = env.new_global_ref(u);
            }
            if !u.is_null() {
                env.delete_local_ref(u);
            }
            if !text.is_null() {
                env.delete_local_ref(text);
            }
            env.delete_local_ref(uuid);
        }
        jni_failed(env);
        d.m_data_watcher =
            self.method(env, d.cls_entity, c"getDataWatcher", c"()Lnet/minecraft/entity/DataWatcher;", Some(c"H"));
        let dw = find_class(env, c"net/minecraft/entity/DataWatcher");
        if !dw.is_null() {
            d.m_watch_int = self.method(env, dw, c"getWatchableObjectInt", c"(I)I", None);
            env.delete_local_ref(dw);
        }
        let gp = env.find_class(c"com/mojang/authlib/GameProfile");
        if !gp.is_null() {
            d.m_profile_props =
                env.get_method_id(gp, c"getProperties", c"()Lcom/mojang/authlib/properties/PropertyMap;");
            jni_failed(env);
            env.delete_local_ref(gp);
        } else {
            jni_failed(env);
        }
        let pm = env.find_class(c"com/mojang/authlib/properties/PropertyMap");
        if !pm.is_null() {
            d.m_prop_map_get = env.get_method_id(pm, c"get", c"(Ljava/lang/Object;)Ljava/util/Collection;");
            jni_failed(env);
            env.delete_local_ref(pm);
        } else {
            jni_failed(env);
        }
        let prop = env.find_class(c"com/mojang/authlib/properties/Property");
        if !prop.is_null() {
            d.m_prop_value = env.get_method_id(prop, c"getValue", c"()Ljava/lang/String;");
            jni_failed(env);
            env.delete_local_ref(prop);
        } else {
            jni_failed(env);
        }
        let k = env.new_string_utf(b"textures");
        if !k.is_null() {
            d.textures_key = env.new_global_ref(k);
            env.delete_local_ref(k);
        }
        d.cls_abstract_client = global_class(env, c"net/minecraft/client/entity/AbstractClientPlayer");
        if !d.cls_abstract_client.is_null() {
            d.m_location_skin = self.method(
                env,
                d.cls_abstract_client,
                c"getLocationSkin",
                c"()Lnet/minecraft/util/ResourceLocation;",
                Some(c"i"),
            );
        }
        let mcc = env.get_object_class(mc);
        d.m_texture_manager = self.method(
            env,
            mcc,
            c"getTextureManager",
            c"()Lnet/minecraft/client/renderer/texture/TextureManager;",
            None,
        );
        env.delete_local_ref(mcc);
        let tm = find_class(env, c"net/minecraft/client/renderer/texture/TextureManager");
        if !tm.is_null() {
            d.m_get_texture = self.method(
                env,
                tm,
                c"getTexture",
                c"(Lnet/minecraft/util/ResourceLocation;)Lnet/minecraft/client/renderer/texture/ITextureObject;",
                None,
            );
            env.delete_local_ref(tm);
        }
        let to = find_class(env, c"net/minecraft/client/renderer/texture/ITextureObject");
        if !to.is_null() {
            d.m_gl_texture_id = self.method(env, to, c"getGlTextureId", c"()I", None);
            env.delete_local_ref(to);
        }
        jni_failed(env);
        let mcc = env.get_object_class(mc);
        d.m_net_handler = self.method(
            env,
            mcc,
            c"getNetHandler",
            c"()Lnet/minecraft/client/network/NetHandlerPlayClient;",
            Some(c"u"),
        );
        env.delete_local_ref(mcc);
        let nh = find_class(env, c"net/minecraft/client/network/NetHandlerPlayClient");
        if !nh.is_null() {
            d.m_get_player_info = self.method(
                env,
                nh,
                c"getPlayerInfo",
                c"(Ljava/util/UUID;)Lnet/minecraft/client/network/NetworkPlayerInfo;",
                Some(c"a"),
            );
            env.delete_local_ref(nh);
        }
        let npi = find_class(env, c"net/minecraft/client/network/NetworkPlayerInfo");
        if !npi.is_null() {
            d.m_response_time = self.method(env, npi, c"getResponseTime", c"()I", Some(c"c"));
            env.delete_local_ref(npi);
        }
        d.m_burning = self.method(env, d.cls_entity, c"isBurning", c"()Z", None);
        jni_failed(env);

        let sg = &mut self.signals;
        sg.tab_list = !d.m_net_handler.is_null() && !d.m_get_player_info.is_null() && !d.m_profile_id.is_null();
        sg.latency = sg.tab_list && !d.m_response_time.is_null();
        sg.burning = !d.m_burning.is_null();
        sg.server_positions = !d.f_server_x.is_null() && !d.f_server_y.is_null() && !d.f_server_z.is_null();
        sg.head_rotation = !d.f_head_yaw.is_null();
        sg.move_attribute = !d.move_speed_attr.is_null() && !d.m_get_attribute.is_null() && !d.m_attr_value.is_null();
        sg.potion_particles = !d.m_data_watcher.is_null() && !d.m_watch_int.is_null();
        sg.profiles = !d.m_profile_props.is_null()
            && !d.m_prop_map_get.is_null()
            && !d.m_prop_value.is_null()
            && !d.textures_key.is_null();
        sg.skins = !d.cls_abstract_client.is_null()
            && !d.m_location_skin.is_null()
            && !d.m_texture_manager.is_null()
            && !d.m_get_texture.is_null()
            && !d.m_gl_texture_id.is_null();
        sg.potions =
            !d.m_potions.is_null() && !d.m_potion_id.is_null() && !d.m_potion_amp.is_null() && !d.m_to_array.is_null();
        sg.blocks = !d.m_block_pos_ctor.is_null()
            && !d.m_get_block_state.is_null()
            && !d.m_state_block.is_null()
            && !d.m_block_id.is_null();
        sg.held_item = !d.m_held.is_null() && !d.m_stack_item.is_null() && !d.m_item_id.is_null();
        sg.swing = !d.f_swinging.is_null() && !d.f_swing_progress.is_null();
        sg.hurt = !d.f_hurt_time.is_null();
        self.resolved = !d.f_world.is_null()
            && !d.f_self.is_null()
            && !d.f_player_entities.is_null()
            && !d.f_entity_id.is_null()
            && !d.f_pos_x.is_null()
            && !d.f_ticks_existed.is_null()
            && !d.m_list_get.is_null();
        let b = |v: bool| i32::from(v);
        let sg = self.signals;
        log::write(
            b"runtime",
            format!(
                "sampler: resolved={} serverPos={} head={} attribute={} potions={} particles={} blocks={} item={} \
                 swing={} hurt={} profiles={} skins={} tab={} latency={} burning={}",
                b(self.resolved),
                b(sg.server_positions),
                b(sg.head_rotation),
                b(sg.move_attribute),
                b(sg.potions),
                b(sg.potion_particles),
                b(sg.blocks),
                b(sg.held_item),
                b(sg.swing),
                b(sg.hurt),
                b(sg.profiles),
                b(sg.skins),
                b(sg.tab_list),
                b(sg.latency),
                b(sg.burning)
            )
            .as_bytes(),
        );
        self.ids = d;
        self.resolved
    }

    fn release_identity(env: &dyn Jni, id: &mut Identity) {
        if !id.uuid_ref.is_null() {
            env.delete_global_ref(id.uuid_ref);
        }
        id.uuid_ref = Obj::NULL;
    }

    /// `reset`: a new world (or no world): everything per world forgotten.
    pub fn reset(&mut self, env: &dyn Jni) {
        if !self.last_world.is_null() {
            env.delete_weak_global_ref(self.last_world);
        }
        if !self.last_self.is_null() {
            env.delete_weak_global_ref(self.last_self);
        }
        self.last_world = Obj::NULL;
        self.last_self = Obj::NULL;
        self.last_ticks_existed = -1;
        for k in self.identities.keys() {
            if let Some(id) = self.identities.get_mut(&k) {
                Self::release_identity(env, id);
            }
        }
        self.identities.clear();
        self.faces.clear(); // texture ids may be reused after a world change
        self.seen_ids.clear();
        self.spawns.clear();
        self.mining.clear();
        self.bodies.clear();
        self.block_cache.clear();
    }

    #[allow(clippy::too_many_arguments)]
    fn read_profile_extras(
        &mut self,
        env: &dyn Jni,
        mc: Obj,
        entity: Obj,
        profile: Obj,
        id: &mut Identity,
        is_local: bool,
        observe: &Observe<'_>,
    ) {
        let d = &self.ids;
        let key = if !id.uuid.is_empty() { id.uuid.clone() } else { [b"name:".as_slice(), &id.name].concat() };
        if !id.textures_read && self.signals.profiles && !profile.is_null() && !is_local {
            id.textures_read = true;
            let mut textures = Vec::new();
            let props = env.call_object_method(profile, d.m_profile_props, &[]);
            if !props.is_null() && !jni_failed(env) {
                let coll = env.call_object_method(props, d.m_prop_map_get, &[Arg::L(d.textures_key)]);
                if !coll.is_null() && !jni_failed(env) && !d.m_to_array.is_null() {
                    let arr = env.call_object_method(coll, d.m_to_array, &[]);
                    if !arr.is_null() && !jni_failed(env) {
                        if env.get_array_length(arr) > 0 {
                            let prop = env.get_object_array_element(arr, 0);
                            if !prop.is_null() {
                                let v = env.call_object_method(prop, d.m_prop_value, &[]);
                                if !v.is_null() && !jni_failed(env) {
                                    textures = jstring_to_utf8(env, v);
                                }
                                if !v.is_null() {
                                    env.delete_local_ref(v);
                                }
                                env.delete_local_ref(prop);
                            }
                        }
                        env.delete_local_ref(arr);
                    }
                }
                if !coll.is_null() {
                    env.delete_local_ref(coll);
                }
                env.delete_local_ref(props);
            }
            jni_failed(env);
            observe(&key, &id.name, &id.uuid, &textures);
        }
        let interval = if id.skin_texture != 0 { 400 } else { 40 };
        if self.signals.skins && self.tick - id.skin_at >= interval && env.is_instance_of(entity, d.cls_abstract_client)
        {
            id.skin_at = self.tick;
            let rl = env.call_object_method(entity, d.m_location_skin, &[]);
            let tm = if !rl.is_null() && !jni_failed(env) {
                env.call_object_method(mc, d.m_texture_manager, &[])
            } else {
                Obj::NULL
            };
            let tex = if !tm.is_null() && !jni_failed(env) {
                env.call_object_method(tm, d.m_get_texture, &[Arg::L(rl)])
            } else {
                Obj::NULL
            };
            if !tex.is_null() && !jni_failed(env) {
                let gl_id = env.call_int_method(tex, d.m_gl_texture_id, &[]);
                if !jni_failed(env) && gl_id > 0 {
                    id.skin_texture = gl_id as u32;
                    self.faces.insert(key, id.skin_texture);
                }
            }
            jni_failed(env);
            for o in [tex, tm, rl] {
                if !o.is_null() {
                    env.delete_local_ref(o);
                }
            }
        }
    }

    fn resolve_mining(&mut self, env: &dyn Jni, mc: Obj, d: &mut Ids) {
        let mc_class = env.get_object_class(mc);
        d.f_render_global = resolve_field_flex(
            env,
            mc_class,
            Some(c"renderGlobal"),
            Some(c"g"),
            &[c"Lnet/minecraft/client/renderer/RenderGlobal;"],
        );
        env.delete_local_ref(mc_class);
        let renderer = find_class(env, c"net/minecraft/client/renderer/RenderGlobal");
        let progress = find_class(env, c"net/minecraft/client/renderer/DestroyBlockProgress");
        let place = find_class(env, c"net/minecraft/util/Vec3i");
        if !renderer.is_null() && !progress.is_null() && !place.is_null() && !d.cls_block.is_null() {
            d.f_damaged = self.field(env, renderer, c"damagedBlocks", c"Ljava/util/Map;", Some(c"x"));
            d.f_miner = self.field(env, progress, c"miningPlayerEntId", c"I", Some(c"a"));
            d.f_mined_at = self.field(env, progress, c"position", c"Lnet/minecraft/util/BlockPos;", Some(c"b"));
            d.f_mined_to = self.field(env, progress, c"partialBlockProgress", c"I", Some(c"c"));
            d.m_pos_x = self.method(env, place, c"getX", c"()I", Some(c"n"));
            d.m_pos_y = self.method(env, place, c"getY", c"()I", Some(c"o"));
            d.m_pos_z = self.method(env, place, c"getZ", c"()I", Some(c"p"));
            d.m_opaque = self.method(env, d.cls_block, c"isOpaqueCube", c"()Z", Some(c"c"));
        }
        for class in [renderer, progress, place] {
            if !class.is_null() {
                env.delete_local_ref(class);
            }
        }
        let map = env.find_class(c"java/util/Map");
        if !map.is_null() {
            d.m_map_empty = env.get_method_id(map, c"isEmpty", c"()Z");
            d.m_map_values = env.get_method_id(map, c"values", c"()Ljava/util/Collection;");
            env.delete_local_ref(map);
        }
        jni_failed(env);
    }

    /// Who breaks which block, as the server tells it to everybody else.
    fn who_mines(&mut self, env: &dyn Jni, mc: Obj, world: Obj) {
        let before = std::mem::take(&mut self.mining);
        let d = &self.ids;
        let all = [d.f_miner, d.f_mined_at, d.f_mined_to, d.f_damaged, d.f_render_global];
        let ways = [d.m_pos_x, d.m_pos_y, d.m_pos_z, d.m_map_empty, d.m_map_values, d.m_to_array];
        if !self.signals.blocks || all.iter().any(|f| f.is_null()) || ways.iter().any(|m| m.is_null()) {
            return;
        }
        if env.push_local_frame(64) != 0 {
            jni_failed(env);
            return;
        }
        let renderer = env.get_object_field(mc, d.f_render_global);
        let map = if renderer.is_null() { Obj::NULL } else { env.get_object_field(renderer, d.f_damaged) };
        if !map.is_null() && !env.call_boolean_method(map, d.m_map_empty, &[]) && !jni_failed(env) {
            let values = env.call_object_method(map, d.m_map_values, &[]);
            let list = if values.is_null() || jni_failed(env) {
                Obj::NULL
            } else {
                env.call_object_method(values, d.m_to_array, &[])
            };
            let n = if list.is_null() || jni_failed(env) { 0 } else { env.get_array_length(list).min(64) };
            for i in 0..n {
                let d = &self.ids;
                let one = env.get_object_array_element(list, i);
                if one.is_null() || jni_failed(env) {
                    continue;
                }
                let place = env.get_object_field(one, d.f_mined_at);
                let (who, stage) = (env.get_int_field(one, d.f_miner), env.get_int_field(one, d.f_mined_to));
                env.delete_local_ref(one);
                if place.is_null() || jni_failed(env) {
                    continue;
                }
                let at = [d.m_pos_x, d.m_pos_y, d.m_pos_z].map(|m| env.call_int_method(place, m, &[]));
                env.delete_local_ref(place);
                let (false, Ok(stage @ 0..=9)) = (jni_failed(env), u8::try_from(stage)) else { continue };
                // What is around it is looked at again whenever it is a little more broken.
                let known = before.get(&who).filter(|m| m.at == at && m.stage == stage);
                let enclosed = known.map_or_else(|| self.is_enclosed(env, world, at), |m| m.enclosed);
                self.mining.insert(who, Mining { at, stage, enclosed });
            }
        }
        jni_failed(env);
        env.pop_local_frame(Obj::NULL);
    }

    /// Whether whole blocks are on every side of a block; of a bed, of both its halves.
    fn is_enclosed(&self, env: &dyn Jni, world: Obj, at: [i32; 3]) -> bool {
        const SIDES: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, 1, 0], [0, -1, 0]];
        const BED: i32 = 26;
        let beside = |[x, y, z]: [i32; 3], [dx, dy, dz]: [i32; 3]| [x + dx, y + dy, z + dz];
        let is_bed = |[x, y, z]: [i32; 3]| self.probe_block(env, world, x, y, z) == BED;
        let mut parts = vec![at];
        if is_bed(at) {
            parts.extend(SIDES[..4].iter().map(|side| beside(at, *side)).find(|place| is_bed(*place)));
        }
        parts.iter().all(|part| {
            let mut around = SIDES.iter().map(|side| beside(*part, *side)).filter(|place| !parts.contains(place));
            around.all(|place| self.is_whole(env, world, place))
        })
    }

    /// Whether a block fills its whole place, so that nothing behind it can be reached.
    fn is_whole(&self, env: &dyn Jni, world: Obj, [x, y, z]: [i32; 3]) -> bool {
        let d = &self.ids;
        if d.m_opaque.is_null() {
            return false;
        }
        let pos = env.new_object(d.cls_block_pos, d.m_block_pos_ctor, &[Arg::I(x), Arg::I(y), Arg::I(z)]);
        let pos = if jni_failed(env) { Obj::NULL } else { pos };
        let state =
            if pos.is_null() { Obj::NULL } else { env.call_object_method(world, d.m_get_block_state, &[Arg::L(pos)]) };
        let state = if jni_failed(env) { Obj::NULL } else { state };
        let block = if state.is_null() { Obj::NULL } else { env.call_object_method(state, d.m_state_block, &[]) };
        let block = if jni_failed(env) { Obj::NULL } else { block };
        let whole = !block.is_null() && env.call_boolean_method(block, d.m_opaque, &[]) && !jni_failed(env);
        for local in [block, state, pos] {
            if !local.is_null() {
                env.delete_local_ref(local);
            }
        }
        whole
    }

    fn block_at(&mut self, env: &dyn Jni, world: Obj, x: f64, y: f64, z: f64) -> i32 {
        if !self.signals.blocks || world.is_null() {
            return -1;
        }
        let (bx, by, bz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
        let key = (i64::from(bx.wrapping_add(1 << 25)) << 34)
            ^ (i64::from(bz.wrapping_add(1 << 25)) << 8)
            ^ i64::from(by & 0xFF);
        if let Some(c) = self.block_cache.get(&key)
            && self.tick - c.at <= 20
        {
            return c.id;
        }
        if self.block_cache.len() > 8192 {
            self.block_cache.clear();
        }
        let id = self.probe_block(env, world, bx, by, bz);
        self.block_cache.insert(key, CachedBlock { id, at: self.tick });
        id
    }

    fn probe_block(&self, env: &dyn Jni, world: Obj, bx: i32, by: i32, bz: i32) -> i32 {
        let d = &self.ids;
        let pos = env.new_object(d.cls_block_pos, d.m_block_pos_ctor, &[Arg::I(bx), Arg::I(by), Arg::I(bz)]);
        if pos.is_null() || jni_failed(env) {
            return -1;
        }
        let mut id = -1;
        let state = env.call_object_method(world, d.m_get_block_state, &[Arg::L(pos)]);
        if !state.is_null() && !jni_failed(env) {
            let block = env.call_object_method(state, d.m_state_block, &[]);
            if !block.is_null() && !jni_failed(env) {
                id = env.call_static_int_method(d.cls_block, d.m_block_id, &[Arg::L(block)]);
                if jni_failed(env) {
                    id = -1;
                }
                env.delete_local_ref(block);
            }
            env.delete_local_ref(state);
        } else {
            jni_failed(env);
        }
        env.delete_local_ref(pos);
        id
    }

    fn refresh_identity(
        &mut self,
        env: &dyn Jni,
        mc: Obj,
        entity: Obj,
        id: &mut Identity,
        is_local: bool,
        observe: &Observe<'_>,
    ) {
        let d = &self.ids;
        let (m_profile, m_profile_id, m_profile_name, m_uuid_to_string) =
            (d.m_profile, d.m_profile_id, d.m_profile_name, d.m_uuid_to_string);
        if self.tick - id.refreshed_at >= 100
            && !m_profile.is_null()
            && !m_profile_id.is_null()
            && !m_profile_name.is_null()
        {
            id.refreshed_at = self.tick;
            let profile = env.call_object_method(entity, m_profile, &[]);
            if !profile.is_null() && !jni_failed(env) {
                let jn = env.call_object_method(profile, m_profile_name, &[]);
                if !jn.is_null() && !jni_failed(env) {
                    id.name = strip_minecraft_formatting(&jstring_to_utf8(env, jn));
                }
                if !jn.is_null() {
                    env.delete_local_ref(jn);
                }
                let uuid = env.call_object_method(profile, m_profile_id, &[]);
                if !uuid.is_null() && !jni_failed(env) && !m_uuid_to_string.is_null() {
                    let ju = env.call_object_method(uuid, m_uuid_to_string, &[]);
                    if !ju.is_null() && !jni_failed(env) {
                        id.uuid = jstring_to_utf8(env, ju);
                    }
                    if !ju.is_null() {
                        env.delete_local_ref(ju);
                    }
                }
                if !uuid.is_null() && id.uuid_ref.is_null() {
                    id.uuid_ref = env.new_global_ref(uuid);
                }
                if !uuid.is_null() {
                    env.delete_local_ref(uuid);
                }
                self.read_profile_extras(env, mc, entity, profile, id, is_local, observe);
                env.delete_local_ref(profile);
            }
        } else {
            self.read_profile_extras(env, mc, entity, Obj::NULL, id, is_local, observe);
        }
        if !is_local && self.tick - id.team_at >= 40 {
            id.team_at = self.tick;
            let mc_class = env.get_object_class(mc);
            let entity_class = env.get_object_class(entity);
            let team = entity_team_color_name(env, mc, mc_class, entity, entity_class);
            jni_failed(env);
            env.delete_local_ref(entity_class);
            env.delete_local_ref(mc_class);
            id.teammate = !team.is_empty()
                && team != "white"
                && !self.local_team.is_empty()
                && self.local_team != "white"
                && team == self.local_team;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn read_player(
        &mut self,
        env: &dyn Jni,
        mc: Obj,
        world: Obj,
        net_handler: Obj,
        e: Obj,
        is_local: bool,
        f: &mut PlayerFrame,
        observe: &Observe<'_>,
    ) {
        f.entity_id = env.get_int_field(e, self.ids.f_entity_id);
        f.is_local = is_local;
        let mut id = std::mem::take(self.identities.entry_or_insert_with(f.entity_id, Identity::default));
        self.refresh_identity(env, mc, e, &mut id, is_local, observe);
        f.uuid = id.uuid.clone();
        f.name = if id.name.is_empty() { format!("#{}", f.entity_id).into_bytes() } else { id.name.clone() };
        f.is_teammate = id.teammate;
        let d = &self.ids;
        if !is_local
            && self.signals.tab_list
            && !net_handler.is_null()
            && !id.uuid_ref.is_null()
            && self.tick - id.tab_at >= 10
        {
            id.tab_at = self.tick;
            let info = env.call_object_method(net_handler, d.m_get_player_info, &[Arg::L(id.uuid_ref)]);
            if !jni_failed(env) {
                id.listed = !info.is_null();
                if !info.is_null() && !d.m_response_time.is_null() {
                    let ms = env.call_int_method(info, d.m_response_time, &[]);
                    id.ping_ms = if !jni_failed(env) && ms > 0 && ms < 5000 { ms } else { -1 };
                }
            }
            if !info.is_null() {
                env.delete_local_ref(info);
            }
        }
        f.tab_known = !is_local && id.tab_at > -100000;
        f.tab_listed = is_local || id.listed;
        f.ping_ms = if id.listed { id.ping_ms } else { -1 };
        *self.identities.entry_or_insert_with(f.entity_id, Identity::default) = id;
        f.burning = call_bool(env, e, d.m_burning);
        let px = env.get_double_field(e, d.f_pos_x);
        let py = env.get_double_field(e, d.f_pos_y);
        let pz = env.get_double_field(e, d.f_pos_z);
        if !is_local && self.signals.server_positions {
            let sx = f64::from(env.get_int_field(e, d.f_server_x)) / 32.0;
            let sy = f64::from(env.get_int_field(e, d.f_server_y)) / 32.0;
            let sz = f64::from(env.get_int_field(e, d.f_server_z)) / 32.0;
            f.pos = [sx, sy, sz];
            f.server_position = true;
            if (f.pos[0] - px).abs() > 16.0 || (f.pos[2] - pz).abs() > 16.0 {
                f.pos = [px, py, pz];
                f.server_position = false;
            }
        } else {
            f.pos = [px, py, pz];
        }
        f.yaw = if !d.f_head_yaw.is_null() && !is_local {
            env.get_float_field(e, d.f_head_yaw)
        } else if !d.f_yaw.is_null() {
            env.get_float_field(e, d.f_yaw)
        } else {
            0.0
        };
        f.pitch = if d.f_pitch.is_null() { 0.0 } else { env.get_float_field(e, d.f_pitch) };
        if !is_local && !d.f_other_pitch.is_null() && !d.cls_other.is_null() && env.is_instance_of(e, d.cls_other) {
            f.pitch = env.get_double_field(e, d.f_other_pitch) as f32;
        }
        f.on_ground = !d.f_on_ground.is_null() && env.get_boolean_field(e, d.f_on_ground);
        f.dead = !d.f_is_dead.is_null() && env.get_boolean_field(e, d.f_is_dead);
        f.in_web = !d.f_in_web.is_null() && env.get_boolean_field(e, d.f_in_web);
        jni_failed(env);
        f.sprinting = call_bool(env, e, d.m_sprinting);
        f.sneaking = call_bool(env, e, d.m_sneaking);
        f.invisible = call_bool(env, e, d.m_invisible);
        f.riding = call_bool(env, e, d.m_riding);
        f.in_water = call_bool(env, e, d.m_in_water);
        f.in_lava = call_bool(env, e, d.m_in_lava);
        f.on_ladder = call_bool(env, e, d.m_on_ladder);
        f.using_item = call_bool(env, e, d.m_using);
        f.blocking = call_bool(env, e, d.m_blocking);
        if !d.f_hurt_time.is_null() {
            f.hurt_time = env.get_int_field(e, d.f_hurt_time);
        }
        if self.signals.swing {
            f.swing_in_progress = env.get_boolean_field(e, d.f_swinging);
            f.swing_progress = env.get_int_field(e, d.f_swing_progress);
        }
        if !d.m_health.is_null() {
            f.health = env.call_float_method(e, d.m_health, &[]);
            if jni_failed(env) {
                f.health = -1.0;
            }
        }
        if self.signals.held_item {
            let stack = env.call_object_method(e, d.m_held, &[]);
            if !stack.is_null() && !jni_failed(env) {
                let item = env.call_object_method(stack, d.m_stack_item, &[]);
                if !item.is_null() && !jni_failed(env) {
                    f.held_item = env.call_static_int_method(d.cls_item, d.m_item_id, &[Arg::L(item)]);
                    if jni_failed(env) {
                        f.held_item = -1;
                    }
                    env.delete_local_ref(item);
                }
                env.delete_local_ref(stack);
            } else {
                jni_failed(env);
            }
        }
        if self.signals.potions {
            f.potions_known = true;
            let coll = env.call_object_method(e, d.m_potions, &[]);
            if !coll.is_null() && !jni_failed(env) {
                let arr = env.call_object_method(coll, d.m_to_array, &[]);
                if !arr.is_null() && !jni_failed(env) {
                    let n = env.get_array_length(arr);
                    for i in 0..n {
                        let pe = env.get_object_array_element(arr, i);
                        if pe.is_null() {
                            continue;
                        }
                        let pid = env.call_int_method(pe, d.m_potion_id, &[]);
                        let amp = env.call_int_method(pe, d.m_potion_amp, &[]);
                        if !jni_failed(env) {
                            f.potions.count += 1;
                            match pid {
                                1 => f.potions.speed = amp,
                                2 => f.potions.slowness = amp,
                                8 => f.potions.jump_boost = amp,
                                _ => {}
                            }
                        }
                        env.delete_local_ref(pe);
                    }
                    env.delete_local_ref(arr);
                }
                env.delete_local_ref(coll);
            } else {
                f.potions_known = !jni_failed(env);
            }
        }
        if self.signals.potion_particles {
            let dw = env.call_object_method(e, d.m_data_watcher, &[]);
            if !dw.is_null() && !jni_failed(env) {
                let color = env.call_int_method(dw, d.m_watch_int, &[Arg::I(7)]);
                if !jni_failed(env) {
                    f.potion_particles = color != 0;
                }
                env.delete_local_ref(dw);
            }
        }
        if self.signals.move_attribute {
            let inst = env.call_object_method(e, d.m_get_attribute, &[Arg::L(d.move_speed_attr)]);
            if !inst.is_null() && !jni_failed(env) {
                let v = env.call_double_method(inst, d.m_attr_value, &[]);
                if !jni_failed(env) && v > 0.0 && v < 10.0 {
                    f.move_speed_attribute = v;
                }
                if !d.m_attr_modifier.is_null() && !d.sprint_uuid.is_null() {
                    let m = env.call_object_method(inst, d.m_attr_modifier, &[Arg::L(d.sprint_uuid)]);
                    if !jni_failed(env) {
                        f.sprint_modifier = !m.is_null();
                    }
                    if !m.is_null() {
                        env.delete_local_ref(m);
                    }
                } else {
                    f.sprint_modifier = f.sprinting;
                }
                env.delete_local_ref(inst);
            }
        }
        if self.signals.blocks {
            let [x, y, z] = f.pos;
            f.block_below = self.block_at(env, world, x, y - 0.2, z);
            f.block_above_head = self.block_at(env, world, x, y + 2.05, z);
            if !dmc::is_solidish(f.block_above_head) {
                let h = dmc::PLAYER_HALF_WIDTH - 0.001;
                for c in [[h, h], [h, -h], [-h, h], [-h, -h]] {
                    let corner = self.block_at(env, world, x + c[0], y + 2.05, z + c[1]);
                    if dmc::is_solidish(corner) {
                        f.block_above_head = corner;
                        break;
                    }
                }
            }
            if f.hurt_time > 0 {
                for i in 0..8 {
                    let yaw = f64::from(i) * 45.0 * std::f64::consts::PI / 180.0;
                    let reach = if i % 2 != 0 { 0.5 } else { 0.62 };
                    let (dx, dz) = (-yaw.sin() * reach, yaw.cos() * reach);
                    for hy in [0.5, 1.5] {
                        if dmc::is_solidish(self.block_at(env, world, x + dx, y + hy, z + dz)) {
                            f.wall_mask |= 1u8 << i;
                            break;
                        }
                    }
                }
                f.wall_near = f.wall_mask != 0;
            }
        }
    }

    /// `sample`: the frame of this tick, or false (no world, no player, or the same tick).
    /// `world_changed` reports a new world.
    pub fn sample(
        &mut self,
        env: &dyn Jni,
        mc: Obj,
        out: &mut WorldFrame,
        world_changed: &mut bool,
        observe: &Observe<'_>,
    ) -> bool {
        *world_changed = false;
        if mc.is_null() || !self.resolve(env, mc) {
            return false;
        }
        let world = env.get_object_field(mc, self.ids.f_world);
        let me = env.get_object_field(mc, self.ids.f_self);
        if jni_failed(env) || world.is_null() || me.is_null() {
            if !world.is_null() {
                env.delete_local_ref(world);
            }
            if !me.is_null() {
                env.delete_local_ref(me);
            }
            if !self.last_world.is_null() {
                *world_changed = true;
                self.reset(env);
            }
            return false;
        }
        if self.last_world.is_null() || !env.is_same_object(world, self.last_world) {
            if !self.last_world.is_null() {
                *world_changed = true;
            }
            self.reset(env);
            self.last_world = env.new_weak_global_ref(world);
        }
        if self.last_self.is_null() || !env.is_same_object(me, self.last_self) {
            if !self.last_self.is_null() {
                env.delete_weak_global_ref(self.last_self);
            }
            self.last_self = env.new_weak_global_ref(me);
            self.last_ticks_existed = -1; // respawn: the tick counter restarts
        }
        let te = env.get_int_field(me, self.ids.f_ticks_existed);
        if te == self.last_ticks_existed {
            env.delete_local_ref(world);
            env.delete_local_ref(me);
            return false;
        }
        let mut delta = if self.last_ticks_existed < 0 { 1 } else { te.wrapping_sub(self.last_ticks_existed) };
        if delta <= 0 || delta > 100 {
            delta = 1;
        }
        self.last_ticks_existed = te;
        self.tick += i64::from(delta);
        out.tick = self.tick;
        out.skipped_ticks = delta - 1;
        out.players.clear();
        if self.tick - self.local_team_at >= 40 {
            self.local_team_at = self.tick;
            let mc_class = env.get_object_class(mc);
            let self_class = env.get_object_class(me);
            self.local_team = entity_team_color_name(env, mc, mc_class, me, self_class);
            jni_failed(env);
            env.delete_local_ref(self_class);
            env.delete_local_ref(mc_class);
        }
        let mut net_handler =
            if self.signals.tab_list { env.call_object_method(mc, self.ids.m_net_handler, &[]) } else { Obj::NULL };
        if jni_failed(env) {
            net_handler = Obj::NULL;
        }
        let list = env.get_object_field(world, self.ids.f_player_entities);
        if !list.is_null() && !jni_failed(env) {
            let n = env.call_int_method(list, self.ids.m_list_size, &[]);
            if !jni_failed(env) {
                for i in 0..n.min(256) {
                    if env.push_local_frame(64) != 0 {
                        jni_failed(env);
                        break;
                    }
                    let e = env.call_object_method(list, self.ids.m_list_get, &[Arg::I(i)]);
                    if !e.is_null() && !jni_failed(env) {
                        let mut f = PlayerFrame::default();
                        let local = env.is_same_object(e, me);
                        self.read_player(env, mc, world, net_handler, e, local, &mut f, observe);
                        jni_failed(env);
                        if !f.is_local && self.seen_ids.insert(f.entity_id, true).is_none() {
                            self.spawns.push(f.entity_id);
                        }
                        out.players.push(f);
                    }
                    env.pop_local_frame(Obj::NULL);
                }
            }
            env.delete_local_ref(list);
        }
        if !net_handler.is_null() {
            env.delete_local_ref(net_handler);
        }
        self.bodies.clear();
        if crate::replay::newer_checks() {
            self.who_mines(env, mc, world);
            for f in &out.players {
                if let Some(&mining) = self.mining.get(&f.entity_id) {
                    self.bodies.push((f.entity_id, Body { mining: Some(mining), ..body::of_1_8_9(f) }));
                }
            }
        }
        if self.tick % 200 == 0 {
            let present: Vec<i32> = out.players.iter().map(|p| p.entity_id).collect();
            let gone: Vec<i32> = self.identities.keys().into_iter().filter(|k| !present.contains(k)).collect();
            for k in gone {
                if let Some(mut id) = self.identities.remove(&k) {
                    Self::release_identity(env, &mut id);
                }
            }
        }
        env.delete_local_ref(world);
        env.delete_local_ref(me);
        true
    }
}
