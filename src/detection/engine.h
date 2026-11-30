#pragma once
// Vigil detection framework — the engine model.
//
// The detection engine is the Rust engine (rust/crates/vigil-detection), linked into Vigil.dll and
// driven by the engine host (src/shadow/host.h). Since the C++ engine was removed (RUST_PLAN.md P5,
// P5_COMPLETION_PLAN.md §3.1) this class computes nothing: it is the state the UI (C++ until
// RUST_PLAN P7) reads — the view of the Rust engine, written after every engine call by
// src/shadow/view.cpp through EngineAccess — and the engine's declaration.
//
// Declaration: initialize() declares every parameter in the ConfigSchema — the global ones here,
// each check's in its class (checks/*.cpp) — exactly as the Rust engine declares them (proven by
// tests/fixtures/engine-schema.json and the registry dump of VigilParity). The settings registry
// registers them (config_binding.h); the host hands this object the registry's snapshot between
// frames with setConfig() and pushes it to the Rust engine.
//
// State: records, alerts, statistics, match phase and scene, the user's marks (the UI edits them
// here; the host pushes the edits to the Rust engine, which saves them), filtered entities, debug
// lines and combat events — as the Rust engine last reported them.

#include "check.h"
#include "combat.h"
#include "marks.h"
#include "match.h"
#include "roster.h"
#include "session.h"

#include <deque>
#include <memory>
#include <vector>

namespace vigil::detection {

// Host access to the internals (src/shadow/view.h): the view of the Rust engine sets this object's
// state directly.
struct EngineAccess;

struct EngineStats {
    double avgTickMicros = 0.0;
    double peakTickMicros = 0.0;
    int trackedPlayers = 0;
    int filteredEntities = 0;      // NPCs and duplicates ignored this tick
    std::uint64_t ticksProcessed = 0;
    int skippedTicks = 0;
    int combatEvents = 0;
    int stalls = 0;                // server/client stalls detected this session
    int prunedRecords = 0;
};

// How Vigil treats a listed player right now (Status, tests, the Records page).
struct PlayerState {
    bool listed = false;       // has a record (players only; NPCs never do)
    bool local = false;
    bool teammate = false;
    bool exempt = false;       // the user exempted them
    bool inThisGame = false;
    bool judged = false;       // checks would judge them in a phase that is analyzed
};

// An entity in the player list that Vigil does not treat as a player.
struct FilteredEntity {
    int entityId = -1;
    std::string name;
    EntityKind kind = EntityKind::Npc;
    std::string reason;
};

class Engine final {
public:
    Engine();
    ~Engine();
    Engine(const Engine&) = delete;
    Engine& operator=(const Engine&) = delete;

    // Creates the checks and declares every parameter in schema(); the model starts on the
    // schema's defaults. Hosts that show or persist parameters register them in the settings
    // registry afterwards (registerEngineSettings, before Settings::load()).
    void initialize();

    // Configuration (config.h): the snapshot the UI and the host read. It refuses a snapshot built
    // for a different schema and returns false.
    const ConfigSchema& schema() const { return *schema_; }
    std::shared_ptr<const ConfigSchema> schemaPtr() const { return schema_; }
    const EngineConfig& config() const { return config_; }
    bool setConfig(const EngineConfig& config);

    const std::vector<std::unique_ptr<Check>>& checks() const { return checks_; }
    Check* checkById(const std::string& id) const;
    Session& session() { return session_; }
    const Session& session() const { return session_; }

    const std::deque<Alert>& alerts() const { return alerts_; }
    std::uint64_t alertSeq() const { return alertSeq_; }
    const std::deque<DebugLine>& debugLog() const { return debugLog_; }
    const EngineStats& stats() const { return stats_; }
    GameContext context() const { return context_; }
    const std::string& contextDetail() const { return contextDetail_; }
    bool active() const { return active_; }           // checks are running
    bool recording() const { return recording_; }     // players are being recorded
    bool monitoringEnabled() const { return monitoringEnabled(config_); }
    // The same question asked of another snapshot of this schema (the UI asks the registry's
    // current values, so a toggle shows on the frame it happens).
    bool monitoringEnabled(const EngineConfig& c) const;
    Tick lastTick() const { return tick_; }
    double lastTimeMs() const { return timeMs_; }
    const std::vector<CombatEvent>& recentCombat() const { return recentCombat_; }

    // Relevance.
    const MatchTracker& match() const { return match_; }
    GamePhase phase() const { return match_.phase(); }
    int scene() const { return match_.scene(); }
    bool inThisGame(const PlayerRecord& r) const { return r.scene == match_.scene(); }
    const std::vector<FilteredEntity>& filtered() const { return filtered_; }
    bool stalled() const { return tick_ < stallUntil_; }

    // The user's marks (watch, confirmed by you, exempt).
    Marks& marks() { return marks_; }
    const Marks& marks() const { return marks_; }
    PlayerState playerState(const PlayerRecord& r) const { return playerState(r, config_); }
    PlayerState playerState(const PlayerRecord& r, const EngineConfig& c) const;

private:
    friend struct EngineAccess;

    void registerGlobalParams(ConfigSchema& schema);

    std::vector<std::unique_ptr<Check>> checks_;
    Session session_;
    MatchTracker match_;
    Marks marks_;
    std::deque<Alert> alerts_;
    std::deque<DebugLine> debugLog_;
    std::vector<CombatEvent> recentCombat_;
    std::vector<FilteredEntity> filtered_;
    EngineStats stats_;

    Tick tick_ = 0;
    double timeMs_ = 0.0;
    GameContext context_ = GameContext::Unknown;
    std::string contextDetail_;
    bool active_ = false;
    bool recording_ = false;
    std::uint64_t alertSeq_ = 0;
    Tick stallUntil_ = -1;

    // The parameters this model declared, and the snapshot it holds.
    std::shared_ptr<ConfigSchema> schema_;
    EngineConfig config_;

    ParamId monitoring_ = kNoParam;
    ParamId analyzeSelf_ = kNoParam;
    ParamId ignoreTeammates_ = kNoParam;
};

// Implemented in checks/registry.cpp: the declarations of every check, in the engine's order.
std::vector<std::unique_ptr<Check>> createAllChecks();

}  // namespace vigil::detection
