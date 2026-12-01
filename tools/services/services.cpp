// VigilServices — the offline harness of the services shadow (RUST_PLAN.md P6, P6_PLAN.md V2-V5, V10).
//
//   VigilServices --write-fixtures <dir>              writes tests/fixtures/services from this build
//   VigilServices --fixtures <dir>                    the committed fixtures are what this build writes
//   VigilServices --generate <dir> [--count N] [--seed S]
//         N generated sessions through the C++ services (tests/services_generator.h): writes
//         script.txt (the events), expected.txt (the C++ results), requests.txt (every URL the C++
//         identity service requested, per session), and runs every session through the Rust
//         services behind the ABI, as the DLL's shadow does: every result must be equal
//   VigilServices --all [--count N] [--work <dir>] [--fixtures <dir>]     the fixtures and --generate
//   VigilServices --bench [--count N]                 the shadow's cost per pump (budget: 0.1 ms avg)
//   VigilServices --switch <dir> [--count N] [--seed S]
//         RUST_PLAN P7A, the services switch (P7_PLAN.md V1-V4): N generated sessions with the Rust
//         services driving through the ABI as the DLL runs them — the utilities answered call by
//         call, the identity service through ABI 4 with the scripted fetcher as its transport — and
//         the C++ standby beside them: every result compared, every view checked; each quiescent
//         identity session also run C++-driven with the same counting clock: both runs identical
//         line for line, request for request; the Rust tap's events reproduce its results through the
//         script runner. Writes switch-script.txt, switch-expected.txt, switch-requests.txt (key masked)
//   VigilServices --switch-bench [--count N]          the driver's cost per pump
//
// Exit 0: everything equal; 1: a difference (the first one is printed); 2: usage or I/O.

#include "../../src/core/json.h"
#include "../../src/core/settings.h"
#include "../../src/identity/identity.h"
#include "../../src/shadow/rust_services.h"
#include "../../src/shadow/services_driver.h"
#include "../../src/shadow/services_shadow.h"
#include "../../src/utilities/utilities.h"
#include "../../tests/services_generator.h"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <map>
#include <regex>
#include <sstream>
#include <string>
#include <vector>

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

// ── Fixtures ─────────────────────────────────────────────────────────────────────────────────

std::string orSame(const std::string& in, const std::string& out) { return out == in ? std::string("=") : tokBytes(out); }

// One line per chat input: every text function of the services on it (P6_PLAN.md §3.5).
std::string chatFixtureLine(const std::string& in) {
    std::string s = "chat " + tokBytes(in);
    s += " " + orSame(in, utilities::stripFormatting(in));
    s += " " + orSame(in, utilities::trim(in));
    s += " " + tokBool(utilities::matchesWhoTrigger(in));
    std::string name;
    const bool j = utilities::PartyChatDetector::parseJoin(in, name);
    s += " " + tokBool(j) + " " + (j ? tokBytes(name) : std::string("-"));
    const bool q = utilities::PartyChatDetector::parseQuit(in, name);
    s += " " + tokBool(q) + " " + (q ? tokBytes(name) : std::string("-"));
    std::string who, number;
    try {
        const bool f = identity::parseFinalKill(in, who, number);
        s += " " + tokBool(f) + " " + (f ? tokBytes(who) + " " + tokBytes(number) : std::string("- -"));
    } catch (const std::regex_error&) {
        s += " ! - -";
    }
    try {
        const bool b = identity::parseBedBreak(in, who, number);
        s += " " + tokBool(b) + " " + (b ? tokBytes(who) + " " + tokBytes(number) : std::string("- -"));
    } catch (const std::regex_error&) {
        s += " ! - -";   // MSVC's error_complexity (P6_PLAN.md A10): the documented divergence
    }
    s += " " + tokBool(utilities::isQuickBuyMenu(in));
    s += " " + std::to_string(utilities::maxPartySizeFromMode(in));
    return s;
}

std::vector<std::string> chatCorpus() {
    std::vector<std::string> v = {
        "", " ", "Protect your bed and destroy the enemy beds.", "                Gather resources and equipment on your island",
        "Opponent: [MVP+] Someone", "[MVP+] Chatter: protect your bed guys", "Welcome to Hypixel!", "Kestrel has joined (5/16)!",
        "Kestrel has quit!", "[VIP] Kestrel: has joined (lol/)", " has joined (1/16)!", "a b has quit!", "\xC2\xA7" "aQuick Buy", "Blocks",
        "Octa117 was itzalex's final #23,835. FINAL KILL!", "Octa117 was itzalex\xE2\x80\x99s final #12. FINAL KILL!",
        "Octa117 was itzalex\xC2\xB4s final #12. FINAL KILL!", "A was B's final #,. FINAL KILL!", "A was B's final #1. FINAL KILL! ",
        "A WAS B'S FINAL#1.FINAL\vKILL!", "BED DESTRUCTION > Your Bed was bed #21,362 destroyed by AidenH!",
        "BED DESTRUCTION > Red Bed was bed #200 destroyed by Disguised!", "bed destruction>bed#1destroyed by x!",
        "BED DESTRUCTION > bed #1\ndestroyed by X!", "BED DESTRUCTION > bed #1\rdestroyed by X!", "BED DESTRUCTION >\nbed #1 destroyed by X!",
        "BED DESTRUCTION > bed #1 bed #2 destroyed by A b destroyed by C!", "BED DESTRUCTION > bed #, destroyed by X!",
        "BED  DESTRUCTION > BED DESTRUCTION > bed #7 destroyed by Y !", "Mode: Doubles", "4v4v4v4", "3v3v3v3", "BEDWARS_EIGHT_ONE",
        "BEDWARS_TWO_FOUR", "\xC2\xA7", "\xC2\xA7\xC2\xA7", "x\xC2\xA7", "Quick Buy\v", "\vQuick Buy",
    };
    // Every byte value in every position class of every pattern.
    const char* const templ[][2] = {
        {"A was ", "'s final #1. FINAL KILL!"}, {"A was B's", "final #1. FINAL KILL!"}, {"A was B's final #", ". FINAL KILL!"},
        {"A ", "as B's final #1. FINAL KILL!"}, {"BED DESTRUCTION >", "bed #1 destroyed by X!"},
        {"BED DESTRUCTION > bed #1 destroyed by X", "!"}, {"BED", "DESTRUCTION > bed #1 destroyed by X!"},
        {"Name", " has joined (1/16)!"}, {"", "Quick Buy"}, {"\xC2\xA7", "x"},
    };
    for (const auto& t : templ) {
        for (int c = 0; c < 256; ++c) v.push_back(std::string(t[0]) + static_cast<char>(c) + t[1]);
    }
    test::Rng r(20261130);
    for (int i = 0; i < 800; ++i) v.push_back(test::chatLine(r));
    for (int i = 0; i < 20; ++i) {
        std::string s;
        while (s.size() < 300) s += test::chatLine(r);
        v.push_back(s);
    }
    // The documented divergence: about a thousand unmatched candidates (P6_PLAN.md A10).
    std::string hostile = "BED DESTRUCTION >";
    for (int i = 0; i < 1000; ++i) hostile += " bed #1,2 destroyed";
    v.push_back(hostile);
    return v;
}

std::string parsersFixture() {
    std::string out = "# Vigil services: the C++ text functions on a corpus (VigilServices --write-fixtures; P6_PLAN.md 3.5).\n"
                      "# chat <in> <strip> <trim> <who> <join> <name> <quit> <name> <final> <killer> <number> <bed> <breaker> <number> <quickbuy> <mode>\n"
                      "# uuid <in> <normalized> <version> | b64 <in> <ok> <out> | textures <in> <ok> <url> <hash> <id> <name> | pool <in> <b>\n"
                      "# Bytes in hex ('-' empty, '=' same as the input); '!' = std::regex threw (the documented divergence).\n";
    for (const auto& in : chatCorpus()) out += chatFixtureLine(in) + "\n";
    test::Rng r(7031);
    std::vector<std::string> uuids = {"0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b", "069a79f444e94726a5befca90e38aaf5", "nope", "",
                                      "069A79F444E94726A5BEFCA90E38AAF5", "-069a79f4-44e9-4726-a5be-fca90e38aaf5-", "069a79f444e94726a5befca90e38aaf",
                                      "g69a79f444e94726a5befca90e38aaf5", "069a79f444e9a726a5befca90e38aaf5"};
    for (int i = 0; i < 200; ++i) uuids.push_back(i % 3 ? test::uuidOf(r, static_cast<int>(test::pick(r, 10))) : test::mutate(r, test::uuidOf(r, 1)));
    for (const auto& u : uuids) {
        out += "uuid " + tokBytes(u) + " " + tokBytes(identity::normalizeUuid(u)) + " " + std::to_string(identity::uuidVersion(u)) + "\n";
    }
    std::vector<std::string> b64 = {"", "=", "QQ", "QQ==", "QUJD", "QU JD", "QUJD\n", "Q", "-_-_", "+/+/", "QUJD!", "\xC3\xA9"};
    for (int i = 0; i < 150; ++i) b64.push_back(test::chance(r, 0.7) ? test::base64(test::randomBytes(r, test::pick(r, 30)), test::chance(r, 0.3))
                                                                      : test::mutate(r, test::base64("hello world", false)));
    for (const auto& b : b64) {
        std::string dec;
        const bool ok = identity::base64Decode(b, dec);
        out += "b64 " + tokBytes(b) + " " + tokBool(ok) + " " + (ok ? tokBytes(dec) : std::string("-")) + "\n";
    }
    std::vector<std::string> tex = {
        "eyJwcm9maWxlSWQiOiIwNjlhNzlmNDQ0ZTk0NzI2YTViZWZjYTkwZTM4YWFmNSIsInByb2ZpbGVOYW1lIjoiTm90Y2giLCJ0ZXh0dXJlcyI6"
        "eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYWJjMTIzIn19fQ==",
        "", "e30=", "W10="};
    for (int i = 0; i < 250; ++i) tex.push_back(test::texturesFor(r, test::uuidOf(r, 1)));
    for (const auto& t : tex) {
        identity::Textures x;
        const bool ok = identity::decodeTextures(t, x);
        out += "textures " + tokBytes(t) + " " + tokBool(ok) + " " + tokBytes(x.skinUrl) + " " + tokBytes(x.skinHash) + " " +
               tokBytes(x.profileId) + " " + tokBytes(x.profileName) + "\n";
    }
    std::vector<std::string> pool = {"", "ABC", "4C7B0468044BFECACC43D00A3A69335A834B73937688292C20D3988CAE58248D"};
    for (const char* h : test::kPoolHashes) pool.push_back(h);
    for (int i = 0; i < 60; ++i) pool.push_back(test::hexDigits(r, 64, test::chance(r, 0.3)));
    for (const auto& h : pool) out += "pool " + tokBytes(h) + " " + tokBool(identity::isNickPoolSkin(h)) + "\n";
    return out;
}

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

std::string poolFixture() {
    const auto v = identity::nickPoolList();
    std::string out = "count " + std::to_string(v.size()) + "\n";
    for (const auto& h : v) out += h + "\n";
    return out;
}

std::map<std::string, std::string> fixtures() {
    return {{"parsers.txt", parsersFixture()}, {"settings.json", settingsFixture()}, {"nick-pool.txt", poolFixture()}};
}

std::string stripCr(std::string s) {
    s.erase(std::remove(s.begin(), s.end(), '\r'), s.end());
    return s;
}

int checkFixtures(const std::filesystem::path& dir) {
    int bad = 0;
    for (const auto& [name, text] : fixtures()) {
        if (!std::filesystem::exists(dir / name)) {
            std::printf("FIXTURE MISSING %s\n", (dir / name).string().c_str());
            ++bad;
            continue;
        }
        if (stripCr(readFile(dir / name)) != text) {
            std::printf("FIXTURE DIFFERS %s: the committed file is not what this build writes (VigilServices --write-fixtures)\n",
                        name.c_str());
            ++bad;
        } else {
            std::printf("fixture %s: identical (%zu bytes)\n", name.c_str(), text.size());
        }
    }
    return bad ? 1 : 0;
}

// ── Generated sessions ───────────────────────────────────────────────────────────────────────

struct Totals {
    std::uint64_t sessions = 0, events = 0, mojang = 0, bordic = 0, differences = 0, stuck = 0;
    std::map<std::string, std::uint64_t> ops;
};

std::string opOf(const std::string& line) { return line.substr(0, line.find(' ')); }

int generate(const std::filesystem::path& dir, int count, std::uint64_t seed, Totals& t) {
    std::filesystem::create_directories(dir);
    std::ofstream script(dir / "script.txt", std::ios::binary | std::ios::trunc);
    std::ofstream expected(dir / "expected.txt", std::ios::binary | std::ios::trunc);
    std::ofstream requests(dir / "requests.txt", std::ios::binary | std::ios::trunc);
    shadow::RustServices rust;
    if (!rust.create()) {
        std::printf("the Rust services could not start: %s\n", rust.failure().c_str());
        return 2;
    }
    script << "# Vigil services: generated sessions (VigilServices --generate, seed " << seed << ")\n";
    for (int i = 0; i < count; ++i) {
        test::Rng r(seed * 1000003ull + static_cast<std::uint64_t>(i));
        test::Collector c;
        c.record("session " + std::to_string(i), "session " + std::to_string(i));
        test::utilitiesSession(r, c, 150 + static_cast<int>(test::pick(r, 300)));
        test::FetchLog log;
        std::string why;
        if (!test::identitySession(r, c, log, seed + static_cast<std::uint64_t>(i), 20 + static_cast<int>(test::pick(r, 60)), i % 2 == 0, &why)) {
            std::printf("session %d: %s\n", i, why.c_str());
            ++t.stuck;
        }
        std::string chunk, want;
        for (const auto& [e, res] : c.lines) {
            chunk += e + "\n";
            want += res + "\n";
            ++t.ops[opOf(e)];
        }
        script << chunk;
        expected << want;
        requests << "session " << i << "\n";
        for (const auto& u : log.urls) {
            requests << u << "\n";
            if (u.find("sessionserver") != std::string::npos) ++t.mojang;
            else ++t.bordic;
        }
        t.events += c.lines.size();
        ++t.sessions;
        std::string got;
        if (!rust.run(chunk, got)) {
            std::printf("session %d: %s\n", i, rust.failure().c_str());
            return 1;
        }
        if (got != want && t.differences++ == 0) {
            // The first differing line.
            std::istringstream a(want), b(got), ev(chunk);
            std::string la, lb, le;
            for (int n = 1;; ++n) {
                const bool ha = static_cast<bool>(std::getline(a, la)), hb = static_cast<bool>(std::getline(b, lb));
                std::getline(ev, le);
                if (!ha && !hb) break;
                if (la != lb) {
                    std::printf("DIFFERENCE in session %d, event %d:\n  event %s\n  C++   %s\n  Rust  %s\n", i, n,
                                shadow::maskSecrets(le).substr(0, 400).c_str(), la.substr(0, 400).c_str(), lb.substr(0, 400).c_str());
                    break;
                }
            }
        }
    }
    return t.differences || t.stuck ? 1 : 0;
}

void printTotals(const Totals& t) {
    std::printf("sessions %llu, events %llu, requests %llu (Mojang %llu, Bordic %llu), differences %llu, stuck workers %llu\n",
                static_cast<unsigned long long>(t.sessions), static_cast<unsigned long long>(t.events),
                static_cast<unsigned long long>(t.mojang + t.bordic), static_cast<unsigned long long>(t.mojang),
                static_cast<unsigned long long>(t.bordic), static_cast<unsigned long long>(t.differences),
                static_cast<unsigned long long>(t.stuck));
    std::string ops;
    for (const auto& [op, n] : t.ops) ops += " " + op + "=" + std::to_string(n);
    std::printf("events by kind:%s\n", ops.c_str());
}

// ── The services switch (RUST_PLAN.md P7A, P7_PLAN.md V1-V4) ─────────────────────────────────

struct SwitchTotals {
    std::uint64_t sessions = 0, rustCalls = 0, compared = 0, sections = 0, viewChecks = 0, requests = 0, mojang = 0, bordic = 0;
    std::uint64_t pairs = 0, pairLines = 0, differences = 0, stuck = 0;
};

// The first line where two recorded streams differ (-1: none).
long firstDifference(const std::vector<std::pair<std::string, std::string>>& a, const std::vector<std::pair<std::string, std::string>>& b) {
    const std::size_t n = std::min(a.size(), b.size());
    for (std::size_t i = 0; i < n; ++i) {
        if (a[i] != b[i]) return static_cast<long>(i);
    }
    return a.size() == b.size() ? -1 : static_cast<long>(n);
}

int switchRun(const std::filesystem::path& dir, int count, std::uint64_t seed, SwitchTotals& t) {
    std::filesystem::create_directories(dir);
    std::ofstream script(dir / "switch-script.txt", std::ios::binary | std::ios::trunc);
    std::ofstream expected(dir / "switch-expected.txt", std::ios::binary | std::ios::trunc);
    std::ofstream requests(dir / "switch-requests.txt", std::ios::binary | std::ios::trunc);
    shadow::RustServices runner;
    if (!runner.create()) {
        std::printf("the Rust services could not start: %s\n", runner.failure().c_str());
        return 2;
    }
    auto fail = [&](int i, const std::string& what) {
        if (t.differences++ == 0) std::printf("DIFFERENCE in session %d: %s\n", i, what.c_str());
    };
    script << "# Vigil services switch: the Rust identity service's tap (VigilServices --switch, seed " << seed << ")\n";
    for (int i = 0; i < count; ++i) {
        // Utilities: the generated calls, answered by the Rust services through the ABI as the DLL's
        // mirrors ask them; the C++ objects stand by and every result is compared.
        {
            test::Rng r(seed * 1000003ull + static_cast<std::uint64_t>(i));
            auto facade = ServicesAccess::makeService(0);
            shadow::ServicesDriver d;
            if (!d.start(true, facade.get(), std::string(), shadow::IdentityHooks{})) {
                std::printf("session %d: the Rust services could not start: %s\n", i, d.status().reason.c_str());
                return 2;
            }
            test::utilitiesSession(r, d, 150 + static_cast<int>(test::pick(r, 300)));
            d.flush();
            const auto st = d.status();
            t.rustCalls += st.rustCalls;
            t.compared += st.events;
            if (st.driver != shadow::ServicesDriverStatus::Rust || st.standby != shadow::ServicesDriverStatus::Comparing) {
                fail(i, "utilities: " + (st.reason.empty() ? st.standbyReason : st.reason));
            }
            d.shutdown();
        }
        // Identity: the Rust service drives the façade (the scripted fetcher as its transport), the C++
        // standby replays every section, the view is checked on every section.
        const bool quiescent = i % 2 == 0;
        const std::uint64_t idSeed = seed * 7919ull + static_cast<std::uint64_t>(i);
        test::Collector rustLines;
        test::FetchLog rustLog;
        shadow::ServicesDriverStatus st;
        bool viewExact = false;
        std::string why;
        {
            test::Rng r(idSeed);
            test::SessionOptions o;
            o.rust = true;
            o.countingClock = quiescent;
            o.status = &st;
            o.viewExact = &viewExact;
            if (!test::identitySession(r, rustLines, rustLog, seed + static_cast<std::uint64_t>(i), 20 + static_cast<int>(test::pick(r, 60)),
                                       quiescent, &why, o)) {
                std::printf("session %d (Rust): %s\n", i, why.c_str());
                ++t.stuck;
            }
        }
        t.compared += st.events;
        t.sections += st.sections;
        t.viewChecks += st.viewChecks;
        if (st.standby != shadow::ServicesDriverStatus::Comparing) fail(i, "identity standby: " + st.standbyReason);
        if (!viewExact) fail(i, "the façade's view is not the Rust state at the end");
        // The switch is invisible: a quiescent session driven by the C++ service gives the same stream
        // and the same requests.
        if (quiescent) {
            test::Collector cppLines;
            test::FetchLog cppLog;
            test::Rng r(idSeed);
            test::SessionOptions o;
            o.countingClock = true;
            if (!test::identitySession(r, cppLines, cppLog, seed + static_cast<std::uint64_t>(i), 20 + static_cast<int>(test::pick(r, 60)),
                                       true, &why, o)) {
                std::printf("session %d (C++): %s\n", i, why.c_str());
                ++t.stuck;
            }
            const long at = firstDifference(cppLines.lines, rustLines.lines);
            if (at >= 0) {
                auto line = [](const test::Collector& c, long k) {
                    return k < static_cast<long>(c.lines.size()) ? shadow::maskSecrets(c.lines[static_cast<std::size_t>(k)].first).substr(0, 300) +
                                                                       "\n      -> " + c.lines[static_cast<std::size_t>(k)].second.substr(0, 300)
                                                                 : std::string("(none)");
                };
                fail(i, "line " + std::to_string(at + 1) + " of the C++-driven and the Rust-driven runs differs:\n  C++   " +
                            line(cppLines, at) + "\n  Rust  " + line(rustLines, at));
            }
            if (cppLog.urls != rustLog.urls) fail(i, "the requests of the C++-driven and the Rust-driven runs differ");
            ++t.pairs;
            t.pairLines += rustLines.lines.size();
        }
        // The tap is complete: its events, run by the script runner (through the ABI), give its results.
        std::string chunk = "session " + std::to_string(i) + "\n", want = chunk;
        std::vector<std::string> begins;
        for (const auto& [e, res] : rustLines.lines) {
            chunk += e + "\n";
            want += res + "\n";
            if (res.rfind("id.begin ", 0) == 0) {
                std::istringstream ss(res);
                std::string op, url;
                ss >> op >> url;
                std::string bytes;
                for (std::size_t k = 0; k + 1 < url.size(); k += 2) bytes.push_back(static_cast<char>(std::stoi(url.substr(k, 2), nullptr, 16)));
                begins.push_back(bytes);
            }
        }
        script << chunk;
        expected << want;
        std::string got;
        if (!runner.run(chunk, got)) {
            std::printf("session %d: %s\n", i, runner.failure().c_str());
            return 1;
        }
        if (got != want) fail(i, "the script runner does not reproduce the Rust service's results");
        // Every request the transport received is a section's URL, in order.
        if (begins != rustLog.urls) fail(i, "the transport's requests are not the sections' URLs");
        requests << "session " << i << "\n";
        for (const auto& u : rustLog.urls) {
            requests << shadow::maskSecrets("id.begin " + tokBytes(u) + " d0000000000000000") << "\n";
            if (u.find("sessionserver") != std::string::npos) ++t.mojang;
            else ++t.bordic;
        }
        t.requests += rustLog.urls.size();
        ++t.sessions;
    }
    return t.differences || t.stuck ? 1 : 0;
}

void printSwitchTotals(const SwitchTotals& t) {
    std::printf("sessions %llu; utilities: %llu calls answered by Rust; identity: %llu sections, %llu views checked; "
                "%llu results compared with the C++ standby; requests %llu (Mojang %llu, Bordic %llu); "
                "%llu quiescent sessions also run C++-driven (%llu lines compared); differences %llu, stuck workers %llu\n",
                static_cast<unsigned long long>(t.sessions), static_cast<unsigned long long>(t.rustCalls),
                static_cast<unsigned long long>(t.sections), static_cast<unsigned long long>(t.viewChecks),
                static_cast<unsigned long long>(t.compared), static_cast<unsigned long long>(t.requests),
                static_cast<unsigned long long>(t.mojang), static_cast<unsigned long long>(t.bordic), static_cast<unsigned long long>(t.pairs),
                static_cast<unsigned long long>(t.pairLines), static_cast<unsigned long long>(t.differences),
                static_cast<unsigned long long>(t.stuck));
}

// The driver's cost per pump (the DLL's pump: the utility calls answered by Rust, the identity
// sections, the standby's replay and comparisons).
int benchSwitch(int count) {
    auto facade = ServicesAccess::makeService(0);
    shadow::ServicesDriver d;
    shadow::IdentityHooks hooks;
    hooks.pauseMs = 0;
    hooks.config = [] { return identity::Config{}; };
    if (!d.start(true, facade.get(), std::string(), std::move(hooks))) return 2;
    std::vector<double> costs;
    test::Rng r(99);
    shadow::AutoWhoMirror who;
    shadow::PartyChatMirror party;
    shadow::QueueMirror queue;
    who.setRecorder(&d);
    party.setRecorder(&d);
    queue.setRecorder(&d);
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
            queue.setMaxPartySize(shadow::recordedMaxPartySize(&d, "Doubles"), t);
            queue.poll(t);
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
    std::printf("services driver: %zu pumps, %llu Rust calls, %llu results compared, standby %d; pump avg %.1f us, p50 %.1f us, "
                "p99 %.1f us, max %.1f us\n",
                costs.size(), static_cast<unsigned long long>(st.rustCalls), static_cast<unsigned long long>(st.events),
                static_cast<int>(st.standby), sum / static_cast<double>(costs.size()), costs[costs.size() / 2],
                costs[costs.size() * 99 / 100], costs.back());
    return st.driver == shadow::ServicesDriverStatus::Rust && st.standby == shadow::ServicesDriverStatus::Comparing ? 0 : 1;
}

// ── Bench ────────────────────────────────────────────────────────────────────────────────────

int bench(int count) {
    shadow::ServicesShadow sh;
    auto svc = ServicesAccess::makeService(0);
    sh.start(true, svc.get(), std::string());
    std::vector<double> costs;
    test::Rng r(99);
    shadow::AutoWhoMirror who;
    shadow::PartyChatMirror party;
    shadow::QueueMirror queue;
    who.setRecorder(&sh);
    party.setRecorder(&sh);
    queue.setRecorder(&sh);
    double t = 1000.0;
    for (int i = 0; i < count; ++i) {
        // A pump's utility calls (UtilitiesRuntime::update), then the flush, as the DLL does.
        for (int p = 0; p < 200; ++p) {
            t += 50.0;
            if (test::chance(r, 0.1)) who.onChat(test::chatLine(r), t, 400.0);
            if (test::chance(r, 0.1)) party.onChat(test::partyLine(r), t);
            if (test::chance(r, 0.1)) queue.onSpawn(static_cast<int>(4000 + test::pick(r, 50)), t);
            if (test::chance(r, 0.05)) svc->onChatLine(test::chatLine(r));
            who.setEnabled(true);
            who.due(t);
            party.poll(t);
            queue.setActive(true, t);
            queue.setMaxPartySize(shadow::recordedMaxPartySize(&sh, "Doubles"), t);
            queue.poll(t);
            svc->takeAnnouncements();
            const auto t0 = std::chrono::steady_clock::now();
            sh.flush();
            costs.push_back(std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - t0).count());
        }
    }
    const auto st = sh.status();
    sh.stop();
    std::sort(costs.begin(), costs.end());
    double sum = 0.0;
    for (double c : costs) sum += c;
    std::printf("services shadow: %zu pumps, %llu events, state %d; flush avg %.1f us, p50 %.1f us, p99 %.1f us, max %.1f us\n", costs.size(),
                static_cast<unsigned long long>(st.events), static_cast<int>(st.state), sum / static_cast<double>(costs.size()),
                costs[costs.size() / 2], costs[costs.size() * 99 / 100], costs.back());
    return st.state == shadow::ServicesShadowStatus::Running ? 0 : 1;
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
        for (const auto& [name, text] : fixtures()) {
            if (!writeFile(dir / name, text)) return 2;
            std::printf("wrote %s (%zu bytes)\n", (dir / name).string().c_str(), text.size());
        }
        return 0;
    }
    if (has("--bench")) return bench(count);
    if (has("--switch-bench")) return benchSwitch(count);
    if (has("--switch")) {
        SwitchTotals t;
        const int rc = switchRun(opt("--switch", "services-switch"), count, seed, t);
        printSwitchTotals(t);
        std::printf(rc == 0 ? "SWITCH: the Rust services drive; the C++ standby agrees on every event, the view on every section, and the "
                              "Rust-driven sessions equal the C++-driven ones\n"
                            : "SWITCH: DIFFERENT\n");
        return rc;
    }
    if (has("--generate")) {
        Totals t;
        const int rc = generate(opt("--generate", ""), count, seed, t);
        printTotals(t);
        std::printf(rc == 0 ? "SERVICES: the Rust services through the ABI equal the C++ services on every event\n" : "SERVICES: DIFFERENT\n");
        return rc;
    }
    if (has("--all")) {
        int rc = 0;
        if (!opt("--fixtures", "").empty()) rc |= checkFixtures(opt("--fixtures", ""));
        Totals t;
        const int g = generate(opt("--work", "services-work"), count, seed, t);
        printTotals(t);
        rc |= g;
        std::printf(rc == 0 ? "SERVICES: fixtures identical; the Rust services through the ABI equal the C++ services on every event\n"
                            : "SERVICES: DIFFERENT\n");
        return rc ? 1 : 0;
    }
    if (has("--fixtures")) return checkFixtures(opt("--fixtures", ""));
    std::printf("usage: VigilServices --write-fixtures <dir> | --fixtures <dir> | --generate <dir> [--count N] [--seed S] | "
                "--all [--count N] [--work dir] [--fixtures dir] | --bench [--count N]\n");
    return 2;
}
