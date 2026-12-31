//! 1.21.11 and later, with the numbers of [`Numbers`]. What is also written in another way there, the protocol's number tells ([`V26_1_2`]).

use super::numbers::{Noise, Numbers};
use super::voice::{Blow, Comes, Control, Flight, Heard, Link, Listed, Sound, Source, VIEWER, Voice, WINDOW};
use super::wire::{Packet, Read, varint};
use std::io;
use vigil_formats::film::{self, Act, Board, Head, Item, Look, Place, Section, Sign, Thing};

/// The protocols of these versions; 1.21.11 has the one before them.
pub const V26_1_2: u64 = 775;
const V26_2: u64 = 776;
const V26_3: u64 = 777;
const V26_4: u64 = 778;

/// What flies, and points where it flies.
const ARROWS: [&str; 3] = ["arrow", "spectral_arrow", "trident"];
const SLOWED: [&str; 6] = ["egg", "ender_pearl", "experience_bottle", "lingering_potion", "snowball", "splash_potion"];
const THROWN: [&str; 16] = [
    "breeze_wind_charge",
    "dragon_fireball",
    "egg",
    "ender_pearl",
    "experience_bottle",
    "eye_of_ender",
    "fireball",
    "firework_rocket",
    "lingering_potion",
    "llama_spit",
    "shulker_bullet",
    "small_fireball",
    "snowball",
    "splash_potion",
    "wind_charge",
    "wither_skull",
];
/// Where a server puts what is in `Look::items`: the hands first, then from the feet up.
const SLOTS: [u8; 6] = [0, 2, 3, 4, 5, 1];

/// A text as the game itself wrote it for the film; an empty one where it could not.
fn written(p: Packet, text: &[u8]) -> Packet {
    if text.is_empty() { p.line(b"") } else { p.bytes(text) }
}

pub struct New {
    n: Numbers,
    /// Of the film: its lowest section.
    low: i32,
    /// The world that is shown: its name, its lowest section, how many it has, and whether there is a sky.
    world: &'static str,
    from: i32,
    high: i32,
    sky: bool,
    /// The kinds of things that fly, and of these the ones that point.
    thrown: Vec<u8>,
    arrows: Vec<u8>,
    slowed: Vec<u8>,
}

impl New {
    pub fn of(head: &Head) -> Option<New> {
        let n = Numbers::of(&head.game)?;
        let (world, from, high, sky) = match &head.dimension[..] {
            b"minecraft:the_nether" => ("the_nether", 0, 16, false),
            b"minecraft:the_end" => ("the_end", 0, 16, false),
            _ => ("overworld", -4, 24, true),
        };
        let kinds = |names: &[&str]| {
            let known = n.kinds.iter().enumerate().filter(|(_, k)| names.contains(k));
            known.filter_map(|(i, _)| u8::try_from(i).ok()).collect::<Vec<u8>>()
        };
        let (arrows, thrown) = (kinds(&ARROWS), kinds(&THROWN));
        let slowed = kinds(&SLOWED);
        Some(New { n, low: head.low, world, from, high, sky, thrown, arrows, slowed })
    }

    fn p(&self, name: &'static str) -> Packet {
        Packet::new(self.n.packet("s", name))
    }

    fn stack(&self, p: Packet, item: &Item, name: &[u8], lore: &[&[u8]]) -> Packet {
        self.stacked(p, 1, item, name, lore)
    }

    /// So many of an item.
    fn stacked(&self, p: Packet, n: u8, item: &Item, name: &[u8], lore: &[&[u8]]) -> Packet {
        if item.id < 1 {
            return p.var(0);
        }
        let more = [!name.is_empty(), !lore.is_empty(), item.color.is_some(), item.shines];
        let part = |name: &str| self.n.number(&format!("component {name}"));
        let mut p = p.var(i32::from(n)).var(item.id).var(more.iter().filter(|m| **m).count() as i32).var(0);
        if !name.is_empty() {
            p = p.var(part("custom_name")).line(name);
        }
        if !lore.is_empty() {
            p = lore.iter().fold(p.var(part("lore")).var(lore.len() as i32), |p, line| p.line(line));
        }
        if let Some(color) = item.color {
            p = p.var(part("dyed_color")).int(color as i32);
        }
        if item.shines {
            p = p.var(part("enchantment_glint_override")).yes(true);
        }
        p
    }

    fn data(&self, p: Packet, what: &str) -> Packet {
        let (slot, kind) = self.n.data(what);
        p.byte(slot).var(kind)
    }

    fn looks_like(&self, id: i32, flags: u8, skin: bool) -> Packet {
        let is = |flag: u8| flags & flag != 0;
        let bits = [
            (film::BURNS, 1),
            (film::SNEAKS, 2),
            (film::SPRINTS, 8),
            (film::SWIMS, 16),
            (film::INVISIBLE, 32),
            (film::GLIDES, 128),
        ];
        let shown = bits.iter().filter(|b| is(b.0)).fold(0, |all, b| all | b.1);
        let pose = match () {
            () if is(film::GLIDES) => "fall_flying",
            () if is(film::SWIMS) => "swimming",
            () if is(film::SNEAKS) => "crouching",
            () => "standing",
        };
        let p = self.data(self.p("set_entity_data").var(id), "flags").byte(shown);
        let p = self.data(p, "pose").var(self.n.number(&format!("number {pose}")));
        let p = self.data(p, "uses").byte(u8::from(is(film::USES)));
        let p = if skin { self.data(p, "skin").byte(127) } else { p };
        p.byte(255)
    }

    fn holds_kind(&self, state: u16) -> Option<i32> {
        self.n.holds(state)
    }

    fn turns(&self, thing: &Thing, place: Place, speed: [f64; 3]) -> (f64, f64) {
        let pitch =
            if self.arrows.contains(&thing.kind) { speed[1].atan2(speed[0].hypot(speed[2])).to_degrees() } else { 0.0 };
        (f64::from(place.yaw) / 100.0, pitch)
    }

    /// Where somebody is, how fast they are, and which way they look.
    fn stands(p: Packet, place: Place, speed: [f64; 3], yaw: f64, pitch: f64) -> Packet {
        let p = place.pos().iter().fold(p, |p, v| p.double(*v));
        speed.iter().fold(p, |p, v| p.double(*v)).float(yaw as f32).float(pitch as f32)
    }

    fn moved(&self, id: i32, place: Place, (yaw, pitch): (f64, f64), speed: [f64; 3], ground: bool) -> Vec<Packet> {
        // (Nothing of it is relative to where they were.)
        let p = New::stands(self.p("teleport_entity").var(id), place, speed, yaw, pitch).int(0).yes(ground);
        vec![p, self.p("rotate_head").var(id).angle(yaw)]
    }

    fn added(&self, id: i32, uuid: [u8; 16], kind: i32, place: Place, turn: (f64, f64), speed: [f64; 3]) -> Packet {
        let p = self.p("add_entity").var(id).bytes(&uuid).var(kind);
        let p = place.pos().iter().fold(p, |p, v| p.double(*v));
        p.speed(speed).angle(turn.1).angle(turn.0).angle(turn.0).var(0)
    }

    /// How a thing is called.
    fn kind(&self, thing: &Thing) -> &str {
        self.n.kinds.get(usize::from(thing.kind)).copied().unwrap_or_default()
    }

    fn team(&self, what: u8) -> Packet {
        self.p("set_player_team").text(b"film").byte(what)
    }
}

impl Voice for New {
    fn version(&self) -> &str {
        self.n.version
    }
    fn protocol(&self) -> u64 {
        self.n.protocol
    }

    fn enter(&self, link: &mut Link<'_>, name: &[u8], uuid: [u8; 16]) -> io::Result<()> {
        let n = &self.n;
        let hello = Packet::new(2).bytes(&uuid).text(name).var(0);
        link.send(match n.protocol {
            // (Neither encrypted nor compressed.)
            V26_4.. => hello.bytes(&uuid).byte(0),
            V26_2.. => hello.bytes(&uuid),
            _ => hello,
        })?;
        link.wait_for(3)?;
        // What is in the game's own files does not have to be told: only its names, in the order of their numbers.
        let known = Packet::new(n.packet("c", "select_known_packs")).var(1);
        link.send(known.text(b"minecraft").text(b"core").text(n.version.as_bytes()))?;
        link.wait_for(n.hears("select_known_packs").map_or(7, |k| k as u8))?;
        for (registry, names) in &n.synced {
            let p = Packet::new(n.packet("c", "registry_data")).text(registry.as_bytes()).var(names.len() as i32);
            link.send(names.iter().fold(p, |p, name| p.text(name.as_bytes()).yes(false)))?;
        }
        let mut p = Packet::new(n.packet("c", "update_tags")).var(n.tags.len() as i32);
        for (registry, tags) in &n.tags {
            p = p.text(registry.as_bytes()).var(tags.len() as i32);
            for (name, members) in tags {
                p = p.text(name.as_bytes()).var(members.len() as i32);
                p = members.iter().fold(p, |p, m| p.var(*m));
            }
        }
        link.send(p)?;
        link.send(Packet::new(n.packet("c", "finish_configuration")))?;
        link.wait_for(n.hears("finish_configuration").map_or(3, |k| k as u8)).map(|_| ())
    }

    fn begin(&self, name: &[u8], uuid: [u8; 16]) -> Vec<Packet> {
        let world = self.world.as_bytes();
        let login = self.p("login").int(VIEWER).yes(false).var(1).text(world).var(1).var(10).var(10);
        let login = login.yes(false).yes(true).yes(false);
        let login = login.var(self.n.place("dimension_type", self.world)).text(world);
        // Adventure: nothing breaks; and no mode before that. A seed, no strange world.
        let protocol = self.n.protocol;
        let login = match protocol {
            V26_4.. => login.var(2).var(0),
            V26_3.. => login.long(0).var(2).var(0).yes(false),
            _ => login.long(0).byte(2).byte(255).yes(false),
        };
        // Flat, nobody died, no portal, the sea.
        let login = login.yes(true).yes(false).var(0).var(63);
        // The accounts are not checked; and chat that is not signed would be complained about.
        let login = if protocol >= V26_2 { login.yes(false) } else { login }.yes(true);
        let time = if protocol >= V26_1_2 {
            let clocks = self.n.synced.iter().find(|s| s.0 == "world_clock").map_or(0, |s| s.1.len()) as i32;
            let time = self.p("set_time").long(0).var(clocks);
            (0..clocks).fold(time, |p, clock| p.var(clock).var(6000).float(0.0).float(0.0))
        } else {
            self.p("set_time").long(0).long(6000).yes(false)
        };
        // One team for all: its name, before and after a name; seen always, nobody is pushed, white; who is invisible is seen by the others.
        let team = self.team(0).line(b"");
        let team = if protocol >= V26_2 {
            team.line(b"").line(b"").var(0).var(1).yes(false).byte(2)
        } else {
            team.byte(2).var(0).var(1).var(15).line(b"").line(b"")
        };
        let team = team.var(1).text(name);
        vec![
            login,
            time,
            self.p("player_info_update").byte(1 | 4).var(1).bytes(&uuid).text(name).var(0).var(2),
            team,
            // (The world comes now.)
            self.p("game_event").byte(13).float(0.0),
        ]
    }

    fn answers_first(&self) -> bool {
        true
    }
    fn fly(&self) -> Vec<Packet> {
        vec![self.p("player_abilities").byte(7).float(0.08).float(0.1)]
    }
    fn go(&self, to: Place) -> Packet {
        New::stands(
            self.p("player_position").var(1),
            to,
            [0.0; 3],
            f64::from(to.yaw) / 100.0,
            f64::from(to.pitch) / 100.0,
        )
        .int(0)
    }
    fn hand(&self, slot: i16) -> Packet {
        self.p("set_held_slot").var(i32::from(slot))
    }
    fn title(&self, title: &[u8], below: &[u8]) -> Vec<Packet> {
        vec![
            self.p("set_titles_animation").int(5).int(50).int(10),
            self.p("set_subtitle_text").line(below),
            self.p("set_title_text").line(title),
        ]
    }
    fn alive(&self, n: i32) -> Packet {
        self.p("keep_alive").long(i64::from(n))
    }
    fn ends(&self, line: &[u8]) -> Packet {
        self.p("disconnect").line(line)
    }

    fn block(&self, at: [i32; 3], state: u16) -> Packet {
        self.p("block_update").spot(at).var(i32::from(state))
    }
    fn breaks(&self, at: [i32; 3], state: u16) -> Packet {
        self.p("level_event").int(2001).spot(at).int(i32::from(state)).yes(false)
    }

    fn column(&self, x: i32, z: i32, sections: &[(u8, &Section)]) -> Vec<Packet> {
        let air = [0; 4096];
        let biome = match self.world {
            "the_nether" => "nether_wastes",
            other if other == "the_end" => other,
            _ => "plains",
        };
        let biome = self.n.place("worldgen/biome", biome);
        let (mut data, mut inside, mut held) = (Vec::with_capacity(64 << 10), Vec::new(), 0);
        for i in 0..self.high {
            let there = sections.iter().find(|s| self.low + i32::from(s.0) == self.from + i);
            let Some((_, section)) = there else {
                self.n.pack(&air, biome, &mut data);
                continue;
            };
            self.n.pack(section, biome, &mut data);
            for (at, state) in section.iter().enumerate().filter(|(_, state)| **state != 0) {
                let Some(kind) = self.holds_kind(*state) else { continue };
                let y = (self.from + i) * 16 + (at >> 8) as i32;
                inside.push(((at & 15) << 4 | at >> 4 & 15) as u8);
                inside.extend((y as i16).to_be_bytes());
                varint(&mut inside, kind);
                inside.push(0); // nothing is said about it
                held += 1;
            }
        }
        // Light in every section, also in the one below and the one above: of the sky, or where there is none, of lamps.
        let lit = self.high + 2;
        let mask = (1u64 << lit) - 1;
        // In bytes from the lowest, or before 26.3 in numbers of eight bytes.
        let bits = |p: Packet, some: bool| match (some, self.n.protocol) {
            (false, _) => p.var(0),
            (true, V26_3..) => p.text(&mask.to_le_bytes()[..(lit as usize).div_ceil(8)]),
            _ => p.var(1).long(mask as i64),
        };
        let p = self.p("level_chunk_with_light").int(x).int(z).var(0).text(&data).var(held).bytes(&inside);
        let light = if self.sky { 0xFF } else { 0xCC };
        let p = [self.sky, !self.sky, !self.sky, self.sky].into_iter().fold(p, bits);
        let full = [light; 2048];
        let lights = |p: Packet, yes: bool| {
            let count = if yes { lit } else { 0 };
            (0..count).fold(p.var(count), |p, _| p.text(&full))
        };
        let column = lights(lights(p, self.sky), !self.sky);
        vec![self.p("chunk_batch_start"), column, self.p("chunk_batch_finished").var(1)]
    }

    fn forget(&self, x: i32, z: i32) -> Packet {
        self.p("forget_level_chunk").long(i64::from(z) << 32 | i64::from(x as u32))
    }

    fn around(&self, x: i32, z: i32) -> Option<Packet> {
        Some(self.p("set_chunk_cache_center").var(x).var(z))
    }

    fn is_sign(&self, state: u16) -> bool {
        self.n.holds(state).is_some_and(|kind| kind == self.n.number("sign") || kind == self.n.number("hanging_sign"))
    }
    fn sign(&self, sign: &Sign, state: u16) -> Packet {
        let p = self.p("block_entity_data").spot(sign.at).var(self.n.holds(state).unwrap_or(0));
        // {front_text: {messages: [four texts]}}
        let p = p.byte(10).tag(10, b"front_text").tag(9, b"messages").byte(8).int(4);
        sign.lines.iter().fold(p, |p, line| p.string(line)).byte(0).byte(0)
    }

    fn thing(&self, id: i32, thing: &Thing, place: Place, flight: Flight) -> Option<Vec<Packet>> {
        let name = *self.n.kinds.get(usize::from(thing.kind))?;
        let mut uuid = *b"VigilT\x40\0\x80\0\0\0\0\0\0\0";
        uuid[12..].copy_from_slice(&id.to_be_bytes());
        let turn = self.turns(thing, place, flight.way);
        let mut all = vec![self.added(id, uuid, i32::from(thing.kind), place, turn, flight.step)];
        // (It is where the film says, and does not fall by itself.)
        let mut data = self.data(self.p("set_entity_data").var(id), "gravity").yes(true);
        if name == "item" {
            data = self.stack(self.data(data, "dropped"), &thing.item, b"", &[]);
        }
        all.push(data.byte(255));
        Some(all)
    }
    fn thing_moves(&self, id: i32, thing: &Thing, place: Place, flight: Flight) -> Vec<Packet> {
        self.moved(id, place, self.turns(thing, place, flight.way), flight.step, false)
    }
    fn thing_goes_on(&self, id: i32, thing: &Thing, step: [f64; 3]) -> Packet {
        // (The air slows these before they move.)
        let slowed = self.slowed.contains(&thing.kind);
        self.p("set_entity_motion").var(id).speed(step.map(|v| if slowed { v / 0.99 } else { v }))
    }
    fn flies(&self, thing: &Thing) -> bool {
        self.thrown.contains(&thing.kind) || self.arrows.contains(&thing.kind)
    }

    fn comes(&self, c: &Comes<'_>) -> Vec<Packet> {
        // They are added, have a mode, and are in the list.
        let p = self.p("player_info_update").byte(1 | 4 | 8).var(1).bytes(&c.uuid).text(c.name);
        let p = match &c.who.skin {
            Some((value, signature)) => p.var(1).text(b"textures").text(value).yes(true).text(signature),
            None => p.var(0),
        };
        let kind = self.n.kinds.iter().position(|k| *k == "player").unwrap_or(0) as i32;
        let turn = (f64::from(c.place.yaw) / 100.0, f64::from(c.place.pitch) / 100.0);
        let Look { flags, .. } = c.look;
        vec![
            p.var(0).yes(true),
            self.team(3).var(1).text(c.name),
            self.added(c.id, c.uuid, kind, c.place, turn, [0.0; 3]),
            self.looks_like(c.id, flags, true),
        ]
    }
    fn moves(&self, id: i32, place: Place) -> Vec<Packet> {
        self.moved(id, place, (f64::from(place.yaw) / 100.0, f64::from(place.pitch) / 100.0), [0.0; 3], true)
    }
    fn looks(&self, id: i32, flags: u8) -> Packet {
        self.looks_like(id, flags, false)
    }
    fn holds(&self, id: i32, slot: usize, item: &Item) -> Option<Packet> {
        Some(self.stack(self.p("set_equipment").var(id).byte(*SLOTS.get(slot)?), item, b"", &[]))
    }
    fn acts(&self, id: i32, act: Act, at: Place) -> Vec<Packet> {
        vec![match act {
            // (With the hand that they have, and as fast as usual.)
            Act::Swings if self.n.protocol < V26_3 => self.p("animate").var(id).byte(0),
            Act::Swings => self.p("swing_animation").var(id).var(0).var(self.n.number("number whack")).var(6),
            Act::Hurt => {
                // (By a hit of nobody in particular, as servers tell it.)
                let hit = self.p("damage_event").var(id).var(self.n.place("damage_type", "player_attack"));
                let sound = self.sounds(Sound("entity.player.hurt", 1.0, 1.0), Source::Players, at.pos());
                return vec![hit.var(0).var(0).yes(false), sound];
            }
        }]
    }

    fn goes(&self, id: i32, uuid: Option<[u8; 16]>) -> Vec<Packet> {
        let mut all = vec![self.p("remove_entities").var(1).var(id)];
        all.extend(uuid.map(|uuid| self.p("player_info_remove").var(1).bytes(&uuid)));
        all
    }
    fn see_through(&self, id: i32) -> Vec<Packet> {
        vec![self.p("set_camera").var(id)]
    }

    fn heads(&self, title: &[u8], names: &[Vec<u8>], lore: &[&[u8]]) -> Vec<Packet> {
        let rows = names.len().div_ceil(9).clamp(1, 6);
        let head = Item { id: self.n.number("item player_head"), ..Item::default() };
        let window = i32::from(WINDOW);
        let open = self.p("open_screen").var(window).var(self.n.chests.get(rows - 1).copied().unwrap_or(0));
        let mut p = self.p("container_set_content").var(window).var(0).var(rows as i32 * 9);
        for i in 0..rows * 9 {
            p = match names.get(i) {
                Some(name) => self.stack(p, &head, name, lore),
                None => p.var(0),
            };
        }
        vec![open.line(title), p.var(0)]
    }
    fn close(&self) -> Packet {
        self.p("container_close").var(i32::from(WINDOW))
    }

    fn control(&self, slot: i16, what: Control, name: &[u8], n: u8) -> Packet {
        let item = match what {
            Control::Players => "compass",
            Control::Slower => "slime_ball",
            Control::Jump => "arrow",
            // (The colour says how it is, as a lamp does, and the name what a press does.)
            Control::Runs => "lime_dye",
            Control::Stands => "red_dye",
            Control::Faster => "sugar",
            Control::Evidence => "book",
        };
        let item = Item { id: self.n.number(&format!("item {item}")), ..Item::default() };
        self.stacked(self.p("container_set_slot").var(0).var(0).short(36 + slot), n, &item, name, &[])
    }
    fn nothing_at_the_pointer(&self) -> Option<Packet> {
        Some(self.p("set_cursor_item").var(0))
    }

    fn board(&self, before: &Board, now: &Board) -> Vec<Packet> {
        const NAME: &[u8] = b"film";
        let nothing = Board::default();
        let objective = |what: u8| self.p("set_objective").text(NAME).byte(what);
        if *now == nothing {
            return vec![objective(1)];
        }
        let mut all = Vec::new();
        if *before == nothing || before.title != now.title {
            // (Its numbers are whole ones, written as usual.)
            let what = if *before == nothing { 0 } else { 2 };
            all.push(written(objective(what), &now.title).var(0).yes(false));
        }
        if *before == nothing {
            all.push(self.p("set_display_objective").var(1).text(NAME));
        }
        let owner = |i: usize| format!("{i}").into_bytes();
        for (i, (line, right)) in now.lines.iter().enumerate().filter(|(i, l)| before.lines.get(*i) != Some(l)) {
            // (The number is only for the order; what stands at the right is a text, the third way of writing it.)
            let p = self.p("set_score").text(&owner(i)).text(NAME).var(1000 - i as i32);
            all.push(written(written(p.yes(true), line).yes(true).var(2), right));
        }
        let gone = now.lines.len()..before.lines.len();
        all.extend(gone.map(|i| self.p("reset_score").text(&owner(i)).yes(true).text(NAME)));
        all
    }

    fn around_the_list(&self, header: &[u8], footer: &[u8]) -> Packet {
        written(written(self.p("tab_list"), header), footer)
    }
    fn lists(&self, l: &Listed<'_>, new: bool) -> Vec<Packet> {
        // Listed, the ping, the name, and the place; before that who it is, and the mode.
        let what = 8 | 16 | 32 | 64;
        let p = self.p("player_info_update").byte(if new { what | 1 | 4 } else { what }).var(1).bytes(&l.uuid);
        let p = if new { p.text(l.name).var(0).var(0) } else { p };
        // (Highest first.)
        vec![written(p.yes(true).var(l.ping).yes(true), l.shown).var(1000 - l.rank as i32)]
    }
    fn unlists(&self, uuid: [u8; 16]) -> Option<Packet> {
        Some(self.p("player_info_update").byte(8).var(1).bytes(&uuid).yes(false))
    }
    fn leaves_the_list(&self, uuid: [u8; 16]) -> Packet {
        self.p("player_info_remove").var(1).bytes(&uuid)
    }

    /// (It is named, not numbered; and it has many forms, one of which its place chooses.)
    fn sounds(&self, Sound(name, volume, pitch): Sound, source: Source, at: [f64; 3]) -> Packet {
        let p = self.p("sound").var(0).text(format!("minecraft:{name}").as_bytes()).yes(false).var(source as i32);
        let form = at.iter().fold(0i64, |all, v| all.wrapping_mul(31).wrapping_add((v * 1000.0) as i64));
        at.iter().fold(p, |p, v| p.int((v * 8.0) as i32)).float(volume).float(pitch).long(form)
    }
    fn noise(&self, state: u16) -> Option<Noise> {
        self.n.noises.of(state)
    }
    fn flies_off(&self, thing: &Thing) -> Option<Sound> {
        Some(match self.kind(thing) {
            "arrow" | "spectral_arrow" => Sound("entity.arrow.shoot", 1.0, 1.2),
            "trident" => Sound("item.trident.throw", 1.0, 1.0),
            "ender_pearl" => Sound("entity.ender_pearl.throw", 0.5, 0.4),
            "snowball" => Sound("entity.snowball.throw", 0.5, 0.4),
            "egg" => Sound("entity.egg.throw", 0.5, 0.4),
            "splash_potion" => Sound("entity.splash_potion.throw", 0.5, 0.4),
            "lingering_potion" => Sound("entity.lingering_potion.throw", 0.5, 0.4),
            "experience_bottle" => Sound("entity.experience_bottle.throw", 0.5, 0.4),
            "wind_charge" => Sound("entity.wind_charge.throw", 0.5, 0.4),
            "firework_rocket" => Sound("entity.firework_rocket.launch", 3.0, 1.0),
            "small_fireball" | "fireball" => Sound("item.firecharge.use", 1.0, 1.0),
            "tnt" => Sound("entity.tnt.primed", 1.0, 1.0),
            _ => return None,
        })
    }
    fn bursts(&self, thing: &Thing) -> Option<Sound> {
        Some(match self.kind(thing) {
            "splash_potion" | "lingering_potion" => Sound("entity.splash_potion.break", 1.0, 0.95),
            "wind_charge" => Sound("entity.wind_charge.wind_burst", 1.0, 1.0),
            "tnt" | "end_crystal" | "fireball" => Sound("entity.generic.explode", 4.0, 0.7),
            _ => return None,
        })
    }
    fn charges(&self, with: &Item) -> bool {
        with.id > 0 && self.n.is("item", "spears", with.id)
    }
    fn hits(&self, with: &Item, how: Blow) -> Option<Sound> {
        let is = |tag: &str| self.n.is("item", tag, with.id);
        let name = match how {
            _ if with.id > 0 && is("spears") => "item.spear.hit",
            Blow::FromAbove(true) if with.id == self.n.number("item mace") => "item.mace.smash_ground",
            Blow::FromAbove(false) if with.id == self.n.number("item mace") => "item.mace.smash_air",
            Blow::FromAbove(_) | Blow::Falling => "entity.player.attack.crit",
            Blow::Running => "entity.player.attack.knockback",
            Blow::Standing if with.id > 0 && is("swords") => "entity.player.attack.sweep",
            Blow::Standing => "entity.player.attack.strong",
        };
        Some(Sound(name, 1.0, 1.0))
    }

    fn says(&self, line: &[u8]) -> Packet {
        self.p("system_chat").line(line).yes(false)
    }
    fn tells(&self, line: &[u8]) -> Packet {
        self.p("system_chat").line(line).yes(true)
    }
    fn progress(&self, part: f32) -> Packet {
        self.p("set_experience").float(part).var(0).var(0)
    }

    fn hears(&self, packet: &[u8]) -> Option<Heard> {
        let mut r = Read(packet);
        let kind = r.var()?;
        let is = |name| self.n.hears(name) == Some(kind);
        Some(match () {
            () if is("chat") || is("chat_command") => Heard::Line(r.text()?.to_vec()),
            () if is("attack") || is("interact") => Heard::On(i32::try_from(r.var()?).ok()?),
            () if is("move_player_pos") || is("move_player_pos_rot") => {
                Heard::At([r.double()?, r.double()?, r.double()?])
            }
            () if is("player_action") => {
                let what = i32::try_from(r.var()?).ok()?;
                let throws = ["drops_all", "drops", "swaps"].map(|n| self.n.number(&format!("number {n}")));
                return throws.contains(&what).then_some(Heard::Threw);
            }
            // (Either hand: what a press does to both is one press.)
            () if is("use_item") || is("use_item_on") => Heard::Used,
            () if is("set_carried_item") => Heard::Hand(r.short()?),
            // Forward, backward, left, right, up, down.
            () if is("player_input") => return (r.byte()? & 32 != 0).then_some(Heard::Sneaks),
            () if is("container_click") => {
                let (window, _) = (r.var()?, r.var()?);
                Heard::Clicked(i32::try_from(window).ok()?, r.short()?, r.byte()?)
            }
            () => return None,
        })
    }
}
