package vigil.mod;

import net.minecraft.client.gui.screens.Screen;
import net.neoforged.api.distmarker.Dist;
import net.neoforged.fml.ModContainer;
import net.neoforged.fml.common.Mod;
import net.neoforged.neoforge.client.gui.IConfigScreenFactory;

/** Where NeoForge starts the mod: it looks for the annotation. */
@Mod(value = "vigil", dist = Dist.CLIENT)
public final class NeoForge {
    public NeoForge(ModContainer container) {
        Library.load();
        try {
            container.registerExtensionPoint(IConfigScreenFactory.class, (mod, before) -> (Screen) Config.screen(before, false));
        } catch (Throwable problem) {
            // A later NeoForge may do this in another way. The game must start all the same.
            System.out.println("[Vigil] no button in the list of mods: " + problem);
        }
    }
}
