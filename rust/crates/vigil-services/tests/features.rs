//! The C++ `features` suite, mirrored test for test (P6_PLAN.md V1): the
//! same names, the same expectations in the same order, so tools/ci/test_parity.py can require equal
//! counts. `identity service` runs the threaded Rust service with an injected fetcher, as the C++
//! test ran the C++ one; its two settings (set through the C++ registry there) are its `Config`.

#[macro_use]
mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::Expect;
use vigil_services::identity::{
    Lookup, SkinKind, decode_textures, is_nick_pool_skin, nick_pool_size, normalize_uuid, parse_bed_break,
    parse_final_kill, uuid_version,
};
use vigil_services::service::{Config, FetchResult, Service};
use vigil_services::utilities::{
    AutoWho, PartyChatDetector, QueuePartyDetector, is_quick_buy_menu, matches_who_trigger, max_party_size_from_mode,
};

#[test]
fn who_triggers() {
    let mut x = Expect::new("who triggers");
    expect!(x, matches_who_trigger(b"Protect your bed and destroy the enemy beds."), "bed wars start");
    expect!(x, matches_who_trigger(b"                Gather resources and equipment on your island"), "skywars start");
    expect!(x, matches_who_trigger(b"Opponent: [MVP+] Someone"), "duels opponent");
    expect!(x, !matches_who_trigger(b"[MVP+] Chatter: protect your bed guys"), "player chat must not trigger");
    expect!(x, !matches_who_trigger(b"Welcome to Hypixel!"), "unrelated line");
    let mut w = AutoWho::default();
    w.set_enabled(true);
    expect!(x, w.on_chat(b"Protect your bed and destroy the enemy beds.", 1000.0, 400.0), "first trigger schedules");
    expect!(x, !w.due(1300.0) && w.due(1400.0), "respects delay");
    w.mark_sent();
    expect!(x, !w.on_chat(b"Protect your bed and destroy the enemy beds.", 2000.0, 400.0), "cooldown blocks duplicate");
    expect!(x, w.on_chat(b"Protect your bed and destroy the enemy beds.", 9000.0, 0.0), "next game schedules again");
    x.finish();
}

/// Disabled must mean fully disabled: no scheduling, no queued or delayed sends, no retries.
#[test]
fn auto_who_disabled_means_disabled() {
    let mut x = Expect::new("auto who disabled means disabled");
    let start: &[u8] = b"Protect your bed and destroy the enemy beds.";
    let mut off = AutoWho::default();
    expect!(x, !off.on_chat(start, 1000.0, 0.0), "a disabled Auto Who schedules nothing");
    expect!(x, !off.due(5000.0) && !off.pending(), "nothing is due while disabled");

    // Scheduled, then turned off before the delay elapsed: never sent, not even after re-enabling.
    let mut w = AutoWho::default();
    w.set_enabled(true);
    expect!(x, w.on_chat(start, 1000.0, 400.0), "sanity: schedules while enabled");
    w.set_enabled(false);
    expect!(x, !w.due(1400.0), "not due after being turned off");
    w.set_enabled(true);
    expect!(x, !w.due(60000.0) && !w.pending(), "re-enabling later does not send the stale /who");

    // Retrying, then turned off: retries stop for good.
    let mut r = AutoWho::default();
    r.set_enabled(true);
    r.on_chat(start, 0.0, 0.0);
    expect!(x, r.due(0.0), "sanity: due immediately");
    r.mark_failed(0.0);
    r.set_enabled(false);
    r.set_enabled(true);
    expect!(x, !r.due(1000.0) && !r.pending(), "retries do not resume after a disable");

    // The cooldown is not carried across a disable: the next real game start schedules normally.
    expect!(x, r.on_chat(start, 1500.0, 0.0), "a fresh game start after re-enabling schedules");
    x.finish();
}

#[test]
fn party_chat_detector() {
    let mut x = Expect::new("party chat detector");
    expect!(
        x,
        PartyChatDetector::parse_join(b"Kestrel has joined (5/16)!").as_deref() == Some(&b"Kestrel"[..]),
        "join parse"
    );
    expect!(x, PartyChatDetector::parse_quit(b"Kestrel has quit!").as_deref() == Some(&b"Kestrel"[..]), "quit parse");
    expect!(x, PartyChatDetector::parse_join(b"[VIP] Kestrel: has joined (lol/)").is_none(), "player chat ignored");
    let mut d = PartyChatDetector::default();
    d.on_chat(b"Alpha has joined (5/16)!", 0.0);
    d.on_chat(b"Bravo has joined (6/16)!", 40.0);
    d.on_chat(b"Charlie has joined (7/16)!", 80.0);
    expect!(x, d.poll(300.0).is_empty(), "batch still settling");
    let out = d.poll(800.0);
    expect!(x, out.len() == 1 && out[0].joined && out[0].size == 3, "party of 3 joined (got {})", out.len());
    d.on_chat(b"Solo has joined (8/16)!", 2000.0);
    expect!(x, d.poll(3000.0).is_empty(), "single join is not a party");
    d.on_chat(b"Alpha has quit!", 4000.0);
    d.on_chat(b"Bravo has quit!", 4010.0);
    let out = d.poll(5000.0);
    expect!(x, out.len() == 1 && !out[0].joined && out[0].size == 2, "party of 2 quit");
    x.finish();
}

#[test]
fn queue_party_detector() {
    let mut x = Expect::new("queue party detector");
    expect!(x, max_party_size_from_mode(b"Mode: Doubles") == 2, "doubles");
    expect!(x, max_party_size_from_mode(b"4v4v4v4") == 4, "fours");
    expect!(x, max_party_size_from_mode(b"3v3v3v3") == 3, "threes");
    expect!(x, max_party_size_from_mode(b"BEDWARS_EIGHT_ONE") == 1, "solo");
    let mut q = QueuePartyDetector::default();
    q.set_active(true, 0.0);
    q.set_max_party_size(2, 0.0);
    for id in [4601, 4602, 4603, 4604, 4610] {
        q.on_spawn(id, 10.0);
    }
    let r = q.poll(700.0);
    expect!(x, r.parties.len() == 2, "run of 4 in doubles = 2 parties (got {})", r.parties.len());
    if r.parties.len() == 2 {
        expect!(x, r.parties[0].min_id == 4601 && r.parties[1].max_id == 4604, "ranges");
    }
    q.on_spawn(4605, 1000.0);
    let r = q.poll(1700.0);
    expect!(x, r.parties.is_empty(), "already-announced ids are not re-announced");
    let mut fresh = QueuePartyDetector::default();
    fresh.set_active(true, 0.0);
    fresh.set_max_party_size(4, 0.0);
    fresh.on_spawn(12, 10.0);
    fresh.on_spawn(13, 10.0);
    let r = fresh.poll(700.0);
    expect!(x, r.requeue_suggested && r.parties.is_empty(), "low ids suggest a requeue");
    x.finish();
}

#[test]
fn fast_buy_menu() {
    let mut x = Expect::new("fast buy menu");
    expect!(x, is_quick_buy_menu(b"\xC2\xA7aQuick Buy"), "formatted title");
    expect!(x, !is_quick_buy_menu(b"Blocks"), "other shop tab");
    x.finish();
}

const NOTCH_TEXTURES: &[u8] =
    b"eyJwcm9maWxlSWQiOiIwNjlhNzlmNDQ0ZTk0NzI2YTViZWZjYTkwZTM4YWFmNSIsInByb2ZpbGVOYW1lIjoiTm90Y2giLCJ0ZXh0dXJlcyI6\
eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYWJjMTIzIn19fQ==";

#[test]
fn identity_helpers() {
    let mut x = Expect::new("identity helpers");
    expect!(x, uuid_version(b"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b") == 1, "v1 nick uuid");
    expect!(x, uuid_version(b"069a79f444e94726a5befca90e38aaf5") == 4, "v4 real uuid without dashes");
    expect!(x, uuid_version(b"nope") == 0, "malformed");
    expect!(
        x,
        normalize_uuid(b"069A79F444E94726A5BEFCA90E38AAF5") == b"069a79f4-44e9-4726-a5be-fca90e38aaf5",
        "normalize"
    );
    let (ok, t) = decode_textures(NOTCH_TEXTURES);
    expect!(x, ok, "textures decode");
    expect!(x, t.profile_name == b"Notch" && t.profile_id == b"069a79f4-44e9-4726-a5be-fca90e38aaf5", "owner");
    expect!(x, t.skin_hash == b"abc123", "skin hash = {}", String::from_utf8_lossy(&t.skin_hash));
    expect!(x, nick_pool_size() > 200, "nick pool embedded ({})", nick_pool_size());
    expect!(
        x,
        is_nick_pool_skin(b"4c7b0468044bfecacc43d00a3a69335a834b73937688292c20d3988cae58248d"),
        "pool hash recognised"
    );
    let f = parse_final_kill(b"Octa117 was itzalex's final #23,835. FINAL KILL!");
    expect!(x, f == Some((b"itzalex".to_vec(), b"23835".to_vec())), "final kill parse");
    let f = parse_final_kill(b"Octa117 was itzalex\xE2\x80\x99s final #12. FINAL KILL!");
    expect!(x, f.is_some_and(|(w, _)| w == b"itzalex"), "typographic apostrophe");
    let b = parse_bed_break(b"BED DESTRUCTION > Your Bed was bed #21,362 destroyed by AidenH!");
    expect!(x, b == Some((b"AidenH".to_vec(), b"21362".to_vec())), "bed parse");
    x.finish();
}

#[test]
fn identity_service() {
    let mut x = Expect::new("identity service");
    // The C++ test registers the settings (defaults: skin denicker and automatic lookups on) and then
    // turns the number denicker on with a key.
    let cfg = Config {
        skin_denick: true,
        auto_lookup: true,
        number_denick: true,
        bordic_key: b"test-key".to_vec(),
        announce: true,
    };
    let s = Service::new(move || cfg.clone(), || 0.0, |_| {}, Service::PAUSE);
    let urls: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
    let seen = Arc::clone(&urls);
    s.set_fetcher(Arc::new(move |url: &[u8]| {
        seen.lock().unwrap().push(url.to_vec());
        let text = String::from_utf8_lossy(url);
        let body: &[u8] = if text.contains("sessionserver") {
            br#"{"id":"069a79f444e94726a5befca90e38aaf5","name":"Notch"}"#
        } else if text.contains("finals") {
            br#"{"success":true,"data":[{"name":"Alpha","distance":0},{"name":"Bravo","distance":0}]}"#
        } else {
            br#"{"success":true,"data":[{"name":"Bravo","distance":0},{"name":"Charlie","distance":0}]}"#
        };
        FetchResult { ok: true, status: 200, body: body.to_vec(), error: Vec::new() }
    }));
    // A real (v4) player is never looked up.
    s.observe(b"real", b"RealPlayer", b"11111111-2222-4333-8444-555555555555", NOTCH_TEXTURES);
    // A nicked (v1) player wearing someone else's skin is.
    s.observe(b"nick", b"Disguised", b"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b", NOTCH_TEXTURES);
    s.on_chat_line(b"Victim was Disguised's final #100. FINAL KILL!");
    s.on_chat_line(b"BED DESTRUCTION > Red Bed was bed #200 destroyed by Disguised!");
    // Only a hang takes a minute; a slow machine does not.
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(60)
        && !s.find(b"nick").is_some_and(|p| p.skin_lookup == Lookup::Done && p.number_lookup == Lookup::Done)
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    let p = s.find(b"nick");
    expect!(x, p.is_some(), "nicked profile tracked");
    let p = p.unwrap_or_default();
    expect!(x, p.nicked && p.skin == SkinKind::Foreign, "foreign skin");
    expect!(
        x,
        p.skin_lookup == Lookup::Done && p.real_name == b"Notch",
        "skin owner resolved ({})",
        String::from_utf8_lossy(&p.real_name)
    );
    expect!(
        x,
        p.candidates.len() == 1 && p.candidates[0] == b"Bravo",
        "counters intersect to one account ({})",
        p.candidates.len()
    );
    let r = s.find(b"real");
    expect!(x, r.is_some_and(|r| !r.nicked), "real player not nicked");
    let lookups = urls.lock().unwrap().iter().filter(|u| String::from_utf8_lossy(u).contains("sessionserver")).count();
    expect!(x, lookups == 1, "exactly one owner lookup ({lookups})");
    s.stop();
    x.finish();
}
