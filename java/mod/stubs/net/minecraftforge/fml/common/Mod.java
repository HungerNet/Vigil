package net.minecraftforge.fml.common;

import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;

/** Compile-time stub only; Forge's own is used at run time. It has {@code value} in the newer games, and the others in 1.8.9. */
@Retention(RetentionPolicy.RUNTIME)
@Target(ElementType.TYPE)
public @interface Mod {
    String modid();

    String value() default "";

    String name() default "";

    String acceptedMinecraftVersions() default "";

    boolean clientSideOnly() default false;

    /** Compile-time stub only. */
    @Retention(RetentionPolicy.RUNTIME)
    @Target(ElementType.METHOD)
    @interface EventHandler {
    }
}
