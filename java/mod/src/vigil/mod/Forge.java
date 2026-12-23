package vigil.mod;

import net.minecraftforge.fml.common.Mod;
import net.minecraftforge.fml.common.event.FMLLoadCompleteEvent;

/** Where Forge 1.8.9 starts the mod: it looks for the annotation. The version is in mcmod.info. */
@Mod(modid = "vigil", name = "Vigil", clientSideOnly = true, acceptedMinecraftVersions = "[1.8.9]")
public final class Forge {
    @Mod.EventHandler
    public void loaded(FMLLoadCompleteEvent event) {
        Library.load();
    }
}
