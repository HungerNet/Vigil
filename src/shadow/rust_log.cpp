#include "rust_log.h"

#include "../core/log.h"
#include "vigil_runtime_abi.h"

#include <cstring>
#include <filesystem>
#include <vector>

namespace vigil::shadow {
namespace {

std::wstring widen(const std::string& path) { return std::filesystem::path(path).wstring(); }

void sinkInit(const std::string& dir) {
    const std::wstring w = widen(dir);
    vigil_rs_log_init(reinterpret_cast<const uint16_t*>(w.data()), w.size());
}

void sinkWrite(const char* channel, const std::string& message) {
    vigil_rs_log_write(reinterpret_cast<const uint8_t*>(channel), std::strlen(channel),
                       reinterpret_cast<const uint8_t*>(message.data()), message.size());
}

std::vector<std::string> sinkRecent(std::size_t maxLines) {
    std::vector<std::string> out;
    VigilRsBuffer buf{};
    if (vigil_rs_log_recent(maxLines, &buf) == 0 && buf.ptr) {
        std::size_t at = 0;
        while (at + 4 <= buf.len) {
            uint32_t n = 0;
            std::memcpy(&n, buf.ptr + at, 4);
            at += 4;
            if (n > buf.len - at) break;
            out.emplace_back(reinterpret_cast<const char*>(buf.ptr + at), n);
            at += n;
        }
    }
    vigil_rs_buffer_free(buf);
    return out;
}

const log::Sink kRustLog{sinkInit, sinkWrite, sinkRecent};

}  // namespace

void installRustLog() { log::setSink(&kRustLog); }

std::string rustDataDirectory(const std::string& fallbackDir) {
    const std::wstring w = fallbackDir.empty() ? std::wstring() : widen(fallbackDir);
    VigilRsBuffer buf{};
    std::wstring dir;
    if (vigil_rs_data_directory(reinterpret_cast<const uint16_t*>(w.data()), w.size(), &buf) == 0 && buf.ptr) {
        dir.resize(buf.len / 2);
        std::memcpy(dir.data(), buf.ptr, dir.size() * 2);
    }
    vigil_rs_buffer_free(buf);
    return std::filesystem::path(dir).string();
}

}  // namespace vigil::shadow
