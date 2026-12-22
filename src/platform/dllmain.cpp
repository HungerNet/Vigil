// Vigil — DLL bootstrap: the C++ platform around the Rust runtime (rust/crates/vigil-runtime).
//
// 1. Start the runtime: data folder, log, runtime tape.
// 2. Claim this game for this runtime.
// 3. Attach to the game's JVM and find Minecraft (the runtime's; retried while Lunar finishes starting).
// 4. Find the game window, initialize the runtime over it and install the window/present hooks.
// 5. Every 50 ms check the hooks and let the runtime schedule its client pump, so Vigil runs on the
//    client thread even when no frames are presented (menus, minimized).

#include "core/version.h"
#include "hooks.h"
#include "log.h"
#include "runtime_guard.h"
#include "vigil_runtime_abi.h"
#include "vigil_tape.h"

#include <windows.h>

#include <string>

namespace {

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

constexpr const char* kCouldNotStart = "Vigil could not start inside Minecraft.";

// The bootstrap's JNI failures (vigil_rs_runtime_attach's codes), as the user reads them.
enum : int32_t { kAttachOk = 0, kNoJvm = 1, kNoMinecraftClass = 2, kNotRetained = 3, kNoGetMinecraft = 4 };

const char* startupFailureMessage(int32_t code) {
    switch (code) {
        case kNoJvm: return "Vigil could not attach to the game's Java runtime.";
        case kNoMinecraftClass:
            return "Vigil could not find Minecraft after waiting for startup. Logs are in %LOCALAPPDATA%\\Vigil\\logs.";
        case kNoGetMinecraft: return "Vigil does not support this Minecraft version.";
        default: return kCouldNotStart;
    }
}

// What the runtime asks the platform (it records the answers on the tape itself).
VigilRsPlatform platformCallbacks() {
    VigilRsPlatform p{};
    p.signal_launcher = [](void*) -> int32_t { return vigil::platform::signalLauncher(L"Ready") ? 1 : 0; };
    p.present_hook_slots = [](void*) -> int32_t { return vigil::platform::presentHookSlots(); };
    p.window_hook_active = [](void*) -> int32_t { return vigil::platform::windowHookActive() ? 1 : 0; };
    return p;
}

bool startRuntime(HMODULE module) {
    if (vigil_rs_runtime_abi() != VIGIL_RS_RUNTIME_ABI) return false;
    wchar_t path[MAX_PATH] = {};
    const DWORD n = GetModuleFileNameW(module, path, MAX_PATH);
    const VigilRsPlatform platform = platformCallbacks();
    return vigil_rs_runtime_start(reinterpret_cast<const uint16_t*>(path), n, &platform) == 0;
}

DWORD WINAPI mainThread(LPVOID param) {
    const auto module = static_cast<HMODULE>(param);
    if (!startRuntime(module)) {
        reportFailure("startup failed: the runtime could not be started", kCouldNotStart);
        return 1;   // the DLL stays: the runtime may have begun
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
            FreeLibraryAndExitThread(module, 1);
        }
    }

    if (const int32_t attached = vigil_rs_runtime_attach(); attached != kAttachOk) {
        notifyFailure(startupFailureMessage(attached));
        boot.end({});
        FreeLibraryAndExitThread(module, 1);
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
        vigil_rs_runtime_detach();
        reportFailure("startup failed: game window was not found after retries",
                      "Vigil could not find the game window. Logs are in %LOCALAPPDATA%\\Vigil\\logs.");
        boot.end({});
        FreeLibraryAndExitThread(module, 1);
    }
    if (vigil_rs_runtime_initialize(reinterpret_cast<uint64_t>(hwnd)) != 0) {
        vigil_rs_runtime_detach();
        reportFailure("startup failed: the runtime could not initialize", kCouldNotStart);
        boot.end({});
        return 1;   // the DLL stays: the runtime's own threads may run. No hook was installed, the game goes on.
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
        vigil_rs_runtime_schedule_pump();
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
