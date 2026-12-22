// Stand-in (P9_PLAN.md §4.4): Guava's ListenableFuture, the return type of Minecraft.addScheduledTask.
package com.google.common.util.concurrent;

import java.util.concurrent.Executor;
import java.util.concurrent.Future;

public interface ListenableFuture<V> extends Future<V> {
    void addListener(Runnable listener, Executor executor);
}
