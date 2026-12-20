#include "file_events.h"

#include <atomic>

namespace vigil::files {
namespace {
std::atomic<Observer> g_observer{nullptr};
}  // namespace

void setObserver(Observer observer) { g_observer.store(observer); }

void replaced(const std::string& path, const std::string& data) {
    if (Observer o = g_observer.load()) o(Write::Replace, path, data.data(), data.size());
}

void appended(const std::string& path, const std::string& data) {
    if (Observer o = g_observer.load()) o(Write::Append, path, data.data(), data.size());
}

std::uint64_t digest(const char* data, std::size_t len) {
    std::uint64_t h = 14695981039346656037ull;
    for (std::size_t i = 0; i < len; ++i) {
        h ^= static_cast<unsigned char>(data[i]);
        h *= 1099511628211ull;
    }
    return h;
}

}  // namespace vigil::files
