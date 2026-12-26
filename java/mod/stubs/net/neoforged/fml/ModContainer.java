package net.neoforged.fml;

public abstract class ModContainer {
    public <T extends IExtensionPoint> void registerExtensionPoint(Class<T> point, T extension) {
    }
}
