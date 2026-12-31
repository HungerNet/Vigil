//! Plays a film for the game, to look at it: `film serve FILE [PORT]`; `film demo FILE` and `film demo26 FILE` make small ones that nobody
//! played, and `film about FILE` says what is in one.

use vigil_formats::film::{
    self, Board, GLIDES, Head, Item, Look, Place, Row, SNEAKS, SPRINTS, Section, Thing, Who, Writer,
};
use vigil_runtime::film::{PORT, Server};

/// The board and the list of players at this tick: two of them are in the world too. `text`: as the version writes one.
fn beside(w: &mut Writer<Vec<u8>>, n: i32, text: impl Fn(&str) -> Vec<u8>) {
    if n % 100 != 0 {
        return;
    }
    let names = ["You", "Morrow", "Kestrel", "Somebody", "Another"];
    for (i, name) in (0..).zip(names) {
        let shown = text(&format!("\u{a7}{}{name}", if i % 2 == 0 { 'b' } else { 'c' }));
        w.row(i as u32, &Row { uuid: vec![i as u8], name: name.into(), shown, ping: 20 + i * 150 + n / 100 });
    }
    let order: &[u32] = if n / 100 % 4 == 3 { &[1, 0, 2, 3] } else { &[0, 2, 4, 1, 3] };
    w.tab(&text("\u{a7}bVigil\n\u{a7}7a demo"), &text(&format!("\u{a7}e{} of them", order.len())), order);
    let line = |name: &str, right: i32| (text(name), text(&right.to_string()));
    let mut board = Board {
        title: text("\u{a7}e\u{a7}lBED WARS"),
        lines: vec![line("\u{a7}7a very long line that needs all three parts", 5)],
    };
    board.lines.extend([line("", 4), line(&format!("Kills: \u{a7}a{}", n / 100), 3), line("", 2)]);
    if n / 100 % 2 == 0 {
        board.lines.push(line("\u{a7}cRed: \u{a7}a\u{2714}", 1));
    }
    w.board(&if n / 100 % 5 == 4 { Board::default() } else { board });
}

fn demo() -> Vec<u8> {
    let head =
        Head { game: b"1.8.9".to_vec(), server: b"Hypixel".to_vec(), mode: b"BED WARS".to_vec(), ..Head::default() };
    let mut w = Writer::new(Vec::new(), &head).expect("in memory");
    for (x, z) in (-3..3).flat_map(|x| (-3..3).map(move |z| (x, z))) {
        let mut s: Section = [0; 4096];
        for i in 0..256 {
            s[3840 + i] = if (i / 16 + i % 16) % 5 == 0 { 121 << 4 } else { 2 << 4 };
        }
        w.section((x, z, 3), &s).expect("in memory");
        if (x, z) == (0, 1) {
            let mut wall: Section = [0; 4096];
            for i in 0..32 {
                wall[i / 8 * 256 + i % 8 + 4] = 35 << 4 | if i / 8 % 2 == 0 { 11 } else { 14 };
            }
            w.section((x, z, 4), &wall).expect("in memory");
        }
    }
    let worn = |color: u32, held: i32| {
        let leather = |id| Item { id, data: 0, color: Some(color), shines: false };
        let steel = |id| Item { id, data: 0, color: None, shines: true };
        [Item { id: held, ..Item::default() }, steel(309), steel(308), leather(299), leather(298), Item::default()]
    };
    let names: [&[u8]; 3] = [b"You", b"Morrow", b"Kestrel"];
    for (id, name) in (0..3).zip(names) {
        let who = Who { id, name: name.to_vec(), local: id == 0, uuid: vec![id as u8], ..Who::default() };
        w.comes(&who, Place::new([8.0, 64.0, -6.0], 0.0, 0.0), Look::default());
    }
    for n in 0..1200 {
        w.tick(1).expect("in memory");
        beside(&mut w, n, |t| t.into());
        let a = f64::from(n) * 0.08;
        let hop = 1.2 * (a * 2.0).sin().max(0.0);
        w.is(
            0,
            Place::new([8.0 + a.sin() * 3.0, 64.0, -6.0], a.sin() as f32 * 40.0, 5.0),
            Look { flags: 0, items: worn(0x33_4CB2, 35) },
        );
        let at = [8.0 + 2.2 * a.cos(), 64.0 + hop, 8.0 + 2.2 * a.sin()];
        w.is(
            1,
            Place::new(at, a.to_degrees() as f32 + 90.0, 5.0),
            Look { flags: SPRINTS, items: worn(0x99_3333, 276) },
        );
        let at = [8.0 - 1.2 * a.cos(), 64.0, 8.0 - 1.2 * a.sin()];
        let flags = if n / 60 % 2 == 0 { SNEAKS } else { 0 };
        w.is(2, Place::new(at, a.to_degrees() as f32 - 90.0, 0.0), Look { flags, items: worn(0xFE_FE33, 267) });
        if n % 4 == 0 {
            w.swings(1);
        }
        if n % 10 == 0 {
            w.hurt(2);
        }
        if n % 20 == 0 && n < 400 {
            w.changes((0, 0, 3), &[(3840 + 15 * 16 + n as u16 / 20 % 16, 35 << 4 | 5)]);
        }
        if n == 400 || n == 900 {
            w.mark(1, "Reach \u{b7} hit from 3.9 blocks".as_bytes());
        }
    }
    w.end().expect("in memory")
}

/// The same for a later version, with what that has and 1.8.9 has not: depths, gliding, a shield. `n`: its numbers, as `main` says them.
fn modern_demo(version: &str, n: &[i32; 18]) -> Vec<u8> {
    let head = Head {
        game: version.into(),
        server: b"My SMP".to_vec(),
        mode: b"Survival".to_vec(),
        low: -4,
        ..Head::default()
    };
    let mut w = Writer::new(Vec::new(), &head).expect("in memory");
    // (Far from the middle of the world, as most of what is played.)
    let (cx, cz, x0, z0) = (125, -94, 2000.0, -1504.0);
    let [grass, stone, chest, sign, stairs, water, wool] = std::array::from_fn(|i| n[i] as u16);
    let [sword, shield, elytra, boots, leggings, chestplate, helmet, diamond] = std::array::from_fn(|i| n[i + 7]);
    let [dropped, villager, arrow] = std::array::from_fn(|i| n[i + 15] as u8);
    for (x, z) in (-6..6).flat_map(|x| (-6..6).map(move |z| (x, z))) {
        w.section((cx + x, cz + z, 0), &[stone; 4096]).expect("in memory");
        w.section((cx + x, cz + z, 7), &std::array::from_fn(|i| if i >= 3840 { grass } else { stone }))
            .expect("in memory");
        let mut s: Section = [0; 4096];
        // Many kinds of blocks, so that every way of packing them occurs.
        for i in 0..(x + 6) as u16 * 24 {
            s[2048 + usize::from(i)] = wool + i;
        }
        if (x, z) == (0, 1) {
            (s[0], s[2], s[4], s[6]) = (chest, sign, stairs, water);
        }
        w.section((cx + x, cz + z, 8), &s).expect("in memory");
    }
    w.sign([2002, 64, -1488], &[b"Shop".to_vec(), "Iron \u{b7} 10".into(), Vec::new(), "\u{1F5E1} Gold 3".into()]);
    let item = |id| Item { id, ..Item::default() };
    let worn = |color: u32, chest: i32, off: i32| {
        let leather = Item { id: chest, color: (chest == chestplate).then_some(color), ..Item::default() };
        let steel = Item { id: boots, shines: true, ..Item::default() };
        [
            item(sword),
            steel,
            item(leggings),
            leather,
            Item { id: helmet, color: Some(color), ..Item::default() },
            item(off),
        ]
    };
    let names: [&[u8]; 3] = [b"You", b"Morrow", b"Kestrel"];
    for (id, name) in (0..3).zip(names) {
        let who = Who { id, name: name.to_vec(), local: id == 0, uuid: vec![id as u8], ..Who::default() };
        w.comes(&who, Place::new([x0 + 8.0, 64.0, z0 + 2.0], 0.0, 0.0), Look::default());
    }
    let thing = |kind: u8, held: i32| Thing { kind, item: item(held) };
    // (A text in NBT; all of these are short, and without anything that Java writes in another way.)
    let text = |t: &str| [&[8, 0, t.len() as u8], t.as_bytes()].concat();
    for n in 0..2400 {
        w.tick(1).expect("in memory");
        beside(&mut w, n, text);
        let a = f64::from(n) * 0.05;
        w.is(
            0,
            Place::new([x0 + 8.0 + a.sin() * 3.0, 64.0, z0 + 2.0], a.sin() as f32 * 40.0, 5.0),
            Look { flags: 0, items: worn(0x33_4CB2, chestplate, 0) },
        );
        let at = [x0 + 8.0 + 3.0 * a.cos(), 64.0, z0 + 12.0 + 3.0 * a.sin()];
        let flags = if n / 60 % 2 == 0 { SNEAKS } else { SPRINTS };
        w.is(1, Place::new(at, a.to_degrees() as f32, 0.0), Look { flags, items: worn(0x99_3333, chestplate, shield) });
        let at = [x0 + 8.0 + 6.0 * (a * 2.0).cos(), 69.0, z0 + 14.0 + 6.0 * (a * 2.0).sin()];
        w.is(2, Place::new(at, (a * 2.0).to_degrees() as f32, 10.0), Look { flags: GLIDES, items: worn(0, elytra, 0) });
        w.thing(10, thing(dropped, diamond), Place::new([x0 + 4.5, 64.1, z0 + 14.5], 0.0, 0.0));
        w.thing(11, thing(villager, 0), Place::new([x0 + 12.5, 64.0, z0 + 16.5], 180.0, 0.0));
        let fly = f64::from(n % 60);
        if fly == 0.0 {
            w.thing_goes(12);
        } else if fly < 40.0 {
            w.thing(12, thing(arrow, 0), Place::new([x0 + fly * 0.6 - 4.0, 65.0 + fly * 0.05, z0 + 18.0], -90.0, 0.0));
        } else {
            w.thing_goes(12);
        }
        if n % 10 == 0 {
            w.swings(1);
        }
        if n % 30 == 0 {
            w.hurt(1);
        }
        if n % 20 == 0 {
            w.changes((cx, cz + 1, 8), &[(n as u16 / 20 % 16 + 48, wool + 14)]);
        }
        if n == 400 || n == 900 {
            w.mark(1, "Reach \u{b7} hit from 3.9 blocks".as_bytes());
            w.said(b"\xC2\xA7aMorrow\xC2\xA7f: gg everybody");
        }
    }
    w.end().expect("in memory")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["demo", file] => std::fs::write(file, demo()).expect("written"),
        // The numbers: grass, deepslate, a chest, a sign, stairs, water, white wool; a sword, a shield, an elytra, boots, leggings, a leather
        // chestplate and helmet, a diamond; a dropped item, a villager, an arrow.
        ["demo26", file, version, ref numbers @ ..] => {
            let numbers: Vec<i32> = numbers.iter().filter_map(|n| n.parse().ok()).collect();
            let film = modern_demo(version, numbers[..].try_into().expect("18 numbers"));
            std::fs::write(file, film).expect("written");
        }
        ["about", file] => {
            let film = film::read(&std::fs::read(file).expect("a file")).expect("a film");
            println!(
                "{:?}, {} ticks, {} sections, {} changes",
                film.head,
                film.ticks,
                film.world.len(),
                film.changes.len()
            );
            for a in &film.actors {
                let (places, looks) = (a.places.len(), &a.looks);
                println!("{:?}: {places} places, {} acts, {:?}", a.who, a.acts.len(), looks.last());
            }
            let kinds = film.things.iter().map(|t| (t.thing.kind, t.thing.item.id, t.from, t.to, t.places.len()));
            println!("{:?}\n{:?}\n{:?}", kinds.take(12).collect::<Vec<_>>(), film.signs, film.said);
            println!("{} boards, {} lists; at the end {:?}", film.boards.len(), film.tabs.len(), film.boards.last());
        }
        ["serve", file, ref port @ ..] => {
            let film = film::read(&std::fs::read(file).expect("a file")).expect("a film");
            println!(
                "{} ticks, {} players, {} sections, {} changes",
                film.ticks,
                film.actors.len(),
                film.world.len(),
                film.changes.len()
            );
            let port = port.first().and_then(|p| p.parse().ok()).unwrap_or(PORT);
            let server = Server::start(film, port).expect("a server");
            println!("{}", server.address());
            std::thread::park();
        }
        _ => eprintln!("film demo FILE | film demo26 FILE VERSION NUMBERS… | film about FILE | film serve FILE [PORT]"),
    }
}
