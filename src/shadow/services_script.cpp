// Vigil — the services script, C++ side (services_script.h; twin of vigil-services script.rs).

#include "services_script.h"

#include "services_access.h"

#include <cctype>
#include <cstdio>
#include <cstring>
#include <mutex>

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

// ── Utilities ────────────────────────────────────────────────────────────────────────────────

void AutoWhoMirror::put(std::string event, std::string result) {
    rec_->record(std::move(event), std::move(result) + " " + tokDigest(ServicesAccess::autoWho(a_)));
}

void AutoWhoMirror::setEnabled(bool on) {
    a_.setEnabled(on);
    if (rec_ && rec_->recording()) put("aw.enable " + tokBool(on), "aw.enable");
}

bool AutoWhoMirror::onChat(const std::string& cleanLine, double nowMs, double delayMs) {
    const bool r = a_.onChat(cleanLine, nowMs, delayMs);
    if (rec_ && rec_->recording()) put("aw.chat " + tokBytes(cleanLine) + " " + tokNum(nowMs) + " " + tokNum(delayMs), "aw.chat " + tokBool(r));
    return r;
}

bool AutoWhoMirror::due(double nowMs) {
    const bool r = a_.due(nowMs);
    if (rec_ && rec_->recording()) put("aw.due " + tokNum(nowMs), "aw.due " + tokBool(r));
    return r;
}

void AutoWhoMirror::markSent() {
    a_.markSent();
    if (rec_ && rec_->recording()) put("aw.sent", "aw.sent");
}

void AutoWhoMirror::markFailed(double nowMs) {
    a_.markFailed(nowMs);
    if (rec_ && rec_->recording()) put("aw.failed " + tokNum(nowMs), "aw.failed");
}

void AutoWhoMirror::reset() {
    a_.reset();
    if (rec_ && rec_->recording()) put("aw.reset", "aw.reset");
}

void PartyChatMirror::onChat(const std::string& cleanLine, double nowMs) {
    p_.onChat(cleanLine, nowMs);
    if (rec_ && rec_->recording()) {
        rec_->record("pc.chat " + tokBytes(cleanLine) + " " + tokNum(nowMs), "pc.chat " + tokDigest(ServicesAccess::partyChat(p_)));
    }
}

std::vector<utilities::PartyAnnouncement> PartyChatMirror::poll(double nowMs) {
    auto out = p_.poll(nowMs);
    if (rec_ && rec_->recording()) {
        std::string r = "pc.poll " + std::to_string(out.size());
        for (const auto& a : out) {
            r += " " + tokBool(a.joined) + " " + std::to_string(a.size) + " " + std::to_string(a.names.size());
            for (const auto& n : a.names) r += " " + tokBytes(n);
        }
        rec_->record("pc.poll " + tokNum(nowMs), r + " " + tokDigest(ServicesAccess::partyChat(p_)));
    }
    return out;
}

void PartyChatMirror::reset() {
    p_.reset();
    if (rec_ && rec_->recording()) rec_->record("pc.reset", "pc.reset " + tokDigest(ServicesAccess::partyChat(p_)));
}

void QueueMirror::setActive(bool active, double nowMs) {
    q_.setActive(active, nowMs);
    if (rec_ && rec_->recording()) {
        rec_->record("qp.active " + tokBool(active) + " " + tokNum(nowMs), "qp.active " + tokDigest(ServicesAccess::queue(q_)));
    }
}

void QueueMirror::setMaxPartySize(int n, double nowMs) {
    q_.setMaxPartySize(n, nowMs);
    if (rec_ && rec_->recording()) {
        rec_->record("qp.max " + std::to_string(n) + " " + tokNum(nowMs), "qp.max " + tokDigest(ServicesAccess::queue(q_)));
    }
}

void QueueMirror::onSpawn(int entityId, double nowMs) {
    q_.onSpawn(entityId, nowMs);
    if (rec_ && rec_->recording()) {
        rec_->record("qp.spawn " + std::to_string(entityId) + " " + tokNum(nowMs), "qp.spawn " + tokDigest(ServicesAccess::queue(q_)));
    }
}

utilities::QueuePartyDetector::Result QueueMirror::poll(double nowMs) {
    auto r = q_.poll(nowMs);
    if (rec_ && rec_->recording()) {
        std::string s = "qp.poll " + tokBool(r.requeueSuggested) + " " + std::to_string(r.parties.size());
        for (const auto& p : r.parties) s += " " + std::to_string(p.size) + " " + std::to_string(p.minId) + " " + std::to_string(p.maxId);
        rec_->record("qp.poll " + tokNum(nowMs), s + " " + tokDigest(ServicesAccess::queue(q_)));
    }
    return r;
}

void QueueMirror::reset() {
    q_.reset();
    if (rec_ && rec_->recording()) rec_->record("qp.reset", "qp.reset " + tokDigest(ServicesAccess::queue(q_)));
}

int recordedMaxPartySize(ServicesRecorder* rec, const std::string& modeText) {
    const int r = utilities::maxPartySizeFromMode(modeText);
    if (rec && rec->recording()) rec->record("fn.mode " + tokBytes(modeText), "fn.mode " + std::to_string(r));
    return r;
}

bool recordedQuickBuy(ServicesRecorder* rec, const std::string& firstSlotName) {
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

}  // namespace vigil::shadow
