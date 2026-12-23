// VigilTestOverlay.dll: another overlay in the probe game (P10_PLAN.md §4, I4), test code only. It hooks as real ones
// do, before or after Vigil:
//
//   inline  the first bytes of gdi32!SwapBuffers become a jump; the function is called by putting them back for the call
//   import  the game's import slot of SwapBuffers
//   window  the game's window procedure
//
// and counts what each hook sees and how deep it is nested in itself. Its name contains "overlay": Vigil leaves this
// module's own imports alone.
#include <windows.h>

#include <cstdint>
#include <cstring>

namespace {

using Swap = BOOL(WINAPI*)(HDC);

struct Seen {
    volatile LONG calls = 0, depth = 0, deepest = 0;
    volatile LONG active = 0;
};
Seen g_inline, g_import, g_window;

struct Inside {
    Seen& s;
    explicit Inside(Seen& seen, bool counts = true) : s(seen) {
        const LONG d = InterlockedIncrement(&s.depth);
        if (d > s.deepest) s.deepest = d;
        if (counts && s.active) InterlockedIncrement(&s.calls);
    }
    ~Inside() { InterlockedDecrement(&s.depth); }
};

void write(void* at, const void* bytes, std::size_t n) {
    DWORD old = 0;
    VirtualProtect(at, n, PAGE_EXECUTE_READWRITE, &old);
    std::memcpy(at, bytes, n);
    VirtualProtect(at, n, old, &old);
    FlushInstructionCache(GetCurrentProcess(), at, n);
}

// ── inline ───────────────────────────────────────────────────────────────────────────────────

unsigned char* g_function = nullptr;
unsigned char g_bytes[5], g_jump[5];

BOOL WINAPI inlineSwap(HDC dc) {
    Inside in(g_inline);
    write(g_function, g_bytes, sizeof(g_bytes));
    const BOOL r = reinterpret_cast<Swap>(g_function)(dc);
    if (g_inline.active) write(g_function, g_jump, sizeof(g_jump));
    return r;
}

// A page a 32-bit jump reaches from `near_`: it jumps on to `to`.
unsigned char* relay(unsigned char* near_, const void* to) {
    const auto from = reinterpret_cast<std::uintptr_t>(near_) & ~std::uintptr_t{0xFFFF};
    for (std::uintptr_t d = 0x10000; d < 0x70000000; d += 0x10000) {
        void* p = VirtualAlloc(reinterpret_cast<void*>(from - d), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
        if (!p) continue;
        unsigned char code[14] = {0xFF, 0x25, 0, 0, 0, 0};  // jmp [rip+0]
        std::memcpy(code + 6, &to, 8);
        std::memcpy(p, code, sizeof(code));
        return static_cast<unsigned char*>(p);
    }
    return nullptr;
}

bool enterInline() {
    g_function = reinterpret_cast<unsigned char*>(GetProcAddress(GetModuleHandleW(L"gdi32.dll"), "SwapBuffers"));
    unsigned char* page = g_function ? relay(g_function, reinterpret_cast<const void*>(&inlineSwap)) : nullptr;
    if (!page) return false;
    std::memcpy(g_bytes, g_function, sizeof(g_bytes));
    const auto distance = static_cast<std::int32_t>(page - (g_function + 5));
    g_jump[0] = 0xE9;
    std::memcpy(g_jump + 1, &distance, 4);
    g_inline.active = 1;
    write(g_function, g_jump, sizeof(g_jump));
    return true;
}

// ── import ───────────────────────────────────────────────────────────────────────────────────

void** g_slot = nullptr;
Swap g_behind = nullptr;

BOOL WINAPI importSwap(HDC dc) {
    Inside in(g_import);
    return g_behind(dc);
}

bool enterImport(HMODULE game) {
    auto* base = reinterpret_cast<unsigned char*>(game);
    auto* nt = reinterpret_cast<IMAGE_NT_HEADERS*>(base + reinterpret_cast<IMAGE_DOS_HEADER*>(base)->e_lfanew);
    auto* d = reinterpret_cast<IMAGE_IMPORT_DESCRIPTOR*>(
        base + nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT].VirtualAddress);
    for (; d->Name; ++d) {
        if (_stricmp(reinterpret_cast<char*>(base + d->Name), "gdi32.dll") != 0) continue;
        auto* names = reinterpret_cast<IMAGE_THUNK_DATA*>(base + d->OriginalFirstThunk);
        auto* slots = reinterpret_cast<IMAGE_THUNK_DATA*>(base + d->FirstThunk);
        for (int i = 0; names[i].u1.AddressOfData; ++i) {
            if (IMAGE_SNAP_BY_ORDINAL(names[i].u1.Ordinal)) continue;
            auto* name = reinterpret_cast<IMAGE_IMPORT_BY_NAME*>(base + names[i].u1.AddressOfData);
            if (std::strcmp(reinterpret_cast<char*>(name->Name), "SwapBuffers") != 0) continue;
            g_slot = reinterpret_cast<void**>(&slots[i].u1.Function);
            g_behind = reinterpret_cast<Swap>(*g_slot);
            void* own = reinterpret_cast<void*>(&importSwap);
            g_import.active = 1;
            write(g_slot, &own, sizeof(own));
            return true;
        }
    }
    return false;
}

// ── window ───────────────────────────────────────────────────────────────────────────────────

HWND g_hwnd = nullptr;
WNDPROC g_procedure = nullptr;

LRESULT CALLBACK overlayProcedure(HWND hwnd, UINT msg, WPARAM wParam, LPARAM lParam) {
    const bool input = (msg >= WM_KEYFIRST && msg <= WM_KEYLAST) || (msg >= WM_MOUSEFIRST && msg <= WM_MOUSELAST);
    Inside in(g_window, input);
    return CallWindowProcW(g_procedure, hwnd, msg, wParam, lParam);
}

bool enterWindow(HWND hwnd) {
    g_hwnd = hwnd;
    g_procedure = reinterpret_cast<WNDPROC>(GetWindowLongPtrW(hwnd, GWLP_WNDPROC));
    g_window.active = 1;
    return SetWindowLongPtrW(hwnd, GWLP_WNDPROC, reinterpret_cast<LONG_PTR>(&overlayProcedure)) != 0;
}

}  // namespace

extern "C" {

// `how`: "inline", "import", "window" or "all". `game` is the module that shows the frames.
__declspec(dllexport) BOOL overlayEnter(const char* how, HMODULE game, HWND window) {
    const bool all = std::strcmp(how, "all") == 0;
    if ((all || std::strcmp(how, "inline") == 0) && !enterInline()) return FALSE;
    if ((all || std::strcmp(how, "import") == 0) && !enterImport(game)) return FALSE;
    if ((all || std::strcmp(how, "window") == 0) && !enterWindow(window)) return FALSE;
    return TRUE;
}

// Takes the hooks out as a careful overlay does: a place that somebody else has taken since then is left as it is, and
// this DLL, which stays loaded, only passes on.
__declspec(dllexport) void overlayLeave() {
    if (InterlockedExchange(&g_inline.active, 0)) write(g_function, g_bytes, sizeof(g_bytes));
    if (InterlockedExchange(&g_import.active, 0) && *g_slot == reinterpret_cast<void*>(&importSwap)) {
        write(g_slot, &g_behind, sizeof(g_behind));
    }
    if (InterlockedExchange(&g_window.active, 0) &&
        GetWindowLongPtrW(g_hwnd, GWLP_WNDPROC) == reinterpret_cast<LONG_PTR>(&overlayProcedure)) {
        SetWindowLongPtrW(g_hwnd, GWLP_WNDPROC, reinterpret_cast<LONG_PTR>(g_procedure));
    }
}

// {frames inline, frames by import, input messages, the deepest nesting of any hook in itself}
__declspec(dllexport) void overlayCounts(long long out[4]) {
    out[0] = g_inline.calls;
    out[1] = g_import.calls;
    out[2] = g_window.calls;
    LONG deepest = g_inline.deepest;
    if (g_import.deepest > deepest) deepest = g_import.deepest;
    if (g_window.deepest > deepest) deepest = g_window.deepest;
    out[3] = deepest;
}

}  // extern "C"
