package vigil.mod;

import net.fabricmc.api.ClientModInitializer;

/** Where Fabric starts the mod (fabric.mod.json names it). */
public final class Fabric implements ClientModInitializer {
    @Override
    public void onInitializeClient() {
        Library.load();
    }
}
