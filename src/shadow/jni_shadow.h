// The live JNI shadow's C++ side (P9_PLAN.md §4.3; rust/crates/vigil-runtime/src/jshadow.rs). While the
// C++ runtime drives, each read point hands its readout to the Rust adapter, which reads the same JVM
// beside it with the same `now` and compares (tolerance 0). The shadow never writes to the game.
//
// Behaviour-neutral: with no shadow running (diagnostics.jniShadow off, a tape recording, the Rust runtime
// driving, or the shadow stopped) active() is false and the read points build no readout.
#pragma once

#include "vigil_runtime_abi.h"
#include "vigil_tape.h"

#include <jni.h>

#include <chrono>
#include <cstdint>
#include <cstring>
#include <deque>
#include <string>
#include <vector>

namespace vigil::jshadow {

enum Step : uint32_t { kServer = 1, kContext = 2, kChat = 3, kSample = 4, kScreen = 5, kFastBuy = 6, kWorld = 7 };

// S5's read points (jshadow.rs `screen`).
enum ScreenRead : int32_t { kMenu = 0, kMenuKey = 1, kReturn = 2 };

inline bool active() { return vigil_rs_jshadow_active() != 0; }

// A readout: tape values; the bytes of strings are kept here.
class Readout {
public:
    Readout& b(bool v) { return add({tape::kBool, v ? 1u : 0u, nullptr, 0}); }
    Readout& i32(int32_t v) { return add({tape::kInt, static_cast<uint64_t>(static_cast<uint32_t>(v)), nullptr, 0}); }
    Readout& u64(uint64_t v) { return add({tape::kU64, v, nullptr, 0}); }
    Readout& f32(float v) {
        uint32_t bits = 0;
        std::memcpy(&bits, &v, sizeof bits);
        return add({tape::kFloat, bits, nullptr, 0});
    }
    Readout& f64(double v) {
        uint64_t bits = 0;
        std::memcpy(&bits, &v, sizeof bits);
        return add({tape::kDouble, bits, nullptr, 0});
    }
    Readout& str(const std::string& s) {
        const std::string& kept = strings_.emplace_back(s);
        return add({tape::kBytes, 0, reinterpret_cast<const uint8_t*>(kept.data()), kept.size()});
    }
    // Appends `other`'s values (its strings stay where they are: `other` must outlive this readout's use).
    Readout& append(const Readout& other) {
        values_.insert(values_.end(), other.values_.begin(), other.values_.end());
        return *this;
    }
    const std::vector<VigilRsTapeValue>& values() const { return values_; }

private:
    Readout& add(VigilRsTapeValue v) {
        values_.push_back(v);
        return *this;
    }
    std::vector<VigilRsTapeValue> values_;
    std::deque<std::string> strings_;
};

using Clock = std::chrono::steady_clock;
inline Clock::time_point started() { return Clock::now(); }
inline uint64_t elapsedNs(Clock::time_point t) {
    return static_cast<uint64_t>(std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now() - t).count());
}

// One step after the C++ read: true if the Rust readout was equal.
inline bool step(JNIEnv* env, jobject mc, Step s, double now, uint64_t cppNs, const Readout& r, const void* aux = nullptr) {
    return vigil_rs_jshadow_step(env, mc, s, now, cppNs, r.values().data(), r.values().size(), aux) != 0;
}

}  // namespace vigil::jshadow
