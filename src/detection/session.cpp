#include "session.h"

#include <chrono>

namespace vigil::detection {

int PlayerRecord::topCheck() const {
    int best = -1;
    float bestValue = 0.5f;
    for (std::size_t i = 0; i < checks.size(); ++i) {
        if (checks[i].model.value() > bestValue) {
            bestValue = checks[i].model.value();
            best = static_cast<int>(i);
        }
    }
    return best;
}

void Session::reset(double nowMs, std::size_t checkCount) {
    players_.clear();
    index_.clear();
    checkCount_ = checkCount;
    startMs_ = nowMs;
    startEpochMs_ = static_cast<std::uint64_t>(
        std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::system_clock::now().time_since_epoch()).count());
    totalEvidence_ = 0;
    totalDetections_ = 0;
    ++revision_;
}

PlayerRecord& Session::record(const std::string& key, const std::string& uuid, const std::string& name, double nowMs) {
    auto it = index_.find(key);
    if (it != index_.end()) {
        PlayerRecord& r = players_[it->second];
        if (!name.empty()) r.name = name;
        return r;
    }
    PlayerRecord r;
    r.key = key;
    r.uuid = uuid;
    r.name = name.empty() ? key : name;
    r.firstSeenMs = r.lastSeenMs = nowMs;
    r.checks.resize(checkCount_);
    players_.push_back(std::move(r));
    index_[key] = players_.size() - 1;
    ++revision_;
    return players_.back();
}

PlayerRecord* Session::find(const std::string& key) {
    auto it = index_.find(key);
    return it == index_.end() ? nullptr : &players_[it->second];
}

const PlayerRecord* Session::find(const std::string& key) const {
    auto it = index_.find(key);
    return it == index_.end() ? nullptr : &players_[it->second];
}

}  // namespace vigil::detection
