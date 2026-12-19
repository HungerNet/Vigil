#pragma once
// VigilPreview's OpenGL helpers: the extension entry points it needs to capture frames offscreen, a
// texture for generated faces and the framebuffer it renders into. Moved here from the C++ toolkit's
// `glx` (src/ui/gfx.cpp) in RUST_PLAN P8, so the preview no longer linked the C++ toolkit (removed with the
// C++ launcher at the P8 completion); the Rust interface draws with vigil-ui, which loads its own.

namespace vigil::preview_gl {

bool load();
// RGBA8 texture with nearest filtering (pixel art such as generated player faces).
unsigned int createTextureRGBA(int w, int h, const unsigned char* pixels);
// An RGBA8 colour texture attached to a new framebuffer, left bound; 0 without framebuffer objects.
unsigned int createFramebuffer(int w, int h, unsigned int& colorTex);
void deleteFramebuffer(unsigned int fbo, unsigned int colorTex);

}  // namespace vigil::preview_gl
