// Stand-in (P9_PLAN.md §4.4): the client, its scheduled tasks and the fields Vigil reads.
package net.minecraft.client;

import com.google.common.util.concurrent.ListenableFuture;
import java.util.ArrayDeque;
import java.util.concurrent.Executor;
import java.util.concurrent.FutureTask;
import net.minecraft.client.audio.SoundHandler;
import net.minecraft.client.entity.EntityPlayerSP;
import net.minecraft.client.gui.GuiIngame;
import net.minecraft.client.gui.GuiScreen;
import net.minecraft.client.multiplayer.PlayerControllerMP;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.multiplayer.WorldClient;
import net.minecraft.client.network.NetHandlerPlayClient;
import net.minecraft.client.renderer.RenderGlobal;
import net.minecraft.client.renderer.entity.RenderManager;
import net.minecraft.client.renderer.texture.TextureManager;
import net.minecraft.util.Timer;
import vigilprobe.Probe;

public class Minecraft {
    private static Minecraft theMinecraft;
    public RenderGlobal renderGlobal;
    public WorldClient theWorld;
    public EntityPlayerSP thePlayer;
    public GuiIngame ingameGUI = new GuiIngame();
    public GuiScreen currentScreen;
    public PlayerControllerMP playerController;
    public int displayWidth = 854;
    public int displayHeight = 480;
    private final Timer timer = new Timer();
    private ServerData currentServerData;
    private NetHandlerPlayClient netHandler;
    private final SoundHandler mcSoundHandler = new SoundHandler();
    private final TextureManager renderEngine = new TextureManager();
    private final RenderManager renderManager = new RenderManager();
    private final ArrayDeque<FutureTask<Object>> scheduledTasks = new ArrayDeque<FutureTask<Object>>();

    public Minecraft() {
        theMinecraft = this;
        renderGlobal = new RenderGlobal(this);
    }

    public static Minecraft getMinecraft() {
        return theMinecraft;
    }

    public void displayGuiScreen(GuiScreen screen) {
        vigilprobe.Faults.throwAt("screen-throws");
        Probe.event("screen " + (screen == null ? "null" : screen.getClass().getName()));
        currentScreen = screen;
    }

    public SoundHandler getSoundHandler() {
        return mcSoundHandler;
    }

    public TextureManager getTextureManager() {
        return renderEngine;
    }

    public RenderManager getRenderManager() {
        return renderManager;
    }

    public NetHandlerPlayClient getNetHandler() {
        if (vigilprobe.Faults.nullAt("nethandler-null")) {
            return null;
        }
        return netHandler;
    }

    public ServerData getCurrentServerData() {
        return currentServerData;
    }

    /** Joins a server: the world, the local player, the connection and the controller appear together. */
    public void join(ServerData server, WorldClient world, EntityPlayerSP player, NetHandlerPlayClient handler) {
        currentServerData = server;
        theWorld = world;
        thePlayer = player;
        netHandler = handler;
        playerController = world == null ? null : new PlayerControllerMP();
        renderManager.worldObj = world;
    }

    public ListenableFuture<Object> addScheduledTask(Runnable task) {
        Task t = new Task(task);
        synchronized (scheduledTasks) {
            scheduledTasks.add(t);
        }
        return t;
    }

    /** The client thread's turn at the scheduled tasks, as runGameLoop does. */
    public int runScheduledTasks() {
        int n = 0;
        while (true) {
            FutureTask<Object> t;
            synchronized (scheduledTasks) {
                t = scheduledTasks.poll();
            }
            if (t == null) return n;
            t.run();
            ++n;
        }
    }

    private static final class Task extends FutureTask<Object> implements ListenableFuture<Object> {
        Task(Runnable r) {
            super(r, null);
        }

        public void addListener(Runnable listener, Executor executor) {
            executor.execute(listener);
        }
    }
}
