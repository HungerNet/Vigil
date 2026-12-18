#pragma once
// Vigil game layer — how one player is highlighted in the world (no JNI: the runtime's logic computes it,
// world_render.cpp draws it; RUST_PLAN.md P7D, P7D_PLAN.md §3.4).

// How one player is highlighted. Colors come from the active theme's suspicion language.
struct HighlightStyle {
    int rgb = 0;              // outline color (0xRRGGBB)
    int ringRgb = 0;          // marker ring: Vigil's confidence color (as on the halo)
    float fillAlpha = 0.f;    // tinted volume (0 = none)
    bool marker = false;      // draw the over-head marker
    int tier = 0;             // 0 none, 1 elevated, 2 high, 3 critical (marker glyph shape)
    float confidence = 0.f;   // 0..100 (marker ring)
    bool confirmed = false;   // the user's verdict (marker shows the verdict glyph)
    int verdictRgb = 0;
};
