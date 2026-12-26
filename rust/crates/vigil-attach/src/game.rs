//! Which running program is Minecraft: by what it was started with. That line also has the player's sign-in, so nothing of it is kept or
//! shown but the version.

/// Classes that a game starts with; mod loaders bring their own.
const STARTS: [&str; 9] = [
    "net.minecraft.client.main.Main",
    "net.minecraft.launchwrapper.Launch",
    "net.fabricmc.loader.impl.launch.knot.KnotClient",
    "cpw.mods.bootstraplauncher.BootstrapLauncher",
    "net.neoforged.fml.startup.Client",
    "net.minecraftforge.bootstrap.ForgeBootstrap",
    LUNAR,
    // These launchers tell their own beginning the rest without writing it on the line.
    "org.prismlauncher.EntryPoint",
    "org.multimc.EntryPoint",
];

/// Lunar Client's launcher forbids its Java to let anything in while the game runs. Vigil respects that: there it comes in with the game's start only.
const LUNAR: &str = "com.moonsworth.lunar.genesis.Genesis";

/// What the line of a game says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    /// "26.4.1", or empty when it does not say.
    pub version: String,
    /// It is Lunar Client's.
    pub lunar: bool,
    /// Its Java lets nothing in while it runs.
    pub closed: bool,
    /// Its Java is not prepared for the signal with which tools ask, and would end of it.
    pub deaf: bool,
}

/// What is known of it, if this is a game. `arguments`: the program and what it was started with.
pub fn said<'a>(arguments: impl IntoIterator<Item = &'a str>) -> Option<Said> {
    let (mut game, mut is_next, mut version) = (false, false, None);
    let (mut said, mut line) = (Said::default(), String::new());
    for a in arguments {
        if std::mem::take(&mut is_next) {
            version.get_or_insert_with(|| number(a));
        }
        game |= STARTS.contains(&a);
        said.lunar |= a == LUNAR;
        if a.contains(".jar") {
            line.push(' ');
            line.push_str(&a.replace(':', ";"));
        }
        said.closed |= a == LUNAR || a == "-XX:+DisableAttachMechanism";
        said.deaf |= a == "-Xrs" || a == "-XX:+ReduceSignalUsage";
        is_next = a == "--version";
    }
    // A modpack is called as its maker likes, and some launchers say nothing: then the name of the game's own file counts.
    let by_file = || vigil_handshake::score::version_in_start(&line).unwrap_or_default().to_string();
    said.version = version.filter(|v| !v.is_empty()).unwrap_or_else(|| if game { by_file() } else { String::new() });
    game.then_some(said)
}

/// "1.21.11" of "fabric-loader-0.18.4-1.21.11" and "1.8.9" of "1.8.9-forge1.8.9-11.15.1.2318": the first part that begins as versions of the game do.
fn number(name: &str) -> String {
    let is_the_games = |p: &&str| {
        let first = p.split('.').next().and_then(|n| n.parse::<u32>().ok());
        p.contains('.') && p.chars().all(|c| c.is_ascii_digit() || c == '.') && first.is_some_and(|n| n == 1 || n >= 26)
    };
    name.split('-').find(is_the_games).unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version<'a>(arguments: impl IntoIterator<Item = &'a str>) -> Option<String> {
        said(arguments).map(|s| s.version)
    }

    #[test]
    fn games_are_known_by_their_start() {
        let vanilla = [
            "/jre/bin/java",
            "-Xmx2G",
            "net.minecraft.client.main.Main",
            "--accessToken",
            "secret",
            "--version",
            "26.4.1",
        ];
        assert_eq!(version(vanilla).as_deref(), Some("26.4.1"));
        let fabric =
            ["java", "net.fabricmc.loader.impl.launch.knot.KnotClient", "--version", "fabric-loader-0.18.4-1.21.11"];
        assert_eq!(version(fabric).as_deref(), Some("1.21.11"));
        assert_eq!(number("1.8.9-forge1.8.9-11.15.1.2318-1.8.9"), "1.8.9");
        assert_eq!(number("a name of the player's"), "");
        assert_eq!(version(["java", "net.minecraft.client.main.Main"]).as_deref(), Some(""));
        // Prism Launcher and MultiMC tell their own beginning everything else.
        assert_eq!(version(["java", "-Xmx2G", "-cp", "a.jar", "org.prismlauncher.EntryPoint"]).as_deref(), Some(""));
        let jars =
            "/p/NewLaunch.jar:/p/libraries/com/mojang/minecraft/1.21.11/minecraft-1.21.11-client.jar:/p/x-26.2.jar";
        assert_eq!(version(["java", "-cp", jars, "org.prismlauncher.EntryPoint"]).as_deref(), Some("1.21.11"));
        let pack = ["java", "-cp", "/m/versions/26.4.1/26.4.1.jar:/m/a.jar", STARTS[2], "--version", "My pack"];
        assert_eq!(version(pack).as_deref(), Some("26.4.1"));
    }

    #[test]
    fn who_lets_nothing_in_is_known_before_it_is_asked() {
        let of = |more: &'static [&str]| said(["java"].into_iter().chain(more.iter().copied())).unwrap();
        let lunar = of(&["com.moonsworth.lunar.genesis.Genesis", "--version", "1.8.9"]);
        assert!(lunar.closed && lunar.lunar);
        assert!(of(&["-XX:+DisableAttachMechanism", "net.minecraft.client.main.Main"]).closed);
        let open = of(&["-XX:+PerfDisableSharedMem", "net.minecraft.client.main.Main"]);
        assert!(!open.closed && !open.deaf && of(&["-Xrs", "net.minecraft.client.main.Main"]).deaf);
    }

    #[test]
    fn other_programs_are_not() {
        assert_eq!(version(["java", "-jar", "server.jar", "--version", "26.4.1"]), None);
        assert_eq!(version(["grep", "Minecraft"]), None);
        assert_eq!(version([]), None);
    }
}
