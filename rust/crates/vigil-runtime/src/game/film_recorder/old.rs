//! What a film needs of 1.8.9, asked through JNI.

use super::super::class_finder::find_class;
use super::super::sampler::global_class;
use super::{Eyes, Glances, Ground, Part, Step, TILES_A_STEP};
use std::ffi::CStr;
use vigil_formats::film::{Item, Section, Thing};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Obj, jni_failed, jstring_to_utf8};

/// Players in the game's list of entities, and what is not worth it: experience, and stands, of which floating texts are made.
const NOTHING: [i32; 3] = [0, 2, 30];
const DROPPED: u8 = 1;

#[derive(Debug, Default)]
struct Ids {
    world: Fid,
    players: Fid,
    entity_id: Fid,
    chunk: Mid,
    chunk_empty: Mid,
    sections: Fid,
    blocks: Fid,
    worn: Mid,
    item: Obj,
    stack_item: Mid,
    item_id: Mid,
    damage: Mid,
    enchanted: Mid,
    armor: Obj,
    color: Mid,
    size: Mid,
    get: Mid,
    profile: Mid,
    properties: Mid,
    of_name: Mid,
    to_array: Mid,
    value: Mid,
    signature: Mid,
    everything: Fid,
    place: [Fid; 3],
    yaw: Fid,
    list: Obj,
    kind: Mid,
    dropped: Mid,
    tiles: Fid,
    sign: Obj,
    sign_text: Fid,
    tile_at: Fid,
    block_at: [Mid; 3],
    formatted: Mid,
    provider: Fid,
    dimension: Mid,
}

/// Looks a member up in a class of the game; nothing where it is not there.
fn asked<T: Default>(env: &dyn Jni, class: &CStr, ask: impl FnOnce(Obj) -> T) -> T {
    let of = find_class(env, class);
    if jni_failed(env) || of.is_null() {
        return T::default();
    }
    let found = ask(of);
    env.delete_local_ref(of);
    if jni_failed(env) { T::default() } else { found }
}

#[derive(Debug)]
pub struct Old {
    ids: Ids,
    /// The game's list of entities in this tick, and which of the blocks with something in them is next.
    list: Obj,
    next_tile: i32,
}

impl Ids {
    fn find(env: &dyn Jni) -> Ids {
        let field = |class, name, kind| asked(env, class, |of| env.get_field_id(of, name, kind));
        let method = |class, name, kind| asked(env, class, |of| env.get_method_id(of, name, kind));
        const WORLD: &CStr = c"net/minecraft/world/World";
        const CHUNK: &CStr = c"net/minecraft/world/chunk/Chunk";
        const STACK: &CStr = c"net/minecraft/item/ItemStack";
        const PROPERTY: &CStr = c"com/mojang/authlib/properties/Property";
        const ENTITY: &CStr = c"net/minecraft/entity/Entity";
        const SIGN: &CStr = c"net/minecraft/tileentity/TileEntitySign";
        let list = global_class(env, c"net/minecraft/entity/EntityList");
        let kind = if list.is_null() {
            Mid::default()
        } else {
            env.get_static_method_id(list, c"getEntityID", c"(Lnet/minecraft/entity/Entity;)I")
        };
        let kind = if jni_failed(env) { Mid::default() } else { kind };
        let item = global_class(env, c"net/minecraft/item/Item");
        let item_id = if item.is_null() {
            Mid::default()
        } else {
            env.get_static_method_id(item, c"getIdFromItem", c"(Lnet/minecraft/item/Item;)I")
        };
        Ids {
            world: field(
                c"net/minecraft/client/Minecraft",
                c"theWorld",
                c"Lnet/minecraft/client/multiplayer/WorldClient;",
            ),
            players: field(WORLD, c"playerEntities", c"Ljava/util/List;"),
            entity_id: field(ENTITY, c"entityId", c"I"),
            chunk: method(WORLD, c"getChunkFromChunkCoords", c"(II)Lnet/minecraft/world/chunk/Chunk;"),
            chunk_empty: method(CHUNK, c"isEmpty", c"()Z"),
            sections: field(CHUNK, c"storageArrays", c"[Lnet/minecraft/world/chunk/storage/ExtendedBlockStorage;"),
            blocks: field(c"net/minecraft/world/chunk/storage/ExtendedBlockStorage", c"data", c"[C"),
            worn: method(
                c"net/minecraft/entity/EntityLivingBase",
                c"getEquipmentInSlot",
                c"(I)Lnet/minecraft/item/ItemStack;",
            ),
            item,
            stack_item: method(STACK, c"getItem", c"()Lnet/minecraft/item/Item;"),
            item_id: if jni_failed(env) { Mid::default() } else { item_id },
            damage: method(STACK, c"getItemDamage", c"()I"),
            enchanted: method(STACK, c"isItemEnchanted", c"()Z"),
            armor: global_class(env, c"net/minecraft/item/ItemArmor"),
            color: method(c"net/minecraft/item/ItemArmor", c"getColor", c"(Lnet/minecraft/item/ItemStack;)I"),
            size: method(c"java/util/List", c"size", c"()I"),
            get: method(c"java/util/List", c"get", c"(I)Ljava/lang/Object;"),
            profile: method(
                c"net/minecraft/entity/player/EntityPlayer",
                c"getGameProfile",
                c"()Lcom/mojang/authlib/GameProfile;",
            ),
            properties: method(
                c"com/mojang/authlib/GameProfile",
                c"getProperties",
                c"()Lcom/mojang/authlib/properties/PropertyMap;",
            ),
            of_name: method(
                c"com/mojang/authlib/properties/PropertyMap",
                c"get",
                c"(Ljava/lang/Object;)Ljava/util/Collection;",
            ),
            to_array: method(c"java/util/Collection", c"toArray", c"()[Ljava/lang/Object;"),
            value: method(PROPERTY, c"getValue", c"()Ljava/lang/String;"),
            signature: method(PROPERTY, c"getSignature", c"()Ljava/lang/String;"),
            everything: field(WORLD, c"loadedEntityList", c"Ljava/util/List;"),
            place: [c"posX", c"posY", c"posZ"].map(|name| field(ENTITY, name, c"D")),
            yaw: field(ENTITY, c"rotationYaw", c"F"),
            list,
            kind,
            dropped: method(
                c"net/minecraft/entity/item/EntityItem",
                c"getEntityItem",
                c"()Lnet/minecraft/item/ItemStack;",
            ),
            tiles: field(WORLD, c"loadedTileEntityList", c"Ljava/util/List;"),
            sign: global_class(env, SIGN),
            sign_text: field(SIGN, c"signText", c"[Lnet/minecraft/util/IChatComponent;"),
            tile_at: field(c"net/minecraft/tileentity/TileEntity", c"pos", c"Lnet/minecraft/util/BlockPos;"),
            block_at: [c"getX", c"getY", c"getZ"].map(|name| method(c"net/minecraft/util/BlockPos", name, c"()I")),
            provider: field(WORLD, c"provider", c"Lnet/minecraft/world/WorldProvider;"),
            dimension: method(c"net/minecraft/world/WorldProvider", c"getDimensionId", c"()I"),
            formatted: method(c"net/minecraft/util/IChatComponent", c"getFormattedText", c"()Ljava/lang/String;"),
        }
    }

    /// Without one of these there is nothing to watch.
    fn missing(&self) -> Option<&'static str> {
        let fields = [
            (self.world, "theWorld"),
            (self.players, "playerEntities"),
            (self.entity_id, "entityId"),
            (self.sections, "storageArrays"),
            (self.blocks, "data"),
        ];
        let methods = [
            (self.chunk, "getChunkFromChunkCoords"),
            (self.chunk_empty, "isEmpty"),
            (self.get, "get"),
            (self.size, "size"),
        ];
        let fields = fields.iter().filter(|f| f.0.is_null()).map(|f| f.1);
        fields.chain(methods.iter().filter(|m| m.0.is_null()).map(|m| m.1)).next()
    }

    fn item(&self, env: &dyn Jni, player: Obj, slot: usize) -> Item {
        if self.worn.is_null() {
            return Item::default();
        }
        self.item_of(env, env.call_object_method(player, self.worn, &[Arg::I(slot as i32)]))
    }

    fn item_of(&self, env: &dyn Jni, stack: Obj) -> Item {
        if self.item.is_null() || self.stack_item.is_null() || self.item_id.is_null() {
            return Item::default();
        }
        if jni_failed(env) || stack.is_null() {
            return Item::default();
        }
        let what = env.call_object_method(stack, self.stack_item, &[]);
        let mut item = Item::default();
        if !jni_failed(env) && !what.is_null() {
            item.id = env.call_static_int_method(self.item, self.item_id, &[Arg::L(what)]);
            if !self.damage.is_null() {
                item.data = env.call_int_method(stack, self.damage, &[]);
            }
            if !self.enchanted.is_null() {
                item.shines = env.call_boolean_method(stack, self.enchanted, &[]);
            }
            // Leather: 298 to 301. The game says -1 of what has no colour.
            if (298..=301).contains(&item.id)
                && !self.color.is_null()
                && !self.armor.is_null()
                && env.is_instance_of(what, self.armor)
            {
                item.color = u32::try_from(env.call_int_method(what, self.color, &[Arg::L(stack)])).ok();
            }
        }
        jni_failed(env);
        env.delete_local_ref(what);
        env.delete_local_ref(stack);
        item
    }

    /// Where a sign is, and what it says.
    fn sign(&self, env: &dyn Jni, tile: Obj) -> Option<([i32; 3], [Vec<u8>; 4])> {
        if self.formatted.is_null() || self.block_at.iter().any(|m| m.is_null()) {
            return None;
        }
        let there = |o: Obj| (!jni_failed(env) && !o.is_null()).then_some(o);
        let at = there(env.get_object_field(tile, self.tile_at))?;
        let at = self.block_at.map(|m| env.call_int_method(at, m, &[]));
        let all = there(env.get_object_field(tile, self.sign_text))?;
        if jni_failed(env) || env.get_array_length(all) < 4 {
            return None;
        }
        let lines = [0, 1, 2, 3].map(|i| {
            let line = there(env.get_object_array_element(all, i))?;
            let mut text = jstring_to_utf8(env, there(env.call_object_method(line, self.formatted, &[]))?);
            text.truncate(if text.len() > 200 { 0 } else { 200 });
            Some(text)
        });
        Some((at, lines.map(Option::unwrap_or_default)))
    }

    /// Mojang's text about the skin, and its signature.
    fn skin(&self, env: &dyn Jni, player: Obj) -> Option<(Vec<u8>, Vec<u8>)> {
        let needed = [self.profile, self.properties, self.of_name, self.to_array, self.value, self.signature];
        if needed.iter().any(|m| m.is_null()) {
            return None;
        }
        let there = |o: Obj| (!jni_failed(env) && !o.is_null()).then_some(o);
        let profile = there(env.call_object_method(player, self.profile, &[]))?;
        let properties = there(env.call_object_method(profile, self.properties, &[]))?;
        let name = there(env.new_string_utf(b"textures"))?;
        let all = there(env.call_object_method(properties, self.of_name, &[Arg::L(name)]))?;
        let all = there(env.call_object_method(all, self.to_array, &[]))?;
        if env.get_array_length(all) < 1 {
            return None;
        }
        let one = there(env.get_object_array_element(all, 0))?;
        let text = |m| there(env.call_object_method(one, m, &[])).map(|t| jstring_to_utf8(env, t));
        // (Without a signature the game would not show it.)
        let (value, signature) = (text(self.value)?, text(self.signature)?);
        (value.len() < 32_000 && signature.len() < 4000).then_some((value, signature))
    }

    fn can_see_things(&self) -> bool {
        !(self.everything.is_null()
            || self.list.is_null()
            || self.kind.is_null()
            || self.place.iter().any(|f| f.is_null()))
    }

    fn can_see_signs(&self) -> bool {
        !(self.tiles.is_null() || self.sign.is_null() || self.sign_text.is_null() || self.tile_at.is_null())
    }
}

impl Old {
    pub fn find(env: &dyn Jni) -> Old {
        Old { ids: Ids::find(env), list: Obj::NULL, next_tile: 0 }
    }
}

impl Eyes for Old {
    fn missing(&self) -> Option<&'static str> {
        self.ids.missing()
    }
    fn world(&self, env: &dyn Jni, mc: Obj) -> Obj {
        env.get_object_field(mc, self.ids.world)
    }

    fn ground(&self, env: &dyn Jni, world: Obj) -> Ground {
        let ids = &self.ids;
        let mut number = 0;
        if !ids.provider.is_null() && !ids.dimension.is_null() {
            let provider = env.get_object_field(world, ids.provider);
            if !provider.is_null() {
                number = env.call_int_method(provider, ids.dimension, &[]);
                env.delete_local_ref(provider);
            }
            jni_failed(env);
        }
        let dimension = match number {
            -1 => b"minecraft:the_nether".to_vec(),
            1 => b"minecraft:the_end".to_vec(),
            _ => Vec::new(),
        };
        Ground { low: 0, high: 16, dimension }
    }

    fn players(&self, env: &dyn Jni, world: Obj) -> Obj {
        env.get_object_field(world, self.ids.players)
    }
    fn count(&self, env: &dyn Jni, list: Obj) -> i32 {
        env.call_int_method(list, self.ids.size, &[])
    }
    fn at(&self, env: &dyn Jni, list: Obj, i: i32) -> Obj {
        env.call_object_method(list, self.ids.get, &[Arg::I(i)])
    }
    fn id(&self, env: &dyn Jni, e: Obj) -> i32 {
        env.get_int_field(e, self.ids.entity_id)
    }
    fn item(&self, env: &dyn Jni, e: Obj, slot: usize) -> Item {
        self.ids.item(env, e, slot)
    }
    fn slots(&self) -> usize {
        5
    }
    fn skin(&self, env: &dyn Jni, e: Obj) -> Option<(Vec<u8>, Vec<u8>)> {
        self.ids.skin(env, e)
    }

    fn column(
        &mut self,
        env: &dyn Jni,
        world: Obj,
        at: (i32, i32),
        which: u64,
        _: &mut Glances,
        part: &mut dyn FnMut(u8, Part<'_>),
    ) {
        let ids = &self.ids;
        let chunk = env.call_object_method(world, ids.chunk, &[Arg::I(at.0), Arg::I(at.1)]);
        // (Where the server has sent nothing, the game has a column that says it is empty.)
        if jni_failed(env) || chunk.is_null() || env.call_boolean_method(chunk, ids.chunk_empty, &[]) {
            return;
        }
        let all = env.get_object_field(chunk, ids.sections);
        let count = if all.is_null() { 0 } else { env.get_array_length(all).min(16) };
        for y in (0..count).filter(|y| which >> y & 1 == 1) {
            let section = env.get_object_array_element(all, y);
            let blocks = if section.is_null() { Obj::NULL } else { env.get_object_field(section, ids.blocks) };
            let mut now: Section = [0; 4096];
            if jni_failed(env) || !section.is_null() && !env.get_chars(blocks, &mut now) {
                break;
            }
            part(y as u8, Part::Blocks(&now));
        }
    }

    fn things(&mut self, env: &dyn Jni, world: Obj, _anew: bool) -> i32 {
        if !self.ids.can_see_things() {
            return 0;
        }
        self.list = env.get_object_field(world, self.ids.everything);
        if self.list.is_null() { 0 } else { self.count(env, self.list) }
    }
    fn thing(&self, env: &dyn Jni, i: i32) -> Obj {
        self.at(env, self.list, i)
    }

    fn what(&mut self, env: &dyn Jni, e: Obj) -> Option<Thing> {
        let ids = &self.ids;
        let kind = env.call_static_int_method(ids.list, ids.kind, &[Arg::L(e)]);
        if jni_failed(env) || NOTHING.contains(&kind) {
            return None;
        }
        let kind = u8::try_from(kind).ok()?;
        let lies = kind == DROPPED && !ids.dropped.is_null();
        let item = if lies { ids.item_of(env, env.call_object_method(e, ids.dropped, &[])) } else { Item::default() };
        Some(Thing { kind, item })
    }

    fn stands(&self, env: &dyn Jni, e: Obj) -> Option<([f64; 3], f32)> {
        let yaw = if self.ids.yaw.is_null() { 0.0 } else { env.get_float_field(e, self.ids.yaw) };
        Some((self.ids.place.map(|f| env.get_double_field(e, f)), yaw))
    }

    fn next_sign(&mut self, env: &dyn Jni, world: Obj, _near: (i32, i32)) -> Step {
        let ids = &self.ids;
        if !ids.can_see_signs() {
            return Step::Nothing;
        }
        let list = env.get_object_field(world, ids.tiles);
        let count = if list.is_null() { 0 } else { self.count(env, list) };
        if jni_failed(env) || count < 1 {
            return Step::Nothing;
        }
        // (Most are chests and the like: past many of them at once.)
        for _ in 0..TILES_A_STEP.min(count) {
            self.next_tile = (self.next_tile + 1) % count;
            let tile = self.at(env, list, self.next_tile);
            if jni_failed(env) || tile.is_null() {
                break;
            }
            if env.is_instance_of(tile, ids.sign) {
                return ids.sign(env, tile).map_or(Step::Other, |(at, lines)| Step::Sign(at, lines));
            }
            env.delete_local_ref(tile);
        }
        Step::Other
    }
}
