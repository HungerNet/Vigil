#include "identity.h"

#include "../core/settings.h"

#include <algorithm>
#include <cctype>

namespace vigil::identity {

namespace {

std::string lower(std::string s) {
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return s;
}

std::string stripDashes(const std::string& s) {
    std::string out;
    for (char c : s) if (c != '-') out.push_back(c);
    return out;
}

IdentitySettings g_settings;

}  // namespace

// ── Settings ─────────────────────────────────────────────────────────────────────────────────

void registerSettings() {
    if (g_settings.skinDenick) return;
    auto& S = Settings::instance();
    auto grp = [](Setting& s, bool adv = false) -> Setting& { s.group = "Identity"; s.advanced = adv; return s; };
    g_settings.skinDenick = &grp(S.addBool("identity.skinDenick", "Skin denicker", true,
                                           "Recognises nicked players and identifies the account that owns their skin. "
                                           "Looking up an owner contacts Mojang's public profile service."));
    g_settings.autoLookup = &grp(S.addBool("identity.autoLookup", "Look up automatically", true,
                                           "Look up skin owners as soon as a nicked player is seen. When off, lookups "
                                           "happen only when you ask for one in a player's Identity tab."));
    g_settings.numberDenick = &grp(S.addBool("identity.numberDenick", "Number denicker", false,
                                             "Uses the lifetime counters Bed Wars announces (\"final #23,835\", \"bed "
                                             "#21,362\") to find candidate accounts for nicked players. Requires your own "
                                             "Bordic API key."));
    g_settings.bordicKey = &grp(S.addText("identity.bordicKey", "Bordic API key", "",
                                          "Your personal key for the number denicker. Stored only in Vigil's "
                                          "configuration file and sent only to Bordic."));
    g_settings.announce = &grp(S.addBool("identity.announce", "Announce in chat", true,
                                         "Print a Vigil chat line when a nicked player is identified."), true);
}

const IdentitySettings& settings() { return g_settings; }

Config currentConfig() {
    Config c;
    c.skinDenick = g_settings.skinDenick && g_settings.skinDenick->b();
    c.autoLookup = g_settings.autoLookup && g_settings.autoLookup->b();
    c.numberDenick = g_settings.numberDenick && g_settings.numberDenick->b();
    c.announce = g_settings.announce && g_settings.announce->b();
    if (g_settings.bordicKey) c.bordicKey = g_settings.bordicKey->text;
    return c;
}

// ── UI helpers ───────────────────────────────────────────────────────────────────────────────

std::string normalizeUuid(const std::string& any) {
    const std::string c = lower(stripDashes(any));
    if (c.size() != 32) return {};
    for (char ch : c) if (!std::isxdigit(static_cast<unsigned char>(ch))) return {};
    return c.substr(0, 8) + "-" + c.substr(8, 4) + "-" + c.substr(12, 4) + "-" + c.substr(16, 4) + "-" + c.substr(20);
}

int uuidVersion(const std::string& uuid) {
    const std::string n = normalizeUuid(uuid);
    if (n.empty()) return 0;
    const char v = n[14];
    return std::isdigit(static_cast<unsigned char>(v)) ? v - '0' : 0;
}

const char* lookupName(Lookup l) {
    switch (l) {
        case Lookup::Idle: return "Not looked up";
        case Lookup::Pending: return "Looking up";
        case Lookup::Done: return "Done";
        case Lookup::Failed: return "Failed";
        case Lookup::Disabled: return "Off";
    }
    return "";
}

// ── The façade ───────────────────────────────────────────────────────────────────────────────

Service& Service::instance() {
    static Service s;
    return s;
}

void Service::stop() {
    if (Driver* d = driver_.load()) d->stop();
}

void Service::observe(const std::string& key, const std::string& name, const std::string& uuid, const std::string& texturesBase64) {
    if (key.empty()) return;
    if (Driver* d = driver_.load()) d->observe(key, name, uuid, texturesBase64);
}

void Service::requestSkinLookup(const std::string& key) {
    if (Driver* d = driver_.load()) d->requestSkinLookup(key);
}

void Service::onChatLine(const std::string& cleanLine) {
    if (Driver* d = driver_.load()) d->onChatLine(cleanLine);
}

void Service::resetGame() {
    if (Driver* d = driver_.load()) d->resetGame();
}

std::vector<std::string> Service::takeAnnouncements() {
    if (Driver* d = driver_.load()) return d->takeAnnouncements();
    return {};
}

bool Service::find(const std::string& key, Profile& out) const {
    std::lock_guard<std::mutex> lk(mu_);
    auto it = profiles_.find(key);
    if (it == profiles_.end()) return false;
    out = it->second;
    return true;
}

bool Service::findByName(const std::string& name, Profile& out) const {
    std::lock_guard<std::mutex> lk(mu_);
    auto n = byName_.find(lower(name));
    if (n == byName_.end()) return false;
    auto it = profiles_.find(n->second);
    if (it == profiles_.end()) return false;
    out = it->second;
    return true;
}

std::vector<Profile> Service::nicked() const {
    std::lock_guard<std::mutex> lk(mu_);
    std::vector<Profile> out;
    for (const auto& [k, p] : profiles_) {
        (void)k;
        if (p.nicked) out.push_back(p);
    }
    return out;
}

ServiceStats Service::stats() const {
    std::lock_guard<std::mutex> lk(mu_);
    ServiceStats s = stats_;
    s.pending = static_cast<int>(jobs_.size());
    return s;
}

}  // namespace vigil::identity
