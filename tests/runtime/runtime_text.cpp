// runtime_text: the C++ runtime's pure text helpers over a fixed corpus (P9_PLAN.md §4.5, V10):
// tests/fixtures/runtime/text.txt was written by it (Stage 1), and `vigil-runtime-harness text` reads the
// same inputs and must give the same outputs. Every byte value alone and after the section sign, colour
// and format codes, Hypixel scoreboard and tab text, server hosts, and generated mixes of them.
//
//   runtime_text <out.txt> [<config-scripts.txt> <work folder>]
//
// With the second file, the registry's scripts too (V12, tests/fixtures/runtime/config-scripts.txt;
// `vigil-runtime-harness config-scripts` runs the same): one registry of every kind of setting, and per
// script "script <n> <load result|-> <import result|-> <config.json as hex>", the version masked.
//
//   runtime_text --log <log.txt> <work folder>
//
// core/log's own writer (V12, tests/fixtures/runtime/log.txt; `vigil-runtime-harness log` runs the same writes):
// the writes, then every line of every file and in memory, the digits of the time stamps as 0.
//
//   runtime_text --http <timeout ms> <url> ...
//
// The C++ HTTPS transport (src/net/http.cpp) on each URL, for tools/ci/transport_parity.py (V17), which
// runs `vigil-runtime-harness http` on the same ones. Nothing else in this program uses the network.
//
// Lines (bytes as hex, "=" when empty):
//   s <in> <Trim> <IsValidIgn> <LowerAscii> <StripMinecraftFormatting> <TeamColorNameToRgb> <HostEndsWithHypixelNet>
//   rgb <int> <TeamRgbToColorName>
//   tier <float bits> <tierOf> <tierGlyph>
//   ctx <title lower> <lines> <ContextDetector::classify> <detail>
#include "../../src/game/chat_language.h"
#include "../../src/game/context.h"
#include "../../src/game/minecraft_util.h"
#include "core/log.h"
#include "core/settings.h"
#include "core/version.h"
#include "net/http.h"

#include <filesystem>
#include <fstream>

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

namespace {

std::string hex(const std::string& s) {
    static const char* d = "0123456789abcdef";
    std::string out;
    for (unsigned char c : s) { out += d[c >> 4]; out += d[c & 15]; }
    return out.empty() ? std::string("=") : out;
}

std::uint64_t g_state = 0x9E3779B97F4A7C15ull;
std::uint64_t next() {
    g_state ^= g_state << 13;
    g_state ^= g_state >> 7;
    g_state ^= g_state << 17;
    return g_state;
}

const char* const kSamples[] = {
    "", " ", "  padded  ", "\t tab\t", "Notch", "_x_", "a", "ab", "abc", "Player_123", "sixteen_chars_ok", "seventeen_chars_x",
    "bad-name", "has space", "\xC2\xA7" "cRed", "\xC2\xA7" "c\xC2\xA7lBOLD", "\xC2\xA7" "7[VIP] \xC2\xA7" "aSteve", "\xA7" "cbare",
    "\xC2\xA7", "\xC2", "\xC2\xA7" "z", "\xC2\xA7" "r\xC2\xA7" "f", "red", "Red", "RED", "blue", "green", "yellow", "aqua", "white",
    "pink", "gray", "grey", "dark_gray", "light_purple", "dark_red", "gold", "black", "dark_blue", "dark_green", "dark_aqua",
    "dark_purple", "mc.hypixel.net", "hypixel.net", "HYPIXEL.NET", "play.hypixel.net:25565", "hypixel.net.evil.com",
    "nothypixel.net", "a.hypixel.net.", "209.222.115.1", "localhost", "\xC2\xA7" "c\xC2\xA7lR \xC2\xA7" "fRed: \xC2\xA7" "a\xE2\x9C\x94",
    "BED WARS", "  Map: Lighthouse  ", "Mode: Solo", "\xE2\x9C\x94", "\xF0\x9F\x8E\xAE game", "\xFF\xFE", "\\u00a7cX",
};

const char* const kTitles[] = {"", "bed wars", "skywars", "duels", "the hypixel network", "atlas", "replay viewer", "murder mystery",
                               "build battle", "housing", "  the pit  ", "\xC2\xA7" "e\xC2\xA7lbed wars", "\xE2\x9C\x94 x", "\xFF"};
const char* const kLines[] = {"tokens: 12", "lobby: 3", "main lobby", "lobby #2", "red: \xE2\x9C\x94", " red 3", "time left: 2:00",
                              "players left: 7", "opponent: x", "mode: solo", "starting in 0:05", "players: 7/8", "waiting...",
                              "map: lighthouse", "www.hypixel.net", "", "kills: 3"};

}  // namespace

using namespace vigil;

namespace {

void declare(Settings& s) {
    s.addBool("a.bool", "A", true, "t");
    s.addInt("a.int", "I", 5, {1.0, 10.0, 1.0, 0, "px"}, "t");
    s.addFloat("a.float", "F", 0.5, {0.0, 1.0, 0.05, 2, ""}, "t");
    s.addFloat("a.cont", "C", 2.25, {-5.0, 5.0, 0.0, 3, ""}, "t");
    s.addChoice("a.choice", "Ch", 1, {"x", "y", "z"}, "t");
    s.addKey("a.key", "K", 0x10, "t");
    s.addText("a.text", "T", "def", "t");
}

bool writeBytes(const std::filesystem::path& p, const std::string& b) {
    std::ofstream out(p, std::ios::binary | std::ios::trunc);
    out << b;
    return static_cast<bool>(out);
}

std::string readBytes(const std::filesystem::path& p) {
    std::ifstream in(p, std::ios::binary);
    return std::string(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
}

// The registry's scripts (V12): load, save, clamping, unknown keys, broken files, the legacy import.
int configScripts(const char* outPath, const std::filesystem::path& work) {
    std::error_code ec;
    std::filesystem::remove_all(work, ec);
    std::filesystem::create_directories(work, ec);
    const std::filesystem::path cfg = work / "config.json", legacy = work / "legacy.json";
    static const char* const kFiles[] = {
        "",
        "{\"format\":1,\"settings\":{\"a.bool\":false,\"a.int\":3.7,\"a.float\":2,\"a.cont\":\"str\",\"a.choice\":-1,\"a.key\":true,"
        "\"a.text\":5,\"zz.unknown\":{\"n\":[1,2.5,\"s\",null,true]},\"aa.other\":1e300,\"a.text2\":\"x\"},\"extra\":1}",
        "{\"settings\":{\"a.text\":\"changed \\u00e9 \\ud83d\\ude00 \\\"q\\\"\",\"a.cont\":1e-7,\"a.float\":-0.0,\"a.int\":-3,\"a.key\":65.5}}",
        "{ broken",
        "[1,2]",
        "{\"settings\":[1,2],\"format\":9}",
        "{\"settings\":{\"a.choice\":1.5,\"a.float\":0.124,\"a.cont\":4.99999,\"a.bool\":0,\"new.key\":\"\\u0001\"}}",
    };
    std::string out = "# runtime_text config scripts, format 1: the registry's config.json after each script\n";
    const int scripts = 10;
    for (int n = 0; n < scripts; ++n) {
        Settings s;
        declare(s);
        s.setPath(cfg.string());
        std::filesystem::remove(cfg, ec);
        std::string load = "-", import = "-";
        if (n >= 1 && n <= 6) {
            writeBytes(cfg, kFiles[n]);
            load = s.load() ? "1" : "0";
        } else if (n == 7) {
            s.find("a.bool")->set(0.0);
            s.find("a.int")->set(7.6);
            s.find("a.float")->set(0.333);
            s.find("a.cont")->set(-7.0);
            s.find("a.choice")->set(5.0);
            s.find("a.key")->set(65.4);
            s.find("a.text")->setText("h\"i\\ \xC3\xBC \x01 \t");
        } else if (n == 8) {
            s.find("a.int")->set(9.0);
            s.find("a.text")->setText("gone");
            s.find("a.int")->reset();
            s.find("a.text")->reset();
        } else if (n == 9) {
            writeBytes(legacy, "{\"old_bool\":false,\"old_int\":9,\"old_text\":\"x\",\"old_choice\":true,\"old_key\":66}");
            import = std::to_string(s.importLegacy(legacy.string(), {{"old_bool", "a.bool"}, {"old_int", "a.int"}, {"old_text", "a.text"},
                                                                     {"old_choice", "a.choice"}, {"missing", "a.key"}, {"old_key", "nothing"}}));
        }
        if (!s.save()) return 1;
        std::string text = readBytes(cfg);
        const std::string version = VIGIL_VERSION_STRING;
        for (std::size_t at; (at = text.find(version)) != std::string::npos;) text.replace(at, version.size(), "<version>");
        out += "script " + std::to_string(n) + " " + load + " " + import + " " + hex(text) + "\n";
    }
    std::filesystem::remove_all(work, ec);
    return writeBytes(outPath, out) ? 0 : 1;
}

// V17: "http <returned> status=<n> body=<bytes>:<fnv> head=<bytes>:<fnv> error=<text>" per URL. The head is
// the first 1 MB + 1 bytes: a longer body is cut after whichever read passed 1 MB, so its length varies.
int http(int timeoutMs, char** urls, int n) {
    constexpr std::size_t kHead = (1u << 20) + 1;
    auto fnv = [](const std::string& s, std::size_t len) {
        std::uint64_t h = 1469598103934665603ull;
        for (std::size_t i = 0; i < len; ++i) { h ^= static_cast<unsigned char>(s[i]); h *= 1099511628211ull; }
        return h;
    };
    for (int i = 0; i < n; ++i) {
        vigil::net::Response r;
        const bool ok = vigil::net::get(urls[i], r, timeoutMs);
        const std::size_t head = r.body.size() < kHead ? r.body.size() : kHead;
        std::printf("http %d status=%d body=%zu:%016llx head=%zu:%016llx error=%s\n", ok ? 1 : 0, r.status, r.body.size(),
                    static_cast<unsigned long long>(fnv(r.body, r.body.size())), head,
                    static_cast<unsigned long long>(fnv(r.body, head)), r.error.c_str());
        std::fflush(stdout);
    }
    return 0;
}

}  // namespace

// core/log's files and in-memory lines after a fixed list of writes: the lines' format, bytes outside UTF-8, an
// empty message, the rotation above 4 MB, and the 200 lines kept in memory.
std::string masked(std::string line, std::size_t stamp) {
    for (std::size_t i = 0; i < stamp && i < line.size(); ++i) {
        if (line[i] >= '0' && line[i] <= '9') line[i] = '0';
    }
    return line;
}

int logFixture(const char* out, const char* work) {
    namespace fs = std::filesystem;
    constexpr std::size_t kFill = 4u * 1024u * 1024u + 1u;
    const char* const channels[] = {"vigil", "runtime", "engine", "big"};
    std::vector<std::pair<std::string, std::string>> writes = {{"vigil", "runtime 1.0 loaded"},
                                                               {"runtime", "a 42 formatted line"},
                                                               {"engine", std::string("bytes \xff\x01 and \xc3\xa9\ttab", 19)},
                                                               {"vigil", ""},
                                                               {"big", "after the rotation"}};
    for (int i = 0; i < 205; ++i) writes.emplace_back("runtime", "line " + std::to_string(i));
    std::error_code ec;
    fs::remove_all(work, ec);
    log::init(work);
    { std::ofstream(fs::path(work) / "big.log", std::ios::binary) << std::string(kFill, 'x'); }
    std::FILE* f = std::fopen(out, "wb");
    if (!f) return 2;
    std::fputs("# runtime_text log, format 1: core/log's files and in-memory lines after these writes (tests/runtime/runtime_text.cpp)\n", f);
    std::fprintf(f, "fill big %zu\n", kFill);
    for (const auto& [channel, message] : writes) {
        std::fprintf(f, "write %s %s\n", channel.c_str(), hex(message).c_str());
        log::write(channel.c_str(), message);
    }
    for (const char* channel : channels) {
        std::ifstream in(fs::path(work) / (std::string(channel) + ".log"), std::ios::binary);
        const std::string text((std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>());
        for (std::size_t at = 0; at < text.size();) {
            const std::size_t end = std::min(text.find('\n', at), text.size() - 1) + 1;
            std::fprintf(f, "file %s %s\n", channel, hex(masked(text.substr(at, end - at), 19)).c_str());
            at = end;
        }
    }
    std::fprintf(f, "old big %llu\n", static_cast<unsigned long long>(fs::file_size(fs::path(work) / "big.log.old", ec)));
    for (const std::string& line : log::recent(1000)) std::fprintf(f, "recent %s\n", hex(masked(line, 8)).c_str());
    std::fclose(f);
    log::init("");
    fs::remove_all(work, ec);
    return 0;
}

int main(int argc, char** argv) {
    if (argc == 4 && std::strcmp(argv[1], "--log") == 0) return logFixture(argv[2], argv[3]);
    if (argc >= 4 && std::strcmp(argv[1], "--http") == 0) return http(std::atoi(argv[2]), argv + 3, argc - 3);
    if (argc != 2 && argc != 4) {
        std::fprintf(stderr, "usage: runtime_text <out.txt> [<config-scripts.txt> <work folder>] | --log <log.txt> <work folder> | --http <timeout ms> <url> ...\n");
        return 2;
    }
    if (argc == 4 && configScripts(argv[2], argv[3]) != 0) return 1;
    std::FILE* f = std::fopen(argv[1], "wb");
    if (!f) return 2;
    std::fputs("# runtime_text format 1: the C++ runtime's pure text helpers (tests/runtime/runtime_text.cpp)\n", f);
    std::vector<std::string> inputs;
    for (int c = 0; c < 256; ++c) {
        inputs.push_back(std::string(1, static_cast<char>(c)));
        inputs.push_back(std::string("\xC2\xA7") + static_cast<char>(c) + "x");
        inputs.push_back(std::string(" ") + static_cast<char>(c) + "\xA7" + static_cast<char>(c));
    }
    for (const char* s : kSamples) inputs.push_back(s);
    static const char* const kPieces[] = {"\xC2\xA7", "\xA7", "\xC2", "a", "Z", "_", "0", "9", " ", "\t", "\n", "-", ".", "hypixel",
                                          ".net", "red", "\xE2\x9C\x94", "\xFF", "\\", "\"", "x", "\x7F"};
    for (int i = 0; i < 800; ++i) {
        std::string s;
        const int n = static_cast<int>(next() % 12);
        for (int k = 0; k < n; ++k) s += kPieces[next() % (sizeof kPieces / sizeof kPieces[0])];
        inputs.push_back(s);
    }
    for (const std::string& s : inputs) {
        std::fprintf(f, "s %s %s %d %s %s %d %d\n", hex(s).c_str(), hex(Trim(s)).c_str(), IsValidIgn(s) ? 1 : 0, hex(LowerAscii(s)).c_str(),
                     hex(StripMinecraftFormatting(s)).c_str(), TeamColorNameToRgb(s), HostEndsWithHypixelNet(s) ? 1 : 0);
    }
    std::vector<int> rgbs = {0, -1, 0xFFFFFF, 0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xFFAA00, 0xAAAAAA, 0x555555,
                             0x5555FF, 0x55FF55, 0x55FFFF, 0xFF5555, 0xFF55FF, 0xFFFF55, 0x123456, 0x7FFFFFFF};
    for (int i = 0; i < 200; ++i) rgbs.push_back(static_cast<int>(next() & 0xFFFFFF));
    for (int rgb : rgbs) std::fprintf(f, "rgb %d %s\n", rgb, hex(TeamRgbToColorName(rgb)).c_str());
    std::vector<float> confs = {-1.f, 0.f, 14.999f, 15.f, 39.99f, 40.f, 64.9f, 65.f, 84.99f, 85.f, 100.f, 1e9f};
    for (int i = 0; i <= 100; ++i) confs.push_back(static_cast<float>(i) + 0.5f);
    for (float c : confs) {
        std::uint32_t bits = 0;
        std::memcpy(&bits, &c, sizeof bits);
        const game::Tier t = game::tierOf(c);
        std::fprintf(f, "tier %08x %d %s\n", bits, static_cast<int>(t), hex(game::tierGlyph(t)).c_str());
    }
    const std::size_t nl = sizeof kLines / sizeof kLines[0];
    for (const char* title : kTitles) {
        for (std::size_t a = 0; a < nl; ++a) {
            for (std::size_t b = a; b < nl; b += 3) {
                const std::string lines = std::string(kLines[a]) + (a == b ? "" : std::string("\n") + kLines[b]);
                std::string detail;
                const auto ctx = game::ContextDetector::classify(title, lines, detail);
                std::fprintf(f, "ctx %s %s %d %s\n", hex(title).c_str(), hex(lines).c_str(), static_cast<int>(ctx), hex(detail).c_str());
            }
        }
    }
    return std::fclose(f) == 0 ? 0 : 1;
}
