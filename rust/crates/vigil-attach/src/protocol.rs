//! What is said on the socket of a Java (HotSpot, version 1 of its protocol, which Java 8 and Java 25 both speak).

/// "Start this file": an order and its three arguments, each ended by a zero. `options`: what `Agent.java` is told.
pub fn start(file: &str, options: &str) -> Vec<u8> {
    ["1", "load", "instrument", "false", &format!("{file}={options}")]
        .iter()
        .flat_map(|part| part.bytes().chain([0]))
        .collect()
}

/// Whether it is started; otherwise why not.
pub fn started(answer: &str) -> Result<(), String> {
    let mut lines = answer.lines();
    let code = lines.next().unwrap_or_default().trim();
    let rest = lines.collect::<Vec<_>>().join(" ");
    // Java 8 says only the number, later ones "return code: 0" (and before it, whatever went wrong).
    let own = rest.trim().trim_start_matches("return code:").trim();
    match (code, own) {
        ("0", "0" | "") => Ok(()),
        // What Java says when the file was found but threw something (Agent.java does so when Vigil cannot be loaded).
        ("0", "102") => Err("Vigil could not start in this game; the game's own log says why".into()),
        ("", _) => Err("the game's Java did not answer".into()),
        _ if rest.contains("Dynamic agent loading is not enabled") => Err(NOT_LET_IN.into()),
        _ => Err(format!("the game's Java did not start Vigil: {code} {}", rest.trim())),
    }
}

/// A Java that wants to be asked before the game starts (JEP 451), as a later one will by itself.
pub const NOT_LET_IN: &str = "this game's Java lets nothing in while it runs";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_has_three_arguments() {
        assert_eq!(start("/a b/Vigil.jar", ""), b"1\0load\0instrument\0false\0/a b/Vigil.jar=\0");
    }

    #[test]
    fn answers() {
        for good in ["0\n0\n", "0\nreturn code: 0\n", "0\n"] {
            assert_eq!(started(good), Ok(()), "{good:?}");
        }
        assert_eq!(started("0\nreturn code: 102\n"), started("0\n102\n"));
        assert!(started("0\n102\n").unwrap_err().contains("log says why"));
        assert!(started("").unwrap_err().contains("did not answer"));
        assert!(
            started(
                "0\nDynamic agent loading is not enabled. Use -XX:+EnableDynamicAgentLoading to launch target VM.\n"
            )
            .unwrap_err()
            .contains("lets nothing in")
        );
        assert!(
            started("0\nreturn code: -1\n").is_err()
                && started("100\nno such file\n").unwrap_err().contains("no such file")
        );
    }
}
