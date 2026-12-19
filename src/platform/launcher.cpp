// VigilLauncherCpp.exe — the C++ launcher, kept for the P8 switch release as the reference and the
// fallback of the Rust launcher (rust/crates/vigil-launcher, which is Vigil.exe since P8). Removed at the
// P8 completion (P8_PLAN.md §2.3).
//
// Its work (launcher_core.*) and its frame (launcher_view.*) were split out of this file unchanged so
// they could be recorded as the frozen references (tests/fixtures/launcher-reference). This file keeps
// the window: the frame loop, input, the self-check and version flags.
//
// The window uses the same renderer, typography and theme as the in-game interface.

#include "../ui/font.h"
#include "../ui/gfx.h"
#include "../ui/theme.h"
#include "core/version.h"
#include "launcher_core.h"
#include "launcher_view.h"
#include "resources.h"

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <dwmapi.h>
#include <shellapi.h>

#include <atomic>
#include <filesystem>
#include <fstream>
#include <string>
#include <thread>
#include <vector>

namespace fs = std::filesystem;
using namespace vigil;
using namespace vigil::ui;
using namespace vigil::launcher;

namespace {

Shared g;
std::atomic<bool> g_quit{false};
float g_scale = 1.f;
float g_mx = -1, g_my = -1;
bool g_down = false, g_clicked = false;
std::vector<ButtonHit> g_buttons;

bool buttonAt(float x, float y, int& id) {
    for (const auto& b : g_buttons) if (b.rc.contains(x, y)) { id = b.id; return true; }
    return false;
}

LRESULT CALLBACK wndProc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
        case WM_NCHITTEST: {
            POINT p{static_cast<short>(LOWORD(lp)), static_cast<short>(HIWORD(lp))};
            ScreenToClient(hwnd, &p);
            int id = 0;
            if (buttonAt(p.x / g_scale, p.y / g_scale, id)) return HTCLIENT;
            return HTCAPTION;   // drag anywhere else
        }
        case WM_MOUSEMOVE: g_mx = static_cast<short>(LOWORD(lp)) / g_scale; g_my = static_cast<short>(HIWORD(lp)) / g_scale; return 0;
        case WM_LBUTTONDOWN: g_down = true; return 0;
        case WM_LBUTTONUP: if (g_down) g_clicked = true; g_down = false; return 0;
        case WM_SETCURSOR: {
            int id = 0;
            SetCursor(LoadCursorA(nullptr, buttonAt(g_mx, g_my, id) ? IDC_HAND : IDC_ARROW));
            return TRUE;
        }
        case WM_KEYDOWN: if (wp == VK_ESCAPE) PostQuitMessage(0); return 0;
        case WM_CLOSE: PostQuitMessage(0); return 0;
        default: break;
    }
    return DefWindowProcW(hwnd, msg, wp, lp);
}

}  // namespace

int WINAPI wWinMain(HINSTANCE inst, HINSTANCE, PWSTR, int) {
    {
        int argc = 0;
        LPWSTR* argv = CommandLineToArgvW(GetCommandLineW(), &argc);
        if (argv && argc >= 3 && std::wcscmp(argv[1], L"--self-check") == 0) {
            const int code = selfCheck(argv[2]);
            LocalFree(argv);
            return code;
        }
        if (argv && argc >= 3 && std::wcscmp(argv[1], L"--version") == 0) {
            std::ofstream out(fs::path(argv[2]), std::ios::binary | std::ios::trunc);
            out << VIGIL_VERSION_STRING << " " << VIGIL_BUILD_ID << "\n";
            LocalFree(argv);
            return 0;
        }
        if (argv) LocalFree(argv);
    }
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    startClock();

    WNDCLASSW wc{};
    wc.style = CS_OWNDC;
    wc.lpfnWndProc = wndProc;
    wc.hInstance = inst;
    wc.hIcon = LoadIconW(inst, MAKEINTRESOURCEW(VIGIL_RES_APP_ICON));
    wc.hCursor = LoadCursorA(nullptr, IDC_ARROW);
    wc.lpszClassName = L"VigilLauncher";
    RegisterClassW(&wc);
    const UINT dpi = GetDpiForSystem();
    g_scale = dpi / 96.f;
    const int pw = static_cast<int>(kW * g_scale), ph = static_cast<int>(kH * g_scale);
    RECT area{};
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &area, 0);
    std::wstring title = L"Vigil ";
    for (const char* p = VIGIL_VERSION_STRING; *p; ++p)
        title.push_back(static_cast<wchar_t>(*p));
    HWND hwnd = CreateWindowExW(WS_EX_APPWINDOW, L"VigilLauncher", title.c_str(), WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
                                area.left + (area.right - area.left - pw) / 2, area.top + (area.bottom - area.top - ph) / 2, pw, ph,
                                nullptr, nullptr, inst, nullptr);
    const DWORD round = 2;  // DWMWCP_ROUND
    DwmSetWindowAttribute(hwnd, 33 /*DWMWA_WINDOW_CORNER_PREFERENCE*/, &round, sizeof(round));
    const BOOL dark = TRUE;
    DwmSetWindowAttribute(hwnd, 20 /*DWMWA_USE_IMMERSIVE_DARK_MODE*/, &dark, sizeof(dark));

    HDC dc = GetDC(hwnd);
    PIXELFORMATDESCRIPTOR pfd{};
    pfd.nSize = sizeof(pfd);
    pfd.nVersion = 1;
    pfd.dwFlags = PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER;
    pfd.iPixelType = PFD_TYPE_RGBA;
    pfd.cColorBits = 32;
    SetPixelFormat(dc, ChoosePixelFormat(dc, &pfd), &pfd);
    HGLRC rc = wglCreateContext(dc);
    wglMakeCurrent(dc, rc);
    glx::load();
    setTheme(0, 0, CustomTheme{});
    Renderer renderer;
    Fonts fonts;

    const Env env = productEnv();
    std::thread worker([&env] { work(env, g, g_quit); });
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);

    const double openedAt = nowSec();
    MSG msg;
    bool running = true;
    while (running) {
        while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) {
            if (msg.message == WM_QUIT) running = false;
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if (!running) break;
        const double now = nowSec();
        const Snapshot snap = snapshotOf(g);
        // Success closes on its own after a short moment.
        if (snap.finished && snap.success && now - snap.finishedAt > 3.2) break;

        renderer.begin(pw, ph, g_scale, true);
        fonts.setScale(g_scale);
        drawFrame(renderer, fonts, snap, now, openedAt, g_mx, g_my, VIGIL_VERSION_STRING, g_buttons);
        renderer.end();
        SwapBuffers(dc);

        if (g_clicked) {
            g_clicked = false;
            int id = 0;
            if (buttonAt(g_mx, g_my, id)) {
                if (id == 1) running = false;
                if (id == 2) ShellExecuteW(nullptr, L"open", (env.dataDir / "logs").wstring().c_str(), nullptr, nullptr, SW_SHOWNORMAL);
            }
        }
        Sleep(snap.finished ? 16 : 12);
    }
    g_quit = true;
    fonts.releaseGraphics();
    renderer.releaseResources();
    wglMakeCurrent(nullptr, nullptr);
    wglDeleteContext(rc);
    ReleaseDC(hwnd, dc);
    DestroyWindow(hwnd);
    bool done = false;
    {
        std::lock_guard<std::mutex> lk(g.mu);
        done = g.finished;
    }
    if (done) {
        worker.join();
        return 0;
    }
    // Closed while the worker is still waiting on the game: nothing left to clean up in this
    // process, so leave without waiting for those (up to two-minute) waits.
    worker.detach();
    ExitProcess(0);
}
