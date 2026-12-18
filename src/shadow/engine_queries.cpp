#include "engine_queries.h"

#include <cstdio>
#include <cstring>

namespace vigil::shadow {

namespace {

// A little-endian record (vigil-ffi handle.rs `Record`): every read is bounded by what is left.
class Reader {
public:
    explicit Reader(const std::string& b) : b_(b) {}
    bool raw(void* dst, std::size_t n) {
        if (!ok_ || b_.size() - at_ < n) return ok_ = false;
        std::memcpy(dst, b_.data() + at_, n);
        at_ += n;
        return true;
    }
    std::uint32_t u32() { std::uint32_t v = 0; raw(&v, 4); return v; }
    std::uint64_t u64() { std::uint64_t v = 0; raw(&v, 8); return v; }
    int i32() { std::int32_t v = 0; raw(&v, 4); return v; }
    float f32() { float v = 0.f; raw(&v, 4); return v; }
    double f64() { double v = 0.0; raw(&v, 8); return v; }
    bool flag() {
        std::uint8_t v = 0;
        raw(&v, 1);
        if (v > 1) ok_ = false;
        return v == 1;
    }
    std::string text() {
        const std::uint32_t n = u32();
        if (!ok_ || b_.size() - at_ < n) { ok_ = false; return {}; }
        std::string s(b_.data() + at_, n);
        at_ += n;
        return s;
    }
    // A count of entries of at least `minBytes` each: never more than what is left can hold.
    std::uint32_t count(std::size_t minBytes) {
        const std::uint32_t n = u32();
        if (ok_ && static_cast<std::uint64_t>(n) * minBytes > b_.size() - at_) ok_ = false;
        return ok_ ? n : 0;
    }
    bool done() const { return ok_ && at_ == b_.size(); }
    bool ok() const { return ok_; }

private:
    const std::string& b_;
    std::size_t at_ = 0;
    bool ok_ = true;
};

bool sameBits(float a, float b) { return std::memcmp(&a, &b, sizeof a) == 0; }
bool sameBits(double a, double b) { return std::memcmp(&a, &b, sizeof a) == 0; }

std::string num(double v) {
    char buf[64];
    std::snprintf(buf, sizeof buf, "%.17g", v);
    return buf;
}

std::string quoted(const std::string& s) {
    std::string o = "\"";
    for (unsigned char c : s) {
        if (c == '"' || c == '\\') { o += '\\'; o += static_cast<char>(c); }
        else if (c < 0x20 || c == 0x7f) { char e[8]; std::snprintf(e, sizeof e, "\\x%02x", c); o += e; }
        else o += static_cast<char>(c);
    }
    return o + "\"";
}

}  // namespace

bool decodeState(const std::string& bytes, RuntimeState& out) {
    Reader r(bytes);
    RuntimeState s;
    s.alertSeq = r.u64();
    s.matchCount = r.u64();
    s.matchStartedMs = r.f64();
    s.lastTimeMs = r.f64();
    s.inMatch = r.flag();
    s.marksReadOnly = r.flag();
    s.marksLoadNote = r.text();
    if (!r.done()) return false;
    out = std::move(s);
    return true;
}

bool decodeAlerts(const std::string& bytes, std::vector<RuntimeAlert>& out) {
    Reader r(bytes);
    std::vector<RuntimeAlert> v;
    const std::uint32_t n = r.count(8 + 4 + 4 + 4 + 4 + 4 + 4 + 1 + 1);
    v.reserve(n);
    for (std::uint32_t i = 0; i < n && r.ok(); ++i) {
        RuntimeAlert a;
        a.seq = r.u64();
        a.playerKey = r.text();
        a.name = r.text();
        a.check = r.i32();
        a.checkName = r.text();
        a.confidence = r.f32();
        const std::uint32_t reasons = r.count(4);
        for (std::uint32_t k = 0; k < reasons && r.ok(); ++k) a.reasons.push_back(r.text());
        a.confirmed = r.flag();
        a.watched = r.flag();
        v.push_back(std::move(a));
    }
    if (!r.done()) return false;
    out = std::move(v);
    return true;
}

bool decodePlayers(const std::string& bytes, std::vector<RuntimePlayer>& out) {
    Reader r(bytes);
    std::vector<RuntimePlayer> v;
    const std::uint32_t n = r.count(4 + 4 + 4 + 4 + 4 + 4 + 4 + 4 + 4 + 3 + 4);
    v.reserve(n);
    for (std::uint32_t i = 0; i < n && r.ok(); ++i) {
        RuntimePlayer p;
        p.key = r.text();
        p.name = r.text();
        p.entityId = r.i32();
        p.present = r.flag();
        p.local = r.flag();
        p.participant = r.flag();
        p.inThisGame = r.flag();
        p.suspicion = r.f32();
        p.peakSuspicion = r.f32();
        p.scenesSeen = r.i32();
        p.priorDetections = r.i32();
        p.watched = r.flag();
        p.confirmed = r.flag();
        p.exempt = r.flag();
        p.firstReason = r.text();
        v.push_back(std::move(p));
    }
    if (!r.done()) return false;
    out = std::move(v);
    return true;
}

// ── Comparison ───────────────────────────────────────────────────────────────────────────────

std::string firstDifference(const RuntimeState& a, const RuntimeState& b) {
    if (a.alertSeq != b.alertSeq) return "state.alertSeq";
    if (a.matchCount != b.matchCount) return "state.matchCount";
    if (!sameBits(a.matchStartedMs, b.matchStartedMs)) return "state.matchStartedMs";
    if (!sameBits(a.lastTimeMs, b.lastTimeMs)) return "state.lastTimeMs";
    if (a.inMatch != b.inMatch) return "state.inMatch";
    if (a.marksReadOnly != b.marksReadOnly) return "state.marksReadOnly";
    if (a.marksLoadNote != b.marksLoadNote) return "state.marksLoadNote";
    return {};
}

std::string firstDifference(const std::vector<RuntimeAlert>& a, const std::vector<RuntimeAlert>& b) {
    if (a.size() != b.size()) return "alert count";
    for (std::size_t i = 0; i < a.size(); ++i) {
        const RuntimeAlert& x = a[i];
        const RuntimeAlert& y = b[i];
        const std::string at = "alert " + std::to_string(i) + ".";
        if (x.seq != y.seq) return at + "seq";
        if (x.playerKey != y.playerKey) return at + "playerKey";
        if (x.name != y.name) return at + "name";
        if (x.check != y.check) return at + "check";
        if (x.checkName != y.checkName) return at + "checkName";
        if (!sameBits(x.confidence, y.confidence)) return at + "confidence";
        if (x.reasons != y.reasons) return at + "reasons";
        if (x.confirmed != y.confirmed) return at + "confirmed";
        if (x.watched != y.watched) return at + "watched";
    }
    return {};
}

std::string firstDifference(const std::vector<RuntimePlayer>& a, const std::vector<RuntimePlayer>& b) {
    if (a.size() != b.size()) return "player count";
    for (std::size_t i = 0; i < a.size(); ++i) {
        const RuntimePlayer& x = a[i];
        const RuntimePlayer& y = b[i];
        const std::string at = "player " + std::to_string(i) + ".";
        if (x.key != y.key) return at + "key";
        if (x.name != y.name) return at + "name";
        if (x.entityId != y.entityId) return at + "entityId";
        if (x.present != y.present) return at + "present";
        if (x.local != y.local) return at + "local";
        if (x.participant != y.participant) return at + "participant";
        if (x.inThisGame != y.inThisGame) return at + "inThisGame";
        if (!sameBits(x.suspicion, y.suspicion)) return at + "suspicion";
        if (!sameBits(x.peakSuspicion, y.peakSuspicion)) return at + "peakSuspicion";
        if (x.scenesSeen != y.scenesSeen) return at + "scenesSeen";
        if (x.priorDetections != y.priorDetections) return at + "priorDetections";
        if (x.watched != y.watched) return at + "watched";
        if (x.confirmed != y.confirmed) return at + "confirmed";
        if (x.exempt != y.exempt) return at + "exempt";
        if (x.firstReason != y.firstReason) return at + "firstReason";
    }
    return {};
}

std::string describe(const RuntimeState& s) {
    return "state alertSeq=" + std::to_string(s.alertSeq) + " matchCount=" + std::to_string(s.matchCount) +
           " matchStartedMs=" + num(s.matchStartedMs) + " lastTimeMs=" + num(s.lastTimeMs) + " inMatch=" + (s.inMatch ? "1" : "0") +
           " marksReadOnly=" + (s.marksReadOnly ? "1" : "0") + " marksLoadNote=" + quoted(s.marksLoadNote) + "\n";
}

std::string describe(const std::vector<RuntimeAlert>& alerts) {
    std::string o = std::to_string(alerts.size()) + " alerts\n";
    for (const RuntimeAlert& a : alerts) {
        o += "  alert seq=" + std::to_string(a.seq) + " key=" + quoted(a.playerKey) + " name=" + quoted(a.name) +
             " check=" + std::to_string(a.check) + " checkName=" + quoted(a.checkName) + " confidence=" + num(a.confidence) +
             " confirmed=" + (a.confirmed ? "1" : "0") + " watched=" + (a.watched ? "1" : "0") + " reasons=[";
        for (std::size_t i = 0; i < a.reasons.size(); ++i) o += (i ? ", " : "") + quoted(a.reasons[i]);
        o += "]\n";
    }
    return o;
}

std::string describe(const std::vector<RuntimePlayer>& players) {
    std::string o = std::to_string(players.size()) + " players\n";
    for (const RuntimePlayer& p : players) {
        o += "  player key=" + quoted(p.key) + " name=" + quoted(p.name) + " entity=" + std::to_string(p.entityId) +
             " present=" + (p.present ? "1" : "0") + " local=" + (p.local ? "1" : "0") + " participant=" + (p.participant ? "1" : "0") +
             " inThisGame=" + (p.inThisGame ? "1" : "0") + " suspicion=" + num(p.suspicion) + " peak=" + num(p.peakSuspicion) +
             " scenes=" + std::to_string(p.scenesSeen) + " prior=" + std::to_string(p.priorDetections) +
             " watched=" + (p.watched ? "1" : "0") + " confirmed=" + (p.confirmed ? "1" : "0") + " exempt=" + (p.exempt ? "1" : "0") +
             " firstReason=" + quoted(p.firstReason) + "\n";
    }
    return o;
}

}  // namespace vigil::shadow
