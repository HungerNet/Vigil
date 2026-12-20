// The Rust log as core/log's sink (P9_PLAN.md D10): from 1.0-dev.33 Vigil.dll has one log writer, the
// Rust one (rust/crates/vigil-runtime/src/log.rs), with the C++ line formats and rotation byte for byte.
// tests/runtime/runtime_log.cpp proves the two writers produce the same files and lines.
#pragma once

#include <string>

namespace vigil::shadow {

// Makes every core/log call forward to the Rust log. Call before log::init.
void installRustLog();

// The Rust data folder (vigil_rs_data_directory), as paths::dataDirectory returns it.
std::string rustDataDirectory(const std::string& fallbackDir);

}  // namespace vigil::shadow
