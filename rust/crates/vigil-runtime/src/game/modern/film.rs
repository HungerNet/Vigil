//! What a film needs of a modern game (`film_recorder::Eyes`).
//!
//! The world comes as the game itself packs it for the network: it writes each section into a buffer of its own, and all that were asked for
//! come out of that in one piece. [`blocks`] reads one again, on the film's own thread.

use super::ids::{Find, bindings, float, int, object, static_object, text, yes};
use crate::film::wire::{Piece, nbt};
use crate::game::class_finder::find_class;
use crate::game::film_recorder::{Eyes, Glances, Ground, LONGEST_TEXT, List, Part, Step, TILES_A_STEP, whole};
use crate::game::sampler::BindingReport;
use std::cell::RefCell;
use std::collections::HashMap;
use vigil_formats::film::{Board, GLIDES, Item, Row, SWIMS, Section, Thing};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Obj, jni_failed};

bindings! {
    c"net/minecraft/client/Minecraft" {
        field level = c"level" c"Lnet/minecraft/client/multiplayer/ClientLevel;";
        field gui = c"gui" c"Lnet/minecraft/client/gui/Gui;";
        method connection = c"getConnection" c"()Lnet/minecraft/client/multiplayer/ClientPacketListener;";
    }
    c"net/minecraft/client/gui/Gui" {
        method tab_list = c"getTabList" c"()Lnet/minecraft/client/gui/components/PlayerTabOverlay;" [before V26_2];
        field hud = c"hud" c"Lnet/minecraft/client/gui/Hud;" [since V26_2];
    }
    c"net/minecraft/client/gui/Hud" {
        method hud_tab_list = c"getTabList" c"()Lnet/minecraft/client/gui/components/PlayerTabOverlay;" [since V26_2];
    }
    c"net/minecraft/client/gui/components/PlayerTabOverlay" {
        method in_order = c"getPlayerInfos" c"()Ljava/util/List;";
        method listed_as = c"getNameForDisplay" c"(Lnet/minecraft/client/multiplayer/PlayerInfo;)Lnet/minecraft/network/chat/Component;";
        field header = c"header" c"Lnet/minecraft/network/chat/Component;";
        field footer = c"footer" c"Lnet/minecraft/network/chat/Component;";
    }
    c"net/minecraft/client/multiplayer/PlayerInfo" {
        method listed_profile = c"getProfile" c"()Lcom/mojang/authlib/GameProfile;";
        method ping = c"getLatency" c"()I";
    }
    c"net/minecraft/client/multiplayer/ClientPacketListener" {
        method scoreboard = c"scoreboard" c"()Lnet/minecraft/world/scores/Scoreboard;";
    }
    c"net/minecraft/world/scores/Scoreboard" {
        method displayed = c"getDisplayObjective" c"(Lnet/minecraft/world/scores/DisplaySlot;)Lnet/minecraft/world/scores/Objective;";
        method scores = c"listPlayerScores" c"(Lnet/minecraft/world/scores/Objective;)Ljava/util/Collection;";
        method team_of = c"getPlayersTeam" c"(Ljava/lang/String;)Lnet/minecraft/world/scores/PlayerTeam;";
    }
    c"net/minecraft/world/scores/DisplaySlot" {
        value sidebar = c"SIDEBAR" c"Lnet/minecraft/world/scores/DisplaySlot;";
    }
    c"net/minecraft/world/scores/Objective" {
        method title = c"getDisplayName" c"()Lnet/minecraft/network/chat/Component;";
        method number_format = c"numberFormatOrDefault" c"(Lnet/minecraft/network/chat/numbers/NumberFormat;)Lnet/minecraft/network/chat/numbers/NumberFormat;";
    }
    c"net/minecraft/world/scores/PlayerScoreEntry" {
        method score_owner = c"owner" c"()Ljava/lang/String;";
        method score = c"value" c"()I";
        method score_name = c"ownerName" c"()Lnet/minecraft/network/chat/Component;";
        method score_number = c"formatValue" c"(Lnet/minecraft/network/chat/numbers/NumberFormat;)Lnet/minecraft/network/chat/MutableComponent;";
    }
    c"net/minecraft/world/scores/PlayerTeam" {
        class team;
        static_method team_line = c"formatNameForTeam" c"(Lnet/minecraft/world/scores/Team;Lnet/minecraft/network/chat/Component;)Lnet/minecraft/network/chat/MutableComponent;";
    }
    c"net/minecraft/network/chat/numbers/StyledFormat" {
        value usual_number = c"SIDEBAR_DEFAULT" c"Lnet/minecraft/network/chat/numbers/StyledFormat;";
    }
    c"net/minecraft/client/multiplayer/ClientLevel" {
        method players = c"players" c"()Ljava/util/List;";
        method everything = c"entitiesForRendering" c"()Ljava/lang/Iterable;";
        method chunks = c"getChunkSource" c"()Lnet/minecraft/client/multiplayer/ClientChunkCache;";
        method leave = c"disconnect" c"(Lnet/minecraft/network/chat/Component;)V";
        value goodbye = c"DEFAULT_QUIT_MESSAGE" c"Lnet/minecraft/network/chat/Component;";
    }
    c"net/minecraft/world/level/Level" {
        method dimension = c"dimension" c"()Lnet/minecraft/resources/ResourceKey;";
    }
    c"net/minecraft/world/level/LevelHeightAccessor" {
        method low = c"getMinSectionY" c"()I";
        method high = c"getSectionsCount" c"()I";
    }
    c"net/minecraft/resources/ResourceKey" {
        method identifier = c"identifier" c"()Lnet/minecraft/resources/Identifier;";
    }
    c"net/minecraft/resources/Identifier" {
        method identifier_text = c"toString" c"()Ljava/lang/String;";
    }
    c"net/minecraft/client/multiplayer/ClientChunkCache" {
        method chunk = c"getChunk" c"(IILnet/minecraft/world/level/chunk/status/ChunkStatus;Z)Lnet/minecraft/world/level/chunk/LevelChunk;";
    }
    c"net/minecraft/world/level/chunk/status/ChunkStatus" {
        value full = c"FULL" c"Lnet/minecraft/world/level/chunk/status/ChunkStatus;";
    }
    c"net/minecraft/world/level/chunk/ChunkAccess" {
        method sections = c"getSections" c"()[Lnet/minecraft/world/level/chunk/LevelChunkSection;";
    }
    c"net/minecraft/world/level/chunk/LevelChunk" {
        method tiles = c"getBlockEntities" c"()Ljava/util/Map;";
    }
    c"net/minecraft/world/level/chunk/LevelChunkSection" {
        method write = c"write" c"(Lnet/minecraft/network/FriendlyByteBuf;)V";
        field states = c"states" c"Lnet/minecraft/world/level/chunk/PalettedContainer;";
    }
    c"net/minecraft/world/level/chunk/PalettedContainer" {
        field data = c"data" c"Lnet/minecraft/world/level/chunk/PalettedContainer$Data;";
    }
    c"net/minecraft/world/level/chunk/PalettedContainer$Data" {
        field storage = c"storage" c"Lnet/minecraft/util/BitStorage;";
    }
    c"net/minecraft/util/BitStorage" {
        method raw = c"getRaw" c"()[J";
    }
    c"net/minecraft/network/FriendlyByteBuf" {
        class buffer;
        method new_buffer = c"<init>" c"(Lio/netty/buffer/ByteBuf;)V";
    }
    c"io/netty/buffer/Unpooled" {
        class unpooled;
        static_method new_bytes = c"buffer" c"(I)Lio/netty/buffer/ByteBuf;";
    }
    c"io/netty/buffer/ByteBuf" {
        method clear = c"clear" c"()Lio/netty/buffer/ByteBuf;";
        method written = c"writerIndex" c"()I";
        method array = c"array" c"()[B";
    }
    c"net/minecraft/world/entity/Entity" {
        class entity;
        method entity_id = c"getId" c"()I";
        method kind = c"getType" c"()Lnet/minecraft/world/entity/EntityType;";
        method y_rot = c"getYRot" c"()F";
        method removed = c"isRemoved" c"()Z";
        method swims = c"isVisuallySwimming" c"()Z";
        field position = c"position" c"Lnet/minecraft/world/phys/Vec3;";
    }
    c"net/minecraft/world/phys/Vec3" {
        field x = c"x" c"D";
        field y = c"y" c"D";
        field z = c"z" c"D";
    }
    c"net/minecraft/world/entity/LivingEntity" {
        method held = c"getMainHandItem" c"()Lnet/minecraft/world/item/ItemStack;";
        method off_hand = c"getOffhandItem" c"()Lnet/minecraft/world/item/ItemStack;";
        method worn = c"getItemBySlot" c"(Lnet/minecraft/world/entity/EquipmentSlot;)Lnet/minecraft/world/item/ItemStack;";
        method glides = c"isFallFlying" c"()Z";
    }
    c"net/minecraft/world/entity/EquipmentSlot" {
        value head = c"HEAD" c"Lnet/minecraft/world/entity/EquipmentSlot;";
        value chest = c"CHEST" c"Lnet/minecraft/world/entity/EquipmentSlot;";
        value legs = c"LEGS" c"Lnet/minecraft/world/entity/EquipmentSlot;";
        value feet = c"FEET" c"Lnet/minecraft/world/entity/EquipmentSlot;";
    }
    c"net/minecraft/world/entity/item/ItemEntity" {
        method lying = c"getItem" c"()Lnet/minecraft/world/item/ItemStack;";
    }
    c"net/minecraft/world/entity/player/Player" {
        method profile = c"getGameProfile" c"()Lcom/mojang/authlib/GameProfile;";
    }
    c"net/minecraft/world/item/ItemStack" {
        method stack_item = c"getItem" c"()Lnet/minecraft/world/item/Item;";
        method shines = c"hasFoil" c"()Z";
    }
    c"net/minecraft/world/item/component/DyedItemColor" {
        class dyed;
        static_method color = c"getOrDefault" c"(Lnet/minecraft/world/item/ItemStack;I)I";
    }
    c"net/minecraft/core/registries/BuiltInRegistries" {
        value items = c"ITEM" c"Lnet/minecraft/core/DefaultedRegistry;";
        value kinds = c"ENTITY_TYPE" c"Lnet/minecraft/core/DefaultedRegistry;";
    }
    c"net/minecraft/core/Registry" {
        method registry_number = c"getId" c"(Ljava/lang/Object;)I";
        method registry_key = c"getKey" c"(Ljava/lang/Object;)Lnet/minecraft/resources/Identifier;";
    }
    c"net/minecraft/world/level/block/entity/BlockEntity" {
        method tile_at = c"getBlockPos" c"()Lnet/minecraft/core/BlockPos;";
    }
    c"net/minecraft/core/Vec3i" {
        method block_x = c"getX" c"()I";
        method block_y = c"getY" c"()I";
        method block_z = c"getZ" c"()I";
    }
    c"net/minecraft/world/level/block/entity/SignBlockEntity" {
        class sign;
        field front = c"frontText" c"Lnet/minecraft/world/level/block/entity/SignText;";
    }
    c"net/minecraft/world/level/block/entity/SignText" {
        method line_array = c"getMessages" c"(Z)[Lnet/minecraft/network/chat/Component;" [before V26_3];
        method line_list = c"getMessages" c"(Z)Ljava/util/List;" [since V26_3];
    }
    c"net/minecraft/client/gui/screens/ConnectScreen" {
        class connecting;
        static_method connect = c"startConnecting" c"(Lnet/minecraft/client/gui/screens/Screen;Lnet/minecraft/client/Minecraft;Lnet/minecraft/client/multiplayer/resolver/ServerAddress;Lnet/minecraft/client/multiplayer/ServerData;ZLnet/minecraft/client/multiplayer/TransferState;)V";
    }
    c"net/minecraft/client/multiplayer/resolver/ServerAddress" {
        class address;
        static_method parse = c"parseString" c"(Ljava/lang/String;)Lnet/minecraft/client/multiplayer/resolver/ServerAddress;";
    }
    c"net/minecraft/client/multiplayer/ServerData" {
        class server;
        method new_server = c"<init>" c"(Ljava/lang/String;Ljava/lang/String;Lnet/minecraft/client/multiplayer/ServerData$Type;)V";
    }
    c"net/minecraft/client/multiplayer/ServerData$Type" {
        value other = c"OTHER" c"Lnet/minecraft/client/multiplayer/ServerData$Type;";
    }
    c"net/minecraft/network/chat/Component" {
        method string = c"getString" c"()Ljava/lang/String;";
        method style = c"getStyle" c"()Lnet/minecraft/network/chat/Style;";
        method contents = c"getContents" c"()Lnet/minecraft/network/chat/ComponentContents;";
        method siblings = c"getSiblings" c"()Ljava/util/List;";
    }
    c"net/minecraft/network/chat/MutableComponent" {
        class text;
        static_method text_of = c"create" c"(Lnet/minecraft/network/chat/ComponentContents;)Lnet/minecraft/network/chat/MutableComponent;";
    }
    c"net/minecraft/network/chat/Style" {
        method over = c"applyTo" c"(Lnet/minecraft/network/chat/Style;)Lnet/minecraft/network/chat/Style;";
        method text_color = c"getColor" c"()Lnet/minecraft/network/chat/TextColor;";
        method bold = c"isBold" c"()Z";
        method italic = c"isItalic" c"()Z";
        method underlined = c"isUnderlined" c"()Z";
        method struck = c"isStrikethrough" c"()Z";
        method scrambled = c"isObfuscated" c"()Z";
    }
    c"net/minecraft/network/chat/TextColor" {
        method color_value = c"getValue" c"()I";
    }
    c"java/lang/Object" {
        method hash = c"hashCode" c"()I";
    }
    c"com/mojang/authlib/GameProfile" {
        method properties = c"properties" c"()Lcom/mojang/authlib/properties/PropertyMap;";
        method uuid = c"id" c"()Ljava/util/UUID;";
        method name = c"name" c"()Ljava/lang/String;";
    }
    c"com/mojang/authlib/properties/Property" {
        method value = c"value" c"()Ljava/lang/String;";
        method signature = c"signature" c"()Ljava/lang/String;";
    }
    c"com/google/common/collect/Multimap" {
        method of_name = c"get" c"(Ljava/lang/Object;)Ljava/util/Collection;";
    }
    c"com/google/common/collect/Iterables" {
        class iterables;
        static_method in_one = c"toArray" c"(Ljava/lang/Iterable;Ljava/lang/Class;)[Ljava/lang/Object;";
    }
    c"java/util/UUID" {
        method uuid_text = c"toString" c"()Ljava/lang/String;";
    }
    c"java/util/List" {
        method list_size = c"size" c"()I";
        method list_get = c"get" c"(I)Ljava/lang/Object;";
    }
    c"java/util/Collection" {
        method to_array = c"toArray" c"()[Ljava/lang/Object;";
    }
    c"java/util/Map" {
        method map_size = c"size" c"()I";
        method map_values = c"values" c"()Ljava/util/Collection;";
    }
}

/// What a film does without: players, who are written down by themselves; what nobody sees, or is not to be made anew from its place alone.
const NOTHING: [&[u8]; 18] = [
    b"area_effect_cloud",
    b"armor_stand",
    b"block_display",
    b"experience_orb",
    b"falling_block",
    b"fishing_bobber",
    b"glow_item_frame",
    b"interaction",
    b"item_display",
    b"item_frame",
    b"leash_knot",
    b"lightning_bolt",
    b"mannequin",
    b"marker",
    b"ominous_item_spawner",
    b"painting",
    b"player",
    b"text_display",
];
/// How far around the viewer signs are looked for (columns), and how many blocks with something in them are asked in one of those.
const SIGNS_AROUND: i32 = 4;
const MOST_TILES: i32 = 4096;
/// The numbers of the texts beside the screen (`Modern::texts`): the title, over and under the list, each line, what is at its right, and each row.
const TITLE: i32 = 0;
const HEADER: i32 = 1;
const FOOTER: i32 = 2;
const LINES: i32 = 10;
const NUMBERS: i32 = 30;
const ROWS: i32 = 100;
/// More pieces than this no text of a server has.
const MOST_PIECES: usize = 64;
const DEEPEST: usize = 8;
/// A buffer that has room for most columns at once (bytes).
const ROOM: i32 = 128 << 10;

#[derive(Debug)]
pub struct Modern {
    ids: Ids,
    /// What the game packs into, twice: as its own kind of buffer, and what is in that.
    buffer: Obj,
    bytes: Obj,
    /// What each text beside the screen was at last: a number that the game has for it, and how it is written.
    texts: HashMap<i32, (i32, Vec<u8>)>,
    /// The same on this side, and where each section ends in it.
    packed: Vec<u8>,
    ends: Vec<(u8, usize)>,
    /// Of each kind of thing, whether it is for a film, and whether an item lies there.
    kinds: RefCell<HashMap<i32, Option<bool>>>,
    /// All that was in the world when this round began.
    everything: Obj,
    /// The blocks with something in them of one column, how many of them were asked, and which column is next.
    tiles: Obj,
    asked: i32,
    column: i32,
    /// Everybody in the list of players when this round through it began, in its order, and what writes them there.
    everybody: Obj,
    tab: Obj,
}

fn global(env: &dyn Jni, local: Obj) -> Obj {
    super::ids::keep(env, local)
}

fn let_go(env: &dyn Jni, kept: &mut Obj) {
    let was = std::mem::replace(kept, Obj::NULL);
    if !was.is_null() {
        env.delete_global_ref(was);
    }
}

impl Modern {
    pub fn find(env: &dyn Jni) -> Modern {
        Modern::found_with(env, find_class)
    }

    fn found_with(env: &dyn Jni, find: Find) -> Modern {
        Modern {
            ids: Ids::find(env, find, &mut BindingReport::default()),
            buffer: Obj::NULL,
            bytes: Obj::NULL,
            texts: HashMap::new(),
            packed: Vec::new(),
            ends: Vec::new(),
            kinds: RefCell::new(HashMap::new()),
            everything: Obj::NULL,
            tiles: Obj::NULL,
            asked: 0,
            column: 0,
            everybody: Obj::NULL,
            tab: Obj::NULL,
        }
    }

    fn chunk(&self, env: &dyn Jni, world: Obj, (x, z): (i32, i32)) -> Obj {
        let d = &self.ids;
        let of = object(env, world, d.chunks, &[]);
        object(env, of, d.chunk, &[Arg::I(x), Arg::I(z), Arg::L(d.full), Arg::Z(false)])
    }

    /// Tells this section from what it was, without asking the game to pack it: by the numbers in which the game keeps its blocks. None where it
    /// does not say, as in one that is of a single block all through: that one is packed at once.
    fn glance(&self, env: &dyn Jni, section: Obj) -> Option<u64> {
        let d = &self.ids;
        if [d.states, d.data, d.storage].iter().any(|f| f.is_null()) || d.raw.is_null() {
            return None;
        }
        let mut at = section;
        for field in [d.states, d.data, d.storage] {
            let next = env.get_object_field(at, field);
            if at != section {
                env.delete_local_ref(at);
            }
            at = next;
            if at.is_null() {
                return None;
            }
        }
        let raw = object(env, at, d.raw, &[]);
        env.delete_local_ref(at);
        if raw.is_null() {
            return None;
        }
        let print = env.longs_print(raw);
        env.delete_local_ref(raw);
        print
    }

    /// The buffer, empty. No: there is none.
    fn has_buffer(&mut self, env: &dyn Jni) -> bool {
        let d = &self.ids;
        if self.buffer.is_null() {
            self.bytes = global(env, static_object(env, d.unpooled, d.new_bytes, &[Arg::I(ROOM)]));
            if self.bytes.is_null() || d.buffer.is_null() || d.new_buffer.is_null() {
                return false;
            }
            self.buffer = global(env, env.new_object(d.buffer, d.new_buffer, &[Arg::L(self.bytes)]));
        }
        let same = object(env, self.bytes, d.clear, &[]);
        env.delete_local_ref(same);
        !self.buffer.is_null() && !same.is_null()
    }

    /// A text with its colors, as the network has it; nothing where there is none, or it is too long. (The game could write it itself, but it
    /// takes half a millisecond for that until it has done it often. It is only read again when it is another one.)
    fn written(&mut self, env: &dyn Jni, which: i32, line: Obj) -> Vec<u8> {
        let d = &self.ids;
        let Some(hash) = (!line.is_null()).then(|| int(env, line, d.hash, &[])).flatten() else { return Vec::new() };
        if let Some((_, text)) = self.texts.get(&which).filter(|t| t.0 == hash) {
            return text.clone();
        }
        let mut pieces = Vec::new();
        self.take_apart(env, line, Obj::NULL, 0, &mut pieces);
        let mut now = nbt(&pieces);
        if now.len() > LONGEST_TEXT {
            now.clear();
        }
        self.texts.insert(which, (hash, now.clone()));
        now
    }

    /// What this text says itself, and then each that follows in it; `under`: how what it belongs to is written.
    fn take_apart(&self, env: &dyn Jni, line: Obj, under: Obj, depth: usize, pieces: &mut Vec<Piece>) {
        let d = &self.ids;
        if depth > DEEPEST || pieces.len() >= MOST_PIECES || env.push_local_frame(24) != 0 {
            jni_failed(env);
            return;
        }
        let mut style = object(env, line, d.style, &[]);
        if !under.is_null() {
            style = object(env, style, d.over, &[Arg::L(under)]);
        }
        let own = static_object(env, d.text, d.text_of, &[Arg::L(object(env, line, d.contents, &[]))]);
        let words = whole(text(env, object(env, own, d.string, &[])));
        if !words.is_empty() {
            pieces.push(Piece {
                words,
                color: int(env, object(env, style, d.text_color, &[]), d.color_value, &[]).map(|c| c as u32),
                how: [d.bold, d.italic, d.underlined, d.struck, d.scrambled].map(|is| yes(env, style, is)),
            });
        }
        let after = object(env, line, d.siblings, &[]);
        for i in 0..int(env, after, d.list_size, &[]).unwrap_or(0).min(MOST_PIECES as i32) {
            let next = object(env, after, d.list_get, &[Arg::I(i)]);
            self.take_apart(env, next, style, depth + 1, pieces);
            env.delete_local_ref(next);
        }
        jni_failed(env);
        env.pop_local_frame(Obj::NULL);
    }

    fn line(&mut self, env: &dyn Jni, at: i32, board: Obj, score: Obj, number: Obj) -> (Vec<u8>, Vec<u8>) {
        let d = self.ids;
        let team = object(env, board, d.team_of, &[Arg::L(object(env, score, d.score_owner, &[]))]);
        let name = object(env, score, d.score_name, &[]);
        let line = static_object(env, d.team, d.team_line, &[Arg::L(team), Arg::L(name)]);
        let right = object(env, score, d.score_number, &[Arg::L(number)]);
        (self.written(env, LINES + at, line), self.written(env, NUMBERS + at, right))
    }

    /// The registered name; without "minecraft:" where it is the game's own.
    fn name(&self, env: &dyn Jni, registry: Obj, thing: Obj) -> Vec<u8> {
        let key = object(env, registry, self.ids.registry_key, &[Arg::L(thing)]);
        let name = text(env, object(env, key, self.ids.identifier_text, &[]));
        name.strip_prefix(b"minecraft:").map(<[u8]>::to_vec).unwrap_or(name)
    }

    /// `worn`: it can be of leather that was dyed.
    fn item_of(&self, env: &dyn Jni, stack: Obj, worn: bool) -> Item {
        let d = &self.ids;
        let what = object(env, stack, d.stack_item, &[]);
        let number = if what.is_null() { None } else { int(env, d.items, d.registry_number, &[Arg::L(what)]) };
        let mut item = Item { id: number.unwrap_or(0), ..Item::default() };
        if item.id > 0 {
            item.shines = yes(env, stack, d.shines);
            if worn && !d.dyed.is_null() && !d.color.is_null() {
                let color = env.call_static_int_method(d.dyed, d.color, &[Arg::L(stack), Arg::I(0)]);
                item.color = (!jni_failed(env) && color != 0).then_some(color as u32 & 0xFF_FFFF);
            }
        }
        env.delete_local_ref(what);
        env.delete_local_ref(stack);
        item
    }

    fn sign(&self, env: &dyn Jni, tile: Obj) -> Option<([i32; 3], [Vec<u8>; 4])> {
        let d = &self.ids;
        let at = object(env, tile, d.tile_at, &[]);
        let at = [int(env, at, d.block_x, &[])?, int(env, at, d.block_y, &[])?, int(env, at, d.block_z, &[])?];
        let front = if d.front.is_null() { Obj::NULL } else { env.get_object_field(tile, d.front) };
        let list = object(env, front, d.line_list, &[Arg::Z(false)]);
        let array = object(env, front, d.line_array, &[Arg::Z(false)]);
        let count = if array.is_null() { int(env, list, d.list_size, &[])? } else { env.get_array_length(array) };
        let lines = [0, 1, 2, 3].map(|i| {
            if i >= count {
                return Vec::new();
            }
            let line = if array.is_null() {
                object(env, list, d.list_get, &[Arg::I(i)])
            } else {
                env.get_object_array_element(array, i)
            };
            let line = text(env, object(env, line, d.string, &[]));
            if line.len() > 200 { Vec::new() } else { line }
        });
        (!jni_failed(env)).then_some((at, lines))
    }
}

/// As the game's own list of servers does it: it leaves the world that it is in by itself.
pub fn join(env: &dyn Jni, mc: Obj, to: &str) -> bool {
    let d = Ids::find(env, find_class, &mut BindingReport::default());
    if [d.connecting, d.address, d.server].iter().any(|c| c.is_null())
        || [d.connect, d.parse, d.new_server].iter().any(|m| m.is_null())
    {
        jni_failed(env);
        return false;
    }
    let (name, to) = (env.new_string_utf(b"Vigil"), env.new_string_utf(to.as_bytes()));
    let address = static_object(env, d.address, d.parse, &[Arg::L(to)]);
    let server = env.new_object(d.server, d.new_server, &[Arg::L(name), Arg::L(to), Arg::L(d.other)]);
    if jni_failed(env) || address.is_null() || server.is_null() {
        return false;
    }
    // The old server hears that the player has gone. Without that a world of the player's own never ends, and the game waits for that.
    let world = env.get_object_field(mc, d.level);
    if !jni_failed(env) && !world.is_null() && !d.leave.is_null() && !d.goodbye.is_null() {
        env.call_void_method(world, d.leave, &[Arg::L(d.goodbye)]);
        jni_failed(env);
    }
    let none = Arg::L(Obj::NULL);
    let how = [none, Arg::L(mc), Arg::L(address), Arg::L(server), Arg::Z(false), none];
    env.call_static_void_method(d.connecting, d.connect, &how);
    !jni_failed(env)
}

impl Eyes for Modern {
    fn missing(&self) -> Option<&'static str> {
        let d = &self.ids;
        let methods = [
            (d.players, "players"),
            (d.list_size, "size"),
            (d.list_get, "get"),
            (d.entity_id, "getId"),
            (d.chunks, "getChunkSource"),
            (d.chunk, "getChunk"),
            (d.sections, "getSections"),
            (d.write, "write"),
            (d.new_bytes, "buffer"),
            (d.array, "array"),
            (d.low, "getMinSectionY"),
            (d.high, "getSectionsCount"),
        ];
        let fields =
            [(d.level.is_null(), "level"), (d.full.is_null(), "FULL"), (d.buffer.is_null(), "FriendlyByteBuf")];
        let methods = methods.iter().map(|m| (m.0.is_null(), m.1));
        methods.chain(fields).find(|m| m.0).map(|m| m.1)
    }

    fn world(&self, env: &dyn Jni, mc: Obj) -> Obj {
        env.get_object_field(mc, self.ids.level)
    }

    fn ground(&self, env: &dyn Jni, world: Obj) -> Ground {
        let d = &self.ids;
        let key = object(env, world, d.dimension, &[]);
        let of = object(env, key, d.identifier, &[]);
        let mut dimension = text(env, object(env, of, d.identifier_text, &[]));
        env.delete_local_ref(of);
        env.delete_local_ref(key);
        if dimension == b"minecraft:overworld" {
            dimension.clear();
        }
        Ground {
            low: int(env, world, d.low, &[]).unwrap_or(0).clamp(-128, 0),
            high: int(env, world, d.high, &[]).unwrap_or(0).clamp(0, crate::game::film_recorder::MOST_HIGH),
            dimension,
        }
    }

    fn players(&self, env: &dyn Jni, world: Obj) -> Obj {
        object(env, world, self.ids.players, &[])
    }
    fn count(&self, env: &dyn Jni, list: Obj) -> i32 {
        int(env, list, self.ids.list_size, &[]).unwrap_or(0)
    }
    fn at(&self, env: &dyn Jni, list: Obj, i: i32) -> Obj {
        object(env, list, self.ids.list_get, &[Arg::I(i)])
    }
    fn id(&self, env: &dyn Jni, e: Obj) -> i32 {
        int(env, e, self.ids.entity_id, &[]).unwrap_or(-1)
    }

    fn also(&self, env: &dyn Jni, e: Obj) -> u8 {
        let is = |m: Mid, flag: u8| if yes(env, e, m) { flag } else { 0 };
        is(self.ids.glides, GLIDES) | is(self.ids.swims, SWIMS)
    }

    fn item(&self, env: &dyn Jni, e: Obj, slot: usize) -> Item {
        let d = &self.ids;
        let worn = |slot: Obj| if slot.is_null() { Obj::NULL } else { object(env, e, d.worn, &[Arg::L(slot)]) };
        let stack = match slot {
            0 => object(env, e, d.held, &[]),
            1 => worn(d.feet),
            2 => worn(d.legs),
            3 => worn(d.chest),
            4 => worn(d.head),
            _ => object(env, e, d.off_hand, &[]),
        };
        self.item_of(env, stack, (1..=4).contains(&slot))
    }
    fn slots(&self) -> usize {
        6
    }

    fn skin(&self, env: &dyn Jni, e: Obj) -> Option<(Vec<u8>, Vec<u8>)> {
        let d = &self.ids;
        let properties = object(env, object(env, e, d.profile, &[]), d.properties, &[]);
        let name = env.new_string_utf(b"textures");
        if jni_failed(env) || name.is_null() {
            return None;
        }
        let all = object(env, object(env, properties, d.of_name, &[Arg::L(name)]), d.to_array, &[]);
        if all.is_null() || env.get_array_length(all) < 1 {
            return None;
        }
        let one = env.get_object_array_element(all, 0);
        let part = |m: Mid| Some(object(env, one, m, &[])).filter(|t| !t.is_null()).map(|t| text(env, t));
        // (Without a signature the game would not show it.)
        let (value, signature) = (part(d.value)?, part(d.signature)?);
        (value.len() < 32_000 && signature.len() < 4000).then_some((value, signature))
    }

    fn column(
        &mut self,
        env: &dyn Jni,
        world: Obj,
        at: (i32, i32),
        which: u64,
        glances: &mut Glances,
        part: &mut dyn FnMut(u8, Part<'_>),
    ) {
        let chunk = self.chunk(env, world, at);
        let all = object(env, chunk, self.ids.sections, &[]);
        if all.is_null() || !self.has_buffer(env) {
            return;
        }
        let d = &self.ids;
        self.ends.clear();
        for y in (0..env.get_array_length(all).min(64)).filter(|y| which >> y & 1 == 1) {
            let section = env.get_object_array_element(all, y);
            if jni_failed(env) || section.is_null() {
                continue;
            }
            if !glances.is_new((at.0, at.1, y as u8), self.glance(env, section)) {
                env.delete_local_ref(section);
                continue;
            }
            env.call_void_method(section, d.write, &[Arg::L(self.buffer)]);
            let Some(end) = (!jni_failed(env)).then(|| int(env, self.bytes, d.written, &[])).flatten() else { return };
            self.ends.push((y as u8, end as usize));
            env.delete_local_ref(section);
        }
        let Some(&(_, end)) = self.ends.last() else { return };
        let array = object(env, self.bytes, d.array, &[]);
        self.packed.resize(end.max(self.packed.len()), 0);
        if array.is_null() || !env.get_bytes(array, &mut self.packed[..end]) {
            return;
        }
        let mut from = 0;
        for &(y, to) in &self.ends {
            if let Some(bytes) = self.packed.get(from..to) {
                part(y, Part::Packed(bytes));
            }
            from = to;
        }
    }

    fn things(&mut self, env: &dyn Jni, world: Obj, anew: bool) -> i32 {
        let d = &self.ids;
        if anew || self.everything.is_null() {
            let_go(env, &mut self.everything);
            let all = object(env, world, d.everything, &[]);
            if all.is_null() || d.entity.is_null() {
                return 0;
            }
            self.everything = global(env, static_object(env, d.iterables, d.in_one, &[Arg::L(all), Arg::L(d.entity)]));
            env.delete_local_ref(all);
        }
        if self.everything.is_null() { 0 } else { env.get_array_length(self.everything) }
    }
    fn thing(&self, env: &dyn Jni, i: i32) -> Obj {
        env.get_object_array_element(self.everything, i)
    }

    fn what(&mut self, env: &dyn Jni, e: Obj) -> Option<Thing> {
        let d = &self.ids;
        let kind = object(env, e, d.kind, &[]);
        let number = if kind.is_null() { None } else { int(env, d.kinds, d.registry_number, &[Arg::L(kind)]) }?;
        let lies = *self.kinds.borrow_mut().entry(number).or_insert_with(|| {
            let name = self.name(env, d.kinds, kind);
            (!NOTHING.contains(&&name[..])).then(|| name == b"item")
        });
        env.delete_local_ref(kind);
        let item = if lies? { self.item_of(env, object(env, e, d.lying, &[]), false) } else { Item::default() };
        Some(Thing { kind: u8::try_from(number).ok()?, item })
    }

    fn stands(&self, env: &dyn Jni, e: Obj) -> Option<([f64; 3], f32)> {
        let d = &self.ids;
        if [d.position, d.x, d.y, d.z].iter().any(|f| f.is_null()) || yes(env, e, d.removed) {
            return None;
        }
        let at = env.get_object_field(e, d.position);
        if jni_failed(env) || at.is_null() {
            return None;
        }
        let pos = [d.x, d.y, d.z].map(|f| env.get_double_field(at, f));
        env.delete_local_ref(at);
        Some((pos, float(env, e, d.y_rot, &[]).unwrap_or(0.0)))
    }

    fn next_sign(&mut self, env: &dyn Jni, world: Obj, near: (i32, i32)) -> Step {
        let d = &self.ids;
        if d.sign.is_null() || d.tiles.is_null() || d.to_array.is_null() {
            return Step::Nothing;
        }
        let count = if self.tiles.is_null() { 0 } else { env.get_array_length(self.tiles).min(MOST_TILES) };
        if self.asked < count {
            // (Most are chests and the like: past many of them at once.)
            for _ in 0..TILES_A_STEP.min(count - self.asked) {
                let tile = env.get_object_array_element(self.tiles, self.asked);
                self.asked += 1;
                if jni_failed(env) || tile.is_null() {
                    break;
                }
                if env.is_instance_of(tile, d.sign) {
                    return self.sign(env, tile).map_or(Step::Other, |(at, lines)| Step::Sign(at, lines));
                }
                env.delete_local_ref(tile);
            }
            return Step::Other;
        }
        let side = SIGNS_AROUND * 2 + 1;
        let (x, z) = (self.column % side - SIGNS_AROUND, self.column / side - SIGNS_AROUND);
        self.column = (self.column + 1) % (side * side);
        let all = object(env, self.chunk(env, world, (near.0 + x, near.1 + z)), self.ids.tiles, &[]);
        let_go(env, &mut self.tiles);
        self.asked = 0;
        let d = &self.ids;
        if int(env, all, d.map_size, &[]).unwrap_or(0) > 0 {
            self.tiles = global(env, object(env, object(env, all, d.map_values, &[]), d.to_array, &[]));
        }
        Step::Other
    }

    fn board(&mut self, env: &dyn Jni, mc: Obj) -> Option<Board> {
        let d = self.ids;
        let board = object(env, object(env, mc, d.connection, &[]), d.scoreboard, &[]);
        if board.is_null() || d.sidebar.is_null() {
            return None;
        }
        let shown = object(env, board, d.displayed, &[Arg::L(d.sidebar)]);
        if shown.is_null() {
            return Some(Board::default());
        }
        let title = self.written(env, TITLE, object(env, shown, d.title, &[]));
        let number = object(env, shown, d.number_format, &[Arg::L(d.usual_number)]);
        let scores = object(env, object(env, board, d.scores, &[Arg::L(shown)]), d.to_array, &[]);
        // The fifteen highest, equal ones by name, without the hidden ones.
        let mut all: Vec<(i32, String, i32)> = Vec::new();
        for i in 0..if scores.is_null() { 0 } else { env.get_array_length(scores).min(256) } {
            let score = env.get_object_array_element(scores, i);
            let owner = object(env, score, d.score_owner, &[]);
            let name = String::from_utf8_lossy(&text(env, owner)).to_lowercase();
            if let Some(value) = int(env, score, d.score, &[]).filter(|_| !owner.is_null() && !name.starts_with('#')) {
                all.push((value.saturating_neg(), name, i));
            }
            env.delete_local_ref(owner);
            env.delete_local_ref(score);
        }
        all.sort();
        all.truncate(15);
        let mut lines = Vec::new();
        for (at, (_, _, i)) in (0..).zip(all) {
            if env.push_local_frame(16) != 0 {
                return None;
            }
            lines.push(self.line(env, at, board, env.get_object_array_element(scores, i), number));
            jni_failed(env);
            env.pop_local_frame(Obj::NULL);
        }
        Some(Board { title, lines })
    }

    fn list(&mut self, env: &dyn Jni, mc: Obj) -> Option<List> {
        let_go(env, &mut self.everybody);
        let_go(env, &mut self.tab);
        let d = self.ids;
        let field = |of: Obj, f: Fid| if of.is_null() || f.is_null() { Obj::NULL } else { env.get_object_field(of, f) };
        let gui = field(mc, d.gui);
        let tab = if d.hud.is_null() {
            object(env, gui, d.tab_list, &[])
        } else {
            object(env, field(gui, d.hud), d.hud_tab_list, &[])
        };
        let all = object(env, object(env, tab, d.in_order, &[]), d.to_array, &[]);
        if all.is_null() {
            return None;
        }
        let (header, footer) =
            (self.written(env, HEADER, field(tab, d.header)), self.written(env, FOOTER, field(tab, d.footer)));
        let count = env.get_array_length(all);
        (self.everybody, self.tab) = (global(env, all), global(env, tab));
        Some(List { header, footer, count })
    }

    fn row(&mut self, env: &dyn Jni, i: i32) -> Option<(Row, Vec<u8>)> {
        if self.everybody.is_null() {
            return None;
        }
        let d = self.ids;
        let one = env.get_object_array_element(self.everybody, i);
        let profile = object(env, one, d.listed_profile, &[]);
        let uuid = text(env, object(env, object(env, profile, d.uuid, &[]), d.uuid_text, &[]));
        if uuid.is_empty() {
            return None;
        }
        let name = text(env, object(env, profile, d.name, &[]));
        let shown = self.written(env, ROWS + i, object(env, self.tab, d.listed_as, &[Arg::L(one)]));
        let ping = int(env, one, d.ping, &[]).unwrap_or(0);
        Some((Row { uuid, name, shown, ping }, Vec::new()))
    }

    fn release(&mut self, env: &dyn Jni) {
        let kept = [&mut self.everybody, &mut self.tab];
        for kept in kept.into_iter().chain([&mut self.buffer, &mut self.bytes, &mut self.everything, &mut self.tiles]) {
            let_go(env, kept);
        }
        (self.asked, self.column) = (0, 0);
        self.texts.clear();
    }
}

/// The states of the blocks in a section that the game packed: how many are no air, and how many are liquid (since 26.1), how many bits each
/// has, the states that occur (up to 8 bits), and the blocks. What follows, the biomes, is left out.
pub fn blocks(bytes: &[u8]) -> Option<Section> {
    blocks_of(bytes, if crate::names::game() >= vigil_detection::rules::Game::V26_1_2 { 4 } else { 2 })
}

pub fn blocks_of(bytes: &[u8], counts: usize) -> Option<Section> {
    let mut rest = bytes.get(counts..)?;
    let mut number = || -> Option<u32> {
        let mut n = 0;
        for shift in (0..35).step_by(7) {
            let (&b, after) = rest.split_first()?;
            rest = after;
            n |= u32::from(b & 127) << shift;
            if b < 128 {
                return Some(n);
            }
        }
        None
    };
    let bits = number()? as usize;
    let mut states = Vec::new();
    match bits {
        0 => return Some([u16::try_from(number()?).ok()?; 4096]),
        1..=8 => {
            for _ in 0..number()?.min(256) {
                states.push(u16::try_from(number()?).ok()?);
            }
        }
        9..=16 => {}
        _ => return None,
    }
    let (in_one, mask) = (64 / bits, (1u64 << bits) - 1);
    let mut section = [0; 4096];
    for (to, from) in section.chunks_mut(in_one).zip(rest.chunks_exact(8)) {
        let mut all = from.iter().fold(0, |n, b| n << 8 | u64::from(*b));
        for block in to {
            let n = (all & mask) as u16;
            *block = if bits > 8 { n } else { *states.get(usize::from(n))? };
            all >>= bits;
        }
    }
    (rest.len() >= 4096usize.div_ceil(in_one) * 8).then_some(section)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packed_section() {
        assert_eq!(blocks_of(&[16, 0, 0, 0, 0, 0xAC, 2, 0, 1], 4), Some([300; 4096]), "all the same");
        // Four bits each, three states: the second block is the third of them.
        let mut few = vec![16, 0, 4, 3, 0, 0xAC, 2, 7];
        few.extend([0, 0, 0, 0, 0, 0, 0, 0x21]);
        few.extend([0u8; 255 * 8]);
        let read = blocks_of(&few, 2).unwrap();
        assert_eq!((read[0], read[1], read[2], read[4095]), (300, 7, 0, 0));
        assert_eq!(blocks_of(&few[..few.len() - 1], 2), None, "cut off");
        // Sixteen bits each: the states themselves, the first in the last two bytes of eight.
        let mut many = vec![0, 0, 0, 0, 16];
        for four in 0..1024u16 {
            many.extend((0..4).rev().flat_map(|i| (four * 4 + i + 20_000).to_be_bytes()));
        }
        let read = blocks_of(&many, 4).unwrap();
        assert!((0..4096).all(|i| read[i] == i as u16 + 20_000));
        assert_eq!(blocks_of(&[], 4), None);
    }
}
