package vigil.mod;

import java.util.Optional;
import java.util.function.BiFunction;
import net.minecraftforge.client.ConfigScreenHandler.ConfigScreenFactory;
import net.minecraftforge.fml.ModContainer;

/**
 * Vigil's button in the list of mods of the newer Forge. A class of its own: 1.8.9's Forge looks at everything that is declared in the class it
 * starts, and does not know these.
 */
final class NewForge {
    private NewForge() {
    }

    static void addButton() {
        try {
            BiFunction<Object, Object, Object> screen = (game, before) -> Config.screen(before, false);
            Optional<?> vigil = mod("vigil");
            ((ModContainer) vigil.get()).registerExtensionPoint(ConfigScreenFactory.class, () -> new ConfigScreenFactory(screen));
        } catch (Throwable problem) {
            System.out.println("[Vigil] no button in the list of mods: " + problem);
        }
    }

    /** (Forge's list was an object until 26.3, and is the class itself since.) */
    private static Optional<?> mod(String id) throws ReflectiveOperationException {
        Class<?> mods = Class.forName("net.minecraftforge.fml.ModList");
        Object list;
        try {
            list = mods.getMethod("get").invoke(null);
        } catch (NoSuchMethodException now) {
            list = null;
        }
        return (Optional<?>) mods.getMethod("getModContainerById", String.class).invoke(list, id);
    }
}
