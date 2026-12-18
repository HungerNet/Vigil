#pragma once
// Vigil — the Rust interface behind the C ABI (vigil_rs.h, ABI 6; RUST_PLAN.md P7C, P7C_PLAN.md
// §2.5, §2.6; since P7C-1 the only interface).
//
// RustUi owns one VigilRsUi handle and is its host: it answers the interface's queries (the settings
// registry, the runtime's status, faces, identity through the façade, the utilities' activity log and
// live state, the log) as wire records and performs its actions (settings writes through
// Setting::set, report, folders, new session, trace recording, log, lookups, activity). The interface
// reads the Rust engine directly: render() takes the engine handle of the frame.
//
// Every call says whether it succeeded; a failure keeps its reason in one line (failure()) and, when
// it was a caught panic, the handle is poisoned (the UI driver then replaces it once with a fresh
// interface, or stops it: ui_driver.h).

#include "ui_host.h"

#include <cstdint>
#include <memory>
#include <string>

struct VigilRsEngine;

namespace vigil::shadow {

class RustUi {
public:
    RustUi();
    ~RustUi();
    RustUi(const RustUi&) = delete;
    RustUi& operator=(const RustUi&) = delete;

    // Checks the library (ABI, layout, panic policy), creates the interface with this host and
    // initializes it (the registry's settings, the records folder, the version).
    bool create(ui::Host* host, const std::string& marksPath);
    void destroy();
    bool exists() const;
    const std::string& failure() const { return failure_; }
    bool panicked() const { return panicked_; }

    bool render(VigilRsEngine* engine, std::uint64_t generation, int width, int height, double nowMs, bool inGameHud);
    bool input(std::uint32_t kind, int a, int b, int c, int d, double f);
    bool command(std::uint32_t kind, const std::string& s1 = {}, const std::string& s2 = {}, const std::string& s3 = {},
                 const std::string& s4 = {});
    struct State {
        std::uint64_t frames = 0;
        bool open = false, closeFinished = false, textInputActive = false;
        int cursor = 0;
    };
    bool state(State& out);
    std::string trace(VigilRsEngine* engine, std::uint32_t kind, const std::string& arg);
    bool selftestPanic(std::uint32_t place);

    // Tools only (VigilPreview --reference, P7C_COMPLETION_PLAN.md §4.1): the interface is told the
    // version "1.0-reference", build "reference", and the log tail with every time shown as 00:00:00,
    // so that the frozen interface references change neither with the build nor with the time of day.
    static void setReferenceMode(bool on);

private:
    struct Impl;
    bool check(int status, const char* what);
    std::unique_ptr<Impl> impl_;
    std::string failure_;
    bool panicked_ = false;
};

}  // namespace vigil::shadow
