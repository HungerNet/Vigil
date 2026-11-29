#pragma once
// Vigil — lightweight channel logger.
// Each channel writes to <data>/logs/<channel>.log, capped and rotated. The most recent lines
// of all channels are also kept in memory for the Status page.

#include <cstddef>
#include <string>
#include <vector>

namespace vigil::log {

void init(const std::string& logDirectory);
const std::string& directory();
void write(const char* channel, const std::string& message);
void writef(const char* channel, const char* fmt, ...);
// Newest last; "HH:MM:SS  channel  message".
std::vector<std::string> recent(std::size_t maxLines);

// While it lives, every line of `channel` written on this thread goes into `into` instead of the
// log (not written, not kept in memory). RUST_PLAN P5: the C++ engine runs beside the Rust engine as
// its standby; the Rust engine's "detections" lines are the ones written, the standby's are kept
// aside and written only if it takes over in the middle of a call.
class DivertScope {
public:
    DivertScope(const char* channel, std::vector<std::string>* into);
    ~DivertScope();
    DivertScope(const DivertScope&) = delete;
    DivertScope& operator=(const DivertScope&) = delete;

private:
    const char* previousChannel_;
    std::vector<std::string>* previousInto_;
};

}  // namespace vigil::log
