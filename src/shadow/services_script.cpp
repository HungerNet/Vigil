// Vigil — the services script, C++ side (services_script.h; twin of vigil-services script.rs).

#include "services_script.h"

#include "services_access.h"

#include <cctype>
#include <cstdio>
#include <cstring>
#include <mutex>
#include <optional>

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

// ── Reading result and event lines (the services switch) ─────────────────────────────────────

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
    // A clock value or "-" (the section read none).
    bool optNum(double& v) {
        if (i_ < t_.size() && t_[i_] == "-") {
            ++i_;
            v = 0.0;
            return false;
        }
        v = num();
        return true;
    }
    identity::Config cfg() {
        identity::Config c;
        c.skinDenick = boolean();
        c.autoLookup = boolean();
        c.numberDenick = boolean();
        c.announce = boolean();
        c.bordicKey = bytes();
        return c;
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

bool readBool(const std::string& line, const char* op, bool& out) {
    Reader r(line);
    const bool same = r.word() == op;
    out = r.boolean();
    r.hex64('d');
    return same && r.done();
}

// Runs one call with the Rust services driving (P7_PLAN.md §3.2): the C++ object first when it
// stands by, then the Rust services; the value is read from the Rust result line unless the C++
// object must answer (a take-over, or a result that cannot be read — reported).
template <class T, class Call, class Line, class Parse>
T driven(ServicesRecorder* rec, const std::string& event, Call call, Line line, Parse parse) {
    std::optional<T> cpp;
    std::string cppLine;
    if (rec->standby()) {
        cpp = call();
        cppLine = line(*cpp);
    }
    const std::string got = rec->drive(event, cppLine);
    if (!got.empty()) {
        T value{};
        if (parse(got, value)) return value;
        rec->failed("an unreadable Rust result (" + event.substr(0, event.find(' ')) + ")");
    }
    if (!cpp) cpp = call();
    return *cpp;
}

// The same for a call without a value.
template <class Call, class Line>
void drivenUnit(ServicesRecorder* rec, const std::string& event, const char* op, Call call, Line line) {
    driven<bool>(
        rec, event, [&] { call(); return true; }, [&](bool) { return line(); },
        [&](const std::string& got, bool& v) { v = true; return readUnit(got, op); });
}

}  // namespace

// ── Utilities ────────────────────────────────────────────────────────────────────────────────

void AutoWhoMirror::put(std::string event, std::string result) {
    rec_->record(std::move(event), std::move(result) + " " + tokDigest(ServicesAccess::autoWho(a_)));
}

void AutoWhoMirror::setEnabled(bool on) {
    if (rec_ && rec_->driving()) {
        drivenUnit(rec_, "aw.enable " + tokBool(on), "aw.enable", [&] { a_.setEnabled(on); },
                   [&] { return "aw.enable " + tokDigest(ServicesAccess::autoWho(a_)); });
        return;
    }
    a_.setEnabled(on);
    if (rec_ && rec_->recording()) put("aw.enable " + tokBool(on), "aw.enable");
}

bool AutoWhoMirror::onChat(const std::string& cleanLine, double nowMs, double delayMs) {
    if (rec_ && rec_->driving()) {
        return driven<bool>(
            rec_, "aw.chat " + tokBytes(cleanLine) + " " + tokNum(nowMs) + " " + tokNum(delayMs),
            [&] { return a_.onChat(cleanLine, nowMs, delayMs); },
            [&](bool r) { return "aw.chat " + tokBool(r) + " " + tokDigest(ServicesAccess::autoWho(a_)); },
            [](const std::string& got, bool& v) { return readBool(got, "aw.chat", v); });
    }
    const bool r = a_.onChat(cleanLine, nowMs, delayMs);
    if (rec_ && rec_->recording()) put("aw.chat " + tokBytes(cleanLine) + " " + tokNum(nowMs) + " " + tokNum(delayMs), "aw.chat " + tokBool(r));
    return r;
}

bool AutoWhoMirror::due(double nowMs) {
    if (rec_ && rec_->driving()) {
        return driven<bool>(
            rec_, "aw.due " + tokNum(nowMs), [&] { return a_.due(nowMs); },
            [&](bool r) { return "aw.due " + tokBool(r) + " " + tokDigest(ServicesAccess::autoWho(a_)); },
            [](const std::string& got, bool& v) { return readBool(got, "aw.due", v); });
    }
    const bool r = a_.due(nowMs);
    if (rec_ && rec_->recording()) put("aw.due " + tokNum(nowMs), "aw.due " + tokBool(r));
    return r;
}

void AutoWhoMirror::markSent() {
    if (rec_ && rec_->driving()) {
        drivenUnit(rec_, "aw.sent", "aw.sent", [&] { a_.markSent(); }, [&] { return "aw.sent " + tokDigest(ServicesAccess::autoWho(a_)); });
        return;
    }
    a_.markSent();
    if (rec_ && rec_->recording()) put("aw.sent", "aw.sent");
}

void AutoWhoMirror::markFailed(double nowMs) {
    if (rec_ && rec_->driving()) {
        drivenUnit(rec_, "aw.failed " + tokNum(nowMs), "aw.failed", [&] { a_.markFailed(nowMs); },
                   [&] { return "aw.failed " + tokDigest(ServicesAccess::autoWho(a_)); });
        return;
    }
    a_.markFailed(nowMs);
    if (rec_ && rec_->recording()) put("aw.failed " + tokNum(nowMs), "aw.failed");
}

void AutoWhoMirror::reset() {
    if (rec_ && rec_->driving()) {
        drivenUnit(rec_, "aw.reset", "aw.reset", [&] { a_.reset(); }, [&] { return "aw.reset " + tokDigest(ServicesAccess::autoWho(a_)); });
        return;
    }
    a_.reset();
    if (rec_ && rec_->recording()) put("aw.reset", "aw.reset");
}

void PartyChatMirror::onChat(const std::string& cleanLine, double nowMs) {
    if (rec_ && rec_->driving()) {
        drivenUnit(rec_, "pc.chat " + tokBytes(cleanLine) + " " + tokNum(nowMs), "pc.chat", [&] { p_.onChat(cleanLine, nowMs); },
                   [&] { return "pc.chat " + tokDigest(ServicesAccess::partyChat(p_)); });
        return;
    }
    p_.onChat(cleanLine, nowMs);
    if (rec_ && rec_->recording()) {
        rec_->record("pc.chat " + tokBytes(cleanLine) + " " + tokNum(nowMs), "pc.chat " + tokDigest(ServicesAccess::partyChat(p_)));
    }
}

namespace {

std::string pollLine(const std::vector<utilities::PartyAnnouncement>& out) {
    std::string r = "pc.poll " + std::to_string(out.size());
    for (const auto& a : out) {
        r += " " + tokBool(a.joined) + " " + std::to_string(a.size) + " " + std::to_string(a.names.size());
        for (const auto& n : a.names) r += " " + tokBytes(n);
    }
    return r;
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

std::string queueLine(const utilities::QueuePartyDetector::Result& r) {
    std::string s = "qp.poll " + tokBool(r.requeueSuggested) + " " + std::to_string(r.parties.size());
    for (const auto& p : r.parties) s += " " + std::to_string(p.size) + " " + std::to_string(p.minId) + " " + std::to_string(p.maxId);
    return s;
}

bool readQueue(const std::string& line, utilities::QueuePartyDetector::Result& out) {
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

}  // namespace

std::vector<utilities::PartyAnnouncement> PartyChatMirror::poll(double nowMs) {
    if (rec_ && rec_->driving()) {
        return driven<std::vector<utilities::PartyAnnouncement>>(
            rec_, "pc.poll " + tokNum(nowMs), [&] { return p_.poll(nowMs); },
            [&](const std::vector<utilities::PartyAnnouncement>& out) { return pollLine(out) + " " + tokDigest(ServicesAccess::partyChat(p_)); },
            [](const std::string& got, std::vector<utilities::PartyAnnouncement>& v) { return readPoll(got, v); });
    }
    auto out = p_.poll(nowMs);
    if (rec_ && rec_->recording()) rec_->record("pc.poll " + tokNum(nowMs), pollLine(out) + " " + tokDigest(ServicesAccess::partyChat(p_)));
    return out;
}

void PartyChatMirror::reset() {
    if (rec_ && rec_->driving()) {
        drivenUnit(rec_, "pc.reset", "pc.reset", [&] { p_.reset(); }, [&] { return "pc.reset " + tokDigest(ServicesAccess::partyChat(p_)); });
        return;
    }
    p_.reset();
    if (rec_ && rec_->recording()) rec_->record("pc.reset", "pc.reset " + tokDigest(ServicesAccess::partyChat(p_)));
}

void QueueMirror::setActive(bool active, double nowMs) {
    const std::string ev = "qp.active " + tokBool(active) + " " + tokNum(nowMs);
    if (rec_ && rec_->driving()) {
        drivenUnit(rec_, ev, "qp.active", [&] { q_.setActive(active, nowMs); }, [&] { return "qp.active " + tokDigest(ServicesAccess::queue(q_)); });
        return;
    }
    q_.setActive(active, nowMs);
    if (rec_ && rec_->recording()) rec_->record(ev, "qp.active " + tokDigest(ServicesAccess::queue(q_)));
}

void QueueMirror::setMaxPartySize(int n, double nowMs) {
    const std::string ev = "qp.max " + std::to_string(n) + " " + tokNum(nowMs);
    if (rec_ && rec_->driving()) {
        drivenUnit(rec_, ev, "qp.max", [&] { q_.setMaxPartySize(n, nowMs); }, [&] { return "qp.max " + tokDigest(ServicesAccess::queue(q_)); });
        return;
    }
    q_.setMaxPartySize(n, nowMs);
    if (rec_ && rec_->recording()) rec_->record(ev, "qp.max " + tokDigest(ServicesAccess::queue(q_)));
}

void QueueMirror::onSpawn(int entityId, double nowMs) {
    const std::string ev = "qp.spawn " + std::to_string(entityId) + " " + tokNum(nowMs);
    if (rec_ && rec_->driving()) {
        drivenUnit(rec_, ev, "qp.spawn", [&] { q_.onSpawn(entityId, nowMs); }, [&] { return "qp.spawn " + tokDigest(ServicesAccess::queue(q_)); });
        return;
    }
    q_.onSpawn(entityId, nowMs);
    if (rec_ && rec_->recording()) rec_->record(ev, "qp.spawn " + tokDigest(ServicesAccess::queue(q_)));
}

utilities::QueuePartyDetector::Result QueueMirror::poll(double nowMs) {
    if (rec_ && rec_->driving()) {
        return driven<utilities::QueuePartyDetector::Result>(
            rec_, "qp.poll " + tokNum(nowMs), [&] { return q_.poll(nowMs); },
            [&](const utilities::QueuePartyDetector::Result& r) { return queueLine(r) + " " + tokDigest(ServicesAccess::queue(q_)); },
            [](const std::string& got, utilities::QueuePartyDetector::Result& v) { return readQueue(got, v); });
    }
    auto r = q_.poll(nowMs);
    if (rec_ && rec_->recording()) rec_->record("qp.poll " + tokNum(nowMs), queueLine(r) + " " + tokDigest(ServicesAccess::queue(q_)));
    return r;
}

void QueueMirror::reset() {
    if (rec_ && rec_->driving()) {
        drivenUnit(rec_, "qp.reset", "qp.reset", [&] { q_.reset(); }, [&] { return "qp.reset " + tokDigest(ServicesAccess::queue(q_)); });
        return;
    }
    q_.reset();
    if (rec_ && rec_->recording()) rec_->record("qp.reset", "qp.reset " + tokDigest(ServicesAccess::queue(q_)));
}

int recordedMaxPartySize(ServicesRecorder* rec, const std::string& modeText) {
    if (rec && rec->driving()) {
        return driven<int>(
            rec, "fn.mode " + tokBytes(modeText), [&] { return utilities::maxPartySizeFromMode(modeText); },
            [](int r) { return "fn.mode " + std::to_string(r); },
            [](const std::string& got, int& v) {
                Reader r(got);
                const bool same = r.word() == "fn.mode";
                v = static_cast<int>(r.integer());
                return same && r.done();
            });
    }
    const int r = utilities::maxPartySizeFromMode(modeText);
    if (rec && rec->recording()) rec->record("fn.mode " + tokBytes(modeText), "fn.mode " + std::to_string(r));
    return r;
}

bool recordedQuickBuy(ServicesRecorder* rec, const std::string& firstSlotName) {
    if (rec && rec->driving()) {
        return driven<bool>(
            rec, "fn.quickbuy " + tokBytes(firstSlotName), [&] { return utilities::isQuickBuyMenu(firstSlotName); },
            [](bool r) { return "fn.quickbuy " + tokBool(r); },
            [](const std::string& got, bool& v) {
                Reader r(got);
                const bool same = r.word() == "fn.quickbuy";
                v = r.boolean();
                return same && r.done();
            });
    }
    const bool r = utilities::isQuickBuyMenu(firstSlotName);
    if (rec && rec->recording()) rec->record("fn.quickbuy " + tokBytes(firstSlotName), "fn.quickbuy " + tokBool(r));
    return r;
}

namespace {

std::string entries(const char* op, const std::vector<utilities::ActivityEntry>& v) {
    std::string s = std::string(op) + " " + std::to_string(v.size());
    for (const auto& e : v) {
        s += " " + std::to_string(static_cast<int>(e.kind)) + " " + tokBool(e.highlight) + " " + tokNum(e.timeMs) + " " + tokBytes(e.text);
    }
    return s;
}

}  // namespace

void ActivityMirror::add(utilities::Kind kind, const std::string& text, bool highlight) {
    a_.add(kind, text, highlight);
    if (rec_ && rec_->recording()) {
        const double t = ServicesAccess::newestActivityTime(a_);
        rec_->record("act.add " + std::to_string(static_cast<int>(kind)) + " " + tokBool(highlight) + " " + tokNum(t) + " " + tokBytes(text),
                     "act.add " + tokDigest(ServicesAccess::activity(a_)));
    }
}

std::vector<utilities::ActivityEntry> ActivityMirror::recent(int max) {
    auto v = a_.recent(max);
    if (rec_ && rec_->recording()) rec_->record("act.recent " + std::to_string(max), entries("act.recent", v));
    return v;
}

std::vector<utilities::ActivityEntry> ActivityMirror::recent(utilities::Kind kind, int max) {
    auto v = a_.recent(kind, max);
    if (rec_ && rec_->recording()) {
        rec_->record("act.recentkind " + std::to_string(static_cast<int>(kind)) + " " + std::to_string(max), entries("act.recentkind", v));
    }
    return v;
}

int ActivityMirror::count(utilities::Kind kind) {
    const int n = a_.count(kind);
    if (rec_ && rec_->recording()) rec_->record("act.count " + std::to_string(static_cast<int>(kind)), "act.count " + std::to_string(n));
    return n;
}

void ActivityMirror::clear() {
    a_.clear();
    if (rec_ && rec_->recording()) rec_->record("act.clear", "act.clear " + tokDigest(ServicesAccess::activity(a_)));
}

// ── Identity ─────────────────────────────────────────────────────────────────────────────────

namespace {

std::string lowerAscii(std::string s) {
    for (char& c : s) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
    return s;
}

std::string reads(const identity::TapEvent& e) { return std::string("r") + (e.clockRead ? "1" : "0"); }

std::string nowTok(const identity::TapEvent& e) { return e.clockRead ? tokNum(e.now) : std::string("-"); }

}  // namespace

void identityLines(const identity::TapEvent& e, const identity::Service& s, std::string& event, std::string& result) {
    using K = identity::TapEvent;
    const std::vector<std::string> none;
    auto globals = [&] { return tokDigest(ServicesAccess::identityEvent(s, none, nullptr)); };
    switch (e.kind) {
        case K::Observe: {
            event = "id.observe " + tokBytes(e.key) + " " + tokBytes(e.name) + " " + tokBytes(e.uuid) + " " + tokBytes(e.textures) + " " +
                    tokCfg(e.cfg) + " " + nowTok(e);
            const std::string entry = lowerAscii(e.name);
            result = "id.observe " + reads(e) + " " +
                     tokDigest(ServicesAccess::identityEvent(s, {e.key}, e.name.empty() ? nullptr : &entry));
            break;
        }
        case K::Request:
            event = "id.request " + tokBytes(e.key) + " " + tokCfg(e.cfg);
            result = "id.request " + tokDigest(ServicesAccess::identityEvent(s, {e.key}, nullptr));
            break;
        case K::Chat: {
            event = "id.chat " + tokBytes(e.line) + " " + tokCfg(e.cfg);
            std::vector<std::string> touched;
            if (e.touched) touched.push_back(e.touchedKey);
            result = "id.chat " + tokDigest(ServicesAccess::identityEvent(s, touched, nullptr));
            break;
        }
        case K::Reset:
            event = "id.reset";
            result = "id.reset " + tokDigest(ServicesAccess::identityFullLocked(s));
            break;
        case K::Take:
            event = "id.take";
            result = "id.take " + std::to_string(e.taken.size());
            for (const auto& a : e.taken) result += " " + tokBytes(a);
            result += " " + globals();
            break;
        case K::Stop:
            event = "id.stop";
            result = "id.stop " + globals();
            break;
        case K::Job:
            event = "id.job";
            result = "id.job ";
            if (e.hasJob) {
                result += "1 " + std::to_string(e.jobType) + " " + tokBytes(e.jobKey) + " " + tokBytes(e.jobArg) + " " + tokBytes(e.jobKind);
            } else {
                result += "0";
            }
            result += " " + globals();
            break;
        case K::Begin:
            event = "id.begin " + tokBytes(e.bordicKey) + " " + tokNum(e.now);
            result = "id.begin " + tokBytes(e.url) + " " + globals();
            break;
        case K::End:
            event = "id.end " + tokBool(e.ok) + " " + std::to_string(e.status) + " " + tokBytes(e.error);
            result = "id.end " + globals();
            break;
        case K::Done:
            event = "id.done " + tokBool(e.ok) + " " + std::to_string(e.status) + " " + tokBytes(e.body) + " " + tokBytes(e.error) + " " +
                    tokCfg(e.cfg) + " " + nowTok(e);
            result = "id.done " + tokBytes(e.logLine) + " " + reads(e) + " " +
                     tokDigest(ServicesAccess::identityEvent(s, {e.jobKey}, nullptr));
            break;
    }
}

void identityFinal(const identity::Service& s, std::string& event, std::string& result) {
    event = "id.final";
    result = "id.final " + tokDigest(ServicesAccess::identityFull(s));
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

// ── The services switch: identity events and views from the Rust service ────────────────────

bool parseIdentityEvent(const std::string& line, identity::TapEvent& out) {
    using K = identity::TapEvent;
    out = identity::TapEvent{};
    Reader r(line);
    const std::string op = r.word();
    if (op == "id.observe") {
        out.kind = K::Observe;
        out.key = r.bytes();
        out.name = r.bytes();
        out.uuid = r.bytes();
        out.textures = r.bytes();
        out.cfg = r.cfg();
        out.clockRead = r.optNum(out.now);
    } else if (op == "id.request") {
        out.kind = K::Request;
        out.key = r.bytes();
        out.cfg = r.cfg();
    } else if (op == "id.chat") {
        out.kind = K::Chat;
        out.line = r.bytes();
        out.cfg = r.cfg();
    } else if (op == "id.reset") {
        out.kind = K::Reset;
    } else if (op == "id.take") {
        out.kind = K::Take;
    } else if (op == "id.stop") {
        out.kind = K::Stop;
    } else if (op == "id.job") {
        out.kind = K::Job;
    } else if (op == "id.begin") {
        out.kind = K::Begin;
        out.bordicKey = r.bytes();
        out.now = r.num();
        out.clockRead = true;
    } else if (op == "id.end") {
        out.kind = K::End;
        out.ok = r.boolean();
        out.status = static_cast<int>(r.integer());
        out.error = r.bytes();
    } else if (op == "id.done") {
        out.kind = K::Done;
        out.ok = r.boolean();
        out.status = static_cast<int>(r.integer());
        out.body = r.bytes();
        out.error = r.bytes();
        out.cfg = r.cfg();
        out.clockRead = r.optNum(out.now);
    } else {
        return false;
    }
    return r.done();
}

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
