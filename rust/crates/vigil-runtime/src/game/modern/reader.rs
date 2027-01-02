//! One `WorldFrame` per game tick from Minecraft 1.21.11 and later: what `game/sampler.rs` is for 1.8.9.
//!
//! Of the other players it takes what the *server* said, not what the game shows: the position of the last packet and the turn it is still
//! smoothing towards. Of the player itself it takes what the game has.

use super::ids::{Find, bindings, float, int, keep, object, text, yes};
use super::{picture, things};
use crate::game::minecraft_util::strip_minecraft_formatting;
use crate::game::sampler::{BindingReport, Observe, SignalStatus};
use crate::log;
use std::collections::{BTreeMap, HashMap};
use vigil_detection::body::{self, Below, Body, Crystal, HurtBy, Mining, Totems, USE_SPEED};
use vigil_detection::types::mc as rules;
use vigil_formats::trace::{PlayerFrame, WorldFrame};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Obj, jni_failed};

bindings! {
    c"net/minecraft/client/Minecraft" {
        field level = c"level" c"Lnet/minecraft/client/multiplayer/ClientLevel;";
        field player = c"player" c"Lnet/minecraft/client/player/LocalPlayer;";
        method connection = c"getConnection" c"()Lnet/minecraft/client/multiplayer/ClientPacketListener;";
        method texture_manager = c"getTextureManager" c"()Lnet/minecraft/client/renderer/texture/TextureManager;";
        field particle_engine = c"particleEngine" c"Lnet/minecraft/client/particle/ParticleEngine;";
        field level_renderer = c"levelRenderer" c"Lnet/minecraft/client/renderer/LevelRenderer;";
    }
    c"net/minecraft/client/multiplayer/ClientLevel" {
        method players = c"players" c"()Ljava/util/List;";
        method everything = c"entitiesForRendering" c"()Ljava/lang/Iterable;";
        field mined_in_level = c"destroyingBlocks" c"Lit/unimi/dsi/fastutil/ints/Int2ObjectMap;" [since V26_2];
    }
    c"net/minecraft/client/renderer/LevelRenderer" {
        field mined = c"destroyingBlocks" c"Lit/unimi/dsi/fastutil/ints/Int2ObjectMap;" [before V26_2];
    }
    c"net/minecraft/client/particle/ParticleEngine" {
        field emitters = c"trackingEmitters" c"Ljava/util/Queue;";
    }
    c"net/minecraft/client/particle/TrackingEmitter" {
        field emits_around = c"entity" c"Lnet/minecraft/world/entity/Entity;";
        field emits = c"particleType" c"Lnet/minecraft/core/particles/ParticleOptions;";
    }
    c"net/minecraft/core/particles/ParticleTypes" {
        value critical = c"CRIT" c"Lnet/minecraft/core/particles/SimpleParticleType;";
    }
    c"net/minecraft/server/level/BlockDestructionProgress" {
        method miner = c"getId" c"()I";
        method mined_at = c"getPos" c"()Lnet/minecraft/core/BlockPos;";
        method mined_to = c"getProgress" c"()I";
    }
    c"net/minecraft/core/Vec3i" {
        method block_x = c"getX" c"()I";
        method block_y = c"getY" c"()I";
        method block_z = c"getZ" c"()I";
    }
    c"net/minecraft/world/level/Level" {
        method block_state = c"getBlockState" c"(Lnet/minecraft/core/BlockPos;)Lnet/minecraft/world/level/block/state/BlockState;";
    }
    c"net/minecraft/world/entity/Entity" {
        method entity_id = c"getId" c"()I";
        field tick_count = c"tickCount" c"I";
        field position = c"position" c"Lnet/minecraft/world/phys/Vec3;";
        method position_codec = c"getPositionCodec" c"()Lnet/minecraft/network/protocol/game/VecDeltaCodec;";
        method interpolation = c"getInterpolation" c"()Lnet/minecraft/world/entity/InterpolationHandler;";
        method y_rot = c"getYRot" c"()F";
        method x_rot = c"getXRot" c"()F";
        method on_ground = c"onGround" c"()Z";
        method removed = c"isRemoved" c"()Z";
        method sprinting = c"isSprinting" c"()Z";
        method sneaking = c"isShiftKeyDown" c"()Z";
        method invisible = c"isInvisible" c"()Z";
        method riding = c"isPassenger" c"()Z";
        method in_water = c"isInWater" c"()Z";
        method in_lava = c"isInLava" c"()Z";
        method burning = c"isOnFire" c"()Z";
        method entity_data = c"getEntityData" c"()Lnet/minecraft/network/syncher/SynchedEntityData;";
        method team = c"getTeam" c"()Lnet/minecraft/world/scores/PlayerTeam;";
        method eye_height = c"getEyeHeight" c"()F";
        method width = c"getBbWidth" c"()F";
        method height = c"getBbHeight" c"()F";
    }
    c"net/minecraft/world/entity/boss/enderdragon/EndCrystal" {
        class crystal;
    }
    c"net/minecraft/network/protocol/game/VecDeltaCodec" {
        method codec_base = c"getBase" c"()Lnet/minecraft/world/phys/Vec3;";
    }
    c"net/minecraft/world/entity/InterpolationHandler" {
        method target_x_rot = c"xRot" c"()F" [before V26_3];
        method target = c"target" c"()Lnet/minecraft/core/PositionAndRotation;" [since V26_3];
    }
    c"net/minecraft/core/PositionAndRotation" {
        method place_x_rot = c"xRot" c"()F" [since V26_3];
    }
    c"net/minecraft/world/phys/Vec3" {
        field x = c"x" c"D";
        field y = c"y" c"D";
        field z = c"z" c"D";
    }
    c"net/minecraft/world/entity/LivingEntity" {
        field hurt_time = c"hurtTime" c"I";
        method last_damage = c"getLastDamageSource" c"()Lnet/minecraft/world/damagesource/DamageSource;";
        field swinging = c"swinging" c"Z" [before V26_3];
        field swing_time = c"swingTime" c"I" [before V26_3];
        method is_swinging = c"isSwinging" c"()Z" [since V26_3];
        field swing_state = c"swingState" c"Lnet/minecraft/world/entity/LivingEntity$SwingState;" [since V26_3];
        field head_yaw = c"yHeadRot" c"F";
        field target_head_yaw = c"lerpYHeadRot" c"D";
        field head_steps = c"lerpHeadSteps" c"I";
        method health = c"getHealth" c"()F";
        method climbing = c"onClimbable" c"()Z";
        method using_item = c"isUsingItem" c"()Z";
        method blocking = c"isBlocking" c"()Z";
        method held_stack = c"getMainHandItem" c"()Lnet/minecraft/world/item/ItemStack;";
        method off_hand_stack = c"getOffhandItem" c"()Lnet/minecraft/world/item/ItemStack;";
        method effects = c"getActiveEffects" c"()Ljava/util/Collection;";
        method attribute = c"getAttribute" c"(Lnet/minecraft/core/Holder;)Lnet/minecraft/world/entity/ai/attributes/AttributeInstance;";
        value effect_particles = c"DATA_EFFECT_PARTICLES" c"Lnet/minecraft/network/syncher/EntityDataAccessor;";
        method gliding = c"isFallFlying" c"()Z";
        method spinning = c"isAutoSpinAttack" c"()Z";
        method used_stack = c"getUseItem" c"()Lnet/minecraft/world/item/ItemStack;";
        method attack_range = c"entityAttackRange" c"()Lnet/minecraft/world/item/component/AttackRange;" [before V26_1_2];
        method attack_range_with = c"getAttackRangeWith" c"(Lnet/minecraft/world/item/ItemStack;)Lnet/minecraft/world/item/component/AttackRange;" [since V26_1_2];
        method active_stack = c"getActiveItem" c"()Lnet/minecraft/world/item/ItemStack;" [since V26_1_2];
    }
    c"net/minecraft/world/damagesource/DamageSource" {
        method damage_by = c"getEntity" c"()Lnet/minecraft/world/entity/Entity;";
        method damage_with = c"getDirectEntity" c"()Lnet/minecraft/world/entity/Entity;";
        method damage_kind = c"getMsgId" c"()Ljava/lang/String;";
    }
    c"net/minecraft/world/entity/LivingEntity$SwingState" {
        field swing_ticks = c"ticks" c"I" [since V26_3];
    }
    c"net/minecraft/world/entity/player/Player" {
        method profile = c"getGameProfile" c"()Lcom/mojang/authlib/GameProfile;";
        method abilities = c"getAbilities" c"()Lnet/minecraft/world/entity/player/Abilities;";
    }
    c"net/minecraft/world/entity/player/Abilities" {
        field may_fly = c"mayfly" c"Z";
    }
    c"net/minecraft/client/player/LocalPlayer" {
        field told_yaw = c"yRotLast" c"F";
        field told_pitch = c"xRotLast" c"F";
    }
    c"net/minecraft/network/syncher/SynchedEntityData" {
        method data_value = c"get" c"(Lnet/minecraft/network/syncher/EntityDataAccessor;)Ljava/lang/Object;";
    }
    c"net/minecraft/world/entity/ai/attributes/Attributes" {
        value movement_speed = c"MOVEMENT_SPEED" c"Lnet/minecraft/core/Holder;";
        value attack_speed = c"ATTACK_SPEED" c"Lnet/minecraft/core/Holder;";
    }
    c"net/minecraft/world/entity/ai/attributes/AttributeInstance" {
        method attribute_value = c"getValue" c"()D";
        method has_modifier = c"hasModifier" c"(Lnet/minecraft/resources/Identifier;)Z";
    }
    c"net/minecraft/world/effect/MobEffects" {
        value speed = c"SPEED" c"Lnet/minecraft/core/Holder;";
        value slowness = c"SLOWNESS" c"Lnet/minecraft/core/Holder;";
        value jump_boost = c"JUMP_BOOST" c"Lnet/minecraft/core/Holder;";
    }
    c"net/minecraft/world/effect/MobEffectInstance" {
        method effect = c"getEffect" c"()Lnet/minecraft/core/Holder;";
        method amplifier = c"getAmplifier" c"()I";
    }
    c"net/minecraft/world/item/ItemStack" {
        method stack_item = c"getItem" c"()Lnet/minecraft/world/item/Item;";
    }
    c"net/minecraft/world/item/component/AttackRange" {
        method longest = c"effectiveMaxRange" c"(Lnet/minecraft/world/entity/Entity;)F";
        method shortest = c"effectiveMinRange" c"(Lnet/minecraft/world/entity/Entity;)F";
        method hit_margin = c"hitboxMargin" c"()F";
    }
    c"net/minecraft/core/component/DataComponents" {
        value use_effects = c"USE_EFFECTS" c"Lnet/minecraft/core/component/DataComponentType;";
    }
    c"net/minecraft/core/component/DataComponentGetter" {
        method component = c"get" c"(Lnet/minecraft/core/component/DataComponentType;)Ljava/lang/Object;";
    }
    c"net/minecraft/world/item/component/UseEffects" {
        method use_speed = c"speedMultiplier" c"()F";
    }
    c"net/minecraft/world/item/BlockItem" {
        class block_item;
    }
    c"net/minecraft/world/level/block/state/BlockBehaviour$BlockStateBase" {
        method state_block = c"getBlock" c"()Lnet/minecraft/world/level/block/Block;";
        method blocks_motion = c"blocksMotion" c"()Z";
        method is_whole = c"isCollisionShapeFullBlock" c"(Lnet/minecraft/world/level/BlockGetter;Lnet/minecraft/core/BlockPos;)Z";
    }
    c"net/minecraft/core/registries/BuiltInRegistries" {
        value items = c"ITEM" c"Lnet/minecraft/core/DefaultedRegistry;";
        value blocks = c"BLOCK" c"Lnet/minecraft/core/DefaultedRegistry;";
    }
    c"net/minecraft/core/Registry" {
        method registry_number = c"getId" c"(Ljava/lang/Object;)I";
        method registry_key = c"getKey" c"(Ljava/lang/Object;)Lnet/minecraft/resources/Identifier;";
    }
    c"net/minecraft/resources/Identifier" {
        class identifier;
        method identifier_text = c"toString" c"()Ljava/lang/String;";
    }
    c"net/minecraft/core/BlockPos" {
        class block_pos;
        method new_block_pos = c"<init>" c"(III)V";
    }
    c"net/minecraft/client/multiplayer/ClientPacketListener" {
        method player_info = c"getPlayerInfo" c"(Ljava/util/UUID;)Lnet/minecraft/client/multiplayer/PlayerInfo;";
    }
    c"net/minecraft/client/multiplayer/PlayerInfo" {
        method latency = c"getLatency" c"()I";
        method mode = c"getGameMode" c"()Lnet/minecraft/world/level/GameType;";
        method skin = c"getSkin" c"()Lnet/minecraft/world/entity/player/PlayerSkin;";
    }
    c"net/minecraft/world/level/GameType" {
        method on_foot = c"isSurvival" c"()Z";
    }
    c"net/minecraft/world/entity/player/PlayerSkin" {
        method skin_body = c"body" c"()Lnet/minecraft/core/ClientAsset$Texture;";
    }
    c"net/minecraft/core/ClientAsset$Texture" {
        method texture_path = c"texturePath" c"()Lnet/minecraft/resources/Identifier;";
    }
    c"net/minecraft/client/renderer/texture/TextureManager" {
        method texture = c"getTexture" c"(Lnet/minecraft/resources/Identifier;)Lnet/minecraft/client/renderer/texture/AbstractTexture;" [before V26_4];
        method texture_handle = c"getTexture" c"(Lnet/minecraft/resources/Identifier;)Lnet/minecraft/client/renderer/texture/TextureHandle;" [since V26_4];
    }
    c"net/minecraft/client/renderer/texture/AbstractTexture" {
        method gpu_texture = c"getTexture" c"()Lcom/mojang/blaze3d/textures/GpuTexture;" [before V26_4];
        method skin_view = c"getTextureView" c"()Lcom/mojang/blaze3d/textures/GpuTextureView;" [before V26_4];
    }
    c"net/minecraft/client/renderer/texture/TextureHandle" {
        method texture_view = c"textureView" c"()Lcom/mojang/blaze3d/textures/GpuTextureView;" [since V26_4];
    }
    c"com/mojang/blaze3d/textures/GpuTextureView" {
        method viewed_texture = c"texture" c"()Lcom/mojang/blaze3d/textures/GpuTexture;" [since V26_4];
    }
    c"com/mojang/blaze3d/opengl/GlTexture" {
        class gl_texture;
        method gl_id = c"glId" c"()I";
    }
    c"net/minecraft/world/scores/PlayerTeam" {
        method team_color = c"getColor" c"()Lnet/minecraft/ChatFormatting;" [before V26_2];
        method color_if_any = c"getColor" c"()Ljava/util/Optional;" [since V26_2];
    }
    c"net/minecraft/ChatFormatting" {
        method color_name = c"getName" c"()Ljava/lang/String;" [before V26_2];
    }
    c"net/minecraft/world/scores/TeamColor" {
        method color_word = c"getSerializedName" c"()Ljava/lang/String;" [since V26_2];
    }
    c"java/util/Optional" {
        method or_else = c"orElse" c"(Ljava/lang/Object;)Ljava/lang/Object;" [since V26_2];
    }
    c"com/mojang/authlib/GameProfile" {
        method profile_id = c"id" c"()Ljava/util/UUID;";
        method profile_name = c"name" c"()Ljava/lang/String;";
        method profile_properties = c"properties" c"()Lcom/mojang/authlib/properties/PropertyMap;";
    }
    c"com/mojang/authlib/properties/PropertyMap" {
        method property = c"get" c"(Ljava/lang/Object;)Ljava/util/Collection;";
    }
    c"com/mojang/authlib/properties/Property" {
        method property_value = c"value" c"()Ljava/lang/String;";
    }
    c"java/util/UUID" {
        method uuid_text = c"toString" c"()Ljava/lang/String;";
    }
    c"java/util/Collection" {
        method to_array = c"toArray" c"()[Ljava/lang/Object;";
        method size = c"size" c"()I";
    }
    c"java/lang/Iterable" {
        method iterator = c"iterator" c"()Ljava/util/Iterator;";
    }
    c"java/util/Iterator" {
        method has_next = c"hasNext" c"()Z";
        method next = c"next" c"()Ljava/lang/Object;";
    }
    c"java/util/Map" {
        method nothing_in = c"isEmpty" c"()Z";
        method values_of = c"values" c"()Ljava/util/Collection;";
    }
    c"java/util/List" {
        method list_get = c"get" c"(I)Ljava/lang/Object;";
    }
}

/// Who a player is: read now and then, not every tick.
#[derive(Debug)]
struct Identity {
    uuid: Vec<u8>,
    name: Vec<u8>,
    /// A global reference to its `java.util.UUID`.
    id: Obj,
    teammate: bool,
    textures_read: bool,
    skin_texture: u32,
    listed: bool,
    may_fly: bool,
    ping_ms: i32,
    /// The ticks of the last looks.
    profile_at: i64,
    team_at: i64,
    skin_at: i64,
    list_at: i64,
}

const LONG_AGO: i64 = -100_000;
/// For so long after somebody held an end crystal others are looked for (ticks).
const CRYSTAL_FIGHT: i64 = 200;
/// The things of a world that are looked through for them, at the most.
const MOST_THINGS: usize = 2000;
/// The crystal goes away in the tick in which it hurts somebody, or the one before (ticks).
const STILL_NEW: i64 = 2;
/// So long the game shows a hit as a new one (ticks).
const SHOWN: i64 = 5;
/// Who looks down at least so far with a block in the hand may be building a bridge (degrees); so far around their feet the blocks are watched
/// for that, and so long after it was put there one is new (blocks, ticks).
const LOOKS_DOWN: f32 = 40.0;
const AHEAD: i32 = 3;
const JUST_PLACED: i64 = 20;
/// The explosion of a crystal hurts nobody farther away (blocks).
const AS_FAR: f64 = 12.5;

impl Default for Identity {
    fn default() -> Self {
        Identity {
            uuid: Vec::new(),
            name: Vec::new(),
            id: Obj::NULL,
            teammate: false,
            textures_read: false,
            skin_texture: 0,
            listed: false,
            may_fly: false,
            ping_ms: -1,
            profile_at: LONG_AGO,
            team_at: LONG_AGO,
            skin_at: LONG_AGO,
            list_at: LONG_AGO,
        }
    }
}

/// The reader (module docs).
#[derive(Debug)]
pub struct Reader {
    find: Find,
    ids: Ids,
    report: BindingReport,
    signals: SignalStatus,
    resolved: bool,
    /// Samples left before the next try, after one in which too much was missing.
    wait: u32,
    /// "textures" and `minecraft:sprinting`, global references.
    textures: Obj,
    sprinting: Obj,
    tick: i64,
    last_tick_count: i32,
    last_level: Obj,
    last_player: Obj,
    local_team: Vec<u8>,
    local_team_at: i64,
    /// In order: they are given back one by one, and a recording must see the same order again.
    identities: BTreeMap<i32, Identity>,
    faces: HashMap<Vec<u8>, u32>,
    seen: std::collections::HashSet<i32>,
    spawns: Vec<i32>,
    bodies: Vec<(i32, Body)>,
    /// The blocks that are being broken, by who does it.
    mining: BTreeMap<i32, Mining>,
    /// Around whom the marks of a critical hit fly.
    critical: Vec<i32>,
    /// Somebody held an end crystal at this tick. Long after that nobody looks for any.
    crystals_at: i64,
    /// The end crystals that are there, by the entity's number: where, and since which tick.
    crystals: BTreeMap<i32, ([i32; 3], i64)>,
    /// Those that went away just now: what they were, and at which tick.
    gone: Vec<(Crystal, i64)>,
    /// Who hurt whom with an explosion in this tick: the one who caused it, and where the other one is.
    blasts: Vec<(i32, [f64; 3])>,
    /// Whom an explosion hurt, and at which tick: the game goes on showing that for a moment.
    blown: Vec<(i32, i64)>,
    attack_speed: Option<f64>,
    /// By the block's place: what is there, and since which tick that is known.
    around: HashMap<(i32, i32, i32), (i32, i64)>,
    /// Where nothing was beside the feet of somebody who places blocks, and at which tick that was seen last.
    empty: HashMap<[i32; 3], i64>,
    /// By the registry's number: the number the checks know.
    items: HashMap<i32, i32>,
    blocks: HashMap<i32, i32>,
}

impl Reader {
    pub fn new(find: Find) -> Reader {
        Reader {
            find,
            ids: Ids::default(),
            report: BindingReport::default(),
            signals: SignalStatus::default(),
            resolved: false,
            wait: 0,
            textures: Obj::NULL,
            sprinting: Obj::NULL,
            tick: 0,
            last_tick_count: -1,
            last_level: Obj::NULL,
            last_player: Obj::NULL,
            local_team: Vec::new(),
            local_team_at: LONG_AGO,
            identities: BTreeMap::new(),
            faces: HashMap::new(),
            seen: std::collections::HashSet::new(),
            spawns: Vec::new(),
            bodies: Vec::new(),
            mining: BTreeMap::new(),
            critical: Vec::new(),
            crystals_at: LONG_AGO,
            crystals: BTreeMap::new(),
            gone: Vec::new(),
            blasts: Vec::new(),
            blown: Vec::new(),
            attack_speed: None,
            around: HashMap::new(),
            empty: HashMap::new(),
            items: HashMap::new(),
            blocks: HashMap::new(),
        }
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
    /// The texture of the player's skin, if read: OpenGL's number, or `picture`'s.
    pub fn face_texture(&self, player_key: &[u8]) -> Option<u32> {
        self.faces.get(player_key).copied()
    }
    /// The entity ids first seen since the last call.
    pub fn take_spawns(&mut self) -> Vec<i32> {
        std::mem::take(&mut self.spawns)
    }

    /// The bodies of the players of the last frame.
    pub fn take_bodies(&mut self) -> Vec<(i32, Body)> {
        std::mem::take(&mut self.bodies)
    }

    /// Of this player, with what they hold, as of the last frame; nothing if the game did not say.
    pub fn attack_speed(&self) -> Option<f64> {
        self.attack_speed
    }

    fn resolve(&mut self, env: &dyn Jni) -> bool {
        if self.resolved {
            return true;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return false;
        }
        self.report = BindingReport::default();
        self.ids = Ids::find(env, self.find, &mut self.report);
        self.textures = keep(env, env.new_string_utf(b"textures"));
        self.sprinting = self.sprinting_modifier(env);

        let d = &self.ids;
        let all = |ids: &[bool]| !ids.contains(&true);
        let vec3 = all(&[d.x.is_null(), d.y.is_null(), d.z.is_null()]);
        let registry = all(&[d.registry_number.is_null(), d.registry_key.is_null(), d.identifier_text.is_null()]);
        let list = all(&[d.connection.is_null(), d.player_info.is_null(), d.profile_id.is_null()]);
        self.signals = SignalStatus {
            server_positions: vec3 && all(&[d.position_codec.is_null(), d.codec_base.is_null()]),
            head_rotation: all(&[d.head_yaw.is_null(), d.target_head_yaw.is_null(), d.head_steps.is_null()]),
            move_attribute: all(&[d.movement_speed.is_null(), d.attribute.is_null(), d.attribute_value.is_null()]),
            potions: all(&[d.effects.is_null(), d.effect.is_null(), d.amplifier.is_null(), d.to_array.is_null()]),
            potion_particles: all(&[
                d.entity_data.is_null(),
                d.data_value.is_null(),
                d.effect_particles.is_null(),
                d.size.is_null(),
            ]),
            blocks: registry
                && all(&[
                    d.blocks.is_null(),
                    d.block_pos.is_null(),
                    d.new_block_pos.is_null(),
                    d.block_state.is_null(),
                    d.state_block.is_null(),
                    d.blocks_motion.is_null(),
                ]),
            held_item: registry
                && all(&[d.items.is_null(), d.held_stack.is_null(), d.stack_item.is_null(), d.block_item.is_null()]),
            swing: all(&[d.swinging.is_null(), d.swing_time.is_null()])
                || all(&[d.is_swinging.is_null(), d.swing_state.is_null(), d.swing_ticks.is_null()]),
            hurt: !d.hurt_time.is_null(),
            profiles: all(&[
                d.profile_properties.is_null(),
                d.property.is_null(),
                d.property_value.is_null(),
                d.to_array.is_null(),
                self.textures.is_null(),
            ]),
            skins: list
                && all(&[
                    d.skin.is_null(),
                    d.skin_body.is_null(),
                    d.texture_path.is_null(),
                    d.texture_manager.is_null(),
                    d.texture.is_null() && d.texture_handle.is_null(),
                    d.gpu_texture.is_null() && (d.texture_view.is_null() || d.viewed_texture.is_null()),
                    d.gl_texture.is_null(),
                    d.gl_id.is_null(),
                ]),
            tab_list: list,
            latency: list && !d.latency.is_null(),
            burning: !d.burning.is_null(),
        };
        self.resolved = vec3
            && all(&[
                d.level.is_null(),
                d.player.is_null(),
                d.players.is_null(),
                d.size.is_null(),
                d.list_get.is_null(),
                d.entity_id.is_null(),
                d.tick_count.is_null(),
                d.position.is_null(),
            ]);
        let r = &self.report;
        let missing = if r.notes.is_empty() { String::new() } else { format!("; {}", r.notes.join(", ")) };
        let found = format!("reader: resolved={}, {} of {}{missing}", self.resolved, r.total - r.missing, r.total);
        log::write(b"runtime", found.as_bytes());
        if !self.resolved {
            self.release(env);
            self.wait = 100;
        }
        self.resolved
    }

    /// `minecraft:sprinting`, the name of what sprinting adds to the speed.
    fn sprinting_modifier(&self, env: &dyn Jni) -> Obj {
        let class = self.ids.identifier;
        if class.is_null() {
            return Obj::NULL;
        }
        let parse =
            env.get_static_method_id(class, c"parse", c"(Ljava/lang/String;)Lnet/minecraft/resources/Identifier;");
        if jni_failed(env) || parse.is_null() {
            return Obj::NULL;
        }
        let name = env.new_string_utf(b"minecraft:sprinting");
        let value = env.call_static_object_method(class, parse, &[Arg::L(name)]);
        let kept = keep(env, value);
        env.delete_local_ref(name);
        kept
    }

    /// Everything that was looked up is given back.
    pub fn release(&mut self, env: &dyn Jni) {
        self.reset(env);
        for kept in self.ids.kept().into_iter().chain([self.textures, self.sprinting]).filter(|o| !o.is_null()) {
            env.delete_global_ref(kept);
        }
        self.ids = Ids::default();
        (self.textures, self.sprinting, self.resolved) = (Obj::NULL, Obj::NULL, false);
    }

    /// A new world, or none: what belongs to one is forgotten.
    pub fn reset(&mut self, env: &dyn Jni) {
        for weak in [&mut self.last_level, &mut self.last_player] {
            if !weak.is_null() {
                env.delete_weak_global_ref(std::mem::take(weak));
            }
        }
        self.last_tick_count = -1;
        for who in std::mem::take(&mut self.identities).into_values().filter(|who| !who.id.is_null()) {
            env.delete_global_ref(who.id);
        }
        self.faces.clear(); // the numbers of textures may be used again
        self.seen.clear();
        self.spawns.clear();
        self.around.clear();
        self.empty.clear();
        self.crystals.clear();
        self.gone.clear();
        self.blown.clear();
    }

    fn vec3(&self, env: &dyn Jni, v: Obj) -> Option<[f64; 3]> {
        if v.is_null() {
            return None;
        }
        let d = &self.ids;
        let place = [d.x, d.y, d.z].map(|f| env.get_double_field(v, f));
        env.delete_local_ref(v);
        Some(place)
    }

    /// The name something is registered under, "minecraft:stone".
    fn registered(&self, env: &dyn Jni, registry: Obj, thing: Obj) -> String {
        let key = object(env, registry, self.ids.registry_key, &[Arg::L(thing)]);
        let name = object(env, key, self.ids.identifier_text, &[]);
        let name = String::from_utf8_lossy(&text(env, name)).into_owned();
        env.delete_local_ref(key);
        name
    }

    /// What is in the hand: by `held_stack`, or by `used_stack` in the one that uses it.
    fn item_of(&mut self, env: &dyn Jni, entity: Obj, stack: Mid) -> i32 {
        let d = &self.ids;
        let stack = object(env, entity, stack, &[]);
        let item = object(env, stack, d.stack_item, &[]);
        if item.is_null() {
            return things::NOTHING;
        }
        let Some(number) = int(env, d.items, d.registry_number, &[Arg::L(item)]) else { return things::NOTHING };
        if let Some(&known) = self.items.get(&number) {
            return known;
        }
        let known = things::item(&self.registered(env, d.items, item), env.is_instance_of(item, d.block_item));
        self.items.insert(number, known);
        known
    }

    /// The block at a place; -1: not known.
    fn block_at(&mut self, env: &dyn Jni, level: Obj, place: [f64; 3]) -> i32 {
        let [x, y, z] = place.map(|v| v.floor() as i32);
        if let Some(&(id, at)) = self.around.get(&(x, y, z))
            && self.tick - at <= 20
        {
            return id;
        }
        if self.around.len() > 8192 {
            self.around.clear();
        }
        let d = &self.ids;
        let pos = env.new_object(d.block_pos, d.new_block_pos, &[Arg::I(x), Arg::I(y), Arg::I(z)]);
        let pos = if jni_failed(env) { Obj::NULL } else { pos };
        let state = if pos.is_null() { Obj::NULL } else { object(env, level, d.block_state, &[Arg::L(pos)]) };
        let block = object(env, state, d.state_block, &[]);
        let mut id = -1;
        if !block.is_null()
            && let Some(number) = int(env, d.blocks, d.registry_number, &[Arg::L(block)])
        {
            id = self.blocks.get(&number).copied().unwrap_or_else(|| {
                things::block(&self.registered(env, d.blocks, block), yes(env, state, d.blocks_motion))
            });
            self.blocks.insert(number, id);
        }
        for local in [block, state, pos] {
            env.delete_local_ref(local);
        }
        self.around.insert((x, y, z), (id, self.tick));
        id
    }

    /// The color of the entity's team; empty without a team, and for a team that has none.
    fn team(&self, env: &dyn Jni, entity: Obj) -> Vec<u8> {
        let team = object(env, entity, self.ids.team, &[]);
        let d = &self.ids;
        let (color, name) = if d.color_if_any.is_null() {
            (object(env, team, d.team_color, &[]), d.color_name)
        } else {
            let maybe = object(env, team, d.color_if_any, &[]);
            let color = object(env, maybe, d.or_else, &[Arg::L(Obj::NULL)]);
            env.delete_local_ref(maybe);
            (color, d.color_word)
        };
        let name = text(env, object(env, color, name, &[]));
        env.delete_local_ref(color);
        env.delete_local_ref(team);
        if name == b"reset" { Vec::new() } else { name }
    }

    fn identify(
        &mut self,
        env: &dyn Jni,
        (mc, connection, entity): (Obj, Obj, Obj),
        who: &mut Identity,
        is_local: bool,
        observe: &Observe<'_>,
    ) {
        let d = &self.ids;
        if self.tick - who.profile_at >= 100 {
            who.profile_at = self.tick;
            let profile = object(env, entity, d.profile, &[]);
            let name = object(env, profile, d.profile_name, &[]);
            if !name.is_null() {
                who.name = strip_minecraft_formatting(&text(env, name));
            }
            let id = object(env, profile, d.profile_id, &[]);
            let uuid = text(env, object(env, id, d.uuid_text, &[]));
            if !uuid.is_empty() {
                who.uuid = uuid;
            }
            if who.id.is_null() && !id.is_null() {
                who.id = env.new_global_ref(id);
            }
            if !who.textures_read && self.signals.profiles && !profile.is_null() && !is_local {
                who.textures_read = true;
                let properties = object(env, profile, d.profile_properties, &[]);
                let found = object(env, properties, d.property, &[Arg::L(self.textures)]);
                let found = object(env, found, d.to_array, &[]);
                let first = if !found.is_null() && env.get_array_length(found) > 0 {
                    env.get_object_array_element(found, 0)
                } else {
                    Obj::NULL
                };
                let textures = text(env, object(env, first, d.property_value, &[]));
                observe(&key_of(who), &who.name, &who.uuid, &textures);
            }
        }
        if !is_local && self.tick - who.team_at >= 40 {
            who.team_at = self.tick;
            let team = self.team(env, entity);
            who.teammate = !team.is_empty() && team != b"white" && team == self.local_team;
        }
        let d = &self.ids;
        let list_due = self.signals.tab_list && self.tick - who.list_at >= 10;
        let skin_due = self.signals.skins && self.tick - who.skin_at >= if who.skin_texture != 0 { 400 } else { 40 };
        if connection.is_null() || who.id.is_null() || !(list_due || skin_due) {
            return;
        }
        let info = object(env, connection, d.player_info, &[Arg::L(who.id)]);
        if list_due {
            who.list_at = self.tick;
            who.listed = !info.is_null();
            let mode = object(env, info, d.mode, &[]);
            who.may_fly = !mode.is_null() && !d.on_foot.is_null() && !yes(env, mode, d.on_foot);
            who.ping_ms = int(env, info, d.latency, &[]).filter(|ms| (1..5000).contains(ms)).unwrap_or(-1);
        }
        if skin_due {
            who.skin_at = self.tick;
            let skin = object(env, info, d.skin, &[]);
            let path = object(env, object(env, skin, d.skin_body, &[]), d.texture_path, &[]);
            let manager = if path.is_null() { Obj::NULL } else { object(env, mc, d.texture_manager, &[]) };
            let handles = !d.texture_handle.is_null();
            let texture = object(env, manager, if handles { d.texture_handle } else { d.texture }, &[Arg::L(path)]);
            let number = if picture::draws() {
                picture::number_of(env, object(env, texture, if handles { d.texture_view } else { d.skin_view }, &[]))
            } else {
                let texture = if handles {
                    object(env, object(env, texture, d.texture_view, &[]), d.viewed_texture, &[])
                } else {
                    object(env, texture, d.gpu_texture, &[])
                };
                // Another renderer's texture has no such number.
                let is_gl = !texture.is_null() && env.is_instance_of(texture, d.gl_texture);
                int(env, if is_gl { texture } else { Obj::NULL }, d.gl_id, &[]).map(|n| n.max(0) as u32)
            };
            if let Some(number) = number.filter(|n| *n > 0) {
                who.skin_texture = number;
                self.faces.insert(key_of(who), number);
            }
        }
    }

    fn place_and_turn(&self, env: &dyn Jni, e: Obj, f: &mut PlayerFrame) {
        let d = &self.ids;
        let shown = self.vec3(env, env.get_object_field(e, d.position)).unwrap_or_default();
        f.pos = shown;
        f.yaw = float(env, e, d.y_rot, &[]).unwrap_or(0.0);
        f.pitch = float(env, e, d.x_rot, &[]).unwrap_or(0.0);
        if f.is_local {
            // What the server was told, as of everybody else. It is what is on the screen unless some software says something else to the
            // server than it shows. (Who rides tells it in another way.)
            if !yes(env, e, d.riding) && !d.told_yaw.is_null() && !d.told_pitch.is_null() {
                (f.yaw, f.pitch) = (env.get_float_field(e, d.told_yaw), env.get_float_field(e, d.told_pitch));
            }
            return;
        }
        if self.signals.server_positions {
            let base = object(env, object(env, e, d.position_codec, &[]), d.codec_base, &[]);
            // Far from where the game shows it, it is not this player's place (yet).
            if let Some(sent) = self.vec3(env, base)
                && (sent[0] - shown[0]).abs() <= 16.0
                && (sent[2] - shown[2]).abs() <= 16.0
            {
                (f.pos, f.server_position) = (sent, true);
            }
        }
        if self.signals.head_rotation {
            f.yaw = if env.get_int_field(e, d.head_steps) > 0 {
                env.get_double_field(e, d.target_head_yaw) as f32
            } else {
                env.get_float_field(e, d.head_yaw)
            };
        }
        let smoothing = object(env, e, d.interpolation, &[]);
        let pitch = if d.target.is_null() {
            float(env, smoothing, d.target_x_rot, &[])
        } else {
            float(env, object(env, smoothing, d.target, &[]), d.place_x_rot, &[]) // null: it has arrived
        };
        f.pitch = pitch.unwrap_or(f.pitch);
    }

    fn i_may_fly(&self, env: &dyn Jni, me: Obj) -> bool {
        let abilities = object(env, me, self.ids.abilities, &[]);
        !abilities.is_null() && !self.ids.may_fly.is_null() && env.get_boolean_field(abilities, self.ids.may_fly)
    }

    /// Whether the arm swings, and since how many ticks.
    fn swing(&self, env: &dyn Jni, e: Obj) -> (bool, i32) {
        let d = &self.ids;
        if d.swing_state.is_null() {
            return (env.get_boolean_field(e, d.swinging), env.get_int_field(e, d.swing_time));
        }
        if !yes(env, e, d.is_swinging) {
            return (false, 0);
        }
        let state = env.get_object_field(e, d.swing_state);
        let ticks = if state.is_null() { 0 } else { env.get_int_field(state, d.swing_ticks) };
        env.delete_local_ref(state);
        (true, ticks - 1) // it counts from 0, where `swingTime` began at -1
    }

    fn effects(&self, env: &dyn Jni, e: Obj, f: &mut PlayerFrame) {
        let d = &self.ids;
        if self.signals.potions {
            let all = object(env, object(env, e, d.effects, &[]), d.to_array, &[]);
            f.potions_known = !all.is_null();
            for i in 0..if all.is_null() { 0 } else { env.get_array_length(all) } {
                let one = env.get_object_array_element(all, i);
                let effect = object(env, one, d.effect, &[]);
                if let Some(level) = int(env, one, d.amplifier, &[]).filter(|_| !effect.is_null()) {
                    f.potions.count += 1;
                    if env.is_same_object(effect, d.speed) {
                        f.potions.speed = level;
                    } else if env.is_same_object(effect, d.slowness) {
                        f.potions.slowness = level;
                    } else if env.is_same_object(effect, d.jump_boost) {
                        f.potions.jump_boost = level;
                    }
                }
                env.delete_local_ref(effect);
                env.delete_local_ref(one);
            }
        }
        if self.signals.potion_particles {
            let particles =
                object(env, object(env, e, d.entity_data, &[]), d.data_value, &[Arg::L(d.effect_particles)]);
            f.potion_particles = int(env, particles, d.size, &[]).is_some_and(|n| n > 0);
        }
        if self.signals.move_attribute {
            let speed = object(env, e, d.attribute, &[Arg::L(d.movement_speed)]);
            if !speed.is_null() {
                let value = env.call_double_method(speed, d.attribute_value, &[]);
                if !jni_failed(env) && value > 0.0 && value < 10.0 {
                    f.move_speed_attribute = value;
                }
                f.sprint_modifier = if d.has_modifier.is_null() || self.sprinting.is_null() {
                    f.sprinting
                } else {
                    env.call_boolean_method(speed, d.has_modifier, &[Arg::L(self.sprinting)]) & !jni_failed(env)
                };
            }
        }
    }

    fn attack_speed_of(&self, env: &dyn Jni, e: Obj) -> Option<f64> {
        let d = &self.ids;
        if [d.attack_speed.is_null(), d.attribute.is_null(), d.attribute_value.is_null()].contains(&true) {
            return None;
        }
        let speed = object(env, e, d.attribute, &[Arg::L(d.attack_speed)]);
        if speed.is_null() {
            return None;
        }
        let value = env.call_double_method(speed, d.attribute_value, &[]);
        env.delete_local_ref(speed);
        (!jni_failed(env) && value > 0.0).then_some(value)
    }

    /// What is under the whole width of somebody's feet, down to where a fence still carries them. Looked up anew, because whoever builds a
    /// bridge walks on blocks that were not there a moment ago.
    fn below(&mut self, env: &dyn Jni, level: Obj, f: &PlayerFrame) -> Below {
        if !matches!(f.block_below, 0 | 8..=11) {
            return Below::Something;
        }
        let [x, y, z] = f.pos;
        let h = rules::PLAYER_HALF_WIDTH;
        let mut below = Below::Nothing;
        let mut seen: Vec<[i32; 3]> = Vec::with_capacity(8);
        for down in [0.01, 0.6] {
            for (dx, dz) in [(h, h), (h, -h), (-h, h), (-h, -h)] {
                let place = [x + dx, y - down, z + dz];
                let block = place.map(|v| v.floor() as i32);
                if seen.contains(&block) {
                    continue;
                }
                seen.push(block);
                self.around.remove(&(block[0], block[1], block[2]));
                match self.block_at(env, level, place) {
                    0 => {}
                    8..=11 => below = Below::Liquid,
                    _ => return Below::Something,
                }
            }
        }
        below
    }

    /// Whether they stand on a bridge that is being built: only on blocks that were not there a moment ago, each with nothing under it. For that
    /// it is remembered where nothing was around the feet of whoever looks down with a block in the hand.
    fn on_a_new_bridge(&mut self, env: &dyn Jni, level: Obj, f: &PlayerFrame) -> bool {
        if !rules::is_block_item(f.held_item) || f.pitch < LOOKS_DOWN {
            return false;
        }
        let [x, y, z] = [f.pos[0], f.pos[1] - 0.01, f.pos[2]].map(|v| v.floor() as i32);
        let nothing = |id: i32| matches!(id, 0 | 8..=11);
        for dx in -AHEAD..=AHEAD {
            for dz in -AHEAD..=AHEAD {
                let at = [x + dx, y, z + dz];
                self.around.remove(&(at[0], at[1], at[2]));
                if nothing(self.block_at(env, level, at.map(f64::from))) {
                    self.empty.insert(at, self.tick);
                }
            }
        }
        if self.empty.len() > 4096 {
            let tick = self.tick;
            self.empty.retain(|_, at| tick - *at <= JUST_PLACED);
        }
        let h = rules::PLAYER_HALF_WIDTH;
        let mut carried = false;
        for (dx, dz) in [(h, h), (h, -h), (-h, h), (-h, -h)] {
            let at = [f.pos[0] + dx, f64::from(y), f.pos[2] + dz].map(|v| v.floor() as i32);
            if nothing(self.block_at(env, level, at.map(f64::from))) {
                continue;
            }
            let new = self.empty.get(&at).is_some_and(|seen| self.tick - seen <= JUST_PLACED);
            if !new {
                return false;
            }
            self.around.remove(&(at[0], at[1] - 1, at[2]));
            if !nothing(self.block_at(env, level, [at[0], at[1] - 1, at[2]].map(f64::from))) {
                return false;
            }
            carried = true;
        }
        carried
    }

    /// Who was hit critically just now: the server tells it to everybody near, and the game lets marks fly around them for three ticks.
    fn who_was_hit_critically(&mut self, env: &dyn Jni, mc: Obj) {
        self.critical.clear();
        let d = &self.ids;
        if d.particle_engine.is_null() || d.emitters.is_null() || d.emits.is_null() || d.emits_around.is_null() {
            return;
        }
        let engine = env.get_object_field(mc, d.particle_engine);
        let emitters = if engine.is_null() { Obj::NULL } else { env.get_object_field(engine, d.emitters) };
        if !emitters.is_null() && int(env, emitters, d.size, &[]).unwrap_or(0) > 0 && env.push_local_frame(64) == 0 {
            let all = object(env, emitters, d.to_array, &[]);
            for i in 0..if all.is_null() { 0 } else { env.get_array_length(all).min(256) } {
                let one = env.get_object_array_element(all, i);
                let emits = if one.is_null() { Obj::NULL } else { env.get_object_field(one, d.emits) };
                if !emits.is_null() && env.is_same_object(emits, d.critical) {
                    let who = env.get_object_field(one, d.emits_around);
                    self.critical.extend(int(env, who, d.entity_id, &[]));
                    env.delete_local_ref(who);
                }
                for local in [emits, one] {
                    env.delete_local_ref(local);
                }
            }
            jni_failed(env);
            env.pop_local_frame(Obj::NULL);
        }
        jni_failed(env);
        for local in [emitters, engine] {
            env.delete_local_ref(local);
        }
    }

    /// Who breaks which block, as the server tells it to everybody else.
    fn who_mines(&mut self, env: &dyn Jni, mc: Obj, level: Obj) {
        let before = std::mem::take(&mut self.mining);
        let d = &self.ids;
        let (owner, field) = if d.mined_in_level.is_null() {
            let renderer =
                if d.level_renderer.is_null() { Obj::NULL } else { env.get_object_field(mc, d.level_renderer) };
            (renderer, d.mined)
        } else {
            (level, d.mined_in_level)
        };
        if owner.is_null() || field.is_null() || !self.signals.blocks {
            return;
        }
        let map = env.get_object_field(owner, field);
        if map.is_null() || yes(env, map, d.nothing_in) || env.push_local_frame(64) != 0 {
            jni_failed(env);
            return;
        }
        let all = object(env, object(env, map, d.values_of, &[]), d.to_array, &[]);
        for i in 0..if all.is_null() { 0 } else { env.get_array_length(all).min(64) } {
            let d = &self.ids;
            let one = env.get_object_array_element(all, i);
            let place = object(env, one, d.mined_at, &[]);
            let number = |of: Obj, method| int(env, of, method, &[]);
            let found = (number(one, d.miner), number(one, d.mined_to), number(place, d.block_x));
            let rest = (number(place, d.block_y), number(place, d.block_z));
            for local in [place, one] {
                env.delete_local_ref(local);
            }
            let ((Some(who), Some(stage @ 0..=9), Some(x)), (Some(y), Some(z))) = (found, rest) else { continue };
            let (at, stage) = ([x, y, z], stage as u8);
            // What is around it is looked at again whenever it is a little more broken.
            let known = before.get(&who).filter(|m| m.at == at && m.stage == stage);
            let enclosed = known.map_or_else(|| self.is_enclosed(env, level, at), |m| m.enclosed);
            self.mining.insert(who, Mining { at, stage, enclosed });
        }
        jni_failed(env);
        env.pop_local_frame(Obj::NULL);
    }

    /// Whether whole blocks are on every side of a block; of a bed, of both its halves.
    fn is_enclosed(&mut self, env: &dyn Jni, level: Obj, at: [i32; 3]) -> bool {
        const SIDES: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, 1, 0], [0, -1, 0]];
        let beside = |[x, y, z]: [i32; 3], [dx, dy, dz]: [i32; 3]| [x + dx, y + dy, z + dz];
        let is_bed = |reader: &mut Reader, [x, y, z]: [i32; 3]| {
            reader.around.remove(&(x, y, z));
            reader.block_at(env, level, [x, y, z].map(f64::from)) == things::BED
        };
        let mut parts = vec![at];
        if is_bed(self, at) {
            let other = SIDES[..4].iter().map(|side| beside(at, *side)).find(|place| is_bed(self, *place));
            parts.extend(other);
        }
        parts.iter().all(|part| {
            let around = SIDES.iter().map(|side| beside(*part, *side)).filter(|place| !parts.contains(place));
            around.into_iter().all(|place| self.is_whole(env, level, place))
        })
    }

    /// Whether a block fills its whole place, so that nothing behind it can be reached.
    fn is_whole(&self, env: &dyn Jni, level: Obj, [x, y, z]: [i32; 3]) -> bool {
        let d = &self.ids;
        if d.is_whole.is_null() {
            return false;
        }
        let pos = env.new_object(d.block_pos, d.new_block_pos, &[Arg::I(x), Arg::I(y), Arg::I(z)]);
        let pos = if jni_failed(env) { Obj::NULL } else { pos };
        let state = if pos.is_null() { Obj::NULL } else { object(env, level, d.block_state, &[Arg::L(pos)]) };
        let whole = !state.is_null()
            && env.call_boolean_method(state, d.is_whole, &[Arg::L(level), Arg::L(pos)])
            && !jni_failed(env);
        for local in [state, pos] {
            env.delete_local_ref(local);
        }
        whole
    }

    /// Which end crystals are there, and which went away. Only while somebody has some: going through all that is in the world takes a while.
    fn watch_crystals(&mut self, env: &dyn Jni, level: Obj) {
        self.gone.retain(|(_, at)| self.tick - at < STILL_NEW);
        self.blown.retain(|(_, at)| self.tick - at < SHOWN);
        self.blasts.clear();
        let d = &self.ids;
        let missing = [d.everything, d.iterator, d.has_next, d.next].iter().any(|m| m.is_null()) || d.crystal.is_null();
        if missing || self.tick - self.crystals_at > CRYSTAL_FIGHT {
            self.crystals.clear();
            return;
        }
        let mut before = std::mem::take(&mut self.crystals);
        let all = object(env, level, d.everything, &[]);
        let all_of = object(env, all, d.iterator, &[]);
        for _ in 0..MOST_THINGS {
            if !yes(env, all_of, d.has_next) {
                break;
            }
            let e = object(env, all_of, d.next, &[]);
            if !e.is_null() && env.is_instance_of(e, d.crystal) && !yes(env, e, d.removed) {
                if let Some(id) = int(env, e, d.entity_id, &[]) {
                    let place = self.vec3(env, env.get_object_field(e, d.position)).unwrap_or_default();
                    let there = env.get_int_field(e, d.tick_count).max(0);
                    let new = (place.map(|v| v.floor() as i32), self.tick - i64::from(there));
                    self.crystals.insert(id, before.remove(&id).unwrap_or(new));
                }
            }
            env.delete_local_ref(e);
        }
        jni_failed(env);
        for local in [all_of, all] {
            env.delete_local_ref(local);
        }
        let ticks = |since: i64| (self.tick - since).clamp(0, 1000) as i32;
        self.gone.extend(before.into_values().map(|(at, since)| (Crystal { at, ticks: ticks(since) }, self.tick)));
    }

    /// Whose crystal it was that exploded: the server says who hurt somebody with an explosion, and only one crystal near them went away.
    fn who_blew_up_what(&mut self) {
        for (who, [x, y, z]) in std::mem::take(&mut self.blasts) {
            let near = |c: &Crystal| {
                let [cx, cy, cz] = c.at.map(f64::from);
                (cx + 0.5 - x).hypot(cz + 0.5 - z).hypot(cy - y) <= AS_FAR
            };
            let mut of_it = self.gone.iter().enumerate().filter(|(_, (c, _))| near(c)).map(|(i, _)| i);
            let (Some(i), None) = (of_it.next(), of_it.next()) else { continue };
            // (With the same explosion it may hurt others as well: they find nothing more, and it was told once.)
            if let Some((_, body)) = self.bodies.iter_mut().find(|(id, _)| *id == who) {
                body.blew_up = Some(self.gone.remove(i).0);
            }
        }
    }

    fn surroundings(&mut self, env: &dyn Jni, level: Obj, f: &mut PlayerFrame) {
        let [x, y, z] = f.pos;
        f.in_web = rules::is_web(self.block_at(env, level, [x, y, z]));
        f.block_below = self.block_at(env, level, [x, y - 0.2, z]);
        f.block_above_head = self.block_at(env, level, [x, y + 2.05, z]);
        if !rules::is_solidish(f.block_above_head) {
            let h = rules::PLAYER_HALF_WIDTH - 0.001;
            for (dx, dz) in [(h, h), (h, -h), (-h, h), (-h, -h)] {
                let corner = self.block_at(env, level, [x + dx, y + 2.05, z + dz]);
                if rules::is_solidish(corner) {
                    f.block_above_head = corner;
                    break;
                }
            }
        }
        if f.hurt_time > 0 {
            for i in 0..8 {
                let yaw = (f64::from(i) * 45.0).to_radians();
                let reach = if i % 2 != 0 { 0.5 } else { 0.62 };
                let (dx, dz) = (-yaw.sin() * reach, yaw.cos() * reach);
                if [0.5, 1.5].iter().any(|h| rules::is_solidish(self.block_at(env, level, [x + dx, y + h, z + dz]))) {
                    f.wall_mask |= 1u8 << i;
                }
            }
            f.wall_near = f.wall_mask != 0;
        }
    }

    fn player(
        &mut self,
        env: &dyn Jni,
        (mc, level, connection): (Obj, Obj, Obj),
        e: Obj,
        is_local: bool,
        observe: &Observe<'_>,
    ) -> PlayerFrame {
        let mut f = PlayerFrame {
            entity_id: int(env, e, self.ids.entity_id, &[]).unwrap_or(-1),
            is_local,
            ..PlayerFrame::default()
        };
        let mut who = self.identities.remove(&f.entity_id).unwrap_or_default();
        self.identify(env, (mc, connection, e), &mut who, is_local, observe);
        f.uuid = who.uuid.clone();
        f.name = if who.name.is_empty() { format!("#{}", f.entity_id).into_bytes() } else { who.name.clone() };
        f.is_teammate = who.teammate;
        f.tab_known = !is_local && who.list_at > LONG_AGO;
        f.tab_listed = is_local || who.listed;
        f.ping_ms = if who.listed { who.ping_ms } else { -1 };
        // (Servers tell only those whom it concerns that they may fly outside of creative mode.)
        let may_fly = who.may_fly || is_local && self.i_may_fly(env, e);
        self.identities.insert(f.entity_id, who);

        self.place_and_turn(env, e, &mut f);
        let d = &self.ids;
        f.burning = yes(env, e, d.burning);
        f.on_ground = yes(env, e, d.on_ground);
        f.dead = yes(env, e, d.removed);
        f.sprinting = yes(env, e, d.sprinting);
        f.sneaking = yes(env, e, d.sneaking);
        f.invisible = yes(env, e, d.invisible);
        f.riding = yes(env, e, d.riding);
        f.in_water = yes(env, e, d.in_water);
        f.in_lava = yes(env, e, d.in_lava);
        f.on_ladder = yes(env, e, d.climbing);
        f.using_item = yes(env, e, d.using_item);
        f.blocking = yes(env, e, d.blocking);
        f.health = float(env, e, d.health, &[]).unwrap_or(-1.0);
        if self.signals.hurt {
            f.hurt_time = env.get_int_field(e, d.hurt_time);
        }
        if self.signals.swing {
            (f.swing_in_progress, f.swing_progress) = self.swing(env, e);
        }
        self.effects(env, e, &mut f);
        if self.signals.held_item {
            f.held_item = self.item_of(env, e, self.ids.held_stack);
            // Some servers give swords their block back, as an item that is used.
            f.blocking |= f.using_item && rules::is_sword(self.item_of(env, e, self.ids.used_stack));
        }
        if self.signals.blocks {
            self.surroundings(env, level, &mut f);
        }
        let totems = self.totems(env, e, &f);
        let mut below = if self.signals.blocks { self.below(env, level, &f) } else { Below::Something };
        if self.signals.blocks && self.on_a_new_bridge(env, level, &f) {
            below = Below::NewBridge;
        }
        let mining = self.mining.get(&f.entity_id).copied();
        let critical = self.critical.contains(&f.entity_id);
        let body = Body { totems, below, may_fly, mining, critical, ..self.body(env, e, &f) };
        self.bodies.push((f.entity_id, body));
        f
    }

    /// What 1.8.9 had alike for everyone. On a server that lets several versions in, somebody may play an older one than this: then the
    /// larger box and the wider margin hold, so that nobody's hit looks longer than it was.
    fn body(&mut self, env: &dyn Jni, e: Obj, f: &PlayerFrame) -> Body {
        let (hurt_by, smashed) = self.hurt_by(env, e, f);
        let d = &self.ids;
        let usual = body::of_1_8_9(f);
        let number = |of: Obj, method, args: &[Arg], usual: f64| {
            float(env, of, method, args).map(f64::from).filter(|v| (0.0..=64.0).contains(v)).unwrap_or(usual)
        };
        let weapon = if d.attack_range_with.is_null() {
            object(env, e, d.attack_range, &[])
        } else {
            let held = object(env, e, d.active_stack, &[]);
            if held.is_null() { Obj::NULL } else { object(env, e, d.attack_range_with, &[Arg::L(held)]) }
        };
        let used = if f.using_item { object(env, e, d.used_stack, &[]) } else { Obj::NULL };
        let effects =
            if d.use_effects.is_null() { Obj::NULL } else { object(env, used, d.component, &[Arg::L(d.use_effects)]) };
        let height = number(e, d.height, &[], usual.height);
        // Only a spear needs its victim at a distance, and its stab may throw who holds it forward.
        let lunges = f.swing_in_progress && number(weapon, d.shortest, &[Arg::L(e)], 0.0) > 0.0;
        Body {
            eye: number(e, d.eye_height, &[], usual.eye),
            half_width: number(e, d.width, &[], usual.half_width * 2.0) * 0.5,
            height: if f.sneaking { height * 1.2 } else { height },
            reach: number(weapon, d.longest, &[Arg::L(e)], usual.reach).max(usual.reach),
            margin: number(weapon, d.hit_margin, &[], usual.margin).max(usual.margin),
            use_speed: number(effects, d.use_speed, &[], USE_SPEED),
            threw: false,
            launched: yes(env, e, d.gliding) || yes(env, e, d.spinning) || lunges,
            hurt_by,
            smashed,
            critical: false,
            totems: Totems::default(),
            below: Below::Something,
            may_fly: false,
            mining: None,
            blew_up: None,
        }
    }

    fn totems(&mut self, env: &dyn Jni, e: Obj, f: &PlayerFrame) -> Totems {
        if !self.signals.held_item || self.ids.off_hand_stack.is_null() {
            return Totems::default();
        }
        let other = self.item_of(env, e, self.ids.off_hand_stack);
        if [f.held_item, other].contains(&things::CRYSTAL) {
            self.crystals_at = self.tick;
        }
        Totems {
            main_hand: f.held_item == things::TOTEM,
            off_hand: other == things::TOTEM,
            off_hand_empty: other == things::NOTHING,
        }
    }

    /// Who hit this player, as the server told it with the hit (since 1.19.4). The game keeps that for two seconds; here it counts only while
    /// the hit is new. A server that is itself older says "generic" for every hit, and then it is worked out as in 1.8.9.
    /// Beside it: whether that was the blow of a mace after a fall.
    fn hurt_by(&mut self, env: &dyn Jni, e: Obj, f: &PlayerFrame) -> (HurtBy, bool) {
        let d = &self.ids;
        if f.hurt_time < rules::HURT_TIME_MAX - 2 || d.damage_by.is_null() || d.damage_with.is_null() {
            return (HurtBy::Unsaid, false);
        }
        let damage = object(env, e, d.last_damage, &[]);
        if damage.is_null() {
            return (HurtBy::Unsaid, false);
        }
        let by = object(env, damage, d.damage_by, &[]);
        let with = object(env, damage, d.damage_with, &[]);
        let kind = text(env, object(env, damage, d.damage_kind, &[]));
        let hand = matches!(kind.as_slice(), b"player" | b"mace_smash" | b"spear");
        let hurt_by = if kind.is_empty() || (kind == b"generic" && by.is_null()) {
            HurtBy::Unsaid
        } else if hand && !by.is_null() && env.is_same_object(by, with) {
            int(env, by, d.entity_id, &[]).filter(|id| *id >= 0).map_or(HurtBy::Unsaid, HurtBy::Melee)
        } else {
            let known = self.blown.iter().any(|(whom, _)| *whom == f.entity_id);
            if kind == b"explosion.player" && !by.is_null() && !known {
                self.blown.push((f.entity_id, self.tick));
                self.blasts.extend(int(env, by, d.entity_id, &[]).map(|who| (who, f.pos)));
            }
            HurtBy::NoMelee
        };
        for local in [by, with, damage] {
            env.delete_local_ref(local);
        }
        (hurt_by, matches!(hurt_by, HurtBy::Melee(_)) && kind == b"mace_smash")
    }

    /// The frame of this tick into `out`, or false: no world, no player, or the same tick as before. `world_changed` reports a new world.
    pub fn sample(
        &mut self,
        env: &dyn Jni,
        mc: Obj,
        out: &mut WorldFrame,
        world_changed: &mut bool,
        observe: &Observe<'_>,
    ) -> bool {
        *world_changed = false;
        if mc.is_null() || !self.resolve(env) || env.push_local_frame(32) != 0 {
            jni_failed(env);
            return false;
        }
        let sampled = self.sample_in_frame(env, mc, out, world_changed, observe);
        env.pop_local_frame(Obj::NULL);
        sampled
    }

    fn sample_in_frame(
        &mut self,
        env: &dyn Jni,
        mc: Obj,
        out: &mut WorldFrame,
        world_changed: &mut bool,
        observe: &Observe<'_>,
    ) -> bool {
        let level = env.get_object_field(mc, self.ids.level);
        let me = env.get_object_field(mc, self.ids.player);
        if jni_failed(env) || level.is_null() || me.is_null() {
            if !self.last_level.is_null() {
                *world_changed = true;
                self.reset(env);
            }
            return false;
        }
        if self.last_level.is_null() || !env.is_same_object(level, self.last_level) {
            *world_changed = !self.last_level.is_null();
            self.reset(env);
            self.last_level = env.new_weak_global_ref(level);
        }
        if self.last_player.is_null() || !env.is_same_object(me, self.last_player) {
            if !self.last_player.is_null() {
                env.delete_weak_global_ref(self.last_player);
            }
            self.last_player = env.new_weak_global_ref(me);
            self.last_tick_count = -1; // after a death the count starts again
        }
        let count = env.get_int_field(me, self.ids.tick_count);
        if count == self.last_tick_count {
            return false;
        }
        let passed = if self.last_tick_count < 0 { 1 } else { count.wrapping_sub(self.last_tick_count) };
        let passed = if (1..=100).contains(&passed) { passed } else { 1 };
        self.last_tick_count = count;
        self.tick += i64::from(passed);
        (out.tick, out.skipped_ticks) = (self.tick, passed - 1);
        out.players.clear();
        self.bodies.clear();
        self.attack_speed = self.attack_speed_of(env, me);
        if self.tick - self.local_team_at >= 40 {
            self.local_team_at = self.tick;
            self.local_team = self.team(env, me);
        }
        self.who_mines(env, mc, level);
        self.who_was_hit_critically(env, mc);
        self.watch_crystals(env, level);
        let connection = object(env, mc, self.ids.connection, &[]);
        let players = object(env, level, self.ids.players, &[]);
        for i in 0..int(env, players, self.ids.size, &[]).unwrap_or(0).min(256) {
            if env.push_local_frame(96) != 0 {
                jni_failed(env);
                break;
            }
            let e = object(env, players, self.ids.list_get, &[Arg::I(i)]);
            if !e.is_null() {
                let f = self.player(env, (mc, level, connection), e, env.is_same_object(e, me), observe);
                jni_failed(env);
                if !f.is_local && self.seen.insert(f.entity_id) {
                    self.spawns.push(f.entity_id);
                }
                out.players.push(f);
            }
            env.pop_local_frame(Obj::NULL);
        }
        self.who_blew_up_what();
        if self.tick % 200 == 0 {
            let present: Vec<i32> = out.players.iter().map(|p| p.entity_id).collect();
            self.identities.retain(|id, who| {
                let stays = present.contains(id);
                if !stays && !who.id.is_null() {
                    env.delete_global_ref(who.id);
                }
                stays
            });
        }
        true
    }
}

/// How the services know a player: by the UUID, else by the name.
fn key_of(who: &Identity) -> Vec<u8> {
    if who.uuid.is_empty() { [b"name:", &who.name[..]].concat() } else { who.uuid.clone() }
}

#[cfg(test)]
mod tests;
