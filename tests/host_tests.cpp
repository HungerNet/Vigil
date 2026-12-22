// The C++ host code that stays after the C++ engine model (RUST_PLAN.md P7D completion,
// P7D_COMPLETION_PLAN.md §3.3): the settings registry and its file, JSON, the configuration documents
// and the settings binding against the Rust engine's declaration, the Sensitivity presets through the
// registry, and the trace format. Until the completion these expectations ran in the C++ model suites
// (detection, records, validation; retired in tests/test-parity.json, their Rust twins in
// rust/crates/vigil-detection); here they run on the product path: the declaration and the engine are
// the Rust engine's, through the engine host as Vigil.dll builds it.
//
// Links vigil_shadow and vigil_runtime.lib.

#include "../src/core/diagnostics.h"
#include "../src/core/file_events.h"
#include "../src/core/json.h"
#include "../src/core/log.h"
#include "../src/core/settings.h"
#include "../src/detection/config.h"
#include "../src/detection/config_binding.h"
#include "../src/detection/trace.h"
#include "../src/shadow/host.h"
#include "../src/shadow/vigil_rs.h"
#include "scenarios.h"
#include "test_framework.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <memory>
#include <sstream>
#include <string>
#include <vector>

using namespace vigil;
using namespace vigil::detection;

namespace {

namespace fs = std::filesystem;

std::string readAll(const fs::path& p) {
    std::ifstream in(p, std::ios::binary);
    return std::string((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
}

void writeAll(const fs::path& p, const std::string& text) { std::ofstream(p, std::ios::binary | std::ios::trunc) << text; }

std::string withoutCarriageReturns(std::string s) {
    s.erase(std::remove(s.begin(), s.end(), '\r'), s.end());
    return s;
}

fs::path tempPath(const char* name) {
    const char* t = std::getenv("TEMP");
    return fs::path(t ? t : ".") / name;
}

bool sameBits(double a, double b) { return std::memcmp(&a, &b, sizeof a) == 0; }

std::vector<WorldFrame> goldenFrames() {
    TraceHeader h;
    std::vector<WorldFrame> frames;
    std::string error;
    readTrace(std::string(VIGIL_TRACE_DIR) + "/golden-arena.vtrace", h, frames, error);
    return frames;
}

// The Sensitivity presets of every check (tests/fixtures/formats/checks.json; vigil-detection
// tests/declaration.rs checks it against the Rust engine's checks).
struct Preset {
    std::string key;
    double relaxed = 0, balanced = 0, strict = 0;
};
struct CheckPresets {
    std::string id, choice;
    std::vector<Preset> entries;
};

std::vector<CheckPresets> checkPresets() {
    std::vector<CheckPresets> out;
    json::Value root;
    if (!json::parse(readAll(fs::path(VIGIL_FIXTURE_DIR) / "formats" / "checks.json"), root)) return out;
    for (const json::Value& c : root.get("checks").items()) {
        CheckPresets k;
        k.id = c.get("id").asString();
        k.choice = c.get("preset").asString();
        for (const json::Value& e : c.get("entries").items()) {
            k.entries.push_back({e.get("key").asString(), e.get("relaxed").asNumber(), e.get("balanced").asNumber(), e.get("strict").asNumber()});
        }
        out.push_back(std::move(k));
    }
    return out;
}

// A check's preset applied through the registry as the interface applies it: each controlled
// parameter, then the choice.
void applyPreset(Settings& S, const CheckPresets& c, int preset) {
    for (const Preset& e : c.entries) {
        if (Setting* s = S.find(e.key)) s->set(preset == 0 ? e.relaxed : preset == 1 ? e.balanced : e.strict);
    }
    if (Setting* p = S.find(c.choice)) p->set(preset);
}

// Every preset-controlled parameter at its Strict value, built without the registry.
EngineConfig strictConfig(const std::shared_ptr<const ConfigSchema>& schema) {
    EngineConfig c(schema);
    for (const CheckPresets& k : checkPresets()) {
        for (const Preset& p : k.entries) c.set(schema->find(p.key), p.strict);
    }
    return c;
}

// The registry's engine parameters back at a fresh install's values (not Setting::reset(), which snaps
// to the step and moves defaults such as 0.8f).
void resetEngineSettings(const ConfigSchema& schema) {
    for (const ParamSpec& p : schema.params()) {
        if (Setting* s = Settings::instance().find(p.key)) s->value = s->def;
    }
    Settings::instance().touch();
}

// The golden trace through an engine host with `config`, no files; the Rust engine's full state after
// the last frame (empty when it did not run).
std::string runGolden(const std::vector<WorldFrame>& frames, const EngineConfig* config, shadow::EngineHost* shared = nullptr) {
    shadow::EngineHost own;
    shadow::EngineHost& host = shared ? *shared : own;
    if (!shared) {
        host.initialize();
        if (config) host.setConfig(*config);
        shadow::HostOptions o;
        o.restarts = 0;
        o.log = [](const std::string&, const std::string&) {};
        host.start(shadow::HostFiles{}, o, frames.front().timeMs);
    }
    for (const WorldFrame& f : frames) host.frame(f);
    return host.running() ? host.rust().dump() : std::string();
}

// ── The settings registry and JSON (core) ────────────────────────────────────────────────────

// detection "json & settings": the JSON half (mirrored by vigil-formats) and the five registry
// expectations that were host-only in the matrix.
void testJsonAndSettings() {
    json::Value v = json::Value::object();
    v["name"] = json::Value("Vigil \"quoted\" \xE2\x80\xA2");
    v["n"] = json::Value(3.25);
    v["arr"] = json::Value::array();
    v["arr"].push(json::Value(true));
    v["arr"].push(json::Value());
    const std::string text = json::write(v, 2);
    json::Value back;
    EXPECT(json::parse(text, back), "parse failed");
    EXPECT(back.get("name").asString() == v.get("name").asString(), "string roundtrip");
    EXPECT(std::fabs(back.get("n").asNumber() - 3.25) < 1e-9, "number roundtrip");
    EXPECT(back.get("arr").size() == 2 && back.get("arr").at(0).asBool(), "array roundtrip");
    json::Value bad;
    EXPECT(!json::parse("{\"a\": [1, 2,}", bad), "malformed input rejected");

    auto& S = Settings::instance();
    Setting& f = S.addFloat("test.float", "Float", 1.5, {0.0, 10.0, 0.5, 1, ""}, "");
    f.set(3.3);
    EXPECT(std::fabs(f.value - 3.5) < 1e-9, "step snapping %.3f", f.value);
    f.set(99.0);
    EXPECT(std::fabs(f.value - 10.0) < 1e-9, "clamping %.3f", f.value);
    const std::string path = tempPath("vigil_host_test_config.json").string();
    S.setPath(path);
    EXPECT(S.save(), "save");
    f.set(0.5);
    EXPECT(S.load(), "load");
    EXPECT(std::fabs(f.value - 10.0) < 1e-9, "persisted value %.3f", f.value);
    S.setPath("");
    std::remove(path.c_str());
}

// records "settings keep unknown keys" (host-only in the matrix).
void testSettingsKeepUnknownKeys() {
    const fs::path path = tempPath("vigil_host_test_settings_unknown.json");
    writeAll(path, R"({"format":1,"settings":{"general.monitoring":true,"future.feature":{"a":1},"future.flag":true}})");
    Settings& S = Settings::instance();
    S.addBool("general.monitoring", "Monitoring", true, "");
    S.setPath(path.string());
    EXPECT(S.load(), "loads");
    EXPECT(S.save(), "saves");
    json::Value root;
    EXPECT(json::parse(readAll(path), root), "valid JSON");
    EXPECT(root.get("settings").find("future.feature") && root.get("settings").find("future.flag"),
           "keys this version doesn't know are written back");
    EXPECT(!root.get("writtenBy").asString().empty(), "the writing version is recorded");
    S.setPath("");
    std::error_code ec;
    fs::remove(path, ec);
}

// P9 (P9_PLAN.md D12): the switches read at DLL load are what the registry loads from the same file.
void testDiagnosticsSwitches() {
    Settings& S = Settings::instance();
    vigil::diagnostics::registerSettings(S);
    Setting* runtime = S.find(vigil::diagnostics::kRuntimeKey);
    Setting* shadow = S.find(vigil::diagnostics::kJniShadowKey);
    Setting* tape = S.find(vigil::diagnostics::kRecordTapeKey);
    EXPECT(runtime && shadow && tape, "registered");
    if (!runtime || !shadow || !tape) return;
    EXPECT(runtime->group.empty() && shadow->group.empty() && tape->group.empty(), "not shown in Settings");
    const char* const cases[] = {
        R"({"format":1,"settings":{}})",
        R"({"format":1,"settings":{"diagnostics.runtime":2,"diagnostics.jniShadow":false,"diagnostics.recordTape":true}})",
        R"({"format":1,"settings":{"diagnostics.runtime":1.4,"diagnostics.jniShadow":0,"diagnostics.recordTape":3}})",
        R"({"format":1,"settings":{"diagnostics.runtime":1.6,"diagnostics.jniShadow":"no","diagnostics.recordTape":null}})",
        R"({"format":1,"settings":{"diagnostics.runtime":-7,"diagnostics.recordTape":false}})",
        R"({"format":1,"settings":{"diagnostics.runtime":9}})",
        R"({"format":1,"settings":{"diagnostics.runtime":true}})",
        R"({"format":1,"settings":{"diagnostics.runtime":"2"}})",
        R"({"settings":[1,2]})",
        "not json",
    };
    const fs::path path = tempPath("vigil_host_test_diagnostics.json");
    S.setPath(path.string());
    for (const char* text : cases) {
        runtime->value = runtime->def;
        shadow->value = shadow->def;
        tape->value = tape->def;
        writeAll(path, text);
        S.load();
        const vigil::diagnostics::Switches sw = vigil::diagnostics::read(path.string());
        EXPECT(static_cast<int>(sw.runtime) == runtime->i(), "runtime %d vs %d in %s", static_cast<int>(sw.runtime),
               runtime->i(), text);
        EXPECT(sw.jniShadow == shadow->b() && sw.recordTape == tape->b(), "switches in %s", text);
    }
    const vigil::diagnostics::Switches none = vigil::diagnostics::read(tempPath("vigil_no_such_config.json").string());
    EXPECT(none.runtime == vigil::diagnostics::Runtime::Default && none.jniShadow && !none.recordTape, "defaults");
    // P9 Stage 2: the Rust runtime drives unless the setting is 1.
    using vigil::diagnostics::Runtime;
    using vigil::diagnostics::wantsRust;
    EXPECT(wantsRust(none.runtime) && wantsRust(Runtime::Rust) && !wantsRust(Runtime::Cpp), "Rust is the default");
    S.setPath("");
    std::error_code ec;
    fs::remove(path, ec);
}

// records "json number round trip".
void testJsonRoundTrip() {
    const double values[] = {0.1, 0.356123456789, 1.0 / 3.0, 64.03125, -1e-9, 123456.789012345, 0.4};
    for (double v : values) {
        json::Value parsed;
        EXPECT(json::parse(json::write(json::Value(v), -1), parsed) && parsed.asNumber() == v, "round trip %.17g", v);
    }
    EXPECT(json::write(json::Value(0.4), -1) == "0.4", "short form kept for readability (%s)", json::write(json::Value(0.4), -1).c_str());
}

// ── The declaration and the configuration (detection/config, config_binding) ─────────────────

// validation "config schema", on the Rust engine's declaration as the host reads it: every key once,
// the committed declaration and default configuration, the registry's defaults = the engine's.
void testDeclaration() {
    shadow::EngineHost host;
    host.initialize();
    const ConfigSchema& s = host.schema();
    EXPECT(host.status().declaration == "rust", "the host reads the Rust engine's declaration (%s)", host.status().declaration.c_str());
    bool unique = true;
    for (std::size_t i = 0; i < s.size(); ++i) unique = unique && s.find(s.params()[i].key) == static_cast<ParamId>(i);
    EXPECT(unique && s.size() > 0, "%zu parameters, each key declared once", s.size());
    const std::string committed = withoutCarriageReturns(readAll(fs::path(VIGIL_FIXTURE_DIR) / "engine-schema.json"));
    EXPECT(!committed.empty() && schemaToJson(s) + "\n" == committed, "the declaration matches tests/fixtures/engine-schema.json");
    const std::string committedConfig = withoutCarriageReturns(readAll(fs::path(VIGIL_FIXTURE_DIR) / "engine-config.default.json"));
    EXPECT(!committedConfig.empty() && configToJson(host.config()) + "\n" == committedConfig,
           "the default configuration matches tests/fixtures/engine-config.default.json");
    Settings& S = Settings::instance();
    registerEngineSettings(S, s);
    resetEngineSettings(s);
    const EngineConfig fromRegistry = configFromSettings(S, host.schemaPtr());
    const auto diffs = host.config().differences(fromRegistry);
    EXPECT(host.config() == fromRegistry, "engine defaults equal the registry's defaults (%s)", diffs.empty() ? "" : diffs.front().c_str());
    std::size_t warned = 0;
    for (const ParamSpec& p : s.params()) {
        if (!p.warnWhen) continue;
        ++warned;
        const Setting* st = S.find(p.key);
        EXPECT(st && st->warnWhen && st->warningActive() == p.warnWhen(ParamView{st->value}), "%s: the registry asks the Rust predicate",
               p.key.c_str());
    }
    EXPECT(warned > 0, "warning predicates are declared (%zu)", warned);
}

// detection "presets keep defaults" (a stand-in in the matrix; here the registry is the real one):
// Balanced is every controlled parameter's default after the registry's snapping, and every preset
// value lies in its range.
void testPresetsKeepDefaults() {
    shadow::EngineHost host;
    host.initialize();
    Settings& S = Settings::instance();
    registerEngineSettings(S, host.schema());
    resetEngineSettings(host.schema());
    const auto checks = checkPresets();
    EXPECT(checks.size() >= 10, "the checks catalog lists every check (%zu)", checks.size());
    for (const CheckPresets& c : checks) {
        const Setting* choice = S.find(c.choice);
        EXPECT(choice && choice->i() == 1, "%s preset should default to Balanced", c.id.c_str());
        applyPreset(S, c, 1);
        for (const Preset& e : c.entries) {
            const Setting* s = S.find(e.key);
            const ParamId id = host.schema().find(e.key);
            EXPECT(s && s->isDefault(), "%s: Balanced value differs from default", e.key.c_str());
            EXPECT(id != kNoParam && sameBits(e.balanced, host.schema().spec(id).def), "%s: Balanced is the declared default", e.key.c_str());
            const ParamRange& r = host.schema().spec(id).range;
            EXPECT(e.relaxed >= r.min && e.relaxed <= r.max && e.strict >= r.min && e.strict <= r.max, "%s: presets in range", e.key.c_str());
        }
    }
    resetEngineSettings(host.schema());
}

// validation "config sync between frames", through the engine host: registry changes reach the Rust
// engine only through a sync between frames, bit for bit; a preset applied in the registry reaches it.
void testSettingsReachEngineBetweenFrames() {
    const auto frames = goldenFrames();
    shadow::EngineHost host;
    host.initialize();
    Settings& S = Settings::instance();
    registerEngineSettings(S, host.schema());
    resetEngineSettings(host.schema());
    SettingsSync sync;
    EngineConfig c;
    EXPECT(sync.sync(host.schemaPtr(), S, c), "the first sync hands over a snapshot");
    host.setConfig(c);
    EXPECT(!sync.sync(host.schemaPtr(), S, c), "nothing changed, nothing handed over");
    shadow::HostOptions o;
    o.restarts = 0;
    o.log = [](const std::string&, const std::string&) {};
    host.start(shadow::HostFiles{}, o, frames.front().timeMs);
    const ParamId mon = host.schema().find("general.monitoring");
    EXPECT(host.config().b(mon), "monitoring is on by default");
    S.find("general.monitoring")->set(0.0);
    EXPECT(host.config().b(mon), "a registry change does not reach the engine by itself");
    EXPECT(!configFromSettings(S, host.schemaPtr()).b(mon), "the registry's own view changes at once (what the UI shows)");
    EXPECT(sync.sync(host.schemaPtr(), S, c), "the next sync hands it over");
    host.setConfig(c);
    host.frame(frames[0]);
    std::uint64_t theirs = 0;
    EXPECT(host.rust().digest(VIGIL_RS_DIGEST_CONFIG, 0, theirs) && theirs == shadow::configDigest(host.config()) && !host.config().b(mon),
           "the Rust engine runs it from the next frame");
    Setting* reach = S.find("checks.reach.threshold");
    reach->set(3.35);   // snapped to the 0.05 step by the registry
    sync.sync(host.schemaPtr(), S, c);
    host.setConfig(c);
    host.frame(frames[1]);
    EXPECT(sameBits(host.config().value(host.schema().find("checks.reach.threshold")), reach->value) &&
               host.rust().digest(VIGIL_RS_DIGEST_CONFIG, 0, theirs) && theirs == shadow::configDigest(host.config()),
           "values arrive bit for bit (%.17g)", reach->value);
    for (const CheckPresets& k : checkPresets()) {
        if (k.id == "bhop") applyPreset(S, k, 2);
    }
    sync.sync(host.schemaPtr(), S, c);
    host.setConfig(c);
    host.frame(frames[2]);
    EXPECT(host.config().i(host.schema().find("checks.bhop.maxAirTicks")) == 9 && S.find("checks.bhop.preset")->i() == 2 &&
               host.rust().digest(VIGIL_RS_DIGEST_CONFIG, 0, theirs) && theirs == shadow::configDigest(host.config()),
           "a preset applied in the registry reaches the engine");
    // A snapshot of another declaration is never run as it is: the host keeps its own declaration.
    auto other = std::make_shared<ConfigSchema>();
    other->addBool("general.monitoring", "Monitoring", true, "");
    host.setConfig(EngineConfig(other));
    EXPECT(host.config().schema() == &host.schema() && host.config().size() == host.schema().size(), "a snapshot of another schema is not taken as is");
    shadow::EngineHost twin;
    twin.initialize();
    host.setConfig(twin.config());
    EXPECT(host.config().schema() == &host.schema() && configToJson(host.config()) == configToJson(twin.config()) && host.config().b(mon),
           "a twin host's snapshot (another schema object of the same declaration) is adopted");
    host.frame(frames[3]);
    EXPECT(host.status().state == shadow::EngineState::Running, "the engine ran every change (%s)", host.status().reason.c_str());
    host.shutdown();
    resetEngineSettings(host.schema());
}

// validation "config engines share nothing", through engine hosts: two hosts with different
// configurations, fed the same frames alternately, each reach exactly the state they reach alone; and
// running them never touches the settings registry.
void testEnginesShareNothing() {
    const auto frames = goldenFrames();
    shadow::EngineHost probe;
    probe.initialize();
    const EngineConfig strict = strictConfig(probe.schemaPtr());
    const std::uint64_t revision = Settings::instance().revision();
    shadow::EngineHost a, b;
    shadow::HostOptions o;
    o.restarts = 0;
    o.log = [](const std::string&, const std::string&) {};
    a.initialize();
    b.initialize();
    b.setConfig(strict);
    a.start(shadow::HostFiles{}, o, frames.front().timeMs);
    b.start(shadow::HostFiles{}, o, frames.front().timeMs);
    for (const WorldFrame& f : frames) {
        a.frame(f);
        b.frame(f);
    }
    const std::string da = a.rust().dump(), db = b.rust().dump();
    EXPECT(!da.empty() && da == runGolden(frames, nullptr), "the default engine is unaffected by its neighbour");
    EXPECT(!db.empty() && db == runGolden(frames, &strict), "the strict engine is unaffected by its neighbour");
    EXPECT(da != db, "the two configurations really differ");
    EXPECT(Settings::instance().revision() == revision, "running engines never touches the settings registry");
}

// validation "config documents", on the Rust engine's declaration: exact round trips (text and bits)
// and refusal of hostile input.
void testConfigDocuments() {
    shadow::EngineHost host;
    host.initialize();
    const auto schema = host.schemaPtr();
    EngineConfig odd(schema);
    for (std::size_t i = 0; i < schema->size(); ++i) {
        const ParamSpec& p = schema->params()[i];
        const ParamId id = static_cast<ParamId>(i);
        if (p.type == ParamType::Bool) odd.set(id, p.def != 0.0 ? 0.0 : 1.0);
        else if (p.type == ParamType::Float) odd.set(id, p.def + 0.1 + 1.0 / 3.0);   // digits that need 17 significant places
        else odd.set(id, p.def + 1.0);
    }
    int exact = 0;
    const EngineConfig configs[] = {host.config(), strictConfig(schema), odd};
    for (const EngineConfig& c : configs) {
        for (int indent : {2, -1}) {
            const std::string text = configToJson(c, indent);
            EngineConfig back;
            std::string error;
            ConfigReadReport report;
            const bool ok = configFromJson(text, schema, back, error, &report);
            if (ok && back == c && configToJson(back, indent) == text && report.unknown.empty() && report.missing.empty()) ++exact;
            else EXPECT(false, "round trip failed: %s", error.c_str());
        }
    }
    EXPECT(exact == 6, "defaults, strict and every-parameter-moved survive the document exactly (%d of 6)", exact);
    json::Value sj;
    EXPECT(json::parse(schemaToJson(*schema), sj) && sj.get("kind").asString() == "vigil-engine-schema" &&
               sj.get("parameters").size() == schema->size(),
           "the declaration is a well-formed document");

    const std::string head = R"({"kind":"vigil-engine-config","format":1,"values":)";
    const std::pair<const char*, std::string> refused[] = {
        {"malformed JSON", "{\"kind\":"},
        {"not an object", "[1,2]"},
        {"another kind", R"({"kind":"vigil-trace","format":1,"values":{}})"},
        {"no format", R"({"kind":"vigil-engine-config","values":{}})"},
        {"fractional format", R"({"kind":"vigil-engine-config","format":1.5,"values":{}})"},
        {"newer format", R"({"kind":"vigil-engine-config","format":2,"values":{}})"},
        {"no values", R"({"kind":"vigil-engine-config","format":1})"},
        {"values not an object", head + "[]}"},
        {"number for a switch", head + R"({"general.monitoring":1}})"},
        {"switch for a number", head + R"({"checks.reach.threshold":true}})"},
        {"fraction for a whole number", head + R"({"exempt.knockbackTicks":2.5}})"},
        {"text for a number", head + R"({"checks.reach.threshold":"3.3"}})"},
        {"infinite number", head + R"({"checks.reach.threshold":1e999}})"},
        {"oversized document", head + "{\"pad\":\"" + std::string(kEngineConfigMaxBytes, 'x') + "\"}}"},
    };
    int refusedCleanly = 0;
    for (const auto& c : refused) {
        EngineConfig out = odd;
        std::string error;
        if (!configFromJson(c.second, schema, out, error) && !error.empty() && out == odd) ++refusedCleanly;
        else EXPECT(false, "%s: not refused cleanly", c.first);
    }
    EXPECT(refusedCleanly == static_cast<int>(std::size(refused)), "hostile documents are refused, leaving the target untouched (%d)",
           refusedCleanly);
    EngineConfig tolerant;
    std::string error;
    ConfigReadReport report;
    EXPECT(configFromJson(head + R"({"future.parameter":1,"checks.reach.threshold":3.5}})", schema, tolerant, error, &report),
           "a document from another version is read (%s)", error.c_str());
    EXPECT(report.unknown.size() == 1 && report.unknown[0] == "future.parameter" && report.missing.size() == schema->size() - 1,
           "unknown and missing keys are reported");
    EXPECT(tolerant.value(schema->find("checks.reach.threshold")) == 3.5 &&
               tolerant.value(schema->find("checks.speed.limit")) == schema->spec(schema->find("checks.speed.limit")).def,
           "given values are taken, the rest are defaults");
    // The documents the host hands the Rust engine are the ones it runs.
    shadow::HostOptions o;
    o.restarts = 0;
    o.log = [](const std::string&, const std::string&) {};
    host.setConfig(odd);
    host.start(shadow::HostFiles{}, o, 0.0);
    std::uint64_t theirs = 0;
    EXPECT(host.running() && host.rust().digest(VIGIL_RS_DIGEST_CONFIG, 0, theirs) && theirs == shadow::configDigest(odd),
           "the Rust engine runs every-parameter-moved exactly");
}

// ── Traces (detection/trace) ─────────────────────────────────────────────────────────────────

// validation "trace round trip" and the committed golden trace: frames survive the format exactly, a
// replayed trace reproduces the session through the Rust engine, hostile lines are refused, and the
// committed trace is the scenario as written (tests/scenarios.h).
void testTraces() {
    const auto frames = goldenFrames();
    EXPECT(frames.size() == 600, "the golden trace reads (%zu frames)", frames.size());
    TraceHeader h;
    h.vigil = "test";
    std::string error;
    TraceHeader hb;
    EXPECT(parseTraceHeader(traceHeaderLine(h), hb, error) && hb.vigil == "test", "header (%s)", error.c_str());
    std::vector<WorldFrame> back;
    for (const auto& f : frames) {
        WorldFrame g;
        if (!parseTraceFrame(traceFrameLine(f), g, error)) { EXPECT(false, "frame parse: %s", error.c_str()); return; }
        back.push_back(std::move(g));
    }
    bool exact = back.size() == frames.size();
    for (std::size_t i = 0; exact && i < frames.size(); ++i) {
        exact = traceFrameLine(frames[i]) == traceFrameLine(back[i]) && frames[i].players.size() == back[i].players.size();
        for (std::size_t k = 0; exact && k < frames[i].players.size(); ++k) {
            const auto& p = frames[i].players[k];
            const auto& q = back[i].players[k];
            exact = p.pos.x == q.pos.x && p.pos.y == q.pos.y && p.pos.z == q.pos.z && p.yaw == q.yaw && p.onGround == q.onGround &&
                    p.uuid == q.uuid && p.potions.speed == q.potions.speed && p.tabListed == q.tabListed && p.pingMs == q.pingMs;
        }
    }
    EXPECT(exact, "frames survive the trace format exactly");
    const std::string a = runGolden(frames, nullptr), b = runGolden(back, nullptr);
    EXPECT(!a.empty() && a == b, "a replayed trace reproduces the session in the Rust engine");
    WorldFrame bad;
    EXPECT(!parseTraceFrame("{\"pl\":[{\"e\":1}]}", bad, error), "a player without a position is refused");
    EXPECT(!parseTraceHeader("{\"kind\":\"vigil-trace\",\"format\":99}", hb, error), "a newer trace format is refused");
    const auto now = vigil::test::goldenArena();
    EXPECT(now.size() == frames.size() && (frames.empty() || traceFrameLine(now.back()) == traceFrameLine(frames.back())),
           "the committed trace matches tests/scenarios.h");
}

// The trace recorder (Status → Diagnostics → Record a trace) writes what readTrace reads back.
void testTraceWriter() {
    const auto frames = goldenFrames();
    const fs::path dir = tempPath("vigil-host-trace-writer");
    std::error_code ec;
    fs::remove_all(dir, ec);
    fs::create_directories(dir, ec);
    TraceHeader h;
    h.vigil = "test";
    h.build = "host_tests";
    TraceWriter w;
    const std::string path = (dir / "t.vtrace").string();
    EXPECT(w.start(path, h), "the recorder starts");
    for (std::size_t i = 0; i < 50 && i < frames.size(); ++i) w.write(frames[i]);
    w.stop();
    TraceHeader rh;
    std::vector<WorldFrame> rf;
    std::string error;
    EXPECT(readTrace(path, rh, rf, error) && rf.size() == 50 && rh.build == "host_tests", "it reads back (%s, %zu frames)", error.c_str(), rf.size());
    bool same = rf.size() == 50;
    for (std::size_t i = 0; same && i < rf.size(); ++i) same = traceFrameLine(rf[i]) == traceFrameLine(frames[i]);
    EXPECT(same, "frame for frame");
    fs::remove_all(dir, ec);
}

// P9 (P9_PLAN.md §4.2, the tape's file channel): every file the runtime writes is reported once, with the
// bytes it now holds (replace) or gained (append), so the recorded size and digest are the file's.
struct FileEvent {
    vigil::files::Write kind;
    std::string path;
    std::string data;
};
std::vector<FileEvent> g_fileEvents;

void testFileEvents() {
    g_fileEvents.clear();
    vigil::files::setObserver([](vigil::files::Write kind, const std::string& path, const char* data, std::size_t len) {
        g_fileEvents.push_back({kind, path, std::string(data, len)});
    });
    const fs::path dir = tempPath("vigil-host-file-events");
    std::error_code ec;
    fs::remove_all(dir, ec);

    Settings& S = Settings::instance();
    const std::string cfg = (dir / "config.json").string();
    S.setPath(cfg);
    EXPECT(S.save(), "settings save");
    EXPECT(g_fileEvents.size() == 1 && g_fileEvents[0].kind == vigil::files::Write::Replace && g_fileEvents[0].path == cfg &&
               g_fileEvents[0].data == readAll(cfg),
           "config.json: one replace with the file's bytes");
    S.setPath("");

    const auto frames = goldenFrames();
    TraceWriter w;
    const std::string trace = (dir / "t.vtrace").string();
    TraceHeader h;
    h.build = "host_tests";
    g_fileEvents.clear();
    EXPECT(w.start(trace, h), "the recorder starts");
    for (std::size_t i = 0; i < 5 && i < frames.size(); ++i) w.write(frames[i]);
    w.stop();
    std::string rebuilt;
    bool kinds = !g_fileEvents.empty() && g_fileEvents[0].kind == vigil::files::Write::Replace;
    for (std::size_t i = 0; i < g_fileEvents.size(); ++i) {
        rebuilt += g_fileEvents[i].data;
        if (i > 0) kinds = kinds && g_fileEvents[i].kind == vigil::files::Write::Append && g_fileEvents[i].path == trace;
    }
    EXPECT(g_fileEvents.size() == 6 && kinds, "a trace: its header replaced, then one append per frame (%zu events)",
           g_fileEvents.size());
    EXPECT(rebuilt == readAll(trace), "the reported bytes are the file's");
    EXPECT(vigil::files::digest("a", 1) == 0xaf63dc4c8601ec8cull && vigil::files::digest("", 0) == 0xcbf29ce484222325ull,
           "FNV-1a 64");

    vigil::files::setObserver(nullptr);
    fs::remove_all(dir, ec);
}

}  // namespace

int main(int argc, char** argv) {
    log::init("");
    static const vigil::test::Test tests[] = {
        {"settings registry", testJsonAndSettings},
        {"settings keep unknown keys", testSettingsKeepUnknownKeys},
        {"diagnostics switches at load", testDiagnosticsSwitches},
        {"json number round trip", testJsonRoundTrip},
        {"the declaration is the Rust engine's", testDeclaration},
        {"presets keep defaults", testPresetsKeepDefaults},
        {"config sync between frames", testSettingsReachEngineBetweenFrames},
        {"engine host leaves the registry alone", testEnginesShareNothing},
        {"config documents", testConfigDocuments},
        {"traces", testTraces},
        {"trace recorder", testTraceWriter},
        {"files written are reported", testFileEvents},
    };
    return vigil::test::runSuite(argc, argv, tests, "host");
}
