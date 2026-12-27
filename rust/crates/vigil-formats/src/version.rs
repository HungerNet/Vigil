//! The names of Vigil's versions, for whoever looks whether there is a newer one: vigil-inject, Vigil.exe and the mod.

/// What comes before a version, from the earliest on. (Until 1.0-dev.66 only the numbers counted: those take 1.0-alpha.1 for older than themselves.)
const BEFORE: [&str; 4] = ["dev", "alpha", "beta", "rc"];

/// A version in the order of releases: 1.0-dev.9 < 1.0-dev.36 < 1.0-alpha.1 < 1.0 < 1.0.1. `Newer.java` has the same.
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
    let Some(before) = before else { return (main, true, Vec::new()) };
    let kind = BEFORE.iter().position(|b| before.starts_with(b)).unwrap_or(0) as u64;
    (main, false, std::iter::once(kind).chain(numbers(before)).collect())
}

/// A version becomes part of an address and of texts.
pub fn is_plain(v: &str) -> bool {
    !v.is_empty() && v.len() < 40 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
}

/// The version that a release's `SHA256SUMS` names: `<hash>  Vigil-Inject-<version>-windows.exe`, up to 1.0-alpha.3 `Vigil-<version>.exe`.
pub fn version_in_sums(file: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(file).ok()?;
    let version = |l: &str| {
        let name = l.split_whitespace().nth(1)?.strip_prefix("Vigil-")?.strip_suffix(".exe")?;
        Some(name.strip_prefix("Inject-").and_then(|n| n.strip_suffix("-windows")).unwrap_or(name).to_string())
    };
    text.lines().find_map(version).filter(|v| is_plain(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_in_the_order_of_releases() {
        for order in [
            &[
                "",
                "1.0-dev.9",
                "1.0-dev.36",
                "1.0-dev.37",
                "1.0-alpha.1",
                "1.0-alpha.2",
                "1.0-beta.1",
                "1.0-rc.1",
                "1.0",
                "1.0.1",
                "1.1-dev.1",
                "1.1",
                "2.0",
                "10.0",
            ][..],
            &["2.0", "99999999999999999999.0"][..],
        ] {
            for pair in order.windows(2) {
                assert!(version_order(pair[0]) < version_order(pair[1]), "{pair:?}");
            }
        }
        assert_eq!(version_order("1.0"), version_order("1.0.0"));
    }

    #[test]
    fn the_version_that_a_release_names() {
        let hash = "0".repeat(64);
        let named = |name: &str| version_in_sums(format!("{hash}  {name}\n").as_bytes());
        assert_eq!(named("Vigil-1.0-dev.39.exe").as_deref(), Some("1.0-dev.39"));
        assert_eq!(named("Vigil-Inject-1.0-alpha.4-windows.exe").as_deref(), Some("1.0-alpha.4"));
        let two = format!("{hash}  Vigil.jar\r\n{hash}  Vigil-2.0.exe\r\n");
        assert_eq!(version_in_sums(two.as_bytes()).as_deref(), Some("2.0"));
        for bad in [
            "Vigil-.exe",
            "Vigil-Inject--windows.exe",
            "Vigil-2.0/../../x.exe",
            "Vigil-2.0",
            "Other-2.0.exe",
            "Vigil-2.0?a=b.exe",
        ] {
            assert_eq!(named(bad), None, "{bad}");
        }
        assert_eq!(version_in_sums(b"<html>Sign in to the wireless network</html>"), None);
        assert_eq!(version_in_sums(&[0xff, 0xfe]), None);
    }
}
