//! Plays a film for the game, to look at it: `film serve FILE [PORT]`; `film demo FILE` makes a small one that nobody played.

use vigil_formats::film::{self, Head, Item, Look, Place, SNEAKS, SPRINTS, Section, Who, Writer};
use vigil_runtime::film::{PORT, Server};

fn demo() -> Vec<u8> {
    let head =
        Head { game: b"1.8.9".to_vec(), server: b"Hypixel".to_vec(), mode: b"BED WARS".to_vec(), started_epoch_ms: 0 };
    let mut w = Writer::new(Vec::new(), &head).expect("in memory");
    for (x, z) in (-3..3).flat_map(|x| (-3..3).map(move |z| (x, z))) {
        let mut s: Section = [0; 4096];
        for i in 0..256 {
            s[3840 + i] = if (i / 16 + i % 16) % 5 == 0 { 121 << 4 } else { 2 << 4 };
        }
        w.section((x, z, 3), &s);
        if (x, z) == (0, 1) {
            let mut wall: Section = [0; 4096];
            for i in 0..32 {
                wall[i / 8 * 256 + i % 8 + 4] = 35 << 4 | if i / 8 % 2 == 0 { 11 } else { 14 };
            }
            w.section((x, z, 4), &wall);
        }
    }
    let worn = |color: u32, held: i32| {
        let leather = |id| Item { id, data: 0, color: Some(color), shines: false };
        let steel = |id| Item { id, data: 0, color: None, shines: true };
        [Item { id: held, ..Item::default() }, steel(309), steel(308), leather(299), leather(298)]
    };
    let names: [&[u8]; 3] = [b"You", b"Morrow", b"Kestrel"];
    for (id, name) in (0..3).zip(names) {
        let who = Who { id, name: name.to_vec(), local: id == 0, ..Who::default() };
        w.comes(&who, Place::new([8.0, 64.0, -6.0], 0.0, 0.0), Look::default());
    }
    for n in 0..1200 {
        w.tick(1).expect("in memory");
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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["demo", file] => std::fs::write(file, demo()).expect("written"),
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
        _ => eprintln!("film demo FILE | film serve FILE [PORT]"),
    }
}
