//! Records a whole match of 1.8.9 to be watched again (`crate::film`): the world around the player, and everybody in it.
//!
//! The game's thread only reads: each part of the world comes out of the game in one piece and is compared with what was there before.
//! Everything that asks the disk, packing and writing are done by a thread of its own: another drive can sleep for seconds.
//! What there is to read is spread over the ticks, and a tick ends its part when it has had its time ([`BUDGET`]).

use super::class_finder::find_class;
use super::sampler::global_class;
use crate::log;
use std::collections::{HashMap, HashSet};
use std::ffi::CStr;
use std::fs::File;
use std::io::{self, BufWriter};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use vigil_formats::film::{self, Head, Item, Look, Place, Section, Spot, Thing, Who, Writer};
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
/// A film that is as long or as large, or has as much of the world in it, ends, and another one begins (ticks, bytes, sections).
const LARGEST: u64 = 256 << 20;
const MOST_WRITTEN: usize = 20_000;
/// The game's thread gives reading the world so much of a tick. Only what somebody may just have built does not wait for it.
const BUDGET: Duration = Duration::from_micros(300);
/// And so much what is no player, and the signs: among very many, each comes less often.
const THINGS_BUDGET: Duration = Duration::from_micros(250);
const SIGNS_BUDGET: Duration = Duration::from_micros(80);
/// What is no player is looked for that often (ticks), as far away (blocks), and so many of them.
const THINGS_EVERY: u32 = 2;
const THINGS_NEAR: f64 = 64.0;
const MOST_THINGS: usize = 200;
/// So many blocks with something in them are asked each tick whether they are a sign.
const SIGNS_A_TICK: i32 = 24;
/// Players in the game's list of entities, and what is not worth it: experience, and stands, of which floating texts are made.
const NOTHING: [i32; 3] = [0, 2, 30];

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
    Thing(i32, Thing, Place),
    ThingGoes(i32),
    Said(Vec<u8>),
    Sign([i32; 3], [Vec<u8>; 4]),
}

/// The films that are being written now.
pub type Open = Arc<Mutex<Vec<PathBuf>>>;

/// Where a film goes, and what it begins with.
#[expect(missing_debug_implementations, reason = "a closure has none")]
pub struct Order {
    /// Finds the folder and makes room in it; the film's thread asks.
    pub folder: Box<dyn FnOnce() -> PathBuf + Send>,
    pub name: String,
    pub head: Head,
    /// As long as this one may be (ticks).
    pub longest: u32,
}

/// The thread of a film: from an empty file to a whole one. What there is to say about it.
fn film(order: Order, said: &Receiver<Say>, open: &Open) -> io::Result<String> {
    let locked = || open.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = (order.folder)();
    std::fs::create_dir_all(&folder)?;
    let file = folder.join(&order.name);
    locked().push(file.clone());
    let done = File::create(&file).and_then(|f| {
        let w = Writer::new(BufWriter::new(f), &order.head)?;
        write(w, said, order.longest)
    });
    locked().retain(|f| *f != file);
    match done {
        // Nothing of the world: there is nothing to see in it.
        Ok((_, 0)) => {
            std::fs::remove_file(&file)?;
            Ok("nothing was seen, and it is gone".into())
        }
        Ok((bytes, sections)) => Ok(format!("{}: {sections} parts of the world, {bytes} bytes", file.display())),
        Err(why) => Err(why),
    }
}

fn write(mut w: Writer<BufWriter<File>>, said: &Receiver<Say>, longest: u32) -> io::Result<(u64, usize)> {
    let mut sections = 0;
    // (What it has can be watched, also where the disk is full.)
    while let Ok(say) = said.recv() {
        match say {
            Say::Tick(n) => {
                w.tick(n)?;
                if w.ticks() >= longest || w.bytes() >= LARGEST || sections >= MOST_WRITTEN {
                    break;
                }
            }
            Say::Section(spot, blocks) => {
                sections += 1;
                w.section(spot, &blocks);
            }
            Say::Changes(spot, blocks) => w.changes(spot, &blocks),
            Say::Comes(who, place, look) => w.comes(&who, place, look),
            Say::Is(id, place, look) => w.is(id, place, look),
            Say::Goes(id) => w.goes(id),
            Say::Swings(id) => w.swings(id),
            Say::Hurt(id) => w.hurt(id),
            Say::Mark(id, what) => w.mark(id, &what),
            Say::Thing(id, thing, place) => w.thing(id, thing, place),
            Say::ThingGoes(id) => w.thing_goes(id),
            Say::Said(line) => w.said(&line),
            Say::Sign(at, lines) => w.sign(at, &lines),
        }
    }
    let file = w.end()?.into_inner().map_err(io::IntoInnerError::into_error)?;
    Ok((file.metadata()?.len(), sections))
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
    thread: JoinHandle<bool>,
    /// The world as the film has it.
    sections: HashMap<Spot, Box<Section>>,
    /// Those that were nothing but air when they were seen: what is built there comes when it is built.
    air: HashSet<Spot>,
    players: HashMap<i32, Seen>,
    names: HashMap<Vec<u8>, i32>,
    /// Those that the film has, also those that are forgotten here.
    written: HashSet<Spot>,
    /// What everything else here is, by the entities' numbers; `None`: nothing for a film. And in which round it was seen last.
    things: HashMap<i32, (Option<Thing>, u32)>,
    round: u32,
    /// How far this round is in the game's list, and how many it has found nearby.
    next_thing: i32,
    shown: usize,
    signs: HashMap<[i32; 3], [Vec<u8>; 4]>,
    next_tile: i32,
    next: usize,
    ticks: u32,
    took: Duration,
    longest: Duration,
}

#[derive(Debug, Default)]
pub struct FilmRecorder {
    ids: Option<Ids>,
    now: Option<Running>,
    open: Open,
    /// Those that have been told to end, and may still write.
    ending: Vec<JoinHandle<bool>>,
}

/// What became of a tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Went {
    On,
    /// The film is full: another one can go on.
    Full,
    /// It could not be written.
    Failed,
}

/// Waits for a thread that writes to the disk, up to three seconds.
pub fn wait_for<T>(thread: JoinHandle<T>) {
    let began = Instant::now();
    while !thread.is_finished() && began.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(5));
    }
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

    pub fn open(&self) -> &Open {
        &self.open
    }

    /// Begins a film. `Err`: why not.
    pub fn begin(&mut self, env: &dyn Jni, order: Order) -> Result<(), String> {
        let ids = self.ids.get_or_insert_with(|| Ids::find(env));
        if let Some(name) = ids.missing() {
            return Err(format!("the game has no {name}"));
        }
        let (tell, said) = channel();
        let open = self.open.clone();
        let thread = std::thread::Builder::new().name("vigil-film-writer".into()).spawn(move || {
            let done = film(order, &said, &open);
            let line = match &done {
                Ok(about) => format!("recorded: {about}"),
                Err(why) => format!("a film could not be written to its end: {why}"),
            };
            log::write(b"film", line.as_bytes());
            done.is_ok()
        });
        self.now = Some(Running {
            tell,
            thread: thread.map_err(|e| e.to_string())?,
            sections: HashMap::new(),
            air: HashSet::new(),
            players: HashMap::new(),
            names: HashMap::new(),
            written: HashSet::new(),
            things: HashMap::new(),
            round: 0,
            next_thing: 0,
            shown: 0,
            signs: HashMap::new(),
            next_tile: 0,
            next: 0,
            ticks: 0,
            took: Duration::ZERO,
            longest: Duration::ZERO,
        });
        Ok(())
    }

    /// Ends the film; its thread writes the rest. What reading it took.
    pub fn end(&mut self) -> Option<String> {
        let r = self.now.take()?;
        self.ending.retain(|t| !t.is_finished());
        self.ending.push(r.thread);
        let each = r.took.as_secs_f64() * 1e6 / f64::from(r.ticks.max(1));
        let most = r.longest.as_secs_f64() * 1e3;
        Some(format!("{} ticks; reading took {each:.0} \u{b5}s a tick, {most:.1} ms at most", r.ticks))
    }

    /// Waits until everything is written, but not long: the game closes, and a film without its end can be watched too.
    pub fn finish(&mut self) {
        self.end();
        self.ending.drain(..).for_each(wait_for);
    }

    /// Evidence against this player.
    pub fn mark(&mut self, name: &[u8], what: &[u8]) {
        if let Some(r) = &self.now
            && let Some(id) = r.names.get(name)
        {
            let _ = r.tell.send(Say::Mark(*id, what.to_vec()));
        }
    }

    /// The film goes on with this tick. `chat`: with what was said in it.
    pub fn tick(&mut self, env: &dyn Jni, mc: Obj, frame: &WorldFrame, chat: bool) -> Went {
        let (Some(ids), Some(r)) = (&self.ids, &mut self.now) else { return Went::Failed };
        let began = Instant::now();
        let ticks = 1 + u32::try_from(frame.skipped_ticks).unwrap_or(0);
        r.ticks += ticks;
        if r.thread.is_finished() || r.tell.send(Say::Tick(ticks)).is_err() {
            let Some(r) = self.now.take() else { return Went::Failed };
            return if r.thread.join().unwrap_or(false) { Went::Full } else { Went::Failed };
        }
        if chat {
            frame.chat.iter().for_each(|line| r.say(Say::Said(line.clone())));
        }
        if env.push_local_frame(32) != 0 {
            jni_failed(env);
            return Went::On;
        }
        let world = env.get_object_field(mc, ids.world);
        if !jni_failed(env) && !world.is_null() {
            r.follow_players(env, ids, world, frame);
            if r.ticks % THINGS_EVERY < ticks {
                r.follow_things(env, ids, world, frame);
            }
            r.follow_signs(env, ids, world);
            r.follow_blocks(env, ids, world, frame);
        }
        jni_failed(env);
        env.pop_local_frame(Obj::NULL);
        let took = began.elapsed();
        r.took += took;
        r.longest = r.longest.max(took);
        Went::On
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
        // Far away parts are forgotten: whoever travels does not fill the memory. (Seen again, they are written again.)
        if self.ticks % 100 == 0 {
            let near = |s: &Spot| (s.0 - cx).abs() <= AROUND + 2 && (s.1 - cz).abs() <= AROUND + 2;
            self.sections.retain(|s, _| near(s));
            self.air.retain(near);
        }
        // Whoever builds or digs moves their arm: there a block is to come in time.
        let mut soon: Vec<Spot> = Vec::new();
        for p in frame.players.iter().filter(|p| p.swing_in_progress || p.using_item) {
            let there = |s: &Spot| (s.0 - cx).abs() <= AROUND && (s.1 - cz).abs() <= AROUND;
            if soon.len() < 32 {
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
        let began = Instant::now();
        for _ in 0..COLUMNS_A_TICK {
            let (x, z) = ((self.next % side) as i32 - AROUND, (self.next / side) as i32 - AROUND);
            self.next = (self.next + 1) % (side * side);
            self.follow_column(env, ids, world, cx + x, cz + z, 0xFFFF);
            if began.elapsed() > BUDGET {
                break;
            }
        }
    }

    /// What lies or flies about, and mobs.
    fn follow_things(&mut self, env: &dyn Jni, ids: &Ids, world: Obj, frame: &WorldFrame) {
        let Some(me) = frame.players.iter().find(|p| p.is_local).map(|p| p.pos) else { return };
        if ids.everything.is_null() || ids.list.is_null() || ids.kind.is_null() || ids.place.iter().any(|f| f.is_null())
        {
            return;
        }
        let list = env.get_object_field(world, ids.everything);
        let count = if list.is_null() { 0 } else { env.call_int_method(list, ids.size, &[]) };
        if jni_failed(env) {
            return;
        }
        let (began, whole) = (Instant::now(), self.next_thing == 0);
        let mut read = 0;
        while self.next_thing < count {
            // (At least some, however slow this computer is.)
            if read >= 16 && read % 8 == 0 && began.elapsed() > THINGS_BUDGET {
                env.delete_local_ref(list);
                return;
            }
            let i = self.next_thing;
            self.next_thing += 1;
            read += 1;
            let e = env.call_object_method(list, ids.get, &[Arg::I(i)]);
            if jni_failed(env) || e.is_null() {
                continue;
            }
            let id = env.get_int_field(e, ids.entity_id);
            let known = self.things.get(&id).copied();
            let thing = match known {
                Some((thing, _)) => thing,
                None => {
                    let kind = env.call_static_int_method(ids.list, ids.kind, &[Arg::L(e)]);
                    let kind = if jni_failed(env) || NOTHING.contains(&kind) { None } else { u8::try_from(kind).ok() };
                    kind.map(|kind| Thing { kind, item: self.item_on_the_ground(env, ids, e, kind) })
                }
            };
            if let Some(thing) = thing
                && self.shown < MOST_THINGS
            {
                let pos = ids.place.map(|f| env.get_double_field(e, f));
                if (0..3).all(|k| (pos[k] - me[k]).abs() < THINGS_NEAR) {
                    let yaw = if ids.yaw.is_null() { 0.0 } else { env.get_float_field(e, ids.yaw) };
                    self.shown += 1;
                    self.say(Say::Thing(id, thing, Place::new(pos, yaw, 0.0)));
                }
            }
            self.things.insert(id, (thing, self.round));
            env.delete_local_ref(e);
        }
        env.delete_local_ref(list);
        // (The list changes between two ticks, and one can slip past a round that took several.)
        let since = if whole { self.round } else { self.round.saturating_sub(1) };
        let gone: Vec<i32> = self.things.iter().filter(|(_, t)| t.1 < since).map(|(id, _)| *id).collect();
        (self.round, self.next_thing, self.shown) = (self.round + 1, 0, 0);
        for id in gone {
            if let Some((Some(_), _)) = self.things.remove(&id) {
                self.say(Say::ThingGoes(id));
            }
        }
    }

    fn item_on_the_ground(&self, env: &dyn Jni, ids: &Ids, e: Obj, kind: u8) -> Item {
        if kind != 1 || ids.dropped.is_null() {
            return Item::default();
        }
        ids.item_of(env, env.call_object_method(e, ids.dropped, &[]))
    }

    /// Some of the signs, the others with the next ticks.
    fn follow_signs(&mut self, env: &dyn Jni, ids: &Ids, world: Obj) {
        if ids.tiles.is_null() || ids.sign.is_null() || ids.sign_text.is_null() || ids.tile_at.is_null() {
            return;
        }
        let list = env.get_object_field(world, ids.tiles);
        let count = if list.is_null() { 0 } else { env.call_int_method(list, ids.size, &[]) };
        if jni_failed(env) || count < 1 {
            return;
        }
        let began = Instant::now();
        for _ in 0..count.min(SIGNS_A_TICK) {
            if began.elapsed() > SIGNS_BUDGET {
                break;
            }
            self.next_tile = (self.next_tile + 1) % count;
            if env.push_local_frame(16) != 0 {
                jni_failed(env);
                return;
            }
            let tile = env.call_object_method(list, ids.get, &[Arg::I(self.next_tile)]);
            if !jni_failed(env)
                && !tile.is_null()
                && env.is_instance_of(tile, ids.sign)
                && let Some((at, lines)) = ids.sign(env, tile)
                && self.signs.get(&at) != Some(&lines)
            {
                self.signs.insert(at, lines.clone());
                // (First the sign itself: its part of the world may not have had its turn yet.)
                if let Some(which) = u32::try_from(at[1] >> 4).ok().and_then(|y| 1u16.checked_shl(y)) {
                    self.follow_column(env, ids, world, at[0] >> 4, at[2] >> 4, which);
                }
                self.say(Say::Sign(at, lines));
            }
            jni_failed(env);
            env.pop_local_frame(Obj::NULL);
        }
        env.delete_local_ref(list);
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
            None if now.iter().all(|b| *b == 0) && !self.written.contains(&spot) => {
                self.air.insert(spot);
                return;
            }
            None if full => return,
            None => {
                self.sections.insert(spot, Box::new(*now));
                self.written.insert(spot);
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
