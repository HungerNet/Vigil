package vigil.mod;

import net.neoforged.api.distmarker.Dist;
import net.neoforged.fml.common.Mod;

/** Where NeoForge starts the mod: it looks for the annotation. */
@Mod(value = "vigil", dist = Dist.CLIENT)
public final class NeoForge {
    public NeoForge() {
        Library.load();
    }
}
