#include "host.h"

#include "../core/log.h"
#include "digest.h"
#include "view.h"
#include "view_reference.h"
#include "vigil_rs.h"

#include <algorithm>
#include <chrono>
#include <ctime>
#include <filesystem>
#include <fstream>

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

void EngineHost::initialize() {
    view_.initialize();
    // P7D: the declaration is the Rust engine's. Its warning predicates are the Rust engine's too.
    std::string document, why;
    auto schema = std::make_shared<ConfigSchema>();
    if (rustDeclaration(document, why)) {
        const WarnFactory warns = [](std::size_t index) {
            return [index](const ParamView& v) { return rustWarns(index, v.value); };
        };
        if (!schemaFromJson(document, warns, *schema, why)) {
            why = "the Rust declaration could not be read: " + why;
        } else if (schemaToJson(*schema, 2) != document) {
            why = "the Rust declaration did not read back exactly";
        } else {
            why.clear();
        }
    }
    if (why.empty()) {
        schema_ = std::move(schema);
        declaration_ = "rust";
    } else {
        // No Rust engine can start with this library either (the host reports why at start()).
        schema_ = view_.schemaPtr();
        declaration_ = why;
        log::writef("runtime", "engine host: %s; the parameters are declared by the C++ model", why.c_str());
    }
    config_ = EngineConfig(schema_);
    view_.setConfig(config_);
}

void EngineHost::setConfig(const EngineConfig& config) {
    if (config.schema() == schema_.get()) {
        config_ = config;
    } else {
        // Another schema object of the same declaration (a tool's): the same values, on the host's schema.
        EngineConfig rebased(schema_);
        if (config.schema() && config.schema()->compatible(*schema_)) {
            for (std::size_t i = 0; i < config.size(); ++i) rebased.set(static_cast<ParamId>(i), config.value(static_cast<ParamId>(i)));
        }
        config_ = std::move(rebased);
    }
    // The checked reference runs the same configuration (it is never computed with, but its dump shows it).
    view_.setConfig(config_);
}

bool EngineHost::start(const HostFiles& files, const HostOptions& options, double nowMs) {
    files_ = files;
    options_ = options;
    if (!options_.log) options_.log = coreLog;
    // The view starts empty: its marks must never be mistaken for a user's edit and pushed over the
    // file the Rust engine is about to load (P5 report, finding P5-3).
    viewMarksRevision_ = view_.marks().revision();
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
    ++revision_;   // whatever happens, the queries read afresh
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
    // 5. The runtime's queries, checked against the view (P7D).
    if (!checkQueries()) { failed(failure_, op, f, nowMs); return; }
    if (op == Op::Frame) {
        ++frames_;
        const double hostUs = std::max(0.0, micros(t0, Clock::now()) - rustUs);
        ++timedFrames_;
        hostMicros_ += hostUs;
        hostPeak_ = std::max(hostPeak_, hostUs);
    }
}

bool EngineHost::pushConfig() {
    const std::uint64_t cfg = configDigest(config_);
    if (configPushed_ && cfg == pushedConfig_) return true;
    if (!rust_.setConfig(config_)) { failure_ = rust_.failure(); return false; }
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
    ++revision_;   // no engine: the queries answer none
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
    if (queryDifferences_ == 0) {
        log::writef("runtime", "engine host: runtime queries: %llu checks, no differences%s", static_cast<unsigned long long>(queryChecks_),
                    viewQueries_ ? " (read from the view)" : "");
    } else {
        log::writef("runtime", "engine host: runtime queries: %llu checks, %u difference (%s); the comparison stopped there",
                    static_cast<unsigned long long>(queryChecks_), queryDifferences_, firstQueryDifference_.c_str());
    }
    rust_.destroy();
    closed_ = true;
    ++revision_;
}

// ── The runtime's queries (P7D) ──────────────────────────────────────────────────────────────

void EngineHost::setViewQueries(bool on) {
    if (on == viewQueries_) return;
    viewQueries_ = on;
    ++revision_;
    log::writef("runtime", "engine host: the runtime reads %s", on ? "the view (diagnostics.viewQueries)" : "the Rust engine");
}

bool EngineHost::rustQuery(std::uint32_t kind, std::uint64_t arg, std::string& out) {
    if (!rust_.query(kind, arg, out)) {
        failure_ = rust_.failure();
        return false;
    }
    return true;
}

const RuntimeState& EngineHost::queryState() {
    if (stateRev_ == revision_) return stateCache_;
    stateRev_ = revision_;
    stateCache_ = RuntimeState{};
    if (viewQueries_) {
        stateCache_ = viewState(view_);
    } else if (running()) {
        std::string bytes;
        // A failed query (a caught panic poisons the engine) answers none; the next call restarts the engine.
        if (rustQuery(VIGIL_RS_QUERY_STATE, 0, bytes) && !decodeState(bytes, stateCache_)) {
            stateCache_ = RuntimeState{};
            log::write("runtime", "engine host: a malformed state record from the Rust engine");
        }
    }
    return stateCache_;
}

std::vector<RuntimeAlert> EngineHost::queryAlerts(std::uint64_t after) {
    if (viewQueries_) return viewAlerts(view_, after);
    std::vector<RuntimeAlert> out;
    if (!running()) return out;
    std::string bytes;
    if (rustQuery(VIGIL_RS_QUERY_ALERTS, after, bytes) && !decodeAlerts(bytes, out)) {
        out.clear();
        log::write("runtime", "engine host: a malformed alerts record from the Rust engine");
    }
    return out;
}

const std::vector<RuntimePlayer>& EngineHost::queryPlayers() {
    if (playersRev_ == revision_) return playersCache_;
    playersRev_ = revision_;
    playersCache_.clear();
    if (viewQueries_) {
        playersCache_ = viewPlayers(view_);
    } else if (running()) {
        std::string bytes;
        if (rustQuery(VIGIL_RS_QUERY_PLAYERS, 0, bytes) && !decodePlayers(bytes, playersCache_)) {
            playersCache_.clear();
            log::write("runtime", "engine host: a malformed players record from the Rust engine");
        }
    }
    return playersCache_;
}

// After every successful call: the Rust engine's answers against the view's (which the digests proved equal
// to the Rust engine), every field, floats by bits. Returns false only when a query failed (the engine's
// failure); a difference is reported and stops the comparison.
bool EngineHost::checkQueries() {
    if (!comparing_) return true;
    std::string stateBytes, playersBytes, alertsBytes;
    RuntimeState rs;
    std::vector<RuntimePlayer> rp;
    std::vector<RuntimeAlert> ra;
    if (!rustQuery(VIGIL_RS_QUERY_STATE, 0, stateBytes) || !rustQuery(VIGIL_RS_QUERY_PLAYERS, 0, playersBytes)) return false;
    if (!decodeState(stateBytes, rs) || !decodePlayers(playersBytes, rp)) {
        queryDifference("a malformed record", "", "");
        return true;
    }
    // Alerts: each compared once, when it appears (a fresh engine's sequence starts over).
    if (rs.alertSeq < comparedSeq_) comparedSeq_ = 0;
    if (rs.alertSeq > comparedSeq_) {
        if (!rustQuery(VIGIL_RS_QUERY_ALERTS, comparedSeq_, alertsBytes)) return false;
        if (!decodeAlerts(alertsBytes, ra)) {
            queryDifference("a malformed alerts record", "", "");
            return true;
        }
    }
    const RuntimeState vs = viewState(view_);
    std::string what = firstDifference(rs, vs);
    if (!what.empty()) { queryDifference(what, describe(rs), describe(vs)); return true; }
    std::vector<RuntimePlayer> vp = viewPlayers(view_);
    if (tamperReference) tamperReference(vp);
    what = firstDifference(rp, vp);
    if (!what.empty()) { queryDifference(what, describe(rp), describe(vp)); return true; }
    if (rs.alertSeq > comparedSeq_) {
        const std::vector<RuntimeAlert> va = viewAlerts(view_, comparedSeq_);
        what = firstDifference(ra, va);
        if (!what.empty()) { queryDifference(what, describe(ra), describe(va)); return true; }
        comparedSeq_ = rs.alertSeq;
    }
    ++queryChecks_;
    // The answers just read are the current ones: the runtime's next reads use them.
    if (!viewQueries_) {
        stateCache_ = std::move(rs);
        stateRev_ = revision_;
        playersCache_ = std::move(rp);
        playersRev_ = revision_;
    }
    return true;
}

void EngineHost::queryDifference(const std::string& what, const std::string& rustAnswer, const std::string& viewAnswer) {
    ++queryDifferences_;
    comparing_ = false;
    firstQueryDifference_ = what;
    std::string file;
    if (!options_.reportDirectory.empty()) {
        std::error_code ec;
        std::filesystem::create_directories(options_.reportDirectory, ec);
        char stamp[32];
        const std::time_t now = std::time(nullptr);
        std::tm tmv{};
        localtime_s(&tmv, &now);
        std::strftime(stamp, sizeof stamp, "%Y%m%d-%H%M%S", &tmv);
        file = (std::filesystem::path(options_.reportDirectory) / (std::string("queries-difference-") + stamp + ".txt")).string();
        std::ofstream out(file, std::ios::binary | std::ios::trunc);
        out << "Vigil - the runtime's queries differ from the view (RUST_PLAN P7D)\n"
            << "first difference: " << what << "\nframes: " << frames_ << ", checks before: " << queryChecks_
            << "\n\n--- the Rust engine ---\n" << rustAnswer << "\n--- the view ---\n" << viewAnswer;
        if (!out) file.clear();
    }
    log::writef("runtime", "engine host: the runtime's queries differ from the view in %s%s%s; the comparison stops (the runtime keeps reading the Rust engine)",
                what.c_str(), file.empty() ? "" : "; see ", file.c_str());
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
    s.queryChecks = queryChecks_;
    s.queryDifferences = queryDifferences_;
    s.firstQueryDifference = firstQueryDifference_;
    s.viewQueries = viewQueries_;
    s.declaration = declaration_;
    return s;
}

}  // namespace vigil::shadow
