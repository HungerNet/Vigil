//! Planted JNI failures (tests only). `VIGIL_PROBE_JNI_FAULTS=<seed>` makes the recording proxy fail some
//! of the runtime's calls into Java, chosen by the seed: a call throws instead of running, or a call or
//! field that gives an object gives null. The tape holds what the runtime saw and what it did next, so a
//! strict replay of the C++ runtime's tape compares how both runtimes handle every such failure.
//!
//! Each member (a method or field, by operation) fails about once in its first 16 calls and then ever more
//! rarely, so the reads of every frame do not drown the members called a few times.
//!
//! Read only with `VIGIL_DATA_DIR` set (a private data folder: a probe or a replay), as the planted panics
//! are, and reached only while a tape records.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The call does not run: a `RuntimeException` is pending and the result is 0.
    Throw,
    /// The call runs, and its object is dropped: null, no exception.
    Null,
}

#[derive(Debug)]
struct Plan {
    seed: u64,
    /// Per (operation, member): the order it was first seen in, and its calls so far.
    members: HashMap<(u16, usize), (u64, u64)>,
}

static PLAN: OnceLock<Option<Mutex<Plan>>> = OnceLock::new();

/// splitmix64's finalizer.
fn mix(x: u64) -> u64 {
    let x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

impl Plan {
    fn new(seed: u64) -> Plan {
        Plan { seed, members: HashMap::new() }
    }

    fn next(&mut self, code: u16, member: usize, nullable: bool) -> Option<Fault> {
        let seen = self.members.len() as u64;
        let (id, calls) = self.members.entry((code, member)).or_insert((seen, 0));
        *calls += 1;
        let h = mix(self.seed.wrapping_add(mix((*id << 40) ^ *calls)));
        if h % (*calls).max(16) != 0 {
            return None;
        }
        Some(if nullable && (h >> 63) == 0 { Fault::Null } else { Fault::Throw })
    }
}

/// The failure planted at this call of `member`, if any. `nullable`: it gives an object that may be null.
pub fn next(code: u16, member: usize, nullable: bool) -> Option<Fault> {
    let plan = PLAN.get_or_init(|| {
        std::env::var_os("VIGIL_DATA_DIR")?;
        let seed = std::env::var("VIGIL_PROBE_JNI_FAULTS").ok()?.parse().ok()?;
        Some(Mutex::new(Plan::new(seed)))
    });
    plan.as_ref()?.lock().unwrap_or_else(|e| e.into_inner()).next(code, member, nullable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_member_fails_and_the_frequent_ones_do_not_drown_the_rest() {
        let run = |seed| {
            let mut plan = Plan::new(seed);
            let mut faults = vec![(0u32, 0u32); 60];
            for call in 0..20_000usize {
                for (m, f) in faults.iter_mut().enumerate().filter(|(m, _)| m % 2 == 0 || call < 100) {
                    match plan.next(1, m, m % 3 == 0) {
                        Some(Fault::Throw) => f.0 += 1,
                        Some(Fault::Null) => f.1 += 1,
                        None => {}
                    }
                }
            }
            faults
        };
        let all: Vec<_> = (1..=4).map(run).collect();
        assert_eq!(all[0], run(1), "the same seed, the same failures");
        assert_ne!(all[0], all[1]);
        for m in 0..60 {
            let (throws, nulls) = all.iter().fold((0, 0), |s, f| (s.0 + f[m].0, s.1 + f[m].1));
            assert!(throws + nulls > 0, "member {m} never fails");
            assert!(throws + nulls < 100, "member {m} fails {} times", throws + nulls);
            assert!(nulls == 0 || m % 3 == 0, "member {m} cannot be null");
        }
    }
}
