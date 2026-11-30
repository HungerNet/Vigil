#include "engine.h"

namespace vigil::detection {

Engine::Engine() = default;
Engine::~Engine() = default;

// The global parameters, declared exactly as the Rust engine declares them (engine.rs). Only the
// three this model reads keep their ids; the others are declared for the settings registry.
void Engine::registerGlobalParams(ConfigSchema& S) {
    monitoring_ = S.addBool("general.monitoring", "Monitoring", true,
                            "Master switch. When off, Vigil observes nothing and all checks are idle.", "Monitoring");
    S.addBool("general.runIn.game", "In games", true, "Analyze players during matches (Bed Wars, Duels, SkyWars and similar).",
              "Where checks run");
    S.addBool("general.runIn.replay", "Replays & Atlas", true,
              "Analyze players while watching Hypixel replays or reviewing Atlas reports.", "Where checks run");
    S.addBool("general.runIn.pregame", "Pre-game queues", false,
              "Analyze players while waiting for a match to start. They are always listed under "
              "This game; this decides whether checks judge them before the match.",
              "Where checks run");
    const ParamId runLobby = S.addBool("general.runIn.lobby", "Main lobbies", false,
                                       "Analyze players in main lobbies. Lobbies contain parkour, launch pads and other "
                                       "mechanics that resemble cheats.", "Where checks run");
    S.spec(runLobby).warning = "Lobby mechanics (launch pads, parkour, double jump) produce movement that resembles cheats.";
    S.spec(runLobby).warnWhen = [](const ParamView& s) { return s.b(); };
    analyzeSelf_ = S.addBool("general.analyzeSelf", "Analyze yourself", false,
                             "Runs every check on your own player. Use it to calibrate thresholds: anything Vigil "
                             "reports about you while playing legitimately is a false positive.", "Calibration");

    ignoreTeammates_ = S.addBool("exempt.teammates", "Ignore teammates", true,
                                 "Skip players on your team (resolved from scoreboard team colors).", "Exemptions");
    const ParamId kbTicks = S.addInt("exempt.knockbackTicks", "Knockback grace", 30, {0, 100, 1, 0, "ticks"},
                                     "After a player takes damage, movement checks ignore them for this long. Fireballs and TNT "
                                     "can launch players far beyond normal speed.", "Exemptions");
    S.spec(kbTicks).warning = "A short grace lets fireball/TNT knockback count as speed.";
    S.spec(kbTicks).warnWhen = [](const ParamView& s) { return s.i() < 15; };
    S.addInt("exempt.teleportTicks", "Teleport grace", 20, {0, 100, 1, 0, "ticks"},
             "Movement checks ignore a player for this long after a teleport (respawn, pearl, server correction).",
             "Exemptions", true);
    S.addInt("exempt.iceTicks", "Ice grace", 40, {0, 200, 1, 0, "ticks"},
             "Speed-related checks ignore a player for this long after touching ice or packed ice.", "Exemptions", true);
    S.addInt("exempt.freshTicks", "Warm-up", 20, {0, 100, 1, 0, "ticks"},
             "Players are observed for this long before any check judges them.", "Exemptions", true);

    S.addInt("combat.swingWindow", "Swing → hurt window", 2, {0, 6, 1, 0, "ticks"},
             "How many ticks may separate an attacker's swing from the victim's hurt animation for "
             "the hit to be attributed.", "Hit attribution", true);
    S.addInt("combat.settleTicks", "Settle delay", 3, {0, 10, 1, 0, "ticks"},
             "Hits are evaluated after this delay so late position and rotation packets are included.",
             "Hit attribution", true);
    const ParamId compTicks = S.addInt("combat.compensationTicks", "Latency compensation", 5, {0, 12, 1, 0, "ticks"},
                                       "How far back the victim's positions are considered when measuring reach and aim. "
                                       "Covers the attacker's ping and entity interpolation.", "Hit attribution", true);
    S.spec(compTicks).warning = "Low compensation measures against positions the attacker may never have seen; laggy players will look like they reach.";
    S.spec(compTicks).warnWhen = [](const ParamView& s) { return s.i() < 3; };
    S.addFloat("combat.range", "Candidate range", 6.0, {3.5, 10.0, 0.5, 1, "blocks"},
               "Swinging players farther than this from the victim are not considered as the attacker.",
               "Hit attribution", true);

    S.addBool("data.journal", "Session journal", true,
              "Write every detection and its evidence to sessions/ as JSON lines.", "Data");
    S.addBool("data.history", "Player history", true,
              "Remember players with evidence across sessions (name, sessions, detections, peak "
              "suspicion) in history/players.json.", "Data");
}

void Engine::initialize() {
    schema_ = std::make_shared<ConfigSchema>();
    registerGlobalParams(*schema_);
    checks_ = createAllChecks();
    for (std::size_t i = 0; i < checks_.size(); ++i) {
        checks_[i]->setIndex(static_cast<int>(i));
        checks_[i]->registerAll(*schema_);
    }
    config_ = EngineConfig(schema_);
    session_.reset(0.0, checks_.size());
}

bool Engine::setConfig(const EngineConfig& config) {
    if (!schema_ || !config.schema() || config.size() != schema_->size()) return false;
    if (config.schema() == schema_.get()) {
        config_ = config;
        return true;
    }
    // A snapshot of another engine of this build (same keys in the same order): adopt its values.
    if (!config.schema()->compatible(*schema_)) return false;
    EngineConfig own(schema_);
    for (std::size_t i = 0; i < schema_->size(); ++i) own.set(static_cast<ParamId>(i), config.value(static_cast<ParamId>(i)));
    config_ = std::move(own);
    return true;
}

Check* Engine::checkById(const std::string& id) const {
    for (const auto& c : checks_) if (c->id() == id) return c.get();
    return nullptr;
}

bool Engine::monitoringEnabled(const EngineConfig& c) const { return monitoring_ != kNoParam && !c.empty() && c.b(monitoring_); }

PlayerState Engine::playerState(const PlayerRecord& r, const EngineConfig& c) const {
    PlayerState s;
    s.listed = true;
    s.local = r.local;
    s.teammate = r.teammate;
    s.exempt = marks_.exempt(r.key);
    s.inThisGame = inThisGame(r);
    s.judged = !s.exempt && (!r.local || c.b(analyzeSelf_)) && (!r.teammate || !c.b(ignoreTeammates_) || context_ == GameContext::Replay);
    return s;
}

}  // namespace vigil::detection
