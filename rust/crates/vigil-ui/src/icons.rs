//! Vector iconography on a 20-unit grid with round-capped strokes, and the Vigil mark.

use crate::cpp::maxf;
use crate::gfx::{Color, Point, Rect, Renderer, pt};

macro_rules! icons {
    ($($name:ident),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Icon { $($name),* }
        impl Icon {
            /// Every icon in declaration order.
            pub const ALL: &'static [Icon] = &[$(Icon::$name),*];
            pub fn by_name(n: &str) -> Option<Icon> {
                match n { $(stringify!($name) => Some(Icon::$name),)* _ => None }
            }
        }
    };
}

icons!(
    Overview,
    Players,
    Checks,
    Utilities,
    Settings,
    Status,
    Evidence,
    Identity,
    Combat,
    Movement,
    World,
    KillAura,
    Reach,
    AutoClicker,
    Velocity,
    AutoBlock,
    Speed,
    BHop,
    NoSlow,
    KeepY,
    FlatScaffold,
    LegitScaff,
    Chat,
    Shop,
    Party,
    Queue,
    Search,
    Info,
    Reset,
    ChevronRight,
    ChevronDown,
    ChevronUp,
    ChevronLeft,
    Back,
    ArrowRight,
    Close,
    Check,
    Warning,
    Clock,
    Pin,
    Export,
    Folder,
    Bell,
    Palette,
    Database,
    Pulse,
    Target,
    Filter,
    Plus,
    Minus,
    Dot,
    Bolt,
    Spark,
    Report,
    Layers,
    Keyboard,
    Copy,
    Eye,
    TrendUp,
    TrendDown,
    Globe,
    Play,
    Plug,
    Chip,
    Mask,
    Shield,
    ShieldCheck,
    Bot,
    History,
    Records,
    Save,
    Import,
    Exempt,
    UserPlus,
    Sound,
    More,
    Trash,
    Edit,
    Accessibility,
    Pause,
    Picture,
    Move,
);

const PI: f32 = 3.141_592_65;

struct Pen<'a> {
    r: &'a mut Renderer,
    x: f32,
    y: f32,
    s: f32,
    w: f32,
    c: Color,
}

impl Pen<'_> {
    fn p(&self, gx: f32, gy: f32) -> Point {
        pt(self.x + gx * self.s, self.y + gy * self.s)
    }
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        let (x, y, s) = (self.x, self.y, self.s);
        self.r.line(x + x0 * s, y + y0 * s, x + x1 * s, y + y1 * s, self.w, self.c, true);
    }
    fn poly(&mut self, pts: &[(f32, f32)], closed: bool) {
        let v: Vec<Point> = pts.iter().map(|&(a, b)| self.p(a, b)).collect();
        self.r.polyline(&v, self.w, self.c, closed);
    }
    fn circle(&mut self, cx: f32, cy: f32, rad: f32) {
        let (x, y, s) = (self.x, self.y, self.s);
        self.r.ring(x + cx * s, y + cy * s, rad * s, self.w, self.c);
    }
    fn dot(&mut self, cx: f32, cy: f32, rad: f32) {
        let (x, y, s) = (self.x, self.y, self.s);
        self.r.circle(x + cx * s, y + cy * s, rad * s, self.c);
    }
    /// Degrees, 0 = up, clockwise.
    fn arc(&mut self, cx: f32, cy: f32, rad: f32, d0: f32, d1: f32) {
        let (x, y, s) = (self.x, self.y, self.s);
        self.r.arc(x + cx * s, y + cy * s, rad * s, self.w, d0 * PI / 180.0, d1 * PI / 180.0, self.c, true);
    }
    fn rrect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, rad: f32) {
        let (x, y, s, w) = (self.x, self.y, self.s, self.w);
        let rc = Rect::new(x + x0 * s - w * 0.5, y + y0 * s - w * 0.5, (x1 - x0) * s + w, (y1 - y0) * s + w);
        self.r.round_rect_stroke(rc, rad * s + w * 0.5, w, self.c);
    }
    fn frect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, rad: f32) {
        let (x, y, s) = (self.x, self.y, self.s);
        self.r.round_rect(Rect::new(x + x0 * s, y + y0 * s, (x1 - x0) * s, (y1 - y0) * s), rad * s, self.c);
    }
}

/// Goes on from the last point to the third one given, drawn towards the first two on the way.
fn curve(line: &mut Vec<(f32, f32)>, [b, c, d]: [(f32, f32); 3]) {
    let Some(&a) = line.last() else { return };
    for k in 1..=8 {
        let t = k as f32 / 8.0;
        let u = 1.0 - t;
        let at =
            |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
        line.push((at(a.0, b.0, c.0, d.0), at(a.1, b.1, c.1, d.1)));
    }
}

pub fn draw_icon(r: &mut Renderer, icon: Icon, x: f32, y: f32, size: f32, c: Color, stroke: f32) {
    let s = size / 20.0;
    let mut p = Pen { r, x, y, s, w: stroke * maxf(0.75, size / 20.0), c };
    use Icon::*;
    match icon {
        // A house.
        Overview => {
            p.poly(&[(2.8, 9.8), (10.0, 3.2), (17.2, 9.8)], false);
            p.poly(&[(4.8, 8.4), (4.8, 16.8), (15.2, 16.8), (15.2, 8.4)], false);
            p.poly(&[(8.0, 16.6), (8.0, 12.0), (12.0, 12.0), (12.0, 16.6)], false);
        }
        Checks => {
            p.circle(10.0, 10.0, 6.2);
            p.line(10.0, 1.8, 10.0, 5.0);
            p.line(10.0, 15.0, 10.0, 18.2);
            p.line(1.8, 10.0, 5.0, 10.0);
            p.line(15.0, 10.0, 18.2, 10.0);
            p.dot(10.0, 10.0, 1.4);
        }
        Evidence => {
            p.poly(&[(5.0, 2.5), (12.0, 2.5), (15.5, 6.0), (15.5, 17.5), (5.0, 17.5)], true);
            p.poly(&[(12.0, 2.5), (12.0, 6.0), (15.5, 6.0)], false);
            p.line(7.5, 10.0, 13.0, 10.0);
            p.line(7.5, 13.5, 11.0, 13.5);
            p.dot(7.6, 6.6, 1.2);
        }
        Players => {
            p.circle(10.0, 7.0, 3.3);
            p.arc(10.0, 18.5, 6.5, -62.0, 62.0);
        }
        Utilities => {
            p.rrect(3.0, 3.0, 8.6, 8.6, 1.8);
            p.rrect(11.4, 3.0, 17.0, 8.6, 1.8);
            p.rrect(3.0, 11.4, 8.6, 17.0, 1.8);
            p.frect(11.4, 11.4, 17.0, 17.0, 1.8);
        }
        Settings => {
            p.line(5.0, 3.0, 5.0, 17.0);
            p.line(10.0, 3.0, 10.0, 17.0);
            p.line(15.0, 3.0, 15.0, 17.0);
            p.dot(5.0, 12.5, 2.1);
            p.dot(10.0, 6.5, 2.1);
            p.dot(15.0, 10.5, 2.1);
        }
        Status => {
            p.rrect(2.5, 4.0, 17.5, 16.0, 3.0);
            p.poly(&[(5.0, 10.5), (7.4, 10.5), (8.8, 7.0), (11.2, 13.5), (12.6, 10.5), (15.0, 10.5)], false);
        }
        Identity => {
            p.rrect(2.5, 4.5, 17.5, 15.5, 2.2);
            p.circle(7.2, 9.0, 1.9);
            p.arc(7.2, 15.0, 3.2, -60.0, 60.0);
            p.line(11.5, 8.5, 15.0, 8.5);
            p.line(11.5, 11.5, 14.0, 11.5);
        }
        Combat | Target => {
            p.circle(10.0, 10.0, 7.0);
            p.circle(10.0, 10.0, 3.2);
            p.dot(10.0, 10.0, 0.9);
        }
        Movement => {
            p.arc(10.0, 15.0, 7.0, -75.0, 75.0);
            p.poly(&[(14.6, 6.6), (17.2, 9.0), (16.6, 5.2)], false);
            p.dot(3.3, 13.3, 1.3);
        }
        World => {
            p.poly(&[(10.0, 2.6), (16.6, 6.3), (16.6, 13.7), (10.0, 17.4), (3.4, 13.7), (3.4, 6.3)], true);
            p.poly(&[(3.4, 6.3), (10.0, 10.0), (16.6, 6.3)], false);
            p.line(10.0, 10.0, 10.0, 17.4);
        }
        KillAura => {
            p.circle(10.0, 10.0, 2.6);
            p.arc(10.0, 10.0, 7.0, 20.0, 160.0);
            p.arc(10.0, 10.0, 7.0, 200.0, 340.0);
            p.dot(10.0, 3.0, 1.4);
            p.dot(10.0, 17.0, 1.4);
        }
        Reach => {
            p.line(3.0, 10.0, 17.0, 10.0);
            p.line(3.0, 6.5, 3.0, 13.5);
            p.line(17.0, 6.5, 17.0, 13.5);
            p.line(7.0, 8.5, 7.0, 11.5);
            p.line(10.0, 8.0, 10.0, 12.0);
            p.line(13.0, 8.5, 13.0, 11.5);
        }
        AutoClicker => {
            p.poly(
                &[(6.0, 6.0), (6.0, 17.0), (9.0, 14.0), (11.5, 18.5), (13.0, 17.8), (10.6, 13.3), (14.6, 13.3)],
                true,
            );
            p.line(10.5, 2.2, 10.5, 4.2);
            p.line(15.2, 4.3, 13.8, 5.7);
            p.line(17.2, 8.8, 15.2, 8.8);
        }
        Velocity => {
            p.line(16.0, 3.0, 16.0, 17.0);
            p.line(3.0, 10.0, 12.5, 10.0);
            p.poly(&[(9.5, 6.8), (12.8, 10.0), (9.5, 13.2)], false);
        }
        AutoBlock => {
            p.poly(&[(6.0, 4.0), (4.0, 4.0), (4.0, 16.0), (6.0, 16.0)], false);
            p.poly(&[(14.0, 4.0), (16.0, 4.0), (16.0, 16.0), (14.0, 16.0)], false);
            p.line(10.0, 5.0, 10.0, 15.0);
        }
        Speed => {
            p.arc(10.0, 12.0, 7.0, -110.0, 110.0);
            p.line(10.0, 12.0, 14.2, 7.4);
            p.dot(10.0, 12.0, 1.3);
        }
        BHop => {
            p.arc(6.5, 15.0, 3.5, -90.0, 90.0);
            p.arc(13.5, 15.0, 3.5, -90.0, 90.0);
            p.line(2.0, 17.5, 18.0, 17.5);
            p.dot(16.8, 8.0, 1.3);
        }
        NoSlow => {
            p.poly(
                &[
                    (8.0, 3.0),
                    (8.0, 8.0),
                    (4.2, 15.2),
                    (5.2, 17.0),
                    (14.8, 17.0),
                    (15.8, 15.2),
                    (12.0, 8.0),
                    (12.0, 3.0),
                ],
                false,
            );
            p.line(7.0, 3.0, 13.0, 3.0);
            p.line(6.2, 12.5, 13.8, 12.5);
        }
        KeepY => {
            p.rrect(3.0, 12.0, 8.0, 17.0, 1.0);
            p.rrect(8.0, 12.0, 13.0, 17.0, 1.0);
            p.rrect(13.0, 12.0, 17.5, 17.0, 1.0);
            p.line(3.0, 7.0, 17.5, 7.0);
            p.dot(10.0, 7.0, 1.5);
        }
        FlatScaffold => {
            p.rrect(2.5, 12.0, 7.5, 17.0, 1.0);
            p.rrect(7.5, 12.0, 12.5, 17.0, 1.0);
            p.line(4.0, 7.0, 15.5, 7.0);
            p.poly(&[(13.0, 4.5), (15.8, 7.0), (13.0, 9.5)], false);
        }
        LegitScaff => {
            p.rrect(3.0, 4.0, 17.0, 16.0, 3.0);
            p.poly(
                &[(10.0, 6.5), (13.6, 10.2), (11.6, 10.2), (11.6, 13.2), (8.4, 13.2), (8.4, 10.2), (6.4, 10.2)],
                true,
            );
        }
        Chat => {
            p.poly(&[(3.0, 4.0), (17.0, 4.0), (17.0, 13.5), (9.0, 13.5), (5.5, 16.8), (5.5, 13.5), (3.0, 13.5)], true);
            p.line(6.0, 7.6, 14.0, 7.6);
            p.line(6.0, 10.4, 11.5, 10.4);
        }
        Shop => {
            p.poly(&[(4.0, 7.0), (16.0, 7.0), (15.2, 17.0), (4.8, 17.0)], true);
            p.arc(10.0, 7.0, 3.0, -90.0, 90.0);
        }
        Party => {
            p.circle(7.5, 7.0, 2.6);
            p.arc(7.5, 17.0, 5.2, -60.0, 60.0);
            p.circle(13.6, 6.2, 2.2);
            p.arc(13.6, 15.4, 4.4, 10.0, 62.0);
        }
        Queue => {
            p.rrect(2.5, 7.0, 6.5, 13.0, 1.2);
            p.rrect(8.0, 7.0, 12.0, 13.0, 1.2);
            p.frect(13.5, 7.0, 17.5, 13.0, 1.2);
            p.line(2.5, 16.0, 17.5, 16.0);
        }
        Search => {
            p.circle(8.6, 8.6, 5.2);
            p.line(12.5, 12.5, 16.8, 16.8);
        }
        Info => {
            p.circle(10.0, 10.0, 7.5);
            p.line(10.0, 9.0, 10.0, 14.0);
            p.dot(10.0, 6.3, 1.1);
        }
        Reset => {
            p.arc(10.0, 10.0, 7.0, 90.0, 405.0);
            p.line(14.95, 5.05, 17.0, 7.1);
            p.poly(&[(17.0, 3.2), (17.0, 7.1), (13.1, 7.1)], false);
        }
        ChevronRight => p.poly(&[(8.0, 5.0), (13.0, 10.0), (8.0, 15.0)], false),
        ChevronLeft => p.poly(&[(12.0, 5.0), (7.0, 10.0), (12.0, 15.0)], false),
        ChevronDown => p.poly(&[(5.0, 8.0), (10.0, 13.0), (15.0, 8.0)], false),
        ChevronUp => p.poly(&[(5.0, 12.5), (10.0, 7.5), (15.0, 12.5)], false),
        Back => {
            p.line(4.0, 10.0, 16.0, 10.0);
            p.poly(&[(9.0, 5.0), (4.0, 10.0), (9.0, 15.0)], false);
        }
        ArrowRight => {
            p.line(4.0, 10.0, 16.0, 10.0);
            p.poly(&[(11.0, 5.0), (16.0, 10.0), (11.0, 15.0)], false);
        }
        Close => {
            p.line(5.5, 5.5, 14.5, 14.5);
            p.line(14.5, 5.5, 5.5, 14.5);
        }
        Check => p.poly(&[(4.5, 10.5), (8.3, 14.2), (15.5, 6.2)], false),
        Warning => {
            p.poly(&[(10.0, 3.0), (17.5, 16.5), (2.5, 16.5)], true);
            p.line(10.0, 8.0, 10.0, 11.6);
            p.dot(10.0, 14.0, 1.0);
        }
        Clock => {
            p.circle(10.0, 10.0, 7.3);
            p.poly(&[(10.0, 5.5), (10.0, 10.0), (13.2, 12.0)], false);
        }
        Pin => {
            p.line(7.2, 2.6, 12.8, 2.6);
            p.poly(
                &[
                    (8.4, 2.6),
                    (8.4, 8.2),
                    (5.6, 11.2),
                    (5.6, 12.8),
                    (14.4, 12.8),
                    (14.4, 11.2),
                    (11.6, 8.2),
                    (11.6, 2.6),
                ],
                false,
            );
            p.line(10.0, 12.8, 10.0, 17.8);
        }
        Export => {
            p.poly(&[(6.0, 8.0), (4.0, 8.0), (4.0, 16.5), (16.0, 16.5), (16.0, 8.0), (14.0, 8.0)], false);
            p.line(10.0, 3.0, 10.0, 12.0);
            p.poly(&[(6.8, 6.0), (10.0, 2.8), (13.2, 6.0)], false);
        }
        Folder => {
            p.poly(&[(3.0, 6.0), (3.0, 16.0), (17.0, 16.0), (17.0, 7.5), (10.0, 7.5), (8.5, 5.0), (3.0, 5.0)], true)
        }
        Bell => {
            p.poly(&[(5.0, 14.0), (5.8, 12.5), (5.8, 9.0)], false);
            p.arc(10.0, 9.0, 4.2, -90.0, 90.0);
            p.poly(&[(14.2, 9.0), (14.2, 12.5), (15.0, 14.0)], false);
            p.line(4.5, 14.0, 15.5, 14.0);
            p.arc(10.0, 15.2, 1.8, 100.0, 260.0);
        }
        // A painter's palette: round, with a bay at the lower right, and four colours on it.
        Palette => {
            let mut edge: Vec<(f32, f32)> = (0..=36)
                .map(|k| (180.0 + k as f32 * 7.5) * PI / 180.0)
                .map(|a| (10.0 + 7.5 * a.sin(), 10.0 - 7.5 * a.cos()))
                .collect();
            curve(&mut edge, [(17.5, 13.0), (15.6, 13.2), (13.8, 13.2)]);
            curve(&mut edge, [(11.6, 13.2), (11.0, 14.4), (11.6, 15.5)]);
            curve(&mut edge, [(12.0, 16.5), (11.4, 17.5), (10.0, 17.5)]);
            p.poly(&edge, false);
            p.dot(6.0, 10.9, 1.15);
            p.dot(7.3, 7.0, 1.15);
            p.dot(11.1, 5.6, 1.15);
            p.dot(14.3, 8.2, 1.15);
        }
        Database => {
            let mut lid = vec![(4.0, 5.0)];
            curve(&mut lid, [(4.0, 1.7), (16.0, 1.7), (16.0, 5.0)]);
            curve(&mut lid, [(16.0, 8.3), (4.0, 8.3), (4.0, 5.0)]);
            p.poly(&lid, false);
            let mut side = vec![(4.0, 5.0), (4.0, 15.0)];
            curve(&mut side, [(4.0, 18.3), (16.0, 18.3), (16.0, 15.0)]);
            side.push((16.0, 5.0));
            p.poly(&side, false);
            let mut middle = vec![(4.0, 10.0)];
            curve(&mut middle, [(4.0, 13.3), (16.0, 13.3), (16.0, 10.0)]);
            p.poly(&middle, false);
        }
        Pulse => p.poly(&[(2.0, 10.5), (6.0, 10.5), (8.0, 5.0), (11.5, 15.5), (13.5, 10.5), (18.0, 10.5)], false),
        Filter => {
            p.line(3.0, 5.5, 17.0, 5.5);
            p.line(5.5, 10.0, 14.5, 10.0);
            p.line(8.0, 14.5, 12.0, 14.5);
        }
        Plus => {
            p.line(10.0, 4.5, 10.0, 15.5);
            p.line(4.5, 10.0, 15.5, 10.0);
        }
        Minus => p.line(4.5, 10.0, 15.5, 10.0),
        Dot => p.dot(10.0, 10.0, 3.2),
        Bolt => p.poly(&[(11.5, 2.5), (5.0, 11.0), (9.6, 11.0), (8.5, 17.5), (15.0, 9.0), (10.4, 9.0)], true),
        Spark => {
            p.line(10.0, 2.5, 10.0, 6.5);
            p.line(10.0, 13.5, 10.0, 17.5);
            p.line(2.5, 10.0, 6.5, 10.0);
            p.line(13.5, 10.0, 17.5, 10.0);
            p.dot(10.0, 10.0, 1.6);
        }
        Report => {
            p.line(5.0, 3.0, 5.0, 17.5);
            p.poly(&[(5.0, 4.0), (15.5, 4.0), (13.0, 7.5), (15.5, 11.0), (5.0, 11.0)], false);
        }
        Layers => {
            p.poly(&[(10.0, 3.0), (17.0, 7.0), (10.0, 11.0), (3.0, 7.0)], true);
            p.poly(&[(3.0, 10.5), (10.0, 14.5), (17.0, 10.5)], false);
            p.poly(&[(3.0, 14.0), (10.0, 18.0), (17.0, 14.0)], false);
        }
        Keyboard => {
            p.rrect(2.0, 5.0, 18.0, 15.0, 2.2);
            for i in 0..4 {
                p.dot(5.2 + i as f32 * 3.2, 8.4, 0.9);
            }
            p.line(6.5, 11.8, 13.5, 11.8);
        }
        Copy => {
            p.rrect(7.0, 7.0, 16.5, 16.5, 2.0);
            p.poly(&[(4.0, 12.5), (3.5, 12.5), (3.5, 3.5), (12.5, 3.5), (12.5, 4.0)], false);
        }
        Eye => {
            let mut lids = vec![(2.0, 10.0)];
            curve(&mut lids, [(5.2, 2.9), (14.8, 2.9), (18.0, 10.0)]);
            curve(&mut lids, [(14.8, 17.1), (5.2, 17.1), (2.0, 10.0)]);
            p.poly(&lids, false);
            p.circle(10.0, 10.0, 2.5);
        }
        TrendUp => {
            p.poly(&[(3.0, 15.0), (8.0, 10.0), (11.0, 13.0), (17.0, 6.5)], false);
            p.poly(&[(12.5, 6.5), (17.0, 6.5), (17.0, 11.0)], false);
        }
        TrendDown => {
            p.poly(&[(3.0, 5.0), (8.0, 10.0), (11.0, 7.0), (17.0, 13.5)], false);
            p.poly(&[(12.5, 13.5), (17.0, 13.5), (17.0, 9.0)], false);
        }
        Globe => {
            p.circle(10.0, 10.0, 7.3);
            p.line(2.7, 10.0, 17.3, 10.0);
            p.arc(10.0, 10.0, 7.3, 0.0, 0.1);
            p.arc(16.5, 10.0, 9.2, 232.0, 308.0);
            p.arc(3.5, 10.0, 9.2, 52.0, 128.0);
        }
        Play => p.poly(&[(6.5, 4.0), (15.5, 10.0), (6.5, 16.0)], true),
        Plug => {
            p.line(7.5, 2.5, 7.5, 6.0);
            p.line(12.5, 2.5, 12.5, 6.0);
            p.poly(&[(5.0, 6.0), (15.0, 6.0), (15.0, 9.5)], false);
            p.arc(10.0, 9.5, 5.0, 90.0, 270.0);
            p.line(5.0, 6.0, 5.0, 9.5);
            p.line(10.0, 14.5, 10.0, 17.5);
        }
        Chip => {
            p.rrect(5.5, 5.5, 14.5, 14.5, 1.8);
            p.rrect(8.3, 8.3, 11.7, 11.7, 0.6);
            for k in [8.0f32, 12.0] {
                p.line(k, 2.5, k, 5.5);
                p.line(k, 14.5, k, 17.5);
                p.line(2.5, k, 5.5, k);
                p.line(14.5, k, 17.5, k);
            }
        }
        Mask => {
            p.poly(
                &[(3.0, 7.0), (17.0, 7.0), (16.0, 11.5), (12.5, 12.5), (10.0, 10.8), (7.5, 12.5), (4.0, 11.5)],
                true,
            );
            p.dot(7.3, 9.3, 1.1);
            p.dot(12.7, 9.3, 1.1);
        }
        Shield | ShieldCheck => {
            p.poly(
                &[
                    (10.0, 2.4),
                    (16.0, 4.7),
                    (16.0, 9.6),
                    (15.1, 12.7),
                    (12.9, 15.4),
                    (10.0, 17.6),
                    (7.1, 15.4),
                    (4.9, 12.7),
                    (4.0, 9.6),
                    (4.0, 4.7),
                ],
                true,
            );
            if icon == ShieldCheck {
                p.poly(&[(7.1, 9.9), (9.2, 12.0), (13.1, 7.8)], false);
            }
        }
        Bot => {
            p.rrect(4.0, 6.8, 16.0, 16.2, 2.6);
            p.line(10.0, 4.0, 10.0, 6.8);
            p.dot(10.0, 3.2, 1.1);
            p.dot(7.6, 11.0, 1.2);
            p.dot(12.4, 11.0, 1.2);
            p.line(8.2, 13.8, 11.8, 13.8);
        }
        History => {
            p.arc(10.0, 10.0, 7.0, 315.0, 630.0);
            p.line(5.05, 5.05, 3.0, 7.1);
            p.poly(&[(3.0, 3.2), (3.0, 7.1), (6.9, 7.1)], false);
            p.poly(&[(10.0, 6.2), (10.0, 10.0), (12.8, 11.5)], false);
        }
        Records => {
            p.rrect(2.8, 3.5, 17.2, 7.2, 1.2);
            p.poly(&[(4.2, 7.2), (4.2, 16.5), (15.8, 16.5), (15.8, 7.2)], false);
            p.line(8.0, 10.4, 12.0, 10.4);
        }
        Save => p.poly(&[(5.5, 2.8), (14.5, 2.8), (14.5, 17.2), (10.0, 13.4), (5.5, 17.2)], true),
        Import => {
            p.poly(&[(6.0, 8.0), (4.0, 8.0), (4.0, 16.5), (16.0, 16.5), (16.0, 8.0), (14.0, 8.0)], false);
            p.line(10.0, 2.8, 10.0, 11.8);
            p.poly(&[(6.8, 8.6), (10.0, 11.8), (13.2, 8.6)], false);
        }
        Exempt => {
            p.circle(10.0, 10.0, 6.8);
            p.line(5.2, 14.8, 14.8, 5.2);
        }
        UserPlus => {
            p.circle(8.0, 7.0, 3.1);
            p.arc(8.0, 18.5, 6.2, -62.0, 62.0);
            p.line(15.5, 6.2, 15.5, 11.8);
            p.line(12.7, 9.0, 18.3, 9.0);
        }
        Sound => {
            p.poly(&[(3.0, 7.8), (6.2, 7.8), (10.0, 4.4), (10.0, 15.6), (6.2, 12.2), (3.0, 12.2)], true);
            p.arc(10.5, 10.0, 3.4, 35.0, 145.0);
            p.arc(10.5, 10.0, 6.4, 40.0, 140.0);
        }
        More => {
            p.dot(4.6, 10.0, 1.45);
            p.dot(10.0, 10.0, 1.45);
            p.dot(15.4, 10.0, 1.45);
        }
        Trash => {
            p.line(3.8, 5.4, 16.2, 5.4);
            p.poly(&[(8.0, 5.4), (8.6, 3.0), (11.4, 3.0), (12.0, 5.4)], false);
            p.poly(&[(5.4, 5.4), (6.3, 17.0), (13.7, 17.0), (14.6, 5.4)], false);
            p.line(8.6, 8.6, 8.6, 14.0);
            p.line(11.4, 8.6, 11.4, 14.0);
        }
        Edit => {
            p.poly(&[(4.0, 16.0), (4.6, 12.6), (13.4, 3.8), (16.2, 6.6), (7.4, 15.4)], true);
            p.line(11.6, 5.6, 14.4, 8.4);
        }
        // A person with open arms.
        Accessibility => {
            p.dot(10.0, 3.7, 1.9);
            p.poly(&[(3.4, 7.3), (7.8, 8.5), (12.2, 8.5), (16.6, 7.3)], false);
            p.poly(&[(7.8, 8.5), (7.8, 12.0), (6.2, 17.6)], false);
            p.poly(&[(12.2, 8.5), (12.2, 12.0), (13.8, 17.6)], false);
            p.line(7.8, 12.0, 12.2, 12.0);
        }
        Pause => {
            p.line(7.0, 4.5, 7.0, 15.5);
            p.line(13.0, 4.5, 13.0, 15.5);
        }
        Picture => {
            p.rrect(3.0, 4.0, 17.0, 16.0, 2.0);
            p.circle(7.3, 8.0, 1.4);
            p.poly(&[(3.8, 14.6), (8.2, 11.2), (10.4, 13.0), (13.4, 9.6), (16.6, 13.0)], false);
        }
        Move => {
            p.line(10.0, 3.0, 10.0, 17.0);
            p.line(3.0, 10.0, 17.0, 10.0);
            p.poly(&[(7.8, 5.2), (10.0, 3.0), (12.2, 5.2)], false);
            p.poly(&[(7.8, 14.8), (10.0, 17.0), (12.2, 14.8)], false);
            p.poly(&[(5.2, 7.8), (3.0, 10.0), (5.2, 12.2)], false);
            p.poly(&[(14.8, 7.8), (17.0, 10.0), (14.8, 12.2)], false);
        }
    }
}

// ── The Vigil mark ───────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
struct V2 {
    x: f64,
    y: f64,
}
fn add(a: V2, b: V2) -> V2 {
    V2 { x: a.x + b.x, y: a.y + b.y }
}
fn sub(a: V2, b: V2) -> V2 {
    V2 { x: a.x - b.x, y: a.y - b.y }
}
fn mul(a: V2, s: f64) -> V2 {
    V2 { x: a.x * s, y: a.y * s }
}
fn dot(a: V2, b: V2) -> f64 {
    a.x * b.x + a.y * b.y
}
fn norm(a: V2) -> V2 {
    let l = dot(a, a).sqrt();
    V2 { x: a.x / l, y: a.y / l }
}

const KA: V2 = V2 { x: 0.04, y: 0.10 };
const KB: V2 = V2 { x: 0.96, y: 0.10 };
const KAPEX: V2 = V2 { x: 0.5, y: 0.94 };
const KDOT: V2 = V2 { x: 0.5, y: 0.31 };
const KARM: f64 = 0.20;
const KDOTR: f64 = 0.064;
const PI64: f64 = 3.141_592_653_589_79;

/// `std::fmax` / `std::fmin` (NaN-ignoring, as Rust's f64::max/min).
fn fillet(out: &mut Vec<Point>, a: V2, c: V2, b: V2, radius: f64, segs: i32) {
    let u = norm(sub(a, c));
    let v = norm(sub(b, c));
    let cos_t = (-1.0f64).max(1.0f64.min(dot(u, v)));
    let half = cos_t.acos() * 0.5;
    let dist = radius / half.tan();
    let p0 = add(c, mul(u, dist));
    let p1 = add(c, mul(v, dist));
    let bis = norm(add(u, v));
    let center = add(c, mul(bis, radius / half.sin()));
    let a0 = (p0.y - center.y).atan2(p0.x - center.x);
    let a1 = (p1.y - center.y).atan2(p1.x - center.x);
    let mut da = a1 - a0;
    while da > PI64 {
        da -= 2.0 * PI64;
    }
    while da < -PI64 {
        da += 2.0 * PI64;
    }
    for i in 0..=segs {
        let t = a0 + da * f64::from(i) / f64::from(segs);
        out.push(pt((center.x + radius * t.cos()) as f32, (center.y + radius * t.sin()) as f32));
    }
}

/// The mark's outline in a unit square.
pub fn logo_outline(arc_segments: i32) -> Vec<Point> {
    let dl = norm(sub(KAPEX, KA));
    let inward = V2 { x: dl.y, y: -dl.x };
    let o = add(KA, mul(inward, KARM));
    let inner_top_l = add(o, mul(dl, (KA.y - o.y) / dl.y));
    let inner_top_r = V2 { x: 1.0 - inner_top_l.x, y: inner_top_l.y };
    let rel = sub(KDOT, inner_top_l);
    let along = dot(rel, dl);
    let tangent_l = add(inner_top_l, mul(dl, along));
    let lid_r = dot(sub(KDOT, tangent_l), sub(KDOT, tangent_l)).sqrt();
    let a_l = (tangent_l.y - KDOT.y).atan2(tangent_l.x - KDOT.x);
    let a_r = PI64 - a_l;
    let mut pts = Vec::new();
    let fil = 6;
    fillet(&mut pts, KAPEX, KA, inner_top_l, 0.022, fil);
    pts.push(pt(inner_top_l.x as f32, inner_top_l.y as f32));
    for i in 0..=arc_segments {
        let t = a_l + (a_r - a_l) * f64::from(i) / f64::from(arc_segments);
        pts.push(pt((KDOT.x + lid_r * t.cos()) as f32, (KDOT.y + lid_r * t.sin()) as f32));
    }
    pts.push(pt(inner_top_r.x as f32, inner_top_r.y as f32));
    fillet(&mut pts, inner_top_r, KB, KAPEX, 0.022, fil);
    fillet(&mut pts, KB, KAPEX, KA, 0.03, fil);
    pts
}

pub fn logo_dot_center() -> Point {
    pt(KDOT.x as f32, KDOT.y as f32)
}

pub fn logo_dot_radius() -> f32 {
    KDOTR as f32
}

pub fn draw_logo(r: &mut Renderer, x: f32, y: f32, size: f32, body: Color, dot_c: Color) {
    let mut pts = logo_outline(28);
    for p in &mut pts {
        p.x = x + p.x * size;
        p.y = y + p.y * size;
    }
    // (Less in a small one: its round corners would turn over.)
    let inset = crate::cpp::minf(0.375, 0.02 * size * r.scale());
    r.polygon_inset(&pts, inset, body);
    let d = logo_dot_center();
    r.circle(x + d.x * size, y + d.y * size, logo_dot_radius() * size, dot_c);
}
