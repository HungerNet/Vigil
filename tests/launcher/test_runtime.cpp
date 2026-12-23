// VigilTestRuntime.dll / VigilTestRuntimeBare.dll / VigilTestRuntimeOld.dll — what the launcher
// instruments inject instead of Vigil.dll (RUST_PLAN P8, P8_PLAN.md §2.1): an empty DLL whose version
// resource is the build's (test_runtime.rc), none (Bare), or an older version without a build (Old). The
// probe game (rust/crates/vigil-testgame) plays the runtime's part once it sees it loaded. Its process environment
// decides how loading goes: VIGIL_TEST_RUNTIME_REFUSE makes DllMain fail (LoadLibraryW returns NULL),
// VIGIL_TEST_RUNTIME_SLOW_MS delays it (the launcher's load timeout).

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

#include <cwchar>

BOOL APIENTRY DllMain(HMODULE, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        wchar_t v[32] = {};
        if (GetEnvironmentVariableW(L"VIGIL_TEST_RUNTIME_REFUSE", v, 32) > 0) return FALSE;
        if (GetEnvironmentVariableW(L"VIGIL_TEST_RUNTIME_SLOW_MS", v, 32) > 0) Sleep(static_cast<DWORD>(_wtoi(v)));
    }
    return TRUE;
}
