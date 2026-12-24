import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.achievement.GuiAchievement;

// Minecraft 1.8.9 where Vigil has no hook of the call that shows a frame (vigil-runtime's game/modern/picture.rs): takes the place of the
// game's notes about achievements, which are the last thing that the game draws in a frame. Vigil draws after them.
public final class VigilNotes extends GuiAchievement {
    public VigilNotes(Minecraft game) {
        super(game);
    }

    @Override
    public void updateAchievementWindow() {
        super.updateAchievementWindow();
        nativeDraw(null);
    }

    private static native void nativeDraw(Object nothing);
}
