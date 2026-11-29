#pragma once
// Vigil — one Rust engine behind the C ABI (vigil_rs.lib, vigil_rs.h), for the C++ host.
//
// Shared by the shadow (RUST_PLAN P4: the Rust engine beside the C++ engine, which is Vigil's C++
// fallback mode since P5) and the engine host (P5: the Rust engine driving Vigil). create() checks
// the ABI version, the layout of the boundary structs and the panic policy before it makes an
// engine. Every call says whether it succeeded; a failure keeps its reason in one line — and when
// it was a caught panic, the engine is poisoned and every later call fails without touching it.
//
// Built without the Rust engine (VIGIL_RUST_ENGINE=OFF), create() fails with "not in this build".

#include "../detection/engine.h"

#include <cstdint>
#include <memory>
#include <string>
#include <vector>

namespace vigil::shadow {

class RustEngine {
public:
    RustEngine();
    ~RustEngine();
    RustEngine(const RustEngine&) = delete;
    RustEngine& operator=(const RustEngine&) = delete;

    // Whether this binary contains the Rust engine.
    static bool built();

    // Checks the library (ABI, layout, panic policy) and creates an engine (replacing any).
    bool create();
    void destroy();
    bool exists() const { return exists_; }
    std::uint32_t abi() const { return abi_; }
    const std::string& buildInfo() const { return buildInfo_; }
    // The last failure, one line without player names; whether it was a caught panic.
    const std::string& failure() const { return failure_; }
    bool panicked() const { return panicked_; }

    bool checkSchema(const detection::ConfigSchema& schema);
    bool setConfig(const detection::EngineConfig& config);                 // a vigil-engine-config document
    bool setMarksDocument(const std::string& document);                   // shadow role (P4)
    bool loadHistory(const std::string* bytes);                           // shadow role (P4); null: no file
    // Primary role (P5): the user's files, as this host opens them.
    bool setPaths(const std::string& historyPath, const std::string& marksPath, const std::string& journalDirectory);
    bool setUserMarks(const detection::Marks& marks);
    bool flushHistory();
    bool resetSession(double nowMs);
    bool worldChanged();
    bool frame(const detection::WorldFrame& frame);
    bool digest(std::uint32_t kind, std::uint64_t slot, std::uint64_t& out);
    bool view(bool full, std::string& out);
    struct LogLine {
        std::string channel, message;
    };
    bool takeLog(std::vector<LogLine>& out, std::uint64_t& dropped);
    std::string dump();     // the VigilParity full state; empty on failure
    bool selftestPanic();   // tests only: a panic inside the guard

private:
    struct Impl;
    bool check(int status, const char* what);
    std::unique_ptr<Impl> impl_;
    bool exists_ = false;
    std::uint32_t abi_ = 0;
    std::string buildInfo_;
    std::string failure_;
    bool panicked_ = false;
};

}  // namespace vigil::shadow
