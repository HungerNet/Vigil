//! Records a whole match of 1.8.9 to be watched again (`crate::film`): the world around the player, and everybody in it.
//!
//! The game's thread only reads: each part of the world comes out of the game in one piece and is compared with what was there before.
//! Packing and writing are done by a thread of its own.

use super::class_finder::find_class;
use super::sampler::global_class;
use std::collections::{HashMap, HashSet};
use std::ffi::CStr;
use std::fs::File;
use std::io::{self, BufWriter};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use vigil_formats::film::{self, Head, Item, Look, Place, Section, Spot, Who, Writer};
use vigil_formats::trace::{PlayerFrame, WorldFrame};
use vigil_jni::jni::{Arg, Fid, Jni, Mid, Obj, jni_failed, jstring_to_utf8};

/// How far around the player the world is read (columns).
const AROUND: i32 = 8;
/// Of them so many each tick: all of them in a little more than a second.
const COLUMNS_A_TICK: usize = 12;
/// More parts of the world than this are not kept (8 KB each in memory).
const MOST_SECTIONS: usize = 6000;
/// What somebody wears is read that often (ticks); what they hold, always.
const WORN_EVERY: i32 = 10;
const LONGEST: u32 = 3 * 60 * 60 * 20;
const LARGEST: u64 = 256 << 20;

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

impl Ids {
    fn find(env: &dyn Jni) -> Ids {
        let field = |class, name, kind| asked(env, class, |of| env.get_field_id(of, name, kind));
        let method = |class, name, kind| asked(env, class, |of| env.get_method_id(of, name, kind));
        const WORLD: &CStr = c"net/minecraft/world/World";
        const CHUNK: &CStr = c"net/minecraft/world/chunk/Chunk";
        const STACK: &CStr = c"net/minecraft/item/ItemStack";
        const PROPERTY: &CStr = c"com/mojang/authlib/properties/Property";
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
            entity_id: field(c"net/minecraft/entity/Entity", c"entityId", c"I"),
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
        let needed = [self.worn, self.stack_item, self.item_id];
        if self.item.is_null() || needed.iter().any(|m| m.is_null()) {
            return Item::default();
        }
        let stack = env.call_object_method(player, self.worn, &[Arg::I(slot as i32)]);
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
}

/// What the writing thread is told.
enum Say {
    Tick(u32),
    Section(Spot, Box<Section>),
    Changes(Spot, Vec<(u16, u16)>),
    Comes(Who, Place, Look),
    Is(i32, Place, Look),
    Goes(i32),
    Swings(i32),
    Hurt(i32),
    Mark(i32, Vec<u8>),
}

fn write(mut w: Writer<BufWriter<File>>, said: &Receiver<Say>) -> io::Result<u64> {
    // (Where the disk is full, or the film too long, it ends; what it has can be watched.)
    while let Ok(say) = said.recv() {
        match say {
            Say::Tick(n) => {
                w.tick(n)?;
                if w.ticks() >= LONGEST || w.bytes() >= LARGEST {
                    break;
                }
            }
            Say::Section(spot, blocks) => w.section(spot, &blocks),
            Say::Changes(spot, blocks) => w.changes(spot, &blocks),
            Say::Comes(who, place, look) => w.comes(&who, place, look),
            Say::Is(id, place, look) => w.is(id, place, look),
            Say::Goes(id) => w.goes(id),
            Say::Swings(id) => w.swings(id),
            Say::Hurt(id) => w.hurt(id),
            Say::Mark(id, what) => w.mark(id, &what),
        }
    }
    let file = w.end()?.into_inner().map_err(io::IntoInnerError::into_error)?;
    Ok(file.metadata()?.len())
}

#[derive(Debug, Default)]
struct Seen {
    swing: Option<i32>,
    hurt: i32,
    items: [Item; 5],
}

#[derive(Debug)]
struct Running {
    tell: Sender<Say>,
    thread: JoinHandle<io::Result<u64>>,
    /// The world as the film has it.
    sections: HashMap<Spot, Box<Section>>,
    /// Those that were nothing but air when they were seen: what is built there comes when it is built.
    air: HashSet<Spot>,
    players: HashMap<i32, Seen>,
    names: HashMap<Vec<u8>, i32>,
    next: usize,
    ticks: u32,
    took: Duration,
    longest: Duration,
}

#[derive(Debug, Default)]
pub struct FilmRecorder {
    ids: Option<Ids>,
    now: Option<Running>,
}

/// The sections around somebody's feet, in which they may place or break a block.
fn near(p: &PlayerFrame) -> Vec<Spot> {
    let mut all: Vec<Spot> = Vec::with_capacity(4);
    for (dx, dz) in [(-2.0, -2.0), (2.0, -2.0), (-2.0, 2.0), (2.0, 2.0)] {
        for dy in [-1.5, 2.5] {
            let part = |v: f64| (v / 16.0).floor() as i32;
            let y = part(p.pos[1] + dy);
            let spot = (part(p.pos[0] + dx), part(p.pos[2] + dz), y as u8);
            if (0..16).contains(&y) && !all.contains(&spot) {
                all.push(spot);
            }
        }
    }
    all
}

fn differences(before: &Section, now: &Section) -> Vec<(u16, u16)> {
    before.iter().zip(now).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (_, b))| (i as u16, *b)).collect()
}

fn look_of(p: &PlayerFrame, items: [Item; 5]) -> Look {
    let is = |yes: bool, flag: u8| if yes { flag } else { 0 };
    let flags = is(p.sneaking, film::SNEAKS)
        | is(p.sprinting, film::SPRINTS)
        | is(p.using_item || p.blocking, film::USES)
        | is(p.invisible, film::INVISIBLE)
        | is(p.burning, film::BURNS);
    Look { flags, items }
}

/// Whether an arm began to swing: it did not before, or it began anew. `seen`: how far it was, if it was moving.
fn swings(seen: Option<i32>, p: &PlayerFrame) -> bool {
    p.swing_in_progress && seen.is_none_or(|was| p.swing_progress < was)
}

impl FilmRecorder {
    pub fn active(&self) -> bool {
        self.now.is_some()
    }

    /// Begins a film in this file. `Err`: why not.
    pub fn begin(&mut self, env: &dyn Jni, file: &Path, head: &Head) -> Result<(), String> {
        let ids = self.ids.get_or_insert_with(|| Ids::find(env));
        if let Some(name) = ids.missing() {
            return Err(format!("the game has no {name}"));
        }
        let why = |e: io::Error| e.to_string();
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(why)?;
        }
        let w = Writer::new(BufWriter::new(File::create(file).map_err(why)?), head).map_err(why)?;
        let (tell, said) = channel();
        let thread = std::thread::Builder::new().name("vigil-film-writer".into()).spawn(move || write(w, &said));
        self.now = Some(Running {
            tell,
            thread: thread.map_err(why)?,
            sections: HashMap::new(),
            air: HashSet::new(),
            players: HashMap::new(),
            names: HashMap::new(),
            next: 0,
            ticks: 0,
            took: Duration::ZERO,
            longest: Duration::ZERO,
        });
        Ok(())
    }

    /// Ends the film, once everything is written: whether there is anything to see in it, and what there is to say about it.
    pub fn end(&mut self) -> Option<(bool, String)> {
        let r = self.now.take()?;
        drop(r.tell);
        let bytes = match r.thread.join() {
            Ok(Ok(bytes)) => format!("{bytes} bytes"),
            Ok(Err(why)) => format!("not written to its end: {why}"),
            Err(_) => "its thread failed".into(),
        };
        let each = r.took.as_secs_f64() * 1e6 / f64::from(r.ticks.max(1));
        let about = format!(
            "{} ticks, {} parts of the world, {bytes}; reading took {each:.0} \u{b5}s a tick, {:.1} ms at most",
            r.ticks,
            r.sections.len(),
            r.longest.as_secs_f64() * 1e3
        );
        Some((!r.sections.is_empty(), about))
    }

    /// Evidence against this player.
    pub fn mark(&mut self, name: &[u8], what: &[u8]) {
        if let Some(r) = &self.now
            && let Some(id) = r.names.get(name)
        {
            let _ = r.tell.send(Say::Mark(*id, what.to_vec()));
        }
    }

    /// The film goes on with this tick. No: it has ended (it was too long, or the disk is full).
    pub fn tick(&mut self, env: &dyn Jni, mc: Obj, frame: &WorldFrame) -> bool {
        let (Some(ids), Some(r)) = (&self.ids, &mut self.now) else { return false };
        let began = Instant::now();
        let ticks = 1 + u32::try_from(frame.skipped_ticks).unwrap_or(0);
        r.ticks += ticks;
        if r.thread.is_finished() || r.tell.send(Say::Tick(ticks)).is_err() {
            return false;
        }
        if env.push_local_frame(32) != 0 {
            jni_failed(env);
            return true;
        }
        let world = env.get_object_field(mc, ids.world);
        if !jni_failed(env) && !world.is_null() {
            r.follow_players(env, ids, world, frame);
            r.follow_blocks(env, ids, world, frame);
        }
        jni_failed(env);
        env.pop_local_frame(Obj::NULL);
        let took = began.elapsed();
        r.took += took;
        r.longest = r.longest.max(took);
        true
    }
}

impl Running {
    fn say(&self, say: Say) {
        // (Whether the other thread is still there, `tick` asks.)
        let _ = self.tell.send(say);
    }

    fn follow_players(&mut self, env: &dyn Jni, ids: &Ids, world: Obj, frame: &WorldFrame) {
        let list = env.get_object_field(world, ids.players);
        let count = if list.is_null() { 0 } else { env.call_int_method(list, ids.size, &[]) };
        if jni_failed(env) {
            return;
        }
        for i in 0..count.min(256) {
            if env.push_local_frame(32) != 0 {
                jni_failed(env);
                return;
            }
            let e = env.call_object_method(list, ids.get, &[Arg::I(i)]);
            if !jni_failed(env) && !e.is_null() {
                let id = env.get_int_field(e, ids.entity_id);
                if let Some(p) = frame.players.iter().find(|p| p.entity_id == id) {
                    self.follow(env, ids, e, p);
                }
            }
            jni_failed(env);
            env.pop_local_frame(Obj::NULL);
        }
        let gone: Vec<i32> =
            self.players.keys().copied().filter(|id| !frame.players.iter().any(|p| p.entity_id == *id)).collect();
        for id in gone {
            self.players.remove(&id);
            self.say(Say::Goes(id));
        }
    }

    fn follow(&mut self, env: &dyn Jni, ids: &Ids, e: Obj, p: &PlayerFrame) {
        let id = p.entity_id;
        let place = Place::new(p.pos, p.yaw, p.pitch);
        let new = !self.players.contains_key(&id);
        let seen = self.players.entry(id).or_default();
        let worn = new || (self.ticks as i32).wrapping_add(id) % WORN_EVERY == 0;
        for slot in 0..if worn { 5 } else { 1 } {
            seen.items[slot] = ids.item(env, e, slot);
        }
        let look = look_of(p, seen.items);
        let (swing, hurt) = (!new && swings(seen.swing, p), !new && p.hurt_time > seen.hurt);
        seen.swing = p.swing_in_progress.then_some(p.swing_progress);
        seen.hurt = p.hurt_time;
        if new {
            let who = Who { id, uuid: p.uuid.clone(), name: p.name.clone(), local: p.is_local, skin: ids.skin(env, e) };
            self.names.insert(p.name.clone(), id);
            self.say(Say::Comes(who, place, look));
        } else {
            self.say(Say::Is(id, place, look));
        }
        if swing {
            self.say(Say::Swings(id));
        }
        if hurt {
            self.say(Say::Hurt(id));
        }
    }

    fn follow_blocks(&mut self, env: &dyn Jni, ids: &Ids, world: Obj, frame: &WorldFrame) {
        let Some(me) = frame.players.iter().find(|p| p.is_local) else { return };
        let (cx, cz) = ((me.pos[0] / 16.0).floor() as i32, (me.pos[2] / 16.0).floor() as i32);
        // Where somebody could be building, a block is to come in time: half of the players each tick.
        let half = self.ticks as usize % 2;
        let mut soon: Vec<Spot> = Vec::new();
        for (i, p) in frame.players.iter().enumerate() {
            let there = |s: &Spot| (s.0 - cx).abs() <= AROUND && (s.1 - cz).abs() <= AROUND;
            if i % 2 == half && soon.len() < 48 {
                soon.extend(near(p).into_iter().filter(there));
            }
        }
        soon.sort_unstable();
        soon.dedup();
        for of in soon.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
            let which = of.iter().fold(0u16, |all, s| all | 1 << s.2);
            self.follow_column(env, ids, world, of[0].0, of[0].1, which);
        }
        let side = (AROUND * 2 + 1) as usize;
        for _ in 0..COLUMNS_A_TICK {
            let (x, z) = ((self.next % side) as i32 - AROUND, (self.next / side) as i32 - AROUND);
            self.next = (self.next + 1) % (side * side);
            self.follow_column(env, ids, world, cx + x, cz + z, 0xFFFF);
        }
    }

    /// Reads these sections of a column.
    fn follow_column(&mut self, env: &dyn Jni, ids: &Ids, world: Obj, x: i32, z: i32, which: u16) {
        if env.push_local_frame(40) != 0 {
            jni_failed(env);
            return;
        }
        let chunk = env.call_object_method(world, ids.chunk, &[Arg::I(x), Arg::I(z)]);
        // (Where the server has sent nothing, the game has a column that says it is empty.)
        if !jni_failed(env) && !chunk.is_null() && !env.call_boolean_method(chunk, ids.chunk_empty, &[]) {
            let all = env.get_object_field(chunk, ids.sections);
            let count = if all.is_null() { 0 } else { env.get_array_length(all).min(16) };
            for y in (0..count).filter(|y| which >> y & 1 == 1) {
                let section = env.get_object_array_element(all, y);
                let blocks = if section.is_null() { Obj::NULL } else { env.get_object_field(section, ids.blocks) };
                let mut now: Section = [0; 4096];
                if jni_failed(env) || !section.is_null() && !env.get_chars(blocks, &mut now) {
                    break;
                }
                self.follow_section((x, z, y as u8), &now);
            }
        }
        jni_failed(env);
        env.pop_local_frame(Obj::NULL);
    }

    fn follow_section(&mut self, spot: Spot, now: &Section) {
        let full = self.sections.len() >= MOST_SECTIONS;
        let say = match self.sections.get_mut(&spot) {
            Some(before) if **before == *now => return,
            Some(before) => {
                let changes = differences(before, now);
                before.copy_from_slice(now);
                Say::Changes(spot, changes)
            }
            None if now.iter().all(|b| *b == 0) => {
                self.air.insert(spot);
                return;
            }
            None if full => return,
            None => {
                self.sections.insert(spot, Box::new(*now));
                if self.air.remove(&spot) {
                    Say::Changes(spot, differences(&[0; 4096], now))
                } else {
                    Say::Section(spot, Box::new(*now))
                }
            }
        };
        self.say(say);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arm_swings_once() {
        let p = |on: bool, at: i32| PlayerFrame { swing_in_progress: on, swing_progress: at, ..PlayerFrame::default() };
        assert!(swings(None, &p(true, 0)));
        assert!(!swings(Some(0), &p(true, 1)) && !swings(Some(5), &p(false, 0)));
        assert!(swings(Some(3), &p(true, 0)), "a new one before the last has ended");
    }

    #[test]
    fn where_somebody_can_build() {
        let p = |x: f64, y: f64| PlayerFrame { pos: [x, y, 8.0], ..PlayerFrame::default() };
        assert_eq!(near(&p(8.0, 72.0)), [(0, 0, 4)]);
        assert_eq!(near(&p(15.0, 64.0)), [(0, 0, 3), (0, 0, 4), (1, 0, 3), (1, 0, 4)]);
        assert!(near(&p(8.0, -40.0)).is_empty());
    }

    /// What is built in a part of the world that was empty: in the film it is there from then on, not before.
    #[test]
    fn a_new_part_of_the_world() {
        let mut before = [0; 4096];
        before[7] = 16;
        let mut now = before;
        now[9] = 32;
        assert_eq!(differences(&before, &now), [(9, 32)]);
    }
}
