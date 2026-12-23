// The platform's log lines, written by the runtime's log (one writer per process, P9_PLAN.md D10).
#pragma once

#include "vigil_runtime_abi.h"

#include <cstdarg>
#include <cstdio>
#include <cstring>
#include <string>

namespace vigil::log {

inline void write(const char* channel, const std::string& message) {
    vigil_rs_log_write(reinterpret_cast<const uint8_t*>(channel), std::strlen(channel),
                       reinterpret_cast<const uint8_t*>(message.data()), message.size());
}

inline void writef(const char* channel, const char* fmt, ...) {
    char buf[2048];
    va_list ap;
    va_start(ap, fmt);
    std::vsnprintf(buf, sizeof(buf), fmt, ap);
    va_end(ap);
    write(channel, buf);
}

}  // namespace vigil::log
