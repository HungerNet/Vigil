//! Until 1.0-alpha.16 a match was two files: the replay, and beside it what the checks saw (`*.vcheck`). Now both are in one, and it is named after its
//! server and mode. At its start Vigil makes that of the files that are there.
//!
//! An old file goes only when the new one was written to the disk, read again, and found to hold the same. A recording that somebody started by hand can
//! span many matches: it stays what it is.

use crate::match_recorder::digits;
use crate::replay_files::{self, called, free, head, stem, title};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use vigil_app::matches::PastMatch;
use vigil_formats::film::{self, Head};
use vigil_formats::servers::Profiles;
use vigil_formats::storage;
use vigil_formats::trace::parse_header;

const REPLAY: &str = "Vigil replay ";
const CHECK: (&str, &str) = ("Vigil check recording ", " match.vcheck");
const WHEN: &str = "0000-00-00 00.00.00";
/// Both were begun by the same match, but not in the same moment (ms).
const APART: f64 = 10_000.0;
/// Somebody may still write a file that is as young: another game with an older Vigil.
const QUIET: Duration = Duration::from_secs(120);
/// Larger ones are not read as a whole.
const LARGEST: u64 = 300 << 20;

fn is_old_replay(file: &Path) -> bool {
    file.extension().is_some_and(|e| e == replay_files::ENDING)
        && stem(file).strip_prefix(REPLAY).is_some_and(|when| digits(when, WHEN))
}

fn is_old_check(file: &Path) -> bool {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    name.strip_prefix(CHECK.0).and_then(|n| n.strip_suffix(CHECK.1)).is_some_and(|when| digits(when, WHEN))
}

/// Whether nobody has written to it for a while, and it is not too large.
fn is_done(file: &Path) -> bool {
    let Ok(about) = file.metadata() else { return false };
    let quiet = about.modified().ok().and_then(|at| at.elapsed().ok()).is_some_and(|t| t >= QUIET);
    about.is_file() && quiet && about.len() <= LARGEST
}

fn files(folders: &[PathBuf], which: fn(&Path) -> bool) -> Vec<PathBuf> {
    let all = folders.iter().filter_map(|f| std::fs::read_dir(f).ok()).flatten().flatten().map(|f| f.path());
    let mut all: Vec<_> = all.filter(|f| which(f) && is_done(f)).collect();
    all.sort();
    all
}

/// When a check recording began (ms).
fn began(check: &Path) -> Option<f64> {
    let mut line = Vec::new();
    BufReader::new(File::open(check).ok()?).take(1 << 16).read_until(b'\n', &mut line).ok()?;
    parse_header(line.strip_suffix(b"\n").unwrap_or(&line)).ok().map(|h| h.started_epoch_ms)
}

/// For each replay the check recording of the same match, where there is one and only one, and it belongs to no other.
fn pairs(replays: &[(PathBuf, Head)], checks: &[(PathBuf, f64)]) -> Vec<Option<PathBuf>> {
    let near = |h: &Head, at: f64| (h.started_epoch_ms as f64 - at).abs();
    let nearest = |h: &Head| checks.iter().enumerate().min_by(|a, b| near(h, a.1.1).total_cmp(&near(h, b.1.1)));
    let of: Vec<Option<usize>> =
        replays.iter().map(|(_, h)| nearest(h).filter(|c| near(h, c.1.1) <= APART).map(|c| c.0)).collect();
    // (Two replays began near it: the nearer one has it.)
    let best = |i: usize, c: usize| {
        let mine = near(&replays[i].1, checks[c].1);
        !(0..replays.len()).any(|k| k != i && of[k] == Some(c) && (near(&replays[k].1, checks[c].1), k) < (mine, i))
    };
    of.iter().enumerate().map(|(i, c)| c.filter(|c| best(i, *c)).map(|c| checks[c].0.clone())).collect()
}

/// The match of the history that a replay is of.
fn past<'a>(history: &'a [PastMatch], h: &Head) -> Option<&'a PastMatch> {
    let at = h.started_epoch_ms as f64;
    let near = |m: &&PastMatch| (m.when - at).abs();
    history.iter().min_by(|a, b| near(a).total_cmp(&near(b))).filter(|m| near(m) <= APART)
}

fn wrong(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

/// Writes both into a new file, and reads it again. The old ones are as they were.
fn join(replay: &Path, check: &Path, part: &Path) -> io::Result<()> {
    let (old, mut lines) = (std::fs::read(replay)?, std::fs::read(check)?);
    // (The last line of a game that ended at once may be half a line.)
    lines.truncate(lines.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1));
    let new = film::with_checks(&old, &lines).ok_or_else(|| wrong("no replay"))?;
    let mut f = File::create_new(part)?;
    f.write_all(&new)?;
    f.set_modified(replay.metadata()?.modified()?)?;
    f.sync_all()?;
    drop(f);
    let there = std::fs::read(part)?;
    let (a, b) = (film::read(&old), film::read(&there));
    let same = a.zip(b).is_some_and(|(a, b)| {
        (&a.head, a.ticks, a.world.len(), a.changes.len(), a.actors.len(), a.things.len())
            == (&b.head, b.ticks, b.world.len(), b.changes.len(), b.actors.len(), b.things.len())
    });
    if same && film::checks(&there).as_ref() == Some(&lines) {
        Ok(())
    } else {
        Err(wrong("it was not the same when it was read again"))
    }
}

/// What was done with one replay.
fn convert_one(replay: &Path, check: Option<&PathBuf>, name: &str) -> io::Result<bool> {
    let folder = replay.parent().unwrap_or(Path::new(""));
    let Some(check) = check else {
        std::fs::rename(replay, free(folder, name))?;
        return Ok(false);
    };
    let part = replay.with_extension("joined");
    if part.exists() {
        // (Of a game that was closed meanwhile; what another one writes at this moment stays.)
        if !is_done(&part) {
            return Err(wrong("another game is at it"));
        }
        std::fs::remove_file(&part)?;
    }
    join(replay, check, &part).inspect_err(|why| {
        if why.kind() != io::ErrorKind::AlreadyExists {
            let _ = std::fs::remove_file(&part);
        }
    })?;
    std::fs::rename(&part, free(folder, name))?;
    std::fs::remove_file(replay)?;
    std::fs::remove_file(check)?;
    Ok(true)
}

/// What came of it: how many replays have a new name, how many of them have what the checks saw now, and what went wrong.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Done {
    pub named: usize,
    pub joined: usize,
    pub failed: Vec<String>,
}

/// Does that for every folder in which replays and check recordings can be.
pub fn convert(data: &Path, replays: &str, checks: &str, known: &Profiles, history: &[PastMatch]) -> Done {
    let old = files(&storage::places(data, replays, storage::REPLAYS.1), is_old_replay);
    if old.is_empty() {
        return Done::default();
    }
    let old: Vec<_> = old.into_iter().filter_map(|f| Some((head(&f)?, f))).map(|(h, f)| (f, h)).collect();
    let there = files(&storage::places(data, checks, storage::CHECKS.1), is_old_check);
    let there: Vec<_> = there.into_iter().filter_map(|f| Some((began(&f)?, f))).map(|(at, f)| (f, at)).collect();
    let mut done = Done::default();
    for ((replay, h), check) in old.iter().zip(pairs(&old, &there)) {
        let text = |t: &[u8]| String::from_utf8_lossy(t).into_owned();
        let past = past(history, h);
        let or = |mine: &[u8], other: Option<&String>| {
            if mine.is_empty() { other.cloned().unwrap_or_default() } else { text(mine) }
        };
        let (server, mode) = (or(&h.server, past.map(|m| &m.server)), or(&h.mode, past.map(|m| &m.mode)));
        let name = called(&title(&server, &mode, known), h.started_epoch_ms as f64);
        match convert_one(replay, check.as_ref(), &name) {
            Ok(joined) => {
                done.named += 1;
                done.joined += usize::from(joined);
            }
            Err(why) => done.failed.push(format!("{}: {why}", stem(replay))),
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;
    use vigil_formats::film::Writer;
    use vigil_formats::trace::{TraceHeader, WorldFrame, frame_line, header_line};

    const THEN: u64 = 1_798_683_874_000;

    fn write(at: &Path, bytes: &[u8], old: bool) {
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
        if old {
            let f = File::options().write(true).open(at).unwrap();
            f.set_modified(SystemTime::now() - Duration::from_secs(600)).unwrap();
        }
    }

    fn replay(began: u64) -> Vec<u8> {
        let head = Head {
            game: "26.3".into(),
            server: "catpvp.com".into(),
            mode: "CATPVP - DUELS".into(),
            started_epoch_ms: began,
            ..Head::default()
        };
        let mut w = Writer::new(Vec::new(), &head).unwrap();
        w.section((0, 0, 0), &[16; 4096]).unwrap();
        w.tick(300).unwrap();
        w.end().unwrap()
    }

    fn check(began: u64) -> Vec<u8> {
        let mut all = header_line(&TraceHeader { started_epoch_ms: began as f64, ..TraceHeader::default() });
        for tick in 0..20 {
            all.push(b'\n');
            all.extend(frame_line(&WorldFrame { tick, ..WorldFrame::default() }));
        }
        all.push(b'\n');
        all
    }

    #[test]
    fn a_match_becomes_one_file_and_nothing_is_lost() {
        let data = std::env::temp_dir().join(format!("vigil-convert-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let (replays, checks) = (data.join("replays"), data.join("check recordings"));
        let film_at = |s: u32| replays.join(format!("Vigil replay 2026-12-30 20.24.{s:02}.vreplay"));
        let check_at =
            |s: u32, end: &str| checks.join(format!("Vigil check recording 2026-12-30 20.24.{s:02}{end}.vcheck"));
        write(&film_at(10), &replay(THEN), true);
        let mut lines = check(THEN + 900);
        write(&check_at(11, " match"), &[&lines[..], b"{\"t\":5"].concat(), true);
        // One without a partner, one with a damaged one, and one that is being written.
        write(&film_at(40), &replay(THEN + 30_000), true);
        write(&film_at(50), &replay(THEN + 300_000), true);
        write(&check_at(50, " match"), b"else", true);
        write(&film_at(59), &replay(THEN + 600_000), false);
        // By hand, and the user's own: they stay.
        write(&check_at(10, ""), &check(THEN), true);
        write(&replays.join("Best.vreplay"), &replay(THEN + 900_000), true);
        let known = Profiles::new(&[], b"", b"");
        let done = convert(&data, "", "", &known, &[]);
        assert_eq!(done, Done { named: 3, joined: 1, failed: Vec::new() });
        assert_eq!(convert(&data, "", "", &known, &[]), Done::default(), "once");
        let name = |ms: u64, n: &str| replays.join(format!("{}{n}.vreplay", called("Cat PvP Duels", ms as f64)));
        let first = std::fs::read(name(THEN, "")).unwrap();
        assert_eq!(
            (film::checks(&first).unwrap(), film::read(&first).unwrap().ticks),
            (std::mem::take(&mut lines), 300)
        );
        let second =
            name(THEN + 30_000, if called("", THEN as f64) == called("", THEN as f64 + 3e4) { " (2)" } else { "" });
        assert_eq!(std::fs::read(second).unwrap(), replay(THEN + 30_000));
        assert!(!film_at(10).exists() && !check_at(11, " match").exists() && film_at(59).exists());
        assert!(check_at(10, "").exists() && check_at(50, " match").exists() && replays.join("Best.vreplay").exists());
        assert_eq!(std::fs::read_dir(&replays).unwrap().count(), 5);
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn each_has_the_nearest_one() {
        let film = |n: u64| (PathBuf::from(n.to_string()), Head { started_epoch_ms: n, ..Head::default() });
        let check = |n: f64| (PathBuf::from(format!("c{n}")), n);
        let of =
            pairs(&[film(20_000), film(35_000), film(90_000)], &[check(26_000.0), check(36_000.0), check(200_000.0)]);
        assert_eq!(of, [Some("c26000".into()), Some("c36000".into()), None]);
        assert_eq!(pairs(&[film(20_000), film(27_000)], &[check(26_000.0)]), [None, Some("c26000".into())]);
    }
}
