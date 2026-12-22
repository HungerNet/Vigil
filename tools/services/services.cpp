// VigilServices — the offline harness of the services (RUST_PLAN.md P6, P7A; P7A_COMPLETION_PLAN.md).
//
// Since the P7A completion the utilities and identity tools are only Rust; what the C++ services did
// on the generated sessions is frozen in tests/fixtures/services-reference.
//
//   VigilServices --write-fixtures <dir>     writes settings.json (the settings the C++ side registers)
//   VigilServices --fixtures <dir>           settings.json is what this build registers; the uuid lines of
//                                            parsers.txt hold for the UI's helpers; nick-pool.txt is whole
//   VigilServices --reference <dir> [--count N] [--seed S] [--work <dir>]
//         N generated sessions the way Vigil.dll runs the services — the utilities through the clients
//         and the driver, the identity tools through the façade and the threaded Rust service with a
//         scripted transport — against the C++ services' frozen results: every utility session's
//         events and results, every quiescent identity session's events and results (one counting
//         clock); every free-running identity session replays to its results, every view checked, the
//         transport's requests = the sections' URLs; the activity log equals its Rust twin
//   VigilServices --replay <script> <expected>   a script through the Rust services behind the ABI (the
//                                            DLL's handle), session by session: every result identical
//   VigilServices --all [--count N] [--work <dir>] --fixtures <dir> --reference <dir>
//   VigilServices --plans [--count N] [--seed S] [--part K --parts P]   the --reference sessions as C++ runs
//         them (or every P-th from K: they are independent), on stdout: a header per session, then each event
//         and its result, for the Rust runtime's own clients and driver (vigil-runtime-harness services,
//         P9_PLAN.md §4.5)
//   VigilServices --bench [--count N]        the driver's cost per pump
//
// Exit 0: everything equal; 1: a difference (the first one is printed); 2: usage or I/O.

#include "../../src/core/json.h"
#include "../../src/core/settings.h"
#include "../../src/identity/identity.h"
#include "../../src/shadow/rust_services.h"
#include "../../src/shadow/services_driver.h"
#include "../../src/utilities/utilities.h"
#include "../../tests/services_generator.h"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <map>
#include <sstream>
#include <string>
#include <vector>

#include <fcntl.h>
#include <io.h>

using namespace vigil;
using vigil::shadow::tokBool;
using vigil::shadow::tokBytes;

namespace {

std::string readFile(const std::filesystem::path& p) {
    std::ifstream in(p, std::ios::binary);
    std::ostringstream ss;
    ss << in.rdbuf();
    return ss.str();
}

bool writeFile(const std::filesystem::path& p, const std::string& s) {
    std::ofstream out(p, std::ios::binary | std::ios::trunc);
    out << s;
    return static_cast<bool>(out);
}

std::string stripCr(std::string s) {
    s.erase(std::remove(s.begin(), s.end(), '\r'), s.end());
    return s;
}

std::vector<std::string> splitLines(const std::string& text) {
    std::vector<std::string> out;
    std::size_t a = 0;
    while (a < text.size()) {
        std::size_t b = text.find('\n', a);
        if (b == std::string::npos) b = text.size();
        out.push_back(text.substr(a, b - a));
        a = b + 1;
    }
    return out;
}

std::string opOf(const std::string& line) { return line.substr(0, line.find(' ')); }

// ── Fixtures ─────────────────────────────────────────────────────────────────────────────────

std::string settingsFixture() {
    utilities::registerSettings();
    identity::registerSettings();
    json::Value list = json::Value::array();
    for (const auto& sp : Settings::instance().all()) {
        const Setting& s = *sp;
        if (s.key.rfind("utilities.", 0) != 0 && s.key.rfind("identity.", 0) != 0) continue;
        json::Value o = json::Value::object();
        o["key"] = json::Value(s.key);
        o["label"] = json::Value(s.label);
        const char* type = s.type == SettingType::Bool ? "bool" : s.type == SettingType::Int ? "int" : s.type == SettingType::Key ? "key"
                         : s.type == SettingType::Text ? "text" : "other";
        o["type"] = json::Value(type);
        o["default"] = s.type == SettingType::Text ? json::Value(s.textDef) : json::Value(s.def);
        o["min"] = json::Value(s.range.min);
        o["max"] = json::Value(s.range.max);
        o["step"] = json::Value(s.range.step);
        o["decimals"] = json::Value(s.range.decimals);
        o["unit"] = json::Value(std::string(s.range.unit ? s.range.unit : ""));
        o["tooltip"] = json::Value(s.tooltip);
        o["group"] = json::Value(s.group);
        o["advanced"] = json::Value(s.advanced);
        list.push(o);
    }
    json::Value root = json::Value::object();
    root["kind"] = json::Value("vigil-services-settings");
    root["format"] = json::Value(1);
    root["settings"] = list;
    return json::write(root, 2) + "\n";
}

std::string unhex(const std::string& h) {
    if (h == "-") return {};
    std::string out;
    auto v = [](char c) { return c >= 'a' ? c - 'a' + 10 : c >= 'A' ? c - 'A' + 10 : c - '0'; };
    for (std::size_t i = 0; i + 1 < h.size(); i += 2) out.push_back(static_cast<char>(v(h[i]) << 4 | v(h[i + 1])));
    return out;
}

int checkFixtures(const std::filesystem::path& dir) {
    int bad = 0;
    // settings.json: what the C++ side still registers.
    const std::string settings = settingsFixture();
    if (!std::filesystem::exists(dir / "settings.json")) {
        std::printf("FIXTURE MISSING %s\n", (dir / "settings.json").string().c_str());
        ++bad;
    } else if (stripCr(readFile(dir / "settings.json")) != settings) {
        std::printf("FIXTURE DIFFERS settings.json: the committed file is not what this build registers (VigilServices --write-fixtures)\n");
        ++bad;
    } else {
        std::printf("fixture settings.json: identical (%zu bytes)\n", settings.size());
    }
    // parsers.txt (frozen: the C++ text functions' results, P7A completion): the uuid lines hold for
    // the UI's helpers, which stay C++ until P7C.
    const std::vector<std::string> parsers = splitLines(stripCr(readFile(dir / "parsers.txt")));
    std::size_t uuids = 0, other = 0;
    for (const auto& l : parsers) {
        if (l.empty() || l[0] == '#') continue;
        if (l.rfind("uuid ", 0) != 0) {
            ++other;
            continue;
        }
        std::istringstream ss(l);
        std::string op, in, norm, ver;
        ss >> op >> in >> norm >> ver;
        const std::string u = unhex(in);
        if (tokBytes(identity::normalizeUuid(u)) != norm || std::to_string(identity::uuidVersion(u)) != ver) {
            if (bad++ < 5) std::printf("FIXTURE DIFFERS parsers.txt: %s\n", l.c_str());
        }
        ++uuids;
    }
    if (uuids < 200 || other < 3000) {
        std::printf("FIXTURE parsers.txt: only %zu uuid and %zu other lines\n", uuids, other);
        ++bad;
    } else {
        std::printf("fixture parsers.txt: %zu uuid lines hold for the UI's helpers (%zu more lines, read by the Rust tests)\n", uuids, other);
    }
    // nick-pool.txt (frozen): whole.
    const std::vector<std::string> pool = splitLines(stripCr(readFile(dir / "nick-pool.txt")));
    if (pool.empty() || pool[0] != "count " + std::to_string(pool.size() - 1) || pool.size() < 200) {
        std::printf("FIXTURE nick-pool.txt: not a whole pool (%zu lines)\n", pool.size());
        ++bad;
    } else {
        std::printf("fixture nick-pool.txt: %zu hashes (read by the Rust tests)\n", pool.size() - 1);
    }
    return bad ? 1 : 0;
}

// ── The frozen reference ─────────────────────────────────────────────────────────────────────

// FNV-1a 64 over each line followed by "\n" (tools/ci/services_reference.py).
std::uint64_t fnv64(const test::Lines& lines, bool results) {
    std::uint64_t h = 0xCBF29CE484222325ull;
    for (const auto& [e, r] : lines) {
        for (unsigned char c : results ? r : e) {
            h ^= c;
            h *= 0x100000001B3ull;
        }
        h ^= '\n';
        h *= 0x100000001B3ull;
    }
    return h;
}

std::string digestLine(char kind, int session, const test::Lines& lines) {
    char buf[96];
    std::snprintf(buf, sizeof buf, "%c %d %zu %016llx %016llx", kind, session, lines.size(), static_cast<unsigned long long>(fnv64(lines, false)),
                  static_cast<unsigned long long>(fnv64(lines, true)));
    return buf;
}

struct Totals {
    std::uint64_t sessions = 0, utilityCalls = 0, quiescent = 0, quiescentLines = 0, freeRunning = 0, sections = 0, viewChecks = 0;
    std::uint64_t requests = 0, mojang = 0, bordic = 0, activity = 0, differences = 0, stuck = 0;
};

void writeStream(const std::filesystem::path& dir, const std::string& name, int session, const test::Lines& lines) {
    std::string script = "session " + std::to_string(session) + "\n", expected = script;
    for (const auto& [e, r] : lines) {
        script += e + "\n";
        expected += r + "\n";
    }
    writeFile(dir / (name + ".script.txt"), script);
    writeFile(dir / (name + ".expected.txt"), expected);
}

// The identity requests a tapped stream's id.begin results name, in order.
std::vector<std::string> sectionUrls(const test::Lines& lines) {
    std::vector<std::string> out;
    for (const auto& [e, r] : lines) {
        if (r.rfind("id.begin ", 0) != 0) continue;
        std::istringstream ss(r);
        std::string op, url;
        ss >> op >> url;
        out.push_back(unhex(url));
    }
    return out;
}

// The utilities session i: the generated calls through the clients and the driver, as UtilitiesRuntime makes
// them (and the activity log's calls). False: the Rust services could not start.
bool utilitiesLines(std::uint64_t seed, int i, test::Lines& calls, test::Lines& activity, shadow::ServicesDriverStatus& st) {
    test::Rng r(seed * 1000003ull + static_cast<std::uint64_t>(i));
    auto facade = ServicesAccess::makeFacade();
    shadow::ServicesDriver d;
    if (!d.start(facade.get(), shadow::IdentityHooks{})) {
        std::fprintf(stderr, "session %d: the Rust services could not start: %s\n", i, d.status().reason.c_str());
        return false;
    }
    test::Recording rec(d);
    test::ActivityProbe act;
    test::utilitiesSession(r, rec, 150 + static_cast<int>(test::pick(r, 300)), act);
    d.flush();
    st = d.status();
    d.shutdown();
    calls = std::move(rec.lines);
    activity = std::move(act.lines);
    return true;
}

// The identity session i (an even one is quiescent): the façade driven by the threaded Rust service with the
// scripted transport. False: the worker never went idle, or the services did not keep running.
bool identityLines(std::uint64_t seed, int i, test::Lines& lines, test::FetchLog& log, shadow::ServicesDriverStatus& st, bool& viewExact,
                   std::string& why) {
    const bool quiescent = i % 2 == 0;
    test::Rng r(seed * 7919ull + static_cast<std::uint64_t>(i));
    test::SessionOptions o;
    o.countingClock = quiescent;
    o.status = &st;
    o.viewExact = &viewExact;
    return test::identitySession(r, lines, log, seed + static_cast<std::uint64_t>(i), 20 + static_cast<int>(test::pick(r, 60)), quiescent, &why, o);
}

int plans(int count, std::uint64_t seed, int part, int parts) {
    // "u <session> <lines>" or "i <session> <lines>" (an even i: quiescent), then "<event>\t<result>" lines.
    auto put = [](char kind, int i, const test::Lines& lines) {
        std::string s = std::string(1, kind) + " " + std::to_string(i) + " " + std::to_string(lines.size()) + "\n";
        for (const auto& [e, r] : lines) s += e + "\t" + r + "\n";
        return std::fwrite(s.data(), 1, s.size(), stdout) == s.size();
    };
    for (int i = part; i < count; i += parts) {
        test::Lines calls, activity, lines;
        test::FetchLog log;
        shadow::ServicesDriverStatus st;
        bool viewExact = false;
        std::string why;
        if (!utilitiesLines(seed, i, calls, activity, st)) return 2;
        if (!identityLines(seed, i, lines, log, st, viewExact, why)) {
            std::fprintf(stderr, "session %d: %s\n", i, why.c_str());
            return 1;
        }
        if (!put('u', i, calls) || !put('i', i, lines)) return 2;
    }
    return std::fflush(stdout) == 0 ? 0 : 2;
}

int reference(const std::filesystem::path& refDir, const std::filesystem::path& work, int count, std::uint64_t seed, Totals& t) {
    // The frozen lines: u <session> … and i <session> ….
    std::filesystem::path file;
    for (const auto& e : std::filesystem::directory_iterator(refDir)) {
        const std::string n = e.path().filename().string();
        if (n.rfind("sessions-", 0) == 0 && n.size() > 4 && n.substr(n.size() - 4) == ".txt") file = e.path();
    }
    if (file.empty()) {
        std::printf("no sessions-*.txt in %s\n", refDir.string().c_str());
        return 2;
    }
    std::map<std::string, std::string> frozen;   // "u 12" -> the whole line
    for (const auto& l : splitLines(stripCr(readFile(file)))) {
        if (l.empty() || l[0] == '#') continue;
        const std::size_t a = l.find(' '), b = l.find(' ', a + 1);
        frozen[l.substr(0, b)] = l;
    }
    std::filesystem::create_directories(work);
    shadow::RustServices runner;   // the activity log's twin and the identity streams' replay, through the ABI
    if (!runner.create()) {
        std::printf("the Rust services could not start: %s\n", runner.failure().c_str());
        return 2;
    }
    auto fail = [&](int i, const std::string& what) {
        if (t.differences++ == 0) std::printf("DIFFERENCE in session %d: %s\n", i, what.c_str());
    };
    auto compare = [&](char kind, int i, const test::Lines& lines) {
        const std::string key = std::string(1, kind) + " " + std::to_string(i);
        auto it = frozen.find(key);
        if (it == frozen.end()) {
            fail(i, "no frozen line " + key + " (the reference has fewer sessions)");
            return;
        }
        const std::string got = digestLine(kind, i, lines);
        if (got != it->second) {
            const std::string name = std::string(kind == 'u' ? "regenerated-u-" : "regenerated-i-") + std::to_string(i);
            writeStream(work, name, i, lines);
            fail(i, "the C++ services' frozen run was\n  " + it->second + "\nthis build gives\n  " + got + "\n(" + (work / name).string() +
                        ".*.txt; tools/ci/services_reference.py diff names the first differing line)");
        }
    };
    // The replay of a stream through the script runner reproduces its results.
    auto replays = [&](int i, const test::Lines& lines, const char* what) {
        std::string chunk = "session " + std::to_string(i) + "\n", want = chunk, got;
        for (const auto& [e, r] : lines) {
            chunk += e + "\n";
            want += r + "\n";
        }
        if (!runner.run(chunk, got)) {
            fail(i, std::string(what) + ": " + runner.failure());
        } else if (got != want) {
            fail(i, std::string(what) + ": the script runner does not reproduce the results");
        }
    };
    for (int i = 0; i < count; ++i) {
        // Utilities.
        {
            test::Lines calls, activity;
            shadow::ServicesDriverStatus st;
            if (!utilitiesLines(seed, i, calls, activity, st)) return 2;
            if (st.state != shadow::ServicesDriverStatus::Running) fail(i, "utilities: the Rust services did not keep running: " + st.reason);
            t.utilityCalls += calls.size();
            compare('u', i, calls);
            // The activity log (C++ until P7C) and its Rust twin.
            replays(i, activity, "the activity log");
            t.activity += activity.size();
        }
        // Identity.
        const bool quiescent = i % 2 == 0;
        test::Lines lines;
        test::FetchLog log;
        shadow::ServicesDriverStatus st;
        bool viewExact = false;
        std::string why;
        if (!identityLines(seed, i, lines, log, st, viewExact, why)) {
            std::printf("session %d: %s\n", i, why.c_str());
            ++t.stuck;
        }
        t.sections += st.sections;
        t.viewChecks += st.viewChecks;
        if (st.viewChecks != st.sections) fail(i, "a section's view was not applied and checked");
        if (!viewExact) fail(i, "the façade's view is not the Rust state at the end");
        if (quiescent) {
            compare('i', i, lines);
            ++t.quiescent;
            t.quiescentLines += lines.size();
        } else {
            ++t.freeRunning;
        }
        replays(i, lines, "the identity stream");
        if (sectionUrls(lines) != log.urls) fail(i, "the transport's requests are not the sections' URLs");
        for (const auto& u : log.urls) {
            if (u.find("sessionserver") != std::string::npos) ++t.mojang;
            else ++t.bordic;
        }
        t.requests += log.urls.size();
        ++t.sessions;
    }
    return t.differences || t.stuck ? 1 : 0;
}

void printTotals(const Totals& t) {
    std::printf("sessions %llu; utilities: %llu calls through the clients and the driver; activity log: %llu calls; identity: %llu quiescent "
                "(%llu lines) and %llu free-running sessions, %llu sections, %llu views checked; requests %llu (Mojang %llu, Bordic %llu); "
                "differences %llu, stuck workers %llu\n",
                static_cast<unsigned long long>(t.sessions), static_cast<unsigned long long>(t.utilityCalls),
                static_cast<unsigned long long>(t.activity), static_cast<unsigned long long>(t.quiescent),
                static_cast<unsigned long long>(t.quiescentLines), static_cast<unsigned long long>(t.freeRunning),
                static_cast<unsigned long long>(t.sections), static_cast<unsigned long long>(t.viewChecks),
                static_cast<unsigned long long>(t.requests), static_cast<unsigned long long>(t.mojang), static_cast<unsigned long long>(t.bordic),
                static_cast<unsigned long long>(t.differences), static_cast<unsigned long long>(t.stuck));
}

// ── Replay ───────────────────────────────────────────────────────────────────────────────────

int replay(const std::filesystem::path& scriptPath, const std::filesystem::path& expectedPath) {
    std::vector<std::string> events, results;
    for (const auto& l : splitLines(stripCr(readFile(scriptPath)))) {
        if (!l.empty() && l[0] != '#') events.push_back(l);
    }
    for (const auto& l : splitLines(stripCr(readFile(expectedPath)))) results.push_back(l);
    if (events.empty() || events.size() != results.size()) {
        std::printf("REPLAY: %zu events, %zu results\n", events.size(), results.size());
        return 2;
    }
    shadow::RustServices rust;
    if (!rust.create()) {
        std::printf("the Rust services could not start: %s\n", rust.failure().c_str());
        return 2;
    }
    std::size_t sessions = 0;
    for (std::size_t a = 0; a < events.size();) {
        std::size_t b = a + 1;
        while (b < events.size() && events[b].rfind("session ", 0) != 0) ++b;
        std::string chunk, want, got;
        for (std::size_t k = a; k < b; ++k) {
            chunk += events[k] + "\n";
            want += results[k] + "\n";
        }
        if (!rust.run(chunk, got)) {
            std::printf("REPLAY: %s refused: %s\n", events[a].c_str(), rust.failure().c_str());
            return 1;
        }
        if (got != want) {
            const std::vector<std::string> g = splitLines(got);
            for (std::size_t k = a; k < b; ++k) {
                const std::string& line = k - a < g.size() ? g[k - a] : std::string("(none)");
                if (line != results[k]) {
                    std::printf("DIFFERENCE in %s, event %zu:\n  event %s\n  C++   %s\n  Rust  %s\n", events[a].c_str(), k - a,
                                shadow::maskSecrets(events[k]).substr(0, 300).c_str(), results[k].substr(0, 300).c_str(), line.substr(0, 300).c_str());
                    break;
                }
            }
            return 1;
        }
        ++sessions;
        a = b;
    }
    std::printf("REPLAY: %zu sessions, %zu events: every result identical through the ABI\n", sessions, events.size());
    return 0;
}

// ── Bench ────────────────────────────────────────────────────────────────────────────────────

// The driver's cost per pump (the DLL's pump: about seven utility calls answered by Rust, the identity
// sections and their views).
int bench(int count) {
    auto facade = ServicesAccess::makeFacade();
    shadow::ServicesDriver d;
    shadow::IdentityHooks hooks;
    hooks.pauseMs = 0;
    hooks.config = [] { return identity::Config{}; };
    if (!d.start(facade.get(), std::move(hooks))) return 2;
    std::vector<double> costs;
    test::Rng r(99);
    shadow::AutoWhoClient who;
    shadow::PartyChatClient party;
    shadow::QueueClient queue;
    who.setCaller(&d);
    party.setCaller(&d);
    queue.setCaller(&d);
    double t = 1000.0;
    for (int i = 0; i < count; ++i) {
        for (int p = 0; p < 200; ++p) {
            t += 50.0;
            const auto t0 = std::chrono::steady_clock::now();
            if (test::chance(r, 0.1)) who.onChat(test::chatLine(r), t, 400.0);
            if (test::chance(r, 0.1)) party.onChat(test::partyLine(r), t);
            if (test::chance(r, 0.1)) queue.onSpawn(static_cast<int>(4000 + test::pick(r, 50)), t);
            if (test::chance(r, 0.05)) facade->onChatLine(test::chatLine(r));
            who.setEnabled(true);
            who.due(t);
            party.poll(t);
            queue.setActive(true, t);
            const int maxParty = shadow::maxPartySizeFromMode(&d, "Doubles");
            if (queue.active()) {
                if (maxParty != queue.maxPartySize()) queue.setMaxPartySize(maxParty, t);
                queue.poll(t);
            }
            facade->takeAnnouncements();
            d.flush();
            costs.push_back(std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - t0).count());
        }
    }
    const auto st = d.status();
    d.shutdown();
    std::sort(costs.begin(), costs.end());
    double sum = 0.0;
    for (double c : costs) sum += c;
    std::printf("services driver: %zu pumps, %llu Rust calls, %llu identity sections; pump avg %.1f us, p50 %.1f us, p99 %.1f us, max %.1f us\n",
                costs.size(), static_cast<unsigned long long>(st.calls), static_cast<unsigned long long>(st.sections),
                sum / static_cast<double>(costs.size()), costs[costs.size() / 2], costs[costs.size() * 99 / 100], costs.back());
    return st.state == shadow::ServicesDriverStatus::Running ? 0 : 1;
}

}  // namespace

int main(int argc, char** argv) {
    std::vector<std::string> a(argv + 1, argv + argc);
    auto opt = [&](const char* name, const std::string& fallback) {
        for (std::size_t i = 0; i + 1 < a.size(); ++i) if (a[i] == name) return a[i + 1];
        return fallback;
    };
    auto has = [&](const char* name) { return std::find(a.begin(), a.end(), name) != a.end(); };
    const int count = std::stoi(opt("--count", "200"));
    const std::uint64_t seed = std::stoull(opt("--seed", "20261130"));
    if (has("--write-fixtures")) {
        const std::filesystem::path dir = opt("--write-fixtures", "");
        std::filesystem::create_directories(dir);
        const std::string s = settingsFixture();
        if (!writeFile(dir / "settings.json", s)) return 2;
        std::printf("wrote %s (%zu bytes)\n", (dir / "settings.json").string().c_str(), s.size());
        return 0;
    }
    if (has("--bench")) return bench(count);
    if (has("--plans")) {
        _setmode(_fileno(stdout), _O_BINARY);
        return plans(count, seed, std::stoi(opt("--part", "0")), std::max(1, std::stoi(opt("--parts", "1"))));
    }
    if (has("--replay")) {
        for (std::size_t i = 0; i + 2 < a.size(); ++i) {
            if (a[i] == "--replay") return replay(a[i + 1], a[i + 2]);
        }
        std::printf("usage: VigilServices --replay <script> <expected>\n");
        return 2;
    }
    if (has("--reference") || has("--all")) {
        int rc = 0;
        if (has("--all")) {
            if (opt("--fixtures", "").empty() || opt("--reference", "").empty()) {
                std::printf("usage: VigilServices --all --fixtures <dir> --reference <dir> [--count N] [--work dir]\n");
                return 2;
            }
            rc |= checkFixtures(opt("--fixtures", ""));
        }
        Totals t;
        const int g = reference(opt("--reference", ""), opt("--work", "services-work"), count, seed, t);
        printTotals(t);
        if (g == 2) return 2;
        rc |= g;
        std::printf(rc == 0 ? "SERVICES: the Rust services, as Vigil.dll runs them, reproduce the C++ services' frozen results on every session\n"
                            : "SERVICES: DIFFERENT\n");
        return rc ? 1 : 0;
    }
    if (has("--fixtures")) return checkFixtures(opt("--fixtures", ""));
    std::printf("usage: VigilServices --write-fixtures <dir> | --fixtures <dir> | --reference <dir> [--count N] [--seed S] [--work dir] | "
                "--replay <script> <expected> | --all --fixtures <dir> --reference <dir> [--count N] [--work dir] | --plans [--count N] [--seed S] [--part K --parts P] | "
                "--bench [--count N]\n");
    return 2;
}
