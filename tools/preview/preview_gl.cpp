// VigilPreview's OpenGL helpers (preview_gl.h), as src/ui/gfx.cpp's `glx` defined them.

#include "preview_gl.h"

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <GL/gl.h>

#ifndef GL_CLAMP_TO_EDGE
#define GL_CLAMP_TO_EDGE 0x812F
#endif
#define VGL_FRAMEBUFFER 0x8D40
#define VGL_COLOR_ATTACHMENT0 0x8CE0

namespace vigil::preview_gl {
namespace {
using PFNBindFramebuffer = void(APIENTRY*)(GLenum, GLuint);
using PFNGenFramebuffers = void(APIENTRY*)(GLsizei, GLuint*);
using PFNDeleteFramebuffers = void(APIENTRY*)(GLsizei, const GLuint*);
using PFNFramebufferTexture2D = void(APIENTRY*)(GLenum, GLenum, GLenum, GLuint, GLint);
PFNBindFramebuffer pBindFramebuffer = nullptr;
PFNGenFramebuffers pGenFramebuffers = nullptr;
PFNDeleteFramebuffers pDeleteFramebuffers = nullptr;
PFNFramebufferTexture2D pFramebufferTexture2D = nullptr;
bool loaded = false;

template <typename T>
T proc(const char* a, const char* b = nullptr) {
    PROC p = wglGetProcAddress(a);
    if (!p && b) p = wglGetProcAddress(b);
    return reinterpret_cast<T>(p);
}

bool hasFramebuffers() { return pBindFramebuffer && pGenFramebuffers && pFramebufferTexture2D; }
}  // namespace

bool load() {
    if (loaded) return true;
    if (!wglGetCurrentContext()) return false;
    pBindFramebuffer = proc<PFNBindFramebuffer>("glBindFramebuffer", "glBindFramebufferEXT");
    pGenFramebuffers = proc<PFNGenFramebuffers>("glGenFramebuffers", "glGenFramebuffersEXT");
    pDeleteFramebuffers = proc<PFNDeleteFramebuffers>("glDeleteFramebuffers", "glDeleteFramebuffersEXT");
    pFramebufferTexture2D = proc<PFNFramebufferTexture2D>("glFramebufferTexture2D", "glFramebufferTexture2DEXT");
    loaded = true;
    return true;
}

unsigned int createTextureRGBA(int w, int h, const unsigned char* pixels) {
    GLuint tex = 0;
    glGenTextures(1, &tex);
    glBindTexture(GL_TEXTURE_2D, tex);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, pixels);
    return tex;
}

unsigned int createFramebuffer(int w, int h, unsigned int& colorTex) {
    load();
    if (!hasFramebuffers()) return 0;
    glGenTextures(1, &colorTex);
    glBindTexture(GL_TEXTURE_2D, colorTex);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, nullptr);
    GLuint fbo = 0;
    pGenFramebuffers(1, &fbo);
    pBindFramebuffer(VGL_FRAMEBUFFER, fbo);
    pFramebufferTexture2D(VGL_FRAMEBUFFER, VGL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, colorTex, 0);
    return fbo;
}

void deleteFramebuffer(unsigned int fbo, unsigned int colorTex) {
    if (pDeleteFramebuffers && fbo) pDeleteFramebuffers(1, &fbo);
    if (colorTex) glDeleteTextures(1, &colorTex);
}

}  // namespace vigil::preview_gl
