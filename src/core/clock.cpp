#include "clock.h"

#include <chrono>

namespace vigil::clock {

double epochNowMs() {
    using namespace std::chrono;
    return static_cast<double>(duration_cast<milliseconds>(system_clock::now().time_since_epoch()).count());
}

}  // namespace vigil::clock
