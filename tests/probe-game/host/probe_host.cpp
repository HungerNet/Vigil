// VigilProbeHost.dll: the probe game's native side (P9_PLAN.md §4.4), test code only.
//
// The game's window as the product finds it: a Unicode window of class "LWJGL", visible (placed off-screen, never
// activated), a GL context current on the client thread, SwapBuffers imported from GDI32 (so the
// product's IAT hook finds this module's slot) and message pumping. Input is posted to the window and
// what reaches the game's own window procedure (past Vigil's subclass) is recorded.
//
// The launcher's handshake objects (Local\Vigil.Ready/Failed.<pid>, FailReason) are created here, so
// a startup failure signals the probe instead of raising a message box.
//
// V13 (the world pass's GL drawing): glBeginWorld binds a framebuffer object (the window's own pixels
// are undefined off-screen) with a fixed camera and a Minecraft-like state; glEndWorld reads its pixels
// and the GL state the world pass left, as digests. Without framebuffer objects (GDI's GL 1.1) they say so.
#include <windows.h>
#include <GL/gl.h>

#include <jni.h>

#include <cstdint>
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

// The test overlay (tests/probe-game/overlay), and what the game showed, sent and got while it was in: frames, scripted
// keys and mouse messages, and those that reached the game.
struct {
    BOOL(*enter)(const char*, HMODULE, HWND) = nullptr;
    void(*leave)() = nullptr;
    void(*counts)(long long*) = nullptr;
    bool in = false;
    jlong frames = 0, sent = 0, got = 0;
} g_overlay;

LRESULT CALLBACK gameWndProc(HWND hwnd, UINT msg, WPARAM wParam, LPARAM lParam) {
    switch (msg) {
    case WM_KEYDOWN: case WM_KEYUP: case WM_CHAR: case WM_SYSKEYDOWN: case WM_SYSKEYUP:
    case WM_LBUTTONDOWN: case WM_LBUTTONUP: case WM_LBUTTONDBLCLK: case WM_RBUTTONDOWN: case WM_RBUTTONUP:
    case WM_RBUTTONDBLCLK: case WM_MBUTTONDOWN: case WM_MBUTTONUP: case WM_MOUSEMOVE: case WM_MOUSEWHEEL: {
        std::lock_guard<std::mutex> lock(g_inputLock);
        g_input.push_back(static_cast<jlong>(msg));
        g_input.push_back(static_cast<jlong>(wParam));
        g_overlay.got += g_overlay.in;
        return 0;
    }
    case WM_CLOSE:
        return 0;
    default:
        return DefWindowProcW(hwnd, msg, wParam, lParam);
    }
}

// ── V13: the world pass into a framebuffer object ──────────────────────────────────────────────

constexpr GLenum kFramebuffer = 0x8D40, kRenderbuffer = 0x8D41, kRgba8 = 0x8058, kDepth24 = 0x81A6,
                 kColorAttachment0 = 0x8CE0, kDepthAttachment = 0x8D00, kFramebufferComplete = 0x8CD5;

struct Fbo {
    bool tried = false, ok = false;
    GLuint fbo = 0, color = 0, depth = 0;
    GLsizei w = 0, h = 0;
    void(APIENTRY* genFramebuffers)(GLsizei, GLuint*) = nullptr;
    void(APIENTRY* bindFramebuffer)(GLenum, GLuint) = nullptr;
    void(APIENTRY* genRenderbuffers)(GLsizei, GLuint*) = nullptr;
    void(APIENTRY* bindRenderbuffer)(GLenum, GLuint) = nullptr;
    void(APIENTRY* renderbufferStorage)(GLenum, GLenum, GLsizei, GLsizei) = nullptr;
    void(APIENTRY* framebufferRenderbuffer)(GLenum, GLenum, GLenum, GLuint) = nullptr;
    GLenum(APIENTRY* checkFramebufferStatus)(GLenum) = nullptr;
};
Fbo g_fbo;

template <typename F>
bool proc(F& out, const char* name) {
    out = reinterpret_cast<F>(wglGetProcAddress(name));
    return out != nullptr;
}

bool fboReady() {
    if (g_fbo.tried) return g_fbo.ok;
    g_fbo.tried = true;
    Fbo& f = g_fbo;
    if (!g_hwnd || !proc(f.genFramebuffers, "glGenFramebuffers") || !proc(f.bindFramebuffer, "glBindFramebuffer") ||
        !proc(f.genRenderbuffers, "glGenRenderbuffers") || !proc(f.bindRenderbuffer, "glBindRenderbuffer") ||
        !proc(f.renderbufferStorage, "glRenderbufferStorage") || !proc(f.framebufferRenderbuffer, "glFramebufferRenderbuffer") ||
        !proc(f.checkFramebufferStatus, "glCheckFramebufferStatus")) {
        return false;
    }
    RECT r{};
    GetClientRect(g_hwnd, &r);
    f.w = r.right - r.left;
    f.h = r.bottom - r.top;
    f.genFramebuffers(1, &f.fbo);
    f.bindFramebuffer(kFramebuffer, f.fbo);
    f.genRenderbuffers(1, &f.color);
    f.bindRenderbuffer(kRenderbuffer, f.color);
    f.renderbufferStorage(kRenderbuffer, kRgba8, f.w, f.h);
    f.framebufferRenderbuffer(kFramebuffer, kColorAttachment0, kRenderbuffer, f.color);
    f.genRenderbuffers(1, &f.depth);
    f.bindRenderbuffer(kRenderbuffer, f.depth);
    f.renderbufferStorage(kRenderbuffer, kDepth24, f.w, f.h);
    f.framebufferRenderbuffer(kFramebuffer, kDepthAttachment, kRenderbuffer, f.depth);
    f.ok = f.checkFramebufferStatus(kFramebuffer) == kFramebufferComplete;
    f.bindFramebuffer(kFramebuffer, 0);
    return f.ok;
}

std::uint64_t fnv(std::uint64_t h, const void* data, std::size_t n) {
    const unsigned char* b = static_cast<const unsigned char*>(data);
    for (std::size_t i = 0; i < n; ++i) { h ^= b[i]; h *= 1099511628211ull; }
    return h;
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

// A DLL loaded as the launcher does it, and whether it still is.
JNIEXPORT jboolean JNICALL Java_vigilprobe_Host_load(JNIEnv* env, jclass, jstring dll) {
    const jchar* p = env->GetStringChars(dll, nullptr);
    const std::wstring path(reinterpret_cast<const wchar_t*>(p), static_cast<std::size_t>(env->GetStringLength(dll)));
    env->ReleaseStringChars(dll, p);
    return LoadLibraryW(path.c_str()) ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT jboolean JNICALL Java_vigilprobe_Host_loaded(JNIEnv* env, jclass, jstring dll) {
    const jchar* p = env->GetStringChars(dll, nullptr);
    const std::wstring path(reinterpret_cast<const wchar_t*>(p), static_cast<std::size_t>(env->GetStringLength(dll)));
    env->ReleaseStringChars(dll, p);
    return GetModuleHandleW(path.c_str()) ? JNI_TRUE : JNI_FALSE;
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
    WNDCLASSW wc{};
    wc.style = CS_OWNDC;
    wc.lpfnWndProc = gameWndProc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = L"LWJGL";
    RegisterClassW(&wc);
    const jchar* chars = env->GetStringChars(title, nullptr);
    const std::wstring t(reinterpret_cast<const wchar_t*>(chars), static_cast<std::size_t>(env->GetStringLength(title)));
    env->ReleaseStringChars(title, chars);
    RECT r{0, 0, w, h};
    AdjustWindowRect(&r, WS_POPUP, FALSE);
    // Off-screen and never activated: visible to the product's window search, out of the user's way.
    g_hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, L"LWJGL", t.c_str(), WS_POPUP, -32000 + 100,
                             -32000 + 100, r.right - r.left, r.bottom - r.top, nullptr, nullptr, wc.hInstance, nullptr);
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
    while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

// One frame: clear, then SwapBuffers through this module's GDI32 import (the product hooks it).
JNIEXPORT void JNICALL Java_vigilprobe_Host_swap(JNIEnv*, jclass) {
    if (!g_dc) return;
    glClearColor(0.1f, 0.1f, 0.1f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    g_overlay.frames += g_overlay.in;
    SwapBuffers(g_dc);
}

// The window's end: the user closes it, and the game destroys it.
JNIEXPORT void JNICALL Java_vigilprobe_Host_close(JNIEnv*, jclass) {
    if (!g_hwnd) return;
    SendMessageW(g_hwnd, WM_CLOSE, 0, 0);
    wglMakeCurrent(nullptr, nullptr);
    wglDeleteContext(g_rc);
    ReleaseDC(g_hwnd, g_dc);
    DestroyWindow(g_hwnd);
    g_dc = nullptr;
    g_hwnd = nullptr;
}

// Loads the test overlay and lets it hook this module and this window; `how` as in overlay.cpp.
JNIEXPORT jboolean JNICALL Java_vigilprobe_Host_overlayEnter(JNIEnv* env, jclass, jstring dll, jstring how) {
    const jchar* path = env->GetStringChars(dll, nullptr);
    const std::wstring p(reinterpret_cast<const wchar_t*>(path), static_cast<std::size_t>(env->GetStringLength(dll)));
    env->ReleaseStringChars(dll, path);
    const HMODULE m = LoadLibraryW(p.c_str());
    HMODULE self = nullptr;
    GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                       reinterpret_cast<LPCWSTR>(&objectName), &self);
    if (!m || !self) return JNI_FALSE;
    g_overlay.enter = reinterpret_cast<decltype(g_overlay.enter)>(GetProcAddress(m, "overlayEnter"));
    g_overlay.leave = reinterpret_cast<decltype(g_overlay.leave)>(GetProcAddress(m, "overlayLeave"));
    g_overlay.counts = reinterpret_cast<decltype(g_overlay.counts)>(GetProcAddress(m, "overlayCounts"));
    if (!g_overlay.enter || !g_overlay.leave || !g_overlay.counts) return JNI_FALSE;
    const char* h = env->GetStringUTFChars(how, nullptr);
    g_overlay.in = g_overlay.enter(h, self, g_hwnd) != FALSE;
    env->ReleaseStringUTFChars(how, h);
    return g_overlay.in ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT void JNICALL Java_vigilprobe_Host_overlayLeave(JNIEnv*, jclass) {
    if (g_overlay.in) g_overlay.leave();
    g_overlay.in = false;
}

// {frames shown, messages sent, messages got while the overlay was in; then overlayCounts' four}
JNIEXPORT jlongArray JNICALL Java_vigilprobe_Host_overlayCounts(JNIEnv* env, jclass) {
    jlong c[7] = {g_overlay.frames, g_overlay.sent, g_overlay.got};
    if (g_overlay.counts) g_overlay.counts(reinterpret_cast<long long*>(c + 3));
    jlongArray out = env->NewLongArray(7);
    if (out) env->SetLongArrayRegion(out, 0, 7, c);
    return out;
}

// V13: binds the framebuffer object for the world pass, cleared, with a fixed camera (a perspective
// projection, the modelview at the viewer) and the state Minecraft leaves for renderEntities.
// False without framebuffer objects.
JNIEXPORT jboolean JNICALL Java_vigilprobe_Host_glBeginWorld(JNIEnv*, jclass, jdouble x, jdouble y, jdouble z) {
    if (!fboReady()) return JNI_FALSE;
    g_fbo.bindFramebuffer(kFramebuffer, g_fbo.fbo);
    glViewport(0, 0, g_fbo.w, g_fbo.h);
    glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
    glClearDepth(1.0);
    glDepthMask(GL_TRUE);
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glMatrixMode(GL_PROJECTION);
    glLoadIdentity();
    const double aspect = static_cast<double>(g_fbo.w) / static_cast<double>(g_fbo.h);
    glFrustum(-0.05 * aspect, 0.05 * aspect, -0.05, 0.05, 0.05, 256.0);
    // The viewer above and behind the players (they circle the origin at y 64; the stand-in RenderManager's
    // render position is 0, so the pass draws at world coordinates), looking down at them.
    glMatrixMode(GL_MODELVIEW);
    glLoadIdentity();
    glRotatef(23.0f, 1.0f, 0.0f, 0.0f);
    glTranslatef(0.0f, -70.0f, -12.0f);
    glTranslated(x, y, z);
    glEnable(GL_TEXTURE_2D);
    glEnable(GL_DEPTH_TEST);
    glDepthFunc(GL_LEQUAL);
    glEnable(GL_CULL_FACE);
    glEnable(GL_ALPHA_TEST);
    glDisable(GL_BLEND);
    glDisable(GL_LIGHTING);
    glDisable(GL_LINE_SMOOTH);
    glLineWidth(1.0f);
    glColor4f(1.0f, 1.0f, 1.0f, 1.0f);
    return JNI_TRUE;
}

// V13: after the world pass: {the pixels' digest, the GL state's digest, the pixels drawn}; the
// framebuffer object unbound. Null when glBeginWorld did not bind it.
JNIEXPORT jlongArray JNICALL Java_vigilprobe_Host_glEndWorld(JNIEnv* env, jclass) {
    if (!g_fbo.ok) return nullptr;
    std::vector<unsigned char> pixels(static_cast<std::size_t>(g_fbo.w) * g_fbo.h * 4);
    glPixelStorei(GL_PACK_ALIGNMENT, 1);
    glReadPixels(0, 0, g_fbo.w, g_fbo.h, GL_RGBA, GL_UNSIGNED_BYTE, pixels.data());
    jlong drawn = 0;
    for (std::size_t i = 0; i < pixels.size(); i += 4) {
        if (pixels[i] | pixels[i + 1] | pixels[i + 2] | pixels[i + 3]) ++drawn;
    }
    const std::uint64_t base = 1469598103934665603ull;
    const std::uint64_t pix = fnv(base, pixels.data(), pixels.size());
    // The state the world pass left: capabilities, masks, functions, matrices, stacks and the error flag.
    std::uint64_t st = base;
    static const GLenum kCaps[] = {GL_TEXTURE_2D, GL_DEPTH_TEST, GL_CULL_FACE, GL_ALPHA_TEST, GL_BLEND, GL_LIGHTING,
                                   GL_LINE_SMOOTH, GL_POLYGON_OFFSET_FILL, GL_FOG, GL_COLOR_MATERIAL, GL_NORMALIZE, GL_SCISSOR_TEST};
    for (GLenum cap : kCaps) {
        const GLboolean on = glIsEnabled(cap);
        st = fnv(st, &on, sizeof on);
    }
    static const GLenum kInts[] = {GL_DEPTH_WRITEMASK, GL_DEPTH_FUNC, GL_BLEND_SRC, GL_BLEND_DST, GL_MATRIX_MODE,
                                   GL_MODELVIEW_STACK_DEPTH, GL_PROJECTION_STACK_DEPTH, GL_ATTRIB_STACK_DEPTH,
                                   GL_CULL_FACE_MODE, GL_SHADE_MODEL, GL_TEXTURE_BINDING_2D, GL_COLOR_WRITEMASK};
    for (GLenum e : kInts) {
        GLint v[4] = {};
        glGetIntegerv(e, v);
        st = fnv(st, v, sizeof v);
    }
    static const GLenum kFloats[] = {GL_LINE_WIDTH, GL_CURRENT_COLOR, GL_MODELVIEW_MATRIX, GL_PROJECTION_MATRIX};
    for (GLenum e : kFloats) {
        GLfloat v[16] = {};
        glGetFloatv(e, v);
        st = fnv(st, v, sizeof v);
    }
    const GLenum error = glGetError();
    st = fnv(st, &error, sizeof error);
    g_fbo.bindFramebuffer(kFramebuffer, 0);
    RECT r{};
    GetClientRect(g_hwnd, &r);
    glViewport(0, 0, r.right - r.left, r.bottom - r.top);
    const jlong out[3] = {static_cast<jlong>(pix), static_cast<jlong>(st), drawn};
    jlongArray a = env->NewLongArray(3);
    if (a) env->SetLongArrayRegion(a, 0, 3, out);
    return a;
}

// V13: vanilla RenderGlobal.drawOutlinedBoundingBox for the stand-in while the world pass is captured:
// the bottom and top loops (GL_LINE_STRIP), then the four verticals (GL_LINES), coloured per vertex.
JNIEXPORT void JNICALL Java_vigilprobe_Host_drawOutlinedBox(JNIEnv*, jclass, jdouble x0, jdouble y0, jdouble z0,
                                                             jdouble x1, jdouble y1, jdouble z1,
                                                             jint r, jint g, jint b, jint a) {
    auto color = [&] { glColor4ub(static_cast<GLubyte>(r), static_cast<GLubyte>(g), static_cast<GLubyte>(b), static_cast<GLubyte>(a)); };
    for (double y : {y0, y1}) {
        glBegin(GL_LINE_STRIP);
        color(); glVertex3d(x0, y, z0);
        color(); glVertex3d(x1, y, z0);
        color(); glVertex3d(x1, y, z1);
        color(); glVertex3d(x0, y, z1);
        color(); glVertex3d(x0, y, z0);
        glEnd();
    }
    glBegin(GL_LINES);
    color(); glVertex3d(x0, y0, z0); color(); glVertex3d(x0, y1, z0);
    color(); glVertex3d(x1, y0, z0); color(); glVertex3d(x1, y1, z0);
    color(); glVertex3d(x1, y0, z1); color(); glVertex3d(x1, y1, z1);
    color(); glVertex3d(x0, y0, z1); color(); glVertex3d(x0, y1, z1);
    glEnd();
}

// V13: GL_RENDERER and GL_VERSION, the frozen digests' renderer.
JNIEXPORT jstring JNICALL Java_vigilprobe_Host_glRenderer(JNIEnv* env, jclass) {
    const char* renderer = reinterpret_cast<const char*>(glGetString(GL_RENDERER));
    const char* version = reinterpret_cast<const char*>(glGetString(GL_VERSION));
    const std::string s = std::string(renderer ? renderer : "?") + " / " + (version ? version : "?");
    return env->NewStringUTF(s.c_str());
}

// Scripted input: sent to the window (through Vigil's subclass when it is installed).
JNIEXPORT void JNICALL Java_vigilprobe_Host_send(JNIEnv*, jclass, jint msg, jlong wParam, jlong lParam) {
    if (!g_hwnd) return;
    const bool input = (msg >= WM_KEYFIRST && msg <= WM_KEYLAST) || (msg >= WM_MOUSEFIRST && msg <= WM_MOUSELAST);
    g_overlay.sent += g_overlay.in && input;
    SendMessageW(g_hwnd, static_cast<UINT>(msg), static_cast<WPARAM>(wParam), static_cast<LPARAM>(lParam));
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
