#include "dump.h"

#include <cstdarg>
#include <cstdio>

namespace vigil::shadow {
namespace {

using namespace vigil::detection;

struct Out {
    std::string s;
    void line(const char* f, ...) {
        char buf[4096];
        va_list ap;
        va_start(ap, f);
        std::vsnprintf(buf, sizeof(buf), f, ap);
        va_end(ap);
        s += buf;
        s += '\n';
    }
};

}  // namespace

std::string engineDump(const Engine& e) {
    Out o;
    o.line("engine tick=%lld time=%.17g ctx=%d phase=%d scene=%d active=%d recording=%d stalled=%d monitoring=%d",
           static_cast<long long>(e.lastTick()), e.lastTimeMs(), static_cast<int>(e.context()), static_cast<int>(e.phase()), e.scene(),
           e.active() ? 1 : 0, e.recording() ? 1 : 0, e.stalled() ? 1 : 0, e.monitoringEnabled() ? 1 : 0);
    const auto& st = e.stats();
    o.line("stats tracked=%d filtered=%d ticks=%llu skipped=%d combat=%d stalls=%d pruned=%d", st.trackedPlayers, st.filteredEntities,
           static_cast<unsigned long long>(st.ticksProcessed), st.skippedTicks, st.combatEvents, st.stalls, st.prunedRecords);
    o.line("match count=%d", e.match().matchCount());
    o.line("session evidence=%d detections=%d revision=%llu", e.session().totalEvidence(), e.session().totalDetections(),
           static_cast<unsigned long long>(e.session().revision()));
    for (const auto& f : e.filtered()) o.line("filtered %d %s kind=%d %s", f.entityId, f.name.c_str(), static_cast<int>(f.kind), f.reason.c_str());
    for (const auto& c : e.recentCombat()) {
        o.line("combat id=%llu tick=%lld a=%d v=%d cand=%d cert=%.9g reach=%.17g raw=%.17g aim=%.17g yawErr=%.17g", static_cast<unsigned long long>(c.id),
               static_cast<long long>(c.tick), c.attacker, c.victim, c.candidates, c.certainty, c.reach, c.reachRaw, c.aimOutside, c.yawError);
    }
    o.line("alerts seq=%llu", static_cast<unsigned long long>(e.alertSeq()));
    for (const auto& a : e.alerts()) {
        o.line("alert %llu t=%.17g %s %s check=%d conf=%.9g %s", static_cast<unsigned long long>(a.seq), a.timeMs, a.playerKey.c_str(), a.name.c_str(),
               a.check, a.confidence, a.summary.c_str());
        for (const auto& r : a.reasons) o.line("  reason %s", r.c_str());
    }
    for (const auto& d : e.debugLog()) o.line("debug t=%.17g tick=%lld check=%d %s %s", d.timeMs, static_cast<long long>(d.tick), d.check, d.player.c_str(), d.text.c_str());
    for (const PlayerRecord& r : e.session().players()) {
        const PlayerState ps = e.playerState(r);
        o.line("player %s|%s|%s%s ent=%d present=%d local=%d mate=%d first=%.17g last=%.17g susp=%.9g peak=%.9g scene=%d match=%d seen=%d part=%d top=%d",
               r.key.c_str(), r.uuid.c_str(), r.name.c_str(), r.displaySuffix.c_str(), r.entityId, r.present, r.local, r.teammate, r.firstSeenMs,
               r.lastSeenMs, r.suspicion, r.peakSuspicion, r.scene, r.matchScene, r.scenesSeen, r.participant, r.topCheck());
        o.line("  state listed=%d local=%d mate=%d exempt=%d game=%d judged=%d", ps.listed, ps.local, ps.teammate, ps.exempt, ps.inThisGame, ps.judged);
        const BehaviorStats& b = r.stats;
        o.line("  stats obs=%d combat=%d landed=%d taken=%d swings=%d reach=%.17g/%d max=%.17g aim=%.17g cps=%.17g/%.17g speed=%.17g/%.17g/%d jumps=%d air=%.17g",
               b.ticksObserved, b.ticksInCombat, b.hitsLanded, b.hitsTaken, b.swings, b.reachSum, b.reachSamples, b.reachMax, b.aimOutsideSum,
               b.cpsPeak, b.cpsRecent, b.speedPeak, b.speedSum, b.speedSamples, b.jumps, b.airTicksSum);
        std::string sr, rr, sh;
        char buf[64];
        for (float v : b.speedRecent) { std::snprintf(buf, sizeof(buf), "%.9g,", v); sr += buf; }
        for (float v : b.reachRecent) { std::snprintf(buf, sizeof(buf), "%.9g,", v); rr += buf; }
        for (const auto& p : r.suspicionHistory) { std::snprintf(buf, sizeof(buf), "%.17g:%.9g,", p.timeMs, p.value); sh += buf; }
        o.line("  speedRecent %s", sr.c_str());
        o.line("  reachRecent %s", rr.c_str());
        o.line("  suspicionHistory %s", sh.c_str());
        for (std::size_t i = 0; i < r.checks.size(); ++i) {
            const CheckRecord& cr = r.checks[i];
            std::string ic, hist;
            for (int n : cr.indicatorCounts) ic += std::to_string(n) + ",";
            for (const auto& p : cr.history) { std::snprintf(buf, sizeof(buf), "%.17g:%.9g,", p.timeMs, p.value); hist += buf; }
            o.line("  check %zu value=%.9g lastDet=%.17g peak=%.9g ev=%d det=%d lastEv=%.17g sampled=%.9g ind=%s", i, cr.model.value(),
                   cr.model.lastDetectionMs(), cr.peak, cr.evidence, cr.detections, cr.lastEvidenceMs, cr.lastSampled, ic.c_str());
            o.line("    history %s", hist.c_str());
        }
        for (const Evidence& ev : r.evidence) {
            o.line("  evidence %llu tick=%lld t=%.17g check=%d ind=%d w=%.9g sev=%.9g +%.9g ->%.9g", static_cast<unsigned long long>(ev.id),
                   static_cast<long long>(ev.tick), ev.timeMs, ev.check, ev.indicator, ev.weight, ev.severity, ev.contribution, ev.confidenceAfter);
            o.line("    summary %s", ev.summary.c_str());
            o.line("    detail %s", ev.detail.c_str());
            o.line("    target %s", ev.target.c_str());
            for (const auto& v : ev.values) {
                o.line("    value %s=%.17g %s limit=%.17g has=%d role=%d", v.name.c_str(), v.value, v.unit.c_str(), v.limit, v.hasLimit, static_cast<int>(v.role));
            }
            const Envelope& en = ev.envelope;
            o.line("    envelope %s %s obs=%.17g limit=%.17g exp=%.17g has=%d %s upper=%d", en.quantity.c_str(), en.unit.c_str(), en.observed, en.limit,
                   en.expected, en.hasExpected, en.expectedLabel.c_str(), en.upper);
            for (const auto& c : en.context) o.line("      context %s", c.c_str());
        }
        for (const Detection& d : r.detections) {
            std::string ids;
            for (auto id : d.evidence) ids += std::to_string(id) + ",";
            o.line("  detection %llu tick=%lld t=%.17g check=%d conf=%.9g n=%d distinct=%d ev=%s %s", static_cast<unsigned long long>(d.id),
                   static_cast<long long>(d.tick), d.timeMs, d.check, d.confidence, d.evidenceCount, d.distinctIndicators, ids.c_str(), d.summary.c_str());
        }
        for (const TimelineEvent& t : r.timeline) {
            o.line("  timeline %d t=%.17g tick=%lld check=%d ref=%llu v=%.9g %s", static_cast<int>(t.kind), t.timeMs, static_cast<long long>(t.tick), t.check,
                   static_cast<unsigned long long>(t.ref), t.value, t.text.c_str());
        }
    }
    return o.s;
}

}  // namespace vigil::shadow
