#pragma once
// Vigil.exe's C++ launcher: one frame of its window (RUST_PLAN.md P8, P8_PLAN.md §1.4 A2). Moved out of
// launcher.cpp's frame loop unchanged so the harness can draw any state offscreen and the frames could
// be frozen as the Rust launcher's reference. Removed at the P8 completion with the C++ toolkit.

#include "../ui/font.h"
#include "../ui/gfx.h"
#include "launcher_core.h"

#include <string>
#include <vector>

namespace vigil::launcher {

inline constexpr int kW = 480, kH = 340;

// What a frame shows: a copy of the shared state.
struct Snapshot {
    Step steps[4] = {{"Preparing Vigil", ""}, {"Finding Lunar Client", ""}, {"Starting inside the game", ""}, {"Coming online", ""}};
    bool finished = false;
    bool success = false;
    std::string headline = "Starting Vigil";
    std::string message;
    double finishedAt = 0.0;
};

struct ButtonHit { ui::Rect rc; int id; };   // 1 close, 2 open logs

Snapshot snapshotOf(Shared& g);

// Draws between Renderer::begin and end (dp coordinates; the mouse in dp). Returns the buttons.
void drawFrame(ui::Renderer& renderer, ui::Fonts& fonts, const Snapshot& snap, double now, double openedAt, float mx, float my,
               const std::string& version, std::vector<ButtonHit>& buttons);

}  // namespace vigil::launcher
