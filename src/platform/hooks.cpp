// Vigil platform — SwapBuffers IAT hook (UI render point) and WndProc subclass (input routing).
// The IAT technique and window subclassing are carried over unchanged from the proven legacy
// runtime; only their consumers changed.

#include "hooks.h"

#include "log.h"
#include "vigil_runtime_abi.h"
#include "vigil_tape.h"

#include <tlhelp32.h>

#include <algorithm>
#include <atomic>
#include <cctype>
#include <cstring>
#include <string>
#include <vector>

namespace vigil::platform {
namespace {

using SwapBuffersFn = BOOL(WINAPI*)(HDC);

HWND g_hwnd = nullptr;
SwapBuffersFn g_origSwap = nullptr;
std::vector<void**> g_swapSlots;
bool g_inSwap = false;

// The procedure each window had before Vigil's, kept on the window itself: the game may make a new window
// while the old one lives, or go back to one it had. It ends with the window.
constexpr const char* kOriginalProp = "Vigil.WndProc.Original";

WNDPROC originalOf(HWND hwnd) { return reinterpret_cast<WNDPROC>(GetPropA(hwnd, kOriginalProp)); }

// Chain-membership probe. When another tool subclasses the window after Vigil, its procedure
// forwards to ours, so Vigil is still in the chain and must NOT subclass again: doing so would make
// our "original" procedure theirs, which forwards back to ours — infinite recursion. A registered
// message sent to the window proves whether our procedure still receives messages. Only a window that
// handled the message can say no: silence (a busy, frozen or destroyed window) proves nothing.
UINT g_probeMsg = 0;
std::atomic<unsigned> g_probesSeen{0};

enum class Chain { In, Out, Unknown };

Chain vigilInChain(HWND hwnd) {
    if (!g_probeMsg) g_probeMsg = RegisterWindowMessageA("Vigil.WndProc.Probe");
    if (!g_probeMsg) return Chain::Unknown;
    const unsigned before = g_probesSeen.load();
    DWORD_PTR ignored = 0;
    if (!SendMessageTimeoutA(hwnd, g_probeMsg, 0, 0, SMTO_ABORTIFHUNG, 100, &ignored)) return Chain::Unknown;
    return g_probesSeen.load() != before ? Chain::In : Chain::Out;
}

LRESULT CALLBACK hookedWndProc(HWND hwnd, UINT msg, WPARAM wParam, LPARAM lParam) {
    if (g_probeMsg && msg == g_probeMsg) {
        ++g_probesSeen;
        return 0;   // ours; never forwarded
    }
    LRESULT result = 0;
    {
        tape::Entry entry(tape::kClient, tape::entry::kWindowMessage,
                          {tape::U64(msg), tape::U64(static_cast<uint64_t>(wParam)), tape::I64(static_cast<int64_t>(lParam))});
        int64_t r = 0;
        const bool handled = vigil_rs_runtime_window_message(msg, static_cast<uint64_t>(wParam), static_cast<int64_t>(lParam), &r) != 0;
        result = static_cast<LRESULT>(r);
        entry.end({tape::Bool(handled), tape::I64(static_cast<int64_t>(result))});
        if (handled) return result;
    }
    const WNDPROC original = originalOf(hwnd);
    return original ? CallWindowProcA(original, hwnd, msg, wParam, lParam) : DefWindowProcA(hwnd, msg, wParam, lParam);
}

// Puts Vigil's procedure in front of the window's own, which is stored first: a message may come at once.
// 0, or the Windows error.
DWORD subclass(HWND hwnd) {
    const LONG_PTR hook = reinterpret_cast<LONG_PTR>(&hookedWndProc);
    SetLastError(0);
    const LONG_PTR current = GetWindowLongPtrA(hwnd, GWLP_WNDPROC);
    if (current == hook) return 0;
    if (!current || !SetPropA(hwnd, kOriginalProp, reinterpret_cast<HANDLE>(current))) {
        const DWORD error = GetLastError();
        return error ? error : ERROR_INVALID_FUNCTION;
    }
    const LONG_PTR previous = SetWindowLongPtrA(hwnd, GWLP_WNDPROC, hook);
    if (!previous) return GetLastError();
    // Another tool was faster than the line above.
    if (previous != current && previous != hook) SetPropA(hwnd, kOriginalProp, reinterpret_cast<HANDLE>(previous));
    return 0;
}

// Modules of other overlays and recorders. Their own SwapBuffers imports are left alone: Vigil
// only needs the game's presenter, and drawing inside another overlay's present call would
// interfere with it.
bool isForeignOverlay(const char* moduleName) {
    std::string n = moduleName;
    std::transform(n.begin(), n.end(), n.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    static const char* kOverlays[] = {"graphics-hook", "obs", "discord", "overlay", "rtss", "nvspcap", "gameoverlay",
                                      "steam", "medal", "fraps", "bdcam", "action_x64", "reshade"};
    for (const char* o : kOverlays) if (n.find(o) != std::string::npos) return true;
    return false;
}

BOOL WINAPI hookedSwapBuffers(HDC hdc) {
    if (!g_inSwap && wglGetCurrentContext()) {
        g_inSwap = true;
        tape::Entry entry(tape::kClient, tape::entry::kSwapBuffers);
        vigil_rs_runtime_swap(reinterpret_cast<uint64_t>(hdc));
        g_inSwap = false;
    }
    return g_origSwap ? g_origSwap(hdc) : FALSE;
}

bool patchModule(HMODULE module) {
    auto* base = reinterpret_cast<BYTE*>(module);
    auto* dos = reinterpret_cast<IMAGE_DOS_HEADER*>(base);
    if (!dos || dos->e_magic != IMAGE_DOS_SIGNATURE) return false;
    auto* nt = reinterpret_cast<IMAGE_NT_HEADERS*>(base + dos->e_lfanew);
    if (nt->Signature != IMAGE_NT_SIGNATURE) return false;
    const IMAGE_DATA_DIRECTORY& dir = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT];
    if (!dir.VirtualAddress || !dir.Size) return false;
    bool patched = false;
    for (auto* imp = reinterpret_cast<IMAGE_IMPORT_DESCRIPTOR*>(base + dir.VirtualAddress); imp->Name; ++imp) {
        const char* dll = reinterpret_cast<const char*>(base + imp->Name);
        if (_stricmp(dll, "GDI32.dll") != 0) continue;
        auto* thunk = reinterpret_cast<IMAGE_THUNK_DATA*>(base + imp->FirstThunk);
        auto* orig = imp->OriginalFirstThunk ? reinterpret_cast<IMAGE_THUNK_DATA*>(base + imp->OriginalFirstThunk) : thunk;
        for (; orig->u1.AddressOfData; ++orig, ++thunk) {
            if (IMAGE_SNAP_BY_ORDINAL(orig->u1.Ordinal)) continue;
            auto* ibn = reinterpret_cast<IMAGE_IMPORT_BY_NAME*>(base + orig->u1.AddressOfData);
            if (std::strcmp(reinterpret_cast<const char*>(ibn->Name), "SwapBuffers") != 0) continue;
            const auto hook = reinterpret_cast<ULONG_PTR>(&hookedSwapBuffers);
            if (thunk->u1.Function == hook) continue;
            DWORD old = 0;
            if (!VirtualProtect(&thunk->u1.Function, sizeof(void*), PAGE_EXECUTE_READWRITE, &old)) continue;
            if (!g_origSwap) g_origSwap = reinterpret_cast<SwapBuffersFn>(thunk->u1.Function);
            thunk->u1.Function = hook;
            DWORD dummy = 0;
            VirtualProtect(&thunk->u1.Function, sizeof(void*), old, &dummy);
            g_swapSlots.push_back(reinterpret_cast<void**>(&thunk->u1.Function));
            patched = true;
        }
    }
    return patched;
}

}  // namespace

HWND findGameWindow() {
    struct Ctx { DWORD pid; HWND best; int score; } ctx{GetCurrentProcessId(), nullptr, -1};
    EnumWindows([](HWND hwnd, LPARAM lp) -> BOOL {
        auto* c = reinterpret_cast<Ctx*>(lp);
        DWORD pid = 0;
        GetWindowThreadProcessId(hwnd, &pid);
        if (pid != c->pid || !IsWindowVisible(hwnd)) return TRUE;
        char cls[64] = {};
        GetClassNameA(hwnd, cls, sizeof(cls));
        if (std::strcmp(cls, "LWJGL") != 0 && std::strncmp(cls, "GLFW", 4) != 0) return TRUE;
        int score = 0;
        score += 100;
        char title[256] = {};
        GetWindowTextA(hwnd, title, sizeof(title));
        std::string lowerTitle = title;
        std::transform(lowerTitle.begin(), lowerTitle.end(), lowerTitle.begin(),
                       [](unsigned char ch) { return static_cast<char>(std::tolower(ch)); });
        if (lowerTitle.find("lunar") != std::string::npos) score += 1000;
        if (lowerTitle.find("minecraft") != std::string::npos) score += 500;
        if (lowerTitle.find("1.8.9") != std::string::npos) score += 200;
        RECT rc{};
        GetClientRect(hwnd, &rc);
        const long long area = static_cast<long long>(rc.right - rc.left) * (rc.bottom - rc.top);
        if (area > 0) score += 10 + static_cast<int>(std::min<long long>(area / 100000, 50));
        if (score > c->score) { c->score = score; c->best = hwnd; }
        return TRUE;
    }, reinterpret_cast<LPARAM>(&ctx));
    return ctx.score >= 100 ? ctx.best : nullptr;
}

bool installWindowHook(HWND hwnd) {
    if (!hwnd) return false;
    g_hwnd = hwnd;
    char cls[64] = {};
    char title[256] = {};
    GetClassNameA(hwnd, cls, sizeof(cls));
    GetWindowTextA(hwnd, title, sizeof(title));
    DWORD pid = 0;
    GetWindowThreadProcessId(hwnd, &pid);
    log::writef("runtime", "window hook target: hwnd=%p pid=%lu class=%s title=%s",
                static_cast<void*>(hwnd), pid, cls, title);
    if (const DWORD error = subclass(hwnd)) {
        log::writef("runtime", "window procedure hook failed: error %lu", error);
        return false;
    }
    return true;
}

void ensureWindowHook() {
    static ULONGLONG lastWindowSearch = 0;
    static ULONGLONG lastProbe = 0;
    const ULONGLONG now = GetTickCount64();
    if (!g_hwnd || now - lastWindowSearch >= 1000) {
        lastWindowSearch = now;
        if (HWND current = findGameWindow(); current && current != g_hwnd) {
            g_hwnd = current;
            lastProbe = 0;
            char cls[64] = {};
            char title[256] = {};
            GetClassNameA(current, cls, sizeof(cls));
            GetWindowTextA(current, title, sizeof(title));
            log::writef("runtime", "game window selected: hwnd=%p class=%s title=%s",
                        static_cast<void*>(current), cls, title);
        }
    }
    if (!g_hwnd || !IsWindow(g_hwnd)) return;   // a closed game, or one between two windows
    auto cur = reinterpret_cast<WNDPROC>(GetWindowLongPtrA(g_hwnd, GWLP_WNDPROC));
    if (cur != &hookedWndProc) {
        if (originalOf(g_hwnd)) {
            // Someone subclassed after us. If our procedure still receives messages we are in the chain
            // (they forward to us) and must leave it alone.
            if (now - lastProbe < 2000) return;
            lastProbe = now;
            if (vigilInChain(g_hwnd) != Chain::Out) return;
            log::write("runtime", "window procedure: Vigil left the chain; re-hooking");
        }
        if (const DWORD error = subclass(g_hwnd)) {
            static ULONGLONG lastFailureLog = 0;
            if (now - lastFailureLog >= 2000) {
                log::writef("runtime", "window procedure re-hook failed: error %lu", error);
                lastFailureLog = now;
            }
            return;
        }
        log::write("runtime", "window procedure hooked");
    }
}

void removeWindowHook() {
    if (const WNDPROC original = g_hwnd ? originalOf(g_hwnd) : nullptr) {
        SetWindowLongPtrA(g_hwnd, GWLP_WNDPROC, reinterpret_cast<LONG_PTR>(original));
        RemovePropA(g_hwnd, kOriginalProp);
    }
    g_hwnd = nullptr;
}

bool installPresentHook() {
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, GetCurrentProcessId());
    if (snap == INVALID_HANDLE_VALUE) return false;
    MODULEENTRY32 me{};
    me.dwSize = sizeof(me);
    for (BOOL ok = Module32First(snap, &me); ok; ok = Module32Next(snap, &me)) {
        if (isForeignOverlay(me.szModule)) continue;
        patchModule(me.hModule);
    }
    CloseHandle(snap);
    if (!g_origSwap) {
        if (HMODULE gdi = GetModuleHandleA("gdi32.dll")) g_origSwap = reinterpret_cast<SwapBuffersFn>(GetProcAddress(gdi, "SwapBuffers"));
    }
    const bool installed = !g_swapSlots.empty();
    static bool reportedUnavailable = false;
    if (installed) {
        log::writef("runtime", "present hook: %d import slots patched", static_cast<int>(g_swapSlots.size()));
        reportedUnavailable = false;
    } else if (!reportedUnavailable) {
        log::write("runtime", "present hook: no SwapBuffers import slots found; will retry");
        reportedUnavailable = true;
    }
    return installed;
}

void ensurePresentHook() {
    static ULONGLONG lastTry = 0;
    if (!g_swapSlots.empty() || GetTickCount64() - lastTry < 2000) return;
    lastTry = GetTickCount64();
    installPresentHook();
}

int presentHookSlots() { return static_cast<int>(g_swapSlots.size()); }

bool windowHookActive() {
    return g_hwnd && reinterpret_cast<WNDPROC>(GetWindowLongPtrA(g_hwnd, GWLP_WNDPROC)) == &hookedWndProc;
}

void removePresentHook() {
    for (void** slot : g_swapSlots) {
        DWORD old = 0;
        if (VirtualProtect(slot, sizeof(void*), PAGE_EXECUTE_READWRITE, &old)) {
            *slot = reinterpret_cast<void*>(g_origSwap);
            DWORD dummy = 0;
            VirtualProtect(slot, sizeof(void*), old, &dummy);
        }
    }
    g_swapSlots.clear();
}

}  // namespace vigil::platform
