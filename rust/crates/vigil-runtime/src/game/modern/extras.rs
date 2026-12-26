//! What a recording holds beside what the checks know (`vigil_formats::trace::More`): the items in the hands and on the body, the turn on the
//! screen where the server was told another one, and what flies about. It is read only while something is recorded: going through all that is in
//! the world takes a while. Only the potions are looked at when somebody may have thrown one (`throws.rs`).

use super::ids::{Find, bindings, float, int, object, text, yes};
use crate::game::sampler::BindingReport;
use std::collections::HashMap;
use vigil_formats::trace::{Look, More, Thing, WorldFrame};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Obj, jni_failed};

bindings! {
    c"net/minecraft/client/Minecraft" {
        field level = c"level" c"Lnet/minecraft/client/multiplayer/ClientLevel;";
        field player = c"player" c"Lnet/minecraft/client/player/LocalPlayer;";
    }
    c"net/minecraft/client/multiplayer/ClientLevel" {
        method players = c"players" c"()Ljava/util/List;";
        method everything = c"entitiesForRendering" c"()Ljava/lang/Iterable;";
    }
    c"net/minecraft/world/entity/Entity" {
        method entity_id = c"getId" c"()I";
        method kind = c"getType" c"()Lnet/minecraft/world/entity/EntityType;";
        method y_rot = c"getYRot" c"()F";
        method x_rot = c"getXRot" c"()F";
        method removed = c"isRemoved" c"()Z";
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
        method attribute = c"getAttribute" c"(Lnet/minecraft/core/Holder;)Lnet/minecraft/world/entity/ai/attributes/AttributeInstance;";
    }
    c"net/minecraft/world/entity/EquipmentSlot" {
        value head = c"HEAD" c"Lnet/minecraft/world/entity/EquipmentSlot;";
        value chest = c"CHEST" c"Lnet/minecraft/world/entity/EquipmentSlot;";
        value legs = c"LEGS" c"Lnet/minecraft/world/entity/EquipmentSlot;";
        value feet = c"FEET" c"Lnet/minecraft/world/entity/EquipmentSlot;";
    }
    c"net/minecraft/world/entity/ai/attributes/Attributes" {
        value resistance = c"KNOCKBACK_RESISTANCE" c"Lnet/minecraft/core/Holder;";
    }
    c"net/minecraft/world/entity/ai/attributes/AttributeInstance" {
        method attribute_value = c"getValue" c"()D";
    }
    c"net/minecraft/world/item/ItemStack" {
        method stack_item = c"getItem" c"()Lnet/minecraft/world/item/Item;";
    }
    c"net/minecraft/core/registries/BuiltInRegistries" {
        value items = c"ITEM" c"Lnet/minecraft/core/DefaultedRegistry;";
        value kinds = c"ENTITY_TYPE" c"Lnet/minecraft/core/DefaultedRegistry;";
    }
    c"net/minecraft/core/Registry" {
        method registry_number = c"getId" c"(Ljava/lang/Object;)I";
        method registry_key = c"getKey" c"(Ljava/lang/Object;)Lnet/minecraft/resources/Identifier;";
    }
    c"net/minecraft/resources/Identifier" {
        method identifier_text = c"toString" c"()Ljava/lang/String;";
    }
    c"java/util/List" {
        method size = c"size" c"()I";
        method list_get = c"get" c"(I)Ljava/lang/Object;";
    }
    c"java/lang/Iterable" {
        method iterator = c"iterator" c"()Ljava/util/Iterator;";
    }
    c"java/util/Iterator" {
        method has_next = c"hasNext" c"()Z";
        method next = c"next" c"()Ljava/lang/Object;";
    }
}

/// What can push or hurt somebody, or says that somebody threw something; nothing else is recorded.
const KINDS: [&str; 24] = [
    "arrow",
    "breeze_wind_charge",
    "dragon_fireball",
    "egg",
    "end_crystal",
    "ender_pearl",
    "experience_bottle",
    "eye_of_ender",
    "falling_block",
    "fireball",
    "firework_rocket",
    "fishing_bobber",
    "lingering_potion",
    "llama_spit",
    "potion",
    "shulker_bullet",
    "small_fireball",
    "snowball",
    "spectral_arrow",
    "splash_potion",
    "tnt",
    "trident",
    "wind_charge",
    "wither_skull",
];
/// Farther away nothing matters to a fight that the user sees (blocks).
const NEAR: f64 = 64.0;
/// So many are looked at, and so many written down.
const MOST_THINGS: usize = 2000;
const MOST_RECORDED: usize = 64;
/// Turns closer than this are the same (degrees).
const SAME: f32 = 0.01;

#[cfg(test)]
mod tests;

#[derive(Debug)]
pub struct Extras {
    find: Find,
    ids: Option<Ids>,
    /// By the registry's number.
    items: HashMap<i32, Vec<u8>>,
    kinds: HashMap<i32, Option<Vec<u8>>>,
    /// What the recording says last of each player.
    told: HashMap<i32, Look>,
}

impl Extras {
    pub fn new(find: Find) -> Extras {
        Extras { find, ids: None, items: HashMap::new(), kinds: HashMap::new(), told: HashMap::new() }
    }

    /// Everything that was looked up is given back.
    pub fn release(&mut self, env: &dyn Jni) {
        for kept in self.ids.take().iter().flat_map(Ids::kept) {
            env.delete_global_ref(kept);
        }
        *self = Extras::new(self.find);
    }

    /// Another recording begins: it has to say everything once.
    pub fn begin(&mut self) {
        self.told.clear();
    }

    /// The splash potions that fly about, by the entities' numbers.
    pub fn potions(&mut self, env: &dyn Jni, mc: Obj) -> Vec<(i32, [f64; 3])> {
        let find = self.find;
        let d = *self.ids.get_or_insert_with(|| Ids::find(env, find, &mut BindingReport::default()));
        if d.level.is_null() {
            return Vec::new();
        }
        let level = env.get_object_field(mc, d.level);
        if level.is_null() {
            return Vec::new();
        }
        let potions = self.things(env, &d, level, &|kind, _| kind.ends_with(b"potion"));
        env.delete_local_ref(level);
        jni_failed(env);
        potions.into_iter().map(|t| (t.id, t.pos)).collect()
    }

    /// What there is to say beside this frame.
    pub fn read(&mut self, env: &dyn Jni, mc: Obj, frame: &WorldFrame) -> More {
        let find = self.find;
        let d = *self.ids.get_or_insert_with(|| Ids::find(env, find, &mut BindingReport::default()));
        let mut more = More::default();
        if d.level.is_null() || d.player.is_null() {
            return more;
        }
        let (level, me) = (env.get_object_field(mc, d.level), env.get_object_field(mc, d.player));
        if level.is_null() || me.is_null() {
            return more;
        }
        let players = object(env, level, d.players, &[]);
        for i in 0..int(env, players, d.size, &[]).unwrap_or(0).min(256) {
            if env.push_local_frame(64) != 0 {
                jni_failed(env);
                break;
            }
            let e = object(env, players, d.list_get, &[Arg::I(i)]);
            if let Some(id) = int(env, e, d.entity_id, &[])
                && let Some(p) = frame.players.iter().find(|p| p.entity_id == id)
            {
                let mut look = Look { items: Some(self.items_of(env, &d, e)), ..Look::default() };
                if p.is_local {
                    let turn = [d.y_rot, d.x_rot].map(|m| float(env, e, m, &[]).unwrap_or(0.0));
                    look.screen = Some(turn).filter(|t| (t[0] - p.yaw).abs() > SAME || (t[1] - p.pitch).abs() > SAME);
                    look.resistance = resistance(env, &d, e);
                }
                self.tell(id, look, &mut more);
            }
            env.pop_local_frame(Obj::NULL);
        }
        let here = frame.players.iter().find(|p| p.is_local).map(|p| p.pos);
        if let Some(here) = here {
            let near = |_: &[u8], pos: [f64; 3]| pos.iter().zip(here).all(|(a, b)| (a - b).abs() <= NEAR);
            more.things = self.things(env, &d, level, &near);
        }
        for local in [players, me, level] {
            env.delete_local_ref(local);
        }
        jni_failed(env);
        more
    }

    /// Only what has changed; the turn on the screen as long as it is another one.
    fn tell(&mut self, id: i32, look: Look, more: &mut More) {
        let told = self.told.entry(id).or_default();
        let new = Look {
            items: look.items.clone().filter(|_| look.items != told.items),
            screen: look.screen,
            resistance: look.resistance.filter(|_| look.resistance != told.resistance),
        };
        *told = Look { screen: None, ..look };
        if new != Look::default() {
            more.players.push((id, new));
        }
    }

    fn items_of(&mut self, env: &dyn Jni, d: &Ids, e: Obj) -> [Vec<u8>; 6] {
        let slot = |s: Obj| if s.is_null() { Obj::NULL } else { object(env, e, d.worn, &[Arg::L(s)]) };
        let stacks = [
            object(env, e, d.held, &[]),
            object(env, e, d.off_hand, &[]),
            slot(d.head),
            slot(d.chest),
            slot(d.legs),
            slot(d.feet),
        ];
        stacks.map(|stack| {
            let item = object(env, stack, d.stack_item, &[]);
            let number = if item.is_null() { None } else { int(env, d.items, d.registry_number, &[Arg::L(item)]) };
            let Some(number) = number else { return Vec::new() };
            self.items.entry(number).or_insert_with(|| name(env, d, d.items, item)).clone()
        })
    }

    /// Those of [`KINDS`] that are wanted, by their kind and where they are.
    fn things(&mut self, env: &dyn Jni, d: &Ids, level: Obj, wanted: &dyn Fn(&[u8], [f64; 3]) -> bool) -> Vec<Thing> {
        let mut things = Vec::new();
        let all = object(env, level, d.everything, &[]);
        let all_of = object(env, all, d.iterator, &[]);
        if all_of.is_null() {
            return things;
        }
        for _ in 0..MOST_THINGS {
            if things.len() >= MOST_RECORDED || !yes(env, all_of, d.has_next) || env.push_local_frame(16) != 0 {
                break;
            }
            let e = object(env, all_of, d.next, &[]);
            let kind = object(env, e, d.kind, &[]);
            let number = if kind.is_null() { None } else { int(env, d.kinds, d.registry_number, &[Arg::L(kind)]) };
            if let Some(number) = number {
                let known = self.kinds.entry(number).or_insert_with(|| {
                    let name = name(env, d, d.kinds, kind);
                    KINDS.iter().any(|k| k.as_bytes() == name).then_some(name)
                });
                if let Some(kind) = known.as_ref().filter(|_| !yes(env, e, d.removed))
                    && let Some(pos) = place(env, d, e)
                    && wanted(kind, pos)
                    && let Some(id) = int(env, e, d.entity_id, &[])
                {
                    things.push(Thing { kind: kind.clone(), id, pos });
                }
            }
            env.pop_local_frame(Obj::NULL);
        }
        for local in [all_of, all] {
            env.delete_local_ref(local);
        }
        things
    }
}

fn resistance(env: &dyn Jni, d: &Ids, me: Obj) -> Option<f64> {
    if d.resistance.is_null() || d.attribute_value.is_null() {
        return None;
    }
    let of_mine = object(env, me, d.attribute, &[Arg::L(d.resistance)]);
    if of_mine.is_null() {
        return None;
    }
    let value = env.call_double_method(of_mine, d.attribute_value, &[]);
    (!jni_failed(env) && value.is_finite()).then_some(value)
}

fn place(env: &dyn Jni, d: &Ids, e: Obj) -> Option<[f64; 3]> {
    if [d.position, d.x, d.y, d.z].iter().any(|f| f.is_null()) {
        return None;
    }
    let at = env.get_object_field(e, d.position);
    (!at.is_null()).then(|| [d.x, d.y, d.z].map(|f| env.get_double_field(at, f)))
}

/// The registered name; without "minecraft:" where it is the game's own.
fn name(env: &dyn Jni, d: &Ids, registry: Obj, thing: Obj) -> Vec<u8> {
    let key = object(env, registry, d.registry_key, &[Arg::L(thing)]);
    let name = text(env, object(env, key, d.identifier_text, &[]));
    env.delete_local_ref(key);
    name.strip_prefix(b"minecraft:").map(<[u8]>::to_vec).unwrap_or(name)
}
