#include "ui_driver.h"

#include "host.h"
#include "vigil_rs.h"

#include "../core/log.h"

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <algorithm>
#include <chrono>

namespace vigil::shadow {

void UiDriver::start(ui::Host* host, EngineHost* engineHost, const std::string& marksPath) {
    host_ = host;
    engineHost_ = engineHost;
    marksPath_ = marksPath;
    // The runtime starts on its injection thread; the client thread makes the first call (a frame).
    thread_ = 0;
    reason_.clear();
    restarts_ = 0;
    if (failNextStart_) {
        failNextStart_ = false;
        state_ = State::Unavailable;
        reason_ = "the Rust interface could not start: refused by the harness";
        log::writef("runtime", "interface: %s; no menu or HUD this game start (detection continues)", reason_.c_str());
        return;
    }
    if (createInterface()) {
        state_ = State::Running;
        log::write("runtime", "interface: the Rust UI draws");
        return;
    }
    state_ = State::Unavailable;
    reason_ = "the Rust interface could not start: " + rust_.failure();
    log::writef("runtime", "interface: %s; no menu or HUD this game start (detection continues)", reason_.c_str());
}

bool UiDriver::createInterface() {
    if (!rust_.create(host_, marksPath_)) return false;
    if (!recordsDir_.empty() && !rust_.command(13, recordsDir_)) return false;
    if (previewMode_ && !rust_.command(12, "1")) return false;
    return true;
}

ui::InterfaceInfo UiDriver::status() const {
    ui::InterfaceInfo s;
    switch (state_) {
        case State::Running: s.mode = "Rust"; break;
        case State::Restarted: s.mode = "Rust \xC2\xB7 restarted"; break;
        case State::Stopped: s.mode = "Stopped"; break;
        case State::Unavailable: s.mode = "Unavailable"; break;
    }
    s.reason = reason_;
    s.frames = frames_;
    s.avgMicros = timedFrames_ ? micros_ / static_cast<double>(timedFrames_) : 0.0;
    s.peakMicros = peak_;
    return s;
}

VigilRsEngine* UiDriver::engineHandle() const {
    if (!engineHost_ || !engineHost_->running()) return nullptr;
    return engineHost_->rust().handle();
}

void UiDriver::onThread() {
    const unsigned long t = GetCurrentThreadId();
    if (thread_ == 0) thread_ = t;   // the first call after start() names the client thread
    if (t == thread_) return;
    if (otherThreadCalls_++ == 0) {
        log::write("runtime", "interface: called from a thread other than the client thread (a runtime bug; counted)");
    }
}

void UiDriver::fail(const std::string& why) {
    if (!available()) return;
    // The handle is poisoned (a caught panic) or refused: it is freed; its GL objects are left to the
    // context, as when the game destroys it.
    rust_.destroy();
    if (state_ == State::Running && restarts_ == 0) {
        ++restarts_;
        if (createInterface() && rust_.command(17)) {
            state_ = State::Restarted;
            reason_ = why;
            log::writef("runtime", "interface: the Rust UI failed (%s); a fresh one took over", why.c_str());
            // A menu that was showing reopens (command 1), on Overview (command 6 only navigates): the
            // failed interface's navigation is gone.
            if (wasOpen_ && (!rust_.command(1) || !rust_.command(6, "overview"))) {
                fail(rust_.failure());
            }
            return;
        }
        const std::string again = rust_.failure();
        rust_.destroy();
        state_ = State::Stopped;
        reason_ = why + "; a fresh interface could not start: " + again;
    } else {
        state_ = State::Stopped;
        reason_ = (restarts_ ? "failed again after a restart: " : "") + why;
    }
    wasOpen_ = false;
    log::writef("runtime", "interface: the Rust UI stopped (%s); no menu or HUD this game start (detection continues)",
                reason_.c_str());
}

// ── Lifecycle ────────────────────────────────────────────────────────────────────────────────

void UiDriver::open() {
    onThread();
    if (available() && !rust_.command(1)) fail(rust_.failure());
}

void UiDriver::requestClose() {
    onThread();
    if (available() && !rust_.command(2)) fail(rust_.failure());
}

void UiDriver::forceClose() {
    onThread();
    if (!available()) return;
    if (!rust_.command(3)) fail(rust_.failure());
    else wasOpen_ = false;
}

bool UiDriver::isOpen() {
    onThread();
    if (!available()) return false;
    RustUi::State st;
    if (rust_.state(st)) {
        wasOpen_ = st.open;
        return st.open;
    }
    fail(rust_.failure());
    return available() && isOpen();
}

bool UiDriver::closeFinished() {
    onThread();
    // Without an interface nothing is showing: the host releases the screen that hosted the menu.
    if (!available()) return true;
    RustUi::State st;
    if (rust_.state(st)) return st.closeFinished;
    fail(rust_.failure());
    return !available() || closeFinished();
}

void UiDriver::acknowledgeClosed() {
    onThread();
    if (available() && !rust_.command(4)) fail(rust_.failure());
}

void UiDriver::focusPlayer(const std::string& key) {
    onThread();
    if (available() && !rust_.command(5, key)) fail(rust_.failure());
}

void UiDriver::openTo(const std::string& page, const std::string& playerKey, const std::string& tab, const std::string& section) {
    onThread();
    if (available() && !rust_.command(6, page, playerKey, tab, section)) fail(rust_.failure());
}

void UiDriver::openSearch(const std::string& query) {
    onThread();
    if (available() && !rust_.command(7, query)) fail(rust_.failure());
}

void UiDriver::previewOption(const std::string& option) {
    onThread();
    if (available() && !rust_.command(8, option)) fail(rust_.failure());
}

void UiDriver::showActivation() {
    onThread();
    if (available() && !rust_.command(9)) fail(rust_.failure());
}

void UiDriver::notify(const std::string& title, const std::string& body) {
    onThread();
    if (available() && !rust_.command(10, title, body)) fail(rust_.failure());
}

// ── Input ────────────────────────────────────────────────────────────────────────────────────
// The input an interface failed on is not given to the fresh one: it may be what made it fail.

void UiDriver::onMouseMove(int x, int y) {
    onThread();
    if (available() && !rust_.input(1, x, y, 0, 0, 0.0)) fail(rust_.failure());
}

void UiDriver::onMouseButton(int button, bool down, int x, int y) {
    onThread();
    if (available() && !rust_.input(2, button, down ? 1 : 0, x, y, 0.0)) fail(rust_.failure());
}

void UiDriver::onMouseWheel(float notches) {
    onThread();
    if (available() && !rust_.input(3, 0, 0, 0, 0, notches)) fail(rust_.failure());
}

void UiDriver::onChar(unsigned int codepoint) {
    onThread();
    if (available() && !rust_.input(4, static_cast<int>(codepoint), 0, 0, 0, 0.0)) fail(rust_.failure());
}

void UiDriver::onKey(int vk, bool down, bool ctrl, bool shift) {
    onThread();
    if (available() && !rust_.input(5, vk, down ? 1 : 0, ctrl ? 1 : 0, shift ? 1 : 0, 0.0)) fail(rust_.failure());
}

ui::Cursor UiDriver::cursor() {
    onThread();
    if (!available()) return ui::Cursor::Arrow;
    RustUi::State st;
    if (!rust_.state(st)) {
        fail(rust_.failure());
        return ui::Cursor::Arrow;
    }
    switch (st.cursor) {
        case 1: return ui::Cursor::Hand;
        case 2: return ui::Cursor::IBeam;
        case 3: return ui::Cursor::Resize;
        default: return ui::Cursor::Arrow;
    }
}

bool UiDriver::textInputActive() {
    onThread();
    if (!available()) return false;
    RustUi::State st;
    if (rust_.state(st)) return st.textInputActive;
    fail(rust_.failure());
    return false;
}

// ── Frames ───────────────────────────────────────────────────────────────────────────────────

void UiDriver::render(int width, int height, double nowMs, bool inGameHud) {
    onThread();
    if (!available()) return;
    const auto t0 = std::chrono::steady_clock::now();
    const std::uint64_t gen = engineHost_ ? engineHost_->engineGeneration() : 0;
    if (rust_.render(engineHandle(), gen, width, height, nowMs, inGameHud)) {
        RustUi::State st;
        if (rust_.state(st)) wasOpen_ = st.open;
        else fail(rust_.failure());
    } else {
        fail(rust_.failure());
        // The fresh interface draws this frame (a menu that was open is open again).
        if (available() && !rust_.render(engineHandle(), gen, width, height, nowMs, inGameHud)) fail(rust_.failure());
    }
    // The frame may have applied the user's marks edits to the engine (P7D): the runtime's next query reads them.
    if (engineHost_) engineHost_->noteExternalChange();
    const double us = std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - t0).count();
    ++frames_;
    ++timedFrames_;
    micros_ += us;
    peak_ = std::max(peak_, us);
}

void UiDriver::releaseGraphics() {
    onThread();
    if (rust_.exists()) rust_.command(11);
}

bool UiDriver::highlightColors(float confidence, std::uint32_t& severityRgb, std::uint32_t& verdictRgb) {
    if (vigil_rs_theme_highlight(confidence, &severityRgb, &verdictRgb) == VIGIL_RS_OK) return true;
    // Neutral: a light grey ring and verdict, so a highlight still shows which players it marks.
    severityRgb = 0xC8C8C8;
    verdictRgb = 0xC8C8C8;
    if (!highlightRefusedLogged_) {
        highlightRefusedLogged_ = true;
        log::write("runtime", "interface: the highlight colors were refused by the library; neutral colors are used");
    }
    return false;
}

void UiDriver::setPreviewMode(bool preview) {
    previewMode_ = preview;
    if (rust_.exists()) rust_.command(12, preview ? "1" : "0");
}

void UiDriver::configureRecords(const std::string& dataDir) {
    recordsDir_ = dataDir;
    if (rust_.exists()) rust_.command(13, dataDir);
}

std::string UiDriver::trace(std::uint32_t kind, const std::string& arg) {
    if (!available()) return {};
    return rust_.trace(engineHandle(), kind, arg);
}

}  // namespace vigil::shadow
