#include "shadow.h"

#include "../core/json.h"
#include "../core/log.h"
#include "../detection/trace.h"
#include "digest.h"
#include "dump.h"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <ctime>
#include <filesystem>
#include <fstream>

namespace vigil::shadow {

using namespace vigil::detection;

std::string Shadow::marksDocument(const Marks& marks) {
    // Marks::save, field for field (marks.cpp), over the marks in memory: a read-only store (a file
    // written by a newer Vigil) is mirrored too, although it is never saved.
    json::Value root = json::Value::object();
    root["format"] = json::Value(Marks::kFormat);
    json::Value& players = root["players"];
    players = json::Value::object();
    // Marks::all() is in display order; save() writes std::map (key) order.
    std::vector<Mark> all = marks.all();
    std::sort(all.begin(), all.end(), [](const Mark& a, const Mark& b) { return a.key < b.key; });
    for (const Mark& m : all) {
        json::Value& p = players[m.key];
        p = json::Value::object();
        p["name"] = json::Value(m.name);
        if (!m.uuid.empty()) p["uuid"] = json::Value(m.uuid);
        p["watch"] = json::Value(m.watch);
        p["confirmed"] = json::Value(m.confirmed);
        p["exempt"] = json::Value(m.exempt);
        p["added"] = json::Value(m.addedEpochMs);
        if (m.confirmed) p["confirmedAt"] = json::Value(m.confirmedAtEpochMs);
        if (m.confirmed && m.confidenceAtConfirm >= 0.f) p["confidenceAtConfirm"] = json::Value(static_cast<double>(m.confidenceAtConfirm));
        if (m.exempt) p["exemptAt"] = json::Value(m.exemptAtEpochMs);
        p["updated"] = json::Value(m.updatedEpochMs);
        if (!m.note.empty()) p["note"] = json::Value(m.note);
        if (!m.origin.empty()) p["origin"] = json::Value(m.origin);
        json::Value& reasons = p["reasons"];
        reasons = json::Value::array();
        for (const auto& r : m.reasons) reasons.push(json::Value(r));
    }
    return json::write(root, 1);
}

namespace {

std::string localStamp() {
    const std::time_t now = std::time(nullptr);
    std::tm tmv{};
    localtime_s(&tmv, &now);
    char buf[32];
    std::strftime(buf, sizeof(buf), "%Y%m%d-%H%M%S", &tmv);
    return buf;
}

std::vector<std::string> splitLines(const std::string& s) {
    std::vector<std::string> out;
    std::size_t pos = 0;
    while (pos < s.size()) {
        const std::size_t nl = s.find('\n', pos);
        if (nl == std::string::npos) { out.push_back(s.substr(pos)); break; }
        out.push_back(s.substr(pos, nl - pos));
        pos = nl + 1;
    }
    return out;
}

}  // namespace

std::string writeDifferenceReport(const DifferenceReport& d) {
    if (d.directory.empty()) return {};
    const std::vector<std::string> a = splitLines(d.cppDump), bl = splitLines(d.rustDump);
    std::size_t first = 0;
    while (first < a.size() && first < bl.size() && a[first] == bl[first]) ++first;

    std::string r;
    auto line = [&r](const std::string& s) { r += s; r += '\n'; };
    line("Vigil engine shadow - difference report (P4_PLAN.md 3.4)");
    line("Contains player names: share it only with the developer. Classify per RUST_PLAN.md 6.3.");
    line("");
    line("version " + d.version);
    line("rust " + d.buildInfo + " · abi " + std::to_string(d.abi));
    if (!d.driver.empty()) line("driving engine: " + d.driver + " (the other one ran beside it and was compared)");
    line("frame " + std::to_string(d.frame) + " since the comparison started · tick " + std::to_string(d.tick));
    line("difference in the " + d.kind);
    line("history file at start: " + d.historyNote);
    line("");
    line("== first differing line of the full states: line " + std::to_string(first + 1));
    line("C++ : " + (first < a.size() ? a[first] : std::string("<end>")));
    line("Rust: " + (first < bl.size() ? bl[first] : std::string("<end>")));
    if (first == a.size() && first == bl.size()) {
        line("(the full states are identical: the difference is in a field only the digests compare -");
        line(" the history fields prior*, combat details, or the marks - or in the digests themselves)");
    }
    line("== context (C++)");
    for (std::size_t i = first >= 5 ? first - 5 : 0; i < a.size() && i < first + 6; ++i) line("  " + a[i]);
    line("== context (Rust)");
    for (std::size_t i = first >= 5 ? first - 5 : 0; i < bl.size() && i < first + 6; ++i) line("  " + bl[i]);
    line("== configuration");
    line(d.configDocument);
    line("== marks (C++)");
    line(d.marksDocument);
    line("== last frames (vigil-trace format 1; context only - a full replay needs the session's trace)");
    {
        TraceHeader h;
        h.vigil = d.version;
        h.build = "shadow difference report";
        h.note = "last frames before the difference";
        line(traceHeaderLine(h));
        for (const WorldFrame* f : d.lastFrames) line(traceFrameLine(*f));
    }
    line("== C++ full state");
    r += d.cppDump;
    line("== Rust full state");
    r += d.rustDump;

    std::error_code ec;
    const std::filesystem::path dir(d.directory);
    std::filesystem::create_directories(dir, ec);
    std::filesystem::path file = dir / ("difference-" + localStamp() + ".txt");
    for (int n = 2; std::filesystem::exists(file, ec) && n < 100; ++n) file = dir / ("difference-" + localStamp() + "-" + std::to_string(n) + ".txt");
    std::ofstream out(file, std::ios::binary | std::ios::trunc);
    out << r;
    if (!out) return {};
    log::writef("runtime", "engine shadow: difference report %s", file.filename().string().c_str());
    return file.string();
}

struct Shadow::Impl {
    RustEngine rust;
    std::uint64_t pushedConfig = 0;
    bool configPushed = false;
    std::uint64_t pushedMarksRevision = 0;
    bool marksPushed = false;
    std::uint64_t cppMarksRevision = 0;
    std::uint64_t cppMarksDigest = 0;
    bool cppMarksCached = false;
    std::uint64_t sweepCursor = 0;
    std::uint64_t frameIndex = 0;
    // The last frames, for a difference report (a ring: `ringNext` is the oldest once full).
    std::vector<WorldFrame> ring;
    std::size_t ringNext = 0;
    // Cost budget.
    std::deque<double> window;
    double windowSum = 0.0;
    double totalMicros = 0.0;
    std::string historyNote;

    std::uint64_t marksDigestOf(const Marks& m) {
        if (!cppMarksCached || cppMarksRevision != m.revision()) {
            cppMarksDigest = marksDigest(m);
            cppMarksRevision = m.revision();
            cppMarksCached = true;
        }
        return cppMarksDigest;
    }
};

Shadow::Shadow() : impl_(std::make_unique<Impl>()) {
    if (!RustEngine::built()) {
        status_.state = ShadowState::NotBuilt;
        status_.reason = "not in this build";
    }
}
Shadow::~Shadow() = default;

bool Shadow::built() { return RustEngine::built(); }

void Shadow::halt(const std::string& reason) {
    status_.state = ShadowState::Stopped;
    status_.reason = reason;
    log::writef("runtime", "engine shadow stopped: %s", reason.c_str());
}

bool Shadow::ok(bool succeeded) {
    if (succeeded) return true;
    halt(impl_->rust.failure());
    return false;
}

void Shadow::disable(const std::string& why) {
    if (!built()) return;
    status_ = ShadowStatus{};
    status_.state = ShadowState::Off;
    status_.reason = why;
}

bool Shadow::start(const Engine& cpp, const std::string* historyBytes) {
    if (!built()) return false;
    status_ = ShadowStatus{};
    Impl& m = *impl_;
    const bool created = m.rust.create();
    status_.abi = m.rust.abi();
    status_.buildInfo = m.rust.buildInfo();
    if (!created) {
        halt(m.rust.failure());
        return false;
    }
    status_.state = ShadowState::Running;   // ok() below may stop it again
    if (!ok(m.rust.checkSchema(cpp.schema()))) return false;
    if (!ok(m.rust.loadHistory(historyBytes))) return false;
    m.historyNote = historyBytes ? std::to_string(historyBytes->size()) + " bytes" : "no file";
    m.configPushed = m.marksPushed = m.cppMarksCached = false;
    m.ring.assign(std::max<std::size_t>(options_.frameRing, 1), WorldFrame{});
    m.ringNext = 0;
    m.sweepCursor = m.frameIndex = 0;
    m.window.clear();
    m.windowSum = m.totalMicros = 0.0;
    sync(cpp);   // configuration and marks
    if (!comparing()) return false;
    log::writef("runtime", "engine shadow running (%s)", status_.buildInfo.c_str());
    return true;
}

void Shadow::beforeFrame(const Engine& cpp) { sync(cpp); }

void Shadow::sync(const Engine& cpp) {
    if (!comparing()) return;
    Impl& m = *impl_;
    const std::uint64_t cfg = configDigest(cpp.config());
    if (!m.configPushed || cfg != m.pushedConfig) {
        if (!ok(m.rust.setConfig(cpp.config()))) return;
        m.pushedConfig = cfg;
        m.configPushed = true;
        std::uint64_t theirs = 0;
        if (!ok(m.rust.digest(kDigestConfig, 0, theirs))) return;
        if (theirs != cfg) { difference(cpp, "configuration (after a change)"); return; }
    }
    if (!m.marksPushed || cpp.marks().revision() != m.pushedMarksRevision) {
        if (!ok(m.rust.setMarksDocument(marksDocument(cpp.marks())))) return;
        m.pushedMarksRevision = cpp.marks().revision();
        m.marksPushed = true;
        std::uint64_t theirs = 0;
        if (!ok(m.rust.digest(kDigestMarks, 0, theirs))) return;
        if (theirs != m.marksDigestOf(cpp.marks())) { difference(cpp, "marks (after a change)"); return; }
    }
}

void Shadow::resetSession(const Engine& cpp, double nowMs) {
    sync(cpp);
    if (!comparing()) return;
    if (!ok(impl_->rust.resetSession(nowMs))) return;
    compareState(cpp, "after a session reset", false);
}

void Shadow::worldChanged(const Engine& cpp) {
    sync(cpp);
    if (!comparing()) return;
    if (!ok(impl_->rust.worldChanged())) return;
    compareState(cpp, "after a world change", false);
}

void Shadow::afterFrame(const Engine& cpp, const WorldFrame& f) {
    if (!comparing()) return;
    Impl& m = *impl_;
    const auto t0 = std::chrono::steady_clock::now();
    m.ring[m.ringNext] = f;
    m.ringNext = (m.ringNext + 1) % m.ring.size();
    ++m.frameIndex;
    if (!ok(m.rust.frame(f))) return;

    compareState(cpp, "after a frame", true);
    if (!comparing()) return;
    ++status_.frames;

    const double us = std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - t0).count();
    m.totalMicros += us;
    status_.avgMicros = m.totalMicros / static_cast<double>(status_.frames);
    status_.peakMicros = std::max(status_.peakMicros, us);
    if (options_.budgetWindow > 0) {
        m.window.push_back(us);
        m.windowSum += us;
        if (m.window.size() > options_.budgetWindow) {
            m.windowSum -= m.window.front();
            m.window.pop_front();
        }
        if (m.window.size() == options_.budgetWindow && m.windowSum / static_cast<double>(options_.budgetWindow) > options_.budgetMicros) {
            char buf[160];
            std::snprintf(buf, sizeof(buf), "cost budget exceeded: %.2f ms per frame on average over %zu frames (budget %.2f ms)",
                          m.windowSum / static_cast<double>(options_.budgetWindow) / 1000.0, options_.budgetWindow, options_.budgetMicros / 1000.0);
            halt(buf);
        }
    }
}

void Shadow::compareState(const Engine& cpp, const char* where, bool sweep) {
    Impl& m = *impl_;
    std::uint64_t theirs = 0;
    if (!ok(m.rust.digest(kDigestPulse, 0, theirs))) return;
    if (theirs != pulseDigest(cpp)) { difference(cpp, std::string("pulse ") + where); return; }
    if (!ok(m.rust.digest(kDigestMarks, 0, theirs))) return;
    if (theirs != m.marksDigestOf(cpp.marks())) { difference(cpp, std::string("marks ") + where); return; }
    if (!sweep) return;
    const std::uint64_t slots = sweepSlots(cpp);
    if (!ok(m.rust.digest(kDigestSweepSlots, 0, theirs))) return;
    if (theirs != slots) { difference(cpp, "sweep slot count"); return; }
    const std::size_t period = std::max<std::size_t>(options_.sweepPeriod, 1);
    const std::uint64_t perFrame = std::max<std::uint64_t>(1, (slots + period - 1) / period);
    for (std::uint64_t k = 0; k < perFrame; ++k) {
        const std::uint64_t slot = m.sweepCursor % slots;
        ++m.sweepCursor;
        if (!ok(m.rust.digest(kDigestSweep, slot, theirs))) return;
        if (theirs != sweepDigest(cpp, slot)) {
            difference(cpp, slot == 0 ? std::string("sweep slot 0 (alerts, combat, debug, filtered)")
                                      : "sweep slot " + std::to_string(slot) + " (record " + std::to_string(slot - 1) + ")");
            return;
        }
        ++status_.slotsCompared;
    }
}

void Shadow::difference(const Engine& cpp, const std::string& kind) {
    Impl& m = *impl_;
    status_.state = ShadowState::Different;
    status_.differences = 1;
    status_.differenceFrame = m.frameIndex;
    status_.differenceTick = static_cast<long long>(cpp.lastTick());
    status_.differenceKind = kind;
    status_.reason = "difference in the " + kind + " at frame " + std::to_string(m.frameIndex) + " (tick " +
                     std::to_string(status_.differenceTick) + ")";
    log::writef("runtime", "engine shadow: %s; comparison stopped", status_.reason.c_str());
    if (options_.reportDirectory.empty()) return;

    // The report: everything needed to classify the difference (RUST_PLAN §6.3).
    DifferenceReport d;
    d.directory = options_.reportDirectory;
    d.version = options_.version;
    d.buildInfo = status_.buildInfo;
    d.abi = status_.abi;
    d.frame = m.frameIndex;
    d.tick = status_.differenceTick;
    d.kind = kind;
    d.historyNote = m.historyNote;
    d.driver = options_.driver;
    d.cppDump = engineDump(cpp);
    d.rustDump = m.rust.dump();
    d.configDocument = configToJson(cpp.config(), 2);
    d.marksDocument = marksDocument(cpp.marks());
    const std::size_t n = std::min<std::size_t>(m.ring.size(), static_cast<std::size_t>(m.frameIndex));
    for (std::size_t k = 0; k < n; ++k) d.lastFrames.push_back(&m.ring[(m.ringNext + m.ring.size() - n + k) % m.ring.size()]);
    status_.reportPath = writeDifferenceReport(d);
}

void Shadow::stop() {
    if (status_.state == ShadowState::Running) {
        log::writef("runtime", "engine shadow stopped with the game: %llu frames compared, no differences",
                    static_cast<unsigned long long>(status_.frames));
    }
    impl_->rust.destroy();
    if (status_.state == ShadowState::Running) {
        status_.state = ShadowState::Stopped;
        status_.reason = "the game is closing";
    }
}

}  // namespace vigil::shadow
