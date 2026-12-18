#include "ui_settings.h"

#include "../core/settings.h"
#include "../identity/identity.h"
#include "../utilities/utilities.h"

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <string>
#include <vector>

namespace vigil::shadow {

namespace {

// The built-in themes and the accents, in the order of vigil-ui's theme.rs (and of the C++ toolkit's
// theme.cpp, which the launcher still uses until P8).
const std::vector<std::string> kThemes = {"Midnight", "Vesper", "Obsidian", "Glacier", "Aurora",
                                          "Verdant",  "Dusk",   "Paper",    "Signal"};
const std::vector<std::string> kAccents = {"Theme", "Iris", "Gold", "Mint", "Coral", "Violet", "Sky"};

// src/ui/sound.cpp registerSoundSettings (removed with the C++ interface).
void registerSoundSettings() {
    auto& S = Settings::instance();
    Setting* mode = &S.addChoice("ui.sounds", "Interface sounds", 0, {"Off", "On"},
                                 "Short, quiet sounds when something happens out of view: a detection notification, the match "
                                 "briefing, a confirmation or exemption you made, a saved or imported profile, or an error. "
                                 "Never for clicks or navigation.");
    mode->group = "Accessibility";
    Setting* volume = &S.addFloat("ui.soundVolume", "Sound volume", 0.5, {0.05, 1.0, 0.05, 2, ""},
                                  "Loudness of interface sounds, relative to your system volume.");
    volume->group = "Accessibility";
    volume->warning = "Interface sounds are off; this volume applies when they are on.";
    volume->warnWhen = [mode](const Setting&) { return mode->i() == 0; };
}

}  // namespace

// src/ui/app.cpp App::Impl::registerSettings (removed with the C++ interface), field for field.
void registerInterfaceSettings() {
    auto& S = Settings::instance();
    std::vector<std::string> names = kThemes;
    names.push_back("Custom");
    auto grp = [](Setting& s, const char* g, bool adv = false) -> Setting& { s.group = g; s.advanced = adv; return s; };
    grp(S.addChoice("ui.theme", "Theme", 0, names, "The overall look of Vigil."), "Appearance");
    grp(S.addChoice("ui.accent", "Accent", 0, kAccents, "Accent color used for focus, selection and charts. "
                                                        "\"Theme\" keeps each theme's own signature color."),
        "Appearance");
    Setting& uiScale = grp(S.addFloat("ui.scale", "Interface scale", 1.0, {0.8, 1.4, 0.05, 2, "x"},
                                      "Size of the Vigil interface relative to the game window."), "Appearance");
    uiScale.deferred = true;
    grp(S.addChoice("ui.motion", "Motion", 0, {"Full", "Reduced", "Off"},
                    "Reduced keeps state changes but removes travel and overshoot. Off disables animation."),
        "Accessibility");
    grp(S.addChoice("ui.contrast", "Text contrast", 0, {"Standard", "Higher"},
                    "Higher lifts secondary text, captions and borders in every theme, for readability on "
                    "bright screens or at a distance."),
        "Accessibility");
    grp(S.addChoice("ui.focusRing", "Keyboard focus ring", 0, {"When using the keyboard", "Always"},
                    "Tab and Shift+Tab move through every control; Enter or Space activates it; arrows adjust "
                    "sliders, choices and lists. The ring shows where you are."),
        "Accessibility");
    registerSoundSettings();
    grp(S.addFloat("ui.blur", "Backdrop blur", 1.0, {0.0, 1.0, 0.05, 2, ""},
                   "How strongly the game behind Vigil is blurred while the menu is open."), "Appearance");
    grp(S.addFloat("ui.toastSeconds", "Notification duration", 6.0, {2.0, 20.0, 0.5, 1, "s"},
                   "How long on-screen detection notifications stay visible. Critical detections and "
                   "notifications that combine several checks stay a little longer."), "Alerts");
    grp(S.addChoice("ui.toastPosition", "Notification position", 0, {"Top right", "Top left", "Bottom right", "Bottom left"},
                    "Where detection notifications appear on screen."), "Alerts");
    grp(S.addChoice("alerts.briefing", "Match briefing", 1, {"Off", "On screen", "Screen and chat"},
                    "A few seconds into each match, lists the players worth knowing about: those you "
                    "confirmed or watch, players detected before, and nicked players. Nothing is shown "
                    "when nobody stands out."),
        "Alerts");
    grp(S.addKey("ui.menuKey", "Open Vigil", VK_RSHIFT,
                 "Opens Vigil while no other screen is open. Pressing it while a detection notification is "
                 "visible opens that player. You can also type /vigil in chat."), "Keybinds");
    Setting& onboarded = S.addBool("ui.onboarded", "Introduction seen", false, "Whether the first-run introduction was shown.");
    onboarded.group = "";
    // Theme editor (Settings → Appearance).
    grp(S.addChoice("ui.custom.base", "Start from", 0, kThemes, "The built-in theme your custom theme is based on."),
        "Theme editor");
    grp(S.addFloat("ui.custom.hue", "Accent hue", 228.0, {0.0, 360.0, 1.0, 0, "\xC2\xB0"},
                   "Hue of the accent color, used for focus, selection and charts."), "Theme editor");
    grp(S.addFloat("ui.custom.tint", "Surface tint", 0.3, {0.0, 1.0, 0.05, 2, ""},
                   "How much the surfaces lean toward the accent hue."), "Theme editor");
    grp(S.addFloat("ui.custom.contrast", "Contrast", 1.0, {0.8, 1.4, 0.05, 2, "x"},
                   "Strength of borders and secondary text."), "Theme editor");
    grp(S.addFloat("ui.custom.radius", "Corner radius", 1.0, {0.5, 1.5, 0.05, 2, "x"},
                   "Roundness of windows, cards and controls."), "Theme editor");
    grp(S.addFloat("ui.custom.glow", "Glow", 0.5, {0.0, 1.0, 0.05, 2, ""},
                   "Soft light around accented elements."), "Theme editor");
    utilities::registerSettings();
    identity::registerSettings();
}

}  // namespace vigil::shadow
