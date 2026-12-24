//! Which running program is Minecraft: by what it was started with. That line also has the player's sign-in, so nothing of it is kept or
//! shown but the version.

/// Classes that a game starts with; mod loaders bring their own.
const STARTS: [&str; 7] = [
    "net.minecraft.client.main.Main",
    "net.minecraft.launchwrapper.Launch",
    "net.fabricmc.loader.impl.launch.knot.KnotClient",
    "cpw.mods.bootstraplauncher.BootstrapLauncher",
    "net.neoforged.fml.startup.Client",
    "net.minecraftforge.bootstrap.ForgeBootstrap",
    "com.moonsworth.lunar.genesis.Genesis",
];

/// The game's version ("" when it does not say), if this is a game. `arguments`: the program and what it was started with.
pub fn version<'a>(arguments: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let (mut game, mut is_next, mut version) = (false, false, None);
    for a in arguments {
        if std::mem::take(&mut is_next) {
            version.get_or_insert_with(|| number(a));
        }
        game |= STARTS.contains(&a);
        is_next = a == "--version";
    }
    game.then(|| version.unwrap_or_default())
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
    }

    #[test]
    fn other_programs_are_not() {
        assert_eq!(version(["java", "-jar", "server.jar", "--version", "26.4.1"]), None);
        assert_eq!(version(["grep", "Minecraft"]), None);
        assert_eq!(version([]), None);
    }
}
