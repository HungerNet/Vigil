//! Two players who fight, each in a game of their own, over connections as they are: what one sends arrives later, in the order in which it was
//! sent, and when something is lost on the way, all that comes after it waits until it was sent again. The server passes on where everybody is,
//! every second tick, and what they do at once. That is what the engine sees.
//!
//! What software does to such a fight is only this: it holds back what goes over one of these lines ([`Software`]), as it was seen to do in a
//! world of our own on 2026-12-24.

use std::collections::VecDeque;

use vigil_detection::engine::Engine;
use vigil_detection::rules::{Combat, Game, Rules};
use vigil_detection::types::{BoxAabb, Vec3, mc, yaw_towards};
use vigil_testgen::rng::Mt19937;
use vigil_testgen::sim::{Sim, setup_local, v3};

use super::sim::World;

/// A connection: how many ticks everything takes in each direction, how often something is lost, and how many ticks it takes to come again.
#[derive(Clone, Copy, Debug)]
pub struct Net {
    pub way: i32,
    pub lost: f64,
    pub again: i32,
}

/// Hardly anything is ever lost.
pub const GOOD: Net = Net { way: 1, lost: 0.0005, again: 5 };

/// One direction of a connection.
struct Line<T> {
    net: Net,
    on_the_way: VecDeque<(i32, T)>,
}

impl<T> Line<T> {
    fn new(net: Net) -> Line<T> {
        Line { net, on_the_way: VecDeque::new() }
    }
    fn send(&mut self, now: i32, what: T, dice: &mut Mt19937) {
        let late = if dice.canonical() < self.net.lost { self.net.again } else { 0 };
        let after = self.on_the_way.back().map_or(0, |x| x.0);
        self.on_the_way.push_back((after.max(now + self.net.way + late), what));
    }
    fn arrived(&mut self, now: i32) -> Option<T> {
        self.on_the_way.front().is_some_and(|x| x.0 <= now).then(|| self.on_the_way.pop_front().expect("one").1)
    }
}

/// What a cheat client does for somebody.
#[derive(Clone, Copy, Debug, Default)]
pub struct Software {
    /// A push waits for so many ticks, with this chance (KnockbackDelay).
    pub push_waits: Option<(i32, f64)>,
    /// Where the opponent is arrives so many ticks later (BackTrack).
    pub opponent_waits: i32,
    /// What they do is sent so many ticks later, and all of it with a hit (FakeLag).
    pub sends_late: i32,
    /// What they do is held back for so many ticks and then sent at once, over and over (Blink).
    pub blinks: i32,
    /// No software at all: once every twenty seconds nothing goes over their connection for so many ticks, neither there nor back.
    pub cut_off: i32,
    /// So much of a push is left after its first tick: along the ground, and up (Velocity).
    pub velocity: Option<(f64, f64)>,
    /// So much of a push is taken at all: along the ground, and up (Velocity, in other clients).
    pub takes: Option<(f64, f64)>,
    /// A push does nothing at all, with this chance (Velocity).
    pub cancels: f64,
    /// The sword goes up right before the opponent can hit again, and down after it (BlockHit, "Predict").
    pub blocks_in_time: bool,
}

/// How somebody plays.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    /// Runs away for two seconds of five.
    pub flees: bool,
    /// Jumps again and again while the opponent is near, for hits from above.
    pub hops: bool,
    /// Jumps when a push arrives, with this chance.
    pub jump_resets: f64,
    /// Blocks right after a hit of their own, with this chance, and at any other time in so many ticks out of a thousand.
    pub blockhits: f64,
    pub blocks: f64,
    /// How much less a push does to them in new versions: a tenth for each piece of netherite that they wear.
    pub resists: f64,
}

pub const PLAIN: Way = Way { flees: false, hops: false, jump_resets: 0.0, blockhits: 0.0, blocks: 0.0, resists: 0.0 };

/// What one tick of somebody's game sends.
#[derive(Clone, Copy)]
struct Sent {
    at: Vec3,
    /// Where they look: at the opponent, as far as they see them.
    looks: Vec3,
    ground: bool,
    swings: bool,
    /// A hit, and whether they sprinted.
    hits: Option<bool>,
    blocks: bool,
}

/// What the server tells somebody's game.
#[derive(Clone, Copy)]
enum Told {
    Push(Vec3),
    Opponent(Vec3),
}

struct Fighter {
    way: Way,
    software: Software,
    /// Their own game: where they really are.
    home: Sim,
    out: Line<Sent>,
    into: Line<Told>,
    /// What the software holds back.
    held: VecDeque<Sent>,
    pushes: VecDeque<(i32, Vec3)>,
    opponents: VecDeque<(i32, Vec3)>,
    /// Where they see their opponent.
    sees: Vec3,
    aside: f64,
    turns_at: i32,
    last_hit: i32,
    blocks_until: i32,
    cut: bool,
    /// Where the server has them, and until when nobody can hurt them.
    server: Sent,
    safe_until: i32,
}

/// What an observer is shown of one of them.
#[derive(Clone, Copy)]
enum Shown {
    At(usize, Vec3, bool, Vec3),
    Swing(usize),
    Hurt(usize),
    Blocks(usize, bool),
}

/// What a hit does to somebody whom it reaches in the direction `away`, and who resists it by this part (`LivingEntity.knockback`).
fn push(game: Game, away: Vec3, sprinting: bool, on_ground: bool, resists: f64) -> Vec3 {
    let rest = 1.0 - resists;
    let (flat, up) = match (game == Game::V1_8_9, sprinting) {
        (true, true) => (0.9, 0.5),
        (true, false) => (0.4, 0.4),
        // The second push of a sprinting hit leaves half of the first; and nobody in the air is lifted.
        // (Who stands is pulled down by 0.0784 all the while, and half of that is left as well.)
        (false, true) => (0.7 * rest, if on_ground { (0.7 * rest - 0.0196).min(0.4) } else { 0.0 }),
        (false, false) => (0.4 * rest, if on_ground { 0.4 * rest - 0.0392 } else { 0.0 }),
    };
    let away = away * (flat / away.length().max(1e-6));
    v3(away.x, up, away.z)
}

/// A fight between two, seen by somebody else.
pub struct Duel {
    game: Game,
    pub w: World,
    pub who: [usize; 2],
    fighters: [Fighter; 2],
    observer: Line<Vec<Shown>>,
    dice: Mt19937,
    now: i32,
}

/// In how many steps to a block the server tells where somebody is.
fn steps(game: Game) -> f64 {
    if game == Game::V1_8_9 { 32.0 } else { 4096.0 }
}

/// Old versions fight as they always did, and new ones with a pause after each attack.
pub fn world(game: Game) -> World {
    let mut w = World::with(Engine::of(game));
    let combat = if game == Game::V1_8_9 { Combat::OneEight } else { Combat::Modern };
    w.engine.set_rules(Rules { game, trial_alerts: true, combat });
    let mut me = Sim::new(1, "Observer");
    setup_local(&mut me);
    w.add(me);
    w
}

impl Duel {
    /// The first of them is who the test is about. `observer`: the connection of who watches.
    pub fn new(game: Game, seed: u32, nets: [Net; 2], observer: Net, software: Software, ways: [Way; 2]) -> Duel {
        let mut w = world(game);
        let who = [w.add(Sim::new(2, "First")), w.add(Sim::new(3, "Second"))];
        let places = [v3(0.0, 64.0, 0.0), v3(0.0, 64.0, 3.0)];
        let fighter = |i: usize| {
            let mut home = Sim::new(9, "");
            home.set_pos(places[i]);
            Fighter {
                way: ways[i],
                software: if i == 0 { software } else { Software::default() },
                home,
                out: Line::new(nets[i]),
                into: Line::new(nets[i]),
                held: VecDeque::new(),
                pushes: VecDeque::new(),
                opponents: VecDeque::new(),
                sees: places[1 - i],
                aside: 40.0,
                turns_at: 0,
                last_hit: -100,
                blocks_until: 0,
                cut: false,
                server: Sent {
                    at: places[i],
                    looks: places[1 - i],
                    ground: true,
                    swings: false,
                    hits: None,
                    blocks: false,
                },
                safe_until: 0,
            }
        };
        let fighters = [fighter(0), fighter(1)];
        for i in 0..2 {
            w[who[i]].set_pos(places[i]);
            w[who[i]].steps = steps(game);
        }
        Duel { game, w, who, fighters, observer: Line::new(observer), dice: Mt19937::new(seed), now: 0 }
    }

    pub fn run(&mut self, ticks: i32) {
        for _ in 0..ticks {
            self.now += 1;
            for i in 0..2 {
                self.play(i);
            }
            self.serve();
            self.show();
        }
    }

    /// Where one of them really is, how they move there, and whether they stand on the ground.
    pub fn real(&self, i: usize) -> String {
        let h = &self.fighters[i].home;
        format!(
            "{:.2} v ({:+.2} {:+.2} {:+.2}) {}",
            h.f.pos[1] - 64.0,
            h.motion.x,
            h.motion.y,
            h.motion.z,
            h.f.on_ground
        )
    }

    pub fn count(&self, check: &str, indicator: &str) -> i32 {
        self.w.indicator_count(self.who[0], check, indicator)
    }

    /// One tick of somebody's own game.
    fn play(&mut self, i: usize) {
        let (now, dice) = (self.now, &mut self.dice);
        let f = &mut self.fighters[i];
        let cut_off = now % 400 < f.software.cut_off;
        while let Some(told) = if cut_off { None } else { f.into.arrived(now) } {
            match told {
                Told::Push(_) if f.software.cancels > 0.0 && dice.canonical() < f.software.cancels => {}
                Told::Push(p) => {
                    let waits = f.software.push_waits.filter(|x| dice.canonical() < x.1).map_or(0, |x| x.0);
                    f.pushes.push_back((now + waits, p));
                }
                Told::Opponent(p) => f.opponents.push_back((now + f.software.opponent_waits, p)),
            }
        }
        while f.opponents.front().is_some_and(|x| x.0 <= now) {
            f.sees = f.opponents.pop_front().expect("one").1;
        }

        // Where to: around the opponent, or away from them.
        if now >= f.turns_at {
            f.aside = dice.canonical() * 140.0 - 70.0;
            f.turns_at = now + 8 + (dice.canonical() * 25.0) as i32;
        }
        let here = f.home.pos();
        let far = (f.sees - here).horizontal_length();
        f.home.move_yaw = yaw_towards(&here, &f.sees)
            + if f.way.flees && now % 100 < 45 {
                180.0 + f.aside * 0.3
            } else if far > 3.2 {
                f.aside * 0.3
            } else {
                f.aside + if far < 2.0 { 90.0 } else { 0.0 }
            };
        let mut jumps = dice.canonical() < 0.012 || f.way.hops && far < 4.5;
        if f.cut {
            let (flat, up) = f.software.velocity.expect("cut by software");
            f.home.motion = v3(f.home.motion.x * flat, f.home.motion.y * up, f.home.motion.z * flat);
            f.cut = false;
        }
        if f.pushes.front().is_some_and(|x| x.0 <= now) {
            let push = f.pushes.pop_front().expect("one").1;
            let (flat, up) = f.software.takes.unwrap_or((1.0, 1.0));
            f.home.motion = v3(push.x * flat, push.y * up, push.z * flat);
            f.cut = f.software.velocity.is_some();
            if dice.canonical() < f.way.jump_resets && f.home.f.on_ground {
                jumps = true;
            }
        }
        f.home.step(1.0, jumps);

        // The sword.
        let blocks = if f.software.blocks_in_time {
            (f.safe_until - 2..f.safe_until + 2).contains(&(now + 1))
        } else {
            now < f.blocks_until
        };
        // (Who blocks cannot swing. In new versions they wait until the next attack is as strong as the last.)
        let ready = self.game == Game::V1_8_9 || now - f.last_hit >= 12;
        let clicks = !blocks && ready && dice.canonical() < 0.5;
        let eye = f.home.pos() + v3(0.0, mc::EYE_HEIGHT, 0.0);
        let body = vigil_detection::body::of_1_8_9(&f.home.f);
        let reached = BoxAabb::player(&f.sees, &body, mc::HITBOX_BORDER).distance_to(&eye) <= mc::VANILLA_REACH;
        let hit = (clicks && reached).then_some(now - f.last_hit >= 8);
        if hit.is_some() {
            // (Every hit while they sprint slows them down.)
            f.home.motion = v3(f.home.motion.x * 0.6, f.home.motion.y, f.home.motion.z * 0.6);
            f.last_hit = now;
        }
        if hit.is_some() && dice.canonical() < f.way.blockhits || dice.canonical() < f.way.blocks / 1000.0 {
            f.blocks_until = now + 3;
        }
        let sent =
            Sent { at: f.home.pos(), looks: f.sees, ground: f.home.f.on_ground, swings: clicks, hits: hit, blocks };

        // Out.
        f.held.push_back(sent);
        let all = if cut_off {
            false
        } else if f.software.blinks > 0 {
            f.held.len() as i32 >= f.software.blinks
        } else {
            hit.is_some() || f.software.sends_late == 0
        };
        while !cut_off && f.held.len() as i32 > f.software.sends_late.max(f.software.blinks)
            || all && !f.held.is_empty()
        {
            let one = f.held.pop_front().expect("one");
            f.out.send(now, one, dice);
        }
    }

    /// One tick of the server.
    fn serve(&mut self) {
        let (now, dice) = (self.now, &mut self.dice);
        let mut shown = Vec::new();
        for i in 0..2 {
            while let Some(sent) = self.fighters[i].out.arrived(now) {
                if sent.blocks != self.fighters[i].server.blocks {
                    shown.push(Shown::Blocks(i, sent.blocks));
                }
                self.fighters[i].server = sent;
                if sent.swings {
                    shown.push(Shown::Swing(i));
                }
                let (here, there) = (sent.at, self.fighters[1 - i].server.at);
                let away = (there - here).horizontal();
                let victim = &mut self.fighters[1 - i];
                let Some(sprinting) = sent.hits.filter(|_| now >= victim.safe_until && away.length() < 6.0) else {
                    continue;
                };
                victim.safe_until = now + 10;
                shown.push(Shown::Hurt(1 - i));
                let push = push(self.game, away, sprinting, victim.server.ground, victim.way.resists);
                victim.into.send(now, Told::Push(push), dice);
            }
        }
        if now % 2 == 0 {
            for i in 0..2 {
                let s = self.fighters[i].server;
                shown.push(Shown::At(i, s.at, s.ground, s.looks));
                self.fighters[1 - i].into.send(now, Told::Opponent(s.at), dice);
            }
        }
        self.observer.send(now, shown, dice);
    }

    /// One tick of who watches.
    fn show(&mut self) {
        for i in self.who {
            self.w[i].tick_animations();
        }
        // (1.8.9 rounds down.)
        let round = |x: f64| if self.game == Game::V1_8_9 { (x * 32.0).floor() / 32.0 } else { x };
        while let Some(all) = self.observer.arrived(self.now) {
            for one in all {
                match one {
                    Shown::At(i, at, ground, looks) => {
                        let s = &mut self.w[self.who[i]];
                        s.set_pos(v3(round(at.x), round(at.y), round(at.z)));
                        s.f.on_ground = ground;
                        s.look_at_pos(looks);
                    }
                    Shown::Swing(i) => self.w[self.who[i]].swing(),
                    Shown::Hurt(i) => self.w[self.who[i]].hurt(),
                    Shown::Blocks(i, blocks) => self.w[self.who[i]].f.blocking = blocks,
                }
            }
        }
        self.w.frame();
    }
}
