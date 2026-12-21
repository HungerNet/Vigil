// Stand-in (P9_PLAN.md §4.4): the client, its scheduled tasks and the fields Vigil reads.
package net.minecraft.client;

import com.google.common.util.concurrent.ListenableFuture;
import java.util.ArrayDeque;
import java.util.concurrent.Executor;
import java.util.concurrent.FutureTask;
import net.minecraft.client.renderer.RenderGlobal;

public class Minecraft {
    private static Minecraft theMinecraft;
    public RenderGlobal renderGlobal;
    private final ArrayDeque<FutureTask<Object>> scheduledTasks = new ArrayDeque<FutureTask<Object>>();

    public Minecraft() {
        theMinecraft = this;
        renderGlobal = new RenderGlobal(this);
    }

    public static Minecraft getMinecraft() {
        return theMinecraft;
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
