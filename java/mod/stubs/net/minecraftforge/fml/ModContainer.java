package net.minecraftforge.fml;

import java.util.function.Supplier;

public abstract class ModContainer {
    @SuppressWarnings("rawtypes")
    public void registerExtensionPoint(Class point, Supplier extension) {
    }
}
