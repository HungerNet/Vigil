// Vigil — DLL bootstrap.
//
// 1. Attach to the game's JVM (retrying while Lunar finishes starting).
// 2. Resolve Minecraft and its class loader; define the VigilClientPump shim.
// 3. Initialize the runtime (settings, engine, UI) and install the window/present hooks.
// 4. Every 50 ms post a VigilClientPump to Minecraft's scheduled tasks so Vigil runs on the
//    client thread even when no frames are presented (menus, minimized).

#include "../core/clock.h"
#include "../core/diagnostics.h"
#include "../core/json.h"
#include "../core/log.h"
#include "../core/paths.h"
#include "../game/bytecode/VigilClientPump.h"
#include "../game/class_finder.h"
#include "../game/jvm.h"
#include "../game/runtime.h"
#include "../shadow/clock_taps.h"
#include "../shadow/file_taps.h"
#include "../shadow/rust_log.h"
#include "../shadow/vigil_runtime_abi.h"
#include "../shadow/vigil_tape.h"
#include "runtime_switch.h"
#include "core/version.h"
#include "hooks.h"
#include "runtime_guard.h"

#include <windows.h>
#include <jni.h>

#include <algorithm>
#include <atomic>
#include <cstdio>
#include <cwctype>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <string>
#include <utility>


// The RenderGlobal hook's natives (game/world_render.cpp), which the Rust runtime binds when it drives.
extern "C" JNIEXPORT void JNICALL Java_VigilRenderGlobal_nativeAfterRenderEntities(JNIEnv* env, jclass);
extern "C" JNIEXPORT void JNICALL Java_VigilHitboxInstaller_nativeInstallRenderGlobal(JNIEnv* env, jclass);
namespace {

std::atomic<bool> g_pumpInflight{false};
jclass g_pumpClass = nullptr;
std::string g_dllDir;

// Reports a startup failure. When Vigil.exe is waiting, it shows the reason in its own window;
// otherwise (manual injection) a message box is the only way to tell the user.
void notifyFailure(const char* userMessage) {
    if (vigil::platform::signalLauncher(L"Failed")) return;
    MessageBoxA(nullptr, userMessage, "Vigil", MB_ICONERROR | MB_TOPMOST);
}

void reportFailure(const char* logLine, const char* userMessage) {
    vigil::log::write("vigil", logLine);
    notifyFailure(userMessage);
}

// The bootstrap's JNI failures (vigil_rs_runtime_attach's codes), as the user reads them.
enum : int32_t { kAttachOk = 0, kNoJvm = 1, kNoMinecraftClass = 2, kNotRetained = 3, kNoGetMinecraft = 4 };

const char* startupFailureMessage(int32_t code) {
    switch (code) {
        case kNoJvm: return "Vigil could not attach to the game's Java runtime.";
        case kNoMinecraftClass:
            return "Vigil could not find Minecraft after waiting for startup. Logs are in %LOCALAPPDATA%\\Vigil\\logs.";
        case kNoGetMinecraft: return "Vigil does not support this Minecraft version.";
        default: return "Vigil could not start inside Minecraft.";
    }
}

extern "C" void JNICALL nativeClientPump(JNIEnv* realEnv, jclass) {
    vigil::tape::Entry entry(vigil::tape::kClient, vigil::tape::entry::kClientPump);
    JNIEnv* env = vigil::game::tapeEnv(realEnv);
    struct Guard { ~Guard() { g_pumpInflight.store(false); } } guard;
    if (jobject mc = vigil::game::minecraft(env)) {
        if (vigil::platform::rustDrives()) {
            vigil_rs_runtime_pump(env, mc, 1);
        } else {
            vigil::game::Runtime::instance().notePumpSource(true);
            vigil::game::Runtime::instance().pump(env, mc);
        }
        env->DeleteLocalRef(mc);
    }
    if (env->ExceptionCheck()) env->ExceptionClear();
}

// The platform's side of the Rust runtime (vigil_runtime_abi.h): the raw platform functions (the runtime
// records them on the tape itself) and the RenderGlobal natives.
VigilRsPlatform rustPlatform() {
    VigilRsPlatform p{};
    p.signal_launcher = [](void*) -> int32_t { return vigil::platform::signalLauncher(L"Ready") ? 1 : 0; };
    p.present_hook_slots = [](void*) -> int32_t { return vigil::platform::presentHookSlots(); };
    p.window_hook_active = [](void*) -> int32_t { return vigil::platform::windowHookActive() ? 1 : 0; };
    p.jvm_attached = [](void*) -> int32_t { return g_jvm != nullptr ? 1 : 0; };
    p.current_env = [](void*) -> void* { return vigil::game::currentEnv(); };
    p.after_render_native = reinterpret_cast<const void*>(&Java_VigilRenderGlobal_nativeAfterRenderEntities);
    p.install_native = reinterpret_cast<const void*>(&Java_VigilHitboxInstaller_nativeInstallRenderGlobal);
    return p;
}

bool definePumpClass(JNIEnv* env, jobject loader) {
    jclass cls = env->DefineClass("VigilClientPump", loader, reinterpret_cast<const jbyte*>(kVigilClientPumpBytes),
                                  static_cast<jsize>(kVigilClientPumpSize));
    if (env->ExceptionCheck() || !cls) {
        env->ExceptionClear();
        // Already defined by a previous injection into this JVM.
        jclass loaderClass = env->GetObjectClass(loader);
        jmethodID load = env->GetMethodID(loaderClass, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;");
        jstring name = env->NewStringUTF("VigilClientPump");
        cls = load ? static_cast<jclass>(env->CallObjectMethod(loader, load, name)) : nullptr;
        if (env->ExceptionCheck()) { env->ExceptionClear(); cls = nullptr; }
        env->DeleteLocalRef(name);
        env->DeleteLocalRef(loaderClass);
    }
    if (!cls) return false;
    JNINativeMethod natives[] = {{const_cast<char*>("nativeClientPump"), const_cast<char*>("()V"),
                                  reinterpret_cast<void*>(&nativeClientPump)}};
    if (env->RegisterNatives(cls, natives, 1) != JNI_OK) {
        env->ExceptionClear();
        env->DeleteLocalRef(cls);
        return false;
    }
    g_pumpClass = static_cast<jclass>(env->NewGlobalRef(cls));
    env->DeleteLocalRef(cls);
    return g_pumpClass != nullptr;
}

void schedulePump(JNIEnv* env) {
    if (!g_pumpClass) return;
    const bool inflight = g_pumpInflight.load();
    {
        // Set by the client thread: an input of the bootstrap thread (P9_PLAN.md §4.2).
        vigil::tape::Call call(vigil::tape::kPlatform, vigil::tape::platform::kPumpInflight);
        call.end({vigil::tape::Bool(inflight)});
    }
    if (inflight) return;
    static jmethodID schedule = nullptr, ctor = nullptr;
    if (!schedule) {
        schedule = env->GetMethodID(g_mcClassGlobal, "addScheduledTask",
                                    "(Ljava/lang/Runnable;)Lcom/google/common/util/concurrent/ListenableFuture;");
        ctor = env->GetMethodID(g_pumpClass, "<init>", "()V");
        if (env->ExceptionCheck() || !schedule || !ctor) { env->ExceptionClear(); schedule = nullptr; return; }
    }
    jobject mc = vigil::game::minecraft(env);
    if (!mc) return;
    jobject task = env->NewObject(g_pumpClass, ctor);
    if (task && !env->ExceptionCheck()) {
        g_pumpInflight.store(true);
        jobject future = env->CallObjectMethod(mc, schedule, task);
        if (env->ExceptionCheck()) { env->ExceptionClear(); g_pumpInflight.store(false); }
        if (future) env->DeleteLocalRef(future);
    } else {
        env->ExceptionClear();
    }
    if (task) env->DeleteLocalRef(task);
    env->DeleteLocalRef(mc);
}

JNIEnv* attachJvm() {
    using GetVMs = jint(JNICALL*)(JavaVM**, jsize, jsize*);
    // Lunar can finish LoadLibrary before jvm.dll is ready; retry for ~45 s.
    for (int attempt = 0; attempt < 225; ++attempt) {
        HMODULE jvmDll = GetModuleHandleA("jvm.dll");
        auto getVMs = jvmDll ? reinterpret_cast<GetVMs>(GetProcAddress(jvmDll, "JNI_GetCreatedJavaVMs")) : nullptr;
        JavaVM* vm = nullptr;
        jsize count = 0;
        // jvm.dll not ready yet is recorded as the call failing with JNI_EDETACHED (-2) and no VM.
        vigil::tape::Call vms(vigil::tape::kVm, vigil::tape::vm::kGetCreatedJavaVMs, {vigil::tape::I32(1)});
        const jint rc = getVMs ? getVMs(&vm, 1, &count) : JNI_EDETACHED;
        vms.end({vigil::tape::I32(rc), vigil::tape::I32(count), vigil::tape::Bool(vm != nullptr)});
        if (rc == JNI_OK && count > 0 && vm) {
            JNIEnv* env = nullptr;
            vigil::tape::Call attach(vigil::tape::kVm, vigil::tape::vm::kAttachCurrentThread);
            const jint arc = vm->AttachCurrentThread(reinterpret_cast<void**>(&env), nullptr);
            attach.end({vigil::tape::I32(arc), vigil::tape::Bool(env != nullptr)});
            if (arc == JNI_OK && env) {
                g_jvm = vm;
                vigil::log::writef("vigil", "attached to JVM (attempt %d)", attempt + 1);
                return vigil::game::tapeEnv(env);
            }
        }
        Sleep(200);
    }
    return nullptr;
}

void detachThread() {
    vigil::tape::Call call(vigil::tape::kVm, vigil::tape::vm::kDetachCurrentThread);
    const jint rc = g_jvm->DetachCurrentThread();
    call.end({vigil::tape::I32(rc)});
}

// The process's command line for a tape header, with the user's folder and name removed (P9_PLAN.md D15).
std::string anonymousCommandLine() {
    std::wstring line = GetCommandLineW();
    auto lower = [](std::wstring s) {
        std::transform(s.begin(), s.end(), s.begin(), [](wchar_t c) { return static_cast<wchar_t>(std::towlower(c)); });
        return s;
    };
    std::wstring buf(32767, L'\0');
    const std::pair<const wchar_t*, const wchar_t*> vars[] = {{L"USERPROFILE", L"%USERPROFILE%"}, {L"USERNAME", L"%USERNAME%"}};
    for (const auto& [var, with] : vars) {
        const DWORD n = GetEnvironmentVariableW(var, buf.data(), static_cast<DWORD>(buf.size()));
        if (n < 2 || n >= buf.size()) continue;
        const std::wstring needle = lower(buf.substr(0, n));
        std::wstring hay = lower(line);
        const std::wstring replacement = with;
        for (std::size_t at = hay.find(needle); at != std::wstring::npos; at = hay.find(needle, at + replacement.size())) {
            line.replace(at, needle.size(), replacement);
            hay.replace(at, needle.size(), replacement);
        }
    }
    const int n = WideCharToMultiByte(CP_UTF8, 0, line.data(), static_cast<int>(line.size()), nullptr, 0, nullptr, nullptr);
    std::string out(static_cast<std::size_t>(std::max(n, 0)), '\0');
    if (n > 0) WideCharToMultiByte(CP_UTF8, 0, line.data(), static_cast<int>(line.size()), out.data(), n, nullptr, nullptr);
    return out;
}

std::string osBuild() {
    struct OsVersion { ULONG size, major, minor, build, platform; WCHAR csd[128]; } v{sizeof(OsVersion), 0, 0, 0, 0, {}};
    using RtlGetVersionFn = LONG(WINAPI*)(OsVersion*);
    HMODULE ntdll = GetModuleHandleW(L"ntdll.dll");
    auto get = ntdll ? reinterpret_cast<RtlGetVersionFn>(GetProcAddress(ntdll, "RtlGetVersion")) : nullptr;
    if (!get || get(&v) != 0) return {};
    return std::to_string(v.major) + "." + std::to_string(v.minor) + "." + std::to_string(v.build);
}

// diagnostics.recordTape (P9_PLAN.md §4.2): records the runtime tape from DLL load, before the first JNI
// call (G11), to <data>\tapes, capped at 10 minutes or 256 MB (the game continues).
// The header (P9_PLAN.md §4.2): the recording runtime and the initial config.json (strict replay starts from it).
// The Rust runtime's own start records the same (vigil-runtime/src/start.rs).
void startTape(const std::string& dataDir) {
    SYSTEMTIME t{};
    GetLocalTime(&t);
    char name[64];
    std::snprintf(name, sizeof(name), "%04u%02u%02u-%02u%02u%02u-cpp.vtape", t.wYear, t.wMonth, t.wDay, t.wHour,
                  t.wMinute, t.wSecond);
    const std::filesystem::path path = std::filesystem::path(dataDir) / "tapes" / name;
    vigil::json::Value header = vigil::json::Value::object();
    header["vigil"] = vigil::json::Value(std::string(VIGIL_VERSION_STRING));
    header["build"] = vigil::json::Value(std::string(VIGIL_BUILD_ID));
    header["runtime"] = vigil::json::Value(std::string("cpp"));
    header["os"] = vigil::json::Value(osBuild());
    header["commandLine"] = vigil::json::Value(anonymousCommandLine());
    {
        std::ifstream config(std::filesystem::path(dataDir) / "config.json", std::ios::binary);
        if (config) {
            std::ostringstream text;
            text << config.rdbuf();
            header["config"] = vigil::json::Value(text.str());
        }
    }
    const std::string text = vigil::json::write(header, -1);
    const std::wstring wide = path.wstring();
    const int32_t rc = vigil_rs_tape_start(reinterpret_cast<const uint16_t*>(wide.c_str()), wide.size(),
                                           reinterpret_cast<const uint8_t*>(text.data()), text.size(), 256ull << 20,
                                           10ull * 60 * 1000);
    if (rc == 0) {
        vigil::log::writef("vigil", "recording the runtime tape to %s (at most 10 minutes or 256 MB)", path.string().c_str());
    } else {
        vigil::log::writef("vigil", "the runtime tape could not be started (%d)", rc);
    }
}

// What the C++ runtime needs when it drives: the data folder, its log folder and the hidden switches
// (core/diagnostics.h, P9_PLAN.md D12), read from config.json. The one log writer is Rust's either way (D10);
// naming its folder again changes nothing.
struct CppSide {
    std::string dataDir;
    vigil::diagnostics::Switches switches;
};

CppSide cppSide() {
    CppSide c;
    c.dataDir = vigil::paths::dataDirectory(g_dllDir);
    vigil::log::init(c.dataDir + "\\logs");
    c.switches = vigil::diagnostics::read(c.dataDir + "\\config.json");
    return c;
}

// Everything before the claim for the C++ runtime (diagnostics.runtime is 1): the twin of vigil_rs_runtime_start.
CppSide cppStart(const char* dllPath) {
    CppSide c = cppSide();
    vigil::log::writef("vigil", "runtime %s (build %s) loaded from %s", VIGIL_VERSION_STRING, VIGIL_BUILD_ID, dllPath);
    if (c.switches.recordTape) startTape(c.dataDir);
    vigil::log::write("vigil", "diagnostics.runtime is 1: the C++ runtime drives");
    return c;
}

// The C++ runtime takes over from the Rust one, whose start opened the log and the tape: both go on.
CppSide cppTakesOver(const char* why) {
    CppSide c = cppSide();
    vigil::log::write("vigil", why);
    return c;
}

// The C++ bootstrap's JNI: attach, the Minecraft class, getMinecraft, the loader and the pump class. kAttachOk
// with the bootstrap thread's environment in env, or a failure (its log line written).
int32_t cppAttach(JNIEnv*& env) {
    env = attachJvm();
    if (!env) {
        vigil::log::write("vigil", "startup failed: could not attach to the JVM");
        return kNoJvm;
    }

    jclass mcClass = nullptr;
    for (int attempt = 0; attempt < 225 && !mcClass; ++attempt) {
        mcClass = McFindClass(env, "net/minecraft/client/Minecraft");
        if (!mcClass) {
            if (attempt == 0 || (attempt + 1) % 25 == 0) {
                vigil::log::writef("vigil", "waiting for Minecraft class (attempt %d/225)", attempt + 1);
            }
            Sleep(200);
        }
    }
    if (!mcClass) {
        detachThread();
        vigil::log::write("vigil", "startup failed: Minecraft class was not found after retries");
        return kNoMinecraftClass;
    }
    g_mcClassGlobal = static_cast<jclass>(env->NewGlobalRef(mcClass));
    if (!g_mcClassGlobal || env->ExceptionCheck()) {
        env->ExceptionClear();
        env->DeleteLocalRef(mcClass);
        detachThread();
        vigil::log::write("vigil", "startup failed: could not retain the Minecraft class");
        return kNotRetained;
    }
    g_midGetMinecraftStatic = env->GetStaticMethodID(g_mcClassGlobal, "getMinecraft", "()Lnet/minecraft/client/Minecraft;");
    if (env->ExceptionCheck() || !g_midGetMinecraftStatic) {
        env->ExceptionClear();
        env->DeleteLocalRef(mcClass);
        env->DeleteGlobalRef(g_mcClassGlobal);
        g_mcClassGlobal = nullptr;
        detachThread();
        vigil::log::write("vigil", "startup failed: Minecraft#getMinecraft was not found");
        return kNoGetMinecraft;
    }
    {
        jclass classClass = env->GetObjectClass(mcClass);
        jmethodID getLoader = env->GetMethodID(classClass, "getClassLoader", "()Ljava/lang/ClassLoader;");
        jobject loader = getLoader ? env->CallObjectMethod(mcClass, getLoader) : nullptr;
        if (env->ExceptionCheck()) { env->ExceptionClear(); loader = nullptr; }
        if (loader) {
            g_injectClassLoaderGlobal = env->NewGlobalRef(loader);
            if (!definePumpClass(env, loader)) vigil::log::write("runtime", "client pump unavailable; relying on frame pump");
            env->DeleteLocalRef(loader);
        }
        env->DeleteLocalRef(classClass);
    }
    env->DeleteLocalRef(mcClass);
    return kAttachOk;
}

DWORD WINAPI mainThread(LPVOID module) {
    char path[MAX_PATH] = {};
    GetModuleFileNameA(static_cast<HMODULE>(module), path, MAX_PATH);
    g_dllDir = path;
    g_dllDir = g_dllDir.substr(0, g_dllDir.find_last_of("\\/"));
    // One log writer in the process (P9_PLAN.md D10): the Rust one, with the same lines and rotation.
    vigil::shadow::installRustLog();
    // The files the runtime writes, on the tape while one records (P9_PLAN.md §4.2).
    vigil::shadow::installFileTaps();
    vigil::clock::setReader([] { return vigil::taps::epochMs(vigil::clock::systemEpochMs); });

    // The Rust runtime drives (P9 Stage 2): it reads the switches, opens the log and starts the tape itself. The
    // C++ one stays until Stage 3: the fallback the setting asks for, or the one that takes over when the Rust
    // runtime cannot start.
    CppSide cpp;
    {
        wchar_t wide[MAX_PATH] = {};
        const DWORD n = GetModuleFileNameW(static_cast<HMODULE>(module), wide, MAX_PATH);
        const VigilRsPlatform platform = rustPlatform();
        const int32_t started = vigil_rs_runtime_start(reinterpret_cast<const uint16_t*>(wide), n, &platform);
        if (started == 0) vigil::platform::setRustDrives(true);
        else if (started == 1) cpp = cppStart(path);
        else cpp = cppTakesOver("the Rust runtime could not be installed: the C++ runtime drives");
    }
    // The bootstrap thread is the tape's thread 0: one entry that never returns while the game runs (G4).
    vigil::tape::Entry boot(vigil::tape::kBootstrap, vigil::tape::entry::kBootstrap);

    // One Vigil runtime per game: a second one (any version) would hook the same window twice.
    {
        vigil::tape::Call claim(vigil::tape::kPlatform, vigil::tape::platform::kClaimRuntime);
        vigil::platform::RuntimeInfo holder;
        const bool claimed = vigil::platform::claimRuntime(VIGIL_VERSION_STRING, VIGIL_BUILD_ID, holder);
        if (!claimed) {
            const std::string running = holder.known() ? "Vigil " + holder.version : std::string("Another Vigil runtime");
            const std::string why = running + " is already running in this game. Restart Lunar Client to use Vigil " +
                                    VIGIL_VERSION_STRING + ".";
            vigil::platform::publishFailureReason(GetCurrentProcessId(), why);
            reportFailure(("startup refused: " + why).c_str(), why.c_str());
        }
        claim.end({vigil::tape::Bool(claimed)});
        if (!claimed) {
            boot.end({});
            FreeLibraryAndExitThread(static_cast<HMODULE>(module), 1);
        }
    }

    // The bootstrap's JNI: the Rust runtime's own when it drives (P9_PLAN.md §3, G5), else the C++ one.
    JNIEnv* env = nullptr;
    int32_t attached = kAttachOk;
    if (vigil::platform::rustDrives()) {
        void* vm = nullptr;
        attached = vigil_rs_runtime_attach(&vm);
        if (vm) g_jvm = static_cast<JavaVM*>(vm);
    } else {
        attached = cppAttach(env);
    }
    if (attached != kAttachOk) {
        notifyFailure(startupFailureMessage(attached));
        boot.end({});
        FreeLibraryAndExitThread(static_cast<HMODULE>(module), 1);
    }

    HWND hwnd = nullptr;
    {
        vigil::tape::Call find(vigil::tape::kPlatform, vigil::tape::platform::kFindGameWindow);
        for (int i = 0; i < 450 && !(hwnd = vigil::platform::findGameWindow()); ++i) {
            if (i == 0 || (i + 1) % 50 == 0) {
                vigil::log::writef("vigil", "waiting for game window (attempt %d/450)", i + 1);
            }
            Sleep(100);
        }
        find.end({vigil::tape::U64(reinterpret_cast<uint64_t>(hwnd))});
    }
    if (!hwnd) {
        detachThread();
        reportFailure("startup failed: game window was not found after retries",
                      "Vigil could not find the game window. Logs are in %LOCALAPPDATA%\\Vigil\\logs.");
        boot.end({});
        FreeLibraryAndExitThread(static_cast<HMODULE>(module), 1);
    }
    if (vigil::platform::rustDrives()) {
        const std::wstring dir = std::filesystem::path(g_dllDir).wstring();
        if (vigil_rs_runtime_initialize(reinterpret_cast<const uint16_t*>(dir.c_str()), dir.size(),
                                        reinterpret_cast<uint64_t>(hwnd)) != 0) {
            vigil::platform::setRustDrives(false);
            cpp = cppTakesOver("the Rust runtime could not initialize: the C++ runtime drives");
            // The Rust bootstrap's globals. Its pump class stays bound to the Rust native: the C++ runtime is
            // pumped by the frames alone.
            void* mcClass = nullptr;
            void* getMinecraft = nullptr;
            void* loader = nullptr;
            vigil_rs_runtime_globals(&mcClass, &getMinecraft, &loader);
            g_mcClassGlobal = static_cast<jclass>(mcClass);
            g_midGetMinecraftStatic = static_cast<jmethodID>(getMinecraft);
            g_injectClassLoaderGlobal = static_cast<jobject>(loader);
            env = vigil::game::currentEnv();
        }
    }
    if (!vigil::platform::rustDrives()) {
        // The live JNI shadow (P9_PLAN.md §4.3): the Rust adapter reads beside the C++ runtime. Not while a
        // tape records, so the tape holds the C++ runtime alone.
        if (cpp.switches.jniShadow && !cpp.switches.recordTape) {
            vigil_rs_runtime_set_globals(g_mcClassGlobal, g_midGetMinecraftStatic, g_injectClassLoaderGlobal);
            const std::wstring data = std::filesystem::path(cpp.dataDir).wstring();
            if (vigil_rs_jshadow_start(reinterpret_cast<const uint16_t*>(data.c_str()), data.size()) != 0) {
                vigil::log::write("runtime", "JNI shadow: could not start");
            }
        }
        vigil::game::Runtime::instance().initialize(g_dllDir, hwnd);
    }
    {
        vigil::tape::Call hooks(vigil::tape::kPlatform, vigil::tape::platform::kInstallHooks);
        if (!vigil::platform::installWindowHook(hwnd)) {
            vigil::log::write("runtime", "window procedure hook not installed yet; will retry");
        }
        vigil::platform::installPresentHook();
        vigil::log::write("vigil", "runtime initialized");
    }

    for (;;) {
        {
            vigil::tape::Call upkeep(vigil::tape::kPlatform, vigil::tape::platform::kEnsureHooks);
            vigil::platform::ensureWindowHook();
            vigil::platform::ensurePresentHook();
        }
        if (vigil::platform::rustDrives()) {
            vigil_rs_runtime_schedule_pump();
        } else if (env) {
            schedulePump(env);
        }
        Sleep(50);
    }
}

}  // namespace

BOOL APIENTRY DllMain(HMODULE module, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        DisableThreadLibraryCalls(module);
        if (HANDLE t = CreateThread(nullptr, 0, mainThread, module, 0, nullptr)) CloseHandle(t);
    }
    return TRUE;
}
