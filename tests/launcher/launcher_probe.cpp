// VigilLauncherProbe — the game, as the launcher instruments see it (RUST_PLAN P8, P8_PLAN.md §1.4 A3).
//
// A process with a visible game window (class LWJGL unless told otherwise) that plays Vigil.dll's part
// of the handshake with **Vigil.dll's own code** (src/platform/runtime_guard.cpp: claimRuntime,
// publishFailureReason, signalLauncher — exactly what dllmain.cpp and the runtime call). It waits until
// the launcher has loaded the runtime it watches for, then acts:
//
//   ready              claims the runtime (this build's version and build) and signals Ready
//   fail               signals Failed without a reason (the JVM was not found, …)
//   fail-reason:<text> publishes <text> in the launcher's failure channel, then signals Failed
//   exit               the game closes (half a second later, once the load has returned)
//   none               nothing (the launcher's online timeout)
//
//   VigilLauncherProbe --signal <file> [--title T] [--class C] [--hidden] [--claim <version>|<build>]
//                      [--preload <dll>]... [--env NAME=VALUE]... [--watch <module>] [--on-load <action>]
//                      [--lifetime <ms>]
//
// --claim plays a runtime that is already running in the game (another launch, another version);
// --preload loads DLLs before the window exists (a runtime from before 1.0-dev.9, a runtime file in use);
// --env sets this process's environment before anything (the test runtime reads it in DllMain). Once the
// window is up and the preloads are done, the probe writes its process id to the --signal file.

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include "../../src/platform/runtime_guard.h"
#include "core/version.h"

#include <cstdio>
#include <cwchar>
#include <string>
#include <vector>

namespace {

std::string narrow(const std::wstring& w) {
    if (w.empty()) return {};
    const int n = WideCharToMultiByte(CP_UTF8, 0, w.c_str(), -1, nullptr, 0, nullptr, nullptr);
    std::string s(static_cast<std::size_t>(n > 0 ? n - 1 : 0), '\0');
    if (n > 1) WideCharToMultiByte(CP_UTF8, 0, w.c_str(), -1, s.data(), n, nullptr, nullptr);
    return s;
}

LRESULT CALLBACK wndProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) { return DefWindowProcW(hwnd, msg, wp, lp); }

}  // namespace

int wmain(int argc, wchar_t** argv) {
    std::wstring signal, title = L"Lunar Client 1.8.9", cls = L"LWJGL", claim, watch, onLoad = L"none";
    std::vector<std::wstring> preload;
    bool hidden = false;
    DWORD lifetime = 120000;
    for (int i = 1; i < argc; ++i) {
        const std::wstring a = argv[i];
        auto next = [&]() -> std::wstring { return i + 1 < argc ? argv[++i] : L""; };
        if (a == L"--signal") signal = next();
        else if (a == L"--title") title = next();
        else if (a == L"--class") cls = next();
        else if (a == L"--hidden") hidden = true;
        else if (a == L"--claim") claim = next();
        else if (a == L"--preload") preload.push_back(next());
        else if (a == L"--watch") watch = next();
        else if (a == L"--on-load") onLoad = next();
        else if (a == L"--lifetime") lifetime = static_cast<DWORD>(_wtoi(next().c_str()));
        else if (a == L"--env") {
            const std::wstring kv = next();
            const auto eq = kv.find(L'=');
            if (eq != std::wstring::npos) SetEnvironmentVariableW(kv.substr(0, eq).c_str(), kv.substr(eq + 1).c_str());
        } else {
            std::fwprintf(stderr, L"unknown argument %ls\n", a.c_str());
            return 2;
        }
    }
    if (signal.empty()) {
        std::fwprintf(stderr, L"usage: VigilLauncherProbe --signal <file> ...\n");
        return 2;
    }

    // A runtime already running in this game: what its claim published.
    if (!claim.empty()) {
        const auto bar = claim.find(L'|');
        const std::string version = narrow(claim.substr(0, bar));
        const std::string build = bar == std::wstring::npos ? std::string() : narrow(claim.substr(bar + 1));
        vigil::platform::RuntimeInfo holder;
        if (!vigil::platform::claimRuntime(version.c_str(), build.c_str(), holder)) {
            std::fwprintf(stderr, L"the claim was refused\n");
            return 1;
        }
    }
    for (const auto& p : preload) {
        if (!LoadLibraryW(p.c_str())) {
            std::fwprintf(stderr, L"could not preload %ls (error %lu)\n", p.c_str(), GetLastError());
            return 1;
        }
    }

    WNDCLASSW wc{};
    wc.lpfnWndProc = wndProc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = cls.c_str();
    RegisterClassW(&wc);
    // Far off screen, never activated, not on the taskbar: a game window only to EnumWindows.
    HWND hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, cls.c_str(), title.c_str(), WS_POPUP, -32000, -32000, 64, 64,
                                nullptr, nullptr, wc.hInstance, nullptr);
    if (!hwnd) {
        std::fwprintf(stderr, L"no window (error %lu)\n", GetLastError());
        return 1;
    }
    if (!hidden) ShowWindow(hwnd, SW_SHOWNOACTIVATE);

    {
        FILE* f = _wfopen(signal.c_str(), L"wb");
        if (!f) return 1;
        std::fprintf(f, "%lu\n", GetCurrentProcessId());
        std::fclose(f);
    }

    const ULONGLONG start = GetTickCount64();
    bool acted = watch.empty();
    while (GetTickCount64() - start < lifetime) {
        MSG msg;
        while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if (!acted && GetModuleHandleW(watch.c_str())) {
            acted = true;
            if (onLoad == L"ready") {
                vigil::platform::RuntimeInfo holder;
                vigil::platform::claimRuntime(VIGIL_VERSION_STRING, VIGIL_BUILD_ID, holder);
                vigil::platform::signalLauncher(L"Ready");
            } else if (onLoad == L"fail") {
                vigil::platform::signalLauncher(L"Failed");
            } else if (onLoad.rfind(L"fail-reason:", 0) == 0) {
                vigil::platform::publishFailureReason(GetCurrentProcessId(), narrow(onLoad.substr(12)));
                vigil::platform::signalLauncher(L"Failed");
            } else if (onLoad == L"exit") {
                // After the launcher's LoadLibraryW thread has returned: exiting while it runs would end
                // that thread too, and the launcher would see a failed load instead of a closed game.
                Sleep(500);
                ExitProcess(0);
            }
        }
        MsgWaitForMultipleObjects(0, nullptr, FALSE, 5, QS_ALLINPUT);
    }
    DestroyWindow(hwnd);
    return 0;
}
