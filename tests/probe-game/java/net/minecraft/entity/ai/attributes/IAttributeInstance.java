// Stand-in: MCP names and signatures of the members Vigil binds.
package net.minecraft.entity.ai.attributes;

import java.util.UUID;

public interface IAttributeInstance {
    double getAttributeValue();

    AttributeModifier getModifier(UUID id);
}
