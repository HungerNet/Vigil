#pragma once
// The C++ runtime's window and platform calls (RUST_PLAN.md P9, P9_PLAN.md §4.2), each recorded on the
// tape's `win` or `platform` channel while a recording runs: what the runtime passes is compared (BEGIN),
// what it gets back is replayed (END). Otherwise each is the plain call.

#include "../core/key_names.h"
#include "../platform/hooks.h"
#include "../platform/runtime_guard.h"
#include "../shadow/vigil_tape.h"

#include <windows.h>
#include <shellapi.h>

#include <cstring>
#include <string>

namespace vigil::taps {

inline HWND windowFromDC(HDC hdc) {
    tape::Call call(tape::kWin, tape::win::kWindowFromDC);
    HWND w = WindowFromDC(hdc);
    call.end({tape::U64(reinterpret_cast<uintptr_t>(w))});
    return w;
}

inline BOOL clientRect(HWND hwnd, RECT& rc) {
    tape::Call call(tape::kWin, tape::win::kClientRect, {tape::U64(reinterpret_cast<uintptr_t>(hwnd))});
    const BOOL ok = GetClientRect(hwnd, &rc);
    call.end({tape::Bool(ok != FALSE), tape::I32(rc.left), tape::I32(rc.top), tape::I32(rc.right), tape::I32(rc.bottom)});
    return ok;
}

inline UINT mapVirtualKey(UINT code, UINT type) {
    tape::Call call(tape::kWin, tape::win::kMapVirtualKey, {tape::U64(code), tape::U64(type)});
    const UINT v = MapVirtualKeyA(code, type);
    call.end({tape::U64(v)});
    return v;
}

inline SHORT keyState(int vk) {
    tape::Call call(tape::kWin, tape::win::kKeyState, {tape::I32(vk)});
    const SHORT v = GetKeyState(vk);
    call.end({tape::I32(v)});
    return v;
}

// core/key_names.h keyName (it reads the keyboard layout).
inline std::string keyName(int vk) {
    tape::Call call(tape::kWin, tape::win::kKeyName, {tape::I32(vk)});
    std::string v = vigil::keyName(vk);
    call.end({tape::Bytes(v.data(), v.size())});
    return v;
}

// SetCursor(LoadCursorA(nullptr, id)); `id` is one of the system cursor ids.
inline void setSystemCursor(LPCSTR id) {
    tape::Call call(tape::kWin, tape::win::kSetCursor, {tape::U64(reinterpret_cast<uintptr_t>(id))});
    SetCursor(LoadCursorA(nullptr, id));
}

inline void shellOpen(const std::string& path) {
    tape::Call call(tape::kWin, tape::win::kShellOpen, {tape::Bytes(path.data(), path.size())});
    const HINSTANCE r = ShellExecuteA(nullptr, "open", path.c_str(), nullptr, nullptr, SW_SHOWNORMAL);
    call.end({tape::U64(reinterpret_cast<uintptr_t>(r))});
}

inline bool signalLauncher(const wchar_t* kind) {
    tape::Call call(tape::kPlatform, tape::platform::kSignalLauncher,
                    {tape::Bytes(kind, std::wcslen(kind) * sizeof(wchar_t))});
    const bool ok = platform::signalLauncher(kind);
    call.end({tape::Bool(ok)});
    return ok;
}

inline int presentHookSlots() {
    tape::Call call(tape::kPlatform, tape::platform::kPresentHookSlots);
    const int v = platform::presentHookSlots();
    call.end({tape::I32(v)});
    return v;
}

inline bool windowHookActive() {
    tape::Call call(tape::kPlatform, tape::platform::kWindowHookActive);
    const bool v = platform::windowHookActive();
    call.end({tape::Bool(v)});
    return v;
}

}  // namespace vigil::taps
