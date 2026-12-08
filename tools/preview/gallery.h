#pragma once
// VigilPreview --gallery — the gallery's scene language with the C++ toolkit (RUST_PLAN.md P7B,
// P7B_PLAN.md §3.2). Twin of rust/crates/vigil-ui/src/gallery.rs, which documents the language: a
// scene drives both toolkits identically, so their pixels can be compared byte for byte
// (tools/ci/toolkit_parity.py).

#include <functional>
#include <string>
#include <vector>

namespace vigil::preview {

using PngWriter = std::function<bool(const std::string& path, int w, int h, const std::vector<unsigned char>& rgba)>;

// Renders `scenePath` with theme `theme` at `scale` into an offscreen framebuffer; writes each captured
// frame as raw RGBA (`raw`) and/or PNG (`png`) — `<name>.<frame>.<ext>` when there are several.
// Exit code: 0 written, 1 a scene or output error, 77 no framebuffer objects.
int runGallery(const std::string& scenePath, int theme, double scale, const std::string& png, const std::string& raw,
               const PngWriter& writePng);

}  // namespace vigil::preview
