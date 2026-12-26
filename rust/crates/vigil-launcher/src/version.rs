//! Which version comes after which, and what is installed.

/// A version in the order of releases: 1.0-dev.9 < 1.0-dev.36 < 1.0 < 1.0.1.
pub fn version_order(v: &str) -> (Vec<u64>, bool, Vec<u64>) {
    let numbers = |s: &str| -> Vec<u64> {
        s.split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .map(|p| p.parse().unwrap_or(u64::MAX))
            .collect()
    };
    let (main, before) = v.split_once('-').map_or((v, None), |(m, b)| (m, Some(b)));
    let mut main = numbers(main);
    while main.last() == Some(&0) {
        main.pop();
    }
    (main, before.is_none(), numbers(before.unwrap_or("")))
}

/// What is installed, seen from this executable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Installed {
    Nothing,
    /// This very file runs.
    This,
    /// Another file with this version and build.
    Same,
    Older(String),
    /// A newer one, or another build of the same version.
    Other(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_in_the_order_of_releases() {
        for order in [
            &["", "1.0-dev.9", "1.0-dev.36", "1.0-dev.37", "1.0", "1.0.1", "1.1-dev.1", "1.1", "2.0", "10.0"][..],
            &["2.0", "99999999999999999999.0"][..],
        ] {
            for pair in order.windows(2) {
                assert!(version_order(pair[0]) < version_order(pair[1]), "{pair:?}");
            }
        }
        assert_eq!(version_order("1.0"), version_order("1.0.0"));
    }
}
