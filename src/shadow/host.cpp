#include "host.h"

#include "../core/log.h"
#include "clock_taps.h"
#include "vigil_rs.h"

#include <algorithm>
#include <chrono>
#include <cstring>

namespace vigil::shadow {

using namespace vigil::detection;

namespace {

using Clock = std::chrono::steady_clock;

double micros(Clock::time_point a, Clock::time_point b) { return std::chrono::duration<double, std::micro>(b - a).count(); }

// log::writef's message is a C string: whatever follows a NUL is not written. The Rust engine
// queues the exact vsnprintf output, so this is the line the C++ engine used to write.
void coreLog(const std::string& channel, const std::string& message) { log::write(channel.c_str(), std::string(message.c_str())); }

}  // namespace

// The digests' step (vigil-detection digest.rs): h <- mix((h ^ x) * P), mix(h) = h ^ (h >> 32); the value
// count, then the bits of every value as a double.
std::uint64_t configDigest(const EngineConfig& c) {
    std::uint64_t h = 1469598103934665603ull;
    auto word = [&h](std::uint64_t v) {
        const std::uint64_t x = (h ^ v) * 1099511628211ull;
        h = x ^ (x >> 32);
    };
    const std::size_t count = c.schema() ? c.schema()->size() : 0;
    word(static_cast<std::uint64_t>(static_cast<std::int64_t>(count)));
    for (std::size_t k = 0; k < count; ++k) {
        const double v = c.value(static_cast<ParamId>(k));
        std::uint64_t bits;
        std::memcpy(&bits, &v, sizeof bits);
        word(bits);
    }
    return h;
}

EngineHost::EngineHost() : schema_(std::make_shared<ConfigSchema>()), config_(schema_) {}
EngineHost::~EngineHost() = default;

void EngineHost::initialize() {
    // The declaration is the Rust engine's, and so are its warning predicates.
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
        // No Rust engine starts (start() reports why); the registry declares no engine parameter, and
        // the saved values stay in settings.json as unknown keys until a library that declares them runs.
        schema_ = std::make_shared<ConfigSchema>();
        declaration_ = why;
        log::writef("runtime", "engine host: %s; no engine parameters are declared", why.c_str());
    }
    config_ = EngineConfig(schema_);
}

void EngineHost::setConfig(const EngineConfig& config) {
    if (config.schema() == schema_.get()) {
        config_ = config;
        return;
    }
    // Another schema object of the same declaration (a tool's): the same values, on the host's schema.
    EngineConfig rebased(schema_);
    if (config.schema() && config.schema()->compatible(*schema_)) {
        for (std::size_t i = 0; i < config.size(); ++i) rebased.set(static_cast<ParamId>(i), config.value(static_cast<ParamId>(i)));
    }
    config_ = std::move(rebased);
}

bool EngineHost::start(const HostFiles& files, const HostOptions& options, double nowMs) {
    files_ = files;
    options_ = options;
    if (!options_.log) options_.log = coreLog;
    if (!startRust()) {
        state_ = EngineState::Unavailable;
        reason_ = "the Rust engine could not start: " + failure_;
        // Records work without detection: the interface's standby store loads the user's file and saves
        // the edits (vigil-app App::standby).
        log::writef("runtime", "engine host: %s; no detection in this game start", reason_.c_str());
        return false;
    }
    state_ = EngineState::Running;
    log::writef("runtime", "engine host: the Rust engine runs (%s)", rust_.buildInfo().c_str());
    call(Op::Reset, nullptr, nowMs);
    return running();
}

// A Rust engine with this host's declaration, configuration and files.
bool EngineHost::startRust() {
    configPushed_ = false;
    auto fail = [&](const std::string& why) {
        failure_ = why;
        rust_.destroy();
        return false;
    };
    if (declaration_ != "rust") return fail(declaration_.empty() ? "the host was not initialized" : declaration_);
    if (!rust_.create()) return fail(rust_.failure());
    if (!rust_.checkSchema(*schema_)) return fail(rust_.failure());
    if (!pushConfig()) return fail(failure_);
    if (!rust_.setPaths(files_.historyPath, files_.marksPath, files_.journalDirectory)) return fail(rust_.failure());
    // What it logged loading the files is written after the session reset that follows (as always).
    return true;
}

// ── Calls ────────────────────────────────────────────────────────────────────────────────────

void EngineHost::worldChanged() { call(Op::World, nullptr, 0.0); }
void EngineHost::frame(const WorldFrame& f) { call(Op::Frame, &f, f.timeMs); }
void EngineHost::resetSession(double nowMs) { call(Op::Reset, nullptr, nowMs); }

void EngineHost::call(Op op, const WorldFrame* f, double nowMs) {
    if (!running()) return;
    ++revision_;   // whatever happens, the queries read afresh
    const auto t0 = taps::steadyNow();
    // 1. What the settings changed since the last call.
    if (!pushConfig()) { failed(failure_, op, f, nowMs); return; }
    // 2. The Rust engine.
    const auto r0 = taps::steadyNow();
    const bool ok = op == Op::Frame ? rust_.frame(*f) : op == Op::World ? rust_.worldChanged() : rust_.resetSession(nowMs);
    const double rustUs = micros(r0, taps::steadyNow());
    if (!ok) { failed(rust_.failure(), op, f, nowMs); return; }
    if (afterRustCall) afterRustCall(rust_);
    // 3. Its log lines, written as the C++ engine wrote its own.
    if (!writeLog()) { failed(failure_, op, f, nowMs); return; }
    // 4. It still runs the configuration it was given (nothing changed it behind the host's back).
    if (!verifyConfig()) { failed(failure_, op, f, nowMs); return; }
    if (op == Op::Frame) {
        ++frames_;
        lastFrameMs_ = f->timeMs;
        const double hostUs = std::max(0.0, micros(t0, taps::steadyNow()) - rustUs);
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
    if (!rust_.digest(VIGIL_RS_DIGEST_CONFIG, 0, theirs)) { failure_ = rust_.failure(); return false; }
    if (theirs != cfg) { failure_ = "the Rust engine runs another configuration than the one it was given"; return false; }
    pushedConfig_ = cfg;
    configPushed_ = true;
    return true;
}

bool EngineHost::verifyConfig() {
    std::uint64_t theirs = 0;
    if (!rust_.digest(VIGIL_RS_DIGEST_CONFIG, 0, theirs)) { failure_ = rust_.failure(); return false; }
    if (theirs != pushedConfig_) { failure_ = "the Rust engine runs another configuration than the one it was given"; return false; }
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

// ── Failures ─────────────────────────────────────────────────────────────────────────────────

void EngineHost::failed(const std::string& reason, Op op, const WorldFrame* f, double nowMs) {
    // The failed engine goes, with whatever it had not written yet (TECH_DEBT: the log lines and
    // journal lines of the call it failed in).
    rust_.destroy();
    ++revision_;
    if (static_cast<int>(restarts_) >= options_.restarts) {
        stop(reason);
        return;
    }
    ++restarts_;
    log::writef("runtime", "engine host: the Rust engine failed (%s); a fresh Rust engine takes over with a new session", reason.c_str());
    const double at = f ? f->timeMs : op == Op::Reset ? nowMs : lastFrameMs_;
    if (!startRust()) {
        stop("the restart failed: " + failure_ + " (after: " + reason + ")");
        return;
    }
    state_ = EngineState::Restarted;
    reason_ = "restarted after: " + reason;
    ++generation_;   // the fresh engine's session: the interface and the alerts follow it
    // A new session, as after /vigil reset; then the frame the failed engine did not finish.
    call(Op::Reset, nullptr, at);
    if (op == Op::Frame && running()) call(Op::Frame, f, f->timeMs);
}

void EngineHost::stop(const std::string& reason) {
    rust_.destroy();
    ++revision_;   // no engine: the queries answer none
    state_ = EngineState::Stopped;
    reason_ = reason;
    // No Rust engine is left to save the user's marks: the interface's standby store loads the file the
    // Rust engine last saved and saves every later edit (every earlier edit went to the engine directly).
    log::writef("runtime", "engine host: the Rust engine stopped (%s); no detection for the rest of this game start", reason.c_str());
}

void EngineHost::shutdown() {
    if (!running()) {
        closed_ = true;
        return;
    }
    if (!pushConfig() || !rust_.flushHistory()) {
        stop("it could not stop cleanly: " + (failure_.empty() ? rust_.failure() : failure_));
        closed_ = true;
        return;
    }
    writeLog();
    log::writef("runtime", "engine host: the Rust engine stopped with the game (%llu frames, %llu runtime queries, %u restarts)",
                static_cast<unsigned long long>(frames_), static_cast<unsigned long long>(queries_), restarts_);
    rust_.destroy();
    closed_ = true;
    ++revision_;
}

// ── The runtime's queries ────────────────────────────────────────────────────────────────────

bool EngineHost::rustQuery(std::uint32_t kind, std::uint64_t arg, std::string& out) {
    if (!rust_.query(kind, arg, out)) {
        failure_ = rust_.failure();
        return false;
    }
    ++queries_;
    return true;
}

const RuntimeState& EngineHost::queryState() {
    if (stateRev_ == revision_) return stateCache_;
    stateRev_ = revision_;
    stateCache_ = RuntimeState{};
    if (running()) {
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
    if (running()) {
        std::string bytes;
        if (rustQuery(VIGIL_RS_QUERY_PLAYERS, 0, bytes) && !decodePlayers(bytes, playersCache_)) {
            playersCache_.clear();
            log::write("runtime", "engine host: a malformed players record from the Rust engine");
        }
    }
    return playersCache_;
}

HostStatus EngineHost::status() const {
    HostStatus s;
    s.state = state_;
    s.reason = reason_;
    s.restarts = restarts_;
    s.rustBuild = rust_.buildInfo();
    s.abi = rust_.abi();
    s.frames = frames_;
    s.queries = queries_;
    s.avgMicros = timedFrames_ ? hostMicros_ / static_cast<double>(timedFrames_) : 0.0;
    s.peakMicros = hostPeak_;
    s.declaration = declaration_;
    return s;
}

}  // namespace vigil::shadow
