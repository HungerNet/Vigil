package vigil.mod;

import net.minecraftforge.fml.common.Mod;
import net.minecraftforge.fml.common.event.FMLLoadCompleteEvent;

/**
 * Where Forge starts the mod: it looks for the annotation. In 1.8.9 that goes by {@code modid}, and the version is in mcmod.info; in
 * the newer games by {@code value}, and everything else is in mods.toml. Each leaves alone what it does not know.
 */
@Mod(modid = "vigil", value = "vigil", name = "Vigil", clientSideOnly = true, acceptedMinecraftVersions = "[1.8.9]")
public final class Forge {
    public Forge() {
        if (!tellsWhenLoaded()) {
            Library.load();
            NewForge.addButton();
        }
    }

    /** Whether this Forge has the event below, as 1.8.9 does. The newer ones only make an object of this class. */
    private static boolean tellsWhenLoaded() {
        try {
            Class.forName("net.minecraftforge.fml.common.event.FMLLoadCompleteEvent", false, Forge.class.getClassLoader());
            return true;
        } catch (ClassNotFoundException newer) {
            return false;
        }
    }

    /** 1.8.9: all mods are loaded. */
    @Mod.EventHandler
    public void loaded(FMLLoadCompleteEvent event) {
        Library.load();
    }
}
