#pragma once
// Vigil — generated services sessions and text corpora (RUST_PLAN.md P6, P6_PLAN.md V2-V4).
//
// The C++ services are the reference: a session drives the real C++ objects — the utilities through
// the mirrors UtilitiesRuntime uses, the identity service with its real worker thread, a scripted
// fetcher (good, malformed, hostile, 204/401/403/404/429/500 and failed responses) and a tap — and
// records every event with the C++ result (src/shadow/services_script.h). The Rust services must
// produce the same results from the events alone (tools/services, tools/ci/services_parity.py).
//
// Identity sessions run either quiescent (the worker finishes before the next action: deterministic)
// or free-running (actions race the worker: whatever interleaving happens is recorded and replayed).
// Since the services switch (RUST_PLAN.md P7A) a session can also run with the Rust identity service
// driving through ABI 4 (SessionOptions::rust): the same actions, the Rust service's tap recorded.

#include "../src/core/settings.h"
#include "../src/identity/identity.h"
#include "../src/shadow/services_access.h"
#include "../src/shadow/services_driver.h"
#include "../src/shadow/services_script.h"
#include "../src/utilities/utilities.h"

#include <atomic>
#include <chrono>
#include <cstdint>
#include <map>
#include <memory>
#include <mutex>
#include <random>
#include <string>
#include <thread>
#include <utility>
#include <vector>

namespace vigil::test {

using Rng = std::mt19937_64;

inline std::uint64_t pick(Rng& r, std::uint64_t n) { return n == 0 ? 0 : r() % n; }
inline bool chance(Rng& r, double p) { return std::uniform_real_distribution<double>(0.0, 1.0)(r) < p; }
template <class T, std::size_t N>
const T& oneOf(Rng& r, const T (&a)[N]) { return a[pick(r, N)]; }

// ── Text ─────────────────────────────────────────────────────────────────────────────────────

inline const char* const kNames[] = {"Kestrel", "Octa117", "itzalex", "AidenH", "Bravo", "Charlie", "x_X", "a-b", "Zeta_9",
                                     "MCNick", "Disguised", "Alpha", "q", "LongName_1234567", "Ünï", "nick name"};

inline std::string caseVariant(Rng& r, std::string s) {
    for (char& c : s) {
        if (c >= 'a' && c <= 'z' && chance(r, 0.3)) c = static_cast<char>(c - 32);
        else if (c >= 'A' && c <= 'Z' && chance(r, 0.3)) c = static_cast<char>(c + 32);
    }
    return s;
}

inline std::string number(Rng& r) {
    switch (pick(r, 6)) {
        case 0: return std::to_string(pick(r, 10));
        case 1: return std::to_string(pick(r, 100000));
        case 2: { const auto n = pick(r, 100000); return std::to_string(n / 1000) + "," + std::to_string(100 + n % 900); }
        case 3: return ",";
        case 4: return "1,2,3";
        default: return std::to_string(pick(r, 1000)) + "," + std::to_string(pick(r, 1000));
    }
}

inline std::string space(Rng& r) {
    static const char* const s[] = {" ", " ", " ", "  ", "\t", "\v", "\f", " \r", "", "\xC2\xA0"};
    return s[pick(r, 10)];
}

inline std::string apostrophe(Rng& r) {
    static const char* const a[] = {"'", "'", "'", "\xE2\x80\x99", "\xC2\xB4", "`", "\xE2\x80\x99\xE2\x80\x99"};
    return a[pick(r, 7)];
}

inline std::string formatted(Rng& r, const std::string& s) {
    std::string out;
    for (char c : s) {
        if (chance(r, 0.08)) out += std::string("\xC2\xA7") + "0123456789abcdefklmnor"[pick(r, 22)];
        out.push_back(c);
    }
    if (chance(r, 0.1)) out += "\xC2\xA7";
    return out;
}

inline std::string finalKillLine(Rng& r, const std::string& killer) {
    std::string victim = oneOf(r, kNames);
    std::string s = victim + space(r) + caseVariant(r, "was") + space(r) + killer + apostrophe(r) + caseVariant(r, "s") + space(r) +
                    caseVariant(r, "final") + space(r) + "#" + number(r) + "." + space(r) + caseVariant(r, "FINAL") + space(r) +
                    caseVariant(r, "KILL!");
    static const char* const tails[] = {" ", "!", "\n", "x"};
    if (chance(r, 0.1)) s += tails[pick(r, 4)];
    if (chance(r, 0.05)) s = "[MVP+] " + s;
    return s;
}

inline std::string bedLine(Rng& r, const std::string& breaker) {
    static const char* const owners[] = {"Your Bed was", "Red Bed was", "Blue Bed", "", "Bed #3 was"};
    std::string s = caseVariant(r, "BED") + space(r) + caseVariant(r, "DESTRUCTION") + space(r) + ">" + space(r) + owners[pick(r, 5)] +
                    space(r) + caseVariant(r, "bed") + space(r) + "#" + number(r) + space(r) +
                    (chance(r, 0.2) ? std::string("was ") : std::string()) + caseVariant(r, "destroyed") + space(r) + caseVariant(r, "by") +
                    space(r) + breaker + space(r) + "!";
    if (chance(r, 0.1)) s = "\xC2\xA7" "cBED" + s.substr(3);
    if (chance(r, 0.1)) s += " (bed #1 destroyed by Other!)";
    if (chance(r, 0.05)) s = "Player: " + s;
    return s;
}

inline std::string whoLine(Rng& r) {
    static const char* const t[] = {"Protect your bed and destroy the enemy beds.", "Players swap teams every few seconds",
                                    "All generators are maxed!", "Select an ultimate", "Collect lucky blocks", "Become a soul collector",
                                    "Gather resources and equipment on your island", "Opponents: A, B", "Opponent: [MVP+] Someone",
                                    "Bed Wars Duels", "Teaming with the Murderer is not allowed!",
                                    "Teaming with the Detective/Innocents is not allowed!", "Welcome to Hypixel!"};
    std::string s = caseVariant(r, t[pick(r, 13)]);
    if (chance(r, 0.2)) s = std::string(oneOf(r, kNames)) + ": " + s;
    if (chance(r, 0.2)) s = "                " + s;
    if (chance(r, 0.1)) s = "x" + s;
    return s;
}

inline std::string partyLine(Rng& r) {
    const std::string name = chance(r, 0.9) ? std::string(oneOf(r, kNames)) : std::string();
    switch (pick(r, 5)) {
        case 0: case 1: return name + " has joined (" + std::to_string(pick(r, 16)) + "/16)!";
        case 2: return name + " has quit!";
        case 3: return "[VIP] " + name + ": has joined (lol/)";
        default: return " " + name + space(r) + " has joined (" + (chance(r, 0.5) ? "/" : "") + ")";
    }
}

inline std::string randomBytes(Rng& r, std::size_t n) {
    std::string s;
    for (std::size_t i = 0; i < n; ++i) s.push_back(static_cast<char>(pick(r, 256)));
    return s;
}

inline std::string mutate(Rng& r, std::string s) {
    const int n = 1 + static_cast<int>(pick(r, 3));
    for (int k = 0; k < n; ++k) {
        switch (pick(r, 5)) {
            case 0: if (!s.empty()) s.erase(pick(r, s.size()), 1); break;
            case 1: s.insert(pick(r, s.size() + 1), 1, static_cast<char>(pick(r, 256))); break;
            case 2: if (!s.empty()) s[pick(r, s.size())] = static_cast<char>(pick(r, 256)); break;
            case 3: if (!s.empty()) { const auto a = pick(r, s.size()); s.insert(a, s.substr(a, 1 + pick(r, 8))); } break;
            default: s = caseVariant(r, s); break;
        }
    }
    return s;
}

// A chat line of any kind the services see.
inline std::string chatLine(Rng& r) {
    std::string s;
    switch (pick(r, 9)) {
        case 0: s = whoLine(r); break;
        case 1: s = partyLine(r); break;
        case 2: s = finalKillLine(r, oneOf(r, kNames)); break;
        case 3: s = bedLine(r, oneOf(r, kNames)); break;
        case 4: s = randomBytes(r, pick(r, 40)); break;
        case 5: s = "[MVP++] " + std::string(oneOf(r, kNames)) + ": gg"; break;
        default: s = "Quick Buy"; break;
    }
    if (chance(r, 0.15)) s = formatted(r, s);
    if (chance(r, 0.2)) s = mutate(r, s);
    return s;
}

inline std::string modeText(Rng& r) {
    static const char* const m[] = {"Mode: Doubles", "4v4v4v4", "3v3v3v3", "BEDWARS_EIGHT_ONE", "BEDWARS_EIGHT_TWO", "BEDWARS_FOUR_THREE",
                                    "BEDWARS_FOUR_FOUR", "BEDWARS_TWO_FOUR", "4v4", "Solo", "", "Castle", "doubles", "SOLO 4v4"};
    std::string s = m[pick(r, 14)];
    if (chance(r, 0.2)) s = caseVariant(r, s);
    if (chance(r, 0.1)) s = mutate(r, s);
    return s;
}

inline std::string quickBuyName(Rng& r) {
    static const char* const n[] = {"Quick Buy", "\xC2\xA7" "aQuick Buy", " Quick Buy ", "Quick buy", "Blocks", "", "\xC2\xA7", "Quick Buy\v"};
    std::string s = n[pick(r, 8)];
    if (chance(r, 0.1)) s = mutate(r, s);
    return s;
}

// ── Identity inputs ──────────────────────────────────────────────────────────────────────────

inline std::string hexDigits(Rng& r, std::size_t n, bool upper = false) {
    static const char* lo = "0123456789abcdef";
    static const char* up = "0123456789ABCDEF";
    std::string s;
    for (std::size_t i = 0; i < n; ++i) s.push_back((upper ? up : lo)[pick(r, 16)]);
    return s;
}

// A UUID of version `v` (1 = Hypixel nick), dashed or not, any case.
inline std::string uuidOf(Rng& r, int v) {
    std::string h = hexDigits(r, 32);
    h[12] = static_cast<char>('0' + v);
    if (chance(r, 0.3)) h = caseVariant(r, h);
    if (chance(r, 0.6)) h = h.substr(0, 8) + "-" + h.substr(8, 4) + "-" + h.substr(12, 4) + "-" + h.substr(16, 4) + "-" + h.substr(20);
    return h;
}

inline std::string base64(const std::string& in, bool url) {
    static const char* std64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    static const char* url64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    const char* a = url ? url64 : std64;
    std::string out;
    std::size_t i = 0;
    for (; i + 2 < in.size(); i += 3) {
        const unsigned v = (static_cast<unsigned char>(in[i]) << 16) | (static_cast<unsigned char>(in[i + 1]) << 8) | static_cast<unsigned char>(in[i + 2]);
        out += a[v >> 18 & 63]; out += a[v >> 12 & 63]; out += a[v >> 6 & 63]; out += a[v & 63];
    }
    if (i + 1 == in.size()) {
        const unsigned v = static_cast<unsigned char>(in[i]) << 16;
        out += a[v >> 18 & 63]; out += a[v >> 12 & 63]; out += "==";
    } else if (i + 2 == in.size()) {
        const unsigned v = (static_cast<unsigned char>(in[i]) << 16) | (static_cast<unsigned char>(in[i + 1]) << 8);
        out += a[v >> 18 & 63]; out += a[v >> 12 & 63]; out += a[v >> 6 & 63]; out += "=";
    }
    return out;
}

inline const char* const kPoolHashes[] = {"4c7b0468044bfecacc43d00a3a69335a834b73937688292c20d3988cae58248d",
                                          "04426382d98452d90ef2cdb492af67853ca8542972595351acc6cbf88f51532",
                                          "10e62bc629872c7d91c2f2edb9643b7455e7238a8c9b4074f1c5312ef162ba22"};

// A signed textures value: owner `profileId` (or junk), a skin URL with a pool or other hash.
inline std::string texturesFor(Rng& r, const std::string& ownUuid) {
    if (chance(r, 0.08)) return std::string();
    if (chance(r, 0.05)) return randomBytes(r, pick(r, 30));
    if (chance(r, 0.05)) return base64("[1,2,3]", false);
    std::string owner = chance(r, 0.3) ? ownUuid : chance(r, 0.1) ? std::string("not-a-uuid") : uuidOf(r, 4);
    std::string hash = chance(r, 0.3) ? std::string(oneOf(r, kPoolHashes)) : hexDigits(r, 1 + pick(r, 64));
    if (chance(r, 0.2)) hash = caseVariant(r, hash);
    std::string url = "http://textures.minecraft.net/texture/" + hash;
    if (chance(r, 0.1)) url += "?v=" + std::to_string(pick(r, 9));
    if (chance(r, 0.05)) url = hash;
    if (chance(r, 0.05)) url += "/";
    std::string json = "{";
    if (!chance(r, 0.1)) json += "\"profileId\":\"" + owner + "\",";
    if (!chance(r, 0.1)) json += "\"profileName\":\"" + std::string(oneOf(r, kNames)) + "\",";
    if (chance(r, 0.05)) json += "\"profileId\":42,";
    json += "\"textures\":" + std::string(chance(r, 0.05) ? "[]" : "{\"SKIN\":{\"url\":\"" + url + "\"}}") + "}";
    if (chance(r, 0.05)) json = mutate(r, json);
    std::string b = base64(json, chance(r, 0.2));
    if (chance(r, 0.1)) b.insert(pick(r, b.size() + 1), chance(r, 0.5) ? "\n" : "=");
    return b;
}

// ── Utilities sessions ───────────────────────────────────────────────────────────────────────

// Collects (event, C++ result) pairs.
class Collector : public shadow::ServicesRecorder {
public:
    bool recording() const override { return true; }
    void record(std::string event, std::string result) override { lines.emplace_back(std::move(event), std::move(result)); }
    std::vector<std::pair<std::string, std::string>> lines;
};

// One utilities session: `steps` calls the way UtilitiesRuntime makes them, plus the activity log.
inline void utilitiesSession(Rng& r, shadow::ServicesRecorder& rec, int steps) {
    shadow::AutoWhoMirror who;
    shadow::PartyChatMirror party;
    shadow::QueueMirror queue;
    shadow::ActivityMirror act;
    who.setRecorder(&rec);
    party.setRecorder(&rec);
    queue.setRecorder(&rec);
    act.setRecorder(&rec);
    double t = static_cast<double>(pick(r, 1000000)) + static_cast<double>(pick(r, 1000)) / 7.0;
    int idBase = chance(r, 0.2) ? static_cast<int>(1 + pick(r, 90)) : static_cast<int>(100 + pick(r, 2000000));
    // The services' time limits, and a quarter of a millisecond either side: Auto Who's retry (250)
    // and cooldown (3 000), the party settle and queue analysis delays (600), the queue window (6 000).
    static const double kEdges[] = {249.75, 250.0, 250.25, 599.75, 600.0, 600.25, 2999.75, 3000.0, 3000.25, 5999.75, 6000.0, 6000.25};
    for (int i = 0; i < steps; ++i) {
        const auto dt = pick(r, 24);
        t += dt == 0 ? 0.0 : dt < 15 ? static_cast<double>(pick(r, 900)) + 0.25 * static_cast<double>(pick(r, 4)) : dt < 19 ? 3000.0 + static_cast<double>(pick(r, 7000))
           : dt < 23 ? kEdges[pick(r, 12)] : -static_cast<double>(pick(r, 50));
        switch (pick(r, 33)) {
            case 0: who.setEnabled(chance(r, 0.7)); break;
            case 29: case 30: {
                // Edge probes: the same decision taken again exactly at, and just either side of, a limit.
                const double edge = kEdges[pick(r, 12)];
                who.setEnabled(true);
                const std::string start = whoLine(r);
                who.onChat(start, t, 0.0);
                who.onChat(start, t + edge, 0.0);
                if (who.due(t + edge)) who.markFailed(t + edge);
                who.due(t + edge + kEdges[pick(r, 12)]);
                party.onChat(partyLine(r), t);
                party.onChat(partyLine(r), t);
                party.poll(t + edge);
                queue.setActive(true, t);
                queue.setMaxPartySize(2, t);
                queue.onSpawn(idBase, t);
                queue.onSpawn(idBase + 1, t);
                idBase += 2;
                queue.poll(t + edge);
                queue.onSpawn(idBase++, t + edge);
                queue.poll(t + edge + kEdges[pick(r, 12)]);
                t += edge;
                break;
            }
            case 1: case 2: case 3: {
                static const double delays[] = {0.0, 400.0, 50.0, 3000.0, -100.0};
                who.onChat(chatLine(r), t, delays[pick(r, 5)]);
                break;
            }
            case 4: case 5: {
                if (who.due(t)) {
                    if (chance(r, 0.7)) who.markSent(); else who.markFailed(t);
                }
                break;
            }
            case 6: who.markFailed(t); break;
            case 7: if (chance(r, 0.3)) who.reset(); break;
            case 8: case 9: case 10: party.onChat(chance(r, 0.7) ? partyLine(r) : chatLine(r), t); break;
            case 11: case 12: party.poll(t); break;
            case 13: if (chance(r, 0.2)) party.reset(); break;
            case 14: queue.setActive(chance(r, 0.8), t); break;
            case 15: queue.setMaxPartySize(static_cast<int>(pick(r, 6)), t); break;
            case 16: case 17: case 18: {
                const int run = 1 + static_cast<int>(pick(r, 6));
                for (int k = 0; k < run; ++k) {
                    int id = idBase++;
                    if (chance(r, 0.05)) id = -static_cast<int>(pick(r, 5));
                    if (chance(r, 0.05)) id = idBase - 3;
                    queue.onSpawn(id, t);
                }
                if (chance(r, 0.3)) idBase += static_cast<int>(pick(r, 5));
                break;
            }
            case 19: case 20: queue.poll(t); break;
            case 21: if (chance(r, 0.2)) queue.reset(); break;
            case 22: shadow::recordedMaxPartySize(&rec, modeText(r)); break;
            case 23: shadow::recordedQuickBuy(&rec, quickBuyName(r)); break;
            case 24: act.add(static_cast<utilities::Kind>(pick(r, 4)), chatLine(r), chance(r, 0.3)); break;
            case 25: { static const int maxes[] = {-1, 0, 1, 5, 40, 250}; act.recent(maxes[pick(r, 6)]); break; }
            case 26: { static const int maxes[] = {0, 1, 3, 40}; act.recent(static_cast<utilities::Kind>(pick(r, 4)), maxes[pick(r, 4)]); break; }
            case 27: act.count(static_cast<utilities::Kind>(pick(r, 4))); break;
            case 28: if (chance(r, 0.1)) act.clear(); break;
            default: {
                // The pump's own sequence (UtilitiesRuntime::update): enable, due, poll, active, max, poll.
                who.setEnabled(true);
                who.due(t);
                party.poll(t);
                queue.setActive(true, t);
                queue.setMaxPartySize(shadow::recordedMaxPartySize(&rec, modeText(r)), t);
                queue.poll(t);
                break;
            }
        }
    }
}

// ── Identity sessions ────────────────────────────────────────────────────────────────────────

struct FetchLog {
    std::mutex mu;
    std::vector<std::string> urls;
    std::map<std::string, int> calls;
};

inline std::uint64_t fnv(const std::string& s, std::uint64_t seed) {
    std::uint64_t h = 1469598103934665603ull ^ seed;
    for (unsigned char c : s) { h ^= c; h *= 1099511628211ull; }
    return h;
}

// The scripted transport: a deterministic answer for (url, how many times it was asked, seed).
inline identity::Service::Fetch scriptedFetcher(FetchLog& log, std::uint64_t seed) {
    return [&log, seed](const std::string& url, int& status, std::string& body, std::string& error) {
        int n;
        {
            std::lock_guard<std::mutex> lk(log.mu);
            log.urls.push_back(url);
            n = log.calls[url]++;
        }
        Rng r(fnv(url, seed) + static_cast<std::uint64_t>(n));
        status = 200;
        body.clear();
        error.clear();
        const auto roll = pick(r, 100);
        if (roll < 6) { status = 0; error = "request failed (error 12002)"; return false; }
        if (roll < 9) { status = 0; error.clear(); return false; }
        const bool mojang = url.find("sessionserver") != std::string::npos;
        static const int statuses[] = {204, 404, 429, 500, 401, 403, 302};
        if (roll < 13) { status = statuses[pick(r, 7)]; return true; }
        if (roll < 16) { body = randomBytes(r, pick(r, 40)); return true; }
        if (mojang) {
            const std::string id = url.substr(url.rfind('/') + 1);
            switch (pick(r, 6)) {
                case 0: body = "{\"id\":\"" + id + "\",\"name\":\"" + std::string(oneOf(r, kNames)) + "\"}"; break;
                case 1: body = "{\"name\":\"\",\"id\":\"" + id + "\"}"; break;
                case 2: body = "{\"id\":\"zz\",\"name\":\"" + caseVariant(r, oneOf(r, kNames)) + "\",\"name\":\"Dup\"}"; break;
                case 3: body = "[\"name\"]"; break;
                case 4: body = "{\"name\":7}"; break;
                default: body = "{\"id\":\"" + id + "\",\"name\":\"" + std::string(oneOf(r, kNames)) + "\",\"properties\":[]}"; break;
            }
        } else {
            static const char* const cand[] = {"Alpha", "ALPHA", "alpha", "Bravo", "bRAVO", "Charlie"};
            std::string items;
            const auto k = 1 + pick(r, 4);
            for (std::uint64_t i = 0; i < k; ++i) {
                static const char* const dist[] = {"0", "0", "-1", "5", "\"0\"", "null", "0.0", "-0", "1e-300"};
                if (i) items += ",";
                items += "{\"name\":\"" + std::string(cand[pick(r, 6)]) + "\",\"distance\":" + dist[pick(r, 9)] + "}";
            }
            switch (pick(r, 4)) {
                case 0: body = "{\"success\":true,\"data\":[" + items + "]}"; break;
                case 1: body = "{\"data\":{\"nested\":[" + items + "],\"name\":\"Echo\",\"distance\":0}}"; break;
                case 2: body = "[" + items + "]"; break;
                default: body = "{\"success\":false}"; break;
            }
        }
        if (chance(r, 0.05)) body = mutate(r, body);
        return true;
    };
}

struct Player {
    std::string key, name, uuid, textures;
};

// How an identity session runs (RUST_PLAN.md P7A, P7_PLAN.md V1-V4).
struct SessionOptions {
    // false: the C++ service with a tap drives (P6, and 1.0-dev.22 in the game). true: the services
    // switch — a façade driven by the Rust identity service through ABI 4 (the scripted fetcher as its
    // transport), with the C++ standby beside it; what is recorded is the Rust service's tap.
    bool rust = false;
    // Both: one counting clock instead of the wall clock, so that a C++-driven and a Rust-driven run of
    // the same quiescent session can be compared line for line.
    bool countingClock = false;
    // Rust: the driver's status at the end, and whether the view equalled the Rust state at the end.
    shadow::ServicesDriverStatus* status = nullptr;
    bool* viewExact = nullptr;
};

// One identity session on a fresh service: every section's (event, result) lands in `rec` in mutex
// order, then "id.final" after the worker stopped. Returns false if the worker never went idle
// (quiescent mode), or (Rust) if the driver stopped driving.
inline bool identitySession(Rng& r, shadow::ServicesRecorder& rec, FetchLog& log, std::uint64_t seed, int actions, bool quiescent,
                            std::string* why = nullptr, const SessionOptions& opt = {}) {
    identity::registerSettings();
    auto& S = Settings::instance();
    auto setb = [&](const char* k, bool v) { S.find(k)->set(v ? 1.0 : 0.0); };
    setb("identity.skinDenick", !chance(r, 0.1));
    setb("identity.autoLookup", !chance(r, 0.2));
    setb("identity.numberDenick", chance(r, 0.8));
    setb("identity.announce", !chance(r, 0.2));
    S.find("identity.bordicKey")->setText(chance(r, 0.15) ? std::string() : chance(r, 0.2) ? std::string("k e/y&=+%\xC3\xA9") : "test-key");

    const int pauseMs = static_cast<int>(pick(r, 3));
    std::unique_ptr<identity::Service> svc = ServicesAccess::makeService(pauseMs);
    auto ticks = std::make_shared<std::atomic<std::uint64_t>>(0);
    auto counting = [ticks] { return 1.7e12 + static_cast<double>(ticks->fetch_add(1)); };
    std::mutex tapMu;
    std::atomic<int> taken{0}, done{0};
    std::vector<std::pair<std::string, std::string>> tapped;
    auto collect = [&](std::string ev, std::string res) {
        if (res.rfind("id.job 1 ", 0) == 0) ++taken;
        if (res.rfind("id.done ", 0) == 0) ++done;
        std::lock_guard<std::mutex> lk(tapMu);
        tapped.emplace_back(std::move(ev), std::move(res));
    };
    std::unique_ptr<shadow::ServicesDriver> driver;
    if (opt.rust) {
        driver = std::make_unique<shadow::ServicesDriver>();
        driver->setListenerForTests([&](const std::string& e, const std::string& res) { collect(e, res); });
        shadow::IdentityHooks hooks;
        hooks.config = [] { return identity::currentConfig(); };
        hooks.fetch = scriptedFetcher(log, seed);
        if (opt.countingClock) hooks.clock = counting;
        hooks.pauseMs = static_cast<unsigned>(pauseMs);
        if (!driver->start(true, svc.get(), std::string(), std::move(hooks))) {
            if (why) *why = "the Rust services could not start: " + driver->status().reason;
            return false;
        }
    } else {
        if (opt.countingClock) ServicesAccess::setClock(*svc, counting);
        svc->setTap([&](const identity::TapEvent& e, const identity::Service& s) {
            std::string ev, res;
            shadow::identityLines(e, s, ev, res);
            collect(std::move(ev), std::move(res));
        });
        svc->setFetcher(scriptedFetcher(log, seed));
    }
    auto idle = [&] { return ServicesAccess::queuedJobs(*svc) == 0 && taken.load() == done.load(); };
    auto settle = [&]() -> bool {
        for (int i = 0; i < 4000; ++i) {
            if (idle()) return true;
            std::this_thread::sleep_for(std::chrono::microseconds(500));
        }
        return false;
    };

    std::vector<Player> players;
    const int n = 2 + static_cast<int>(pick(r, 10));
    for (int i = 0; i < n; ++i) {
        Player p;
        p.name = chance(r, 0.1) ? std::string() : std::string(oneOf(r, kNames));
        const int v = chance(r, 0.6) ? 1 : chance(r, 0.8) ? 4 : static_cast<int>(pick(r, 10));
        p.uuid = chance(r, 0.05) ? std::string("bad-uuid") : uuidOf(r, v);
        p.key = chance(r, 0.1) ? "name:" + p.name : chance(r, 0.03) ? std::string() : p.uuid;
        p.textures = texturesFor(r, p.uuid);
        players.push_back(p);
    }
    bool ok = true;
    for (int a = 0; a < actions && ok; ++a) {
        Player& p = players[pick(r, players.size())];
        switch (pick(r, 14)) {
            case 0: case 1: case 2: svc->observe(p.key, p.name, p.uuid, p.textures); break;
            case 12: case 13: {
                // Both counters of one player, one after the other (the number denicker's intersection).
                // Quiescent: the worker finishes the first lookup before the second line (otherwise
                // which comes first is a race; free-running sessions keep it).
                const std::string finals = finalKillLine(r, caseVariant(r, p.name));
                const std::string beds = bedLine(r, caseVariant(r, p.name));
                svc->onChatLine(finals);
                if (driver) driver->flush();
                if (quiescent && !settle()) { ok = false; if (why) *why = "the worker never went idle"; }
                svc->onChatLine(beds);
                break;
            }
            case 3: {
                // Seen again: a new name, other textures, or the same.
                if (chance(r, 0.3)) p.name = oneOf(r, kNames);
                if (chance(r, 0.3)) p.textures = texturesFor(r, p.uuid);
                svc->observe(p.key, caseVariant(r, p.name), p.uuid, p.textures);
                break;
            }
            case 4: svc->requestSkinLookup(chance(r, 0.9) ? p.key : std::string("missing")); break;
            case 5: case 6: svc->onChatLine(finalKillLine(r, chance(r, 0.8) ? caseVariant(r, p.name) : std::string(oneOf(r, kNames)))); break;
            case 7: case 8: svc->onChatLine(bedLine(r, chance(r, 0.8) ? caseVariant(r, p.name) : std::string(oneOf(r, kNames)))); break;
            case 9: svc->onChatLine(chatLine(r)); break;
            case 10: if (chance(r, 0.3)) svc->resetGame(); else svc->takeAnnouncements(); break;
            default: {
                static const char* const keys[] = {"identity.skinDenick", "identity.autoLookup", "identity.numberDenick", "identity.announce"};
                if (chance(r, 0.8)) setb(keys[pick(r, 4)], chance(r, 0.7));
                else S.find("identity.bordicKey")->setText(chance(r, 0.5) ? std::string() : std::string("test-key"));
                break;
            }
        }
        if (driver) driver->flush();   // the pump: the standby replays and compares
        if (quiescent) {
            if (!settle()) { ok = false; if (why) *why = "the worker never went idle"; }
        } else if (chance(r, 0.2)) {
            std::this_thread::sleep_for(std::chrono::microseconds(pick(r, 3000)));
        }
    }
    if (ok && !settle()) { ok = false; if (why) *why = "the worker never went idle at the end"; }
    svc->takeAnnouncements();
    svc->stop();
    std::string ev, res;
    if (driver) {
        driver->flush();
        std::uint64_t all = 0;
        driver->identityForTests().digest(all);
        ev = "id.final";
        res = "id.final " + shadow::tokDigest(all);
        if (opt.viewExact) *opt.viewExact = ServicesAccess::identityFull(*svc) == all;
        const shadow::ServicesDriverStatus st = driver->status();
        if (opt.status) *opt.status = st;
        if (st.driver != shadow::ServicesDriverStatus::Rust) {
            ok = false;
            if (why) *why = "the C++ services took over: " + st.reason;
        }
        driver->shutdown();
    } else {
        svc->setTap(nullptr);
        shadow::identityFinal(*svc, ev, res);
    }
    for (auto& [e2, r2] : tapped) rec.record(std::move(e2), std::move(r2));
    rec.record(ev, res);
    return ok;
}

}  // namespace vigil::test
