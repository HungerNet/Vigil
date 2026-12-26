package vigil.mod;

import com.terraformersmc.modmenu.api.ConfigScreenFactory;
import com.terraformersmc.modmenu.api.ModMenuApi;
import java.lang.reflect.Proxy;

/** Vigil in Fabric's Mod Menu, if the player has it (fabric.mod.json names this class). */
public final class ModMenu implements ModMenuApi {
    /** (Its one method has the game's screens in its type, which Fabric calls otherwise in each version: so Java makes the class.) */
    @Override
    public ConfigScreenFactory<?> getModConfigScreenFactory() {
        Class<?> factory = ConfigScreenFactory.class;
        return (ConfigScreenFactory<?>) Proxy.newProxyInstance(factory.getClassLoader(), new Class<?>[] {factory}, (self, method, given) -> {
            switch (method.getName()) {
                case "create":
                    return Config.screen(given[0], true);
                case "equals":
                    return self == given[0];
                case "hashCode":
                    return System.identityHashCode(self);
                default:
                    return "Vigil";
            }
        });
    }
}
