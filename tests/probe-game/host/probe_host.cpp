// VigilProbeHost.dll: the probe game's native side (P9_PLAN.md §4.4), test code only.
//
// The game's window as the product finds it: class "LWJGL", visible (placed off-screen, never
// activated), a GL context current on the client thread, SwapBuffers imported from GDI32 (so the
// product's IAT hook finds this module's slot) and message pumping. Input is posted to the window and
// what reaches the game's own window procedure (past Vigil's subclass) is recorded.
//
// The launcher's handshake objects (Local\Vigil.Ready/Failed.<pid>, FailReason) are created here, so
// a startup failure signals the probe instead of raising a message box.
#include <windows.h>
#include <GL/gl.h>

#include <jni.h>

#include <cstdio>
#include <mutex>
#include <string>
#include <vector>

namespace {

HWND g_hwnd = nullptr;
HDC g_dc = nullptr;
HGLRC g_rc = nullptr;
HANDLE g_ready = nullptr;
HANDLE g_failed = nullptr;
HANDLE g_reason = nullptr;
constexpr DWORD kReasonSize = 512;

std::mutex g_inputLock;
std::vector<jlong> g_input;   // (message, wParam) pairs that reached the game's window procedure

LRESULT CALLBACK gameWndProc(HWND hwnd, UINT msg, WPARAM wParam, LPARAM lParam) {
    switch (msg) {
    case WM_KEYDOWN: case WM_KEYUP: case WM_CHAR:
    case WM_LBUTTONDOWN: case WM_LBUTTONUP: case WM_RBUTTONDOWN: case WM_RBUTTONUP:
    case WM_MOUSEMOVE: case WM_MOUSEWHEEL: {
        std::lock_guard<std::mutex> lock(g_inputLock);
        g_input.push_back(static_cast<jlong>(msg));
        g_input.push_back(static_cast<jlong>(wParam));
        return 0;
    }
    case WM_CLOSE:
        return 0;
    default:
        return DefWindowProcA(hwnd, msg, wParam, lParam);
    }
}

std::wstring objectName(const wchar_t* kind) {
    wchar_t name[96];
    swprintf_s(name, L"Local\\Vigil.%s.%lu", kind, GetCurrentProcessId());
    return name;
}

}  // namespace

extern "C" {

// Creates the handshake objects. Returns false when one of them cannot be created.
JNIEXPORT jboolean JNICALL Java_vigilprobe_Host_prepareSignals(JNIEnv*, jclass) {
    g_ready = CreateEventW(nullptr, TRUE, FALSE, objectName(L"Ready").c_str());
    g_failed = CreateEventW(nullptr, TRUE, FALSE, objectName(L"Failed").c_str());
    g_reason = CreateFileMappingW(INVALID_HANDLE_VALUE, nullptr, PAGE_READWRITE, 0, kReasonSize,
                                  objectName(L"FailReason").c_str());
    return g_ready && g_failed && g_reason ? JNI_TRUE : JNI_FALSE;
}

// Bit 1: the runtime signalled Ready; bit 2: Failed.
JNIEXPORT jint JNICALL Java_vigilprobe_Host_signals(JNIEnv*, jclass) {
    jint s = 0;
    if (g_ready && WaitForSingleObject(g_ready, 0) == WAIT_OBJECT_0) s |= 1;
    if (g_failed && WaitForSingleObject(g_failed, 0) == WAIT_OBJECT_0) s |= 2;
    return s;
}

JNIEXPORT jstring JNICALL Java_vigilprobe_Host_failReason(JNIEnv* env, jclass) {
    char text[kReasonSize + 1] = {};
    if (g_reason) {
        if (const char* view = static_cast<const char*>(MapViewOfFile(g_reason, FILE_MAP_READ, 0, 0, kReasonSize))) {
            memcpy(text, view, kReasonSize);
            UnmapViewOfFile(view);
        }
    }
    return env->NewStringUTF(text);
}

// The game window and its GL context, on the calling (client) thread. Returns false without a GL context.
JNIEXPORT jboolean JNICALL Java_vigilprobe_Host_open(JNIEnv* env, jclass, jstring title, jint w, jint h) {
    WNDCLASSA wc{};
    wc.style = CS_OWNDC;
    wc.lpfnWndProc = gameWndProc;
    wc.hInstance = GetModuleHandleA(nullptr);
    wc.lpszClassName = "LWJGL";
    RegisterClassA(&wc);
    const char* t = env->GetStringUTFChars(title, nullptr);
    RECT r{0, 0, w, h};
    AdjustWindowRect(&r, WS_POPUP, FALSE);
    // Off-screen and never activated: visible to the product's window search, out of the user's way.
    g_hwnd = CreateWindowExA(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, "LWJGL", t, WS_POPUP, -32000 + 100, -32000 + 100,
                             r.right - r.left, r.bottom - r.top, nullptr, nullptr, wc.hInstance, nullptr);
    env->ReleaseStringUTFChars(title, t);
    if (!g_hwnd) return JNI_FALSE;
    ShowWindow(g_hwnd, SW_SHOWNOACTIVATE);
    g_dc = GetDC(g_hwnd);
    PIXELFORMATDESCRIPTOR pfd{};
    pfd.nSize = sizeof(pfd);
    pfd.nVersion = 1;
    pfd.dwFlags = PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER;
    pfd.iPixelType = PFD_TYPE_RGBA;
    pfd.cColorBits = 32;
    pfd.cDepthBits = 24;
    pfd.cStencilBits = 8;
    const int pf = ChoosePixelFormat(g_dc, &pfd);
    if (!pf || !SetPixelFormat(g_dc, pf, &pfd)) return JNI_FALSE;
    g_rc = wglCreateContext(g_dc);
    if (!g_rc || !wglMakeCurrent(g_dc, g_rc)) return JNI_FALSE;
    return JNI_TRUE;
}

JNIEXPORT void JNICALL Java_vigilprobe_Host_pump(JNIEnv*, jclass) {
    MSG msg;
    while (PeekMessageA(&msg, nullptr, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
}

// One frame: clear, then SwapBuffers through this module's GDI32 import (the product hooks it).
JNIEXPORT void JNICALL Java_vigilprobe_Host_swap(JNIEnv*, jclass) {
    if (!g_dc) return;
    glClearColor(0.1f, 0.1f, 0.1f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    SwapBuffers(g_dc);
}

// Scripted input: sent to the window (through Vigil's subclass when it is installed).
JNIEXPORT void JNICALL Java_vigilprobe_Host_send(JNIEnv*, jclass, jint msg, jlong wParam, jlong lParam) {
    if (g_hwnd) SendMessageA(g_hwnd, static_cast<UINT>(msg), static_cast<WPARAM>(wParam), static_cast<LPARAM>(lParam));
}

// The input that reached the game since the last call, as (message, wParam) pairs.
JNIEXPORT jlongArray JNICALL Java_vigilprobe_Host_takeInput(JNIEnv* env, jclass) {
    std::vector<jlong> taken;
    {
        std::lock_guard<std::mutex> lock(g_inputLock);
        taken.swap(g_input);
    }
    jlongArray out = env->NewLongArray(static_cast<jsize>(taken.size()));
    if (out && !taken.empty()) env->SetLongArrayRegion(out, 0, static_cast<jsize>(taken.size()), taken.data());
    return out;
}

}  // extern "C"
