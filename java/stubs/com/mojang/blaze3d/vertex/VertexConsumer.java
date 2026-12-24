package com.mojang.blaze3d.vertex;

// Compile-time stub. The real class is provided by the game at runtime.
public interface VertexConsumer {
    VertexConsumer addVertex(float x, float y, float z);

    VertexConsumer setUv(float u, float v);

    VertexConsumer setColor(int argb);
}
