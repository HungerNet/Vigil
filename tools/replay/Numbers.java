// What make_tables.py asks the game's own server about its version. Compiled against that server and run beside it.
import java.lang.reflect.Field;
import java.util.List;
import net.minecraft.core.Registry;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.syncher.EntityDataAccessor;
import net.minecraft.network.syncher.EntityDataSerializers;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.EntityBlock;
import net.minecraft.world.level.block.entity.BlockEntityType;
import net.minecraft.world.level.block.state.BlockState;

public class Numbers {
    static void data(String name, String owner, String field) throws Exception {
        Field f = Class.forName("net.minecraft.world.entity." + owner).getDeclaredField(field);
        f.setAccessible(true);
        EntityDataAccessor<?> a = (EntityDataAccessor<?>) f.get(null);
        say("data " + name + " " + a.id() + " " + EntityDataSerializers.getSerializedId(a.serializer()));
    }

    /** Where a constant is in its list: the number that it has in a packet. */
    static void place(String name, Class<?> of, String constant) {
        for (Object one : of.getEnumConstants()) {
            if (((Enum<?>) one).name().equals(constant)) {
                say("number " + name + " " + ((Enum<?>) one).ordinal());
            }
        }
    }

    static void say(String line) {
        System.out.println("@" + line);
    }

    static void registry(String name, Registry<?> all) {
        StringBuilder line = new StringBuilder("registry ").append(name);
        for (int i = 0; i < all.size(); i++) {
            line.append(' ').append(key(all, i));
        }
        say(line.toString());
    }

    /** What a block sounds like: to step on it, to place it, how loud and how high; since 26.4 the name of a list in the game's data. */
    static String noise(BlockState s) throws Exception {
        if (s.isAir()) {
            return "";
        }
        try {
            Object type = s.getClass().getMethod("getSoundType").invoke(s);
            StringBuilder all = new StringBuilder();
            for (String of : new String[] {"getStepSound", "getPlaceSound"}) {
                Object sound = type.getClass().getMethod(of).invoke(type);
                all.append(sound.getClass().getMethod("location").invoke(sound)).append(' ');
            }
            Object volume = type.getClass().getMethod("getVolume").invoke(type);
            return all.append(volume).append(' ').append(type.getClass().getMethod("getPitch").invoke(type)).toString();
        } catch (NoSuchMethodException e) {
            var key = (java.util.Optional<?>) s.getClass().getMethod("getSounds").invoke(s);
            return key.isEmpty() ? "" : ((net.minecraft.resources.ResourceKey<?>) key.get()).identifier().toString();
        }
    }

    static void noises() throws Exception {
        int first = 0, size = Block.BLOCK_STATE_REGISTRY.size();
        String of = null;
        for (int i = 0; i <= size; i++) {
            String now = i == size ? null : noise(Block.BLOCK_STATE_REGISTRY.byId(i));
            if (i > 0 && !of.equals(now)) {
                say("sounds " + first + " " + (i - 1) + " " + of);
                first = i;
            }
            of = now;
        }
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    static String key(Registry all, int id) {
        return all.getKey(all.byId(id)).toString();
    }

    public static void main(String[] args) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        say("protocol " + net.minecraft.SharedConstants.getProtocolVersion());
        for (var d : RegistryDataLoader.SYNCHRONIZED_REGISTRIES) {
            say("synced " + d.key().identifier());
        }
        // Which states have a block entity: the first, the last, and its type.
        int first = -1, of = -1;
        for (int i = 0; i <= Block.BLOCK_STATE_REGISTRY.size(); i++) {
            BlockState s = i == Block.BLOCK_STATE_REGISTRY.size() ? null : Block.BLOCK_STATE_REGISTRY.byId(i);
            int type = -1;
            if (s != null && s.getBlock() instanceof EntityBlock) {
                for (BlockEntityType<?> t : BuiltInRegistries.BLOCK_ENTITY_TYPE) {
                    if (t.isValid(s)) {
                        type = BuiltInRegistries.BLOCK_ENTITY_TYPE.getId(t);
                        break;
                    }
                }
            }
            if (type != of) {
                if (of >= 0) {
                    say("holds " + first + " " + (i - 1) + " " + of);
                }
                first = i;
                of = type;
            }
        }
        say("states " + Block.BLOCK_STATE_REGISTRY.size());
        noises();
        registry("minecraft:item", BuiltInRegistries.ITEM);
        registry("minecraft:entity_type", BuiltInRegistries.ENTITY_TYPE);
        registry("minecraft:block_entity_type", BuiltInRegistries.BLOCK_ENTITY_TYPE);
        registry("minecraft:data_component_type", BuiltInRegistries.DATA_COMPONENT_TYPE);
        registry("minecraft:menu", BuiltInRegistries.MENU);
        Class<?> action = Class.forName("net.minecraft.network.protocol.game.ServerboundPlayerActionPacket$Action");
        place("drops_all", action, "DROP_ALL_ITEMS");
        place("drops", action, "DROP_ITEM");
        place("swaps", action, "SWAP_ITEM_WITH_OFFHAND");
        place("whack", Class.forName("net.minecraft.world.item.SwingAnimationType"), "WHACK");
        for (String pose : new String[] {"STANDING", "FALL_FLYING", "SWIMMING", "CROUCHING"}) {
            place(pose.toLowerCase(java.util.Locale.ROOT), net.minecraft.world.entity.Pose.class, pose);
        }
        data("flags", "Entity", "DATA_SHARED_FLAGS_ID");
        data("pose", "Entity", "DATA_POSE");
        data("gravity", "Entity", "DATA_NO_GRAVITY");
        data("uses", "LivingEntity", "DATA_LIVING_ENTITY_FLAGS");
        data("skin", "Avatar", "DATA_PLAYER_MODE_CUSTOMISATION");
        data("dropped", "item.ItemEntity", "DATA_ITEM");
        data("thrown", "projectile.throwableitemprojectile.ThrowableItemProjectile", "DATA_ITEM_STACK");
    }
}
