// Stand-in: MCP names and signatures of the members Vigil binds.
package net.minecraft.entity;

import net.minecraft.entity.ai.attributes.IAttribute;

public class SharedMonsterAttributes {
    public static final IAttribute movementSpeed = new IAttribute() {
        public String getAttributeUnlocalizedName() {
            return "generic.movementSpeed";
        }
    };
}
