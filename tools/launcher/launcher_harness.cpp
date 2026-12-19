// VigilLauncherHarness — the C++ launcher's harness (RUST_PLAN P8, P8_PLAN.md §2.1). Twin of the Rust
// launcher's `vigil-launcher-harness` (rust/crates/vigil-launcher/src/bin/vigil-launcher-harness.rs): the
// same command line, the same outputs, byte for byte. tools/ci/launcher_parity.py runs both and compares
// them with each other and with the frozen references (tests/fixtures/launcher-reference). Removed with
// the C++ launcher at the P8 completion.
//
//   --about                                  "<version> <build>"
//   --render <scenes.json> --out <dir> [--scales 1,1.5] [--fonts <dir>] [--time N]
//        every scene at every scale, offscreen: <out>/<scene>@<scale>.rgba (glReadPixels, bottom-up),
//        <out>/probes.txt (size, buttons, the message's wrapped lines); --time N draws each frame N more
//        times and writes <out>/timing.txt (microseconds per frame). Exit 77 without framebuffer objects.
//   --flow --work <dir> --embedded <file|none> --pid <n> [--inject-timeout ms] [--online-timeout ms]
//          [--quit-after ms] --out <transcript>
//        the launcher's real worker in <work> (data <work>\data, runtime <work>\data\runtime, the
//        executable <work>\exe\Vigil.exe, pinned shortcuts <work>\pinned), looking only at <pid>'s
//        windows; the transcript: steps, outcome, files, log lines, shortcuts (version, build, <work>
//        and the embedded runtime's hash masked)
//   --score <corpus> --out <file>            each "<class>\t<title>" line scored as the game window
//   --make-link <lnk> <target> <description> a shell shortcut (the pinned-taskbar scenarios)
// --fonts is accepted and ignored here: the C++ toolkit reads the fonts from this executable's resources.

#include "../../src/core/json.h"
#include "../../src/platform/launcher_core.h"
#include "../../src/platform/launcher_view.h"
#include "../../src/platform/runtime_guard.h"
#include "../../src/ui/gfx.h"
#include "../../src/ui/theme.h"
#include "core/version.h"

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <GL/gl.h>
#include <shlobj.h>
#include <shobjidl.h>

#include <algorithm>
#include <atomic>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <string>
#include <thread>
#include <vector>

namespace fs = std::filesystem;
using namespace vigil;
using namespace vigil::launcher;

namespace {

std::string narrow(const std::wstring& w) {
    if (w.empty()) return {};
    const int n = WideCharToMultiByte(CP_UTF8, 0, w.c_str(), -1, nullptr, 0, nullptr, nullptr);
    std::string s(static_cast<std::size_t>(n > 0 ? n - 1 : 0), '\0');
    if (n > 1) WideCharToMultiByte(CP_UTF8, 0, w.c_str(), -1, s.data(), n, nullptr, nullptr);
    return s;
}

std::wstring widen(const std::string& s) {
    if (s.empty()) return {};
    const int n = MultiByteToWideChar(CP_UTF8, 0, s.c_str(), -1, nullptr, 0);
    std::wstring w(static_cast<std::size_t>(n > 0 ? n - 1 : 0), L'\0');
    if (n > 1) MultiByteToWideChar(CP_UTF8, 0, s.c_str(), -1, w.data(), n);
    return w;
}

bool readFile(const fs::path& p, std::string& out) {
    std::ifstream in(p, std::ios::binary);
    if (!in) return false;
    out.assign(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
    return true;
}

// Fixed-point text for probe coordinates: 3 decimals, no locale.
std::string fixed3(float v) {
    char b[48];
    std::snprintf(b, sizeof b, "%.3f", static_cast<double>(v));
    return b;
}

StepState stateOf(const std::string& s) {
    if (s == "active") return StepState::Active;
    if (s == "done") return StepState::Done;
    if (s == "failed") return StepState::Failed;
    return StepState::Pending;
}

const char* nameOf(StepState s) {
    switch (s) {
        case StepState::Active: return "active";
        case StepState::Done: return "done";
        case StepState::Failed: return "failed";
        default: return "pending";
    }
}

// ── --render ──────────────────────────────────────────────────────────────────────────────────

LRESULT CALLBACK hiddenProc(HWND h, UINT m, WPARAM w, LPARAM l) { return DefWindowProcW(h, m, w, l); }

int render(const fs::path& scenesPath, const fs::path& outDir, const std::string& scalesArg, int timeN) {
    std::string text;
    json::Value doc;
    if (!readFile(scenesPath, text) || !json::parse(text, doc) || !doc.get("scenes").isArray()) {
        std::fprintf(stderr, "%s: not a scenes document\n", scenesPath.string().c_str());
        return 1;
    }
    const std::string version = doc.get("version").asString();
    std::vector<std::string> scales;
    {
        std::stringstream ss(scalesArg);
        std::string s;
        while (std::getline(ss, s, ',')) if (!s.empty()) scales.push_back(s);
    }
    WNDCLASSW wc{};
    wc.style = CS_OWNDC;
    wc.lpfnWndProc = hiddenProc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = L"VigilLauncherHarness";
    RegisterClassW(&wc);
    HWND hwnd = CreateWindowExW(0, wc.lpszClassName, L"Vigil launcher harness", WS_POPUP, 0, 0, 16, 16, nullptr, nullptr,
                                wc.hInstance, nullptr);
    HDC dc = GetDC(hwnd);
    PIXELFORMATDESCRIPTOR pfd{};
    pfd.nSize = sizeof(pfd);
    pfd.nVersion = 1;
    pfd.dwFlags = PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER;
    pfd.iPixelType = PFD_TYPE_RGBA;
    pfd.cColorBits = 32;
    SetPixelFormat(dc, ChoosePixelFormat(dc, &pfd), &pfd);
    HGLRC rc = wglCreateContext(dc);
    if (!rc || !wglMakeCurrent(dc, rc)) {
        std::fprintf(stderr, "no OpenGL context\n");
        return 77;
    }
    ui::glx::load();
    auto glStr = [](GLenum e) { const auto* p = reinterpret_cast<const char*>(glGetString(e)); return p ? p : "?"; };
    std::printf("renderer %s | %s | %s\n", glStr(GL_VENDOR), glStr(GL_RENDERER), glStr(GL_VERSION));
    if (!ui::glx::hasFramebuffers()) {
        std::fprintf(stderr, "no framebuffer objects\n");
        return 77;
    }
    ui::setTheme(0, 0, ui::CustomTheme{});
    ui::Renderer renderer;
    ui::Fonts fonts;
    fs::create_directories(outDir);
    std::ofstream probes(outDir / "probes.txt", std::ios::binary | std::ios::trunc);
    std::ofstream timing;
    if (timeN > 0) timing.open(outDir / "timing.txt", std::ios::binary | std::ios::trunc);
    LARGE_INTEGER freq;
    QueryPerformanceFrequency(&freq);
    for (const std::string& scaleText : scales) {
        const float scale = std::strtof(scaleText.c_str(), nullptr);
        const int pw = static_cast<int>(kW * scale), ph = static_cast<int>(kH * scale);
        unsigned int colorTex = 0;
        const unsigned int fbo = ui::glx::createFramebuffer(pw, ph, colorTex);
        if (!fbo) {
            std::fprintf(stderr, "no framebuffer objects\n");
            return 77;
        }
        for (const json::Value& sc : doc.get("scenes").items()) {
            Snapshot snap;
            const auto& steps = sc.get("steps").items();
            for (std::size_t i = 0; i < 4 && i < steps.size(); ++i) {
                snap.steps[i].state = stateOf(steps[i].at(0).asString());
                snap.steps[i].detail = steps[i].at(1).asString();
                snap.steps[i].changedAt = steps[i].at(2).asNumber();
            }
            snap.finished = sc.get("finished").asBool();
            snap.success = sc.get("success").asBool();
            snap.headline = sc.get("headline").asString();
            snap.message = sc.get("message").asString();
            snap.finishedAt = sc.get("finishedAt").asNumber();
            const double now = sc.get("now").asNumber(), openedAt = sc.get("openedAt").asNumber();
            const float mx = static_cast<float>(sc.get("mouse").at(0).asNumber(-1.0));
            const float my = static_cast<float>(sc.get("mouse").at(1).asNumber(-1.0));
            std::vector<ButtonHit> buttons;
            auto frame = [&] {
                glClearColor(0.f, 0.f, 0.f, 1.f);
                glClear(GL_COLOR_BUFFER_BIT);
                renderer.begin(pw, ph, scale, false);
                fonts.setScale(scale);
                drawFrame(renderer, fonts, snap, now, openedAt, mx, my, version, buttons);
                renderer.end();
            };
            frame();
            glFinish();
            std::vector<unsigned char> px(static_cast<std::size_t>(pw) * ph * 4);
            glPixelStorei(GL_PACK_ALIGNMENT, 1);
            glReadPixels(0, 0, pw, ph, GL_RGBA, GL_UNSIGNED_BYTE, px.data());
            const std::string name = sc.get("name").asString() + "@" + scaleText;
            {
                std::ofstream out(outDir / (name + ".rgba"), std::ios::binary | std::ios::trunc);
                out.write(reinterpret_cast<const char*>(px.data()), static_cast<std::streamsize>(px.size()));
            }
            probes << "scene " << name << " " << pw << "x" << ph << "\n";
            for (const auto& b : buttons)
                probes << "  button " << b.id << " " << fixed3(b.rc.x) << " " << fixed3(b.rc.y) << " " << fixed3(b.rc.w) << " "
                       << fixed3(b.rc.h) << "\n";
            if (snap.finished)
                for (const auto& line : fonts.wrap(ui::type::Small, snap.message, snap.success ? kW - 60.f : kW - 230.f))
                    probes << "  wrap " << line << "\n";
            if (timeN > 0) {
                LARGE_INTEGER a, b;
                QueryPerformanceCounter(&a);
                for (int i = 0; i < timeN; ++i) frame();
                glFinish();
                QueryPerformanceCounter(&b);
                const double us = static_cast<double>(b.QuadPart - a.QuadPart) * 1e6 / static_cast<double>(freq.QuadPart) / timeN;
                char line[256];
                std::snprintf(line, sizeof line, "%s %.2f\n", name.c_str(), us);
                timing << line;
            }
        }
        ui::glx::deleteFramebuffer(fbo, colorTex);
    }
    fonts.releaseGraphics();
    renderer.releaseResources();
    wglMakeCurrent(nullptr, nullptr);
    wglDeleteContext(rc);
    ReleaseDC(hwnd, dc);
    DestroyWindow(hwnd);
    return 0;
}

// ── --flow ────────────────────────────────────────────────────────────────────────────────────

std::string replaceAll(std::string s, const std::string& from, const std::string& to) {
    if (from.empty()) return s;
    for (std::size_t at = s.find(from); at != std::string::npos; at = s.find(from, at + to.size())) s.replace(at, from.size(), to);
    return s;
}

struct Link { std::string target, description; bool ok = false; };

Link readLink(const fs::path& lnk) {
    Link out;
    IShellLinkW* link = nullptr;
    if (FAILED(CoCreateInstance(CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&link)))) return out;
    IPersistFile* file = nullptr;
    HRESULT hr = link->QueryInterface(IID_PPV_ARGS(&file));
    if (SUCCEEDED(hr)) hr = file->Load(lnk.c_str(), STGM_READ);
    wchar_t target[MAX_PATH] = {}, desc[1024] = {};
    WIN32_FIND_DATAW fd{};
    if (SUCCEEDED(hr)) hr = link->GetPath(target, MAX_PATH, &fd, SLGP_RAWPATH);
    if (SUCCEEDED(hr)) hr = link->GetDescription(desc, 1024);
    if (file) file->Release();
    link->Release();
    if (SUCCEEDED(hr)) {
        out.target = narrow(target);
        out.description = narrow(desc);
        out.ok = true;
    }
    return out;
}

int makeLink(const std::wstring& lnk, const std::wstring& target, const std::wstring& description) {
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    IShellLinkW* link = nullptr;
    if (FAILED(CoCreateInstance(CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&link)))) return 1;
    IPersistFile* file = nullptr;
    HRESULT hr = link->SetPath(target.c_str());
    if (SUCCEEDED(hr)) hr = link->SetDescription(description.c_str());
    if (SUCCEEDED(hr)) hr = link->QueryInterface(IID_PPV_ARGS(&file));
    if (SUCCEEDED(hr)) hr = file->Save(lnk.c_str(), TRUE);
    if (file) file->Release();
    link->Release();
    CoUninitialize();
    return SUCCEEDED(hr) ? 0 : 1;
}

int flow(const fs::path& work, const std::string& embeddedArg, DWORD pid, DWORD injectTimeout, DWORD onlineTimeout, DWORD quitAfter,
         const fs::path& outPath) {
    std::string embedded;
    if (embeddedArg != "none" && !readFile(fs::path(widen(embeddedArg)), embedded)) {
        std::fprintf(stderr, "cannot read %s\n", embeddedArg.c_str());
        return 2;
    }
    Env env;
    env.dataDir = work / "data";
    env.runtimeDir = work / "data" / "runtime";
    env.exePath = work / "exe" / "Vigil.exe";
    env.pinnedDir = work / "pinned";
    env.embedded = embedded.empty() ? nullptr : embedded.data();
    env.embeddedSize = static_cast<DWORD>(embedded.size());
    env.version = VIGIL_VERSION_STRING;
    env.build = VIGIL_BUILD_ID;
    env.onlyPid = pid;
    env.injectTimeoutMs = injectTimeout;
    env.onlineTimeoutMs = onlineTimeout;

    startClock();
    Shared g;
    std::atomic<bool> quit{false};
    std::thread worker([&] { launcher::work(env, g, quit); });
    if (quitAfter > 0) {
        const ULONGLONG start = GetTickCount64();
        while (GetTickCount64() - start < quitAfter) {
            {
                std::lock_guard<std::mutex> lk(g.mu);
                if (g.finished) break;
            }
            Sleep(10);
        }
        quit = true;
    }
    worker.join();

    const std::string embeddedSha = embedded.empty() ? std::string() : platform::sha256Hex(embedded.data(), embedded.size());
    const std::string workText = work.string();
    auto mask = [&](std::string s) {
        s = replaceAll(s, workText, "<work>");
        s = replaceAll(s, VIGIL_BUILD_ID, "<build>");
        s = replaceAll(s, VIGIL_VERSION_STRING, "<version>");
        return s;
    };
    std::ostringstream t;
    {
        std::lock_guard<std::mutex> lk(g.mu);
        for (int i = 0; i < 4; ++i) t << "step " << i << " " << nameOf(g.steps[i].state) << " | " << mask(g.steps[i].detail) << "\n";
        t << "finished " << (g.finished ? 1 : 0) << "\n";
        t << "success " << (g.success ? 1 : 0) << "\n";
        t << "alreadyRunning " << (g.alreadyRunning ? 1 : 0) << "\n";
        t << "headline " << mask(g.headline) << "\n";
        t << "message " << mask(g.message) << "\n";
    }
    // Every file under <work> except the logs and the pinned shortcuts (listed below), sorted.
    std::vector<std::string> files;
    std::error_code ec;
    for (auto it = fs::recursive_directory_iterator(work, ec); !ec && it != fs::recursive_directory_iterator(); it.increment(ec)) {
        if (!it->is_regular_file(ec)) continue;
        const fs::path rel = it->path().lexically_relative(work);
        const std::string relText = rel.generic_string();
        if (relText.rfind("data/logs/", 0) == 0 || relText.rfind("pinned/", 0) == 0) continue;
        std::string content;
        readFile(it->path(), content);
        std::string sha = platform::sha256Hex(content.data(), content.size());
        if (!embeddedSha.empty() && sha == embeddedSha) sha = "<embedded>";
        files.push_back("file " + mask(relText) + " " + sha);
    }
    std::sort(files.begin(), files.end());
    for (const auto& f : files) t << f << "\n";
    {
        std::string log;
        if (readFile(work / "data" / "logs" / "launcher.log", log)) {
            std::stringstream ls(log);
            std::string line;
            while (std::getline(ls, line)) {
                if (!line.empty() && line.back() == '\r') line.pop_back();
                t << "log " << mask(line.size() > 21 ? line.substr(21) : line) << "\n";
            }
        }
    }
    if (fs::is_directory(work / "pinned", ec)) {
        CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
        std::vector<std::string> links;
        for (const auto& e : fs::directory_iterator(work / "pinned", ec)) {
            const Link l = readLink(e.path());
            links.push_back("pinned " + mask(narrow(e.path().filename().wstring())) + " | " +
                            (l.ok ? mask(l.target) + " | " + mask(l.description) : std::string("unreadable")));
        }
        CoUninitialize();
        std::sort(links.begin(), links.end());
        for (const auto& l : links) t << l << "\n";
    }
    std::ofstream out(outPath, std::ios::binary | std::ios::trunc);
    out << t.str();
    return 0;
}

// ── --score ───────────────────────────────────────────────────────────────────────────────────

int score(const fs::path& corpus, const fs::path& outPath) {
    std::string text;
    if (!readFile(corpus, text)) return 2;
    std::stringstream ss(text);
    std::ofstream out(outPath, std::ios::binary | std::ios::trunc);
    std::string line;
    while (std::getline(ss, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty() || line[0] == '#') continue;
        const auto tab = line.find('\t');
        const std::string cls = line.substr(0, tab), title = tab == std::string::npos ? std::string() : line.substr(tab + 1);
        out << scoreGameWindow(cls.c_str(), title.c_str()) << "\t" << line << "\n";
    }
    return 0;
}

}  // namespace

int wmain(int argc, wchar_t** argv) {
    std::vector<std::string> args;
    for (int i = 1; i < argc; ++i) args.push_back(narrow(argv[i]));
    auto opt = [&](const char* name, const std::string& def = {}) -> std::string {
        for (std::size_t i = 0; i + 1 < args.size(); ++i) if (args[i] == name) return args[i + 1];
        return def;
    };
    auto has = [&](const char* name) { return std::find(args.begin(), args.end(), name) != args.end(); };
    if (has("--about")) {
        std::printf("%s %s\n", VIGIL_VERSION_STRING, VIGIL_BUILD_ID);
        return 0;
    }
    if (has("--render")) {
        return render(fs::path(widen(opt("--render"))), fs::path(widen(opt("--out"))), opt("--scales", "1"),
                      std::atoi(opt("--time", "0").c_str()));
    }
    if (has("--flow")) {
        return flow(fs::path(widen(opt("--work"))), opt("--embedded", "none"), static_cast<DWORD>(std::stoul(opt("--pid", "0"))),
                    static_cast<DWORD>(std::stoul(opt("--inject-timeout", "20000"))),
                    static_cast<DWORD>(std::stoul(opt("--online-timeout", "120000"))),
                    static_cast<DWORD>(std::stoul(opt("--quit-after", "0"))), fs::path(widen(opt("--out"))));
    }
    if (has("--score")) return score(fs::path(widen(opt("--score"))), fs::path(widen(opt("--out"))));
    if (args.size() == 4 && args[0] == "--make-link") return makeLink(widen(args[1]), widen(args[2]), widen(args[3]));
    std::fprintf(stderr, "usage: VigilLauncherHarness --about | --render ... | --flow ... | --score ... | --make-link ...\n");
    return 2;
}
