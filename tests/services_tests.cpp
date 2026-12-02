// Vigil services tests (RUST_PLAN.md P7A completion, P7A_COMPLETION_PLAN.md V5-V8): the Rust services
// as Vigil.dll runs them — the utilities answered through the clients (no C++ object exists), the
// identity façade showing a view checked on every section, a Rust failure restarting fresh services
// once and a second one stopping them, idle answers when they are unavailable, the hostile chat line,
// masking and the cost per pump.

#include "../src/core/settings.h"
#include "../src/identity/identity.h"
#include "../src/shadow/services_access.h"
#include "../src/shadow/services_driver.h"
#include "../src/shadow/vigil_rs.h"
#include "services_generator.h"

#include <chrono>
#include <cstdio>
#include <functional>
#include <memory>
#include <mutex>
#include <string>
#include <thread>

using namespace vigil;

#include "test_framework.h"

using vigil::test::Test;
using vigil::test::runSuite;
using S = vigil::shadow::ServicesDriverStatus;

namespace {

// The feature test's transport: Notch owns the skin; the counters intersect to Bravo.
identity::Fetch scenarioFetch() {
    return [](const std::string& url, int& status, std::string& body, std::string&) {
        status = 200;
        if (url.find("sessionserver") != std::string::npos) body = R"({"id":"069a79f444e94726a5befca90e38aaf5","name":"Notch"})";
        else body = url.find("finals") != std::string::npos
                        ? R"({"success":true,"data":[{"name":"Alpha","distance":0},{"name":"Bravo","distance":0}]})"
                        : R"({"success":true,"data":[{"name":"Bravo","distance":0},{"name":"Charlie","distance":0}]})";
        return true;
    };
}

const char* const kNotchTextures =
    "eyJwcm9maWxlSWQiOiIwNjlhNzlmNDQ0ZTk0NzI2YTViZWZjYTkwZTM4YWFmNSIsInByb2ZpbGVOYW1lIjoiTm90Y2giLCJ0ZXh0dXJlcyI6"
    "eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYWJjMTIzIn19fQ==";
const char* const kNickUuid = "0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b";
const char* const kTrigger = "Protect your bed and destroy the enemy beds.";

identity::Config scenarioConfig() {
    identity::Config c;
    c.skinDenick = c.autoLookup = c.numberDenick = c.announce = true;
    c.bordicKey = "test-key";
    return c;
}

// A façade driven by the Rust services, as Vigil.dll starts them.
struct Driven {
    std::unique_ptr<identity::Service> facade = ServicesAccess::makeFacade();
    shadow::ServicesDriver driver;
    bool start(identity::Fetch fetch = scenarioFetch()) {
        shadow::IdentityHooks hooks;
        hooks.config = scenarioConfig;
        hooks.fetch = std::move(fetch);
        hooks.pauseMs = 1;
        return driver.start(facade.get(), std::move(hooks));
    }
    ~Driven() { driver.shutdown(); }
};

bool waitFor(const std::function<bool()>& done, shadow::ServicesDriver* pump = nullptr) {
    for (int i = 0; i < 1000; ++i) {
        if (pump) pump->flush();
        if (done()) return true;
        std::this_thread::sleep_for(std::chrono::milliseconds(2));
    }
    return false;
}

// The feature test's identity scenario on a driven façade; returns once both lookups are done.
bool identityScenario(Driven& d) {
    d.facade->observe("real", "RealPlayer", "11111111-2222-4333-8444-555555555555", kNotchTextures);
    d.facade->observe("nick", "Disguised", kNickUuid, kNotchTextures);
    d.facade->onChatLine("Victim was Disguised's final #100. FINAL KILL!");
    d.facade->onChatLine("BED DESTRUCTION > Red Bed was bed #200 destroyed by Disguised!");
    return waitFor([&] {
        identity::Profile p;
        return d.facade->find("nick", p) && p.skinLookup == identity::Lookup::Done && p.numberLookup == identity::Lookup::Done &&
               ServicesAccess::queuedJobs(*d.facade) == 0;
    }, &d.driver);
}

}  // namespace

static void testUtilitiesAnswered() {
    Driven d;
    EXPECT(d.start(), "the Rust services start (%s)", d.driver.status().reason.c_str());
    test::Rng r(42);
    test::Recording rec(d.driver);
    test::ActivityProbe act;
    test::utilitiesSession(r, rec, 800, act);
    d.driver.flush();
    std::size_t answered = 0;
    for (const auto& [e, res] : rec.lines) if (!res.empty() && res.rfind(e.substr(0, e.find(' ')), 0) == 0) ++answered;
    const auto st = d.driver.status();
    EXPECT(st.state == S::Running && st.restarts == 0, "running (%s)", st.reason.c_str());
    EXPECT(rec.lines.size() > 500 && answered == rec.lines.size() && st.calls == rec.lines.size(), "every call answered by Rust (%zu of %zu)",
           answered, rec.lines.size());
    EXPECT(st.abi == VIGIL_RS_ABI_VERSION && st.buildInfo.find("C ABI " + std::to_string(VIGIL_RS_ABI_VERSION)) != std::string::npos, "build %s",
           st.buildInfo.c_str());
}

// P7A_COMPLETION_PLAN.md C2: the getters UtilitiesRuntime reads come from the Rust state. In the switch
// release, with the standby off, the queue detector's `active()` read a C++ object nobody called.
static void testClientsReadRustState() {
    Driven d;
    EXPECT(d.start(), "started");
    shadow::AutoWhoClient who;
    who.setCaller(&d.driver);
    EXPECT(!who.enabled() && !who.pending(), "Auto Who starts off");
    who.setEnabled(true);
    EXPECT(who.onChat(kTrigger, 1000.0, 400.0) && who.enabled() && who.pending(), "enabled and scheduled, as Rust holds it");
    who.markSent();
    EXPECT(!who.pending(), "sent: nothing pending");
    // UtilitiesRuntime::update's queue logic, exactly.
    shadow::QueueClient queue;
    queue.setCaller(&d.driver);
    EXPECT(!queue.active() && queue.maxPartySize() == 0, "the queue detector starts inactive");
    const int maxParty = shadow::maxPartySizeFromMode(&d.driver, "Doubles");
    queue.setActive(true, 0.0);
    EXPECT(queue.active(), "active once set (the defect of the switch release with the standby off)");
    if (queue.active()) {
        if (maxParty != queue.maxPartySize()) queue.setMaxPartySize(maxParty, 0.0);
    }
    EXPECT(queue.maxPartySize() == 2, "the mode's party size (%d)", queue.maxPartySize());
    queue.onSpawn(4601, 10.0);
    queue.onSpawn(4602, 10.0);
    const auto res = queue.poll(700.0);
    EXPECT(res.parties.size() == 1 && res.parties[0].size == 2 && res.parties[0].minId == 4601, "a queue party is found");
}

static void testFacadeShowsRust() {
    Driven d;
    EXPECT(d.start(), "started");
    EXPECT(identityScenario(d), "both lookups done");
    const auto taken = d.facade->takeAnnouncements();
    d.driver.flush();
    identity::Profile p;
    EXPECT(d.facade->find("nick", p) && p.realName == "Notch" && p.skinLookup == identity::Lookup::Done, "the skin owner, through the view (%s)",
           p.realName.c_str());
    EXPECT(p.candidates.size() == 1 && p.candidates[0] == "Bravo" && p.numberLookup == identity::Lookup::Done, "the counters intersect");
    EXPECT(taken.size() == 2 && taken[0] == "Disguised|Notch" && taken[1] == "Disguised|Bravo", "the announcements (%zu)", taken.size());
    EXPECT(d.facade->stats().requests == 3 && d.facade->stats().pending == 0, "three requests, nothing pending");
    const auto st = d.driver.status();
    EXPECT(st.state == S::Running && st.requests == 3 && st.sections > 10 && st.viewChecks == st.sections,
           "every view checked (%llu of %llu sections)", static_cast<unsigned long long>(st.viewChecks), static_cast<unsigned long long>(st.sections));
    std::uint64_t all = 0;
    d.driver.identityForTests().digest(all);
    EXPECT(ServicesAccess::identityFull(*d.facade) == all, "the façade holds the Rust state");
    EXPECT(d.facade->findByName("DISGUISED", p) && p.key == "nick", "the name index too");
}

static void testIdleWithoutServices() {
    // No caller: every client answers as an idle service.
    shadow::AutoWhoClient who;
    shadow::QueueClient queue;
    shadow::PartyChatClient party;
    who.setEnabled(true);
    EXPECT(!who.onChat(kTrigger, 0.0, 0.0) && !who.due(10.0) && !who.pending(), "Auto Who: nothing scheduled");
    queue.setActive(true, 0.0);
    EXPECT(!queue.active() && queue.poll(1000.0).parties.empty(), "the queue detector: inactive");
    party.onChat("A has joined (1/16)!", 0.0);
    party.onChat("B has joined (2/16)!", 0.0);
    EXPECT(party.poll(1000.0).empty() && shadow::maxPartySizeFromMode(nullptr, "Doubles") == 0 && !shadow::isQuickBuyMenu(nullptr, "Quick Buy"),
           "nothing found");
    // A driver that could not start: Unavailable, the same idle answers, the façade does nothing.
    shadow::ServicesDriver d;
    EXPECT(!d.start(nullptr, shadow::IdentityHooks{}) && d.status().state == S::Unavailable && !d.status().reason.empty(), "unavailable: %s",
           d.status().reason.c_str());
    who.setCaller(&d);
    EXPECT(!who.onChat(kTrigger, 0.0, 0.0), "idle answers");
    auto facade = ServicesAccess::makeFacade();
    facade->observe("nick", "Disguised", kNickUuid, kNotchTextures);
    identity::Profile p;
    EXPECT(!facade->find("nick", p) && facade->takeAnnouncements().empty(), "a façade without a driver shows nothing");
}

static void testUtilityPanicRestarts() {
    Driven d;
    EXPECT(d.start(), "started");
    shadow::AutoWhoClient who;
    who.setCaller(&d.driver);
    who.setEnabled(true);
    EXPECT(who.onChat(kTrigger, 1000.0, 400.0), "scheduled");
    EXPECT(!d.driver.utilitiesForTests().selftestPanic(), "the Rust services panic");
    EXPECT(!who.due(1400.0), "the call that found the failure answers idle");
    auto st = d.driver.status();
    EXPECT(st.state == S::Restarted && st.restarts == 1 && st.reason.find("panicked") != std::string::npos, "fresh services took over: %s",
           st.reason.c_str());
    who.setEnabled(true);
    EXPECT(who.onChat(kTrigger, 5000.0, 0.0) && who.due(5000.0), "the fresh services answer (fresh state)");
    d.facade->observe("nick", "Disguised", kNickUuid, kNotchTextures);
    identity::Profile p;
    EXPECT(waitFor([&] { return d.facade->find("nick", p) && p.skinLookup == identity::Lookup::Done; }, &d.driver), "and so does the fresh identity service");
}

static void testWorkerPanicRestarts() {
    Driven d;
    EXPECT(d.start(), "started");
    d.facade->observe("real", "RealPlayer", "11111111-2222-4333-8444-555555555555", kNotchTextures);
    EXPECT(d.driver.identityForTests().selftestPanic(1) == VIGIL_RS_OK, "the Rust worker will panic on its next job");
    d.facade->observe("nick", "Disguised", kNickUuid, kNotchTextures);
    EXPECT(waitFor([&] { return d.driver.status().state == S::Restarted; }, &d.driver), "the pump notices: fresh services (%s)",
           d.driver.status().reason.c_str());
    EXPECT(d.driver.status().reason.find("worker panicked") != std::string::npos, "reason: %s", d.driver.status().reason.c_str());
    identity::Profile p;
    EXPECT(!d.facade->find("real", p) && !d.facade->find("nick", p), "the façade shows the fresh service (empty)");
    d.facade->observe("nick", "Disguised", kNickUuid, kNotchTextures);
    EXPECT(waitFor([&] { return d.facade->find("nick", p) && p.skinLookup == identity::Lookup::Done; }, &d.driver) && p.realName == "Notch",
           "a player seen again is looked up by the fresh service (%s)", p.realName.c_str());
}

static void testBrokenViewRestarts() {
    Driven d;
    EXPECT(d.start(), "started");
    d.facade->observe("real", "RealPlayer", "11111111-2222-4333-8444-555555555555", "");
    d.driver.corruptNextViewForTests();
    d.facade->observe("nick", "Disguised", kNickUuid, "");
    d.driver.flush();
    const auto st = d.driver.status();
    EXPECT(st.state == S::Restarted && st.reason.find("view") != std::string::npos, "a broken view is a failure: %s", st.reason.c_str());
    std::uint64_t all = 0;
    d.driver.identityForTests().digest(all);
    EXPECT(ServicesAccess::identityFull(*d.facade) == all, "the façade holds the fresh service's state");
}

// A result a client cannot read: a Rust failure.
static void testUnreadableResultRestarts() {
    Driven d;
    EXPECT(d.start(), "started");
    struct Garbling : shadow::ServicesCaller {
        shadow::ServicesDriver* inner = nullptr;
        bool garble = true;
        std::string call(const std::string& e) override {
            const std::string r = inner->call(e);
            return garble ? std::string("aw.chat maybe d0") : r;
        }
        void unreadable(const std::string& e, const std::string& r) override { inner->unreadable(e, r); }
    } g;
    g.inner = &d.driver;
    shadow::AutoWhoClient who;
    who.setCaller(&g);
    EXPECT(!who.onChat(kTrigger, 1000.0, 0.0), "answered idle");
    const auto st = d.driver.status();
    EXPECT(st.state == S::Restarted && st.reason.find("cannot be read") != std::string::npos, "restarted: %s", st.reason.c_str());
}

static void testSecondFailureStops() {
    Driven d;
    EXPECT(d.start(), "started");
    shadow::AutoWhoClient who;
    who.setCaller(&d.driver);
    who.setEnabled(true);
    d.facade->observe("real", "RealPlayer", "11111111-2222-4333-8444-555555555555", "");
    d.driver.utilitiesForTests().selftestPanic();
    who.setEnabled(true);   // restarted
    d.facade->observe("real", "RealPlayer", "11111111-2222-4333-8444-555555555555", "");
    d.driver.utilitiesForTests().selftestPanic();
    who.setEnabled(true);   // stopped
    const auto st = d.driver.status();
    EXPECT(st.state == S::Stopped && st.restarts == 1 && st.reason.find("after a restart") != std::string::npos, "stopped: %s", st.reason.c_str());
    EXPECT(!who.onChat(kTrigger, 9000.0, 0.0) && !who.due(9000.0), "idle answers");
    identity::Profile p;
    EXPECT(d.facade->find("real", p), "the façade keeps what it showed");
    d.facade->observe("nick", "Disguised", kNickUuid, kNotchTextures);
    std::this_thread::sleep_for(std::chrono::milliseconds(50));
    EXPECT(!d.facade->find("nick", p) && d.facade->stats().requests == 0, "nothing is observed or requested any more");
}

// A restart while the Rust worker waits for a response: the abandoned worker finishes its request
// against the old state, and nothing of it reaches the façade.
static void testRestartDuringRequest() {
    const auto quick = scenarioFetch();
    std::atomic<int> sent{0};
    Driven d;
    EXPECT(d.start([quick, &sent](const std::string& url, int& status, std::string& body, std::string& error) {
        ++sent;
        std::this_thread::sleep_for(std::chrono::milliseconds(300));
        return quick(url, status, body, error);
    }), "started");
    d.facade->observe("nick", "Disguised", kNickUuid, kNotchTextures);
    EXPECT(waitFor([&] { return d.facade->stats().requests == 1; }), "the Rust worker sent its request");
    d.driver.utilitiesForTests().selftestPanic();
    shadow::AutoWhoClient who;
    who.setCaller(&d.driver);
    who.setEnabled(true);   // the call notices: restart
    EXPECT(d.driver.status().state == S::Restarted, "restarted (%s)", d.driver.status().reason.c_str());
    std::this_thread::sleep_for(std::chrono::milliseconds(450));   // the abandoned request returns (its hooks are kept)
    identity::Profile p;
    EXPECT(!d.facade->find("nick", p) && d.facade->stats().requests == 0, "nothing of the abandoned request reaches the façade");
    EXPECT(sent.load() == 1, "it was sent once (%d)", sent.load());
}

// A10 (P7_PLAN.md §3.8): the line MSVC's std::regex gave up on is no counter line.
static void testHostileChatLine() {
    std::string hostile = "BED DESTRUCTION >";
    for (int i = 0; i < 1000; ++i) hostile += " bed #1,2 destroyed";
    Driven d;
    EXPECT(d.start(), "started");
    d.facade->observe("x", "X", kNickUuid, "");
    bool ok = true;
    try {
        d.facade->onChatLine(hostile);
    } catch (...) {
        ok = false;
    }
    d.driver.flush();
    identity::Profile p;
    EXPECT(ok && d.facade->find("x", p) && p.bedsNumber.empty() && p.numberLookup == identity::Lookup::Idle, "no exception, no counter");
    EXPECT(d.driver.status().state == S::Running && d.driver.status().viewChecks == d.driver.status().sections, "the Rust service ran it");
}

static void testMasking() {
    const std::string ev = "id.begin " + shadow::tokBytes("secret") + " x0000000000000000";
    EXPECT(shadow::maskSecrets(ev) == "id.begin <masked> x0000000000000000", "the key in an event: %s", shadow::maskSecrets(ev).c_str());
    const std::string url = "https://bordic.xyz/api/v2/resources/lookup/finals?key=secret&value=1&range=200&max=5";
    const std::string res = shadow::maskSecrets("id.begin " + shadow::tokBytes(url) + " d0000000000000000");
    EXPECT(res.find(shadow::tokBytes("secret")) == std::string::npos && res.find(shadow::tokBytes("key=<masked>&value=1")) != std::string::npos,
           "the key in a URL");
    identity::Config c;
    c.bordicKey = "secret";
    const std::string obs = "id.request " + shadow::tokBytes("k") + " " + shadow::tokCfg(c);
    EXPECT(shadow::maskSecrets(obs).find(shadow::tokBytes("secret")) == std::string::npos, "the key in a configuration");
}

static void testShutdown() {
    Driven d;
    EXPECT(d.start(), "started");
    d.driver.shutdown();
    d.facade->observe("nick", "Disguised", kNickUuid, kNotchTextures);
    identity::Profile p;
    shadow::AutoWhoClient who;
    who.setCaller(&d.driver);
    who.setEnabled(true);
    EXPECT(!d.facade->find("nick", p) && !who.onChat(kTrigger, 0.0, 0.0) && d.driver.status().state == S::Stopped,
           "after shutdown the façade forgets the driver and nothing answers");
}

static void testCost() {
    Driven d;
    EXPECT(d.start(), "started");
    test::Rng r(5);
    shadow::AutoWhoClient who;
    shadow::PartyChatClient party;
    shadow::QueueClient queue;
    who.setCaller(&d.driver);
    party.setCaller(&d.driver);
    queue.setCaller(&d.driver);
    for (int p = 0; p < 1000; ++p) {
        const double t = 1000.0 + 50.0 * p;
        if (test::chance(r, 0.1)) who.onChat(test::chatLine(r), t, 400.0);
        who.setEnabled(true);
        who.due(t);
        party.poll(t);
        queue.setActive(true, t);
        const int maxParty = shadow::maxPartySizeFromMode(&d.driver, "Doubles");
        if (queue.active()) {
            if (maxParty != queue.maxPartySize()) queue.setMaxPartySize(maxParty, t);
            queue.poll(t);
        }
        d.facade->onChatLine(test::chatLine(r));
        d.facade->takeAnnouncements();
        d.driver.flush();
    }
    const auto st = d.driver.status();
    EXPECT(st.state == S::Running, "running (%s)", st.reason.c_str());
    EXPECT(st.avgMicros < 1000.0, "average %.1f us per pump (budget 1 ms)", st.avgMicros);
    std::printf("    cost: %.1f us average, %.1f us peak per pump\n", st.avgMicros, st.peakMicros);
}

int main(int argc, char** argv) {
    const Test tests[] = {
        {"the Rust services answer the utilities", testUtilitiesAnswered},
        {"the clients read the Rust state", testClientsReadRustState},
        {"the identity facade shows the Rust state", testFacadeShowsRust},
        {"without the Rust services every answer is idle", testIdleWithoutServices},
        {"a Rust panic in a utility call: fresh services take over", testUtilityPanicRestarts},
        {"a Rust worker panic: fresh services take over", testWorkerPanicRestarts},
        {"a broken view: fresh services take over", testBrokenViewRestarts},
        {"an unreadable result: fresh services take over", testUnreadableResultRestarts},
        {"a second failure stops the services", testSecondFailureStops},
        {"a restart during a request changes nothing", testRestartDuringRequest},
        {"a chat line std::regex gave up on is no counter line", testHostileChatLine},
        {"secrets are masked", testMasking},
        {"shutdown forgets the driver", testShutdown},
        {"the driver stays within its budget", testCost},
    };
    return runSuite(argc, argv, tests, "services");
}
