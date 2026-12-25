// For Macs without a graphics card, such as GitHub's: the game gets Apple's own OpenGL that needs none, although GLFW insists on a card (README.md).
// clang -O2 -dynamiclib -arch arm64 -arch x86_64 -o libsoftgl.dylib mac-opengl.m -framework AppKit -framework OpenGL
#define GL_SILENCE_DEPRECATION
#import <AppKit/AppKit.h>
#import <OpenGL/CGLRenderers.h>
#import <objc/runtime.h>
#include <stdio.h>
typedef id (*Begin)(id, SEL, const NSOpenGLPixelFormatAttribute *);
static Begin real;
static id without(id self, SEL name, const NSOpenGLPixelFormatAttribute *asked) {
  NSOpenGLPixelFormatAttribute a[80] = {NSOpenGLPFARendererID, kCGLRendererGenericFloatID}; int n = 2;
  for (int i = 0; asked[i] && n < 76; i++) {
    switch (asked[i]) {
      case NSOpenGLPFAAccelerated: case NSOpenGLPFANoRecovery: case NSOpenGLPFAAllowOfflineRenderers: case kCGLPFASupportsAutomaticGraphicsSwitching: break;
      case NSOpenGLPFAAuxBuffers: case NSOpenGLPFAColorSize: case NSOpenGLPFAAlphaSize: case NSOpenGLPFADepthSize: case NSOpenGLPFAStencilSize:
      case NSOpenGLPFAAccumSize: case NSOpenGLPFASampleBuffers: case NSOpenGLPFASamples: case NSOpenGLPFAScreenMask: case NSOpenGLPFAOpenGLProfile:
      case NSOpenGLPFAVirtualScreenCount: a[n++] = asked[i++]; a[n++] = asked[i]; break;
      case NSOpenGLPFARendererID: i++; break;
      default: a[n++] = asked[i];
    }
  }
  id made = real(self, name, a);
  fprintf(stderr, "softgl: a pixel format was asked for: %s\n", made ? "there" : "none");
  return made;
}
__attribute__((visibility("default"))) int Agent_OnLoad(void *vm, char *options, void *reserved) {
  Method m = class_getInstanceMethod([NSOpenGLPixelFormat class], @selector(initWithAttributes:));
  if (!m) { fprintf(stderr, "softgl: no NSOpenGLPixelFormat\n"); return 0; }
  real = (Begin) method_setImplementation(m, (IMP) without);
  fprintf(stderr, "softgl: ready\n");
  return 0;
}
