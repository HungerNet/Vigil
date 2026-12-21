#include "runtime.h"

#include "../core/clock.h"
#include "../core/diagnostics.h"
#include "../core/log.h"
#include "../core/paths.h"
#include "../core/settings.h"
#include "../identity/identity.h"
#include "../net/http.h"
#include "../platform/hooks.h"
#include "../platform/runtime_guard.h"
#include "../shadow/clock_taps.h"
#include "../shadow/jni_shadow.h"
#include "../shadow/rust_engine.h"
#include "../shadow/ui_settings.h"
#include "../shadow/vigil_tape.h"
#include "alerts.h"
#include "../core/key_names.h"
#include "chat_language.h"
#include "core/version.h"
#include "jvm.h"
#include "mc.h"
#include "minecraft_util.h"
#include "win_taps.h"
#include "world_render.h"

#include <shellapi.h>
#include <windowsx.h>

#include <algorithm>
#include <atomic>
#include <cmath>
#include <ctime>
#include <filesystem>
#include <fstream>
#include <iterator>

namespace vigil::game {

namespace {

// The live JNI shadow's S4 (P9_PLAN.md §4.3): the sampler's readout, the frame (when sampled) as at the ABI.
void shadowSample(JNIEnv* env, jobject mc, double now, std::uint64_t ns, const Sampler& sampler, bool sampled, bool worldChanged,
                  const detection::WorldFrame& frame, const std::vector<std::string>& observed) {
    jshadow::Readout r;
    r.b(sampled).b(worldChanged);
    const std::vector<int>& spawns = sampler.spawns();
    r.i32(static_cast<std::int32_t>(spawns.size()));
    for (int s : spawns) r.i32(s);
    r.i32(static_cast<std::int32_t>(observed.size() / 4));
    for (const std::string& o : observed) r.str(o);
    std::vector<std::pair<std::string, unsigned int>> faces(sampler.faces().begin(), sampler.faces().end());
    std::sort(faces.begin(), faces.end());
    r.i32(static_cast<std::int32_t>(faces.size()));
    for (const auto& f : faces) r.str(f.first).u64(f.second);
    const SignalStatus& s = sampler.signals();
    const bool bits[] = {s.serverPositions, s.headRotation, s.moveAttribute, s.potions, s.potionParticles, s.blocks, s.heldItem,
                         s.swing, s.hurt, s.profiles, s.skins, s.tabList, s.latency, s.burning};
    std::uint64_t packed = 0;
    for (std::size_t i = 0; i < std::size(bits); ++i) packed |= static_cast<std::uint64_t>(bits[i]) << i;
    r.u64(packed);
    const BindingReport& b = sampler.bindings();
    r.i32(b.total).i32(b.missing).i32(b.obfuscated).i32(static_cast<std::int32_t>(b.notes.size()));
    for (const std::string& n : b.notes) r.str(n);
    if (!sampled) {
        jshadow::step(env, mc, jshadow::kSample, now, ns, r);
        return;
    }
    struct Call { JNIEnv* env; jobject mc; double now; std::uint64_t ns; const jshadow::Readout* r; } call{env, mc, now, ns, &r};
    shadow::withAbiFrame(frame, [](const void* abi, void* c) {
        const Call& k = *static_cast<const Call*>(c);
        jshadow::step(k.env, k.mc, jshadow::kSample, k.now, k.ns, *k.r, abi);
    }, &call);
}

// What the identity tools know of a player (the briefing's "nicked" entries).
bool identityNicks(const std::string& key, NickInfo& out) {
    identity::Profile ip;
    if (!identity::Service::instance().find(key, ip)) return false;
    out.nicked = ip.nicked;
    out.realName = ip.realName;
    out.candidates = ip.candidates;
    return true;
}

}  // namespace

double nowMs() {
    static const LONGLONG freq = taps::perfFrequency();
    const LONGLONG t = taps::perfCounter();
    return static_cast<double>(t) * 1000.0 / static_cast<double>(freq);
}

Runtime& Runtime::instance() {
    static Runtime r;
    return r;
}

void Runtime::registerSettings() {
    auto& S = Settings::instance();
    auto grp = [](Setting& s, const char* g, bool adv = false) -> Setting& { s.group = g; s.advanced = adv; return s; };

    alertChat_ = &grp(S.addBool("alerts.chat", "Chat alerts", true,
                                "Print a line in chat when a detection fires. Hover it to read the evidence."), "Alerts");
    alertClick_ = &grp(S.addBool("alerts.clickReport", "Click to report", true,
                                 "Clicking a chat alert runs /wdr for that player. When off, clicking opens the player in Vigil."),
                       "Alerts");
    alertSound_ = &grp(S.addBool("alerts.sound", "Alert sound", true, "Play a soft chime when a detection fires."), "Alerts");
    alertToast_ = &grp(S.addBool("alerts.toast", "On-screen notifications", true,
                                 "Show a notification card when a detection fires. Pressing the menu key while it is "
                                 "visible opens that player."), "Alerts");
    highlight_ = &grp(S.addBool("highlight.enabled", "Suspect Highlight", true,
                                "Outline players whose suspicion is above the threshold, in the same colors as their halo. "
                                "Drawn by Vigil; nametags, teams and the player list are never changed."),
                      "Suspect Highlight");
    highlightAt_ = &grp(S.addFloat("highlight.threshold", "Highlight threshold", 50.0, {10.0, 100.0, 1.0, 0, "%"},
                                   "Overall suspicion at which a player is outlined."), "Suspect Highlight");
    highlightConfirmed_ = &grp(S.addBool("highlight.confirmed", "Highlight confirmed players", true,
                                         "Outline players you confirmed, in your verdict color, whatever Vigil's confidence."),
                               "Suspect Highlight");
    highlightMarkers_ = &grp(S.addBool("highlight.markers", "Over-head markers", true,
                                       "A small marker above highlighted players: the confidence ring and a shape for the "
                                       "tier (\xE2\x97\x87 elevated, \xE2\x97\x86 high, \xE2\x96\xB2 critical) or your verdict."),
                             "Suspect Highlight");
    grp(S.addInt("highlight.thickness", "Outline width", 2, {1, 6, 1, 0, "px"}, "Line width of the outline."),
        "Suspect Highlight", true);
    highlightFill_ = &grp(S.addBool("highlight.fill", "Tinted volume", true, "Fill the outlined box with a faint tint."),
                          "Suspect Highlight", true);
    anyServer_ = &grp(S.addBool("general.anyServer", "Run outside Hypixel", false,
                                "Allow Vigil to observe on servers other than hypixel.net. Game-context detection is "
                                "tuned for Hypixel's scoreboards."),
                      "Where checks run", true);
    anyServer_->warning = "Other servers use different scoreboards and mechanics; contexts may be misread.";
    anyServer_->warnWhen = [](const Setting& s) { return s.b(); };
    // RUST_PLAN P5 completion: "diagnostics.engineShadow" and "diagnostics.cppEngine" (the hidden
    // switches of the two-engine releases) are no longer registered. A config.json that holds them
    // keeps them (unknown keys are written back), and they do nothing.
    // RUST_PLAN P7A completion: "diagnostics.servicesShadow" and "diagnostics.cppServices" (the hidden
    // switches of the two-implementation services releases) are no longer registered. A config.json
    // that holds them keeps them (unknown keys are written back), and they do nothing.
    // RUST_PLAN P7C-1: "diagnostics.cppUi" (the hidden switch to the C++ interface of the P7C switch
    // release) is no longer registered: the C++ interface was removed. A config.json that holds it
    // keeps it (unknown keys are written back), and it does nothing.
    // RUST_PLAN P7D completion: "diagnostics.viewQueries" (the hidden fallback of the P7D switch release:
    // the runtime read the view's answers) is no longer registered: the view was removed. A config.json
    // that holds it keeps it (unknown keys are written back), and it does nothing.
    // RUST_PLAN P9 (P9_PLAN.md D12, §4.2, §4.3): the runtime switch, the JNI shadow and the tape recorder.
    // No group: not shown in Settings; kept in config.json. Read at DLL load (core/diagnostics.h).
    diagnostics::registerSettings(S);
}

void Runtime::syncSettings() {
    detection::EngineConfig config;
    if (settingsSync_.sync(host_.schemaPtr(), Settings::instance(), config)) host_.setConfig(config);
}

void Runtime::initialize(const std::string& dllDirectory, HWND gameWindow) {
    if (initialized_) return;
    dllDir_ = dllDirectory;
    hwnd_ = gameWindow;
    startedMs_ = nowMs();
    dataDir_ = paths::dataDirectory(dllDir_);
    std::error_code ec;
    std::filesystem::create_directories(std::filesystem::path(dataDir_) / "logs", ec);
    log::init((std::filesystem::path(dataDir_) / "logs").string());
    log::write("vigil", "Vigil starting");
    // 2.0 kept its data next to the DLL; carry it over once.
    if (paths::migrateLegacyData((std::filesystem::path(dllDir_) / "vigil").string(), dataDir_)) {
        log::write("vigil", "migrated settings and history from the previous data folder");
    }

    host_.initialize();
    // Engine parameters first, so the registry (and config.json) keep their order.
    // The declaration is the Rust engine's (P7D: vigil_rs_schema_document through the host).
    detection::registerEngineSettings(Settings::instance(), host_.schema());
    registerSettings();
    // The interface's, utilities' and identity tools' settings (shadow/ui_settings.h; until P7C-1 the
    // C++ interface registered them), before loading.
    shadow::registerInterfaceSettings();
    menuKey_ = Settings::instance().find("ui.menuKey");

    auto& S = Settings::instance();
    const std::string cfg = (std::filesystem::path(dataDir_) / "config.json").string();
    S.setPath(cfg);
    if (!S.load()) {
        // One-time migration of the legacy toggles file (detection toggles only; no API keys).
        const std::string legacy = (std::filesystem::path(dllDir_) / "vigil_toggles.json").string();
        const int n = S.importLegacy(legacy, {
            {"anticheat", "general.monitoring"},
            {"ac_flagsound", "alerts.sound"},
            {"ignoreTeammates", "exempt.teammates"},
            {"ac_killaura", "checks.killaura.enabled"},
            {"ac_bhop", "checks.bhop.enabled"},
            {"ac_autoblock", "checks.autoblock.enabled"},
            {"ac_noslow", "checks.noslow.enabled"},
            {"ac_scaffold", "checks.keepy.enabled"},
            {"ac_scaffoldb", "checks.flatscaff.enabled"},
            {"ac_legitscaff", "checks.legitscaff.enabled"},
            {"autoWho", "utilities.autoWho"},
            {"fastBuy", "utilities.fastBuy"},
            {"partyDetector", "utilities.partyChat"},
        });
        if (n > 0) log::writef("vigil", "migrated %d legacy settings", n);
        S.save();
    }
    // RUST_PLAN P5: the host starts the Rust engine with the loaded settings and the user's files and
    // starts the session (shadow/host.h; if it cannot start, Vigil runs without detection and the
    // Records keep working).
    {
        const std::filesystem::path data(dataDir_);
        shadow::HostFiles files;
        files.historyPath = (data / "history" / "players.json").string();
        files.marksPath = (data / "history" / "marks.json").string();
        files.journalDirectory = (data / "sessions").string();
        shadow::HostOptions options;
        syncSettings();
        host_.start(files, options, nowMs());
        engineGeneration_ = host_.engineGeneration();
    }
    if (const shadow::RuntimeState& st = host_.queryState(); st.marksReadOnly) log::writef("vigil", "records: %s", st.marksLoadNote.c_str());
    // RUST_PLAN P7A (shadow/services_driver.h): the utilities and identity tools are the Rust services
    // — the utilities call by call, the identity tools as the Rust service with this process's HTTPS
    // transport. If they cannot start, the utilities answer idle and no lookup is made.
    {
        shadow::IdentityHooks hooks;
        hooks.config = [] { return identity::currentConfig(); };
        hooks.fetch = [](const std::string& url, int& status, std::string& body, std::string& error) {
            // The C++ transport (net/http.h: WinHTTP, HTTPS only, no cookies, generic agent, 8 s, 1 MB).
            // The transport is the environment's: on the tape, so strict replay answers it.
            const std::string masked = tape::MaskUrl(url);
            tape::Call call(tape::kPlatform, tape::platform::kHttpGet, {tape::Bytes(masked.data(), masked.size())});
            net::Response r;
            const bool ok = net::get(url, r);
            call.end({tape::Bool(ok), tape::I32(r.status), tape::Bytes(r.body.data(), r.body.size()),
                      tape::Bytes(r.error.data(), r.error.size())});
            status = r.status;
            body = std::move(r.body);
            error = r.error;
            return ok;
        };
        hooks.log = [](const std::string& line) { log::write("identity", line); };
        servicesDriver_.start(&identity::Service::instance(), std::move(hooks));
        utilities_.setCaller(&servicesDriver_);
    }
    // RUST_PLAN P7C-1 (shadow/ui_driver.h): the Rust interface draws and reads the Rust engine directly. It
    // is restarted once if it fails, then stopped; detection, chat alerts and the highlight never depend on it.
    uiDriver_.start(this, &host_, (std::filesystem::path(dataDir_) / "history" / "marks.json").string());
    initialized_ = true;
}

bool Runtime::connectedToHypixel() const { return VigilIsHypixelServerActive(); }

std::string Runtime::signalSummary() const {
    const SignalStatus& s = sampler_.signals();
    if (!sampler_.resolved()) return "Waiting for the game world";
    std::string missing;
    auto add = [&](bool ok, const char* what) {
        if (ok) return;
        if (!missing.empty()) missing += ", ";
        missing += what;
    };
    add(s.serverPositions, "server positions");
    add(s.headRotation, "head rotation");
    add(s.moveAttribute, "movement attribute");
    add(s.potions, "potion effects");
    add(s.blocks, "block probes");
    add(s.heldItem, "held items");
    add(s.swing, "arm swings");
    add(s.hurt, "hurt animations");
    return missing.empty() ? "All signals available" : "Unavailable: " + missing;
}

ui::RuntimeStatus Runtime::runtimeStatus() const {
    ui::RuntimeStatus st;
    st.hosted = true;
    st.uptimeSec = (nowMs() - startedMs_) / 1000.0;
    st.jvmAttached = g_jvm != nullptr;
    st.clientPump = scheduledRate_ > 0.5;
    st.pumpsPerSecond = pumpRate_;
    st.presentSlots = taps::presentHookSlots();
    st.presentHook = st.presentSlots > 0;
    st.framesPerSecond = frameRate_;
    st.inputHook = taps::windowHookActive();
    st.menuHost = menuHostReady();
    st.worldHookWanted = highlight_ && highlight_->b() && worldHookNeeded_;
    st.worldHook = IsRenderGlobalHookInstalled();
    st.samplerResolved = sampler_.resolved();
    if (sampler_.resolved()) {
        const SignalStatus& s = sampler_.signals();
        st.signals = {
            {"Server positions", s.serverPositions, "Speed, BHop, Reach, KillAura"},
            {"Head rotation", s.headRotation, "KillAura"},
            {"Movement attribute", s.moveAttribute, "Speed, BHop, NoSlow"},
            {"Potion effects", s.potions, "Speed, BHop"},
            {"Block probes", s.blocks, "Speed, BHop, Velocity, Scaffold"},
            {"Held items", s.heldItem, "AutoBlock, NoSlow, Scaffold"},
            {"Arm swings", s.swing, "AutoClicker, KillAura, Reach"},
            {"Hurt animations", s.hurt, "Velocity, hit attribution"},
            {"Player list", s.tabList, "NPC and bot filtering"},
            {"Player latency", s.latency, "Velocity response window"},
            {"Player skins", s.skins, "player faces"},
        };
    }
    st.hypixel = hypixel_;
    st.server = serverHost_;
    st.chatReader = chat_.available();
    st.chatLines = chat_.linesRead();
    st.dataDir = dataDir_;
    st.runtimeVersion = VIGIL_VERSION_STRING;
    st.runtimeBuild = VIGIL_BUILD_ID;
    if (sampler_.resolved()) {
        const BindingReport& b = sampler_.bindings();
        st.bindingsTotal = b.total;
        st.bindingsMissing = b.missing;
        st.bindingsObfuscated = b.obfuscated;
        st.bindingNotes = b.notes;
    }
    const shadow::HostStatus hs = host_.status();
    switch (hs.state) {
        case shadow::EngineState::Unavailable: st.engine.state = ui::EngineInfo::Unavailable; break;
        case shadow::EngineState::Running: st.engine.state = ui::EngineInfo::Running; break;
        case shadow::EngineState::Restarted: st.engine.state = ui::EngineInfo::Restarted; break;
        case shadow::EngineState::Stopped: st.engine.state = ui::EngineInfo::Stopped; break;
    }
    st.engine.reason = hs.reason;
    st.engine.restarts = hs.restarts;
    st.engine.buildInfo = hs.rustBuild;
    st.engine.abi = hs.abi;
    st.engine.frames = hs.frames;
    st.engine.queries = hs.queries;
    st.engine.hostAvgMicros = hs.avgMicros;
    st.engine.hostPeakMicros = hs.peakMicros;
    // The services (RUST_PLAN P7A): the Rust services' state and the view the UI reads.
    const shadow::ServicesDriverStatus ds = servicesDriver_.status();
    switch (ds.state) {
        case shadow::ServicesDriverStatus::Unavailable: st.services.state = ui::ServicesInfo::Unavailable; break;
        case shadow::ServicesDriverStatus::Running: st.services.state = ui::ServicesInfo::Running; break;
        case shadow::ServicesDriverStatus::Restarted: st.services.state = ui::ServicesInfo::Restarted; break;
        case shadow::ServicesDriverStatus::Stopped: st.services.state = ui::ServicesInfo::Stopped; break;
    }
    st.services.reason = ds.reason;
    st.services.restarts = ds.restarts;
    st.services.calls = ds.calls;
    st.services.sections = ds.sections;
    st.services.viewChecks = ds.viewChecks;
    st.services.requests = ds.requests;
    st.services.avgMicros = ds.avgMicros;
    st.services.peakMicros = ds.peakMicros;
    st.services.buildInfo = ds.buildInfo;
    st.services.abi = ds.abi;
    // The interface (RUST_PLAN P7C).
    st.iface = uiDriver_.status();
    return st;
}

ui::TraceInfo Runtime::traceInfo() const {
    ui::TraceInfo ti;
    ti.supported = true;
    ti.active = trace_.active();
    ti.path = trace_.active() ? trace_.path() : lastTracePath_;
    ti.frames = trace_.frames();
    ti.bytes = trace_.bytes();
    ti.stopReason = trace_.stopReason();
    return ti;
}

bool Runtime::setTraceRecording(bool on) {
    if (!on) {
        if (trace_.active()) {
            trace_.stop("stopped by you");
            log::writef("runtime", "trace recording stopped: %d frames, %llu bytes", trace_.frames(),
                        static_cast<unsigned long long>(trace_.bytes()));
        }
        return true;
    }
    if (trace_.active()) return true;
    char stamp[32];
    const std::time_t now = taps::timeNow();
    const std::tm tmv = taps::localTime(now);
    std::strftime(stamp, sizeof(stamp), "%Y%m%d-%H%M%S", &tmv);
    const std::string path = (std::filesystem::path(dataDir_) / "traces" / (std::string("trace-") + stamp + ".vtrace")).string();
    detection::TraceHeader h;
    h.vigil = VIGIL_VERSION_STRING;
    h.build = VIGIL_BUILD_ID;
    h.startedEpochMs = clock::epochNowMs();
    h.note = serverHost_;
    if (!trace_.start(path, h)) {
        log::writef("runtime", "trace recording could not start: %s", path.c_str());
        return false;
    }
    lastTracePath_ = path;
    log::writef("runtime", "trace recording started: %s", path.c_str());
    return true;
}

bool Runtime::playerFace(const std::string& playerKey, ui::FaceTexture& out) {
    unsigned int tex = 0;
    if (!sampler_.faceTexture(playerKey, tex)) return false;
    out.texture = tex;
    return true;
}

void Runtime::reportPlayer(const std::string& name) {
    std::lock_guard<std::mutex> lk(inputMu_);
    if (IsValidIgn(name)) pendingReports_.push_back(name);
}

void Runtime::openFolder(const std::string& path) {
    taps::shellOpen(path);
}

void Runtime::newSession() {
    std::lock_guard<std::mutex> lk(inputMu_);
    newSessionRequested_ = true;
}

void Runtime::ensureHooks(JNIEnv* env, jobject mc) {
    const double now = nowMs();
    if (!highlight_->b() || IsRenderGlobalHookInstalled()) return;
    // Compatibility: the RenderGlobal swap is installed only once a player actually needs an
    // outline (most sessions never do), never at startup.
    if (!worldHookNeeded_) {
        const RuntimePlayer* r = highlightTrigger(host_.queryPlayers(), highlightAt_->f(), highlightConfirmed_->b());
        if (!r) return;
        worldHookNeeded_ = true;
        log::writef("runtime", "world highlight needed (%s); installing the RenderGlobal hook", r->name.c_str());
    }
    if (now - lastHookTryMs_ < 2000.0) return;
    lastHookTryMs_ = now;
    TryInstallRenderGlobalHook(env, mc, g_injectClassLoaderGlobal);
}

void Runtime::updateRates(double now) {
    if (rateWindowStart_ <= 0.0) rateWindowStart_ = now;
    const double span = now - rateWindowStart_;
    if (span >= 1000.0) {
        pumpRate_ = pumpsInWindow_ * 1000.0 / span;
        frameRate_ = framesInWindow_ * 1000.0 / span;
        const int scheduled = scheduledPumps_.load();
        scheduledRate_ = (scheduled - scheduledAtWindowStart_) * 1000.0 / span;
        scheduledAtWindowStart_ = scheduled;
        pumpsInWindow_ = framesInWindow_ = 0;
        rateWindowStart_ = now;
    }
}

void Runtime::readChat(JNIEnv* env, jobject mc, double now) {
    if (now - lastChatMs_ < 50.0) return;
    lastChatMs_ = now;
    const auto t = jshadow::started();
    const std::vector<std::string> lines = chat_.poll(env, mc);
    if (jshadow::active()) {
        jshadow::Readout r;
        r.b(chat_.available()).i32(chat_.linesRead()).i32(static_cast<std::int32_t>(lines.size()));
        for (const std::string& l : lines) r.str(l);
        jshadow::step(env, mc, jshadow::kChat, now, jshadow::elapsedNs(t), r);
    }
    for (const std::string& line : lines) {
        utilities_.onChat(line, context_.bedwarsPregame(), hypixel_, now);
        identity::Service::instance().onChatLine(line);
        // The match tracker reads end-of-game announcements from the next frame.
        if (pendingChat_.size() < 64) pendingChat_.push_back(line);
    }
}

void Runtime::pump(JNIEnv* env, jobject mc) {
    if (!initialized_ || !env || !mc || inPump_) return;
    const double now = nowMs();
    if (now - lastPumpMs_ < 15.0) return;
    lastPumpMs_ = now;
    inPump_ = true;
    ++pumpsInWindow_;
    updateRates(now);
    // Settings changed since the last pump (the menu, a preset, a reset) reach the engine here,
    // before anything in this pump runs it.
    syncSettings();

    // The live JNI shadow (P9_PLAN.md §4.3) compares at S1-S4 below, S5 in handleMenu, S6 in the
    // utilities' Fast Buy, S7 in the world pass.
    const bool shadowOn = jshadow::active();
    auto t = jshadow::started();
    jclass mcClass = env->GetObjectClass(mc);
    VigilUpdateHypixelServerWhitelist(env, mc, mcClass);
    static double lastHostRead = 0.0;
    bool hostRead = false;
    if (now - lastHostRead > 2000.0) {
        hostRead = true;
        lastHostRead = now;
        std::string host;
        serverHost_ = ReadMinecraftServerHost(env, mc, mcClass, host) ? host : std::string();
    }
    env->DeleteLocalRef(mcClass);
    jniFailed(env);
    hypixel_ = VigilIsHypixelServerActive();
    if (shadowOn) {
        jshadow::Readout r;
        r.b(hostRead).str(hostRead ? serverHost_ : std::string()).b(hypixel_);
        jshadow::step(env, mc, jshadow::kServer, now, jshadow::elapsedNs(t), r);
    }

    const bool allowed = hypixel_ || anyServer_->b();
    if (allowed) {
        t = jshadow::started();
        context_.poll(env, mc, now);
        if (shadowOn) {
            jshadow::Readout r;
            r.i32(static_cast<std::int32_t>(context_.context())).str(context_.detail()).str(context_.mode());
            jshadow::step(env, mc, jshadow::kContext, now, jshadow::elapsedNs(t), r);
        }
    }
    readChat(env, mc, now);

    detection::WorldFrame frame;
    bool worldChanged = false;
    std::vector<std::string> observed;
    if (shadowOn) sampler_.setObserveLog(&observed);
    t = jshadow::started();
    const bool sampled = sampler_.sample(env, mc, frame, worldChanged);
    if (shadowOn) {
        const std::uint64_t ns = jshadow::elapsedNs(t);
        sampler_.setObserveLog(nullptr);
        shadowSample(env, mc, now, ns, sampler_, sampled, worldChanged, frame, observed);
    }
    if (worldChanged) {
        host_.worldChanged();
        followEngine();
        utilities_.onWorldChanged();
        identity::Service::instance().resetGame();
        // Also carried on the next frame, so a recorded trace replays the world change (the
        // engine treats a repeated world change as a no-op).
        pendingWorldChange_ = true;
    }
    if (sampled) {
        frame.timeMs = now;
        frame.context = allowed ? context_.context() : detection::GameContext::Unknown;
        frame.contextDetail = allowed ? context_.detail() : std::string();
        frame.chat.swap(pendingChat_);
        frame.worldChanged = pendingWorldChange_;
        pendingWorldChange_ = false;
        if (trace_.active()) {
            trace_.write(frame);
            if (!trace_.active()) log::writef("runtime", "trace recording stopped: %s", trace_.stopReason().c_str());
        }
        // The engine that drives, and the one beside it, compared after the frame (P5_PLAN.md §3).
        host_.frame(frame);
        followEngine();
        utilities_.onSpawns(sampler_.takeSpawns(), now);
        announceMatch(env, mc, now);
    }
    utilities_.update(env, mc, context_, hypixel_, chat_.available(), now);
    for (const std::string& a : identity::Service::instance().takeAnnouncements()) {
        const auto bar = a.find('|');
        if (bar == std::string::npos) continue;
        printChat(env, mc, chatPrefix() + "\xC2\xA7" "f" + a.substr(0, bar) + " \xC2\xA7" "8\xE2\x86\x92 \xC2\xA7" "a" + a.substr(bar + 1) +
                               " \xC2\xA7" "7(likely; see /vigil " + a.substr(0, bar) + ")");
    }
    // The services: the Rust services' health (a worker panic, a view that does not match: restart or stop).
    servicesDriver_.flush();

    {
        bool reset = false;
        {
            std::lock_guard<std::mutex> lk(inputMu_);
            std::swap(reset, newSessionRequested_);
        }
        if (reset) {
            host_.resetSession(now);
            followEngine();
            alertSeq_ = host_.queryState().alertSeq;
            printChat(env, mc, chatPrefix() + "\xC2\xA7" "7Started a new session.");
        }
    }
    if (activationChatPending_.exchange(false)) {
        const std::string key = menuKey_ ? taps::keyName(menuKey_->i()) : std::string("Right Shift");
        printChat(env, mc, chatPrefix() + "\xC2\xA7" "aActive. \xC2\xA7" "7Press \xC2\xA7" "f" + key +
                               "\xC2\xA7" "7 or type \xC2\xA7" "f/vigil\xC2\xA7" "7 to open Vigil.");
    }

    dispatchAlerts(env, mc);
    handleMenu(env, mc);
    ensureHooks(env, mc);
    Settings::instance().tick(now);
    jniFailed(env);
    inPump_ = false;
}

void Runtime::dispatchAlerts(JNIEnv* env, jobject mc) {
    // Only when there is something new: the state answer is cached until the next host call.
    if (host_.queryState().alertSeq <= alertSeq_) return;
    for (const RuntimeAlert& a : host_.queryAlerts(alertSeq_)) {
        if (a.seq <= alertSeq_) continue;
        alertSeq_ = a.seq;
        if (alertChat_->b()) {
            const ChatMarks cm = alertMarks(a);
            if (!printJsonChat(env, mc, buildAlertJson(a, alertClick_->b(), cm))) {
                printChat(env, mc, buildAlertLegacy(a, cm));
            }
        }
        if (alertSound_->b()) playSound(env, mc, "note.pling", 1.6f);
    }
}

// Match briefing in chat (Settings → Alerts → Match briefing: "Screen and chat"). The on-screen
// card is drawn by the interface (vigil-app's build_briefing); this one by buildBriefing
// (chat_language.h), three seconds into the match.
void Runtime::announceMatch(JNIEnv* env, jobject mc, double /*now*/) {
    if (!briefingClock_.due(host_.queryState())) return;
    const Setting* mode = Settings::instance().find("alerts.briefing");
    if (!mode || mode->i() != 2) return;
    const std::string line = briefingLine(buildBriefing(host_.queryPlayers(), identityNicks));
    if (!line.empty()) printChat(env, mc, line);
}

void Runtime::handleMenu(JNIEnv* env, jobject mc) {
    shadow::UiDriver& app = uiDriver_;
    const auto t = jshadow::started();
    jobject screen = currentScreen(env, mc);
    const bool chat = screen && isChatScreen(env, screen);
    screenOpen_ = screen != nullptr;
    chatOpen_ = chat;
    std::string text;
    if (chat) {
        text = chatInputText(env, screen);
        std::lock_guard<std::mutex> lk(inputMu_);
        chatInput_ = text;
    }
    menuOnScreen_ = screen && menuScreen_ && env->IsSameObject(screen, menuScreen_);
    if (jshadow::active()) {
        jshadow::Readout r;
        r.i32(jshadow::kMenu).b(screen != nullptr).b(chat).str(text).b(menuOnScreen_);
        jshadow::step(env, mc, jshadow::kScreen, 0.0, jshadow::elapsedNs(t), r, menuScreen_);
    }

    // Commands typed in chat.
    std::string command;
    std::deque<std::string> reports;
    {
        std::lock_guard<std::mutex> lk(inputMu_);
        command.swap(pendingCommand_);
        reports.swap(pendingReports_);
    }
    if (!command.empty()) {
        if (chat) displayScreen(env, mc, nullptr);
        addToSentHistory(env, mc, command);
        runCommand(env, mc, command);
    }
    for (const std::string& name : reports) {
        sendChatMessage(env, mc, "/wdr " + name);
    }

    const unsigned openReason = openRequest_.exchange(0);
    if (openReason != 0 && !menuOnScreen_ && !app.available()) {
        // The interface stopped after failing twice, or never started (shadow/ui_driver.h): no menu this
        // game start. Detection, chat alerts and the highlight continue.
        log::writef("runtime", "menu open request refused: the interface is %s", app.status().mode.c_str());
        printChat(env, mc, chatPrefix() + "\xC2\xA7" "cVigil's menu is unavailable until the game restarts " "\xC2\xA7" "7(its interface " +
                               std::string(app.state() == shadow::UiDriver::State::Stopped ? "stopped after an error" : "could not start") +
                               "). Detection, chat alerts and the highlight continue.");
        focusRequest_.clear();
        openPage_.clear();
        searchRequested_ = false;
        searchRequest_.clear();
    } else if (openReason != 0 && !menuOnScreen_) {
        log::write("runtime", openReason == 1 ? "menu open request: key binding" : "menu open request: chat command");
        jobject blank = newBlankScreen(env);
        if (!blank) {
            log::write("runtime", "menu open failed: could not create the host screen");
            printChat(env, mc, chatPrefix() + "\xC2\xA7" "cVigil could not open its menu. Open Status with /vigil status after reopening.");
        } else if (displayScreen(env, mc, blank)) {
            jobject retainedScreen = env->NewGlobalRef(blank);
            if (!retainedScreen || env->ExceptionCheck()) {
                if (env->ExceptionCheck()) jniFailed(env);
                log::write("runtime", "menu open failed: NewGlobalRef(host screen) returned null");
                displayScreen(env, mc, nullptr);
                printChat(env, mc, chatPrefix() + "\xC2\xA7" "cVigil could not retain its menu screen. See the runtime log.");
            } else {
                if (menuScreen_) env->DeleteGlobalRef(menuScreen_);
                menuScreen_ = retainedScreen;
                menuOnScreen_ = true;
                app.open();
                log::write("runtime", "menu opened successfully");
                if (!focusRequest_.empty()) {
                    app.focusPlayer(focusRequest_);
                    focusRequest_.clear();
                }
                if (!openPage_.empty()) {
                    app.openTo(openPage_);
                    openPage_.clear();
                }
                if (searchRequested_) {
                    app.openSearch(searchRequest_);
                    searchRequested_ = false;
                    searchRequest_.clear();
                }
            }
        } else {
            log::write("runtime", "menu open failed: host rejected the screen");
            printChat(env, mc, chatPrefix() + "\xC2\xA7" "cVigil could not open its menu. See the runtime log.");
        }
        if (blank) env->DeleteLocalRef(blank);
    }

    if (app.isOpen() && !menuOnScreen_ && menuScreen_) {
        // Something else (inventory, server GUI, ESC handled by the game) replaced the menu.
        log::write("runtime", "menu host screen is no longer current; closing Vigil UI");
        app.forceClose();
    }
    if (app.closeFinished()) {
        if (menuOnScreen_ && !displayScreen(env, mc, nullptr)) {
            log::write("runtime", "menu close failed: Minecraft did not accept a null screen");
        }
        app.acknowledgeClosed();
        if (menuScreen_) { env->DeleteGlobalRef(menuScreen_); menuScreen_ = nullptr; }
        menuOnScreen_ = false;
    }
    menuVisible_ = app.isOpen();
    if (screen) env->DeleteLocalRef(screen);
}

void Runtime::runCommand(JNIEnv* env, jobject mc, const std::string& raw) {
    std::string args = Trim(raw.size() > 6 ? raw.substr(6) : "");
    const std::string lower = LowerAscii(args);
    static const char* kPages[] = {"overview", "players", "records", "checks", "utilities", "settings", "status"};
    if (lower.empty()) {
        openRequest_ = 2;
        return;
    }
    if (lower == "help") {
        printChat(env, mc, chatPrefix() + "\xC2\xA7" "f/vigil \xC2\xA7" "7open  \xC2\xA7" "f/vigil <player> \xC2\xA7" "7investigate  \xC2\xA7"
                           "f/vigil search <text>  \xC2\xA7" "f/vigil status  \xC2\xA7" "f/vigil reset \xC2\xA7" "7new session");
        return;
    }
    if (lower == "reset") {
        newSession();
        return;
    }
    for (const char* p : kPages) {
        if (lower == p) {
            openPage_ = p;
            openRequest_ = 2;
            return;
        }
    }
    if (lower.rfind("search", 0) == 0) {
        searchRequest_ = Trim(args.substr(6));
        searchRequested_ = true;
        openRequest_ = 2;
        return;
    }
    focusRequest_ = resolvePlayer(host_.queryPlayers(), lower);
    if (focusRequest_.empty()) {
        // Not observed this session: search for it (it may be a nick's real name or an old player).
        searchRequest_ = args;
        searchRequested_ = true;
    }
    openRequest_ = 2;
}

void Runtime::onRenderEntities(JNIEnv* env, jobject mc, jclass /*mcClass*/) {
    // Draw only: pumping here could open or close screens in the middle of the world pass. The
    // scheduled task and the present hook already pump every frame.
    if (!initialized_ || !highlight_ || !highlight_->b()) return;
    HighlightSettings hs;
    hs.threshold = highlightAt_->f();
    hs.fill = highlightFill_->b();
    hs.confirmedToo = highlightConfirmed_->b();
    hs.markers = highlightMarkers_->b();
    // The same language as the halo: the interface theme's severity color for Vigil's confidence, the
    // verdict color for players the user confirmed (vigil_rs_theme_highlight through the driver, ABI 6;
    // neutral colors if the library refuses). NPCs have no records, so they are never drawn.
    const HighlightColors colors = [&](float confidence, int& severity, int& verdict) {
        std::uint32_t sev = 0, ver = 0;
        uiDriver_.highlightColors(confidence, sev, ver);
        severity = static_cast<int>(sev);
        verdict = static_cast<int>(ver);
    };
    // One players answer for the whole pass (the Rust engine's, cached until the next host call or frame).
    const std::vector<RuntimePlayer>& players = host_.queryPlayers();
    const bool shadowOn = jshadow::active();
    HighlightProbe probe;
    const auto t = jshadow::started();
    RenderSuspectHighlights(env, mc, [&](int entityId, HighlightStyle& s) { return highlightStyle(players, entityId, hs, colors, s); },
                            shadowOn ? &probe : nullptr);
    if (shadowOn) {
        jshadow::Readout r;
        r.i32(probe.asked).append(probe.answers).append(probe.reads);
        jshadow::step(env, mc, jshadow::kWorld, 0.0, jshadow::elapsedNs(t), r);
    }
}

void Runtime::followEngine() {
    if (host_.engineGeneration() == engineGeneration_) return;
    // A fresh Rust engine replaced one that failed (shadow/host.h, Restarted): it runs a new session,
    // whose alerts start a new sequence; none that was already dispatched is announced again.
    engineGeneration_ = host_.engineGeneration();
    alertSeq_ = std::min(alertSeq_, host_.queryState().alertSeq);
    log::writef("runtime", "the runtime follows the restarted Rust engine (%s)", host_.status().reason.c_str());
}

void Runtime::signalLauncher() {
    // Vigil.exe waits on this event so it can report success only once Vigil is really running.
    taps::signalLauncher(L"Ready");
}

void Runtime::onSwapBuffers(HDC hdc) {
    if (!initialized_ || !hdc) return;
    HWND wnd = taps::windowFromDC(hdc);
    HWND renderWindow = wnd ? wnd : hwnd_;
    if (!renderWindow) return;
    if (!hwnd_) hwnd_ = renderWindow;
    RECT rc{};
    if (!taps::clientRect(renderWindow, rc)) return;
    const int w = rc.right - rc.left, h = rc.bottom - rc.top;
    if (w <= 0 || h <= 0) return;
    ++framesInWindow_;
    if (!launcherSignaled_) {
        // The first frame proves the render path works: confirm in game and to the launcher.
        launcherSignaled_ = true;
        log::writef("runtime", "UI render path active (window=%p, size=%dx%d)", renderWindow, w, h);
        log::write("vigil", "Vigil ready");
        uiDriver_.showActivation();
        activationChatPending_ = true;
        signalLauncher();
    }
    uiDriver_.render(w, h, nowMs(), alertToast_->b());
    const bool visible = uiDriver_.isOpen();
    static bool lastRenderedMenuState = false;
    if (visible != lastRenderedMenuState) {
        log::writef("runtime", "menu render state changed: %s (%dx%d)", visible ? "visible" : "hidden", w, h);
        lastRenderedMenuState = visible;
    }
    menuVisible_ = visible;
}

static int resolveVirtualKey(WPARAM wParam, LPARAM lParam) {
    const UINT scan = (lParam >> 16) & 0xFF;
    const bool extended = (lParam >> 24) & 1;
    switch (wParam) {
        case VK_SHIFT: return static_cast<int>(taps::mapVirtualKey(scan, MAPVK_VSC_TO_VK_EX));
        case VK_CONTROL: return extended ? VK_RCONTROL : VK_LCONTROL;
        case VK_MENU: return extended ? VK_RMENU : VK_LMENU;
        default: return static_cast<int>(wParam);
    }
}

bool Runtime::onWindowMessage(HWND, UINT msg, WPARAM wParam, LPARAM lParam, LRESULT& result) {
    if (!initialized_) return false;
    shadow::UiDriver& app = uiDriver_;
    const bool visible = menuVisible_.load();
    result = 0;
    switch (msg) {
        case WM_KEYDOWN:
        case WM_SYSKEYDOWN: {
            const int vk = resolveVirtualKey(wParam, lParam);
            if (visible) {
                if (vk == VK_F11 || vk == VK_F2) return false;  // fullscreen / screenshot keep working
                if (vk == VK_ESCAPE && !app.textInputActive()) { app.requestClose(); return true; }
                app.onKey(vk, true, (taps::keyState(VK_CONTROL) & 0x8000) != 0, (taps::keyState(VK_SHIFT) & 0x8000) != 0);
                return true;
            }
            bool screenOpen = screenOpen_.load();
            const bool repeat = (lParam & (1 << 30)) != 0;
            if (menuKey_ && vk == menuKey_->i()) {
                // Re-check the screen right now: the cached state can be one pump old.
                if (JNIEnv* env = currentEnv()) {
                    if (jobject mc = minecraft(env)) {
                        const auto t = jshadow::started();
                        if (jobject screen = currentScreen(env, mc)) {
                            screenOpen = true;
                            env->DeleteLocalRef(screen);
                        } else {
                            screenOpen = false;
                        }
                        if (jshadow::active()) {
                            jshadow::Readout r;
                            r.i32(jshadow::kMenuKey).b(screenOpen);
                            jshadow::step(env, mc, jshadow::kScreen, 0.0, jshadow::elapsedNs(t), r);
                        }
                        env->DeleteLocalRef(mc);
                    }
                    jniFailed(env);
                }
            }
            if (menuKey_ && vk == menuKey_->i() && !screenOpen) {
                openRequest_ = 1;
                log::write("runtime", "menu key received");
                return true;
            }
            // Utility shortcuts (only while playing, never while typing in a screen).
            if (!screenOpen && !repeat) {
                if (Setting* toggled = utilities_.onHotkey(vk)) {
                    const auto& us = utilities::settings();
                    const utilities::Kind kind = toggled == us.autoWho ? utilities::Kind::AutoWho
                                               : toggled == us.fastBuy ? utilities::Kind::FastBuy
                                               : toggled == us.partyChat ? utilities::Kind::PartyChat : utilities::Kind::PartyQueue;
                    app.notify(toggled->label + (toggled->b() ? " on" : " off"), taps::keyName(vk));
                    utilities::Activity::instance().add(kind, toggled->label + (toggled->b() ? " turned on" : " turned off") +
                                                                  " with its shortcut");
                    return true;
                }
            }
            if (vk == VK_RETURN) {
                std::string text;
                bool chat = chatOpen_.load();
                if (JNIEnv* env = currentEnv()) {
                    if (jobject mc = minecraft(env)) {
                        const auto t = jshadow::started();
                        jobject screen = currentScreen(env, mc);
                        chat = screen && isChatScreen(env, screen);
                        if (chat) text = chatInputText(env, screen);
                        if (jshadow::active()) {
                            jshadow::Readout r;
                            r.i32(jshadow::kReturn).b(screen != nullptr).b(chat).str(chat ? text : std::string());
                            jshadow::step(env, mc, jshadow::kScreen, 0.0, jshadow::elapsedNs(t), r);
                        }
                        if (screen) env->DeleteLocalRef(screen);
                        env->DeleteLocalRef(mc);
                    }
                    jniFailed(env);
                }
                if (!chat) return false;
                std::lock_guard<std::mutex> lk(inputMu_);
                if (text.empty()) text = chatInput_;
                const std::string lower = LowerAscii(Trim(text));
                if (lower == "/vigil" || lower.rfind("/vigil ", 0) == 0) {
                    pendingCommand_ = Trim(text);
                    log::write("runtime", "received /vigil command from chat");
                    return true;
                }
            }
            return false;
        }
        case WM_KEYUP:
        case WM_SYSKEYUP:
            if (visible) {
                app.onKey(resolveVirtualKey(wParam, lParam), false, false, false);
                return true;
            }
            return false;
        case WM_CHAR:
            if (visible) {
                app.onChar(static_cast<unsigned int>(wParam));
                return true;
            }
            return false;
        case WM_MOUSEMOVE:
            if (visible) { app.onMouseMove(GET_X_LPARAM(lParam), GET_Y_LPARAM(lParam)); return true; }
            return false;
        case WM_LBUTTONDOWN: case WM_LBUTTONUP: case WM_RBUTTONDOWN: case WM_RBUTTONUP:
        case WM_MBUTTONDOWN: case WM_MBUTTONUP: case WM_LBUTTONDBLCLK: case WM_RBUTTONDBLCLK:
            if (visible) {
                const int button = (msg == WM_LBUTTONDOWN || msg == WM_LBUTTONUP || msg == WM_LBUTTONDBLCLK) ? 0
                                 : (msg == WM_RBUTTONDOWN || msg == WM_RBUTTONUP || msg == WM_RBUTTONDBLCLK) ? 1 : 2;
                const bool down = msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN || msg == WM_MBUTTONDOWN ||
                                  msg == WM_LBUTTONDBLCLK || msg == WM_RBUTTONDBLCLK;
                app.onMouseButton(button, down, GET_X_LPARAM(lParam), GET_Y_LPARAM(lParam));
                return true;
            }
            return utilities_.onMouse(msg);
        case WM_MOUSEWHEEL:
            if (visible) {
                app.onMouseWheel(static_cast<float>(GET_WHEEL_DELTA_WPARAM(wParam)) / WHEEL_DELTA);
                return true;
            }
            return false;
        case WM_SETCURSOR:
            if (visible && LOWORD(lParam) == HTCLIENT) {
                LPCSTR id = IDC_ARROW;
                switch (app.cursor()) {
                    case ui::Cursor::Hand: id = IDC_HAND; break;
                    case ui::Cursor::IBeam: id = IDC_IBEAM; break;
                    case ui::Cursor::Resize: id = IDC_SIZEWE; break;
                    default: break;
                }
                taps::setSystemCursor(id);
                result = TRUE;
                return true;
            }
            return false;
        default:
            return false;
    }
}

void Runtime::shutdown(JNIEnv* env) {
    if (!initialized_) return;
    trace_.stop("game closed");
    syncSettings();   // "Player history" may have changed since the last pump
    host_.shutdown();   // the Rust engine flushes the history and stops
    Settings::instance().save();
    utilities_.setCaller(nullptr);
    servicesDriver_.shutdown();   // the façade forgets the Rust service, whose worker is joined
    if (env && menuScreen_) {
        env->DeleteGlobalRef(menuScreen_);
        menuScreen_ = nullptr;
    }
    sampler_.reset(env);
    chat_.reset(env);
    log::write("vigil", "Vigil stopped");
}

}  // namespace vigil::game
