#include "digest.h"

#include <algorithm>
#include <cstring>
#include <string>
#include <vector>

namespace vigil::shadow {
namespace {

using namespace vigil::detection;

class Digest {
public:
    void word(std::uint64_t v) {
        const std::uint64_t h = (h_ ^ v) * 1099511628211ull;
        h_ = h ^ (h >> 32);
    }
    void i(std::int64_t v) { word(static_cast<std::uint64_t>(v)); }
    void u(std::uint64_t v) { word(v); }
    void num(double v) {
        std::uint64_t bits;
        std::memcpy(&bits, &v, sizeof bits);
        word(bits);
    }
    void real(float v) { num(static_cast<double>(v)); }
    void flag(bool b) { word(b ? 1u : 0u); }
    void text(const std::string& s) {
        i(static_cast<std::int64_t>(s.size()));
        for (unsigned char c : s) word(c);
    }
    std::uint64_t value() const { return h_; }

private:
    std::uint64_t h_ = 1469598103934665603ull;
};

std::int64_t n(std::size_t v) { return static_cast<std::int64_t>(v); }

void pulseRecord(const Engine& e, const PlayerRecord& r, Digest& d) {
    d.text(r.key);
    d.text(r.uuid);
    d.text(r.name);
    d.text(r.displaySuffix);
    d.i(r.entityId);
    d.flag(r.present);
    d.flag(r.local);
    d.flag(r.teammate);
    d.num(r.firstSeenMs);
    d.num(r.lastSeenMs);
    d.real(r.suspicion);
    d.real(r.peakSuspicion);
    d.i(r.scene);
    d.i(r.matchScene);
    d.i(r.scenesSeen);
    d.flag(r.participant);
    d.i(r.topCheck());
    const PlayerState ps = e.playerState(r);
    d.flag(ps.listed);
    d.flag(ps.local);
    d.flag(ps.teammate);
    d.flag(ps.exempt);
    d.flag(ps.inThisGame);
    d.flag(ps.judged);
    const BehaviorStats& b = r.stats;
    d.i(b.ticksObserved);
    d.i(b.ticksInCombat);
    d.i(b.hitsLanded);
    d.i(b.hitsTaken);
    d.i(b.swings);
    d.num(b.reachSum);
    d.i(b.reachSamples);
    d.num(b.reachMax);
    d.num(b.aimOutsideSum);
    d.num(b.cpsPeak);
    d.num(b.cpsRecent);
    d.num(b.speedPeak);
    d.num(b.speedSum);
    d.i(b.speedSamples);
    d.i(b.jumps);
    d.num(b.airTicksSum);
    d.i(n(b.speedRecent.size()));
    d.i(n(b.reachRecent.size()));
    d.i(n(r.suspicionHistory.size()));
    d.i(n(r.checks.size()));
    for (const CheckRecord& cr : r.checks) {
        d.real(cr.model.value());
        d.num(cr.model.lastDetectionMs());
        d.real(cr.peak);
        d.i(cr.evidence);
        d.i(cr.detections);
        d.num(cr.lastEvidenceMs);
        d.real(cr.lastSampled);
        d.i(n(cr.indicatorCounts.size()));
        for (int c : cr.indicatorCounts) d.i(c);
        d.i(n(cr.history.size()));
    }
    d.i(n(r.evidence.size()));
    d.u(r.evidence.empty() ? 0 : r.evidence.back().id);
    d.i(n(r.detections.size()));
    d.u(r.detections.empty() ? 0 : r.detections.back().id);
    d.i(n(r.timeline.size()));
}

void sweepGlobal(const Engine& e, Digest& d) {
    d.text(e.contextDetail());
    d.i(n(e.filtered().size()));
    for (const FilteredEntity& f : e.filtered()) {
        d.i(f.entityId);
        d.text(f.name);
        d.i(static_cast<int>(f.kind));
        d.text(f.reason);
    }
    d.i(n(e.recentCombat().size()));
    for (const CombatEvent& c : e.recentCombat()) {
        d.u(c.id);
        d.i(c.tick);
        d.num(c.timeMs);
        d.i(c.attacker);
        d.i(c.victim);
        d.i(c.candidates);
        d.real(c.certainty);
        d.num(c.reach);
        d.num(c.reachRaw);
        d.num(c.aimOutside);
        d.num(c.yawError);
        d.real(c.attackerYaw);
        d.real(c.attackerPitch);
        for (const Vec3& v : {c.attackerEye, c.victimPos, c.knockbackDir}) {
            d.num(v.x);
            d.num(v.y);
            d.num(v.z);
        }
        d.flag(c.victimOnGround);
        d.flag(c.attackerSprinting);
        d.i(c.attackerItem);
    }
    d.i(n(e.alerts().size()));
    for (const Alert& a : e.alerts()) {
        d.u(a.seq);
        d.num(a.timeMs);
        d.text(a.playerKey);
        d.text(a.name);
        d.i(a.check);
        d.real(a.confidence);
        d.text(a.summary);
        d.i(n(a.reasons.size()));
        for (const auto& r : a.reasons) d.text(r);
    }
    d.i(n(e.debugLog().size()));
    for (const DebugLine& l : e.debugLog()) {
        d.num(l.timeMs);
        d.i(l.tick);
        d.i(l.check);
        d.text(l.player);
        d.text(l.text);
    }
}

void sweepRecord(const PlayerRecord& r, Digest& d) {
    d.text(r.key);
    const BehaviorStats& b = r.stats;
    d.i(n(b.speedRecent.size()));
    for (float v : b.speedRecent) d.real(v);
    d.i(n(b.reachRecent.size()));
    for (float v : b.reachRecent) d.real(v);
    d.i(n(r.suspicionHistory.size()));
    for (const ConfidencePoint& p : r.suspicionHistory) {
        d.num(p.timeMs);
        d.real(p.value);
    }
    d.i(n(r.checks.size()));
    for (const CheckRecord& cr : r.checks) {
        d.i(n(cr.history.size()));
        for (const ConfidencePoint& p : cr.history) {
            d.num(p.timeMs);
            d.real(p.value);
        }
    }
    d.i(n(r.evidence.size()));
    for (const Evidence& ev : r.evidence) {
        d.u(ev.id);
        d.i(ev.tick);
        d.num(ev.timeMs);
        d.i(ev.check);
        d.i(ev.indicator);
        d.real(ev.weight);
        d.real(ev.severity);
        d.real(ev.contribution);
        d.real(ev.confidenceAfter);
        d.text(ev.summary);
        d.text(ev.detail);
        d.text(ev.target);
        d.i(n(ev.values.size()));
        for (const EvidenceValue& v : ev.values) {
            d.text(v.name);
            d.num(v.value);
            d.text(v.unit);
            d.num(v.limit);
            d.flag(v.hasLimit);
            d.i(static_cast<int>(v.role));
        }
        const Envelope& en = ev.envelope;
        d.text(en.quantity);
        d.text(en.unit);
        d.num(en.observed);
        d.num(en.limit);
        d.num(en.expected);
        d.flag(en.hasExpected);
        d.text(en.expectedLabel);
        d.flag(en.upper);
        d.i(n(en.context.size()));
        for (const auto& c : en.context) d.text(c);
    }
    d.i(n(r.detections.size()));
    for (const Detection& x : r.detections) {
        d.u(x.id);
        d.i(x.tick);
        d.num(x.timeMs);
        d.i(x.check);
        d.real(x.confidence);
        d.i(x.evidenceCount);
        d.i(x.distinctIndicators);
        d.i(n(x.evidence.size()));
        for (std::uint64_t id : x.evidence) d.u(id);
        d.text(x.summary);
    }
    d.i(n(r.timeline.size()));
    for (const TimelineEvent& t : r.timeline) {
        d.i(static_cast<int>(t.kind));
        d.num(t.timeMs);
        d.i(t.tick);
        d.i(t.check);
        d.u(t.ref);
        d.real(t.value);
        d.text(t.text);
    }
    d.i(r.priorSessions);
    d.i(r.priorDetections);
    d.real(r.priorPeak);
    d.num(r.lastSeenEpochMs);
}

}  // namespace

std::uint64_t pulseDigest(const Engine& e) {
    Digest d;
    d.i(e.lastTick());
    d.num(e.lastTimeMs());
    d.i(static_cast<int>(e.context()));
    d.i(static_cast<int>(e.phase()));
    d.i(e.scene());
    d.flag(e.active());
    d.flag(e.recording());
    d.flag(e.stalled());
    d.flag(e.monitoringEnabled());
    const EngineStats& st = e.stats();
    d.i(st.trackedPlayers);
    d.i(st.filteredEntities);
    d.u(st.ticksProcessed);
    d.i(st.skippedTicks);
    d.i(st.combatEvents);
    d.i(st.stalls);
    d.i(st.prunedRecords);
    d.u(e.match().matchCount());
    d.i(e.session().totalEvidence());
    d.i(e.session().totalDetections());
    d.u(e.session().revision());
    d.u(e.alertSeq());
    d.i(n(e.alerts().size()));
    d.i(n(e.debugLog().size()));
    d.i(n(e.recentCombat().size()));
    d.u(e.recentCombat().empty() ? 0 : e.recentCombat().back().id);
    d.i(n(e.filtered().size()));
    const auto& players = e.session().players();
    d.i(n(players.size()));
    for (const PlayerRecord& r : players) pulseRecord(e, r, d);
    return d.value();
}

std::uint64_t sweepSlots(const Engine& e) { return static_cast<std::uint64_t>(e.session().players().size()) + 1; }

std::uint64_t sweepDigest(const Engine& e, std::uint64_t slot) {
    Digest d;
    if (slot == 0) {
        sweepGlobal(e, d);
    } else if (slot - 1 < e.session().players().size()) {
        sweepRecord(e.session().players()[static_cast<std::size_t>(slot - 1)], d);
    } else {
        d.i(-1);
    }
    return d.value();
}

std::uint64_t marksDigest(const Marks& m) {
    // Marks::all() is in display order; the digest is in key order (std::map, as the Rust BTreeMap).
    std::vector<Mark> all = m.all();
    std::sort(all.begin(), all.end(), [](const Mark& a, const Mark& b) { return a.key < b.key; });
    Digest d;
    d.i(n(all.size()));
    for (const Mark& mk : all) {
        d.text(mk.key);
        d.text(mk.name);
        d.text(mk.uuid);
        d.flag(mk.watch);
        d.flag(mk.confirmed);
        d.flag(mk.exempt);
        d.i(n(mk.reasons.size()));
        for (const auto& r : mk.reasons) d.text(r);
        d.text(mk.note);
        d.real(mk.confidenceAtConfirm);
        d.text(mk.origin);
    }
    return d.value();
}

std::uint64_t configDigest(const EngineConfig& c) {
    Digest d;
    const std::size_t count = c.schema() ? c.schema()->size() : 0;
    d.i(n(count));
    for (std::size_t k = 0; k < count; ++k) d.num(c.value(static_cast<ParamId>(k)));
    return d.value();
}

}  // namespace vigil::shadow
