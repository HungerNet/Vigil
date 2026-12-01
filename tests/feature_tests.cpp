// Vigil feature tests — Utilities (Auto Who, party detectors, Fast Buy) and identity tools
// (nick detection, textures decoding, counter parsing, number denicker narrowing).
//
// Since the C++ services were removed (RUST_PLAN.md P7A completion) these tests run on the product
// path: the utilities through the clients UtilitiesRuntime uses and the identity tools through the
// façade, both driven by the Rust services exactly as in Vigil.dll (src/shadow/services_driver.h).
// Names and expectations are unchanged (tests/test-parity.json: their Rust twins in
// rust/crates/vigil-services/tests/features.rs); each utility object is a fresh Rust service.

#include "../src/core/settings.h"
#include "../src/identity/identity.h"
#include "../src/shadow/services_access.h"
#include "../src/shadow/services_driver.h"
#include "services_generator.h"

#include <chrono>
#include <cstdio>
#include <fstream>
#include <memory>
#include <string>
#include <thread>
#include <vector>

using namespace vigil;

#include "test_framework.h"

using vigil::test::Test;
using vigil::test::runSuite;

namespace {

// Fresh Rust services behind a façade, as Vigil.dll starts them.
struct Services {
    std::unique_ptr<identity::Service> facade = ServicesAccess::makeFacade();
    shadow::ServicesDriver driver;
    explicit Services(std::function<identity::Config()> config = {}, identity::Fetch fetch = {}) {
        shadow::IdentityHooks hooks;
        hooks.config = config ? std::move(config) : [] { return identity::Config{}; };
        hooks.fetch = std::move(fetch);
        hooks.pauseMs = 1;
        started = driver.start(facade.get(), std::move(hooks));
        if (!started) std::printf("    the Rust services could not start: %s\n", driver.status().reason.c_str());
    }
    ~Services() { driver.shutdown(); }
    bool started = false;
};

const char* const kStart = "Protect your bed and destroy the enemy beds.";

// Whether a fresh, enabled Auto Who schedules /who on this line (the trigger match).
bool triggers(const char* line) {
    Services s;
    shadow::AutoWhoClient w;
    w.setCaller(&s.driver);
    w.setEnabled(true);
    return w.onChat(line, 1000.0, 0.0);
}

// The announcement two lines make on a fresh party detector (an empty list: no party).
std::vector<utilities::PartyAnnouncement> partyOf(const char* first, const char* second) {
    Services s;
    shadow::PartyChatClient d;
    d.setCaller(&s.driver);
    d.onChat(first, 0.0);
    d.onChat(second, 0.0);
    return d.poll(1000.0);
}

const char* const kNotchTextures =
    "eyJwcm9maWxlSWQiOiIwNjlhNzlmNDQ0ZTk0NzI2YTViZWZjYTkwZTM4YWFmNSIsInByb2ZpbGVOYW1lIjoiTm90Y2giLCJ0ZXh0dXJlcyI6"
    "eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYWJjMTIzIn19fQ==";
const char* const kNickUuid = "0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b";

// The identity tools with the number denicker on and no transport (a lookup fails; nothing is sent).
identity::Config numbersOn() {
    identity::Config c;
    c.skinDenick = true;
    c.numberDenick = true;
    c.announce = true;
    c.bordicKey = "test-key";
    return c;
}

// The counter a chat line gives a nicked player named `name` (which counter slot it fills).
identity::Profile counterOf(const std::string& name, const std::string& line) {
    Services s(numbersOn);
    s.facade->observe("nick", name, kNickUuid, "");
    s.facade->onChatLine(line);
    identity::Profile p;
    s.facade->find("nick", p);
    return p;
}

}  // namespace

static void testWhoTriggers() {
    EXPECT(triggers("Protect your bed and destroy the enemy beds."), "bed wars start");
    EXPECT(triggers("                Gather resources and equipment on your island"), "skywars start");
    EXPECT(triggers("Opponent: [MVP+] Someone"), "duels opponent");
    EXPECT(!triggers("[MVP+] Chatter: protect your bed guys"), "player chat must not trigger");
    EXPECT(!triggers("Welcome to Hypixel!"), "unrelated line");
    Services s;
    shadow::AutoWhoClient w;
    w.setCaller(&s.driver);
    w.setEnabled(true);
    EXPECT(w.onChat(kStart, 1000.0, 400.0), "first trigger schedules");
    EXPECT(!w.due(1300.0) && w.due(1400.0), "respects delay");
    w.markSent();
    EXPECT(!w.onChat(kStart, 2000.0, 400.0), "cooldown blocks duplicate");
    EXPECT(w.onChat(kStart, 9000.0, 0.0), "next game schedules again");
}

// Disabled must mean fully disabled: no scheduling, no queued or delayed sends, no retries.
static void testAutoWhoDisabled() {
    Services s1, s2, s3;
    shadow::AutoWhoClient off;
    off.setCaller(&s1.driver);
    EXPECT(!off.onChat(kStart, 1000.0, 0.0), "a disabled Auto Who schedules nothing");
    EXPECT(!off.due(5000.0) && !off.pending(), "nothing is due while disabled");

    // Scheduled, then turned off before the delay elapsed: never sent, not even after re-enabling.
    shadow::AutoWhoClient w;
    w.setCaller(&s2.driver);
    w.setEnabled(true);
    EXPECT(w.onChat(kStart, 1000.0, 400.0), "sanity: schedules while enabled");
    w.setEnabled(false);
    EXPECT(!w.due(1400.0), "not due after being turned off");
    w.setEnabled(true);
    EXPECT(!w.due(60000.0) && !w.pending(), "re-enabling later does not send the stale /who");

    // Retrying, then turned off: retries stop for good.
    shadow::AutoWhoClient r;
    r.setCaller(&s3.driver);
    r.setEnabled(true);
    r.onChat(kStart, 0.0, 0.0);
    EXPECT(r.due(0.0), "sanity: due immediately");
    r.markFailed(0.0);
    r.setEnabled(false);
    r.setEnabled(true);
    EXPECT(!r.due(1000.0) && !r.pending(), "retries do not resume after a disable");

    // The cooldown is not carried across a disable: the next real game start schedules normally.
    EXPECT(r.onChat(kStart, 1500.0, 0.0), "a fresh game start after re-enabling schedules");
}

static void testPartyChat() {
    auto join = partyOf("Kestrel has joined (5/16)!", "Other has joined (6/16)!");
    EXPECT(join.size() == 1 && join[0].joined && !join[0].names.empty() && join[0].names[0] == "Kestrel", "join parse");
    auto quit = partyOf("Kestrel has quit!", "Other has quit!");
    EXPECT(quit.size() == 1 && !quit[0].joined && !quit[0].names.empty() && quit[0].names[0] == "Kestrel", "quit parse");
    EXPECT(partyOf("[VIP] Kestrel: has joined (lol/)", "Other has joined (6/16)!").empty(), "player chat ignored");
    Services s;
    shadow::PartyChatClient d;
    d.setCaller(&s.driver);
    d.onChat("Alpha has joined (5/16)!", 0.0);
    d.onChat("Bravo has joined (6/16)!", 40.0);
    d.onChat("Charlie has joined (7/16)!", 80.0);
    EXPECT(d.poll(300.0).empty(), "batch still settling");
    auto out = d.poll(800.0);
    EXPECT(out.size() == 1 && out[0].joined && out[0].size == 3, "party of 3 joined (got %zu)", out.size());
    d.onChat("Solo has joined (8/16)!", 2000.0);
    EXPECT(d.poll(3000.0).empty(), "single join is not a party");
    d.onChat("Alpha has quit!", 4000.0);
    d.onChat("Bravo has quit!", 4010.0);
    out = d.poll(5000.0);
    EXPECT(out.size() == 1 && !out[0].joined && out[0].size == 2, "party of 2 quit");
}

static void testQueueParty() {
    Services s;
    shadow::ServicesCaller* c = &s.driver;
    EXPECT(shadow::maxPartySizeFromMode(c, "Mode: Doubles") == 2, "doubles");
    EXPECT(shadow::maxPartySizeFromMode(c, "4v4v4v4") == 4, "fours");
    EXPECT(shadow::maxPartySizeFromMode(c, "3v3v3v3") == 3, "threes");
    EXPECT(shadow::maxPartySizeFromMode(c, "BEDWARS_EIGHT_ONE") == 1, "solo");
    shadow::QueueClient q;
    q.setCaller(c);
    q.setActive(true, 0.0);
    q.setMaxPartySize(2, 0.0);
    for (int id : {4601, 4602, 4603, 4604, 4610}) q.onSpawn(id, 10.0);
    auto r = q.poll(700.0);
    EXPECT(r.parties.size() == 2, "run of 4 in doubles = 2 parties (got %zu)", r.parties.size());
    if (r.parties.size() == 2) EXPECT(r.parties[0].minId == 4601 && r.parties[1].maxId == 4604, "ranges");
    q.onSpawn(4605, 1000.0);
    r = q.poll(1700.0);
    EXPECT(r.parties.empty(), "already-announced ids are not re-announced");
    Services s2;
    shadow::QueueClient fresh;
    fresh.setCaller(&s2.driver);
    fresh.setActive(true, 0.0);
    fresh.setMaxPartySize(4, 0.0);
    fresh.onSpawn(12, 10.0);
    fresh.onSpawn(13, 10.0);
    r = fresh.poll(700.0);
    EXPECT(r.requeueSuggested && r.parties.empty(), "low ids suggest a requeue");
}

static void testFastBuy() {
    Services s;
    EXPECT(shadow::isQuickBuyMenu(&s.driver, "\xC2\xA7" "aQuick Buy"), "formatted title");
    EXPECT(!shadow::isQuickBuyMenu(&s.driver, "Blocks"), "other shop tab");
}

static void testIdentityHelpers() {
    using namespace identity;
    // The UI's helpers (C++ until P7C).
    EXPECT(uuidVersion("0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b") == 1, "v1 nick uuid");
    EXPECT(uuidVersion("069a79f444e94726a5befca90e38aaf5") == 4, "v4 real uuid without dashes");
    EXPECT(uuidVersion("nope") == 0, "malformed");
    EXPECT(normalizeUuid("069A79F444E94726A5BEFCA90E38AAF5") == "069a79f4-44e9-4726-a5be-fca90e38aaf5", "normalize");
    // The textures a nicked player is seen with, as the Rust service decodes them (no lookup: automatic
    // lookups are off).
    // {"profileId":"069a79f444e94726a5befca90e38aaf5","profileName":"Notch","textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/abc123"}}}
    Services s([] {
        Config c;
        c.skinDenick = true;
        return c;
    });
    s.facade->observe("nick", "Disguised", kNickUuid, kNotchTextures);
    Profile p;
    EXPECT(s.facade->find("nick", p) && (!p.textures.profileId.empty() || !p.textures.skinHash.empty()), "textures decode");
    EXPECT(p.textures.profileName == "Notch" && p.textures.profileId == "069a79f4-44e9-4726-a5be-fca90e38aaf5", "owner");
    EXPECT(p.textures.skinHash == "abc123", "skin hash = %s", p.textures.skinHash.c_str());
    // The embedded nick pool: every hash of the frozen pool fixture is recognised as a nick skin.
    std::ifstream pool(std::string(VIGIL_FIXTURE_DIR) + "/services/nick-pool.txt");
    std::string line;
    int hashes = 0, recognised = 0;
    std::getline(pool, line);   // "count N"
    while (std::getline(pool, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty()) continue;
        const std::string key = "pool" + std::to_string(hashes++);
        const std::string json = "{\"profileId\":\"" + std::string("1111111122224333844455555555555") + "5\",\"textures\":{\"SKIN\":{\"url\":"
                                 "\"http://textures.minecraft.net/texture/" + line + "\"}}}";
        s.facade->observe(key, key, kNickUuid, test::base64(json, false));
        Profile q;
        if (s.facade->find(key, q) && q.skin == SkinKind::NickPool) ++recognised;
    }
    EXPECT(hashes > 200 && recognised == hashes, "nick pool embedded (%d of %d)", recognised, hashes);
    s.facade->observe("pool", "Pooled", kNickUuid,
                      test::base64("{\"textures\":{\"SKIN\":{\"url\":\"http://textures.minecraft.net/texture/"
                                   "4c7b0468044bfecacc43d00a3a69335a834b73937688292c20d3988cae58248d\"}}}",
                                   false));
    EXPECT(s.facade->find("pool", p) && p.skin == SkinKind::NickPool, "pool hash recognised");
    // The counters the number denicker reads (each line reaches the nicked player it names).
    p = counterOf("itzalex", "Octa117 was itzalex's final #23,835. FINAL KILL!");
    EXPECT(p.finalsNumber == "23835", "final kill parse");
    p = counterOf("itzalex", "Octa117 was itzalex\xE2\x80\x99s final #12. FINAL KILL!");
    EXPECT(p.finalsNumber == "12", "typographic apostrophe");
    p = counterOf("AidenH", "BED DESTRUCTION > Your Bed was bed #21,362 destroyed by AidenH!");
    EXPECT(p.bedsNumber == "21362", "bed parse");
}

static void testIdentityService() {
    using namespace identity;
    registerSettings();
    std::vector<std::string> urls;
    std::mutex urlsMu;
    Services s([] { return currentConfig(); },
               [&urls, &urlsMu](const std::string& url, int& status, std::string& body, std::string&) {
                   {
                       std::lock_guard<std::mutex> lk(urlsMu);
                       urls.push_back(url);
                   }
                   status = 200;
                   if (url.find("sessionserver") != std::string::npos) body = R"({"id":"069a79f444e94726a5befca90e38aaf5","name":"Notch"})";
                   else body = url.find("finals") != std::string::npos
                                   ? R"({"success":true,"data":[{"name":"Alpha","distance":0},{"name":"Bravo","distance":0}]})"
                                   : R"({"success":true,"data":[{"name":"Bravo","distance":0},{"name":"Charlie","distance":0}]})";
                   return true;
               });
    Service& svc = *s.facade;
    const std::string b64 = kNotchTextures;
    // A real (v4) player is never looked up.
    svc.observe("real", "RealPlayer", "11111111-2222-4333-8444-555555555555", b64);
    // A nicked (v1) player wearing someone else's skin is.
    svc.observe("nick", "Disguised", kNickUuid, b64);
    Settings::instance().find("identity.numberDenick")->set(1.0);
    Settings::instance().find("identity.bordicKey")->setText("test-key");
    svc.onChatLine("Victim was Disguised's final #100. FINAL KILL!");
    svc.onChatLine("BED DESTRUCTION > Red Bed was bed #200 destroyed by Disguised!");
    for (int i = 0; i < 100; ++i) {
        Profile p;
        if (svc.find("nick", p) && p.skinLookup == Lookup::Done && p.numberLookup == Lookup::Done) break;
        std::this_thread::sleep_for(std::chrono::milliseconds(20));
    }
    Profile p;
    EXPECT(svc.find("nick", p), "nicked profile tracked");
    EXPECT(p.nicked && p.skin == SkinKind::Foreign, "foreign skin");
    EXPECT(p.skinLookup == Lookup::Done && p.realName == "Notch", "skin owner resolved (%s)", p.realName.c_str());
    EXPECT(p.candidates.size() == 1 && p.candidates[0] == "Bravo", "counters intersect to one account (%zu)", p.candidates.size());
    Profile r;
    EXPECT(svc.find("real", r) && !r.nicked, "real player not nicked");
    int sessionLookups = 0;
    {
        std::lock_guard<std::mutex> lk(urlsMu);
        for (const auto& u : urls) if (u.find("sessionserver") != std::string::npos) ++sessionLookups;
    }
    EXPECT(sessionLookups == 1, "exactly one owner lookup (%d)", sessionLookups);
    svc.stop();
}

int main(int argc, char** argv) {
    const Test tests[] = {
        {"who triggers", testWhoTriggers},
        {"auto who disabled means disabled", testAutoWhoDisabled},
        {"party chat detector", testPartyChat},
        {"queue party detector", testQueueParty},
        {"fast buy menu", testFastBuy},
        {"identity helpers", testIdentityHelpers},
        {"identity service", testIdentityService},
    };
    return runSuite(argc, argv, tests, "features");
}
