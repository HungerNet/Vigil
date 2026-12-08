#pragma once
// Vigil — the UI driver (RUST_PLAN.md P7C, P7C_PLAN.md §2.3, §2.4, §2.8): which interface draws.
//
//   Rust        (default) the Rust interface (rust_ui.h) draws the menu and the HUD and reads the Rust
//               engine directly; the C++ App is initialized beside it (it registered the settings) and
//               follows without drawing (its theme for the nametag colors, its alert cursor), so it can
//               take over at any frame
//   C++         (diagnostics.cppUi, hidden) the C++ UI, exactly as before P7C — the fallback for one release
//   Took over   a Rust interface failure (a caught panic or a refusal): the C++ UI draws for the rest of
//               this game start; a menu that was open stays open
//
// The driver has the App's public interface: the runtime and the preview call it instead of
// ui::App::instance(). Everything runs on the client thread.

#include "../ui/app.h"
#include "rust_ui.h"

#include <cstdint>
#include <string>

namespace vigil::shadow {

class EngineHost;

class UiDriver {
public:
    enum class Mode { Rust, Cpp, TookOver };

    // `engineHost` gives the frame its engine (null: the Rust interface keeps its own marks store);
    // `useCpp` is diagnostics.cppUi; `marksPath` is the user's marks file (the store without an engine).
    // Call after ui::App::instance().initialize() and after the settings were loaded.
    void start(ui::Host* host, EngineHost* engineHost, bool useCpp, const std::string& marksPath);
    Mode mode() const { return mode_; }
    ui::InterfaceInfo status() const;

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

    // The preview harness.
    void setPreviewMode(bool preview);
    void configureRecords(const std::string& dataDir);
    RustUi& rust() { return rust_; }
    // Restarts the frame timing (the harness measures steady frames, after the first ones built their
    // font atlases and blur targets).
    void resetTiming() { timedFrames_ = 0; micros_ = 0.0; peak_ = 0.0; }
    // The probes the harness compares (1 focus, 2 search results, 3 navigation state) of the interface
    // that draws.
    std::string trace(std::uint32_t kind, const std::string& arg);

private:
    void takeOver(const std::string& why);
    bool rustDraws() const { return mode_ == Mode::Rust; }
    VigilRsEngine* engineHandle() const;

    ui::Host* host_ = nullptr;
    EngineHost* engineHost_ = nullptr;
    Mode mode_ = Mode::Cpp;
    std::string reason_;
    RustUi rust_;
    bool rustWasOpen_ = false;
    bool startFailed_ = false;
    std::uint64_t frames_ = 0, timedFrames_ = 0;
    double micros_ = 0.0, peak_ = 0.0;
};

}  // namespace vigil::shadow
