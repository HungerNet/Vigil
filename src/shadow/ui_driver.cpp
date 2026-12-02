#include "ui_driver.h"

#include "host.h"

#include "../core/log.h"

#include <algorithm>
#include <chrono>

namespace vigil::shadow {

namespace {

ui::App& cppApp() { return ui::App::instance(); }

}  // namespace

void UiDriver::start(ui::Host* host, EngineHost* engineHost, bool useCpp, const std::string& marksPath) {
    host_ = host;
    engineHost_ = engineHost;
    reason_.clear();
    startFailed_ = false;
    if (useCpp) {
        mode_ = Mode::Cpp;
        reason_ = "diagnostics.cppUi is on";
        log::write("runtime", "interface: the C++ UI draws (diagnostics.cppUi)");
        return;
    }
    if (rust_.create(host, marksPath)) {
        mode_ = Mode::Rust;
        log::write("runtime", "interface: the Rust UI draws");
        return;
    }
    mode_ = Mode::TookOver;
    startFailed_ = true;
    reason_ = "the Rust UI could not start: " + rust_.failure();
    log::writef("runtime", "interface: %s; the C++ UI draws", reason_.c_str());
}

ui::InterfaceInfo UiDriver::status() const {
    ui::InterfaceInfo s;
    switch (mode_) {
        case Mode::Rust: s.mode = "Rust"; break;
        case Mode::Cpp: s.mode = "C++ \xC2\xB7 fallback"; break;
        case Mode::TookOver: s.mode = startFailed_ ? "C++ \xC2\xB7 Rust could not start" : "C++ \xC2\xB7 took over from Rust"; break;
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

void UiDriver::takeOver(const std::string& why) {
    if (mode_ != Mode::Rust) return;
    mode_ = Mode::TookOver;
    reason_ = why;
    log::writef("runtime", "interface: the Rust UI failed (%s); the C++ UI takes over for this game start", why.c_str());
    // The handle is poisoned: its GL objects (font atlases) are left to the context; it is freed.
    rust_.destroy();
    // A menu that was open stays open, now drawn by the C++ UI.
    if (rustWasOpen_) cppApp().open();
}

// ── Lifecycle ────────────────────────────────────────────────────────────────────────────────

void UiDriver::open() {
    if (rustDraws()) { if (!rust_.command(1)) takeOver(rust_.failure()); else return; }
    cppApp().open();
}

void UiDriver::requestClose() {
    if (rustDraws()) { if (!rust_.command(2)) takeOver(rust_.failure()); else return; }
    cppApp().requestClose();
}

void UiDriver::forceClose() {
    if (rustDraws()) { if (!rust_.command(3)) takeOver(rust_.failure()); else { rustWasOpen_ = false; return; } }
    cppApp().forceClose();
}

bool UiDriver::isOpen() {
    if (rustDraws()) {
        RustUi::State st;
        if (rust_.state(st)) { rustWasOpen_ = st.open; return st.open; }
        takeOver(rust_.failure());
    }
    return cppApp().isOpen();
}

bool UiDriver::closeFinished() {
    if (rustDraws()) {
        RustUi::State st;
        if (rust_.state(st)) return st.closeFinished;
        takeOver(rust_.failure());
    }
    return cppApp().closeFinished();
}

void UiDriver::acknowledgeClosed() {
    if (rustDraws()) { if (!rust_.command(4)) takeOver(rust_.failure()); else return; }
    cppApp().acknowledgeClosed();
}

void UiDriver::focusPlayer(const std::string& key) {
    if (rustDraws()) { if (!rust_.command(5, key)) takeOver(rust_.failure()); else return; }
    cppApp().focusPlayer(key);
}

void UiDriver::openTo(const std::string& page, const std::string& playerKey, const std::string& tab, const std::string& section) {
    if (rustDraws()) { if (!rust_.command(6, page, playerKey, tab, section)) takeOver(rust_.failure()); else return; }
    cppApp().openTo(page, playerKey, tab, section);
}

void UiDriver::openSearch(const std::string& query) {
    if (rustDraws()) { if (!rust_.command(7, query)) takeOver(rust_.failure()); else return; }
    cppApp().openSearch(query);
}

void UiDriver::previewOption(const std::string& option) {
    if (rustDraws()) { if (!rust_.command(8, option)) takeOver(rust_.failure()); else return; }
    cppApp().previewOption(option);
}

void UiDriver::showActivation() {
    if (rustDraws()) { if (!rust_.command(9)) takeOver(rust_.failure()); else return; }
    cppApp().showActivation();
}

void UiDriver::notify(const std::string& title, const std::string& body) {
    if (rustDraws()) { if (!rust_.command(10, title, body)) takeOver(rust_.failure()); else return; }
    cppApp().notify(title, body);
}

// ── Input ────────────────────────────────────────────────────────────────────────────────────

void UiDriver::onMouseMove(int x, int y) {
    if (rustDraws()) { if (!rust_.input(1, x, y, 0, 0, 0.0)) takeOver(rust_.failure()); else return; }
    cppApp().onMouseMove(x, y);
}

void UiDriver::onMouseButton(int button, bool down, int x, int y) {
    if (rustDraws()) { if (!rust_.input(2, button, down ? 1 : 0, x, y, 0.0)) takeOver(rust_.failure()); else return; }
    cppApp().onMouseButton(button, down, x, y);
}

void UiDriver::onMouseWheel(float notches) {
    if (rustDraws()) { if (!rust_.input(3, 0, 0, 0, 0, notches)) takeOver(rust_.failure()); else return; }
    cppApp().onMouseWheel(notches);
}

void UiDriver::onChar(unsigned int codepoint) {
    if (rustDraws()) { if (!rust_.input(4, static_cast<int>(codepoint), 0, 0, 0, 0.0)) takeOver(rust_.failure()); else return; }
    cppApp().onChar(codepoint);
}

void UiDriver::onKey(int vk, bool down, bool ctrl, bool shift) {
    if (rustDraws()) { if (!rust_.input(5, vk, down ? 1 : 0, ctrl ? 1 : 0, shift ? 1 : 0, 0.0)) takeOver(rust_.failure()); else return; }
    cppApp().onKey(vk, down, ctrl, shift);
}

ui::Cursor UiDriver::cursor() {
    if (rustDraws()) {
        RustUi::State st;
        if (rust_.state(st)) {
            switch (st.cursor) {
                case 1: return ui::Cursor::Hand;
                case 2: return ui::Cursor::IBeam;
                case 3: return ui::Cursor::Resize;
                default: return ui::Cursor::Arrow;
            }
        }
        takeOver(rust_.failure());
    }
    return cppApp().cursor();
}

bool UiDriver::textInputActive() {
    if (rustDraws()) {
        RustUi::State st;
        if (rust_.state(st)) return st.textInputActive;
        takeOver(rust_.failure());
    }
    return cppApp().textInputActive();
}

// ── Frames ───────────────────────────────────────────────────────────────────────────────────

void UiDriver::render(int width, int height, double nowMs, bool inGameHud) {
    const auto t0 = std::chrono::steady_clock::now();
    if (rustDraws()) {
        const std::uint64_t gen = engineHost_ ? engineHost_->engineGeneration() : 0;
        if (rust_.render(engineHandle(), gen, width, height, nowMs, inGameHud)) {
            // The C++ App follows without drawing: the nametag colors read its theme, and a take-over
            // must not announce alerts that were already shown.
            cppApp().follow(nowMs);
            RustUi::State st;
            if (rust_.state(st)) rustWasOpen_ = st.open;
        } else {
            takeOver(rust_.failure());
            cppApp().render(width, height, nowMs, inGameHud);
        }
    } else {
        cppApp().render(width, height, nowMs, inGameHud);
    }
    const double us = std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - t0).count();
    ++frames_;
    ++timedFrames_;
    micros_ += us;
    peak_ = std::max(peak_, us);
}

void UiDriver::releaseGraphics() {
    if (rust_.exists()) rust_.command(11);
    cppApp().releaseGraphics();
}

void UiDriver::setPreviewMode(bool preview) {
    if (rust_.exists()) rust_.command(12, preview ? "1" : "0");
}

void UiDriver::configureRecords(const std::string& dataDir) {
    if (rust_.exists()) rust_.command(13, dataDir);
}

std::string UiDriver::trace(std::uint32_t kind, const std::string& arg) {
    if (rustDraws()) return rust_.trace(engineHandle(), kind, arg);
    return cppApp().trace(kind, arg);
}

}  // namespace vigil::shadow
