#include "clock.h"

#include <atomic>
#include <chrono>

namespace vigil::clock {

namespace {
std::atomic<double (*)()> g_reader{nullptr};
}  // namespace

void setReader(double (*reader)()) { g_reader.store(reader); }

double epochNowMs() {
    if (auto r = g_reader.load()) return r();
    return systemEpochMs();
}

double systemEpochMs() {
    using namespace std::chrono;
    return static_cast<double>(duration_cast<milliseconds>(system_clock::now().time_since_epoch()).count());
}

}  // namespace vigil::clock
