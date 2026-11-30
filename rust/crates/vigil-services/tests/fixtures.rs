//! The services fixtures (tests/fixtures/services, written by the C++ `VigilServices
//! --write-fixtures`; P6_PLAN.md §3.5, V2, V5): every text function of the services equals the C++
//! function on every corpus line — all 256 byte values in every position class of every pattern,
//! real Hypixel lines and their mutations — the settings declaration equals the registry's, and the
//! nick-skin pool is the C++ set.

mod common;

use vigil_services::identity::{
    base64_decode, decode_textures, is_nick_pool_skin, nick_pool_size, nick_pool_sorted, normalize_uuid,
    parse_bed_break, parse_final_kill, uuid_version,
};
use vigil_services::script::{tok_bool, tok_bytes};
use vigil_services::text::{strip_formatting, trim, unhex};
use vigil_services::utilities::{PartyChatDetector, is_quick_buy_menu, matches_who_trigger, max_party_size_from_mode};

fn fixture(name: &str) -> Vec<u8> {
    let p = common::repo().join("tests/fixtures/services").join(name);
    let mut b = std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    b.retain(|&c| c != b'\r');
    b
}

fn bytes(t: &[u8]) -> Vec<u8> {
    if t == b"-" { Vec::new() } else { unhex(t).expect("hex") }
}

fn same_or(input: &[u8], t: &[u8]) -> Vec<u8> {
    if t == b"=" { input.to_vec() } else { bytes(t) }
}

fn opt_pair(p: Option<(Vec<u8>, Vec<u8>)>) -> String {
    match p {
        Some((a, b)) => format!("1 {} {}", tok_bytes(&a), tok_bytes(&b)),
        None => "0 - -".to_string(),
    }
}

#[test]
fn text_functions_equal_the_cpp_functions() {
    let text = fixture("parsers.txt");
    let (mut chat, mut uuids, mut b64s, mut textures, mut pools, mut divergences) = (0, 0, 0, 0, 0, 0);
    let mut failures = Vec::new();
    for line in text.split(|&c| c == b'\n') {
        if line.is_empty() || line[0] == b'#' {
            continue;
        }
        let t: Vec<&[u8]> = line.split(|&c| c == b' ').collect();
        let mut check = |what: &str, want: String, got: String| {
            if want != got && failures.len() < 20 {
                failures.push(format!("{what} on {}: C++ {want}, Rust {got}", String::from_utf8_lossy(t[1])));
            }
        };
        match t[0] {
            b"chat" => {
                assert_eq!(t.len(), 17, "chat line shape");
                chat += 1;
                let input = bytes(t[1]);
                check("strip", tok_bytes(&same_or(&input, t[2])), tok_bytes(&strip_formatting(&input)));
                check("trim", tok_bytes(&same_or(&input, t[3])), tok_bytes(trim(&input)));
                check("who", String::from_utf8_lossy(t[4]).into(), tok_bool(matches_who_trigger(&input)).into());
                let join = PartyChatDetector::parse_join(&input);
                check(
                    "join",
                    format!("{} {}", String::from_utf8_lossy(t[5]), String::from_utf8_lossy(t[6])),
                    format!("{} {}", tok_bool(join.is_some()), join.as_deref().map_or("-".into(), tok_bytes)),
                );
                let quit = PartyChatDetector::parse_quit(&input);
                check(
                    "quit",
                    format!("{} {}", String::from_utf8_lossy(t[7]), String::from_utf8_lossy(t[8])),
                    format!("{} {}", tok_bool(quit.is_some()), quit.as_deref().map_or("-".into(), tok_bytes)),
                );
                let cpp = |a: usize| {
                    format!(
                        "{} {} {}",
                        String::from_utf8_lossy(t[a]),
                        String::from_utf8_lossy(t[a + 1]),
                        String::from_utf8_lossy(t[a + 2])
                    )
                };
                if t[9] == b"!" {
                    divergences += 1;
                    let _ = parse_final_kill(&input);
                } else {
                    check("final", cpp(9), opt_pair(parse_final_kill(&input)));
                }
                if t[12] == b"!" {
                    // std::regex threw error_complexity (P6_PLAN.md A10): Rust answers, without panicking.
                    divergences += 1;
                    let _ = parse_bed_break(&input);
                } else {
                    check("bed", cpp(12), opt_pair(parse_bed_break(&input)));
                }
                check("quickbuy", String::from_utf8_lossy(t[15]).into(), tok_bool(is_quick_buy_menu(&input)).into());
                check("mode", String::from_utf8_lossy(t[16]).into(), max_party_size_from_mode(&input).to_string());
            }
            b"uuid" => {
                uuids += 1;
                let input = bytes(t[1]);
                check(
                    "uuid",
                    format!("{} {}", String::from_utf8_lossy(t[2]), String::from_utf8_lossy(t[3])),
                    format!("{} {}", tok_bytes(&normalize_uuid(&input)), uuid_version(&input)),
                );
            }
            b"b64" => {
                b64s += 1;
                let input = bytes(t[1]);
                let r = base64_decode(&input);
                check(
                    "b64",
                    format!("{} {}", String::from_utf8_lossy(t[2]), String::from_utf8_lossy(t[3])),
                    format!("{} {}", tok_bool(r.is_some()), r.as_deref().map_or("-".into(), tok_bytes)),
                );
            }
            b"textures" => {
                textures += 1;
                let input = bytes(t[1]);
                let (ok, x) = decode_textures(&input);
                let want: Vec<String> = t[2..].iter().map(|s| String::from_utf8_lossy(s).into_owned()).collect();
                check(
                    "textures",
                    want.join(" "),
                    format!(
                        "{} {} {} {} {}",
                        tok_bool(ok),
                        tok_bytes(&x.skin_url),
                        tok_bytes(&x.skin_hash),
                        tok_bytes(&x.profile_id),
                        tok_bytes(&x.profile_name)
                    ),
                );
            }
            b"pool" => {
                pools += 1;
                let input = bytes(t[1]);
                check("pool", String::from_utf8_lossy(t[2]).into(), tok_bool(is_nick_pool_skin(&input)).into());
            }
            other => panic!("unknown fixture line {}", String::from_utf8_lossy(other)),
        }
    }
    println!(
        "chat {chat}, uuid {uuids}, base64 {b64s}, textures {textures}, pool {pools}; documented divergences {divergences}"
    );
    assert!(failures.is_empty(), "{} differences:\n{}", failures.len(), failures.join("\n"));
    assert!(chat > 3000 && uuids > 200 && b64s > 150 && textures > 250 && pools > 60, "the corpus is complete");
    assert_eq!(divergences, 1, "exactly the one documented divergence (std::regex error_complexity)");
}

#[test]
fn settings_declaration_equals_the_registry() {
    let want = fixture("settings.json");
    let got = vigil_services::settings::document();
    assert_eq!(String::from_utf8_lossy(&got), String::from_utf8_lossy(&want));
}

#[test]
fn nick_pool_is_the_cpp_set() {
    let text = fixture("nick-pool.txt");
    let mut lines = text.split(|&c| c == b'\n').filter(|l| !l.is_empty());
    let count = lines.next().expect("count line");
    assert_eq!(count, format!("count {}", nick_pool_size()).as_bytes());
    let cpp: Vec<Vec<u8>> = lines.map(<[u8]>::to_vec).collect();
    assert_eq!(cpp, nick_pool_sorted());
}
