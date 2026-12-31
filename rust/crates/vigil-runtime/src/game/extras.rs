//! What a recording of Minecraft 1.8.9 holds beside what the checks know, as `modern/extras.rs` does for newer versions: what is worn, and what
//! flies about. Items have their numbers for a name. It is read only while something is recorded; the potions also when somebody may have
//! thrown one (`throws.rs`).

use super::class_finder::find_class;
use super::sampler::global_class;
use std::collections::HashMap;
use std::ffi::CStr;
use vigil_formats::trace::{Look, More, Thing, WorldFrame};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Obj, jni_failed};

/// What can push or hurt somebody, by the names that newer versions have for it.
const KINDS: [(&CStr, &str); 14] = [
    (c"net/minecraft/entity/projectile/EntityFishHook", "fishing_bobber"),
    (c"net/minecraft/entity/projectile/EntitySnowball", "snowball"),
    (c"net/minecraft/entity/projectile/EntityEgg", "egg"),
    (c"net/minecraft/entity/projectile/EntityPotion", "potion"),
    (c"net/minecraft/entity/projectile/EntityArrow", "arrow"),
    (c"net/minecraft/entity/projectile/EntityLargeFireball", "fireball"),
    (c"net/minecraft/entity/projectile/EntitySmallFireball", "small_fireball"),
    (c"net/minecraft/entity/projectile/EntityWitherSkull", "wither_skull"),
    (c"net/minecraft/entity/item/EntityEnderPearl", "ender_pearl"),
    (c"net/minecraft/entity/item/EntityEnderEye", "eye_of_ender"),
    (c"net/minecraft/entity/item/EntityExpBottle", "experience_bottle"),
    (c"net/minecraft/entity/item/EntityFireworkRocket", "firework_rocket"),
    (c"net/minecraft/entity/item/EntityTNTPrimed", "tnt"),
    (c"net/minecraft/entity/item/EntityEnderCrystal", "end_crystal"),
];
/// Farther away nothing matters to a fight that the user sees (blocks).
const NEAR: f64 = 64.0;
/// So many are looked at, and so many written down.
const MOST_THINGS: i32 = 2000;
const MOST_RECORDED: usize = 64;
/// The slots of what is worn, from the head to the feet.
const WORN: [i32; 4] = [4, 3, 2, 1];

#[derive(Debug, Default)]
struct Ids {
    kinds: Vec<(Obj, &'static str)>,
    item: Obj,
    world: Fid,
    players: Fid,
    everything: Fid,
    entity_id: Fid,
    place: [Fid; 3],
    worn: Mid,
    stack_item: Mid,
    item_id: Mid,
    size: Mid,
    get: Mid,
}

fn field(env: &dyn Jni, class: &CStr, name: &CStr, kind: &CStr) -> Fid {
    let of = find_class(env, class);
    if jni_failed(env) || of.is_null() {
        return Fid::default();
    }
    let id = env.get_field_id(of, name, kind);
    env.delete_local_ref(of);
    if jni_failed(env) { Fid::default() } else { id }
}

fn method(env: &dyn Jni, class: &CStr, name: &CStr, kind: &CStr) -> Mid {
    let of = find_class(env, class);
    if jni_failed(env) || of.is_null() {
        return Mid::default();
    }
    let id = env.get_method_id(of, name, kind);
    env.delete_local_ref(of);
    if jni_failed(env) { Mid::default() } else { id }
}

impl Ids {
    fn find(env: &dyn Jni) -> Ids {
        const ENTITY: &CStr = c"net/minecraft/entity/Entity";
        const WORLD: &CStr = c"net/minecraft/world/World";
        let item = global_class(env, c"net/minecraft/item/Item");
        let item_id = if item.is_null() {
            Mid::default()
        } else {
            env.get_static_method_id(item, c"getIdFromItem", c"(Lnet/minecraft/item/Item;)I")
        };
        let item_id = if jni_failed(env) { Mid::default() } else { item_id };
        let living = c"net/minecraft/entity/EntityLivingBase";
        Ids {
            kinds: KINDS
                .iter()
                .map(|(class, kind)| (global_class(env, class), *kind))
                .filter(|k| !k.0.is_null())
                .collect(),
            item,
            world: field(
                env,
                c"net/minecraft/client/Minecraft",
                c"theWorld",
                c"Lnet/minecraft/client/multiplayer/WorldClient;",
            ),
            players: field(env, WORLD, c"playerEntities", c"Ljava/util/List;"),
            everything: field(env, WORLD, c"loadedEntityList", c"Ljava/util/List;"),
            entity_id: field(env, ENTITY, c"entityId", c"I"),
            place: [c"posX", c"posY", c"posZ"].map(|name| field(env, ENTITY, name, c"D")),
            worn: method(env, living, c"getEquipmentInSlot", c"(I)Lnet/minecraft/item/ItemStack;"),
            stack_item: method(env, c"net/minecraft/item/ItemStack", c"getItem", c"()Lnet/minecraft/item/Item;"),
            item_id,
            size: method(env, c"java/util/List", c"size", c"()I"),
            get: method(env, c"java/util/List", c"get", c"(I)Ljava/lang/Object;"),
        }
    }

    /// Where an entity is; `None` where the game does not say.
    fn place(&self, env: &dyn Jni, e: Obj) -> Option<[f64; 3]> {
        (!self.place.iter().any(|f| f.is_null())).then(|| self.place.map(|f| env.get_double_field(e, f)))
    }
}

/// The numbers of the chestplates, from leather to gold.
const CHESTPLATES: [&[u8]; 5] = [b"299", b"303", b"307", b"311", b"315"];

#[derive(Debug, Default)]
pub struct Extras {
    ids: Option<Ids>,
    /// What the recording says last of each player.
    told: HashMap<i32, [Vec<u8>; 6]>,
}

impl Extras {
    /// Another recording begins: it has to say everything once.
    pub fn begin(&mut self) {
        self.told.clear();
    }

    /// The splash potions that fly about, by the entities' numbers.
    pub fn potions(&mut self, env: &dyn Jni, mc: Obj) -> Vec<(i32, [f64; 3])> {
        let ids = self.ids.get_or_insert_with(|| Ids::find(env));
        let mut potions = Vec::new();
        let needed = [ids.world, ids.everything, ids.entity_id];
        let Some((potion, _)) = ids.kinds.iter().find(|k| k.1 == "potion") else { return potions };
        if needed.iter().any(|f| f.is_null()) || ids.size.is_null() || ids.get.is_null() {
            return potions;
        }
        let world = env.get_object_field(mc, ids.world);
        if world.is_null() {
            return potions;
        }
        each(env, ids, world, ids.everything, |e| {
            if env.is_instance_of(e, *potion)
                && let Some(pos) = ids.place(env, e)
            {
                potions.push((env.get_int_field(e, ids.entity_id), pos));
            }
            potions.len() < MOST_RECORDED
        });
        env.delete_local_ref(world);
        jni_failed(env);
        potions
    }

    /// Whether the user has one on.
    pub fn wears_a_chestplate(&mut self, env: &dyn Jni, mc: Obj, frame: &WorldFrame) -> bool {
        let ids = self.ids.get_or_insert_with(|| Ids::find(env));
        let needed = [ids.world, ids.players, ids.entity_id];
        let Some(me) = frame.players.iter().find(|p| p.is_local) else { return false };
        if needed.iter().any(|f| f.is_null()) || ids.size.is_null() || ids.get.is_null() {
            return false;
        }
        let world = env.get_object_field(mc, ids.world);
        if world.is_null() {
            return false;
        }
        let mut is = false;
        each(env, ids, world, ids.players, |e| {
            let mine = env.get_int_field(e, ids.entity_id) == me.entity_id;
            is |= mine && items_of(env, ids, e).iter().any(|item| CHESTPLATES.contains(&&item[..]));
            !mine
        });
        env.delete_local_ref(world);
        jni_failed(env);
        is
    }

    /// What there is to say beside this frame.
    pub fn read(&mut self, env: &dyn Jni, mc: Obj, frame: &WorldFrame) -> More {
        let ids = self.ids.get_or_insert_with(|| Ids::find(env));
        let mut more = More::default();
        let needed = [ids.world, ids.players, ids.everything, ids.entity_id];
        if needed.iter().any(|f| f.is_null()) || ids.size.is_null() || ids.get.is_null() {
            return more;
        }
        let world = env.get_object_field(mc, ids.world);
        if world.is_null() {
            return more;
        }
        each(env, ids, world, ids.players, |e| {
            let id = env.get_int_field(e, ids.entity_id);
            if !frame.players.iter().any(|p| p.entity_id == id) {
                return true;
            }
            let items = items_of(env, ids, e);
            if self.told.get(&id) != Some(&items) {
                self.told.insert(id, items.clone());
                more.players.push((id, Look { items: Some(items), ..Look::default() }));
            }
            true
        });
        if let Some(here) = frame.players.iter().find(|p| p.is_local).map(|p| p.pos) {
            each(env, ids, world, ids.everything, |e| {
                let kind = ids.kinds.iter().find(|(class, _)| env.is_instance_of(e, *class));
                if let Some((_, kind)) = kind
                    && let Some(pos) = ids.place(env, e)
                    && pos.iter().zip(here).all(|(a, b)| (a - b).abs() <= NEAR)
                {
                    let id = env.get_int_field(e, ids.entity_id);
                    more.things.push(Thing { kind: kind.as_bytes().to_vec(), id, pos });
                }
                more.things.len() < MOST_RECORDED
            });
        }
        env.delete_local_ref(world);
        jni_failed(env);
        more
    }
}

/// Everything in one of the world's lists, until `seen` has enough.
fn each(env: &dyn Jni, ids: &Ids, world: Obj, list: Fid, mut seen: impl FnMut(Obj) -> bool) {
    let list = env.get_object_field(world, list);
    if list.is_null() {
        return;
    }
    let size = env.call_int_method(list, ids.size, &[]);
    for i in 0..if jni_failed(env) { 0 } else { size.min(MOST_THINGS) } {
        if env.push_local_frame(32) != 0 {
            jni_failed(env);
            break;
        }
        let e = env.call_object_method(list, ids.get, &[Arg::I(i)]);
        let more = if jni_failed(env) || e.is_null() { true } else { seen(e) };
        env.pop_local_frame(Obj::NULL);
        if !more {
            break;
        }
    }
    env.delete_local_ref(list);
}

/// The numbers of the items: in the hand, nothing (1.8.9 has no other hand), and what is worn.
fn items_of(env: &dyn Jni, ids: &Ids, e: Obj) -> [Vec<u8>; 6] {
    let item = |slot: i32| {
        if ids.worn.is_null() || ids.stack_item.is_null() || ids.item_id.is_null() {
            return Vec::new();
        }
        let stack = env.call_object_method(e, ids.worn, &[Arg::I(slot)]);
        if jni_failed(env) || stack.is_null() {
            return Vec::new();
        }
        let item = env.call_object_method(stack, ids.stack_item, &[]);
        if jni_failed(env) || item.is_null() {
            return Vec::new();
        }
        let id = env.call_static_int_method(ids.item, ids.item_id, &[Arg::L(item)]);
        if jni_failed(env) { Vec::new() } else { id.to_string().into_bytes() }
    };
    let [head, chest, legs, feet] = WORN.map(item);
    [item(0), Vec::new(), head, chest, legs, feet]
}
