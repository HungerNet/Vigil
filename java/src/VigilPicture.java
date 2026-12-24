import com.mojang.blaze3d.pipeline.RenderPipeline;
import com.mojang.blaze3d.vertex.VertexConsumer;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import net.minecraft.client.gui.navigation.ScreenRectangle;
import net.minecraft.client.gui.render.TextureSetup;
import net.minecraft.client.gui.render.state.GuiElementRenderState;

// Minecraft 1.21.11 and later: a part of Vigil's picture, as an element of the game's own interface. The game draws it with whatever
// it draws with. game/modern/picture.rs makes them.
public final class VigilPicture implements GuiElementRenderState {
    private final RenderPipeline pipeline;
    private final TextureSetup texture;
    private final ScreenRectangle area;
    // Five numbers for each corner: x, y, the place in the texture (floats, by their bits), the color. Four corners make a quad.
    private final int[] corners;
    private final int from;
    private final int to;
    private final boolean textured;

    public VigilPicture(RenderPipeline pipeline, TextureSetup texture, ScreenRectangle area, int[] corners, int from, int to,
                        boolean textured) {
        this.pipeline = pipeline;
        this.texture = texture;
        this.area = area;
        this.corners = corners;
        this.from = from;
        this.to = to;
        this.textured = textured;
    }

    @Override
    public void buildVertices(VertexConsumer out) {
        for (int i = from; i < to; i += 5) {
            out.addVertex(Float.intBitsToFloat(corners[i]), Float.intBitsToFloat(corners[i + 1]), 0.0F);
            if (textured) {
                out.setUv(Float.intBitsToFloat(corners[i + 2]), Float.intBitsToFloat(corners[i + 3]));
            }
            out.setColor(corners[i + 4]);
        }
    }

    @Override
    public RenderPipeline pipeline() {
        return pipeline;
    }

    @Override
    public TextureSetup textureSetup() {
        return texture;
    }

    // What a clip cuts off is cut off already.
    @Override
    public ScreenRectangle scissorArea() {
        return null;
    }

    // All of the screen for every part: so the game draws them one after the other, in Vigil's order.
    @Override
    public ScreenRectangle bounds() {
        return area;
    }

    // A texture's pixels where the game can read them.
    static ByteBuffer bytes(int[] pixels) {
        ByteBuffer bytes = ByteBuffer.allocateDirect(pixels.length * 4).order(ByteOrder.nativeOrder());
        bytes.asIntBuffer().put(pixels);
        return bytes;
    }
}
