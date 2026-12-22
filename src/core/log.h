#pragma once
// Vigil — lightweight channel logger.
// Each channel writes to <data>/logs/<channel>.log, capped and rotated. The most recent lines
// of all channels are also kept in memory for the Status page.
//
// One writer per process (P9_PLAN.md D10): a binary that links vigil_runtime.lib (Vigil.dll) installs
// the Rust log as the sink before init() (src/shadow/rust_log.h), and every line then goes to it, with
// the same formats and rotation. Without a sink (VigilLauncherProbe, the instruments) this file writes.

#include <cstddef>
#include <string>
#include <vector>

namespace vigil::log {

struct Sink {
    void (*init)(const std::string& logDirectory);
    void (*write)(const char* channel, const std::string& message);
    std::vector<std::string> (*recent)(std::size_t maxLines);
};
// Installs (or, with nullptr, removes) the writer every call below forwards to.
void setSink(const Sink* sink);

void init(const std::string& logDirectory);
const std::string& directory();
void write(const char* channel, const std::string& message);
void writef(const char* channel, const char* fmt, ...);
// Newest last; "HH:MM:SS  channel  message".
std::vector<std::string> recent(std::size_t maxLines);

}  // namespace vigil::log
