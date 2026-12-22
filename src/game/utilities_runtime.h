#pragma once
// Vigil game layer — runs the Utilities (the Rust services, through the clients of
// src/shadow/services_script.h) against the live client: chat lines, player spawns, the Bed Wars
// shop and keyboard shortcuts.

#include "../shadow/services_script.h"
#include "../utilities/utilities.h"
#include "context.h"

#include <windows.h>
#include <jni.h>

#include <atomic>
#include <string>
#include <vector>

namespace vigil {
struct Setting;
}

namespace vigil::game {

class UtilitiesRuntime {
public:
    void onChat(const std::string& cleanLine, bool bedwarsPregame, bool hypixel, double nowMs);
    void onSpawns(const std::vector<int>& entityIds, double nowMs);
    void onWorldChanged();
    // Minecraft thread, once per pump.
    void update(JNIEnv* env, jobject mc, const ContextDetector& ctx, bool hypixel, bool chatAvailable, double nowMs);
    // Window procedure (Minecraft thread): Fast Buy swallows left clicks in the Quick Buy menu.
    bool onMouse(UINT msg);
    // Keyboard shortcut; returns the utility it toggled, or nullptr.
    Setting* onHotkey(int vk);
    // RUST_PLAN P7A: the utilities are the Rust services; every call goes through a client to this
    // caller (shadow/services_driver.h). nullptr: every call answers idle.
    void setCaller(shadow::ServicesCaller* c);

private:
    void announce(JNIEnv* env, jobject mc, const std::string& text);
    bool resolveShop(JNIEnv* env, jobject mc);
    // `nameRead`/`name`: the first slot's name, when read (the live JNI shadow's S6, P9_PLAN.md §4.3).
    bool quickBuyVisible(JNIEnv* env, jobject screen, bool* nameRead = nullptr, std::string* name = nullptr);
    bool replayClick(JNIEnv* env, jobject mc, jobject screen, int& slotOut);

    // The utilities, as clients of the Rust services with the C++ objects' methods (shadow/services_script.h).
    shadow::AutoWhoClient autoWho_;
    shadow::PartyChatClient party_;
    shadow::QueueClient queue_;
    shadow::ServicesCaller* caller_ = nullptr;
    std::atomic<bool> quickBuyOpen_{false};
    std::atomic<int> pendingClicks_{0};
    std::atomic<bool> buttonHeld_{false};
    std::atomic<long long> lastQueuedMs_{0};
    int failStreak_ = 0;
    bool fastBuyAnnounced_ = false;

    bool shopResolved_ = false, shopFailed_ = false;
    jclass clsChest_ = nullptr, clsContainer_ = nullptr;
    jfieldID fLowerInv_ = nullptr, fTheSlot_ = nullptr, fInvSlots_ = nullptr, fSlotNumber_ = nullptr, fWindowId_ = nullptr;
    jfieldID fController_ = nullptr, fPlayer_ = nullptr;
    jmethodID mStackInSlot_ = nullptr, mDisplayName_ = nullptr, mWindowClick_ = nullptr;
};

}  // namespace vigil::game
