#include "view.h"

#include <algorithm>
#include <cstring>
#include <unordered_map>
#include <utility>

namespace vigil::detection {

namespace {

// A bounds-checked reader of the view encoding (vigil-detection/src/view.rs). Little endian, as
// every host of the DLL (x64).
struct In {
    const std::uint8_t* p = nullptr;
    std::size_t n = 0;
    std::size_t at = 0;
    bool ok = true;
    std::string error;

    void fail(const std::string& why) {
        if (!ok) return;
        ok = false;
        error = why + " at byte " + std::to_string(at);
    }
    bool need(std::size_t k) {
        if (!ok) return false;
        if (n - at < k) { fail("truncated"); return false; }
        return true;
    }
    template <class T>
    T raw() {
        T v{};
        if (!need(sizeof(T))) return v;
        std::memcpy(&v, p + at, sizeof(T));
        at += sizeof(T);
        return v;
    }
    std::uint8_t u8() { return raw<std::uint8_t>(); }
    bool flag() {
        const std::uint8_t v = u8();
        if (v > 1) fail("boolean byte " + std::to_string(v));
        return v == 1;
    }
    std::uint32_t u32() { return raw<std::uint32_t>(); }
    std::int32_t i32() { return raw<std::int32_t>(); }
    std::int64_t i64() { return raw<std::int64_t>(); }
    std::uint64_t u64() { return raw<std::uint64_t>(); }
    float f32() {
        const std::uint32_t b = raw<std::uint32_t>();
        float f;
        std::memcpy(&f, &b, sizeof f);
        return f;
    }
    double f64() {
        const std::uint64_t b = raw<std::uint64_t>();
        double d;
        std::memcpy(&d, &b, sizeof d);
        return d;
    }
    // A count whose elements take at least `minEach` bytes each: never more than what is left.
    std::size_t len(std::size_t minEach) {
        const std::uint32_t v = u32();
        if (ok && static_cast<std::uint64_t>(v) * std::max<std::size_t>(minEach, 1) > n - at) {
            fail("length " + std::to_string(v) + " beyond the end");
            return 0;
        }
        return ok ? v : 0;
    }
    std::string text() {
        const std::size_t k = len(1);
        if (!need(k)) return {};
        std::string s(reinterpret_cast<const char*>(p + at), k);
        at += k;
        return s;
    }
    std::vector<std::string> texts() {
        const std::size_t k = len(4);
        std::vector<std::string> out;
        out.reserve(k);
        for (std::size_t i = 0; i < k && ok; ++i) out.push_back(text());
        return out;
    }
    template <class E>
    E enumOf(std::uint8_t max, const char* what) {
        const std::uint8_t v = u8();
        if (v > max) fail(std::string(what) + " value " + std::to_string(v));
        return static_cast<E>(v);
    }
    void literal(const char* four) {
        if (!need(4)) return;
        if (std::memcmp(p + at, four, 4) != 0) { fail(std::string("expected ") + four); return; }
        at += 4;
    }
};

Alert alert(In& in) {
    Alert a;
    a.seq = in.u64();
    a.timeMs = in.f64();
    a.playerKey = in.text();
    a.name = in.text();
    a.check = in.i32();
    a.confidence = in.f32();
    a.summary = in.text();
    a.reasons = in.texts();
    return a;
}

DebugLine debugLine(In& in) {
    DebugLine l;
    l.timeMs = in.f64();
    l.tick = in.i64();
    l.check = in.i32();
    l.player = in.text();
    l.text = in.text();
    return l;
}

Vec3 vec3(In& in) {
    Vec3 v;
    v.x = in.f64();
    v.y = in.f64();
    v.z = in.f64();
    return v;
}

CombatEvent combat(In& in) {
    CombatEvent c;
    c.id = in.u64();
    c.tick = in.i64();
    c.timeMs = in.f64();
    c.attacker = in.i32();
    c.victim = in.i32();
    c.candidates = in.i32();
    c.certainty = in.f32();
    c.reach = in.f64();
    c.reachRaw = in.f64();
    c.aimOutside = in.f64();
    c.yawError = in.f64();
    c.attackerYaw = in.f32();
    c.attackerPitch = in.f32();
    c.attackerEye = vec3(in);
    c.victimPos = vec3(in);
    c.knockbackDir = vec3(in);
    c.victimOnGround = in.flag();
    c.attackerSprinting = in.flag();
    c.attackerItem = in.i32();
    return c;
}

FilteredEntity filtered(In& in) {
    FilteredEntity f;
    f.entityId = in.i32();
    f.name = in.text();
    f.kind = in.enumOf<EntityKind>(2, "entity kind");
    f.reason = in.text();
    return f;
}

void mark(In& in, std::string& key, Mark& m) {
    key = in.text();
    m.key = in.text();
    m.name = in.text();
    m.uuid = in.text();
    m.watch = in.flag();
    m.confirmed = in.flag();
    m.exempt = in.flag();
    m.addedEpochMs = in.f64();
    m.confirmedAtEpochMs = in.f64();
    m.exemptAtEpochMs = in.f64();
    m.updatedEpochMs = in.f64();
    m.reasons = in.texts();
    m.note = in.text();
    m.confidenceAtConfirm = in.f32();
    m.origin = in.text();
}

Evidence evidence(In& in) {
    Evidence ev;
    ev.id = in.u64();
    ev.tick = in.i64();
    ev.timeMs = in.f64();
    ev.check = in.i32();
    ev.indicator = in.i32();
    ev.weight = in.f32();
    ev.severity = in.f32();
    ev.contribution = in.f32();
    ev.confidenceAfter = in.f32();
    ev.summary = in.text();
    ev.detail = in.text();
    ev.target = in.text();
    const std::size_t nv = in.len(26);
    ev.values.reserve(nv);
    for (std::size_t i = 0; i < nv && in.ok; ++i) {
        EvidenceValue v;
        v.name = in.text();
        v.value = in.f64();
        v.unit = in.text();
        v.limit = in.f64();
        v.hasLimit = in.flag();
        v.role = in.enumOf<EvidenceValue::Role>(2, "evidence value role");
        ev.values.push_back(std::move(v));
    }
    Envelope& en = ev.envelope;
    en.quantity = in.text();
    en.unit = in.text();
    en.observed = in.f64();
    en.limit = in.f64();
    en.expected = in.f64();
    en.hasExpected = in.flag();
    en.expectedLabel = in.text();
    en.upper = in.flag();
    en.context = in.texts();
    return ev;
}

Detection detection(In& in) {
    Detection d;
    d.id = in.u64();
    d.tick = in.i64();
    d.timeMs = in.f64();
    d.check = in.i32();
    d.confidence = in.f32();
    d.evidenceCount = in.i32();
    d.distinctIndicators = in.i32();
    const std::size_t k = in.len(8);
    d.evidence.reserve(k);
    for (std::size_t i = 0; i < k && in.ok; ++i) d.evidence.push_back(in.u64());
    d.summary = in.text();
    return d;
}

TimelineEvent timeline(In& in) {
    TimelineEvent t;
    t.kind = in.enumOf<TimelineKind>(6, "timeline kind");
    t.timeMs = in.f64();
    t.tick = in.i64();
    t.check = in.i32();
    t.ref = in.u64();
    t.value = in.f32();
    t.text = in.text();
    return t;
}

ConfidencePoint point(In& in) {
    ConfidencePoint p;
    p.timeMs = in.f64();
    p.value = in.f32();
    return p;
}

float recent(In& in) { return in.f32(); }

// A list sent whole (replaced) or as new items: [len now, n, items], appended, then the front
// trimmed to `len now` (view.rs fifo / series / by_id). The list must then hold exactly `len now`.
template <class List, class Item>
void list(In& in, List& l, Item item) {
    const std::uint8_t mode = in.u8();
    if (mode == 1) {
        const std::size_t k = in.len(1);
        l.clear();
        for (std::size_t i = 0; i < k && in.ok; ++i) l.push_back(item(in));
        return;
    }
    if (mode != 0) { in.fail("list mode " + std::to_string(mode)); return; }
    const std::uint32_t now = in.u32();
    const std::size_t k = in.len(1);
    for (std::size_t i = 0; i < k && in.ok; ++i) l.push_back(item(in));
    while (l.size() > now) l.erase(l.begin());
    if (in.ok && l.size() != now) in.fail("a list holds " + std::to_string(l.size()) + " items, the engine's " + std::to_string(now));
}

void record(In& in, PlayerRecord& r) {
    r.uuid = in.text();
    r.name = in.text();
    r.displaySuffix = in.text();
    r.entityId = in.i32();
    r.present = in.flag();
    r.local = in.flag();
    r.teammate = in.flag();
    r.firstSeenMs = in.f64();
    r.lastSeenMs = in.f64();
    r.suspicion = in.f32();
    r.peakSuspicion = in.f32();
    r.scene = in.i32();
    r.matchScene = in.i32();
    r.scenesSeen = in.i32();
    r.participant = in.flag();
    r.priorSessions = in.i32();
    r.priorDetections = in.i32();
    r.priorPeak = in.f32();
    r.lastSeenEpochMs = in.f64();
    BehaviorStats& b = r.stats;
    b.ticksObserved = in.i32();
    b.ticksInCombat = in.i32();
    b.hitsLanded = in.i32();
    b.hitsTaken = in.i32();
    b.swings = in.i32();
    b.reachSum = in.f64();
    b.reachSamples = in.i32();
    b.reachMax = in.f64();
    b.aimOutsideSum = in.f64();
    b.cpsPeak = in.f64();
    b.cpsRecent = in.f64();
    b.speedPeak = in.f64();
    b.speedSum = in.f64();
    b.speedSamples = in.i32();
    b.jumps = in.i32();
    b.airTicksSum = in.f64();
    list(in, b.reachRecent, recent);
    list(in, b.speedRecent, recent);
    list(in, r.suspicionHistory, point);
    // Each check takes at least 4 + 8 + 4 + 4 + 4 + 8 + 4 bytes, a count (4) and its history list
    // (at least 5): 45.
    const std::size_t nc = in.len(45);
    r.checks.resize(nc);
    for (std::size_t i = 0; i < nc && in.ok; ++i) {
        CheckRecord& cr = r.checks[i];
        const float value = in.f32();
        const double lastDetection = in.f64();
        EngineAccess::setModel(cr.model, value, lastDetection);
        cr.peak = in.f32();
        cr.evidence = in.i32();
        cr.detections = in.i32();
        cr.lastEvidenceMs = in.f64();
        cr.lastSampled = in.f32();
        const std::size_t k = in.len(4);
        cr.indicatorCounts.assign(k, 0);
        for (std::size_t j = 0; j < k && in.ok; ++j) cr.indicatorCounts[j] = in.i32();
        list(in, cr.history, point);
    }
    list(in, r.evidence, evidence);
    list(in, r.detections, detection);
    list(in, r.timeline, timeline);
}

std::uint64_t bitsOf(double d) {
    std::uint64_t b;
    std::memcpy(&b, &d, sizeof b);
    return b;
}

// Writer for encodeMarks (view.rs mark()).
struct Out {
    std::string s;
    template <class T>
    void raw(T v) { s.append(reinterpret_cast<const char*>(&v), sizeof v); }
    void flag(bool b) { s.push_back(b ? '\x01' : '\x00'); }
    void text(const std::string& t) {
        raw(static_cast<std::uint32_t>(t.size()));
        s += t;
    }
    void texts(const std::vector<std::string>& v) {
        raw(static_cast<std::uint32_t>(v.size()));
        for (const auto& t : v) text(t);
    }
};

}  // namespace

void EngineAccess::setModel(ConfidenceModel& m, float value, double lastDetectionMs) {
    m = ConfidenceModel{};
    m.value_ = value;
    m.lastDetectionMs_ = lastDetectionMs;
}

bool EngineAccess::applyView(Engine& e, const std::uint8_t* data, std::size_t size, std::string& error) {
    In in;
    in.p = data;
    in.n = data ? size : 0;
    in.literal("VGVW");
    const std::uint32_t format = in.u32();
    if (in.ok && format != vigil::shadow::kViewFormat) in.fail("view format " + std::to_string(format));
    const bool full = in.flag();
    Session& s = e.session_;
    if (in.ok && full) {
        s.players_.clear();
        s.index_.clear();
        e.alerts_.clear();
        e.debugLog_.clear();
        e.recentCombat_.clear();
        e.filtered_.clear();
    }

    // The engine.
    e.tick_ = in.i64();
    e.timeMs_ = in.f64();
    e.context_ = in.enumOf<GameContext>(4, "game context");
    e.active_ = in.flag();
    e.recording_ = in.flag();
    e.alertSeq_ = in.u64();
    e.stallUntil_ = in.i64();
    if (in.flag()) e.contextDetail_ = in.text();
    EngineStats& st = e.stats_;
    st.avgTickMicros = in.f64();
    st.peakTickMicros = in.f64();
    st.trackedPlayers = in.i32();
    st.filteredEntities = in.i32();
    st.ticksProcessed = in.u64();
    st.skippedTicks = in.i32();
    st.combatEvents = in.i32();
    st.stalls = in.i32();
    st.prunedRecords = in.i32();
    MatchTracker& m = e.match_;
    m.phase_ = in.enumOf<GamePhase>(5, "game phase");
    m.lastSolid_ = in.enumOf<GamePhase>(5, "game phase");
    m.postGame_ = in.flag();
    m.endReported_ = in.flag();
    m.pendingSceneChange_ = in.flag();
    m.scene_ = in.i32();
    m.matchScene_ = in.i32();
    m.queueScene_ = in.i32();
    m.matchStartedMs_ = in.f64();
    m.matchEndedMs_ = in.f64();
    m.matches_ = in.u64();
    s.startMs_ = in.f64();
    s.startEpochMs_ = in.u64();
    s.totalEvidence_ = in.i32();
    s.totalDetections_ = in.i32();
    s.revision_ = in.u64();

    // Global lists.
    list(in, e.alerts_, alert);
    list(in, e.debugLog_, debugLine);
    if (in.flag()) {
        const std::size_t k = in.len(1);
        e.recentCombat_.clear();
        for (std::size_t i = 0; i < k && in.ok; ++i) e.recentCombat_.push_back(combat(in));
    }
    if (in.flag()) {
        const std::size_t k = in.len(1);
        e.filtered_.clear();
        for (std::size_t i = 0; i < k && in.ok; ++i) e.filtered_.push_back(filtered(in));
    }
    if (in.flag()) {
        Marks& mk = e.marks_;
        mk.readOnly_ = in.flag();
        mk.loadNote_ = in.text();
        const std::size_t k = in.len(1);
        mk.marks_.clear();
        for (std::size_t i = 0; i < k && in.ok; ++i) {
            std::string key;
            Mark one;
            mark(in, key, one);
            if (in.ok && !mk.marks_.emplace(std::move(key), std::move(one)).second) in.fail("a mark key appears twice");
        }
        ++mk.revision_;
    }

    // The roster.
    const std::uint8_t rosterMode = in.u8();
    if (in.ok && rosterMode == 0) {
        const std::size_t k = in.len(12);
        for (std::size_t i = 0; i < k && in.ok; ++i) {
            PlayerRecord r;
            r.key = in.text();
            r.firstSeenMs = in.f64();
            if (!in.ok) break;
            if (s.index_.count(r.key)) { in.fail("an appended record already exists"); break; }
            s.index_[r.key] = s.players_.size();
            s.players_.push_back(std::move(r));
        }
    } else if (in.ok && rosterMode == 1) {
        const std::size_t k = in.len(12);
        std::vector<PlayerRecord> next;
        next.reserve(k);
        std::unordered_map<std::string, std::size_t> index;
        for (std::size_t i = 0; i < k && in.ok; ++i) {
            const std::string key = in.text();
            const double first = in.f64();
            if (!in.ok) break;
            auto it = s.index_.find(key);
            if (it != s.index_.end() && bitsOf(s.players_[it->second].firstSeenMs) == bitsOf(first)) {
                next.push_back(std::move(s.players_[it->second]));
                s.index_.erase(it);   // each old record moves at most once
            } else {
                PlayerRecord r;
                r.key = key;
                r.firstSeenMs = first;
                next.push_back(std::move(r));
            }
            if (!index.emplace(key, next.size() - 1).second) in.fail("a record key appears twice");
        }
        s.players_ = std::move(next);
        s.index_ = std::move(index);
    } else if (in.ok) {
        in.fail("roster mode " + std::to_string(rosterMode));
    }

    // The records that changed.
    const std::size_t nr = in.len(5);
    for (std::size_t i = 0; i < nr && in.ok; ++i) {
        const std::uint32_t at = in.u32();
        in.flag();   // whole: every list of the entry is sent whole, so nothing else depends on it
        if (in.ok && at >= s.players_.size()) { in.fail("record " + std::to_string(at) + " beyond the roster"); break; }
        if (in.ok) record(in, s.players_[at]);
    }
    in.literal("VEND");
    if (in.ok && in.at != in.n) in.fail(std::to_string(in.n - in.at) + " bytes after the end");
    if (!in.ok) error = in.error;
    return in.ok;
}

std::string EngineAccess::encodeMarks(const Marks& marks) {
    Out o;
    o.raw(static_cast<std::uint32_t>(marks.marks_.size()));
    for (const auto& kv : marks.marks_) {
        const Mark& m = kv.second;
        o.text(kv.first);
        o.text(m.key);
        o.text(m.name);
        o.text(m.uuid);
        o.flag(m.watch);
        o.flag(m.confirmed);
        o.flag(m.exempt);
        o.raw(m.addedEpochMs);
        o.raw(m.confirmedAtEpochMs);
        o.raw(m.exemptAtEpochMs);
        o.raw(m.updatedEpochMs);
        o.texts(m.reasons);
        o.text(m.note);
        o.raw(m.confidenceAtConfirm);
        o.text(m.origin);
    }
    return o.s;
}

void EngineAccess::copyMarks(const Marks& from, Marks& to) {
    to.marks_ = from.marks_;
    to.readOnly_ = from.readOnly_;
    to.loadNote_ = from.loadNote_;
    ++to.revision_;
}

void EngineAccess::setFiles(Engine& e, const std::string& historyPath, const std::string& marksPath,
                            const std::string& journalDirectory, std::uint64_t sessionEpochMs) {
    e.session_.startEpochMs_ = sessionEpochMs;
    e.historyPath_ = historyPath;
    e.journalDir_ = journalDirectory;
    e.marks_.path_ = marksPath;
}

std::string EngineAccess::extrasDifference(const Engine& a, const Engine& b, bool tickCost) {
    auto num = [](const char* what, double x, double y) -> std::string {
        if (bitsOf(x) == bitsOf(y)) return {};
        return std::string(what) + ": " + std::to_string(x) + " vs " + std::to_string(y);
    };
    auto whole = [](const char* what, long long x, long long y) -> std::string {
        if (x == y) return {};
        return std::string(what) + ": " + std::to_string(x) + " vs " + std::to_string(y);
    };
    const MatchTracker &ma = a.match_, &mb = b.match_;
    for (const std::string& d : {
             whole("match phase", static_cast<int>(ma.phase_), static_cast<int>(mb.phase_)),
             whole("match last solid phase", static_cast<int>(ma.lastSolid_), static_cast<int>(mb.lastSolid_)),
             whole("match post-game", ma.postGame_, mb.postGame_),
             whole("match end reported", ma.endReported_, mb.endReported_),
             whole("match pending scene change", ma.pendingSceneChange_, mb.pendingSceneChange_),
             whole("match scene", ma.scene_, mb.scene_),
             whole("match scene of the match", ma.matchScene_, mb.matchScene_),
             whole("match queue scene", ma.queueScene_, mb.queueScene_),
             num("match started", ma.matchStartedMs_, mb.matchStartedMs_),
             num("match ended", ma.matchEndedMs_, mb.matchEndedMs_),
             whole("matches", static_cast<long long>(ma.matches_), static_cast<long long>(mb.matches_)),
             num("session start", a.session_.startMs_, b.session_.startMs_),
             whole("marks read-only", a.marks_.readOnly_, b.marks_.readOnly_),
             a.marks_.loadNote_ == b.marks_.loadNote_ ? std::string() : std::string("marks load note"),
             whole("stall window", a.stallUntil_, b.stallUntil_),
             tickCost ? num("tick cost (average)", a.stats_.avgTickMicros, b.stats_.avgTickMicros) : std::string(),
             tickCost ? num("tick cost (peak)", a.stats_.peakTickMicros, b.stats_.peakTickMicros) : std::string(),
         }) {
        if (!d.empty()) return d;
    }
    return {};
}

}  // namespace vigil::detection
