#include "view_reference.h"

namespace vigil::shadow {

using namespace vigil::detection;

RuntimeState viewState(const Engine& view) {
    RuntimeState s;
    const auto& m = view.match();
    s.alertSeq = view.alertSeq();
    s.matchCount = m.matchCount();
    s.matchStartedMs = m.matchStartedMs();
    s.lastTimeMs = view.lastTimeMs();
    s.inMatch = m.inMatch();
    s.marksReadOnly = view.marks().readOnly();
    s.marksLoadNote = view.marks().loadNote();
    return s;
}

std::vector<RuntimeAlert> viewAlerts(const Engine& view, std::uint64_t after) {
    std::vector<RuntimeAlert> out;
    const auto& checks = view.checks();
    for (const Alert& a : view.alerts()) {
        if (a.seq <= after) continue;
        RuntimeAlert r;
        r.seq = a.seq;
        r.playerKey = a.playerKey;
        r.name = a.name;
        r.check = a.check;
        // Runtime::dispatchAlerts until the P7D switch.
        r.checkName = (a.check >= 0 && a.check < static_cast<int>(checks.size())) ? checks[a.check]->name() : "Check";
        r.confidence = a.confidence;
        r.reasons = a.reasons;
        r.confirmed = view.marks().confirmed(a.playerKey);
        r.watched = view.marks().watched(a.playerKey);
        out.push_back(std::move(r));
    }
    return out;
}

std::vector<RuntimePlayer> viewPlayers(const Engine& view) {
    std::vector<RuntimePlayer> out;
    out.reserve(view.session().players().size());
    for (const PlayerRecord& r : view.session().players()) {
        RuntimePlayer p;
        p.key = r.key;
        p.name = r.name;
        p.entityId = r.entityId;
        p.present = r.present;
        p.local = r.local;
        p.participant = r.participant;
        p.inThisGame = view.inThisGame(r);
        p.suspicion = r.suspicion;
        p.peakSuspicion = r.peakSuspicion;
        p.scenesSeen = r.scenesSeen;
        p.priorDetections = r.priorDetections;
        p.watched = view.marks().watched(r.key);
        p.confirmed = view.marks().confirmed(r.key);
        p.exempt = view.marks().exempt(r.key);
        if (const Mark* m = view.marks().find(r.key)) {
            if (!m->reasons.empty()) p.firstReason = m->reasons.front();
        }
        out.push_back(std::move(p));
    }
    return out;
}

}  // namespace vigil::shadow
