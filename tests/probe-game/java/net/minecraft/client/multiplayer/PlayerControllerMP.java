// Stand-in (P9_PLAN.md §4.4): MCP names and signatures of the members Vigil binds.
package net.minecraft.client.multiplayer;

import net.minecraft.entity.player.EntityPlayer;
import net.minecraft.item.ItemStack;
import vigilprobe.Probe;

public class PlayerControllerMP {
    public ItemStack windowClick(int windowId, int slotId, int mouseButton, int mode, EntityPlayer player) {
        vigilprobe.Faults.throwAt("click-throws");
        Probe.event("click window=" + windowId + " slot=" + slotId + " button=" + mouseButton + " mode=" + mode);
        return null;
    }
}
