#pragma once
// Vigil — the files the runtime writes, reported to one observer (RUST_PLAN.md P9, P9_PLAN.md §4.2: the
// tape's `file` channel records each write's path, size and digest). vigil_core and vigil_detection do not
// link the Rust library, so Vigil.dll installs the recorder (src/shadow/file_taps.h); with no observer a
// report is one atomic load.

#include <cstddef>
#include <cstdint>
#include <string>

namespace vigil::files {

enum class Write { Replace = 1, Append = 2 };

using Observer = void (*)(Write kind, const std::string& path, const char* data, std::size_t len);

// Installs (or, with nullptr, removes) the observer.
void setObserver(Observer observer);

// `path` now holds exactly `data` (a whole-file write).
void replaced(const std::string& path, const std::string& data);
// `data` was appended to `path`.
void appended(const std::string& path, const std::string& data);

// FNV-1a 64 of `len` bytes: the digest the tape records.
std::uint64_t digest(const char* data, std::size_t len);

}  // namespace vigil::files
