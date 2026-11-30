#pragma once
// Vigil test engine — the detection engine as Vigil.dll runs it: the Rust engine behind the engine
// host (src/shadow/host.h), the C++ side reading its view. Since the C++ engine was removed
// (RUST_PLAN.md P5, P5_COMPLETION_PLAN.md §3.4) this is how every C++ suite and tool runs an engine:
//
//   EngineRun          one engine, its session started at `startMs`; `engine` is the view
//   World              a FrameWorld (sim.h) whose frames drive an EngineRun — what the engine-level
//                      suites use; their tests, expectations and frames are those of the C++ era
//   replayThroughHost  a frame sequence through a fresh EngineRun (outcome: summarize, replay.h)
//
// The view is checked against the Rust engine in every sweep slot after every call. A test whose
// engine host ever repairs the view, restarts or stops the engine fails, with the reason, without
// counting an expectation (the test parity matrix compares expectation counts with the Rust twins).

#include "../src/detection/replay.h"
#include "../src/shadow/host.h"
#include "sim.h"
#include "test_framework.h"

#include <cstdio>
#include <memory>
#include <string>
#include <vector>

namespace vigil::test {

struct EngineRun {
    shadow::EngineHost host;
    detection::Engine& engine;   // the view

    // `marksPath`: the user's marks file (empty: none); `config`: the configuration it starts on
    // (null: the defaults); `everySlot`: the view checked in every sweep slot after every call.
    explicit EngineRun(double startMs, const std::string& marksPath = {}, const detection::EngineConfig* config = nullptr,
                       bool everySlot = true)
        : engine(host.engine()) {
        host.initialize();
        shadow::HostFiles files;
        files.marksPath = marksPath;
        shadow::HostOptions o;
        o.verifyEverySlot = everySlot;
        o.restarts = 0;   // a failure must be seen, not repaired by a fresh engine
        o.log = [](const std::string&, const std::string&) {};
        host.start(files, o, [config](detection::Engine& e) { if (config) e.setConfig(*config); }, startMs);
        check();
    }
    EngineRun(const EngineRun&) = delete;
    EngineRun& operator=(const EngineRun&) = delete;
    ~EngineRun() { host.shutdown(); }

    void frame(const WorldFrame& f) {
        host.frame(f);
        check();
    }
    void worldChanged() {
        host.worldChanged();
        check();
    }
    void resetSession(double nowMs) {
        host.resetSession(nowMs);
        check();
    }

    // Reports, once, a host that is not running the Rust engine exactly (a test failure that adds
    // no expectation).
    void check() {
        if (reported_) return;
        const shadow::HostStatus st = host.status();
        std::string why;
        if (st.state != shadow::EngineState::Running) why = "the engine host is not running the Rust engine: " + st.reason;
        else if (st.viewRepairs) why = "the engine host had to repair the view: " + st.lastRepair;
        if (why.empty()) return;
        reported_ = true;
        ++failures();
        std::printf("    FAIL %s\n", why.c_str());
    }

private:
    bool reported_ = false;
};

// A FrameWorld whose frames drive the engine. The session starts at tick 1000 (50 000 ms), the
// frame before the first one.
struct World : FrameWorld {
    EngineRun run;
    detection::Engine& engine;

    explicit World(const std::string& marksPath = {}) : run(tick * 50.0, marksPath), engine(run.engine) {}

    const PlayerRecord* rec(const Sim& s) const { return engine.session().find(s.f.uuid); }
    int detections(const Sim& s, const char* checkId) const {
        const PlayerRecord* r = rec(s);
        const Check* c = engine.checkById(checkId);
        if (!r || !c) return 0;
        return r->checks[static_cast<std::size_t>(c->index())].detections;
    }
    int evidence(const Sim& s, const char* checkId) const {
        const PlayerRecord* r = rec(s);
        const Check* c = engine.checkById(checkId);
        if (!r || !c) return 0;
        return r->checks[static_cast<std::size_t>(c->index())].evidence;
    }
    int indicatorCount(const Sim& s, const char* checkId, const char* indicator) const {
        const PlayerRecord* r = rec(s);
        const Check* c = engine.checkById(checkId);
        if (!r || !c) return 0;
        const auto& cr = r->checks[static_cast<std::size_t>(c->index())];
        for (std::size_t i = 0; i < c->indicators().size(); ++i) {
            if (c->indicators()[i].id == indicator) return i < cr.indicatorCounts.size() ? cr.indicatorCounts[i] : 0;
        }
        return 0;
    }
    int totalDetections(const Sim& s) const {
        const PlayerRecord* r = rec(s);
        return r ? static_cast<int>(r->detections.size()) : 0;
    }

protected:
    void deliver(const WorldFrame& w) override { run.frame(w); }
};

// `frames` through a fresh engine (its session starts at the first frame), as a trace replays.
inline std::unique_ptr<EngineRun> replayThroughHost(const std::vector<WorldFrame>& frames, const detection::EngineConfig* config = nullptr,
                                                    bool everySlot = true) {
    auto run = std::make_unique<EngineRun>(frames.empty() ? 0.0 : frames.front().timeMs, std::string(), config, everySlot);
    for (const WorldFrame& f : frames) run->frame(f);
    return run;
}

// The outcome of `frames` (replay.h), through a fresh engine.
inline detection::ReplayOutcome replayOutcome(const std::vector<WorldFrame>& frames, const detection::EngineConfig* config = nullptr) {
    const auto run = replayThroughHost(frames, config);
    return detection::summarize(run->engine, static_cast<int>(frames.size()));
}

}  // namespace vigil::test
