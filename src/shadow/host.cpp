#include "host.h"

#include "../core/log.h"
#include "digest.h"
#include "view.h"

#include <algorithm>
#include <chrono>

namespace vigil::shadow {

using namespace vigil::detection;

namespace {

using Clock = std::chrono::steady_clock;

double micros(Clock::time_point a, Clock::time_point b) { return std::chrono::duration<double, std::micro>(b - a).count(); }

// log::writef's message is a C string: whatever follows a NUL is not written. The Rust engine
// queues the exact vsnprintf output, so this is the line the C++ engine used to write.
void coreLog(const std::string& channel, const std::string& message) { log::write(channel.c_str(), std::string(message.c_str())); }

}  // namespace

EngineHost::EngineHost() = default;
EngineHost::~EngineHost() = default;

void EngineHost::initialize() { view_.initialize(); }

bool EngineHost::start(const HostFiles& files, const HostOptions& options, const std::function<void(Engine&)>& configure,
                       double nowMs) {
    files_ = files;
    options_ = options;
    if (!options_.log) options_.log = coreLog;
    // The view starts empty: its marks must never be mistaken for a user's edit and pushed over the
    // file the Rust engine is about to load (P5 report, finding P5-3).
    viewMarksRevision_ = view_.marks().revision();
    configure(view_);
    if (!startRust()) {
        state_ = EngineState::Unavailable;
        reason_ = "the Rust engine could not start: " + failure_;
        // Records work without detection: the marks store loads the user's file and saves the edits.
        if (!files_.marksPath.empty()) view_.marks().setPath(files_.marksPath);
        viewMarksRevision_ = view_.marks().revision();
        view_.session().reset(nowMs, view_.checks().size());
        log::writef("runtime", "engine host: %s; no detection in this game start", reason_.c_str());
        return false;
    }
    state_ = EngineState::Running;
    log::writef("runtime", "engine host: the Rust engine runs (%s)", rust_.buildInfo().c_str());
    call(Op::Reset, nullptr, nowMs);
    return running();
}

// A Rust engine with this host's configuration and files, and the view equal to it.
bool EngineHost::startRust() {
    configPushed_ = false;
    auto fail = [&](const std::string& why) {
        failure_ = why;
        rust_.destroy();
        return false;
    };
    if (!rust_.create()) return fail(rust_.failure());
    if (!rust_.checkSchema(view_.schema())) return fail(rust_.failure());
    if (!pushConfig()) return fail(failure_);
    if (!rust_.setPaths(files_.historyPath, files_.marksPath, files_.journalDirectory)) return fail(rust_.failure());
    // An edit no Rust engine has saved yet (only after a failure): the new engine takes it and saves it.
    if (!pushMarks()) return fail(failure_);
    // The first update is a full one: the marks the Rust engine loaded, its empty session.
    if (!syncView(false)) return fail(failure_);
    return true;
}

// ── Calls ────────────────────────────────────────────────────────────────────────────────────

void EngineHost::worldChanged() { call(Op::World, nullptr, 0.0); }
void EngineHost::frame(const WorldFrame& f) { call(Op::Frame, &f, f.timeMs); }
void EngineHost::resetSession(double nowMs) { call(Op::Reset, nullptr, nowMs); }

void EngineHost::call(Op op, const WorldFrame* f, double nowMs) {
    if (!running()) return;
    const auto t0 = Clock::now();
    // 1. What the UI changed since the last call: the configuration and the marks.
    if (!pushConfig() || !pushMarks()) { failed(failure_, op, f, nowMs); return; }
    // 2. The Rust engine.
    const auto r0 = Clock::now();
    const bool ok = op == Op::Frame ? rust_.frame(*f) : op == Op::World ? rust_.worldChanged() : rust_.resetSession(nowMs);
    const double rustUs = micros(r0, Clock::now());
    if (!ok) { failed(rust_.failure(), op, f, nowMs); return; }
    if (afterRustCall) afterRustCall(rust_);
    // 3. Its log lines, written as the C++ engine wrote its own.
    if (!writeLog()) { failed(failure_, op, f, nowMs); return; }
    // 4. The view, proven equal to the Rust engine.
    if (!syncView(op == Op::Frame)) { failed(failure_, op, f, nowMs); return; }
    if (op == Op::Frame) {
        ++frames_;
        const double hostUs = std::max(0.0, micros(t0, Clock::now()) - rustUs);
        ++timedFrames_;
        hostMicros_ += hostUs;
        hostPeak_ = std::max(hostPeak_, hostUs);
    }
}

bool EngineHost::pushConfig() {
    const std::uint64_t cfg = configDigest(view_.config());
    if (configPushed_ && cfg == pushedConfig_) return true;
    if (!rust_.setConfig(view_.config())) { failure_ = rust_.failure(); return false; }
    std::uint64_t theirs = 0;
    if (!rust_.digest(kDigestConfig, 0, theirs)) { failure_ = rust_.failure(); return false; }
    if (theirs != cfg) { failure_ = "the Rust engine runs another configuration than the one it was given"; return false; }
    pushedConfig_ = cfg;
    configPushed_ = true;
    return true;
}

bool EngineHost::pushMarks() {
    if (view_.marks().revision() == viewMarksRevision_) return true;
    // The user changed marks in the UI since the last call: the Rust engine takes them (and saves
    // them, as any change).
    if (!rust_.setUserMarks(view_.marks())) { failure_ = rust_.failure(); return false; }
    viewMarksRevision_ = view_.marks().revision();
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

// ── The view ─────────────────────────────────────────────────────────────────────────────────

std::uint64_t EngineHost::viewMarksDigest() {
    if (viewMarksRev_ != view_.marks().revision()) {
        viewMarksDig_ = marksDigest(view_.marks());
        viewMarksRev_ = view_.marks().revision();
    }
    return viewMarksDig_;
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
    return true;
}

// ── Failures ─────────────────────────────────────────────────────────────────────────────────

void EngineHost::failed(const std::string& reason, Op op, const WorldFrame* f, double nowMs) {
    // The failed engine goes, with whatever it had not written yet (TECH_DEBT: the log lines and
    // journal lines of the call it failed in).
    rust_.destroy();
    if (static_cast<int>(restarts_) >= options_.restarts) {
        stop(reason);
        return;
    }
    ++restarts_;
    log::writef("runtime", "engine host: the Rust engine failed (%s); a fresh Rust engine takes over with a new session", reason.c_str());
    const double at = f ? f->timeMs : op == Op::Reset ? nowMs : view_.lastTimeMs();
    if (!startRust()) {
        stop("the restart failed: " + failure_ + " (after: " + reason + ")");
        return;
    }
    state_ = EngineState::Restarted;
    reason_ = "restarted after: " + reason;
    ++generation_;   // the view now holds the fresh engine's session: the UI and the alerts follow it
    // A new session, as after /vigil reset; then the frame the failed engine did not finish.
    call(Op::Reset, nullptr, at);
    if (op == Op::Frame && running()) call(Op::Frame, f, f->timeMs);
}

void EngineHost::stop(const std::string& reason) {
    rust_.destroy();
    state_ = EngineState::Stopped;
    reason_ = reason;
    // No Rust engine is left to save the user's marks: the UI-side store becomes the file's writer,
    // without reloading (it holds what the Rust engine last saved, and any edit since).
    const bool pending = view_.marks().revision() != viewMarksRevision_;
    if (!files_.marksPath.empty()) {
        EngineAccess::setMarksPath(view_.marks(), files_.marksPath);
        if (pending) view_.marks().save();
    }
    viewMarksRevision_ = view_.marks().revision();
    log::writef("runtime", "engine host: the Rust engine stopped (%s); no detection for the rest of this game start", reason.c_str());
}

void EngineHost::shutdown() {
    if (!running()) {
        closed_ = true;
        return;
    }
    if (!pushConfig() || !pushMarks() || !rust_.flushHistory()) {
        stop("it could not stop cleanly: " + (failure_.empty() ? rust_.failure() : failure_));
        closed_ = true;
        return;
    }
    writeLog();
    log::writef("runtime", "engine host: the Rust engine stopped with the game (%llu frames, %llu view updates, %u repairs, %u restarts)",
                static_cast<unsigned long long>(frames_), static_cast<unsigned long long>(viewUpdates_), viewRepairs_, restarts_);
    rust_.destroy();
    closed_ = true;
}

HostStatus EngineHost::status() const {
    HostStatus s;
    s.state = state_;
    s.reason = reason_;
    s.restarts = restarts_;
    s.rustBuild = rust_.buildInfo();
    s.abi = rust_.abi();
    s.frames = frames_;
    s.viewUpdates = viewUpdates_;
    s.viewBytes = viewBytes_;
    s.viewChecks = viewChecks_;
    s.viewSlots = viewSlots_;
    s.viewRepairs = viewRepairs_;
    s.lastRepair = lastRepair_;
    s.avgMicros = timedFrames_ ? hostMicros_ / static_cast<double>(timedFrames_) : 0.0;
    s.peakMicros = hostPeak_;
    return s;
}

}  // namespace vigil::shadow
