#pragma once
// Vigil — one Rust engine behind the C ABI (vigil_runtime.lib, vigil_rs.h), for the C++ engine host.
//
// create() checks the ABI version, the layout of the boundary structs and the panic policy before
// it makes an engine. Every call says whether it succeeded; a failure keeps its reason in one line
// — and when it was a caught panic, the engine is poisoned and every later call fails without
// touching it (the host then starts a fresh engine or stops: host.h).
//
// Since ABI 8 (the P7D completion) the C++ side holds no copy of the engine: the user's marks edits
// and the validation tools' readouts go through the engine itself (editMarks, parity).

#include "../detection/config.h"
#include "../detection/types.h"

#include <cstdint>
#include <memory>
#include <string>
#include <vector>

struct VigilRsEngine;   // vigil_rs.h

namespace vigil::shadow {

// Checks the linked Rust library before any handle is made: its C ABI version, the layout of the
// boundary structs, its panic policy. Fills `abi` and `buildInfo`; on failure, one line in `failure`.
// Shared by the engine and the services (rust_services.h).
bool checkRustLibrary(std::string& failure, std::uint32_t& abi, std::string& buildInfo);

// ABI 7 (RUST_PLAN P7D): the engine's declaration as the Rust library makes it (the vigil-engine-schema
// document; no handle), after checkRustLibrary. False with one line in `failure` when it cannot be read.
bool rustDeclaration(std::string& document, std::string& failure);
// Parameter `index`'s warning predicate at `value` (vigil_rs_schema_warns); false when refused.
bool rustWarns(std::size_t index, double value);

class RustEngine {
public:
    RustEngine();
    ~RustEngine();
    RustEngine(const RustEngine&) = delete;
    RustEngine& operator=(const RustEngine&) = delete;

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
    // The user's files, as this host opens them: the engine loads the history and the marks and
    // becomes the writer of the marks, the history, the journal, and of its queued log lines.
    bool setPaths(const std::string& historyPath, const std::string& marksPath, const std::string& journalDirectory);
    bool flushHistory();
    bool resetSession(double nowMs);
    bool worldChanged();
    bool frame(const detection::WorldFrame& frame);
    bool digest(std::uint32_t kind, std::uint64_t slot, std::uint64_t& out);
    struct LogLine {
        std::string channel, message;
    };
    bool takeLog(std::vector<LogLine>& out, std::uint64_t& dropped);
    // ABI 7: one of the runtime's queries (VIGIL_RS_QUERY_*), the record's bytes (engine_queries.h decodes).
    bool query(std::uint32_t kind, std::uint64_t arg, std::string& out);
    // ABI 8: one marks edit, the interface's own (vigil_rs.h VIGIL_RS_EDIT_*; the fields an op does not
    // use are sent empty). The engine saves the marks file when it has paths.
    struct MarkEdit {
        std::uint32_t op = 0;
        std::string key, name;
        bool on = false;
        std::vector<std::string> reasons;
        float confidence = -1.0f;
        std::string note;
        std::uint32_t kind = 0;   // VIGIL_RS_MARK_*, for an add by name
        std::string knownKey;
    };
    bool editMarks(const MarkEdit& edit);
    // ABI 8: a validation readout (VIGIL_RS_PARITY_*), the record's bytes.
    bool parity(std::uint32_t kind, const std::string& arg, std::string& out);
    std::string dump();     // the VigilParity full state; empty on failure
    bool selftestPanic();   // tests only: a panic inside the guard
    // The engine handle (null when none). The Rust interface reads the engine directly through it
    // (RUST_PLAN P7C; ui_driver.h), on this thread, between the host's calls.
    VigilRsEngine* handle() const;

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

// Calls use(frame, context) with `f` as a VigilRsFrame (vigil_rs.h), valid during the call: the JNI
// shadow's S4 hands the C++ sampler's frame to the Rust one this way (P9_PLAN.md §4.3).
void withAbiFrame(const detection::WorldFrame& f, void (*use)(const void* abiFrame, void* context), void* context);

}  // namespace vigil::shadow
