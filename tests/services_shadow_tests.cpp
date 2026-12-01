// Vigil services shadow tests (RUST_PLAN.md P6, P6_PLAN.md V7): the Rust services beside the C++
// services as Vigil.dll runs them — the mirrors and the identity tap record, one Rust call per pump
// agrees, a difference is found and reported, a Rust panic, a refused chunk and a tap overflow stop
// the shadow and nothing else, off means off, and the C++ services behave the same with or without it.

#include "../src/core/settings.h"
#include "../src/identity/identity.h"
#include "../src/shadow/services_access.h"
#include "../src/shadow/services_shadow.h"
#include "../src/shadow/vigil_rs.h"
#include "services_generator.h"

#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <functional>
#include <memory>
#include <regex>
#include <sstream>
#include <string>
#include <thread>

using namespace vigil;

#include "test_framework.h"

using vigil::test::Test;
using vigil::test::runSuite;

namespace {

std::filesystem::path tempDir(const char* name) {
    const char* t = std::getenv("TEMP");
    std::filesystem::path p = std::filesystem::path(t ? t : ".") / name;
    std::error_code ec;
    std::filesystem::remove_all(p, ec);
    return p;
}

// The feature test's transport: Notch owns the skin; the counters intersect to Bravo.
identity::Service::Fetch scenarioFetch() {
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

// The feature test's identity scenario (tests/feature_tests.cpp "identity service"), on `s`.
void identityScenario(identity::Service& s) {
    identity::registerSettings();
    s.setFetcher(scenarioFetch());
    const std::string b64 = kNotchTextures;
    Settings::instance().find("identity.numberDenick")->set(1.0);
    Settings::instance().find("identity.bordicKey")->setText("test-key");
    s.observe("real", "RealPlayer", "11111111-2222-4333-8444-555555555555", b64);
    s.observe("nick", "Disguised", "0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b", b64);
    s.onChatLine("Victim was Disguised's final #100. FINAL KILL!");
    s.onChatLine("BED DESTRUCTION > Red Bed was bed #200 destroyed by Disguised!");
    for (int i = 0; i < 400; ++i) {
        identity::Profile p;
        if (s.find("nick", p) && p.skinLookup == identity::Lookup::Done && p.numberLookup == identity::Lookup::Done &&
            ServicesAccess::queuedJobs(s) == 0) {
            break;
        }
        std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(20));
}

}  // namespace

static void testAgreement() {
    auto svc = ServicesAccess::makeService(1);
    shadow::ServicesShadow sh;
    sh.start(true, svc.get(), std::string());
    EXPECT(sh.status().state == shadow::ServicesShadowStatus::Running, "running (%s)", sh.status().reason.c_str());
    test::Rng r(42);
    for (int pump = 0; pump < 20; ++pump) {
        // Each call makes fresh C++ objects: the Rust side starts a fresh session with them.
        sh.record("session " + std::to_string(pump), "session " + std::to_string(pump));
        test::utilitiesSession(r, sh, 40);
        sh.flush();
    }
    identityScenario(*svc);
    svc->takeAnnouncements();
    sh.flush();
    const auto st = sh.status();
    EXPECT(st.state == shadow::ServicesShadowStatus::Running, "still running (%s)", st.reason.c_str());
    EXPECT(st.events > 800, "events compared (%llu)", static_cast<unsigned long long>(st.events));
    EXPECT(st.requests == 3, "the three requests compared (%llu)", static_cast<unsigned long long>(st.requests));
    EXPECT(st.chunks >= 21, "one Rust call per pump with events (%llu)", static_cast<unsigned long long>(st.chunks));
    EXPECT(st.abi == VIGIL_RS_ABI_VERSION && st.buildInfo.find("C ABI " + std::to_string(VIGIL_RS_ABI_VERSION)) != std::string::npos, "build %s",
           st.buildInfo.c_str());
    sh.stop();
    svc->stop();
}

static void testDifferenceReported() {
    const std::filesystem::path dir = tempDir("vigil-services-diff");
    auto svc = ServicesAccess::makeService(1);
    shadow::ServicesShadow sh;
    sh.start(true, svc.get(), dir.string());
    shadow::AutoWhoMirror who;
    who.setRecorder(&sh);
    who.setEnabled(true);
    sh.flush();
    EXPECT(sh.status().events == 1, "the first pump agrees");
    sh.corruptNextResultForTests();
    who.onChat("Protect your bed and destroy the enemy beds.", 1000.0, 400.0);
    who.due(1500.0);
    sh.flush();
    const auto st = sh.status();
    EXPECT(st.state == shadow::ServicesShadowStatus::Different, "a difference is found (state %d)", static_cast<int>(st.state));
    EXPECT(st.reason.find("event 2 (aw.chat") != std::string::npos, "it names the event: %s", st.reason.c_str());
    EXPECT(!st.reportPath.empty() && std::filesystem::exists(st.reportPath), "a report is written");
    std::ifstream in(st.reportPath);
    std::stringstream ss;
    ss << in.rdbuf();
    EXPECT(ss.str().find("C++:    aw.chat 1 d") != std::string::npos && ss.str().find("Rust:   aw.chat 1 d") != std::string::npos,
           "the report shows both results");
    // After a difference nothing more is recorded or compared, and the C++ object is unaffected.
    EXPECT(!sh.recording(), "no longer recording");
    EXPECT(who.due(1500.0), "the C++ Auto Who still works");
    svc->onChatLine("Victim was X's final #1. FINAL KILL!");
    sh.flush();
    EXPECT(sh.status().events == st.events, "nothing more is compared");
    sh.stop();
    svc->stop();
    std::error_code ec;
    std::filesystem::remove_all(dir, ec);
}

static void testPanicCaught() {
    auto svc = ServicesAccess::makeService(1);
    shadow::ServicesShadow sh;
    sh.start(true, svc.get(), std::string());
    EXPECT(!sh.rustForTests().selftestPanic(), "the self-test panics");
    shadow::QueueMirror q;
    q.setRecorder(&sh);
    q.setActive(true, 0.0);
    sh.flush();
    const auto st = sh.status();
    EXPECT(st.state == shadow::ServicesShadowStatus::Stopped && st.reason.find("panicked") != std::string::npos, "stopped: %s",
           st.reason.c_str());
    q.setMaxPartySize(2, 0.0);
    q.onSpawn(4601, 10.0);
    q.onSpawn(4602, 10.0);
    EXPECT(q.poll(700.0).parties.size() == 1, "the C++ detector keeps working");
    sh.stop();
    svc->stop();
}

static void testRefusedChunk() {
    auto svc = ServicesAccess::makeService(1);
    shadow::ServicesShadow sh;
    sh.start(true, svc.get(), std::string());
    sh.record("nope 1", "nope");
    sh.flush();
    const auto st = sh.status();
    EXPECT(st.state == shadow::ServicesShadowStatus::Stopped && st.reason.find("refused") != std::string::npos, "stopped: %s",
           st.reason.c_str());
    sh.stop();
    svc->stop();
}

static void testTapOverflow() {
    auto svc = ServicesAccess::makeService(1);
    shadow::ServicesShadow sh;
    sh.start(true, svc.get(), std::string());
    for (std::size_t i = 0; i < shadow::ServicesShadow::kTapLimit + 10; ++i) svc->takeAnnouncements();
    sh.flush();
    const auto st = sh.status();
    EXPECT(st.state == shadow::ServicesShadowStatus::Stopped && st.reason.find("4096") != std::string::npos, "stopped: %s",
           st.reason.c_str());
    // The tap is gone: the service runs untapped.
    svc->takeAnnouncements();
    sh.flush();
    EXPECT(sh.status().events == 0, "nothing compared");
    sh.stop();
    svc->stop();
}

static void testOffMeansOff() {
    auto svc = ServicesAccess::makeService(1);
    shadow::ServicesShadow sh;
    sh.start(false, svc.get(), std::string());
    EXPECT(sh.status().state == shadow::ServicesShadowStatus::Off && !sh.recording(), "off");
    shadow::AutoWhoMirror who;
    who.setRecorder(&sh);
    who.setEnabled(true);
    svc->takeAnnouncements();
    sh.flush();
    EXPECT(sh.status().events == 0 && sh.status().chunks == 0, "nothing recorded or run");
    sh.stop();
    svc->stop();
}

// The C++ services do exactly the same with the shadow as without it: the mirrors run the C++ object
// first, and the tap only reads the identity service's state.
static void testCppUnchanged() {
    struct Quiet : shadow::ServicesRecorder {
        bool recording() const override { return false; }
        void record(std::string, std::string) override {}
    };
    // Utilities: the same session recorded and not recorded ends in the same C++ state.
    test::Rng a(7), b(7);
    test::Collector withRec;
    Quiet quiet;
    test::utilitiesSession(a, withRec, 400);
    test::utilitiesSession(b, quiet, 400);
    EXPECT(a() == b(), "the same choices were made either way");
    // Identity: the scenario with and without a tap reaches the same state.
    auto plain = ServicesAccess::makeService(1);
    identityScenario(*plain);
    plain->stop();
    auto tapped = ServicesAccess::makeService(1);
    shadow::ServicesShadow sh;
    sh.start(true, tapped.get(), std::string());
    identityScenario(*tapped);
    sh.flush();
    sh.stop();
    tapped->stop();
    // updatedMs and lastRequestMs are wall-clock: compare everything else through the public reads.
    identity::Profile p1, p2;
    EXPECT(plain->find("nick", p1) && tapped->find("nick", p2), "both tracked");
    EXPECT(p1.realName == p2.realName && p1.candidates == p2.candidates && p1.skinNote == p2.skinNote && p1.numberNote == p2.numberNote &&
               p1.skinLookup == p2.skinLookup && p1.numberLookup == p2.numberLookup,
           "same outcome (%s / %s)", p1.realName.c_str(), p2.realName.c_str());
    EXPECT(plain->stats().requests == tapped->stats().requests && plain->stats().failures == tapped->stats().failures, "same requests");
    EXPECT(sh.status().state != shadow::ServicesShadowStatus::Different, "and the shadow agreed (%s)", sh.status().reason.c_str());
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

static void testCost() {
    auto svc = ServicesAccess::makeService(0);
    shadow::ServicesShadow sh;
    sh.start(true, svc.get(), std::string());
    test::Rng r(5);
    shadow::AutoWhoMirror who;
    shadow::PartyChatMirror party;
    shadow::QueueMirror queue;
    who.setRecorder(&sh);
    party.setRecorder(&sh);
    queue.setRecorder(&sh);
    for (int p = 0; p < 1000; ++p) {
        const double t = 1000.0 + 50.0 * p;
        if (test::chance(r, 0.1)) who.onChat(test::chatLine(r), t, 400.0);
        who.setEnabled(true);
        who.due(t);
        party.poll(t);
        queue.setActive(true, t);
        queue.setMaxPartySize(shadow::recordedMaxPartySize(&sh, "Doubles"), t);
        queue.poll(t);
        svc->takeAnnouncements();
        sh.flush();
    }
    const auto st = sh.status();
    EXPECT(st.state == shadow::ServicesShadowStatus::Running, "within budget (%s)", st.reason.c_str());
    EXPECT(st.avgMicros < shadow::ServicesShadow::kBudgetMicros, "average %.1f us per pump", st.avgMicros);
    std::printf("    cost: %.1f us average, %.1f us peak per pump\n", st.avgMicros, st.peakMicros);
    sh.stop();
    svc->stop();
}

// ── The services switch (RUST_PLAN.md P7A, P7_PLAN.md V5-V7) ─────────────────────────────────

namespace {

// A façade driven by the Rust services, with the scenario's transport (and the same one on the
// façade, which uses it only after a take-over).
struct Switched {
    std::unique_ptr<identity::Service> facade = ServicesAccess::makeService(1);
    shadow::ServicesDriver driver;
    bool start(bool standby = true, const std::string& reports = std::string()) {
        identity::registerSettings();
        facade->setFetcher(scenarioFetch());
        shadow::IdentityHooks hooks;
        hooks.config = [] { return identity::currentConfig(); };
        hooks.fetch = scenarioFetch();
        hooks.pauseMs = 1;
        return driver.start(standby, facade.get(), reports, std::move(hooks));
    }
    ~Switched() {
        driver.shutdown();
        facade->stop();
    }
};

bool waitFor(const std::function<bool()>& done, shadow::ServicesDriver* pump = nullptr) {
    for (int i = 0; i < 1000; ++i) {
        if (pump) pump->flush();
        if (done()) return true;
        std::this_thread::sleep_for(std::chrono::milliseconds(2));
    }
    return false;
}

const char* const kTrigger = "Protect your bed and destroy the enemy beds.";

}  // namespace

static void testSwitchUtilitiesDrive() {
    Switched s;
    EXPECT(s.start(), "the Rust services drive (%s)", s.driver.status().reason.c_str());
    test::Rng r(42);
    // One session: its mirrors are the objects the Rust services stand for (fresh mirrors would be new
    // C++ objects facing the same Rust ones).
    test::utilitiesSession(r, s.driver, 800);
    s.driver.flush();
    const auto st = s.driver.status();
    EXPECT(st.driver == shadow::ServicesDriverStatus::Rust && st.standby == shadow::ServicesDriverStatus::Comparing, "Rust drives, the standby agrees (%s)",
           st.standbyReason.c_str());
    EXPECT(st.rustCalls > 500 && st.events == st.rustCalls, "every call answered by Rust and compared (%llu / %llu)",
           static_cast<unsigned long long>(st.rustCalls), static_cast<unsigned long long>(st.events));
    EXPECT(st.abi == 4 && st.buildInfo.find("C ABI 4") != std::string::npos, "build %s (the services switch is ABI 4)", st.buildInfo.c_str());
}

// The values come from the Rust services: with the standby off the C++ object never runs, yet the
// mirror answers.
static void testSwitchRustDecides() {
    Switched s;
    EXPECT(s.start(false), "started without a standby");
    EXPECT(s.driver.status().standby == shadow::ServicesDriverStatus::Off && s.driver.standbyForTests() == nullptr, "no standby");
    shadow::AutoWhoMirror who;
    who.setRecorder(&s.driver);
    who.setEnabled(true);
    EXPECT(who.onChat(kTrigger, 1000.0, 400.0), "the trigger schedules /who (Rust's answer)");
    EXPECT(!who.object().enabled() && !who.object().pending(), "the C++ object was never called");
    EXPECT(!who.due(1399.0) && who.due(1400.0), "due at the delay (Rust's answer)");
    shadow::QueueMirror q;
    q.setRecorder(&s.driver);
    q.setActive(true, 0.0);
    q.setMaxPartySize(shadow::recordedMaxPartySize(&s.driver, "Doubles"), 0.0);
    q.onSpawn(4601, 10.0);
    q.onSpawn(4602, 10.0);
    const auto res = q.poll(700.0);
    EXPECT(res.parties.size() == 1 && res.parties[0].size == 2 && res.parties[0].minId == 4601, "a queue party (Rust's answer)");
    EXPECT(!q.object().active(), "the C++ detector was never called");
    EXPECT(s.driver.status().rustCalls >= 9 && s.driver.status().events == 0, "answered, nothing compared");
}

static void testSwitchIdentityDrives() {
    Switched s;
    EXPECT(s.start(), "started");
    identityScenario(*s.facade);
    const auto taken = s.facade->takeAnnouncements();
    s.driver.flush();
    identity::Profile p;
    EXPECT(s.facade->find("nick", p) && p.realName == "Notch" && p.skinLookup == identity::Lookup::Done, "the skin owner, through the view (%s)",
           p.realName.c_str());
    EXPECT(p.candidates.size() == 1 && p.candidates[0] == "Bravo" && p.numberLookup == identity::Lookup::Done, "the counters intersect");
    EXPECT(taken.size() == 2 && taken[0] == "Disguised|Notch" && taken[1] == "Disguised|Bravo", "the announcements come from Rust (%zu)",
           taken.size());
    EXPECT(s.facade->stats().requests == 3 && s.facade->stats().pending == 0, "three requests, nothing pending");
    const auto st = s.driver.status();
    EXPECT(st.driver == shadow::ServicesDriverStatus::Rust && st.standby == shadow::ServicesDriverStatus::Comparing, "standby agrees (%s)",
           st.standbyReason.c_str());
    EXPECT(st.requests == 3 && st.sections > 10 && st.viewChecks == st.sections, "3 requests compared, every view checked (%llu/%llu)",
           static_cast<unsigned long long>(st.viewChecks), static_cast<unsigned long long>(st.sections));
    std::uint64_t all = 0;
    s.driver.identityForTests().digest(all);
    EXPECT(ServicesAccess::identityFull(*s.facade) == all, "the façade holds the Rust state");
    EXPECT(ServicesAccess::identityFull(*s.driver.standbyForTests()) == all, "and so does the standby");
}

static void testSwitchDifferenceKeepsRust() {
    const std::filesystem::path dir = tempDir("vigil-services-switch-diff");
    Switched s;
    EXPECT(s.start(true, dir.string()), "started");
    shadow::AutoWhoMirror who;
    who.setRecorder(&s.driver);
    who.setEnabled(true);
    s.driver.corruptNextRustResultForTests();
    who.onChat(kTrigger, 1000.0, 400.0);
    const auto st = s.driver.status();
    EXPECT(st.standby == shadow::ServicesDriverStatus::Different && st.driver == shadow::ServicesDriverStatus::Rust,
           "a difference stops the standby, Rust keeps driving (%d, %d)", static_cast<int>(st.driver), static_cast<int>(st.standby));
    EXPECT(st.standbyReason.find("aw.chat") != std::string::npos, "it names the event: %s", st.standbyReason.c_str());
    EXPECT(!st.reportPath.empty() && std::filesystem::exists(st.reportPath), "a report is written");
    std::ifstream in(st.reportPath);
    std::stringstream ss;
    ss << in.rdbuf();
    EXPECT(ss.str().find("Driving: the Rust services") != std::string::npos && ss.str().find("C++:    aw.chat 1 d") != std::string::npos &&
               ss.str().find("Rust:   aw.chat 1 d") != std::string::npos,
           "the report shows both results");
    // Rust still answers; the C++ object is no longer fed.
    EXPECT(who.due(1400.0), "Rust still answers");
    std::error_code ec;
    std::filesystem::remove_all(dir, ec);
}

static void testSwitchTakeOverUtilities() {
    Switched s;
    EXPECT(s.start(), "started");
    shadow::AutoWhoMirror who;
    who.setRecorder(&s.driver);
    who.setEnabled(true);
    EXPECT(who.onChat(kTrigger, 1000.0, 400.0), "scheduled");
    EXPECT(!s.driver.utilitiesForTests().selftestPanic(), "the Rust services panic");
    EXPECT(who.due(1400.0), "the C++ object answers, from the same state");
    const auto st = s.driver.status();
    EXPECT(st.driver == shadow::ServicesDriverStatus::TookOver && st.reason.find("panicked") != std::string::npos, "took over: %s",
           st.reason.c_str());
    EXPECT(!s.driver.driving() && !who.due(1300.0), "the C++ services drive from now on");
}

static void testSwitchTakeOverIdentity() {
    Switched s;
    EXPECT(s.start(), "started");
    s.facade->observe("real", "RealPlayer", "11111111-2222-4333-8444-555555555555", kNotchTextures);
    EXPECT(s.driver.identityForTests().selftestPanic(1) == VIGIL_RS_OK, "the Rust worker will panic on its next job");
    s.facade->observe("nick", "Disguised", "0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b", kNotchTextures);
    EXPECT(waitFor([&] { return s.driver.status().driver == shadow::ServicesDriverStatus::TookOver; }, &s.driver), "the pump notices and the C++ "
           "service takes over (%s)", s.driver.status().reason.c_str());
    EXPECT(s.driver.status().reason.find("worker panicked") != std::string::npos, "reason: %s", s.driver.status().reason.c_str());
    // The C++ worker runs the job the Rust worker had taken.
    identity::Profile p;
    EXPECT(waitFor([&] { return s.facade->find("nick", p) && p.skinLookup == identity::Lookup::Done; }), "the lookup is finished by C++ (%s)",
           identity::lookupName(p.skinLookup));
    EXPECT(p.realName == "Notch", "the owner: %s", p.realName.c_str());
    EXPECT(s.facade->find("real", p) && !p.nicked, "what the Rust service knew is kept");
    s.facade->onChatLine("Victim was Disguised's final #100. FINAL KILL!");   // the C++ service, live
    EXPECT(s.facade->takeAnnouncements().size() == 1, "announcements come from the C++ service now");
}

// A take-over while the Rust worker waits for a response: the job it had taken is queued again and the
// C++ worker finishes it.
static void testSwitchTakeOverInFlight() {
    identity::registerSettings();
    auto facade = ServicesAccess::makeService(1);
    facade->setFetcher(scenarioFetch());
    shadow::ServicesDriver d;
    shadow::IdentityHooks hooks;
    hooks.config = [] { return identity::currentConfig(); };
    const auto quick = scenarioFetch();
    hooks.fetch = [quick](const std::string& url, int& status, std::string& body, std::string& error) {
        std::this_thread::sleep_for(std::chrono::milliseconds(300));
        return quick(url, status, body, error);
    };
    hooks.pauseMs = 1;
    EXPECT(d.start(true, facade.get(), std::string(), std::move(hooks)), "started");
    facade->observe("nick", "Disguised", "0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b", kNotchTextures);
    EXPECT(waitFor([&] { return facade->stats().requests == 1; }), "the Rust worker sent its request");
    EXPECT(!d.utilitiesForTests().selftestPanic(), "the Rust services panic");
    shadow::AutoWhoMirror who;
    who.setRecorder(&d);
    who.setEnabled(true);   // the next call notices: the C++ services take over
    EXPECT(d.status().driver == shadow::ServicesDriverStatus::TookOver, "took over (%s)", d.status().reason.c_str());
    identity::Profile p;
    EXPECT(waitFor([&] { return facade->find("nick", p) && p.skinLookup == identity::Lookup::Done; }),
           "the C++ worker finishes the job the Rust worker had in flight (%s)", identity::lookupName(p.skinLookup));
    EXPECT(p.realName == "Notch", "the owner: %s", p.realName.c_str());
    std::this_thread::sleep_for(std::chrono::milliseconds(400));   // the abandoned request returns (its hooks are kept)
    d.shutdown();
    facade->stop();
}

static void testSwitchBrokenView() {
    Switched s;
    EXPECT(s.start(), "started");
    s.facade->observe("real", "RealPlayer", "11111111-2222-4333-8444-555555555555", "");
    s.driver.corruptNextViewForTests();
    s.facade->observe("nick", "Disguised", "0b4f2ba3-6c5d-1e8f-9a0b-1c2d3e4f5a6b", "");
    s.driver.flush();
    const auto st = s.driver.status();
    EXPECT(st.driver == shadow::ServicesDriverStatus::TookOver && st.reason.find("view") != std::string::npos, "a broken view is a failure: %s",
           st.reason.c_str());
    identity::Profile p;
    EXPECT(s.facade->find("nick", p) && p.nicked && s.facade->stats().requests == 0, "the façade continues from the standby's state");
}

// A10 (P7_PLAN.md §3.8): the line MSVC's std::regex gives up on is no counter line on every path.
static void testHostileChatLine() {
    std::string hostile = "BED DESTRUCTION >";
    for (int i = 0; i < 1000; ++i) hostile += " bed #1,2 destroyed";
    bool threw = false;
    try {
        std::string who, number;
        identity::parseBedBreak(hostile, who, number);
    } catch (const std::regex_error&) {
        threw = true;
    }
    EXPECT(threw, "MSVC's std::regex still gives up on it (the documented divergence)");
    auto cpp = ServicesAccess::makeService(1);
    bool ok = true;
    try {
        cpp->onChatLine(hostile);
    } catch (...) {
        ok = false;
    }
    EXPECT(ok, "the C++ service takes it as no counter line");
    Switched s;
    s.start();
    s.facade->onChatLine(hostile);
    s.driver.flush();
    const auto st = s.driver.status();
    EXPECT(st.driver == shadow::ServicesDriverStatus::Rust && st.standby == shadow::ServicesDriverStatus::Comparing && st.events >= 1,
           "the Rust service and the C++ standby agree on it (%s)", st.standbyReason.c_str());
    cpp->stop();
}

static void testSwitchCost() {
    Switched s;
    EXPECT(s.start(), "started");
    test::Rng r(5);
    shadow::AutoWhoMirror who;
    shadow::PartyChatMirror party;
    shadow::QueueMirror queue;
    who.setRecorder(&s.driver);
    party.setRecorder(&s.driver);
    queue.setRecorder(&s.driver);
    for (int p = 0; p < 1000; ++p) {
        const double t = 1000.0 + 50.0 * p;
        if (test::chance(r, 0.1)) who.onChat(test::chatLine(r), t, 400.0);
        who.setEnabled(true);
        who.due(t);
        party.poll(t);
        queue.setActive(true, t);
        queue.setMaxPartySize(shadow::recordedMaxPartySize(&s.driver, "Doubles"), t);
        queue.poll(t);
        s.facade->onChatLine(test::chatLine(r));
        s.facade->takeAnnouncements();
        s.driver.flush();
    }
    const auto st = s.driver.status();
    EXPECT(st.standby == shadow::ServicesDriverStatus::Comparing, "the standby within its budget (%s)", st.standbyReason.c_str());
    EXPECT(st.avgMicros < shadow::ServicesDriver::kBudgetMicros, "average %.1f us per pump", st.avgMicros);
    std::printf("    cost: %.1f us average, %.1f us peak per pump (Rust calls and the standby)\n", st.avgMicros, st.peakMicros);
}

int main(int argc, char** argv) {
    const Test tests[] = {
        {"the Rust services drive the utilities", testSwitchUtilitiesDrive},
        {"the Rust services decide", testSwitchRustDecides},
        {"the Rust identity service drives the facade", testSwitchIdentityDrives},
        {"a difference stops the standby and Rust keeps driving", testSwitchDifferenceKeepsRust},
        {"a Rust panic in a utility call: the C++ services take over", testSwitchTakeOverUtilities},
        {"a Rust worker panic: the C++ service takes over and finishes its job", testSwitchTakeOverIdentity},
        {"a take-over during a request: the job in flight is finished by C++", testSwitchTakeOverInFlight},
        {"a broken view: the C++ service takes over from the standby", testSwitchBrokenView},
        {"a chat line std::regex gives up on is no counter line", testHostileChatLine},
        {"the driver stays within its budget", testSwitchCost},
        {"services shadow agrees with the C++ services", testAgreement},
        {"a difference is found and reported", testDifferenceReported},
        {"a Rust panic stops the shadow only", testPanicCaught},
        {"a refused chunk stops the shadow only", testRefusedChunk},
        {"a tap overflow stops the shadow only", testTapOverflow},
        {"off means off", testOffMeansOff},
        {"the C++ services are unchanged by the shadow", testCppUnchanged},
        {"secrets are masked", testMasking},
        {"the shadow stays within its budget", testCost},
    };
    return runSuite(argc, argv, tests, "services_shadow");
}
