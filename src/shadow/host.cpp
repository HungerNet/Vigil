#include "host.h"

#include "../core/log.h"
#include "digest.h"
#include "dump.h"
#include "view.h"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <iterator>

namespace vigil::shadow {

using namespace vigil::detection;

namespace {

using Clock = std::chrono::steady_clock;

double micros(Clock::time_point a, Clock::time_point b) { return std::chrono::duration<double, std::micro>(b - a).count(); }

// log::writef's message is a C string: whatever follows a NUL is not written. The Rust engine
// queues the exact vsnprintf output, so this is the same line the C++ engine would write.
void coreLog(const std::string& channel, const std::string& message) { log::write(channel.c_str(), std::string(message.c_str())); }

bool readFile(const std::string& path, std::string& out) {
    if (path.empty()) return false;
    std::ifstream in(path, std::ios::binary);
    if (!in) return false;
    out.assign(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
    return true;
}

}  // namespace

EngineHost::EngineHost() = default;
EngineHost::~EngineHost() = default;

void EngineHost::initialize() {
    cpp_.initialize();
    view_.initialize();
}

bool EngineHost::start(const HostFiles& files, const HostOptions& options, const std::function<void(Engine&)>& configure,
                       double nowMs) {
    files_ = files;
    options_ = options;
    if (!options_.log) options_.log = coreLog;
    std::string why;
    if (options_.cppEngine) {
        why = "fallback: switched on in config.json (diagnostics.cppEngine)";
    } else if (!RustEngine::built()) {
        why = "fallback: this build has no Rust engine";
    } else if (!startRust(configure)) {
        why = "fallback: the Rust engine could not start: " + failure_;
    }
    if (!why.empty()) startCpp(configure, why);
    resetSession(nowMs);
    if (mode_ == EngineMode::Rust) {
        log::writef("runtime", "engine host: the Rust engine drives (%s); the C++ engine %s", rust_.buildInfo().c_str(),
                    standby_ ? "runs beside it as the standby" : "is not running (diagnostics.engineShadow off)");
    } else {
        log::writef("runtime", "engine host: the C++ engine drives (%s)", reason_.c_str());
    }
    return mode_ == EngineMode::Rust;
}

bool EngineHost::startRust(const std::function<void(Engine&)>& configure) {
    ui_ = &view_;
    // The view starts empty: its marks must never be mistaken for a user's edit and pushed over the
    // file the Rust engine is about to load.
    viewMarksRevision_ = view_.marks().revision();
    configure(view_);
    auto fail = [&](const std::string& why) {
        failure_ = why;
        rust_.destroy();
        ui_ = &cpp_;
        standby_ = false;
        return false;
    };
    if (!rust_.create()) return fail(rust_.failure());
    if (!rust_.checkSchema(view_.schema())) return fail(rust_.failure());
    if (!pushInputs()) return fail(failure_);
    if (!rust_.setPaths(files_.historyPath, files_.marksPath, files_.journalDirectory)) return fail(rust_.failure());
    mode_ = EngineMode::Rust;
    // The first update is a full one: the marks the Rust engine loaded, its empty session.
    if (!syncView(false)) { mode_ = EngineMode::Cpp; return fail(failure_); }

    standbyStatus_ = ShadowStatus{};
    standbyStatus_.abi = rust_.abi();
    standbyStatus_.buildInfo = rust_.buildInfo();
    if (options_.companion) {
        // The standby: the same configuration, the history the Rust engine just read (nothing has
        // written the file since), the marks as the view holds them — and no path of its own.
        cpp_.setConfig(view_.config());
        std::string bytes;
        const bool present = readFile(files_.historyPath, bytes);
        historyNote_ = present ? std::to_string(bytes.size()) + " bytes" : "no file";
        if (!files_.historyPath.empty()) cpp_.session().loadHistory(files_.historyPath);
        EngineAccess::copyMarks(view_.marks(), cpp_.marks());
        ring_.assign(std::max<std::size_t>(options_.frameRing, 1), WorldFrame{});
        ringNext_ = 0;
        standby_ = true;
        standbyStatus_.state = ShadowState::Running;
    } else {
        standbyStatus_.state = ShadowState::Off;
        standbyStatus_.reason = "switched off (diagnostics.engineShadow in config.json)";
    }
    return true;
}

void EngineHost::startCpp(const std::function<void(Engine&)>& configure, const std::string& why) {
    mode_ = EngineMode::Cpp;
    reason_ = why;
    ui_ = &cpp_;
    configure(cpp_);
    cpp_.setHistoryPath(files_.historyPath);
    cpp_.setMarksPath(files_.marksPath);
    cpp_.setJournalDirectory(files_.journalDirectory);
    ShadowOptions so;
    so.reportDirectory = options_.reportDirectory;
    so.version = options_.version;
    so.driver = "C++";
    so.frameRing = options_.frameRing;
    so.sweepPeriod = options_.sweepPeriod;
    so.budgetMicros = options_.budgetMicros;
    so.budgetWindow = options_.budgetWindow;
    shadow_.configure(so);
    if (!Shadow::built()) return;
    if (!options_.companion) {
        shadow_.disable("switched off (diagnostics.engineShadow in config.json)");
        return;
    }
    // The bytes the C++ engine just read (the file is not written before the first reset).
    std::string bytes;
    const bool present = readFile(files_.historyPath, bytes);
    shadow_.start(cpp_, present ? &bytes : nullptr);
}

// ── Calls ────────────────────────────────────────────────────────────────────────────────────

void EngineHost::apply(Engine& e, Op op, const WorldFrame* f, double nowMs) {
    switch (op) {
        case Op::Frame: e.onFrame(*f); break;
        case Op::World: e.onWorldChanged(); break;
        case Op::Reset: e.resetSession(nowMs); break;
        case Op::None: break;
    }
}

void EngineHost::worldChanged() {
    if (mode_ == EngineMode::Rust) { runRust(Op::World, nullptr, 0.0); return; }
    ui_->onWorldChanged();
    if (ui_ == &cpp_) shadow_.worldChanged(cpp_);
}

void EngineHost::frame(const WorldFrame& f) {
    if (mode_ == EngineMode::Rust) { runRust(Op::Frame, &f, f.timeMs); return; }
    if (ui_ == &cpp_) shadow_.beforeFrame(cpp_);
    ui_->onFrame(f);
    if (ui_ == &cpp_) shadow_.afterFrame(cpp_, f);
}

void EngineHost::resetSession(double nowMs) {
    if (mode_ == EngineMode::Rust) { runRust(Op::Reset, nullptr, nowMs); return; }
    ui_->resetSession(nowMs);
    if (ui_ == &cpp_) shadow_.resetSession(cpp_, nowMs);
}

void EngineHost::runRust(Op op, const WorldFrame* f, double nowMs) {
    const auto t0 = Clock::now();
    // 1. What the UI changed since the last call: the configuration and the marks.
    if (!pushInputs()) { failover(failure_, op, f, nowMs, false); return; }
    // 2. The standby, on the same inputs. Its "detections" lines would be a second copy of the Rust
    //    engine's: they are kept aside, and written only if it takes over in this call.
    bool standbyRan = false;
    double standbyUs = 0.0;
    standbyLines_.clear();
    rustLogged_ = false;
    if (standby_) {
        const auto s0 = Clock::now();
        {
            log::DivertScope divert("detections", &standbyLines_);
            apply(cpp_, op, f, nowMs);
        }
        standbyUs = micros(s0, Clock::now());
        standbyRan = true;
        if (op == Op::Frame) {
            ring_[ringNext_] = *f;
            ringNext_ = (ringNext_ + 1) % ring_.size();
            ++frameIndex_;
        }
    }
    // 3. The Rust engine.
    const auto r0 = Clock::now();
    const bool ok = op == Op::Frame ? rust_.frame(*f) : op == Op::World ? rust_.worldChanged() : rust_.resetSession(nowMs);
    const double rustUs = micros(r0, Clock::now());
    if (!ok) { failover(rust_.failure(), op, f, nowMs, standbyRan); return; }
    if (afterRustCall) afterRustCall(rust_);
    // 4. Its log lines, written as the C++ engine writes its own.
    if (!writeLog()) { failover(failure_, op, f, nowMs, standbyRan); return; }
    rustLogged_ = true;
    // 5. The view, proven equal to the Rust engine.
    if (!syncView(op == Op::Frame)) { failover(failure_, op, f, nowMs, standbyRan); return; }
    const double total = micros(t0, Clock::now());
    if (op == Op::Frame) {
        const double hostUs = std::max(0.0, total - rustUs);
        ++timedFrames_;
        hostMicros_ += hostUs;
        hostPeak_ = std::max(hostPeak_, hostUs);
        if (standby_ && standbyStatus_.state == ShadowState::Running) {
            // The standby's cost: its frame and its comparison (step 6 ran inside syncView).
            ++standbyStatus_.frames;
            standbyMicros_ += standbyUs;
            standbyStatus_.avgMicros = standbyMicros_ / static_cast<double>(standbyStatus_.frames);
            standbyStatus_.peakMicros = std::max(standbyStatus_.peakMicros, standbyUs);
            if (options_.budgetWindow > 0) {
                window_.push_back(standbyUs);
                windowSum_ += standbyUs;
                if (window_.size() > options_.budgetWindow) {
                    windowSum_ -= window_.front();
                    window_.pop_front();
                }
                if (window_.size() == options_.budgetWindow &&
                    windowSum_ / static_cast<double>(options_.budgetWindow) > options_.budgetMicros) {
                    char buf[160];
                    std::snprintf(buf, sizeof(buf), "cost budget exceeded: %.2f ms per frame on average over %zu frames (budget %.2f ms)",
                                  windowSum_ / static_cast<double>(options_.budgetWindow) / 1000.0, options_.budgetWindow,
                                  options_.budgetMicros / 1000.0);
                    stopStandby(ShadowState::Stopped, buf);
                }
            }
        }
    }
}

bool EngineHost::pushInputs() {
    const std::uint64_t cfg = configDigest(view_.config());
    if (!configPushed_ || cfg != pushedConfig_) {
        if (!rust_.setConfig(view_.config())) { failure_ = rust_.failure(); return false; }
        std::uint64_t theirs = 0;
        if (!rust_.digest(kDigestConfig, 0, theirs)) { failure_ = rust_.failure(); return false; }
        if (theirs != cfg) { failure_ = "the Rust engine runs another configuration than the one it was given"; return false; }
        if (standby_) cpp_.setConfig(view_.config());
        pushedConfig_ = cfg;
        configPushed_ = true;
    }
    if (view_.marks().revision() != viewMarksRevision_) {
        // The user changed marks in the UI since the last call: the Rust engine takes them (and saves
        // them, as any change), the standby too.
        if (!rust_.setUserMarks(view_.marks())) { failure_ = rust_.failure(); return false; }
        if (standby_) EngineAccess::copyMarks(view_.marks(), cpp_.marks());
        viewMarksRevision_ = view_.marks().revision();
    }
    return true;
}

bool EngineHost::writeLog() {
    std::vector<RustEngine::LogLine> lines;
    std::uint64_t dropped = 0;
    if (!rust_.takeLog(lines, dropped)) { failure_ = rust_.failure(); return false; }
    for (const RustEngine::LogLine& l : lines) options_.log(l.channel, l.message);
    if (dropped) log::writef("runtime", "engine host: %llu log lines of the Rust engine were dropped", static_cast<unsigned long long>(dropped));
    return true;
}

// ── The view and the comparisons ─────────────────────────────────────────────────────────────

std::uint64_t EngineHost::viewMarksDigest() {
    if (viewMarksRev_ != view_.marks().revision()) {
        viewMarksDig_ = marksDigest(view_.marks());
        viewMarksRev_ = view_.marks().revision();
    }
    return viewMarksDig_;
}

std::uint64_t EngineHost::standbyMarksDigest() {
    if (standbyMarksRev_ != cpp_.marks().revision()) {
        standbyMarksDig_ = marksDigest(cpp_.marks());
        standbyMarksRev_ = cpp_.marks().revision();
    }
    return standbyMarksDig_;
}

bool EngineHost::rustDigests(bool sweep, bool everySlot, Digests& d) {
    d.sweep.clear();
    if (!rust_.digest(kDigestPulse, 0, d.pulse) || !rust_.digest(kDigestMarks, 0, d.marks) ||
        !rust_.digest(kDigestSweepSlots, 0, d.slots)) {
        failure_ = rust_.failure();
        return false;
    }
    if (!sweep && !everySlot) return true;
    std::uint64_t n = 0;
    if (everySlot) {
        n = d.slots;
    } else {
        const std::size_t period = std::max<std::size_t>(options_.sweepPeriod, 1);
        n = std::max<std::uint64_t>(1, (d.slots + period - 1) / period);
    }
    for (std::uint64_t k = 0; k < n && d.slots > 0; ++k) {
        const std::uint64_t slot = everySlot ? k : sweepCursor_++ % d.slots;
        std::uint64_t v = 0;
        if (!rust_.digest(kDigestSweep, slot, v)) { failure_ = rust_.failure(); return false; }
        d.sweep.emplace_back(slot, v);
    }
    return true;
}

// The first digest in which the view differs from the Rust engine ("" when none does).
std::string EngineHost::viewMismatch(const Digests& d) {
    if (pulseDigest(view_) != d.pulse) return "pulse";
    if (viewMarksDigest() != d.marks) return "marks";
    if (sweepSlots(view_) != d.slots) return "sweep slot count";
    for (const auto& s : d.sweep) {
        if (sweepDigest(view_, s.first) != s.second) return "sweep slot " + std::to_string(s.first);
    }
    return {};
}

bool EngineHost::syncView(bool sweep) {
    auto applyUpdate = [&](bool full, std::string& error) {
        std::string update;
        if (!rust_.view(full, update)) { error = rust_.failure(); return false; }
        if (tamperView) tamperView(update);
        ++viewUpdates_;
        viewBytes_ += update.size();
        const std::uint64_t before = view_.marks().revision();
        const bool applied = EngineAccess::applyView(view_, reinterpret_cast<const std::uint8_t*>(update.data()), update.size(), error);
        // Marks that arrived from the Rust engine are the engine's, not an edit to send back.
        if (view_.marks().revision() != before) viewMarksRevision_ = view_.marks().revision();
        return applied;
    };
    std::string error;
    Digests d;
    const bool applied = applyUpdate(false, error);
    if (applied) {
        if (!rustDigests(sweep, options_.verifyEverySlot, d)) return false;
        error = viewMismatch(d);
        if (error.empty()) {
            ++viewChecks_;
            viewSlots_ += d.sweep.size();
            if (standby_ && standbyStatus_.state == ShadowState::Running) compareStandby(d, sweep ? "after a frame" : "after a call");
            return true;
        }
        error = "the view differs from the Rust engine in the " + error;
    } else if (rust_.panicked()) {
        failure_ = error;
        return false;
    }
    // Repair: a full update, checked in every slot. A second failure is the Rust engine's failure.
    ++viewRepairs_;
    lastRepair_ = error;
    log::writef("runtime", "engine host: %s; requesting a full update", error.c_str());
    std::string again;
    if (!applyUpdate(true, again)) {
        failure_ = "the view of the Rust engine could not be updated: " + again;
        return false;
    }
    if (!rustDigests(false, true, d)) return false;
    again = viewMismatch(d);
    if (!again.empty()) {
        failure_ = "the view of the Rust engine differs from it after a full update (" + again + ")";
        return false;
    }
    ++viewChecks_;
    viewSlots_ += d.sweep.size();
    if (standby_ && standbyStatus_.state == ShadowState::Running) compareStandby(d, "after a repaired view update");
    return true;
}

void EngineHost::compareStandby(const Digests& d, const char* where) {
    if (pulseDigest(cpp_) != d.pulse) { standbyDifference(std::string("pulse ") + where); return; }
    if (standbyMarksDigest() != d.marks) { standbyDifference(std::string("marks ") + where); return; }
    if (sweepSlots(cpp_) != d.slots) { standbyDifference("sweep slot count"); return; }
    for (const auto& s : d.sweep) {
        if (sweepDigest(cpp_, s.first) != s.second) {
            standbyDifference(s.first == 0 ? std::string("sweep slot 0 (alerts, combat, debug, filtered)")
                                           : "sweep slot " + std::to_string(s.first) + " (record " + std::to_string(s.first - 1) + ")");
            return;
        }
        ++standbyStatus_.slotsCompared;
    }
}

void EngineHost::stopStandby(ShadowState state, const std::string& reason) {
    standbyStatus_.state = state;
    if (state != ShadowState::Different) standbyStatus_.reason = reason;
    standby_ = false;   // it no longer receives inputs: it is not a failover partner any more
    log::writef("runtime", "engine host: the C++ standby stopped: %s", reason.c_str());
}

void EngineHost::standbyDifference(const std::string& kind) {
    ShadowStatus& st = standbyStatus_;
    st.differences = 1;
    st.differenceFrame = frameIndex_;
    st.differenceTick = static_cast<long long>(cpp_.lastTick());
    st.differenceKind = kind;
    st.reason = "difference in the " + kind + " at frame " + std::to_string(frameIndex_) + " (tick " +
                std::to_string(st.differenceTick) + ")";
    DifferenceReport r;
    r.directory = options_.reportDirectory;
    r.version = options_.version;
    r.buildInfo = rust_.buildInfo();
    r.abi = rust_.abi();
    r.driver = "Rust";
    r.frame = frameIndex_;
    r.tick = st.differenceTick;
    r.kind = kind;
    r.historyNote = historyNote_;
    r.cppDump = engineDump(cpp_);
    r.rustDump = rust_.dump();
    r.configDocument = configToJson(view_.config(), 2);
    r.marksDocument = Shadow::marksDocument(cpp_.marks());
    const std::size_t n = std::min<std::size_t>(ring_.size(), static_cast<std::size_t>(frameIndex_));
    for (std::size_t k = 0; k < n; ++k) r.lastFrames.push_back(&ring_[(ringNext_ + ring_.size() - n + k) % ring_.size()]);
    st.reportPath = writeDifferenceReport(r);
    stopStandby(ShadowState::Different, st.reason + "; comparison stopped");
}

// ── Failover ─────────────────────────────────────────────────────────────────────────────────

void EngineHost::failover(const std::string& reason, Op op, const WorldFrame* f, double nowMs, bool standbyRan) {
    const bool partner = standby_ && standbyStatus_.state == ShadowState::Running;
    log::writef("runtime", "engine host: the Rust engine stopped (%s); the C++ engine takes over%s", reason.c_str(),
                partner ? " from its standby state" : " with a new session");
    rust_.destroy();
    mode_ = EngineMode::Cpp;
    failedOver_ = true;
    reason_ = "took over: " + reason;
    ++generation_;
    const bool pendingEdit = view_.marks().revision() != viewMarksRevision_;
    if (partner) {
        // The standby holds the session exactly as the Rust engine last did (compared every call).
        if (pendingEdit) EngineAccess::copyMarks(view_.marks(), cpp_.marks());
        cpp_.setConfig(view_.config());
        EngineAccess::setFiles(cpp_, files_.historyPath, files_.marksPath, files_.journalDirectory, view_.session().startEpochMs());
        if (pendingEdit) cpp_.marks().save();   // the edit the Rust engine never received
        ui_ = &cpp_;
        if (standbyRan) {
            // The lines of this call, unless the Rust engine's already reached the log.
            if (!rustLogged_) {
                for (const std::string& l : standbyLines_) options_.log("detections", l);
            }
        } else {
            apply(cpp_, op, f, nowMs);
        }
        standbyStatus_.state = ShadowState::Stopped;
        standbyStatus_.reason = "the C++ engine drives since the Rust engine stopped";
    } else {
        // No partner in agreement: a new C++ engine and a new session, as after /vigil reset.
        fresh_ = std::make_unique<Engine>();
        Engine& e = *fresh_;
        e.initialize();
        e.setConfig(view_.config());
        e.setHistoryPath(files_.historyPath);
        e.setMarksPath(files_.marksPath);
        // The user's marks as the UI holds them, edits included.
        EngineAccess::copyMarks(view_.marks(), e.marks());
        if (pendingEdit) e.marks().save();
        e.setJournalDirectory(files_.journalDirectory);
        e.resetSession(f ? f->timeMs : op == Op::Reset ? nowMs : view_.lastTimeMs());
        ui_ = &e;
        if (op == Op::Frame) e.onFrame(*f);
        if (standbyStatus_.state == ShadowState::Running) {
            standbyStatus_.state = ShadowState::Stopped;
            standbyStatus_.reason = "the C++ engine drives since the Rust engine stopped";
        }
    }
    standby_ = false;
}

void EngineHost::shutdown() {
    if (mode_ == EngineMode::Rust) {
        if (!pushInputs() || !rust_.flushHistory()) {
            failover(failure_.empty() ? rust_.failure() : failure_, Op::None, nullptr, 0.0, true);
            ui_->flushHistory();
            return;
        }
        writeLog();
        log::writef("runtime", "engine host: the Rust engine stopped with the game (%llu view updates, %u repairs; standby: %s)",
                    static_cast<unsigned long long>(viewUpdates_), viewRepairs_,
                    standbyStatus_.state == ShadowState::Running ? "no differences" : standbyStatus_.reason.c_str());
        rust_.destroy();
        if (standbyStatus_.state == ShadowState::Running) {
            standbyStatus_.state = ShadowState::Stopped;
            standbyStatus_.reason = "the game is closing";
        }
        standby_ = false;
        return;
    }
    ui_->flushHistory();
    shadow_.stop();
}

HostStatus EngineHost::status() const {
    HostStatus s;
    s.mode = mode_;
    s.reason = reason_;
    s.failedOver = failedOver_;
    s.rustBuild = rust_.buildInfo();
    s.abi = rust_.abi();
    s.viewUpdates = viewUpdates_;
    s.viewBytes = viewBytes_;
    s.viewChecks = viewChecks_;
    s.viewSlots = viewSlots_;
    s.viewRepairs = viewRepairs_;
    s.lastRepair = lastRepair_;
    const bool rustRun = mode_ == EngineMode::Rust || failedOver_;
    s.parity = rustRun ? standbyStatus_ : shadow_.status();
    if (s.rustBuild.empty()) s.rustBuild = s.parity.buildInfo;
    if (s.abi == 0) s.abi = s.parity.abi;
    s.avgMicros = timedFrames_ ? hostMicros_ / static_cast<double>(timedFrames_) : 0.0;
    s.peakMicros = hostPeak_;
    return s;
}

}  // namespace vigil::shadow
