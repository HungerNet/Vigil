// The input hook of src/platform/hooks.cpp on real windows (P10_PLAN.md §4, I1): what happens to a message when
// other tools subclass the game's window, when the window is destroyed or replaced, and when its thread is busy.
//
//   hook_scenarios            runs every scenario and prints what each message did; exit code 1 when one differs
//                             from what it must do
//
// hooks.cpp is compiled into this file with a clock the scenarios set. The runtime behind it is a stand-in that
// counts. "Vigil saw 1, the game saw 1" is what every message must do while Vigil is hooked, whoever else is.

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <tlhelp32.h>

#include <atomic>
#include <cstdio>
#include <functional>
#include <iterator>
#include <string>
#include <thread>
#include <vector>

static std::atomic<ULONGLONG> g_now{100000};
static ULONGLONG testClock() { return g_now.load(); }
#define GetTickCount64 testClock
#include "../../src/platform/hooks.cpp"
#undef GetTickCount64

// ── The runtime's stand-in ───────────────────────────────────────────────────────────────────

constexpr UINT kMessage = WM_APP + 7;
// A stack this deep is no chain: the message goes round in circles. In the game the stack would overflow.
constexpr ULONG_PTR kEndless = 200 * 1024;

static std::atomic<int> g_vigil{0}, g_game{0};
static std::atomic<bool> g_endless{false};
static std::vector<std::string> g_log;

extern "C" {
int32_t vigil_rs_runtime_window_message(uint32_t msg, uint64_t, int64_t, int64_t* result) {
    ULONG_PTR low = 0, high = 0;
    GetCurrentThreadStackLimits(&low, &high);
    *result = 0;
    if (msg == kMessage) ++g_vigil;
    if (high - reinterpret_cast<ULONG_PTR>(&low) < kEndless) return 0;
    g_endless = true;
    return 1;   // breaks the circle
}
void vigil_rs_runtime_swap(uint64_t) {}
void vigil_rs_log_write(const uint8_t*, size_t, const uint8_t* m, size_t n) {
    std::string s(reinterpret_cast<const char*>(m), n);
    if (const auto at = s.find(": hwnd="); at != std::string::npos) s.resize(at);   // handles differ per run
    g_log.push_back(std::move(s));
}
int32_t vigil_rs_tape_active(void) { return 0; }
void vigil_rs_tape_set_thread(uint8_t) {}
void vigil_rs_tape_begin(uint8_t, uint16_t, const VigilRsTapeValue*, size_t) {}
void vigil_rs_tape_end(uint8_t, const VigilRsTapeValue*, size_t) {}
}

// ── The game: a thread that owns the windows ─────────────────────────────────────────────────

static LRESULT CALLBACK gameProc(HWND w, UINT m, WPARAM a, LPARAM b) {
    if (m == kMessage) { ++g_game; return 0; }
    return DefWindowProcW(w, m, a, b);
}

class Game {
public:
    Game() : thread_([this] { run(); }) { while (!ready_) Sleep(1); }
    ~Game() { on([] { PostQuitMessage(0); }); thread_.join(); }
    // Runs `f` on the window thread and returns when it is done.
    void on(const std::function<void()>& f) { SendMessageW(control_, WM_APP, 0, reinterpret_cast<LPARAM>(&f)); }
    // The window thread takes no posted message during `meanwhile`; then it does `first`, before it takes any.
    // With `answersSent` it still handles what other threads send it, as a busy game does inside a system call.
    void busy(const std::function<void()>& meanwhile, bool answersSent, const std::function<void()>& first = [] {}) {
        HANDLE in = CreateEventW(nullptr, TRUE, FALSE, nullptr), out = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        post([in, out, answersSent, first] {
            SetEvent(in);
            MSG m;
            while (answersSent && MsgWaitForMultipleObjects(1, &out, FALSE, INFINITE, QS_SENDMESSAGE) != WAIT_OBJECT_0) {
                PeekMessageW(&m, nullptr, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
            }
            WaitForSingleObject(out, INFINITE);
            first();
        });
        WaitForSingleObject(in, INFINITE);
        meanwhile();
        SetEvent(out);
        settle();
        CloseHandle(in);
        CloseHandle(out);
    }
    // Every message posted so far has been handled.
    void settle() {
        for (int i = 0; i < 3; ++i) {
            HANDLE done = CreateEventW(nullptr, TRUE, FALSE, nullptr);
            post([done] { SetEvent(done); });
            WaitForSingleObject(done, INFINITE);
            CloseHandle(done);
        }
    }
    HWND create(const wchar_t* title = L"Minecraft 1.8.9") {
        HWND w = nullptr;
        on([&] {
            w = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, L"LWJGL", title, WS_POPUP, -4000, -4000, 320, 200, nullptr,
                                nullptr, GetModuleHandleW(nullptr), nullptr);
            ShowWindow(w, SW_SHOWNOACTIVATE);
        });
        return w;
    }
    void destroy(HWND w) { on([w] { DestroyWindow(w); }); }

private:
    void post(std::function<void()> f) {
        PostMessageW(control_, WM_APP + 1, 0, reinterpret_cast<LPARAM>(new std::function<void()>(std::move(f))));
    }
    static LRESULT CALLBACK controlProc(HWND w, UINT m, WPARAM a, LPARAM b) {
        if (m == WM_APP) { (*reinterpret_cast<const std::function<void()>*>(b))(); return 0; }
        if (m == WM_APP + 1) { auto* f = reinterpret_cast<std::function<void()>*>(b); (*f)(); delete f; return 0; }
        return DefWindowProcW(w, m, a, b);
    }
    void run() {
        WNDCLASSW c{};
        c.hInstance = GetModuleHandleW(nullptr);
        c.lpszClassName = L"LWJGL";
        c.lpfnWndProc = gameProc;
        RegisterClassW(&c);
        c.lpszClassName = L"VigilTestControl";
        c.lpfnWndProc = controlProc;
        RegisterClassW(&c);
        control_ = CreateWindowExW(0, L"VigilTestControl", L"", 0, 0, 0, 0, 0, HWND_MESSAGE, nullptr, c.hInstance, nullptr);
        ready_ = true;
        MSG m;
        while (GetMessageW(&m, nullptr, 0, 0) > 0) DispatchMessageW(&m);
        DestroyWindow(control_);
    }
    HWND control_ = nullptr;
    std::atomic<bool> ready_{false};
    std::thread thread_;
};

// ── Another tool that subclasses the window ──────────────────────────────────────────────────

struct Tool {
    HWND window = nullptr;
    WNDPROC original = nullptr;
    bool forwards = true;
};
static Tool g_tool;

static LRESULT CALLBACK toolProc(HWND w, UINT m, WPARAM a, LPARAM b) {
    return g_tool.forwards ? CallWindowProcW(g_tool.original, w, m, a, b) : gameProc(w, m, a, b);
}
static void toolHooks(HWND w, bool forwards = true) {
    g_tool = {w, reinterpret_cast<WNDPROC>(GetWindowLongPtrW(w, GWLP_WNDPROC)), forwards};
    SetWindowLongPtrW(w, GWLP_WNDPROC, reinterpret_cast<LONG_PTR>(&toolProc));
}

// ── The scenarios ────────────────────────────────────────────────────────────────────────────

// The bootstrap loop for `ms`: every 50 ms, the window thread running in between.
static void loop(Game* game, int ms) {
    for (int t = 0; t < ms; t += 50) {
        g_now += 50;
        vigil::platform::ensureWindowHook();
        if (game) game->settle();
    }
}

static bool g_ok = true;

static void message(const char* when, HWND w, int vigil = 1, int gameSees = 1) {
    g_vigil = g_game = 0;
    SendMessageW(w, kMessage, 0, 0);
    const bool endless = g_endless.exchange(false);
    const bool ok = !endless && g_vigil == vigil && g_game == gameSees;
    g_ok = g_ok && ok;
    if (endless) std::printf("  %-44s ENDLESS: Vigil and the tool call each other   WRONG\n", when);
    else std::printf("  %-44s Vigil saw %d, the game saw %d%s\n", when, g_vigil.load(), g_game.load(), ok ? "" : "   WRONG");
}

static void lines() {
    for (const auto& l : g_log) std::printf("    log: %s\n", l.c_str());
    g_log.clear();
}

// This program again, with one argument: what it printed, and its exit code.
struct Run { std::string out; DWORD code = ~0u; };
static Run runSelf(const char* argument) {
    Run r;
    char self[MAX_PATH];
    GetModuleFileNameA(nullptr, self, MAX_PATH);
    std::string line = "\"" + std::string(self) + "\" " + argument;
    SECURITY_ATTRIBUTES inherit{sizeof(inherit), nullptr, TRUE};
    HANDLE in = nullptr, out = nullptr;
    if (!CreatePipe(&in, &out, &inherit, 0)) return r;
    SetHandleInformation(in, HANDLE_FLAG_INHERIT, 0);
    STARTUPINFOA start{};
    start.cb = sizeof(start);
    start.dwFlags = STARTF_USESTDHANDLES;
    start.hStdOutput = start.hStdError = out;
    PROCESS_INFORMATION p{};
    const BOOL ok = CreateProcessA(nullptr, line.data(), nullptr, nullptr, TRUE, 0, nullptr, nullptr, &start, &p);
    CloseHandle(out);
    if (ok) {
        char buf[512];
        for (DWORD n = 0; ReadFile(in, buf, sizeof(buf), &n, nullptr) && n; ) r.out.append(buf, n);
        WaitForSingleObject(p.hProcess, INFINITE);
        GetExitCodeProcess(p.hProcess, &r.code);
        CloseHandle(p.hThread);
        CloseHandle(p.hProcess);
    }
    CloseHandle(in);
    return r;
}

int main(int argc, char** argv) {
    using namespace vigil::platform;
    const std::string only = argc > 1 ? argv[1] : "";
    struct Scenario { const char* name; std::function<void(Game&)> run; };
    const Scenario all[] = {
        {"alone", [](Game& g) {
            HWND a = g.create();
            installWindowHook(a);
            message("hooked", a);
            loop(&g, 6000);
            message("6 s later", a);
        }},
        {"tool-on-top", [](Game& g) {
            HWND a = g.create();
            installWindowHook(a);
            toolHooks(a);
            loop(&g, 6000);
            message("a tool on top that forwards", a);
        }},
        {"tool-replaces", [](Game& g) {
            HWND a = g.create();
            installWindowHook(a);
            toolHooks(a, false);
            loop(&g, 6000);
            message("a tool that does not forward, 6 s later", a);
        }},
        {"new-window", [](Game& g) {
            HWND a = g.create();
            installWindowHook(a);
            g.destroy(a);
            HWND b = g.create();
            loop(&g, 3000);
            message("a new window", b);
            toolHooks(b);
            loop(&g, 6000);
            message("a tool on top of it", b);
        }},
        // P10_PLAN.md F16: the old window ends before it reads the probe, and its silence is taken for the new one's.
        {"new-window-open-probe", [](Game& g) {
            HWND a = g.create();
            installWindowHook(a);
            loop(&g, 50);   // the search for a window, once a second, asks every window for its title
            toolHooks(a);
            g.busy([&] { loop(nullptr, 50); }, false, [a] { DestroyWindow(a); });
            HWND b = g.create();
            loop(&g, 1100);
            toolHooks(b);
            loop(&g, 3000);
            message("a tool on top of the new window", b);
        }},
        {"frozen-game", [](Game& g) {
            HWND a = g.create();
            installWindowHook(a);
            loop(&g, 50);
            toolHooks(a);
            std::thread bootstrap;   // waits in the search until the game answers
            g.busy([&] {
                bootstrap = std::thread([] { loop(nullptr, 1100); });
                Sleep(300);
                g_now += 3000;
            }, false);
            bootstrap.join();
            loop(&g, 3000);
            message("the game stood still for 3 s", a);
        }},
        {"busy-game", [](Game& g) {
            HWND a = g.create();
            installWindowHook(a);
            loop(&g, 50);
            toolHooks(a);
            g.busy([&] { loop(nullptr, 3000); }, true);
            loop(&g, 3000);
            message("the game took no posted message for 3 s", a);
        }},
        {"window-gone", [](Game& g) {
            HWND a = g.create();
            installWindowHook(a);
            toolHooks(a);
            g.destroy(a);
            loop(&g, 10000);
            const bool quiet = g_log.size() == 1;   // the first hook's line
            std::printf("  nothing to hook, and nothing said about it: %s\n", quiet ? "yes" : "no   WRONG");
            g_ok = g_ok && quiet;
        }},
        {"back-to-the-first", [](Game& g) {
            HWND a = g.create(L"Minecraft 1.8.9 Lunar");
            installWindowHook(a);
            toolHooks(a);
            g.on([&] { ShowWindow(a, SW_HIDE); });
            HWND b = g.create();
            loop(&g, 1100);
            message("the second window", b);
            g.on([&] { ShowWindow(a, SW_SHOWNOACTIVATE); });
            loop(&g, 1100);
            message("the first window again", a);
            message("the second window, still open", b);
        }},
    };
    if (only.empty()) {   // each in a process of its own (hooks.cpp keeps its state in globals), at the same time
        std::vector<Run> runs(std::size(all));
        std::vector<std::thread> threads;
        for (size_t i = 0; i < runs.size(); ++i) threads.emplace_back([&runs, &all, i] { runs[i] = runSelf(all[i].name); });
        bool ok = true;
        for (size_t i = 0; i < runs.size(); ++i) {
            threads[i].join();
            for (char c : runs[i].out) if (c != '\r') std::putchar(c);
            if (runs[i].code > 1) std::printf("  %s: did not end (%lu)   WRONG\n", all[i].name, runs[i].code);
            ok = ok && runs[i].code == 0;
        }
        std::printf(ok ? "every message did what it must\n" : "FAIL: see WRONG\n");
        return ok ? 0 : 1;
    }
    std::thread([] { Sleep(30000); std::fflush(stdout); ExitProcess(2); }).detach();
    for (const auto& s : all) {
        if (only != s.name) continue;
        std::printf("%s\n", s.name);
        { Game g; s.run(g); }
        lines();
        return g_ok ? 0 : 1;
    }
    std::printf("no scenario of that name\n");
    return 1;
}
