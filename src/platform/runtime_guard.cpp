#include "runtime_guard.h"

#include <cstdio>
#include <cstring>

namespace vigil::platform {
namespace {

constexpr std::size_t kInfoSize = 256;
constexpr std::size_t kReasonSize = 512;

std::wstring objectName(const wchar_t* kind, DWORD pid) {
    wchar_t name[96];
    swprintf_s(name, L"Local\\Vigil.%s.%lu", kind, pid);
    return name;
}

// "version\nbuild\n" in a small shared block.
bool parseInfo(const char* block, RuntimeInfo& out) {
    std::string text(block, strnlen(block, kInfoSize));
    const auto a = text.find('\n');
    if (a == std::string::npos) return false;
    out.version = text.substr(0, a);
    const auto b = text.find('\n', a + 1);
    out.build = text.substr(a + 1, b == std::string::npos ? std::string::npos : b - a - 1);
    return !out.version.empty();
}

HANDLE g_runtimeMutex = nullptr;
HANDLE g_runtimeInfo = nullptr;

}  // namespace

bool claimRuntime(const char* version, const char* build, RuntimeInfo& holder) {
    const DWORD pid = GetCurrentProcessId();
    HANDLE m = CreateMutexW(nullptr, FALSE, objectName(L"Runtime", pid).c_str());
    if (!m) return true;   // cannot tell; never block a start on an OS failure
    if (GetLastError() == ERROR_ALREADY_EXISTS) {
        CloseHandle(m);
        if (HANDLE info = OpenFileMappingW(FILE_MAP_READ, FALSE, objectName(L"RuntimeInfo", pid).c_str())) {
            if (const char* view = static_cast<const char*>(MapViewOfFile(info, FILE_MAP_READ, 0, 0, kInfoSize))) {
                parseInfo(view, holder);
                UnmapViewOfFile(view);
            }
            CloseHandle(info);
        }
        return false;
    }
    g_runtimeMutex = m;   // held for the life of the process
    g_runtimeInfo = CreateFileMappingW(INVALID_HANDLE_VALUE, nullptr, PAGE_READWRITE, 0, kInfoSize,
                                       objectName(L"RuntimeInfo", pid).c_str());
    if (g_runtimeInfo) {
        if (char* view = static_cast<char*>(MapViewOfFile(g_runtimeInfo, FILE_MAP_WRITE, 0, 0, kInfoSize))) {
            std::snprintf(view, kInfoSize, "%s\n%s\n", version, build);
            UnmapViewOfFile(view);
        }
    }
    return true;
}

void publishFailureReason(DWORD pid, const std::string& reason) {
    HANDLE ch = OpenFileMappingW(FILE_MAP_WRITE, FALSE, objectName(L"FailReason", pid).c_str());
    if (!ch) return;
    if (char* view = static_cast<char*>(MapViewOfFile(ch, FILE_MAP_WRITE, 0, 0, kReasonSize))) {
        std::snprintf(view, kReasonSize, "%s", reason.c_str());
        UnmapViewOfFile(view);
    }
    CloseHandle(ch);
}

bool signalLauncher(const wchar_t* kind) {
    HANDLE e = OpenEventW(EVENT_MODIFY_STATE, FALSE, objectName(kind, GetCurrentProcessId()).c_str());
    if (!e) return false;
    SetEvent(e);
    CloseHandle(e);
    return true;
}

}  // namespace vigil::platform
