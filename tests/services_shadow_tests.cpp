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

// The feature test's identity scenario (tests/feature_tests.cpp "identity service"), on `s`.
void identityScenario(identity::Service& s) {
    identity::registerSettings();
    s.setFetcher([](const std::string& url, int& status, std::string& body, std::string&) {
        status = 200;
        if (url.find("sessionserver") != std::string::npos) body = R"({"id":"069a79f444e94726a5befca90e38aaf5","name":"Notch"})";
        else body = url.find("finals") != std::string::npos
                        ? R"({"success":true,"data":[{"name":"Alpha","distance":0},{"name":"Bravo","distance":0}]})"
                        : R"({"success":true,"data":[{"name":"Bravo","distance":0},{"name":"Charlie","distance":0}]})";
        return true;
    });
    const std::string b64 =
        "eyJwcm9maWxlSWQiOiIwNjlhNzlmNDQ0ZTk0NzI2YTViZWZjYTkwZTM4YWFmNSIsInByb2ZpbGVOYW1lIjoiTm90Y2giLCJ0ZXh0dXJlcyI6"
        "eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYWJjMTIzIn19fQ==";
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
    EXPECT(st.abi == VIGIL_RS_ABI_VERSION && st.buildInfo.find("C ABI 3") != std::string::npos, "build %s", st.buildInfo.c_str());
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

int main(int argc, char** argv) {
    const Test tests[] = {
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
