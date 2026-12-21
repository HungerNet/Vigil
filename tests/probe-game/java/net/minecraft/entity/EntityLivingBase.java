// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.entity;

import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.UUID;
import net.minecraft.entity.ai.attributes.AttributeModifier;
import net.minecraft.entity.ai.attributes.IAttribute;
import net.minecraft.entity.ai.attributes.IAttributeInstance;
import net.minecraft.potion.PotionEffect;
import net.minecraft.scoreboard.Team;

public class EntityLivingBase extends Entity {
    public float rotationYawHead;
    public int hurtTime;
    public boolean isSwingInProgress;
    public int swingProgressInt;
    public float health = 20.0f, maxHealth = 20.0f;
    public boolean onLadder;
    public double movementSpeed = 0.1;
    public final List<PotionEffect> potions = new ArrayList<PotionEffect>();
    public Team team;

    public float getHealth() {
        vigilprobe.Faults.throwAt("health-throws");
        return health;
    }

    public float getMaxHealth() {
        return maxHealth;
    }

    public boolean isOnLadder() {
        return onLadder;
    }

    public Collection<PotionEffect> getActivePotionEffects() {
        return potions;
    }

    public IAttributeInstance getEntityAttribute(IAttribute attribute) {
        if (attribute != SharedMonsterAttributes.movementSpeed) return null;
        return new IAttributeInstance() {
            public double getAttributeValue() {
                return movementSpeed;
            }

            public AttributeModifier getModifier(UUID id) {
                return sprinting ? new AttributeModifier(0.3) : null;
            }
        };
    }

    public Team getTeam() {
        return team;
    }
}
