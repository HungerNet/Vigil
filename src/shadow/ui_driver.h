#pragma once
// Vigil — the UI driver (RUST_PLAN.md P7C-1, P7C_COMPLETION_PLAN.md §3.3): the Rust interface and
// what happens when it fails. The C++ interface was removed in P7C-1; there is no fallback interface.
//
//   Running      the Rust interface (rust_ui.h) draws the menu and the HUD and reads the Rust engine
//   Restarted    the interface failed once (a caught panic or a refusal) and a fresh one replaced it at
//                once: a menu that was open reopens on Overview; the failing input is not replayed; alerts
//                and the match briefing already announced are not announced again
//   Stopped      it failed again, or the fresh one could not start: no menu and no HUD for the rest of
//                this game start; requests to open it are refused (the runtime says so in chat) and the
//                menu's host screen is released. Detection, the files, chat alerts, the chat briefing,
//                alert sounds and the world highlight continue: they never depended on the interface
//   Unavailable  the interface could not start at all (as Stopped)
//
// Everything after start() runs on the client thread (start() itself runs on the runtime's injection
// thread, before the first frame): the first call after start() names that thread, and a call from
// another thread is logged once and counted (it is not refused: the interface is not thread-safe, so
// such a call is a runtime bug to fix, not a state to recover from).

#include "rust_ui.h"
#include "ui_host.h"

#include <cstdint>
#include <string>

namespace vigil::shadow {

class EngineHost;

class UiDriver {
public:
    enum class State { Running, Restarted, Stopped, Unavailable };

    // `engineHost` gives the frame its engine (null: the interface keeps its own marks store);
    // `marksPath` is the user's marks file (that store's). Call after the settings were registered and
    // loaded (registerInterfaceSettings, ui_settings.h).
    void start(ui::Host* host, EngineHost* engineHost, const std::string& marksPath);
    State state() const { return state_; }
    // Running or Restarted: the interface draws and takes input.
    bool available() const { return state_ == State::Running || state_ == State::Restarted; }
    ui::InterfaceInfo status() const;
    std::uint64_t otherThreadCalls() const { return otherThreadCalls_; }

    void open();
    void requestClose();
    void forceClose();
    bool isOpen();
    bool closeFinished();
    void acknowledgeClosed();
    void focusPlayer(const std::string& key);
    void openTo(const std::string& page, const std::string& playerKey = {}, const std::string& tab = {},
                const std::string& section = {});
    void openSearch(const std::string& query = {});
    void previewOption(const std::string& option);
    void showActivation();
    void notify(const std::string& title, const std::string& body);

    void onMouseMove(int x, int y);
    void onMouseButton(int button, bool down, int x, int y);
    void onMouseWheel(float notches);
    void onChar(unsigned int codepoint);
    void onKey(int vk, bool down, bool ctrl, bool shift);
    ui::Cursor cursor();
    bool textInputActive();

    void render(int width, int height, double nowMs, bool inGameHud);
    void releaseGraphics();

    // The world highlight's colors (0xRRGGBB) for a confidence: the interface theme's severity color
    // and its verdict color (vigil_rs_theme_highlight, ABI 6). They do not need a running interface:
    // the theme is the library's, kept current by the interface's frames (and the settings it applied
    // last). False, with neutral colors, if the library refuses (logged once).
    bool highlightColors(float confidence, std::uint32_t& severityRgb, std::uint32_t& verdictRgb);

    // The preview harness.
    void setPreviewMode(bool preview);
    void configureRecords(const std::string& dataDir);
    RustUi& rust() { return rust_; }
    // Restarts the frame timing (the harness measures steady frames, after the first ones built their
    // font atlases and blur targets).
    void resetTiming() { timedFrames_ = 0; micros_ = 0.0; peak_ = 0.0; }
    // The probes the harness compares (1 focus, 2 search results, 3 navigation state, 4 labels).
    std::string trace(std::uint32_t kind, const std::string& arg);
    // The harness's Unavailable test: the next start() fails as if the library refused.
    void failNextStart() { failNextStart_ = true; }

private:
    // A failure of the interface: restart once, else stop. `wasOpen` says whether a menu was showing.
    void fail(const std::string& why);
    bool createInterface();
    void onThread();
    VigilRsEngine* engineHandle() const;

    ui::Host* host_ = nullptr;
    EngineHost* engineHost_ = nullptr;
    std::string marksPath_;
    std::string recordsDir_;
    bool previewMode_ = false;
    State state_ = State::Unavailable;
    std::string reason_;
    RustUi rust_;
    bool wasOpen_ = false;
    bool failNextStart_ = false;
    unsigned restarts_ = 0;
    unsigned long thread_ = 0;
    std::uint64_t otherThreadCalls_ = 0;
    bool highlightRefusedLogged_ = false;
    std::uint64_t frames_ = 0, timedFrames_ = 0;
    double micros_ = 0.0, peak_ = 0.0;
};

}  // namespace vigil::shadow
