// Vigil — the services script, C++ side (services_script.h; twin of vigil-services script.rs).

#include "services_script.h"

#include <cstdio>
#include <cstring>

namespace vigil::shadow {

std::string tokBool(bool b) { return b ? "1" : "0"; }

std::string tokNum(double v) {
    std::uint64_t bits;
    std::memcpy(&bits, &v, sizeof bits);
    char buf[24];
    std::snprintf(buf, sizeof buf, "x%016llx", static_cast<unsigned long long>(bits));
    return buf;
}

std::string tokBytes(const std::string& s) {
    if (s.empty()) return "-";
    static const char* hex = "0123456789abcdef";
    std::string out;
    out.reserve(s.size() * 2);
    for (unsigned char c : s) {
        out.push_back(hex[c >> 4]);
        out.push_back(hex[c & 15]);
    }
    return out;
}

std::string tokDigest(std::uint64_t v) {
    char buf[24];
    std::snprintf(buf, sizeof buf, "d%016llx", static_cast<unsigned long long>(v));
    return buf;
}

std::string tokCfg(const identity::Config& c) {
    return tokBool(c.skinDenick) + " " + tokBool(c.autoLookup) + " " + tokBool(c.numberDenick) + " " + tokBool(c.announce) + " " +
           tokBytes(c.bordicKey);
}

namespace {

int hexValue(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

// The tokens of one line, read in order; any malformed token makes the whole read fail.
class Reader {
public:
    explicit Reader(const std::string& line) {
        std::size_t a = 0;
        for (;;) {
            const std::size_t b = line.find(' ', a);
            t_.push_back(line.substr(a, b == std::string::npos ? std::string::npos : b - a));
            if (b == std::string::npos) break;
            a = b + 1;
        }
    }
    bool ok() const { return ok_; }
    bool done() const { return ok_ && i_ == t_.size(); }
    std::size_t left() const { return t_.size() - i_; }
    std::string word() {
        if (i_ >= t_.size()) {
            ok_ = false;
            return {};
        }
        return t_[i_++];
    }
    bool boolean() {
        const std::string w = word();
        if (w != "0" && w != "1") ok_ = false;
        return w == "1";
    }
    long long integer() {
        const std::string w = word();
        if (w.empty() || w.size() > 20) {
            ok_ = false;
            return 0;
        }
        std::size_t k = w[0] == '-' ? 1 : 0;
        if (k == w.size()) ok_ = false;
        long long v = 0;
        for (; k < w.size(); ++k) {
            if (w[k] < '0' || w[k] > '9') {
                ok_ = false;
                return 0;
            }
            v = v * 10 + (w[k] - '0');
        }
        return w[0] == '-' ? -v : v;
    }
    std::string bytes() {
        const std::string w = word();
        if (w == "-") return {};
        if (w.size() % 2) {
            ok_ = false;
            return {};
        }
        std::string out;
        out.reserve(w.size() / 2);
        for (std::size_t k = 0; k < w.size(); k += 2) {
            const int a = hexValue(w[k]), b = hexValue(w[k + 1]);
            if (a < 0 || b < 0) {
                ok_ = false;
                return {};
            }
            out.push_back(static_cast<char>(a << 4 | b));
        }
        return out;
    }
    std::uint64_t hex64(char prefix) {
        const std::string w = word();
        if (w.size() != 17 || w[0] != prefix) {
            ok_ = false;
            return 0;
        }
        std::uint64_t v = 0;
        for (std::size_t k = 1; k < 17; ++k) {
            const int d = hexValue(w[k]);
            if (d < 0) {
                ok_ = false;
                return 0;
            }
            v = v << 4 | static_cast<std::uint64_t>(d);
        }
        return v;
    }
    double num() {
        const std::uint64_t bits = hex64('x');
        double v;
        std::memcpy(&v, &bits, sizeof v);
        return v;
    }

private:
    std::vector<std::string> t_;
    std::size_t i_ = 0;
    bool ok_ = true;
};

// A result line with no value but its digest: "<op> <digest>".
bool readUnit(const std::string& line, const char* op) {
    Reader r(line);
    const bool same = r.word() == op;
    r.hex64('d');
    return same && r.done();
}

// "<op> <bool> <digest>".
bool readBool(const std::string& line, const char* op, bool& out) {
    Reader r(line);
    const bool same = r.word() == op;
    out = r.boolean();
    r.hex64('d');
    return same && r.done();
}

// One call answered by the Rust services (P7A_COMPLETION_PLAN.md §3.2): the value read from the
// result line, or `idle` when nothing answers or the line cannot be read (reported).
template <class T, class Parse>
T ask(ServicesCaller* c, const std::string& event, T idle, Parse parse) {
    if (!c) return idle;
    const std::string got = c->call(event);
    if (got.empty()) return idle;
    T value{};
    if (parse(got, value)) return value;
    c->unreadable(event, got);
    return idle;
}

void askUnit(ServicesCaller* c, const std::string& event, const char* op) {
    ask<bool>(c, event, false, [op](const std::string& got, bool& v) {
        v = true;
        return readUnit(got, op);
    });
}

bool readPoll(const std::string& line, std::vector<utilities::PartyAnnouncement>& out) {
    Reader r(line);
    if (r.word() != "pc.poll") return false;
    const long long n = r.integer();
    if (!r.ok() || n < 0 || static_cast<std::size_t>(n) > r.left()) return false;
    for (long long i = 0; i < n && r.ok(); ++i) {
        utilities::PartyAnnouncement a;
        a.joined = r.boolean();
        a.size = static_cast<int>(r.integer());
        const long long k = r.integer();
        if (!r.ok() || k < 0 || static_cast<std::size_t>(k) > r.left()) return false;
        for (long long j = 0; j < k; ++j) a.names.push_back(r.bytes());
        out.push_back(std::move(a));
    }
    r.hex64('d');
    return r.done();
}

bool readQueue(const std::string& line, utilities::QueueResult& out) {
    Reader r(line);
    if (r.word() != "qp.poll") return false;
    out.requeueSuggested = r.boolean();
    const long long n = r.integer();
    if (!r.ok() || n < 0 || static_cast<std::size_t>(n) > r.left()) return false;
    for (long long i = 0; i < n && r.ok(); ++i) {
        utilities::QueueParty p;
        p.size = static_cast<int>(r.integer());
        p.minId = static_cast<int>(r.integer());
        p.maxId = static_cast<int>(r.integer());
        out.parties.push_back(p);
    }
    r.hex64('d');
    return r.done();
}

// "<op> <a> <b>" (aw.state: two booleans; qp.state: a boolean and an integer).
struct Pair {
    bool first = false;
    long long second = 0;
};

bool readState(const std::string& line, const char* op, bool secondIsBool, Pair& out) {
    Reader r(line);
    const bool same = r.word() == op;
    out.first = r.boolean();
    out.second = secondIsBool ? (r.boolean() ? 1 : 0) : r.integer();
    return same && r.done();
}

}  // namespace

// ── Utilities ────────────────────────────────────────────────────────────────────────────────

void AutoWhoClient::setEnabled(bool on) { askUnit(caller_, "aw.enable " + tokBool(on), "aw.enable"); }

bool AutoWhoClient::onChat(const std::string& cleanLine, double nowMs, double delayMs) {
    return ask<bool>(caller_, "aw.chat " + tokBytes(cleanLine) + " " + tokNum(nowMs) + " " + tokNum(delayMs), false,
                     [](const std::string& got, bool& v) { return readBool(got, "aw.chat", v); });
}

bool AutoWhoClient::due(double nowMs) {
    return ask<bool>(caller_, "aw.due " + tokNum(nowMs), false, [](const std::string& got, bool& v) { return readBool(got, "aw.due", v); });
}

void AutoWhoClient::markSent() { askUnit(caller_, "aw.sent", "aw.sent"); }

void AutoWhoClient::markFailed(double nowMs) { askUnit(caller_, "aw.failed " + tokNum(nowMs), "aw.failed"); }

void AutoWhoClient::reset() { askUnit(caller_, "aw.reset", "aw.reset"); }

bool AutoWhoClient::enabled() {
    return ask<Pair>(caller_, "aw.state", Pair{}, [](const std::string& got, Pair& v) { return readState(got, "aw.state", true, v); }).first;
}

bool AutoWhoClient::pending() {
    return ask<Pair>(caller_, "aw.state", Pair{}, [](const std::string& got, Pair& v) { return readState(got, "aw.state", true, v); }).second != 0;
}

void PartyChatClient::onChat(const std::string& cleanLine, double nowMs) {
    askUnit(caller_, "pc.chat " + tokBytes(cleanLine) + " " + tokNum(nowMs), "pc.chat");
}

std::vector<utilities::PartyAnnouncement> PartyChatClient::poll(double nowMs) {
    return ask<std::vector<utilities::PartyAnnouncement>>(caller_, "pc.poll " + tokNum(nowMs), {},
                                                          [](const std::string& got, std::vector<utilities::PartyAnnouncement>& v) {
                                                              return readPoll(got, v);
                                                          });
}

void PartyChatClient::reset() { askUnit(caller_, "pc.reset", "pc.reset"); }

void QueueClient::setActive(bool active, double nowMs) {
    askUnit(caller_, "qp.active " + tokBool(active) + " " + tokNum(nowMs), "qp.active");
}

bool QueueClient::active() {
    return ask<Pair>(caller_, "qp.state", Pair{}, [](const std::string& got, Pair& v) { return readState(got, "qp.state", false, v); }).first;
}

void QueueClient::setMaxPartySize(int n, double nowMs) { askUnit(caller_, "qp.max " + std::to_string(n) + " " + tokNum(nowMs), "qp.max"); }

int QueueClient::maxPartySize() {
    return static_cast<int>(
        ask<Pair>(caller_, "qp.state", Pair{}, [](const std::string& got, Pair& v) { return readState(got, "qp.state", false, v); }).second);
}

void QueueClient::onSpawn(int entityId, double nowMs) {
    askUnit(caller_, "qp.spawn " + std::to_string(entityId) + " " + tokNum(nowMs), "qp.spawn");
}

utilities::QueueResult QueueClient::poll(double nowMs) {
    return ask<utilities::QueueResult>(caller_, "qp.poll " + tokNum(nowMs), {},
                                       [](const std::string& got, utilities::QueueResult& v) { return readQueue(got, v); });
}

void QueueClient::reset() { askUnit(caller_, "qp.reset", "qp.reset"); }

int maxPartySizeFromMode(ServicesCaller* caller, const std::string& modeText) {
    return ask<int>(caller, "fn.mode " + tokBytes(modeText), 0, [](const std::string& got, int& v) {
        Reader r(got);
        const bool same = r.word() == "fn.mode";
        v = static_cast<int>(r.integer());
        return same && r.done();
    });
}

bool isQuickBuyMenu(ServicesCaller* caller, const std::string& firstSlotName) {
    return ask<bool>(caller, "fn.quickbuy " + tokBytes(firstSlotName), false, [](const std::string& got, bool& v) {
        Reader r(got);
        const bool same = r.word() == "fn.quickbuy";
        v = r.boolean();
        return same && r.done();
    });
}

// ── Masking ──────────────────────────────────────────────────────────────────────────────────

namespace {

std::vector<std::string> split(const std::string& line) {
    std::vector<std::string> t;
    std::size_t a = 0;
    for (;;) {
        const std::size_t b = line.find(' ', a);
        t.push_back(line.substr(a, b == std::string::npos ? std::string::npos : b - a));
        if (b == std::string::npos) break;
        a = b + 1;
    }
    return t;
}

std::string join(const std::vector<std::string>& t) {
    std::string s;
    for (std::size_t i = 0; i < t.size(); ++i) s += (i ? " " : "") + t[i];
    return s;
}

std::string unhex(const std::string& h) {
    if (h == "-") return {};
    std::string out;
    auto v = [](char c) { return c >= 'a' ? c - 'a' + 10 : c >= 'A' ? c - 'A' + 10 : c - '0'; };
    for (std::size_t i = 0; i + 1 < h.size(); i += 2) out.push_back(static_cast<char>(v(h[i]) << 4 | v(h[i + 1])));
    return out;
}

}  // namespace

std::string maskSecrets(const std::string& line) {
    std::vector<std::string> t = split(line);
    if (t.empty()) return line;
    const std::string& op = t[0];
    // The key is the last token of <cfg>; its position in each event that carries a <cfg>.
    std::size_t keyAt = 0;
    if (op == "id.observe" && t.size() == 11) keyAt = 9;
    else if ((op == "id.request" || op == "id.chat") && t.size() == 7) keyAt = 6;
    else if (op == "id.done" && t.size() == 11 && t[1].size() == 1) keyAt = 9;
    else if (op == "id.begin" && t.size() == 3 && t[2][0] == 'x') keyAt = 1;   // the event, not the result
    if (keyAt && t[keyAt] != "-") t[keyAt] = "<masked>";
    if (op == "id.begin" && t.size() == 3 && t[2][0] == 'd') {
        // The result: the URL, whose key= parameter is masked.
        std::string url = unhex(t[1]);
        const std::size_t k = url.find("?key=");
        if (k != std::string::npos) {
            const std::size_t end = url.find('&', k);
            url = url.substr(0, k + 5) + "<masked>" + (end == std::string::npos ? std::string() : url.substr(end));
        }
        t[1] = tokBytes(url);
    }
    return join(t);
}

// ── The identity service's views ─────────────────────────────────────────────────────────────

namespace {

bool readJob(Reader& r, identity::JobInfo& j) {
    const long long type = r.integer();
    if (type != 0 && type != 1) return false;
    j.type = static_cast<int>(type);
    j.key = r.bytes();
    j.arg = r.bytes();
    j.kind = r.bytes();
    return r.ok();
}

bool readCount(Reader& r, std::size_t& n) {
    const long long v = r.integer();
    if (!r.ok() || v < 0 || static_cast<std::size_t>(v) > r.left()) return false;
    n = static_cast<std::size_t>(v);
    return true;
}

template <class E>
bool readEnum(Reader& r, E& out, int max) {
    const long long v = r.integer();
    if (!r.ok() || v < 0 || v > max) return false;
    out = static_cast<E>(v);
    return true;
}

}  // namespace

bool decodeView(const std::string& lines, identity::ViewUpdate& out) {
    out = identity::ViewUpdate{};
    bool globals = false;
    std::size_t a = 0;
    while (a < lines.size()) {
        std::size_t b = lines.find('\n', a);
        if (b == std::string::npos) b = lines.size();
        const std::string line = lines.substr(a, b - a);
        a = b + 1;
        if (line.empty()) continue;
        Reader r(line);
        const std::string op = r.word();
        if (op == "vfull") {
            out.full = true;
        } else if (op == "vg") {
            globals = true;
            out.requests = static_cast<int>(r.integer());
            out.failures = static_cast<int>(r.integer());
            out.lastError = r.bytes();
            out.lastRequestMs = r.num();
            std::size_t n = 0;
            if (!readCount(r, n)) return false;
            for (std::size_t i = 0; i < n; ++i) {
                identity::JobInfo j;
                if (!readJob(r, j)) return false;
                out.jobs.push_back(std::move(j));
            }
            if (!readCount(r, n)) return false;
            for (std::size_t i = 0; i < n; ++i) out.announcements.push_back(r.bytes());
            out.inFlight = r.boolean();
            if (out.inFlight && !readJob(r, out.inFlightJob)) return false;
            r.integer();   // the number of profiles and the size of the name index: the digest checks them
            r.integer();
        } else if (op == "vp") {
            identity::ViewUpdate::Entry e;
            e.key = r.bytes();
            e.exists = r.boolean();
            if (e.exists) {
                identity::Profile& p = e.profile;
                p.key = r.bytes();
                p.name = r.bytes();
                p.uuid = r.bytes();
                p.uuidVersion = static_cast<int>(r.integer());
                p.nicked = r.boolean();
                p.textures.skinUrl = r.bytes();
                p.textures.skinHash = r.bytes();
                p.textures.profileId = r.bytes();
                p.textures.profileName = r.bytes();
                if (!readEnum(r, p.skin, 3) || !readEnum(r, p.skinLookup, 4)) return false;
                p.realName = r.bytes();
                p.realUuid = r.bytes();
                p.skinNote = r.bytes();
                if (!readEnum(r, p.numberLookup, 4)) return false;
                p.finalsNumber = r.bytes();
                p.bedsNumber = r.bytes();
                p.finalsChecked = r.boolean();
                p.bedsChecked = r.boolean();
                std::size_t n = 0;
                if (!readCount(r, n)) return false;
                for (std::size_t i = 0; i < n; ++i) p.candidates.push_back(r.bytes());
                p.numberNote = r.bytes();
                p.updatedMs = r.num();
            }
            out.profiles.push_back(std::move(e));
        } else if (op == "vn") {
            identity::ViewUpdate::Name n;
            n.name = r.bytes();
            n.exists = r.boolean();
            if (n.exists) n.key = r.bytes();
            out.names.push_back(std::move(n));
        } else {
            return false;
        }
        if (!r.done()) return false;
    }
    return globals;
}

bool resultDigest(const std::string& result, std::uint64_t& out) {
    const std::size_t sp = result.rfind(' ');
    Reader r(sp == std::string::npos ? result : result.substr(sp + 1));
    out = r.hex64('d');
    return r.done();
}

}  // namespace vigil::shadow
